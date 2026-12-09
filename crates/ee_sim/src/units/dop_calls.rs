//! The doppelgangers' calls without their vtable (units round 19, class families): `EEDoppelganger` and
//! `EEComplexDoppelganger` had 18 virtuals (17 overridden), with `FSRestorable`'s three. The lifecycle ones (Load,
//! Save, RepairPointers, both Initializes, Clear) are plain members of `EEDoppelganger` (ee/EEDoppelganger.h) calling
//! [`ee_units_dop_call`], which matches the record's kind tag (`EeUnitsDopFields::mIsComplex`) and runs the class's
//! Rust body (dm_dop.rs for a simple doppelganger; dop_file.rs and dop_more.rs for a complex one), as the vtable
//! chose it. The getters test the tag over the records in C++ (ee/EEComplexDoppelganger.h). The game state repairs a
//! loaded doppelganger through this call (ee_game gamecpp state.rs), no longer as an `FSRestorable`.

#![cfg(not(test))]

use std::os::raw::c_void;
use std::ptr::null_mut;

use crate::units::dm_dop::game::ee_units_dm_dop;
use crate::units::dm_dop::{
    EE_UNITS_DM_DG_DO_CLEAR, EE_UNITS_DM_DG_DO_INITIALIZE, EE_UNITS_DM_DG_DO_INITIALIZE_COPY, EE_UNITS_DM_DG_DO_LOAD,
    EE_UNITS_DM_DG_DO_REPAIR_POINTERS, EE_UNITS_DM_DG_DO_SAVE,
};
use crate::units::dop_file::game::ee_units_dop_body;
use crate::units::dop_file::{
    EE_UNITS_DOP_DO_INITIALIZE, EE_UNITS_DOP_DO_INITIALIZE_COPY, EE_UNITS_DOP_DO_LOAD, EE_UNITS_DOP_DO_SAVE,
};
use crate::units::dop_more::game::ee_units_dop_more;
use crate::units::dop_more::{EE_UNITS_DOPX_DO_CLEAR, EE_UNITS_DOPX_DO_REPAIR_POINTERS};
use crate::units::obj_fields::EeUnitsDopFields;

/// `Load(b, c, *a)` (`a` the `FSFile*`, `b`, `c` the versions)
pub const EE_UNITS_DC_LOAD: i32 = 1;
/// `Save(b, c, *a)`
pub const EE_UNITS_DC_SAVE: i32 = 2;
/// `RepairPointers(b, c)`
pub const EE_UNITS_DC_REPAIR_POINTERS: i32 = 3;
/// `Initialize(EEUnit* a, EEPlayer* b, RTSTile* c)`
pub const EE_UNITS_DC_INITIALIZE: i32 = 4;
/// `Initialize(EEDoppelganger* a, EEPlayer* b, RTSTile* c)`
pub const EE_UNITS_DC_INITIALIZE_COPY: i32 = 5;
/// `Clear()`
pub const EE_UNITS_DC_CLEAR: i32 = 6;

/// Whether the doppelganger `d` is an `EEComplexDoppelganger` (its record's kind tag).
///
/// # Safety
/// `d` is a live doppelganger.
pub unsafe fn is_complex(d: u64) -> bool {
    let ptr = EeUnitsDopFields::of(d);
    // SAFETY: a live record of this type (host contract, unverified: census-laundering.md)
    unsafe { crate::world::view::Record::<EeUnitsDopFields>::at_offset(ptr as usize, 0) }.get().mIsComplex
}

/// The call `what` (`EE_UNITS_DC_*`) on the doppelganger `dop` with the arguments `a`..`c`, by its kind; its answer
/// (0 for a call without one).
///
/// # Safety
/// `dop` is a live doppelganger; the arguments are what the call's C++ member takes.
pub unsafe fn ee_units_dop_call(what: i32, dop: *mut c_void, a: *mut c_void, b: i64, c: i64) -> i64 {
    let p = |v: i64| v as usize as *mut c_void;
    // SAFETY: the caller's contract; each body's own
    {
        // SAFETY: the statement on the objects its body passed (unverified: census-laundering.md)
        match (what, unsafe { is_complex(dop as usize as u64) }) {
            (EE_UNITS_DC_LOAD, true) => ee_units_dop_body(EE_UNITS_DOP_DO_LOAD, dop, a, b, c),
            (EE_UNITS_DC_LOAD, false) => ee_units_dm_dop(EE_UNITS_DM_DG_DO_LOAD, dop, a, null_mut(), null_mut()),
            (EE_UNITS_DC_SAVE, true) => ee_units_dop_body(EE_UNITS_DOP_DO_SAVE, dop, a, b, c),
            (EE_UNITS_DC_SAVE, false) => ee_units_dm_dop(EE_UNITS_DM_DG_DO_SAVE, dop, a, null_mut(), null_mut()),
            (EE_UNITS_DC_REPAIR_POINTERS, true) => ee_units_dop_more(EE_UNITS_DOPX_DO_REPAIR_POINTERS, dop, b, c),
            (EE_UNITS_DC_REPAIR_POINTERS, false) => {
                ee_units_dm_dop(EE_UNITS_DM_DG_DO_REPAIR_POINTERS, dop, null_mut(), null_mut(), null_mut())
            }
            (EE_UNITS_DC_INITIALIZE, true) => ee_units_dop_body(EE_UNITS_DOP_DO_INITIALIZE, dop, a, b, c),
            (EE_UNITS_DC_INITIALIZE, false) => ee_units_dm_dop(EE_UNITS_DM_DG_DO_INITIALIZE, dop, a, p(b), p(c)),
            (EE_UNITS_DC_INITIALIZE_COPY, true) => ee_units_dop_body(EE_UNITS_DOP_DO_INITIALIZE_COPY, dop, a, b, c),
            (EE_UNITS_DC_INITIALIZE_COPY, false) => {
                ee_units_dm_dop(EE_UNITS_DM_DG_DO_INITIALIZE_COPY, dop, a, p(b), p(c))
            }
            (EE_UNITS_DC_CLEAR, true) => ee_units_dop_more(EE_UNITS_DOPX_DO_CLEAR, dop, 0, 0),
            (EE_UNITS_DC_CLEAR, false) => {
                ee_units_dm_dop(EE_UNITS_DM_DG_DO_CLEAR, dop, null_mut(), null_mut(), null_mut())
            }
            _ => 0,
        }
    }
}
