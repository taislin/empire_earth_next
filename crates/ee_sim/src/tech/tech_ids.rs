//! The tech ids' two tables (were EETechTree.cpp's `gEpochCount` and `sNodeEpochs`): the epoch count, which the
//! tech tree file sets when `gTechTree` loads (15, the original's, until then), and the epoch each node id was
//! loaded in (`EETechTreeEpochOf`: an epoch's own id, a node's block; -1 for none). ee/EETechTreeTechID.h reads
//! them inline.
//!
//! Written once per database load on the loading thread; read from every thread (the physics, the AI, the
//! interface), so behind a lock.

use std::collections::BTreeMap;
use std::sync::atomic::{AtomicI32, Ordering};

/// The original's epoch count (`kTechEpochAll`).
pub const EE_TECH_DEFAULT_EPOCH_COUNT: i32 = 15;

static EPOCH_COUNT: AtomicI32 = AtomicI32::new(EE_TECH_DEFAULT_EPOCH_COUNT);

/// `IDS_EPOCH_NAME_FIRST` (ee/EEStringIDs.h): "Prehistoric Age", then one per epoch
const IDS_EPOCH_NAME_FIRST: i32 = 30145;
/// `IDS_RANDOM_EPOCH`: the game options' random start epoch
const IDS_RANDOM_EPOCH: i32 = 30160;

/// `EEEpochCount()`.
pub fn epoch_count() -> i32 {
    EPOCH_COUNT.load(Ordering::Relaxed)
}

/// `EEIsEpochID`: an epoch's id is its position.
pub fn is_epoch_id(id: i32) -> bool {
    id >= 0 && id < epoch_count()
}

/// `EETechTreeEpochOf` using an already-borrowed `World::tech_node_epochs` map.
pub(crate) fn epoch_of_in(node_epochs: &BTreeMap<i32, i32>, id: i32) -> i32 {
    if is_epoch_id(id) {
        return id;
    }
    node_epochs.get(&id).copied().unwrap_or(-1)
}

/// `EETechTreeEpochOf`: an epoch's own id, else the block the node was loaded in, else -1.
pub fn epoch_of(id: i32) -> i32 {
    if is_epoch_id(id) {
        return id;
    }
    crate::world::game_hooks::with_world(|w| w.tech_node_epochs.get(&id).copied().unwrap_or(-1))
}

/// The epoch count (`gEpochCount`).
pub fn ee_tech_epoch_count() -> i32 {
    epoch_count()
}

/// Sets the epoch count (the tech tree file's block count, `EETechTree::Load`).
pub fn ee_tech_set_epoch_count(count: i32) {
    EPOCH_COUNT.store(count, Ordering::Relaxed);
}

/// The epoch of a tech id ([`epoch_of`]).
pub fn ee_tech_epoch_of(id: i32) -> i32 {
    epoch_of(id)
}

/// Forgets every node's epoch and every epoch's title (a new tech tree file).
pub fn ee_tech_clear_node_epochs() {
    crate::world::game_hooks::with_world_mut(|w| {
        w.tech_node_epochs.clear();
        w.tech_titles.clear();
    });
}

/// Records gTechTree's epoch `epoch`'s title string (the file's record, `EETechTreeEpoch::Load`).
pub fn ee_tech_set_epoch_title(epoch: i32, title: i32) {
    if epoch < 0 {
        return;
    }
    crate::world::game_hooks::with_world_mut(|w| {
        let t = &mut w.tech_titles;
        if t.len() <= epoch as usize {
            t.resize(epoch as usize + 1, 0);
        }
        t[epoch as usize] = title;
    });
}

/// `EEEpochTitleID`: the epoch's title string ("Bronze Age"; epochs.yaml), else the epoch's default name; for the
/// epoch count, the game options' "Random Epoch".
pub fn ee_tech_epoch_title_id(epoch: i32) -> i32 {
    if is_epoch_id(epoch) {
        let title = crate::world::game_hooks::with_world(|w| w.tech_titles.get(epoch as usize).copied().unwrap_or(0));
        if title != 0 {
            return title;
        }
    }
    if epoch == epoch_count() {
        return IDS_RANDOM_EPOCH;
    }
    IDS_EPOCH_NAME_FIRST.wrapping_add(epoch)
}

/// Records the epoch block a node was loaded in (`EERegisterTechNode`).
pub fn ee_tech_register_node(id: i32, epoch: i32) {
    crate::world::game_hooks::with_world_mut(|w| {
        w.tech_node_epochs.insert(id, epoch);
    });
}

#[cfg(test)]
mod tests {
    use super::*;

    // one test: the tables are the process's (other tests read the default count)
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
