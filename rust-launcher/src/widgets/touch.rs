//! Widget children can consume their own taps and scrolling. Keep observing
//! the stream over those children so a hold anywhere still opens host options.
use super::views::options;
use crate::{MATCH, Obj, Result, Ui, home_rules};
use jni::objects::JValue;
use std::{cell::Cell, rc::Rc};

#[derive(Clone, Copy, Default)]
struct Hold {
    stamp: i64,
    start: [f32; 2],
    pending: bool,
    consumed: bool,
}

impl Hold {
    fn press(stamp: i64, x: f32, y: f32) -> Self {
        Self {
            stamp,
            start: [x, y],
            pending: true,
            consumed: false,
        }
    }

    fn needs_position(self, action: i32) -> bool {
        action == 0 || (action == 2 && self.pending)
    }

    fn observe(&mut self, action: i32, x: f32, y: f32, slop: f32) {
        if self.pending
            && (action != 2 || home_rules::past_slop(x - self.start[0], y - self.start[1], slop))
        {
            self.pending = false;
        }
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
        let Some(cached) = ui.state.widgets.views.get(&id) else {
            return Ok(true);
        };
        let view = cached.view.clone();
        let mut current = hold.get();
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
                // Tell any pressed provider child that this tap was claimed by the launcher.
                let cancel = ui
                    .env
                    .call_static_method(
                        "android/view/MotionEvent",
                        "obtain",
                        "(JJIFFI)Landroid/view/MotionEvent;",
                        &[
                            stamp.into(),
                            stamp.saturating_add(timeout).into(),
                            3.into(),
                            state.start[0].into(),
                            state.start[1].into(),
                            0.into(),
                        ],
                    )?
                    .l()?;
                ui.env.call_method(
                    &cached.view,
                    "dispatchTouchEvent",
                    "(Landroid/view/MotionEvent;)Z",
                    &[(&cancel).into()],
                )?;
                ui.env.call_method(cancel, "recycle", "()V", &[])?;
                ui.env
                    .call_method(&cached.view, "performHapticFeedback", "(I)Z", &[0.into()])?;
                options(ui, id)
            })?;
        } else {
            current.observe(action, x, y, slop);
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
}
