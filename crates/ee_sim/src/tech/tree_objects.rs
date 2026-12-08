//! The tech tree's objects as Rust's (player/tech lane, round 3): the nodes and epochs ([`EeTechNodeFields`], which
//! `EETechTreeNode` and `EETechTreeEpoch` derive from without members of their own), their data
//! ([`EeTechNodeDataFields`], `RTSTechTreeNodeData`), a tree's epoch list (`mEpochs`, was a C++ vector of owners) and
//! an epoch's nodes by id and loaded unit classes (`mLists`, were a `std::map` and a `std::vector`). `Get` is here: a
//! node's epoch from the id tables (tech_ids.rs), then the epoch itself or one of its nodes.
//!
//! The objects' destructors' world work (media, buttons) is ee_game tech_tree's; this module only makes, finds and
//! frees memory.
#![allow(non_snake_case)]
#![allow(clippy::unnecessary_cast)] // c_long is i32 on Windows, i64 on LP64
#![allow(clippy::missing_safety_doc)]

use std::collections::BTreeMap;

use crate::tech::nodes::{node_fields_new, EeTechNodeDataFields, EeTechNodeFields, EeTechNodeRef, EeTechTreeFields};
use crate::tech::tech_ids;

/// An epoch's containers: its nodes by id (in the map's order) and the unit classes whose media LoadMedia loaded.
#[derive(Default)]
pub struct EeTechEpochLists {
    pub nodes: BTreeMap<i32, usize>,
    pub loaded: Vec<i32>,
}

/// A new node (`epoch`: an epoch, with its lists): the constructors' values, no data, tree or button.
pub fn node_new(epoch: bool) -> *mut EeTechNodeFields {
    let mut n = node_fields_new();
    if epoch {
        n.mLists = Box::into_raw(Box::<EeTechEpochLists>::default()) as usize;
    }
    Box::into_raw(Box::new(n))
}

/// Frees a node's memory (its lists for an epoch; its data stays: `Unload` frees it).
///
/// # Safety
/// `n` is a node [`node_new`] made, unused after.
pub unsafe fn node_drop(n: *mut EeTechNodeFields) {
    let n = Box::from_raw(n);
    if n.mLists != 0 {
        drop(Box::from_raw(core::ptr::with_exposed_provenance_mut::<EeTechEpochLists>(n.mLists)));
    }
}

/// The node an `EETechTreeNode*` is (its record is the object).
pub fn node(n: usize) -> *mut EeTechNodeFields {
    core::ptr::with_exposed_provenance_mut(n)
}

/// Runs `f` mutably on a live node handle.
pub fn with_node_mut<R>(n: usize, f: impl FnOnce(&mut EeTechNodeFields) -> R) -> R {
    f(crate::world::unit_arrays::mut_at(node(n) as usize))
}

/// Reads fields of a live node handle.
pub fn with_node<R>(n: usize, f: impl FnOnce(&EeTechNodeFields) -> R) -> R {
    with_node_mut(n, |nf| f(nf))
}

/// Runs `f` mutably on a live tech tree handle.
pub fn with_tree_mut<R>(t: usize, f: impl FnOnce(&mut EeTechTreeFields) -> R) -> R {
    f(crate::world::unit_arrays::mut_at(t))
}

/// Reads fields of a live node's data record, if non-null.
pub fn with_node_data<R>(n: usize, f: impl FnOnce(&EeTechNodeDataFields) -> R) -> Option<R> {
    let d = with_node(n, |nf| nf.mData);
    if d.is_null() {
        return None;
    }
    Some(f(crate::world::view::Record::<EeTechNodeDataFields>::at_offset(d as usize, 0).get()))
}

/// Whether the object is an epoch (`EETechTreeEpoch`).
pub fn is_epoch(n: usize) -> bool {
    with_node(n, |nf| nf.mLists != 0)
}

/// The node as the walks take it.
pub fn node_ref(n: usize) -> EeTechNodeRef {
    EeTechNodeRef { obj: core::ptr::with_exposed_provenance_mut(n), node: node(n), data: with_node(n, |nf| nf.mData) }
}

/// An epoch's lists (no other borrow of them lives while this one is used).
///
/// # Safety
/// `e` is a live epoch.
pub unsafe fn lists<'a>(e: usize) -> &'a mut EeTechEpochLists {
    &mut *core::ptr::with_exposed_provenance_mut::<EeTechEpochLists>((*node(e)).mLists)
}

/// A new node data record (`new RTSTechTreeNodeData()`: zeroed, no class table).
pub fn data_new() -> *mut EeTechNodeDataFields {
    Box::into_raw(Box::default())
}

/// `delete mData`: its class table, then the record.
///
/// # Safety
/// `d` is a record [`data_new`] made, unused after.
pub unsafe fn data_drop(d: *mut EeTechNodeDataFields) {
    (*d).free_class_table();
    drop(Box::from_raw(d));
}

impl EeTechTreeFields {
    /// `mEpochs`: the epochs' addresses, in order.
    pub fn epochs(&self) -> &[usize] {
        self.mEpochs.as_deref().map_or(&[], |v| v.as_slice())
    }
    /// The epoch list to change (made on first use).
    pub fn epochs_mut(&mut self) -> &mut Vec<usize> {
        self.mEpochs.get_or_insert_with(Box::default)
    }
    /// `&mEpochs[i]` (None past the list).
    pub fn epoch(&self, i: i64) -> Option<usize> {
        usize::try_from(i).ok().and_then(|i| self.epochs().get(i).copied())
    }
    /// The epoch list taken out of the tree (its destructor frees the epochs, in order).
    pub fn take_epochs(&mut self) -> Vec<usize> {
        self.mEpochs.take().map_or_else(Vec::new, |v| *v)
    }
    /// `EETechTree::Get`: the node (or epoch) of an id in its epoch (`EETechTreeEpochOf`), or NULL.
    pub fn get(&self, id: i32) -> *mut EeTechNodeFields {
        let Some(e) = self.epoch(tech_ids::epoch_of(id as i32) as i64) else {
            return std::ptr::null_mut();
        };
        let found = if with_node_data(e, |d| d.mID == id).unwrap_or(false) {
            e
        } else {
            let m_lists = with_node(e, |nf| nf.mLists);
            crate::world::view::Record::<EeTechEpochLists>::at_offset(m_lists, 0)
                .get()
                .nodes
                .get(&id)
                .copied()
                .unwrap_or(0)
        };
        node(found)
    }
}

/// [`EeTechTreeFields::get`] of a tree by its handle (an `EETechTree*`; returns null for 0).
pub fn tree_get(t: usize, id: i32) -> *mut EeTechNodeFields {
    if t == 0 {
        return std::ptr::null_mut();
    }
    with_tree_mut(t, |tree| tree.get(id))
}

/// The player's tree (`mTechnologies`; 0 for no player or no tree).
pub fn player_tree(player: usize) -> usize {
    if player == 0 {
        return 0;
    }
    crate::units::rec::with_player_ref(player as u64, |p| p.objects.mTechnologies.raw()).unwrap_or(0)
}

/// `gWorld.mPlayers[i]` (0 off the slots or for an empty one).
pub fn world_player(i: i64) -> usize {
    let t = crate::scenario::world_views::token();
    let w = crate::world::WorldView::global(&t);
    usize::try_from(i).ok().and_then(|i| w?.player(i)).map_or(0, |p| p.handle() as usize)
}

/// The tree's walks' host (`&EETechHost`, registered via `game_hooks`).
fn host() -> Option<crate::tech::nodes::EeTechHostFn> {
    crate::world::game_hooks::tech_host()
}

/// `node->Walk(op, a, b, unit)` over its tree (0 without the layout).
pub fn walk_node(n: usize, op: crate::tech::nodes::EeTechNodeOp, a: i32, b: bool, unit: usize) -> i32 {
    let Some(f) = host() else { return 0 };
    let t = with_node(n, |nf| nf.mTree.cast::<EeTechTreeFields>());
    crate::tech::nodes::ee_tech_walk_node(
        t.cast(),
        f,
        op,
        t,
        node_ref(n),
        a,
        b,
        core::ptr::with_exposed_provenance_mut(unit),
    )
}

/// `epoch->EpochWalk(op, a, b, unit)` over its tree (0 without the layout).
pub fn walk_epoch(e: usize, op: crate::tech::nodes::EeTechEpochOp, a: i32, b: bool, unit: usize) -> i32 {
    let Some(f) = host() else { return 0 };
    let t = with_node(e, |nf| nf.mTree.cast::<EeTechTreeFields>());
    crate::tech::nodes::ee_tech_walk_epoch(
        t.cast(),
        f,
        op,
        t,
        node_ref(e),
        a,
        b,
        core::ptr::with_exposed_provenance_mut(unit),
    )
}

/// `tree->Walk(op, a, b, unit)`.
pub fn walk_tree(t: usize, op: crate::tech::nodes::EeTechTreeOp, a: i32, b: i32, unit: usize) -> i32 {
    let Some(f) = host() else { return 0 };
    crate::tech::nodes::ee_tech_walk_tree(
        core::ptr::with_exposed_provenance_mut(t),
        f,
        op,
        core::ptr::with_exposed_provenance_mut(t),
        a,
        b,
        core::ptr::with_exposed_provenance_mut(unit),
    )
}

/// The virtual `GetIsObsolete`: an epoch's flag, a node's walk.
pub fn is_obsolete(n: usize) -> bool {
    if is_epoch(n) {
        return with_node(n, |nf| nf.mIsObsolete);
    }
    walk_node(n, crate::tech::nodes::EeTechNodeOp::IsObsolete, 0, false, 0) != 0
}

/// `GetUnitClass(i)`: the data's unit class `i`, its default class past the end (0 without data).
pub fn unit_class(n: usize, i: usize) -> i32 {
    with_node_data(n, |d| d.unit_classes().get(i).map_or(d.mDefaultUnitClass, |&c| c as i32)).unwrap_or(0)
}

/// A player's tree's bodies, ee_game's (tech_tree load.rs, objects.rs: ee_sim cannot call ee_game); ee_game registers
/// them at start (`ee_rust_init`). The player's tree slot (`mTechnologies`) is Rust's: [`TreeBodies::new`] makes
/// every player tree and [`TreeBodies::delete`] frees it (C++ never `new`s or `delete`s one; `gTechTree` is C++'s).
pub struct TreeBodies {
    /// `new EETechTree`: a tree record allocated and constructed (every epoch, the prehistoric one current)
    pub new: fn() -> usize,
    /// `delete tree` (0: nothing): the destructor, then the record freed
    pub delete: fn(usize),
    /// `*tree = gTechTree`
    pub copy_global: fn(usize),
    /// `tree->Load(major, minor, file)` (`load`) or `tree->Save(major, minor, file)` of a saved game's `FSFile`
    pub file: fn(usize, usize, bool, u32, u32) -> i32,
    /// the saved game's version (`kSaveGameMajorVersion`, `kSaveGameMinorVersion`)
    pub save_version: fn() -> (u32, u32),
}

static TREE_BODIES: std::sync::OnceLock<TreeBodies> = std::sync::OnceLock::new();

/// Registers the player trees' bodies (once).
pub fn register_tree_bodies(bodies: TreeBodies) {
    let _ = TREE_BODIES.set(bodies);
}

/// The registered player trees' bodies (None: not registered, the tests).
pub fn tree_bodies() -> Option<&'static TreeBodies> {
    TREE_BODIES.get()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_node_and_an_epoch_are_made_and_freed() {
        let n = node_new(false);
        let e = node_new(true);
        // SAFETY: the two new nodes
        unsafe {
            assert!(!is_epoch(n as usize) && is_epoch(e as usize));
            assert!((*n).mIsAllowed && (*n).mObsoleteEpoch == 14 && (*n).mData.is_null());
            let d = data_new();
            (*d).mID = 3;
            (*e).mData = d;
            lists(e as usize).nodes.insert(2, n as usize);
            let mut t = EeTechTreeFields::default();
            t.epochs_mut().extend([0, e as usize, e as usize, e as usize]);
            assert_eq!(t.get(3), e);
            assert_eq!(t.get(2), n);
            assert!(t.get(1).is_null());
            data_drop(d);
            node_drop(n);
            node_drop(e);
        }
    }

    #[test]
    fn a_tree_s_epochs() {
        let mut t = EeTechTreeFields::default();
        assert_eq!(t.epochs().len(), 0);
        assert_eq!(t.epoch(0), None);
        t.epochs_mut().push(7);
        assert_eq!((t.epochs().len(), t.epoch(0), t.epoch(1), t.epoch(-1)), (1, Some(7), None, None));
        assert_eq!(t.take_epochs(), vec![7]);
        assert!(t.mEpochs.is_none());
    }
}
