//! Android supplies date, time zone and battery changes only while Home
//! is visible. A minute tick updates usage totals and weather freshness.
use crate::{Obj, Page, Result, Ui, bridge};
use jni::objects::GlobalRef;

const BATTERY: &str = "android.intent.action.BATTERY_CHANGED";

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
        "android.intent.action.TIME_TICK",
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

pub(super) fn observe(ui: &mut Ui) {
    if !ui.state.resumed || !ui.state.home.labels.visible {
        stop_clock(ui);
        return;
    }
    let show = !ui.boolean("STATUS_BAR", false);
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
    if ui.str(&action)? == BATTERY {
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
