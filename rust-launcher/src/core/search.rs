// drawer::index owns normalization and the raw case-insensitive comparison. Each
// packed key is [UTF-16 length, word count, word lengths..., code units...].
#[derive(Clone, Copy)]
struct Key<'a> {
    text: &'a [i32],
    lengths: &'a [i32],
}

impl<'a> Key<'a> {
    fn take(input: &mut &'a [i32]) -> Option<Self> {
        let (&[size, count], body) = input.split_first_chunk()?;
        let (lengths, body) = body.split_at_checked(usize::try_from(count).ok()?)?;
        let (text, rest) = body.split_at_checked(usize::try_from(size).ok()?)?;
        let mut remaining = size;
        for &length in lengths {
            if length <= 0 || length > remaining {
                return None;
            }
            remaining -= length;
        }
        // Check the high bits in one vectorizable pass. Unpaired surrogates
        // still fit in 16 bits and are valid Kotlin Char values.
        let bits = text.iter().fold(0_i32, |acc, &unit| acc | unit);
        if remaining != 0 || bits as u32 > 0xffff {
            return None;
        }
        *input = rest;
        Some(Self { text, lengths })
    }

    fn words(self) -> impl Iterator<Item = &'a [i32]> {
        let mut text = self.text;
        self.lengths.iter().map(move |&length| {
            let (word, rest) = text.split_at(length as usize);
            text = rest;
            word
        })
    }

    fn ordered_prefixes(self, query: Key) -> bool {
        let mut words = self.words();
        query.lengths.len() <= self.lengths.len()
            && query
                .words()
                .all(|token| words.any(|w| w.starts_with(token)))
    }

    fn rank(self, query: Key, settings: bool, failure: &mut Vec<usize>) -> i32 {
        let q = query.text;
        if self.text.starts_with(q) {
            return 0;
        }
        if self.text.len() < q.len() {
            return -1;
        }
        if settings {
            return if self.ordered_prefixes(query) { 1 } else { -1 };
        }
        if self.words().skip(1).any(|word| word.starts_with(q)) {
            return 1;
        }
        let initials = q.len() >= 2
            && q.len() <= self.lengths.len()
            && self.words().zip(q).all(|(word, &c)| word[0] == c);
        if initials
            || (query.lengths.len() >= 2 && self.ordered_prefixes(query))
            || contains(self.text, q, failure)
        {
            return 2;
        }
        -1
    }
}

// Short queries use a direct scan. For long pasted text, Knuth-Morris-Pratt
// bounds repeated-prefix searches to linear time. Build its table at most once
// per batch, and only if a label can actually contain the query.
fn contains(text: &[i32], q: &[i32], failure: &mut Vec<usize>) -> bool {
    if q.len() == 1 {
        return text.contains(&q[0]);
    }
    if q.len() <= 8 {
        return text.windows(q.len()).any(|w| w[0] == q[0] && w == q);
    }
    fn advance(q: &[i32], failure: &[usize], mut matched: usize, c: i32) -> usize {
        while matched > 0 && q[matched] != c {
            matched = failure[matched - 1];
        }
        matched + usize::from(q[matched] == c)
    }

    if failure.is_empty() {
        failure.resize(q.len(), 0);
        for i in 1..q.len() {
            failure[i] = advance(q, failure, failure[i - 1], q[i]);
        }
    }
    let mut matched = 0;
    for &c in text {
        matched = advance(q, failure, matched, c);
        if matched == q.len() {
            return true;
        }
    }
    false
}

/// A malformed query or label invalidates the batch, including earlier results.
fn visit(
    mut labels: &[i32],
    mut query: &[i32],
    settings: bool,
    mut emit: impl FnMut(i32),
) -> Option<()> {
    let key = Key::take(&mut query)?;
    if !query.is_empty() {
        return None;
    }
    let mut failure = Vec::new();
    while !labels.is_empty() {
        let label = Key::take(&mut labels)?;
        emit(label.rank(key, settings, &mut failure));
    }
    Some(())
}

/// Emit one rank per input row, keeping duplicates and ties in list order.
pub(crate) fn ranks(labels: &[i32], query: &[i32], settings: bool) -> Vec<i32> {
    let mut result = Vec::new();
    if visit(labels, query, settings, |rank| result.push(rank)).is_none() {
        return Vec::new();
    }
    result
}

/// A title prefix wins over an ordered word match, even in a later row.
/// Aliases follow their title in the packed index, so ties keep row order.
pub(crate) fn setting(labels: &[i32], query: &[i32]) -> i32 {
    let (mut index, mut best, mut best_rank) = (0, -1, 2);
    let valid = visit(labels, query, true, |rank| {
        if rank >= 0 && rank < best_rank {
            best = index;
            best_rank = rank;
        }
        index += 1;
    });
    valid.map_or(-1, |_| best)
}

/// The immutable snapshot holds Android's tie order. Walk its index once
/// per rank, stopping as soon as the requested number of contacts is found.
pub(crate) fn contacts(ranks: &[i32], order: &[i32], limit: i32) -> Option<Vec<i32>> {
    if ranks.len() != order.len() || limit < 0 {
        return None;
    }
    let limit = (limit as usize).min(order.len());
    let mut matches = Vec::new();
    if limit == 0 {
        return Some(matches);
    }
    for wanted in 0..=2 {
        for &i in order {
            if *ranks.get(i as usize)? == wanted {
                matches.push(i);
                if matches.len() == limit {
                    return Some(matches);
                }
            }
        }
    }
    Some(matches)
}

/// One triple per shortcut. A parent-app hit vetoes the shortcut, and
/// crossing from the app name to the shortcut requires multiple tokens.
pub(crate) fn shortcuts(ranks: &[i32], order: &[i32], multi: bool, limit: i32) -> Option<Vec<i32>> {
    let (rows, rest) = ranks.as_chunks::<3>();
    if !rest.is_empty() || rows.len() != order.len() || limit < 0 {
        return None;
    }
    let mut matches = Vec::new();
    for &i in order {
        if matches.len() == limit as usize {
            break;
        }
        let &[label, combined, app] = rows.get(i as usize)?;
        if app < 0 && (label >= 0 || (multi && combined >= 0)) {
            matches.push(i);
        }
    }
    Some(matches)
}

/// Stable descending order keeps the drawer's original tie order, including
/// rows for different profiles or activities with the same package name.
pub(crate) fn usage_order(weights: &[i64]) -> Vec<i32> {
    // Both the input length and the result indices are JVM array indices.
    let mut order: Vec<_> = (0..weights.len() as i32).collect();
    order.sort_by_key(|&i| std::cmp::Reverse(weights[i as usize]));
    order
}

#[cfg(test)]
mod tests {
    use super::*;

    fn key(text: &str) -> Vec<i32> {
        let words: Vec<_> = text.split_whitespace().collect();
        let lengths: Vec<_> = words
            .iter()
            .map(|w| w.encode_utf16().count() as i32)
            .collect();
        let mut packed = vec![lengths.iter().sum(), lengths.len() as i32];
        packed.extend(lengths);
        packed.extend(words.iter().flat_map(|w| w.encode_utf16()).map(i32::from));
        packed
    }

    fn rows(labels: &[&str]) -> Vec<i32> {
        labels.iter().flat_map(|s| key(s)).collect()
    }

    #[test]
    fn setting_prefers_the_first_full_prefix_without_accepting_partial_batches() {
        let mut labels = rows(&["show apps", "apps", "apps list", "show list"]);
        assert_eq!(setting(&labels, &key("ap")), 1);
        assert_eq!(setting(&labels, &key("li")), 2);
        assert_eq!(setting(&labels, &key("sh li")), 3);
        assert_eq!(setting(&labels, &key("none")), -1);
        labels.push(50);
        assert_eq!(setting(&labels, &key("ap")), -1);
    }

    #[test]
    fn contacts_use_rank_then_display_order_and_never_reserve_an_untrusted_limit() {
        let ranks = [1, 0, -1, 2, 0, 0];
        let order = [2, 3, 4, 1, 0, 5];
        assert_eq!(contacts(&ranks, &order, 0), Some(vec![]));
        assert_eq!(contacts(&ranks, &order, 1), Some(vec![4]));
        assert_eq!(
            contacts(&ranks, &order, i32::MAX),
            Some(vec![4, 1, 5, 0, 3])
        );
        assert_eq!(contacts(&ranks, &order[..2], 1), None);
        assert_eq!(contacts(&[1], &[-1], 1), None);
        assert_eq!(contacts(&ranks, &order, -1), None);
    }

    #[test]
    fn shortcuts_exclude_parent_queries_and_respect_the_display_limit() {
        let ranks = [0, 1, 2, -1, 1, -1, 1, 2, -1];
        let order = [0, 1, 2];
        assert_eq!(shortcuts(&ranks, &order, false, 5), Some(vec![2]));
        assert_eq!(shortcuts(&ranks, &order, true, 1), Some(vec![1]));
        assert_eq!(shortcuts(&ranks, &[2, 1, 0], true, 5), Some(vec![2, 1]));
        assert_eq!(shortcuts(&ranks, &order, true, 0), Some(vec![]));
        assert_eq!(shortcuts(&ranks[1..], &order, false, 1), None);
        assert_eq!(shortcuts(&ranks, &[3, 1, 2], true, 1), None);
    }

    #[test]
    fn keeps_rank_order_duplicates_and_empty_keys() {
        let labels = rows(&["roadmap", "maps", "google maps", "", "maps", "remap"]);
        assert_eq!(ranks(&labels, &key("map"), false), [2, 0, 1, -1, 0, 2]);
        assert_eq!(ranks(&labels, &key("map"), true), [-1, 0, 1, -1, 0, -1]);
        for settings in [false, true] {
            assert_eq!(ranks(&labels, &key(""), settings), [0; 6]);
            assert!(ranks(&[], &key("map"), settings).is_empty());
        }
    }

    #[test]
    fn initials_must_start_at_the_first_word_and_skip_no_words() {
        let labels = rows(&["google maps", "the google maps", "google earth maps", "gm"]);
        assert_eq!(ranks(&labels, &key("gm"), false), [2, -1, -1, 0]);
        assert_eq!(ranks(&labels, &key("gm"), true), [-1, -1, -1, 0]);
        assert_eq!(ranks(&labels, &key("g m"), false), [2, 2, 2, 0]);
        assert_eq!(ranks(&labels, &key("g m"), true), [1, 1, 1, 0]);
    }

    #[test]
    fn tokens_can_skip_words_but_must_advance_and_keep_order() {
        let labels = rows(&["the grand exchange", "exchange the grand", "the exchange"]);
        for (settings, matched) in [(true, 1), (false, 2)] {
            assert_eq!(
                ranks(&labels, &key("th ex"), settings),
                [matched, -1, matched]
            );
            assert_eq!(ranks(&labels, &key("th th"), settings), [-1; 3]);
        }
        let labels = rows(&["launcher", "launch er", "the launcher"]);
        assert_eq!(ranks(&labels, &key("lau nch"), false), [0, 0, 1]);
        assert_eq!(ranks(&labels, &key("lau nch"), true), [0, 0, -1]);
    }

    #[test]
    fn matches_utf16_code_units_including_nul_and_unpaired_surrogates() {
        let labels = rows(&["微信", "a\0b", "😎 alpha"]);
        assert_eq!(ranks(&labels, &key("信"), false), [2, -1, -1]);
        assert_eq!(ranks(&labels, &key("\0"), false), [-1, 2, -1]);
        assert_eq!(ranks(&labels, &key("😎"), false), [-1, -1, 0]);
        // Kotlin takes each word's first Char, even for a surrogate pair.
        let initials = [2, 1, 2, 0xd83d, 97];
        assert_eq!(ranks(&labels, &initials, false), [-1, -1, 2]);
        assert_eq!(ranks(&labels, &initials, true), [-1; 3]);
    }

    #[test]
    fn malformed_records_discard_the_entire_result() {
        let valid = key("test");
        let twice = [valid.as_slice(), valid.as_slice()].concat();
        for bad in [
            &[][..],
            &[0],
            &[-1, 0],
            &[0, -1],
            &[i32::MAX, 1],
            &[1, i32::MAX],
            &[1, 0, 1],
            &[0, 1, 0],
            &[1, 1, -1, 0],
            &[1, 1, 1],
            &[1, 1, 2, 0],
            &[2, 1, 1, 0, 0],
            &[2, 2, i32::MAX, 3, 0, 0],
            &[1, 1, 1, -1],
            &[1, 1, 1, 65536],
        ] {
            assert!(ranks(&valid, bad, false).is_empty(), "{bad:?}");
            if !bad.is_empty() {
                let labels = [valid.as_slice(), bad].concat();
                assert!(ranks(&labels, &valid, true).is_empty(), "{bad:?}");
            }
        }
        assert!(ranks(&valid, &twice, false).is_empty());
    }

    #[test]
    fn long_repeated_prefixes_can_reuse_the_same_query_table() {
        let repeats = "ab".repeat(32_768);
        let labels = rows(&[&repeats, &format!("{repeats}c"), &format!("c{repeats}b")]);
        let needle = key(&format!("{}c", "ab".repeat(4096)));
        assert_eq!(ranks(&labels, &needle, false), [-1, 2, -1]);
        assert_eq!(ranks(&labels, &needle, true), [-1; 3]);
    }

    #[test]
    fn usage_order_keeps_ties_and_the_full_signed_weight_range() {
        assert!(usage_order(&[]).is_empty());
        assert_eq!(usage_order(&[7]), [0]);
        assert_eq!(usage_order(&[0, 0, 0]), [0, 1, 2]);
        let weights = [0, i64::MIN, 7, 0, i64::MAX, 7, -1, i64::MIN];
        assert_eq!(usage_order(&weights), [4, 2, 5, 0, 3, 6, 1, 7]);
    }
}
