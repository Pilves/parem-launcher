//! The launcher surface. Views and their listeners are rebuilt from saved
//! slots and the current profile snapshot. No view is needed to launch a slot.
mod accessibility;
mod clock;
mod edit;
mod input;
mod slots;
mod torch;
mod trail;
pub(crate) use accessibility::{accessibility_action, accessibility_info, exploration_changed};
pub(crate) use torch::torch_changed;

use crate::sheet::{Row, Sheet};
use crate::{App, MATCH, Obj, Page, Result, Ui, WRAP, home_rules, widgets};
pub(crate) use clock::{pick_clock, update_clock};
use jni::objects::JValue;
use slots::Slot;

const START: i32 = 0x0080_0003;
const CENTER: i32 = 17;
const CENTER_VERTICAL: i32 = 16;
const BOTTOM: i32 = 80;
const OVERLAY: i32 = 1010;

#[derive(Default)]
pub(crate) struct State {
    capacity: Option<i32>,
    hidden: Vec<String>,
    notice_until: i64,
    widget_room: Option<i32>,
    undo: Option<(usize, Slot)>,
    touch: input::Tracker,
    torch: torch::State,
    accessibility: accessibility::State,
    clock_scheduled: bool,
}

pub(crate) fn reset(ui: &mut Ui) -> bool {
    ui.state.home.touch.reset();
    ui.state.home.undo.take().is_some()
}

pub(crate) fn capacity(ui: &Ui) -> i32 {
    ui.state.home.capacity.unwrap_or(8)
}

pub(crate) fn pin(ui: &mut Ui, app: &App) -> Result {
    if app.private {
        return Ok(());
    }
    edit::pin(ui, app)
}

pub(crate) fn widget_room(ui: &Ui) -> Option<i32> {
    if ui.state.page == Page::Home {
        ui.state.home.widget_room
    } else {
        None
    }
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
    ui.set_boolean("HOME_GUIDANCE_LONG_PRESS", false)?;
    ui.sheet(|ui, sheet| {
        let title = ui.s("app_menu_home");
        sheet.title(ui, &title)?;
        option(ui, sheet, "a11y_all_apps", drawer)?;
        option(ui, sheet, "notifications", |ui| ui.notifications())?;
        option(ui, sheet, "add_widget", widgets::pick)?;
        option(ui, sheet, "app_menu_wallpaper", |ui| ui.wallpaper())?;
        option(ui, sheet, "quick_focus_25", |ui| ui.quick_focus())?;
        if ui.grayscale_granted() {
            option(ui, sheet, "quick_grayscale", |ui| ui.grayscale())?;
        }
        option(ui, sheet, "settings", |ui| ui.open_settings())
    })
}

fn drawer(ui: &mut Ui) -> Result {
    ui.set_boolean("HOME_GUIDANCE_SWIPE", false)?;
    ui.go(Page::Drawer)
}

fn locked(ui: &Ui) -> bool {
    ui.boolean("HOME_LAYOUT_LOCKED", false)
}

fn alignment(ui: &Ui) -> i32 {
    // Drop vertical bits so each container can set its own vertical alignment.
    ui.int("HOME_ALIGNMENT", START) & 0x0080_0007
}

fn shadow(ui: &mut Ui, view: &Obj) -> Result {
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

fn shortcuts<'j>(
    ui: &mut Ui<'_, 'j>,
    root: &Obj<'j>,
    slot: usize,
    item: &Slot,
    height: i32,
) -> Result {
    let row = ui.row()?;
    ui.set_id(&row, 1100 + slot as i32)?;
    ui.pad(&row, 20, 0, 20, 0)?;
    ui.gravity(&row, alignment(ui) | CENTER_VERTICAL)?;
    if item.folder.is_none()
        && ui.boolean("SHOW_ICONS", false)
        && let Some(app) = item.link.resolve(ui)
    {
        let icon = ui.view("android/widget/ImageView")?;
        if ui.icon(&icon, &app).is_ok() {
            ui.pad(&icon, 0, 0, 8, 0)?;
            ui.add(&row, &icon, ui.dp(28), ui.dp(20))?;
        } else {
            ui.env.exception_clear()?;
        }
    }
    let empty = !item.occupied();
    let label = if empty {
        ui.s(if locked(ui) {
            "home_layout_locked"
        } else {
            "long_press_to_select_app"
        })
    } else {
        item.title().to_owned()
    };
    let text = if empty {
        ui.text(&label, 21.)?
    } else {
        ui.title(&label, 28.)?
    };
    if empty {
        ui.color(&text, ui.state.muted)?;
    }
    shadow(ui, &text)?;
    ui.env
        .call_method(&text, "setSingleLine", "(Z)V", &[true.into()])?;
    let end = ui
        .env
        .get_static_field(
            "android/text/TextUtils$TruncateAt",
            "END",
            "Landroid/text/TextUtils$TruncateAt;",
        )?
        .l()?;
    ui.env.call_method(
        &text,
        "setEllipsize",
        "(Landroid/text/TextUtils$TruncateAt;)V",
        &[JValue::Object(&end)],
    )?;
    ui.add(&row, &text, WRAP, WRAP)?;
    ui.describe(&row, &label)?;
    input::attach(ui, &row, Some(slot))?;
    ui.add(root, &row, MATCH, ui.dp(height))
}

fn measured_height(ui: &mut Ui, child: &Obj) -> Result<i32> {
    // Match the exact-width parent and let TextView account for Android's
    // font scale, script metrics and a user-supplied typeface.
    let width = 0x4000_0000 | ui.state.width;
    ui.env
        .call_method(child, "measure", "(II)V", &[width.into(), 0.into()])?;
    let pixels = ui
        .env
        .call_method(child, "getMeasuredHeight", "()I", &[])?
        .i()?;
    Ok((pixels as f32 / ui.state.density).ceil() as i32)
}

fn system_height(ui: &mut Ui) -> Result<i32> {
    if ui.state.sdk < 30 {
        return Ok(56);
    }
    let wm = ui.service("window")?;
    let metrics = ui
        .env
        .call_method(
            &wm,
            "getCurrentWindowMetrics",
            "()Landroid/view/WindowMetrics;",
            &[],
        )?
        .l()?;
    let insets = ui
        .env
        .call_method(
            metrics,
            "getWindowInsets",
            "()Landroid/view/WindowInsets;",
            &[],
        )?
        .l()?;
    // System bars and cutout. An IME dismissed on entry must not change the Home capacity.
    let safe = ui
        .env
        .call_method(
            insets,
            "getInsets",
            "(I)Landroid/graphics/Insets;",
            &[0x87i32.into()],
        )?
        .l()?;
    let top = ui.env.get_field(&safe, "top", "I")?.i()?;
    let bottom = ui.env.get_field(&safe, "bottom", "I")?.i()?;
    Ok(((top + bottom) as f32 / ui.state.density).ceil() as i32)
}

#[derive(Debug)]
struct Layout {
    capacity: i32,
    widget_height: i32,
}

fn layout(room: i32, rows: usize, row_height: i32, widget_height: i32) -> Layout {
    // Tall widget stacks scroll. Keep a shortcut reachable even after a
    // resize leaves too little room for the original arrangement.
    let reserve = if rows == 0 { 0 } else { row_height };
    let widget_height = widget_height.min((room - reserve).max(0));
    Layout {
        capacity: home_rules::fitting(room - widget_height, row_height),
        widget_height,
    }
}

/// Keep occupied shortcuts ahead of the empty-slot hint. A change in the
/// available space never rewrites the saved slots or their ordering.
fn fit(rows: &mut [i32], capacity: i32, title: impl Fn(usize) -> String) -> Vec<String> {
    let old = rows.to_vec();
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

fn overflow_notice(ui: &mut Ui, root: &Obj, capacity: i32, hidden: Vec<String>) -> Result {
    let now = crate::now_ms();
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
        &[MATCH.into(), WRAP.into(), 81.into()],
    )?;
    let gap = ui.dp(8);
    ui.env.call_method(
        &params,
        "setMargins",
        "(IIII)V",
        &[gap.into(), 0.into(), gap.into(), gap.into()],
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
        hints.push(ui.s("home_guidance_swipe"));
    }
    if ui.boolean("HOME_GUIDANCE_LONG_PRESS", false) {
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

pub(crate) fn render(ui: &mut Ui) -> Result {
    ui.state.home.touch.reset();
    input::configure(ui)?;
    let root = ui.view("android/widget/FrameLayout")?;
    let screen = ui.column()?;
    input::attach(ui, &screen, None)?;
    let clock_height = clock::render(ui, &screen)?;
    let footer = prompt(ui)?;
    let footer_height = match &footer {
        Some(view) => (measured_height(ui, view)? + 12).max(48),
        None => 0,
    };
    let width = (ui.state.width as f32 / ui.state.density) as i32;
    let height = (ui.state.height as f32 / ui.state.density) as i32;
    let widget_height = widgets::height(ui);
    let wide = width > height && widget_height > 0;
    let content = ui.row()?;
    let column = ui.column()?;
    let vertical = if ui.boolean("HOME_BOTTOM_ALIGNMENT", false) {
        BOTTOM
    } else {
        CENTER_VERTICAL
    };
    ui.gravity(&column, vertical | alignment(ui))?;
    ui.pad(&column, 0, 0, 0, 12)?;
    ui.weight(&content, &column, 0, MATCH, 1.)?;

    let slots = Slot::all(ui);
    let mut rows: Vec<_> = slots
        .iter()
        .map(|slot| i32::from(slot.occupied()))
        .collect();
    home_rules::render_slots(&mut rows, locked(ui));
    let visible = rows.iter().filter(|&&row| row != 2).count();
    let sample = ui.title("Ag", 28.)?;
    let row_height = (measured_height(ui, &sample)? + 20).max(48);
    let system = system_height(ui).unwrap_or_else(|_| {
        let _ = ui.env.exception_clear();
        56
    });
    let available = height - clock_height - footer_height - system - 12;
    ui.state.home.widget_room = (width <= height)
        .then(|| home_rules::widget_room(available - widget_height, row_height, visible as i32));
    let minimum =
        if visible == 0 { 0 } else { row_height } + if !wide && widget_height > 0 { 96 } else { 0 };
    if available < minimum {
        ui.add(&screen, &content, MATCH, ui.dp(minimum + 12))?;
    } else {
        ui.weight(&screen, &content, MATCH, 0, 1.)?;
    }
    let layout = layout(
        available.max(minimum),
        visible,
        row_height,
        if wide { 0 } else { widget_height },
    );
    ui.state.home.capacity = Some(layout.capacity.clamp(1, 8));
    let hidden = fit(&mut rows, layout.capacity, |i| slots[i].title().to_owned());
    let above = ui.int("WIDGET_PLACEMENT", 0) == 0;
    let widgets = if widget_height > 0 {
        Some(widgets::render(
            ui,
            if wide {
                ui.state.width / 2
            } else {
                ui.state.width
            },
        )?)
    } else {
        None
    };
    if let Some(widget) = &widgets {
        if wide {
            ui.weight(&content, widget, 0, MATCH, 1.)?;
        } else if above {
            ui.add(&column, widget, MATCH, ui.dp(layout.widget_height))?;
        }
    }
    for (i, &row) in rows.iter().enumerate() {
        if row != 2 {
            shortcuts(ui, &column, i + 1, &slots[i], row_height)?;
        }
    }
    if !wide
        && !above
        && let Some(widget) = &widgets
    {
        ui.add(&column, widget, MATCH, ui.dp(layout.widget_height))?;
    }
    if let Some(footer) = &footer {
        ui.add(&screen, footer, MATCH, ui.dp(footer_height))?;
    }
    if available < minimum {
        // A very small split-screen window or a large accessibility font may
        // leave less than a single row. Keep every control reachable.
        let scroll = ui.scroll(&screen)?;
        ui.env
            .call_method(&scroll, "setFillViewport", "(Z)V", &[true.into()])?;
        ui.add(&root, &scroll, MATCH, MATCH)?;
    } else {
        ui.add(&root, &screen, MATCH, MATCH)?;
    }
    let overlay = ui.view("android/widget/ImageView")?;
    ui.set_id(&overlay, OVERLAY)?;
    ui.env.call_method(
        &overlay,
        "setImportantForAccessibility",
        "(I)V",
        &[2.into()],
    )?;
    ui.add(&root, &overlay, MATCH, MATCH)?;
    overflow_notice(ui, &root, layout.capacity, hidden)?;
    ui.show(&root)?;
    ui.state.home.clock_scheduled = false;
    // onCreate is followed by onResume before the first frame. Avoid
    // starting two usage queries and formatting the same day twice.
    if ui.state.resumed {
        update_clock(ui)?;
        ui.refresh_usage(update_clock)?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn preserve_one_row_beside_a_large_scrollable_widget_stack() {
        let result = layout(300, 8, 50, 900);
        assert_eq!((result.widget_height, result.capacity), (250, 1));
        assert_eq!(layout(480, 8, 60, 0).capacity, 8);
        assert_eq!(layout(80, 8, 64, 250).capacity, 1);
        assert_eq!(layout(300, 0, 50, 200).capacity, 2);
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
