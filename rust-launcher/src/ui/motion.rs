//! Android animates views at the system speed. Only manual frame callbacks
//! and cleanup deadlines need to multiply by the duration scale.
use crate::{Obj, Result, Ui};

impl<'j> Ui<'_, 'j> {
    const FEEDBACK_MS: i64 = 80;

    pub(crate) fn feedback_duration(scale: f32) -> i64 {
        (Self::FEEDBACK_MS as f32 * scale.clamp(0., 10.)).round() as i64
    }

    pub(crate) fn animators_enabled(&mut self) -> Result<bool> {
        self.env
            .call_static_method(
                "android/animation/ValueAnimator",
                "areAnimatorsEnabled",
                "()Z",
                &[],
            )?
            .z()
    }

    /// Nothing may slide or fade on e-ink, or when the user turned any system animation off.
    pub(crate) fn still(&mut self) -> Result<bool> {
        Ok(self.motion_scale()? == 0.)
    }

    /// Framework animators use this scale automatically. A frame callback
    /// needs it explicitly, including the zero that disables motion.
    pub(crate) fn motion_scale(&mut self) -> Result<f32> {
        if self.state.eink {
            return Ok(0.);
        }
        let resolver = self
            .env
            .call_method(
                self.activity,
                "getContentResolver",
                "()Landroid/content/ContentResolver;",
                &[],
            )?
            .l()?;
        let mut scale = |key| -> Result<f32> {
            let key = self.js(key)?;
            self.env
                .call_static_method(
                    "android/provider/Settings$Global",
                    "getFloat",
                    "(Landroid/content/ContentResolver;Ljava/lang/String;F)F",
                    &[(&resolver).into(), (&key).into(), 1f32.into()],
                )?
                .f()
        };
        if scale("window_animation_scale")? == 0. || scale("transition_animation_scale")? == 0. {
            return Ok(0.);
        }
        scale("animator_duration_scale")
    }

    fn animator(&mut self, view: &Obj) -> Result<Obj<'j>> {
        self.env
            .call_method(
                view,
                "animate",
                "()Landroid/view/ViewPropertyAnimator;",
                &[],
            )?
            .l()
    }

    pub(crate) fn fade_to(&mut self, view: &Obj, alpha: f32) -> Result {
        let animator = self.animator(view)?;
        self.env.call_method(
            &animator,
            "alpha",
            "(F)Landroid/view/ViewPropertyAnimator;",
            &[alpha.into()],
        )?;
        self.start_feedback(animator)
    }

    /// None until the first horizontal move, then cache the motion setting
    /// for the gesture. Avoid a Settings lookup for every MotionEvent.
    pub(crate) fn follow_page(
        &mut self,
        id: i32,
        motion: Option<bool>,
        x: f32,
    ) -> Result<Option<bool>> {
        if motion == Some(false) || (motion.is_none() && x == 0.) {
            return Ok(motion);
        }
        if motion.is_none() && self.still()? {
            return Ok(Some(false));
        }
        let view = self.find(id)?;
        if !view.is_null() {
            if motion.is_none() {
                let animator = self.animator(&view)?;
                self.env.call_method(animator, "cancel", "()V", &[])?;
            }
            self.env
                .call_method(view, "setTranslationX", "(F)V", &[x.into()])?;
        }
        Ok(Some(true))
    }

    pub(crate) fn arrive(&mut self, id: i32, left: bool) -> Result {
        if self.still()? {
            return Ok(());
        }
        let view = self.find(id)?;
        if view.is_null() {
            return Ok(());
        }
        let x = self.dp(if left { 24 } else { -24 }) as f32;
        self.env
            .call_method(&view, "setTranslationX", "(F)V", &[x.into()])?;
        let animator = self.animator(&view)?;
        self.env.call_method(
            &animator,
            "translationX",
            "(F)Landroid/view/ViewPropertyAnimator;",
            &[0f32.into()],
        )?;
        self.start_feedback(animator)
    }

    pub(crate) fn settle_y(&mut self, view: &Obj) -> Result {
        let animator = self.animator(view)?;
        self.env.call_method(
            &animator,
            "translationY",
            "(F)Landroid/view/ViewPropertyAnimator;",
            &[0f32.into()],
        )?;
        self.start_feedback(animator)
    }

    fn start_feedback(&mut self, animator: Obj) -> Result {
        self.env.call_method(
            &animator,
            "setDuration",
            "(J)Landroid/view/ViewPropertyAnimator;",
            &[Self::FEEDBACK_MS.into()],
        )?;
        let curve =
            self.env
                .new_object("android/view/animation/DecelerateInterpolator", "()V", &[])?;
        self.env.call_method(
            &animator,
            "setInterpolator",
            "(Landroid/animation/TimeInterpolator;)Landroid/view/ViewPropertyAnimator;",
            &[(&curve).into()],
        )?;
        self.env.call_method(animator, "start", "()V", &[])?.v()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn manual_cleanup_tracks_the_android_animator_scale() {
        for (scale, duration) in [
            (-1., 0),
            (0., 0),
            (0.5, 40),
            (1., 80),
            (2., 160),
            (10., 800),
            (20., 800),
        ] {
            assert_eq!(Ui::feedback_duration(scale), duration);
        }
    }

    #[test]
    fn menu_and_time_picker_enter_together_without_a_blank_first_frame() {
        for xml in [
            include_str!("../../res/anim/sheet_rust_enter.xml"),
            include_str!("../../res/anim/time_rust_enter.xml"),
        ] {
            assert!(xml.contains(&format!(r#"android:duration="{}""#, Ui::FEEDBACK_MS)));
            assert!(!xml.contains("android:startOffset"));
            assert!(xml.contains(r#"android:fromAlpha="0.9""#));
            assert!(xml.contains(r#"android:toAlpha="1.0""#));
        }
    }
}
