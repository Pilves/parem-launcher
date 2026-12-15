use super::{FIELD, Row, choose};
use crate::{Obj, Page, Result, Ui, bridge, home_rules, ui};
use jni::{JNIEnv, objects::JValue};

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
    // A swipe and the first hardware key both open the same search field.
    // Focus it as soon as it is attached, before binding the app rows.
    if !picker && ui.state.resumed {
        ui.show(root)?;
        if !auto || !ui.state.drawer.query.is_empty() {
            return ui.focus(field, auto);
        }
        ui.focus(field, false)?;
        if !open_keyboard(ui, field).unwrap_or_else(|_| {
            // A vendor can decline control. Keep the system keyboard path.
            let _ = ui.env.exception_clear();
            false
        }) {
            ui.defer_keyboard(field)?;
        }
        return Ok(());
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

fn animators_enabled(ui: &mut Ui) -> Result<bool> {
    ui.env
        .call_static_method(
            "android/animation/ValueAnimator",
            "areAnimatorsEnabled",
            "()Z",
            &[],
        )?
        .z()
}

// Start the IME in this input dispatch. On Android 11+ we can finish its
// entrance as soon as the keyboard is ready. Back still belongs to Android.
fn open_keyboard(ui: &mut Ui, field: &Obj) -> Result<bool> {
    if !ui::keyboard_target(ui.env, field)? {
        return Ok(false);
    }
    if ui.state.sdk < 30 || !animators_enabled(ui)? {
        return ui.show_keyboard(field);
    }
    // isActive gives the input manager a chance to connect the new editor.
    let ime = ui.service("input_method")?;
    if !ui
        .env
        .call_method(&ime, "isActive", "(Landroid/view/View;)Z", &[field.into()])?
        .z()?
    {
        return ui.show_keyboard(field);
    }
    let controller = ui
        .env
        .call_method(
            field,
            "getWindowInsetsController",
            "()Landroid/view/WindowInsetsController;",
            &[],
        )?
        .l()?;
    if controller.is_null() {
        return ui.show_keyboard(field);
    }
    let listener = ui.env.new_object(
        "com/parem/launcher/rust/Keyboard",
        "(Landroid/view/View;)V",
        &[field.into()],
    )?;
    ui.env.call_method(
        controller,
        "controlWindowInsetsAnimation",
        "(IJLandroid/view/animation/Interpolator;Landroid/os/CancellationSignal;Landroid/view/WindowInsetsAnimationControlListener;)V",
        &[
            ui::KEYBOARD.into(),
            0_i64.into(),
            (&Obj::null()).into(),
            (&Obj::null()).into(),
            (&listener).into(),
        ],
    )?;
    Ok(true)
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_parem_launcher_rust_Keyboard_onReady(
    env: JNIEnv,
    listener: Obj,
    controller: Obj,
    _types: i32,
) {
    // Only the API 30+ listener above can call this. A quick exit can
    // remove the editor before Android finishes preparing the keyboard.
    bridge::guard(env, "keyboard ready", |env| {
        let editor = env
            .call_method(listener, "get", "()Ljava/lang/Object;", &[])?
            .l()?;
        let show = !editor.is_null() && ui::keyboard_target(env, &editor)?;
        env.call_method(&controller, "finish", "(Z)V", &[show.into()])?
            .v()
    });
}

pub(super) fn keyboard_visible(ui: &mut Ui) -> Result<bool> {
    let field = ui.find(FIELD)?;
    if field.is_null() || !ui.env.call_method(&field, "isFocused", "()Z", &[])?.z()? {
        return Ok(false);
    }
    let insets = ui
        .env
        .call_method(
            &field,
            "getRootWindowInsets",
            "()Landroid/view/WindowInsets;",
            &[],
        )?
        .l()?;
    if insets.is_null() {
        return Ok(false);
    }
    if ui.state.sdk >= 30 {
        return ui
            .env
            .call_method(&insets, "isVisible", "(I)Z", &[ui::KEYBOARD.into()])?
            .z();
    }
    let bottom = ui
        .env
        .call_method(&insets, "getSystemWindowInsetBottom", "()I", &[])?
        .i()?;
    let bars = ui
        .env
        .call_method(&insets, "getStableInsetBottom", "()I", &[])?
        .i()?;
    Ok(bottom > bars)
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

const DOWN: i32 = 0;
const UP: i32 = 1;
const MOVE: i32 = 2;
const CANCEL: i32 = 3;
const POINTER_DOWN: i32 = 5;

#[derive(Default)]
pub(super) struct Pull {
    anchor: Option<f32>,
    distance: f32,
    start: Option<f32>,
    scrolling: bool,
}

#[derive(Default, Debug, PartialEq)]
struct Change {
    hide_keyboard: bool,
    haptic: bool,
    translation: Option<f32>,
    close: bool,
}

impl Pull {
    fn step(&mut self, action: i32, y: f32, at_top: bool, slop: f32, threshold: f32) -> Change {
        let before = self.distance;
        let mut change = Change::default();
        match (action, self.start) {
            (DOWN, _) => {
                *self = Self {
                    start: Some(y),
                    anchor: at_top.then_some(y),
                    ..Self::default()
                };
            }
            (MOVE, Some(start)) => {
                if !self.scrolling && (y - start).abs() > slop {
                    self.scrolling = true;
                    change.hide_keyboard = true;
                }
                if at_top {
                    let anchor = self.anchor.get_or_insert(y);
                    self.distance = (y - *anchor).max(0.);
                    *anchor = y - self.distance;
                } else {
                    self.anchor = None;
                    self.distance = 0.;
                }
                change.haptic = home_rules::pull_threshold(before, self.distance, threshold, false);
            }
            (UP | CANCEL | POINTER_DOWN, Some(_)) => {
                change.close =
                    action == UP && home_rules::pull_threshold(before, before, threshold, true);
                // A second finger cancels the entire stream. Android can keep
                // delivering moves after one finger lifts, until the final UP.
                *self = Self::default();
            }
            _ => return change,
        }
        if self.distance != before {
            change.translation = Some(self.distance * 0.35);
        }
        change
    }
}

fn translate(ui: &mut Ui, pixels: f32) -> Result {
    // Always reset a previous translation, even if motion is now disabled.
    if pixels == 0. || (!ui.state.eink && animators_enabled(ui)?) {
        ui.env.call_method(
            &ui.motion_view,
            "setTranslationY",
            "(F)V",
            &[JValue::Float(pixels)],
        )?;
    }
    Ok(())
}

pub(super) fn touch(ui: &mut Ui, action: i32) -> Result<bool> {
    if action != DOWN && ui.state.drawer.pull.start.is_none() {
        return Ok(false);
    }
    // Android already supplied the bound ListView. Only DOWN/MOVE consume y.
    let moving = matches!(action, DOWN | MOVE);
    let raw_y = if moving { ui.motion_raw_y()? } else { 0. };
    let top = moving
        && !ui
            .env
            .call_method(
                &ui.motion_view,
                "canScrollVertically",
                "(I)Z",
                &[JValue::Int(-1)],
            )?
            .z()?;
    let slop = ui.dp(8) as f32;
    let threshold = ui.dp(64) as f32;
    let change = ui
        .state
        .drawer
        .pull
        .step(action, raw_y, top, slop, threshold);
    if change.hide_keyboard {
        ui.hide_keyboard()?;
    }
    if change.haptic {
        ui.env.call_method(
            &ui.motion_view,
            "performHapticFeedback",
            "(I)Z",
            &[JValue::Int(3)],
        )?;
    }
    if let Some(pixels) = change.translation {
        translate(ui, pixels)?;
    }
    if change.close {
        ui.state.drawer.query.clear();
        ui.back()?;
    }
    Ok(change.close)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn step(pull: &mut Pull, action: i32, y: f32, top: bool) -> Change {
        pull.step(action, y, top, 8., 64.)
    }

    #[test]
    fn a_second_finger_or_cancel_blocks_the_rest_of_the_stream() {
        const POINTER_UP: i32 = 6;
        for cancel in [POINTER_DOWN, CANCEL] {
            for pulling in [false, true] {
                let mut pull = Pull::default();
                step(&mut pull, DOWN, 50., true);
                if pulling {
                    assert!(step(&mut pull, MOVE, 115., true).haptic);
                }
                let reset = step(&mut pull, cancel, 115., true);
                assert!(!reset.close);
                assert_eq!(reset.translation, pulling.then_some(0.));
                for (action, y) in [(MOVE, 130.), (POINTER_UP, 130.), (MOVE, 220.), (UP, 220.)] {
                    assert_eq!(step(&mut pull, action, y, true), Change::default());
                }
                step(&mut pull, DOWN, 10., true);
                let next = step(&mut pull, MOVE, 74., true);
                assert!(next.haptic && next.hide_keyboard);
                let release = step(&mut pull, UP, 74., true);
                assert!(release.close);
                assert_eq!(release.translation, Some(0.));
                assert_eq!(step(&mut pull, UP, 74., true), Change::default());
            }
        }
    }

    #[test]
    fn a_scroll_counts_only_the_distance_after_reaching_the_top() {
        let mut pull = Pull::default();
        step(&mut pull, DOWN, 20., false);
        assert_eq!(step(&mut pull, MOVE, 28., false), Change::default());
        assert!(step(&mut pull, MOVE, 29., false).hide_keyboard);
        assert_eq!(step(&mut pull, MOVE, 500., true), Change::default());
        let crossed = step(&mut pull, MOVE, 564., true);
        assert!(crossed.haptic && !crossed.hide_keyboard);
        assert_eq!(crossed.translation, Some(64. * 0.35));
        assert_eq!(step(&mut pull, MOVE, 564., true), Change::default());
        assert_eq!(step(&mut pull, MOVE, 570., false).translation, Some(0.));
        assert_eq!(step(&mut pull, MOVE, 580., false), Change::default());
        assert_eq!(step(&mut pull, UP, 580., false), Change::default());
    }

    #[test]
    fn an_upward_move_or_retreat_never_dismisses_or_repeats_a_reset() {
        let mut pull = Pull::default();
        step(&mut pull, DOWN, 50., true);
        assert_eq!(step(&mut pull, MOVE, 45., true), Change::default());
        assert!(step(&mut pull, MOVE, 110., true).haptic);
        assert!(!step(&mut pull, MOVE, 130., true).haptic);
        assert_eq!(step(&mut pull, MOVE, 40., true).translation, Some(0.));
        assert_eq!(step(&mut pull, MOVE, 30., true), Change::default());
        assert_eq!(step(&mut pull, UP, 30., true), Change::default());
    }
}
