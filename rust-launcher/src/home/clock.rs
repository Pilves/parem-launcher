//! Home uses one clock, date and battery subscription. Format labels only
//! when their values change, including after a locale or time-zone change.
use super::{alignment, input::pass_swipes, option, shadow, slots::Link};
use crate::{MATCH, Obj, Page, Result, Ui, WRAP, calm::fill, network, now_ms};

const WEATHER: i32 = 1001;
const DATE: i32 = 1002;
const TIME: i32 = 1006;
const USAGE: i32 = 1003;
const ROLE: i32 = 1004;
const HELD: i32 = 1008;
const HELD_LINE: i32 = 1009;
const VISIBLE: i32 = 0;
const INVISIBLE: i32 = 4;
const GONE: i32 = 8;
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
    let heading = title.clone();
    let choose = move |ui: &mut Ui| {
        ui.state.picker_current = Link::from_prefs(ui, prefix).selection();
        ui.pick_app(title.clone(), move |ui, app, previous| {
            ui.save_app_link(prefix, Some(app))?;
            ui.enter(previous)
        })
    };
    if Link::from_prefs(ui, prefix).package.is_empty() {
        return choose(ui);
    }
    ui.sheet(|ui, sheet| {
        sheet.title(ui, &heading)?;
        option(ui, sheet, "change_app", choose)?;
        option(ui, sheet, "home_rust_system", move |ui| {
            ui.save_app_link(prefix, None)?;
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
    ui.on_long(view, move |ui| super::pick_clock(ui, clock))?;
    pass_swipes(ui, view)
}

// The number of held notifications, always on one line. When the date leaves
// little room, the middle goes first, so the number itself stays readable.
fn held_text<'j>(ui: &mut Ui<'_, 'j>, id: i32, start: i32, gap: i32) -> Result<Obj<'j>> {
    let label = held_label(ui, 0)?;
    let held = ui.text(&label, 16.)?;
    ui.set_id(&held, id)?;
    ui.env
        .call_method(&held, "setSingleLine", "(Z)V", &[true.into()])?;
    let middle = ui
        .env
        .get_static_field(
            "android/text/TextUtils$TruncateAt",
            "MIDDLE",
            "Landroid/text/TextUtils$TruncateAt;",
        )?
        .l()?;
    ui.env.call_method(
        &held,
        "setEllipsize",
        "(Landroid/text/TextUtils$TruncateAt;)V",
        &[(&middle).into()],
    )?;
    ui.gravity(&held, super::CENTER_VERTICAL)?;
    ui.pad(&held, start, gap, 3, gap)?;
    shadow(ui, &held)?;
    ui.on_click(&held, |ui| ui.quiet())?;
    pass_swipes(ui, &held)?;
    Ok(held)
}

/// Returns the header's height and, when Home may show the number of held
/// notifications below it, that line for `add_held`.
pub(super) fn render<'j>(ui: &mut Ui<'_, 'j>, parent: &Obj) -> Result<(i32, Option<Obj<'j>>)> {
    let mode = ui.int("DATE_TIME_VISIBILITY", 1);
    if ui.state.default_home.is_none() {
        ui.state.default_home = ui.home_role();
    }
    let role = !ui.boolean("HIDE_SET_DEFAULT_LAUNCHER", false)
        && ui.state.default_home != Some(true)
        && ui.can_be_home();
    let compact = ui.state.height < ui.dp(500);
    let inline = compact && ui.state.width >= ui.dp(580);
    let quiet = ui.quiet_enabled();
    ui.state.home.labels = Labels {
        visible: matches!(mode, 1 | 2),
        show_time: mode == 1,
        role_visible: role,
        quiet,
        ..Labels::default()
    };
    if !matches!(mode, 1 | 2) && !role {
        // The gap above the shortcuts has room for the line at any text size.
        let gap = ui.dp(56);
        let held = held_text(ui, HELD_LINE, 23, 0)?;
        add_held(ui, parent, &held, gap, true)?;
        return Ok((gap, None));
    }
    let top = ui.column()?;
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
        pass_swipes(ui, &text)?;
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
        // MATCH takes the height of the date and never adds to it.
        let held = held_text(ui, HELD, 12, 0)?;
        set_visibility(ui, &held, GONE)?;
        ui.add(&row, &held, WRAP, MATCH)?;
        // Only the text takes taps, so double tap still works beside it.
        ui.add(&info, &row, WRAP, WRAP)?;
    }
    if role {
        let title = ui.s("make_parem_home");
        let text = ui.text(&title, 16.)?;
        ui.set_id(&text, ROLE)?;
        ui.gravity(&text, alignment(ui) | super::CENTER_VERTICAL)?;
        if alignment(ui) == super::START {
            // The row is as wide as Home, so an English text would start on
            // the left of a right-to-left page.
            crate::sheet::align_start(ui, &text)?;
        }
        shadow(ui, &text)?;
        ui.on_click(&text, |ui| ui.set_default_home())?;
        ui.on_long(&text, |ui| {
            ui.set_boolean("HIDE_SET_DEFAULT_LAUNCHER", true)?;
            ui.refresh()?;
            super::message(ui, "set_as_default_launcher")
        })?;
        pass_swipes(ui, &text)?;
        ui.add(&top, &text, MATCH, ui.dp(48))?;
    }
    ui.add(parent, &top, MATCH, WRAP)?;
    let height = super::measured_height(ui, &top)?;
    // A short, wide window has more room beside the date than below it.
    let held = if quiet && (!inline || !matches!(mode, 1 | 2)) {
        Some(held_text(ui, HELD_LINE, 23, 8)?)
    } else {
        None
    };
    Ok((height, held))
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
    pub(super) quiet: bool,
    held_below: bool,
    date: Option<(i64, i32)>,
    date_text: String,
    zero: Option<u16>,
    time: Option<(i32, i32, bool)>,
    weather: Option<(String, bool)>,
    usage: Option<i64>,
    held: usize,
    // A battery or hour-format change may already have redrawn the date
    // before the first minute tick of a new day.
    usage_day: Option<i64>,
}

// Use the original h:mm and HH:mm patterns, with the locale's decimal
// digits. There is no need to parse a date-time pattern on every tick.
fn time_text(hour: i32, minute: i32, full: bool, zero: u16) -> String {
    let ascii = if full {
        format!("{hour:02}:{minute:02}")
    } else {
        format!("{}:{minute:02}", (hour + 11) % 12 + 1)
    };
    local_digits(ascii, zero)
}

fn local_digits(ascii: String, zero: u16) -> String {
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

// Android replaces these labels on configuration changes, including locale.
fn zero_digit(ui: &mut Ui) -> Result<u16> {
    if let Some(zero) = ui.state.home.labels.zero {
        return Ok(zero);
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
    ui.state.home.labels.zero = Some(zero);
    Ok(zero)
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
    let zero = zero_digit(ui)?;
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

// Day and month go in the order of the phone's language. ICU defaults to
// another calendar in some regions. Home shows the Gregorian date there too.
fn short_date(ui: &mut Ui) -> Result<String> {
    let locale = ui
        .env
        .call_static_method(
            "android/icu/util/ULocale",
            "getDefault",
            "()Landroid/icu/util/ULocale;",
            &[],
        )?
        .l()?;
    let calendar = ui.js("calendar")?;
    let gregorian = ui.js("gregorian")?;
    let locale = ui
        .env
        .call_method(
            &locale,
            "setKeywordValue",
            "(Ljava/lang/String;Ljava/lang/String;)Landroid/icu/util/ULocale;",
            &[(&calendar).into(), (&gregorian).into()],
        )?
        .l()?;
    let skeleton = ui.js("EEEdMMM")?;
    let format = ui
        .env
        .call_static_method(
            "android/icu/text/DateFormat",
            "getInstanceForSkeleton",
            "(Ljava/lang/String;Landroid/icu/util/ULocale;)Landroid/icu/text/DateFormat;",
            &[(&skeleton).into(), (&locale).into()],
        )?
        .l()?;
    let now = ui.env.new_object("java/util/Date", "()V", &[])?;
    let date = ui
        .env
        .call_method(
            &format,
            "format",
            "(Ljava/util/Date;)Ljava/lang/String;",
            &[(&now).into()],
        )?
        .l()?;
    ui.str(&date)
}

fn date_label(date: &str, battery: Option<(&str, i32, u16)>) -> String {
    let text = if let Some((template, level, zero)) = battery {
        let value = local_digits(level.to_string(), zero);
        fill(template, &[date, &value])
    } else {
        date.to_owned()
    };
    // An abbreviation loses its period before a comma. A day number keeps
    // it, because some languages, such as Hungarian, write "25.,".
    let mut label = String::with_capacity(text.len());
    for ch in text.chars() {
        if ch == ','
            && label
                .strip_suffix('.')
                .is_some_and(|word| !word.ends_with(char::is_numeric))
        {
            label.pop();
        }
        label.push(ch);
    }
    label
}

/// Return the same local day used for the date label, even across midnight.
pub(super) fn update_date(ui: &mut Ui) -> Result<i64> {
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
        return Ok(day);
    }
    // A battery broadcast can change the suffix many times in one day.
    if ui.state.home.labels.date.is_none_or(|(old, _)| old != day) {
        ui.state.home.labels.date_text = short_date(ui)?;
    }
    let date = if (1..=100).contains(&level) {
        let zero = zero_digit(ui)?;
        let template = ui.s("day_battery");
        date_label(
            &ui.state.home.labels.date_text,
            Some((&template, level, zero)),
        )
    } else {
        date_label(&ui.state.home.labels.date_text, None)
    };
    let view = ui.find(DATE)?;
    ui.set_text(&view, &date)?;
    ui.state.home.labels.date = Some((day, level));
    Ok(day)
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
            (ui.home_fg() & 0x00ff_ffff) | i32::MIN
        } else {
            ui.home_fg()
        },
    )?;
    ui.state.home.labels.weather = reading;
    Ok(())
}

pub(crate) fn refresh_held(ui: &mut Ui) -> Result {
    if ui.state.page != Page::Home {
        return Ok(());
    }
    let count = ui.held();
    if ui.state.home.labels.held == count {
        return Ok(());
    }
    let text = held_label(ui, count)?;
    for id in [HELD, HELD_LINE] {
        let view = ui.find(id)?;
        if !view.is_null() {
            ui.set_text(&view, &text)?;
        }
    }
    show_held(ui, count, ui.state.home.labels.held_below)?;
    ui.state.home.labels.held = count;
    Ok(())
}

fn held_label(ui: &mut Ui, count: usize) -> Result<String> {
    let zero = zero_digit(ui)?;
    let number = local_digits(count.to_string(), zero);
    Ok(fill(&ui.s("quiet_held"), &[&number]))
}

fn set_visibility(ui: &mut Ui, view: &Obj, value: i32) -> Result {
    ui.env
        .call_method(view, "setVisibility", "(I)V", &[value.into()])?
        .v()
}

// The line keeps its height while nothing is held, so the shortcuts stay
// where they are when the first notification is held.
fn line_visibility(count: usize, below: bool) -> i32 {
    match (below, count) {
        (false, _) => GONE,
        (true, 0) => INVISIBLE,
        (true, _) => VISIBLE,
    }
}

fn show_held(ui: &mut Ui, count: usize, below: bool) -> Result {
    let beside = if below || count == 0 { GONE } else { VISIBLE };
    for (id, value) in [(HELD_LINE, line_visibility(count, below)), (HELD, beside)] {
        let view = ui.find(id)?;
        if !view.is_null() {
            set_visibility(ui, &view, value)?;
        }
    }
    Ok(())
}

/// Adds the line that `render` returned. Home knows only later if it fits.
pub(super) fn add_held(ui: &mut Ui, parent: &Obj, line: &Obj, height: i32, below: bool) -> Result {
    ui.state.home.labels.held_below = below;
    set_visibility(ui, line, line_visibility(0, below))?;
    ui.add(parent, line, WRAP, height)
}

/// Moves the number between its own line and the end of the date.
pub(super) fn place_held(ui: &mut Ui, below: bool) -> Result {
    if ui.state.home.labels.held_below == below {
        return Ok(());
    }
    show_held(ui, ui.state.home.labels.held, below)?;
    ui.state.home.labels.held_below = below;
    Ok(())
}

fn update_usage(ui: &mut Ui, granted: bool) -> Result {
    if !ui.state.home.labels.visible {
        return Ok(());
    }
    // Stay blank until there is a count to show, so 0m always means none.
    let reading = granted
        .then(|| ui.usage_total())
        .flatten()
        .map(|millis| millis.max(0));
    let before = ui.state.home.labels.usage;
    if before == reading {
        return Ok(());
    }
    let usage = ui.find(USAGE)?;
    if before.is_some() != reading.is_some() {
        let visibility = if reading.is_some() { 0 } else { 8 };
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

#[derive(Clone, Copy)]
enum Refresh {
    Full,
    Minute,
}

impl Refresh {
    fn needs_usage(self, previous: Option<i64>, day: i64) -> bool {
        matches!(self, Self::Full) || previous != Some(day)
    }
}

fn fallback_delay(now: i64) -> i64 {
    MINUTE - now.rem_euclid(MINUTE) + 50
}

/// Recheck usage on Home entry, resume and explicit clock or zone changes.
pub(crate) fn refresh_clock(ui: &mut Ui) -> Result {
    refresh(ui, Refresh::Full)
}

pub(super) fn minute_tick(ui: &mut Ui) -> Result {
    refresh(ui, Refresh::Minute)
}

fn refresh(ui: &mut Ui, reason: Refresh) -> Result {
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
    // An item its app withdrew leaves when its hold ends without telling the
    // listener, so returning to Home always counts again.
    if crate::services::held_changed() || matches!(reason, Refresh::Full) {
        refresh_held(ui)?;
        ui.recount_held();
    }
    // Hidden Home labels have no screen-time consumer. The drawer and
    // app-limit checks request their own readings when needed.
    if !ui.state.home.labels.visible {
        return Ok(());
    }
    let day = update_date(ui)?;
    update_weather(ui)?;
    // Some devices may refuse receiver registration. Only those need a timer.
    if ui.state.home.updates.is_none() && ui.state.resumed && !ui.state.home.clock_scheduled {
        ui.after(fallback_delay(now_ms()), |ui| {
            ui.state.home.clock_scheduled = false;
            if ui.state.resumed && ui.state.home.updates.is_none() {
                minute_tick(ui)?;
            }
            Ok(())
        })?;
        ui.state.home.clock_scheduled = true;
    }
    // Home itself is excluded from screen time. Replaying a full day of
    // UsageEvents on idle minute ticks cannot add to its total.
    if !reason.needs_usage(ui.state.home.labels.usage_day, day) {
        return Ok(());
    }
    let granted = ui.usage_granted();
    update_usage(ui, granted)?;
    ui.refresh_usage_if_granted(granted, |ui| {
        if ui.state.page == Page::Home && ui.state.home.labels.visible {
            let granted = ui.usage_granted();
            update_usage(ui, granted)?;
        }
        Ok(())
    })?;
    ui.state.home.labels.usage_day = Some(day);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn minute_ticks_skip_unchanged_usage_but_follow_local_day_rollovers() {
        assert!(Refresh::Minute.needs_usage(None, 42));
        assert!(!Refresh::Minute.needs_usage(Some(42), 42));
        assert!(Refresh::Minute.needs_usage(Some(42), 43));
        assert!(Refresh::Minute.needs_usage(Some(42), 41));
        assert!(Refresh::Full.needs_usage(Some(42), 42));
    }

    #[test]
    fn fallback_ticks_stay_aligned_across_midnight_without_replaying_usage() {
        let midnight = 24 * 60 * MINUTE;
        let now = midnight - 1;
        let first = now + fallback_delay(now);
        assert_eq!(first, midnight + 50);
        assert!(Refresh::Minute.needs_usage(Some(0), first / midnight));
        let second = first + fallback_delay(first);
        assert_eq!(second, midnight + MINUTE + 50);
        assert!(!Refresh::Minute.needs_usage(Some(1), second / midnight));
    }

    #[test]
    fn date_abbreviations_and_battery_digits_match_the_original() {
        let template = "%s, %d%%";
        assert_eq!(date_label("Di., 15 Dez.", None), "Di, 15 Dez.");
        assert_eq!(
            date_label("Di., 15 Dez.", Some((template, 75, 48))),
            "Di, 15 Dez, 75%"
        );
        assert_eq!(
            date_label("الثلاثاء, 15 ديسمبر", Some((template, 81, 0x660))),
            "الثلاثاء, 15 ديسمبر, ٨١%"
        );
        assert_eq!(
            date_label("dec. 25., P", Some((template, 75, 48))),
            "dec. 25., P, 75%"
        );
    }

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
