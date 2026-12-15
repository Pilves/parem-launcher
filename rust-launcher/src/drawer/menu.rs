//! The shared app menu is profile-aware. Package-only controls apply to the
//! owner's personal copy. On Home an alias belongs to a slot, so the slot
//! editor provides its own rename row.
use super::{RENAME, apps_ready, hidden};
use crate::{
    App, Obj, Page, Result, Ui, home, policy,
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
    let info = ui
        .env
        .call_method(
            pm,
            "getApplicationInfo",
            "(Ljava/lang/String;I)Landroid/content/pm/ApplicationInfo;",
            &[JValue::Object(&package), JValue::Int(0)],
        )?
        .l()?;
    let flags = ui.env.get_field(info, "flags", "I")?.i()?;
    Ok(flags & (1 | 128) == 0) // FLAG_SYSTEM | FLAG_UPDATED_SYSTEM_APP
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
        ui.reload_apps()?;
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
    let caption = ui.s("app_menu_name");
    ui.sheet(|ui, sheet| {
        sheet.title(ui, &title)?;
        let edit = ui.edit(&caption, &name)?;
        ui.set_id(&edit, RENAME)?;
        ui.describe(&edit, &caption)?;
        ui.env
            .call_method(&edit, "setSelectAllOnFocus", "(Z)V", &[JValue::Bool(1)])?;
        ui.env
            .call_method(&edit, "setImeOptions", "(I)V", &[JValue::Int(6)])?;
        let target = app.clone();
        ui.on_edit(&edit, move |ui| save(ui, &target))?;
        sheet.view(ui, &edit)?;
        let target = app.clone();
        let label = ui.s("save");
        sheet.row(ui, Row::new(&label).primary().keep_open(), move |ui| {
            save(ui, &target)
        })?;
        ui.after(0, |ui| {
            let field = ui.find(RENAME)?;
            if !field.is_null() {
                ui.focus(&field, true)?;
            }
            Ok(())
        })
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

fn rows<'j>(ui: &mut Ui<'_, 'j>, sheet: &mut Sheet<'j>, app: &App, home: bool) -> Result {
    let personal = app.user == ui.state.user;
    let in_hidden = !home && ui.state.page == Page::Hidden;
    let removable = personal
        && !home
        && uninstallable(ui, app).unwrap_or_else(|_| {
            let _ = ui.env.exception_clear();
            false
        });
    let mask = policy::menu(
        personal,
        app.private,
        in_hidden,
        home,
        personal && ui.gated(app),
        removable,
    );
    if in_hidden {
        let target = app.clone();
        let open = ui.s("open_app");
        sheet.row(ui, Row::new(&open), move |ui| ui.launch(&target))?;
    }
    if mask & 1 != 0 {
        let target = app.clone();
        let label = ui.s("a11y_app_info");
        sheet.row(ui, Row::new(&label), move |ui| {
            if app_info(ui, &target).is_err() {
                ui.env.exception_clear()?;
                let message = ui.s("unable_to_open_app");
                return ui.toast(&message);
            }
            Ok(())
        })?;
    }
    if !home && mask & 2 != 0 {
        let target = app.clone();
        let label = ui.s("rename");
        sheet.row(ui, Row::new(&label), move |ui| rename(ui, &target))?;
    }
    if !home
        && !app.private
        && !hidden(ui, app)
        && ui.state.page == Page::Drawer
        && !ui.boolean("HOME_LAYOUT_LOCKED", false)
    {
        let target = app.clone();
        let label = ui.s("app_menu_add_home");
        sheet.row(ui, Row::new(&label), move |ui| home::pin(ui, &target))?;
    }
    if mask & 4 != 0 {
        let target = app.clone();
        let label = ui.s("app_menu_time_limit");
        let summary = ui.limit_label(app)?;
        sheet.row(ui, Row::new(&label).summary(&summary), move |ui| {
            ui.limit(&target)
        })?;
    }
    if mask & 8 != 0 {
        let target = app.clone();
        let label = ui.s("app_menu_mindful_pause");
        let paused = ui.pausing(app);
        sheet.row(ui, Row::new(&label).checked(paused), move |ui| {
            ui.pause_app(&target)
        })?;
    }
    if mask & 16 != 0 {
        let summary = ui.grayscale_app_label(app);
        let label = ui.s("grayscale");
        let target = app.clone();
        sheet.row(ui, Row::new(&label).summary(&summary), move |ui| {
            ui.grayscale_app(&target)
        })?;
    }
    if mask & (32 | 64) != 0 {
        let target = app.clone();
        let label = ui.s(if hidden(ui, app) {
            "app_menu_show"
        } else {
            "app_menu_hide"
        });
        let mut row = Row::new(&label);
        if home {
            row = row.summary(&ui.s("app_menu_stays_home"));
        }
        sheet.row(ui, row, move |ui| toggle_hidden(ui, &target))?;
    }
    if mask & 128 != 0 {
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
    let title = format!("\u{2068}{}\u{2069}", ui.label(app));
    ui.sheet(|ui, sheet| {
        sheet.title(ui, &title)?;
        if app.private {
            sheet.on_dismiss(|ui| {
                ui.state.drawer.private_menu = None;
                Ok(())
            });
        }
        rows(ui, sheet, app, false)
    })?;
    ui.state.drawer.private_menu = app.private.then_some(app.user);
    Ok(())
}

pub(crate) fn app_rows<'j>(ui: &mut Ui<'_, 'j>, sheet: &mut Sheet<'j>, app: &App) -> Result {
    rows(ui, sheet, app, true)
}
