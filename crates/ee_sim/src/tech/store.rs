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
    pub(super) epochs: tech_ids::EpochCatalog,
    trees: Arena<TechTreeId, EeTechTreeFields>,
    global_tree: Option<TechTreeId>,
    nodes: Arena<TechNodeId, TechNode>,
    data: Arena<TechDataId, TechNodeData>,
}

impl TechStore {
    /// A new tech tree (`EETechTree`).
    pub fn new_tree(&mut self) -> TechTreeId {
        self.trees.insert(EeTechTreeFields::default())
    }
    /// Frees a tech tree.
    pub fn remove_tree(&mut self, id: TechTreeId) -> Option<EeTechTreeFields> {
        self.trees.remove(id)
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

/// Runs `f` on the world's tech store (no host call or other world access inside `f`).
#[track_caller]
pub fn with<R>(f: impl FnOnce(&TechStore) -> R) -> R {
    crate::world::game_hooks::with_world(|w| f(w.tech()))
}

/// Runs `f` on the world's tech store, mutably (no host call or other world access inside `f`).
#[track_caller]
pub fn with_mut<R>(f: impl FnOnce(&mut TechStore) -> R) -> R {
    crate::world::game_hooks::with_world_mut(|w| f(w.tech_mut()))
}

/// A new tech tree in the world's tech store.
#[track_caller]
pub fn new_tree() -> TechTreeId {
    with_mut(TechStore::new_tree)
}

/// Frees a tech tree in the world's tech store.
#[track_caller]
pub fn remove_tree(id: TechTreeId) -> Option<EeTechTreeFields> {
    with_mut(|s| s.remove_tree(id))
}

/// The database's global tech tree (`gTechTree`), allocated on first access.
#[track_caller]
pub fn global_tree() -> TechTreeId {
    if let Some(id) = with(|s| s.global_tree) {
        return id;
    }
    with_mut(TechStore::global_tree)
}

/// Reads a live tech tree's fields.
#[track_caller]
pub fn with_tree<R>(id: TechTreeId, f: impl FnOnce(&EeTechTreeFields) -> R) -> R {
    with(|s| f(s.tree_fields(id)))
}

/// Mutates a live tech tree's fields.
#[track_caller]
pub fn with_tree_mut<R>(id: TechTreeId, f: impl FnOnce(&mut EeTechTreeFields) -> R) -> R {
    with_mut(|s| f(s.tree_fields_mut(id)))
}

/// `EETechTree::Get` on a tree in the world's tech store.
#[track_caller]
pub fn tree_get(tree: TechTreeId, id: i32) -> Option<TechNodeId> {
    with(|s| s.tree_get(tree, id))
}

/// A copy of the node's plain members.
#[track_caller]
pub fn fields(id: TechNodeId) -> EeTechNodeFields {
    with(|s| *s.fields(id))
}

/// A copy of the node's data's plain members (None: no data).
#[track_caller]
pub fn data_fields(id: TechNodeId) -> Option<EeTechNodeDataFields> {
    with(|s| s.node_data(id).map(|d| d.fields))
}

/// Changes the node's plain members.
#[track_caller]
pub fn update<R>(id: TechNodeId, f: impl FnOnce(&mut EeTechNodeFields) -> R) -> R {
    with_mut(|s| f(s.fields_mut(id)))
}

/// Whether the node is an epoch.
#[track_caller]
pub fn is_epoch(id: TechNodeId) -> bool {
    with(|s| s.node(id).is_some_and(TechNode::is_epoch))
}

/// The epoch's nodes, in their map's order (none for a node).
#[track_caller]
pub fn epoch_nodes(epoch: TechNodeId) -> Vec<TechNodeId> {
    with(|s| s.lists(epoch).map_or_else(Vec::new, |l| l.nodes.values().copied().collect()))
}

/// The epoch's node ids, in their map's order (none for a node).
#[track_caller]
pub fn epoch_node_ids(epoch: TechNodeId) -> Vec<i32> {
    with(|s| s.lists(epoch).map_or_else(Vec::new, |l| l.nodes.keys().copied().collect()))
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
