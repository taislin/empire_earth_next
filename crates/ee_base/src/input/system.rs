//! Input device startup and shutdown. The platform owns the active window.
//! Headless sessions skip relative pointer mode entirely.
//!
//! The order of every call is the original's: the delay, the shutdown registration, the devices, the keyboard
//! (resumed at the clock's time), the window's pointer into relative mode and out again around the mouse's creation
//! (the original constructor resumed and suspended it); at shutdown the mouse suspended (relative mode off after it)
//! and destroyed, then the keyboard, then the devices.

#![deny(unsafe_op_in_unsafe_fn)]

use super::ffi::*;
use std::ffi::{c_int, CString};
use std::ptr;
use std::sync::atomic::{AtomicBool, AtomicPtr, Ordering};

#[cfg(not(test))]
use crate::plat_winit::exports::PlatMouseSetRelative;

/// The test build's window layer: records the calls.
#[cfg(test)]
pub(crate) static RELATIVE_CALLS: std::sync::Mutex<Vec<c_int>> = std::sync::Mutex::new(Vec::new());
#[cfg(test)]
#[allow(non_snake_case)]
fn PlatMouseSetRelative(relative: c_int) -> c_int {
    RELATIVE_CALLS.lock().unwrap().push(relative);
    0
}

/// Relative mode applies only to the platform's current game window.
static HAS_WINDOW: AtomicBool = AtomicBool::new(false);
/// The system keyboard and mouse pointers (NULL outside ISInitialize..ISShutdown).
static KEYBOARD_GLOBAL: AtomicPtr<EeInputKeyboard> = AtomicPtr::new(ptr::null_mut());
static MOUSE_GLOBAL: AtomicPtr<EeInputMouse> = AtomicPtr::new(ptr::null_mut());

/// `gISKeyboard`'s value (NULL outside ISInitialize..ISShutdown), for the toolkit's Rust.
pub fn system_keyboard() -> *const EeInputKeyboard {
    KEYBOARD_GLOBAL.load(Ordering::Acquire).cast_const()
}

/// `gISMouse`'s value (NULL outside ISInitialize..ISShutdown), for the toolkit's Rust.
pub fn system_mouse() -> *const EeInputMouse {
    MOUSE_GLOBAL.load(Ordering::Acquire).cast_const()
}

fn set_relative(relative: c_int) {
    if HAS_WINDOW.load(Ordering::Acquire) {
        PlatMouseSetRelative(relative);
    }
}

fn now() -> u32 {
    crate::time::ee_time_get()
}

/// The keys' names from the resource strings `first_id`, `first_id + 1`, ... (`ISInitialize`'s loop over
/// `UResourceFile::GetString`): a string the table lacks records native error 1814 and keeps the name before it
/// (the loop's one string, empty at first).
pub fn key_names(first_id: u32) -> Vec<Vec<u8>> {
    let mut name = vec![0u8];
    (0..super::devices::KEY_CODES.len() as u32)
        .map(|i| {
            match crate::util::strings::resource_string_for_get((i + first_id) as u16) {
                Some(text) => name = text,
                None => {
                    crate::error::ee_error_record_native(1814);
                }
            }
            name.clone()
        })
        .collect()
}

/// Initialize the keyboard and mouse, optionally enabling window capture.
pub fn initialize_globals(has_window: bool, has_names: bool, first_id: u32, delay: u32) -> i32 {
    let owned: Option<Vec<CString>> = has_names.then(|| {
        key_names(first_id).into_iter().map(|bytes| CString::from_vec_with_nul(bytes).unwrap_or_default()).collect()
    });
    ee_input_set_double_press_delay(delay);
    crate::util::system::register_shutdown_fn(ee_input_shutdown);
    ee_input_system_init();
    KEYBOARD_GLOBAL.store(keyboard_create(owned.as_deref(), now()).cast_mut(), Ordering::Release);
    HAS_WINDOW.store(has_window, Ordering::Release);
    set_relative(1);
    MOUSE_GLOBAL.store(ee_input_mouse_create().cast_mut(), Ordering::Release);
    set_relative(0);
    0
}

/// `ISShutdown` (a shutdown-list function): the mouse and the keyboard suspended and destroyed, their globals
/// cleared, then the devices.
pub fn ee_input_shutdown(_forced: bool) {
    let mouse = MOUSE_GLOBAL.swap(ptr::null_mut(), Ordering::AcqRel).cast_const();
    if !mouse.is_null() {
        ee_input_mouse_suspend_window(mouse);
        ee_input_mouse_destroy(mouse);
    }
    let keyboard = KEYBOARD_GLOBAL.swap(ptr::null_mut(), Ordering::AcqRel).cast_const();
    if !keyboard.is_null() {
        ee_input_keyboard_suspend(keyboard);
        ee_input_keyboard_destroy(keyboard);
    }
    HAS_WINDOW.store(false, Ordering::Release);
    ee_input_system_shutdown();
}

/// `ISKeyboard::Refresh` at the clock's time.
pub fn ee_input_keyboard_refresh_now(k: *const EeInputKeyboard) {
    ee_input_keyboard_refresh(k, now());
}

/// `ISKeyboard::Resume` at the clock's time.
pub fn ee_input_keyboard_resume_now(k: *const EeInputKeyboard) {
    ee_input_keyboard_resume(k, now());
}

/// `ISMouse::Refresh` at the clock's time.
pub fn ee_input_mouse_refresh_now(m: *const EeInputMouse) {
    ee_input_mouse_refresh(m, now());
}

/// `ISMouse::Resume`: the window's pointer into relative mode, then the device acquired.
pub fn ee_input_mouse_resume_window(m: *const EeInputMouse) {
    set_relative(1);
    ee_input_mouse_resume(m);
}

/// `ISMouse::Suspend`: the device released, then the window's pointer out of relative mode.
pub fn ee_input_mouse_suspend_window(m: *const EeInputMouse) {
    ee_input_mouse_suspend(m);
    set_relative(0);
}

#[cfg(test)]
#[path = "system_tests.rs"]
mod tests;
