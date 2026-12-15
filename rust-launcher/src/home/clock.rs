//! Home uses one clock, date and battery subscription. Format labels only
//! when their values change, including after a locale or time-zone change.
use super::{alignment, option, shadow, slots::Link};
use crate::{MATCH, Obj, Page, Result, Ui, WRAP, network, now_ms};

const WEATHER: i32 = 1001;
const DATE: i32 = 1002;
const TIME: i32 = 1006;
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
        show_time: mode == 1,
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
            let time = ui.view("android/widget/TextView")?;
            ui.set_id(&time, TIME)?;
            ui.env
                .call_method(&time, "setFocusable", "(Z)V", &[true.into()])?;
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
    pub(super) show_time: bool,
    role_visible: bool,
    date: Option<(i64, i32)>,
    date_text: String,
    time: Option<(i32, i32, bool)>,
    weather: Option<(String, bool)>,
    usage: Option<i64>,
}

// Use the original h:mm and HH:mm patterns, with the locale's decimal
// digits. There is no need to parse a date-time pattern on every tick.
fn time_text(hour: i32, minute: i32, full: bool, zero: u16) -> String {
    let ascii = if full {
        format!("{hour:02}:{minute:02}")
    } else {
        format!("{}:{minute:02}", (hour + 11) % 12 + 1)
    };
    if zero == b'0' as u16 {
        return ascii;
    }
    ascii
        .chars()
        .map(|ch| {
            ch.to_digit(10)
                .and_then(|n| char::from_u32(u32::from(zero) + n))
                .unwrap_or(ch)
        })
        .collect()
}

fn update_time(ui: &mut Ui, now: &Obj) -> Result {
    if !ui.state.home.labels.show_time {
        return Ok(());
    }
    let hour = ui.env.call_method(now, "getHour", "()I", &[])?.i()?;
    let minute = ui.env.call_method(now, "getMinute", "()I", &[])?.i()?;
    let full = ui
        .env
        .call_static_method(
            "android/text/format/DateFormat",
            "is24HourFormat",
            "(Landroid/content/Context;)Z",
            &[ui.activity.into()],
        )?
        .z()?;
    let key = (hour, minute, full);
    if ui.state.home.labels.time == Some(key) {
        return Ok(());
    }
    let digits = ui
        .env
        .call_static_method(
            "java/time/format/DecimalStyle",
            "ofDefaultLocale",
            "()Ljava/time/format/DecimalStyle;",
            &[],
        )?
        .l()?;
    let zero = ui
        .env
        .call_method(&digits, "getZeroDigit", "()C", &[])?
        .c()?;
    let text = ui.js(&time_text(hour, minute, full, zero))?;
    let time = ui.find(TIME)?;
    for method in ["setText", "setContentDescription"] {
        ui.env.call_method(
            &time,
            method,
            "(Ljava/lang/CharSequence;)V",
            &[(&text).into()],
        )?;
    }
    ui.state.home.labels.time = Some(key);
    Ok(())
}

pub(super) fn update_date(ui: &mut Ui) -> Result {
    let now = ui
        .env
        .call_static_method(
            "java/time/LocalDateTime",
            "now",
            "()Ljava/time/LocalDateTime;",
            &[],
        )?
        .l()?;
    update_time(ui, &now)?;
    let today = ui
        .env
        .call_method(&now, "toLocalDate", "()Ljava/time/LocalDate;", &[])?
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
    // A battery broadcast can change the suffix many times in one day.
    if ui.state.home.labels.date.is_none_or(|(old, _)| old != day) {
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
        ui.state.home.labels.date_text = ui.str(&date)?.replace(".,", ",");
    }
    let mut date = ui.state.home.labels.date_text.clone();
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

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn clock_uses_the_system_hour_cycle_and_decimal_digits() {
        let latin = u16::from(b'0');
        for (hour, full, short) in [
            (0, "00:05", "12:05"),
            (1, "01:05", "1:05"),
            (11, "11:05", "11:05"),
            (12, "12:05", "12:05"),
            (13, "13:05", "1:05"),
            (23, "23:05", "11:05"),
        ] {
            assert_eq!(time_text(hour, 5, true, latin), full);
            assert_eq!(time_text(hour, 5, false, latin), short);
        }
        assert_eq!(time_text(14, 38, true, 0x0660), "١٤:٣٨");
        assert_eq!(time_text(14, 38, false, 0x0660), "٢:٣٨");
    }
}
