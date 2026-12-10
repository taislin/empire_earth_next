//! A loaded game's contact lists and live state (units round 18, fork B; were EEComplexDoppelganger.cpp's
//! `sLoadedContacts`, `sDopContacts` and its `EEAfterLoad` lambdas).
//!
//! Save version 0.256: each loaded unit's contact (collision) list as saved, by unit id, head first. The load makes
//! its own contacts while it places the units, and EEPhysicsModel reads the list before it rebuilds it (a unit
//! without contacts skips its collision step), so the loaded units collided differently in their first tick. Put back
//! at the first tick in two passes over every unit (clear, then add: dop_file.rs `restore_loaded_contacts`):
//! ClearContacts also removes the unit from its contacts' lists, so a unit-by-unit rebuild would undo its
//! neighbours'.

#![cfg(not(test))]

use crate::units::dop_file::*;
use crate::units::dop_load::*;
use crate::world::game_hooks;

/// The load's statements on the lists and the fixups (`EE_UNITS_UNIT_LOAD_SET`'s and `_GET`'s) for the complex unit
/// `unit` being read (None: not one of them).
#[allow(clippy::unnecessary_cast)] // c_ulong is u32 on Windows, u64 on LP64
pub(crate) fn load_op(unit: u64, op: i32, index: u32, value: i64) -> Option<i64> {
    use crate::units::unit_load::EE_UNITS_UNIT_LOAD_SET;
    Some(match (op, index) {
        (EE_UNITS_UNIT_LOAD_GET, EE_UNITS_UNIT_LOAD_GET_CONTACTS_EMPTY) => {
            i64::from(game_hooks::with_world(|w| w.dop_contacts_loaded.is_empty()))
        }
        (EE_UNITS_UNIT_LOAD_SET, EE_UNITS_UNIT_LOAD_SET_CONTACTS_REGISTER) => {
            game_hooks::after_load(Box::new(|| {
                restore_loaded_contacts(&mut crate::units::dop_repair::game::Game);
            }));
            0
        }
        (EE_UNITS_UNIT_LOAD_SET, EE_UNITS_UNIT_LOAD_SET_CONTACTS_BEGIN) => {
            let id = crate::units::rec::with_unit(unit, |u| u.rts.mUnitID).unwrap_or(0);
            game_hooks::with_world_mut(|w| w.dop_contacts_loaded.push((unit, id, Vec::new())));
            0
        }
        (EE_UNITS_UNIT_LOAD_SET, EE_UNITS_UNIT_LOAD_SET_CONTACT_ID) => {
            game_hooks::with_world_mut(|w| {
                if let Some(last) = w.dop_contacts_loaded.last_mut() {
                    last.2.push(value as u32);
                }
            });
            0
        }
        _ => return None,
    })
}

/// Registers `state` to be applied to `unit` on the loaded game's first tick.
pub(crate) fn register_live_state(unit: u64, state: crate::units::dop_load::EeUnitsLiveState) {
    let id = crate::units::rec::with_unit(unit, |u| u.rts.mUnitID).unwrap_or(0);
    game_hooks::after_load(Box::new(move || {
        crate::units::dop_load::game::apply(unit, id, &state);
    }));
}

/// The first tick's statements on the lists being restored (`EE_UNITS_DOP_CONTACTS_*`; None: not one of them).
pub(crate) fn restore_op(op: i32, a: u64, b: i64, c: i64) -> Option<i64> {
    let at = |i: i64| game_hooks::with_world(|w| w.dop_contacts_taken[i as usize].clone());
    Some(match op {
        EE_UNITS_DOP_CONTACTS_TAKE => {
            game_hooks::with_world_mut(|w| {
                w.dop_contacts_taken = std::mem::take(&mut w.dop_contacts_loaded);
            });
            0
        }
        EE_UNITS_DOP_CONTACTS_COUNT => game_hooks::with_world(|w| w.dop_contacts_taken.len() as i64),
        EE_UNITS_DOP_CONTACTS_VALID => {
            let (unit, id, _) = at(b);
            i64::from(game_hooks::world_unit(id) == unit)
        }
        EE_UNITS_DOP_CONTACTS_ID_COUNT => at(b).2.len() as i64,
        EE_UNITS_DOP_CONTACTS_UNIT => game_hooks::world_complex(at(b).2[c as usize]) as i64,
        EE_UNITS_DOP_CONTACTS_CLEAR => {
            crate::units::cu_body::game::run_body(
                crate::units::cu_world::EE_UNITS_CU_DO_CLEAR_CONTACTS,
                at(b).0,
                (0, 0, 0),
            );
            0
        }
        EE_UNITS_DOP_CONTACTS_ADD => {
            crate::units::cu_body::game::run_body(
                crate::units::cu_cargo::EE_UNITS_CU_DO_ADD_CONTACT,
                at(b).0,
                (a as i64, 0, 0),
            );
            0
        }
        _ => return None,
    })
}
