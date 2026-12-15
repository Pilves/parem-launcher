//! The settings screen (SettingsFragment and the cards in ui/settings/). The
//! page is built from the row table in `table`; `sync` re-reads every value
//! from preferences after each change, after a sheet another module owns
//! closes, and on resume.
mod actions;
mod system;
mod table;

use crate::{MATCH, Obj, Page, Result, Ui, WRAP, documents};
use jni::objects::JValue;
use table::{Facts, Kind, Prefs, ROWS, Row, Shown, Sizes, Target, Text};

// View ids. A row is ROW + its table index, its value view VALUE + index.
const ROW: i32 = 4000;
const VALUE: i32 = 4100;
const SCROLL: i32 = 4200;
const QUIET_GROUP: i32 = 4201;
const QUIET_HINT: i32 = 4202;
const HISTORY_CLEAR: i32 = 4203;
const TRANSFER: i32 = 4204;
const LINKS: i32 = 4205;
const APP_INFO: i32 = 4206;
const WALLPAPER_SOURCE: i32 = 4207;

// android.view.Gravity
const CENTER_VERTICAL: i32 = 16;
const CENTER_HORIZONTAL: i32 = 1;
const END_CENTER: i32 = table::END | CENTER_VERTICAL;
const GONE: i32 = 8;

#[derive(Default)]
pub(crate) struct State {
    /// The scroll offset when a row opened another page, restored on return.
    scroll: Option<i32>,
    /// An omnibox destination, consumed by the next render.
    anchor: Option<Target>,
    /// removeActiveAdmin finishes later, so isAdminActive can still say true.
    admin_removed: bool,
    // Keep only the rendered values for this screen, never a reference to a view.
    rows: Vec<(usize, Binding)>,
}

pub(crate) fn render(ui: &mut Ui) -> Result {
    ui.state.settings.rows.reserve(ROWS.len());
    // Home usually cleared this hint before opening its menu.
    if ui.boolean("HOME_GUIDANCE_LONG_PRESS", true) {
        ui.set_boolean("HOME_GUIDANCE_LONG_PRESS", false)?;
    }
    // Set only for the silent-app pick that may have just returned here
    ui.state.picker_include_hidden = false;
    ui.state.settings.admin_removed = false;
    // A restyle keeps the place; a return from a picker restores it
    let old = ui.find(SCROLL)?;
    let saved = ui.state.settings.scroll.take();
    let scroll = if old.is_null() {
        saved.unwrap_or(0)
    } else {
        ui.env.call_method(&old, "getScrollY", "()I", &[])?.i()?
    };
    let layout = Layout::read(ui)?;
    let fresh = old.is_null() && saved.is_none() && ui.state.settings.anchor.is_none();
    let count = first_cards(ui, &layout, fresh)?;
    let page = page(ui, &layout, count)?;
    ui.show(&page)?;
    if count < table::CARDS.len() {
        // Queue one append after the first layout. This callback belongs to
        // this screen, so leaving or rebuilding it cancels any pending work.
        after_layout(ui, 0, move |ui, scroll| {
            let column = ui
                .env
                .call_method(scroll, "getChildAt", "(I)Landroid/view/View;", &[0.into()])?
                .l()?;
            // A picker or a system callback may have changed a row meanwhile.
            let layout = Layout::read(ui)?;
            cards(ui, &column, &layout, count..table::CARDS.len())
        })?;
    } else if let Some(target) = ui.state.settings.anchor.take() {
        after_layout(ui, 0, move |ui, view| reveal(ui, view, target))?;
    } else if scroll > 0 {
        after_layout(ui, 0, move |ui, view| scroll_to(ui, view, scroll))?;
    }
    // Focus and limit sheets rank apps by today's usage. The worker and
    // its delivery both recheck access if it changes during this render.
    if layout.facts.usage {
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
    /// Opens settings at the row an omnibox search named. A key this page
    /// has no row for leaves it at the top.
    pub(crate) fn open_setting(&mut self, key: &str) -> Result {
        self.state.settings.anchor = table::target(key);
        self.state.settings.scroll = None;
        if self.state.page == Page::Settings {
            self.refresh()
        } else {
            self.open_settings()
        }
    }
}

fn facts(ui: &mut Ui) -> Result<Facts> {
    let double_tap_app = if ui.int("DOUBLE_TAP_ACTION", table::LOCK_SCREEN) == table::OPEN_APP {
        let package = ui.string("DOUBLE_TAP_APP_PACKAGE");
        system::app_label(ui, &package)?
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
    quiet_hint: Option<table::Quiet>,
}

impl Binding {
    fn read(ui: &mut Ui, row: Row, facts: &Facts) -> Result<Self> {
        let owned = owned_value(ui, row)?;
        let p = Prefs(&ui.state.prefs.values);
        let shown = owned.or_else(|| table::value(row, p, facts));
        Ok(Self {
            visible: table::visible(row, p, facts),
            checked: table::switch_on(row, p, facts),
            quiet_hint: (row == Row::Quiet).then_some(facts.quiet),
            accent: shown.as_ref().is_some_and(|s| s.accent),
            text: shown.map(|s| resolve(ui, &s.text)),
        })
    }
}

fn quiet_hint(ui: &mut Ui, quiet: table::Quiet) -> Option<String> {
    match quiet {
        table::Quiet::Off => None,
        table::Quiet::NeedsAccess => Some(crate::services::access_text(
            ui,
            "quiet_card_needs_access",
            " ",
        )),
        table::Quiet::On => Some(ui.s("quiet_card_hint")),
    }
}

/// Re-reads every row from preferences and the system (the cards' populate functions).
fn sync(ui: &mut Ui) -> Result {
    if ui.state.page != Page::Settings {
        return Ok(());
    }
    let facts = facts(ui)?;
    // The staged render can still be building the remaining cards. Only look
    // up a view if it exists and something displayed or spoken has changed.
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
        if let Some(quiet) = binding.quiet_hint {
            let hint = ui.find(QUIET_HINT)?;
            if !hint.is_null() {
                let text = quiet_hint(ui, quiet);
                set_visible(ui, &hint, text.is_some())?;
                ui.set_text(&hint, text.as_deref().unwrap_or_default())?;
            }
        }
        if spec.row == Row::SearchHistory {
            let clear = ui.find(HISTORY_CLEAR)?;
            if !clear.is_null() {
                set_visible(ui, &clear, binding.checked.unwrap_or_default())?;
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

/// Puts the searched row a third of the way down and fades it in once. The
/// row is the anchor's ancestor directly inside its card, so the quiet row
/// lands on the quiet group; a hidden row leaves the page at the top.
fn reveal(ui: &mut Ui, scroll: &Obj, target: Target) -> Result {
    let Target::Row(mut row) = target else {
        return actions::quiet_control(ui, target);
    };
    if row == Row::SetDefault {
        let top = ui.find(ROW + table::index(Row::SetDefaultTop) as i32)?;
        if !top.is_null() && ui.env.call_method(&top, "isShown", "()Z", &[])?.z()? {
            row = Row::SetDefaultTop;
        }
    }
    let id = match row {
        Row::Quiet => QUIET_GROUP,
        Row::Export | Row::Import => TRANSFER,
        Row::Github | Row::Privacy => LINKS,
        row => ROW + table::index(row) as i32,
    };
    let view = ui.find(id)?;
    if view.is_null() || !ui.env.call_method(&view, "isShown", "()Z", &[])?.z()? {
        return Ok(());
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
        ui.env
            .call_method(&view, "setAlpha", "(F)V", &[0.2f32.into()])?;
        let animator = ui
            .env
            .call_method(
                &view,
                "animate",
                "()Landroid/view/ViewPropertyAnimator;",
                &[],
            )?
            .l()?;
        let animator = ui
            .env
            .call_method(
                &animator,
                "alpha",
                "(F)Landroid/view/ViewPropertyAnimator;",
                &[1f32.into()],
            )?
            .l()?;
        // motion_medium
        let animator = ui
            .env
            .call_method(
                &animator,
                "setDuration",
                "(J)Landroid/view/ViewPropertyAnimator;",
                &[200i64.into()],
            )?
            .l()?;
        ui.env.call_method(&animator, "start", "()V", &[])?;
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

/// A fresh visit can draw the first screen before constructing offscreen
/// cards. Accessibility, e-ink, anchors and restoration need the full tree.
fn first_cards(ui: &mut Ui, layout: &Layout, fresh: bool) -> Result<usize> {
    let all = table::CARDS.len();
    if !fresh || ui.state.eink || !ui.state.resumed {
        return Ok(all);
    }
    let count = table::cards_for_display(ui.state.height, layout.sizes.gap, |dp| ui.dp(dp));
    if count == all {
        return Ok(all);
    }
    let manager = ui.service("accessibility")?;
    if manager.is_null() || ui.env.call_method(&manager, "isEnabled", "()Z", &[])?.z()? {
        return Ok(all);
    }
    Ok(count)
}

fn page<'j>(ui: &mut Ui<'_, 'j>, layout: &Layout, count: usize) -> Result<Obj<'j>> {
    let column = ui.column()?;
    ui.pad(&column, 0, 32, 0, 32)?;
    link(
        ui,
        &column,
        Row::SetDefaultTop,
        layout,
        [8, 20, 0, 8],
        CENTER_VERTICAL,
        false,
    )?;
    cards(ui, &column, layout, 0..count)?;

    let scroll = ui.scroll(&column)?;
    ui.set_id(&scroll, SCROLL)?;
    ui.pad(&scroll, layout.side, 0, layout.side, 0)?;
    let fade = ui.dp(48);
    for (method, value) in [
        ("setClipToPadding", false),
        ("setVerticalScrollBarEnabled", false),
        ("setVerticalFadingEdgeEnabled", true),
    ] {
        ui.env
            .call_method(&scroll, method, "(Z)V", &[value.into()])?;
    }
    ui.env
        .call_method(&scroll, "setFadingEdgeLength", "(I)V", &[fade.into()])?;
    // View.OVER_SCROLL_NEVER
    ui.env
        .call_method(&scroll, "setOverScrollMode", "(I)V", &[2.into()])?;
    // The layout's 8dp vertical margin around the scroller
    let root = ui.view("android/widget/FrameLayout")?;
    ui.pad(&root, 0, 8, 0, 8)?;
    ui.add(&root, &scroll, MATCH, MATCH)?;
    Ok(root)
}

fn cards(ui: &mut Ui, column: &Obj, layout: &Layout, range: std::ops::Range<usize>) -> Result {
    let sizes = &layout.sizes;
    let last = range.end == table::CARDS.len();
    for (heading, rows) in &table::CARDS[range] {
        let card = ui.column()?;
        title(ui, &card, heading, sizes)?;
        for &row in *rows {
            match row {
                Row::LockMethod => {
                    link(ui, &card, row, layout, [8, 12, 0, 0], CENTER_VERTICAL, true)?
                }
                Row::Quiet => {
                    let group = ui.column()?;
                    ui.set_id(&group, QUIET_GROUP)?;
                    value_row(ui, &group, row, layout)?;
                    let text = quiet_hint(ui, layout.facts.quiet);
                    let hint = ui.text(text.as_deref().unwrap_or_default(), sizes.small)?;
                    ui.set_id(&hint, QUIET_HINT)?;
                    ui.color(&hint, ui.state.muted)?;
                    ui.pad(&hint, 0, 4, 0, 4)?;
                    if text.is_none() {
                        set_visible(ui, &hint, false)?;
                    }
                    place(ui, &group, &hint, MATCH, WRAP, 0.0, [8, 0, 24, 0])?;
                    place(ui, &card, &group, MATCH, WRAP, 0.0, [0; 4])?;
                }
                Row::AutoKeyboard => {
                    value_row(ui, &card, row, layout)?;
                    let text = ui.s("keyboard_caption");
                    let caption = ui.text(&text, sizes.caption)?;
                    ui.color(&caption, ui.state.muted)?;
                    place(ui, &card, &caption, MATCH, WRAP, 0.0, [8, 0, 0, 0])?;
                }
                _ => value_row(ui, &card, row, layout)?,
            }
        }
        place(ui, column, &card, MATCH, WRAP, 0.0, [12, sizes.gap, 12, 0])?;
        ui.env.delete_local_ref(card)?;
    }
    if last {
        backup(ui, column, layout)?;
    }
    Ok(())
}

/// The backup and about section, which is not a card.
fn backup(ui: &mut Ui, parent: &Obj, layout: &Layout) -> Result {
    let section = ui.column()?;
    let header = ui.view("android/widget/FrameLayout")?;
    let text = ui.s("settings_backup_section");
    let heading = ui.text(&text, layout.sizes.large)?;
    ui.env
        .call_method(&heading, "setAccessibilityHeading", "(Z)V", &[true.into()])?;
    frame_place(ui, &header, &heading, WRAP, WRAP, table::START, 8)?;
    let info = ui.view("android/widget/ImageView")?;
    ui.set_id(&info, APP_INFO)?;
    let text = ui.s("a11y_app_info");
    ui.describe(&info, &text)?;
    ui.pad(&info, 12, 12, 12, 12)?;
    icon(ui, &info, "ic_info")?;
    ui.touchable(&info)?;
    ui.on_click(&info, system::app_info)?;
    let target = ui.dp(48);
    frame_place(ui, &header, &info, target, target, END_CENTER, 0)?;
    place(ui, &section, &header, MATCH, WRAP, 0.0, [0, 8, 0, 0])?;

    link(
        ui,
        &section,
        Row::SetDefault,
        layout,
        [8, 20, 0, 8],
        CENTER_VERTICAL,
        false,
    )?;
    link(
        ui,
        &section,
        Row::About,
        layout,
        [8, 12, 0, 8],
        table::CENTER,
        false,
    )?;
    let transfer = ui.row()?;
    ui.set_id(&transfer, TRANSFER)?;
    link(
        ui,
        &transfer,
        Row::Export,
        layout,
        [0, 0, 24, 0],
        CENTER_VERTICAL,
        false,
    )?;
    link(
        ui,
        &transfer,
        Row::Import,
        layout,
        [0; 4],
        CENTER_VERTICAL,
        false,
    )?;
    place(ui, &section, &transfer, MATCH, WRAP, 0.0, [8, 4, 0, 8])?;
    value_row(ui, &section, Row::CrashReports, layout)?;
    let links = ui.row()?;
    ui.set_id(&links, LINKS)?;
    ui.gravity(&links, CENTER_HORIZONTAL)?;
    for row in [Row::Github, Row::Privacy] {
        link(ui, &links, row, layout, [0; 4], CENTER_VERTICAL, false)?;
        let view = ui.find_in(&links, ROW + table::index(row) as i32)?;
        ui.pad(&view, 10, 10, 10, 10)?;
        ui.env
            .call_method(&view, "setMaxLines", "(I)V", &[1.into()])?;
        let end = ui
            .env
            .get_static_field(
                "android/text/TextUtils$TruncateAt",
                "END",
                "Landroid/text/TextUtils$TruncateAt;",
            )?
            .l()?;
        ui.env.call_method(
            &view,
            "setEllipsize",
            "(Landroid/text/TextUtils$TruncateAt;)V",
            &[JValue::Object(&end)],
        )?;
    }
    place(ui, &section, &links, MATCH, WRAP, 0.0, [0, 20, 0, 0])?;
    place(ui, parent, &section, MATCH, WRAP, 0.0, [12, 0, 12, 0])
}

/// A settings row: title on the left, the value in bold on the right, the
/// whole row one tap target and one TalkBack stop (SettingsRow style).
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

    // The daily wallpaper title is its own button: it opens the photo's source
    let label = if row == Row::DailyWallpaper {
        ui.button(&title, sizes.small)?
    } else {
        ui.text(&title, sizes.small)?
    };
    ui.pad(&label, 0, 8, 0, 8)?;
    if row == Row::DailyWallpaper {
        ui.set_id(&label, WALLPAPER_SOURCE)?;
        let text = ui.s("a11y_wallpaper_source");
        ui.describe(&label, &text)?;
        ui.gravity(&label, CENTER_VERTICAL)?;
        ui.on_click(&label, actions::wallpaper_source)?;
    } else {
        silent(ui, &label)?;
    }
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
    if row == Row::SearchHistory {
        let column = ui.column()?;
        let text = ui.s("search_history_clear");
        let clear = ui.button(&text, sizes.small)?;
        ui.set_id(&clear, HISTORY_CLEAR)?;
        ui.gravity(&clear, END_CENTER)?;
        ui.pad(&clear, 8, 8, 8, 8)?;
        if !ui.boolean("OMNIBOX_HISTORY_ENABLED", false) {
            set_visible(ui, &clear, false)?;
        }
        ui.on_click(&clear, actions::clear_history)?;
        ui.add(&column, &clear, MATCH, WRAP)?;
        ui.pad(&value, 8, 8, 8, 8)?;
        ui.add(&column, &value, MATCH, WRAP)?;
        place(ui, &view, &column, 0, WRAP, 1.0, [0, 0, 4, 0])?;
    } else {
        let start = if matches!(row, Row::HomeApps | Row::TextSize | Row::Font) {
            24
        } else {
            8
        };
        ui.pad(&value, start, 8, 8, 8)?;
        place(ui, &view, &value, 0, WRAP, 1.0, [0, 0, 4, 0])?;
    }

    ui.on_click(&view, move |ui| {
        save_scroll(ui)?;
        actions::click(ui, row)
    })?;
    if matches!(row, Row::Alignment | Row::Theme | Row::DailyWallpaper) {
        ui.on_long(&view, move |ui| {
            save_scroll(ui)?;
            actions::long_click(ui, row)
        })?;
    }
    let (start, top, bottom) = table::margins(row);
    place(ui, parent, &view, MATCH, WRAP, 0.0, [start, top, 0, bottom])?;
    ui.state.settings.rows.push((i as usize, binding));
    // Built once per row of the page; the views live on in the hierarchy
    for local in [view, label, value] {
        ui.env.delete_local_ref(local)?;
    }
    Ok(())
}

/// A text button (MotionTextView with TextSmall); ui.button makes it 48dp tall.
#[allow(clippy::too_many_arguments)]
fn link(
    ui: &mut Ui,
    parent: &Obj,
    row: Row,
    layout: &Layout,
    margins: [i32; 4],
    gravity: i32,
    full_width: bool,
) -> Result {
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
    ui.gravity(&view, gravity)?;
    if row == Row::LockMethod {
        ui.pad(&view, 0, 8, 0, 8)?;
    }
    ui.on_click(&view, move |ui| {
        save_scroll(ui)?;
        actions::click(ui, row)
    })?;
    place(
        ui,
        parent,
        &view,
        if full_width { MATCH } else { WRAP },
        WRAP,
        0.0,
        margins,
    )?;
    ui.state.settings.rows.push((i, binding));
    ui.env.delete_local_ref(view)
}

/// A card heading: TextLarge, an accessibility heading.
fn title(ui: &mut Ui, parent: &Obj, key: &str, sizes: &Sizes) -> Result {
    let text = ui.s(key);
    let view = ui.title(&text, sizes.large)?;
    ui.env
        .call_method(&view, "setAccessibilityHeading", "(Z)V", &[true.into()])?;
    place(ui, parent, &view, WRAP, WRAP, 0.0, [8, 12, 0, 0])
}

/// One gesture-letter line: the letter and its app as a button, and a 48dp
/// clear button that grows into the row's padding. Returns (label, clear, row).
#[allow(clippy::type_complexity)]
fn letter_row<'j>(
    ui: &mut Ui<'_, 'j>,
    text: &str,
    clear: Option<&str>,
) -> Result<(Obj<'j>, Option<Obj<'j>>, Obj<'j>)> {
    let row = ui.row()?;
    ui.gravity(&row, CENTER_VERTICAL)?;
    // Baseline alignment would size the row by the button's baseline
    ui.env
        .call_method(&row, "setBaselineAligned", "(Z)V", &[false.into()])?;
    ui.pad(&row, 24, 14, 24, 14)?;
    let label = ui.button(text, 16.0)?;
    // The Kotlin label is a plain TextView: the row's padding sets its height
    ui.env
        .call_method(&label, "setMinimumHeight", "(I)V", &[0.into()])?;
    place(ui, &row, &label, 0, WRAP, 1.0, [0; 4])?;
    let button = match clear {
        Some(description) => {
            let button = ui.button("✕", 16.0)?;
            ui.color(&button, ui.state.muted)?;
            ui.describe(&button, description)?;
            ui.gravity(&button, table::CENTER)?;
            ui.env
                .call_method(&button, "setMinimumWidth", "(I)V", &[ui.dp(48).into()])?;
            place(ui, &row, &button, WRAP, WRAP, 0.0, [0, -14, -18, -14])?;
            Some(button)
        }
        None => None,
    };
    Ok((label, button, row))
}

// --- View plumbing the shared Ui API does not cover ---

impl<'j> Ui<'_, 'j> {
    fn find_in(&mut self, parent: &Obj, id: i32) -> Result<Obj<'j>> {
        self.env
            .call_method(
                parent,
                "findViewById",
                "(I)Landroid/view/View;",
                &[id.into()],
            )?
            .l()
    }
}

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

/// FrameLayout child with a gravity and a start margin in dp.
fn frame_place(
    ui: &mut Ui,
    parent: &Obj,
    child: &Obj,
    w: i32,
    h: i32,
    gravity: i32,
    start: i32,
) -> Result {
    let params = ui.env.new_object(
        "android/widget/FrameLayout$LayoutParams",
        "(III)V",
        &[w.into(), h.into(), gravity.into()],
    )?;
    ui.env
        .call_method(&params, "setMarginStart", "(I)V", &[ui.dp(start).into()])?;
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

/// An app drawable by name, tinted with the text colour.
fn icon(ui: &mut Ui, view: &Obj, name: &str) -> Result {
    let res = ui
        .env
        .call_method(
            ui.activity,
            "getResources",
            "()Landroid/content/res/Resources;",
            &[],
        )?
        .l()?;
    let package = system::package(ui)?;
    let (name, kind, package) = (ui.js(name)?, ui.js("drawable")?, ui.js(&package)?);
    let id = ui
        .env
        .call_method(
            &res,
            "getIdentifier",
            "(Ljava/lang/String;Ljava/lang/String;Ljava/lang/String;)I",
            &[(&name).into(), (&kind).into(), (&package).into()],
        )?
        .i()?;
    if id == 0 {
        return Ok(());
    }
    ui.env
        .call_method(view, "setImageResource", "(I)V", &[id.into()])?;
    let tint = ui
        .env
        .call_static_method(
            "android/content/res/ColorStateList",
            "valueOf",
            "(I)Landroid/content/res/ColorStateList;",
            &[ui.state.fg.into()],
        )?
        .l()?;
    ui.env
        .call_method(
            view,
            "setImageTintList",
            "(Landroid/content/res/ColorStateList;)V",
            &[(&tint).into()],
        )?
        .v()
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
            quiet_hint: None,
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
            Binding {
                quiet_hint: Some(table::Quiet::NeedsAccess),
                ..row()
            },
        ] {
            assert!(row() != changed);
        }
    }
}
