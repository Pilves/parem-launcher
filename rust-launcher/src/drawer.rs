//! Launcher, Hidden apps and app selection share one search field and row
//! binder. A picker never runs an omnibox command or records a launch.
mod history;
mod index;
mod input;
mod menu;
mod private;
mod providers;
mod results;
mod views;

pub(crate) use history::{clear_history, record_launch};
pub(crate) use index::{Index, SearchCache, Term};
pub(crate) use menu::{activity_result, app_rows};
pub(crate) use providers::{ShortcutCache, contact_search, permission_result};
pub(crate) use results::implicit_allowed;

use crate::{
    App, Page, Result, Ui,
    omnibox::{Mode, Rates},
};
use history::Entry;
use index::Settings;
use jni::objects::JValue;
use providers::{People, Shortcuts};
use std::rc::Rc;

const MAX_QUERY: i32 = 200;
const FIELD: i32 = 2000;
const TIP: i32 = 2001;
const LIST: i32 = 2002;
const CLEAR: i32 = 2003;
const RENAME: i32 = 2004;

#[derive(Default)]
pub(crate) struct State {
    generation: u64,
    query: String,
    edit: u64,
    pending_submit: bool,
    auto_launch: bool,
    reveal_space: bool,
    private_menu: Option<i32>,
    pull: input::Pull,
    open: i32,
    guidance: bool,
    mode: Mode,
    header: Option<views::Header>,
    settings: Rc<Settings>,
    apps: Vec<Item>,
    labels: Rc<Index>,
    hidden_labels: Index,
    hidden_keys: std::collections::BTreeSet<String>,
    hidden_generation: Option<u64>,
    rows: Vec<Row>,
    recent: Vec<Entry>,
    people: People,
    contacts_started: bool,
    usage_allowed: bool,
    dirty: bool,
    shortcuts: Shortcuts,
    shortcuts_stale: bool,
    pub(crate) rates: Rates,
    usage: std::collections::BTreeMap<String, i64>,
    by_usage: bool,
    show_icons: bool,
    align: i32,
}

struct Item {
    app: App,
    title: String,
    recent_install: bool,
    detail: Option<String>,
    weight: i64,
    opens: i32,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Row {
    Recent,
    Query(String),
    App(usize),
    Space {
        user: i32,
        locked: bool,
    },
    Shortcut {
        app: usize,
        id: String,
        label: String,
    },
}

fn hidden(ui: &Ui, app: &App) -> bool {
    let hidden = ui.strings("HIDDEN_APPS");
    !app.private
        && (hidden.contains(&app.key())
            || (app.user == ui.state.user && hidden.contains(&app.package)))
}

impl State {
    pub(super) fn saved_search(&self) -> (i32, &str) {
        let query = if self.private_menu.is_some() || self.reveal_space {
            ""
        } else {
            &self.query
        };
        (self.open, query)
    }

    fn from_search(open: i32, query: &str, fresh: bool) -> Self {
        Self {
            open,
            query: query.to_owned(),
            guidance: crate::home_rules::search_hint(fresh, open, 20) == 1,
            ..Self::default()
        }
    }
}

pub(super) fn restore_search(ui: &mut Ui, open: i32, query: &str) {
    ui.state.drawer =
        State::from_search(open, query, ui.boolean("HOME_GUIDANCE_NEW_INSTALL", false));
}

pub(crate) fn reset(ui: &mut Ui) -> Result {
    let mut drawer = State {
        generation: ui.state.drawer.generation.wrapping_add(1),
        ..Default::default()
    };
    if ui.state.page == Page::Drawer {
        let open = ui.int("SEARCH_HINT_OPENS", 0).max(0);
        if open < 20 {
            ui.set_int("SEARCH_HINT_OPENS", open + 1)?;
        }
        drawer = State {
            generation: drawer.generation,
            ..State::from_search(open, "", ui.boolean("HOME_GUIDANCE_NEW_INSTALL", false))
        };
    }
    ui.state.drawer = drawer;
    Ok(())
}

/// Use one AppOps decision for the settings search, rows and usage ordering.
/// A new screen may also have a different locale.
fn usage_access(ui: &mut Ui, new_screen: bool) -> Result<bool> {
    let usage = ui.usage_granted();
    if ui.state.page == Page::Drawer && (new_screen || usage != ui.state.drawer.usage_allowed) {
        ui.state.drawer.settings = Settings::cached(ui, usage)?;
    }
    Ok(usage)
}

pub(crate) fn render(ui: &mut Ui) -> Result {
    ui.state.drawer.align = ui.int("APP_LABEL_ALIGNMENT", 0x800003);
    ui.state.drawer.show_icons = ui.boolean("SHOW_ICONS", false);
    ui.state.drawer.header = None;
    let usage = usage_access(ui, true)?;
    if ui.state.page == Page::Drawer {
        ui.state.drawer.recent = history::read(ui)?;
        ui.state.drawer.rates = Rates::load(ui);
    }
    ui.state.drawer.people = People::default();
    ui.state.drawer.contacts_started = false;
    views::build(ui)?;
    ui.screen(|ui| rebuild(ui, usage))?;
    results::load_usage(ui)
}

/// A system settings trip can change grants without changing packages.
/// The profile refresh itself is owned by the activity's app monitor.
pub(crate) fn resume(ui: &mut Ui) -> Result {
    if ui.state.default_home != Some(true) {
        ui.state.shortcuts.invalidate();
        if ui.state.page == Page::Drawer {
            ui.state.drawer.shortcuts = Shortcuts::default();
            ui.state.drawer.shortcuts_stale = true;
        }
    }
    if !matches!(ui.state.page, Page::Drawer | Page::Hidden | Page::Picker) {
        return Ok(());
    }
    prepare_icons(ui)?;
    let usage = usage_access(ui, false)?;
    let contacts = ui.state.page == Page::Drawer && providers::active(ui)?;
    if usage != ui.state.drawer.usage_allowed || contacts != ui.state.drawer.contacts_started {
        ui.state.drawer.auto_launch = false;
        ui.state.drawer.pending_submit = false;
        if !contacts {
            ui.state.drawer.people = People::default();
            ui.state.drawer.contacts_started = false;
        }
        ui.screen(|ui| rebuild(ui, usage))?;
    } else if ui.state.drawer.shortcuts_stale {
        ui.screen(|ui| {
            rerun(ui)?;
            providers::start(ui)
        })?;
    }
    results::load_usage(ui)
}

/// Chat apps update dynamic shortcuts frequently. No package enumeration,
/// icon invalidation or screen-time replay is needed for these callbacks.
pub(crate) fn shortcuts_changed(ui: &mut Ui) -> Result {
    ui.state.shortcuts.invalidate();
    if ui.state.page != Page::Drawer {
        return Ok(());
    }
    let drawer = &mut ui.state.drawer;
    // Shortcut changes cannot invalidate an app-only singleton launch.
    let revision = ui.state.shortcuts.revision;
    let at = drawer.generation;
    drawer.shortcuts = Shortcuts::default();
    drawer.shortcuts_stale = true;
    if !ui.state.resumed {
        return Ok(());
    }
    ui.screen(|ui| {
        rerun(ui)?;
        ui.after(70, move |ui| {
            if ui.state.page == Page::Drawer
                && ui.state.resumed
                && ui.state.drawer.generation == at
                && ui.state.shortcuts.revision == revision
                && ui.state.drawer.shortcuts_stale
            {
                providers::start(ui)?;
            }
            Ok(())
        })
    })
}

/// An asynchronous app/profile reload refreshes only the list. Replacing
/// the EditText here would discard IME composition and cursor position.
pub(crate) fn apps_ready(ui: &mut Ui) -> Result {
    // App enumeration lives as long as the activity. Its follow-up providers,
    // keyboard posts and query callbacks belong only to the current screen.
    if matches!(ui.state.page, Page::Drawer | Page::Hidden | Page::Picker) {
        let usage = usage_access(ui, false)?;
        ui.screen(|ui| rebuild(ui, usage))?;
    }
    Ok(())
}

/// A finished icon pack only changes how existing rows look.
pub(crate) fn icons_ready(ui: &mut Ui) -> Result {
    if ui.state.drawer.show_icons {
        let list = ui.find(LIST)?;
        if !list.is_null() {
            ui.update_adapter(&list, ui.state.drawer.rows.len() as i32)?;
        }
    }
    Ok(())
}

fn prepare_icons(ui: &mut Ui) -> Result {
    if ui.state.resumed && ui.state.drawer.show_icons && !ui.state.icons.is_current() {
        ui.prepare_icons()?;
    }
    Ok(())
}

fn rebuild(ui: &mut Ui, usage: bool) -> Result {
    prepare_icons(ui)?;
    ui.state.drawer.generation = ui.state.drawer.generation.wrapping_add(1);
    ui.state.drawer.shortcuts = Shortcuts::default();
    ui.state.drawer.dirty = true;
    ui.state.drawer.hidden_generation = None;
    results::snapshot(ui, usage)?;
    views::show_selection(ui)?;
    if let Some(user) = ui.state.drawer.private_menu
        && !ui
            .state
            .drawer
            .apps
            .iter()
            .any(|row| row.app.private && row.app.user == user)
    {
        // The menu title itself contains a private label. A profile lock
        // or pause must remove it at the same time as the underlying rows.
        ui.state.drawer.private_menu = None;
        ui.dismiss()?;
    }
    update(ui)?;
    providers::start(ui)
}

/// Completed worker results are informational. They never turn into a
/// second automatic launch or a submission of the preceding query.
pub(crate) fn rerun(ui: &mut Ui) -> Result {
    if !ui.state.drawer.query.trim().is_empty() {
        update(ui)?;
    }
    Ok(())
}

pub(crate) fn seed(ui: &mut Ui, text: &str) -> Result {
    if ui.state.page != Page::Drawer {
        ui.go(Page::Drawer)?;
    }
    set_query(ui, text, true)
}

pub(crate) fn back(ui: &mut Ui) -> Result<bool> {
    if !ui.state.drawer.query.is_empty() {
        set_query(ui, "", false)?;
        Ok(true)
    } else {
        Ok(false)
    }
}

fn set_query(ui: &mut Ui, text: &str, launch: bool) -> Result {
    let edit = ui.find(FIELD)?;
    if edit.is_null() {
        return Ok(());
    }
    ui.set_text(&edit, text)?;
    // The LengthFilter may shorten imported history at a surrogate boundary.
    let actual = ui
        .env
        .call_method(&edit, "getText", "()Landroid/text/Editable;", &[])?
        .l()?;
    let actual = ui.str(&actual)?;
    ui.env.call_method(
        &edit,
        "setSelection",
        "(I)V",
        &[JValue::Int(actual.encode_utf16().count() as i32)],
    )?;
    change(ui, actual, launch)
}

fn change(ui: &mut Ui, text: String, launch: bool) -> Result {
    let drawer = &mut ui.state.drawer;
    if text == drawer.query {
        return Ok(());
    }
    // The unlocked Private Space header says "lock" on the unfiltered
    // list and "open" during a search. Other unchanged rows need no rebind.
    drawer.dirty |= drawer.query.trim().is_empty() != text.trim().is_empty()
        && drawer
            .rows
            .iter()
            .any(|r| matches!(r, Row::Space { locked: false, .. }));
    drawer.query = text;
    drawer.edit = drawer.edit.wrapping_add(1);
    drawer.pending_submit = false;
    drawer.auto_launch = launch && !drawer.query.trim().is_empty();
    if drawer.auto_launch {
        drawer.reveal_space = false;
    }
    let scroll_to_start = !drawer.reveal_space;
    update_query(ui, scroll_to_start)
}

fn update(ui: &mut Ui) -> Result {
    update_query(ui, false)
}

fn update_query(ui: &mut Ui, scroll_to_start: bool) -> Result {
    let text = ui.state.drawer.query.clone();
    let term = Term::new(ui.env, text.trim())?;
    let result = results::filter(ui, &text, &term);
    let (tip, mode) = results::hint(ui, &text, &term, result.empty)?;
    ui.state.drawer.mode = mode;
    views::publish(ui, tip, scroll_to_start)?;
    if ui.state.drawer.pending_submit && !ui.state.loading_apps {
        ui.state.drawer.pending_submit = false;
        if ui.state.resumed
            && ui.state.dialogs.is_empty()
            && matches!(
                ui.state.drawer.mode,
                Mode::Apps | Mode::Setting(_) | Mode::Search | Mode::Duck
            )
        {
            if !ui.state.apps_ready && !local_submission(ui.state.page, &ui.state.drawer) {
                let message = ui.s("hidden_apps_check_failed");
                return ui.toast(&message);
            }
            return submit(ui, false);
        }
    }
    // A failed profile read must not leave an automatic launch armed for
    // an unrelated later package update.
    if !ui.state.loading_apps && !ui.state.apps_ready {
        ui.state.drawer.auto_launch = false;
    }
    if ui.state.drawer.auto_launch && ui.state.apps_ready {
        ui.state.drawer.auto_launch = false;
        if let Some(index) = result.automatic {
            input::post_launch(ui, index)?;
        }
    }
    Ok(())
}

/// Enter can use a displayed local result even when a different profile
/// failed. An implicit web search always needs the complete hidden-app list.
fn local_submission(page: Page, drawer: &State) -> bool {
    match drawer.mode {
        Mode::Setting(_) => true,
        // An incomplete list has no web hints yet. A bang is still a web
        // request in the normal drawer, even if an app happens to match.
        Mode::Apps if page == Page::Drawer && drawer.query.starts_with('!') => false,
        Mode::Apps => matches!(
            drawer.rows.first(),
            Some(Row::App(_) | Row::Shortcut { .. } | Row::Space { .. })
        ),
        _ => false,
    }
}

fn submit(ui: &mut Ui, tip: bool) -> Result {
    let text = ui.state.drawer.query.clone();
    if text.trim().is_empty() {
        return Ok(());
    }
    let mode = ui.state.drawer.mode.clone();
    ui.state.drawer.auto_launch = false;
    ui.state.drawer.edit = ui.state.drawer.edit.wrapping_add(1);
    // Tapping a setting is explicit. Enter alone lets a matching app win.
    if tip && matches!(mode, Mode::Setting(_)) {
        return mode.run(ui, &text);
    }
    let first = ui.state.drawer.rows.first().cloned();
    // Wait for any in-flight app enumeration before choosing a row. A
    // leading space is an explicit web command, independent of the list.
    if !ui.state.apps_ready
        && (ui.state.loading_apps || !local_submission(ui.state.page, &ui.state.drawer))
        && matches!(
            mode,
            Mode::Apps | Mode::Duck | Mode::Search | Mode::Setting(_)
        )
    {
        ui.state.drawer.pending_submit = true;
        if ui.state.loading_apps {
            return Ok(());
        }
        let message = ui.s("checking_hidden_apps");
        ui.toast(&message)?;
        return ui.reload_apps();
    }
    if matches!(mode, Mode::Apps) || (!tip && matches!(mode, Mode::Setting(_)) && first.is_some()) {
        if let Some(row) = first {
            return choose(ui, row, false);
        }
        return Ok(());
    }
    if matches!(mode, Mode::Contact(_)) && !providers::active(ui)? {
        ui.state.drawer.people = People::default();
        return rerun(ui);
    }
    if matches!(mode, Mode::Hidden) {
        if !tip {
            return Ok(());
        }
        let profile = ui.state.private_users.first().copied();
        if !ui.state.apps_ready || profile.is_some_and(|user| private::locked(ui, user)) {
            return rerun(ui);
        }
    }
    if matches!(mode, Mode::Search | Mode::Duck) && !implicit_allowed(ui, &text)? {
        let message = ui.s("hidden_apps_check_failed");
        return ui.toast(&message);
    }
    if matches!(mode, Mode::Search | Mode::Web | Mode::Duck)
        || (!tip && matches!(mode, Mode::Copy(_)))
    {
        history::record(ui, Entry::Query(text.clone()))?;
    }
    mode.run(ui, &text)
}

fn choose(ui: &mut Ui, row: Row, long: bool) -> Result {
    ui.state.drawer.edit = ui.state.drawer.edit.wrapping_add(1);
    ui.state.drawer.auto_launch = false;
    ui.state.drawer.pending_submit = false;
    let index = match &row {
        Row::Recent => return Ok(()),
        Row::Query(text) => return set_query(ui, text, true),
        Row::Space { user, .. } => return private::toggle(ui, *user),
        Row::App(index) | Row::Shortcut { app: index, .. } => *index,
    };
    let Some(item) = ui.state.drawer.apps.get(index) else {
        return Ok(());
    };
    let app = item.app.clone();
    if app.private && (ui.state.page != Page::Drawer || private::locked(ui, app.user)) {
        return apps_ready(ui);
    }
    if long || ui.state.page == Page::Hidden {
        if matches!(row, Row::App(_)) {
            return menu::show(ui, &app);
        }
        return Ok(());
    }
    if ui.state.page == Page::Picker {
        return ui.picked(app);
    }
    if let Row::Shortcut { id, .. } = row {
        ui.launch_shortcut(&app, &id)
    } else {
        ui.launch(&app)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn partial_list_permits_explicit_local_results_only() {
        let mut drawer = State::default();
        assert!(!local_submission(Page::Drawer, &drawer));
        drawer.mode = Mode::Setting("font");
        assert!(local_submission(Page::Drawer, &drawer));
        drawer.mode = Mode::Apps;
        for row in [
            Row::App(1),
            Row::Shortcut {
                app: 1,
                id: "phone".into(),
                label: "Call".into(),
            },
            Row::Space {
                user: 12,
                locked: true,
            },
        ] {
            drawer.rows = vec![row];
            assert!(local_submission(Page::Drawer, &drawer));
        }
        for mode in [Mode::Duck, Mode::Search, Mode::Hidden] {
            drawer.mode = mode;
            assert!(!local_submission(Page::Drawer, &drawer));
        }
    }

    #[test]
    fn a_bang_waits_for_hidden_labels_in_the_normal_drawer_only() {
        let drawer = State {
            query: "!news".into(),
            rows: vec![Row::App(0)],
            ..Default::default()
        };
        assert!(!local_submission(Page::Drawer, &drawer));
        assert!(local_submission(Page::Picker, &drawer));
        assert!(local_submission(Page::Hidden, &drawer));
    }

    #[test]
    fn restoring_a_query_cannot_replay_a_launch_or_reveal_private_results() {
        let mut state = State::from_search(3, "Clock", true);
        assert_eq!(state.saved_search(), (3, "Clock"));
        assert!(!state.pending_submit && !state.auto_launch && !state.reveal_space);
        state.private_menu = Some(12);
        assert_eq!(state.saved_search(), (3, ""));
        state.private_menu = None;
        state.reveal_space = true;
        assert_eq!(state.saved_search(), (3, ""));
    }

    #[test]
    fn partial_list_never_submits_a_history_query() {
        let drawer = State {
            rows: vec![Row::Query("secret".into())],
            ..Default::default()
        };
        assert!(!local_submission(Page::Drawer, &drawer));
    }
}
