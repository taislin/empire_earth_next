//! The tech tree's objects (player/tech lane, round 3; sim-records lane): the nodes and epochs, their data and an
//! epoch's lists are owned by the world's tech store (store.rs) and named by [`TechNodeId`]; a tree's epoch list
//! (`mEpochs`, was a C++ vector of owners) holds the epochs' ids. `Get` is here: a node's epoch from the id tables
//! (tech_ids.rs), then the epoch itself or one of its nodes.
//!
//! The objects' destructors' world work (media, buttons) is ee_game tech_tree's; this module only makes, finds and
//! frees them.
#![allow(non_snake_case)]
#![allow(clippy::unnecessary_cast)] // c_long is i32 on Windows, i64 on LP64

use crate::ids::{TechNodeId, TechTreeId};
use crate::tech::nodes::{EeTechNodeFields, EeTechTreeFields};
use crate::tech::store::{self, TechNodeData};
use crate::tech::tech_ids;

/// A new node (`epoch`: an epoch, with its lists): the constructors' values, no data, tree or button.
pub fn node_new(epoch: bool) -> TechNodeId {
    store::with_mut(|s| s.new_node(epoch))
}

/// Frees a node (its lists for an epoch; its data stays: `Unload` frees it).
pub fn node_free(n: TechNodeId) {
    store::with_mut(|s| s.remove_node(n));
}

/// The handle of a node passed through an integer host argument ([`TechNodeId::to_raw`]; 0 for none).
pub fn handle(n: Option<TechNodeId>) -> i64 {
    n.map_or(0, |n| n.to_raw() as i64)
}

/// The node an integer host argument names ([`handle`]; None for 0).
pub fn from_handle(h: i64) -> Option<TechNodeId> {
    TechNodeId::from_raw(h as u64)
}

/// Runs `f` mutably on a live node.
pub fn with_node_mut<R>(n: TechNodeId, f: impl FnOnce(&mut EeTechNodeFields) -> R) -> R {
    store::update(n, f)
}

/// Reads fields of a live node.
pub fn with_node<R>(n: TechNodeId, f: impl FnOnce(&EeTechNodeFields) -> R) -> R {
    store::with(|s| f(s.fields(n)))
}

/// Runs `f` mutably on a live tech tree handle ([`TechTreeId::to_raw`]).
pub fn with_tree_mut<R>(t: usize, f: impl FnOnce(&mut EeTechTreeFields) -> R) -> R {
    let id = TechTreeId::from_raw(t as u64).expect("live tech tree");
    store::with_tree_mut(id, f)
}

/// Reads fields of a live tech tree handle ([`TechTreeId::to_raw`]).
pub fn with_tree<R>(t: usize, f: impl FnOnce(&EeTechTreeFields) -> R) -> R {
    let id = TechTreeId::from_raw(t as u64).expect("live tech tree");
    store::with_tree(id, f)
}

/// Reads a node's data, if it has some.
pub fn with_node_data<R>(n: TechNodeId, f: impl FnOnce(&TechNodeData) -> R) -> Option<R> {
    store::with(|s| s.node_data(n).map(f))
}

/// Whether the object is an epoch (`EETechTreeEpoch`).
pub fn is_epoch(n: TechNodeId) -> bool {
    store::is_epoch(n)
}

/// A new node data record for the node (`mData = new RTSTechTreeNodeData()`: zeroed, no class table).
pub fn data_new(n: TechNodeId) {
    store::with_mut(|s| {
        let d = s.new_data();
        s.fields_mut(n).mData = Some(d);
    });
}

/// `delete std::exchange(mData, nullptr)`: the node's data (with its class table) freed.
pub fn data_delete(n: TechNodeId) {
    store::with_mut(|s| {
        if let Some(d) = s.fields_mut(n).mData.take() {
            s.remove_data(d);
        }
    });
}

impl EeTechTreeFields {
    /// `mEpochs`: the epochs, in order.
    pub fn epochs(&self) -> &[TechNodeId] {
        self.mEpochs.as_deref().map_or(&[], |v| v.as_slice())
    }
    /// The epoch list to change (made on first use).
    pub fn epochs_mut(&mut self) -> &mut Vec<TechNodeId> {
        self.mEpochs.get_or_insert_with(Box::default)
    }
    /// `&mEpochs[i]` (None past the list).
    pub fn epoch(&self, i: i64) -> Option<TechNodeId> {
        usize::try_from(i).ok().and_then(|i| self.epochs().get(i).copied())
    }
    /// The epoch list taken out of the tree (its destructor frees the epochs, in order).
    pub fn take_epochs(&mut self) -> Vec<TechNodeId> {
        self.mEpochs.take().map_or_else(Vec::new, |v| *v)
    }
    /// `EETechTree::Get`: the node (or epoch) of an id in its epoch (`EETechTreeEpochOf`), or None.
    pub fn get(&self, id: i32) -> Option<TechNodeId> {
        crate::world::game_hooks::with_world(|w| {
            let epoch = tech_ids::epoch_of_in(&w.tech_node_epochs, id);
            let e = self.epoch(epoch as i64)?;
            let s = w.tech();
            if s.node_data(e).is_some_and(|d| d.fields.mID == id) {
                Some(e)
            } else {
                s.lists(e)?.nodes.get(&id).copied()
            }
        })
    }
}

/// A tree's integer handle (the tree bodies' and the walks' argument: its id's `to_raw`; 0 for none).
pub fn tree_raw(tree: Option<TechTreeId>) -> usize {
    tree.map_or(0, |t| t.to_raw() as usize)
}

/// [`EeTechTreeFields::get`] of a tree by its handle ([`TechTreeId::to_raw`]; None for 0).
pub fn tree_get(t: usize, id: i32) -> Option<TechNodeId> {
    let tid = TechTreeId::from_raw(t as u64)?;
    store::tree_get(tid, id)
}

/// The player's tree (`mTechnologies`; 0 for no player or no tree).
pub fn player_tree(player: usize) -> usize {
    if player == 0 {
        return 0;
    }
    crate::units::rec::with_player_ref(player as u64, |p| tree_raw(p.objects.mTechnologies)).unwrap_or(0)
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
pub fn walk_node(n: TechNodeId, op: crate::tech::nodes::EeTechNodeOp, a: i32, b: bool, unit: usize) -> i32 {
    let Some(f) = host() else { return 0 };
    let Some(tid) = with_node(n, |nf| nf.mTree) else { return 0 };
    let t_raw = tid.to_raw() as usize;
    crate::tech::nodes::ee_tech_walk_node(
        crate::tech::nodes::TechCtx(t_raw),
        f,
        op,
        tid,
        n,
        a,
        b,
        core::ptr::with_exposed_provenance_mut(unit),
    )
}

/// `epoch->EpochWalk(op, a, b, unit)` over its tree (0 without the layout).
pub fn walk_epoch(e: TechNodeId, op: crate::tech::nodes::EeTechEpochOp, a: i32, b: bool, unit: usize) -> i32 {
    let Some(f) = host() else { return 0 };
    let Some(tid) = with_node(e, |nf| nf.mTree) else { return 0 };
    let t_raw = tid.to_raw() as usize;
    crate::tech::nodes::ee_tech_walk_epoch(
        crate::tech::nodes::TechCtx(t_raw),
        f,
        op,
        tid,
        e,
        a,
        b,
        core::ptr::with_exposed_provenance_mut(unit),
    )
}

/// `tree->Walk(op, a, b, unit)`.
pub fn walk_tree(t: usize, op: crate::tech::nodes::EeTechTreeOp, a: i32, b: i32, unit: usize) -> i32 {
    let Some(f) = host() else { return 0 };
    let Some(tid) = TechTreeId::from_raw(t as u64) else { return 0 };
    crate::tech::nodes::ee_tech_walk_tree(
        crate::tech::nodes::TechCtx(t),
        f,
        op,
        tid,
        a,
        b,
        core::ptr::with_exposed_provenance_mut(unit),
    )
}

/// The virtual `GetIsObsolete`: an epoch's flag, a node's walk.
pub fn is_obsolete(n: TechNodeId) -> bool {
    if is_epoch(n) {
        return with_node(n, |nf| nf.mIsObsolete);
    }
    walk_node(n, crate::tech::nodes::EeTechNodeOp::IsObsolete, 0, false, 0) != 0
}

/// `GetUnitClass(i)`: the data's unit class `i`, its default class past the end (0 without data).
pub fn unit_class(n: TechNodeId, i: usize) -> i32 {
    with_node_data(n, |d| d.unit_class(i)).unwrap_or(0)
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
    fn a_tree_finds_its_epochs_and_nodes() {
        let n = node_new(false);
        let e = node_new(true);
        assert!(!is_epoch(n) && is_epoch(e));
        data_new(e);
        store::with_mut(|s| {
            s.node_data_mut(e).unwrap().fields.mID = 3;
            s.lists_mut(e).unwrap().nodes.insert(2, n);
        });
        let mut t = EeTechTreeFields::default();
        t.epochs_mut().extend([e, e, e, e]);
        assert_eq!(t.get(3), Some(e));
        assert_eq!(t.get(2), Some(n));
        assert_eq!(t.get(1), None);
        data_delete(e);
        assert!(with_node(e, |f| f.mData.is_none()));
        node_free(n);
        node_free(e);
    }

    #[test]
    fn a_tree_s_epochs() {
        let e = node_new(true);
        let mut t = EeTechTreeFields::default();
        assert_eq!(t.epochs().len(), 0);
        assert_eq!(t.epoch(0), None);
        t.epochs_mut().push(e);
        assert_eq!((t.epochs().len(), t.epoch(0), t.epoch(1), t.epoch(-1)), (1, Some(e), None, None));
        assert_eq!(t.take_epochs(), vec![e]);
        assert!(t.mEpochs.is_none());
        node_free(e);
    }
}
