//! EEFOFindNewTargetNearOldTarget.cpp's hosts' statements that were one call of a unit, class or continent manager
//! member whose inline body is one call of a Rust entry point (the units' lane, round 17, fork B): the searches'
//! (`ee_units_sr_host`), the line of fire's (`ee_units_lf_host`) and the unit bodies' (`ee_units_ub_host`) answered
//! here with the entry point the member called, before the C++ host is asked; their cases left the switches. As the
//! members: a `long` truncated, a bool 0 or 1, `CreateUnit`'s tile x and y in one word, the transformation's x and y
//! (its last column) for `SetTransformation`.

#![cfg(not(test))]
// `c_long` is 32 bits on Windows and 64 elsewhere: the casts are needed there
#![allow(clippy::unnecessary_cast)]

use std::ffi::c_void;
use std::ptr::null_mut;

use crate::units::uai_fwd_view::{action_changed, class_of, start_action};
use crate::units::uc_is::{ee_units_uc_is, EE_UNITS_UC_IS_CRUSADER, EE_UNITS_UC_IS_PRIEST};
use crate::units::uu_body::*;
use crate::units::uu_search::EE_UNITS_SR_CLASS_PRIEST;

fn p(h: u64) -> *mut c_void {
    h as usize as *mut c_void
}

fn long(v: i64) -> i64 {
    v as i32 as i64
}

/// The answer of the searches' host's statement `op` when its member's body is Rust (None: the C++ host's).
pub(crate) fn sr_fwd(op: i32, a: u64) -> Option<i64> {
    Some(match op {
        EE_UNITS_SR_CLASS_PRIEST => i64::from(ee_units_uc_is(a, EE_UNITS_UC_IS_PRIEST)),
        _ => return None,
    })
}

/// The answer of the unit bodies' host's statement `op` when its member's body is Rust (None: the C++ host's).
///
/// # Safety
/// As the host's: `a` and `b` live units, classes or a transformation, as each statement names them.
pub(crate) fn ub_fwd(op: i32, a: u64, b: u64, c: i64, d: i64, e: i64) -> Option<i64> {
    use crate::units::cu_body::game::ee_units_cu_body;
    use crate::units::eu_body::game::ee_units_eu_body;
    // SAFETY: the host's contract: each statement calls the member's Rust body on live objects, as its C++ did
    unsafe {
        Some(match op {
            EE_UNITS_UB_BUILD_QUEUE_CLEAR => {
                crate::units::rec::with_unit_mut(a, |u| u.complex.mBuildQueue.clear());
                0
            }
            EE_UNITS_UB_IS_CRUSADER => i64::from(ee_units_uc_is(a, EE_UNITS_UC_IS_CRUSADER)),
            EE_UNITS_UB_IS_PRIEST => i64::from(ee_units_uc_is(a, EE_UNITS_UC_IS_PRIEST)),
            EE_UNITS_UB_START_ACTION => start_action(a, c),
            // `a->GetUnitClass()->GateReplaced(a, b)`
            EE_UNITS_UB_GATE_REPLACED => {
                let row = crate::units::cls_dispatch::EE_UNITS_BODY_GATE_REPLACED;
                crate::units::uck_dispatch::game::ee_units_uck_dispatch(
                    row,
                    p(class_of(a)),
                    null_mut(),
                    a,
                    b as i64,
                    0,
                    null_mut(),
                );
                0
            }
            EE_UNITS_UB_ACTION_CHANGED => action_changed(a, b),
            // `class a->CreateUnit(c, d, e, b != 0, NULL)`
            EE_UNITS_UB_CREATE_UNIT => {
                let tile = (long(c) as u32 as u64 | ((long(d) as u32 as u64) << 32)) as i64;
                crate::units::uc_fwd_view::create_unit(a, 0, tile, long(e), b != 0)
            }
            EE_UNITS_UB_SET_BUILT => {
                ee_units_cu_body(crate::units::cu_body::EE_UNITS_CU_DO_SET_BUILT, p(a), long(c), long(d), long(e));
                0
            }
            EE_UNITS_UB_SET_HIT_POINTS => {
                ee_units_eu_body(crate::units::eu_body::EE_UNITS_EU_DO_SET_HIT_POINTS, p(a), long(c), 0, 0);
                0
            }
            // `gate class a->GetLastLinked(b)`
            EE_UNITS_UB_LAST_LINKED => {
                let w = crate::units::uc_rest::EE_UNITS_UC_DO_R_LAST_LINKED;
                crate::units::uc_rest::game::call(w, (a, 0), (b, 0, 0))
            }
            // `a->SetTransformation(*b, true)`
            EE_UNITS_UB_SET_TRANSFORMATION => {
                let m = &*(b as usize as *const [[f32; 4]; 4]);
                let w = crate::units::u12a_small::EE_UNITS_CU_T_DO_SET_TRANSFORMATION;
                let t = b as usize as *const c_void;
                crate::units::u12a_small::game::ee_units_cu_tiny(w, p(a), t, 1, 0, m[0][3], m[1][3], 0.0);
                0
            }
            EE_UNITS_UB_MOVE_TO => {
                ee_units_eu_body(crate::units::eu_body::EE_UNITS_EU_DO_MOVE_TO, p(a), long(c), long(d), 1);
                0
            }
            _ => return None,
        })
    }
}
