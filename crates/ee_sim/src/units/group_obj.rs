//! The unit groups as Rust objects (the groups lane, round 1): `EEGroup` and its three kinds, `EESavedGroup` (a
//! hot-key group), `EESelectedGroup` (a player's selection) and `EEActiveGroup` (the group a command acts on), with
//! their path requests (`EEGroupPathRequest`) and clusters (`EEGroupCluster`). Was EEGroup.cpp, EESavedGroup.cpp,
//! EESelectedGroup.cpp and EEActiveGroup.cpp (0x1ebc47..0x20a3c0).
//!
//! A group is one Rust allocation headed by [`EeUnitsGroup`], the members the C++ reads in place (the player, the
//! formation, the kind flags, the selection's saved group and change time, the active group's goal and plain
//! record); `EEGroup` and its kinds are C++ names for it (ee/EEPlayer.h: no data of their own, every member one call
//! here). The rest (the units, the type counts, the path requests, the destinations) is Rust's only. The original's
//! virtuals dispatch on [`GroupKind`]; a virtual call inside a body is the kind's, as it was.
//!
//! The bodies run over [`GroupHost`]: the units' reads, their reference counts and the world's C++ (the formation,
//! the path manager, the continent manager, the user interface, the map's outlines); the game's host is
//! group_host.rs. Units, formations, paths and players are handles (their addresses).

#![allow(non_snake_case)]
// `c_long` and `c_ulong` are 32 bits on Windows and 64 elsewhere: the casts are needed there
#![allow(clippy::unnecessary_cast)]

use crate::formations::units::{self as formations, FormationSource};
use crate::units::ag_fields::EeUnitsActiveGroupFields;
use crate::units::msvc_sort;
use crate::units::player::PlayerMutation;
use crate::units::save_prim::SaveIo;
use crate::world::game_hooks::SharedWorld;
use crate::world::group::Groups;
use crate::world::group::{Group, GroupKind};
use crate::world::state::World;
use std::collections::BTreeMap;

/// Opaque handle marker for unit groups stored in [`crate::world::group::Groups`].
///
/// Group handles carry packed generational [`crate::ids::GroupId`] keys (`GroupId::to_raw()`);
/// they are never dereferenced as memory addresses.
pub struct EeUnitsGroup {
    _private: (),
}

/// A group path request (`EEGroupPathRequest`): the path manager's request (referenced), the ids of the units that
/// follow it, the units' flags (zero but for a loaded request) and a word (0 but for a loaded request).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct PathRequest {
    pub path: u64,
    pub unit_ids: Vec<i32>,
    pub flags_player: i32,
    pub flags: [u8; 17],
    pub l30: i32,
}

/// A cluster `MakeClusters` splits units into (`EEGroupCluster`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Cluster {
    pub units: Vec<u64>,
    pub flags: [u8; 17],
    /// `mBounds` (`U2DRectangle<long>`): bottom, left, right, top
    pub bottom: i64,
    pub left: i64,
    pub right: i64,
    pub top: i64,
    pub continent: u16,
    /// 1: units near each other; 2: flyers by continent; 3: land buildings by continent
    pub kind: i32,
}

/// A group handle (packed generational [`crate::ids::GroupId`]).
pub type G = *mut EeUnitsGroup;

fn raw_of(g: G) -> u64 {
    g as usize as u64
}

fn live_group(world: &mut World, group: G) -> &mut Group {
    world.groups_mut().get_raw_mut(raw_of(group)).expect("live group handle")
}

fn group_in(world: &World, g: G) -> &Group {
    world.groups().get_raw(raw_of(g)).expect("live group handle")
}

/// Returns the owning player handle of group `g` in `w` (0 if none/stale).
pub fn player_of_in(w: &World, g: u64) -> u64 {
    w.groups().get_raw(g).map_or(0, |gr| gr.player)
}

/// Returns the formation handle of group `g` in `w` (0 if none/stale).
pub fn formation_of_in(w: &World, g: u64) -> u64 {
    w.groups().get_raw(g).map_or(0, |gr| gr.formation)
}

/// Command markers use the formation and effects table of the same world.
pub fn marker_assets(
    world: &World,
    group: u64,
) -> (i32, std::sync::Arc<crate::world::graphic_effects::GraphicEffects>) {
    let gr = world.groups().get_raw(group).expect("live group handle");
    (formations::formation_fields_in(world, gr.formation).mType, world.shared.graphic_effects.clone())
}

struct SelectedFormation;

impl super::player::PlayerQuery for SelectedFormation {
    type Output = i32;

    fn read(self, world: &World, player: u64) -> i32 {
        let group = world.player_by_handle(player).expect("current player").objects.mSelectedGroup.raw();
        let selected = world.groups().get_raw(group as u64).expect("live group handle");
        formations::formation_fields_in(world, selected.formation).mType
    }
}

/// The local menu displays the player's selection, not the network selection.
pub fn selected_formation_type(player: u64) -> i32 {
    use super::player::PlayerQuery;
    SelectedFormation.query(player)
}

/// Returns `mKindFlags` of group `g` (0 if none/stale).
pub fn kind_flags_of(world: &World, g: u64) -> i32 {
    world.groups().get_raw(g).map_or(0, |gr| gr.kind_flags)
}

/// Returns the active group's owned goal handle (0 if none/stale).
pub fn goal_of(world: &World, g: u64) -> u64 {
    world.groups().get_raw(g).map_or(0, |gr| gr.goal)
}

#[cfg(test)]
pub(crate) fn set_goal_raw(g: u64, goal: u64) {
    GroupOrder { group: g, goal: Some(goal), ..Default::default() }.apply();
}

/// Returns a selection's saved-group handle (0 if none/stale).
pub fn saved_group_of(world: &World, g: u64) -> u64 {
    world.groups().get_raw(g).map_or(0, |gr| gr.saved_group)
}

/// Sets a selection's saved-group handle via `h`.
pub fn set_saved_group_in<H: GroupHost>(h: &H, g: u64, saved: u64) {
    apply_group_mutation(h, SelectionChange { group: g, saved: Some(saved), ..Default::default() });
}

/// Sets a selection's saved-group handle.
pub fn set_saved_group(g: u64, saved: u64) {
    SelectionChange { group: g, saved: Some(saved), ..Default::default() }.apply();
}

/// Returns a selection's last change timestamp (0 if none/stale).
pub fn change_time_of(world: &World, g: u64) -> i32 {
    world.groups().get_raw(g).map_or(0, |gr| gr.change_time)
}

/// Returns whether a selection needs sorting (`mNeedsSort`).
pub fn needs_sort_of(world: &World, g: u64) -> bool {
    world.groups().get_raw(g).is_some_and(|gr| gr.needs_sort)
}

/// Returns a copy of an active group's plain fields (`EeUnitsActiveGroupFields`).
pub fn active_group_fields(world: &World, g: u64) -> EeUnitsActiveGroupFields {
    world.groups().get_raw(g).map(|gr| gr.fields).unwrap_or_default()
}

/// Install the portions of an order furnished by the caller. In particular,
/// a goal without an explicit action keeps the previous action.
#[derive(Default)]
pub(crate) struct GroupOrder {
    pub group: u64,
    pub action: Option<i32>,
    pub queued: Option<bool>,
    pub together: Option<bool>,
    pub special_attack: bool,
    pub reset_offsets: bool,
    pub goal: Option<u64>,
}

impl PlayerMutation for GroupOrder {
    type Output = Option<u64>;
    fn apply_in(self, world: &mut World) -> Self::Output {
        let gr = world.groups_mut().get_raw_mut(self.group)?;
        if let Some(goal) = self.goal {
            gr.goal = goal;
        }
        if let Some(queued) = self.queued {
            gr.fields.mIsQueued = queued;
        }
        if let Some(together) = self.together {
            gr.fields.mMovesTogether = together;
        }
        if let Some(action) = self.action {
            gr.fields.mAction = action;
        }
        gr.fields.mIsSpecialAttack |= self.special_attack;
        if self.reset_offsets {
            gr.u48.clear();
            gr.u58.clear();
        }
        Some(gr.player)
    }
}

/// What the bodies read of a unit (an `EEComplexUnit`, its class and its stats; zeros for 0).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct GroupUnit {
    pub id: u32,
    pub hit_points: i64,
    pub valid: bool,
    pub has_tile: bool,
    /// `mTileNode != NULL` (on the map's tile lists)
    pub has_tile_node: bool,
    pub resource_amount: i64,
    pub tile_x: i64,
    pub tile_y: i64,
    pub location: [f32; 3],
    pub disabled: bool,
    pub built: bool,
    pub container: u64,
    pub player: u64,
    pub complex: u64,
    pub active_group: u64,
    pub class: u64,
    pub unit_type: i64,
    pub kind_flags: i64,
    pub category: i64,
    pub land_building: bool,
    pub domains: u8,
    pub melee: bool,
    pub stats: u64,
    pub max_hit_points: i64,
    pub range: f32,
    pub scale: f32,
    pub attack: f32,
    pub max_velocity: f32,
    pub ae_templates: [i64; 4],
    pub ae_scale: f32,
}

/// A formation's saved state (its orientation, centre, heading and `mB5C`).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FormationState {
    pub orientation: [f32; 16],
    pub center: [f32; 3],
    pub heading: f32,
    pub b5c: bool,
}

/// Fixed slots read together before callbacks begin. The running, pending and
/// finished lists have independent lifetimes and are read at their point of use.
#[derive(Default)]
pub struct PlayerGroupSlots {
    pub active: u64,
    pub selected: u64,
    pub hot_keys: [u64; crate::units::player_objects::EE_UNITS_PLAYER_HOT_KEY_GROUPS],
}

/// The local and network selections, without copying every hot-key slot.
#[derive(Default, Clone, Copy)]
pub struct SelectionPair {
    pub active: u64,
    pub selected: u64,
}

impl PlayerGroupSlots {
    fn in_order(self) -> impl Iterator<Item = u64> {
        [self.active, self.selected].into_iter().chain(self.hot_keys)
    }

    /// The saved game stores the last matching slot, or -1 when none matched.
    fn saved_index(&self, group: u64) -> u32 {
        self.hot_keys.iter().rposition(|&g| g == group).map_or(u32::MAX, |i| i as u32)
    }
}

/// Projection of one fixed member list at successive path centres.
pub trait PathLayout {
    fn positions(&self, center: [f32; 3]) -> Vec<[f32; 3]>;
}

/// Only immutable data can be inspected together. Release all records before
/// changing membership, dispatching commands or refreshing an upgrade.
pub trait GroupRecords {
    /// Compute accepted positions while the source units still belong to this selection.
    fn fill_members(&self, player: u64, ids: &[u32], slot: i64) -> crate::units::ffi::SelectedMembers;
    type Layout<'a>: PathLayout;
    fn path_layout<'a>(&self, formation: u64, units: &'a [u64]) -> Self::Layout<'a>;
    /// Resolve a player-local world ID, preserving the high player byte.
    fn member_by_id(&self, id: u32) -> u64;
    /// Look up the exact player's bucket, including when staged during loading.
    fn player_unit(&self, player: u64, id: u32) -> u64;
    fn is_complex(&self, unit: u64) -> bool;
    fn complex_by_id(&self, id: u32) -> Option<u64> {
        let unit = self.member_by_id(id);
        (unit != 0 && self.is_complex(unit)).then_some(unit)
    }
    fn path_member(&self, id: u32) -> Option<u64> {
        let unit = self.complex_by_id(id)?;
        let facts = self.snapshot(unit);
        (facts.hit_points > 0 && !facts.disabled && facts.has_tile).then_some(unit)
    }
    fn snapshot(&self, unit: u64) -> GroupUnit;
    fn keeps(&self, test: u32, unit: u64) -> bool;
    /// Published player handles in save order, including zero for an empty slot.
    fn world_players(&self) -> Vec<u64>;
    fn player_groups(&self, player: u64, list: GroupList) -> &[u64];
    fn player_group_slots(&self, player: u64) -> PlayerGroupSlots;
    fn current_selection(&self) -> Option<(u64, u64)>;
    fn next_validation(&self, groups: &Groups, pending: &[u64], start: usize) -> Option<(usize, Validation)> {
        for (offset, &handle) in pending.iter().enumerate() {
            let group = groups.get_raw(handle).expect("live group handle");
            let first = if offset == 0 { start } else { 0 };
            for (index, &unit) in group.units.iter().enumerate().skip(first) {
                if !keep_member(group.kind, group.player, &self.snapshot(unit)) {
                    return Some((offset, Validation::removal(group.kind, group.index, (index, unit))));
                }
            }
            if let Some(action) = Validation::after_members(group) {
                return Some((offset, action));
            }
        }
        None
    }
}

/// The previous reference is released first, outside the membership edit,
/// since releasing it can run callbacks and destroy the old group.
#[derive(Clone, Copy)]
pub enum Membership {
    Join(u64),
    Remove(u64),
    Clear,
}

impl Membership {
    pub(super) fn link(self) -> u64 {
        match self {
            Self::Join(group) => group,
            Self::Remove(_) | Self::Clear => 0,
        }
    }
    pub(super) fn update_group(self, groups: &mut Groups, id: u32) {
        match self {
            Self::Join(group) => {
                let gr = groups.get_raw_mut(group).expect("live group handle");
                gr.references = gr.references.wrapping_add(1);
            }
            Self::Remove(group) => {
                groups.get_raw_mut(group).expect("live group handle").destinations.remove(&id);
            }
            Self::Clear => {}
        }
    }
}

impl super::step::UnitStep<'_> {
    pub(super) fn change_membership(&mut self, change: Membership) -> u32 {
        if let Some(unit) = self.key.and_then(|id| self.world.units_mut().get_mut(id)) {
            unit.complex.mActiveGroup = crate::ids::GroupId::from_raw(change.link());
        }
        change.update_group(self.world.groups_mut(), self.id);
        self.id
    }
}

/// Only copy the UI owner if the saved group's first member needs a refresh.
pub struct AddedMember {
    player: u64,
    refresh: Option<(std::sync::Arc<SharedWorld>, i32)>,
}

impl super::step::UnitStep<'_> {
    /// Retaining a unit only increments its arena holder count, so publish its
    /// membership and update the type counts under the same world borrow.
    pub(super) fn append_member(&mut self, group: u64, unit: &GroupUnit, sort: bool) -> AddedMember {
        self.world.groups_mut().get_raw_mut(group).expect("live group handle").units.push(self.handle);
        self.retain();
        let gr = self.world.groups_mut().get_raw_mut(group).expect("live group handle");
        gr.kind_flags |= unit.kind_flags as i32;
        *gr.type_counts.entry(unit.unit_type).or_insert(0) += 1;
        gr.needs_sort |= sort;
        let player = gr.player;
        let button = (gr.kind == GroupKind::Saved && gr.units.first() == Some(&self.handle)).then_some(gr.index);
        AddedMember { player, refresh: button.map(|index| (self.world.shared.clone(), index)) }
    }
}

/// Host operations used by the group bodies.
pub trait GroupHost {
    type Records: GroupRecords;
    fn inspect<R>(&self, read: impl FnOnce(&World, &Self::Records) -> R) -> R;
    fn try_update_world(&self, f: &mut dyn FnMut(&mut World)) -> bool {
        let _ = f;
        false
    }
    fn unit(&mut self, unit: u64) -> GroupUnit {
        self.inspect(|_, records| records.snapshot(unit))
    }
    fn append_member(&mut self, group: u64, unit: u64, sort: bool, update_speeds: bool) -> AddedMember;
    fn reference_unit(&mut self, unit: u64);
    fn dereference_unit(&mut self, unit: u64);
    /// On removal, recalculate speeds and detach the member from its pending path.
    /// Return any emptied path for cancellation outside the world borrow.
    fn change_membership(&mut self, unit: u64, change: Membership) -> Option<u64>;
    /// `mUnitClass->GetTerrainFlags(unit, flags)`
    fn terrain_flags(&mut self, unit: u64) -> [u8; 17];
    /// `gContinentManager.GetContinentID(unit)`
    fn continent_of(&mut self, unit: u64) -> u16;
    /// `gContinentManager.GetContinent(tile, kAIPathNonSpace)`
    fn continent_at(&mut self, x: i64, y: i64) -> u16;
    /// `gContinentManager.GetPathSubSectorAt(x, y)->GetLocation()`
    fn subsector_at(&mut self, x: i64, y: i64) -> (i64, i64);
    /// `gContinentManager.GetPathAreaIDAt(x, y)`
    fn path_area_at(&mut self, x: i64, y: i64) -> u16;
    /// as `path_area_at` when the tile is on the map (`< gMapWidth`, `< gMapHeight` unsigned), else None
    fn slot_area_at(&mut self, x: i64, y: i64) -> Option<u16>;
    /// `gPathManager.RequestPath(player, from, to, flags, 1, -1, NULL, 0)`
    fn path_request(&mut self, player_id: u32, from: (i64, i64), to: (i64, i64), flags: &[u8; 17]) -> u64;
    fn path_cancel(&mut self, path: u64);
    fn path_reference(&mut self, path: u64);
    fn path_dereference(&mut self, path: u64);
    fn path_done(&mut self, path: u64) -> bool;
    fn path_id(&mut self, path: u64) -> i64;
    fn path_tiles(&mut self, path: u64) -> Vec<(i64, i64)>;
    /// the unit's `SetGroupPathGoals(points)`
    fn set_group_path(&mut self, unit: u64, points: &[[f32; 3]]);
    fn clear_build_targets(&mut self, unit: u64);
    /// `gUserInterface->PostMessage424Once()`
    fn post_selection(&mut self, owner: &SharedWorld);
    fn post_saved_group(&mut self, owner: &SharedWorld, index: i32);

    /// Resolve the interface only after releasing the records that established
    /// who owns the selection. The local-player check also applies to player 0.
    fn selection_owner(&self, player: u64) -> Option<std::sync::Arc<SharedWorld>> {
        self.inspect(|world, records| {
            (player == records.current_selection().map_or(0, |(player, _)| player)).then(|| world.shared.clone())
        })
    }
    /// the player's `mGroups[index]` (0 past them)
    fn player_group(&mut self, player: u64, index: i64) -> u64;
    fn player_id(&mut self, player: u64) -> u32;
    /// the list emptied; its first entry `group` erased
    fn player_groups_clear(&mut self, player: u64, list: GroupList);
    fn player_groups_erase(&mut self, player: u64, list: GroupList, group: u64);
    fn player_selection(&mut self, player: u64) -> SelectionPair;
    /// Append to the end of the specified list.
    fn player_groups_push(&mut self, player: u64, list: GroupList, group: u64);
    /// `EEActiveGroup::ComputeValues`
    fn compute_values(&mut self, group: u64);
    /// the goal's `GetGoalLocation`
    fn goal_location(&mut self, goal: u64) -> [f32; 3];
    /// `delete goal`
    fn delete_goal(&mut self, goal: u64);
    /// the goal is a location goal using group movement (`SetGoal`)
    fn goal_moves_together(&mut self, goal: u64) -> bool;
    /// Clear the active map once, consuming the prior draw before clearing.
    fn clear_area_outlines_if_shown(&mut self);
    /// `gWorld.mMap->BuildAreaOutlines(areas, continents)` (area: left, right, top, bottom)
    fn area_outlines(&mut self, areas: &[[i64; 4]], continents: &[u16]);
    /// `gAEManager.mTemplates[template]->mRadius`
    fn area_effect_radius(&mut self, records: &crate::tech::area_records::AreaRecords, template: i64) -> f32;
    /// the player's units from `mFirstUnit` by `mNext` (`EEUnit*`)
    fn player_units(&mut self, player: u64) -> Vec<u64>;
}

const UNIT_GONE: i64 = -10000;
const KEEP_FORMATION: u32 = 8;
const OK: i32 = 0;
/// `kActionIdle`
const ACTION_IDLE: i32 = 5000;
/// `kUnitTypeS10NavalMine`, `kUnitTypeAirport`, `kUnitTypeSpaceDock`
const TYPE_NAVAL_MINE: i64 = 0x182;
const TYPE_AIRPORT: i64 = 0x42;
const TYPE_SPACE_DOCK: i64 = 0x2d8;
/// `kUnitCategoryBuilding`, `kUnitCategoryAirplane`, `kUnitCategoryPlanetSpaceship`
const CATEGORY_BUILDING: i64 = 2;
const CATEGORY_AIRPLANE: i64 = 3;
const CATEGORY_PLANET_SPACESHIP: i64 = 0x22;
/// `kMovementAir`
const MOVEMENT_AIR: u8 = 1;
/// `EESGUnitSorter`'s wounded share
const WOUNDED: f32 = 0.1;

fn apply_group_mutation<H: GroupHost, M: PlayerMutation>(h: &H, m: M) -> M::Output {
    let mut slot = Some(m);
    let mut out = None;
    if h.try_update_world(&mut |world| {
        if let Some(m) = slot.take() {
            out = Some(m.apply_in(world));
        }
    }) {
        return out.expect("update_world ran closure");
    }
    slot.expect("unconsumed mutation").apply()
}

// ---- life

/// A new group of `kind` for `player` (`new EESavedGroup(player, index)`, `new EESelectedGroup(player)`, `new
/// EEActiveGroup(player)`): one reference.
pub fn new<H: GroupHost>(h: &mut H, kind: GroupKind, player: u64, index: i32) -> G {
    let g = apply_group_mutation(h, NewGroup::Owned { player, kind, index }) as usize as G;
    if kind == GroupKind::Active {
        h.compute_values(g as u64);
    }
    g
}

struct HoldGroup {
    group: G,
    finished: bool,
}

impl PlayerMutation for HoldGroup {
    type Output = ();
    fn apply_in(self, world: &mut World) {
        let gr = live_group(world, self.group);
        gr.references = gr.references.wrapping_add(1);
        gr.fields.mIsFinished |= self.finished;
    }
}

struct ReleaseGroup(G);

impl PlayerMutation for ReleaseGroup {
    type Output = Option<GroupKind>;
    fn apply_in(self, world: &mut World) -> Self::Output {
        let gr = live_group(world, self.0);
        gr.references = gr.references.wrapping_sub(1);
        (gr.references == 0).then_some(gr.kind)
    }
}

/// `Reference()` via `h`.
pub fn reference_in<H: GroupHost>(h: &H, g: G) {
    apply_group_mutation(h, HoldGroup { group: g, finished: false });
}

/// `Reference()`.
pub fn reference(g: G) {
    HoldGroup { group: g, finished: false }.apply();
}

/// `Dereference()`: the last one destroys the group.
pub fn dereference<H: GroupHost>(h: &mut H, g: G) {
    if let Some(kind) = apply_group_mutation(h, ReleaseGroup(g)) {
        destroy(h, g, kind);
    }
}

/// The reference count (tests, `GetReferenceCount`).
pub fn references(world: &World, g: G) -> u32 {
    let gr = group_in(world, g);
    gr.references
}

/// The kind's destructor, then `~EEGroup` (its path requests cancelled and deleted, its formation released), then
/// the arena slot freed.
fn destroy<H: GroupHost>(h: &mut H, g: G, kind: GroupKind) {
    clear_kind(h, g, kind);
    if kind == GroupKind::Active {
        clear_goal(h, g);
    }
    let group = raw_of(g);
    if let Some((requests, formation)) = apply_group_mutation(h, RetireGroup::Drain { group, kind }) {
        for r in requests.into_values() {
            h.path_cancel(r.path);
            release_request(h, r);
        }
        apply_group_mutation(h, RetireGroup::Release { group, formation });
    }
}

/// Path cancellation can observe the group and its formation. Keep both
/// live across those calls, but release a group with no requests immediately.
enum RetireGroup {
    Drain { group: u64, kind: GroupKind },
    Release { group: u64, formation: u64 },
}

impl PlayerMutation for RetireGroup {
    type Output = Option<(BTreeMap<i64, PathRequest>, u64)>;

    fn apply_in(self, world: &mut World) -> Self::Output {
        let (group, formation) = match self {
            Self::Drain { group, kind } => {
                let gr = world.groups_mut().get_raw_mut(group).expect("live group handle");
                if kind == GroupKind::Active {
                    gr.u48.clear();
                    gr.u58.clear();
                }
                if !gr.requests.is_empty() {
                    return Some((std::mem::take(&mut gr.requests), gr.formation));
                }
                (group, gr.formation)
            }
            Self::Release { group, formation } => (group, formation),
        };
        formations::formation_dereference_in(world, formation);
        world.groups_mut().remove_raw(group);
        None
    }
}

/// `delete` a path request: its path released.
fn release_request<H: GroupHost>(h: &mut H, r: PathRequest) {
    if r.path != 0 {
        h.path_dereference(r.path);
    }
}

/// `EEGroupPathRequest::Cancel`: the path manager drops the path, which is released.
fn cancel_request<H: GroupHost>(h: &mut H, r: &mut PathRequest) {
    if r.path == 0 {
        return;
    }
    h.path_cancel(r.path);
    h.path_dereference(r.path);
    r.path = 0;
}

// ---- the plain group (EEGroup)

/// `GetNumUnits()`.
pub fn len(world: &World, g: G) -> usize {
    world.groups().get_raw(raw_of(g)).map_or(0, |gr| gr.units.len())
}

/// Read the bounds and handle together. Recheck after every host call because
/// removing a member shifts the next unit into the same index.
fn member_at(world: &World, g: G, i: usize) -> Option<u64> {
    world.groups().get_raw(raw_of(g))?.units.get(i).copied()
}

/// `GetUnit(i)` (0 past the end, where the original read past it).
pub fn unit_at(world: &World, g: G, i: usize) -> u64 {
    member_at(world, g, i).unwrap_or(0)
}

/// The units (a copy).
pub fn units(world: &World, g: G) -> Vec<u64> {
    world.groups().get_raw(raw_of(g)).map(|gr| gr.units.clone()).unwrap_or_default()
}

/// Read the selected and running groups against the same unit arena as their owner.
/// Copy only the IDs for a dump. The synchronization checksum needs no allocation.
pub struct PlayerGroups<'a> {
    world: &'a World,
    player: &'a crate::world::Player,
}

#[derive(Debug, Default, PartialEq, Eq)]
pub struct GroupDump {
    pub selected: Option<Vec<u32>>,
    pub running: Vec<Vec<u32>>,
}

impl<'w> PlayerGroups<'w> {
    pub fn in_world(world: &'w World, handle: u64) -> Option<Self> {
        Some(Self { world, player: world.player_by_handle(handle)? })
    }

    /// The physics tick already selected the player slots. Resolve those
    /// exact handles in one arena generation, including the aircraft queues.
    pub fn sync_checksum(world: &'w World, players: impl IntoIterator<Item = u64>, flags: u32) -> u32 {
        players.into_iter().fold(0u32, |mut sum, handle| {
            let groups = Self::in_world(world, handle).expect("live player in synchronization checksum");
            if flags & 0x200 != 0 {
                sum = sum.wrapping_add(groups.checksum());
            }
            if flags & 0x40 != 0 {
                sum = sum.wrapping_add(groups.air_traffic_checksum());
            }
            sum
        })
    }

    fn members(&self, group: u64) -> impl Iterator<Item = u32> + '_ {
        let members = self.world.groups().get_raw(group).map_or(&[][..], |group| group.units.as_slice());
        members.iter().map(|&handle| self.world.units().get_by_handle(handle).expect("live group member").rts.mUnitID)
    }

    /// The UI selection may differ from the active command group. Resolve
    /// members against this arena and skip stale handles in list order.
    pub fn selected_units(&self) -> impl Iterator<Item = crate::world::UnitView<'_>> + '_ {
        let selected = self.player.objects.mSelectedGroup.raw() as u64;
        self.world
            .groups()
            .get_raw(selected)
            .into_iter()
            .flat_map(|group| &group.units)
            .filter_map(|&handle| crate::world::UnitView::from_world_handle(self.world, handle))
    }

    pub fn dump(self) -> GroupDump {
        let selected = self.player.objects.mActiveGroup.raw() as u64;
        let running = self.player.group_lists.as_ref().map_or(&[][..], |lists| lists.running.as_slice());
        GroupDump {
            selected: (selected != 0).then(|| self.members(selected).collect()),
            running: running.iter().map(|&group| self.members(group).collect()).collect(),
        }
    }

    pub fn air_traffic_checksum(&self) -> u32 {
        self.player.objects.mAirTraffic.iter().flatten().fold(0u32, |sum, &id| {
            sum.wrapping_add(self.world.atcs().get(id).expect("live AtcId").checksum(self.world))
        })
    }

    pub fn checksum(&self) -> u32 {
        let player = self.player.raw_id();
        self.members(self.player.objects.mActiveGroup.raw() as u64)
            .fold(0, |sum, id| sum.wrapping_add(id.wrapping_mul(player)))
    }
}

#[test]
fn member_checksum_preserves_duplicates_and_wraps_like_the_dump() {
    use crate::world::unit::Unit;
    let mut world = World::new();
    let mut insert = |value| {
        let mut unit = Box::new(Unit::new(true));
        unit.rts.mUnitID = value;
        world.units_mut().insert(unit, true).1
    };
    let first = insert(u32::MAX - 1);
    let second = insert(7);
    let id = world.groups_mut().alloc(Group { units: vec![first, second, first], ..Group::default() });
    let mut player = crate::world::Player::new();
    player.rts.mPlayerID = 3;
    player.objects.mActiveGroup = crate::units::player_objects::SelectedGroupHandle::from_raw(id.to_raw() as usize);
    player.group_lists = Some(EeUnitsPlayerGroups { running: vec![0, id.to_raw()], ..Default::default() });
    let selected = world.groups_mut().alloc(Group { units: vec![0, second, first, second], ..Group::default() });
    player.objects.mSelectedGroup =
        crate::units::player_objects::SelectedGroupHandle::from_raw(selected.to_raw() as usize);
    let ids: Vec<_> = PlayerGroups { world: &world, player: &player }.selected_units().map(|u| u.id()).collect();
    assert_eq!(ids, [7, u32::MAX - 1, 7]);
    let expected = vec![u32::MAX - 1, 7, u32::MAX - 1];
    let dump = PlayerGroups { world: &world, player: &player }.dump();
    assert_eq!(dump.running, [Vec::new(), expected.clone()]);
    assert_eq!(dump.selected, Some(expected));
    assert_eq!(PlayerGroups { world: &world, player: &player }.checksum(), 9);
    use crate::units::atc::{EeUnitsAtc, Item, Slot};
    use crate::units::player_objects::UnitPtrHandle;
    world.units_mut().get_by_handle_mut(first).unwrap().rts.mObjectKind.mValue =
        crate::units::kinds::EE_OBJECT_COMPLEX_UNIT;
    let airport = UnitPtrHandle::from_raw(first as usize);
    let simple = UnitPtrHandle::from_raw(second as usize);
    let slot = Slot {
        airport,
        landing: [Item { unit: simple, kind: 1 }].into(),
        takeoff: [Item { unit: airport, kind: 3 }].into(),
    };
    let atc = EeUnitsAtc { slots: vec![slot], max_cargo: 11, used_cargo: 5 };
    player.objects.mAirTraffic[2] = Some(world.atcs_mut().insert(atc));
    // Two IDs of -2, a non-complex plane with no ID contribution, and kinds 1 and 3.
    assert_eq!(PlayerGroups { world: &world, player: &player }.air_traffic_checksum(), 16);
    let slot = crate::ids::PlayerId::new(3).unwrap();
    let installed = Box::new(player);
    let handle = installed.as_handle();
    world.set_player(slot, installed);
    assert!(PlayerGroups::in_world(&world, 0).is_none());
    assert_eq!(PlayerGroups::sync_checksum(&world, [handle], 0x200), 9);
    assert_eq!(PlayerGroups::sync_checksum(&world, [handle], 0x40), 16);
    assert_eq!(PlayerGroups::sync_checksum(&world, [handle], 0x240), 25);
    world.groups_mut().remove(id);
    let dump = PlayerGroups::in_world(&world, handle).unwrap().dump();
    assert_eq!(dump.selected, Some(Vec::new()));
    assert_eq!(PlayerGroups::sync_checksum(&world, [handle], 0x200), 0);
    world.player_by_handle_mut(handle).unwrap().objects.mActiveGroup = Default::default();
    assert_eq!(PlayerGroups::in_world(&world, handle).unwrap().dump().selected, None);
}

/// `GetFirstUnit()`: 0 when empty.
pub fn first_unit(world: &World, g: G) -> u64 {
    unit_at(world, g, 0)
}

/// `Contains(unit)`.
pub fn contains(world: &World, g: G, unit: u64) -> bool {
    world.groups().get_raw(raw_of(g)).is_some_and(|gr| gr.units.contains(&unit))
}

/// `HasUnitType(type)`.
pub fn has_unit_type(world: &World, g: G, unit_type: i64) -> bool {
    world.groups().get_raw(raw_of(g)).is_some_and(|gr| gr.type_counts.contains_key(&unit_type))
}

/// `GetUnitTypeCount(type)`: 0 when absent.
pub fn unit_type_count(world: &World, g: G, unit_type: i64) -> i64 {
    world.groups().get_raw(raw_of(g)).and_then(|gr| gr.type_counts.get(&unit_type).copied()).unwrap_or(0)
}

/// The type counts in their order (the active groups' save, tests).
pub fn type_counts(world: &World, g: G) -> Vec<(i64, i64)> {
    world
        .groups()
        .get_raw(raw_of(g))
        .map(|gr| gr.type_counts.iter().map(|(&k, &v)| (k, v)).collect())
        .unwrap_or_default()
}

/// `EEGroup::Add`: the unit (referenced) counted by type and kind flags.
pub(crate) fn base_add<H: GroupHost>(h: &mut H, g: G, unit: u64) {
    h.append_member(raw_of(g), unit, false, false);
}

/// `Add(unit)` (virtual): a hot-key group takes a living unit and refreshes its button when it became the first; a
/// selection adds a valid unit not in it yet (`AddIfAbsent(unit, true)`); an active group takes it as a member
/// without moving it out of its old group (`AddMember(unit, false)`).
pub fn add<H: GroupHost>(h: &mut H, g: G, unit: u64) {
    match h.inspect(|world, _| group_in(world, g).kind) {
        GroupKind::Saved => {
            if h.unit(unit).hit_points <= 0 {
                return;
            }
            if let Some((owner, index)) = h.append_member(raw_of(g), unit, false, false).refresh {
                h.post_saved_group(&owner, index);
            }
        }
        GroupKind::Selected => add_if_absent(h, g, unit, true),
        GroupKind::Active => add_member(h, g, unit, false),
    }
}

/// Advance only after the caller releases the previous member. Dereferencing
/// it can append members or remove the entire remaining list.
struct ClearMembers {
    group: G,
    released: bool,
    selection: bool,
}

impl PlayerMutation for ClearMembers {
    type Output = Option<u64>;

    fn apply_in(self, world: &mut World) -> Self::Output {
        let gr = live_group(world, self.group);
        if self.released && !gr.units.is_empty() {
            gr.units.remove(0);
        }
        if let Some(&next) = gr.units.first() {
            return Some(next);
        }
        gr.kind_flags = 0;
        gr.type_counts.clear();
        if self.selection {
            gr.needs_sort = false;
        }
        None
    }
}

/// `EEGroup::Clear`: every unit released (from the first), the type counts and kind flags reset.
fn base_clear<H: GroupHost>(h: &mut H, group: G, selection: bool) {
    let mut next = apply_group_mutation(h, ClearMembers { group, selection, released: false });
    while let Some(unit) = next {
        h.dereference_unit(unit);
        next = apply_group_mutation(h, ClearMembers { group, selection, released: true });
    }
}

/// `Clear()` (virtual): a selection also drops its sort flag, refreshes the area outlines and stamps the time; an
/// active group first unlinks its units (their `mActiveGroup` released) and recomputes its speeds after.
pub fn clear<H: GroupHost>(h: &mut H, g: G) {
    let kind = h.inspect(|world, _| group_in(world, g).kind);
    clear_kind(h, g, kind);
}

pub(super) fn clear_saved_button<H: GroupHost>(h: &mut H, g: G, button: i32) {
    let (kind, owner) = h.inspect(|world, _| (group_in(world, g).kind, world.shared.clone()));
    clear_kind(h, g, kind);
    h.post_saved_group(&owner, button);
}

fn clear_kind<H: GroupHost>(h: &mut H, g: G, kind: GroupKind) {
    match kind {
        GroupKind::Selected => {
            base_clear(h, g, true);
            show_selection_areas(h, g);
            apply_group_mutation(h, SelectionChange { group: raw_of(g), stamp: true, ..Default::default() });
        }
        GroupKind::Active => {
            let count = h.inspect(|world, _| len(world, g));
            for i in 0..count {
                let (unit, old) = h.inspect(|world, records| {
                    let unit = unit_at(world, g, i);
                    (unit, records.snapshot(unit).active_group)
                });
                if old != 0 {
                    dereference(h, old as G);
                }
                h.change_membership(unit, Membership::Clear);
            }
            base_clear(h, g, false);
            h.compute_values(g as u64);
        }
        GroupKind::Saved => base_clear(h, g, false),
    }
}

struct GroupFlags(G, i32);

impl PlayerMutation for GroupFlags {
    type Output = ();
    fn apply_in(self, world: &mut World) {
        live_group(world, self.0).kind_flags = self.1;
    }
}

struct RemoveMember {
    group: G,
    index: usize,
    unit_type: i64,
}

impl PlayerMutation for RemoveMember {
    type Output = bool;
    fn apply_in(self, world: &mut World) -> bool {
        let gr = live_group(world, self.group);
        gr.units.remove(self.index);
        let Some(count) = gr.type_counts.get_mut(&self.unit_type) else { return false };
        *count -= 1;
        if *count != 0 {
            return false;
        }
        gr.type_counts.remove(&self.unit_type);
        true
    }
}

/// `UpdateKindFlags()`.
pub fn update_kind_flags<H: GroupHost>(h: &mut H, g: G) {
    let flags = h.inspect(|world, records| {
        let groups = world.groups();
        let group = groups.get_raw(raw_of(g)).expect("live group handle");
        group.units.iter().fold(0, |flags, &unit| flags | records.snapshot(unit).kind_flags as i32)
    });
    apply_group_mutation(h, GroupFlags(g, flags));
}

/// Release the first matching unit. Losing the last of a type recomputes the kind flags.
fn base_remove_unit<H: GroupHost>(h: &mut H, g: G, unit: u64) {
    let Some(removal) = h.inspect(|world, records| {
        let gr = world.groups().get_raw(raw_of(g)).expect("live group handle");
        let index = gr.units.iter().position(|&u| u == unit)?;
        Some(RemoveMember { group: g, index, unit_type: records.snapshot(unit).unit_type })
    }) else {
        return;
    };
    h.dereference_unit(unit);
    if apply_group_mutation(h, removal) {
        update_kind_flags(h, g);
    }
}

/// `RemoveUnit(unit)` (virtual): a hot-key group refreshes its button first when the unit was its first; a selection
/// refreshes the outlines and the user interface after and forgets its saved group; an active group also unlinks
/// the unit, forgets its destination, recomputes its speeds and takes it out of its path request (cancelling one
/// left empty). The unit is held across (the original's use after free of a dead unit's last reference).
pub fn remove_unit<H: GroupHost>(h: &mut H, g: G, unit: u64) {
    let (kind, player, notice) = h.inspect(|world, _| {
        let gr = group_in(world, g);
        let refresh = gr.kind == GroupKind::Saved && unit == gr.units.first().copied().unwrap_or(0);
        (gr.kind, gr.player, refresh.then(|| (world.shared.clone(), gr.index)))
    });
    match kind {
        GroupKind::Saved => {
            if let Some((owner, index)) = notice {
                h.post_saved_group(&owner, index);
            }
            base_remove_unit(h, g, unit);
        }
        GroupKind::Selected => {
            base_remove_unit(h, g, unit);
            refresh_selection_areas(h, g, unit);
            if let Some(owner) = h.selection_owner(player) {
                h.post_selection(&owner);
            }
            apply_group_mutation(
                h,
                SelectionChange { group: raw_of(g), saved: Some(0), stamp: true, ..Default::default() },
            );
        }
        GroupKind::Active => {
            h.reference_unit(unit);
            base_remove_unit(h, g, unit);
            let old = h.unit(unit).active_group;
            if old != 0 {
                dereference(h, old as G);
            }
            if let Some(path) = h.change_membership(unit, Membership::Remove(raw_of(g))) {
                let path_id = h.path_id(path);
                cancel_path_request(h, g, path_id);
            }
            h.dereference_unit(unit);
        }
    }
}

pub(super) fn remove_path_member(world: &mut World, group: G, member_id: u32) -> Option<u64> {
    for request in live_group(world, group).requests.values_mut() {
        if let Some(pos) = request.unit_ids.iter().position(|&id| id == member_id as i32) {
            request.unit_ids.remove(pos);
            return request.unit_ids.is_empty().then_some(request.path);
        }
    }
    None
}

struct TakeRequest(G, i64);

impl PlayerMutation for TakeRequest {
    type Output = Option<PathRequest>;
    fn apply_in(self, world: &mut World) -> Self::Output {
        live_group(world, self.0).requests.remove(&self.1)
    }
}

struct InstallRequest {
    group: G,
    key: i64,
    request: PathRequest,
    restoring: bool,
}

impl PlayerMutation for InstallRequest {
    type Output = ();
    fn apply_in(self, world: &mut World) {
        let requests = &mut live_group(world, self.group).requests;
        if self.restoring {
            requests.insert(self.key, self.request);
        } else {
            // New requests use std::map::insert: keep the existing entry on duplicate keys.
            requests.entry(self.key).or_insert(self.request);
        }
    }
}

struct AttachPath(G, i64, u64);

impl PlayerMutation for AttachPath {
    type Output = ();
    fn apply_in(self, world: &mut World) {
        live_group(world, self.0).requests.get_mut(&self.1).expect("the request").path = self.2;
    }
}

/// `Remove(id)` and `CancelPathRequest(id)`: the request of that path id cancelled and deleted.
pub fn cancel_path_request<H: GroupHost>(h: &mut H, g: G, id: i64) {
    let Some(mut r) = apply_group_mutation(h, TakeRequest(g, id)) else { return };
    cancel_request(h, &mut r);
    release_request(h, r);
}

/// `FindPathRequest(unit)`: the key of the first request (in key order) that carries the unit id.
pub fn find_path_request(world: &World, g: G, id: u32) -> Option<i64> {
    let gr = group_in(world, g);
    gr.requests.iter().find(|(_, r)| r.unit_ids.contains(&(id as i32))).map(|(&k, _)| k)
}

/// The path of the request carrying `id` (`FindPathRequest(unit)->mPath`, 0 for none).
pub fn path_of_unit(world: &World, g: G, id: u32) -> u64 {
    let gr = group_in(world, g);
    path_for_member(gr, id)
}

pub(super) fn path_for_member(group: &Group, id: u32) -> u64 {
    group.requests.values().find(|r| r.unit_ids.contains(&(id as i32))).map_or(0, |r| r.path)
}

/// The path requests (tests, the save).
pub fn requests(world: &World, g: G) -> Vec<(i64, PathRequest)> {
    let gr = group_in(world, g);
    gr.requests.iter().map(|(&k, r)| (k, r.clone())).collect()
}

/// Resolve the goal heading and live member geometry in the same generation.
/// Angle notes and goal callbacks run after this edit returns.
pub(super) struct Arrange {
    pub group: u64,
    pub center: [f32; 3],
    pub facing: super::ag::FormationFacing,
}

impl PlayerMutation for Arrange {
    type Output = Option<super::ag::Arrangement>;

    fn apply_in(self, world: &mut World) -> Self::Output {
        use super::ag::{unload_heading, Arrangement, FormationFacing, FormationMember, Slot};
        use super::goal_obj::GoalOrder;
        use super::rust_goal::{BodySnapshot, GOAL_UNLOAD_TRANSPORT};
        let Self { group, center, facing } = self;
        let first = *world.groups().get_raw(group)?.units.first()?;
        let yaw = match facing {
            FormationFacing::Current => None,
            FormationFacing::Location(goal) => Some(GoalOrder::read_in(world.goals(), goal).body.location().yaw),
            FormationFacing::Unload(goal) => {
                let order = GoalOrder::read_in(world.goals(), goal);
                let destination = match (order.base, order.body) {
                    (Some(base), BodySnapshot::Unload(u)) if base.kind == GOAL_UNLOAD_TRANSPORT => u.destination(),
                    _ => (0, 0),
                };
                let origin = crate::world::UnitView::from_world_handle(world, first).map_or((0, 0), |unit| {
                    let (x, y) = unit.tile_xy();
                    (x as i32, y as i32)
                });
                Some(unload_heading(destination, origin))
            }
        };
        let slots = formations::place_at_in(world, center, group, yaw)
            .into_iter()
            .map(|s| Slot { position: s.position, unit: s.unit as u64, heading: s.heading })
            .collect();
        let active = world.groups().get_raw(group).expect("live group");
        let members = active
            .units
            .iter()
            .map(|&unit| {
                let view = crate::world::UnitView::from_world_handle(world, unit).expect("live group member");
                let class = view.class_in(world);
                FormationMember {
                    unit,
                    location: view.complex_unit_in(world).map_or([0.0; 3], |x| x.location()),
                    position: super::unit_geom::position(&view),
                    max_velocity: class.map_or(0.0, |c| c.unit_class().fields.mMaxVelocity),
                    inner_sphere: class.map_or(0.0, |c| c.unit_class().fields.mInnerCollisionSphere),
                }
            })
            .collect();
        Some(Arrangement { slots, members, speed: active.fields.mSpeed, moves_together: active.fields.mMovesTogether })
    }
}

/// `SetFormation(formation)` via `h`: the reference moves.
pub fn set_formation_in<H: GroupHost>(h: &H, group: u64, source: FormationSource) {
    apply_group_mutation(h, GroupSetup::Assign { group, source });
}

/// `SetFormation(formation)`: the reference moves.
pub fn set_formation(group: u64, source: FormationSource) {
    GroupSetup::Assign { group, source }.apply();
}

pub enum FormationOrder {
    /// Take the reference created before posting. Resolve the selection only
    /// after posting and closing the menu, since both may reenter UI code.
    Menu(formations::Formation),
    /// Network orders address the sender's active group, including its saved link.
    Network { kind: i32, b5c: bool },
}

pub fn set_player_formation_in<H: GroupHost>(h: &H, player: u64, order: FormationOrder) {
    apply_group_mutation(h, GroupSetup::Order { player, order });
}

pub fn set_player_formation(player: u64, order: FormationOrder) {
    GroupSetup::Order { player, order }.apply();
}

/// Resolve players, groups and formation references in one generation.
/// Unit callbacks and path restoration run outside this edit.
enum GroupSetup<'a> {
    Order { player: u64, order: FormationOrder },
    Assign { group: u64, source: FormationSource },
    Copy { group: u64, other: u64, count: usize },
    Fill { group: u64, selection: u64 },
    Restore { group: u64, saved: &'a SavedGroup },
}

impl PlayerMutation for GroupSetup<'_> {
    type Output = ();

    fn apply_in(self, world: &mut World) {
        match self {
            Self::Order { player, order } => {
                let objects = &world.player_by_handle(player).expect("formation player").objects;
                let (group, source) = match order {
                    FormationOrder::Menu(formation) => (objects.mSelectedGroup.raw(), FormationSource::Menu(formation)),
                    FormationOrder::Network { kind, b5c } => {
                        (objects.mActiveGroup.raw(), FormationSource::Selection { kind, b5c })
                    }
                };
                formations::replace_group_in(world, group as u64, source);
            }
            Self::Assign { group, source } => {
                formations::replace_group_in(world, group, source);
            }
            Self::Copy { group, other, count } => {
                let formation = world.groups().get_raw(other).expect("live source group").formation;
                formations::replace_group_in(world, group, FormationSource::Shared(formation));
                world.groups_mut().get_raw_mut(group).unwrap().units.reserve(count);
            }
            Self::Fill { group, selection } => {
                let gr = world.groups_mut().get_raw_mut(group).expect("live active group");
                gr.fields.mAction = ACTION_IDLE;
                gr.goal = 0;
                let formation = world.groups().get_raw(selection).expect("live selection").formation;
                formations::replace_group_in(world, group, FormationSource::Shared(formation));
            }
            Self::Restore { group, saved: s } => {
                let source = FormationSource::Saved { kind: s.formation_kind as i32, fields: s.formation };
                formations::replace_group_in(world, group, source);
                let gr = world.groups_mut().get_raw_mut(group).unwrap();
                gr.type_counts = s.type_counts.iter().map(|&(k, v)| (k as i64, v as i64)).collect();
                gr.kind_flags = s.kind_flags as i32;
                gr.fields.mAction = s.action;
                for &(id, p) in &s.destinations {
                    gr.destinations.insert(id, p);
                }
                gr.u48 = s.u48.clone();
                gr.u58 = s.u58.clone();
                gr.fields.set_values(&s.values);
                gr.fields.mIsFinished = s.flags[0];
                gr.fields.mIsQueued = s.flags[1];
                gr.fields.mMovesTogether = s.flags[2];
                gr.fields.mIsSpecialAttack = s.flags[3];
            }
        }
    }
}

/// `GetBounds(out)`: `out` (bottom, left, right, top) set to the first unit on the map's point and extended by the
/// others'; untouched when none is on the map.
pub fn bounds<H: GroupHost>(h: &mut H, g: G, out: &mut [f32; 4]) {
    h.inspect(|world, records| {
        let groups = world.groups();
        let Some(group) = groups.get_raw(raw_of(g)) else { return };
        let mut first = false;
        for &handle in &group.units {
            let u = records.snapshot(handle);
            let (x, y) = (u.location[0], u.location[1]);
            if !u.has_tile || u.tile_x == UNIT_GONE {
                continue;
            }
            if first {
                out[1] = if out[1] < x { out[1] } else { x };
                out[2] = if out[2] > x { out[2] } else { x };
                out[3] = if out[3] < y { out[3] } else { y };
                out[0] = if out[0] > y { out[0] } else { y };
            } else {
                first = true;
                out[0] = y;
                out[2] = x;
                out[3] = y;
                out[1] = x;
            }
        }
    });
}

/// `GetFlags()`: the terrain flags every unit shares (from the last unit).
pub fn flags<H: GroupHost>(h: &mut H, g: G) -> [u8; 17] {
    let mut result = [1u8; 17];
    for i in (0..h.inspect(|w, _| len(w, g))).rev() {
        let unit = h.inspect(|world, _| unit_at(world, g, i));
        let f = h.terrain_flags(unit);
        for k in (0..17).rev() {
            result[k] = u8::from(result[k] != 0 && f[k] != 0);
        }
    }
    result
}

/// `FindUnitOfCategory(category)`: the first such unit, or 0.
pub fn find_unit_of_category<H: GroupHost>(h: &mut H, g: G, category: i64) -> u64 {
    h.inspect(|world, records| {
        let groups = world.groups();
        let group = groups.get_raw(raw_of(g))?;
        group.units.iter().copied().find(|&u| records.snapshot(u).category == category)
    })
    .unwrap_or(0)
}

/// `FindUnitWithFlags(flags)`: the first unit whose class has one of the kind flags (none unless the group has one).
pub fn find_unit_with_flags<H: GroupHost>(h: &mut H, g: G, flags: u32) -> u64 {
    h.inspect(|world, records| {
        let groups = world.groups();
        let group = groups.get_raw(raw_of(g)).expect("live group handle");
        if group.kind_flags as u32 & flags == 0 {
            return 0;
        }
        group.units.iter().copied().find(|&u| (records.snapshot(u).kind_flags as i32 as u32 & flags) != 0).unwrap_or(0)
    })
}

/// `CountUnitsOfKind(category)`.
pub fn count_units_of_kind<H: GroupHost>(h: &mut H, g: G, category: i64) -> i32 {
    h.inspect(|world, records| {
        let groups = world.groups();
        groups
            .get_raw(raw_of(g))
            .map_or(0, |group| group.units.iter().filter(|&&u| records.snapshot(u).category == category).count() as i32)
    })
}

struct CopyMembers {
    target: G,
    source: G,
}

impl PlayerMutation for CopyMembers {
    type Output = Vec<u64>;

    fn apply_in(self, world: &mut World) -> Self::Output {
        let source = world.groups().get_raw(raw_of(self.source)).expect("live source group");
        let (counts, units, flags) = (source.type_counts.clone(), source.units.clone(), source.kind_flags);
        let group = live_group(world, self.target);
        group.type_counts = counts;
        group.units = units;
        group.kind_flags = flags;
        group.units.clone()
    }
}

/// `CopyGroup(other)`: the other group's units (references moved), type counts and kind flags.
pub fn copy_group<H: GroupHost>(h: &mut H, g: G, other: G) {
    for u in h.inspect(|world, _| units(world, g)) {
        h.dereference_unit(u);
    }
    for u in apply_group_mutation(h, CopyMembers { target: g, source: other }) {
        h.reference_unit(u);
    }
}

/// `CopyUnits(other)`: emptied (its kind's Clear), the other's formation, then each of the other's valid units on
/// the map added (its kind's Add).
pub fn copy_units<H: GroupHost>(h: &mut H, g: G, other: G) {
    let count = h.inspect(|w, _| len(w, other));
    clear(h, g);
    apply_group_mutation(h, GroupSetup::Copy { group: raw_of(g), other: raw_of(other), count });
    for i in 0..count {
        let unit = h.inspect(|world, _| unit_at(world, other, i));
        let u = h.unit(unit);
        if u.valid && u.tile_x != UNIT_GONE && u.tile_y != UNIT_GONE {
            add(h, g, unit);
        }
    }
}

/// `MoveAlong(request)`: each living, enabled unit on the map of the request still in the group follows its
/// formation slot at each step of the found path (the step's centre when the slot lies in another path area); an
/// empty path when none was found. Path centres are local and never change a shared formation.
fn move_along<H: GroupHost>(h: &mut H, g: G, r: &PathRequest) {
    // Membership and path eligibility are read before
    // any path or placement callbacks, including for an empty result.
    let (units, formation) = h.inspect(|world, records| {
        let group = world.groups().get_raw(raw_of(g)).expect("live group handle");
        let units = r
            .unit_ids
            .iter()
            .rev()
            .filter_map(|&id| records.path_member(id as u32))
            .filter(|unit| group.units.contains(unit))
            .collect::<Vec<_>>();
        (units, group.formation)
    });
    let tiles = if r.path != 0 { h.path_tiles(r.path) } else { Vec::new() };
    if r.path != 0 && tiles.len() > 1 {
        if !units.is_empty() {
            let mut paths = vec![Vec::new(); units.len()];
            let mut steps = Vec::new();
            for &(x, y) in &tiles[1..tiles.len() - 1] {
                let (sx, sy) = h.subsector_at(x, y);
                steps.push([sx as i32 as f32 + 0.5, sy as i32 as f32 + 0.5, 0.0]);
            }
            // Area queries only inspect the path map. Keep recording the placement
            // before each query, but release the borrowed unit classes first.
            let layout = (formation != 0 && !steps.is_empty())
                .then(|| h.inspect(|_, records| records.path_layout(formation, &units)));
            for &point in &steps {
                let mut slots = layout.as_ref().map_or_else(Vec::new, |layout| layout.positions(point));
                if slots.is_empty() {
                    slots.push(point);
                }
                let area = h.path_area_at(um_floor(point[0]) as i64, um_floor(point[1]) as i64);
                for path in paths.iter_mut().rev() {
                    let slot = *slots.last().expect("a slot");
                    let (sx, sy) = (um_floor(slot[0]) as i64, um_floor(slot[1]) as i64);
                    match h.slot_area_at(sx, sy) {
                        Some(a) if a == area => path.push(slot),
                        _ => path.push(point),
                    }
                    if slots.len() > 1 {
                        slots.pop();
                    }
                }
            }
            for (u, path) in units.iter().zip(paths.iter()).rev() {
                h.set_group_path(*u, path);
            }
        }
    } else {
        for &u in units.iter().rev() {
            h.set_group_path(u, &[]);
        }
    }
}

use crate::units::load::um_floor;

/// `MoveAlongFoundPaths()`: the units of every request whose path is found follow it, and the request goes.
pub fn move_along_found_paths<H: GroupHost>(h: &mut H, g: G) {
    let mut from: Option<i64> = None;
    loop {
        let next = h.inspect(|world, _| {
            let gr = group_in(world, g);
            match from {
                None => gr.requests.iter().next(),
                Some(k) => gr.requests.range(k + 1..).next(),
            }
            .map(|(&k, r)| (k, r.path))
        });
        let Some((key, path)) = next else { break };
        from = Some(key);
        if path == 0 || !h.path_done(path) {
            continue;
        }
        let r = apply_group_mutation(h, TakeRequest(g, key)).expect("the request");
        move_along(h, g, &r);
        release_request(h, r);
    }
}

/// `RequestPath(from, to, cluster)`: one path for the cluster's units; followed at once when already found, else
/// kept by its id.
fn request_path<H: GroupHost>(h: &mut H, g: G, to: (i64, i64), cluster: &Cluster) {
    let Some((&first, tail)) = cluster.units.split_first() else {
        return;
    };
    let (from, ids, player) = h.inspect(|world, records| {
        let start = records.snapshot(first);
        let mut ids = Vec::with_capacity(cluster.units.len());
        ids.extend(tail.iter().rev().map(|&u| records.snapshot(u).id as i32));
        ids.push(start.id as i32);
        let player = world.groups().get_raw(raw_of(g)).expect("live group handle").player;
        ((start.tile_x, start.tile_y), ids, player)
    });
    let player_id = h.player_id(player);
    let path = h.path_request(player_id, from, to, &cluster.flags);
    if path != 0 {
        h.path_reference(path);
    }
    let r = PathRequest { path, unit_ids: ids, ..Default::default() };
    h.path_dereference(path);
    if path != 0 && h.path_done(path) {
        move_along(h, g, &r);
        release_request(h, r);
    } else {
        let key = h.path_id(path);
        apply_group_mutation(h, InstallRequest { group: g, key, request: r, restoring: false });
    }
}

/// `EEGroup::MakeClusters(units, clusters, distance, square)` (from the last unit): land buildings by continent
/// (kind 3), flyers by continent (kind 2), the others into the latest cluster with the same terrain flags whose
/// bounds contain the tile or lie within the distance of it (kind 1, a new one else). The continents' and the
/// flyers' clusters follow, in continent order.
pub fn make_clusters<H: GroupHost>(h: &mut H, units: &[u64], distance: i64, square: bool) -> Vec<Cluster> {
    let distance = if square { distance.wrapping_mul(distance) } else { distance };
    let mut continents: BTreeMap<u16, Vec<u64>> = BTreeMap::new();
    let mut flyers: BTreeMap<u16, Vec<u64>> = BTreeMap::new();
    let mut out: Vec<Cluster> = Vec::new();
    for &unit in units.iter().rev() {
        let continent = h.continent_of(unit);
        let u = h.unit(unit);
        if u.land_building {
            continents.entry(continent).or_default().push(unit);
        } else if u.domains & MOVEMENT_AIR != 0 {
            flyers.entry(continent).or_default().push(unit);
        } else {
            let flags = h.terrain_flags(unit);
            let (tx, ty) = (u.tile_x, u.tile_y);
            let mut new_cluster = true;
            for c in out.iter_mut().rev() {
                if c.flags != flags {
                    continue;
                }
                let mut near = !square || distance < 1;
                if !near {
                    let cx = (c.right.wrapping_sub(c.left)) / 2 + c.left;
                    let cy = (c.bottom.wrapping_sub(c.top)) / 2 + c.top;
                    let contained = tx >= c.left && tx <= c.right && ty >= c.top && ty <= c.bottom;
                    if contained || square_distance((cx, cy), (tx, ty)) <= distance {
                        near = true;
                    } else {
                        let corner = closest_corner(c, (tx, ty));
                        near = square_distance((tx, ty), corner) <= distance;
                    }
                }
                if !near {
                    continue;
                }
                new_cluster = false;
                c.units.push(unit);
                c.left = c.left.min(tx);
                c.right = c.right.max(tx);
                c.top = c.top.min(ty);
                c.bottom = c.bottom.max(ty);
                break;
            }
            if new_cluster {
                out.push(Cluster {
                    units: vec![unit],
                    flags,
                    kind: 1,
                    bottom: ty,
                    left: tx,
                    right: tx,
                    top: ty,
                    continent: 0,
                });
            }
        }
    }
    for (continent, units) in continents {
        out.push(Cluster { units, kind: 3, continent, ..Default::default() });
    }
    for (continent, units) in flyers {
        out.push(Cluster { units, kind: 2, continent, ..Default::default() });
    }
    out
}

/// `U2DPoint<long>::DistanceToSquared`.
fn square_distance(a: (i64, i64), b: (i64, i64)) -> i64 {
    let dx = a.0.wrapping_sub(b.0);
    let dy = a.1.wrapping_sub(b.1);
    dx.wrapping_mul(dx).wrapping_add(dy.wrapping_mul(dy))
}

/// `U2DRectangle<long>::GetClosestCorner(point)`: top left, bottom left, top right, bottom right; the first on ties
/// (the distances as `DistanceToSquaredF`: the x part converted, then the y part added as a float).
fn closest_corner(c: &Cluster, p: (i64, i64)) -> (i64, i64) {
    let distance = |q: (i64, i64)| -> f32 {
        let dx = p.0.wrapping_sub(q.0);
        let dy = p.1.wrapping_sub(q.1);
        dx.wrapping_mul(dx) as i32 as f32 + dy.wrapping_mul(dy) as i32 as f32
    };
    let mut closest = (c.left, c.top);
    let mut best = distance(closest);
    for corner in [(c.left, c.bottom), (c.right, c.top), (c.right, c.bottom)] {
        let d = distance(corner);
        if d < best {
            best = d;
            closest = corner;
        }
    }
    closest
}

/// `Load(major, minor, file)` (virtual): the formation kind (8 keeps it) and the unit ids (`RepairPointers` makes
/// them units); a selection then its saved group's index. The first read error.
pub fn load<F: SaveIo + ?Sized>(h: &impl GroupHost, g: G, file: &mut F) -> i32 {
    let mut kind: u32 = KEEP_FORMATION;
    file.read_ulong(&mut kind);
    if kind != KEEP_FORMATION {
        set_formation_in(h, raw_of(g), FormationSource::New(kind as i32));
    }
    let mut count: u32 = 0;
    let mut result = file.read_ulong(&mut count);
    if result == OK {
        let mut i: u32 = 0;
        while i < count && result == OK {
            let mut id: u32 = 0;
            result = file.read_ulong(&mut id);
            apply_group_mutation(h, LoadMember(g, id));
            i += 1;
        }
    }
    if h.inspect(|world, _| group_in(world, g).kind) != GroupKind::Selected || result != OK {
        return result;
    }
    let mut index: u32 = 0;
    result = file.read_ulong(&mut index);
    set_saved_group_in(h, raw_of(g), index as u32 as i32 as isize as usize as u64);
    result
}

struct LoadMember(G, u32);

impl PlayerMutation for LoadMember {
    type Output = ();
    fn apply_in(self, world: &mut World) {
        live_group(world, self.0).units.push(self.1 as u64);
    }
}

struct TakeMemberIds(G);

impl PlayerMutation for TakeMemberIds {
    type Output = Vec<u64>;
    fn apply_in(self, world: &mut World) -> Self::Output {
        std::mem::take(&mut live_group(world, self.0).units)
    }
}

fn saved_formation_kind(world: &World, formation: u64) -> u32 {
    if formation == 0 {
        KEEP_FORMATION
    } else {
        formations::formation_fields_in(world, formation).mType as u32
    }
}

/// `Save(major, minor, file)` (virtual): the formation kind (8 for none), the unit count and ids; a selection then
/// its saved group's index (the last hot-key slot holding it, -1 for none). The first write error.
pub fn save<H: GroupHost, F: SaveIo + ?Sized>(h: &mut H, g: G, file: &mut F) -> i32 {
    let (kind, units) = h.inspect(|world, _| {
        let group = world.groups().get_raw(raw_of(g)).expect("live group handle");
        (saved_formation_kind(world, group.formation), group.units.clone())
    });
    let mut result = file.write_ulong(kind);
    if result != OK {
        return result;
    }
    result = file.write_ulong(units.len() as u32);
    if result != OK {
        return result;
    }
    for &u in &units {
        if result != OK {
            break;
        }
        result = file.write_ulong(h.unit(u).id as u32);
    }
    let saved = h.inspect(|world, records| {
        let gr = world.groups().get_raw(raw_of(g)).expect("live group handle");
        (gr.kind == GroupKind::Selected && result == OK)
            .then(|| records.player_group_slots(gr.player).saved_index(gr.saved_group))
    });
    saved.map_or(result, |index| file.write_ulong(index))
}

/// `RepairPointers(major, minor)` (virtual): the loaded ids back to units (its kind's Add; the ids no unit has
/// dropped); a selection then its saved group from its index (-1: none) and its outlines. 0.
pub fn repair_pointers<H: GroupHost>(h: &mut H, g: G) -> i32 {
    for id in apply_group_mutation(h, TakeMemberIds(g)) {
        // Each Add may change membership, so resolve only this id before it.
        let complex = h.inspect(|_, records| {
            let unit = records.member_by_id(id as u32);
            if unit == 0 {
                0
            } else {
                records.snapshot(unit).complex
            }
        });
        if complex != 0 {
            add(h, g, complex);
        }
    }
    let (kind, player, saved) = h.inspect(|world, _| {
        let gr = group_in(world, g);
        (gr.kind, gr.player, gr.saved_group as usize)
    });
    if kind == GroupKind::Selected {
        let resolved = if saved == usize::MAX { 0 } else { h.player_group(player, saved as u32 as i32 as i64) };
        set_saved_group_in(h, raw_of(g), resolved);
        show_selection_areas(h, g);
    }
    OK
}

fn keep_member(kind: GroupKind, player: u64, u: &GroupUnit) -> bool {
    match kind {
        GroupKind::Saved => u.valid && u.hit_points > 0 && u.player == player,
        GroupKind::Selected => {
            u.valid
                || u.has_tile
                || ((u.category == CATEGORY_AIRPLANE || u.category == CATEGORY_PLANET_SPACESHIP) && u.container != 0)
        }
        GroupKind::Active => u.valid && u.hit_points > 0,
    }
}

/// Next action after inspecting the current membership. Never carry a
/// borrowed group or unit across one of these callbacks.
#[derive(Debug, PartialEq, Eq)]
pub enum Validation {
    Remove { index: usize, unit: u64, refresh: Option<i32> },
    Move { selection: bool },
    ShowSelection,
    Finish,
}

impl Validation {
    fn removal(kind: GroupKind, slot: i32, (index, unit): (usize, u64)) -> Self {
        Self::Remove { index, unit, refresh: (kind == GroupKind::Saved && index == 0).then_some(slot) }
    }

    fn after_members(group: &Group) -> Option<Self> {
        match group.kind {
            GroupKind::Saved => None,
            _ if !group.requests.is_empty() => Some(Self::Move { selection: group.kind == GroupKind::Selected }),
            GroupKind::Selected if !group.units.is_empty() => Some(Self::ShowSelection),
            GroupKind::Active if group.units.is_empty() => Some(Self::Finish),
            _ => None,
        }
    }
}

/// Search the world's groups and units together until a host action is needed.
pub(super) fn next_validation_in(world: &World, pending: &[u64], start: usize) -> Option<(usize, Validation)> {
    pending.iter().enumerate().find_map(|(offset, &handle)| {
        let group = world.groups().get_raw(handle).expect("live group handle");
        let first = if offset == 0 { start } else { 0 };
        let action = match first_invalid_in(world, group, first) {
            Some(member) => Validation::removal(group.kind, group.index, member),
            None => Validation::after_members(group)?,
        };
        Some((offset, action))
    })
}

/// Only read the facts needed to validate the member. Neither a unit reference nor
/// a borrowed group crosses a removal, path or UI callback.
fn first_invalid_in(world: &World, group: &Group, start: usize) -> Option<(usize, u64)> {
    group.units.iter().copied().enumerate().skip(start).find(|&(_, handle)| {
        let Some(unit) = world.units().get_by_handle(handle) else { return true };
        let mut facts =
            GroupUnit { valid: unit.rts.mIsValid, hit_points: i64::from(unit.unit.mHitPoints), ..Default::default() };
        match group.kind {
            GroupKind::Saved => facts.player = crate::units::rec::player_handle_in(world, unit.rts.mPlayer),
            GroupKind::Selected if !facts.valid => {
                facts.has_tile = unit.rts.mTile.and_then(|pos| world.map()?.tile_at_pos(pos)).is_some();
                facts.category =
                    unit.unit.mUnitClass.and_then(|id| world.class(id)).map_or(0, |c| c.fields.mCategory as i32 as i64);
                if unit.rts.mObjectKind.mValue == crate::units::kinds::EE_OBJECT_COMPLEX_UNIT {
                    facts.container = world.units().handle_of_opt(unit.complex.mContainer);
                }
            }
            _ => {}
        }
        !keep_member(group.kind, group.player, &facts)
    })
}

/// `Validate()` (virtual): a hot-key group drops dead, invalid and given-away units (refreshing its button when the
/// first went); a selection drops units that are neither valid nor on a tile (but for aircraft and spaceships in a
/// carrier), follows its found paths and refreshes its outlines; an active group drops invalid and dead units, then
/// follows its found paths or finishes when left empty.
pub fn validate<H: GroupHost>(h: &mut H, g: G) {
    validate_groups(h, &[raw_of(g)]);
}

fn validate_groups<H: GroupHost>(h: &mut H, mut pending: &[u64]) {
    while !pending.is_empty() {
        let Some(((offset, mut action), owner)) = h.inspect(|world, records| {
            records.next_validation(world.groups(), pending, 0).map(|action| (action, world.shared.clone()))
        }) else {
            break;
        };
        let group = pending[offset];
        let g = group as G;
        pending = &pending[offset + 1..];
        let mut button = None;
        loop {
            match action {
                Validation::Remove { index, unit, refresh } => {
                    remove_unit(h, g, unit);
                    button = button.or(refresh);
                    // Removal can re-enter and shift a new unit into this slot.
                    // Complete the saved-group refresh before touching another group.
                    let Some((_, next)) =
                        h.inspect(|world, records| records.next_validation(world.groups(), &[group], index))
                    else {
                        break;
                    };
                    action = next;
                }
                Validation::Move { selection } => {
                    move_along_found_paths(h, g);
                    if selection && h.inspect(|world, _| len(world, g)) > 0 {
                        show_selection_areas(h, g);
                    }
                    break;
                }
                Validation::ShowSelection => {
                    show_selection_areas(h, g);
                    break;
                }
                Validation::Finish => {
                    finish(h, g);
                    break;
                }
            }
        }
        if let Some(index) = button {
            h.post_saved_group(&owner, index);
        }
    }
}

// ---- the hot-key group (EESavedGroup)

/// `EESavedGroup::Assign(selection)` (`EEGroup::Assign`): the sorted selection's units, the button refreshed, and the
/// selection's saved group this one.
pub fn assign<H: GroupHost>(h: &mut H, g: G, selection: G) {
    sort_units(h, selection);
    copy_units(h, g, selection);
    let (owner, index) = h.inspect(|world, _| (world.shared.clone(), group_in(world, g).index));
    h.post_saved_group(&owner, index);
    set_saved_group_in(h, raw_of(selection), raw_of(g));
}

// ---- the selection (EESelectedGroup)

#[derive(Default)]
struct SelectionChange {
    group: u64,
    sort: Option<bool>,
    saved: Option<u64>,
    stamp: bool,
}

impl PlayerMutation for SelectionChange {
    type Output = ();
    fn apply_in(self, world: &mut World) {
        let time = self.stamp.then(|| world.shared.clock.presentation_ms() as i32);
        let Some(gr) = world.groups_mut().get_raw_mut(self.group) else { return };
        if let Some(sort) = self.sort {
            gr.needs_sort = sort;
        }
        if let Some(saved) = self.saved {
            gr.saved_group = saved;
        }
        if let Some(time) = time {
            gr.change_time = time;
        }
    }
}

struct SortedMembers {
    group: G,
    order: Vec<(u64, GroupUnit)>,
    selection: bool,
}

impl PlayerMutation for SortedMembers {
    type Output = ();
    fn apply_in(self, world: &mut World) {
        let gr = live_group(world, self.group);
        gr.units = self.order.into_iter().map(|(u, _)| u).collect();
        if self.selection {
            gr.needs_sort = false;
        }
    }
}

/// `CopySelection(other)`: its units, sort flag and saved group; the time stamped.
pub fn copy_selection<H: GroupHost>(h: &mut H, g: G, other: G) {
    copy_group(h, g, other);
    let (sort, saved) = h.inspect(|world, _| {
        let gr = group_in(world, other);
        (gr.needs_sort, gr.saved_group)
    });
    apply_group_mutation(h, SelectionChange { group: raw_of(g), sort: Some(sort), saved: Some(saved), stamp: true });
}

/// `AddUnit(unit, sort)`: added (marked for sorting when asked); for the current player the user interface told
/// and the outlines refreshed; the time stamped.
pub fn add_unit<H: GroupHost>(h: &mut H, g: G, unit: u64, sort: bool) {
    let player = h.append_member(raw_of(g), unit, sort, false).player;
    if let Some(owner) = h.selection_owner(player) {
        h.post_selection(&owner);
        refresh_selection_areas(h, g, unit);
    }
    apply_group_mutation(h, SelectionChange { group: raw_of(g), stamp: true, ..Default::default() });
}

/// `AddIfAbsent(unit, sort)`: a valid unit not selected yet added; the saved group forgotten.
pub fn add_if_absent<H: GroupHost>(h: &mut H, g: G, unit: u64, sort: bool) {
    if h.inspect(|world, records| records.snapshot(unit).valid && !contains(world, g, unit)) {
        add_unit(h, g, unit, sort);
        set_saved_group_in(h, raw_of(g), 0);
    }
}

/// `SelectSavedGroup(group, remember)`: the saved group's units; the group remembered when asked; the time stamped.
pub fn select_saved_group<H: GroupHost>(h: &mut H, g: G, group: G, remember: bool) {
    copy_units(h, g, group);
    let saved = if remember { raw_of(group) } else { 0 };
    apply_group_mutation(
        h,
        SelectionChange { group: raw_of(g), saved: Some(saved), stamp: true, ..Default::default() },
    );
}

/// `SortUnits()`: sorted by `EESGUnitSorter` (MSVC's `std::sort`) when a change asked for it.
pub fn sort_units<H: GroupHost>(h: &mut H, g: G) {
    let Some(mut keyed) = h.inspect(|world, records| {
        let groups = world.groups();
        let group = groups.get_raw(raw_of(g)).expect("live group handle");
        group.needs_sort.then(|| group.units.iter().map(|&u| (u, records.snapshot(u))).collect::<Vec<_>>())
    }) else {
        return;
    };
    msvc_sort::sort_by(&mut keyed, |a, b| selection_less(&a.1, &b.1));
    apply_group_mutation(h, SortedMembers { group: g, order: keyed, selection: true });
}

/// `EESGUnitSorter::Compare`: same class healthy before wounded (10% or less of the hit points), then by id; else
/// shorter range first, then (both ranged) smaller scale, then unit type; else stronger attack, then unit type.
pub fn selection_less(a: &GroupUnit, b: &GroupUnit) -> bool {
    let second_health = b.hit_points as i32 as f32 / b.max_hit_points as i32 as f32;
    let first_health = a.hit_points as i32 as f32 / a.max_hit_points as i32 as f32;
    let first_wounded = first_health <= WOUNDED;
    let second_wounded = second_health <= WOUNDED;
    if a.class == b.class {
        if !first_wounded && second_wounded {
            true
        } else if first_wounded && !second_wounded {
            false
        } else {
            a.id < b.id
        }
    } else if a.range < b.range {
        true
    } else if a.range > b.range {
        false
    } else if !a.melee && !b.melee {
        if a.scale < b.scale {
            true
        } else if a.scale > b.scale {
            false
        } else {
            (a.unit_type as u32) < (b.unit_type as u32)
        }
    } else if a.attack > b.attack {
        true
    } else if a.attack < b.attack {
        false
    } else {
        (a.unit_type as u32) < (b.unit_type as u32)
    }
}

/// `EEAGIncreasingVelocityUnitSorter`: slower first; the same stats by fewer hit points.
pub fn velocity_less(a: &GroupUnit, b: &GroupUnit) -> bool {
    if a.stats == b.stats {
        a.hit_points < b.hit_points
    } else {
        a.max_velocity < b.max_velocity
    }
}

/// `ShowSelectionAreas()`: for the current player's selection, the area-effect range and continent of every built
/// building of the type of the selection's first built building (not an airport) with an area effect; else the
/// outlines cleared (once).
pub fn show_selection_areas<H: GroupHost>(h: &mut H, g: G) {
    let Some((player, building)) = h.inspect(|world, records| {
        let groups = world.groups();
        let (player, selected) = records.current_selection()?;
        if g as u64 != selected {
            return None;
        }
        let building = groups.get_raw(selected).and_then(|group| {
            group.units.iter().find_map(|&unit| {
                let u = records.snapshot(unit);
                if u.category != CATEGORY_BUILDING || !u.built || u.unit_type == TYPE_AIRPORT {
                    return None;
                }
                let &template = u.ae_templates.iter().find(|&&t| t as i32 as u32 != 0)?;
                Some((u.unit_type, u.ae_scale, template, world.shared.areas.clone()))
            })
        });
        Some((player, building))
    }) else {
        return;
    };
    if let Some((unit_type, scale, template, records)) = building {
        let radius = scale * h.area_effect_radius(&records, template);
        let mut areas = Vec::new();
        let mut continents = Vec::new();
        for other in h.player_units(player) {
            let Some(c) = h.inspect(|_, records| {
                let info = records.snapshot(other);
                if info.unit_type != unit_type {
                    return None;
                }
                Some(if info.complex == other { info } else { records.snapshot(info.complex) })
            }) else {
                continue;
            };
            if !c.built {
                continue;
            }
            let (x, y) = (c.location[0], c.location[1]);
            areas.push([
                um_floor(x - radius) as i64,
                um_floor(x + radius) as i64,
                um_floor(y - radius) as i64,
                um_floor(y + radius) as i64,
            ]);
            continents.push(if c.unit_type == TYPE_SPACE_DOCK {
                0
            } else {
                h.continent_at(um_floor(x) as i64, um_floor(y) as i64)
            });
        }
        h.area_outlines(&areas, &continents);
    } else {
        h.clear_area_outlines_if_shown();
    }
}

/// `RefreshSelectionAreas(unit)`: the outlines refreshed when the unit is a building.
pub fn refresh_selection_areas<H: GroupHost>(h: &mut H, g: G, unit: u64) {
    if h.unit(unit).category == CATEGORY_BUILDING {
        show_selection_areas(h, g);
    }
}

/// `GetContinent()`: the continent most units are on (the lowest id on a tie).
pub fn continent<H: GroupHost>(h: &mut H, g: G) -> u16 {
    let mut counts: BTreeMap<u16, u32> = BTreeMap::new();
    for unit in h.inspect(|world, _| units(world, g)) {
        *counts.entry(h.continent_of(unit)).or_insert(0) += 1;
    }
    let mut best: Option<(u16, u32)> = None;
    for (&k, &n) in &counts {
        if best.is_none_or(|(_, b)| n > b) {
            best = Some((k, n));
        }
    }
    best.map_or(0, |(k, _)| k)
}

// ---- the active group (EEActiveGroup)

/// `EEComplexUnit::SetActiveGroup(group)`: the unit's group reference moves to `group`.
pub fn unit_set_active_group<H: GroupHost>(h: &mut H, unit: u64, group: G) {
    let old = h.unit(unit).active_group;
    if old == group as u64 {
        return;
    }
    if old != 0 {
        dereference(h, old as G);
    }
    h.change_membership(unit, Membership::Join(raw_of(group)));
}

/// `EEPlayer::GetActiveGroupOf(unit)`: the running group holding the unit (from the last), else the pending one.
pub fn active_group_of<H: GroupHost>(h: &mut H, player: u64, unit: u64) -> u64 {
    h.inspect(|world, records| {
        SAVED_LISTS
            .into_iter()
            .find_map(|list| {
                records
                    .player_groups(player, list)
                    .iter()
                    .rev()
                    .copied()
                    .find(|&g| world.groups().get_raw(g).is_some_and(|gr| gr.units.contains(&unit)))
            })
            .unwrap_or(0)
    })
}

/// `AddMember(unit, remove_old)`: a living unit (not a naval mine) joins, first leaving its old active group when
/// asked; the speeds recomputed.
pub fn add_member<H: GroupHost>(h: &mut H, g: G, unit: u64, remove_old: bool) {
    let u = h.unit(unit);
    if u.hit_points <= 0 || u.class == 0 || u.unit_type == TYPE_NAVAL_MINE {
        return;
    }
    if remove_old {
        let old = active_group_of(h, u.player, unit);
        if old != 0 {
            remove_unit(h, old as G, unit);
        }
    }
    unit_set_active_group(h, unit, g);
    h.append_member(raw_of(g), unit, false, true);
}

/// `ClearGoal()`.
pub fn clear_goal<H: GroupHost>(h: &mut H, g: G) {
    drop_goal(h, g, false);
}

fn drop_goal<H: GroupHost>(h: &mut H, g: G, reset_offsets: bool) -> u64 {
    let goal = h.inspect(|world, _| group_in(world, g).goal);
    if goal != 0 {
        h.delete_goal(goal);
    }
    apply_group_mutation(h, GroupOrder { group: raw_of(g), goal: Some(0), reset_offsets, ..Default::default() })
        .expect("live group handle")
}

/// `SetGoal(goal, queued)`: the group moves together for a location goal asking for it.
pub fn set_goal<H: GroupHost>(h: &mut H, g: G, goal: u64, queued: bool) {
    order_goal(h, g, goal, queued, None);
}

pub(crate) fn order_goal<H: GroupHost>(h: &mut H, g: G, goal: u64, queued: bool, action: Option<i32>) {
    let together = h.goal_moves_together(goal);
    apply_group_mutation(
        h,
        GroupOrder {
            group: raw_of(g),
            goal: Some(goal),
            queued: Some(queued),
            together: Some(together),
            action,
            ..Default::default()
        },
    )
    .expect("live group handle");
}

/// `Finish()`: the goal dropped, the group (referenced) into the player's finished groups.
pub fn finish<H: GroupHost>(h: &mut H, g: G) {
    let player = drop_goal(h, g, false);
    h.player_groups_push(player, GroupList::Finished, g as u64);
    apply_group_mutation(h, HoldGroup { group: g, finished: true });
}

/// `Fill(selection, sort, slot)`: emptied, idle, the selection's formation; the selection's valid living units of the
/// formation slot taken in its order (sorted first for sort 0), each out of its old active group; the speeds; for
/// sort 1 sorted slowest first.
pub fn fill<H: GroupHost>(h: &mut H, g: G, selection: G, sort: i64, slot: i64) {
    let count = h.inspect(|world, _| len(world, selection));
    drop_goal(h, g, true);
    clear(h, g);
    apply_group_mutation(h, GroupSetup::Fill { group: raw_of(g), selection: raw_of(selection) });
    if sort == 0 {
        sort_units(h, selection);
    }
    let taken = h.inspect(|world, records| {
        let groups = world.groups();
        let group = groups.get_raw(raw_of(selection)).expect("live group handle");
        let ids = group.units.iter().take(count).map(|&u| records.snapshot(u).id).collect::<Vec<_>>();
        records.fill_members(group.player, &ids, slot)
    });
    for k in taken.finish() {
        let unit = h.inspect(|world, _| unit_at(world, selection, k as usize));
        let old = h.unit(unit).active_group;
        if old != 0 {
            remove_unit(h, old as G, unit);
        }
        unit_set_active_group(h, unit, g);
        add(h, g, unit);
    }
    h.compute_values(g as u64);
    if sort == 1 {
        let mut keyed: Vec<(u64, GroupUnit)> = h.inspect(|world, records| {
            let groups = world.groups();
            groups
                .get_raw(raw_of(g))
                .expect("live group handle")
                .units
                .iter()
                .map(|&u| (u, records.snapshot(u)))
                .collect()
        });
        msvc_sort::sort_by(&mut keyed, |a, b| velocity_less(&a.1, &b.1));
        apply_group_mutation(h, SortedMembers { group: g, order: keyed, selection: false });
    }
}

/// `RequestPaths(units)`: a path to the goal's tile for each cluster of the units (from its first unit's tile, the
/// last cluster first); whether there was a cluster.
pub fn request_paths<H: GroupHost>(h: &mut H, g: G, units: &[u64]) -> bool {
    let goal = h.inspect(|world, _| group_in(world, g).goal);
    let location = h.goal_location(goal);
    let to = (um_floor(location[0]) as i64, um_floor(location[1]) as i64);
    if units.is_empty() {
        return false;
    }
    let clusters = make_clusters(h, units, 10, true);
    for c in clusters.iter().rev() {
        request_path(h, g, to, c);
    }
    !clusters.is_empty()
}

/// `RequestAllPaths()`.
pub fn request_all_paths<H: GroupHost>(h: &mut H, g: G) {
    let units = h.inspect(|world, _| units(world, g));
    request_paths(h, g, &units);
}

/// `KeepNonCitizens()` (0), `KeepGroundAttackers()` (1), `KeepCitizens()` (2): the units failing the store's test
/// removed.
pub fn keep<H: GroupHost>(h: &mut H, g: G, test: u32) {
    // Scan each retained run together. Removing a unit can post events and
    // release references, so resume at that index in the resulting group.
    let mut start = 0;
    while let Some((index, unit)) = h.inspect(|world, records| {
        let members = &world.groups().get_raw(raw_of(g))?.units;
        members.iter().copied().enumerate().skip(start).find(|&(_, unit)| !records.keeps(test, unit))
    }) {
        remove_unit(h, g, unit);
        start = index;
    }
}

/// `ResetUnitsPaths()`: every unit's build targets cleared.
pub fn reset_units_paths<H: GroupHost>(h: &mut H, g: G) {
    for unit in h.inspect(|world, _| units(world, g)) {
        if unit != 0 {
            h.clear_build_targets(unit);
        }
    }
}

struct Reservation {
    group: G,
    id: u32,
    location: [f32; 3],
}

impl PlayerMutation for Reservation {
    type Output = ();
    fn apply_in(self, world: &mut World) {
        live_group(world, self.group).destinations.insert(self.id, self.location);
    }
}

impl super::step::UnitStep<'_> {
    pub(super) fn reserve_destination(self, group: Option<G>, location: [f32; 3]) {
        let group = match group {
            Some(group) => group,
            None => {
                let Some(group) =
                    self.key.and_then(|key| self.world.units().get(key)).and_then(|u| u.complex.mActiveGroup)
                else {
                    return;
                };
                group.to_raw() as G
            }
        };
        Reservation { group, id: self.id, location }.apply_in(self.world);
    }
}

/// `TellGroup(unit, location)`: the unit's reserved destination.
pub fn tell_group<H: GroupHost>(h: &mut H, g: G, unit: u64, location: [f32; 3]) {
    let id = h.unit(unit).id;
    apply_group_mutation(h, Reservation { group: g, id, location });
}

/// The reserved destinations in id order (`mDestinations`).
pub fn destinations(world: &World, g: G) -> Vec<(u32, [f32; 3])> {
    let gr = group_in(world, g);
    gr.destinations.iter().map(|(&k, &p)| (k, p)).collect()
}

/// A path request's resolution after a load (`EEAwaitAutoPathRequest`'s attach): the rebuilt request takes the
/// loaded copy's place, else the group request is dropped; the group's reference released.
pub fn path_resolved<H: GroupHost>(h: &mut H, g: G, key: i64, request: u64) {
    let mut request = request;
    let old = h.inspect(|world, _| {
        let gr = group_in(world, g);
        gr.requests.get(&key).map(|r| r.path)
    });
    if let Some(path) = old {
        if request != 0 {
            h.path_dereference(path);
            apply_group_mutation(h, AttachPath(g, key, request));
            request = 0;
        } else {
            let r = apply_group_mutation(h, TakeRequest(g, key)).expect("the request");
            release_request(h, r);
        }
    }
    if request != 0 {
        h.path_dereference(request);
    }
    dereference(h, g);
}

// ---- the active groups in a saved game (save 0.279, EESaveHasActiveGroups)

/// A path request as the saved game holds it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct SavedRequest {
    pub key: i32,
    pub unit_ids: Vec<i32>,
    pub flags_player: i32,
    pub flags: [bool; 17],
    pub l30: i32,
    /// the load's request (one reference)
    pub request: u64,
}

/// An active group as the saved game holds it (every member but its goal, which only the command that made the
/// group reads).
#[derive(Clone, Debug, PartialEq)]
pub struct SavedGroup {
    /// the id, whether the unit's `mActiveGroup` is this group
    pub units: Vec<(i32, bool)>,
    pub formation_kind: u32,
    pub formation: FormationState,
    pub type_counts: Vec<(i32, i32)>,
    pub kind_flags: i32,
    pub action: i32,
    pub destinations: Vec<(u32, [f32; 3])>,
    pub u48: Vec<[f32; 3]>,
    pub u58: Vec<[f32; 3]>,
    pub values: [f32; 17],
    pub flags: [bool; 4],
    pub requests: Vec<SavedRequest>,
}

impl Default for SavedGroup {
    fn default() -> Self {
        SavedGroup {
            units: Vec::new(),
            formation_kind: KEEP_FORMATION,
            formation: FormationState { b5c: true, ..Default::default() },
            type_counts: Vec::new(),
            kind_flags: 0,
            action: 0,
            destinations: Vec::new(),
            u48: Vec::new(),
            u58: Vec::new(),
            values: [0.0; 17],
            flags: [false; 4],
            requests: Vec::new(),
        }
    }
}

/// The saved game's path requests (`EESaveAutoPathRequest`, `EELoadAutoPathRequest`).
pub trait SavedPaths {
    fn save_path(&mut self, path: u64);
    /// the file's error, or 0 with the new request (one reference)
    fn load_path(&mut self) -> (i32, u64);
}

fn write_point<F: SaveIo + ?Sized>(file: &mut F, p: &[f32; 3]) {
    for &v in p {
        file.write_float(v);
    }
}

fn read_point<F: SaveIo + ?Sized>(file: &mut F, p: &mut [f32; 3]) -> i32 {
    let mut result = file.read_float(&mut p[0]);
    if result == OK {
        result = file.read_float(&mut p[1]);
    }
    if result == OK {
        result = file.read_float(&mut p[2]);
    }
    result
}

/// One active group into the saved game (`EESaveActiveGroup`; every write's error ignored, as the original).
pub fn save_active<H: GroupHost, F: SaveIo + SavedPaths + ?Sized>(h: &mut H, g: G, file: &mut F) {
    let units = h.inspect(|world, _| units(world, g));
    file.write_ulong(units.len() as u32);
    for &u in &units {
        let info = h.unit(u);
        file.write_long(info.id as i32);
        file.write_bool(info.active_group == g as u64);
    }
    let (formation, kind) = h.inspect(|world, _| {
        let formation = world.groups().get_raw(raw_of(g)).expect("live group handle").formation;
        (formation, saved_formation_kind(world, formation))
    });
    file.write_ulong(kind);
    if formation != 0 {
        let s = h.inspect(|world, _| {
            let f = formations::formation_fields_in(world, formation);
            let mut orientation = [0.0; 16];
            for (k, v) in f.mOrientation.iter().flatten().enumerate() {
                orientation[k] = *v;
            }
            FormationState { orientation, center: f.mCenter, heading: f.mHeading, b5c: f.mB5C }
        });
        for &v in &s.orientation {
            file.write_float(v);
        }
        write_point(file, &s.center);
        file.write_float(s.heading);
        file.write_bool(s.b5c);
    }
    let counts = h.inspect(|world, _| type_counts(world, g));
    file.write_ulong(counts.len() as u32);
    for (k, v) in counts {
        file.write_long(k as i32);
        file.write_long(v as i32);
    }
    let (kind_flags, f, u48, u58) = h.inspect(|world, _| {
        let gr = group_in(world, g);
        (gr.kind_flags, gr.fields, gr.u48.clone(), gr.u58.clone())
    });
    file.write_long(kind_flags);
    file.write_long(f.mAction);
    let destinations = h.inspect(|world, _| destinations(world, g));
    file.write_ulong(destinations.len() as u32);
    for (id, p) in &destinations {
        file.write_ulong(*id);
        write_point(file, p);
    }
    for list in [u48, u58] {
        file.write_ulong(list.len() as u32);
        for p in &list {
            write_point(file, p);
        }
    }
    for v in f.values() {
        file.write_float(v);
    }
    file.write_bool(f.mIsFinished);
    file.write_bool(f.mIsQueued);
    file.write_bool(f.mMovesTogether);
    file.write_bool(f.mIsSpecialAttack);
    let requests: Vec<(i64, PathRequest)> =
        h.inspect(|world, _| requests(world, g)).into_iter().filter(|(_, r)| r.path != 0).collect();
    file.write_ulong(requests.len() as u32);
    for (key, r) in &requests {
        file.write_long(*key as i32);
        file.write_ulong(r.unit_ids.len() as u32);
        for &id in &r.unit_ids {
            file.write_long(id);
        }
        file.write_long(r.flags_player);
        for &b in &r.flags {
            file.write_bool(b != 0);
        }
        file.write_long(r.l30);
        file.save_path(r.path);
    }
}

/// One active group from the saved game (`EELoadActiveGroup`): the first read error.
pub fn load_active<F: SaveIo + SavedPaths + ?Sized>(file: &mut F, g: &mut SavedGroup) -> i32 {
    let mut count: u32 = 0;
    let mut result = file.read_ulong(&mut count);
    let mut i = 0;
    while i < count && result == OK {
        let mut id: i32 = 0;
        let mut member = false;
        result = file.read_long(&mut id);
        if result == OK {
            result = file.read_bool(&mut member);
        }
        g.units.push((id, member));
        i += 1;
    }
    if result == OK {
        result = file.read_ulong(&mut g.formation_kind);
    }
    if result == OK && g.formation_kind != KEEP_FORMATION {
        let mut f = 0;
        while f < 16 && result == OK {
            result = file.read_float(&mut g.formation.orientation[f]);
            f += 1;
        }
        if result == OK {
            result = read_point(file, &mut g.formation.center);
        }
        if result == OK {
            result = file.read_float(&mut g.formation.heading);
        }
        if result == OK {
            result = file.read_bool(&mut g.formation.b5c);
        }
    }
    if result == OK {
        result = file.read_ulong(&mut count);
    }
    let mut i = 0;
    while i < count && result == OK {
        let (mut k, mut v): (i32, i32) = (0, 0);
        result = file.read_long(&mut k);
        if result == OK {
            result = file.read_long(&mut v);
        }
        g.type_counts.push((k, v));
        i += 1;
    }
    if result == OK {
        result = file.read_long(&mut g.kind_flags);
    }
    if result == OK {
        result = file.read_long(&mut g.action);
    }
    if result == OK {
        result = file.read_ulong(&mut count);
    }
    let mut i = 0;
    while i < count && result == OK {
        let mut id: u32 = 0;
        let mut p = [0.0f32; 3];
        result = file.read_ulong(&mut id);
        if result == OK {
            result = read_point(file, &mut p);
        }
        g.destinations.push((id as u32, p));
        i += 1;
    }
    for list in 0..2 {
        if result == OK {
            result = file.read_ulong(&mut count);
        }
        let mut i = 0;
        while i < count && result == OK {
            let mut p = [0.0f32; 3];
            result = read_point(file, &mut p);
            if list == 0 {
                g.u48.push(p);
            } else {
                g.u58.push(p);
            }
            i += 1;
        }
    }
    let mut v = 0;
    while v < 17 && result == OK {
        result = file.read_float(&mut g.values[v]);
        v += 1;
    }
    let mut f = 0;
    while f < 4 && result == OK {
        result = file.read_bool(&mut g.flags[f]);
        f += 1;
    }
    if result == OK {
        result = file.read_ulong(&mut count);
    }
    let mut i = 0;
    while i < count && result == OK {
        g.requests.push(SavedRequest::default());
        let r = g.requests.last_mut().expect("pushed");
        let mut ids: u32 = 0;
        result = file.read_long(&mut r.key);
        if result == OK {
            result = file.read_ulong(&mut ids);
        }
        let mut u = 0;
        while u < ids && result == OK {
            let mut id: i32 = 0;
            result = file.read_long(&mut id);
            r.unit_ids.push(id);
            u += 1;
        }
        if result == OK {
            result = file.read_long(&mut r.flags_player);
        }
        let mut f = 0;
        while f < 17 && result == OK {
            result = file.read_bool(&mut r.flags[f]);
            f += 1;
        }
        if result == OK {
            result = file.read_long(&mut r.l30);
        }
        if result == OK {
            let (e, request) = file.load_path();
            result = e;
            r.request = request;
        }
        i += 1;
    }
    result
}

/// The loaded requests released (a failed load, a player gone).
pub fn release_saved<H: GroupHost>(h: &mut H, groups: &mut [SavedGroup]) {
    for g in groups {
        for r in &mut g.requests {
            if r.request != 0 {
                h.path_dereference(r.request);
                r.request = 0;
            }
        }
    }
}

/// The waits a restore asks (`EEAwaitAutoPathRequest(id, attach)` with the group referenced and the key).
pub trait PathWaits {
    fn await_path(&mut self, request_id: i64, group: G, key: i64);
}

/// `EERestoreActiveGroup`: a new active group of the player with the saved members; a running request waits for its
/// graph search.
pub fn restore_active<H: GroupHost + PathWaits>(h: &mut H, player: u64, s: &mut SavedGroup) -> G {
    let g = new(h, GroupKind::Active, player, 0);
    for &(id, member) in &s.units {
        let Some(unit) = h.inspect(|_, records| records.complex_by_id(id as u32)) else { continue };
        base_add(h, g, unit);
        if member {
            unit_set_active_group(h, unit, g);
        }
    }
    apply_group_mutation(h, GroupSetup::Restore { group: raw_of(g), saved: s });
    for r in &mut s.requests {
        let path = std::mem::take(&mut r.request);
        if path != 0 {
            h.path_reference(path);
        }
        let mut flags = [0u8; 17];
        for (k, &b) in r.flags.iter().enumerate() {
            flags[k] = u8::from(b);
        }
        let request =
            PathRequest { path, unit_ids: r.unit_ids.clone(), flags_player: r.flags_player, flags, l30: r.l30 };
        h.path_dereference(path);
        let key = r.key as i64;
        apply_group_mutation(h, InstallRequest { group: g, key, request, restoring: true });
        if h.path_done(path) {
            continue;
        }
        reference_in(h, g);
        let id = h.path_id(path);
        h.await_path(id, g, key);
    }
    g
}

/// `EESaveActiveGroups`: per world player its running, then its pending active groups.
pub fn save_all<H: GroupHost, F: SaveIo + SavedPaths + ?Sized>(h: &mut H, file: &mut F) {
    // Freeze the slots in the file header, but visit each group list only
    // when its turn arrives. File and saved path callbacks can reenter.
    let players = h.inspect(|_, records| records.world_players());
    file.write_ulong(players.len() as u32);
    for &player in &players {
        for list in SAVED_LISTS {
            let groups: Vec<u64> = if player != 0 {
                h.inspect(|world, records| {
                    records
                        .player_groups(player, list)
                        .iter()
                        .copied()
                        .filter(|&g| world.groups().get_raw(g).is_some_and(|gr| gr.kind == GroupKind::Active))
                        .collect()
                })
            } else {
                Vec::new()
            };
            file.write_ulong(groups.len() as u32);
            for g in groups {
                save_active(h, g as G, file);
            }
        }
    }
}

/// `EELoadActiveGroups`: the saved groups per player and list (running, then pending), or the first read error
/// (the loaded requests released).
pub fn load_all<H: GroupHost, F: SaveIo + SavedPaths + ?Sized>(
    h: &mut H,
    file: &mut F,
) -> Result<Vec<Vec<SavedGroup>>, i32> {
    let mut lists: Vec<Vec<SavedGroup>> = Vec::new();
    let mut count: u32 = 0;
    let mut result = file.read_ulong(&mut count);
    let mut p: u32 = 0;
    while p < count.wrapping_mul(2) && result == OK {
        lists.push(Vec::new());
        let mut groups: u32 = 0;
        result = file.read_ulong(&mut groups);
        let mut i = 0;
        while i < groups && result == OK {
            let list = lists.last_mut().expect("pushed");
            list.push(SavedGroup::default());
            result = load_active(file, list.last_mut().expect("pushed"));
            i += 1;
        }
        p += 1;
    }
    if result != OK {
        for l in &mut lists {
            release_saved(h, l);
        }
        return Err(result);
    }
    Ok(lists)
}

/// The loaded groups back at the loaded game's first tick (`EELoadActiveGroups`' `EEAfterLoad`).
pub fn restore_all<H: GroupHost + PathWaits>(h: &mut H, lists: &mut [Vec<SavedGroup>]) {
    let players = h.inspect(|_, records| records.world_players());
    for (l, saved) in lists.iter_mut().enumerate() {
        let player = players.get(l / SAVED_LISTS.len()).copied().unwrap_or(0);
        if player == 0 {
            release_saved(h, saved);
            continue;
        }
        for s in saved.iter_mut() {
            let g = restore_active(h, player, s);
            h.player_groups_push(player, SAVED_LISTS[l % SAVED_LISTS.len()], g as u64);
        }
    }
}

// ---- the player's groups (EEPlayer's destructor, Reset, Clear, RemovalsDone and tick)

/// The player's running groups emptied and released, the list cleared (`~EEPlayer`, `Reset`, `Clear`).
pub fn release_running<H: GroupHost>(h: &mut H, player: u64) {
    for g in h.inspect(|_, records| records.player_groups(player, GroupList::Running).to_vec()) {
        clear(h, g as G);
        dereference(h, g as G);
    }
    h.player_groups_clear(player, GroupList::Running);
}

/// `~EEPlayer`'s other groups: the finished ones, the two selections and the 20 hot-key groups emptied and released.
pub fn release_others<H: GroupHost>(h: &mut H, player: u64) {
    let (groups, slots) = h.inspect(|_, records| {
        (records.player_groups(player, GroupList::Finished).to_vec(), records.player_group_slots(player))
    });
    for g in groups.into_iter().chain(slots.in_order()) {
        clear(h, g as G);
        dereference(h, g as G);
    }
}

/// `Reset`'s and `Clear`'s: the active selection and the 20 hot-key groups emptied.
pub fn clear_selections<H: GroupHost>(h: &mut H, player: u64) {
    let active = h.player_selection(player).active;
    clear(h, active as G);
    for i in 0..20 {
        let g = h.player_group(player, i);
        clear(h, g as G);
    }
}

/// `EEPlayer::RemovalsDone`: running groups left without units (not finished yet) finish; every finished group is
/// emptied, released, and released again out of the running groups it is in; the finished list cleared.
pub fn removals_done<H: GroupHost>(h: &mut H, player: u64) {
    for g in h.inspect(|_, records| records.player_groups(player, GroupList::Running).to_vec()) {
        if h.inspect(|world, records| {
            world.groups().get_raw(g).is_none_or(|gr| gr.units.is_empty())
                && !records.player_groups(player, GroupList::Finished).contains(&g)
        }) {
            finish(h, g as G);
        }
    }
    for g in h.inspect(|_, records| records.player_groups(player, GroupList::Finished).to_vec()) {
        clear(h, g as G);
        dereference(h, g as G);
        if h.inspect(|_, records| records.player_groups(player, GroupList::Running).contains(&g)) {
            dereference(h, g as G);
            h.player_groups_erase(player, GroupList::Running, g);
        }
    }
    h.player_groups_clear(player, GroupList::Finished);
}

/// The player tick's validation of its groups: the active selection, the selection, the 20 hot-key groups, the
/// running groups (those there when it starts).
pub fn validate_player<H: GroupHost>(h: &mut H, player: u64) {
    let (slots, running) = h.inspect(|_, records| {
        (records.player_group_slots(player), records.player_groups(player, GroupList::Running).to_vec())
    });
    let mut fixed = [0; 2 + crate::units::player_objects::EE_UNITS_PLAYER_HOT_KEY_GROUPS];
    fixed[..2].copy_from_slice(&[slots.active, slots.selected]);
    fixed[2..].copy_from_slice(&slots.hot_keys);
    validate_groups(h, &fixed);
    validate_groups(h, &running);
}

// ---- the player's group lists (the groups lane, round 2: were EEPlayer's mRunningGroups, mPendingGroups and
// mFinishedGroups, `std::vector<EEGroup*>`)

/// Running and pending groups participate in the save stream. A finished
/// group remains alive until the removal pass at the end of the tick.
#[derive(Clone, Copy, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub enum GroupList {
    Running,
    Pending,
    Finished,
}

const SAVED_LISTS: [GroupList; 2] = [GroupList::Running, GroupList::Pending];

/// Runs `f` mutably on player `p`'s owned group lists (`None` if `p` has no live group lists).
pub fn with_player_groups_mut<R>(p: u64, f: impl FnOnce(&mut EeUnitsPlayerGroups) -> R) -> Option<R> {
    crate::units::player::with_player_mut(p, |player| player.group_lists.as_mut().map(f)).flatten()
}

/// Lists keep the command order. The group bodies own the references.
#[derive(Debug, Default)]
pub struct EeUnitsPlayerGroups {
    pub running: Vec<u64>,
    pub pending: Vec<u64>,
    pub finished: Vec<u64>,
}
impl EeUnitsPlayerGroups {
    pub fn get(&self, list: GroupList) -> &[u64] {
        match list {
            GroupList::Running => &self.running,
            GroupList::Pending => &self.pending,
            GroupList::Finished => &self.finished,
        }
    }
    pub(super) fn get_mut(&mut self, list: GroupList) -> &mut Vec<u64> {
        match list {
            GroupList::Running => &mut self.running,
            GroupList::Pending => &mut self.pending,
            GroupList::Finished => &mut self.finished,
        }
    }
    /// Erase the first occurrence without disturbing the order of the rest.
    pub(super) fn erase_first(&mut self, list: GroupList, group: u64) {
        let entries = self.get_mut(list);
        if let Some(index) = entries.iter().position(|&g| g == group) {
            entries.remove(index);
        }
    }
    /// Pending references are still needed until `ReleasePendingUnits`.
    pub fn start_pending(&mut self) {
        self.running.extend_from_slice(&self.pending);
    }
}

enum NewGroup<'a> {
    Owned { player: u64, kind: GroupKind, index: i32 },
    Detached(&'a [u64]),
}

impl PlayerMutation for NewGroup<'_> {
    type Output = u64;

    fn apply_in(self, world: &mut World) -> u64 {
        let group = match self {
            Self::Owned { player, kind, index } => {
                let mut group = Group { player, kind, index, references: 1, ..Group::default() };
                if kind == GroupKind::Active {
                    group.fields.mAction = ACTION_IDLE;
                    group.fields.mIsFinished = false;
                    group.fields.mIsQueued = false;
                    group.fields.mMovesTogether = false;
                    group.fields.mIsSpecialAttack = false;
                }
                group.formation = formations::formation_new_in(world, 0);
                group
            }
            Self::Detached(units) => {
                Group { kind: GroupKind::Saved, references: 1, units: units.to_vec(), ..Group::default() }
            }
        };
        world.groups_mut().alloc(group).to_raw()
    }
}

/// Selected and saved groups have no ComputeValues callback. Allocate them
/// in reset order and install all handles before releasing running groups.
pub(super) struct ResetGroups(pub u64);

impl PlayerMutation for ResetGroups {
    type Output = PlayerGroupSlots;

    fn apply_in(self, world: &mut World) -> PlayerGroupSlots {
        use super::player_objects::{GroupHandle, SelectedGroupHandle};
        let mut create = |kind, index| NewGroup::Owned { player: self.0, kind, index }.apply_in(world);
        let slots = PlayerGroupSlots {
            active: create(GroupKind::Selected, 0),
            selected: create(GroupKind::Selected, 0),
            hot_keys: std::array::from_fn(|i| create(GroupKind::Saved, i as i32 + 1)),
        };
        if let Some(owner) = world.player_by_handle_mut(self.0) {
            owner.objects.mActiveGroup = SelectedGroupHandle::from_raw(slots.active as usize);
            owner.objects.mSelectedGroup = SelectedGroupHandle::from_raw(slots.selected as usize);
            owner.objects.mGroups = slots.hot_keys.map(|g| GroupHandle::from_raw(g as usize));
        }
        slots
    }
}

#[test]
fn menu_and_network_formations_target_distinct_live_selections() {
    use super::player::PlayerQuery;
    let mut world = World::new();
    let player = world.register_unplaced_player(Box::new(crate::world::Player::new()));
    let slots = ResetGroups(player).apply_in(&mut world);
    let saved = slots.hot_keys[3];
    world.groups_mut().get_raw_mut(slots.active).unwrap().saved_group = saved;
    let pending = formations::Formation::new(3).unwrap();
    // The send may run the network order before the menu hands over its reference.
    GroupSetup::Order { player, order: FormationOrder::Network { kind: 5, b5c: false } }.apply_in(&mut world);
    assert_eq!(SelectedFormation.read(&world, player), 0);
    let active = formation_of_in(&world, slots.active);
    assert_eq!(formation_of_in(&world, saved), active);
    let fields = formations::formation_fields_in(&world, active);
    assert_eq!(fields.mType, 5);
    assert!(!fields.mB5C);
    GroupSetup::Order { player, order: FormationOrder::Menu(pending) }.apply_in(&mut world);
    assert_eq!(SelectedFormation.read(&world, player), 3);
    let pending = formation_of_in(&world, slots.selected);
    assert_ne!(active, pending);
    assert!(formations::formation_fields_in(&world, pending).mB5C);
    assert_eq!(formation_of_in(&world, slots.active), active);
    assert_eq!(formation_of_in(&world, saved), active);
}

#[test]
fn reset_installs_two_selections_then_saved_groups_with_distinct_formations() {
    let mut world = World::new();
    let p = world.register_unplaced_player(Box::new(crate::world::Player::new()));
    let slots = ResetGroups(p).apply_in(&mut world);
    let objects = &world.player_by_handle(p).unwrap().objects;
    assert_eq!(objects.mActiveGroup.raw() as u64, slots.active);
    assert_eq!(objects.mSelectedGroup.raw() as u64, slots.selected);
    assert_eq!(objects.mGroups.map(|g| g.raw() as u64), slots.hot_keys);
    let mut seen = std::collections::BTreeSet::new();
    for (i, g) in [slots.active, slots.selected].into_iter().chain(slots.hot_keys).enumerate() {
        let group = world.groups().get_raw(g).unwrap();
        assert_eq!(group.player, p);
        assert_eq!(group.kind, if i < 2 { GroupKind::Selected } else { GroupKind::Saved });
        assert_eq!(group.index, i.saturating_sub(1) as i32);
        assert_eq!(group.references, 1);
        assert_ne!(group.formation, 0);
        assert!(seen.insert(group.formation));
    }
}

/// A plain group for GroupView tests. It owns no references.
pub fn detached(units: &[u64]) -> G {
    NewGroup::Detached(units).apply() as usize as G
}

/// Release the arena slot once all group-owned references have been dropped.
pub fn free_detached(g: G) {
    RetireGroup::Release { group: raw_of(g), formation: 0 }.apply();
}

#[test]
fn fixed_group_slots_keep_duplicates_and_save_the_last_matching_hot_key() {
    let mut slots = PlayerGroupSlots { active: 5, selected: 7, ..Default::default() };
    slots.hot_keys[2] = 30;
    slots.hot_keys[19] = 30;
    assert_eq!(slots.saved_index(30), 19);
    assert_eq!(slots.saved_index(7), u32::MAX);
    let order: Vec<_> = slots.in_order().collect();
    assert_eq!(order.len(), 22);
    assert_eq!(&order[..2], &[5, 7]);
    assert_eq!((order[4], order[21]), (30, 30));
}

#[test]
fn placement_tracks_each_member_and_keeps_the_virtual_position_separate() {
    use crate::units::kinds::{EE_OBJECT_COMPLEX_UNIT, EE_OBJECT_UNIT};
    use crate::world::{unit::Unit, unit_class::UnitClass};
    let mut w = World::new();
    let f = formations::formation_new_in(&mut w, 0);
    let id = crate::ids::ClassId::new(1);
    let mut class = UnitClass::new();
    class.fields.mMaxVelocity = 0.75;
    class.fields.mInnerCollisionSphere = 0.125;
    class.fields.mOuterCollisionSphere = 0.25;
    w.unit_classes_mut().insert(id, class);
    let mut complex = Box::new(Unit::new(true));
    complex.rts.mObjectKind.mValue = EE_OBJECT_COMPLEX_UNIT;
    complex.unit.mUnitClass = Some(id);
    complex.physical_model.location.m[0][3] = 6.25;
    let (link, c) = w.units_mut().insert(complex, false);
    w.units_mut().get_mut(link).unwrap().unit.mComplexUnit = Some(link);
    let mut simple = Box::new(Unit::new(false));
    simple.rts.mObjectKind.mValue = EE_OBJECT_UNIT;
    simple.rts.mTileX = 3;
    simple.rts.mTileY = 4;
    simple.unit.mUnitClass = Some(id);
    simple.unit.mComplexUnit = Some(link);
    let (_, s) = w.units_mut().insert(simple, false);
    let g = w.groups_mut().alloc(Group { formation: f, units: vec![c, s, c], ..Default::default() }).to_raw();
    let layout = Arrange { group: g, center: [8., 9., 0.], facing: super::ag::FormationFacing::Current }
        .apply_in(&mut w)
        .unwrap();
    assert_eq!(layout.slots.len(), 3);
    assert_eq!(layout.members.iter().map(|m| m.unit).collect::<Vec<_>>(), [c, s, c]);
    assert_eq!(layout.members[0].position[0], 6.25);
    assert_eq!(layout.members[1].position, [3.5, 4.5, 0.0]);
    assert_eq!(layout.members[1].location[0], 6.25);
    assert_eq!(layout.members[2].max_velocity, 0.75);
    assert_eq!(layout.members[2].inner_sphere, 0.125);

    // Removing the original first member exposes the simple unit's tile
    // (3,4), not its linked complex unit's physical position.
    let goal = super::goal_obj::goal_new_in(&mut w, super::rust_goal::GOAL_UNLOAD_TRANSPORT, false, 0);
    w.goals_mut().set_kind_state(goal, crate::world::GoalKind::Unload(super::unload::EMPTY));
    w.groups_mut().get_raw_mut(g).unwrap().units.remove(0);
    let facing = super::ag::FormationFacing::Unload(goal);
    let plan = Arrange { group: g, center: [5., 7., 0.], facing };
    assert_eq!(plan.apply_in(&mut w).unwrap().members.len(), 2);
    let state = formations::formation_fields_in(&w, f);
    assert_eq!(state.mHeading, ee_base::math::um::um_arctan2(3., -4.));
    w.groups_mut().get_raw_mut(g).unwrap().units.clear();
    let empty = Arrange { group: g, center: [1., 2., 0.], facing: super::ag::FormationFacing::Current };
    assert!(empty.apply_in(&mut w).is_none());
    assert_eq!(formations::formation_fields_in(&w, f).mCenter, [5., 7., 0.]);
}

#[test]
fn membership_moves_retain_the_group_and_clear_only_the_unit_destination() {
    use crate::units::step::UnitStep;
    let mut world = World::new();
    let (id, handle) = world.units_mut().insert(Box::new(crate::world::Unit::new(true)), true);
    world.units_mut().get_mut(id).unwrap().rts.mUnitID = 420;
    let key = world.groups_mut().alloc(Group { references: 1, ..Group::default() });
    let raw = key.to_raw();
    assert_eq!(UnitStep::new(&mut world, handle, false).change_membership(Membership::Join(raw)), 420);
    assert_eq!(world.units().get(id).unwrap().complex.mActiveGroup, Some(key));
    UnitStep::new(&mut world, handle, false).reserve_destination(None, [1.; 3]);
    let group = world.groups_mut().get_raw_mut(raw).unwrap();
    assert_eq!(group.references, 2);
    assert_eq!(group.destinations.get(&420), Some(&[1.; 3]));
    group.destinations.insert(421, [2.; 3]);
    // Releasing the old reference precedes the membership change.
    group.references -= 1;
    assert_eq!(UnitStep::new(&mut world, handle, false).change_membership(Membership::Remove(raw)), 420);
    assert_eq!(world.units().get(id).unwrap().complex.mActiveGroup, None);
    UnitStep::new(&mut world, handle, false).reserve_destination(None, [3.; 3]);
    let group = world.groups().get_raw(raw).unwrap();
    assert_eq!(group.references, 1);
    assert!(!group.destinations.contains_key(&420));
    assert!(group.destinations.contains_key(&421));
}

#[test]
fn flight_rescale_rounds_up_and_keeps_nonpositive_results_unchanged() {
    use crate::units::step::UnitStep;
    let mut world = World::new();
    let (id, handle) = world.units_mut().insert(Box::new(crate::world::Unit::new(true)), true);
    for (time, old, new, expected) in [(3, 4, 9, 7), (1, 4, 0, 1), (0, 10, 20, 0), (-1, 10, 20, -1)] {
        world.units_mut().get_mut(id).unwrap().complex.mFlightTime = time;
        UnitStep::new(&mut world, handle, false).rescale_flight_time(old, new);
        assert_eq!(world.units().get(id).unwrap().complex.mFlightTime, expected);
    }
}

#[test]
fn path_edits_preserve_duplicate_keys_and_consume_the_first_member_in_key_order() {
    let mut world = World::new();
    let group = world.groups_mut().alloc(Group::default()).to_raw() as G;
    let install = |key, path, ids, restoring| InstallRequest {
        group,
        key,
        request: PathRequest { path, unit_ids: ids, ..Default::default() },
        restoring,
    };
    install(4, 29, vec![20], false).apply_in(&mut world);
    install(2, 17, vec![20, 20], false).apply_in(&mut world);
    install(2, 88, vec![20], false).apply_in(&mut world);
    assert_eq!(remove_path_member(&mut world, group, 20), None);
    assert_eq!(remove_path_member(&mut world, group, 20), Some(17));
    assert_eq!(remove_path_member(&mut world, group, 20), Some(29));
    install(2, 66, vec![21], true).apply_in(&mut world);
    AttachPath(group, 2, 67).apply_in(&mut world);
    let restored = TakeRequest(group, 2).apply_in(&mut world).unwrap();
    assert_eq!((restored.path, restored.unit_ids), (67, vec![21]));
    assert!(TakeRequest(group, 2).apply_in(&mut world).is_none());
}
