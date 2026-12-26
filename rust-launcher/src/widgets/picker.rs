use super::{ADD, Store, abandon, bind, store::Pending};
use crate::{MATCH, Obj, Result, Ui, WRAP, home, home_rules};
use jni::{
    JNIEnv,
    objects::{GlobalRef, JString, JValue, WeakRef},
};
use std::{
    cell::RefCell,
    collections::{HashMap, HashSet},
    rc::Rc,
};

const LIST: i32 = 3001;
const SPINNER: i32 = 3002;
const SEARCH: i32 = 3003;
const CLEAR: i32 = 3004;

struct Preview {
    remote: GlobalRef,
    // A row may be measured and rebound several times. Let Android collect
    // the bitmap as soon as the last ImageView releases it.
    bitmap: RefCell<Option<WeakRef>>,
}

type Revision = (i64, u64, u64);

fn revision(ui: &Ui) -> Revision {
    (
        crate::apps::package_stamp(),
        ui.state.app_generation,
        ui.state.widgets.provider_generation,
    )
}

struct Provider {
    info: GlobalRef,
    generated: Option<Preview>,
    drawable: RefCell<Option<(WeakRef, i32)>>,
    package: String,
    profile: i32,
    app: String,
    label: String,
    cells: (i32, i32),
}

impl Provider {
    fn visible(&self, ui: &Ui) -> bool {
        (self.profile == ui.state.user || ui.state.profiles.contains(&self.profile))
            && !ui.state.private_users.contains(&self.profile)
    }
}

fn cells(target: i32, pixels: i32, density: f32) -> i32 {
    if target > 0 {
        target
    } else {
        (((pixels as f32 / density) as i32).saturating_add(30) / 70).max(1)
    }
}

fn provider(
    env: &mut JNIEnv,
    info: Obj,
    pm: &Obj,
    user: i32,
    density: f32,
    sdk: i32,
) -> Result<Provider> {
    let component = env
        .get_field(&info, "provider", "Landroid/content/ComponentName;")?
        .l()?;
    let package = JString::from(
        env.call_method(component, "getPackageName", "()Ljava/lang/String;", &[])?
            .l()?,
    );
    let package = String::from(env.get_string(&package)?);
    let label = JString::from(
        env.call_method(
            &info,
            "loadLabel",
            "(Landroid/content/pm/PackageManager;)Ljava/lang/String;",
            &[JValue::Object(pm)],
        )?
        .l()?,
    );
    let label = if label.is_null() {
        package.clone()
    } else {
        String::from(env.get_string(&label)?)
    };
    let (width, height) = if sdk >= 31 {
        (
            env.get_field(&info, "targetCellWidth", "I")?.i()?,
            env.get_field(&info, "targetCellHeight", "I")?.i()?,
        )
    } else {
        (0, 0)
    };
    let cells = (
        cells(width, env.get_field(&info, "minWidth", "I")?.i()?, density),
        cells(
            height,
            env.get_field(&info, "minHeight", "I")?.i()?,
            density,
        ),
    );
    Ok(Provider {
        info: env.new_global_ref(&info)?,
        generated: None,
        drawable: RefCell::default(),
        package,
        profile: user,
        app: String::new(),
        label,
        cells,
    })
}

fn generated(
    env: &mut JNIEnv,
    manager: &Obj,
    provider: &Obj,
    user: &Obj,
    sdk: i32,
) -> Result<Option<Preview>> {
    const HOME: i32 = 1;
    if sdk < 35 {
        return Ok(None);
    }
    if env
        .get_field(provider, "generatedPreviewCategories", "I")?
        .i()?
        & HOME
        == 0
    {
        return Ok(None);
    }
    let component = env
        .get_field(provider, "provider", "Landroid/content/ComponentName;")?
        .l()?;
    let preview = env
        .call_method(
            manager,
            "getWidgetPreview",
            "(Landroid/content/ComponentName;Landroid/os/UserHandle;I)Landroid/widget/RemoteViews;",
            &[(&component).into(), user.into(), HOME.into()],
        )?
        .l()?;
    if preview.is_null() {
        return Ok(None);
    }
    Ok(Some(Preview {
        remote: env.new_global_ref(preview)?,
        bitmap: RefCell::default(),
    }))
}

/// The name of an app that the app list leaves out because it has no icon.
fn app_label(env: &mut JNIEnv, ctx: &Obj, pm: &Obj, package: &str, user: &Obj) -> Result<String> {
    env.with_local_frame(12, |env| {
        let service = env.new_string("launcherapps")?;
        let launcher = env
            .call_method(
                ctx,
                "getSystemService",
                "(Ljava/lang/String;)Ljava/lang/Object;",
                &[(&service).into()],
            )?
            .l()?;
        let package = env.new_string(package)?;
        let info = env
            .call_method(
                launcher,
                "getApplicationInfo",
                "(Ljava/lang/String;ILandroid/os/UserHandle;)Landroid/content/pm/ApplicationInfo;",
                &[(&package).into(), 0.into(), user.into()],
            )?
            .l()?;
        let label = env
            .call_method(
                pm,
                "getApplicationLabel",
                "(Landroid/content/pm/ApplicationInfo;)Ljava/lang/CharSequence;",
                &[(&info).into()],
            )?
            .l()?;
        crate::bridge::to_string(env, &label)
    })
}

fn load(
    env: &mut JNIEnv,
    ctx: &Obj,
    users: Vec<i32>,
    listed: &HashSet<(String, i32)>,
    density: f32,
    sdk: i32,
) -> Result<Vec<Provider>> {
    let manager = env
        .call_static_method(
            "android/appwidget/AppWidgetManager",
            "getInstance",
            "(Landroid/content/Context;)Landroid/appwidget/AppWidgetManager;",
            &[JValue::Object(ctx)],
        )?
        .l()?;
    let pm = env
        .call_method(
            ctx,
            "getPackageManager",
            "()Landroid/content/pm/PackageManager;",
            &[],
        )?
        .l()?;
    let mut providers = Vec::new();
    for user in users {
        let handle = env
            .call_static_method(
                "android/os/UserHandle",
                "getUserHandleForUid",
                "(I)Landroid/os/UserHandle;",
                &[user.saturating_mul(100_000).into()],
            )?
            .l()?;
        let list = match env.call_method(
            &manager,
            "getInstalledProvidersForProfile",
            "(Landroid/os/UserHandle;)Ljava/util/List;",
            &[JValue::Object(&handle)],
        ) {
            Ok(value) => value.l()?,
            Err(_) => {
                env.exception_clear()?;
                continue;
            }
        };
        if list.is_null() {
            continue;
        }
        let count = env.call_method(&list, "size", "()I", &[])?.i()?;
        for i in 0..count {
            let item = env.with_local_frame(16, |env| {
                let info = env
                    .call_method(&list, "get", "(I)Ljava/lang/Object;", &[i.into()])?
                    .l()?;
                let mut entry = provider(env, info, &pm, user, density, sdk)?;
                match generated(env, &manager, entry.info.as_obj(), &handle, sdk) {
                    Ok(preview) => entry.generated = preview,
                    Err(_) => env.exception_clear()?,
                }
                if !listed.contains(&(entry.package.clone(), user)) {
                    match app_label(env, ctx, &pm, &entry.package, &handle) {
                        Ok(name) => entry.app = name,
                        Err(_) => env.exception_clear()?,
                    }
                }
                Ok::<_, jni::errors::Error>(entry)
            });
            match item {
                Ok(item) => providers.push(item),
                Err(_) => env.exception_clear()?,
            }
        }
    }
    Ok(providers)
}

pub(super) fn open(ui: &mut Ui, replace: i32) -> Result {
    if let Some(op) = Pending::read(ui) {
        // A killed process may leave a dialog that Android can no longer deliver.
        // Never recycle its ID without an explicit cancellation.
        return ui.sheet(|ui, sheet| {
            let title = ui.s("widget_setup_in_progress");
            sheet.title(ui, &title)?;
            home::option(ui, sheet, "cancel", move |ui| {
                if Pending::read(ui) == Some(op) {
                    abandon(ui, op.id)?;
                }
                ui.refresh()
            })
        });
    }
    if ui.state.page == crate::Page::Home && home::locked(ui) {
        return home::unlock(ui);
    }
    let store = Store::read(ui);
    if replace == ADD && !home_rules::widget_fits(store.ids.len() as i32, None, 0) {
        return home::message(ui, "max_widgets_reached");
    }
    let mut users = ui.state.profiles.clone();
    if !users.contains(&ui.state.user) {
        users.push(ui.state.user);
    }
    users.retain(|id| !ui.state.private_users.contains(id));
    let listed: HashSet<(String, i32)> = ui
        .state
        .apps
        .iter()
        .map(|app| (app.package.clone(), app.user))
        .collect();
    let density = ui.state.density;
    let sdk = ui.state.sdk;
    ui.state.widgets.picker_generation = ui.state.widgets.picker_generation.wrapping_add(1);
    let generation = ui.state.widgets.picker_generation;
    let opened = revision(ui);
    ui.sheet(|ui, sheet| {
        let title = ui.s(if replace == ADD {
            "add_widget"
        } else {
            "swap_widget"
        });
        sheet.title(ui, &title)?;
        let spinner = ui.view("android/widget/ProgressBar")?;
        ui.set_id(&spinner, SPINNER)?;
        sheet.view(ui, &spinner)?;
        ui.background_work(
            move |env, ctx| match load(env, ctx, users, &listed, density, sdk) {
                Ok(items) => Ok(items),
                Err(_) => {
                    env.exception_clear()?;
                    Ok(Vec::new())
                }
            },
            move |ui, mut providers| {
                if ui.state.widgets.picker_generation != generation
                    || ui.state.dialogs.is_empty()
                    || ui.find(SPINNER)?.is_null()
                {
                    return Ok(());
                }
                providers.retain(|entry| entry.visible(ui));
                let mut names = HashMap::with_capacity(ui.state.apps.len());
                for app in &ui.state.apps {
                    if !app.private {
                        names
                            .entry((app.package.as_str(), app.user))
                            .or_insert(app.label.as_str());
                    }
                }
                for entry in &mut providers {
                    let name = names.get(&(entry.package.as_str(), entry.profile));
                    if let Some(name) = name.copied() {
                        entry.app = name.to_owned();
                    } else if entry.app.trim().is_empty() {
                        entry.app = entry.package.clone();
                    }
                }
                providers.sort_by_cached_key(|entry| {
                    (
                        entry.app.to_lowercase(),
                        entry.profile != ui.state.user,
                        entry.profile,
                        entry.package.clone(),
                        entry.label.to_lowercase(),
                    )
                });
                show(ui, providers, replace, opened)
            },
        )
    })
}

struct Item {
    label: String,
    folded: Option<String>,
    provider: Option<usize>,
}

impl Item {
    fn matches(&mut self, term: &str) -> bool {
        term.is_empty()
            || self
                .folded
                .get_or_insert_with(|| self.label.to_lowercase())
                .contains(term)
    }
}

// Keep labels and provider indices fixed for the dialog. A query only
// selects rows, so a header and its widgets can never disagree about profile.
#[derive(Default)]
struct Choices {
    generation: u64,
    entries: Vec<Item>,
    visible: Vec<usize>,
    matches: usize,
}

type Items = Rc<RefCell<Choices>>;

impl Choices {
    fn new(ui: &mut Ui, providers: &[Provider]) -> Self {
        let template = ui.s("widget_label_with_size");
        let max_rows = providers.len() * 2;
        let mut choices = Self {
            generation: ui.state.app_generation,
            entries: Vec::with_capacity(max_rows),
            visible: Vec::with_capacity(max_rows),
            matches: 0,
        };
        let mut last = None;
        for (i, provider) in providers.iter().enumerate() {
            if !provider.visible(ui) {
                continue;
            }
            let key = (&provider.package, provider.profile);
            if last != Some(key) {
                let header = if provider.profile == ui.state.user {
                    provider.app.clone()
                } else {
                    let profile = ui.s(ui.profile_name(provider.profile));
                    format!("{} · {profile}", provider.app)
                };
                choices.push(header, None);
                last = Some(key);
            }
            let label = template
                .replace("%1$s", &provider.label)
                .replace("%2$d", &provider.cells.0.to_string())
                .replace("%3$d", &provider.cells.1.to_string());
            choices.push(label, Some(i));
        }
        choices
    }

    fn push(&mut self, label: String, provider: Option<usize>) {
        self.visible.push(self.entries.len());
        self.matches += usize::from(provider.is_some());
        self.entries.push(Item {
            folded: None,
            label,
            provider,
        });
    }

    fn filter(&mut self, query: &str) -> bool {
        let term = query.trim().to_lowercase();
        let mut next = Vec::with_capacity(self.entries.len());
        let mut header = None;
        let mut group_matches = false;
        self.matches = 0;
        for (index, item) in self.entries.iter_mut().enumerate() {
            if item.provider.is_none() {
                header = Some(index);
                group_matches = item.matches(&term);
            } else if group_matches || item.matches(&term) {
                if let Some(first) = header.take() {
                    next.push(first);
                }
                next.push(index);
                self.matches += 1;
            }
        }
        if next == self.visible {
            return false;
        }
        self.visible = next;
        true
    }

    fn count(&self) -> i32 {
        // An empty result has one non-selectable "no widgets" row.
        self.visible.len().max(1) as i32
    }

    fn item(&self, index: i32) -> Option<&Item> {
        self.visible.get(index as usize).map(|&i| &self.entries[i])
    }
}

fn rows(
    ui: &mut Ui,
    list: &Obj,
    items: &Items,
    providers: &Rc<Vec<Provider>>,
    opened: Revision,
) -> Result {
    let count = items.borrow().count();
    let items = items.clone();
    let providers = providers.clone();
    ui.adapter(list, count, move |ui, index, reused| {
        let choices = items.borrow();
        let empty;
        let (name, provider) = match choices.item(index) {
            Some(item) => (&item.label, item.provider),
            None => {
                empty = ui.s("no_widgets_found");
                (&empty, None)
            }
        };
        let Some(i) = provider else {
            if !reused.is_null() && ui.env.is_instance_of(&reused, "android/widget/TextView")? {
                ui.set_text(&reused, name)?;
                return Ok(reused);
            }
            let label = ui.title(name, 14.)?;
            ui.pad(&label, 24, 20, 24, 6)?;
            ui.color(&label, ui.state.muted)?;
            return Ok(label);
        };
        let column = if !reused.is_null()
            && ui
                .env
                .is_instance_of(&reused, "android/widget/LinearLayout")?
        {
            let label = ui
                .env
                .call_method(&reused, "getChildAt", "(I)Landroid/view/View;", &[0.into()])?
                .l()?;
            ui.set_text(&label, name)?;
            // A missing or failed preview must never show the previous widget.
            if ui
                .env
                .call_method(&reused, "getChildCount", "()I", &[])?
                .i()?
                > 1
            {
                ui.env
                    .call_method(&reused, "removeViewAt", "(I)V", &[1.into()])?;
            }
            reused
        } else {
            let column = ui.column()?;
            let label = ui.title(name, 18.)?;
            ui.pad(&label, 24, 12, 24, 12)?;
            ui.add(&column, &label, MATCH, WRAP)?;
            column
        };
        // Resolve previews lazily for visible rows. An unavailable preview
        // never prevents picking a provider.
        if !providers[i].visible(ui) {
            return Ok(column);
        }
        let reuse = ui.state.monitor.is_some() && opened == revision(ui);
        if let Some(preview) = &providers[i].generated {
            match preview_image(ui, &column, preview, reuse) {
                Ok(()) => return Ok(column),
                Err(_) => ui.env.exception_clear()?,
            }
        }
        if preview(ui, &column, &providers[i], reuse).is_err() {
            ui.env.exception_clear()?;
        }
        Ok(column)
    })
}

// A RemoteViews tree may contain buttons and PendingIntents. Draw it into a
// bounded bitmap without attaching that tree to the interactive picker row.
fn render_preview<'j>(
    ui: &mut Ui<'_, 'j>,
    column: &Obj,
    preview: &Preview,
    reuse: bool,
) -> Result<Obj<'j>> {
    if reuse
        && let Some(bitmap) = preview.bitmap.borrow().as_ref()
        && let Some(bitmap) = bitmap.upgrade_local(ui.env)?
    {
        return Ok(bitmap);
    }
    let candidate = ui
        .env
        .call_method(
            &preview.remote,
            "apply",
            "(Landroid/content/Context;Landroid/view/ViewGroup;)Landroid/view/View;",
            &[ui.activity.into(), column.into()],
        )?
        .l()?;
    let w = ui.dp(240).min(960);
    let h = ui.dp(96).min(384);
    ui.env.call_method(
        &candidate,
        "measure",
        "(II)V",
        &[(w | 0x40000000).into(), (h | 0x40000000).into()],
    )?;
    ui.env.call_method(
        &candidate,
        "layout",
        "(IIII)V",
        &[0.into(), 0.into(), w.into(), h.into()],
    )?;
    let config = ui
        .env
        .get_static_field(
            "android/graphics/Bitmap$Config",
            "ARGB_8888",
            "Landroid/graphics/Bitmap$Config;",
        )?
        .l()?;
    let bitmap = ui
        .env
        .call_static_method(
            "android/graphics/Bitmap",
            "createBitmap",
            "(IILandroid/graphics/Bitmap$Config;)Landroid/graphics/Bitmap;",
            &[w.into(), h.into(), (&config).into()],
        )?
        .l()?;
    let canvas = ui.env.new_object(
        "android/graphics/Canvas",
        "(Landroid/graphics/Bitmap;)V",
        &[(&bitmap).into()],
    )?;
    ui.env.call_method(
        &candidate,
        "draw",
        "(Landroid/graphics/Canvas;)V",
        &[(&canvas).into()],
    )?;
    if reuse {
        *preview.bitmap.borrow_mut() = ui.env.new_weak_ref(&bitmap)?;
    }
    Ok(bitmap)
}

fn preview_image(ui: &mut Ui, column: &Obj, preview: &Preview, reuse: bool) -> Result {
    let bitmap = render_preview(ui, column, preview, reuse)?;
    let view = ui.view("android/widget/ImageView")?;
    ui.env.call_method(
        &view,
        "setImageBitmap",
        "(Landroid/graphics/Bitmap;)V",
        &[(&bitmap).into()],
    )?;
    ui.add(column, &view, MATCH, ui.dp(96))
}

// A generated preview can be unavailable even for a visible provider, e.g.
// Android 15 with one-time binding consent. Fall back without prompting.
// Keep only a weak ConstantState in this picker and never share a mutable
// drawable between recycled ImageViews.
fn drawable<'j>(
    ui: &mut Ui<'_, 'j>,
    provider: &Provider,
    reuse: bool,
) -> Result<Option<(Obj<'j>, i32)>> {
    if reuse
        && let Some((state, height)) = provider.drawable.borrow().as_ref()
        && let Some(state) = state.upgrade_local(ui.env)?
    {
        let image = ui
            .env
            .call_method(
                state,
                "newDrawable",
                "()Landroid/graphics/drawable/Drawable;",
                &[],
            )?
            .l()?;
        return Ok(Some((image, *height)));
    }
    for (method, height) in [("loadPreviewImage", 96), ("loadIcon", 48)] {
        let image = match ui.env.call_method(
            &provider.info,
            method,
            "(Landroid/content/Context;I)Landroid/graphics/drawable/Drawable;",
            &[
                JValue::Object(ui.activity),
                ((ui.state.density * 160.) as i32).into(),
            ],
        ) {
            Ok(value) => value.l()?,
            Err(_) => {
                ui.env.exception_clear()?;
                continue;
            }
        };
        if image.is_null() {
            continue;
        }
        if reuse {
            let state = ui
                .env
                .call_method(
                    &image,
                    "getConstantState",
                    "()Landroid/graphics/drawable/Drawable$ConstantState;",
                    &[],
                )?
                .l()?;
            *provider.drawable.borrow_mut() =
                ui.env.new_weak_ref(state)?.map(|state| (state, height));
        }
        return Ok(Some((image, height)));
    }
    Ok(None)
}

fn preview(ui: &mut Ui, column: &Obj, provider: &Provider, reuse: bool) -> Result {
    if let Some((image, height)) = drawable(ui, provider, reuse)? {
        let view = ui.view("android/widget/ImageView")?;
        ui.env.call_method(
            &view,
            "setImageDrawable",
            "(Landroid/graphics/drawable/Drawable;)V",
            &[JValue::Object(&image)],
        )?;
        ui.add(column, &view, MATCH, ui.dp(height))?;
    }
    Ok(())
}

fn show(ui: &mut Ui, providers: Vec<Provider>, replace: i32, opened: Revision) -> Result {
    // Open over the loading sheet and close both together. Closing that one
    // first would show the bare page while this list is built.
    ui.child_modal(|ui| {
        ui.raise(true, |ui, sheet| {
            sheet.on_dismiss(|ui| ui.dismiss_all());
            let title = ui.s(if replace == ADD {
                "add_widget"
            } else {
                "swap_widget"
            });
            sheet.pane_name(ui, &title)?;
            sheet.title(ui, &title)?;
            let home = Rc::new(std::cell::Cell::new(false));
            if replace == ADD && ui.state.page == crate::Page::Widgets {
                let on_home = ui.s("menu_on_home");
                let target = home.clone();
                sheet.row(
                    ui,
                    crate::sheet::Row::new(&on_home).checked(false).keep_open(),
                    move |ui| {
                        if home::locked(ui) {
                            return home::unlock(ui);
                        }
                        target.set(!target.get());
                        Ok(())
                    },
                )?;
            }
            let providers = Rc::new(providers);
            let items = Rc::new(RefCell::new(Choices::new(ui, &providers)));
            let search = search_row(ui, &providers, &items)?;
            sheet.view(ui, &search)?;
            let list = ui.view("android/widget/ListView")?;
            ui.set_id(&list, LIST)?;
            ui.rows(|ui| rows(ui, &list, &items, &providers, opened))?;
            ui.on_item_click(&list, move |ui, index| {
                let choice = items.borrow().item(index).and_then(|item| item.provider);
                if let Some(i) = choice {
                    ui.dismiss()?;
                    if !providers[i].visible(ui) {
                        return home::message(ui, "widget_unavailable");
                    }
                    if home.get() {
                        let provider = providers[i].info.clone();
                        ui.go(crate::Page::Home)?;
                        bind_on_home(ui, provider, providers[i].profile, 0)?;
                    } else {
                        bind(ui, providers[i].info.as_obj(), replace)?;
                    }
                }
                Ok(())
            })?;
            sheet.weighted(ui, &list)
        })?;
        let spinner = ui.find(SPINNER)?;
        if !spinner.is_null() {
            // An invisible one stops spinning under the list.
            ui.env
                .call_method(&spinner, "setVisibility", "(I)V", &[4.into()])?;
        }
        focus_search(ui)
    })
}

// Only a laid out Home knows how much room is left. Leaving it cancels
// the screen-scoped callback before Android allocates a widget ID.
fn bind_on_home(ui: &mut Ui, provider: GlobalRef, profile: i32, attempt: u32) -> Result {
    ui.after(16, move |ui| {
        if ui.state.page != crate::Page::Home || !ui.state.dialogs.is_empty() {
            return Ok(());
        }
        if ui.state.width > ui.state.height || home::widget_room(ui).is_some() {
            if !super::views::allowed_profile(
                profile,
                ui.state.user,
                &ui.state.profiles,
                &ui.state.private_users,
            ) {
                return home::message(ui, "widget_unavailable");
            }
            return bind(ui, provider.as_obj(), ADD);
        }
        if attempt >= 60 {
            return home::message(ui, "widget_add_failed");
        }
        bind_on_home(ui, provider.clone(), profile, attempt + 1)
    })
}

fn search_row<'j>(
    ui: &mut Ui<'_, 'j>,
    providers: &Rc<Vec<Provider>>,
    items: &Items,
) -> Result<Obj<'j>> {
    let row = ui.row()?;
    ui.gravity(&row, 16)?;
    let hint = ui.s("search_widgets");
    let edit = ui.edit(&hint, "")?;
    ui.set_id(&edit, SEARCH)?;
    // Without its line, which would start at the edge of the sheet.
    ui.env.call_method(
        &edit,
        "setBackground",
        "(Landroid/graphics/drawable/Drawable;)V",
        &[(&Obj::null()).into()],
    )?;
    ui.pad(&edit, 24, 4, 12, 8)?;
    ui.weight(&row, &edit, 0, WRAP, 1.)?;
    let title = ui.s("search_history_clear");
    let clear = ui.button(&title, 16.)?;
    ui.set_id(&clear, CLEAR)?;
    ui.pad(&clear, 8, 0, 24, 0)?;
    ui.env
        .call_method(&clear, "setVisibility", "(I)V", &[8.into()])?;
    ui.add(&row, &clear, WRAP, ui.dp(48))?;
    let seq = Rc::new(std::cell::Cell::new(0u64));
    let choices = items.clone();
    let data = providers.clone();
    let queued = seq.clone();
    ui.on_change(&edit, move |ui, query| {
        filter_list(ui, &data, &choices, &query, &queued)
    })?;
    let choices = items.clone();
    let data = providers.clone();
    ui.on_click(&clear, move |ui| {
        let field = ui.find(SEARCH)?;
        if !field.is_null() {
            ui.set_text(&field, "")?;
            filter_list(ui, &data, &choices, "", &seq)?;
        }
        Ok(())
    })?;
    Ok(row)
}

fn filter_list(
    ui: &mut Ui,
    providers: &Rc<Vec<Provider>>,
    items: &Items,
    query: &str,
    serial: &Rc<std::cell::Cell<u64>>,
) -> Result {
    let list = ui.find(LIST)?;
    let clear = ui.find(CLEAR)?;
    if list.is_null() || clear.is_null() {
        return Ok(());
    }
    ui.env.call_method(
        &clear,
        "setVisibility",
        "(I)V",
        &[if query.is_empty() { 8 } else { 0 }.into()],
    )?;
    let (changed, rows, count) = {
        let mut choices = items.borrow_mut();
        // A locale change while a sheet is open refreshes the app generation.
        let rebuild = choices.generation != ui.state.app_generation;
        if rebuild {
            *choices = Choices::new(ui, providers);
        }
        (
            choices.filter(query) || rebuild,
            choices.count(),
            choices.matches,
        )
    };
    if changed {
        ui.update_adapter(&list, rows)?;
    }
    // A replacement adapter used to reset selection on every edit.
    if ui
        .env
        .call_method(&list, "canScrollList", "(I)Z", &[(-1).into()])?
        .z()?
        || ui
            .env
            .call_method(&list, "getSelectedItemPosition", "()I", &[])?
            .i()?
            > 0
    {
        ui.env
            .call_method(&list, "setSelectionFromTop", "(II)V", &[0.into(), 0.into()])?;
    }
    let version = serial.get().wrapping_add(1);
    serial.set(version);
    let serial = serial.clone();
    ui.after(400, move |ui| {
        if serial.get() != version {
            return Ok(());
        }
        let edit = ui.find(SEARCH)?;
        if !edit.is_null() {
            let message = ui
                .s("widget_picker_result_count")
                .replace("%1$d", &count.to_string());
            let text = ui.js(&message)?;
            ui.env.call_method(
                &edit,
                "announceForAccessibility",
                "(Ljava/lang/CharSequence;)V",
                &[(&text).into()],
            )?;
        }
        Ok(())
    })
}

fn focus_search(ui: &mut Ui) -> Result {
    let manager = ui.service("accessibility")?;
    let exploring = ui
        .env
        .call_method(manager, "isTouchExplorationEnabled", "()Z", &[])?
        .z()?;
    let resources = ui
        .env
        .call_method(
            ui.activity,
            "getResources",
            "()Landroid/content/res/Resources;",
            &[],
        )?
        .l()?;
    let config = ui
        .env
        .call_method(
            resources,
            "getConfiguration",
            "()Landroid/content/res/Configuration;",
            &[],
        )?
        .l()?;
    let hardware = ui.env.get_field(&config, "keyboard", "I")?.i()? != 1
        && ui.env.get_field(&config, "hardKeyboardHidden", "I")?.i()? != 2;
    let mode =
        home_rules::picker_keyboard(exploring, ui.boolean("AUTO_SHOW_KEYBOARD", true), hardware);
    if mode != 0 {
        let edit = ui.find(SEARCH)?;
        if !edit.is_null() {
            ui.focus(&edit, mode == 2)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn searches_keep_the_matching_header_and_original_provider_index() {
        let mut choices = Choices::default();
        for (name, id) in [
            ("Äpp", None),
            ("Moon (3 × 2)", Some(0)),
            ("Calendar (2 × 1)", Some(1)),
            ("Äpp · Work", None),
            ("Moon (1 × 1)", Some(2)),
            ("ملاحظات", None),
            ("Memo (2 × 1)", Some(3)),
        ] {
            choices.push(name.to_owned(), id);
        }
        assert_eq!((choices.count(), choices.matches), (7, 4));
        assert!(choices.entries.iter().all(|item| item.folded.is_none()));
        assert!(choices.filter("  mOOn "));
        assert_eq!(choices.visible, [0, 1, 3, 4]);
        assert_eq!(choices.item(2).unwrap().provider, None);
        assert_eq!(choices.item(3).unwrap().provider, Some(2));
        assert!(!choices.filter("moon"));
        assert!(choices.filter("äpp"));
        assert_eq!(choices.visible, [0, 1, 2, 3, 4]);
        assert!(choices.filter("work"));
        assert_eq!(choices.visible, [3, 4]);
        assert!(choices.filter("2 × 1"));
        assert_eq!(choices.visible, [0, 2, 5, 6]);
        assert!(choices.filter("ملاحظات"));
        assert_eq!(choices.visible, [5, 6]);
        assert_eq!(choices.item(1).unwrap().provider, Some(3));
        assert!(choices.filter("n/a"));
        assert_eq!((choices.count(), choices.matches), (1, 0));
        assert!(choices.item(0).is_none());
        assert!(!choices.filter("n/a!"));
        assert!(choices.filter(""));
        assert_eq!((choices.count(), choices.matches), (7, 4));
        assert_eq!(choices.item(2).unwrap().provider, Some(1));
    }

    #[test]
    fn exact_target_cells_override_the_legacy_width_rule() {
        assert_eq!(cells(3, 900, 2.), 3);
        assert_eq!(cells(0, 0, 3.), 1);
        assert_eq!(cells(-1, 220, 2.), 2);
    }
}
