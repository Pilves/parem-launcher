//! The build tool generates an array of Android string references in
//! this order. The launcher uses the same keys to read localized titles.
pub const ARRAY: &str = "drawer_setting_labels";

pub fn keys() -> impl Iterator<Item = &'static str> {
    SETTINGS
        .iter()
        .flat_map(|(name, aliases)| std::iter::once(*name).chain(aliases.iter().copied()))
}

// Title resource names double as settings routes. Aliases share their
// destination, and row order breaks ties between equal prefix matches.
pub const SETTINGS: &[(&str, &[&str])] = &[
    ("hidden_apps", &[]),
    (
        "settings_default_home",
        &[
            "settings_set_default_home",
            "set_as_default_launcher",
            "change_default_launcher",
        ],
    ),
    ("about_parem", &[]),
    ("export_settings", &[]),
    ("import_settings", &[]),
    ("send_feedback", &[]),
    ("crash_reports", &[]),
    ("apps_on_home_screen", &[]),
    ("settings_clock_date", &["show_date_time"]),
    ("home_layout_alignment", &[]),
    ("lock_home_layout", &[]),
    ("show_icons", &[]),
    ("sort_apps_by_usage", &[]),
    ("contact_search", &[]),
    ("search_history", &[]),
    ("auto_launch_single_match", &[]),
    ("widget_placement", &["menu_widgets"]),
    ("theme_mode", &["dark"]),
    ("text_size", &[]),
    ("font", &[]),
    ("daily_wallpaper_update", &[]),
    ("dim_wallpaper", &[]),
    ("settings_status_bar", &["notification_bar"]),
    ("weather", &[]),
    ("swipe_left_action", &[]),
    ("swipe_right_action", &[]),
    ("swipe_down_for", &[]),
    ("double_tap_action", &[]),
    ("auto_show_keyboard", &[]),
    ("gesture_letters", &[]),
    ("settings_calm_section", &["wellbeing"]),
    ("menu_week", &["screen_time"]),
    ("settings_screen_time_access", &["usage_access"]),
    ("app_limits", &["app_menu_mindful_pause"]),
    ("focus_mode", &[]),
    ("grayscale", &[]),
    ("settings_quiet_notifications", &["quiet_notif"]),
    ("quiet_allowed_apps", &[]),
    ("quiet_make_silent", &[]),
    ("github", &[]),
    ("privacy", &[]),
    ("licences", &[]),
    // The pages themselves, after the rows, so a row wins a shared start.
    ("home_screen", &[]),
    ("appearance", &[]),
    ("gestures", &[]),
    ("settings_app_list_search", &[]),
    ("settings_backup_android", &[]),
    ("menu_choose_wall", &[]),
    ("a11y_app_info", &[]),
];
