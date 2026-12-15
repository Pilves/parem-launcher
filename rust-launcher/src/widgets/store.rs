//! Widget IDs and size metadata outlive the Activity and its host views.
//! Never reuse a list position as the identity of a swap target.
use crate::{Result, Ui, home_rules, prefs::Value, stored};
use std::collections::BTreeMap;

pub(super) const PENDING: &str = "RUST_WIDGET_PENDING";
pub(super) const RESULT: &str = "RUST_WIDGET_RESULT";
pub(super) const DEFAULT_HEIGHT: i32 = 200;
pub(super) const MIN_HEIGHT: i32 = 80;
pub(super) const MAX_HEIGHT: i32 = 600;
pub(super) const ADD: i32 = -1;
pub(super) const BIND: i32 = 1;
pub(super) const CONFIGURE: i32 = 2;

#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Pending {
    pub stage: i32,
    pub id: i32,
    pub replace: i32,
}

impl Pending {
    pub fn parse(raw: &str) -> Option<Self> {
        let mut fields = raw.split(',');
        let stage = fields.next()?.parse().ok()?;
        let id = fields.next()?.parse().ok()?;
        let replace = fields.next()?.parse().ok()?;
        if fields.next().is_some() || !matches!(stage, BIND | CONFIGURE) || id <= 0 {
            return None;
        }
        Some(Self { stage, id, replace })
    }

    pub fn read(ui: &Ui) -> Option<Self> {
        Self::parse(&ui.string(PENDING))
    }

    pub fn save(self, ui: &mut Ui) -> Result {
        ui.remove(RESULT)?;
        ui.set_string(
            PENDING,
            &format!("{},{},{}", self.stage, self.id, self.replace),
        )
    }

    pub fn clear(ui: &mut Ui) -> Result {
        ui.remove(RESULT)?;
        ui.remove(PENDING)
    }

    pub fn live(self, ids: &[i32]) -> bool {
        !ids.contains(&self.id) && (self.replace == ADD || ids.contains(&self.replace))
    }
}

#[derive(Default, Debug, PartialEq)]
pub(super) struct Store {
    pub ids: Vec<i32>,
    heights: BTreeMap<i32, i32>,
    providers: BTreeMap<i32, String>,
}

fn pairs(text: &str) -> impl Iterator<Item = (i32, &str)> {
    text.split(',').filter_map(|field| {
        let (key, value) = field.split_once(':')?;
        let value = value.trim();
        Some((key.trim().parse().ok()?, value)).filter(|_| !value.is_empty())
    })
}

fn encode(map: &BTreeMap<i32, impl std::fmt::Display>) -> String {
    map.iter()
        .map(|(id, value)| format!("{id}:{value}"))
        .collect::<Vec<_>>()
        .join(",")
}

impl Store {
    fn parse(ids: &str, heights: &str, providers: &str) -> Self {
        let mut seen = std::collections::BTreeSet::new();
        Self {
            ids: stored::widget_ids(&ids.encode_utf16().collect::<Vec<_>>())
                .into_iter()
                .filter(|&id| id > 0 && seen.insert(id))
                .collect(),
            heights: pairs(heights)
                .filter_map(|(id, height)| Some((id, height.parse().ok()?)))
                .collect(),
            providers: pairs(providers)
                .map(|(id, name)| (id, name.to_owned()))
                .collect(),
        }
    }

    fn with_legacy(mut self, legacy: i32) -> Self {
        if self.ids.is_empty() && legacy > 0 {
            self.ids.push(legacy);
        }
        self
    }

    pub fn read(ui: &Ui) -> Self {
        // Layout and orphan sweeping can happen before a provider lookup.
        // Both must see the legacy ID even on a locked or unavailable profile.
        let ids = ui.string("WIDGET_IDS");
        let legacy = if ids.trim().is_empty() {
            ui.int("WIDGET_ID", -1)
        } else {
            -1
        };
        Self::parse(
            &ids,
            &ui.string("WIDGET_HEIGHTS"),
            &ui.string("WIDGET_PROVIDERS"),
        )
        .with_legacy(legacy)
    }

    pub fn remember(&mut self, id: i32, provider: String) -> bool {
        if !self.ids.contains(&id) || self.providers.get(&id) == Some(&provider) {
            return false;
        }
        self.providers.insert(id, provider);
        true
    }

    fn fields(&self) -> [(&'static str, Value); 3] {
        let ids = self
            .ids
            .iter()
            .map(i32::to_string)
            .collect::<Vec<_>>()
            .join(",");
        [
            ("WIDGET_HEIGHTS", Value::String(encode(&self.heights))),
            ("WIDGET_PROVIDERS", Value::String(encode(&self.providers))),
            ("WIDGET_IDS", Value::String(ids)),
        ]
    }

    pub fn save(&self, ui: &mut Ui) -> Result {
        // A swap must never publish new metadata with the old host IDs.
        ui.set_group(self.fields())?;
        if ui.has("WIDGET_ID") {
            ui.remove("WIDGET_ID")?;
        }
        Ok(())
    }

    pub fn height(&self, id: i32) -> i32 {
        self.heights
            .get(&id)
            .copied()
            .unwrap_or(DEFAULT_HEIGHT)
            .clamp(MIN_HEIGHT, MAX_HEIGHT)
    }

    pub fn resize(&mut self, id: i32, height: i32) {
        if self.ids.contains(&id) {
            self.heights
                .insert(id, height.clamp(MIN_HEIGHT, MAX_HEIGHT));
        }
    }

    pub fn move_by(&mut self, id: i32, by: isize) {
        if let Some(i) = self.ids.iter().position(|&n| n == id)
            && let Some(j) = i.checked_add_signed(by)
            && j < self.ids.len()
        {
            self.ids.swap(i, j);
        }
    }

    pub fn forget(&mut self, id: i32) {
        self.ids.retain(|&saved| saved != id);
        self.heights.remove(&id);
        self.providers.remove(&id);
    }

    pub fn install(&mut self, op: Pending, provider: String) -> bool {
        if op.id <= 0 || self.ids.contains(&op.id) {
            return false;
        }
        if op.replace == ADD {
            if !home_rules::widget_fits(self.ids.len() as i32, None, 0) {
                return false;
            }
            self.ids.push(op.id);
        } else {
            if !home_rules::replace_widget(&mut self.ids, op.replace, op.id) {
                return false;
            }
            let height = self.height(op.replace);
            self.forget(op.replace);
            self.resize(op.id, height);
        }
        self.providers.insert(op.id, provider);
        true
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn replay_cannot_replace_the_same_widget_twice_after_process_death() {
        let request = Pending {
            stage: CONFIGURE,
            id: 8,
            replace: 3,
        };
        assert!(request.live(&[1, 3, 5]));
        assert!(!request.live(&[1, 8, 5]));
        assert!(!request.live(&[1, 2, 5]));
        assert!(
            !Pending {
                replace: ADD,
                ..request
            }
            .live(&[1, 8, 5])
        );
        assert!(
            Pending {
                replace: ADD,
                ..request
            }
            .live(&[])
        );
    }

    #[test]
    fn legacy_ids_survive_orphan_sweeps_before_provider_lookup() {
        let mut saved = Store::parse("", "", "").with_legacy(42);
        let mut host = vec![42, 50, 80];
        home_rules::orphan_ids(&mut host, &saved.ids, Some(50));
        assert_eq!(host, [80]);
        assert!(saved.remember(42, "a/A".into()));
        assert!(!saved.remember(42, "a/A".into()));
        assert!(!saved.remember(51, "b/B".into()));
        assert_eq!(Store::parse("5", "", "").with_legacy(42).ids, [5]);
    }

    #[test]
    fn stable_swap_survives_reordering_and_malformed_legacy_metadata() {
        let mut store = Store::parse(
            " 5,3,7,3,0,bad,-1",
            "5:160,3:240,7:broken",
            "5:a/A,3:b/B,7:c/C",
        );
        assert_eq!(store.ids, [5, 3, 7]);
        store.move_by(3, -1);
        let op = Pending::parse("2,8,3").unwrap();
        assert!(store.install(op, "d/D".to_owned()));
        assert_eq!(store.ids, [8, 5, 7]);
        assert_eq!(store.height(8), 240);
        assert_eq!(
            store.fields(),
            [
                ("WIDGET_HEIGHTS", Value::String("5:160,8:240".into())),
                (
                    "WIDGET_PROVIDERS",
                    Value::String("5:a/A,7:c/C,8:d/D".into())
                ),
                ("WIDGET_IDS", Value::String("8,5,7".into())),
            ]
        );
        assert!(!store.install(op, "x/X".to_owned()));
    }
    #[test]
    fn stale_results_do_not_remove_another_widget_or_overfill_home() {
        let mut store = Store::parse("1,2,3,4,5,6", "", "");
        for raw in ["1,8,7", "1,8,-2", "2,7,-1", "1,5,6"] {
            assert!(!store.install(Pending::parse(raw).unwrap(), "x".to_owned()));
        }
        assert_eq!(store.ids, [1, 2, 3, 4, 5, 6]);
        for invalid in ["", "2,8", "1,8,-1,0", "7,8,9", "2,-1,0"] {
            assert!(Pending::parse(invalid).is_none());
        }
    }
}
