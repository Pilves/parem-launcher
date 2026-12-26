use super::{Entry, Index, Item, Mode, Row, Term, history, index::Normalizer, private, providers};
use crate::{
    App, Page, Result, Ui, home_rules, now_ms,
    omnibox::{self, format_hint},
};
use std::{
    cmp::Reverse,
    collections::BTreeSet,
    ops::Bound::{Included, Unbounded},
};

/// Android ICU formatting can involve work even for a short time string.
/// Format only a visible row, and reuse it until its reading changes.
pub(super) fn detail(ui: &mut Ui, index: usize) -> Result<String> {
    let item = &ui.state.drawer.apps[index];
    if let Some(text) = &item.detail {
        return Ok(text.clone());
    }
    let opens = item.opens;
    let ms = if item.app.user == ui.state.user {
        item.weight
    } else {
        0
    };
    let text = match (ms > 0, opens > 0) {
        (true, true) => {
            let time = ui.time_spent(ms)?;
            format_hint(&ui.s("usage_time_and_opens"), &[&time, &opens.to_string()])
        }
        (true, false) => ui.time_spent(ms)?,
        (false, true) => format_hint(&ui.s("usage_opens"), &[&opens.to_string()]),
        (false, false) => String::new(),
    };
    ui.state.drawer.apps[index].detail = Some(text.clone());
    Ok(text)
}

// A history or hidden key is package|UserHandle{n}. Format the exact Android
// profile only after a package hit, never once per installed app per lookup.
fn matches_key(app: &App, key: &str) -> bool {
    key.strip_prefix(&app.package)
        .and_then(|tail| tail.strip_prefix('|'))
        .is_some_and(|profile| profile == app.user_string())
}

fn classification(app: &App, user: i32, hidden: &BTreeSet<String>) -> i32 {
    if app.package.is_empty() {
        return 4;
    }
    if app.private {
        return 1;
    }
    let mine = app.user == user;
    // Both legacy personal keys and qualified keys start with the package.
    let hide = !hidden.is_empty()
        && hidden
            .range::<str, _>((Included(app.package.as_str()), Unbounded))
            .take_while(|key| key.starts_with(&app.package))
            .any(|key| (mine && key == &app.package) || matches_key(app, key));
    (if hide { 2 } else { 0 }) | (if mine { 8 } else { 0 })
}

fn visibility(page: Page, include_hidden: bool, locked: bool) -> home_rules::Visibility {
    home_rules::Visibility {
        regular: page != Page::Hidden,
        hidden: page == Page::Hidden || (page == Page::Picker && include_hidden),
        private: page == Page::Drawer,
        locked,
    }
}

/// Keep apps, metadata and label keys in the same order. Resolve aliases only
/// for the owner's profile. The original, localized sort comes from apps.rs.
pub(super) fn snapshot(ui: &mut Ui, access: bool) -> Result {
    let page = ui.state.page;
    let hidden = ui.strings("HIDDEN_APPS");
    let user = ui.state.user;
    let profiles = ui.state.private_users.clone();
    let unlocked: Vec<_> = profiles
        .into_iter()
        .filter(|&id| page == Page::Drawer && !private::locked(ui, id))
        .collect();
    let mut flags: Vec<_> = ui
        .state
        .apps
        .iter()
        .map(|app| {
            if app.package == ui.state.package || (app.private && !unlocked.contains(&app.user)) {
                4
            } else {
                classification(app, user, &hidden)
            }
        })
        .collect();
    let mut hidden_labels = Index::default();
    if page == Page::Drawer && !hidden.is_empty() {
        let mut nfd = Normalizer::default();
        for (i, &flag) in flags.iter().enumerate() {
            if flag & 2 != 0 {
                let name = ui.label(&ui.state.apps[i]);
                hidden_labels.push_with(ui.env, &mut nfd, &name)?;
            }
        }
    }
    let installed: Vec<_> = ui.state.apps.iter().map(|app| app.installed).collect();
    let visibility = visibility(page, ui.state.picker_include_hidden, unlocked.is_empty());
    home_rules::app_rows(&mut flags, &installed, visibility, now_ms(), 3_600_000);
    let opens = ui.open_counts()?;
    ui.state.drawer.usage_allowed = access;
    ui.state.drawer.by_usage = access && ui.boolean("APP_DRAWER_SORT_BY_USAGE", false);
    let cached = access.then(|| crate::calm::usage::last_reading(ui));
    let mut apps = Vec::with_capacity(flags.len());

    for (i, &flag) in flags.iter().enumerate() {
        if flag == 0 {
            continue;
        }
        let app = ui.state.apps[i].clone();
        let title = if flag & 2 == 0 {
            app.label.clone()
        } else {
            ui.label(&app)
        };
        let open = opens.get(&app.package).copied().unwrap_or_default();
        let ms = cached
            .as_ref()
            .and_then(|usage| usage.get(&app.package))
            .copied()
            .unwrap_or_default();
        apps.push(Item {
            app,
            title,
            detail: None,
            recent_install: flag & 4 != 0,
            weight: ms,
            opens: open,
        });
    }
    ui.state.drawer.usage = cached;
    ui.state.drawer.labels = ui.state.drawer_search.labels(
        ui.env,
        &apps,
        user,
        page == Page::Drawer && ui.state.apps_ready && ui.state.monitor.is_some(),
    )?;
    ui.state.drawer.hidden_labels = hidden_labels;
    ui.state.drawer.hidden_keys = hidden;
    ui.state.drawer.hidden_generation = ui.state.apps_ready.then_some(ui.state.app_generation);
    ui.state.drawer.apps = apps;
    Ok(())
}

/// Usage can arrive after the labels and shortcuts. Update only the numbers
/// and displayed order, keeping the parent indices and search keys valid.
pub(super) fn load_usage(ui: &mut Ui) -> Result {
    // Opening or resuming just checked AppOps. Recheck on delivery before
    // exposing any data and share Home's minute/day cache.
    ui.refresh_usage_if_granted(ui.state.drawer.usage_allowed, |ui| {
        if !matches!(ui.state.page, Page::Drawer | Page::Hidden | Page::Picker) {
            return Ok(());
        }
        if !ui.usage_granted() {
            if ui.state.drawer.usage_allowed {
                super::apps_ready(ui)?;
            }
            return Ok(());
        }
        let usage = crate::calm::usage::last_reading(ui);
        if ui.state.drawer.usage.as_ref() == Some(&usage) {
            return Ok(());
        }
        for item in &mut ui.state.drawer.apps {
            let weight = usage.get(&item.app.package).copied().unwrap_or_default();
            if weight != item.weight {
                item.weight = weight;
                item.detail = None;
            }
        }
        ui.state.drawer.dirty = true;
        ui.state.drawer.usage = Some(usage);
        super::update(ui)
    })
}

pub(super) struct Filter {
    pub empty: bool,
    pub automatic: Option<usize>,
}

fn recent(entries: &[Entry], apps: &[Item]) -> Vec<Row> {
    let mut rows = Vec::new();
    for entry in entries {
        let row = match entry {
            Entry::App(key) => {
                // One package can have several icons. Entries saved before
                // 7.2.0 do not name one, and an update can rename it.
                let (key, activity) = history::split(key);
                let find = |exact: bool| {
                    apps.iter().rposition(|item| {
                        !item.app.private
                            && matches_key(&item.app, key)
                            && (!exact || item.app.activity == activity)
                    })
                };
                let Some(i) = find(true).or_else(|| find(false)) else {
                    continue;
                };
                Row::App(i)
            }
            Entry::Query(text) => Row::Query(text.clone()),
        };
        // The same app can be saved in the old and the new form.
        if rows.contains(&row) {
            continue;
        }
        if rows.is_empty() {
            rows.push(Row::Recent);
        }
        rows.push(row);
    }
    rows
}

pub(super) fn filter(ui: &mut Ui, text: &str, term: &Term) -> Filter {
    let launch = ui.state.page == Page::Drawer;
    let header = private::header(ui, text);
    project(&mut ui.state.drawer, text, term, launch, header)
}

fn project(
    drawer: &mut super::State,
    text: &str,
    term: &Term,
    launch: bool,
    header: Option<Row>,
) -> Filter {
    let blank = text.trim().is_empty();
    let hits = (!blank).then(|| drawer.labels.ranks(term));
    let mut apps: Vec<_> = match &hits {
        None => (0..drawer.apps.len()).collect(),
        Some(hits) => hits
            .iter()
            .enumerate()
            .filter_map(|(i, &rank)| (rank >= 0).then_some(i))
            .collect(),
    };
    if drawer.by_usage && apps.len() > 1 {
        // Stable in-place ordering keeps localized ties, without separate
        // weight, permutation and reordered-index vectors.
        let use_opens = drawer.usage.as_ref().is_none_or(|usage| usage.is_empty());
        apps.sort_by_key(|&i| {
            let row = &drawer.apps[i];
            Reverse(if use_opens {
                i64::from(row.opens)
            } else {
                row.weight
            })
        });
    }
    if let Some(hits) = &hits {
        // Enter opens the first row, so a name that starts with the text
        // comes before one that only contains it. Ties keep their order.
        apps.sort_by_key(|&i| hits[i]);
    }
    let automatic = match (apps.as_slice(), hits) {
        ([i], Some(hits))
            if launch
                && header.is_none()
                && omnibox::may_launch(text)
                && match hits[*i] {
                    0 | 1 => true,
                    2 => !drawer.settings.protects(term),
                    // Letters inside a name are more likely the start of
                    // something else, such as a setting or a web search.
                    _ => false,
                } =>
        {
            Some(*i)
        }
        _ => None,
    };
    let mut rows = if launch && blank {
        recent(&drawer.recent, &drawer.apps)
    } else {
        Vec::new()
    };
    if header.is_none() && !apps.iter().any(|&i| drawer.apps[i].app.private) {
        rows.extend(apps.into_iter().map(Row::App));
    } else {
        let kinds: Vec<_> = apps
            .iter()
            .map(|&i| i32::from(drawer.apps[i].app.private))
            .collect();
        for pos in home_rules::drawer_order(&kinds, header.is_some(), false, !blank) {
            if pos < 0 {
                if let Some(header) = &header {
                    rows.push(header.clone());
                }
            } else {
                rows.push(Row::App(apps[pos as usize]));
            }
        }
    }
    if launch && !blank {
        for shortcut in drawer.shortcuts.matches(term) {
            rows.push(Row::Shortcut {
                app: shortcut.app,
                id: shortcut.id,
                label: shortcut.label,
            });
        }
    }
    let empty = rows.is_empty();
    drawer.dirty |= drawer.rows != rows;
    drawer.rows = rows;
    Filter { empty, automatic }
}

fn protects_hidden(labels: &Index, term: &Term) -> bool {
    labels.ranks(term).iter().any(|&r| r >= 0)
}

fn current_search(mode: &Mode, query: &str, submitted: &str) -> bool {
    !submitted.trim().is_empty()
        && match mode {
            Mode::Search => query.trim() == submitted.trim(),
            Mode::Duck => query == submitted,
            _ => false,
        }
}

/// The web handler can be behind a focus or usage prompt. A search hint is
/// informational only. Revalidate it immediately before handing text to an
/// external app, including after any delay in the launch gate.
pub(crate) fn implicit_allowed(ui: &mut Ui, text: &str) -> Result<bool> {
    let drawer = &ui.state.drawer;
    if ui.state.page != Page::Drawer
        || !ui.state.resumed
        || !ui.state.apps_ready
        || drawer.hidden_generation != Some(ui.state.app_generation)
        || !current_search(&drawer.mode, &drawer.query, text)
        || drawer.hidden_keys != ui.strings("HIDDEN_APPS")
    {
        return Ok(false);
    }
    let query = Term::new(ui.env, text.trim())?;
    Ok(!protects_hidden(&drawer.hidden_labels, &query))
}

/// The package of the first row, which is the one Enter opens.
fn first_package(drawer: &super::State) -> Option<&str> {
    match drawer.rows.first()? {
        Row::App(app) | Row::Shortcut { app, .. } => {
            Some(drawer.apps.get(*app)?.app.package.as_str())
        }
        _ => None,
    }
}

/// Three digits can be an emergency number. An app with the same digits in
/// its name wins Enter only if Focus lets it open.
fn offers_call(
    digits: &str,
    first: Option<&str>,
    allowed: impl FnOnce(&str) -> Result<bool>,
) -> Result<bool> {
    if !omnibox::short_number(digits) {
        return Ok(false);
    }
    match first {
        Some(package) => Ok(!allowed(package)?),
        None => Ok(true),
    }
}

pub(super) fn hint(ui: &mut Ui, text: &str, term: &Term, empty: bool) -> Result<(String, Mode)> {
    let trimmed = text.trim();
    if ui.state.page != Page::Drawer {
        return Ok((
            if empty && ui.state.apps_ready {
                ui.s("no_apps_found")
            } else {
                String::new()
            },
            Mode::Apps,
        ));
    }
    if trimmed.is_empty() {
        return Ok((
            if ui.state.drawer.guidance {
                ui.s("drawer_guidance")
            } else {
                String::new()
            },
            Mode::Apps,
        ));
    }
    // Contacts and settings use the omnibox's normalized digits. App rows
    // and the hidden-label check always use the original search term.
    let normalized = omnibox::digits(trimmed);
    if let Some(action) = omnibox::resolve(ui, text, &normalized)? {
        return Ok(action);
    }
    let normalized_term;
    let suggestion = if normalized == trimmed {
        term
    } else {
        normalized_term = Term::new(ui.env, &normalized)?;
        &normalized_term
    };
    if let Some((name, number, typed)) = ui.state.drawer.people.best(suggestion, &normalized)
        && providers::contains_letter(ui.env, &normalized)?
        && providers::active(ui)?
    {
        let mut hint = format_hint(&ui.s("contact_hint"), &[&name, &number]);
        if !empty {
            // Enter opens the first row, and only a tap on this line calls.
            hint = hint.trim_start_matches(['↵', ' ']).to_owned();
        }
        ui.state.drawer.contact_typed = typed;
        return Ok((hint, Mode::Contact(number)));
    }
    if let Some((key, title)) = ui.state.drawer.settings.best(suggestion) {
        return Ok((
            format_hint(&ui.s("setting_hint"), &[&title]),
            Mode::Setting(key),
        ));
    }
    // Before the web search, which Focus or a hidden app can refuse. The
    // dialer only gets the number filled in.
    let first = first_package(&ui.state.drawer).map(str::to_owned);
    let call = offers_call(&normalized, first.as_deref(), |p| ui.focus_allows(p))?;
    if call {
        let hint = format_hint(&ui.s("call_hint"), &[&normalized]);
        return Ok((hint, Mode::Dial(normalized.into_owned())));
    }
    let bang = text.starts_with('!');
    if ui.state.apps_ready && (empty || bang) {
        if protects_hidden(&ui.state.drawer.hidden_labels, term) {
            let locked = ui
                .state
                .private_users
                .first()
                .copied()
                .is_some_and(|user| private::locked(ui, user));
            if empty && !locked {
                return Ok((ui.s("hidden_apps_hint"), Mode::Hidden));
            }
            return Ok((ui.s("no_apps_found"), Mode::Apps));
        }
        if bang {
            return Ok((format_hint(&ui.s("duck_search_hint"), &[text]), Mode::Duck));
        }
        return Ok((
            format_hint(&ui.s("web_search_hint"), &[trimmed]),
            Mode::Search,
        ));
    }
    Ok((String::new(), Mode::Apps))
}

#[cfg(test)]
mod tests {
    use super::*;
    fn app(user: i32, private: bool) -> App {
        App {
            package: "example".into(),
            user,
            private,
            ..Default::default()
        }
    }
    #[test]
    fn private_and_personal_hidden_profiles_are_independent() {
        let hidden = BTreeSet::from([app(0, false).key()]);
        let flags = [app(0, false), app(10, false), app(12, true)]
            .map(|app| classification(&app, 0, &hidden));
        for (page, include_hidden, locked, expected) in [
            (Page::Drawer, false, false, [0, 1, 1]),
            (Page::Drawer, false, true, [0, 1, 0]),
            (Page::Hidden, false, false, [3, 0, 0]),
            (Page::Picker, false, false, [0, 1, 0]),
            (Page::Picker, true, false, [3, 1, 0]),
        ] {
            let mut rows = flags;
            home_rules::app_rows(
                &mut rows,
                &[],
                visibility(page, include_hidden, locked),
                0,
                0,
            )
            .unwrap();
            assert_eq!(rows, expected);
        }
    }
    #[test]
    fn profile_lookups_require_an_exact_package_and_canonical_handle() {
        let personal = app(0, false);
        let work = app(10, false);
        for key in [
            "example",
            "example.extra|UserHandle{0}",
            "example|UserHandle{00}",
            "example|UserHandle{0}x",
            "example|UserHandle{10}",
        ] {
            assert!(!matches_key(&personal, key), "{key}");
        }
        assert!(matches_key(&personal, &personal.key()));
        for keys in [
            vec!["example"],
            vec!["example.extra|UserHandle{0}", "example|UserHandle{10}"],
            vec!["example|UserHandle{00}", "example.other", "z"],
            vec!["example|UserHandle{0}", "example|UserHandle{10}"],
        ] {
            let hidden: BTreeSet<_> = keys.into_iter().map(String::from).collect();
            for app in [&personal, &work] {
                let expected =
                    hidden.contains(&app.key()) || (app.user == 0 && hidden.contains(&app.package));
                assert_eq!(classification(app, 0, &hidden) & 2 != 0, expected);
            }
        }
    }

    #[test]
    fn history_never_exposes_unlisted_or_private_apps() {
        let rows = [app(0, false), app(12, true)].map(|app| Item {
            app,
            title: String::new(),
            detail: None,
            weight: 0,
            opens: 0,
            recent_install: false,
        });
        let old = [
            Entry::App("removed".into()),
            Entry::App("example".into()),
            Entry::App("example|UserHandle{00}".into()),
            Entry::App(rows[1].app.key()),
        ];
        assert!(recent(&old, &rows).is_empty());
        assert!(matches!(
            recent(&[Entry::App(rows[0].app.key())], &rows).as_slice(),
            [Row::Recent, Row::App(0)]
        ));
    }

    #[test]
    fn history_tells_the_icons_of_one_package_apart() {
        let mut maps = app(0, false);
        maps.activity = "Maps".into();
        let mut notes = app(0, false);
        notes.activity = "Notes".into();
        let old = Entry::App(maps.key());
        let saved = Entry::App(history::app_key(&maps));
        let rows = [maps, notes].map(|app| Item {
            app,
            title: String::new(),
            detail: None,
            weight: 0,
            opens: 0,
            recent_install: false,
        });
        assert_eq!(
            recent(std::slice::from_ref(&saved), &rows),
            [Row::Recent, Row::App(0)]
        );
        // An entry without an icon, or with one that is gone, keeps the app.
        let gone = Entry::App(format!("{}|Old", rows[0].app.key()));
        assert_eq!(
            recent(&[old, gone, saved], &rows),
            [Row::Recent, Row::App(1), Row::App(0)]
        );
    }

    #[test]
    fn unchanged_matches_do_not_rebind_or_hide_an_explicit_snapshot_refresh() {
        let mut drawer = super::super::State::default();
        let names = ["Calendar", "Calculator"];
        drawer.labels = Index::plain(&names).into();
        for name in names {
            drawer.apps.push(Item {
                app: app(0, false),
                title: name.into(),
                detail: None,
                weight: 0,
                opens: 0,
                recent_install: false,
            });
        }
        project(&mut drawer, "", &Term::plain(""), true, None);
        assert_eq!(drawer.rows, [Row::App(0), Row::App(1)]);
        drawer.dirty = false;
        for query in ["C", "Ca", "Cal"] {
            project(&mut drawer, query, &Term::plain(query), true, None);
            assert!(!drawer.dirty);
        }
        project(&mut drawer, "Cale", &Term::plain("Cale"), true, None);
        assert_eq!(drawer.rows, [Row::App(0)]);
        assert!(drawer.dirty);
        project(&mut drawer, "Cale", &Term::plain("Cale"), true, None);
        assert!(drawer.dirty);
    }

    fn listed(names: &[&str]) -> super::super::State {
        super::super::State {
            labels: Index::plain(names).into(),
            apps: names
                .iter()
                .map(|&name| Item {
                    app: app(0, false),
                    title: name.into(),
                    detail: None,
                    weight: 0,
                    opens: 0,
                    recent_install: false,
                })
                .collect(),
            ..Default::default()
        }
    }

    #[test]
    fn better_matches_come_first_and_ties_keep_the_list_or_usage_order() {
        let mut drawer = listed(&["Gmail", "Google Maps", "Magnifier", "Maps"]);
        let ordered = [2, 3, 1, 0].map(Row::App);
        project(&mut drawer, "ma", &Term::plain("ma"), true, None);
        assert_eq!(drawer.rows, ordered);
        drawer.by_usage = true;
        drawer.apps[0].opens = 9;
        drawer.apps[3].opens = 5;
        project(&mut drawer, "ma", &Term::plain("ma"), true, None);
        assert_eq!(drawer.rows, [3, 2, 1, 0].map(Row::App));
    }

    #[test]
    fn letters_inside_a_name_never_open_it() {
        let mut drawer = listed(&["Amazon", "Play Store"]);
        for (query, row, automatic) in [
            ("z", 0, false),
            ("zo", 0, false),
            ("zon", 0, false),
            ("lay", 1, false),
            ("am", 0, true),
            ("st", 1, true),
            ("ps", 1, true),
        ] {
            let result = project(&mut drawer, query, &Term::plain(query), true, None);
            assert_eq!(drawer.rows, [Row::App(row)], "{query}");
            assert_eq!(result.automatic, automatic.then_some(row), "{query}");
        }
    }

    #[test]
    fn an_app_that_focus_blocks_never_takes_the_place_of_an_emergency_call() {
        let mut drawer = listed(&["112 Suomi", "Radio 112", "Notes"]);
        for (item, package) in drawer.apps.iter_mut().zip(["suomi", "radio", "notes"]) {
            item.app.package = package.into();
        }
        let every = ["suomi", "radio", "notes"];
        let cases: [(&str, &[&str], bool); 9] = [
            ("112", &every, false),
            ("112", &[], true),
            ("112", &["suomi"], false),
            // Enter opens the first row, never the allowed one below it.
            ("112", &["radio"], true),
            ("911", &every, true),
            ("911", &[], true),
            ("11", &[], false),
            ("112 s", &[], false),
            ("notes", &[], false),
        ];
        for (query, allowed, call) in cases {
            project(&mut drawer, query, &Term::plain(query), true, None);
            let offered = offers_call(query, first_package(&drawer), |package| {
                Ok(allowed.contains(&package))
            });
            assert_eq!(offered.unwrap(), call, "{query} {allowed:?}");
        }
    }

    #[test]
    fn stable_usage_sort_keeps_private_apps_in_their_section() {
        let mut drawer = super::super::State::default();
        let names = ["Audio", "Calendar", "Kitchen", "Private notes"];
        drawer.labels = Index::plain(&names).into();
        for (i, name) in names.into_iter().enumerate() {
            drawer.apps.push(Item {
                app: app(if i == 3 { 12 } else { 0 }, i == 3),
                title: name.into(),
                detail: None,
                weight: [1, 9, 9, 15][i],
                opens: [2, 8, 1, 16][i],
                recent_install: false,
            });
        }
        drawer.by_usage = true;
        let space = Row::Space {
            user: 12,
            locked: false,
        };
        project(&mut drawer, "", &Term::plain(""), true, Some(space.clone()));
        assert_eq!(
            drawer.rows,
            [
                Row::App(1),
                Row::App(0),
                Row::App(2),
                space.clone(),
                Row::App(3)
            ]
        );
        drawer.usage = Some(crate::calm::usage::Usage::from([("any".into(), 1)]).into());
        project(&mut drawer, "", &Term::plain(""), true, Some(space.clone()));
        assert_eq!(
            drawer.rows,
            [
                Row::App(1),
                Row::App(2),
                Row::App(0),
                space.clone(),
                Row::App(3)
            ]
        );
        let result = project(
            &mut drawer,
            "private",
            &Term::plain("private"),
            true,
            Some(space.clone()),
        );
        assert_eq!(drawer.rows, [space, Row::App(3)]);
        assert_eq!(result.automatic, None);
        assert_eq!(
            project(&mut drawer, "Kit", &Term::plain("Kit"), true, None).automatic,
            Some(2)
        );
        assert_eq!(
            project(&mut drawer, "Kit", &Term::plain("Kit"), false, None).automatic,
            None
        );
        assert_eq!(
            project(&mut drawer, " Kit", &Term::plain("Kit"), true, None).automatic,
            None
        );
    }

    #[test]
    fn delayed_search_cannot_replay_after_mode_or_query_changes() {
        assert!(current_search(&Mode::Search, "unlisted  ", "unlisted"));
        assert!(current_search(&Mode::Duck, "!g map ", "!g map "));
        assert!(!current_search(&Mode::Duck, "!g map ", "!g map"));
        assert!(!current_search(&Mode::Search, "new", "old"));
        assert!(!current_search(&Mode::Hidden, "same", "same"));
        assert!(!current_search(&Mode::Apps, "same", "same"));
        assert!(!current_search(&Mode::Search, "", ""));
    }

    #[test]
    fn hidden_names_block_implicit_search_for_initials_and_tokens() {
        let labels = Index::plain(&["Secret Notes", "Phone-Book"]);
        for term in ["SN", "Phone Bo", "ecret", "pB"] {
            assert!(protects_hidden(&labels, &Term::plain(term)));
        }
        assert!(!protects_hidden(&labels, &Term::plain("Travel")));
    }
}
