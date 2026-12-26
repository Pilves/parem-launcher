//! Settings has two levels: topics, then rows.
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
            Group("home_screen"),
            Group("appearance"),
            Group("gestures"),
            Group("settings_app_list_search"),
            Group("settings_calm_section"),
            Group("settings_backup_android"),
            Group("about_parem"),
        ],
    ),
    (
        "home_screen",
        &[
            Setting(HomeApps),
            Setting(Alignment),
            Setting(LayoutLock),
            Setting(DateTime),
            Setting(Weather),
            Setting(StatusBar),
            Setting(WidgetPlacement),
        ],
    ),
    (
        "appearance",
        &[
            Setting(Theme),
            Setting(TextSize),
            Setting(Font),
            Setting(ShowIcons),
            Wallpaper,
            Setting(DailyWallpaper),
            Setting(DimWallpaper),
        ],
    ),
    (
        "gestures",
        &[
            Setting(SwipeLeft),
            Setting(SwipeRight),
            Setting(SwipeDown),
            Setting(DoubleTap),
            Setting(LockMethod),
            Setting(GestureLetters),
        ],
    ),
    (
        "settings_app_list_search",
        &[
            Setting(HiddenApps),
            Setting(SortByUsage),
            Setting(AutoLaunch),
            Setting(AutoKeyboard),
            Setting(ContactSearch),
            Setting(SearchHistory),
        ],
    ),
    (
        "settings_calm_section",
        &[
            Setting(Focus),
            Week,
            Setting(AppLimits),
            Setting(ScreenTime),
            Setting(Quiet),
            Setting(Grayscale),
        ],
    ),
    (
        "settings_backup_android",
        &[
            Setting(Export),
            Setting(Import),
            Setting(SetDefault),
            AppInfo,
        ],
    ),
    (
        "about_parem",
        &[
            Setting(Feedback),
            Setting(Privacy),
            Setting(CrashReports),
            Setting(Licences),
            Setting(Github),
        ],
    ),
];

/// The one-line hint under a topic on the root. An explicit table, because
/// a missing string would show its raw key.
pub(super) fn hint(group: &str) -> Option<&'static str> {
    Some(match group {
        "home_screen" => "settings_hint_home",
        "appearance" => "settings_hint_appearance",
        "gestures" => "settings_hint_gestures",
        "settings_app_list_search" => "settings_hint_app_list",
        "settings_calm_section" => "settings_hint_calm",
        "settings_backup_android" => "settings_hint_backup",
        "about_parem" => "settings_hint_about",
        _ => return None,
    })
}

pub(super) fn group(id: usize) -> (&'static str, &'static [Entry]) {
    GROUPS.get(id).copied().unwrap_or(GROUPS[0])
}

pub(super) fn index(name: &str) -> usize {
    GROUPS
        .iter()
        .position(|(key, _)| *key == name)
        .unwrap_or_default()
}

/// The page a search for a topic opens. Entries without a setting of their
/// own open the page that lists them.
pub(super) fn topic(key: &str) -> Option<usize> {
    let entry = match key {
        "menu_week" => Week,
        "menu_choose_wall" => Wallpaper,
        "a11y_app_info" => AppInfo,
        _ => return GROUPS.iter().position(|(name, _)| *name == key),
    };
    parent(entry)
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
        let strings = include_str!("../../shared-res/values/strings.xml");
        let mut seen = Vec::new();
        for (i, (key, entries)) in GROUPS.iter().enumerate() {
            assert_eq!(index(key), i);
            if i == 0 {
                assert!((5..=8).contains(&entries.len()));
            } else {
                assert!((1..=9).contains(&entries.len()), "{key}");
                assert_eq!(parent(Group(key)), Some(0), "{key}");
            }
            for &entry in *entries {
                assert!(!seen.contains(&entry));
                seen.push(entry);
                if i == 0 {
                    let Group(name) = entry else {
                        panic!("{entry:?}")
                    };
                    let hint = hint(name).expect(name);
                    for key in [name, hint] {
                        assert!(strings.contains(&format!("name=\"{key}\"")), "{key}");
                    }
                } else {
                    assert!(!matches!(entry, Group(_)), "{key}");
                }
            }
        }
        for (key, page) in [
            ("gestures", "gestures"),
            ("about_parem", "about_parem"),
            ("menu_week", "settings_calm_section"),
            ("menu_choose_wall", "appearance"),
            ("a11y_app_info", "settings_backup_android"),
        ] {
            assert_eq!(topic(key), Some(index(page)), "{key}");
        }
        assert_eq!(topic("weather"), None);
        for spec in ROWS {
            let (i, Some(Target::Row(row))) = destination(Target::Row(spec.row)) else {
                panic!()
            };
            assert!(group(i).1.contains(&Setting(row)), "{row:?}");
        }
    }
}
