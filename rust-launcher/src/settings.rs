//! Render one Settings level at a time, keeping row IDs and search aliases stable.
mod navigation;
use navigation::Entry;
mod actions;
mod system;
mod table;

use crate::{
    MATCH, Obj, Page, Result, Ui, WRAP, documents,
    sheet::{align_start, set_summary},
};

pub(crate) use table::action_label;
use table::{Facts, Kind, Prefs, ROWS, Row, Shown, Sizes, Target, Text};

// View ids. A row is ROW + its table index, its value view VALUE + index.
const ROW: i32 = 4000;
const VALUE: i32 = 4100;
const SCROLL: i32 = 4200;
// android.view.Gravity
const CENTER_VERTICAL: i32 = 16;

const END_CENTER: i32 = table::END | CENTER_VERTICAL;
const GONE: i32 = 8;

#[derive(Default)]
pub(crate) struct State {
    pub(super) level: usize,
    // Returning from a search should go back to the drawer at this level.
    pub(super) start: usize,
    pub(super) return_search: Option<(i32, String)>,
    restore_focus: Option<usize>,
    /// The scroll offset when a row opened another page, restored on return.
    scroll: Option<i32>,
    /// The level on screen, or behind the page a row opened.
    shown: Option<usize>,
    /// An omnibox destination, consumed by the next render.
    anchor: Option<Target>,
    /// removeActiveAdmin finishes later, so isAdminActive can still say true.
    admin_removed: bool,
    // Keep only the rendered values for this screen, never a reference to a view.
    rows: Vec<(usize, Binding)>,
}

pub(crate) fn render(ui: &mut Ui) -> Result {
    ui.state.settings.rows.reserve(4);
    // Home usually cleared this hint before opening its menu.
    if ui.boolean("HOME_GUIDANCE_LONG_PRESS", true) {
        ui.set_boolean("HOME_GUIDANCE_LONG_PRESS", false)?;
    }
    // Set only for the silent-app pick that may have just returned here
    ui.state.picker_include_hidden = false;
    ui.state.settings.admin_removed = false;
    // A restyle keeps the place; a return from a picker restores it
    let level = ui.state.settings.level;
    if ui.state.settings.shown.replace(level) == Some(level) {
        save_scroll(ui)?;
    }
    let scroll = ui.state.settings.scroll.take().unwrap_or_default();
    let layout = Layout::read(ui)?;
    let page = page(ui, &layout)?;
    ui.show(&page)?;
    if let Some(level) = ui.state.settings.restore_focus.take() {
        let view = ui.find(4300 + level as i32)?;
        if !view.is_null() {
            ui.env.call_method(&view, "requestFocus", "()Z", &[])?;
        }
    }
    if let Some(target) = ui.state.settings.anchor.take() {
        after_layout(ui, 0, move |ui, view| reveal(ui, view, target))?;
    } else if scroll > 0 {
        after_layout(ui, 0, move |ui, view| scroll_to(ui, view, scroll))?;
    }
    // Focus and limit sheets rank apps by today's usage. The worker and
    // its delivery both recheck access if it changes during this render.
    if layout.facts.usage && navigation::group(ui.state.settings.level).0 == "settings_calm_section"
    {
        ui.read_usage(|_, _| Ok(()))?;
    }
    Ok(())
}

/// Values set in system settings or another app while this page was away.
pub(crate) fn resume(ui: &mut Ui) -> Result {
    if ui.state.page != Page::Settings {
        return Ok(());
    }
    ui.state.settings.admin_removed = false;
    sync(ui)
}

impl<'j> Ui<'_, 'j> {
    /// Opens settings at the topic or the row an omnibox search named. A key
    /// this page has neither for leaves it at the top.
    pub(crate) fn open_setting(&mut self, key: &str) -> Result {
        // The one row that is a report. Back from it returns to the search.
        if key == "menu_week" {
            return self.screen_time();
        }
        let (level, anchor) = match navigation::topic(key) {
            Some(level) => (level, None),
            None => table::target(key)
                .map(navigation::destination)
                .unwrap_or_default(),
        };
        let return_search = (self.state.page == Page::Drawer).then(|| {
            let (open, query) = self.state.drawer.saved_search();
            (open, query.to_owned())
        });
        self.state.settings = State {
            level,
            start: level,
            anchor,
            return_search,
            ..Default::default()
        };
        self.go(Page::Settings)
    }
}

pub(super) fn back(ui: &mut Ui) -> Result<bool> {
    let level = ui.state.settings.level;
    if level == ui.state.settings.start {
        return Ok(false);
    }
    let Some(parent) = navigation::parent(Entry::Group(navigation::group(level).0)) else {
        return Ok(false);
    };
    ui.state.settings.level = parent;
    ui.state.settings.restore_focus = Some(level);
    ui.state.settings.scroll = None;
    ui.refresh()?;
    Ok(true)
}

fn facts(ui: &mut Ui) -> Result<Facts> {
    let double_tap_app = if ui.int("DOUBLE_TAP_ACTION", table::LOCK_SCREEN) == table::OPEN_APP {
        let package = ui.string("DOUBLE_TAP_APP_PACKAGE");
        let name = ui.saved_label(&package, &ui.string("DOUBLE_TAP_APP_USER"));
        if name.is_some() {
            name
        } else {
            system::app_label(ui, &package)?
        }
    } else {
        None
    };
    let admin = !ui.state.settings.admin_removed && system::admin(ui)?;
    let contacts = system::permission(ui, "android.permission.READ_CONTACTS")?;
    // A permission revoked in system settings turns the switch off for real.
    if !contacts && ui.boolean("CONTACT_SEARCH_ENABLED", false) {
        ui.set_boolean("CONTACT_SEARCH_ENABLED", false)?;
    }
    Ok(Facts {
        usage: ui.usage_granted(),
        default_home: ui.is_default_home(),
        rtl: system::rtl(ui)?,
        lock_service: system::lock_service(ui)?,
        admin,
        quiet: system::quiet(ui)?,
        contacts,
        hidden_apps: table::hidden_count(
            &ui.state.apps,
            &ui.strings("HIDDEN_APPS"),
            ui.state.user,
            ui.state.apps_ready,
        ),
        double_tap_app,
    })
}

fn resolve(ui: &mut Ui, text: &Text) -> String {
    match text {
        Text::Res(key) => ui.s(key),
        Text::Plain(text) => text.clone(),
        Text::AtBottom(side) => {
            let side = ui.s(side);
            ui.s("alignment_at_bottom").replace("%1$s", &side)
        }
    }
}

/// Rows whose text the module behind them computes, so each text has one source.
fn owned_value(ui: &mut Ui, row: Row) -> Result<Option<Shown>> {
    let (text, accent) = match row {
        Row::AppLimits => ui.limits_row(),
        Row::Focus => (ui.focus_row(), false),
        Row::Grayscale => ui.grayscale_row(),
        Row::Weather => (ui.weather_summary(), false),
        Row::Theme => (ui.theme_summary(), false),
        Row::Font => (documents::font_summary(ui)?, false),
        _ => return Ok(None),
    };
    Ok(Some(Shown {
        text: Text::Plain(text),
        accent,
    }))
}

/// The same values drive new rows and later changes. A new page can bind
/// its views directly, without searching the hierarchy again after show().
#[derive(PartialEq, Eq)]
struct Binding {
    visible: bool,
    text: Option<String>,
    accent: bool,
    checked: Option<bool>,
}

impl Binding {
    fn read(ui: &mut Ui, row: Row, facts: &Facts) -> Result<Self> {
        let owned = owned_value(ui, row)?;
        let p = Prefs(&ui.state.prefs.values);
        let shown = owned.or_else(|| table::value(row, p, facts));
        Ok(Self {
            visible: table::visible(row, p, facts),
            checked: table::switch_on(row, p, facts),

            accent: shown.as_ref().is_some_and(|s| s.accent),
            text: shown.map(|s| resolve(ui, &s.text)),
        })
    }
}

/// The saved Dim wallpaper choice. None is Automatic.
pub(crate) fn dim_choice(ui: &Ui) -> Option<bool> {
    table::dim_choice(Prefs(&ui.state.prefs.values))
}

fn sync(ui: &mut Ui) -> Result {
    if ui.state.page != Page::Settings {
        return Ok(());
    }
    let facts = facts(ui)?;
    for slot in 0..ui.state.settings.rows.len() {
        let i = ui.state.settings.rows[slot].0;
        let spec = &ROWS[i];
        let binding = Binding::read(ui, spec.row, &facts)?;
        if binding == ui.state.settings.rows[slot].1 {
            continue;
        }
        let view = ui.find(ROW + i as i32)?;
        if view.is_null() {
            continue;
        }
        set_visible(ui, &view, binding.visible)?;
        if let Some(text) = &binding.text {
            if spec.kind == Kind::Link {
                ui.set_text(&view, text)?;
            } else {
                let label = ui.find(VALUE + i as i32)?;
                if !label.is_null() {
                    ui.set_text(&label, text)?;
                    ui.color(
                        &label,
                        if binding.accent {
                            ui.state.accent
                        } else {
                            ui.state.fg
                        },
                    )?;
                }
                ui.env.delete_local_ref(label)?;
                state_description(ui, &view, spec.title, text, binding.checked)?;
            }
        }
        ui.env.delete_local_ref(view)?;
        ui.state.settings.rows[slot].1 = binding;
    }
    Ok(())
}

/// The same single spoken row carries its Android switch role and the
/// current preference. Picker and link rows keep their ordinary semantics.
#[unsafe(export_name = "Java_com_parem_launcher_rust_SwitchRow_initInfo")]
pub extern "system" fn switch_info<'j>(
    env: jni::JNIEnv<'j>,
    _delegate: Obj<'j>,
    view: Obj<'j>,
    info: Obj<'j>,
) {
    crate::bridge::guard(env, "switch accessibility", |env| {
        let checked = env.call_method(view, "isActivated", "()Z", &[])?.z()?;
        let class = env.new_string("android.widget.Switch")?;
        env.call_method(
            &info,
            "setClassName",
            "(Ljava/lang/CharSequence;)V",
            &[(&class).into()],
        )?;
        env.call_method(&info, "setCheckable", "(Z)V", &[true.into()])?;
        env.call_method(info, "setChecked", "(Z)V", &[checked.into()])?;
        Ok(())
    });
}

fn state_description(
    ui: &mut Ui,
    view: &Obj,
    title_key: &str,
    text: &str,
    switch: Option<bool>,
) -> Result {
    if let Some(checked) = switch {
        ui.env
            .call_method(view, "setActivated", "(Z)V", &[checked.into()])?;
    }
    if ui.state.sdk >= 30 {
        let text = ui.js(text)?;
        ui.env.call_method(
            view,
            "setStateDescription",
            "(Ljava/lang/CharSequence;)V",
            &[(&text).into()],
        )?;
        ui.env.delete_local_ref(text)
    } else {
        let title = ui.s(title_key);
        ui.describe(view, &format!("{title}, {text}"))
    }
}

impl State {
    pub(super) fn clear_rows(&mut self) {
        self.rows.clear();
    }

    pub(super) fn restore_scroll(&mut self, y: i32) {
        self.scroll = Some(y);
    }
}

pub(super) fn scroll_position(ui: &mut Ui) -> Result<i32> {
    save_scroll(ui)?;
    Ok(ui.state.settings.scroll.unwrap_or_default())
}

fn save_scroll(ui: &mut Ui) -> Result {
    let scroll = ui.find(SCROLL)?;
    if !scroll.is_null() {
        let y = ui.env.call_method(&scroll, "getScrollY", "()I", &[])?.i()?;
        ui.state.settings.scroll = Some(y);
    }
    Ok(())
}

/// Runs `f` once the page has been laid out, so offsets are real.
fn after_layout(
    ui: &mut Ui,
    tries: u32,
    f: impl Fn(&mut Ui, &Obj) -> Result + Clone + 'static,
) -> Result {
    ui.after(if tries == 0 { 0 } else { 16 }, move |ui| {
        let scroll = ui.find(SCROLL)?;
        if scroll.is_null() {
            return Ok(());
        }
        if !ui.env.call_method(&scroll, "isLaidOut", "()Z", &[])?.z()? && tries < 30 {
            return after_layout(ui, tries + 1, f.clone());
        }
        f(ui, &scroll)
    })
}

fn scroll_to(ui: &mut Ui, scroll: &Obj, y: i32) -> Result {
    ui.env
        .call_method(scroll, "scrollTo", "(II)V", &[0.into(), y.into()])?
        .v()
}

fn reveal(ui: &mut Ui, scroll: &Obj, target: Target) -> Result {
    let mut row = match target {
        Target::Row(row) => row,
        _ if system::quiet_on(ui)? => return actions::quiet_control(ui, target),
        // Both controls belong to the filter. While it is off, point at the
        // row that turns it on instead of starting its setup unannounced.
        _ => Row::Quiet,
    };
    if row == Row::SetDefault {
        let top = ui.find(ROW + table::index(Row::SetDefaultTop) as i32)?;
        if !top.is_null() && ui.env.call_method(&top, "isShown", "()Z", &[])?.z()? {
            row = Row::SetDefaultTop;
        }
    }
    let id = ROW + table::index(row) as i32;
    let view = ui.find(id)?;
    if view.is_null() || !ui.env.call_method(&view, "isShown", "()Z", &[])?.z()? {
        return Ok(());
    }
    // Search may open a passive editor, never perform the action itself.
    if matches!(
        row,
        Row::TextSize
            | Row::Font
            | Row::Theme
            | Row::Focus
            | Row::AppLimits
            | Row::Alignment
            | Row::HomeApps
            | Row::WidgetPlacement
            | Row::DateTime
            | Row::DimWallpaper
            | Row::SwipeLeft
            | Row::SwipeRight
            | Row::SwipeDown
            | Row::DoubleTap
            | Row::ScreenTime
    ) {
        return actions::click(ui, row);
    }
    let rect = ui.env.new_object("android/graphics/Rect", "()V", &[])?;
    ui.env.call_method(
        &view,
        "getDrawingRect",
        "(Landroid/graphics/Rect;)V",
        &[(&rect).into()],
    )?;
    ui.env.call_method(
        scroll,
        "offsetDescendantRectToMyCoords",
        "(Landroid/view/View;Landroid/graphics/Rect;)V",
        &[(&view).into(), (&rect).into()],
    )?;
    let top = ui.env.get_field(&rect, "top", "I")?.i()?;
    let height = ui.env.call_method(scroll, "getHeight", "()I", &[])?.i()?;
    scroll_to(ui, scroll, (top - height / 3).max(0))?;
    if !ui.still()? {
        // Highlight the jump target without hiding its label on arrival.
        ui.env
            .call_method(&view, "setAlpha", "(F)V", &[0.8f32.into()])?;
        ui.fade_to(&view, 1.)?;
    }
    Ok(())
}

// --- Building the page (fragment_settings.xml) ---

struct Layout {
    sizes: Sizes,
    side: i32,
    facts: Facts,
}

impl Layout {
    fn read(ui: &mut Ui) -> Result<Self> {
        let density = ui.state.density.max(0.1);
        let width = (ui.state.width as f32 / density) as i32;
        let height = (ui.state.height as f32 / density) as i32;
        Ok(Self {
            sizes: table::sizes(width, height),
            side: table::side_padding(width, height),
            facts: facts(ui)?,
        })
    }
}

fn page<'j>(ui: &mut Ui<'_, 'j>, layout: &Layout) -> Result<Obj<'j>> {
    let column = ui.column()?;
    ui.pad(&column, 20, layout.sizes.gap, 20, layout.sizes.gap)?;
    let (heading, entries) = navigation::group(ui.state.settings.level);
    if heading != navigation::ROOT {
        title(ui, &column, heading, &layout.sizes)?;
    }
    for &entry in entries {
        match entry {
            Entry::Setting(row) => {
                if table::spec_of(row).kind == Kind::Link {
                    if row == Row::SetDefault {
                        link(ui, &column, Row::SetDefaultTop, layout)?;
                    }
                    link(ui, &column, row, layout)?;
                } else {
                    value_row(ui, &column, row, layout)?;
                }
            }
            _ => {
                let key = match entry {
                    Entry::Group(key) => key,
                    Entry::Week => "menu_week",
                    Entry::Wallpaper => "menu_choose_wall",
                    Entry::AppInfo => "a11y_app_info",
                    _ => unreachable!(),
                };
                let label = ui.s(key);
                let view = ui.button(&label, layout.sizes.small)?;
                ui.gravity(&view, table::START | CENTER_VERTICAL)?;
                align_start(ui, &view)?;
                ui.pad(&view, 8, 14, 8, 14)?;
                if let Entry::Group(name) = entry {
                    if let Some(hint) = navigation::hint(name) {
                        let hint = ui.s(hint);
                        set_summary(ui, &view, &label, &hint)?;
                    }
                    ui.set_id(&view, 4300 + navigation::index(name) as i32)?;
                }
                ui.on_click(&view, move |ui| match entry {
                    Entry::Group(name) => {
                        ui.state.settings.level = navigation::index(name);
                        ui.state.settings.scroll = None;
                        ui.refresh()
                    }
                    Entry::Week => ui.screen_time(),
                    Entry::Wallpaper => actions::wallpaper(ui),
                    Entry::AppInfo => system::app_info(ui),
                    _ => unreachable!(),
                })?;
                ui.add(&column, &view, MATCH, WRAP)?;
            }
        }
    }
    let scroll = ui.scroll(&column)?;
    ui.set_id(&scroll, SCROLL)?;
    ui.pad(&scroll, layout.side, 0, layout.side, 0)?;
    Ok(scroll)
}

fn value_row(ui: &mut Ui, parent: &Obj, row: Row, layout: &Layout) -> Result {
    let i = table::index(row) as i32;
    let spec = &ROWS[i as usize];
    let sizes = &layout.sizes;
    let binding = Binding::read(ui, row, &layout.facts)?;
    let title = ui.s(spec.title);
    let view = ui.row()?;
    ui.set_id(&view, ROW + i)?;
    if !binding.visible {
        set_visible(ui, &view, false)?;
    }
    if ui.state.sdk >= 30 || binding.text.is_none() {
        ui.describe(&view, &title)?;
    }
    if let Some(text) = &binding.text {
        state_description(ui, &view, spec.title, text, binding.checked)?;
    }
    if spec.kind == Kind::Switch {
        let delegate = ui
            .env
            .new_object("com/parem/launcher/rust/SwitchRow", "()V", &[])?;
        ui.env.call_method(
            &view,
            "setAccessibilityDelegate",
            "(Landroid/view/View$AccessibilityDelegate;)V",
            &[(&delegate).into()],
        )?;
    }
    tappable(ui, &view)?;
    ui.env
        .call_method(&view, "setScreenReaderFocusable", "(Z)V", &[true.into()])?;
    if matches!(row, Row::SearchHistory | Row::AutoLaunch) {
        ui.gravity(&view, CENTER_VERTICAL)?;
    }

    let label = ui.text(&title, sizes.small)?;
    align_start(ui, &label)?;
    ui.pad(&label, 0, 8, 0, 8)?;
    silent(ui, &label)?;
    let gap = match row {
        Row::AppLimits
        | Row::Focus
        | Row::Grayscale
        | Row::Quiet
        | Row::Weather
        | Row::SwipeLeft
        | Row::SwipeRight
        | Row::SwipeDown
        | Row::DoubleTap
        | Row::GestureLetters => 8,
        _ => 0,
    };
    place(ui, &view, &label, 0, WRAP, 1.0, [8, 0, gap, 0])?;

    let value = ui.text(binding.text.as_deref().unwrap_or_default(), sizes.small)?;
    ui.set_id(&value, VALUE + i)?;
    if binding.accent {
        ui.color(&value, ui.state.accent)?;
    }
    bold(ui, &value)?;
    silent(ui, &value)?;
    ui.gravity(&value, END_CENTER)?;
    const VIEW_END: i32 = 6;
    ui.env
        .call_method(&value, "setTextAlignment", "(I)V", &[VIEW_END.into()])?;
    ui.pad(&value, 8, 8, 8, 8)?;
    // A short value leaves its space to the label. A long one gets half of
    // the row: the page less its padding and the margins in the row.
    let half = (ui.state.width - ui.dp(2 * (layout.side + 20) + 12)) / 2;
    ui.env
        .call_method(&value, "setMaxWidth", "(I)V", &[half.into()])?;
    place(ui, &view, &value, WRAP, WRAP, 0.0, [0, 0, 4, 0])?;
    ui.on_click(&view, move |ui| {
        save_scroll(ui)?;
        // Sorting without usage access would do nothing
        if row == Row::SortByUsage && !ui.usage_granted() {
            return ui.usage_access_sheet();
        }
        actions::click(ui, row)
    })?;
    let (top, bottom) = table::margins(row);
    place(ui, parent, &view, MATCH, WRAP, 0.0, [0, top, 0, bottom])?;
    ui.state.settings.rows.push((i as usize, binding));
    // Built once per row of the page; the views live on in the hierarchy
    for local in [view, label, value] {
        ui.env.delete_local_ref(local)?;
    }
    Ok(())
}

fn link(ui: &mut Ui, parent: &Obj, row: Row, layout: &Layout) -> Result {
    let binding = Binding::read(ui, row, &layout.facts)?;
    let view = match &binding.text {
        Some(text) => ui.button(text, layout.sizes.small)?,
        None => {
            let title = ui.s(table::spec_of(row).title);
            ui.button(&title, layout.sizes.small)?
        }
    };
    if !binding.visible {
        set_visible(ui, &view, false)?;
    }
    let i = table::index(row);
    ui.set_id(&view, ROW + i as i32)?;
    ui.gravity(&view, table::START | CENTER_VERTICAL)?;
    align_start(ui, &view)?;
    if row == Row::LockMethod {
        ui.pad(&view, 0, 8, 0, 8)?;
    }
    ui.on_click(&view, move |ui| {
        save_scroll(ui)?;
        actions::click(ui, row)
    })?;
    place(ui, parent, &view, MATCH, WRAP, 0.0, [8, 12, 0, 4])?;
    ui.state.settings.rows.push((i, binding));
    ui.env.delete_local_ref(view)
}

/// Name the current branch for heading navigation.
fn title(ui: &mut Ui, parent: &Obj, key: &str, sizes: &Sizes) -> Result {
    let text = ui.s(key);
    let view = ui.title(&text, sizes.large)?;
    ui.env
        .call_method(&view, "setAccessibilityHeading", "(Z)V", &[true.into()])?;
    place(ui, parent, &view, WRAP, WRAP, 0.0, [8, 12, 0, 0])
}

// --- View plumbing the shared Ui API does not cover ---

/// LinearLayout child with margins in dp: [start, top, end, bottom].
#[allow(clippy::too_many_arguments)]
fn place(
    ui: &mut Ui,
    parent: &Obj,
    child: &Obj,
    w: i32,
    h: i32,
    weight: f32,
    margins: [i32; 4],
) -> Result {
    if margins == [0; 4] {
        return if weight == 0. {
            ui.add(parent, child, w, h)
        } else {
            ui.weight(parent, child, w, h, weight)
        };
    }
    let params = ui.env.new_object(
        "android/widget/LinearLayout$LayoutParams",
        "(IIF)V",
        &[w.into(), h.into(), weight.into()],
    )?;
    let [start, top, end, bottom] = margins.map(|m| ui.dp(m));
    // Fresh layout params default to zero on every side. Keep nonzero
    // horizontal margins relative so Android still resolves them for RTL.
    if start != 0 {
        ui.env
            .call_method(&params, "setMarginStart", "(I)V", &[start.into()])?;
    }
    if end != 0 {
        ui.env
            .call_method(&params, "setMarginEnd", "(I)V", &[end.into()])?;
    }
    if top != 0 {
        ui.env.set_field(&params, "topMargin", "I", top.into())?;
    }
    if bottom != 0 {
        ui.env
            .set_field(&params, "bottomMargin", "I", bottom.into())?;
    }
    ui.env
        .call_method(
            parent,
            "addView",
            "(Landroid/view/View;Landroid/view/ViewGroup$LayoutParams;)V",
            &[child.into(), (&params).into()],
        )?
        .v()
}

fn set_visible(ui: &mut Ui, view: &Obj, visible: bool) -> Result {
    ui.env
        .call_method(
            view,
            "setVisibility",
            "(I)V",
            &[if visible { 0 } else { GONE }.into()],
        )?
        .v()
}

/// The label and value are silent: the row speaks for both.
fn silent(ui: &mut Ui, view: &Obj) -> Result {
    // View.IMPORTANT_FOR_ACCESSIBILITY_NO
    ui.env
        .call_method(view, "setImportantForAccessibility", "(I)V", &[2.into()])?
        .v()
}

/// TextSmallBold, keeping the user's font family.
fn bold(ui: &mut Ui, view: &Obj) -> Result {
    let face = ui
        .env
        .call_method(view, "getTypeface", "()Landroid/graphics/Typeface;", &[])?
        .l()?;
    ui.env
        .call_method(
            view,
            "setTypeface",
            "(Landroid/graphics/Typeface;I)V",
            &[(&face).into(), 1.into()],
        )?
        .v()
}

/// minHeight touch_target_min and the app's touch feedback.
fn tappable(ui: &mut Ui, view: &Obj) -> Result {
    ui.env.call_method(
        view,
        "setMinimumHeight",
        "(I)V",
        &[ui.dp(table::ROW_MIN_DP).into()],
    )?;
    ui.env
        .call_method(view, "setClickable", "(Z)V", &[true.into()])?;
    ui.env
        .call_method(view, "setFocusable", "(Z)V", &[true.into()])?;
    ui.touchable(view)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unchanged_text_alone_cannot_skip_a_row_update() {
        let row = || Binding {
            visible: true,
            text: Some("Status".into()),
            accent: false,
            checked: Some(false),
        };
        assert!(row() == row());
        for changed in [
            Binding {
                visible: false,
                ..row()
            },
            Binding {
                accent: true,
                ..row()
            },
            Binding {
                checked: Some(true),
                ..row()
            },
        ] {
            assert!(row() != changed);
        }
    }
}
