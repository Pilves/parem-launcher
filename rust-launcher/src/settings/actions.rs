//! Actions for the visible Settings rows.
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
        Row::LayoutLock | Row::AutoKeyboard | Row::SortByUsage | Row::AutoLaunch => {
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
            if !ui.boolean("OMNIBOX_HISTORY_ENABLED", false) {
                flip(ui, row)?;
                return sync(ui);
            }
            ui.sheet(|ui, sheet| {
                if ui.has("OMNIBOX_HISTORY") {
                    crate::home::option(ui, sheet, "menu_clear_history", clear_history)?;
                }
                let label = ui.s("menu_disable_history");
                sheet.row(ui, Item::new(&label).destructive(), |ui| {
                    ui.set_boolean("OMNIBOX_HISTORY_ENABLED", false)?;
                    drawer::clear_history(ui)?;
                    sync(ui)
                })?;
                Ok(())
            })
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
        Row::DailyWallpaper if ui.boolean("DAILY_WALLPAPER", false) => ui.sheet(|ui, sheet| {
            if !crate::network::wallpaper_url(ui)?.is_empty() {
                crate::home::option(ui, sheet, "menu_source", wallpaper_source)?;
            }
            crate::home::option(ui, sheet, "menu_off", |ui| ui.daily_wallpaper())
        }),
        Row::DailyWallpaper => ui.daily_wallpaper(),
        Row::DimWallpaper => dim_wallpaper(ui),
        Row::About => ui.settings_link(table::URL_ABOUT),
        Row::Feedback => ui.settings_link(table::URL_FEEDBACK),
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

fn dim_wallpaper(ui: &mut Ui) -> Result {
    let current = super::dim_choice(ui);
    let title = ui.s("dim_wallpaper");
    ui.sheet(|ui, sheet| {
        sheet.title(ui, &title)?;
        for (key, value) in table::DIM_OPTIONS {
            let label = ui.s(key);
            let mut item = Item::new(&label).choice(value == current);
            if value.is_none() {
                item = item.summary(&ui.s("dim_wallpaper_automatic"));
            }
            sheet.row(ui, item, move |ui| {
                match value {
                    Some(on) => ui.set_boolean("DIM_WALLPAPER", on)?,
                    None => ui.remove("DIM_WALLPAPER")?,
                }
                sync(ui)
            })?;
        }
        Ok(())
    })
}

pub(super) fn wallpaper(ui: &mut Ui) -> Result {
    ui.sheet(|ui, sheet| {
        crate::home::option(ui, sheet, "menu_system_picker", |ui| ui.wallpaper())?;
        let label = ui.s("menu_black");
        let daily = ui.boolean("DAILY_WALLPAPER", false);
        let summary = ui.s(if daily {
            "menu_stops_daily"
        } else {
            "menu_black_screens"
        });
        let item = Item::new(&label).summary(&summary);
        sheet.row(ui, item, |ui| ui.remove_wallpaper())?;
        Ok(())
    })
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

/// The omnibox's quiet sub-settings open what the quiet sheet offers while
/// the filter is on.
pub(super) fn quiet_control(ui: &mut Ui, target: Target) -> Result {
    match target {
        Target::QuietAllowed => ui.quiet_allowed(),
        Target::QuietSilent => {
            // Hidden apps post notifications too; render() turns this off again
            ui.state.picker_include_hidden = true;
            let title = ui.s("select_app");
            ui.pick_app(title, |ui, app: App, previous| {
                ui.enter(previous)?;
                // Android's page can show only this profile's copy of an app.
                if app.user != ui.state.user {
                    return drawer::show_info(ui, &app);
                }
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
    let capacity = crate::home::capacity(ui).clamp(0, 8);
    let current = ui.int("HOME_APPS_NUM", 4);
    let title = ui.s("apps_on_home_screen");
    let mut note = None;
    if capacity < 8 {
        let mut text = ui.s("apps_dont_fit").replace("%1$d", &capacity.to_string());
        if current > capacity {
            // The wheel cannot show the saved number, and Save replaces it.
            let saved = ui.s("apps_now_set_to");
            text = format!("{text} {}", saved.replace("%1$d", &current.to_string()));
        }
        note = Some(text);
    }
    let labels: Vec<_> = (0..=capacity).map(|x| x.to_string()).collect();
    ui.steps_with_note(
        &title,
        note.as_deref(),
        &labels,
        current.max(0) as usize,
        "save",
        move |ui, n| {
            let capacity = crate::home::capacity(ui);
            if n as i32 > capacity {
                let text = ui.s("apps_dont_fit").replace("%1$d", &capacity.to_string());
                return ui.toast(&text);
            }
            ui.set_int("HOME_APPS_NUM", n as i32)?;
            sync(ui)
        },
    )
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
        let horizontal = ui.s("menu_horizontal");
        let side = ui.s(table::alignment_label(current, rtl));
        sheet.row(
            ui,
            Item::new(&horizontal).summary(&side).keep_open(),
            move |ui| {
                ui.submenu(|ui, sheet| {
                    for (label, gravity) in &labels {
                        let gravity = *gravity;
                        sheet.row(
                            ui,
                            Item::new(label).choice(table::same_side(gravity, current)),
                            move |ui| {
                                ui.set_int("HOME_ALIGNMENT", gravity)?;
                                sync(ui)
                            },
                        )?;
                    }
                    Ok(())
                })
            },
        )?;
        crate::home::option(ui, sheet, "menu_apply_list", |ui| {
            let gravity = ui.int("HOME_ALIGNMENT", table::START);
            ui.set_int("APP_LABEL_ALIGNMENT", gravity)?;
            sync(ui)
        })?;
        sheet.row(ui, Item::new(&at_bottom).checked(bottom), |ui| {
            let bottom = ui.boolean("HOME_BOTTOM_ALIGNMENT", false);
            if !bottom && !ui.is_default_home() {
                let text = ui.s("please_set_parem_as_default_first");
                return ui.toast(&text);
            }
            ui.set_boolean("HOME_BOTTOM_ALIGNMENT", !bottom)?;
            sync(ui)
        })?;
        Ok(())
    })
}

fn show_icons(ui: &mut Ui) -> Result {
    ui.background_work(system::icon_packs, |ui, packs: Vec<(String, String)>| {
        let enabled = ui.boolean("SHOW_ICONS", false);
        let pack = ui.string("ICON_PACK_PACKAGE");
        ui.sheet(|ui, sheet| {
            let off = ui.s("off");
            let system = ui.s("system_icons");
            sheet.row(ui, Item::new(&off).choice(!enabled), |ui| {
                apply_icon_pack(ui, false, "")
            })?;
            sheet.row(
                ui,
                Item::new(&system).choice(enabled && pack.is_empty()),
                |ui| apply_icon_pack(ui, true, ""),
            )?;
            if !packs.is_empty() {
                let label = ui.s("select_icon_pack");
                let mut row = Item::new(&label).keep_open();
                if let Some((_, name)) = packs.iter().find(|(pkg, _)| pkg == &pack) {
                    row = row.summary(name);
                }
                sheet.row(ui, row, move |ui| {
                    ui.submenu(|ui, sheet| {
                        for (pkg, name) in &packs {
                            let pkg = pkg.clone();
                            sheet.row(ui, Item::new(name).choice(pkg == pack), move |ui| {
                                apply_icon_pack(ui, true, &pkg)
                            })?;
                        }
                        Ok(())
                    })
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
    let app = table::swipe_app_name(Prefs(&ui.state.prefs.values), side).to_owned();
    assignment(ui, title, choices, selected, Some(app), move |ui, value| {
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
    })
}

fn double_tap(ui: &mut Ui) -> Result {
    let current = ui.int("DOUBLE_TAP_ACTION", table::LOCK_SCREEN);
    let choices = table::double_tap_choices(system::grayscale_granted(ui)?);
    let title = ui.s("double_tap_action");
    assignment(ui, title, choices, current, None, |ui, value| {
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
    })
}

fn assignment(
    ui: &mut Ui,
    title: String,
    choices: Vec<i32>,
    current: i32,
    app: Option<String>,
    pick: impl Fn(&mut Ui, i32) -> Result + 'static,
) -> Result {
    let pick: Pick = Rc::new(pick);
    ui.sheet(|ui, sheet| {
        sheet.title(ui, &title)?;
        let open = ui.s("open_app");
        let mut item = Item::new(&open).choice(current == table::OPEN_APP);
        if let Some(name) = app.filter(|_| current == table::OPEN_APP) {
            item = item.summary(&name);
        }
        let choose = pick.clone();
        sheet.row(ui, item, move |ui| choose(ui, table::OPEN_APP))?;
        let label = ui.s("menu_action");
        let mut item = Item::new(&label).keep_open();
        if current != table::NONE
            && current != table::OPEN_APP
            && let Some(key) = table::action_label(current)
        {
            item = item.summary(&ui.s(key));
        }
        let choose = pick.clone();
        sheet.row(ui, item, move |ui| {
            ui.submenu(|ui, sheet| {
                for (key, values) in table::assignment_groups(&choices) {
                    let label = ui.s(key);
                    let pick = choose.clone();
                    if values.len() == 1 {
                        let value = values[0];
                        let text = ui.s(table::action_label(value).unwrap());
                        sheet.row(ui, Item::new(&text).choice(value == current), move |ui| {
                            pick(ui, value)
                        })?;
                    } else {
                        sheet.row(ui, Item::new(&label).keep_open(), move |ui| {
                            ui.submenu(|ui, sheet| {
                                for &value in &values {
                                    let text = ui.s(table::action_label(value).unwrap());
                                    let pick = pick.clone();
                                    sheet.row(
                                        ui,
                                        Item::new(&text).choice(value == current),
                                        move |ui| pick(ui, value),
                                    )?;
                                }
                                Ok(())
                            })
                        })?;
                    }
                }
                Ok(())
            })
        })?;
        let none = ui.s("none");
        sheet.row(
            ui,
            Item::new(&none).choice(current == table::NONE),
            move |ui| pick(ui, table::NONE),
        )?;
        Ok(())
    })
}

fn ensure_lock(ui: &mut Ui, on_decline: impl Fn(&mut Ui) -> Result + 'static) -> Result {
    if system::lock_service(ui)? || system::admin(ui)? {
        return Ok(());
    }
    ui.lock_consent(on_decline)
}

fn letters(ui: &mut Ui) -> Result {
    let mapped = table::letters(&ui.string("GESTURE_LETTER_MAPPINGS"));
    let title = ui.s("gesture_letters");
    let disable = ui.s("disable");
    ui.sheet(|ui, sheet| {
        sheet.title(ui, &title)?;
        for letter in table::LETTERS {
            let Some((_, (package, activity, user))) = mapped.iter().find(|m| m.0 == letter) else {
                sheet.row(ui, Item::new(&format!("{letter}  —")), move |ui| {
                    assign_letter(ui, letter, None)
                })?;
                continue;
            };
            let app = match ui.saved_label(package, user) {
                Some(name) => name,
                None => system::app_label(ui, package)?.unwrap_or_else(|| package.clone()),
            };
            let text = format!("{letter}  →  {app}");
            let saved = Selection::new(package.clone(), activity.clone(), user.clone());
            sheet.row(ui, Item::new(&text).keep_open(), move |ui| {
                let current = saved.clone();
                ui.submenu(|ui, sheet| {
                    sheet.title(ui, &text)?;
                    let change = ui.s("change_app");
                    sheet.row(ui, Item::new(&change), move |ui| {
                        assign_letter(ui, letter, current.clone())
                    })?;
                    let clear = ui
                        .s("a11y_gesture_letter_clear")
                        .replace("%1$s", &letter.to_string());
                    sheet.row(ui, Item::new(&clear), move |ui| {
                        let raw = ui.string("GESTURE_LETTER_MAPPINGS");
                        ui.set_string(
                            "GESTURE_LETTER_MAPPINGS",
                            &table::with_letter(&raw, letter, None),
                        )?;
                        letters(ui)
                    })?;
                    Ok(())
                })
            })?;
        }
        sheet.row(ui, Item::new(&disable).dimmed(), |ui| {
            ui.set_boolean("GESTURE_LETTERS_ENABLED", false)?;
            sync(ui)
        })?;
        Ok(())
    })
}

fn assign_letter(ui: &mut Ui, letter: char, saved: Option<Selection>) -> Result {
    let title = ui.s("select_app");
    ui.state.picker_current = saved;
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
}

fn text_size(ui: &mut Ui) -> Result {
    let current = table::nearest_step(ui.float("TEXT_SIZE_SCALE", 1.0));
    let title = ui.s("text_size");
    let labels: Vec<_> = table::TEXT_SIZE_OPTIONS
        .iter()
        .map(|(key, _)| ui.s(key))
        .collect();
    let index = table::TEXT_STEPS
        .iter()
        .position(|&n| n == current)
        .unwrap_or(1);
    ui.steps(&title, &labels, index, "save", move |ui, n| {
        let step = table::TEXT_STEPS[n];
        if step != current {
            ui.set_float("TEXT_SIZE_SCALE", step)?;
            ui.refresh()?;
        }
        Ok(())
    })
}
