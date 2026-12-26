//! Decisions over facts collected by Android. The return codes below match the
//! corresponding Kotlin enum order and are never persisted.

/// SwipeThresholds.Direction ordinals, with -1 for no swipe. home::input
/// derives both thresholds from the device configuration.
pub(crate) fn swipe(
    dx: f32,
    dy: f32,
    vx: f32,
    vy: f32,
    slop: f32,
    min_distance: f32,
    min_velocity: f32,
) -> i32 {
    const LEFT: i32 = 0;
    const RIGHT: i32 = 1;
    const UP: i32 = 2;
    const DOWN: i32 = 3;
    let (main, cross, velocity, direction) = if dx.abs() > dy.abs() {
        (
            dx.abs(),
            dy.abs(),
            vx.abs(),
            if dx > 0.0 { RIGHT } else { LEFT },
        )
    } else {
        (
            dy.abs(),
            dx.abs(),
            vy.abs(),
            if dy < 0.0 { UP } else { DOWN },
        )
    };
    if main <= slop || cross * 2.0 >= main {
        return -1;
    }
    if main >= min_distance || velocity >= min_velocity {
        direction
    } else {
        -1
    }
}

/// GrayscalePolicy.Action ordinals. Never take ownership of pre-existing grey
/// or restore over a change the user made after Parem applied grey.
pub(crate) fn grayscale(desired: bool, applied: bool, suppressed: bool, is_grey: bool) -> i32 {
    const APPLY_AND_SAVE: i32 = 0;
    const RESTORE: i32 = 1;
    const USER_OVERRIDE: i32 = 2;
    const CLEAR_SUPPRESSION: i32 = 3;
    const NONE: i32 = 4;
    if applied && !is_grey {
        USER_OVERRIDE
    } else if suppressed {
        if desired { NONE } else { CLEAR_SUPPRESSION }
    } else if desired && !is_grey {
        APPLY_AND_SAVE
    } else if !desired && applied {
        RESTORE
    } else {
        NONE
    }
}

/// Installed app controls are exclusive to the drawer. Home edits shortcuts.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(crate) enum Group {
    Root,
    Manage,
    Calm,
}

pub(crate) const INFO: u16 = 1;
pub(crate) const RENAME: u16 = 1 << 1;
pub(crate) const LIMIT: u16 = 1 << 2;
pub(crate) const PAUSE: u16 = 1 << 3;
pub(crate) const GRAYSCALE: u16 = 1 << 4;
pub(crate) const HIDE: u16 = 1 << 5;
pub(crate) const SHOW: u16 = 1 << 6;
pub(crate) const UNINSTALL: u16 = 1 << 7;
pub(crate) const OPEN: u16 = 1 << 8;
pub(crate) const MANAGE: u16 = 1 << 9;
pub(crate) const CALM: u16 = 1 << 10;

pub(crate) fn menu(group: Group, personal: bool, hidden: bool, removable: bool) -> u16 {
    match group {
        Group::Root if hidden => OPEN | SHOW | if personal && removable { MANAGE } else { INFO },
        Group::Root if personal => RENAME | CALM | MANAGE,
        Group::Root => INFO | HIDE,
        Group::Manage if personal => {
            INFO | if hidden { 0 } else { HIDE } | if removable { UNINSTALL } else { 0 }
        }
        Group::Calm if personal && !hidden => LIMIT | PAUSE | GRAYSCALE,
        _ => 0,
    }
}

/// LaunchGate.Decision ordinals. The current Focus decision takes priority.
pub(crate) fn launch(allowed: bool, gated: bool, has_pause: bool, over_limit: bool) -> i32 {
    const BLOCK: i32 = 0;
    const OPEN: i32 = 1;
    const LIMIT_WARNING: i32 = 2;
    const PAUSE: i32 = 3;
    if !allowed {
        BLOCK
    } else if !gated {
        OPEN
    } else if has_pause {
        PAUSE
    } else if over_limit {
        LIMIT_WARNING
    } else {
        OPEN
    }
}

/// True for a notification that must stay visible. Only eligible posts
/// require the listener to consult preferences and other Android services.
pub(crate) fn quiet(
    category: &str,
    ongoing: bool,
    clearable: bool,
    group_summary: bool,
    media: bool,
) -> bool {
    // Notification.CATEGORY_CALL, MISSED_CALL, ALARM, NAVIGATION, TRANSPORT,
    // SYSTEM and ERROR. MISSED_CALL is API 31, but apps may set it earlier.
    ongoing
        || !clearable
        || group_summary
        || media
        || matches!(
            category,
            "call" | "missed_call" | "alarm" | "navigation" | "transport" | "sys" | "err"
        )
}

pub(crate) const HOLD_MS: i64 = 8 * 60 * 60_000;
/// Our clock is read just after Android's, so an ended hold can look early.
const HOLD_EARLY_MS: i64 = 60_000;

/// How long to hold a notification posted now. A minute of the day releases it
/// at that wall-clock time; anything else means the fixed hold. The two nights
/// a year when clocks change can be an hour off.
pub(crate) fn hold_ms(minute: i32, second_of_day: i32) -> i64 {
    const DAY: i32 = 24 * 60 * 60;
    if !(0..DAY / 60).contains(&minute) {
        return HOLD_MS;
    }
    let left = (minute * 60 - second_of_day).rem_euclid(DAY);
    i64::from(if left == 0 { DAY } else { left }) * 1000
}

/// What is left of the fixed hold for an item posted that long ago. Android
/// needs a positive time to release one that is already due.
pub(crate) fn hold_left(held: i64) -> i64 {
    (HOLD_MS - held).clamp(1, HOLD_MS)
}

/// Android never delivers a post on a snoozed key, so one that arrives as its
/// hold ends is the held item coming back. Later than that, the app withdrew
/// the item and this is a new post.
pub(crate) fn hold_ended(at: i64, now: i64, lifetime: i64) -> bool {
    (HOLD_MS - HOLD_EARLY_MS..=lifetime).contains(&now.wrapping_sub(at))
}

/// Reboot can temporarily empty Android's snoozed list. A wall clock jump
/// backwards must not discard a key or revive a mark for a different post.
pub(crate) fn snooze_live(at: i64, now: i64, lifetime: i64) -> bool {
    now.wrapping_sub(at) <= lifetime
}

/// One notification in Android's snoozed list.
pub(crate) struct Snoozed<'a> {
    /// Android's group key. It starts with the profile and the package.
    pub group: &'a str,
    pub summary: bool,
    /// The stored time of its hold. None when Parem did not hide it.
    pub at: Option<i64>,
}

/// Android snoozes a group summary with its last child. Until an update of
/// Android 14 it then snoozes every child that is posted or comes back while
/// the summary is away, until the summary is due and without a word to
/// listeners. Find those children, with the time to store for them.
pub(crate) fn dragged(items: &[Snoozed], now: i64, lifetime: i64) -> Vec<(usize, i64)> {
    let mut found = Vec::new();
    for (i, item) in items.iter().enumerate() {
        // An item a few minutes late may still come back on its own. With
        // another time stored it would be held again, see `hold_ended`.
        let live = |at: i64| snooze_live(at, now, lifetime);
        if item.summary || item.at.is_some_and(live) {
            continue;
        }
        let related = |other: &&Snoozed| other.group == item.group;
        // The summary went with the child that was hidden last.
        let last = items.iter().filter(related).filter_map(|other| other.at);
        let last = last.max();
        if let Some(at) = last
            && item.at != last
            && items.iter().filter(related).any(|other| other.summary)
        {
            found.push((i, at));
        }
    }
    found
}

/// The snooze calls that give held items a new hold, as (index, hold). `hold`
/// is None for an item that stays as it is. A summary goes before its children
/// and is due with the first of them. If it were due later, Android could hide
/// a returning child again with it, see `dragged`. For the same reason, a group
/// with an item the user snoozed keeps its summary, unless that returns now.
pub(crate) fn rehold(items: &[Snoozed], hold: impl Fn(usize) -> Option<i64>) -> Vec<(usize, i64)> {
    let ours = |i: usize| items[i].at.and_then(|_| hold(i));
    let mut calls = Vec::new();
    for (i, item) in items.iter().enumerate() {
        if !item.summary {
            continue;
        }
        let related = |other: &usize| items[*other].group == item.group;
        let first = (0..items.len()).filter(related).filter_map(ours).min();
        let shared = items
            .iter()
            .any(|other| !other.summary && other.at.is_none() && other.group == item.group);
        let first = first.filter(|&hold| hold == 1 || !shared);
        calls.extend(first.map(|hold| (i, hold)));
    }
    for (i, item) in items.iter().enumerate() {
        if !item.summary {
            calls.extend(ours(i).map(|hold| (i, hold)));
        }
    }
    calls
}

/// One record per snoozed notification, including shade snoozes the user
/// initiated. Only previously tracked keys can appear in the quiet list.
pub(crate) fn waiting(records: &[i64]) -> Option<Vec<i32>> {
    let (rows, rest) = records.as_chunks::<4>();
    if !rest.is_empty() {
        return None;
    }
    let mut order = Vec::new();
    for (i, &[state, mark, when, _]) in rows.iter().enumerate() {
        match state {
            0 => continue,
            1 => (),
            2 if mark == when => continue,
            2 => (),
            _ => return None,
        }
        order.push(i as i32);
    }
    // Same post time keeps the listener's original order.
    order.sort_by_key(|&i| std::cmp::Reverse(rows[i as usize][3]));
    Some(order)
}

/// QuietKeys.Posted ordinals, then RETURNED. The pass-through window includes
/// its last millisecond. A dismissed mark only cancels the exact same version.
/// An item nobody opened stays in the shade once its hold ends.
pub(crate) fn posted(
    has_pass: bool,
    pass_until: i64,
    now: i64,
    has_mark: bool,
    dismissed_when: i64,
    posted_when: i64,
    hold_ended: bool,
) -> i32 {
    const PASS_THROUGH: i32 = 0;
    const CANCEL: i32 = 1;
    const FILTER: i32 = 2;
    const RETURNED: i32 = 3;
    if has_pass && now <= pass_until {
        PASS_THROUGH
    } else if has_mark && dismissed_when == posted_when {
        CANCEL
    } else if hold_ended {
        RETURNED
    } else {
        FILTER
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn swipe_uses_release_axis_after_slop_and_diagonal_checks() {
        let classify = |dx, dy, vx, vy| swipe(dx, dy, vx, vy, 8.0, 48.0, 200.0);
        assert_eq!(classify(8.0, 0.0, 500.0, 0.0), -1);
        assert_eq!(classify(48.0, 24.0, 0.0, 0.0), -1);
        assert_eq!(classify(-48.0, 23.0, 0.0, 0.0), 0);
        assert_eq!(classify(48.0, -23.0, 0.0, 0.0), 1);
        assert_eq!(classify(0.0, -20.0, 0.0, -200.0), 2);
        assert_eq!(classify(0.0, 20.0, 0.0, 200.0), 3);
        assert_eq!(classify(20.0, 0.0, 199.0, 500.0), -1);
    }

    #[test]
    fn grayscale_respects_user_changes_and_ends_suppression_with_the_trigger() {
        assert_eq!(grayscale(true, false, false, false), 0);
        assert_eq!(grayscale(false, true, false, true), 1);
        assert_eq!(grayscale(false, true, true, false), 2);
        assert_eq!(grayscale(false, false, true, false), 3);
        assert_eq!(grayscale(true, false, true, false), 4);
        assert_eq!(grayscale(true, false, false, true), 4);
    }

    #[test]
    fn drawer_menus_preserve_profile_boundaries_and_never_exceed_three_actions() {
        for flags in 0..8 {
            let personal = flags & 1 != 0;
            let hidden = flags & 2 != 0;
            let removable = flags & 4 != 0;
            let actions = |group| menu(group, personal, hidden, removable);
            let root = actions(Group::Root);
            let mut all = root;
            for (link, group) in [(MANAGE, Group::Manage), (CALM, Group::Calm)] {
                if root & link != 0 {
                    let child = actions(group);
                    assert!((1..=3).contains(&child.count_ones()));
                    assert_eq!(all & child, 0);
                    all |= child;
                }
            }
            assert!((1..=3).contains(&root.count_ones()));
            assert_ne!(all & INFO, 0);
            assert_eq!(all & UNINSTALL != 0, personal && removable);
            assert_eq!(all & HIDE != 0, !hidden);
            assert_eq!(all & (OPEN | SHOW), if hidden { OPEN | SHOW } else { 0 });
            for flag in [LIMIT, PAUSE, GRAYSCALE, RENAME] {
                assert_eq!(all & flag != 0, personal && !hidden);
            }
        }
    }

    #[test]
    fn focus_blocks_before_pause_and_limit_warning() {
        for gated in [false, true] {
            for pause in [false, true] {
                for over in [false, true] {
                    assert_eq!(launch(false, gated, pause, over), 0);
                }
            }
        }
        assert_eq!(launch(true, false, true, true), 1);
        assert_eq!(launch(true, true, false, false), 1);
        assert_eq!(launch(true, true, false, true), 2);
        assert_eq!(launch(true, true, true, true), 3);
    }

    #[test]
    fn any_exemption_skips_the_quiet_lookups() {
        assert!(!quiet("", false, true, false, false));
        for category in [
            "call",
            "missed_call",
            "alarm",
            "navigation",
            "transport",
            "sys",
            "err",
        ] {
            assert!(quiet(category, false, true, false, false));
        }
        assert!(quiet("msg", true, true, false, false));
        assert!(quiet("", false, false, false, false));
        assert!(quiet("", false, true, true, false));
        assert!(quiet("", false, true, false, true));
    }

    #[test]
    fn snoozes_survive_reboot_through_the_last_millisecond() {
        assert!(!snooze_live(0, 100, 50));
        assert!(snooze_live(50, 100, 50));
        assert!(snooze_live(200, 100, 50));
        assert!(snooze_live(i64::MAX, i64::MIN, 1));
    }

    #[test]
    fn quiet_list_hides_the_current_mark_and_untracked_keys() {
        let rows = [
            0, 0, 0, 50, 1, 0, 0, 1, 2, 0, 0, 30, 2, 0, 1, 10, 1, 0, 0, 10,
        ];
        assert_eq!(waiting(&rows), Some(vec![3, 4, 1]));
        assert_eq!(waiting(&[0]), None);
        assert_eq!(waiting(&[3, 0, 0, 1]), None);
    }

    fn snoozed(group: &str, summary: bool, at: Option<i64>) -> Snoozed<'_> {
        Snoozed { group, summary, at }
    }

    #[test]
    fn summaries_move_first_and_with_their_earliest_child() {
        let items = [
            snoozed("chat", false, Some(0)),
            snoozed("mail", true, None),
            snoozed("chat", true, None),
            snoozed("chat", false, Some(0)),
            snoozed("shop", false, Some(0)),
            // Snoozed from the shade, with nothing of ours in the group.
            snoozed("news", true, None),
            snoozed("mail", false, Some(0)),
        ];
        let holds = [Some(50), None, None, Some(20), Some(5), None, None];
        assert_eq!(
            rehold(&items, |i| holds[i]),
            [(2, 20), (0, 50), (3, 20), (4, 5)]
        );
        assert!(rehold(&items, |_| None).is_empty());
        // A held item that its app has since made the summary of its group.
        let items = [
            snoozed("mail", false, Some(0)),
            snoozed("mail", true, Some(0)),
        ];
        assert_eq!(rehold(&items, |i| Some([20, 30][i])), [(1, 20), (0, 20)]);
    }

    #[test]
    fn a_summary_cannot_keep_an_item_the_user_snoozed_away_longer() {
        let items = [
            snoozed("chat", true, None),
            snoozed("chat", false, Some(0)),
            snoozed("chat", false, None),
        ];
        assert_eq!(rehold(&items, |_| Some(50)), [(1, 50)]);
        assert_eq!(rehold(&items, |_| Some(1)), [(0, 1), (1, 1)]);
    }

    #[test]
    fn children_hidden_with_their_summary_take_its_time() {
        let lifetime = HOLD_MS + 10 * 60_000;
        let items = [
            snoozed("chat", true, None),
            snoozed("chat", false, Some(100)),
            // Posted while the summary was away, so Parem never heard of it.
            snoozed("chat", false, None),
            snoozed("chat", false, Some(10)),
            // Nothing of ours, or no summary: the user snoozed these.
            snoozed("news", true, None),
            snoozed("news", false, None),
            snoozed("shop", false, Some(100)),
            snoozed("shop", false, None),
        ];
        assert_eq!(dragged(&items, lifetime + 10, lifetime), [(2, 100)]);
        // The first child was due ten minutes ago and is still hidden.
        assert_eq!(
            dragged(&items, lifetime + 11, lifetime),
            [(2, 100), (3, 100)]
        );
        // Nothing in the group is due later than an overdue item.
        assert!(dragged(&items[..2], i64::MAX, lifetime).is_empty());
    }

    #[test]
    fn a_released_key_passes_through_even_with_a_matching_mark() {
        assert_eq!(posted(true, 100, 100, true, 0, 0, true), 0);
        assert_eq!(posted(true, 100, 101, true, 0, 0, false), 1);
        assert_eq!(posted(false, 0, 0, false, 0, 0, false), 2);
        assert_eq!(posted(false, 0, 0, true, 0, 1, false), 2);
    }

    #[test]
    fn an_ended_hold_returns_unread_items_and_cancels_dismissed_ones() {
        assert_eq!(posted(false, 0, 0, false, 0, 0, true), 3);
        assert_eq!(posted(false, 0, 0, true, 5, 5, true), 1);
        // The app posted a newer version after the user dismissed the old one.
        assert_eq!(posted(false, 0, 0, true, 5, 6, true), 3);
    }

    #[test]
    fn only_a_post_around_the_end_of_its_hold_counts_as_returned() {
        let lifetime = HOLD_MS + 600_000;
        let ended = |now| hold_ended(0, now, lifetime);
        assert!(!ended(0));
        assert!(!ended(HOLD_MS - HOLD_EARLY_MS - 1));
        assert!(ended(HOLD_MS - HOLD_EARLY_MS));
        assert!(ended(HOLD_MS));
        assert!(ended(lifetime));
        assert!(!ended(lifetime + 1));
        assert!(!hold_ended(i64::MAX, 0, lifetime));
    }

    #[test]
    fn a_daily_return_time_holds_until_its_next_occurrence() {
        const EVENING: i32 = 18 * 60;
        const HOUR: i64 = 3_600_000;
        assert_eq!(hold_ms(-1, 0), HOLD_MS);
        assert_eq!(hold_ms(24 * 60, 0), HOLD_MS);
        assert_eq!(hold_ms(EVENING, 9 * 3600), 9 * HOUR);
        assert_eq!(hold_ms(EVENING, 18 * 3600 - 1), 1000);
        assert_eq!(hold_ms(EVENING, 18 * 3600), 24 * HOUR);
        assert_eq!(hold_ms(EVENING, 19 * 3600), 23 * HOUR);
        assert_eq!(hold_ms(0, 23 * 3600), HOUR);
    }

    #[test]
    fn going_back_to_the_fixed_hold_counts_from_the_post() {
        assert_eq!(hold_left(0), HOLD_MS);
        assert_eq!(hold_left(7 * 3_600_000), 3_600_000);
        assert_eq!(hold_left(HOLD_MS), 1);
        assert_eq!(hold_left(24 * 3_600_000), 1);
        // The clock was set back after the post.
        assert_eq!(hold_left(-1), HOLD_MS);
    }
}
