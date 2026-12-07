//! The tech tree's objects read and changed in place (player/tech lane, round 3): a tree, a node and an epoch are
//! their Rust records (ee_sim tech tree_objects.rs makes them), so a pointer to one is its record; the virtual
//! members the original dispatched on the class (an epoch's GetIsObsolete, GetCost, GetBuildTime, LoadMedia and
//! UnloadMedia, its destructor) dispatch here on whether the object has an epoch's lists.

#![allow(clippy::not_unsafe_ptr_arg_deref, clippy::missing_safety_doc)]

use std::ffi::c_void;

use ee_sim::tech::nodes::{
    ee_tech_walk_node, ee_tech_walk_tree, EeTechNodeDataFields, EeTechNodeFields, EeTechNodeOp, EeTechNodeRef,
    EeTechTreeFields, EeTechTreeOp,
};
use ee_sim::tech::tree_objects as to;

use super::host::{ee_gamecpp_tech_epoch_free, ee_gamecpp_tech_host};
use super::load::ee_gamecpp_tech_node_free;
use crate::gamecpp::P;

pub(crate) fn tree_fields(tree: P) -> *mut EeTechTreeFields {
    tree as *mut EeTechTreeFields
}

pub(crate) fn tf<'a>(tree: P) -> &'a mut EeTechTreeFields {
    // SAFETY: a live tree's record
    unsafe { &mut *tree_fields(tree) }
}

pub(crate) fn node_fields(node: P) -> *mut EeTechNodeFields {
    node as *mut EeTechNodeFields
}

pub(crate) fn nf<'a>(node: P) -> &'a mut EeTechNodeFields {
    // SAFETY: a live node's record
    unsafe { &mut *node_fields(node) }
}

/// The node's data record (NULL without data, or for a NULL node).
pub(crate) fn node_data(node: P) -> *mut EeTechNodeDataFields {
    if node == 0 {
        return std::ptr::null_mut();
    }
    nf(node).mData
}

pub(crate) fn nd<'a>(node: P) -> &'a EeTechNodeDataFields {
    // SAFETY: a live node with its data
    unsafe { &*node_data(node) }
}

pub(crate) fn nd_mut<'a>(node: P) -> &'a mut EeTechNodeDataFields {
    // SAFETY: a live node with its data
    unsafe { &mut *node_data(node) }
}

/// The node's tree (`mTree`).
pub(crate) fn tree_of(node: P) -> P {
    nf(node).mTree as P
}

pub(crate) fn set_tree(node: P, tree: P) {
    nf(node).mTree = tree as *mut _;
}

/// The node's button (`mButton`, an `EEButtonObject*`).
pub(crate) fn button(node: P) -> P {
    nf(node).mButton as P
}

/// `EEButtonObject::Get(id)` (NULL past the table).
pub(crate) fn button_get(id: i64) -> P {
    ee_data::db_tables::buttons().at(id as u32 as usize) as P
}

/// `mButton = EEButtonObject::Get(id)`.
pub(crate) fn set_button_id(node: P, id: i32) {
    let b = button_get(id as i64);
    nf(node).mButton = b as *mut _;
}

/// The other node's data and button shared (operator='s pointers).
pub(crate) fn share(node: P, other: P) {
    let (data, button) = {
        let o = nf(other);
        (o.mData, o.mButton)
    };
    let n = nf(node);
    n.mData = data;
    n.mButton = button;
}

/// `mData = new RTSTechTreeNodeData()`.
pub(crate) fn data_new(node: P) {
    nf(node).mData = to::data_new();
}

/// `delete std::exchange(mData, nullptr)`.
pub(crate) fn data_delete(node: P) {
    let d = std::mem::replace(&mut nf(node).mData, std::ptr::null_mut());
    if !d.is_null() {
        // SAFETY: its data the load made (not shared with a live copy: Unload's contract)
        unsafe { to::data_drop(d) };
    }
}

/// `new EETechTreeNode`.
pub(crate) fn node_new() -> P {
    to::node_new(false) as P
}

/// `delete node`: an epoch's nodes and lists, then the node's destructor (its unit media, its classes' buttons),
/// then its memory.
pub(crate) fn node_delete(node: P) {
    if node == 0 {
        return;
    }
    if is_epoch(node) {
        ee_gamecpp_tech_epoch_free(node as *mut c_void);
    }
    ee_gamecpp_tech_node_free(node as *mut c_void, true);
    // SAFETY: a node tree_objects made, unused after
    unsafe { to::node_drop(node_fields(node)) };
}

pub(crate) fn is_epoch(node: P) -> bool {
    // SAFETY: a live node
    unsafe { to::is_epoch(node) }
}

pub(crate) fn node_ref(node: P) -> EeTechNodeRef {
    // SAFETY: a live node
    unsafe { to::node_ref(node) }
}

/// `mEpochs.size()`.
pub(crate) fn epoch_count(tree: P) -> i64 {
    tf(tree).epochs().len() as i64
}

/// `&mEpochs[i]`.
pub(crate) fn epoch_at(tree: P, i: i64) -> P {
    tf(tree).epoch(i).unwrap_or(0)
}

/// `mEpochs.Resize(n)`: new epochs until there are `n`.
pub(crate) fn epochs_resize(tree: P, n: i64) {
    let list = tf(tree).epochs_mut();
    while (list.len() as i64) < n {
        list.push(to::node_new(true) as P);
    }
}

/// `Get(id)`.
pub(crate) fn get(tree: P, id: i32) -> P {
    // SAFETY: a live tree's record
    unsafe { to::tree_get(tree_fields(tree), id) as P }
}

/// The player's tree (`mTechnologies`; 0 without one).
pub(crate) fn player_tree(player: P) -> P {
    // SAFETY: a live player's pointer member
    unsafe { (*ee_sim::world::player_fields::objects_of(player as u64)).mTechnologies.raw() }
}

/// `EETechTreeNode::Walk`: a node's (or an epoch's) operation over its tree.
pub(crate) fn walk(node: P, op: EeTechNodeOp, a: i32, b: bool, unit: P) -> i32 {
    let tree = tree_of(node);
    ee_tech_walk_node(
        tree as *mut c_void,
        ee_gamecpp_tech_host,
        op,
        tree_fields(tree),
        node_ref(node),
        a,
        b,
        unit as *mut c_void,
    )
}

/// `EETechTree::Walk`.
pub(crate) fn tree_walk(tree: P, op: EeTechTreeOp, a: i32, b: i32) -> i32 {
    ee_tech_walk_tree(tree as *mut c_void, ee_gamecpp_tech_host, op, tree_fields(tree), a, b, std::ptr::null_mut())
}

/// The virtual `GetIsAvailable` (an epoch's answer is the walk's too).
pub(crate) fn is_available(node: P) -> bool {
    walk(node, EeTechNodeOp::IsAvailable, 0, false, 0) != 0
}

/// The virtual `GetIsObsolete`: an epoch's flag, a node's walk.
pub fn ee_gamecpp_tech_obj_obsolete(node: *mut c_void) -> bool {
    let n = node as P;
    if is_epoch(n) {
        return nf(n).mIsObsolete;
    }
    walk(n, EeTechNodeOp::IsObsolete, 0, false, 0) != 0
}

/// The virtual `GetCost`: an epoch's or a node's.
pub fn ee_gamecpp_tech_obj_cost(node: *mut c_void, resource: i32, unit_class: i32, scale: f32) -> i32 {
    if is_epoch(node as P) {
        super::host::ee_gamecpp_tech_epoch_get_cost(node, resource, unit_class, scale)
    } else {
        super::host::ee_gamecpp_tech_node_get_cost(node, resource, unit_class, scale)
    }
}

/// The virtual `GetBuildTime`: an epoch's (half for a computer player), a node's data's.
pub fn ee_gamecpp_tech_obj_build_time(node: *mut c_void) -> i32 {
    if is_epoch(node as P) {
        return super::load::ee_gamecpp_tech_epoch_build_time(node);
    }
    nd(node as P).mBuildTime
}

/// The virtual `LoadMedia` (`load`) and `UnloadMedia`: an epoch's (its buildings' unit classes, then its own), a
/// node's walk.
pub fn ee_gamecpp_tech_obj_media(node: *mut c_void, player: *mut c_void, load: bool) {
    let n = node as P;
    match (is_epoch(n), load) {
        (true, true) => super::host::ee_gamecpp_tech_epoch_load_media(node, player),
        (true, false) => super::host::ee_gamecpp_tech_epoch_unload_media(node, player),
        _ => {
            walk(n, EeTechNodeOp::Media, load as i32, false, player as P);
        }
    }
}

/// `GetUnitClass(i)`: the node data's unit class `i`, its default class past the end.
pub(crate) fn unit_class(node: P, i: usize) -> i32 {
    // SAFETY: a live node
    unsafe { to::unit_class(node, i) }
}

/// `GetUnitClass(i)` for the C++.
pub fn ee_gamecpp_tech_obj_unit_class(node: *mut c_void, i: u32) -> i32 {
    unit_class(node as P, i as usize)
}

/// `EETechTree::Get` for the C++ (an `EETechTreeNode*`, or NULL).
pub fn ee_gamecpp_tech_obj_get(tree: *mut c_void, id: i32) -> *mut c_void {
    get(tree as P, id) as *mut c_void
}

/// `~EETechTree`: the saved game's lists, then the epochs in order.
pub fn ee_gamecpp_tech_tree_free(tree: *mut c_void) {
    let t = tf(tree as P);
    t.mSaved = None;
    for epoch in t.take_epochs() {
        node_delete(epoch);
    }
}

// ---- a player's tree (the player's `mTechnologies`: ee_sim tree_objects.rs `TreeBodies`, registered by
// `ee_rust_init`; were EEPlayer.cpp's `new EETechTree`, `delete mTechnologies`, `*mTechnologies = gTechTree`, Load and
// Save)

/// `new EETechTree`: the record allocated (the class has no members of its own) and constructed.
pub(crate) fn player_tree_new() -> usize {
    let tree = Box::into_raw(Box::new(EeTechTreeFields::default()));
    super::load::ee_gamecpp_tech_tree_init(tree as *mut c_void);
    tree as usize
}

/// `delete tree` of a tree [`player_tree_new`] made (0: nothing).
///
/// # Safety
/// `tree` is 0 or a live player tree, unused after.
pub(crate) unsafe fn player_tree_delete(tree: usize) {
    if tree == 0 {
        return;
    }
    ee_gamecpp_tech_tree_free(tree as *mut c_void);
    // SAFETY: the contract: the record player_tree_new boxed
    drop(unsafe { Box::from_raw(tree as *mut EeTechTreeFields) });
}

/// `&gTechTree`, the database's tree (its storage is ee_game's, constructed by the C++ at start; was EETechTree.cpp's
/// `TbGlobalTree`).
pub(crate) fn global_tree() -> P {
    std::ptr::addr_of!(crate::gamecpp::global_objects::gTechTree) as P
}

/// `*tree = gTechTree`.
///
/// # Safety
/// `tree` is a live tree.
pub(crate) unsafe fn player_tree_copy_global(tree: usize) {
    super::load::ee_gamecpp_tech_tree_assign(tree as *mut c_void, global_tree() as *const c_void);
}

/// A saved game's `tree->Load(major, minor, file)` (`load`) or `tree->Save(major, minor, file)`.
///
/// # Safety
/// `tree` is a live tree, `file` a live `FSFile`.
pub(crate) unsafe fn player_tree_file(tree: usize, file: usize, load: bool, major: u32, minor: u32) -> i32 {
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

/// A class's `mUnitType`, `mFamily`.
pub(crate) fn class_type(class: P) -> i64 {
    // SAFETY: a live class
    let t = crate::gamecpp::records::world_read();
    unsafe { ee_sim::world::ClassView::of(&t, class as u64) }.map_or(0, |c| c.unit_type() as i64)
}

pub(crate) fn class_family(class: P) -> i64 {
    // SAFETY: a live class
    let t = crate::gamecpp::records::world_read();
    unsafe { ee_sim::world::ClassView::of(&t, class as u64) }.map_or(0, |c| c.family() as i64)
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
    // SAFETY: a live player
    let t = crate::gamecpp::records::world_read();
    unsafe { ee_sim::world::PlayerView::of(&t, player as u64) }.map_or(0, |p| p.id() as i64)
}

/// The tree's `mCurrentEpoch`.
pub(crate) fn current_epoch(tree: P) -> i64 {
    tf(tree).mCurrentEpoch as i64
}

/// The tree's `mIsLoaded`.
pub(crate) fn is_loaded(tree: P) -> bool {
    tf(tree).mIsLoaded
}

/// The node data's `mKind`.
pub(crate) fn data_kind(node: P) -> i64 {
    nd(node).mKind as i64
}

/// The node's `mIsAllowed`.
pub(crate) fn allowed(node: P) -> bool {
    nf(node).mIsAllowed
}

pub(crate) fn set_allowed(node: P, value: bool) {
    nf(node).mIsAllowed = value;
}
