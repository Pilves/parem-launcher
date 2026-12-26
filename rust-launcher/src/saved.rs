//! Only restore the page and its content after Android reclaims the process.
//! The system owns this instance state. Never write a search to preferences,
//! persist a private result, or replay a picker, permission dialog or launch.
use crate::{Obj, Page, Result, Ui, apps, drawer, onboarding, settings, widgets};

const PAGE: &str = "com.parem.launcher.page";
const OFFSET: &str = "com.parem.launcher.offset";
const QUERY: &str = "com.parem.launcher.query";
const DRAWER: i32 = 1;
const LEVEL: &str = "com.parem.launcher.settings_level";
const START: &str = "com.parem.launcher.settings_start";
const OPEN: &str = "com.parem.launcher.drawer_open";
const SETTINGS: i32 = 2;
const SETTINGS_FROM_DRAWER: i32 = 3;
const WIDGETS: i32 = 4;

// A large paste must not exhaust the activity's Binder transaction budget.
fn safe_query(query: &str) -> &str {
    if query.len() > 4096 { "" } else { query }
}

pub(super) fn put_int(ui: &mut Ui, bundle: &Obj, key: &str, value: i32) -> Result {
    let name = ui.js(key)?;
    ui.env
        .call_method(
            bundle,
            "putInt",
            "(Ljava/lang/String;I)V",
            &[(&name).into(), value.into()],
        )?
        .v()
}

pub(super) fn get_int(ui: &mut Ui, bundle: &Obj, key: &str) -> Result<i32> {
    let name = ui.js(key)?;
    ui.env
        .call_method(bundle, "getInt", "(Ljava/lang/String;)I", &[(&name).into()])?
        .i()
}

fn save_query(ui: &mut Ui, bundle: &Obj, query: &str) -> Result {
    let text = ui.env.new_string(safe_query(query))?;
    let key = ui.js(QUERY)?;
    ui.env
        .call_method(
            bundle,
            "putString",
            "(Ljava/lang/String;Ljava/lang/String;)V",
            &[(&key).into(), (&text).into()],
        )?
        .v()
}
pub(super) fn save(ui: &mut Ui, bundle: &Obj) -> Result {
    match ui.state.page {
        Page::Onboarding => onboarding::save(ui, bundle),
        Page::Drawer => {
            put_int(ui, bundle, PAGE, DRAWER)?;
            let (index, query) = ui.state.drawer.saved_search();
            let query = safe_query(query).to_owned();
            save_query(ui, bundle, &query)?;
            put_int(ui, bundle, OFFSET, index)
        }
        Page::Widgets => {
            put_int(ui, bundle, PAGE, WIDGETS)?;
            let y = widgets::scroll_position(ui)?;
            put_int(ui, bundle, OFFSET, y)
        }
        Page::Settings => {
            let from_drawer = ui.state.stack.last() == Some(&Page::Drawer);
            put_int(
                ui,
                bundle,
                PAGE,
                if from_drawer {
                    SETTINGS_FROM_DRAWER
                } else {
                    SETTINGS
                },
            )?;
            put_int(ui, bundle, LEVEL, ui.state.settings.level as i32)?;
            if from_drawer {
                put_int(ui, bundle, START, ui.state.settings.start as i32)?;
                if let Some((index, query)) = ui.state.settings.return_search.clone() {
                    put_int(ui, bundle, OPEN, index)?;
                    save_query(ui, bundle, &query)?;
                }
            }
            let y = settings::scroll_position(ui)?;
            put_int(ui, bundle, OFFSET, y)
        }
        _ => Ok(()),
    }
}

fn read_query(ui: &mut Ui, bundle: &Obj) -> Result<String> {
    let name = ui.js(QUERY)?;
    let value = ui
        .env
        .call_method(
            bundle,
            "getString",
            "(Ljava/lang/String;)Ljava/lang/String;",
            &[(&name).into()],
        )?
        .l()?;
    let query = apps::java_string(ui.env, value)?;
    Ok(safe_query(&query).to_owned())
}

pub(super) fn restore(ui: &mut Ui, bundle: &Obj) -> Result {
    if bundle.is_null() || ui.state.page == Page::Onboarding {
        return Ok(());
    }
    let page = get_int(ui, bundle, PAGE)?;
    match page {
        DRAWER => {
            let index = get_int(ui, bundle, OFFSET)?.clamp(0, 20);
            let query = read_query(ui, bundle)?;
            ui.state.page = Page::Drawer;
            ui.state.stack.push(Page::Home);
            drawer::restore_search(ui, index, &query);
        }
        WIDGETS => {
            ui.state.page = Page::Widgets;
            ui.state.stack.push(Page::Home);
            ui.state.widgets.restore_scroll = Some(get_int(ui, bundle, OFFSET)?.max(0));
        }
        SETTINGS | SETTINGS_FROM_DRAWER => {
            let y = get_int(ui, bundle, OFFSET)?.max(0);
            ui.state.page = Page::Settings;
            ui.state.stack.push(Page::Home);
            if page == SETTINGS_FROM_DRAWER {
                ui.state.stack.push(Page::Drawer);
            }
            let level = get_int(ui, bundle, LEVEL)?.max(0) as usize;
            ui.state.settings.level = level;
            if page == SETTINGS_FROM_DRAWER {
                ui.state.settings.start = get_int(ui, bundle, START)?.max(0) as usize;
                let index = get_int(ui, bundle, OPEN)?.clamp(0, 20);
                ui.state.settings.return_search = Some((index, read_query(ui, bundle)?));
            }
            ui.state.settings.restore_scroll(y);
        }
        _ => {}
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn oversized_search_is_omitted_instead_of_truncated_to_a_different_command() {
        let q = "🦀".repeat(1024);
        assert_eq!(safe_query(&q), q);
        assert_eq!(safe_query(&(q + "a")), "");
        assert_eq!(safe_query("Ca"), "Ca");
    }
}
