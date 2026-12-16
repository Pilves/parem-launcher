//! What a tap on each row does (the cards' onClick and onLongClick).
use super::{
    sync, system,
    table::{self, Prefs, Row, Target},
};
use crate::{App, Page, Result, Ui, apps::Selection, drawer, prefs::Value, sheet::Row as Item};
use std::rc::Rc;

type Pick = Rc<dyn Fn(&mut Ui, i32) -> Result>;

pub(super) fn click(ui: &mut Ui, row: Row) -> Result {
    match row {
        Row::SetDefaultTop | Row::SetDefault => ui.set_default_home(),
        Row::ScreenTime => {
            ui.usage_access_sheet()?;
            then_sync(ui)
        }
        Row::AppLimits => {
            // A limit saved without usage access never fires
            if !ui.usage_granted() {
                return ui.usage_access_sheet();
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
        Row::Weather => {
            // Turning it off refreshes the page; turning it on opens the place search
            ui.weather()?;
            then_sync(ui)
        }
        Row::LayoutLock
        | Row::AutoKeyboard
        | Row::SortByUsage
        | Row::AutoLaunch
        | Row::DimWallpaper => {
            flip(ui, row)?;
            sync(ui)
        }
        Row::StatusBar => {
            flip(ui, row)?;
            ui.system_bars()?;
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
        Row::Theme => {
            ui.theme_schedule()?;
            then_sync(ui)
        }
        Row::TextSize => text_size(ui),
        Row::Font => ui.pick_font(),
        Row::DailyWallpaper => ui.daily_wallpaper(),
        Row::About => ui.settings_link(table::URL_ABOUT),
        Row::Github => ui.settings_link(table::URL_GITHUB),
        Row::Privacy => ui.settings_link(table::URL_PRIVACY),
        Row::Licences => licences(ui),
        Row::Export => ui.export_settings(),
        Row::Import => ui.import_settings(),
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
        // Kotlin's long press opens the same picker as the tap
        Row::Theme => ui.theme_schedule(),
        Row::DailyWallpaper => ui.remove_wallpaper(),
        _ => Ok(()),
    }
}

pub(super) fn clear_history(ui: &mut Ui) -> Result {
    drawer::clear_history(ui)?;
    let text = ui.s("search_history_cleared");
    ui.toast(&text)
}

pub(super) fn wallpaper_source(ui: &mut Ui) -> Result {
    let url = crate::network::wallpaper_url(ui)?;
    ui.settings_link(&url)
}

/// The omnibox's quiet sub-settings open what the quiet sheet offers, or the
/// sheet itself while the filter is not on.
pub(super) fn quiet_control(ui: &mut Ui, target: Target) -> Result {
    if !system::quiet_on(ui)? {
        ui.quiet_settings()?;
        return then_sync(ui);
    }
    match target {
        Target::QuietAllowed => ui.quiet_allowed(),
        Target::QuietSilent => {
            // Hidden apps post notifications too; render() turns this off again
            ui.state.picker_include_hidden = true;
            let title = ui.s("select_app");
            ui.pick_app(title, |ui, app: App, previous| {
                ui.enter(previous)?;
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

/// GPL section 5(d): copyright, no warranty and where to read the licence,
/// then the notices of the crates linked into the library.
fn licences(ui: &mut Ui) -> Result {
    let title = ui.s("licences");
    let notice = ui.s("licences_notice");
    ui.sheet(|ui, sheet| {
        sheet.title(ui, &title)?;
        sheet.message(ui, &notice)?;
        // One view per paragraph: a single 26 KB text view never reaches
        // the accessibility tree whole, so screen readers stopped early.
        for paragraph in include_str!("../../third-party-notices.txt").split("\n\n") {
            sheet.message(ui, paragraph)?;
        }
        Ok(())
    })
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
    let capacity = crate::home::capacity(ui);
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

fn show_icons(ui: &mut Ui) -> Result {
    if ui.boolean("SHOW_ICONS", false) {
        return apply_icon_pack(ui, false, "");
    }
    ui.background_work(system::icon_packs, |ui, packs: Vec<(String, String)>| {
        if packs.is_empty() {
            return apply_icon_pack(ui, true, "");
        }
        let title = ui.s("select_icon_pack");
        let system_icons = ui.s("system_icons");
        ui.sheet(|ui, sheet| {
            sheet.title(ui, &title)?;
            sheet.row(ui, Item::new(&system_icons), |ui| {
                apply_icon_pack(ui, true, "")
            })?;
            for (package, label) in packs {
                sheet.row(ui, Item::new(&label), move |ui| {
                    apply_icon_pack(ui, true, &package)
                })?;
            }
            Ok(())
        })
    })
}

fn apply_icon_pack(ui: &mut Ui, enabled: bool, package: &str) -> Result {
    ui.set_group([
        ("SHOW_ICONS", Value::Boolean(enabled)),
        ("ICON_PACK_PACKAGE", Value::String(package.to_owned())),
    ])?;
    ui.prepare_icons()?;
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
                let prefs = Prefs(&ui.state.prefs.values);
                item = item.summary(table::swipe_app_name(prefs, side));
            }
            sheet.row(ui, item, move |ui| {
                // Open app is stored by the pick, so backing out keeps the old action
                if value == table::OPEN_APP {
                    let title = ui.s("select_app");
                    ui.state.picker_current = Selection::new(
                        ui.string(&format!("APP_PACKAGE_{side}")),
                        ui.string(&format!("APP_ACTIVITY_CLASS_NAME_{side}")),
                        ui.string(&format!("APP_USER_{side}")),
                    );
                    return ui.pick_app(title, move |ui, app, previous| {
                        ui.set_group([
                            (format!("APP_NAME_{side}"), Value::String(ui.label(&app))),
                            (format!("APP_USER_{side}"), Value::String(app.user_string())),
                            (format!("APP_PACKAGE_{side}"), Value::String(app.package)),
                            (
                                format!("APP_ACTIVITY_CLASS_NAME_{side}"),
                                Value::String(app.activity),
                            ),
                            (format!("{side}_ACTION"), Value::Int(table::OPEN_APP)),
                            (format!("{side}_ENABLED"), Value::Boolean(true)),
                        ])?;
                        ui.enter(previous)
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
                    ui.state.picker_current = Selection::new(
                        ui.string("DOUBLE_TAP_APP_PACKAGE"),
                        ui.string("DOUBLE_TAP_APP_ACTIVITY"),
                        ui.string("DOUBLE_TAP_APP_USER"),
                    );
                    return ui.pick_app(title, |ui, app, previous| {
                        ui.set_group([
                            ("DOUBLE_TAP_APP_USER", Value::String(app.user_string())),
                            ("DOUBLE_TAP_APP_PACKAGE", Value::String(app.package)),
                            ("DOUBLE_TAP_APP_ACTIVITY", Value::String(app.activity)),
                            ("DOUBLE_TAP_ACTION", Value::Int(table::OPEN_APP)),
                        ])?;
                        ui.enter(previous)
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
    ui.lock_consent(on_decline)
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
            let saved =
                mapped
                    .iter()
                    .find(|m| m.0 == letter)
                    .and_then(|(_, (package, activity, user))| {
                        Selection::new(package.clone(), activity.clone(), user.clone())
                    });
            ui.on_click(&row.0, move |ui| {
                ui.dismiss()?;
                let title = ui.s("select_app");
                ui.state.picker_current = saved.clone();
                ui.pick_app(title, move |ui, app, previous| {
                    let raw = ui.string("GESTURE_LETTER_MAPPINGS");
                    let user = app.user_string();
                    let target = (app.package, app.activity, user);
                    ui.set_string(
                        "GESTURE_LETTER_MAPPINGS",
                        &table::with_letter(&raw, letter, Some(target)),
                    )?;
                    ui.enter(previous)
                })
            })?;
            if let Some(button) = &row.1 {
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
            sheet.view(ui, &row.2)?;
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
