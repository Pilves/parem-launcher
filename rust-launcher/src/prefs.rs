//! Preserve the original typed SharedPreferences contract. The history file
//! is intentionally separate, excluded from both transfer and settings JSON.
use crate::{App, Obj, Result, Ui, apps::java_string, now_ms};
use jni::{
    JNIEnv,
    objects::{JObjectArray, JString, JValue},
};
use std::{
    collections::{BTreeMap, BTreeSet},
    sync::atomic::{AtomicU64, Ordering},
};

pub(crate) const NAME: &str = "com.parem.launcher";
const HISTORY_NAME: &str = "com.parem.launcher.omnibox_history";
const HISTORY: &str = "OMNIBOX_HISTORY";
const DEVICE_KEYS: &[&str] = &[
    "LOCK_SERVICE_CONNECTED",
    "LOCK_SERVICE_OFF_EXPLAINED",
    "HOME_REQUEST_REFUSED",
    "HOME_GUIDANCE_INITIALIZED",
    "HOME_GUIDANCE_NEW_INSTALL",
    "HOME_GUIDANCE_SWIPE",
    "HOME_GUIDANCE_LONG_PRESS",
    "SEARCH_HINT_OPENS",
    "FOCUS_MODE_ENABLED",
    "FOCUS_MODE_END_TIME",
    "FOCUS_SCHEDULE_SKIP_UNTIL",
    "GRAYSCALE_MANUAL",
    "GRAYSCALE_APPLIED",
    "GRAYSCALE_SUPPRESSED",
    "GRAYSCALE_LIMIT_OVERRIDE",
    "GRAYSCALE_LEFT_SINCE_OVERRIDE",
    "GRAYSCALE_PREV_ENABLED",
    "GRAYSCALE_PREV_MODE",
    "GRAYSCALE_APP_FG",
    "SCHEDULED_JOBS_STALE",
    "RUST_WIDGET_PENDING",
    "RUST_WIDGET_RESULT",
    "RUST_WALLPAPER_RETRIES",
    // Features that contact a server need a choice made on this phone.
    // The applied photo's URL describes this phone's wallpaper.
    "WEATHER_ENABLED",
    "DAILY_WALLPAPER",
    "DAILY_WALLPAPER_URL",
];

/// Android gives transferred widgets new numbers. The old phone's numbers would
/// show the wrong widgets, so this phone starts without any.
const WIDGET_KEYS: &[&str] = &[
    "WIDGET_ID",
    "WIDGET_IDS",
    "WIDGET_SPACE_IDS",
    "WIDGET_PROVIDERS",
    "WIDGET_HEIGHTS",
    "WIDGET_BACKGROUNDS",
];

/// Counts the writes that make another activity's Store out of date. Launch
/// counts, grayscale, the lock service flags and the jobs' theme and wallpaper
/// stay out: their readers open the file, and every launch would cost a reload.
static WRITES: AtomicU64 = AtomicU64::new(0);

/// Call after the write itself. Returns the count before it.
pub(crate) fn count_write() -> u64 {
    WRITES.fetch_add(1, Ordering::Release)
}

pub(crate) fn device_key(key: &str) -> bool {
    DEVICE_KEYS.contains(&key)
}
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Value {
    Int(i32),
    Long(i64),
    Boolean(bool),
    Float(f32),
    String(String),
    Strings(BTreeSet<String>),
}
#[derive(Default)]
pub(crate) struct Store {
    pub values: BTreeMap<String, Value>,
    history: String,
    /// The WRITES count this copy includes.
    seen: u64,
}
impl Store {
    // Make all first-run decisions from the original snapshot. In particular
    // FIRST_OPEN and guidance flags must agree even if Android kills the app.
    fn initial_values(&self, first: bool, now: i64) -> Vec<(&'static str, Value)> {
        let mut writes = Vec::new();
        if self.value("TEXT_SIZE_SCALE").is_none() {
            let fresh = self.values.keys().all(|key| device_key(key));
            writes.push((
                "TEXT_SIZE_SCALE",
                Value::Float(if fresh { 1.15 } else { 1.0 }),
            ));
            // The row's own default stays off, so existing installs that never
            // touched it keep a hidden status bar.
            if fresh {
                writes.push(("STATUS_BAR", Value::Boolean(true)));
            }
        }
        if self.value("HOME_GUIDANCE_INITIALIZED").is_none() {
            writes.push(("HOME_GUIDANCE_INITIALIZED", Value::Boolean(true)));
            for key in [
                "HOME_GUIDANCE_NEW_INSTALL",
                "HOME_GUIDANCE_SWIPE",
                "HOME_GUIDANCE_LONG_PRESS",
            ] {
                writes.push((key, Value::Boolean(first)));
            }
        }
        if first {
            writes.push(("FIRST_OPEN_TIME", Value::Long(now)));
            writes.push(("FIRST_OPEN", Value::Boolean(false)));
        }
        writes
    }

    fn value(&self, key: &str) -> Option<&Value> {
        self.values.get(key)
    }

    /// Our own write keeps a current copy current. A copy that already missed
    /// one has to stay behind.
    fn wrote(&mut self, before: u64) {
        if self.seen == before {
            self.seen = before + 1;
        }
    }

    /// Take over a newer copy of the file. True if a value changed.
    fn update(&mut self, mut new: Self) -> bool {
        // The result of a widget setup goes to the activity that started it.
        // Here it would only block adding a widget.
        if !self.values.contains_key("RUST_WIDGET_PENDING") {
            new.values.remove("RUST_WIDGET_PENDING");
            new.values.remove("RUST_WIDGET_RESULT");
        }
        let changed = self.values != new.values || self.history != new.history;
        *self = new;
        changed
    }
}

pub(crate) fn open<'j>(env: &mut JNIEnv<'j>, ctx: &Obj, name: &str) -> Result<Obj<'j>> {
    let name = env.new_string(name)?;
    env.call_method(
        ctx,
        "getSharedPreferences",
        "(Ljava/lang/String;I)Landroid/content/SharedPreferences;",
        &[(&name).into(), 0.into()],
    )?
    .l()
}
// One Java call per collection. The array also bounds local references
// independently of how many apps or hidden-profile keys the user has.
fn array<'j>(env: &mut JNIEnv<'j>, collection: &Obj) -> Result<JObjectArray<'j>> {
    let objects = env
        .call_method(collection, "toArray", "()[Ljava/lang/Object;", &[])?
        .l()?;
    Ok(JObjectArray::from(objects))
}
fn decode(env: &mut JNIEnv, obj: &Obj) -> Result<Option<Value>> {
    if obj.is_null() {
        return Ok(None);
    }
    Ok(Some(if env.is_instance_of(obj, "java/lang/String")? {
        Value::String(env.get_string(obj.into())?.into())
    } else if env.is_instance_of(obj, "java/lang/Boolean")? {
        Value::Boolean(env.call_method(obj, "booleanValue", "()Z", &[])?.z()?)
    } else if env.is_instance_of(obj, "java/lang/Integer")? {
        Value::Int(env.call_method(obj, "intValue", "()I", &[])?.i()?)
    } else if env.is_instance_of(obj, "java/lang/Long")? {
        Value::Long(env.call_method(obj, "longValue", "()J", &[])?.j()?)
    } else if env.is_instance_of(obj, "java/lang/Float")? {
        Value::Float(env.call_method(obj, "floatValue", "()F", &[])?.f()?)
    } else if env.is_instance_of(obj, "java/util/Set")? {
        let items = array(env, obj)?;
        let mut values = BTreeSet::new();
        for index in 0..env.get_array_length(&items)? {
            let value = env.get_object_array_element(&items, index)?;
            let value = env.auto_local(JString::from(value));
            values.insert(if value.is_null() {
                String::new()
            } else {
                env.get_string(&value)?.into()
            });
        }
        Value::Strings(values)
    } else {
        return Ok(None);
    }))
}

pub(crate) fn read(env: &mut JNIEnv, ctx: &Obj) -> Result<BTreeMap<String, Value>> {
    let prefs = open(env, ctx, NAME)?;
    let all = env
        .call_method(&prefs, "getAll", "()Ljava/util/Map;", &[])?
        .l()?;
    let entries = env
        .call_method(&all, "entrySet", "()Ljava/util/Set;", &[])?
        .l()?;
    let entries = array(env, &entries)?;
    let mut values = BTreeMap::new();
    for index in 0..env.get_array_length(&entries)? {
        env.with_local_frame(20, |env| -> Result {
            let entry = env.get_object_array_element(&entries, index)?;
            let key = env
                .call_method(&entry, "getKey", "()Ljava/lang/Object;", &[])?
                .l()?;
            let key = java_string(env, key)?;
            let value = env
                .call_method(&entry, "getValue", "()Ljava/lang/Object;", &[])?
                .l()?;
            if key != HISTORY
                && let Some(value) = decode(env, &value)?
            {
                values.insert(key, value);
            }
            Ok(())
        })?;
    }
    Ok(values)
}

fn editor<'j>(env: &mut JNIEnv<'j>, ctx: &Obj, file: &str) -> Result<Obj<'j>> {
    let prefs = open(env, ctx, file)?;
    env.call_method(
        &prefs,
        "edit",
        "()Landroid/content/SharedPreferences$Editor;",
        &[],
    )?
    .l()
}
fn put(env: &mut JNIEnv, ed: &Obj, key: &str, value: Option<&Value>) -> Result {
    macro_rules! sig {
        ($arg:literal) => {
            concat!(
                "(Ljava/lang/String;",
                $arg,
                ")Landroid/content/SharedPreferences$Editor;"
            )
        };
    }
    // Callers put many keys in a loop, so free each call's references here.
    let k = env.auto_local(env.new_string(key)?);
    let obj;
    let (method, sig, val) = match value {
        None => ("remove", sig!(""), None),
        Some(Value::String(s)) => {
            obj = env.auto_local(Obj::from(env.new_string(s)?));
            (
                "putString",
                sig!("Ljava/lang/String;"),
                Some(JValue::Object(&obj)),
            )
        }
        Some(Value::Int(n)) => ("putInt", sig!("I"), Some(JValue::Int(*n))),
        Some(Value::Long(n)) => ("putLong", sig!("J"), Some(JValue::Long(*n))),
        Some(Value::Boolean(b)) => ("putBoolean", sig!("Z"), Some(JValue::Bool((*b).into()))),
        Some(Value::Float(f)) => ("putFloat", sig!("F"), Some(JValue::Float(*f))),
        Some(Value::Strings(values)) => {
            let set = env.new_object("java/util/HashSet", "()V", &[])?;
            obj = env.auto_local(set);
            for s in values {
                let s = env.auto_local(env.new_string(s)?);
                env.call_method(&obj, "add", "(Ljava/lang/Object;)Z", &[JValue::Object(&s)])?;
            }
            (
                "putStringSet",
                sig!("Ljava/util/Set;"),
                Some(JValue::Object(&obj)),
            )
        }
    };
    let editor = match val {
        None => env.call_method(ed, method, sig, &[JValue::Object(&k)]),
        Some(val) => env.call_method(ed, method, sig, &[JValue::Object(&k), val]),
    }?
    .l()?;
    env.delete_local_ref(editor)?;
    Ok(())
}
fn apply(env: &mut JNIEnv, ed: &Obj) -> Result {
    env.call_method(ed, "apply", "()V", &[])?.v()
}

pub(crate) fn restored(env: &mut JNIEnv, ctx: &Obj) -> Result {
    let ed = editor(env, ctx, NAME)?;
    for key in DEVICE_KEYS.iter().chain(WIDGET_KEYS) {
        put(env, &ed, key, None)?;
    }
    put(
        env,
        &ed,
        "SCHEDULED_JOBS_STALE",
        Some(&Value::Boolean(true)),
    )?;
    apply(env, &ed)
}

macro_rules! typed {
    ($get:ident,$set:ident,$variant:ident,$t:ty) => {
        pub fn $get(&self, key: &str, fallback: $t) -> $t {
            match self.state.prefs.value(key) {
                Some(Value::$variant(v)) => *v,
                _ => fallback,
            }
        }
        pub fn $set(&mut self, key: &str, value: $t) -> Result {
            self.save(key, Some(Value::$variant(value)))
        }
    };
}
impl Ui<'_, '_> {
    fn load_prefs(&mut self) -> Result<Store> {
        // Read the count first, so a write during this read is not missed.
        let seen = WRITES.load(Ordering::Acquire);
        // The application already started loading the main file. Let Android
        // load history while we decode the main preferences.
        let prefs = open(self.env, self.activity, HISTORY_NAME)?;
        let values = read(self.env, self.activity)?;
        let key = self.js(HISTORY)?;
        let raw = self
            .env
            .call_method(
                &prefs,
                "getString",
                "(Ljava/lang/String;Ljava/lang/String;)Ljava/lang/String;",
                &[(&key).into(), (&Obj::null()).into()],
            )?
            .l()?;
        let history = java_string(self.env, raw)?;
        Ok(Store {
            values,
            history,
            seen,
        })
    }

    pub fn read_prefs(&mut self) -> Result {
        self.state.prefs = self.load_prefs()?;
        if !self.boolean("OMNIBOX_HISTORY_ENABLED", false) && !self.state.prefs.history.is_empty() {
            self.remove(HISTORY)?;
        }
        Ok(())
    }

    /// Read the file again if another activity or a worker wrote to it since.
    /// True if that changed a value here.
    pub(crate) fn sync_prefs(&mut self) -> Result<bool> {
        if self.state.prefs.seen == WRITES.load(Ordering::Acquire) {
            return Ok(false);
        }
        let new = self.load_prefs()?;
        Ok(self.state.prefs.update(new))
    }

    fn apply(&mut self, ed: &Obj) -> Result {
        apply(self.env, ed)?;
        self.state.prefs.wrote(count_write());
        Ok(())
    }

    pub(crate) fn initialize_prefs(&mut self) -> Result {
        let first = self.boolean("FIRST_OPEN", true);
        let values = self.state.prefs.initial_values(first, now_ms());
        self.set_group(values)?;
        self.state.choose_clock = first;
        Ok(())
    }

    /// One edit for a group of related values in the main preference file.
    /// Update the memory snapshot only after Android accepts the whole edit.
    pub(crate) fn set_group<K: AsRef<str> + Into<String>>(
        &mut self,
        fields: impl AsRef<[(K, Value)]> + IntoIterator<Item = (K, Value)>,
    ) -> Result {
        if fields.as_ref().is_empty() {
            return Ok(());
        }
        let ed = editor(self.env, self.activity, NAME)?;
        for (key, value) in fields.as_ref() {
            // History always goes through save(), in its own file.
            debug_assert_ne!(key.as_ref(), HISTORY);
            put(self.env, &ed, key.as_ref(), Some(value))?;
        }
        self.apply(&ed)?;
        for (key, value) in fields {
            self.state.prefs.values.insert(key.into(), value);
        }
        Ok(())
    }

    pub(crate) fn save_app_link(&mut self, prefix: &str, app: Option<App>) -> Result {
        let keys = ["PACKAGE", "CLASS_NAME", "USER"].map(|field| format!("{prefix}_{field}"));
        if let Some(app) = app {
            let [package, class, user] = keys;
            let profile = app.user_string();
            return self.set_group([
                (package, Value::String(app.package)),
                (class, Value::String(app.activity)),
                (user, Value::String(profile)),
            ]);
        }
        let ed = editor(self.env, self.activity, NAME)?;
        for key in &keys {
            put(self.env, &ed, key, None)?;
        }
        self.apply(&ed)?;
        for key in keys {
            self.state.prefs.values.remove(&key);
        }
        Ok(())
    }

    pub fn replace_prefs(&mut self, mut values: BTreeMap<String, Value>) -> Result {
        values.remove(HISTORY);
        let ed = editor(self.env, self.activity, NAME)?;
        self.env.call_method(
            &ed,
            "clear",
            "()Landroid/content/SharedPreferences$Editor;",
            &[],
        )?;
        for (key, value) in &values {
            self.env
                .with_local_frame(16, |env| put(env, &ed, key, Some(value)))?;
        }
        self.apply(&ed)?;
        self.state.prefs.values = values;
        // A pending app scan belongs to the layout before this import, even
        // if a restored shortcut happens to have exactly the same fields.
        self.state.home_candidates.clear();
        crate::crash::set_enabled(self.boolean("CRASH_REPORTS_ENABLED", false));
        if !self.boolean("OMNIBOX_HISTORY_ENABLED", false) {
            self.remove(HISTORY)?;
        }
        Ok(())
    }

    /// Recheck the live settings before applying a delayed Home cleanup.
    /// The main thread serializes slot edits, imports and this single apply.
    pub(crate) fn clear_strings_if_unchanged(
        &mut self,
        keys: Vec<String>,
        guard: &[String],
    ) -> Result<bool> {
        if keys.is_empty() {
            return Ok(false);
        }
        let shared = open(self.env, self.activity, NAME)?;
        let live = self
            .env
            .call_method(&shared, "getAll", "()Ljava/util/Map;", &[])?
            .l()?;
        for key in keys.iter().chain(guard) {
            let name = self.env.auto_local(self.env.new_string(key)?);
            let value = self
                .env
                .call_method(
                    &live,
                    "get",
                    "(Ljava/lang/Object;)Ljava/lang/Object;",
                    &[JValue::Object(&name)],
                )?
                .l()?;
            let value = self.env.auto_local(value);
            if decode(self.env, &value)?.as_ref() != self.state.prefs.value(key) {
                return Ok(false);
            }
        }
        let ed = editor(self.env, self.activity, NAME)?;
        let empty = Value::String(String::new());
        for key in &keys {
            put(self.env, &ed, key, Some(&empty))?;
        }
        self.apply(&ed)?;
        for key in keys {
            self.state.prefs.values.insert(key, empty.clone());
        }
        Ok(true)
    }

    fn save(&mut self, key: &str, value: Option<Value>) -> Result {
        let file = if key == HISTORY { HISTORY_NAME } else { NAME };
        let ed = editor(self.env, self.activity, file)?;
        put(self.env, &ed, key, value.as_ref())?;
        self.apply(&ed)?;
        if key == HISTORY {
            self.state.prefs.history = if let Some(Value::String(s)) = value {
                s
            } else {
                String::new()
            };
        } else if let Some(value) = value {
            self.state.prefs.values.insert(key.to_owned(), value);
        } else {
            self.state.prefs.values.remove(key);
        }
        if key == "CRASH_REPORTS_ENABLED" {
            crate::crash::set_enabled(self.boolean(key, false));
        }
        if key == "OMNIBOX_HISTORY_ENABLED" && !self.boolean(key, false) {
            self.remove(HISTORY)?;
        }
        Ok(())
    }
    pub fn has(&self, key: &str) -> bool {
        if key == HISTORY {
            !self.state.prefs.history.is_empty()
        } else {
            self.state.prefs.values.contains_key(key)
        }
    }
    pub fn string(&self, key: &str) -> String {
        if key == HISTORY {
            return self.state.prefs.history.clone();
        }
        if let Some(Value::String(s)) = self.state.prefs.value(key) {
            s.clone()
        } else {
            String::new()
        }
    }
    pub fn strings(&self, key: &str) -> BTreeSet<String> {
        if let Some(Value::Strings(set)) = self.state.prefs.value(key) {
            set.clone()
        } else {
            BTreeSet::new()
        }
    }
    pub fn set_string(&mut self, key: &str, value: &str) -> Result {
        if key == HISTORY && (value.is_empty() || !self.boolean("OMNIBOX_HISTORY_ENABLED", false)) {
            return self.remove(key);
        }
        self.save(key, Some(Value::String(value.to_owned())))
    }
    pub fn set_strings(&mut self, key: &str, value: &BTreeSet<String>) -> Result {
        self.save(key, Some(Value::Strings(value.clone())))
    }
    pub fn remove(&mut self, key: &str) -> Result {
        self.save(key, None)
    }
    typed!(int, set_int, Int, i32);
    typed!(long, set_long, Long, i64);
    typed!(boolean, set_boolean, Boolean, bool);
    typed!(float, set_float, Float, f32);
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn first_run_groups_guidance_scale_and_open_time_using_the_same_snapshot() {
        let mut store = Store::default();
        store
            .values
            .insert("SCHEDULED_JOBS_STALE".to_owned(), Value::Boolean(true));
        let edits = store.initial_values(true, 123);
        assert_eq!(edits.len(), 8);
        for (key, value) in edits {
            store.values.insert(key.to_owned(), value);
        }
        assert_eq!(store.value("TEXT_SIZE_SCALE"), Some(&Value::Float(1.15)));
        assert_eq!(store.value("STATUS_BAR"), Some(&Value::Boolean(true)));
        assert_eq!(store.value("FIRST_OPEN_TIME"), Some(&Value::Long(123)));
        assert_eq!(store.value("FIRST_OPEN"), Some(&Value::Boolean(false)));
        assert_eq!(
            store.value("HOME_GUIDANCE_NEW_INSTALL"),
            Some(&Value::Boolean(true))
        );
        assert!(store.initial_values(false, 456).is_empty());
    }
    #[test]
    fn upgrades_keep_existing_preferences_and_disable_new_install_hints() {
        let mut store = Store::default();
        store
            .values
            .insert("FIRST_OPEN".to_owned(), Value::Boolean(false));
        store
            .values
            .insert("FIRST_OPEN_TIME".to_owned(), Value::Long(100));
        let changes = store
            .initial_values(false, 200)
            .into_iter()
            .collect::<BTreeMap<_, _>>();
        assert_eq!(changes.get("TEXT_SIZE_SCALE"), Some(&Value::Float(1.0)));
        assert_eq!(
            changes.get("HOME_GUIDANCE_NEW_INSTALL"),
            Some(&Value::Boolean(false))
        );
        assert_eq!(
            changes.get("HOME_GUIDANCE_LONG_PRESS"),
            Some(&Value::Boolean(false))
        );
        assert!(!changes.contains_key("FIRST_OPEN_TIME"));
        assert!(!changes.contains_key("STATUS_BAR"));
        store
            .values
            .insert("TEXT_SIZE_SCALE".to_owned(), Value::Float(1.3));
        assert!(
            store
                .initial_values(false, 200)
                .iter()
                .all(|(k, _)| *k != "TEXT_SIZE_SCALE")
        );
    }

    #[test]
    fn only_a_copy_that_missed_a_write_is_out_of_date() {
        let (mut home, mut icon) = (Store::default(), Store::default());
        let mut writes = 0;
        let mut write = |store: Option<&mut Store>| {
            if let Some(store) = store {
                store.wrote(writes);
            }
            writes += 1;
            writes
        };
        assert_eq!(write(Some(&mut home)), home.seen);
        // The other activity cannot catch up by writing something itself.
        assert_ne!(write(Some(&mut icon)), icon.seen);
        assert_ne!(write(Some(&mut home)), home.seen);
        icon.seen = 3;
        assert_eq!(write(Some(&mut icon)), icon.seen);
        // A worker has no copy to keep current.
        assert_ne!(write(None), icon.seen);
    }

    #[test]
    fn a_newer_copy_replaces_settings_but_not_the_owner_of_a_widget_setup() {
        let store = |seen, fields: &[(&str, &str)]| Store {
            values: fields
                .iter()
                .map(|(key, value)| (key.to_string(), Value::String(value.to_string())))
                .collect(),
            history: String::new(),
            seen,
        };
        let pending = ("RUST_WIDGET_PENDING", "1,8,-1");
        let mut home = store(1, &[("WIDGET_IDS", "1")]);
        assert!(home.update(store(2, &[("WIDGET_IDS", "1,2"), pending])));
        assert_eq!(home.value("WIDGET_IDS"), Some(&Value::String("1,2".into())));
        assert_eq!(home.value(pending.0), None);
        // Nothing to redraw, but the count still moves on.
        assert!(!home.update(store(5, &[("WIDGET_IDS", "1,2"), pending])));
        assert_eq!(home.seen, 5);
        let mut owner = store(1, &[pending]);
        assert!(!owner.update(store(2, &[pending])));
        assert!(owner.value(pending.0).is_some());
        assert!(owner.update(store(3, &[])));
        assert_eq!(owner.value(pending.0), None);
    }

    #[test]
    fn backup_flags_do_not_change_first_install_scale() {
        for key in [
            "SCHEDULED_JOBS_STALE",
            "HOME_GUIDANCE_SWIPE",
            "RUST_WIDGET_PENDING",
            "RUST_WALLPAPER_RETRIES",
            "HOME_REQUEST_REFUSED",
            "GRAYSCALE_APPLIED",
            "WEATHER_ENABLED",
            "DAILY_WALLPAPER",
            "DAILY_WALLPAPER_URL",
        ] {
            assert!(device_key(key));
        }
        for key in [
            "FIRST_OPEN",
            "APP_THEME",
            "FOCUS_SCHEDULE_ENABLED",
            "TEXT_SIZE_SCALE",
            "WEATHER_LAT",
            "DIM_WALLPAPER",
        ] {
            assert!(!device_key(key));
        }
    }
}
