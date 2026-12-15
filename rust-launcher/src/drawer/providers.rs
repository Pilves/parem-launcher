//! Optional, drawer-scoped sources. Only visible parents can contribute a
//! shortcut. Contact data stays in memory and phone numbers are never indexed.
use super::index::{Index, Term, fold};
use crate::{App, Obj, Page, Result, Ui, search, sheet::Row};
use jni::{
    JNIEnv,
    objects::{JString, JValue},
};
use std::collections::{HashMap, HashSet};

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
    rows: Vec<(String, String)>,
    keys: Index,
    order: Vec<i32>,
}

impl People {
    pub(super) fn best(&self, query: &Term, trimmed: &str) -> Option<(String, String)> {
        if self.rows.is_empty()
            || trimmed.encode_utf16().count() < 2
            || !trimmed.chars().any(char::is_alphabetic)
        {
            return None;
        }
        let matches = search::contacts(&self.keys.ranks(query), &self.order, 1)?;
        self.rows.get(*matches.first()? as usize).cloned()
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

fn string(env: &mut JNIEnv, object: Obj) -> Result<String> {
    if object.is_null() {
        return Ok(String::new());
    }
    let text = JString::from(object);
    Ok(env.get_string(&text)?.into())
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
    string(env, value)
}

fn scan_contacts(env: &mut JNIEnv, cursor: &Obj) -> Result<People> {
    let mut people = People::default();
    let mut seen = HashSet::new();
    let mut names = Vec::new();
    while people.rows.len() < 2000 && env.call_method(cursor, "moveToNext", "()Z", &[])?.z()? {
        let (lookup, name, phone) = env.with_local_frame(12, |env| -> Result<_> {
            Ok((
                column(env, cursor, 0)?,
                column(env, cursor, 1)?,
                column(env, cursor, 2)?,
            ))
        })?;
        let (name, phone) = (name.trim(), phone.trim());
        if name.is_empty() || phone.is_empty() {
            continue;
        }
        let key = if lookup.is_empty() {
            format!("{name}|{phone}")
        } else {
            lookup
        };
        if !seen.insert(key) {
            continue;
        }
        people.keys.push(env, name)?;
        names.push(name.to_lowercase().encode_utf16().collect::<Vec<_>>());
        people.rows.push((name.into(), phone.into()));
    }
    people.order = (0..people.rows.len() as i32).collect();
    people
        .order
        .sort_by(|&a, &b| names[a as usize].cmp(&names[b as usize]));
    Ok(people)
}

fn load_contacts(env: &mut JNIEnv, ctx: &Obj) -> Result<People> {
    // Re-check the OS grant and opt-in on the worker, not only when the
    // drawer opens. A revoked permission must prevent a provider read.
    if !granted(env, ctx)? {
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
    let result = scan_contacts(env, &cursor);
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

#[derive(Default)]
pub(super) struct Shortcuts {
    rows: Vec<Shortcut>,
    keys: Index,
    order: Vec<i32>,
}

impl Shortcuts {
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
type Parents = HashMap<String, HashMap<String, (usize, String)>>;

fn parent_rows<'a>(apps: impl Iterator<Item = (&'a App, &'a str)>) -> Parents {
    let mut parents = Parents::new();
    for (i, (app, label)) in apps.enumerate() {
        parents
            .entry(app.user_string())
            .or_default()
            .entry(app.package.clone())
            .or_insert_with(|| (i, label.to_owned()));
    }
    parents
}

fn for_user(
    env: &mut JNIEnv,
    launcher: &Obj,
    users: &Obj,
    user: &Obj,
    query: &Obj,
    parents: &Parents,
) -> Result<Vec<(Shortcut, i32)>> {
    let profile = crate::bridge::to_string(env, user)?;
    let Some(parents) = parents.get(&profile) else {
        return Ok(Vec::new());
    };
    if env
        .call_method(
            users,
            "isQuietModeEnabled",
            "(Landroid/os/UserHandle;)Z",
            &[JValue::Object(user)],
        )?
        .z()?
    {
        return Ok(Vec::new());
    }
    let list = env.call_method(launcher, "getShortcuts",
       "(Landroid/content/pm/LauncherApps$ShortcutQuery;Landroid/os/UserHandle;)Ljava/util/List;",
       &[JValue::Object(query), JValue::Object(user)])?.l()?;
    let mut rows = Vec::new();
    if list.is_null() {
        return Ok(rows);
    }
    for i in 0..env.call_method(&list, "size", "()I", &[])?.i()? {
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
            let Some(&(app, _)) = parents.get(&string(env, package)?) else {
                return Ok(());
            };
            let text = env
                .call_method(&item, "getShortLabel", "()Ljava/lang/CharSequence;", &[])?
                .l()?;
            if text.is_null() {
                return Ok(());
            }
            let label = env
                .call_method(&text, "toString", "()Ljava/lang/String;", &[])?
                .l()?;
            let label = string(env, label)?;
            if label.trim().is_empty() {
                return Ok(());
            }
            let id = env
                .call_method(&item, "getId", "()Ljava/lang/String;", &[])?
                .l()?;
            let id = string(env, id)?;
            let rank = env.call_method(&item, "getRank", "()I", &[])?.i()?;
            rows.push((Shortcut { app, id, label }, rank));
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

fn load_shortcuts(env: &mut JNIEnv, ctx: &Obj, parents: &Parents) -> Result<Shortcuts> {
    let mut shortcuts = Shortcuts::default();
    let launcher = service(env, ctx, "launcherapps")?;
    if !env
        .call_method(&launcher, "hasShortcutHostPermission", "()Z", &[])?
        .z()?
    {
        return Ok(shortcuts);
    }
    let users = service(env, ctx, "user")?;
    let profiles = env
        .call_method(&users, "getUserProfiles", "()Ljava/util/List;", &[])?
        .l()?;
    let query = env.new_object("android/content/pm/LauncherApps$ShortcutQuery", "()V", &[])?;
    // FLAG_MATCH_DYNAMIC | FLAG_MATCH_PINNED | FLAG_MATCH_MANIFEST
    env.call_method(
        &query,
        "setQueryFlags",
        "(I)Landroid/content/pm/LauncherApps$ShortcutQuery;",
        &[JValue::Int(1 | 2 | 8)],
    )?;
    let by_index: HashMap<_, _> = parents
        .values()
        .flat_map(HashMap::values)
        .map(|(i, name)| (*i, name))
        .collect();
    let mut order = Vec::new();
    for i in 0..env.call_method(&profiles, "size", "()I", &[])?.i()? {
        let profile = env
            .call_method(&profiles, "get", "(I)Ljava/lang/Object;", &[JValue::Int(i)])?
            .l()?;
        // A locked profile or a lost home role must not fail the whole drawer.
        let rows = match for_user(env, &launcher, &users, &profile, &query, parents) {
            Ok(rows) => rows,
            Err(_) => {
                env.exception_clear()?;
                continue;
            }
        };
        for (row, rank) in rows {
            let app_label = by_index[&row.app];
            shortcuts.keys.push(env, &row.label)?;
            shortcuts
                .keys
                .push(env, &format!("{app_label} {}", row.label))?;
            shortcuts.keys.push(env, app_label)?;
            order.push((fold(app_label).encode_utf16().collect::<Vec<_>>(), rank));
            shortcuts.rows.push(row);
        }
    }
    shortcuts.order = (0..shortcuts.rows.len() as i32).collect();
    shortcuts
        .order
        .sort_by(|&a, &b| order[a as usize].cmp(&order[b as usize]));
    Ok(shortcuts)
}

pub(super) fn start(ui: &mut Ui) -> Result {
    if ui.state.page != Page::Drawer {
        return Ok(());
    }
    ui.state.drawer.shortcuts_stale = false;
    let generation = ui.state.drawer.generation;
    if !ui.state.drawer.contacts_started && active(ui)? {
        ui.state.drawer.contacts_started = true;
        ui.background_work(
            |env, ctx| {
                let rows = load_contacts(env, ctx).unwrap_or_else(|_| {
                    let _ = env.exception_clear();
                    People::default()
                });
                Ok(rows)
            },
            move |ui, people| {
                if ui.state.page == Page::Drawer && active(ui)? {
                    ui.state.drawer.people = people;
                    super::rerun(ui)?;
                }
                Ok(())
            },
        )?;
    }
    let parents = parent_rows(
        ui.state
            .drawer
            .apps
            .iter()
            .map(|item| (&item.app, item.title.as_str())),
    );
    if parents.is_empty() {
        return Ok(());
    }
    ui.background_work(
        move |env, ctx| {
            let rows = load_shortcuts(env, ctx, &parents).unwrap_or_else(|_| {
                let _ = env.exception_clear();
                Shortcuts::default()
            });
            Ok(rows)
        },
        move |ui, shortcuts| {
            if ui.state.page == Page::Drawer && ui.state.drawer.generation == generation {
                ui.state.drawer.shortcuts = shortcuts;
                super::rerun(ui)?;
            }
            Ok(())
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;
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
        let parents = parent_rows([(&app, "Alpha"), (&work, "Work"), (&app, "Zeta")].into_iter());
        assert_eq!(parents["UserHandle{0}"]["maps"], (0, "Alpha".to_owned()));
        assert_eq!(parents["UserHandle{10}"]["maps"], (1, "Work".to_owned()));
        assert!(!parents.contains_key("UserHandle{11}"));
    }

    #[test]
    fn only_a_shortcut_label_or_two_word_query_can_offer_a_shortcut() {
        let shortcuts = Shortcuts {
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
        assert_eq!(people.best(&Term::plain("ja"), "ja").unwrap().1, "234");
        assert_eq!(people.best(&Term::plain("aj"), "aj").unwrap().1, "123");
    }
}
