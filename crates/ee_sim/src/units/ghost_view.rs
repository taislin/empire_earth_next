//! The placement ghosts' host's plain statements (the units' lane, round 13, second leg): each `EE_UNITS_GHOST_*`
//! statement of EEGhostUnit.cpp's `ee_units_ghost_host` that reads or stores one member of the ghost's record
//! (`EeUnitsGhostFields`, owned by `obj_fields::GhostObj`), of a unit's, a class's or a tile node's, answered here
//! before the C++ host is asked (ghost_body.rs `Game`); their cases left the C++. `ghost` the ghost, `a` an object,
//! `b` and `c` values.
#![cfg(not(test))]
// `c_long` is 32 bits on Windows and 64 elsewhere: the casts are needed there
#![allow(clippy::unnecessary_cast)]

use crate::units::ghost_body::*;
use crate::units::ghost_make::*;
use crate::units::ghost_more::*;
use crate::units::obj_fields::{with_ghost, with_ghost_mut};
use crate::world::view::{ClassView, WorldRead, WorldView};

/// The ghost host's statement `op` when it is a plain one (None for the C++ host's).
pub(crate) fn ghost_view(op: i32, ghost: u64, a: u64, b: i64, c: i64) -> Option<i64> {
    // Pure safe arms (no WorldRead needed)
    match op {
        EE_UNITS_GHOST_FACING_QUARTER => {
            return Some(i64::from(crate::units::ucn_noted::ee_units_ucn_facing(2, b as i32 as i32, c as i32 as i32)));
        }
        EE_UNITS_GHOST_NODE_UNIT => return Some(crate::world::map::tile_cursor::unit(a) as i64),
        EE_UNITS_GHOST_NODE_NEXT => return Some(crate::world::map::tile_cursor::next(a) as i64),
        EE_UNITS_GHOST_CLASS_AT => {
            return Some(crate::world::unit_class::class_handle_at(b as usize).unwrap_or(0) as i64);
        }
        EE_UNITS_GHOST_TILES_SIZE => return Some(crate::units::ghost_make::game::wall_plan_len() as i64),
        EE_UNITS_GHOST_TILES_AT => {
            return Some(crate::units::ghost_make::game::wall_plan_tile(b as usize, usize::from(c != 0)) as i64);
        }
        EE_UNITS_GHOST_CORNER_AT => return Some(crate::units::ghost_make::game::wall_plan_corner(b as usize) as i64),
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
        // the ghost crosses the answer as its id (`to_raw`, 0 past the end)
        EE_UNITS_GHOST_GHOST_AT => return Some(crate::app::ghosts::at(b as usize).map_or(0, |g| g.to_raw() as i64)),
        EE_UNITS_GHOST_M_SHUTTING_DOWN => {
            return Some(i64::from(ee_base::util::system::ee_util_shutdown_in_progress()))
        }
        // units round 15 (fork D): the dock and facing bodies over the ghost's tile
        EE_UNITS_GHOST_DOCK_FACING => {
            let (x, y) = with_ghost(ghost, |g| (g.fields.mTileX, g.fields.mTileY))?;
            return Some(i64::from(crate::units::ucn_noted::ee_units_ucn_facing(0, x as i32, y as i32)));
        }
        EE_UNITS_GHOST_SPACE_DOCK_YAW | EE_UNITS_GHOST_SPACE_DOCK_SITE_OPEN => {
            use crate::units::uu_cloak::*;
            let (x, y, player) =
                with_ghost(ghost, |g| (g.fields.mTileX as i64, g.fields.mTileY as i64, g.fields.mPlayer.raw() as u64))?;
            return Some(if op == EE_UNITS_GHOST_SPACE_DOCK_YAW {
                i64::from(game::ee_units_ck_body(EE_UNITS_CK_DO_SPACE_DOCK_YAW, 0, 0, x, y) as u32)
            } else {
                i64::from(game::ee_units_ck_body(EE_UNITS_CK_DO_SPACE_DOCK_SITE_OPEN, player, 0, x, y) != 0)
            });
        }
        EE_UNITS_GHOST_TILE_X => return with_ghost(ghost, |g| g.fields.mTileX as i64),
        EE_UNITS_GHOST_TILE_Y => return with_ghost(ghost, |g| g.fields.mTileY as i64),
        EE_UNITS_GHOST_SET_TILE_X => {
            with_ghost_mut(ghost, |g| g.fields.mTileX = b as i32)?;
            return Some(0);
        }
        EE_UNITS_GHOST_SET_TILE_Y => {
            with_ghost_mut(ghost, |g| g.fields.mTileY = b as i32)?;
            return Some(0);
        }
        EE_UNITS_GHOST_SET_HEIGHT => {
            with_ghost_mut(ghost, |g| g.fields.mHeights[b as usize] = f32::from_bits(c as u32))?;
            return Some(0);
        }
        EE_UNITS_GHOST_SET_FOOTPRINT => {
            with_ghost_mut(ghost, |g| g.fields.mFootprint[b as usize][c as usize] = a != 0)?;
            return Some(0);
        }
        EE_UNITS_GHOST_SET_CAN_PLACE => {
            with_ghost_mut(ghost, |g| g.fields.mCanPlace = b != 0)?;
            return Some(0);
        }
        EE_UNITS_GHOST_CAN_PLACE => return with_ghost(ghost, |g| i64::from(g.fields.mCanPlace)),
        EE_UNITS_GHOST_FOOTPRINT_FROM_CAN_PLACE => {
            with_ghost_mut(ghost, |g| g.fields.mFootprint[0][0] = g.fields.mCanPlace)?;
            return Some(0);
        }
        EE_UNITS_GHOST_M_SET_PLAYER => {
            with_ghost_mut(ghost, |g| {
                g.fields.mPlayer = crate::units::player_objects::HumanPlayerHandle::from_raw(b as usize)
            })?;
            return Some(0);
        }
        EE_UNITS_GHOST_M_SET_CLASS => {
            let cid = if b == 0 {
                None
            } else {
                crate::world::game_hooks::with_world(|w| w.unit_classes().id_of_handle(b as u64))
            };
            with_ghost_mut(ghost, |g| g.fields.mUnitClass = cid)?;
            return Some(0);
        }
        EE_UNITS_GHOST_M_SET_NO_MEDIA => {
            with_ghost_mut(ghost, |g| g.fields.mNoMedia = b != 0)?;
            return Some(0);
        }
        EE_UNITS_GHOST_M_NO_MEDIA => return with_ghost(ghost, |g| i64::from(g.fields.mNoMedia)),
        EE_UNITS_GHOST_M_SET_FRAME => {
            with_ghost_mut(ghost, |g| g.fields.mFrame = b as i32)?;
            return Some(0);
        }
        EE_UNITS_GHOST_M_SET_ANIMATION_INDEX => {
            with_ghost_mut(ghost, |g| g.fields.mAnimation = b as i32)?;
            return Some(0);
        }
        EE_UNITS_GHOST_M_CLEAR_FOOTPRINT => {
            with_ghost_mut(ghost, |g| g.fields.mFootprint = [[false; 12]; 12])?;
            return Some(0);
        }
        EE_UNITS_GHOST_M_CLEAR_HEIGHTS => {
            with_ghost_mut(ghost, |g| g.fields.mHeights = [0.0; 144])?;
            return Some(0);
        }
        _ => {}
    }

    let t = WorldRead::begin();
    let o = || crate::units::rec::unit_view(&t, a);
    let oc = || ClassView::of(&t, a);
    let gc = || {
        let cid = with_ghost(ghost, |g| g.fields.mUnitClass)??;
        let cls =
            crate::world::game_hooks::with_world(|w| w.class(cid).map(crate::world::unit_class::UnitClass::as_handle))?;
        ClassView::of(&t, cls)
    };
    Some(match op {
        EE_UNITS_GHOST_UNIT_TYPE => gc()?.unit_type() as i32 as i64,
        // units round 22 (were the C++ host's): EEGetFarmType(player a)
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
        EE_UNITS_GHOST_CATEGORY => gc()?.category() as i64,
        EE_UNITS_GHOST_TILE_SIZE => gc()?.tile_size(),
        EE_UNITS_GHOST_IS_COMPLEX => gc()?.unit_class().fields.mIsComplex as i64,
        EE_UNITS_GHOST_SET_OVERLAP_SET => {
            let set = oc()?.unit_class().fields.mOverlapUnitSet;
            with_ghost_mut(ghost, |g| g.fields.mUnitSet = set)?;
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
            let player = with_ghost(ghost, |g| g.fields.mPlayer.raw() as u64)?;
            let unit_type = gc()?.unit_type() as i32 as i32;
            i64::from(crate::units::uu_ffi::ee_units_uu_is_tile_unblocked(player, unit_type, tile))
        }
        _ => return None,
    })
}
