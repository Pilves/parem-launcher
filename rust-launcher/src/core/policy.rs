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

pub(crate) fn menu(
    group: Group,
    personal: bool,
    hidden: bool,
    gated: bool,
    removable: bool,
) -> u16 {
    match group {
        Group::Root if hidden => OPEN | SHOW | if personal && removable { MANAGE } else { INFO },
        Group::Root if personal => RENAME | CALM | MANAGE,
        Group::Root => INFO | HIDE,
        Group::Manage if personal => {
            INFO | if hidden { 0 } else { HIDE } | if removable { UNINSTALL } else { 0 }
        }
        Group::Calm if personal && !hidden => LIMIT | GRAYSCALE | if gated { PAUSE } else { 0 },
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

/// Reboot can temporarily empty Android's snoozed list. A wall clock jump
/// backwards must not discard a key or revive a mark for a different post.
pub(crate) fn snooze_live(at: i64, now: i64, lifetime: i64) -> bool {
    now.wrapping_sub(at) <= lifetime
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

/// QuietKeys.Posted ordinals. The pass-through window includes its last
/// millisecond. A dismissed mark only cancels the exact same version.
pub(crate) fn posted(
    has_pass: bool,
    pass_until: i64,
    now: i64,
    has_mark: bool,
    dismissed_when: i64,
    posted_when: i64,
) -> i32 {
    const PASS_THROUGH: i32 = 0;
    const CANCEL: i32 = 1;
    const FILTER: i32 = 2;
    if has_pass && now <= pass_until {
        PASS_THROUGH
    } else if has_mark && dismissed_when == posted_when {
        CANCEL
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
        for flags in 0..16 {
            let personal = flags & 1 != 0;
            let hidden = flags & 2 != 0;
            let gated = flags & 4 != 0;
            let removable = flags & 8 != 0;
            let actions = |group| menu(group, personal, hidden, gated, removable);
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
            assert_eq!(all & PAUSE != 0, personal && !hidden && gated);
            for flag in [LIMIT, GRAYSCALE, RENAME] {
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

    #[test]
    fn a_released_key_passes_through_even_with_a_matching_mark() {
        assert_eq!(posted(true, 100, 100, true, 0, 0), 0);
        assert_eq!(posted(true, 100, 101, true, 0, 0), 1);
        assert_eq!(posted(false, 0, 0, false, 0, 0), 2);
        assert_eq!(posted(false, 0, 0, true, 0, 1), 2);
    }
}
