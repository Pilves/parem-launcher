//! Launcher, Hidden apps and app selection share one search field and row
//! binder. A picker never runs an omnibox command or records a launch.
mod history;
mod index;
mod input;
mod keyboard;
mod menu;
mod private;
mod providers;
mod results;
mod views;

pub(crate) use history::{clear_history, record_launch};
pub(crate) use index::{Index, SearchCache, Term};
pub(crate) use menu::{activity_result, show_info};
pub(crate) use providers::{ShortcutCache, contact_search, permission_result};
pub(crate) use results::implicit_allowed;

use crate::{
    App, Obj, Page, Result, Ui,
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
    private_sheet: Option<(i32, usize)>,
    pull: input::Pull,
    restore_ime: bool,
    open: i32,
    guidance: bool,
    mode: Mode,
    contact_typed: bool,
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
    usage: Option<crate::calm::usage::SharedUsage>,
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
        let query = if self.private_sheet.is_some() || self.reveal_space {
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

    // A Home key is a real edit. Apply it before constructing the field and
    // projecting the list, while restoration always starts with launch disarmed.
    fn opened(open: i32, fresh: bool, key: Option<char>) -> Self {
        let mut drawer = Self::from_search(open, "", fresh);
        if let Some(key) = key {
            drawer.replace_query(key.to_string(), true);
        }
        drawer
    }

    fn replace_query(&mut self, text: String, launch: bool) -> bool {
        if text == self.query {
            return false;
        }
        // The unlocked Private Space header says "lock" on the unfiltered
        // list and "open" during a search. Other unchanged rows need no rebind.
        self.dirty |= self.query.trim().is_empty() != text.trim().is_empty()
            && self
                .rows
                .iter()
                .any(|r| matches!(r, Row::Space { locked: false, .. }));
        self.query = text;
        self.edit = self.edit.wrapping_add(1);
        self.pending_submit = false;
        self.auto_launch = launch && !self.query.trim().is_empty();
        if self.auto_launch {
            self.reveal_space = false;
        }
        true
    }

    fn should_dismiss_private_sheet(&self, depth: usize) -> bool {
        self.private_sheet.is_some_and(|(user, sheet)| {
            sheet == depth
                && !self
                    .apps
                    .iter()
                    .any(|row| row.app.private && row.app.user == user)
        })
    }

    fn cancel_submission(&mut self) {
        // The edit ticket also invalidates a singleton posted before the interruption.
        self.edit = self.edit.wrapping_add(1);
        self.auto_launch = false;
        self.pending_submit = false;
    }

    fn take_auto_launch(&mut self, ready: bool, loading: bool) -> bool {
        if !ready && loading {
            return false;
        }
        // A failed profile read also consumes the edit. An unrelated later
        // package update must never launch a result on its behalf. A contact
        // whose name the user may be typing leaves the choice open.
        std::mem::take(&mut self.auto_launch)
            && ready
            && !(self.contact_typed && matches!(self.mode, Mode::Contact(_)))
    }
}

pub(super) fn restore_search(ui: &mut Ui, open: i32, query: &str) {
    ui.state.drawer =
        State::from_search(open, query, ui.boolean("HOME_GUIDANCE_NEW_INSTALL", false));
}

pub(crate) fn reset(ui: &mut Ui, key: Option<char>) -> Result {
    let mut drawer = if ui.state.page == Page::Drawer {
        let open = ui.int("SEARCH_HINT_OPENS", 0).max(0);
        if open < 20 {
            ui.set_int("SEARCH_HINT_OPENS", open + 1)?;
        }
        State::opened(open, ui.boolean("HOME_GUIDANCE_NEW_INSTALL", false), key)
    } else {
        State::default()
    };
    drawer.generation = ui.state.drawer.generation.wrapping_add(1);
    ui.state.drawer = drawer;
    Ok(())
}

/// Use one AppOps decision for the rows and usage ordering. A new screen may
/// have a different locale, which the settings search follows.
fn usage_access(ui: &mut Ui, new_screen: bool) -> Result<bool> {
    if ui.state.page == Page::Drawer && new_screen {
        ui.state.drawer.settings = Settings::cached(ui)?;
    }
    Ok(ui.usage_granted())
}

pub(crate) fn render(ui: &mut Ui) -> Result {
    ui.state.drawer.align = ui.int("APP_LABEL_ALIGNMENT", 0x800003);
    ui.state.drawer.show_icons = ui.boolean("SHOW_ICONS", false);
    ui.state.drawer.header = None;
    views::build(ui)?;
    let usage = usage_access(ui, true)?;
    if ui.state.page == Page::Drawer {
        ui.state.drawer.recent = history::read(ui)?;
        ui.state.drawer.rates = Rates::default();
    }
    ui.state.drawer.people = People::default();
    ui.state.drawer.contacts_started = false;
    ui.screen(|ui| rebuild(ui, usage))?;
    results::load_usage(ui)
}

// Remember a visible keyboard separately from the field's focus. Scrolling
// and Back both dismiss the IME without blurring the editor.
pub(crate) fn pause(ui: &mut Ui) {
    // A worker can finish after the user has left and returned to the same
    // drawer. Preserve the query, but never submit the old edit on return.
    ui.state.drawer.cancel_submission();
    if ui.state.drawer.shortcuts.cancel_loading() {
        ui.state.drawer.shortcuts_stale = true;
    }
    ui.state.drawer.restore_ime = ui.state.page == Page::Drawer
        && ui.state.dialogs.is_empty()
        && ui.boolean("AUTO_SHOW_KEYBOARD", true)
        && input::keyboard_visible(ui).unwrap_or_else(|_| {
            let _ = ui.env.exception_clear();
            false
        });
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
    if std::mem::take(&mut ui.state.drawer.restore_ime)
        && ui.state.page == Page::Drawer
        && ui.state.dialogs.is_empty()
    {
        let field = ui.find(FIELD)?;
        if !field.is_null() && ui.env.call_method(&field, "isFocused", "()Z", &[])?.z()? {
            ui.focus(&field, true)?;
        }
    }
    prepare_icons(ui)?;
    let usage = usage_access(ui, false)?;
    let contacts = ui.state.page == Page::Drawer && providers::active(ui)?;
    if usage != ui.state.drawer.usage_allowed || contacts != ui.state.drawer.contacts_started {
        ui.state.drawer.cancel_submission();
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

fn prepare_icons(ui: &mut Ui) -> Result {
    if ui.state.resumed && ui.state.drawer.show_icons && !ui.state.icons.is_current() {
        ui.prepare_icons()?;
    }
    Ok(())
}

/// The private app menu and its mindful pause both name the app.
/// Bind the marker to the displayed sheet, independently of any public copy.
pub(crate) fn mark_private_sheet(ui: &mut Ui, user: i32) -> Result {
    ui.state.drawer.private_sheet = Some((user, ui.state.dialogs.len()));
    ui.after_dismiss(|ui| {
        ui.state.drawer.private_sheet = None;
        Ok(())
    })
}

fn rebuild(ui: &mut Ui, usage: bool) -> Result {
    prepare_icons(ui)?;
    ui.state.drawer.generation = ui.state.drawer.generation.wrapping_add(1);
    ui.state.drawer.shortcuts = Shortcuts::default();
    ui.state.drawer.dirty = true;
    ui.state.drawer.hidden_generation = None;
    results::snapshot(ui, usage)?;
    views::show_selection(ui)?;
    if ui
        .state
        .drawer
        .should_dismiss_private_sheet(ui.state.dialogs.len())
    {
        // Remove the private label together with the underlying rows. Cancelling
        // a mindful pause can already have returned the user to Home.
        ui.dismiss()?;
        if ui.state.page != Page::Drawer {
            return Ok(());
        }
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

// Activity.onKeyDown only receives keys Android did not dispatch to a
// child. Before the new drawer's first layout, the editor can be focused
// but still have no bounds. Deliver those queued edits to the real field.
pub(crate) fn opening_key(ui: &mut Ui, key: i32, event: &Obj) -> Result<bool> {
    const SPACE: i32 = 62;
    const ENTER: i32 = 66;
    const DEL: i32 = 67;
    const NUMPAD_ENTER: i32 = 160;
    if !ui.state.resumed {
        return Ok(false);
    }
    let enter = matches!(key, ENTER | NUMPAD_ENTER);
    let editing = enter
        || matches!(key, DEL | SPACE)
        || ui
            .env
            .call_method(event, "isPrintingKey", "()Z", &[])?
            .z()?;
    if !editing {
        return Ok(false);
    }
    let field = ui.find(FIELD)?;
    if field.is_null()
        || ui.env.call_method(&field, "isLaidOut", "()Z", &[])?.z()?
        || !ui.env.call_method(&field, "isFocused", "()Z", &[])?.z()?
    {
        return Ok(false);
    }
    if enter {
        // A nested editor action cannot re-enter this Activity's Rust state.
        // Each earlier queued edit has already published the field's text.
        let repeats = ui
            .env
            .call_method(event, "getRepeatCount", "()I", &[])?
            .i()?;
        if repeats == 0 {
            submit(ui, false)?;
        }
        return Ok(true);
    }
    let consumed = ui
        .env
        .call_method(
            &field,
            "dispatchKeyEvent",
            "(Landroid/view/KeyEvent;)Z",
            &[event.into()],
        )?
        .z()?;
    if !consumed {
        return Ok(false);
    }
    // TextWatcher cannot re-enter this Activity's Rust state while a
    // callback is running. Publish the filtered text once, as set_query does.
    let text = editor_text(ui, &field)?;
    change(ui, text, true)?;
    Ok(true)
}

fn editor_text(ui: &mut Ui, edit: &Obj) -> Result<String> {
    let actual = ui
        .env
        .call_method(edit, "getText", "()Landroid/text/Editable;", &[])?
        .l()?;
    ui.str(&actual)
}

fn set_query(ui: &mut Ui, text: &str, launch: bool) -> Result {
    let edit = ui.find(FIELD)?;
    if edit.is_null() {
        return Ok(());
    }
    ui.set_text(&edit, text)?;
    // The LengthFilter may shorten imported history at a surrogate boundary.
    let actual = editor_text(ui, &edit)?;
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
    if !drawer.replace_query(text, launch) {
        return Ok(());
    }
    let scroll_to_start = !drawer.reveal_space;
    // A match may already be waiting for a usage check or an activity retry.
    // Those callbacks outlive this screen and check the launch epoch.
    ui.cancel_launch();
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
                Mode::Apps | Mode::Setting(_) | Mode::Contact(_) | Mode::Search | Mode::Duck
            )
        {
            if !ui.state.apps_ready && !local_submission(ui.state.page, &ui.state.drawer) {
                let message = ui.s("hidden_apps_check_failed");
                return ui.toast(&message);
            }
            return submit(ui, false);
        }
    }
    if ui
        .state
        .drawer
        .take_auto_launch(ui.state.apps_ready, ui.state.loading_apps)
        && let Some(index) = result.automatic
    {
        input::post_launch(ui, index)?;
    }
    Ok(())
}

/// Enter can use a displayed local result even when a different profile
/// failed. An implicit web search always needs the complete hidden-app list.
fn local_submission(page: Page, drawer: &State) -> bool {
    match drawer.mode {
        Mode::Setting(_) | Mode::Contact(_) => true,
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

/// Enter alone lets a matching app win over a setting or a contact. A tap on
/// the line above the list is explicit.
fn opens_row(mode: &Mode, tip: bool, listed: bool) -> bool {
    match mode {
        Mode::Apps => true,
        Mode::Setting(_) | Mode::Contact(_) => !tip && listed,
        _ => false,
    }
}

// A new submission or row action also supersedes any launch already in flight.
fn begin_action(ui: &mut Ui) {
    ui.cancel_launch();
    ui.state.drawer.cancel_submission();
}

fn submit(ui: &mut Ui, tip: bool) -> Result {
    let text = ui.state.drawer.query.clone();
    if text.trim().is_empty() {
        return Ok(());
    }
    let mode = ui.state.drawer.mode.clone();
    begin_action(ui);
    if tip && matches!(mode, Mode::Setting(_)) {
        return mode.run(ui, &text);
    }
    let first = ui.state.drawer.rows.first().cloned();
    // Wait for any in-flight app enumeration before choosing a row. A
    // leading space is an explicit web command, independent of the list.
    if !ui.state.apps_ready
        && (ui.state.loading_apps || !local_submission(ui.state.page, &ui.state.drawer))
        && (matches!(
            mode,
            Mode::Apps | Mode::Duck | Mode::Search | Mode::Setting(_)
        ) || (!tip && matches!(mode, Mode::Contact(_))))
    {
        ui.state.drawer.pending_submit = true;
        if ui.state.loading_apps {
            return Ok(());
        }
        let message = ui.s("checking_hidden_apps");
        ui.toast(&message)?;
        return ui.reload_apps();
    }
    if opens_row(&mode, tip, first.is_some()) {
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
    begin_action(ui);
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
    if long && ui.state.page == Page::Picker {
        return Ok(());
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
    fn opening_from_a_home_key_is_one_edit_and_restoring_it_cannot_launch() {
        let mut blank = State::opened(3, true, None);
        assert_eq!(blank.saved_search(), (3, ""));
        assert!(!blank.take_auto_launch(true, false));
        for key in ['a', '5', 'Ä', '𐐀'] {
            let mut field = State::opened(3, true, Some(key));
            let query = key.to_string();
            assert_eq!(field.saved_search(), (3, query.as_str()));
            assert_eq!(field.guidance, blank.guidance);
            assert_eq!(field.edit, 1);
            assert!(!field.replace_query(query.clone(), true));
            assert!(!field.take_auto_launch(false, true));
            assert!(field.take_auto_launch(true, false));
            assert!(!field.take_auto_launch(true, false));
            let mut restored = State::from_search(3, &query, true);
            assert_eq!(restored.saved_search(), field.saved_search());
            assert!(!restored.take_auto_launch(true, false));
        }
    }

    #[test]
    fn a_new_edit_clear_or_failed_lookup_cancels_the_home_key_launch() {
        let mut field = State::opened(4, false, Some('c'));
        let first = field.edit;
        assert!(field.take_auto_launch(true, false));
        field.pending_submit = true;
        assert!(field.replace_query("ca".into(), true));
        assert_ne!(field.edit, first);
        assert!(!field.pending_submit);
        assert!(!field.take_auto_launch(false, true));
        assert!(field.replace_query(String::new(), false));
        assert!(!field.take_auto_launch(true, false));

        let mut failed = State::opened(4, false, Some('c'));
        assert!(!failed.take_auto_launch(false, false));
        assert!(!failed.take_auto_launch(true, false));
    }

    #[test]
    fn pending_enter_survives_unchanged_text_but_never_a_clear_and_retype() {
        let mut drawer = State::from_search(2, "Clock", false);
        drawer.pending_submit = true;
        let edit = drawer.edit;
        assert!(!drawer.replace_query("Clock".into(), true));
        assert!(drawer.pending_submit);
        assert_eq!(drawer.edit, edit);
        assert!(!drawer.auto_launch);
        assert!(drawer.replace_query(String::new(), false));
        assert!(!drawer.pending_submit);
        assert!(drawer.replace_query("Clock".into(), true));
        assert_ne!(drawer.edit, edit);
        assert!(!drawer.pending_submit);
    }

    #[test]
    fn interruption_disarms_waiting_enter_and_posted_singleton_without_losing_text() {
        let mut drawer = State::opened(2, false, Some('c'));
        assert!(!drawer.take_auto_launch(false, true));
        drawer.cancel_submission();
        assert!(!drawer.take_auto_launch(true, false));

        drawer.replace_query("Clock".into(), true);
        let posted = drawer.edit;
        assert!(drawer.take_auto_launch(true, false));
        drawer.cancel_submission();
        assert_ne!(posted, drawer.edit);

        drawer.pending_submit = true;
        drawer.cancel_submission();
        assert!(!drawer.pending_submit);
        assert_eq!(drawer.saved_search(), (2, "Clock"));
        assert!(!drawer.replace_query("Clock".into(), true));
        assert!(!drawer.take_auto_launch(true, false));
        assert!(drawer.replace_query("Cloc".into(), true));
        assert!(drawer.take_auto_launch(true, false));
    }

    #[test]
    fn partial_list_permits_explicit_local_results_only() {
        let mut drawer = State::default();
        assert!(!local_submission(Page::Drawer, &drawer));
        for mode in [Mode::Setting("font"), Mode::Contact("123".into())] {
            drawer.mode = mode;
            assert!(local_submission(Page::Drawer, &drawer));
        }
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
    fn enter_opens_a_listed_app_before_a_contact_or_a_setting() {
        for mode in [Mode::Contact("123".into()), Mode::Setting("font")] {
            assert!(opens_row(&mode, false, true));
            assert!(!opens_row(&mode, false, false));
            assert!(!opens_row(&mode, true, true));
        }
        assert!(opens_row(&Mode::Apps, true, true));
        assert!(!opens_row(&Mode::Dial("123".into()), false, true));
    }

    #[test]
    fn a_matching_contact_holds_back_the_only_app_for_that_edit() {
        let mut drawer = State::opened(3, false, Some('z'));
        drawer.mode = Mode::Contact("123".into());
        drawer.contact_typed = true;
        assert!(!drawer.take_auto_launch(true, false));
        drawer.mode = Mode::Apps;
        assert!(!drawer.take_auto_launch(true, false));
        assert!(drawer.replace_query("zo".into(), true));
        assert!(drawer.take_auto_launch(true, false));
        // The letters are only somewhere inside the contact's name.
        drawer.mode = Mode::Contact("123".into());
        drawer.contact_typed = false;
        assert!(drawer.replace_query("zon".into(), true));
        assert!(drawer.take_auto_launch(true, false));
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
    fn only_a_marked_sheet_losing_its_private_profile_closes() {
        let row = |user, private| Item {
            app: App {
                package: "same.package".into(),
                user,
                private,
                ..App::default()
            },
            title: "Clock".into(),
            recent_install: false,
            detail: None,
            weight: 0,
            opens: 0,
        };
        let mut state = State {
            apps: vec![row(0, false), row(10, false), row(12, true)],
            ..State::default()
        };
        state.private_sheet = Some((12, 1));
        assert!(!state.should_dismiss_private_sheet(1));
        state.apps.pop();
        assert!(!state.should_dismiss_private_sheet(2));
        assert!(state.should_dismiss_private_sheet(1));
        state.private_sheet = None;
        assert!(!state.should_dismiss_private_sheet(1));
    }

    #[test]
    fn restoring_a_query_cannot_replay_a_launch_or_reveal_private_results() {
        let mut state = State::from_search(3, "Clock", true);
        assert_eq!(state.saved_search(), (3, "Clock"));
        assert!(!state.pending_submit && !state.auto_launch && !state.reveal_space);
        state.private_sheet = Some((12, 1));
        assert_eq!(state.saved_search(), (3, ""));
        state.private_sheet = None;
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
