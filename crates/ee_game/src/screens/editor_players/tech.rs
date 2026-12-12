//! Technology lists use the same IDs for selection, transfers, the dependency marks and the replay.
//! MSVC's sort order for duplicate labels is part of the scenario editor's behavior.

use std::sync::Arc;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Side {
    Enabled,
    Disabled,
}

impl Side {
    pub const ALL: [Self; 2] = [Self::Enabled, Self::Disabled];
    pub fn id(self) -> u32 {
        0x154 + self as u32
    }
    pub fn from_id(id: u32) -> Option<Self> {
        Self::ALL.get(id.checked_sub(0x154)? as usize).copied()
    }
    pub fn other(self) -> Self {
        match self {
            Self::Enabled => Self::Disabled,
            Self::Disabled => Self::Enabled,
        }
    }
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TechList {
    pub ids: Arc<[i32]>,
    pub labels: Arc<[String]>,
    pub selected: Option<usize>,
    pub top: usize,
}

pub type Lists = [TechList; 2];

#[derive(Clone, Debug)]
pub struct Request {
    pub filter: super::TechFilter,
    pub player: u32,
    pub by_epoch: bool,
    pub rebuild: Option<Lists>,
}

impl Request {
    pub fn query(&self) -> [i32; 4] {
        [self.filter as i32, self.player as i32, 0, 0]
    }
    #[cfg(not(test))]
    pub fn run(self) -> Lists {
        if let Some(lists) = self.rebuild {
            return live::rebuild(lists.map(|list| list.ids.to_vec()), self.filter, self.by_epoch);
        }
        let mut result = Lists::default();
        crate::screens::editor_world::host(
            super::EE_SCREENS_SEPL_OP_FILL_TECHS,
            &mut self.query(),
            &mut [0.0; 4],
            |_, _| {
                result = live::fill(self.filter, self.player, self.by_epoch);
                0
            },
        );
        result
    }
}

impl TechList {
    // 450 pixels with a 3 pixel border at either end and a 17 pixel line height.
    pub const SHOWN: usize = (449 - 6) / 17;
    pub fn select(&mut self, line: usize) {
        if line >= self.ids.len() {
            return;
        }
        self.selected = Some(line);
        self.top = self.top.clamp((line + 1).saturating_sub(Self::SHOWN), line);
    }
    fn selected_id(&self) -> Option<i32> {
        self.ids.get(self.selected?).copied()
    }
    pub fn restore(&mut self, id: Option<i32>) {
        let line = id.and_then(|t| self.ids.iter().position(|&id| id == t)).unwrap_or(0);
        self.select(line);
    }

    /// Select the next technology left in this list after a transfer. The reverse search stops before row zero.
    pub fn neighbor(&self, range: std::ops::RangeInclusive<usize>, stays: impl Fn(i32) -> bool) -> Option<i32> {
        self.ids.get(range.clone())?;
        let (first, last) = range.into_inner();
        self.ids[last..].iter().chain(self.ids[..=first].iter().skip(1).rev()).copied().find(|&t| stays(t))
    }
    pub fn marks(&self, depends: impl Fn(i32, i32) -> bool) -> Vec<usize> {
        let Some(selected) = self.selected_id() else { return Vec::new() };
        self.ids
            .iter()
            .skip(self.top)
            .take(Self::SHOWN)
            .enumerate()
            .filter_map(|(row, &t)| (self.selected != Some(row + self.top) && depends(t, selected)).then_some(row))
            .collect()
    }
}

/// One tech's sort key: its epoch (of the id) and its name's bytes.
#[derive(Clone)]
struct Key {
    epoch: i32,
    name: Vec<u8>,
}

/// The four orders of `Rebuild` (`EESETLEpochUnitLess`, `EESETLEpochTechLess`: by epoch then name;
/// `EESETLUnitLess`, `EESETLTechLess`: by name; names in byte order, as `PlatMbsCmp`).
fn less(by_epoch: bool, l: &Key, r: &Key) -> bool {
    if by_epoch {
        l.epoch < r.epoch || (l.epoch == r.epoch && l.name < r.name)
    } else {
        l.name < r.name
    }
}

/// `Rebuild`'s sort: the ids ordered as `std::sort` with the predicate over their keys.
fn sort_techs(techs: &mut [i32], keys: &dyn Fn(i32) -> Key, by_epoch: bool) {
    let mut keyed: Vec<(i32, usize)> = Vec::with_capacity(techs.len());
    let mut table: Vec<Key> = Vec::with_capacity(techs.len());
    for &t in techs.iter() {
        keyed.push((t, table.len()));
        table.push(keys(t));
    }
    ee_sim::units::msvc_sort::sort_by(&mut keyed, |a, b| less(by_epoch, &table[a.1], &table[b.1]));
    for (d, s) in techs.iter_mut().zip(keyed) {
        *d = s.0;
    }
}

#[cfg(not(test))]
pub(crate) mod live {
    use super::*;
    use crate::screens::{
        editor_form_ffi as form, editor_players::TechFilter, editor_seplx, tech_direct as tech, ui14a_direct as tree,
    };

    pub fn rebuild(input: [Vec<i32>; 2], filter: TechFilter, by_epoch: bool) -> Lists {
        use crate::tech_tree::objects::{global_tree, tree_data};
        use ee_sim::tech::tech_ids::epoch_of;
        let name = |t: i32| {
            let id = if filter == TechFilter::Technologies {
                tech::sh_tech_name_id(i64::from(t))
            } else {
                tech::sh_tech_class_name_id(i64::from(t))
            };
            crate::screens::hud_direct::resource_string(id).unwrap_or_default()
        };
        input.map(|mut ids| {
            sort_techs(&mut ids, &|t| Key { epoch: epoch_of(t), name: name(t).to_vec() }, by_epoch);
            let labels = ids
                .iter()
                .map(|&id| {
                    let text = name(id);
                    let text = String::from_utf8_lossy(text);
                    if by_epoch {
                        let epoch = epoch_of(tree_data(global_tree(), id).mID).wrapping_add(1);
                        format!("{epoch}: {text}")
                    } else {
                        text.into_owned()
                    }
                })
                .collect();
            TechList { ids: ids.into(), labels, ..Default::default() }
        })
    }

    pub fn fill(filter: TechFilter, player: u32, by_epoch: bool) -> Lists {
        let ids = editor_seplx::visible_techs(filter, player);
        rebuild(ids, filter, by_epoch)
    }

    pub fn marks(list: &TechList, side: Side, player: u32) -> Vec<usize> {
        if list.selected.is_none() {
            return Vec::new();
        }
        let tree = tech::sh_player_tree(player);
        list.marks(|t, s| {
            let (t, s) = (i64::from(t), i64::from(s));
            match side {
                Side::Enabled => tree::sh_tree_depends(tree, t, s) != 0,
                Side::Disabled => tree::sh_tree_depends(tree, s, tech::sh_tree_data_id(tree, t)) != 0,
            }
        })
    }

    /// The action mutates the world's technology tree and can re-enter the editor via MarkChanged.
    /// Only hold a form lock when reading or publishing the two lists.
    pub fn transfer(shell: usize, side: Side, range: std::ops::RangeInclusive<usize>) {
        let Some((lists, player, filter, by_epoch)) = form::technologies(shell) else { return };
        let source = &lists[side as usize];
        let Some(moving) = source.ids.get(range.clone()).filter(|ids| !ids.is_empty()) else { return };
        let tree = tech::sh_player_tree(player);
        let disable = side == Side::Enabled;
        let mut reached = false;
        for &id in moving {
            tree::sh_tree_set_obsoleted(tree, i64::from(id), disable);
            reached |= tree::sh_tree_epoch_reached(tree, i64::from(id));
        }
        if reached {
            crate::screens::ui15a_direct::sh_tree_mark_player(tree);
        }
        let next = source.neighbor(range, |id| (tree::sh_tree_obsoleted(tree, i64::from(id)) != 0) != disable);
        let other = side.other() as usize;
        let saved = lists[other].selected_id();
        let mut rebuilt = fill(filter, player + 1, by_epoch);
        rebuilt[side as usize].restore(next);
        rebuilt[other].restore(saved);
        form::update_model(shell, |state| state.tech_lists = rebuilt);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn transferred_technologies_keep_the_next_survivor_and_the_other_selection() {
        let mut list = TechList { ids: Arc::from([41, 43, 47, 53, 59]), ..Default::default() };
        assert_eq!(list.neighbor(1..=2, |id| id == 59), Some(59));
        assert_eq!(list.neighbor(3..=4, |id| id == 43), Some(43));
        assert_eq!(list.neighbor(1..=4, |id| id == 41), None);
        assert_eq!(list.neighbor(0..=5, |_| true), None);
        list.restore(Some(47));
        assert_eq!(list.selected, Some(2));
        list.restore(None);
        assert_eq!(list.selected, Some(0));
        list.select(100);
        assert_eq!(list.selected, Some(0));
    }

    #[test]
    fn marks_only_include_visible_dependents_relative_to_the_window() {
        let mut list = TechList { ids: (0..80).collect(), ..Default::default() };
        list.select(40);
        assert_eq!(list.top, 15);
        assert_eq!(list.marks(|t, s| s == 40 && [13, 16, 40, 41].contains(&t)), [1]);
        list.select(0);
        assert_eq!(list.top, 0);
        assert_eq!(list.marks(|t, _| t == 1), [1]);
    }

    #[test]
    fn rebuild_sorts_by_epoch_then_name_as_msvc_sort() {
        // equal keys keep the introsort's order; the names sort bytewise
        let names = |t: i32| -> Key {
            let n: &[u8] = match t % 4 {
                0 => b"Archer",
                1 => b"Zebra",
                2 => b"archer",
                _ => b"Archer",
            };
            Key { epoch: t / 10, name: n.to_vec() }
        };
        let mut v: Vec<i32> = (0..60).rev().collect();
        sort_techs(&mut v, &names, true);
        for w in v.windows(2) {
            let (a, b) = (names(w[0]), names(w[1]));
            assert!(!less(true, &b, &a));
        }
        // the same permutation as the MSVC sort over the ids with the keys' predicate
        let mut ids: Vec<i32> = (0..60).rev().collect();
        ee_sim::units::msvc_sort::sort_by(&mut ids, |a, b| less(true, &names(*a), &names(*b)));
        assert_eq!(v, ids);
        // by name only
        let mut w: Vec<i32> = (0..8).collect();
        sort_techs(&mut w, &names, false);
        assert_eq!(names(w[0]).name, b"Archer");
        assert_eq!(names(w[7]).name, b"archer");
    }
}
