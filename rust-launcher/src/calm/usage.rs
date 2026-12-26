//! Today's screen time per app, from the system's usage event log.
//!
//! The numbers come from replaying UsageEvents (crate::usage), never from
//! queryUsageStats, whose summaries are badly wrong. A scan takes hundreds of
//! milliseconds, so it runs on a worker and is cached process-wide for a minute.
mod reader;

use crate::{Obj, Result, Ui, lookback, now_ms, usage as replay, wellbeing};
use jni::{
    JNIEnv,
    objects::{JObject, JString},
};
use reader::Reader;
use std::collections::{BTreeMap, HashMap, HashSet};
use std::sync::{Arc, Mutex, PoisonError};

pub(crate) type Usage = BTreeMap<String, i64>;
/// The cache and each UI consumer hold immutable snapshots. A fresh scan
/// replaces the snapshot without copying every package on the main thread.
pub(crate) type SharedUsage = Arc<Usage>;

#[derive(Default)]
pub(crate) struct State {
    /// The last reading this activity received. NoAccess reads as empty. Failed keeps
    /// an earlier reading of the same day.
    today: Option<SharedUsage>,
    scanned: Option<ScanTime>,
    // Only the Home/drawer refresh owns the saved sort weights. A launch
    // gate or the Settings page can update today's reading independently.
    saved: Option<SharedUsage>,
    pub(super) graph: super::graph::State,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct ScanTime {
    at: i64,
    /// Start of the local day. In another zone the same date starts at another moment.
    day: i64,
}

impl ScanTime {
    fn fresh(self, now: i64, day: i64) -> bool {
        !wellbeing::stale_reading(now, self.at, true, self.day == day)
    }
}

/// A failed read is not a day without use: what the last one found today still holds.
fn after_failure(
    kept: Option<SharedUsage>,
    last: Option<ScanTime>,
    failed: Option<ScanTime>,
) -> Option<SharedUsage> {
    kept.filter(|_| {
        last.zip(failed)
            .is_some_and(|(last, failed)| last.day == failed.day)
    })
}

/// "No access", "could not read" and "no usage" are different answers for a launch gate.
#[derive(Clone, Debug, PartialEq)]
pub(crate) enum Reading {
    /// Foreground milliseconds today by package. Empty means nothing was used.
    Available(SharedUsage),
    NoAccess,
    Failed,
}

// UsageEvents.Event types.
const RESUMED: i32 = 1;
const PAUSED: i32 = 2;
const END_OF_DAY: i32 = 3;
const CONTINUE_PREVIOUS_DAY: i32 = 4;
const STOPPED: i32 = 23;
const SHUTDOWN: i32 = 26;
const STARTUP: i32 = 27;

const DAY_MS: i64 = 24 * 60 * 60 * 1000;
const COMPLETED_DAYS: usize = 13;

/// Dreams are screensavers, not foreground app use, whatever their package.
fn is_dream(class: Option<&str>) -> bool {
    class == Some("android.service.dreams.DreamActivity")
}

fn missing(what: &'static str) -> jni::errors::Error {
    jni::errors::Error::NullPtr(what)
}

pub(super) fn clear(env: &mut JNIEnv) {
    if matches!(env.exception_check(), Ok(true)) {
        let _ = env.exception_clear();
    }
}

/// One query's events as [kind << 60 | package << 30 | component, timestamp] rows,
/// the layout crate::usage replays. IDs are local to the query.
struct Sessions {
    start: i64,
    query_start: i64,
    packages: HashMap<String, Package>,
    names: Vec<String>,
    records: Vec<i64>,
    // The (package, component) pairs still waiting for a close.
    open: HashSet<(usize, usize)>,
}

struct Package {
    id: usize,
    // A class keeps its ID across closes until the next startup. Empty means the
    // package has not been opened since the last startup.
    classes: HashMap<Option<String>, usize>,
    // Classes that closed without an open since the last startup. Android logs both
    // a pause and a stop, and only the first ends the time since the query start.
    carried: HashSet<Option<String>>,
}

impl Sessions {
    fn new(start: i64) -> Self {
        Self {
            start,
            query_start: start,
            packages: HashMap::new(),
            names: Vec::new(),
            records: Vec::with_capacity(1024),
            open: HashSet::new(),
        }
    }

    fn register(&mut self, package: String) -> &mut Package {
        self.packages.entry(package).or_insert_with_key(|name| {
            let id = self.names.len();
            self.names.push(name.clone());
            Package {
                id,
                classes: HashMap::new(),
                carried: HashSet::new(),
            }
        })
    }

    /// `unmatched` is asked only for a close of a package not open since startup.
    /// Move the strings supplied by UsageEvents into the index on first use.
    fn add(
        &mut self,
        kind: i32,
        package: String,
        class: Option<String>,
        time: i64,
        unmatched: impl FnOnce(&str, Option<&str>, i64) -> Result<bool>,
    ) -> Result {
        match kind {
            RESUMED | CONTINUE_PREVIOUS_DAY => {
                let app = self.register(package);
                let next = app.classes.len();
                let component = *app.classes.entry(class).or_insert(next);
                let id = app.id;
                self.open.insert((id, component));
                self.record(1, id, component, time);
            }
            PAUSED | STOPPED | END_OF_DAY => match self.packages.get(&package) {
                Some(app) if !app.classes.is_empty() => {
                    if let Some(&component) = app.classes.get(&class) {
                        let id = app.id;
                        self.open.remove(&(id, component));
                        self.record(2, id, component, time);
                    }
                }
                _ => {
                    if unmatched(&package, class.as_deref(), self.query_start)? {
                        let app = self.register(package);
                        let id = app.id;
                        if app.carried.insert(class) {
                            self.record(3, id, 0, time);
                        }
                    }
                }
            },
            SHUTDOWN => {
                self.open.clear();
                self.record(4, 0, 0, time);
            }
            STARTUP => {
                self.open.clear();
                for app in self.packages.values_mut() {
                    app.classes.clear();
                    app.carried.clear();
                }
                self.query_start = time;
                self.record(5, 0, 0, time);
            }
            _ => {}
        }
        Ok(())
    }

    /// Take one event logged after a finished day for the opens it left behind. A
    /// close first means the app stayed open over midnight, so its time counts up to
    /// `end`. A reopen or a boot first means the close was lost, and the open is
    /// dropped. True while any open is undecided.
    fn settle(&mut self, kind: i32, package: &str, class: &Option<String>, end: i64) -> bool {
        if kind == STARTUP {
            self.open.clear();
        } else if let Some(app) = self.packages.get(package)
            && let Some(&component) = app.classes.get(class)
        {
            let id = app.id;
            if self.open.remove(&(id, component)) && matches!(kind, PAUSED | STOPPED | END_OF_DAY) {
                self.record(2, id, component, end);
            }
        }
        !self.open.is_empty()
    }

    fn record(&mut self, kind: i64, package: usize, component: usize, time: i64) {
        self.records.extend([
            (kind << 60) | ((package as i64) << 30) | component as i64,
            time,
        ]);
    }

    fn usage(mut self) -> Usage {
        replay::totals(self.start, &self.records)
            .chunks_exact(2)
            .filter_map(|pair| {
                // totals emits a single record per package.
                let name = self.names.get_mut(usize::try_from(pair[0]).ok()?)?;
                Some((std::mem::take(name), pair[1]))
            })
            .collect()
    }
}

/// The guardian's 24 h lookback, folded by crate::lookback. Each screen has its own
/// answer: Android stops the one left behind only after the next one has opened.
struct Lookback {
    /// IDs by package and class.
    screens: HashMap<(Option<String>, Option<String>), i64>,
    records: Vec<i64>,
    capacity: usize,
    pending: bool,
}

impl Lookback {
    const OPEN: i64 = 1;
    const CLOSE: i64 = 2;
    const ONLY_AT: i64 = 3;

    fn new() -> Self {
        Self {
            screens: HashMap::new(),
            records: Vec::new(),
            capacity: 1024,
            pending: false,
        }
    }

    fn add(
        &mut self,
        kind: i32,
        package: Option<String>,
        class: Option<String>,
        time: i64,
    ) -> Result {
        if is_dream(class.as_deref()) {
            return Ok(());
        }
        let tag = match kind {
            STARTUP => {
                // Only events since the most recent non-dream startup count.
                self.screens.clear();
                self.records.clear();
                self.pending = false;
                return Ok(());
            }
            RESUMED | CONTINUE_PREVIOUS_DAY => Self::OPEN,
            PAUSED | STOPPED | END_OF_DAY => Self::CLOSE,
            _ => return Ok(()),
        };
        if self.records.len() >= self.capacity {
            self.compact()?;
        }
        let next = self.screens.len() as i64;
        let id = *self.screens.entry((package, class)).or_insert(next);
        self.records.extend([(id << 2) | tag, time]);
        self.pending = true;
        Ok(())
    }

    fn compact(&mut self) -> Result {
        if !self.pending {
            return Ok(());
        }
        let size = lookback::compact(&mut self.records)
            .map(<[i64]>::len)
            .ok_or(missing("usage lookback"))?;
        if size != self.screens.len() * 2 {
            return Err(missing("usage lookback"));
        }
        self.records.truncate(size);
        // Keep at least half the batch free for new events, even with many screens.
        if size > self.capacity / 2 {
            self.capacity *= 2;
        }
        self.pending = false;
        Ok(())
    }

    /// Whether this screen was left open, not counting closes stamped `time`.
    fn was_open(&mut self, package: Option<&str>, class: Option<&str>, time: i64) -> Result<bool> {
        let screen = (package.map(str::to_owned), class.map(str::to_owned));
        let Some(&id) = self.screens.get(&screen) else {
            return Ok(false);
        };
        self.compact()?;
        let offset = (id * 2) as usize;
        Ok(match self.records.get(offset..offset + 2) {
            Some(&[tag, at]) => match tag & 0b11 {
                Self::OPEN => true,
                Self::ONLY_AT => at == time,
                _ => false,
            },
            _ => false,
        })
    }
}

/// Seeks back 24 h for the open behind an unmatched close. Lookbacks are kept by
/// query start: a scan needs midnight's plus one per reboot today, so two suffice.
#[derive(Default)]
struct Guardian {
    lookbacks: Vec<(i64, Lookback)>,
}

impl Guardian {
    fn test(
        &mut self,
        env: &mut JNIEnv,
        manager: &Obj,
        require: bool,
        (package, class): (&str, Option<&str>),
        time: i64,
        query_start: i64,
    ) -> Result<bool> {
        if !self
            .lookbacks
            .iter()
            .any(|(start, _)| *start == query_start)
        {
            let Some(lookback) = query_lookback(env, manager, query_start, require)? else {
                return Ok(false);
            };
            self.lookbacks.push((query_start, lookback));
            if self.lookbacks.len() > 2 {
                self.lookbacks.remove(0);
            }
        }
        match self
            .lookbacks
            .iter_mut()
            .find(|(start, _)| *start == query_start)
        {
            Some((_, lookback)) => lookback.was_open(Some(package), class, time),
            None => Ok(false),
        }
    }
}

fn query_lookback(
    env: &mut JNIEnv,
    manager: &Obj,
    query_start: i64,
    require: bool,
) -> Result<Option<Lookback>> {
    env.with_local_frame(8, |env| read_lookback(env, manager, query_start, require))
}

fn read_lookback(
    env: &mut JNIEnv,
    manager: &Obj,
    query_start: i64,
    require: bool,
) -> Result<Option<Lookback>> {
    let Some(mut events) = Reader::query(env, manager, query_start - DAY_MS, query_start)? else {
        return if require {
            Err(missing("usage lookback"))
        } else {
            Ok(None)
        };
    };
    let mut lookback = Lookback::new();
    while let Some(e) = events.next(env)? {
        lookback.add(e.kind, e.package, e.class, e.time)?;
    }
    Ok(Some(lookback))
}

/// Reads the day after `end` until every open left at `end` is settled.
fn settle_opens(env: &mut JNIEnv, manager: &Obj, sessions: &mut Sessions, end: i64) -> Result {
    let Some(mut events) = Reader::query(env, manager, end, end + DAY_MS)? else {
        return Ok(());
    };
    while let Some(e) = events.next(env)? {
        if is_dream(e.class.as_deref()) {
            continue;
        }
        if !sessions.settle(e.kind, &e.package.unwrap_or_default(), &e.class, end) {
            break;
        }
    }
    Ok(())
}

struct Event {
    kind: i32,
    package: Option<String>,
    class: Option<String>,
    time: i64,
}

fn tracks_session(kind: i32) -> bool {
    matches!(
        kind,
        RESUMED | PAUSED | STOPPED | END_OF_DAY | CONTINUE_PREVIOUS_DAY | SHUTDOWN | STARTUP
    )
}

pub(super) fn text(env: &mut JNIEnv, value: &JObject) -> Result<Option<String>> {
    if value.is_null() {
        return Ok(None);
    }
    let value: &JString = value.into();
    Ok(Some(env.get_string(value)?.into()))
}

fn service<'j>(env: &mut JNIEnv<'j>, context: &Obj, name: &str) -> Result<Obj<'j>> {
    let name = env.new_string(name)?;
    let service = env
        .call_method(
            context,
            "getSystemService",
            "(Ljava/lang/String;)Ljava/lang/Object;",
            &[(&name).into()],
        )?
        .l()?;
    if service.is_null() {
        return Err(missing("system service"));
    }
    Ok(service)
}

fn package_name(env: &mut JNIEnv, context: &Obj) -> Result<String> {
    let name = env
        .call_method(context, "getPackageName", "()Ljava/lang/String;", &[])?
        .l()?;
    Ok(text(env, &name)?.unwrap_or_default())
}

/// The event log for one caller. A kept log keeps its guardian's lookbacks.
pub(super) struct EventLog {
    require: bool,
    guardian: Guardian,
}

impl EventLog {
    /// `require` turns a missing event log into an error instead of no usage.
    pub(super) fn new(require: bool) -> Self {
        Self {
            require,
            guardian: Guardian::default(),
        }
    }

    /// Foreground time per package from `start` to `end`.
    pub(super) fn usage(
        &mut self,
        env: &mut JNIEnv,
        context: &Obj,
        start: i64,
        end: i64,
    ) -> Result<Usage> {
        // A worker may scan many days: free each scan's service and cursor references.
        env.with_local_frame(16, |env| self.scan(env, context, start, end))
    }

    fn scan(&mut self, env: &mut JNIEnv, context: &Obj, start: i64, end: i64) -> Result<Usage> {
        let own = package_name(env, context)?;
        let manager = service(env, context, "usagestats")?;
        let Some(mut events) = Reader::query(env, &manager, start, end)? else {
            return if self.require {
                Err(missing("usage events"))
            } else {
                Ok(Usage::new())
            };
        };
        let mut sessions = Sessions::new(start);
        while let Some(e) = events.next(env)? {
            let package = e.package.unwrap_or_default();
            if package == own || is_dream(e.class.as_deref()) {
                continue;
            }
            let (guardian, require) = (&mut self.guardian, self.require);
            sessions.add(e.kind, package, e.class, e.time, |package, class, start| {
                guardian.test(env, &manager, require, (package, class), e.time, start)
            })?;
        }
        // An open left at the end of a finished day may close in the next day's log.
        if end <= now_ms() && !sessions.open.is_empty() {
            env.with_local_frame(8, |env| settle_opens(env, &manager, &mut sessions, end))?;
        }
        // Opens still unmatched here are dropped, still open or lost alike.
        Ok(sessions.usage())
    }
}

/// UsageReadCache: an empty success, a failure and no access stay distinct.
struct ReadCache {
    cached_at: i64,
    cached_day: i64,
    cached: Option<Reading>,
}

impl ReadCache {
    fn read<E>(
        &mut self,
        io: &mut E,
        now: i64,
        day: i64,
        granted: impl Fn(&mut E) -> bool,
        query: impl FnOnce(&mut E) -> Result<Usage>,
    ) -> Reading {
        if !granted(io) {
            self.cached = None;
            return Reading::NoAccess;
        }
        if let Some(reading) = &self.cached
            && self.scanned().fresh(now, day)
        {
            return reading.clone();
        }
        let result = query(io).map_or(Reading::Failed, |usage| Reading::Available(Arc::new(usage)));
        // A cache hit needs one permission check. A new scan also needs
        // this check after reading, since revocation can mimic an empty day.
        if !granted(io) {
            self.cached = None;
            return Reading::NoAccess;
        }
        self.cached = Some(result.clone());
        self.cached_at = now;
        self.cached_day = day;
        result
    }

    fn scanned(&self) -> ScanTime {
        ScanTime {
            at: self.cached_at,
            day: self.cached_day,
        }
    }
}

/// The day, zone, packages and clocks a kept guardian was made under, and its last scan.
#[derive(Clone)]
struct Stamp {
    day_start: i64,
    zone: String,
    packages: i64,
    created_wall: i64,
    created_elapsed: i64,
    last_wall: i64,
}

/// A kept lookback holds only on the same day and zone, with no clock step since
/// it was made, after a successful read. Android drops an uninstalled app's older
/// events, so a package change resets it too.
fn guardian_reusable(kept: &Stamp, last_ok: bool, now: &Stamp) -> bool {
    last_ok
        && now.day_start == kept.day_start
        && now.zone == kept.zone
        && now.packages == kept.packages
        && wellbeing::guardian_clocks(
            kept.day_start,
            kept.created_wall,
            kept.created_elapsed,
            kept.last_wall,
            now.created_wall,
            now.created_elapsed,
        )
}

struct Scan {
    // The lookback is the 24 h before midnight, so one guardian serves every scan of the day.
    kept: Option<(EventLog, Stamp)>,
    last_ok: bool,
}

impl Scan {
    fn today(&mut self, env: &mut JNIEnv, context: &Obj, packages: i64) -> Result<Usage> {
        let now = now_ms();
        let elapsed = env
            .call_static_method("android/os/SystemClock", "elapsedRealtime", "()J", &[])?
            .j()?;
        let day = day(env, now, 0, false)?;
        let fresh = Stamp {
            day_start: day.start,
            zone: day.zone,
            packages,
            created_wall: now,
            created_elapsed: elapsed,
            last_wall: now,
        };
        let reusable = self
            .kept
            .as_ref()
            .is_some_and(|(_, kept)| guardian_reusable(kept, self.last_ok, &fresh));
        let (mut log, stamp) = match self.kept.take() {
            Some((log, kept)) if reusable => (
                log,
                Stamp {
                    last_wall: now,
                    ..kept
                },
            ),
            _ => (EventLog::new(true), fresh),
        };
        self.last_ok = false;
        let usage = log.usage(env, context, day.start, day.end)?;
        self.kept = Some((log, stamp));
        self.last_ok = true;
        Ok(usage)
    }
}

struct Today {
    cache: ReadCache,
    scan: Scan,
}

// Process-wide like Kotlin's UsageStatsHelper: Home, the drawer, limits and the
// graph share one scan a minute. Only workers take the lock.
static TODAY: Mutex<Today> = Mutex::new(Today {
    cache: ReadCache {
        cached_at: 0,
        cached_day: i64::MIN,
        cached: None,
    },
    scan: Scan {
        kept: None,
        last_ok: false,
    },
});

/// Must run off the main thread.
pub(super) fn read_today(env: &mut JNIEnv, context: &Obj, packages: i64) -> Reading {
    timed_today(env, context, packages).0
}

// Preserve the scan's original age across Settings, the gate, Home and
// the drawer. Delivering an existing snapshot must never renew its minute.
fn timed_today(env: &mut JNIEnv, context: &Obj, packages: i64) -> (Reading, Option<ScanTime>) {
    let mut today = TODAY.lock().unwrap_or_else(PoisonError::into_inner);
    let Today { cache, scan } = &mut *today;
    let now = now_ms();
    let Ok(day) = day(env, now, 0, false) else {
        clear(env);
        return (Reading::Failed, None);
    };
    let reading = cache.read(
        env,
        now,
        day.start,
        |env| granted(env, context),
        |env| {
            scan.today(env, context, packages)
                .inspect_err(|_| clear(env))
        },
    );
    // A read that finds no access sends the next scan in cold.
    if reading == Reading::NoAccess {
        scan.last_ok = false;
        return (reading, None);
    }
    (reading, Some(cache.scanned()))
}

struct Completed {
    /// The wall clock less the time since boot, as of the last report.
    clock: i64,
    days: BTreeMap<i64, SharedUsage>,
}

// Completed days do not change, so the screen-time sheet keeps them for the process.
static COMPLETED: Mutex<Completed> = Mutex::new(Completed {
    clock: 0,
    days: BTreeMap::new(),
});

/// Android moves its usage log along with a changed clock, so the kept days no longer
/// match it. The clock's own small corrections do not count.
pub(super) fn check_clock(clock: i64) {
    let mut kept = COMPLETED.lock().unwrap_or_else(PoisonError::into_inner);
    if (clock - kept.clock).abs() > 1_000 {
        kept.days.clear();
    }
    kept.clock = clock;
}

pub(super) fn completed_day(
    day_start: i64,
    today_start: i64,
    scan: impl FnOnce() -> Result<Option<Usage>>,
) -> Result<Option<SharedUsage>> {
    if let Some(day) = COMPLETED
        .lock()
        .unwrap_or_else(PoisonError::into_inner)
        .days
        .get(&day_start)
    {
        return Ok(Some(day.clone()));
    }
    // A slow scan for one day must not block other report reads.
    let Some(scanned) = scan()? else {
        return Ok(None);
    };
    let mut kept = COMPLETED.lock().unwrap_or_else(PoisonError::into_inner);
    let days = &mut kept.days;
    let result = days
        .entry(day_start)
        .or_insert_with(|| Arc::new(scanned))
        .clone();
    if days.len() > COMPLETED_DAYS {
        // After a clock rollback the newest day may now be today or later: evict it first.
        if days
            .last_key_value()
            .is_some_and(|(&day, _)| day >= today_start)
        {
            days.pop_last();
        } else {
            days.pop_first();
        }
    }
    Ok(Some(result))
}

pub(super) fn epoch_day(env: &mut JNIEnv) -> Result<i64> {
    env.with_local_frame(2, |env| {
        let today = env
            .call_static_method("java/time/LocalDate", "now", "()Ljava/time/LocalDate;", &[])?
            .l()?;
        env.call_method(&today, "toEpochDay", "()J", &[])?.j()
    })
}

pub(super) struct Day {
    pub(super) start: i64,
    pub(super) end: i64,
    zone: String,
    /// Short weekday name, when asked for.
    pub(super) label: String,
}

/// The local calendar day `back` days before `now`, by the phone's calendar.
pub(super) fn day(env: &mut JNIEnv, now: i64, back: i32, label: bool) -> Result<Day> {
    const DAY_OF_YEAR: i32 = 6;
    env.with_local_frame(8, |env| {
        let calendar = env
            .call_static_method(
                "java/util/Calendar",
                "getInstance",
                "()Ljava/util/Calendar;",
                &[],
            )?
            .l()?;
        env.call_method(&calendar, "setTimeInMillis", "(J)V", &[now.into()])?;
        env.call_method(
            &calendar,
            "add",
            "(II)V",
            &[DAY_OF_YEAR.into(), (-back).into()],
        )?;
        let label = if label {
            let pattern = env.new_string("EEE")?;
            let locale = env
                .call_static_method(
                    "java/util/Locale",
                    "getDefault",
                    "()Ljava/util/Locale;",
                    &[],
                )?
                .l()?;
            let format = env.new_object(
                "java/text/SimpleDateFormat",
                "(Ljava/lang/String;Ljava/util/Locale;)V",
                &[(&pattern).into(), (&locale).into()],
            )?;
            let date = env
                .call_method(&calendar, "getTime", "()Ljava/util/Date;", &[])?
                .l()?;
            let label = env
                .call_method(
                    &format,
                    "format",
                    "(Ljava/util/Date;)Ljava/lang/String;",
                    &[(&date).into()],
                )?
                .l()?;
            text(env, &label)?.unwrap_or_default()
        } else {
            String::new()
        };
        // HOUR_OF_DAY, MINUTE, SECOND, MILLISECOND
        for field in [11, 12, 13, 14] {
            env.call_method(&calendar, "set", "(II)V", &[field.into(), 0.into()])?;
        }
        let start = env
            .call_method(&calendar, "getTimeInMillis", "()J", &[])?
            .j()?;
        env.call_method(&calendar, "add", "(II)V", &[DAY_OF_YEAR.into(), 1.into()])?;
        let end = env
            .call_method(&calendar, "getTimeInMillis", "()J", &[])?
            .j()?;
        let zone = env
            .call_method(&calendar, "getTimeZone", "()Ljava/util/TimeZone;", &[])?
            .l()?;
        let zone = env
            .call_method(&zone, "getID", "()Ljava/lang/String;", &[])?
            .l()?;
        Ok(Day {
            start,
            end,
            zone: text(env, &zone)?.unwrap_or_default(),
            label,
        })
    })
}

/// The usage-access app op.
pub(super) fn usage_allowed(env: &mut JNIEnv, context: &Obj) -> Result<bool> {
    let ops = service(env, context, "appops")?;
    let op = env.new_string("android:get_usage_stats")?;
    let uid = env
        .call_static_method("android/os/Process", "myUid", "()I", &[])?
        .i()?;
    let package = env
        .call_method(context, "getPackageName", "()Ljava/lang/String;", &[])?
        .l()?;
    let mode = env
        .call_method(
            &ops,
            "unsafeCheckOpNoThrow",
            "(Ljava/lang/String;ILjava/lang/String;)I",
            &[(&op).into(), uid.into(), (&package).into()],
        )?
        .i()?;
    Ok(mode == 0)
}

/// The usage-access app op. Any error reads as no access.
pub(super) fn granted(env: &mut JNIEnv, context: &Obj) -> bool {
    let check = env.with_local_frame(8, |env| usage_allowed(env, context));
    check.unwrap_or_else(|_| {
        clear(env);
        false
    })
}

/// formattedTimeSpent: the hour and minute parts shown, or None for "under a minute".
fn spent_parts(ms: i64) -> Option<[Option<i64>; 2]> {
    if (1..60_000).contains(&ms) {
        return None;
    }
    let total = ms / 60_000;
    let (hours, minutes) = (total / 60, total % 60);
    Some(if hours > 0 && minutes > 0 {
        [Some(hours), Some(minutes)]
    } else if hours > 0 {
        [Some(hours), None]
    } else {
        [None, Some(total)]
    })
}

/// CACHED_USAGE_STATS: "package=ms" pairs joined by commas.
fn parse_cached(csv: &str) -> Usage {
    csv.split(',')
        .filter_map(|pair| {
            let (package, ms) = pair.split_once('=')?;
            Some((package.to_owned(), ms.parse().ok()?))
        })
        .collect()
}

fn cached_csv(usage: &Usage) -> String {
    super::numbers_csv(usage.iter().map(|(k, v)| (k, *v)))
}

/// The saved weights' total, while they are from today.
fn saved_total(csv: &str, updated: i64, day_start: i64, now: i64) -> Option<i64> {
    (day_start..=now)
        .contains(&updated)
        .then(|| super::graph::sum(&parse_cached(csv)))
}

// Preserve the Kotlin CSV order on disk when it already holds these
// totals. Subsequent unchanged scans compare shared snapshots directly.
fn weights_changed(saved: Option<&SharedUsage>, csv: &str, today: &SharedUsage) -> bool {
    match saved {
        Some(known) => known != today,
        None => parse_cached(csv) != **today,
    }
}

/// The usage-access sheet, or one stacked over the open sheet (the limit picker's).
pub(super) fn usage_access(ui: &mut Ui, over_parent: bool) -> Result {
    use crate::sheet::Row;
    let granted = ui.usage_granted();
    let title = ui.s("usage_access");
    let body = if granted {
        ui.s("usage_access_granted_body")
    } else if ui.state.sdk >= 35 {
        // Android 15 also blocks this switch for an APK from a browser.
        crate::services::access_text(ui, "usage_access_limits_body", "\n\n")
    } else {
        ui.s("usage_access_limits_body")
    };
    let open = ui.s("usage_access_open_settings");
    let later = ui.s("not_now");
    super::open_sheet(ui, over_parent, |ui, sheet| {
        sheet.title(ui, &title)?;
        sheet.message(ui, &body)?;
        sheet.row(ui, Row::new(&open).primary(), super::open_usage_settings)?;
        sheet.row(ui, Row::new(&later).dimmed(), |_| Ok(()))?;
        Ok(())
    })
}

/// perAppScreenTime, else getCachedUsageStats: the last reading this activity got, or
/// the stored one before any has landed.
pub(crate) fn last_reading(ui: &Ui) -> SharedUsage {
    ui.state
        .calm
        .usage
        .today
        .clone()
        .unwrap_or_else(|| Arc::new(parse_cached(super::saved_csv(ui, "CACHED_USAGE_STATS"))))
}

/// An argument for a string resource's %n$s or %n$d.
pub(super) enum Arg<'a> {
    Text(&'a str),
    Number(i64),
}

impl<'j> Ui<'_, 'j> {
    /// Reads today's usage off the main thread, at most once a minute, then calls `done`.
    pub(crate) fn read_usage(
        &mut self,
        done: impl Fn(&mut Ui, Reading) -> Result + 'static,
    ) -> Result {
        let packages = crate::apps::package_stamp();
        self.background_work(
            move |env, context| Ok(timed_today(env, context, packages)),
            move |ui, (reading, scanned)| {
                // Access can also be revoked between the scan and this callback.
                let reading = if reading != Reading::NoAccess && !ui.usage_granted() {
                    Reading::NoAccess
                } else {
                    reading
                };
                let state = &mut ui.state.calm.usage;
                state.today = match &reading {
                    Reading::Available(usage) => Some(usage.clone()),
                    Reading::NoAccess => Some(SharedUsage::default()),
                    Reading::Failed => after_failure(state.today.take(), state.scanned, scanned),
                };
                state.scanned = if reading == Reading::NoAccess {
                    None
                } else {
                    scanned
                };
                done(ui, reading)
            },
        )
    }

    pub(crate) fn usage_granted(&mut self) -> bool {
        granted(self.env, self.activity)
    }

    /// Home's total for today from the last reading, or from the one saved earlier
    /// today while a restarted launcher waits for its first scan. None without either.
    pub(crate) fn usage_total(&mut self) -> Option<i64> {
        use crate::prefs::Value;
        if let Some(today) = &self.state.calm.usage.today {
            return Some(super::graph::sum(today));
        }
        let now = now_ms();
        let today = day(self.env, now, 0, false)
            .inspect_err(|_| clear(self.env))
            .ok()?;
        let Some(Value::Long(updated)) = self.state.prefs.values.get("SCREEN_TIME_LAST_UPDATED")
        else {
            return None;
        };
        let csv = super::saved_csv(self, "CACHED_USAGE_STATS");
        saved_total(csv, *updated, today.start, now)
    }

    /// Reuse the grant check from this render. The worker and its delivery still
    /// check access independently in case the permission changes mid-scan.
    pub(crate) fn refresh_usage_if_granted(
        &mut self,
        granted: bool,
        done: impl Fn(&mut Ui) -> Result + 'static,
    ) -> Result {
        if !granted {
            return Ok(());
        }
        let now = now_ms();
        let state = &self.state.calm.usage;
        if let Some(scanned) = state.scanned
            && scanned.fresh(now, day(self.env, now, 0, false)?.start)
        {
            return Ok(());
        }
        let before = state.today.clone();
        self.read_usage(move |ui, reading| {
            use crate::prefs::Value;
            let today = ui.state.calm.usage.today.clone();
            // A failed read has no weights to save.
            if reading != Reading::Failed {
                let today = today.clone().unwrap_or_default();
                // Keep the persisted timestamp with the weights it describes.
                // Idle Home ticks need no disk writes.
                let state = &ui.state.calm.usage;
                if weights_changed(
                    state.saved.as_ref(),
                    super::saved_csv(ui, "CACHED_USAGE_STATS"),
                    &today,
                ) {
                    let timestamp = state.scanned.map_or(now, |scan| scan.at);
                    ui.set_group([
                        ("SCREEN_TIME_LAST_UPDATED", Value::Long(timestamp)),
                        ("CACHED_USAGE_STATS", Value::String(cached_csv(&today))),
                    ])?;
                }
                ui.state.calm.usage.saved = Some(today);
            }
            if before == today {
                return Ok(());
            }
            done(ui)
        })
    }

    /// A duration in the phone's language, as the app shows it: "1h 5m", "12 Min.".
    pub(crate) fn time_spent(&mut self, ms: i64) -> Result<String> {
        match spent_parts(ms) {
            None => {
                let minute = self.measures(false, [None, Some(1)])?;
                self.format("time_spent_under", &[Arg::Text(&minute)])
            }
            Some(parts) => self.measures(false, parts),
        }
    }

    /// What TalkBack reads for Home's screen-time total: "1m" reads as one metre.
    pub(crate) fn screen_time_description(&mut self, ms: i64) -> Result<String> {
        let [hours, minutes] = wellbeing::spoken_time(ms);
        if hours < 0 && minutes < 0 {
            return Ok(self.s("a11y_screen_time_under_minute"));
        }
        let duration = self.measures(
            true,
            [
                (hours >= 0).then_some(hours),
                (minutes >= 0).then_some(minutes),
            ],
        )?;
        self.format("a11y_screen_time_today", &[Arg::Text(&duration)])
    }

    /// The same for one day of the graph.
    pub(super) fn spoken_day(&mut self, ms: i64) -> Result<String> {
        match spent_parts(ms) {
            None => Ok(self.s("screen_time_a11y_under_minute")),
            Some(parts) => self.measures(true, parts),
        }
    }

    /// BadHabitDialogs.showUsageAccessSheet. Without the grant it says what the access
    /// is for, with it what revoking in Android switches off.
    pub(crate) fn usage_access_sheet(&mut self) -> Result {
        usage_access(self, false)
    }

    pub(super) fn locale(&mut self) -> Result<Obj<'j>> {
        let activity = self.activity;
        // Callers format in loops: keep only the Locale, not the objects on the way.
        self.env.with_local_frame_returning_local(4, |env| {
            let resources = env
                .call_method(
                    activity,
                    "getResources",
                    "()Landroid/content/res/Resources;",
                    &[],
                )?
                .l()?;
            let configuration = env
                .call_method(
                    &resources,
                    "getConfiguration",
                    "()Landroid/content/res/Configuration;",
                    &[],
                )?
                .l()?;
            let locales = env
                .call_method(
                    &configuration,
                    "getLocales",
                    "()Landroid/os/LocaleList;",
                    &[],
                )?
                .l()?;
            env.call_method(&locales, "get", "(I)Ljava/util/Locale;", &[0.into()])?
                .l()
        })
    }

    /// getString(id, args...): Java's formatter in the resources' locale, digits included.
    pub(super) fn format(&mut self, key: &str, args: &[Arg]) -> Result<String> {
        let template = self.s(key);
        let locale = self.locale()?;
        let env = &mut *self.env;
        env.with_local_frame(8 + 2 * args.len() as i32, |env| {
            let values =
                env.new_object_array(args.len() as i32, "java/lang/Object", JObject::null())?;
            for (i, arg) in args.iter().enumerate() {
                let value = match arg {
                    Arg::Text(text) => JObject::from(env.new_string(text)?),
                    Arg::Number(n) => env
                        .call_static_method(
                            "java/lang/Long",
                            "valueOf",
                            "(J)Ljava/lang/Long;",
                            &[(*n).into()],
                        )?
                        .l()?,
                };
                env.set_object_array_element(&values, i as i32, value)?;
            }
            let template = env.new_string(&template)?;
            let result = env
                .call_static_method(
                    "java/lang/String",
                    "format",
                    "(Ljava/util/Locale;Ljava/lang/String;[Ljava/lang/Object;)Ljava/lang/String;",
                    &[(&locale).into(), (&template).into(), (&values).into()],
                )?
                .l()?;
            Ok(text(env, &result)?.unwrap_or_default())
        })
    }

    /// ICU MeasureFormat over the present parts of [hours, minutes].
    fn measures(&mut self, wide: bool, parts: [Option<i64>; 2]) -> Result<String> {
        let locale = self.locale()?;
        let env = &mut *self.env;
        env.with_local_frame(16, |env| {
            let width = env
                .get_static_field(
                    "android/icu/text/MeasureFormat$FormatWidth",
                    if wide { "WIDE" } else { "NARROW" },
                    "Landroid/icu/text/MeasureFormat$FormatWidth;",
                )?
                .l()?;
            let format = env
                .call_static_method(
                    "android/icu/text/MeasureFormat",
                    "getInstance",
                    "(Ljava/util/Locale;Landroid/icu/text/MeasureFormat$FormatWidth;)Landroid/icu/text/MeasureFormat;",
                    &[(&locale).into(), (&width).into()],
                )?
                .l()?;
            let present: Vec<_> = parts
                .into_iter()
                .zip(["HOUR", "MINUTE"])
                .filter_map(|(value, unit)| Some((value?, unit)))
                .collect();
            let measures = env.new_object_array(
                present.len() as i32,
                "android/icu/util/Measure",
                JObject::null(),
            )?;
            for (i, (value, unit)) in present.into_iter().enumerate() {
                let measure = super::measure(env, value, unit)?;
                env.set_object_array_element(&measures, i as i32, measure)?;
            }
            let result = env
                .call_method(
                    &format,
                    "formatMeasures",
                    "([Landroid/icu/util/Measure;)Ljava/lang/String;",
                    &[(&measures).into()],
                )?
                .l()?;
            Ok(text(env, &result)?.unwrap_or_default())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_copy_events_that_can_change_a_session_or_lookback() {
        let tracked: Vec<_> = (0..=64).filter(|&kind| tracks_session(kind)).collect();
        assert_eq!(tracked, [1, 2, 3, 4, 23, 26, 27]);
    }

    fn map(entries: &[(&str, i64)]) -> Usage {
        entries.iter().map(|&(k, v)| (k.to_owned(), v)).collect()
    }

    fn replay_log(start: i64, events: &[(i32, &str, Option<&str>, i64)], guardian: bool) -> Usage {
        let mut sessions = Sessions::new(start);
        for &(kind, package, class, time) in events {
            sessions
                .add(
                    kind,
                    package.into(),
                    class.map(str::to_owned),
                    time,
                    |_, _, _| Ok(guardian),
                )
                .unwrap();
        }
        sessions.usage()
    }

    #[test]
    fn sessions_follow_the_kotlin_goldens() {
        let main = Some("a.Main");
        assert_eq!(
            replay_log(
                1000,
                &[(RESUMED, "a", main, 1100), (PAUSED, "a", main, 1300)],
                false
            ),
            map(&[("a", 200)])
        );
        // An open left at the end is dropped.
        assert_eq!(
            replay_log(1000, &[(RESUMED, "a", main, 1100)], false),
            map(&[])
        );
        // A true unmatched close counts from the query start, a faulty one is dropped.
        assert_eq!(
            replay_log(1000, &[(PAUSED, "a", main, 1050)], true),
            map(&[("a", 50)])
        );
        assert_eq!(
            replay_log(1000, &[(PAUSED, "a", main, 1050)], false),
            map(&[])
        );
        // A close after the package was seen never asks the guardian.
        assert_eq!(
            replay_log(
                1000,
                &[
                    (RESUMED, "a", Some("a.Other"), 1100),
                    (PAUSED, "a", main, 1200)
                ],
                true
            ),
            map(&[])
        );
        // A startup moves the query start for later unmatched closes.
        assert_eq!(
            replay_log(
                1000,
                &[(STARTUP, "android", None, 1500), (STOPPED, "b", main, 1600)],
                true
            ),
            map(&[("b", 100)])
        );
    }

    #[test]
    fn an_app_open_over_midnight_counts_once_when_it_pauses_and_stops() {
        let film = Some("a.Film");
        assert_eq!(
            replay_log(
                1000,
                &[(PAUSED, "a", film, 3700), (STOPPED, "a", film, 3750)],
                true
            ),
            map(&[("a", 2700)])
        );
        // The time after a reopen is added as usual.
        assert_eq!(
            replay_log(
                1000,
                &[
                    (PAUSED, "a", film, 3700),
                    (STOPPED, "a", film, 3750),
                    (RESUMED, "a", film, 5000),
                    (PAUSED, "a", film, 5100),
                    (STOPPED, "a", film, 5150),
                ],
                true
            ),
            map(&[("a", 2800)])
        );
        // The screen left just before midnight stops just after it, under the film.
        assert_eq!(
            replay_log(
                1000,
                &[
                    (STOPPED, "a", Some("a.List"), 1010),
                    (PAUSED, "a", film, 3700),
                    (STOPPED, "a", film, 3750),
                ],
                true
            ),
            map(&[("a", 2700)])
        );
        // Each app and each boot starts again.
        assert_eq!(
            replay_log(
                1000,
                &[
                    (PAUSED, "a", film, 1100),
                    (PAUSED, "b", film, 1200),
                    (STOPPED, "a", film, 1300),
                    (STARTUP, "android", None, 2000),
                    (PAUSED, "a", film, 2050),
                    (STOPPED, "a", film, 2060),
                ],
                true
            ),
            map(&[("a", 150), ("b", 200)])
        );
    }

    #[test]
    fn a_second_screen_open_over_midnight_counts_from_midnight() {
        // Today starts at 1000. The real lookback answers for what came before.
        let today = |before: &[(i32, &str, i64)], after: &[(i32, &str, i64)]| {
            let mut lookback = Lookback::new();
            for &(kind, class, time) in before {
                lookback
                    .add(kind, Some("a".into()), Some(class.into()), time)
                    .unwrap();
            }
            let mut sessions = Sessions::new(1000);
            for &(kind, class, time) in after {
                sessions
                    .add(
                        kind,
                        "a".into(),
                        Some(class.into()),
                        time,
                        |package, class, _| lookback.was_open(Some(package), class, time),
                    )
                    .unwrap();
            }
            sessions.usage()
        };
        // Android stops the list only once the chat over it is open.
        let to_chat = [
            (RESUMED, "List", 800),
            (PAUSED, "List", 900),
            (RESUMED, "Chat", 901),
            (STOPPED, "List", 910),
        ];
        let leave_chat = [(PAUSED, "Chat", 1200), (STOPPED, "Chat", 1210)];
        assert_eq!(today(&to_chat, &leave_chat), map(&[("a", 200)]));
        // The list stops after midnight, which ends nothing.
        assert_eq!(
            today(
                &to_chat[..3],
                &[(STOPPED, "List", 1005), leave_chat[0], leave_chat[1]]
            ),
            map(&[("a", 200)])
        );
        // Back on the list before midnight.
        let mut back = to_chat.to_vec();
        back.extend([(PAUSED, "Chat", 950), (RESUMED, "List", 951)]);
        assert_eq!(
            today(
                &back,
                &[
                    (STOPPED, "Chat", 1005),
                    (PAUSED, "List", 1100),
                    (STOPPED, "List", 1105)
                ]
            ),
            map(&[("a", 100)])
        );
        // Left before midnight, with only the stop after it.
        let mut left = to_chat.to_vec();
        left.push((PAUSED, "Chat", 990));
        assert_eq!(today(&left, &leave_chat[1..]), map(&[]));
    }

    /// A finished day from 1000 to 2000, then the start of the next one.
    fn settled_log(
        today: &[(i32, &str, Option<&str>, i64)],
        next: &[(i32, &str, Option<&str>)],
    ) -> (Usage, usize) {
        let mut sessions = Sessions::new(1000);
        for &(kind, package, class, time) in today {
            sessions
                .add(
                    kind,
                    package.into(),
                    class.map(str::to_owned),
                    time,
                    |_, _, _| Ok(false),
                )
                .unwrap();
        }
        let mut read = 0;
        if !sessions.open.is_empty() {
            for &(kind, package, class) in next {
                read += 1;
                if !sessions.settle(kind, package, &class.map(str::to_owned), 2000) {
                    break;
                }
            }
        }
        (sessions.usage(), read)
    }

    #[test]
    fn a_finished_day_keeps_the_evening_of_an_app_open_over_midnight() {
        let film = Some("a.Film");
        let evening = [(RESUMED, "a", film, 1400)];
        // Other apps say nothing about it, and nothing is read past its close.
        assert_eq!(
            settled_log(
                &evening,
                &[
                    (RESUMED, "b", film),
                    (PAUSED, "a", film),
                    (STOPPED, "a", film)
                ]
            ),
            (map(&[("a", 600)]), 2)
        );
        // A reopen or a boot first: the close was lost.
        assert_eq!(
            settled_log(&evening, &[(RESUMED, "a", film), (PAUSED, "a", film)]),
            (map(&[]), 1)
        );
        assert_eq!(
            settled_log(&evening, &[(STARTUP, "android", None), (PAUSED, "a", film)]),
            (map(&[]), 1)
        );
        // Never closed in the log.
        assert_eq!(
            settled_log(&evening, &[(RESUMED, "b", film)]),
            (map(&[]), 1)
        );
        // The screen under it stops late, and both add up to one evening.
        assert_eq!(
            settled_log(
                &[
                    (RESUMED, "a", Some("a.List"), 1200),
                    (PAUSED, "a", Some("a.List"), 1400),
                    (RESUMED, "a", film, 1400),
                ],
                &[(STOPPED, "a", Some("a.List")), (PAUSED, "a", film)]
            ),
            (map(&[("a", 800)]), 2)
        );
        // Two screens side by side share the time.
        assert_eq!(
            settled_log(
                &[
                    (RESUMED, "a", film, 1400),
                    (RESUMED, "a", Some("a.Chat"), 1500)
                ],
                &[(PAUSED, "a", film), (PAUSED, "a", Some("a.Chat"))]
            ),
            (map(&[("a", 600)]), 2)
        );
        // Closed, or cut by a shutdown: the next day is not read at all.
        for last in [(PAUSED, "a", film, 1700), (SHUTDOWN, "android", None, 1700)] {
            assert_eq!(
                settled_log(&[evening[0], last], &[(PAUSED, "a", film)]),
                (map(&[("a", 300)]), 0)
            );
        }
    }

    #[test]
    fn repeated_apps_keep_their_ids_and_distinguish_missing_and_empty_classes() {
        let usage = replay_log(
            1_000,
            &[
                (RESUMED, "first", None, 1_001),
                (PAUSED, "first", Some(""), 1_007),
                (PAUSED, "first", None, 1_011),
                (RESUMED, "second", Some("main"), 1_012),
                (STOPPED, "second", Some("main"), 1_020),
                (STARTUP, "android", None, 1_025),
                (RESUMED, "first", Some("main"), 1_030),
                (PAUSED, "first", Some("main"), 1_050),
            ],
            false,
        );
        assert_eq!(usage, map(&[("first", 30), ("second", 8)]));
    }

    #[test]
    fn the_guardian_sees_the_query_start_of_the_current_boot() {
        let mut sessions = Sessions::new(1000);
        let mut asked = Vec::new();
        for (kind, time) in [(PAUSED, 1050), (STARTUP, 1100), (PAUSED, 1200)] {
            sessions
                .add(kind, "a".into(), None, time, |package, _, start| {
                    assert_eq!(package, "a");
                    asked.push(start);
                    Ok(false)
                })
                .unwrap();
        }
        assert_eq!(asked, [1000, 1100]);
    }

    #[test]
    fn lookback_answers_by_package_across_batches() {
        let mut lookback = Lookback::new();
        for i in 0..1200 {
            lookback
                .add(RESUMED, Some(format!("p{i}")), None, 1)
                .unwrap();
        }
        for i in 0..12_000 {
            lookback
                .add(PAUSED, Some(format!("p{}", i % 800)), None, 2)
                .unwrap();
        }
        for i in 0..400 {
            lookback
                .add(STOPPED, Some(format!("p{i}")), None, 3)
                .unwrap();
        }
        for i in 0..1200 {
            let p = format!("p{i}");
            assert_eq!(lookback.was_open(Some(&p), None, 2).unwrap(), i >= 400);
            assert_eq!(lookback.was_open(Some(&p), None, 3).unwrap(), i >= 800);
        }
    }

    #[test]
    fn lookback_resets_only_at_a_startup_that_is_not_a_dream() {
        let mut lookback = Lookback::new();
        lookback.add(RESUMED, Some("a".into()), None, 1).unwrap();
        lookback
            .add(
                STARTUP,
                Some("android".into()),
                Some("android.service.dreams.DreamActivity".into()),
                2,
            )
            .unwrap();
        assert!(lookback.was_open(Some("a"), None, 5).unwrap());
        lookback
            .add(STARTUP, Some("android".into()), None, 3)
            .unwrap();
        assert!(!lookback.was_open(Some("a"), None, 5).unwrap());
        lookback.add(RESUMED, None, None, 4).unwrap();
        assert!(lookback.was_open(None, None, 5).unwrap());
    }

    #[test]
    fn empty_success_and_failure_remain_distinct_in_cache() {
        let mut cache = ReadCache {
            cached_at: 0,
            cached_day: i64::MIN,
            cached: None,
        };
        let mut calls = 0;
        let yes = |_: &mut i32| true;
        let success = cache.read(&mut calls, 100, 2, yes, |c| {
            *c += 1;
            Ok(Usage::new())
        });
        assert_eq!(success, Reading::Available(SharedUsage::default()));
        let cached = cache.read(&mut calls, 101, 2, yes, |_| panic!("should use cache"));
        assert_eq!(cached, success);
        assert_eq!(calls, 1);
        let failed = cache.read(&mut calls, 70_000, 2, yes, |_| Err(missing("test")));
        assert_eq!(failed, Reading::Failed);
        assert_eq!(
            cache.read(&mut calls, 70_001, 2, yes, |_| panic!("retain failure")),
            failed
        );
        assert_eq!(
            cache.read(&mut calls, 140_001, 2, yes, |_| Ok(map(&[("app", 12)]))),
            Reading::Available(Arc::new(map(&[("app", 12)])))
        );
        // A new day never serves yesterday's reading.
        assert_eq!(
            cache.read(&mut calls, 140_002, 3, yes, |_| Ok(map(&[]))),
            Reading::Available(SharedUsage::default())
        );
    }

    #[test]
    fn readers_share_a_snapshot_until_expiry_and_keep_it_after_rollover() {
        let mut cache = ReadCache {
            cached_at: 0,
            cached_day: i64::MIN,
            cached: None,
        };
        let mut granted = true;
        let access = |g: &mut bool| *g;
        let available = |reading| match reading {
            Reading::Available(map) => map,
            _ => panic!("missing usage"),
        };
        let first = available(cache.read(&mut granted, 100, 2, access, |_| Ok(map(&[("a", 9)]))));
        let again = available(cache.read(&mut granted, 60_100, 2, access, |_| {
            panic!("unexpected scan")
        }));
        assert!(Arc::ptr_eq(&first, &again));
        granted = false;
        assert_eq!(
            cache.read(&mut granted, 60_100, 2, access, |_| panic!()),
            Reading::NoAccess
        );
        granted = true;
        let later =
            available(cache.read(&mut granted, 60_101, 2, access, |_| Ok(map(&[("a", 20)]))));
        let next = available(cache.read(&mut granted, 60_102, 3, access, |_| Ok(Usage::new())));
        assert_eq!(first["a"], 9);
        assert_eq!(later["a"], 20);
        assert!(next.is_empty());
    }

    #[test]
    fn cached_delivery_keeps_the_original_minute_and_day() {
        let mut cache = ReadCache {
            cached_at: 0,
            cached_day: i64::MIN,
            cached: None,
        };
        let mut calls = 0;
        let granted = |n: &mut usize| {
            *n += 1;
            true
        };
        let _ = cache.read(&mut calls, 100, 8, granted, |_| Ok(Usage::new()));
        assert_eq!(calls, 2);
        let _ = cache.read(&mut calls, 59_100, 8, granted, |_| {
            panic!("already scanned")
        });
        assert_eq!(calls, 3);
        let scan = cache.scanned();
        assert!(scan.fresh(60_100, 8));
        assert!(!scan.fresh(60_101, 8));
        assert!(!scan.fresh(59_101, 9));
        assert!(!scan.fresh(99, 8));
        assert_eq!(
            cache.read(&mut calls, 59_101, 8, |_| false, |_| panic!()),
            Reading::NoAccess
        );
        assert!(cache.cached.is_none());
        let next = cache.read(&mut calls, 59_102, 8, granted, |_| Ok(map(&[("a", 30)])));
        assert_eq!(next, Reading::Available(Arc::new(map(&[("a", 30)]))));
        assert_eq!(calls, 5);
    }

    #[test]
    fn a_failed_read_keeps_only_a_reading_of_the_same_day() {
        let reading = Some(Arc::new(map(&[("a", 9)])));
        let at = |at, day| Some(ScanTime { at, day });
        assert_eq!(
            after_failure(reading.clone(), at(100, 2), at(70_000, 2)),
            reading
        );
        assert_eq!(
            after_failure(reading.clone(), at(100, 2), at(70_000, 3)),
            None
        );
        assert_eq!(after_failure(reading.clone(), None, at(70_000, 2)), None);
        assert_eq!(after_failure(reading, at(100, 2), None), None);
        assert_eq!(after_failure(None, at(100, 2), at(70_000, 2)), None);
    }

    #[test]
    fn a_saved_total_stands_in_only_on_its_own_day() {
        let saved = |updated| saved_total("a=5,b=9", updated, 1000, 3000);
        assert_eq!(saved(1000), Some(14));
        assert_eq!(saved(3000), Some(14));
        assert_eq!(saved(999), None);
        // The clock moved back since.
        assert_eq!(saved(3001), None);
    }

    #[test]
    fn idle_refresh_preserves_weights_but_a_gate_only_read_does_not_save_them() {
        let initial = Arc::new(map(&[("a", 1), ("b", 2)]));
        assert!(!weights_changed(None, "b=2,a=1", &initial));
        assert!(!weights_changed(Some(&initial), "", &initial));
        let changed = Arc::new(map(&[("b", 9)]));
        assert!(weights_changed(Some(&initial), "a=1,b=2", &changed));
        assert!(weights_changed(None, "a=1,b=2", &changed));
        assert!(!weights_changed(Some(&changed), "b=9", &changed));
        assert!(weights_changed(
            Some(&changed),
            "b=9",
            &SharedUsage::default()
        ));
        assert!(!weights_changed(None, "", &SharedUsage::default()));
    }

    #[test]
    fn revoked_during_query_cannot_become_zero_or_populate_cache() {
        let mut cache = ReadCache {
            cached_at: 0,
            cached_day: i64::MIN,
            cached: None,
        };
        let mut granted = true;
        let access = |g: &mut bool| *g;
        let revoked = cache.read(&mut granted, 100, 2, access, |g| {
            *g = false;
            Ok(Usage::new())
        });
        assert_eq!(revoked, Reading::NoAccess);
        granted = true;
        assert_eq!(
            cache.read(&mut granted, 101, 2, access, |_| Ok(map(&[("app", 5)]))),
            Reading::Available(Arc::new(map(&[("app", 5)])))
        );
        granted = false;
        assert_eq!(
            cache.read(&mut granted, 102, 2, access, |_| panic!()),
            Reading::NoAccess
        );
    }

    #[test]
    fn kept_guardian_needs_same_day_zone_packages_and_clocks() {
        let kept = Stamp {
            day_start: 0,
            zone: "Europe/Tallinn".into(),
            packages: 1,
            created_wall: 300_000,
            created_elapsed: 100,
            last_wall: 300_000,
        };
        let now = Stamp {
            created_wall: 302_000,
            created_elapsed: 2100,
            last_wall: 302_000,
            ..kept.clone()
        };
        assert!(guardian_reusable(&kept, true, &now));
        assert!(!guardian_reusable(&kept, false, &now));
        for changed in [
            Stamp {
                day_start: 1,
                ..now.clone()
            },
            Stamp {
                zone: "UTC".into(),
                ..now.clone()
            },
            Stamp {
                packages: 2,
                ..now.clone()
            },
            Stamp {
                created_elapsed: 5000,
                ..now.clone()
            },
        ] {
            assert!(!guardian_reusable(&kept, true, &changed));
        }
    }

    #[test]
    fn completed_days_keep_thirteen_and_evict_a_future_day_first() {
        let scan = |day: i64| move || Ok(Some(map(&[("maps", day)])));
        let base = 1_000_000 * DAY_MS;
        // A revocation racing the scan must not poison this day's next read.
        assert_eq!(completed_day(base, base + 13, || Ok(None)).unwrap(), None);
        for day in 0..13 {
            completed_day(base + day, base + 13, scan(base + day)).unwrap();
        }
        assert_eq!(
            completed_day(base, base + 13, || panic!("cached")).unwrap(),
            Some(Arc::new(map(&[("maps", base)])))
        );
        // A fourteenth day pushes out the oldest.
        completed_day(base + 13, base + 14, scan(base + 13)).unwrap();
        // After a clock rollback the newest day is today, so it goes before the oldest.
        let mut rescanned = false;
        completed_day(base, base + 13, || {
            rescanned = true;
            Ok(Some(map(&[])))
        })
        .unwrap();
        assert!(rescanned);
        let kept = |day: i64| COMPLETED.lock().unwrap().days.contains_key(&day);
        assert!(kept(base) && !kept(base + 13));
        // A clock set to another day moves Android's log, unlike a small correction.
        check_clock(5 * DAY_MS);
        completed_day(base, base + 13, scan(base)).unwrap();
        check_clock(5 * DAY_MS + 900);
        assert!(kept(base));
        check_clock(4 * DAY_MS);
        assert!(!kept(base));
    }

    #[test]
    fn time_spent_parts_match_formatted_time_spent() {
        assert_eq!(spent_parts(0), Some([None, Some(0)]));
        assert_eq!(spent_parts(59_999), None);
        assert_eq!(spent_parts(60_000), Some([None, Some(1)]));
        assert_eq!(spent_parts(3_600_000), Some([Some(1), None]));
        assert_eq!(spent_parts(3_900_000), Some([Some(1), Some(5)]));
        assert_eq!(spent_parts(-120_000), Some([None, Some(-2)]));
    }

    #[test]
    fn cached_usage_round_trips_and_skips_broken_pairs() {
        let usage = map(&[("a.b", 5), ("c", 0)]);
        assert_eq!(parse_cached(&cached_csv(&usage)), usage);
        assert_eq!(parse_cached("x=1,broken,y=z,=3"), map(&[("x", 1), ("", 3)]));
        assert_eq!(parse_cached(""), map(&[]));
    }
}
