//! Screen-time calculations over query-local IDs. Android owns the event log
//! and decides whether a close needs a lookback before sending the batch.

use std::cmp::Reverse;
use std::collections::BTreeSet;

const OPEN: i64 = 1;
const CLOSE: i64 = 2;
const UNMATCHED_CLOSE: i64 = 3;
const SHUTDOWN: i64 = 4;
const STARTUP: i64 = 5;

/// Return [begin, end, package] triples in the order spans are completed.
/// Only tests read spans one by one; they pin the replay behind `totals`.
#[cfg(test)]
pub(crate) fn sessions(start: i64, events: &[i64]) -> Vec<i64> {
    let mut spans = Vec::new();
    replay(start, events, |begin, end, package| {
        spans.extend([begin, end, package as i64]);
    });
    spans
}

/// Equivalent to grouping completed spans by package and summing durations.
/// The first span, even a zero-length one, determines each package's position.
pub(crate) fn totals(start: i64, events: &[i64]) -> Vec<i64> {
    let mut positions = Vec::new();
    let mut sums = Vec::new();
    replay(start, events, |begin, end, package| {
        if package >= positions.len() {
            positions.resize(package + 1, None);
        }
        let index = *positions[package].get_or_insert_with(|| {
            sums.push([package as i64, 0_i64]);
            sums.len() - 1
        });
        sums[index][1] = sums[index][1].wrapping_add(end.wrapping_sub(begin));
    });
    sums.into_flattened()
}

#[derive(Default)]
struct App {
    starts: Vec<Option<i64>>,
    // Scanning a few slots costs less than maintaining a tree for the
    // common case of one or two activities. Index larger apps once.
    active: BTreeSet<(i64, usize)>,
    // How far closes without an open have counted since the query start.
    counted: i64,
}

impl App {
    const SMALL: usize = 8;

    /// True on the first open of this component since startup.
    fn open(&mut self, id: usize, time: i64) -> bool {
        let first = id == self.starts.len();
        if first {
            if id == Self::SMALL {
                self.active.extend(
                    self.starts
                        .iter()
                        .enumerate()
                        .filter_map(|(id, t)| t.map(|time| (time, id))),
                );
            }
            self.starts.push(None);
        }
        let Some(slot) = self.starts.get_mut(id) else {
            return false;
        };
        let previous = slot.replace(time);
        if self.starts.len() > Self::SMALL {
            if let Some(begin) = previous {
                self.active.remove(&(begin, id));
            }
            self.active.insert((time, id));
        }
        first
    }

    fn close(&mut self, id: usize, time: i64) -> Option<(i64, i64)> {
        let begin = self.starts.get_mut(id)?.take()?;
        let other = if self.starts.len() > Self::SMALL {
            self.active.remove(&(begin, id));
            self.active.first().map(|&(time, _)| time)
        } else {
            self.starts.iter().flatten().copied().min()
        };
        Some((begin, other.unwrap_or(time).max(begin)))
    }
}

/// Event pairs [header, timestamp] from calm::usage.
/// The high 4 bits are the kind, followed by two 30-bit IDs. Android
/// LongArrays have fewer than 2^30 pairs, so every ID fits its field.
/// Packages are numbered per query, components within one package since boot.
fn replay(mut start: i64, events: &[i64], mut emit: impl FnMut(i64, i64, usize)) {
    const ID_MASK: i64 = (1 << 30) - 1;
    let rows = events.as_chunks::<2>().0;
    let mut order: Vec<(usize, usize)> = Vec::new();
    let mut apps = Vec::new();
    for &[header, time] in rows {
        let kind = header >> 60;
        let pkg = ((header >> 30) & ID_MASK) as usize;
        let id = (header & ID_MASK) as usize;
        // A fresh ID must be next in sequence. Never allocate by an unchecked
        // package or component ID, even on a malformed batch.
        if pkg == apps.len() && matches!(kind, OPEN | UNMATCHED_CLOSE) {
            apps.push(App::default());
        }
        match kind {
            OPEN => {
                if apps.get_mut(pkg).is_some_and(|app| app.open(id, time)) {
                    order.push((pkg, id));
                }
            }
            CLOSE => {
                if let Some((begin, end)) = apps.get_mut(pkg).and_then(|app| app.close(id, time)) {
                    emit(begin, end, pkg);
                }
            }
            UNMATCHED_CLOSE => {
                if let Some(app) = apps.get_mut(pkg) {
                    // Two screens of one app can both be open at the query start.
                    let begin = app.counted.max(start);
                    app.counted = time.max(begin);
                    emit(begin, app.counted, pkg);
                }
            }
            SHUTDOWN => {
                // Even closed components retain their first insertion order.
                // Shutdown uses the raw timestamp even if the clock moved backwards.
                for &(pkg, id) in &order {
                    let app = &mut apps[pkg];
                    if let Some(begin) = app.starts[id].take() {
                        emit(begin, time, pkg);
                        app.active.clear();
                    }
                }
            }
            STARTUP => {
                start = time;
                // Package IDs remain valid for totals already accumulated.
                for (pkg, _) in order.drain(..) {
                    apps[pkg].starts.clear();
                    apps[pkg].active.clear();
                }
            }
            _ => {}
        }
    }
}

/// Totals share the same package-name order. Return the two daily averages,
/// percent change, then (index, daily change) pairs for risers and fallers.
pub(crate) fn weekly(
    current: &[i64],
    previous: &[i64],
    last_days: i32,
    fraction: f64,
) -> Option<Vec<i64>> {
    if current.len() != previous.len() || last_days < 3 {
        return None;
    }
    let last_days = i64::from(last_days);
    let days = 6.0 + fraction.clamp(0.0, 1.0);
    // Kotlin sums each week before truncating to milliseconds per day.
    let sum = |values: &[i64]| values.iter().copied().fold(0_i64, i64::wrapping_add);
    let average = |total: i64| (total as f64 / days) as i64;
    let this_avg = average(sum(current));
    let last_avg = sum(previous) / last_days;
    if last_avg <= 0 {
        return None;
    }
    let percent = this_avg.wrapping_sub(last_avg) as f64 * 100.0 / last_avg as f64;
    // Kotlin roundToInt rounds a negative half towards positive infinity.
    let rounded = if percent.fract() == -0.5 {
        percent.ceil()
    } else {
        percent.round()
    } as i32;

    let mut changes = Vec::new();
    for (index, (&now, &then)) in current.iter().zip(previous).enumerate() {
        let change = average(now).wrapping_sub(then / last_days);
        if change.unsigned_abs() >= 60_000 {
            changes.push((index, change));
        }
    }
    // Rising apps first, largest absolute change first on both sides.
    changes
        .sort_unstable_by_key(|&(index, delta)| (delta < 0, Reverse(delta.unsigned_abs()), index));
    let mut result = Vec::with_capacity(3 + 2 * changes.len());
    result.extend([this_avg, last_avg, i64::from(rounded)]);
    for (index, delta) in changes {
        result.extend([index as i64, delta]);
    }
    Some(result)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn records(events: &[[i64; 4]]) -> Vec<i64> {
        events
            .iter()
            .flat_map(|&[kind, pkg, id, time]| [(kind << 60) | (pkg << 30) | id, time])
            .collect()
    }

    #[test]
    fn duplicate_opens_replace_and_duplicate_closes_are_ignored() {
        let events = [
            [OPEN, 0, 0, 110],
            [OPEN, 0, 0, 115],
            [CLOSE, 0, 1, 120],
            [CLOSE, 0, 0, 125],
            [CLOSE, 0, 0, 130],
            [OPEN, 0, 1, 140],
        ];
        assert_eq!(sessions(100, &records(&events)), [115, 125, 0]);
    }

    #[test]
    fn close_uses_earliest_remaining_open_in_the_same_package() {
        let events = [
            [OPEN, 0, 0, 110],
            [OPEN, 1, 0, 115],
            [OPEN, 0, 1, 130],
            [OPEN, 0, 2, 120],
            [OPEN, 0, 3, 120],
            [CLOSE, 0, 0, 135],
            [CLOSE, 0, 2, 140],
            [CLOSE, 0, 1, 145],
            [CLOSE, 0, 3, 150],
            [CLOSE, 1, 0, 155],
        ];
        assert_eq!(
            sessions(100, &records(&events)),
            [
                110, 120, 0, 120, 120, 0, 130, 130, 0, 120, 150, 0, 115, 155, 1
            ]
        );
    }

    #[test]
    fn shutdown_preserves_first_open_order_across_closes_and_reopens() {
        let events = [
            [OPEN, 0, 0, 100],
            [CLOSE, 0, 0, 110],
            [OPEN, 1, 0, 120],
            [OPEN, 0, 0, 130],
            [SHUTDOWN, 0, 0, 150],
            [CLOSE, 0, 0, 160],
            [OPEN, 1, 0, 170],
            [OPEN, 0, 0, 180],
            [SHUTDOWN, 0, 0, 175],
        ];
        assert_eq!(
            sessions(90, &records(&events)),
            [
                100, 110, 0, 130, 150, 0, 120, 150, 1, 180, 175, 0, 170, 175, 1
            ]
        );
    }

    #[test]
    fn startup_resets_query_start_pending_opens_and_order() {
        let events = [
            [UNMATCHED_CLOSE, 0, 0, 90],
            [UNMATCHED_CLOSE, 0, 0, 110],
            [OPEN, 0, 0, 115],
            [STARTUP, 0, 0, 120],
            [UNMATCHED_CLOSE, 0, 0, 130],
            [OPEN, 1, 0, 140],
            [OPEN, 0, 0, 145],
            [SHUTDOWN, 0, 0, 150],
        ];
        assert_eq!(
            sessions(100, &records(&events)),
            [
                100, 100, 0, 100, 110, 0, 120, 130, 0, 140, 150, 1, 145, 150, 0
            ]
        );
    }

    #[test]
    fn unmatched_closes_of_one_app_never_count_the_same_time_twice() {
        let events = [
            [UNMATCHED_CLOSE, 0, 0, 130],
            [UNMATCHED_CLOSE, 1, 0, 140],
            [UNMATCHED_CLOSE, 0, 0, 150],
            [UNMATCHED_CLOSE, 0, 0, 145],
        ];
        assert_eq!(
            sessions(100, &records(&events)),
            [100, 130, 0, 100, 140, 1, 130, 150, 0, 150, 150, 0]
        );
        assert_eq!(totals(100, &records(&events)), [0, 50, 1, 40]);
    }

    #[test]
    fn totals_preserve_first_span_order_zero_durations_and_shutdown_clock_changes() {
        let events = [
            [OPEN, 0, 0, 110],
            [OPEN, 1, 0, 120],
            [CLOSE, 1, 0, 170],
            [UNMATCHED_CLOSE, 2, 0, 90],
            [CLOSE, 0, 0, 140],
            [OPEN, 1, 0, 200],
            [SHUTDOWN, 0, 0, 190],
            [OPEN, 3, 0, 210],
        ];
        assert_eq!(totals(100, &records(&events)), [1, 40, 2, 0, 0, 30]);
    }

    #[test]
    fn totals_wrap_duration_and_sum_like_kotlin_long() {
        let events = [
            [OPEN, 0, 0, 0],
            [CLOSE, 0, 0, i64::MAX],
            [OPEN, 0, 0, 1],
            [CLOSE, 0, 0, 2],
            [OPEN, 1, 0, i64::MIN],
            [CLOSE, 1, 0, i64::MAX],
        ];
        assert_eq!(totals(0, &records(&events)), [0, i64::MIN, 1, -1]);
    }

    #[test]
    fn sparse_or_invalid_ids_cannot_grow_the_index() {
        let huge = (1 << 30) - 1;
        let events = records(&[
            [OPEN, huge, 0, 100],
            [UNMATCHED_CLOSE, huge, 0, 101],
            [OPEN, 0, huge, 102],
            [CLOSE, 0, huge, 103],
            [OPEN, 0, 0, 104],
            [CLOSE, 0, 0, 105],
        ]);
        assert_eq!(sessions(0, &events), [104, 105, 0]);
        assert_eq!(totals(0, &events), [0, 1]);
    }

    #[test]
    fn large_app_index_keeps_existing_opens_and_duplicate_timestamps() {
        let mut events = Vec::new();
        for id in 0..=App::SMALL as i64 {
            events.push([OPEN, 0, id, 100 + id]);
        }
        events.extend([
            [OPEN, 0, 2, 101],
            [CLOSE, 0, 0, 200],
            [CLOSE, 0, 1, 201],
            [CLOSE, 0, 2, 202],
        ]);
        assert_eq!(
            sessions(0, &records(&events)),
            [100, 101, 0, 101, 101, 0, 101, 103, 0]
        );
    }

    #[test]
    fn weekly_requires_comparable_history() {
        assert_eq!(weekly(&[100], &[200], 2, 1.0), None);
        assert_eq!(weekly(&[100], &[2], 3, 1.0), None);
        assert_eq!(weekly(&[100], &[], 3, 1.0), None);
    }

    #[test]
    fn incomplete_days_and_pruned_history_use_different_divisors() {
        let hour = 3_600_000;
        assert_eq!(
            weekly(&[19 * hour], &[9 * hour], 3, 1.0 / 3.0),
            Some(vec![3 * hour, 3 * hour, 0])
        );
        assert_eq!(weekly(&[7, 5], &[6, 8], 7, -0.1), Some(vec![2, 2, 0]));
        assert_eq!(weekly(&[7, 5], &[6, 8], 7, 1.1), Some(vec![1, 2, -50]));
    }

    #[test]
    fn half_percent_ties_round_up_in_both_directions() {
        assert_eq!(weekly(&[7 * 39], &[7 * 40], 7, 1.0), Some(vec![39, 40, -2]));
        assert_eq!(weekly(&[7 * 41], &[7 * 40], 7, 1.0), Some(vec![41, 40, 3]));
    }

    #[test]
    fn week_orders_changes_by_magnitude_then_package_and_includes_exact_minutes() {
        let current = [60_000, 120_000, 0, 60_000, 0, 0, 59_999].map(|v| v * 7);
        let previous = [0, 0, 60_000, 0, 120_000, 60_000, 0].map(|v| v * 7);
        assert_eq!(
            weekly(&current, &previous, 7, 1.0),
            Some(vec![
                299_999, 240_000, 25, 1, 120_000, 0, 60_000, 3, 60_000, 4, -120_000, 2, -60_000, 5,
                -60_000
            ])
        );
    }
}
