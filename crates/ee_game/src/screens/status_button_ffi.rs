//! Gameplay operations shared by command input, presentation and hover help.

use super::hud_direct::FormCallHead;

use crate::screens::status_button::*;

/// One button op (`EE_SCREENS_SB_OP_*`) over the form's call record, as [`form_op`] sends it to the form's host.
pub fn ee_screens_status_button_op(call: &mut FormCallHead, op: u32, a: i64, b: i64, c: i64) -> i64 {
    if let Some(r) = crate::screens::hud_views::status_button(call.scope, op, a) {
        return r;
    }
    if op == EE_SCREENS_SB_OP_SEND {
        if let Some(m) = crate::screens::hud_sends::status_button(a, b, c) {
            crate::screens::hud_sends::send(&m);
            return 0;
        }
    }
    // the form's ops through the form's host adapter (its Rust answers first: the field records, the views,
    // the strings), as the form's own calls
    form_op(&mut |op, a, b, io| crate::screens::main_form_ffi::op(call, op, a, b, io), op, a, b, c)
}
