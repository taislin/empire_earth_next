//! EEComplexDoppelganger.cpp's hosts' statements that were one call of a goal or class member whose inline body is
//! one call of a Rust entry point (the units' lane, round 17, fork B): the repair host's (`ee_units_dop_host`) and
//! the save operation's (`EEUnitSaveOperation`) answered here with the entry point the member called, before the
//! C++ host is asked; their cases left the switches.

#![cfg(not(test))]

use crate::units::dop_repair::EE_UNITS_DOP_ATTACKER_IS_OTHER;
use crate::units::dop_save::EE_UNITS_DOPS_FINDS_ACTION;
use crate::units::unit_save::EeUnitsUnitSaveIo;

/// The answer of the repair host's statement `op` when its member's body is Rust (None: the C++ host's).
pub(crate) fn dop_fwd(op: i32, unit: u64, a: u64, b: i64, c: i64) -> Option<i64> {
    Some(match op {
        // EEUnit::RepairPointers's 0; the area effects' items after their Clear: empty (units round 20)
        crate::units::dop_repair::EE_UNITS_DOP_BASE_REPAIR
        | crate::units::dop_repair::EE_UNITS_DOP_AREA_EFFECTS_ITEMS_CLEAR => 0,
        // `EEUnit::FinishLoad(b, c)` on the complex unit
        crate::units::dop_more::EE_UNITS_DOPX_BASE_FINISH_LOAD => {
            use crate::units::unit_calls::{EE_UNITS_VC_AS_UNIT, EE_UNITS_VC_FINISH_LOAD};
            // SAFETY: the host's live complex unit
            {
                crate::units::unit_calls::game::ee_units_unit_call(
                    EE_UNITS_VC_FINISH_LOAD | EE_UNITS_VC_AS_UNIT,
                    unit as usize as *mut std::os::raw::c_void,
                    b,
                    c,
                    0,
                    0,
                )
            }
        }
        // `(EEComplexUnit*)theGoal->Attack().attacker != theUnit`
        EE_UNITS_DOP_ATTACKER_IS_OTHER => {
            i64::from(crate::combat::goal_attack::ee_combat_attack_of(a).attacker != unit)
        }
        _ => return None,
    })
}

/// The answer of the save operation's statement `op` on the complex unit `unit` when its member's body is Rust
/// (None: the callback's).
pub(crate) fn save_fwd(unit: u64, op: i32, io: &mut EeUnitsUnitSaveIo) -> Option<i32> {
    Some(match op {
        // `theComplex->GetUnitClass()->FindAction((unsigned long)io->i) != NULL`
        EE_UNITS_DOPS_FINDS_ACTION => {
            let action = crate::units::goal_fwd_view::find_action(crate::units::uai_fwd_view::class_of(unit), io.i);
            i32::from(action != 0)
        }
        _ => return None,
    })
}
