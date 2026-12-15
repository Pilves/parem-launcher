//! A search index belongs to exactly one ordered, visibility-filtered snapshot.
//! Keep Android's NFD decomposition, then pack once in the Rust core's UTF-16
//! format. Querying the snapshot makes no JNI calls.
use crate::{Result, Ui, search};
use jni::{
    JNIEnv,
    objects::{JString, JValue},
};

use std::rc::Rc;

/// Cache at most one public set of labels and one localized settings index
/// per Activity. Ordered labels are the complete input, so an alias, reorder
/// or visibility change cannot silently bind a match to another entry.
#[derive(Default)]
pub(crate) struct SearchCache {
    settings: Option<(bool, Rc<Settings>)>,
    apps: Option<AppLabels>,
}

struct AppLabels {
    stamp: i64,
    names: Vec<String>,
    index: Rc<Index>,
}

impl AppLabels {
    fn matches(&self, stamp: i64, apps: &[super::Item]) -> bool {
        self.stamp == stamp
            && self.names.len() == apps.len()
            && self
                .names
                .iter()
                .zip(apps)
                .all(|(name, app)| name == &app.title)
    }
}

impl SearchCache {
    pub(super) fn labels(
        &mut self,
        env: &mut JNIEnv,
        apps: &[super::Item],
        user: i32,
        reusable: bool,
    ) -> Result<Rc<Index>> {
        let stamp = crate::apps::package_stamp();
        let cache = reusable
            && apps
                .iter()
                .all(|item| item.app.user == user && !item.app.private);
        if cache
            && let Some(previous) = &self.apps
            && previous.matches(stamp, apps)
        {
            return Ok(previous.index.clone());
        }
        let mut index = Index::default();
        for app in apps {
            index.push(env, &app.title)?;
        }
        let index = Rc::new(index);
        if cache {
            self.apps = Some(AppLabels {
                index: index.clone(),
                stamp,
                names: apps.iter().map(|app| app.title.clone()).collect(),
            });
        }
        Ok(index)
    }
}

#[derive(Default)]
pub(crate) struct Index {
    data: Vec<i32>,
    // Raw case-insensitive matches can survive when locale-independent lower-
    // casing differs (e.g. dotless i, final sigma). Keep this fallback sparse.
    unicode: Vec<usize>,
    // Keep exact label boundaries for raw contains searches, without a
    // separate string allocation per contact or per shortcut key.
    folded: String,
    ends: Vec<usize>,
}

pub(crate) struct Term {
    data: Vec<i32>,
    raw: String,
    cross_ascii: bool,
}

fn decompose(env: &mut JNIEnv, label: &str) -> Result<String> {
    env.with_local_frame(5, |env| {
        let nfd = env
            .get_static_field(
                "java/text/Normalizer$Form",
                "NFD",
                "Ljava/text/Normalizer$Form;",
            )?
            .l()?;
        let source = env.new_string(label)?;
        let result = env
            .call_static_method(
                "java/text/Normalizer",
                "normalize",
                "(Ljava/lang/CharSequence;Ljava/text/Normalizer$Form;)Ljava/lang/String;",
                &[JValue::Object(&source), JValue::Object(&nfd)],
            )?
            .l()?;
        let result = JString::from(result);
        Ok(env.get_string(&result)?.into())
    })
}

fn pack(data: &mut Vec<i32>, flat: &str) {
    // In ASCII, case mapping does not change length and each byte is one
    // UTF-16 unit. Keep full-string lowercasing for contextual Unicode rules.
    let lowercase;
    let ascii = flat.is_ascii();
    let flat = if ascii {
        flat
    } else {
        lowercase = flat.to_lowercase();
        &lowercase
    };
    let start = data.len();
    // Every word after the first replaces at least one separator.
    data.reserve(flat.len() + 3);
    data.extend([0, 0]);
    let words = flat
        .split(|c: char| {
            c.is_whitespace()
                || matches!(c, '-' | '_' | '+' | ',' | '.' | '·' | ':' | '&' | '(' | ')')
        })
        .filter(|s| !s.is_empty());
    for word in words.clone() {
        let len = if ascii {
            word.len()
        } else {
            word.encode_utf16().count()
        } as i32;
        data.push(len);
        data[start] += len;
        data[start + 1] += 1;
    }
    for word in words {
        if ascii {
            data.extend(word.bytes().map(|b| i32::from(b.to_ascii_lowercase())));
        } else {
            data.extend(word.encode_utf16().map(i32::from));
        }
    }
}

// String.contains(ignoreCase = true) compares one simple case fold per
// character. Multi-character upper-case expansions do not count as a match.
pub(super) fn fold(text: &str) -> String {
    if text.is_ascii() {
        return text.to_ascii_lowercase();
    }
    text.chars()
        .map(|ch| {
            let mut upper = ch.to_uppercase();
            let first = upper.next().unwrap_or(ch);
            let unit = if upper.next().is_some() { ch } else { first };
            unit.to_lowercase().next().unwrap_or(unit)
        })
        .collect()
}

fn append(env: &mut JNIEnv, data: &mut Vec<i32>, text: &str) -> Result<()> {
    if text.is_ascii() {
        pack(data, text);
    } else {
        let mut flat = decompose(env, text)?;
        flat.retain(|c| !('\u{0300}'..='\u{036f}').contains(&c));
        pack(data, &flat);
    }
    Ok(())
}

impl Term {
    pub(crate) fn new(env: &mut JNIEnv, text: &str) -> Result<Self> {
        let mut data = Vec::new();
        append(env, &mut data, text)?;
        // For dotless i or long s, include the ASCII matches as well.
        let raw = fold(text);
        Ok(Self {
            data,
            cross_ascii: !text.is_ascii() && raw.is_ascii(),
            raw,
        })
    }
    pub(super) fn length(&self) -> i32 {
        self.data[0]
    }
    pub(super) fn multi(&self) -> bool {
        self.data[1] >= 2
    }
}

impl Index {
    pub(crate) fn push(&mut self, env: &mut JNIEnv, text: &str) -> Result<()> {
        append(env, &mut self.data, text)?;
        self.push_raw(text);
        Ok(())
    }

    fn push_raw(&mut self, text: &str) {
        if text.is_ascii() {
            let start = self.folded.len();
            self.folded.push_str(text);
            self.folded[start..].make_ascii_lowercase();
        } else {
            self.unicode.push(self.ends.len());
            self.folded.push_str(&fold(text));
        }
        self.ends.push(self.folded.len());
    }

    pub(crate) fn ranks(&self, query: &Term) -> Vec<i32> {
        let mut result = search::ranks(&self.data, &query.data, false);
        let mut fallback = |index: usize| {
            let start = if index == 0 { 0 } else { self.ends[index - 1] };
            if result[index] < 0 && self.folded[start..self.ends[index]].contains(&query.raw) {
                result[index] = 2;
            }
        };
        if query.cross_ascii {
            (0..self.ends.len()).for_each(fallback);
        } else {
            for &index in &self.unicode {
                fallback(index);
            }
        }
        result
    }
}

#[derive(Default)]
pub(super) struct Settings {
    titles: Vec<(&'static str, String)>,
    keys: Index,
    owners: Vec<usize>,
    // A row hidden by permission is withheld from suggestions but can
    // still protect a setting-like query from auto-launch.
    unavailable: Index,
}

impl Settings {
    pub(super) fn cached(ui: &mut Ui, usage: bool) -> Result<Rc<Self>> {
        if let Some((granted, settings)) = &ui.state.drawer_search.settings
            && usage == *granted
        {
            return Ok(settings.clone());
        }
        let settings = Rc::new(Self::load(ui, usage)?);
        ui.state.drawer_search.settings = Some((usage, settings.clone()));
        Ok(settings)
    }

    fn load(ui: &mut Ui, usage: bool) -> Result<Self> {
        let mut list = Self::default();
        for (name, aliases) in SETTINGS {
            let title = ui.s(name);
            let mut labels = vec![title.clone()];
            labels.extend(aliases.iter().map(|key| ui.s(key)));
            if *name == "settings_calm_section" {
                labels.extend(["wellbeing".to_owned(), "digital wellbeing".to_owned()]);
            }
            for label in labels.iter().filter(|s| !s.is_empty()) {
                if *name == "sort_apps_by_usage" && !usage {
                    append(ui.env, &mut list.unavailable.data, label)?;
                } else {
                    append(ui.env, &mut list.keys.data, label)?;
                    list.owners.push(list.titles.len());
                }
            }
            list.titles.push((name, title));
        }
        Ok(list)
    }

    pub(super) fn protects(&self, query: &Term) -> bool {
        query.length() > 0
            && (search::setting(&self.keys.data, &query.data) >= 0
                || search::setting(&self.unavailable.data, &query.data) >= 0)
    }

    pub(super) fn best(&self, query: &Term) -> Option<(&'static str, String)> {
        if query.length() < 3 {
            return None;
        }
        let pos = search::setting(&self.keys.data, &query.data);
        self.titles.get(*self.owners.get(pos as usize)?).cloned()
    }
}

// Title resource names double as settings routes. Aliases share their
// destination, and row order breaks ties between equal prefix matches.
const SETTINGS: &[(&str, &[&str])] = &[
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
    ("widget_placement", &[]),
    ("theme_mode", &[]),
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
    ("settings_screen_time_access", &["usage_access"]),
    ("app_limits", &[]),
    ("focus_mode", &[]),
    ("grayscale", &[]),
    ("settings_quiet_notifications", &["quiet_notif"]),
    ("quiet_allowed_apps", &[]),
    ("quiet_make_silent", &[]),
    ("github", &[]),
    ("privacy", &[]),
];

#[cfg(test)]
impl Term {
    pub(crate) fn plain(text: &str) -> Self {
        let mut data = Vec::new();
        pack(&mut data, text);
        let raw = fold(text);
        Self {
            data,
            cross_ascii: !text.is_ascii() && raw.is_ascii(),
            raw,
        }
    }
}
#[cfg(test)]
impl Index {
    pub(crate) fn plain(labels: &[&str]) -> Self {
        let mut index = Self::default();
        for name in labels {
            pack(&mut index.data, name);
            index.push_raw(name);
        }
        index
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn term(text: &str) -> Term {
        Term::plain(text)
    }
    #[test]
    fn search_tokens_and_utf16_width() {
        assert_eq!(
            term(" A+B_·C, 😀").data,
            [5, 4, 1, 1, 1, 2, 97, 98, 99, 55357, 56832]
        );
        assert_eq!(
            search::ranks(&term("Flash-Light").data, &term("fl li").data, false),
            [2]
        );
        assert_eq!(fold("Σςσı"), "σσσi");
        assert_ne!(fold("ß"), fold("ss"));
        let labels = Index::plain(&["Notes", "Mail", "Φως"]);
        assert_eq!(labels.ranks(&term("ſ")), [2, -1, -1]);
        assert_eq!(labels.ranks(&term("maıl")), [-1, 2, -1]);
        assert_eq!(labels.ranks(&term("σ")), [-1, -1, 2]);
    }
    #[test]
    fn packed_ascii_matches_utf16_including_empty_words_and_control_chars() {
        let all: String = (0u8..=127).map(char::from).collect();
        for sample in ["", " ___-- ", "A.B+xy", "d\tV\u{b}X\r\n", &all] {
            let lower = sample.to_lowercase();
            let words: Vec<_> = lower
                .split(|c: char| c.is_whitespace() || "-_+,.·:&()".contains(c))
                .filter(|s| !s.is_empty())
                .collect();
            let units: Vec<_> = words
                .iter()
                .flat_map(|w| w.encode_utf16().map(i32::from))
                .collect();
            let mut expected = vec![units.len() as i32, words.len() as i32];
            expected.extend(words.iter().map(|w| w.encode_utf16().count() as i32));
            expected.extend(units);
            assert_eq!(term(sample).data, expected);
        }
    }

    #[test]
    fn raw_fallback_stops_at_each_label_boundary() {
        let labels = Index::plain(&["Ma", "", "Il", "Mail", "Φως", "Σ", "😀"]);
        assert_eq!(labels.ranks(&term("maıl")), [-1, -1, -1, 2, -1, -1, -1]);
        assert_eq!(labels.ranks(&term("σ")), [-1, -1, -1, -1, 2, 0, -1]);
        assert_eq!(labels.ranks(&term("σσ")), [-1; 7]);
    }

    #[test]
    fn label_cache_is_ordered_and_bound_to_package_changes() {
        let cache = AppLabels {
            stamp: 4,
            names: vec!["Clock".into(), "Notes".into()],
            index: Rc::new(Index::default()),
        };
        let mut items = ["Clock", "Notes"].map(|title| super::super::Item {
            title: title.into(),
            app: crate::App::default(),
            detail: None,
            weight: 0,
            opens: 0,
            recent_install: false,
        });
        assert!(cache.matches(4, &items));
        assert!(!cache.matches(5, &items));
        assert!(!cache.matches(4, &items[..1]));
        items.swap(0, 1);
        assert!(!cache.matches(4, &items));
        items.swap(0, 1);
        items[1].title = "Memo".into();
        assert!(!cache.matches(4, &items));
    }

    #[test]
    fn settings_guard_includes_hidden_and_short_prefixes() {
        let mut settings = Settings::default();
        pack(&mut settings.keys.data, "Auto show keyboard");
        pack(&mut settings.keys.data, "Auto open");
        pack(&mut settings.unavailable.data, "Sort by usage");
        settings.titles = vec![("keyboard", "Keys".into()), ("auto", "Apps".into())];
        settings.owners = vec![0, 1];
        assert_eq!(settings.best(&term("key")).unwrap().0, "keyboard");
        assert_eq!(settings.best(&term("auto")).unwrap().0, "keyboard");
        assert!(settings.protects(&term("a")));
        assert!(settings.protects(&term("sort")));
        assert!(settings.best(&term("so")).is_none());
        assert!(settings.best(&term("sort")).is_none());
        assert!(!settings.protects(&term(" ")));
    }
}
