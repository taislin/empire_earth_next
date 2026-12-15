//! The tech tree's nodes, epochs and node data as owned Rust data in the [`crate::World`] (the sim-records lane):
//! a node (an epoch is a node with [`EpochLists`]) is a [`TechNodeId`] into [`TechStore::nodes`], its data a
//! [`TechDataId`] into [`TechStore::data`] (shared by a tree's copies, freed by `Unload`). The store outlives a game
//! (`gTechTree` is loaded once at start): [`crate::World::clear`] leaves it alone; nodes and data go when their
//! tree frees them.
//!
//! The walks reach the store in short windows ([`with`], [`with_mut`]): a host call into ee_game may re-enter the
//! world, so no borrow of the store lives across one.

use std::collections::BTreeMap;

use crate::arena::Arena;
use crate::ids::{TechDataId, TechNodeId, TechTreeId};
use crate::tech::nodes::{EeTechNodeDataFields, EeTechNodeFields, EeTechTreeFields};
use crate::tech::tech_ids;

/// An epoch's containers: its nodes by id (in the map's order) and the unit classes whose media LoadMedia loaded.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct EpochLists {
    pub nodes: BTreeMap<i32, TechNodeId>,
    pub loaded: Vec<i32>,
}

/// A node or an epoch: its plain members and, for an epoch, its lists.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TechNode {
    pub fields: EeTechNodeFields,
    /// an epoch's nodes and loaded unit classes (None: a node)
    pub lists: Option<EpochLists>,
}

impl TechNode {
    /// Whether the object is an epoch (`EETechTreeEpoch`).
    pub fn is_epoch(&self) -> bool {
        self.lists.is_some()
    }
}

/// A node's unit classes and their cost tables (the original's `mUnitClasses` vector and `mClassCosts` map of the
/// node data, shared by the nodes the data is shared with).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct EeTechClassTable {
    /// the unit classes, in the file's order (`GetUnitClass`, `Contains`)
    pub classes: Vec<u32>,
    /// per unit class (the map's key, the class as a `long`; an insert of a key already there is dropped) its seven
    /// costs; a node copy's destructor clears them (the original's `ClearClassCosts` on the shared map)
    pub costs: Vec<(i32, [i32; 7])>,
}

/// `RTSTechTreeNodeData`: the record copied from the tech tree file and its unit classes.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct TechNodeData {
    pub fields: EeTechNodeDataFields,
    pub classes: EeTechClassTable,
}

impl TechNodeData {
    /// The unit classes (`mUnitClasses`).
    pub fn unit_classes(&self) -> &[u32] {
        &self.classes.classes
    }
    /// The class's cost table (`mClassCosts[class]` when it has one).
    pub fn class_costs(&self, class: i32) -> Option<&[i32; 7]> {
        self.classes.costs.iter().find(|(k, _)| *k == class).map(|(_, c)| c)
    }
    /// `GetNumUnitClasses`: the unit class count.
    pub fn class_count(&self) -> u32 {
        self.unit_classes().len() as u32
    }
    /// `Contains`: whether the unit class is one of the data's (compared as the list's `unsigned long`).
    pub fn contains_class(&self, class: i32) -> bool {
        self.unit_classes().contains(&(class as u32))
    }
    /// `GetUnitClass(i)`: unit class `i`, the default class past the end.
    pub fn unit_class(&self, i: usize) -> i32 {
        self.unit_classes().get(i).map_or(self.fields.mDefaultUnitClass, |&c| c as i32)
    }
}

/// Every tech tree, node, epoch and node data of the game.
#[derive(Debug, Default)]
pub struct TechStore {
    /// One immutable version for each open builder operation. Database reloads
    /// detach the old catalog only when a reader still holds it.
    pub(crate) civ: std::sync::Arc<super::civ::CivTables>,
    /// Database records referenced by researched-event IDs. These outlive
    /// individual trees, save loads and World::clear just like the epoch catalog.
    pub(crate) events: crate::scenario::event::EvTable,
    pub(super) epochs: tech_ids::EpochCatalog,
    trees: Arena<TechTreeId, EeTechTreeFields>,
    global_tree: Option<TechTreeId>,
    nodes: Arena<TechNodeId, TechNode>,
    data: Arena<TechDataId, TechNodeData>,
}

impl TechStore {
    pub fn civ_tables(&self) -> &std::sync::Arc<super::civ::CivTables> {
        &self.civ
    }

    pub(crate) fn civ_mut(&mut self) -> &mut super::civ::CivTables {
        std::sync::Arc::make_mut(&mut self.civ)
    }

    /// A new tech tree (`EETechTree`).
    pub fn new_tree(&mut self) -> TechTreeId {
        self.trees.insert(EeTechTreeFields::default())
    }
    /// Frees a tech tree.
    pub fn remove_tree(&mut self, id: TechTreeId) -> Option<EeTechTreeFields> {
        self.trees.remove(id)
    }
    /// The database's global tech tree, when already allocated.
    pub fn existing_global_tree(&self) -> Option<TechTreeId> {
        self.global_tree
    }
    /// The database's global tech tree (`gTechTree`), allocated on first access.
    pub fn global_tree(&mut self) -> TechTreeId {
        *self.global_tree.get_or_insert_with(|| self.trees.insert(EeTechTreeFields::default()))
    }
    pub fn tree(&self, id: TechTreeId) -> Option<&EeTechTreeFields> {
        self.trees.get(id)
    }
    pub fn tree_mut(&mut self, id: TechTreeId) -> Option<&mut EeTechTreeFields> {
        self.trees.get_mut(id)
    }
    /// The tree's fields (panics on a freed tree: a stale id is a bug).
    pub fn tree_fields(&self, id: TechTreeId) -> &EeTechTreeFields {
        self.trees.get(id).expect("live tech tree")
    }
    pub fn tree_fields_mut(&mut self, id: TechTreeId) -> &mut EeTechTreeFields {
        self.trees.get_mut(id).expect("live tech tree")
    }
    /// GetNodeIDs enumerates the lookup keys in epoch order, never the epoch nodes.
    pub fn node_keys(&self, tree: TechTreeId, epoch: Option<i32>) -> impl Iterator<Item = i32> + '_ {
        self.tree_fields(tree)
            .epochs()
            .iter()
            .enumerate()
            .filter(move |(i, _)| epoch.is_none_or(|index| usize::try_from(index) == Ok(*i)))
            .filter_map(move |(_, &node)| self.lists(node))
            .flat_map(|lists| lists.nodes.keys().copied())
    }

    /// Lua lists technologies from the requested epoch back to the first.
    /// Reverse only the epochs, preserving each epoch's ascending node keys.
    pub fn node_keys_through(&self, tree: TechTreeId, last: i32) -> impl Iterator<Item = i32> + '_ {
        let count = usize::try_from(last).map_or(0, |i| i + 1);
        self.tree_fields(tree)
            .epochs()
            .iter()
            .take(count)
            .rev()
            .filter_map(|id| self.lists(*id))
            .flat_map(|lists| lists.nodes.keys().copied())
    }

    /// Resolve a technology using this store's epoch catalogue.
    pub fn tree_get(&self, tree: TechTreeId, id: i32) -> Option<TechNodeId> {
        self.tree_get_in_epoch(tree, id, self.epochs.epoch_of(id))
    }

    /// `EETechTree::Get` for a tree in this store: the node (or epoch) of `node_id` in `epoch`, or `None`.
    pub fn tree_get_in_epoch(&self, tree: TechTreeId, node_id: i32, epoch: i32) -> Option<TechNodeId> {
        let e = self.trees.get(tree)?.epoch(epoch as i64)?;
        if self.node_data(e).is_some_and(|d| d.fields.mID == node_id) {
            Some(e)
        } else {
            self.lists(e)?.nodes.get(&node_id).copied()
        }
    }
    /// A new node (`epoch`: an epoch, with its lists): the constructors' values, no data, tree or button.
    pub fn new_node(&mut self, epoch: bool) -> TechNodeId {
        let fields = crate::tech::nodes::node_fields_new();
        self.nodes.insert(TechNode { fields, lists: epoch.then(EpochLists::default) })
    }
    /// Frees a node (its lists for an epoch; its data stays: `Unload` frees it).
    pub fn remove_node(&mut self, id: TechNodeId) -> Option<TechNode> {
        self.nodes.remove(id)
    }
    pub fn node(&self, id: TechNodeId) -> Option<&TechNode> {
        self.nodes.get(id)
    }
    pub fn node_mut(&mut self, id: TechNodeId) -> Option<&mut TechNode> {
        self.nodes.get_mut(id)
    }
    /// The node's plain members (panics on a freed node: a stale id is a bug).
    pub fn fields(&self, id: TechNodeId) -> &EeTechNodeFields {
        &self.nodes.get(id).expect("live tech node").fields
    }
    pub fn fields_mut(&mut self, id: TechNodeId) -> &mut EeTechNodeFields {
        &mut self.nodes.get_mut(id).expect("live tech node").fields
    }
    /// An epoch's lists (None: a node, or no such node).
    pub fn lists(&self, id: TechNodeId) -> Option<&EpochLists> {
        self.nodes.get(id)?.lists.as_ref()
    }
    pub fn lists_mut(&mut self, id: TechNodeId) -> Option<&mut EpochLists> {
        self.nodes.get_mut(id)?.lists.as_mut()
    }
    /// The epoch's nodes, in their map's order (none for a node).
    pub fn epoch_nodes(&self, epoch: TechNodeId) -> Vec<TechNodeId> {
        self.lists(epoch).map_or_else(Vec::new, |l| l.nodes.values().copied().collect())
    }
    /// A new node data record (`new RTSTechTreeNodeData()`: zeroed, no unit classes).
    pub fn new_data(&mut self) -> TechDataId {
        self.data.insert(TechNodeData::default())
    }
    /// `delete mData`.
    pub fn remove_data(&mut self, id: TechDataId) -> Option<TechNodeData> {
        self.data.remove(id)
    }
    pub fn data(&self, id: TechDataId) -> Option<&TechNodeData> {
        self.data.get(id)
    }
    pub fn data_mut(&mut self, id: TechDataId) -> Option<&mut TechNodeData> {
        self.data.get_mut(id)
    }
    /// The node's data (None: no data, or no such node).
    pub fn node_data(&self, id: TechNodeId) -> Option<&TechNodeData> {
        self.data.get(self.nodes.get(id)?.fields.mData?)
    }
    /// Resolve both the event and its effect against this node's database.
    /// A missing slot can use a fallback, while an invalid key remains invalid.
    pub(crate) fn research_step(
        &self,
        node: TechNodeId,
        index: Option<usize>,
        missing_key: Option<u32>,
    ) -> (usize, Option<crate::scenario::event::EventStep>) {
        let data = self.node_data(node).expect("a loaded tech node's data");
        self.events.event_step(data.fields.mResearchedEvent, index, missing_key)
    }

    pub fn node_data_mut(&mut self, id: TechNodeId) -> Option<&mut TechNodeData> {
        let d = self.nodes.get(id)?.fields.mData?;
        self.data.get_mut(d)
    }
    /// The node's plain members and its data's together, mutably (None: no data).
    pub fn node_and_data_mut(&mut self, id: TechNodeId) -> Option<(&mut EeTechNodeFields, &mut TechNodeData)> {
        let node = self.nodes.get_mut(id)?;
        let d = self.data.get_mut(node.fields.mData?)?;
        Some((&mut node.fields, d))
    }
    /// The live node count (the tests).
    pub fn node_count(&self) -> usize {
        self.nodes.len()
    }
    /// The live node data count (the tests).
    pub fn data_count(&self) -> usize {
        self.data.len()
    }
}

/// Read the technology tables and their owning world together. Use the borrowed
/// world for dependent lookups and defer callbacks until after this read.
#[track_caller]
pub fn with<R>(f: impl FnOnce(&TechStore, &crate::World) -> R) -> R {
    crate::world::game_hooks::with_world(|w| f(w.tech(), w))
}

/// Runs `f` on the world's tech store, mutably (no host call or other world access inside `f`).
#[track_caller]
pub fn with_mut<R>(f: impl FnOnce(&mut TechStore) -> R) -> R {
    crate::world::game_hooks::with_world_mut(|w| f(w.tech_mut()))
}

/// A new tech tree in the world's tech store.
#[cfg(test)]
#[track_caller]
pub fn new_tree() -> TechTreeId {
    with_mut(TechStore::new_tree)
}

/// Frees a tech tree in the world's tech store.
#[cfg(test)]
#[track_caller]
pub fn remove_tree(id: TechTreeId) -> Option<EeTechTreeFields> {
    with_mut(|s| s.remove_tree(id))
}

/// Reads a live tech tree's fields.
#[cfg(test)]
#[track_caller]
pub fn with_tree<R>(id: TechTreeId, f: impl FnOnce(&EeTechTreeFields) -> R) -> R {
    with(|s, _| f(s.tree_fields(id)))
}

/// Mutates a live tech tree's fields.
#[cfg(test)]
#[track_caller]
pub fn with_tree_mut<R>(id: TechTreeId, f: impl FnOnce(&mut EeTechTreeFields) -> R) -> R {
    with_mut(|s| f(s.tree_fields_mut(id)))
}

/// `EETechTree::Get` on a tree in the world's tech store.
#[track_caller]
pub fn tree_get(tree: TechTreeId, id: i32) -> Option<TechNodeId> {
    with(|s, _| s.tree_get(tree, id))
}

/// A copy of the node's plain members.
#[track_caller]
pub fn fields(id: TechNodeId) -> EeTechNodeFields {
    with(|s, _| *s.fields(id))
}

/// A copy of the node's data's plain members (None: no data).
#[track_caller]
pub fn data_fields(id: TechNodeId) -> Option<EeTechNodeDataFields> {
    with(|s, _| s.node_data(id).map(|d| d.fields))
}

/// A node with these members and data in the world's store (the tests' fixtures).
#[cfg(test)]
pub(crate) fn test_node(fields: EeTechNodeFields, data: Option<EeTechNodeDataFields>, epoch: bool) -> TechNodeId {
    with_mut(|s| {
        let n = s.new_node(epoch);
        let d = data.map(|d| {
            let id = s.new_data();
            s.data_mut(id).unwrap().fields = d;
            id
        });
        *s.fields_mut(n) = EeTechNodeFields { mData: d, ..fields };
        n
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn research_uses_the_node_owner_and_only_falls_back_for_missing_slots() {
        use crate::scenario::event::{EeScenarioEvEffect, EeScenarioEvent, EvTable};
        let mut store = TechStore::default();
        let node = store.new_node(false);
        let data = store.new_data();
        store.fields_mut(node).mData = Some(data);
        store.data_mut(data).unwrap().fields.mResearchedEvent = 1;
        store.events = EvTable::from_records(
            vec![EeScenarioEvent::default(), EeScenarioEvent { mID: 1, mNumEffects: 3, effects: vec![0, -1] }],
            vec![EeScenarioEvEffect { mNewUnitClass: 42, ..Default::default() }],
        );
        assert_eq!(store.research_step(node, None, None).0, 3);
        let effect = |i, fallback| {
            store.research_step(node, Some(i), fallback).1.and_then(|s| s.effect).map(|e| e.mNewUnitClass)
        };
        assert_eq!(effect(0, None), Some(42));
        assert_eq!(effect(1, Some(0)), None);
        assert_eq!(effect(2, None), None);
        assert_eq!(effect(2, Some(0)), Some(42));
    }

    #[test]
    fn tech_lists_reverse_epochs_only_and_retain_repeated_keys() {
        let mut store = TechStore::default();
        let tree = store.new_tree();
        for keys in [[20, 10], [40, 20]] {
            let epoch = store.new_node(true);
            store.tree_fields_mut(tree).epochs_mut().push(epoch);
            for key in keys {
                let node = store.new_node(false);
                store.lists_mut(epoch).unwrap().nodes.insert(key, node);
            }
        }
        let through = |last| store.node_keys_through(tree, last).collect::<Vec<_>>();
        assert!(through(-1).is_empty());
        assert_eq!(through(0), [10, 20]);
        assert_eq!(through(i32::MAX), [20, 40, 10, 20]);
        assert_eq!(store.node_keys(tree, None).collect::<Vec<_>>(), [10, 20, 20, 40]);
    }

    #[test]
    fn lookup_uses_the_supplied_store_and_tree() {
        let mut store = TechStore::default();
        let tree = store.new_tree();
        let other = store.new_tree();
        let epoch = store.new_node(true);
        let data = store.new_data();
        store.data_mut(data).unwrap().fields.mID = 0;
        store.fields_mut(epoch).mData = Some(data);
        store.tree_fields_mut(tree).epochs_mut().push(epoch);
        assert_eq!(store.tree_get(tree, 0), Some(epoch));
        assert_eq!(store.tree_get(other, 0), None);
        assert_eq!(store.tree_get(tree, -1), None);
    }

    #[test]
    fn nodes_epochs_and_data_are_made_and_freed() {
        let mut s = TechStore::default();
        let n = s.new_node(false);
        let e = s.new_node(true);
        assert!(!s.node(n).unwrap().is_epoch() && s.node(e).unwrap().is_epoch());
        assert!(s.fields(n).mIsAllowed && s.fields(n).mObsoleteEpoch == 14 && s.fields(n).mData.is_none());
        let d = s.new_data();
        s.data_mut(d).unwrap().fields.mID = 3;
        s.fields_mut(e).mData = Some(d);
        s.lists_mut(e).unwrap().nodes.insert(2, n);
        assert_eq!(s.node_data(e).map(|d| d.fields.mID), Some(3));
        assert!(s.node_data(n).is_none());
        assert!(s.remove_data(d).is_some());
        assert!(s.node_data(e).is_none());
        assert!(s.remove_node(n).is_some() && s.remove_node(e).is_some());
        assert!(s.node(n).is_none() && s.node_count() == 0 && s.data_count() == 0);
    }

    #[test]
    fn a_data_s_unit_classes_and_costs() {
        let mut d = TechNodeData::default();
        d.fields.mDefaultUnitClass = 9;
        d.classes.classes = vec![4, 5];
        d.classes.costs.push((5, [1; 7]));
        assert_eq!((d.unit_class(0), d.unit_class(1), d.unit_class(2)), (4, 5, 9));
        assert!(d.contains_class(4) && !d.contains_class(9));
        assert_eq!(d.class_costs(5), Some(&[1; 7]));
        assert_eq!(d.class_costs(4), None);
        assert_eq!(d.class_count(), 2);
    }
}
