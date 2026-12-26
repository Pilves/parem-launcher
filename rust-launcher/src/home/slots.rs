//! Home shortcuts retain their activity and user, including inside folders.
use crate::{
    App, Result, Ui, home_rules,
    prefs::{Store, Value as Pref},
    query,
};
use serde_json::{Value, json};
use std::{
    collections::BTreeSet,
    sync::{Mutex, MutexGuard},
};

pub(super) const MAX_SLOTS: usize = 8;
pub(super) const FOLDER_LIMIT: usize = 4;
pub(super) const FOLDERS: &str = "FOLDER_DATA";

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Link {
    pub name: String,
    pub package: String,
    pub activity: String,
    pub user: String,
    pub url: String,
}

impl Link {
    pub fn from_app(app: &App, name: String) -> Self {
        Self {
            name,
            package: app.package.clone(),
            activity: app.activity.clone(),
            user: app.user_string(),
            url: String::new(),
        }
    }

    pub fn from_prefs(ui: &Ui, prefix: &str) -> Self {
        let link = Self {
            package: ui.string(&format!("{prefix}_PACKAGE")),
            activity: ui.string(&format!("{prefix}_CLASS_NAME")),
            user: ui.string(&format!("{prefix}_USER")),
            ..Default::default()
        };
        if ui.state.apps_ready && link.lost_automatic(&ui.state.apps, ui.state.user) {
            return Self::default();
        }
        link
    }

    /// Parem may have picked this clock by itself, here or on the phone that
    /// the settings came from. Without it, the system's clock opens.
    fn lost_automatic(&self, apps: &[App], owner: i32) -> bool {
        crate::apps::CLOCKS.contains(&self.package.as_str()) && self.current(apps, owner).is_none()
    }

    fn from_json(data: &Value) -> Self {
        let field = |key: &str| data[key].as_str().unwrap_or_default().to_owned();
        Self {
            name: field("appName"),
            package: field("packageName"),
            activity: field("activityClassName"),
            user: field("userString"),
            url: field("url"),
        }
    }

    fn as_json(&self) -> Value {
        let mut data = json!({"appName": self.name, "packageName": self.package,
            "activityClassName": self.activity, "userString": self.user});
        if !self.url.is_empty() {
            data["url"] = Value::String(self.url.clone());
        }
        data
    }

    pub fn present(&self) -> bool {
        !self.name.is_empty() || !self.package.is_empty() || !self.url.is_empty()
    }

    fn current<'a>(&self, apps: &'a [App], owner: i32) -> Option<&'a App> {
        // An update can replace the launcher activity. Prefer the original
        // entry, then another entry of that package in the same profile.
        let mut fallback = None;
        for app in apps {
            if app.private || app.package != self.package {
                continue;
            }
            let matches = if self.user.is_empty() {
                app.user == owner
            } else {
                self.user == app.user_string()
            };
            if matches {
                if app.activity == self.activity {
                    return Some(app);
                }
                fallback = Some(app);
            }
        }
        fallback
    }

    /// The profile of an app shortcut that is not the user's own.
    pub fn profile(&self, owner: i32) -> Option<i32> {
        if !self.url.is_empty() || self.package.is_empty() {
            return None;
        }
        crate::apps::profile_id(&self.user).filter(|user| *user != owner)
    }

    pub fn selection(self) -> Option<crate::apps::Selection> {
        if !self.url.is_empty() {
            return None;
        }
        crate::apps::Selection::new(self.package, self.activity, self.user)
    }

    pub fn resolve(&self, ui: &Ui) -> Option<App> {
        self.current(&ui.state.apps, ui.state.user).cloned()
    }

    fn saved_owner(&self, owner: i32, launcher: &str) -> Option<App> {
        // Only the process user is known before profile discovery. Imported
        // profile strings never authorize construction of a UserHandle.
        if self.package.trim().is_empty()
            || self.package == launcher
            || (!self.user.is_empty() && self.user != format!("UserHandle{{{owner}}}"))
        {
            return None;
        }
        Some(App {
            package: self.package.clone(),
            activity: self.activity.clone(),
            label: self.name.clone(),
            user: owner,
            ..App::default()
        })
    }

    fn launch_current(&self, ui: &mut Ui) -> Result {
        match self.resolve(ui) {
            Some(app) => ui.launch(&app),
            None => super::message(ui, "app_not_found"),
        }
    }

    pub fn launch(&self, ui: &mut Ui) -> Result {
        if !self.url.is_empty() {
            if let Some(url) = checked_url(ui, &self.url, false) {
                return ui.open_url(&url);
            }
            return super::message(ui, "unable_to_open_link");
        }
        if !ui.state.loading_apps {
            return self.launch_current(ui);
        }
        if let Some(saved) = self.saved_owner(ui.state.user, &ui.state.package) {
            return ui.launch(&self.resolve(ui).unwrap_or(saved));
        }
        // Wait for profile classification once. A missing, private or unreadable
        // profile in the resulting snapshot leaves the shortcut unavailable.
        let link = self.clone();
        ui.after_apps(move |ui| link.launch_current(ui))
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Folder {
    pub name: String,
    pub links: Vec<Link>,
}

impl Folder {
    fn from_json(data: &Value) -> Option<Self> {
        Some(Self {
            name: data.get("name")?.as_str()?.to_owned(),
            links: data
                .get("apps")?
                .as_array()?
                .iter()
                .map(Link::from_json)
                .filter(Link::present)
                .take(FOLDER_LIMIT)
                .collect(),
        })
    }

    fn as_json(&self) -> Value {
        json!({"name": self.name, "apps": self.links.iter().take(FOLDER_LIMIT).map(Link::as_json).collect::<Vec<_>>()})
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(super) struct Slot {
    pub link: Link,
    pub folder: Option<Folder>,
}

// Read the current snapshot on every tap without cloning the entire JSON
// string or allocating a parse error for the common no-folder case.
fn folders(prefs: &Store) -> Value {
    match prefs.values.get(FOLDERS) {
        Some(Pref::String(raw)) if !raw.is_empty() => serde_json::from_str(raw).unwrap_or_default(),
        _ => Value::Null,
    }
}

impl Slot {
    pub fn read(ui: &Ui, slot: usize) -> Self {
        Self::from_store(ui, slot, &folders(&ui.state.prefs))
    }

    pub fn all(ui: &Ui) -> Vec<Self> {
        let folders = folders(&ui.state.prefs);
        (1..=count(ui))
            .map(|slot| Self::from_store(ui, slot, &folders))
            .collect()
    }

    fn from_store(ui: &Ui, slot: usize, folders: &Value) -> Self {
        let field = |name| ui.string(&format!("APP_{name}_{slot}"));
        Self {
            link: Link {
                name: field("NAME"),
                package: field("PACKAGE"),
                activity: field("ACTIVITY_CLASS_NAME"),
                user: field("USER"),
                url: field("URL"),
            },
            folder: folders
                .as_object()
                .and_then(|map| map.get(&slot.to_string()))
                .and_then(Folder::from_json),
        }
    }

    pub fn title(&self) -> &str {
        self.folder.as_ref().map_or(&self.link.name, |f| &f.name)
    }

    pub fn occupied(&self) -> bool {
        self.folder.is_some() || self.link.present()
    }

    pub(super) fn icon<'a>(&self, apps: &'a [App], owner: i32) -> Option<&'a App> {
        if self.folder.is_some() || self.link.package.is_empty() {
            return None;
        }
        self.link.current(apps, owner)
    }

    pub fn save(&self, ui: &mut Ui, slot: usize) -> Result {
        if !(1..=MAX_SLOTS).contains(&slot) {
            return Ok(());
        }
        let mut folders = folders(&ui.state.prefs);
        if !folders.is_object() {
            folders = json!({});
        }
        let key = slot.to_string();
        let mut edits = Vec::with_capacity(6);
        if let Some(folder) = &self.folder {
            folders[key] = folder.as_json();
            edits.push((FOLDERS.to_owned(), Pref::String(folders.to_string())));
        } else if let Some(map) = folders.as_object_mut()
            && map.remove(&key).is_some()
        {
            edits.push((FOLDERS.to_owned(), Pref::String(folders.to_string())));
        }
        for (field, value) in [
            ("NAME", &self.link.name),
            ("PACKAGE", &self.link.package),
            ("ACTIVITY_CLASS_NAME", &self.link.activity),
            ("USER", &self.link.user),
            ("URL", &self.link.url),
        ] {
            edits.push((format!("APP_{field}_{slot}"), Pref::String(value.clone())));
        }
        ui.set_group(edits)
    }
}

/// An app this process has listed, in one profile. Only such an app can turn
/// out to be uninstalled: any other shortcut may wait for a restored app or
/// for a profile that is not set up yet.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub(crate) struct HomeCandidate {
    pub package: String,
    pub user: i32,
}

// Kept until Android confirms that an app is gone, whatever happens to the
// layout or the window that listed it.
static SEEN: Mutex<BTreeSet<HomeCandidate>> = Mutex::new(BTreeSet::new());

impl HomeCandidate {
    /// For Focus, which allows an app in every profile: whether an app that is
    /// missing here cannot be in another one.
    pub(crate) fn tracking(ui: &Ui) -> bool {
        ui.state.resumed
            && ui.state.monitor.is_some()
            && ui.state.default_home == Some(true)
            && ui.state.profiles == [ui.state.user]
            && !ui.boolean("SCHEDULED_JOBS_STALE", false)
    }

    fn all() -> MutexGuard<'static, BTreeSet<Self>> {
        SEEN.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub(crate) fn seen() -> Vec<Self> {
        Self::all().iter().cloned().collect()
    }

    /// Home never holds a private app, so there is no reason to remember one.
    /// While a card or drive is out, Android 11 and later answer for its apps
    /// as if they were uninstalled, so those are no evidence either.
    pub(crate) fn remember(apps: &[App]) {
        let mut seen = Self::all();
        for app in apps.iter().filter(|a| !a.private) {
            let entry = Self {
                package: app.package.clone(),
                user: app.user,
            };
            if app.external {
                seen.remove(&entry);
            } else {
                seen.insert(entry);
            }
        }
    }

    fn opened_by(&self, link: &Link, owner: i32) -> bool {
        link.url.is_empty()
            && link.package == self.package
            && if link.user.is_empty() {
                self.user == owner
            } else {
                link.user == format!("UserHandle{{{}}}", self.user)
            }
    }

    /// Empty the Home slots of apps that Android confirms are gone.
    pub(crate) fn clear(ui: &mut Ui, removed: &[Self]) -> Result<bool> {
        let owner = ui.state.user;
        let cleared = clear_slots(ui, |link| removed.iter().any(|a| a.opened_by(link, owner)))?;
        Self::all().retain(|app| !removed.contains(app));
        Ok(cleared)
    }

    /// Empty the Home slots of a removed work profile or clone.
    pub(crate) fn clear_profile(ui: &mut Ui, user: i32) -> Result<bool> {
        Self::all().retain(|app| app.user != user);
        let user = format!("UserHandle{{{user}}}");
        clear_slots(ui, |link| link.url.is_empty() && link.user == user)
    }
}

fn clear_slots(ui: &mut Ui, gone: impl Fn(&Link) -> bool) -> Result<bool> {
    // Another window may have saved a newer layout.
    ui.sync_settings()?;
    let mut keys = Vec::new();
    let mut guard = vec![
        FOLDERS.into(),
        "HOME_APPS_NUM".into(),
        "SCHEDULED_JOBS_STALE".into(),
    ];
    for (index, slot) in Slot::all(ui).iter().enumerate() {
        if slot.folder.is_some() || !gone(&slot.link) {
            continue;
        }
        let field = |name| format!("APP_{name}_{}", index + 1);
        // Keep the saved class, user, URL and folder data, just as on Android.
        keys.extend(["NAME", "PACKAGE"].map(field));
        guard.extend(["ACTIVITY_CLASS_NAME", "USER", "URL"].map(field));
    }
    ui.clear_strings_if_unchanged(keys, &guard)
}

pub(super) fn count(ui: &Ui) -> usize {
    ui.int("HOME_APPS_NUM", 4).clamp(0, MAX_SLOTS as i32) as usize
}

/// Bound labels to the Android text field's UTF-16 limit without cutting surrogate pairs.
pub(super) fn label(input: &str) -> String {
    let mut units = 0;
    input
        .trim()
        .chars()
        .take_while(|c| {
            units += c.len_utf16();
            units <= 40
        })
        .collect()
}

pub(super) fn visible(text: &str) -> bool {
    let points = text
        .chars()
        .filter(|c| {
            !c.is_control()
                && !c.is_whitespace()
                && !matches!(*c, '\u{00ad}' | '\u{061c}' | '\u{180e}' | '\u{200b}'..='\u{200f}'
            | '\u{202a}'..='\u{202e}' | '\u{2060}'..='\u{206f}' | '\u{feff}')
        })
        .map(|c| c as i32)
        .collect::<Vec<_>>();
    home_rules::visible_label(&points)
}

pub(super) fn web_url(input: &str, new_input: bool) -> Option<String> {
    let input = input.trim();
    if input.is_empty()
        || input
            .chars()
            .any(|c| c.is_whitespace() || c.is_control() || c == '\\')
    {
        return None;
    }
    let digit = input
        .split_once(':')
        .is_some_and(|(_, rest)| rest.starts_with(|c: char| c.is_ascii_digit()));
    let url = match query::web_scheme(input, new_input, digit) {
        1 => {
            let (scheme, rest) = input.split_once("://")?;
            format!("{}://{rest}", scheme.to_ascii_lowercase())
        }
        2 => format!("https://{input}"),
        _ => return None,
    };
    let (scheme, _) = url.split_once("://")?;
    if !matches!(scheme, "http" | "https") || host(&url).is_empty() {
        return None;
    }
    Some(url)
}

pub(crate) fn checked_url(ui: &mut Ui, input: &str, new_input: bool) -> Option<String> {
    let url = web_url(input, new_input)?;
    // java.net.URI enforces Android's authority and escape syntax, including
    // malformed percent encodings, on typed and previously stored values.
    let text = ui.js(&url).ok()?;
    if ui
        .env
        .new_object("java/net/URI", "(Ljava/lang/String;)V", &[(&text).into()])
        .is_err()
    {
        let _ = ui.env.exception_clear();
        return None;
    }
    Some(url)
}

pub(super) fn host(url: &str) -> &str {
    let authority = url
        .split_once("://")
        .map_or("", |(_, rest)| rest)
        .split(['/', '?', '#'])
        .next()
        .unwrap_or_default()
        .rsplit('@')
        .next()
        .unwrap_or_default();
    if authority.starts_with('[') {
        return authority.split_inclusive(']').next().unwrap_or_default();
    }
    let name = authority.split(':').next().unwrap_or_default();
    name.strip_prefix("www.").unwrap_or(name)
}

#[cfg(test)]
mod tests {
    use super::*;
    fn app(user: i32, activity: &str) -> App {
        App {
            package: "org.app".into(),
            activity: activity.into(),
            user,
            ..App::default()
        }
    }

    #[test]
    fn home_icons_wait_for_the_matching_public_profile_and_skip_folders() {
        let mut slot = Slot {
            link: Link::from_app(&app(10, "Old"), "Office".into()),
            folder: None,
        };
        let apps = [
            app(0, "Old"),
            App {
                private: true,
                ..app(10, "Old")
            },
            app(10, "Replacement"),
        ];
        assert_eq!(slot.icon(&[], 0), None);
        assert_eq!(slot.icon(&apps[..2], 0), None);
        assert_eq!(slot.icon(&apps, 0), Some(&apps[2]));
        slot.folder = Some(Folder::default());
        assert_eq!(slot.icon(&apps, 0), None);
        assert_eq!(Slot::default().icon(&apps, 0), None);
    }

    #[test]
    fn only_a_clock_parem_picks_by_itself_gives_way_when_it_is_gone() {
        let clock = |package: &str| Link {
            package: package.into(),
            user: "UserHandle{0}".into(),
            ..Link::default()
        };
        let google = App {
            package: crate::apps::CLOCKS[0].into(),
            ..App::default()
        };
        let saved = clock(crate::apps::CLOCKS[0]);
        assert!(saved.lost_automatic(&[app(0, "Main")], 0));
        assert!(!saved.lost_automatic(&[google], 0));
        assert!(!clock("org.chosen").lost_automatic(&[], 0));
        assert!(!Link::default().lost_automatic(&[], 0));
    }

    #[test]
    fn an_uninstalled_app_only_takes_the_shortcuts_of_its_own_profile() {
        let personal = HomeCandidate {
            package: "org.app".into(),
            user: 0,
        };
        let work = HomeCandidate {
            user: 10,
            ..personal.clone()
        };
        let mut link = Link::from_app(&app(0, "Main"), "Books".into());
        assert!(personal.opened_by(&link, 0) && !work.opened_by(&link, 0));
        // An update can move the launcher activity.
        link.activity = "Other".into();
        assert!(personal.opened_by(&link, 0));
        link.user.clear(); // A legacy personal shortcut.
        assert!(personal.opened_by(&link, 0) && !work.opened_by(&link, 0));
        link.user = "UserHandle{10}".into();
        assert!(!personal.opened_by(&link, 0) && work.opened_by(&link, 0));
        link.user = "malformed".into();
        assert!(!personal.opened_by(&link, 0) && !work.opened_by(&link, 0));
        link.user.clear();
        link.package = "org.other".into();
        assert!(!personal.opened_by(&link, 0));
        link.package = "org.app".into();
        link.url = "https://example.org".into();
        assert!(!personal.opened_by(&link, 0));
    }

    #[test]
    fn only_apps_that_cannot_come_back_by_themselves_are_remembered_until_confirmed() {
        let private = App {
            private: true,
            ..app(77, "Main")
        };
        HomeCandidate::remember(&[app(75, "Main"), private, app(76, "Main")]);
        HomeCandidate::remember(&[app(75, "Main")]);
        let users = || {
            let mut users: Vec<_> = HomeCandidate::seen().iter().map(|a| a.user).collect();
            users.retain(|user| (75..=77).contains(user));
            users
        };
        assert_eq!(users(), [75, 76]);
        // The app was moved to a card.
        HomeCandidate::remember(&[App {
            external: true,
            ..app(76, "Main")
        }]);
        assert_eq!(users(), [75]);
    }

    #[test]
    fn only_an_app_in_another_profile_is_marked() {
        let mut link = Link::from_app(&app(10, "Main"), "Notes".into());
        assert_eq!(link.profile(0), Some(10));
        assert_eq!(link.profile(10), None);
        link.url = "https://example.org".into();
        assert_eq!(link.profile(0), None);
        link.url.clear();
        link.user.clear(); // A legacy personal shortcut.
        assert_eq!(link.profile(0), None);
        assert_eq!(Link::default().profile(0), None);
    }

    #[test]
    fn prefer_exact_activity_then_recover_a_renamed_entry_in_the_same_profile() {
        let work = app(10, "Old");
        let link = Link::from_app(&work, "Office".into());
        let rows = [app(10, "Other"), work, app(10, "New"), app(0, "Old")];
        assert_eq!(link.current(&rows, 0), Some(&rows[1]));
        assert_eq!(link.current(&rows[2..], 0), Some(&rows[2]));
        assert_eq!(link.current(&rows[3..], 0), None);
        assert_eq!(link.activity, "Old");
    }

    #[test]
    fn cold_start_only_trusts_the_process_user_including_legacy_shortcuts() {
        let owner = app(7, "Main");
        let mut link = Link::from_app(&owner, "Notes".into());
        let saved = link.saved_owner(7, "launcher").unwrap();
        assert_eq!(
            (saved.user, saved.activity.as_str(), saved.private),
            (7, "Main", false)
        );
        assert_eq!(link.saved_owner(7, &link.package), None);
        link.user.clear();
        link.activity.clear();
        assert_eq!(link.saved_owner(7, "launcher").unwrap().user, 7);
        let rows = [owner, app(8, "Work")];
        assert_eq!(link.current(&rows, 7), Some(&rows[0]));
        assert_eq!(link.current(&rows[1..], 7), None);
        link.package.clear();
        assert_eq!(link.saved_owner(7, "launcher"), None);
    }

    #[test]
    fn pending_work_shortcut_requires_a_public_snapshot_entry() {
        let mut link = Link::from_app(&app(10, "Main"), "Work".into());
        let private = App {
            private: true,
            ..app(10, "Main")
        };
        assert_eq!(link.saved_owner(0, "launcher"), None);
        assert_eq!(link.current(&[], 0), None);
        assert_eq!(link.current(&[app(0, "Main"), private], 0), None);
        let rows = [app(0, "Main"), app(10, "New")];
        assert_eq!(link.current(&rows, 0), Some(&rows[1]));
        for invalid in ["10", "UserHandle{00}", "UserHandle{10}x", "UserHandle{-1}"] {
            link.user = invalid.into();
            assert_eq!(link.saved_owner(0, "launcher"), None);
            assert_eq!(link.current(&rows, 0), None);
        }
    }

    #[test]
    fn folder_snapshot_tracks_edits_and_handles_absent_or_invalid_data() {
        let mut prefs = Store::default();
        assert_eq!(folders(&prefs), Value::Null);
        for value in [
            Pref::String(String::new()),
            Pref::Int(1),
            Pref::String("{".into()),
        ] {
            prefs.values.insert(FOLDERS.into(), value);
            assert_eq!(folders(&prefs), Value::Null);
        }
        for name in ["Books", "Travel"] {
            let saved = json!({"2": {"name": name, "apps": []}});
            prefs
                .values
                .insert(FOLDERS.into(), Pref::String(saved.to_string()));
            assert_eq!(folders(&prefs), saved);
        }
        prefs.values.remove(FOLDERS);
        assert_eq!(folders(&prefs), Value::Null);
    }

    #[test]
    fn folders_preserve_profile_and_url_fields_and_limit_membership() {
        let mut folder = Folder {
            name: "Group".into(),
            links: vec![
                Link {
                    name: "Office".into(),
                    user: "UserHandle{10}".into(),
                    activity: "Main".into(),
                    package: "app".into(),
                    ..Link::default()
                },
                Link {
                    name: "Link".into(),
                    url: "https://example.org".into(),
                    ..Link::default()
                },
            ],
        };
        assert_eq!(Folder::from_json(&folder.as_json()), Some(folder.clone()));
        folder.links.extend(vec![folder.links[0].clone(); 4]);
        assert_eq!(Folder::from_json(&folder.as_json()).unwrap().links.len(), 4);
    }

    #[test]
    fn labels_and_websites_have_no_invisible_or_custom_scheme_shortcuts() {
        assert!(!visible("\u{00a0}\u{200b}\u{2060}\u{2800}"));
        assert!(visible("a\u{200d}"));
        assert_eq!(label(&format!("{}🚀", "x".repeat(39))), "x".repeat(39));
        assert_eq!(
            web_url("example.org", true).as_deref(),
            Some("https://example.org")
        );
        assert_eq!(
            web_url("HTTP://Example.org", true).as_deref(),
            Some("http://Example.org")
        );
        assert_eq!(host("https://www.example.org:8080/a#b"), "example.org");
        for bad in [
            "intent:foo",
            "javascript:void()",
            "https:///bad",
            "file:///x",
            "a b",
            "data:text/html,test",
        ] {
            assert_eq!(web_url(bad, true), None);
        }
    }
}
