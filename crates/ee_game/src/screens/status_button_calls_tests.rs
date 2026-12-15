//! status_button_calls.rs over the recording fake: each op's and member's C++ calls, in the C++ order.

use super::*;
use crate::screens::game_cpp::Fake;

#[test]
fn unload_uses_the_selected_transport() {
    let mut f = Fake::default();
    call(
        &mut f,
        &mut FormCallHead::new(&crate::sim_world::WorldScope::read()),
        EE_SCREENS_SB_OP_SEND,
        EE_SCREENS_SB_SEND_UNLOAD,
        0,
        0,
    );
    assert_eq!(f.calls(), "sbt_send_unload(form)");
}

#[test]
fn the_texts() {
    let mut f = Fake::default();
    call(&mut f, &mut FormCallHead::new(&crate::sim_world::WorldScope::read()), EE_SCREENS_SB_OP_CHAT_STRING, 33, 0, 0);
    assert_eq!(f.calls(), "sbt_string_clear()\nsbt_string_load(33)\nsbt_chat_add_string()");
    let mut f = Fake::default();
    f.answer("sbt_text_length", &[2]);
    assert_eq!(
        call(
            &mut f,
            &mut FormCallHead::new(&crate::sim_world::WorldScope::read()),
            EE_SCREENS_SB_OP_HELP_TEXT,
            EE_SCREENS_SB_TEXT_STRING,
            33,
            0
        ),
        2
    );
    assert_eq!(f.calls(), "sbt_text_string(form, 33)\nsbt_text_length(form)");
}

#[test]
fn the_units() {
    let mut f = Fake::default();
    f.answer("sbt_unit", &[0, 5]).answer("sbt_unit_is_priest", &[1]);
    assert_eq!(
        call(
            &mut f,
            &mut FormCallHead::new(&crate::sim_world::WorldScope::read()),
            EE_SCREENS_SB_OP_UNIT_PRIEST,
            2,
            0,
            0
        ),
        0
    );
    assert_eq!(
        call(
            &mut f,
            &mut FormCallHead::new(&crate::sim_world::WorldScope::read()),
            EE_SCREENS_SB_OP_UNIT_PRIEST,
            2,
            0,
            0
        ),
        1
    );
    let mut f = Fake::default();
    f.answer("sbt_class_is_land_building", &[1, 1]).answer("sbt_class_naval_building", &[1, 0]);
    assert_eq!(
        call(
            &mut f,
            &mut FormCallHead::new(&crate::sim_world::WorldScope::read()),
            EE_SCREENS_SB_OP_CLASS_LAND_BUILDING,
            1,
            0,
            0
        ),
        0
    );
    assert_eq!(
        call(
            &mut f,
            &mut FormCallHead::new(&crate::sim_world::WorldScope::read()),
            EE_SCREENS_SB_OP_CLASS_LAND_BUILDING,
            1,
            0,
            0
        ),
        1
    );
    let mut f = Fake::default();
    call(&mut f, &mut FormCallHead::new(&crate::sim_world::WorldScope::read()), EE_SCREENS_SB_OP_MAIN_GROUP, 0, 0, 0);
    assert_eq!(f.calls(), "sbt_main_group_l1c(1)\nsbt_main_group_reset()");
}
