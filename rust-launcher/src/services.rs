//! Opt-in Android services. Permission state always comes from Android,
//! independently of the preferences exported or imported by the launcher.
mod keys;
mod listener;
mod lock;
mod quiet;

use crate::{Dismiss, Obj, Result, Ui, apps::java_string, bridge};
use jni::JNIEnv;
pub(crate) use listener::apps_changed;
pub(crate) use lock::request_admin;
pub(crate) use quiet::sync_import;

/// True once after the quiet list gained or lost an item.
pub(crate) fn held_changed() -> bool {
    listener::take_changed()
}

#[derive(Default)]
pub(crate) struct State {
    lock_prompt: bool,
    admin_revert: Option<Dismiss>,
    /// When Home counts the held items again, as the first of them is due.
    recount: Option<i64>,
}

/// Full builds explain Android's extra step for sideloaded apps wherever
/// the launcher asks for accessibility or notification-listener access.
pub(crate) fn access_text(ui: &mut Ui, key: &str, _separator: &str) -> String {
    let text = ui.s(key);
    #[cfg(feature = "full")]
    if ui.state.sdk >= 33 {
        return format!("{text}{_separator}{}", ui.s("lock_consent_restricted"));
    }
    text
}

/// A lock disclosure must not survive its screen going to the background.
pub(crate) fn stop(ui: &mut Ui) -> Result {
    if ui.state.services.lock_prompt {
        ui.dismiss()?;
    }
    Ok(())
}

pub(crate) fn service_result(ui: &mut Ui, request: i32, result: i32, _data: &Obj) -> Result<bool> {
    if request != lock::ADMIN_REQUEST {
        return Ok(false);
    }
    if let Some(revert) = ui.state.services.admin_revert.take()
        && result != -1
    {
        revert(ui)?;
    }
    ui.refresh()?;
    Ok(true)
}

fn component<'j>(env: &mut JNIEnv<'j>, ctx: &Obj, class: &str) -> Result<Obj<'j>> {
    let name = env.new_string(class)?;
    env.new_object(
        "android/content/ComponentName",
        "(Landroid/content/Context;Ljava/lang/String;)V",
        &[ctx.into(), (&name).into()],
    )
}

fn service<'j>(env: &mut JNIEnv<'j>, ctx: &Obj, name: &str) -> Result<Obj<'j>> {
    let key = env.new_string(name)?;
    env.call_method(
        ctx,
        "getSystemService",
        "(Ljava/lang/String;)Ljava/lang/Object;",
        &[(&key).into()],
    )?
    .l()
}

fn package_name(env: &mut JNIEnv, context: &Obj) -> Result<String> {
    let package = env
        .call_method(context, "getPackageName", "()Ljava/lang/String;", &[])?
        .l()?;
    java_string(env, package)
}

fn resource(env: &mut JNIEnv, context: &Obj, key: &str) -> Result<String> {
    let resources = env
        .call_method(
            context,
            "getResources",
            "()Landroid/content/res/Resources;",
            &[],
        )?
        .l()?;
    let package = env
        .call_method(context, "getPackageName", "()Ljava/lang/String;", &[])?
        .l()?;
    let kind = env.new_string("string")?;
    let name = env.new_string(key)?;
    let id = env
        .call_method(
            &resources,
            "getIdentifier",
            "(Ljava/lang/String;Ljava/lang/String;Ljava/lang/String;)I",
            &[(&name).into(), (&kind).into(), (&package).into()],
        )?
        .i()?;
    let value = env
        .call_method(
            &resources,
            "getString",
            "(I)Ljava/lang/String;",
            &[id.into()],
        )?
        .l()?;
    java_string(env, value)
}

// Like SystemActions.kt, ask the status-bar service for the optional
// expandNotificationsPanel method. No hidden-API exemption is requested.
// Some Android builds do not offer it to launchers at all.
fn expand_notifications(ui: &mut Ui) -> Result {
    let bar = ui.service("statusbar")?;
    if bar.is_null() {
        return Err(jni::errors::Error::NullPtr("statusbar"));
    }
    let class = ui.env.get_object_class(&bar)?;
    let method = ui.js("expandNotificationsPanel")?;
    let types = ui.env.new_object_array(0, "java/lang/Class", Obj::null())?;
    let expand = ui
        .env
        .call_method(
            &class,
            "getMethod",
            "(Ljava/lang/String;[Ljava/lang/Class;)Ljava/lang/reflect/Method;",
            &[(&method).into(), (&types).into()],
        )?
        .l()?;
    let args = ui
        .env
        .new_object_array(0, "java/lang/Object", Obj::null())?;
    ui.env.call_method(
        expand,
        "invoke",
        "(Ljava/lang/Object;[Ljava/lang/Object;)Ljava/lang/Object;",
        &[(&bar).into(), (&args).into()],
    )?;
    Ok(())
}

impl Ui<'_, '_> {
    pub(crate) fn notifications(&mut self) -> Result {
        if let Err(error) = expand_notifications(self) {
            bridge::report(self.env, "notification bar", Some(&error));
            let message = self.s("quick_action_no_app");
            self.toast(&message)?;
        }
        Ok(())
    }
}
