//! Android's inline reply lets the user keep the pairing dialog in front.
//! One explicit, one-shot PendingIntent is valid for at most five minutes.
use crate::{Obj, Result};
use jni::JNIEnv;

const CHANNEL: &str = "grayscale_pairing";
const NOTIFICATION: i32 = 0x9a1;
const RECEIVER: &str = "com.parem.launcher.helper.GrayscalePairing$Receiver";
const EXTRA: &str = "turn_on_now";
const WHEN: &str = "requested_at";
const CODE: &str = "pairing_code";
const TTL: i64 = 300_000;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Message {
    Prompt,
    Working,
    WrongCode,
    NoDialog,
    Disconnected,
    Refused,
    Failed,
    Done,
    Granted,
}
impl Message {
    fn key(self) -> &'static str {
        match self {
            Self::Prompt => "grayscale_pair_notif_text",
            Self::Working => "grayscale_pair_working",
            Self::WrongCode => "grayscale_pair_err_code",
            Self::NoDialog => "grayscale_pair_err_not_found",
            Self::Disconnected => "grayscale_pair_err_connect",
            Self::Refused => "grayscale_pair_err_refused",
            Self::Failed => "grayscale_pair_err_generic",
            Self::Done => "grayscale_pair_done",
            Self::Granted => "grayscale_pair_granted",
        }
    }
    fn reply(self) -> bool {
        !matches!(self, Self::Working | Self::Done | Self::Granted)
    }
}

fn id(env: &mut JNIEnv, context: &Obj, kind: &str, key: &str) -> Result<i32> {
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
    let name = env.new_string(key)?;
    let kind = env.new_string(kind)?;
    env.call_method(
        &resources,
        "getIdentifier",
        "(Ljava/lang/String;Ljava/lang/String;Ljava/lang/String;)I",
        &[(&name).into(), (&kind).into(), (&package).into()],
    )?
    .i()
}

fn label<'j>(env: &mut JNIEnv<'j>, context: &Obj, key: &str) -> Result<Obj<'j>> {
    let resource = id(env, context, "string", key)?;
    env.call_method(
        context,
        "getText",
        "(I)Ljava/lang/CharSequence;",
        &[resource.into()],
    )?
    .l()
}

fn elapsed(env: &mut JNIEnv) -> Result<i64> {
    env.call_static_method("android/os/SystemClock", "elapsedRealtime", "()J", &[])?
        .j()
}

fn action<'j>(env: &mut JNIEnv<'j>, context: &Obj, turn_on: bool, sdk: i32) -> Result<Obj<'j>> {
    let intent = env.new_object("android/content/Intent", "()V", &[])?;
    let receiver = env.new_string(RECEIVER)?;
    env.call_method(
        &intent,
        "setClassName",
        "(Landroid/content/Context;Ljava/lang/String;)Landroid/content/Intent;",
        &[context.into(), (&receiver).into()],
    )?;
    let extra = env.new_string(EXTRA)?;
    env.call_method(
        &intent,
        "putExtra",
        "(Ljava/lang/String;Z)Landroid/content/Intent;",
        &[(&extra).into(), turn_on.into()],
    )?;
    let when = env.new_string(WHEN)?;
    let now = elapsed(env)?;
    env.call_method(
        &intent,
        "putExtra",
        "(Ljava/lang/String;J)Landroid/content/Intent;",
        &[(&when).into(), now.into()],
    )?;
    // FLAG_CANCEL_CURRENT | FLAG_ONE_SHOT. RemoteInput requires mutable
    // pending intents on Android 12 and newer. The component is fixed.
    let flags = 0x5000_0000 | if sdk >= 31 { 0x0200_0000 } else { 0 };
    let pending = env
        .call_static_method(
            "android/app/PendingIntent",
            "getBroadcast",
            "(Landroid/content/Context;ILandroid/content/Intent;I)Landroid/app/PendingIntent;",
            &[
                context.into(),
                NOTIFICATION.into(),
                (&intent).into(),
                flags.into(),
            ],
        )?
        .l()?;
    let code = env.new_string(CODE)?;
    let input = env.new_object(
        "android/app/RemoteInput$Builder",
        "(Ljava/lang/String;)V",
        &[(&code).into()],
    )?;
    let hint = label(env, context, "grayscale_pair_code_hint")?;
    env.call_method(
        &input,
        "setLabel",
        "(Ljava/lang/CharSequence;)Landroid/app/RemoteInput$Builder;",
        &[(&hint).into()],
    )?;
    let input = env
        .call_method(&input, "build", "()Landroid/app/RemoteInput;", &[])?
        .l()?;
    let title = label(env, context, "grayscale_pair_enter_code")?;
    let builder = env.new_object(
        "android/app/Notification$Action$Builder",
        "(ILjava/lang/CharSequence;Landroid/app/PendingIntent;)V",
        &[0.into(), (&title).into(), (&pending).into()],
    )?;
    env.call_method(
        &builder,
        "addRemoteInput",
        "(Landroid/app/RemoteInput;)Landroid/app/Notification$Action$Builder;",
        &[(&input).into()],
    )?;
    env.call_method(
        &builder,
        "setAllowGeneratedReplies",
        "(Z)Landroid/app/Notification$Action$Builder;",
        &[false.into()],
    )?;
    if sdk >= 31 {
        // API 31+
        env.call_method(
            &builder,
            "setAuthenticationRequired",
            "(Z)Landroid/app/Notification$Action$Builder;",
            &[true.into()],
        )?;
    }
    env.call_method(
        &builder,
        "build",
        "()Landroid/app/Notification$Action;",
        &[],
    )?
    .l()
}

pub(super) fn post(
    env: &mut JNIEnv,
    context: &Obj,
    message: Message,
    turn_on: bool,
    sdk: i32,
) -> Result<bool> {
    let name = env.new_string("notification")?;
    let manager = env
        .call_method(
            context,
            "getSystemService",
            "(Ljava/lang/String;)Ljava/lang/Object;",
            &[(&name).into()],
        )?
        .l()?;
    if manager.is_null()
        || !env
            .call_method(&manager, "areNotificationsEnabled", "()Z", &[])?
            .z()?
    {
        return Ok(false);
    }
    let channel = env.new_string(CHANNEL)?;
    let existing = env
        .call_method(
            &manager,
            "getNotificationChannel",
            "(Ljava/lang/String;)Landroid/app/NotificationChannel;",
            &[(&channel).into()],
        )?
        .l()?;
    if existing.is_null() {
        let title = label(env, context, "grayscale")?;
        let current = env.new_object(
            "android/app/NotificationChannel",
            "(Ljava/lang/String;Ljava/lang/CharSequence;I)V",
            &[(&channel).into(), (&title).into(), 3.into()],
        )?;
        env.call_method(
            &current,
            "setSound",
            "(Landroid/net/Uri;Landroid/media/AudioAttributes;)V",
            &[(&Obj::null()).into(), (&Obj::null()).into()],
        )?;
        env.call_method(
            &manager,
            "createNotificationChannel",
            "(Landroid/app/NotificationChannel;)V",
            &[(&current).into()],
        )?;
    } else if env
        .call_method(&existing, "getImportance", "()I", &[])?
        .i()?
        == 0
    {
        return Ok(false);
    }
    let builder = env.new_object(
        "android/app/Notification$Builder",
        "(Landroid/content/Context;Ljava/lang/String;)V",
        &[context.into(), (&channel).into()],
    )?;
    let icon = id(env, context, "drawable", "ic_launcher_foreground")?;
    env.call_method(
        &builder,
        "setSmallIcon",
        "(I)Landroid/app/Notification$Builder;",
        &[icon.into()],
    )?;
    let title = label(env, context, "grayscale_pair_notif_title")?;
    let text = label(env, context, message.key())?;
    env.call_method(
        &builder,
        "setContentTitle",
        "(Ljava/lang/CharSequence;)Landroid/app/Notification$Builder;",
        &[(&title).into()],
    )?;
    env.call_method(
        &builder,
        "setContentText",
        "(Ljava/lang/CharSequence;)Landroid/app/Notification$Builder;",
        &[(&text).into()],
    )?;
    let style = env.new_object("android/app/Notification$BigTextStyle", "()V", &[])?;
    env.call_method(
        &style,
        "bigText",
        "(Ljava/lang/CharSequence;)Landroid/app/Notification$BigTextStyle;",
        &[(&text).into()],
    )?;
    env.call_method(
        &builder,
        "setStyle",
        "(Landroid/app/Notification$Style;)Landroid/app/Notification$Builder;",
        &[(&style).into()],
    )?;
    env.call_method(
        &builder,
        "setOnlyAlertOnce",
        "(Z)Landroid/app/Notification$Builder;",
        &[true.into()],
    )?;
    let timeout = if message.reply() { TTL } else { 15_000 };
    env.call_method(
        &builder,
        "setTimeoutAfter",
        "(J)Landroid/app/Notification$Builder;",
        &[timeout.into()],
    )?;
    if message.reply() {
        let action = action(env, context, turn_on, sdk)?;
        env.call_method(
            &builder,
            "addAction",
            "(Landroid/app/Notification$Action;)Landroid/app/Notification$Builder;",
            &[(&action).into()],
        )?;
    }
    let built = env
        .call_method(&builder, "build", "()Landroid/app/Notification;", &[])?
        .l()?;
    env.call_method(
        &manager,
        "notify",
        "(ILandroid/app/Notification;)V",
        &[NOTIFICATION.into(), (&built).into()],
    )?;
    Ok(true)
}

fn valid_time(created: i64, now: i64) -> bool {
    created >= 0 && (0..TTL).contains(&now.saturating_sub(created))
}

pub(super) fn reply<'j>(env: &mut JNIEnv<'j>, intent: &Obj) -> Result<Option<(bool, Obj<'j>)>> {
    let key = env.new_string(WHEN)?;
    let time = env
        .call_method(
            intent,
            "getLongExtra",
            "(Ljava/lang/String;J)J",
            &[(&key).into(), (-1i64).into()],
        )?
        .j()?;
    if !valid_time(time, elapsed(env)?) {
        return Ok(None);
    }
    let extra = env.new_string(EXTRA)?;
    let turn_on = env
        .call_method(
            intent,
            "getBooleanExtra",
            "(Ljava/lang/String;Z)Z",
            &[(&extra).into(), false.into()],
        )?
        .z()?;
    let values = env
        .call_static_method(
            "android/app/RemoteInput",
            "getResultsFromIntent",
            "(Landroid/content/Intent;)Landroid/os/Bundle;",
            &[intent.into()],
        )?
        .l()?;
    if values.is_null() {
        return Ok(None);
    }
    let code = env.new_string(CODE)?;
    let reply = env
        .call_method(
            &values,
            "getCharSequence",
            "(Ljava/lang/String;)Ljava/lang/CharSequence;",
            &[(&code).into()],
        )?
        .l()?;
    Ok(Some((turn_on, reply)))
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn replies_must_belong_to_a_recent_prompt() {
        assert!(!valid_time(-1, 20));
        assert!(!valid_time(100, 50));
        assert!(valid_time(10, TTL + 9));
        assert!(!valid_time(10, TTL + 10));
        assert!(Message::Prompt.reply());
        assert!(!Message::Working.reply());
        assert!(!Message::Done.reply());
        assert!(!Message::Granted.reply());
    }
}
