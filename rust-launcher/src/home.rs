//! The launcher surface. Views and their listeners are rebuilt from saved
//! slots and the current profile snapshot. No view is needed to launch a slot.
mod accessibility;
mod clock;
mod edit;
mod input;
mod slots;
mod torch;
mod updates;
pub(crate) use edit::unlock;
pub(crate) use input::{adopt, dispatch};
pub(crate) use updates::{clock_changed, format_changed, release_clock, stop_clock};
mod trail;
pub(crate) use accessibility::{accessibility_action, accessibility_info, exploration_changed};
pub(crate) use torch::torch_changed;

use crate::sheet::{Row, Sheet};
use crate::{MATCH, Obj, Page, Result, Ui, WRAP, home_rules, widgets};
pub(crate) use clock::{pick_clock, refresh_clock, refresh_held, update_weather};
use jni::objects::JValue;
use slots::Slot;
pub(crate) use slots::{HomeCandidate, checked_url};
use std::{cell::Cell, rc::Rc};

const START: i32 = 0x0080_0003;
const CENTER: i32 = 17;
const CENTER_VERTICAL: i32 = 16;
const BOTTOM: i32 = 80;
const OVERLAY: i32 = 1010;
pub(crate) const ROOT: i32 = 1011;
const CONTENT: i32 = 1013;
pub(crate) const WIDGETS: i32 = 1014;
const SCROLL: i32 = 1015;
const NOTICE: i32 = 1016;
const FIRST_SLOT: i32 = 1101;

#[derive(Default)]
pub(crate) struct State {
    capacity: Option<i32>,
    icons: IconLayout,
    hidden: Vec<String>,
    notice_until: i64,
    widget_room: Option<i32>,
    // Widget space moves widgets to Home without a laid out Home. Keep the
    // last portrait fit for this window size.
    widget_budget: Option<(i32, i32, i32)>,
    // How far the last first estimate was above the measured height, mostly
    // the system bars. It keeps the held line from moving after each redraw.
    overlap: i32,
    undo: Option<(usize, Slot)>,
    touch: input::Tracker,
    torch: torch::State,
    accessibility: accessibility::State,
    clock_scheduled: bool,
    labels: clock::Labels,
    updates: Option<updates::Updates>,
    format: Option<jni::objects::GlobalRef>,
    colors: Option<jni::objects::GlobalRef>,
}

pub(crate) fn reset(ui: &mut Ui) -> Result<bool> {
    // A repeat Home intent can retain the same views. Cancel the rejected
    // stroke's fade before invalidating its pending cleanup callback.
    trail::clear(ui)?;
    input::clear_slide(ui)?;
    ui.state.home.touch.reset();
    Ok(ui.state.home.undo.take().is_some())
}

pub(crate) fn capacity(ui: &Ui) -> i32 {
    ui.state.home.capacity.unwrap_or(8)
}

pub(crate) fn widget_room(ui: &Ui) -> Option<i32> {
    if ui.state.page == Page::Home {
        ui.state.home.widget_room
    } else {
        None
    }
}

pub(crate) fn widget_budget(ui: &Ui) -> Option<i32> {
    let (width, height, budget) = ui.state.home.widget_budget?;
    (width == ui.state.width && height == ui.state.height).then_some(budget)
}

pub(crate) fn message(ui: &mut Ui, key: &str) -> Result {
    let text = ui.s(key);
    ui.toast(&text)
}

pub(crate) fn option<'j>(
    ui: &mut Ui<'_, 'j>,
    sheet: &mut Sheet<'j>,
    key: &str,
    action: impl Fn(&mut Ui) -> Result + 'static,
) -> Result {
    let label = ui.s(key);
    sheet.row(ui, Row::new(&label), action)?;
    Ok(())
}

fn home_menu(ui: &mut Ui) -> Result {
    if ui.boolean("HOME_GUIDANCE_LONG_PRESS", false) {
        ui.set_boolean("HOME_GUIDANCE_LONG_PRESS", false)?;
        // The tip takes height from Home. Refit after the menu closes,
        // including Back or a repeat Home intent.
        ui.state.refresh_pending = true;
    }
    ui.sheet(|ui, sheet| {
        option(ui, sheet, "menu_widgets", |ui| ui.open_widgets())?;
        if let Some(time) = ui.focus_status()? {
            let focus = ui.s("focus_mode");
            sheet.row(ui, Row::new(&focus).summary(&time), |ui| {
                ui.focus_settings()
            })?;
        } else {
            option(ui, sheet, "quick_focus_25", |ui| ui.quick_focus())?;
        }
        option(ui, sheet, "settings", |ui| ui.open_settings())
    })
}

fn drawer(ui: &mut Ui) -> Result {
    open_drawer(ui, None)
}

pub(crate) fn open_drawer(ui: &mut Ui, key: Option<char>) -> Result {
    if ui.boolean("HOME_GUIDANCE_SWIPE", false) {
        ui.set_boolean("HOME_GUIDANCE_SWIPE", false)?;
    }
    ui.go_with_key(Page::Drawer, key)
}

pub(crate) fn has_shortcut(ui: &Ui, app: &crate::App) -> bool {
    Slot::all(ui).iter().any(|slot| {
        slot.folder.is_none()
            && slot.link.package == app.package
            && slot.link.user == app.user_string()
    })
}

pub(crate) fn locked(ui: &Ui) -> bool {
    ui.boolean("HOME_LAYOUT_LOCKED", false)
}

fn alignment(ui: &Ui) -> i32 {
    // Drop vertical bits so each container can set its own vertical alignment.
    ui.int("HOME_ALIGNMENT", START) & 0x0080_0007
}

pub(crate) fn shadow(ui: &mut Ui, view: &Obj) -> Result {
    if ui.state.eink {
        return Ok(());
    }
    let color = if ui.state.dark {
        0x90000000u32 as i32
    } else {
        0x66ffffff
    };
    ui.env.call_method(
        view,
        "setShadowLayer",
        "(FFFI)V",
        &[3f32.into(), 0f32.into(), 1f32.into(), color.into()],
    )?;
    Ok(())
}

fn shortcut<'j>(
    ui: &mut Ui<'_, 'j>,
    slot: usize,
    item: &Slot,
    sp: f32,
    end: &Obj,
) -> Result<Obj<'j>> {
    let empty = !item.occupied();
    let text = if empty {
        let label = ui.s(if locked(ui) {
            "home_layout_locked"
        } else {
            "menu_add_shortcut"
        });
        ui.title(&label, sp)?
    } else {
        ui.title(item.title(), sp)?
    };
    ui.set_id(&text, FIRST_SLOT + slot as i32 - 1)?;
    ui.gravity(&text, alignment(ui) | CENTER_VERTICAL)?;
    if empty {
        ui.color(&text, ui.state.muted)?;
    } else if ui.boolean("SHOW_ICONS", false)
        && let Some(app) = item.icon(&ui.state.apps, ui.state.user).cloned()
    {
        if ui.text_icon(&text, &app).is_ok() {
            ui.state.home.icons.reserved[slot - 1] = true;
        } else {
            ui.env.exception_clear()?;
        }
    }
    shadow(ui, &text)?;
    ui.touchable(&text)?;
    let padding = if ui.state.tablet { 14 } else { 12 };
    ui.pad(&text, 20, padding, 20, padding)?;
    ui.env
        .call_method(&text, "setMaxLines", "(I)V", &[2.into()])?;
    ui.env
        .call_method(&text, "setFocusable", "(Z)V", &[true.into()])?;
    ui.env.call_method(
        &text,
        "setEllipsize",
        "(Landroid/text/TextUtils$TruncateAt;)V",
        &[JValue::Object(end)],
    )?;
    input::attach(ui, &text, Some(slot))?;
    Ok(text)
}

// The fitter keeps the measured heights, even for rows hidden by overflow.
// App discovery can finish before Android has laid out any of the views.
#[derive(Default)]
struct IconLayout {
    width: i32,
    row: i32,
    heights: [i32; slots::MAX_SLOTS],
    reserved: [bool; slots::MAX_SLOTS],
}

impl IconLayout {
    fn reserve(&mut self, index: usize, measured: i32) -> bool {
        if measured.max(self.row) != self.heights[index] {
            return false;
        }
        self.reserved[index] = true;
        true
    }
}

pub(crate) fn refresh_icons(ui: &mut Ui) -> Result<bool> {
    // Cancel late batches before reusing a Home TextView with a new target.
    ui.prepare_icons()?;
    for (index, slot) in Slot::all(ui).iter().enumerate() {
        let reserved = ui.state.home.icons.reserved[index];
        let Some(app) = slot.icon(&ui.state.apps, ui.state.user).cloned() else {
            if reserved {
                // Removing an icon can unwrap a label.
                return Ok(false);
            }
            continue;
        };
        let view = ui.find(FIRST_SLOT + index as i32)?;
        if view.is_null() {
            return Ok(false);
        }
        ui.text_icon(&view, &app)?;
        // The placeholder and final drawable always take the same width.
        if !reserved {
            let height = measured_in(ui, &view, ui.state.home.icons.width)?;
            if !ui.state.home.icons.reserve(index, height) {
                return Ok(false);
            }
        }
    }
    Ok(true)
}

fn measured_height(ui: &mut Ui, child: &Obj) -> Result<i32> {
    measured_in(ui, child, ui.state.width)
}

fn measured_in(ui: &mut Ui, child: &Obj, column_width: i32) -> Result<i32> {
    // Let Android account for system font scaling, scripts and custom fonts.
    let width = 0x4000_0000 | column_width;
    ui.env
        .call_method(child, "measure", "(II)V", &[width.into(), 0.into()])?;
    let pixels = ui
        .env
        .call_method(child, "getMeasuredHeight", "()I", &[])?
        .i()?;
    Ok(pixels)
}

pub(crate) fn date_visible(ui: &Ui) -> bool {
    ui.state.home.labels.visible
}

/// Pixel heights are compared with the space Android actually laid out.
/// The header may wrap after weather, usage or translated date text arrives.
/// Each shortcut can take a second line. Measure only when building the view.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Space {
    rows: usize,
    row: i32,
    // Occupied shortcuts in display order, then the optional empty-slot hint.
    extra: [i32; slots::MAX_SLOTS],
    widgets: i32,
    min_widget: i32,
    bottom: i32,
    footer: i32,
    landscape: bool,
}

impl Space {
    fn available(self, viewport: i32, header: i32) -> i32 {
        viewport - header - self.footer - self.bottom
    }

    fn minimum(self) -> i32 {
        let shortcut = if self.rows == 0 {
            0
        } else {
            self.row + self.extra[0]
        };
        match (self.widgets > 0, self.landscape) {
            (false, _) => shortcut,
            (true, false) => shortcut + self.min_widget,
            (true, true) => shortcut.max(self.min_widget),
        }
    }

    fn resize_widget(&mut self, from_px: i32, to_px: i32) {
        self.widgets += to_px - from_px;
    }

    fn fitted(self, available: i32) -> Layout {
        let room = available.max(self.minimum());
        let reserve = if self.rows == 0 {
            0
        } else {
            self.row + self.extra[0]
        };
        let widget_height = if self.landscape {
            0
        } else {
            self.widgets.min((room - reserve).max(0))
        };
        let mut left = room - widget_height;
        let mut capacity = 0;
        for extra in &self.extra[..self.rows] {
            left -= self.row + extra;
            if left < 0 {
                break;
            }
            capacity += 1;
        }
        capacity += home_rules::fitting(left, self.row);
        Layout {
            capacity,
            widget_height,
        }
    }

    /// Whether the number of held notifications gets a line of its own. The
    /// fit never counts that line. It only takes what the shortcuts and
    /// widgets leave, held or not, so it cannot hide a shortcut.
    fn held_below(self, available: i32, line: i32) -> bool {
        let fit = self.fitted(available);
        let shown = (fit.capacity as usize).min(self.rows);
        let rows = shown as i32 * self.row + self.extra[..shown].iter().sum::<i32>();
        let used = if self.landscape {
            rows.max(self.widgets)
        } else {
            rows + fit.widget_height
        };
        line > 0 && used.max(self.minimum()) + line <= available
    }

    fn widget_room(self, available: i32) -> Option<i32> {
        (!self.landscape).then(|| {
            home_rules::widget_room(available - self.widgets, self.row, self.rows as i32)
                - self.extra[..self.rows].iter().sum::<i32>()
        })
    }

    /// Room for every Home widget together, including the gap that
    /// separates them from the shortcuts once there is at least one.
    fn widget_budget(self, available: i32, gap: i32) -> Option<i32> {
        let reserved = if self.widgets > 0 { gap } else { 0 };
        self.widget_room(available)
            .map(|room| room + self.widgets + reserved)
    }
}

/// One fitter per screen. Its callbacks and pending post are removed on
/// navigation with the other screen bindings.
pub(crate) struct Fitter {
    space: Cell<Space>,
    resizing: Cell<bool>,
    rows: [i32; slots::MAX_SLOTS],
    titles: Vec<String>,
    last: Cell<Option<i32>>,
    initial: i32,
    // Height of the line for held notifications, or 0 without one.
    held: i32,
    queued: Cell<bool>,
}

impl Fitter {
    fn queue(self: &Rc<Self>, ui: &mut Ui) -> Result {
        if self.queued.replace(true) {
            return Ok(());
        }
        let fitter = self.clone();
        ui.after(0, move |ui| {
            fitter.queued.set(false);
            fitter.measure(ui)
        })
    }

    fn measure(&self, ui: &mut Ui) -> Result {
        if ui.state.page != Page::Home {
            return Ok(());
        }
        let root = ui.find(ROOT)?;
        let content = ui.find(CONTENT)?;
        if root.is_null() || content.is_null() {
            return Ok(());
        }
        // ROOT is inside the parent's inset padding. The header is the first
        // child of the screen, also when a small window needs the outer scroll.
        let viewport = ui.env.call_method(&root, "getHeight", "()I", &[])?.i()?;
        if viewport <= 0 {
            return Ok(());
        }
        let space = self.space.get();
        if space.widgets > 0
            && let Err(error) = widgets::measure_width(ui)
        {
            crate::bridge::report(ui.env, "measure widget width", Some(&error));
        }
        let screen = ui.find(input::BACKGROUND)?;
        let header = ui
            .env
            .call_method(&screen, "getChildAt", "(I)Landroid/view/View;", &[0.into()])?
            .l()?;
        let header = ui.env.call_method(&header, "getBottom", "()I", &[])?.i()?;
        let available = space.available(viewport, header);
        let last = self.last.get();
        if last == Some(available) {
            return Ok(());
        }
        // A replaced Home tree can stay unfocused after closing the drawer.
        // Android can consume the first key (11) or every letter (16) before
        // onKeyDown. Wait for the new children to have bounds first.
        if last.is_none() && !ui.env.call_method(&root, "hasFocus", "()Z", &[])?.z()? {
            ui.env
                .call_method(&root, "restoreDefaultFocus", "()Z", &[])?;
        }
        let before = last.unwrap_or(self.initial);
        let minimum = space.minimum();
        if (before < minimum) != (available < minimum) {
            // Only a crossing of the one-row minimum changes the container.
            // Reparent the existing screen, keeping listeners and host views.
            wrap_screen(
                ui,
                &root,
                &content,
                (available < minimum).then_some(minimum + space.bottom),
            )?;
        }
        self.apply(ui, space.fitted(before), available, last.is_none())?;
        self.last.set(Some(available));
        ui.state.home.overlap = self.initial - available;
        if last.is_none() && space.widgets == 0 {
            widgets::sweep_once(ui)?;
        }
        Ok(())
    }

    /// Keep the host, its scroll viewport and the shortcut rows in one Android
    /// layout pass. Use the actual pixel delta so fractional densities and
    /// repeated drags of different widgets never accumulate rounding errors.
    pub(crate) fn resize_widget(
        &self,
        ui: &mut Ui,
        frame: &Obj,
        from: i32,
        to: i32,
        finished: bool,
    ) -> Result {
        let available = self.last.get().unwrap_or(self.initial);
        let mut space = self.space.get();
        let old = space.fitted(available);
        if from != to {
            let pixels = ui.dp(to);
            set_height(ui, frame, pixels, None)?;
            space.resize_widget(ui.dp(from), pixels);
            self.space.set(space);
        }
        // Keep the handle unobscured. Announce only the final set of hidden
        // shortcuts, even if the drag crosses several row boundaries.
        let was_resizing = self.resizing.replace(!finished);
        if !was_resizing && !finished && !ui.state.home.hidden.is_empty() {
            let notice = ui.find(NOTICE)?;
            if !notice.is_null() {
                ui.env
                    .call_method(&notice, "setVisibility", "(I)V", &[8.into()])?;
            }
        }
        self.apply(ui, old, available, finished)
    }

    fn apply(&self, ui: &mut Ui, old: Layout, available: i32, announce: bool) -> Result {
        let space = self.space.get();
        let new = space.fitted(available);
        if self.held > 0 {
            clock::place_held(ui, space.held_below(available, self.held))?;
        }
        if old.widget_height != new.widget_height {
            let widget = ui.find(WIDGETS)?;
            set_height(ui, &widget, new.widget_height, None)?;
        }
        if old.capacity != new.capacity {
            let mut rows = self.rows;
            let mut previous = self.rows;
            home_rules::fit_slots(&mut rows, new.capacity);
            home_rules::fit_slots(&mut previous, old.capacity);
            for (i, (&row, was)) in rows.iter().zip(previous).enumerate() {
                if row != was {
                    let view = ui.find(FIRST_SLOT + i as i32)?;
                    let visibility = if row == 2 { 8 } else { 0 };
                    ui.env
                        .call_method(&view, "setVisibility", "(I)V", &[visibility.into()])?;
                }
            }
        }
        if !self.resizing.get() && (announce || old.capacity != new.capacity) {
            let mut rows = self.rows;
            let hidden = fit(&mut rows, new.capacity, |i| self.titles[i].clone());
            overflow_notice(ui, new.capacity, hidden)?;
        }
        ui.state.home.capacity = Some(new.capacity.clamp(1, 8));
        ui.state.home.widget_room = space.widget_room(available);
        ui.state.home.widget_budget = space
            .widget_budget(available, ui.dp(8))
            .map(|budget| (ui.state.width, ui.state.height, budget));
        Ok(())
    }
}

pub(crate) fn set_height(ui: &mut Ui, child: &Obj, pixels: i32, weight: Option<f32>) -> Result {
    let params = ui
        .env
        .call_method(
            child,
            "getLayoutParams",
            "()Landroid/view/ViewGroup$LayoutParams;",
            &[],
        )?
        .l()?;
    ui.env.set_field(&params, "height", "I", pixels.into())?;
    if let Some(weight) = weight {
        ui.env.set_field(&params, "weight", "F", weight.into())?;
    }
    ui.env
        .call_method(
            child,
            "setLayoutParams",
            "(Landroid/view/ViewGroup$LayoutParams;)V",
            &[(&params).into()],
        )?
        .v()
}

fn detach(ui: &mut Ui, parent: &Obj, child: &Obj) -> Result {
    ui.env
        .call_method(
            parent,
            "removeView",
            "(Landroid/view/View;)V",
            &[child.into()],
        )?
        .v()
}

fn wrap_screen(ui: &mut Ui, root: &Obj, content: &Obj, fixed: Option<i32>) -> Result {
    let screen = ui.find(input::BACKGROUND)?;
    let next = if let Some(height) = fixed {
        detach(ui, root, &screen)?;
        set_height(ui, content, height, Some(0.))?;
        let scroll = ui.scroll(&screen)?;
        ui.set_id(&scroll, SCROLL)?;
        ui.env
            .call_method(&scroll, "setFillViewport", "(Z)V", &[true.into()])?;
        scroll
    } else {
        let scroll = ui.find(SCROLL)?;
        detach(ui, &scroll, &screen)?;
        detach(ui, root, &scroll)?;
        set_height(ui, content, 0, Some(1.))?;
        screen
    };
    let params = ui.env.new_object(
        "android/widget/FrameLayout$LayoutParams",
        "(II)V",
        &[MATCH.into(), MATCH.into()],
    )?;
    ui.env
        .call_method(
            root,
            "addView",
            "(Landroid/view/View;ILandroid/view/ViewGroup$LayoutParams;)V",
            &[(&next).into(), 0.into(), (&params).into()],
        )?
        .v()
}

#[derive(Debug)]
struct Layout {
    capacity: i32,
    widget_height: i32,
}

/// Keep occupied shortcuts ahead of the empty-slot hint. A change in the
/// available space never rewrites the saved slots or their ordering.
fn fit<const N: usize>(
    rows: &mut [i32; N],
    capacity: i32,
    title: impl Fn(usize) -> String,
) -> Vec<String> {
    let old = *rows;
    home_rules::fit_slots(rows, capacity);
    old.iter()
        .zip(rows)
        .enumerate()
        .filter_map(|(i, (&before, after))| {
            if before != 0 || *after != 2 {
                return None;
            }
            let name = title(i);
            (!name.trim().is_empty()).then_some(name)
        })
        .collect()
}

fn overflow_notice(ui: &mut Ui, capacity: i32, hidden: Vec<String>) -> Result {
    if hidden.is_empty() && ui.state.home.hidden.is_empty() {
        return Ok(());
    }
    let now = crate::now_ms();
    let root = ui.find(ROOT)?;
    let previous = ui.find(NOTICE)?;
    if !previous.is_null() {
        detach(ui, &root, &previous)?;
    }
    if ui.state.home.hidden != hidden {
        ui.state.home.hidden = hidden;
        let manager = ui.service("accessibility")?;
        let delay = ui
            .env
            .call_method(
                &manager,
                "getRecommendedTimeoutMillis",
                "(II)I",
                &[5000.into(), 2.into()],
            )?
            .i()?;
        ui.state.home.notice_until = now + i64::from(delay);
    }
    let remaining = ui.state.home.notice_until - now;
    if ui.state.home.hidden.is_empty() || remaining <= 0 {
        return Ok(());
    }
    let names = crate::calm::bidi(ui, &ui.state.home.hidden.join(", "))?;
    let count = crate::calm::number(ui, i64::from(capacity));
    let message = ui
        .s("home_apps_hidden")
        .replace("%1$d", &count)
        .replace("%2$s", &names);
    let view = ui.text(&message, 16.)?;
    ui.set_id(&view, NOTICE)?;
    ui.color(&view, ui.state.surface)?;
    ui.background(&view, ui.state.fg)?;
    ui.pad(&view, 16, 12, 16, 12)?;
    ui.env
        .call_method(&view, "setMaxLines", "(I)V", &[4.into()])?;
    ui.env
        .call_method(&view, "setAccessibilityLiveRegion", "(I)V", &[1.into()])?;
    let params = ui.env.new_object(
        "android/widget/FrameLayout$LayoutParams",
        "(III)V",
        // At the top it covers the clock for a moment, not the shortcuts that fit.
        &[MATCH.into(), WRAP.into(), 49.into()],
    )?;
    let gap = ui.dp(8);
    ui.env.call_method(
        &params,
        "setMargins",
        "(IIII)V",
        &[gap.into(), gap.into(), gap.into(), gap.into()],
    )?;
    ui.env.call_method(
        root,
        "addView",
        "(Landroid/view/View;Landroid/view/ViewGroup$LayoutParams;)V",
        &[(&view).into(), (&params).into()],
    )?;
    let view = ui.env.new_global_ref(view)?;
    ui.after(remaining, move |ui| {
        ui.env
            .call_method(&view, "setVisibility", "(I)V", &[8.into()])?
            .v()
    })
}

pub(crate) fn start(ui: &mut Ui) -> Result {
    torch::start(ui)?;
    accessibility::monitor(ui, true)
}

pub(crate) fn stop(ui: &mut Ui) -> Result {
    trail::clear(ui)?;
    input::clear_slide(ui)?;
    ui.state.home.touch.reset();
    torch::stop(ui)?;
    accessibility::monitor(ui, false)
}

fn prompt<'j>(ui: &mut Ui<'_, 'j>) -> Result<Option<Obj<'j>>> {
    if let Some((number, before)) = ui.state.home.undo.clone() {
        let removed = if before.folder.is_some() {
            ui.s("app_menu_folder_removed")
        } else {
            ui.s("app_menu_removed").replace("%1$s", before.title())
        };
        let label = format!("{removed}  ·  {}", ui.s("app_menu_undo"));
        ui.after(6000, move |ui| {
            if ui
                .state
                .home
                .undo
                .as_ref()
                .is_some_and(|(id, _)| *id == number)
            {
                ui.state.home.undo = None;
                if ui.state.dialogs.is_empty() {
                    ui.refresh()?;
                } else {
                    ui.state.refresh_pending = true;
                }
            }
            Ok(())
        })?;
        let text = ui.text(&label, 17.)?;
        ui.gravity(&text, CENTER)?;
        ui.on_click(&text, move |ui| edit::undo(ui, number))?;
        return Ok(Some(text));
    }
    if accessibility::enabled(ui) {
        let title = ui.s("a11y_all_apps");
        let view = ui.title(&title, 21.)?;
        ui.gravity(&view, CENTER)?;
        ui.on_click(&view, drawer)?;
        ui.on_long(&view, home_menu)?;
        return Ok(Some(view));
    }
    let mut hints = Vec::new();
    if ui.boolean("HOME_GUIDANCE_SWIPE", false) {
        // Android takes a swipe that starts on its gesture bar, right below
        // this tip, so the words say to start higher.
        hints.push(ui.s("home_guidance_swipe"));
    }
    if hints.is_empty() && ui.boolean("HOME_GUIDANCE_LONG_PRESS", false) {
        hints.push(ui.s("home_guidance_long_press"));
    }
    if hints.is_empty() {
        return Ok(None);
    }
    let text = ui.text(&hints.join("\n"), 15.)?;
    ui.gravity(&text, CENTER)?;
    ui.color(&text, ui.state.muted)?;
    shadow(ui, &text)?;
    ui.on_click(&text, drawer)?;
    ui.on_long(&text, home_menu)?;
    Ok(Some(text))
}

fn shortcut_rows(slots: &[Slot], locked: bool) -> [i32; slots::MAX_SLOTS] {
    // Keep unused positions hidden. Letting them participate in render_slots
    // would add an empty-slot hint beyond the user's chosen shortcut count.
    let mut rows = [2; slots::MAX_SLOTS];
    for (row, slot) in rows.iter_mut().zip(slots) {
        *row = i32::from(slot.occupied());
    }
    home_rules::render_slots(&mut rows[..slots.len()], locked);
    rows
}

pub(crate) fn render(ui: &mut Ui) -> Result {
    ui.state.wallpaper_dark = ui.wallpaper_tone();
    ui.on_wallpaper(draw)
}

/// Redraws only when a new wallpaper needs the other text colour.
pub(crate) fn wallpaper_changed(ui: &mut Ui, colors: &Obj, which: i32) -> Result {
    const HOME: i32 = 1;
    // Null only means that Android does not know the new colours yet.
    if which & HOME == 0
        || colors.is_null()
        || !ui.state.resumed
        || ui.state.page != Page::Home
        || ui.color_tone(colors)? == ui.state.wallpaper_dark
    {
        return Ok(());
    }
    if ui.state.dialogs.is_empty() {
        return ui.refresh();
    }
    ui.state.refresh_pending = true;
    Ok(())
}

fn draw(ui: &mut Ui) -> Result {
    ui.state.home.touch.reset();
    input::configure(ui)?;
    // Returning from Settings does not start a new Activity. Reconcile
    // torch tracking before a gesture can toggle an already lit flashlight.
    if ui.state.started {
        torch::start(ui)?;
    }
    let root = ui.view("android/widget/FrameLayout")?;
    ui.set_id(&root, ROOT)?;
    // Touch mode needs a focus target when the editor disappears. Prefer
    // real controls for keyboard navigation and keep the fallback itself out
    // of accessibility traversal without hiding any of its children.
    const FOCUS_AFTER_DESCENDANTS: i32 = 0x40000;
    const IMPORTANT_FOR_ACCESSIBILITY_NO: i32 = 2;
    ui.env.call_method(
        &root,
        "setDescendantFocusability",
        "(I)V",
        &[FOCUS_AFTER_DESCENDANTS.into()],
    )?;
    ui.env.call_method(
        &root,
        "setImportantForAccessibility",
        "(I)V",
        &[IMPORTANT_FOR_ACCESSIBILITY_NO.into()],
    )?;
    ui.env
        .call_method(&root, "setFocusableInTouchMode", "(Z)V", &[true.into()])?;
    let screen = ui.column()?;
    // Only the line for held notifications is narrower than the screen.
    ui.gravity(&screen, alignment(ui))?;
    input::attach(ui, &screen, None)?;
    let (clock_height, held) = clock::render(ui, &screen)?;
    let held_height = match &held {
        Some(line) => measured_height(ui, line)?,
        None => 0,
    };
    let footer = prompt(ui)?;
    let footer_height = match &footer {
        Some(view) => (measured_height(ui, view)? + ui.dp(12)).max(ui.dp(48)),
        None => 0,
    };
    let widget_height = widgets::height_px(ui);
    let landscape = ui.state.width > ui.state.height;
    let wide = landscape && widget_height > 0;
    let content = ui.row()?;
    ui.set_id(&content, CONTENT)?;
    let column = ui.column()?;
    let vertical = if ui.boolean("HOME_BOTTOM_ALIGNMENT", false) {
        BOTTOM
    } else {
        CENTER_VERTICAL
    };
    ui.gravity(&column, vertical | alignment(ui))?;
    ui.pad(&column, 0, 0, 0, 16)?;
    ui.weight(&content, &column, 0, MATCH, 1.)?;

    let slots = Slot::all(ui);
    let rows = shortcut_rows(&slots, locked(ui));
    let visible = rows.iter().filter(|&&row| row != 2).count();
    let sp = if ui.state.tablet { 32. } else { 28. };
    let padding = if ui.state.tablet { 14 } else { 12 };
    let width = if wide {
        ui.state.width / 2
    } else {
        ui.state.width
    };
    let sample = ui.title("Ag", sp)?;
    let row_height = (measured_in(ui, &sample, width)? + 2 * ui.dp(padding)).max(ui.dp(48));
    ui.state.home.icons = IconLayout {
        width,
        row: row_height,
        ..Default::default()
    };
    let mut shortcuts = Vec::with_capacity(visible);
    let mut extra = [0; slots::MAX_SLOTS];
    let mut filled = 0;
    let mut end = Obj::null();
    for (index, &kind) in rows.iter().enumerate() {
        if kind == 2 {
            continue;
        }
        if end.is_null() {
            end = ui
                .env
                .get_static_field(
                    "android/text/TextUtils$TruncateAt",
                    "END",
                    "Landroid/text/TextUtils$TruncateAt;",
                )?
                .l()?;
        }
        let view = shortcut(ui, index + 1, &slots[index], sp, &end)?;
        let height = measured_in(ui, &view, width)?.max(row_height);
        ui.state.home.icons.heights[index] = height;
        let rank = if kind == 0 {
            filled += 1;
            filled - 1
        } else {
            visible - 1
        };
        extra[rank] = height - row_height;
        shortcuts.push((index, view, height));
    }
    let gap = if !wide && widget_height > 0 {
        ui.dp(8)
    } else {
        0
    };
    let space = Space {
        rows: visible,
        row: row_height,
        extra,
        widgets: widget_height,
        min_widget: ui.dp(96),
        bottom: ui.dp(16) + gap,
        footer: footer_height,
        landscape,
    };
    // This first estimate only seeds visibility. The final fit and any
    // hidden-shortcut notice wait for the real viewport and header.
    let initial = space
        .available(ui.state.height, clock_height)
        .max(space.minimum());
    let layout = space.fitted(initial);
    ui.state.home.capacity = Some(layout.capacity.clamp(1, 8));
    ui.state.home.widget_room = None;
    if let Some(line) = &held {
        let below = space.held_below(initial - ui.state.home.overlap, held_height);
        clock::add_held(ui, &screen, line, WRAP, below)?;
    }
    ui.weight(&screen, &content, MATCH, 0, 1.)?;
    let mut fitted = rows;
    home_rules::fit_slots(&mut fitted, layout.capacity);
    let above = ui.int("WIDGET_PLACEMENT", 0) == 0;
    let fitter = Rc::new(Fitter {
        space: Cell::new(space),
        resizing: Cell::new(false),
        rows,
        titles: slots
            .into_iter()
            .map(|slot| slot.folder.map_or(slot.link.name, |folder| folder.name))
            .collect(),
        last: Cell::new(None),
        initial,
        held: held_height,
        queued: Cell::new(false),
    });
    let widgets = if widget_height > 0 {
        let widget = widgets::render(ui, Some(&fitter))?;
        ui.set_id(&widget, WIDGETS)?;
        Some(widget)
    } else {
        None
    };
    if let Some(widget) = &widgets {
        if wide {
            // A ScrollView claims every touch inside its bounds. Wrapping
            // leaves the space below the widgets to the Home gestures, and
            // the row still caps the height so tall widgets scroll.
            ui.weight(&content, widget, 0, WRAP, 1.)?;
        } else if above {
            ui.add(&column, widget, MATCH, layout.widget_height)?;
            let spacer = ui.view("android/view/View")?;
            ui.add(&column, &spacer, MATCH, gap)?;
        }
    }
    for (index, view, height) in shortcuts {
        if fitted[index] == 2 {
            ui.env
                .call_method(&view, "setVisibility", "(I)V", &[8.into()])?;
        }
        // Only the label takes taps, so double tap still works beside it.
        ui.add(&column, &view, WRAP, height)?;
    }
    if !wide
        && !above
        && let Some(widget) = &widgets
    {
        let spacer = ui.view("android/view/View")?;
        ui.add(&column, &spacer, MATCH, gap)?;
        ui.add(&column, widget, MATCH, layout.widget_height)?;
    }
    if let Some(footer) = &footer {
        input::pass_swipes(ui, footer)?;
        ui.add(&screen, footer, MATCH, footer_height)?;
    }
    ui.add(&root, &screen, MATCH, MATCH)?;
    if ui.state.home.touch.letters_enabled {
        let overlay = ui.view("android/widget/ImageView")?;
        ui.set_id(&overlay, OVERLAY)?;
        ui.env.call_method(
            &overlay,
            "setImportantForAccessibility",
            "(I)V",
            &[2.into()],
        )?;
        ui.add(&root, &overlay, MATCH, MATCH)?;
    }
    for view in [&root, &content] {
        let fitter = fitter.clone();
        ui.on_layout(view, move |ui| fitter.queue(ui))?;
    }
    ui.show(&root)?;
    ui.state.home.clock_scheduled = false;
    // onCreate is followed by onResume before the first frame. Avoid
    // starting two usage queries and formatting the same day twice.
    if ui.state.resumed {
        refresh_clock(ui)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn late_icons_keep_the_fit_only_when_the_same_shortcut_height_is_preserved() {
        let mut layout = IconLayout {
            row: 72,
            heights: [72, 0, 72, 110, 0, 0, 0, 0],
            ..Default::default()
        };
        assert!(layout.reserve(0, 68)); // The minimum row height still wins.
        assert!(!layout.reserve(1, 72)); // No view was built for this slot.
        assert!(!layout.reserve(2, 110)); // The icon wrapped the label.
        assert!(layout.reserve(3, 110)); // Already wrapped, even if hidden.
        assert_eq!(
            layout.reserved,
            [true, false, false, true, false, false, false, false]
        );
    }

    fn column() -> Space {
        Space {
            rows: 4,
            row: 71,
            extra: [0; slots::MAX_SLOTS],
            widgets: 133,
            min_widget: 96,
            bottom: 12,
            footer: 56,
            landscape: false,
        }
    }

    #[test]
    fn use_pixel_boundaries_after_insets_and_a_wrapped_clock() {
        let space = column();
        let available = space.available(665, 180);
        assert_eq!(available, 4 * 71 + 133);
        assert_eq!(space.fitted(available).capacity, 4);
        assert_eq!(space.widget_room(available), Some(0));
        for smaller in [space.available(664, 180), space.available(665, 181)] {
            assert_eq!(space.fitted(smaller).capacity, 3);
            assert_eq!(space.widget_room(smaller), Some(-1));
        }
        let taller = space.available(734, 180);
        assert_eq!(space.fitted(taller).capacity, 4);
        assert_eq!(space.widget_room(taller), Some(69));
    }

    #[test]
    fn the_held_line_never_costs_a_shortcut_or_widget_space() {
        let line = 38;
        let space = column();
        let full = 4 * 71 + 133;
        for available in [167, full, full + line - 1] {
            assert!(!space.held_below(available, line));
        }
        assert!(space.held_below(full + line, line));
        assert!(!space.held_below(2 * full, 0));
        let mut wrapped = space;
        wrapped.extra[2] = 31;
        for space in [
            space,
            wrapped,
            Space {
                widgets: 0,
                ..space
            },
            // The one-row minimum reserves more than a small widget needs.
            Space {
                widgets: 50,
                ..space
            },
            Space { rows: 0, ..space },
            Space {
                landscape: true,
                ..space
            },
            Space {
                widgets: 900,
                landscape: true,
                ..space
            },
        ] {
            for available in -50..1200 {
                if !space.held_below(available, line) {
                    continue;
                }
                // What shows on the whole height still shows above the line.
                assert!(available - line >= space.minimum());
                let [whole, rest] = [available, available - line].map(|px| space.fitted(px));
                let rows = space.rows as i32;
                assert_eq!(whole.capacity.min(rows), rest.capacity.min(rows));
                assert_eq!(whole.widget_height, rest.widget_height);
                assert!(!space.landscape || space.widgets <= available - line);
            }
        }
    }

    #[test]
    fn moving_a_widget_home_needs_the_room_adding_one_needs() {
        let available = 665 - 180 - 56 - 12;
        for widgets in [0, 133] {
            let space = Space {
                widgets,
                ..column()
            };
            let room = space.widget_room(available).unwrap();
            let budget = space.widget_budget(available, 8);
            // The add path reserves the gap only for the first widget.
            let first = if widgets == 0 { 8 } else { 0 };
            for height in [room - first, room - first + 1] {
                assert_eq!(
                    home_rules::widget_moves_home(budget, widgets, height, 8),
                    home_rules::widget_fits(0, Some(room), height + first),
                );
            }
        }
        let wide = Space {
            landscape: true,
            ..column()
        };
        assert_eq!(wide.widget_budget(available, 8), None);
    }

    #[test]
    fn dragging_one_widget_previews_the_same_fit_as_reopening_home() {
        // Analog and digital clocks at 420 dpi, five occupied app slots.
        let mut space = Space {
            rows: 5,
            row: 162,
            widgets: 210 + 352,
            ..column()
        };
        let mut previous = 210;
        for (height, visible) in [(415, 5), (622, 3), (415, 5), (210, 5)] {
            space.resize_widget(previous, height);
            previous = height;
            let fit = space.fitted(1609);
            assert_eq!(fit.widget_height, height + 352);
            assert_eq!(fit.capacity.min(5), visible);
            assert_eq!(space.widget_room(1609), Some(1609 - height - 352 - 5 * 162));
        }
        assert_eq!(space.widgets, 562);
        space.landscape = true;
        space.resize_widget(210, 622);
        let fit = space.fitted(810);
        assert_eq!((fit.widget_height, fit.capacity), (0, 5));
    }

    #[test]
    fn tiny_windows_and_landscape_keep_the_correct_columns_reachable() {
        let space = column();
        assert_eq!(space.minimum(), 167);
        let tiny = space.fitted(-50);
        assert_eq!((tiny.capacity, tiny.widget_height), (1, 96));
        let wide = Space {
            landscape: true,
            ..space
        };
        assert_eq!(wide.minimum(), 96);
        assert_eq!(wide.widget_room(284), None);
        let layout = wide.fitted(284);
        assert_eq!((layout.capacity, layout.widget_height), (4, 0));
        let empty = Space { rows: 0, ..space };
        assert_eq!(empty.minimum(), 96);
        assert_eq!(empty.fitted(97).widget_height, 97);
    }

    #[test]
    fn preserve_one_row_beside_a_large_scrollable_widget_stack() {
        let layout = |room, rows, row, widgets| {
            Space {
                rows,
                row,
                widgets,
                min_widget: 0,
                ..column()
            }
            .fitted(room)
        };
        let result = layout(300, 8, 50, 900);
        assert_eq!((result.widget_height, result.capacity), (250, 1));
        assert_eq!(layout(480, 8, 60, 0).capacity, 8);
        assert_eq!(layout(80, 8, 64, 250).capacity, 1);
        assert_eq!(layout(300, 0, 50, 200).capacity, 2);
    }

    #[test]
    fn charge_second_lines_to_the_row_that_uses_them_before_a_hint() {
        let mut space = column();
        space.extra[1] = 31;
        space.extra[3] = 17;
        let all = 4 * space.row + space.widgets + 48;
        assert_eq!(space.widget_room(all), Some(0));
        assert_eq!(space.fitted(all).capacity, 4);
        assert_eq!(space.fitted(all - 1).capacity, 3);
        assert_eq!(space.fitted(all - space.row - 18).capacity, 2);
        space.extra[0] = 32;
        assert_eq!(space.minimum(), space.min_widget + 103);
        assert_eq!(space.fitted(10).capacity, 1);
    }

    #[test]
    fn unused_positions_never_create_a_hint_or_overflow_notice() {
        assert_eq!(shortcut_rows(&[], false), [2; slots::MAX_SLOTS]);
        let mut app = Slot::default();
        app.link.name = "Books".into();
        let slots = [app, Slot::default(), Slot::default()];
        assert_eq!(shortcut_rows(&slots[..1], false), [0, 2, 2, 2, 2, 2, 2, 2]);
        assert_eq!(shortcut_rows(&slots, true), [0, 2, 2, 2, 2, 2, 2, 2]);
        let mut rows = shortcut_rows(&slots, false);
        assert_eq!(rows, [0, 1, 2, 2, 2, 2, 2, 2]);
        assert!(fit(&mut rows, 1, |i| slots[i].title().to_owned()).is_empty());
        assert_eq!(rows, [0, 2, 2, 2, 2, 2, 2, 2]);
    }

    #[test]
    fn only_occupied_slots_hidden_by_the_fit_are_announced() {
        let mut rows = [1, 0, 1, 0, 1];
        home_rules::render_slots(&mut rows, false);
        let hidden = fit(&mut rows, 2, |i| format!("App {i}"));
        assert_eq!(rows, [0, 2, 0, 2, 2]);
        assert_eq!(hidden, ["App 4"]);
        let mut rows = [1, 0, 1, 0, 1];
        home_rules::render_slots(&mut rows, false);
        assert!(fit(&mut rows, 3, |_| String::new()).is_empty());
        assert_eq!(rows, [0, 2, 0, 2, 0]);
    }
}
