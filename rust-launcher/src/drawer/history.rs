//! History is opt-in. Keep it in the device-only file and only resolve
//! launch keys against today's visible non-private rows.
use crate::{App, Page, Result, Ui, query};
const KEY: &str = "OMNIBOX_HISTORY";
const ENABLED: &str = "OMNIBOX_HISTORY_ENABLED";
const MAX: usize = 5;

#[derive(Clone, Debug, PartialEq, Eq)]
pub(super) enum Entry {
    App(String),
    Query(String),
}

/// package|UserHandle{n}|activity, where v7.1.3 saved only the first two.
pub(super) fn app_key(app: &App) -> String {
    format!("{}|{}", app.key(), app.activity)
}

/// The profile key and the activity, which is empty in an old entry.
pub(super) fn split(key: &str) -> (&str, &str) {
    match key.match_indices('|').nth(1) {
        Some((at, _)) => (&key[..at], &key[at + 1..]),
        None => (key, ""),
    }
}

fn decode(text: &str) -> Vec<Entry> {
    let raw: Vec<u16> = text.encode_utf16().collect();
    query::history(&raw)
        .chunks_exact(2)
        .take(MAX)
        .map(|pos| {
            let start = pos[0] as usize;
            let value = String::from_utf16_lossy(&raw[start + 2..pos[1] as usize]);
            if raw[start] == b'a' as u16 {
                Entry::App(value)
            } else {
                Entry::Query(value)
            }
        })
        .collect()
}

fn push(previous: &[Entry], new: Entry) -> Option<String> {
    let entry = match new {
        Entry::Query(text) => {
            let text = text.trim_end();
            if text.is_empty() {
                return None;
            }
            Entry::Query(text.replace(['\n', '\r'], " "))
        }
        Entry::App(key) => Entry::App(key),
    };
    Some(
        std::iter::once(&entry)
            .chain(previous.iter().filter(|e| **e != entry))
            .take(MAX)
            .map(|e| match e {
                Entry::App(key) => format!("a:{key}"),
                Entry::Query(text) => format!("q:{text}"),
            })
            .collect::<Vec<_>>()
            .join("\n"),
    )
}

fn enabled(ui: &Ui) -> bool {
    ui.state.page == Page::Drawer && ui.boolean(ENABLED, false)
}

pub(super) fn read(ui: &mut Ui) -> Result<Vec<Entry>> {
    if !enabled(ui) {
        return Ok(Vec::new());
    }
    Ok(decode(&ui.string(KEY)))
}

pub fn clear_history(ui: &mut Ui) -> Result {
    ui.state.drawer.recent.clear();
    ui.remove(KEY)
}

pub(super) fn record(ui: &mut Ui, entry: Entry) -> Result {
    if enabled(ui) {
        save(ui, entry)?;
    }
    Ok(())
}

fn save(ui: &mut Ui, entry: Entry) -> Result {
    if let Some(encoded) = push(&ui.state.drawer.recent, entry) {
        ui.set_string(KEY, &encoded)?;
        ui.state.drawer.recent = decode(&encoded);
    }
    Ok(())
}

pub fn record_launch(ui: &mut Ui, app: &App) -> Result {
    // Avoid copying the hidden set and building a profile key on the
    // default path where history is off.
    if !app.private && !app.package.is_empty() && enabled(ui) && !super::hidden(ui, app) {
        save(ui, Entry::App(app_key(app)))?;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn history_preserves_web_prefix_and_limits_distinct_rows() {
        let rows = decode("a:one\r\nq:two\nq: three\nq:four\na:five\nq:six");
        assert_eq!(rows.len(), 5);
        assert_eq!(
            push(&rows, Entry::Query(" three  ".into())).unwrap(),
            "q: three\na:one\nq:two\nq:four\na:five"
        );
        assert_eq!(push(&rows, Entry::Query("  ".into())), None);
        let clean = push(&rows, Entry::Query("😉\ra:spoof".into())).unwrap();
        assert_eq!(decode(&clean)[0], Entry::Query("😉 a:spoof".into()));
    }
}
