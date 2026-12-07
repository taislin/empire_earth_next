//! `Input System.cpp`'s entry points in Rust (LLE lane round 7): `ISInitialize`'s devices and objects, `ISShutdown`
//! (registered with the engine's shutdown list, ee_util), and the members that read the clock (`TMGetTime`,
//! ee_time) or the window's relative pointer mode (`PlatMouseSetRelative`: DirectInput's exclusive mouse). C++ keeps
//! the key names' resource strings and the exported globals, whose addresses `ee_input_initialize` takes so that the
//! shutdown clears them.
//!
//! The order of every call is the original's: the delay, the shutdown registration, the devices, the keyboard
//! (resumed at the clock's time), the window's pointer into relative mode and out again around the mouse's creation
//! (the original constructor resumed and suspended it); at shutdown the mouse suspended (relative mode off after it)
//! and destroyed, then the keyboard, then the devices.

#![deny(unsafe_op_in_unsafe_fn)]

use super::ffi::*;
use std::ffi::{c_int, c_void, CString};
use std::ptr;
use std::sync::atomic::{AtomicPtr, Ordering};

#[cfg(not(test))]
use crate::plat_sdl::exports::PlatMouseSetRelative;

/// The test build's window layer: records the calls.
#[cfg(test)]
pub(crate) static RELATIVE_CALLS: std::sync::Mutex<Vec<(usize, c_int)>> = std::sync::Mutex::new(Vec::new());
#[cfg(test)]
#[allow(non_snake_case)]
fn PlatMouseSetRelative(window: *mut c_void, relative: c_int) -> c_int {
    RELATIVE_CALLS.lock().unwrap().push((window as usize, relative));
    0
}

/// The game window (`PlatWindow*`), whose pointer is in relative mode while the mouse is resumed.
static MOUSE_WINDOW: AtomicPtr<c_void> = AtomicPtr::new(ptr::null_mut());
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
    let window = MOUSE_WINDOW.load(Ordering::Acquire);
    if !window.is_null() {
        #[cfg(not(test))]
        // SAFETY: the window outlives the Input System (ISShutdown runs before the window goes)
        unsafe {
            PlatMouseSetRelative(window.cast(), relative);
        }
        #[cfg(test)]
        {
            PlatMouseSetRelative(window.cast(), relative);
        }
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

/// `ISInitialize(instance, window, resources, first_id, delay)`: initializes the system keyboard and mouse.
///
/// # Safety
/// `window` is NULL or a live `PlatWindow*` that outlives the Input System.
pub unsafe fn initialize_globals(window: *mut c_void, has_names: bool, first_id: u32, delay: u32) -> i32 {
    let owned: Option<Vec<CString>> = has_names.then(|| {
        key_names(first_id).into_iter().map(|bytes| CString::from_vec_with_nul(bytes).unwrap_or_default()).collect()
    });
    ee_input_set_double_press_delay(delay);
    crate::util::system::register_shutdown_fn(ee_input_shutdown);
    ee_input_system_init();
    KEYBOARD_GLOBAL.store(keyboard_create(owned.as_deref(), now()).cast_mut(), Ordering::Release);
    MOUSE_WINDOW.store(window, Ordering::Release);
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
    MOUSE_WINDOW.store(ptr::null_mut(), Ordering::Release);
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
mod tests {
    use super::*;

    #[test]
    fn initialize_and_shutdown() {
        let _guard = test_system();
        RELATIVE_CALLS.lock().unwrap().clear();
        assert_eq!(unsafe { initialize_globals(0x40 as *mut c_void, false, 0, 300) }, 0);
        let k = system_keyboard();
        let m = system_mouse();
        assert!(!k.is_null() && !m.is_null());
        ee_input_mouse_resume_window(m);
        ee_input_keyboard_refresh_now(k);
        ee_input_mouse_refresh_now(m);
        ee_input_shutdown(false);
        assert!(system_keyboard().is_null() && system_mouse().is_null());
        ee_input_shutdown(false); // nothing left: only the devices again
        assert_eq!(*RELATIVE_CALLS.lock().unwrap(), vec![(0x40, 1), (0x40, 0), (0x40, 1), (0x40, 0)]);
        ee_input_set_double_press_delay(250);
    }

    #[test]
    fn the_key_names_come_from_the_strings_and_a_missing_one_repeats() {
        let names = key_names(100);
        assert_eq!(names.len(), crate::input::devices::KEY_CODES.len());
        for (i, n) in names.iter().enumerate() {
            assert_eq!(n.last(), Some(&0), "NUL-terminated");
            match crate::util::strings::resource_string_for_get(100 + i as u16) {
                Some(text) => assert_eq!(*n, text),
                None if i > 0 => assert_eq!(*n, names[i - 1]),
                None => assert_eq!(*n, [0]),
            }
        }
        // past the table: every name is the empty first one
        assert!(key_names(60000).iter().all(|n| *n == [0]));
    }
}
