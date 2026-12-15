//! Private Space is identified by the OS profile type in apps.rs. Never
//! treat a work profile as Private Space, or a failed lock read as unlocked.
use super::{Row, index::fold, set_query};
use crate::{Page, Result, Ui, home_rules};
use jni::objects::JValue;

fn quiet(ui: &mut Ui, user: i32) -> Result<bool> {
    let service = ui.service("user")?;
    let profile = ui.user_handle(user)?;
    ui.env
        .call_method(
            &service,
            "isQuietModeEnabled",
            "(Landroid/os/UserHandle;)Z",
            &[JValue::Object(&profile)],
        )?
        .z()
}

pub(super) fn locked(ui: &mut Ui, user: i32) -> bool {
    quiet(ui, user).unwrap_or_else(|_| {
        let _ = ui.env.exception_clear();
        true
    })
}

fn entry_hidden(ui: &mut Ui, user: i32) -> Result<bool> {
    if ui.state.sdk < 36 {
        return Ok(false);
    }
    let launcher = ui.service("launcherapps")?;
    let profile = ui.user_handle(user)?;
    let info = ui
        .env
        .call_method(
            &launcher,
            "getLauncherUserInfo",
            "(Landroid/os/UserHandle;)Landroid/content/pm/LauncherUserInfo;",
            &[JValue::Object(&profile)],
        )?
        .l()?;
    if info.is_null() {
        return Ok(true);
    }
    let config = ui
        .env
        .call_method(&info, "getUserConfig", "()Landroid/os/Bundle;", &[])?
        .l()?;
    if config.is_null() {
        return Ok(true);
    }
    let key = ui.js("private_space_entrypoint_hidden")?;
    ui.env
        .call_method(
            &config,
            "getBoolean",
            "(Ljava/lang/String;Z)Z",
            &[JValue::Object(&key), JValue::Bool(0)],
        )?
        .z()
}

fn visible(text: &str, label: &str, locked: bool, hidden: bool) -> bool {
    let term = text.trim();
    home_rules::private_entry(
        locked,
        hidden,
        text.is_empty(),
        text.starts_with([' ', '!']),
        term.encode_utf16().count() as i32,
        label.split(' ').next().unwrap_or("").encode_utf16().count() as i32,
        fold(label).starts_with(&fold(term)),
    )
}

pub(super) fn header(ui: &mut Ui, text: &str) -> Option<Row> {
    if ui.state.page != Page::Drawer {
        return None;
    }
    let &user = ui.state.private_users.first()?;
    let label = ui.s("private_space");
    if !visible(text, &label, false, false) {
        return None;
    }
    let locked = locked(ui, user);
    let hidden = locked
        && entry_hidden(ui, user).unwrap_or_else(|_| {
            let _ = ui.env.exception_clear();
            true
        });
    visible(text, &label, locked, hidden).then_some(Row::Space { user, locked })
}

fn request(ui: &mut Ui, user: i32, lock: bool) -> Result {
    let service = ui.service("user")?;
    let profile = ui.user_handle(user)?;
    ui.env.call_method(
        service,
        "requestQuietModeEnabled",
        "(ZLandroid/os/UserHandle;)Z",
        &[JValue::Bool(u8::from(lock)), JValue::Object(&profile)],
    )?;
    Ok(())
}

pub(super) fn toggle(ui: &mut Ui, user: i32) -> Result {
    if ui.state.page != Page::Drawer || !ui.state.private_users.contains(&user) {
        return Ok(());
    }
    let current = locked(ui, user);
    if !ui.state.drawer.query.trim().is_empty() && !current {
        ui.state.drawer.reveal_space = true;
        ui.hide_keyboard()?;
        return set_query(ui, "", false);
    }
    if request(ui, user, !current).is_err() {
        ui.env.exception_clear()?;
        let message = ui.s("unable_to_open_app");
        return ui.toast(&message);
    }
    ui.hide_keyboard()?;
    // Remove private data straight away on locking. If authentication is
    // required, resume and the subsequent profile callback refresh the rows.
    if !current {
        ui.hide_private_apps()?;
    }
    ui.reload_apps()
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn private_space_entry_is_not_an_app_prefix() {
        for text in ["p", "priva", " Private", "!private", "private message"] {
            assert!(!visible(text, "Private space", false, false));
        }
        assert!(visible("private", "Private space", true, false));
        assert!(visible("", "Private space", false, true));
        assert!(!visible("private", "Private space", true, true));
        assert!(!visible("", "Private space", true, true));
    }
}
