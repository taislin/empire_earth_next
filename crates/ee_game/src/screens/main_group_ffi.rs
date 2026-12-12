//! `extern "C"` for the main game form's main panel group (`main_group.rs`). The host is Rust over the
//! group's C++ shims (`main_group_calls.rs`; `User Interface Thread/EEUIFMGMainGroup.cpp`).

use core::ffi::c_void;

use crate::screens::main_group::{self, GroupHost};

struct Host(*mut c_void);

impl GroupHost for Host {
    fn op(&mut self, op: u32, a: i64, b: i64, c: i64) -> i64 {
        if let Some(rec) = crate::screens::main_form_fields::group_record(self.0) {
            // SAFETY: the live group's record; no call out while the reference lives
            if let Some(r) = crate::screens::main_form_fields::group_op(unsafe { &mut *rec }, op, a, b) {
                return r;
            }
        }
        if op == crate::screens::main_group::EE_SCREENS_MGR_OP_UI_STATE {
            if let Some(rec) = crate::screens::main_form_fields::record(super::ui15a_direct::mg_owner(self.0 as usize))
            {
                // SAFETY: the group's live form's record (its mOwner, an EEUIFMainGame)
                return unsafe { (*rec).mUIState } as i64;
            }
        }
        if let Some(r) = crate::screens::hud_views::main_group(op, a, b, c) {
            return r;
        }
        if op == main_group::EE_SCREENS_MGR_OP_REMOVE_HOT_KEYS {
            let owner = super::ui15a_direct::mg_owner(self.0 as usize);
            super::ui14a_direct::Shortcuts(owner.cast()).clear(a as usize);
            return 0;
        }
        if let Some(r) = crate::screens::hud_views::main_group_visibility(op, a, b) {
            return r;
        }
        if let Some(r) = crate::screens::hud_direct::main_group(op, a, b) {
            return r;
        }
        super::main_group_calls::call(&mut super::game_cpp::Ffi, self.0 as usize, op, a, b, c)
    }
}

/// `EEUIFMGMainGroup`'s member `which` (`EE_SCREENS_MGR_DO_*`) on the group with the unit `unit` (an `EEUnit*`) and
/// `b` (a command button's button | its control << 32): `GetSelectedUnit`'s unit, `WantsRefresh`'s answer, else 0.
pub fn ee_screens_main_group_member(group: *mut c_void, which: u32, unit: *mut c_void, b: i64) -> i64 {
    main_group::member(&mut Host(group), which, unit as i64, b)
}

/// The main group's shown unit (`ee_screens_main_group_member(group, EE_SCREENS_MGR_DO_SELECTED_UNIT, NULL, 0)`, an
/// `EEUnit*`) for Rust callers.
pub(crate) fn selected_unit(group: *mut c_void) -> *mut c_void {
    ee_screens_main_group_member(group, main_group::EE_SCREENS_MGR_DO_SELECTED_UNIT, core::ptr::null_mut(), 0)
        as *mut c_void
}
