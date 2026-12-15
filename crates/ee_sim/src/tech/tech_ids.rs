//! The loaded tech store owns the epoch count, names, and node-to-epoch
//! mapping as one catalog. Loading another file replaces the lookup tables
//! before publishing its final block count.

use super::nodes::{fill_from_record, EeTechTreeRecord};
use super::store;
use super::tree::{class_cost_factor, class_costs};
use crate::ids::{TechNodeId, TechTreeId};
use crate::world::unit_class_fields::ButtonHandle;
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
    store::with(|s, _| s.epoch_count())
}

/// `EEIsEpochID`: an epoch's id is its position.
#[cfg(test)]
pub fn is_epoch_id(id: i32) -> bool {
    super::tree::is_epoch_id(id, epoch_count())
}

/// `EETechTreeEpochOf`: an epoch's own id, else the block the node was loaded in, else -1.
pub fn epoch_of(id: i32) -> i32 {
    store::with(|s, _| s.epochs.epoch_of(id))
}

pub use epoch_count as ee_tech_epoch_count;
#[cfg(test)]
pub use epoch_of as ee_tech_epoch_of;

/// One complete file record, read before borrowing the world to publish it.
pub struct DatabaseEntry {
    pub record: EeTechTreeRecord,
    pub classes: Vec<u32>,
    pub button: ButtonHandle,
}

impl store::TechStore {
    /// Count from this database, which can differ from an individual tree's list length.
    pub fn epoch_count(&self) -> i32 {
        self.epochs.count
    }

    /// `EEIsEpochID` in this database: an epoch's id is its position.
    pub fn is_epoch_id(&self, id: i32) -> bool {
        super::tree::is_epoch_id(id, self.epochs.count)
    }

    /// `EETechTreeEpochOf` in this database: an epoch's own id, else the block the node was loaded in, else -1.
    pub fn epoch_of(&self, id: i32) -> i32 {
        self.epochs.epoch_of(id)
    }

    /// Loaded title string, default epoch name, or the game options' random epoch in this database.
    pub fn epoch_title_id(&self, epoch: i32) -> i32 {
        self.epochs.title_id(epoch)
    }

    /// Keep the previous epoch count until the entire file has been read.
    pub fn begin_database(&mut self) {
        self.epochs.node_epochs.clear();
        self.epochs.titles.clear();
    }

    pub fn finish_database(&mut self, tree: TechTreeId, count: i32) {
        self.epochs.count = count;
        let t = self.tree_fields_mut(tree);
        t.mStartEpoch = 0;
        t.mIsLoaded = false;
        t.mEndEpoch = count.wrapping_sub(1);
    }

    /// Allocate before the first file operation on the block, like Epoch::Load.
    pub fn prepare_epoch(&mut self, tree: TechTreeId, index: usize) -> TechNodeId {
        self.grow_epochs(tree, index + 1);
        let epoch = self.tree_fields(tree).epochs()[index];
        let data = self.new_data();
        let fields = self.fields_mut(epoch);
        fields.mData = Some(data);
        fields.mTree = Some(tree);
        epoch
    }

    pub fn prepare_node(&mut self, epoch: TechNodeId) -> TechNodeId {
        let node = self.new_node(false);
        let data = self.new_data();
        let tree = self.fields(epoch).mTree;
        let fields = self.fields_mut(node);
        fields.mData = Some(data);
        fields.mTree = tree;
        node
    }

    pub fn load_database_epoch(&mut self, epoch: TechNodeId, entry: DatabaseEntry) {
        let DatabaseEntry { record, classes, button } = entry;
        let (n, d) = self.node_and_data_mut(epoch).expect("allocated epoch data");
        d.classes.classes = classes;
        fill_from_record(n, &mut d.fields, &record, true);
        n.mButton = button;
        self.epochs.set_title(record.mID, record.mTitleID);
    }

    pub fn load_database_node(&mut self, node: TechNodeId, entry: DatabaseEntry) {
        let DatabaseEntry { record, classes, button } = entry;
        let initial_epoch = self.epochs.epoch_of(record.mID);
        let (n, d) = self.node_and_data_mut(node).expect("allocated node data");
        d.classes.classes = classes;
        fill_from_record(n, &mut d.fields, &record, false);
        let factors = [record.mFactor1, record.mFactor2, record.mFactor3, record.mFactor4];
        let costs = &mut d.classes.costs;
        for (k, &class) in d.classes.classes.iter().enumerate() {
            if !costs.iter().any(|&(key, _)| key == class as i32) {
                let table = class_costs(&d.fields.mCosts, class_cost_factor(k as u32, &factors));
                costs.push((class as i32, table));
            }
        }
        n.mEpoch = initial_epoch;
        n.mButton = button;
    }

    /// The containing file block determines the epoch. Like std::map::insert,
    /// a repeated id leaves the first node in the epoch's ordered list.
    pub fn index_database_node(&mut self, epoch: TechNodeId, epoch_id: i32, node: TechNodeId) {
        let id = self.node_data(node).expect("loaded node").fields.mID;
        self.fields_mut(node).mEpoch = epoch_id;
        self.register_node_epoch(id, epoch_id);
        self.lists_mut(epoch).expect("epoch lists").nodes.entry(id).or_insert(node);
    }

    pub(crate) fn register_node_epoch(&mut self, id: i32, epoch: i32) {
        self.epochs.node_epochs.insert(id, epoch);
    }
}

impl EpochCatalog {
    fn set_title(&mut self, epoch: i32, title: i32) {
        if epoch < 0 {
            return;
        }
        if self.titles.len() <= epoch as usize {
            self.titles.resize(epoch as usize + 1, 0);
        }
        self.titles[epoch as usize] = title;
    }
}

/// Loaded title string, default epoch name, or the game options' random epoch.
pub fn ee_tech_epoch_title_id(epoch: i32) -> i32 {
    store::with(|s, _| s.epoch_title_id(epoch))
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
        assert_eq!(first.tech().epoch_count(), 16);
        assert_eq!(other.tech().epoch_count(), EE_TECH_DEFAULT_EPOCH_COUNT);
        assert_eq!(first.tech().epochs.epoch_of(15), 15);
        assert_eq!(first.tech().epochs.epoch_of(5000), 15);
        assert_eq!(first.tech().epochs.title_id(16), IDS_RANDOM_EPOCH);
        assert_eq!(other.tech().epochs.epoch_of(15), -1);
        assert_eq!(other.tech().epochs.epoch_of(5000), -1);
        assert_eq!(other.tech().epochs.title_id(15), IDS_RANDOM_EPOCH);
    }

    #[test]
    fn database_blocks_own_node_ids_and_keep_the_first_class_cost() {
        let mut s = store::TechStore::default();
        let tree = s.global_tree();
        s.begin_database();
        let epoch = s.prepare_epoch(tree, 3);
        s.load_database_epoch(
            epoch,
            DatabaseEntry {
                record: EeTechTreeRecord { mID: 3, mTitleID: 40003, ..Default::default() },
                classes: vec![],
                button: ButtonHandle::NONE,
            },
        );
        assert_eq!(s.epochs.count, EE_TECH_DEFAULT_EPOCH_COUNT);
        let mut add = || {
            let node = s.prepare_node(epoch);
            s.load_database_node(
                node,
                DatabaseEntry {
                    record: EeTechTreeRecord { mID: 1074, mCost3: 15, mFactor1: 0.5, ..Default::default() },
                    classes: vec![40, 41, 40],
                    button: ButtonHandle::NONE,
                },
            );
            s.index_database_node(epoch, 3, node);
            node
        };
        let first = add();
        let duplicate = add();
        assert_ne!(first, duplicate);
        s.finish_database(tree, 4);
        assert_eq!(s.tree_fields(tree).mEndEpoch, 3);
        assert_eq!(s.epochs.title_id(3), 40003);
        assert_eq!(s.tree_get(tree, 1074), Some(first));
        assert_eq!(s.fields(first).mEpoch, 3);
        let costs = &s.node_data(first).unwrap().classes.costs;
        assert_eq!(costs.len(), 2);
        assert_eq!((costs[0].0, costs[0].1[3]), (40, 15));
        assert_eq!((costs[1].0, costs[1].1[3]), (41, 7));
    }

    #[test]
    fn epochs_and_nodes() {
        assert_eq!(epoch_count(), EE_TECH_DEFAULT_EPOCH_COUNT);
        assert!(is_epoch_id(0) && is_epoch_id(14) && !is_epoch_id(15) && !is_epoch_id(-1));
        assert_eq!(epoch_of(3), 3);
        assert_eq!(epoch_of(1074), -1);
        store::with_mut(|s| s.register_node_epoch(1074, 0));
        store::with_mut(|s| s.register_node_epoch(5080, 4));
        assert_eq!(ee_tech_epoch_of(1074), 0);
        assert_eq!(ee_tech_epoch_of(5080), 4);
        assert_eq!(ee_tech_epoch_title_id(3), 30148);
        store::with_mut(|s| s.epochs.set_title(3, 40003));
        assert_eq!(ee_tech_epoch_title_id(3), 40003);
        assert_eq!(ee_tech_epoch_title_id(15), 30160);
        assert_eq!(ee_tech_epoch_title_id(16), 30161);
        store::with_mut(|s| s.epochs.count = 16);
        assert!(is_epoch_id(15));
        store::with_mut(|s| s.epochs.count = EE_TECH_DEFAULT_EPOCH_COUNT);
        store::with_mut(store::TechStore::begin_database);
        assert_eq!(epoch_of(5080), -1);
        assert_eq!(ee_tech_epoch_title_id(3), 30148);
    }
}
