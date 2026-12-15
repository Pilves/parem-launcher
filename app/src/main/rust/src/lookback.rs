//! A guardian query ignores every close at the queried timestamp. After the
//! latest open, no closes means always open, one distinct close time means
//! open only at that time, and two distinct times mean always closed.

const CLOSED: i64 = 0;
const OPEN: i64 = 1;
const CLOSE: i64 = 2;
const ONLY_AT: i64 = 3;
const KIND_MASK: i64 = 0b11;

/// Fold [package ID << 2 | kind, timestamp] pairs directly into the front of
/// the batch. IDs are assigned in order of appearance, so a write can never
/// overwrite an unread row. A compacted batch can seed the next one.
pub(crate) fn compact(events: &mut [i64]) -> Option<&[i64]> {
    let (rows, tail) = events.as_chunks_mut::<2>();
    if !tail.is_empty() {
        return None;
    }
    let mut count = 0;
    for index in 0..rows.len() {
        let [tag, time] = rows[index];
        let id = usize::try_from(tag >> 2).ok()?;
        let package = tag & !KIND_MASK;
        let first = id == count;
        if id > count {
            return None;
        }
        let state = &mut rows[id];
        if first {
            *state = [package | CLOSED, 0];
            count += 1;
        }
        match tag & KIND_MASK {
            OPEN => *state = [package | OPEN, 0],
            CLOSE => match state[0] & KIND_MASK {
                OPEN => *state = [package | ONLY_AT, time],
                ONLY_AT if state[1] != time => *state = [package | CLOSED, 0],
                _ => {}
            },
            // These kinds appear only in the compact prefix of a later batch.
            CLOSED if first => {}
            ONLY_AT if first => *state = [package | ONLY_AT, time],
            _ => return None,
        }
    }
    Some(rows[..count].as_flattened())
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(kind: i64, package: i64, time: i64) -> [i64; 2] {
        [(package << 2) | kind, time]
    }

    #[test]
    fn a_close_without_an_open_stays_closed() {
        assert_eq!(compact(&mut row(CLOSE, 0, 10)).unwrap(), row(CLOSED, 0, 0));
    }

    #[test]
    fn repeated_closes_at_the_same_time_can_all_be_ignored() {
        let mut events = [
            row(OPEN, 0, 40),
            row(CLOSE, 0, i64::MIN),
            row(CLOSE, 0, i64::MIN),
        ];
        assert_eq!(
            compact(events.as_flattened_mut()).unwrap(),
            row(ONLY_AT, 0, i64::MIN)
        );
    }

    #[test]
    fn any_distinct_close_counts_until_the_next_open() {
        let mut events = [
            row(OPEN, 0, 40),
            row(CLOSE, 0, 20),
            row(CLOSE, 0, 30),
            row(OPEN, 0, 10),
        ];
        assert_eq!(
            compact(&mut events[..3].as_flattened().to_vec()).unwrap(),
            row(CLOSED, 0, 0)
        );
        assert_eq!(compact(events.as_flattened_mut()).unwrap(), row(OPEN, 0, 0));
    }

    #[test]
    fn splitting_a_log_at_any_row_keeps_the_same_package_index() {
        let events = [
            row(OPEN, 0, 0),
            row(OPEN, 1, 21),
            row(CLOSE, 2, 22),
            row(CLOSE, 1, 30),
            row(CLOSE, 0, 40),
            row(CLOSE, 1, 30),
            row(OPEN, 2, 28),
            row(CLOSE, 0, 50),
            row(OPEN, 3, 10),
        ];
        let expected = [
            row(CLOSED, 0, 0),
            row(ONLY_AT, 1, 30),
            row(OPEN, 2, 0),
            row(OPEN, 3, 0),
        ];
        for i in 0..=events.len() {
            let mut batch = events[..i].as_flattened().to_vec();
            let size = compact(&mut batch).unwrap().len();
            batch.truncate(size);
            batch.extend_from_slice(events[i..].as_flattened());
            assert_eq!(compact(&mut batch).unwrap(), expected.as_flattened());
        }
    }

    #[test]
    fn invalid_rows_and_sparse_ids_are_rejected() {
        assert!(compact(&mut [OPEN]).is_none());
        assert!(compact(&mut row(OPEN, -1, 0)).is_none());
        assert!(compact(&mut [i64::MAX, 0]).is_none());
        assert!(compact(&mut row(OPEN, 1, 0)).is_none());
        for state in [CLOSED, ONLY_AT] {
            assert!(compact(&mut [OPEN, 10, state, 20]).is_none());
        }
    }
}
