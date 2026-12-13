//! `EEAIAStarView` whole (AI Thread cluster, round 4): the world as the AI's tile A* searches see it. Every read the
//! goals and the modifiers make of the live world is one callback of `EeAStarViewCallbacks` over an
//! `EeAStarWorldView` (the map and whether the view is quiet), one query per fact of one tile. The searches' capture
//! (ASRN) notes each answer of a view that is not quiet, as the C++ view did (`Note`, the query numbers below).
//!
//! The reads go through the world views (`crate::world`) and the continent manager's Rust record; a unit's
//! `IsPassableBy` and the physics stream's draw are the units' (pm_host.rs `passable_by`, `physics_random`), the
//! continent manager's `GetPathAreaAt` and `GetHillAt` the CNTQ queries (`ee_astar_view_cm_*`). The goals' modifiers
//! are Rust objects (`modifier_obj.rs`).
//!
//! The decisions are pure functions over the facts read (`blocks_area`, `resource_kind`, `crowd_step`, ...), which
//! the unit tests check without a world.

#![allow(clippy::unnecessary_cast)] // c_long is i32 on Windows, i64 on LP64

use crate::astar::area_goals::{EeAStarBlocker, EeAStarContinentInfo, EeAStarPathAreaInfo};
use crate::astar::cm::EeAStarCmRecord;
use crate::astar::ffi::EeAStarViewCallbacks;
use crate::astar::modifier_obj;
use crate::astar::modifiers::{Skip, Unit};
use crate::astar::objects;
use crate::astar::search_note;
use crate::world::{MapView, TileView, UnitView, WorldRead, WorldView};
use std::ffi::c_void;
use std::sync::atomic::Ordering;

// ---- the C++ facts

#[cfg(not(test))]
use crate::units::pm_host::{passable_by, physics_random};

/// The manager's `GetPathAreaAt` and `GetHillAt` as the view asks them: the queries with their CNTQ records
/// (cm_queries.rs; 0 before the manager is registered).
pub(crate) fn view_path_area_at(x: i32, y: i32) -> u64 {
    view_area_at(crate::astar::cm_queries::CmArea::PathArea, x, y)
}

pub(crate) fn view_hill_at(x: i32, y: i32) -> u64 {
    view_area_at(crate::astar::cm_queries::CmArea::Hill, x, y)
}

fn view_area_at(kind: crate::astar::cm_queries::CmArea, x: i32, y: i32) -> u64 {
    cm().map_or(0, |r| r.area_at(kind, x as i32, y as i32))
}

#[cfg(test)]
pub(crate) mod cpp {
    pub(super) fn passable_by(_u: u64, _w: u64) -> bool {
        true
    }
    pub(super) fn physics_random() -> f32 {
        0.5
    }
}
#[cfg(test)]
use cpp::*;

/// A view of the world: `map` the search's map (an `EEMap*`), `quiet` a modifier's view whose answers are not noted.
#[derive(Debug)]
pub struct EeAStarWorldView {
    pub map: u64,
    pub quiet: bool,
    pub(crate) notes: search_note::Notes,
    #[cfg(test)]
    pub(crate) terrain_rows: Vec<Vec<u8>>,
    pub(crate) choke: Option<Box<crate::astar::choke::Grids>>,
}

impl Default for EeAStarWorldView {
    fn default() -> Self {
        Self {
            map: 0,
            quiet: true,
            choke: None,
            notes: Default::default(),
            #[cfg(test)]
            terrain_rows: Vec::new(),
        }
    }
}

/// Registers the continent manager's record the views read (EEAIRegisterContinentState).
///
/// # Safety
/// `r` the global manager's record, live for the program.
pub fn ee_astar_world_view_set_manager(r: *mut EeAStarCmRecord) {
    write_world(|world| *world.continent_record.get_mut() = r);
}

/// The registered record to change (null before it is registered).
pub fn cm_ptr() -> *mut EeAStarCmRecord {
    read_world(|world| world.continent_record.load(Ordering::Relaxed))
}

pub fn cm() -> Option<&'static EeAStarCmRecord> {
    let p = cm_ptr();
    // SAFETY: a live record of this type (host contract, unverified: census-laundering.md)
    (!p.is_null()).then(|| unsafe { &*p })
}

/// The registered record, once the game has made it (its queries' callers run after).
pub fn registered() -> &'static EeAStarCmRecord {
    cm().expect("the continent manager's record is registered")
}

// ---- the query numbers the capture notes (the C++ view's enum)
const Q_HAS_TILE: i32 = 1;
const Q_TERRAIN: i32 = 2;
const Q_EDGE: i32 = 3;
const Q_HAS_UNITS: i32 = 4;
const Q_AI_VALUE: i32 = 5;
const Q_HEIGHT_LEVEL: i32 = 6;
const Q_CONTINENT_ID: i32 = 7;
const Q_CONTINENT_AT: i32 = 8;
const Q_TILE_FLAG: i32 = 9;
const Q_TILE_VALUE: i32 = 10;
const Q_PATH_AREA_AT: i32 = 11;
const Q_PATH_AREA: i32 = 12;
const Q_STORED_PATH_AREA_ID: i32 = 13;
const Q_CHOKE_TILE: i32 = 14;
const Q_RESOURCE_KIND: i32 = 15;
const Q_HAS_BLOCKER: i32 = 16;
const Q_FIRST_BLOCKER_ID: i32 = 17;
const Q_FIRST_BLOCKER: i32 = 18;
const Q_FIRST_OBSTACLE_ID: i32 = 19;
const Q_OWN_WALL_FIRST: i32 = 20;
const Q_AREA_GATE_OWNER: i32 = 21;
const Q_SECTOR_GATE_OWNER: i32 = 22;
const Q_LIVE_DOCK: i32 = 23;
const Q_LIVE_SPACE_DOCK: i32 = 24;
const Q_CAN_MOVE_ON: i32 = 25;
const Q_ARE_PASSABLE: i32 = 26;
const Q_CROWD_COST: i32 = 27;
const Q_IS_WIDE: i32 = 28;
const Q_FORMATION_RANK: i32 = 29;
const Q_IGNORES_FORMATION: i32 = 30;
const Q_RANK_PROBE: i32 = 31;
const Q_CAN_ENTER: i32 = 32;
const Q_MODIFIER_COST: i32 = 33;

/// `kAStarEventView`
const EV_VIEW: u8 = b'V';

// ---- the game's constants the reads test
pub(crate) const CATEGORY_RESOURCE: u64 = 1;
pub(crate) const CATEGORY_SUBMERGED_NAVAL: u64 = 0xa;
pub(crate) const CATEGORY_NAVAL_BUILDING: u64 = 0x15;
pub(crate) const CATEGORY_GATE: u64 = 0x19;
pub(crate) const CATEGORY_SEA_ANIMAL: u64 = 0x1b;
const TYPE_DOCK: u64 = 0x24;
const TYPE_NAVY_YARD: u64 = 0x41;
const TYPE_SPACE_DOCK: u64 = 0x2d8;
const TYPE_SPACE_TURRET: u64 = 0x302;
const TYPE_ORBITAL_SPACE_STATION: u64 = 0x31f;
pub(crate) const RESOURCE_WOOD: i64 = 3;
const TERRAIN_DEEP_WATER: i64 = 1;
const MOVEMENT_SEA: u8 = 4;
const MOVEMENT_SPACE: u8 = 8;
const ACTION_ATTACK_ENEMY_UNIT: u32 = 2001;
const ACTION_IDLE: u32 = 5000;
/// the path goals' full hit point fraction (.rdata 0x439ff4)
const FULL: f32 = 1.0;

// ---- the pure decisions

/// What the area fills read of a unit on a tile.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub(crate) struct TileUnit {
    pub id: u32,
    pub hit_points: i64,
    pub category: u64,
    pub unit_type: u64,
    pub blocks_tile: bool,
    pub is_wall: bool,
    pub foundation: bool,
    pub player_id: i32,
}

impl TileUnit {
    fn alive_or_resource(&self) -> bool {
        self.hit_points > 0 || self.category == CATEGORY_RESOURCE
    }
    /// The area fills' blocker: (it blocks tiles or is a gate), not a foundation, alive or a resource.
    pub(crate) fn blocks_area(&self) -> bool {
        (self.blocks_tile || self.category == CATEGORY_GATE) && !self.foundation && self.alive_or_resource()
    }
    /// `GetFirstObstacleID`'s test (the same facts in its own order).
    pub(crate) fn is_obstacle(&self) -> bool {
        self.alive_or_resource() && ((self.blocks_tile && !self.foundation) || self.category == CATEGORY_GATE)
    }
}

/// `EEAIGetResourceKind`: the wood kind of a tree type (1 maples, spruces and cacti; 3 the palms and late trees; 2
/// others).
pub(crate) fn resource_kind(unit_type: u64) -> i32 {
    match unit_type {
        0xee | 0xef | 0x151..=0x158 => 1,
        0x159 | 0x15a | 0x15e..=0x161 => 3,
        _ => 2,
    }
}

/// `GetHeightLevel`: `UMFloor(height / (step * 0.5f) + 0.00001f)`.
pub(crate) fn height_level(height: f32, step: f32) -> i32 {
    ee_base::math::um::floor(height / (step * 0.5f32) + 0.00001f32)
}

/// What the crowd cost and the step blockers read of a unit with a complex unit.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub(crate) struct Mover {
    pub handle: u64,
    pub collidable: bool,
    pub foundation: bool,
    pub active_group: u64,
    pub collision_radius: f32,
    pub command_type: u32,
    pub velocity: f32,
    pub domains: u8,
    pub category: u64,
    pub air_traffic_type: i64,
}

/// One unit's part of `GetCrowdCost` for `walker` (its group and whether its class's inner sphere is small).
pub(crate) fn crowd_step(u: &Mover, walker: u64, walker_group: u64, walker_small: bool) -> i32 {
    if u.handle == walker || !u.collidable || u.foundation {
        return 0;
    }
    if u.active_group != 0 && u.active_group == walker_group && u.collision_radius < FULL {
        return 0;
    }
    if u.command_type != ACTION_IDLE && u.command_type != ACTION_ATTACK_ENEMY_UNIT {
        return 0;
    }
    if u.collision_radius >= FULL && walker_small {
        150
    } else {
        50
    }
}

fn submerged(category: u64) -> bool {
    category == CATEGORY_SUBMERGED_NAVAL || category == CATEGORY_SEA_ANIMAL
}

/// `EEAStarIsSeaBlocker` (the walker's handle, group and category).
pub(crate) fn sea_blocker(u: &Mover, walker: u64, walker_group: u64, walker_category: u64) -> bool {
    if u.velocity != 0.0 || u.handle == walker {
        return false;
    }
    if u.domains & MOVEMENT_SEA == 0 || !u.collidable {
        return false;
    }
    (u.active_group == 0
        || u.active_group != walker_group
        || (u.category == CATEGORY_NAVAL_BUILDING && u.air_traffic_type != 0))
        && submerged(u.category) == submerged(walker_category)
}

/// `EEAStarIsLandBlocker` (the space walkers' step blocker).
pub(crate) fn land_blocker(u: &Mover, walker: u64, walker_group: u64) -> bool {
    if u.velocity != 0.0 || u.handle == walker {
        return false;
    }
    u.domains & MOVEMENT_SPACE != 0 && u.collidable && (u.active_group == 0 || u.active_group != walker_group)
}

// ---- the reads

pub(crate) fn token() -> WorldRead {
    crate::scenario::world_views::token()
}

fn note(v: &EeAStarWorldView, q: i32, x: i32, y: i32, answer: i32, arg: i32, arg2: i32) -> i32 {
    if v.quiet {
        return answer;
    }
    v.notes.answer(EV_VIEW, [q, x, y, arg, arg2], answer)
}

fn note_bool(v: &EeAStarWorldView, q: i32, x: i32, y: i32, answer: bool, arg: i32, arg2: i32) -> bool {
    note(v, q, x, y, i32::from(answer), arg, arg2) != 0
}

fn map<'t>(t: &'t WorldRead, v: &EeAStarWorldView) -> Option<MapView<'t>> {
    if v.map == 0 {
        return None;
    }
    world_map(t)
}

fn world_map(t: &WorldRead) -> Option<MapView<'_>> {
    WorldView::global(t).and_then(|w| w.map())
}

fn tile<'t>(t: &'t WorldRead, v: &EeAStarWorldView, x: i32, y: i32) -> Option<TileView<'t>> {
    map(t, v).and_then(|m| m.tile(i64::from(x), i64::from(y)))
}

/// Shared read access to the simulation [`crate::World`] at an `astar` boundary.
pub(crate) fn read_world<R>(f: impl FnOnce(&crate::World) -> R) -> R {
    crate::scenario::world_views::read_world(f)
}

/// Exclusive write access to the simulation [`crate::World`] at an `astar` boundary.
pub(crate) fn write_world<R>(f: impl FnOnce(&mut crate::World) -> R) -> R {
    crate::scenario::world_views::write_world(f)
}

/// Resolves a unit handle to its typed [`crate::ids::UnitId`] against `w`.
pub(crate) fn unit_id_in(w: &crate::World, handle: u64) -> Option<crate::ids::UnitId> {
    crate::scenario::world_views::unit_id_in(w, handle)
}

/// Resolve the handle and its record in the same arena under one read.
pub(crate) fn unit_view<'t>(t: &'t WorldRead, handle: u64) -> Option<UnitView<'t>> {
    read_world(|w| UnitView::of_id_in(t, w, unit_id_in(w, handle)?))
}

/// Reads plain fields of the unit at `handle` under a single [`crate::World`] read lock.
pub(crate) fn read_unit<R>(handle: u64, f: impl FnOnce(&crate::world::Unit) -> R) -> Option<R> {
    crate::scenario::world_views::read_unit(handle, f)
}

fn unit<'t>(t: &'t WorldRead, h: Unit) -> Option<UnitView<'t>> {
    unit_view(t, h as u64)
}

/// `IsFoundation()` (the complex unit's member; a plain unit is none).
fn foundation(u: &UnitView<'_>) -> bool {
    u.is_complex() && u.complex_fields().mIsFoundation
}

/// The original view treats the map handle as an enabled flag and reads
/// the current map. Keep all tile and occupant lookups in that same World.
fn tile_in<'w>(world: &'w crate::World, v: &EeAStarWorldView, x: i32, y: i32) -> Option<TileView<'w>> {
    if v.map == 0 {
        return None;
    }
    world.map()?.tile(i64::from(x), i64::from(y)).map(TileView::from_tile)
}

fn tile_unit(world: &crate::World, u: &UnitView<'_>) -> TileUnit {
    let c = u.class_in(world);
    TileUnit {
        id: u.id(),
        hit_points: u.hit_points(),
        category: c.map_or(0, |c| c.category()),
        unit_type: c.map_or(0, |c| c.unit_type()),
        blocks_tile: c.is_some_and(|c| c.blocks_tile()),
        is_wall: c.is_some_and(|c| c.wall()),
        foundation: foundation(u),
        player_id: u.player_in(world).map_or(0, |p| p.id() as i32),
    }
}

/// The tile's units' facts in the list's order (a node without a unit skipped).
fn tile_units(v: &EeAStarWorldView, x: i32, y: i32) -> Vec<TileUnit> {
    read_world(|world| {
        let Some(tile) = tile_in(world, v, x, y) else { return Vec::new() };
        tile.units_in(world).flatten().map(|u| tile_unit(world, &u)).collect()
    })
}

fn mover(world: &crate::World, u: &UnitView<'_>) -> Mover {
    let c = u.class_in(world);
    let f = c.map(|c| &c.unit_class().fields);
    let complex = u.complex_fields();
    Mover {
        handle: u.handle(),
        collidable: f.is_some_and(|f| f.mIsCollidable),
        foundation: foundation(u),
        active_group: u.active_group_handle(),
        collision_radius: complex.mCollisionRadius,
        command_type: u.command_type(),
        velocity: complex.mVelocity,
        domains: f.map_or(0, |f| f.mDomains),
        category: c.map_or(0, |c| c.category()),
        air_traffic_type: f.map_or(0, |f| f.mAirTrafficType as i64),
    }
}

/// The complex units of the tile's units (`theNode->mUnit->mComplexUnit`, none skipped), in order.
fn tile_movers<'w>(world: &'w crate::World, v: &EeAStarWorldView, x: i32, y: i32) -> impl Iterator<Item = Mover> + 'w {
    tile_in(world, v, x, y)
        .into_iter()
        .flat_map(move |tl| tl.units_in(world))
        .flatten()
        .filter_map(move |u| u.complex_unit_in(world))
        .map(move |u| mover(world, &u))
}

fn walker_sphere(world: &crate::World, w: &UnitView<'_>) -> f32 {
    w.class_in(world).map_or(0.0, |c| c.unit_class().fields.mInnerCollisionSphere)
}

fn can_move_on_terrain(world: &crate::World, w: &UnitView<'_>, terrain: i32) -> bool {
    let Some(c) = w.class_in(world) else { return false };
    let stats = w.stats();
    crate::units::cls_answers::can_move_on_terrain(
        &c.unit_class().fields,
        stats.as_ref().map(|s| &s.upgrade().fields),
        terrain,
    )
}

/// `EEAIHasResourceUnit`: the wood kind of the first wood unit on a tile not in deep water, 0 if none.
pub(crate) fn tile_resource_kind(tl: Option<TileView<'_>>) -> i32 {
    read_world(|world| tile_resource_kind_in(world, tl))
}

pub(crate) fn tile_resource_kind_in(world: &crate::World, tl: Option<TileView<'_>>) -> i32 {
    let Some(tl) = tl else { return 0 };
    if tl.terrain_type() == TERRAIN_DEEP_WATER {
        return 0;
    }
    for u in tl.units_in(world).flatten() {
        let Some(c) = u.class_in(world) else { continue };
        let r: i32 = c.unit_class().fields.mResourceType;
        if r as i64 == RESOURCE_WOOD {
            return resource_kind(c.unit_type());
        }
    }
    0
}

/// The manager's inline `GetContinentID(x, y)`.
fn continent_id(x: i32, y: i32) -> u16 {
    let Some(r) = cm() else { return 0 };
    match r.grid_continent_id(x, y) {
        Some(id) => id,
        None => {
            let c = r.find_continent(x, y);
            objects::with_continent(c, |rec| rec.id).unwrap_or(0)
        }
    }
}

fn table_entry(t: crate::astar::cm::EeAStarCmTable, index: usize) -> u64 {
    cm().and_then(|r| r.tables().tables[t as usize].get(index).copied()).unwrap_or(0)
}

/// `GetTileFlag`: the world map's tile's AI value, 0 off it.
fn tile_flag(x: i32, y: i32) -> i32 {
    let t = token();
    world_map(&t).and_then(|m| m.tile(i64::from(x), i64::from(y))).map_or(0, |tl| i32::from(tl.ai_value()))
}

/// `EEAIContinentManager::GetTileFlag(x, y)`: the map tile's `mAIValue`, 0 off the map.
pub fn ee_astar_tile_flag(x: i32, y: i32) -> i32 {
    let t = token();
    world_map(&t).and_then(|m| m.tile(x as i64, y as i64)).map_or(0, |tl| tl.ai_value() as i32)
}

fn path_area_info(h: u64) -> EeAStarPathAreaInfo {
    objects::with_path_area(h, |p| EeAStarPathAreaInfo {
        found: true,
        id: p.id,
        continent_id: p.continent_id,
        kind: p.kind as i32,
    })
    .unwrap_or_default()
}

// ---- the callbacks

fn has_tile(v: &EeAStarWorldView, x: i32, y: i32) -> bool {
    let t = token();
    note_bool(v, Q_HAS_TILE, x, y, tile(&t, v, x, y).is_some(), 0, 0)
}

fn terrain(v: &EeAStarWorldView, x: i32, y: i32) -> i32 {
    let t = token();
    let a = tile(&t, v, x, y).map_or(0, |tl| tl.terrain_type() as i32);
    note(v, Q_TERRAIN, x, y, a, 0, 0)
}

fn is_edge(v: &EeAStarWorldView, x: i32, y: i32) -> bool {
    let t = token();
    let a = map(&t, v).is_some_and(|m| {
        let r = &m.as_map().rts;
        let (a, b, c): (i32, i32, i32) = (r.mL195608, r.mL19560C, r.mL195610);
        x.wrapping_add(y) == a || y.wrapping_sub(x) == c || x.wrapping_add(y) == b || x.wrapping_sub(y) == c
    });
    note_bool(v, Q_EDGE, x, y, a, 0, 0)
}

fn has_units(v: &EeAStarWorldView, x: i32, y: i32) -> bool {
    let t = token();
    let a = tile(&t, v, x, y).is_some_and(|tl| tl.units().next().is_some());
    note_bool(v, Q_HAS_UNITS, x, y, a, 0, 0)
}

fn ai_value(v: &EeAStarWorldView, x: i32, y: i32) -> i32 {
    let t = token();
    let a = tile(&t, v, x, y).map_or(0, |tl| i32::from(tl.ai_value()));
    note(v, Q_AI_VALUE, x, y, a, 0, 0)
}

fn height_level_cb(v: &EeAStarWorldView, x: i32, y: i32) -> i32 {
    let t = token();
    let a = map(&t, v).map_or(0, |m| {
        let step: f32 = m.as_map().rts.mF1955F4;
        m.tile(i64::from(x), i64::from(y)).map_or(0, |tl| height_level(tl.height(), step))
    });
    note(v, Q_HEIGHT_LEVEL, x, y, a, 0, 0)
}

fn continent_id_cb(v: &EeAStarWorldView, x: i32, y: i32) -> u16 {
    note(v, Q_CONTINENT_ID, x, y, i32::from(continent_id(x, y)), 0, 0) as u16
}

fn continent_at(v: &EeAStarWorldView, x: i32, y: i32) -> EeAStarContinentInfo {
    let c = table_entry(crate::astar::cm::EeAStarCmTable::Continents, usize::from(continent_id(x, y)));
    let info =
        objects::with_continent(c, |r| EeAStarContinentInfo { id: r.id, category: r.category }).unwrap_or_default();
    note(v, Q_CONTINENT_AT, x, y, i32::from(info.id), i32::from(info.category), 0);
    info
}

fn tile_flag_cb(v: &EeAStarWorldView, x: i32, y: i32) -> i32 {
    note(v, Q_TILE_FLAG, x, y, tile_flag(x, y), 0, 0)
}

fn tile_value(v: &EeAStarWorldView, x: i32, y: i32) -> i32 {
    let a = match cm() {
        Some(r) if r.tile_values.is_some() => {
            let at = (r.width as i32).wrapping_mul(x).wrapping_add(y);
            // the manager's value grid, as the C++ indexed it
            r.tile_values.as_ref().and_then(|g| g.get(at as usize)).map_or(0, |&v| v as i32)
        }
        _ => tile_flag(x, y),
    };
    note(v, Q_TILE_VALUE, x, y, a, 0, 0)
}

fn path_area_at(v: &EeAStarWorldView, x: i32, y: i32) -> EeAStarPathAreaInfo {
    let info = path_area_info(view_path_area_at(x, y));
    note(v, Q_PATH_AREA_AT, x, y, i32::from(info.found), i32::from(info.id), i32::from(info.continent_id));
    note(v, Q_PATH_AREA_AT, x, y, info.kind, 0, 0);
    info
}

fn path_area(v: &EeAStarWorldView, id: u16) -> EeAStarPathAreaInfo {
    let info = path_area_info(table_entry(crate::astar::cm::EeAStarCmTable::PathAreas, usize::from(id)));
    note(v, Q_PATH_AREA, i32::from(id), 0, i32::from(info.id), i32::from(info.continent_id), info.kind);
    EeAStarPathAreaInfo { found: true, ..info }
}

fn stored_path_area_id(
    v: &EeAStarWorldView,
    storage: Option<&crate::astar::flood::EeAStarFlood>,
    x: i32,
    y: i32,
) -> u16 {
    let a = storage.map_or(0, |s| s.id_at(x, y));
    note(v, Q_STORED_PATH_AREA_ID, x, y, a as i32, 0, 0) as u16
}

fn choke_tile(v: &EeAStarWorldView, index: i32) -> Option<u32> {
    let s = v.choke.as_ref().and_then(|grids| grids.choke_tile(index));
    match s {
        Some(s) => note_bool(v, Q_CHOKE_TILE, index, 0, true, s as i32, 0).then_some(s),
        None => {
            note_bool(v, Q_CHOKE_TILE, index, 0, false, 0, 0);
            None
        }
    }
}

fn resource_kind_cb(v: &EeAStarWorldView, x: i32, y: i32) -> i32 {
    note(v, Q_RESOURCE_KIND, x, y, read_world(|world| tile_resource_kind_in(world, tile_in(world, v, x, y))), 0, 0)
}

fn has_blocker(v: &EeAStarWorldView, x: i32, y: i32) -> bool {
    let a = tile_units(v, x, y).iter().any(TileUnit::blocks_area);
    note_bool(v, Q_HAS_BLOCKER, x, y, a, 0, 0)
}

fn first_blocker_id(v: &EeAStarWorldView, x: i32, y: i32) -> i32 {
    let a = tile_units(v, x, y).iter().find(|u| u.blocks_area()).map_or(-1, |u| u.id as i32);
    note(v, Q_FIRST_BLOCKER_ID, x, y, a, 0, 0)
}

fn first_blocker(v: &EeAStarWorldView, x: i32, y: i32) -> EeAStarBlocker {
    let b = tile_units(v, x, y).iter().find(|u| u.blocks_area()).map_or(
        EeAStarBlocker { found: false, unit_id: -1, player_id: 0, is_gate: false, is_wall: false },
        |u| EeAStarBlocker {
            found: true,
            unit_id: u.id as i32,
            player_id: u.player_id,
            is_gate: u.category == CATEGORY_GATE,
            is_wall: u.is_wall,
        },
    );
    note(v, Q_FIRST_BLOCKER, x, y, i32::from(b.found), b.unit_id, b.player_id);
    note(v, Q_FIRST_BLOCKER, x, y, i32::from(b.is_gate), i32::from(b.is_wall), 0);
    b
}

fn first_obstacle_id(v: &EeAStarWorldView, x: i32, y: i32) -> i32 {
    let a = tile_units(v, x, y).iter().find(|u| u.is_obstacle()).map_or(-1, |u| u.id as i32);
    note(v, Q_FIRST_OBSTACLE_ID, x, y, a, 0, 0)
}

fn own_wall_first(v: &EeAStarWorldView, x: i32, y: i32, player_id: i32) -> bool {
    for u in tile_units(v, x, y) {
        if u.is_wall && u.hit_points > 0 && u.category != CATEGORY_GATE && u.player_id == player_id && !u.foundation {
            return note_bool(v, Q_OWN_WALL_FIRST, x, y, true, player_id, 0);
        }
        if u.blocks_area() {
            return note_bool(v, Q_OWN_WALL_FIRST, x, y, false, player_id, 0);
        }
    }
    note_bool(v, Q_OWN_WALL_FIRST, x, y, false, player_id, 0)
}

fn area_gate_owner(v: &EeAStarWorldView, x: i32, y: i32, player_id: i32) -> i32 {
    for u in tile_units(v, x, y) {
        if !(u.hit_points > 0) && u.category != CATEGORY_RESOURCE {
            continue;
        }
        if u.category == CATEGORY_GATE && u.player_id == player_id {
            return note(v, Q_AREA_GATE_OWNER, x, y, u.id as i32, player_id, 0);
        }
        if (u.blocks_tile || u.category == CATEGORY_GATE) && !u.foundation {
            return note(v, Q_AREA_GATE_OWNER, x, y, u.id as i32, player_id, 0);
        }
    }
    note(v, Q_AREA_GATE_OWNER, x, y, -1, player_id, 0)
}

fn sector_gate_owner(v: &EeAStarWorldView, x: i32, y: i32, player_id: i32) -> i32 {
    for u in tile_units(v, x, y) {
        if (u.category == CATEGORY_GATE && u.hit_points > 0 && u.player_id == player_id) || u.blocks_area() {
            return note(v, Q_SECTOR_GATE_OWNER, x, y, u.id as i32, player_id, 0);
        }
    }
    note(v, Q_SECTOR_GATE_OWNER, x, y, -1, player_id, 0)
}

fn live_dock(v: &EeAStarWorldView, x: i32, y: i32) -> bool {
    let a = tile_units(v, x, y)
        .iter()
        .any(|u| (u.unit_type == TYPE_DOCK || u.unit_type == TYPE_NAVY_YARD) && u.hit_points > 0 && !u.foundation);
    note_bool(v, Q_LIVE_DOCK, x, y, a, 0, 0)
}

fn live_space_dock(v: &EeAStarWorldView, x: i32, y: i32) -> bool {
    let a = tile_units(v, x, y).iter().any(|u| {
        (u.unit_type == TYPE_SPACE_DOCK
            || u.unit_type == TYPE_SPACE_TURRET
            || u.unit_type == TYPE_ORBITAL_SPACE_STATION)
            && u.hit_points > 0
            && !u.foundation
    });
    note_bool(v, Q_LIVE_SPACE_DOCK, x, y, a, 0, 0)
}

fn walker_id(t: &WorldRead, walker: Unit) -> i32 {
    unit(t, walker).map_or(0, |w| w.id() as i32)
}

fn can_move_on(v: &EeAStarWorldView, walker: Unit, terrain: i32) -> bool {
    let (a, id) = read_world(|world| {
        UnitView::from_world_handle(world, walker as u64)
            .map_or((false, 0), |w| (can_move_on_terrain(world, &w, terrain), w.id() as i32))
    });
    note_bool(v, Q_CAN_MOVE_ON, terrain, 0, a, id, 0)
}

/// Every unit on the tile `IsPassableBy` the walker (skipping walls or trees).
fn passable(t: &WorldRead, v: &EeAStarWorldView, walker: Unit, x: i32, y: i32, skip: Skip) -> bool {
    let Some(tl) = tile(t, v, x, y) else { return true };
    for u in tl.units().flatten() {
        let c = u.class();
        if skip == Skip::Walls && c.is_some_and(|c| c.wall()) {
            continue;
        }
        if skip == Skip::Trees && c.is_some_and(|c| c.tree()) {
            continue;
        }
        // SAFETY: the unit's virtual over two live units
        if !{ passable_by(u.handle(), walker as u64) } {
            return false;
        }
    }
    true
}

fn are_passable(v: &EeAStarWorldView, walker: Unit, x: i32, y: i32, skip: Skip) -> bool {
    let t = token();
    let a = passable(&t, v, walker, x, y, skip);
    if skip != Skip::None {
        // `ArePassableExcept` is a modifier's read: not noted
        return a;
    }
    note_bool(v, Q_ARE_PASSABLE, x, y, a, walker_id(&t, walker), 0)
}

fn crowd_cost(v: &EeAStarWorldView, walker: Unit, x: i32, y: i32) -> i32 {
    let (cost, id) = read_world(|world| {
        let (group, small, id) = UnitView::from_world_handle(world, walker as u64)
            .map_or((0, false, 0), |w| (w.active_group_handle(), walker_sphere(world, &w) < FULL, w.id() as i32));
        let cost = tile_movers(world, v, x, y)
            .fold(0i32, |total, m| total.wrapping_add(crowd_step(&m, walker as u64, group, small)));
        (cost, id)
    });
    note(v, Q_CROWD_COST, x, y, cost, id, 0)
}

fn is_wide(v: &EeAStarWorldView, walker: Unit) -> bool {
    let (wide, id) = read_world(|world| {
        UnitView::from_world_handle(world, walker as u64)
            .map_or((false, 0), |w| (walker_sphere(world, &w) >= FULL, w.id() as i32))
    });
    note_bool(v, Q_IS_WIDE, 0, 0, wide, id, 0)
}

fn formation_rank(v: &EeAStarWorldView, walker: Unit) -> i32 {
    let (rank, id) = read_unit(walker as u64, |u| (u.complex.mFormationRank, u.rts.mUnitID as i32)).unwrap_or_default();
    note(v, Q_FORMATION_RANK, 0, 0, rank, id, 0)
}

fn terrain_mask_bit14(w: &UnitView<'_>) -> bool {
    w.stats().is_some_and(|s| (s.upgrade().fields.mTerrainMask >> 14) & 1 != 0)
}

fn ignores_formation(v: &EeAStarWorldView, walker: Unit) -> bool {
    let (a, id) = read_world(|world| {
        UnitView::from_world_handle(world, walker as u64)
            .map_or((false, 0), |w| (terrain_mask_bit14(&w), w.id() as i32))
    });
    note_bool(v, Q_IGNORES_FORMATION, 0, 0, a, id, 0)
}

fn rank_probe_blocked(v: &EeAStarWorldView, walker: Unit, continent: u16, x: i32, y: i32) -> bool {
    let (blocked, id) = read_world(|world| {
        let unit = UnitView::from_world_handle(world, walker as u64);
        let blocked = world.map().and_then(|m| m.tile(i64::from(x), i64::from(y))).map(|tile| {
            tile.ai_value() != 0 || !unit.as_ref().is_some_and(|w| can_move_on_terrain(world, w, tile.terrain_type()))
        });
        (blocked, unit.map_or(0, |w| w.id() as i32))
    });
    let a = blocked.is_some_and(|blocked| blocked || continent != continent_id(x, y));
    note_bool(v, Q_RANK_PROBE, x, y, a, id, i32::from(continent))
}

fn can_enter(v: &EeAStarWorldView, modifier: *mut c_void, x: i32, y: i32, at_goal: bool) -> bool {
    let query = read_world(|world| {
        let m = modifier_obj::TileModifier::resolve(world, modifier)?;
        let tile = tile_in(world, v, x, y).map_or(0, |tl| tl.handle());
        Some((m, tile))
    });
    let a = query.is_some_and(|(m, tl)| m.can_enter(tl, x, y, at_goal));
    note_bool(v, Q_CAN_ENTER, x, y, a, i32::from(at_goal), 0)
}

#[allow(clippy::too_many_arguments)]
fn modifier_cost(
    v: &EeAStarWorldView,
    modifier: *mut c_void,
    fx: i32,
    fy: i32,
    x: i32,
    y: i32,
    px: i32,
    py: i32,
) -> i32 {
    let query = read_world(|world| modifier_obj::TileModifier::resolve(world, modifier));
    let cost = query.map_or(0, |m| m.cost(fx, fy, x, y, px, py));
    note(v, Q_MODIFIER_COST, x, y, cost, fx, fy);
    note(v, Q_MODIFIER_COST, x, y, cost, px, py)
}

// the modifiers' own reads (not noted)

fn step_blocker(v: &EeAStarWorldView, walker: Unit, sea: bool, x: i32, y: i32) -> bool {
    read_world(|world| {
        let Some(w) = UnitView::from_world_handle(world, walker as u64) else { return false };
        let group = w.active_group_handle();
        let category = w.class_in(world).map_or(0, |c| c.category());
        tile_movers(world, v, x, y).any(|m| {
            if sea {
                sea_blocker(&m, walker as u64, group, category)
            } else {
                land_blocker(&m, walker as u64, group)
            }
        })
    })
}

fn unit_region_state(v: &EeAStarWorldView, x: i32, y: i32) -> i32 {
    let t = token();
    let Some(m) = map(&t, v) else { return -1 };
    let Some(regions) = m.unit_regions_ref() else { return -1 };
    let size = regions.size();
    let n = regions.region((x / size) as u32, (y / size) as u32).map_or(-1, |r| r.len() as i32);
    if n < 0 {
        -1
    } else if n == 0 {
        0
    } else {
        1
    }
}

fn epoch(_v: &EeAStarWorldView, walker: Unit) -> i32 {
    let t = token();
    unit(&t, walker).and_then(|w| w.player()).and_then(|p| p.tech_tree()).map_or(0, |tr| tr.current_epoch() as i32)
}

fn is_alone(_v: &EeAStarWorldView, walker: Unit) -> bool {
    read_world(|world| {
        let Some(w) = UnitView::from_world_handle(world, walker as u64) else { return true };
        let g = w.active_group_handle();
        g == 0 || world.groups().get_raw(g).is_none_or(|g| g.units.len() <= 1)
    })
}

fn water_state(_v: &EeAStarWorldView, walker: Unit) -> i32 {
    read_unit(walker as u64, |u| u.complex.mWaterState).unwrap_or_default()
}

fn is_sea_going(_v: &EeAStarWorldView, walker: Unit) -> bool {
    read_world(|world| {
        UnitView::from_world_handle(world, walker as u64)
            .and_then(|w| w.class_in(world))
            .is_some_and(|c| c.unit_class().fields.mDomains & MOVEMENT_SEA != 0)
    })
}

fn has_hill(_v: &EeAStarWorldView, x: i32, y: i32) -> bool {
    view_hill_at(x, y) != 0
}

fn random_at_most(_v: &EeAStarWorldView, chance: f32) -> bool {
    // one draw of the physics stream
    physics_random() <= chance
}

/// The callbacks over `view` (`EEAIAStarView::Callbacks`).
pub fn world_view_callbacks(view: EeAStarWorldView) -> EeAStarViewCallbacks {
    EeAStarViewCallbacks {
        view,
        has_tile,
        terrain,
        is_edge,
        height_level: height_level_cb,
        continent_id: continent_id_cb,
        choke_tile,
        ai_value,
        tile_flag: tile_flag_cb,
        can_move_on,
        are_passable,
        formation_rank,
        step_blocker,
        unit_region_state,
        epoch,
        is_alone,
        water_state,
        is_sea_going,
        has_hill,
        random_at_most,
        crowd_cost,
        is_wide,
        ignores_formation,
        rank_probe_blocked,
        can_enter,
        modifier_cost,
        has_units,
        continent_at,
        tile_value,
        path_area_at,
        path_area,
        stored_path_area_id,
        resource_kind: resource_kind_cb,
        has_blocker,
        first_blocker_id,
        first_blocker,
        first_obstacle_id,
        own_wall_first,
        area_gate_owner,
        sector_gate_owner,
        live_dock,
        live_space_dock,
    }
}

#[cfg(test)]
#[path = "world_view_tests.rs"]
mod tests;
