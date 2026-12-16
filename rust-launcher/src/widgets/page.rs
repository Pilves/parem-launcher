//! A second destination for widgets, with a single scroll range including the
//! title and Add button so both stay reachable at large text sizes.
use super::{pick, render};
use crate::{MATCH, Obj, Result, Ui, WRAP, home, policy};
use std::cell::Cell;

const COLUMN: i32 = 3070;

pub(super) fn header(ui: &mut Ui, column: &Obj, count: usize) -> Result<usize> {
    let width = (ui.state.width as f32 / ui.state.density) as i32;
    let columns = crate::home_rules::widget_columns(width, count);
    let side = ((width - 640 * columns as i32) / 2).max(16);
    ui.pad(column, side, 24, side, 16)?;
    let title = ui.s("widget_space");
    let heading = ui.title(&title, if ui.state.tablet { 32. } else { 28. })?;
    ui.set_id(column, COLUMN)?;
    ui.env
        .call_method(&heading, "setAccessibilityHeading", "(Z)V", &[true.into()])?;
    ui.pad(&heading, 8, 8, 8, 16)?;
    ui.add(column, &heading, MATCH, WRAP)?;
    if count == 0 {
        let hint = ui.s("widget_space_hint");
        let text = ui.text(&hint, 18.)?;
        ui.color(&text, ui.state.muted)?;
        ui.pad(&text, 8, 0, 8, 12)?;
        ui.add(column, &text, MATCH, WRAP)?;
    }
    Ok(columns)
}

pub(super) fn footer(ui: &mut Ui, column: &Obj) -> Result {
    let label = ui.s("add_widget");
    let button = ui.button(&label, 18.)?;
    ui.color(&button, ui.state.accent)?;
    ui.pad(&button, 8, 14, 8, 14)?;
    ui.on_click(&button, pick)?;
    ui.add(column, &button, MATCH, WRAP)
}

pub(crate) fn scroll_position(ui: &mut Ui) -> Result<i32> {
    // Home uses the same widget scroll ID, but has its own viewport.
    if ui.find(COLUMN)?.is_null() {
        return Ok(0);
    }
    let scroll = ui.find(home::WIDGETS)?;
    ui.env.call_method(scroll, "getScrollY", "()I", &[])?.i()
}

pub(crate) fn render_page(ui: &mut Ui) -> Result {
    let y = match ui.state.widgets.restore_scroll.take() {
        Some(y) => y,
        None => scroll_position(ui)?,
    };
    let scroll = render(ui, None)?;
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
    // Observe only gestures starting on the page itself. Provider views,
    // handles and Add own their touch streams, including horizontal scrolls.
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
    let distance = (3. * slop).max(ui.dp(48) as f32);
    let start = Cell::new(None);
    let motion = Cell::new(None);
    ui.on_touch(&scroll, move |ui, event| {
        if event.action != 2 {
            ui.follow_page(home::WIDGETS, motion.take(), 0.)?;
        }
        match event.action {
            0 => start.set(Some((event.raw_x, event.raw_y))),
            1 => {
                if let Some((x, y)) = start.take()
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
                    ui.back()?;
                    ui.arrive(home::ROOT, event.raw_x < x)?;
                }
            }
            2 => {
                if let Some((x, y)) = start.get() {
                    let offset = crate::home_rules::page_offset(
                        event.raw_x - x,
                        event.raw_y - y,
                        slop,
                        ui.state.width as f32,
                    );
                    motion.set(ui.follow_page(home::WIDGETS, motion.get(), offset)?);
                }
            }
            _ => start.set(None),
        }
        Ok(false)
    })?;
    ui.show(&scroll)
}
