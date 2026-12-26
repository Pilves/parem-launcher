//! Android owns snoozed notifications. Rust keeps a reference to the
//! connected listener only until Android disconnects it. Notifications and
//! their text are never serialized or sent off the device.
use super::{keys, package_name, quiet, service};
use crate::{Obj, Result, Ui, apps::java_string, bridge, now_ms, policy, prefs};
use jni::{
    JNIEnv,
    objects::{GlobalRef, JObjectArray, JString},
};
use std::{
    cell::RefCell,
    collections::{HashMap, HashSet},
};

pub(super) const ALLOWED: &str = "QUIET_NOTIF_ALLOWED";
/// Minute of the day when held items return, or -1 for the fixed hold.
pub(super) const RETURN: &str = "QUIET_RETURN_MINUTE";
const PASS_MS: i64 = 60_000;
/// How long a released item that was dismissed can still be cancelled.
const CANCEL_MS: i64 = 10_000;
const DEFAULTS_MS: i64 = 5_000;
const LAUNCHABLE_MS: i64 = 10 * 60_000;
// Notification.FLAG_GROUP_SUMMARY
const GROUP_SUMMARY: i32 = 0x200;

// NotificationListenerService callbacks run on the main thread on API 24+.
#[derive(Default)]
struct Connection {
    listener: Option<GlobalRef>,
    // The filter is off, see `wind_down`.
    ending: bool,
    // Both are fixed for the lifetime of a connected listener.
    own_package: String,
    sdk: i32,
    apps: AppFacts,
    passes: HashMap<String, i64>,
    // The version that came back when its hold ended, or was in the shade when
    // the listener connected. Chat apps post their unchanged items again with
    // every new message, which must not hide them.
    returned: HashMap<String, i64>,
    // Home shows how many items wait. It asks again after a change or a visit.
    changed: bool,
    count: usize,
    asked: u32,
}
thread_local! {
    static CONNECTION: RefCell<Connection> = RefCell::default();
}

// Notifications arrive on the UI thread, sometimes in bursts. Reuse
// successful binder lookups briefly and invalidate on package changes.
// No notification content or titles are part of either cache.
#[derive(Default)]
struct AppFacts {
    defaults: Option<(i64, [String; 2])>,
    entries: HashMap<(String, i32), bool>,
    expires: i64,
}

impl AppFacts {
    fn is_default(&self, package: &str, now: i64) -> Option<bool> {
        self.defaults
            .as_ref()
            .and_then(|(until, apps)| (now < *until).then(|| apps.iter().any(|app| app == package)))
    }

    fn launchable(&mut self, key: &(String, i32), now: i64) -> Option<bool> {
        if now >= self.expires {
            self.expires = now.saturating_add(LAUNCHABLE_MS);
            self.entries.clear();
        }
        self.entries.get(key).copied()
    }
}

pub(crate) fn apps_changed() {
    CONNECTION.with_borrow_mut(|connection| connection.apps = AppFacts::default());
}

pub(super) fn connected() -> Option<GlobalRef> {
    CONNECTION.with_borrow(|c| c.listener.clone().filter(|_| !c.ending))
}

/// The listener Android is connected to, also while the filter winds down.
pub(super) fn bound() -> Option<GlobalRef> {
    CONNECTION.with_borrow(|c| c.listener.clone())
}

/// The filter is off and hides nothing more. The listener stays a moment, so
/// that `posted` can cancel dismissed items as Android brings them back.
pub(super) fn wind_down(ending: bool) {
    CONNECTION.with_borrow_mut(|c| c.ending = ending);
}

pub(super) fn take_changed() -> bool {
    CONNECTION.with_borrow_mut(|c| std::mem::take(&mut c.changed))
}

/// What came back or was in the shade before, on the versions where Android can
/// hide a child with its summary, see `policy::dragged`. An item in here that is
/// snoozed again was snoozed by the user.
pub(super) fn shown() -> Option<HashMap<String, i64>> {
    CONNECTION.with_borrow(|c| (30..35).contains(&c.sdk).then(|| c.returned.clone()))
}

/// How many items waited when they were last counted.
pub(super) fn last_count() -> usize {
    CONNECTION.with_borrow(|c| if c.ending { 0 } else { c.count })
}

/// Numbers a count, so that a slow one cannot replace a later answer.
pub(super) fn ask() -> u32 {
    CONNECTION.with_borrow_mut(|c| {
        c.asked = c.asked.wrapping_add(1);
        c.asked
    })
}

pub(super) fn answer(asked: u32, count: usize) -> bool {
    CONNECTION.with_borrow_mut(|c| {
        let latest = c.asked == asked;
        if latest {
            c.count = count;
        }
        latest
    })
}

fn hold(env: &mut JNIEnv, context: &Obj) -> Result<i64> {
    // Android 10 drops new messages in a chat that was already read until the
    // hold ends. Ignore a time from an import, which could make that a day.
    if CONNECTION.with_borrow(|c| c.sdk) < 30 {
        return Ok(policy::HOLD_MS);
    }
    let store = prefs::open(env, context, prefs::NAME)?;
    let name = env.new_string(RETURN)?;
    let minute = env
        .call_method(
            store,
            "getInt",
            "(Ljava/lang/String;I)I",
            &[(&name).into(), (-1).into()],
        )?
        .i()?;
    if minute < 0 {
        return Ok(policy::HOLD_MS);
    }
    let now = env
        .call_static_method("java/time/LocalTime", "now", "()Ljava/time/LocalTime;", &[])?
        .l()?;
    let second = env.call_method(now, "toSecondOfDay", "()I", &[])?.i()?;
    Ok(policy::hold_ms(minute, second))
}

fn elapsed(env: &mut JNIEnv) -> Result<i64> {
    env.call_static_method("android/os/SystemClock", "elapsedRealtime", "()J", &[])?
        .j()
}

fn allowlist(env: &mut JNIEnv, context: &Obj) -> Result<String> {
    let store = prefs::open(env, context, prefs::NAME)?;
    let name = env.new_string(ALLOWED)?;
    let value = env
        .call_method(
            store,
            "getString",
            "(Ljava/lang/String;Ljava/lang/String;)Ljava/lang/String;",
            &[(&name).into(), (&Obj::null()).into()],
        )?
        .l()?;
    java_string(env, value)
}

// Match Kotlin's Char.isWhitespace. Iterate over borrowed rows so one post
// never needs to allocate a set or copy a string for each allowed app.
fn packages(csv: &str) -> impl Iterator<Item = &str> {
    let white = |c: char| u16::try_from(u32::from(c)).is_ok_and(crate::preferences::whitespace);
    csv.split(',')
        .map(move |pkg| pkg.trim_matches(white))
        .filter(|pkg| !pkg.is_empty())
}

pub(super) fn allowed(env: &mut JNIEnv, context: &Obj) -> Result<HashSet<String>> {
    Ok(packages(&allowlist(env, context)?)
        .map(str::to_owned)
        .collect())
}

pub(super) fn defaults(env: &mut JNIEnv, context: &Obj) -> Result<[String; 2]> {
    let telecom = service(env, context, "telecom")?;
    let dialer = if telecom.is_null() {
        String::new()
    } else {
        let pkg = env
            .call_method(
                &telecom,
                "getDefaultDialerPackage",
                "()Ljava/lang/String;",
                &[],
            )?
            .l()?;
        java_string(env, pkg)?
    };
    let sms = env
        .call_static_method(
            "android/provider/Telephony$Sms",
            "getDefaultSmsPackage",
            "(Landroid/content/Context;)Ljava/lang/String;",
            &[context.into()],
        )?
        .l()?;
    Ok([dialer, java_string(env, sms)?])
}

fn exempt(own: &str, package: &str) -> bool {
    package == own
        || matches!(
            package,
            "android"
                | "com.android.systemui"
                | "com.android.phone"
                | "com.android.settings"
                | "com.android.cellbroadcastreceiver"
                | "com.google.android.cellbroadcastreceiver"
                | "com.android.cellbroadcastreceiver.module"
        )
}

fn string(env: &mut JNIEnv, object: &Obj, method: &str) -> Result<String> {
    let value = env
        .call_method(object, method, "()Ljava/lang/String;", &[])?
        .l()?;
    java_string(env, value)
}

fn is_default(env: &mut JNIEnv, listener: &Obj, package: &str, now: i64) -> Result<bool> {
    if let Some(found) = CONNECTION.with_borrow(|c| c.apps.is_default(package, now)) {
        return Ok(found);
    }
    let apps = defaults(env, listener)?;
    let found = apps.iter().any(|app| app == package);
    CONNECTION.with_borrow_mut(|c| c.apps.defaults = Some((now.saturating_add(DEFAULTS_MS), apps)));
    Ok(found)
}

// A Bundle lookup can unpack notification extras. Avoid it entirely when
// the shared policy already protects the post on other grounds.
fn protected(
    category: &str,
    ongoing: bool,
    clearable: bool,
    summary: bool,
    media: impl FnOnce() -> Result<bool>,
) -> Result<bool> {
    Ok(policy::quiet(category, ongoing, clearable, summary, false) || media()?)
}

fn media_session(env: &mut JNIEnv, notification: &Obj) -> Result<bool> {
    let extras = env
        .get_field(notification, "extras", "Landroid/os/Bundle;")?
        .l()?;
    if extras.is_null() {
        return Ok(false);
    }
    let key = env.new_string("android.mediaSession")?;
    env.call_method(
        extras,
        "containsKey",
        "(Ljava/lang/String;)Z",
        &[(&key).into()],
    )?
    .z()
}

fn eligible(
    env: &mut JNIEnv,
    listener: &Obj,
    sbn: &Obj,
    notification: &Obj,
    now: i64,
) -> Result<bool> {
    let category = env
        .get_field(notification, "category", "Ljava/lang/String;")?
        .l()?;
    let category = java_string(env, category)?;
    let flags = env.get_field(notification, "flags", "I")?.i()?;
    let ongoing = flags & 0x40 != 0 || env.call_method(sbn, "isOngoing", "()Z", &[])?.z()?;
    let clearable = !ongoing && env.call_method(sbn, "isClearable", "()Z", &[])?.z()?;
    let summary = flags & GROUP_SUMMARY != 0;
    if protected(&category, ongoing, clearable, summary, || {
        media_session(env, notification)
    })? {
        return Ok(false);
    }
    let package = string(env, sbn, "getPackageName")?;
    if CONNECTION.with_borrow(|c| exempt(&c.own_package, &package))
        || packages(&allowlist(env, listener)?).any(|app| app == package)
        || is_default(env, listener, &package, now)?
    {
        return Ok(false);
    }

    // Recheck the posting profile. A failed or restricted lookup leaves the
    // notification untouched, as does a package without a launcher entry.
    let profile = env.call_method(sbn, "getUserId", "()I", &[])?.i()?;
    let key = (package, profile);
    if let Some(found) = CONNECTION.with_borrow_mut(|c| c.apps.launchable(&key, now)) {
        return Ok(found);
    }
    let launcher = service(env, listener, "launcherapps")?;
    let user = env
        .call_method(sbn, "getUser", "()Landroid/os/UserHandle;", &[])?
        .l()?;
    let package = env.new_string(&key.0)?;
    let apps = env
        .call_method(
            launcher,
            "getActivityList",
            "(Ljava/lang/String;Landroid/os/UserHandle;)Ljava/util/List;",
            &[(&package).into(), (&user).into()],
        )?
        .l()?;
    let found = !env.call_method(apps, "isEmpty", "()Z", &[])?.z()?;
    CONNECTION.with_borrow_mut(|c| c.apps.entries.insert(key, found));
    Ok(found)
}

// Android 12+ handles silent channels via the manifest metadata.
fn silent_channel(env: &mut JNIEnv, ranking: &Obj, key: &Obj) -> Result<bool> {
    if ranking.is_null() || CONNECTION.with_borrow(|c| c.sdk) >= 31 {
        return Ok(false);
    }
    let rank = env.new_object(
        "android/service/notification/NotificationListenerService$Ranking",
        "()V",
        &[],
    )?;
    let found = env.call_method(ranking, "getRanking",
        "(Ljava/lang/String;Landroid/service/notification/NotificationListenerService$Ranking;)Z",
        &[key.into(), (&rank).into()])?.z()?;
    Ok(found && env.call_method(rank, "getImportance", "()I", &[])?.i()? < 3)
}

#[unsafe(export_name = "Java_com_parem_launcher_helper_notifications_QuietNotificationListener_onNotificationPosted")]
pub extern "system" fn posted<'j>(
    env: JNIEnv<'j>,
    listener: Obj<'j>,
    sbn: Obj<'j>,
    ranking: Obj<'j>,
) {
    bridge::guard(env, "quiet.posted", |env| {
        let Some(active) = bound() else {
            return Ok(());
        };
        if !env.is_same_object(&active, &listener)? || sbn.is_null() {
            return Ok(());
        }
        let id = JString::from(
            env.call_method(&sbn, "getKey", "()Ljava/lang/String;", &[])?
                .l()?,
        );
        let key: String = env.get_string(&id)?.into();
        let notification = env
            .call_method(&sbn, "getNotification", "()Landroid/app/Notification;", &[])?
            .l()?;
        let pass = CONNECTION.with_borrow_mut(|c| c.passes.remove(&key));
        let now = elapsed(env)?;
        let stored = keys::take(env, &listener, &key)?;
        let mark = stored.mark;
        let returned = CONNECTION.with_borrow_mut(|c| c.returned.remove(&key));
        // Only a live dismissal mark or a returned item needs the version.
        let when = if mark.is_some() || returned.is_some() || stored.hold_ended {
            env.get_field(&notification, "when", "J")?.j()?
        } else {
            0
        };
        match policy::posted(
            pass.is_some(),
            pass.unwrap_or_default(),
            now,
            mark.is_some(),
            mark.unwrap_or_default(),
            when,
            stored.hold_ended || returned == Some(when),
        ) {
            0 => return Ok(()),
            1 => {
                // A dismissed snooze can be cancelled only once Android reposts it.
                if let Err(e) = env.call_method(
                    &listener,
                    "cancelNotification",
                    "(Ljava/lang/String;)V",
                    &[(&id).into()],
                ) {
                    bridge::report(env, "quiet.cancel", Some(&e));
                }
                return keys::forget(env, &listener, std::iter::once(key.as_str()));
            }
            3 => {
                CONNECTION.with_borrow_mut(|c| {
                    c.returned.insert(key.clone(), when);
                    if stored.hold_ended {
                        c.changed = true;
                        c.count = c.count.saturating_sub(1);
                    }
                });
                if !stored.hold_ended {
                    return Ok(());
                }
                return keys::forget(env, &listener, std::iter::once(key.as_str()));
            }
            _ => {}
        }
        if CONNECTION.with_borrow(|c| c.ending)
            || silent_channel(env, &ranking, &id)?
            || !eligible(env, &listener, &sbn, &notification, now)?
        {
            return Ok(());
        }
        let hold = hold(env, &listener)?;
        env.call_method(
            &listener,
            "snoozeNotification",
            "(Ljava/lang/String;J)V",
            &[(&id).into(), hold.into()],
        )?;
        CONNECTION.with_borrow_mut(|c| c.changed = true);
        keys::snoozed(env, &listener, [(key.as_str(), keys::time(hold))])
    });
}

#[unsafe(export_name = "Java_com_parem_launcher_helper_notifications_QuietNotificationListener_onListenerConnected")]
pub extern "system" fn connect<'j>(env: JNIEnv<'j>, listener: Obj<'j>) {
    bridge::guard(env, "quiet.connected", |env| {
        // An in-flight bind can arrive after the user just disabled filtering.
        if quiet::enabled_target(env, &listener)?.is_none() {
            return Ok(());
        }
        let own_package = package_name(env, &listener)?;
        let sdk = env
            .get_static_field("android/os/Build$VERSION", "SDK_INT", "I")?
            .i()?;
        let active = env.new_global_ref(&listener)?;
        CONNECTION.with_borrow_mut(|c| {
            c.apps = AppFacts::default();
            c.own_package = own_package;
            c.sdk = sdk;
            c.listener = Some(active);
            c.ending = false;
            c.changed = true;
        });
        if let Err(error) = keep_shown(env, &listener) {
            bridge::report(env, "quiet.shown", Some(&error));
        }
        // Reconcile restored records and release apps allowed while disconnected.
        let apps = allowed(env, &listener)?;
        release(env, &listener, Some(&apps)).map(drop)
    });
}

/// What is in the shade now stays there until its app changes it. Items may
/// have come back before Parem restarted, and only Android still knows.
fn keep_shown(env: &mut JNIEnv, listener: &Obj) -> Result {
    let events = env
        .call_method(
            listener,
            "getActiveNotifications",
            "()[Landroid/service/notification/StatusBarNotification;",
            &[],
        )?
        .l()?;
    // Android's service did not answer.
    if events.is_null() {
        return Ok(());
    }
    let events = JObjectArray::from(events);
    let mut shown = HashMap::new();
    for index in 0..env.get_array_length(&events)? {
        env.with_local_frame(8, |env| -> Result {
            let sbn = env.get_object_array_element(&events, index)?;
            let notification = env
                .call_method(&sbn, "getNotification", "()Landroid/app/Notification;", &[])?
                .l()?;
            let when = env.get_field(&notification, "when", "J")?.j()?;
            shown.insert(string(env, &sbn, "getKey")?, when);
            Ok(())
        })?;
    }
    CONNECTION.with_borrow_mut(|c| c.returned = shown);
    Ok(())
}

pub(super) fn disconnected(env: &mut JNIEnv, listener: &Obj) -> Result {
    if let Some(active) = bound()
        && env.is_same_object(&active, listener)?
    {
        CONNECTION.with_borrow_mut(|c| *c = Connection::default());
    }
    Ok(())
}

#[unsafe(export_name = "Java_com_parem_launcher_helper_notifications_QuietNotificationListener_onListenerDisconnected")]
pub extern "system" fn disconnect<'j>(env: JNIEnv<'j>, listener: Obj<'j>) {
    bridge::guard(env, "quiet.disconnected", |env| {
        disconnected(env, &listener)
    });
}

#[unsafe(export_name = "Java_com_parem_launcher_helper_notifications_QuietNotificationListener_destroy")]
pub extern "system" fn destroy<'j>(env: JNIEnv<'j>, listener: Obj<'j>) {
    disconnect(env, listener)
}

/// These references live only for a single list read. Click handlers retain a
/// key and package, then query the system again before opening anything.
pub(super) struct Item {
    pub key: String,
    pub package: String,
    pub profile: i32,
    pub when: i64,
    // Android's group key, and whether this is the summary of that group.
    group: String,
    summary: bool,
    // The time stored for its hold. None when Parem did not hide it: a summary
    // that went with its child, or an item the user snoozed.
    at: Option<i64>,
    post_time: i64,
    sbn: GlobalRef,
}

/// Everything Android has snoozed, and what Parem knows about it.
struct Held {
    tracked: keys::Tracked,
    items: Vec<Item>,
}

fn held(env: &mut JNIEnv, listener: &Obj, shown: Option<&HashMap<String, i64>>) -> Result<Held> {
    let mut tracked = keys::read(env, listener)?;
    let mut items = Vec::new();
    if tracked.snoozed.is_empty() {
        // No shade snooze can belong to us.
        return Ok(Held { tracked, items });
    }
    let events = JObjectArray::from(
        env.call_method(
            listener,
            "getSnoozedNotifications",
            "()[Landroid/service/notification/StatusBarNotification;",
            &[],
        )?
        .l()?,
    );
    for index in 0..env.get_array_length(&events)? {
        env.with_local_frame(16, |env| -> Result {
            let sbn = env.get_object_array_element(&events, index)?;
            let notification = env
                .call_method(&sbn, "getNotification", "()Landroid/app/Notification;", &[])?
                .l()?;
            let flags = env.get_field(&notification, "flags", "I")?.i()?;
            let key = string(env, &sbn, "getKey")?;
            items.push(Item {
                at: tracked.snoozed.get(&key).copied(),
                key,
                package: string(env, &sbn, "getPackageName")?,
                profile: env.call_method(&sbn, "getUserId", "()I", &[])?.i()?,
                when: env.get_field(&notification, "when", "J")?.j()?,
                group: string(env, &sbn, "getGroupKey")?,
                summary: flags & GROUP_SUMMARY != 0,
                post_time: env.call_method(&sbn, "getPostTime", "()J", &[])?.j()?,
                sbn: env.new_global_ref(&sbn)?,
            });
            Ok(())
        })?;
    }
    let Some(shown) = shown else {
        return Ok(Held { tracked, items });
    };
    let mut dragged = policy::dragged(&rows(&items), now_ms(), keys::LIFETIME_MS);
    dragged.retain(|&(i, _)| shown.get(&items[i].key) != Some(&items[i].when));
    for &(index, at) in &dragged {
        items[index].at = Some(at);
        tracked.snoozed.insert(items[index].key.clone(), at);
    }
    if !dragged.is_empty() {
        let holds = dragged.iter().map(|&(i, at)| (items[i].key.as_str(), at));
        keys::snoozed(env, listener, holds)?;
    }
    Ok(Held { tracked, items })
}

fn rows(items: &[Item]) -> Vec<policy::Snoozed<'_>> {
    items
        .iter()
        .map(|item| policy::Snoozed {
            group: &item.group,
            summary: item.summary,
            at: item.at,
        })
        .collect()
}

fn ours(env: &mut JNIEnv, listener: &Obj) -> Result<Held> {
    let mut held = held(env, listener, shown().as_ref())?;
    held.tracked.reconcile(
        env,
        listener,
        &held.items.iter().map(|item| item.key.as_str()).collect(),
    )?;
    Ok(held)
}

impl Held {
    fn waiting(self) -> Vec<Item> {
        let mut rows = Vec::with_capacity(4 * self.items.len());
        for item in &self.items {
            let mark = self.tracked.dismissed.get(&item.key);
            rows.extend([
                match mark {
                    _ if item.at.is_none() => 0,
                    Some(_) => 2,
                    None => 1,
                },
                mark.copied().unwrap_or_default(),
                item.when,
                item.post_time,
            ]);
        }
        let mut items: Vec<_> = self.items.into_iter().map(Some).collect();
        policy::waiting(&rows)
            .unwrap_or_default()
            .into_iter()
            .filter_map(|i| items[i as usize].take())
            .collect()
    }

    fn dismissed(&self, item: &Item) -> bool {
        self.tracked.dismissed.get(&item.key) == Some(&item.when)
    }

    /// The items that get a new hold and their summaries, in calling order.
    fn rehold(&self, hold: impl Fn(&Item) -> Option<i64>) -> Vec<(&Item, i64)> {
        policy::rehold(&rows(&self.items), |i| hold(&self.items[i]))
            .into_iter()
            .map(|(i, hold)| (&self.items[i], hold))
            .collect()
    }
}

pub(super) fn waiting(env: &mut JNIEnv, listener: &Obj) -> Result<Vec<Item>> {
    Ok(ours(env, listener)?.waiting())
}

/// How many items wait and when the first of them is due. Runs on a worker, so
/// it leaves old keys alone: the main thread may just be storing one again.
pub(super) fn count(
    env: &mut JNIEnv,
    listener: &Obj,
    shown: Option<&HashMap<String, i64>>,
) -> Result<(usize, Option<i64>)> {
    let items = held(env, listener, shown)?.waiting();
    let first = items.iter().filter_map(|item| item.at).min();
    Ok((
        items.len(),
        first.map(|at| at.saturating_add(policy::HOLD_MS)),
    ))
}

fn snooze(env: &mut JNIEnv, listener: &Obj, key: &str, hold: i64) -> Result {
    let key = env.new_string(key)?;
    let key = env.auto_local(key);
    env.call_method(
        listener,
        "snoozeNotification",
        "(Ljava/lang/String;J)V",
        &[(&*key).into(), hold.into()],
    )?
    .v()
}

pub(super) struct Released {
    /// Some items stay hidden until their hold ends.
    pub kept: bool,
    /// Dismissed items are coming back, for `posted` to cancel.
    pub dismissed: bool,
}

pub(super) fn release(
    env: &mut JNIEnv,
    listener: &Obj,
    apps: Option<&HashSet<String>>,
) -> Result<Released> {
    let held = ours(env, listener)?;
    let chosen = |item: &Item| apps.is_none_or(|set| set.contains(&item.package));
    let listed = held.items.iter().filter(|item| item.at.is_some()).count();
    let mut result = Released {
        // After a reboot Android may not list every key yet.
        kept: apps.is_none() && held.tracked.snoozed.len() > listed,
        dismissed: false,
    };
    // Android 10 ignores a new end for a hold already running. Keep the keys,
    // so that the items stay in the list and are known when they come back.
    if CONNECTION.with_borrow(|c| c.sdk) < 30 {
        result.kept |= held
            .items
            .iter()
            .any(|item| item.at.is_some() && chosen(item));
        return Ok(result);
    }
    let now = elapsed(env)?;
    CONNECTION.with_borrow_mut(|c| c.passes.retain(|_, until| *until >= now));
    let mut released = Vec::new();
    let mut dismissed = Vec::new();
    // Re-snoozing for one millisecond asks Android to release an item.
    for (item, hold) in held.rehold(|item| chosen(item).then_some(1)) {
        let waiting = item.at.is_some() && !held.dismissed(item);
        if waiting {
            CONNECTION.with_borrow_mut(|c| c.passes.insert(item.key.clone(), now + PASS_MS));
        }
        match snooze(env, listener, &item.key, hold) {
            Ok(()) if waiting => released.push(item.key.as_str()),
            Ok(()) if item.at.is_some() => dismissed.push(item.key.as_str()),
            Ok(()) => {}
            Err(err) => {
                CONNECTION.with_borrow_mut(|c| c.passes.remove(&item.key));
                bridge::report(env, "quiet.release", Some(&err));
                result.kept = true;
            }
        }
    }
    CONNECTION.with_borrow_mut(|c| c.count = c.count.saturating_sub(released.len()));
    keys::forget(env, listener, released.into_iter())?;
    result.dismissed = !dismissed.is_empty();
    // Their marks stay until `posted` has cancelled them, but not longer. An
    // item its app withdrew never comes back, and its mark must not cancel a
    // new message from an app that always sets the same time.
    let at = now_ms() - keys::LIFETIME_MS + CANCEL_MS;
    keys::snoozed(env, listener, dismissed.into_iter().map(|key| (key, at)))?;
    Ok(result)
}

/// Held items follow a new return time. From Android 11, snoozing a snoozed key
/// again only moves the end of its hold. The fixed hold keeps counting from the
/// post, so an item that has already waited longer returns now.
pub(super) fn reschedule(env: &mut JNIEnv, listener: &Obj, minute: i32) -> Result {
    let next = hold(env, listener)?;
    let now = now_ms();
    let held = ours(env, listener)?;
    let calls = held.rehold(|item| {
        Some(if minute < 0 {
            policy::hold_left(now - item.post_time)
        } else {
            next
        })
    });
    let mut moved = Vec::new();
    for (item, hold) in calls {
        match snooze(env, listener, &item.key, hold) {
            Ok(()) if item.at.is_none() => {}
            Ok(()) => moved.push((item.key.as_str(), keys::time(hold))),
            Err(err) => bridge::report(env, "quiet.reschedule", Some(&err)),
        }
    }
    keys::snoozed(env, listener, moved)
}

impl Item {
    pub(super) fn title(&self, env: &mut JNIEnv) -> Result<String> {
        env.with_local_frame(8, |env| -> Result<String> {
            let n = env
                .call_method(
                    &self.sbn,
                    "getNotification",
                    "()Landroid/app/Notification;",
                    &[],
                )?
                .l()?;
            let extras = env.get_field(n, "extras", "Landroid/os/Bundle;")?.l()?;
            if extras.is_null() {
                return Ok(String::new());
            }
            let key = env.new_string("android.title")?;
            let text = env
                .call_method(
                    extras,
                    "getCharSequence",
                    "(Ljava/lang/String;)Ljava/lang/CharSequence;",
                    &[(&key).into()],
                )?
                .l()?;
            Ok(bridge::to_string(env, &text)?.trim().to_owned())
        })
    }

    fn send(&self, ui: &mut Ui) -> Result {
        let notification = ui
            .env
            .call_method(
                &self.sbn,
                "getNotification",
                "()Landroid/app/Notification;",
                &[],
            )?
            .l()?;
        let pending = ui
            .env
            .get_field(notification, "contentIntent", "Landroid/app/PendingIntent;")?
            .l()?;
        if pending.is_null() {
            return Err(jni::errors::Error::NullPtr("contentIntent"));
        }
        let options = if ui.state.sdk >= 34 {
            let opts = ui
                .env
                .call_static_method(
                    "android/app/ActivityOptions",
                    "makeBasic",
                    "()Landroid/app/ActivityOptions;",
                    &[],
                )?
                .l()?;
            // API 36 can restrict the launch to this visible user tap.
            let mode = if ui.state.sdk >= 36 { 4 } else { 1 };
            ui.env.call_method(
                &opts,
                "setPendingIntentBackgroundActivityStartMode",
                "(I)Landroid/app/ActivityOptions;",
                &[mode.into()],
            )?;
            ui.env
                .call_method(&opts, "toBundle", "()Landroid/os/Bundle;", &[])?
                .l()?
        } else {
            Obj::null()
        };
        let null = Obj::null();
        ui.env.call_method(pending, "send",
            "(Landroid/content/Context;ILandroid/content/Intent;Landroid/app/PendingIntent$OnFinished;Landroid/os/Handler;Ljava/lang/String;Landroid/os/Bundle;)V",
            &[ui.activity.into(), 0.into(), (&null).into(), (&null).into(), (&null).into(), (&null).into(), (&options).into()])?.v()
    }

    fn launch(&self, ui: &mut Ui) -> Result {
        let app = ui
            .state
            .apps
            .iter()
            .find(|app| app.user == self.profile && app.package == self.package)
            .cloned()
            .ok_or(jni::errors::Error::NullPtr("app"))?;
        ui.launch_profile(&app, None)
    }

    pub(super) fn open(&self, ui: &mut Ui) -> Result {
        let Some(active) = connected() else {
            return Ok(());
        };
        // Not every notification has a tap action, and an app can cancel it.
        if let Err(error) = self.send(ui) {
            bridge::report(ui.env, "quiet.send", Some(&error));
            if let Err(error) = self.launch(ui) {
                bridge::report(ui.env, "quiet.launch", Some(&error));
                let message = ui.s("unable_to_open_app");
                return ui.toast(&message);
            }
        }
        // The listener writes day and count together. Only personal package
        // names may enter the main preference file used for device transfer.
        if self.profile == ui.state.user {
            crate::calm::record_open(ui.env, active.as_obj(), &self.package)?;
        }
        keys::dismiss(
            ui.env,
            active.as_obj(),
            std::iter::once((self.key.as_str(), self.when)),
        )
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn media_is_checked_only_when_it_can_change_the_decision() {
        for category in [
            "",
            "call",
            "missed_call",
            "alarm",
            "navigation",
            "transport",
            "sys",
            "err",
            "msg",
        ] {
            for flags in 0..16 {
                let ongoing = flags & 1 != 0;
                let clearable = flags & 2 != 0;
                let summary = flags & 4 != 0;
                let media = flags & 8 != 0;
                let mut inspected = false;
                let result = protected(category, ongoing, clearable, summary, || {
                    inspected = true;
                    Ok(media)
                })
                .unwrap();
                assert_eq!(
                    result,
                    policy::quiet(category, ongoing, clearable, summary, media)
                );
                assert_eq!(
                    inspected,
                    !policy::quiet(category, ongoing, clearable, summary, false)
                );
            }
        }
    }

    #[test]
    fn package_rows_preserve_exact_names_and_android_whitespace() {
        let csv = " , com.app,  ,com.app.beta\u{1f},\u{a0}com.app,\u{85}keep";
        let entries = packages(csv).collect::<HashSet<_>>();
        assert_eq!(
            entries,
            HashSet::from(["com.app", "com.app.beta", "\u{85}keep"])
        );
        assert!(!packages(csv).any(|name| name == "com"));
    }

    #[test]
    fn short_default_cache_and_profile_specific_launcher_entries_expire() {
        let mut apps = AppFacts::default();
        assert_eq!(apps.is_default("dialer", 0), None);
        apps.defaults = Some((DEFAULTS_MS, ["dialer".into(), "sms".into()]));
        assert_eq!(apps.is_default("dialer", DEFAULTS_MS - 1), Some(true));
        assert_eq!(apps.is_default("other", DEFAULTS_MS - 1), Some(false));
        assert_eq!(apps.is_default("sms", DEFAULTS_MS), None);
        let personal = ("same.package".into(), 0);
        let work = ("same.package".into(), 10);
        assert_eq!(apps.launchable(&personal, 10), None);
        apps.entries.insert(personal.clone(), true);
        assert_eq!(apps.launchable(&work, 11), None);
        apps.entries.insert(work.clone(), false);
        assert_eq!(apps.launchable(&work, LAUNCHABLE_MS + 9), Some(false));
        assert_eq!(apps.launchable(&personal, LAUNCHABLE_MS + 9), Some(true));
        assert_eq!(apps.launchable(&personal, LAUNCHABLE_MS + 10), None);
        assert_eq!(apps.launchable(&work, LAUNCHABLE_MS + 10), None);
    }

    #[test]
    fn invalidation_keeps_released_notification_passes() {
        CONNECTION.with_borrow_mut(|c| {
            c.apps.defaults = Some((DEFAULTS_MS, ["dialer".into(), "sms".into()]));
            c.passes.insert("item".into(), 42);
        });
        apps_changed();
        CONNECTION.with_borrow_mut(|c| {
            assert!(c.apps.defaults.is_none());
            assert_eq!(c.passes.remove("item"), Some(42));
        });
    }

    #[test]
    fn emergency_and_system_packages_are_never_filtered() {
        let own = "com.parem.launcher.rust";
        for name in [
            own,
            "android",
            "com.android.settings",
            "com.android.systemui",
            "com.android.phone",
            "com.google.android.cellbroadcastreceiver",
            "com.android.cellbroadcastreceiver",
            "com.android.cellbroadcastreceiver.module",
        ] {
            assert!(exempt(own, name));
        }
        assert!(!exempt(own, "com.android.settings.other"));
    }
}
