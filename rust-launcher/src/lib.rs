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

// Android-free algorithms shared by both channels, with their own tests.
#[path = "core/action.rs"]
mod action;
#[path = "core/gesture.rs"]
mod gesture;
#[path = "core/home.rs"]
mod home_rules;
#[path = "core/import.rs"]
mod import;
#[path = "core/lookback.rs"]
mod lookback;
#[path = "core/math.rs"]
mod math;
#[path = "core/policy.rs"]
mod policy;
#[path = "core/preferences.rs"]
mod preferences;
#[path = "core/query.rs"]
mod query;
#[path = "core/schedule.rs"]
mod schedule;
#[path = "core/search.rs"]
mod search;
#[path = "core/stored.rs"]
mod stored;
#[path = "core/usage.rs"]
mod usage;
#[path = "core/wallpaper.rs"]
mod wallpaper;
#[path = "core/wellbeing.rs"]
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
    Widgets,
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
    drawer_keyboard: Option<GlobalRef>,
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
    profiles: Vec<i32>,
    private_users: Vec<i32>,
    clone_users: Vec<i32>,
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
    /// What Home's wallpaper needs, or None to follow the theme.
    wallpaper_dark: Option<bool>,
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
    /// When the open request for the Home role was sent.
    home_asked: Option<std::time::Instant>,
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

    /// The app icon and Home can each have their own MainActivity. Take over
    /// what the other one saved before this one reads or writes a setting.
    fn sync_settings(&mut self) -> Result {
        if self.sync_prefs()? {
            // Open sheets still hold the old settings.
            self.dismiss_all()?;
            self.state.network.recheck_weather();
            self.state.refresh_pending = true;
        }
        Ok(())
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
            self.night_mode_changed()?;
        }
        if self.state.dialogs.is_empty() {
            self.refresh()?;
        } else {
            self.hold_page_width()?;
            self.state.refresh_pending = true;
        }
        self.reload_apps()
    }
    fn resume(&mut self) -> Result {
        self.state.resumed = true;
        self.sync_settings()?;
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
        // A new wallpaper can need the other text colour.
        let tone_changed = self.state.initialized
            && self.state.page == Page::Home
            && self.wallpaper_tone() != self.state.wallpaper_dark;
        if role_changed {
            // A role grant may reveal profiles that the previous snapshot
            // could not enumerate. A role loss must hide them immediately.
            self.state.stale = true;
            self.hide_private_apps()?;
        }
        let refresh = self.state.refresh_pending
            || theme_changed
            || tone_changed
            || cleared
            || (role_changed && widgets::Surface::for_page(self.state.page).is_some());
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
        self.sync_settings()?;
        if self.state.page == Page::Onboarding {
            return onboarding::resume(self);
        }
        self.dismiss_all()?;
        widgets::stop_editing(self)?;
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
            Page::Widgets => widgets::render_page(self),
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
        widgets::stop_editing(self)?;
        if !matches!(page, Page::Drawer | Page::Hidden | Page::Picker) {
            self.state.drawer = drawer::State::default();
            self.hide_keyboard()?;
        }
        if page != Page::Picker {
            self.state.picker_include_hidden = false;
            self.state.picker_current = None;
        }
        if self.state.page != page && widgets::Surface::for_page(self.state.page).is_some() {
            widgets::detach(self);
        }
        let search = if self.state.page == Page::Settings && page == Page::Drawer {
            self.state.settings.return_search.take()
        } else {
            None
        };
        if page == Page::Home {
            self.state.settings.return_search = None;
        }
        let returning_home = page == Page::Home && self.state.page != Page::Home;
        self.state.page = page;
        self.state.visit = self.state.visit.wrapping_add(1);
        if returning_home {
            self.home_calm()?;
        }
        if let Some((open, query)) = search {
            drawer::restore_search(self, open, &query);
        } else if matches!(page, Page::Drawer | Page::Hidden | Page::Picker) {
            drawer::reset(self, key)?;
        }
        self.refresh()?;
        if returning_home {
            self.refresh_weather()?;
        }
        Ok(())
    }

    fn back(&mut self) -> Result {
        if !self.state.dialogs.is_empty() {
            return self.dismiss();
        }
        if widgets::stop_editing(self)? {
            return Ok(());
        }
        let page = self.state.page;
        match page {
            // Only the Home app is the end of the way back. Opened as an app
            // from another launcher, Parem returns there. Ask again here: the
            // saved answer also says no when Android could not tell.
            Page::Home if self.home_role() == Some(false) => {
                self.env
                    .call_method(self.activity, "moveTaskToBack", "(Z)Z", &[true.into()])?;
                return Ok(());
            }
            Page::Home => return Ok(()),
            Page::Settings if settings::back(self)? => return Ok(()),
            Page::Picker => self.state.picker = None,
            Page::Onboarding => return onboarding::back(self),
            _ => {}
        }
        let previous = self.state.stack.pop().unwrap_or(Page::Home);
        self.enter(previous)
    }

    fn open_widgets(&mut self) -> Result {
        self.go(Page::Widgets)
    }

    fn open_settings(&mut self) -> Result {
        self.state.settings = Default::default();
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
