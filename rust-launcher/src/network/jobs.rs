//! JobScheduler in place of WorkManager, with the same periods, constraints,
//! retry limit and unique-work policies.
use super::{Job, store::Prefs, theme, wallpaper};
use crate::{Obj, Result, bridge};
use jni::{
    JNIEnv,
    objects::{GlobalRef, JObject},
    sys::jboolean,
};
use std::sync::{
    Mutex,
    atomic::{AtomicU64, Ordering},
};

const SERVICE: &str = "com.parem.launcher.rust.Jobs";
const HOUR_MS: i64 = 60 * 60 * 1000;
const NETWORK_TYPE_ANY: i32 = 1;
const BACKOFF_POLICY_LINEAR: i32 = 0;
/// WorkManager's database and its SQLite side files, in noBackupFilesDir.
const WORK_DATABASE: &str = "androidx.work.workdb";
const WORK_SIDECARS: &[&str] = &[
    "androidx.work.workdb-wal",
    "androidx.work.workdb-shm",
    "androidx.work.workdb-journal",
];
/// One initial attempt and three retries. Finish the last failure without
/// waking the phone an extra time just to decide the budget is spent.
const MAX_RETRIES: i32 = 3;
const RETRIES: &str = "RUST_WALLPAPER_RETRIES";

/// Jobs running now, by id, with a token so a stopped run cannot finish a newer one.
static RUNNING: Mutex<Vec<(i32, u64)>> = Mutex::new(Vec::new());
static NEXT: AtomicU64 = AtomicU64::new(1);

fn scheduler<'j>(env: &mut JNIEnv<'j>, context: &Obj) -> Result<Obj<'j>> {
    let name = env.new_string("jobscheduler")?;
    env.call_method(
        context,
        "getSystemService",
        "(Ljava/lang/String;)Ljava/lang/Object;",
        &[(&name).into()],
    )?
    .l()
}

fn builder<'j>(env: &mut JNIEnv<'j>, context: &Obj, job: Job) -> Result<Obj<'j>> {
    let package = env
        .call_method(context, "getPackageName", "()Ljava/lang/String;", &[])?
        .l()?;
    let class = env.new_string(SERVICE)?;
    let component = env.new_object(
        "android/content/ComponentName",
        "(Ljava/lang/String;Ljava/lang/String;)V",
        &[(&package).into(), (&class).into()],
    )?;
    env.new_object(
        "android/app/job/JobInfo$Builder",
        "(ILandroid/content/ComponentName;)V",
        &[(job as i32).into(), (&component).into()],
    )
}

fn call(
    env: &mut JNIEnv,
    builder: &Obj,
    method: &str,
    sig: &str,
    args: &[jni::objects::JValue],
) -> Result {
    env.call_method(builder, method, sig, args)?;
    Ok(())
}

const BUILDER: &str = "Landroid/app/job/JobInfo$Builder;";

fn submit(env: &mut JNIEnv, context: &Obj, builder: &Obj) -> Result {
    // Match WorkManager's behavior when the phone reboots before a scheduled
    // theme switch or the end of Focus. No separate alarm or boot receiver.
    call(
        env,
        builder,
        "setPersisted",
        &format!("(Z){BUILDER}"),
        &[true.into()],
    )?;
    let info = env
        .call_method(builder, "build", "()Landroid/app/job/JobInfo;", &[])?
        .l()?;
    let scheduler = scheduler(env, context)?;
    let status = env
        .call_method(
            &scheduler,
            "schedule",
            "(Landroid/app/job/JobInfo;)I",
            &[(&info).into()],
        )?
        .i()?;
    check_schedule(status)
}

/// JobScheduler can reject a submission without throwing. In particular,
/// callers must not cache a Focus end time until the job was accepted.
fn check_schedule(status: i32) -> Result {
    const RESULT_SUCCESS: i32 = 1;
    if status == RESULT_SUCCESS {
        Ok(())
    } else {
        Err(jni::errors::Error::JniCall(jni::errors::JniError::Other(
            status,
        )))
    }
}

pub(crate) fn schedule_once(env: &mut JNIEnv, context: &Obj, job: Job, delay_ms: i64) -> Result {
    env.with_local_frame(16, |env| {
        let b = builder(env, context, job)?;
        call(
            env,
            &b,
            "setMinimumLatency",
            &format!("(J){BUILDER}"),
            &[delay_ms.max(0).into()],
        )?;
        submit(env, context, &b)
    })
}

pub(crate) fn cancel(env: &mut JNIEnv, context: &Obj, job: Job) -> Result {
    env.with_local_frame(8, |env| {
        let scheduler = scheduler(env, context)?;
        env.call_method(&scheduler, "cancel", "(I)V", &[(job as i32).into()])?;
        Ok(())
    })
}

/// Every 8 hours on any network with the battery not low, linear one-hour
/// backoff. Starts a new period at once, also in place of a waiting request.
fn schedule_wallpaper(env: &mut JNIEnv, context: &Obj, prefs: &Prefs) -> Result {
    // Starting a new period after disabling the feature gets a fresh budget.
    if prefs.int(env, RETRIES, 0)? != 0 {
        prefs.put_int(env, RETRIES, 0)?;
    }
    env.with_local_frame(16, |env| {
        let b = builder(env, context, Job::Wallpaper)?;
        call(
            env,
            &b,
            "setPeriodic",
            &format!("(J){BUILDER}"),
            &[(8 * HOUR_MS).into()],
        )?;
        call(
            env,
            &b,
            "setRequiredNetworkType",
            &format!("(I){BUILDER}"),
            &[NETWORK_TYPE_ANY.into()],
        )?;
        call(
            env,
            &b,
            "setRequiresBatteryNotLow",
            &format!("(Z){BUILDER}"),
            &[true.into()],
        )?;
        call(
            env,
            &b,
            "setBackoffCriteria",
            &format!("(JI){BUILDER}"),
            &[HOUR_MS.into(), BACKOFF_POLICY_LINEAR.into()],
        )?;
        submit(env, context, &b)
    })
}

/// Every 3 hours with the battery not low. REPLACE: always a fresh schedule.
fn schedule_theme(env: &mut JNIEnv, context: &Obj) -> Result {
    env.with_local_frame(16, |env| {
        let b = builder(env, context, Job::Theme)?;
        call(
            env,
            &b,
            "setPeriodic",
            &format!("(J){BUILDER}"),
            &[(3 * HOUR_MS).into()],
        )?;
        call(
            env,
            &b,
            "setRequiresBatteryNotLow",
            &format!("(Z){BUILDER}"),
            &[true.into()],
        )?;
        submit(env, context, &b)
    })
}

fn work_file<'j>(env: &mut JNIEnv<'j>, dir: &Obj, name: &str) -> Result<Obj<'j>> {
    let name = env.new_string(name)?;
    env.new_object(
        "java/io/File",
        "(Ljava/io/File;Ljava/lang/String;)V",
        &[dir.into(), (&name).into()],
    )
}

#[derive(Default)]
struct Pending {
    /// None for a free id. Only requests for our service that survive reboot are current.
    wallpaper: Option<bool>,
    theme: Option<bool>,
    upgraded: bool,
}

/// One scheduler query covers both periodic jobs, including the common case
/// of neither job being enabled. Never cache this snapshot across reconciles.
fn pending(env: &mut JNIEnv, context: &Obj) -> Result<Pending> {
    env.with_local_frame(32, |env| {
        let dir = env
            .call_method(context, "getNoBackupFilesDir", "()Ljava/io/File;", &[])?
            .l()?;
        let database = work_file(env, &dir, WORK_DATABASE)?;
        let mut pending = Pending {
            upgraded: env.call_method(&database, "exists", "()Z", &[])?.z()?,
            ..Pending::default()
        };
        let scheduler = scheduler(env, context)?;
        let jobs = env
            .call_method(&scheduler, "getAllPendingJobs", "()Ljava/util/List;", &[])?
            .l()?;
        let count = env.call_method(&jobs, "size", "()I", &[])?.i()?;
        for i in 0..count {
            env.with_local_frame(8, |env| -> Result {
                let info = env
                    .call_method(&jobs, "get", "(I)Ljava/lang/Object;", &[i.into()])?
                    .l()?;
                let id = env.call_method(&info, "getId", "()I", &[])?.i()?;
                let slot = match job(id) {
                    Some(Job::Wallpaper) => Some(&mut pending.wallpaper),
                    Some(Job::Theme) => Some(&mut pending.theme),
                    _ if pending.upgraded => None,
                    _ => return Ok(()),
                };
                let service = env
                    .call_method(
                        &info,
                        "getService",
                        "()Landroid/content/ComponentName;",
                        &[],
                    )?
                    .l()?;
                let class = env
                    .call_method(&service, "getClassName", "()Ljava/lang/String;", &[])?
                    .l()?;
                let ours = bridge::to_string(env, &class)? == SERVICE;
                if pending.upgraded && !ours {
                    // Retire old WorkManager jobs even outside the periodic id range.
                    env.call_method(&scheduler, "cancel", "(I)V", &[id.into()])?;
                } else if let Some(slot) = slot {
                    *slot = Some(ours && env.call_method(&info, "isPersisted", "()Z", &[])?.z()?);
                }
                Ok(())
            })?;
        }
        if pending.upgraded {
            // WorkManager 2.10 also schedules outside the default namespace on
            // Android 14+. Cancel only its namespace, before removing the
            // upgrade marker, so a failed Binder call is retried on resume.
            let sdk = env
                .get_static_field("android/os/Build$VERSION", "SDK_INT", "I")?
                .i()?;
            if sdk >= 34 {
                let name = env.new_string("androidx.work.systemjobscheduler")?;
                let legacy = env
                    .call_method(
                        &scheduler,
                        "forNamespace",
                        "(Ljava/lang/String;)Landroid/app/job/JobScheduler;",
                        &[(&name).into()],
                    )?
                    .l()?;
                env.call_method(&legacy, "cancelAll", "()V", &[])?;
            }
            env.call_method(&database, "delete", "()Z", &[])?;
            for name in WORK_SIDECARS {
                let file = work_file(env, &dir, name)?;
                env.call_method(&file, "delete", "()Z", &[])?;
            }
        }
        Ok(pending)
    })
}

#[derive(Debug, PartialEq, Eq)]
enum Action {
    Keep,
    Cancel,
    Schedule,
}

fn action(pending: Option<bool>, enabled: bool, replace: bool) -> Action {
    match (pending, enabled) {
        (None, false) => Action::Keep,
        (Some(_), false) => Action::Cancel,
        (Some(true), true) if !replace => Action::Keep,
        (_, true) => Action::Schedule,
    }
}

/// Serialize the periodic jobs and read their policy here. A worker
/// started before an import may run after the worker started by the import.
pub(super) fn reconcile(
    env: &mut JNIEnv,
    context: &Obj,
    replace_theme: bool,
    replace_wallpaper: bool,
) -> Result {
    static SCHEDULING: Mutex<()> = Mutex::new(());
    let _guard = SCHEDULING.lock().unwrap_or_else(|e| e.into_inner());
    let pending = pending(env, context)?;
    let prefs = Prefs::open(env, context)?;
    let daily = prefs.boolean(env, "DAILY_WALLPAPER", false)?;
    let wallpaper = match action(pending.wallpaper, daily, replace_wallpaper) {
        Action::Keep => Ok(()),
        Action::Cancel => cancel(env, context, Job::Wallpaper),
        Action::Schedule => schedule_wallpaper(env, context, &prefs),
    };
    // A failed wallpaper submission must still allow the theme job to run.
    if wallpaper.is_err() {
        super::http::clear(env);
    }
    let enabled = prefs.int(env, "THEME_SCHEDULE_MODE", theme::MANUAL)? != theme::MANUAL;
    let schedule = match action(pending.theme, enabled, pending.upgraded || replace_theme) {
        Action::Keep => Ok(()),
        Action::Cancel => cancel(env, context, Job::Theme),
        Action::Schedule => schedule_theme(env, context),
    };
    wallpaper.and(schedule)
}

fn job(id: i32) -> Option<Job> {
    [Job::Wallpaper, Job::Theme, Job::FocusEnd]
        .into_iter()
        .find(|j| *j as i32 == id)
}

/// Called again after slow work, before applying the result to the device.
pub(super) fn current(job: Job, token: u64) -> bool {
    RUNNING
        .lock()
        .is_ok_and(|runs| runs.contains(&(job as i32, token)))
}

/// Takes the job off the running list; true if this run still owned it.
fn release(id: i32, token: u64) -> bool {
    RUNNING
        .lock()
        .is_ok_and(|mut running| remove(&mut running, id, token))
}

fn remove(running: &mut Vec<(i32, u64)>, id: i32, token: u64) -> bool {
    let before = running.len();
    running.retain(|&(i, t)| !(i == id && t == token));
    running.len() != before
}

fn next_retry(previous: i32, outcome: wallpaper::Outcome) -> i32 {
    if matches!(outcome, wallpaper::Outcome::Retry) && (0..MAX_RETRIES).contains(&previous) {
        previous + 1
    } else {
        0
    }
}

/// Keep the budget across process deaths, scoped to this device and request.
fn work(env: &mut JNIEnv, service: &Obj, job: Job, token: u64) -> Result<bool> {
    match job {
        Job::Wallpaper => {
            let revision = wallpaper::revision();
            let prefs = Prefs::open(env, service)?;
            let previous = prefs.int(env, RETRIES, 0)?;
            let sdk = env
                .get_static_field("android/os/Build$VERSION", "SDK_INT", "I")?
                .i()?;
            let outcome = wallpaper::run(env, service, &prefs, sdk, token)?;
            if !current(job, token) || revision != wallpaper::revision() {
                return Ok(false);
            }
            let next = next_retry(previous, outcome);
            if previous != next {
                prefs.put_int(env, RETRIES, next)?;
            }
            Ok(next != 0)
        }
        Job::Theme => {
            let prefs = Prefs::open(env, service)?;
            // The daily photo on screen was chosen for the other theme.
            if theme::run(env, &prefs, token)? && prefs.boolean(env, "DAILY_WALLPAPER", false)? {
                reconcile(env, service, false, true)?;
            }
            Ok(false)
        }
        Job::FocusEnd => crate::calm::focus_ended(env, service).map(|_| false),
    }
}

/// Runs on the main thread: the work goes to a thread, which calls
/// jobFinished unless onStopJob came first.
fn start(env: &mut JNIEnv, service: &Obj, params: &Obj) -> Result<bool> {
    let id = env.call_method(params, "getJobId", "()I", &[])?.i()?;
    let Some(job) = job(id) else {
        return Ok(false);
    };
    let token = NEXT.fetch_add(1, Ordering::Relaxed);
    let vm = env.get_java_vm()?;
    let service: GlobalRef = env.new_global_ref(service)?;
    let params: GlobalRef = env.new_global_ref(params)?;
    if let Ok(mut running) = RUNNING.lock() {
        running.push((id, token));
    }
    let spawned = std::thread::Builder::new()
        .name("Parem job".into())
        .spawn(move || {
            let Ok(mut env) = vm.attach_current_thread() else {
                release(id, token);
                return;
            };
            let run = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
                work(&mut env, service.as_obj(), job, token)
            }));
            let reschedule = match run {
                Ok(Ok(reschedule)) => reschedule,
                Ok(Err(err)) => {
                    bridge::report(&mut env, "job", Some(&err));
                    false
                }
                Err(_) => {
                    bridge::report(&mut env, "job", None);
                    false
                }
            };
            // Holding the lock orders this against onStopJob.
            let Ok(mut running) = RUNNING.lock() else {
                return;
            };
            if remove(&mut running, id, token) {
                let _ = env.call_method(
                    service.as_obj(),
                    "jobFinished",
                    "(Landroid/app/job/JobParameters;Z)V",
                    &[params.as_obj().into(), reschedule.into()],
                );
                crate::network::http::clear(&mut env);
            }
        });
    if spawned.is_err() {
        release(id, token);
        return Ok(false);
    }
    Ok(true)
}

/// WorkManager reran interrupted work; so does this. The thread's later
/// jobFinished is dropped.
fn stop(env: &mut JNIEnv, params: &Obj) -> Result<bool> {
    let id = env.call_method(params, "getJobId", "()I", &[])?.i()?;
    if let Ok(mut running) = RUNNING.lock() {
        running.retain(|&(i, _)| i != id);
    }
    Ok(job(id).is_some())
}

#[unsafe(export_name = "Java_com_parem_launcher_rust_Jobs_onStartJob")]
pub extern "system" fn on_start_job<'j>(
    env: JNIEnv<'j>,
    service: JObject<'j>,
    params: JObject<'j>,
) -> jboolean {
    bridge::guard(env, "onStartJob", |env| start(env, &service, &params)).into()
}

#[unsafe(export_name = "Java_com_parem_launcher_rust_Jobs_onStopJob")]
pub extern "system" fn on_stop_job<'j>(
    env: JNIEnv<'j>,
    _service: JObject<'j>,
    params: JObject<'j>,
) -> jboolean {
    bridge::guard(env, "onStopJob", |env| stop(env, &params)).into()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_change_jobs_that_are_out_of_sync_or_explicitly_replaced() {
        for replace in [false, true] {
            assert_eq!(action(None, false, replace), Action::Keep);
            assert_eq!(action(None, true, replace), Action::Schedule);
            assert_eq!(action(Some(false), true, replace), Action::Schedule);
            for current in [false, true] {
                assert_eq!(action(Some(current), false, replace), Action::Cancel);
            }
        }
        assert_eq!(action(Some(true), true, false), Action::Keep);
        assert_eq!(action(Some(true), true, true), Action::Schedule);
    }

    #[test]
    fn stop_after_three_wallpaper_retries_and_reset_on_success() {
        use wallpaper::Outcome::{Done, Retry};
        let mut stored = 0;
        for expected in [1, 2, 3, 0] {
            stored = next_retry(stored, Retry);
            assert_eq!(stored, expected);
        }
        for previous in [0, 1, 2, 3, -1, i32::MAX] {
            assert_eq!(next_retry(previous, Done), 0);
        }
        assert_eq!(next_retry(-1, Retry), 0);
        assert_eq!(next_retry(i32::MAX, Retry), 0);
        assert!(crate::prefs::device_key(RETRIES));
    }

    #[test]
    fn only_a_successful_schedule_can_be_cached() {
        assert!(check_schedule(1).is_ok());
        for rejected in [0, -1, 2] {
            assert!(check_schedule(rejected).is_err());
        }
    }

    #[test]
    fn ids_match_the_job_enum_and_a_stopped_run_cannot_finish() {
        assert_eq!(job(1), Some(Job::Wallpaper));
        assert_eq!(job(2), Some(Job::Theme));
        assert_eq!(job(3), Some(Job::FocusEnd));
        assert_eq!(job(0), None);
        RUNNING.lock().unwrap().push((2, 77));
        assert!(current(Job::Theme, 77));
        assert!(!current(Job::Wallpaper, 77));
        assert!(!current(Job::Theme, 78));
        assert!(release(2, 77));
        assert!(!current(Job::Theme, 77));
        assert!(!release(2, 77));
    }
}
