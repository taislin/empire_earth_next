//! `extern "C"` for the scenario editor's elevation tab whole in Rust (`editor_elevation.rs`): the object
//! `EEUIFSEElevation` holds, made, called and freed by it. The shared control ops (below 100) are
//! `ee_screenscpp_sepl` (`Scenario Editor/EESERBUnitTypes.cpp`), the tab's own `editor_tabsx::seel` (over
//! `ee_screenscpp_seelx`, `Scenario Editor/EEUIFSEElevation.cpp`).

use core::ffi::c_void;

use crate::screens::editor_elevation::{ElevationTab, EE_SCREENS_SEEL_MOUSE_MOVE, EE_SCREENS_SEEL_UPDATE};
use crate::screens::editor_players::SeplHost;

struct Host;

impl SeplHost for Host {
    fn op(&mut self, op: u32, p: [usize; 3], i: &mut [i32; 4], f: &mut [f32; 4]) -> i32 {
        let p = p.map(|x| x as *mut c_void);
        unsafe {
            if op >= 900 {
                crate::screens::editor_tabsx::seel_host(op, p.as_ptr(), i.as_mut_ptr(), f.as_mut_ptr())
            } else {
                crate::screens::editor_world::host(op, i, f, |i, f| {
                    crate::screens::editor_direct::sepl(op, p.as_ptr(), i, f)
                })
            }
        }
    }
}

use std::sync::Arc;

/// `EEUIFSEElevation`'s constructor: every control made on `form` from the control index `*index` (advanced), the
/// paint area over the form's edge `scroll` and `brushes`. Freed by `ee_screens_seel_free`.
pub fn ee_screens_seel_new(
    form: *mut c_void,
    scroll: *mut c_void,
    brushes: *mut c_void,
    index: &mut u32,
) -> Arc<ElevationTab> {
    Arc::new(ElevationTab::new(&mut Host, form as usize, scroll as usize, brushes as usize, index))
}

/// The destructor: every control deleted (the original's order), the object freed.
pub fn ee_screens_seel_free(tab: &ElevationTab) {
    tab.destroy(&mut Host);
}

/// `Update` (`EE_SCREENS_SEEL_UPDATE`) or `MouseMove` at (`x`, `y`).
pub fn ee_screens_seel_call(tab: &ElevationTab, what: u32, x: f32, y: f32) {
    match what {
        EE_SCREENS_SEEL_UPDATE => tab.update(&mut Host),
        EE_SCREENS_SEEL_MOUSE_MOVE => tab.mouse_move(&mut Host, [x, y]),
        _ => {}
    }
}
