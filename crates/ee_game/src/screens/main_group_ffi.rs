//! `extern "C"` for the main game form's main panel group (`main_group.rs`). The host is Rust over the
//! group's C++ shims (`main_group_calls.rs`; `User Interface Thread/EEUIFMGMainGroup.cpp`).

use crate::screens::main_group::{self, GroupHost};

struct Host(usize);

impl GroupHost for Host {
    fn op(&mut self, op: u32, a: i64, b: i64, c: i64) -> i64 {
        let Some((owner, value)) = super::main_form_fields::with_group(self.0, |group| {
            (group.owner, super::main_form_fields::group_op(&mut group.fields, op, a, b))
        }) else {
            return 0;
        };
        if let Some(value) = value {
            return value;
        }
        if op == main_group::EE_SCREENS_MGR_OP_UI_STATE {
            return super::main_form_fields::with_fields(owner, |fields| i64::from(fields.mUIState)).unwrap_or(0);
        }
        if let Some(r) = crate::screens::hud_views::main_group(op, a, b, c) {
            return r;
        }
        if op == main_group::EE_SCREENS_MGR_OP_REMOVE_HOT_KEYS {
            super::ui14a_direct::Shortcuts(owner as *mut _).clear(a as usize);
            return 0;
        }
        if let Some(r) = crate::screens::hud_views::main_group_visibility(op, a, b) {
            return r;
        }
        if let Some(r) = crate::screens::hud_direct::main_group(op, a, b) {
            return r;
        }
        super::main_group_calls::call(&mut super::game_cpp::Ffi, self.0, op, a, b, c)
    }
}

/// `EEUIFMGMainGroup`'s member `which` (`EE_SCREENS_MGR_DO_*`) on the group with the unit `unit` (an `EEUnit*`) and
/// `b` (a command button's button | its control << 32): `GetSelectedUnit`'s unit, `WantsRefresh`'s answer, else 0.
pub fn ee_screens_main_group_member(group: usize, which: u32, unit: usize, b: i64) -> i64 {
    main_group::member(&mut Host(group), which, unit as i64, b)
}

/// The main group's shown unit (`ee_screens_main_group_member(group, EE_SCREENS_MGR_DO_SELECTED_UNIT, NULL, 0)`, an
/// `EEUnit*`) for Rust callers.
pub(crate) fn selected_unit(group: usize) -> usize {
    ee_screens_main_group_member(group, main_group::EE_SCREENS_MGR_DO_SELECTED_UNIT, 0, 0) as usize
}
