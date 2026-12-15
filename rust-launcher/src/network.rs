//! HTTPS, the daily wallpaper, weather, the theme schedule and the jobs that
//! run them without the activity.
mod http;
mod jobs;
mod store;
mod theme;
mod wallpaper;
mod weather;

use crate::{Obj, Page, Result, Ui};
use jni::JNIEnv;
use std::sync::atomic::{AtomicBool, Ordering};

#[derive(Default)]
pub(crate) struct State {
    /// MainViewModel.lastWeatherFetch: home resumes ask at most every 30 minutes.
    weather_checked: i64,
    /// The latest place search; an older reply is dropped.
    search: u64,
}

/// Work that runs without the activity. The number is its JobScheduler id.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Job {
    Wallpaper = 1,
    Theme = 2,
    FocusEnd = 3,
}

/// Jobs are not persisted across reboot, so the first resume of each process
/// schedules them again from the stored settings.
static RECONCILED: AtomicBool = AtomicBool::new(false);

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

/// The stored fixed theme while a schedule is on, read from the file because
/// the theme job may have flipped it since the activity's last read.
pub(crate) fn theme(ui: &mut Ui) -> Result<Option<bool>> {
    if ui.int("THEME_SCHEDULE_MODE", theme::MANUAL) == theme::MANUAL {
        return Ok(None);
    }
    let prefs = store::Prefs::open(ui.env, ui.activity)?;
    let stored = prefs.int(ui.env, "APP_THEME", theme::DARK)?;
    if stored != ui.int("APP_THEME", theme::DARK) {
        ui.set_int("APP_THEME", stored)?;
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

/// For home's date line: the cached temperature, and whether to dim it as
/// stale. None when there is none or it is older than a day.
pub(crate) fn weather_reading(ui: &Ui) -> Option<(String, bool)> {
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

impl<'j> Ui<'_, 'j> {
    fn app_context(&mut self) -> Result<Obj<'j>> {
        self.env
            .call_method(
                self.activity,
                "getApplicationContext",
                "()Landroid/content/Context;",
                &[],
            )?
            .l()
    }

    pub(crate) fn resume_network(&mut self) -> Result {
        // Import and restore write the schedule settings without their jobs.
        let stale = self.boolean("SCHEDULED_JOBS_STALE", false);
        if stale {
            self.set_boolean("SCHEDULED_JOBS_STALE", false)?;
            if !self.boolean("DAILY_WALLPAPER", false) {
                self.stop_daily_wallpaper()?;
            }
        }
        if stale || !RECONCILED.swap(true, Ordering::Relaxed) {
            let daily = self.boolean("DAILY_WALLPAPER", false);
            let theme_on = self.int("THEME_SCHEDULE_MODE", theme::MANUAL) != theme::MANUAL;
            self.background_work(
                move |env, context| jobs::reconcile(env, context, daily, theme_on, stale),
                |_, _| Ok(()),
            )?;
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

    /// The Appearance daily wallpaper row.
    pub(crate) fn daily_wallpaper(&mut self) -> Result {
        if self.boolean("DAILY_WALLPAPER", false) {
            self.set_boolean("DAILY_WALLPAPER", false)?;
            self.stop_daily_wallpaper()?;
        } else {
            if !self.is_default_home() {
                let text = self.s("set_as_default_launcher_first");
                return self.toast(&text);
            }
            self.set_boolean("DAILY_WALLPAPER", true)?;
            self.keep_wallpaper_job()?;
            let text = self.s("your_wallpaper_will_update_shortly");
            self.toast(&text)?;
        }
        self.refresh()
    }

    /// The daily wallpaper row's long press: a black wallpaper and no daily one.
    pub(crate) fn remove_wallpaper(&mut self) -> Result {
        self.plain_wallpaper(true, false)?;
        if !self.boolean("DAILY_WALLPAPER", false) {
            return Ok(());
        }
        self.set_boolean("DAILY_WALLPAPER", false)?;
        self.stop_daily_wallpaper()?;
        self.refresh()
    }

    /// MainViewModel.cancelWallpaperWorker.
    fn stop_daily_wallpaper(&mut self) -> Result {
        let context = self.app_context()?;
        jobs::cancel(self.env, &context, Job::Wallpaper)?;
        self.set_string("DAILY_WALLPAPER_URL", "")?;
        self.set_boolean("DAILY_WALLPAPER", false)
    }

    fn keep_wallpaper_job(&mut self) -> Result {
        self.background_work(jobs::keep_wallpaper, |_, _| Ok(()))
    }

    /// Plain black or white, then optionally the daily job, in that order.
    fn plain_wallpaper(&mut self, dark: bool, then_daily: bool) -> Result {
        self.background_work(
            move |env, context| {
                wallpaper::set_plain(env, context, dark);
                if then_daily {
                    jobs::keep_wallpaper(env, context)
                } else {
                    Ok(())
                }
            },
            |_, _| Ok(()),
        )
    }

    /// For the night-mode restyle Kotlin did in onConfigurationChanged: with
    /// a daily wallpaper, a plain one in the new mode until the job runs.
    pub(crate) fn night_mode_changed(&mut self, dark: bool) -> Result {
        if self.boolean("DAILY_WALLPAPER", false) {
            self.plain_wallpaper(dark, true)?;
        }
        Ok(())
    }

    /// The Appearance theme row and its long press.
    pub(crate) fn theme_schedule(&mut self) -> Result {
        self.theme_sheet()
    }
}
