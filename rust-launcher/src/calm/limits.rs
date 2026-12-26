//! Daily app limits and the mindful pause (helper/AppLimitManager, AppOpenCounter,
//! ui/ScreenTimeLimitDialog and the limit picker of ui/BadHabitDialogs).
use super::{
    Prefs, Raw, bidi, duration, fill, parse_numbers, parse_set, serialize_numbers, serialize_set,
};
use crate::{
    App, Obj, Result, Ui,
    prefs::{Store, Value},
    sheet::Row,
};
use jni::JNIEnv;
use std::collections::{BTreeMap, HashSet};

// The key is still BAD_HABIT_APPS, for backward compatibility.
const LIMITS: &str = "BAD_HABIT_APPS";
const PAUSES: &str = "MINDFUL_PAUSE_APPS";
const COUNTS_DAY: &str = "OPEN_COUNTS_DAY";
const COUNTS: &str = "OPEN_COUNTS";
const PRESETS: [i32; 4] = [15, 30, 60, 120];

fn limits(ui: &mut Ui) -> Vec<(String, i32)> {
    parse_numbers(super::saved_csv(ui, LIMITS), true)
}

pub(super) fn limit(ui: &mut Ui, package: &str) -> Option<i32> {
    let raw = super::saved_csv(ui, LIMITS);
    if !raw.contains(package) {
        return None;
    }
    parse_numbers(raw, true)
        .into_iter()
        .find(|(p, _)| p == package)
        .map(|(_, m)| m)
}

fn pauses(ui: &mut Ui) -> Vec<String> {
    parse_set(super::saved_csv(ui, PAUSES))
}

pub(super) fn has_pause(ui: &mut Ui, package: &str) -> bool {
    super::has_package(super::saved_csv(ui, PAUSES), package)
}

fn save_limits(ui: &mut Ui, entries: &[(String, i32)]) -> Result {
    ui.set_string(LIMITS, &serialize_numbers(entries))
}

fn save_pauses(ui: &mut Ui, set: Vec<String>) -> Result {
    ui.set_string(PAUSES, &serialize_set(set))
}

fn set_limit(ui: &mut Ui, package: &str, minutes: i32) -> Result {
    let mut entries = limits(ui);
    match entries.iter_mut().find(|(p, _)| p == package) {
        Some(entry) => entry.1 = minutes,
        None => entries.push((package.to_owned(), minutes)),
    }
    save_limits(ui, &entries)
}

fn without(entries: Vec<(String, i32)>, package: &str) -> Vec<(String, i32)> {
    entries.into_iter().filter(|(p, _)| p != package).collect()
}

/// "No limit" leaves the app alone: a pause-only app is one choice away.
fn remove_limit(ui: &mut Ui, package: &str) -> Result {
    let entries = without(limits(ui), package);
    save_limits(ui, &entries)?;
    let set = pauses(ui).into_iter().filter(|p| p != package).collect();
    save_pauses(ui, set)
}

/// The mindful pause with no time limit: every launch pauses, nothing counts minutes.
fn set_pause_only(ui: &mut Ui, package: &str) -> Result {
    let entries = without(limits(ui), package);
    save_limits(ui, &entries)?;
    set_pause(ui, package, true)
}

pub(super) fn set_pause(ui: &mut Ui, package: &str, on: bool) -> Result {
    let mut set: Vec<String> = pauses(ui).into_iter().filter(|p| p != package).collect();
    if on {
        set.push(package.to_owned());
    }
    save_pauses(ui, set)
}

/// Apps with a limit or a pause, which sheets must show even at zero usage today.
fn configured(ui: &mut Ui) -> Vec<String> {
    let mut all: Vec<String> = limits(ui).into_iter().map(|(p, _)| p).collect();
    for p in pauses(ui) {
        if !all.contains(&p) {
            all.push(p);
        }
    }
    all
}

/// The stored apps the sheet can list. An uninstalled app keeps its rule for a
/// reinstall but has no row. Nothing resolves before the first app list lands.
fn listed(mut stored: Vec<String>, apps: &[App]) -> Vec<String> {
    if !apps.is_empty() {
        stored.retain(|p| apps.iter().any(|a| !a.private && a.package == *p));
    }
    stored
}

/// The name of what the app has, for a row or a summary.
pub(super) fn label(ui: &mut Ui, package: &str) -> Result<String> {
    let minutes = limit(ui, package);
    limit_label(ui, package, minutes)
}

fn limit_label(ui: &mut Ui, package: &str, minutes: Option<i32>) -> Result<String> {
    if let Some(minutes) = minutes {
        return duration(ui, i64::from(minutes) * 60_000);
    }
    let key = if has_pause(ui, package) {
        "pause_only"
    } else {
        "app_menu_no_limit"
    };
    Ok(ui.s(key))
}

/// Limits count time through usage access, a pause works without it.
fn any_limit(ui: &mut Ui, listed: &[String]) -> bool {
    listed.iter().any(|p| limit(ui, p).is_some())
}

pub(super) fn row(ui: &mut Ui) -> (String, bool) {
    let stored = configured(ui);
    let listed = listed(stored, &ui.state.apps);
    if !ui.usage_granted() && (listed.is_empty() || any_limit(ui, &listed)) {
        return (ui.s("quiet_needs_access"), true);
    }
    (
        fill(
            &ui.s("configured_app_count"),
            &[&super::number(ui, listed.len() as i64)],
        ),
        false,
    )
}

// ---- Open counts ----

/// The first launch of a new day starts the counts over.
fn counted(mut counts: Vec<(String, i32)>, package: &str) -> Vec<(String, i32)> {
    match counts.iter_mut().find(|(p, _)| p == package) {
        Some(entry) => entry.1 = entry.1.wrapping_add(1),
        None => counts.push((package.to_owned(), 1)),
    }
    counts
}

/// AppOpenCounter.increment: the stored OPEN_COUNTS after one more launch of `package`.
fn next_counts(prefs: &mut impl Prefs, day: i64, package: &str) -> Result<String> {
    let counts = if prefs.read_long(COUNTS_DAY, -1)? == day {
        parse_numbers(&prefs.read_string(COUNTS)?, false)
    } else {
        Vec::new()
    };
    Ok(serialize_numbers(&counted(counts, package)))
}

/// Quiet and direct launches share the live count. Apply the day and its
/// counters together so a rollover cannot relabel yesterday's counts.
pub(super) fn record_open(
    env: &mut JNIEnv,
    context: &Obj,
    package: &str,
    snapshot: Option<&mut Store>,
) -> Result {
    if super::blank(package) {
        return Ok(());
    }
    let day = super::usage::epoch_day(env)?;
    let mut raw = Raw::open(env, context)?;
    let counts = next_counts(&mut raw, day, package)?;
    let edits = [
        (COUNTS_DAY, Some(Value::Long(day))),
        (COUNTS, Some(Value::String(counts))),
    ];
    raw.write(&edits, false)?;
    if let Some(snapshot) = snapshot {
        for (key, value) in edits {
            if let Some(value) = value {
                snapshot.values.insert(key.to_owned(), value);
            }
        }
    }
    Ok(())
}

pub(super) fn open_counts(ui: &mut Ui) -> Result<BTreeMap<String, i32>> {
    let day = super::usage::epoch_day(ui.env)?;
    let mut raw = Raw::open(ui.env, ui.activity)?;
    if raw.read_long(COUNTS_DAY, -1)? != day {
        return Ok(BTreeMap::new());
    }
    Ok(parse_numbers(&raw.read_string(COUNTS)?, false)
        .into_iter()
        .collect())
}

// ---- Sheets ----

pub(super) fn from_menu(ui: &mut Ui, package: &str) -> Result {
    picker(ui, package.to_owned(), false)
}

fn changed(ui: &mut Ui, over_list: bool) -> Result {
    if !over_list {
        return Ok(());
    }
    // Clearing the last limit must not be answered with a request for access
    let stored = configured(ui);
    if !ui.usage_granted() && listed(stored, &ui.state.apps).is_empty() {
        ui.dismiss()?;
        return crate::settings::resume(ui);
    }
    sheet(ui)
}

fn picker(ui: &mut Ui, package: String, over_list: bool) -> Result {
    let title = ui.s("select_time_limit");
    let current = limit(ui, &package);
    let pause = has_pause(ui, &package);
    // An app that already has a rule can lose it without usage access
    if current.is_none() && !pause && !ui.usage_granted() {
        return super::usage::usage_access(ui, over_list);
    }
    super::open_sheet(ui, over_list, |ui, sheet| {
        sheet.title(ui, &title)?;
        let p = package.clone();
        let mut row = Row::new(&ui.s("menu_duration"));
        if current.is_some() {
            row = row.summary(&label(ui, &p)?);
        }
        sheet.row(ui, row, move |ui| {
            if !ui.usage_granted() {
                return super::usage::usage_access(ui, over_list);
            }
            let mut labels = Vec::new();
            for minutes in PRESETS {
                labels.push(duration(ui, i64::from(minutes) * 60_000)?);
            }
            let start = PRESETS
                .iter()
                .position(|&n| Some(n) == current)
                .unwrap_or(0);
            let p = p.clone();
            ui.steps(&title, &labels, start, "save", move |ui, n| {
                set_limit(ui, &p, PRESETS[n])?;
                changed(ui, over_list)
            })
        })?;
        let p = package.clone();
        let only = ui.s("pause_only");
        sheet.row(
            ui,
            Row::new(&only).choice(current.is_none() && pause),
            move |ui| {
                set_pause_only(ui, &p)?;
                changed(ui, over_list)
            },
        )?;
        if current.is_some() || pause {
            let clear = ui.s("menu_clear_limit");
            sheet.row(ui, Row::new(&clear).destructive(), move |ui| {
                remove_limit(ui, &package)?;
                changed(ui, over_list)
            })?;
        }
        Ok(())
    })
}

fn rule(ui: &mut Ui, package: String, name: &str) -> Result {
    let pause = has_pause(ui, &package);
    ui.child_sheet(|ui, sheet| {
        sheet.title(ui, name)?;
        let p = package.clone();
        let time = ui.s("app_menu_time_limit");
        let value = label(ui, &p)?;
        sheet.row(ui, Row::new(&time).summary(&value), move |ui| {
            picker(ui, p.clone(), true)
        })?;
        let mindful = ui.s("app_menu_mindful_pause");
        sheet.row(ui, Row::new(&mindful).checked(pause), move |ui| {
            set_pause(ui, &package, !pause)?;
            changed(ui, true)
        })?;
        Ok(())
    })
}

pub(super) fn sheet(ui: &mut Ui) -> Result {
    let granted = ui.usage_granted();
    let stored = configured(ui);
    let listed = listed(stored, &ui.state.apps);
    if !granted && listed.is_empty() {
        return ui.usage_access_sheet();
    }
    let usage = super::usage::last_reading(ui);
    let title = ui.s("app_limits");
    ui.sheet(|ui, sheet| {
        sheet.pane_name(ui, &title)?;
        if !granted {
            let key = if any_limit(ui, &listed) {
                "limits_usage_access_missing"
            } else {
                "limits_only_pauses"
            };
            let message = ui.s(key);
            sheet.message(ui, &message)?;
        }
        for p in &listed {
            let Some(app) = ui.app(p) else { continue };
            let shown = ui.label(&app);
            let name = bidi(ui, &shown)?;
            let mut value = label(ui, p)?;
            if limit(ui, p).is_some() {
                value = fill(&ui.s("a11y_app_limit_value"), &[&value]);
                if has_pause(ui, p) {
                    value.push_str(&format!(" · {}", ui.s("app_menu_mindful_pause")));
                }
            }
            if granted {
                let used = duration(ui, usage.get(p).copied().unwrap_or_default())?;
                value = format!("{used} · {value}");
            }
            let package = p.clone();
            let item = Row::new(&name).summary(&value).keep_open();
            sheet.row(ui, item, move |ui| rule(ui, package.clone(), &name))?;
        }
        if !granted {
            let settings = ui.s("usage_access_open_settings");
            sheet.row(ui, Row::new(&settings), super::open_usage_settings)?;
            return Ok(());
        }
        let add = ui.s("menu_add_app");
        sheet.row(ui, Row::new(&add).keep_open(), move |ui| {
            let mut entries = remaining_apps(&ui.state.apps, &listed, |app| ui.label(app));
            entries
                .sort_by_key(|(p, _)| std::cmp::Reverse(usage.get(p).copied().unwrap_or_default()));
            let list = crate::sheet::Checklist::new(&ui.s("select_app"), entries)
                .single()
                .ranked();
            ui.app_checklist(list, |ui, ids| {
                if let Some(package) = ids.into_iter().next() {
                    picker(ui, package, true)
                } else {
                    Ok(())
                }
            })
        })?;
        Ok(())
    })?;
    crate::settings::resume(ui)
}

fn remaining_apps(
    apps: &[App],
    shown: &[String],
    label: impl Fn(&App) -> String,
) -> Vec<(String, String)> {
    let mut seen: HashSet<&str> = shown.iter().map(String::as_str).collect();
    let mut entries = Vec::new();
    for app in apps {
        if !app.private && !app.package.is_empty() && seen.insert(&app.package) {
            entries.push((app.package.clone(), label(app)));
        }
    }
    entries
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn add_another_app_offers_each_unlisted_public_package_once() {
        let app = |package: &str, label: &str, private| App {
            package: package.into(),
            label: label.into(),
            private,
            ..Default::default()
        };
        let apps = [
            app("hidden", "Hidden", true),
            app("listed", "Listed", false),
            app("", "Empty", false),
            app("mail", "Private Mail", true),
            app("mail", "Mail", false),
            app("mail", "Mail shortcut", false),
        ];
        let mut shown = vec!["listed".to_owned()];
        let name = |app: &App| app.label.clone();
        let entries = remaining_apps(&apps, &shown, name);
        assert_eq!(entries, [("mail".to_owned(), "Mail".to_owned())]);
        shown.push(entries[0].0.clone());
        assert!(remaining_apps(&apps, &shown, name).is_empty());
    }

    #[test]
    fn the_row_counts_the_apps_the_sheet_lists() {
        let app = |package: &str, private| App {
            package: package.into(),
            private,
            ..Default::default()
        };
        let stored = || vec!["mail".to_owned(), "gone".to_owned(), "bank".to_owned()];
        let apps = [app("mail", false), app("bank", true)];
        assert_eq!(listed(stored(), &apps), ["mail"]);
        assert_eq!(listed(stored(), &[]), stored());
    }

    struct Stored(i64, &'static str);
    impl Prefs for Stored {
        fn read_bool(&mut self, _: &str, fallback: bool) -> Result<bool> {
            Ok(fallback)
        }
        fn read_int(&mut self, _: &str, fallback: i32) -> Result<i32> {
            Ok(fallback)
        }
        fn read_long(&mut self, key: &str, _: i64) -> Result<i64> {
            assert_eq!(key, COUNTS_DAY);
            Ok(self.0)
        }
        fn read_string(&mut self, key: &str) -> Result<String> {
            assert_eq!(key, COUNTS);
            Ok(self.1.to_owned())
        }
    }

    #[test]
    fn a_new_day_starts_the_counts_over() {
        let same = next_counts(&mut Stored(20_000, "a=2,b=1"), 20_000, "b");
        assert_eq!(same.ok().as_deref(), Some("a=2,b=2"));
        let next = next_counts(&mut Stored(19_999, "a=2,b=1"), 20_000, "b");
        assert_eq!(next.ok().as_deref(), Some("b=1"));
    }

    #[test]
    fn counts_add_one_and_keep_order() {
        let counts = counted(vec![("a".into(), 2), ("b".into(), 1)], "b");
        assert_eq!(counts, [("a".into(), 2), ("b".into(), 2)]);
        assert_eq!(counted(Vec::new(), "c"), [("c".into(), 1)]);
    }

    #[test]
    fn removing_keeps_the_others_in_place() {
        let entries = vec![("a".into(), 15), ("b".into(), 30), ("c".into(), 60)];
        assert_eq!(without(entries, "b"), [("a".into(), 15), ("c".into(), 60)]);
    }
}
