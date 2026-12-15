//! Parem's Android entry point. Framework objects are local to the current
//! callback unless explicitly promoted with a GlobalRef. All UI state belongs
//! to the activity on the Android main thread.
mod apps;
mod bridge;
mod calm;
mod crash;
mod documents;
mod drawer;
mod events;
mod home;
mod network;
mod omnibox;
mod onboarding;
#[cfg(feature = "full")]
mod pairing;
mod prefs;
mod saved;
mod services;
mod settings;
mod sheet;
mod ui;
mod widgets;

// Share the algorithms directly. The hybrid APK's JNI wrapper and Android
// app sources are deliberately outside the standalone launcher's build.
#[path = "../../app/src/main/rust/src/action.rs"]
#[allow(dead_code)]
mod action;
#[path = "../../app/src/main/rust/src/gesture.rs"]
#[allow(dead_code)]
mod gesture;
#[path = "../../app/src/main/rust/src/home.rs"]
#[allow(dead_code)]
mod home_rules;
#[path = "../../app/src/main/rust/src/import.rs"]
#[allow(dead_code)]
mod import;
#[path = "../../app/src/main/rust/src/lookback.rs"]
#[allow(dead_code)]
mod lookback;
#[path = "../../app/src/main/rust/src/math.rs"]
#[allow(dead_code)]
mod math;
#[path = "../../app/src/main/rust/src/policy.rs"]
#[allow(dead_code)]
mod policy;
#[path = "../../app/src/main/rust/src/preferences.rs"]
#[allow(dead_code)]
mod preferences;
#[path = "../../app/src/main/rust/src/query.rs"]
#[allow(dead_code)]
mod query;
#[path = "../../app/src/main/rust/src/schedule.rs"]
#[allow(dead_code)]
mod schedule;
#[path = "../../app/src/main/rust/src/search.rs"]
#[allow(dead_code)]
mod search;
#[path = "../../app/src/main/rust/src/stored.rs"]
#[allow(dead_code)]
mod stored;
#[path = "../../app/src/main/rust/src/usage.rs"]
#[allow(dead_code)]
mod usage;
#[path = "../../app/src/main/rust/src/wallpaper.rs"]
#[allow(dead_code)]
mod wallpaper;
#[path = "../../app/src/main/rust/src/wellbeing.rs"]
#[allow(dead_code)]
mod wellbeing;

use apps::App;
use events::{Bindings, Touch};
use jni::{
    JNIEnv,
    objects::{GlobalRef, JObject},
};
use std::{collections::HashMap, rc::Rc};

type Result<T = ()> = jni::errors::Result<T>;
type Obj<'j> = JObject<'j>;
const MATCH: i32 = -1;
const WRAP: i32 = -2;

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
enum Page {
    #[default]
    Home,
    Drawer,
    Hidden,
    Picker,
    Settings,
    Onboarding,
}

type Dismiss = Rc<dyn Fn(&mut Ui) -> Result>;
type PendingLaunch = Box<dyn FnOnce(&mut Ui) -> Result>;
// Selections normally save first and return to the previous page. A system
// settings action instead returns first so Back lands on the right page.
type Pick = Box<dyn FnOnce(&mut Ui, App, Page) -> Result>;

#[derive(Default)]
struct State {
    page: Page,
    /// Counts page changes, so a late answer can tell whether the user left in between.
    visit: u32,
    stack: Vec<Page>,
    home: home::State,
    widgets: widgets::State,
    drawer: drawer::State,
    drawer_search: drawer::SearchCache,
    shortcuts: drawer::ShortcutCache,
    settings: settings::State,
    onboarding: onboarding::State,
    services: services::State,
    calm: calm::State,
    network: network::State,
    documents: documents::State,
    prefs: prefs::Store,
    strings: HashMap<String, String>,
    bindings: Bindings,
    main_handler: Option<GlobalRef>,
    application_context: Option<GlobalRef>,
    pending_keyboard: Option<GlobalRef>,
    dialogs: Vec<GlobalRef>,
    on_dismiss: HashMap<usize, Dismiss>,
    package: String,
    refresh_pending: bool,
    picker: Option<Pick>,
    picker_title: String,
    picker_include_hidden: bool,
    picker_current: Option<apps::Selection>,
    apps: Vec<App>,
    icons: apps::Icons,
    apps_ready: bool,
    home_candidates: Vec<home::HomeCandidate>,
    profiles: Vec<i32>,
    private_users: Vec<i32>,
    app_generation: u64,
    launch_epoch: u64,
    loading_apps: bool,
    on_apps: Option<PendingLaunch>,
    monitor: Option<GlobalRef>,
    profile_monitor: Option<GlobalRef>,
    stale: bool,
    user: i32,
    sdk: i32,
    width: i32,
    height: i32,
    density: f32,
    tablet: bool,
    dark: bool,
    night_mode: i32,
    eink: bool,
    fg: i32,
    bg: i32,
    muted: i32,
    accent: i32,
    surface: i32,
    system_scale: f32,
    scale: f32,
    platform_font: Option<i32>,
    font: Option<GlobalRef>,
    body_font: Option<GlobalRef>,
    started: bool,
    resumed: bool,
    initialized: bool,
    default_home: Option<bool>,
    choose_clock: bool,
}

struct Ui<'a, 'j> {
    env: &'a mut JNIEnv<'j>,
    activity: &'a Obj<'j>,
    // Borrowed from Android for this callback only.
    motion: Obj<'j>,
    motion_view: Obj<'j>,
    state: &'a mut State,
}

impl Ui<'_, '_> {
    fn create(&mut self, saved: &Obj) -> Result {
        self.state.sdk = self
            .env
            .get_static_field("android/os/Build$VERSION", "SDK_INT", "I")?
            .i()?;
        self.state.user = self
            .env
            .call_static_method("android/os/Process", "myUid", "()I", &[])?
            .i()?
            / 100_000;
        let package = self
            .env
            .call_method(self.activity, "getPackageName", "()Ljava/lang/String;", &[])?
            .l()?;
        self.state.package = apps::java_string(self.env, package)?;
        self.read_prefs()?;
        self.initialize_prefs()?;
        onboarding::initialize(self, saved)?;
        saved::restore(self, saved)?;
        self.monitor_apps()?;
        self.configure_window()?;
        self.refresh()?;
        self.reload_apps()
    }

    fn configuration_changed(&mut self) -> Result {
        self.state.strings.clear();
        self.state.drawer_search = drawer::SearchCache::default();
        let previous = self.state.night_mode;
        self.configure_window()?;
        if home_rules::night_change(
            previous,
            self.state.night_mode,
            self.int("APP_THEME", 2) == -1,
        ) {
            self.night_mode_changed(self.state.night_mode == 0x20)?;
        }
        if self.state.dialogs.is_empty() {
            self.refresh()?;
        } else {
            self.state.refresh_pending = true;
        }
        self.reload_apps()
    }
    fn resume(&mut self) -> Result {
        self.state.resumed = true;
        widgets::resume(self)?;
        self.check_screen_time_access()?;
        // A cold Home render has just checked the role for its prompt. Use
        // that answer for the first resume only. Retry failed queries.
        let role = if self.state.initialized {
            self.home_role()
        } else {
            self.state.default_home.or_else(|| self.home_role())
        };
        let cleared = self.reconcile_home_features(role)?;
        let default = role.unwrap_or(false);
        let role_changed = self
            .state
            .default_home
            .replace(default)
            .is_some_and(|old| old != default);
        let theme_changed = self.state.initialized
            && network::theme(self)?.is_some_and(|dark| dark != self.state.dark);
        if role_changed {
            // A role grant may reveal profiles that the previous snapshot
            // could not enumerate. A role loss must hide them immediately.
            self.state.stale = true;
            self.hide_private_apps()?;
        }
        let refresh = theme_changed || cleared || (role_changed && self.state.page == Page::Home);
        let redraw = refresh && self.state.dialogs.is_empty();
        if redraw {
            self.refresh()?;
        } else if refresh {
            self.state.refresh_pending = true;
        }
        drawer::resume(self)?;
        settings::resume(self)?;
        onboarding::resume(self)?;
        if self.state.page == Page::Home && !redraw {
            home::refresh_clock(self)?;
        }
        if !self.state.initialized {
            crash::show_pending(self)?;
        }
        if self.state.initialized
            && (self.state.stale || self.state.monitor.is_none() || self.needs_profile_refresh())
        {
            self.reload_apps()?;
        }
        self.state.initialized = true;
        self.resume_calm()?;
        self.resume_services()?;
        self.resume_network()
    }

    fn pause(&mut self) -> Result {
        self.cancel_launch();
        self.state.resumed = false;
        drawer::pause(self);
        home::stop_clock(self);
        self.state.pending_keyboard = None;
        self.pause_calm();
        self.hide_private_apps()?;
        Ok(())
    }

    fn new_intent(&mut self) -> Result {
        if self.state.page == Page::Onboarding {
            return onboarding::resume(self);
        }
        self.dismiss_all()?;
        self.state.picker = None;
        self.state.stack.clear();
        let cleared_undo = home::reset(self)?;
        if self.state.page == Page::Home && !self.state.refresh_pending && !cleared_undo {
            // A second HOME intent is also delivered on the way back from
            // another app. Keep the existing View hierarchy and its widgets.
            self.cancel_launch();
            self.state.visit = self.state.visit.wrapping_add(1);
            return Ok(());
        }
        self.go(Page::Home)
    }

    fn refresh(&mut self) -> Result {
        if self.state.page != Page::Home {
            home::stop_clock(self);
        }
        self.dismiss_all()?;
        self.state.refresh_pending = false;
        self.state.pending_keyboard = None;
        self.new_screen();
        self.state.settings.clear_rows();
        self.update_style()?;
        self.prepare_icons()?;
        match self.state.page {
            Page::Home => home::render(self),
            Page::Drawer | Page::Hidden | Page::Picker => drawer::render(self),
            Page::Settings => settings::render(self),
            Page::Onboarding => onboarding::render(self),
        }
    }

    fn go(&mut self, page: Page) -> Result {
        self.go_with_key(page, None)
    }

    fn go_with_key(&mut self, page: Page, key: Option<char>) -> Result {
        let old = self.state.page;
        if page == Page::Home {
            self.state.stack.clear();
            self.state.picker = None;
        } else if old != page {
            self.state.stack.push(old);
        }
        self.enter_with_key(page, key)
    }

    fn enter(&mut self, page: Page) -> Result {
        self.enter_with_key(page, None)
    }

    fn enter_with_key(&mut self, page: Page, key: Option<char>) -> Result {
        self.cancel_launch();
        self.dismiss_all()?;
        if !matches!(page, Page::Drawer | Page::Hidden | Page::Picker) {
            self.state.drawer = drawer::State::default();
            self.hide_keyboard()?;
        }
        if page != Page::Picker {
            self.state.picker_include_hidden = false;
            self.state.picker_current = None;
        }
        let leaving_home = page != Page::Home && self.state.page == Page::Home;
        let returning_home = page == Page::Home && self.state.page != Page::Home;
        self.state.page = page;
        self.state.visit = self.state.visit.wrapping_add(1);
        if returning_home {
            self.home_calm()?;
        }
        if matches!(page, Page::Drawer | Page::Hidden | Page::Picker) {
            drawer::reset(self, key)?;
        }
        self.refresh()?;
        if leaving_home {
            widgets::detach(self);
        } else if returning_home {
            self.refresh_weather()?;
        }
        Ok(())
    }

    fn back(&mut self) -> Result {
        if !self.state.dialogs.is_empty() {
            return self.dismiss();
        }
        let page = self.state.page;
        match page {
            Page::Home => return Ok(()),
            Page::Drawer | Page::Hidden | Page::Picker if drawer::back(self)? => return Ok(()),
            Page::Picker => self.state.picker = None,
            Page::Onboarding => return onboarding::back(self),
            _ => {}
        }
        let previous = self.state.stack.pop().unwrap_or(Page::Home);
        self.enter(previous)
    }

    fn open_settings(&mut self) -> Result {
        self.go(Page::Settings)
    }

    fn pick_app(
        &mut self,
        title: String,
        callback: impl FnOnce(&mut Ui, App, Page) -> Result + 'static,
    ) -> Result {
        self.state.picker_title = title;
        self.state.picker = Some(Box::new(callback));
        self.go(Page::Picker)
    }

    fn picked(&mut self, app: App) -> Result {
        if self.state.page != Page::Picker || app.private {
            return Ok(());
        }
        let previous = self.state.stack.pop().unwrap_or(Page::Home);
        let Some(callback) = self.state.picker.take() else {
            return self.enter(previous);
        };
        match callback(self, app, previous) {
            // A failed preference write must not leave a picker with no owner.
            Err(error) if self.state.page == Page::Picker => {
                bridge::report(self.env, "save selection", Some(&error));
                self.enter(previous)
            }
            result => result,
        }
    }
}

fn now_ms() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis() as i64
}
