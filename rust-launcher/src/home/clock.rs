//! TextClock owns system time/time-zone notifications. The companion labels
//! update independently when their inputs change.
use super::{alignment, option, shadow, slots::Link};
use crate::{MATCH, Obj, Page, Result, Ui, WRAP, network, now_ms};

const WEATHER: i32 = 1001;
const DATE: i32 = 1002;
const USAGE: i32 = 1003;
const ROLE: i32 = 1004;
const MINUTE: i64 = 60_000;

fn key(clock: bool) -> &'static str {
    if clock { "CLOCK_APP" } else { "CALENDAR_APP" }
}

pub(crate) fn pick_clock(ui: &mut Ui, clock: bool) -> Result {
    let prefix = key(clock);
    let title = ui.s(if clock {
        "home_rust_clock"
    } else {
        "home_rust_calendar"
    });
    let choose = move |ui: &mut Ui| {
        ui.state.picker_current = Link::from_prefs(ui, prefix).selection();
        ui.pick_app(title.clone(), move |ui, app| {
            ui.set_string(&format!("{prefix}_PACKAGE"), &app.package)?;
            ui.set_string(&format!("{prefix}_CLASS_NAME"), &app.activity)?;
            ui.set_string(&format!("{prefix}_USER"), &app.user_string())?;
            ui.refresh()
        })
    };
    if Link::from_prefs(ui, prefix).package.is_empty() {
        return choose(ui);
    }
    ui.sheet(|ui, sheet| {
        let title = ui.s(if clock {
            "home_rust_clock"
        } else {
            "home_rust_calendar"
        });
        sheet.title(ui, &title)?;
        option(ui, sheet, "change_app", choose)?;
        option(ui, sheet, "home_rust_system", move |ui| {
            for suffix in ["PACKAGE", "CLASS_NAME", "USER"] {
                ui.remove(&format!("{prefix}_{suffix}"))?;
            }
            ui.refresh()
        })
    })
}

fn open(ui: &mut Ui, clock: bool) -> Result {
    let configured = Link::from_prefs(ui, key(clock));
    if !configured.package.is_empty() {
        return configured.launch(ui);
    }
    if clock {
        let intent = ui.intent("android.intent.action.SHOW_ALARMS")?;
        return ui.start_gated(&intent);
    }
    let intent = ui.intent("android.intent.action.VIEW")?;
    let time = ui.js("content://com.android.calendar/time")?;
    let uri = ui
        .env
        .call_static_method(
            "android/net/Uri",
            "parse",
            "(Ljava/lang/String;)Landroid/net/Uri;",
            &[(&time).into()],
        )?
        .l()?;
    ui.env.call_method(
        &intent,
        "setData",
        "(Landroid/net/Uri;)Landroid/content/Intent;",
        &[(&uri).into()],
    )?;
    let pm = ui
        .env
        .call_method(
            ui.activity,
            "getPackageManager",
            "()Landroid/content/pm/PackageManager;",
            &[],
        )?
        .l()?;
    let resolved = ui
        .env
        .call_method(
            &intent,
            "resolveActivity",
            "(Landroid/content/pm/PackageManager;)Landroid/content/ComponentName;",
            &[(&pm).into()],
        )?
        .l()?;
    if !resolved.is_null() {
        return ui.start_gated(&intent);
    }
    let alternate = ui.intent("android.intent.action.MAIN")?;
    let category = ui.js("android.intent.category.APP_CALENDAR")?;
    ui.env.call_method(
        &alternate,
        "addCategory",
        "(Ljava/lang/String;)Landroid/content/Intent;",
        &[(&category).into()],
    )?;
    ui.start_gated(&alternate)
}

fn actions(ui: &mut Ui, view: &Obj, clock: bool) -> Result {
    ui.on_click(view, move |ui| open(ui, clock))?;
    ui.on_long(view, move |ui| super::pick_clock(ui, clock))
}

pub(super) fn render(ui: &mut Ui, parent: &Obj) -> Result<i32> {
    let mode = ui.int("DATE_TIME_VISIBILITY", 1);
    let role = !ui.boolean("HIDE_SET_DEFAULT_LAUNCHER", false)
        && !ui
            .state
            .default_home
            .unwrap_or_else(|| ui.is_default_home())
        && ui.can_be_home();
    ui.state.home.labels = Labels {
        visible: matches!(mode, 1 | 2),
        role_visible: role,
        ..Labels::default()
    };
    if !matches!(mode, 1 | 2) && !role {
        let gap = ui.dp(56);
        let spacer = ui.view("android/view/View")?;
        ui.add(parent, &spacer, MATCH, gap)?;
        return Ok(gap);
    }
    let top = ui.column()?;
    let compact = ui.state.height < ui.dp(500);
    let inline = compact && ui.state.width >= ui.dp(580);
    ui.pad(&top, 20, if compact { 6 } else { 24 }, 20, 8)?;
    let info = if inline { ui.row()? } else { ui.column()? };
    ui.gravity(&info, alignment(ui) | super::CENTER_VERTICAL)?;
    ui.add(&top, &info, MATCH, WRAP)?;
    if matches!(mode, 1 | 2) {
        let row = ui.row()?;
        ui.gravity(&row, alignment(ui) | super::CENTER_VERTICAL)?;
        if mode == 1 {
            let time = ui.view("android/widget/TextClock")?;
            for (method, format) in [("setFormat12Hour", "h:mm"), ("setFormat24Hour", "HH:mm")] {
                let pattern = ui.js(format)?;
                ui.env.call_method(
                    &time,
                    method,
                    "(Ljava/lang/CharSequence;)V",
                    &[(&pattern).into()],
                )?;
            }
            // TextClock keeps Android's automatic time and locale changes.
            // Use the same main face as ui.title while preserving its type.
            ui.apply_type(
                &time,
                if compact {
                    42.
                } else if ui.state.tablet {
                    88.
                } else {
                    64.
                },
            )?;
            shadow(ui, &time)?;
            actions(ui, &time, true)?;
            ui.add(&row, &time, WRAP, WRAP)?;
        }
        // The permission can change while this Home is in the background.
        // Leave the label hidden until the resume check, then its actual
        // height participates in the same post-layout fit as the date.
        let text = ui.text("", 18.)?;
        ui.set_id(&text, USAGE)?;
        ui.env
            .call_method(&text, "setVisibility", "(I)V", &[8.into()])?;
        ui.pad(&text, if mode == 1 { 12 } else { 3 }, 8, 3, 8)?;
        shadow(ui, &text)?;
        ui.on_click(&text, |ui| ui.screen_time())?;
        ui.add(&row, &text, WRAP, WRAP)?;
        ui.add(&info, &row, if inline { WRAP } else { MATCH }, WRAP)?;
    }
    if matches!(mode, 1 | 2) {
        let row = ui.row()?;
        ui.pad(&row, if inline { 16 } else { 3 }, 0, 3, 0)?;
        ui.gravity(&row, alignment(ui) | super::CENTER_VERTICAL)?;
        let size = if ui.state.tablet { 22. } else { 18. };
        for id in [WEATHER, DATE] {
            let text = ui.text("", size)?;
            ui.set_id(&text, id)?;
            shadow(ui, &text)?;
            ui.add(&row, &text, WRAP, WRAP)?;
        }
        actions(ui, &row, false)?;
        ui.add(&info, &row, if inline { WRAP } else { MATCH }, WRAP)?;
    }
    if role {
        let title = ui.s("make_parem_home");
        let text = ui.text(&title, 16.)?;
        ui.set_id(&text, ROLE)?;
        ui.gravity(&text, alignment(ui) | super::CENTER_VERTICAL)?;
        shadow(ui, &text)?;
        ui.on_click(&text, |ui| ui.set_default_home())?;
        ui.on_long(&text, |ui| {
            ui.set_boolean("HIDE_SET_DEFAULT_LAUNCHER", true)?;
            ui.refresh()
        })?;
        ui.add(&top, &text, MATCH, ui.dp(48))?;
    }
    ui.add(parent, &top, MATCH, WRAP)?;
    super::measured_height(ui, &top)
}

fn battery(ui: &mut Ui) -> Result<i32> {
    let service = ui.service("batterymanager")?;
    ui.env
        .call_method(service, "getIntProperty", "(I)I", &[4.into()])?
        .i()
}

// A new layout owns new labels. Reset even for a redraw on the same day:
// the locale, theme, font and date visibility may all have changed.
#[derive(Default)]
pub(super) struct Labels {
    pub(super) visible: bool,
    role_visible: bool,
    date: Option<(i64, i32)>,
    weather: Option<(String, bool)>,
    usage: Option<i64>,
}

pub(super) fn update_date(ui: &mut Ui) -> Result {
    let today = ui
        .env
        .call_static_method("java/time/LocalDate", "now", "()Ljava/time/LocalDate;", &[])?
        .l()?;
    // Check the local day on every resume, including after a time-zone change.
    let day = ui.env.call_method(&today, "toEpochDay", "()J", &[])?.j()?;
    let level = if let Some(active) = &ui.state.home.updates {
        active.level.unwrap_or(0)
    } else if ui.boolean("STATUS_BAR", false) {
        0
    } else {
        battery(ui).unwrap_or_else(|_| {
            let _ = ui.env.exception_clear();
            0
        })
    };
    if ui.state.home.labels.date == Some((day, level)) {
        return Ok(());
    }
    let pattern = ui.js("EEE, d MMM")?;
    let formatter = ui
        .env
        .call_static_method(
            "java/time/format/DateTimeFormatter",
            "ofPattern",
            "(Ljava/lang/String;)Ljava/time/format/DateTimeFormatter;",
            &[(&pattern).into()],
        )?
        .l()?;
    let date = ui
        .env
        .call_method(
            today,
            "format",
            "(Ljava/time/format/DateTimeFormatter;)Ljava/lang/String;",
            &[(&formatter).into()],
        )?
        .l()?;
    let mut date = ui.str(&date)?.replace(".,", ",");
    if (1..=100).contains(&level) {
        date = ui
            .s("day_battery")
            .replace("%s", &date)
            .replace("%d", &level.to_string())
            .replace("%%", "%");
    }
    let view = ui.find(DATE)?;
    ui.set_text(&view, &date)?;
    ui.state.home.labels.date = Some((day, level));
    Ok(())
}

pub(crate) fn update_weather(ui: &mut Ui) -> Result {
    if ui.state.page != Page::Home || !ui.state.home.labels.visible {
        return Ok(());
    }
    let reading = network::weather_reading(ui);
    if ui.state.home.labels.weather == reading {
        return Ok(());
    }
    let weather = ui.find(WEATHER)?;
    let (text, stale) = reading
        .as_ref()
        .map(|(temp, stale)| (format!("{temp}  "), *stale))
        .unwrap_or_default();
    ui.set_text(&weather, &text)?;
    ui.color(
        &weather,
        if stale {
            (ui.state.fg & 0x00ff_ffff) | i32::MIN
        } else {
            ui.state.fg
        },
    )?;
    ui.state.home.labels.weather = reading;
    Ok(())
}

fn update_usage(ui: &mut Ui, granted: bool) -> Result {
    if !ui.state.home.labels.visible {
        return Ok(());
    }
    let reading = granted.then(|| ui.usage_total().unwrap_or_default().max(0));
    let before = ui.state.home.labels.usage;
    if before == reading {
        return Ok(());
    }
    let usage = ui.find(USAGE)?;
    if before.is_some() != reading.is_some() {
        let visibility = if granted { 0 } else { 8 };
        ui.env
            .call_method(&usage, "setVisibility", "(I)V", &[visibility.into()])?;
    }
    if let Some(millis) = reading {
        let short = ui.time_spent(millis)?;
        let spoken = ui.screen_time_description(millis)?;
        ui.set_text(&usage, &short)?;
        ui.describe(&usage, &spoken)?;
    } else {
        ui.set_text(&usage, "")?;
        ui.describe(&usage, "")?;
    }
    ui.state.home.labels.usage = reading;
    Ok(())
}

/// A resume still rechecks the Home role and usage permission. Only changed
/// labels need view lookups, text shaping, layout and accessibility events.
pub(crate) fn refresh_clock(ui: &mut Ui) -> Result {
    if ui.state.page != Page::Home {
        return Ok(());
    }
    if ui.state.home.labels.role_visible && ui.state.default_home == Some(true) {
        let role = ui.find(ROLE)?;
        ui.env
            .call_method(role, "setVisibility", "(I)V", &[8.into()])?;
        ui.state.home.labels.role_visible = false;
    }
    super::updates::observe(ui);
    let granted = ui.usage_granted();
    if ui.state.home.labels.visible {
        update_date(ui)?;
        update_weather(ui)?;
        update_usage(ui, granted)?;
        // Some devices may refuse receiver registration. Only those need a timer.
        if ui.state.home.updates.is_none() && ui.state.resumed && !ui.state.home.clock_scheduled {
            ui.state.home.clock_scheduled = true;
            ui.after(MINUTE - now_ms().rem_euclid(MINUTE) + 50, |ui| {
                ui.state.home.clock_scheduled = false;
                if ui.state.resumed {
                    refresh_clock(ui)?;
                }
                Ok(())
            })?;
        }
    }
    ui.refresh_usage_if_granted(granted, |ui| {
        if ui.state.page == Page::Home {
            let granted = ui.usage_granted();
            update_usage(ui, granted)?;
        }
        Ok(())
    })
}
