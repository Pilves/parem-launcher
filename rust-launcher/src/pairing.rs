//! Optional Full-edition grayscale setup. Only an explicit tap followed by
//! a fresh user reply can start a local pairing attempt. No background scan,
//! saved code, reusable private key, or caller-selected destination.
mod auth;
mod discovery;
mod identity;
mod notice;
mod transport;
mod wire;

use crate::{Obj, Result, Ui, bridge, calm};
use discovery::Service;
use identity::Identity;
use jni::{
    JNIEnv, JavaVM,
    objects::{GlobalRef, JClass},
};
use notice::Message;
use std::{
    panic::{AssertUnwindSafe, catch_unwind},
    sync::atomic::{AtomicBool, Ordering},
    time::{Duration, Instant},
};
use zeroize::Zeroizing;

const NOTIFY: &str = "android.permission.POST_NOTIFICATIONS";
const REQUEST_NOW: i32 = 9822;
const REQUEST_REPAIR: i32 = 9823;
static ACTIVE: AtomicBool = AtomicBool::new(false);

fn extra(ui: &mut Ui, intent: &Obj, name: &str, text: &str) -> Result {
    let name = ui.js(name)?;
    let text = ui.js(text)?;
    ui.env.call_method(
        intent,
        "putExtra",
        "(Ljava/lang/String;Ljava/lang/String;)Landroid/content/Intent;",
        &[(&name).into(), (&text).into()],
    )?;
    Ok(())
}

pub(super) fn start(ui: &mut Ui, turn_on: bool) -> Result {
    if ui.state.sdk < 30 || wire::grant_command(&ui.state.package).is_none() {
        return Ok(());
    }
    if ACTIVE.load(Ordering::Acquire) {
        let text = ui.s("grayscale_pair_working");
        return ui.toast(&text);
    }
    if ui.state.sdk >= 33 {
        let notify = ui.js(NOTIFY)?;
        if ui
            .env
            .call_method(
                ui.activity,
                "checkSelfPermission",
                "(Ljava/lang/String;)I",
                &[(&notify).into()],
            )?
            .i()?
            != 0
        {
            let permissions = ui.env.new_object_array(1, "java/lang/String", &notify)?;
            let request = if turn_on { REQUEST_NOW } else { REQUEST_REPAIR };
            ui.env.call_method(
                ui.activity,
                "requestPermissions",
                "([Ljava/lang/String;I)V",
                &[(&permissions).into(), request.into()],
            )?;
            return Ok(());
        }
    }
    begin(ui, turn_on)
}

pub(super) fn permission(ui: &mut Ui, request: i32, granted: bool) -> Result<bool> {
    if !matches!(request, REQUEST_NOW | REQUEST_REPAIR) {
        return Ok(false);
    }
    if granted {
        begin(ui, request == REQUEST_NOW)?;
    } else {
        let name = ui.js(NOTIFY)?;
        let retry = ui
            .env
            .call_method(
                ui.activity,
                "shouldShowRequestPermissionRationale",
                "(Ljava/lang/String;)Z",
                &[(&name).into()],
            )?
            .z()?;
        denied(ui, !retry)?;
    }
    Ok(true)
}

fn denied(ui: &mut Ui, open_settings: bool) -> Result {
    let text = ui.s("grayscale_pair_needs_notif");
    ui.toast(&text)?;
    if open_settings {
        let intent = ui.intent("android.settings.APP_NOTIFICATION_SETTINGS")?;
        let package = ui.state.package.clone();
        extra(ui, &intent, "android.provider.extra.APP_PACKAGE", &package)?;
        ui.start_intent(&intent)?;
    }
    Ok(())
}

fn begin(ui: &mut Ui, turn_on: bool) -> Result {
    if !notice::post(ui.env, ui.activity, Message::Prompt, turn_on, ui.state.sdk)? {
        return denied(ui, true);
    }
    let resolver = ui
        .env
        .call_method(
            ui.activity,
            "getContentResolver",
            "()Landroid/content/ContentResolver;",
            &[],
        )?
        .l()?;
    let key = ui.js("development_settings_enabled")?;
    let dev = ui
        .env
        .call_static_method(
            "android/provider/Settings$Global",
            "getInt",
            "(Landroid/content/ContentResolver;Ljava/lang/String;I)I",
            &[(&resolver).into(), (&key).into(), 0.into()],
        )?
        .i()?
        == 1;
    let intent = if dev {
        let intent = ui.intent("android.settings.APPLICATION_DEVELOPMENT_SETTINGS")?;
        extra(
            ui,
            &intent,
            ":settings:fragment_args_key",
            "toggle_adb_wireless",
        )?;
        intent
    } else {
        ui.intent("android.settings.DEVICE_INFO_SETTINGS")?
    };
    if ui
        .env
        .call_method(
            ui.activity,
            "startActivity",
            "(Landroid/content/Intent;)V",
            &[(&intent).into()],
        )
        .is_err()
    {
        ui.env.exception_clear()?;
        ui.start_action("android.settings.SETTINGS", None)?;
    }
    Ok(())
}

fn digits(text: &str) -> Option<Zeroizing<[u8; 6]>> {
    let mut out = Zeroizing::new([0; 6]);
    let mut count = 0;
    for byte in text.bytes() {
        if byte == b'-' || byte == b' ' {
            continue;
        }
        if !byte.is_ascii_digit() || count >= 6 {
            return None;
        }
        out[count] = byte;
        count += 1;
    }
    (count == 6).then_some(out)
}

fn attempt(
    env: &mut JNIEnv,
    context: &Obj,
    class: &JClass,
    code: Zeroizing<[u8; 6]>,
    command: &[u8],
    turn_on: bool,
    until: Instant,
) -> Result<Message> {
    let Some(&port) = discovery::ports(env, context, class, Service::Pair, until)?.first() else {
        return Ok(Message::NoDialog);
    };
    let Some(identity) = Identity::generate(env)? else {
        return Ok(Message::Failed);
    };
    let paired = transport::pair(identity, &code, port, until);
    drop(code);
    let paired = match paired {
        Ok(paired) => paired,
        Err(transport::Failure::Code) => return Ok(Message::WrongCode),
        Err(transport::Failure::Connection) => return Ok(Message::Failed),
    };
    let ports = discovery::ports(env, context, class, Service::Connect, until)?;
    if ports.is_empty() {
        return Ok(Message::Disconnected);
    }
    let sent = paired.grant(&ports, command);
    // Check Android directly even when the connection closed prematurely.
    Ok(match calm::paired(env, context, turn_on)? {
        Some(true) => Message::Done,
        Some(false) => Message::Granted,
        None if sent => Message::Refused,
        None => Message::Failed,
    })
}

struct Active;
impl Drop for Active {
    fn drop(&mut self) {
        ACTIVE.store(false, Ordering::Release);
    }
}

// Finish the asynchronous broadcast even on a caught panic, a failed thread
// start or an exception from NotificationManager.
struct Pending {
    vm: JavaVM,
    result: GlobalRef,
    _active: Active,
}
impl Drop for Pending {
    fn drop(&mut self) {
        if let Ok(mut env) = self.vm.attach_current_thread()
            && let Err(e) = env.call_method(&self.result, "finish", "()V", &[])
        {
            bridge::report(&mut env, "finish pairing", Some(&e));
        }
    }
}

#[unsafe(export_name = "Java_com_parem_launcher_helper_GrayscalePairing_00024Receiver_onReceive")]
pub extern "system" fn receive<'j>(
    env: JNIEnv<'j>,
    receiver: Obj<'j>,
    context: Obj<'j>,
    intent: Obj<'j>,
) {
    bridge::guard(env, "grayscale pairing", |env| {
        let sdk = env
            .get_static_field("android/os/Build$VERSION", "SDK_INT", "I")?
            .i()?;
        if sdk < 30 || intent.is_null() {
            return Ok(());
        }
        let package = env
            .call_method(&context, "getPackageName", "()Ljava/lang/String;", &[])?
            .l()?;
        let Some(command) = wire::grant_command(&bridge::to_string(env, &package)?) else {
            return Ok(());
        };
        let Some((turn_on, reply)) = notice::reply(env, &intent)? else {
            return Ok(());
        };
        if ACTIVE
            .compare_exchange(false, true, Ordering::AcqRel, Ordering::Acquire)
            .is_err()
        {
            return Ok(());
        }
        let active = Active;
        let code = digits(&Zeroizing::new(bridge::to_string(env, &reply)?));
        let Some(code) = code else {
            notice::post(env, &context, Message::WrongCode, turn_on, sdk)?;
            return Ok(());
        };
        let until = Instant::now() + Duration::from_secs(8);
        let vm = env.get_java_vm()?;
        let app = env
            .call_method(
                &context,
                "getApplicationContext",
                "()Landroid/content/Context;",
                &[],
            )?
            .l()?;
        let app = env.new_global_ref(app)?;
        // Resolve with the app class loader before moving to an attached worker.
        let class = env.find_class("com/parem/launcher/rust/LocalServices")?;
        let listener = env.new_global_ref(class)?;
        if !notice::post(env, &context, Message::Working, turn_on, sdk)? {
            return Ok(());
        }
        let result = env
            .call_method(
                &receiver,
                "goAsync",
                "()Landroid/content/BroadcastReceiver$PendingResult;",
                &[],
            )?
            .l()?;
        let global = match env.new_global_ref(&result) {
            Ok(global) => global,
            Err(e) => {
                bridge::report(env, "pairing references", Some(&e));
                env.call_method(result, "finish", "()V", &[])?;
                return Ok(());
            }
        };
        let pending = Pending {
            vm,
            result: global,
            _active: active,
        };
        let spawn = std::thread::Builder::new()
            .name("grayscale-setup".into())
            .spawn(move || {
                let Ok(mut env) = pending.vm.attach_current_thread() else {
                    return;
                };
                let context = app.as_obj();
                let outcome = catch_unwind(AssertUnwindSafe(|| {
                    let class = JClass::from(env.new_local_ref(&listener)?);
                    attempt(&mut env, context, &class, code, &command, turn_on, until)
                }));
                let message = match outcome {
                    Ok(Ok(message)) => message,
                    Ok(Err(e)) => {
                        bridge::report(&mut env, "grayscale setup", Some(&e));
                        Message::Failed
                    }
                    Err(_) => {
                        bridge::report(&mut env, "grayscale setup", None);
                        Message::Failed
                    }
                };
                if let Err(e) = notice::post(&mut env, context, message, turn_on, sdk) {
                    bridge::report(&mut env, "grayscale notification", Some(&e));
                }
                drop(env);
                drop(pending);
            });
        if spawn.is_err() {
            notice::post(env, &context, Message::Failed, turn_on, sdk)?;
        }
        Ok(())
    });
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_a_single_six_digit_code_is_accepted() {
        assert_eq!(*digits(" 012-345 ").unwrap(), *b"012345");
        for bad in ["", "1234", "1234567", "345xyz678", "123\n456", "abcdef"] {
            assert!(digits(bad).is_none());
        }
    }
}
