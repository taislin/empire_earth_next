//! A panel borrows its caller's read token across nested command and timer updates.
//! The group key is resolved on each operation so reentrant actions may replace the group.

use crate::screens::main_group::{self, GroupHost};

pub(super) struct Panel<'a> {
    pub(super) group: usize,
    pub(super) scope: &'a crate::sim_world::WorldScope,
}

impl GroupHost for Panel<'_> {
    fn op(&mut self, op: u32, a: i64, b: i64, c: i64) -> i64 {
        let Some((owner, value)) = super::main_form_fields::with_group(self.group, |group| {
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
        if let Some(r) = crate::screens::hud_views::main_group(self.scope, op, a, b, c) {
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
        if op == main_group::EE_SCREENS_MGR_OP_SHOW_COMMANDS {
            super::main_group_calls::show_commands(&mut super::game_cpp::Ffi, self.group, a as usize, self);
            return 0;
        }
        super::main_group_calls::call(&mut super::game_cpp::Ffi, self.group, op, a, b, c)
    }
}

/// A network message refreshes the shown unit and its buttons together.
pub(crate) fn show_selected_commands(group: usize) {
    crate::sim_world::WorldScope::with_current(|scope| {
        let mut panel = Panel { group, scope };
        let unit = main_group::selected_unit(&mut panel) as usize;
        super::main_group_calls::show_commands(&mut super::game_cpp::Ffi, group, unit, &mut panel);
    });
}
