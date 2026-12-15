//! Empire Earth.cpp's host cases answered in Rust (sim round 1): the world's unit chain, the players' lists and
//! stances, the managers' Rust objects, the terrain mesh, the db lists. Each function is the C++ statement it
//! replaced: a record read or write, or the Rust export the C++ member forwarded to.

#![allow(clippy::unnecessary_cast)] // c_long is i32 on Windows, i64 on LP64

use std::ffi::c_void;

use ee_sim::units::player_lists::{player_op, ListOp, PlayerList};

use super::{records as rec, P};

/// ee_sim's exports that are absent from its test build
/// cbindgen:ignore
#[cfg(test)]
pub(crate) fn upgrade_hit_points(_: P, _: i64, _: f32, _: P) {
    unreachable!("upgrade_hit_points: no game in the tests")
}

/// `unit->Dereference()`: the count down, or the unit's LastDereference at the last reference.
pub(crate) fn unit_dereference(unit: P) {
    super::unit_dereference(unit);
}

/// Apply a stance between two live player records.
pub(crate) fn set_stance(player: P, other: P, stance: u32, flag: bool) {
    let refs = ee_sim::units::player::refs_of(player as u64).expect("live player");
    ee_sim::units::player_diplomacy::set_stance(&refs, other as u64, stance, flag, super::minimap::redraw_if_installed);
}

/// `ee_gfx_manager_clear(manager->mRust)` (`mRust` is EEEffectManager's only member).
pub(crate) fn clear_effects(manager: P) {
    crate::sim_world::WorldScope::with_current(|scope| {
        ee_render::gfx::ffi_manager::ee_gfx_manager_clear(scope.token(), *rec::at_head_mut(manager, 0))
    });
}

/// `&gContinentManager.mRecord` (its only member).
fn continents<'a>() -> &'a mut ee_sim::astar::cm::EeAStarCmRecord {
    rec::at_head_mut(super::global_objects::gContinentManager.as_mut_ptr() as P, 0)
}

/// A nonempty pending block is restored after player creation. Rebuilding a
/// damaged block re-enters simulation, so keep each world borrow local.
pub(crate) fn continents_restore(owner: &crate::sim_world::WorldCell, block: &[u8]) {
    use std::panic::Location;

    if let Some(restored) = owner.update(Location::caller(), |world| continents().restore_loaded_in(world, block)) {
        continents().finish_region_restore(restored);
        return;
    }
    ee_base::error::debug_out_str("EEAIContinentSave: the saved regions could not be read: the load builds its own\n");
    let map = || owner.inspect(Location::caller(), |world| world.map().map_or(0, |map| map.as_handle()));
    ee_sim::astar::cm_inline::clear_world(owner, map());
    ee_sim::astar::cm_inline::build_regions_world(owner, map());
    owner.update(Location::caller(), |world| continents().register_rebuilt_areas(world));
}

/// `gContinentManager.Clear(map)`.
pub(crate) fn continents_clear(owner: &crate::sim_world::WorldCell, map: P) {
    // SAFETY: as above; the world's map
    ee_sim::astar::cm_inline::clear_world(owner, map as u64);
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

/// `EEUpgradeHitPoints(upgrade, unit type, factor, player)`.
#[cfg(not(test))]
pub(crate) fn upgrade_hit_points(upgrade: P, unit_type: i64, factor: f32, player: P) {
    ee_sim::units::uu_body::upgrade_hit_points(
        &mut ee_sim::units::uu_body::game::host(),
        upgrade as u64,
        unit_type as i32 as i64,
        factor,
        player as u64,
    );
}

/// `EEStartingResources::sTable[level]->mAmounts[index]`.
pub(crate) fn resource_level_amount(level: usize, index: usize) -> i64 {
    ee_data::tables::starting_resources(level).and_then(|row| row.mAmounts.get(index).copied()).map_or(0, i64::from)
}

/// `gWorld.mPlayers[gPhysics->GetRandom(1, gWorld.mNumPlayers - 1)]`.
pub(crate) fn random_player(random: &ee_base::random::RandomStream) -> P {
    let count = rec::g_rts().mNumPlayers as i32;
    rec::g_player(random.generate_int(1, count - 1) as usize)
}

/// Select a random slot from the player’s towns.
pub(crate) fn random_town(player: P, random: &ee_base::random::RandomStream) -> P {
    let len = player_op(player as u64, PlayerList::Towns, ListOp::Len) as u32 as i32;
    let index = random.generate_int(0, len - 1) as u32;
    player_op(player as u64, PlayerList::Towns, ListOp::At(index as usize)) as P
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
pub(crate) fn continents_build_regions(owner: &crate::sim_world::WorldCell, map: P) {
    // SAFETY: the game's continent manager; the world's map
    ee_sim::astar::cm_inline::build_regions_world(owner, map as u64);
}

/// `EEAIContinentManager::Shutdown()`.
pub(crate) fn continents_shutdown(owner: &crate::sim_world::WorldCell) {
    owner.update(std::panic::Location::caller(), |w| continents().shutdown(w.areas_mut()));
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
