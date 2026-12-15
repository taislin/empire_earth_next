//! The tech tree's objects read and changed (player/tech lane, round 3; sim-records lane): a tree is its Rust record
//! (an address, for now), a node or an epoch is a [`TechNodeId`] into the world's tech store (ee_sim tech store.rs,
//! made and freed by tree_objects.rs); the virtual members the original dispatched on the class (an epoch's
//! GetIsObsolete, GetCost, GetBuildTime, LoadMedia and UnloadMedia, its destructor) dispatch here on whether the node
//! has an epoch's lists.

use std::ffi::c_void;
use std::panic::Location;

use ee_sim::ids::{TechNodeId, TechTreeId};
use ee_sim::tech::nodes::{EeTechNodeDataFields, EeTechNodeFields, EeTechTreeFields};
use ee_sim::tech::tree_objects as to;

use crate::gamecpp::P;

#[track_caller]
pub(super) fn owner_cell() -> &'static crate::sim_world::WorldCell {
    crate::sim_world::WorldScope::with_current(|scope| scope.owner.expect("live tech world"))
}

#[track_caller]
pub(super) fn read_tech<R>(f: impl FnOnce(&ee_sim::World) -> R) -> R {
    let caller = Location::caller();
    owner_cell().inspect(caller, f)
}

#[track_caller]
pub(super) fn write_tech<R>(f: impl FnOnce(&mut ee_sim::World) -> R) -> R {
    let caller = Location::caller();
    owner_cell().update(caller, f)
}

/// The tree a host handle names ([`TechTreeId::to_raw`]; None for 0).
pub(crate) fn tree_id(tree: P) -> Option<TechTreeId> {
    TechTreeId::from_raw(tree as u64)
}

/// The live tree a host handle names.
pub(crate) fn live_tree(tree: P) -> TechTreeId {
    tree_id(tree).expect("a live tech tree")
}

/// Reads a live tree's fields in a short window (no host calls inside `f`).
#[track_caller]
pub(crate) fn with_tree<R>(tree: P, f: impl FnOnce(&EeTechTreeFields) -> R) -> R {
    let id = live_tree(tree);
    read_tech(|w| f(w.tech().tree_fields(id)))
}

/// Mutates a live tree's fields in a short window (no host calls inside `f`).
#[allow(dead_code)]
#[track_caller]
pub(crate) fn with_tree_mut<R>(tree: P, f: impl FnOnce(&mut EeTechTreeFields) -> R) -> R {
    let id = live_tree(tree);
    write_tech(|w| f(w.tech_mut().tree_fields_mut(id)))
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
#[cfg(not(test))]
pub(crate) fn live(handle: usize) -> TechNodeId {
    node_of_handle(handle).expect("a live tech node")
}

/// The node's record (a copy).
#[track_caller]
pub(crate) fn nf(node: TechNodeId) -> EeTechNodeFields {
    read_tech(|w| *w.tech().fields(node))
}

/// Whether the node has data.
pub(crate) fn has_data(node: TechNodeId) -> bool {
    nf(node).mData.is_some()
}

/// The node's data's record (a copy; the node has data: the load made it).
#[track_caller]
pub(crate) fn nd(node: TechNodeId) -> EeTechNodeDataFields {
    read_tech(|w| w.tech().node_data(node).expect("a loaded tech node's data").fields)
}

/// The node's tree (`mTree`).
pub(crate) fn tree_of(node: TechNodeId) -> P {
    to::tree_raw(nf(node).mTree)
}

/// The research command's icon.
#[cfg(not(test))]
pub(crate) fn button(node: TechNodeId) -> P {
    nf(node).mButton.raw()
}

pub(crate) fn is_epoch(node: TechNodeId) -> bool {
    read_tech(|w| w.tech().node(node).is_some_and(ee_sim::tech::store::TechNode::is_epoch))
}

/// `Get(id)`.
pub(crate) fn get(tree: P, id: i32) -> Option<TechNodeId> {
    let tree = tree_id(tree)?;
    read_tech(|w| w.tech().tree_get(tree, id))
}

/// `tree->Get(id)->mData` (a copy; the callers ask for the tree's own node, which has data).
#[cfg_attr(test, allow(dead_code))] // the screens' (not built for the tests)
pub(crate) fn tree_data(tree: P, id: i32) -> EeTechNodeDataFields {
    nd(get(tree, id).expect("the tree's tech node"))
}

/// The player's tree (`mTechnologies`; 0 without one).
pub(crate) fn player_tree(player: P) -> P {
    if player == 0 {
        return 0;
    }
    read_tech(|w| {
        w.player_id_of_addr(player).and_then(|id| w.player(id)).map_or(0, |p| to::tree_raw(p.objects.mTechnologies))
    })
}

/// The virtual `GetIsAvailable` (an epoch's answer is the walk's too).
#[cfg(not(test))]
pub(crate) fn is_available(node: TechNodeId) -> bool {
    read_tech(|w| w.tech().is_available(node))
}

/// The virtual `GetCost`: an epoch's or a node's.
pub fn ee_gamecpp_tech_obj_cost(node: TechNodeId, resource: i32, unit_class: i32, scale: f32) -> i32 {
    read_tech(|world| ee_sim::tech::pricing::PreparedCost::in_world(world, node, unit_class)).resource(resource, scale)
}

/// The virtual `LoadMedia` (`load`) and `UnloadMedia`: an epoch's (its buildings' unit classes, then its own), a
/// node's walk.
pub fn ee_gamecpp_tech_obj_media(node: TechNodeId, player: *mut c_void, load: bool) {
    match (is_epoch(node), load) {
        (true, true) => super::host::ee_gamecpp_tech_epoch_load_media(node, player),
        (_, false) => {
            #[cfg(not(test))]
            to::unload_media_in(owner_cell(), node, player as P);
            #[cfg(test)]
            let _ = player;
        }
        _ => {
            if let Some(walk) = ee_sim::tech::nodes::TreeWalk::of_node_in_owner(&super::host::Game, owner_cell(), node)
            {
                walk.node_media(node, player as P, true);
            }
        }
    }
}

/// `GetUnitClass(i)`: the node data's unit class `i`, its default class past the end.
#[cfg(not(test))]
pub(crate) fn unit_class(node: TechNodeId, i: usize) -> i32 {
    read_tech(|w| w.tech().node_data(node).map_or(0, |d| d.unit_class(i)))
}

/// The database's global tech tree (`gTechTree`, owned by the world's tech store).
#[cfg(not(test))]
pub(crate) fn global_tree() -> P {
    let id =
        read_tech(|w| w.tech().existing_global_tree()).unwrap_or_else(|| write_tech(|w| w.tech_mut().global_tree()));
    id.to_raw() as P
}

/// The saved game's version.
#[cfg(not(test))]
pub(crate) fn save_version() -> (u32, u32) {
    use crate::gamecpp::global_objects::{kSaveGameMajorVersion, kSaveGameMinorVersion};
    (kSaveGameMajorVersion, kSaveGameMinorVersion)
}

// ---- the world's reads the tree's bodies make (were EETechTree.cpp's host cases), through the world views

/// `gUnitClassTable[i]` (0: none).
pub(crate) fn class_at(i: i64) -> P {
    usize::try_from(i)
        .ok()
        .and_then(ee_sim::units::rec::ClassRef::at)
        .and_then(|key| read_tech(|w| key.resolve(w).map(|c| c.as_handle() as P)))
        .unwrap_or(0)
}

#[cfg(not(test))]
pub(crate) fn class_type(class: P) -> i64 {
    read_tech(|w| {
        ee_sim::units::rec::ClassRef::Handle(class as u64).resolve(w).map_or(0, |c| i64::from(c.fields.mUnitType))
    })
}

/// `gWorld.GetPlayer(i)` (0: none).
pub fn world_player(i: i64) -> P {
    crate::gamecpp::records::PublishedWorld::capture().at(i)
}

/// A player's `mPlayerID`.
pub(crate) fn player_id(player: P) -> i64 {
    if player == 0 {
        return 0;
    }
    read_tech(|w| w.player_by_handle(player as u64).map_or(0, |p| i64::from(p.raw_id())))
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
    write_tech(|w| w.tech_mut().fields_mut(node).mIsAllowed = value);
}

#[cfg(not(test))]
pub(crate) fn node_build_time(node: TechNodeId) -> i64 {
    read_tech(|world| to::build_time(world, node)) as i64
}

#[cfg(not(test))]
pub(crate) fn tree_depends(tree: TechTreeId, pair: (i32, i32)) -> bool {
    read_tech(|world| {
        let s = world.tech();
        let node = s.tree_get(tree, pair.0).expect("the tree's tech node");
        s.node_depends_on(tree, node, pair.1)
    })
}
