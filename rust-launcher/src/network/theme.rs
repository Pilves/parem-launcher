//! The theme schedule: fixed times or the sun at the weather place, ported
//! from ThemeScheduleManager, ThemeScheduleWorker and the theme sheet.
use super::{Job, jobs, store::Prefs, wallpaper};
use crate::{Result, Ui, calm::fill, schedule, sheet::Row};
use jni::JNIEnv;

pub(crate) const MANUAL: i32 = 0;
pub(crate) const SCHEDULED: i32 = 1;
pub(crate) const SUNRISE_SUNSET: i32 = 2;
// AppCompatDelegate night modes, as stored in APP_THEME.
pub(crate) const FOLLOW_SYSTEM: i32 = -1;
pub(crate) const LIGHT: i32 = 1;
pub(crate) const DARK: i32 = 2;

const MINUTE_NANOS: i64 = 60_000_000_000;

/// The local wall clock the Kotlin code read through java.time.
pub(crate) struct Now {
    pub nano_of_day: i64,
    pub day_of_year: i32,
    /// UTC offset at local noon today, so a DST change applies on the right day.
    pub noon_offset: i32,
    pub month: i32,
    pub day: i32,
    pub epoch_day: i64,
}

pub(crate) fn now(env: &mut JNIEnv) -> Result<Now> {
    env.with_local_frame(16, |env| {
        let time = env
            .call_static_method(
                "java/time/LocalDateTime",
                "now",
                "()Ljava/time/LocalDateTime;",
                &[],
            )?
            .l()?;
        let date = env
            .call_method(&time, "toLocalDate", "()Ljava/time/LocalDate;", &[])?
            .l()?;
        let clock = env
            .call_method(&time, "toLocalTime", "()Ljava/time/LocalTime;", &[])?
            .l()?;
        let zone = env
            .call_static_method(
                "java/time/ZoneId",
                "systemDefault",
                "()Ljava/time/ZoneId;",
                &[],
            )?
            .l()?;
        let noon = env
            .call_method(
                &date,
                "atTime",
                "(II)Ljava/time/LocalDateTime;",
                &[12.into(), 0.into()],
            )?
            .l()?;
        let zoned = env
            .call_method(
                &noon,
                "atZone",
                "(Ljava/time/ZoneId;)Ljava/time/ZonedDateTime;",
                &[(&zone).into()],
            )?
            .l()?;
        let offset = env
            .call_method(&zoned, "getOffset", "()Ljava/time/ZoneOffset;", &[])?
            .l()?;
        Ok(Now {
            nano_of_day: env.call_method(&clock, "toNanoOfDay", "()J", &[])?.j()?,
            day_of_year: env.call_method(&date, "getDayOfYear", "()I", &[])?.i()?,
            noon_offset: env
                .call_method(&offset, "getTotalSeconds", "()I", &[])?
                .i()?,
            month: env.call_method(&date, "getMonthValue", "()I", &[])?.i()?,
            day: env.call_method(&date, "getDayOfMonth", "()I", &[])?.i()?,
            epoch_day: env.call_method(&date, "toEpochDay", "()J", &[])?.j()?,
        })
    })
}

/// DateTimeFormatter "HH:mm": exactly two digits each, in range.
fn parse_time(text: &str) -> Option<i64> {
    let b = text.as_bytes();
    if b.len() != 5
        || b[2] != b':'
        || !b
            .iter()
            .enumerate()
            .all(|(i, c)| i == 2 || c.is_ascii_digit())
    {
        return None;
    }
    let hour = i64::from((b[0] - b'0') * 10 + (b[1] - b'0'));
    let minute = i64::from((b[3] - b'0') * 10 + (b[4] - b'0'));
    (hour < 24 && minute < 60).then_some(hour * 60 + minute)
}

/// The light and dark times as minutes of the day.
fn minutes(light: &str, dark: &str) -> (i64, i64) {
    (
        parse_time(light).unwrap_or(7 * 60),
        parse_time(dark).unwrap_or(19 * 60),
    )
}

/// The scheduled dark period runs from the dark time to the light time,
/// across midnight when needed. Equal times are never dark, as in Kotlin.
fn in_dark_period(light: &str, dark: &str, now: i64) -> bool {
    let (light, dark) = minutes(light, dark);
    let (light, dark) = (light * MINUTE_NANOS, dark * MINUTE_NANOS);
    if dark > light {
        now > dark || now < light
    } else {
        now > dark && now < light
    }
}

pub(crate) struct Schedule<'a> {
    pub mode: i32,
    pub light: &'a str,
    pub dark: &'a str,
    pub lat: &'a str,
    pub lng: &'a str,
}

impl Schedule<'_> {
    fn place(&self) -> Option<(f64, f64)> {
        Some((self.lat.parse().ok()?, self.lng.parse().ok()?))
    }
}

pub(crate) fn should_be_dark(s: &Schedule, now: &Now) -> bool {
    match s.mode {
        SCHEDULED => in_dark_period(s.light, s.dark, now.nano_of_day),
        SUNRISE_SUNSET => match s.place() {
            Some((lat, lng)) => {
                let [rise, set] = schedule::sunlight(lat, lng, now.day_of_year, now.noon_offset);
                now.nano_of_day < i64::from(rise) * MINUTE_NANOS
                    || now.nano_of_day > i64::from(set) * MINUTE_NANOS
            }
            // No place, or one that does not parse: the scheduled times
            None => in_dark_period(s.light, s.dark, now.nano_of_day),
        },
        _ => false,
    }
}

/// The times sunrise and sunset stand for until there is a place.
fn times_without_place(s: &Schedule) -> Option<[String; 2]> {
    if s.place().is_some() {
        return None;
    }
    let (light, dark) = minutes(s.light, s.dark);
    Some([light, dark].map(|minute| hhmm(minute as i32)))
}

/// Only a fixed light or dark choice can change on a schedule.
fn scheduled_change(schedule: &Schedule, now: &Now, app_theme: i32) -> Option<i32> {
    if !matches!(schedule.mode, SCHEDULED | SUNRISE_SUNSET) {
        return None;
    }
    let dark = should_be_dark(schedule, now);
    match app_theme {
        DARK if !dark => Some(LIGHT),
        LIGHT if dark => Some(DARK),
        _ => None,
    }
}

/// The theme job's work, on any thread. True if it switched the theme.
pub(super) fn run(env: &mut JNIEnv, prefs: &Prefs, token: u64) -> Result<bool> {
    apply_if_due(env, prefs, Some(token)).map(|(_, switched)| switched)
}

/// Home has no job token. Both callers use the current preferences so a
/// delayed worker and a returning activity agree without another wake-up.
/// Returns the theme now in effect and whether this call switched it.
pub(super) fn apply_if_due(
    env: &mut JNIEnv,
    prefs: &Prefs,
    token: Option<u64>,
) -> Result<(i32, bool)> {
    let stored = prefs.int(env, "APP_THEME", DARK)?;
    let mode = prefs.int(env, "THEME_SCHEDULE_MODE", MANUAL)?;
    if mode == MANUAL || !matches!(stored, LIGHT | DARK) {
        return Ok((stored, false));
    }
    let schedule = Schedule {
        mode,
        light: &prefs.string(env, "THEME_LIGHT_TIME", "07:00")?,
        dark: &prefs.string(env, "THEME_DARK_TIME", "19:00")?,
        lat: &prefs.string(env, "WEATHER_LAT", "")?,
        lng: &prefs.string(env, "WEATHER_LNG", "")?,
    };
    let Some(theme) = scheduled_change(&schedule, &now(env)?, stored) else {
        return Ok((stored, false));
    };
    // A settings change or the other caller can win while we read the clock.
    if prefs.int(env, "THEME_SCHEDULE_MODE", MANUAL)? == mode
        && prefs.string(env, "THEME_LIGHT_TIME", "07:00")? == schedule.light
        && prefs.string(env, "THEME_DARK_TIME", "19:00")? == schedule.dark
        && prefs.string(env, "WEATHER_LAT", "")? == schedule.lat
        && prefs.string(env, "WEATHER_LNG", "")? == schedule.lng
        && prefs.int(env, "APP_THEME", DARK)? == stored
        && token.is_none_or(|t| jobs::current(Job::Theme, t))
    {
        prefs.put_int(env, "APP_THEME", theme)?;
        wallpaper::invalidate();
        return Ok((theme, true));
    }
    Ok((prefs.int(env, "APP_THEME", DARK)?, false))
}

fn hhmm(minute_of_day: i32) -> String {
    format!("{:02}:{:02}", minute_of_day / 60, minute_of_day % 60)
}

/// promptScheduleTimes' lenient reading for the dialog's starting value.
fn dialog_minute(text: &str, default_hour: i32) -> i32 {
    let mut parts = text.split(':');
    let hour = parts
        .next()
        .and_then(|p| p.parse::<i32>().ok())
        .unwrap_or(default_hour);
    let minute = parts
        .next()
        .and_then(|p| p.parse::<i32>().ok())
        .unwrap_or(0);
    hour.saturating_mul(60).saturating_add(minute)
}

impl Ui<'_, '_> {
    pub(super) fn schedule(&self) -> Schedule<'_> {
        Schedule {
            mode: self.int("THEME_SCHEDULE_MODE", MANUAL),
            light: self.prefs_str("THEME_LIGHT_TIME").unwrap_or("07:00"),
            dark: self.prefs_str("THEME_DARK_TIME").unwrap_or("19:00"),
            lat: self.prefs_str("WEATHER_LAT").unwrap_or(""),
            lng: self.prefs_str("WEATHER_LNG").unwrap_or(""),
        }
    }

    fn prefs_str(&self, key: &str) -> Option<&str> {
        match self.state.prefs.values.get(key) {
            Some(crate::prefs::Value::String(s)) => Some(s),
            _ => None,
        }
    }

    /// The Appearance theme row's value.
    pub(crate) fn theme_summary(&mut self) -> String {
        let key = match (
            self.int("THEME_SCHEDULE_MODE", MANUAL),
            self.int("APP_THEME", DARK),
        ) {
            (SCHEDULED, _) => "scheduled",
            (SUNRISE_SUNSET, _) => "sunrise_sunset",
            (_, DARK) => "dark",
            (_, LIGHT) => "light",
            _ => "system_default",
        };
        self.s(key)
    }

    pub(super) fn theme_sheet(&mut self) -> Result {
        let schedule = self.int("THEME_SCHEDULE_MODE", MANUAL);
        let manual = schedule == MANUAL;
        let theme = self.int("APP_THEME", DARK);
        let title = self.s("theme_mode");
        let labels = [
            "light",
            "dark",
            "system_default",
            "scheduled",
            "sunrise_sunset",
        ]
        .map(|k| self.s(k));
        let [light, dark, system, scheduled, sun] = &labels;
        self.sheet(|ui, sheet| {
            sheet.title(ui, &title)?;
            sheet.row(ui, Row::new(light).choice(manual && theme == LIGHT), |ui| {
                ui.manual_theme(LIGHT)
            })?;
            sheet.row(ui, Row::new(dark).choice(manual && theme == DARK), |ui| {
                ui.manual_theme(DARK)
            })?;
            let follows = manual && theme != LIGHT && theme != DARK;
            let auto = ui.s("menu_automatic");
            let mut item = Row::new(&auto).keep_open();
            if !manual || follows {
                item = item.summary(&ui.theme_summary());
            }
            let [system, scheduled, sun] = [system.clone(), scheduled.clone(), sun.clone()];
            sheet.row(ui, item, move |ui| {
                ui.submenu(|ui, sheet| {
                    sheet.row(ui, Row::new(&system).choice(follows), |ui| {
                        ui.manual_theme(FOLLOW_SYSTEM)
                    })?;
                    sheet.row(
                        ui,
                        Row::new(&scheduled).choice(schedule == SCHEDULED),
                        |ui| ui.prompt_times(),
                    )?;
                    let mut row = Row::new(&sun).choice(schedule == SUNRISE_SUNSET);
                    let times = times_without_place(&ui.schedule());
                    if let Some([light, dark]) = times {
                        let template = ui.s("sunrise_sunset_no_place");
                        row = row.summary(&fill(&template, &[&light, &dark]));
                    }
                    sheet.row(ui, row, |ui| ui.scheduled_theme(SUNRISE_SUNSET))?;
                    Ok(())
                })
            })?;
            Ok(())
        })
    }

    fn manual_theme(&mut self, mode: i32) -> Result {
        wallpaper::invalidate();
        self.set_int("THEME_SCHEDULE_MODE", MANUAL)?;
        let old = self.int("APP_THEME", DARK);
        self.set_int("APP_THEME", mode)?;
        let plain = if old != mode && self.boolean("DAILY_WALLPAPER", false) {
            Some(wallpaper::Plain::Theme(match mode {
                DARK => true,
                LIGHT => false,
                _ => super::system_dark(self.env, self.activity)?,
            }))
        } else {
            None
        };
        self.update_jobs(false, true, plain)?;
        self.refresh()
    }

    /// Save both times together only after the second confirmation.
    fn prompt_times(&mut self) -> Result {
        let light = dialog_minute(&self.string_or("THEME_LIGHT_TIME", "07:00"), 7);
        let title = self.s("light_theme_from");
        self.pick_time(&title, light, true, |ui, minute| {
            let light = hhmm(minute);
            let dark = dialog_minute(&ui.string_or("THEME_DARK_TIME", "19:00"), 19);
            let title = ui.s("dark_theme_from");
            ui.pick_time(&title, dark, true, move |ui, minute| {
                ui.set_group([
                    (
                        "THEME_LIGHT_TIME",
                        crate::prefs::Value::String(light.clone()),
                    ),
                    ("THEME_DARK_TIME", crate::prefs::Value::String(hhmm(minute))),
                ])?;
                ui.scheduled_theme(SCHEDULED)
            })
        })
    }

    fn string_or(&self, key: &str, fallback: &str) -> String {
        self.prefs_str(key).unwrap_or(fallback).to_owned()
    }

    /// Applies at once instead of waiting for the job's next run.
    fn scheduled_theme(&mut self, mode: i32) -> Result {
        wallpaper::invalidate();
        self.set_int("THEME_SCHEDULE_MODE", mode)?;
        let now = now(self.env)?;
        let theme = if should_be_dark(&self.schedule(), &now) {
            DARK
        } else {
            LIGHT
        };
        if self.int("APP_THEME", DARK) != theme {
            self.set_int("APP_THEME", theme)?;
        }
        self.update_jobs(true, true, None)?;
        self.refresh()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn at(hour: i64, minute: i64, second: i64) -> Now {
        Now {
            nano_of_day: (hour * 3600 + minute * 60 + second) * 1_000_000_000,
            day_of_year: 172,
            noon_offset: 3 * 3600,
            month: 6,
            day: 21,
            epoch_day: 0,
        }
    }

    fn scheduled<'a>(light: &'a str, dark: &'a str) -> Schedule<'a> {
        Schedule {
            mode: SCHEDULED,
            light,
            dark,
            lat: "",
            lng: "",
        }
    }

    #[test]
    fn scheduled_period_wraps_midnight_and_is_exclusive_at_both_ends() {
        let s = scheduled("07:00", "19:00");
        assert!(should_be_dark(&s, &at(23, 0, 0)));
        assert!(should_be_dark(&s, &at(6, 59, 59)));
        assert!(!should_be_dark(&s, &at(7, 0, 0)));
        assert!(!should_be_dark(&s, &at(19, 0, 0)));
        assert!(should_be_dark(&s, &at(19, 0, 1)));
        let inverted = scheduled("19:00", "07:00");
        assert!(should_be_dark(&inverted, &at(12, 0, 0)));
        assert!(!should_be_dark(&inverted, &at(20, 0, 0)));
        assert!(!should_be_dark(&scheduled("08:00", "08:00"), &at(3, 0, 0)));
    }

    #[test]
    fn unreadable_times_fall_back_to_seven_and_nineteen() {
        for (light, dark) in [
            ("7:00", "19:00"),
            ("07:00", "24:00"),
            ("", "junk"),
            ("07:00 ", "19:0"),
        ] {
            let s = scheduled(light, dark);
            assert!(should_be_dark(&s, &at(20, 0, 0)), "{light} {dark}");
            assert!(!should_be_dark(&s, &at(12, 0, 0)), "{light} {dark}");
        }
        assert!(!should_be_dark(&scheduled("05:30", "23:15"), &at(23, 0, 0)));
    }

    #[test]
    fn sunrise_mode_uses_the_place_or_falls_back_to_the_times() {
        // Tallinn at midsummer: light at noon, dark well after midnight.
        let sun = Schedule {
            mode: SUNRISE_SUNSET,
            light: "07:00",
            dark: "19:00",
            lat: "59.43696",
            lng: "24.75353",
        };
        assert!(!should_be_dark(&sun, &at(12, 0, 0)));
        assert!(!should_be_dark(&sun, &at(21, 0, 0)));
        assert!(should_be_dark(&sun, &at(1, 0, 0)));
        assert_eq!(scheduled_change(&sun, &at(21, 0, 0), DARK), Some(LIGHT));
        let nowhere = Schedule { lat: "", ..sun };
        assert!(should_be_dark(&nowhere, &at(21, 0, 0)));
        assert_eq!(scheduled_change(&nowhere, &at(21, 0, 0), LIGHT), Some(DARK));
        let manual = Schedule {
            mode: MANUAL,
            ..scheduled("07:00", "19:00")
        };
        assert!(!should_be_dark(&manual, &at(23, 0, 0)));
    }

    #[test]
    fn sunrise_mode_names_its_times_only_without_a_place() {
        let sun = Schedule {
            mode: SUNRISE_SUNSET,
            ..scheduled("06:30", "21:15")
        };
        let times = |s: &Schedule| times_without_place(s).map(|t| t.join(" "));
        assert_eq!(times(&sun).as_deref(), Some("06:30 21:15"));
        let unreadable = Schedule {
            light: "",
            lat: "59.4",
            lng: "x",
            ..sun
        };
        assert_eq!(times(&unreadable).as_deref(), Some("07:00 21:15"));
        let tallinn = Schedule {
            lat: "59.43696",
            lng: "24.75353",
            ..scheduled("07:00", "19:00")
        };
        assert_eq!(times(&tallinn), None);
    }

    #[test]
    fn returning_after_a_switch_catches_up_once_in_either_direction() {
        let s = scheduled("07:00", "19:00");
        let morning = at(7, 0, 0);
        let evening = at(19, 0, 1);
        assert_eq!(scheduled_change(&s, &morning, DARK), Some(LIGHT));
        assert_eq!(scheduled_change(&s, &morning, LIGHT), None);
        assert_eq!(scheduled_change(&s, &evening, LIGHT), Some(DARK));
        assert_eq!(scheduled_change(&s, &evening, DARK), None);
    }

    #[test]
    fn only_fixed_choices_on_an_active_schedule_can_change() {
        let s = scheduled("07:00", "19:00");
        assert_eq!(scheduled_change(&s, &at(20, 0, 0), FOLLOW_SYSTEM), None);
        assert_eq!(scheduled_change(&s, &at(12, 0, 0), 3), None);
        for mode in [MANUAL, 99] {
            let off = Schedule { mode, ..s };
            assert_eq!(scheduled_change(&off, &at(12, 0, 0), DARK), None);
        }
    }

    #[test]
    fn dialog_times_are_read_leniently_and_stored_strictly() {
        assert_eq!(dialog_minute("06:30", 7), 390);
        assert_eq!(dialog_minute("x:15", 7), 435);
        assert_eq!(dialog_minute("21", 19), 1260);
        assert_eq!(hhmm(5), "00:05");
        assert_eq!(hhmm(1439), "23:59");
    }
}
