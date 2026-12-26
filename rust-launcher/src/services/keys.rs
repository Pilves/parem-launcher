//! Notification keys and times only. The dedicated file is outside exported
//! preferences, cloud backup and device transfer. Titles stay in the system.
use crate::{Obj, Result, bridge, now_ms, policy, prefs};
use jni::{JNIEnv, objects::JObjectArray};
use std::collections::{HashMap, HashSet};

const FILE: &str = "com.parem.launcher.quiet_keys";
const LEGACY: &str = "SNOOZED_KEYS";
const SNOOZED: &str = "snoozed:";
const DISMISSED: &str = "dismissed:";
pub(super) const LIFETIME_MS: i64 = policy::HOLD_MS + 10 * 60_000;

#[derive(Default)]
pub(super) struct Tracked {
    pub snoozed: HashMap<String, i64>,
    pub dismissed: HashMap<String, i64>,
}

fn write(
    env: &mut JNIEnv,
    prefs: &Obj,
    updates: impl IntoIterator<Item = (String, Option<i64>)>,
) -> Result {
    let mut updates = updates.into_iter().peekable();
    if updates.peek().is_none() {
        return Ok(());
    }
    let edit = env
        .call_method(
            prefs,
            "edit",
            "()Landroid/content/SharedPreferences$Editor;",
            &[],
        )?
        .l()?;
    for (name, value) in updates {
        env.with_local_frame(4, |env| -> Result {
            let key = env.new_string(name)?;
            if let Some(value) = value {
                env.call_method(
                    &edit,
                    "putLong",
                    "(Ljava/lang/String;J)Landroid/content/SharedPreferences$Editor;",
                    &[(&key).into(), value.into()],
                )?;
            } else {
                env.call_method(
                    &edit,
                    "remove",
                    "(Ljava/lang/String;)Landroid/content/SharedPreferences$Editor;",
                    &[(&key).into()],
                )?;
            }
            Ok(())
        })?;
    }
    env.call_method(&edit, "apply", "()V", &[])?.v()
}

pub(super) fn read(env: &mut JNIEnv, ctx: &Obj) -> Result<Tracked> {
    let prefs = prefs::open(env, ctx, FILE)?;
    let entries = env
        .call_method(&prefs, "getAll", "()Ljava/util/Map;", &[])?
        .l()?;
    let map = env.get_map(&entries)?;
    let mut iter = map.iter(env)?;
    let mut tracked = Tracked::default();
    let mut migrate = false;
    let now = now_ms();
    while let Some((name, value)) = iter.next(env)? {
        let name = env.auto_local(name);
        let value = env.auto_local(value);
        let name = bridge::to_string(env, &name)?;
        if name == LEGACY {
            migrate = true;
            if value.is_null() || !env.is_instance_of(&value, "java/util/Set")? {
                continue;
            }
            let old = JObjectArray::from(
                env.call_method(&value, "toArray", "()[Ljava/lang/Object;", &[])?
                    .l()?,
            );
            for i in 0..env.get_array_length(&old)? {
                let key = env.get_object_array_element(&old, i)?;
                let key = env.auto_local(key);
                if key.is_null() || !env.is_instance_of(&key, "java/lang/String")? {
                    continue;
                }
                let key = bridge::to_string(env, &key)?;
                tracked.snoozed.entry(key).or_insert(now);
            }
        } else if !value.is_null() && env.is_instance_of(&value, "java/lang/Long")? {
            let time = env.call_method(&value, "longValue", "()J", &[])?.j()?;
            if let Some(key) = name.strip_prefix(SNOOZED) {
                tracked.snoozed.insert(key.to_owned(), time);
            } else if let Some(key) = name.strip_prefix(DISMISSED) {
                tracked.dismissed.insert(key.to_owned(), time);
            }
        }
    }
    if migrate {
        let updates = tracked
            .snoozed
            .iter()
            .map(|(key, &at)| (format!("{SNOOZED}{key}"), Some(at)));
        write(env, &prefs, updates.chain([(LEGACY.to_owned(), None)]))?;
    }
    Ok(tracked)
}

impl Tracked {
    fn prune(&mut self, listed: &HashSet<&str>, now: i64) -> HashSet<String> {
        let mut expired: HashSet<String> = self
            .snoozed
            .extract_if(|key, at| {
                !(listed.contains(key.as_str()) || policy::snooze_live(*at, now, LIFETIME_MS))
            })
            .map(|(key, _)| key)
            .collect();
        let snoozed = &self.snoozed;
        expired.extend(
            self.dismissed
                .extract_if(|key, _| !snoozed.contains_key(key))
                .map(|(key, _)| key),
        );
        expired
    }

    pub(super) fn reconcile(
        &mut self,
        env: &mut JNIEnv,
        ctx: &Obj,
        listed: &HashSet<&str>,
    ) -> Result {
        let expired = self.prune(listed, now_ms());
        forget(env, ctx, expired.iter().map(String::as_str))
    }
}

pub(super) fn forget<'k>(
    env: &mut JNIEnv,
    ctx: &Obj,
    keys: impl ExactSizeIterator<Item = &'k str>,
) -> Result {
    if keys.len() == 0 {
        return Ok(());
    }
    let prefs = prefs::open(env, ctx, FILE)?;
    let updates = keys.flat_map(|key| {
        [
            (format!("{SNOOZED}{key}"), None),
            (format!("{DISMISSED}{key}"), None),
        ]
    });
    write(env, &prefs, updates)
}

/// The time to store for a hold that starts now: when it ends, minus the fixed
/// hold. Versions before 7.2.0 stored the start of their fixed hold, which is
/// the same number.
pub(super) fn time(hold: i64) -> i64 {
    now_ms() + hold - policy::HOLD_MS
}

pub(super) fn snoozed<'k>(
    env: &mut JNIEnv,
    ctx: &Obj,
    holds: impl IntoIterator<Item = (&'k str, i64)>,
) -> Result {
    let prefs = prefs::open(env, ctx, FILE)?;
    let updates = holds
        .into_iter()
        .map(|(key, at)| (format!("{SNOOZED}{key}"), Some(at)));
    write(env, &prefs, updates)
}

pub(super) fn dismiss<'k>(
    env: &mut JNIEnv,
    ctx: &Obj,
    marks: impl Iterator<Item = (&'k str, i64)>,
) -> Result {
    let prefs = prefs::open(env, ctx, FILE)?;
    write(
        env,
        &prefs,
        marks.map(|(key, when)| (format!("{DISMISSED}{key}"), Some(when))),
    )
}

/// What the file knows about one post.
pub(super) struct Stored {
    pub mark: Option<i64>,
    pub hold_ended: bool,
}

/// Read only this post's entries and use up its mark. A full getAll() on every
/// notification would copy the entire preference map.
pub(super) fn take(env: &mut JNIEnv, ctx: &Obj, key: &str) -> Result<Stored> {
    let prefs = prefs::open(env, ctx, FILE)?;
    let mut entry = |prefix| -> Result<Option<i64>> {
        let name = env.new_string(format!("{prefix}{key}"))?;
        if !env
            .call_method(
                &prefs,
                "contains",
                "(Ljava/lang/String;)Z",
                &[(&name).into()],
            )?
            .z()?
        {
            return Ok(None);
        }
        let value = env
            .call_method(
                &prefs,
                "getLong",
                "(Ljava/lang/String;J)J",
                &[(&name).into(), 0_i64.into()],
            )?
            .j()?;
        Ok(Some(value))
    };
    let mark = entry(DISMISSED)?;
    let at = entry(SNOOZED)?;
    if mark.is_some() {
        write(env, &prefs, [(format!("{DISMISSED}{key}"), None)])?;
    }
    let now = now_ms();
    let live = at.is_some_and(|at| policy::snooze_live(at, now, LIFETIME_MS));
    Ok(Stored {
        mark: mark.filter(|_| live),
        hold_ended: at.is_some_and(|at| policy::hold_ended(at, now, LIFETIME_MS)),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn no_tracked_snoozes_still_clears_orphan_marks() {
        let mut tracked = Tracked::default();
        tracked.dismissed.insert("old".into(), 1);
        assert_eq!(
            tracked.prune(&HashSet::new(), 0),
            HashSet::from(["old".to_owned()])
        );
        assert!(tracked.dismissed.is_empty());
    }

    #[test]
    fn prune_keeps_reboot_grace_and_listed_snoozes_without_orphan_marks() {
        let mut tracked = Tracked::default();
        for (key, time) in [
            ("expired", -1),
            ("boundary", 0),
            ("listed", -1),
            ("future", i64::MAX),
        ] {
            tracked.snoozed.insert(key.into(), time);
            tracked.dismissed.insert(key.into(), 0);
        }
        tracked.dismissed.insert("orphan".into(), 3);
        let gone = tracked.prune(&HashSet::from(["listed"]), LIFETIME_MS);
        assert_eq!(
            gone,
            HashSet::from(["expired".to_owned(), "orphan".to_owned()])
        );
        assert_eq!(tracked.snoozed.len(), 3);
        assert_eq!(tracked.dismissed.len(), 3);
    }
}
