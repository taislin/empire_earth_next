//! shell_calls.rs over the recording fake: each moved case's C++ calls, in the C++ case's order.

use super::*;
use crate::screens::game_cpp::Fake;

#[test]
fn rotates_turning_ghosts_or_selected_units() {
    // the rotation: the turning ghosts only, inside the lock
    let mut f = Fake::default();
    f.answer("sh_ghost_count", &[2, 2]).answer("sh_ghost_turns", &[0, 1]);
    rotate(&mut f, 0.5);
    assert_eq!(
        f.calls(),
        "sh_ghost_count()\nsh_ghosts_enter()\nsh_ghost_count()\nsh_ghost_turns(0)\nsh_ghost_turns(1)\nsh_tr_from_ghost(1)\n\
         sh_tr_orient(0.5)\nsh_tr_to_ghost(1)\nsh_ghosts_leave()"
    );
    let mut f = Fake::default();
    f.answer("sh_editor_selected_count", &[1]).answer("sh_editor_selected", &[0x70]);
    f.answer("sh_unit_has_complex", &[1]).answer("sh_unit_turns", &[1]);
    rotate(&mut f, 0.25);
    assert!(f.calls().ends_with("sh_tr_from_unit(112)\nsh_tr_orient(0.25)\nsh_tr_to_unit(112)"));
}
