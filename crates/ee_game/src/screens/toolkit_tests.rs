use super::*;
use crate::screens::save_load::EE_SCREENS_OP_POST_EVENT;
use crate::screens::{chat::*, scenario_screens::EE_SCREENS_OP_TAB_STOP, settings_form::*};
use core::ptr::null_mut;
fn p(v: usize) -> *mut c_void {
    v as *mut c_void
}

#[test]
fn retired_settings_operations_stay_out_of_the_toolkit() {
    // Range get/set, list selection, mouse release, entity id and the slider label.
    for o in [0x126, 0x127, 0x12a, 0x12c, 0x12d, 0x12f, 0x132] {
        assert_eq!(op(null_mut(), o, 1, 2), None, "{o:#x}");
    }
}

#[test]
fn debug_sound_has_no_toolkit_slider_or_label_operations() {
    for o in [0x2bb, 0x128] {
        assert_eq!(op(null_mut(), o, 0, 0), None, "{o:#x}");
    }
}

#[test]
fn the_game_ops_go_to_the_host() {
    for o in [EE_SCREENS_OP_POST_EVENT, 0, 0xffff_ffff] {
        assert_eq!(op(p(0x6100), o, 1, 2), None, "{o:#x}");
    }
    // The model-backed lobby checks its screen stack without consulting the toolkit.
    let visible = crate::screens::lobby_form::EE_SCREENS_OP_LE_FORM_VISIBLE;
    assert_eq!(op(null_mut(), visible, crate::iced_ui::FORM_RANDOM_MAP, 0), None);
}

#[test]
fn checkbox_and_radio_operations_are_model_only() {
    for o in [EE_SCREENS_OP_CHECKBOX, EE_SCREENS_OP_SET_CHECKBOX, EE_SCREENS_OP_RADIO, EE_SCREENS_OP_CHECK_RADIO] {
        assert_eq!(op(p(0x6300), o, 1, 1), None, "{o:#x}");
    }
}

#[test]
fn unknown_controls_answer_as_missing_ones() {
    let f = p(0x6300);
    assert_eq!(op(f, EE_SCREENS_OP_PUSH, 1, 1), Some(0));
    for o in [0x182, 0x183, 0x184] {
        assert_eq!(op(f, o, 1, 0), None);
    }
    // no current form and no such form: equal, as the C++'s two NULLs
    assert_eq!(op(f, EE_SCREENS_OP_CURRENT_FORM_IS, crate::iced_ui::FORM_MAIN_GAME, 0), Some(1));
    // A model-backed screen never has a toolkit handle. An empty manager must not make it current.
    assert_eq!(op(f, EE_SCREENS_OP_CURRENT_FORM_IS, crate::iced_ui::FORM_PAUSE_MENU, 0), Some(0));
}

#[test]
fn even_a_registered_form_leaves_keyboard_focus_to_the_model() {
    let cpp = p(0x6500);
    super::super::world_form::register(core::ptr::NonNull::new(cpp).unwrap(), Default::default());
    for operation in [
        EE_SCREENS_OP_CH_KEYBOARD_CAPTURED,
        EE_SCREENS_OP_CH_KEYBOARD_EVENT,
        EE_SCREENS_OP_CH_TAB_STOP,
        EE_SCREENS_OP_TAB_STOP,
        EE_SCREENS_OP_GROUP,
    ] {
        assert_eq!(op(cpp, operation, 1, 1), None, "{operation:#x}");
    }
    assert_eq!(op(cpp, EE_SCREENS_OP_CONTROL_ID, 1, 0), None);
    super::super::world_form::get(cpp).unwrap().unregister();
}

#[test]
fn model_screen_lifecycle_does_not_install_toolkit_events() {
    use crate::iced_ui::{
        FORM_CAMPAIGN, FORM_CAMPAIGN_SCENARIO, FORM_CUSTOM_CAMPAIGN, FORM_PAUSE_MENU, FORM_SINGLE_PLAYER,
    };
    for id in [FORM_SINGLE_PLAYER, FORM_CAMPAIGN, FORM_CUSTOM_CAMPAIGN, FORM_CAMPAIGN_SCENARIO, FORM_PAUSE_MENU] {
        for operation in [EE_SCREENS_OP_OPEN_EVENT, EE_SCREENS_OP_CLOSE_EVENT] {
            assert_eq!(op(null_mut(), operation, id, 5), Some(0));
        }
    }
}

#[test]
fn control_events_belong_to_screen_models() {
    let f = p(0x6600);
    for operation in [
        EE_SCREENS_OP_TRIGGER_HERE,
        EE_SCREENS_OP_TRIGGER,
        EE_SCREENS_OP_CONTROL_ID,
        EE_SCREENS_OP_ENTITY_INDEX,
        EE_SCREENS_OP_SHOW,
        EE_SCREENS_OP_CH_TABBED_TO,
        EE_SCREENS_OP_HOT_KEY,
        EE_SCREENS_OP_CH_HOT_KEY,
        crate::screens::main_game_options::EE_SCREENS_OP_GO_HOT_KEY,
        crate::screens::main_game_options::EE_SCREENS_OP_GO_REMOVE_HOT_KEYS,
        crate::screens::main_game_options::EE_SCREENS_OP_GO_STRING_ID,
    ] {
        assert_eq!(op(f, operation, 1, 2), None, "{operation:#x}");
    }
}

#[test]
fn only_the_load_model_keeps_the_lobby_open_handler() {
    use crate::iced_ui::{nav_open_event, FORM_IN_GAME_LOAD, FORM_MAIN_GAME, FORM_SCENARIO_EDITOR};
    for event in [19, 27, 0] {
        for id in [FORM_MAIN_GAME, FORM_SCENARIO_EDITOR, FORM_IN_GAME_LOAD] {
            assert_eq!(op(null_mut(), EE_SCREENS_OP_OPEN_EVENT, id, event), Some(0));
        }
        assert_eq!(nav_open_event(FORM_MAIN_GAME), None);
        assert_eq!(nav_open_event(FORM_SCENARIO_EDITOR), None);
        assert_eq!(nav_open_event(FORM_IN_GAME_LOAD), (event != 0).then_some(event));
    }
}
