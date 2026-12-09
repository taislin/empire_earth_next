//! A unit's records by its handle (units round 15, the data records pass): the hosts' field-only C++ cases
//! (`return theUnit->mHitPoints;` and the like) are answered here, before the C++ host is asked, from the records the
//! C++ classes derive from (world unit_fields.rs, unit_class_fields.rs, stats_fields.rs). A handle is the unit's
//! `RTSUnit*` (the first base of every unit object); each answer keeps the C++ statement's conversion.

// the game hosts use it; the unit tests' hosts answer from their own tables
#![cfg_attr(test, allow(dead_code))]
// `c_long` is 32 bits on Windows and 64 elsewhere: the casts are needed there
#![allow(clippy::unnecessary_cast)]

use crate::tech::nodes::EeTechNodeFields;
use crate::world::stats_fields::EeUnitsUnitClassUpgradeFields;
use crate::world::unit::Unit;
use crate::world::unit_class_fields::EeUnitsUnitClassFields;
use crate::world::unit_fields::{EeUnitsComplexUnitFields, EeUnitsRtsUnitFields, EeUnitsUnitFields};
use crate::world::{UnitView, WorldRead, WorldView};
use ee_data::tables::EeDataGraphicObjectFields;

/// Runs `f` on the world's [`Units`](crate::world::unit::Units) arena.
/// Never call any host function or `with_store` inside `f` (lock ordering invariant).
#[inline]
pub(crate) fn with_units<R>(f: impl FnOnce(&crate::world::unit::Units) -> R) -> R {
    crate::world::game_hooks::with_world(|w| f(w.units()))
}

/// Runs `f` mutably on the world's [`Units`](crate::world::unit::Units) arena.
/// Never call any host function or `with_store` inside `f` (lock ordering invariant).
#[inline]
pub(crate) fn with_units_mut<R>(f: impl FnOnce(&mut crate::world::unit::Units) -> R) -> R {
    crate::world::game_hooks::with_world_mut(|w| f(w.units_mut()))
}

/// Resolves `handle` to a [`UnitId`](crate::ids::UnitId) in `w`, returning `None` if `handle == 0` or not in `Units`.
#[inline]
pub(crate) fn unit_id_in(w: &crate::World, handle: u64) -> Option<crate::ids::UnitId> {
    if handle == 0 {
        return None;
    }
    w.units().id_of_handle(handle)
}

/// Resolves a transitional `u64` handle to a [`UnitId`](crate::ids::UnitId) via the global `Units` arena.
#[inline]
pub(crate) fn unit_id(handle: u64) -> Option<crate::ids::UnitId> {
    if handle == 0 {
        return None;
    }
    with_units(|units| units.id_of_handle(handle))
}

/// Resolves an `Option<UnitId>` to its transitional `u64` handle (`0` when `None` or absent) via the global `Units` arena.
#[inline]
pub(crate) fn unit_handle(id: Option<crate::ids::UnitId>) -> u64 {
    let Some(id) = id else {
        return 0;
    };
    with_units(|units| units.handle_of(id).unwrap_or(0))
}

/// Resolves `handle`'s `mComplexUnit` to its transitional `u64` handle (`0` when `None` or absent) in one arena lock.
#[inline]
pub(crate) fn complex_handle(handle: u64) -> u64 {
    if handle == 0 {
        return 0;
    }
    with_units(|units| units.get_by_handle(handle).map_or(0, |u| units.handle_of_opt(u.unit.mComplexUnit)))
}

/// Safe [`UnitView`] lookup for a live or dying unit handle via `w`'s [`Units`](crate::world::unit::Units) arena.
#[inline]
pub fn unit_view_in<'t>(t: &'t WorldRead, w: &crate::World, handle: u64) -> Option<UnitView<'t>> {
    let id = unit_id_in(w, handle)?;
    UnitView::of_id(t, id)
}

/// Safe [`UnitView`] lookup for a live or dying unit handle via the [`Units`](crate::world::unit::Units) arena.
#[inline]
pub(crate) fn unit_view<'t>(t: &'t WorldRead, handle: u64) -> Option<UnitView<'t>> {
    let id = crate::world::game_hooks::with_world(|w| unit_id_in(w, handle))?;
    UnitView::of_id(t, id)
}

/// Looks up the arena [`Unit`] for `handle` in `w`, returning `None` if `handle == 0` or not in `Units`.
#[inline]
pub fn unit_in(w: &crate::World, handle: u64) -> Option<&Unit> {
    if handle == 0 {
        return None;
    }
    w.units().get_by_handle(handle)
}

/// Looks up the arena [`Unit`] mutably for `handle` in `w`, returning `None` if `handle == 0` or not in `Units`.
#[inline]
pub fn unit_mut_in(w: &mut crate::World, handle: u64) -> Option<&mut Unit> {
    if handle == 0 {
        return None;
    }
    w.units_mut().get_by_handle_mut(handle)
}

/// Runs `f` on the arena [`Unit`] for `handle`, returning `None` if `handle == 0` or not in `Units`.
/// Never call any host function or `with_store` inside `f` (lock ordering invariant).
#[inline]
pub(crate) fn with_unit<R>(handle: u64, f: impl FnOnce(&Unit) -> R) -> Option<R> {
    if handle == 0 {
        return None;
    }
    crate::world::game_hooks::with_world(|w| unit_in(w, handle).map(f))
}

/// Runs `f` mutably on the arena [`Unit`] for `handle`, returning `None` if `handle == 0` or not in `Units`.
/// Never call any host function or `with_store` inside `f` (lock ordering invariant).
#[inline]
pub(crate) fn with_unit_mut<R>(handle: u64, f: impl FnOnce(&mut Unit) -> R) -> Option<R> {
    if handle == 0 {
        return None;
    }
    crate::world::game_hooks::with_world_mut(|w| unit_mut_in(w, handle).map(f))
}

/// Runs `f` on the arena [`Unit`] for `handle` and the [`UnitClass`](crate::world::UnitClass) selected by `class_of`.
/// Never call any host function or `with_store` inside `f` (lock ordering invariant).
#[inline]
pub(crate) fn with_unit_class_by<R>(
    handle: u64,
    class_of: impl FnOnce(&Unit) -> Option<crate::ids::ClassId>,
    f: impl FnOnce(&Unit, &crate::world::UnitClass) -> R,
) -> Option<R> {
    if handle == 0 {
        return None;
    }
    crate::world::game_hooks::with_world(|w| {
        let u = unit_in(w, handle)?;
        let cls = w.class(class_of(u)?)?;
        Some(f(u, cls))
    })
}

/// Runs `f` on the arena [`Unit`] for `handle` and its `mUnitClass`.
/// Never call any host function or `with_store` inside `f` (lock ordering invariant).
#[inline]
pub(crate) fn with_unit_class<R>(handle: u64, f: impl FnOnce(&Unit, &crate::world::UnitClass) -> R) -> Option<R> {
    with_unit_class_by(handle, |u| u.unit.mUnitClass, f)
}

/// Resolves an `Option<PlayerId>` to its transitional `u64` handle (`0` when `None` or absent) in `w`.
#[inline]
pub(crate) fn player_handle_in(w: &crate::World, id: Option<crate::ids::PlayerId>) -> u64 {
    id.map_or(0, |pid| w.player_handle(pid))
}

/// Resolves an `Option<PlayerId>` to its transitional `u64` handle (`0` when `None` or absent).
#[inline]
pub(crate) fn player_handle(id: Option<crate::ids::PlayerId>) -> u64 {
    let Some(pid) = id else {
        return 0;
    };
    crate::world::game_hooks::with_world(|w| w.player_handle(pid))
}

/// Resolves `handle`'s `mPlayer` to its transitional `u64` handle (`0` when `None` or absent) in one lock.
#[inline]
pub(crate) fn unit_player_handle(handle: u64) -> u64 {
    if handle == 0 {
        return 0;
    }
    crate::world::game_hooks::with_world(|w| {
        let pid = unit_in(w, handle)?.rts.mPlayer?;
        Some(w.player_handle(pid))
    })
    .unwrap_or(0)
}

/// Resolves an `Option<ClassId>` to its transitional `u64` handle (`0` when `None` or absent) without locking `World`.
#[inline]
pub(crate) fn class_handle(id: Option<crate::ids::ClassId>) -> u64 {
    id.and_then(|cid| crate::world::unit_class::class_handle_at(cid.index())).unwrap_or(0)
}

/// Resolves `handle`'s `mUnitClass` to its transitional `u64` handle (`0` when `None` or absent) in one lock.
#[inline]
pub(crate) fn unit_class_handle(handle: u64) -> u64 {
    if handle == 0 {
        return 0;
    }
    crate::world::game_hooks::with_world(|w| {
        let cid = unit_in(w, handle)?.unit.mUnitClass?;
        w.class(cid).map(crate::world::UnitClass::as_handle)
    })
    .unwrap_or(0)
}

/// Resolves an `Option<TilePos>` to its transitional `u64` handle (`0` when `None` or absent) in `w`.
#[inline]
pub(crate) fn tile_handle_in(w: &crate::World, pos: Option<crate::ids::TilePos>) -> u64 {
    pos.and_then(|p| w.map()?.tile_at_pos(p)).map_or(0, crate::world::map::Tile::as_handle)
}

/// Resolves `handle`'s `mTile` to its transitional `u64` handle (`0` when `None` or absent) in one lock.
#[inline]
pub(crate) fn unit_tile_handle(handle: u64) -> u64 {
    if handle == 0 {
        return 0;
    }
    crate::world::game_hooks::with_world(|w| {
        let pos = unit_in(w, handle)?.rts.mTile?;
        w.map()?.tile_at_pos(pos).map(crate::world::map::Tile::as_handle)
    })
    .unwrap_or(0)
}

fn at<T>(object: usize, offset: u64) -> *mut T {
    std::ptr::with_exposed_provenance_mut(object + offset as usize)
}

/// `RTSUnit`'s record.
pub fn rts(unit: u64) -> *mut EeUnitsRtsUnitFields {
    with_unit_mut(unit, |u| std::ptr::addr_of_mut!(u.rts))
        .unwrap_or_else(|| at(unit as usize, std::mem::offset_of!(Unit, rts) as u64))
}

/// `EEUnit`'s record.
pub fn unit(unit: u64) -> *mut EeUnitsUnitFields {
    with_unit_mut(unit, |u| std::ptr::addr_of_mut!(u.unit))
        .unwrap_or_else(|| at(unit as usize, std::mem::offset_of!(Unit, unit) as u64))
}

/// `EEComplexUnit`'s record.
pub(crate) fn complex(unit: u64) -> *mut EeUnitsComplexUnitFields {
    with_unit_mut(unit, |u| std::ptr::addr_of_mut!(u.complex))
        .unwrap_or_else(|| at(unit as usize, std::mem::offset_of!(Unit, complex) as u64))
}

/// `mUnitClass`'s record.
pub fn class(u: u64) -> *mut EeUnitsUnitClassFields {
    let cls = unit_class_handle(u) as usize;
    if cls == 0 {
        return std::ptr::null_mut();
    }
    at(cls, std::mem::offset_of!(crate::world::UnitClass, fields) as u64)
}

/// `mStats`' record.
pub fn stats(u: u64) -> *mut EeUnitsUnitClassUpgradeFields {
    let st = with_unit(u, |unit| crate::ids::StatsHandle::opt_raw(unit.unit.mStats)).unwrap_or(0);
    if st == 0 {
        return std::ptr::null_mut();
    }
    at(st, std::mem::offset_of!(crate::world::UnitClassUpgrade, fields) as u64)
}

pub(crate) fn read_token() -> WorldRead {
    // SAFETY: the hosts' callers run on the thread that holds the world
    {
        WorldRead::begin()
    }
}

/// Runs `f` with a [`WorldRead`] token on the simulation thread.
#[inline]
pub(crate) fn with_read<R>(f: impl FnOnce(&WorldRead) -> R) -> R {
    let t = read_token();
    f(&t)
}

/// Safe view of a live tile handle (returns `None` when `tile == 0`).
pub(crate) fn tile_view<'t>(t: &'t WorldRead, tile: u64) -> Option<crate::world::TileView<'t>> {
    // SAFETY: simulation thread holds the world; handle is 0 or a live tile
    {
        crate::world::TileView::of(t, tile)
    }
}

/// Reads `(mNext, mPrev)` from a live `RTSUnitLink` tile node handle (`0` returns `(0, 0)`).
///
/// # Safety
/// `node` is 0 or the address of a live `RTSUnitLink` (two words).
pub(crate) unsafe fn tile_node_links(node: u64) -> (u64, u64) {
    if node == 0 {
        return (0, 0);
    }
    // SAFETY: the caller's contract
    let pair = *unsafe { crate::world::view::Record::<[usize; 2]>::at_offset(node as usize, 0) }.get();
    (pair[0] as u64, pair[1] as u64)
}

/// Safe view of a live player handle (returns `None` when `player == 0`).
pub(crate) fn player_view<'t>(t: &'t WorldRead, player: u64) -> Option<crate::world::PlayerView<'t>> {
    // SAFETY: simulation thread holds the world; handle is 0 or a live player
    {
        crate::world::PlayerView::of(t, player)
    }
}

/// Safe view of a live class handle (returns `None` when `class_obj == 0`).
pub(crate) fn class_view<'t>(t: &'t WorldRead, class_obj: u64) -> Option<crate::world::view::ClassView<'t>> {
    // SAFETY: simulation thread holds the world; handle is 0 or a live class
    {
        crate::world::view::ClassView::of(t, class_obj)
    }
}

/// Safe view of a live group handle (returns `None` when `group == 0`).
pub(crate) fn group_view<'t>(t: &'t WorldRead, group: u64) -> Option<crate::world::GroupView<'t>> {
    crate::world::GroupView::of(t, group)
}

/// Safe view of a live stats handle (returns `None` when `stats == 0`).
pub(crate) fn stats_view<'t>(t: &'t WorldRead, stats: u64) -> Option<crate::world::view::StatsView<'t>> {
    // SAFETY: simulation thread holds the world; handle is 0 or a live stats object
    {
        crate::world::view::StatsView::of(t, stats)
    }
}

/// Safe view of a live tech node handle (returns `None` when `node == 0`).
pub(crate) fn node_view<'t>(t: &'t WorldRead, node: u64) -> Option<crate::world::tech_view::NodeView<'t>> {
    crate::world::tech_view::NodeView::of(t, node)
}

/// Runs `f` on a live `TileView` (returns `None` when `tile == 0`).
pub(crate) fn with_tile<R>(tile: u64, f: impl FnOnce(crate::world::TileView<'_>) -> R) -> Option<R> {
    with_read(|t| tile_view(t, tile).map(f))
}

/// Runs `f` on a live `PlayerView` (returns `None` when `player == 0`).
pub(crate) fn with_player<R>(player: u64, f: impl FnOnce(crate::world::PlayerView<'_>) -> R) -> Option<R> {
    with_read(|t| player_view(t, player).map(f))
}

/// Runs `f` on a live `ClassView` (returns `None` when `class_obj == 0`).
pub(crate) fn with_class<R>(class_obj: u64, f: impl FnOnce(crate::world::view::ClassView<'_>) -> R) -> Option<R> {
    with_read(|t| class_view(t, class_obj).map(f))
}

/// Runs `f` on a live `GroupView` (returns `None` when `group == 0`).
pub(crate) fn with_group<R>(group: u64, f: impl FnOnce(crate::world::GroupView<'_>) -> R) -> Option<R> {
    with_read(|t| group_view(t, group).map(f))
}

/// Runs `f` on a live `StatsView` (returns `None` when `stats == 0`).
pub(crate) fn with_stats<R>(stats: u64, f: impl FnOnce(crate::world::view::StatsView<'_>) -> R) -> Option<R> {
    with_read(|t| stats_view(t, stats).map(f))
}

/// Runs `f` on a live `NodeView` (returns `None` when `node == 0`).
pub(crate) fn with_node<R>(node: u64, f: impl FnOnce(crate::world::tech_view::NodeView<'_>) -> R) -> Option<R> {
    with_read(|t| node_view(t, node).map(f))
}

/// Runs `f` on the active [`Map`](crate::world::map::Map) when `map` is 0 or matches its handle.
/// Never call any host function or `with_world*` inside `f`.
pub(crate) fn with_map<R>(map: u64, f: impl FnOnce(&crate::world::map::Map) -> R) -> Option<R> {
    crate::world::game_hooks::with_world(|w| {
        let m = w.map()?;
        if map != 0 && m.as_handle() != map {
            return None;
        }
        Some(f(m))
    })
}

/// Runs `f` mutably on the tile for `tile` in the active map.
/// Never call any host function or `with_world*` inside `f`.
pub(crate) fn with_tile_mut<R>(tile: u64, f: impl FnOnce(&mut crate::world::map::Tile) -> R) -> Option<R> {
    if tile == 0 {
        return None;
    }
    crate::world::game_hooks::with_world_mut(|w| {
        let m = w.map_mut()?;
        let idx = m.array_index_of_handle(tile)?;
        m.tile_by_array_index_mut(idx as usize).map(f)
    })
}

/// Runs `f` on the player for `player` in `World`.
/// Never call any host function or re-enter the world lock inside `f`.
pub(crate) fn with_player_ref<R>(player: u64, f: impl FnOnce(&crate::world::Player) -> R) -> Option<R> {
    if player == 0 {
        return None;
    }
    crate::world::game_hooks::with_world(|w| {
        let id = w.player_id_of_addr(player as usize)?;
        w.player(id).map(f)
    })
}

/// Runs `f` mutably on the player for `player` in `World`.
/// Never call any host function or re-enter the world lock inside `f`.
pub(crate) fn with_player_mut<R>(player: u64, f: impl FnOnce(&mut crate::world::Player) -> R) -> Option<R> {
    if player == 0 {
        return None;
    }
    crate::world::game_hooks::with_world_mut(|w| {
        let id = w.player_id_of_addr(player as usize)?;
        w.player_mut(id).map(f)
    })
}

/// `gWorld.mLoadingSavedGame`.
pub(crate) fn loading_saved_game() -> bool {
    let t = read_token();
    WorldView::global(&t).is_some_and(|w| w.loading_saved_game())
}

/// Runs `f` mutably on `gWorld`'s `EeWorldFields` record on the simulation thread.
pub(crate) fn with_world_fields_mut<R>(f: impl FnOnce(&mut crate::records::EeWorldFields) -> R) -> Option<R> {
    let t = read_token();
    let ptr = WorldView::global(&t)?.fields().ptr().cast_mut();
    // SAFETY: a live, unaliased record (host contract, unverified: census-laundering.md)
    Some(f(unsafe { crate::world::unit_arrays::mut_at(ptr as usize) }))
}

/// Reads `gPhysics`'s saved block (`EeUnitsPhysicsSaved`), if `gPhysics` is live.
pub(crate) fn physics_saved(w: &WorldView<'_>) -> Option<crate::units::physics_save::EeUnitsPhysicsSaved> {
    Some(*w.physics()?.get())
}

/// `gPhysics->mTickRandom` (0 before the physics exists).
pub(crate) fn tick_random() -> i64 {
    let t = read_token();
    WorldView::global(&t).and_then(|w| physics_saved(&w)).map_or(0, |p| i64::from(p.mTickRandom))
}

/// Runs `f` on `handle`'s `mStats` (`EeUnitsUnitClassUpgradeFields`), returning `None` if absent.
#[inline]
pub(crate) fn with_unit_stats<R>(handle: u64, f: impl FnOnce(&EeUnitsUnitClassUpgradeFields) -> R) -> Option<R> {
    let st = with_unit(handle, |u| crate::ids::StatsHandle::opt_u64(u.unit.mStats)).unwrap_or(0);
    with_stats(st, |sv| f(sv.fields().get()))
}

/// Runs `f` on the [`UnitClass`](crate::world::UnitClass) for `class_handle`, returning `None` if absent.
#[inline]
pub(crate) fn with_class_ref<R>(class_handle: u64, f: impl FnOnce(&crate::world::UnitClass) -> R) -> Option<R> {
    let id = crate::world::unit_class::class_id_of_handle(class_handle)?;
    crate::world::game_hooks::with_world(|w| w.class(id).map(f))
}

/// Changes the record of the tech node a host call names by its handle (`TechNodeId::to_raw`; panics for none:
/// the callers pass a live node).
pub(crate) fn update_node<R>(node: u64, f: impl FnOnce(&mut EeTechNodeFields) -> R) -> R {
    let n = crate::tech::tree_objects::from_handle(node as i64).expect("a live tech node");
    crate::tech::tree_objects::with_node_mut(n, f)
}

/// Runs `f` on the data of the tech node a host call names by its handle, returning `None` without node or data.
#[inline]
pub(crate) fn with_node_data<R>(n: u64, f: impl FnOnce(&crate::tech::store::TechNodeData) -> R) -> Option<R> {
    crate::tech::tree_objects::with_node_data(crate::tech::tree_objects::from_handle(n as i64)?, f)
}

/// An `EEGraphicObject`'s (an `EEModel`'s) record (units round 16).
pub(crate) fn graphic(object: u64) -> *mut EeDataGraphicObjectFields {
    crate::world::game_hooks::graphic_object_fields(object)
}

/// Runs `f` on an `EEGraphicObject`'s fields record, returning `None` if null.
///
/// # Safety
/// `object` is 0 or a live `EEGraphicObject` handle (the host adds its record's offset to it unchecked).
#[inline]
pub(crate) unsafe fn with_graphic<R>(object: u64, f: impl FnOnce(&EeDataGraphicObjectFields) -> R) -> Option<R> {
    let ptr = graphic(object);
    if ptr.is_null() {
        return None;
    }
    // SAFETY: the caller's contract: the host's record of a live graphic object
    with_read(|_| {
        Some(f(unsafe { crate::world::view::Record::<EeDataGraphicObjectFields>::at_offset(ptr as usize, 0) }.get()))
    })
}

/// Runs `f` on an `EECalamityClass`'s fields record, returning `None` if `calamity == 0`.
///
/// # Safety
/// `calamity` is 0 or the address of a live `EECalamityClass` record.
#[inline]
pub(crate) unsafe fn with_calamity_class<R>(
    calamity: u64,
    f: impl FnOnce(&crate::tech::calamity_class::EeCalamityClassFields) -> R,
) -> Option<R> {
    if calamity == 0 {
        return None;
    }
    with_read(|_| {
        // SAFETY: the caller's contract
        Some(f(unsafe {
            crate::world::view::Record::<crate::tech::calamity_class::EeCalamityClassFields>::at_offset(
                calamity as usize,
                0,
            )
        }
        .get()))
    })
}
