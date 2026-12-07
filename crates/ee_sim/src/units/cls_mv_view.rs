//! The class bodies' plain statements of `EEUnitClassMoveOp` (EEUnitClass.cpp; the units' lane, round 13): each
//! `EE_UNITS_CLS_MV_*`, `_CR_*`, `_LV_*`, `_ST_*` and `_R_*` statement that reads or stores one member of a Rust
//! record or layout entry (the unit's, its goal's, its player's air traffic, its tile's, the world's), or calls a
//! Rust function, answered over the world views before [`ClsGame::call`](super::cls_host::ClsGame) asks the C++
//! host; their cases left the C++ switch. `a` is the unit, `b` an object (a goal, a unit, a tile).

#![cfg(not(test))]
// `c_long` is 32 bits on Windows and 64 elsewhere: the casts are needed there
#![allow(clippy::unnecessary_cast)]

use crate::units::cls_carrier_host::*;
use crate::units::cls_host::*;
use crate::units::cls_level_host::*;
use crate::units::cls_move_host::*;
use crate::units::cls_status_host::*;
use crate::units::goal_obj::{goal_add_path_attempts_in, goal_b1c_in, goal_b1d_in, goal_kind_at_in};
use crate::units::uc_view::air_traffic;
use crate::world::view::{WorldRead, WorldView};

/// `kResourceWood`
const RESOURCE_WOOD: u64 = 3;

/// The statement `op` when it is a plain one; None for the C++ host's.
pub(crate) fn cls_mv_view(op: i32, a: u64, b: u64, c: i64, d: i64, io: &mut EeUnitsClsIo) -> Option<i64> {
    let point = |p: [f32; 3]| ee_base::math::types::Ge3DPoint { x: p[0], y: p[1], z: p[2] };
    if matches!(
        op,
        EE_UNITS_CLS_MV_CONTACT_DIFFERS
            | EE_UNITS_CLS_MV_INITIAL_CONTACT
            | EE_UNITS_CLS_CR_SET_ORIENTATION
            | EE_UNITS_CLS_MV_BLOCKING_UNIT
            | EE_UNITS_CLS_MV_CLEAR_LAST_ATTACKER
            | EE_UNITS_CLS_MV_BOUNDED
            | EE_UNITS_CLS_MV_PUSH_BOUNDED
            | EE_UNITS_CLS_MV_GOAL_FLAG
            | EE_UNITS_CLS_MV_GOAL_B1D
            | EE_UNITS_CLS_MV_PATH_ATTEMPTS
            | EE_UNITS_CLS_MV_GOAL_KIND
    ) {
        return crate::world::game_hooks::with_world_mut(|w| {
            let id = w.units().id_of_handle(a);
            Some(match op {
                EE_UNITS_CLS_MV_CONTACT_DIFFERS => {
                    let loc = w.units().get(id?)?.complex.mInitialContactLocation;
                    i64::from(loc != point(io.p))
                }
                EE_UNITS_CLS_MV_INITIAL_CONTACT => {
                    w.units_mut().get_mut(id?)?.complex.mInitialContactLocation = point(io.p);
                    0
                }
                EE_UNITS_CLS_CR_SET_ORIENTATION => {
                    let o = ee_base::math::types::GeOrientation { yaw: io.p[0], pitch: io.p[1], roll: io.p[2] };
                    w.units_mut().get_mut(id?)?.complex.mOrientation = o;
                    0
                }
                EE_UNITS_CLS_MV_BLOCKING_UNIT => {
                    w.units().handle_of_opt(w.units().get(id?)?.complex.mBlockingUnit) as i64
                }
                EE_UNITS_CLS_MV_CLEAR_LAST_ATTACKER => {
                    w.units_mut().get_mut(id?)?.complex.mLastAttacker = None;
                    0
                }
                EE_UNITS_CLS_MV_BOUNDED | EE_UNITS_CLS_MV_PUSH_BOUNDED => {
                    if let Some(u) = id.and_then(|id| w.units_mut().get_mut(id)) {
                        if op == EE_UNITS_CLS_MV_BOUNDED {
                            u.complex.mBoundedPathTiles.clear();
                        } else {
                            u.complex
                                .mBoundedPathTiles
                                .push(crate::world::unit_fields::EeUnitsTilePoint { mX: io.a as i32, mY: io.b as i32 });
                        }
                    }
                    0
                }
                EE_UNITS_CLS_MV_GOAL_FLAG => i64::from(goal_b1c_in(w, b)),
                EE_UNITS_CLS_MV_GOAL_B1D => i64::from(goal_b1d_in(w, b)),
                EE_UNITS_CLS_MV_PATH_ATTEMPTS => {
                    goal_add_path_attempts_in(w, b, c as i32);
                    0
                }
                EE_UNITS_CLS_MV_GOAL_KIND => {
                    if b == 0 {
                        return None;
                    }
                    i64::from(goal_kind_at_in(w, b as usize))
                }
                _ => return None,
            })
        });
    }
    if let Some(v) = calls(op, a, b, c, d, io) {
        return Some(v);
    }
    crate::units::goal_obj::with_world_read(|t| {
        let u = || crate::units::rec::unit_view(t, a);
        let o = || crate::units::rec::unit_view(t, b);
        Some(match op {
            EE_UNITS_CLS_MV_GOAL | EE_UNITS_CLS_CR_GOAL => u()?.goal_handle() as i64,
            EE_UNITS_CLS_MV_ACTIVE_GOAL => u()?.active_goal_handle() as i64,
            EE_UNITS_CLS_MV_LAST_ATTACKER => u()?.last_attacker_handle() as i64,
            EE_UNITS_CLS_MV_RESOURCE_IS_WOOD => i64::from(o()?.resource_type() == RESOURCE_WOOD),
            EE_UNITS_CLS_CR_HAS_AIR_TRAFFIC => i64::from(air_traffic(&u()?)? != 0),
            EE_UNITS_CLS_R_ATC => air_traffic(&u()?)? as i64,
            EE_UNITS_CLS_CR_ATC_SLOTS => {
                let atc = air_traffic(&u()?)?;
                // SAFETY: the player's live air traffic state
                unsafe { (*(atc as usize as *const crate::units::atc::EeUnitsAtc)).slot_count() as u64 as i64 }
            }
            EE_UNITS_CLS_ST_CINEMATIC_INTERVAL => i64::from(WorldView::global(t)?.in_cinematic()),
            EE_UNITS_CLS_ST_CLOAKED_ENEMY => {
                let w = WorldView::global(t)?;
                let current = w.player(w.current_player_index() as usize).map_or(0, |p| p.handle());
                i64::from(crate::units::uu_ffi::ee_units_uu_cloaked_enemy(a, current))
            }
            EE_UNITS_CLS_R_HIT_POINTS_OF => o()?.hit_points(),
            EE_UNITS_CLS_R_COMPLEX_OF => o()?.complex_unit_handle() as i64,
            EE_UNITS_CLS_R_LOCATION_OF => {
                io.p = o()?.location();
                0
            }
            EE_UNITS_CLS_R_TILE_CENTER_OF => {
                let o = o()?;
                let (x, y) = o.tile_xy();
                io.p = [x as i32 as f32 + 0.5, y as i32 as f32 + 0.5, o.tile()?.height()];
                0
            }
            EE_UNITS_CLS_LV_SET_TILE_HEIGHT => {
                crate::units::rec::with_tile_mut(a, |tile| tile.set_height(io.f))?;
                0
            }
            _ => return None,
        })
    })
}

/// The statements that were one call of a unit or class member whose inline body (ee/EEUnit.h) is one call of a
/// Rust entry point: the entry point called with the arguments the member passed on (`a` the unit, `b` the other
/// unit, the class or the goal).
fn calls(op: i32, a: u64, b: u64, c: i64, d: i64, io: &mut EeUnitsClsIo) -> Option<i64> {
    use crate::units::cu_body::game::ee_units_cu_body;
    use crate::units::cu_body::*;
    use crate::units::cu_misc::*;
    use crate::units::cu_small::game::ee_units_cu_small;
    use crate::units::cu_small::*;
    use crate::units::cu_world::*;
    use crate::units::u12a_small::game::ee_units_cu_tiny;
    use crate::units::u12a_small::*;
    use crate::units::uca_air::game::run_uca;
    use crate::units::uca_air::*;
    use crate::units::uck_kinds::game::ee_units_uck_call;
    use crate::units::uck_kinds::*;
    use std::os::raw::c_void;
    let (u, o) = (a as usize as *mut c_void, b as usize as *mut c_void);
    // SAFETY: the Rust entry points the C++ members called, with the live unit and objects the body handed over,
    // as the members passed them on
    unsafe {
        match op {
            EE_UNITS_CLS_MV_IGNORE_TARGET => {
                ee_units_cu_small(EE_UNITS_CU_S_DO_IGNORE_TARGET, u, o, 0);
            }
            EE_UNITS_CLS_MV_SET_BLOCKING => {
                ee_units_cu_body(EE_UNITS_CU_DO_SET_BLOCKING_UNIT, u, b as i64, 0, 0);
            }
            EE_UNITS_CLS_MV_SET_VELOCITY => {
                // SAFETY: the live unit (its two records, as the member passed them)
                let t = WorldRead::begin();
                let v = crate::units::rec::unit_view(&t, a)?;
                crate::units::cu_inline::ee_units_cu_set_velocity(
                    &*v.fields().ptr(),
                    &mut *v.complex().ptr().cast_mut(),
                    io.f,
                );
            }
            EE_UNITS_CLS_MV_START_ACTION => {
                ee_units_cu_body(EE_UNITS_CU_DO_START_ACTION, u, c as i32 as i64, 0, 0);
            }
            EE_UNITS_CLS_MV_ACTION_CHANGED => {
                ee_units_uck_call(EE_UNITS_UCK_DO_ACTION_CHANGED, o, u, 0, 0, 0, 0.0);
            }
            EE_UNITS_CLS_MV_UPDATE_WATER_STATE => {
                ee_units_cu_body(EE_UNITS_CU_DO_UPDATE_WATER_STATE, u, 1, 0, 0);
            }
            EE_UNITS_CLS_CR_ROUTE_DOCK => crate::units::ucn_noted::ee_units_ucn_route_dock_waypoint(b, a),
            EE_UNITS_CLS_CR_CLEAR_GOAL_QUEUE => {
                ee_units_cu_body(EE_UNITS_CU_DO_CLEAR_GOAL_QUEUE, u, 0, 0, 0);
            }
            EE_UNITS_CLS_CR_SET_GOAL => crate::units::goals::ee_units_unit_set_goal(a, b, false, 0),
            EE_UNITS_CLS_R_SET_GOAL_KEEP => crate::units::goals::ee_units_unit_set_goal(a, b, c != 0, 0),
            EE_UNITS_CLS_CR_KILL => {
                ee_units_cu_body(EE_UNITS_CU_DO_KILL, u, 1, 0, 0);
            }
            EE_UNITS_CLS_CR_HOME_FIRST_SLOT => {
                let t = WorldRead::begin();
                let atc = air_traffic(&crate::units::rec::unit_view(&t, a)?)?;
                drop(t);
                let airport = (*(atc as usize as *const crate::units::atc::EeUnitsAtc)).slot_airport(0);
                ee_units_cu_body(EE_UNITS_CU_DO_SET_HOME_BASE, u, airport as usize as i64, 0, 0);
            }
            EE_UNITS_CLS_LV_LINK_PART => {
                ee_units_cu_body(EE_UNITS_CU_DO_LINK_PART, u, b as i64, 0, 0);
            }
            EE_UNITS_CLS_ST_CHAIN => crate::units::player_rest::game::ee_units_cloak_chain(a, 0, d != 0),
            EE_UNITS_CLS_ST_CLOAKED_CHAIN => crate::units::player_rest::game::ee_units_cloak_chain(a, 1, d != 0),
            EE_UNITS_CLS_ST_OPACITY_CHAIN => {
                let mut f = [io.f, 0.0, 0.0];
                run_uca(EE_UNITS_UCA_DO_OPACITY_CHAIN, (0, a), &mut f);
            }
            EE_UNITS_CLS_ST_CLOAK_DETECTION => ee_units_st_cloak_detection(b, a),
            EE_UNITS_CLS_ST_HAS_AREA_CLOAK => {
                let has = ee_units_cu_tiny(EE_UNITS_CU_T_DO_HAS_EFFECT, u, std::ptr::null(), 8, 0, 0.0, 0.0, 0.0);
                return Some(i64::from(has != 0));
            }
            _ => return None,
        }
    }
    Some(0)
}
