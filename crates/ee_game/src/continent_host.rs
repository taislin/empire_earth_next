//! The continent manager's host (ee_sim::astar cm_io.rs `EE_ASTAR_CM_*`; was EEAIContinentSave.cpp, player/tech
//! round 8): the world's map passes, the players' registration, the debug output, the region size, the randoms, the
//! regrown tree's unit; and the CanGetTo questions of cm_unit.rs. ee_rust_init registers the host.

#![allow(clippy::unnecessary_cast)] // c_long is i32 on Windows, i64 on LP64

use std::ffi::c_void;

use ee_sim::astar::cm_io::{EeAStarCmIo, EE_ASTAR_CM_REGION_SIZE, EE_ASTAR_CM_SET_REGION_SIZE};
use ee_sim::astar::cm_query::EE_ASTAR_CM_RANDOM;
use ee_sim::astar::cm_restore::{
    EE_ASTAR_CM_BUILD_MAP, EE_ASTAR_CM_CLEAR_MAP, EE_ASTAR_CM_DEBUG_OUT, EE_ASTAR_CM_REGISTER,
};
use ee_sim::astar::cm_world::{
    EE_ASTAR_CM_PHYSICS_RANDOM, EE_ASTAR_CM_RANDOM_RANGE, EE_ASTAR_CM_REGROW_UNIT, EE_ASTAR_CM_SET_REGROWING,
};
use ee_sim::world::unit_fields::EeUnitsComplexUnitFields;
use ee_sim::world::{ClassView, UnitView, WorldView};

use crate::gamecpp::{h, O};

/// `kUnitTypeResEagle`: the regrown forest's unit class
const TYPE_RES_EAGLE: usize = 0x147;

/// `gWorld.mMap`
fn world_map() -> u64 {
    // SAFETY: a read of the one world
    let t = crate::gamecpp::records::world_read();
    WorldView::global(&t).and_then(|w| w.map()).map_or(0, |m| m.handle())
}

/// `gPhysics`
fn physics() -> usize {
    crate::gamecpp::globals::get!(gPhysics) as usize
}

/// `gPhysics->GetRandom(min, max)`
#[cfg(not(test))]
fn physics_random_range(min: i32, max: i32) -> i32 {
    // SAFETY: the live physics
    crate::rts::physics::physics_random_range(physics(), (min, max))
}

#[cfg(test)]
fn physics_random_range(min: i32, _max: i32) -> i32 {
    min
}

/// `gEEAIRegionSize` (`gPathManager.mLC8`: ee_game global_objects.rs)
fn region_size() -> *mut i32 {
    crate::gamecpp::global_objects::gEEAIRegionSize.0 as *mut i32
}

/// A complex unit's record (writable: the unit is the caller's)
fn complex_fields(unit: u64) -> *mut EeUnitsComplexUnitFields {
    // SAFETY: a read of a live unit
    let t = crate::gamecpp::records::world_read();
    // SAFETY: the callers hand live complex units
    unsafe { UnitView::of(&t, unit) }
        .map_or(std::ptr::null_mut(), |u| u.complex().ptr() as *mut EeUnitsComplexUnitFields)
}

/// The host (`EeAStarCmHostFn`).
///
/// # Safety
/// `io` is the caller's live argument record.
pub unsafe extern "C" fn host(_context: *mut c_void, op: i32, io: *mut EeAStarCmIo) -> i64 {
    // SAFETY: the caller's record
    let io = unsafe { &mut *io };
    match op {
        // SAFETY (both): the registered gContinentManager.mRecord and the world's map
        EE_ASTAR_CM_CLEAR_MAP => ee_sim::astar::cm_inline::clear_world(world_map()),
        EE_ASTAR_CM_BUILD_MAP => ee_sim::astar::cm_inline::build_regions_world(world_map()),
        EE_ASTAR_CM_REGISTER => {
            // SAFETY: a read of the world's players
            let t = crate::gamecpp::records::world_read();
            let player = WorldView::global(&t).and_then(|w| w.player(io.i[0] as usize)).map_or(0, |p| p.handle());
            drop(t);
            // SAFETY: the live player (`gWorld.mPlayers[i0]`)
            ee_sim::units::player_rest::game::ee_units_player_rest(
                core::ptr::with_exposed_provenance_mut::<c_void>(player as usize),
                ee_sim::units::player_rest::EE_UNITS_PLAYER_REST_REGISTER,
                0,
                i64::from(io.i[1] == 0),
                0,
            );
        }
        EE_ASTAR_CM_DEBUG_OUT => {
            h(O::DuDebugOut, 0, &[io.h[0] as i64]);
        }
        // SAFETY (both): the storage's live long
        EE_ASTAR_CM_REGION_SIZE => return unsafe { *region_size() } as i64,
        EE_ASTAR_CM_SET_REGION_SIZE => unsafe { *region_size() = io.i[0] as i32 },
        EE_ASTAR_CM_RANDOM => {
            // SAFETY: the caller's live `URandom`
            return unsafe {
                ee_base::random::ee_urandom_generate_int(
                    core::ptr::with_exposed_provenance_mut(io.h[0] as usize),
                    0,
                    io.i[0] as i32,
                )
            } as i64;
        }
        EE_ASTAR_CM_RANDOM_RANGE => return physics_random_range(io.i[0] as i32, io.i[1] as i32) as i64,
        EE_ASTAR_CM_PHYSICS_RANDOM => {
            return (physics() + core::mem::offset_of!(crate::physics::EePhysicsObject, random)) as i64;
        }
        EE_ASTAR_CM_REGROW_UNIT => {
            // gUnitClassTable[kUnitTypeResEagle]->CreateUnit(x, y, 0, false, NULL)->mComplexUnit
            // SAFETY: a read of the class table
            let t = crate::gamecpp::records::world_read();
            let class = ClassView::by_index(&t, TYPE_RES_EAGLE).map_or(0, |c| c.handle());
            drop(t);
            let unit = crate::gamecpp::gameops_direct::uc_create_unit(class as usize, &[io.i[0], io.i[1], 0, 0, 0], &[])
                as u64;
            // SAFETY: the new unit
            let t = crate::gamecpp::records::world_read();
            return unsafe { UnitView::of(&t, unit) }.map_or(0, |u| u.complex_unit_handle()) as i64;
        }
        EE_ASTAR_CM_SET_REGROWING => {
            let fields = complex_fields(io.h[0]);
            // SAFETY: the unit's record
            unsafe { (*fields).mIsRegrowing = true };
        }
        _ => {}
    }
    0
}

/// cm_unit.rs's questions (CanGetTo): 0 the map is a space map; 1 complex unit `unit`'s planet id, given its land
/// continent when it had none (the original's trace there compiled to nothing).
pub fn ee_astar_cm_unit_host(what: i32, unit: u64) -> u32 {
    if what == 0 {
        return crate::gamecpp::gameops_direct::mesh_is_space_map(0, &[], &[]) as u32;
    }
    use ee_sim::units::uu_cloak::game::ee_units_ck_body;
    let fields = complex_fields(unit);
    // SAFETY: the unit's record; the units' cloak body's land continent of the unit
    unsafe {
        if (*fields).mPlanetID == 0 {
            (*fields).mPlanetID =
                ee_units_ck_body(ee_sim::units::uu_cloak::EE_UNITS_CK_DO_LAND_CONTINENT_OF, unit, 0, 0, 0) as u16;
        }
        u32::from((*fields).mPlanetID)
    }
}
