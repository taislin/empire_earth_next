//! `extern "C"` for the civilization manager's bodies (`civ_manager_obj.rs`, UI lane round 12): each C++ member's
//! one forward. Out parameters are the members' own.
#![allow(clippy::missing_safety_doc)]

use crate::screens::civ_manager_obj as m;
use crate::screens::game_cpp::Ffi;

/// `Load` (0), `LoadPremadeCivilizations` (1), `EECivPowersManager::Load` (2) of `file` (an `FSFile*`).
pub fn ee_screens_civm_load(file: usize, which: u32) -> i32 {
    m::load(&mut Ffi, file, which)
}

pub fn ee_screens_civm_apply_upgrade(upgrade: u32, player: i32) -> bool {
    m::apply_upgrade(&mut Ffi, upgrade, player)
}

/// `EECivPowersManager::HasPower(player, id)` (`player` an `EEPlayer*`).
pub fn ee_screens_civm_has_power(player: usize, id: i32) -> bool {
    m::has_power(&mut Ffi, player, id)
}

/// `SplitAttribute(upgrade, category, index)`: each out written when given.
pub unsafe fn ee_screens_civm_split(upgrade: u32, category: *mut u32, index: *mut u32) {
    let (c, i) = m::split(upgrade);
    // SAFETY: the caller's outs (or null)
    unsafe {
        if !category.is_null() {
            *category = c;
        }
        if !index.is_null() {
            *index = i;
        }
    }
}

/// `GetCategoryNameID(category, out)`.
pub unsafe fn ee_screens_civm_category_name_id(category: u32, out: *mut i32) -> bool {
    let entry = ee_sim::tech::civ::ee_tech_civ_category(category);
    if entry.is_null() {
        return false;
    }
    // SAFETY: a category in place; the caller's out
    unsafe { *out = (*entry).mNameID as i32 };
    true
}
