//! Request the keyboard alongside the drawer and control only its entrance.
use crate::{Obj, Result, Ui, bridge, ui};
use jni::JNIEnv;

const RISE_MS: f32 = 80.;

fn editor<'j>(env: &mut JNIEnv<'j>, listener: &Obj) -> Result<Obj<'j>> {
    env.call_method(listener, "get", "()Ljava/lang/Object;", &[])?
        .l()
}

// Start the IME in this input dispatch. Android still handles dismissal.
pub(super) fn open(ui: &mut Ui, field: &Obj) -> Result {
    if !request(ui, field).unwrap_or_else(|_| {
        // A vendor can decline control. Keep the system keyboard path.
        let _ = ui.env.exception_clear();
        false
    }) {
        ui.defer_keyboard(field)?;
    }
    Ok(())
}

fn request(ui: &mut Ui, field: &Obj) -> Result<bool> {
    if !ui::keyboard_target(ui.env, field)? {
        return Ok(false);
    }
    if ui.state.sdk < 30 || !super::input::animators_enabled(ui)? {
        return ui.show_keyboard(field);
    }
    // A swipe immediately after Home can race the previous IME hide.
    // Send this editor's request once the old controller has let go.
    if let Some(previous) = ui.state.drawer_keyboard.take()
        && !ui.env.get_field(&previous, "imeShown", "Z")?.z()?
    {
        let target = ui.env.new_global_ref(field)?;
        let resume = move |ui: &mut Ui| {
            let field = target.as_obj();
            if ui.state.resumed && ui::keyboard_target(ui.env, field)? {
                open(ui, field)?;
            }
            Ok(())
        };
        if editor(ui.env, previous.as_obj())?.is_null() {
            ui.after(0, resume)?;
        } else {
            ui.keyboard_message(previous.as_obj(), resume)?;
        }
        return Ok(true);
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
    // Android's animation settings range from disabled to 10x.
    let duration = (RISE_MS * ui.motion_scale()?.clamp(0., 10.)).round() as i64;
    ui.env
        .set_field(&listener, "imeDuration", "J", (duration * 1_000_000).into())?;
    ui.env.call_method(
        controller,
        "controlWindowInsetsAnimation",
        "(IJLandroid/view/animation/Interpolator;Landroid/os/CancellationSignal;Landroid/view/WindowInsetsAnimationControlListener;)V",
        &[
            ui::KEYBOARD.into(),
            duration.into(),
            (&Obj::null()).into(),
            (&Obj::null()).into(),
            (&listener).into(),
        ],
    )?;
    // A synchronous refusal clears the listener before this call returns.
    // Later cancellations must never reopen the keyboard.
    if editor(ui.env, &listener)?.is_null() {
        return Ok(false);
    }
    // Only the small listener survives until the next swipe. Its editor
    // is weak and both terminal callbacks release the controller.
    ui.state.drawer_keyboard = Some(ui.env.new_global_ref(listener)?);
    Ok(true)
}

// Show the keys on the first frame and ease out over the last eighth of
// the keyboard height. Never reverse a partially open keyboard.
fn rise(current: i32, height: i32, elapsed: i64, duration: i64) -> Option<i32> {
    if current >= height || duration <= 0 || elapsed >= duration {
        return None;
    }
    let remaining = 1. - elapsed.max(0) as f32 / duration as f32;
    let distance = (height as f32 / 8. * remaining * remaining).round() as i32;
    (distance > 0).then(|| (height - distance).max(current))
}

// API 30. Only the IME surface moves. The list gets its final insets once.
fn frame(env: &mut JNIEnv, listener: &Obj, controller: &Obj, elapsed: i64) -> Result<bool> {
    let duration = env.get_field(listener, "imeDuration", "J")?.j()?;
    if duration <= elapsed {
        return Ok(false);
    }
    let shown = env
        .call_method(
            controller,
            "getShownStateInsets",
            "()Landroid/graphics/Insets;",
            &[],
        )?
        .l()?;
    let current = env
        .call_method(
            controller,
            "getCurrentInsets",
            "()Landroid/graphics/Insets;",
            &[],
        )?
        .l()?;
    let height = env.get_field(shown, "bottom", "I")?.i()?;
    let bottom = env.get_field(current, "bottom", "I")?.i()?;
    let Some(next) = rise(bottom, height, elapsed, duration) else {
        return Ok(false);
    };
    if next > bottom {
        let insets = env
            .call_static_method(
                "android/graphics/Insets",
                "of",
                "(IIII)Landroid/graphics/Insets;",
                &[0.into(), 0.into(), 0.into(), next.into()],
            )?
            .l()?;
        let fraction = next as f32 / height as f32;
        env.call_method(
            controller,
            "setInsetsAndAlpha",
            "(Landroid/graphics/Insets;FF)V",
            &[(&insets).into(), 1f32.into(), fraction.into()],
        )?;
    }
    let driver = env
        .call_static_method(
            "android/view/Choreographer",
            "getInstance",
            "()Landroid/view/Choreographer;",
            &[],
        )?
        .l()?;
    env.call_method(
        driver,
        "postFrameCallback",
        "(Landroid/view/Choreographer$FrameCallback;)V",
        &[listener.into()],
    )?;
    Ok(true)
}

// API 30. A quick exit can remove the editor before the keyboard is ready.
fn advance(env: &mut JNIEnv, listener: &Obj, controller: &Obj, elapsed: i64) -> Result {
    if !env.call_method(controller, "isReady", "()Z", &[])?.z()? {
        return Ok(());
    }
    let editor = editor(env, listener)?;
    let show = !editor.is_null() && ui::keyboard_target(env, &editor)?;
    if show {
        match frame(env, listener, controller, elapsed) {
            Ok(true) => return Ok(()),
            Ok(false) => (),
            Err(err) => bridge::report(env, "keyboard frame", Some(&err)),
        }
    }
    env.call_method(controller, "finish", "(Z)V", &[show.into()])?;
    env.set_field(listener, "imeShown", "Z", show.into())
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_parem_launcher_rust_Keyboard_onReady(
    env: JNIEnv,
    listener: Obj,
    controller: Obj,
    _types: i32,
) {
    bridge::guard(env, "keyboard ready", |env| {
        // Choreographer frame times use the same time base. A stalled
        // frame should catch up, never restart an 80 ms animation.
        let start = env
            .call_static_method("java/lang/System", "nanoTime", "()J", &[])?
            .j()?;
        env.set_field(&listener, "imeStart", "J", start.into())?;
        env.set_field(
            &listener,
            "imeController",
            "Landroid/view/WindowInsetsAnimationController;",
            (&controller).into(),
        )?;
        advance(env, &listener, &controller, 0)
    });
}

#[unsafe(no_mangle)]
pub extern "system" fn Java_com_parem_launcher_rust_Keyboard_doFrame(
    env: JNIEnv,
    listener: Obj,
    now: i64,
) {
    bridge::guard(env, "keyboard motion", |env| {
        // onCancelled and onFinished clear the reference. Never reopen on Back.
        let controller = env
            .get_field(
                &listener,
                "imeController",
                "Landroid/view/WindowInsetsAnimationController;",
            )?
            .l()?;
        if controller.is_null() {
            return Ok(());
        }
        let start = env.get_field(&listener, "imeStart", "J")?.j()?;
        advance(env, &listener, &controller, now.saturating_sub(start))
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn first_frame_shows_the_keys_and_a_late_frame_finishes() {
        assert_eq!(rise(0, 800, -1, 80), Some(700));
        assert_eq!(rise(0, 800, 0, 80), Some(700));
        assert_eq!(rise(700, 800, 40, 80), Some(775));
        assert_eq!(rise(790, 800, 40, 80), Some(790));
        assert_eq!(rise(790, 800, 80, 80), None);
        assert_eq!(rise(700, 800, 160, 80), None);
    }

    #[test]
    fn skip_motion_if_disabled_floating_or_already_open() {
        assert_eq!(rise(0, 800, 0, 0), None);
        assert_eq!(rise(0, 0, 0, 80), None);
        assert_eq!(rise(900, 900, 0, 80), None);
        assert_eq!(rise(901, 900, 0, 80), None);
    }
}
