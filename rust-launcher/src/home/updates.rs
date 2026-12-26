//! Android supplies date, time zone and battery changes only while Home
//! is visible. Minute ticks keep the time, weather freshness and the number
//! of held notifications current.
use crate::{Obj, Page, Result, Ui, bridge};
use jni::objects::GlobalRef;

const BATTERY: &str = "android.intent.action.BATTERY_CHANGED";
const TIME_TICK: &str = "android.intent.action.TIME_TICK";

pub(super) struct Updates {
    receiver: GlobalRef,
    // None means no battery subscription. Zero hides an unknown or empty value.
    pub level: Option<i32>,
}

fn percentage(raw: i32, scale: i32) -> i32 {
    let value = if scale > 0 {
        i64::from(raw) * 100 / i64::from(scale)
    } else {
        i64::from(raw)
    };
    if (1..=100).contains(&value) {
        value as i32
    } else {
        0
    }
}

fn battery(ui: &mut Ui, intent: &Obj) -> Result<i32> {
    if intent.is_null() {
        return Ok(0);
    }
    let mut extra = |key| -> Result<i32> {
        let name = ui.js(key)?;
        ui.env
            .call_method(
                intent,
                "getIntExtra",
                "(Ljava/lang/String;I)I",
                &[(&name).into(), (-1).into()],
            )?
            .i()
    };
    Ok(percentage(extra("level")?, extra("scale")?))
}

fn subscribe(ui: &mut Ui, show_battery: bool) -> Result {
    let receiver = ui.env.new_object(
        "com/parem/launcher/rust/ClockUpdates",
        "(Landroid/app/Activity;)V",
        &[ui.activity.into()],
    )?;
    let receiver = ui.env.new_global_ref(&receiver)?;
    let filter = ui
        .env
        .new_object("android/content/IntentFilter", "()V", &[])?;
    for action in [
        TIME_TICK,
        "android.intent.action.DATE_CHANGED",
        "android.intent.action.TIMEZONE_CHANGED",
        "android.intent.action.TIME_SET",
    ]
    .into_iter()
    .chain(show_battery.then_some(BATTERY))
    {
        let value = ui.js(action)?;
        ui.env.call_method(
            &filter,
            "addAction",
            "(Ljava/lang/String;)V",
            &[(&value).into()],
        )?;
    }
    // Only the Android system sends these protected broadcasts.
    let flags: i32 = if ui.state.sdk >= 33 { 4 } else { 0 };
    let sticky = ui.env.call_method(ui.activity, "registerReceiver",
        "(Landroid/content/BroadcastReceiver;Landroid/content/IntentFilter;I)Landroid/content/Intent;",
        &[receiver.as_obj().into(), (&filter).into(), flags.into()])?.l()?;
    // Record ownership before reading extras so failed decoding cannot leak a subscription.
    ui.state.home.updates = Some(Updates {
        receiver,
        level: show_battery.then_some(0),
    });
    if show_battery {
        let level = battery(ui, &sticky)?;
        if let Some(active) = &mut ui.state.home.updates {
            active.level = Some(level);
        }
    }
    Ok(())
}

// The format setting may change without a time broadcast, for example
// from another window. Keep one observer per Activity across quick app
// switches. It watches only the time format and has no periodic work.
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

fn watch_format(ui: &mut Ui) -> Result {
    let handler = ui.handler()?;
    let observer = ui.env.new_object(
        "com/parem/launcher/rust/ClockFormat",
        "(Landroid/app/Activity;Landroid/os/Handler;)V",
        &[ui.activity.into(), handler.as_obj().into()],
    )?;
    let observer = ui.env.new_global_ref(observer)?;
    let key = ui.js("time_12_24")?;
    let uri = ui
        .env
        .call_static_method(
            "android/provider/Settings$System",
            "getUriFor",
            "(Ljava/lang/String;)Landroid/net/Uri;",
            &[(&key).into()],
        )?
        .l()?;
    let resolver = resolver(ui)?;
    ui.env.call_method(
        resolver,
        "registerContentObserver",
        "(Landroid/net/Uri;ZLandroid/database/ContentObserver;)V",
        &[(&uri).into(), false.into(), observer.as_obj().into()],
    )?;
    ui.state.home.format = Some(observer);
    Ok(())
}

// Android reports colours only once it has worked them out, also for a live
// wallpaper. Asking after WALLPAPER_CHANGED could hold up Home until the new
// picture is cropped and decoded.
fn watch_colors(ui: &mut Ui) -> Result {
    let manager = ui.service("wallpaper")?;
    if manager.is_null() {
        return Ok(());
    }
    let listener = ui.listener(0)?;
    let listener = ui.env.new_global_ref(listener)?;
    let handler = ui.handler()?;
    ui.env.call_method(
        manager,
        "addOnColorsChangedListener",
        "(Landroid/app/WallpaperManager$OnColorsChangedListener;Landroid/os/Handler;)V",
        &[listener.as_obj().into(), handler.as_obj().into()],
    )?;
    ui.state.home.colors = Some(listener);
    Ok(())
}

pub(crate) fn release_clock(ui: &mut Ui) {
    stop_clock(ui);
    if let Some(listener) = ui.state.home.colors.take()
        && let Err(error) = ui.service("wallpaper").and_then(|manager| {
            ui.env.call_method(
                manager,
                "removeOnColorsChangedListener",
                "(Landroid/app/WallpaperManager$OnColorsChangedListener;)V",
                &[listener.as_obj().into()],
            )
        })
    {
        bridge::report(ui.env, "wallpaper.release", Some(&error));
    }
    if let Some(observer) = ui.state.home.format.take()
        && let Err(error) = resolver(ui).and_then(|resolver| {
            ui.env.call_method(
                resolver,
                "unregisterContentObserver",
                "(Landroid/database/ContentObserver;)V",
                &[observer.as_obj().into()],
            )
        })
    {
        bridge::report(ui.env, "clock.release", Some(&error));
    }
}

pub(crate) fn format_changed(ui: &mut Ui, observer: &Obj) -> Result {
    if ui.state.resumed
        && ui.state.page == Page::Home
        && ui.state.home.labels.show_time
        && let Some(active) = &ui.state.home.format
        && ui.env.is_same_object(active, observer)?
    {
        super::clock::update_date(ui)?;
    }
    Ok(())
}

pub(super) fn observe(ui: &mut Ui) {
    // One listener per Activity, like the time format. Resume also checks.
    if ui.state.resumed
        && !ui.state.eink
        && ui.state.home.colors.is_none()
        && let Err(error) = watch_colors(ui)
    {
        bridge::report(ui.env, "wallpaper.colors", Some(&error));
    }
    let labels = &ui.state.home.labels;
    let live = labels.visible || labels.quiet;
    if !ui.state.resumed || !live {
        stop_clock(ui);
        return;
    }
    if ui.state.home.labels.show_time
        && ui.state.home.format.is_none()
        && let Err(error) = watch_format(ui)
    {
        // TIME_TICK and onResume also check the preference.
        bridge::report(ui.env, "clock.format", Some(&error));
    }
    let show = ui.state.home.labels.visible && !ui.boolean("STATUS_BAR", false);
    if ui
        .state
        .home
        .updates
        .as_ref()
        .is_some_and(|active| active.level.is_some() == show)
    {
        return;
    }
    stop_clock(ui);
    if let Err(error) = subscribe(ui, show) {
        bridge::report(ui.env, "clock.subscribe", Some(&error));
        stop_clock(ui);
    }
}

pub(crate) fn stop_clock(ui: &mut Ui) {
    if let Some(active) = ui.state.home.updates.take()
        && let Err(error) = ui.env.call_method(
            ui.activity,
            "unregisterReceiver",
            "(Landroid/content/BroadcastReceiver;)V",
            &[active.receiver.as_obj().into()],
        )
    {
        bridge::report(ui.env, "clock.unsubscribe", Some(&error));
    }
}

pub(crate) fn clock_changed(ui: &mut Ui, receiver: &Obj, intent: &Obj) -> Result {
    let Some(active) = &ui.state.home.updates else {
        return Ok(());
    };
    if !ui.state.resumed
        || ui.state.page != Page::Home
        || !ui.env.is_same_object(&active.receiver, receiver)?
    {
        return Ok(());
    }
    let previous = active.level;
    let action = ui
        .env
        .call_method(intent, "getAction", "()Ljava/lang/String;", &[])?
        .l()?;
    let action = ui.str(&action)?;
    if action == TIME_TICK {
        super::clock::minute_tick(ui)
    } else if action == BATTERY {
        let Some(old) = previous else { return Ok(()) };
        let level = battery(ui, intent)?;
        // Temperature and voltage can change many times between percentage points.
        if old != level
            && let Some(active) = &mut ui.state.home.updates
        {
            active.level = Some(level);
            super::clock::update_date(ui)?;
        }
        Ok(())
    } else {
        super::clock::refresh_clock(ui)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn read_the_reported_scale_without_overflow_or_invalid_percentages() {
        assert_eq!(percentage(37, 100), 37);
        assert_eq!(percentage(5, 8), 62);
        assert_eq!(percentage(1, 2), 50);
        assert_eq!(percentage(40, -1), 40);
        assert_eq!(percentage(0, 100), 0);
        assert_eq!(percentage(-1, 100), 0);
        assert_eq!(percentage(101, 100), 0);
        assert_eq!(percentage(i32::MAX, i32::MAX), 100);
        assert_eq!(percentage(i32::MAX, 1), 0);
    }
}
