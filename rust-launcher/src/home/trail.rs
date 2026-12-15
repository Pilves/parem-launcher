//! Allocate a translucent drawing surface only once a stroke has left the
//! letter threshold. Reuse it for each additional MotionEvent in that stroke.
use super::OVERLAY;
use crate::{Obj, Result, Ui};
use jni::objects::{GlobalRef, JValue, WeakRef};

pub(super) struct Ink {
    // A stroke can be interrupted by navigation. Never pin the old Home tree.
    overlay: WeakRef,
    canvas: GlobalRef,
    paint: GlobalRef,
}

// One megapixel keeps a trail near 4 MiB even on tablets or external screens.
fn dimensions(width: i32, height: i32) -> (i32, i32) {
    let factor = (1_048_576.0 / (f64::from(width) * f64::from(height)))
        .sqrt()
        .min(1.0);
    (
        ((f64::from(width) * factor) as i32).max(1),
        ((f64::from(height) * factor) as i32).max(1),
    )
}

fn create(ui: &mut Ui, overlay: &Obj) -> Result<Ink> {
    let target = ui
        .env
        .new_weak_ref(overlay)?
        .ok_or(jni::errors::Error::NullPtr("gesture overlay"))?;
    let width = ui
        .env
        .call_method(overlay, "getWidth", "()I", &[])?
        .i()?
        .max(1);
    let height = ui
        .env
        .call_method(overlay, "getHeight", "()I", &[])?
        .i()?
        .max(1);
    let (w, h) = dimensions(width, height);
    let location = ui.env.new_int_array(2)?;
    ui.env.call_method(
        overlay,
        "getLocationOnScreen",
        "([I)V",
        &[JValue::Object(&location)],
    )?;
    let mut origin = [0; 2];
    ui.env.get_int_array_region(location, 0, &mut origin)?;
    let config = ui
        .env
        .get_static_field(
            "android/graphics/Bitmap$Config",
            "ARGB_8888",
            "Landroid/graphics/Bitmap$Config;",
        )?
        .l()?;
    let bitmap = ui
        .env
        .call_static_method(
            "android/graphics/Bitmap",
            "createBitmap",
            "(IILandroid/graphics/Bitmap$Config;)Landroid/graphics/Bitmap;",
            &[w.into(), h.into(), (&config).into()],
        )?
        .l()?;
    let canvas = ui.env.new_object(
        "android/graphics/Canvas",
        "(Landroid/graphics/Bitmap;)V",
        &[(&bitmap).into()],
    )?;
    ui.env.call_method(
        &canvas,
        "scale",
        "(FF)V",
        &[
            (w as f32 / width as f32).into(),
            (h as f32 / height as f32).into(),
        ],
    )?;
    ui.env.call_method(
        &canvas,
        "translate",
        "(FF)V",
        &[(-(origin[0] as f32)).into(), (-(origin[1] as f32)).into()],
    )?;
    let paint = ui
        .env
        .new_object("android/graphics/Paint", "(I)V", &[1.into()])?;
    ui.env
        .call_method(&paint, "setColor", "(I)V", &[ui.state.fg.into()])?;
    ui.env
        .call_method(&paint, "setAlpha", "(I)V", &[102.into()])?;
    ui.env.call_method(
        &paint,
        "setStrokeWidth",
        "(F)V",
        &[(ui.dp(3) as f32).into()],
    )?;
    let cap = ui
        .env
        .get_static_field(
            "android/graphics/Paint$Cap",
            "ROUND",
            "Landroid/graphics/Paint$Cap;",
        )?
        .l()?;
    ui.env.call_method(
        &paint,
        "setStrokeCap",
        "(Landroid/graphics/Paint$Cap;)V",
        &[(&cap).into()],
    )?;
    let fit = ui
        .env
        .get_static_field(
            "android/widget/ImageView$ScaleType",
            "FIT_XY",
            "Landroid/widget/ImageView$ScaleType;",
        )?
        .l()?;
    ui.env.call_method(
        overlay,
        "setScaleType",
        "(Landroid/widget/ImageView$ScaleType;)V",
        &[(&fit).into()],
    )?;
    ui.env.call_method(
        overlay,
        "setImageBitmap",
        "(Landroid/graphics/Bitmap;)V",
        &[(&bitmap).into()],
    )?;
    Ok(Ink {
        overlay: target,
        canvas: ui.env.new_global_ref(canvas)?,
        paint: ui.env.new_global_ref(paint)?,
    })
}

pub(super) fn extend(ui: &mut Ui, history: usize) -> Result {
    let first = ui.state.home.touch.ink.is_none();
    if first {
        let overlay = ui.find(OVERLAY)?;
        if overlay.is_null() {
            return Ok(());
        }
        let ink = create(ui, &overlay)?;
        ui.state.home.touch.ink = Some(ink);
    }
    let touch = &ui.state.home.touch;
    let Some(ink) = &touch.ink else {
        return Ok(());
    };
    let Some(overlay) = ink.overlay.upgrade_local(ui.env)? else {
        return Ok(());
    };
    let points = touch.trail_points(first, history);
    for edge in points.windows(4).step_by(2) {
        ui.env.call_method(
            &ink.canvas,
            "drawLine",
            "(FFFFLandroid/graphics/Paint;)V",
            &[
                (edge[0] as f32).into(),
                (edge[1] as f32).into(),
                (edge[2] as f32).into(),
                (edge[3] as f32).into(),
                JValue::Object(ink.paint.as_obj()),
            ],
        )?;
    }
    ui.env.call_method(&overlay, "invalidate", "()V", &[])?;
    Ok(())
}

pub(super) fn clear(ui: &mut Ui) -> Result {
    let Some(ink) = ui.state.home.touch.ink.take() else {
        return Ok(());
    };
    let Some(overlay) = ink.overlay.upgrade_local(ui.env)? else {
        return Ok(());
    };
    let animation = ui
        .env
        .call_method(
            &overlay,
            "animate",
            "()Landroid/view/ViewPropertyAnimator;",
            &[],
        )?
        .l()?;
    ui.env.call_method(animation, "cancel", "()V", &[])?;
    ui.env
        .call_method(&overlay, "setAlpha", "(F)V", &[1f32.into()])?;
    ui.env.call_method(
        &overlay,
        "setImageDrawable",
        "(Landroid/graphics/drawable/Drawable;)V",
        &[JValue::Object(&Obj::null())],
    )?;
    Ok(())
}

pub(super) fn reject(ui: &mut Ui) -> Result {
    let Some(ink) = &ui.state.home.touch.ink else {
        return Ok(());
    };
    let Some(overlay) = ink.overlay.upgrade_local(ui.env)? else {
        ui.state.home.touch.ink = None;
        return Ok(());
    };
    if ui.state.eink
        || !ui
            .env
            .call_static_method(
                "android/animation/ValueAnimator",
                "areAnimatorsEnabled",
                "()Z",
                &[],
            )?
            .z()?
    {
        return clear(ui);
    }
    let animation = ui
        .env
        .call_method(
            &overlay,
            "animate",
            "()Landroid/view/ViewPropertyAnimator;",
            &[],
        )?
        .l()?;
    ui.env.call_method(
        &animation,
        "alpha",
        "(F)Landroid/view/ViewPropertyAnimator;",
        &[0f32.into()],
    )?;
    ui.env.call_method(
        &animation,
        "setDuration",
        "(J)Landroid/view/ViewPropertyAnimator;",
        &[150i64.into()],
    )?;
    ui.env.call_method(&animation, "start", "()V", &[])?;
    let serial = ui.state.home.touch.serial;
    ui.after(150, move |ui| {
        if ui.state.home.touch.serial == serial {
            clear(ui)?;
        }
        Ok(())
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn large_drawing_surfaces_preserve_aspect_with_bounded_memory() {
        assert_eq!(dimensions(640, 480), (640, 480));
        let (w, h) = dimensions(3840, 2160);
        assert!(w * h <= 1_048_576 && (w * 9 - h * 16).abs() <= 16);
    }
}
