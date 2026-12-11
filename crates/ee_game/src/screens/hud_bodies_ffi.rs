//! `extern "C"` for the HUD classes' bodies (`hud_bodies.rs`, UI lane round 12): each C++ member's one forward. The
//! objects cross as addresses (`EEUIFMainGame*`, `EEUIBUpgrade*`).
#![allow(clippy::missing_safety_doc)]

use crate::screens::game_cpp::Ffi;
use crate::screens::hud_bodies as b;

pub fn ee_screens_mfb_create_group(form: usize, index: u32) {
    b::main_create_group(&mut Ffi, form, index)
}

pub fn ee_screens_mfb_in_game_view(form: usize, x: f32, y: f32) -> bool {
    b::main_in_game_view(&mut Ffi, form, x, y)
}

pub fn ee_screens_mfb_destroy(form: usize) {
    b::main_destroy(&mut Ffi, form)
}

pub fn ee_screens_upb_construct(button: usize) {
    b::upgrade_construct(&mut Ffi, button)
}

pub fn ee_screens_upb_button_down(button: usize) {
    b::upgrade_button_down(&mut Ffi, button)
}

pub fn ee_screens_upb_copy_data(button: usize) -> i64 {
    b::upgrade_copy_data(&mut Ffi, button)
}

pub fn ee_screens_upb_draw_text(button: usize) -> i64 {
    b::upgrade_draw_text(&mut Ffi, button)
}

pub fn ee_screens_upb_mouse_over(button: usize) {
    b::upgrade_mouse_over(&mut Ffi, button)
}

pub fn ee_screens_upb_right_down(button: usize) -> i64 {
    b::upgrade_right_down(&mut Ffi, button)
}

pub fn ee_screens_upb_set_dirty(button: usize, dirty: bool) {
    b::upgrade_set_dirty(&mut Ffi, button, dirty)
}
