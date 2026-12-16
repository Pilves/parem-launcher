//! Offer every gesture-only route as a named platform accessibility action.
//! Standard click and long-click still fall through to View's own delegate.
use super::{drawer, input};
use crate::{Obj, Page, Result, Ui, home_rules, widgets};
use jni::objects::{GlobalRef, JValue};

const BASE: i32 = 0x7f0f_0100;

#[derive(Default)]
pub(super) struct State {
    delegate: Option<GlobalRef>,
    listening: bool,
    exploration: bool,
}

fn delegate(ui: &mut Ui) -> Result<GlobalRef> {
    if let Some(value) = &ui.state.home.accessibility.delegate {
        return Ok(value.clone());
    }
    let raw = ui.env.new_object(
        "com/parem/launcher/rust/HomeActions",
        "(Landroid/app/Activity;)V",
        &[JValue::Object(ui.activity)],
    )?;
    let value = ui.env.new_global_ref(raw)?;
    ui.state.home.accessibility.delegate = Some(value.clone());
    Ok(value)
}

pub(super) fn attach(ui: &mut Ui, view: &Obj) -> Result {
    let actions = delegate(ui)?;
    ui.env.call_method(
        view,
        "setAccessibilityDelegate",
        "(Landroid/view/View$AccessibilityDelegate;)V",
        &[JValue::Object(actions.as_obj())],
    )?;
    ui.env
        .call_method(view, "setImportantForAccessibility", "(I)V", &[1.into()])?;
    Ok(())
}

fn exploring(ui: &mut Ui, manager: &Obj) -> Result<bool> {
    ui.env
        .call_method(manager, "isTouchExplorationEnabled", "()Z", &[])?
        .z()
}

pub(super) fn enabled(ui: &mut Ui) -> bool {
    let enabled = ui
        .service("accessibility")
        .and_then(|manager| exploring(ui, &manager))
        .unwrap_or_else(|_| {
            let _ = ui.env.exception_clear();
            false
        });
    // Home can render before onStart registers the listener. Compare its
    // first reading with the footer already drawn, even when TalkBack is on.
    ui.state.home.accessibility.exploration = enabled;
    enabled
}

fn listen(ui: &mut Ui, begin: bool) -> Result {
    if ui.state.home.accessibility.listening == begin {
        return Ok(());
    }
    let manager = ui.service("accessibility")?;
    let actions = delegate(ui)?;
    let listener = [JValue::Object(actions.as_obj())];
    let registered = if begin {
        ui.env.call_method(&manager, "addTouchExplorationStateChangeListener",
            "(Landroid/view/accessibility/AccessibilityManager$TouchExplorationStateChangeListener;)Z", &listener)?.z()?
    } else {
        ui.env.call_method(&manager, "removeTouchExplorationStateChangeListener",
            "(Landroid/view/accessibility/AccessibilityManager$TouchExplorationStateChangeListener;)Z", &listener)?.z()?
    };
    ui.state.home.accessibility.listening = begin && registered;
    if begin {
        let current = exploring(ui, &manager)?;
        exploration_changed(ui, current)?;
    }
    Ok(())
}

pub(super) fn monitor(ui: &mut Ui, begin: bool) -> Result {
    if listen(ui, begin).is_err() {
        ui.env.exception_clear()?;
    }
    Ok(())
}

pub(crate) fn exploration_changed(ui: &mut Ui, enabled: bool) -> Result {
    let access = &mut ui.state.home.accessibility;
    if enabled == access.exploration {
        return Ok(());
    }
    access.exploration = enabled;
    if ui.state.page != Page::Home {
        return Ok(());
    }
    if ui.state.dialogs.is_empty() {
        ui.refresh()
    } else {
        ui.state.refresh_pending = true;
        Ok(())
    }
}

pub(crate) fn accessibility_info(ui: &mut Ui, info: &Obj) -> Result {
    if ui.state.page != Page::Home || info.is_null() {
        return Ok(());
    }
    let left = input::swipe_name(ui, true);
    let right = input::swipe_name(ui, false);
    for kind in home_rules::accessibility_actions(left.is_some(), right.is_some()) {
        let label = match kind {
            0 => ui.s("a11y_all_apps"),
            1 => ui.s("settings"),
            2 => ui.s("notifications"),
            3 => ui.s("add_widget"),
            6 => ui.s("open_widget_space"),
            4 | 5 => {
                let name = if kind == 4 { &left } else { &right };
                let Some(name) = name else {
                    continue;
                };
                ui.s("a11y_open_app").replace("%1$s", name)
            }
            _ => continue,
        };
        let text = ui.js(&label)?;
        let action = ui.env.new_object(
            "android/view/accessibility/AccessibilityNodeInfo$AccessibilityAction",
            "(ILjava/lang/CharSequence;)V",
            &[(BASE + kind).into(), (&text).into()],
        )?;
        ui.env.call_method(
            info,
            "addAction",
            "(Landroid/view/accessibility/AccessibilityNodeInfo$AccessibilityAction;)V",
            &[(&action).into()],
        )?;
    }
    Ok(())
}

pub(crate) fn accessibility_action(ui: &mut Ui, id: i32) -> Result<bool> {
    if ui.state.page != Page::Home || !ui.state.dialogs.is_empty() {
        return Ok(false);
    }
    match id.checked_sub(BASE) {
        Some(0) => drawer(ui)?,
        Some(1) => ui.open_settings()?,
        Some(2) => ui.notifications()?,
        Some(3) => widgets::pick(ui)?,
        Some(6) => ui.open_widgets()?,
        Some(kind @ (4 | 5)) if input::swipe_name(ui, kind == 4).is_some() => {
            input::swipe_app(ui, kind == 4)?
        }
        _ => return Ok(false),
    }
    Ok(true)
}
