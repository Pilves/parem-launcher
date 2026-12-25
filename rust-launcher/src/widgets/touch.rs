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
struct Hold {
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

    fn needs_position(self, action: i32) -> bool {
        action == 0 || (action == 2 && self.pending)
    }

    /// True for the move that first leaves the slop.
    fn observe(&mut self, action: i32, x: f32, y: f32, slop: f32) -> bool {
        if !self.pending {
            return false;
        }
        let left = action == 2 && home_rules::past_slop(x - self.start[0], y - self.start[1], slop);
        if action != 2 || left {
            self.pending = false;
        }
        left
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

/// Keep the page's ScrollView from taking over the rest of this stream.
fn hold_page(ui: &mut Ui) -> Result {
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
            &[true.into()],
        )?;
    }
    Ok(())
}

/// Tell any pressed provider child that the launcher claimed this stream.
fn cancel(ui: &mut Ui, view: &JObject, stamp: i64, time: i64, at: [f32; 2]) -> Result {
    let cancel = ui
        .env
        .call_static_method(
            "android/view/MotionEvent",
            "obtain",
            "(JJIFFI)Landroid/view/MotionEvent;",
            &[
                stamp.into(),
                time.into(),
                3.into(),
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
        &[(&cancel).into()],
    )?;
    ui.env.call_method(cancel, "recycle", "()V", &[])?;
    Ok(())
}

fn hand(ui: &mut Ui, page: Page, event: Touch) -> Result {
    match page {
        Page::Home => home::dispatch(ui, event, None),
        _ => super::page::swipe(ui, event),
    }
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
        if action == 0 {
            let stamp = ui
                .env
                .call_method(&ui.motion, "getDownTime", "()J", &[])?
                .j()?;
            if claims_drags(ui.env, &view)? {
                hold_page(ui)?;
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
                cancel(
                    ui,
                    &pressed,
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
                cancel(ui, &view, current.stamp, event.time, current.start)?;
                current.handed = true;
                hold.set(current);
                if !vertical {
                    // Keep a sideways page swipe when the finger drifts vertically.
                    hold_page(ui)?;
                }
                // Raw coordinates keep the start where the page would have seen it.
                let start = Touch {
                    action: 0,
                    raw_x: current.start[0] + event.raw_x - x,
                    raw_y: current.start[1] + event.raw_y - y,
                    time: current.stamp,
                };
                if page == Page::Home {
                    home::adopt(ui, &start)?;
                } else {
                    super::page::swipe(ui, start)?;
                }
                hand(ui, page, event)?;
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
    fn a_drag_asks_children_to_scroll_against_the_finger() {
        assert_eq!(scroll_request(2., -30.), (true, 1));
        assert_eq!(scroll_request(-2., 30.), (true, -1));
        assert_eq!(scroll_request(-30., 2.), (false, 1));
        assert_eq!(scroll_request(30., -2.), (false, -1));
        assert_eq!(scroll_request(20., -20.), (true, 1));
    }
}
