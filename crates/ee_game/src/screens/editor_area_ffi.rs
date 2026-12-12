//! Scenario editor area lifecycle and host callbacks. Iced owns the controls.

use core::ffi::c_void;

use crate::screens::editor_area::AreaScreen;
use crate::screens::editor_players::SeplHost;

struct Host;

impl SeplHost for Host {
    fn op(&mut self, op: u32, p: [usize; 3], i: &mut [i32; 4], f: &mut [f32; 4]) -> i32 {
        crate::screens::editor_trigx_ffi::sear(op, i, f)
            .unwrap_or_else(|| crate::screens::editor_hosts::searx(op, p, i, f))
    }
}

/// The area sub-screen (opaque to C++).
pub struct EeScreensSeArea(AreaScreen);

/// Reserve the former label, combo and button indices so later editor controls retain their original indices.
/// # Safety
/// `index` points at the form's next control index.
pub unsafe fn ee_screens_sear_new(form: *mut c_void, index: *mut u32) -> *mut EeScreensSeArea {
    unsafe { *index += 3 };
    let model = crate::screens::editor_form_ffi::building_model(form as usize);
    let s = AreaScreen::new(model);
    Box::into_raw(Box::new(EeScreensSeArea(s)))
}

/// Release the area screen.
///
/// # Safety
/// `screen` comes from `ee_screens_sear_new` (or is NULL) and is not used again.
pub unsafe fn ee_screens_sear_free(screen: *mut EeScreensSeArea) {
    if screen.is_null() {
        return;
    }
    drop(unsafe { Box::from_raw(screen) });
}

/// The slot `what` (`EE_SCREENS_SEAR_SORT` ...) with the sub-screen's selection `sel` and the argument `a`.
///
/// # Safety
/// `screen` comes from `ee_screens_sear_new` (or is NULL).
pub unsafe fn ee_screens_sear_call(screen: *const EeScreensSeArea, what: u32, sel: i32, a: i32) {
    if !screen.is_null() {
        unsafe { &(*screen).0 }.call(&mut Host, what, sel, a);
    }
}

/// `MouseMove` at (`x`, `y`).
///
/// # Safety
/// `screen` comes from `ee_screens_sear_new` (or is NULL).
pub unsafe fn ee_screens_sear_mouse_move(screen: *const EeScreensSeArea, x: f32, y: f32) {
    if !screen.is_null() {
        unsafe { &(*screen).0 }.mouse_move(&mut Host, x, y);
    }
}
