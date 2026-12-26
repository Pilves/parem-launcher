//! The bar under each widget. In edit mode a drag on it changes the existing
//! layout until release or cancellation. Otherwise the drag goes to the page.
use super::{FRAME, options, reorder, report_size};
use crate::widgets::{
    Store, Surface,
    edit::{Grip, Held, held},
    store::{MAX_HEIGHT, MIN_HEIGHT},
    touch,
};
use crate::{Dismiss, MATCH, Obj, Page, Result, Ui, home};
use jni::objects::JValue;
use std::{cell::Cell, rc::Rc};

const HANDLE_ID: i32 = 3050;
const HANDLE: i32 = 24;
pub(super) const STRIP: i32 = 48;
// Outside edit mode only the area around the visible bar opens the options.
// Taps beside it belong to the page or the widget.
const HANDLE_WIDTH: i32 = 96;
// A provider can rebuild its entire RemoteViews on every size change. Keep
// layout synchronous, but coalesce provider work while the finger moves.
const PREVIEW_INTERVAL_MS: i64 = 100;

fn placement(ui: &mut Ui, child: &Obj, field: &str, value: i32) -> Result {
    let lp = ui
        .env
        .call_method(
            child,
            "getLayoutParams",
            "()Landroid/view/ViewGroup$LayoutParams;",
            &[],
        )?
        .l()?;
    ui.env.set_field(&lp, field, "I", value.into())?;
    ui.env.call_method(
        child,
        "setLayoutParams",
        "(Landroid/view/ViewGroup$LayoutParams;)V",
        &[JValue::Object(&lp)],
    )?;
    Ok(())
}

/// In edit mode the bar is thicker, in the accent colour, and can be dragged
/// anywhere along the widget's edge.
fn style(ui: &mut Ui, handle: &Obj, bar: &Obj, store: &Store, id: i32) -> Result {
    let editing = ui.state.widgets.editing;
    // On Home the bar lies on the widget. A chosen background may hide the
    // accent, but not black or white.
    let backdrop = if ui.state.page == Page::Home {
        super::backdrop(store, id)
    } else {
        None
    };
    let color = match backdrop {
        Some(color) => color ^ 0x00ffffff,
        None if editing => ui.state.accent,
        None => ui.state.muted,
    };
    ui.background(bar, color)?;
    let (thickness, width) = if editing {
        (6, MATCH)
    } else {
        (3, ui.dp(HANDLE_WIDTH))
    };
    placement(ui, bar, "height", ui.dp(thickness))?;
    placement(ui, handle, "width", width)
}

/// Show whether the bars on this page resize.
pub(in crate::widgets) fn style_bars(ui: &mut Ui) -> Result {
    if ui.state.page == Page::Home {
        return ui.on_wallpaper(restyle);
    }
    restyle(ui)
}

fn restyle(ui: &mut Ui) -> Result {
    let Some(surface) = Surface::for_page(ui.state.page) else {
        return Ok(());
    };
    let store = Store::read(ui);
    for (index, id) in store.visible(surface).into_iter().enumerate() {
        let handle = ui.find(HANDLE_ID + index as i32)?;
        if handle.is_null() {
            continue;
        }
        let bar = ui
            .env
            .call_method(&handle, "getChildAt", "(I)Landroid/view/View;", &[0.into()])?
            .l()?;
        style(ui, &handle, &bar, &store, id)?;
    }
    Ok(())
}

/// End the bar's own press, so that it neither clicks nor counts as a hold.
fn release(ui: &mut Ui, index: usize) -> Result {
    let handle = ui.find(HANDLE_ID + index as i32)?;
    if handle.is_null() {
        return Ok(());
    }
    ui.env.call_method(&handle, "cancelLongPress", "()V", &[])?;
    ui.env
        .call_method(&handle, "setPressed", "(Z)V", &[false.into()])?
        .v()
}

#[derive(Clone, Copy)]
struct Resize {
    slop: f32,
    start_y: f32,
    scroll_y: i32,
    saved: i32,
    height: i32,
    dragging: bool,
    queued: bool,
}

impl Resize {
    fn new(height: i32, slop: f32) -> Self {
        Self {
            slop,
            start_y: 0.,
            scroll_y: 0,
            saved: height,
            height,
            dragging: false,
            queued: false,
        }
    }

    fn preview(&mut self, y: f32, density: f32) {
        let delta = y - self.start_y;
        if self.dragging || delta.abs() > self.slop {
            self.dragging = true;
            self.height = (self.saved + (delta / density) as i32).clamp(MIN_HEIGHT, MAX_HEIGHT);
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
    let mut bottom = ui.env.call_method(&frame, "getBottom", "()I", &[])?.i()?;
    let space = ui.state.page == crate::Page::Widgets;
    if space {
        // On wide screens the frame is relative to its row.
        let parent = ui
            .env
            .call_method(&frame, "getParent", "()Landroid/view/ViewParent;", &[])?
            .l()?;
        bottom += ui.env.call_method(parent, "getTop", "()I", &[])?.i()?;
    }
    let target = scroll_target(
        start,
        bottom,
        viewport,
        ui.dp(if space { STRIP } else { HANDLE }),
    );
    ui.env
        .call_method(stack, "scrollTo", "(II)V", &[0.into(), target.into()])?
        .v()
}

pub(super) fn choose(ui: &mut Ui, id: i32) -> Result {
    let current = Store::read(ui).height(id);
    let mut heights = vec![
        MIN_HEIGHT, 120, 160, 200, 280, 360, 480, MAX_HEIGHT, current,
    ];
    heights.sort_unstable();
    heights.dedup();
    let title = ui.s("widget_resize");
    let template = ui.s("widget_height_dp");
    let labels: Vec<_> = heights
        .iter()
        .map(|n| template.replace("%1$d", &n.to_string()))
        .collect();
    let index = heights
        .iter()
        .position(|&h| h == current)
        .unwrap_or_default();
    ui.steps(&title, &labels, index, "save", move |ui, n| {
        let mut store = Store::read(ui);
        if store.ids.contains(&id) && heights[n] != store.height(id) {
            store.resize(id, heights[n]);
            store.save(ui)?;
            ui.refresh()?;
        }
        Ok(())
    })
}

pub(super) fn attach(
    ui: &mut Ui,
    frame: &Obj,
    index: usize,
    id: i32,
    store: &Store,
    fitter: Option<Rc<home::Fitter>>,
    can_reorder: bool,
) -> Result {
    let space = fitter.is_none();
    let initial = store.height(id);
    let handle = ui.view("android/widget/FrameLayout")?;
    ui.set_id(&handle, HANDLE_ID + index as i32)?;
    let bar = ui.view("android/view/View")?;
    ui.add(&handle, &bar, ui.dp(40), ui.dp(3))?;
    // Keep the grab bar inside Android's bottom widget padding. Centering
    // it in the entire touch target crossed the date on short clock widgets.
    if space {
        placement(ui, &bar, "gravity", 17)?;
        ui.add(frame, &handle, ui.dp(HANDLE_WIDTH), ui.dp(STRIP))?;
        placement(ui, &handle, "gravity", 1)?;
        ui.touchable(&handle)?;
    } else {
        ui.pad(&handle, 0, 0, 0, 2)?;
        placement(ui, &bar, "gravity", 81)?; // BOTTOM | CENTER_HORIZONTAL
        ui.add(frame, &handle, ui.dp(HANDLE_WIDTH), ui.dp(HANDLE))?;
        placement(ui, &handle, "gravity", 81)?;
    }
    // A new order redraws the page without leaving edit mode.
    style(ui, &handle, &bar, store, id)?;
    let description = ui
        .s("widget_options_numbered")
        .replace("%1$d", &(index + 1).to_string());
    ui.describe(&handle, &description)?;
    ui.on_click(&handle, move |ui| options(ui, id))?;
    ui.env
        .call_method(&handle, "setFocusable", "(Z)V", &[true.into()])?;
    ui.on_long(&handle, move |ui| {
        // Android refuses to drag with two fingers and would end the other
        // finger's resize without telling us.
        let free = ui.state.widgets.resizing.is_none();
        match held(ui.state.widgets.editing, can_reorder && free) {
            Held::Options => options(ui, id),
            Held::Reorder => {
                reorder::start(ui, index)?;
                Ok(())
            }
            Held::Wait => Ok(()),
        }
    })?;
    // ScrollView clamps to the previous bounds until its child is laid out.
    let pending = Rc::new(Cell::new(None));
    let scroll = pending.clone();
    ui.on_layout(frame, move |ui| {
        if let Some(start) = scroll.take() {
            follow_handle(ui, index, start)?;
        }
        Ok(())
    })?;
    let slop = touch::slop(ui)?;
    let resize = Rc::new(Cell::new(Resize::new(initial, slop)));
    let layout = move |ui: &mut Ui, frame: &Obj, from, to, finished| {
        if let Some(fitter) = &fitter {
            fitter.resize_widget(ui, frame, from, to, finished)
        } else if from != to {
            // The widget page scrolls freely. No shortcuts need refitting.
            home::set_height(ui, frame, ui.dp(to) + ui.dp(STRIP), None)
        } else {
            Ok(())
        }
    };
    let end = {
        let (resize, pending, layout) = (resize.clone(), pending.clone(), layout.clone());
        move |ui: &mut Ui, commit: bool| -> Result {
            let mut drag = resize.get();
            if !drag.dragging {
                return Ok(());
            }
            let from = drag.height;
            if !commit && from != drag.saved {
                pending.set(Some(drag.scroll_y));
            }
            let changed = drag.finish(commit);
            resize.set(drag);
            let wrapper = ui.find(FRAME + index as i32)?;
            if wrapper.is_null() {
                return Ok(());
            }
            layout(ui, &wrapper, from, drag.height, true)?;
            if changed {
                let mut store = Store::read(ui);
                store.resize(id, drag.height);
                store.save(ui)?;
            }
            // Restore the provider too on cancel or a round trip.
            // report_size skips dimensions it has already sent.
            report_size(ui, index, id, drag.height)
        }
    };
    let cancel: Dismiss = {
        let end = end.clone();
        Rc::new(move |ui: &mut Ui| {
            end(ui, false)?;
            release(ui, index)
        })
    };
    let grip = Cell::new(Grip::default());
    let hold = Cell::new(touch::Hold::default());
    ui.on_motion(&handle, move |ui, action| {
        if action == 0 {
            hold.set(touch::press(ui)?);
        }
        grip.set(grip.get().next(action, ui.state.widgets.editing));
        match grip.get() {
            Grip::Swipe => return touch::pass(ui, &hold, action, id, slop),
            Grip::Spent => {
                // Leaving edit mode undoes one resize. Another finger can hold
                // a second bar.
                cancel(ui)?;
                return Ok(true);
            }
            Grip::Resize => {}
        }
        let mut drag = resize.get();
        let from = drag.height;
        if action == 2 {
            let mut press = hold.get();
            if press.needs_position(action) {
                let (x, y) = ui.motion_xy()?;
                if press.observe(action, x, y, slop) {
                    // A sideways drag must not end as a tap on a bar this wide.
                    release(ui, index)?;
                }
                hold.set(press);
            }
            drag.preview(ui.motion_raw_y()?, ui.state.density);
            resize.set(drag);
            if from == drag.height {
                return Ok(drag.dragging);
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
                ui.state.widgets.resizing = Some(cancel.clone());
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
                ui.state.widgets.resizing = None;
                ui.env.call_method(
                    &wrapper,
                    "requestDisallowInterceptTouchEvent",
                    "(Z)V",
                    &[false.into()],
                )?;
                if drag.dragging {
                    end(ui, action == 1)?;
                    return Ok(true);
                }
            }
            _ => {}
        }
        // Android handles clicks and long presses until a resize takes over.
        Ok(drag.dragging)
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_burst_reports_only_the_latest_height_without_saving_it() {
        let mut drag = Resize::new(200, 16.);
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
        let mut drag = Resize::new(200, 8.);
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
        let mut resize = Resize::new(200, 21.);
        resize.start_y = 1200.;
        for y in [1221., 1179.] {
            resize.preview(y, 2.625); // A tap can move this far.
            assert!(!resize.dragging);
        }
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
        let mut resize = Resize::new(200, 8.);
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
