//! System grayscale through the Secure-settings daltonizer (helper/GrayscaleController,
//! GrayscalePolicy, ui/GrayscaleSheet). Needs WRITE_SECURE_SETTINGS, which only adb can
//! grant. [reconcile] is the only writer and is idempotent: launcher start, every resume,
//! each trigger change, the focus-end job and the app watch all call it, so a crash or a
//! missed callback heals on the next Home press. Parem only undoes what it did itself.
use super::{ID_GRAY_TOGGLE, ID_GRAY_URL, Prefs, Raw, caught, clock, focus, is_checked, line};
use crate::{
    Obj, Result, Ui,
    network::{self, Job},
    policy,
    prefs::Value,
    sheet::Row,
    wellbeing,
};
use jni::JNIEnv;
use std::{
    collections::HashMap,
    sync::{
        Mutex,
        atomic::{AtomicU64, Ordering},
    },
    time::Duration,
};

// Exported: the user's choices
const ON_FOCUS: &str = "GRAYSCALE_ON_FOCUS";
const ON_LIMIT: &str = "GRAYSCALE_ON_LIMIT";
const APPS: &str = "GRAYSCALE_APPS";
// Device-moment state, excluded from export
const MANUAL: &str = "GRAYSCALE_MANUAL";
const APPLIED: &str = "GRAYSCALE_APPLIED";
const SUPPRESSED: &str = "GRAYSCALE_SUPPRESSED";
const LIMIT_OVERRIDE: &str = "GRAYSCALE_LIMIT_OVERRIDE";
const LEFT_SINCE_OVERRIDE: &str = "GRAYSCALE_LEFT_SINCE_OVERRIDE";
const PREV_ENABLED: &str = "GRAYSCALE_PREV_ENABLED";
const PREV_MODE: &str = "GRAYSCALE_PREV_MODE";
const APP_FG: &str = "GRAYSCALE_APP_FG";
const BOOLEANS: [&str; 9] = [
    ON_FOCUS,
    ON_LIMIT,
    MANUAL,
    APPLIED,
    SUPPRESSED,
    LIMIT_OVERRIDE,
    LEFT_SINCE_OVERRIDE,
    PREV_ENABLED,
    APP_FG,
];

// @hide constants in Settings.Secure
const SECURE_ENABLED: &str = "accessibility_display_daltonizer_enabled";
const SECURE_MODE: &str = "accessibility_display_daltonizer";
// DALTONIZER_CORRECT_DEUTERANOMALY, restored when the mode had never been set
const DEFAULT_MODE: i32 = 12;
const MODE_UNSET: i32 = -1;
const MONOCHROMACY: i32 = 0;

const APPLY_AND_SAVE: i32 = 0;
const RESTORE: i32 = 1;
const USER_OVERRIDE: i32 = 2;
const CLEAR_SUPPRESSION: i32 = 3;

const FOCUS_END_SLACK_MS: i64 = 100;
const POLL_MS: i64 = 2_000;
const RELEASE_PACKAGE: &str = "com.parem.launcher";

/// Two planners must never act on the same reads: both would RESTORE, or one would
/// read the other's restored colour as a user override.
static RECONCILE: Mutex<()> = Mutex::new(());
/// Elapsed-clock target of the pending focus-end job, so the reconciles of one resume
/// do not replace an identical job. In memory: after process death the next reconcile
/// enqueues again.
static FOCUS_END: Mutex<Option<i64>> = Mutex::new(None);
/// The running app watch. Lock order: WATCH, then RECONCILE.
static WATCH: Mutex<u64> = Mutex::new(0);
static WATCH_SERIAL: AtomicU64 = AtomicU64::new(0);

#[derive(Clone, Copy, Debug, PartialEq)]
struct Screen {
    enabled: bool,
    mode: i32,
}
impl Screen {
    fn grey(self) -> bool {
        self.enabled && self.mode == MONOCHROMACY
    }
}

struct Triggers {
    manual: bool,
    on_focus: bool,
    on_limit: bool,
    limit_override: bool,
    app: bool,
    applied: bool,
    suppressed: bool,
}

impl Triggers {
    fn read(p: &mut impl Prefs) -> Result<Self> {
        Ok(Self {
            manual: p.read_bool(MANUAL, false)?,
            on_focus: p.read_bool(ON_FOCUS, false)?,
            on_limit: p.read_bool(ON_LIMIT, false)?,
            limit_override: p.read_bool(LIMIT_OVERRIDE, false)?,
            app: p.read_bool(APP_FG, false)?,
            applied: p.read_bool(APPLIED, false)?,
            suppressed: p.read_bool(SUPPRESSED, false)?,
        })
    }
    fn desired(&self, focus_active: bool) -> bool {
        wellbeing::grayscale_wanted(
            self.manual,
            self.on_focus,
            focus_active,
            self.on_limit,
            self.limit_override,
            self.app,
        )
    }
    fn plan(&self, focus_active: bool, current: Screen) -> i32 {
        let desired = self.desired(focus_active);
        if !desired && !self.applied && !self.suppressed {
            return 4;
        }
        policy::grayscale(desired, self.applied, self.suppressed, current.grey())
    }
}

pub(super) fn granted(env: &mut JNIEnv, context: &Obj) -> Result<bool> {
    let permission = env.new_string("android.permission.WRITE_SECURE_SETTINGS")?;
    Ok(env
        .call_method(
            context,
            "checkSelfPermission",
            "(Ljava/lang/String;)I",
            &[(&permission).into()],
        )?
        .i()?
        == 0)
}

fn resolver<'j>(env: &mut JNIEnv<'j>, context: &Obj) -> Result<Obj<'j>> {
    env.call_method(
        context,
        "getContentResolver",
        "()Landroid/content/ContentResolver;",
        &[],
    )?
    .l()
}

fn secure_get(env: &mut JNIEnv, cr: &Obj, name: &str, fallback: i32) -> Result<i32> {
    let name = env.new_string(name)?;
    env.call_static_method(
        "android/provider/Settings$Secure",
        "getInt",
        "(Landroid/content/ContentResolver;Ljava/lang/String;I)I",
        &[cr.into(), (&name).into(), fallback.into()],
    )?
    .i()
}

fn secure_put(env: &mut JNIEnv, cr: &Obj, name: &str, value: i32) -> Result {
    let name = env.new_string(name)?;
    env.call_static_method(
        "android/provider/Settings$Secure",
        "putInt",
        "(Landroid/content/ContentResolver;Ljava/lang/String;I)Z",
        &[cr.into(), (&name).into(), value.into()],
    )?;
    Ok(())
}

fn read_screen(env: &mut JNIEnv, context: &Obj) -> Result<Screen> {
    let cr = resolver(env, context)?;
    Ok(Screen {
        enabled: secure_get(env, &cr, SECURE_ENABLED, 0)? == 1,
        mode: secure_get(env, &cr, SECURE_MODE, MODE_UNSET)?,
    })
}

/// Mode first when turning on, so it never flashes the old correction. False when
/// Android refused: the grant is missing or was revoked.
fn write_screen(env: &mut JNIEnv, context: &Obj, state: Screen) -> Result<bool> {
    let cr = resolver(env, context)?;
    let result = if state.enabled {
        secure_put(env, &cr, SECURE_MODE, state.mode)
            .and_then(|_| secure_put(env, &cr, SECURE_ENABLED, 1))
    } else {
        secure_put(env, &cr, SECURE_ENABLED, 0)
            .and_then(|_| secure_put(env, &cr, SECURE_MODE, state.mode))
    };
    Ok(caught(env, result)?.is_some())
}

fn clear_applied() -> [(&'static str, Option<Value>); 3] {
    [
        (APPLIED, Some(Value::Boolean(false))),
        (PREV_ENABLED, None),
        (PREV_MODE, None),
    ]
}

fn focus_active(env: &mut JNIEnv, context: &Obj) -> Result<bool> {
    let f = focus::Focus::read(&mut Raw::open(env, context)?)?;
    Ok(f.active(clock(env)?))
}

/// Returns whether the focus-end job is needed.
fn reconcile_locked(env: &mut JNIEnv, context: &Obj) -> Result<bool> {
    let t = Triggers::read(&mut Raw::open(env, context)?)?;
    // When no trigger or restoration is due, skip two secure settings
    // provider calls on every resume. Never skip a pending restoration.
    if !t.on_focus && !t.desired(false) && !t.applied && !t.suppressed {
        return Ok(false);
    }
    let current = read_screen(env, context)?;
    let active = t.on_focus && focus_active(env, context)?;
    let action = t.plan(active, current);
    match action {
        APPLY_AND_SAVE => {
            if !granted(env, context)? {
                return Ok(false);
            }
            // APPLIED before the write: a crash in between then reads as a user
            // override (colour stays), never as grey nobody owns
            Raw::open(env, context)?.write(
                &[
                    (PREV_ENABLED, Some(Value::Boolean(current.enabled))),
                    (PREV_MODE, Some(Value::Int(current.mode))),
                    (APPLIED, Some(Value::Boolean(true))),
                ],
                true,
            )?;
            if !write_screen(
                env,
                context,
                Screen {
                    enabled: true,
                    mode: MONOCHROMACY,
                },
            )? {
                // A failed application must not claim the screen
                Raw::open(env, context)?.write(&clear_applied(), true)?;
                return Ok(false);
            }
        }
        RESTORE => {
            let mut raw = Raw::open(env, context)?;
            let enabled = raw.read_bool(PREV_ENABLED, false)?;
            let mode = raw.read_int(PREV_MODE, MODE_UNSET)?;
            let mode = if mode == MODE_UNSET {
                DEFAULT_MODE
            } else {
                mode
            };
            // Keep the saved state when this fails: it can be retried once access returns
            if !write_screen(env, context, Screen { enabled, mode })? {
                return Ok(false);
            }
            Raw::open(env, context)?.write(&clear_applied(), true)?;
        }
        USER_OVERRIDE => {
            let mut edits = clear_applied().to_vec();
            edits.push((MANUAL, Some(Value::Boolean(false))));
            edits.push((SUPPRESSED, Some(Value::Boolean(true))));
            Raw::open(env, context)?.write(&edits, true)?;
        }
        CLEAR_SUPPRESSION => {
            Raw::open(env, context)?.write(&[(SUPPRESSED, Some(Value::Boolean(false)))], true)?
        }
        _ => {}
    }
    Ok(Raw::open(env, context)?.read_bool(APPLIED, false)? && t.on_focus && active)
}

fn reconcile_env(env: &mut JNIEnv, context: &Obj) -> Result {
    let needed = {
        let _lock = RECONCILE.lock().unwrap_or_else(|e| e.into_inner());
        reconcile_locked(env, context)?
    };
    // Outside the lock, so scheduling never holds up the next plan
    if needed {
        schedule_focus_end(env, context)?;
    }
    Ok(())
}

/// On the main thread: reconcile, then bring the Ui snapshot up to date with what
/// this and the other writers stored.
pub(super) fn reconcile(ui: &mut Ui) -> Result {
    reconcile_env(ui.env, ui.activity)?;
    sync(ui)
}

fn sync(ui: &mut Ui) -> Result {
    let mut raw = Raw::open(ui.env, ui.activity)?;
    let mut values = Vec::new();
    for key in BOOLEANS {
        let value = if raw.contains(key)? {
            Some(Value::Boolean(raw.read_bool(key, false)?))
        } else {
            None
        };
        values.push((key, value));
    }
    let mode = if raw.contains(PREV_MODE)? {
        Some(Value::Int(raw.read_int(PREV_MODE, MODE_UNSET)?))
    } else {
        None
    };
    values.push((PREV_MODE, mode));
    let apps = if raw.contains(APPS)? {
        Some(Value::String(raw.read_string(APPS)?))
    } else {
        None
    };
    values.push((APPS, apps));
    let snapshot = &mut ui.state.prefs.values;
    for (key, value) in values {
        match value {
            Some(v) => snapshot.insert(key.to_owned(), v),
            None => snapshot.remove(key),
        };
    }
    Ok(())
}

fn write(ui: &mut Ui, edits: &[(&str, Option<Value>)], commit: bool) -> Result {
    Raw::open(ui.env, ui.activity)?.write(edits, commit)?;
    sync(ui)
}

fn bool_raw(ui: &mut Ui, key: &str) -> Result<bool> {
    Raw::open(ui.env, ui.activity)?.read_bool(key, false)
}

// ---- Focus end while the user is in another app ----

/// When the job fires, on the elapsed clock: the job holds a relative delay, so a
/// changed wall clock must move the target just as a changed end does.
fn focus_end_target(end: i64, now: i64, elapsed: i64) -> i64 {
    elapsed + (end - now).max(0) + 1_000
}

/// The slack only absorbs the gap between reading the two clocks.
fn same_focus_end_target(scheduled: Option<i64>, target: i64) -> bool {
    scheduled.is_some_and(|s| (s - target).abs() < FOCUS_END_SLACK_MS)
}

fn schedule_focus_end(env: &mut JNIEnv, context: &Obj) -> Result {
    let f = focus::Focus::read(&mut Raw::open(env, context)?)?;
    let end = match focus::label_env(env, f)? {
        Some(focus::Label::Timed(_)) => {
            let end = Raw::open(env, context)?.read_long("FOCUS_MODE_END_TIME", -1)?;
            if end <= 0 {
                return Ok(());
            }
            end
        }
        Some(focus::Label::ScheduledUntil(epoch)) => epoch,
        _ => return Ok(()),
    };
    let elapsed = super::elapsed(env)?;
    let target = focus_end_target(end, crate::now_ms(), elapsed);
    let mut scheduled = FOCUS_END.lock().unwrap_or_else(|e| e.into_inner());
    if same_focus_end_target(*scheduled, target) {
        return Ok(());
    }
    // Replaces any pending run, so re-enabling focus never leaves two
    network::schedule_once(env, context, Job::FocusEnd, target - elapsed)?;
    *scheduled = Some(target);
    Ok(())
}

pub(super) fn cancel_focus_end(env: &mut JNIEnv, context: &Obj) -> Result {
    let mut scheduled = FOCUS_END.lock().unwrap_or_else(|e| e.into_inner());
    *scheduled = None;
    network::cancel(env, context, Job::FocusEnd)
}

/// Only reconciles: past the end time focus is already inactive.
pub(super) fn focus_ended(env: &mut JNIEnv, context: &Obj) -> Result {
    // Before reconcile, which enqueues the next job if focus still runs
    *FOCUS_END.lock().unwrap_or_else(|e| e.into_inner()) = None;
    reconcile_env(env, context)
}

// ---- Choices ----

/// "Now" is an explicit choice inside Parem, so it also lifts a user override.
fn set_manual(ui: &mut Ui, on: bool) -> Result {
    write(
        ui,
        &[
            (MANUAL, Some(Value::Boolean(on))),
            (SUPPRESSED, Some(Value::Boolean(false))),
        ],
        true,
    )?;
    reconcile(ui)
}

/// Restores the manual choice if access disappears while the quick action runs.
fn toggle_manual_if_granted(ui: &mut Ui) -> Result<bool> {
    if !granted(ui.env, ui.activity)? {
        return Ok(false);
    }
    let manual = bool_raw(ui, MANUAL)?;
    let suppressed = bool_raw(ui, SUPPRESSED)?;
    set_manual(ui, !manual)?;
    if granted(ui.env, ui.activity)? {
        return Ok(true);
    }
    write(
        ui,
        &[
            (MANUAL, Some(Value::Boolean(manual))),
            (SUPPRESSED, Some(Value::Boolean(suppressed))),
        ],
        true,
    )?;
    Ok(false)
}

pub(super) fn quick(ui: &mut Ui) -> Result {
    let key = if !toggle_manual_if_granted(ui)? {
        "quick_grayscale_needs_access"
    } else if bool_raw(ui, MANUAL)? {
        "quick_grayscale_manual_on"
    } else {
        "quick_grayscale_manual_off"
    };
    let text = ui.s(key);
    ui.toast(&text)
}

fn has_marked(ui: &mut Ui) -> Result<bool> {
    Ok(!super::blank(
        &Raw::open(ui.env, ui.activity)?.read_string(APPS)?,
    ))
}

/// Existing choices or ownership mean grant setup is a repair, not a fresh manual enable.
fn has_existing_state(ui: &mut Ui) -> Result<bool> {
    for key in [
        MANUAL,
        ON_FOCUS,
        ON_LIMIT,
        APPLIED,
        SUPPRESSED,
        LIMIT_OVERRIDE,
        APP_FG,
    ] {
        if bool_raw(ui, key)? {
            return Ok(true);
        }
    }
    has_marked(ui)
}

fn restoration_pending(env: &mut JNIEnv, context: &Obj) -> Result<bool> {
    let current = read_screen(env, context)?;
    let active = focus_active(env, context)?;
    let t = Triggers::read(&mut Raw::open(env, context)?)?;
    Ok(t.plan(active, current) == RESTORE)
}

fn restoration_pending_without_access(ui: &mut Ui) -> Result<bool> {
    Ok(!granted(ui.env, ui.activity)? && restoration_pending(ui.env, ui.activity)?)
}

/// The grant has just arrived. A fresh setup turns "Now" on, since that was the intent;
/// a repair, or a grant for an app mark, only reconciles. Returns whether it turned on.
fn finish_grant(ui: &mut Ui, turn_on_if_fresh: bool) -> Result<bool> {
    let fresh =
        turn_on_if_fresh && !has_existing_state(ui)? && !restoration_pending(ui.env, ui.activity)?;
    if fresh {
        set_manual(ui, true)?
    } else {
        reconcile(ui)?
    }
    Ok(fresh)
}

/// "Open anyway" past a limit: grey until Parem is left and returned to.
pub(super) fn on_limit_override(ui: &mut Ui) -> Result {
    if !bool_raw(ui, ON_LIMIT)? {
        return Ok(());
    }
    write(
        ui,
        &[
            (LIMIT_OVERRIDE, Some(Value::Boolean(true))),
            (LEFT_SINCE_OVERRIDE, Some(Value::Boolean(false))),
        ],
        true,
    )?;
    reconcile(ui)
}

pub(super) fn row(ui: &mut Ui) -> (String, bool) {
    let granted = granted(ui.env, ui.activity);
    let granted = super::or_clear(ui.env, granted, false);
    let flags = (|| -> Result<_> {
        Ok((
            bool_raw(ui, MANUAL)?,
            bool_raw(ui, ON_FOCUS)?,
            bool_raw(ui, ON_LIMIT)?,
        ))
    })();
    let (manual, on_focus, on_limit) = super::or_clear(ui.env, flags, Default::default());
    let state = wellbeing::grayscale_row(granted, manual, on_focus, on_limit);
    let key = match state {
        4 => "grayscale_set_up",
        1 => "on",
        3 => "grayscale_automatic",
        _ => "off",
    };
    (ui.s(key), state == 4)
}

// ---- Lifecycle ----

/// onResume of the activity and of Home: colour comes back from a marked app (also
/// after a translucent app, which only pauses Parem), expired focus is cleaned up and
/// a crash or missed trigger heals.
pub(super) fn resume(ui: &mut Ui) -> Result {
    stop_watch();
    if ui.state.page == crate::Page::Home {
        focus::check_and_expire(ui)?;
    }
    set_app_foreground(ui.env, ui.activity, false)?;
    sync(ui)?;
    // The grant can land from the computer page or adb while the grant sheet is up
    poll(ui)
}

/// onStart. Not the Home page's entry: returning from the drawer mid-launch is no return.
pub(super) fn started(ui: &mut Ui) -> Result {
    if !bool_raw(ui, LIMIT_OVERRIDE)? || !bool_raw(ui, LEFT_SINCE_OVERRIDE)? {
        return Ok(());
    }
    write(
        ui,
        &[
            (LIMIT_OVERRIDE, Some(Value::Boolean(false))),
            (LEFT_SINCE_OVERRIDE, Some(Value::Boolean(false))),
        ],
        true,
    )?;
    reconcile(ui)
}

/// onStop. In prefs, not memory, so leaving survives process death.
pub(super) fn stopped(ui: &mut Ui) -> Result {
    if bool_raw(ui, LIMIT_OVERRIDE)? {
        write(
            ui,
            &[(LEFT_SINCE_OVERRIDE, Some(Value::Boolean(true)))],
            false,
        )?;
    }
    if has_marked(ui)? && app_mode_ready(ui)? {
        let since = ui.state.calm.last_pause;
        start_watch(ui, since)?;
    }
    Ok(())
}

// ---- Per-app grayscale: grey while a marked app is in front ----

fn is_marked(p: &mut impl Prefs, package: &str) -> Result<bool> {
    Ok(super::parse_set(&p.read_string(APPS)?)
        .iter()
        .any(|p| p == package))
}

fn toggle_mark(ui: &mut Ui, package: &str) -> Result {
    let mut marked = super::parse_set(&Raw::open(ui.env, ui.activity)?.read_string(APPS)?);
    match marked.iter().position(|p| p == package) {
        Some(i) => {
            marked.remove(i);
        }
        None => marked.push(package.to_owned()),
    }
    write(
        ui,
        &[(APPS, Some(Value::String(super::serialize_set(marked))))],
        false,
    )
}

fn usage_allowed(env: &mut JNIEnv, context: &Obj) -> Result<bool> {
    let name = env.new_string("appops")?;
    let ops = env
        .call_method(
            context,
            "getSystemService",
            "(Ljava/lang/String;)Ljava/lang/Object;",
            &[(&name).into()],
        )?
        .l()?;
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

/// The grant, usage access to see app switches, and Parem as home so pressing Home
/// resets it. Nothing sets APP_FG while this is false, so there is nothing to undo.
fn app_mode_ready(ui: &mut Ui) -> Result<bool> {
    Ok(granted(ui.env, ui.activity)? && ui.usage_granted() && ui.is_default_home())
}

/// apply, not commit: this runs on the launch tap. APPLIED, which guards the screen
/// write, is still committed first, and a lost value is reset by the next home resume.
fn set_app_foreground(env: &mut JNIEnv, context: &Obj, on: bool) -> Result {
    let mut raw = Raw::open(env, context)?;
    if raw.read_bool(APP_FG, false)? != on {
        raw.write(&[(APP_FG, Some(Value::Boolean(on)))], false)?;
    }
    reconcile_env(env, context)
}

/// Grey before the app draws, so there is no colour flash.
pub(super) fn app_started(ui: &mut Ui, package: &str) -> Result {
    if is_marked(&mut Raw::open(ui.env, ui.activity)?, package)? && app_mode_ready(ui)? {
        set_app_foreground(ui.env, ui.activity, true)?;
        sync(ui)?;
    }
    Ok(())
}

pub(super) fn app_label(ui: &mut Ui, package: &str) -> String {
    let marked = Raw::open(ui.env, ui.activity).and_then(|mut raw| is_marked(&mut raw, package));
    let ready = app_mode_ready(ui);
    let key = if super::or_clear(ui.env, marked, false) {
        "on"
    } else if super::or_clear(ui.env, ready, false) {
        "off"
    } else {
        "grayscale_set_up"
    };
    ui.s(key)
}

fn stop_watch() {
    *WATCH.lock().unwrap_or_else(|e| e.into_inner()) = 0;
}

/// Follows app switches that skip Parem (recents, notifications) from `since`, the
/// launcher's last pause: the next app resumes before Parem stops.
fn start_watch(ui: &mut Ui, since: i64) -> Result {
    let serial = WATCH_SERIAL.fetch_add(1, Ordering::Relaxed) + 1;
    *WATCH.lock().unwrap_or_else(|e| e.into_inner()) = serial;
    let vm = ui.env.get_java_vm()?;
    let context = ui
        .env
        .call_method(
            ui.activity,
            "getApplicationContext",
            "()Landroid/content/Context;",
            &[],
        )?
        .l()?;
    let context = ui.env.new_global_ref(context)?;
    std::thread::Builder::new()
        .name("grayscale-watch".into())
        .spawn(move || {
            let Ok(mut env) = vm.attach_current_thread() else {
                return;
            };
            let mut since = since;
            let mut launchable = HashMap::new();
            while *WATCH.lock().unwrap_or_else(|e| e.into_inner()) == serial {
                let tick = env.with_local_frame(64, |env| {
                    watch_tick(env, context.as_obj(), serial, &mut since, &mut launchable)
                });
                match tick {
                    Ok(true) => std::thread::sleep(Duration::from_secs(1)),
                    Ok(false) => break,
                    Err(e) => {
                        crate::bridge::report(&mut env, "grayscale watch", Some(&e));
                        std::thread::sleep(Duration::from_secs(1));
                    }
                }
            }
        })
        .map_err(|_| jni::errors::Error::NullPtr("grayscale watch thread"))?;
    Ok(())
}

/// One second of the watch. False when the watch ends.
fn watch_tick(
    env: &mut JNIEnv,
    context: &Obj,
    serial: u64,
    since: &mut i64,
    launchable: &mut HashMap<String, bool>,
) -> Result<bool> {
    let power = service(env, context, "power")?;
    // While the screen is off only the clock is checked
    if !env.call_method(&power, "isInteractive", "()Z", &[])?.z()? {
        return Ok(true);
    }
    if !usage_allowed(env, context)? {
        // Lost access: fall back to colour, never stay grey blind
        let mut watch = WATCH.lock().unwrap_or_else(|e| e.into_inner());
        if *watch == serial {
            *watch = 0;
            set_app_foreground(env, context, false)?;
        }
        return Ok(false);
    }
    let usage = service(env, context, "usagestats")?;
    let events = env
        .call_method(
            &usage,
            "queryEvents",
            "(JJ)Landroid/app/usage/UsageEvents;",
            &[(*since).into(), crate::now_ms().into()],
        )?
        .l()?;
    let own = env
        .call_method(context, "getPackageName", "()Ljava/lang/String;", &[])?
        .l()?;
    let own = crate::bridge::to_string(env, &own)?;
    let event = env.new_object("android/app/usage/UsageEvents$Event", "()V", &[])?;
    let pm = env
        .call_method(
            context,
            "getPackageManager",
            "()Landroid/content/pm/PackageManager;",
            &[],
        )?
        .l()?;
    let mut front = None;
    while !events.is_null() && env.call_method(&events, "hasNextEvent", "()Z", &[])?.z()? {
        env.call_method(
            &events,
            "getNextEvent",
            "(Landroid/app/usage/UsageEvents$Event;)Z",
            &[(&event).into()],
        )?;
        *since = env.call_method(&event, "getTimeStamp", "()J", &[])?.j()?;
        // ACTIVITY_RESUMED. Parem's own resume would read as an unmarked app, and apps
        // without a launcher entry (permission dialogs, recents) would flash colour
        if env.call_method(&event, "getEventType", "()I", &[])?.i()? != 1 {
            continue;
        }
        let name = env
            .call_method(&event, "getPackageName", "()Ljava/lang/String;", &[])?
            .l()?;
        let package = crate::bridge::to_string(env, &name)?;
        env.delete_local_ref(name)?;
        if package == own {
            continue;
        }
        let entry = match launchable.get(&package) {
            Some(&known) => known,
            None => {
                let p = env.new_string(&package)?;
                let intent = env
                    .call_method(
                        &pm,
                        "getLaunchIntentForPackage",
                        "(Ljava/lang/String;)Landroid/content/Intent;",
                        &[(&p).into()],
                    )?
                    .l()?;
                let known = !intent.is_null();
                env.delete_local_ref(intent)?;
                env.delete_local_ref(p)?;
                launchable.insert(package.clone(), known);
                known
            }
        };
        if entry {
            front = Some(package);
        }
    }
    let marked = match &front {
        Some(package) => Some(is_marked(&mut Raw::open(env, context)?, package)?),
        None => None,
    };
    // Once Home has stopped the watch, a tick still running must not turn grey back on
    let watch = WATCH.lock().unwrap_or_else(|e| e.into_inner());
    if *watch != serial {
        return Ok(false);
    }
    if let Some(marked) = marked
        && marked != Raw::open(env, context)?.read_bool(APP_FG, false)?
    {
        set_app_foreground(env, context, marked)?;
    }
    Ok(true)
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

// ---- Sheets ----

/// The settings row: the grant sheet while the permission is missing, the toggles once
/// it is there.
pub(super) fn sheet(ui: &mut Ui) -> Result {
    if granted(ui.env, ui.activity)? {
        toggles(ui, false)
    } else if restoration_pending_without_access(ui)? {
        restore_warning(ui, false)
    } else {
        let recovery = has_existing_state(ui)?;
        grant(ui, recovery)
    }
}

/// The app menu's row. Marking walks through what the feature needs, one step per
/// tap: the grant, usage access, Parem as home. Unmarking never asks.
pub(super) fn toggle_app(ui: &mut Ui, package: &str) -> Result {
    if is_marked(&mut Raw::open(ui.env, ui.activity)?, package)? {
        return toggle_mark(ui, package);
    }
    if !granted(ui.env, ui.activity)? {
        // A repair: the grant is for this app's mark, never a request for full-time grey
        return grant(ui, true);
    }
    if !ui.usage_granted() {
        let message = ui.s("grayscale_app_needs_usage");
        let agree = ui.s("agree");
        return needs(ui, message, agree, super::open_usage_settings);
    }
    if !ui.is_default_home() {
        let message = ui.s("grayscale_app_needs_default");
        let set = ui.s("set_as_default_launcher");
        return needs(ui, message, set, |ui| ui.set_default_home());
    }
    toggle_mark(ui, package)
}

fn needs(ui: &mut Ui, message: String, action: String, go: fn(&mut Ui) -> Result) -> Result {
    let title = ui.s("grayscale");
    let later = ui.s("not_now");
    ui.sheet(|ui, sheet| {
        sheet.title(ui, &title)?;
        sheet.message(ui, &message)?;
        sheet.row(ui, Row::new(&action), go)?;
        sheet.row(ui, Row::new(&later).dimmed(), |_| Ok(()))?;
        Ok(())
    })
}

fn toggles(ui: &mut Ui, over_parent: bool) -> Result {
    let title = ui.s("grayscale");
    let hint = ui.s("grayscale_toggles_hint");
    let rows = [
        ("grayscale_now", MANUAL),
        ("grayscale_during_focus", ON_FOCUS),
        ("grayscale_after_limit", ON_LIMIT),
    ];
    let mut labels = Vec::new();
    for (text, key) in rows {
        labels.push((ui.s(text), key, bool_raw(ui, key)?));
    }
    super::open_sheet(ui, over_parent, |ui, sheet| {
        sheet.title(ui, &title)?;
        for (i, (text, key, on)) in labels.iter().enumerate() {
            let id = ID_GRAY_TOGGLE + i as i32;
            let key = *key;
            let row = sheet.row(ui, Row::new(text).checked(*on).keep_open(), move |ui| {
                let on = is_checked(ui, id)?;
                match key {
                    MANUAL => {
                        set_manual(ui, on)?;
                        if !on && restoration_pending_without_access(ui)? {
                            restore_warning(ui, true)?;
                        }
                        Ok(())
                    }
                    _ => {
                        write(ui, &[(key, Some(Value::Boolean(on)))], true)?;
                        reconcile(ui)
                    }
                }
            })?;
            ui.set_id(&row, id)?;
        }
        sheet.message(ui, &hint)?;
        Ok(())
    })
}

fn restore_warning(ui: &mut Ui, over_parent: bool) -> Result {
    let title = ui.s("grayscale");
    let message = ui.s("grayscale_restore_pending");
    let restore = ui.s("grayscale_restore_access");
    let settings = ui.s("grayscale_android_settings");
    let later = ui.s("not_now");
    super::open_sheet(ui, over_parent, |ui, sheet| {
        sheet.title(ui, &title)?;
        sheet.message(ui, &message)?;
        sheet.row(ui, Row::new(&restore), |ui| grant(ui, true))?;
        sheet.row(ui, Row::new(&settings), |ui| {
            super::open_settings_screen(
                ui,
                "android.settings.ACCESSIBILITY_SETTINGS",
                "grayscale_settings_unavailable",
            )
        })?;
        sheet.row(ui, Row::new(&later).dimmed(), |_| Ok(()))?;
        Ok(())
    })
}

/// Steps text and button label for the on-phone wireless grant. Full build only
/// (ChannelFeatures.pairingPrompt); the Play build, which this is, has none.
fn pairing_prompt() -> Option<(String, String)> {
    None
}

fn copy(ui: &mut Ui, text: &str) -> Result {
    let label = ui.s("app_name");
    let env = &mut *ui.env;
    let name = env.new_string("clipboard")?;
    let clipboard = env
        .call_method(
            ui.activity,
            "getSystemService",
            "(Ljava/lang/String;)Ljava/lang/Object;",
            &[(&name).into()],
        )?
        .l()?;
    let (label, text) = (env.new_string(label)?, env.new_string(text)?);
    let clip = env
        .call_static_method(
            "android/content/ClipData",
            "newPlainText",
            "(Ljava/lang/CharSequence;Ljava/lang/CharSequence;)Landroid/content/ClipData;",
            &[(&label).into(), (&text).into()],
        )?
        .l()?;
    env.call_method(
        &clipboard,
        "setPrimaryClip",
        "(Landroid/content/ClipData;)V",
        &[(&clip).into()],
    )?;
    let copied = ui.s("copied");
    ui.toast(&copied)
}

fn share(ui: &mut Ui, text: &str) -> Result {
    let env = &mut *ui.env;
    let action = env.new_string("android.intent.action.SEND")?;
    let intent = env.new_object(
        "android/content/Intent",
        "(Ljava/lang/String;)V",
        &[(&action).into()],
    )?;
    let mime = env.new_string("text/plain")?;
    env.call_method(
        &intent,
        "setType",
        "(Ljava/lang/String;)Landroid/content/Intent;",
        &[(&mime).into()],
    )?;
    let (key, value) = (
        env.new_string("android.intent.extra.TEXT")?,
        env.new_string(text)?,
    );
    env.call_method(
        &intent,
        "putExtra",
        "(Ljava/lang/String;Ljava/lang/String;)Landroid/content/Intent;",
        &[(&key).into(), (&value).into()],
    )?;
    let none = Obj::null();
    let chooser = env
        .call_static_method(
            "android/content/Intent",
            "createChooser",
            "(Landroid/content/Intent;Ljava/lang/CharSequence;)Landroid/content/Intent;",
            &[(&intent).into(), (&none).into()],
        )?
        .l()?;
    ui.start_intent(&chooser)
}

/// The one-time grant. Polls while shown and resumed: the computer page and the adb
/// command land with Parem in front, so resume alone would miss them.
fn grant(ui: &mut Ui, recovery: bool) -> Result {
    let package = {
        let p = ui
            .env
            .call_method(ui.activity, "getPackageName", "()Ljava/lang/String;", &[])?
            .l()?;
        crate::bridge::to_string(ui.env, &p)?
    };
    let base = ui.s("grayscale_grant_url");
    let short_url = if package == RELEASE_PACKAGE {
        base
    } else {
        format!("{base}?pkg={package}")
    };
    let link = format!("https://{short_url}");
    let command = format!("adb shell pm grant {package} android.permission.WRITE_SECURE_SETTINGS");
    let title = ui.s("grayscale_grant_title");
    let body = ui.s("grayscale_grant_body");
    let computer = ui.s("grayscale_grant_computer");
    let share_text = ui.s("grayscale_share_link");
    let copy_link = ui.s("grayscale_copy_link");
    let copy_command = ui.s("grayscale_copy_command");
    let again = ui.s("grayscale_check_again");
    ui.state.calm.serial += 1;
    let serial = ui.state.calm.serial;
    ui.sheet(|ui, sheet| {
        sheet.title(ui, &title)?;
        sheet.message(ui, &body)?;
        if let Some((steps, _action)) = pairing_prompt() {
            // Full build: the steps and a bold action row that starts pairing.
            sheet.message(ui, &steps)?;
        }
        let column = ui.column()?;
        let intro = line(ui, &computer, false)?;
        ui.pad(&intro, 24, 16, 24, 8)?;
        ui.add(&column, &intro, crate::MATCH, crate::WRAP)?;
        let url = line(ui, &short_url, false)?;
        ui.set_id(&url, ID_GRAY_URL)?;
        let mono = ui
            .env
            .get_static_field(
                "android/graphics/Typeface",
                "MONOSPACE",
                "Landroid/graphics/Typeface;",
            )?
            .l()?;
        ui.env.call_method(
            &url,
            "setTypeface",
            "(Landroid/graphics/Typeface;)V",
            &[(&mono).into()],
        )?;
        super::call_bool(ui, &url, "setTextIsSelectable", true)?;
        ui.pad(&url, 24, 4, 24, 8)?;
        ui.add(&column, &url, crate::MATCH, crate::WRAP)?;
        sheet.view(ui, &column)?;
        let l = link.clone();
        sheet.row(ui, Row::new(&share_text).keep_open(), move |ui| {
            share(ui, &l)
        })?;
        sheet.row(ui, Row::new(&copy_link).keep_open(), move |ui| {
            copy(ui, &link)
        })?;
        sheet.row(ui, Row::new(&copy_command).keep_open(), move |ui| {
            copy(ui, &command)
        })?;
        sheet.row(ui, Row::new(&again).dimmed().keep_open(), move |ui| {
            if granted(ui.env, ui.activity)? {
                poll(ui)
            } else {
                let text = ui.s("grayscale_not_granted");
                ui.toast(&text)
            }
        })?;
        sheet.on_dismiss(move |ui| {
            if ui.state.calm.grant.is_some_and(|g| g.sheet == serial) {
                ui.state.calm.grant = None;
            }
            Ok(())
        });
        Ok(())
    })?;
    ui.state.calm.grant = Some(super::Grant {
        sheet: serial,
        tick: serial,
        recovery,
    });
    poll(ui)
}

/// Checks the grant now and, while it is missing and Parem is in front, again in 2 s.
fn poll(ui: &mut Ui) -> Result {
    let Some(mut g) = ui.state.calm.grant else {
        return Ok(());
    };
    ui.state.calm.serial += 1;
    g.tick = ui.state.calm.serial;
    ui.state.calm.grant = Some(g);
    if !granted(ui.env, ui.activity)? {
        if ui.state.resumed {
            let tick = g.tick;
            ui.after(POLL_MS, move |ui| {
                if ui.state.calm.grant.is_some_and(|g| g.tick == tick) {
                    poll(ui)?;
                }
                Ok(())
            })?;
        }
        return Ok(());
    }
    let recovery = g.recovery;
    ui.state.calm.grant = None;
    ui.dismiss()?;
    if finish_grant(ui, !recovery)? {
        let text = ui.s("grayscale_ready");
        ui.toast(&text)?;
    }
    toggles(ui, false)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn focus_end_fires_a_second_after_the_end() {
        let (wall, elapsed) = (1_700_000_000_000, 50_000_000);
        let end = wall + 25 * 60_000;
        let scheduled = focus_end_target(end, wall, elapsed);
        assert_eq!(scheduled, elapsed + 25 * 60_000 + 1_000);
        assert_eq!(
            focus_end_target(wall - 5_000, wall, elapsed),
            elapsed + 1_000
        );
        assert!(same_focus_end_target(
            Some(scheduled),
            focus_end_target(end, wall + 90_000, elapsed + 90_004)
        ));
        assert!(!same_focus_end_target(None, scheduled));
        assert!(!same_focus_end_target(
            Some(scheduled),
            focus_end_target(end + 60_000, wall, elapsed)
        ));
        assert!(!same_focus_end_target(
            Some(scheduled),
            focus_end_target(end, wall + 60_000, elapsed)
        ));
        assert!(same_focus_end_target(Some(scheduled), scheduled + 99));
        assert!(!same_focus_end_target(Some(scheduled), scheduled + 100));
        assert!(!same_focus_end_target(Some(scheduled), scheduled - 100));
    }

    fn triggers(manual: bool, applied: bool, suppressed: bool) -> Triggers {
        Triggers {
            manual,
            on_focus: false,
            on_limit: false,
            limit_override: false,
            app: false,
            applied,
            suppressed,
        }
    }

    #[test]
    fn plan_never_writes_when_idle_and_only_undoes_its_own_grey() {
        let off = Screen {
            enabled: false,
            mode: MODE_UNSET,
        };
        let grey = Screen {
            enabled: true,
            mode: MONOCHROMACY,
        };
        assert_eq!(triggers(false, false, false).plan(false, grey), 4);
        assert_eq!(
            triggers(true, false, false).plan(false, off),
            APPLY_AND_SAVE
        );
        assert_eq!(triggers(false, true, false).plan(false, grey), RESTORE);
        assert_eq!(triggers(true, true, false).plan(false, off), USER_OVERRIDE);
        assert_eq!(
            triggers(false, false, true).plan(false, off),
            CLEAR_SUPPRESSION
        );
        let mut focus = triggers(false, false, false);
        focus.on_focus = true;
        assert_eq!(focus.plan(true, off), APPLY_AND_SAVE);
        assert_eq!(focus.plan(false, off), 4);
    }
}
