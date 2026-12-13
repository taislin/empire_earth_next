//! Main form persistence callbacks.

use crate::screens::game_cpp::Ffi;
use crate::screens::hud_more as b;

pub fn ee_screens_mff_load(info: &mut bool, button: &mut bool, major: u32, minor: u32, file: usize) -> i64 {
    b::main_load(&mut Ffi, info, button, major, minor, file)
}

pub fn ee_screens_mff_save(info: bool, button: bool, file: usize) -> i64 {
    b::main_save(&mut Ffi, info, button, file)
}
