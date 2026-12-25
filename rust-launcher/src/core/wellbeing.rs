//! Decisions that don't depend on Android state. Callers own the clocks,
//! stable package order, permission checks, caches and presentation.
use crate::{preferences::whitespace, usage};

const MINUTE: i64 = 60_000;

// WellbeingRowState.Row ordinals.
const OFF: i32 = 0;
const ON: i32 = 1;
const SCHEDULED: i32 = 2;
const AUTOMATIC: i32 = 3;
const SET_UP: i32 = 4;

pub(crate) fn focus_row(active: bool, scheduled: bool, windows: bool) -> i32 {
    if active {
        ON
    } else if scheduled && windows {
        SCHEDULED
    } else {
        OFF
    }
}

pub(crate) fn grayscale_row(granted: bool, manual: bool, focus: bool, limit: bool) -> i32 {
    if !granted {
        SET_UP
    } else if manual {
        ON
    } else if focus || limit {
        AUTOMATIC
    } else {
        OFF
    }
}

pub(crate) fn grayscale_wanted(
    manual: bool,
    on_focus: bool,
    active: bool,
    on_limit: bool,
    over: bool,
    app: bool,
) -> bool {
    manual || (on_focus && active) || (on_limit && over) || app
}

/// Both the displayed second and its next redraw use the same deadline.
/// No zero-delay redraw when a tick lands exactly on a second boundary.
pub(crate) fn pause_tick(elapsed: i64, seconds: i32, next: bool) -> i32 {
    let left = (i64::from(seconds) * 1000).wrapping_sub(elapsed.max(0));
    if left <= 0 {
        0
    } else if next {
        ((left - 1) % 1000 + 1) as i32
    } else {
        (left.wrapping_add(999) / 1000) as i32
    }
}

/// Trim nonempty CSV entries and return half-open UTF-16 ranges. The caller
/// takes the original substrings, preserving even unpaired surrogate units.
pub(crate) fn package_ranges(csv: &[u16]) -> Vec<i32> {
    let mut ranges = Vec::new();
    let mut offset = 0;
    for entry in csv.split(|&unit| unit == b',' as u16) {
        if let Some(first) = entry.iter().position(|&unit| !whitespace(unit)) {
            let last = entry.iter().rposition(|&unit| !whitespace(unit)).unwrap();
            ranges.extend([(offset + first) as i32, (offset + last + 1) as i32]);
        }
        offset += entry.len() + 1;
    }
    ranges
}

/// WeatherStaleness.Level ordinals. Missing timestamps and clock rollbacks
/// show a dim reading until a successful fetch.
pub(crate) fn weather_level(age: i64) -> i32 {
    const FRESH: i32 = 0;
    const STALE: i32 = 1;
    const EXPIRED: i32 = 2;
    if (0..3 * 60 * MINUTE).contains(&age) {
        FRESH
    } else if age >= 24 * 60 * MINUTE {
        EXPIRED
    } else {
        STALE
    }
}

/// The caller supplies plain decimal text, as BigDecimal.valueOf(x).toPlainString()
/// did, so a half-step never rounds down because of an intermediate binary multiply.
/// The first three fractional digits suffice for exact 0.05° HALF_UP.
pub(crate) fn weather_coordinate(decimal: &str) -> Option<String> {
    let unsigned = decimal.strip_prefix('-').unwrap_or(decimal);
    let (whole, fraction) = unsigned.split_once('.').unwrap_or((unsigned, ""));
    if whole.is_empty()
        || !whole
            .bytes()
            .chain(fraction.bytes())
            .all(|b| b.is_ascii_digit())
    {
        return None;
    }
    let milli = fraction
        .bytes()
        .map(|b| b - b'0')
        .chain([0; 3])
        .take(3)
        .fold(0_u16, |n, digit| n * 10 + u16::from(digit));
    let hundredths = (milli + 25) / 50 * 5;
    let mut digits = whole.as_bytes().to_vec();
    if hundredths == 100 {
        // A carry can cross any number of nines, including the leading one.
        let mut pos = digits.len();
        while pos > 0 && digits[pos - 1] == b'9' {
            pos -= 1;
            digits[pos] = b'0';
        }
        if pos == 0 {
            digits.insert(0, b'1');
        } else {
            digits[pos - 1] += 1;
        }
    }
    if decimal.starts_with('-') && (whole != "0" || hundredths != 0) {
        digits.insert(0, b'-');
    }
    digits.extend([
        b'.',
        b'0' + (hundredths % 100 / 10) as u8,
        b'0' + (hundredths % 10) as u8,
    ]);
    String::from_utf8(digits).ok()
}

/// Home refreshes at the minute. The shared reading is usable through its
/// final millisecond, but can never belong to another day.
pub(crate) fn stale_reading(now: i64, updated: i64, usage: bool, same_day: bool) -> bool {
    let age = now.wrapping_sub(updated);
    now < updated
        || if usage {
            !same_day || age > MINUTE
        } else {
            age >= MINUTE
        }
}

/// Reject early lookbacks (events may still arrive from before midnight),
/// a rollback since the last scan or a wall-clock step relative to uptime.
pub(crate) fn guardian_clocks(
    day_start: i64,
    created_wall: i64,
    created_elapsed: i64,
    last_wall: i64,
    now: i64,
    elapsed: i64,
) -> bool {
    let wall_delta = now.wrapping_sub(created_wall);
    let elapsed_delta = elapsed.wrapping_sub(created_elapsed);
    created_wall.wrapping_sub(day_start) >= 5 * MINUTE
        && now >= last_wall
        && wall_delta.wrapping_sub(elapsed_delta).wrapping_abs() <= 1000
}

/// Home omits zero-valued parts (-1) and has a distinct "under a minute"
/// reading (both parts omitted). Graph nodes always receive both numbers.
pub(crate) fn spoken_time(millis: i64, home: bool) -> [i64; 2] {
    if home && (1..MINUTE).contains(&millis) {
        return [-1, -1];
    }
    let total = if home { millis.max(0) } else { millis } / MINUTE;
    let (hours, minutes) = (total / 60, total % 60);
    [
        if home && hours == 0 { -1 } else { hours },
        if home && hours > 0 && minutes == 0 {
            -1
        } else {
            minutes
        },
    ]
}

// Each day has an entry count followed by (package index, milliseconds)
// pairs. A zero count is a real gap and must be kept.
fn take_day(records: &[i64]) -> Option<(&[[i64; 2]], &[i64])> {
    let (&count, records) = records.split_first()?;
    let size = usize::try_from(count).ok()?.checked_mul(2)?;
    let (entries, rest) = records.split_at_checked(size)?;
    Some((entries.as_chunks::<2>().0, rest))
}

fn totals(mut records: &[i64], packages: usize) -> Option<Vec<i64>> {
    let mut totals = vec![0_i64; packages];
    while !records.is_empty() {
        let (day, rest) = take_day(records)?;
        for &[package, millis] in day {
            let value = totals.get_mut(usize::try_from(package).ok()?)?;
            *value = value.wrapping_add(millis);
        }
        records = rest;
    }
    Some(totals)
}

/// Only the uninterrupted suffix of days with some positive usage counts.
/// The caller resolves tied deltas using the original UTF-16 package names.
pub(crate) fn weekly_days(
    current: &[i64],
    previous: &[i64],
    packages: i32,
    today: f64,
) -> Option<Vec<i64>> {
    let packages = usize::try_from(packages).ok()?;
    // Refuse a corrupt count before allocating by package id.
    if packages > current.len() / 2 + previous.len() / 2 {
        return None;
    }
    let (mut scan, mut kept) = (previous, previous);
    let mut days = 0;
    while !scan.is_empty() {
        let (day, rest) = take_day(scan)?;
        if day.iter().any(|entry| entry[1] > 0) {
            days += 1;
        } else {
            days = 0;
            kept = rest;
        }
        scan = rest;
    }
    if days < 3 {
        return None;
    }
    let mut review = usage::weekly(
        &totals(current, packages)?,
        &totals(kept, packages)?,
        days,
        today,
    )?;
    review.insert(3, i64::from(days));
    Some(review)
}

/// The week's daily average over the days since the first one with any use: a new
/// phone has nothing before it. Today, the last entry, counts as its elapsed part,
/// as in the review, and less than one day counts as a whole one.
pub(crate) fn daily_average(days: &[i64], today: f64) -> i64 {
    let recorded = days.iter().skip_while(|&&millis| millis <= 0).count();
    let elapsed = (recorded as f64 - 1.0 + today.clamp(0.0, 1.0)).max(1.0);
    let total = days.iter().copied().fold(0_i64, i64::wrapping_add);
    (total as f64 / elapsed) as i64
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn daily_average_covers_recorded_days_and_the_elapsed_part_of_today() {
        let hour = 60 * MINUTE;
        let mut week = [3 * hour; 7];
        assert_eq!(daily_average(&week, 1.0), 3 * hour);
        // Noon after half a usual day, the same divisor as the weekly review.
        week[6] = 3 * hour / 2;
        assert_eq!(daily_average(&week, 0.5), 3 * hour);
        // The first day on a new phone, then its second morning.
        assert_eq!(daily_average(&[0, 0, 0, 0, 0, 0, 2 * hour], 0.4), 2 * hour);
        assert_eq!(
            daily_average(&[0, 0, 0, 0, 0, 2 * hour, hour], 0.5),
            2 * hour
        );
        // An unused day after the first one still counts.
        assert_eq!(daily_average(&[0, 0, 0, 0, 3 * hour, 0, 0], 1.0), hour);
        assert_eq!(daily_average(&[0; 7], 0.5), 0);
        assert_eq!(daily_average(&[], 0.5), 0);
    }

    #[test]
    fn permission_and_manual_overrides_take_priority_in_settings() {
        assert_eq!(focus_row(true, true, true), ON);
        assert_eq!(focus_row(false, true, true), SCHEDULED);
        assert_eq!(focus_row(false, true, false), OFF);
        assert_eq!(grayscale_row(false, true, true, true), SET_UP);
        assert_eq!(grayscale_row(true, true, false, true), ON);
        assert_eq!(grayscale_row(true, false, false, true), AUTOMATIC);
        assert_eq!(grayscale_row(true, false, false, false), OFF);
        assert!(grayscale_wanted(false, false, false, false, false, true));
        assert!(grayscale_wanted(false, true, true, false, false, false));
        assert!(grayscale_wanted(false, false, false, true, true, false));
        assert!(!grayscale_wanted(false, false, true, false, true, false));
    }

    #[test]
    fn pause_redraw_always_lands_on_the_next_second() {
        for elapsed in 0..5000 {
            let left = pause_tick(elapsed, 5, false);
            let delay = pause_tick(elapsed, 5, true);
            assert!((1..=1000).contains(&delay));
            assert_eq!(pause_tick(elapsed + i64::from(delay), 5, false), left - 1);
            assert_eq!(pause_tick(elapsed + i64::from(delay) - 1, 5, false), left);
        }
        assert_eq!(pause_tick(-99, 5, false), 5);
        assert_eq!(pause_tick(5000, 5, true), 0);
        assert_eq!(pause_tick(10, -1, false), 0);
    }

    #[test]
    fn package_offsets_skip_empty_entries_without_normalizing_the_text() {
        let mut csv: Vec<_> = ",\u{1d}🦀\u{a0},,a,a,\u{85},".encode_utf16().collect();
        csv.push(0xd800);
        assert_eq!(package_ranges(&csv), [2, 4, 7, 8, 9, 10, 11, 12, 13, 14]);
        assert!(package_ranges(&[]).is_empty());
    }

    #[test]
    fn decimal_privacy_grid_handles_half_steps_and_carries() {
        for (decimal, expected) in [
            ("12.024999999999", "12.00"),
            ("-12.025", "-12.05"),
            ("1.074", "1.05"),
            ("1.075", "1.10"),
            ("-0.0001", "0.00"),
            ("99.975", "100.00"),
            ("-179.9999", "-180.00"),
            ("0.999", "1.00"),
            ("1234567890123456789012345", "1234567890123456789012345.00"),
        ] {
            assert_eq!(weather_coordinate(decimal).as_deref(), Some(expected));
        }
        assert_eq!(weather_coordinate("NaN"), None);
    }

    #[test]
    fn inclusive_and_exclusive_cache_deadlines_stay_distinct() {
        assert_eq!(weather_level(-1), 1);
        assert_eq!(weather_level(180 * MINUTE - 1), 0);
        assert_eq!(weather_level(180 * MINUTE), 1);
        assert_eq!(weather_level(1440 * MINUTE), 2);
        assert!(stale_reading(60_000, 0, false, true));
        assert!(!stale_reading(60_000, 0, true, true));
        assert!(stale_reading(60_001, 0, true, true));
        assert!(stale_reading(300, 400, true, true));
        assert!(stale_reading(300, 299, true, false));
    }

    #[test]
    fn guardian_rejects_midnight_races_backward_scans_and_clock_steps() {
        let usable =
            |created, last, now, elapsed| guardian_clocks(0, created, 100, last, now, elapsed);
        assert!(usable(300_000, 300_000, 302_000, 1100));
        assert!(!usable(299_999, 300_000, 302_000, 2100));
        assert!(!usable(300_000, 302_001, 302_000, 2100));
        assert!(!usable(300_000, 300_000, 302_000, 1099));
        assert!(!usable(300_000, 300_000, 302_000, 3101));
    }

    #[test]
    fn speech_and_graph_preserve_their_different_zero_rules() {
        assert_eq!(spoken_time(-100, true), [-1, 0]);
        assert_eq!(spoken_time(59_999, true), [-1, -1]);
        assert_eq!(spoken_time(59_999, false), [0, 0]);
        assert_eq!(spoken_time(3_600_000, true), [1, -1]);
        assert_eq!(spoken_time(3_600_000, false), [1, 0]);
        assert_eq!(spoken_time(-3_660_000, false), [-1, -1]);
    }

    #[test]
    fn weekly_comparison_starts_after_the_latest_nonpositive_day() {
        let mut previous = vec![1, 1, 700_000, 2, 0, -2, 1, 0];
        let day = [2, 0, 120_000, 1, -60_000];
        previous.extend(day.repeat(3));
        let current = [1, 0, 60_000].repeat(7);
        let review = weekly_days(&current, &previous, 2, 1.).unwrap();
        assert_eq!(review, [60_000, 60_000, 0, 3, 1, 60_000, 0, -60_000]);
        previous.push(0);
        assert_eq!(weekly_days(&current, &previous, 2, 1.), None);
    }

    #[test]
    fn broken_day_sizes_and_package_indices_cannot_drive_allocations() {
        let previous = [1, 0, 60_000].repeat(7);
        for broken in [&[i64::MAX][..], &[-1], &[1, 0], &[1, 1, 100], &[1, -1, 100]] {
            assert_eq!(weekly_days(broken, &previous, 1, 1.), None);
        }
        assert_eq!(weekly_days(&[], &previous, i32::MAX, 1.), None);
        assert_eq!(weekly_days(&[], &previous, -1, 1.), None);
        assert_eq!(weekly_days(&[], &[1, 0, 1, 0, 3], 1, 1.), None);
    }
}
