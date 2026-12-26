//! Per-app grayscale follows foreground changes only while Parem is away.
//! After a limit the watch only checks that Parem is still the Home app, for as long
//! as the screen is grey.
//! Android screen broadcasts wake the worker. There is no timer while the
//! display is off, and no registered receiver after a return to the launcher.
use super::{APP_FG, Prefs, Raw, is_marked, read_screen, release, set_app_foreground};
use crate::{Obj, Result, Ui, bridge, calm::usage::usage_allowed};
use jni::{JNIEnv, objects::GlobalRef};
use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
};

/// Lock order when committing a tick: WATCH, then the grayscale planner.
/// Never hold WATCH during the usage query or an Android registration.
static WATCH: Mutex<Option<Arc<Watch>>> = Mutex::new(None);

struct Watch {
    /// Follow marked apps.
    apps: bool,
    context: GlobalRef,
    receiver: GlobalRef,
    handler: GlobalRef,
    thread: GlobalRef,
    power: GlobalRef,
    scan: Mutex<Scan>,
}

struct Scan {
    since: i64,
    own: String,
    event: GlobalRef,
    pm: GlobalRef,
    usage: GlobalRef,
    apps: AppCache,
    /// A marked app is in front, as far as the events so far tell.
    marked: bool,
    /// An app opened past its limit keeps the screen grey.
    limit: bool,
}

// Package callbacks end with the Activity. Bound the cache even when a
// background watch outlives it, and stop if Parem is no longer Home.
const RECHECK_MS: i64 = 60_000;

const APPS_TICK_MS: i64 = 1_000;
// Android 14 and later freeze a cached process after about ten seconds.
const LIMIT_TICK_MS: i64 = 3_000;

struct AppCache {
    stamp: i64,
    checked_at: i64,
    launchable: HashMap<String, bool>,
}

impl AppCache {
    fn new(stamp: i64, now: i64) -> Self {
        Self {
            stamp,
            checked_at: now,
            launchable: HashMap::new(),
        }
    }

    fn ready(&mut self, stamp: i64, now: i64, home: impl FnOnce() -> Result<bool>) -> Result<bool> {
        if stamp == self.stamp && (0..RECHECK_MS).contains(&now.saturating_sub(self.checked_at)) {
            return Ok(true);
        }
        if !home()? {
            return Ok(false);
        }
        self.launchable.clear();
        self.stamp = stamp;
        self.checked_at = now;
        Ok(true)
    }
}

#[derive(Debug, PartialEq, Eq)]
enum Tick {
    WaitForScreen,
    Stop,
    Poll,
}

fn next_tick(interactive: bool, access: impl FnOnce() -> Result<bool>) -> Result<Tick> {
    Ok(if !interactive {
        Tick::WaitForScreen
    } else if access()? {
        Tick::Poll
    } else {
        Tick::Stop
    })
}

/// Whether the screen is grey for the watch, or this tick would turn it grey. No event
/// means the same app is still in front.
fn holds_grey(limit: bool, front: &mut bool, event: Option<bool>) -> bool {
    if let Some(marked) = event {
        *front = marked;
    }
    limit || *front
}

fn service<'j>(env: &mut JNIEnv<'j>, context: &Obj, name: &str) -> Result<Obj<'j>> {
    let name = env.new_string(name)?;
    env.call_method(
        context,
        "getSystemService",
        "(Ljava/lang/String;)Ljava/lang/Object;",
        &[(&name).into()],
    )?
    .l()
}

fn home_held(env: &mut JNIEnv, context: &Obj) -> Result<bool> {
    let roles = service(env, context, "role")?;
    let home = env.new_string("android.app.role.HOME")?;
    env.call_method(
        &roles,
        "isRoleHeld",
        "(Ljava/lang/String;)Z",
        &[(&home).into()],
    )?
    .z()
}

impl Scan {
    fn foreground(&mut self, env: &mut JNIEnv, context: &Obj, now: i64) -> Result<Option<bool>> {
        let events = env
            .call_method(
                self.usage.as_obj(),
                "queryEvents",
                "(JJ)Landroid/app/usage/UsageEvents;",
                &[self.since.into(), now.into()],
            )?
            .l()?;
        let event = self.event.as_obj();
        let pm = self.pm.as_obj();
        let mut front = None;
        while !events.is_null()
            && env
                .call_method(
                    &events,
                    "getNextEvent",
                    "(Landroid/app/usage/UsageEvents$Event;)Z",
                    &[event.into()],
                )?
                .z()?
        {
            self.since = env.call_method(event, "getTimeStamp", "()J", &[])?.j()?;
            // ACTIVITY_RESUMED. Parem's own resume would read as an unmarked app, and apps
            // without a launcher entry (permission dialogs, recents) would flash colour
            if env.call_method(event, "getEventType", "()I", &[])?.i()? != 1 {
                continue;
            }
            let name = env
                .call_method(event, "getPackageName", "()Ljava/lang/String;", &[])?
                .l()?;
            let package = crate::bridge::to_string(env, &name)?;
            env.delete_local_ref(name)?;
            if package == self.own {
                continue;
            }
            let entry = match self.apps.launchable.get(&package) {
                Some(&known) => known,
                None => {
                    let p = env.new_string(&package)?;
                    let intent = env
                        .call_method(
                            pm,
                            "getLaunchIntentForPackage",
                            "(Ljava/lang/String;)Landroid/content/Intent;",
                            &[(&p).into()],
                        )?
                        .l()?;
                    let known = !intent.is_null();
                    env.delete_local_ref(intent)?;
                    env.delete_local_ref(p)?;
                    self.apps.launchable.insert(package.clone(), known);
                    known
                }
            };
            if entry {
                front = Some(package);
            }
        }
        Ok(match &front {
            Some(package) => Some(is_marked(&mut Raw::open(env, context)?, package)?),
            None => None,
        })
    }
}

impl Watch {
    fn register(ui: &mut Ui, thread: &Obj, since: i64, apps: bool, limit: bool) -> Result<Self> {
        let env = &mut ui.env;
        let context = env
            .call_method(
                ui.activity,
                "getApplicationContext",
                "()Landroid/content/Context;",
                &[],
            )?
            .l()?;
        let looper = env
            .call_method(thread, "getLooper", "()Landroid/os/Looper;", &[])?
            .l()?;
        let handler = env.new_object(
            "android/os/Handler",
            "(Landroid/os/Looper;)V",
            &[(&looper).into()],
        )?;
        let receiver = env.new_object("com/parem/launcher/rust/GrayscaleWatch", "()V", &[])?;
        let filter = env.new_object("android/content/IntentFilter", "()V", &[])?;
        for action in [
            "android.intent.action.SCREEN_ON",
            "android.intent.action.SCREEN_OFF",
        ] {
            let action = env.new_string(action)?;
            env.call_method(
                &filter,
                "addAction",
                "(Ljava/lang/String;)V",
                &[(&action).into()],
            )?;
        }
        let power = service(env, &context, "power")?;
        let usage = service(env, &context, "usagestats")?;
        let event = env.new_object("android/app/usage/UsageEvents$Event", "()V", &[])?;
        let pm = env
            .call_method(
                &context,
                "getPackageManager",
                "()Landroid/content/pm/PackageManager;",
                &[],
            )?
            .l()?;
        let marked = Raw::open(env, &context)?.read_bool(APP_FG, false)?;
        let watch = Self {
            apps,
            context: env.new_global_ref(&context)?,
            receiver: env.new_global_ref(&receiver)?,
            handler: env.new_global_ref(&handler)?,
            thread: env.new_global_ref(thread)?,
            power: env.new_global_ref(power)?,
            scan: Mutex::new(Scan {
                since,
                own: ui.state.package.clone(),
                event: env.new_global_ref(event)?,
                pm: env.new_global_ref(pm)?,
                usage: env.new_global_ref(usage)?,
                // The caller checked the role immediately before starting.
                apps: AppCache::new(crate::apps::package_stamp(), crate::now_ms()),
                marked,
                limit,
            }),
        };
        // Both actions are protected system broadcasts. API 33 added
        // RECEIVER_NOT_EXPORTED to the five-argument overload from API 26.
        let flags: i32 = if ui.state.sdk >= 33 { 4 } else { 0 };
        env.call_method(
            &context,
            "registerReceiver",
            "(Landroid/content/BroadcastReceiver;Landroid/content/IntentFilter;Ljava/lang/String;Landroid/os/Handler;I)Landroid/content/Intent;",
            &[(&receiver).into(), (&filter).into(), (&Obj::null()).into(), (&handler).into(), flags.into()],
        )?;
        Ok(watch)
    }

    fn remove_tick(&self, env: &mut JNIEnv) -> Result {
        env.call_method(
            &self.handler,
            "removeCallbacks",
            "(Ljava/lang/Runnable;)V",
            &[self.receiver.as_obj().into()],
        )?
        .v()
    }

    fn post(&self, env: &mut JNIEnv, delay: i64) -> Result<bool> {
        env.call_method(
            &self.handler,
            "postDelayed",
            "(Ljava/lang/Runnable;J)Z",
            &[self.receiver.as_obj().into(), delay.into()],
        )?
        .z()
    }

    fn close(&self, env: &mut JNIEnv) {
        if let Err(error) = self.remove_tick(env) {
            bridge::report(env, "grayscale.removeTick", Some(&error));
        }
        if let Err(error) = env.call_method(
            &self.context,
            "unregisterReceiver",
            "(Landroid/content/BroadcastReceiver;)V",
            &[self.receiver.as_obj().into()],
        ) {
            bridge::report(env, "grayscale.unregister", Some(&error));
        }
        quit(env, self.thread.as_obj());
    }

    fn tick(self: &Arc<Self>, env: &mut JNIEnv) -> Result<bool> {
        // Screen broadcasts can arrive late. Check current power state on
        // the worker and keep the last event timestamp across screen-off.
        let interactive = env
            .call_method(&self.power, "isInteractive", "()Z", &[])?
            .z()?;
        let context = self.context.as_obj();
        match next_tick(interactive, || {
            Ok(!self.apps || usage_allowed(env, context)?)
        })? {
            Tick::WaitForScreen => return Ok(true),
            Tick::Stop => return Ok(false),
            Tick::Poll => {}
        }
        let marked = {
            let mut scan = self.scan.lock().unwrap_or_else(|e| e.into_inner());
            let mut marked = None;
            if self.apps {
                let now = crate::now_ms();
                if !scan.apps.ready(crate::apps::package_stamp(), now, || {
                    home_held(env, context)
                })? {
                    return Ok(false);
                }
                marked = scan.foreground(env, context, now)?;
            }
            // Colour can come back without Parem, from the shade for example. Then
            // there is nothing left to watch after a limit
            if scan.limit && !read_screen(env, context)?.grey() {
                if !self.apps {
                    return Ok(false);
                }
                scan.limit = false;
            }
            // Under another Home app Android soon freezes this process, and then
            // nothing could bring colour back. So ask on every tick with grey at stake
            if holds_grey(scan.limit, &mut scan.marked, marked) && !home_held(env, context)? {
                return Ok(false);
            }
            marked
        };
        let current = WATCH.lock().unwrap_or_else(|e| e.into_inner());
        if !current
            .as_ref()
            .is_some_and(|watch| Arc::ptr_eq(watch, self))
        {
            return Ok(true);
        }
        if let Some(marked) = marked
            && marked != Raw::open(env, context)?.read_bool(APP_FG, false)?
        {
            set_app_foreground(env, context, marked)?;
        }
        self.post(
            env,
            if self.apps {
                APPS_TICK_MS
            } else {
                LIMIT_TICK_MS
            },
        )
    }
}

fn quit(env: &mut JNIEnv, thread: &Obj) {
    if let Err(error) = env.call_method(thread, "quitSafely", "()Z", &[]) {
        bridge::report(env, "grayscale.quit", Some(&error));
    }
}

pub(super) fn stop(env: &mut JNIEnv) {
    let old = WATCH.lock().unwrap_or_else(|e| e.into_inner()).take();
    if let Some(watch) = old {
        watch.close(env);
    }
}

/// Only started as the Home app, for users with marked apps and both grants or while an
/// app past its limit keeps the screen grey.
/// The next app can resume before Parem stops, so read from the last pause.
pub(super) fn start(ui: &mut Ui, since: i64, apps: bool, limit: bool) -> Result {
    stop(ui.env);
    let name = ui.js("grayscale-watch")?;
    let thread = ui.env.new_object(
        "android/os/HandlerThread",
        "(Ljava/lang/String;I)V",
        &[(&name).into(), 10.into()], // THREAD_PRIORITY_BACKGROUND
    )?;
    ui.env.call_method(&thread, "start", "()V", &[])?;
    let watch = match Watch::register(ui, &thread, since, apps, limit) {
        Ok(watch) => Arc::new(watch),
        Err(error) => {
            bridge::report(ui.env, "grayscale.register", Some(&error));
            quit(ui.env, &thread);
            return set_app_foreground(ui.env, ui.activity, false);
        }
    };
    *WATCH.lock().unwrap_or_else(|e| e.into_inner()) = Some(watch.clone());
    dispatch(ui.env, watch.receiver.as_obj(), true)
}

fn dispatch(env: &mut JNIEnv, receiver: &Obj, wake: bool) -> Result {
    let Some(watch) = WATCH.lock().unwrap_or_else(|e| e.into_inner()).clone() else {
        return Ok(());
    };
    if !env.is_same_object(&watch.receiver, receiver)? {
        return Ok(());
    }
    // A broadcast can race the initial post from onStop. Drop any
    // duplicate tick before reading or scheduling a replacement.
    let result = watch.remove_tick(env).and_then(|_| {
        if wake {
            watch.post(env, 0)
        } else {
            watch.tick(env)
        }
    });
    match result {
        Ok(true) => return Ok(()),
        Ok(false) => {}
        Err(error) => bridge::report(env, "grayscale.watch", Some(&error)),
    }
    // A lost grant or Home role or a failed worker must not leave the screen grey.
    let mut current = WATCH.lock().unwrap_or_else(|e| e.into_inner());
    if !current.as_ref().is_some_and(|w| Arc::ptr_eq(w, &watch)) {
        return Ok(());
    }
    current.take();
    let result = release(env, watch.context.as_obj());
    drop(current);
    watch.close(env);
    result
}

#[unsafe(export_name = "Java_com_parem_launcher_rust_GrayscaleWatch_onReceive")]
pub extern "system" fn screen<'j>(
    env: JNIEnv<'j>,
    receiver: Obj<'j>,
    _ctx: Obj<'j>,
    _intent: Obj<'j>,
) {
    bridge::guard(env, "grayscale.screen", |env| {
        dispatch(env, &receiver, true)
    });
}

#[unsafe(export_name = "Java_com_parem_launcher_rust_GrayscaleWatch_run")]
pub extern "system" fn run<'j>(env: JNIEnv<'j>, receiver: Obj<'j>) {
    bridge::guard(env, "grayscale.tick", |env| dispatch(env, &receiver, false));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn app_cache_checks_home_only_when_it_expires_or_packages_change() {
        let mut apps = AppCache::new(1, 100);
        apps.launchable.insert("app".into(), true);
        assert!(apps.ready(1, 99 + RECHECK_MS, || panic!("fresh")).unwrap());
        assert_eq!(apps.launchable.get("app"), Some(&true));
        assert!(apps.ready(2, 99 + RECHECK_MS, || Ok(true)).unwrap());
        assert!(apps.launchable.is_empty());
        apps.launchable.insert("app".into(), false);
        assert!(apps.ready(2, 99 + 2 * RECHECK_MS, || Ok(true)).unwrap());
        assert!(apps.launchable.is_empty());
        assert!(!apps.ready(2, 50, || Ok(false)).unwrap());
    }

    #[test]
    fn a_lost_role_or_failed_lookup_never_extends_the_watch() {
        let mut apps = AppCache::new(1, 0);
        assert!(!apps.ready(1, RECHECK_MS, || Ok(false)).unwrap());
        assert!(
            apps.ready(1, RECHECK_MS, || Err(jni::errors::Error::NullPtr("role")))
                .is_err()
        );
        assert_eq!(apps.checked_at, 0);
    }

    #[test]
    fn the_home_role_is_asked_for_only_while_grey_is_at_stake() {
        let mut front = false;
        assert!(!holds_grey(false, &mut front, None));
        assert!(!holds_grey(false, &mut front, Some(false)));
        // Before the first grey tick, then for as long as the marked app stays
        assert!(holds_grey(false, &mut front, Some(true)));
        assert!(holds_grey(false, &mut front, None));
        assert!(!holds_grey(false, &mut front, Some(false)));
        assert!(!holds_grey(false, &mut front, None));
        // After a limit the app in front does not matter
        assert!(holds_grey(true, &mut front, None));
        assert!(holds_grey(true, &mut front, Some(false)));
    }

    #[test]
    fn screen_off_never_queries_usage_and_only_a_granted_resume_polls() {
        assert_eq!(
            next_tick(false, || panic!("screen off")).unwrap(),
            Tick::WaitForScreen
        );
        assert_eq!(next_tick(true, || Ok(true)).unwrap(), Tick::Poll);
        assert_eq!(next_tick(true, || Ok(false)).unwrap(), Tick::Stop);
    }
}
