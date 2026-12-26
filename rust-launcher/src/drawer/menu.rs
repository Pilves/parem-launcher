//! Only the drawer manages installed apps. Home edits local shortcuts.
use super::{RENAME, apps_ready, hidden};
use crate::{
    App, Obj, Page, Result, Ui, policy,
    sheet::{Row, Sheet},
};
use jni::objects::JValue;

const UNINSTALL: i32 = 2092;

fn uninstallable(ui: &mut Ui, app: &App) -> Result<bool> {
    let pm = ui
        .env
        .call_method(
            ui.activity,
            "getPackageManager",
            "()Landroid/content/pm/PackageManager;",
            &[],
        )?
        .l()?;
    let package = ui.js(&app.package)?;
    let info = if ui.state.sdk >= 35 {
        const MATCH_ARCHIVED_PACKAGES: i64 = 1 << 32;
        let flags = ui
            .env
            .call_static_method(
                "android/content/pm/PackageManager$ApplicationInfoFlags",
                "of",
                "(J)Landroid/content/pm/PackageManager$ApplicationInfoFlags;",
                &[JValue::Long(MATCH_ARCHIVED_PACKAGES)],
            )?
            .l()?;
        ui.env.call_method(
            pm,
            "getApplicationInfo",
            "(Ljava/lang/String;Landroid/content/pm/PackageManager$ApplicationInfoFlags;)Landroid/content/pm/ApplicationInfo;",
            &[JValue::Object(&package), JValue::Object(&flags)],
        )
    } else {
        ui.env.call_method(
            pm,
            "getApplicationInfo",
            "(Ljava/lang/String;I)Landroid/content/pm/ApplicationInfo;",
            &[JValue::Object(&package), JValue::Int(0)],
        )
    }?
    .l()?;
    let flags = ui.env.get_field(info, "flags", "I")?.i()?;
    Ok(flags & (1 | 128) == 0) // FLAG_SYSTEM | FLAG_UPDATED_SYSTEM_APP
}

pub(crate) fn show_info(ui: &mut Ui, target: &App) -> Result {
    if app_info(ui, target).is_err() {
        ui.env.exception_clear()?;
        let message = ui.s("unable_to_open_app");
        return ui.toast(&message);
    }
    Ok(())
}

fn app_info(ui: &mut Ui, app: &App) -> Result {
    if app.private && super::private::locked(ui, app.user) {
        return apps_ready(ui);
    }
    let launcher = ui.service("launcherapps")?;
    let profile = ui.user_handle(app.user)?;
    let package = ui.js(&app.package)?;
    let component = if app.activity.is_empty() {
        let list = ui
            .env
            .call_method(
                &launcher,
                "getActivityList",
                "(Ljava/lang/String;Landroid/os/UserHandle;)Ljava/util/List;",
                &[JValue::Object(&package), JValue::Object(&profile)],
            )?
            .l()?;
        if ui.env.call_method(&list, "isEmpty", "()Z", &[])?.z()? {
            let message = ui.s("unable_to_open_app");
            return ui.toast(&message);
        }
        let info = ui
            .env
            .call_method(list, "get", "(I)Ljava/lang/Object;", &[JValue::Int(0)])?
            .l()?;
        ui.env
            .call_method(
                info,
                "getComponentName",
                "()Landroid/content/ComponentName;",
                &[],
            )?
            .l()?
    } else {
        let class = ui.js(&app.activity)?;
        ui.env.new_object(
            "android/content/ComponentName",
            "(Ljava/lang/String;Ljava/lang/String;)V",
            &[JValue::Object(&package), JValue::Object(&class)],
        )?
    };
    ui.env.call_method(launcher,"startAppDetailsActivity",
        "(Landroid/content/ComponentName;Landroid/os/UserHandle;Landroid/graphics/Rect;Landroid/os/Bundle;)V",
        &[JValue::Object(&component),JValue::Object(&profile),JValue::Object(&Obj::null()),JValue::Object(&Obj::null())])?;
    Ok(())
}

fn uninstall(ui: &mut Ui, app: &App) -> Result {
    let intent = ui.intent("android.intent.action.UNINSTALL_PACKAGE")?;
    let data = ui.js(&format!("package:{}", app.package))?;
    let uri = ui
        .env
        .call_static_method(
            "android/net/Uri",
            "parse",
            "(Ljava/lang/String;)Landroid/net/Uri;",
            &[JValue::Object(&data)],
        )?
        .l()?;
    ui.env.call_method(
        &intent,
        "setData",
        "(Landroid/net/Uri;)Landroid/content/Intent;",
        &[JValue::Object(&uri)],
    )?;
    let key = ui.js("android.intent.extra.RETURN_RESULT")?;
    ui.env.call_method(
        &intent,
        "putExtra",
        "(Ljava/lang/String;Z)Landroid/content/Intent;",
        &[JValue::Object(&key), JValue::Bool(1)],
    )?;
    ui.start_for_result(&intent, UNINSTALL)
}

pub(crate) fn activity_result(ui: &mut Ui, request: i32, result: i32) -> Result<bool> {
    if request != UNINSTALL {
        return Ok(false);
    }
    if result == -1 {
        ui.state.drawer.auto_launch = false;
        // Some installers omit the package-changed callback, so mark the list
        // stale. The result arrives before onResume, which then rescans.
        ui.invalidate_apps()?;
        // The first resume of a recreated activity does not rescan.
        if !ui.state.initialized {
            ui.reload_apps()?;
        }
    }
    Ok(true)
}

fn save(ui: &mut Ui, app: &App) -> Result {
    let field = ui.find(RENAME)?;
    if field.is_null() {
        return Ok(());
    }
    let text = ui
        .env
        .call_method(&field, "getText", "()Landroid/text/Editable;", &[])?
        .l()?;
    let text = ui.str(&text)?;
    let name = text.trim();
    if name.is_empty() {
        let message = ui.s("app_menu_enter_name");
        let message = ui.js(&message)?;
        ui.env.call_method(
            &field,
            "setError",
            "(Ljava/lang/CharSequence;)V",
            &[JValue::Object(&message)],
        )?;
        return Ok(());
    }
    ui.set_string(&format!("RENAME_{}", app.package), name)?;
    ui.hide_keyboard()?;
    ui.dismiss()?;
    apps_ready(ui)
}

fn rename(ui: &mut Ui, app: &App) -> Result {
    let name = ui.label(app);
    let title = ui.s("app_menu_rename_list");
    ui.sheet(|ui, sheet| {
        sheet.title(ui, &title)?;
        let edit = ui.rename_field(RENAME, &name)?;
        let target = app.clone();
        ui.on_edit(&edit, move |ui| save(ui, &target))?;
        sheet.field(ui, &edit)?;
        let target = app.clone();
        let label = ui.s("save");
        sheet.row(ui, Row::new(&label).primary().keep_open(), move |ui| {
            save(ui, &target)
        })?;
        Ok(())
    })
}

fn toggle_hidden(ui: &mut Ui, app: &App) -> Result {
    let mut keys = ui.strings("HIDDEN_APPS");
    if hidden(ui, app) {
        keys.remove(&app.key());
        if app.user == ui.state.user {
            keys.remove(&app.package);
        }
    } else {
        keys.insert(app.key());
        let message = ui.s("hidden_apps_message");
        ui.toast(&message)?;
    }
    ui.set_strings("HIDDEN_APPS", &keys)?;
    ui.state.drawer.auto_launch = false;
    apps_ready(ui)
}

use policy::Group;

fn rows<'j>(ui: &mut Ui<'_, 'j>, sheet: &mut Sheet<'j>, app: &App, group: Group) -> Result {
    let personal = app.user == ui.state.user;
    let in_hidden = ui.state.page == Page::Hidden;
    let removable = personal
        && uninstallable(ui, app).unwrap_or_else(|_| {
            let _ = ui.env.exception_clear();
            false
        });
    let mask = policy::menu(group, personal, in_hidden, removable);
    if mask & policy::OPEN != 0 {
        let target = app.clone();
        let open = ui.s("open_app");
        sheet.row(ui, Row::new(&open), move |ui| ui.launch(&target))?;
    }
    if mask & policy::INFO != 0 {
        let target = app.clone();
        let label = ui.s("a11y_app_info");
        sheet.row(ui, Row::new(&label), move |ui| show_info(ui, &target))?;
    }
    if mask & policy::RENAME != 0 {
        let target = app.clone();
        let label = ui.s("rename");
        sheet.row(ui, Row::new(&label), move |ui| rename(ui, &target))?;
    }
    if mask & policy::LIMIT != 0 {
        let target = app.clone();
        let label = ui.s("app_menu_time_limit");
        let summary = ui.limit_label(app)?;
        sheet.row(ui, Row::new(&label).summary(&summary), move |ui| {
            ui.limit(&target)
        })?;
    }
    if mask & policy::PAUSE != 0 {
        let target = app.clone();
        let label = ui.s("app_menu_mindful_pause");
        let paused = ui.pausing(app);
        sheet.row(ui, Row::new(&label).checked(paused), move |ui| {
            ui.pause_app(&target)
        })?;
    }
    if mask & policy::GRAYSCALE != 0 {
        let summary = ui.grayscale_app_label(app);
        let label = ui.s("grayscale");
        let target = app.clone();
        sheet.row(ui, Row::new(&label).summary(&summary), move |ui| {
            ui.grayscale_app(&target)
        })?;
    }
    if mask & (policy::HIDE | policy::SHOW) != 0 {
        let target = app.clone();
        let label = ui.s(if hidden(ui, app) {
            "app_menu_show"
        } else {
            "app_menu_hide"
        });
        let mut row = Row::new(&label);
        if !in_hidden && crate::home::has_shortcut(ui, app) {
            row = row.summary(&ui.s("app_menu_stays_home"));
        }
        sheet.row(ui, row, move |ui| toggle_hidden(ui, &target))?;
    }
    for (flag, key, next) in [
        (policy::CALM, "settings_calm_section", Group::Calm),
        (policy::MANAGE, "menu_manage_app", Group::Manage),
    ] {
        if mask & flag == 0 {
            continue;
        }
        let target = app.clone();
        let label = ui.s(key);
        let mut item = Row::new(&label).keep_open();
        if matches!(next, Group::Calm) && ui.gated(app) {
            item = item.summary(&ui.limit_label(app)?);
        }
        sheet.row(ui, item, move |ui| {
            ui.submenu(|ui, sheet| {
                sheet.title(ui, &ui.label(&target))?;
                rows(ui, sheet, &target, next)
            })
        })?;
    }
    if mask & policy::UNINSTALL != 0 {
        let target = app.clone();
        let label = ui.s("app_menu_uninstall");
        sheet.gap(ui)?;
        sheet.row(ui, Row::new(&label).destructive(), move |ui| {
            uninstall(ui, &target)
        })?;
    }
    Ok(())
}

pub(super) fn show(ui: &mut Ui, app: &App) -> Result {
    ui.hide_keyboard()?;
    if app.private {
        return show_info(ui, app);
    }
    let title = format!("\u{2068}{}\u{2069}", ui.label(app));
    ui.sheet(|ui, sheet| {
        sheet.title(ui, &title)?;
        rows(ui, sheet, app, Group::Root)
    })?;
    Ok(())
}
