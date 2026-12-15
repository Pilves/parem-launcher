//! What a tap on each row does (the cards' onClick and onLongClick).
use super::{
    sync,
    system::{self, parse_time},
    table::{self, Prefs, Row, Target},
};
use crate::{App, Page, Result, Ui, drawer, sheet::Row as Item};
use std::rc::Rc;

type Pick = Rc<dyn Fn(&mut Ui, i32) -> Result>;

pub(super) fn click(ui: &mut Ui, row: Row) -> Result {
    match row {
        Row::SetDefaultTop | Row::SetDefault => ui.set_default_home(),
        Row::ScreenTime => system::usage_access_sheet(ui),
        Row::AppLimits => {
            // A limit saved without usage access never fires
            if !ui.usage_granted() {
                return system::usage_access_sheet(ui);
            }
            ui.limit_settings()?;
            then_sync(ui)
        }
        Row::Focus => {
            ui.focus_settings()?;
            then_sync(ui)
        }
        Row::Grayscale => {
            ui.grayscale_settings()?;
            then_sync(ui)
        }
        Row::Quiet => {
            ui.quiet_settings()?;
            then_sync(ui)
        }
        Row::HomeApps => home_apps(ui),
        Row::DateTime => {
            let current = ui.int("DATE_TIME_VISIBILITY", 1);
            choose(
                ui,
                "settings_clock_date",
                &table::DATE_TIME_OPTIONS,
                current,
                |ui, value| {
                    ui.set_int("DATE_TIME_VISIBILITY", value)?;
                    sync(ui)
                },
            )
        }
        Row::Alignment => alignment(ui),
        Row::WidgetPlacement => {
            let current = ui.int("WIDGET_PLACEMENT", 0);
            choose(
                ui,
                "widget_placement",
                &table::PLACEMENT_OPTIONS,
                current,
                |ui, value| {
                    ui.set_int("WIDGET_PLACEMENT", value)?;
                    sync(ui)
                },
            )
        }
        Row::Weather => weather(ui),
        Row::LayoutLock
        | Row::AutoKeyboard
        | Row::SortByUsage
        | Row::AutoLaunch
        | Row::DimWallpaper
        | Row::StatusBar => {
            flip(ui, row)?;
            sync(ui)
        }
        Row::ShowIcons => show_icons(ui),
        Row::ContactSearch => {
            // The drawer owns the disclosure, the permission prompt and the refresh
            let on = ui.boolean("CONTACT_SEARCH_ENABLED", false)
                && system::permission(ui, "android.permission.READ_CONTACTS")?;
            drawer::contact_search(ui, !on)
        }
        Row::SearchHistory => {
            // Turning history off also wipes it: off means nothing is kept
            if !flip(ui, row)? {
                drawer::clear_history(ui)?;
            }
            sync(ui)
        }
        Row::HiddenApps => {
            if ui.strings("HIDDEN_APPS").is_empty() {
                let text = ui.s("no_hidden_apps");
                return ui.toast(&text);
            }
            ui.go(Page::Hidden)
        }
        Row::SwipeLeft => swipe(ui, "SWIPE_LEFT"),
        Row::SwipeRight => swipe(ui, "SWIPE_RIGHT"),
        Row::SwipeDown => {
            let current = ui.int("SWIPE_DOWN_ACTION", 2);
            choose(
                ui,
                "swipe_down_for",
                &table::SWIPE_DOWN_OPTIONS,
                current,
                |ui, value| {
                    if ui.int("SWIPE_DOWN_ACTION", 2) == value {
                        return Ok(());
                    }
                    ui.set_int("SWIPE_DOWN_ACTION", value)?;
                    sync(ui)
                },
            )
        }
        Row::DoubleTap => double_tap(ui),
        Row::LockMethod => {
            // Cancel changes nothing: the gesture was stored before this row showed
            if !system::toggle_admin(ui)? {
                // removeActiveAdmin finishes later; isAdminActive can still say true
                ui.state.settings.admin_removed = true;
            }
            sync(ui)
        }
        Row::GestureLetters => {
            if ui.boolean("GESTURE_LETTERS_ENABLED", false) {
                return letters(ui);
            }
            ui.set_boolean("GESTURE_LETTERS_ENABLED", true)?;
            sync(ui)
        }
        Row::Theme => theme(ui),
        Row::TextSize => text_size(ui),
        Row::Font => font(ui),
        Row::DailyWallpaper => daily_wallpaper(ui),
        Row::About => ui.open_url(table::URL_ABOUT),
        Row::Github => ui.open_url(table::URL_GITHUB),
        Row::Privacy => ui.open_url(table::URL_PRIVACY),
        Row::Export => ui.export_settings(),
        Row::Import => confirm_import(ui),
        Row::CrashReports => {
            // Turning it off also drops a report that is still waiting
            if !flip(ui, row)? {
                system::delete_crash_report(ui)?;
            }
            sync(ui)
        }
    }
}

pub(super) fn long_click(ui: &mut Ui, row: Row) -> Result {
    match row {
        Row::Alignment => {
            let gravity = ui.int("HOME_ALIGNMENT", table::START);
            ui.set_int("APP_LABEL_ALIGNMENT", gravity)?;
            ui.go(Page::Drawer)?;
            let text = ui.s("alignment_changed");
            ui.toast(&text)
        }
        Row::Theme => theme(ui),
        Row::DailyWallpaper => remove_wallpaper(ui),
        _ => Ok(()),
    }
}

pub(super) fn clear_history(ui: &mut Ui) -> Result {
    drawer::clear_history(ui)?;
    let text = ui.s("search_history_cleared");
    ui.toast(&text)
}

pub(super) fn wallpaper_source(ui: &mut Ui) -> Result {
    let url = ui.string("DAILY_WALLPAPER_URL");
    ui.open_url(&url)
}

/// The omnibox's quiet sub-settings open what the quiet sheet offers, or the
/// sheet itself while the filter is not on.
pub(super) fn quiet_control(ui: &mut Ui, target: Target) -> Result {
    if !system::quiet_on(ui)? {
        ui.quiet_settings()?;
        return then_sync(ui);
    }
    match target {
        Target::QuietAllowed => system::quiet_allowed(ui),
        Target::QuietSilent => {
            // Hidden apps post notifications too; render() turns this off again
            ui.state.picker_include_hidden = true;
            let title = ui.s("select_app");
            ui.pick_app(title, |ui, app: App| {
                system::notification_settings(ui, &app.package)
            })
        }
        Target::Row(_) => Ok(()),
    }
}

/// Sheets opened by other modules: re-read the rows once they close.
fn then_sync(ui: &mut Ui) -> Result {
    ui.after_dismiss(sync)
}

/// Flips an on/off row's stored value and returns the new one.
fn flip(ui: &mut Ui, row: Row) -> Result<bool> {
    let (key, on) = match table::toggle(row) {
        Some((key, _)) => (
            key,
            table::stored_switch(row, Prefs(&ui.state.prefs.values)),
        ),
        None => return Ok(false),
    };
    let on = !on.unwrap_or(false);
    ui.set_boolean(key, on)?;
    Ok(on)
}

/// A single-choice sheet over stored numbers.
fn choose(
    ui: &mut Ui,
    title: &str,
    options: &[(&str, i32)],
    current: i32,
    pick: impl Fn(&mut Ui, i32) -> Result + 'static,
) -> Result {
    let pick: Pick = Rc::new(pick);
    let title = ui.s(title);
    let labels: Vec<(String, i32)> = options
        .iter()
        .map(|&(key, value)| (ui.s(key), value))
        .collect();
    ui.sheet(|ui, sheet| {
        sheet.title(ui, &title)?;
        for (label, value) in labels {
            let pick = pick.clone();
            sheet.row(ui, Item::new(&label).choice(value == current), move |ui| {
                pick(ui, value)
            })?;
        }
        Ok(())
    })
}

fn home_apps(ui: &mut Ui) -> Result {
    let capacity = system::home_capacity(ui);
    let current = ui.int("HOME_APPS_NUM", 4);
    let title = ui.s("apps_on_home_screen");
    ui.sheet(|ui, sheet| {
        sheet.title(ui, &title)?;
        for count in 0..=8 {
            let mut item = Item::new(&count.to_string())
                .choice(count == current)
                .keep_open();
            if count > capacity {
                item = item.dimmed();
            }
            sheet.row(ui, item, move |ui| {
                // Widgets and the clock leave room for fewer slots; refuse instead of hiding apps
                if count > capacity {
                    let text = ui.s("apps_dont_fit").replace("%1$d", &capacity.to_string());
                    return ui.toast(&text);
                }
                ui.set_int("HOME_APPS_NUM", count)?;
                ui.dismiss()?;
                sync(ui)
            })?;
        }
        Ok(())
    })
}

fn alignment(ui: &mut Ui) -> Result {
    let rtl = system::rtl(ui)?;
    let current = ui.int("HOME_ALIGNMENT", table::START);
    let bottom = ui.boolean("HOME_BOTTOM_ALIGNMENT", false);
    let title = ui.s("home_layout_alignment");
    let labels: Vec<(String, i32)> = table::alignment_options(rtl)
        .iter()
        .map(|&(key, gravity)| (ui.s(key), gravity))
        .collect();
    let at_bottom = ui.s("align_at_bottom");
    ui.sheet(|ui, sheet| {
        sheet.title(ui, &title)?;
        for (label, gravity) in labels {
            sheet.row(
                ui,
                Item::new(&label).choice(gravity == current),
                move |ui| {
                    ui.set_int("HOME_ALIGNMENT", gravity)?;
                    sync(ui)
                },
            )?;
        }
        sheet.row(ui, Item::new(&at_bottom).checked(bottom), |ui| {
            if !ui.is_default_home() {
                let text = ui.s("please_set_parem_as_default_first");
                return ui.toast(&text);
            }
            let bottom = ui.boolean("HOME_BOTTOM_ALIGNMENT", false);
            ui.set_boolean("HOME_BOTTOM_ALIGNMENT", !bottom)?;
            sync(ui)
        })?;
        Ok(())
    })
}

fn weather(ui: &mut Ui) -> Result {
    if ui.boolean("WEATHER_ENABLED", false) {
        ui.set_boolean("WEATHER_ENABLED", false)?;
        system::weather_cleanup(ui)?;
        return sync(ui);
    }
    ui.weather()?;
    then_sync(ui)
}

fn show_icons(ui: &mut Ui) -> Result {
    if ui.boolean("SHOW_ICONS", false) {
        ui.set_boolean("SHOW_ICONS", false)?;
        ui.set_string("ICON_PACK_PACKAGE", "")?;
        return sync(ui);
    }
    ui.background_work(system::icon_packs, |ui, packs: Vec<(String, String)>| {
        if packs.is_empty() {
            return apply_icon_pack(ui, "");
        }
        let title = ui.s("select_icon_pack");
        let system_icons = ui.s("system_icons");
        ui.sheet(|ui, sheet| {
            sheet.title(ui, &title)?;
            sheet.row(ui, Item::new(&system_icons), |ui| apply_icon_pack(ui, ""))?;
            for (package, label) in packs {
                sheet.row(ui, Item::new(&label), move |ui| {
                    apply_icon_pack(ui, &package)
                })?;
            }
            Ok(())
        })
    })
}

fn apply_icon_pack(ui: &mut Ui, package: &str) -> Result {
    ui.set_boolean("SHOW_ICONS", true)?;
    ui.set_string("ICON_PACK_PACKAGE", package)?;
    sync(ui)
}

/// side is "SWIPE_LEFT" or "SWIPE_RIGHT", the stem of every key it stores.
fn swipe(ui: &mut Ui, side: &'static str) -> Result {
    let enabled = format!("{side}_ENABLED");
    let action = format!("{side}_ACTION");
    let selected = if ui.boolean(&enabled, true) {
        table::effective(ui.int(&action, -1))
    } else {
        table::NONE
    };
    let row = if side == "SWIPE_LEFT" {
        Row::SwipeLeft
    } else {
        Row::SwipeRight
    };
    let current = super::shown_text(ui, row)?;
    let choices = table::gesture_choices(system::quiet_off(ui)?, system::grayscale_granted(ui)?);
    let title = ui.s("select_action");
    let labels: Vec<(String, i32)> = choices
        .into_iter()
        .filter_map(|a| table::action_label(a).map(|key| (ui.s(key), a)))
        .collect();
    ui.sheet(|ui, sheet| {
        sheet.title(ui, &title)?;
        for (label, value) in labels {
            let mut item = Item::new(&label).choice(value == selected);
            if value == table::OPEN_APP && selected == value {
                item = item.summary(&current);
            }
            sheet.row(ui, item, move |ui| {
                // Open app is stored by the pick, so backing out keeps the old action
                if value == table::OPEN_APP {
                    let title = ui.s("select_app");
                    return ui.pick_app(title, move |ui, app| {
                        let name = ui.label(&app);
                        ui.set_string(&format!("APP_NAME_{side}"), &name)?;
                        ui.set_string(&format!("APP_PACKAGE_{side}"), &app.package)?;
                        ui.set_string(&format!("APP_USER_{side}"), &app.user_string())?;
                        ui.set_string(&format!("APP_ACTIVITY_CLASS_NAME_{side}"), &app.activity)?;
                        ui.set_int(&format!("{side}_ACTION"), table::OPEN_APP)?;
                        ui.set_boolean(&format!("{side}_ENABLED"), true)?;
                        sync(ui)
                    });
                }
                let action = format!("{side}_ACTION");
                let previous = ui.int(&action, -1);
                ui.set_int(&action, value)?;
                ui.set_boolean(&format!("{side}_ENABLED"), true)?;
                sync(ui)?;
                if value == table::LOCK_SCREEN {
                    ensure_lock(ui, move |ui| {
                        let action = format!("{side}_ACTION");
                        if ui.int(&action, -1) == table::LOCK_SCREEN {
                            ui.set_int(&action, table::reverted_lock_action(previous))?;
                        }
                        sync(ui)
                    })?;
                }
                Ok(())
            })?;
        }
        Ok(())
    })
}

fn double_tap(ui: &mut Ui) -> Result {
    let current = ui.int("DOUBLE_TAP_ACTION", table::LOCK_SCREEN);
    let choices = table::double_tap_choices(system::grayscale_granted(ui)?);
    let title = ui.s("double_tap_action");
    let labels: Vec<(String, i32)> = choices
        .into_iter()
        .filter_map(|a| table::action_label(a).map(|key| (ui.s(key), a)))
        .collect();
    ui.sheet(|ui, sheet| {
        sheet.title(ui, &title)?;
        for (label, value) in labels {
            sheet.row(ui, Item::new(&label).choice(value == current), move |ui| {
                if value == table::OPEN_APP {
                    let title = ui.s("select_app");
                    return ui.pick_app(title, |ui, app| {
                        ui.set_string("DOUBLE_TAP_APP_PACKAGE", &app.package)?;
                        ui.set_string("DOUBLE_TAP_APP_ACTIVITY", &app.activity)?;
                        ui.set_string("DOUBLE_TAP_APP_USER", &app.user_string())?;
                        ui.set_int("DOUBLE_TAP_ACTION", table::OPEN_APP)?;
                        sync(ui)
                    });
                }
                let previous = ui.int("DOUBLE_TAP_ACTION", table::LOCK_SCREEN);
                ui.set_int("DOUBLE_TAP_ACTION", value)?;
                if value == table::LOCK_SCREEN {
                    ensure_lock(ui, move |ui| {
                        if ui.int("DOUBLE_TAP_ACTION", table::LOCK_SCREEN) == table::LOCK_SCREEN {
                            ui.set_int("DOUBLE_TAP_ACTION", table::reverted_lock_action(previous))?;
                        }
                        sync(ui)
                    })?;
                }
                sync(ui)
            })?;
        }
        Ok(())
    })
}

fn ensure_lock(ui: &mut Ui, on_decline: impl Fn(&mut Ui) -> Result + 'static) -> Result {
    if system::lock_service(ui)? || system::admin(ui)? {
        return Ok(());
    }
    system::lock_consent(ui, on_decline)
}

/// GestureLetterConfigDialog: every letter with its app, a clear button per
/// mapped letter, and Disable. Clearing rebuilds the sheet.
fn letters(ui: &mut Ui) -> Result {
    let mapped = table::letters(&ui.string("GESTURE_LETTER_MAPPINGS"));
    let mut rows = Vec::new();
    for letter in table::LETTERS {
        let app = match mapped.iter().find(|m| m.0 == letter) {
            Some((_, (package, _, _))) => {
                Some(system::app_label(ui, package)?.unwrap_or_else(|| package.clone()))
            }
            None => None,
        };
        let text = match &app {
            Some(label) => format!("{letter}  →  {label}"),
            None => format!("{letter}  —  {}", ui.s("gesture_letter_not_set")),
        };
        let clear = ui
            .s("a11y_gesture_letter_clear")
            .replace("%1$s", &letter.to_string());
        rows.push((letter, text, app.is_some().then_some(clear)));
    }
    let title = ui.s("gesture_letters");
    let disable = ui.s("disable");
    ui.sheet(|ui, sheet| {
        sheet.title(ui, &title)?;
        for (letter, text, clear) in rows {
            let row = super::letter_row(ui, &text, clear.as_deref())?;
            ui.on_click(&row.1, move |ui| {
                ui.dismiss()?;
                let title = ui.s("select_app");
                ui.pick_app(title, move |ui, app| {
                    let raw = ui.string("GESTURE_LETTER_MAPPINGS");
                    let target = (app.package.clone(), app.activity.clone(), app.user_string());
                    ui.set_string(
                        "GESTURE_LETTER_MAPPINGS",
                        &table::with_letter(&raw, letter, Some(target)),
                    )?;
                    sync(ui)
                })
            })?;
            if let Some(button) = &row.0 {
                ui.on_click(button, move |ui| {
                    let raw = ui.string("GESTURE_LETTER_MAPPINGS");
                    ui.set_string(
                        "GESTURE_LETTER_MAPPINGS",
                        &table::with_letter(&raw, letter, None),
                    )?;
                    ui.dismiss()?;
                    letters(ui)
                })?;
            }
            sheet.view(ui, &row.1)?;
        }
        sheet.row(ui, Item::new(&disable).dimmed(), |ui| {
            ui.set_boolean("GESTURE_LETTERS_ENABLED", false)?;
            sync(ui)
        })?;
        Ok(())
    })
}

fn text_size(ui: &mut Ui) -> Result {
    let current = table::nearest_step(ui.float("TEXT_SIZE_SCALE", 1.0));
    let title = ui.s("text_size");
    let labels: Vec<(String, f32)> = table::TEXT_SIZE_OPTIONS
        .iter()
        .map(|&(key, step)| (ui.s(key), step))
        .collect();
    ui.sheet(|ui, sheet| {
        sheet.title(ui, &title)?;
        for (label, step) in labels {
            sheet.row(ui, Item::new(&label).choice(step == current), move |ui| {
                if table::nearest_step(ui.float("TEXT_SIZE_SCALE", 1.0)) == step {
                    return Ok(());
                }
                ui.set_float("TEXT_SIZE_SCALE", step)?;
                ui.refresh()
            })?;
        }
        Ok(())
    })
}

fn font(ui: &mut Ui) -> Result {
    let custom_loads = super::custom_font_loads(ui)?;
    let current = table::font_in_effect(
        table::font_choice(Prefs(&ui.state.prefs.values)),
        custom_loads,
    );
    let mut choices = table::FONTS.to_vec();
    if system::custom_font_file(ui)? {
        choices.push((table::CUSTOM_FONT, "font_custom"));
    }
    let labels: Vec<(String, i32)> = choices
        .iter()
        .map(|&(choice, key)| (ui.s(key), choice))
        .collect();
    let title = ui.s("font");
    let file = ui.s("font_choose_file");
    ui.sheet(|ui, sheet| {
        sheet.title(ui, &title)?;
        for (label, choice) in labels {
            sheet.row(ui, Item::new(&label).choice(choice == current), move |ui| {
                if table::font_choice(Prefs(&ui.state.prefs.values)) == choice {
                    return Ok(());
                }
                ui.set_int("FONT_CHOICE", choice)?;
                ui.refresh()
            })?;
        }
        sheet.gap(ui)?;
        sheet.row(ui, Item::new(&file), |ui| ui.pick_font())?;
        Ok(())
    })
}

fn theme(ui: &mut Ui) -> Result {
    let schedule = ui.int("THEME_SCHEDULE_MODE", table::MANUAL);
    let theme = ui.int("APP_THEME", table::NIGHT_YES);
    let manual = schedule == table::MANUAL;
    let system = theme != table::NIGHT_NO && theme != table::NIGHT_YES;
    let options = [
        (
            "light",
            manual && theme == table::NIGHT_NO,
            Theme::Manual(table::NIGHT_NO),
        ),
        (
            "dark",
            manual && theme == table::NIGHT_YES,
            Theme::Manual(table::NIGHT_YES),
        ),
        (
            "system_default",
            manual && system,
            Theme::Manual(table::FOLLOW_SYSTEM),
        ),
        (
            "scheduled",
            schedule == table::SCHEDULED,
            Theme::Schedule(table::SCHEDULED),
        ),
        (
            "sunrise_sunset",
            schedule == table::SUNRISE_SUNSET,
            Theme::Schedule(table::SUNRISE_SUNSET),
        ),
    ];
    let labels: Vec<(String, bool, Theme)> = options
        .iter()
        .map(|&(key, on, t)| (ui.s(key), on, t))
        .collect();
    let title = ui.s("theme_mode");
    ui.sheet(|ui, sheet| {
        sheet.title(ui, &title)?;
        for (label, on, choice) in labels {
            sheet.row(ui, Item::new(&label).choice(on), move |ui| match choice {
                Theme::Manual(mode) => manual_theme(ui, mode),
                Theme::Schedule(table::SCHEDULED) => schedule_times(ui),
                Theme::Schedule(mode) => scheduled_theme(ui, mode),
            })?;
        }
        Ok(())
    })
}

#[derive(Clone, Copy)]
enum Theme {
    Manual(i32),
    Schedule(i32),
}

fn manual_theme(ui: &mut Ui, mode: i32) -> Result {
    ui.set_int("THEME_SCHEDULE_MODE", table::MANUAL)?;
    system::theme_job(ui)?;
    // No early return when the mode already matches: leaving a schedule for the
    // mode it had applied changes nothing on screen, but the row must stop naming it
    let applied = ui.int("APP_THEME", table::NIGHT_YES);
    ui.set_int("APP_THEME", mode)?;
    if applied == mode {
        return sync(ui);
    }
    if ui.boolean("DAILY_WALLPAPER", false) {
        let dark = match mode {
            table::NIGHT_YES => true,
            table::NIGHT_NO => false,
            _ => system::system_dark(ui)?,
        };
        system::plain_wallpaper(ui, dark)?;
        system::wallpaper_job(ui, true)?;
    }
    ui.refresh()
}

fn scheduled_theme(ui: &mut Ui, mode: i32) -> Result {
    ui.set_int("THEME_SCHEDULE_MODE", mode)?;
    system::theme_job(ui)?;
    // Apply now instead of waiting for the job's next run
    let theme = if system::schedule_dark(ui)? {
        table::NIGHT_YES
    } else {
        table::NIGHT_NO
    };
    if ui.int("APP_THEME", table::NIGHT_YES) != theme {
        ui.set_int("APP_THEME", theme)?;
        return ui.refresh();
    }
    sync(ui)
}

/// The schedule needs actual times: light from, then dark from.
fn schedule_times(ui: &mut Ui) -> Result {
    let light = parse_time(&ui.string("THEME_LIGHT_TIME"), 7);
    pick_time(ui, "light_theme_from", light, |ui, hour, minute| {
        ui.set_string("THEME_LIGHT_TIME", &system::format_time(hour, minute))?;
        let dark = parse_time(&ui.string("THEME_DARK_TIME"), 19);
        pick_time(ui, "dark_theme_from", dark, |ui, hour, minute| {
            ui.set_string("THEME_DARK_TIME", &system::format_time(hour, minute))?;
            scheduled_theme(ui, table::SCHEDULED)
        })
    })
}

/// A 24-hour time picker in a sheet; OK hands the time on, Cancel drops it.
fn pick_time(
    ui: &mut Ui,
    title: &str,
    (hour, minute): (i32, i32),
    done: impl Fn(&mut Ui, i32, i32) -> Result + 'static,
) -> Result {
    let title = ui.s(title);
    // android.R.string.ok and cancel, the TimePickerDialog buttons
    let ok = system::android_string(ui, 0x0104_000a)?;
    let cancel = system::android_string(ui, 0x0104_0000)?;
    let picker = super::time_picker(ui, hour, minute)?;
    ui.sheet(|ui, sheet| {
        sheet.title(ui, &title)?;
        sheet.view(ui, &picker)?;
        sheet.row(ui, Item::new(&ok).primary().keep_open(), move |ui| {
            let Some((hour, minute)) = super::picked_time(ui)? else {
                return Ok(());
            };
            ui.dismiss()?;
            done(ui, hour, minute)
        })?;
        sheet.row(ui, Item::new(&cancel).dimmed(), |_| Ok(()))?;
        Ok(())
    })
}

fn daily_wallpaper(ui: &mut Ui) -> Result {
    let on = ui.boolean("DAILY_WALLPAPER", false);
    let default_home = ui.is_default_home();
    if !on && !default_home {
        let text = ui.s("set_as_default_launcher_first");
        return ui.toast(&text);
    }
    if on {
        stop_daily_wallpaper(ui)?;
        return sync(ui);
    }
    ui.set_boolean("DAILY_WALLPAPER", true)?;
    sync(ui)?;
    system::wallpaper_job(ui, true)?;
    let text = ui.s(if default_home {
        "your_wallpaper_will_update_shortly"
    } else {
        "parem_is_not_default_launcher"
    });
    ui.toast(&text)
}

fn stop_daily_wallpaper(ui: &mut Ui) -> Result {
    system::wallpaper_job(ui, false)?;
    ui.set_string("DAILY_WALLPAPER_URL", "")?;
    ui.set_boolean("DAILY_WALLPAPER", false)
}

fn remove_wallpaper(ui: &mut Ui) -> Result {
    system::plain_wallpaper(ui, true)?;
    if !ui.boolean("DAILY_WALLPAPER", false) {
        return Ok(());
    }
    stop_daily_wallpaper(ui)?;
    sync(ui)
}

fn confirm_import(ui: &mut Ui) -> Result {
    let message = ui.s("import_settings_confirm");
    let confirm = ui.s("confirm");
    let cancel = ui.s("cancel");
    ui.sheet(|ui, sheet| {
        sheet.message(ui, &message)?;
        sheet.row(ui, Item::new(&confirm), |ui| ui.import_settings())?;
        sheet.row(ui, Item::new(&cancel).dimmed(), |_| Ok(()))?;
        Ok(())
    })
}
