//! Decisions over facts collected by Android. The return codes below match the
//! corresponding Kotlin enum order and are never persisted.

/// SwipeThresholds.Direction ordinals, with -1 for no swipe. Only release
/// crosses JNI. Kotlin derives both thresholds from the device configuration.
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

/// Each bit corresponds to one AppMenuPolicy.Action ordinal, in display order.
pub(crate) fn menu(
    personal: bool,
    private_app: bool,
    hidden: bool,
    home: bool,
    gated: bool,
    uninstallable: bool,
) -> i32 {
    const INFO: i32 = 1;
    const RENAME: i32 = 1 << 1;
    const LIMIT: i32 = 1 << 2;
    const PAUSE: i32 = 1 << 3;
    const GRAYSCALE: i32 = 1 << 4;
    const HIDE: i32 = 1 << 5;
    const SHOW: i32 = 1 << 6;
    const UNINSTALL: i32 = 1 << 7;
    if private_app {
        return INFO;
    }
    let mut actions = INFO | if hidden { SHOW } else { HIDE };
    if !hidden && (personal || home) {
        actions |= RENAME;
    }
    if !hidden && personal {
        actions |= LIMIT | GRAYSCALE;
        if gated {
            actions |= PAUSE;
        }
    }
    if !home && personal && uninstallable {
        actions |= UNINSTALL;
    }
    actions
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
    // Notification.CATEGORY_CALL, ALARM, NAVIGATION, TRANSPORT, SYSTEM and ERROR.
    ongoing
        || !clearable
        || group_summary
        || media
        || matches!(
            category,
            "call" | "alarm" | "navigation" | "transport" | "sys" | "err"
        )
}

/// Reboot can temporarily empty Android's snoozed list. A wall clock jump
/// backwards must not discard a key or revive a mark for a different post.
pub(crate) fn snooze_live(at: i64, now: i64, lifetime: i64) -> bool {
    now.wrapping_sub(at) <= lifetime
}

/// Each pair is [snoozed at, listed by Android]. No notification keys or
/// messages cross JNI. Missing and expired keys lose their marks together.
pub(crate) fn kept_snoozes(records: &[i64], now: i64, lifetime: i64) -> Option<Vec<i32>> {
    let (pairs, rest) = records.as_chunks::<2>();
    if !rest.is_empty() {
        return None;
    }
    Some(
        pairs
            .iter()
            .enumerate()
            .filter_map(|(i, &[at, listed])| {
                (listed != 0 || snooze_live(at, now, lifetime)).then_some(i as i32)
            })
            .collect(),
    )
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
    fn menu_limits_other_profiles_and_keeps_home_rename_local() {
        assert_eq!(menu(true, true, false, true, true, true), 0b0000_0001);
        assert_eq!(menu(false, false, false, true, true, true), 0b0010_0011);
        assert_eq!(menu(true, false, false, false, true, true), 0b1011_1111);
        assert_eq!(menu(true, false, true, false, true, true), 0b1100_0001);
        assert_eq!(menu(true, false, false, true, false, true), 0b0011_0111);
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
        for category in ["call", "alarm", "navigation", "transport", "sys", "err"] {
            assert!(quiet(category, false, true, false, false));
        }
        assert!(quiet("msg", true, true, false, false));
        assert!(quiet("", false, false, false, false));
        assert!(quiet("", false, true, true, false));
        assert!(quiet("", false, true, false, true));
    }

    #[test]
    fn snoozes_survive_reboot_through_the_last_millisecond() {
        let rows = [0, 1, 0, 0, 50, 0, 51, 0, 200, 0];
        assert_eq!(kept_snoozes(&rows, 100, 50), Some(vec![0, 2, 3, 4]));
        assert_eq!(kept_snoozes(&rows[..3], 100, 50), None);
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
