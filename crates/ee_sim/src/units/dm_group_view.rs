//! Plain doppelganger and active-group operations over the world and unit records.
#![cfg(not(test))]
// `c_long` is 32 bits on Windows and 64 elsewhere: the casts are needed there
#![allow(clippy::unnecessary_cast)]

use crate::world::view::WorldView;
use std::os::raw::c_void;

fn p(h: u64) -> *mut c_void {
    h as usize as *mut c_void
}

/// `kResourceAny`
const RESOURCE_ANY: u64 = 1;

/// `EEComplexUnit::CanTake(cargo, kind)`: the unit takes any resource or this one.
fn can_take(resource_type: u64, kind: i64) -> i64 {
    i64::from(resource_type == RESOURCE_ANY || resource_type == kind as u32 as u64)
}

fn cu_body(what: i32, unit: u64, a: i64, b: i64, c: i64) -> i64 {
    crate::units::cu_body::game::run_body(what, unit, (a, b, c))
}

/// The doppelganger `a`'s record statements (units round 15: `EeUnitsDopFields`) and its unit's record reads.
fn dop_plain(op: i32, a: u64, b: i64) -> Option<i64> {
    use crate::units::dm_body::*;
    use crate::units::dm_dop::*;
    use crate::units::obj_fields::doppelganger_id;
    use crate::units::rec;
    match op {
        EE_UNITS_DM_DG_SET_UNIT | EE_UNITS_DM_DG_SET_PLAYER | EE_UNITS_DM_DG_SET_TILE => {
            let id = doppelganger_id(a)?;
            crate::world::game_hooks::with_world_mut(|w| {
                match op {
                    EE_UNITS_DM_DG_SET_UNIT => {
                        w.doppelganger_mut(id)?.base.mUnit =
                            crate::units::player_objects::UnitPtrHandle::from_raw(b as usize);
                    }
                    EE_UNITS_DM_DG_SET_PLAYER => {
                        w.doppelganger_mut(id)?.base.mPlayer =
                            crate::units::player_objects::HumanPlayerHandle::from_raw(b as usize);
                    }
                    _ => {
                        let index = if b == 0 { None } else { w.map().and_then(|m| m.array_index_of_handle(b as u64)) };
                        w.doppelganger_mut(id)?.base.mTile = index;
                    }
                }
                Some(0)
            })
        }
        // The doppelganger can outlive its unit. Its own fields still resolve
        // then, while missing unit fields read as zero and unknown classes
        // fall through to the host.
        EE_UNITS_DM_DOPPELGANGER_PLAYER
        | EE_UNITS_DM_DOPPELGANGER_UNIT
        | EE_UNITS_DM_DOPPELGANGER_TILE
        | EE_UNITS_DM_COMPLEX_TILE
        | EE_UNITS_DM_DOPPELGANGER_TILE_SIZE
        | EE_UNITS_DM_DOPPELGANGER_UNIT_TYPE
        | EE_UNITS_DM_DOPPELGANGER_FACING
        | EE_UNITS_DM_DOPPELGANGER_GET_PLAYER
        | EE_UNITS_DM_DG_UNIT_ID
        | EE_UNITS_DM_DG_IS_VALID => crate::world::game_hooks::with_world(|w| {
            let dop = doppelganger_id(a).and_then(|id| w.doppelganger(id));
            let unit = || rec::unit_in(w, dop?.base.mUnit.raw() as u64);
            Some(match op {
                EE_UNITS_DM_DOPPELGANGER_PLAYER => dop?.base.mPlayer.raw() as i64,
                EE_UNITS_DM_DOPPELGANGER_UNIT => dop?.base.mUnit.raw() as i64,
                EE_UNITS_DM_DOPPELGANGER_TILE => {
                    let tile = dop?.base.mTile.and_then(|i| w.map()?.tile_by_array_index(i as usize));
                    tile.map_or(0, |t| t.as_handle() as i64)
                }
                EE_UNITS_DM_COMPLEX_TILE => (if b == 0 { dop?.complex.mTileX } else { dop?.complex.mTileY }) as i64,
                EE_UNITS_DM_DOPPELGANGER_TILE_SIZE => w.class(unit()?.unit.mUnitClass?)?.fields.mTileSize as i64,
                EE_UNITS_DM_DOPPELGANGER_UNIT_TYPE => w.class(unit()?.unit.mUnitClass?)?.fields.mUnitType as i64,
                EE_UNITS_DM_DOPPELGANGER_FACING => {
                    unit().and_then(|u| w.units().get(u.unit.mComplexUnit?)).map_or(0, |c| c.complex.mFacing as i64)
                }
                EE_UNITS_DM_DOPPELGANGER_GET_PLAYER => {
                    unit().and_then(|u| u.rts.mPlayer).map_or(0, |pid| w.player_handle(pid) as i64)
                }
                EE_UNITS_DM_DG_UNIT_ID => unit().map_or(0, |u| u.rts.mUnitID as i64),
                _ => i64::from(unit().is_some_and(|u| u.rts.mIsValid)),
            })
        }),
        _ => None,
    }
}

/// `ee_units_dm_host`'s statement `op` (`a` a tile, a unit, a player or a tile node; `b`, `c` values).
pub(crate) fn dm_plain(op: i32, a: u64, b: i64, c: i64) -> Option<i64> {
    use crate::units::dm_body::*;
    if let Some(v) = dop_plain(op, a, b) {
        return Some(v);
    }
    if matches!(op, EE_UNITS_DM_PLAYER_ID | EE_UNITS_DM_SAVES_VIS_MAP | EE_UNITS_DM_TILE_VISIBILITY) {
        return crate::world::game_hooks::with_world(|w| match op {
            EE_UNITS_DM_PLAYER_ID => {
                w.player_id_of_addr(a as usize).and_then(|id| w.player(id)).map(|p| i64::from(p.raw_id()))
            }
            EE_UNITS_DM_SAVES_VIS_MAP => {
                w.player_id_of_addr(a as usize).and_then(|id| w.player(id)).map(|p| i64::from(p.rts.mSaveVisMap))
            }
            _ => {
                let m = w.map()?;
                let idx = m.array_index_of_handle(a)?;
                let tl = m.tile_by_array_index(idx as usize)?;
                Some(i64::from(tl.visibility(b as u32 as usize)))
            }
        });
    }
    crate::units::goal_obj::with_world_read(|t| {
        let u = || crate::units::rec::unit_view(t, a);
        let w = || WorldView::global(t);
        Some(match op {
            EE_UNITS_DM_PLAYER_AT => w()?.player(b as usize).map_or(0, |q| q.handle() as i64),
            EE_UNITS_DM_IS_CURRENT => {
                let w = w()?;
                i64::from(w.player(w.current_player_index() as usize).map_or(0, |q| q.handle()) == a)
            }
            EE_UNITS_DM_UNIT_TYPE => u()?.class()?.unit_type() as i64,
            EE_UNITS_DM_CLASS_FLAG => {
                let k = &u()?.class()?.unit_class().fields;
                i64::from(if b == 0 { k.mIsFlare } else { k.mIsBoobyTrap })
            }
            EE_UNITS_DM_CATEGORY => u()?.class()?.category() as i64,
            EE_UNITS_DM_FAMILY => u()?.class()?.family() as i64,
            EE_UNITS_DM_HIT_POINTS => u()?.hit_points(),
            EE_UNITS_DM_UNIT_PLAYER | EE_UNITS_DM_GET_PLAYER => u()?.player().map_or(0, |q| q.handle() as i64),
            EE_UNITS_DM_UNIT_TILE => u()?.tile().map_or(0, |k| k.handle() as i64),
            EE_UNITS_DM_UNIT_COMPLEX => u()?.complex_unit_handle() as i64,
            EE_UNITS_DM_PREVIOUS_PART => u()?.previous_part_handle() as i64,
            EE_UNITS_DM_NEXT_PART => u()?.next_part_handle() as i64,
            EE_UNITS_DM_HAS_SCALE => i64::from(u()?.class()?.unit_class().fields.mScale != 0.0),
            EE_UNITS_DM_UNIT_TILE_SIZE => u()?.class()?.tile_size(),
            EE_UNITS_DM_UNIT_TILE_XY => {
                let (x, y) = u()?.tile_xy();
                if b == 0 {
                    x
                } else {
                    y
                }
            }
            EE_UNITS_DM_IS_CLOAKED => {
                let u = u()?;
                i64::from(u.cloakable() && u.cloaked())
            }
            EE_UNITS_DM_IS_CLOAKABLE => i64::from(u()?.complex_unit()?.cloakable()),
            EE_UNITS_DM_HAS_MAP => i64::from(w()?.map().is_some()),
            EE_UNITS_DM_MAP_SIZE => w()?.map()?.size(),
            EE_UNITS_DM_MAP_TILE => w()?.map()?.tile(b as i32 as i64, c as i32 as i64).map_or(0, |k| k.handle() as i64),
            _ => return None,
        })
    })
}

/// `ee_units_ag_host`'s statement `op` (`a` the unit, `b` a goal or a unit, `c` a value).
pub(crate) fn ag_plain(op: i32, a: u64, b: u64, c: i64) -> Option<i64> {
    use crate::units::ag_host::*;
    use crate::units::cu_body::*;
    use crate::units::cu_life::*;
    use crate::units::cu_misc::*;
    Some(match op {
        // units round 15 (fork D): the squadron goals' bodies (a the unit, b the goal)
        EE_UNITS_AG_QUEUE_SQUADRON | EE_UNITS_AG_SET_SQUADRON => {
            use crate::units::cu_world::{EE_UNITS_CU_DO_QUEUE_SQUADRON_GOALS, EE_UNITS_CU_DO_SET_SQUADRON_GOALS};
            let what = if op == EE_UNITS_AG_QUEUE_SQUADRON {
                EE_UNITS_CU_DO_QUEUE_SQUADRON_GOALS
            } else {
                EE_UNITS_CU_DO_SET_SQUADRON_GOALS
            };
            cu_body(what, a, b as i64, i64::from(c != 0), 0);
            0
        }
        EE_UNITS_AG_CLEAR_QUEUE => {
            cu_body(EE_UNITS_CU_DO_CLEAR_GOAL_QUEUE, a, c as u32 as i64, 0, 0);
            0
        }
        EE_UNITS_AG_CLEAR_GOALS => {
            cu_body(EE_UNITS_CU_DO_CLEAR_GOALS, a, c as i32 as i64, 0, 0);
            0
        }
        EE_UNITS_AG_SET_GOAL => {
            crate::units::goals::ee_units_unit_set_goal(a, b, false, c as i32 as i32);
            0
        }
        EE_UNITS_AG_CLEAR_GATHERED => {
            cu_body(EE_UNITS_CU_DO_SET_GATHERED_RESOURCE, a, 0, 0, 0);
            0
        }
        // `CanTake` asks the unit's own resource type (the cargo is not read)
        EE_UNITS_AG_CAN_TAKE => {
            let r = crate::units::rec::with_unit(a, |u| u.unit.mResourceType as u64)?;
            can_take(r, c)
        }
        EE_UNITS_AG_REFRESH_GOALS => {
            crate::units::goals::ee_units_unit_refresh_goals(a);
            0
        }
        EE_UNITS_AG_REFRESH_ACTIVE_GOAL => {
            crate::units::goals::ee_units_unit_refresh_active_goal(a);
            0
        }
        EE_UNITS_AG_START_ACTION => {
            cu_body(EE_UNITS_CU_DO_START_ACTION, a, c as i32 as i64, 0, 0);
            0
        }
        EE_UNITS_AG_ACTION_CHANGED => {
            let class = crate::units::rec::unit_class_handle(a);
            if class == 0 {
                return None;
            }
            let w = crate::units::uck_kinds::EE_UNITS_UCK_DO_ACTION_CHANGED;
            // SAFETY: the member's call on the live unit and its class
            crate::units::uck_kinds::game::ee_units_uck_call(w, p(class), p(a), 0, 0, 0, 0.0);
            0
        }
        EE_UNITS_AG_POWER => crate::units::rec::with_unit(a, |u| u.complex.mPower as i64)?,
        _ => return None,
    })
}
