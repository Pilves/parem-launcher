//! A second destination for widgets, with a single scroll range including the
//! Add button so it stays reachable at large text sizes.
use super::{Pending, Store, Surface, pick, render};
use crate::{Obj, Result, Touch, Ui, WRAP, home, policy};
use std::cell::Cell;

const COLUMN: i32 = 3070;

pub(super) fn header(ui: &mut Ui, column: &Obj, count: usize) -> Result<usize> {
    let width = (ui.state.width as f32 / ui.state.density) as i32;
    let columns = crate::home_rules::widget_columns(width, count);
    let side = ((width - 640 * columns as i32) / 2).max(16);
    ui.set_id(column, COLUMN)?;
    // A full page still ends in background to hold for the page menu.
    ui.pad(column, side, 24, side, if count == 0 { 16 } else { 96 })?;
    let title = ui.s("widget_space");
    let name = ui.js(&title)?;
    ui.env.call_method(
        column,
        "setAccessibilityPaneTitle",
        "(Ljava/lang/CharSequence;)V",
        &[(&name).into()],
    )?;
    // Bottom when empty; footer buttons are as wide as their text.
    ui.gravity(column, if count == 0 { 81 } else { 1 })?;
    Ok(columns)
}

/// Add widget stays under the last widget because nothing else on the page
/// says how to add one. At six, Home included, a line says why it is gone.
/// Move from Home shows only on an empty page; after that it is in the menu a
/// hold on the background opens.
pub(super) fn footer(ui: &mut Ui, column: &Obj, count: usize) -> Result {
    let store = Store::read(ui);
    let full = !crate::home_rules::widget_fits(store.ids.len() as i32, None, 0);
    let pending = Pending::read(ui).is_some();
    // Listing Home's widgets by name keeps each one reachable even when an
    // overfull Home clips it.
    if count == 0 && !pending && !store.visible(Surface::Home).is_empty() {
        let label = ui.s("menu_move_from_home");
        let button = ui.button(&label, 18.)?;
        ui.color(&button, ui.state.accent)?;
        ui.pad(&button, 8, 14, 8, 14)?;
        ui.on_click(&button, |ui| ui.sheet(from_home))?;
        pass_swipes(ui, &button)?;
        ui.add(column, &button, WRAP, WRAP)?;
    }
    if full && !pending {
        let label = ui.s("max_widgets_reached");
        let note = ui.text(&label, 14.)?;
        ui.color(&note, ui.state.muted)?;
        ui.gravity(&note, 17)?;
        ui.pad(&note, 8, 14, 8, 14)?;
        return ui.add(column, &note, WRAP, WRAP);
    }
    let label = ui.s(if pending {
        "widget_setup_in_progress"
    } else {
        "add_widget"
    });
    let button = ui.button(&label, 18.)?;
    ui.color(&button, ui.state.accent)?;
    ui.pad(&button, 8, 14, 8, 14)?;
    ui.on_click(&button, pick)?;
    pass_swipes(ui, &button)?;
    ui.add(column, &button, WRAP, WRAP)
}

/// A hold on the page background opens the page's own menu; a hold on a
/// widget opens that widget's options instead.
fn hold(ui: &mut Ui) -> Result {
    let store = Store::read(ui);
    let free = Pending::read(ui).is_none();
    let add = free && crate::home_rules::widget_fits(store.ids.len() as i32, None, 0);
    let from = free && !store.visible(Surface::Home).is_empty();
    let resize = !store.visible(Surface::Space).is_empty();
    let page = ui.find(home::WIDGETS)?;
    if !page.is_null() {
        ui.env
            .call_method(&page, "performHapticFeedback", "(I)Z", &[0.into()])?;
    }
    ui.sheet(move |ui, sheet| {
        if add {
            home::option(ui, sheet, "add_widget", pick)?;
        }
        if from {
            let label = ui.s("menu_move_from_home");
            sheet.row(ui, crate::sheet::Row::new(&label).keep_open(), |ui| {
                ui.submenu(from_home)
            })?;
        }
        if resize {
            home::option(ui, sheet, "widget_edit_mode", super::edit::start_editing)?;
        }
        // Keeps the menu useful at capacity, when it has nothing to add.
        home::option(ui, sheet, "settings", |ui| ui.open_settings())
    })
}

/// Rows that move one of Home's widgets to this page.
fn from_home<'j>(ui: &mut Ui<'_, 'j>, sheet: &mut crate::sheet::Sheet<'j>) -> Result {
    for (index, id) in Store::read(ui)
        .visible(Surface::Home)
        .into_iter()
        .enumerate()
    {
        let name = widget_name(ui, id, index);
        sheet.row(ui, crate::sheet::Row::new(&name), move |ui| {
            super::views::transfer(ui, id, Surface::Space)
        })?;
    }
    Ok(())
}

/// A drag that starts on a footer button moves the page like the background
/// does. Only a tap that stays within the touch slop activates the button.
fn pass_swipes(ui: &mut Ui, button: &Obj) -> Result {
    let origin = Cell::new((0f32, 0f32));
    let dragged = Cell::new(false);
    ui.on_touch(button, move |ui, event| {
        let (action, raw_x, raw_y) = (event.action, event.raw_x, event.raw_y);
        swipe(ui, event)?;
        ui.state.widgets.swipe.held = None;
        match action {
            0 => {
                origin.set((raw_x, raw_y));
                dragged.set(false);
            }
            2 if !dragged.get() => {
                let (x, y) = origin.get();
                let (dx, dy) = (raw_x - x, raw_y - y);
                let slop = ui.state.widgets.swipe.slop;
                if dx * dx + dy * dy > slop * slop {
                    dragged.set(true);
                    // Cancel through onTouchEvent, not dispatch, so this
                    // listener does not reset the swipe it is feeding.
                    let cancel = ui
                        .env
                        .call_static_method(
                            "android/view/MotionEvent",
                            "obtain",
                            "(Landroid/view/MotionEvent;)Landroid/view/MotionEvent;",
                            &[(&ui.motion).into()],
                        )?
                        .l()?;
                    ui.env
                        .call_method(&cancel, "setAction", "(I)V", &[3.into()])?;
                    ui.env.call_method(
                        &ui.motion_view,
                        "onTouchEvent",
                        "(Landroid/view/MotionEvent;)Z",
                        &[(&cancel).into()],
                    )?;
                    ui.env.call_method(cancel, "recycle", "()V", &[])?;
                    if dx.abs() > dy.abs() {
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
                }
            }
            _ => {}
        }
        Ok(dragged.get())
    })
}

pub(super) fn widget_name(ui: &mut Ui, id: i32, index: usize) -> String {
    let label: Result<String> = (|| {
        let info = super::info(ui, id)?;
        if info.is_null() {
            return Ok(String::new());
        }
        let user = super::profile(ui.env, &info)?;
        let Some(profile) = super::views::profile_id(&crate::bridge::to_string(ui.env, &user)?)
        else {
            return Ok(String::new());
        };
        if !super::views::allowed_profile(
            profile,
            ui.state.user,
            &ui.state.profiles,
            &ui.state.private_users,
        ) {
            return Ok(String::new());
        }
        let pm = ui
            .env
            .call_method(
                ui.activity,
                "getPackageManager",
                "()Landroid/content/pm/PackageManager;",
                &[],
            )?
            .l()?;
        let text = ui
            .env
            .call_method(
                info,
                "loadLabel",
                "(Landroid/content/pm/PackageManager;)Ljava/lang/String;",
                &[(&pm).into()],
            )?
            .l()?;
        ui.str(&text)
    })();
    match label {
        Ok(name) if !name.trim().is_empty() => return format!("{} · {name}", index + 1),
        Err(_) => {
            let _ = ui.env.exception_clear();
        }
        _ => {}
    }
    ui.s("menu_numbered_widget")
        .replace("%1$d", &(index + 1).to_string())
}

pub(crate) fn scroll_position(ui: &mut Ui) -> Result<i32> {
    // Home uses the same widget scroll ID, but has its own viewport.
    if ui.find(COLUMN)?.is_null() {
        return Ok(0);
    }
    let scroll = ui.find(home::WIDGETS)?;
    ui.env.call_method(scroll, "getScrollY", "()I", &[])?.i()
}

#[derive(Default)]
pub(crate) struct Swipe {
    start: Option<(f32, f32)>,
    motion: Option<bool>,
    slop: f32,
    timeout: i64,
    /// Down time of a press still inside the slop, for the background hold.
    held: Option<i64>,
}

pub(super) fn swipe(ui: &mut Ui, event: Touch) -> Result {
    let Swipe {
        start,
        motion,
        slop,
        timeout,
        ..
    } = ui.state.widgets.swipe;
    if event.action != 2 {
        ui.state.widgets.swipe.motion = None;
        ui.follow_page(home::WIDGETS, motion, 0.)?;
    }
    match event.action {
        0 => {
            ui.state.widgets.swipe.start = Some((event.raw_x, event.raw_y));
            let stamp = event.time;
            ui.state.widgets.swipe.held = Some(stamp);
            ui.after(timeout, move |ui| {
                if ui.state.widgets.swipe.held != Some(stamp)
                    || ui.state.page != crate::Page::Widgets
                    || !ui.state.resumed
                    || !ui.state.dialogs.is_empty()
                {
                    return Ok(());
                }
                ui.state.widgets.swipe.held = None;
                hold(ui)
            })?;
        }
        1 => {
            ui.state.widgets.swipe.start = None;
            let tap = ui.state.widgets.swipe.held.take().is_some();
            let distance = (3. * slop).max(ui.dp(48) as f32);
            if let Some((x, y)) = start
                && matches!(
                    policy::swipe(
                        event.raw_x - x,
                        event.raw_y - y,
                        0.,
                        0.,
                        slop,
                        distance,
                        f32::MAX
                    ),
                    0 | 1
                )
            {
                // Back alone would only end edit mode.
                super::stop_editing(ui)?;
                ui.back()?;
                ui.arrive(home::ROOT, event.raw_x < x)?;
            } else if tap {
                super::stop_editing(ui)?;
            }
        }
        2 => {
            if let Some((x, y)) = start {
                let (dx, dy) = (event.raw_x - x, event.raw_y - y);
                if dx * dx + dy * dy > slop * slop {
                    ui.state.widgets.swipe.held = None;
                }
                let offset = crate::home_rules::page_offset(
                    event.raw_x - x,
                    event.raw_y - y,
                    slop,
                    ui.state.width as f32,
                );
                ui.state.widgets.swipe.motion = ui.follow_page(home::WIDGETS, motion, offset)?;
            }
        }
        _ => {
            ui.state.widgets.swipe.start = None;
            ui.state.widgets.swipe.held = None;
        }
    }
    Ok(())
}

pub(crate) fn render_page(ui: &mut Ui) -> Result {
    let y = match ui.state.widgets.restore_scroll.take() {
        Some(y) => y,
        None => scroll_position(ui)?,
    };
    let scroll = render(ui, None)?;
    ui.env
        .call_method(&scroll, "setFillViewport", "(Z)V", &[true.into()])?;
    ui.set_id(&scroll, home::WIDGETS)?;
    if y > 0 {
        let pending = Cell::new(true);
        ui.on_layout(&scroll, move |ui| {
            if pending.replace(false) {
                let stack = ui.find(home::WIDGETS)?;
                // Bound the offset before Android adds the viewport height.
                let column = ui.find(COLUMN)?;
                let height = ui.env.call_method(&column, "getHeight", "()I", &[])?.i()?;
                let y = y.min(height);
                ui.env
                    .call_method(&stack, "scrollTo", "(II)V", &[0.into(), y.into()])?;
            }
            Ok(())
        })?;
    }
    // Gestures starting on the page itself, or swipes a widget overlay or bar
    // hands over once they leave the touch slop. In edit mode the bars own
    // their streams; footer buttons pass theirs on.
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
    ui.state.widgets.swipe = Swipe {
        slop,
        timeout,
        ..Swipe::default()
    };
    ui.on_touch(&scroll, move |ui, event| {
        swipe(ui, event)?;
        Ok(false)
    })?;
    // Screen readers reach the page menu through the page's long-press action;
    // ScrollView never long-clicks from touch, so a finger uses the timer.
    ui.on_long(&scroll, hold)?;
    ui.show(&scroll)
}
