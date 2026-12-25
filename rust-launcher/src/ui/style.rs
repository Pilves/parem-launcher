use crate::{Obj, Result, Ui, apps, documents, home_rules, network};
use jni::objects::{GlobalRef, JObjectArray};

fn hisense(model: &str) -> bool {
    let model = model.to_uppercase();
    model.contains("TOUCH")
        || model.contains("HI READER")
        || model
            .split(|ch: char| !ch.is_alphanumeric() && ch != '_')
            .any(|s| matches!(s, "A5" | "A7" | "A9"))
}
fn scale(system: f32, choice: f32) -> f32 {
    const STEPS: [f32; 4] = [0.85, 1.0, 1.15, 1.3];
    let step = STEPS[home_rules::nearest_step(choice, &STEPS) as usize];
    let system = if system.is_finite() && system > 0.0 {
        system
    } else {
        1.0
    };
    home_rules::effective_scale(system, step, 0.85) / system
}

// A missing custom file and unknown legacy choices both use Light.
// The body font follows explicit choices, but Light only affects titles.
fn platform_faces(
    choice: i32,
    loaded: Option<i32>,
) -> Option<(&'static str, Option<&'static str>)> {
    if loaded == Some(choice) {
        return None;
    }
    Some(match choice {
        1 => ("sans-serif", None),
        2 => ("sans-serif-condensed", None),
        3 => ("serif", None),
        4 => ("monospace", None),
        _ => ("sans-serif-light", Some("sans-serif")),
    })
}

impl<'j> Ui<'_, 'j> {
    fn window(&mut self) -> Result<Obj<'j>> {
        self.env
            .call_method(self.activity, "getWindow", "()Landroid/view/Window;", &[])?
            .l()
    }
    fn build_info(&mut self, field: &str) -> Result<String> {
        let v = self
            .env
            .get_static_field("android/os/Build", field, "Ljava/lang/String;")?
            .l()?;
        apps::java_string(self.env, v)
    }
    fn eink(&mut self) -> Result<bool> {
        let brand = self.build_info("BRAND")?.to_lowercase();
        let manufacturer = self.build_info("MANUFACTURER")?.to_lowercase();
        match home_rules::eink_brand(&brand, &manufacturer) {
            1 => return Ok(true),
            2 if hisense(&self.build_info("MODEL")?) => return Ok(true),
            _ => {}
        }
        let wm = self.service("window")?;
        let display = self
            .env
            .call_method(&wm, "getDefaultDisplay", "()Landroid/view/Display;", &[])?
            .l()?;
        let modes = JObjectArray::from(
            self.env
                .call_method(
                    &display,
                    "getSupportedModes",
                    "()[Landroid/view/Display$Mode;",
                    &[],
                )?
                .l()?,
        );
        let mut max = 0.0f32;
        for i in 0..self.env.get_array_length(&modes)? {
            let mode = self.env.get_object_array_element(&modes, i)?;
            let mode = self.env.auto_local(mode);
            max = max.max(
                self.env
                    .call_method(&mode, "getRefreshRate", "()F", &[])?
                    .f()?,
            );
        }
        Ok(max > 0.0 && max <= 10.0)
    }
    pub(crate) fn configure_window(&mut self) -> Result {
        let res = self
            .env
            .call_method(
                self.activity,
                "getResources",
                "()Landroid/content/res/Resources;",
                &[],
            )?
            .l()?;
        let metrics = self
            .env
            .call_method(
                &res,
                "getDisplayMetrics",
                "()Landroid/util/DisplayMetrics;",
                &[],
            )?
            .l()?;
        self.state.density = self.env.get_field(&metrics, "density", "F")?.f()?;
        self.state.width = self.env.get_field(&metrics, "widthPixels", "I")?.i()?;
        self.state.height = self.env.get_field(&metrics, "heightPixels", "I")?.i()?;
        self.state.eink = self.eink()?;
        let window = self.window()?;
        if self.state.sdk >= 30 {
            self.env.call_method(
                &window,
                "setDecorFitsSystemWindows",
                "(Z)V",
                &[false.into()],
            )?;
        }
        // A restored drawer can be the first window. ALWAYS_HIDDEN here
        // would race its explicit request when the activity gets focus.
        const ADJUST_RESIZE: i32 = 0x10;
        const ALWAYS_HIDDEN: i32 = 3;
        let mode =
            if self.state.page == crate::Page::Drawer && self.boolean("AUTO_SHOW_KEYBOARD", true) {
                ADJUST_RESIZE
            } else {
                ADJUST_RESIZE | ALWAYS_HIDDEN
            };
        self.env
            .call_method(&window, "setSoftInputMode", "(I)V", &[mode.into()])?;
        let config = self
            .env
            .call_method(
                &res,
                "getConfiguration",
                "()Landroid/content/res/Configuration;",
                &[],
            )?
            .l()?;
        self.state.night_mode = self.env.get_field(&config, "uiMode", "I")?.i()? & 0x30;
        self.state.system_scale = self.env.get_field(&config, "fontScale", "F")?.f()?;
        self.state.platform_font = None;
        let smallest = self
            .env
            .get_field(&config, "smallestScreenWidthDp", "I")?
            .i()?;
        // A fold can cross the tablet boundary without recreating the Activity.
        self.state.tablet = smallest >= 600;
        let orientation = if self.state.tablet { -1 } else { 1 };
        let previous = self
            .env
            .call_method(self.activity, "getRequestedOrientation", "()I", &[])?
            .i()?;
        if orientation != previous {
            self.env.call_method(
                self.activity,
                "setRequestedOrientation",
                "(I)V",
                &[orientation.into()],
            )?;
        }
        Ok(())
    }

    pub(crate) fn system_bars(&mut self) -> Result {
        let hide = !self.boolean("STATUS_BAR", false);
        let window = self.window()?;
        if self.state.sdk >= 30 {
            let controller = self
                .env
                .call_method(
                    &window,
                    "getInsetsController",
                    "()Landroid/view/WindowInsetsController;",
                    &[],
                )?
                .l()?;
            if !controller.is_null() {
                self.env.call_method(
                    &controller,
                    if hide { "hide" } else { "show" },
                    "(I)V",
                    &[1.into()],
                )?;
                // LIGHT_STATUS_BARS | LIGHT_NAVIGATION_BARS
                self.env.call_method(
                    &controller,
                    "setSystemBarsAppearance",
                    "(II)V",
                    &[if self.state.dark { 0 } else { 24 }.into(), 24.into()],
                )?;
                self.env
                    .call_method(&controller, "setSystemBarsBehavior", "(I)V", &[2.into()])?;
            }
        } else {
            let decor = self
                .env
                .call_method(&window, "getDecorView", "()Landroid/view/View;", &[])?
                .l()?;
            let flags = 0x700 | if hide { 4 } else { 0 } | if self.state.dark { 0 } else { 0x2010 };
            self.env
                .call_method(&decor, "setSystemUiVisibility", "(I)V", &[flags.into()])?;
        }
        Ok(())
    }
    pub(crate) fn update_style(&mut self) -> Result {
        self.state.scale = scale(self.state.system_scale, self.float("TEXT_SIZE_SCALE", 1.0));
        // E-ink starts light. Storing that once, also after an import without
        // a theme, lets the jobs, the theme sheet and export agree on Dark as
        // the fallback for everything else.
        if self.state.eink && !self.has("APP_THEME") {
            self.set_int("APP_THEME", 1)?;
        }
        let dark = network::theme(self)?.unwrap_or_else(|| match self.int("APP_THEME", 2) {
            1 => false,
            2 => true,
            _ => self.state.night_mode == 0x20,
        });
        let (fg, muted, accent, surface, scrim): (u32, u32, u32, u32, u32) = if self.state.eink {
            if dark {
                (0xffffffff, 0xffffffff, 0xffffffff, 0xff000000, 0xff000000)
            } else {
                (0xff000000, 0xff000000, 0xff000000, 0xffffffff, 0xffffffff)
            }
        } else if dark {
            (0xffece9e3, 0xffb9b4aa, 0xff8ed3bd, 0xff151412, 0xe6151412)
        } else {
            (0xff1c1b18, 0xff56534c, 0xff1e6b59, 0xfff7f5f0, 0xe6f7f5f0)
        };
        self.control_theme(dark)?;
        self.state.dark = dark;
        self.state.fg = fg as i32;
        self.state.muted = muted as i32;
        self.state.accent = accent as i32;
        self.state.surface = surface as i32;
        self.state.bg = scrim as i32;
        let choice = self.int("FONT_CHOICE", i32::from(self.boolean("BOLD_FONT", false)));
        // Check the file stamp even when we drew the fallback last time.
        if choice == 5
            && let Some(font) = documents::font(self)?
        {
            self.state.platform_font = None;
            self.state.body_font = Some(font.clone());
            self.state.font = Some(font);
        } else if let Some((title, body)) = platform_faces(choice, self.state.platform_font) {
            let title = self.typeface(title)?;
            let body = match body {
                Some(family) => self.typeface(family)?,
                None => title.clone(),
            };
            self.state.font = Some(title);
            self.state.body_font = Some(body);
            self.state.platform_font = Some(choice);
        }
        Ok(())
    }
    /// Fields, lists and pickers take their colours from the activity theme.
    /// Android ignores a theme that is already set.
    fn control_theme(&mut self, dark: bool) -> Result {
        let name = if dark {
            "LauncherTheme"
        } else {
            "LauncherThemeLight"
        };
        let (_, id) =
            super::resource_id(self.env, self.activity, &self.state.package, name, "style")?;
        self.env
            .call_method(self.activity, "setTheme", "(I)V", &[id.into()])?
            .v()
    }
    fn typeface(&mut self, family: &str) -> Result<GlobalRef> {
        let family = self.js(family)?;
        let face = self
            .env
            .call_static_method(
                "android/graphics/Typeface",
                "create",
                "(Ljava/lang/String;I)Landroid/graphics/Typeface;",
                &[(&family).into(), 0.into()],
            )?
            .l()?;
        self.env.new_global_ref(face)
    }
    pub(crate) fn sample_face(&mut self, choice: i32) -> Result<GlobalRef> {
        let (family, _) = platform_faces(choice, None).unwrap();
        self.typeface(family)
    }
    pub(crate) fn apply_type(&mut self, v: &Obj, sp: f32) -> Result {
        self.apply_font(v, sp, true)
    }
    pub(super) fn apply_font(&mut self, v: &Obj, sp: f32, title: bool) -> Result {
        self.color(v, self.state.fg)?;
        self.env
            .call_method(v, "setTextSize", "(F)V", &[(sp * self.state.scale).into()])?;
        let face = if title {
            &self.state.font
        } else {
            &self.state.body_font
        };
        if let Some(face) = face {
            self.env.call_method(
                v,
                "setTypeface",
                "(Landroid/graphics/Typeface;)V",
                &[face.as_obj().into()],
            )?;
        }
        Ok(())
    }
    pub(super) fn wallpaper_background(&self) -> i32 {
        if self.state.eink {
            return self.state.surface;
        }
        if self.boolean("DIM_WALLPAPER", self.boolean("DAILY_WALLPAPER", false)) {
            if self.state.dark {
                0x66000000
            } else {
                0x66ffffff
            }
        } else {
            0
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reuse_only_the_matching_platform_faces_until_reconfiguration() {
        let light = Some(("sans-serif-light", Some("sans-serif")));
        assert_eq!(platform_faces(0, None), light);
        assert_eq!(platform_faces(0, Some(0)), None);
        assert_eq!(platform_faces(1, Some(0)), Some(("sans-serif", None)));
        assert_eq!(platform_faces(3, Some(1)), Some(("serif", None)));
        assert_eq!(platform_faces(3, Some(3)), None);
        assert_eq!(platform_faces(3, None), Some(("serif", None)));
        assert_eq!(platform_faces(5, None), light);
        assert_eq!(platform_faces(-1, None), light);
    }
    #[test]
    fn relative_scale_keeps_the_system_preference() {
        assert_eq!(scale(1.0, 1.15), 1.15);
        assert_eq!(scale(2.5, 1.3), 1.0);
        assert_eq!(scale(0.85, 0.85), 1.0);
        assert_eq!(scale(1.0, 0.99), 1.0);
    }
    #[test]
    fn mixed_manufacturers_do_not_force_monochrome() {
        assert!(hisense("Hisense A7"));
        assert!(!hisense("Hisense A70"));
        assert!(hisense("Hisense Hi Reader"));
    }
}
