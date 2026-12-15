//! The settings screen (SettingsFragment and the cards in ui/settings/). The
//! page is built from the row table in `table`; `sync` re-reads every value
//! from preferences after each change, after a sheet another module owns
//! closes, and on resume.
mod actions;
mod system;
mod table;

use crate::{MATCH, Obj, Page, Result, Ui, WRAP, documents};
use jni::objects::JValue;
use table::{Facts, Kind, Prefs, ROWS, Row, Sizes, Target, Text};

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
const TIME_PICKER: i32 = 4208;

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
}

pub(crate) fn render(ui: &mut Ui) -> Result {
    ui.set_boolean("HOME_GUIDANCE_LONG_PRESS", false)?;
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
    let page = page(ui)?;
    ui.show(&page)?;
    sync(ui)?;
    // Focus and limit sheets rank apps by today's usage
    if ui.usage_granted() {
        ui.read_usage(|_, _| Ok(()))?;
    }
    let anchor = ui.state.settings.anchor.take();
    after_layout(ui, 0, move |ui| match anchor {
        Some(target) => reveal(ui, target),
        None => scroll_to(ui, scroll),
    })
}

/// Values set in system settings or another app while this page was away.
/// Codex: call from Ui::resume.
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
    let custom_font = custom_font_loads(ui)?;
    let double_tap_app = if ui.int("DOUBLE_TAP_ACTION", table::LOCK_SCREEN) == table::OPEN_APP {
        let package = ui.string("DOUBLE_TAP_APP_PACKAGE");
        system::app_label(ui, &package)?
    } else {
        None
    };
    let admin = !ui.state.settings.admin_removed && system::admin(ui)?;
    Ok(Facts {
        usage: ui.usage_granted(),
        default_home: ui.is_default_home(),
        rtl: system::rtl(ui)?,
        lock_service: system::lock_service(ui)?,
        admin,
        grayscale_granted: system::grayscale_granted(ui)?,
        quiet: system::quiet(ui)?,
        contacts: system::permission(ui, "android.permission.READ_CONTACTS")?,
        focus_active: ui.focus_active(),
        custom_font,
        hidden_apps: table::hidden_count(
            &ui.state.apps,
            &ui.strings("HIDDEN_APPS"),
            ui.state.user,
            ui.state.apps_ready,
        ),
        double_tap_app,
    })
}

fn custom_font_loads(ui: &mut Ui) -> Result<bool> {
    if table::font_choice(Prefs(&ui.state.prefs.values)) != table::CUSTOM_FONT {
        return Ok(false);
    }
    Ok(documents::font(ui)?.is_some())
}

fn resolve(ui: &mut Ui, text: &Text) -> String {
    match text {
        Text::Res(key) => ui.s(key),
        Text::Plain(text) => text.clone(),
        Text::Count(key, n) => ui.s(key).replace("%1$d", &n.to_string()),
        Text::AtBottom(side) => {
            let side = ui.s(side);
            ui.s("alignment_at_bottom").replace("%1$s", &side)
        }
    }
}

/// The value a row shows now, as text.
fn shown_text(ui: &mut Ui, row: Row) -> Result<String> {
    let facts = facts(ui)?;
    let shown = table::value(row, Prefs(&ui.state.prefs.values), &facts);
    Ok(shown.map(|s| resolve(ui, &s.text)).unwrap_or_default())
}

/// Re-reads every row from preferences and the system (the cards' populate functions).
fn sync(ui: &mut Ui) -> Result {
    let facts = facts(ui)?;
    // A permission revoked in system settings turns the switch off for real
    if ui.boolean("CONTACT_SEARCH_ENABLED", false) && !facts.contacts {
        ui.set_boolean("CONTACT_SEARCH_ENABLED", false)?;
    }
    for (i, spec) in ROWS.iter().enumerate() {
        let view = ui.find(ROW + i as i32)?;
        if view.is_null() {
            continue;
        }
        let p = Prefs(&ui.state.prefs.values);
        let (visible, shown, on) = (
            table::visible(spec.row, p, &facts),
            table::value(spec.row, p, &facts),
            table::switch_on(spec.row, p, &facts),
        );
        set_visible(ui, &view, visible)?;
        if let Some(shown) = shown {
            let text = resolve(ui, &shown.text);
            if spec.kind == Kind::Link {
                ui.set_text(&view, &text)?;
            } else {
                let label = ui.find(VALUE + i as i32)?;
                if !label.is_null() {
                    ui.set_text(&label, &text)?;
                    ui.color(
                        &label,
                        if shown.accent {
                            ui.state.accent
                        } else {
                            ui.state.fg
                        },
                    )?;
                }
                ui.env.delete_local_ref(label)?;
                let title = ui.s(spec.title);
                state_description(ui, &view, &title, &text, on)?;
            }
        }
        ui.env.delete_local_ref(view)?;
    }
    let hint = ui.find(QUIET_HINT)?;
    if !hint.is_null() {
        let text = match facts.quiet {
            table::Quiet::Off => None,
            // Play has no restricted-settings note (ChannelFeatures)
            table::Quiet::NeedsAccess => Some(ui.s("quiet_card_needs_access")),
            table::Quiet::On => Some(ui.s("quiet_card_hint")),
        };
        set_visible(ui, &hint, text.is_some())?;
        ui.set_text(&hint, text.as_deref().unwrap_or_default())?;
    }
    let clear = ui.find(HISTORY_CLEAR)?;
    if !clear.is_null() {
        let on = ui.boolean("OMNIBOX_HISTORY_ENABLED", false);
        set_visible(ui, &clear, on)?;
    }
    Ok(())
}

/// One spoken node per row: "label, value". The Switch role needs an
/// AccessibilityDelegate, which no generated class provides yet.
fn state_description(
    ui: &mut Ui,
    view: &Obj,
    title: &str,
    text: &str,
    _switch: Option<bool>,
) -> Result {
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
        ui.describe(view, &format!("{title}, {text}"))
    }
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
    f: impl Fn(&mut Ui) -> Result + Clone + 'static,
) -> Result {
    ui.after(if tries == 0 { 0 } else { 16 }, move |ui| {
        let scroll = ui.find(SCROLL)?;
        if scroll.is_null() {
            return Ok(());
        }
        if !ui.env.call_method(&scroll, "isLaidOut", "()Z", &[])?.z()? && tries < 30 {
            return after_layout(ui, tries + 1, f.clone());
        }
        f(ui)
    })
}

fn scroll_to(ui: &mut Ui, y: i32) -> Result {
    let scroll = ui.find(SCROLL)?;
    if y > 0 && !scroll.is_null() {
        ui.env
            .call_method(&scroll, "scrollTo", "(II)V", &[0.into(), y.into()])?;
    }
    Ok(())
}

/// Puts the searched row a third of the way down and fades it in once. The
/// row is the anchor's ancestor directly inside its card, so the quiet row
/// lands on the quiet group; a hidden row leaves the page at the top.
fn reveal(ui: &mut Ui, target: Target) -> Result {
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
    let scroll = ui.find(SCROLL)?;
    if view.is_null()
        || scroll.is_null()
        || !ui.env.call_method(&view, "isShown", "()Z", &[])?.z()?
    {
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
        &scroll,
        "offsetDescendantRectToMyCoords",
        "(Landroid/view/View;Landroid/graphics/Rect;)V",
        &[(&view).into(), (&rect).into()],
    )?;
    let top = ui.env.get_field(&rect, "top", "I")?.i()?;
    let height = ui.env.call_method(&scroll, "getHeight", "()I", &[])?.i()?;
    ui.env.call_method(
        &scroll,
        "scrollTo",
        "(II)V",
        &[0.into(), (top - height / 3).max(0).into()],
    )?;
    if !system::animations_off(ui)? {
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

fn page<'j>(ui: &mut Ui<'_, 'j>) -> Result<Obj<'j>> {
    let density = ui.state.density.max(0.1);
    let (width, height) = (
        (ui.state.width as f32 / density) as i32,
        (ui.state.height as f32 / density) as i32,
    );
    let sizes = table::sizes(width, height);
    let side = table::side_padding(width, height);

    let column = ui.column()?;
    ui.pad(&column, 0, 32, 0, 32)?;
    link(
        ui,
        &column,
        Row::SetDefaultTop,
        &sizes,
        [8, 20, 0, 8],
        CENTER_VERTICAL,
        false,
    )?;
    for (heading, rows) in table::CARDS {
        let card = ui.column()?;
        title(ui, &card, heading, &sizes)?;
        for &row in *rows {
            match row {
                Row::LockMethod => {
                    link(ui, &card, row, &sizes, [8, 12, 0, 0], CENTER_VERTICAL, true)?
                }
                Row::Quiet => {
                    let group = ui.column()?;
                    ui.set_id(&group, QUIET_GROUP)?;
                    value_row(ui, &group, row, &sizes)?;
                    let hint = ui.text("", sizes.small)?;
                    ui.set_id(&hint, QUIET_HINT)?;
                    ui.color(&hint, ui.state.muted)?;
                    ui.pad(&hint, 0, 4, 0, 4)?;
                    set_visible(ui, &hint, false)?;
                    place(ui, &group, &hint, MATCH, WRAP, 0.0, [8, 0, 24, 0])?;
                    place(ui, &card, &group, MATCH, WRAP, 0.0, [0; 4])?;
                }
                Row::AutoKeyboard => {
                    value_row(ui, &card, row, &sizes)?;
                    let text = ui.s("keyboard_caption");
                    let caption = ui.text(&text, sizes.caption)?;
                    ui.color(&caption, ui.state.muted)?;
                    place(ui, &card, &caption, MATCH, WRAP, 0.0, [8, 0, 0, 0])?;
                }
                _ => value_row(ui, &card, row, &sizes)?,
            }
        }
        place(ui, &column, &card, MATCH, WRAP, 0.0, [12, sizes.gap, 12, 0])?;
        ui.env.delete_local_ref(card)?;
    }
    backup(ui, &column, &sizes)?;

    let scroll = ui.scroll(&column)?;
    ui.set_id(&scroll, SCROLL)?;
    ui.pad(&scroll, side, 0, side, 0)?;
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

/// The backup and about section, which is not a card.
fn backup(ui: &mut Ui, parent: &Obj, sizes: &Sizes) -> Result {
    let section = ui.column()?;
    let header = ui.view("android/widget/FrameLayout")?;
    let text = ui.s("settings_backup_section");
    let heading = ui.text(&text, sizes.large)?;
    ui.env
        .call_method(&heading, "setAccessibilityHeading", "(Z)V", &[true.into()])?;
    frame_place(ui, &header, &heading, WRAP, WRAP, table::START, 8)?;
    let info = ui.view("android/widget/ImageView")?;
    ui.set_id(&info, APP_INFO)?;
    let text = ui.s("a11y_app_info");
    ui.describe(&info, &text)?;
    ui.pad(&info, 12, 12, 12, 12)?;
    icon(ui, &info, "ic_info")?;
    ui.on_click(&info, system::app_info)?;
    let target = ui.dp(48);
    frame_place(ui, &header, &info, target, target, END_CENTER, 0)?;
    place(ui, &section, &header, MATCH, WRAP, 0.0, [0, 8, 0, 0])?;

    link(
        ui,
        &section,
        Row::SetDefault,
        sizes,
        [8, 20, 0, 8],
        CENTER_VERTICAL,
        false,
    )?;
    link(
        ui,
        &section,
        Row::About,
        sizes,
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
        sizes,
        [0, 0, 24, 0],
        CENTER_VERTICAL,
        false,
    )?;
    link(
        ui,
        &transfer,
        Row::Import,
        sizes,
        [0; 4],
        CENTER_VERTICAL,
        false,
    )?;
    place(ui, &section, &transfer, MATCH, WRAP, 0.0, [8, 4, 0, 8])?;
    value_row(ui, &section, Row::CrashReports, sizes)?;
    let links = ui.row()?;
    ui.set_id(&links, LINKS)?;
    ui.gravity(&links, CENTER_HORIZONTAL)?;
    for row in [Row::Github, Row::Privacy] {
        link(ui, &links, row, sizes, [0; 4], CENTER_VERTICAL, false)?;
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
fn value_row(ui: &mut Ui, parent: &Obj, row: Row, sizes: &Sizes) -> Result {
    let i = table::index(row) as i32;
    let title = ui.s(table::spec_of(row).title);
    let view = ui.row()?;
    ui.set_id(&view, ROW + i)?;
    ui.describe(&view, &title)?;
    tappable(ui, &view)?;
    ui.env
        .call_method(&view, "setScreenReaderFocusable", "(Z)V", &[true.into()])?;
    if matches!(row, Row::SearchHistory | Row::AutoLaunch) {
        ui.gravity(&view, CENTER_VERTICAL)?;
    }

    let label = ui.text(&title, sizes.small)?;
    ui.pad(&label, 0, 8, 0, 8)?;
    if row == Row::DailyWallpaper {
        // The title is its own button: it opens the photo's source
        ui.set_id(&label, WALLPAPER_SOURCE)?;
        let text = ui.s("a11y_wallpaper_source");
        ui.describe(&label, &text)?;
        ui.env
            .call_method(&label, "setFocusable", "(Z)V", &[true.into()])?;
        ui.env
            .call_method(&label, "setMinHeight", "(I)V", &[ui.dp(48).into()])?;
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

    let value = ui.text("", sizes.small)?;
    ui.set_id(&value, VALUE + i)?;
    bold(ui, &value)?;
    silent(ui, &value)?;
    ui.gravity(&value, END_CENTER)?;
    if row == Row::SearchHistory {
        let column = ui.column()?;
        let text = ui.s("search_history_clear");
        let clear = ui.text(&text, sizes.small)?;
        ui.set_id(&clear, HISTORY_CLEAR)?;
        ui.gravity(&clear, END_CENTER)?;
        ui.env
            .call_method(&clear, "setMinHeight", "(I)V", &[ui.dp(48).into()])?;
        ui.pad(&clear, 8, 8, 8, 8)?;
        set_visible(ui, &clear, false)?;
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
    // Built once per row of the page; the views live on in the hierarchy
    for local in [view, label, value] {
        ui.env.delete_local_ref(local)?;
    }
    Ok(())
}

/// A text button (MotionTextView with TextSmall), at least 48dp tall.
#[allow(clippy::too_many_arguments)]
fn link(
    ui: &mut Ui,
    parent: &Obj,
    row: Row,
    sizes: &Sizes,
    margins: [i32; 4],
    gravity: i32,
    full_width: bool,
) -> Result {
    let text = ui.s(table::spec_of(row).title);
    let view = ui.text(&text, sizes.small)?;
    ui.set_id(&view, ROW + table::index(row) as i32)?;
    ui.env
        .call_method(&view, "setMinHeight", "(I)V", &[ui.dp(48).into()])?;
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

/// One gesture-letter line: the letter and its app, and a 48dp clear button
/// that grows into the row's padding. Returns (clear, row).
fn letter_row<'j>(
    ui: &mut Ui<'_, 'j>,
    text: &str,
    clear: Option<&str>,
) -> Result<(Option<Obj<'j>>, Obj<'j>)> {
    let row = ui.row()?;
    tappable(ui, &row)?;
    ui.gravity(&row, CENTER_VERTICAL)?;
    // Baseline alignment would size the row by the button's baseline
    ui.env
        .call_method(&row, "setBaselineAligned", "(Z)V", &[false.into()])?;
    ui.pad(&row, 24, 14, 24, 14)?;
    let label = ui.text(text, 16.0)?;
    place(ui, &row, &label, 0, WRAP, 1.0, [0; 4])?;
    let button = match clear {
        Some(description) => {
            let button = ui.text("✕", 16.0)?;
            ui.color(&button, ui.state.muted)?;
            ui.describe(&button, description)?;
            ui.gravity(&button, table::CENTER)?;
            let target = ui.dp(48);
            ui.env
                .call_method(&button, "setMinimumWidth", "(I)V", &[target.into()])?;
            ui.env
                .call_method(&button, "setMinimumHeight", "(I)V", &[target.into()])?;
            place(ui, &row, &button, WRAP, WRAP, 0.0, [0, -14, -18, -14])?;
            Some(button)
        }
        None => None,
    };
    Ok((button, row))
}

fn time_picker<'j>(ui: &mut Ui<'_, 'j>, hour: i32, minute: i32) -> Result<Obj<'j>> {
    let picker = ui.view("android/widget/TimePicker")?;
    ui.set_id(&picker, TIME_PICKER)?;
    let yes = ui
        .env
        .get_static_field("java/lang/Boolean", "TRUE", "Ljava/lang/Boolean;")?
        .l()?;
    ui.env.call_method(
        &picker,
        "setIs24HourView",
        "(Ljava/lang/Boolean;)V",
        &[(&yes).into()],
    )?;
    ui.env
        .call_method(&picker, "setHour", "(I)V", &[hour.into()])?;
    ui.env
        .call_method(&picker, "setMinute", "(I)V", &[minute.into()])?;
    Ok(picker)
}

fn picked_time(ui: &mut Ui) -> Result<Option<(i32, i32)>> {
    let picker = ui.find(TIME_PICKER)?;
    if picker.is_null() {
        return Ok(None);
    }
    let hour = ui.env.call_method(&picker, "getHour", "()I", &[])?.i()?;
    let minute = ui.env.call_method(&picker, "getMinute", "()I", &[])?.i()?;
    Ok(Some((hour, minute)))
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
    let params = ui.env.new_object(
        "android/widget/LinearLayout$LayoutParams",
        "(IIF)V",
        &[w.into(), h.into(), weight.into()],
    )?;
    let [start, top, end, bottom] = margins.map(|m| ui.dp(m));
    ui.env
        .call_method(&params, "setMarginStart", "(I)V", &[start.into()])?;
    ui.env
        .call_method(&params, "setMarginEnd", "(I)V", &[end.into()])?;
    ui.env.set_field(&params, "topMargin", "I", top.into())?;
    ui.env
        .set_field(&params, "bottomMargin", "I", bottom.into())?;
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

/// minHeight touch_target_min and selectableItemBackground.
fn tappable(ui: &mut Ui, view: &Obj) -> Result {
    ui.env
        .call_method(view, "setMinimumHeight", "(I)V", &[ui.dp(48).into()])?;
    ui.env
        .call_method(view, "setClickable", "(Z)V", &[true.into()])?;
    ui.env
        .call_method(view, "setFocusable", "(Z)V", &[true.into()])?;
    // android.R.attr.selectableItemBackground
    let attrs = ui.env.new_int_array(1)?;
    ui.env.set_int_array_region(&attrs, 0, &[0x0101_030e])?;
    let array = ui
        .env
        .call_method(
            ui.activity,
            "obtainStyledAttributes",
            "([I)Landroid/content/res/TypedArray;",
            &[(&attrs).into()],
        )?
        .l()?;
    let drawable = ui
        .env
        .call_method(
            &array,
            "getDrawable",
            "(I)Landroid/graphics/drawable/Drawable;",
            &[0.into()],
        )?
        .l()?;
    ui.env.call_method(&array, "recycle", "()V", &[])?;
    ui.env
        .call_method(
            view,
            "setBackground",
            "(Landroid/graphics/drawable/Drawable;)V",
            &[(&drawable).into()],
        )?
        .v()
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
