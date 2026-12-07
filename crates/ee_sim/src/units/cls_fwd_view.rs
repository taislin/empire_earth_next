//! The class bodies' host's statements that were one call of a unit, class, goal or continent manager member whose
//! inline body is one call of a Rust entry point (the units' lane, round 17, fork B): `ee_units_cls_host`'s
//! (EEUnitClass.cpp, its movement statements `EEUnitClassMoveOp`) answered here with the entry point the member
//! called, before the C++ host is asked; their cases left the switches. As the members: a `long` truncated, an
//! `unsigned long` zero-extended, a bool 0 or 1, `CreateUnit`'s tile x and y in one word.

#![cfg(not(test))]
// `c_long` is 32 bits on Windows and 64 elsewhere: the casts are needed there
#![allow(clippy::unnecessary_cast)]

use crate::units::cls_carrier_host::EE_UNITS_CLS_CR_HEIGHT_AT;
use crate::units::cls_host::*;
use crate::units::cls_level_host::EE_UNITS_CLS_LV_CREATE_UNIT;
use crate::units::cls_move_host::*;

fn long(v: i64) -> i64 {
    v as i32 as i64
}

/// The answer of the class bodies' host's statement `op` when its member's body is Rust (None: the C++ host's).
///
/// # Safety
/// As the host's: `a` the unit (or the area id), `b` the goal, class or other object, `io` the operation's values.
pub(crate) fn cls_fwd(op: i32, a: u64, b: u64, c: i64, d: i64, io: &mut EeUnitsClsIo) -> Option<i64> {
    // SAFETY: the host's contract: each statement calls the member's Rust body on live objects, as its C++ did
    unsafe {
        Some(match op {
            // `EEGetPursuerOf(inUnit)` (uu_search.rs)
            EE_UNITS_CLS_MV_PURSUER => crate::units::uu_search::game::ee_units_sr_pursuer_of(a) as i64,
            // `io->p[0] = inUnit's maximum (c 0) or maximum angular (c 1) velocity` (pm_flight.rs)
            EE_UNITS_CLS_MV_MAX_VELOCITY => {
                use crate::units::pm_flight::{EE_UNITS_PM_RATE_MAX_ANGULAR_VELOCITY, EE_UNITS_PM_RATE_MAX_VELOCITY};
                let which = if c != 0 { EE_UNITS_PM_RATE_MAX_ANGULAR_VELOCITY } else { EE_UNITS_PM_RATE_MAX_VELOCITY };
                io.p[0] = crate::units::pm_flight::unit_rate(a, which);
                0
            }
            // `inUnit->mLastAttacker->Dereference()`
            EE_UNITS_CLS_MV_DEREFERENCE_LAST_ATTACKER => {
                let attacker = crate::units::rec::with_units(|units| {
                    units.get_by_handle(a).map(|u| units.handle_of_opt(u.complex.mLastAttacker))
                })?;
                crate::units::cu_fwd_view::unit_dereference(attacker);
                0
            }
            // `(unsigned char)theGoal->Location().group_path_state`
            EE_UNITS_CLS_MV_GROUP_PATH_STATE => {
                i64::from(crate::units::goal_calls::ee_units_location_goal_of(b).group_path_state)
            }
            // `(unsigned long)theGoal->Attack().sidestep`
            EE_UNITS_CLS_MV_SIDESTEP => crate::combat::goal_attack::ee_combat_attack_of(b).sidestep as u32 as i64,
            // `io->f = inUnit->DistanceSquared3D(p)`
            EE_UNITS_CLS_MV_DISTANCE_3D => {
                let w = crate::units::uc_rest::EE_UNITS_UC_DO_R_DISTANCE_3D;
                let [x, y, z] = io.p;
                let unit = a as usize as *mut std::ffi::c_void;
                io.f = crate::units::uc_rest::game::ee_units_uc_rest_f(w, std::ptr::null_mut(), unit, 0, x, y, z);
                0
            }
            // `io->f = class b->GetHeightAt(inUnit, p)`
            EE_UNITS_CLS_CR_HEIGHT_AT => {
                io.f = crate::units::ucn_noted::ee_units_ucn_height_at(b, a, io.p[0], io.p[1], io.p[2]);
                0
            }
            // `class b->CreateUnit(c, d, io->a, io->b != 0, inUnit)->mComplexUnit`
            EE_UNITS_CLS_LV_CREATE_UNIT => {
                let tile = (long(c) as u32 as u64 | ((long(d) as u32 as u64) << 32)) as i64;
                let unit = crate::units::uc_fwd_view::create_unit(b, a, tile, long(io.a), io.b != 0);
                crate::units::uc_fwd_view::complex_of(unit)
            }
            // `p = goal b->GetGroundTarget()`
            EE_UNITS_CLS_R_GROUND_TARGET => {
                let t = crate::combat::goal_objects::ee_combat_ground_target_point(b);
                io.p = [t.x, t.y, t.z];
                0
            }
            // `goal b->GetExploreTileCenter(p)`
            EE_UNITS_CLS_R_EXPLORE_CENTER => {
                let w = crate::units::rust_goal::EE_UNITS_GOAL_EXPLORE_TILE;
                crate::units::goal_calls::ee_units_goal_explore_center(w, b as usize as *const _, &mut io.p);
                0
            }
            // `gContinentManager.IsNextToArea(c, d, (unsigned short)a)`
            EE_UNITS_CLS_NEXT_TO_AREA => {
                let r = crate::astar::world_view::cm_ptr();
                if r.is_null() {
                    return None;
                }
                i64::from(crate::astar::cm_queries::is_next_to_area(&*r, c as i32, d as i32, a as u16))
            }
            _ => return None,
        })
    }
}
