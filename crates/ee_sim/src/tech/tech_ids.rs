//! The loaded tech store owns the epoch count, names, and node-to-epoch
//! mapping as one catalog. Loading another file replaces the lookup tables
//! before publishing its final block count.

use super::store;
use std::collections::BTreeMap;

/// The original's epoch count (`kTechEpochAll`).
pub const EE_TECH_DEFAULT_EPOCH_COUNT: i32 = 15;

const IDS_EPOCH_NAME_FIRST: i32 = 30145;
const IDS_RANDOM_EPOCH: i32 = 30160;

#[derive(Debug)]
pub(super) struct EpochCatalog {
    pub(super) count: i32,
    node_epochs: BTreeMap<i32, i32>,
    titles: Vec<i32>,
}

impl Default for EpochCatalog {
    fn default() -> Self {
        Self { count: EE_TECH_DEFAULT_EPOCH_COUNT, node_epochs: BTreeMap::new(), titles: Vec::new() }
    }
}

impl EpochCatalog {
    pub(super) fn epoch_of(&self, id: i32) -> i32 {
        if super::tree::is_epoch_id(id, self.count) {
            return id;
        }
        self.node_epochs.get(&id).copied().unwrap_or(-1)
    }

    fn title_id(&self, epoch: i32) -> i32 {
        if super::tree::is_epoch_id(epoch, self.count) {
            if let Some(&title) = self.titles.get(epoch as usize).filter(|&&title| title != 0) {
                return title;
            }
        }
        if epoch == self.count {
            return IDS_RANDOM_EPOCH;
        }
        IDS_EPOCH_NAME_FIRST.wrapping_add(epoch)
    }
}

/// `EEEpochCount()`.
pub fn epoch_count() -> i32 {
    store::with(|s| s.epochs.count)
}

/// `EEIsEpochID`: an epoch's id is its position.
pub fn is_epoch_id(id: i32) -> bool {
    super::tree::is_epoch_id(id, epoch_count())
}

/// `EETechTreeEpochOf`: an epoch's own id, else the block the node was loaded in, else -1.
pub fn epoch_of(id: i32) -> i32 {
    store::with(|s| s.epochs.epoch_of(id))
}

pub use epoch_count as ee_tech_epoch_count;
pub use epoch_of as ee_tech_epoch_of;

/// Sets the epoch count (the tech tree file's block count, `EETechTree::Load`).
pub fn ee_tech_set_epoch_count(count: i32) {
    store::with_mut(|s| s.epochs.count = count);
}

/// A new file clears the names and nodes. The previous count stays in effect until load completes.
pub fn ee_tech_clear_node_epochs() {
    store::with_mut(|s| {
        s.epochs.node_epochs.clear();
        s.epochs.titles.clear();
    });
}

/// Records gTechTree's epoch title string (`EETechTreeEpoch::Load`).
pub fn ee_tech_set_epoch_title(epoch: i32, title: i32) {
    if epoch < 0 {
        return;
    }
    store::with_mut(|s| {
        let t = &mut s.epochs.titles;
        if t.len() <= epoch as usize {
            t.resize(epoch as usize + 1, 0);
        }
        t[epoch as usize] = title;
    });
}

/// Loaded title string, default epoch name, or the game options' random epoch.
pub fn ee_tech_epoch_title_id(epoch: i32) -> i32 {
    store::with(|s| s.epochs.title_id(epoch))
}

/// Records the epoch block a node was loaded in (`EERegisterTechNode`).
pub fn ee_tech_register_node(id: i32, epoch: i32) {
    store::with_mut(|s| {
        s.epochs.node_epochs.insert(id, epoch);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn each_world_keeps_its_database_across_game_resets() {
        let mut first = crate::World::new();
        let other = crate::World::new();
        first.tech_mut().epochs.count = 16;
        first.tech_mut().epochs.node_epochs.insert(5000, 15);
        first.clear();
        assert_eq!(first.tech().epochs.epoch_of(15), 15);
        assert_eq!(first.tech().epochs.epoch_of(5000), 15);
        assert_eq!(first.tech().epochs.title_id(16), IDS_RANDOM_EPOCH);
        assert_eq!(other.tech().epochs.epoch_of(15), -1);
        assert_eq!(other.tech().epochs.epoch_of(5000), -1);
        assert_eq!(other.tech().epochs.title_id(15), IDS_RANDOM_EPOCH);
    }

    #[test]
    fn epochs_and_nodes() {
        assert_eq!(epoch_count(), EE_TECH_DEFAULT_EPOCH_COUNT);
        assert!(is_epoch_id(0) && is_epoch_id(14) && !is_epoch_id(15) && !is_epoch_id(-1));
        assert_eq!(epoch_of(3), 3);
        assert_eq!(epoch_of(1074), -1);
        ee_tech_register_node(1074, 0);
        ee_tech_register_node(5080, 4);
        assert_eq!(ee_tech_epoch_of(1074), 0);
        assert_eq!(ee_tech_epoch_of(5080), 4);
        assert_eq!(ee_tech_epoch_title_id(3), 30148);
        ee_tech_set_epoch_title(3, 40003);
        assert_eq!(ee_tech_epoch_title_id(3), 40003);
        assert_eq!(ee_tech_epoch_title_id(15), 30160);
        assert_eq!(ee_tech_epoch_title_id(16), 30161);
        ee_tech_set_epoch_count(16);
        assert!(is_epoch_id(15));
        ee_tech_set_epoch_count(EE_TECH_DEFAULT_EPOCH_COUNT);
        ee_tech_clear_node_epochs();
        assert_eq!(epoch_of(5080), -1);
        assert_eq!(ee_tech_epoch_title_id(3), 30148);
    }
}
