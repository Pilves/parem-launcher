//! All edits are staged. A picker cancellation, failed validation or a layout
//! locked while the picker was open must leave the saved slot untouched.
use super::{
    locked, message, option,
    slots::{self, FOLDER_LIMIT, Folder, Link, Slot},
};
use crate::{
    App, Page, Result, Ui, drawer,
    sheet::{Checklist, Row},
};
use std::{cell::RefCell, collections::HashMap, rc::Rc};

pub(super) fn tap(ui: &mut Ui, number: usize) -> Result {
    let slot = Slot::read(ui, number);
    if let Some(folder) = slot.folder {
        return ui.sheet(|ui, sheet| {
            sheet.title(ui, &folder.name)?;
            for link in folder.links {
                sheet.row(ui, Row::new(&link.name), move |ui| link.launch(ui))?;
            }
            if !locked(ui) {
                sheet.gap(ui)?;
                option(ui, sheet, "edit_folder", move |ui| edit_folder(ui, number))?;
            }
            Ok(())
        });
    }
    if slot.link.present() {
        return slot.link.launch(ui);
    }
    if locked(ui) {
        return unlock(ui);
    }
    message(ui, "long_press_to_select_app")
}

fn unlock(ui: &mut Ui) -> Result {
    ui.sheet(|ui, sheet| {
        let title = ui.s("app_menu_layout_locked");
        sheet.title(ui, &title)?;
        option(ui, sheet, "app_menu_unlock", |ui| {
            ui.set_boolean("HOME_LAYOUT_LOCKED", false)?;
            ui.refresh()
        })
    })
}

pub(super) fn long(ui: &mut Ui, number: usize) -> Result {
    if locked(ui) {
        return unlock(ui);
    }
    let slot = Slot::read(ui, number);
    ui.sheet(|ui, sheet| {
        let title = if slot.title().is_empty() {
            ui.s("app_menu_add_home")
        } else {
            slot.title().to_owned()
        };
        sheet.title(ui, &title)?;
        if slot.folder.is_none() && slot.link.present() {
            option(ui, sheet, "app_menu_rename_home", move |ui| {
                rename(ui, number)
            })?;
            if slot.link.url.is_empty()
                && let Some(app) = slot.link.resolve(ui)
            {
                drawer::app_rows(ui, sheet, &app)?;
                let heading = ui.s("app_menu_home_slot");
                sheet.section(ui, &heading)?;
            }
        }
        let choose = if slot.occupied() {
            "change_app"
        } else {
            "select_app"
        };
        option(ui, sheet, choose, move |ui| {
            let title = ui.s(choose);
            ui.state.picker_current = Slot::read(ui, number).link.resolve(ui);
            ui.pick_app(title, move |ui, app| {
                let link = Link::from_app(&app, ui.label(&app));
                replace(ui, number, Slot { link, folder: None })
            })
        })?;
        option(ui, sheet, "add_website", move |ui| {
            website(ui, move |ui, link| {
                replace(ui, number, Slot { link, folder: None })
            })
        })?;
        let edit = if slot.folder.is_some() {
            "edit_folder"
        } else {
            "create_folder"
        };
        option(ui, sheet, edit, move |ui| edit_folder(ui, number))?;
        if slot.occupied() {
            sheet.gap(ui)?;
            let name = ui.s(if slot.folder.is_some() {
                "app_menu_remove_folder"
            } else {
                "app_menu_remove_home"
            });
            sheet.row(ui, Row::new(&name).destructive(), move |ui| {
                remove(ui, number)
            })?;
        }
        Ok(())
    })
}

pub(super) fn pin(ui: &mut Ui, app: &App) -> Result {
    if locked(ui) {
        return unlock(ui);
    }
    let link = Link::from_app(app, ui.label(app));
    ui.sheet(|ui, sheet| {
        let title = ui.s("app_menu_add_home");
        sheet.title(ui, &title)?;
        let empty = ui.s("home_rust_empty");
        let count = slots::count(ui);
        for number in 1..=count.max(1) {
            let slot = Slot::read(ui, number);
            let name = if slot.title().is_empty() {
                &empty
            } else {
                slot.title()
            };
            let label = format!("{number} · {name}");
            let link = link.clone();
            sheet.row(ui, Row::new(&label), move |ui| {
                if slots::count(ui) == 0 && !locked(ui) {
                    ui.set_int("HOME_APPS_NUM", 1)?;
                }
                replace(
                    ui,
                    number,
                    Slot {
                        link: link.clone(),
                        folder: None,
                    },
                )
            })?;
        }
        Ok(())
    })
}

fn replace(ui: &mut Ui, number: usize, value: Slot) -> Result {
    if locked(ui) {
        return unlock(ui);
    }
    if !(1..=slots::count(ui)).contains(&number) {
        return ui.refresh();
    }
    value.save(ui, number)?;
    ui.state.home.undo = None;
    ui.go(Page::Home)
}

fn remove(ui: &mut Ui, number: usize) -> Result {
    if locked(ui) {
        return unlock(ui);
    }
    let before = Slot::read(ui, number);
    if !before.occupied() {
        return Ok(());
    }
    Slot::default().save(ui, number)?;
    ui.state.home.undo = Some((number, before));
    ui.refresh()
}

pub(super) fn undo(ui: &mut Ui, number: usize) -> Result {
    if let Some((id, before)) = ui.state.home.undo.take()
        && id == number
        && !locked(ui)
        && number <= slots::count(ui)
        && Slot::read(ui, id) == Slot::default()
    {
        before.save(ui, id)?;
    }
    ui.refresh()
}

fn rename(ui: &mut Ui, number: usize) -> Result {
    let slot = Slot::read(ui, number);
    ui.sheet(|ui, sheet| {
        let title = ui.s("app_menu_rename_home");
        sheet.title(ui, &title)?;
        let hint = ui.s("app_menu_name");
        let edit = ui.edit(&hint, &slot.link.name)?;
        let name = Rc::new(RefCell::new(slot.link.name.clone()));
        let change = name.clone();
        ui.on_change(&edit, move |_, text| {
            *change.borrow_mut() = text;
            Ok(())
        })?;
        sheet.view(ui, &edit)?;
        let save = ui.s("save");
        sheet.row(ui, Row::new(&save).primary().keep_open(), move |ui| {
            let label = slots::label(&name.borrow());
            if !slots::visible(&label) {
                return message(ui, "type_a_new_app_name_first");
            }
            if Slot::read(ui, number) != slot {
                return ui.refresh();
            }
            let mut value = slot.clone();
            value.link.name = label;
            replace(ui, number, value)
        })?;
        Ok(())
    })
}

fn website(ui: &mut Ui, done: impl Fn(&mut Ui, Link) -> Result + 'static) -> Result {
    ui.child_sheet(|ui, sheet| {
        let title = ui.s("add_website");
        sheet.title(ui, &title)?;
        let fields = Rc::new(RefCell::new([String::new(), String::new()]));
        for (index, key) in ["website_url_hint", "website_label_hint"]
            .iter()
            .enumerate()
        {
            let hint = ui.s(key);
            let edit = ui.edit(&hint, "")?;
            if index == 0 {
                // TYPE_CLASS_TEXT | TYPE_TEXT_VARIATION_URI
                ui.env
                    .call_method(&edit, "setInputType", "(I)V", &[17.into()])?;
            }
            let fields = fields.clone();
            ui.on_change(&edit, move |_, text| {
                fields.borrow_mut()[index] = text;
                Ok(())
            })?;
            sheet.view(ui, &edit)?;
        }
        let save = ui.s("save");
        sheet.row(ui, Row::new(&save).primary().keep_open(), move |ui| {
            let [address, custom] = &*fields.borrow();
            let Some(url) = slots::checked_url(ui, address, true) else {
                return message(ui, "invalid_url");
            };
            let mut name = slots::label(custom);
            if !slots::visible(&name) {
                name = slots::label(slots::host(&url));
            }
            if !slots::visible(&name) {
                return message(ui, "app_menu_enter_name");
            }
            let link = Link {
                name,
                url,
                user: format!("UserHandle{{{}}}", ui.state.user),
                ..Link::default()
            };
            ui.dismiss()?;
            done(ui, link)
        })?;
        Ok(())
    })
}

fn edit_folder(ui: &mut Ui, number: usize) -> Result {
    let slot = Slot::read(ui, number);
    let initial = slot.folder.unwrap_or_else(|| {
        let seed = !slot.link.package.is_empty() || !slot.link.url.is_empty();
        Folder {
            name: String::new(),
            links: seed.then_some(slot.link).into_iter().collect(),
        }
    });
    folder_form(ui, number, initial)
}

fn folder_form(ui: &mut Ui, number: usize, initial: Folder) -> Result {
    if locked(ui) {
        return unlock(ui);
    }
    let folder = Rc::new(RefCell::new(initial));
    ui.sheet(|ui, sheet| {
        let title = ui.s(if Slot::read(ui, number).folder.is_some() {
            "edit_folder"
        } else {
            "create_folder"
        });
        sheet.title(ui, &title)?;
        let caption = ui.s("folder_name");
        sheet.section(ui, &caption)?;
        let hint = ui.s("folder_name_hint");
        let name = ui.edit(&hint, &folder.borrow().name)?;
        let draft = folder.clone();
        ui.on_change(&name, move |_, text| {
            draft.borrow_mut().name = text;
            Ok(())
        })?;
        sheet.view(ui, &name)?;
        let count = folder
            .borrow()
            .links
            .iter()
            .filter(|l| l.url.is_empty())
            .count();
        let select = ui.s("select_apps");
        let title = ui
            .s("picker_selected_count")
            .replace("%1$s", &select)
            .replace("%2$d", &count.to_string());
        let draft = folder.clone();
        sheet.row(ui, Row::new(&title).keep_open(), move |ui| {
            choose_members(ui, number, draft.borrow().clone())
        })?;
        for (i, link) in folder
            .borrow()
            .links
            .iter()
            .enumerate()
            .filter(|(_, l)| !l.url.is_empty())
        {
            let draft = folder.clone();
            sheet.row(ui, Row::new(&link.name).checked(true), move |ui| {
                let mut next = draft.borrow().clone();
                next.links.remove(i);
                folder_form(ui, number, next)
            })?;
        }
        let add = ui.s("add_website");
        let draft = folder.clone();
        sheet.row(ui, Row::new(&add).keep_open(), move |ui| {
            let previous = draft.borrow().clone();
            if previous.links.len() >= FOLDER_LIMIT {
                return message(ui, "folder_full");
            }
            website(ui, move |ui, link| {
                let mut next = previous.clone();
                next.links.push(link);
                folder_form(ui, number, next)
            })
        })?;
        let save = ui.s("save");
        sheet.row(ui, Row::new(&save).primary().keep_open(), move |ui| {
            let mut result = folder.borrow().clone();
            result.name = slots::label(&result.name);
            if !slots::visible(&result.name) || result.links.is_empty() {
                return message(ui, "folder_needs_name_and_app");
            }
            if result.links.len() > FOLDER_LIMIT {
                return message(ui, "folder_full");
            }
            replace(
                ui,
                number,
                Slot {
                    folder: Some(result),
                    ..Slot::default()
                },
            )
        })?;
        Ok(())
    })
}

fn app_key(link: &Link) -> String {
    format!("{}|{}|{}", link.package, link.activity, link.user)
}

/// Preserve labels, hidden apps and temporarily unavailable work-profile apps
/// when re-opening an existing folder. Only offer currently visible apps.
fn choose_members(ui: &mut Ui, number: usize, draft: Folder) -> Result {
    let hidden = ui.strings("HIDDEN_APPS");
    let mut entries = Vec::new();
    let mut choices = HashMap::new();
    for app in &ui.state.apps {
        if app.private
            || app.package == ui.state.package
            || hidden.contains(&app.key())
            || (app.user == ui.state.user && hidden.contains(&app.package))
        {
            continue;
        }
        let link = Link::from_app(app, ui.label(app));
        let id = app_key(&link);
        entries.push((id.clone(), link.name.clone()));
        choices.insert(id, link);
    }
    let (sites, apps): (Vec<_>, Vec<_>) = draft.links.into_iter().partition(|l| !l.url.is_empty());
    let selected = apps.iter().map(app_key).collect::<Vec<_>>();
    for app in apps {
        choices.insert(app_key(&app), app);
    }
    let title = ui.s("select_apps");
    let limit = ui.s("folder_full");
    let list = Checklist::new(&title, entries)
        .selected(selected)
        .max(FOLDER_LIMIT.saturating_sub(sites.len()), &limit);
    ui.app_checklist(list, move |ui, ids| {
        let links = ids
            .iter()
            .filter_map(|id| choices.get(id).cloned())
            .chain(sites.clone())
            .collect();
        folder_form(
            ui,
            number,
            Folder {
                name: draft.name.clone(),
                links,
            },
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn folder_membership_distinguishes_activities_and_users() {
        let app = Link {
            package: "demo".into(),
            activity: "Main".into(),
            user: "UserHandle{0}".into(),
            ..Link::default()
        };
        let work = Link {
            user: "UserHandle{10}".into(),
            ..app.clone()
        };
        let secondary = Link {
            activity: "Secondary".into(),
            ..app.clone()
        };
        assert_ne!(app_key(&app), app_key(&work));
        assert_ne!(app_key(&app), app_key(&secondary));
    }
}
