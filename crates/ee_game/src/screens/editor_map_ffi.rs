//! `extern "C"` for the scenario editor's map tab whole in Rust (`editor_map.rs`): the object `EEUIFSEMap` holds,
//! made, called and freed by it, and the kind radio buttons' `Check`. The shared control ops (below 100) are
//! `ee_screenscpp_sepl` (`Scenario Editor/EESERBUnitTypes.cpp`), the tab's own `ee_screenscpp_semp`
//! (`Scenario Editor/EEUIFSEMap.cpp`).

use core::ffi::c_void;

use crate::screens::editor_map::{
    kind_check, MapTab, EE_SCREENS_SEMP_CREATE_MAP, EE_SCREENS_SEMP_ENTER, EE_SCREENS_SEMP_SHOW_ELEVATION,
};
use crate::screens::editor_players::SeplHost;

struct Host;

impl SeplHost for Host {
    fn op(&mut self, op: u32, p: [usize; 3], i: &mut [i32; 4], f: &mut [f32; 4]) -> i32 {
        let p = p.map(|x| x as *mut c_void);
        unsafe {
            if op >= 500 {
                crate::screens::editor_direct::semp(op, p.as_ptr(), i.as_mut_ptr(), f.as_mut_ptr())
            } else {
                crate::screens::editor_world::host(op, i, f, |i, f| {
                    crate::screens::editor_direct::sepl(op, p.as_ptr(), i, f)
                })
            }
        }
    }
}

use std::sync::Arc;

/// `EEUIFSEMap`'s constructor: every control made on `form` from the control index `*index` (advanced); `shell` is
/// the C++ `EEUIFSEMap` (the create button's and the elevation file event's). Freed by `ee_screens_semp_free`.
pub fn ee_screens_semp_new(shell: *mut c_void, form: *mut c_void, index: &mut u32) -> Arc<MapTab> {
    Arc::new(MapTab::new(&mut Host, shell as usize, form as usize, index))
}

/// The destructor: every control deleted (the original's order), the object freed.
pub fn ee_screens_semp_free(tab: &MapTab) {
    tab.destroy(&mut Host);
}

/// One of the tab's members (`EE_SCREENS_SEMP_ENTER` ...) with its argument `a`.
pub fn ee_screens_semp_call(tab: &MapTab, what: u32, a: i32) {
    let h = &mut Host;
    match what {
        EE_SCREENS_SEMP_ENTER => tab.enter(h),
        EE_SCREENS_SEMP_CREATE_MAP => tab.create_map(h),
        EE_SCREENS_SEMP_SHOW_ELEVATION => tab.show_elevation(h, a != 0),
        _ => {}
    }
}

/// A kind radio button's `Check` after the radio button's own (`id`: 0x6e blank, 0x6f random, 0x6d seeded) or its
/// `HideControls` (`id` 0), over the controls of `form` by id.
pub fn ee_screens_semp_kind(form: *mut c_void, id: u32) {
    kind_check(&mut Host, form as usize, id);
}
