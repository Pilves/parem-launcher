use super::{ADD, Store, abandon, bind, store::Pending};
use crate::{MATCH, Obj, Result, Ui, WRAP, home, home_rules};
use jni::{
    JNIEnv,
    objects::{GlobalRef, JString, JValue},
};
use std::{cell::RefCell, rc::Rc};

const LIST: i32 = 3001;
const SPINNER: i32 = 3002;
const SEARCH: i32 = 3003;
const CLEAR: i32 = 3004;

struct Provider {
    info: GlobalRef,
    generated: Option<GlobalRef>,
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
) -> Result<Option<GlobalRef>> {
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
    Ok(Some(env.new_global_ref(preview)?))
}

fn load(
    env: &mut JNIEnv,
    ctx: &Obj,
    users: Vec<i32>,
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
    let store = Store::read(ui);
    if replace == ADD && !home_rules::widget_fits(store.ids.len() as i32, None, 0) {
        return home::message(ui, "max_widgets_reached");
    }
    let mut users = ui.state.profiles.clone();
    if !users.contains(&ui.state.user) {
        users.push(ui.state.user);
    }
    users.retain(|id| !ui.state.private_users.contains(id));
    let density = ui.state.density;
    let sdk = ui.state.sdk;
    ui.state.widgets.picker_generation = ui.state.widgets.picker_generation.wrapping_add(1);
    let generation = ui.state.widgets.picker_generation;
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
            move |env, ctx| match load(env, ctx, users, density, sdk) {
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
                for entry in &mut providers {
                    entry.app = ui
                        .state
                        .apps
                        .iter()
                        .find(|app| {
                            !app.private
                                && app.package == entry.package
                                && app.user == entry.profile
                        })
                        .map_or_else(|| entry.package.clone(), |app| app.label.clone());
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
                show(ui, providers, replace)
            },
        )
    })
}

#[derive(Clone)]
struct Item {
    label: String,
    provider: Option<usize>,
}

type Items = Rc<RefCell<Vec<Item>>>;

fn filtered(ui: &mut Ui, providers: &[Provider], query: &str) -> Vec<Item> {
    let term = query.trim().to_lowercase();
    let mut items = Vec::new();
    let mut last = None;
    let template = ui.s("widget_label_with_size");
    let work = ui.s("a11y_work_profile");
    for (i, provider) in providers.iter().enumerate() {
        let header = if provider.profile == ui.state.user {
            provider.app.clone()
        } else {
            format!("{} · {work}", provider.app)
        };
        let label = template
            .replace("%1$s", &provider.label)
            .replace("%2$d", &provider.cells.0.to_string())
            .replace("%3$d", &provider.cells.1.to_string());
        if !term.is_empty()
            && !header.to_lowercase().contains(&term)
            && !label.to_lowercase().contains(&term)
        {
            continue;
        }
        let key = (&provider.package, provider.profile);
        if last != Some(key) {
            items.push(Item {
                label: header,
                provider: None,
            });
            last = Some(key);
        }
        items.push(Item {
            label,
            provider: Some(i),
        });
    }
    if items.is_empty() {
        items.push(Item {
            label: ui.s("no_widgets_found"),
            provider: None,
        });
    }
    items
}

fn rows(ui: &mut Ui, list: &Obj, items: &Items, providers: &Rc<Vec<Provider>>) -> Result {
    let count = items.borrow().len() as i32;
    let items = items.clone();
    let providers = providers.clone();
    ui.adapter(list, count, move |ui, index, _| {
        let Some(item) = items.borrow().get(index as usize).cloned() else {
            return ui.text("", 16.);
        };
        let Some(i) = item.provider else {
            let label = ui.title(&item.label, 14.)?;
            ui.pad(&label, 4, 20, 4, 6)?;
            ui.color(&label, ui.state.muted)?;
            return Ok(label);
        };
        let column = ui.column()?;
        let label = ui.title(&item.label, 18.)?;
        ui.pad(&label, 4, 12, 4, 12)?;
        ui.add(&column, &label, MATCH, WRAP)?;
        // Resolve previews lazily for visible rows. An unavailable preview
        // never prevents picking a provider.
        if let Some(remote) = &providers[i].generated {
            match preview_image(ui, &column, remote.as_obj()) {
                Ok(()) => return Ok(column),
                Err(_) => ui.env.exception_clear()?,
            }
        }
        if preview(ui, &column, providers[i].info.as_obj()).is_err() {
            ui.env.exception_clear()?;
        }
        Ok(column)
    })
}

// A RemoteViews tree may contain buttons and PendingIntents. Draw it into a
// bounded bitmap without attaching that tree to the interactive picker row.
fn preview_image(ui: &mut Ui, column: &Obj, remote: &Obj) -> Result {
    let candidate = ui
        .env
        .call_method(
            remote,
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
    let view = ui.view("android/widget/ImageView")?;
    ui.env.call_method(
        &view,
        "setImageBitmap",
        "(Landroid/graphics/Bitmap;)V",
        &[(&bitmap).into()],
    )?;
    ui.add(column, &view, MATCH, ui.dp(96))
}

fn preview(ui: &mut Ui, column: &Obj, info: &Obj) -> Result {
    let image = ui
        .env
        .call_method(
            info,
            "loadPreviewImage",
            "(Landroid/content/Context;I)Landroid/graphics/drawable/Drawable;",
            &[
                JValue::Object(ui.activity),
                ((ui.state.density * 160.) as i32).into(),
            ],
        )?
        .l()?;
    if !image.is_null() {
        let view = ui.view("android/widget/ImageView")?;
        ui.env.call_method(
            &view,
            "setImageDrawable",
            "(Landroid/graphics/drawable/Drawable;)V",
            &[JValue::Object(&image)],
        )?;
        ui.add(column, &view, MATCH, ui.dp(96))?;
    }
    Ok(())
}

fn show(ui: &mut Ui, providers: Vec<Provider>, replace: i32) -> Result {
    ui.modal(|ui| {
        ui.raise(true, |ui, sheet| {
            let title = ui.s(if replace == ADD {
                "add_widget"
            } else {
                "swap_widget"
            });
            sheet.title(ui, &title)?;
            let providers = Rc::new(providers);
            let items = Rc::new(RefCell::new(filtered(ui, &providers, "")));
            let search = search_row(ui, &providers, &items)?;
            sheet.view(ui, &search)?;
            let list = ui.view("android/widget/ListView")?;
            ui.set_id(&list, LIST)?;
            ui.rows(|ui| rows(ui, &list, &items, &providers))?;
            ui.on_item_click(&list, move |ui, index| {
                let choice = items
                    .borrow()
                    .get(index as usize)
                    .and_then(|item| item.provider);
                if let Some(i) = choice {
                    ui.dismiss()?;
                    if !providers[i].visible(ui) {
                        return home::message(ui, "widget_unavailable");
                    }
                    bind(ui, providers[i].info.as_obj(), replace)?;
                }
                Ok(())
            })?;
            sheet.weighted(ui, &list)
        })?;
        focus_search(ui)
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
    *items.borrow_mut() = filtered(ui, providers, query);
    ui.rows(|ui| rows(ui, &list, items, providers))?;
    let version = serial.get().wrapping_add(1);
    serial.set(version);
    let serial = serial.clone();
    let count = items
        .borrow()
        .iter()
        .filter(|item| item.provider.is_some())
        .count();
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
    fn exact_target_cells_override_the_legacy_width_rule() {
        assert_eq!(cells(3, 900, 2.), 3);
        assert_eq!(cells(0, 0, 3.), 1);
        assert_eq!(cells(-1, 220, 2.), 2);
    }
}
