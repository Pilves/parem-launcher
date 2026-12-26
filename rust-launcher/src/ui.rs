//! Android Views assembled from Rust. Dimensions passed to add/weight are
//! pixels, and spacing, tap targets and type sizes use Android dp and sp.
mod dialog;
mod motion;
mod style;
pub(crate) use style::Look;

use crate::{MATCH, Obj, Page, Result, Ui, WRAP, bridge};
use jni::{
    JNIEnv,
    objects::{JObjectArray, JString, JValue},
};

// A widget search field is in a separate window. The activity must
// continue to measure Home against the space it has after that sheet closes.
const HOME_FRAME: i32 = 1007;
const BARS_AND_CUTOUT: i32 = 0x87;
pub(super) const KEYBOARD: i32 = 0x08;

pub(super) fn keyboard_target(env: &mut JNIEnv, view: &Obj) -> Result<bool> {
    Ok(env.call_method(view, "isFocused", "()Z", &[])?.z()?
        && env.call_method(view, "hasWindowFocus", "()Z", &[])?.z()?)
}

fn frame_insets(id: i32) -> i32 {
    if id == HOME_FRAME {
        BARS_AND_CUTOUT
    } else {
        BARS_AND_CUTOUT | KEYBOARD
    }
}

fn resource_id<'j>(
    env: &mut JNIEnv<'j>,
    activity: &Obj,
    package: &str,
    key: &str,
    kind: &str,
) -> Result<(Obj<'j>, i32)> {
    let res = env
        .call_method(
            activity,
            "getResources",
            "()Landroid/content/res/Resources;",
            &[],
        )?
        .l()?;
    let k = env.new_string(key)?;
    let t = env.new_string(kind)?;
    let p = env.new_string(package)?;
    let id = env
        .call_method(
            &res,
            "getIdentifier",
            "(Ljava/lang/String;Ljava/lang/String;Ljava/lang/String;)I",
            &[(&k).into(), (&t).into(), (&p).into()],
        )?
        .i()?;
    Ok((res, id))
}

impl<'j> Ui<'_, 'j> {
    pub fn js(&self, s: &str) -> Result<Obj<'j>> {
        Ok(self.env.new_string(s)?.into())
    }
    pub fn str(&mut self, v: &Obj) -> Result<String> {
        bridge::to_string(self.env, v)
    }
    pub fn dp(&self, value: i32) -> i32 {
        (value as f32 * self.state.density).round() as i32
    }
    pub fn s(&mut self, key: &str) -> String {
        if let Some(value) = self.state.strings.get(key) {
            return value.clone();
        }
        match self.resource(key) {
            Ok(Some(value)) => {
                self.state.strings.insert(key.to_owned(), value.clone());
                value
            }
            Ok(None) => key.to_owned(),
            Err(err) => {
                bridge::report(self.env, "string resource", Some(&err));
                key.to_owned()
            }
        }
    }
    fn resource(&mut self, key: &str) -> Result<Option<String>> {
        let package = &self.state.package;
        let activity = self.activity;
        self.env.with_local_frame(12, |env| {
            let (res, id) = resource_id(env, activity, package, key, "string")?;
            if id == 0 {
                return Ok(None);
            }
            let s = env
                .call_method(&res, "getString", "(I)Ljava/lang/String;", &[id.into()])?
                .l()?;
            let text = JString::from(s);
            Ok(Some(env.get_string(&text)?.into()))
        })
    }

    /// Android resolves a whole set of localized resource references in
    /// one call. Missing entries fall through to the usual single-key path.
    pub(crate) fn cache_strings<I: Iterator<Item = &'static str>>(
        &mut self,
        array: &str,
        keys: fn() -> I,
    ) -> Result {
        if keys().all(|key| self.state.strings.contains_key(key)) {
            return Ok(());
        }
        let (resources, id) =
            resource_id(self.env, self.activity, &self.state.package, array, "array")?;
        if id == 0 {
            return Ok(());
        }
        let values = JObjectArray::from(
            self.env
                .call_method(
                    resources,
                    "getStringArray",
                    "(I)[Ljava/lang/String;",
                    &[id.into()],
                )?
                .l()?,
        );
        if self.env.get_array_length(&values)? as usize != keys().count() {
            return Ok(());
        }
        for (i, key) in keys().enumerate() {
            if self.state.strings.contains_key(key) {
                continue;
            }
            let value = self.env.get_object_array_element(&values, i as i32)?;
            if !value.is_null() {
                let value = self.env.auto_local(JString::from(value));
                self.state
                    .strings
                    .insert(key.to_owned(), self.env.get_string(&value)?.into());
            }
        }
        Ok(())
    }

    pub fn view(&mut self, class: &str) -> Result<Obj<'j>> {
        self.env.new_object(
            class,
            "(Landroid/content/Context;)V",
            &[self.activity.into()],
        )
    }
    pub fn row(&mut self) -> Result<Obj<'j>> {
        self.view("android/widget/LinearLayout")
    }
    pub fn column(&mut self) -> Result<Obj<'j>> {
        let v = self.row()?;
        self.env
            .call_method(&v, "setOrientation", "(I)V", &[1.into()])?;
        Ok(v)
    }
    pub fn text(&mut self, text: &str, sp: f32) -> Result<Obj<'j>> {
        self.text_view(text, sp, self.state.bindings.in_dialog())
    }
    pub fn title(&mut self, text: &str, sp: f32) -> Result<Obj<'j>> {
        self.text_view(text, sp, true)
    }
    fn text_view(&mut self, text: &str, sp: f32, title: bool) -> Result<Obj<'j>> {
        let v = self.view("android/widget/TextView")?;
        self.apply_font(&v, sp, title)?;
        self.set_text(&v, text)?;
        Ok(v)
    }
    pub fn edit(&mut self, hint: &str, initial: &str) -> Result<Obj<'j>> {
        self.edit_with_input(hint, initial, 18., None)
    }
    pub(crate) fn edit_with_input(
        &mut self,
        hint: &str,
        initial: &str,
        sp: f32,
        input_type: Option<i32>,
    ) -> Result<Obj<'j>> {
        let v = self.view("android/widget/EditText")?;
        if let Some(kind) = input_type {
            self.env
                .call_method(&v, "setInputType", "(I)V", &[kind.into()])?;
        }
        self.apply_type(&v, sp)?;
        crate::sheet::align_start(self, &v)?;
        self.env
            .call_method(&v, "setSingleLine", "(Z)V", &[true.into()])?;
        if !hint.is_empty() {
            let hint = self.js(hint)?;
            self.env.call_method(
                &v,
                "setHint",
                "(Ljava/lang/CharSequence;)V",
                &[(&hint).into()],
            )?;
        }
        self.env
            .call_method(&v, "setHintTextColor", "(I)V", &[self.state.muted.into()])?;
        self.env
            .call_method(&v, "setMinimumHeight", "(I)V", &[self.dp(48).into()])?;
        if !initial.is_empty() {
            self.set_text(&v, initial)?;
        }
        // Search fields keep an explicit caret even for a blank query.
        if !initial.is_empty() || input_type.is_some() {
            self.env.call_method(
                &v,
                "setSelection",
                "(I)V",
                &[(initial.encode_utf16().count() as i32).into()],
            )?;
        }
        Ok(v)
    }
    /// Open with the existing name selected in both the Home and drawer
    /// editors. Defer focus until the sheet is attached to its own window.
    pub fn rename_field(&mut self, id: i32, name: &str) -> Result<Obj<'j>> {
        let caption = self.s("app_menu_name");
        let field = self.edit(&caption, name)?;
        self.set_id(&field, id)?;
        self.describe(&field, &caption)?;
        self.env
            .call_method(&field, "setSelectAllOnFocus", "(Z)V", &[true.into()])?;
        self.env
            .call_method(&field, "setImeOptions", "(I)V", &[6.into()])?;
        self.after(0, move |ui| {
            let field = ui.find(id)?;
            if !field.is_null() {
                ui.focus(&field, true)?;
                ui.env.call_method(&field, "selectAll", "()V", &[])?;
            }
            Ok(())
        })?;
        Ok(field)
    }
    pub fn scroll(&mut self, child: &Obj) -> Result<Obj<'j>> {
        let scroll = self.view("android/widget/ScrollView")?;
        self.add(&scroll, child, MATCH, WRAP)?;
        Ok(scroll)
    }
    pub fn add(&mut self, parent: &Obj, child: &Obj, w: i32, h: i32) -> Result {
        self.env
            .call_method(
                parent,
                "addView",
                "(Landroid/view/View;II)V",
                &[child.into(), w.into(), h.into()],
            )?
            .v()
    }
    pub fn weight(&mut self, parent: &Obj, child: &Obj, w: i32, h: i32, weight: f32) -> Result {
        let lp = self.env.new_object(
            "android/widget/LinearLayout$LayoutParams",
            "(IIF)V",
            &[w.into(), h.into(), weight.into()],
        )?;
        self.env
            .call_method(
                parent,
                "addView",
                "(Landroid/view/View;Landroid/view/ViewGroup$LayoutParams;)V",
                &[child.into(), (&lp).into()],
            )?
            .v()
    }
    pub fn clear(&mut self, parent: &Obj) -> Result {
        self.env
            .call_method(parent, "removeAllViews", "()V", &[])?
            .v()
    }
    pub fn pad(&mut self, v: &Obj, l: i32, t: i32, r: i32, b: i32) -> Result {
        self.env
            .call_method(
                v,
                "setPaddingRelative",
                "(IIII)V",
                &[
                    self.dp(l).into(),
                    self.dp(t).into(),
                    self.dp(r).into(),
                    self.dp(b).into(),
                ],
            )?
            .v()
    }
    pub fn color(&mut self, v: &Obj, argb: i32) -> Result {
        self.env
            .call_method(v, "setTextColor", "(I)V", &[argb.into()])?
            .v()
    }
    pub fn background(&mut self, v: &Obj, argb: i32) -> Result {
        self.env
            .call_method(v, "setBackgroundColor", "(I)V", &[argb.into()])?
            .v()
    }
    pub fn gravity(&mut self, v: &Obj, gravity: i32) -> Result {
        self.env
            .call_method(v, "setGravity", "(I)V", &[gravity.into()])?
            .v()
    }
    pub fn set_id(&mut self, v: &Obj, id: i32) -> Result {
        self.env.call_method(v, "setId", "(I)V", &[id.into()])?.v()
    }
    pub fn set_text(&mut self, v: &Obj, text: &str) -> Result {
        let s = self.env.auto_local(self.js(text)?);
        self.env
            .call_method(
                v,
                "setText",
                "(Ljava/lang/CharSequence;)V",
                &[JValue::Object(&s)],
            )?
            .v()
    }
    pub fn describe(&mut self, v: &Obj, text: &str) -> Result {
        let s = self.js(text)?;
        self.env
            .call_method(
                v,
                "setContentDescription",
                "(Ljava/lang/CharSequence;)V",
                &[(&s).into()],
            )?
            .v()
    }
    pub fn find(&mut self, id: i32) -> Result<Obj<'j>> {
        for dialog in self.state.dialogs.iter().rev() {
            let v = self
                .env
                .call_method(
                    dialog,
                    "findViewById",
                    "(I)Landroid/view/View;",
                    &[id.into()],
                )?
                .l()?;
            if !v.is_null() {
                return Ok(v);
            }
        }
        self.env
            .call_method(
                self.activity,
                "findViewById",
                "(I)Landroid/view/View;",
                &[id.into()],
            )?
            .l()
    }
    pub fn toast(&mut self, text: &str) -> Result {
        let text = self.js(text)?;
        let toast = self
            .env
            .call_static_method(
                "android/widget/Toast",
                "makeText",
                "(Landroid/content/Context;Ljava/lang/CharSequence;I)Landroid/widget/Toast;",
                &[self.activity.into(), (&text).into(), 0.into()],
            )?
            .l()?;
        self.env.call_method(toast, "show", "()V", &[])?.v()
    }
    pub fn show(&mut self, content: &Obj) -> Result {
        let root = self.view("android/widget/FrameLayout")?;
        let bg = match self.state.page {
            Page::Home => self.wallpaper_background(),
            // Solid up to the edges: the root pads its content by the bars.
            Page::Onboarding => self.state.surface,
            _ => self.state.bg,
        };
        self.background(&root, bg)?;
        let listener = self.listener(0)?;
        self.env.call_method(
            &root,
            "setOnApplyWindowInsetsListener",
            "(Landroid/view/View$OnApplyWindowInsetsListener;)V",
            &[(&listener).into()],
        )?;
        self.add(&root, content, MATCH, MATCH)?;
        if self.state.page == Page::Home {
            self.set_id(&root, HOME_FRAME)?;
            self.install_lock_target(&root)?;
        }
        self.env.call_method(
            self.activity,
            "setContentView",
            "(Landroid/view/View;)V",
            &[(&root).into()],
        )?;
        self.env
            .call_method(&root, "requestApplyInsets", "()V", &[])?;
        self.system_bars()
    }
    pub fn focus(&mut self, view: &Obj, keyboard: bool) -> Result {
        if view.is_null() {
            return Ok(());
        }
        self.env.call_method(view, "requestFocus", "()Z", &[])?;
        self.state.pending_keyboard = None;
        if keyboard {
            self.defer_keyboard(view)?;
        }
        Ok(())
    }

    pub(crate) fn defer_keyboard(&mut self, view: &Obj) -> Result {
        let view = self.env.new_global_ref(view)?;
        if self.state.bindings.in_dialog() {
            // A sheet has its own window, independent of the activity.
            self.post_keyboard(view, 80)?;
        } else if self
            .env
            .call_method(&view, "hasWindowFocus", "()Z", &[])?
            .z()?
        {
            self.post_keyboard(view, 0)?;
        } else {
            // Cold restoration can take longer than any fixed delay.
            self.state.pending_keyboard = Some(view);
        }
        Ok(())
    }

    pub(crate) fn show_keyboard(&mut self, view: &Obj) -> Result<bool> {
        let ime = self.service("input_method")?;
        self.env
            .call_method(
                &ime,
                "showSoftInput",
                "(Landroid/view/View;I)Z",
                &[view.into(), 1.into()], // SHOW_IMPLICIT
            )?
            .z()
    }

    pub(crate) fn window_focused(&mut self) -> Result {
        if let Some(view) = self.state.pending_keyboard.take() {
            self.post_keyboard(view, 0)?;
        }
        // Android 10 forgets the hidden status bar while another window has focus.
        if self.state.sdk < 30 {
            self.system_bars()?;
        }
        Ok(())
    }

    // Android connects the editor to the IME at the end of window focus
    // dispatch. Wait one message and ignore replaced fields or paused screens.
    fn post_keyboard(&mut self, view: jni::objects::GlobalRef, delay: i64) -> Result {
        self.after(delay, move |ui| {
            if ui.state.resumed && keyboard_target(ui.env, view.as_obj())? {
                ui.show_keyboard(view.as_obj())?;
            }
            Ok(())
        })
    }

    pub fn hide_keyboard(&mut self) -> Result {
        self.state.pending_keyboard = None;
        let view = self
            .env
            .call_method(
                self.activity,
                "getCurrentFocus",
                "()Landroid/view/View;",
                &[],
            )?
            .l()?;
        if view.is_null() {
            return Ok(());
        }
        let token = self
            .env
            .call_method(&view, "getWindowToken", "()Landroid/os/IBinder;", &[])?
            .l()?;
        if !token.is_null() {
            let ime = self.service("input_method")?;
            self.env.call_method(
                &ime,
                "hideSoftInputFromWindow",
                "(Landroid/os/IBinder;I)Z",
                &[(&token).into(), 0.into()],
            )?;
        }
        Ok(())
    }
}

pub(super) fn insets(env: &mut JNIEnv, view: &Obj, insets: &Obj) -> Result {
    let id = env.call_method(view, "getId", "()I", &[])?.i()?;
    if id == crate::sheet::ROOT {
        return crate::sheet::insets(env, view, insets);
    }
    let sdk = env
        .get_static_field("android/os/Build$VERSION", "SDK_INT", "I")?
        .i()?;
    let edges = if sdk >= 30 {
        let safe = env
            .call_method(
                insets,
                "getInsets",
                "(I)Landroid/graphics/Insets;",
                &[frame_insets(id).into()],
            )?
            .l()?;
        let [l, t, r, b] =
            ["left", "top", "right", "bottom"].map(|edge| env.get_field(&safe, edge, "I")?.i());
        [l?, t?, r?, b?]
    } else {
        let left = env
            .call_method(insets, "getSystemWindowInsetLeft", "()I", &[])?
            .i()?;
        let top = env
            .call_method(insets, "getSystemWindowInsetTop", "()I", &[])?
            .i()?;
        let right = env
            .call_method(insets, "getSystemWindowInsetRight", "()I", &[])?
            .i()?;
        let mut bottom = env
            .call_method(insets, "getSystemWindowInsetBottom", "()I", &[])?
            .i()?;
        if id == HOME_FRAME && bottom > 0 {
            // Android 10 includes the keyboard in the system inset, but
            // DecorView can consume the stable inset before it reaches us.
            let root = env
                .call_method(
                    view,
                    "getRootWindowInsets",
                    "()Landroid/view/WindowInsets;",
                    &[],
                )?
                .l()?;
            if !root.is_null() {
                let bars = env
                    .call_method(&root, "getStableInsetBottom", "()I", &[])?
                    .i()?;
                bottom = bottom.min(bars);
            }
        }
        [left, top, right, bottom]
    };
    env.call_method(view, "setPadding", "(IIII)V", &edges.map(JValue::Int))?
        .v()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_home_ignores_the_keyboard_behind_an_editor_sheet() {
        assert_eq!(frame_insets(HOME_FRAME), BARS_AND_CUTOUT);
        assert_ne!(HOME_FRAME, crate::sheet::ROOT);
        assert_eq!(frame_insets(-1), BARS_AND_CUTOUT | KEYBOARD);
    }
}
