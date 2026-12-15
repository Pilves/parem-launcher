//! Android state the rows read, and the calls into other modules. Functions
//! marked "Intended:" stand in for an API another module has not exposed yet;
//! each names the call that should replace its body.
use super::table::{self, Quiet};
use crate::{Obj, Result, Ui, network, sheet::Row};
use jni::{JNIEnv, errors::Error, objects::JValue};

const LOCK_SERVICE: &str = "com.parem.launcher.helper.MyAccessibilityService";
const ADMIN: &str = "com.parem.launcher.listener.DeviceAdmin";
const QUIET_LISTENER: &str = "com.parem.launcher.helper.notifications.QuietNotificationListener";
// services/lock.rs handles this request's result.
const ADMIN_REQUEST: i32 = 8101;

/// A Java exception becomes the fallback, like the Kotlin try/catch around the call.
fn or_default<T: Default>(ui: &mut Ui, result: Result<T>) -> Result<T> {
    match result {
        Err(Error::JavaException) => {
            ui.env.exception_clear()?;
            Ok(T::default())
        }
        other => other,
    }
}

pub(super) fn package(ui: &mut Ui) -> Result<String> {
    let name = ui
        .env
        .call_method(ui.activity, "getPackageName", "()Ljava/lang/String;", &[])?
        .l()?;
    ui.str(&name)
}

fn component<'j>(ui: &mut Ui<'_, 'j>, class: &str) -> Result<Obj<'j>> {
    let class = ui.js(class)?;
    ui.env.new_object(
        "android/content/ComponentName",
        "(Landroid/content/Context;Ljava/lang/String;)V",
        &[ui.activity.into(), (&class).into()],
    )
}

fn configuration<'j>(ui: &mut Ui<'_, 'j>) -> Result<Obj<'j>> {
    let res = ui
        .env
        .call_method(
            ui.activity,
            "getResources",
            "()Landroid/content/res/Resources;",
            &[],
        )?
        .l()?;
    ui.env
        .call_method(
            &res,
            "getConfiguration",
            "()Landroid/content/res/Configuration;",
            &[],
        )?
        .l()
}

pub(super) fn rtl(ui: &mut Ui) -> Result<bool> {
    let config = configuration(ui)?;
    Ok(ui
        .env
        .call_method(&config, "getLayoutDirection", "()I", &[])?
        .i()?
        == 1)
}

/// Configuration.UI_MODE_NIGHT_YES, for "follow system".
pub(super) fn system_dark(ui: &mut Ui) -> Result<bool> {
    let config = configuration(ui)?;
    Ok(ui.env.get_field(&config, "uiMode", "I")?.i()? & 0x30 == 0x20)
}

fn resolver<'j>(ui: &mut Ui<'_, 'j>) -> Result<Obj<'j>> {
    ui.env
        .call_method(
            ui.activity,
            "getContentResolver",
            "()Landroid/content/ContentResolver;",
            &[],
        )?
        .l()
}

fn secure_string(ui: &mut Ui, key: &str) -> Result<String> {
    let resolver = resolver(ui)?;
    let key = ui.js(key)?;
    let value = ui
        .env
        .call_static_method(
            "android/provider/Settings$Secure",
            "getString",
            "(Landroid/content/ContentResolver;Ljava/lang/String;)Ljava/lang/String;",
            &[(&resolver).into(), (&key).into()],
        )?
        .l()?;
    ui.str(&value)
}

/// isAccessServiceEnabled: the setting names this package's service.
pub(super) fn lock_service(ui: &mut Ui) -> Result<bool> {
    let resolver = resolver(ui)?;
    let key = ui.js("accessibility_enabled")?;
    let enabled = ui
        .env
        .call_static_method(
            "android/provider/Settings$Secure",
            "getInt",
            "(Landroid/content/ContentResolver;Ljava/lang/String;I)I",
            &[(&resolver).into(), (&key).into(), 0.into()],
        )?
        .i()?;
    if enabled != 1 {
        return Ok(false);
    }
    let services = secure_string(ui, "enabled_accessibility_services")?;
    Ok(services.contains(&format!("{}/{LOCK_SERVICE}", package(ui)?)))
}

pub(super) fn admin(ui: &mut Ui) -> Result<bool> {
    let admin = component(ui, ADMIN)?;
    let policy = ui.service("device_policy")?;
    ui.env
        .call_method(
            &policy,
            "isAdminActive",
            "(Landroid/content/ComponentName;)Z",
            &[(&admin).into()],
        )?
        .z()
}

pub(super) fn permission(ui: &mut Ui, name: &str) -> Result<bool> {
    let name = ui.js(name)?;
    Ok(ui
        .env
        .call_method(
            ui.activity,
            "checkSelfPermission",
            "(Ljava/lang/String;)I",
            &[(&name).into()],
        )?
        .i()?
        == 0)
}

/// Packages of enabled notification listeners (NotificationManagerCompat).
pub(super) fn listener_packages(setting: &str) -> impl Iterator<Item = &str> {
    setting
        .split(':')
        .filter_map(|component| component.split_once('/').map(|(package, _)| package))
}

/// QuietNotificationsManager.state
pub(super) fn quiet(ui: &mut Ui) -> Result<Quiet> {
    let listener = component(ui, QUIET_LISTENER)?;
    let pm = ui
        .env
        .call_method(
            ui.activity,
            "getPackageManager",
            "()Landroid/content/pm/PackageManager;",
            &[],
        )?
        .l()?;
    // A component missing from the manifest throws; it is off.
    let state = ui
        .env
        .call_method(
            &pm,
            "getComponentEnabledSetting",
            "(Landroid/content/ComponentName;)I",
            &[(&listener).into()],
        )
        .and_then(|v| v.i());
    if or_default(ui, state)? != 1 {
        return Ok(Quiet::Off);
    }
    let package = package(ui)?;
    let setting = secure_string(ui, "enabled_notification_listeners")?;
    Ok(if listener_packages(&setting).any(|p| p == package) {
        Quiet::On
    } else {
        Quiet::NeedsAccess
    })
}

fn file<'j>(ui: &mut Ui<'_, 'j>, dir: &str, name: &str) -> Result<Obj<'j>> {
    let dir = ui
        .env
        .call_method(ui.activity, dir, "()Ljava/io/File;", &[])?
        .l()?;
    let name = ui.js(name)?;
    ui.env.new_object(
        "java/io/File",
        "(Ljava/io/File;Ljava/lang/String;)V",
        &[(&dir).into(), (&name).into()],
    )
}

/// CustomFont.file: the picker offers Custom while the file exists.
pub(super) fn custom_font_file(ui: &mut Ui) -> Result<bool> {
    let font = file(ui, "getFilesDir", "custom_font")?;
    ui.env.call_method(&font, "exists", "()Z", &[])?.z()
}

/// CrashReporter.clear: turning reports off drops one still waiting.
pub(super) fn delete_crash_report(ui: &mut Ui) -> Result {
    let report = file(ui, "getNoBackupFilesDir", "crash.txt")?;
    ui.env.call_method(&report, "delete", "()Z", &[])?;
    Ok(())
}

/// Context.appLabelOrNull: the application label, not the launcher alias.
pub(super) fn app_label(ui: &mut Ui, package: &str) -> Result<Option<String>> {
    let pm = ui
        .env
        .call_method(
            ui.activity,
            "getPackageManager",
            "()Landroid/content/pm/PackageManager;",
            &[],
        )?
        .l()?;
    let name = ui.js(package)?;
    let info = ui
        .env
        .call_method(
            &pm,
            "getApplicationInfo",
            "(Ljava/lang/String;I)Landroid/content/pm/ApplicationInfo;",
            &[(&name).into(), 0.into()],
        )
        .and_then(|v| v.l());
    let info = or_default(ui, info.map(Some))?;
    let Some(info) = info.filter(|i| !i.is_null()) else {
        return Ok(None);
    };
    let label = ui
        .env
        .call_method(
            &pm,
            "getApplicationLabel",
            "(Landroid/content/pm/ApplicationInfo;)Ljava/lang/CharSequence;",
            &[(&info).into()],
        )?
        .l()?;
    Ok(Some(ui.str(&label)?))
}

/// Context.skipAnimations without the e-ink half, which ui owns.
pub(super) fn animations_off(ui: &mut Ui) -> Result<bool> {
    let resolver = resolver(ui)?;
    for name in [
        "window_animation_scale",
        "transition_animation_scale",
        "animator_duration_scale",
    ] {
        let key = ui.js(name)?;
        let scale = ui
            .env
            .call_static_method(
                "android/provider/Settings$Global",
                "getFloat",
                "(Landroid/content/ContentResolver;Ljava/lang/String;F)F",
                &[(&resolver).into(), (&key).into(), 1f32.into()],
            )?
            .f()?;
        if scale == 0.0 {
            return Ok(true);
        }
    }
    Ok(false)
}

/// A platform string such as android.R.string.ok.
pub(super) fn android_string(ui: &mut Ui, id: i32) -> Result<String> {
    let text = ui
        .env
        .call_method(
            ui.activity,
            "getString",
            "(I)Ljava/lang/String;",
            &[id.into()],
        )?
        .l()?;
    ui.str(&text)
}

/// IconPackManager.getAvailableIconPacks: (package, label), one per package.
/// A bulk PackageManager query, so it runs on a worker.
pub(super) fn icon_packs(env: &mut JNIEnv, context: &Obj) -> Result<Vec<(String, String)>> {
    let pm = env
        .call_method(
            context,
            "getPackageManager",
            "()Landroid/content/pm/PackageManager;",
            &[],
        )?
        .l()?;
    let action = env.new_string("org.adw.launcher.THEMES")?;
    let intent = env.new_object(
        "android/content/Intent",
        "(Ljava/lang/String;)V",
        &[(&action).into()],
    )?;
    // PackageManager.GET_META_DATA
    let list = env
        .call_method(
            &pm,
            "queryIntentActivities",
            "(Landroid/content/Intent;I)Ljava/util/List;",
            &[(&intent).into(), 128.into()],
        )?
        .l()?;
    let count = env.call_method(&list, "size", "()I", &[])?.i()?;
    let mut packs: Vec<(String, String)> = Vec::new();
    for i in 0..count {
        env.with_local_frame(8, |env| -> Result {
            let info = env
                .call_method(&list, "get", "(I)Ljava/lang/Object;", &[i.into()])?
                .l()?;
            let activity = env
                .get_field(&info, "activityInfo", "Landroid/content/pm/ActivityInfo;")?
                .l()?;
            if activity.is_null() {
                return Ok(());
            }
            let package = env
                .get_field(&activity, "packageName", "Ljava/lang/String;")?
                .l()?;
            let package = crate::bridge::to_string(env, &package)?;
            let label = env
                .call_method(
                    &info,
                    "loadLabel",
                    "(Landroid/content/pm/PackageManager;)Ljava/lang/CharSequence;",
                    &[(&pm).into()],
                )?
                .l()?;
            let label = if label.is_null() {
                package.clone()
            } else {
                crate::bridge::to_string(env, &label)?
            };
            if !packs.iter().any(|p| p.0 == package) {
                packs.push((package, label));
            }
            Ok(())
        })?;
    }
    Ok(packs)
}

/// setPlainWallpaper: a 2x2 black or white bitmap on home and lock screen.
/// WallpaperManager writes a file, so this runs on a worker.
pub(super) fn plain_wallpaper(ui: &mut Ui, dark: bool) -> Result {
    let color = if dark { 0xff00_0000_u32 } else { 0xffff_ffff } as i32;
    ui.background_work(
        move |env, context| {
            let config = env
                .get_static_field(
                    "android/graphics/Bitmap$Config",
                    "ARGB_8888",
                    "Landroid/graphics/Bitmap$Config;",
                )?
                .l()?;
            let bitmap = env
                .call_static_method(
                    "android/graphics/Bitmap",
                    "createBitmap",
                    "(IILandroid/graphics/Bitmap$Config;)Landroid/graphics/Bitmap;",
                    &[2.into(), 2.into(), (&config).into()],
                )?
                .l()?;
            env.call_method(&bitmap, "eraseColor", "(I)V", &[color.into()])?;
            let manager = env
                .call_static_method(
                    "android/app/WallpaperManager",
                    "getInstance",
                    "(Landroid/content/Context;)Landroid/app/WallpaperManager;",
                    &[context.into()],
                )?
                .l()?;
            let mut result = Ok(());
            // WallpaperManager.FLAG_SYSTEM, then FLAG_LOCK
            for flag in [1, 2] {
                result = env
                    .call_method(
                        &manager,
                        "setBitmap",
                        "(Landroid/graphics/Bitmap;Landroid/graphics/Rect;ZI)I",
                        &[
                            (&bitmap).into(),
                            JValue::Object(&Obj::null()),
                            false.into(),
                            flag.into(),
                        ],
                    )
                    .map(|_| ());
                if result.is_err() {
                    break;
                }
            }
            if result.is_err() {
                env.exception_clear()?;
            }
            env.call_method(&bitmap, "recycle", "()V", &[])?;
            result
        },
        |_, ()| Ok(()),
    )
}

/// Starts a system screen, or shows `unavailable` when none exists (openSettingsScreen).
pub(super) fn open_screen(ui: &mut Ui, action: &str, unavailable: &str) -> Result {
    let started = ui.start_action(action, None);
    if or_default(ui, started.map(|()| true))? {
        return Ok(());
    }
    let text = ui.s(unavailable);
    ui.toast(&text)
}

/// BadHabitDialogs.showUsageAccessSheet
pub(super) fn usage_access_sheet(ui: &mut Ui) -> Result {
    let granted = ui.usage_granted();
    let title = ui.s("usage_access");
    let body = ui.s(if granted {
        "usage_access_granted_body"
    } else {
        "usage_access_limits_body"
    });
    let open = ui.s("usage_access_open_settings");
    let later = ui.s("not_now");
    ui.sheet(|ui, sheet| {
        sheet.title(ui, &title)?;
        sheet.message(ui, &body)?;
        sheet.row(ui, Row::new(&open).primary(), |ui| {
            open_screen(
                ui,
                "android.settings.USAGE_ACCESS_SETTINGS",
                "limit_settings_unavailable",
            )
        })?;
        sheet.row(ui, Row::new(&later).dimmed(), |_| Ok(()))?;
        Ok(())
    })
}

/// openAppInfo for this app in this profile.
pub(super) fn app_info(ui: &mut Ui) -> Result {
    let data = format!("package:{}", package(ui)?);
    let started = ui.start_action("android.settings.APPLICATION_DETAILS_SETTINGS", Some(&data));
    if or_default(ui, started.map(|()| true))? {
        return Ok(());
    }
    let text = ui.s("unable_to_open_app");
    ui.toast(&text)
}

/// QuietNotificationsManager.openAppNotificationSettings
pub(super) fn notification_settings(ui: &mut Ui, package: &str) -> Result {
    let intent = ui.intent("android.settings.APP_NOTIFICATION_SETTINGS")?;
    let key = ui.js("android.provider.extra.APP_PACKAGE")?;
    let value = ui.js(package)?;
    ui.env.call_method(
        &intent,
        "putExtra",
        "(Ljava/lang/String;Ljava/lang/String;)Landroid/content/Intent;",
        &[(&key).into(), (&value).into()],
    )?;
    let started = ui.start_intent(&intent);
    or_default(ui, started)
}

/// The device-admin lock fallback: remove it, or ask the system to add it.
/// Intended: a services call that also reports the activation result here.
pub(super) fn toggle_admin(ui: &mut Ui) -> Result<bool> {
    let admin = component(ui, ADMIN)?;
    if self::admin(ui)? {
        let policy = ui.service("device_policy")?;
        let removed = ui
            .env
            .call_method(
                &policy,
                "removeActiveAdmin",
                "(Landroid/content/ComponentName;)V",
                &[(&admin).into()],
            )
            .map(|_| ());
        or_default(ui, removed)?;
        return Ok(false);
    }
    let intent = ui.intent("android.app.action.ADD_DEVICE_ADMIN")?;
    let key = ui.js("android.app.extra.DEVICE_ADMIN")?;
    ui.env.call_method(
        &intent,
        "putExtra",
        "(Ljava/lang/String;Landroid/os/Parcelable;)Landroid/content/Intent;",
        &[(&key).into(), (&admin).into()],
    )?;
    let key = ui.js("android.app.extra.ADD_EXPLANATION")?;
    let explanation = ui.s("admin_permission_message");
    let explanation = ui.js(&explanation)?;
    ui.env.call_method(
        &intent,
        "putExtra",
        "(Ljava/lang/String;Ljava/lang/String;)Landroid/content/Intent;",
        &[(&key).into(), (&explanation).into()],
    )?;
    ui.start_for_result(&intent, ADMIN_REQUEST)?;
    Ok(true)
}

/// Intended: home::capacity(ui), the slots that fit beside widgets and the
/// clock. 8 is MainViewModel.homeAppsCapacity before home has measured.
pub(super) fn home_capacity(_ui: &mut Ui) -> i32 {
    8
}

/// The lock consent sheet with the device-admin choice. Declining, dismissing
/// or cancelling the admin request must call `on_decline`.
/// Intended: ui.lock_consent(on_decline). lock_settings() shows the same
/// sheet but cannot report a decline, so the gesture stays on lock for now.
pub(super) fn lock_consent(
    ui: &mut Ui,
    on_decline: impl Fn(&mut Ui) -> Result + 'static,
) -> Result {
    let _ = on_decline;
    ui.lock_settings()
}

/// Intended: ui.quiet_allowed(), QuietListSheet.editAllowed.
pub(super) fn quiet_allowed(ui: &mut Ui) -> Result {
    ui.quiet_settings()
}

/// The daily wallpaper job (MainViewModel.setWallpaperWorker / cancelWallpaperWorker).
pub(super) fn wallpaper_job(ui: &mut Ui, on: bool) -> Result {
    if on {
        network::schedule_once(ui.env, ui.activity, network::Job::Wallpaper, 0)
    } else {
        network::cancel(ui.env, ui.activity, network::Job::Wallpaper)
    }
}

/// Arms or cancels the theme job to match THEME_SCHEDULE_MODE
/// (ThemeScheduleManager.startWorker / cancelWorker).
/// Intended: that meaning for ui.theme_schedule(), which network owns.
pub(super) fn theme_job(ui: &mut Ui) -> Result {
    ui.theme_schedule()
}

/// ThemeScheduleManager.shouldBeDark for the stored schedule.
pub(super) fn schedule_dark(ui: &mut Ui) -> Result<bool> {
    Ok(network::theme(ui)?.unwrap_or(false))
}

pub(super) fn quiet_on(ui: &mut Ui) -> Result<bool> {
    Ok(quiet(ui)? == Quiet::On)
}

pub(super) fn quiet_off(ui: &mut Ui) -> Result<bool> {
    Ok(quiet(ui)? == Quiet::Off)
}

pub(super) fn grayscale_granted(ui: &mut Ui) -> Result<bool> {
    permission(ui, "android.permission.WRITE_SECURE_SETTINGS")
}

/// "HH:mm" as stored, with ThemeScheduleManager's fallbacks per field.
pub(super) fn parse_time(time: &str, default_hour: i32) -> (i32, i32) {
    let mut parts = time.split(':');
    let hour = parts
        .next()
        .and_then(|h| h.parse().ok())
        .unwrap_or(default_hour);
    let minute = parts.next().and_then(|m| m.parse().ok()).unwrap_or(0);
    (hour, minute)
}

pub(super) fn format_time(hour: i32, minute: i32) -> String {
    format!("{hour:02}:{minute:02}")
}

pub(super) fn weather_cleanup(ui: &mut Ui) -> Result {
    let sunrise = ui.int("THEME_SCHEDULE_MODE", table::MANUAL) == table::SUNRISE_SUNSET;
    for key in table::unused_weather_keys(sunrise) {
        if ui.has(key) {
            ui.remove(key)?;
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn listener_setting_yields_packages() {
        let setting = "a.b/a.b.L:com.parem.launcher/com.parem.launcher.helper.notifications.Q:bad";
        assert_eq!(
            listener_packages(setting).collect::<Vec<_>>(),
            ["a.b", "com.parem.launcher"]
        );
        assert_eq!(listener_packages("").count(), 0);
    }

    #[test]
    fn schedule_times_parse_like_kotlin() {
        assert_eq!(parse_time("07:30", 7), (7, 30));
        assert_eq!(parse_time("", 19), (19, 0));
        assert_eq!(parse_time("x:15", 19), (19, 15));
        assert_eq!(parse_time("8", 7), (8, 0));
        assert_eq!(format_time(7, 5), "07:05");
        assert_eq!(format_time(19, 0), "19:00");
    }
}
