use crate::{App, Obj, Page, Result, Ui, drawer, query};
use jni::JNIEnv;
use jni::objects::JValue;
use std::time::{Duration, Instant};

const MAIN: &str = "android.intent.action.MAIN";
const HOME: &str = "android.intent.category.HOME";
const ROLE: &str = "android.app.role.HOME";
const MATCH_DEFAULT_ONLY: i32 = 0x10000;

/// After "Don't ask again" Android cancels every request without showing its
/// dialog. Nobody reads and refuses a visible one this fast.
const UNSEEN: Duration = Duration::from_secs(1);

/// Refused requests. The time above cannot tell a slow phone's unseen refusal
/// from the user's own, so once one may have been final, taps skip the request.
/// Android offers "Don't ask again" from the second request on.
const REFUSED: &str = "HOME_REQUEST_REFUSED";
const FINAL: i32 = 2;

fn refusals(before: i32, waited: Option<Duration>) -> i32 {
    if waited.is_some_and(|time| time < UNSEEN) {
        FINAL
    } else {
        before.saturating_add(1).min(FINAL)
    }
}

/// Cancellation is final if the user saw the dialog. A few systems report
/// success without changing Home, so that also needs the settings page.
fn needs_home_settings(result: i32, waited: Option<Duration>) -> bool {
    result == -1 || waited.is_some_and(|time| time < UNSEEN)
}

fn supported_web_url(url: &str) -> bool {
    let Some((scheme, path)) = url.split_once("://") else {
        return false;
    };
    (scheme.eq_ignore_ascii_case("https") || scheme.eq_ignore_ascii_case("http"))
        && !path
            .split(['/', '?', '#'])
            .next()
            .unwrap_or("")
            .trim()
            .is_empty()
        && !url.chars().any(|c| c.is_control())
}

/// Empty also for a screen that other apps may not open. Android 16 lists
/// Chrome's own search screen as if it took web searches.
fn resolved_package(env: &mut JNIEnv, resolve: &Obj) -> Result<String> {
    if resolve.is_null() {
        return Ok(String::new());
    }
    let info = env
        .get_field(resolve, "activityInfo", "Landroid/content/pm/ActivityInfo;")?
        .l()?;
    if info.is_null() || !env.get_field(&info, "exported", "Z")?.z()? {
        return Ok(String::new());
    }
    let package = env
        .get_field(&info, "packageName", "Ljava/lang/String;")?
        .l()?;
    crate::bridge::to_string(env, &package)
}

impl<'j> Ui<'_, 'j> {
    pub fn intent(&mut self, action: &str) -> Result<Obj<'j>> {
        let action = self.js(action)?;
        self.env.new_object(
            "android/content/Intent",
            "(Ljava/lang/String;)V",
            &[(&action).into()],
        )
    }
    fn with_data(&mut self, action: &str, data: Option<&str>) -> Result<Obj<'j>> {
        let intent = self.intent(action)?;
        if let Some(data) = data {
            let value = self.js(data)?;
            let uri = self
                .env
                .call_static_method(
                    "android/net/Uri",
                    "parse",
                    "(Ljava/lang/String;)Landroid/net/Uri;",
                    &[(&value).into()],
                )?
                .l()?;
            self.env.call_method(
                &intent,
                "setData",
                "(Landroid/net/Uri;)Landroid/content/Intent;",
                &[(&uri).into()],
            )?;
        }
        Ok(intent)
    }
    fn home_intent(&mut self) -> Result<Obj<'j>> {
        let intent = self.intent(MAIN)?;
        let category = self.js(HOME)?;
        self.env.call_method(
            &intent,
            "addCategory",
            "(Ljava/lang/String;)Landroid/content/Intent;",
            &[(&category).into()],
        )?;
        Ok(intent)
    }
    pub(super) fn pm(&mut self) -> Result<Obj<'j>> {
        self.env
            .call_method(
                self.activity,
                "getPackageManager",
                "()Landroid/content/pm/PackageManager;",
                &[],
            )?
            .l()
    }
    fn role_held(&mut self) -> Result<bool> {
        let roles = self.service("role")?;
        let home = self.js(ROLE)?;
        self.env
            .call_method(
                &roles,
                "isRoleHeld",
                "(Ljava/lang/String;)Z",
                &[(&home).into()],
            )?
            .z()
    }
    /// A failed Binder query must never erase the user's launcher settings.
    pub(crate) fn home_role(&mut self) -> Option<bool> {
        match self.role_held() {
            Ok(held) => Some(held),
            Err(_) => {
                let _ = self.env.exception_clear();
                None
            }
        }
    }
    pub fn is_default_home(&mut self) -> bool {
        self.home_role().unwrap_or(false)
    }
    pub fn can_be_home(&mut self) -> bool {
        let possible = |ui: &mut Self| -> Result<bool> {
            let intent = ui.home_intent()?;
            let p = ui.js(&ui.state.package)?;
            ui.env.call_method(
                &intent,
                "setPackage",
                "(Ljava/lang/String;)Landroid/content/Intent;",
                &[(&p).into()],
            )?;
            Ok(ui.handler_package(&intent)? == ui.state.package)
        };
        possible(self).unwrap_or_else(|_| {
            let _ = self.env.exception_clear();
            false
        })
    }
    fn request_home_role(&mut self) -> Result<bool> {
        let roles = self.service("role")?;
        let role = self.js(ROLE)?;
        if !self
            .env
            .call_method(
                &roles,
                "isRoleAvailable",
                "(Ljava/lang/String;)Z",
                &[(&role).into()],
            )?
            .z()?
        {
            return Ok(false);
        }
        let prompt = self
            .env
            .call_method(
                &roles,
                "createRequestRoleIntent",
                "(Ljava/lang/String;)Landroid/content/Intent;",
                &[(&role).into()],
            )?
            .l()?;
        self.start_for_result(&prompt, 101)?;
        self.state.home_asked = Some(Instant::now());
        Ok(true)
    }
    fn home_fallback(&mut self, retry_role: bool) -> Result {
        // OEMs need not provide both settings screens. Keep trying only
        // until Android has actually accepted an intent.
        for action in [
            "android.settings.HOME_SETTINGS",
            "android.settings.MANAGE_DEFAULT_APPS_SETTINGS",
        ] {
            let intent = self.intent(action)?;
            if self.start(&intent).is_ok() {
                return Ok(());
            }
            self.env.exception_clear()?;
        }
        if retry_role && !self.is_default_home() {
            if matches!(self.request_home_role(), Ok(true)) {
                return Ok(());
            }
            self.env.exception_clear()?;
        }
        self.missing()
    }
    pub fn retry_home(&mut self) -> Result {
        self.home_fallback(true)
    }
    pub fn home_result(&mut self, result: i32) -> Result {
        let waited = self.state.home_asked.take().map(|asked| asked.elapsed());
        if self.is_default_home() {
            return Ok(());
        }
        if result != -1 {
            let refused = refusals(self.int(REFUSED, 0), waited);
            self.set_int(REFUSED, refused)?;
        }
        if needs_home_settings(result, waited) {
            self.home_fallback(false)?;
        }
        Ok(())
    }
    pub fn set_default_home(&mut self) -> Result {
        if !self.can_be_home() {
            let msg = self.s("parem_is_not_default_launcher");
            return self.toast(&msg);
        }
        if !self.is_default_home() {
            if self.int(REFUSED, 0) >= FINAL {
                return self.retry_home();
            }
            if matches!(self.request_home_role(), Ok(true)) {
                return Ok(());
            }
            self.env.exception_clear()?;
        }
        self.home_fallback(false)
    }
    pub fn start_for_result(&mut self, intent: &Obj, code: i32) -> Result {
        self.env
            .call_method(
                self.activity,
                "startActivityForResult",
                "(Landroid/content/Intent;I)V",
                &[intent.into(), code.into()],
            )?
            .v()
    }
    /// Since Android 14 a PendingIntent or a widget's setup screen that we send
    /// needs our explicit consent to use our right to open a screen. Null
    /// before that.
    pub(crate) fn pending_start_options(&mut self) -> Result<Obj<'j>> {
        if self.state.sdk < 34 {
            return Ok(Obj::null());
        }
        let options = self
            .env
            .call_static_method(
                "android/app/ActivityOptions",
                "makeBasic",
                "()Landroid/app/ActivityOptions;",
                &[],
            )?
            .l()?;
        // API 36 can restrict the launch to this visible user tap.
        let mode = if self.state.sdk >= 36 { 4 } else { 1 };
        self.env.call_method(
            &options,
            "setPendingIntentBackgroundActivityStartMode",
            "(I)Landroid/app/ActivityOptions;",
            &[mode.into()],
        )?;
        self.env
            .call_method(&options, "toBundle", "()Landroid/os/Bundle;", &[])?
            .l()
    }
    /// The system file picker can be disabled or missing.
    pub fn open_document(&mut self, intent: &Obj, code: i32) -> Result {
        if self.start_for_result(intent, code).is_err() {
            return self.missing();
        }
        Ok(())
    }
    pub fn start_action(&mut self, action: &str, data: Option<&str>) -> Result {
        let intent = self.with_data(action, data)?;
        self.start_intent(&intent)
    }
    fn start(&mut self, intent: &Obj) -> Result {
        self.env
            .call_method(
                self.activity,
                "startActivity",
                "(Landroid/content/Intent;)V",
                &[intent.into()],
            )?
            .v()
    }
    fn missing(&mut self) -> Result {
        if self.env.exception_check()? {
            self.env.exception_clear()?;
        }
        let text = self.s("quick_action_no_app");
        self.toast(&text)
    }
    pub fn start_intent(&mut self, intent: &Obj) -> Result {
        if self.start(intent).is_err() {
            return self.missing();
        }
        Ok(())
    }

    fn handler_package(&mut self, intent: &Obj) -> Result<String> {
        let pm = self.pm()?;
        let info = self
            .env
            .call_method(
                &pm,
                "resolveActivity",
                "(Landroid/content/Intent;I)Landroid/content/pm/ResolveInfo;",
                &[intent.into(), MATCH_DEFAULT_ONLY.into()],
            )?
            .l()?;
        resolved_package(self.env, &info)
    }

    fn allowed_handler(&mut self, handlers: Vec<String>) -> Option<String> {
        let packages = self.string("FOCUS_MODE_WHITELIST");
        let dialer = super::dialer(self).unwrap_or_else(|_| {
            let _ = self.env.exception_clear();
            String::new()
        });
        handlers
            .into_iter()
            .find(|p| *p == dialer || packages.split(',').any(|other| other.trim() == p))
    }

    fn handlers(&mut self, intent: &Obj) -> Result<Vec<String>> {
        let pm = self.pm()?;
        let infos = self
            .env
            .call_method(
                &pm,
                "queryIntentActivities",
                "(Landroid/content/Intent;I)Ljava/util/List;",
                &[intent.into(), MATCH_DEFAULT_ONLY.into()],
            )?
            .l()?;
        let n = self.env.call_method(&infos, "size", "()I", &[])?.i()?;
        let mut packages = Vec::new();
        for i in 0..n {
            let p = self.env.with_local_frame(4, |env| {
                let item = env
                    .call_method(&infos, "get", "(I)Ljava/lang/Object;", &[i.into()])?
                    .l()?;
                resolved_package(env, &item)
            })?;
            if !p.is_empty() {
                packages.push(p);
            }
        }
        Ok(packages)
    }
    pub fn start_gated(&mut self, intent: &Obj) -> Result {
        self.gated_search(intent, None)
    }
    fn gated_search(&mut self, intent: &Obj, query: Option<&str>) -> Result {
        let search = query.map(str::to_owned);
        let package = self.handler_package(intent)?;
        let handlers = self.handlers(intent)?;
        let package = match query::web_target(&package, &handlers, self.focus_active()) {
            1 => package,
            2 => match self.allowed_handler(handlers) {
                Some(p) => p,
                None => return self.show_focus_blocked(),
            },
            _ => {
                if let Some(q) = &search
                    && !drawer::implicit_allowed(self, q)?
                {
                    return Ok(());
                }
                return self.start_intent(intent);
            }
        };
        let p = self.js(&package)?;
        self.env.call_method(
            intent,
            "setPackage",
            "(Ljava/lang/String;)Landroid/content/Intent;",
            &[(&p).into()],
        )?;
        let saved = self.env.new_global_ref(intent)?;
        self.gate_package(&package, move |ui| {
            if let Some(q) = &search
                && !drawer::implicit_allowed(ui, q)?
            {
                return Ok(());
            }
            // A URL, search or default clock/calendar intent is not a direct
            // app launch. Keep its receiver out of the daily app open counts.
            ui.start_intent(saved.as_obj())
        })
    }
    /// Settings links use the system browser chooser and do not increment
    /// launcher open counts. Keep user shortcuts and searches on the gate.
    pub(crate) fn settings_link(&mut self, url: &str) -> Result {
        if url.is_empty() {
            return Ok(());
        }
        if let Some(url) = crate::home::checked_url(self, url, false) {
            let intent = self.with_data("android.intent.action.VIEW", Some(&url))?;
            if self.start(&intent).is_ok() {
                return Ok(());
            }
            self.env.exception_clear()?;
        }
        let text = self.s("unable_to_open_link");
        self.toast(&text)
    }

    pub fn open_url(&mut self, url: &str) -> Result {
        if !supported_web_url(url) {
            return self.missing();
        }
        let intent = self.with_data("android.intent.action.VIEW", Some(url))?;
        self.start_gated(&intent)
    }
    pub fn open_implicit_url(&mut self, url: &str, query: &str) -> Result {
        if !supported_web_url(url) {
            return self.missing();
        }
        let intent = self.with_data("android.intent.action.VIEW", Some(url))?;
        self.gated_search(&intent, Some(query))
    }
    /// Without a search app, a typed query goes to the browser the way a
    /// leading space sends it. The gesture has no query and opens the app list.
    pub fn web_search(&mut self, query: &str) -> Result {
        let intent = self.intent("android.intent.action.WEB_SEARCH")?;
        if self.handlers(&intent)?.is_empty() {
            if query.is_empty() {
                return crate::home::open_drawer(self, None);
            }
            return self.open_implicit_url(&crate::omnibox::google(query), query);
        }
        let key = self.js("query")?;
        let text = self.js(query)?;
        self.env.call_method(
            &intent,
            "putExtra",
            "(Ljava/lang/String;Ljava/lang/String;)Landroid/content/Intent;",
            &[(&key).into(), (&text).into()],
        )?;
        self.gated_search(&intent, (!query.is_empty()).then_some(query))
    }

    pub fn launch(&mut self, app: &App) -> Result {
        let selected = app.clone();
        self.gate_app(app, move |ui| ui.launch_direct(&selected))
    }
    pub fn launch_shortcut(&mut self, app: &App, id: &str) -> Result {
        let selected = app.clone();
        let id = id.to_owned();
        self.gate_app(app, move |ui| ui.launch_target(&selected, Some(&id)))
    }
    pub fn launch_direct(&mut self, app: &App) -> Result {
        self.launch_target(app, None)
    }
    pub(crate) fn launch_profile(&mut self, app: &App, shortcut: Option<&str>) -> Result {
        let launcher = self.service("launcherapps")?;
        let profile = self.user_handle(app.user)?;
        if app.private {
            let users = self.service("user")?;
            if self
                .env
                .call_method(
                    &users,
                    "isQuietModeEnabled",
                    "(Landroid/os/UserHandle;)Z",
                    &[(&profile).into()],
                )?
                .z()?
            {
                return Err(jni::errors::Error::NullPtr("locked profile"));
            }
        }
        let null = Obj::null();
        if let Some(id) = shortcut {
            let package = self.js(&app.package)?;
            let id = self.js(id)?;
            return self.env.call_method(&launcher,"startShortcut","(Ljava/lang/String;Ljava/lang/String;Landroid/graphics/Rect;Landroid/os/Bundle;Landroid/os/UserHandle;)V",&[(&package).into(),(&id).into(),(&null).into(),(&null).into(),(&profile).into()])?.v();
        }
        let component = self.component(app)?;
        self.env.call_method(&launcher,"startMainActivity","(Landroid/content/ComponentName;Landroid/os/UserHandle;Landroid/graphics/Rect;Landroid/os/Bundle;)V",&[(&component).into(),(&profile).into(),JValue::Object(&null),JValue::Object(&null)])?.v()
    }
    fn retry_app(&mut self, app: &App) -> Result {
        let handle = self.user_handle(app.user)?;
        let profile = self.env.new_global_ref(handle)?;
        let package = app.package.clone();
        let target = app.clone();
        let epoch = self.state.launch_epoch;
        self.persistent(|ui| {
            ui.background_work(
                move |env, ctx| match super::list::latest_activity(
                    env,
                    ctx,
                    profile.as_obj(),
                    &package,
                ) {
                    Ok(name) => Ok(name),
                    Err(_) => {
                        env.exception_clear()?;
                        Ok(None)
                    }
                },
                move |ui, name| {
                    if !ui.state.resumed
                        || epoch != ui.state.launch_epoch
                        || !ui.state.dialogs.is_empty()
                    {
                        return Ok(());
                    }
                    let Some(activity) = name else {
                        let msg = ui.s("app_not_found");
                        return ui.toast(&msg);
                    };
                    if !ui.focus_allows_retry(&target.package)? {
                        return Ok(());
                    }
                    let app = App {
                        activity,
                        ..target.clone()
                    };
                    if ui.launch_profile(&app, None).is_err() {
                        ui.env.exception_clear()?;
                        let msg = ui.s("unable_to_open_app");
                        return ui.toast(&msg);
                    }
                    ui.launched(&app, false)
                },
            )
        })
    }
    fn launch_target(&mut self, app: &App, shortcut: Option<&str>) -> Result {
        self.cancel_launch();
        if shortcut.is_none() && app.activity.is_empty() {
            return self.retry_app(app);
        }
        if self.launch_profile(app, shortcut).is_err() {
            self.env.exception_clear()?;
            if shortcut.is_none() {
                return self.retry_app(app);
            }
            let msg = self.s("unable_to_open_app");
            return self.toast(&msg);
        }
        self.launched(app, shortcut.is_some())
    }
    fn launched(&mut self, app: &App, shortcut: bool) -> Result {
        if self.state.page == Page::Drawer {
            drawer::record_launch(self, app)?;
        }
        // A paused work profile only shows Android's question about it so far.
        let paused = app.user != self.state.user
            && self.profile_quiet(app.user).unwrap_or_else(|_| {
                let _ = self.env.exception_clear();
                false
            });
        // Device transfers include counts. Keep private package names out of them.
        if !app.private && !paused {
            self.record_open(&app.package)?;
        }
        if !shortcut {
            self.app_started(&app.package)?;
        }
        if matches!(self.state.page, Page::Drawer | Page::Hidden) {
            self.go(Page::Home)?;
        }
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn only_a_refusal_the_user_made_ends_the_home_request() {
        let after = |ms| Some(Duration::from_millis(ms));
        assert!(needs_home_settings(0, after(120)));
        assert!(!needs_home_settings(0, after(2000)));
        // The activity was recreated behind the dialog.
        assert!(!needs_home_settings(0, None));
        for waited in [after(120), after(2000), None] {
            assert!(needs_home_settings(-1, waited));
        }
    }

    #[test]
    fn one_refusal_the_user_made_keeps_androids_prompt() {
        let after = |ms| Some(Duration::from_millis(ms));
        for waited in [after(2000), None] {
            assert!(refusals(0, waited) < FINAL);
            assert_eq!(refusals(1, waited), FINAL);
            assert_eq!(refusals(FINAL, waited), FINAL);
        }
        assert_eq!(refusals(0, after(120)), FINAL);
    }

    #[test]
    fn no_implicit_intents_from_website_data() {
        for value in [
            "intent://pkg",
            "file:///data",
            "javascript:alert()",
            "http://",
            "https:///empty",
            "https://host\n/path",
        ] {
            assert!(!supported_web_url(value));
        }
        for value in [
            "http://localhost:9000",
            "HTTPS://example.org/",
            "https://例.com/?q=1",
        ] {
            assert!(supported_web_url(value));
        }
    }
}
