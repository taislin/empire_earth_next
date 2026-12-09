//! The placement ghosts' host's plain statements (the units' lane, round 13, second leg): each `EE_UNITS_GHOST_*`
//! statement of EEGhostUnit.cpp's `ee_units_ghost_host` that reads or stores one member of the ghost's record
//! (`EeUnitsGhostFields`, the first base of `EEGhostUnit`, at offset 0: EEComplexUnit.cpp checks the
//! offset at start-up), of a unit's, a class's or a tile node's, answered here before the C++ host is asked
//! (ghost_body.rs `Game`); their cases left the C++. `ghost` the ghost, `a` an object, `b` and `c` values.
#![cfg(not(test))]
// `c_long` is 32 bits on Windows and 64 elsewhere: the casts are needed there
#![allow(clippy::unnecessary_cast)]

use crate::units::ghost_body::*;
use crate::units::ghost_make::*;
use crate::units::ghost_more::*;
use crate::units::obj_fields::EeUnitsGhostFields;
use crate::world::view::{ClassView, WorldRead, WorldView};

/// The ghost's record (its first base, at offset 0: no vtable since units round 19).
fn fields(ghost: u64) -> Option<*mut EeUnitsGhostFields> {
    (ghost != 0).then_some(ghost as usize as *mut EeUnitsGhostFields)
}

/// The ghost host's statement `op` when it is a plain one (None for the C++ host's).
pub(crate) fn ghost_view(op: i32, ghost: u64, a: u64, b: i64, c: i64) -> Option<i64> {
    // Pure safe arms (no raw pointer dereference)
    match op {
        EE_UNITS_GHOST_FACING_QUARTER => {
            return Some(i64::from(crate::units::ucn_noted::ee_units_ucn_facing(2, b as i32 as i32, c as i32 as i32)));
        }
        EE_UNITS_GHOST_NODE_UNIT => return Some(crate::world::map::tile_cursor::unit(a) as i64),
        EE_UNITS_GHOST_NODE_NEXT => return Some(crate::world::map::tile_cursor::next(a) as i64),
        EE_UNITS_GHOST_CLASS_AT => {
            return Some(crate::world::unit_class::class_handle_at(b as usize).unwrap_or(0) as i64);
        }
        EE_UNITS_GHOST_CLASS_FIXED
        | EE_UNITS_GHOST_CLASS_TYPE
        | EE_UNITS_GHOST_CLASS_TILE_SIZE
        | EE_UNITS_GHOST_CLASS_CATEGORY
        | EE_UNITS_GHOST_AIRPORT_TILE_SIZE
        | EE_UNITS_GHOST_TILE_EXISTS
        | EE_UNITS_GHOST_TILE_FIRST_NODE
        | EE_UNITS_GHOST_TILE_TERRAIN => {
            return crate::world::game_hooks::with_world(|w| {
                Some(match op {
                    EE_UNITS_GHOST_CLASS_FIXED => {
                        i64::from(w.unit_classes().by_handle(a)?.fields.mMaxAngularVelocity == 0.0)
                    }
                    EE_UNITS_GHOST_CLASS_TYPE => w.unit_classes().by_handle(a)?.fields.mUnitType as i32 as i64,
                    EE_UNITS_GHOST_CLASS_TILE_SIZE => w.unit_classes().by_handle(a)?.fields.mTileSize as i64,
                    EE_UNITS_GHOST_CLASS_CATEGORY => w.unit_classes().by_handle(a)?.fields.mCategory as i64,
                    EE_UNITS_GHOST_AIRPORT_TILE_SIZE => w
                        .class(crate::ids::ClassId::new(crate::unit_ids::EEUnitTypeID::kUnitTypeAirport as u16))
                        .map_or(0, |c| c.fields.mTileSize as i64),
                    EE_UNITS_GHOST_TILE_EXISTS => i64::from(w.map()?.tile(b as i32 as i64, c as i32 as i64).is_some()),
                    EE_UNITS_GHOST_TILE_FIRST_NODE => w
                        .map()?
                        .tile(b as i32 as i64, c as i32 as i64)
                        .map_or(0, |k| crate::world::map::tile_cursor::first(k) as i64),
                    _ => w.map().and_then(|m| m.tile(b, c)).map_or(0, |tile| tile.terrain_type() as i64),
                })
            });
        }
        // units round 19: the world's ghost list and the shutdown flag are Rust's
        EE_UNITS_GHOST_GHOST_AT => return Some(crate::app::ghosts::ee_app_ghost_at(b as usize) as usize as i64),
        EE_UNITS_GHOST_M_SHUTTING_DOWN => {
            return Some(i64::from(ee_base::util::system::ee_util_shutdown_in_progress()))
        }
        _ => {}
    }

    let t = WorldRead::begin();
    let o = || crate::units::rec::unit_view(&t, a);
    let oc = || ClassView::of(&t, a);
    let g = || {
        fields(ghost)
            // SAFETY: a live, unaliased record (host contract, unverified: census-laundering.md)
            .map(|p| unsafe {
                crate::world::unit_arrays::mut_at::<crate::units::obj_fields::EeUnitsGhostFields>(p as usize)
            })
    };
    let gc = || ClassView::of(&t, g()?.mUnitClass as usize as u64);
    // SAFETY: a live record (host contract, unverified: census-laundering.md)
    let read_bool = |b: &bool| *unsafe { crate::world::unit_arrays::ref_at::<u8>(std::ptr::from_ref(b) as usize) } != 0;
    Some(match op {
        EE_UNITS_GHOST_UNIT_TYPE => gc()?.unit_type() as i32 as i64,
        // units round 15 (fork D): the dock and facing bodies over the ghost's tile
        EE_UNITS_GHOST_DOCK_FACING => {
            let (x, y) = (g()?.mTileX, g()?.mTileY);
            i64::from(crate::units::ucn_noted::ee_units_ucn_facing(0, x as i32, y as i32))
        }
        EE_UNITS_GHOST_SPACE_DOCK_YAW | EE_UNITS_GHOST_SPACE_DOCK_SITE_OPEN => {
            use crate::units::uu_cloak::*;
            let (x, y, player) = (g()?.mTileX as i64, g()?.mTileY as i64, g()?.mPlayer as usize as u64);
            if op == EE_UNITS_GHOST_SPACE_DOCK_YAW {
                i64::from(game::ee_units_ck_body(EE_UNITS_CK_DO_SPACE_DOCK_YAW, 0, 0, x, y) as u32)
            } else {
                i64::from(game::ee_units_ck_body(EE_UNITS_CK_DO_SPACE_DOCK_SITE_OPEN, player, 0, x, y) != 0)
            }
        }
        // units round 22 (were the C++ host's): EEGetFarmType(player a), the wall plan's vectors' elements
        EE_UNITS_GHOST_FARM_TYPE => {
            use crate::world::view::PlayerView;
            let robotic = crate::tech_tree_ids::EETechTreeTechID::kTechRoboticFarmUpgrade as i64;
            let player = PlayerView::of(&t, a)?;
            if player.tech_tree()?.node(robotic)?.researched() {
                0x33a
            } else {
                0x2a
            }
        }
        EE_UNITS_GHOST_TILES_SIZE => {
            // SAFETY: a live record (host contract, unverified: census-laundering.md)
            let w = unsafe { crate::world::unit_arrays::slice_at::<usize>(a as usize, 2) };
            ((w[1] - w[0]) / (2 * std::mem::size_of::<i32>())) as i64
        }
        EE_UNITS_GHOST_TILES_AT => {
            // SAFETY: a live record (host contract, unverified: census-laundering.md)
            let base = *unsafe { crate::world::unit_arrays::ref_at::<usize>(a as usize) };
            let idx = b as usize;
            // SAFETY: a live record (host contract, unverified: census-laundering.md)
            (unsafe { crate::world::unit_arrays::slice_at::<[i32; 2]>(base, idx + 1) })[idx][usize::from(c != 0)] as i64
        }
        EE_UNITS_GHOST_CORNER_AT => {
            // SAFETY: a live record (host contract, unverified: census-laundering.md)
            let base = *unsafe { crate::world::unit_arrays::ref_at::<usize>(a as usize) };
            let idx = b as usize;
            // SAFETY: a live record (host contract, unverified: census-laundering.md)
            (unsafe { crate::world::unit_arrays::slice_at::<i32>(base, idx + 1) })[idx] as i64
        }
        EE_UNITS_GHOST_CATEGORY => gc()?.category() as i64,
        EE_UNITS_GHOST_TILE_SIZE => gc()?.tile_size(),
        EE_UNITS_GHOST_IS_COMPLEX => gc()?.unit_class().fields.mIsComplex as i64,
        EE_UNITS_GHOST_TILE_X => g()?.mTileX as i64,
        EE_UNITS_GHOST_TILE_Y => g()?.mTileY as i64,
        EE_UNITS_GHOST_SET_TILE_X => {
            g()?.mTileX = b as i32;
            0
        }
        EE_UNITS_GHOST_SET_TILE_Y => {
            g()?.mTileY = b as i32;
            0
        }
        EE_UNITS_GHOST_SET_HEIGHT => {
            g()?.mHeights[b as usize] = f32::from_bits(c as u32);
            0
        }
        EE_UNITS_GHOST_SET_FOOTPRINT => {
            g()?.mFootprint[b as usize][c as usize] = a != 0;
            0
        }
        EE_UNITS_GHOST_SET_CAN_PLACE => {
            g()?.mCanPlace = b != 0;
            0
        }
        EE_UNITS_GHOST_CAN_PLACE => i64::from(read_bool(&g()?.mCanPlace)),
        EE_UNITS_GHOST_FOOTPRINT_FROM_CAN_PLACE => {
            let r = g()?;
            r.mFootprint[0][0] = read_bool(&r.mCanPlace);
            0
        }
        EE_UNITS_GHOST_M_SET_PLAYER => {
            g()?.mPlayer = b as usize as *mut _;
            0
        }
        EE_UNITS_GHOST_M_SET_CLASS => {
            g()?.mUnitClass = b as usize as *mut _;
            0
        }
        EE_UNITS_GHOST_M_SET_NO_MEDIA => {
            g()?.mNoMedia = b != 0;
            0
        }
        EE_UNITS_GHOST_M_NO_MEDIA => i64::from(read_bool(&g()?.mNoMedia)),
        EE_UNITS_GHOST_M_SET_FRAME => {
            g()?.mFrame = b as i32;
            0
        }
        EE_UNITS_GHOST_M_SET_ANIMATION_INDEX => {
            g()?.mAnimation = b as i32;
            0
        }
        EE_UNITS_GHOST_M_CLEAR_FOOTPRINT => {
            g()?.mFootprint = [[false; 12]; 12];
            0
        }
        EE_UNITS_GHOST_M_CLEAR_HEIGHTS => {
            g()?.mHeights = [0.0; 144];
            0
        }
        EE_UNITS_GHOST_SET_OVERLAP_SET => {
            let set = oc()?.unit_class().fields.mOverlapUnitSet;
            g()?.mUnitSet = set;
            0
        }
        // the units'
        EE_UNITS_GHOST_UNIT_IS_WALL => i64::from(o()?.class()?.wall()),
        EE_UNITS_GHOST_UNIT_TILE => {
            let (x, y) = o()?.tile_xy();
            if b == 0 {
                x
            } else {
                y
            }
        }
        EE_UNITS_GHOST_UNIT_TINTED => {
            let c = o()?.complex_unit();
            i64::from(c.is_some_and(|c| c.complex_fields().mIsTinted))
        }
        EE_UNITS_GHOST_UNIT_GATE_DIRECTION => o()?.complex_unit()?.complex_fields().mGateDirection as i64,
        // units round 16: `EEIsTileUnblocked(mPlayer, mUnitClass->GetUnitType(), map->GetTile(b, c))`
        EE_UNITS_GHOST_TILE_UNBLOCKED => {
            let map = WorldView::global(&t)?.map()?;
            let tile = map.tile(b as i32 as i64, c as i32 as i64).map_or(0, |k| k.handle());
            let player = g()?.mPlayer as usize as u64;
            let unit_type = gc()?.unit_type() as i32 as i32;
            i64::from(crate::units::uu_ffi::ee_units_uu_is_tile_unblocked(player, unit_type, tile))
        }
        _ => return None,
    })
}
