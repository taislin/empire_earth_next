//! Civilization manager entry points.

use crate::screens::civ_manager_obj as m;
use crate::screens::game_cpp::Ffi;

pub fn ee_screens_civm_apply_upgrade(upgrade: u32, player: i32) -> bool {
    m::apply_upgrade(&mut Ffi, upgrade, player)
}
