//! game_calls_more.rs over the recording fake: each moved case's C++ calls, in the C++ case's order.

use super::*;
use crate::screens::game_cpp::Fake;

const FORM: usize = 0x100;

fn run(f: &mut Fake, op: u32, a: u32, b: u32, c: u32, d: u32) -> Option<u32> {
    call(f, FORM, op, a, b, c, d)
}

#[test]
fn not_here() {
    let mut f = Fake::default();
    assert_eq!(run(&mut f, 0xdead_beef, 0, 0, 0, 0), None);
}

#[test]
fn the_hot_keys_and_chat() {
    let mut f = Fake::default();
    f.answer("hot_key_unit_x", &[0]).answer("hot_key_unit_y", &[2]).answer("hot_key_unit_z", &[3]);
    run(&mut f, EE_SCREENS_GAME_HK_CENTER, 4, 0, 0, 0);
    assert_eq!(
        f.calls(),
        "hot_key_unit_x(4)\nhot_key_unit_y(4)\nhot_key_unit_z(4)\ncamera_set_changed()\n\
         camera_set_location(0.0, 2.0, 3.0, false, true)\nmini_map_refresh()\nset_camera_following(false)"
    );
    let mut f = Fake::default();
    f.answer("hot_key_new", &[7]).answer("screen_event_new", &[8]);
    assert_eq!(run(&mut f, EE_SCREENS_OP_CH_SEND_KEYS, 0x33, 0, 0, 0), None);
    assert!(f.calls().is_empty());
    replay_chat_keys(&mut f, FORM, 0x33);
    assert_eq!(
        f.calls(),
        "hot_key_new()\nscreen_event_new(51)\nhot_key_set_key(7, 28)\nhot_key_set_just_pressed(7, 8)\n\
         chat_set_enter_trigger(256, 8)\nevent_dereference(8)\nform_add_hot_key(256, 7)\nhot_key_delete(7)"
    );
}

#[test]
fn the_main_game() {
    let mut f = Fake::default();
    f.answer("spec_new", &[9]).answer("spec_fopen_append", &[0]);
    assert_eq!(run(&mut f, EE_SCREENS_GAME_MG_DUMP_MEDIA, 1, 1, 0, 0), Some(0));
    assert_eq!(
        f.calls(),
        "spec_new()\nspec_set_volume_startup(9)\nspec_set_directory_startup(9, \"\")\n\
         spec_set_file(9, \"Media Dump.txt\")\nspec_delete_file(9)\nspec_create(9)\nspec_fopen_append(9)\n\
         add_chat_log(\"Dumped Media Information.\", 0)\nworld_dump_media(9, true)\nspec_close(9)\nspec_delete(9)"
    );
    let mut f = Fake::default();
    f.answer("spec_fopen_append", &[5]);
    assert_eq!(run(&mut f, EE_SCREENS_GAME_MG_DUMP_MEDIA, 0, 0, 0, 0), Some(5));
    assert!(f.calls().ends_with("spec_fopen_append(0)\nspec_delete(0)"));
    let mut f = Fake::default();
    f.answer("post_enter_scenario_editor", &[6]);
    assert_eq!(run(&mut f, EE_SCREENS_GAME_MG_TO_EDITOR, 0, 0, 0, 0), Some(6));
    assert_eq!(
        f.calls(),
        "protocol_clear()\nghosts_lock_enter()\nworld_clear_ghosts()\nghosts_lock_leave()\nprotocol_load()\n\
         world_move_player_to_editor()\nphysics_post(1026)\npost_enter_scenario_editor()\npost_pause_information(true)"
    );
    let mut f = Fake::default();
    f.text("saved_game_extension", b".sav");
    run(&mut f, EE_SCREENS_GAME_MG_QUICK_SAVE, 0, 0, 0, 0);
    assert_eq!(
        f.log[2..],
        [
            "settings_set_last_quick_save(\"QuickSave    0.01.00 - 00h.00m.00s.sav\")",
            "preferences_save()",
            "send_save_to_all(\"QuickSave    0.01.00 - 00h.00m.00s.sav\")"
        ]
    );
    let mut f = Fake::default();
    f.answer("current_player", &[3]).answer("lead_unit_id", &[44]).answer("world_unit", &[55]);
    run(&mut f, EE_SCREENS_GAME_MG_FOLLOW_LEAD, 0, 0, 0, 0);
    assert_eq!(
        f.calls(),
        "current_player()\nlead_unit_id(3)\nworld_unit(44)\ncamera_follow(55, false)\ncamera_set_changed()"
    );
    let mut f = Fake::default();
    f.answer("main_group_selected_unit", &[5]).answer("unit_has_complex", &[1]).answer("unit_has_class", &[1]);
    f.answer("unit_class_command", &[12]);
    assert_eq!(run(&mut f, EE_SCREENS_GAME_MG_SELECTED_COMMAND, 2, 0, 0, 0), Some(12));
    let mut f = Fake::default();
    f.answer("main_group_selected_unit", &[5]);
    assert_eq!(run(&mut f, EE_SCREENS_GAME_MG_SELECTED_COMMAND, 2, 0, 0, 0), Some(0));
    assert_eq!(f.calls(), "main_group_selected_unit()\nunit_has_complex(5)");
    let mut f = Fake::default();
    f.answer("formation_new", &[70]);
    run(&mut f, EE_SCREENS_GAME_MG_SET_FORMATION, 3, 0, 0, 0);
    assert_eq!(
        f.calls(),
        "formation_new(3)\nsend_change_formation(3)\nmain_form_group_disable(8)\n\
         main_form_background_visible(152, false)\nformation_set_b5c(70)\nselected_group_set_formation(70)\n\
         formation_dereference(70)"
    );
    let mut f = Fake::default();
    run(&mut f, EE_SCREENS_GAME_MG_SHIFT, 1, 0, 0, 0);
    run(&mut f, EE_SCREENS_GAME_MG_SHIFT, 0, 0, 0, 0);
    assert_eq!(f.calls(), "send_enter_shift()\nsend_exit_shift()");
}

#[test]
fn diplomacy_controls_do_not_reach_toolkit_or_game_shims() {
    use crate::screens::{game_texts, toolkit};
    let mut f = Fake::default();
    // Former diplomacy paint, disable and number reads, then the tribute button text.
    for op in (0x273..=0x278).chain([0x12e]) {
        assert_eq!(toolkit::op(core::ptr::null_mut(), op, 2, 3), None);
        assert_eq!(run(&mut f, op, 2, 3, 1, 0), None);
    }
    assert_eq!(game_texts::put(&mut f, FORM, 0x7d, 25, b"100"), None);
    assert!(f.log.is_empty());
}

#[test]
fn the_post_game() {
    let mut f = Fake::default();
    f.answer("pgs_campaign_is_demo", &[1]);
    run(&mut f, EE_SCREENS_GAME_PGS_CAMPAIGN_SETUP, 0, 0, 0, 0);
    assert_eq!(
        f.calls(),
        "pgs_campaign_first_from_civ()\npgs_campaign_description()\npgs_campaign_is_demo()\npgs_campaign_set_all_open(true)"
    );
    let mut f = Fake::default();
    f.answer("won_net", &[0, 1]);
    run(&mut f, EE_SCREENS_GAME_PGS_REJOIN, 0, 0, 0, 0);
    run(&mut f, EE_SCREENS_GAME_PGS_REJOIN, 0, 0, 0, 0);
    assert_eq!(f.calls(), "won_net()\nwon_net()\nwon_rejoin_room(false)");
}

#[test]
fn the_civ_choice() {
    let mut f = Fake::default();
    f.answer("civ_request_new", &[5]);
    run(&mut f, EE_SCREENS_GAME_PDCS_REQUEST, 0, 0, 0, 0);
    assert_eq!(f.calls(), "civ_request_new()\ncomms_multiplayer()\nmessage_execute(5)\nmessage_dereference(5)");
    let mut f = Fake::default();
    f.answer("civ_request_new", &[5]).answer("comms_multiplayer", &[1]);
    run(&mut f, EE_SCREENS_GAME_PDCS_REQUEST, 0, 0, 0, 0);
    assert_eq!(f.calls(), "civ_request_new()\ncomms_multiplayer()\nsend_to_server(5)");
    let mut f = Fake::default();
    f.answer("pdcs_civs_count", &[7]);
    assert_eq!(run(&mut f, EE_SCREENS_GAME_PDCS_CIVS, 0, 0, 0, 0), Some(7));
}

#[test]
fn the_lobby_copy() {
    let mut f = Fake::default();
    run(&mut f, EE_SCREENS_GAME_LE_RANDOM_MAP_OPTIONS, 0, 0, 0, 0);
    assert_eq!(
        f.calls(),
        "lobby_copy_exists()\nlobby_copy_new()\nlobby_copy_from_options()\nlobby_copy_clear_load_type()\n\
         options_from_lobby_copy()"
    );
}
