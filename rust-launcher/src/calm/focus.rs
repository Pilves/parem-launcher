//! Focus mode (helper/FocusModeManager, FocusSchedule, ui/FocusModeDialog): a timed or
//! unlimited session and weekly windows, both judged from the wall clock at check time.
use super::{
    Clock, ID_FOCUS_ALLOWED, ID_FOCUS_DAY, ID_FOCUS_TOGGLE, ID_FOCUS_WARNING, ID_FOCUS_WINDOWS,
    Prefs, button, clock, fill, grayscale, is_checked, line, set_visible, text_of, to_epoch,
};
use crate::{
    App, Obj, Result, Ui,
    prefs::Value,
    schedule,
    sheet::{Row, align_start},
};
use jni::JNIEnv;
use std::{cell::RefCell, collections::BTreeSet, rc::Rc};

const ENABLED: &str = "FOCUS_MODE_ENABLED";
const END_TIME: &str = "FOCUS_MODE_END_TIME";
const WHITELIST: &str = "FOCUS_MODE_WHITELIST";
const SCHEDULE: &str = "FOCUS_SCHEDULE";
const SCHEDULE_ENABLED: &str = "FOCUS_SCHEDULE_ENABLED";
const SKIP_UNTIL: &str = "FOCUS_SCHEDULE_SKIP_UNTIL";
const MAX_WHITELIST: usize = 5;
const UNLIMITED: i64 = -1;
/// The longest timed session on offer, with room to set the clock back an hour.
const MAX_SESSION_MS: i64 = 185 * 60_000;
const NO_END: i32 = -1;
const ALL_DAYS: i32 = 0b111_1111;
const DURATIONS: [(&str, i32); 4] = [
    ("focus_25_min", 25),
    ("focus_1_hour", 60),
    ("focus_2_hours", 120),
    ("focus_until_disable", -1),
];

/// A session with more time left than any choice gives: the clock was set back since
/// it started. It is over, or 25 minutes could block apps for a day.
fn timer(end: i64, now: i64) -> i32 {
    if end != UNLIMITED && end.saturating_sub(now) > MAX_SESSION_MS {
        -1
    } else {
        schedule::timer(end, now)
    }
}

/// One read of everything Focus decides from.
pub(super) struct Focus {
    enabled: bool,
    end: i64,
    schedule_enabled: bool,
    skip_until: i64,
    schedule: String,
}

impl Focus {
    pub(super) fn read(p: &mut impl Prefs) -> Result<Self> {
        let enabled = p.read_bool(ENABLED, false)?;
        let end = if enabled {
            p.read_long(END_TIME, UNLIMITED)?
        } else {
            UNLIMITED
        };
        let schedule_enabled = p.read_bool(SCHEDULE_ENABLED, false)?;
        let (skip_until, schedule) = if schedule_enabled {
            (
                p.read_long(SKIP_UNTIL, 0)?,
                super::ascii_digits(&p.read_string(SCHEDULE)?),
            )
        } else {
            (0, String::new())
        };
        Ok(Self {
            enabled,
            end,
            schedule_enabled,
            skip_until,
            schedule,
        })
    }
    fn timed(&self, now: i64) -> bool {
        self.enabled && timer(self.end, now) > 0
    }
    /// End of the running schedule window, in minutes from today's midnight.
    fn schedule_end(&self, c: Clock, pause: bool) -> Option<i32> {
        if !self.schedule_enabled || c.now < self.skip_until || self.schedule.is_empty() {
            return None;
        }
        Some(schedule::stored_run(&self.schedule, c.day, c.minute, pause))
            .filter(|&e| e != i32::MIN)
    }
    /// Only weekly windows need Android's local calendar. Check the wall
    /// clock again on every call, including after a launch waits for usage.
    fn active_at(&self, now: i64, local: impl FnOnce() -> Result<Clock>) -> Result<bool> {
        if self.timed(now) {
            return Ok(true);
        }
        if !self.schedule_enabled || self.schedule.is_empty() {
            return Ok(false);
        }
        Ok(self.schedule_end(local()?, false).is_some())
    }
    pub(super) fn active(&self, env: &mut JNIEnv) -> Result<bool> {
        self.active_at(crate::now_ms(), || clock(env))
    }
    /// getActiveLabel. An unlimited session wins; otherwise whichever of the timed
    /// session and the schedule run ends later.
    pub(super) fn label(
        &self,
        c: Clock,
        epoch: &mut dyn FnMut(i32) -> Result<i64>,
    ) -> Result<Option<Label>> {
        let timed = self.timed(c.now);
        if timed && self.end == UNLIMITED {
            return Ok(Some(Label::Unlimited));
        }
        let timed_label = (timed && self.end - c.now > 0).then(|| Label::Timed(self.end - c.now));
        let Some(run_end) = self.schedule_end(c, false) else {
            return Ok(timed_label);
        };
        if run_end == NO_END {
            return Ok(Some(Label::ScheduledNoEnd));
        }
        let scheduled = epoch(run_end)?;
        Ok(Some(match timed_label {
            Some(label) if self.end > scheduled => label,
            _ => Label::ScheduledUntil(scheduled),
        }))
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Label {
    /// Milliseconds left.
    Timed(i64),
    ScheduledUntil(i64),
    ScheduledNoEnd,
    Unlimited,
}

pub(super) fn active(ui: &mut Ui) -> Result<bool> {
    Focus::read(ui)?.active(ui.env)
}

pub(super) fn label(ui: &mut Ui) -> Result<Option<Label>> {
    let focus = Focus::read(ui)?;
    label_env(ui.env, focus)
}

pub(super) fn label_env(env: &mut JNIEnv, focus: Focus) -> Result<Option<Label>> {
    let c = clock(env)?;
    focus.label(c, &mut |m| to_epoch(env, c.now, m))
}

fn enable(ui: &mut Ui, minutes: i32) -> Result {
    // Colour brought back from the shade over Home ends what was grey until now, not
    // the session that starts here
    grayscale::reconcile(ui)?;
    let end = schedule::deadline(crate::now_ms(), minutes);
    ui.set_group([
        (END_TIME, Value::Long(end)),
        (ENABLED, Value::Boolean(true)),
    ])?;
    grayscale::reconcile(ui)
}

pub(super) fn disable(ui: &mut Ui) -> Result {
    ui.set_group([
        (ENABLED, Value::Boolean(false)),
        (END_TIME, Value::Long(UNLIMITED)),
    ])
}

/// The sheet's End focus: pauses the schedule until the current run ends, or for an
/// always-on run until the current single window ends. Never from an expiring session.
fn pause_schedule(ui: &mut Ui) -> Result {
    let c = clock(ui.env)?;
    if let Some(end) = Focus::read(ui)?.schedule_end(c, true) {
        let until = to_epoch(ui.env, c.now, end)?;
        ui.set_long(SKIP_UNTIL, until)?;
    }
    Ok(())
}

/// Home resume: a timed session past its deadline is cleaned up strictly after it.
pub(super) fn check_and_expire(ui: &mut Ui) -> Result {
    if ui.boolean(ENABLED, false) && timer(ui.long(END_TIME, UNLIMITED), crate::now_ms()) < 0 {
        disable(ui)?;
    }
    Ok(())
}

fn whitelist(ui: &mut Ui) -> Vec<String> {
    super::parse_set(&ui.string(WHITELIST))
}

/// Ticked apps first, then current entries the picker could not offer (a locked
/// Private Space, a paused profile), so the cap never cuts a fresh choice.
fn merge_whitelist(
    selected: &[String],
    current: &[String],
    offered: &BTreeSet<String>,
) -> Vec<String> {
    let mut merged: Vec<String> = Vec::new();
    let all = selected
        .iter()
        .chain(current.iter().filter(|p| !offered.contains(*p)));
    for package in all.take(MAX_WHITELIST) {
        if !merged.contains(package) {
            merged.push(package.clone());
        }
    }
    merged
}

/// Places held by stored apps the picker cannot offer now, or a fresh choice would
/// push one of them out unseen.
fn held(stored: &[String], offered: &BTreeSet<String>) -> usize {
    stored.iter().filter(|p| !offered.contains(*p)).count()
}

/// Allowed apps this phone can still open. Leaves out only what is known to be
/// gone: with a partial app list or a locked Private Space, a missing app may return.
fn present(mut list: Vec<String>, apps: &[App], complete: bool) -> Vec<String> {
    if complete {
        list.retain(|p| apps.iter().any(|a| a.package == *p));
    }
    list
}

/// Whether an app missing from the list is gone. A paused work profile keeps its apps
/// listed, a locked Private Space does not. Android names that space only to the Home
/// app: without the role its apps count as gone, or an uninstalled app would hold its
/// place for good.
fn complete(ready: bool, private_users: &[i32], apps: &[App]) -> bool {
    ready && (private_users.is_empty() || apps.iter().any(|a| a.private))
}

fn usable(ui: &Ui, list: Vec<String>) -> Vec<String> {
    let s = &ui.state;
    let complete = complete(s.apps_ready, &s.private_users, &s.apps);
    present(list, &s.apps, complete)
}

/// Focus allows the default dialer, whitelisted or not: being unable to call is worse.
pub(super) fn allowed(ui: &mut Ui, package: &str) -> Result<bool> {
    if !active(ui)? {
        return Ok(true);
    }
    match crate::apps::dialer(ui) {
        Ok(dialer) if dialer == package => return Ok(true),
        Ok(_) => {}
        Err(jni::errors::Error::JavaException) => ui.env.exception_clear()?,
        Err(e) => return Err(e),
    }
    Ok(super::has_package(super::saved_csv(ui, WHITELIST), package))
}

/// The one "blocked by focus" toast. Every text starts with the way out: Android 12
/// and later cut a toast after two lines, which large text fills quickly.
pub(super) fn show_blocked(ui: &mut Ui) -> Result {
    let message = match label(ui)? {
        Some(Label::ScheduledUntil(epoch)) => {
            let end = scheduled_end(ui, epoch)?;
            fill(&ui.s("app_blocked_focus_scheduled"), &[&end])
        }
        Some(Label::ScheduledNoEnd) => ui.s("app_blocked_focus_scheduled_no_end"),
        _ => ui.s("app_blocked_focus"),
    };
    super::toast_long(ui, &message)
}

pub(crate) fn time_format(ui: &mut Ui, epoch: i64, utc: bool) -> Result<String> {
    let env = &mut *ui.env;
    let format = env
        .call_static_method(
            "android/text/format/DateFormat",
            "getTimeFormat",
            "(Landroid/content/Context;)Ljava/text/DateFormat;",
            &[ui.activity.into()],
        )?
        .l()?;
    if utc {
        let id = env.new_string("UTC")?;
        let zone = env
            .call_static_method(
                "java/util/TimeZone",
                "getTimeZone",
                "(Ljava/lang/String;)Ljava/util/TimeZone;",
                &[(&id).into()],
            )?
            .l()?;
        env.call_method(
            &format,
            "setTimeZone",
            "(Ljava/util/TimeZone;)V",
            &[(&zone).into()],
        )?;
    }
    let date = env.new_object("java/util/Date", "(J)V", &[epoch.into()])?;
    let s = env
        .call_method(
            &format,
            "format",
            "(Ljava/util/Date;)Ljava/lang/String;",
            &[(&date).into()],
        )?
        .l()?;
    crate::bridge::to_string(env, &s)
}

/// formatScheduledEnd: the time within 24 h, otherwise short weekday and time.
fn scheduled_end(ui: &mut Ui, epoch: i64) -> Result<String> {
    let time = time_format(ui, epoch, false)?;
    if epoch - crate::now_ms() < 24 * 60 * 60_000 {
        return Ok(time);
    }
    let env = &mut *ui.env;
    let locale = env
        .call_static_method(
            "java/util/Locale",
            "getDefault",
            "()Ljava/util/Locale;",
            &[],
        )?
        .l()?;
    let pattern = env.new_string("EEE")?;
    let format = env.new_object(
        "java/text/SimpleDateFormat",
        "(Ljava/lang/String;Ljava/util/Locale;)V",
        &[(&pattern).into(), (&locale).into()],
    )?;
    let date = env.new_object("java/util/Date", "(J)V", &[epoch.into()])?;
    let s = env
        .call_method(
            &format,
            "format",
            "(Ljava/util/Date;)Ljava/lang/String;",
            &[(&date).into()],
        )?
        .l()?;
    let weekday = crate::bridge::to_string(env, &s)?;
    Ok(format!("{weekday} {time}"))
}

fn weekday_names(ui: &mut Ui) -> Result<Vec<String>> {
    let env = &mut *ui.env;
    let symbols = env
        .call_static_method(
            "java/text/DateFormatSymbols",
            "getInstance",
            "()Ljava/text/DateFormatSymbols;",
            &[],
        )?
        .l()?;
    let names = env
        .call_method(&symbols, "getShortWeekdays", "()[Ljava/lang/String;", &[])?
        .l()?;
    let names = jni::objects::JObjectArray::from(names);
    // 0 = Monday … 6 = Sunday; Calendar.SUNDAY is 1, MONDAY 2.
    let mut out = Vec::with_capacity(7);
    for day in 0..7 {
        let index = if day == 6 { 1 } else { 2 + day };
        let name = env.get_object_array_element(&names, index)?;
        out.push(crate::bridge::to_string(env, &name)?);
    }
    Ok(out)
}

pub(crate) fn is_24h(ui: &mut Ui) -> Result<bool> {
    ui.env
        .call_static_method(
            "android/text/format/DateFormat",
            "is24HourFormat",
            "(Landroid/content/Context;)Z",
            &[ui.activity.into()],
        )?
        .z()
}

/// `names` is filled on first use, so a list of windows reads them once.
fn format_window(ui: &mut Ui, w: [i32; 3], names: &mut Option<Vec<String>>) -> Result<String> {
    let days = if w[0] == ALL_DAYS {
        ui.s("focus_schedule_every_day")
    } else {
        let names = match names {
            Some(names) => names,
            None => names.insert(weekday_names(ui)?),
        };
        (0..7)
            .filter(|d| w[0] & (1 << d) != 0)
            .filter_map(|d| names.get(d as usize).cloned())
            .collect::<Vec<_>>()
            .join(" ")
    };
    // The chosen times, not moments of today: on a clock-change day one may not exist
    let start = time_format(ui, i64::from(w[1]) * 60_000, true)?;
    let end = time_format(ui, i64::from(w[2]) * 60_000, true)?;
    Ok(format!("{days}  {start}–{end}"))
}

fn windows(ui: &mut Ui) -> Vec<[i32; 3]> {
    let text = super::ascii_digits(&ui.string(SCHEDULE));
    schedule::parse(&text)
        .chunks_exact(3)
        .map(|w| [w[0], w[1], w[2]])
        .collect()
}

fn serialize(windows: &[[i32; 3]]) -> String {
    windows
        .iter()
        .map(|w| format!("{},{},{}", w[0], w[1], w[2]))
        .collect::<Vec<_>>()
        .join(";")
}

pub(super) fn row(ui: &mut Ui) -> String {
    let detail = status(ui);
    let detail = super::or_clear(ui.env, detail, None);
    let enabled = ui.boolean(SCHEDULE_ENABLED, false);
    let has_windows = detail.is_none() && enabled && !windows(ui).is_empty();
    let key = match crate::wellbeing::focus_row(detail.is_some(), enabled, has_windows) {
        1 => return detail.unwrap_or_else(|| ui.s("on")),
        2 => "focus_scheduled",
        _ => "off",
    };
    ui.s(key)
}

pub(super) fn quick(ui: &mut Ui) -> Result {
    if active(ui)? {
        let text = ui.s("quick_focus_already_active");
        return ui.toast(&text);
    }
    enable(ui, 25)?;
    let allowed = whitelist(ui);
    if usable(ui, allowed).is_empty() {
        let text = ui.s("quick_focus_started_calls_only");
        return super::toast_long(ui, &text);
    }
    let text = ui.s("quick_focus_started");
    ui.toast(&text)
}

// ---- The sheet ----

/// Schedule edits are independent from starting a session and choosing allowed apps.
struct Draft {
    allowed: Vec<String>,
    /// Keep only public labels in the parent sheet. A private-only package
    /// needs a fresh label from the unlocked profile whenever the picker opens.
    entries: Vec<(String, Option<String>)>,
    windows: Vec<[i32; 3]>,
    schedule_on: bool,
    /// The schedule switch was turned on since the schedule sheet opened.
    turned_on: bool,
    open: bool,
}
type Shared = Rc<RefCell<Draft>>;

/// What the draft may show and save now.
struct Offer {
    allowed: Vec<String>,
    offered: BTreeSet<String>,
    entries: Vec<(String, String)>,
    contains_private: bool,
}

impl Draft {
    /// New windows, or turning the schedule on, is a newer choice than ending the
    /// current run early. An unchanged save keeps that pause.
    fn lifts_pause(&self, stored: &[[i32; 3]]) -> bool {
        self.schedule_on && (self.turned_on || self.windows != stored)
    }
    /// A locked Private Space takes its apps out of the list (Parem also drops them
    /// while it is in the background). Such a package is not offered then: a tick for it
    /// is neither shown nor saved, and a stored entry for it survives the merge as one
    /// the picker could not offer. It comes back if the space is unlocked again.
    fn offer(&self, private_label: impl Fn(&str) -> Option<String>) -> Offer {
        let mut contains_private = false;
        let entries: Vec<(String, String)> = self
            .entries
            .iter()
            .filter_map(|(package, label)| {
                let label = match label {
                    Some(label) => label.clone(),
                    None => {
                        let label = private_label(package)?;
                        contains_private = true;
                        label
                    }
                };
                Some((package.clone(), label))
            })
            .collect();
        let offered: BTreeSet<_> = entries.iter().map(|(p, _)| p.clone()).collect();
        Offer {
            allowed: self
                .allowed
                .iter()
                .filter(|p| offered.contains(*p))
                .cloned()
                .collect(),
            offered,
            entries,
            contains_private,
        }
    }
}

fn offer(ui: &Ui, d: &Shared) -> Offer {
    d.borrow().offer(|p| {
        ui.state
            .apps
            .iter()
            .find(|a| a.private && a.package == p)
            .map(|a| a.label.clone())
    })
}

/// The whitelist is keyed by package. Prefer a public label whenever
/// possible, even when the private copy sorts first.
fn draft_entries(apps: &[App], label: impl Fn(&App) -> String) -> Vec<(String, Option<String>)> {
    let mut seen = std::collections::HashSet::new();
    apps.iter()
        .filter(|a| !a.private)
        .chain(apps.iter().filter(|a| a.private))
        .filter(|a| !a.package.is_empty() && seen.insert(&a.package))
        .map(|a| (a.package.clone(), (!a.private).then(|| label(a))))
        .collect()
}

pub(super) fn sheet(ui: &mut Ui) -> Result {
    if active(ui)? {
        return active_sheet(ui);
    }
    // Include hidden apps and unlocked Private Space apps so anything
    // Focus can block can also be allowed.
    let entries = draft_entries(&ui.state.apps, |app| ui.label(app));
    let current = whitelist(ui);
    let draft = Rc::new(RefCell::new(Draft {
        allowed: entries
            .iter()
            .map(|(p, _)| p.clone())
            .filter(|p| current.contains(p))
            .collect(),
        entries,
        windows: windows(ui),
        schedule_on: ui.boolean(SCHEDULE_ENABLED, false),
        turned_on: false,
        open: true,
    }));
    inactive_sheet(ui, draft)
}

pub(super) fn status(ui: &mut Ui) -> Result<Option<String>> {
    let time = match label(ui)? {
        Some(Label::Timed(ms)) => {
            let left = super::duration(ui, ms)?;
            fill(&ui.s("focus_remaining"), &[&left])
        }
        Some(Label::ScheduledUntil(epoch)) => {
            let end = scheduled_end(ui, epoch)?;
            fill(&ui.s("focus_schedule_until"), &[&end])
        }
        Some(Label::ScheduledNoEnd) => ui.s("focus_schedule_no_end"),
        Some(Label::Unlimited) => ui.s("focus_until_disabled_status"),
        None => return Ok(None),
    };
    Ok(Some(time))
}

fn active_sheet(ui: &mut Ui) -> Result {
    let scheduled = matches!(
        label(ui)?,
        Some(Label::ScheduledUntil(_) | Label::ScheduledNoEnd)
    );
    let Some(time) = status(ui)? else {
        return Ok(());
    };
    let end = ui.s("focus_end_now");
    let note = ui.s("focus_end_schedule_note");
    ui.sheet(|ui, sheet| {
        sheet.title(ui, &time)?;
        if scheduled {
            sheet.message(ui, &note)?;
        }
        sheet.row(ui, Row::new(&end).keep_open(), move |ui| {
            let question = ui.s("focus_end_early");
            let wait = ui.s("focus_end_wait");
            let ready = ui.s("focus_end_now");
            super::gate::show_pause(
                ui,
                super::gate::Pause {
                    question,
                    note: Some(time.clone()),
                    waiting: Box::new(move |ui, left| {
                        fill(&wait, &[&super::number(ui, i64::from(left))])
                    }),
                    ready,
                    proceed: Rc::new(|ui| {
                        disable(ui)?;
                        pause_schedule(ui)?;
                        grayscale::cancel_focus_end(ui.env, ui.activity)?;
                        grayscale::reconcile(ui)?;
                        ui.dismiss()
                    }),
                    cancel: Rc::new(|_| Ok(())),
                },
                true,
            )
        })?;
        Ok(())
    })
}

fn inactive_sheet(ui: &mut Ui, d: Shared) -> Result {
    let title = ui.s("focus_mode");
    ui.sheet(|ui, sheet| {
        sheet.title(ui, &title)?;
        let start = ui.s("menu_start");
        sheet.row(ui, Row::new(&start).keep_open(), |ui| {
            let title = ui.s("focus_duration");
            let choices = DURATIONS.map(|(key, _)| ui.s(key));
            ui.steps(&title, &choices, 0, "enable_focus", |ui, n| {
                ui.dismiss()?;
                if active(ui)? {
                    return active_sheet(ui);
                }
                enable(ui, DURATIONS[n].1)?;
                crate::settings::resume(ui)
            })
        })?;
        if !d.borrow().entries.is_empty() {
            let allowed = ui.s("focus_allowed_apps");
            let draft = d.clone();
            let row = sheet.row(ui, Row::new(&allowed).keep_open(), move |ui| {
                pick_allowed(ui, draft.clone())
            })?;
            ui.set_id(&row, ID_FOCUS_ALLOWED)?;
        }
        let schedule = ui.s("focus_schedule");
        let draft = d.clone();
        let state = ui.s(if d.borrow().schedule_on { "on" } else { "off" });
        sheet.row(
            ui,
            Row::new(&schedule).summary(&state).keep_open(),
            move |ui| {
                let mut dr = draft.borrow_mut();
                dr.windows = windows(ui);
                dr.schedule_on = ui.boolean(SCHEDULE_ENABLED, false);
                dr.turned_on = false;
                drop(dr);
                schedule_sheet(ui, draft.clone())
            },
        )?;
        let draft = d.clone();
        sheet.on_dismiss(move |_| {
            draft.borrow_mut().open = false;
            Ok(())
        });
        Ok(())
    })?;
    if d.borrow().entries.is_empty() {
        Ok(())
    } else {
        update_count(ui, &d)
    }
}

fn schedule_sheet(ui: &mut Ui, d: Shared) -> Result {
    let schedule_text = ui.s("focus_schedule");
    let warning_text = ui.s("focus_schedule_empty_whitelist");
    let add_text = ui.s("focus_schedule_add");
    let save_text = ui.s("save");
    ui.child_sheet(|ui, sheet| {
        let column = ui.column()?;
        ui.pad(&column, 16, 0, 16, 0)?;
        let header = ui.row()?;
        ui.gravity(&header, 0x10)?;
        let caption = line(ui, &schedule_text, true)?;
        align_start(ui, &caption)?;
        ui.pad(&caption, 8, 8, 0, 4)?;
        ui.weight(&header, &caption, 0, crate::WRAP, 1.0)?;
        let toggle = button(ui, "", true)?;
        let fg = ui.state.fg;
        ui.color(&toggle, fg)?;
        ui.set_id(&toggle, ID_FOCUS_TOGGLE)?;
        ui.pad(&toggle, 8, 8, 8, 8)?;
        let draft = d.clone();
        ui.on_click(&toggle, move |ui| {
            let mut dr = draft.borrow_mut();
            let on = !dr.schedule_on;
            dr.schedule_on = on;
            dr.turned_on |= on;
            drop(dr);
            update_schedule_state(ui, &draft)
        })?;
        ui.add(&header, &toggle, crate::WRAP, crate::WRAP)?;
        ui.add(&column, &header, crate::MATCH, crate::WRAP)?;

        let list = ui.column()?;
        ui.set_id(&list, ID_FOCUS_WINDOWS)?;
        schedule_rows(ui, &d, &list)?;
        ui.add(&column, &list, crate::MATCH, crate::WRAP)?;
        let add = button(ui, &add_text, false)?;
        align_start(ui, &add)?;
        ui.pad(&add, 8, 10, 0, 10)?;
        let draft = d.clone();
        ui.on_click(&add, move |ui| edit_window(ui, draft.clone(), None))?;
        ui.add(&column, &add, crate::MATCH, crate::WRAP)?;

        let warning = line(ui, &warning_text, true)?;
        ui.set_id(&warning, ID_FOCUS_WARNING)?;
        align_start(ui, &warning)?;
        ui.pad(&warning, 8, 0, 0, 8)?;
        ui.add(&column, &warning, crate::MATCH, crate::WRAP)?;
        sheet.view(ui, &column)?;

        let draft = d.clone();
        sheet.row(ui, Row::new(&save_text), move |ui| {
            save_schedule(ui, &draft)?;
            ui.dismiss()?;
            crate::settings::resume(ui)
        })?;
        Ok(())
    })?;
    update_schedule_state(ui, &d)
}

fn merged(ui: &mut Ui, d: &Shared) -> Vec<String> {
    let current = whitelist(ui);
    let offer = offer(ui, d);
    merge_whitelist(&offer.allowed, &current, &offer.offered)
}

fn update_count(ui: &mut Ui, d: &Shared) -> Result {
    let list = merged(ui, d);
    let count = usable(ui, list).len();
    let label = ui.s("focus_allowed_apps");
    let text = fill(
        &ui.s("picker_selected_count"),
        &[&label, &super::number(ui, count as i64)],
    );
    text_of(ui, ID_FOCUS_ALLOWED, &text)
}

fn update_warning(ui: &mut Ui, d: &Shared) -> Result {
    let list = merged(ui, d);
    let no_apps = usable(ui, list).is_empty();
    let on = d.borrow().schedule_on;
    set_visible(ui, ID_FOCUS_WARNING, on && no_apps)
}

fn pick_allowed(ui: &mut Ui, d: Shared) -> Result {
    let title = ui.s("focus_allowed_apps");
    let offer = offer(ui, &d);
    let stored = whitelist(ui);
    let held = held(&usable(ui, stored), &offer.offered);
    // Says that an app is missing here, never which one: it may be private
    let key = if held > 0 {
        "focus_allowed_full"
    } else {
        "a11y_picker_cap"
    };
    let max_text = super::number(ui, MAX_WHITELIST as i64);
    let cap = fill(&ui.s(key), &[&max_text]);
    let list = crate::sheet::Checklist::new(&title, offer.entries)
        .contains_private(offer.contains_private)
        .selected(offer.allowed)
        .save()
        .max(MAX_WHITELIST.saturating_sub(held), &cap);
    ui.app_checklist(list, move |ui, ids| {
        if !d.borrow().open {
            return Ok(());
        }
        d.borrow_mut().allowed = ids;
        let list = merged(ui, &d);
        ui.set_string(WHITELIST, &list.join(","))?;
        update_count(ui, &d)
    })
}

fn update_schedule_state(ui: &mut Ui, d: &Shared) -> Result {
    let on = d.borrow().schedule_on;
    let state = ui.s(if on { "on" } else { "off" });
    text_of(ui, ID_FOCUS_TOGGLE, &state)?;

    update_warning(ui, d)
}

fn render_schedule(ui: &mut Ui, d: &Shared) -> Result {
    let list = ui.find(ID_FOCUS_WINDOWS)?;
    if list.is_null() {
        return Ok(());
    }
    ui.clear(&list)?;
    schedule_rows(ui, d, &list)?;
    update_schedule_state(ui, d)
}

fn schedule_rows(ui: &mut Ui, d: &Shared, list: &Obj) -> Result {
    ui.rows(|ui| {
        let mut names = None;
        for (index, &window) in d.borrow().windows.iter().enumerate() {
            let text = format_window(ui, window, &mut names)?;
            let row = button(ui, &text, false)?;
            ui.pad(&row, 8, 10, 0, 10)?;
            let draft = d.clone();
            ui.on_click(&row, move |ui| {
                ui.child_sheet(|ui, sheet| {
                    sheet.title(ui, &text)?;
                    let change = draft.clone();
                    crate::home::option(ui, sheet, "menu_edit_window", move |ui| {
                        edit_window(ui, change.clone(), Some(index))
                    })?;
                    let remove = ui.s("menu_remove_window");
                    let draft = draft.clone();
                    sheet.row(ui, Row::new(&remove).destructive(), move |ui| {
                        draft.borrow_mut().windows.remove(index);
                        render_schedule(ui, &draft)
                    })?;
                    Ok(())
                })
            })?;
            ui.add(list, &row, crate::MATCH, crate::WRAP)?;
        }
        Ok(())
    })
}

/// Days, then start, then end. Applies only if all three are confirmed while the
/// Focus sheet is still open.
fn edit_window(ui: &mut Ui, d: Shared, index: Option<usize>) -> Result {
    let initial = index.and_then(|i| d.borrow().windows.get(i).copied());
    let names = weekday_names(ui)?;
    let title = ui.s("focus_schedule_days");
    let ok = super::android_string(ui, super::ANDROID_OK)?;
    let cancel = super::android_string(ui, super::ANDROID_CANCEL)?;
    ui.child_sheet(|ui, sheet| {
        sheet.title(ui, &title)?;
        for (day, name) in names.iter().enumerate() {
            let on = initial.is_none_or(|w| w[0] & (1 << day) != 0);
            let row = sheet.row(ui, Row::new(name).checked(on).keep_open(), |_| Ok(()))?;
            ui.set_id(&row, ID_FOCUS_DAY + day as i32)?;
        }
        let draft = d.clone();
        sheet.row(ui, Row::new(&ok).keep_open(), move |ui| {
            if !draft.borrow().open {
                return Ok(());
            }
            let mut days = 0;
            for day in 0..7 {
                if is_checked(ui, ID_FOCUS_DAY + day)? {
                    days |= 1 << day;
                }
            }
            if days == 0 {
                let text = ui.s("focus_schedule_pick_day");
                return ui.toast(&text);
            }
            ui.dismiss()?;
            pick_times(ui, draft.clone(), index, initial, days)
        })?;
        sheet.row(ui, Row::new(&cancel).dimmed(), |_| Ok(()))?;
        Ok(())
    })
}

fn pick_times(
    ui: &mut Ui,
    d: Shared,
    index: Option<usize>,
    initial: Option<[i32; 3]>,
    days: i32,
) -> Result {
    let is_24h = is_24h(ui)?;
    let start_title = ui.s("focus_schedule_start");
    let end_title = ui.s("focus_schedule_end");
    let start = initial.map_or(9 * 60, |w| w[1]);
    let end = initial.map_or(17 * 60, |w| w[2]);
    ui.pick_time(&start_title, start, is_24h, move |ui, start| {
        if !d.borrow().open {
            return Ok(());
        }
        let d = d.clone();
        ui.pick_time(&end_title, end, is_24h, move |ui, end| {
            if !d.borrow().open {
                return Ok(());
            }
            let window = [days, start, end];
            {
                let mut dr = d.borrow_mut();
                match index {
                    Some(i) => {
                        if let Some(w) = dr.windows.get_mut(i) {
                            *w = window;
                        }
                    }
                    None => {
                        dr.windows.push(window);
                        // Adding a window means the user wants a schedule
                        dr.schedule_on = true;
                    }
                }
            }
            render_schedule(ui, &d)
        })
    })
}

fn save_schedule(ui: &mut Ui, d: &Shared) -> Result {
    let stored = windows(ui);
    let (windows, on, lifts_pause) = {
        let d = d.borrow();
        (serialize(&d.windows), d.schedule_on, d.lifts_pause(&stored))
    };
    let mut edits = vec![
        (SCHEDULE, Value::String(windows)),
        (SCHEDULE_ENABLED, Value::Boolean(on)),
    ];
    if lifts_pause {
        edits.push((SKIP_UNTIL, Value::Long(0)));
    }
    ui.set_group(edits)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn strings(v: &[&str]) -> Vec<String> {
        v.iter().map(|s| s.to_string()).collect()
    }

    #[test]
    fn merge_keeps_entries_the_picker_could_not_offer() {
        let offered = ["com.mail", "com.whatsapp", "com.maps"]
            .map(String::from)
            .into();
        let merged = merge_whitelist(
            &strings(&["com.mail"]),
            &strings(&["com.whatsapp", "com.private.bank", "com.mail"]),
            &offered,
        );
        assert_eq!(merged, ["com.mail", "com.private.bank"]);
    }

    #[test]
    fn locked_private_apps_leave_the_draft_but_not_the_stored_list() {
        let app = |package: &str, label: &str, private| App {
            package: package.to_owned(),
            label: label.to_owned(),
            private,
            ..App::default()
        };
        let entries = draft_entries(
            &[
                app("com.mail", "Private mail", true),
                app("com.bank", "Bank", true),
                app("com.mail", "Mail", false),
            ],
            |app| {
                assert!(!app.private);
                app.label.clone()
            },
        );
        assert_eq!(
            entries,
            [
                ("com.mail".into(), Some("Mail".into())),
                ("com.bank".into(), None)
            ]
        );
        let d = Draft {
            allowed: strings(&["com.mail", "com.bank"]),
            entries,
            windows: Vec::new(),
            schedule_on: false,
            turned_on: false,
            open: true,
        };
        let unlocked = d.offer(|_| Some("Bank".into()));
        assert!(unlocked.contains_private);
        assert_eq!(unlocked.allowed, ["com.mail", "com.bank"]);
        let locked = d.offer(|_| None);
        assert!(!locked.contains_private);
        assert_eq!(locked.allowed, ["com.mail"]);
        assert_eq!(locked.entries, [("com.mail".to_owned(), "Mail".to_owned())]);
        let reopened = d.offer(|_| Some("Updated bank".into()));
        assert_eq!(reopened.entries[1].1, "Updated bank");
        // Stored before the lock: kept as an entry the picker could not offer
        let saved = merge_whitelist(&locked.allowed, &strings(&["com.bank"]), &locked.offered);
        assert_eq!(saved, ["com.mail", "com.bank"]);
        // Ticked only in this draft: not saved
        assert_eq!(
            merge_whitelist(&locked.allowed, &[], &locked.offered),
            ["com.mail"]
        );
    }

    #[test]
    fn merge_lets_fresh_choices_win_the_cap() {
        let offered = ["a", "b", "c", "d"].map(String::from).into();
        let merged = merge_whitelist(
            &strings(&["a", "b", "c", "d"]),
            &strings(&["x", "y"]),
            &offered,
        );
        assert_eq!(merged, ["a", "b", "c", "d", "x"]);
    }

    #[test]
    fn a_locked_private_app_keeps_its_place_in_a_full_list() {
        let offered = ["a", "b", "c", "d", "e"].map(String::from).into();
        let stored = strings(&["bank", "a", "b", "c", "d"]);
        assert_eq!(held(&stored, &offered), 1);
        let ticked = strings(&["a", "b", "c", "e"]);
        assert_eq!(ticked.len(), MAX_WHITELIST - 1);
        assert_eq!(
            merge_whitelist(&ticked, &stored, &offered),
            ["a", "b", "c", "e", "bank"]
        );
        // Known to be gone, so it is not among the usable ones and holds nothing
        let apps = ["a", "b", "c", "d"].map(|package| App {
            package: package.into(),
            ..App::default()
        });
        assert_eq!(held(&present(stored, &apps, true), &offered), 0);
    }

    #[test]
    fn five_fresh_choices_fit_beside_apps_that_are_gone() {
        let offered = ["a", "b", "c", "d", "e"].map(String::from).into();
        let merged = merge_whitelist(
            &strings(&["a", "b", "c", "d", "e"]),
            &strings(&["gone", "a", "b", "c", "d"]),
            &offered,
        );
        assert_eq!(merged, ["a", "b", "c", "d", "e"]);
    }

    #[test]
    fn an_allowed_app_counts_until_it_is_known_to_be_gone() {
        let apps = [App {
            package: "mail".into(),
            ..App::default()
        }];
        let list = || strings(&["mail", "gone"]);
        assert_eq!(present(list(), &apps, true), ["mail"]);
        assert_eq!(present(list(), &apps, false), ["mail", "gone"]);
        assert!(present(strings(&["gone"]), &apps, true).is_empty());
    }

    #[test]
    fn only_a_locked_private_space_or_a_partial_list_hides_apps() {
        let app = |private| App {
            private,
            ..App::default()
        };
        assert!(complete(true, &[], &[app(false)]));
        assert!(!complete(false, &[], &[app(false)]));
        assert!(!complete(true, &[11], &[app(false)]));
        assert!(complete(true, &[11], &[app(false), app(true)]));
    }

    #[test]
    fn only_a_newer_schedule_choice_lifts_the_pause() {
        let stored = [[31, 540, 1020]];
        let lifts = |windows: &[[i32; 3]], schedule_on, turned_on| {
            Draft {
                allowed: Vec::new(),
                entries: Vec::new(),
                windows: windows.to_vec(),
                schedule_on,
                turned_on,
                open: true,
            }
            .lifts_pause(&stored)
        };
        assert!(!lifts(&stored, true, false));
        assert!(lifts(&[[31, 660, 1080]], true, false));
        assert!(lifts(&stored, true, true));
        // Off, whether edited or switched on and off again
        assert!(!lifts(&[[31, 660, 1080]], false, true));
    }

    fn focus(enabled: bool, end: i64, schedule: &str, skip: i64) -> Focus {
        Focus {
            enabled,
            end,
            schedule_enabled: !schedule.is_empty(),
            skip_until: skip,
            schedule: schedule.into(),
        }
    }

    fn at(now: i64, day: i32, minute: i32) -> Clock {
        Clock { now, day, minute }
    }

    // Fake wall clock: minutes from today are plain offsets from a midnight at 0.
    fn epoch(m: i32) -> Result<i64> {
        Ok(i64::from(m) * 60_000)
    }

    #[test]
    fn active_combines_timer_and_schedule_and_respects_the_skip() {
        let noon = at(720 * 60_000, 0, 720);
        let active = |f: Focus, c: Clock| f.active_at(c.now, || Ok(c)).unwrap();
        assert!(active(focus(true, -1, "", 0), noon));
        assert!(!active(focus(true, noon.now, "", 0), noon));
        assert!(active(focus(false, -1, "31,540,1020", 0), noon));
        assert!(!active(focus(false, -1, "31,540,1020", noon.now + 1), noon));
        assert!(!active(
            focus(false, -1, "31,540,1020", 0),
            at(noon.now, 5, 720)
        ));
    }

    #[test]
    fn only_a_schedule_that_can_decide_the_gate_reads_the_calendar() {
        let no_calendar = || panic!("unexpected local clock read");
        assert!(!focus(false, -1, "", 0).active_at(100, no_calendar).unwrap());
        let timer = focus(true, 101, "", 0);
        assert!(timer.active_at(100, no_calendar).unwrap());
        assert!(!timer.active_at(101, no_calendar).unwrap());
        let both = focus(true, 101, "31,540,1020", 0);
        assert!(both.active_at(100, no_calendar).unwrap());
        assert!(both.active_at(101, || Ok(at(101, 0, 720))).unwrap());
        assert!(!both.active_at(101, || Ok(at(101, 5, 720))).unwrap());
    }

    #[test]
    fn setting_the_clock_back_ends_a_timed_session() {
        let start = 48 * 60 * 60_000;
        let end = schedule::deadline(start, 25);
        assert_eq!(timer(end, start), 1);
        assert_eq!(timer(end, start - 10 * 60_000), 1);
        assert_eq!(timer(end, start - 24 * 60 * 60_000), -1);
        for back in [2_000, 60 * 60_000] {
            assert_eq!(timer(schedule::deadline(start, 120), start - back), 1);
        }
        assert_eq!(timer(UNLIMITED, start), 1);
        assert_eq!(timer(end, end), 0);
        assert_eq!(timer(end, end + 1), -1);
    }

    #[test]
    fn label_prefers_unlimited_then_the_later_end() {
        let four = at(960 * 60_000, 0, 960);
        let label = |f: Focus| f.label(four, &mut epoch).unwrap();
        assert_eq!(
            label(focus(true, -1, "31,540,1020", 0)),
            Some(Label::Unlimited)
        );
        assert_eq!(
            label(focus(false, -1, "31,540,1020", 0)),
            Some(Label::ScheduledUntil(1020 * 60_000))
        );
        let late = 1070 * 60_000;
        assert_eq!(
            label(focus(true, late, "31,540,1020", 0)),
            Some(Label::Timed(late - four.now))
        );
        let early = 1000 * 60_000;
        assert_eq!(
            label(focus(true, early, "31,540,1020", 0)),
            Some(Label::ScheduledUntil(1020 * 60_000))
        );
        assert_eq!(
            label(focus(true, early, "", 0)),
            Some(Label::Timed(early - four.now))
        );
        assert_eq!(
            label(focus(false, -1, "127,0,0", 0)),
            Some(Label::ScheduledNoEnd)
        );
        assert_eq!(label(focus(false, -1, "", 0)), None);
    }

    #[test]
    fn schedule_round_trips() {
        assert_eq!(
            serialize(&[[31, 540, 1020], [127, 1320, 420]]),
            "31,540,1020;127,1320,420"
        );
    }
}
