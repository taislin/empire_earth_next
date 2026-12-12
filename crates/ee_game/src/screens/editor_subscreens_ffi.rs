//! `extern "C"` for the scenario editor's condition and effect screens whole in Rust (`editor_subscreens.rs`): the
//! objects `EESETSCondition` and `EESETSEffect` hold, made, called and freed by them. The hosts are the shared
//! maker's (`ee_screenscpp_sepl`) and the types' (`ee_screenscpp_sect`, `ee_screenscpp_seet`).

use core::ffi::c_void;

use crate::screens::editor_players::SeplHost;
use crate::screens::editor_subscreens::{ConditionScreen, EffectScreen};

// The two hosts share scenario operations. Only effects provide a control table.
macro_rules! host {
    ($name:ident, $f:ident, $cond:expr) => {
        struct $name;

        impl SeplHost for $name {
            fn op(&mut self, op: u32, p: [usize; 3], i: &mut [i32; 4], f: &mut [f32; 4]) -> i32 {
                // SAFETY: the host's arguments for the op (scenario records and buffers)
                if let Some(r) = unsafe { crate::screens::editor_direct::seet($cond, op, p, i, f) } {
                    return r;
                }
                // the statement sequences composed in Rust (editor_trigx.rs)
                if let Some(r) = crate::screens::editor_trigx_ffi::seet($cond, op, p, i, f) {
                    return r;
                }
                crate::screens::editor_hosts::seet(op, p, i)
            }
        }
    };
}

host!(Sect, ee_screenscpp_sect, true);
host!(Seet, ee_screenscpp_seet, false);

/// The condition screen (opaque to C++).
pub struct EeScreensSeConditionScreen(ConditionScreen);

/// The effect screen (opaque to C++).
pub struct EeScreensSeEffectScreen(EffectScreen);

/// Allocate the model-backed condition screen, freed by `ee_screens_secd_free`.
///
/// # Safety
/// `form` is the editor form; `index` is valid.
pub unsafe fn ee_screens_secd_new(form: *mut c_void, index: *mut u32) -> *mut EeScreensSeConditionScreen {
    let index = unsafe { &mut *index };
    let s = ConditionScreen::new(index, crate::screens::editor_form_ffi::building_model(form as usize));
    Box::into_raw(Box::new(EeScreensSeConditionScreen(s)))
}

/// Free the condition screen and its model reference.
///
/// # Safety
/// `screen` comes from `ee_screens_secd_new` (or is NULL) and is not used again.
pub unsafe fn ee_screens_secd_free(screen: *mut EeScreensSeConditionScreen) {
    if screen.is_null() {
        return;
    }
    drop(unsafe { Box::from_raw(screen) });
}

/// The slot `what` (`EE_SCREENS_SESC_*`) with the trigger tab's selection `selection`.
///
/// # Safety
/// `screen` comes from `ee_screens_secd_new` (or is NULL).
pub unsafe fn ee_screens_secd_call(screen: *const EeScreensSeConditionScreen, what: u32, selection: i32) {
    if screen.is_null() {
        return;
    }
    // shared: a host call can come back into the screen (the type combo box's event)
    let s = unsafe { &(*screen).0 };
    s.call(&mut Sect, what, selection);
}

/// Allocate the model-backed effect screen, freed by `ee_screens_sefx_free`.
///
/// # Safety
/// `form` is the editor form; `index` is valid.
pub unsafe fn ee_screens_sefx_new(form: *mut c_void, index: *mut u32) -> *mut EeScreensSeEffectScreen {
    let index = unsafe { &mut *index };
    let s = EffectScreen::new(&mut Seet, index, crate::screens::editor_form_ffi::building_model(form as usize));
    Box::into_raw(Box::new(EeScreensSeEffectScreen(s)))
}

/// Release the effect screen.
///
/// # Safety
/// `screen` comes from `ee_screens_sefx_new` (or is NULL) and is not used again.
pub unsafe fn ee_screens_sefx_free(screen: *mut EeScreensSeEffectScreen) {
    if screen.is_null() {
        return;
    }
    drop(unsafe { Box::from_raw(screen) });
}

/// The slot `what` (`EE_SCREENS_SESC_*`) with the trigger tab's selection `selection`.
///
/// # Safety
/// `screen` comes from `ee_screens_sefx_new` (or is NULL).
pub unsafe fn ee_screens_sefx_call(screen: *const EeScreensSeEffectScreen, what: u32, selection: i32) {
    if screen.is_null() {
        return;
    }
    // shared: a host call can come back into the screen (the type and action combo boxes' events)
    let s = unsafe { &(*screen).0 };
    s.call(&mut Seet, what, selection);
}
