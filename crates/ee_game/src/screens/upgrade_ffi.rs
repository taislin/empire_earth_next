//! `extern "C"` for the improvement button (`upgrade.rs`): `EEUIBUpgrade`'s members forward here with their call
//! record (`EEUIBUpgradeCall`); the host is Rust's (`upgrade_calls.rs`, `upgrade_ops.rs` over `User Interface Thread/EEUIBUpgrade.cpp`'s shims).
#![allow(clippy::missing_safety_doc)]

use core::ffi::c_void;

use crate::screens::upgrade::{self, UpgradeHost};

struct Call(*mut c_void);

impl UpgradeHost for Call {
    fn op(&mut self, op: u32, a: i64, b: i64, c: i64) -> i64 {
        if let Some(r) = crate::screens::hud_views::upgrade(op) {
            return r;
        }
        if let Some(r) =
            crate::screens::upgrade_calls::call(&mut crate::screens::game_cpp::Ffi, self.0 as usize, op, a, b, c)
        {
            return r;
        }
        crate::screens::upgrade_ops::op(&mut crate::screens::game_cpp::Ffi, self.0 as usize, op, a, b).unwrap_or(0)
    }
}

/// `EEUIBUpgrade::ButtonUp` (the call's out text is the reason's).
pub fn ee_screens_upgrade_button_up(call: *mut c_void) {
    upgrade::button_up(&mut Call(call));
}

/// `EEUIBUpgrade::GetCanUpgrade`: `unit` gets the unit it stores (left alone when none).
pub unsafe fn ee_screens_upgrade_can_upgrade(call: *mut c_void, unit: *mut i64) -> bool {
    let (can, stored) = upgrade::can_upgrade(&mut Call(call));
    if let Some(u) = stored {
        *unit = u;
    }
    can
}

/// `EEUIBUpgrade::GetDisabled`.
pub fn ee_screens_upgrade_disabled(call: *mut c_void) -> bool {
    upgrade::disabled(&mut Call(call))
}

/// `EEUIBUpgrade::GetHelpString` (appending to the call's out text).
pub fn ee_screens_upgrade_help(call: *mut c_void) -> bool {
    upgrade::help(&mut Call(call))
}

/// `EEUIBUpgrade::MouseMove` (the call's location).
pub fn ee_screens_upgrade_mouse_move(call: *mut c_void) -> i64 {
    upgrade::mouse_move(&mut Call(call))
}

/// `EEUIBUpgrade::MouseRButtonUp`.
pub fn ee_screens_upgrade_mouse_r_up(call: *mut c_void) -> i64 {
    upgrade::mouse_r_up(&mut Call(call))
}

/// `EEUIBUpgrade::UpdateCost` (the call's out text is the new cost).
pub fn ee_screens_upgrade_update_cost(call: *mut c_void) {
    upgrade::update_cost(&mut Call(call));
}

/// `EEUIFMGStatusBar`'s mouse handler `which` (`EE_SCREENS_UP_BAR_*`; the call's location is `MouseMove`'s).
pub fn ee_screens_upgrade_bar_mouse(call: *mut c_void, which: u32) -> i64 {
    upgrade::bar_mouse(&mut Call(call), which)
}

/// `EEUIBUpgrade`'s overrides for its subclass kinds (LLE/UI round 8): the virtual `which` (`EE_SCREENS_UPV_*`, one
/// the kind's mask has) on the button `button` of kind `kind`; `call` (an `EEUIBUpgradeCall`) and `bar` (an
/// `EE_SCREENS_UP_BAR_*`) for the status bar's mouse; its result.
pub(crate) fn ee_screens_upk_virtual(button: usize, kind: u32, which: u32, call: *mut c_void, bar: u32) -> i64 {
    use crate::screens::hud_more_ffi as att;
    use crate::screens::status_bar_calls::ffi as sba;
    use crate::screens::upgrade::*;
    match (kind, which) {
        (EE_SCREENS_UPK_ATTRIBUTE, EE_SCREENS_UPV_COPY_DATA) => att::ee_screens_att_copy_data(button),
        (EE_SCREENS_UPK_ATTRIBUTE, EE_SCREENS_UPV_DRAW_TEXT) => att::ee_screens_att_draw_text(button),
        (EE_SCREENS_UPK_STATUS_BAR, EE_SCREENS_UPV_COPY_DATA) => sba::ee_screens_sba_copy_data(button),
        (EE_SCREENS_UPK_STATUS_BAR, EE_SCREENS_UPV_DRAW_POLYGONS) => sba::ee_screens_sba_draw_polygons(button),
        (EE_SCREENS_UPK_STATUS_BAR, EE_SCREENS_UPV_DRAW_TEXT) => sba::ee_screens_sba_draw_text(button),
        (EE_SCREENS_UPK_STATUS_BAR, EE_SCREENS_UPV_MOUSE) => ee_screens_upgrade_bar_mouse(call, bar),
        // the attribute button's tab slots and keyboard: nothing, 0
        _ => 0,
    }
}
