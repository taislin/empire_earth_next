//! Civilization manager entry points.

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
    m::has_power(player, id)
}

pub fn ee_screens_civm_split(upgrade: u32) -> (u32, u32) {
    m::split(upgrade)
}
