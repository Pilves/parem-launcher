//! Settings has a single page. Branches change the visible rows in place.
//! Search and Back use the same tree as the renderer.
use super::table::{Row, Target};

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Entry {
    Group(&'static str),
    Setting(Row),
    Week,
    Wallpaper,
    AppInfo,
}

use Entry::*;
use Row::*;

pub(super) const ROOT: &str = "settings";
const GROUPS: &[(&str, &[Entry])] = &[
    (
        ROOT,
        &[
            Group("menu_home_apps"),
            Group("settings_calm_section"),
            Group("settings_backup_section"),
        ],
    ),
    (
        "menu_home_apps",
        &[
            Group("home_screen"),
            Group("appearance"),
            Group("menu_drawer_gestures"),
        ],
    ),
    (
        "home_screen",
        &[
            Group("menu_layout"),
            Group("menu_clock_weather"),
            Setting(WidgetPlacement),
        ],
    ),
    (
        "menu_layout",
        &[Setting(HomeApps), Setting(Alignment), Setting(LayoutLock)],
    ),
    (
        "menu_clock_weather",
        &[Setting(DateTime), Setting(Weather), Setting(StatusBar)],
    ),
    (
        "appearance",
        &[
            Setting(Theme),
            Group("menu_text_icons"),
            Group("app_menu_wallpaper"),
        ],
    ),
    (
        "menu_text_icons",
        &[Setting(TextSize), Setting(Font), Setting(ShowIcons)],
    ),
    (
        "app_menu_wallpaper",
        &[Wallpaper, Setting(DailyWallpaper), Setting(DimWallpaper)],
    ),
    (
        "menu_drawer_gestures",
        &[
            Group("menu_list"),
            Group("settings_search_section"),
            Group("gestures"),
        ],
    ),
    (
        "menu_list",
        &[
            Setting(SortByUsage),
            Setting(HiddenApps),
            Setting(AutoLaunch),
        ],
    ),
    (
        "settings_search_section",
        &[
            Setting(AutoKeyboard),
            Setting(ContactSearch),
            Setting(SearchHistory),
        ],
    ),
    (
        "gestures",
        &[
            Group("menu_swipes"),
            Setting(DoubleTap),
            Setting(GestureLetters),
        ],
    ),
    (
        "menu_swipes",
        &[Setting(SwipeLeft), Setting(SwipeRight), Setting(SwipeDown)],
    ),
    (
        "settings_calm_section",
        &[
            Setting(Focus),
            Group("screen_time"),
            Group("menu_quiet_gray"),
        ],
    ),
    (
        "screen_time",
        &[Week, Setting(AppLimits), Setting(ScreenTime)],
    ),
    ("menu_quiet_gray", &[Setting(Quiet), Setting(Grayscale)]),
    (
        "settings_backup_section",
        &[
            Group("menu_backup"),
            Group("menu_android"),
            Group("about_parem"),
        ],
    ),
    ("menu_backup", &[Setting(Export), Setting(Import)]),
    (
        "menu_android",
        &[Setting(SetDefault), AppInfo, Setting(LockMethod)],
    ),
    (
        "about_parem",
        &[Setting(Github), Group("menu_privacy"), Setting(Licences)],
    ),
    ("menu_privacy", &[Setting(Privacy), Setting(CrashReports)]),
];

pub(super) fn group(id: usize) -> (&'static str, &'static [Entry]) {
    GROUPS.get(id).copied().unwrap_or(GROUPS[0])
}

pub(super) fn index(name: &str) -> usize {
    GROUPS
        .iter()
        .position(|(key, _)| *key == name)
        .unwrap_or_default()
}

pub(super) fn parent(entry: Entry) -> Option<usize> {
    GROUPS.iter().position(|(_, items)| items.contains(&entry))
}

pub(super) fn destination(target: Target) -> (usize, Option<Target>) {
    let row = match target {
        Target::Row(About) => Github,
        Target::Row(SetDefaultTop) => SetDefault,
        Target::Row(row) => row,
        _ => Quiet,
    };
    (
        parent(Setting(row)).unwrap_or_default(),
        Some(match target {
            Target::Row(_) => Target::Row(row),
            special => special,
        }),
    )
}

#[cfg(test)]
mod tests {
    use super::super::table::ROWS;
    use super::*;
    #[test]
    fn every_setting_is_reachable_once_and_every_branch_fits() {
        let mut seen = Vec::new();
        for (i, (key, entries)) in GROUPS.iter().enumerate() {
            assert_eq!(index(key), i);
            assert!((1..=3).contains(&entries.len()));
            for &entry in *entries {
                assert!(!seen.contains(&entry));
                seen.push(entry);
                if let Group(child) = entry {
                    assert!(index(child) > i);
                }
            }
            if i > 0 {
                assert!(parent(Group(key)).is_some());
            }
        }
        for spec in ROWS {
            let (i, Some(Target::Row(row))) = destination(Target::Row(spec.row)) else {
                panic!()
            };
            assert!(group(i).1.contains(&Setting(row)), "{row:?}");
        }
    }
}
