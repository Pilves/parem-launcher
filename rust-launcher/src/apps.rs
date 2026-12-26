//! Profile-aware app discovery and launch. The worker snapshot contains raw
//! labels. User aliases, hidden rows and search policy are applied at display.
mod icons;
mod intents;
mod list;

use crate::{Obj, Page, Result, Ui, bridge, drawer, home::HomeCandidate};
pub(crate) use icons::Icons;
use jni::{JNIEnv, objects::JString};
pub(crate) use list::{collator, profile_id, sort_key};
use std::sync::atomic::{AtomicI64, Ordering};

// The usage lookback lives across activities. A display change or a freshly
// unlocked profile requires new drawer rows, but no replay of yesterday's
// events. Package changes and gaps in monitoring invalidate the lookback.
static PACKAGE_STAMP: AtomicI64 = AtomicI64::new(0);

pub(crate) fn package_stamp() -> i64 {
    PACKAGE_STAMP.load(Ordering::Relaxed)
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub(crate) struct App {
    pub label: String,
    pub package: String,
    pub activity: String,
    pub user: i32,
    pub private: bool,
    pub installed: i64,
    /// On a card or drive that can be taken out for a while.
    pub external: bool,
}
impl App {
    pub fn user_string(&self) -> String {
        format!("UserHandle{{{}}}", self.user)
    }
    pub fn key(&self) -> String {
        format!("{}|UserHandle{{{}}}", self.package, self.user)
    }
}

/// For JNI methods declared to return String. CharSequence and other
/// objects still need toString before reading the characters.
pub(crate) fn java_string(env: &mut JNIEnv, value: Obj) -> Result<String> {
    if value.is_null() {
        return Ok(String::new());
    }
    Ok(env.get_string(&JString::from(value))?.into())
}

/// Keep the stored identity until the visible picker rows are known. A stale
/// activity, a hidden profile or an ambiguous package must not select a
/// different app for the "current" hint.
#[derive(Clone, Debug)]
pub(crate) struct Selection {
    package: String,
    activity: String,
    user: Option<i32>,
}

impl Selection {
    pub fn new(package: String, activity: String, user: String) -> Option<Self> {
        if package.trim().is_empty() {
            return None;
        }
        let user = if user.is_empty() {
            None
        } else {
            let id: i32 = user
                .strip_prefix("UserHandle{")?
                .strip_suffix('}')?
                .parse()
                .ok()?;
            if id < 0 || user != format!("UserHandle{{{id}}}") {
                return None;
            }
            Some(id)
        };
        Some(Self {
            package,
            activity,
            user,
        })
    }

    pub fn index<'a>(&self, apps: impl Iterator<Item = &'a App>, owner: i32) -> Option<usize> {
        let flags: Vec<_> = apps
            .map(|app| {
                if app.private {
                    return 0;
                }
                i32::from(app.package == self.package)
                    | (i32::from(app.activity == self.activity) << 1)
                    | (i32::from(Some(app.user) == self.user) << 2)
                    | (i32::from(app.user == owner) << 3)
            })
            .collect();
        usize::try_from(crate::home_rules::picker_index(
            &flags,
            !self.activity.is_empty(),
            self.user.is_some(),
        ))
        .ok()
    }
}

pub(crate) fn dialer(ui: &mut Ui) -> Result<String> {
    let manager = ui.service("telecom")?;
    if manager.is_null() {
        return Ok(String::new());
    }
    let s = ui
        .env
        .call_method(
            &manager,
            "getDefaultDialerPackage",
            "()Ljava/lang/String;",
            &[],
        )?
        .l()?;
    ui.str(&s)
}

fn service<'j>(env: &mut JNIEnv<'j>, ctx: &Obj, name: &str) -> Result<Obj<'j>> {
    let key = env.new_string(name)?;
    env.call_method(
        ctx,
        "getSystemService",
        "(Ljava/lang/String;)Ljava/lang/Object;",
        &[(&key).into()],
    )?
    .l()
}

fn find_app<'a>(apps: &'a [App], user: i32, key: &str) -> Option<&'a App> {
    let (package, profile) = key
        .split_once('|')
        .map_or((key, None), |(p, u)| (p, Some(u)));
    let matches = || apps.iter().filter(|a| !a.private && a.package == package);
    if let Some(profile) = profile {
        return matches().find(|a| a.user_string() == profile);
    }
    matches()
        .find(|a| a.user == user)
        .or_else(|| matches().next())
}

fn user_handle<'j>(env: &mut JNIEnv<'j>, id: i32) -> Result<Obj<'j>> {
    let uid = id
        .checked_mul(100_000)
        .filter(|n| *n >= 0)
        .ok_or(jni::errors::Error::NullPtr("invalid user"))?;
    env.call_static_method(
        "android/os/UserHandle",
        "getUserHandleForUid",
        "(I)Landroid/os/UserHandle;",
        &[uid.into()],
    )?
    .l()
}

/// The profile that a broadcast says was removed, not just locked or paused.
fn removed_profile(ui: &mut Ui, intent: &Obj) -> Result<Option<i32>> {
    let action = ui
        .env
        .call_method(intent, "getAction", "()Ljava/lang/String;", &[])?
        .l()?;
    if !java_string(ui.env, action)?.ends_with("PROFILE_REMOVED") {
        return Ok(None);
    }
    let key = ui.js("android.intent.extra.USER")?;
    let user = ui
        .env
        .call_method(
            intent,
            "getParcelableExtra",
            "(Ljava/lang/String;)Landroid/os/Parcelable;",
            &[(&key).into()],
        )?
        .l()?;
    Ok(list::profile_id(&bridge::to_string(ui.env, &user)?))
}

fn upgrade_hidden(
    hidden: std::collections::BTreeSet<String>,
    owner: i32,
) -> std::collections::BTreeSet<String> {
    hidden
        .into_iter()
        .map(|key| {
            if key.contains('|') {
                key
            } else {
                format!("{key}|UserHandle{{{owner}}}")
            }
        })
        .collect()
}

/// The clocks Parem picks by itself on a new install, best first.
pub(crate) const CLOCKS: [&str; 4] = [
    "com.google.android.deskclock",
    "com.sec.android.app.clockpackage",
    "com.oneplus.deskclock",
    "com.miui.clock",
];

fn preferred_clock(apps: &[App], owner: i32) -> Option<&App> {
    CLOCKS.iter().find_map(|&package| {
        apps.iter().find(|app| {
            app.package == package && app.user == owner && !app.private && !app.activity.is_empty()
        })
    })
}

impl<'j> Ui<'_, 'j> {
    pub fn service(&mut self, name: &str) -> Result<Obj<'j>> {
        service(self.env, self.activity, name)
    }
    pub fn app(&self, key: &str) -> Option<App> {
        find_app(&self.state.apps, self.state.user, key).cloned()
    }
    pub fn label(&self, app: &App) -> String {
        if app.user == self.state.user && !app.private {
            let alias = self.string(&format!("RENAME_{}", app.package));
            if !alias.is_empty() {
                return alias;
            }
        }
        app.label.clone()
    }
    /// The name to show for an app that a setting saved.
    pub(crate) fn saved_label(&self, package: &str, user: &str) -> Option<String> {
        let app = if user.is_empty() {
            self.app(package)
        } else {
            self.app(&format!("{package}|{user}"))
        };
        app.map(|app| self.label(&app))
    }
    /// The string key for a profile that is not the user's own.
    pub(crate) fn profile_name(&self, user: i32) -> &'static str {
        if self.state.private_users.contains(&user) {
            "private_space"
        } else if self.state.clone_users.contains(&user) {
            "a11y_clone_profile"
        } else {
            "a11y_work_profile"
        }
    }
    pub fn user_handle(&mut self, id: i32) -> Result<Obj<'j>> {
        user_handle(self.env, id)
    }
    fn component(&mut self, app: &App) -> Result<Obj<'j>> {
        let package = self.js(&app.package)?;
        let name = self.js(&app.activity)?;
        self.env.new_object(
            "android/content/ComponentName",
            "(Ljava/lang/String;Ljava/lang/String;)V",
            &[(&package).into(), (&name).into()],
        )
    }
    fn register_monitor(&mut self) -> Result {
        let launcher = self.service("launcherapps")?;
        let callback = self.env.new_object(
            "com/parem/launcher/rust/AppChanges",
            "(Landroid/app/Activity;)V",
            &[self.activity.into()],
        )?;
        self.env.call_method(
            &launcher,
            "registerCallback",
            "(Landroid/content/pm/LauncherApps$Callback;)V",
            &[(&callback).into()],
        )?;
        self.state.monitor = Some(self.env.new_global_ref(callback)?);
        Ok(())
    }
    // Private Space locks and unlocks need not deliver a package callback, and
    // removing a profile delivers none. Keep this receiver for the activity
    // lifetime, including trips to Settings.
    fn register_profiles(&mut self) -> Result {
        // Only the Android system sends these protected broadcasts.
        let flags: i32 = if self.state.sdk >= 33 { 4 } else { 0 };
        let receiver = self.env.new_object(
            "com/parem/launcher/rust/ProfileChanges",
            "(Landroid/app/Activity;)V",
            &[self.activity.into()],
        )?;
        let receiver = self.env.new_global_ref(receiver)?;
        let filter = self
            .env
            .new_object("android/content/IntentFilter", "()V", &[])?;
        // From these versions on, only the system can send them. Before, any
        // app could, and so empty the shortcuts of an existing profile.
        for (action, since) in [
            ("android.intent.action.MANAGED_PROFILE_REMOVED", 29),
            ("android.intent.action.PROFILE_REMOVED", 34),
            ("android.intent.action.PROFILE_AVAILABLE", 35),
            ("android.intent.action.PROFILE_UNAVAILABLE", 35),
        ] {
            if self.state.sdk < since {
                continue;
            }
            let name = self.js(action)?;
            self.env.call_method(
                &filter,
                "addAction",
                "(Ljava/lang/String;)V",
                &[(&name).into()],
            )?;
        }
        self.env.call_method(self.activity, "registerReceiver",
            "(Landroid/content/BroadcastReceiver;Landroid/content/IntentFilter;I)Landroid/content/Intent;",
            &[receiver.as_obj().into(), (&filter).into(), flags.into()])?;
        self.state.profile_monitor = Some(receiver);
        Ok(())
    }

    fn watches_profiles(&self) -> bool {
        self.state.package != "com.parem.launcher.rust.isolated"
    }

    pub(super) fn profile_quiet(&mut self, user: i32) -> Result<bool> {
        let service = self.service("user")?;
        let profile = self.user_handle(user)?;
        self.env
            .call_method(
                &service,
                "isQuietModeEnabled",
                "(Landroid/os/UserHandle;)Z",
                &[(&profile).into()],
            )?
            .z()
    }

    pub(super) fn needs_profile_refresh(&mut self) -> bool {
        if self.watches_profiles() && self.state.profile_monitor.is_none() {
            return true;
        }
        // Pausing strips private labels. Only a complete snapshot of profiles
        // still known to be locked is safe to reuse without reading them again.
        for index in 0..self.state.private_users.len() {
            let user = self.state.private_users[index];
            if !self.state.apps_ready {
                return true;
            }
            match self.profile_quiet(user) {
                Ok(true) => {}
                Ok(false) => return true,
                Err(_) => {
                    let _ = self.env.exception_clear();
                    return true;
                }
            }
        }
        false
    }

    pub fn monitor_apps(&mut self) -> Result {
        PACKAGE_STAMP.fetch_add(1, Ordering::Relaxed);
        if let Err(e) = self.register_monitor() {
            bridge::report(self.env, "listen for app changes", Some(&e));
        }
        if self.watches_profiles()
            && let Err(e) = self.register_profiles()
        {
            bridge::report(self.env, "listen for profile changes", Some(&e));
        }
        Ok(())
    }
    pub fn unmonitor_apps(&mut self) -> Result {
        if let Some(receiver) = self.state.profile_monitor.take()
            && let Err(e) = self.env.call_method(
                self.activity,
                "unregisterReceiver",
                "(Landroid/content/BroadcastReceiver;)V",
                &[receiver.as_obj().into()],
            )
        {
            bridge::report(self.env, "unregister profiles", Some(&e));
        }
        if let Some(callback) = self.state.monitor.take() {
            let launcher = self.service("launcherapps")?;
            self.env.call_method(
                &launcher,
                "unregisterCallback",
                "(Landroid/content/pm/LauncherApps$Callback;)V",
                &[callback.as_obj().into()],
            )?;
        }
        Ok(())
    }
    pub fn cancel_launch(&mut self) {
        self.state.launch_epoch = self.state.launch_epoch.wrapping_add(1);
        self.state.on_apps = None;
    }

    /// The first tap on a work shortcut can beat the first profile query.
    /// Keep a single intent only while that same Home is still in front.
    pub fn after_apps(&mut self, action: impl Fn(&mut Ui) -> Result + 'static) -> Result {
        self.cancel_launch();
        if self.state.loading_apps {
            self.state.on_apps = Some(Box::new(action));
            return Ok(());
        }
        action(self)
    }

    pub fn invalidate_apps(&mut self) -> Result {
        PACKAGE_STAMP.fetch_add(1, Ordering::Relaxed);
        crate::services::apps_changed();
        self.state.icons = Icons::default();
        self.invalidate_profiles()
    }

    // Profile changes replace the drawer snapshot, without evicting personal
    // icons or invalidating the package-scoped usage history.
    pub(super) fn invalidate_profiles(&mut self) -> Result {
        self.state.apps_ready = false;
        self.state.stale = true;
        self.state.app_generation = self.state.app_generation.wrapping_add(1);
        let epoch = self.state.app_generation;
        if self.state.resumed {
            self.hide_private_apps()?;
            self.persistent(|ui| {
                ui.after(70, move |ui| {
                    if ui.state.app_generation == epoch && ui.state.stale && ui.state.resumed {
                        ui.reload_apps()?;
                    }
                    Ok(())
                })
            })?;
        }
        Ok(())
    }
    pub(crate) fn profiles_changed(&mut self, intent: &Obj) -> Result {
        self.invalidate_profiles()?;
        // The rescan drops its apps. Its shortcuts can never open again.
        if let Some(user) = removed_profile(self, intent)?
            && user != self.state.user
            && HomeCandidate::clear_profile(self, user)?
            && self.state.page == Page::Home
        {
            self.home_apps_ready(true, false)?;
        }
        Ok(())
    }
    pub fn hide_private_apps(&mut self) -> Result {
        if self.state.apps.iter().any(|a| a.private) {
            self.state.apps.retain(|a| !a.private);
            self.dismiss_private_checklist()?;
            // Private drawables never enter the cache. Invalidate their
            // pending deliveries without rereading the personal icon pack.
            self.state.icons.cancel();
            self.state.apps_ready = false;
            if self.state.page == Page::Drawer {
                drawer::apps_ready(self)?;
            }
        }
        Ok(())
    }

    pub fn reload_apps(&mut self) -> Result {
        if !self.boolean("HIDDEN_APPS_UPDATED", false) {
            let upgraded = upgrade_hidden(self.strings("HIDDEN_APPS"), self.state.user);
            use crate::prefs::Value;
            self.set_group([
                ("HIDDEN_APPS", Value::Strings(upgraded)),
                ("HIDDEN_APPS_UPDATED", Value::Boolean(true)),
            ])?;
        }
        self.state.app_generation = self.state.app_generation.wrapping_add(1);
        let epoch = self.state.app_generation;
        let sdk = self.state.sdk;
        let owner = self.state.user;
        let package = self.state.package.clone();
        let stamp = package_stamp();
        self.state.apps_ready = false;
        self.state.stale = false;
        self.state.loading_apps = true;
        self.persistent(|ui| {
            ui.background_work(
                move |env, ctx| {
                    let mut snapshot = list::Snapshot::default();
                    if let Err(err) = snapshot.read(env, ctx, sdk, owner, &package) {
                        bridge::report(env, "app list", Some(&err));
                        snapshot.complete = false;
                    }
                    let removed = if stamp == package_stamp() {
                        snapshot
                            .removed(env, ctx, sdk, owner, HomeCandidate::seen())
                            .unwrap_or_else(|e| {
                                // Discovery is still valid when confirmation is unavailable.
                                bridge::report(env, "Home package check", Some(&e));
                                Vec::new()
                            })
                    } else {
                        Vec::new()
                    };
                    HomeCandidate::remember(&snapshot.apps);
                    Ok((snapshot, removed))
                },
                move |ui, (mut snapshot, removed)| {
                    if epoch != ui.state.app_generation {
                        return Ok(());
                    }
                    let current = stamp == package_stamp() && !ui.state.stale;
                    ui.state.loading_apps = false;
                    ui.state.profiles = snapshot.profiles;
                    ui.state.private_users = snapshot.private;
                    ui.state.clone_users = snapshot.clones;
                    if !ui.state.resumed {
                        snapshot.apps.retain(|a| !a.private);
                    }
                    // A configuration reload can observe a lock even before
                    // the broadcast arrives. Close any picker with stale labels.
                    if !ui.state.dialogs.is_empty()
                        && ui.state.apps.iter().any(|a| a.private)
                        && ui.state.apps != snapshot.apps
                    {
                        ui.dismiss_private_checklist()?;
                    }
                    let icons_changed = ui.state.page == Page::Home
                        && ui.boolean("SHOW_ICONS", false)
                        && (!ui.state.icons.is_current() || ui.state.apps != snapshot.apps);
                    ui.state.apps = snapshot.apps;
                    if snapshot.complete
                        && std::mem::take(&mut ui.state.choose_clock)
                        && ui.string("CLOCK_APP_PACKAGE").is_empty()
                        && let Some(clock) = preferred_clock(&ui.state.apps, owner).cloned()
                    {
                        ui.save_app_link("CLOCK_APP", Some(clock))?;
                    }
                    ui.state.apps_ready = snapshot.complete;
                    ui.state.stale = !snapshot.complete || !current;
                    // Saved slots do not depend on what is on screen, so this
                    // also runs after the user has moved on.
                    let cleared = !removed.is_empty()
                        && current
                        && HomeCandidate::clear(ui, &removed).unwrap_or_else(|e| {
                            bridge::report(ui.env, "Home slot check", Some(&e));
                            false
                        });
                    match ui.state.page {
                        Page::Home => ui.home_apps_ready(cleared, icons_changed)?,
                        Page::Widgets => crate::widgets::profiles_ready(ui)?,
                        Page::Drawer | Page::Hidden | Page::Picker => drawer::apps_ready(ui)?,
                        Page::Settings => ui.screen(crate::settings::resume)?,
                        Page::Onboarding => {}
                    }
                    if let Some(launch) = ui.state.on_apps.take()
                        && ui.state.page == Page::Home
                        && ui.state.resumed
                        && ui.state.dialogs.is_empty()
                    {
                        ui.screen(launch)?;
                    }
                    Ok(())
                },
            )
        })
    }

    fn home_apps_ready(&mut self, cleared: bool, icons_changed: bool) -> Result {
        if cleared || icons_changed {
            // Home is drawn again after a sheet closes or on the next resume.
            if !self.state.dialogs.is_empty() || (cleared && !self.state.resumed) {
                self.state.refresh_pending = true;
                return Ok(());
            }
            // Text changes and wrapped labels still need a new fit and notice.
            if cleared
                || !crate::home::refresh_icons(self).unwrap_or_else(|e| {
                    bridge::report(self.env, "Home icons", Some(&e));
                    false
                })
            {
                return self.refresh();
            }
        }
        crate::widgets::profiles_ready(self)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn app(user: i32, private: bool) -> App {
        App {
            package: "org.app".into(),
            user,
            private,
            ..Default::default()
        }
    }
    #[test]
    fn picker_hints_require_a_unique_visible_activity_and_profile() {
        let apps = [app(0, false), app(10, false), app(15, true)];
        let find = |activity: &str, user: &str, n: &[App]| {
            Selection::new("org.app".into(), activity.into(), user.into())?.index(n.iter(), 0)
        };
        assert_eq!(find("", "", &apps), Some(0));
        assert_eq!(find("", "UserHandle{10}", &apps), Some(1));
        assert_eq!(find("", "UserHandle{15}", &apps), None);
        assert_eq!(find("", "malformed", &apps), None);
        assert_eq!(find("stale", "", &apps), None);
        assert_eq!(find("", "", &[app(0, false), app(0, false)]), None);
    }
    #[test]
    fn legacy_hidden_packages_upgrade_once_for_the_current_profile() {
        let input = [
            "org.a",
            "org.b|UserHandle{11}",
            "org.c|custom",
            "org.a|UserHandle{10}",
        ]
        .map(String::from)
        .into();
        let upgraded = upgrade_hidden(input, 10);
        assert_eq!(
            upgraded,
            [
                "org.a|UserHandle{10}",
                "org.b|UserHandle{11}",
                "org.c|custom"
            ]
            .map(String::from)
            .into()
        );
        assert_eq!(upgrade_hidden(upgraded.clone(), 42), upgraded);
        assert!(upgrade_hidden(Default::default(), 0).is_empty());
    }
    #[test]
    fn first_install_clock_uses_the_preferred_local_package_only() {
        let clock = |name: &str, user, private| App {
            package: name.into(),
            activity: "Clock".into(),
            ..app(user, private)
        };
        let mut apps = vec![
            clock("com.google.android.deskclock", 10, false),
            clock("com.miui.clock", 0, true),
            clock("org.unrelated", 0, false),
        ];
        assert!(preferred_clock(&apps, 0).is_none());
        apps.push(clock("com.oneplus.deskclock", 0, false));
        apps.push(clock("com.sec.android.app.clockpackage", 0, false));
        assert_eq!(preferred_clock(&apps, 0), Some(&apps[4]));
    }
    #[test]
    fn keeps_user_identity_and_never_resolves_private_rows_as_a_public_shortcut() {
        let apps = [app(10, false), app(15, true), app(0, false)];
        assert_eq!(find_app(&apps, 0, "org.app"), Some(&apps[2]));
        assert_eq!(apps[0].key(), "org.app|UserHandle{10}");
        assert_eq!(find_app(&apps, 0, &apps[0].key()), Some(&apps[0]));
        assert_eq!(find_app(&apps, 0, &apps[1].key()), None);
        assert_eq!(find_app(&apps, 0, "org.app|UserHandle{7}"), None);
    }
}
