//! ui_manager_calls.rs over the recording fake: each moved case's and member's C++ calls, in the C++ order.

use super::*;
use crate::screens::game_cpp::Fake;

const MANAGER: usize = 0x30;

#[test]
fn not_moved_ops_go_to_the_host() {
    assert_eq!(ManagerCall::new(MANAGER).dispatch(&mut Fake::default(), EE_SCREENS_UM_OP_CITIZENS, 0), None);
}

#[test]
fn the_editor_start_cases() {
    let mut call = ManagerCall::new(MANAGER);
    let mut f = Fake::default();
    f.answer("comms_present", &[1, 0]);
    call.dispatch(&mut f, EE_SCREENS_UM_OP_NEW_SERVER, 0);
    call.dispatch(&mut f, EE_SCREENS_UM_OP_NEW_SERVER, 0);
    assert_eq!(
        f.calls(),
        "comms_present()\ncomms_delete()\num_new_server()\nserver_start_threads()\nserver_clear_load_responses()\n\
         comms_present()\num_new_server()\nserver_start_threads()\nserver_clear_load_responses()"
    );
    let mut f = Fake::default();
    call.dispatch(&mut f, EE_SCREENS_UM_OP_LOBBY_LOCK, 1);
    call.dispatch(&mut f, EE_SCREENS_UM_OP_LOBBY_LOCK, 0);
    call.dispatch(&mut f, EE_SCREENS_UM_OP_LOBBY_DEFAULTS, 0);
    f.text("um_player_name", b"Computer");
    call.dispatch(&mut f, EE_SCREENS_UM_OP_NAME, 1);
    call.dispatch(&mut f, EE_SCREENS_UM_OP_SERVER_LOAD, 0);
    assert_eq!(
        f.calls(),
        "lobby_options_write_lock()\nlobby_options_write_unlock()\nlobby_set_map_size(1)\nlobby_set_load_type(3)\n\
         lobby_set_epoch_prehistoric()\nlobby_set_variant(0)\num_player_name(30241, out)\nserver_stop_ping()\n\
         server_set_load_state(true)\ncomms_start_loading()"
    );
    let p = EditorPlayer { slot: 3, color: 4, kind: 0, starting_citizens: 5, is_local: false, is_ready: true, name: 1 };
    let mut f = Fake::default();
    call.install_player(&mut f, p);
    assert_eq!(
        f.calls(),
        "lobby_player_reset(3)\nlobby_player_set_type(3, 0)\nlobby_player_set_name(3, \"Computer\")\n\
         lobby_player_set_slot(3, 3)\nlobby_player_set_color(3, 4)\nlobby_player_set_citizens(3, 5)\n\
         lobby_player_set_local(3, false)\nlobby_player_set_ready(3, true)"
    );
}

#[test]
fn manager_names_are_local_to_one_editor_start() {
    let mut f = Fake::default();
    let mut call = ManagerCall::new(MANAGER);
    f.text("um_player_name", b"Human").text("um_player_name", b"AI");
    call.dispatch(&mut f, EE_SCREENS_UM_OP_NAME, 0);
    call.dispatch(&mut f, EE_SCREENS_UM_OP_NAME, 1);
    assert_eq!(call.names, [b"Human".to_vec(), b"AI".to_vec()]);
    let fresh = ManagerCall::new(MANAGER);
    assert!(fresh.names.iter().all(Vec::is_empty));
}

#[test]
fn the_editor_shell_is_created_on_demand_outside_the_database() {
    let mut f = Fake::default();
    f.answer("um_editor_form", &[0, 8]);
    create_editor(&mut f, 1);
    create_editor(&mut f, 1);
    delete_editor(&mut f, 1);
    assert_eq!(
        f.calls(),
        "um_editor_form(1)\num_new_editor(1)\num_editor_form(1)\num_delete_editor(1)\num_clear_editor(1)"
    );
}

// The former base-factory test used a synthetic extension form (900). No such form
// is constructed by the game. Only the gameplay HUD consumes a database record.
#[test]
fn only_the_hud_uses_a_database_layout() {
    assert_eq!(EE_SCREENS_UMC_FORM_MAIN_GAME, crate::iced_ui::FORM_MAIN_GAME);
    assert!(crate::iced_ui::creates_toolkit_form(EE_SCREENS_UMC_FORM_MAIN_GAME));
    assert!(crate::iced_ui::creates_toolkit_form(crate::iced_ui::FORM_SCENARIO_EDITOR));
    assert!(!crate::iced_ui::creates_toolkit_form(900));
    assert!(!crate::iced_ui::creates_toolkit_control(900, 0));
}

#[test]
fn retired_test_campaign_and_demo_forms_have_no_runtime_owner() {
    let db = crate::iced_ui::ui_db::UiDb::repo();
    for id in [2, 10, 14, 39] {
        assert!(!crate::iced_ui::creates_toolkit_form(id));
        assert!(crate::iced_ui::nav::model_backed(id).is_none());
        for control in db.controls_of(id) {
            assert!(db.control_events_at(id, control.form_index).next().is_none());
        }
    }
}

#[test]
fn won_forms_are_skipped_including_the_game_return_form() {
    for id in [21, 30, 31, 32, 36, 37, 38] {
        assert!(!crate::iced_ui::creates_toolkit_form(id));
        assert!(!crate::iced_ui::creates_toolkit_control(id, 0));
    }
    let db = crate::iced_ui::ui_db::UiDb::repo();
    assert!(db.controls_of(30).any(|c| c.form_index == 29));
    assert!(db
        .controls()
        .iter()
        .all(|c| c.form == 11 || !crate::iced_ui::creates_toolkit_control(c.form, c.form_index)));
}

#[test]
fn every_retail_hud_slot_is_owned_by_the_model() {
    let db = crate::iced_ui::ui_db::UiDb::repo();
    let mut count = 0;
    for control in db.controls_of(crate::iced_ui::FORM_MAIN_GAME) {
        assert!(crate::iced_ui::hud_model::owns_control(control.form_index), "unmapped HUD slot {control:?}");
        count += 1;
    }
    assert!(count > 0);
}
