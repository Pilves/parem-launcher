//! Per-app grayscale follows foreground changes only while Parem is away.
//! Android screen broadcasts wake the worker. There is no timer while the
//! display is off, and no registered receiver after a return to the launcher.
use super::{APP_FG, Prefs, Raw, is_marked, set_app_foreground};
use crate::{Obj, Result, Ui, bridge};
use jni::{JNIEnv, objects::GlobalRef};
use std::{
    collections::HashMap,
    sync::{Arc, Mutex},
};

/// Lock order when committing a tick: WATCH, then the grayscale planner.
/// Never hold WATCH during the usage query or an Android registration.
static WATCH: Mutex<Option<Arc<Watch>>> = Mutex::new(None);

struct Watch {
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
    launchable: HashMap<String, bool>,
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

fn usage_allowed(env: &mut JNIEnv, context: &Obj) -> Result<bool> {
    let ops = service(env, context, "appops")?;
    let op = env.new_string("android:get_usage_stats")?;
    let uid = env
        .call_static_method("android/os/Process", "myUid", "()I", &[])?
        .i()?;
    let package = env
        .call_method(context, "getPackageName", "()Ljava/lang/String;", &[])?
        .l()?;
    Ok(env
        .call_method(
            &ops,
            "unsafeCheckOpNoThrow",
            "(Ljava/lang/String;ILjava/lang/String;)I",
            &[(&op).into(), uid.into(), (&package).into()],
        )?
        .i()?
        == 0)
}

impl Scan {
    fn foreground(&mut self, env: &mut JNIEnv, context: &Obj) -> Result<Option<bool>> {
        let events = env
            .call_method(
                self.usage.as_obj(),
                "queryEvents",
                "(JJ)Landroid/app/usage/UsageEvents;",
                &[self.since.into(), crate::now_ms().into()],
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
            let entry = match self.launchable.get(&package) {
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
                    self.launchable.insert(package.clone(), known);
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
    fn register(ui: &mut Ui, thread: &Obj, since: i64) -> Result<Self> {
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
        let watch = Self {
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
                launchable: HashMap::new(),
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
        match next_tick(interactive, || usage_allowed(env, context))? {
            Tick::WaitForScreen => return Ok(true),
            Tick::Stop => return Ok(false),
            Tick::Poll => {}
        }
        let marked = self
            .scan
            .lock()
            .unwrap_or_else(|e| e.into_inner())
            .foreground(env, context)?;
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
        self.post(env, 1_000)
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

/// Only started for users with marked apps, both grants and the Home role.
/// The next app can resume before Parem stops, so read from the last pause.
pub(super) fn start(ui: &mut Ui, since: i64) -> Result {
    stop(ui.env);
    let name = ui.js("grayscale-watch")?;
    let thread = ui.env.new_object(
        "android/os/HandlerThread",
        "(Ljava/lang/String;I)V",
        &[(&name).into(), 10.into()], // THREAD_PRIORITY_BACKGROUND
    )?;
    ui.env.call_method(&thread, "start", "()V", &[])?;
    let watch = match Watch::register(ui, &thread, since) {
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
    // A lost grant or a failed worker must not leave the screen grey.
    let mut current = WATCH.lock().unwrap_or_else(|e| e.into_inner());
    if !current.as_ref().is_some_and(|w| Arc::ptr_eq(w, &watch)) {
        return Ok(());
    }
    current.take();
    let result = set_app_foreground(env, watch.context.as_obj(), false);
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
    fn screen_off_never_queries_usage_and_only_a_granted_resume_polls() {
        assert_eq!(
            next_tick(false, || panic!("screen off")).unwrap(),
            Tick::WaitForScreen
        );
        assert_eq!(next_tick(true, || Ok(true)).unwrap(), Tick::Poll);
        assert_eq!(next_tick(true, || Ok(false)).unwrap(), Tick::Stop);
    }
}
