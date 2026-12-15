//! World access for the active unit lists, including explicit World borrows for save and restore.

use std::cell::RefCell;

use super::active::{Lists, StepList};

/// Activate a unit in the supplied world.
pub fn activate_in(world: &mut crate::World, id: u32) -> bool {
    let cell = RefCell::new(world);
    Lists::InWorld(&cell).activate(id)
}

/// Queue deactivation in the supplied world.
pub fn deactivate_in(world: &mut crate::World, id: u32) -> bool {
    let cell = RefCell::new(world);
    Lists::InWorld(&cell).deactivate(id)
}

/// Snapshot the active list in the supplied world.
pub fn active_list_in(world: &crate::World, list: StepList) -> Vec<u32> {
    list.ids(&world.active_lists, &world.update_order).to_vec()
}

/// The state dump uses each live record's ID and zero for missing list entries.
pub fn active_record_ids_in(world: &crate::World, list: StepList) -> Vec<u32> {
    list.ids(&world.active_lists, &world.update_order)
        .iter()
        .map(|&id| crate::units::ffi::resolve_unit_in(world, id).map_or(0, |unit| unit.rts.mUnitID))
        .collect()
}

/// Preserve every list slot, including missing and invalidated handles.
pub fn active_handles_in(world: &crate::World, list: StepList) -> Vec<u64> {
    list.ids(&world.active_lists, &world.update_order)
        .iter()
        .map(|&id| world.unit_ids.resolve(id, crate::units::ffi::UnitLookup::Live) as u64)
        .collect()
}

/// Replace a saved list with IDs from the destination world.
pub fn active_set_list_in(world: &mut crate::World, list: StepList, ids: &[u32]) {
    let cell = RefCell::new(world);
    Lists::InWorld(&cell).set_list(list, ids);
}

/// Set a unit's membership in the stepped set.
pub fn set_active_in(world: &mut crate::World, id: u32, on: bool) {
    let cell = RefCell::new(world);
    Lists::InWorld(&cell).set_active(id, on);
}

/// The tick's indexed step. Missing positions return the invalid unit ID.
pub fn active_at_in(world: &crate::World, list: StepList, index: usize) -> u32 {
    list.ids(&world.active_lists, &world.update_order).get(index).copied().unwrap_or(u32::MAX)
}

/// Transfer an active-list reference while the caller owns the roster.
pub(crate) fn queue_unit_in(world: &mut crate::World, unit: u64, activate: bool) {
    Lists::InWorld(&RefCell::new(world)).queue_unit(unit, activate)
}
