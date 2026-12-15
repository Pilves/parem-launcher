//! Local wall-clock schedules. Android supplies the calendar day, minute and
//! timezone offset, and resolves a chosen wall-clock time back to an instant.

const DAY: i32 = 1440;
const WEEK: i32 = 7 * DAY;
const INACTIVE: i32 = i32::MIN;
const NO_END: i32 = -1;
const UNLIMITED: i64 = -1;

/// Manual focus ends at its deadline, but the persisted enabled flag is
/// cleared only *after* the deadline. The signs distinguish these cases.
pub(crate) fn timer(end: i64, now: i64) -> i32 {
    if end == UNLIMITED {
        1
    } else {
        end.cmp(&now) as i32
    }
}

pub(crate) fn deadline(now: i64, minutes: i32) -> i64 {
    if minutes == -1 {
        UNLIMITED
    } else {
        now.wrapping_add(i64::from(minutes) * 60_000)
    }
}

fn valid([days, start, end]: [i32; 3]) -> bool {
    (1..=0x7f).contains(&days) && (0..DAY).contains(&start) && (0..DAY).contains(&end)
}

// Kotlin Char.isWhitespace includes the file/group/record/unit separators
// but excludes NEXT LINE. Non-ASCII decimal digits are mapped by the caller.
fn whitespace(c: char) -> bool {
    (c.is_whitespace() && c != '\u{85}') || ('\u{1c}'..='\u{1f}').contains(&c)
}

/// Each "days,start,end" record survives intact or is dropped as a whole.
pub(crate) fn parse(text: &str) -> Vec<i32> {
    let mut result = Vec::new();
    for entry in text.split(';') {
        let mut fields = entry.split(',');
        let mut number = || fields.next()?.trim_matches(whitespace).parse::<i32>().ok();
        if let (Some(days), Some(start), Some(end)) = (number(), number(), number()) {
            let window = [days, start, end];
            if fields.next().is_none() && valid(window) {
                result.extend(window);
            }
        }
    }
    result
}

/// The launch gate and label need the end of the run. Pausing an always-on
/// schedule instead lasts until the latest currently active window ends.
pub(crate) fn stored_run(text: &str, day: i32, minute: i32, pause: bool) -> i32 {
    let [run, current] = focus(&parse(text), day, minute);
    if pause && run == NO_END { current } else { run }
}

/// Return the end of the merged run and the latest end of any individual
/// window covering now. Both are minutes from today's midnight, even when
/// the day that started the window was yesterday. Monday is bit zero.
pub(crate) fn focus(windows: &[i32], day: i32, minute: i32) -> [i32; 2] {
    let (triples, _) = windows.as_chunks::<3>();
    if triples.is_empty() || !(0..DAY).contains(&minute) {
        return [INACTIVE; 2];
    }
    // Sort once by local start. Visiting days in order then produces sorted
    // intervals without allocating a separate copy for each day of the week.
    let mut ordered: Vec<_> = triples.iter().copied().filter(|w| valid(*w)).collect();
    ordered.sort_unstable_by_key(|w| w[1]);

    let (mut run, mut current) = (INACTIVE, INACTIVE);
    let day = day.rem_euclid(7);
    'week: for offset in -1..=7 {
        let mask = 1 << (day + offset).rem_euclid(7);
        for &[days, start, end] in &ordered {
            if days & mask == 0 {
                continue;
            }
            let from = offset * DAY + start;
            if from > minute.max(run) {
                break 'week; // A gap before the next start ends the run.
            }
            // Equal endpoints denote a full day. The upper bound is exclusive.
            let until = offset * DAY + end + if end <= start { DAY } else { 0 };
            if until <= minute {
                continue;
            }
            if from <= minute {
                current = current.max(until);
            }
            run = run.max(until);
            if run >= minute + WEEK {
                return [NO_END, current];
            }
        }
    }
    [run, current]
}

/// Sunrise and sunset in local minutes. Use the offset at local noon on the
/// requested date so a daylight-saving transition is applied on the right day.
pub(crate) fn sunlight(lat: f64, lng: f64, day_of_year: i32, offset_seconds: i32) -> [i32; 2] {
    let phase = (360.0 / 365.0 * (f64::from(day_of_year) - 81.0)).to_radians();
    let declination = (23.45 * phase.sin()).to_radians();
    let cos_angle = -lat.to_radians().tan() * declination.tan();
    if cos_angle > 1.0 {
        return [10 * 60, 14 * 60]; // polar night
    }
    if cos_angle < -1.0 {
        return [2 * 60, 22 * 60]; // midnight sun
    }
    let equation_minutes = 9.87 * (2.0 * phase).sin() - 7.53 * phase.cos() - 1.5 * phase.sin();
    let noon_utc = 12.0 - lng / 15.0 - equation_minutes / 60.0;
    let half_day = cos_angle.acos().to_degrees() / 15.0;
    let offset = f64::from(offset_seconds) / 3600.0;
    let minute = |hours: f64| {
        // Keep the original hour normalization and fractional-minute
        // truncation, including its rounding at exact minute boundaries.
        let local = (hours.clamp(0.0, 23.99) % 24.0 + 24.0) % 24.0;
        let h = local as i32;
        h * 60 + ((local - f64::from(h)) * 60.0) as i32
    };
    let rise = minute(noon_utc - half_day + offset);
    let set = minute(noon_utc + half_day + offset);
    if rise < set {
        [rise, set]
    } else {
        [6 * 60, 22 * 60]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manual_expiry_is_strictly_later_than_the_last_active_instant() {
        let end = deadline(10, 5);
        assert_eq!(end, 300_010);
        assert_eq!(timer(end, end - 1), 1);
        assert_eq!(timer(end, end), 0);
        assert_eq!(timer(end, end + 1), -1);
        assert_eq!(deadline(42, -1), UNLIMITED);
        assert_eq!(timer(UNLIMITED, i64::MAX), 1);
        assert_eq!(deadline(100, 0), 100);
        assert_eq!(deadline(i64::MAX, 1), i64::MIN + 59_999);
    }

    #[test]
    fn direct_schedule_check_merges_before_choosing_the_pause_boundary() {
        let always = "127,1320,420;127,420,1320";
        assert_eq!(stored_run(always, 6, 1340, false), NO_END);
        assert_eq!(stored_run(always, 6, 1340, true), DAY + 420);
        assert_eq!(stored_run("1,1,6;1,6,12", 0, 3, true), 12);
        assert_eq!(stored_run("1,1,6;1,6,12", 0, 12, true), INACTIVE);
        assert_eq!(stored_run("unusable", 1, 100, false), INACTIVE);
    }

    #[test]
    fn parses_only_complete_valid_records_and_preserves_order() {
        let raw = "bad;0,2,3;128,0,1;31,1440,1;1,1,-1;1,2,3,;4,5;;\u{1c}+31, 0540 ,1020\u{a0};\u{85}2,1,3;127,1320,420;1,9999999999999,2;64,-0,1439";
        assert_eq!(parse(raw), [31, 540, 1020, 127, 1320, 420, 64, 0, 1439]);
        assert!(parse("").is_empty());
    }

    #[test]
    fn merges_unsorted_windows_but_reports_only_current_ends_for_the_override() {
        let schedule = [31, 720, 1020, 31, 540, 710, 31, 700, 720];
        assert_eq!(focus(&schedule, 0, 539), [INACTIVE; 2]);
        assert_eq!(focus(&schedule, 0, 540), [1020, 710]);
        assert_eq!(focus(&schedule, 0, 700), [1020, 720]);
        assert_eq!(focus(&schedule, 0, 720), [1020, 1020]);
        assert_eq!(focus(&schedule, 0, 1020), [INACTIVE; 2]);
        assert_eq!(focus(&schedule, 5, 720), [INACTIVE; 2]);
        assert_eq!(focus(&[0, 540, 1020], 0, 720), [INACTIVE; 2]);
        assert_eq!(focus(&[], 0, 720), [INACTIVE; 2]);
    }

    #[test]
    fn sunday_overnight_chains_into_monday() {
        let windows = [64, 1320, 420, 1, 420, 540];
        assert_eq!(focus(&windows, 6, 1320), [DAY + 540, DAY + 420]);
        assert_eq!(focus(&windows, 0, 419), [540, 420]);
        assert_eq!(focus(&windows, 0, 420), [540, 540]);
        assert_eq!(focus(&windows, 0, 540), [INACTIVE; 2]);
        assert_eq!(focus(&windows, 6, 60), [INACTIVE; 2]);
    }

    #[test]
    fn full_days_and_a_one_minute_gap_at_the_weekly_horizon() {
        assert_eq!(focus(&[1, 600, 600], 1, 599), [600, 600]);
        assert_eq!(focus(&[1, 600, 600], 1, 600), [INACTIVE; 2]);
        assert_eq!(focus(&[127, 0, 0], 0, 1), [NO_END, DAY]);
        let mut windows = [1, 720, 0, 126, 0, 0, 1, 0, 719];
        assert_eq!(focus(&windows, 0, 720), [WEEK + 719, DAY]);
        windows[8] = 720;
        assert_eq!(focus(&windows, 0, 720), [NO_END, DAY]);
    }

    #[test]
    fn respects_seasons_and_fractional_timezone_offsets() {
        assert_eq!(sunlight(59.437, 24.754, 172, 10800), [253, 1351]);
        assert_eq!(sunlight(59.437, 24.754, 355, 7200), [568, 910]);
        assert_eq!(sunlight(0., 0., 80, 0), [367, 1087]);
        assert_eq!(sunlight(0., 0., 81, 19800), [697, 1417]);
        assert_eq!(sunlight(66.5, 53., 366, 12600), [672, 771]);
    }

    #[test]
    fn polar_clamps_and_unusable_daylight_intervals() {
        assert_eq!(sunlight(78., 15., 355, 7200), [600, 840]);
        assert_eq!(sunlight(78., 15., 172, 10800), [120, 1320]);
        assert_eq!(sunlight(0., 180., 180, 0), [0, 363]);
        assert_eq!(sunlight(0., -180., 180, 0), [1083, 1439]);
        assert_eq!(sunlight(0., -180., 180, 14 * 3600), [360, 1320]);
        assert_eq!(sunlight(f64::NAN, 0., 20, 0), [360, 1320]);
    }
}
