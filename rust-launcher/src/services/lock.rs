//! The accessibility service is restricted by Android to this launcher's
//! typeViewClicked events. No screen contents are requested or inspected.
use super::{component, package_name, resource};
use crate::{
    Dismiss, MATCH, Obj, Page, Result, Ui, apps::java_string, bridge, home_rules, prefs, sheet::Row,
};
use jni::JNIEnv;
use std::{cell::Cell, rc::Rc};

const LOCK: &str = "com.parem.launcher.helper.MyAccessibilityService";
const ADMIN: &str = "com.parem.launcher.listener.DeviceAdmin";
const CONNECTED: &str = "LOCK_SERVICE_CONNECTED";
const EXPLAINED: &str = "LOCK_SERVICE_OFF_EXPLAINED";
const TARGET: i32 = 8100;
pub(super) const ADMIN_REQUEST: i32 = 8101;
const LOCK_ACTION: i32 = 3;
const NONE_ACTION: i32 = 6;

#[unsafe(export_name = "Java_com_parem_launcher_helper_MyAccessibilityService_onServiceConnected")]
pub extern "system" fn connected<'j>(env: JNIEnv<'j>, service: Obj<'j>) {
    bridge::guard(env, "lock.connected", |env| {
        let prefs = prefs::open(env, &service, prefs::NAME)?;
        let edit = env
            .call_method(
                &prefs,
                "edit",
                "()Landroid/content/SharedPreferences$Editor;",
                &[],
            )?
            .l()?;
        for (key, value) in [(CONNECTED, true), (EXPLAINED, false)] {
            let name = env.new_string(key)?;
            env.call_method(
                &edit,
                "putBoolean",
                "(Ljava/lang/String;Z)Landroid/content/SharedPreferences$Editor;",
                &[(&name).into(), value.into()],
            )?;
        }
        env.call_method(&edit, "apply", "()V", &[])?.v()
    });
}

/// Keep the click event available to the lock service, while TalkBack
/// should never focus or activate this invisible control. Restrict changes
/// to the node. View.IMPORTANT_FOR_ACCESSIBILITY_NO would suppress the event.
#[unsafe(export_name = "Java_com_parem_launcher_rust_LockTarget_initInfo")]
pub extern "system" fn lock_node<'j>(
    env: JNIEnv<'j>,
    _delegate: Obj<'j>,
    _view: Obj<'j>,
    node: Obj<'j>,
) {
    bridge::guard(env, "lock.node", |env| {
        env.call_method(&node, "setVisibleToUser", "(Z)V", &[false.into()])?;
        let click = env
            .get_static_field(
                "android/view/accessibility/AccessibilityNodeInfo$AccessibilityAction",
                "ACTION_CLICK",
                "Landroid/view/accessibility/AccessibilityNodeInfo$AccessibilityAction;",
            )?
            .l()?;
        env.call_method(
            &node,
            "removeAction",
            "(Landroid/view/accessibility/AccessibilityNodeInfo$AccessibilityAction;)Z",
            &[(&click).into()],
        )?;
        Ok(())
    });
}

fn lock_click(
    own: &str,
    event_type: i32,
    package: &str,
    class: &str,
    description: &str,
    target: &str,
) -> bool {
    event_type == 1
        && package == own
        && class == "android.widget.FrameLayout"
        && !target.is_empty()
        && description == target
}

#[unsafe(export_name = "Java_com_parem_launcher_helper_MyAccessibilityService_onAccessibilityEvent")]
pub extern "system" fn clicked<'j>(env: JNIEnv<'j>, service: Obj<'j>, event: Obj<'j>) {
    bridge::guard(env, "lock.clicked", |env| {
        if event.is_null() {
            return Ok(());
        }
        let event_type = env.call_method(&event, "getEventType", "()I", &[])?.i()?;
        if event_type != 1 {
            return Ok(());
        }
        let mut text = |method: &str| {
            let value = env
                .call_method(&event, method, "()Ljava/lang/CharSequence;", &[])?
                .l()?;
            bridge::to_string(env, &value)
        };
        let class = text("getClassName")?;
        if class != "android.widget.FrameLayout" {
            return Ok(());
        }
        let description = text("getContentDescription")?;
        if description.is_empty() {
            return Ok(());
        }
        let package = text("getPackageName")?;
        let own = package_name(env, &service)?;
        let target = resource(env, &service, "lock_layout_description")?;
        if lock_click(&own, event_type, &package, &class, &description, &target) {
            // AccessibilityService.GLOBAL_ACTION_LOCK_SCREEN
            env.call_method(&service, "performGlobalAction", "(I)Z", &[8.into()])?;
        }
        Ok(())
    });
}

fn admin_toast(env: &mut JNIEnv, context: &Obj, key: &str) -> Result {
    let label = resource(env, context, key)?;
    let text = env.new_string(label)?;
    let toast = env
        .call_static_method(
            "android/widget/Toast",
            "makeText",
            "(Landroid/content/Context;Ljava/lang/CharSequence;I)Landroid/widget/Toast;",
            &[context.into(), (&text).into(), 0.into()],
        )?
        .l()?;
    env.call_method(&toast, "show", "()V", &[])?.v()
}

#[unsafe(export_name = "Java_com_parem_launcher_listener_DeviceAdmin_onEnabled")]
pub extern "system" fn enabled<'j>(
    env: JNIEnv<'j>,
    _admin: Obj<'j>,
    context: Obj<'j>,
    _intent: Obj<'j>,
) {
    bridge::guard(env, "admin.enabled", |env| {
        admin_toast(env, &context, "enabled")
    });
}

#[unsafe(export_name = "Java_com_parem_launcher_listener_DeviceAdmin_onDisabled")]
pub extern "system" fn disabled<'j>(
    env: JNIEnv<'j>,
    _admin: Obj<'j>,
    context: Obj<'j>,
    _intent: Obj<'j>,
) {
    bridge::guard(env, "admin.disabled", |env| {
        admin_toast(env, &context, "disabled")
    });
}

fn accessibility_enabled(ui: &mut Ui) -> Result<bool> {
    let resolver = ui
        .env
        .call_method(
            ui.activity,
            "getContentResolver",
            "()Landroid/content/ContentResolver;",
            &[],
        )?
        .l()?;
    let secure = "android/provider/Settings$Secure";
    let key = ui.js("accessibility_enabled")?;
    let flag = ui
        .env
        .call_static_method(
            secure,
            "getInt",
            "(Landroid/content/ContentResolver;Ljava/lang/String;I)I",
            &[(&resolver).into(), (&key).into(), 0.into()],
        )?
        .i()?;
    if flag != 1 {
        return Ok(false);
    }
    let key = ui.js("enabled_accessibility_services")?;
    let services = ui
        .env
        .call_static_method(
            secure,
            "getString",
            "(Landroid/content/ContentResolver;Ljava/lang/String;)Ljava/lang/String;",
            &[(&resolver).into(), (&key).into()],
        )?
        .l()?;
    Ok(java_string(ui.env, services)?
        .split(':')
        .any(|s| our_service(&ui.state.package, s)))
}

fn our_service(own: &str, name: &str) -> bool {
    let Some((package, class)) = name.split_once('/') else {
        return false;
    };
    package == own
        && (class == LOCK || (class.starts_with('.') && LOCK.strip_prefix(own) == Some(class)))
}

fn bound(ui: &mut Ui) -> Result<bool> {
    let manager = ui.service("accessibility")?;
    let list = ui
        .env
        .call_method(
            manager,
            "getEnabledAccessibilityServiceList",
            "(I)Ljava/util/List;",
            &[(-1).into()],
        )?
        .l()?;
    let count = ui.env.call_method(&list, "size", "()I", &[])?.i()?;
    for index in 0..count {
        // Free each entry's references before the next one.
        let ours = ui.env.with_local_frame(4, |env| -> Result<bool> {
            let info = env
                .call_method(&list, "get", "(I)Ljava/lang/Object;", &[index.into()])?
                .l()?;
            let id = env
                .call_method(&info, "getId", "()Ljava/lang/String;", &[])?
                .l()?;
            Ok(our_service(&ui.state.package, &java_string(env, id)?))
        })?;
        if ours {
            return Ok(true);
        }
    }
    Ok(false)
}

// A live lock path takes precedence over both consent flags. Read those
// flags from Android only if neither accessibility nor device admin can lock.
fn lock_outcome(
    enabled: bool,
    running: bool,
    admin: bool,
    consent_flags: impl FnOnce() -> Result<(bool, bool)>,
) -> Result<i32> {
    let (connected, explained) = if (enabled && running) || admin {
        (false, false)
    } else {
        consent_flags()?
    };
    Ok(home_rules::lock_service(
        enabled, running, connected, explained, admin,
    ))
}

fn admin_active(ui: &mut Ui) -> Result<bool> {
    let admin = component(ui.env, ui.activity, ADMIN)?;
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

pub(crate) fn request_admin(ui: &mut Ui) -> Result {
    let admin = component(ui.env, ui.activity, ADMIN)?;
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
    let text = ui.js(&explanation)?;
    ui.env.call_method(
        &intent,
        "putExtra",
        "(Ljava/lang/String;Ljava/lang/String;)Landroid/content/Intent;",
        &[(&key).into(), (&text).into()],
    )?;
    ui.start_for_result(&intent, ADMIN_REQUEST)
}

fn lock_failed(ui: &mut Ui, error: &jni::errors::Error) -> Result {
    let cause = ui.env.exception_occurred()?;
    if !cause.is_null() {
        // A system grant can be revoked between checking it and performing
        // the lock. Inspect only the throwable type, never its message.
        ui.env.exception_clear()?;
        if ui
            .env
            .is_instance_of(&cause, "java/lang/SecurityException")?
        {
            let message = ui.s("please_turn_on_double_tap_to_unlock");
            crate::calm::toast_long(ui, &message)?;
            return ui.open_settings();
        }
        // Preserve the class for the privacy-safe reporter, which clears it.
        ui.env.throw(cause)?;
    }
    bridge::report(ui.env, "lock.perform", Some(error));
    let message = ui.s("launcher_failed_to_lock_device");
    ui.toast(&message)
}

fn off(ui: &mut Ui) -> Result {
    let path = format!("{} › {}", ui.s("settings"), ui.s("gestures"));
    let message = ui.s("lock_service_off_toast").replace("%1$s", &path);
    ui.toast(&message)
}

/// Both dismissal and a cancelled device-admin prompt restore only the
/// gesture that triggered consent. Re-selecting lock falls back to None.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
struct Revert {
    key: &'static str,
    previous: i32,
}

impl Revert {
    fn value(self, current: i32) -> Option<i32> {
        (current == LOCK_ACTION).then_some(if self.previous == LOCK_ACTION {
            NONE_ACTION
        } else {
            self.previous
        })
    }
    fn apply(self, ui: &mut Ui) -> Result {
        if let Some(value) = self.value(ui.int(self.key, LOCK_ACTION)) {
            ui.set_int(self.key, value)?;
        }
        Ok(())
    }
}

#[derive(Clone, Copy)]
enum Prompt {
    Onboarding,
    Gesture,
    Setting,
    Disconnected,
}

fn consent(ui: &mut Ui, prompt: Prompt, rollback: Option<Dismiss>) -> Result {
    let disconnected = matches!(prompt, Prompt::Disconnected);
    let title = ui.s(if disconnected {
        "lock_service_off_title"
    } else {
        "double_tap_lock"
    });
    let mut body = super::access_text(ui, "lock_consent_body", "\n\n");
    if disconnected {
        body = format!("{}\n\n{body}", ui.s("lock_service_off_body"));
    }
    let accept = ui.s("lock_consent_accept");
    let cancel = ui.s("lock_consent_decline");
    let admin =
        matches!(prompt, Prompt::Setting | Prompt::Disconnected).then(|| ui.s("lock_admin_option"));
    let decided = Rc::new(Cell::new(false));
    ui.sheet(|ui, sheet| {
        sheet.title(ui, &title)?;
        sheet.message(ui, &body)?;
        let accepted = decided.clone();
        // Ui::dismiss runs on_dismiss synchronously. Record the choice first.
        sheet.row(ui, Row::new(&accept).keep_open(), move |ui| {
            accepted.set(true);
            ui.dismiss()?;
            if matches!(prompt, Prompt::Onboarding) {
                ui.set_int("DOUBLE_TAP_ACTION", LOCK_ACTION)?;
            }
            let intent = ui.intent("android.settings.ACCESSIBILITY_SETTINGS")?;
            if let Err(err) = ui.env.call_method(
                ui.activity,
                "startActivity",
                "(Landroid/content/Intent;)V",
                &[(&intent).into()],
            ) {
                bridge::report(ui.env, "lock.settings", Some(&err));
                return off(ui);
            }
            Ok(())
        })?;
        if let Some(label) = admin {
            let alternative = decided.clone();
            let revert = rollback.clone();
            sheet.row(ui, Row::new(&label).keep_open(), move |ui| {
                alternative.set(true);
                ui.dismiss()?;
                if let Err(error) = request_admin(ui) {
                    bridge::report(ui.env, "lock.admin", Some(&error));
                    if let Some(action) = &revert {
                        action(ui)?;
                    }
                    return off(ui);
                }
                ui.state.services.admin_revert = revert.clone();
                Ok(())
            })?;
        }
        sheet.row(ui, Row::new(&cancel).dimmed().keep_open(), |ui| {
            ui.dismiss()
        })?;
        sheet.on_dismiss(move |ui| {
            ui.state.services.lock_prompt = false;
            if !decided.get()
                && let Some(action) = &rollback
            {
                action(ui)?;
            }
            Ok(())
        });
        Ok(())
    })?;
    ui.state.services.lock_prompt = true;
    Ok(())
}

impl Ui<'_, '_> {
    pub(crate) fn install_lock_target(&mut self, parent: &Obj) -> Result {
        // Keep the original invisible, non-focusable one-dp FrameLayout.
        // Its performClick emits TYPE_VIEW_CLICKED with this description.
        let target = self.view("android/widget/FrameLayout")?;
        let description = self.s("lock_layout_description");
        self.describe(&target, &description)?;
        self.set_id(&target, TARGET)?;
        self.on_click(&target, |_| Ok(()))?;
        let delegate = self
            .env
            .new_object("com/parem/launcher/rust/LockTarget", "()V", &[])?;
        self.env.call_method(
            &target,
            "setAccessibilityDelegate",
            "(Landroid/view/View$AccessibilityDelegate;)V",
            &[(&delegate).into()],
        )?;
        self.env
            .call_method(&target, "setFocusable", "(Z)V", &[false.into()])?;
        // Place the target below the content as Kotlin's fragment_home.xml did. A
        // finger on the top edge must not become an accidental lock tap.
        let params = self.env.new_object(
            "android/widget/FrameLayout$LayoutParams",
            "(II)V",
            &[MATCH.into(), self.dp(1).into()],
        )?;
        self.env
            .call_method(
                parent,
                "addView",
                "(Landroid/view/View;ILandroid/view/ViewGroup$LayoutParams;)V",
                &[(&target).into(), 0.into(), (&params).into()],
            )?
            .v()
    }

    pub(crate) fn lock_consent(
        &mut self,
        on_decline: impl Fn(&mut Ui) -> Result + 'static,
    ) -> Result {
        consent(self, Prompt::Setting, Some(Rc::new(on_decline)))
    }

    /// A listed but disconnected accessibility service cannot lock the device.
    pub(crate) fn lock_ready(&mut self) -> bool {
        let accessible = accessibility_enabled(self)
            .and_then(|enabled| if enabled { bound(self) } else { Ok(false) })
            .unwrap_or_else(|error| {
                bridge::report(self.env, "lock.access", Some(&error));
                false
            });
        accessible
            || admin_active(self).unwrap_or_else(|error| {
                bridge::report(self.env, "lock.admin", Some(&error));
                false
            })
    }

    pub(crate) fn set_lock_action(&mut self, key: &'static str) -> Result {
        // Onboarding asks before choosing a gesture. A dismissal here leaves
        // both the previous assignment and first-use disclosure untouched.
        if self.state.page == Page::Onboarding && key == "DOUBLE_TAP_ACTION" {
            return consent(self, Prompt::Onboarding, None);
        }
        let default = if key == "DOUBLE_TAP_ACTION" {
            LOCK_ACTION
        } else {
            -1
        };
        let previous = self.int(key, default);
        self.set_int(key, LOCK_ACTION)?;
        if self.lock_ready() {
            return self.refresh();
        }
        let revert = Revert { key, previous };
        self.lock_consent(move |ui| revert.apply(ui))
    }

    pub(crate) fn lock(&mut self) -> Result {
        self.lock_for("DOUBLE_TAP_ACTION")
    }

    pub(crate) fn lock_for(&mut self, key: &'static str) -> Result {
        let enabled = accessibility_enabled(self).unwrap_or_else(|e| {
            bridge::report(self.env, "lock.enabled", Some(&e));
            false
        });
        let running = enabled
            && bound(self).unwrap_or_else(|e| {
                bridge::report(self.env, "lock.bound", Some(&e));
                true
            });
        let admin = !running && admin_active(self)?;
        let outcome = lock_outcome(enabled, running, admin, || {
            // The service may have connected after this activity read its prefs.
            let prefs = prefs::open(self.env, self.activity, prefs::NAME)?;
            let mut flag = |name: &str| -> Result<bool> {
                let name = self.env.new_string(name)?;
                self.env
                    .call_method(
                        &prefs,
                        "getBoolean",
                        "(Ljava/lang/String;Z)Z",
                        &[(&name).into(), false.into()],
                    )?
                    .z()
            };
            let connected = flag(CONNECTED)?;
            Ok((connected, connected && flag(EXPLAINED)?))
        })?;
        let result = match outcome {
            0 => {
                let target = self.find(TARGET)?;
                self.env.call_method(&target, "performClick", "()Z", &[])
            }
            1 => {
                let manager = self.service("device_policy")?;
                self.env.call_method(&manager, "lockNow", "()V", &[])
            }
            2 => {
                let revert = Revert {
                    key,
                    previous: NONE_ACTION,
                };
                return consent(
                    self,
                    Prompt::Gesture,
                    Some(Rc::new(move |ui| revert.apply(ui))),
                );
            }
            3 => {
                self.set_boolean(EXPLAINED, true)?;
                return consent(self, Prompt::Disconnected, None);
            }
            _ => return off(self),
        };
        match result {
            Ok(_) => Ok(()),
            Err(error) => lock_failed(self, &error),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    const PACKAGE: &str = "com.parem.launcher.rust";

    #[test]
    fn active_lock_paths_skip_consent_reads_without_changing_the_action() {
        for flags in 0..32 {
            let enabled = flags & 1 != 0;
            let running = flags & 2 != 0;
            let admin = flags & 4 != 0;
            let connected = flags & 8 != 0;
            let explained = flags & 16 != 0;
            let mut read = false;
            let actual = lock_outcome(enabled, running, admin, || {
                read = true;
                Ok((connected, connected && explained))
            })
            .unwrap();
            assert_eq!(read, !(enabled && running || admin));
            assert_eq!(
                actual,
                home_rules::lock_service(enabled, running, connected, explained, admin)
            );
        }
    }

    #[test]
    fn decline_reverts_only_lock_and_never_restores_lock() {
        for (previous, expected) in [(LOCK_ACTION, NONE_ACTION), (-1, -1), (1, 1)] {
            let revert = Revert {
                key: "SWIPE_LEFT_ACTION",
                previous,
            };
            assert_eq!(revert.value(LOCK_ACTION), Some(expected));
            assert_eq!(revert.value(4), None);
        }
        let gesture = Revert {
            key: "DOUBLE_TAP_ACTION",
            previous: NONE_ACTION,
        };
        assert_eq!(gesture.value(LOCK_ACTION), Some(NONE_ACTION));
    }

    #[test]
    fn only_a_click_on_this_launchers_lock_area_qualifies() {
        let frame = "android.widget.FrameLayout";
        assert!(lock_click(PACKAGE, 1, PACKAGE, frame, "target", "target"));
        assert!(!lock_click(PACKAGE, 2, PACKAGE, frame, "target", "target"));
        assert!(!lock_click(PACKAGE, 1, "other", frame, "target", "target"));
        assert!(!lock_click(
            PACKAGE,
            1,
            PACKAGE,
            "android.widget.TextView",
            "target",
            "target"
        ));
        assert!(!lock_click(PACKAGE, 1, PACKAGE, frame, "other", "target"));
        assert!(!lock_click(PACKAGE, 1, PACKAGE, frame, "", ""));
    }

    #[test]
    fn enabled_component_must_match_test_id_and_original_class_exactly() {
        assert!(our_service(PACKAGE, &format!("{PACKAGE}/{LOCK}")));
        assert!(!our_service(PACKAGE, &format!("other/{LOCK}")));
        assert!(!our_service(PACKAGE, &format!("{PACKAGE}/{LOCK}Extra")));
    }
}
