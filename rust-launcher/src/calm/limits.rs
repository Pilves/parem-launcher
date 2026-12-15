//! Daily app limits and the mindful pause (helper/AppLimitManager, AppOpenCounter,
//! ui/ScreenTimeLimitDialog and the limit picker of ui/BadHabitDialogs).
use super::{
    ID_LIMIT_LIST, ID_LIMIT_ROW, bidi, button, call_int, duration, fill, line, parse_numbers,
    parse_set, serialize_numbers, serialize_set,
};
use super::{Prefs, Raw, usage::SharedUsage};
use crate::{
    App, Obj, Result, Ui,
    prefs::{Store, Value},
    sheet::Row,
};
use jni::JNIEnv;
use std::{
    cell::RefCell,
    collections::{BTreeMap, HashSet},
    rc::Rc,
};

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

pub(super) fn row(ui: &mut Ui) -> (String, bool) {
    // Limits count time through usage access; without it no limit can ever fire
    if !ui.usage_granted() {
        return (ui.s("quiet_needs_access"), true);
    }
    let count = configured(ui).len();
    (
        fill(
            &ui.s("configured_app_count"),
            &[&super::number(ui, count as i64)],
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

type Refresh = Rc<dyn Fn(&mut Ui) -> Result>;

pub(super) fn from_menu(ui: &mut Ui, package: &str) -> Result {
    picker(ui, package.to_owned(), false, Rc::new(|_| Ok(())))
}

/// The limit choices. Without usage access the access sheet shows instead: a limit
/// saved without it never fires.
fn picker(ui: &mut Ui, package: String, over_parent: bool, on_set: Refresh) -> Result {
    if !ui.usage_granted() {
        return super::usage::usage_access(ui, over_parent);
    }
    let title = ui.s("select_time_limit");
    let current = limit(ui, &package);
    let pause = has_pause(ui, &package);
    let pause_only = current.is_none() && pause;
    let mut presets = Vec::new();
    for minutes in PRESETS {
        presets.push((minutes, duration(ui, i64::from(minutes) * 60_000)?));
    }
    let pause_text = ui.s("pause_only");
    let none_text = ui.s("app_menu_no_limit");
    let toggle_text = ui.s(if pause {
        "mindful_pause_turn_off"
    } else {
        "mindful_pause_turn_on"
    });
    super::open_sheet(ui, over_parent, |ui, sheet| {
        sheet.title(ui, &title)?;
        for (minutes, text) in &presets {
            let (p, done, minutes) = (package.clone(), on_set.clone(), *minutes);
            sheet.row(
                ui,
                Row::new(text).checked(current == Some(minutes)),
                move |ui| {
                    set_limit(ui, &p, minutes)?;
                    done(ui)
                },
            )?;
        }
        sheet.gap(ui)?;
        let (p, done) = (package.clone(), on_set.clone());
        sheet.row(ui, Row::new(&pause_text).checked(pause_only), move |ui| {
            set_pause_only(ui, &p)?;
            done(ui)
        })?;
        let (p, done) = (package.clone(), on_set.clone());
        sheet.row(
            ui,
            Row::new(&none_text).checked(current.is_none() && !pause_only),
            move |ui| {
                remove_limit(ui, &p)?;
                done(ui)
            },
        )?;
        // The pause toggle shows only while the app has a limit
        if current.is_some() {
            let p = package.clone();
            sheet.row(ui, Row::new(&toggle_text), move |ui| {
                set_pause(ui, &p, !pause)
            })?;
        }
        Ok(())
    })
}

/// ScreenTimeLimitDialog: the most-used apps today with their limits. Like Kotlin it
/// opens at once on the last reading, or on the stored one before any has landed.
pub(super) fn sheet(ui: &mut Ui) -> Result {
    if !ui.usage_granted() {
        return ui.usage_access_sheet();
    }
    let usage = super::usage::last_reading(ui);
    show(ui, usage)
}

/// Rows already shown, by package, so "Add another app" never offers one twice.
type Listed = Rc<RefCell<Vec<String>>>;

fn show(ui: &mut Ui, usage: SharedUsage) -> Result {
    // Top 15 by usage, plus anything already set up: an app added here has no usage
    // today and would otherwise drop off when reopened
    let mut by_use: Vec<(&String, &i64)> = usage.iter().collect();
    by_use.sort_by(|a, b| b.1.cmp(a.1));
    let mut listed: Vec<String> = by_use.iter().take(15).map(|(p, _)| (*p).clone()).collect();
    // A limit outlives its app, and a bare package name helps nobody
    for p in configured(ui) {
        if ui.app(&p).is_some() && !listed.contains(&p) {
            listed.push(p);
        }
    }
    let listed: Listed = Rc::new(RefCell::new(listed));
    let title = ui.s("app_limits");
    let needs_access = (!ui.usage_granted()).then(|| ui.s("usage_access_limits_body"));
    let empty = ui.s("app_limits_empty");
    let add_text = ui.s("add_another_app");
    ui.sheet(|ui, sheet| {
        sheet.title(ui, &title)?;
        let column = ui.column()?;
        ui.pad(&column, 16, 0, 16, 0)?;
        // Access can be revoked while the usage map is still cached
        if let Some(body) = &needs_access {
            let note = button(ui, body, true)?;
            ui.pad(&note, 0, 8, 0, 8)?;
            ui.on_click(&note, |ui| {
                ui.dismiss()?;
                super::open_usage_settings(ui)
            })?;
            ui.add(&column, &note, crate::MATCH, crate::WRAP)?;
        }
        if listed.borrow().is_empty() {
            let note = line(ui, &empty, true)?;
            ui.pad(&note, 0, 8, 0, 8)?;
            ui.add(&column, &note, crate::MATCH, crate::WRAP)?;
        }
        let list = ui.column()?;
        ui.set_id(&list, ID_LIMIT_LIST)?;
        for (index, package) in listed.borrow().iter().enumerate() {
            let _ = add_row(ui, &list, index, package, &usage)?;
        }
        ui.add(&column, &list, crate::MATCH, crate::WRAP)?;
        let add = ui.button(&add_text, 15.0)?;
        let fg = ui.state.fg;
        ui.color(&add, fg)?;
        let (l, u) = (listed.clone(), usage.clone());
        ui.on_click(&add, move |ui| add_app(ui, l.clone(), u.clone()))?;
        ui.add(&column, &add, crate::MATCH, crate::WRAP)?;
        sheet.view(ui, &column)?;
        Ok(())
    })
}

fn label_row(ui: &mut Ui, view: &Obj, package: &str, name: &str, used: &str) -> Result {
    let minutes = limit(ui, package);
    let label = limit_label(ui, package, minutes)?;
    ui.set_text(view, &label)?;
    let spoken = if minutes.is_some() {
        fill(&ui.s("a11y_app_limit_value"), &[&label])
    } else {
        label
    };
    let description = fill(&ui.s("a11y_app_limit_row"), &[name, used, &spoken]);
    ui.describe(view, &description)
}

fn add_row(
    ui: &mut Ui,
    list: &Obj,
    index: usize,
    package: &str,
    usage: &BTreeMap<String, i64>,
) -> Result<Refresh> {
    let id = ID_LIMIT_ROW + index as i32;
    let usage_ms = usage.get(package).copied().unwrap_or(0);
    let name = ui
        .app(package)
        .map_or_else(|| package.to_owned(), |app| app.label);
    let name = bidi(ui, &name)?;
    let used = duration(ui, usage_ms)?;
    let row = ui.row()?;
    ui.gravity(&row, 0x10)?;
    ui.pad(&row, 0, 8, 0, 8)?;
    let min = ui.dp(48);
    call_int(ui, &row, "setMinimumHeight", min)?;
    // The limit is the only tappable node and speaks the whole row
    let name_view = ui.text(&name, 15.0)?;
    let fg = ui.state.fg;
    ui.color(&name_view, fg)?;
    super::call_bool(ui, &name_view, "setSingleLine", true)?;
    call_int(ui, &name_view, "setImportantForAccessibility", 2)?;
    ui.weight(&row, &name_view, 0, crate::WRAP, 1.0)?;
    let used_view = line(ui, &used, true)?;
    ui.pad(&used_view, 8, 0, 8, 0)?;
    call_int(ui, &used_view, "setImportantForAccessibility", 2)?;
    ui.add(&row, &used_view, crate::WRAP, crate::WRAP)?;
    let limit_view = ui.button("", 14.0)?;
    ui.color(&limit_view, fg)?;
    ui.set_id(&limit_view, id)?;
    bold(ui, &limit_view)?;
    ui.pad(&limit_view, 8, 4, 8, 4)?;
    ui.gravity(&limit_view, 0x11)?;
    let min_width = ui.dp(72);
    call_int(ui, &limit_view, "setMinWidth", min_width)?;
    label_row(ui, &limit_view, package, &name, &used)?;
    let refresh: Refresh = {
        let package = package.to_owned();
        Rc::new(move |ui| {
            let view = ui.find(id)?;
            if !view.is_null() {
                label_row(ui, &view, &package, &name, &used)?;
            }
            Ok(())
        })
    };
    let (p, r) = (package.to_owned(), refresh.clone());
    ui.on_click(&limit_view, move |ui| {
        picker(ui, p.clone(), true, r.clone())
    })?;
    ui.add(&row, &limit_view, crate::WRAP, crate::WRAP)?;
    ui.add(list, &row, crate::MATCH, crate::WRAP)?;
    Ok(refresh)
}

fn bold(ui: &mut Ui, view: &Obj) -> Result {
    let typeface = ui
        .env
        .call_method(view, "getTypeface", "()Landroid/graphics/Typeface;", &[])?
        .l()?;
    ui.env
        .call_method(
            view,
            "setTypeface",
            "(Landroid/graphics/Typeface;I)V",
            &[(&typeface).into(), 1.into()],
        )?
        .v()
}

fn remaining_apps(apps: &[App], shown: &[String]) -> Vec<(String, String)> {
    let mut seen: HashSet<&str> = shown.iter().map(String::as_str).collect();
    let mut entries = Vec::new();
    for app in apps {
        if !app.private && !app.package.is_empty() && seen.insert(&app.package) {
            entries.push((app.package.clone(), app.label.clone()));
        }
    }
    entries
}

/// Picking an app goes straight to its limit choices.
fn add_app(ui: &mut Ui, listed: Listed, usage: SharedUsage) -> Result {
    let entries = remaining_apps(&ui.state.apps, &listed.borrow());
    let title = ui.s("select_app");
    // Single choice: a tap picks the app, closes the list and opens its limit choices
    let list = crate::sheet::Checklist::new(&title, entries).single();
    ui.app_checklist(list, move |ui, ids| {
        let Some(package) = ids.into_iter().next() else {
            return Ok(());
        };
        let list = ui.find(ID_LIMIT_LIST)?;
        if list.is_null() {
            return Ok(());
        }
        let index = {
            let mut l = listed.borrow_mut();
            l.push(package.clone());
            l.len() - 1
        };
        let refresh = add_row(ui, &list, index, &package, &usage)?;
        // A synchronous performClick would re-enter the activity while the
        // checklist's tap already owns it. Open the same picker directly.
        picker(ui, package, true, refresh)
    })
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
        let entries = remaining_apps(&apps, &shown);
        assert_eq!(entries, [("mail".to_owned(), "Mail".to_owned())]);
        shown.push(entries[0].0.clone());
        assert!(remaining_apps(&apps, &shown).is_empty());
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
