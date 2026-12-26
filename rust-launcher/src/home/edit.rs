//! All edits are staged. A picker cancellation, failed validation or a layout
//! locked while the picker was open must leave the saved slot untouched.
use super::{
    locked, message, option,
    slots::{self, FOLDER_LIMIT, Folder, Link, Slot},
};
use crate::{
    Obj, Page, Result, Ui,
    sheet::{Checklist, Row},
};
use std::{
    cell::{Cell, RefCell},
    collections::HashMap,
    rc::Rc,
};

pub(super) fn tap(ui: &mut Ui, number: usize) -> Result {
    let slot = Slot::read(ui, number);
    if let Some(folder) = slot.folder {
        return ui.sheet(|ui, sheet| {
            sheet.pane_name(ui, &folder.name)?;
            for link in folder.links {
                let mut row = Row::new(&link.name);
                if let Some(user) = link.profile(ui.state.user) {
                    row = row.summary(&ui.s(ui.profile_name(user)));
                }
                sheet.row(ui, row, move |ui| link.launch(ui))?;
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
    long(ui, number)
}

pub(crate) fn unlock(ui: &mut Ui) -> Result {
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
    if !slot.occupied() {
        return ui.sheet(|ui, sheet| choices(ui, sheet, number, &slot));
    }
    ui.sheet(|ui, sheet| {
        sheet.title(ui, slot.title())?;
        let folder = slot.folder.is_some();
        if folder {
            option(ui, sheet, "edit_folder", move |ui| edit_folder(ui, number))?;
        } else {
            option(ui, sheet, "app_menu_rename_home", move |ui| {
                rename(ui, number)
            })?;
        }
        let replace = ui.s("menu_replace");
        sheet.row(ui, Row::new(&replace).keep_open(), move |ui| {
            if locked(ui) {
                return unlock(ui);
            }
            let slot = Slot::read(ui, number);
            ui.submenu(|ui, sheet| choices(ui, sheet, number, &slot))
        })?;
        sheet.gap(ui)?;
        let name = ui.s(if folder {
            "app_menu_remove_folder"
        } else {
            "app_menu_remove_home"
        });
        sheet.row(ui, Row::new(&name).destructive(), move |ui| {
            remove(ui, number)
        })?;
        Ok(())
    })
}

fn choices<'j>(
    ui: &mut Ui<'_, 'j>,
    sheet: &mut crate::sheet::Sheet<'j>,
    number: usize,
    slot: &Slot,
) -> Result {
    let choose = "app";
    option(ui, sheet, choose, move |ui| {
        let title = ui.s(choose);
        ui.state.picker_current = Slot::read(ui, number).link.selection();
        ui.pick_app(title, move |ui, app, previous| {
            if locked(ui) {
                ui.enter(previous)?;
                return unlock(ui);
            }
            let link = Link::from_app(&app, ui.label(&app));
            save_slot(ui, number, Slot { link, folder: None })?;
            ui.enter(previous)?;
            land_on_slot(ui, number)
        })
    })?;
    option(ui, sheet, "add_website", move |ui| {
        website(ui, move |ui, link| {
            replace(ui, number, Slot { link, folder: None })
        })
    })?;
    if slot.folder.is_none() {
        option(ui, sheet, "create_folder", move |ui| {
            edit_folder(ui, number)
        })?;
    }
    Ok(())
}

fn replace(ui: &mut Ui, number: usize, value: Slot) -> Result {
    if locked(ui) {
        return unlock(ui);
    }
    save_slot(ui, number, value)?;
    ui.go(Page::Home)?;
    land_on_slot(ui, number)
}

/// An edit builds Home again, which sends a keyboard or a screen reader back
/// to the clock. Continue at this view as soon as it has a place.
pub(super) fn land_on(ui: &mut Ui, view: &Obj) -> Result {
    let target = ui.env.new_global_ref(view)?;
    let pending = Cell::new(true);
    ui.on_layout(view, move |ui| {
        if !pending.replace(false) {
            return Ok(());
        }
        let target = target.clone();
        ui.after(0, move |ui| {
            const ACTION_ACCESSIBILITY_FOCUS: i32 = 0x40;
            // Android ignores both for someone who just touches the screen.
            ui.env.call_method(&target, "requestFocus", "()Z", &[])?;
            ui.env.call_method(
                &target,
                "performAccessibilityAction",
                "(ILandroid/os/Bundle;)Z",
                &[ACTION_ACCESSIBILITY_FOCUS.into(), (&Obj::null()).into()],
            )?;
            Ok(())
        })
    })
}

fn land_on_slot(ui: &mut Ui, number: usize) -> Result {
    let row = ui.find(super::FIRST_SLOT + number as i32 - 1)?;
    if row.is_null() {
        return Ok(());
    }
    land_on(ui, &row)
}

fn save_slot(ui: &mut Ui, number: usize, value: Slot) -> Result {
    if (1..=slots::count(ui)).contains(&number) {
        value.save(ui, number)?;
        ui.state.home.undo = None;
    }
    Ok(())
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

/// Undo goes away by itself, but not while a screen reader rests on it. All
/// apps would take its place there, and a late double tap would open that.
pub(super) fn expire_undo(ui: &mut Ui, number: usize, strip: &Obj) -> Result {
    let strip = ui.env.new_global_ref(strip)?;
    ui.after(6000, move |ui| {
        let undo = ui.state.home.undo.as_ref();
        if undo.is_none_or(|(id, _)| *id != number) {
            return Ok(());
        }
        let reading = ui
            .env
            .call_method(&strip, "isAccessibilityFocused", "()Z", &[])?
            .z()?;
        if reading {
            return expire_undo(ui, number, strip.as_obj());
        }
        ui.state.home.undo = None;
        if ui.state.dialogs.is_empty() {
            return ui.refresh();
        }
        ui.state.refresh_pending = true;
        Ok(())
    })
}

pub(super) fn undo(ui: &mut Ui, number: usize) -> Result {
    if let Some((id, before)) = ui.state.home.undo.take()
        && id == number
        && !locked(ui)
        && number <= slots::count(ui)
        && Slot::read(ui, id) == Slot::default()
    {
        before.save(ui, id)?;
        ui.refresh()?;
        return land_on_slot(ui, id);
    }
    ui.refresh()
}

fn rename(ui: &mut Ui, number: usize) -> Result {
    let slot = Slot::read(ui, number);
    if !slot.occupied() {
        // Its app was uninstalled while the menu was open.
        return ui.refresh();
    }
    ui.sheet(|ui, sheet| {
        let title = ui.s("app_menu_rename_home");
        sheet.title(ui, &title)?;
        const RENAME_HOME: i32 = 1017;
        let edit = ui.rename_field(RENAME_HOME, &slot.link.name)?;
        let name = Rc::new(RefCell::new(slot.link.name.clone()));
        let change = name.clone();
        ui.on_change(&edit, move |_, text| {
            *change.borrow_mut() = text;
            Ok(())
        })?;
        let commit = move |ui: &mut Ui| {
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
        };
        ui.on_edit(&edit, commit.clone())?;
        sheet.field(ui, &edit)?;
        let save = ui.s("save");
        sheet.row(ui, Row::new(&save).primary().keep_open(), commit)?;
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
            sheet.field(ui, &edit)?;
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
        sheet.field(ui, &name)?;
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

/// A member can be hidden, uninstalled or in a paused work profile. It still
/// takes a place in the folder, so it needs a ticked row that can be cleared.
fn add_members(
    entries: &mut Vec<(String, String)>,
    choices: &mut HashMap<String, Link>,
    members: Vec<Link>,
) -> Vec<String> {
    let mut selected = Vec::new();
    for link in members {
        let id = app_key(&link);
        let name = link.name.clone();
        if choices.insert(id.clone(), link).is_none() {
            entries.push((id.clone(), name));
        }
        selected.push(id);
    }
    selected
}

/// Preserve labels, hidden apps and temporarily unavailable work-profile apps
/// when re-opening an existing folder. Only offer currently visible apps to add.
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
    let selected = add_members(&mut entries, &mut choices, apps);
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

    #[test]
    fn every_folder_member_has_a_row_even_when_its_app_is_gone() {
        let link = |name: &str, package: &str| Link {
            name: name.into(),
            package: package.into(),
            ..Link::default()
        };
        let installed = link("Mail", "mail");
        let mut entries = vec![(app_key(&installed), installed.name.clone())];
        let mut choices = HashMap::from([(app_key(&installed), installed)]);
        let (renamed, gone) = (link("Post", "mail"), link("Old game", "game"));
        let members = vec![renamed.clone(), gone.clone()];
        let selected = add_members(&mut entries, &mut choices, members);
        assert_eq!(selected, [app_key(&renamed), app_key(&gone)]);
        assert_eq!(
            entries,
            [
                (app_key(&renamed), "Mail".to_owned()),
                (app_key(&gone), "Old game".to_owned())
            ]
        );
        assert_eq!(choices[&app_key(&renamed)], renamed);
    }
}
