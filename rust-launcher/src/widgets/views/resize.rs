//! A resize gesture changes the existing layout until release or cancellation.
use super::{FRAME, options, report_size};
use crate::widgets::{
    Store,
    store::{MAX_HEIGHT, MIN_HEIGHT},
};
use crate::{MATCH, Obj, Result, Ui, home};
use jni::objects::JValue;
use std::{cell::Cell, rc::Rc};

const HANDLE: i32 = 24;
// A provider can rebuild its entire RemoteViews on every size change. Keep
// layout synchronous, but coalesce provider work while the finger moves.
const PREVIEW_INTERVAL_MS: i64 = 100;

fn placement(ui: &mut Ui, child: &Obj, gravity: i32) -> Result {
    let lp = ui
        .env
        .call_method(
            child,
            "getLayoutParams",
            "()Landroid/view/ViewGroup$LayoutParams;",
            &[],
        )?
        .l()?;
    ui.env.set_field(&lp, "gravity", "I", gravity.into())?;
    ui.env.call_method(
        child,
        "setLayoutParams",
        "(Landroid/view/ViewGroup$LayoutParams;)V",
        &[JValue::Object(&lp)],
    )?;
    Ok(())
}

#[derive(Clone, Copy)]
struct Resize {
    start_y: f32,
    scroll_y: i32,
    saved: i32,
    height: i32,
    dragging: bool,
    queued: bool,
}

impl Resize {
    fn new(height: i32) -> Self {
        Self {
            start_y: 0.,
            scroll_y: 0,
            saved: height,
            height,
            dragging: false,
            queued: false,
        }
    }

    fn preview(&mut self, y: f32, density: f32) {
        let delta = (y - self.start_y) / density;
        if self.dragging || delta.abs() >= 4. {
            self.dragging = true;
            self.height = (self.saved + delta as i32).clamp(MIN_HEIGHT, MAX_HEIGHT);
        }
    }

    fn queue_preview(&mut self) -> bool {
        self.dragging && !std::mem::replace(&mut self.queued, true)
    }

    fn take_preview(&mut self) -> Option<i32> {
        self.queued = false;
        self.dragging.then_some(self.height)
    }

    fn finish(&mut self, commit: bool) -> bool {
        let changed = commit && self.height != self.saved;
        if commit {
            self.saved = self.height;
        } else {
            self.height = self.saved;
        }
        // A pending post reads the live gesture, never a captured height.
        self.dragging = false;
        changed
    }
}

// Follow this handle only as far as necessary, relative to the starting
// scroll position. Dragging back then restores the original view.
fn scroll_target(start: i32, bottom: i32, viewport: i32, handle: i32) -> i32 {
    let first = (bottom - viewport).max(0);
    start.clamp(first, (bottom - handle).max(first))
}

fn follow_handle(ui: &mut Ui, index: usize, start: i32) -> Result {
    let stack = ui.find(home::WIDGETS)?;
    let frame = ui.find(FRAME + index as i32)?;
    if stack.is_null() || frame.is_null() {
        return Ok(());
    }
    let viewport = ui.env.call_method(&stack, "getHeight", "()I", &[])?.i()?;
    let bottom = ui.env.call_method(&frame, "getBottom", "()I", &[])?.i()?;
    let target = scroll_target(start, bottom, viewport, ui.dp(HANDLE));
    ui.env
        .call_method(stack, "scrollTo", "(II)V", &[0.into(), target.into()])?
        .v()
}

pub(super) fn attach(
    ui: &mut Ui,
    frame: &Obj,
    index: usize,
    id: i32,
    initial: i32,
    fitter: Option<Rc<home::Fitter>>,
) -> Result {
    let handle = ui.view("android/widget/FrameLayout")?;
    let bar = ui.view("android/view/View")?;
    ui.background(&bar, ui.state.muted)?;
    ui.add(&handle, &bar, ui.dp(40), ui.dp(3))?;
    // Keep the grab bar inside Android's bottom widget padding. Centering
    // it in the entire touch target crossed the date on short clock widgets.
    ui.pad(&handle, 0, 0, 0, 2)?;
    placement(ui, &bar, 81)?; // BOTTOM | CENTER_HORIZONTAL
    ui.add(frame, &handle, MATCH, ui.dp(HANDLE))?;
    placement(ui, &handle, 80)?;
    let description = ui.s("widget_options");
    ui.describe(&handle, &description)?;
    ui.on_click(&handle, move |ui| options(ui, id))?;
    ui.on_long(&handle, move |ui| options(ui, id))?;
    // ScrollView clamps to the previous bounds until its child is laid out.
    let pending = Rc::new(Cell::new(None));
    let scroll = pending.clone();
    ui.on_layout(frame, move |ui| {
        if let Some(start) = scroll.take() {
            follow_handle(ui, index, start)?;
        }
        Ok(())
    })?;
    let resize = Rc::new(Cell::new(Resize::new(initial)));
    let layout = move |ui: &mut Ui, frame: &Obj, from, to, finished| {
        if let Some(fitter) = &fitter {
            fitter.resize_widget(ui, frame, from, to, finished)
        } else if from != to {
            // The widget page scrolls freely. No shortcuts need refitting.
            home::set_height(ui, frame, ui.dp(to), None)
        } else {
            Ok(())
        }
    };
    ui.on_motion(&handle, move |ui, action| {
        let mut drag = resize.get();
        let from = drag.height;
        if action == 2 {
            drag.preview(ui.motion_raw_y()?, ui.state.density);
            resize.set(drag);
            if from == drag.height {
                return Ok(true);
            }
        }
        let wrapper = ui.find(FRAME + index as i32)?;
        if wrapper.is_null() {
            return Ok(false);
        }
        match action {
            0 => {
                drag.start_y = ui.motion_raw_y()?;
                let stack = ui.find(home::WIDGETS)?;
                drag.scroll_y = ui.env.call_method(&stack, "getScrollY", "()I", &[])?.i()?;
                resize.set(drag);
                ui.env.call_method(
                    wrapper,
                    "requestDisallowInterceptTouchEvent",
                    "(Z)V",
                    &[true.into()],
                )?;
            }
            2 => {
                pending.set(Some(drag.scroll_y));
                layout(ui, &wrapper, from, drag.height, false)?;
                if drag.queue_preview() {
                    let latest = resize.clone();
                    ui.after(PREVIEW_INTERVAL_MS, move |ui| {
                        let mut drag = latest.get();
                        let height = drag.take_preview();
                        latest.set(drag);
                        if let Some(height) = height {
                            report_size(ui, index, id, height)?;
                        }
                        Ok(())
                    })?;
                    resize.set(drag);
                }
            }
            1 | 3 => {
                ui.env.call_method(
                    &wrapper,
                    "requestDisallowInterceptTouchEvent",
                    "(Z)V",
                    &[false.into()],
                )?;
                if drag.dragging {
                    if action == 3 && from != drag.saved {
                        pending.set(Some(drag.scroll_y));
                    }
                    let changed = drag.finish(action == 1);
                    resize.set(drag);
                    layout(ui, &wrapper, from, drag.height, true)?;
                    if changed {
                        let mut store = Store::read(ui);
                        store.resize(id, drag.height);
                        store.save(ui)?;
                    }
                    // Restore the provider too on cancel or a round trip.
                    // report_size skips dimensions it has already sent.
                    report_size(ui, index, id, drag.height)?;
                } else if action == 1 {
                    options(ui, id)?;
                }
            }
            _ => {}
        }
        Ok(true)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_burst_reports_only_the_latest_height_without_saving_it() {
        let mut drag = Resize::new(200);
        assert!(!drag.queue_preview());
        drag.preview(44., 2.);
        assert!(drag.queue_preview());
        drag.preview(132., 2.);
        assert!(!drag.queue_preview());
        assert_eq!(drag.take_preview(), Some(266));
        assert_eq!(drag.saved, 200);
        drag.preview(146., 2.);
        assert!(drag.queue_preview());
        assert!(drag.finish(true));
        assert_eq!(drag.take_preview(), None);
        assert_eq!(drag.saved, 273);
    }

    #[test]
    fn a_late_callback_cannot_reapply_a_cancelled_preview() {
        let mut drag = Resize::new(200);
        drag.preview(-40., 1.);
        assert!(drag.queue_preview());
        assert_eq!(drag.take_preview(), Some(160));
        drag.preview(-50., 1.);
        assert!(drag.queue_preview());
        assert!(!drag.finish(false));
        assert_eq!(drag.height, 200);
        assert_eq!(drag.take_preview(), None);
        drag.preview(35., 1.);
        assert!(drag.queue_preview());
        assert!(!drag.finish(false));
        drag.preview(52., 1.);
        assert!(!drag.queue_preview());
        assert_eq!(drag.take_preview(), Some(252));
    }

    #[test]
    fn only_scroll_as_far_as_the_active_handle_needs() {
        assert_eq!(scroll_target(0, 400, 600, 24), 0);
        assert_eq!(scroll_target(0, 725, 600, 24), 125);
        assert_eq!(scroll_target(100, 550, 600, 24), 100);
        assert_eq!(scroll_target(100, 94, 600, 24), 70);
        assert_eq!(scroll_target(0, 94, 1, 24), 93);
    }

    #[test]
    fn drag_previews_are_absolute_and_the_next_press_starts_at_the_committed_size() {
        let mut resize = Resize::new(200);
        resize.start_y = 1200.;
        resize.preview(1208., 2.625);
        assert!(!resize.dragging);
        resize.preview(1404., 2.625);
        assert_eq!((resize.saved, resize.height), (200, 277));
        resize.preview(1608., 2.625);
        assert_eq!((resize.saved, resize.height), (200, 355));
        assert!(resize.finish(true));
        assert!(!resize.dragging);
        resize.start_y = 1760.;
        resize.preview(1352., 2.625);
        assert_eq!((resize.saved, resize.height), (355, 200));
        assert!(resize.finish(true));
    }

    #[test]
    fn cancelling_or_returning_to_the_start_leaves_the_saved_height_alone() {
        let mut resize = Resize::new(200);
        resize.start_y = 1000.;
        resize.preview(0., 1.);
        assert_eq!(resize.height, MIN_HEIGHT);
        resize.preview(2000., 1.);
        assert_eq!(resize.height, MAX_HEIGHT);
        assert!(!resize.finish(false));
        assert_eq!((resize.saved, resize.height), (200, 200));
        resize.start_y = 700.;
        resize.preview(800., 1.);
        resize.preview(700., 1.);
        assert!(resize.dragging); // Don't open the menu after a round trip.
        assert!(!resize.finish(true));
        assert_eq!((resize.saved, resize.height), (200, 200));
    }
}
