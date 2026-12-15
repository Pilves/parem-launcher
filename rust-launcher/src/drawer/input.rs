use super::{FIELD, LIST, Row, choose};
use crate::{Obj, Page, Result, Touch, Ui, home_rules};
use jni::objects::JValue;

fn screen_reader(ui: &mut Ui) -> Result<bool> {
    let a11y = ui.service("accessibility")?;
    if ui
        .env
        .call_method(&a11y, "isTouchExplorationEnabled", "()Z", &[])?
        .z()?
    {
        return Ok(true);
    }
    let spoken = ui
        .env
        .call_method(
            &a11y,
            "getEnabledAccessibilityServiceList",
            "(I)Ljava/util/List;",
            &[JValue::Int(1)],
        )?
        .l()?;
    Ok(!ui.env.call_method(spoken, "isEmpty", "()Z", &[])?.z()?)
}

fn hardware(ui: &mut Ui) -> Result<bool> {
    let res = ui
        .env
        .call_method(
            ui.activity,
            "getResources",
            "()Landroid/content/res/Resources;",
            &[],
        )?
        .l()?;
    let config = ui
        .env
        .call_method(
            &res,
            "getConfiguration",
            "()Landroid/content/res/Configuration;",
            &[],
        )?
        .l()?;
    Ok(ui.env.get_field(&config, "keyboard", "I")?.i()? != 1
        && ui.env.get_field(&config, "hardKeyboardHidden", "I")?.i()? != 2)
}

pub(super) fn show(ui: &mut Ui, root: &Obj, field: &Obj) -> Result {
    let auto = ui.boolean("AUTO_SHOW_KEYBOARD", true);
    let picker = ui.state.page != Page::Drawer;
    // A hardware key can open the drawer with more keys already queued.
    // Focus the attached editor before returning to Android's input loop.
    // The IME still waits for window focus, and cold restore keeps its post.
    if !picker && ui.state.resumed && !ui.state.drawer.query.is_empty() {
        ui.show(root)?;
        return ui.focus(field, auto);
    }
    let mode = if picker {
        let spoken = screen_reader(ui)?;
        home_rules::picker_keyboard(spoken, auto, !spoken && auto && hardware(ui)?)
    } else if auto {
        // Android decides whether to show an implicit IME alongside hardware keys.
        2
    } else {
        1
    };
    if mode == 0 {
        // A picker opened with TalkBack should start at its heading. Keep
        // Android from assigning focus to the first editable child by default.
        ui.env
            .call_method(root, "setFocusableInTouchMode", "(Z)V", &[JValue::Bool(1)])?;
        ui.env.call_method(
            root,
            "setImportantForAccessibility",
            "(I)V",
            &[JValue::Int(2)],
        )?;
        ui.env.call_method(root, "requestFocus", "()Z", &[])?;
        return ui.show(root);
    }
    ui.after(0, move |ui| {
        let field = ui.find(FIELD)?;
        if !field.is_null() {
            ui.focus(&field, mode == 2)?;
        }
        Ok(())
    })?;
    ui.show(root)
}

fn composing(ui: &mut Ui, text: &Obj) -> Result<bool> {
    let start = ui
        .env
        .call_static_method(
            "android/view/inputmethod/BaseInputConnection",
            "getComposingSpanStart",
            "(Landroid/text/Spannable;)I",
            &[JValue::Object(text)],
        )?
        .i()?;
    if start < 0 {
        return Ok(false);
    }
    let end = ui
        .env
        .call_static_method(
            "android/view/inputmethod/BaseInputConnection",
            "getComposingSpanEnd",
            "(Landroid/text/Spannable;)I",
            &[JValue::Object(text)],
        )?
        .i()?;
    if start >= end {
        return Ok(false);
    }
    // A Latin keyboard may keep a composing span for the entire word.
    let imm = ui.service("input_method")?;
    let subtype = ui
        .env
        .call_method(
            imm,
            "getCurrentInputMethodSubtype",
            "()Landroid/view/inputmethod/InputMethodSubtype;",
            &[],
        )?
        .l()?;
    if subtype.is_null() {
        return Ok(false);
    }
    for method in ["getLanguageTag", "getLocale"] {
        let tag = ui
            .env
            .call_method(&subtype, method, "()Ljava/lang/String;", &[])?
            .l()?;
        let tag = ui.str(&tag)?;
        if !tag.is_empty() {
            return Ok(["zh", "ja", "ko"]
                .iter()
                .any(|prefix| tag.starts_with(prefix)));
        }
    }
    Ok(false)
}

/// Post only a single result and re-check the edit and snapshot on delivery.
/// Explicit Enter, a changed query, a menu or an app reload cancels the post.
pub(super) fn post_launch(ui: &mut Ui, index: usize) -> Result {
    if !ui.boolean("AUTO_LAUNCH_SINGLE_MATCH", true) {
        return Ok(());
    }
    let generation = ui.state.drawer.generation;
    let edit = ui.state.drawer.edit;
    ui.after(0, move |ui| {
        if ui.state.page != Page::Drawer
            || !ui.state.resumed
            || !ui.state.dialogs.is_empty()
            || !ui.state.apps_ready
            || ui.state.drawer.edit != edit
            || ui.state.drawer.generation != generation
            || !ui.boolean("AUTO_LAUNCH_SINGLE_MATCH", true)
            || screen_reader(ui)?
        {
            return Ok(());
        }
        let field = ui.find(FIELD)?;
        if field.is_null() {
            return Ok(());
        }
        let text = ui
            .env
            .call_method(field, "getText", "()Landroid/text/Editable;", &[])?
            .l()?;
        if composing(ui, &text)? || ui.str(&text)? != ui.state.drawer.query {
            return Ok(());
        }
        choose(ui, Row::App(index), false)
    })
}

#[derive(Default)]
pub(super) struct Pull {
    anchor: Option<f32>,
    distance: f32,
    start: f32,
    scrolling: bool,
}

impl Pull {
    fn drag(&mut self, y: f32, at_top: bool, threshold: f32) -> bool {
        let before = self.distance;
        if !at_top {
            self.anchor = None;
            self.distance = 0.;
        } else {
            let start = self.anchor.get_or_insert(y);
            self.distance = (y - *start).max(0.);
            *start = y - self.distance;
        }
        home_rules::pull_threshold(before, self.distance, threshold, false)
    }

    fn release(&mut self, up: bool, threshold: f32) -> bool {
        let close = up && home_rules::pull_threshold(self.distance, self.distance, threshold, true);
        *self = Self::default();
        close
    }
}

fn translate(ui: &mut Ui, list: &Obj, pixels: f32) -> Result {
    // Always reset a previous translation, even if motion is now disabled.
    if pixels == 0.
        || (!ui.state.eink
            && ui
                .env
                .call_static_method(
                    "android/animation/ValueAnimator",
                    "areAnimatorsEnabled",
                    "()Z",
                    &[],
                )?
                .z()?)
    {
        ui.env
            .call_method(list, "setTranslationY", "(F)V", &[JValue::Float(pixels)])?;
    }
    Ok(())
}

pub(super) fn touch(ui: &mut Ui, event: Touch) -> Result<bool> {
    let list = ui.find(LIST)?;
    if list.is_null() {
        return Ok(false);
    }
    let threshold = ui.dp(64) as f32;
    let top = matches!(event.action, 0 | 2)
        && !ui
            .env
            .call_method(&list, "canScrollVertically", "(I)Z", &[JValue::Int(-1)])?
            .z()?;
    match event.action {
        0 => {
            ui.state.drawer.pull = Pull {
                start: event.raw_y,
                anchor: top.then_some(event.raw_y),
                ..Pull::default()
            };
        }
        2 => {
            if !ui.state.drawer.pull.scrolling
                && (event.raw_y - ui.state.drawer.pull.start).abs() > ui.dp(8) as f32
            {
                ui.state.drawer.pull.scrolling = true;
                ui.hide_keyboard()?;
            }
            if ui.state.drawer.pull.drag(event.raw_y, top, threshold) {
                ui.env
                    .call_method(&list, "performHapticFeedback", "(I)Z", &[JValue::Int(3)])?;
            }
            if top {
                translate(ui, &list, ui.state.drawer.pull.distance * 0.35)?;
            }
        }
        1 | 3 | 5 => {
            let close = ui.state.drawer.pull.release(event.action == 1, threshold);
            translate(ui, &list, 0.)?;
            if close {
                ui.state.drawer.query.clear();
                ui.back()?;
                return Ok(true);
            }
        }
        _ => (),
    }
    Ok(false)
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_a_released_top_pull_closes() {
        let mut pull = Pull {
            anchor: Some(50.),
            ..Pull::default()
        };
        assert!(pull.drag(115., true, 64.));
        assert!(!pull.drag(120., true, 64.));
        assert!(!pull.release(false, 64.));
        assert!(!pull.drag(500., false, 64.));
        assert!(!pull.drag(800., true, 64.));
        assert!(pull.drag(864., true, 64.));
        assert!(pull.release(true, 64.));
        assert!(!pull.release(true, 64.));
    }
}
