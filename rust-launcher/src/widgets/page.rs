//! A second destination for widgets, with a single scroll range including the
//! Add button so it stays reachable at large text sizes.
use super::{Pending, Store, Surface, pick, render};
use crate::{MATCH, Obj, Result, Touch, Ui, WRAP, home, policy};
use std::cell::Cell;

const COLUMN: i32 = 3070;

pub(super) fn header(ui: &mut Ui, column: &Obj, count: usize) -> Result<usize> {
    let width = (ui.state.width as f32 / ui.state.density) as i32;
    let columns = crate::home_rules::widget_columns(width, count);
    let side = ((width - 640 * columns as i32) / 2).max(16);
    ui.set_id(column, COLUMN)?;
    ui.pad(column, side, 24, side, 16)?;
    let title = ui.s("widget_space");
    let name = ui.js(&title)?;
    ui.env.call_method(
        column,
        "setAccessibilityPaneTitle",
        "(Ljava/lang/CharSequence;)V",
        &[(&name).into()],
    )?;
    if count == 0 {
        ui.gravity(column, 80)?;
    }
    Ok(columns)
}

pub(super) fn footer(ui: &mut Ui, column: &Obj) -> Result {
    let store = Store::read(ui);
    let full = !crate::home_rules::widget_fits(store.ids.len() as i32, None, 0);
    let pending = Pending::read(ui).is_some();
    // Listing Home's widgets by name keeps each one reachable even when an
    // overfull Home clips it.
    if !pending && !store.visible(Surface::Home).is_empty() {
        let label = ui.s("menu_move_from_home");
        let button = ui.button(&label, 18.)?;
        ui.color(&button, ui.state.accent)?;
        ui.pad(&button, 8, 14, 8, 14)?;
        ui.on_click(&button, move |ui| {
            ui.sheet(|ui, sheet| {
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
            })
        })?;
        ui.add(column, &button, MATCH, WRAP)?;
    }
    if full && !pending {
        return Ok(());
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
    ui.add(column, &button, MATCH, WRAP)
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
}

pub(super) fn swipe(ui: &mut Ui, event: Touch) -> Result {
    let Swipe {
        start,
        motion,
        slop,
    } = ui.state.widgets.swipe;
    if event.action != 2 {
        ui.state.widgets.swipe.motion = None;
        ui.follow_page(home::WIDGETS, motion, 0.)?;
    }
    match event.action {
        0 => ui.state.widgets.swipe.start = Some((event.raw_x, event.raw_y)),
        1 => {
            ui.state.widgets.swipe.start = None;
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
                ui.back()?;
                ui.arrive(home::ROOT, event.raw_x < x)?;
            }
        }
        2 => {
            if let Some((x, y)) = start {
                let offset = crate::home_rules::page_offset(
                    event.raw_x - x,
                    event.raw_y - y,
                    slop,
                    ui.state.width as f32,
                );
                ui.state.widgets.swipe.motion = ui.follow_page(home::WIDGETS, motion, offset)?;
            }
        }
        _ => ui.state.widgets.swipe.start = None,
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
    // Gestures starting on the page itself, or swipes a widget overlay hands
    // over once they leave the touch slop. Handles and Add own their streams.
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
    ui.state.widgets.swipe = Swipe {
        slop,
        ..Swipe::default()
    };
    ui.on_touch(&scroll, move |ui, event| {
        swipe(ui, event)?;
        Ok(false)
    })?;
    ui.show(&scroll)
}
