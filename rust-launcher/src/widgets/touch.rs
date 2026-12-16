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

/// Lists and stacks inside a provider keep drags they can use, as in Launcher3.
fn scrolls(env: &mut JNIEnv, view: &JObject, vertical: bool, direction: i32) -> Result<bool> {
    let method = if vertical {
        "canScrollVertically"
    } else {
        "canScrollHorizontally"
    };
    if env
        .call_method(view, method, "(I)Z", &[direction.into()])?
        .z()?
        || env.is_instance_of(view, "android/widget/StackView")?
    {
        return Ok(true);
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
            && scrolls(env, &child, vertical, direction)?;
        env.delete_local_ref(child)?;
        if found {
            return Ok(true);
        }
    }
    Ok(false)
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

pub(super) fn observe(ui: &mut Ui, frame: &Obj, id: i32) -> Result {
    let page = ui.state.page;
    let overlay = ui.view("android/view/View")?;
    let label = ui.s("a11y_widget");
    ui.describe(&overlay, &label)?;
    ui.on_long(&overlay, move |ui| options(ui, id))?;
    let config = ui
        .env
        .call_static_method(
            "android/view/ViewConfiguration",
            "get",
            "(Landroid/content/Context;)Landroid/view/ViewConfiguration;",
            &[ui.activity.into()],
        )?
        .l()?;
    let slop = ui
        .env
        .call_method(config, "getScaledTouchSlop", "()I", &[])?
        .i()? as f32;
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
