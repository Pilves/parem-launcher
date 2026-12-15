//! Preserve the original typed SharedPreferences contract. The history file
//! is intentionally separate, excluded from both transfer and settings JSON.
use crate::{Obj, Result, Ui, bridge};
use jni::{JNIEnv, objects::JValue};
use std::collections::{BTreeMap, BTreeSet};

pub(crate) const NAME: &str = "com.parem.launcher";
const HISTORY_NAME: &str = "com.parem.launcher.omnibox_history";
const HISTORY: &str = "OMNIBOX_HISTORY";
const DEVICE_KEYS: &[&str] = &[
    "LOCK_SERVICE_CONNECTED",
    "LOCK_SERVICE_OFF_EXPLAINED",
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
];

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
}
impl Store {
    fn value(&self, key: &str) -> Option<&Value> {
        self.values.get(key)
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
fn iter<'j>(env: &mut JNIEnv<'j>, collection: &Obj) -> Result<Obj<'j>> {
    env.call_method(collection, "iterator", "()Ljava/util/Iterator;", &[])?
        .l()
}
fn next<'j>(env: &mut JNIEnv<'j>, iterator: &Obj) -> Result<Option<Obj<'j>>> {
    if !env.call_method(iterator, "hasNext", "()Z", &[])?.z()? {
        return Ok(None);
    }
    Ok(Some(
        env.call_method(iterator, "next", "()Ljava/lang/Object;", &[])?
            .l()?,
    ))
}
fn decode(env: &mut JNIEnv, obj: &Obj) -> Result<Option<Value>> {
    if obj.is_null() {
        return Ok(None);
    }
    Ok(Some(if env.is_instance_of(obj, "java/lang/String")? {
        Value::String(bridge::to_string(env, obj)?)
    } else if env.is_instance_of(obj, "java/lang/Boolean")? {
        Value::Boolean(env.call_method(obj, "booleanValue", "()Z", &[])?.z()?)
    } else if env.is_instance_of(obj, "java/lang/Integer")? {
        Value::Int(env.call_method(obj, "intValue", "()I", &[])?.i()?)
    } else if env.is_instance_of(obj, "java/lang/Long")? {
        Value::Long(env.call_method(obj, "longValue", "()J", &[])?.j()?)
    } else if env.is_instance_of(obj, "java/lang/Float")? {
        Value::Float(env.call_method(obj, "floatValue", "()F", &[])?.f()?)
    } else if env.is_instance_of(obj, "java/util/Set")? {
        let iterator = iter(env, obj)?;
        let mut values = BTreeSet::new();
        while let Some(value) = next(env, &iterator)? {
            let value = env.auto_local(value);
            values.insert(bridge::to_string(env, &value)?);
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
    let iterator = iter(env, &entries)?;
    let mut values = BTreeMap::new();
    while let Some(entry) = next(env, &iterator)? {
        env.with_local_frame(20, |env| -> Result {
            let key = env
                .call_method(&entry, "getKey", "()Ljava/lang/Object;", &[])?
                .l()?;
            let key = bridge::to_string(env, &key)?;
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
        env.delete_local_ref(entry)?;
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
    let k = env.new_string(key)?;
    let (method, sig, val);
    let obj;
    match value {
        None => {
            env.call_method(
                ed,
                "remove",
                "(Ljava/lang/String;)Landroid/content/SharedPreferences$Editor;",
                &[(&k).into()],
            )?;
            return Ok(());
        }
        Some(Value::String(s)) => {
            obj = Obj::from(env.new_string(s)?);
            (method, sig, val) = ("putString", "Ljava/lang/String;", JValue::Object(&obj));
        }
        Some(Value::Int(n)) => (method, sig, val) = ("putInt", "I", JValue::Int(*n)),
        Some(Value::Long(n)) => (method, sig, val) = ("putLong", "J", JValue::Long(*n)),
        Some(Value::Boolean(b)) => {
            (method, sig, val) = ("putBoolean", "Z", JValue::Bool((*b).into()))
        }
        Some(Value::Float(f)) => (method, sig, val) = ("putFloat", "F", JValue::Float(*f)),
        Some(Value::Strings(values)) => {
            obj = env.new_object("java/util/HashSet", "()V", &[])?;
            for s in values {
                let s = env.auto_local(env.new_string(s)?);
                env.call_method(&obj, "add", "(Ljava/lang/Object;)Z", &[JValue::Object(&s)])?;
            }
            (method, sig, val) = ("putStringSet", "Ljava/util/Set;", JValue::Object(&obj));
        }
    }
    env.call_method(
        ed,
        method,
        format!("(Ljava/lang/String;{sig})Landroid/content/SharedPreferences$Editor;"),
        &[(&k).into(), val],
    )?;
    Ok(())
}
fn apply(env: &mut JNIEnv, ed: &Obj) -> Result {
    env.call_method(ed, "apply", "()V", &[])?.v()
}

pub(crate) fn restored(env: &mut JNIEnv, ctx: &Obj) -> Result {
    let ed = editor(env, ctx, NAME)?;
    for key in DEVICE_KEYS {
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
    pub fn read_prefs(&mut self) -> Result {
        let values = read(self.env, self.activity)?;
        let prefs = open(self.env, self.activity, HISTORY_NAME)?;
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
        let history = self.str(&raw)?;
        self.state.prefs = Store { values, history };
        if !self.boolean("OMNIBOX_HISTORY_ENABLED", false) && !self.state.prefs.history.is_empty() {
            self.remove(HISTORY)?;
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
        apply(self.env, &ed)?;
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
        apply(self.env, &ed)?;
        for key in keys {
            self.state.prefs.values.insert(key, empty.clone());
        }
        Ok(true)
    }

    fn save(&mut self, key: &str, value: Option<Value>) -> Result {
        let file = if key == HISTORY { HISTORY_NAME } else { NAME };
        let ed = editor(self.env, self.activity, file)?;
        put(self.env, &ed, key, value.as_ref())?;
        apply(self.env, &ed)?;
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
    fn backup_flags_do_not_change_first_install_scale() {
        for key in [
            "SCHEDULED_JOBS_STALE",
            "HOME_GUIDANCE_SWIPE",
            "RUST_WIDGET_PENDING",
            "RUST_WALLPAPER_RETRIES",
            "GRAYSCALE_APPLIED",
        ] {
            assert!(device_key(key));
        }
        for key in [
            "FIRST_OPEN",
            "APP_THEME",
            "FOCUS_SCHEDULE_ENABLED",
            "TEXT_SIZE_SCALE",
        ] {
            assert!(!device_key(key));
        }
    }
}
