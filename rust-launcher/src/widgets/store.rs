//! Widget IDs and size metadata outlive the Activity and its host views.
//! Never reuse a list position as the identity of a swap target.
use super::Surface;
use crate::{Result, Ui, home_rules, prefs::Value, stored};
use std::collections::{BTreeMap, BTreeSet};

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
    pub surface: Surface,
}

impl Pending {
    pub fn parse(raw: &str) -> Option<Self> {
        let mut fields = raw.split(',');
        let stage = fields.next()?.parse().ok()?;
        let id = fields.next()?.parse().ok()?;
        let replace = fields.next()?.parse().ok()?;
        // Old in-flight requests have no suffix and always came from Home.
        let surface = match fields.next() {
            None => Surface::Home,
            Some("space") => Surface::Space,
            _ => return None,
        };
        if fields.next().is_some() || !matches!(stage, BIND | CONFIGURE) || id <= 0 {
            return None;
        }
        Some(Self {
            stage,
            id,
            replace,
            surface,
        })
    }

    pub fn read(ui: &Ui) -> Option<Self> {
        Self::parse(&ui.string(PENDING))
    }

    fn encoded(self) -> String {
        let suffix = if self.surface == Surface::Space {
            ",space"
        } else {
            ""
        };
        format!("{},{},{}{suffix}", self.stage, self.id, self.replace)
    }

    pub fn save(self, ui: &mut Ui) -> Result {
        ui.remove(RESULT)?;
        ui.set_string(PENDING, &self.encoded())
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
    // Ownership and order always come from ids. Space is a membership
    // filter, so orphan cleanup sees widgets even on the other page.
    pub ids: Vec<i32>,
    space: BTreeSet<i32>,
    heights: BTreeMap<i32, i32>,
    backgrounds: BTreeMap<i32, &'static str>,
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
    fn parse(ids: &str, heights: &str, providers: &str, space: &str) -> Self {
        let mut seen = BTreeSet::new();
        Self {
            ids: stored::widget_ids(&ids.encode_utf16().collect::<Vec<_>>())
                .into_iter()
                .filter(|&id| id > 0 && seen.insert(id))
                .collect(),
            space: stored::widget_ids(&space.encode_utf16().collect::<Vec<_>>())
                .into_iter()
                .filter(|id| seen.contains(id))
                .collect(),
            backgrounds: BTreeMap::new(),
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

    fn with_backgrounds(mut self, raw: &str) -> Self {
        for (id, value) in pairs(raw) {
            match value {
                "light" => self.set_background(id, Some("light")),
                "dark" => self.set_background(id, Some("dark")),
                _ => {}
            }
        }
        self
    }

    pub fn background(&self, id: i32) -> Option<&'static str> {
        self.backgrounds.get(&id).copied()
    }

    pub fn set_background(&mut self, id: i32, choice: Option<&'static str>) {
        if self.ids.contains(&id) {
            if let Some(key) = choice {
                self.backgrounds.insert(id, key);
            } else {
                self.backgrounds.remove(&id);
            }
        }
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
            &ui.string("WIDGET_SPACE_IDS"),
        )
        .with_legacy(legacy)
        .with_backgrounds(&ui.string("WIDGET_BACKGROUNDS"))
    }

    pub fn surface(&self, id: i32) -> Surface {
        if self.space.contains(&id) {
            Surface::Space
        } else {
            Surface::Home
        }
    }

    pub fn visible(&self, surface: Surface) -> Vec<i32> {
        self.ids
            .iter()
            .copied()
            .filter(|&id| self.surface(id) == surface)
            .collect()
    }

    pub fn remember(&mut self, id: i32, provider: String) -> bool {
        if !self.ids.contains(&id) || self.providers.get(&id) == Some(&provider) {
            return false;
        }
        self.providers.insert(id, provider);
        true
    }

    fn fields(&self) -> [(&'static str, Value); 5] {
        let encode_ids = |ids: &[i32]| {
            Value::String(ids.iter().map(i32::to_string).collect::<Vec<_>>().join(","))
        };
        [
            ("WIDGET_HEIGHTS", Value::String(encode(&self.heights))),
            ("WIDGET_PROVIDERS", Value::String(encode(&self.providers))),
            ("WIDGET_IDS", encode_ids(&self.ids)),
            (
                "WIDGET_SPACE_IDS",
                encode_ids(&self.visible(Surface::Space)),
            ),
            (
                "WIDGET_BACKGROUNDS",
                Value::String(encode(&self.backgrounds)),
            ),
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
        let indices: Vec<_> = (0..self.ids.len())
            .filter(|&i| self.surface(self.ids[i]) == self.surface(id))
            .collect();
        if let Some(i) = indices.iter().position(|&index| self.ids[index] == id)
            && let Some(j) = i.checked_add_signed(by)
            && j < indices.len()
        {
            // Shift intervening widgets on this page only.
            let step = by.signum();
            let mut current = i;
            while current != j {
                let next = current.wrapping_add_signed(step);
                self.ids.swap(indices[current], indices[next]);
                current = next;
            }
        }
    }

    pub fn move_to(&mut self, id: i32, surface: Surface) {
        if !self.ids.contains(&id) || self.surface(id) == surface {
            return;
        }
        self.ids.retain(|&saved| saved != id);
        self.ids.push(id);
        if surface == Surface::Space {
            self.space.insert(id);
        } else {
            self.space.remove(&id);
        }
    }

    pub fn forget(&mut self, id: i32) {
        self.ids.retain(|&saved| saved != id);
        self.space.remove(&id);
        self.heights.remove(&id);
        self.backgrounds.remove(&id);
        self.providers.remove(&id);
    }

    pub fn install(&mut self, op: Pending, provider: String) -> bool {
        if op.id <= 0 || self.ids.contains(&op.id) {
            return false;
        }
        let surface = if op.replace == ADD {
            if !home_rules::widget_fits(self.ids.len() as i32, None, 0) {
                return false;
            }
            self.ids.push(op.id);
            op.surface
        } else {
            if !home_rules::replace_widget(&mut self.ids, op.replace, op.id) {
                return false;
            }
            // The original may have moved during configuration.
            let surface = self.surface(op.replace);
            let height = self.height(op.replace);
            self.forget(op.replace);
            self.resize(op.id, height);
            surface
        };
        if surface == Surface::Space {
            self.space.insert(op.id);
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
            surface: Surface::Home,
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
        let mut saved = Store::parse("", "", "", "").with_legacy(42);
        assert_eq!(saved.visible(Surface::Home), [42]);
        let mut host = vec![42, 50, 80];
        home_rules::orphan_ids(&mut host, &saved.ids, Some(50));
        assert_eq!(host, [80]);
        assert!(saved.remember(42, "a/A".into()));
        assert!(!saved.remember(42, "a/A".into()));
        assert!(!saved.remember(51, "b/B".into()));
        assert_eq!(Store::parse("5", "", "", "").with_legacy(42).ids, [5]);
    }

    #[test]
    fn stable_swap_survives_reordering_and_malformed_legacy_metadata() {
        let mut store = Store::parse(
            " 5,3,7,3,0,bad,-1",
            "5:160,3:240,7:broken",
            "5:a/A,3:b/B,7:c/C",
            "",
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
                ("WIDGET_SPACE_IDS", Value::String(String::new())),
                ("WIDGET_BACKGROUNDS", Value::String(String::new())),
            ]
        );
        assert!(!store.install(op, "x/X".to_owned()));
    }

    #[test]
    fn background_follows_a_move_but_never_a_replacement_provider() {
        let mut store =
            Store::parse("1,2,3", "", "", "").with_backgrounds("1:dark,2:light,3:bad,4:dark");
        store.move_to(1, Surface::Space);
        assert_eq!(store.background(1), Some("dark"));
        assert_eq!(store.fields()[4].1, Value::String("1:dark,2:light".into()));
        store.set_background(2, None);
        assert!(store.install(Pending::parse("2,4,1").unwrap(), "new/Widget".into()));
        assert!(store.backgrounds.is_empty());
    }

    #[test]
    fn reordering_only_affects_the_chosen_surface_and_moves_preserve_metadata() {
        let mut store = Store::parse("1,2,3,4", "3:245", "3:pkg/C", "4,2,2,bad,9");
        assert_eq!(store.visible(Surface::Home), [1, 3]);
        assert_eq!(store.visible(Surface::Space), [2, 4]);
        store.move_by(2, -1);
        store.move_by(3, -1);
        store.move_by(2, 1);
        assert_eq!(store.ids, [3, 4, 1, 2]);
        store.move_to(3, Surface::Space);
        store.move_to(9, Surface::Space);
        assert_eq!(store.visible(Surface::Home), [1]);
        assert_eq!(store.visible(Surface::Space), [4, 2, 3]);
        let fields = store.fields().map(|(_, value)| match value {
            Value::String(s) => s,
            _ => panic!("widget fields must be strings"),
        });
        let [heights, providers, ids, space, _] = fields;
        assert_eq!(space, "4,2,3");
        assert_eq!(Store::parse(&ids, &heights, &providers, &space), store);
        store.move_to(3, Surface::Home);
        assert_eq!(store.visible(Surface::Home), [1, 3]);
        assert_eq!(store.height(3), 245);
        assert_eq!(store.providers[&3], "pkg/C");
        let mut host = vec![1, 2, 3, 4, 9];
        home_rules::orphan_ids(&mut host, &store.ids, None);
        assert_eq!(host, [9]);
    }

    #[test]
    fn dragging_across_multiple_rows_preserves_the_order_on_both_pages() {
        let mut store = Store::parse("1,2,3,4,5,6", "", "", "2,3,5,6");
        store.move_by(2, 3);
        assert_eq!(store.visible(Surface::Space), [3, 5, 6, 2]);
        assert_eq!(store.visible(Surface::Home), [1, 4]);
        store.move_by(2, -3);
        store.move_by(3, -2);
        assert_eq!(store.ids, [1, 2, 3, 4, 5, 6]);
    }

    #[test]
    fn pending_setup_survives_recreation_and_swaps_follow_the_original() {
        let mut store = Store::default();
        for (raw, surface) in [("1,2,-1", Surface::Home), ("2,3,-1,space", Surface::Space)] {
            let op = Pending::parse(raw).unwrap();
            assert_eq!(op.encoded(), raw);
            assert!(store.install(op, "a/A".into()));
            assert_eq!(store.surface(op.id), surface);
        }
        let swap = Pending::parse("2,4,2").unwrap();
        store.move_to(2, Surface::Space);
        assert!(store.install(swap, "b/B".into()));
        assert!(store.visible(Surface::Home).is_empty());
        assert_eq!(store.visible(Surface::Space), [3, 4]);
        store.forget(4);
        assert_eq!(store.space, BTreeSet::from([3]));
    }

    #[test]
    fn stale_results_do_not_remove_another_widget_or_overfill_either_page() {
        let mut store = Store::parse("1,2,3,4,5,6", "", "", "2,3,5");
        for raw in ["1,8,7", "1,8,-2", "2,7,-1", "2,7,-1,space", "1,5,6"] {
            assert!(!store.install(Pending::parse(raw).unwrap(), "x".to_owned()));
        }
        assert_eq!(store.ids, [1, 2, 3, 4, 5, 6]);
        for invalid in ["", "2,8", "1,8,-1,0", "1,8,-1,space,2", "7,8,9", "2,-1,0"] {
            assert!(Pending::parse(invalid).is_none());
        }
    }
}
