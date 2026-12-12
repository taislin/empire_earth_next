//! Trigger detail page lifetime and scenario operations. No toolkit controls are allocated.

use core::ffi::c_void;

use crate::screens::editor_players::SeplHost;
use crate::screens::editor_trigger::Trigger;
use crate::screens::editor_trigger::*;

struct Host;

impl SeplHost for Host {
    fn op(&mut self, op: u32, p: [usize; 3], i: &mut [i32; 4], _f: &mut [f32; 4]) -> i32 {
        crate::screens::editor_trigx_ffi::setr(op, p, i).unwrap_or(0)
    }
}

fn names(list: u32) -> Vec<String> {
    let mut names = Vec::new();
    let manager = crate::screens::editor_trigx_ffi::scenario_manager();
    ee_sim::scenario::entry::ee_scenario_en_list_names(manager, list, &mut names);
    names.into_iter().map(|name| String::from_utf8_lossy(&name).into_owned()).collect()
}

/// The trigger screen (opaque to C++).
pub struct EeScreensSeTrigger(Trigger);

/// `EESETSTrigger`'s constructor: the logical indices reserved for this page.
/// Freed by `ee_screens_setr_free`.
///
/// # Safety
/// `index` points at the form's next control index.
pub unsafe fn ee_screens_setr_new(form: *mut c_void, index: *mut u32) -> *mut EeScreensSeTrigger {
    let mut next = unsafe { *index };
    let model = crate::screens::editor_form_ffi::building_model(form as usize);
    let t = Trigger::new(&mut next, model);
    unsafe { *index = next };
    Box::into_raw(Box::new(EeScreensSeTrigger(t)))
}

/// Release the detail page and its model reference.
///
/// # Safety
/// `screen` comes from `ee_screens_setr_new` (or is NULL) and is not used again.
pub unsafe fn ee_screens_setr_free(screen: *mut EeScreensSeTrigger) {
    if screen.is_null() {
        return;
    }
    drop(unsafe { Box::from_raw(screen) });
}

/// One of the screen's members (`EE_SCREENS_SETR_LIST_OP` ...) on the trigger `selection` with its argument.
///
/// # Safety
/// `screen` comes from `ee_screens_setr_new` (or is NULL).
pub unsafe fn ee_screens_setr_call(screen: *const EeScreensSeTrigger, what: u32, selection: u32, a: u32) {
    if screen.is_null() {
        return;
    }
    // shared: a host call can come back into the screen (an operator combo's event)
    let t = unsafe { &(*screen).0 };
    let h = &mut Host;
    match what {
        EE_SCREENS_SETR_LIST_OP => t.list_op(h, a as i32, selection),
        EE_SCREENS_SETR_ACTIVATE => {
            use ee_sim::scenario::lists::{EE_SCENARIO_NAMES_CONDITIONS, EE_SCENARIO_NAMES_EFFECTS};
            t.activate(h, names(EE_SCENARIO_NAMES_CONDITIONS), names(EE_SCENARIO_NAMES_EFFECTS));
        }
        EE_SCREENS_SETR_STORE => t.store(h, selection),
        EE_SCREENS_SETR_LOAD => t.load(h, selection),
        EE_SCREENS_SETR_HIDE => t.show_options(false),
        EE_SCREENS_SETR_SHOW => t.show_options(true),
        EE_SCREENS_SETR_CHANGE_OPERATOR => t.change_operator(h, selection, a),
        EE_SCREENS_SETR_REMOVE_ENTRY => t.remove_entry(h, selection, a),
        EE_SCREENS_SETR_STEP => t.step(h, selection, a),
        _ => {}
    }
}
