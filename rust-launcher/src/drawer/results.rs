use super::{Entry, Index, Item, Mode, Row, Term, private, providers};
use crate::{
    App, Page, Result, Ui, home_rules, now_ms,
    omnibox::{self, format_hint},
    search,
};
use std::collections::{BTreeMap, BTreeSet};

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

fn classification(app: &App, user: i32, hidden: &BTreeSet<String>) -> i32 {
    if app.package.is_empty() {
        return 4;
    }
    if app.private {
        return 1;
    }
    let mine = app.user == user;
    let hide = !hidden.is_empty()
        && ((mine && hidden.contains(&app.package)) || hidden.contains(&app.key()));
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

fn cached_usage(ui: &Ui) -> BTreeMap<String, i64> {
    ui.string("CACHED_USAGE_STATS")
        .split(',')
        .filter_map(|row| {
            let (package, time) = row.split_once('=')?;
            Some((package.to_owned(), time.parse::<i64>().ok()?))
        })
        .collect()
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
        for (i, &flag) in flags.iter().enumerate() {
            if flag & 2 != 0 {
                let name = ui.label(&ui.state.apps[i]);
                hidden_labels.push(ui.env, &name)?;
            }
        }
    }
    let installed: Vec<_> = ui.state.apps.iter().map(|app| app.installed).collect();
    let visibility = visibility(page, ui.state.picker_include_hidden, unlocked.is_empty());
    home_rules::app_rows(&mut flags, &installed, visibility, now_ms(), 3_600_000);
    let opens = ui.open_counts()?;
    ui.state.drawer.usage_allowed = access;
    ui.state.drawer.by_usage = access && ui.boolean("APP_DRAWER_SORT_BY_USAGE", false);
    let cached = if access {
        cached_usage(ui)
    } else {
        BTreeMap::new()
    };
    let mut apps = Vec::with_capacity(flags.len());
    let mut labels = Index::default();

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
        let ms = cached.get(&app.package).copied().unwrap_or_default();
        labels.push(ui.env, &title)?;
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
    ui.state.drawer.labels = labels;
    ui.state.drawer.hidden_labels = hidden_labels;
    ui.state.drawer.hidden_keys = hidden;
    ui.state.drawer.hidden_generation = ui.state.apps_ready.then_some(ui.state.app_generation);
    ui.state.drawer.apps = apps;
    Ok(())
}

/// Usage can arrive after the labels and shortcuts. Update only the numbers
/// and displayed order, keeping the parent indices and search keys valid.
pub(super) fn load_usage(ui: &mut Ui) -> Result {
    // The opening/resume snapshot just checked AppOps. Keep the independent
    // check inside refresh_usage and on delivery before exposing any data.
    if !ui.state.drawer.usage_allowed {
        return Ok(());
    }
    // Share Home's minute/day cache. A fresh reading updates the preference
    // before notifying us. Opening the drawer again needn't start a worker.
    ui.refresh_usage(|ui| {
        if !matches!(ui.state.page, Page::Drawer | Page::Hidden | Page::Picker) {
            return Ok(());
        }
        if !ui.usage_granted() {
            if ui.state.drawer.usage_allowed {
                super::apps_ready(ui)?;
            }
            return Ok(());
        }
        let usage = cached_usage(ui);
        if usage == ui.state.drawer.usage {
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
        ui.state.drawer.usage = usage;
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
                let Some(i) = apps
                    .iter()
                    .rposition(|item| !item.app.private && &item.app.key() == key)
                else {
                    continue;
                };
                Row::App(i)
            }
            Entry::Query(text) => Row::Query(text.clone()),
        };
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
        let weights: Vec<_> = apps
            .iter()
            .map(|&i| {
                let row = &drawer.apps[i];
                if drawer.usage.is_empty() {
                    i64::from(row.opens)
                } else {
                    row.weight
                }
            })
            .collect();
        if weights.windows(2).any(|p| p[0] < p[1]) {
            let order = search::usage_order(&weights);
            apps = order.iter().map(|&pos| apps[pos as usize]).collect();
        }
    }
    let automatic = match (apps.as_slice(), hits) {
        ([i], Some(hits))
            if launch
                && header.is_none()
                && omnibox::may_launch(text)
                && (hits[*i] <= 1 || !drawer.settings.protects(term)) =>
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
    if let Some(action) = omnibox::resolve(ui, text)? {
        return Ok(action);
    }
    // Contacts and settings use the omnibox's normalized digits. App rows
    // and the hidden-label check always use the original search term.
    let normalized = omnibox::digits(trimmed);
    let normalized_term;
    let suggestion = if normalized == trimmed {
        term
    } else {
        normalized_term = Term::new(ui.env, &normalized)?;
        &normalized_term
    };
    if let Some((name, number)) = ui.state.drawer.people.best(suggestion, &normalized)
        && providers::contains_letter(ui.env, &normalized)?
        && providers::active(ui)?
    {
        return Ok((
            format_hint(&ui.s("contact_hint"), &[&name, &number]),
            Mode::Contact(number),
        ));
    }
    if let Some((key, title)) = ui.state.drawer.settings.best(suggestion) {
        return Ok((
            format_hint(&ui.s("setting_hint"), &[&title]),
            Mode::Setting(key),
        ));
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
    fn history_never_exposes_unlisted_or_private_apps() {
        let rows = [app(0, false), app(12, true)].map(|app| Item {
            app,
            title: String::new(),
            detail: None,
            weight: 0,
            opens: 0,
            recent_install: false,
        });
        let old = [Entry::App("removed".into()), Entry::App(rows[1].app.key())];
        assert!(recent(&old, &rows).is_empty());
        assert!(matches!(
            recent(&[Entry::App(rows[0].app.key())], &rows).as_slice(),
            [Row::Recent, Row::App(0)]
        ));
    }

    #[test]
    fn unchanged_matches_do_not_rebind_or_hide_an_explicit_snapshot_refresh() {
        let mut drawer = super::super::State::default();
        let names = ["Calendar", "Calculator"];
        drawer.labels = Index::plain(&names);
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

    #[test]
    fn stable_usage_sort_keeps_private_apps_in_their_section() {
        let mut drawer = super::super::State::default();
        let names = ["Audio", "Calendar", "Kitchen", "Private notes"];
        drawer.labels = Index::plain(&names);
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
        drawer.usage.insert("any".into(), 1);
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
