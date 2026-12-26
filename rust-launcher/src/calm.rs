//! Wellbeing: the launch gate, Focus mode, app limits, the mindful pause and
//! system grayscale. The Kotlin app on release/6.3 (ui/BadHabitDialogs,
//! FocusModeDialog, ScreenTimeLimitDialog, GrayscaleSheet and helper/) is the
//! specification.
mod focus;
mod gate;
mod graph;
mod grayscale;
pub(crate) use focus::{is_24h, time_format};
#[cfg(feature = "full")]
pub(crate) use grayscale::paired;
mod limits;
pub(crate) mod usage;

use crate::{App, Obj, Result, Ui, prefs::Value};
use jni::{JNIEnv, errors::Error, objects::JValue};
use std::collections::BTreeMap;

const PREFS: &str = "com.parem.launcher";

// View ids for the wellbeing sheets.
const ID_PAUSE_ROW: i32 = 7001;

const ID_FOCUS_ALLOWED: i32 = 7020;
const ID_FOCUS_TOGGLE: i32 = 7021;
const ID_FOCUS_WINDOWS: i32 = 7022;

const ID_FOCUS_WARNING: i32 = 7024;
const ID_FOCUS_DAY: i32 = 7030;
const ID_GRAY_URL: i32 = 7040;
const ID_GRAY_TOGGLE: i32 = 7041;
#[derive(Default)]
pub(crate) struct State {
    pub(crate) usage: usage::State,
    /// Bumped per mindful pause, so an old countdown never drives a newer row.
    pause: u64,
    /// The grant sheet while it is open.
    grant: Option<Grant>,
    /// The app whose grayscale setup sent the user to Android, and the step's check.
    setup: Option<(String, Granted)>,
    serial: u64,
    last_pause: i64,
}

/// Whether Android now gives what a setup step asked for.
type Granted = fn(&mut Ui) -> bool;

struct Grant {
    sheet: u64,
    /// The one pending poll; a resume or "Check again" replaces it.
    tick: u64,
    /// A repair, or a grant for an app mark: never turns "Now" on.
    recovery: bool,
    /// The package whose menu row asked, so setup carries on for that app.
    app: Option<String>,
}

/// The focus-end job: turns grayscale off again when a focus session runs out while the
/// launcher is not in front. There may be no activity, so it works from a bare context.
pub(crate) fn focus_ended(env: &mut JNIEnv, context: &Obj) -> Result {
    grayscale::focus_ended(env, context)
}

/// AppOpenCounter.increment for callers without an activity. Same file, same day
/// rollover as `Ui::record_open`, which reads the file too, so neither loses a count.
pub(crate) fn record_open(env: &mut JNIEnv, context: &Obj, package: &str) -> Result {
    limits::record_open(env, context, package, None)
}

impl<'j> Ui<'_, 'j> {
    /// Home's "Focus for 25 min" action and gesture.
    pub(crate) fn quick_focus(&mut self) -> Result {
        focus::quick(self)
    }
    /// Home's "Manual grayscale on/off" action and gesture.
    pub(crate) fn grayscale(&mut self) -> Result {
        grayscale::quick(self)
    }
    /// Whether the home quick menu offers "Manual grayscale on/off".
    pub(crate) fn grayscale_granted(&mut self) -> bool {
        let granted = grayscale::granted(self.env, self.activity);
        or_clear(self.env, granted, false)
    }
    pub(crate) fn focus_status(&mut self) -> Result<Option<String>> {
        focus::status(self)
    }
    pub(crate) fn focus_settings(&mut self) -> Result {
        focus::sheet(self)
    }
    pub(crate) fn grayscale_settings(&mut self) -> Result {
        grayscale::sheet(self)
    }
    pub(crate) fn limit_settings(&mut self) -> Result {
        limits::sheet(self)
    }
    /// Values of the Calm settings rows. The bool asks for the accent colour.
    pub(crate) fn focus_row(&mut self) -> String {
        focus::row(self)
    }
    pub(crate) fn grayscale_row(&mut self) -> (String, bool) {
        grayscale::row(self)
    }
    pub(crate) fn limits_row(&mut self) -> (String, bool) {
        limits::row(self)
    }
    /// Activity onResume. Also the home resume: expired focus and grey heal here.
    pub(crate) fn resume_calm(&mut self) -> Result {
        grayscale::resume(self)
    }
    /// Home shown again inside the activity (from the drawer or settings), as
    /// HomeFragment.onResume: an expired session is cleaned up and grey heals.
    pub(crate) fn home_calm(&mut self) -> Result {
        focus::check_and_expire(self)?;
        grayscale::reconcile(self)
    }
    /// Activity onStart, onPause and onStop: the "after a limit" trigger and the
    /// per-app grayscale watch depend on them.
    pub(crate) fn start_calm(&mut self) -> Result {
        grayscale::started(self)
    }
    pub(crate) fn pause_calm(&mut self) {
        self.state.calm.last_pause = crate::now_ms();
    }
    pub(crate) fn stop_calm(&mut self) -> Result {
        grayscale::stopped(self)
    }
    /// The app menu's "Time limit" row.
    pub(crate) fn limit(&mut self, app: &App) -> Result {
        limits::from_menu(self, &app.package)
    }
    /// The app menu's "Mindful pause" row: toggles the pause.
    pub(crate) fn pause_app(&mut self, app: &App) -> Result {
        let on = limits::has_pause(self, &app.package);
        limits::set_pause(self, &app.package, !on)
    }
    /// Summary of the "Time limit" row, check state of "Mindful pause", and
    /// whether the app has either.
    pub(crate) fn limit_label(&mut self, app: &App) -> Result<String> {
        limits::label(self, &app.package)
    }
    pub(crate) fn pausing(&mut self, app: &App) -> bool {
        limits::has_pause(self, &app.package)
    }
    pub(crate) fn gated(&mut self, app: &App) -> bool {
        limits::limit(self, &app.package).is_some() || limits::has_pause(self, &app.package)
    }
    /// The app menu's "Grayscale" row and its summary (On, Off or Set up).
    pub(crate) fn grayscale_app(&mut self, app: &App) -> Result {
        grayscale::toggle_app(self, &app.package)
    }
    pub(crate) fn grayscale_app_label(&mut self, app: &App) -> String {
        grayscale::app_label(self, &app.package)
    }
    /// After an app or shortcut launch that worked, never for a Private Space app: the
    /// counts sit in the main prefs file, which a device transfer copies.
    pub(crate) fn record_open(&mut self, package: &str) -> Result {
        limits::record_open(
            self.env,
            self.activity,
            package,
            Some(&mut self.state.prefs),
        )
    }
    /// After an app launch that worked, any profile, not a shortcut: a marked app goes
    /// grey before it draws.
    pub(crate) fn app_started(&mut self, package: &str) -> Result {
        grayscale::app_started(self, package)
    }
    /// Today's launch counts by package, for the drawer.
    pub(crate) fn open_counts(&mut self) -> Result<BTreeMap<String, i32>> {
        limits::open_counts(self)
    }
    /// Gates a launch with no App at hand: web targets, gesture letters.
    pub(crate) fn gate_package(
        &mut self,
        package: &str,
        f: impl Fn(&mut Ui) -> Result + 'static,
    ) -> Result {
        gate::gate(self, None, package, std::rc::Rc::new(f))
    }
    /// Gates an app launch. A copy in another profile keeps its pause but gets
    /// no limit check: usage is readable only for this profile.
    pub(crate) fn gate_app(
        &mut self,
        app: &App,
        f: impl Fn(&mut Ui) -> Result + 'static,
    ) -> Result {
        gate::gate(self, Some(app), &app.package, std::rc::Rc::new(f))
    }
    /// Whether Focus lets this app open, without saying anything.
    pub(crate) fn focus_allows(&mut self, package: &str) -> Result<bool> {
        focus::allowed(self, package)
    }
    /// A scheduled Focus window can start while Android resolves a renamed
    /// activity. The original tap already passed any app limit and pause.
    pub(crate) fn focus_allows_retry(&mut self, package: &str) -> Result<bool> {
        if focus::allowed(self, package)? {
            return Ok(true);
        }
        focus::show_blocked(self)?;
        Ok(false)
    }
    pub(crate) fn show_focus_blocked(&mut self) -> Result {
        focus::show_blocked(self)
    }
    pub(crate) fn focus_active(&mut self) -> bool {
        let active = focus::active(self);
        or_clear(self.env, active, false)
    }
}

// ---- Preferences ----

/// Typed reads that work from the Ui snapshot and from a bare context alike.
pub(crate) trait Prefs {
    fn read_bool(&mut self, key: &str, fallback: bool) -> Result<bool>;
    fn read_int(&mut self, key: &str, fallback: i32) -> Result<i32>;
    fn read_long(&mut self, key: &str, fallback: i64) -> Result<i64>;
    fn read_string(&mut self, key: &str) -> Result<String>;
}

impl Prefs for Ui<'_, '_> {
    fn read_bool(&mut self, key: &str, fallback: bool) -> Result<bool> {
        Ok(self.boolean(key, fallback))
    }
    fn read_int(&mut self, key: &str, fallback: i32) -> Result<i32> {
        Ok(self.int(key, fallback))
    }
    fn read_long(&mut self, key: &str, fallback: i64) -> Result<i64> {
        Ok(self.long(key, fallback))
    }
    fn read_string(&mut self, key: &str) -> Result<String> {
        Ok(self.string(key))
    }
}

/// The preferences file itself. Grayscale state is also written by the app watch
/// thread and the focus-end job, so its reads cannot come from the Ui snapshot.
pub(crate) struct Raw<'e, 'j> {
    env: &'e mut JNIEnv<'j>,
    prefs: Obj<'j>,
}

/// For callers that answer a plain value: an error becomes the fallback, and a pending
/// Java exception is cleared so the next JNI call does not run with it.
pub(crate) fn or_clear<T>(env: &mut JNIEnv, result: Result<T>, fallback: T) -> T {
    match result {
        Ok(value) => value,
        Err(_) => {
            if env.exception_check().unwrap_or(false) {
                let _ = env.exception_clear();
            }
            fallback
        }
    }
}

/// An integer as getString(id, n) shows it: String.format in the current locale, so
/// Arabic shows Arabic-Indic digits.
pub(crate) fn number(ui: &mut Ui, n: i64) -> String {
    let formatted = ui.env.with_local_frame(4, |env| -> Result<String> {
        let pattern = env.new_string("%d")?;
        let boxed = env
            .call_static_method(
                "java/lang/Long",
                "valueOf",
                "(J)Ljava/lang/Long;",
                &[n.into()],
            )?
            .l()?;
        let args = env.new_object_array(1, "java/lang/Object", &boxed)?;
        let s = env
            .call_static_method(
                "java/lang/String",
                "format",
                "(Ljava/lang/String;[Ljava/lang/Object;)Ljava/lang/String;",
                &[(&pattern).into(), (&args).into()],
            )?
            .l()?;
        crate::bridge::to_string(env, &s)
    });
    or_clear(ui.env, formatted, n.to_string())
}

/// Kotlin's isBlank, which also counts U+001C..U+001F as whitespace.
pub(crate) fn blank(text: &str) -> bool {
    text.encode_utf16().all(crate::preferences::whitespace)
}

/// Turns a pending Java exception into None. A wrong stored type must not take Home down.
fn caught<T>(env: &mut JNIEnv, result: Result<T>) -> Result<Option<T>> {
    match result {
        Ok(value) => Ok(Some(value)),
        Err(Error::JavaException) => {
            env.exception_clear()?;
            Ok(None)
        }
        Err(e) => Err(e),
    }
}

impl<'e, 'j> Raw<'e, 'j> {
    pub(crate) fn open(env: &'e mut JNIEnv<'j>, context: &Obj) -> Result<Self> {
        let prefs = crate::prefs::open(env, context, PREFS)?;
        Ok(Self { env, prefs })
    }
    fn get(
        &mut self,
        method: &str,
        sig: &str,
        key: &str,
        fallback: JValue,
    ) -> Result<Option<jni::objects::JValueOwned<'j>>> {
        let k = self.env.new_string(key)?;
        let result = self
            .env
            .call_method(&self.prefs, method, sig, &[(&k).into(), fallback]);
        self.env.delete_local_ref(k)?;
        caught(self.env, result)
    }
    /// One editor, so the keys land together. `commit` where a crash between this
    /// and a screen write must not lose the record of what Parem owns.
    pub(crate) fn write(&mut self, edits: &[(&str, Option<Value>)], commit: bool) -> Result {
        let env = &mut *self.env;
        let editor = env
            .call_method(
                &self.prefs,
                "edit",
                "()Landroid/content/SharedPreferences$Editor;",
                &[],
            )?
            .l()?;
        const ED: &str = "Landroid/content/SharedPreferences$Editor;";
        for (key, value) in edits {
            let k = env.new_string(key)?;
            match value {
                None => env.call_method(
                    &editor,
                    "remove",
                    format!("(Ljava/lang/String;){ED}"),
                    &[(&k).into()],
                )?,
                Some(Value::Boolean(b)) => env.call_method(
                    &editor,
                    "putBoolean",
                    format!("(Ljava/lang/String;Z){ED}"),
                    &[(&k).into(), JValue::Bool((*b).into())],
                )?,
                Some(Value::Int(n)) => env.call_method(
                    &editor,
                    "putInt",
                    format!("(Ljava/lang/String;I){ED}"),
                    &[(&k).into(), JValue::Int(*n)],
                )?,
                Some(Value::Long(n)) => env.call_method(
                    &editor,
                    "putLong",
                    format!("(Ljava/lang/String;J){ED}"),
                    &[(&k).into(), JValue::Long(*n)],
                )?,
                Some(Value::String(s)) => {
                    let s = env.new_string(s)?;
                    let put = env.call_method(
                        &editor,
                        "putString",
                        format!("(Ljava/lang/String;Ljava/lang/String;){ED}"),
                        &[(&k).into(), (&s).into()],
                    )?;
                    env.delete_local_ref(s)?;
                    put
                }
                // Not a type any wellbeing key has.
                Some(_) => continue,
            };
            env.delete_local_ref(k)?;
        }
        if commit {
            env.call_method(&editor, "commit", "()Z", &[])?;
        } else {
            env.call_method(&editor, "apply", "()V", &[])?;
        }
        Ok(())
    }
}

impl Prefs for Raw<'_, '_> {
    fn read_bool(&mut self, key: &str, fallback: bool) -> Result<bool> {
        Ok(
            match self.get(
                "getBoolean",
                "(Ljava/lang/String;Z)Z",
                key,
                JValue::Bool(fallback.into()),
            )? {
                Some(v) => v.z()?,
                None => fallback,
            },
        )
    }
    fn read_int(&mut self, key: &str, fallback: i32) -> Result<i32> {
        Ok(
            match self.get(
                "getInt",
                "(Ljava/lang/String;I)I",
                key,
                JValue::Int(fallback),
            )? {
                Some(v) => v.i()?,
                None => fallback,
            },
        )
    }
    fn read_long(&mut self, key: &str, fallback: i64) -> Result<i64> {
        Ok(
            match self.get(
                "getLong",
                "(Ljava/lang/String;J)J",
                key,
                JValue::Long(fallback),
            )? {
                Some(v) => v.j()?,
                None => fallback,
            },
        )
    }
    fn read_string(&mut self, key: &str) -> Result<String> {
        let null = Obj::null();
        match self.get(
            "getString",
            "(Ljava/lang/String;Ljava/lang/String;)Ljava/lang/String;",
            key,
            (&null).into(),
        )? {
            Some(v) => {
                let s = v.l()?;
                let text = crate::bridge::to_string(self.env, &s)?;
                self.env.delete_local_ref(s)?;
                Ok(text)
            }
            None => Ok(String::new()),
        }
    }
}

// ---- Stored formats ----

/// Kotlin's String.asciiDigits: every BMP decimal digit becomes its ASCII digit, in
/// place, so UTF-16 offsets into the result also index the original.
pub(crate) fn ascii_digits(text: &str) -> String {
    if text.is_ascii() {
        return text.to_owned();
    }
    // Zeros of the BMP Nd blocks; each block runs ten code points.
    const ZEROS: [u32; 37] = [
        0x30, 0x660, 0x6f0, 0x7c0, 0x966, 0x9e6, 0xa66, 0xae6, 0xb66, 0xbe6, 0xc66, 0xce6, 0xd66,
        0xde6, 0xe50, 0xed0, 0xf20, 0x1040, 0x1090, 0x17e0, 0x1810, 0x1946, 0x19d0, 0x1a80, 0x1a90,
        0x1b50, 0x1bb0, 0x1c40, 0x1c50, 0xa620, 0xa8d0, 0xa900, 0xa9d0, 0xa9f0, 0xaa50, 0xabf0,
        0xff10,
    ];
    text.chars()
        .map(|c| {
            let code = c as u32;
            ZEROS
                .iter()
                .find(|&&zero| (zero..zero + 10).contains(&code))
                .and_then(|zero| char::from_digit(code - zero, 10))
                .unwrap_or(c)
        })
        .collect()
}

fn utf16(units: &[u16], from: i32, to: i32) -> Option<String> {
    let from = usize::try_from(from).ok()?;
    let to = usize::try_from(to).ok()?;
    units.get(from..to).map(String::from_utf16_lossy)
}

/// Read a package list without cloning the string on the launch path.
fn saved_csv<'a>(ui: &'a Ui, key: &str) -> &'a str {
    match ui.state.prefs.values.get(key) {
        Some(Value::String(csv)) => csv,
        _ => "",
    }
}

/// A membership test uses the same whitespace as parse_set but can stop
/// at the first match without building, allocating or deduplicating a list.
fn has_package(csv: &str, package: &str) -> bool {
    let whitespace = |c: char| u16::try_from(c).is_ok_and(crate::preferences::whitespace);
    !package.is_empty()
        && csv
            .split(',')
            .any(|p| p.trim_matches(whitespace) == package)
}

/// MindfulPause.parse: trimmed, nonempty, first occurrence wins.
pub(crate) fn parse_set(csv: &str) -> Vec<String> {
    let units: Vec<u16> = csv.encode_utf16().collect();
    let mut set = Vec::new();
    for range in crate::wellbeing::package_ranges(&units).chunks_exact(2) {
        if let Some(entry) = utf16(&units, range[0], range[1])
            && !set.contains(&entry)
        {
            set.push(entry);
        }
    }
    set
}

/// MindfulPause.serialize: sorted by UTF-16 units, as Kotlin's String order.
pub(crate) fn serialize_set(mut set: Vec<String>) -> String {
    set.sort_by_cached_key(|s| s.encode_utf16().collect::<Vec<_>>());
    set.dedup();
    set.join(",")
}

/// StoredEntries.limits and counts: the last valid value wins, in first-seen order.
pub(crate) fn parse_numbers(raw: &str, limits: bool) -> Vec<(String, i32)> {
    let original: Vec<u16> = raw.encode_utf16().collect();
    // Parem writes ASCII package names and digits. Imported non-ASCII
    // digits need conversion, but their original package names must survive.
    let converted;
    let digits = if raw.is_ascii() {
        &original
    } else {
        converted = ascii_digits(raw).encode_utf16().collect::<Vec<_>>();
        &converted
    };
    let mut entries: Vec<(String, i32)> = Vec::new();
    for record in crate::stored::numbers(digits, limits).chunks_exact(3) {
        let Some(key) = utf16(&original, record[0], record[1]) else {
            continue;
        };
        match entries.iter_mut().find(|(k, _)| *k == key) {
            Some(entry) => entry.1 = record[2],
            None => entries.push((key, record[2])),
        }
    }
    entries
}

pub(crate) fn serialize_numbers(entries: &[(String, i32)]) -> String {
    numbers_csv(entries.iter().map(|(k, v)| (k, *v)))
}

fn numbers_csv<'a, N: std::fmt::Display>(entries: impl Iterator<Item = (&'a String, N)>) -> String {
    use std::fmt::Write;
    let mut csv = String::new();
    for (key, value) in entries {
        if !csv.is_empty() {
            csv.push(',');
        }
        let _ = write!(csv, "{key}={value}");
    }
    csv
}

/// Android's positional format for the few specifiers Parem's strings use:
/// %1$s, %2$d, %s, %d and %%.
pub(crate) fn fill(template: &str, args: &[&str]) -> String {
    let mut out = String::with_capacity(template.len());
    let mut rest = template;
    let mut next = 0;
    while let Some(i) = rest.find('%') {
        out.push_str(&rest[..i]);
        let tail = &rest[i + 1..];
        if let Some(after) = tail.strip_prefix('%') {
            out.push('%');
            rest = after;
            continue;
        }
        let digits = tail.bytes().take_while(u8::is_ascii_digit).count();
        let (index, spec) = match tail[digits..].strip_prefix('$') {
            Some(spec) if digits > 0 => (
                tail[..digits]
                    .parse::<usize>()
                    .ok()
                    .and_then(|n| n.checked_sub(1)),
                spec,
            ),
            _ => (Some(next), tail),
        };
        let arg = index.and_then(|i| args.get(i));
        match (spec.chars().next(), arg) {
            (Some('s' | 'd'), Some(arg)) => {
                out.push_str(arg);
                if index == Some(next) {
                    next += 1;
                }
                rest = &spec[1..];
            }
            _ => {
                out.push('%');
                rest = tail;
            }
        }
    }
    out.push_str(rest);
    out
}

// ---- Clocks ----

/// The local wall clock: Monday is day 0, minutes of the local day.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Clock {
    pub now: i64,
    pub day: i32,
    pub minute: i32,
}

fn calendar<'j>(env: &mut JNIEnv<'j>) -> Result<Obj<'j>> {
    env.call_static_method(
        "java/util/Calendar",
        "getInstance",
        "()Ljava/util/Calendar;",
        &[],
    )?
    .l()
}

fn field(env: &mut JNIEnv, calendar: &Obj, field: i32) -> Result<i32> {
    env.call_method(calendar, "get", "(I)I", &[field.into()])?
        .i()
}

fn set_field(env: &mut JNIEnv, calendar: &Obj, field: i32, value: i32) -> Result {
    env.call_method(calendar, "set", "(II)V", &[field.into(), value.into()])?
        .v()
}

pub(crate) fn clock(env: &mut JNIEnv) -> Result<Clock> {
    let cal = calendar(env)?;
    let now = env.call_method(&cal, "getTimeInMillis", "()J", &[])?.j()?;
    let day = (field(env, &cal, 7)? + 5) % 7;
    let minute = field(env, &cal, 11)? * 60 + field(env, &cal, 12)?;
    env.delete_local_ref(cal)?;
    Ok(Clock { now, day, minute })
}

/// FocusSchedule.toEpochMs: set by fields, so the result is a wall-clock time across DST.
pub(crate) fn to_epoch(env: &mut JNIEnv, now: i64, minutes_from_today: i32) -> Result<i64> {
    let cal = calendar(env)?;
    env.call_method(&cal, "setTimeInMillis", "(J)V", &[now.into()])?;
    for f in [11, 12, 13, 14] {
        set_field(env, &cal, f, 0)?;
    }
    env.call_method(
        &cal,
        "add",
        "(II)V",
        &[5.into(), minutes_from_today.div_euclid(1440).into()],
    )?;
    let m = minutes_from_today.rem_euclid(1440);
    set_field(env, &cal, 11, m / 60)?;
    set_field(env, &cal, 12, m % 60)?;
    let ms = env.call_method(&cal, "getTimeInMillis", "()J", &[])?.j()?;
    env.delete_local_ref(cal)?;
    Ok(ms)
}

pub(crate) fn elapsed(env: &mut JNIEnv) -> Result<i64> {
    env.call_static_method("android/os/SystemClock", "elapsedRealtime", "()J", &[])?
        .j()
}

// ---- Shared presentation ----

#[derive(Debug, PartialEq)]
enum Duration {
    UnderMinute,
    Hours(i64, i64),
    Hour(i64),
    Minutes(i64),
}

fn duration_parts(ms: i64) -> Duration {
    let total = ms / 60_000;
    let (hours, minutes) = (total / 60, total % 60);
    if (1..60_000).contains(&ms) {
        Duration::UnderMinute
    } else if hours > 0 && minutes > 0 {
        Duration::Hours(hours, minutes)
    } else if hours > 0 {
        Duration::Hour(hours)
    } else {
        Duration::Minutes(total)
    }
}

fn measure<'j>(env: &mut JNIEnv<'j>, n: i64, unit: &str) -> Result<Obj<'j>> {
    // MeasureUnit.HOUR and MINUTE are declared as TimeUnit
    let unit = env
        .get_static_field(
            "android/icu/util/MeasureUnit",
            unit,
            "Landroid/icu/util/TimeUnit;",
        )?
        .l()?;
    let number = env
        .call_static_method(
            "java/lang/Long",
            "valueOf",
            "(J)Ljava/lang/Long;",
            &[n.into()],
        )?
        .l()?;
    env.new_object(
        "android/icu/util/Measure",
        "(Ljava/lang/Number;Landroid/icu/util/MeasureUnit;)V",
        &[(&number).into(), (&unit).into()],
    )
}

fn format_one(env: &mut JNIEnv, format: &Obj, n: i64, unit: &str) -> Result<String> {
    let m = measure(env, n, unit)?;
    let s = env
        .call_method(
            format,
            "format",
            "(Ljava/lang/Object;)Ljava/lang/String;",
            &[(&m).into()],
        )?
        .l()?;
    crate::bridge::to_string(env, &s)
}

/// formattedTimeSpent: "1h 5m", "12 Min.", "12 мин" in the phone's language.
pub(crate) fn duration(ui: &mut Ui, ms: i64) -> Result<String> {
    let parts = duration_parts(ms);
    let under = ui.s("time_spent_under");
    let locale = ui.locale()?;
    // Limit sheets format a duration per row: free each call's references.
    ui.env.with_local_frame(16, |env| {
        let width = env
            .get_static_field(
                "android/icu/text/MeasureFormat$FormatWidth",
                "NARROW",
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
        match parts {
            Duration::UnderMinute => Ok(fill(&under, &[&format_one(env, &format, 1, "MINUTE")?])),
            Duration::Hours(h, m) => {
                let hours = measure(env, h, "HOUR")?;
                let minutes = measure(env, m, "MINUTE")?;
                let array = env.new_object_array(2, "android/icu/util/Measure", &hours)?;
                env.set_object_array_element(&array, 1, &minutes)?;
                let s = env
                    .call_method(
                        &format,
                        "formatMeasures",
                        "([Landroid/icu/util/Measure;)Ljava/lang/String;",
                        &[(&array).into()],
                    )?
                    .l()?;
                crate::bridge::to_string(env, &s)
            }
            Duration::Hour(h) => format_one(env, &format, h, "HOUR"),
            Duration::Minutes(n) => format_one(env, &format, n, "MINUTE"),
        }
    })
}

/// BidiFormatter.unicodeWrap, so an app name in another direction cannot reorder the sentence.
pub(crate) fn bidi(ui: &mut Ui, text: &str) -> Result<String> {
    ui.env.with_local_frame(4, |env| {
        let formatter = env
            .call_static_method(
                "android/text/BidiFormatter",
                "getInstance",
                "()Landroid/text/BidiFormatter;",
                &[],
            )?
            .l()?;
        let text = env.new_string(text)?;
        let wrapped = env
            .call_method(
                &formatter,
                "unicodeWrap",
                "(Ljava/lang/String;)Ljava/lang/String;",
                &[(&text).into()],
            )?
            .l()?;
        Ok(usage::text(env, &wrapped)?.unwrap_or_default())
    })
}

/// android.R.string.ok and cancel, which Kotlin used for the schedule sheets.
pub(crate) fn android_string(ui: &mut Ui, id: i32) -> Result<String> {
    let s = ui
        .env
        .call_method(
            ui.activity,
            "getString",
            "(I)Ljava/lang/String;",
            &[id.into()],
        )?
        .l()?;
    crate::bridge::to_string(ui.env, &s)
}
pub(crate) const ANDROID_OK: i32 = 0x0104_000a;
pub(crate) const ANDROID_CANCEL: i32 = 0x0104_0000;

pub(crate) fn toast_long(ui: &mut Ui, text: &str) -> Result {
    let text = ui.env.new_string(text)?;
    let toast = ui
        .env
        .call_static_method(
            "android/widget/Toast",
            "makeText",
            "(Landroid/content/Context;Ljava/lang/CharSequence;I)Landroid/widget/Toast;",
            &[ui.activity.into(), (&text).into(), 1.into()],
        )?
        .l()?;
    ui.env.call_method(toast, "show", "()V", &[])?.v()
}

/// openSettingsScreen: a system screen, or a toast saying where to find it.
pub(crate) fn open_settings_screen(ui: &mut Ui, action: &str, unavailable: &str) -> Result {
    let action = ui.env.new_string(action)?;
    let intent = ui.env.new_object(
        "android/content/Intent",
        "(Ljava/lang/String;)V",
        &[(&action).into()],
    )?;
    let started = ui.env.call_method(
        ui.activity,
        "startActivity",
        "(Landroid/content/Intent;)V",
        &[(&intent).into()],
    );
    if caught(ui.env, started.map(|_| ()))?.is_none() {
        let text = ui.s(unavailable);
        ui.toast(&text)?;
    }
    Ok(())
}

pub(crate) fn open_usage_settings(ui: &mut Ui) -> Result {
    open_settings_screen(
        ui,
        "android.settings.USAGE_ACCESS_SETTINGS",
        "limit_settings_unavailable",
    )
}

/// Plain view calls the Ui does not wrap.
pub(crate) fn call_int(ui: &mut Ui, view: &Obj, method: &str, value: i32) -> Result {
    ui.env
        .call_method(view, method, "(I)V", &[value.into()])?
        .v()
}

pub(crate) fn call_bool(ui: &mut Ui, view: &Obj, method: &str, value: bool) -> Result {
    ui.env
        .call_method(view, method, "(Z)V", &[JValue::Bool(value.into())])?
        .v()
}

pub(crate) fn set_visible(ui: &mut Ui, id: i32, visible: bool) -> Result {
    let view = ui.find(id)?;
    if !view.is_null() {
        call_int(ui, &view, "setVisibility", if visible { 0 } else { 8 })?;
    }
    Ok(())
}

pub(crate) fn text_of(ui: &mut Ui, id: i32, text: &str) -> Result {
    let view = ui.find(id)?;
    if !view.is_null() {
        ui.set_text(&view, text)?;
    }
    Ok(())
}

/// A touch target of at least 48dp with the app's touch feedback.
pub(crate) fn tappable(ui: &mut Ui, view: &Obj) -> Result {
    let min = ui.dp(48);
    call_int(ui, view, "setMinimumHeight", min)?;
    ui.touchable(view)
}

/// A tappable line of a sheet's own layout, which TalkBack calls a button.
pub(crate) fn button<'j>(ui: &mut Ui<'_, 'j>, text: &str, caption: bool) -> Result<Obj<'j>> {
    let view = ui.button(text, if caption { 14.0 } else { 16.0 })?;
    let color = if caption { ui.state.muted } else { ui.state.fg };
    ui.color(&view, color)?;
    Ok(view)
}

/// A sheet, or one stacked over the open sheet.
pub(crate) fn open_sheet<'a, 'j>(
    ui: &mut Ui<'a, 'j>,
    over_parent: bool,
    build: impl FnOnce(&mut Ui<'a, 'j>, &mut crate::sheet::Sheet<'j>) -> Result,
) -> Result {
    if over_parent {
        ui.child_sheet(build)
    } else {
        ui.sheet(build)
    }
}

/// Whether the check row with this id is on; false once its sheet is gone.
pub(crate) fn is_checked(ui: &mut Ui, id: i32) -> Result<bool> {
    let view = ui.find(id)?;
    if view.is_null() {
        return Ok(false);
    }
    ui.is_checked(&view)
}

/// A body or caption line of a sheet's own layout.
pub(crate) fn line<'j>(ui: &mut Ui<'_, 'j>, text: &str, caption: bool) -> Result<Obj<'j>> {
    let view = ui.text(text, if caption { 14.0 } else { 16.0 })?;
    let color = if caption { ui.state.muted } else { ui.state.fg };
    ui.color(&view, color)?;
    Ok(view)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn fill_handles_positional_sequential_and_literal_specifiers() {
        assert_eq!(
            fill("Open %1$s in %2$d…", &["Mail", "3"]),
            "Open Mail in 3…"
        );
        assert_eq!(fill("Remaining: %s", &["5 min"]), "Remaining: 5 min");
        assert_eq!(fill("%2$s, %1$s", &["a", "b"]), "b, a");
        assert_eq!(fill("100%% %3$s", &["a"]), "100% %3$s");
        assert_eq!(fill("trailing %", &[]), "trailing %");
        assert_eq!(fill("&lt;%1$s", &["1m"]), "&lt;1m");
    }

    #[test]
    fn pause_lists_match_mindful_pause_parse_and_serialize() {
        assert!(parse_set("").is_empty());
        assert!(parse_set(" , ").is_empty());
        assert_eq!(parse_set(" a.b,c.d,a.b "), ["a.b", "c.d"]);
        assert_eq!(
            parse_set("\u{1c}🦀\u{a0},, x ,\u{85},🦀"),
            ["🦀", "x", "\u{85}"]
        );
        let csv = serialize_set(vec!["z.app".into(), "a.app".into()]);
        assert_eq!(csv, "a.app,z.app");
        assert_eq!(parse_set(&csv), ["a.app", "z.app"]);
        // UTF-16 order puts a supplementary character before U+FFxx.
        assert_eq!(
            serialize_set(vec!["\u{ff10}".into(), "🦀".into()]),
            "🦀,\u{ff10}"
        );
    }

    #[test]
    fn package_membership_matches_the_picker_for_imported_sets() {
        for raw in ["", ", ", "a,ab,c,a", "  a , \u{1c}🦀\u{a0},, x ,\u{85},🦀"] {
            let parsed = parse_set(raw);
            for package in ["", "a", "ab", "b", "c", "x", " x ", "\u{85}", "🦀"] {
                assert_eq!(
                    has_package(raw, package),
                    parsed.iter().any(|entry| entry == package),
                    "{raw:?} / {package:?}"
                );
            }
        }
    }

    #[test]
    fn numbers_match_stored_entries() {
        let raw = "a=b=3, a=4 , x=+7,=5,  =8";
        let counts = parse_numbers(raw, false);
        assert_eq!(
            counts,
            [("a=b".into(), 3), (" x".into(), 7), ("  ".into(), 8)]
        );
        assert_eq!(parse_numbers(raw, true), [("a".into(), 4), ("x".into(), 7)]);
        assert_eq!(
            parse_numbers("b=1,a=3,b=5", true),
            [("b".into(), 5), ("a".into(), 3)]
        );
        assert_eq!(parse_numbers("p٣=١٢", true), [("p٣".into(), 12)]);
        assert!(parse_numbers(" ,,, ", true).is_empty());
        assert_eq!(
            serialize_numbers(&[("a".into(), 1), ("b".into(), 20)]),
            "a=1,b=20"
        );
    }

    #[test]
    fn ascii_digits_keeps_everything_but_bmp_digits() {
        assert_eq!(ascii_digits("31,٥٤٠,１０２０"), "31,540,1020");
        assert_eq!(ascii_digits("🦀x"), "🦀x");
    }

    #[test]
    fn durations_follow_formatted_time_spent() {
        assert_eq!(duration_parts(59_999), Duration::UnderMinute);
        assert_eq!(duration_parts(0), Duration::Minutes(0));
        assert_eq!(duration_parts(65 * 60_000), Duration::Hours(1, 5));
        assert_eq!(duration_parts(120 * 60_000), Duration::Hour(2));
        assert_eq!(duration_parts(15 * 60_000), Duration::Minutes(15));
    }
}
