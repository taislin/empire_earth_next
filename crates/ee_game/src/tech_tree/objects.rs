//! The tech tree's objects read and changed (player/tech lane, round 3; sim-records lane): a tree is its Rust record
//! (an address, for now), a node or an epoch is a [`TechNodeId`] into the world's tech store (ee_sim tech store.rs,
//! made and freed by tree_objects.rs); the virtual members the original dispatched on the class (an epoch's
//! GetIsObsolete, GetCost, GetBuildTime, LoadMedia and UnloadMedia, its destructor) dispatch here on whether the node
//! has an epoch's lists.

use std::ffi::c_void;

use ee_sim::ids::{TechNodeId, TechTreeId};
use ee_sim::tech::nodes::{
    ee_tech_walk_node, ee_tech_walk_tree, EeTechNodeDataFields, EeTechNodeFields, EeTechNodeOp, EeTechTreeFields,
    EeTechTreeOp,
};
use ee_sim::tech::store;
use ee_sim::tech::tree_objects as to;

use super::host::{ee_gamecpp_tech_epoch_free, ee_gamecpp_tech_host};
use super::load::ee_gamecpp_tech_node_free;
use crate::gamecpp::P;

/// The tree a host handle names ([`TechTreeId::to_raw`]; None for 0).
pub(crate) fn tree_id(tree: P) -> Option<TechTreeId> {
    TechTreeId::from_raw(tree as u64)
}

/// The live tree a host handle names.
pub(crate) fn live_tree(tree: P) -> TechTreeId {
    tree_id(tree).expect("a live tech tree")
}

/// Reads a live tree's fields in a short window (no host calls inside `f`).
pub(crate) fn with_tree<R>(tree: P, f: impl FnOnce(&EeTechTreeFields) -> R) -> R {
    store::with_tree(live_tree(tree), f)
}

/// Mutates a live tree's fields in a short window (no host calls inside `f`).
pub(crate) fn with_tree_mut<R>(tree: P, f: impl FnOnce(&mut EeTechTreeFields) -> R) -> R {
    store::with_tree_mut(live_tree(tree), f)
}

/// The node a UI or host handle names ([`TechNodeId::to_raw`]; None for 0).
pub(crate) fn node_of_handle(handle: usize) -> Option<TechNodeId> {
    TechNodeId::from_raw(handle as u64)
}

/// A node's UI or host handle (0: none).
pub(crate) fn handle_of(node: Option<TechNodeId>) -> usize {
    node.map_or(0, |n| n.to_raw() as usize)
}

/// The node a UI or host handle names (the callers pass a live one).
pub(crate) fn live(handle: usize) -> TechNodeId {
    node_of_handle(handle).expect("a live tech node")
}

/// The node's record (a copy).
pub(crate) fn nf(node: TechNodeId) -> EeTechNodeFields {
    store::fields(node)
}

/// Changes the node's record.
pub(crate) fn update<R>(node: TechNodeId, f: impl FnOnce(&mut EeTechNodeFields) -> R) -> R {
    store::update(node, f)
}

/// Whether the node has data.
pub(crate) fn has_data(node: TechNodeId) -> bool {
    nf(node).mData.is_some()
}

/// The node's data's record (a copy; the node has data: the load made it).
pub(crate) fn nd(node: TechNodeId) -> EeTechNodeDataFields {
    store::data_fields(node).expect("a loaded tech node's data")
}

/// Changes the node's data (with its unit classes; the node has data).
pub(crate) fn update_data<R>(node: TechNodeId, f: impl FnOnce(&mut store::TechNodeData) -> R) -> R {
    store::with_mut(|s| f(s.node_data_mut(node).expect("a loaded tech node's data")))
}

/// The node's tree (`mTree`).
pub(crate) fn tree_of(node: TechNodeId) -> P {
    nf(node).mTree.raw()
}

pub(crate) fn set_tree(node: TechNodeId, tree: P) {
    update(node, |n| n.mTree = ee_sim::units::player_objects::TechTreeHandle::from_raw(tree));
}

/// The node's button (`mButton`, an `EEButtonObject*`).
pub(crate) fn button(node: TechNodeId) -> P {
    nf(node).mButton.raw()
}

/// `EEButtonObject::Get(id)` (NULL past the table).
pub(crate) fn button_get(id: i64) -> P {
    ee_data::db_tables::buttons().at(id as u32 as usize) as P
}

/// `mButton = EEButtonObject::Get(id)`.
pub(crate) fn set_button_id(node: TechNodeId, id: i32) {
    let b = button_get(id as i64);
    update(node, |n| n.mButton = ee_sim::world::unit_class_fields::ButtonHandle::from_raw(b));
}

/// The other node's data and button shared (operator='s pointers).
pub(crate) fn share(node: TechNodeId, other: TechNodeId) {
    let o = nf(other);
    update(node, |n| {
        n.mData = o.mData;
        n.mButton = o.mButton;
    });
}

/// `mData = new RTSTechTreeNodeData()`.
pub(crate) fn data_new(node: TechNodeId) {
    to::data_new(node);
}

/// `delete std::exchange(mData, nullptr)` (its data the load made: not shared with a live copy, Unload's contract).
pub(crate) fn data_delete(node: TechNodeId) {
    to::data_delete(node);
}

/// `new EETechTreeNode`.
pub(crate) fn node_new() -> TechNodeId {
    to::node_new(false)
}

/// `delete node`: an epoch's nodes and lists, then the node's destructor (its unit media, its classes' buttons),
/// then the node.
pub(crate) fn node_delete(node: TechNodeId) {
    if is_epoch(node) {
        ee_gamecpp_tech_epoch_free(node);
    }
    ee_gamecpp_tech_node_free(node, true);
    to::node_free(node);
}

pub(crate) fn is_epoch(node: TechNodeId) -> bool {
    to::is_epoch(node)
}

/// `mEpochs.size()`.
pub(crate) fn epoch_count(tree: P) -> i64 {
    with_tree(tree, |t| t.epochs().len() as i64)
}

/// `&mEpochs[i]` (an index on the list).
pub(crate) fn epoch_at(tree: P, i: i64) -> TechNodeId {
    with_tree(tree, |t| t.epoch(i).expect("an epoch on the tree's list"))
}

/// `mEpochs.Resize(n)`: new epochs until there are `n`.
pub(crate) fn epochs_resize(tree: P, n: i64) {
    let tid = live_tree(tree);
    store::with_mut(|s| {
        while (s.tree_fields(tid).epochs().len() as i64) < n {
            let e = s.new_node(true);
            s.tree_fields_mut(tid).epochs_mut().push(e);
        }
    });
}

/// `Get(id)`.
pub(crate) fn get(tree: P, id: i32) -> Option<TechNodeId> {
    store::tree_get(tree_id(tree)?, id)
}

/// `tree->Get(id)->mData` (a copy; the callers ask for the tree's own node, which has data).
#[cfg_attr(test, allow(dead_code))] // the screens' (not built for the tests)
pub(crate) fn tree_data(tree: P, id: i32) -> EeTechNodeDataFields {
    nd(get(tree, id).expect("the tree's tech node"))
}

/// The player's tree (`mTechnologies`; 0 without one).
pub(crate) fn player_tree(player: P) -> P {
    to::player_tree(player)
}

/// `EETechTreeNode::Walk`: a node's (or an epoch's) operation over its tree.
pub(crate) fn walk(node: TechNodeId, op: EeTechNodeOp, a: i32, b: bool, unit: P) -> i32 {
    let tree = tree_of(node);
    ee_tech_walk_node(
        ee_sim::tech::nodes::TechCtx(tree),
        ee_gamecpp_tech_host,
        op,
        live_tree(tree),
        node,
        a,
        b,
        unit as *mut c_void,
    )
}

/// `EETechTree::Walk`.
pub(crate) fn tree_walk(tree: P, op: EeTechTreeOp, a: i32, b: i32) -> i32 {
    ee_tech_walk_tree(
        ee_sim::tech::nodes::TechCtx(tree),
        ee_gamecpp_tech_host,
        op,
        live_tree(tree),
        a,
        b,
        std::ptr::null_mut(),
    )
}

/// The virtual `GetIsAvailable` (an epoch's answer is the walk's too).
pub(crate) fn is_available(node: TechNodeId) -> bool {
    walk(node, EeTechNodeOp::IsAvailable, 0, false, 0) != 0
}

/// The virtual `GetIsObsolete`: an epoch's flag, a node's walk.
pub fn ee_gamecpp_tech_obj_obsolete(node: TechNodeId) -> bool {
    if is_epoch(node) {
        return nf(node).mIsObsolete;
    }
    walk(node, EeTechNodeOp::IsObsolete, 0, false, 0) != 0
}

/// The virtual `GetCost`: an epoch's or a node's.
pub fn ee_gamecpp_tech_obj_cost(node: TechNodeId, resource: i32, unit_class: i32, scale: f32) -> i32 {
    if is_epoch(node) {
        super::host::ee_gamecpp_tech_epoch_get_cost(node, resource, unit_class, scale)
    } else {
        super::host::ee_gamecpp_tech_node_get_cost(node, resource, unit_class, scale)
    }
}

/// The virtual `GetBuildTime`: an epoch's (half for a computer player), a node's data's.
pub fn ee_gamecpp_tech_obj_build_time(node: TechNodeId) -> i32 {
    if is_epoch(node) {
        return super::load::ee_gamecpp_tech_epoch_build_time(node);
    }
    nd(node).mBuildTime
}

/// The virtual `LoadMedia` (`load`) and `UnloadMedia`: an epoch's (its buildings' unit classes, then its own), a
/// node's walk.
pub fn ee_gamecpp_tech_obj_media(node: TechNodeId, player: *mut c_void, load: bool) {
    match (is_epoch(node), load) {
        (true, true) => super::host::ee_gamecpp_tech_epoch_load_media(node, player),
        (true, false) => super::host::ee_gamecpp_tech_epoch_unload_media(node, player),
        _ => {
            walk(node, EeTechNodeOp::Media, load as i32, false, player as P);
        }
    }
}

/// `GetUnitClass(i)`: the node data's unit class `i`, its default class past the end.
pub(crate) fn unit_class(node: TechNodeId, i: usize) -> i32 {
    to::unit_class(node, i)
}

/// `~EETechTree`: the saved game's lists, then the epochs in order.
pub fn ee_gamecpp_tech_tree_free(tree: *mut c_void) {
    let epochs = with_tree_mut(tree as P, |t| {
        t.mSaved = None;
        t.take_epochs()
    });
    for epoch in epochs {
        node_delete(epoch);
    }
}

// ---- a player's tree (the player's `mTechnologies`: ee_sim tree_objects.rs `TreeBodies`, registered by
// `ee_rust_init`; were EEPlayer.cpp's `new EETechTree`, `delete mTechnologies`, `*mTechnologies = gTechTree`, Load and
// Save)

/// `new EETechTree`: a new tree in the world's tech store, constructed.
pub(crate) fn player_tree_new() -> usize {
    let tree = store::new_tree().to_raw() as usize;
    super::load::ee_gamecpp_tech_tree_init(tree as *mut c_void);
    tree
}

/// `delete tree` of a tree [`player_tree_new`] made (0: nothing).
pub(crate) fn player_tree_delete(tree: usize) {
    let Some(id) = tree_id(tree) else {
        return;
    };
    ee_gamecpp_tech_tree_free(tree as *mut c_void);
    store::remove_tree(id);
}

/// The database's global tech tree (`gTechTree`, owned by the world's tech store).
pub(crate) fn global_tree() -> P {
    store::global_tree().to_raw() as P
}

/// `*tree = gTechTree`.
pub(crate) fn player_tree_copy_global(tree: usize) {
    super::load::ee_gamecpp_tech_tree_assign(tree as *mut c_void, global_tree() as *const c_void);
}

/// A saved game's `tree->Load(major, minor, file)` (`load`) or `tree->Save(major, minor, file)`.
pub(crate) fn player_tree_file(tree: usize, file: usize, load: bool, major: u32, minor: u32) -> i32 {
    let (major, minor) = if load { (major, minor) } else { (0, 0) };
    super::load::ee_gamecpp_tech_tree_save(tree as *mut c_void, file as *mut c_void, load, major, minor)
}

/// The saved game's version.
pub(crate) fn save_version() -> (u32, u32) {
    use crate::gamecpp::global_objects::{kSaveGameMajorVersion, kSaveGameMinorVersion};
    (kSaveGameMajorVersion, kSaveGameMinorVersion)
}

// ---- the world's reads the tree's bodies make (were EETechTree.cpp's host cases), through the world views

/// `EEUnitClassCount()`.
pub(crate) fn class_count() -> i64 {
    // SAFETY: a read of the class table
    let t = crate::gamecpp::records::world_read();
    ee_sim::world::ClassView::count(&t) as i64
}

/// `gUnitClassTable[i]` (0: none).
pub(crate) fn class_at(i: i64) -> P {
    // SAFETY: as class_count
    let t = crate::gamecpp::records::world_read();
    usize::try_from(i).ok().and_then(|i| ee_sim::world::ClassView::by_index(&t, i)).map_or(0, |c| c.handle() as P)
}

fn with_class<R>(class: P, f: impl FnOnce(&ee_sim::world::ClassView<'_>) -> R) -> Option<R> {
    let t = crate::gamecpp::records::world_read();
    ee_sim::world::ClassView::of(&t, class as u64).as_ref().map(f)
}

/// A class's `mUnitType`, `mFamily`.
pub(crate) fn class_type(class: P) -> i64 {
    with_class(class, |c| c.unit_type() as i64).unwrap_or(0)
}

pub(crate) fn class_family(class: P) -> i64 {
    with_class(class, |c| c.family() as i64).unwrap_or(0)
}

/// Class `i`'s `mTechnology` (`kTechNone` without the class).
pub(crate) fn class_technology(i: i64) -> i64 {
    // SAFETY: as class_count
    let t = crate::gamecpp::records::world_read();
    usize::try_from(i).ok().and_then(|i| ee_sim::world::ClassView::by_index(&t, i)).map_or(100000, |c| c.technology())
}

/// `gWorld.GetNumPlayers()`.
pub(crate) fn world_players() -> i64 {
    // SAFETY: a read of the world
    let t = crate::gamecpp::records::world_read();
    ee_sim::world::WorldView::global(&t).map_or(0, |w| w.num_players() as i64)
}

/// `gWorld.GetPlayer(i)` (0: none).
pub fn world_player(i: i64) -> P {
    // SAFETY: a read of the world
    let t = crate::gamecpp::records::world_read();
    let w = ee_sim::world::WorldView::global(&t);
    usize::try_from(i).ok().and_then(|i| w?.player(i)).map_or(0, |p| p.handle() as P)
}

/// `gWorld.GetCurrentPlayer()` (0: none).
pub(crate) fn current_player() -> P {
    // SAFETY: a read of the world
    let t = crate::gamecpp::records::world_read();
    ee_sim::world::WorldView::global(&t).and_then(|w| w.current_player()).map_or(0, |p| p.handle() as P)
}

/// A player's `mPlayerID`.
pub(crate) fn player_id(player: P) -> i64 {
    let t = crate::gamecpp::records::world_read();
    { ee_sim::world::PlayerView::of(&t, player as u64) }.map_or(0, |p| p.id() as i64)
}

/// The tree's `mCurrentEpoch`.
pub(crate) fn current_epoch(tree: P) -> i64 {
    with_tree(tree, |t| t.mCurrentEpoch as i64)
}

/// The tree's `mIsLoaded`.
pub(crate) fn is_loaded(tree: P) -> bool {
    with_tree(tree, |t| t.mIsLoaded)
}

/// The node data's `mKind`.
pub(crate) fn data_kind(node: TechNodeId) -> i64 {
    nd(node).mKind as i64
}

/// The node's `mIsAllowed`.
pub(crate) fn allowed(node: TechNodeId) -> bool {
    nf(node).mIsAllowed
}

pub(crate) fn set_allowed(node: TechNodeId, value: bool) {
    update(node, |n| n.mIsAllowed = value);
}
