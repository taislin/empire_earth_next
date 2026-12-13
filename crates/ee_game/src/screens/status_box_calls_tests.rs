//! status_box_calls.rs over the recording fake: each op's C++ calls, in the C++ case's order.

use super::*;
use crate::screens::game_cpp::Fake;

#[test]
fn status_writes_never_reach_toolkit_controls() {
    let mut f = Fake::default();
    for op in [
        EE_SCREENS_BOX_OP_QUEUED,
        EE_SCREENS_BOX_OP_COST_LABEL,
        EE_SCREENS_BOX_OP_BAR_COLOR,
        EE_SCREENS_BOX_OP_PORTRAIT,
        EE_SCREENS_BOX_OP_SET_VALUE,
        EE_SCREENS_BOX_OP_SET_MODE,
    ] {
        call(&mut f, &mut BoxCallHead::default(), op, EE_SCREENS_BOX_CTL_LEFT_BAR, 1, 0);
    }
    assert!(f.calls().is_empty());
}

#[test]
fn the_name_of_a_locked_gate() {
    let mut f = Fake::default();
    f.answer("sb_name_empty_fill", &[1]).answer("sb_is_gate_fill", &[1]).answer("sb_gate_locked", &[1]);
    call(&mut f, &mut BoxCallHead::default(), EE_SCREENS_BOX_OP_NAME, 0, 0, 0);
    assert_eq!(
        f.calls(),
        "sb_suffix_clear()\nsb_name_empty_fill(box)\nsb_text_class_name(box)\nsb_is_gate_fill(box)\nsb_gate_locked(box)\n\
         sb_suffix_locked()\nsb_text_append_suffix(box)"
    );
    let mut f = Fake::default();
    call(&mut f, &mut BoxCallHead::default(), EE_SCREENS_BOX_OP_NAME, 1, 0, 0);
    assert_eq!(f.calls(), "sb_suffix_clear()\nsb_name_empty(box)\nsb_text_stats_name(box)\nsb_is_gate(box)");
}

#[test]
fn verifies_armor_and_total_counts() {
    let mut f = Fake::default();
    call(&mut f, &mut BoxCallHead::default(), EE_SCREENS_BOX_OP_VERIFY, 367, 0, 0);
    call(&mut f, &mut BoxCallHead::default(), EE_SCREENS_BOX_OP_VERIFY, 708, 0, 0);
    assert_eq!(f.calls(), "sb_verify_armor_count()\nsb_verify_count()");
}

#[test]
fn the_answers() {
    let mut f = Fake::default();
    f.answer("sb_class_armor", &[7]).answer("sb_stats_armor", &[0]);
    assert_eq!(call(&mut f, &mut BoxCallHead::default(), EE_SCREENS_BOX_OP_ARMOR, 2, 1, 0), 7);
    assert_eq!(call(&mut f, &mut BoxCallHead::default(), EE_SCREENS_BOX_OP_ARMOR, 2, 0, 0), 0);
    assert_eq!(call(&mut f, &mut BoxCallHead::default(), 0xffff, 0, 0, 0), 0);
}
