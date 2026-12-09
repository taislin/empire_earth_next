//! The unit hosts' statements whose callee has a Rust body now (the units' lane, round 21): `ee_units_cu_host`'s,
//! `ee_units_eu_host`'s, the sight host's, the doppelganger hosts' and the ghost host's cases (EEComplexUnit.cpp)
//! that only called a Rust export (the area-effect lists, the world's activation queue, the physics' draws, the
//! world table, the civilization powers, the effects, the combat world bodies) are answered here before the C++
//! host is asked; their cases left the hosts' switches. Each answer is the original statement on the same objects.

// `c_long` is 32 bits on Windows and 64 elsewhere: the casts are needed there
#![allow(clippy::unnecessary_cast)]
#![deny(unreachable_patterns, non_snake_case)]

use std::os::raw::c_void;
use std::ptr::null_mut;

use crate::units::cu_body::*;
use crate::units::cu_cargo::*;
use crate::units::cu_dump::*;
use crate::units::cu_life::*;
use crate::units::cu_misc::*;
use crate::units::cu_small::*;
use crate::units::cu_world::*;
use crate::units::eu_body::*;
use crate::units::eu_more::*;
use crate::units::rec::{with_unit, with_unit_mut};
use crate::world::unit_fields::{EeUnitsComplexUnitFields, EeUnitsRtsUnitFields, EeUnitsUnitFields};

/// The mesh questions' codes (ee_game gamecpp unit_map.rs `EE_UNITS_MAP_Q_*`)
pub(crate) const MAP_Q_SPACE_MAP: u32 = 0;
pub(crate) const MAP_Q_VALID_TILE: u32 = 1;
pub(crate) const MAP_Q_SPACE_TILE: u32 = 2;
pub(crate) const MAP_Q_REFERENCE_TILE: u32 = 3;
pub(crate) const MAP_Q_DEREFERENCE_TILE: u32 = 4;
pub(crate) const MAP_Q_Z_BITS: u32 = 5;

thread_local! {
    /// `cu_more.rs`'s shared locals (EEComplexUnit.cpp's `sCuMoreTransformation`, `sCuMorePoint`, `sCuMoreVector`).
    static CUM_XFORM: std::cell::Cell<ee_base::math::types::GeTransformation> =
        const { std::cell::Cell::new(ee_base::math::types::GeTransformation::IDENTITY) };
    static CUM_POINT: std::cell::Cell<[f32; 3]> = const { std::cell::Cell::new([0.0; 3]) };
    static CUM_VECTOR: std::cell::Cell<[f32; 3]> = const { std::cell::Cell::new([0.0; 3]) };
}

/// `unit->mStats->mModel` (`EEModel*`).
pub(crate) fn unit_stats_model(unit: u64) -> *mut c_void {
    with_world_read(|t| {
        crate::units::rec::unit_view(t, unit)
            .and_then(|u| u.stats())
            .map_or(null_mut(), |s| s.links().mModel.as_ptr().cast())
    })
}

/// `PlayerView` lookup by player handle via `WorldView::global`, falling back to `PlayerView::of` for players
/// still under construction/destruction before `World::set_player`.
pub(crate) fn player_view<'t>(
    t: &'t crate::world::WorldRead,
    player: u64,
) -> Option<crate::world::view::PlayerView<'t>> {
    if let Some(w) = crate::world::WorldView::global(t) {
        if let Some(p) = (0..w.num_players() as usize).find_map(|i| w.player(i).filter(|p| p.handle() == player)) {
            return Some(p);
        }
    }
    crate::units::rec::player_view(t, player)
}

/// Runs `f` with a scoped [`crate::world::WorldRead`] token on the simulation thread.
#[inline]
pub(crate) fn with_world_read<R>(f: impl FnOnce(&crate::world::WorldRead) -> R) -> R {
    crate::units::goal_obj::with_world_read(f)
}

/// Resolves `unit` once by handle and runs `f` with `(&World, &Unit, Option<&UnitClass>)`.
pub(crate) fn with_unit_and_class<R>(
    unit: u64,
    f: impl FnOnce(&crate::world::World, &crate::world::Unit, Option<&crate::world::UnitClass>) -> R,
) -> Option<R> {
    crate::world::game_hooks::with_world(|w| {
        let id = w.units().id_of_handle(unit)?;
        let u = w.units().get(id)?;
        let cls = u.unit.mUnitClass.and_then(|cid| w.class(cid));
        Some(f(w, u, cls))
    })
}

/// Runs `f` on `unit`'s complex unit (`mComplexUnit`).
pub(crate) fn with_complex_unit<R>(unit: u64, f: impl FnOnce(&crate::world::Unit) -> R) -> Option<R> {
    crate::units::rec::with_units(|units| {
        let u = units.get_by_handle(unit)?;
        let cid = u.unit.mComplexUnit?;
        units.get(cid).map(f)
    })
}

/// Runs `f` on the [`crate::world::UnitClass`] identified by `class`, if present.
pub(crate) fn with_class<R>(class: u64, f: impl FnOnce(&crate::world::UnitClass) -> R) -> Option<R> {
    crate::world::game_hooks::with_world(|w| w.unit_classes().by_handle(class).map(f))
}

/// Copies the [`crate::world::unit_class_fields::EeUnitsUnitClassFields`] of `class`, if present.
pub(crate) fn class_fields_opt(class: u64) -> Option<crate::world::unit_class_fields::EeUnitsUnitClassFields> {
    with_class(class, |c| c.fields)
}

/// Runs `f` on the [`crate::world::Player`] identified by `player`, if present.
pub(crate) fn with_player<R>(player: u64, f: impl FnOnce(&crate::world::Player) -> R) -> Option<R> {
    crate::world::game_hooks::with_world(|w| w.player_id_of_addr(player as usize).and_then(|id| w.player(id)).map(f))
}

/// Runs `f` on the active [`crate::world::map::Map`], if present.
pub(crate) fn with_map<R>(f: impl FnOnce(&crate::world::map::Map) -> R) -> Option<R> {
    crate::world::game_hooks::with_world(|w| w.map().map(f))
}

/// Runs `f` on the [`crate::world::map::Tile`] identified by `tile`, if present.
pub(crate) fn with_tile<R>(tile: u64, f: impl FnOnce(&crate::world::map::Tile) -> R) -> Option<R> {
    with_map(|m| m.array_index_of_handle(tile).and_then(|idx| m.tile_by_array_index(idx as usize)).map(f)).flatten()
}

/// Copies the [`crate::world::stats_fields::EeUnitsUnitClassUpgradeFields`] of `unit`'s stats.
pub(crate) fn unit_stats_fields(unit: u64) -> crate::world::stats_fields::EeUnitsUnitClassUpgradeFields {
    with_world_read(|t| {
        crate::units::rec::unit_view(t, unit)
            .and_then(|u| u.stats())
            .map_or_else(Default::default, |s| s.upgrade().fields)
    })
}

/// `gPhysics->GetTickSeconds()`.
pub(crate) fn tick_seconds() -> f32 {
    with_world_read(|t| {
        crate::world::WorldView::global(t).and_then(|w| w.physics()).map_or(0.0, |p| p.get().mTickSeconds)
    })
}

/// `&gWorld` address via `WorldView::global`.
fn world_address() -> u64 {
    with_world_read(|t| crate::world::WorldView::global(t).map_or(0, |w| w.handle()))
}

/// `player->mTechnologies->mCurrentEpoch`.
///
/// # Safety
/// `player` is a live `EEPlayer*`.
pub(crate) fn player_epoch(player: u64) -> i32 {
    with_world_read(|t| player_view(t, player).and_then(|p| p.tech_tree()).map_or(0, |tt| tt.current_epoch() as i32))
}

/// `EEGetRules().Epoch(epoch).mHighTechTools`
pub(crate) fn epoch_high_tech_tools(epoch: i32) -> i64 {
    let rules = ee_data::ffi::game_rules();
    if rules.epochs.is_empty() {
        return 0;
    }
    let idx = (epoch.max(0) as usize).min(rules.epochs.len() - 1);
    i64::from(rules.epochs[idx].high_tech_tools)
}

/// `EESoundObject::Get(EEGetRules().Epoch(epoch).mRemovalSound)` (`thunder == false`)
/// or `mRemovalThunder` (`thunder == true`).
pub(crate) fn epoch_sound(epoch: i32, thunder: bool) -> u64 {
    let rules = ee_data::ffi::game_rules();
    let id = if rules.epochs.is_empty() {
        let none = ee_data::rules::epoch_none();
        if thunder {
            none.mRemovalThunder
        } else {
            none.mRemovalSound
        }
    } else {
        let idx = (epoch.max(0) as usize).min(rules.epochs.len() - 1);
        let e = &rules.epochs[idx];
        (if thunder { e.removal_thunder } else { e.removal_sound }) as i32
    };
    (crate::host::game().ee_units_snd_get)(id as u32) as u64
}

/// `EEPlayer::SetUnitClassMedia` / `UnloadUnitClassMedia` / `LoadUnitClassButtons` / `UnloadUnitClassButtons`:
/// looks up `player->mUnitClassUpgrades[unit_type]` (if in bounds) and calls `EEUnitClassUpgrade::Media`.
///
/// # Safety
/// `player` is a live `EEPlayer*`.
pub fn player_class_media(player: u64, unit_type: i32, media_op: i32) {
    let idx = unit_type as u32 as usize;
    let upg = crate::units::player_upgrades::at(player, idx);
    if upg != 0 {
        (crate::host::game().ee_units_upgrade_call)(8, [upg, player], media_op);
    }
}

/// `EEUnitClassUpgrade::Media(EE_UNITS_UPGRADE_MEDIA_SET, slot, NULL, value)`.
///
/// # Safety
/// `upgrade` is a live `EEUnitClassUpgrade*`.
pub(crate) fn upgrade_set_media(upgrade: u64, slot: usize, value: u64) {
    (crate::host::game().ee_units_upgrade_call)(0, [upgrade, value], slot as i32);
}

/// `gWorld.mMap->mTerrainMesh->GetIsSpaceMap()`
pub(crate) fn is_space_map() -> i64 {
    (crate::host::game().ee_units_map_mesh_q)(0, MAP_Q_SPACE_MAP, 0, 0)
}

/// A question of the world's mesh at tile (x, y), each a C `long` the C++ statement widened to `unsigned long`
pub(crate) fn world_mesh_q(what: u32, x: i64, y: i64) -> i64 {
    (crate::host::game().ee_units_map_mesh_q)(0, what, x as i32 as u32, y as i32 as u32)
}

/// `ee_gamecpp_player_add_event(&player->mEvents, player, x, y, from, kind, text, false)`
pub(crate) fn add_event(player: u64, x: i32, y: i32, from: (i32, i32), kind: i32, text: i32) -> i64 {
    crate::units::player_events::player_add_from(player, (x, y), from, kind, text);
    0
}

/// No source location (`AddEvent`'s -10000, -10000)
pub(crate) const NO_SOURCE: (i32, i32) = (-10000, -10000);

/// `gWorld.mMap` (0: none)
pub(crate) fn world_map() -> u64 {
    with_map(|m| m.as_handle()).unwrap_or(0)
}

pub(crate) fn p(h: u64) -> *mut c_void {
    std::ptr::with_exposed_provenance_mut(h as usize)
}

fn pc<T>(h: u64) -> *const T {
    std::ptr::with_exposed_provenance(h as usize)
}

fn pm<T>(h: u64) -> *mut T {
    std::ptr::with_exposed_provenance_mut(h as usize)
}

fn read_global<T: Copy>(f: fn() -> *mut T) -> T {
    // SAFETY: a live record (host contract, unverified: census-laundering.md)
    *unsafe { crate::world::unit_arrays::ref_at::<T>(f() as usize) }
}

/// `gFreeCamera`, `gSightUpdatesEnabled`, `gMiniMap` (the game's globals)
pub(crate) fn free_camera() -> i64 {
    i64::from(read_global(crate::host::game().g_free_camera))
}
fn sight_updates() -> i64 {
    i64::from(read_global(crate::host::game().g_sight_updates_enabled))
}
pub(crate) fn minimap() -> *mut c_void {
    read_global(crate::host::game().g_mini_map)
}

/// A goal's `Call(op, a, b)` (goal_obj.rs)
fn goal_call(op: i32, goal: u64, a: u64, b: u64) -> i64 {
    crate::units::goal_obj::invoke(goal, op, (a, b))
}

/// `EERustGoalCast(goal, kind)`: the goal when it is of the kind, else 0
fn goal_cast(goal: u64, kind: crate::unit_ids::EEUnitGoalKind) -> u64 {
    if goal != 0 && crate::units::goal_obj::goal_kind_at(goal as usize) == kind as u8 {
        goal
    } else {
        0
    }
}

pub(crate) fn at<T>(object: u64, offset: usize) -> *mut T {
    std::ptr::with_exposed_provenance_mut(object as usize + offset)
}

pub(crate) fn rts(unit: u64) -> *mut EeUnitsRtsUnitFields {
    with_unit_mut(unit, |u| std::ptr::addr_of_mut!(u.rts)).unwrap_or(null_mut())
}

pub(crate) fn uf(unit: u64) -> *mut EeUnitsUnitFields {
    with_unit_mut(unit, |u| std::ptr::addr_of_mut!(u.unit)).unwrap_or(null_mut())
}

pub(crate) fn cx(unit: u64) -> *mut EeUnitsComplexUnitFields {
    with_unit_mut(unit, |u| std::ptr::addr_of_mut!(u.complex)).unwrap_or(null_mut())
}

/// `EEUnitClassOfKind<kind>(class)`: returns `class` if its category has bit `kind`, else 0.
pub(crate) fn class_of_kind(class: u64, kind: u64) -> u64 {
    if class == 0 {
        return 0;
    }
    let Some(cat) = with_class(class, |c| c.fields.mCategory as usize) else {
        return 0;
    };
    if cat < crate::units::kinds::EE_UNIT_CLASS_KINDS.len() && crate::units::kinds::EE_UNIT_CLASS_KINDS[cat] & kind != 0
    {
        class
    } else {
        0
    }
}

/// `gUnitClassTable[index]` (0 for none).
pub(crate) fn class_at(index: usize) -> u64 {
    crate::world::unit_class::class_handle_at(index).unwrap_or(0)
}

/// `EEComplexUnit::mPhysicalModel.GetLocation()` as a 4x4 matrix.
pub(crate) fn unit_transform(unit: u64) -> [[f32; 4]; 4] {
    with_unit(unit, |u| u.physical_model.location.m).unwrap_or([[0.0; 4]; 4])
}

/// `EEUnitStoreMoved(&unit->mPhysicalModel)`.
pub(crate) fn unit_store_moved(unit: u64) {
    let moved = with_unit(unit, |u| {
        if u.rts.mInUnitStore {
            let m = &u.physical_model.location.m;
            Some((u.rts.mUnitID as u32, [m[0][3], m[1][3], m[2][3]]))
        } else {
            None
        }
    })
    .flatten();
    if let Some((id, loc)) = moved {
        crate::units::ffi::ee_units_store_set_location(id, unit, loc[0].to_bits(), loc[1].to_bits(), loc[2].to_bits());
    }
}

/// `unit->mPhysicalModel.SetLocation(m)`.
pub(crate) fn set_unit_transform(unit: u64, m: [[f32; 4]; 4]) {
    with_unit_mut(unit, |u| u.physical_model.location.m = m);
    unit_store_moved(unit);
}

/// `unit->mPhysicalModel.SetLocationXY(x, y)`.
pub(crate) fn set_unit_location_xy(unit: u64, x: f32, y: f32) {
    with_unit_mut(unit, |u| {
        u.physical_model.location.m[0][3] = x;
        u.physical_model.location.m[1][3] = y;
    });
    unit_store_moved(unit);
}

/// `unit->mPhysicalModel.SetLocationXYZ(x, y, z)`.
pub(crate) fn set_unit_location_xyz(unit: u64, x: f32, y: f32, z: f32) {
    with_unit_mut(unit, |u| {
        u.physical_model.location.m[0][3] = x;
        u.physical_model.location.m[1][3] = y;
        u.physical_model.location.m[2][3] = z;
    });
    unit_store_moved(unit);
}

/// `unit->mPhysicalModel.GetModel()`.
///
/// # Safety
/// `unit` is a live `EEComplexUnit*`.
pub(crate) fn unit_pm_model(unit: u64) -> *mut c_void {
    with_unit(unit, |u| u.physical_model.model as *mut c_void).unwrap_or(null_mut())
}

/// `unit->mPhysicalModel.GetScale()` / `SetScale(s)`.
pub(crate) fn unit_scale(unit: u64) -> f32 {
    with_unit(unit, |u| u.physical_model.scale).unwrap_or(1.0)
}
pub(crate) fn set_unit_scale(unit: u64, s: f32) {
    with_unit_mut(unit, |u| u.physical_model.scale = s);
}

/// `unit->mPhysicalModel.GetFrame()` / `SetFrame(frame)`.
pub(crate) fn unit_frame(unit: u64) -> u32 {
    with_unit(unit, |u| u.physical_model.frame).unwrap_or(0)
}
pub(crate) fn set_unit_frame(unit: u64, frame: u32) {
    with_unit_mut(unit, |u| u.physical_model.frame = frame);
}

/// `EEUnit::GetModel()`: foundation uses `EEGetPlayerClassGraphic(player, class)`, else `mStats->mModel`.
pub(crate) fn unit_model(unit: u64) -> u64 {
    if with_complex_unit(unit, |u| u.complex.mIsFoundation).unwrap_or(false) {
        crate::units::uu_body::game::ee_units_ub_body(
            crate::units::uu_body::EE_UNITS_UB_DO_PLAYER_CLASS_GRAPHIC,
            crate::units::rec::unit_player_handle(unit),
            crate::units::rec::unit_class_handle(unit),
            0,
            0,
            0,
        ) as u64
    } else {
        unit_stats_model(unit) as u64
    }
}

/// `EEComplexUnit::mPhysicalModel.GetLocation()` position `[x, y, z]`.
pub(crate) fn unit_location(unit: u64) -> [f32; 3] {
    with_unit(unit, |u| {
        let m = &u.physical_model.location.m;
        [m[0][3], m[1][3], m[2][3]]
    })
    .unwrap_or([0.0; 3])
}

/// `EEUnit::GetPosition`: a complex unit's physical location, else tile center at tile height.
pub(crate) fn unit_position(unit: u64) -> [f32; 3] {
    with_unit_and_class(unit, |w, u, _| {
        if let Some(cid) = u.unit.mComplexUnit {
            w.units().get(cid).map_or([0.0; 3], |cu| {
                let m = &cu.physical_model.location.m;
                [m[0][3], m[1][3], m[2][3]]
            })
        } else {
            let h = u.rts.mTile.and_then(|pos| w.map()?.tile_at_pos(pos)).map_or(0.0, |tile| tile.height());
            [u.rts.mTileX as f32 + 0.5, u.rts.mTileY as f32 + 0.5, h]
        }
    })
    .unwrap_or([0.0; 3])
}

/// `RTSDummyHead(link) != NULL`: whether `link` is `&gWorld.mUnits`.
pub(crate) fn is_dummy_head(link: u64) -> bool {
    crate::world::game_hooks::is_world_units_head(link)
}

/// `EEComplexUnit::IsProtected()`.
pub(crate) fn is_protected(unit: u64) -> bool {
    with_unit(unit, |u| {
        u.complex.mIsDisabled && (u.complex.mDisabledReason == 0x1a || u.complex.mDisabledReason == 0x1c)
    })
    .unwrap_or(false)
}

/// `EEComplexUnit::IsRepairable()`.
pub(crate) fn is_repairable(unit: u64) -> bool {
    crate::units::goal_obj::with_world_read(|t| {
        let Some(u) = crate::units::rec::unit_view(t, unit) else { return false };
        let Some(stats) = u.stats() else { return false };
        let hp = u.hit_points();
        hp > 0 && hp < stats.max_hit_points() && u.is_built()
    })
}

/// `EEComplexUnit::CanAttackClass(class)`.
pub(crate) fn can_attack_class(unit: u64, class: u64) -> bool {
    crate::units::ag_host::can_attack_class(unit, class)
}

/// `EEGameVariant::GetGameVariant(gWorld.mGameOptions.mVariant)`.
pub(crate) fn game_variant_fields() -> ee_data::tables::EeDataGameVariantFields {
    let variant = crate::world::view::world_options(false).mVariant as usize;
    let ptr = ee_data::tables::ee_data_list_get(ee_data::tables::EeDataList::GameVariants, variant);
    // SAFETY: a live record of this type (host contract, unverified: census-laundering.md)
    *unsafe { crate::world::view::Record::<ee_data::tables::EeDataGameVariantFields>::at_offset(ptr as usize, 0) }.get()
}

/// `player->GetPlayerID()`.
pub(crate) fn player_id_of(player: u64) -> u32 {
    with_player(player, |pl| pl.raw_id()).unwrap_or(0)
}

/// `player->GetTechTree()->Get(id)` (0 for none).
pub(crate) fn tech_node_ptr(player: u64, id: i64) -> u64 {
    with_world_read(|t| {
        player_view(t, player).and_then(|pl| pl.tech_tree()).and_then(|tt| tt.node(id)).map_or(0, |n| n.handle())
    })
}

/// `tile->GetVisibility(player->GetPlayerID())`.
pub(crate) fn tile_visibility(tile: u64, player: u64) -> u32 {
    crate::world::game_hooks::with_world(|w| {
        let pid = w.player_id_of_addr(player as usize).and_then(|id| w.player(id)).map_or(0, |pl| pl.raw_id() as usize);
        w.map()
            .and_then(|m| m.array_index_of_handle(tile).and_then(|idx| m.tile_by_array_index(idx as usize)))
            .map_or(0, |tl| tl.visibility(pid))
    })
}

fn write_effect_handle(out: u64, handle: crate::world::effects::EffectHandle) {
    if out != 0 && !handle.is_none() {
        // SAFETY: a live, unaliased record (host contract, unverified: census-laundering.md)
        *unsafe { crate::world::unit_arrays::mut_at::<u32>(out as usize) } = handle.0;
    }
}

/// `gWorld.mEffectManager->CreateUnitEffect(unit, effect, out, keeps_unit, 0, 0)`.
pub(crate) fn create_unit_effect(unit: u64, effect: u64, out: u64, keeps_unit: bool) -> i64 {
    use crate::world::effects::{effects, EffectPlace, EffectRequest};
    let c = effects().create(&EffectRequest {
        graphic_effect: effect,
        place: EffectPlace::Unit { unit, keeps_unit, tag_point: 0, goal_index: 0 },
    });
    write_effect_handle(out, c.handle);
    i64::from(c.result)
}

/// `gWorld.mEffectManager->CreateEffect(unit, point, effect, out, goal_index)`.
pub(crate) fn create_unit_to_point_effect(unit: u64, at: [f32; 3], effect: u64, out: u64, goal_index: u32) -> i64 {
    use crate::world::effects::{effects, EffectPlace, EffectRequest};
    let c = effects().create(&EffectRequest {
        graphic_effect: effect,
        place: EffectPlace::UnitToPoint {
            unit,
            at: ee_base::math::types::Ge3DPoint { x: at[0], y: at[1], z: at[2] },
            goal_index,
        },
    });
    write_effect_handle(out, c.handle);
    i64::from(c.result)
}

/// `EEGraphicEffect::Get(index)`.
pub(crate) fn graphic_effect(index: u32) -> u64 {
    crate::world::effects::effects().graphic_effect(index)
}

/// `gate_class->GetLastLinked(unit)` (uc_rest.rs).
pub(crate) fn last_linked(class: u64, unit: u64) -> u64 {
    crate::units::uc_rest::game::run_rest(
        crate::units::uc_rest::EE_UNITS_UC_DO_R_LAST_LINKED,
        (class, 0),
        (unit, 0, 0),
        &mut [0.0; 4],
    ) as u64
}

thread_local! {
    /// `ee_units_ub_host`'s `sUbDirection` (EEGetHelicopterPriestDestination).
    static UB_DIRECTION: std::cell::Cell<ee_base::math::types::GeVector> =
        const { std::cell::Cell::new(ee_base::math::types::GeVector::new(0.0, 0.0, 0.0)) };
    /// `ee_units_ub_host`'s `sUbPoint` (EEUpdateUnitTile).
    static UB_POINT: std::cell::Cell<[f32; 3]> = const { std::cell::Cell::new([0.0; 3]) };
    /// `ee_units_uh_host`'s `sUhGround` and `sUhTransformation`.
    static UH_GROUND: std::cell::Cell<[f32; 3]> = const { std::cell::Cell::new([0.0; 3]) };
    static UH_TRANSFORMATION: std::cell::Cell<ee_base::math::types::GeTransformation> = const {
        std::cell::Cell::new(ee_base::math::types::GeTransformation {
            m: [[1.0, 0.0, 0.0, 0.0], [0.0, 1.0, 0.0, 0.0], [0.0, 0.0, 1.0, 0.0], [0.0, 0.0, 0.0, 1.0]],
        })
    };
}

/// `kCivPowerInsurance`, `kCivPowerCamouflage`, `kCivPowerParatroopers` (rust/sim/tech_consts.h)
const POWER_INSURANCE: i32 = 45;
const POWER_CAMOUFLAGE: i32 = 49;
const POWER_PARATROOPERS: i32 = 52;

/// `gCivPowersManager.HasPower(unit's player, id)`
pub(crate) fn has_power(unit: u64, id: i32) -> i64 {
    let player = crate::units::rec::unit_player_handle(unit) as usize;
    i64::from((crate::host::game().ee_screens_civm_has_power)(player, id))
}

/// `gUnitSetManager.GetSet(GetPowerRecord(kCivPowerCamouflage)->mUnitSet)`
fn camouflage_set() -> i64 {
    let set = crate::tech::civ::tables().power(POWER_CAMOUFLAGE).map_or(0, |r| r.mUnitSet as u32 as usize);
    crate::app::unit_sets::ee_unit_sets_get(set) as usize as i64
}

/// the world table's row: `GetLongValue`, `GetLongValue2` (`unsigned long`s), `GetFloatValue`, `GetFloatValue2`
pub(crate) fn world_long(row: u32) -> i64 {
    ee_data::tables::ee_data_world_entry(row).mLongValue as u32 as i64
}
fn world_long2(row: u32) -> i64 {
    ee_data::tables::ee_data_world_entry(row).mLongValue2 as u32 as i64
}
pub(crate) fn world_float(row: u32, second: bool) -> i64 {
    let e = ee_data::tables::ee_data_world_entry(row);
    i64::from(if second { e.mFloatValue2 } else { e.mFloatValue }.to_bits())
}
use ee_data::world_constants::EEWorldConstant as W;

/// `gPhysics`.
fn physics() -> u64 {
    crate::world::game_hooks::physics_ptr()
}

/// `gWorld.mEffectManager->DestroyEffect(handle)` (world effects.rs: the game's registered effects)
pub(crate) fn destroy_effect(handle: u32) -> i64 {
    use crate::world::effects::{effects, EffectHandle};
    effects().destroy(EffectHandle(handle));
    0
}

/// `&gContinentManager.mRecord` (astar world_view.rs: its registered record)
pub(crate) fn cm() -> &'static crate::astar::cm::EeAStarCmRecord {
    crate::astar::world_view::registered()
}

use crate::astar::cm_unit::PATH_NON_SPACE;

/// `gDataPreLoading->Post*(player->mPlayerID, value)`: 0x404 `PostLoadUnitClass`, 0x409 `PostUnloadUnitClass`, 0x40a
/// `PostLoadTechnology`, 0x40b `PostUnloadTechnology` (ee/EEDataPreLoading.h; its thread is its first member)
///
/// # Safety
/// `player` a live player, the preloading object live.
pub(crate) unsafe fn preload_post(message: u32, player: u64, value: i32) {
    let id = player_id_of(player) as i32;
    // SAFETY: the caller's contract
    unsafe {
        let thread = *((crate::host::game().g_data_preloading)().read() as *const *const ee_base::ts::EeTsThread);
        ee_base::ts::ee_ts_thread_post(
            thread,
            message,
            id as isize as *mut c_void,
            value as isize as *mut c_void,
            true,
        );
    }
}

/// `gUserInterface->PostIconBarOnce()` (the 0x424 post)
fn post_424() -> i64 {
    (crate::host::game().ee_screens_ui_post_icon_bar_once)();
    0
}

/// `gContinentManager.GetContinentByID(id)` (the continents' records, astar cm_io.rs)
fn continent_by_id(id: u16) -> i64 {
    crate::astar::world_view::cm().map_or(0, |r| {
        r.tables().tables[crate::astar::cm::EeAStarCmTable::Continents as usize].get(id as usize).copied().unwrap_or(0)
            as i64
    })
}

/// `gWorld.GetResourceUsers(unit)` (`EEWorld`'s resource users, delta 0: gamecpp world.rs)
pub(crate) fn resource_users(unit: u64) -> i32 {
    (crate::host::game().ee_gamecpp_world_resource_users)(p(world_address()), p(unit), 0) as i32
}

/// Unit `unit`'s `GetTechTreeNode()`'s `mData->mKind`, -1 without a node (its owner's tree's node of its class's
/// technology: tech tree_objects.rs, as cp town_world.rs reads it)
fn node_kind(unit: u64) -> i64 {
    with_world_read(|t| {
        let u = crate::units::rec::unit_view(t, unit)?;
        let technology = u.class()?.technology() as i64;
        let node = u.player()?.tech_tree()?.node(technology)?;
        Some(node.data()?.mKind as i64)
    })
    .unwrap_or(-1)
}

/// `EEUnitBehavior::sTable[i]` (ee_data's unit behaviours list)
fn behavior(i: i64) -> usize {
    ee_data::tables::ee_data_list_get(ee_data::tables::EeDataList::UnitBehaviors, i as usize) as usize
}

/// `gWorld.mGhostUnitsLock->Enter()` / `Leave()` (an ee_base section)
fn ghost_lock(enter: bool) -> i64 {
    with_world_read(|t| {
        if let Some(w) = crate::world::WorldView::global(t) {
            let lock = w.fields().get().mGhostUnitsLock.cast::<ee_base::ts::EeTsSection>().cast_const();
            // SAFETY: live world fields record and its live lock
            unsafe {
                if enter {
                    ee_base::ts::ee_ts_section_enter(lock)
                } else {
                    ee_base::ts::ee_ts_section_leave(lock)
                }
            }
        }
    });
    0
}

/// `mGoalQueues[i]`'s Rust queue.
pub(crate) fn queue(unit: u64, i: i64) -> *mut crate::units::goals::EeUnitsGoalQueue {
    with_unit(unit, |u| u.goal_queues().get(i as usize).copied().unwrap_or(0) as *mut _).unwrap_or(null_mut())
}

/// `GetGoal()`: the unit's `mGoalState`
fn state(unit: u64) -> u64 {
    with_unit(unit, |u| u.complex.mGoalState.map_or(0, crate::ids::GoalId::to_raw)).unwrap_or(0)
}

use crate::unit_ids::EEUnitGoalKind as K;
use crate::units::goal_calls;
use crate::units::rust_goal as rg;

/// `mWaypoints`' Rust list.
fn waypoints(unit: u64) -> *mut crate::units::waypoints::EeUnitsWaypoints {
    with_unit_mut(unit, |u| u.waypoints_mut_ptr()).unwrap_or(null_mut())
}

/// `gMapWidth` (`inB` 0) or `gMapHeight`: the continent manager's record's
pub(crate) fn map_size(b: i64) -> i64 {
    crate::astar::world_view::cm().map_or(0, |r| if b == 0 { r.width as u32 as i64 } else { r.height as u32 as i64 })
}

/// The answer of `ee_units_cu_host`'s statement `op` (None: the C++ host answers it).
///
/// # Safety
/// As the host's: `unit` a live `EEComplexUnit`, `a` the statement's object.
pub(crate) unsafe fn cu(op: i32, unit: u64, a: u64, b: i64, c: i64, f: &mut [f32; 4]) -> Option<i64> {
    use crate::combat::cg_query::{cgq_capture_ignored, cgq_world, EE_COMBAT_XR_IGNORE, EE_COMBAT_XR_IS_IGNORED};
    use crate::combat::world as cw;
    use crate::units::cu_more::*;
    // SAFETY: the host's contract: each statement on live objects, as its C++ did
    unsafe {
        let set_unit_pm_model = |unit: u64, model: *mut c_void| {
            let offset = std::mem::offset_of!(crate::world::unit::Unit, physical_model)
                + std::mem::offset_of!(crate::world::unit::UnitPhysicalModel, model);
            let collision_id = (crate::host::game().ee_ge_pm_set_model)(at(unit, offset), model);
            with_unit_mut(unit, |u| u.physical_model.collision_model = collision_id);
        };
        let affecting = std::ptr::addr_of_mut!((*cx(unit)).mAffectingAreaEffects);
        let area = std::ptr::addr_of_mut!((*cx(unit)).mAreaEffects);
        let world = |f: i32| cgq_world(f, unit, a, 0, None, None);
        Some(match op {
            // the area-effect lists (ee_game screens area_effect_ffi.rs)
            EE_UNITS_CU_AFFECTING_KEEP_STRONGEST => {
                (crate::host::game().ee_screens_ael_keep_strongest)(affecting as usize);
                0
            }
            crate::units::u12a_small::EE_UNITS_CU_T_PM_SET_XY => {
                set_unit_location_xy(unit, f[0], f[1]);
                0
            }
            crate::units::u12a_small::EE_UNITS_CU_T_PM_SET_XYZ => {
                set_unit_location_xyz(unit, f[0], f[1], f[2]);
                0
            }
            crate::units::u12a_small::EE_UNITS_CU_T_PM_SET_LOCATION => {
                set_unit_transform(unit, *pc::<[[f32; 4]; 4]>(a));
                0
            }
            crate::units::u12a_small::EE_UNITS_CU_T_PM_SET_MODEL => {
                set_unit_pm_model(unit, p(a));
                0
            }
            crate::units::u12a_small::EE_UNITS_CU_T_PM_SET_TILE_SCALE => {
                set_unit_scale(unit, (*crate::units::rec::class(unit)).mTileSize as f32);
                0
            }
            crate::units::u12a_small::EE_UNITS_CU_T_INIT => {
                let args = pc::<u64>(a);
                crate::units::cu_life::game::ee_units_cu_init(
                    unit,
                    (*args, *args.add(1), *args.add(2), *args.add(3) as u32),
                );
                0
            }
            EE_UNITS_CU_S_SET_MODEL_FRAME => {
                set_unit_frame(unit, b as u32);
                0
            }
            EE_UNITS_CU_S_SOUND_DEREFERENCE | EE_UNITS_CU_SOUND_DEREFERENCE => (crate::host::game()
                .ee_units_snd_node_op)(
                crate::ids::SoundInstanceHandle::opt_raw((*cx(unit)).mSound),
                1,
                0.0,
                0.0,
                0.0,
            ),
            EE_UNITS_CU_S_SOUND_REFERENCE => (crate::host::game().ee_units_snd_node_op)(
                crate::ids::SoundInstanceHandle::opt_raw((*cx(unit)).mSound),
                0,
                0.0,
                0.0,
                0.0,
            ),
            EE_UNITS_CU_SOUND_STOP => (crate::host::game().ee_units_snd_node_op)(
                crate::ids::SoundInstanceHandle::opt_raw((*cx(unit)).mSound),
                2,
                0.0,
                0.0,
                0.0,
            ),
            EE_UNITS_CU_SOUND_STOP_UNLESS_LOOPING => (crate::host::game().ee_units_snd_node_op)(
                crate::ids::SoundInstanceHandle::opt_raw((*cx(unit)).mSound),
                3,
                0.0,
                0.0,
                0.0,
            ),
            EE_UNITS_CU_PLAY_FRAME_SOUND => {
                let node = (crate::host::game().ee_units_snd_play_node)(a, f[0], f[1], f[2]);
                crate::units::cu_small::game::ee_units_cu_small(
                    crate::units::cu_small::EE_UNITS_CU_S_DO_SET_SOUND,
                    p(unit),
                    p(node),
                    0,
                );
                0
            }
            EE_UNITS_CU_INSURANCE_SOUND => {
                (crate::host::game().ee_units_snd_get)(crate::game_ids::EESoundID::kSoundInsuranceCollected as u32)
                    as usize as i64
            }
            EE_UNITS_CU_PLAY_AT_VOLUME => {
                let vol = (crate::host::game().ee_units_snd_volume)(a);
                (crate::host::game().ee_units_snd_play)(a, vol, 0.0, 1.0);
                0
            }
            EE_UNITS_CU_MODEL => unit_model(unit) as i64,
            EE_UNITS_CU_PM_SET_FRAME => {
                set_unit_frame(unit, b as i32 as u32);
                0
            }
            EE_UNITS_CU_DUMP_LOCATION_ELEMENT => {
                f[0] = unit_transform(unit)[b as usize][c as usize];
                0
            }
            EE_UNITS_CU_SET_HEIGHT_AT_POINT => {
                let h = crate::units::ucn_noted::ee_units_ucn_height_at(
                    crate::units::rec::unit_class_handle(unit),
                    unit,
                    f[0],
                    f[1],
                    f[2],
                );
                let slot = &mut (*cx(unit)).mHeight;
                if *slot != h {
                    *slot = h;
                }
                0
            }
            EE_UNITS_CU_CONTACT_DEREFERENCE => {
                let data = crate::world::unit::contact_cursor::data(a);
                if data != 0 {
                    crate::units::cu_fwd_view::unit_dereference(data);
                }
                0
            }
            EE_UNITS_CU_COPY_LOCATION => {
                set_unit_transform(unit, unit_transform(a));
                0
            }
            EE_UNITS_CU_PM_CLEAR_MODEL => {
                set_unit_pm_model(unit, null_mut());
                0
            }
            EE_UNITS_CU_PM_SET_SCALE => {
                set_unit_scale(unit, f32::from_bits(b as u32));
                0
            }
            EE_UNITS_CU_PM_RESET_LOCATION => {
                set_unit_transform(unit, ee_base::math::types::GeTransformation::default().m);
                0
            }
            EE_UNITS_CU_PM_RESET_FRAME => {
                set_unit_frame(unit, 0);
                0
            }
            EE_UNITS_CU_FANATICISM_FIELDS => {
                graphic_effect(crate::game_ids::EEGraphicEffectID::kGraphicEffectFanaticismEffect as u32) as i64
            }
            EE_UNITS_CU_SET_COLOR => {
                let slot = &mut (*cx(unit)).mColor;
                let col = ee_base::math::types::GeColor { red: f[0], green: f[1], blue: f[2] };
                if *slot != col {
                    *slot = col;
                }
                0
            }
            EE_UNITS_CU_AFFECTING_CLEAR => {
                (crate::host::game().ee_screens_ael_clear)(affecting.cast());
                0
            }
            EE_UNITS_CU_AREA_EFFECTS_CLEAR => {
                (crate::host::game().ee_screens_ael_clear)(area.cast());
                0
            }
            EE_UNITS_CU_DUMP_AFFECTING => {
                (crate::host::game().ee_screens_ae_dump)((*affecting).items()[b as usize].cast(), p(a));
                0
            }
            EE_UNITS_CU_DUMP_AREA_EFFECT => {
                (crate::host::game().ee_screens_ae_dump)((*area).items()[b as usize].cast(), p(a));
                0
            }
            EE_UNITS_CU_AREA_EFFECT_RADIUS => {
                i64::from((crate::host::game().ee_screens_ae_radius)((*area).items()[b as usize] as usize).to_bits())
            }
            EE_UNITS_CU_AFFECTING_REMOVED_FROM => {
                (crate::host::game().ee_screens_ae_removed_from)(
                    (*affecting).items()[b as usize] as usize,
                    unit as usize,
                );
                0
            }
            EE_UNITS_CU_AFFECTING_CHECKSUM => {
                (crate::host::game().ee_screens_ae_checksum)((*affecting).items()[b as usize].cast()) as i64
            }
            EE_UNITS_CU_AREA_EFFECT_CHECKSUM => {
                (crate::host::game().ee_screens_ae_checksum)((*area).items()[b as usize].cast()) as i64
            }
            EE_UNITS_CU_AREA_EFFECTS_ADD => {
                (crate::host::game().ee_screens_ael_add)(area.cast(), p(a).cast());
                0
            }
            EE_UNITS_CU_EFFECT_DEREFERENCE => {
                (crate::host::game().ee_screens_ae_dereference)(p(a).cast());
                0
            }
            // the other unit's lists assigned to themselves
            EE_UNITS_CU_SELF_ASSIGN_AREA_EFFECTS => {
                let l = std::ptr::addr_of_mut!((*cx(a)).mAreaEffects);
                (crate::host::game().ee_screens_ael_assign)(l.cast(), l.cast());
                0
            }
            EE_UNITS_CU_SELF_ASSIGN_AFFECTING => {
                let l = std::ptr::addr_of_mut!((*cx(a)).mAffectingAreaEffects);
                (crate::host::game().ee_screens_ael_assign)(l.cast(), l.cast());
                0
            }
            // the effects
            EE_UNITS_CU_S_DESTROY_HEAL_EFFECT => destroy_effect((*cx(unit)).mHealEffect.mValue),
            EE_UNITS_CU_DESTROY_FIRE_EFFECT => destroy_effect((*cx(unit)).mFireEffect.mValue),
            EE_UNITS_CU_DESTROY_CONVERSION_EFFECT => destroy_effect((*cx(unit)).mConversionEffect.mValue),
            // the world's activation queue (gamecpp)
            EE_UNITS_CU_ACTIVATE => {
                (crate::host::game().ee_gamecpp_world_activate)(p(unit));
                0
            }
            EE_UNITS_CU_ACTIVATE_UNIT => {
                (crate::host::game().ee_gamecpp_world_activate)(p(a));
                0
            }
            EE_UNITS_CU_DEACTIVATE_UNIT => {
                (crate::host::game().ee_gamecpp_world_deactivate)(p(a));
                0
            }
            EE_UNITS_CU_DEACTIVATE_THIS => {
                (crate::host::game().ee_gamecpp_world_deactivate)(p(unit));
                0
            }
            EE_UNITS_CU_SWAP_KIND => (crate::host::game().ee_physics_unit_swap_kind)(p(physics()), p(unit)) as i64,
            // the civilization powers and the camouflage set
            EE_UNITS_CU_HAS_INSURANCE => has_power(unit, POWER_INSURANCE),
            EE_UNITS_CU_HAS_CAMOUFLAGE | EE_UNITS_CU_HAS_CAMOUFLAGE_POWER => has_power(unit, POWER_CAMOUFLAGE),
            EE_UNITS_CU_HAS_PARATROOPERS => has_power(unit, POWER_PARATROOPERS),
            EE_UNITS_CU_CAMOUFLAGE_SET | EE_UNITS_CU_CAMOUFLAGE_POWER_SET => camouflage_set(),
            // the world table
            EE_UNITS_CU_CAMOUFLAGE_TIMING2 => world_long2(W::kWorldCamouflageTiming as u32),
            EE_UNITS_CU_CAMOUFLAGE_TIMING => world_long(W::kWorldCamouflageTiming as u32),
            // the statistics (mPlayer's, or unit a's mPlayer's), the icon bar post, the preloading posts, the continents
            EE_UNITS_CU_STATS_RESET => {
                crate::units::player_stats::player_record(
                    crate::units::rec::unit_player_handle(unit),
                    1,
                    b as i32 as i64,
                    1,
                );
                0
            }
            EE_UNITS_CU_STATS_LOWER => {
                crate::units::player_stats::player_record(
                    crate::units::rec::unit_player_handle(unit),
                    2,
                    b as i32 as i64,
                    1,
                );
                0
            }
            EE_UNITS_CU_UNIT_STATS_RESET => {
                crate::units::player_stats::player_record(
                    crate::units::rec::unit_player_handle(a),
                    1,
                    b as i32 as i64,
                    1,
                );
                0
            }
            EE_UNITS_CU_UNIT_STATS_LOWER => {
                crate::units::player_stats::player_record(
                    crate::units::rec::unit_player_handle(a),
                    2,
                    b as i32 as i64,
                    1,
                );
                0
            }
            EE_UNITS_CU_POST_424 => post_424(),
            EE_UNITS_CU_POST_UNLOAD_TECHNOLOGY => {
                preload_post(0x40b, crate::units::rec::unit_player_handle(unit), (*cx(unit)).mCurrentResearch);
                0
            }
            EE_UNITS_CU_POST_LOAD_TECHNOLOGY => {
                preload_post(0x40a, crate::units::rec::unit_player_handle(unit), b as i32);
                0
            }
            EE_UNITS_CU_CONTINENT_CATEGORY => {
                i64::from(crate::astar::objects::with_continent(a, |c| c.category).unwrap_or(0))
            }
            // EEMovePassengers(this, a, a's player != this's), EETakeOverLoad(this, a) (uu_body.rs)
            EE_UNITS_CU_MOVE_PASSENGERS | EE_UNITS_CU_TAKE_OVER_LOAD => {
                use crate::units::uu_body::{EE_UNITS_UB_DO_MOVE_PASSENGERS, EE_UNITS_UB_DO_TAKE_OVER_LOAD};
                let (what, c) = if op == EE_UNITS_CU_MOVE_PASSENGERS {
                    (EE_UNITS_UB_DO_MOVE_PASSENGERS, i64::from((*rts(a)).mPlayer != (*rts(unit)).mPlayer))
                } else {
                    (EE_UNITS_UB_DO_TAKE_OVER_LOAD, 0)
                };
                crate::units::uu_body::game::ee_units_ub_body(what, unit, a, c, 0, 0);
                0
            }
            // mBehavior == EEUnitBehavior::sTable[b]; the table's entry b (ee_data's list)
            EE_UNITS_CU_BEHAVIOR_IS => {
                i64::from(crate::world::unit_fields::behavior_handle((*cx(unit)).mBehavior) as usize == behavior(b))
            }
            EE_UNITS_CU_BEHAVIOR_TABLE => behavior(b) as i64,
            // gEEAIRegionSize
            crate::units::waypoints::EE_UNITS_WP_REGION_SIZE => *(crate::host::game().g_ai_region_size)() as i64,
            EE_UNITS_CU_CONTINENT_BY_ID => continent_by_id(b as u16),
            EE_UNITS_CU_FANATICISM_COST => world_float(W::kWorldFanaticism as u32, false),
            EE_UNITS_CU_RELOAD_RANGE => world_float(W::kWorldReloadTimeRandomRange as u32, b != 0),
            // mCloaked = gPhysics->mGameTime + the fanaticism's time
            EE_UNITS_CU_START_FANATICISM => {
                let time = crate::units::cu_view::game_time() as i32 as u32;
                (*cx(unit)).mCloaked = time.wrapping_add(world_long(W::kWorldFanaticism as u32) as u32);
                0
            }
            // gPhysics->GetRandom(b, c) (floats: Generate() * (max - min) + min)
            EE_UNITS_CU_RANDOM_BETWEEN => {
                let (min, max) = (f32::from_bits(b as u32), f32::from_bits(c as u32));
                i64::from((crate::units::uc_view::physics_generate() * (max - min) + min).to_bits())
            }
            // the class's members (uck_dispatch.rs, uc_create.rs)
            EE_UNITS_CU_UNLOAD_FAILED_TEXT => crate::units::uck_dispatch::game::ee_units_uck_dispatch(
                crate::units::cls_dispatch::EE_UNITS_BODY_GET_UNLOAD_FAILED_TEXT_ID,
                p(crate::units::cu_fwd_view::transport_class(unit)),
                null_mut(),
                0,
                0,
                0,
                null_mut(),
            ) as i32 as i64,
            EE_UNITS_CU_CREATE_REMAINS_UNIT => {
                crate::units::uc_create::game::call(
                    crate::units::uc_create::EE_UNITS_UC_DO_CREATE_REMAINS_UNIT,
                    [crate::units::rec::unit_class_handle(unit), unit, 0],
                    [0, 0],
                    None,
                    None,
                );
                0
            }
            // EEUnitUtilities' LineBlockedAt from the unit's tile (a: the wall out, then the tile's two longs)
            EE_UNITS_CU_LINE_BLOCKED => {
                let xy = (a as usize + std::mem::size_of::<usize>()) as *mut i32;
                i64::from(crate::units::uu_adapt::ee_units_uu_line_blocked_at(
                    (*rts(unit)).mTileX,
                    (*rts(unit)).mTileY,
                    b as i32,
                    c as i32,
                    &mut *(a as usize as *mut u64),
                    &mut *xy,
                    &mut *xy.add(1),
                ))
            }
            // the combat world's bodies (combat world.rs) and their CBXR records
            EE_UNITS_CU_S_WORLD_IGNORE => {
                world(cw::EE_COMBAT_WORLD_IGNORE);
                0
            }
            EE_UNITS_CU_S_CAPTURE_IGNORE => {
                cgq_capture_ignored(EE_COMBAT_XR_IGNORE, unit, a, 0, 0);
                0
            }
            EE_UNITS_CU_S_WORLD_IS_IGNORED => i64::from(
                world(if b != 0 { cw::EE_COMBAT_WORLD_IS_IGNORED } else { cw::EE_COMBAT_WORLD_IS_IGNORED_ANYWHERE })
                    != 0,
            ),
            EE_UNITS_CU_S_CAPTURE_IS_IGNORED => {
                cgq_capture_ignored(EE_COMBAT_XR_IS_IGNORED, unit, a, b as i32, u32::from(c != 0));
                0
            }
            EE_UNITS_CU_S_WORLD_CAN_REACH => i64::from(world(cw::EE_COMBAT_WORLD_CAN_REACH_UNIT) != 0),
            EE_UNITS_CU_S_WORLD_BORDERING => i64::from(world(cw::EE_COMBAT_WORLD_BORDERING) != 0),
            // gContinentManager (astar cm_inline.rs, cm_queries.rs, cm_unit.rs)
            EE_UNITS_CU_CAN_GET_TO => {
                i64::from(crate::astar::cm_unit::ee_astar_cm_can_get_to(unit, b as i32, c as i32))
            }
            EE_UNITS_CU_CONTINENT_NON_SPACE => i64::from(cm().unit_region_id(unit, PATH_NON_SPACE)),
            EE_UNITS_CU_TILE_CONTINENT_NON_SPACE => i64::from(cm().region_id(b as i32, c as i32, PATH_NON_SPACE)),
            EE_UNITS_CU_CONTINENT_AT => cm().unit_continent_at(a) as i64,
            EE_UNITS_CU_CONTINENT_ID => i64::from(cm().continent_id_at(b as i32, c as i32)),
            EE_UNITS_CU_MAP_SIZE => map_size(b),
            EE_UNITS_CU_IS_SPACE_MAP => is_space_map(),
            // the cargo's event: the unit's player's, at the unit's tile, text b
            EE_UNITS_CU_ADD_EVENT => {
                let r = &*rts(unit);
                add_event(crate::units::rec::player_handle(r.mPlayer), r.mTileX, r.mTileY, NO_SOURCE, 2, b as i32)
            }
            // `EEGetWaitingGatherer(mGatheredResource)` (uu_body.rs)
            EE_UNITS_CU_WAITING_GATHERER => crate::units::uu_body::game::ee_units_ub_body(
                crate::units::uu_body::EE_UNITS_UB_DO_WAITING_GATHERER,
                crate::units::rec::unit_handle((*cx(unit)).mGatheredResource),
                0,
                0,
                0,
                0,
            ),
            // `EEGetBallisticPitch(the unit, its stats, the two points at c, &f[0])` (uu_fill.rs)
            EE_UNITS_CU_BALLISTIC_PITCH => {
                let points = pc::<[f32; 3]>(c as u64);
                i64::from(
                    crate::units::uu_fill::game::ee_units_lf_ballistic_pitch(
                        unit,
                        crate::ids::StatsHandle::opt_u64((*uf(unit)).mStats),
                        *points,
                        *points.add(1),
                        &mut f[0],
                    ) != 0,
                )
            }
            // the goal queues (goals.rs)
            EE_UNITS_CU_GOAL_QUEUE_CLEAR => {
                crate::units::goals::clear_queue(unit, b as usize);
                0
            }
            EE_UNITS_CU_QUEUE_PUSH_GOAL => {
                (&mut *queue(unit, b)).goals.push(a);
                0
            }
            // GoalOp(4, 0, NULL): the front goal popped
            EE_UNITS_CU_QUEUE_POP_FRONT_GOAL => {
                crate::units::goals::pop_delete_queue(unit, b as usize, true);
                0
            }
            // mGoalQueues[0].Insert(1, goal a)
            crate::units::waypoints::EE_UNITS_WP_INSERT_GOAL => {
                (*queue(unit, 0)).add_goal(1, a);
                0
            }
            EE_UNITS_CU_DUMP_QUEUE => crate::units::cu_fwd_view::put(
                a,
                &format!(
                    "OUT OF SYNCH DUMP:  ************** GOAL Queue({:6}) Number Of Goals({:6}) *************
",
                    b as i32,
                    (*queue(unit, b)).len()
                ),
            ),
            // the waypoints (waypoints.rs)
            EE_UNITS_CU_WAYPOINT_COUNT => (*waypoints(unit)).len() as i64,
            EE_UNITS_CU_NEXT_WAYPOINT_POINT => {
                f[..3].fill(0.0);
                if let Some((point, _)) = (*waypoints(unit)).path_start() {
                    f[..3].copy_from_slice(&point);
                }
                0
            }
            EE_UNITS_CU_DUMP_WAYPOINT_SIZE => crate::units::cu_fwd_view::put(
                a,
                &format!(
                    "OUT OF SYNCH DUMP:  Waypoint Size:{}
",
                    (*waypoints(unit)).len()
                ),
            ),
            EE_UNITS_CU_RESET_WAYPOINTS => {
                (*waypoints(unit)).clear();
                0
            }
            EE_UNITS_CU_COPY_WAYPOINTS => {
                let (to, from) = (waypoints(unit), waypoints(a));
                if !std::ptr::eq(to, from) {
                    (*to).clone_from(&*from);
                }
                0
            }
            // the goals (units round 21, fork F: their bodies are Rust, goal_obj.rs, goal_calls.rs)
            EE_UNITS_CU_SET_GOAL => {
                crate::units::goals::ee_units_unit_set_goal(unit, a, b != 0, c as i32 as i32);
                0
            }
            // a location goal ahead: NewLocation(GE2DPoint(f[0], f[1]), true, true, false, 0, false, false)
            EE_UNITS_CU_FLEE_GOAL => {
                let goal = goal_calls::ee_units_goal_new_location(true, f[0], f[1], 0.0, true, false, 0.0, false, 0);
                crate::units::goals::ee_units_unit_set_goal(unit, goal as usize as u64, false, 0);
                0
            }
            EE_UNITS_CU_NEW_LOCATION_GOAL => {
                goal_calls::ee_units_goal_new_location(false, f[0], f[1], 0.0, true, false, 0.0, false, 0) as usize
                    as i64
            }
            EE_UNITS_CU_ATTACK_GOAL_OF => goal_cast(state(a), K::kGoalAttackUnit) as i64,
            EE_UNITS_CU_ATTACK_TARGET_IS_THIS => {
                i64::from(crate::combat::goal_attack::ee_combat_attack_of(a).target == unit)
            }
            EE_UNITS_CU_GROUND_GOAL_OF => goal_cast(state(a), K::kGoalAttackGround) as i64,
            EE_UNITS_CU_GROUND_TARGET => {
                let t = crate::combat::goal_objects::ee_combat_ground_target_point(a);
                i64::from(if b == 0 { t.x } else { t.y }.to_bits())
            }
            EE_UNITS_CU_BUILD_GOAL_TARGET => {
                goal_call(rg::EE_UNITS_GOAL_BUILD_FIELDS, goal_cast(state(unit), K::kGoalBuildRepair), 0, 0)
            }
            EE_UNITS_CU_CAST_CALAMITY_TYPE => goal_calls::ee_units_goal_calamity_type(
                rg::EE_UNITS_GOAL_CALAMITY_FIELDS,
                goal_cast(state(unit), K::kGoalCastCalamity),
                None,
                None,
                None,
            ) as i64,
            EE_UNITS_CU_GATHER_GOAL => goal_cast(state(unit), K::kGoalGather) as i64,
            EE_UNITS_CU_FIND_GATHER_SPOT => i64::from(goal_call(rg::EE_UNITS_GOAL_GATHER_FIND_SPOT, a, unit, 0) != 0),
            EE_UNITS_CU_SET_UNLOAD_TRANSPORT => {
                goal_call(rg::EE_UNITS_GOAL_UNLOAD_SET_TRANSPORT, goal_cast(a, K::kGoalUnloadTransport), unit, 0);
                0
            }
            EE_UNITS_CU_GOAL_CLONE => {
                let b1c = crate::units::goal_obj::goal_b1c(a);
                goal_call(rg::EE_UNITS_GOAL_CLONE, a, 0, u64::from(b1c))
            }
            EE_UNITS_CU_GOAL_SET_QUEUE_OWNER => {
                goal_call(rg::EE_UNITS_GOAL_SET_OWNER, a, (*queue(unit, b)).unit, 0);
                0
            }
            EE_UNITS_CU_GOAL_SUITS => i64::from(goal_call(rg::EE_UNITS_GOAL_SUITS, a, unit, 0) != 0),
            EE_UNITS_CU_GOAL_START => {
                goal_call(rg::EE_UNITS_GOAL_START, a, unit, 0);
                0
            }
            // mGoalQueues[0].GetGoalAt(b)->Abandon(this)
            EE_UNITS_CU_ABANDON_GOAL => {
                let g = (*queue(unit, 0)).goal(b as usize).unwrap_or(0);
                goal_call(rg::EE_UNITS_GOAL_ABANDON, g, unit, 0);
                0
            }
            // mGoalQueues[b].GetFront()->Abandon(this)
            EE_UNITS_CU_QUEUE_ABANDON_FRONT => {
                let g = (*queue(unit, b)).goal(0).unwrap_or(0);
                goal_call(rg::EE_UNITS_GOAL_ABANDON, g, unit, 0);
                0
            }
            EE_UNITS_CU_GOAL_REPLACE => {
                goal_calls::ee_units_goal_call3(
                    rg::EE_UNITS_GOAL_REPLACE_UNIT,
                    a,
                    (b as u64, c as u64),
                    [unit as i64, 0, 0],
                );
                0
            }
            EE_UNITS_CU_DUMP_GOAL_KIND => crate::units::cu_fwd_view::put(
                a,
                &format!(
                    "OUT OF SYNCH DUMP:  Goal Number({:6}) Has a type of:\t{:6}\n",
                    c as i32,
                    i32::from(crate::units::goal_obj::goal_kind_at(
                        (*queue(unit, b)).goal(c as usize).unwrap_or(0) as usize
                    ))
                ),
            ),
            EE_UNITS_CU_DUMP_GOAL_LOCATION => {
                let goal = pc((*queue(unit, b)).goal(c as usize).unwrap_or(0));
                goal_calls::ee_units_goal_point(rg::EE_UNITS_GOAL_LOCATION, goal, 0, &mut *f.as_mut_ptr().cast(), true);
                0
            }
            EE_UNITS_CU_DUMP_STATE_LOCATION => {
                let goal = pc(state(unit));
                goal_calls::ee_units_goal_point(rg::EE_UNITS_GOAL_LOCATION, goal, 0, &mut *f.as_mut_ptr().cast(), true);
                0
            }
            EE_UNITS_CU_GOAL_AUTO_WAYPOINT => {
                let g = (*queue(unit, b)).goal(c as usize).unwrap_or(0);
                i64::from(goal_calls::ee_units_location_goal_of(g).auto_waypoint)
            }
            EE_UNITS_CU_GOAL_CHECKSUM => {
                let g = (*queue(unit, b)).goal(c as usize).unwrap_or(0);
                goal_call(rg::EE_UNITS_GOAL_CHECKSUM, g, 0, 0) as i32 as i64
            }
            // the sight can move: mPlayer != NULL && mPlayer->mSaveVisMap && GetLineOfSight() > 0 && gSightUpdatesEnabled
            EE_UNITS_CU_SIGHT_READY => {
                use crate::units::unit_geom::{line_of_sight, with_unit};
                let ready = with_unit(unit, |u| u.player().is_some_and(|p| p.save_vis_map()) && line_of_sight(u) > 0.0);
                i64::from(ready == Some(true) && sight_updates() != 0)
            }
            // EEMoveSightCircle(f[0], f[1] -> f[2], f[3], GetLineOfSight(), mPlayer) (kSightCircleMove, 4)
            EE_UNITS_CU_MOVE_SIGHT_CIRCLE => {
                use crate::units::unit_geom::{line_of_sight, with_unit};
                let radius = with_unit(unit, line_of_sight).unwrap_or(0.0);
                let (world, player) = (world_address(), crate::units::rec::unit_player_handle(unit));
                crate::units::tile_sight_host::ee_units_tile_sight_circle(
                    world, 14, 4, f[0], f[1], f[2], f[3], radius, player,
                );
                0
            }
            // the gate class's IsSidePart(this): the last part with one before it, or the one before the last
            EE_UNITS_CU_GATE_IS_SIDE_PART => {
                let (next, previous) = ((*cx(unit)).mNextPart, (*cx(unit)).mPreviousPart);
                let middle = next.is_some()
                    && previous.is_some()
                    && crate::units::rec::with_units(|units| {
                        next.and_then(|id| units.get(id)).is_some_and(|n| n.complex.mNextPart.is_none())
                    });
                i64::from((next.is_none() && previous.is_some()) || middle)
            }
            // Init's flags from the class (a, else the unit's): collidable unless an aircraft that does not fly
            // over, a projectile or a waypoint; hideable when a mobile ground unit or an anti-air building
            EE_UNITS_CU_INIT_COLLIDABLE | EE_UNITS_CU_INIT_CAN_BE_HIDDEN => {
                use crate::unit_ids::{EEUnitFamily, EEUnitMovementFlag, EEUnitTypeID};
                let class = if a != 0 { a } else { crate::units::rec::unit_class_handle(unit) };
                let k = &*at::<crate::world::unit_class_fields::EeUnitsUnitClassFields>(
                    class,
                    std::mem::offset_of!(crate::world::UnitClass, fields),
                );
                let air = k.mDomains & EEUnitMovementFlag::kMovementAir as u8 != 0;
                if op == EE_UNITS_CU_INIT_COLLIDABLE {
                    let flies_over = || {
                        let row = crate::units::cls_dispatch::EE_UNITS_BODY_FLIES_OVER;
                        crate::units::cu_fwd_view::class_test(row, class) != 0
                    };
                    let v = k.mIsCollidable
                        && (!air || flies_over())
                        && !k.mIsProjectile
                        && k.mUnitType != EEUnitTypeID::kUnitTypeWaypoint as u32;
                    (*cx(unit)).mIsCollidable = i32::from(v);
                } else {
                    (*cx(unit)).mCanBeHidden = (!air && !k.mIsObstacle && !k.mIsProjectile && k.mMaxVelocity > 0.0)
                        || k.mFamily == EEUnitFamily::kUnitFamilyAABuilding as u32;
                }
                0
            }
            EE_UNITS_CU_QUEUE_GOAL => {
                crate::units::goals::ee_units_unit_queue_goal(unit, a, b as u32 as u32);
                0
            }
            EE_UNITS_CU_DUMP_GROUP => {
                let action = crate::units::group_obj::active_group_fields(
                    (*cx(unit)).mActiveGroup.map_or(0, crate::ids::GroupId::to_raw),
                )
                .mAction;
                let text = format!("OUT OF SYNCH DUMP:  This unit has an active group with an action of {action}\n");
                crate::units::cu_fwd_view::put(a, &text)
            }
            // the path bodies' (waypoints.rs): SetGoal(goal a, true, 0); the goal's location (any kind) into f
            crate::units::waypoints::EE_UNITS_WP_SET_GOAL => {
                crate::units::goals::ee_units_unit_set_goal(unit, a, true, 0);
                0
            }
            crate::units::waypoints::EE_UNITS_WP_GOAL_POINT => {
                let point = goal_calls::ee_units_goal_location_point_any(pc(a));
                f[..3].copy_from_slice(&[point.x, point.y, point.z]);
                0
            }
            // the game's globals and the game's exports on them
            EE_UNITS_CU_FREE_CAMERA => free_camera(),
            EE_UNITS_CU_S_MINIMAP_SHOW | EE_UNITS_CU_MINIMAP_REMOVE => {
                let (x, y) = ((*rts(unit)).mTileX, (*rts(unit)).mTileY);
                (crate::host::game().ee_gamecpp_minimap_move_unit)(minimap(), p(unit), -10000, -10000, x, y);
                0
            }
            EE_UNITS_CU_RELEASE_RESOURCE_USER | EE_UNITS_CU_ADD_RESOURCE_USER => {
                let delta = if op == EE_UNITS_CU_ADD_RESOURCE_USER { 1 } else { -1 };
                let world = p(world_address());
                (crate::host::game().ee_gamecpp_world_resource_users)(
                    world,
                    p(crate::units::rec::unit_handle((*cx(unit)).mGatheredResource)),
                    delta,
                );
                0
            }
            EE_UNITS_CU_CREATE_AREA_EFFECT => (crate::host::game().ee_screens_aem_create)(
                (crate::host::game().g_ae_manager)() as usize,
                b as i32 as u32 as u64,
                unit as usize,
            ) as i64,
            EE_UNITS_CU_UNLOAD_BUTTONS => {
                player_class_media(
                    crate::units::rec::unit_player_handle(unit),
                    (*crate::units::rec::class(unit)).mUnitType as i32,
                    crate::units::upgrade_media::EE_UNITS_UPGRADE_MEDIA_UNLOAD_BUTTONS,
                );
                0
            }
            EE_UNITS_CU_LOAD_BUTTONS => {
                player_class_media(
                    crate::units::rec::unit_player_handle(unit),
                    (*crate::units::rec::class(unit)).mUnitType as i32,
                    crate::units::upgrade_media::EE_UNITS_UPGRADE_MEDIA_LOAD_BUTTONS,
                );
                0
            }
            EE_UNITS_CU_PART_LOAD_BUTTONS => {
                player_class_media(
                    crate::units::rec::unit_player_handle(a),
                    (*crate::units::rec::class(a)).mUnitType as i32,
                    crate::units::upgrade_media::EE_UNITS_UPGRADE_MEDIA_LOAD_BUTTONS,
                );
                0
            }
            EE_UNITS_CU_TOWN_CONTAINS => {
                let pt = crate::astar::hull::EeHullPoint { x: b as i32, y: c as i32 };
                i64::from(
                    crate::astar::objects::with_area(a, |ar, _| {
                        crate::astar::area_ops::ee_astar_area_hull_contains(ar, pt)
                    })
                    .unwrap_or(false),
                )
            }
            EE_UNITS_CU_TOWN_DISTANCE => {
                let pt = crate::astar::hull::EeHullPoint { x: b as i32, y: c as i32 };
                let closest = crate::astar::objects::with_area(a, |ar, _| {
                    crate::astar::area_ops::hull_closest_outline_point(ar, pt)
                })
                .unwrap_or_default();
                let dx = pt.x.wrapping_sub(closest.x);
                let dy = pt.y.wrapping_sub(closest.y);
                i64::from(dx.wrapping_mul(dx).wrapping_add(dy.wrapping_mul(dy)))
            }
            EE_UNITS_CU_S_ANIMATION_MODEL => {
                let m = (crate::host::game().ee_units_gobj_model)(unit_model(unit), (*cx(unit)).mAnimation as usize);
                set_unit_pm_model(unit, p(m));
                0
            }
            EE_UNITS_CU_PM_SET_MODEL => {
                set_unit_pm_model(unit, p((crate::host::game().ee_units_gobj_model)(a, b as usize)));
                0
            }
            EE_UNITS_CU_MODEL_SOUND1 => (crate::host::game().ee_units_gobj_sound)(a, false, b as usize) as i64,
            EE_UNITS_CU_MODEL_SOUND2 => (crate::host::game().ee_units_gobj_sound)(a, true, b as usize) as i64,
            EE_UNITS_CU_PM_SET_FOUNDATION_MODEL => {
                let g = crate::units::uu_body::game::ee_units_ub_body(
                    crate::units::uu_body::EE_UNITS_UB_DO_PLAYER_CLASS_GRAPHIC,
                    crate::units::rec::unit_player_handle(unit),
                    crate::units::rec::unit_class_handle(unit),
                    0,
                    0,
                    0,
                ) as u64;
                set_unit_pm_model(unit, p((crate::host::game().ee_units_gobj_main_model)(g)));
                0
            }
            EE_UNITS_CU_PM_SET_ANIMATION_MODEL => {
                set_unit_pm_model(
                    unit,
                    p((crate::host::game().ee_units_gobj_model)(a, (*cx(unit)).mAnimation as usize)),
                );
                0
            }
            EE_UNITS_CU_RESIZE_TURRET_ANGLES => {
                let n = (crate::host::game().ee_units_gobj_vec_len)(a, 0) as i64;
                crate::units::cu_more::game::ee_units_cu_more(
                    crate::units::cu_more::EE_UNITS_CUM_DO_RESIZE_TURRETS,
                    unit,
                    n,
                    0,
                    0,
                    0.0,
                    0.0,
                    0.0,
                    None,
                    None,
                );
                0
            }
            EE_UNITS_CU_MODEL_ORBITAL_COUNT | EE_UNITS_CU_GRAPHIC_ORBITAL_COUNT => {
                (crate::host::game().ee_units_gobj_vec_len)(a, 1) as i64
            }
            EE_UNITS_CU_UNIT_MODEL_PARTS => (crate::host::game().ee_units_gobj_vec_len)(unit_model(a), 0) as i64,
            EE_UNITS_CU_GRAPHIC_NUM_PARTS => (crate::host::game().ee_units_gobj_vec_len)(a, 0) as i64,
            EE_UNITS_CUM_EFFECT_TOP => {
                let frame = if b != 0 { unit_frame(unit) } else { 0 };
                let gm = (crate::host::game().ee_units_gobj_model)(unit_model(unit), (*cx(unit)).mAnimation as usize);
                let top = (crate::host::game().ee_units_gemod_box_top)(gm, frame);
                let loc = ee_base::math::types::GeTransformation { m: unit_transform(unit) };
                let pt = loc.apply_point(ee_base::math::types::Ge3DPoint::new(top[0], top[1], top[2]));
                CUM_POINT.with(|cell| cell.set([pt.x, pt.y, pt.z]));
                0
            }
            EE_UNITS_CUM_POINT_OUT => {
                let pt = CUM_POINT.with(|cell| cell.get());
                f[0] = pt[0];
                f[1] = pt[1];
                f[2] = pt[2];
                0
            }
            EE_UNITS_CUM_LOAD_LOCATION => {
                CUM_XFORM.with(|cell| cell.set(ee_base::math::types::GeTransformation { m: unit_transform(unit) }));
                0
            }
            EE_UNITS_CUM_LOCATION_OUT => {
                let t = CUM_XFORM.with(|cell| cell.get());
                f[0] = t.m[0][3];
                f[1] = t.m[1][3];
                f[2] = t.m[2][3];
                0
            }
            EE_UNITS_CUM_SET_YPR => {
                CUM_XFORM.with(|cell| {
                    let mut t = cell.get();
                    t.set_orientation(ee_base::math::transform::RotationOrder::Ypr, f[0], f[1], f[2]);
                    cell.set(t);
                });
                0
            }
            EE_UNITS_CUM_APPLY_TRANSFORMATION => {
                let t = CUM_XFORM.with(|cell| cell.get());
                crate::units::u12a_small::game::ee_units_cu_set_transformation(unit, &t.m, true);
                0
            }
            EE_UNITS_CUM_GROUND_POINT => {
                let pt = (crate::host::game().ee_units_map_ground_point)(0, [f[0], f[1], f[2]]);
                CUM_POINT.with(|cell| cell.set(pt));
                0
            }
            EE_UNITS_CUM_CLASS_GROUND => {
                let mut pt = CUM_POINT.with(|cell| cell.get());
                crate::units::uck_dispatch::game::ee_units_uck_dispatch(
                    crate::units::cls_dispatch::EE_UNITS_BODY_GROUND_LOCATION,
                    p(crate::units::rec::unit_class_handle(unit)),
                    null_mut(),
                    0,
                    0,
                    0,
                    pt.as_mut_ptr(),
                );
                CUM_POINT.with(|cell| cell.set(pt));
                0
            }
            EE_UNITS_CUM_POSITION_AT_POINT => {
                let pt = CUM_POINT.with(|cell| cell.get());
                CUM_XFORM.with(|cell| {
                    let mut t = cell.get();
                    t.m[0][3] = pt[0];
                    t.m[1][3] = pt[1];
                    t.m[2][3] = pt[2];
                    cell.set(t);
                });
                0
            }
            EE_UNITS_CUM_APPLY_UP => {
                let t = CUM_XFORM.with(|cell| cell.get());
                let v = t.apply_vector(ee_base::math::types::GeVector::new(0.0, 1.0, 0.0));
                CUM_VECTOR.with(|cell| cell.set([v.x, v.y, v.z]));
                0
            }
            EE_UNITS_CUM_VECTOR_OUT => {
                let v = CUM_VECTOR.with(|cell| cell.get());
                f[0] = v[0];
                f[1] = v[1];
                f[2] = v[2];
                0
            }
            EE_UNITS_CUM_TERRAIN_PITCH => {
                let t = CUM_XFORM.with(|cell| cell.get());
                let m = {
                    let r = crate::world::WorldRead::begin();
                    crate::world::WorldView::global(&r).and_then(|w| w.map()).map_or(0, |m| m.handle())
                };
                f[0] = (crate::host::game().ee_gamecpp_map_terrain_pitch)(p(m), std::ptr::from_ref(&t.m).cast());
                0
            }
            EE_UNITS_CUM_TERRAIN_ROLL => {
                let t = CUM_XFORM.with(|cell| cell.get());
                let m = {
                    let r = crate::world::WorldRead::begin();
                    crate::world::WorldView::global(&r).and_then(|w| w.map()).map_or(0, |m| m.handle())
                };
                f[0] = (crate::host::game().ee_gamecpp_map_terrain_roll)(p(m), std::ptr::from_ref(&t.m).cast());
                0
            }
            EE_UNITS_CUM_SET_LOCATION => {
                let t = CUM_XFORM.with(|cell| cell.get());
                set_unit_transform(unit, t.m);
                0
            }
            EE_UNITS_CUM_HAS_MODEL => i64::from(
                (*uf(a)).mComplexUnit.is_some() && (crate::host::game().ee_units_gobj_main_model)(unit_model(a)) != 0,
            ),
            EE_UNITS_CUM_TOP_POINT_OF => {
                let pt = (crate::host::game().ee_units_gobj_point)(unit_model(a), true);
                f[0] = pt[0];
                f[1] = pt[1];
                f[2] = pt[2];
                0
            }
            EE_UNITS_CUM_APPLY_OF => {
                let loc =
                    ee_base::math::types::GeTransformation { m: unit_transform(crate::units::rec::complex_handle(a)) };
                let pt = loc.apply_point(ee_base::math::types::Ge3DPoint::new(f[0], f[1], f[2]));
                CUM_POINT.with(|cell| cell.set([pt.x, pt.y, pt.z]));
                0
            }
            EE_UNITS_CUM_POSITION_OF => {
                CUM_POINT.with(|cell| cell.set(unit_position(a)));
                0
            }
            _ => return None,
        })
    }
}

/// The answer of `ee_units_eu_host`'s statement `op` (None: the C++ host answers it).
///
/// # Safety
/// As the host's: `unit` a live `EEUnit`, `a` the statement's object.
pub(crate) unsafe fn eu(op: i32, unit: u64, a: u64, b: i64, c: i64) -> Option<i64> {
    use crate::world::unit_arrays::{mut_at, ref_at, slice_at, slice_at_mut};
    let cls_links = |cls: u64| {
        // SAFETY: a live record (host contract, unverified: census-laundering.md)
        unsafe {
            ref_at::<crate::world::unit_class_fields::EeUnitsUnitClassLinks>(
                cls as usize + std::mem::offset_of!(crate::world::UnitClass, links),
            )
        }
    };
    let cls_type = |u: u64| {
        // SAFETY: a live record (host contract, unverified: census-laundering.md)
        unsafe {
            ref_at::<crate::world::unit_class_fields::EeUnitsUnitClassFields>(crate::units::rec::class(u) as usize)
        }
        .mUnitType as i32
    };
    let tile_xy = |u: u64| with_unit(u, |x| (x.rts.mTileX, x.rts.mTileY)).unwrap_or((0, 0));
    let complex = crate::units::rec::complex_handle(unit);
    Some(match op {
        // the attacked unit's player's event at its tile, from (b, c)
        crate::units::eu_hit::EE_UNITS_EU_ADD_ATTACK_EVENT => {
            let (player_id, tx, ty) =
                with_unit(unit, |x| (x.rts.mPlayer, x.rts.mTileX, x.rts.mTileY)).unwrap_or((None, 0, 0));
            add_event(crate::units::rec::player_handle(player_id), tx, ty, (b as i32, c as i32), 1, -1)
        }
        crate::units::eu_hit::EE_UNITS_EU_GATE_EFFECT_LINKED => {
            let cls = crate::units::rec::unit_class_handle(unit);
            let fx = cls_links(cls).mDamageEffect.raw() as u64;
            let target = last_linked(class_of_kind(cls, crate::units::kinds::EE_CLASS_KIND_GATE), complex);
            create_unit_effect(target, fx, 0, false);
            0
        }
        crate::units::eu_hit::EE_UNITS_EU_GATE_EFFECT_CARRIER => {
            let cls = crate::units::rec::unit_class_handle(unit);
            let fx = cls_links(cls).mDamageEffect.raw() as u64;
            let gate = last_linked(class_of_kind(cls, crate::units::kinds::EE_CLASS_KIND_GATE), complex);
            let target = crate::units::rec::with_units(|units| {
                units.get_by_handle(gate).map_or(0, |u| units.handle_of_opt(u.complex.mPreviousPart))
            });
            create_unit_effect(target, fx, 0, false);
            0
        }
        crate::units::eu_hit::EE_UNITS_EU_MINIMAP_PING => {
            let (tx, ty) = tile_xy(unit);
            let pt = [tx as f32, ty as f32];
            (crate::host::game().ee_rts_minimap_ping)(&pt);
            0
        }
        EE_UNITS_EU_DEATH_SOUND_PLAY => {
            let stats = with_unit(unit, |u| crate::ids::StatsHandle::opt_u64(u.unit.mStats)).unwrap_or(0);
            // SAFETY: a live record (host contract, unverified: census-laundering.md)
            let snd = unsafe {
                ref_at::<crate::world::stats_fields::EeUnitsUnitClassUpgradeLinks>(
                    stats as usize + std::mem::offset_of!(crate::world::UnitClassUpgrade, links),
                )
            }
            .mDeathSound;
            // SAFETY: a live record (host contract, unverified: census-laundering.md)
            let fp = unsafe { slice_at::<f32>(a as usize, 3) };
            (crate::host::game().ee_units_snd_play_sample)(snd.raw() as u64, fp[0], fp[1], fp[2], false, true);
            0
        }
        EE_UNITS_EU_DOPPELGANGER_TILE_SHOWN => {
            let (tx, ty) = tile_xy(unit);
            crate::units::dm_body::game::ee_units_dm_body(
                crate::units::dm_body::EE_UNITS_DM_DO_TILE_SHOWN,
                p(a),
                tx as i64,
                ty as i64,
                crate::units::rec::unit_player_handle(unit) as usize as i64,
            );
            0
        }
        EE_UNITS_EU_ACTIVATE_COMPLEX => {
            (crate::host::game().ee_gamecpp_world_activate)(p(complex));
            0
        }
        EE_UNITS_EU_RESORT => {
            (crate::host::game().ee_gamecpp_world_resort)(p(unit));
            0
        }
        EE_UNITS_EUM_DEACTIVATE => {
            (crate::host::game().ee_gamecpp_world_deactivate)(p(complex));
            0
        }
        EE_UNITS_EUM_RTS_INVALIDATE => {
            (crate::host::game().ee_rts_unit_invalidate)(p(unit));
            0
        }
        EE_UNITS_EU_KILL_UNIT => {
            (crate::host::game().ee_rts_player_kill_unit)(
                p(crate::units::rec::unit_player_handle(unit)),
                p(unit),
                false,
            );
            0
        }
        EE_UNITS_EUM_RANDOM => crate::units::uc_view::physics_random_range(b as i32, c as i32) as i64,
        crate::units::eu_hit::EE_UNITS_EU_APPLY_MODIFIERS => {
            let list = with_unit_mut(complex, |u| std::ptr::from_mut(&mut u.complex.mAffectingAreaEffects).cast())
                .unwrap_or(null_mut());
            // SAFETY: a live, unaliased record (host contract, unverified: census-laundering.md)
            let v = unsafe { slice_at_mut::<i32>(a as usize, 2) };
            let (v0, v1) = (std::ptr::from_mut(&mut v[0]), std::ptr::from_mut(&mut v[1]));
            (crate::host::game().ee_screens_ael_apply_modifiers)(list, 1, v0, v1, p(complex));
            0
        }
        // gDoppelgangerManager.GetDoppelganger(tile a, this, mPlayer->mPlayerID) != NULL (dm_body.rs)
        EE_UNITS_EU_HAS_DOPPELGANGER => {
            use crate::units::unit_geom::with_unit;
            let id = with_unit(unit, |u| u.player().map_or(0, |p| p.id() as i32)).unwrap_or(0);
            let d = crate::units::dm_body::game::ee_units_dm_body(
                crate::units::dm_body::EE_UNITS_DM_DO_GET,
                p(a),
                unit as i64,
                id as i64,
                0,
            );
            i64::from(d != 0)
        }
        EE_UNITS_EU_CLEAR_CAMERA_UNIT => {
            (crate::host::game().ee_screenscpp_camera_clear_unit_a)();
            0
        }
        EE_UNITS_EU_CLEAR_CAMERA_UNIT_B => {
            (crate::host::game().ee_screenscpp_camera_clear_unit_b)();
            0
        }
        EE_UNITS_EU_MINIMAP_MOVE => {
            let (x, y) = tile_xy(unit);
            (crate::host::game().ee_gamecpp_minimap_move_unit)(minimap(), p(unit), x, y, b as i32, c as i32);
            0
        }
        // gContinentManager (astar cm_inline.rs)
        EE_UNITS_EU_CONTINENT_AT => cm().unit_continent_at(unit) as i64,
        EE_UNITS_EU_MAP_SIZE => map_size(b),
        // gWorld.mPlayers[b]->mSavedGroups.Reset(c, 1)
        crate::units::eu_hit::EE_UNITS_EU_STATS_RESET => {
            let t = crate::world::WorldRead::begin();
            let player = crate::world::WorldView::global(&t).and_then(|w| w.player(b as usize));
            if let Some(pl) = player {
                crate::units::player_stats::player_record(pl.handle(), 1, c as i32 as i64, 1);
            }
            0
        }
        crate::units::eu_hit::EE_UNITS_EU_POST_424 => post_424(),
        EE_UNITS_EU_INFLUENCE_REMOVE => {
            let (table, _) = crate::astar::modifier_obj::mod_host_influence();
            if !table.is_null() {
                let (tx, ty) = tile_xy(unit);
                // SAFETY: a live, unaliased record (host contract, unverified: census-laundering.md)
                crate::cp::ffi::ee_cp_influence_unit(unsafe { mut_at(table as usize) }, false, unit, tx, ty);
            }
            0
        }
        EE_UNITS_EU_INFLUENCE_ADD => {
            let (table, _) = crate::astar::modifier_obj::mod_host_influence();
            if !table.is_null() {
                // SAFETY: a live, unaliased record (host contract, unverified: census-laundering.md)
                crate::cp::ffi::ee_cp_influence_unit(unsafe { mut_at(table as usize) }, true, unit, b as i32, c as i32);
            }
            0
        }
        EE_UNITS_EU_CONTINENT_CATEGORY => {
            i64::from(crate::astar::objects::with_continent(a, |c| c.category).unwrap_or(0))
        }
        // gWorld.mPlayers[b] != NULL && its mComputerPlayer != NULL && that one's mUnitsState != NULL
        crate::units::eu_hit::EE_UNITS_EU_HAS_UNITS_STATE => {
            let t = crate::world::WorldRead::begin();
            let player = crate::world::WorldView::global(&t).and_then(|w| w.player(b as usize));
            i64::from(player.is_some_and(|pl| {
                // SAFETY: a live record (host contract, unverified: census-laundering.md)
                let cp = unsafe { ref_at::<crate::units::player_objects::EeUnitsPlayerObjects>(
                    crate::units::player_objects::objects_of(pl.handle()) as usize,
                ) }
                .mComputerPlayer
                .raw() as u64;
                cp != 0
                    // SAFETY: a live record (host contract, unverified: census-laundering.md)
                    && !unsafe { ref_at::<crate::cp::objects::EeCpObjects>(crate::cp::objects::objects_of(cp) as usize) }
                        .mUnitsState
                        .is_null()
            }))
        }
        // EECombatDamageEffect{mHitPoints, b, mStats->mMaxHitPoints, effect a's GetParam2()} (combat captured.rs)
        crate::units::eu_hit::EE_UNITS_EU_DAMAGE_EFFECT_FORMULA => {
            // SAFETY: a live record (host contract, unverified: census-laundering.md)
            let effect = unsafe {
                ref_at::<ee_data::tables::EeDataGraphicEffectFields>(
                    crate::world::game_hooks::graphic_effect_fields(a) as usize
                )
            };
            let input = crate::combat::EeCombatDamageEffectIn {
                old_hit_points: with_unit(unit, |u| u.unit.mHitPoints as i32).unwrap_or(0),
                hit_points: b as i32,
                max_hit_points: crate::units::rec::with_unit_stats(unit, |s| s.mMaxHitPoints as i32).unwrap_or(0),
                threshold: effect.mParam2,
            };
            crate::combat::captured::ee_combat_damage_effect_captured(&input) as i64
        }
        // the forests (astar records; cm_world.rs): GetForestAt(this), a's GetNextRenewal() <= the game time
        // (unsigned), RegrowTrees(this's tile, b, c), SetNextRenewal(b)
        EE_UNITS_EUM_FOREST => cm().unit_area_at(crate::astar::cm_queries::CmArea::Forest, unit) as i64,
        EE_UNITS_EUM_FOREST_DUE => i64::from(
            crate::astar::objects::with_forest(a, |f| f.next_renewal).unwrap_or(0)
                <= crate::units::cu_view::game_time() as i32 as u32,
        ),
        EE_UNITS_EUM_REGROW => {
            let (tx, ty) = tile_xy(unit);
            crate::astar::cm_world::ee_astar_forest_regrow(a, tx, ty, b as i32, c as i32);
            0
        }
        EE_UNITS_EUM_SET_NEXT_RENEWAL => {
            crate::astar::objects::with_forest(a, |f| f.next_renewal = b as i32 as u32);
            0
        }
        // (a or this)->mUnitClass->mShotEffect != NULL && its mKind == kEffect3DTracers
        crate::units::eu_hit::EE_UNITS_EU_SHOOTS_TRACERS => {
            let other = if a != 0 { a } else { unit };
            let effect = cls_links(crate::units::rec::unit_class_handle(other)).mShotEffect.raw() as u64;
            i64::from(
                effect != 0
                    // SAFETY: a live record (host contract, unverified: census-laundering.md)
                    && unsafe { ref_at::<ee_data::tables::EeDataGraphicEffectFields>(
                        crate::world::game_hooks::graphic_effect_fields(effect) as usize,
                    ) }
                    .mKind as i64
                        == crate::game_ids::EEEffectKind::kEffect3DTracers as i64,
            )
        }
        // mPlayer->AddOffMapUnit(this): its lists' off-map entry at the unit's tile and the game time
        EE_UNITS_EU_ADD_OFF_MAP => {
            let player = crate::units::rec::unit_player_handle(unit);
            let time = if physics() != 0 { crate::units::cu_view::game_time() } else { 0 };
            let (tx, ty) = tile_xy(unit);
            // SAFETY: a live record (host contract, unverified: census-laundering.md)
            let lists = unsafe {
                ref_at::<crate::units::player_objects::EeUnitsPlayerObjects>(crate::units::player_objects::objects_of(
                    player,
                ) as usize)
            }
            .mLists
            .as_ptr();
            // SAFETY: a live, unaliased record (host contract, unverified: census-laundering.md)
            unsafe { mut_at::<crate::units::player_lists::EeUnitsPlayerLists>(lists as usize) }
                .off_map(crate::units::player_lists::OffMapOp::Add { unit, x: tx, y: ty, time: time as u32 });
            0
        }
        EE_UNITS_EU_CONTINENT_BY_ID => continent_by_id(b as u16),
        // gDataPreLoading->PostUnloadUnitClass / PostLoadUnitClass(mPlayer->mPlayerID, mUnitClass->mUnitType)
        EE_UNITS_EUM_POST_UNLOAD => {
            preload_post(0x409, crate::units::rec::unit_player_handle(unit), cls_type(unit));
            0
        }
        EE_UNITS_EUM_POST_LOAD => {
            preload_post(0x404, crate::units::rec::unit_player_handle(unit), cls_type(unit));
            0
        }
        EE_UNITS_EU_CONTINENT_ID => i64::from(cm().continent_id_at(b as i32, c as i32)),
        // the camera's unit b (ee_game app camera_ffi.rs) resolved is this unit
        EE_UNITS_EU_CAMERA_UNIT_IS_THIS => {
            let id = (crate::host::game().ee_app_camera_unit)(b as u32);
            i64::from(crate::units::ffi::ee_units_resolve(id) as u64 == unit)
        }
        EE_UNITS_EUM_UNLOAD_MEDIA => {
            player_class_media(
                crate::units::rec::unit_player_handle(unit),
                cls_type(unit),
                crate::units::upgrade_media::EE_UNITS_UPGRADE_MEDIA_UNLOAD,
            );
            0
        }
        EE_UNITS_EUM_SET_CLASS_MEDIA => {
            player_class_media(
                crate::units::rec::unit_player_handle(unit),
                cls_type(unit),
                crate::units::upgrade_media::EE_UNITS_UPGRADE_MEDIA_LOAD,
            );
            0
        }
        EE_UNITS_EUM_FOREST_TILES => i64::from(crate::astar::cm_io::area_tile_count(a)),
        _ => return None,
    })
}

/// The answer of the sight host's statement `op` (the tile sight's and the cloaking utilities'; None: the C++ host
/// answers it). `a`, `b` objects, `c`, `d` values.
///
/// # Safety
/// As the host's: live objects.
pub(crate) fn sight(op: i32, a: u64, b: u64, c: i64, d: i64, f: &mut [f32; 3]) -> Option<i64> {
    use crate::units::dm_body::{game::ee_units_dm_body, EE_UNITS_DM_DO_TILE_HIDDEN, EE_UNITS_DM_DO_TILE_SHOWN};
    Some(match op {
        crate::units::tile_sight_host::EE_UNITS_TILE_SIGHT_SHOWN => {
            ee_units_dm_body(EE_UNITS_DM_DO_TILE_SHOWN, p(a), c as i32 as i64, d as i32 as i64, b as i64);
            0
        }
        crate::units::tile_sight_host::EE_UNITS_TILE_SIGHT_HIDDEN => {
            ee_units_dm_body(EE_UNITS_DM_DO_TILE_HIDDEN, p(a), b as i64, 0, 0);
            0
        }
        crate::units::sight_host::EE_UNITS_SIGHT_ENABLED => sight_updates(),
        // the unit's tech tree node's kind (-1: none)
        crate::units::sight_host::EE_UNITS_SIGHT_U_NODE_KIND => node_kind(a) as i32 as i64,
        // the player a's first sighting: mSavedGroups.Reset(0x18, 1)
        crate::units::tile_sight_host::EE_UNITS_TILE_SIGHT_FIRST => {
            crate::units::player_stats::player_record(a, 1, 0x18, 1);
            0
        }
        crate::units::sight_host::EE_UNITS_SIGHT_SHOW | crate::units::sight_host::EE_UNITS_SIGHT_SHOW_OFF => {
            let on = op == crate::units::sight_host::EE_UNITS_SIGHT_SHOW;
            (crate::host::game().ee_gamecpp_minimap_count_cell)(minimap(), c as i32, d as i32, on);
            0
        }
        crate::units::uu_cloak::EE_UNITS_CK_FREE_CAMERA => free_camera(),
        crate::units::uu_cloak::EE_UNITS_CK_SPACE_MAP => is_space_map(),
        // `gWorld.mMap`'s AddSight / RemoveSight of player a at (f[0], f[1]) with the wonder sight radius
        crate::units::sight_host::EE_UNITS_SIGHT_WONDER | crate::units::sight_host::EE_UNITS_SIGHT_WONDER_OFF => {
            let radius = f32::from_bits(world_float(W::kWorldWonderSightRadius as u32, false) as u32);
            let add = op == crate::units::sight_host::EE_UNITS_SIGHT_WONDER;
            (crate::host::game().ee_gamecpp_mx_sight)(p(world_map()), p(a), f[0], f[1], radius, false, add);
            0
        }
        // the mesh's ReferenceTile / DereferenceTile of the tile (c, d)
        crate::units::sight_host::EE_UNITS_SIGHT_SHOW_TILE => world_mesh_q(MAP_Q_REFERENCE_TILE, c, d),
        crate::units::sight_host::EE_UNITS_SIGHT_SHOW_TILE_OFF => world_mesh_q(MAP_Q_DEREFERENCE_TILE, c, d),
        // `DestroyEffect` of the handle in c's low 32 bits
        crate::units::uu_cloak::EE_UNITS_CK_DESTROY_EFFECT => destroy_effect(c as u32),
        crate::units::uu_cloak::EE_UNITS_CK_CONTINENT => i64::from(cm().region_id(c as i32, d as i32, PATH_NON_SPACE)),
        // unit a's AddCenterOffset of f[0], f[1] (cu_more.rs)
        crate::units::sight_host::EE_UNITS_SIGHT_CENTER => {
            let (x, y) = crate::units::cu_more::game::center_offset(a, f[0], f[1]);
            f[0] = x;
            f[1] = y;
            0
        }
        _ => return None,
    })
}

/// The answer of the doppelganger hosts' statement `op` (`ee_units_dop_host`'s with `dop`, else
/// `ee_units_dm_host`'s; None: the C++ host answers it).
///
/// # Safety
/// As the hosts': live objects.
pub(crate) unsafe fn dop(op: i32, unit: u64, a: u64, b: i64, c: i64) -> Option<i64> {
    use crate::world::unit_arrays::{mut_at, ref_at};
    let cls_fields = |u: u64| {
        // SAFETY: a live record (host contract, unverified: census-laundering.md)
        unsafe {
            ref_at::<crate::world::unit_class_fields::EeUnitsUnitClassFields>(crate::units::rec::class(u) as usize)
        }
    };
    let dop_mut = |u: u64| {
        // SAFETY: a live, unaliased record (host contract, unverified: census-laundering.md)
        unsafe {
            mut_at::<crate::units::obj_fields::EeUnitsComplexDopFields>(
                crate::units::obj_fields::EeUnitsComplexDopFields::of(u) as usize,
            )
        }
    };
    let dop_ref = |u: u64| {
        // SAFETY: a live record (host contract, unverified: census-laundering.md)
        unsafe {
            ref_at::<crate::units::obj_fields::EeUnitsComplexDopFields>(
                crate::units::obj_fields::EeUnitsComplexDopFields::of(u) as usize,
            )
        }
    };
    Some(match op {
        crate::units::dop_file::EE_UNITS_DOP_MESH_Z => mesh_z_bits(b, c),
        crate::units::dop_repair::EE_UNITS_DOP_OWN_TECH_NODE => {
            tech_node_ptr(crate::units::rec::unit_player_handle(unit), cls_fields(unit).mTechnology as i64) as i64
        }
        crate::units::dop_file::EE_UNITS_DOP_MODEL_FOUNDATION => {
            let model = crate::units::uu_body::game::ee_units_ub_body(
                crate::units::uu_body::EE_UNITS_UB_DO_PLAYER_CLASS_GRAPHIC,
                crate::units::rec::unit_player_handle(a),
                crate::units::rec::unit_class_handle(b as u64),
                0,
                0,
                0,
            ) as usize as *mut crate::units::obj_fields::EeCxxGraphicObject;
            dop_mut(unit).mModel = model;
            0
        }
        crate::units::dop_file::EE_UNITS_DOP_MODEL_OF => {
            let model = unit_model(a) as usize as *mut crate::units::obj_fields::EeCxxGraphicObject;
            dop_mut(unit).mModel = model;
            0
        }
        crate::units::dop_more::EE_UNITS_DOPX_OLD_FOUNDATION => {
            let cls = crate::units::rec::unit_class_handle(unit);
            let is_land =
                crate::units::cu_fwd_view::class_test(crate::units::cls_dispatch::EE_UNITS_BODY_IS_LAND_BUILDING, cls)
                    != 0;
            let not_farm = cls_fields(unit).mUnitType != crate::unit_ids::EEUnitTypeID::kUnitTypeFarm as u32;
            let val = with_unit_mut(unit, |u| {
                let v = is_land && not_farm && !u.complex.mIsBuilt && u.unit.mHitPoints == 1;
                u.complex.mIsFoundation = v;
                v
            })
            .unwrap_or(false);
            i64::from(val)
        }
        // goal a's RepairPointers(b, c), its location goal's auto-waypoint flag (cast: 0 when not a location goal)
        crate::units::dop_repair::EE_UNITS_DOP_GOAL_REPAIR => {
            goal_call(rg::EE_UNITS_GOAL_REPAIR, a, b as u32 as u64, c as u32 as u64) as i32 as i64
        }
        crate::units::dop_repair::EE_UNITS_DOP_LOCATION_AUTO => {
            i64::from(goal_calls::ee_units_location_goal_of(a).auto_waypoint)
        }
        crate::units::dop_repair::EE_UNITS_DOP_IS_AUTO_WAYPOINT_GOAL => {
            let goal = goal_cast(a, K::kGoalLocation);
            i64::from(goal != 0 && goal_calls::ee_units_location_goal_of(goal).auto_waypoint)
        }
        crate::units::dop_repair::EE_UNITS_DOP_AREA_EFFECTS_CLEAR => {
            let ptr =
                with_unit_mut(unit, |u| std::ptr::from_mut(&mut u.complex.mAreaEffects).cast()).unwrap_or(null_mut());
            (crate::host::game().ee_screens_ael_clear)(ptr);
            0
        }
        // EEFindLoadedGhost(b): the unit made for the ghost, when it is a complex unit
        crate::units::dop_repair::EE_UNITS_DOP_FIND_LOADED_GHOST => find_loaded_ghost(b as u32) as i64,
        // gDataPreLoading->PostLoadTechnology(GetPlayer()->mPlayerID, b), PostLoadUnitClass(.., its class's type)
        crate::units::dop_repair::EE_UNITS_DOP_POST_LOAD_TECHNOLOGY => {
            preload_post(0x40a, crate::units::rec::unit_player_handle(unit), b as i32);
            0
        }
        crate::units::dop_more::EE_UNITS_DOPX_POST_LOAD_CLASS => {
            preload_post(0x404, crate::units::rec::unit_player_handle(unit), cls_fields(unit).mUnitType as i32);
            0
        }
        crate::units::dop_repair::EE_UNITS_DOP_PAST_LAST_FRAME => {
            let model = unit_stats_model(unit) as u64;
            let anim = with_unit(unit, |u| u.complex.mAnimation as usize).unwrap_or(0);
            // SAFETY: a live graphic object handle (host contract, unverified: census-laundering.md)
            let last = unsafe { crate::units::rec::with_graphic(model, |g| g.mLastFrames[anim]) }.unwrap_or(0);
            i64::from(last <= unit_frame(unit))
        }
        crate::units::dop_repair::EE_UNITS_DOP_RESTART_ANIMATION => {
            let model = unit_stats_model(unit) as u64;
            let anim = with_unit(unit, |u| u.complex.mAnimation as usize).unwrap_or(0);
            // SAFETY: a live graphic object handle (host contract, unverified: census-laundering.md)
            let start = unsafe { crate::units::rec::with_graphic(model, |g| g.mStartFrames[anim]) }.unwrap_or(0);
            crate::units::cu_small::game::ee_units_cu_small(
                crate::units::cu_small::EE_UNITS_CU_S_DO_SET_ANIMATION_FRAME,
                p(unit),
                null_mut(),
                start as i64,
            );
            0
        }
        crate::units::dop_file::EE_UNITS_DOP_WRITE_MODEL_ID => {
            let dop = dop_ref(unit);
            // SAFETY: a live graphic object handle (host contract, unverified: census-laundering.md)
            let media_id =
                unsafe { crate::units::rec::with_graphic(dop.mModel as u64, |g| g.mMediaIndex as i32) }.unwrap_or(0);
            let mut io =
                crate::units::player_save::EeUnitsPlayerSaveIo { i: i64::from(media_id), ..Default::default() };
            i64::from(crate::units::save_prim::game::ee_units_save_primitive(
                crate::units::player_save::SaveCtx(a as usize),
                crate::units::player_save::EE_UNITS_PLAYER_SAVE_WRITE_LONG,
                &mut io,
            ))
        }
        crate::units::dop_file::EE_UNITS_DOP_LOAD_MEDIA => {
            let dop = dop_ref(unit);
            (crate::host::game().ee_units_media_load)(dop.mModel as usize as u64, true);
            0
        }
        crate::units::dop_more::EE_UNITS_DOPX_UNLOAD_MODEL => {
            let dop = dop_ref(unit);
            (crate::host::game().ee_units_media_load)(dop.mModel as usize as u64, false);
            0
        }
        crate::units::dop_more::EE_UNITS_DOPX_MEDIA => (crate::host::game().ee_units_media_get)(b as u32) as u64 as i64,
        crate::units::dop_more::EE_UNITS_DOPX_LOAD_MEDIA => {
            i64::from((crate::host::game().ee_units_media_load)(a, true))
        }
        crate::units::dop_more::EE_UNITS_DOPX_UNLOAD_CLASS_MEDIA => {
            player_class_media(
                crate::units::rec::unit_player_handle(unit),
                cls_fields(unit).mUnitType as i32,
                crate::units::upgrade_media::EE_UNITS_UPGRADE_MEDIA_UNLOAD,
            );
            0
        }
        crate::units::dop_repair::EE_UNITS_DOP_MODEL_PARTS => {
            (crate::host::game().ee_units_gobj_vec_len)(unit_model(unit), 0) as i64
        }
        crate::units::dop_repair::EE_UNITS_DOP_TAGS_EXCEEDED => {
            let model = unit_stats_model(unit) as usize as u64;
            let (anim, wtp) =
                with_unit(unit, |u| (u.complex.mAnimation as usize, u.complex.mWeaponTagPoint)).unwrap_or((0, 0));
            let tags = (crate::host::game().ee_units_gobj_tag_points)(model, anim);
            let len = (crate::host::game().ee_units_tag_op)(0, tags, 0).1 as u32;
            i64::from(tags != 0 && len <= wtp)
        }
        crate::units::dop_load::EE_UNITS_DOP_MODEL_PARTS_OR_ZERO => {
            let m = unit_model(unit);
            if m != 0 {
                (crate::host::game().ee_units_gobj_vec_len)(m, 0) as i64
            } else {
                0
            }
        }
        crate::units::dop_more::EE_UNITS_DOPX_CLAMP_FRAME => {
            let dop = dop_mut(unit);
            let gm = (crate::host::game().ee_units_gobj_main_model)(a);
            let last = (crate::host::game().ee_units_gemod_frame_count)(gm).wrapping_sub(1);
            if dop.mFrame > last {
                dop.mFrame = last;
            }
            0
        }
        _ => return None,
    })
}

/// `EEFindLoadedGhost(id)`: the unit made for the ghost, when it is a complex unit (0: none).
pub(crate) fn find_loaded_ghost(id: u32) -> u64 {
    let u = (crate::host::game().ee_gamecpp_find_loaded_ghost_unit)(id) as u64;
    let kinds = &crate::units::kinds::EE_UNIT_OBJECT_KINDS;
    let ok = with_unit(u, |unit| {
        kinds[unit.rts.mObjectKind.mValue as u8 as usize] & crate::units::kinds::EE_OBJECT_KIND_COMPLEX_UNIT != 0
    })
    .unwrap_or(false);
    if ok {
        u
    } else {
        0
    }
}

/// The answer of `ee_units_dm_host`'s statement `op` (None: the C++ host answers it).
///
/// # Safety
/// As the host's: live objects.
pub(crate) unsafe fn dm(op: i32, a: u64, b: i64, c: i64) -> Option<i64> {
    use crate::units::dm_body::*;
    Some(match op {
        EE_UNITS_DM_RESTORABLE => {
            (crate::host::game().ee_gamecpp_state_doppelganger_push)(p(a));
            0
        }
        EE_UNITS_DM_TILE_ADD => {
            crate::units::rec::with_tile_mut(a, |t| t.add_doppelganger(b as usize));
            0
        }
        EE_UNITS_DM_TILE_REMOVE => {
            (crate::host::game().ee_gamecpp_tile_remove_image)(p(a), p(b as u64));
            0
        }
        // the doppelganger's minimap dot: added at unit b's tile (a wall's when c), removed at (b, c)
        EE_UNITS_DM_MINIMAP_ADD => {
            let u = b as u64;
            let (x, y) = with_unit(u, |unit| (unit.rts.mTileX, unit.rts.mTileY)).unwrap_or((0, 0));
            (crate::host::game().ee_gamecpp_minimap_doppelganger)(minimap(), p(a), x, y, c != 0, true);
            0
        }
        EE_UNITS_DM_MINIMAP_REMOVE | EE_UNITS_DM_MINIMAP_REMOVE_WALL => {
            let wall = op == EE_UNITS_DM_MINIMAP_REMOVE_WALL;
            (crate::host::game().ee_gamecpp_minimap_doppelganger)(minimap(), p(a), b as i32, c as i32, wall, false);
            0
        }
        // GetTechTreeNode() != NULL && its mData->mKind == 4 (a wonder)
        EE_UNITS_DM_IS_WONDER => i64::from(node_kind(a) == 4),
        EE_UNITS_DM_IS_SEEN_BY => i64::from(crate::combat::cg_query::ee_units_cgq_is_seen_by(a, b as u64, true)),
        crate::units::dm_dop::EE_UNITS_DM_DG_LOAD_MEDIA | crate::units::dm_dop::EE_UNITS_DM_DG_UNLOAD_MEDIA => {
            let ptr = crate::units::obj_fields::EeUnitsDopFields::of(a);
            let dop =
                // SAFETY: a live record of this type (host contract, unverified: census-laundering.md)
                unsafe { crate::world::view::Record::<crate::units::obj_fields::EeUnitsDopFields>::at_offset(ptr as usize, 0) }
                    .get();
            let model = unit_stats_model(dop.mUnit as u64) as usize as u64;
            (crate::host::game().ee_units_media_load)(model, op == crate::units::dm_dop::EE_UNITS_DM_DG_LOAD_MEDIA);
            0
        }
        _ => return None,
    })
}

/// `gWorld.mMap->mTerrainMesh->GetMeshZ(x, y)` of the floats in the low 32 bits of `x` and `y`, as bits
pub(crate) fn mesh_z_bits(x: i64, y: i64) -> i64 {
    i64::from(
        (crate::host::game().ee_units_map_mesh_z)(0, f32::from_bits(x as u32), f32::from_bits(y as u32)).to_bits(),
    )
}

/// `EEMap::IsEdgeTile(x, y)` of the world's map (the record's edge sums)
pub(crate) fn is_edge_tile(x: i32, y: i32) -> bool {
    let Some(m) = with_map(|m| m.rts) else {
        return false;
    };
    x.wrapping_add(y) == m.mL195608
        || y.wrapping_sub(x) == m.mL195610
        || x.wrapping_add(y) == m.mL19560C
        || x.wrapping_sub(y) == m.mL195610
}

thread_local! {
    /// The unit bodies' shared point and tile (EEUnitAI.cpp's sUhPoint and sUhXY until sim round 1): each set or
    /// cleared where the bodies' locals were declared.
    static UH_POINT: std::cell::Cell<[f32; 3]> = const { std::cell::Cell::new([0.0; 3]) };
    static UH_XY: std::cell::Cell<[i32; 2]> = const { std::cell::Cell::new([0; 2]) };
}

/// The answer of `ee_units_uh_host`'s map statements and of the ones that share their point and tile (None: the C++
/// host answers `op`).
///
/// # Safety
/// As the host's: the ids name units of the world, the objects are live, on the simulation thread.
pub(crate) fn uh_map(op: i32, a: u64, b: u64, c: i64, d: i64, f: &mut [f32; 4]) -> Option<i64> {
    use crate::units::goal_spec::resolve;
    use crate::units::uh_body::*;
    Some(match op {
        // `gWorld.GetMap()->GetHeight(GE3DPoint(f[0], f[1], 0))`
        EE_UNITS_UH_MAP_HEIGHT => {
            f[0] = (crate::host::game().ee_units_map_mesh_z)(0, f[0], f[1]);
            0
        }
        EE_UNITS_UH_CLOSEST_TILE => {
            let point = [f[0], f[1], 0.0];
            UH_POINT.set(point);
            let (tile, x, y) = (crate::host::game().ee_units_map_closest_tile)(0, point);
            UH_XY.set([x, y]);
            tile as i64
        }
        EE_UNITS_UH_X => UH_XY.get()[0] as i64,
        EE_UNITS_UH_Y => UH_XY.get()[1] as i64,
        // `ComplexOf(a)->GetNearestFootprintTile(` node b's unit `, &x, &y)`
        EE_UNITS_UH_NEAREST_FOOTPRINT => {
            let mut xy = [c as i32, d as i32];
            let [x, y] = &mut xy;
            let other = crate::world::map::tile_cursor::unit(b);
            crate::units::eu_body::game::ee_units_eu_nearest_footprint_tile(resolve(a as u32), other, x, y);
            UH_XY.set(xy);
            0
        }
        EE_UNITS_UH_NODE_CALAMITY_CLASS => {
            let cal = crate::tech::tree_objects::from_handle(b as i64)
                .and_then(|n| crate::tech::tree_objects::with_node_data(n, |d| d.fields.mCalamity))
                .unwrap_or(0);
            (crate::host::game().ee_units_g_calamity_class)(cal as u32) as usize as i64
        }
        EE_UNITS_UH_CLEAR_AIR_TRAFFIC => {
            let u = resolve(a as u32);
            let player = crate::units::rec::unit_player_handle(u);
            let idx =
                class_fields_opt(crate::units::rec::unit_class_handle(u)).map_or(0, |k| k.mAirTrafficType as usize - 1);
            if let Some(atc) = with_player(player, |pl| pl.objects.mAirTraffic[idx].as_ptr()) {
                crate::units::atc::host_clear_airport_queue(atc, p(u), 0);
            }
            0
        }
        EE_UNITS_UH_GROUND_POINT => {
            let input = [f[0], f[1], 0.0];
            let pt = (crate::host::game().ee_units_map_ground_point)(0, input);
            UH_GROUND.set(pt);
            0
        }
        EE_UNITS_UH_RESET_TRANSFORMATION => {
            UH_TRANSFORMATION.set(ee_base::math::types::GeTransformation::default());
            0
        }
        EE_UNITS_UH_FACE_PI => {
            UH_TRANSFORMATION.with(|t| {
                let mut m = t.get();
                m.set_orientation(ee_base::math::transform::RotationOrder::Ypr, std::f32::consts::PI, 0.0, 0.0);
                t.set(m);
            });
            0
        }
        EE_UNITS_UH_POSITION_AT_GROUND => {
            let pt = UH_GROUND.get();
            UH_TRANSFORMATION.with(|t| {
                let mut m = t.get();
                m.m[0][3] = pt[0];
                m.m[1][3] = pt[1];
                m.m[2][3] = pt[2];
                t.set(m);
            });
            0
        }
        EE_UNITS_UH_CREATE_AT => {
            let m = UH_TRANSFORMATION.get();
            crate::units::uck_dispatch::game::run_dispatch(
                crate::units::cls_dispatch::EE_UNITS_BODY_CREATE_UNIT_AT,
                (class_at(c as usize), 0),
                (0, std::ptr::addr_of!(m) as usize as i64, (d as i32 as i64) * 2),
                None,
            )
        }
        EE_UNITS_UH_UPGRADE_CREATION_SOUND => {
            let t = crate::world::WorldRead::begin();
            let w = crate::world::WorldView::global(&t).expect("live world");
            let pl = w.player(d as usize).expect("live player");
            let unit_type = class_fields_opt(class_at(c as usize)).map_or(0, |k| k.mUnitType as usize);
            let upg = crate::units::player_upgrades::at(pl.handle(), unit_type);
            crate::world::view::StatsView::of(&t, upg).map_or(0, |s| s.upgrade().links.mCreationSound.raw() as i64)
        }
        EE_UNITS_UH_PLAY_SOUND => {
            (crate::host::game().ee_units_snd_play_sample)(b as u64, 0.0, 0.0, 1.0, true, false);
            0
        }
        EE_UNITS_UH_RESET_POINT => {
            UH_POINT.set([0.0; 3]);
            0
        }
        // player b's event at (c, d), text a
        EE_UNITS_UH_PLAYER_EVENT => add_event(b, c as i32, d as i32, NO_SOURCE, 2, a as i32 as i32),
        // calamity class b's `CanCastAt(ComplexOf(a), the point, c's low and high words, true, unit d or NULL)`
        EE_UNITS_UH_CAN_CAST_AT => {
            let at = UH_POINT.get();
            let target = if d as u32 != 0xffff_ffff { resolve(d as u32) } else { 0 };
            i64::from((crate::host::game().ee_gamecpp_calamity_class_can_cast)(
                [b, resolve(a as u32), target],
                &at,
                [c as i32 as u32, (c >> 32) as i32 as u32],
                true,
            ))
        }
        _ => return None,
    })
}

/// The answer of `ee_units_ghost_host`'s statement `op` (None: the C++ host answers it).
pub(crate) fn ghost(op: i32, ghost: u64, a: u64, b: i64, c: i64) -> Option<i64> {
    use crate::world::unit_arrays::{mut_at, ref_at};
    let class_type_of = |cls: u64| class_fields_opt(cls).map_or(0, |k| k.mUnitType);
    // SAFETY: a live record (host contract, unverified: census-laundering.md)
    let g_ref = || unsafe { ref_at::<crate::units::obj_fields::EeUnitsGhostFields>(ghost as usize) };
    // SAFETY: a live, unaliased record (host contract, unverified: census-laundering.md)
    let g_mut = || unsafe { mut_at::<crate::units::obj_fields::EeUnitsGhostFields>(ghost as usize) };
    match op {
        // gDataPreLoading->PostLoadUnitClass(player a's id, b), PostUnloadUnitClass(the ghost's player's, its class's)
        crate::units::ghost_body::EE_UNITS_GHOST_LOCK_ENTER => Some(ghost_lock(true)),
        crate::units::ghost_body::EE_UNITS_GHOST_LOCATION_TO_TILE => {
            let g = g_mut();
            crate::units::uck_dispatch::game::run_dispatch(
                crate::units::cls_dispatch::EE_UNITS_BODY_LOCATION_TO_TILE,
                (g.mUnitClass as usize as u64, 0),
                (
                    a,
                    std::ptr::from_mut(&mut g.mTileX) as usize as i64,
                    std::ptr::from_mut(&mut g.mTileY) as usize as i64,
                ),
                None,
            );
            Some(0)
        }
        crate::units::ghost_make::EE_UNITS_GHOST_GATE_CLASS => {
            Some(class_of_kind(a, crate::units::kinds::EE_CLASS_KIND_GATE) as i64)
        }
        crate::units::ghost_more::EE_UNITS_GHOST_M_READ_ULONG => {
            let mut io = crate::units::player_save::EeUnitsPlayerSaveIo::default();
            let r = crate::units::save_prim::game::ee_units_save_primitive(
                crate::units::player_save::SaveCtx(a as usize),
                crate::units::player_save::EE_UNITS_PLAYER_SAVE_READ_ULONG,
                &mut io,
            );
            // SAFETY: a live, unaliased record (host contract, unverified: census-laundering.md)
            *unsafe { mut_at::<u32>(b as usize) } = io.i as u32;
            Some(i64::from(r))
        }
        crate::units::ghost_more::EE_UNITS_GHOST_M_WRITE_ULONG => {
            let mut io = crate::units::player_save::EeUnitsPlayerSaveIo { i: b as u32 as i64, ..Default::default() };
            let r = crate::units::save_prim::game::ee_units_save_primitive(
                crate::units::player_save::SaveCtx(a as usize),
                crate::units::player_save::EE_UNITS_PLAYER_SAVE_WRITE_ULONG,
                &mut io,
            );
            Some(i64::from(r))
        }
        crate::units::ghost_more::EE_UNITS_GHOST_M_SET_CLASS_MEDIA => {
            let g = g_ref();
            player_class_media(g.mPlayer as u64, b as i32, crate::units::upgrade_media::EE_UNITS_UPGRADE_MEDIA_LOAD);
            Some(0)
        }
        crate::units::ghost_more::EE_UNITS_GHOST_M_UNLOAD_CLASS_MEDIA => {
            let g = g_ref();
            let unit_type = class_type_of(g.mUnitClass as u64) as i32;
            player_class_media(g.mPlayer as u64, unit_type, crate::units::upgrade_media::EE_UNITS_UPGRADE_MEDIA_UNLOAD);
            Some(0)
        }
        crate::units::ghost_more::EE_UNITS_GHOST_M_WRITE_PLAYER_ID => {
            let g = g_ref();
            let mut io = crate::units::player_save::EeUnitsPlayerSaveIo {
                i: player_id_of(g.mPlayer as u64) as i64,
                ..Default::default()
            };
            let r = crate::units::save_prim::game::ee_units_save_primitive(
                crate::units::player_save::SaveCtx(a as usize),
                crate::units::player_save::EE_UNITS_PLAYER_SAVE_WRITE_ULONG,
                &mut io,
            );
            Some(i64::from(r))
        }
        crate::units::ghost_body::EE_UNITS_GHOST_LOCK_LEAVE => Some(ghost_lock(false)),
        // the unit a's Dereference()
        crate::units::ghost_body::EE_UNITS_GHOST_UNIT_DEREFERENCE => {
            crate::units::cu_fwd_view::release_unit_ref(a);
            Some(0)
        }
        // the tile node a's mUnit != NULL && gUnitSetManager.Contains(its class's type, the ghost's mUnitSet)
        crate::units::ghost_body::EE_UNITS_GHOST_NODE_IN_SET => {
            // SAFETY: a live record (host contract, unverified: census-laundering.md)
            let u = *unsafe { ref_at::<u64>(a as usize) };
            let set = g_ref().mUnitSet;
            let unit_type = with_unit_and_class(u, |_, _, cls| cls.map(|c| c.fields.mUnitType)).flatten();
            Some(i64::from(
                u != 0
                    && unit_type
                        .is_some_and(|ty| crate::app::unit_sets::ee_unit_sets_contains(set as u32 as usize, ty)),
            ))
        }
        crate::units::ghost_more::EE_UNITS_GHOST_M_POST_LOAD => {
            // SAFETY: the statement on the objects its body passed (unverified: census-laundering.md)
            unsafe { preload_post(0x404, a, b as i32) };
            Some(0)
        }
        crate::units::ghost_more::EE_UNITS_GHOST_M_POST_UNLOAD => {
            let g = g_ref();
            let class = class_type_of(g.mUnitClass as u64) as i32;
            // SAFETY: the statement on the objects its body passed (unverified: census-laundering.md)
            unsafe { preload_post(0x409, g.mPlayer as u64, class) };
            Some(0)
        }
        crate::units::ghost_make::EE_UNITS_GHOST_CLEAR_GHOSTS => {
            (crate::host::game().ee_gamecpp_world_clear_ghosts)(p(world_address()));
            Some(0)
        }
        crate::units::ghost_more::EE_UNITS_GHOST_M_FREE_CAMERA => Some(free_camera()),
        // the world's mesh: GetZ(b, c), GetMeshZ(b, c as floats) as bits; the map's raised corners and edge test
        // `EECanPlace(the ghost's player, its class's type, the point a, b, c, 0, 0)` (uu_adapt.rs)
        crate::units::ghost_body::EE_UNITS_GHOST_CAN_PLACE_AT => {
            let g = g_ref();
            let class = class_type_of(g.mUnitClass as u64) as i32;
            Some(i64::from(crate::units::uu_adapt::ee_units_uu_can_place_at(
                free_camera() != 0,
                g.mPlayer as u64,
                class,
                // SAFETY: a live record (host contract, unverified: census-laundering.md)
                *unsafe { ref_at::<[f32; 3]>(a as usize) },
                b as i32,
                c as i32,
                false,
                0,
            )))
        }
        crate::units::ghost_body::EE_UNITS_GHOST_TERRAIN_Z => Some(world_mesh_q(MAP_Q_Z_BITS, b, c)),
        crate::units::ghost_body::EE_UNITS_GHOST_MESH_Z => Some(mesh_z_bits(b, c)),
        crate::units::ghost_make::EE_UNITS_GHOST_RAISED_CORNERS => Some(i64::from({
            (crate::host::game().ee_gamecpp_map_raised_corners)(p(world_map()), b as i32 as u32, c as i32 as u32)
        })),
        crate::units::ghost_body::EE_UNITS_GHOST_IS_EDGE_TILE => Some(i64::from(is_edge_tile(b as i32, c as i32))),
        // gGhostUnitsChanged = b != 0 (its storage: ee_game gamecpp globals.rs)
        crate::units::ghost_body::EE_UNITS_GHOST_SET_CHANGED => {
            // SAFETY: a live, unaliased record (host contract, unverified: census-laundering.md)
            *unsafe { mut_at::<bool>((crate::host::game().g_ghost_units_changed)() as usize) } = b != 0;
            Some(0)
        }
        _ => None,
    }
}

/// The answer of `ee_units_ub_host`'s statement `op` (None: the C++ host answers it; EEFOFindNewTargetNearOldTarget.cpp):
/// the unit utilities' statements whose callee is Rust (units round 21), each the original statement.
///
/// # Safety
/// As the host's: the handles live objects of the statement's kinds.
pub(crate) unsafe fn ub(op: i32, a: u64, b: u64, c: i64, d: i64, _e: i64, f: &mut [f32; 4]) -> Option<i64> {
    use crate::units::uu_body::*;
    // SAFETY: the host's contract: each statement on live objects, as its C++ did
    unsafe {
        let player_of = |u: u64| crate::units::rec::unit_player_handle(u);
        let complex_of = |u: u64| crate::units::rec::complex_handle(u);
        let group = |player: u64, i: i64| {
            (*crate::units::player_objects::objects_of(player)).mGroups[i as usize].cast::<c_void>() as *mut _
        };
        let unit_call =
            |what: i32, u: u64, x: i64| crate::units::unit_calls::game::ee_units_unit_call(what, p(u), x, 0, 0, 0);
        let body =
            |what: i32, u: u64, x: i64, y: i64| crate::units::cu_body::game::ee_units_cu_body(what, p(u), x, y, 0);
        Some(match op {
            EE_UNITS_UB_DESELECT => {
                crate::units::group_host::selection_call(player_of(a), 7, (complex_of(a), 0), &[], (false, false));
                0
            }
            EE_UNITS_UB_START_COMMAND_OF => {
                let cmd = crate::ids::ActionHandle::opt_u64((*cx(complex_of(b))).mCommand);
                let kind = if cmd != 0 { (*pc::<crate::units::script::Action>(cmd)).kind as i32 as i64 } else { 0 };
                body(crate::units::cu_body::EE_UNITS_CU_DO_START_ACTION, a, kind, 0);
                0
            }
            EE_UNITS_UB_DAMAGE_PARAM2 => {
                let fx = (*at::<crate::world::unit_class_fields::EeUnitsUnitClassLinks>(
                    a,
                    std::mem::offset_of!(crate::world::UnitClass, links),
                ))
                .mDamageEffect
                .raw() as u64;
                let fields = &*crate::world::game_hooks::graphic_effect_fields(fx);
                i64::from(fields.mParam2.to_bits())
            }
            EE_UNITS_UB_CREATE_DAMAGE_EFFECT => {
                let fx = (*at::<crate::world::unit_class_fields::EeUnitsUnitClassLinks>(
                    crate::units::rec::unit_class_handle(a),
                    std::mem::offset_of!(crate::world::UnitClass, links),
                ))
                .mDamageEffect
                .raw() as u64;
                create_unit_effect(a, fx, 0, false);
                0
            }
            EE_UNITS_UB_ENERGY_WALL => {
                let id = if c != 0 {
                    crate::game_ids::EEGraphicEffectID::kGraphicEffectSpaceGateEnergyWall
                } else {
                    crate::game_ids::EEGraphicEffectID::kGraphicEffectSpaceWallEnergyWall
                } as u32;
                let out = std::ptr::addr_of_mut!((*cx(a)).mFireEffect) as u64;
                create_unit_effect(a, graphic_effect(id), out, false);
                0
            }
            EE_UNITS_UB_TILE_VISIBILITY => i64::from(tile_visibility(crate::units::rec::unit_tile_handle(a), b)),
            EE_UNITS_UB_PAY_CLASS => {
                let tech_id = (*at::<crate::world::unit_class_fields::EeUnitsUnitClassFields>(
                    b,
                    std::mem::offset_of!(crate::world::UnitClass, fields),
                ))
                .mTechnology as i64;
                let node = tech_node_ptr(a, tech_id);
                crate::units::player_kind::ee_units_player_pay(p(a), p(node), 0x20, 1.0);
                0
            }
            EE_UNITS_UB_ADD_PENDING_UNITS => {
                let lists = (*crate::units::player_objects::objects_of(a)).mGroupLists.as_ptr();
                (crate::host::game().ee_rts_eeplayer_add_pending_units)(p(a), &mut *lists, false, true);
                0
            }
            EE_UNITS_UB_TECH_CLASS => crate::tech::tree_objects::from_handle(a as i64)
                .map_or(0, |n| crate::tech::tree_objects::unit_class(n, c as u32 as usize) as i64),
            EE_UNITS_UB_SET_GATHER_GOAL => {
                let goal = goal_calls::ee_units_goal_new_io(
                    K::kGoalGather as u8,
                    false,
                    rg::EE_UNITS_GOAL_NEW_GATHER,
                    b,
                    0,
                    None,
                );
                crate::units::goals::ee_units_unit_set_goal(a, goal as usize as u64, false, 0);
                0
            }
            EE_UNITS_UB_SET_REPAIR_GOAL => {
                let goal =
                    goal_calls::ee_units_goal_new_io(4, false, rg::EE_UNITS_GOAL_NEW_BUILD, player_of(b), b, None);
                crate::units::goals::ee_units_unit_set_goal(a, goal as usize as u64, false, 0);
                0
            }
            EE_UNITS_UB_GOAL_REPLACE_UNIT => {
                goal_calls::ee_units_goal_call3(rg::EE_UNITS_GOAL_REPLACE_UNIT, a, (b, c as u64), [0, 0, 0]);
                0
            }
            EE_UNITS_UB_LAST_LINKED_CARRIER => {
                let cls = class_of_kind(a, crate::units::kinds::EE_CLASS_KIND_GATE);
                let gate = last_linked(cls, b);
                crate::units::rec::with_units(|units| {
                    units.get_by_handle(gate).map_or(0, |u| units.handle_of_opt(u.complex.mPreviousPart))
                }) as i64
            }
            EE_UNITS_UB_DISTANCE_SQUARED_TO => {
                let ma = unit_transform(a);
                let mb = unit_transform(b);
                i64::from(crate::units::u12a_small::game::cu_distance_squared(&ma, &mb).to_bits())
            }
            EE_UNITS_UB_GOAL_LOCATION => {
                let mut pt = [f[0], f[1], f[2]];
                goal_calls::ee_units_goal_point(rg::EE_UNITS_GOAL_LOCATION, pc(a), 0, &mut pt, true);
                f[..3].copy_from_slice(&pt);
                0
            }
            EE_UNITS_UB_CALAMITY_RANGE => {
                let cal = (crate::host::game().ee_units_g_calamity_class)(
                    crate::units::rec::with_node_data(a, |d| d.fields.mCalamity).unwrap_or(0) as u32,
                );
                crate::units::rec::with_calamity_class(cal as usize as u64, |c| c.mRange as i64).unwrap_or(0)
            }
            EE_UNITS_UB_POSITION => {
                let pos = unit_position(a);
                f[..3].copy_from_slice(&pos);
                0
            }
            EE_UNITS_UB_DIRECTION_SET => {
                UB_DIRECTION.with(|d| d.set(ee_base::math::types::GeVector::new(f[0], f[1], f[2])));
                0
            }
            EE_UNITS_UB_DIRECTION_NORMALIZE => {
                UB_DIRECTION.with(|d| {
                    let mut v = d.get();
                    v.normalize();
                    d.set(v);
                });
                0
            }
            EE_UNITS_UB_DIRECTION_SCALE => {
                let s = f[0];
                let v = UB_DIRECTION.with(|d| d.get());
                f[0] = v.x * s;
                f[1] = v.y * s;
                f[2] = v.z * s;
                0
            }
            EE_UNITS_UB_TRANSFORMATION_POSITION => {
                let m = *pc::<[[f32; 4]; 4]>(a);
                f[0] = m[0][3];
                f[1] = m[1][3];
                f[2] = m[2][3];
                0
            }
            EE_UNITS_UB_TRANSFORMATION_MATRIX => {
                *pm::<[[f32; 4]; 4]>(c as u64) = *pc::<[[f32; 4]; 4]>(a);
                0
            }
            EE_UNITS_UB_LOCATION_MATRIX => {
                *pm::<[[f32; 4]; 4]>(c as u64) = unit_transform(a);
                0
            }
            EE_UNITS_UB_SET_LOCATION => {
                set_unit_transform(a, *pc::<[[f32; 4]; 4]>(b));
                0
            }
            EE_UNITS_UB_NEXT_WAYPOINT_POINT => {
                let mut pt = UB_POINT.with(|p| p.get());
                if let Some((point, _)) = (*waypoints(a)).path_start() {
                    pt = point;
                }
                UB_POINT.with(|p| p.set(pt));
                0
            }
            EE_UNITS_UB_HEIGHT_AT => {
                let pt = UB_POINT.with(|p| p.get());
                i64::from(
                    crate::units::ucn_noted::ee_units_ucn_height_at(
                        crate::units::rec::unit_class_handle(a),
                        a,
                        pt[0],
                        pt[1],
                        pt[2],
                    )
                    .to_bits(),
                )
            }
            EE_UNITS_UB_UPGRADE_BASE_HIT_POINTS => {
                let cls = crate::world::unit_class::class_id_to_handle(
                    (*at::<crate::world::stats_fields::EeUnitsUnitClassUpgradeLinks>(
                        a,
                        std::mem::offset_of!(crate::world::UnitClassUpgrade, links),
                    ))
                    .mUnitClass,
                );
                (*at::<crate::world::unit_class_fields::EeUnitsUnitClassFields>(
                    cls,
                    std::mem::offset_of!(crate::world::UnitClass, fields),
                ))
                .mHitPoints as i64
            }
            EE_UNITS_UB_UNLOAD_CARGO_AT => {
                const OFF_MAP: [[f32; 4]; 4] =
                    [[1.0, 0.0, 0.0, -10000.0], [0.0, 1.0, 0.0, -10000.0], [0.0, 0.0, 1.0, 0.0], [0.0, 0.0, 0.0, 1.0]];
                body(
                    crate::units::cu_cargo::EE_UNITS_CU_DO_UNLOAD_CARGO_AT,
                    a,
                    c as u32 as i64,
                    &OFF_MAP as *const _ as usize as i64,
                )
            }
            EE_UNITS_UB_TAKE_GARRISON => {
                let delta = (*cx(b)).mGarrisonCount - (*crate::units::rec::class(a)).mInitialGarrisonCount;
                body(
                    crate::units::cu_cargo::EE_UNITS_CU_DO_ADD_GARRISON,
                    a,
                    delta as i64,
                    (*cx(b)).mGarrisonPopulation as i64,
                );
                0
            }
            EE_UNITS_UB_TABLE_MODEL => (*at::<crate::world::unit_class_fields::EeUnitsUnitClassLinks>(
                class_at(c as usize),
                std::mem::offset_of!(crate::world::UnitClass, links),
            ))
            .mModel
            .raw() as i64,
            EE_UNITS_UB_FIND_DROP_LOCATION => {
                crate::combat::cg_query::ee_units_cgq_find_drop_location(a, b, &mut *pm::<[f32; 3]>(c as u64)) as i64
            }
            // gCivPowersManager.HasPower(player a or unit a's player, c)
            EE_UNITS_UB_HAS_POWER => {
                i64::from((crate::host::game().ee_screens_civm_has_power)(a as usize, c as u32 as i32))
            }
            EE_UNITS_UB_UNIT_HAS_POWER => has_power(a, c as u32 as i32),
            EE_UNITS_UB_MAKE_POWER_UPGRADE => i64::from(crate::tech::civ::ee_tech_civ_power_upgrade(
                crate::tech::civ::ee_tech_civ_power_level(c as u32 as u32),
            )),
            EE_UNITS_UB_KILL => {
                unit_call(crate::units::unit_calls::EE_UNITS_VC_KILL, a, c & 7);
                0
            }
            EE_UNITS_UB_COPY_FROM => {
                unit_call(crate::units::unit_calls::EE_UNITS_VC_COPY_FROM, a, b as i64);
                0
            }
            // the players' statistics (mSavedGroups' Reset and Lower, amount 1)
            EE_UNITS_UB_STATS_RESET => {
                crate::units::player_stats::player_record(a, 1, c as i32 as i64, 1);
                0
            }
            EE_UNITS_UB_UNIT_STATS_RESET => {
                crate::units::player_stats::player_record(player_of(a), 1, c as i32 as i64, 1);
                0
            }
            EE_UNITS_UB_UNIT_STATS_LOWER => {
                crate::units::player_stats::player_record(player_of(a), 2, c as i32 as i64, 1);
                0
            }
            EE_UNITS_UB_ADD_DEAD_STATISTIC => crate::units::player_rest::game::ee_units_dead_unit_statistic(a) as i64,
            // the hot-key groups (group_host.rs; an EEGroup is its record)
            EE_UNITS_UB_GROUP_AT => group(a, c) as usize as i64,
            EE_UNITS_UB_GROUP_NUM_UNITS => crate::units::group_host::ee_units_group_len(pm(a)) as i64,
            EE_UNITS_UB_GROUP_UNIT => {
                crate::units::group_host::ee_units_group_unit(pm(a), c as u32 as i32) as usize as i64
            }
            EE_UNITS_UB_GROUP_ADD => {
                crate::units::group_host::ee_units_group_do(pm(a), 0, p(b));
                0
            }
            EE_UNITS_UB_GROUP_CONTAINS => {
                i64::from(crate::units::group_host::ee_units_group_contains(group(player_of(a), c), p(complex_of(a))))
            }
            EE_UNITS_UB_GROUP_REMOVE => {
                crate::units::group_host::ee_units_group_do(group(player_of(a), c), 1, p(complex_of(a)));
                0
            }
            EE_UNITS_UB_DROP_UNSUITED_GOALS => {
                crate::units::goals::ee_units_unit_drop_unsuited_goals(a, 0);
                0
            }
            EE_UNITS_UB_NEXT_PART => crate::units::rec::unit_handle((*cx(a)).mNextPart) as i64,
            EE_UNITS_UB_TECH_NUM_CLASSES => {
                crate::units::rec::with_node_data(a, |d| d.class_count() as i64).unwrap_or(0)
            }
            EE_UNITS_UB_PART_LEFT_OUT => i64::from(
                crate::units::uck_dispatch::game::ee_units_uck_dispatch(
                    crate::units::cls_dispatch::EE_UNITS_BODY_IS_PART_LEFT_OUT,
                    p(a),
                    p(b),
                    0,
                    0,
                    0,
                    null_mut(),
                ) != 0,
            ),
            EE_UNITS_UB_IS_LAND_BUILDING => {
                crate::units::cu_fwd_view::class_test(crate::units::cls_dispatch::EE_UNITS_BODY_IS_LAND_BUILDING, a)
            }
            EE_UNITS_UB_IS_FOUNDATION => crate::units::cu_fwd_view::is_foundation(a),
            EE_UNITS_UB_TARGET_IGNORED => i64::from(
                crate::units::cu_small::game::ee_units_cu_small(
                    crate::units::cu_small::EE_UNITS_CU_S_DO_IS_TARGET_IGNORED,
                    p(a),
                    p(b),
                    i64::from(c != 0),
                ) != 0,
            ),
            EE_UNITS_UB_OTHER_CONTINENT => {
                i64::from(body(crate::units::cu_world::EE_UNITS_CU_DO_IS_ON_OTHER_CONTINENT_THAN, a, b as i64, 0) != 0)
            }
            EE_UNITS_UB_LOAD_CARGO => {
                crate::units::cu_body::game::ee_units_cu_body(
                    crate::units::cu_cargo::EE_UNITS_CU_DO_LOAD_CARGO,
                    p(a),
                    b as i64,
                    0,
                    i64::from(c != 0),
                );
                0
            }
            EE_UNITS_UB_SET_ANIMATION_OF => {
                let animation = (*cx(complex_of(b))).mAnimation as i32 as i64;
                body(crate::units::cu_body::EE_UNITS_CU_DO_SET_ANIMATION, a, animation, -1);
                0
            }
            EE_UNITS_UB_SHUTDOWN => i64::from(ee_base::util::system::ee_util_shutdown_in_progress()),
            EE_UNITS_UB_MARK_AREA_EFFECTS => {
                (crate::host::game().ee_screens_ael_mark_dirty)(std::ptr::addr_of_mut!((*cx(a)).mAreaEffects).cast());
                0
            }
            EE_UNITS_UB_NUM_PENDING => crate::units::player_lists::ee_units_lists_len(
                &*(*crate::units::player_objects::objects_of(a)).mLists.as_ptr(),
                crate::units::player_lists::EE_UNITS_LISTS_PENDING,
            ) as u32 as i64,
            EE_UNITS_UB_PENDING_UNIT => {
                (crate::host::game().ee_rts_player_pending_unit)(p(a), c as u32) as usize as i64
            }
            EE_UNITS_UB_QUEUE_SWAP => {
                (crate::host::game().ee_physics_queue_unit_swap)(p(physics()), p(a), p(b));
                0
            }
            EE_UNITS_UB_WAYPOINT_COUNT => (*waypoints(a)).len() as i32 as i64,
            // the goals' casts and reads (goal_obj.rs, goal_calls.rs)
            EE_UNITS_UB_CALAMITY_GOAL => goal_cast(state(a), K::kGoalCastCalamity) as i64,
            EE_UNITS_UB_GATHER_GOAL => goal_cast(a, K::kGoalGather) as i64,
            EE_UNITS_UB_LOAD_ATTACK_GOAL => {
                goal_cast((*cx(a)).mActiveGoal.map_or(0, crate::ids::GoalId::to_raw), K::kGoalAttackUnit) as i64
            }
            EE_UNITS_UB_GATHER_RESOURCE => goal_call(rg::EE_UNITS_GOAL_GATHER_FIELDS, a, 0, 0),
            EE_UNITS_UB_ATTACK_TARGET => complex_of(crate::combat::goal_attack::ee_combat_attack_of(a).target) as i64,
            EE_UNITS_UB_CALAMITY_TYPE => {
                goal_calls::ee_units_goal_calamity_type(rg::EE_UNITS_GOAL_CALAMITY_FIELDS, a, None, None, None) as i64
            }
            // the stats' and the unit's floats (as bits), the containers' counts
            EE_UNITS_UB_RANGE => i64::from((*crate::units::rec::stats(a)).mRange.to_bits()),
            EE_UNITS_UB_ATTACK => i64::from((*crate::units::rec::stats(a)).mAttack.to_bits()),
            // GetLineOfSight(): mStats->mLineOfSight + mSight
            EE_UNITS_UB_LINE_OF_SIGHT => {
                i64::from(((*crate::units::rec::stats(a)).mLineOfSight + (*cx(a)).mSight).to_bits())
            }
            EE_UNITS_UB_UPGRADE_MAX_HIT_POINTS => {
                (*at::<crate::world::stats_fields::EeUnitsUnitClassUpgradeFields>(
                    a,
                    std::mem::offset_of!(crate::world::UnitClassUpgrade, fields),
                ))
                .mMaxHitPoints as i64
            }
            EE_UNITS_UB_BUILD_QUEUE_SIZE => (*cx(a)).mBuildQueue.len() as u32 as i64,
            EE_UNITS_UB_NUM_CARGO => (*cx(a)).mCargo.len() as u32 as i64,
            // an EECivilization is its record: the bought upgrades
            EE_UNITS_UB_PURCHASED_COUNT => {
                (*pc::<crate::units::player_civ::EeGameCivFields>(a)).mPurchasedUpgrades.mCount as i64
            }
            EE_UNITS_UB_PURCHASED_AT => {
                let list = &(*pc::<crate::units::player_civ::EeGameCivFields>(a)).mPurchasedUpgrades;
                i64::from(list.as_slice()[c as usize])
            }
            // gWorld.mMap->GetTile(c, d) != NULL
            EE_UNITS_UB_TILE_EXISTS => {
                let t = crate::world::WorldRead::begin();
                let w = crate::world::WorldView::global(&t);
                i64::from(w.and_then(|w| w.map()).and_then(|m| m.tile(c, d)).is_some())
            }
            EE_UNITS_UB_FLUSH_PLACEMENTS => {
                (crate::host::game().ee_rts_world_flush_queued_placements)();
                0
            }
            // gPhysics->mRandom.Generate() as bits
            EE_UNITS_UB_RANDOM_GENERATE => i64::from(crate::units::uc_view::physics_generate().to_bits()),
            EE_UNITS_UB_HAS_DAMAGE_EFFECT => i64::from(
                !(*at::<crate::world::unit_class_fields::EeUnitsUnitClassLinks>(
                    a,
                    std::mem::offset_of!(crate::world::UnitClass, links),
                ))
                .mDamageEffect
                .is_null(),
            ),
            EE_UNITS_UB_SET_CLASS_MEDIA => {
                player_class_media(
                    a,
                    (*crate::units::rec::class(b)).mUnitType as i32,
                    crate::units::upgrade_media::EE_UNITS_UPGRADE_MEDIA_LOAD,
                );
                0
            }
            EE_UNITS_UB_UNLOAD_CLASS_MEDIA => {
                player_class_media(
                    a,
                    (*crate::units::rec::class(b)).mUnitType as i32,
                    crate::units::upgrade_media::EE_UNITS_UPGRADE_MEDIA_UNLOAD,
                );
                0
            }
            _ => return None,
        })
    }
}

/// The answer of `ee_units_sr_host`'s statement `op` (None: the C++ host answers it; the target searches'
/// EEFOFindNewTargetNearOldTarget.cpp): the statements whose callee is Rust (units round 21), each the original's.
///
/// # Safety
/// As the host's: `unit` the searching complex unit, `a` the statement's object, `f` its floats.
pub(crate) unsafe fn sr(op: i32, unit: u64, a: u64, c: i64, f: &mut [f32; 4]) -> Option<i64> {
    use crate::units::uu_search::*;
    let complex_of = |u: u64| crate::units::rec::complex_handle(u);
    Some(match op {
        // `gWorld.mMap->mUnitRegions`
        EE_UNITS_SR_UNIT_REGIONS => {
            let t = crate::world::WorldRead::begin();
            crate::world::WorldView::global(&t).and_then(|w| w.map()).map_or(0, |m| m.unit_regions() as usize as i64)
        }
        EE_UNITS_SR_ATTACKED_BY => i64::from(
            crate::combat::cg_query::cgq_world(
                crate::combat::world::EE_COMBAT_WORLD_ATTACKED_BY,
                unit,
                a,
                0,
                None,
                None,
            ) != 0,
        ),
        EE_UNITS_SR_IS_FOUNDATION => crate::units::cu_fwd_view::is_foundation(a),
        EE_UNITS_SR_SEEN => i64::from(crate::combat::cg_query::ee_units_cgq_is_seen_by(
            a,
            crate::units::rec::unit_player_handle(unit),
            true,
        )),
        EE_UNITS_SR_OTHER_CONTINENT => i64::from(
            crate::units::cu_body::game::ee_units_cu_body(
                crate::units::cu_world::EE_UNITS_CU_DO_IS_ON_OTHER_CONTINENT_THAN,
                p(unit),
                a as i64,
                0,
                0,
            ) != 0,
        ),
        EE_UNITS_SR_PART_LEFT_OUT => i64::from(
            crate::units::uck_dispatch::game::run_dispatch(
                crate::units::cls_dispatch::EE_UNITS_BODY_IS_PART_LEFT_OUT,
                (crate::units::rec::unit_class_handle(a), c as u64),
                (0, 0, 0),
                None,
            ) != 0,
        ),
        EE_UNITS_SR_IS_IGNORED => i64::from(
            crate::units::cu_small::game::ee_units_cu_small(
                crate::units::cu_small::EE_UNITS_CU_S_DO_IS_TARGET_IGNORED,
                p(unit),
                p(a),
                i64::from(c != 0),
            ) != 0,
        ),
        // the goals: GetGoal(), the attack and gather casts, their target and resource
        EE_UNITS_SR_GOAL => state(a) as i64,
        EE_UNITS_SR_ATTACK_CAST => goal_cast(a, K::kGoalAttackUnit) as i64,
        EE_UNITS_SR_ATTACK_TARGET_COMPLEX => {
            complex_of(crate::combat::goal_attack::ee_combat_attack_of(a).target) as i64
        }
        EE_UNITS_SR_GATHER_CAST => goal_cast(a, K::kGoalGather) as i64,
        EE_UNITS_SR_GATHER_RESOURCE => goal_call(rg::EE_UNITS_GOAL_GATHER_FIELDS, a, 0, 0),
        // a tech tree node's (a technology's) mData->mKind
        EE_UNITS_SR_NODE_KIND | EE_UNITS_SR_TECHNOLOGY_KIND => {
            crate::units::rec::with_node_data(a, |d| d.fields.mKind as i64).unwrap_or(0)
        }
        // EERetargetAttack(this, goal a, unit c) (uu_body.rs)
        EE_UNITS_SR_RETARGET => {
            crate::units::uu_body::game::ee_units_ub_body(
                crate::units::uu_body::EE_UNITS_UB_DO_RETARGET_ATTACK,
                unit,
                a,
                c,
                0,
                0,
            );
            0
        }
        // the floats: EECombatHitDistanceSquared(this, a, f0, f1), mStats' attack, top speed, range
        EE_UNITS_SR_HIT_DISTANCE => {
            f[0] = crate::combat::cg_query::cgq_hit_distance_squared(unit, a, f[0], f[1]);
            0
        }
        EE_UNITS_SR_ATTACK => {
            f[0] = crate::units::rec::with_unit_stats(unit, |s| s.mAttack).unwrap_or(0.0);
            0
        }
        EE_UNITS_SR_MAX_VELOCITY => {
            f[0] = crate::units::rec::with_unit_stats(unit, |s| s.mMaxVelocity).unwrap_or(0.0);
            0
        }
        EE_UNITS_SR_RANGE => {
            f[0] = crate::units::rec::with_unit_stats(unit, |s| s.mRange).unwrap_or(0.0);
            0
        }
        EE_UNITS_SR_PROTECTED => i64::from(is_protected(a)),
        EE_UNITS_SR_CAN_ATTACK_CLASS => i64::from(can_attack_class(unit, a)),
        EE_UNITS_SR_LIST_NEXT => {
            let node = with_unit(a, |u| crate::ids::TileNodeHandle::opt_u64(u.rts.mTileNode)).unwrap_or(0);
            // SAFETY: a live tile node (host contract, unverified: census-laundering.md)
            unsafe { crate::units::rec::tile_node_links(node) }.0 as i64
        }
        EE_UNITS_SR_LIST_PREV => {
            let node = with_unit(a, |u| crate::ids::TileNodeHandle::opt_u64(u.rts.mTileNode)).unwrap_or(0);
            // SAFETY: a live tile node (host contract, unverified: census-laundering.md)
            unsafe { crate::units::rec::tile_node_links(node) }.1 as i64
        }
        EE_UNITS_SR_DUMMY_HEAD => i64::from(is_dummy_head(a)),
        EE_UNITS_SR_ATTACK_FACTOR => {
            f[0] = crate::combat::captured::ee_combat_attack_factor_of(
                crate::units::rec::with_unit_class(unit, |_, cls| cls.fields.mAmmoType).unwrap_or(0),
                crate::units::rec::unit_class_handle(a),
                player_id_of(crate::units::rec::unit_player_handle(unit)),
                player_id_of(crate::units::rec::unit_player_handle(a)),
            );
            0
        }
        EE_UNITS_SR_LINE_OF_SIGHT => {
            let base = crate::units::rec::with_unit_stats(unit, |s| s.mLineOfSight).unwrap_or(0.0);
            let bonus = with_unit(unit, |u| u.complex.mSight).unwrap_or(0.0);
            f[0] = base + bonus;
            0
        }
        EE_UNITS_SR_POSITION_X => {
            f[0] = unit_location(unit)[0];
            0
        }
        EE_UNITS_SR_POSITION_Y => {
            f[0] = unit_location(unit)[1];
            0
        }
        _ => return None,
    })
}

/// The answer of `ee_units_uu_host_world`'s question `which` (None: the C++ switch answers it;
/// EEFOFindNewTargetNearOldTarget.cpp): the ones whose callee is Rust (units round 21), each the original statement.
///
/// # Safety
/// As the host's: the handles live objects of the question's kinds.
pub(crate) fn uu_world(which: i32, a: u64, b: u64, c: u64, x: i32, y: i32, f: f32) -> Option<u64> {
    let body = |what: i32, u: u64, p1: i64, p2: i64, p3: i64| {
        crate::units::cu_body::game::ee_units_cu_body(what, p(u), p1, p2, p3);
        0
    };
    Some(match which {
        8 => {
            let t = crate::world::WorldRead::begin();
            if let Some(regions) = crate::world::WorldView::global(&t).and_then(|w| w.map()).map(|m| m.unit_regions()) {
                crate::units::uc_anim::game::with_table(regions as usize as u64, |r| {
                    r.footprint(x, y, c as i32, a, b != 0);
                });
            }
            0
        }
        // CanTake is pure and its return value is discarded
        11 => 0,
        13 => {
            let mut handle = 0u32;
            create_unit_effect(
                a,
                graphic_effect(crate::game_ids::EEGraphicEffectID::kGraphicEffectDisbandUnitEmitter as u32),
                std::ptr::addr_of_mut!(handle) as u64,
                true,
            );
            0
        }
        18 => u64::from(crate::units::ucn_noted::ee_units_ucn_has_gather_point(
            class_of_kind(crate::units::rec::unit_class_handle(a), crate::units::kinds::EE_CLASS_KIND_BASIC_CITIZEN),
            a,
            b,
        )),
        26 => {
            let removed = crate::units::rec::with_tile_mut(a, |t| t.remove_unit_raw(b)).unwrap_or(false);
            if removed && b != 0 {
                crate::units::unit_calls::shims::dereference(b as usize);
            }
            0
        }
        27 => u64::from(
            class_of_kind(crate::units::rec::unit_class_handle(a), crate::units::kinds::EE_CLASS_KIND_AMBIENT) != 0,
        ),
        34 => {
            crate::units::cu_life::game::ee_units_cu_step_aside(
                a,
                (b, c),
                (x as i32 as i64, y as i32 as i64),
                f != 0.0,
            );
            0
        }
        36 => (crate::host::game().ee_rts_world_unit)(x as u32) as usize as u64,
        42 => {
            let c1 = crate::units::rec::with_class_ref(class_at(x as usize), |cls| cls.fields);
            let c2 = crate::units::rec::with_unit_class(a, |_, cls| cls.fields);
            match (c1, c2) {
                (Some(f1), Some(f2)) => u64::from(crate::units::cls_answers::ee_units_cls_can_enter(&f1, &f2) != 0),
                _ => 0,
            }
        }
        43 => {
            let pid = player_id_of(b) as i32 as i64;
            crate::units::uck_dispatch::game::run_dispatch(
                crate::units::cls_dispatch::EE_UNITS_BODY_CREATE_UNIT,
                (a, 0),
                (0, (x as u32 as i64) | ((y as u32 as u64 as i64) << 32), pid * 2 + i64::from(f != 0.0)),
                None,
            ) as u64
        }
        46 => u64::from(tile_visibility(crate::units::rec::unit_tile_handle(a), b)),
        48 => {
            let tech_id = crate::units::rec::with_class_ref(a, |cls| cls.fields.mTechnology as i64).unwrap_or(0);
            let node = tech_node_ptr(b, tech_id);
            crate::units::player_kind::ee_units_player_pay(p(b), p(node), 0x20, 1.0);
            0
        }
        // gWorld.GetMap()'s raised corners of the tile (x, y)
        44 => (crate::host::game().ee_gamecpp_map_raised_corners)(p(world_map()), x as u32, y as u32) as i64 as u64,
        // player a's CanProduce(class b's technology, 0x20, 1, true, 3, NULL)
        4 => {
            let tech = crate::units::rec::with_class_ref(b, |cls| cls.fields.mTechnology).unwrap_or(0);
            u64::from(crate::units::player_kind::ee_units_player_can_produce(p(a), tech, 0x20, 1, true, 3, null_mut()))
        }
        // a's player's mSavedGroups.Reset(x, y)
        15 => {
            crate::units::player_stats::player_record(crate::units::rec::unit_player_handle(a), 1, x as i64, y as i64);
            0
        }
        // StartAction(kActionIdle), the class's ActionChanged(a)
        23 => body(
            crate::units::cu_body::EE_UNITS_CU_DO_START_ACTION,
            a,
            crate::unit_ids::EEUnitActionID::kActionIdle as i32 as i64,
            0,
            0,
        ),
        24 => {
            crate::units::uck_kinds::game::ee_units_uck_call(
                crate::units::uck_kinds::EE_UNITS_UCK_DO_ACTION_CHANGED,
                p(crate::units::rec::unit_class_handle(a)),
                p(a),
                0,
                0,
                0,
                0.0,
            );
            0
        }
        // Kill(), the player's KillUnit(a, false)
        32 => {
            crate::units::unit_calls::game::ee_units_unit_call(
                crate::units::unit_calls::EE_UNITS_VC_KILL,
                p(a),
                0,
                0,
                0,
                0,
            );
            0
        }
        33 => {
            (crate::host::game().ee_rts_player_kill_unit)(p(crate::units::rec::unit_player_handle(a)), p(a), false);
            0
        }
        // SetHitPoints(x), SetBuilt(1, 0, 1)
        45 => {
            crate::units::eu_body::game::ee_units_eu_body(
                crate::units::eu_body::EE_UNITS_EU_DO_SET_HIT_POINTS,
                p(a),
                x as i32 as i64,
                0,
                0,
            );
            0
        }
        52 => body(crate::units::cu_body::EE_UNITS_CU_DO_SET_BUILT, a, 1, 0, 1),
        // the player's construction sites: a added once
        50 => {
            use crate::units::player_lists::{player_op, ListOp, EE_UNITS_LISTS_SITES};
            let player = crate::units::rec::unit_player_handle(a);
            if player_op(player, EE_UNITS_LISTS_SITES, ListOp::Has(a)) == 0 {
                player_op(player, EE_UNITS_LISTS_SITES, ListOp::Add(a));
            }
            0
        }
        // EECreateSpaceWallEnergyWall(a) (uu_body.rs)
        54 => {
            crate::units::uu_body::game::ee_units_ub_body(
                crate::units::uu_body::EE_UNITS_UB_DO_SPACE_ENERGY_WALL,
                a,
                0,
                0,
                0,
                0,
            );
            0
        }
        // case 14: deposit (a container, b carrier, c near, x amount, y carried, f bonus)
        14 => {
            crate::units::uu_note::ee_units_uu_note_event(x, c as i32 as i32, 3);
            let player = crate::units::rec::unit_player_handle(a);
            let res_type = with_unit(b, |u| u.unit.mResourceType).unwrap_or(0);
            crate::units::player_kind::ee_units_player_add_resource(p(player), res_type as i32, x as i32);
            if crate::ai::personality::ee_ai_trace_on() {
                let is_comp = player != 0 && crate::units::player_kind::is_computer(player);
                if is_comp {
                    let pid = player_id_of(player);
                    if crate::ai::personality::experiment(u64::from(pid), "deposits") {
                        let b_id = with_unit(b, |u| u.rts.mUnitID).unwrap_or(0);
                        let b_cls = crate::units::rec::with_unit_class(b, |_, cls| cls.fields.mUnitType).unwrap_or(0);
                        let a_id = with_unit(a, |u| u.rts.mUnitID).unwrap_or(0);
                        let msg = format!(
                            "unit={} cls={} res={} carried={} amount={} bonus={:.3} store={} t={}",
                            b_id,
                            b_cls,
                            res_type,
                            y,
                            x,
                            f64::from(f),
                            a_id,
                            crate::units::cu_view::game_time(),
                        );
                        crate::ai::trace_line::trace_out(
                            crate::ai::CpHandle::from_ptr(p(player)),
                            b"deposit",
                            msg.as_bytes(),
                        );
                    }
                }
            }
            0
        }
        // case 59: gContinentManager.GetPathAreaAt(x, y)
        59 => cm().area_at(crate::astar::cm_queries::CmArea::PathArea, x as i32, y as i32),
        _ => return None,
    })
}

/// The answer of `ee_units_uu_host_spot`'s question `which` (None: the C++ switch answers it).
///
/// # Safety
/// `unit` is a live `EEUnit*` and `out` has 6 floats.
pub(crate) fn uu_spot(which: i32, unit: u64, out: &mut [f32; 6]) -> Option<i32> {
    Some(match which {
        1 => i32::from(
            crate::units::uck_dispatch::game::run_dispatch(
                crate::units::cls_dispatch::EE_UNITS_BODY_IS_PART_LEFT_OUT,
                (crate::units::rec::unit_class_handle(unit), unit),
                (0, 0, 0),
                None,
            ) != 0,
        ),
        8 => {
            out[0] = unit_scale(crate::units::rec::complex_handle(unit));
            0
        }
        9 => {
            let m = unit_transform(crate::units::rec::complex_handle(unit));
            let res = ee_base::math::types::GeTransformation { m }.apply_point(ee_base::math::types::Ge3DPoint {
                x: out[0],
                y: out[1],
                z: out[2],
            });
            out[3] = res.x;
            out[4] = res.y;
            out[5] = res.z;
            0
        }
        10 => {
            let pos = unit_position(unit);
            out[..3].copy_from_slice(&pos);
            0
        }
        13 => {
            let carrier = crate::units::cu_inline::ee_units_cu_outermost_carrier(pm(unit)) as usize as u64;
            let cls =
                class_of_kind(crate::units::rec::unit_class_handle(unit), crate::units::kinds::EE_CLASS_KIND_GATE);
            let gate = last_linked(cls, carrier);
            let pos = unit_position(crate::units::rec::with_units(|units| {
                units.get_by_handle(gate).map_or(0, |u| units.handle_of_opt(u.complex.mPreviousPart))
            }));
            out[..3].copy_from_slice(&pos);
            0
        }
        14 => {
            let carrier = crate::units::cu_inline::ee_units_cu_outermost_carrier(pm(unit)) as usize as u64;
            let cls =
                class_of_kind(crate::units::rec::unit_class_handle(unit), crate::units::kinds::EE_CLASS_KIND_GATE);
            let pos = unit_position(last_linked(cls, carrier));
            out[..3].copy_from_slice(&pos);
            0
        }
        // spot 6: GetModel()->mModel != NULL
        6 => i32::from((crate::host::game().ee_units_gobj_main_model)(unit_model(unit)) != 0),
        // spot 7: GetModel()->mTopPoint
        7 => {
            let pt = (crate::host::game().ee_units_gobj_point)(unit_model(unit), true);
            out[0] = pt[0];
            out[1] = pt[1];
            out[2] = pt[2];
            0
        }
        // spot 12: ((EEAIPathArea*)unit)->GetID()
        12 => i32::from(crate::astar::objects::with_path_area(unit, |pa| pa.id).unwrap_or(0)),
        // spot 13030: wall model box top at its frame
        13030 => {
            let cxu = crate::units::rec::complex_handle(unit);
            let anim = crate::units::rec::with_unit(cxu, |u| u.complex.mAnimation as usize).unwrap_or(0);
            let gm = (crate::host::game().ee_units_gobj_model)(unit_model(unit), anim);
            let pt = (crate::host::game().ee_units_gemod_box_top)(gm, unit_frame(cxu));
            out[0] = pt[0];
            out[1] = pt[1];
            out[2] = pt[2];
            0
        }
        _ => return None,
    })
}

/// The answer of `ee_units_lf_host`'s statement `op` (None: the C++ host answers it).
///
/// # Safety
/// As the host's: the handles live objects of the statement's kinds.
pub(crate) unsafe fn lf(op: i32, a: u64, b: u64, c: i64, d: i64, f: &mut [f32; 4]) -> Option<i64> {
    use crate::units::uu_fill::*;
    use crate::units::uu_line::*;
    use crate::world::unit_arrays::{mut_at, ref_at};
    Some(match op {
        EE_UNITS_LF_TAG_LIST => (crate::host::game().ee_units_gobj_tag_points)(
            a,
            crate::units::rec::with_unit(b, |u| u.complex.mAnimation as usize).unwrap_or(0),
        ) as i64,
        EE_UNITS_LF_NUM_PARTS => (crate::host::game().ee_units_gobj_vec_len)(a, 0) as i64,
        EE_UNITS_LF_FIND_TURRET => {
            let tag = (crate::host::game().ee_units_tag_op)(1, b, c as u32 as usize).0;
            let (tag_model, _) = (crate::host::game().ee_units_tag_op)(2, tag, 0);
            // SAFETY: a live, unaliased record (host contract, unverified: census-laundering.md)
            i64::from((crate::host::game().ee_preload_find_turret_part)(a, tag_model, unsafe {
                mut_at::<u32>(d as usize)
            }))
        }
        EE_UNITS_LF_LIST_POINT_AT => (crate::host::game().ee_units_tag_op)(1, a, c as usize).0 as i64,
        EE_UNITS_LF_LIST_SIZE | EE_UNITS_LF_TAG_POINT_COUNT => (crate::host::game().ee_units_tag_op)(0, a, 0).1 as i64,
        EE_UNITS_LF_LIST_TAG_POINT => (crate::host::game().ee_units_tag_op)(1, a, c as u32 as usize).0 as i64,
        EE_UNITS_LF_BOX_TOP => {
            let anim = crate::units::rec::with_unit(b, |u| u.complex.mAnimation as usize).unwrap_or(0);
            let gm = (crate::host::game().ee_units_gobj_model)(a, anim);
            // SAFETY: a live, unaliased record (host contract, unverified: census-laundering.md)
            *unsafe { mut_at::<[f32; 3]>(d as usize) } = (crate::host::game().ee_units_gemod_box_top)(gm, c as u32);
            0
        }
        EE_UNITS_LF_POINT_LOCAL => {
            let (tag_model, tag_index) = (crate::host::game().ee_units_tag_op)(2, a, 0);
            // SAFETY: a live, unaliased record (host contract, unverified: census-laundering.md)
            *unsafe { mut_at::<[f32; 3]>(d as usize) } =
                (crate::host::game().ee_units_gemod_tag_point)(tag_model, [tag_index as u32, c as u32]);
            0
        }
        EE_UNITS_LF_POINT_MODEL => (crate::host::game().ee_units_tag_op)(2, a, 0).0 as i64,
        EE_UNITS_LF_INTERNAL_TRANSFORM => {
            // SAFETY: a live, unaliased record (host contract, unverified: census-laundering.md)
            *unsafe { mut_at::<[[f32; 4]; 4]>(d as usize) } =
                (crate::host::game().ee_units_gemod_internal_transform)(a, c as u32);
            0
        }
        EE_UNITS_LF_PARENT => (crate::host::game().ee_units_gemod_parent)(a) as i64,
        EE_UNITS_LF_LOCATION => {
            // SAFETY: a live, unaliased record (host contract, unverified: census-laundering.md)
            *unsafe { mut_at::<[[f32; 4]; 4]>(c as usize) } = unit_transform(a);
            0
        }
        EE_UNITS_LF_MODEL => unit_model(a) as i64,
        EE_UNITS_LF_FRAME => unit_frame(a) as i64,
        EE_UNITS_LF_SCALE => {
            f[0] = unit_scale(a);
            0
        }
        EE_UNITS_LF_TURRET_ANGLE => {
            f[0] = crate::units::rec::with_unit(a, |u| u.complex.mTurretAngles[c as usize]).unwrap_or(0.0);
            0
        }
        EE_UNITS_LF_STATS_SCALE => {
            f[0] = crate::units::rec::with_unit_stats(a, |s| s.mScale).unwrap_or(0.0);
            0
        }
        EE_UNITS_LF_Z => {
            f[0] = unit_location(a)[2];
            0
        }
        EE_UNITS_LF_PROJECTILE_ACCELERATION => {
            let cls = crate::world::unit_class::class_id_to_handle(
                // SAFETY: a live record (host contract, unverified: census-laundering.md)
                unsafe {
                    ref_at::<crate::world::stats_fields::EeUnitsUnitClassUpgradeLinks>(
                        a as usize + std::mem::offset_of!(crate::world::UnitClassUpgrade, links),
                    )
                }
                .mUnitClass,
            );
            let proj = crate::world::unit_class::class_id_to_handle(
                // SAFETY: a live record (host contract, unverified: census-laundering.md)
                unsafe {
                    ref_at::<crate::world::unit_class_fields::EeUnitsUnitClassLinks>(
                        cls as usize + std::mem::offset_of!(crate::world::UnitClass, links),
                    )
                }
                .mProjectileClass,
            );
            // SAFETY: a live record (host contract, unverified: census-laundering.md)
            f[0] = unsafe {
                ref_at::<crate::world::unit_class_fields::EeUnitsUnitClassFields>(
                    proj as usize + std::mem::offset_of!(crate::world::UnitClass, fields),
                )
            }
            .mAcceleration;
            0
        }
        EE_UNITS_LF_REPAIRABLE => i64::from(is_repairable(a)),
        EE_UNITS_LF_HEAL_THRESHOLD => {
            f[0] =
                // SAFETY: a live record (host contract, unverified: census-laundering.md)
                unsafe { ref_at::<crate::world::unit_class_fields::EeUnitsUnitClassFields>(crate::units::rec::class(a) as usize) }
                    .mHealThreshold;
            0
        }
        EE_UNITS_LF_SET_COUNT => crate::app::unit_sets::ee_unit_sets_count() as i64,
        EE_UNITS_LF_SET_CONTAINS => i64::from(crate::app::unit_sets::ee_unit_sets_contains(
            c as u32 as usize,
            // SAFETY: a live record (host contract, unverified: census-laundering.md)
            unsafe {
                ref_at::<crate::world::unit_class_fields::EeUnitsUnitClassFields>(crate::units::rec::class(a) as usize)
            }
            .mUnitType as u32,
        )),
        EE_UNITS_LF_SOUND_FRAME0 => {
            let model = unit_model(a);
            // SAFETY: a live graphic object handle (host contract, unverified: census-laundering.md)
            unsafe { crate::units::rec::with_graphic(model, |g| g.mSound1Frames[0] as i64) }.unwrap_or(0)
        }
        _ => return None,
    })
}
