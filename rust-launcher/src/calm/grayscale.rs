//! System grayscale through the Secure-settings daltonizer (helper/GrayscaleController,
//! GrayscalePolicy, ui/GrayscaleSheet). Needs WRITE_SECURE_SETTINGS, which only adb can
//! grant. [reconcile] is the only writer and is idempotent: launcher start, every resume,
//! each trigger change, the focus-end job and the app watch all call it, so a crash or a
//! missed callback heals on the next Home press. Parem only undoes what it did itself.
use super::{ID_GRAY_TOGGLE, ID_GRAY_URL, Prefs, Raw, caught, focus, is_checked, line};
use crate::{
    Obj, Result, Ui,
    network::{self, Job},
    policy,
    prefs::Value,
    sheet::Row,
    wellbeing,
};
use jni::JNIEnv;
use std::sync::Mutex;

mod watch;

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
/// How long Parem has to stay in front before that counts as a return to it.
const RETURN_MS: i64 = 1_000;
const RELEASE_PACKAGE: &str = "com.parem.launcher";

/// Two planners must never act on the same reads: both would RESTORE, or one would
/// read the other's restored colour as a user override.
static RECONCILE: Mutex<()> = Mutex::new(());
/// Elapsed-clock target of the pending focus-end job, so the reconciles of one resume
/// do not replace an identical job. In memory: after process death the next reconcile
/// enqueues again.
static FOCUS_END: Mutex<Option<i64>> = Mutex::new(None);
#[derive(Clone, Copy, Debug, PartialEq)]
struct Screen {
    enabled: bool,
    mode: i32,
}
impl Screen {
    fn grey(self) -> bool {
        self.enabled && self.mode == MONOCHROMACY
    }
    /// Switching grey off in Android leaves its mode behind.
    fn leftover(self) -> bool {
        !self.enabled && self.mode == MONOCHROMACY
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
        let on_limit = p.read_bool(ON_LIMIT, false)?;
        Ok(Self {
            manual: p.read_bool(MANUAL, false)?,
            on_focus: p.read_bool(ON_FOCUS, false)?,
            on_limit,
            limit_override: on_limit && p.read_bool(LIMIT_OVERRIDE, false)?,
            app: p.read_bool(APP_FG, false)?,
            applied: p.read_bool(APPLIED, false)?,
            suppressed: p.read_bool(SUPPRESSED, false)?,
        })
    }
    // Onboarding reads these three switches from the activity. Screen
    // ownership, app marks, import and export all read the live file.
    fn sync_choices(&self, ui: &mut Ui) {
        for (key, value) in [
            (MANUAL, self.manual),
            (ON_FOCUS, self.on_focus),
            (ON_LIMIT, self.on_limit),
        ] {
            if ui.boolean(key, false) != value {
                ui.state
                    .prefs
                    .values
                    .insert(key.to_owned(), Value::Boolean(value));
            }
        }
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
    /// The user brought colour back in Android. "Now" ends with that. Back off
    /// only while another trigger still wants grey, or the next one is skipped.
    fn overridden(&mut self, focus_active: bool) -> bool {
        self.manual = false;
        self.suppressed = self.desired(focus_active);
        self.suppressed
    }
    fn needs_screen(&self, focus_active: bool) -> bool {
        self.desired(focus_active) || self.applied || self.suppressed
    }
    fn plan(&self, focus_active: bool, current: Screen) -> i32 {
        policy::grayscale(
            self.desired(focus_active),
            self.applied,
            self.suppressed,
            current.grey(),
        )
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

fn secure_put(env: &mut JNIEnv, cr: &Obj, name: &str, value: i32) -> Result<bool> {
    let name = env.new_string(name)?;
    env.call_static_method(
        "android/provider/Settings$Secure",
        "putInt",
        "(Landroid/content/ContentResolver;Ljava/lang/String;I)Z",
        &[cr.into(), (&name).into(), value.into()],
    )?
    .z()
}

fn read_screen(env: &mut JNIEnv, context: &Obj) -> Result<Screen> {
    let cr = resolver(env, context)?;
    Ok(Screen {
        enabled: secure_get(env, &cr, SECURE_ENABLED, 0)? == 1,
        mode: secure_get(env, &cr, SECURE_MODE, MODE_UNSET)?,
    })
}

/// Set the mode before enabling and disable before restoring the old mode.
/// A provider can refuse either write without throwing.
fn write_ordered(state: Screen, mut put: impl FnMut(&str, i32) -> Result<bool>) -> Result<bool> {
    if state.enabled {
        Ok(put(SECURE_MODE, state.mode)? && put(SECURE_ENABLED, 1)?)
    } else {
        Ok(put(SECURE_ENABLED, 0)? && put(SECURE_MODE, state.mode)?)
    }
}

fn write_screen(env: &mut JNIEnv, context: &Obj, state: Screen) -> Result<bool> {
    let cr = resolver(env, context)?;
    let result = write_ordered(state, |key, value| secure_put(env, &cr, key, value));
    Ok(caught(env, result)?.unwrap_or(false))
}

fn clear_applied() -> [(&'static str, Option<Value>); 3] {
    [
        (APPLIED, Some(Value::Boolean(false))),
        (PREV_ENABLED, None),
        (PREV_MODE, None),
    ]
}

/// The colour correction mode Android had before Parem's grey.
fn saved_mode(raw: &mut Raw) -> Result<i32> {
    Ok(match raw.read_int(PREV_MODE, MODE_UNSET)? {
        MODE_UNSET => DEFAULT_MODE,
        mode => mode,
    })
}

fn focus_active(env: &mut JNIEnv, context: &Obj) -> Result<bool> {
    let f = focus::Focus::read(&mut Raw::open(env, context)?)?;
    f.active(env)
}

/// Read the live file once under the planner lock. The app watch, a return
/// to Home and an app launch can each change APP_FG before planning.
fn reconcile_locked(
    env: &mut JNIEnv,
    context: &Obj,
    foreground: Option<bool>,
) -> Result<(Triggers, bool)> {
    let mut raw = Raw::open(env, context)?;
    let mut t = Triggers::read(&mut raw)?;
    if let Some(on) = foreground
        && t.app != on
    {
        // APPLIED still commits before changing the screen. A lost APP_FG
        // write is reset by the next Home resume.
        raw.write(&[(APP_FG, Some(Value::Boolean(on)))], false)?;
        t.app = on;
    }
    let active = t.on_focus && focus::Focus::read(&mut raw)?.active(raw.env)?;
    // When no trigger or restoration is due, skip two secure settings
    // provider calls on every resume. Never skip a pending restoration.
    if !t.needs_screen(active) {
        return Ok((t, false));
    }
    let current = read_screen(raw.env, context)?;
    let action = t.plan(active, current);
    match action {
        APPLY_AND_SAVE => {
            if !granted(raw.env, context)? {
                return Ok((t, false));
            }
            // APPLIED before the write: a crash in between then reads as a user
            // override (colour stays), never as grey nobody owns
            raw.write(
                &[
                    (PREV_ENABLED, Some(Value::Boolean(current.enabled))),
                    (PREV_MODE, Some(Value::Int(current.mode))),
                    (APPLIED, Some(Value::Boolean(true))),
                ],
                true,
            )?;
            if !write_screen(
                raw.env,
                context,
                Screen {
                    enabled: true,
                    mode: MONOCHROMACY,
                },
            )? {
                // A failed application must not claim the screen
                raw.write(&clear_applied(), true)?;
                return Ok((t, false));
            }
        }
        RESTORE => {
            let enabled = raw.read_bool(PREV_ENABLED, false)?;
            let mode = saved_mode(&mut raw)?;
            // Keep the saved state when this fails: it can be retried once access returns
            if !write_screen(raw.env, context, Screen { enabled, mode })? {
                return Ok((t, false));
            }
            raw.write(&clear_applied(), true)?;
        }
        USER_OVERRIDE => {
            let suppressed = t.overridden(active);
            if current.leftover() {
                // Or the user's own correction turns grey the next time it is switched on
                let own = Screen {
                    enabled: false,
                    mode: saved_mode(&mut raw)?,
                };
                write_screen(raw.env, context, own)?;
            }
            let mut edits = clear_applied().to_vec();
            edits.push((MANUAL, Some(Value::Boolean(false))));
            edits.push((SUPPRESSED, Some(Value::Boolean(suppressed))));
            raw.write(&edits, true)?;
        }
        CLEAR_SUPPRESSION => raw.write(&[(SUPPRESSED, Some(Value::Boolean(false)))], true)?,
        _ => {}
    }
    let needed = active && raw.read_bool(APPLIED, false)?;
    Ok((t, needed))
}

/// Also returns the milliseconds until Focus ends if this scheduled a job for it.
fn reconcile_env(
    env: &mut JNIEnv,
    context: &Obj,
    foreground: Option<bool>,
) -> Result<(Triggers, Option<i64>)> {
    let (t, needed) = {
        let _lock = RECONCILE.lock().unwrap_or_else(|e| e.into_inner());
        reconcile_locked(env, context, foreground)?
    };
    // Outside the lock, so scheduling never holds up the next plan
    let focus_end = if needed {
        schedule_focus_end(env, context)?
    } else {
        None
    };
    Ok((t, focus_end))
}

/// On the main thread: reconcile, then bring the Ui snapshot up to date with what
/// this and the other writers stored.
fn reconcile_ui(ui: &mut Ui, foreground: Option<bool>) -> Result<Triggers> {
    let (t, focus_end) = reconcile_env(ui.env, ui.activity, foreground)?;
    t.sync_choices(ui);
    if let Some(delay) = focus_end {
        // Android runs the job up to minutes late. As the Home app Parem stays alive
        // and can be on time itself. The job remains for a process that died.
        ui.persistent(|ui| ui.after(delay, reconcile))?;
    }
    Ok(t)
}

pub(super) fn reconcile(ui: &mut Ui) -> Result {
    reconcile_ui(ui, None).map(|_| ())
}

fn write(ui: &mut Ui, edits: &[(&str, Option<Value>)], commit: bool) -> Result {
    Raw::open(ui.env, ui.activity)?.write(edits, commit)?;
    for (key, value) in edits {
        if let Some(value) = value {
            ui.state
                .prefs
                .values
                .insert((*key).to_owned(), value.clone());
        } else {
            ui.state.prefs.values.remove(*key);
        }
    }
    Ok(())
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

/// The delay of a newly scheduled job. None if there is no end or its job is waiting.
fn schedule_focus_end(env: &mut JNIEnv, context: &Obj) -> Result<Option<i64>> {
    let f = focus::Focus::read(&mut Raw::open(env, context)?)?;
    let end = match focus::label_env(env, f)? {
        Some(focus::Label::Timed(_)) => {
            let end = Raw::open(env, context)?.read_long("FOCUS_MODE_END_TIME", -1)?;
            if end <= 0 {
                return Ok(None);
            }
            end
        }
        Some(focus::Label::ScheduledUntil(epoch)) => epoch,
        _ => return Ok(None),
    };
    let elapsed = super::elapsed(env)?;
    let target = focus_end_target(end, crate::now_ms(), elapsed);
    let mut scheduled = FOCUS_END.lock().unwrap_or_else(|e| e.into_inner());
    if same_focus_end_target(*scheduled, target) {
        return Ok(None);
    }
    // Replaces any pending run, so re-enabling focus never leaves two
    network::schedule_once(env, context, Job::FocusEnd, target - elapsed)?;
    *scheduled = Some(target);
    Ok(Some(target - elapsed))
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
    reconcile_env(env, context, None).map(|_| ())
}

// ---- Choices ----

/// "Now" is an explicit choice inside Parem, so it also lifts a user override.
fn manual(env: &mut JNIEnv, context: &Obj, on: bool) -> Result {
    Raw::open(env, context)?.write(
        &[
            (MANUAL, Some(Value::Boolean(on))),
            (SUPPRESSED, Some(Value::Boolean(false))),
        ],
        true,
    )
}

fn set_manual(ui: &mut Ui, on: bool) -> Result {
    manual(ui.env, ui.activity, on)?;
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
    // Opening the shade does not pause Parem: colour may be back without it knowing
    reconcile(ui)?;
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
fn has_existing_state(env: &mut JNIEnv, context: &Obj) -> Result<bool> {
    let mut prefs = Raw::open(env, context)?;
    for key in [
        MANUAL,
        ON_FOCUS,
        ON_LIMIT,
        APPLIED,
        SUPPRESSED,
        LIMIT_OVERRIDE,
        APP_FG,
    ] {
        if prefs.read_bool(key, false)? {
            return Ok(true);
        }
    }
    Ok(!super::blank(&prefs.read_string(APPS)?))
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
fn finish_env(env: &mut JNIEnv, context: &Obj, turn_on_if_fresh: bool) -> Result<bool> {
    // The settings poll and the Full notification worker can observe a grant
    // concurrently. Decide once, under the same lock as the screen update.
    let (fresh, needed) = {
        let _lock = RECONCILE.lock().unwrap_or_else(|e| e.into_inner());
        let fresh = turn_on_if_fresh
            && !has_existing_state(env, context)?
            && !restoration_pending(env, context)?;
        if fresh {
            manual(env, context, true)?;
        }
        (fresh, reconcile_locked(env, context, None)?.1)
    };
    if needed {
        schedule_focus_end(env, context)?;
    }
    Ok(fresh)
}

#[cfg(feature = "full")]
pub(crate) fn paired(env: &mut JNIEnv, context: &Obj, turn_on: bool) -> Result<Option<bool>> {
    if !granted(env, context)? {
        return Ok(None);
    }
    finish_env(env, context, turn_on).map(Some)
}

fn finish_grant(ui: &mut Ui, turn_on_if_fresh: bool) -> Result<bool> {
    let fresh = finish_env(ui.env, ui.activity, turn_on_if_fresh)?;
    Triggers::read(&mut Raw::open(ui.env, ui.activity)?)?.sync_choices(ui);
    Ok(fresh)
}

/// "Open anyway" past a limit: grey until Parem is left and returned to. Only as the
/// Home app, where every way out of the app leads back here.
pub(super) fn on_limit_override(ui: &mut Ui) -> Result {
    if !bool_raw(ui, ON_LIMIT)? || !ui.is_default_home() {
        return Ok(());
    }
    // As in `quick`: an override from the shade is about what was grey before
    reconcile(ui)?;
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
        if !granted {
            return Ok((false, false, false));
        }
        let mut raw = Raw::open(ui.env, ui.activity)?;
        Ok((
            raw.read_bool(MANUAL, false)?,
            raw.read_bool(ON_FOCUS, false)?,
            raw.read_bool(ON_LIMIT, false)?,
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
    watch::stop(ui.env);
    if ui.state.page == crate::Page::Home {
        focus::check_and_expire(ui)?;
    }
    if reconcile_ui(ui, Some(false))?.limit_override {
        // A translucent app or a very short visit only pauses Parem, so `started` does
        // not see this return. A launch can bring Parem back for a moment as well.
        let paused = ui.state.calm.last_pause;
        ui.persistent(|ui| {
            ui.after(RETURN_MS, move |ui| {
                if ui.state.resumed && ui.state.calm.last_pause == paused {
                    end_limit(ui)
                } else {
                    Ok(())
                }
            })
        })?;
    }
    // Back from the access that setting up an app asked for: carry on with that app
    if let Some((package, met)) = ui.state.calm.setup.take()
        && met(ui)
    {
        return set_up_app(ui, &package);
    }
    // The grant can land from the computer page or adb while the grant sheet is up
    poll(ui)
}

fn end_limit(ui: &mut Ui) -> Result {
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

/// onStart. Not the Home page's entry: returning from the drawer mid-launch is no return.
pub(super) fn started(ui: &mut Ui) -> Result {
    let mut raw = Raw::open(ui.env, ui.activity)?;
    if !raw.read_bool(LIMIT_OVERRIDE, false)? || !raw.read_bool(LEFT_SINCE_OVERRIDE, false)? {
        return Ok(());
    }
    end_limit(ui)
}

/// onStop. In prefs, not memory, so leaving survives process death.
pub(super) fn stopped(ui: &mut Ui) -> Result {
    let over = bool_raw(ui, LIMIT_OVERRIDE)?;
    if over {
        write(
            ui,
            &[(LEFT_SINCE_OVERRIDE, Some(Value::Boolean(true)))],
            false,
        )?;
    }
    let apps = has_marked(ui)? && app_mode_ready(ui)?;
    if !apps && bool_raw(ui, APP_FG)? {
        // The app just opened turned grey, and then the Home role or an access went
        set_app_foreground(ui.env, ui.activity, false)?;
    }
    let limit = over && bool_raw(ui, APPLIED)?;
    if limit && !ui.is_default_home() {
        return end_limit(ui);
    }
    if apps || limit {
        let since = ui.state.calm.last_pause;
        watch::start(ui, since, apps, limit)?;
    }
    Ok(())
}

// ---- Per-app grayscale: grey while a marked app is in front ----

fn is_marked(p: &mut impl Prefs, package: &str) -> Result<bool> {
    Ok(super::has_package(&p.read_string(APPS)?, package))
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

/// The grant, usage access to see app switches, and Parem as home so pressing Home
/// resets it. Nothing sets APP_FG while this is false.
fn app_mode_ready(ui: &mut Ui) -> Result<bool> {
    Ok(granted(ui.env, ui.activity)? && ui.usage_granted() && ui.is_default_home())
}

fn set_app_foreground(env: &mut JNIEnv, context: &Obj, on: bool) -> Result {
    reconcile_env(env, context, Some(on)).map(|_| ())
}

/// The watch gave up, so nobody is left to see the app switch or the return to Parem
/// that would bring colour back.
fn release(env: &mut JNIEnv, context: &Obj) -> Result {
    let mut raw = Raw::open(env, context)?;
    if raw.read_bool(LIMIT_OVERRIDE, false)? {
        raw.write(
            &[
                (LIMIT_OVERRIDE, Some(Value::Boolean(false))),
                (LEFT_SINCE_OVERRIDE, Some(Value::Boolean(false))),
            ],
            true,
        )?;
    }
    set_app_foreground(env, context, false)
}

/// Grey before the app draws, so there is no colour flash.
pub(super) fn app_started(ui: &mut Ui, package: &str) -> Result {
    if is_marked(&mut Raw::open(ui.env, ui.activity)?, package)? && app_mode_ready(ui)? {
        // As in `quick`: an override from the shade is about what was grey before
        reconcile(ui)?;
        reconcile_ui(ui, Some(true))?;
    }
    Ok(())
}

pub(super) fn app_label(ui: &mut Ui, package: &str) -> String {
    // A mark does nothing while a requirement is missing
    let ready = app_mode_ready(ui);
    if !super::or_clear(ui.env, ready, false) {
        return ui.s("grayscale_set_up");
    }
    let marked = Raw::open(ui.env, ui.activity).and_then(|mut raw| is_marked(&mut raw, package));
    let key = if super::or_clear(ui.env, marked, false) {
        "on"
    } else {
        "off"
    };
    ui.s(key)
}

// ---- Sheets ----

/// The settings row: the grant sheet while the permission is missing, the toggles once
/// it is there.
pub(super) fn sheet(ui: &mut Ui) -> Result {
    reconcile(ui)?;
    if granted(ui.env, ui.activity)? {
        toggles(ui, false)
    } else if restoration_pending_without_access(ui)? {
        restore_warning(ui, false)
    } else {
        let recovery = has_existing_state(ui.env, ui.activity)?;
        grant(ui, recovery, None)
    }
}

/// The app menu's row. An import or lost access can leave a mark that does nothing.
/// Offer the missing step then, and let the mark go without finishing setup.
pub(super) fn toggle_app(ui: &mut Ui, package: &str) -> Result {
    if app_mode_ready(ui)? {
        return toggle_mark(ui, package);
    }
    if !is_marked(&mut Raw::open(ui.env, ui.activity)?, package)? {
        return set_up_app(ui, package);
    }
    let title = ui.s("grayscale");
    let message = ui.s("grayscale_app_unfinished");
    let set_up = ui.s("grayscale_set_up");
    let off = ui.s("menu_off");
    ui.sheet(|ui, sheet| {
        sheet.title(ui, &title)?;
        sheet.message(ui, &message)?;
        let p = package.to_owned();
        sheet.row(ui, Row::new(&set_up), move |ui| set_up_app(ui, &p))?;
        let p = package.to_owned();
        sheet.row(ui, Row::new(&off).dimmed(), move |ui| toggle_mark(ui, &p))?;
        Ok(())
    })
}

/// Walks through what the feature needs: the grant, usage access, Parem as home. Then
/// marks the app. Each step that was granted continues here by itself.
fn set_up_app(ui: &mut Ui, package: &str) -> Result {
    if !granted(ui.env, ui.activity)? {
        // A repair: the grant is for this app's mark, never a request for full-time grey
        return grant(ui, true, Some(package.to_owned()));
    }
    if !ui.usage_granted() {
        let message = ui.s("grayscale_app_needs_usage");
        let agree = ui.s("agree");
        return needs(
            ui,
            package,
            message,
            agree,
            super::open_usage_settings,
            |ui| ui.usage_granted(),
        );
    }
    if !ui.is_default_home() {
        let message = ui.s("grayscale_app_needs_default");
        let set = ui.s("set_as_default_launcher");
        return needs(
            ui,
            package,
            message,
            set,
            |ui| ui.set_default_home(),
            |ui| ui.is_default_home(),
        );
    }
    if !is_marked(&mut Raw::open(ui.env, ui.activity)?, package)? {
        toggle_mark(ui, package)?;
    }
    let name = ui
        .app(package)
        .map_or_else(|| package.to_owned(), |app| ui.label(&app));
    let name = super::bidi(ui, &name)?;
    let text = super::fill(&ui.s("grayscale_app_ready"), &[&name]);
    ui.toast(&text)
}

/// `met` tells on the way back whether the user gave what `go` asks for.
fn needs(
    ui: &mut Ui,
    package: &str,
    message: String,
    action: String,
    go: fn(&mut Ui) -> Result,
    met: fn(&mut Ui) -> bool,
) -> Result {
    let title = ui.s("grayscale");
    let later = ui.s("not_now");
    let package = package.to_owned();
    ui.sheet(|ui, sheet| {
        sheet.title(ui, &title)?;
        sheet.message(ui, &message)?;
        sheet.row(ui, Row::new(&action), move |ui| {
            ui.state.calm.setup = Some((package.clone(), met));
            go(ui)
        })?;
        sheet.row(ui, Row::new(&later).dimmed(), |_| Ok(()))?;
        Ok(())
    })
}

fn toggles(ui: &mut Ui, over_parent: bool) -> Result {
    let title = ui.s("grayscale");
    let needs_home = (!ui.is_default_home()).then(|| ui.s("grayscale_limit_needs_default"));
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
        if let Some(text) = &needs_home {
            sheet.message(ui, text)?;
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
        sheet.row(ui, Row::new(&restore), |ui| grant(ui, true, None))?;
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

/// Keep the hosted setup page restricted to the same two IDs as web/grant/grant.js.
/// A side-by-side Cargo build cannot use that page.
fn computer_page(package: &str, host: String) -> Option<String> {
    match package {
        RELEASE_PACKAGE => Some(host),
        "com.parem.launcher.debug" => Some(format!("{host}?pkg={package}")),
        _ => None,
    }
}

/// The one-time grant. Polls while shown and resumed: the computer page and the adb
/// command land with Parem in front, so resume alone would miss them.
fn grant(ui: &mut Ui, recovery: bool, app: Option<String>) -> Result {
    if ui.state.package == "com.parem.launcher.rust.isolated" {
        let message = ui.s("grayscale_isolated");
        return ui.toast(&message);
    }
    let base = ui.s("grayscale_grant_url");
    let package = &ui.state.package;
    let page = computer_page(package, base);
    let command = format!("adb shell pm grant {package} android.permission.WRITE_SECURE_SETTINGS");
    let title = ui.s("grayscale_grant_title");
    let body = ui.s("grayscale_grant_body");
    let copy_command = ui.s("grayscale_copy_command");
    let again = ui.s("grayscale_check_again");
    ui.state.calm.serial += 1;
    let serial = ui.state.calm.serial;
    ui.sheet(|ui, sheet| {
        sheet.title(ui, &title)?;
        sheet.message(ui, &body)?;
        #[cfg(feature = "full")]
        if ui.state.sdk >= 30 {
            let phone = ui.s("menu_phone");
            sheet.row(ui, Row::new(&phone).keep_open(), move |ui| {
                ui.child_sheet(|ui, sheet| {
                    let steps = ui.s("grayscale_grant_wifi");
                    let action = ui.s("grayscale_pair_start");
                    sheet.message(ui, &steps)?;
                    sheet.row(ui, Row::new(&action).primary().keep_open(), move |ui| {
                        crate::pairing::start(ui, !recovery)
                    })?;
                    Ok(())
                })
            })?;
        }
        let computer = ui.s("menu_computer");
        sheet.row(ui, Row::new(&computer).keep_open(), move |ui| {
            ui.child_sheet(|ui, sheet| {
                if let Some(short_url) = &page {
                    let computer = ui.s("grayscale_grant_computer");
                    let share_text = ui.s("grayscale_share_link");
                    let copy_link = ui.s("grayscale_copy_link");
                    let link = format!("https://{short_url}");
                    let column = ui.column()?;
                    let intro = line(ui, &computer, false)?;
                    ui.pad(&intro, 24, 16, 24, 8)?;
                    ui.add(&column, &intro, crate::MATCH, crate::WRAP)?;
                    let url = line(ui, short_url, false)?;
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
                } else {
                    let text = ui.s("grayscale_test_computer");
                    sheet.message(ui, &text)?;
                }
                let command = command.clone();
                sheet.row(ui, Row::new(&copy_command).keep_open(), move |ui| {
                    copy(ui, &command)
                })?;
                Ok(())
            })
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
            let grant = &mut ui.state.calm.grant;
            if grant.as_ref().is_some_and(|g| g.sheet == serial) {
                *grant = None;
            }
            Ok(())
        });
        Ok(())
    })?;
    ui.state.calm.grant = Some(super::Grant {
        sheet: serial,
        tick: serial,
        recovery,
        app,
    });
    poll(ui)
}

/// Checks the grant now and, while it is missing and Parem is in front, again in 2 s.
fn poll(ui: &mut Ui) -> Result {
    let calm = &mut ui.state.calm;
    let Some(g) = &mut calm.grant else {
        return Ok(());
    };
    calm.serial += 1;
    let tick = calm.serial;
    g.tick = tick;
    if !granted(ui.env, ui.activity)? {
        if ui.state.resumed {
            ui.after(POLL_MS, move |ui| {
                let grant = &ui.state.calm.grant;
                if grant.as_ref().is_some_and(|g| g.tick == tick) {
                    poll(ui)?;
                }
                Ok(())
            })?;
        }
        return Ok(());
    }
    let Some(g) = ui.state.calm.grant.take() else {
        return Ok(());
    };
    ui.dismiss()?;
    if finish_grant(ui, !g.recovery)? {
        let text = ui.s("grayscale_ready");
        ui.toast(&text)?;
    }
    if let Some(package) = g.app {
        // The computer steps are a second sheet over the grant sheet
        ui.dismiss()?;
        return set_up_app(ui, &package);
    }
    // The Settings row synced with the sheet just closed, before "Now" was stored
    crate::settings::resume(ui)?;
    toggles(ui, false)?;
    ui.after_dismiss(crate::settings::resume)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hosted_setup_is_only_for_installs_the_website_accepts() {
        let url = |package| computer_page(package, "example.test/".into());
        assert_eq!(url(RELEASE_PACKAGE).as_deref(), Some("example.test/"));
        assert_eq!(
            url("com.parem.launcher.debug").as_deref(),
            Some("example.test/?pkg=com.parem.launcher.debug")
        );
        assert_eq!(url("com.parem.launcher.rust"), None);
        assert_eq!(url("com.parem.launcher.rust.isolated"), None);
    }

    #[test]
    fn a_rejected_secure_write_stops_the_update_and_reports_failure() {
        for (enabled, expected) in [
            (true, [(SECURE_MODE, 12), (SECURE_ENABLED, 1)]),
            (false, [(SECURE_ENABLED, 0), (SECURE_MODE, 12)]),
        ] {
            for fail in 0..=2 {
                let mut count = 0;
                let result = write_ordered(Screen { enabled, mode: 12 }, |name, value| {
                    assert_eq!((name, value), expected[count]);
                    count += 1;
                    Ok(count != fail)
                });
                assert_eq!(result.unwrap(), fail == 0);
                assert_eq!(count, if fail == 1 { 1 } else { 2 });
            }
        }
    }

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
    fn idle_resume_reads_live_ownership_even_without_configured_triggers() {
        struct Flags<'a>(&'a [&'a str], Vec<String>);
        impl Prefs for Flags<'_> {
            fn read_bool(&mut self, key: &str, _: bool) -> Result<bool> {
                self.1.push(key.into());
                Ok(self.0.contains(&key))
            }
            fn read_int(&mut self, _: &str, _: i32) -> Result<i32> {
                panic!("unexpected mode read")
            }
            fn read_long(&mut self, _: &str, _: i64) -> Result<i64> {
                panic!("unexpected deadline read")
            }
            fn read_string(&mut self, _: &str) -> Result<String> {
                panic!("unexpected package list read")
            }
        }
        let mut idle = Flags(&[], vec![]);
        assert!(!Triggers::read(&mut idle).unwrap().needs_screen(false));
        assert_eq!(idle.1.len(), 6);
        assert!(!idle.1.iter().any(|key| key == LIMIT_OVERRIDE));
        let needs = |keys: &[&str], focus| {
            Triggers::read(&mut Flags(keys, vec![]))
                .unwrap()
                .needs_screen(focus)
        };
        assert!(needs(&[APPLIED], false));
        assert!(needs(&[SUPPRESSED], false));
        assert!(needs(&[APP_FG], false));
        assert!(needs(&[MANUAL], false));
        assert!(!needs(&[ON_FOCUS], false));
        assert!(needs(&[ON_FOCUS], true));
        assert!(!needs(&[LIMIT_OVERRIDE], false));
        assert!(needs(&[ON_LIMIT, LIMIT_OVERRIDE], false));
    }

    #[test]
    fn only_grey_switched_off_in_android_leaves_a_mode_to_put_back() {
        let screen = |enabled, mode| Screen { enabled, mode };
        assert!(screen(false, MONOCHROMACY).leftover());
        assert!(!screen(true, MONOCHROMACY).leftover());
        // Another mode, picked on Android's own page
        assert!(!screen(true, 11).leftover());
        assert!(!screen(false, 11).leftover());
        assert!(!screen(false, MODE_UNSET).leftover());
    }

    #[test]
    fn an_override_backs_off_only_while_another_trigger_wants_grey() {
        let mut now = triggers(true, true, false);
        assert!(!now.overridden(false));
        assert!(!now.manual && !now.suppressed);
        let mut focus = triggers(true, true, false);
        focus.on_focus = true;
        assert!(focus.overridden(true));
        assert!(!focus.overridden(false));
        let mut app = triggers(false, true, false);
        app.app = true;
        assert!(app.overridden(false));
        app.app = false;
        assert!(!app.overridden(false));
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
