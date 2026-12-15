//! Operations on form navigation and events shared by the screens.
//! Individual controls and their triggers are owned by the screen models.

use crate::screens::menus::*;
use crate::screens::save_load::{EE_SCREENS_OP_CURRENT_FORM_IS, EE_SCREENS_OP_SWAP_FORM};
use core::ffi::c_void;

fn event_group(op: u32, a: u32, b: u32) -> Option<u32> {
    match op {
        // The settings form's open event belongs to its model.
        #[cfg(not(test))]
        EE_SCREENS_OP_OPEN_EVENT if a == crate::iced_ui::FORM_SETTINGS => {
            crate::screens::settings_form_ffi::set_open_event(b);
        }
        // The lobby selects the load handler before pushing the screen.
        EE_SCREENS_OP_OPEN_EVENT if a == crate::iced_ui::FORM_IN_GAME_LOAD => {
            crate::iced_ui::set_nav_open_event(a, b);
        }
        // Other screens use fixed lifecycle handlers in navigation.
        EE_SCREENS_OP_OPEN_EVENT | EE_SCREENS_OP_CLOSE_EVENT => {}
        _ => return None,
    }
    Some(0)
}

/// Returns `None` for operations handled outside the form toolkit.
pub(crate) fn op(form: *mut c_void, op: u32, a: u32, b: u32) -> Option<u32> {
    if let Some(r) = crate::screens::hud_direct::main_game(form, op, a) {
        return Some(r);
    }
    if let Some(r) = event_group(op, a, b) {
        return Some(r);
    }
    let r = match op {
        EE_SCREENS_OP_PUSH | EE_SCREENS_OP_SWAP_FORM => {
            crate::iced_ui::navigate(a, op == EE_SCREENS_OP_SWAP_FORM);
            0
        }
        EE_SCREENS_OP_POP => {
            crate::iced_ui::close_top();
            0
        }
        EE_SCREENS_OP_CURRENT_FORM_IS => crate::iced_ui::current_form_is(a) as u32,
        _ => return None,
    };
    Some(r)
}

#[cfg(test)]
#[path = "toolkit_tests.rs"]
mod tests;
