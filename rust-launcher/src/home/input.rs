//! One touch stream arbitrates taps, long press, swipes and optional letter
//! gestures. A captured letter can never also open the drawer or launch a slot.
use super::{drawer, edit, home_menu, slots::Link, torch, trail};
use crate::{Obj, Page, Result, Touch, Ui, gesture, home_rules, policy, stored};
use jni::objects::{GlobalRef, JValue};
use std::cell::Cell;

pub(super) const BACKGROUND: i32 = 1005;
const LEFT: &str = "SWIPE_LEFT_ACTION";
const RIGHT: &str = "SWIPE_RIGHT_ACTION";
const DOUBLE: &str = "DOUBLE_TAP_ACTION";
type Point = [f32; 2];

#[derive(Default)]
pub(super) struct Tracker {
    active: bool,
    pub(super) serial: u64,
    moved: bool,
    slide: Option<bool>,
    widget_swipe: [bool; 2],
    start: Point,
    letter: Stroke,
    pub(super) letters_enabled: bool,
    previous_tap: Option<(i64, Point)>,
    /// The second touch of a double tap, unless it turns into a swipe or hold.
    second: bool,
    slop: f32,
    double_slop: f32,
    double_timeout: i64,
    hold_timeout: i64,
    min_distance: f32,
    min_velocity: f32,
    threshold: f32,
    velocity: Option<GlobalRef>,
    pub(super) ink: Option<trail::Ink>,
}

impl Tracker {
    pub fn reset(&mut self) {
        self.serial = self.serial.wrapping_add(1);
        self.active = false;
        self.slide = None;
        self.previous_tap = None;
        self.second = false;
        self.letter.clear();
        self.ink = None;
        self.velocity = None;
    }

    fn down(&mut self, point: Point, time: i64, background: bool) {
        let second = background
            && self.previous_tap.take().is_some_and(|(stamp, [x, y])| {
                (40..=self.double_timeout).contains(&time.saturating_sub(stamp))
                    && !home_rules::past_slop(point[0] - x, point[1] - y, self.double_slop)
            });
        self.reset();
        self.second = second;
        self.active = true;
        self.start = point;
        self.moved = false;
        if self.letters_enabled {
            self.letter.add(point);
        }
    }

    fn held(&self, serial: u64) -> bool {
        self.active && !self.moved && self.serial == serial
    }

    fn move_to(&mut self, point: Point) -> bool {
        if self.moved {
            return false;
        }
        self.moved = home_rules::past_slop(
            point[0] - self.start[0],
            point[1] - self.start[1],
            self.slop,
        );
        self.moved
    }

    fn swipe(&self, end: Point, velocity: Point) -> i32 {
        policy::swipe(
            end[0] - self.start[0],
            end[1] - self.start[1],
            velocity[0],
            velocity[1],
            self.slop,
            self.min_distance,
            self.min_velocity,
        )
    }

    fn needs_velocity(&self, end: Point) -> bool {
        // Only a short, axis-aligned swipe can depend on fling speed.
        // Ask the shared policy at rest and at the threshold so its geometry
        // and inclusive boundaries remain the single source of truth.
        self.moved
            && !self.letter.captured
            && self.swipe(end, [0.; 2]) < 0
            && self.swipe(end, [self.min_velocity; 2]) >= 0
    }

    pub(super) fn trail_points(&self, first: bool, history: usize) -> &[f64] {
        let points = &self.letter.points;
        // On first crossing the threshold draw the whole path. Later batches
        // need only the previous endpoint, historical samples and new endpoint.
        let start = if first {
            0
        } else {
            points.len().saturating_sub((history + 2) * 2)
        };
        &points[start..]
    }
}

#[derive(Default)]
struct Stroke {
    points: Vec<f64>,
    started: bool,
    captured: bool,
    anchor: Point,
}

impl Stroke {
    fn clear(&mut self) {
        self.points.clear();
        self.started = false;
        self.captured = false;
    }

    fn add(&mut self, point: Point) {
        if self.points.len() >= 1024 {
            let kept = gesture::compact(&mut self.points).unwrap_or_default();
            self.points.truncate(kept);
        }
        self.points.extend(point.map(f64::from));
    }

    fn advance(&mut self, start: Point, point: Point, threshold: f32) {
        self.add(point);
        if self.captured {
            return;
        }
        match gesture::stroke_move(start, self.anchor, point, threshold, self.started) {
            gesture::Move::Wait => {}
            gesture::Move::Start | gesture::Move::AdvanceAnchor => {
                self.started = true;
                self.anchor = point;
            }
            gesture::Move::Capture => self.captured = true,
        }
    }

    fn finish(&mut self, point: Point) -> Option<char> {
        if !self.started || self.points.len() < 4 {
            return None;
        }
        self.points.extend(point.map(f64::from));
        gesture::recognize(&self.points)
    }
}

pub(super) fn configure(ui: &mut Ui) -> Result {
    let class = "android/view/ViewConfiguration";
    let config = ui
        .env
        .call_static_method(
            class,
            "get",
            "(Landroid/content/Context;)Landroid/view/ViewConfiguration;",
            &[JValue::Object(ui.activity)],
        )?
        .l()?;
    let slop = ui
        .env
        .call_method(&config, "getScaledTouchSlop", "()I", &[])?
        .i()? as f32;
    let double_slop = ui
        .env
        .call_method(&config, "getScaledDoubleTapSlop", "()I", &[])?
        .i()? as f32;
    let fling = ui
        .env
        .call_method(&config, "getScaledMinimumFlingVelocity", "()I", &[])?
        .i()? as f32;
    let double_timeout = i64::from(
        ui.env
            .call_static_method(class, "getDoubleTapTimeout", "()I", &[])?
            .i()?,
    );
    let hold_timeout = i64::from(
        ui.env
            .call_static_method(class, "getLongPressTimeout", "()I", &[])?
            .i()?,
    );
    let letters = ui.boolean("GESTURE_LETTERS_ENABLED", false);
    let threshold = ui.dp(30) as f32;
    let widget_swipe = [true, false].map(|left| {
        matches!(
            swipe_action(ui, left),
            Some((_, crate::preferences::OPEN_WIDGET_SPACE))
        )
    });
    let state = &mut ui.state.home.touch;
    state.widget_swipe = widget_swipe;
    state.slop = slop;
    state.double_slop = double_slop;
    state.double_timeout = double_timeout;
    state.hold_timeout = hold_timeout;
    state.min_distance = (3. * slop).max(48. * ui.state.density);
    state.min_velocity = 4. * fling;
    state.threshold = threshold;
    state.letters_enabled = letters;
    Ok(())
}

pub(super) fn attach(ui: &mut Ui, view: &Obj, slot: Option<usize>) -> Result {
    if let Some(number) = slot {
        ui.on_click(view, move |ui| edit::tap(ui, number))?;
        ui.on_long(view, move |ui| edit::long(ui, number))?;
    } else {
        ui.set_id(view, BACKGROUND)?;
        ui.on_long(view, home_menu)?;
    }
    super::accessibility::attach(ui, view)?;
    ui.on_touch(view, move |ui, event| {
        dispatch(ui, event, slot)?;
        Ok(true)
    })
}

/// One touch on a label such as the clock or the first-run tip.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Press {
    Idle,
    Down(Point, i64),
    Swipe,
}

impl Press {
    fn advance(self, event: &Touch, slop: f32) -> Self {
        let point = [event.raw_x, event.raw_y];
        match (self, event.action) {
            (_, 0) => Self::Down(point, event.time),
            // A flick can end before Android reports any movement.
            (Self::Down([x, y], _), 1 | 2)
                if home_rules::past_slop(point[0] - x, point[1] - y, slop) =>
            {
                Self::Swipe
            }
            (Self::Down(..), 2) | (Self::Swipe, _) => self,
            _ => Self::Idle,
        }
    }
}

/// Let a drag that starts on a label continue as a background swipe. The
/// label keeps its own tap and hold, also for screen readers.
pub(super) fn pass_swipes(ui: &mut Ui, view: &Obj) -> Result {
    let press = Cell::new(Press::Idle);
    ui.on_touch(view, move |ui, event| {
        let before = press.get();
        press.set(before.advance(&event, ui.state.home.touch.slop));
        if press.get() != Press::Swipe {
            return Ok(false);
        }
        if let Press::Down([raw_x, raw_y], time) = before {
            // The hold already opened a menu. Do not swipe Home behind it.
            if !ui.state.dialogs.is_empty() {
                press.set(Press::Idle);
                return Ok(false);
            }
            ui.env
                .call_method(&ui.motion_view, "cancelLongPress", "()V", &[])?;
            ui.env
                .call_method(&ui.motion_view, "setPressed", "(Z)V", &[false.into()])?;
            let start = Touch {
                action: 0,
                raw_x,
                raw_y,
                time,
            };
            adopt(ui, &start)?;
        }
        dispatch(ui, event, None)?;
        Ok(true)
    })
}

fn pressed(ui: &mut Ui, slot: Option<usize>, value: bool) -> Result {
    if let Some(n) = slot {
        let view = ui.find(1100 + n as i32)?;
        if !view.is_null() {
            ui.env
                .call_method(view, "setPressed", "(Z)V", &[value.into()])?;
        }
    }
    Ok(())
}

fn feedback(ui: &mut Ui, kind: i32) -> Result {
    let screen = ui.find(BACKGROUND)?;
    if !screen.is_null() {
        let kind = if ui.state.sdk < 30 && kind >= 16 {
            3
        } else {
            kind
        };
        ui.env
            .call_method(screen, "performHapticFeedback", "(I)Z", &[kind.into()])?;
    }
    Ok(())
}

fn track(ui: &mut Ui, down: bool) -> Result {
    if ui.motion.is_null() {
        return Ok(());
    }
    if down {
        let velocity = ui
            .env
            .call_static_method(
                "android/view/VelocityTracker",
                "obtain",
                "()Landroid/view/VelocityTracker;",
                &[],
            )?
            .l()?;
        ui.state.home.touch.velocity = Some(ui.env.new_global_ref(velocity)?);
    }
    if let Some(velocity) = &ui.state.home.touch.velocity {
        ui.env.call_method(
            velocity,
            "addMovement",
            "(Landroid/view/MotionEvent;)V",
            &[(&ui.motion).into()],
        )?;
    }
    Ok(())
}

fn release_velocity(ui: &mut Ui, sample: bool) -> Result<Point> {
    let Some(velocity) = ui.state.home.touch.velocity.take() else {
        return Ok([0., 0.]);
    };
    let mut xy = [0., 0.];
    if sample {
        ui.env
            .call_method(&velocity, "computeCurrentVelocity", "(I)V", &[1000.into()])?;
        xy = [
            ui.env
                .call_method(&velocity, "getXVelocity", "()F", &[])?
                .f()?,
            ui.env
                .call_method(&velocity, "getYVelocity", "()F", &[])?
                .f()?,
        ];
    }
    ui.env.call_method(velocity, "recycle", "()V", &[])?;
    Ok(xy)
}

pub(super) fn clear_slide(ui: &mut Ui) -> Result {
    let motion = ui.state.home.touch.slide.take();
    if motion == Some(true) {
        ui.follow_page(super::ROOT, motion, 0.)?;
    }
    Ok(())
}

/// A swipe that leaves a widget or label continues as if it began on the
/// background. Its tap, double tap and hold stay with that view.
pub(crate) fn adopt(ui: &mut Ui, start: &Touch) -> Result {
    clear_slide(ui)?;
    if ui.state.home.touch.ink.is_some() {
        trail::clear(ui)?;
    }
    ui.state
        .home
        .touch
        .down([start.raw_x, start.raw_y], start.time, false);
    track(ui, true)
}

pub(crate) fn dispatch(ui: &mut Ui, e: Touch, slot: Option<usize>) -> Result {
    let point = [e.raw_x, e.raw_y];
    if matches!(e.action, 0 | 1 | 3 | 5) {
        clear_slide(ui)?;
    }
    if e.action == 0 {
        if ui.state.home.touch.ink.is_some() {
            trail::clear(ui)?;
        }
        ui.state.home.touch.down(point, e.time, slot.is_none());
        track(ui, true)?;
        pressed(ui, slot, true)?;
        let serial = ui.state.home.touch.serial;
        // Count from delivery, not the hardware's timestamp. Give Android a
        // frame for coalesced moves so a slow main thread cannot steal swipes.
        return ui.after(ui.state.home.touch.hold_timeout + 16, move |ui| {
            if !ui.state.home.touch.held(serial)
                || ui.state.page != Page::Home
                || !ui.state.dialogs.is_empty()
                || !ui.state.resumed
            {
                return Ok(());
            }
            release_velocity(ui, false)?;
            ui.state.home.touch.reset();
            pressed(ui, slot, false)?;
            feedback(ui, 0)?;
            match slot {
                Some(number) => edit::long(ui, number),
                None => home_menu(ui),
            }
        });
    }
    if !ui.state.home.touch.active {
        return Ok(());
    }
    match e.action {
        2 => {
            if !ui.state.home.touch.letter.captured {
                track(ui, false)?;
            }
            if ui.state.home.touch.move_to(point) {
                pressed(ui, slot, false)?;
            }
            let state = &ui.state.home.touch;
            // Keep letter strokes aligned with the stationary ink overlay.
            if !state.letters_enabled && state.moved && state.widget_swipe != [false; 2] {
                let dx = point[0] - state.start[0];
                let x = if state.widget_swipe[usize::from(dx > 0.)] {
                    home_rules::page_offset(
                        dx,
                        point[1] - state.start[1],
                        home_rules::HOME_SLANT,
                        state.slop,
                        ui.state.width as f32,
                    )
                } else {
                    0.
                };
                ui.state.home.touch.slide = ui.follow_page(super::ROOT, state.slide, x)?;
            }
            if ui.state.home.touch.letters_enabled {
                // VelocityTracker consumes the MotionEvent itself. Reading its
                // batched points individually is useful only for letter shapes.
                let samples = ui
                    .env
                    .call_method(&ui.motion, "getHistorySize", "()I", &[])?
                    .i()?;
                if samples > 0 {
                    let (local_x, local_y) = ui.motion_xy()?;
                    for i in 0..samples {
                        let x = ui
                            .env
                            .call_method(&ui.motion, "getHistoricalX", "(I)F", &[i.into()])?
                            .f()?;
                        let y = ui
                            .env
                            .call_method(&ui.motion, "getHistoricalY", "(I)F", &[i.into()])?
                            .f()?;
                        ui.state
                            .home
                            .touch
                            .letter
                            .add([x + (e.raw_x - local_x), y + (e.raw_y - local_y)]);
                    }
                }
                let state = &mut ui.state.home.touch;
                state.letter.advance(state.start, point, state.threshold);
                if state.letter.started && trail::extend(ui, samples as usize).is_err() {
                    ui.env.exception_clear()?;
                }
            }
        }
        1 => {
            if !ui.state.home.touch.moved {
                pressed(ui, slot, false)?;
            }
            let state = &mut ui.state.home.touch;
            state.active = false;
            state.move_to(point);
            let sample = state.needs_velocity(point);
            if sample {
                track(ui, false)?;
            }
            let velocity = release_velocity(ui, sample)?;
            let state = &mut ui.state.home.touch;
            let tap = !state.moved;
            let direction = state.swipe(point, velocity);
            let captured = state.letter.captured;
            let letter = state.letter.finish(point);
            if let Some(letter) = letter {
                if let Some(target) = mapped(&ui.string("GESTURE_LETTER_MAPPINGS"), letter) {
                    trail::clear(ui)?;
                    feedback(ui, 16)?;
                    return target.launch(ui);
                }
                let text = ui.s("no_app_for_letter").replace("%s", &letter.to_string());
                ui.toast(&text)?;
            }
            if captured {
                feedback(ui, 17)?;
                return trail::reject(ui);
            }
            if ui.state.home.touch.ink.is_some() {
                trail::clear(ui)?;
            }
            if tap {
                if let Some(number) = slot {
                    return edit::tap(ui, number);
                }
                // The tap that ends widget editing is not half of a double tap.
                if crate::widgets::stop_editing(ui)? {
                    return Ok(());
                }
                if ui.state.home.touch.second {
                    return execute(ui, DOUBLE, ui.int(DOUBLE, 3));
                }
                ui.state.home.touch.previous_tap = Some((e.time, point));
            } else {
                return match direction {
                    0 => swipe_app(ui, true),
                    1 => swipe_app(ui, false),
                    2 => drawer(ui),
                    3 if ui.int("SWIPE_DOWN_ACTION", 2) == 1 => ui.web_search(""),
                    3 => ui.notifications(),
                    _ => Ok(()),
                };
            }
        }
        3 | 5 => {
            if !ui.state.home.touch.moved {
                pressed(ui, slot, false)?;
            }
            release_velocity(ui, false)?;
            if ui.state.home.touch.ink.is_some() {
                trail::clear(ui)?;
            }
            ui.state.home.touch.reset();
        }
        _ => {}
    }
    Ok(())
}

fn mapped(text: &str, letter: char) -> Option<Link> {
    let raw = text.encode_utf16().collect::<Vec<_>>();
    stored::letters(&raw).chunks_exact(5).rev().find_map(|row| {
        let [start, a, b, c, end] = <[i32; 5]>::try_from(row).ok()?.map(|n| n as usize);
        let ch = char::from_u32(u32::from(raw[start]))?;
        ch.eq_ignore_ascii_case(&letter).then(|| Link {
            package: String::from_utf16_lossy(&raw[a + 1..b]),
            activity: String::from_utf16_lossy(&raw[b + 1..c]),
            user: String::from_utf16_lossy(&raw[c + 1..end]),
            ..Link::default()
        })
    })
}

fn swipe_field(ui: &Ui, left: bool, key: &str) -> String {
    let direction = if left { "LEFT" } else { "RIGHT" };
    ui.string(&format!("APP_{key}_SWIPE_{direction}"))
}

fn swipe_link(ui: &Ui, left: bool) -> Link {
    let field = |key| swipe_field(ui, left, key);
    Link {
        name: field("NAME"),
        package: field("PACKAGE"),
        activity: field("ACTIVITY_CLASS_NAME"),
        user: field("USER"),
        ..Link::default()
    }
}

fn swipe_action(ui: &Ui, left: bool) -> Option<(&'static str, i32)> {
    let (enable, key) = if left {
        ("SWIPE_LEFT_ENABLED", LEFT)
    } else {
        ("SWIPE_RIGHT_ENABLED", RIGHT)
    };
    let action = ui.int(key, -1);
    ui.boolean(enable, true)
        .then_some((key, if action == -1 { 0 } else { action }))
}

/// What a swipe does, for a screen reader's list of actions. None if it does
/// nothing or Home offers the same action anyway.
pub(super) fn swipe_label(ui: &mut Ui, left: bool) -> Option<String> {
    const NOTIFICATIONS: i32 = 1;
    const NONE: i32 = 6;
    let (_, action) = swipe_action(ui, left)?;
    let app = match action {
        0 => {
            let app = swipe_link(ui, left);
            if app.package.is_empty() {
                ui.s(if left { "camera" } else { "phone" })
            } else {
                app.name
            }
        }
        4 => ui.s("camera"),
        NOTIFICATIONS | NONE | crate::preferences::OPEN_WIDGET_SPACE => return None,
        _ => return crate::settings::action_label(action).map(|key| ui.s(key)),
    };
    (!app.is_empty()).then(|| ui.s("a11y_open_app").replace("%1$s", &app))
}

pub(super) fn swipe_app(ui: &mut Ui, left: bool) -> Result {
    if let Some((key, action)) = swipe_action(ui, left) {
        execute(ui, key, action)
    } else {
        Ok(())
    }
}

fn execute(ui: &mut Ui, key: &'static str, action: i32) -> Result {
    match action {
        0 if key == DOUBLE => {
            let app = Link {
                package: ui.string("DOUBLE_TAP_APP_PACKAGE"),
                activity: ui.string("DOUBLE_TAP_APP_ACTIVITY"),
                user: ui.string("DOUBLE_TAP_APP_USER"),
                ..Link::default()
            };
            if app.package.is_empty() {
                Ok(())
            } else {
                app.launch(ui)
            }
        }
        0 => {
            let app = swipe_link(ui, key == LEFT);
            if !app.package.is_empty() {
                app.launch(ui)
            } else if key == LEFT {
                ui.start_action("android.media.action.STILL_IMAGE_CAMERA", None)
            } else {
                ui.start_action("android.intent.action.DIAL", None)
            }
        }
        1 => ui.notifications(),
        2 => ui.web_search(""),
        3 if key == DOUBLE => ui.lock(),
        3 => ui.lock_for(key),
        4 => ui.start_action("android.media.action.STILL_IMAGE_CAMERA", None),
        5 => torch::toggle(ui),
        7 => ui.quiet(),
        8 => ui.quick_focus(),
        9 => ui.grayscale(),
        crate::preferences::OPEN_WIDGET_SPACE if key != DOUBLE => {
            ui.open_widgets()?;
            ui.arrive(super::WIDGETS, key == LEFT)
        }
        _ => Ok(()),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn tap_requires_two_nearby_background_touches_and_lift_between_them() {
        let mut t = Tracker {
            double_slop: 16.,
            double_timeout: 300,
            ..Tracker::default()
        };
        let mut second = |point, time, background| {
            t.previous_tap = Some((10, [0., 0.]));
            t.down(point, time, background);
            t.second
        };
        assert!(!second([1., 1.], 80, false));
        assert!(!second([17., 0.], 80, true));
        assert!(!second([1., 1.], 311, true));
        assert!(second([1., 1.], 310, true));
    }
    #[test]
    fn a_swipe_or_hold_soon_after_a_tap_is_still_a_swipe_or_hold() {
        let mut t = Tracker {
            slop: 8.,
            double_slop: 100.,
            double_timeout: 300,
            min_distance: 48.,
            min_velocity: 200.,
            previous_tap: Some((10, [10., 90.])),
            ..Tracker::default()
        };
        t.down([10., 90.], 130, true);
        assert!(t.second && t.held(t.serial));
        assert!(t.move_to([10., 20.]));
        assert_eq!(t.swipe([10., 20.], [0.; 2]), 2);
        // The swipe used up the first tap.
        t.down([10., 90.], 200, true);
        assert!(!t.second);
    }
    #[test]
    fn movement_or_new_stream_permanently_cancels_the_old_hold() {
        let mut t = Tracker {
            slop: 8.,
            min_distance: 48.,
            min_velocity: 200.,
            ..Tracker::default()
        };
        t.down([10., 60.], 0, true);
        let token = t.serial;
        assert!(t.held(token));
        assert!(t.move_to([10., 51.]));
        assert!(!t.move_to([10., 60.]));
        assert!(!t.held(token));
        assert_eq!(t.swipe([10., 49.], [0., -210.]), 2);
        assert_eq!(t.swipe([10., 49.], [0., -15.]), -1);
        t.down([10., 60.], 100, true);
        assert!(!t.held(token));
        assert!(t.held(t.serial));
    }
    #[test]
    fn a_label_keeps_its_tap_and_hands_over_only_a_drag() {
        let touch = |action, raw_x, raw_y| Touch {
            action,
            raw_x,
            raw_y,
            time: 7,
        };
        let down = Press::Idle.advance(&touch(0, 10., 60.), 8.);
        assert_eq!(down, Press::Down([10., 60.], 7));
        // A tap or a hold may drift within the slop.
        assert_eq!(down.advance(&touch(2, 10., 52.), 8.), down);
        assert_eq!(down.advance(&touch(1, 10., 52.), 8.), Press::Idle);
        let swipe = down.advance(&touch(2, 10., 51.), 8.);
        assert_eq!(swipe, Press::Swipe);
        // The label never gets the stroke back, wherever the finger ends.
        for action in [1, 2, 3, 5] {
            assert_eq!(swipe.advance(&touch(action, 10., 60.), 8.), Press::Swipe);
        }
        assert_eq!(swipe.advance(&touch(0, 10., 60.), 8.), down);
        assert_eq!(down.advance(&touch(1, 10., 20.), 8.), Press::Swipe);
        // A second finger or a scrolling parent ends the press.
        for action in [3, 5] {
            let idle = down.advance(&touch(action, 10., 20.), 8.);
            assert_eq!(idle, Press::Idle);
            assert_eq!(idle.advance(&touch(2, 10., 20.), 8.), Press::Idle);
        }
    }
    #[test]
    fn only_a_short_swipe_can_need_a_release_velocity_sample() {
        let mut t = Tracker {
            slop: 8.,
            min_distance: 48.,
            min_velocity: 200.,
            ..Tracker::default()
        };
        for dx in [-48., -47., -16., -9., -8., 0., 8., 9., 16., 47., 48.] {
            for dy in [-48., -47., -16., -9., -8., 0., 8., 9., 16., 47., 48.] {
                let end = [dx, dy];
                t.down([0.; 2], 0, true);
                t.move_to(end);
                let sample = t.needs_velocity(end);
                let slow = t.swipe(end, [0.; 2]);
                let fast = t.swipe(end, [-200., 200.]);
                assert_eq!(sample, slow != fast, "{end:?}");
                for v in [[0., 201.], [-201., 0.], [199., 199.], [200., -200.]] {
                    let measured = t.swipe(end, v);
                    assert_eq!(if sample { measured } else { slow }, measured);
                }
                t.letter.captured = true;
                assert!(!t.needs_velocity(end));
            }
        }
    }
    #[test]
    fn trail_borrows_the_whole_start_then_only_connected_new_edges() {
        let mut t = Tracker::default();
        for i in 0..6 {
            t.letter.add([i as f32, 0.]);
        }
        assert_eq!(t.trail_points(true, 0), t.letter.points);
        assert_eq!(t.trail_points(false, 0), [4., 0., 5., 0.]);
        assert_eq!(t.trail_points(false, 2), [2., 0., 3., 0., 4., 0., 5., 0.]);
        // Decimation can leave fewer points than the latest batch.
        assert_eq!(t.trail_points(false, 9), t.letter.points);
    }
    #[test]
    fn letter_capture_and_decimation_keep_endpoints() {
        let mut path = Stroke::default();
        path.add([0., 0.]);
        for i in 1..=1025 {
            path.advance([0., 0.], [0., i as f32], 30.);
        }
        assert!(path.started && !path.captured && path.points.len() <= 1024);
        for i in 1..=1025 {
            path.advance([0., 0.], [i as f32, 1025.], 30.);
        }
        assert!(path.captured);
        assert_eq!(path.finish([1026., 1025.]), Some('L'));
        assert_eq!(path.points[0..2], [0., 0.]);
    }
    #[test]
    fn last_well_formed_mapping_wins_including_profile() {
        let app = mapped(
            "A:one::,a:two:Two:UserHandle{10},A:not:valid:four:separators",
            'A',
        )
        .unwrap();
        assert_eq!(
            (
                app.package.as_str(),
                app.activity.as_str(),
                app.user.as_str()
            ),
            ("two", "Two", "UserHandle{10}")
        );
        assert!(mapped("broken", 'A').is_none());
    }
}
