//! Widget children can consume their own taps and scrolling. Keep observing
//! the stream over those children so a hold anywhere still opens host options,
//! and so a swipe no child can scroll goes to the page instead of a click.
use super::views::options;
use crate::{MATCH, Obj, Page, Result, Touch, Ui, home, home_rules};
use jni::{
    JNIEnv,
    objects::{JObject, JValue},
};
use std::{cell::Cell, rc::Rc};

#[derive(Clone, Copy, Default)]
pub(super) struct Hold {
    stamp: i64,
    start: [f32; 2],
    pending: bool,
    consumed: bool,
    handed: bool,
}

impl Hold {
    fn press(stamp: i64, x: f32, y: f32) -> Self {
        Self {
            stamp,
            start: [x, y],
            pending: true,
            consumed: false,
            handed: false,
        }
    }

    pub(super) fn needs_position(self, action: i32) -> bool {
        action == 0 || (action == 2 && self.pending)
    }

    /// True for the move that first leaves the slop.
    pub(super) fn observe(&mut self, action: i32, x: f32, y: f32, slop: f32) -> bool {
        if !self.pending {
            return false;
        }
        let left = action == 2 && home_rules::past_slop(x - self.start[0], y - self.start[1], slop);
        if action != 2 || left {
            self.pending = false;
        }
        left
    }

    /// True for a second finger on an open press. The touch is then neither a
    /// tap nor a swipe, as on Home's background.
    fn interrupt(&mut self, action: i32) -> bool {
        let ends = action == 5 && self.pending;
        if ends {
            self.pending = false;
            self.consumed = true;
        }
        ends
    }

    fn confirm(&mut self, stamp: i64) -> bool {
        if self.stamp != stamp || !self.pending {
            return false;
        }
        self.pending = false;
        self.consumed = true;
        true
    }
}

/// The axis and `canScroll*` direction a drag asks a child to scroll in.
fn scroll_request(dx: f32, dy: f32) -> (bool, i32) {
    let (vertical, delta) = if dy.abs() >= dx.abs() {
        (true, dy)
    } else {
        (false, dx)
    };
    (vertical, if delta < 0. { 1 } else { -1 })
}

/// Whether a visible view of the widget passes `test`. It answers None to be
/// asked about the children too.
fn any_view(
    env: &mut JNIEnv,
    view: &JObject,
    test: &impl Fn(&mut JNIEnv, &JObject) -> Result<Option<bool>>,
) -> Result<bool> {
    if let Some(answer) = test(env, view)? {
        return Ok(answer);
    }
    if !env.is_instance_of(view, "android/view/ViewGroup")? {
        return Ok(false);
    }
    let count = env.call_method(view, "getChildCount", "()I", &[])?.i()?;
    for index in 0..count {
        let child = env
            .call_method(
                view,
                "getChildAt",
                "(I)Landroid/view/View;",
                &[index.into()],
            )?
            .l()?;
        let found = !child.is_null()
            && env.call_method(&child, "getVisibility", "()I", &[])?.i()? == 0
            && any_view(env, &child, test)?;
        env.delete_local_ref(child)?;
        if found {
            return Ok(true);
        }
    }
    Ok(false)
}

/// Lists and stacks inside a provider keep drags they can use, as in Launcher3.
fn scrolls(env: &mut JNIEnv, view: &JObject, vertical: bool, direction: i32) -> Result<bool> {
    let method = if vertical {
        "canScrollVertically"
    } else {
        "canScrollHorizontally"
    };
    any_view(env, view, &|env, view| {
        let keeps = env
            .call_method(view, method, "(I)Z", &[direction.into()])?
            .z()?
            || env.is_instance_of(view, "android/widget/StackView")?;
        Ok(keeps.then_some(true))
    })
}

/// A page taller than the screen would take every vertical drag before the
/// widget sees it. Nested scrolling moves a list under the finger to its end
/// first and gives the page the rest; a drag beside the list stays with the
/// page. Returns true for a stack, which has no end and needs the whole drag.
fn claims_drags(env: &mut JNIEnv, view: &JObject) -> Result<bool> {
    any_view(env, view, &|env, view| {
        if env.is_instance_of(view, "android/widget/AbsListView")? {
            env.call_method(view, "setNestedScrollingEnabled", "(Z)V", &[true.into()])?;
            return Ok(Some(false));
        }
        Ok(env
            .is_instance_of(view, "android/widget/StackView")?
            .then_some(true))
    })
}

/// Keep the page's ScrollView from taking over the rest of this stream, or let
/// it again.
fn hold_page(ui: &mut Ui, hold: bool) -> Result {
    let parent = ui
        .env
        .call_method(
            &ui.motion_view,
            "getParent",
            "()Landroid/view/ViewParent;",
            &[],
        )?
        .l()?;
    if !parent.is_null() {
        ui.env.call_method(
            parent,
            "requestDisallowInterceptTouchEvent",
            "(Z)V",
            &[hold.into()],
        )?;
    }
    Ok(())
}

const DOWN: i32 = 0;
const CANCEL: i32 = 3;

/// Send a widget an event of our own: a cancel once the launcher claimed the
/// stream, or the press of a drag that began on the bar above it.
fn send(ui: &mut Ui, view: &JObject, action: i32, stamp: i64, time: i64, at: [f32; 2]) -> Result {
    let event = ui
        .env
        .call_static_method(
            "android/view/MotionEvent",
            "obtain",
            "(JJIFFI)Landroid/view/MotionEvent;",
            &[
                stamp.into(),
                time.into(),
                action.into(),
                at[0].into(),
                at[1].into(),
                0.into(),
            ],
        )?
        .l()?;
    ui.env.call_method(
        view,
        "dispatchTouchEvent",
        "(Landroid/view/MotionEvent;)Z",
        &[(&event).into()],
    )?;
    ui.env.call_method(event, "recycle", "()V", &[])?;
    Ok(())
}

fn hand(ui: &mut Ui, page: Page, event: Touch) -> Result {
    match page {
        Page::Home => home::dispatch(ui, event, None),
        _ => super::page::swipe(ui, event),
    }
}

/// The page takes a drag as if the finger had landed there. `at` is where this
/// first move past the slop is in the view the finger did land on.
fn hand_over(
    ui: &mut Ui,
    page: Page,
    hold: Hold,
    event: Touch,
    at: [f32; 2],
    vertical: bool,
) -> Result {
    // Keep a sideways page swipe when the finger drifts vertically.
    hold_page(ui, !vertical)?;
    // Raw coordinates keep the start where the page would have seen it.
    let start = Touch {
        action: DOWN,
        raw_x: hold.start[0] + event.raw_x - at[0],
        raw_y: hold.start[1] + event.raw_y - at[1],
        time: hold.stamp,
    };
    if page == Page::Home {
        home::adopt(ui, &start)?;
    } else {
        super::page::swipe(ui, start)?;
    }
    hand(ui, page, event)
}

fn down_time(ui: &mut Ui) -> Result<i64> {
    ui.env
        .call_method(&ui.motion, "getDownTime", "()J", &[])?
        .j()
}

pub(super) fn press(ui: &mut Ui) -> Result<Hold> {
    let (x, y) = ui.motion_xy()?;
    Ok(Hold::press(down_time(ui)?, x, y))
}

/// Where the bar lies on its widget. On Home both share one frame.
fn corner(ui: &mut Ui) -> Result<[f32; 2]> {
    let left = ui
        .env
        .call_method(&ui.motion_view, "getLeft", "()I", &[])?
        .i()?;
    let top = ui
        .env
        .call_method(&ui.motion_view, "getTop", "()I", &[])?
        .i()?;
    Ok([left as f32, top as f32])
}

/// Pass this event on to the widget under the bar, in the widget's coordinates.
fn forward(ui: &mut Ui, view: &JObject) -> Result {
    let [left, top] = corner(ui)?;
    let copy = ui
        .env
        .call_static_method(
            "android/view/MotionEvent",
            "obtain",
            "(Landroid/view/MotionEvent;)Landroid/view/MotionEvent;",
            &[(&ui.motion).into()],
        )?
        .l()?;
    ui.env
        .call_method(&copy, "offsetLocation", "(FF)V", &[left.into(), top.into()])?;
    ui.env.call_method(
        view,
        "dispatchTouchEvent",
        "(Landroid/view/MotionEvent;)Z",
        &[(&copy).into()],
    )?;
    ui.env.call_method(copy, "recycle", "()V", &[])?.v()
}

/// End the press of the view under the finger, so that it neither clicks nor
/// counts as a hold.
fn unpress(ui: &mut Ui) -> Result {
    ui.env
        .call_method(&ui.motion_view, "cancelLongPress", "()V", &[])?;
    ui.env
        .call_method(&ui.motion_view, "setPressed", "(Z)V", &[false.into()])?
        .v()
}

/// A touch on a bar outside edit mode, after its `press`. A drag goes to the
/// page as if it had started there, or on Home to a list in the widget the bar
/// lies on. Until then the answer is false and the bar handles its own tap and
/// hold.
pub(super) fn pass(
    ui: &mut Ui,
    hold: &Cell<Hold>,
    action: i32,
    id: i32,
    slop: f32,
) -> Result<bool> {
    if action == DOWN {
        // The first move of a fast sideways swipe can already drift past the
        // slop. The ScrollView would take it before the bar can tell.
        hold_page(ui, true)?;
        return Ok(false);
    }
    let page = ui.state.page;
    let mut current = hold.get();
    if current.handed {
        let event = ui.touch(action)?;
        hand(ui, page, event)?;
        return Ok(true);
    }
    if current.consumed {
        return Ok(false);
    }
    let view = ui
        .state
        .widgets
        .views
        .get(&id)
        .map(|cached| cached.view.clone());
    if !current.pending {
        if let Some(view) = &view {
            forward(ui, view)?;
        }
        return Ok(true);
    }
    if current.interrupt(action) {
        hold.set(current);
        hold_page(ui, false)?;
        unpress(ui)?;
    }
    if action != 2 {
        return Ok(false);
    }
    let (x, y) = ui.motion_xy()?;
    if !current.observe(action, x, y, slop) {
        return Ok(false);
    }
    // The hold already opened the options. Do not move the page behind them.
    current.consumed = !ui.state.dialogs.is_empty();
    hold.set(current);
    if current.consumed {
        return Ok(false);
    }
    unpress(ui)?;
    let [from_x, from_y] = current.start;
    let (vertical, direction) = scroll_request(x - from_x, y - from_y);
    if page == Page::Home
        && let Some(view) = &view
        && scrolls(ui.env, view, vertical, direction)?
    {
        let [left, top] = corner(ui)?;
        let (stamp, at) = (current.stamp, [from_x + left, from_y + top]);
        send(ui, view, DOWN, stamp, stamp, at)?;
        forward(ui, view)?;
        return Ok(true);
    }
    current.handed = true;
    hold.set(current);
    let event = ui.touch(action)?;
    hand_over(ui, page, current, event, [x, y], vertical)?;
    Ok(true)
}

pub(super) fn slop(ui: &mut Ui) -> Result<f32> {
    let config = ui
        .env
        .call_static_method(
            "android/view/ViewConfiguration",
            "get",
            "(Landroid/content/Context;)Landroid/view/ViewConfiguration;",
            &[ui.activity.into()],
        )?
        .l()?;
    Ok(ui
        .env
        .call_method(config, "getScaledTouchSlop", "()I", &[])?
        .i()? as f32)
}

pub(super) fn observe(ui: &mut Ui, frame: &Obj, id: i32) -> Result {
    let page = ui.state.page;
    let overlay = ui.view("android/view/View")?;
    // Leave touch exploration to the widget underneath, which Android names
    // after its provider. A long click listener here would take the hover
    // events. The numbered handle opens the options for screen readers.
    ui.env.call_method(
        &overlay,
        "setImportantForAccessibility",
        "(I)V",
        &[2.into()],
    )?;
    let slop = slop(ui)?;
    let timeout = i64::from(
        ui.env
            .call_static_method(
                "android/view/ViewConfiguration",
                "getLongPressTimeout",
                "()I",
                &[],
            )?
            .i()?,
    );
    let hold = Rc::new(Cell::new(Hold::default()));
    ui.on_motion(&overlay, move |ui, action| {
        let mut current = hold.get();
        // Even after a widget is removed mid-swipe, the page must see the end.
        if current.handed && action != 0 {
            let event = ui.touch(action)?;
            hand(ui, page, event)?;
            return Ok(true);
        }
        let Some(cached) = ui.state.widgets.views.get(&id) else {
            return Ok(true);
        };
        let view = cached.view.clone();
        // Once a child starts scrolling, forward its MotionEvents untouched
        // without two extra JNI calls on every move.
        let (x, y) = if current.needs_position(action) {
            ui.motion_xy()?
        } else {
            (0., 0.)
        };
        if action == 1 && current.pending && ui.state.widgets.editing {
            // The tap that ends edit mode is not a tap on the widget.
            current.pending = false;
            hold.set(current);
            let time = ui.touch(action)?.time;
            send(ui, &view, CANCEL, current.stamp, time, current.start)?;
            super::stop_editing(ui)?;
            return Ok(true);
        }
        if action == 0 {
            let stamp = down_time(ui)?;
            if claims_drags(ui.env, &view)? {
                hold_page(ui, true)?;
            }
            let pressed = view.clone();
            current = Hold::press(stamp, x, y);
            let timer = hold.clone();
            ui.after(timeout, move |ui| {
                let mut state = timer.get();
                if ui.state.page != page
                    || !ui.state.resumed
                    || !ui.state.dialogs.is_empty()
                    || !state.confirm(stamp)
                {
                    return Ok(());
                }
                let Some(cached) = ui.state.widgets.views.get(&id) else {
                    return Ok(());
                };
                if !ui.env.is_same_object(&pressed, &cached.view)? {
                    return Ok(());
                }
                timer.set(state);
                send(
                    ui,
                    &pressed,
                    CANCEL,
                    stamp,
                    stamp.saturating_add(timeout),
                    state.start,
                )?;
                ui.env
                    .call_method(&pressed, "performHapticFeedback", "(I)Z", &[0.into()])?;
                options(ui, id)
            })?;
        } else if current.observe(action, x, y, slop) {
            let (vertical, direction) = scroll_request(x - current.start[0], y - current.start[1]);
            if !scrolls(ui.env, &view, vertical, direction)? {
                let event = ui.touch(action)?;
                send(ui, &view, CANCEL, current.stamp, event.time, current.start)?;
                current.handed = true;
                hold.set(current);
                hand_over(ui, page, current, event, [x, y], vertical)?;
                return Ok(true);
            }
        }
        hold.set(current);
        if !current.consumed && !ui.motion.is_null() {
            ui.env.call_method(
                view,
                "dispatchTouchEvent",
                "(Landroid/view/MotionEvent;)Z",
                &[JValue::Object(&ui.motion)],
            )?;
        }
        Ok(true)
    })?;
    ui.add(frame, &overlay, MATCH, MATCH)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_a_new_press_or_a_pending_move_needs_coordinates() {
        let mut hold = Hold::default();
        assert!(hold.needs_position(0));
        hold = Hold::press(1, 0., 0.);
        assert!(hold.needs_position(2));
        for action in [1, 3, 5] {
            assert!(!hold.needs_position(action));
        }
        hold.observe(2, 0., 9., 8.);
        assert!(!hold.needs_position(2));
        assert!(hold.needs_position(0));
    }

    #[test]
    fn only_a_stationary_live_press_consumes_the_provider_tap() {
        let mut hold = Hold::press(1, 10., 20.);
        hold.observe(2, 13., 21., 8.);
        assert!(!hold.confirm(2));
        assert!(hold.confirm(1));
        assert!(!hold.confirm(1));
        assert!(hold.consumed);
        for action in [1, 2, 3, 5] {
            let mut hold = Hold::press(42, 10., 20.);
            hold.observe(action, 10., 29., 8.);
            assert!(!hold.confirm(42) && !hold.consumed);
        }
    }

    #[test]
    fn only_the_move_that_leaves_the_slop_hands_the_swipe_over() {
        let mut hold = Hold::press(1, 10., 20.);
        assert!(!hold.observe(2, 13., 21., 8.));
        assert!(hold.observe(2, 10., 9., 8.));
        assert!(!hold.observe(2, 10., -40., 8.));
        let mut hold = Hold::press(1, 10., 20.);
        assert!(!hold.observe(1, 10., 90., 8.));
        assert!(!hold.observe(2, 10., 90., 8.));
    }

    #[test]
    fn a_second_finger_ends_only_a_press_that_nobody_took() {
        let mut hold = Hold::press(1, 10., 20.);
        for action in [1, 2, 3, 6] {
            assert!(!hold.interrupt(action) && hold.pending);
        }
        assert!(hold.interrupt(5));
        assert!(hold.consumed && !hold.observe(2, 10., 90., 8.));
        let mut hold = Hold::press(1, 10., 20.);
        assert!(hold.observe(2, 10., 9., 8.));
        assert!(!hold.interrupt(5) && !hold.consumed);
    }

    #[test]
    fn a_drag_asks_children_to_scroll_against_the_finger() {
        assert_eq!(scroll_request(2., -30.), (true, 1));
        assert_eq!(scroll_request(-2., 30.), (true, -1));
        assert_eq!(scroll_request(-30., 2.), (false, 1));
        assert_eq!(scroll_request(30., -2.), (false, -1));
        assert_eq!(scroll_request(20., -20.), (true, 1));
    }
}
