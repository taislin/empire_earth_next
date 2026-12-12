//! `extern "C"` for the HUD classes' bodies (`hud_bodies.rs`, UI lane round 12): each C++ member's one forward. The
//! objects cross as addresses (`EEUIFMainGame*`, `EEUIBUpgrade*`).
#![allow(clippy::missing_safety_doc)]

use crate::screens::game_cpp::Ffi;
use crate::screens::hud_bodies as b;

pub fn ee_screens_mfb_create_group(form: usize, index: u32) {
    b::main_create_group(&mut Ffi, form, index)
}

pub fn ee_screens_mfb_destroy(form: usize) {
    b::main_destroy(&mut Ffi, form);
    super::ui14a_direct::Shortcuts(form as _).release();
}
