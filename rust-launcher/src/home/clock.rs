//! TextClock owns system time/time-zone notifications. The companion labels
//! refresh together on resume, fresh data, and visible minute boundaries.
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

fn date(ui: &mut Ui) -> Result<String> {
    let today = ui
        .env
        .call_static_method("java/time/LocalDate", "now", "()Ljava/time/LocalDate;", &[])?
        .l()?;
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
    let date = ui.str(&date)?.replace(".,", ",");
    if !ui.boolean("STATUS_BAR", false) {
        let level = battery(ui).unwrap_or_else(|_| {
            let _ = ui.env.exception_clear();
            0
        });
        if (1..=100).contains(&level) {
            return Ok(ui
                .s("day_battery")
                .replace("%s", &date)
                .replace("%d", &level.to_string())
                .replace("%%", "%"));
        }
    }
    Ok(date)
}

/// Read AppOps once for both the visible labels and the background request.
pub(crate) fn refresh_clock(ui: &mut Ui) -> Result {
    if ui.state.page != Page::Home {
        return Ok(());
    }
    let granted = ui.usage_granted();
    update(ui, granted)?;
    ui.refresh_usage_if_granted(granted, update_clock)
}

pub(crate) fn update_clock(ui: &mut Ui) -> Result {
    if ui.state.page != Page::Home {
        return Ok(());
    }
    let granted = ui.usage_granted();
    update(ui, granted)
}

fn update(ui: &mut Ui, granted: bool) -> Result {
    let role = ui.find(ROLE)?;
    if !role.is_null() && ui.state.default_home == Some(true) {
        ui.env
            .call_method(role, "setVisibility", "(I)V", &[8.into()])?;
    }
    let view = ui.find(DATE)?;
    if view.is_null() {
        return Ok(());
    }
    let today = date(ui)?;
    ui.set_text(&view, &today)?;
    let weather = ui.find(WEATHER)?;
    if !weather.is_null() {
        let (text, stale) = network::weather_reading(ui)
            .map(|(temp, stale)| (format!("{temp}  "), stale))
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
    }
    let usage = ui.find(USAGE)?;
    if !usage.is_null() {
        let visibility = if granted { 0 } else { 8 };
        ui.env
            .call_method(&usage, "setVisibility", "(I)V", &[visibility.into()])?;
        if granted {
            let millis = ui.usage_total().unwrap_or_default().max(0);
            let short = ui.time_spent(millis)?;
            let spoken = ui.screen_time_description(millis)?;
            ui.set_text(&usage, &short)?;
            ui.describe(&usage, &spoken)?;
        } else {
            ui.set_text(&usage, "")?;
            ui.describe(&usage, "")?;
        }
    }
    if ui.state.resumed && !ui.state.home.clock_scheduled {
        ui.state.home.clock_scheduled = true;
        ui.after(MINUTE - now_ms().rem_euclid(MINUTE) + 50, |ui| {
            ui.state.home.clock_scheduled = false;
            if ui.state.resumed {
                refresh_clock(ui)?;
            }
            Ok(())
        })?;
    }
    Ok(())
}
