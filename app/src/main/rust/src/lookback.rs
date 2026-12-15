//! A guardian query ignores every close at the queried timestamp. After the
//! latest open, no closes means always open, one distinct close time means
//! open only at that time, and two distinct times mean always closed.

const CLOSED: i64 = 0;
const OPEN: i64 = 1;
const CLOSE: i64 = 2;
const ONLY_AT: i64 = 3;

/// Compact [kind, package ID, timestamp] triples in log order. IDs start at
/// zero in order of appearance. The resulting row at each ID can seed another
/// batch, so the caller need only retain one row per package between batches.
pub(crate) fn lookup(events: &[i64]) -> Vec<i64> {
    let (rows, tail) = events.as_chunks::<3>();
    if !tail.is_empty() {
        return Vec::new();
    }

    let mut states = Vec::new();
    for &[kind, package, time] in rows {
        let Ok(id) = usize::try_from(package) else {
            return Vec::new();
        };
        let first = id == states.len();
        if first {
            states.push([CLOSED, package, 0]);
        }
        let Some(state) = states.get_mut(id) else {
            return Vec::new();
        };
        match kind {
            OPEN => *state = [OPEN, package, 0],
            CLOSE => match state[0] {
                OPEN => *state = [ONLY_AT, package, time],
                ONLY_AT if state[2] != time => *state = [CLOSED, package, 0],
                _ => {}
            },
            // These kinds appear only in the compact prefix of a later batch.
            CLOSED if first => {}
            ONLY_AT if first => *state = [ONLY_AT, package, time],
            _ => return Vec::new(),
        }
    }
    states.into_flattened()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_close_without_an_open_stays_closed() {
        assert_eq!(lookup(&[CLOSE, 0, 10]), [CLOSED, 0, 0]);
    }

    #[test]
    fn repeated_closes_at_the_same_time_can_all_be_ignored() {
        let events = [OPEN, 0, 40, CLOSE, 0, i64::MIN, CLOSE, 0, i64::MIN];
        assert_eq!(lookup(&events), [ONLY_AT, 0, i64::MIN]);
    }

    #[test]
    fn any_distinct_close_counts_until_the_next_open() {
        let events = [OPEN, 0, 40, CLOSE, 0, 20, CLOSE, 0, 30, OPEN, 0, 10];
        assert_eq!(lookup(&events[..9]), [CLOSED, 0, 0]);
        assert_eq!(lookup(&events), [OPEN, 0, 0]);
    }

    #[test]
    fn splitting_a_log_at_any_row_keeps_the_same_package_index() {
        let events = [
            [OPEN, 0, 0],
            [OPEN, 1, 21],
            [CLOSE, 2, 22],
            [CLOSE, 1, 30],
            [CLOSE, 0, 40],
            [CLOSE, 1, 30],
            [OPEN, 2, 28],
            [CLOSE, 0, 50],
            [OPEN, 3, 10],
        ];
        let expected = [CLOSED, 0, 0, ONLY_AT, 1, 30, OPEN, 2, 0, OPEN, 3, 0];
        for i in 0..=events.len() {
            let mut batch = lookup(events[..i].as_flattened());
            batch.extend_from_slice(events[i..].as_flattened());
            assert_eq!(lookup(&batch), expected);
        }
    }

    #[test]
    fn invalid_rows_and_sparse_ids_do_not_allocate_by_id() {
        assert!(lookup(&[OPEN, 0]).is_empty());
        assert!(lookup(&[OPEN, -1, 0]).is_empty());
        assert!(lookup(&[OPEN, i64::MAX, 0]).is_empty());
        assert!(lookup(&[99, 0, 1]).is_empty());
    }
}
