//! The settings page as data: rows in layout order, the stored keys and
//! defaults behind them, and the text each stored value shows. Nothing here
//! touches JNI, so the tests can pin it to the Kotlin app.
use crate::{App, home_rules, prefs::Value, schedule, stored, wellbeing};
use std::collections::{BTreeMap, BTreeSet};

// android.view.Gravity
pub(crate) const START: i32 = 0x0080_0003;
pub(crate) const END: i32 = 0x0080_0005;
pub(crate) const CENTER: i32 = 17;

// Constants.GestureAction: stored and exported numbers.
pub(crate) const OPEN_APP: i32 = 0;
pub(crate) const NOTIFICATIONS: i32 = 1;
pub(crate) const SEARCH: i32 = 2;
pub(crate) const LOCK_SCREEN: i32 = 3;
pub(crate) const CAMERA: i32 = 4;
pub(crate) const FLASHLIGHT: i32 = 5;
pub(crate) const NONE: i32 = 6;
pub(crate) const QUIET_LIST: i32 = 7;
pub(crate) const FOCUS_25: i32 = 8;
pub(crate) const GRAYSCALE: i32 = 9;

// AppCompatDelegate night modes and Constants.ThemeScheduleMode.
pub(crate) const NIGHT_NO: i32 = 1;
pub(crate) const NIGHT_YES: i32 = 2;
pub(crate) const FOLLOW_SYSTEM: i32 = -1;
pub(crate) const MANUAL: i32 = 0;
pub(crate) const SCHEDULED: i32 = 1;
pub(crate) const SUNRISE_SUNSET: i32 = 2;

pub(crate) const CUSTOM_FONT: i32 = 5;
pub(crate) const TEXT_STEPS: [f32; 4] = [0.85, 1.0, 1.15, 1.3];

pub(crate) const URL_ABOUT: &str = "https://github.com/Pilves/parem-launcher";
pub(crate) const URL_GITHUB: &str = "https://github.com/Pilves/parem-launcher";
pub(crate) const URL_PRIVACY: &str = "https://pilves.github.io/parem-launcher/privacy.html";

/// How TalkBack reads a row (SettingsRowAccessibility.kt).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Kind {
    /// "label, switch, on/off": a tap flips it.
    Switch,
    /// "label, value": a tap opens a picker or a sheet.
    Value,
    /// A text button without a value.
    Link,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Row {
    SetDefaultTop,
    ScreenTime,
    AppLimits,
    Focus,
    Grayscale,
    Quiet,
    HomeApps,
    DateTime,
    Alignment,
    LayoutLock,
    ShowIcons,
    WidgetPlacement,
    Weather,
    AutoKeyboard,
    SortByUsage,
    ContactSearch,
    SearchHistory,
    HiddenApps,
    AutoLaunch,
    SwipeLeft,
    SwipeRight,
    SwipeDown,
    DoubleTap,
    LockMethod,
    GestureLetters,
    Theme,
    TextSize,
    Font,
    DailyWallpaper,
    DimWallpaper,
    StatusBar,
    SetDefault,
    About,
    Export,
    Import,
    CrashReports,
    Github,
    Privacy,
}

pub(crate) struct Spec {
    pub row: Row,
    /// The title string resource, which is also the omnibox key.
    pub title: &'static str,
    pub kind: Kind,
}

const fn spec(row: Row, title: &'static str, kind: Kind) -> Spec {
    Spec { row, title, kind }
}

/// Every row in layout order (fragment_settings.xml).
pub(crate) const ROWS: &[Spec] = &[
    spec(Row::SetDefaultTop, "settings_set_default_home", Kind::Link),
    spec(Row::ScreenTime, "settings_screen_time_access", Kind::Value),
    spec(Row::AppLimits, "app_limits", Kind::Value),
    spec(Row::Focus, "focus_mode", Kind::Value),
    spec(Row::Grayscale, "grayscale", Kind::Value),
    spec(Row::Quiet, "settings_quiet_notifications", Kind::Value),
    spec(Row::HomeApps, "apps_on_home_screen", Kind::Value),
    spec(Row::DateTime, "settings_clock_date", Kind::Value),
    spec(Row::Alignment, "home_layout_alignment", Kind::Value),
    spec(Row::LayoutLock, "lock_home_layout", Kind::Switch),
    spec(Row::ShowIcons, "show_icons", Kind::Switch),
    spec(Row::WidgetPlacement, "widget_placement", Kind::Value),
    spec(Row::Weather, "weather", Kind::Value),
    spec(Row::AutoKeyboard, "auto_show_keyboard", Kind::Switch),
    spec(Row::SortByUsage, "sort_apps_by_usage", Kind::Switch),
    spec(Row::ContactSearch, "contact_search", Kind::Switch),
    spec(Row::SearchHistory, "search_history", Kind::Switch),
    spec(Row::HiddenApps, "hidden_apps", Kind::Value),
    spec(Row::AutoLaunch, "auto_launch_single_match", Kind::Switch),
    spec(Row::SwipeLeft, "swipe_left_action", Kind::Value),
    spec(Row::SwipeRight, "swipe_right_action", Kind::Value),
    spec(Row::SwipeDown, "swipe_down_for", Kind::Value),
    spec(Row::DoubleTap, "double_tap_action", Kind::Value),
    spec(Row::LockMethod, "lock_admin_off_row", Kind::Link),
    // Not a switch: tapping while on opens the letter list, not off
    spec(Row::GestureLetters, "gesture_letters", Kind::Value),
    spec(Row::Theme, "theme_mode", Kind::Value),
    spec(Row::TextSize, "text_size", Kind::Value),
    spec(Row::Font, "font", Kind::Value),
    spec(Row::DailyWallpaper, "daily_wallpaper_update", Kind::Switch),
    spec(Row::DimWallpaper, "dim_wallpaper", Kind::Switch),
    spec(Row::StatusBar, "settings_status_bar", Kind::Switch),
    spec(Row::SetDefault, "settings_default_home", Kind::Link),
    spec(Row::About, "about_parem", Kind::Link),
    spec(Row::Export, "export_settings", Kind::Link),
    spec(Row::Import, "import_settings", Kind::Link),
    spec(Row::CrashReports, "crash_reports", Kind::Switch),
    spec(Row::Github, "github", Kind::Link),
    spec(Row::Privacy, "privacy", Kind::Link),
];

/// The five cards: heading and rows. The top default-home link and the backup
/// section are laid out on their own.
pub(crate) const CARDS: &[(&str, &[Row])] = &[
    (
        "settings_calm_section",
        &[
            Row::ScreenTime,
            Row::AppLimits,
            Row::Focus,
            Row::Grayscale,
            Row::Quiet,
        ],
    ),
    (
        "home_screen",
        &[
            Row::HomeApps,
            Row::DateTime,
            Row::Alignment,
            Row::LayoutLock,
            Row::ShowIcons,
            Row::WidgetPlacement,
            Row::Weather,
        ],
    ),
    (
        "settings_search_section",
        &[
            Row::AutoKeyboard,
            Row::SortByUsage,
            Row::ContactSearch,
            Row::SearchHistory,
            Row::HiddenApps,
            Row::AutoLaunch,
        ],
    ),
    (
        "gestures",
        &[
            Row::SwipeLeft,
            Row::SwipeRight,
            Row::SwipeDown,
            Row::DoubleTap,
            Row::LockMethod,
            Row::GestureLetters,
        ],
    ),
    (
        "appearance",
        &[
            Row::Theme,
            Row::TextSize,
            Row::Font,
            Row::DailyWallpaper,
            Row::DimWallpaper,
            Row::StatusBar,
        ],
    ),
];

pub(crate) fn index(row: Row) -> usize {
    ROWS.iter().position(|s| s.row == row).unwrap_or_default()
}

pub(crate) fn spec_of(row: Row) -> &'static Spec {
    &ROWS[index(row)]
}

/// Row margins in dp (start, top, bottom) where the layout overrides SettingsRow.
pub(crate) fn margins(row: Row) -> (i32, i32, i32) {
    match row {
        Row::DoubleTap => (8, 12, 0),
        Row::WidgetPlacement | Row::Weather | Row::GestureLetters => (0, 12, 4),
        Row::HiddenApps | Row::CrashReports => (0, 4, 0),
        Row::StatusBar => (0, 16, 0),
        _ => (0, 12, 0),
    }
}

/// Where an omnibox key lands. The two quiet sub-settings have no row: they
/// open the controls the quiet sheet offers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Target {
    Row(Row),
    QuietAllowed,
    QuietSilent,
}

pub(crate) fn target(key: &str) -> Option<Target> {
    match key {
        "settings_calm_section" => Some(Target::Row(Row::ScreenTime)),
        "quiet_allowed_apps" => Some(Target::QuietAllowed),
        "quiet_make_silent" => Some(Target::QuietSilent),
        _ => ROWS
            .iter()
            .find(|s| s.title == key && !matches!(s.row, Row::SetDefaultTop | Row::LockMethod))
            .map(|s| Target::Row(s.row)),
    }
}

/// Typed reads with the Kotlin getters' fallbacks. A value of another type
/// reads as the fallback.
#[derive(Clone, Copy)]
pub(crate) struct Prefs<'a>(pub &'a BTreeMap<String, Value>);

impl Prefs<'_> {
    pub(crate) fn int(&self, key: &str, fallback: i32) -> i32 {
        match self.0.get(key) {
            Some(Value::Int(v)) => *v,
            _ => fallback,
        }
    }
    pub(crate) fn boolean(&self, key: &str, fallback: bool) -> bool {
        match self.0.get(key) {
            Some(Value::Boolean(v)) => *v,
            _ => fallback,
        }
    }
    pub(crate) fn float(&self, key: &str, fallback: f32) -> f32 {
        match self.0.get(key) {
            Some(Value::Float(v)) => *v,
            _ => fallback,
        }
    }
    pub(crate) fn string(&self, key: &str) -> &str {
        match self.0.get(key) {
            Some(Value::String(v)) => v,
            _ => "",
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) enum Quiet {
    #[default]
    Off,
    NeedsAccess,
    On,
}

/// What the rows need that is not in the preferences file.
#[derive(Clone, Debug, Default)]
pub(crate) struct Facts {
    pub usage: bool,
    pub default_home: bool,
    pub rtl: bool,
    pub lock_service: bool,
    pub admin: bool,
    pub grayscale_granted: bool,
    pub quiet: Quiet,
    pub contacts: bool,
    pub focus_active: bool,
    /// FONT_CHOICE is Custom and its file loads.
    pub custom_font: bool,
    pub hidden_apps: usize,
    pub double_tap_app: Option<String>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Text {
    Res(&'static str),
    Plain(String),
    /// A "%1$d" resource.
    Count(&'static str, usize),
    /// alignment_at_bottom around a side.
    AtBottom(&'static str),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Shown {
    pub text: Text,
    /// accentColor marks a missing permission (WellbeingSettingsCard).
    pub accent: bool,
}

fn res(key: &'static str) -> Option<Shown> {
    Some(Shown {
        text: Text::Res(key),
        accent: false,
    })
}

fn plain(text: String) -> Option<Shown> {
    Some(Shown {
        text: Text::Plain(text),
        accent: false,
    })
}

fn accent(key: &'static str) -> Option<Shown> {
    Some(Shown {
        text: Text::Res(key),
        accent: true,
    })
}

pub(crate) fn on_off(on: bool) -> &'static str {
    if on { "on" } else { "off" }
}

pub(crate) enum Default {
    Fixed(bool),
    /// DIM_WALLPAPER follows the daily-wallpaper switch until it is set.
    Follows(&'static str, bool),
}

/// Every on/off row: its stored boolean and the getter's default.
pub(crate) const TOGGLES: &[(Row, &str, Default)] = &[
    (Row::LayoutLock, "HOME_LAYOUT_LOCKED", Default::Fixed(false)),
    (Row::ShowIcons, "SHOW_ICONS", Default::Fixed(false)),
    (
        Row::AutoKeyboard,
        "AUTO_SHOW_KEYBOARD",
        Default::Fixed(true),
    ),
    (
        Row::SortByUsage,
        "APP_DRAWER_SORT_BY_USAGE",
        Default::Fixed(false),
    ),
    (
        Row::ContactSearch,
        "CONTACT_SEARCH_ENABLED",
        Default::Fixed(false),
    ),
    (
        Row::SearchHistory,
        "OMNIBOX_HISTORY_ENABLED",
        Default::Fixed(false),
    ),
    (
        Row::AutoLaunch,
        "AUTO_LAUNCH_SINGLE_MATCH",
        Default::Fixed(true),
    ),
    (
        Row::DailyWallpaper,
        "DAILY_WALLPAPER",
        Default::Fixed(false),
    ),
    (
        Row::DimWallpaper,
        "DIM_WALLPAPER",
        Default::Follows("DAILY_WALLPAPER", false),
    ),
    (Row::StatusBar, "STATUS_BAR", Default::Fixed(false)),
    (
        Row::CrashReports,
        "CRASH_REPORTS_ENABLED",
        Default::Fixed(false),
    ),
];

pub(crate) fn toggle(row: Row) -> Option<(&'static str, &'static Default)> {
    TOGGLES.iter().find(|t| t.0 == row).map(|t| (t.1, &t.2))
}

/// The stored value of an on/off row.
pub(crate) fn stored_switch(row: Row, p: Prefs) -> Option<bool> {
    let (key, default) = toggle(row)?;
    Some(match default {
        Default::Fixed(on) => p.boolean(key, *on),
        Default::Follows(other, on) => p.boolean(key, p.boolean(other, *on)),
    })
}

/// What an on/off row shows: contact search also needs the permission.
pub(crate) fn switch_on(row: Row, p: Prefs, f: &Facts) -> Option<bool> {
    let on = stored_switch(row, p)?;
    Some(if row == Row::ContactSearch {
        on && f.contacts
    } else {
        on
    })
}

pub(crate) fn visible(row: Row, p: Prefs, f: &Facts) -> bool {
    match row {
        Row::SortByUsage => f.usage,
        Row::SetDefaultTop => !f.default_home,
        Row::SetDefault => f.default_home,
        Row::LockMethod => lock_method(p, f).is_some(),
        _ => true,
    }
}

/// The text a row shows on its right, read fresh from the preferences.
pub(crate) fn value(row: Row, p: Prefs, f: &Facts) -> Option<Shown> {
    if let Some(on) = switch_on(row, p, f) {
        return res(on_off(on));
    }
    match row {
        Row::ScreenTime => res(on_off(f.usage)),
        Row::AppLimits if !f.usage => accent("quiet_needs_access"),
        Row::AppLimits => Some(Shown {
            text: Text::Count(
                "configured_app_count",
                configured_apps(p.string("BAD_HABIT_APPS"), p.string("MINDFUL_PAUSE_APPS")),
            ),
            accent: false,
        }),
        Row::Focus => res(focus_label(
            f.focus_active,
            p.boolean("FOCUS_SCHEDULE_ENABLED", false),
            !schedule::parse(p.string("FOCUS_SCHEDULE")).is_empty(),
        )),
        Row::Grayscale => {
            let (key, needs) = grayscale_label(
                f.grayscale_granted,
                p.boolean("GRAYSCALE_MANUAL", false),
                p.boolean("GRAYSCALE_ON_FOCUS", false),
                p.boolean("GRAYSCALE_ON_LIMIT", false),
            );
            Some(Shown {
                text: Text::Res(key),
                accent: needs,
            })
        }
        Row::Quiet => match f.quiet {
            Quiet::Off => res("off"),
            Quiet::NeedsAccess => accent("quiet_needs_access"),
            Quiet::On => res("on"),
        },
        Row::HomeApps => plain(p.int("HOME_APPS_NUM", 4).to_string()),
        Row::DateTime => res(date_time_label(p.int("DATE_TIME_VISIBILITY", 1))),
        Row::Alignment => {
            let side = alignment_label(p.int("HOME_ALIGNMENT", START), f.rtl);
            if p.boolean("HOME_BOTTOM_ALIGNMENT", false) {
                Some(Shown {
                    text: Text::AtBottom(side),
                    accent: false,
                })
            } else {
                res(side)
            }
        }
        Row::WidgetPlacement => res(placement_label(p.int("WIDGET_PLACEMENT", 0))),
        Row::Weather => {
            let city = p.string("WEATHER_CITY_NAME");
            if !p.boolean("WEATHER_ENABLED", false) {
                res("off")
            } else if city.is_empty() {
                res("on")
            } else {
                plain(city.to_owned())
            }
        }
        Row::HiddenApps => plain(f.hidden_apps.to_string()),
        Row::SwipeLeft => Some(swipe(p, f, "SWIPE_LEFT", "Camera")),
        Row::SwipeRight => Some(swipe(p, f, "SWIPE_RIGHT", "Phone")),
        Row::SwipeDown => res(swipe_down_label(p.int("SWIPE_DOWN_ACTION", 2))),
        Row::DoubleTap => Some(double_tap(p, f)),
        Row::LockMethod => res(lock_method(p, f)?),
        Row::GestureLetters => res(on_off(p.boolean("GESTURE_LETTERS_ENABLED", false))),
        Row::Theme => res(theme_label(
            p.int("THEME_SCHEDULE_MODE", MANUAL),
            p.int("APP_THEME", NIGHT_YES),
        )),
        Row::TextSize => res(text_size_label(p.float("TEXT_SIZE_SCALE", 1.0))),
        Row::Font => res(font_label(font_in_effect(font_choice(p), f.custom_font))),
        _ => None,
    }
}

pub(crate) fn focus_label(active: bool, scheduled: bool, windows: bool) -> &'static str {
    match wellbeing::focus_row(active, scheduled, windows) {
        1 => "on",
        2 => "focus_scheduled",
        _ => "off",
    }
}

/// The label and whether it is the accent-coloured "Set up".
pub(crate) fn grayscale_label(
    granted: bool,
    manual: bool,
    focus: bool,
    limit: bool,
) -> (&'static str, bool) {
    match wellbeing::grayscale_row(granted, manual, focus, limit) {
        4 => ("grayscale_set_up", true),
        1 => ("on", false),
        3 => ("grayscale_automatic", false),
        _ => ("off", false),
    }
}

pub(crate) const DATE_TIME_OPTIONS: [(&str, i32); 3] = [("on", 1), ("off", 0), ("date_only", 2)];

pub(crate) fn date_time_label(value: i32) -> &'static str {
    match value {
        2 => "date",
        1 => "on",
        _ => "off",
    }
}

pub(crate) const PLACEMENT_OPTIONS: [(&str, i32); 2] = [("above_apps", 0), ("below_apps", 1)];

pub(crate) fn placement_label(value: i32) -> &'static str {
    if value == 0 {
        "above_apps"
    } else {
        "below_apps"
    }
}

pub(crate) const SWIPE_DOWN_OPTIONS: [(&str, i32); 2] = [("notifications", 2), ("search", 1)];

pub(crate) fn swipe_down_label(value: i32) -> &'static str {
    if value == 2 {
        "notifications"
    } else {
        "search"
    }
}

/// START is the right edge under RTL; the labels name the side the user sees.
pub(crate) fn alignment_options(rtl: bool) -> [(&'static str, i32); 3] {
    let (left, right) = if rtl { (END, START) } else { (START, END) };
    [("left", left), ("center", CENTER), ("right", right)]
}

/// Any other stored gravity keeps the layout's initial "Left".
pub(crate) fn alignment_label(gravity: i32, rtl: bool) -> &'static str {
    alignment_options(rtl)
        .iter()
        .find(|o| o.1 == gravity)
        .map_or("left", |o| o.0)
}

pub(crate) const TEXT_SIZE_OPTIONS: [(&str, f32); 4] = [
    ("text_size_smaller", TEXT_STEPS[0]),
    ("text_size_medium", TEXT_STEPS[1]),
    ("text_size_large", TEXT_STEPS[2]),
    ("text_size_larger", TEXT_STEPS[3]),
];

/// Pre-6.0 installs stored 0.6..1.3; this is the step the activity applies.
pub(crate) fn nearest_step(stored: f32) -> f32 {
    let i = home_rules::nearest_step(stored, &TEXT_STEPS);
    TEXT_STEPS.get(i as usize).copied().unwrap_or(1.0)
}

pub(crate) fn text_size_label(stored: f32) -> &'static str {
    let step = nearest_step(stored);
    TEXT_SIZE_OPTIONS
        .iter()
        .find(|o| o.1 == step)
        .map_or("text_size_medium", |o| o.0)
}

pub(crate) const FONTS: [(i32, &str); 5] = [
    (0, "font_light"),
    (1, "font_regular"),
    (2, "font_condensed"),
    (3, "font_serif"),
    (4, "font_monospace"),
];

/// Before 6.3 there was only the Bold switch, whose "on" is Regular.
pub(crate) fn font_choice(p: Prefs) -> i32 {
    p.int("FONT_CHOICE", i32::from(p.boolean("BOLD_FONT", false)))
}

/// Custom can be stored without a usable file (an import carries the number,
/// not the file); the app then draws Light, so settings say Light.
pub(crate) fn font_in_effect(choice: i32, custom_loads: bool) -> i32 {
    if choice == CUSTOM_FONT && !custom_loads {
        0
    } else {
        choice
    }
}

pub(crate) fn font_label(choice: i32) -> &'static str {
    if choice == CUSTOM_FONT {
        return "font_custom";
    }
    FONTS
        .iter()
        .find(|f| f.0 == choice)
        .map_or("font_light", |f| f.1)
}

pub(crate) fn theme_label(schedule: i32, theme: i32) -> &'static str {
    match (schedule, theme) {
        (SCHEDULED, _) => "scheduled",
        (SUNRISE_SUNSET, _) => "sunrise_sunset",
        (_, NIGHT_YES) => "dark",
        (_, NIGHT_NO) => "light",
        _ => "system_default",
    }
}

pub(crate) fn action_label(action: i32) -> Option<&'static str> {
    Some(match action {
        OPEN_APP => "open_app",
        NOTIFICATIONS => "notifications",
        SEARCH => "search",
        LOCK_SCREEN => "lock_screen",
        CAMERA => "camera",
        FLASHLIGHT => "flashlight",
        NONE => "none",
        QUIET_LIST => "quiet_list",
        FOCUS_25 => "quick_focus_25",
        GRAYSCALE => "quick_grayscale",
        _ => return None,
    })
}

/// -1 means "not set": an install from before swipe actions opens its app.
pub(crate) fn effective(stored: i32) -> i32 {
    if stored == -1 { OPEN_APP } else { stored }
}

fn lock_needs_access(action: i32, f: &Facts) -> bool {
    action == LOCK_SCREEN && !f.lock_service && !f.admin
}

/// side is "SWIPE_LEFT" or "SWIPE_RIGHT". A swipe turned off by an older
/// version does nothing, so it reads None until a new pick.
fn swipe(p: Prefs, f: &Facts, side: &str, default_name: &str) -> Shown {
    if !p.boolean(&format!("{side}_ENABLED"), true) {
        return Shown {
            text: Text::Res("none"),
            accent: false,
        };
    }
    let action = effective(p.int(&format!("{side}_ACTION"), -1));
    let name = match p.0.get(&format!("APP_NAME_{side}")) {
        Some(Value::String(name)) => name.clone(),
        _ => default_name.to_owned(),
    };
    let text = if lock_needs_access(action, f) {
        Text::Res("lock_needs_access")
    } else if action == OPEN_APP {
        Text::Plain(name)
    } else {
        action_label(action).map_or(Text::Plain(name), Text::Res)
    };
    Shown {
        text,
        accent: false,
    }
}

fn double_tap(p: Prefs, f: &Facts) -> Shown {
    let action = p.int("DOUBLE_TAP_ACTION", LOCK_SCREEN);
    let text = if lock_needs_access(action, f) {
        Text::Res("lock_needs_access")
    } else if let (OPEN_APP, Some(label)) = (action, &f.double_tap_app) {
        Text::Plain(label.clone())
    } else if action == QUIET_LIST {
        // The double-tap picker never offers the quiet list, so it reads as the default
        Text::Res("lock_screen")
    } else {
        Text::Res(action_label(action).unwrap_or("lock_screen"))
    };
    Shown {
        text,
        accent: false,
    }
}

fn has_lock_gesture(p: Prefs) -> bool {
    p.int("DOUBLE_TAP_ACTION", LOCK_SCREEN) == LOCK_SCREEN
        || effective(p.int("SWIPE_LEFT_ACTION", -1)) == LOCK_SCREEN
        || effective(p.int("SWIPE_RIGHT_ACTION", -1)) == LOCK_SCREEN
}

/// The device-admin lock fallback's one permanent entry point.
fn lock_method(p: Prefs, f: &Facts) -> Option<&'static str> {
    if f.admin {
        Some("lock_admin_on_row")
    } else if !f.lock_service && has_lock_gesture(p) {
        Some("lock_admin_off_row")
    } else {
        None
    }
}

/// The swipe picker; quiet list once the filter was turned on, grayscale
/// once the permission is granted.
pub(crate) fn gesture_choices(quiet_off: bool, grayscale: bool) -> Vec<i32> {
    let mut choices = vec![
        OPEN_APP,
        NOTIFICATIONS,
        SEARCH,
        LOCK_SCREEN,
        CAMERA,
        FLASHLIGHT,
    ];
    if !quiet_off {
        choices.push(QUIET_LIST);
    }
    choices.push(FOCUS_25);
    if grayscale {
        choices.push(GRAYSCALE);
    }
    choices.push(NONE);
    choices
}

/// Lock screen first: it is the double-tap default. No quiet list.
pub(crate) fn double_tap_choices(grayscale: bool) -> Vec<i32> {
    let mut choices: Vec<i32> = gesture_choices(true, grayscale);
    choices.sort_by_key(|&a| a != LOCK_SCREEN);
    choices
}

/// Declining the lock consent must not leave LOCK_SCREEN stored with the
/// service off. Restoring a prior LOCK_SCREEN would do exactly that.
pub(crate) fn reverted_lock_action(previous: i32) -> i32 {
    if previous == LOCK_SCREEN {
        NONE
    } else {
        previous
    }
}

/// Apps with a limit or a pause (AppLimitManager.configuredApps).
pub(crate) fn configured_apps(limits: &str, pauses: &str) -> usize {
    let raw: Vec<u16> = limits.encode_utf16().collect();
    let mut apps = BTreeSet::new();
    for record in stored::numbers(&raw, true).chunks_exact(3) {
        if let Some(key) = raw.get(record[0] as usize..record[1] as usize) {
            apps.insert(String::from_utf16_lossy(key));
        }
    }
    let raw: Vec<u16> = pauses.encode_utf16().collect();
    for range in crate::wellbeing::package_ranges(&raw).chunks_exact(2) {
        if let Some(key) = raw.get(range[0] as usize..range[1] as usize) {
            apps.insert(String::from_utf16_lossy(key));
        }
    }
    apps.len()
}

/// Installed hidden apps, so the count agrees with the list it opens. Until
/// the apps are loaded, the stored set.
pub(crate) fn hidden_count(
    apps: &[App],
    hidden: &BTreeSet<String>,
    user: i32,
    ready: bool,
) -> usize {
    if !ready {
        return hidden.len();
    }
    apps.iter()
        .filter(|a| {
            !a.private
                && (hidden.contains(&a.key()) || (a.user == user && hidden.contains(&a.package)))
        })
        .count()
}

/// Weather off drops the cached reading, and the place unless the sunrise
/// and sunset theme computes from it (WeatherManager.clearUnusedData).
pub(crate) fn unused_weather_keys(sunrise_theme: bool) -> Vec<&'static str> {
    let mut keys = Vec::new();
    if !sunrise_theme {
        keys.extend(["WEATHER_LAT", "WEATHER_LNG", "WEATHER_CITY_NAME"]);
    }
    keys.extend([
        "WEATHER_CACHED_TEMP",
        "WEATHER_LAST_FETCHED",
        "WEATHER_LAST_SUCCESS_MS",
    ]);
    keys
}

pub(crate) const LETTERS: [char; 10] = ['A', 'C', 'L', 'M', 'N', 'O', 'S', 'V', 'W', 'Z'];

/// A letter's app: package, activity class and user handle string.
pub(crate) type Target3 = (String, String, String);

/// GESTURE_LETTER_MAPPINGS in stored order. A repeated letter keeps its first
/// place and its last value, like the Kotlin map.
pub(crate) fn letters(raw: &str) -> Vec<(char, Target3)> {
    let units: Vec<u16> = raw.encode_utf16().collect();
    let text = |a: i32, b: i32| {
        units
            .get(a as usize + 1..b as usize)
            .map(String::from_utf16_lossy)
            .unwrap_or_default()
    };
    let mut out: Vec<(char, Target3)> = Vec::new();
    for r in stored::letters(&units).chunks_exact(5) {
        let Some(letter) = units
            .get(r[0] as usize)
            .and_then(|&u| char::from_u32(u32::from(u)))
            .and_then(|c| c.to_uppercase().next())
        else {
            continue;
        };
        let app = (text(r[1], r[2]), text(r[2], r[3]), text(r[3], r[4]));
        match out.iter_mut().find(|e| e.0 == letter) {
            Some(entry) => entry.1 = app,
            None => out.push((letter, app)),
        }
    }
    out
}

/// The stored mappings after setting or clearing one letter.
pub(crate) fn with_letter(raw: &str, letter: char, app: Option<Target3>) -> String {
    let mut all = letters(raw);
    match (all.iter().position(|e| e.0 == letter), app) {
        (Some(i), Some(app)) => all[i].1 = app,
        (None, Some(app)) => all.push((letter, app)),
        (Some(i), None) => {
            all.remove(i);
        }
        (None, None) => {}
    }
    all.iter()
        .map(|(l, (p, a, u))| format!("{l}:{p}:{a}:{u}"))
        .collect::<Vec<_>>()
        .join(",")
}

/// content_side_padding in dp: sw600dp-w* > w600dp > land > default.
pub(crate) fn side_padding(width_dp: i32, height_dp: i32) -> i32 {
    let smallest = width_dp.min(height_dp);
    match (smallest >= 600, width_dp) {
        (true, w) if w >= 1600 => 520,
        (true, w) if w >= 1200 => 360,
        (true, w) if w >= 840 => 200,
        (_, w) if w >= 600 => 64,
        _ if width_dp > height_dp => 100,
        _ => 0,
    }
}

/// Type sizes in sp and the card gap in dp; values-sw600dp raises them.
pub(crate) struct Sizes {
    pub small: f32,
    pub large: f32,
    pub caption: f32,
    pub gap: i32,
}

pub(crate) fn sizes(width_dp: i32, height_dp: i32) -> Sizes {
    if width_dp.min(height_dp) >= 600 {
        Sizes {
            small: 20.0,
            large: 32.0,
            caption: 14.0,
            gap: 32,
        }
    } else {
        Sizes {
            small: 18.0,
            large: 28.0,
            caption: 14.0,
            gap: 24,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn map(entries: &[(&str, Value)]) -> BTreeMap<String, Value> {
        entries
            .iter()
            .map(|(k, v)| (k.to_string(), v.clone()))
            .collect()
    }

    fn shown(row: Row, entries: &[(&str, Value)], f: &Facts) -> Option<Text> {
        value(row, Prefs(&map(entries)), f).map(|s| s.text)
    }

    #[test]
    fn every_omnibox_key_reaches_a_row() {
        // settings-keys.md: the omnibox's 39 destinations
        let keys = [
            "hidden_apps",
            "settings_default_home",
            "about_parem",
            "export_settings",
            "import_settings",
            "crash_reports",
            "apps_on_home_screen",
            "settings_clock_date",
            "home_layout_alignment",
            "lock_home_layout",
            "show_icons",
            "sort_apps_by_usage",
            "contact_search",
            "search_history",
            "auto_launch_single_match",
            "widget_placement",
            "theme_mode",
            "text_size",
            "font",
            "daily_wallpaper_update",
            "dim_wallpaper",
            "settings_status_bar",
            "weather",
            "swipe_left_action",
            "swipe_right_action",
            "swipe_down_for",
            "double_tap_action",
            "auto_show_keyboard",
            "gesture_letters",
            "settings_calm_section",
            "settings_screen_time_access",
            "app_limits",
            "focus_mode",
            "grayscale",
            "settings_quiet_notifications",
            "quiet_allowed_apps",
            "quiet_make_silent",
            "github",
            "privacy",
        ];
        assert_eq!(keys.len(), 39);
        for key in keys {
            assert!(target(key).is_some(), "{key}");
        }
        assert_eq!(
            target("settings_calm_section"),
            Some(Target::Row(Row::ScreenTime))
        );
        assert_eq!(
            target("settings_screen_time_access"),
            Some(Target::Row(Row::ScreenTime))
        );
        assert_eq!(
            target("settings_default_home"),
            Some(Target::Row(Row::SetDefault))
        );
        assert_eq!(target("quiet_make_silent"), Some(Target::QuietSilent));
        assert_eq!(target("lock_admin_off_row"), None);
    }

    #[test]
    fn every_card_row_is_in_the_table_once() {
        for (_, rows) in CARDS {
            for row in *rows {
                assert_eq!(ROWS.iter().filter(|s| s.row == *row).count(), 1, "{row:?}");
            }
        }
        for (i, s) in ROWS.iter().enumerate() {
            assert_eq!(index(s.row), i);
        }
    }

    #[test]
    fn toggles_keep_the_kotlin_keys_types_and_defaults() {
        let expected = [
            (Row::LayoutLock, "HOME_LAYOUT_LOCKED", false),
            (Row::ShowIcons, "SHOW_ICONS", false),
            (Row::AutoKeyboard, "AUTO_SHOW_KEYBOARD", true),
            (Row::SortByUsage, "APP_DRAWER_SORT_BY_USAGE", false),
            (Row::ContactSearch, "CONTACT_SEARCH_ENABLED", false),
            (Row::SearchHistory, "OMNIBOX_HISTORY_ENABLED", false),
            (Row::AutoLaunch, "AUTO_LAUNCH_SINGLE_MATCH", true),
            (Row::DailyWallpaper, "DAILY_WALLPAPER", false),
            (Row::DimWallpaper, "DIM_WALLPAPER", false),
            (Row::StatusBar, "STATUS_BAR", false),
            (Row::CrashReports, "CRASH_REPORTS_ENABLED", false),
        ];
        assert_eq!(TOGGLES.len(), expected.len());
        let empty = BTreeMap::new();
        for (row, key, default) in expected {
            assert_eq!(toggle(row).map(|t| t.0), Some(key));
            assert_eq!(spec_of(row).kind, Kind::Switch, "{row:?}");
            assert_eq!(stored_switch(row, Prefs(&empty)), Some(default), "{row:?}");
            let set = map(&[(key, Value::Boolean(!default))]);
            assert_eq!(stored_switch(row, Prefs(&set)), Some(!default), "{row:?}");
            // A value of another type reads as the default, like getBoolean's fallback path
            let wrong = map(&[(key, Value::Int(1))]);
            assert_eq!(stored_switch(row, Prefs(&wrong)), Some(default), "{row:?}");
        }
        for s in ROWS.iter().filter(|s| s.kind == Kind::Switch) {
            assert!(toggle(s.row).is_some(), "{:?}", s.row);
        }
    }

    #[test]
    fn dim_follows_daily_wallpaper_until_set() {
        let daily = map(&[("DAILY_WALLPAPER", Value::Boolean(true))]);
        assert_eq!(stored_switch(Row::DimWallpaper, Prefs(&daily)), Some(true));
        let off = map(&[
            ("DAILY_WALLPAPER", Value::Boolean(true)),
            ("DIM_WALLPAPER", Value::Boolean(false)),
        ]);
        assert_eq!(stored_switch(Row::DimWallpaper, Prefs(&off)), Some(false));
    }

    #[test]
    fn contact_search_shows_off_without_permission() {
        let on = [("CONTACT_SEARCH_ENABLED", Value::Boolean(true))];
        assert_eq!(
            shown(Row::ContactSearch, &on, &Facts::default()),
            Some(Text::Res("off"))
        );
        let f = Facts {
            contacts: true,
            ..Facts::default()
        };
        assert_eq!(shown(Row::ContactSearch, &on, &f), Some(Text::Res("on")));
    }

    #[test]
    fn option_numbers_show_their_labels() {
        let f = Facts::default();
        for (n, label) in [(0, "off"), (1, "on"), (2, "date"), (7, "off")] {
            let p = [("DATE_TIME_VISIBILITY", Value::Int(n))];
            assert_eq!(shown(Row::DateTime, &p, &f), Some(Text::Res(label)));
        }
        assert_eq!(shown(Row::DateTime, &[], &f), Some(Text::Res("on")));
        for (n, label) in [(0, "above_apps"), (1, "below_apps"), (5, "below_apps")] {
            let p = [("WIDGET_PLACEMENT", Value::Int(n))];
            assert_eq!(shown(Row::WidgetPlacement, &p, &f), Some(Text::Res(label)));
        }
        assert_eq!(
            shown(Row::WidgetPlacement, &[], &f),
            Some(Text::Res("above_apps"))
        );
        for (n, label) in [(1, "search"), (2, "notifications"), (0, "search")] {
            let p = [("SWIPE_DOWN_ACTION", Value::Int(n))];
            assert_eq!(shown(Row::SwipeDown, &p, &f), Some(Text::Res(label)));
        }
        assert_eq!(
            shown(Row::SwipeDown, &[], &f),
            Some(Text::Res("notifications"))
        );
        assert_eq!(shown(Row::HomeApps, &[], &f), Some(Text::Plain("4".into())));
    }

    #[test]
    fn theme_reads_schedule_before_mode() {
        let f = Facts::default();
        let cases = [
            (None, None, "dark"),
            (Some(0), Some(NIGHT_NO), "light"),
            (Some(0), Some(NIGHT_YES), "dark"),
            (Some(0), Some(FOLLOW_SYSTEM), "system_default"),
            (Some(0), Some(3), "system_default"),
            (Some(1), Some(NIGHT_NO), "scheduled"),
            (Some(2), Some(NIGHT_YES), "sunrise_sunset"),
        ];
        for (schedule, theme, label) in cases {
            let mut p = Vec::new();
            if let Some(s) = schedule {
                p.push(("THEME_SCHEDULE_MODE", Value::Int(s)));
            }
            if let Some(t) = theme {
                p.push(("APP_THEME", Value::Int(t)));
            }
            assert_eq!(shown(Row::Theme, &p, &f), Some(Text::Res(label)));
        }
    }

    #[test]
    fn text_size_maps_old_scales_to_steps() {
        for (stored, label) in [
            (0.6, "text_size_smaller"),
            (0.85, "text_size_smaller"),
            (1.0, "text_size_medium"),
            (1.1, "text_size_large"),
            (1.15, "text_size_large"),
            (1.3, "text_size_larger"),
            (2.0, "text_size_larger"),
        ] {
            assert_eq!(text_size_label(stored), label, "{stored}");
        }
        let f = Facts::default();
        assert_eq!(
            shown(Row::TextSize, &[], &f),
            Some(Text::Res("text_size_medium"))
        );
    }

    #[test]
    fn font_falls_back_to_light_without_a_custom_file() {
        let f = Facts::default();
        assert_eq!(shown(Row::Font, &[], &f), Some(Text::Res("font_light")));
        let bold = [("BOLD_FONT", Value::Boolean(true))];
        assert_eq!(shown(Row::Font, &bold, &f), Some(Text::Res("font_regular")));
        for (n, label) in FONTS {
            let p = [("FONT_CHOICE", Value::Int(n))];
            assert_eq!(shown(Row::Font, &p, &f), Some(Text::Res(label)));
        }
        let custom = [("FONT_CHOICE", Value::Int(5))];
        assert_eq!(shown(Row::Font, &custom, &f), Some(Text::Res("font_light")));
        let loads = Facts {
            custom_font: true,
            ..Facts::default()
        };
        assert_eq!(
            shown(Row::Font, &custom, &loads),
            Some(Text::Res("font_custom"))
        );
        assert_eq!(font_label(9), "font_light");
    }

    #[test]
    fn alignment_names_the_side_the_user_sees() {
        assert_eq!(alignment_label(START, false), "left");
        assert_eq!(alignment_label(END, false), "right");
        assert_eq!(alignment_label(START, true), "right");
        assert_eq!(alignment_label(END, true), "left");
        assert_eq!(alignment_label(CENTER, true), "center");
        assert_eq!(alignment_label(3, false), "left");
        let f = Facts::default();
        let bottom = [
            ("HOME_ALIGNMENT", Value::Int(CENTER)),
            ("HOME_BOTTOM_ALIGNMENT", Value::Boolean(true)),
        ];
        assert_eq!(
            shown(Row::Alignment, &bottom, &f),
            Some(Text::AtBottom("center"))
        );
    }

    #[test]
    fn swipe_rows_follow_action_name_and_lock_access() {
        let f = Facts::default();
        assert_eq!(
            shown(Row::SwipeLeft, &[], &f),
            Some(Text::Plain("Camera".into()))
        );
        assert_eq!(
            shown(Row::SwipeRight, &[], &f),
            Some(Text::Plain("Phone".into()))
        );
        let off = [("SWIPE_LEFT_ENABLED", Value::Boolean(false))];
        assert_eq!(shown(Row::SwipeLeft, &off, &f), Some(Text::Res("none")));
        for action in 1..=9 {
            let p = [("SWIPE_RIGHT_ACTION", Value::Int(action))];
            let granted = Facts {
                lock_service: true,
                ..Facts::default()
            };
            assert_eq!(
                shown(Row::SwipeRight, &p, &granted),
                action_label(action).map(Text::Res)
            );
        }
        let lock = [("SWIPE_LEFT_ACTION", Value::Int(LOCK_SCREEN))];
        assert_eq!(
            shown(Row::SwipeLeft, &lock, &f),
            Some(Text::Res("lock_needs_access"))
        );
        let admin = Facts {
            admin: true,
            ..Facts::default()
        };
        assert_eq!(
            shown(Row::SwipeLeft, &lock, &admin),
            Some(Text::Res("lock_screen"))
        );
        let unknown = [("SWIPE_LEFT_ACTION", Value::Int(42))];
        assert_eq!(
            shown(Row::SwipeLeft, &unknown, &f),
            Some(Text::Plain("Camera".into()))
        );
    }

    #[test]
    fn double_tap_falls_back_to_lock_screen() {
        let granted = Facts {
            lock_service: true,
            ..Facts::default()
        };
        assert_eq!(
            shown(Row::DoubleTap, &[], &granted),
            Some(Text::Res("lock_screen"))
        );
        assert_eq!(
            shown(Row::DoubleTap, &[], &Facts::default()),
            Some(Text::Res("lock_needs_access"))
        );
        let quiet = [("DOUBLE_TAP_ACTION", Value::Int(QUIET_LIST))];
        assert_eq!(
            shown(Row::DoubleTap, &quiet, &granted),
            Some(Text::Res("lock_screen"))
        );
        let app = [("DOUBLE_TAP_ACTION", Value::Int(OPEN_APP))];
        assert_eq!(
            shown(Row::DoubleTap, &app, &granted),
            Some(Text::Res("open_app"))
        );
        let named = Facts {
            double_tap_app: Some("Clock".into()),
            ..granted
        };
        assert_eq!(
            shown(Row::DoubleTap, &app, &named),
            Some(Text::Plain("Clock".into()))
        );
    }

    #[test]
    fn lock_method_row_shows_only_when_it_helps() {
        let f = Facts::default();
        let p = map(&[]);
        assert_eq!(lock_method(Prefs(&p), &f), Some("lock_admin_off_row"));
        let service = Facts {
            lock_service: true,
            ..Facts::default()
        };
        assert!(!visible(Row::LockMethod, Prefs(&p), &service));
        let admin = Facts {
            admin: true,
            lock_service: true,
            ..Facts::default()
        };
        assert_eq!(lock_method(Prefs(&p), &admin), Some("lock_admin_on_row"));
        let no_lock = map(&[("DOUBLE_TAP_ACTION", Value::Int(NONE))]);
        assert_eq!(lock_method(Prefs(&no_lock), &f), None);
        // An unset swipe counts as Open app, not lock
        let swipe = map(&[
            ("DOUBLE_TAP_ACTION", Value::Int(NONE)),
            ("SWIPE_RIGHT_ACTION", Value::Int(LOCK_SCREEN)),
            ("SWIPE_RIGHT_ENABLED", Value::Boolean(false)),
        ]);
        assert_eq!(lock_method(Prefs(&swipe), &f), Some("lock_admin_off_row"));
    }

    #[test]
    fn wellbeing_rows_mark_missing_access() {
        let f = Facts::default();
        let limits = value(Row::AppLimits, Prefs(&map(&[])), &f);
        assert_eq!(
            limits,
            Some(Shown {
                text: Text::Res("quiet_needs_access"),
                accent: true
            })
        );
        let usage = Facts {
            usage: true,
            ..Facts::default()
        };
        let p = [
            (
                "BAD_HABIT_APPS",
                Value::String("a=15, b = 30,c=x,a=5".into()),
            ),
            ("MINDFUL_PAUSE_APPS", Value::String(" b ,d,".into())),
        ];
        assert_eq!(
            shown(Row::AppLimits, &p, &usage),
            Some(Text::Count("configured_app_count", 3))
        );
        assert_eq!(
            grayscale_label(false, true, true, true),
            ("grayscale_set_up", true)
        );
        assert_eq!(grayscale_label(true, true, false, false), ("on", false));
        assert_eq!(
            grayscale_label(true, false, false, true),
            ("grayscale_automatic", false)
        );
        assert_eq!(grayscale_label(true, false, false, false), ("off", false));
        assert_eq!(focus_label(true, false, false), "on");
        assert_eq!(focus_label(false, true, true), "focus_scheduled");
        assert_eq!(focus_label(false, true, false), "off");
        let scheduled = [
            ("FOCUS_SCHEDULE_ENABLED", Value::Boolean(true)),
            ("FOCUS_SCHEDULE", Value::String("127,540,1020".into())),
        ];
        assert_eq!(
            shown(Row::Focus, &scheduled, &f),
            Some(Text::Res("focus_scheduled"))
        );
        let quiet = Facts {
            quiet: Quiet::NeedsAccess,
            ..Facts::default()
        };
        assert_eq!(
            value(Row::Quiet, Prefs(&map(&[])), &quiet),
            Some(Shown {
                text: Text::Res("quiet_needs_access"),
                accent: true
            })
        );
    }

    #[test]
    fn weather_shows_place_or_state() {
        let f = Facts::default();
        assert_eq!(shown(Row::Weather, &[], &f), Some(Text::Res("off")));
        let on = [("WEATHER_ENABLED", Value::Boolean(true))];
        assert_eq!(shown(Row::Weather, &on, &f), Some(Text::Res("on")));
        let city = [
            ("WEATHER_ENABLED", Value::Boolean(true)),
            ("WEATHER_CITY_NAME", Value::String("Tartu".into())),
        ];
        assert_eq!(
            shown(Row::Weather, &city, &f),
            Some(Text::Plain("Tartu".into()))
        );
        assert_eq!(unused_weather_keys(true).len(), 3);
        assert!(unused_weather_keys(false).contains(&"WEATHER_LAT"));
    }

    #[test]
    fn visibility_follows_access_and_default_home() {
        let p = map(&[]);
        let f = Facts::default();
        assert!(!visible(Row::SortByUsage, Prefs(&p), &f));
        assert!(visible(Row::SetDefaultTop, Prefs(&p), &f));
        assert!(!visible(Row::SetDefault, Prefs(&p), &f));
        let home = Facts {
            usage: true,
            default_home: true,
            ..Facts::default()
        };
        assert!(visible(Row::SortByUsage, Prefs(&p), &home));
        assert!(!visible(Row::SetDefaultTop, Prefs(&p), &home));
        assert!(visible(Row::SetDefault, Prefs(&p), &home));
    }

    #[test]
    fn gesture_pickers_offer_the_kotlin_choices() {
        assert_eq!(
            gesture_choices(true, false),
            [
                OPEN_APP,
                NOTIFICATIONS,
                SEARCH,
                LOCK_SCREEN,
                CAMERA,
                FLASHLIGHT,
                FOCUS_25,
                NONE
            ]
        );
        assert_eq!(
            gesture_choices(false, true),
            [
                OPEN_APP,
                NOTIFICATIONS,
                SEARCH,
                LOCK_SCREEN,
                CAMERA,
                FLASHLIGHT,
                QUIET_LIST,
                FOCUS_25,
                GRAYSCALE,
                NONE
            ]
        );
        assert_eq!(
            double_tap_choices(true),
            [
                LOCK_SCREEN,
                OPEN_APP,
                NOTIFICATIONS,
                SEARCH,
                CAMERA,
                FLASHLIGHT,
                FOCUS_25,
                GRAYSCALE,
                NONE
            ]
        );
        assert_eq!(reverted_lock_action(LOCK_SCREEN), NONE);
        assert_eq!(reverted_lock_action(-1), -1);
        assert_eq!(reverted_lock_action(CAMERA), CAMERA);
    }

    #[test]
    fn letters_round_trip_in_stored_order() {
        let raw = "c:pkg.c:Main:UserHandle{0}, a:pkg.a::UserHandle{10},bad,c:pkg.x:X:U";
        let all = letters(raw);
        assert_eq!(all.len(), 2);
        assert_eq!(all[0], ('C', ("pkg.x".into(), "X".into(), "U".into())));
        assert_eq!(all[1].0, 'A');
        let app = (
            "p".to_string(),
            "q".to_string(),
            "UserHandle{0}".to_string(),
        );
        let added = with_letter(raw, 'Z', Some(app.clone()));
        assert_eq!(
            added,
            "C:pkg.x:X:U,A:pkg.a::UserHandle{10},Z:p:q:UserHandle{0}"
        );
        assert_eq!(
            with_letter(&added, 'C', None),
            "A:pkg.a::UserHandle{10},Z:p:q:UserHandle{0}"
        );
        assert_eq!(with_letter("", 'A', Some(app)), "A:p:q:UserHandle{0}");
    }

    #[test]
    fn hidden_count_uses_installed_apps_once_loaded() {
        let app = |package: &str, user, private| App {
            package: package.into(),
            user,
            private,
            ..App::default()
        };
        let apps = [
            app("a", 0, false),
            app("b", 10, false),
            app("c", 0, false),
            app("a", 11, true),
        ];
        let hidden: BTreeSet<String> = ["a|UserHandle{0}", "b", "gone|UserHandle{0}"]
            .iter()
            .map(|s| s.to_string())
            .collect();
        assert_eq!(hidden_count(&apps, &hidden, 0, false), 3);
        assert_eq!(hidden_count(&apps, &hidden, 0, true), 1);
        assert_eq!(hidden_count(&apps, &hidden, 10, true), 2);
    }

    #[test]
    fn layout_follows_the_resource_qualifiers() {
        assert_eq!(side_padding(411, 891), 0);
        assert_eq!(side_padding(891, 411), 64);
        assert_eq!(side_padding(560, 360), 100);
        assert_eq!(side_padding(800, 1280), 64);
        assert_eq!(side_padding(1280, 800), 360);
        assert_eq!(side_padding(1000, 700), 200);
        assert_eq!(side_padding(1700, 1000), 520);
        assert_eq!(sizes(411, 891).small, 18.0);
        assert_eq!(sizes(800, 1280).large, 32.0);
        assert_eq!(sizes(891, 411).gap, 24);
    }
}
