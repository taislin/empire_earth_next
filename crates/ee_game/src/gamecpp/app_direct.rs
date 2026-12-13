//! Empire Earth.cpp's host cases answered in Rust (sim round 1): the world's unit chain, the players' lists and
//! stances, the managers' Rust objects, the terrain mesh, the db lists. Each function is the C++ statement it
//! replaced: a record read or write, or the Rust export the C++ member forwarded to.

#![allow(clippy::unnecessary_cast)] // c_long is i32 on Windows, i64 on LP64

use std::ffi::c_void;

use ee_sim::units::player_lists::{player_op, ListOp, EE_UNITS_LISTS_PENDING, EE_UNITS_LISTS_TOWNS};

use super::{records as rec, P};

/// ee_sim's exports that are absent from its test build
/// cbindgen:ignore
#[cfg(not(test))]
mod sys {

    pub(crate) use ee_sim::scenario::entry::game::ee_scenario_en_manager;
    pub(crate) use ee_sim::units::dm_dop::game::ee_units_dm_dop;
    pub(crate) use ee_sim::units::uu_body::game::ee_units_ub_body;
}
#[cfg(not(test))]
use sys::{ee_scenario_en_manager, ee_units_dm_dop, ee_units_ub_body};
#[cfg(test)]
fn ee_units_dm_dop(_: i32, _: u64, _: *mut c_void, _: *mut c_void, _: *mut c_void) -> i64 {
    unreachable!("ee_units_dm_dop: no game in the tests")
}
#[cfg(test)]
fn ee_scenario_en_manager(_: *mut c_void, _: u32) {
    unreachable!("ee_scenario_en_manager: no game in the tests")
}
#[cfg(test)]
fn ee_units_ub_body(_: i32, _: u64, _: u64, _: i64, _: i64, _: i64) -> i64 {
    unreachable!("ee_units_ub_body: no game in the tests")
}

/// `&w->mUnits`: the world's unit chain's head (an RTSDummyUnit: its one member is `mFirst`).
pub(crate) fn world_units_head(w: P) -> P {
    w + core::mem::offset_of!(super::global_objects::WorldM, mUnits)
}

/// `w->mUnits.mFirst`.
pub(crate) fn world_first_unit(w: P) -> P {
    *rec::at_head_mut::<P>(world_units_head(w), 0)
}

/// `w->mUnits.mFirst = unit`.
pub(crate) fn world_set_first_unit(w: P, unit: P) {
    *rec::at_head_mut::<P>(world_units_head(w), 0) = unit;
}

/// `RTSDummyHead(link)`: the link when it is the world's chain head (`&gWorld.mUnits`), else 0.
pub(crate) fn dummy_head(link: P) -> P {
    if link != 0 && link == world_units_head(rec::g_world()) {
        link
    } else {
        0
    }
}

/// `unit->Dereference()`: the count down, or the unit's LastDereference at the last reference.
pub(crate) fn unit_dereference(unit: P) {
    super::unit_dereference(unit);
}

/// `ee_units_lists_len(player->mLists, EE_UNITS_LISTS_PENDING)`.
pub(crate) fn num_pending(player: P) -> i64 {
    player_op(player as u64, EE_UNITS_LISTS_PENDING, ListOp::Len) as u32 as i64
}

/// `ee_units_player_diplomacy(EEPlayerRefs(player), 0, other, stance, flag)`.
pub(crate) fn set_stance(player: P, other: P, stance: u32, flag: bool) {
    let refs = ee_sim::units::player::refs_of(player as u64).expect("a player host");
    ee_sim::units::player_diplomacy::ee_units_player_diplomacy(&refs, 0, other as *mut c_void, stance, flag);
}

/// `ee_cp_influence_unit(table->mTable, true, unit, x, y)` (`mTable` is EEInfluenceTable's first member).
pub(crate) fn influence_add_unit(table: P, unit: P, x: i32, y: i32) {
    let t = *rec::at_head_mut::<P>(table, 0);
    ee_sim::cp::ffi::ee_cp_influence_unit(rec::at_head_mut(t, 0), true, unit as u64, x as i32, y as i32);
}

/// `ee_gfx_manager_clear(manager->mRust)` (`mRust` is EEEffectManager's only member).
pub(crate) fn clear_effects(manager: P) {
    ee_render::gfx::ffi_manager::ee_gfx_manager_clear(*rec::at_head_mut(manager, 0));
}

/// `&gContinentManager.mRecord` (its only member).
fn continents<'a>() -> &'a mut ee_sim::astar::cm::EeAStarCmRecord {
    rec::at_head_mut(super::global_objects::gContinentManager.as_mut_ptr() as P, 0)
}

/// A goal's random continent uses the simulation's random stream and
/// bypasses the weather system's separate query capture.
pub(crate) fn goal_random_continent() -> u64 {
    let random = crate::rts::physics::random_of(super::globals::get!(gPhysics) as usize);
    ee_sim::astar::cm_query::random_continent(continents(), 0, random as u64)
}

/// `gContinentManager.mRecord.restore_loaded()`.
pub(crate) fn continents_restore() {
    continents().restore_loaded();
}

/// `gContinentManager.Clear(map)`.
pub(crate) fn continents_clear(map: P) {
    // SAFETY: as above; the world's map
    ee_sim::astar::cm_inline::clear_world(map as u64);
}

/// `gWorld.mMap->mTerrainMesh->ReferenceTile(x, y)` (`dereference`: `DereferenceTile`).
pub(crate) fn mesh_reference_tile(x: i32, y: i32, dereference: bool) {
    let terrain = super::rast::terrain_of_mut(super::map::world_map());
    if dereference {
        terrain.dereference_tile(x as u32, y as u32);
    } else {
        terrain.reference_tile(x as u32, y as u32);
    }
}

/// Append the texture manager and model cache reports to the same stream.
pub(crate) fn dump_textures_and_models(file: P) {
    let mut dump = ee_base::fs::CppFile(file as *mut c_void);
    let mut output = dump.as_file_mut();
    let file = output.as_spec_mut();
    if let Some(manager) = super::texture_manager::current() {
        manager.dump(file);
    }
    file.write_stream(&ee_render::model_cache::cache().dump_text());
}

/// `upgrade->GetUnitClass()->mUnitType`.
pub(crate) fn upgrade_unit_type(upgrade: P) -> i64 {
    rec::stats_links(upgrade).mUnitClass.map_or(0, |id| i64::from(id.raw()))
}

/// `EEUpgradeHitPoints(upgrade, unit type, factor, player)`.
pub(crate) fn upgrade_hit_points(upgrade: P, unit_type: i64, factor: f32, player: P) {
    // SAFETY: the live upgrade and player
    ee_units_ub_body(
        ee_sim::units::uu_body::EE_UNITS_UB_DO_UPGRADE_HIT_POINTS,
        upgrade as u64,
        player as u64,
        unit_type as i32 as i64,
        i64::from(factor.to_bits()),
        0,
    );
}

/// `EEStartingResources::sTable[level]->mAmounts[index]`.
pub(crate) fn resource_level_amount(level: usize, index: usize) -> i64 {
    ee_data::tables::starting_resources(level).and_then(|row| row.mAmounts.get(index).copied()).map_or(0, i64::from)
}

/// `gPhysics->GetRandom(min, max)`: an integer in [min, max] from one draw.
pub(crate) fn random_long(min: i32, max: i32) -> i32 {
    #[cfg(not(test))]
    {
        let physics = super::globals::get!(gPhysics) as *mut c_void;
        // SAFETY: the live physics
        crate::rts::physics::physics_random_range(physics as usize, (min, max))
    }
    #[cfg(test)]
    unreachable!("GetRandom({min}, {max}): no physics in the tests")
}

/// `gWorld.mPlayers[gPhysics->GetRandom(1, gWorld.mNumPlayers - 1)]`.
pub(crate) fn random_player() -> P {
    let count = rec::g_rts().mNumPlayers as i32;
    rec::g_player(random_long(1, count - 1) as usize)
}

/// A random town of the player's (`ee_units_lists_at(player->mLists, EE_UNITS_LISTS_TOWNS, GetRandom(0, len - 1))`).
pub(crate) fn random_town(player: P) -> P {
    let len = player_op(player as u64, EE_UNITS_LISTS_TOWNS, ListOp::Len) as u32 as i32;
    let index = random_long(0, len - 1) as u32;
    player_op(player as u64, EE_UNITS_LISTS_TOWNS, ListOp::At(index as usize)) as P
}

/// `ee_cp_area_random_point(area)` as a `U2DPoint<long>`.
pub(crate) fn area_random_point(area: P) -> [i32; 2] {
    // SAFETY: a live area
    let q = ee_sim::cp::town_game::ee_cp_area_random_point(area as *mut c_void);
    [q.mX, q.mY]
}

/// `gPathManager.Call(what)`: Reset (2), Clear (3), FreePaths (4), RequestPendingPaths (5).
pub(crate) fn path_manager_call(what: i32) {
    use ee_sim::astar::pm::PathCall;
    let call = match what {
        2 => PathCall::Reset,
        3 => PathCall::Clear,
        4 => PathCall::FreePaths,
        5 => PathCall::RequestPendingPaths,
        _ => return,
    };
    ee_sim::astar::pm::call(call);
}

/// `gContinentManager.BuildRegions(map)`.
pub(crate) fn continents_build_regions(map: P) {
    // SAFETY: the game's continent manager; the world's map
    ee_sim::astar::cm_inline::build_regions_world(map as u64);
}

/// `EEAIContinentManager::Shutdown()`.
pub(crate) fn continents_shutdown() {
    continents().shutdown();
}

/// `gDoppelgangerManager.Release()`: each pool's statistics, then its release.
pub(crate) fn doppelgangers_release() {
    let null = std::ptr::null_mut();
    // SAFETY: the manager's own walk (no object)
    ee_units_dm_dop(ee_sim::units::dm_dop::EE_UNITS_DM_DG_DO_MANAGER_RELEASE, 0, null, null, null);
}

/// `gWorld.mScenarioManager->Prepare()`.
pub(crate) fn scenario_prepare() {
    ee_scenario_en_manager(rec::g_fields().mScenarioManager.cast(), ee_sim::scenario::entry::EE_SCENARIO_MN_PREPARE);
}

/// `world->SetGameSpeed(speed)`: the speed, then the physics' timing.
pub(crate) fn set_game_speed(w: P, speed: f32) {
    rec::world_rts(w).mGameSpeed = speed;
    crate::physics::ee_physics_update_timing(super::globals::get!(gPhysics) as *mut c_void);
}

/// Retain the current data path for subsequent texture lookups.
pub(crate) fn managers_set_path() {
    super::texture_manager::set_data_path();
}

/// An `EESoundObject`'s `GetSampleID()`.
pub(crate) fn sound_sample(sound: P) -> i64 {
    // SAFETY: a live sound object's member at the world layout's offset
    crate::preload_media::sound_sample_id(sound) as i64
}

/// A new `EEARust` of a kind (`EE_SCREENS_GA_*`) as its `EEAction*`, its record's fields set by `set`: the original
/// action classes are constructors over the one class (ee/EEARust.h).
fn action_new(kind: u32, set: impl FnOnce(&mut crate::screens::game_actions::EeScreensGaFields)) -> P {
    if cfg!(test) {
        let _ = &set; // no C++ in the tests: no action
        return 0;
    }
    crate::gamecpp::game_actions_cpp_host::ga_new_with(kind, set)
}

/// `new EEARemovePlayer(player, exiting)`.
pub(crate) fn remove_player_action(player: u8, exiting: bool) -> P {
    action_new(crate::screens::game_actions::EE_SCREENS_GA_REMOVE_PLAYER, |f| {
        f.mPlayer = player;
        f.mIsExiting = exiting;
    })
}

/// `new EEABootClientFromCanceledGame(string id)`.
pub(crate) fn boot_client_action(string_id: i32) -> P {
    action_new(crate::screens::game_actions::EE_SCREENS_GA_BOOT, |f| {
        f.mStringID = string_id as i32;
        f.mNoPop = false;
    })
}

/// `new EEAServerMigration`.
pub(crate) fn server_migration_action() -> P {
    action_new(crate::screens::game_actions::EE_SCREENS_GA_MIGRATION, |_| ())
}

/// `world->mLock->WriteLock()` (`lock`) or `WriteUnlock()` via [`crate::sim_world::WorldCell`].
pub(crate) fn world_write_lock(_w: P, lock: bool) {
    super::world_write_lock(lock);
}

/// `world->mGhostUnitsLock->Enter()` (`enter`) or `Leave()`.
pub(crate) fn ghost_lock(w: P, enter: bool) {
    let section = rec::at_head_mut::<ee_base::ts::EeTsSection>(rec::world(w).mGhostUnitsLock as P, 0);
    if enter {
        section.enter(&ee_base::ts::PlatHost);
    } else {
        section.leave(&ee_base::ts::PlatHost);
    }
}

/// `TSScheduler::CreateCriticalSection(world->mGhostUnitsLock)`.
pub(crate) fn ghost_lock_create(w: P) {
    rec::world(w).mGhostUnitsLock = ee_base::ts::ee_ts_section_new().cast();
}

/// `gWorld.GetGameVariant()->GetFactor(unit type)` (screens civ_direct2.rs, absent from the test build).
pub(crate) fn variant_factor(unit_type: i64) -> f32 {
    #[cfg(not(test))]
    return crate::screens::civ_direct2::civh_variant_factor(unit_type);
    #[cfg(test)]
    unreachable!("the variant factor of {unit_type}: no game in the tests")
}
