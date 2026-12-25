//! HTTPS, the daily wallpaper, weather, the theme schedule and the jobs that
//! run them without the activity.
mod http;
mod jobs;
mod store;
mod theme;
mod wallpaper;
mod weather;

use crate::{Obj, Page, Result, Ui, sheet::Row};
use jni::JNIEnv;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};

#[derive(Default)]
pub(crate) struct State {
    /// When the running forecast request started, so that going Home again
    /// does not send a second one. Zero once it has failed.
    weather_checked: i64,
    /// The latest place search; an older reply is dropped.
    search: u64,
}

impl State {
    /// The stored fetch time still limits how often a request goes out.
    pub(crate) fn recheck_weather(&mut self) {
        self.weather_checked = 0;
    }
}

/// Work that runs without the activity. The number is its JobScheduler id.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Job {
    Wallpaper = 1,
    Theme = 2,
    FocusEnd = 3,
}

/// Reconcile persisted requests against preferences once per process, and
/// again when settings change or Android refuses a submission.
static RECONCILED: AtomicBool = AtomicBool::new(false);
static REQUEST: AtomicU64 = AtomicU64::new(0);
const STALE: &str = "SCHEDULED_JOBS_STALE";

/// Replaces any pending run of the same job.
pub(crate) fn schedule_once(env: &mut JNIEnv, context: &Obj, job: Job, delay_ms: i64) -> Result {
    jobs::schedule_once(env, context, job, delay_ms)
}

pub(crate) fn cancel(env: &mut JNIEnv, context: &Obj, job: Job) -> Result {
    jobs::cancel(env, context, job)
}

/// A text reply from one of the fixed HTTPS hosts, with a 10 s read timeout
/// as CurrencyRates used. Err for anything else; no exception is left pending.
pub(crate) fn get(env: &mut JNIEnv, url: &str, max_bytes: usize) -> Result<String> {
    if !http::known_host(url) {
        return Err(jni::errors::Error::JavaException);
    }
    http::text(env, url, max_bytes, 10_000).ok_or(jni::errors::Error::JavaException)
}

/// Reconcile the schedule before Home is drawn or resumed. The periodic job
/// may run late, or have changed the live preference while we were away.
pub(crate) fn theme(ui: &mut Ui) -> Result<Option<bool>> {
    if ui.int("THEME_SCHEDULE_MODE", theme::MANUAL) == theme::MANUAL {
        return Ok(None);
    }
    let prefs = store::Prefs::open(ui.env, ui.activity)?;
    let (stored, switched) = if ui.state.page == Page::Home || !ui.state.initialized {
        theme::apply_if_due(ui.env, &prefs, None)?
    } else {
        (prefs.int(ui.env, "APP_THEME", theme::DARK)?, false)
    };
    if stored != ui.int("APP_THEME", theme::DARK) {
        // The live preference already holds this value.
        ui.state
            .prefs
            .values
            .insert("APP_THEME".into(), crate::prefs::Value::Int(stored));
    }
    // The daily photo on screen was chosen for the other theme.
    if switched && ui.boolean("DAILY_WALLPAPER", false) {
        ui.update_jobs(false, true, None)?;
    }
    Ok(match stored {
        theme::DARK => Some(true),
        theme::LIGHT => Some(false),
        _ => None,
    })
}

/// The job can change the photo without restarting the activity.
pub(crate) fn wallpaper_url(ui: &mut Ui) -> Result<String> {
    store::Prefs::open(ui.env, ui.activity)?.string(ui.env, "DAILY_WALLPAPER_URL", "")
}

/// For home's date line: the saved temperature, and whether to dim it as
/// stale. None when there is none or it is older than a day.
pub(crate) fn weather_reading(ui: &mut Ui) -> Option<(String, bool)> {
    weather::reading(ui)
}

/// Context.isDarkThemeOn: the system's night mode.
pub(crate) fn system_dark(env: &mut JNIEnv, context: &Obj) -> Result<bool> {
    env.with_local_frame(4, |env| {
        let resources = env
            .call_method(
                context,
                "getResources",
                "()Landroid/content/res/Resources;",
                &[],
            )?
            .l()?;
        let config = env
            .call_method(
                &resources,
                "getConfiguration",
                "()Landroid/content/res/Configuration;",
                &[],
            )?
            .l()?;
        Ok(env.get_field(&config, "uiMode", "I")?.i()? & 0x30 == 0x20)
    })
}

impl Ui<'_, '_> {
    /// Mark the current settings reconciled only after both jobs succeed.
    /// A failed submission or a dropped callback leaves the next resume free
    /// to retry. An older success cannot clear a newer import's stale flag.
    /// Replace the wallpaper job with every theme change: the waiting one may
    /// not fetch the matching photo for another eight hours.
    fn update_jobs(
        &mut self,
        replace_theme: bool,
        replace_wallpaper: bool,
        plain: Option<wallpaper::Plain>,
    ) -> Result {
        // The plain colour takes the photo's place. Otherwise the job would
        // find today's photo already applied and leave the plain one up.
        if plain.is_some() {
            self.set_string("DAILY_WALLPAPER_URL", "")?;
        }
        let stale = self.boolean(STALE, false);
        let request = REQUEST.fetch_add(1, Ordering::Relaxed).wrapping_add(1);
        RECONCILED.store(false, Ordering::Relaxed);
        let revision = wallpaper::revision();
        self.persistent(|ui| {
            ui.background_work(
                move |env, context| {
                    if let Some(request) = plain {
                        wallpaper::set_plain(env, context, request, revision);
                    }
                    jobs::reconcile(
                        env,
                        context,
                        replace_theme || stale,
                        replace_wallpaper || stale,
                    )
                },
                move |ui, ()| {
                    if request == REQUEST.load(Ordering::Relaxed) {
                        if stale {
                            ui.set_boolean(STALE, false)?;
                        }
                        RECONCILED.store(true, Ordering::Relaxed);
                    }
                    Ok(())
                },
            )
        })
    }

    /// Keep imports, cold starts and returning from Android Home settings
    /// consistent. Losing Home must stop automatic changes to both wallpapers.
    pub(crate) fn reconcile_home_features(&mut self, role: Option<bool>) -> Result<bool> {
        if role != Some(false) {
            return Ok(false);
        }
        let daily = self.boolean("DAILY_WALLPAPER", false);
        if daily {
            wallpaper::invalidate();
            self.clear_daily_wallpaper()?;
            RECONCILED.store(false, Ordering::Relaxed);
        }
        Ok(daily)
    }

    pub(crate) fn resume_network(&mut self) -> Result {
        let stale = self.boolean(STALE, false);
        if stale {
            wallpaper::invalidate();
            if !self.boolean("DAILY_WALLPAPER", false) {
                self.clear_daily_wallpaper()?;
            }
        }
        if stale || !RECONCILED.load(Ordering::Relaxed) {
            self.update_jobs(false, false, None)?;
        }
        if self.state.page == Page::Home {
            self.refresh_weather()?;
        }
        Ok(())
    }

    /// The home menu's Wallpaper: the system wallpaper picker.
    pub(crate) fn wallpaper(&mut self) -> Result {
        let intent = self.intent("android.intent.action.SET_WALLPAPER")?;
        let started = self.env.call_method(
            self.activity,
            "startActivity",
            "(Landroid/content/Intent;)V",
            &[(&intent).into()],
        );
        if started.is_ok() {
            return Ok(());
        }
        let missing = match self.env.exception_occurred() {
            Ok(error) if !error.is_null() => {
                self.env.exception_clear()?;
                self.env
                    .is_instance_of(&error, "android/content/ActivityNotFoundException")?
            }
            _ => false,
        };
        if !missing {
            return started.map(|_| ());
        }
        let text = self.s("app_menu_wallpaper_unavailable");
        self.toast(&text)
    }

    /// Also used when an older import has no daily-wallpaper preference.
    fn clear_daily_wallpaper(&mut self) -> Result {
        self.set_boolean("DAILY_WALLPAPER", false)?;
        self.set_string("DAILY_WALLPAPER_URL", "")
    }

    /// The Appearance daily wallpaper row. Turning it on asks first, as the
    /// weather sheet does, because it starts requests to outside hosts.
    pub(crate) fn daily_wallpaper(&mut self) -> Result {
        if self.boolean("DAILY_WALLPAPER", false) {
            wallpaper::invalidate();
            self.clear_daily_wallpaper()?;
            self.update_jobs(false, false, None)?;
            return self.refresh();
        }
        if !self.is_default_home() {
            let text = self.s("set_as_default_launcher_first");
            return self.toast(&text);
        }
        let title = self.s("daily_wallpaper_update");
        let disclosure = self.s("daily_wallpaper_disclosure");
        let turn_on = self.s("turn_on");
        let cancel = self.s("cancel");
        self.sheet(|ui, sheet| {
            sheet.title(ui, &title)?;
            sheet.message(ui, &disclosure)?;
            sheet.row(ui, Row::new(&turn_on).primary(), |ui| {
                wallpaper::invalidate();
                ui.set_boolean("DAILY_WALLPAPER", true)?;
                ui.update_jobs(false, false, None)?;
                let text = ui.s("your_wallpaper_will_update_shortly");
                ui.toast(&text)?;
                ui.refresh()
            })?;
            sheet.row(ui, Row::new(&cancel).dimmed(), |_| Ok(()))?;
            Ok(())
        })
    }

    /// The daily wallpaper row's long press: a black wallpaper and no daily one.
    pub(crate) fn remove_wallpaper(&mut self) -> Result {
        wallpaper::invalidate();
        let daily = self.boolean("DAILY_WALLPAPER", false);
        if daily {
            self.clear_daily_wallpaper()?;
        }
        self.update_jobs(false, false, Some(wallpaper::Plain::Remove))?;
        if daily {
            self.refresh()?;
        }
        Ok(())
    }

    /// With a daily wallpaper, put up a plain one in the new mode until
    /// the next photo is ready.
    pub(crate) fn night_mode_changed(&mut self, dark: bool) -> Result {
        if self.boolean("DAILY_WALLPAPER", false) {
            wallpaper::invalidate();
            self.update_jobs(false, true, Some(wallpaper::Plain::Theme(dark)))?;
        }
        Ok(())
    }

    /// The Appearance theme row and its long press.
    pub(crate) fn theme_schedule(&mut self) -> Result {
        self.theme_sheet()
    }
}
