//! Live status-box host operations. Iced handles attribute icons directly.
use super::hud_direct::BoxCallHead;
use crate::screens::game_cpp::Cpp;
use crate::screens::status_box::*;

/// Only these writes mutate the value, its range, either label or the enabled flag.
pub(crate) fn written_bar(op: u32, slot: i64) -> Option<u32> {
    match op {
        EE_SCREENS_BOX_OP_BAR_RANGE
        | EE_SCREENS_BOX_OP_BAR_VALUE
        | EE_SCREENS_BOX_OP_BAR_ENABLED
        | EE_SCREENS_BOX_OP_SET_VALUE => bar_control_index(slot),
        _ => None,
    }
}

pub(crate) fn bar_control_index(box_ctl: i64) -> Option<u32> {
    match box_ctl {
        EE_SCREENS_BOX_CTL_LEFT_BAR => Some(30),
        EE_SCREENS_BOX_CTL_MIDDLE_BAR => Some(31),
        EE_SCREENS_BOX_CTL_THIRD_BAR => Some(51),
        EE_SCREENS_BOX_CTL_FOURTH_BAR => Some(50),
        _ => None,
    }
}

/// One status box host op on the call record `call` (0 for an op the host does not know, as the C++'s).
pub(crate) fn call(c: &mut impl Cpp, call: &mut BoxCallHead, op: u32, a: i64, b: i64, _cc: i64) -> i64 {
    match op {
        EE_SCREENS_BOX_OP_NAME => {
            // Fill (a 0) compares the stats' name with the pooled empty string, Refresh with ""
            c.sb_suffix_clear();
            let empty = if a == 0 { c.sb_name_empty_fill(call) } else { c.sb_name_empty(call) };
            if empty {
                c.sb_text_class_name(call);
            } else {
                c.sb_text_stats_name(call);
            }
            let gate = if a == 0 { c.sb_is_gate_fill(call) } else { c.sb_is_gate(call) };
            if gate {
                if c.sb_gate_locked(call) {
                    c.sb_suffix_locked();
                } else {
                    c.sb_suffix_unlocked();
                }
                c.sb_text_append_suffix(call);
            }
        }
        EE_SCREENS_BOX_OP_CIV => c.sb_text_civ(call),
        EE_SCREENS_BOX_OP_VERIFY => {
            if a == 367 {
                c.sb_verify_armor_count()
            } else {
                c.sb_verify_count()
            }
        }
        EE_SCREENS_BOX_OP_ARMOR => {
            return match b {
                1 => c.sb_class_armor(call, a),
                2 => c.sb_stats_class_armor(call, a),
                _ => c.sb_stats_armor(call, a).to_bits() as i64,
            }
        }
        EE_SCREENS_BOX_OP_UNIT_TYPE => return c.sb_complex_unit_type(call),
        EE_SCREENS_BOX_OP_COUNT_QUEUED => return c.sb_count_queued(call, a, b),
        _ => {}
    }
    0
}

#[cfg(test)]
#[path = "status_box_calls_tests.rs"]
mod tests;
