//! Home, picker and drawer policies. Callers keep profile identities,
//! localized labels, view objects and the order of callbacks.
use std::time::Duration;

const PRIVATE: i32 = 1;
const HIDDEN: i32 = 2;
const OWN: i32 = 4;
const PERSONAL: i32 = 8;
const VISIBLE: i32 = 1;
const RENAME: i32 = 2;
const NEW: i32 = 4;

pub(crate) struct Visibility {
    pub regular: bool,
    pub hidden: bool,
    pub private: bool,
    pub locked: bool,
}

impl Visibility {
    fn allows(&self, flags: i32) -> bool {
        if flags & OWN != 0 {
            false
        } else if flags & PRIVATE != 0 {
            // Private Space ignores the hidden set, including a hidden personal copy.
            self.private && !self.locked && self.regular
        } else if flags & HIDDEN != 0 {
            self.hidden
        } else {
            self.regular
        }
    }
}

/// One result per activity in input order. The drawer rechecks visibility
/// on replayed lists without needing install times or profile identities.
pub(crate) fn app_rows(
    flags: &mut [i32],
    installed: &[i64],
    policy: Visibility,
    now: i64,
    window: i64,
) -> Option<()> {
    if !installed.is_empty() && installed.len() != flags.len() {
        return None;
    }
    for (i, row) in flags.iter_mut().enumerate() {
        if !policy.allows(*row) {
            *row = 0;
            continue;
        }
        let mut result = VISIBLE;
        if *row & (PERSONAL | PRIVATE) == PERSONAL {
            result |= RENAME;
        }
        if installed
            .get(i)
            .is_some_and(|&time| now.wrapping_sub(time) < window)
        {
            result |= NEW;
        }
        *row = result;
    }
    Some(())
}

/// Unknown profiles invalidate the snapshot. Quiet work profiles remain queryable.
pub(crate) fn profile_query(known: bool, private: bool, quiet: bool) -> i32 {
    if known {
        i32::from(!private || !quiet)
    } else {
        -1
    }
}

pub(crate) fn private_entry(
    locked: bool,
    hidden_when_locked: bool,
    empty: bool,
    explicit_search: bool,
    term_len: i32,
    word_len: i32,
    prefix: bool,
) -> bool {
    !(locked && hidden_when_locked)
        && (empty || (!explicit_search && term_len >= word_len && prefix))
}

/// Stable sections in usage order. The private header (-1) and bottom padding
/// (-2) have no backing app. Shortcuts stay last even for private parents.
pub(crate) fn drawer_order(
    kinds: &[i32],
    header: bool,
    padding: bool,
    header_first: bool,
) -> Vec<i32> {
    let mut order = Vec::with_capacity(kinds.len() + usize::from(header) + usize::from(padding));
    for section in 0..=2 {
        if header && section == i32::from(!header_first) {
            order.push(-1);
        }
        for (i, &kind) in kinds.iter().enumerate() {
            if kind == section {
                order.push(i as i32);
            }
        }
    }
    if padding {
        order.push(-2);
    }
    order
}

/// Candidate bits encode package, activity, saved user and personal user
/// equality. Legacy blank users always mean the personal profile.
pub(crate) fn picker_index(matches: &[i32], activity: bool, user: bool) -> i32 {
    let required = 1 | if activity { 2 } else { 0 } | if user { 4 } else { 8 };
    let mut found = -1;
    for (i, &flags) in matches.iter().enumerate() {
        if flags & required == required {
            if found >= 0 {
                return -1;
            }
            found = i as i32;
        }
    }
    found
}

// Ordinals of HomeSlotRows.Row. A hint occupies only the first empty slot.
const FILLED: i32 = 0;
const HINT: i32 = 1;
const HIDDEN_SLOT: i32 = 2;

pub(crate) fn render_slots(occupied: &mut [i32], locked: bool) {
    let mut show_hint = !locked;
    for slot in occupied {
        *slot = if *slot != 0 {
            FILLED
        } else if show_hint {
            show_hint = false;
            HINT
        } else {
            HIDDEN_SLOT
        };
    }
}

pub(crate) fn fit_slots(rows: &mut [i32], capacity: i32) {
    let mut room = capacity.max(0) as usize;
    let hint_fits = rows.iter().filter(|&&row| row == FILLED).count() < room;
    for row in rows {
        match *row {
            FILLED if room > 0 => room -= 1,
            HINT if hint_fits => {}
            _ => *row = HIDDEN_SLOT,
        }
    }
}

pub(crate) fn fitting(height: i32, row: i32) -> i32 {
    if row <= 0 { 0 } else { height.max(0) / row }
}

pub(crate) fn widget_room(height: i32, row: i32, rows: i32) -> i32 {
    height.wrapping_sub(rows.wrapping_mul(row))
}

/// Unavailable saved widgets still occupy a slot. Negative measured room
/// means actual overflow, distinct from an as-yet unmeasured column.
pub(crate) fn widget_fits(saved: i32, room: Option<i32>, height: i32) -> bool {
    saved < 6 && room.is_none_or(|pixels| height <= pixels)
}

/// Moving a widget to Home needs the room that adding one there needs.
/// `budget` is the room Home measured for all its widgets and their `gap`.
pub(crate) fn widget_moves_home(budget: Option<i32>, home: i32, height: i32, gap: i32) -> bool {
    budget.is_none_or(|room| home + gap + height <= room)
}

/// How much further sideways than up or down a swipe must go. Home also swipes
/// up and down, so it leaves slanted ones alone. Widget space can only be left
/// sideways, and a thumb rarely moves straight.
pub(crate) const HOME_SLANT: f32 = 2.;
pub(crate) const SPACE_SLANT: f32 = 1.;

/// Use the same axis lock as a completed swipe. Keep part of the current
/// page visible until release so we never need two live widget trees.
pub(crate) fn page_offset(dx: f32, dy: f32, slant: f32, slop: f32, width: f32) -> f32 {
    if dx.abs() <= slop || dy.abs() * slant >= dx.abs() {
        return 0.;
    }
    dx.signum() * (dx.abs() - slop).min(width * 0.35)
}

/// Keep the same measured width for every provider, including a lone last
/// widget in a two-column layout. A single widget gets the full column.
pub(crate) fn widget_columns(width_dp: i32, count: usize) -> usize {
    if width_dp >= 840 && count > 1 { 2 } else { 1 }
}

pub(crate) fn widget_start(pending_op: bool, pending_result: bool) -> bool {
    !pending_op && !pending_result
}

/// Stages are persisted in the activity Bundle. Return -1 to request
/// provider info, otherwise the WidgetIdBookkeeping.PendingAction ordinal.
/// A failed lookup is retried by Android and never becomes a missing provider.
pub(crate) fn widget_result(stage: i32, success: bool, provider: Option<bool>) -> i32 {
    const BIND: i32 = 1;
    const CONFIGURE: i32 = 2;
    const LEGACY_RESTORE: i32 = 3;
    const LOOKUP: i32 = -1;
    const RELEASE_AND_RECONCILE: i32 = 0;
    const RELEASE: i32 = 1;
    const DENIED: i32 = 2;
    const BOUND: i32 = 3;
    const FINISH: i32 = 4;
    const IGNORE: i32 = 5;
    match (stage, success, provider) {
        (LEGACY_RESTORE, _, _) => RELEASE_AND_RECONCILE,
        (CONFIGURE, false, _) => RELEASE,
        (_, _, None) => LOOKUP,
        (BIND, true, Some(true)) => BOUND,
        (BIND, _, _) => DENIED,
        (CONFIGURE, true, Some(true)) => FINISH,
        (CONFIGURE, _, _) => RELEASE,
        _ => IGNORE,
    }
}

/// Android answers a setup screen that it refuses to open with a cancel straight
/// away. Nobody sees a real one and leaves it this fast. None if Parem was
/// hidden or restarted in between, so the screen did open.
pub(crate) fn setup_never_opened(waited: Option<Duration>) -> bool {
    waited.is_some_and(|time| time < Duration::from_secs(1))
}

pub(crate) fn replace_widget(ids: &mut [i32], old_id: i32, new_id: i32) -> bool {
    let mut found = false;
    for id in ids {
        if *id == old_id {
            *id = new_id;
            found = true;
        }
    }
    found
}

/// Saved lists normally have at most six IDs. Retain the host's deletion
/// order and protect the pending ID only while a bind is in progress.
pub(crate) fn orphan_ids(host: &mut Vec<i32>, saved: &[i32], pending: Option<i32>) {
    host.retain(|id| Some(*id) != pending && !saved.contains(id));
}

/// Keep the legacy swipe IDs 4 and 5 while grouping the two widget actions.
pub(crate) fn accessibility_actions(left: bool, right: bool) -> Vec<i32> {
    let mut actions = vec![0, 1, 2, 3, 6];
    if left {
        actions.push(4);
    }
    if right {
        actions.push(5);
    }
    actions
}

/// 0 delegates to Android, 1 opens an empty drawer, 2 seeds the query.
pub(crate) fn home_key(menu: bool, alphanumeric: bool, modifier: bool) -> i32 {
    match (modifier, menu, alphanumeric) {
        (true, _, _) => 0,
        (_, true, _) => 1,
        (_, _, true) => 2,
        _ => 0,
    }
}

/// PickerKeyboardPolicy.Mode ordinals.
pub(crate) fn picker_keyboard(exploration: bool, auto_show: bool, hardware: bool) -> i32 {
    if exploration {
        0
    } else if auto_show && !hardware {
        2
    } else {
        1
    }
}

/// LockServiceCheck.Outcome ordinals. A working service takes precedence
/// over the admin fallback, which in turn takes precedence over consent UI.
pub(crate) fn lock_service(
    enabled: bool,
    bound: bool,
    connected: bool,
    explained: bool,
    admin: bool,
) -> i32 {
    match (enabled && bound, admin, connected, explained) {
        (true, _, _, _) => 0,
        (_, true, _, _) => 1,
        (_, _, false, _) => 2,
        (_, _, _, true) => 4,
        _ => 3,
    }
}

pub(crate) fn pull_threshold(before: f32, distance: f32, threshold: f32, released: bool) -> bool {
    distance >= threshold && (released || before < threshold)
}

pub(crate) fn past_slop(dx: f32, dy: f32, slop: f32) -> bool {
    // Match Kotlin's Float hypot: compute in double, round before comparing.
    (f64::from(dx).hypot(f64::from(dy)) as f32) > slop
}

/// -1 means expired, 0 rotates examples, 1 shows new-install guidance.
pub(crate) fn search_hint(new_install: bool, opens: i32, limit: i32) -> i32 {
    if opens >= limit {
        -1
    } else {
        i32::from(new_install && (0..5).contains(&opens))
    }
}

pub(crate) fn night_change(old: i32, new: i32, follows_system: bool) -> bool {
    follows_system && old != new
}

/// Android 12's own verdict on a wallpaper: Some(true) for light text, None
/// if it gives none. That means the picture is mixed, not dark.
pub(crate) fn hint_tone(hints: i32) -> Option<bool> {
    const SUPPORTS_DARK_TEXT: i32 = 1;
    const SUPPORTS_DARK_THEME: i32 = 2;
    if hints & SUPPORTS_DARK_TEXT != 0 {
        Some(false)
    } else {
        (hints & SUPPORTS_DARK_THEME != 0).then_some(true)
    }
}

/// The same answer from the main colour's relative luminance. Home's dark and
/// light text read equally well at 0.18. Each limit is where the chosen one
/// passes 4.5:1 on that colour. The theme decides in between.
pub(crate) fn luminance_tone(luminance: f32) -> Option<bool> {
    if luminance >= 0.25 {
        Some(false)
    } else {
        (luminance <= 0.14).then_some(true)
    }
}

/// Whether dark text reads well on a picture that Android calls neither light
/// nor dark. Such a picture is better left alone than dimmed for light text.
fn pale(sdk: i32, hints: Option<i32>, main: &[f32]) -> bool {
    // Set when the hints come from the pixels and not from a live wallpaper.
    const FROM_BITMAP: i32 = 4;
    if sdk >= 33 && hints.is_some_and(|hints| hints & FROM_BITMAP != 0) {
        // Android 13 averages the luminance of every pixel. No hint means at
        // least 0.3, far above the 0.18 where both colours read equally well.
        // Only a very dark main colour can still swallow dark text.
        main.iter().all(|&color| color >= 0.07)
    } else {
        // Android 12 averages HSL lightness, which calls strong blues and
        // purples bright. Trust only a pale first colour.
        main.first().is_some_and(|&color| color >= 0.35)
    }
}

/// Home's text on a wallpaper, as in `hint_tone`, and the opacity of the layer
/// that keeps it readable: black under light text, white under dark text, 0 to
/// leave the picture alone. The text that reads well without a layer comes
/// first, then the theme's text on a layer. `hints` is None before Android 12.
/// `main` holds the luminance of up to three main colours, and `theme` whether
/// the theme is dark.
///
/// Android tells neither place nor size of a colour, but in 201 emulator
/// screenshots their average still told most pictures apart. Light text became
/// hard to read at 0.18, where dark text would read equally well. Dark text on
/// a mixed picture mostly read well from 0.23.
pub(crate) fn wallpaper_look(
    sdk: i32,
    hints: Option<i32>,
    main: &[f32],
    theme: bool,
) -> (Option<bool>, i32) {
    // The weakest layers that helped. More white hardly gained anything.
    const BLACK: i32 = 0x80;
    const WHITE: i32 = 0x66;
    let tone = match hints {
        Some(hints) => hint_tone(hints),
        None => main.first().and_then(|&color| luminance_tone(color)),
    };
    if main.is_empty() {
        return (tone, 0);
    }
    if tone.is_none() && pale(sdk, hints, main) {
        return (Some(false), 0);
    }
    let average = main.iter().sum::<f32>() / main.len() as f32;
    let veil = match tone {
        // Clock, date and shortcuts held up on nearly every picture that is light
        // enough for dark text, also over its darker parts.
        Some(false) => 0,
        Some(true) if average <= 0.18 => 0,
        None if !theme && average >= 0.225 => 0,
        _ if tone.unwrap_or(theme) => BLACK,
        _ => WHITE,
    };
    (tone, veil)
}

/// The opacity Home uses. Without a saved choice the daily photo is always
/// dimmed and any other picture gets only the `veil` it needs.
pub(crate) fn dim(saved: Option<bool>, daily: bool, veil: i32) -> i32 {
    match saved.or(daily.then_some(true)) {
        Some(true) => 0x66,
        Some(false) => 0,
        None => veil,
    }
}

/// Dedicated e-ink makers can report 60 Hz. Hisense also ships LCD phones,
/// so ask the platform to check the model using its Unicode word boundaries.
pub(crate) fn eink_brand(brand: &str, maker: &str) -> i32 {
    const EINK: [&str; 7] = [
        "onyx", "boox", "dasung", "bigme", "boyue", "meebook", "mudita",
    ];
    let mentions = |name| brand.contains(name) || maker.contains(name);
    if EINK.into_iter().any(mentions) {
        1
    } else if mentions("hisense") {
        2
    } else {
        0
    }
}

/// Android already removed whitespace, controls and format characters
/// using the device's Unicode tables. Reject the remaining known fillers.
pub(crate) fn visible_label(points: &[i32]) -> bool {
    points.iter().any(|&p| {
        !matches!(p,
            0xfe00..=0xfe0f | 0xe0100..=0xe01ef | 0x180b..=0x180d | 0x180f |
            0x034f | 0x115f | 0x1160 | 0x3164 | 0xffa0 | 0x2800
        )
    })
}

pub(crate) fn nearest_step(stored: f32, steps: &[f32]) -> i32 {
    let Some((&first, rest)) = steps.split_first() else {
        return -1;
    };
    let mut best = 0;
    let mut difference = (first - stored).abs();
    for (index, &step) in rest.iter().enumerate() {
        let next = (step - stored).abs();
        if next < difference || (difference.is_nan() && !next.is_nan()) {
            best = (index + 1) as i32;
            difference = next;
        }
    }
    best
}

pub(crate) fn effective_scale(system: f32, step: f32, minimum: f32) -> f32 {
    (system * step).clamp(minimum, system.max(2.0))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pending_setup_preserves_legacy_recovery_and_cancel_without_lookup() {
        for success in [true, false] {
            assert_eq!(widget_result(3, success, None), 0);
            assert_eq!(widget_result(1, success, None), -1);
            assert_eq!(widget_result(1, success, Some(false)), 2);
            assert_eq!(widget_result(9, success, Some(true)), 5);
        }
        assert_eq!(widget_result(2, false, None), 1);
        assert_eq!(widget_result(2, true, None), -1);
        assert_eq!(widget_result(2, true, Some(false)), 1);
        assert_eq!(widget_result(2, true, Some(true)), 4);
        assert_eq!(widget_result(1, false, Some(true)), 2);
        assert_eq!(widget_result(1, true, Some(true)), 3);
    }

    #[test]
    fn only_an_immediate_cancel_means_the_setup_never_opened() {
        let after = |ms| Some(Duration::from_millis(ms));
        assert!(setup_never_opened(after(0)));
        assert!(setup_never_opened(after(650)));
        assert!(!setup_never_opened(after(1000)));
        assert!(!setup_never_opened(after(30_000)));
        assert!(!setup_never_opened(None));
    }

    #[test]
    fn eink_only_manufacturers_take_priority_over_a_mixed_brand() {
        assert_eq!(eink_brand("my boox", "hisense"), 1);
        assert_eq!(eink_brand("generic", "hisense"), 2);
        assert_eq!(eink_brand("generic", "generic"), 0);
    }

    #[test]
    fn visibility_distinguishes_personal_work_private_and_the_launcher() {
        let flags = [
            OWN,
            PERSONAL,
            0,
            PRIVATE,
            HIDDEN | PERSONAL,
            PRIVATE | HIDDEN,
        ];
        let mut rows = flags;
        let policy = Visibility {
            regular: true,
            hidden: false,
            private: true,
            locked: false,
        };
        app_rows(&mut rows, &[95, 91, 90, 92, 0, 0], policy, 100, 10).unwrap();
        assert_eq!(
            rows,
            [
                0,
                VISIBLE | RENAME | NEW,
                VISIBLE,
                VISIBLE | NEW,
                0,
                VISIBLE
            ]
        );

        let mut rows = flags;
        let policy = Visibility {
            regular: false,
            hidden: true,
            private: true,
            locked: false,
        };
        app_rows(&mut rows, &[], policy, 0, 0).unwrap();
        assert_eq!(rows, [0, 0, 0, 0, VISIBLE | RENAME, 0]);
        let policy = Visibility {
            regular: true,
            hidden: true,
            private: true,
            locked: true,
        };
        let mut rows = flags;
        app_rows(&mut rows, &[], policy, 0, 0).unwrap();
        assert_eq!(rows, [0, VISIBLE | RENAME, VISIBLE, 0, VISIBLE | RENAME, 0]);
    }

    #[test]
    fn app_age_uses_the_same_signed_arithmetic_as_the_jvm() {
        let policy = || Visibility {
            regular: true,
            hidden: false,
            private: false,
            locked: false,
        };
        let mut rows = [0, PRIVATE];
        assert_eq!(app_rows(&mut rows, &[10], policy(), 100, 1), None);
        app_rows(&mut rows, &[-1, 0], policy(), i64::MAX, 1).unwrap();
        assert_eq!(rows, [VISIBLE | NEW, 0]);
    }

    #[test]
    fn private_space_needs_an_explicit_match_and_respects_the_lock() {
        assert_eq!(profile_query(false, false, false), -1);
        assert_eq!(profile_query(true, false, true), 1);
        assert_eq!(profile_query(true, true, true), 0);
        assert!(private_entry(true, false, false, false, 7, 7, true));
        assert!(!private_entry(true, true, true, false, 0, 7, true));
        assert!(!private_entry(false, false, false, false, 6, 7, true));
        assert!(!private_entry(false, false, false, true, 7, 7, true));
    }

    #[test]
    fn usage_order_stays_stable_within_each_drawer_section() {
        let kinds = [2, 1, 0, 1, 2, 0];
        assert_eq!(
            drawer_order(&kinds, true, true, false),
            [2, 5, -1, 1, 3, 0, 4, -2]
        );
        assert_eq!(
            drawer_order(&kinds, true, false, true),
            [-1, 2, 5, 1, 3, 0, 4]
        );
        assert_eq!(drawer_order(&[], true, true, false), [-1, -2]);
        assert!(drawer_order(&[], false, false, false).is_empty());
    }

    #[test]
    fn picker_requires_exactly_one_match_in_the_right_profile() {
        let candidates = [0b1011, 0b0111, 0b0101];
        assert_eq!(picker_index(&candidates, false, false), 0);
        assert_eq!(picker_index(&candidates, true, true), 1);
        assert_eq!(picker_index(&candidates, false, true), -1);
        assert_eq!(picker_index(&candidates[1..], false, false), -1);
    }

    #[test]
    fn limited_space_prefers_filled_slots_without_reordering_them() {
        let mut rows = [0, 1, 0, 1];
        render_slots(&mut rows, false);
        assert_eq!(rows, [HINT, FILLED, HIDDEN_SLOT, FILLED]);
        let mut fewer = rows;
        fit_slots(&mut fewer, 1);
        assert_eq!(fewer, [HIDDEN_SLOT, FILLED, HIDDEN_SLOT, HIDDEN_SLOT]);
        fit_slots(&mut rows, 2);
        assert_eq!(rows, [HIDDEN_SLOT, FILLED, HIDDEN_SLOT, FILLED]);
        fit_slots(&mut rows, -1);
        assert_eq!(rows, [HIDDEN_SLOT; 4]);
        assert_eq!(fitting(100, 0), 0);
        assert_eq!(fitting(100, 30), 3);
        assert_eq!(widget_room(100, 30, 4), -20);
    }

    #[test]
    fn page_feedback_locks_to_horizontal_swipes_and_stays_bounded() {
        for slant in [HOME_SLANT, SPACE_SLANT] {
            assert_eq!(page_offset(8., 0., slant, 8., 400.), 0.);
            assert_eq!(page_offset(64., 30., slant, 8., 400.), 56.);
            assert_eq!(page_offset(-300., 2., slant, 8., 400.), -140.);
            assert_eq!(page_offset(64., 64., slant, 8., 400.), 0.);
        }
        // 30 and 40 degrees leave Widget space but do nothing on Home.
        for dy in [37., 54.] {
            assert_eq!(page_offset(64., dy, HOME_SLANT, 8., 400.), 0.);
            assert_eq!(page_offset(64., dy, SPACE_SLANT, 8., 400.), 56.);
        }
    }

    #[test]
    fn widget_columns_follow_window_width_and_occupied_slots() {
        assert_eq!(widget_columns(839, 6), 1);
        assert_eq!(widget_columns(840, 2), 2);
        assert_eq!(widget_columns(1280, 5), 2);
        assert_eq!(widget_columns(1280, 1), 1);
        assert_eq!(widget_columns(1280, 0), 1);
    }

    #[test]
    fn widget_reconciliation_protects_saved_and_in_flight_ids() {
        assert!(!widget_fits(6, None, 40));
        assert!(widget_fits(5, None, 40));
        assert!(!widget_fits(5, Some(-1), 0));
        assert!(widget_moves_home(None, 9000, 360, 8));
        assert!(widget_moves_home(Some(1000), 600, 392, 8));
        assert!(!widget_moves_home(Some(1000), 600, 393, 8));
        assert!(!widget_start(false, true));
        let mut saved = [1, 2, 1];
        assert!(!replace_widget(&mut saved, 4, 9));
        assert!(replace_widget(&mut saved, 1, 7));
        assert_eq!(saved, [7, 2, 7]);
        let mut host = vec![2, 4, 3, 4, 7, -1];
        orphan_ids(&mut host, &saved, Some(3));
        assert_eq!(host, [4, 4, -1]);
        orphan_ids(&mut host, &[4], None);
        assert_eq!(host, [-1]);
    }

    #[test]
    fn widget_space_is_available_without_reassigning_a_swipe() {
        assert_eq!(accessibility_actions(false, false), [0, 1, 2, 3, 6]);
        assert_eq!(accessibility_actions(true, true), [0, 1, 2, 3, 6, 4, 5]);
    }

    #[test]
    fn input_priorities_match_the_kotlin_enums() {
        assert_eq!(home_key(true, true, true), 0);
        assert_eq!(home_key(true, true, false), 1);
        assert_eq!(home_key(false, true, false), 2);
        assert_eq!(picker_keyboard(true, true, false), 0);
        assert_eq!(picker_keyboard(false, true, true), 1);
        assert_eq!(picker_keyboard(false, true, false), 2);
        assert_eq!(lock_service(true, true, false, true, true), 0);
        assert_eq!(lock_service(true, false, false, true, true), 1);
        assert_eq!(lock_service(true, false, false, true, false), 2);
        assert_eq!(lock_service(false, true, true, false, false), 3);
        assert_eq!(lock_service(false, false, true, true, false), 4);
    }

    #[test]
    fn threshold_transitions_remain_strict() {
        assert!(pull_threshold(8.0, 9.0, 9.0, false));
        assert!(!pull_threshold(9.0, 10.0, 9.0, false));
        assert!(pull_threshold(9.0, 9.0, 9.0, true));
        assert!(!past_slop(-3.0, 4.0, 5.0));
        assert!(past_slop(-3.0, 4.01, 5.0));
    }

    #[test]
    fn only_a_clearly_light_or_dark_wallpaper_overrides_the_theme() {
        const FROM_BITMAP: i32 = 4;
        assert_eq!(hint_tone(FROM_BITMAP | 1), Some(false));
        assert_eq!(hint_tone(FROM_BITMAP | 2), Some(true));
        // A white wall with a few dark leaves gets neither hint.
        assert_eq!(hint_tone(FROM_BITMAP), None);
        assert_eq!(hint_tone(0), None);

        let gray = |value: f32| ((value / 255. + 0.055) / 1.055).powf(2.4);
        assert_eq!(luminance_tone(gray(240.)), Some(false));
        // Android 10's pink stock wallpaper, #E48BAA.
        assert_eq!(luminance_tone(0.379), Some(false));
        assert_eq!(luminance_tone(gray(120.)), None);
        assert_eq!(luminance_tone(gray(40.)), Some(true));
        assert_eq!(luminance_tone(f32::NAN), None);
    }

    // What Android reported for the pictures of the emulator runs.
    const STREET: [f32; 3] = [0.04, 0.02, 0.38];
    const LEAVES: [f32; 3] = [0.48, 0.22, 0.15];
    const BLACK: (Option<bool>, i32) = (Some(true), 0x80);

    #[test]
    fn only_hard_pictures_get_a_layer() {
        let look = wallpaper_look;
        // The stock wallpapers of Android 10, 12 and 14.
        let stock = [0.4, 0.01, 0.11];
        assert_eq!(look(29, None, &stock, true), (Some(false), 0));
        let stock = [0.17, 0.08, 0.05];
        assert_eq!(look(31, Some(4), &stock, true), (None, 0x80));
        assert_eq!(look(31, Some(4), &stock, false), (None, 0x66));
        let stock = [0.05, 0.01, 0.53];
        assert_eq!(look(34, Some(6), &stock, true), BLACK);

        // A dark street under a sunset stays as it is on every version.
        let bare = (Some(true), 0);
        assert_eq!(look(29, None, &[0.01, 0.05, 0.23], false), bare);
        for sdk in [31, 34, 36] {
            assert_eq!(look(sdk, Some(6), &STREET, false), bare);
            assert_eq!(look(sdk, Some(6), &STREET, true), bare);
        }
        // A sunset just below the limit and a palm against the sky just above.
        assert_eq!(look(34, Some(6), &[0.013, 0.09, 0.432], true), bare);
        assert_eq!(look(34, Some(6), &[0.129, 0.272, 0.147], true), BLACK);
        // Android has seen every pixel before it promises dark text.
        assert_eq!(look(34, Some(5), &[0.1, 0.1], true), (Some(false), 0));
        // A live wallpaper that reports nothing.
        assert_eq!(look(34, None, &[], true), (None, 0));
    }

    #[test]
    fn pale_pictures_get_dark_text_instead_of_a_layer() {
        let look = wallpaper_look;
        let dark_text = (Some(false), 0);
        for theme in [false, true] {
            // Leaves on a white wall, and mountains in the snow.
            assert_eq!(look(31, Some(4), &LEAVES, theme), dark_text);
            assert_eq!(look(34, Some(4), &LEAVES, theme), dark_text);
            let snow = [0.086, 0.145, 0.729];
            assert_eq!(look(34, Some(4), &snow, theme), dark_text);
        }
        // A dark sky over pale ground would swallow the clock.
        let ground = [0.054, 0.863, 0.275];
        assert_eq!(look(34, Some(4), &ground, true), (None, 0x80));
        // Android 12 gives these darker pictures no hint either.
        for dusk in [[0.27, 0.48, 0.55], [0.2, 0.5, 0.14], [0.24, 0.25, 0.24]] {
            assert_eq!(look(31, Some(4), &dusk, true), (None, 0x80));
        }
        // A live wallpaper that names one strong blue says nothing about pixels.
        assert_eq!(look(34, Some(0), &[0.11], true), (None, 0x80));
    }

    #[test]
    fn a_saved_dim_choice_beats_the_picture() {
        for daily in [false, true] {
            for veil in [0, 0x66, 0x80] {
                assert_eq!(dim(Some(true), daily, veil), 0x66);
                assert_eq!(dim(Some(false), daily, veil), 0);
            }
        }
        assert_eq!(dim(None, true, 0), 0x66);
        assert_eq!(dim(None, true, 0x80), 0x66);
        assert_eq!(dim(None, false, 0x80), 0x80);
        assert_eq!(dim(None, false, 0), 0);
    }

    #[test]
    fn guidance_and_appearance_edges() {
        assert_eq!(search_hint(true, 4, 20), 1);
        assert_eq!(search_hint(true, 5, 20), 0);
        assert_eq!(search_hint(true, 20, 20), -1);
        assert!(night_change(16, 32, true));
        assert!(!night_change(16, 32, false));
        assert!(!visible_label(&[0x115f, 0x2800, 0xe01ef]));
        assert!(visible_label(&[0x115f, 0x1f3a5, 0xfe0f]));
        assert_eq!(nearest_step(1.25, &[1.0, 1.5]), 0);
        assert_eq!(nearest_step(f32::NAN, &[1.0, 1.5]), 0);
        assert_eq!(effective_scale(2.5, 1.3, 0.85), 2.5);
        assert_eq!(effective_scale(0.7, 0.85, 0.85), 0.85);
        assert!(effective_scale(f32::NAN, 1.3, 0.85).is_nan());
    }
}
