//! Keep the user's local calendar, time zone and 12/24-hour preference.
//! Never calculate a future wall time by adding 24-hour days to an instant.
use super::format_hint;
use crate::{Obj, Page, Result, Ui, action};
use jni::objects::JValue;

#[derive(Clone, Debug)]
pub(crate) enum Quick {
    Alarm(i32, String),
    Timer(i32, String),
    Event {
        start: i64,
        end: i64,
        all_day: bool,
        title: String,
    },
}

fn millis(ui: &mut Ui, local: &Obj) -> Result<i64> {
    let zone = ui
        .env
        .call_static_method(
            "java/time/ZoneId",
            "systemDefault",
            "()Ljava/time/ZoneId;",
            &[],
        )?
        .l()?;
    let zoned = ui
        .env
        .call_method(
            local,
            "atZone",
            "(Ljava/time/ZoneId;)Ljava/time/ZonedDateTime;",
            &[JValue::Object(&zone)],
        )?
        .l()?;
    let instant = ui
        .env
        .call_method(&zoned, "toInstant", "()Ljava/time/Instant;", &[])?
        .l()?;
    ui.env
        .call_method(&instant, "toEpochMilli", "()J", &[])?
        .j()
}

fn formatted(ui: &mut Ui, instant: i64, event: bool, all_day: bool) -> Result<String> {
    let locale = ui
        .env
        .call_static_method(
            "java/util/Locale",
            "getDefault",
            "()Ljava/util/Locale;",
            &[],
        )?
        .l()?;
    let mut skeleton = if event {
        "EEEdMMM".to_owned()
    } else {
        String::new()
    };
    if !all_day {
        let h24 = ui
            .env
            .call_static_method(
                "android/text/format/DateFormat",
                "is24HourFormat",
                "(Landroid/content/Context;)Z",
                &[JValue::Object(ui.activity)],
            )?
            .z()?;
        skeleton.push_str(if h24 { "Hm" } else { "hma" })
    }
    let pattern = ui.js(&skeleton)?;
    let best = ui
        .env
        .call_static_method(
            "android/text/format/DateFormat",
            "getBestDateTimePattern",
            "(Ljava/util/Locale;Ljava/lang/String;)Ljava/lang/String;",
            &[JValue::Object(&locale), JValue::Object(&pattern)],
        )?
        .l()?;
    let fmt = ui.env.new_object(
        "android/icu/text/SimpleDateFormat",
        "(Ljava/lang/String;Ljava/util/Locale;)V",
        &[JValue::Object(&best), JValue::Object(&locale)],
    )?;
    let date = ui
        .env
        .new_object("java/util/Date", "(J)V", &[JValue::Long(instant)])?;
    let display = ui
        .env
        .call_method(
            &fmt,
            "format",
            "(Ljava/util/Date;)Ljava/lang/String;",
            &[JValue::Object(&date)],
        )?
        .l()?;
    ui.str(&display)
}

fn with_label(mut time: String, label: &str) -> String {
    if !label.is_empty() {
        time.push_str(" · ");
        time.push_str(label);
    }
    time
}

// Only the day offset depends on the clock. Discard that field here so
// a partial command or a timer never needs an Android calendar lookup.
fn command_shape(command: &str) -> Option<[i32; 3]> {
    let [kind, time, _, label] = action::parse(command, 1, 0)?;
    Some([kind, time, label])
}

pub(super) fn parse(ui: &mut Ui, text: &str) -> Result<Option<(String, Quick)>> {
    let tokens: Vec<_> = text.split_whitespace().collect();
    if tokens.len() < 2 {
        return Ok(None);
    }
    let mut command = tokens.join(" ").to_lowercase();
    // Android's decimal character class also accepts e.g. full-width digits.
    if command.chars().any(|c| !c.is_ascii() && c.is_numeric()) {
        let mut ascii = String::new();
        for ch in command.chars() {
            if !ch.is_ascii() && ch.is_numeric() {
                let digit = ui
                    .env
                    .call_static_method(
                        "java/lang/Character",
                        "digit",
                        "(II)I",
                        &[JValue::Int(ch as i32), JValue::Int(10)],
                    )?
                    .i()?;
                if (0..=9).contains(&digit) {
                    ascii.push(char::from(b'0' + digit as u8));
                    continue;
                }
            }
            ascii.push(ch);
        }
        command = ascii;
    }
    let Some([kind, time, next]) = command_shape(&command) else {
        return Ok(None);
    };
    let label = tokens.get(next as usize..).unwrap_or_default().join(" ");
    if kind == 2 {
        let duration = with_label(action::duration_text(time), &label);
        return Ok(Some((
            format_hint(&ui.s("timer_hint"), &[&duration]),
            Quick::Timer(time, label),
        )));
    }
    let current = ui
        .env
        .call_static_method(
            "java/time/LocalDateTime",
            "now",
            "()Ljava/time/LocalDateTime;",
            &[],
        )?
        .l()?;
    let mut date = ui
        .env
        .call_method(&current, "toLocalDate", "()Ljava/time/LocalDate;", &[])?
        .l()?;
    if kind != 1 {
        let day = ui
            .env
            .call_method(&current, "getDayOfWeek", "()Ljava/time/DayOfWeek;", &[])?
            .l()?;
        let today = ui.env.call_method(&day, "getValue", "()I", &[])?.i()?;
        let now = ui.env.call_method(&current, "getHour", "()I", &[])?.i()? * 60
            + ui.env.call_method(&current, "getMinute", "()I", &[])?.i()?;
        let Some([_, _, days, _]) = action::parse(&command, today, now) else {
            return Ok(None);
        };
        if days != 0 {
            date = ui
                .env
                .call_method(
                    &date,
                    "plusDays",
                    "(J)Ljava/time/LocalDate;",
                    &[JValue::Long(days as i64)],
                )?
                .l()?;
        }
    }
    let start = ui
        .env
        .call_method(
            date,
            "atTime",
            "(II)Ljava/time/LocalDateTime;",
            &[JValue::Int(time / 60), JValue::Int(time % 60)],
        )?
        .l()?;
    let begin = millis(ui, &start)?;
    let all_day = kind == 4;
    let mut date = formatted(ui, begin, kind != 1, all_day)?;
    if kind == 1 {
        date = with_label(date, &label);
        return Ok(Some((
            format_hint(&ui.s("alarm_hint"), &[&date]),
            Quick::Alarm(time, label),
        )));
    }
    if all_day {
        date = format_hint(&ui.s("event_all_day"), &[&date])
    }
    let end = if all_day {
        ui.env.call_method(
            &start,
            "plusDays",
            "(J)Ljava/time/LocalDateTime;",
            &[JValue::Long(1)],
        )?
    } else {
        ui.env.call_method(
            &start,
            "plusHours",
            "(J)Ljava/time/LocalDateTime;",
            &[JValue::Long(1)],
        )?
    }
    .l()?;
    let end = millis(ui, &end)?;
    let hint = format_hint(&ui.s("event_hint"), &[&date, &label]);
    Ok(Some((
        hint,
        Quick::Event {
            start: begin,
            end,
            all_day,
            title: label,
        },
    )))
}

fn put(ui: &mut Ui, intent: &Obj, name: &str, value: JValue) -> Result {
    let key = ui.js(name)?;
    let args = [JValue::Object(&key), value];
    match args[1] {
        JValue::Long(_) => ui.env.call_method(
            intent,
            "putExtra",
            "(Ljava/lang/String;J)Landroid/content/Intent;",
            &args,
        ),
        JValue::Int(_) => ui.env.call_method(
            intent,
            "putExtra",
            "(Ljava/lang/String;I)Landroid/content/Intent;",
            &args,
        ),
        JValue::Bool(_) => ui.env.call_method(
            intent,
            "putExtra",
            "(Ljava/lang/String;Z)Landroid/content/Intent;",
            &args,
        ),
        _ => ui.env.call_method(
            intent,
            "putExtra",
            "(Ljava/lang/String;Ljava/lang/String;)Landroid/content/Intent;",
            &args,
        ),
    }?;
    Ok(())
}

impl Quick {
    pub(super) fn fire(&self, ui: &mut Ui) -> Result {
        let intent = match self {
            Self::Alarm(time, label) | Self::Timer(time, label) => {
                let alarm = matches!(self, Self::Alarm(..));
                let action = if alarm {
                    "android.intent.action.SET_ALARM"
                } else {
                    "android.intent.action.SET_TIMER"
                };
                let intent = ui.intent(action)?;
                if alarm {
                    put(
                        ui,
                        &intent,
                        "android.intent.extra.alarm.HOUR",
                        JValue::Int(time / 60),
                    )?;
                    put(
                        ui,
                        &intent,
                        "android.intent.extra.alarm.MINUTES",
                        JValue::Int(time % 60),
                    )?;
                } else {
                    put(
                        ui,
                        &intent,
                        "android.intent.extra.alarm.LENGTH",
                        JValue::Int(*time),
                    )?;
                }
                put(
                    ui,
                    &intent,
                    "android.intent.extra.alarm.SKIP_UI",
                    JValue::Bool(1),
                )?;
                if !label.is_empty() {
                    let message = ui.js(label)?;
                    put(
                        ui,
                        &intent,
                        "android.intent.extra.alarm.MESSAGE",
                        JValue::Object(&message),
                    )?;
                }
                intent
            }
            Self::Event {
                start,
                end,
                all_day,
                title,
            } => {
                let intent = ui.intent("android.intent.action.INSERT")?;
                let uri = ui
                    .env
                    .get_static_field(
                        "android/provider/CalendarContract$Events",
                        "CONTENT_URI",
                        "Landroid/net/Uri;",
                    )?
                    .l()?;
                ui.env.call_method(
                    &intent,
                    "setData",
                    "(Landroid/net/Uri;)Landroid/content/Intent;",
                    &[JValue::Object(&uri)],
                )?;
                put(ui, &intent, "beginTime", JValue::Long(*start))?;
                put(ui, &intent, "endTime", JValue::Long(*end))?;
                put(ui, &intent, "allDay", JValue::Bool(u8::from(*all_day)))?;
                let message = ui.js(title)?;
                put(ui, &intent, "title", JValue::Object(&message))?;
                intent
            }
        };
        // Clock actions skip UI. Close the drawer only if delivery succeeded.
        if ui
            .env
            .call_method(
                ui.activity,
                "startActivity",
                "(Landroid/content/Intent;)V",
                &[JValue::Object(&intent)],
            )
            .is_err()
        {
            ui.env.exception_clear()?;
            let text = ui.s("quick_action_no_app");
            return ui.toast(&text);
        }
        if !matches!(self, Self::Event { .. }) {
            let text = ui.s("quick_action_sent");
            ui.toast(&text)?;
        }
        ui.go(Page::Home)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_day_offset_can_change_with_wall_time() {
        for command in [
            "timer 1",
            "taimer 5m tee",
            "alarm 08:15 work",
            "event 12:00 lunch",
            "event monday away",
            "remind me at 4 pm pack",
            "tuleta meelde homme kell 6 buss",
        ] {
            for day in 1..=7 {
                for minute in [0, 719, 720, 1439] {
                    let live = action::parse(command, day, minute)
                        .map(|[kind, time, _, label]| [kind, time, label]);
                    assert_eq!(command_shape(command), live, "{command}");
                }
            }
        }
    }
}
