//! Optional, drawer-scoped sources. Only visible parents can contribute a
//! shortcut. Contact data stays in memory and phone numbers are never indexed.
use super::index::{Index, Normalizer, Term, fold};
use crate::{App, Obj, Page, Result, Ui, apps::java_string, search, sheet::Row};
use jni::{JNIEnv, objects::JValue};
use std::{
    collections::{BTreeSet, HashMap, HashSet},
    sync::{Arc, Weak},
};

const ENABLED: &str = "CONTACT_SEARCH_ENABLED";
const CONTACTS: &str = "android.permission.READ_CONTACTS";
const REQUEST: i32 = 2091;

fn granted(env: &mut JNIEnv, context: &Obj) -> Result<bool> {
    let name = env.new_string(CONTACTS)?;
    Ok(env
        .call_method(
            context,
            "checkSelfPermission",
            "(Ljava/lang/String;)I",
            &[JValue::Object(&name)],
        )?
        .i()?
        == 0)
}

pub(super) fn active(ui: &mut Ui) -> Result<bool> {
    Ok(ui.boolean(ENABLED, false) && granted(ui.env, ui.activity)?)
}

fn disclosure(ui: &mut Ui, denied: bool) -> Result {
    ui.sheet(|ui, sheet| {
        let title = ui.s("contact_search");
        let body = ui.s(if denied {
            "contact_search_denied"
        } else {
            "contact_search_disclosure"
        });
        sheet.title(ui, &title)?;
        sheet.message(ui, &body)?;
        let button = ui.s(if denied { "open_app_settings" } else { "agree" });
        sheet.row(ui, Row::new(&button).primary(), move |ui| {
            if denied {
                let data = format!("package:{}", ui.state.package);
                return ui
                    .start_action("android.settings.APPLICATION_DETAILS_SETTINGS", Some(&data));
            }
            let permission = ui.js(CONTACTS)?;
            let names = ui.env.new_object_array(1, "java/lang/String", permission)?;
            ui.env.call_method(
                ui.activity,
                "requestPermissions",
                "([Ljava/lang/String;I)V",
                &[JValue::Object(&names), JValue::Int(REQUEST)],
            )?;
            Ok(())
        })?;
        let cancel = ui.s("not_now");
        sheet.row(ui, Row::new(&cancel), |_| Ok(()))?;
        Ok(())
    })
}

/// The settings toggle is the only permission request path.
pub fn contact_search(ui: &mut Ui, enabled: bool) -> Result {
    if enabled && !granted(ui.env, ui.activity)? {
        return disclosure(ui, false);
    }
    ui.state.drawer.people = People::default();
    ui.set_boolean(ENABLED, enabled)?;
    ui.refresh()
}

pub fn permission_result(ui: &mut Ui, request: i32, allowed: bool) -> Result<bool> {
    if request != REQUEST {
        return Ok(false);
    }
    let allowed = allowed && granted(ui.env, ui.activity)?;
    ui.set_boolean(ENABLED, allowed)?;
    ui.refresh()?;
    if !allowed {
        let name = ui.js(CONTACTS)?;
        if !ui
            .env
            .call_method(
                ui.activity,
                "shouldShowRequestPermissionRationale",
                "(Ljava/lang/String;)Z",
                &[JValue::Object(&name)],
            )?
            .z()?
        {
            disclosure(ui, true)?;
        }
    }
    Ok(true)
}

#[derive(Default)]
pub(super) struct People {
    loading: Option<Arc<()>>,
    rows: Vec<(String, String)>,
    keys: Index,
    order: Vec<i32>,
}

impl People {
    // Closing the drawer or revoking contacts drops the only strong
    // reference, including while the worker is still reading the cursor.
    fn begin(&mut self) -> Weak<()> {
        Arc::downgrade(self.loading.insert(Arc::new(())))
    }

    /// The closest contact's name and number, and whether the text starts one
    /// of its names. Letters inside a name match almost any short query.
    pub(super) fn best(&self, query: &Term, trimmed: &str) -> Option<(String, String, bool)> {
        if self.rows.is_empty()
            || trimmed.encode_utf16().count() < 2
            || !trimmed.chars().any(char::is_alphabetic)
        {
            return None;
        }
        let ranks = self.keys.ranks(query);
        let index = *search::contacts(&ranks, &self.order, 1)?.first()? as usize;
        let (name, number) = self.rows.get(index)?.clone();
        Some((name, number, ranks[index] <= 1))
    }
}

// Rust's Alphabetic also admits some combining marks and letter numbers.
// Android's contact gate only accepts Unicode Letter. Ask the platform only
// after we have a possible hit and no ASCII letter already proves eligibility.
pub(super) fn contains_letter(env: &mut JNIEnv, query: &str) -> Result<bool> {
    if query.bytes().any(|b| b.is_ascii_alphabetic()) {
        return Ok(true);
    }
    for ch in query
        .chars()
        .filter(|ch| !ch.is_ascii() && ch.is_alphabetic())
    {
        if env
            .call_static_method(
                "java/lang/Character",
                "isLetter",
                "(I)Z",
                &[JValue::Int(ch as i32)],
            )?
            .z()?
        {
            return Ok(true);
        }
    }
    Ok(false)
}

fn column(env: &mut JNIEnv, cursor: &Obj, index: i32) -> Result<String> {
    let value = env
        .call_method(
            cursor,
            "getString",
            "(I)Ljava/lang/String;",
            &[JValue::Int(index)],
        )?
        .l()?;
    java_string(env, value)
}

fn contact_row(
    seen: &mut HashSet<String>,
    lookup: String,
    fields: impl FnOnce() -> Result<(String, String)>,
) -> Result<Option<(String, String)>> {
    // The provider returns a row per number. Keep the first usable one,
    // avoiding two more cursor reads for each additional number.
    if !lookup.is_empty() && seen.contains(&lookup) {
        return Ok(None);
    }
    let (name, phone) = fields()?;
    let trimmed = |value: String| {
        let text = value.trim();
        if text.len() == value.len() {
            value
        } else {
            text.to_owned()
        }
    };
    let (name, phone) = (trimmed(name), trimmed(phone));
    if name.is_empty() || phone.is_empty() {
        return Ok(None);
    }
    let key = if lookup.is_empty() {
        format!("{name}|{phone}")
    } else {
        lookup
    };
    Ok(seen.insert(key).then_some((name, phone)))
}

fn scan_contacts(env: &mut JNIEnv, cursor: &Obj, ticket: &Weak<()>) -> Result<People> {
    let mut people = People::default();
    let mut seen = HashSet::new();
    let mut names = Vec::new();
    let mut nfd = Normalizer::default();
    while people.rows.len() < 2000 {
        if ticket.strong_count() == 0 {
            return Ok(People::default());
        }
        if !env.call_method(cursor, "moveToNext", "()Z", &[])?.z()? {
            break;
        }
        let row = env.with_local_frame(12, |env| {
            contact_row(&mut seen, column(env, cursor, 0)?, || {
                Ok((column(env, cursor, 1)?, column(env, cursor, 2)?))
            })
        })?;
        let Some((name, phone)) = row else {
            continue;
        };
        people.keys.push_with(env, &mut nfd, &name)?;
        names.push(name.to_lowercase().encode_utf16().collect::<Vec<_>>());
        people.rows.push((name, phone));
    }
    people.order = (0..people.rows.len() as i32).collect();
    people
        .order
        .sort_by(|&a, &b| names[a as usize].cmp(&names[b as usize]));
    Ok(people)
}

fn load_contacts(env: &mut JNIEnv, ctx: &Obj, ticket: &Weak<()>) -> Result<People> {
    // Re-check the OS grant and opt-in on the worker, not only when the
    // drawer opens. A revoked permission must prevent a provider read.
    if ticket.strong_count() == 0 || !granted(env, ctx)? {
        return Ok(People::default());
    }
    let prefs = crate::prefs::open(env, ctx, crate::prefs::NAME)?;
    let toggle = env.new_string(ENABLED)?;
    if !env
        .call_method(
            &prefs,
            "getBoolean",
            "(Ljava/lang/String;Z)Z",
            &[JValue::Object(&toggle), JValue::Bool(0)],
        )?
        .z()?
    {
        return Ok(People::default());
    }
    let resolver = env
        .call_method(
            ctx,
            "getContentResolver",
            "()Landroid/content/ContentResolver;",
            &[],
        )?
        .l()?;
    let phones = env
        .get_static_field(
            "android/provider/ContactsContract$CommonDataKinds$Phone",
            "CONTENT_URI",
            "Landroid/net/Uri;",
        )?
        .l()?;
    let columns = env.new_object_array(3, "java/lang/String", Obj::null())?;
    for (i, key) in ["lookup", "display_name", "data1"].iter().enumerate() {
        let entry = env.new_string(key)?;
        env.set_object_array_element(&columns, i as i32, entry)?;
    }
    let sort = env.new_string("display_name COLLATE NOCASE ASC")?;
    let cursor = env.call_method(&resolver, "query",
        "(Landroid/net/Uri;[Ljava/lang/String;Ljava/lang/String;[Ljava/lang/String;Ljava/lang/String;)Landroid/database/Cursor;",
        &[JValue::Object(&phones), JValue::Object(&columns), JValue::Object(&Obj::null()),
          JValue::Object(&Obj::null()), JValue::Object(&sort)])?.l()?;
    if cursor.is_null() {
        return Ok(People::default());
    }
    let result = scan_contacts(env, &cursor, ticket);
    // Always close after OEM database errors, including a mid-query revocation.
    if result.is_err() {
        env.exception_clear()?
    }
    env.call_method(&cursor, "close", "()V", &[])?;
    result
}

#[derive(Clone)]
pub(super) struct Shortcut {
    pub app: usize,
    pub id: String,
    pub label: String,
}

// Activity-scoped, memory only. Never retain app indices or display names
// across drawer opens. They can change independently of the OS shortcuts.
#[derive(Default)]
pub(crate) struct ShortcutCache {
    pub(super) revision: u64,
    saved: Option<Snapshot>,
}

#[derive(Clone, Copy, PartialEq, Eq)]
struct Version {
    package_stamp: i64,
    app_generation: u64,
    revision: u64,
}

impl Version {
    fn current(ui: &Ui) -> Self {
        Self {
            package_stamp: crate::apps::package_stamp(),
            app_generation: ui.state.app_generation,
            revision: ui.state.shortcuts.revision,
        }
    }
}

impl ShortcutCache {
    pub(super) fn invalidate(&mut self) {
        self.revision = self.revision.wrapping_add(1);
        self.saved = None;
    }

    fn take(&mut self, version: Version, hidden: &BTreeSet<String>, reusable: bool) -> Profiles {
        // Moving it into the worker also drops the old data on a failed
        // permission check, a partial read or a discarded screen callback.
        self.saved
            .take()
            .filter(|s| reusable && s.version == version && &s.hidden == hidden)
            .map(|s| s.profiles)
            .unwrap_or_default()
    }
}

type Profiles = HashMap<String, Vec<Raw>>;

struct Snapshot {
    version: Version,
    hidden: BTreeSet<String>,
    profiles: Profiles,
}

struct Raw {
    package: String,
    id: String,
    label: String,
    rank: i32,
}

#[derive(Default)]
pub(super) struct Shortcuts {
    loading: Option<Arc<()>>,
    rows: Vec<Shortcut>,
    keys: Index,
    order: Vec<i32>,
}

impl Shortcuts {
    // Replacing a snapshot, receiving a shortcut change or leaving this
    // drawer drops the only strong reference to its pending read.
    fn begin(&mut self) -> Weak<()> {
        Arc::downgrade(self.loading.insert(Arc::new(())))
    }

    pub(super) fn cancel_loading(&mut self) -> bool {
        self.loading.take().is_some()
    }

    pub(super) fn matches(&self, term: &Term) -> Vec<Shortcut> {
        if self.rows.is_empty() || term.length() < 3 {
            return Vec::new();
        }
        let ranks = self.keys.ranks(term);
        search::shortcuts(&ranks, &self.order, term.multi(), 5)
            .unwrap_or_default()
            .into_iter()
            .map(|pos| self.rows[pos as usize].clone())
            .collect()
    }
}

// Match the exact UserHandle text used for app keys. A hash is not a
// profile identifier, and an unavailable profile has no fallback parent.
#[derive(Default)]
struct Profile {
    private: bool,
    apps: HashMap<String, (usize, String)>,
}

type Parents = HashMap<String, Profile>;

fn parent_rows<'a>(
    apps: impl ExactSizeIterator<Item = (&'a App, &'a str)>,
    previous: &Profiles,
) -> Parents {
    let count = apps.len();
    let mut users = HashMap::new();
    for (i, (app, label)) in apps.enumerate() {
        // A live query needs every visible package. On a warm drawer only
        // copy shortcut parents, unless indexing them costs a full list too.
        let (_, profile, needed) = users.entry(app.user).or_insert_with(|| {
            let key = app.user_string();
            let needed = previous
                .get(&key)
                .filter(|rows| rows.len() < count)
                .map(|rows| {
                    rows.iter()
                        .map(|row| row.package.as_str())
                        .collect::<HashSet<_>>()
                });
            let mut profile = Profile::default();
            if let Some(packages) = &needed {
                profile.apps.reserve(packages.len());
            }
            (key, profile, needed)
        });
        profile.private |= app.private;
        if !profile.private
            && needed
                .as_ref()
                .is_some_and(|set| !set.contains(app.package.as_str()))
        {
            continue;
        }
        profile
            .apps
            .entry(app.package.clone())
            .or_insert_with(|| (i, label.to_owned()));
    }
    users
        .into_values()
        .map(|(key, profile, _)| (key, profile))
        .collect()
}

fn for_user(
    env: &mut JNIEnv,
    launcher: &Obj,
    user: &Obj,
    parents: &Profile,
    ticket: &Weak<()>,
) -> Result<Vec<Raw>> {
    if ticket.strong_count() == 0 {
        return Ok(Vec::new());
    }
    let query = env.new_object("android/content/pm/LauncherApps$ShortcutQuery", "()V", &[])?;
    // FLAG_MATCH_DYNAMIC | FLAG_MATCH_PINNED | FLAG_MATCH_MANIFEST
    env.call_method(
        &query,
        "setQueryFlags",
        "(I)Landroid/content/pm/LauncherApps$ShortcutQuery;",
        &[JValue::Int(1 | 2 | 8)],
    )?;
    let list = env.call_method(launcher, "getShortcuts",
       "(Landroid/content/pm/LauncherApps$ShortcutQuery;Landroid/os/UserHandle;)Ljava/util/List;",
       &[JValue::Object(&query), JValue::Object(user)])?.l()?;
    let mut rows = Vec::new();
    if list.is_null() {
        return Ok(rows);
    }
    for i in 0..env.call_method(&list, "size", "()I", &[])?.i()? {
        if ticket.strong_count() == 0 {
            return Ok(Vec::new());
        }
        env.with_local_frame(16, |env| -> Result {
            let item = env
                .call_method(&list, "get", "(I)Ljava/lang/Object;", &[JValue::Int(i)])?
                .l()?;
            if !env.call_method(&item, "isEnabled", "()Z", &[])?.z()? {
                return Ok(());
            }
            let package = env
                .call_method(&item, "getPackage", "()Ljava/lang/String;", &[])?
                .l()?;
            let package = java_string(env, package)?;
            if !parents.apps.contains_key(&package) {
                return Ok(());
            }
            let text = env
                .call_method(&item, "getShortLabel", "()Ljava/lang/CharSequence;", &[])?
                .l()?;
            if text.is_null() {
                return Ok(());
            }
            let label = env
                .call_method(&text, "toString", "()Ljava/lang/String;", &[])?
                .l()?;
            let label = java_string(env, label)?;
            if label.trim().is_empty() {
                return Ok(());
            }
            let id = env
                .call_method(&item, "getId", "()Ljava/lang/String;", &[])?
                .l()?;
            let id = java_string(env, id)?;
            let rank = env.call_method(&item, "getRank", "()I", &[])?.i()?;
            rows.push(Raw {
                package,
                id,
                label,
                rank,
            });
            Ok(())
        })?;
    }
    Ok(rows)
}

fn service<'j>(env: &mut JNIEnv<'j>, ctx: &Obj, name: &str) -> Result<Obj<'j>> {
    let name = env.new_string(name)?;
    env.call_method(
        ctx,
        "getSystemService",
        "(Ljava/lang/String;)Ljava/lang/Object;",
        &[JValue::Object(&name)],
    )?
    .l()
}

impl Profile {
    fn read(
        &self,
        key: &str,
        unavailable: bool,
        previous: &mut Profiles,
        query: impl FnOnce() -> Result<Vec<Raw>>,
    ) -> Result<Option<Vec<Raw>>> {
        if unavailable {
            return Ok(None);
        }
        if !self.private
            && let Some(rows) = previous.remove(key)
        {
            return Ok(Some(rows));
        }
        query().map(Some)
    }

    fn remember(&self, key: String, rows: Vec<Raw>, fresh: &mut Profiles) {
        if !self.private {
            fresh.insert(key, rows);
        }
    }
}

fn load_shortcuts(
    env: &mut JNIEnv,
    ctx: &Obj,
    parents: &Parents,
    mut previous: Profiles,
    ticket: &Weak<()>,
) -> Result<(Shortcuts, Option<Profiles>)> {
    if ticket.strong_count() == 0 {
        return Ok((Shortcuts::default(), None));
    }
    let mut shortcuts = Shortcuts::default();
    let launcher = service(env, ctx, "launcherapps")?;
    // No callbacks are guaranteed while another launcher holds the role.
    // Always recheck the grant and active profiles before reading the cache.
    if !env
        .call_method(&launcher, "hasShortcutHostPermission", "()Z", &[])?
        .z()?
    {
        return Ok((shortcuts, None));
    }
    let users = service(env, ctx, "user")?;
    let profiles = env
        .call_method(&users, "getUserProfiles", "()Ljava/util/List;", &[])?
        .l()?;
    let mut fresh = Profiles::new();
    let mut complete = true;
    let mut order = Vec::new();
    let mut nfd = Normalizer::default();
    for i in 0..env.call_method(&profiles, "size", "()I", &[])?.i()? {
        if ticket.strong_count() == 0 {
            return Ok((Shortcuts::default(), None));
        }
        let profile = env
            .call_method(&profiles, "get", "(I)Ljava/lang/Object;", &[JValue::Int(i)])?
            .l()?;
        let key = crate::bridge::to_string(env, &profile)?;
        let Some(parent) = parents.get(&key) else {
            env.delete_local_ref(profile)?;
            continue;
        };
        let read = env.with_local_frame(8, |env| {
            let quiet = env
                .call_method(
                    &users,
                    "isQuietModeEnabled",
                    "(Landroid/os/UserHandle;)Z",
                    &[JValue::Object(&profile)],
                )?
                .z()?;
            // A stopped work profile can report quiet=false. A live
            // getShortcuts call would reject it, so check before reuse.
            let unavailable = quiet
                || (previous.contains_key(&key)
                    && !env
                        .call_method(
                            &users,
                            "isUserUnlocked",
                            "(Landroid/os/UserHandle;)Z",
                            &[JValue::Object(&profile)],
                        )?
                        .z()?);
            parent.read(&key, unavailable, &mut previous, || {
                for_user(env, &launcher, &profile, parent, ticket)
            })
        });
        env.delete_local_ref(profile)?;
        // A stopped profile cannot poison future reads or hide healthy ones.
        let rows = match read {
            Ok(Some(rows)) => rows,
            Ok(None) => continue,
            Err(_) => {
                env.exception_clear()?;
                complete = false;
                continue;
            }
        };
        for row in &rows {
            if ticket.strong_count() == 0 {
                return Ok((Shortcuts::default(), None));
            }
            let Some((app, app_label)) = parent.apps.get(&row.package) else {
                continue;
            };
            shortcuts.keys.push_with(env, &mut nfd, &row.label)?;
            shortcuts
                .keys
                .push_with(env, &mut nfd, &format!("{app_label} {}", row.label))?;
            shortcuts.keys.push_with(env, &mut nfd, app_label)?;
            order.push((fold(app_label).encode_utf16().collect::<Vec<_>>(), row.rank));
            shortcuts.rows.push(Shortcut {
                app: *app,
                id: row.id.clone(),
                label: row.label.clone(),
            });
        }
        parent.remember(key, rows, &mut fresh);
    }
    shortcuts.order = (0..shortcuts.rows.len() as i32).collect();
    shortcuts
        .order
        .sort_by(|&a, &b| order[a as usize].cmp(&order[b as usize]));
    Ok((shortcuts, complete.then_some(fresh)))
}

fn monitored(ui: &Ui) -> bool {
    ui.state.monitor.is_some() && ui.state.default_home == Some(true) && ui.state.apps_ready
}

pub(super) fn start(ui: &mut Ui) -> Result {
    if ui.state.page != Page::Drawer {
        return Ok(());
    }
    if !ui.state.resumed {
        ui.state.drawer.shortcuts_stale = true;
        return Ok(());
    }
    ui.state.drawer.shortcuts_stale = false;
    let generation = ui.state.drawer.generation;
    if !ui.state.drawer.contacts_started && active(ui)? {
        ui.state.drawer.contacts_started = true;
        let loading = ui.state.drawer.people.begin();
        let current = loading.clone();
        ui.background_work(
            move |env, ctx| {
                let rows = load_contacts(env, ctx, &loading).unwrap_or_else(|_| {
                    let _ = env.exception_clear();
                    People::default()
                });
                Ok(rows)
            },
            move |ui, people| {
                if current.strong_count() > 0 && ui.state.page == Page::Drawer && active(ui)? {
                    ui.state.drawer.people = people;
                    super::rerun(ui)?;
                }
                Ok(())
            },
        )?;
    }
    // Side-by-side installs can search contacts without holding Home. Avoid
    // building a parent map and spawning a shortcut query that cannot run.
    // Role changes already invalidate the drawer and reload the app list.
    if ui.state.default_home == Some(false)
        || ui.state.loading_apps
        || ui.state.drawer.apps.is_empty()
    {
        return Ok(());
    }
    let version = Version::current(ui);
    let reusable = monitored(ui);
    let previous = ui
        .state
        .shortcuts
        .take(version, &ui.state.drawer.hidden_keys, reusable);
    let parents = parent_rows(
        ui.state
            .drawer
            .apps
            .iter()
            .map(|item| (&item.app, item.title.as_str())),
        &previous,
    );
    let loading = ui.state.drawer.shortcuts.begin();
    let current = loading.clone();
    ui.background_work(
        move |env, ctx| {
            let rows =
                load_shortcuts(env, ctx, &parents, previous, &loading).unwrap_or_else(|_| {
                    let _ = env.exception_clear();
                    (Shortcuts::default(), None)
                });
            Ok(rows)
        },
        move |ui, (shortcuts, profiles)| {
            if current.strong_count() == 0
                || ui.state.page != Page::Drawer
                || ui.state.drawer.generation != generation
                || Version::current(ui) != version
            {
                return Ok(());
            }
            if !ui.state.resumed {
                ui.state.drawer.shortcuts_stale = true;
                return Ok(());
            }
            if reusable && monitored(ui) {
                ui.state.shortcuts.saved = profiles.map(|profiles| Snapshot {
                    version,
                    hidden: ui.state.drawer.hidden_keys.clone(),
                    profiles,
                });
            }
            ui.state.drawer.shortcuts = shortcuts;
            super::rerun(ui)
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    fn raw(label: &str) -> Raw {
        Raw {
            package: "maps".into(),
            id: "route".into(),
            label: label.to_owned(),
            rank: 0,
        }
    }

    #[test]
    fn interrupted_shortcut_reads_stop_on_pause_replacement_and_close() {
        let mut shortcuts = Shortcuts::default();
        assert!(!shortcuts.cancel_loading());
        let interrupted = shortcuts.begin();
        assert!(shortcuts.cancel_loading());
        let replaced = shortcuts.begin();
        let latest = shortcuts.begin();
        assert_eq!(interrupted.strong_count(), 0);
        assert_eq!(replaced.strong_count(), 0);
        assert_eq!(latest.strong_count(), 1);
        drop(shortcuts);
        assert_eq!(latest.strong_count(), 0);
    }

    #[test]
    fn shortcuts_retry_after_a_change_lost_monitor_or_interrupted_read() {
        let version = Version {
            package_stamp: 3,
            app_generation: 6,
            revision: 1,
        };
        let hidden = BTreeSet::from(["weather".into()]);
        let cache = || ShortcutCache {
            revision: version.revision,
            saved: Some(Snapshot {
                version,
                hidden: hidden.clone(),
                profiles: Profiles::from([("UserHandle{0}".into(), vec![raw("Route")])]),
            }),
        };
        let mut current = cache();
        assert_eq!(current.take(version, &hidden, true).len(), 1);
        assert!(current.take(version, &hidden, true).is_empty());
        assert!(cache().take(version, &hidden, false).is_empty());
        assert!(cache().take(version, &BTreeSet::new(), true).is_empty());
        for updated in [
            Version {
                package_stamp: 4,
                ..version
            },
            Version {
                app_generation: 7,
                ..version
            },
            Version {
                revision: 2,
                ..version
            },
        ] {
            assert!(cache().take(updated, &hidden, true).is_empty());
        }
        let mut changed = cache();
        changed.invalidate();
        assert_eq!(changed.revision, 2);
        assert!(changed.saved.is_none());
    }

    #[test]
    fn shortcuts_only_reuse_unlocked_non_private_profiles() {
        let key = "UserHandle{10}";
        let previous = || Profiles::from([(key.to_owned(), vec![raw("Old")])]);
        let public = Profile::default();
        let cached = public
            .read(key, false, &mut previous(), || panic!("cache miss"))
            .unwrap()
            .unwrap();
        assert_eq!(cached[0].label, "Old");
        let private = Profile {
            private: true,
            ..Default::default()
        };
        for profile in [&public, &private] {
            assert!(
                profile
                    .read(key, true, &mut previous(), || panic!("quiet profile"))
                    .unwrap()
                    .is_none()
            );
        }
        let fresh = private
            .read(key, false, &mut previous(), || Ok(vec![raw("Fresh")]))
            .unwrap()
            .unwrap();
        assert_eq!(fresh[0].label, "Fresh");
        let mut saved = Profiles::new();
        private.remember(key.into(), fresh, &mut saved);
        assert!(saved.is_empty());
        public.remember(key.into(), cached, &mut saved);
        assert_eq!(saved[key][0].label, "Old");
    }

    #[test]
    fn shortcuts_join_only_the_first_visible_row_in_the_exact_profile() {
        let app = App {
            package: "maps".into(),
            ..App::default()
        };
        let work = App {
            user: 10,
            ..app.clone()
        };
        let parents = parent_rows(
            [(&app, "Alpha"), (&work, "Work"), (&app, "Zeta")].into_iter(),
            &Profiles::new(),
        );
        assert_eq!(
            parents["UserHandle{0}"].apps["maps"],
            (0, "Alpha".to_owned())
        );
        assert_eq!(
            parents["UserHandle{10}"].apps["maps"],
            (1, "Work".to_owned())
        );
        assert!(!parents.contains_key("UserHandle{11}"));
    }

    #[test]
    fn warm_shortcut_parents_keep_current_names_positions_and_live_profiles() {
        let mut apps: Vec<_> = (0..512)
            .map(|i| App {
                package: format!("org.app.{i}"),
                ..App::default()
            })
            .collect();
        let maps = App {
            package: "maps".into(),
            label: "Renamed".into(),
            ..App::default()
        };
        apps.push(maps.clone());
        apps.push(App {
            label: "Second".into(),
            ..maps
        });
        for (user, private) in [(10, false), (11, true), (12, false)] {
            apps.push(App {
                user,
                private,
                ..apps[0].clone()
            });
        }
        let saved = Profiles::from([
            ("UserHandle{0}".into(), vec![raw("Route"), raw("Work")]),
            ("UserHandle{11}".into(), vec![raw("Never reuse")]),
            ("UserHandle{12}".into(), Vec::new()),
        ]);
        let parents = parent_rows(apps.iter().map(|app| (app, app.label.as_str())), &saved);
        assert_eq!(parents["UserHandle{0}"].apps.len(), 1);
        assert_eq!(
            parents["UserHandle{0}"].apps["maps"],
            (512, "Renamed".into())
        );
        assert!(parents["UserHandle{10}"].apps.contains_key("org.app.0"));
        assert!(parents["UserHandle{11}"].private);
        assert!(parents["UserHandle{11}"].apps.contains_key("org.app.0"));
        assert!(parents["UserHandle{12}"].apps.is_empty());
        let removed = parent_rows(
            apps[..512].iter().map(|app| (app, app.label.as_str())),
            &saved,
        );
        assert!(removed["UserHandle{0}"].apps.is_empty());
    }

    #[test]
    fn only_a_shortcut_label_or_two_word_query_can_offer_a_shortcut() {
        let shortcuts = Shortcuts {
            loading: None,
            rows: vec![Shortcut {
                app: 0,
                id: "home".into(),
                label: "Home".into(),
            }],
            keys: Index::plain(&["Home", "Maps Home", "Maps"]),
            order: vec![0],
        };
        for text in ["Ma", "Maps", "sho", "Ho"] {
            assert!(shortcuts.matches(&Term::plain(text)).is_empty());
        }
        for text in ["Hom", "maps h"] {
            assert_eq!(shortcuts.matches(&Term::plain(text))[0].id, "home");
        }
    }

    #[test]
    fn contact_results_require_letters_and_prefer_name_prefixes() {
        let people = People {
            loading: None,
            rows: vec![
                ("Amy Jane".into(), "123".into()),
                ("Jane Doe".into(), "234".into()),
            ],
            keys: Index::plain(&["Amy Jane", "Jane Doe"]),
            order: vec![0, 1],
        };
        for q in ["j", "123", "++"] {
            assert!(people.best(&Term::plain(q), q).is_none());
        }
        for (q, number, typed) in [
            ("ja", "234", true),
            ("do", "234", true),
            ("aj", "123", false),
            ("ane", "123", false),
        ] {
            let (_, found, starts) = people.best(&Term::plain(q), q).unwrap();
            assert_eq!((found.as_str(), starts), (number, typed), "{q}");
        }
    }

    #[test]
    fn replacing_or_dropping_the_contact_search_cancels_the_old_scan() {
        let mut people = People::default();
        let first = people.begin();
        assert_eq!(first.strong_count(), 1);
        let next = people.begin();
        assert_eq!(first.strong_count(), 0);
        assert_eq!(next.strong_count(), 1);
        drop(people);
        assert_eq!(next.strong_count(), 0);
    }

    #[test]
    fn duplicate_numbers_skip_reads_only_after_a_usable_contact() {
        let mut seen = HashSet::new();
        let empty = contact_row(&mut seen, "a".into(), || Ok(("Jane".into(), " ".into()))).unwrap();
        assert!(empty.is_none());
        let valid = contact_row(&mut seen, "a".into(), || {
            Ok(("  Jane ".into(), " 123".into()))
        })
        .unwrap();
        assert_eq!(valid, Some(("Jane".into(), "123".into())));
        let duplicate = contact_row(&mut seen, "a".into(), || panic!("duplicate read")).unwrap();
        assert!(duplicate.is_none());
        for (phone, unique) in [("123", true), (" 123 ", false), ("456", true)] {
            let row = contact_row(&mut seen, String::new(), || {
                Ok(("Jane".into(), phone.into()))
            })
            .unwrap();
            assert_eq!(row.is_some(), unique);
        }
    }
}
