//! Notification access is a system grant. The disabled-by-default component
//! is enabled only after a fresh, affirmative disclosure. Importing settings
//! never enables it, even when notification access was granted in the past.
use super::{component, keys, listener};
use crate::{
    App, Obj, Page, Result, Ui, bridge,
    calm::{fill, is_24h, time_format, to_epoch},
    now_ms,
    sheet::{Checklist, Row, set_summary},
};
use jni::JNIEnv;
use std::collections::HashSet;

const CLASS: &str = "com.parem.launcher.helper.notifications.QuietNotificationListener";
const RETURN_ROW: i32 = 8200;
/// More than Android needs to bring an item back once its hold has ended.
const REPOST_MS: i64 = 2_000;

fn manager<'j>(env: &mut JNIEnv<'j>, context: &Obj) -> Result<Obj<'j>> {
    env.call_method(
        context,
        "getPackageManager",
        "()Landroid/content/pm/PackageManager;",
        &[],
    )?
    .l()
}

// Reuse this ComponentName for the access check and requestRebind in the
// same callback. Component state and grants can change between resumes.
pub(super) fn enabled_target<'j>(env: &mut JNIEnv<'j>, context: &Obj) -> Result<Option<Obj<'j>>> {
    let manager = manager(env, context)?;
    let target = component(env, context, CLASS)?;
    let enabled = env
        .call_method(
            manager,
            "getComponentEnabledSetting",
            "(Landroid/content/ComponentName;)I",
            &[(&target).into()],
        )?
        .i()?
        == 1;
    Ok(enabled.then_some(target))
}

fn set_enabled(ui: &mut Ui, on: bool) -> Result {
    let manager = manager(ui.env, ui.activity)?;
    let target = component(ui.env, ui.activity, CLASS)?;
    // PackageManager.COMPONENT_ENABLED_STATE_{ENABLED, DISABLED}, DONT_KILL_APP
    let state: i32 = if on { 1 } else { 2 };
    ui.env
        .call_method(
            manager,
            "setComponentEnabledSetting",
            "(Landroid/content/ComponentName;II)V",
            &[(&target).into(), state.into(), 1.into()],
        )?
        .v()
}

fn has_access(ui: &mut Ui) -> Result<bool> {
    let target = component(ui.env, ui.activity, CLASS)?;
    granted(ui, &target)
}

fn granted(ui: &mut Ui, target: &Obj) -> Result<bool> {
    let manager = ui.service("notification")?;
    ui.env
        .call_method(
            manager,
            "isNotificationListenerAccessGranted",
            "(Landroid/content/ComponentName;)Z",
            &[target.into()],
        )?
        .z()
}

fn rebind(ui: &mut Ui) -> Result {
    // The isolated preview package has no listener in its manifest.
    if ui.state.package == "com.parem.launcher.rust.isolated" || listener::connected().is_some() {
        return Ok(());
    }
    let Some(target) = enabled_target(ui.env, ui.activity)? else {
        return Ok(());
    };
    if !granted(ui, &target)? {
        return Ok(());
    }
    ui.env
        .call_static_method(
            "android/service/notification/NotificationListenerService",
            "requestRebind",
            "(Landroid/content/ComponentName;)V",
            &[(&target).into()],
        )?
        .v()
}

fn settings(ui: &mut Ui, action: &str, extra: &str, value: &str) -> Result {
    let intent = ui.intent(action)?;
    let key = ui.js(extra)?;
    let text = ui.js(value)?;
    ui.env.call_method(
        &intent,
        "putExtra",
        "(Ljava/lang/String;Ljava/lang/String;)Landroid/content/Intent;",
        &[(&key).into(), (&text).into()],
    )?;
    // start_intent consumes ActivityNotFoundException. Let this propagate so
    // notification access can fall back to the generic page on OEM builds.
    ui.env
        .call_method(
            ui.activity,
            "startActivity",
            "(Landroid/content/Intent;)V",
            &[(&intent).into()],
        )?
        .v()
}

fn access_settings(ui: &mut Ui) -> Result {
    if ui.state.sdk >= 30 {
        let target = format!("{}/{CLASS}", ui.state.package);
        match settings(
            ui,
            "android.settings.NOTIFICATION_LISTENER_DETAIL_SETTINGS",
            "android.provider.extra.NOTIFICATION_LISTENER_COMPONENT_NAME",
            &target,
        ) {
            Ok(()) => return Ok(()),
            Err(error) => bridge::report(ui.env, "quiet.detail", Some(&error)),
        }
    }
    ui.start_action(
        "android.settings.ACTION_NOTIFICATION_LISTENER_SETTINGS",
        None,
    )
}

fn refresh_status(ui: &mut Ui) -> Result {
    if matches!(ui.state.page, Page::Settings | Page::Onboarding) {
        if ui.state.dialogs.is_empty() {
            return ui.refresh();
        }
        ui.state.refresh_pending = true;
    }
    Ok(())
}

fn unbind(ui: &mut Ui) -> Result {
    let Some(active) = listener::bound() else {
        return Ok(());
    };
    if let Err(error) = ui.env.call_method(&active, "requestUnbind", "()V", &[]) {
        bridge::report(ui.env, "quiet.unbind", Some(&error));
    }
    listener::disconnected(ui.env, active.as_obj())
}

/// Keep the listener until the dismissed items are back and cancelled. This
/// needs no cleanup if Parem goes away first: the filter hides nothing more,
/// and Android drops a listener whose component is off.
fn unbind_later(ui: &mut Ui) -> Result {
    listener::wind_down(true);
    ui.persistent(|ui| {
        ui.after(REPOST_MS, |ui| {
            // The user may have turned the filter on again.
            if ui.quiet_enabled() {
                listener::wind_down(false);
                return Ok(());
            }
            unbind(ui)
        })
    })
}

fn turn_off(ui: &mut Ui) -> Result {
    // Don't let a failed release strand a user in the enabled state.
    let mut released = None;
    if let Some(active) = listener::connected() {
        released = listener::release(ui.env, active.as_obj(), None)
            .inspect_err(|error| bridge::report(ui.env, "quiet.release", Some(error)))
            .ok();
        let returning = released.as_ref().is_some_and(|items| items.dismissed);
        let later = returning
            && unbind_later(ui)
                .inspect_err(|error| bridge::report(ui.env, "quiet.unbind", Some(error)))
                .is_ok();
        if !later {
            unbind(ui)?;
        }
    }
    set_enabled(ui, false)?;
    let kept = match released {
        Some(items) => items.kept,
        None => !keys::read(ui.env, ui.activity)?.snoozed.is_empty(),
    };
    if kept {
        let message = ui.s("quiet_keep_info");
        ui.toast(&message)?;
    }
    refresh_status(ui)
}

fn needs_access(ui: &mut Ui, starting: bool) -> Result {
    let title = ui.s("settings_quiet_notifications");
    let mut message = ui.s(if starting {
        "quiet_starting"
    } else {
        "quiet_needs_access_body"
    });
    // Setup can stop before access is given, with nothing hidden yet.
    if !starting && !keys::read(ui.env, ui.activity)?.snoozed.is_empty() {
        message = format!("{message}\n\n{}", ui.s("quiet_keep_info"));
    }
    let settings = ui.s("quiet_open_settings");
    let off = ui.s("quiet_turn_off");
    ui.sheet(|ui, sheet| {
        sheet.title(ui, &title)?;
        sheet.message(ui, &message)?;
        sheet.row(ui, Row::new(&settings), access_settings)?;
        sheet.row(ui, Row::new(&off).dimmed(), turn_off)?;
        Ok(())
    })
}

fn disclosure(ui: &mut Ui) -> Result {
    let title = ui.s("quiet_disclosure_title");
    let message = super::access_text(ui, "quiet_disclosure_body", "\n\n");
    let granted = has_access(ui)?;
    let agree = ui.s(if granted {
        "agree"
    } else {
        "lock_consent_accept"
    });
    let later = ui.s("quiet_not_now");
    ui.sheet(|ui, sheet| {
        sheet.title(ui, &title)?;
        sheet.message(ui, &message)?;
        sheet.row(ui, Row::new(&agree), move |ui| {
            set_enabled(ui, true)?;
            ui.resume_services()?;
            if !granted {
                access_settings(ui)?;
            }
            refresh_status(ui)
        })?;
        sheet.row(ui, Row::new(&later).dimmed(), |_| Ok(()))?;
        Ok(())
    })
}

// Hidden apps may post too. Across profiles the allowlist stores one entry
// per package. A private profile must never leak its packages into exports.
// The filter never holds the default phone and SMS apps, so a tick could not
// change anything for them.
fn choices(
    apps: &[App],
    defaults: &[String],
    label: impl Fn(&App) -> String,
) -> Vec<(String, String)> {
    let mut seen = HashSet::new();
    apps.iter()
        .filter(|app| {
            !app.private
                && !app.package.is_empty()
                && !defaults.contains(&app.package)
                && seen.insert(&app.package)
        })
        .map(|app| (app.package.clone(), label(app)))
        .collect()
}

fn pick_allowed(ui: &mut Ui, starting: bool) -> Result {
    let title = ui.s("quiet_pick_title");
    let note = ui.s("quiet_pick_note");
    let saved = listener::allowed(ui.env, ui.activity)?;
    let defaults = listener::defaults(ui.env, ui.activity).unwrap_or_else(|err| {
        bridge::report(ui.env, "quiet.defaults", Some(&err));
        Default::default()
    });
    let entries = choices(&ui.state.apps, &defaults, |app| ui.label(app));
    if entries.is_empty() {
        let message = ui.s("no_apps_found");
        return ui.toast(&message);
    }
    let initial = entries
        .iter()
        .filter(|(pkg, _)| saved.contains(pkg))
        .map(|(pkg, _)| pkg.clone())
        .collect();
    let list = Checklist::new(&title, entries)
        .note(&note)
        .selected(initial);
    ui.app_checklist(
        if starting { list } else { list.save() },
        move |ui, mut selected| {
            let before = listener::allowed(ui.env, ui.activity)?;
            // Keep an earlier tick for when another app becomes the default.
            selected.extend(defaults.iter().filter(|pkg| before.contains(*pkg)).cloned());
            ui.set_string(listener::ALLOWED, &selected.join(","))?;
            let added = selected
                .into_iter()
                .filter(|pkg| !before.contains(pkg))
                .collect();
            if release_allowed(ui, &added) {
                let message = ui.s("quiet_keep_info");
                ui.toast(&message)?;
            }
            if starting {
                disclosure(ui)?;
            }
            Ok(())
        },
    )
}

/// True when items of these apps stay hidden until their hold ends.
fn release_allowed(ui: &mut Ui, apps: &HashSet<String>) -> bool {
    if apps.is_empty() {
        return false;
    }
    let Some(active) = listener::connected() else {
        return false;
    };
    match listener::release(ui.env, active.as_obj(), Some(apps)) {
        Ok(items) => items.kept,
        Err(error) => {
            bridge::report(ui.env, "quiet.allowed", Some(&error));
            true
        }
    }
}

pub(crate) fn sync_import(ui: &mut Ui) -> Result {
    let allowed = listener::allowed(ui.env, ui.activity)?;
    release_allowed(ui, &allowed);
    Ok(())
}

fn open_item(ui: &mut Ui, app: &App, key: &str) -> Result {
    let pkg = app.package.clone();
    let profile = app.user;
    let key = key.to_owned();
    // Work-profile launches get Focus and pause, but never a personal
    // profile's time limit or exported open count.
    ui.gate_app(app, move |ui| {
        let Some(active) = listener::connected() else {
            return Ok(());
        };
        let items = listener::waiting(ui.env, active.as_obj())?;
        if let Some(item) = items
            .iter()
            .find(|item| item.key == key && item.package == pkg && item.profile == profile)
        {
            item.open(ui)?;
            // The tap action need not leave Home.
            ui.recount_held();
        }
        Ok(())
    })
}

fn dismiss_all(ui: &mut Ui) -> Result {
    let Some(active) = listener::connected() else {
        return Ok(());
    };
    let items = listener::waiting(ui.env, active.as_obj())?;
    keys::dismiss(
        ui.env,
        active.as_obj(),
        items.iter().map(|item| (item.key.as_str(), item.when)),
    )?;
    ui.recount_held();
    Ok(())
}

fn return_label(ui: &mut Ui) -> Result<String> {
    let minute = ui.int(listener::RETURN, -1);
    if !(0..1440).contains(&minute) {
        return Ok(ui.s("quiet_return_hours"));
    }
    let time = to_epoch(ui.env, now_ms(), minute)?;
    let time = time_format(ui, time, false)?;
    Ok(fill(&ui.s("quiet_return_daily"), &[&time]))
}

fn save_return(ui: &mut Ui, minute: i32) -> Result {
    // Tapping the current choice must not move the holds already running.
    if ui.int(listener::RETURN, -1) == minute {
        return Ok(());
    }
    ui.set_int(listener::RETURN, minute)?;
    if let Some(active) = listener::connected()
        && let Err(error) = listener::reschedule(ui.env, active.as_obj(), minute)
    {
        bridge::report(ui.env, "quiet.reschedule", Some(&error));
    }
    // The choice closed its own sheet, so Rules is in front again.
    let row = ui.find(RETURN_ROW)?;
    if row.is_null() {
        return Ok(());
    }
    let label = ui.s("quiet_return");
    let current = return_label(ui)?;
    set_summary(ui, &row, &label, &current)?;
    ui.describe(&row, &format!("{label}, {current}"))
}

fn pick_return(ui: &mut Ui) -> Result {
    let current = ui.int(listener::RETURN, -1);
    let daily = (0..1440).contains(&current);
    let title = ui.s("quiet_return");
    let hint = ui.s("quiet_return_hint");
    let hours = ui.s("quiet_return_hours");
    let time = ui.s("quiet_return_time");
    // Not a submenu: a choice goes back to Rules, which shows the new time.
    ui.child_sheet(|ui, sheet| {
        sheet.title(ui, &title)?;
        sheet.message(ui, &hint)?;
        sheet.row(ui, Row::new(&hours).choice(!daily), |ui| {
            save_return(ui, -1)
        })?;
        let mut row = Row::new(&time).choice(daily);
        if daily {
            row = row.summary(&return_label(ui)?);
        }
        sheet.row(ui, row, move |ui| {
            let start = if daily { current } else { 18 * 60 };
            let is_24h = is_24h(ui)?;
            ui.pick_time(&title, start, is_24h, save_return)
        })?;
        Ok(())
    })
}

/// Items leave at the end of their hold, which for a set time is just after a
/// minute tick. An idle Home would show the old count for the rest of it.
fn recount_later(ui: &mut Ui, first: Option<i64>) -> Result {
    let Some(first) = first else {
        return Ok(());
    };
    let wait = first - now_ms() + REPOST_MS;
    if wait <= 0 || ui.state.services.recount == Some(first) {
        return Ok(());
    }
    ui.state.services.recount = Some(first);
    ui.persistent(|ui| {
        ui.after(wait, move |ui| {
            if ui.state.services.recount == Some(first) {
                ui.state.services.recount = None;
                // Coming back to Home counts anyway.
                if ui.state.resumed && ui.state.page == Page::Home {
                    ui.recount_held();
                }
            }
            Ok(())
        })
    })
}

fn show_list(ui: &mut Ui) -> Result {
    let Some(active) = listener::connected() else {
        return needs_access(ui, true);
    };
    let items = match listener::waiting(ui.env, active.as_obj()) {
        Ok(items) => items,
        Err(error) => {
            bridge::report(ui.env, "quiet.list", Some(&error));
            return needs_access(ui, true);
        }
    };
    let title = ui.s("quiet_list");
    ui.sheet(|ui, sheet| {
        sheet.title(ui, &title)?;
        if items.is_empty() {
            let empty = ui.s("quiet_list_empty");
            return sheet.message(ui, &empty);
        }
        for item in items {
            let title = item.title(ui.env).unwrap_or_else(|error| {
                bridge::report(ui.env, "quiet.title", Some(&error));
                String::new()
            });
            let label = ui
                .state
                .apps
                .iter()
                .find(|app| !app.private && app.user == item.profile && app.package == item.package)
                .map_or_else(|| item.package.clone(), |app| ui.label(app));
            let text = if title.is_empty() {
                label.clone()
            } else {
                format!("{label}: {title}")
            };
            let app = App {
                package: item.package,
                user: item.profile,
                label,
                ..App::default()
            };
            let key = item.key;
            sheet.row(ui, Row::new(&text), move |ui| open_item(ui, &app, &key))?;
        }
        let dismiss = ui.s("quiet_list_dismiss_all");
        sheet.row(ui, Row::new(&dismiss).dimmed(), dismiss_all)?;
        Ok(())
    })
}

impl Ui<'_, '_> {
    /// How many items waited in the quiet list when they were last counted.
    /// Zero while the filter is off.
    pub(crate) fn held(&self) -> usize {
        listener::last_count()
    }

    /// Android hands over every held notification in full, so count them away
    /// from the main thread. Home shows the last count until the answer.
    pub(crate) fn recount_held(&mut self) {
        let Some(active) = listener::connected() else {
            return;
        };
        let asked = listener::ask();
        let shown = listener::shown();
        if let Err(error) = self.persistent(|ui| {
            ui.background_work(
                move |env, _| listener::count(env, active.as_obj(), shown.as_ref()),
                move |ui, (count, first)| {
                    if !listener::answer(asked, count) {
                        return Ok(());
                    }
                    crate::home::refresh_held(ui)?;
                    recount_later(ui, first)
                },
            )
        }) {
            bridge::report(self.env, "quiet.count", Some(&error));
        }
    }

    pub(crate) fn quiet_enabled(&mut self) -> bool {
        enabled_target(self.env, self.activity)
            .unwrap_or_else(|error| {
                bridge::report(self.env, "quiet.enabled", Some(&error));
                None
            })
            .is_some()
    }

    pub(crate) fn quiet_access(&mut self) -> bool {
        has_access(self).unwrap_or_else(|error| {
            bridge::report(self.env, "quiet.access", Some(&error));
            false
        })
    }

    pub(crate) fn resume_services(&mut self) -> Result {
        if let Err(error) = rebind(self) {
            bridge::report(self.env, "quiet.rebind", Some(&error));
        }
        Ok(())
    }

    pub(crate) fn quiet(&mut self) -> Result {
        let Some(target) = enabled_target(self.env, self.activity)? else {
            return pick_allowed(self, true);
        };
        if !granted(self, &target)? {
            return needs_access(self, false);
        }
        show_list(self)
    }

    pub(crate) fn quiet_allowed(&mut self) -> Result {
        pick_allowed(self, false)
    }

    pub(crate) fn quiet_settings(&mut self) -> Result {
        let Some(target) = enabled_target(self.env, self.activity)? else {
            return pick_allowed(self, true);
        };
        if !granted(self, &target)? {
            return needs_access(self, false);
        }
        if self.state.page == Page::Onboarding {
            return self.quiet_allowed();
        }
        let title = self.s("settings_quiet_notifications");
        let body = self.s("quiet_card_hint");
        let list = self.s("quiet_list");
        let allowed = self.s("quiet_allowed_apps");
        let silent = self.s("quiet_make_silent");
        let off = self.s("quiet_turn_off");
        self.sheet(|ui, sheet| {
            sheet.title(ui, &title)?;
            sheet.row(ui, Row::new(&list), show_list)?;
            let rules = ui.s("menu_app_rules");
            sheet.row(ui, Row::new(&rules).keep_open(), move |ui| {
                ui.submenu(|ui, sheet| {
                    let title = ui.s("menu_app_rules");
                    sheet.title(ui, &title)?;
                    sheet.message(ui, &body)?;
                    sheet.row(ui, Row::new(&allowed).keep_open(), |ui| ui.quiet_allowed())?;
                    // Android 10 cannot move a running hold. It also loses new
                    // messages in a chat already read until the hold ends, so
                    // it keeps the eight hours.
                    if ui.state.sdk >= 30 {
                        let back = ui.s("quiet_return");
                        let current = return_label(ui)?;
                        let row = Row::new(&back).summary(&current).keep_open();
                        let row = sheet.row(ui, row, pick_return)?;
                        ui.set_id(&row, RETURN_ROW)?;
                    }
                    sheet.row(ui, Row::new(&silent), move |ui| {
                        ui.state.picker_include_hidden = true;
                        let title = ui.s("quiet_make_silent");
                        ui.pick_app(title, |ui, app, previous| {
                            ui.enter(previous)?;
                            // Android's page can show only this profile's copy of an app.
                            if app.user != ui.state.user {
                                return crate::drawer::show_info(ui, &app);
                            }
                            settings(
                                ui,
                                "android.settings.APP_NOTIFICATION_SETTINGS",
                                "android.provider.extra.APP_PACKAGE",
                                &app.package,
                            )
                        })
                    })?;
                    Ok(())
                })
            })?;
            sheet.row(ui, Row::new(&off).dimmed(), turn_off)?;
            Ok(())
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn picker_is_one_row_per_public_package_without_the_default_apps() {
        let app = |package: &str, user: i32, private: bool| App {
            package: package.into(),
            label: format!("profile {user}"),
            user,
            private,
            ..App::default()
        };
        let items = [
            app("", 0, false),
            app("sms", 0, false),
            app("sms", 10, false),
            app("shared", 15, true),
            app("private", 15, true),
            app("shared", 0, false),
            app("shared", 10, false),
            app("work", 10, false),
        ];
        let defaults = [String::new(), "sms".into()];
        let visible = choices(&items, &defaults, |app| app.label.clone());
        assert_eq!(
            visible,
            [
                ("shared".into(), "profile 0".into()),
                ("work".into(), "profile 10".into())
            ]
        );
    }
}
