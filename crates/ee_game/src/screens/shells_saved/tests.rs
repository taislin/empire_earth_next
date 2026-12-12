use super::*;
use crate::screens::game_cpp::Fake;

#[test]
fn simulation_and_hotkeys_publish_the_first_unit_portrait_without_a_live_button() {
    let mut f = Fake::default();
    f.answer("current_player", &[1, 1, 1])
        .answer("player_group", &[6, 0])
        .answer("group_count", &[2])
        .answer("group_first_unit", &[7])
        .answer("selected_first_unit", &[12])
        .answer("unit_stats_button", &[9, 10])
        .answer("mg_object_id", &[101, 202]);
    let mut model = crate::iced_ui::hud_model::HudModel::default();
    for (selection, expected) in [(false, Some(101)), (true, Some(202)), (false, None)] {
        assert!(refresh(&mut f, 215, selection, |index, value| {
            assert_eq!(index, 3);
            model.saved_groups[index as usize] = value;
        }));
        assert_eq!(model.command(215).unwrap().icon_id, expected);
        assert_eq!(model.saved_groups[3].occupied, expected.is_some());
    }
    assert!(!refresh(&mut f, 222, false, |_, _| panic!("not a group")));
    for i in 212..=221 {
        assert!(!crate::iced_ui::creates_toolkit_control(11, i));
    }
}

#[test]
fn double_click_recalls_with_camera_jump() {
    let mut f = Fake::default();
    f.answer("current_player", &[1]);
    hud_saved_group_click(&mut f, 4, ee_iced::ButtonClick { double: true, ..Default::default() }, true, |_, _| {
        panic!("recall must preserve the face")
    });
    assert_eq!(f.calls(), "current_player()\nsend_saved_group_select(4, true)\nmf_play_sound(519)");
}

#[test]
fn hud_group_uses_its_slot_and_captured_shift_without_mouse_dispatch() {
    let mut f = crate::screens::game_cpp::Fake::default();
    f.answer("current_player", &[1, 1, 1]).answer("selected_first_unit", &[22]);
    let mut occupied = false;
    let click = ee_iced::ButtonClick::default();
    for event in [
        click,
        ee_iced::ButtonClick { shift: true, ..click },
        click,
        ee_iced::ButtonClick { right_button: true, ..click },
        ee_iced::ButtonClick { right_button: true, ..click },
    ] {
        hud_saved_group_click(&mut f, 9, event, occupied, |group, value| {
            assert_eq!(group, 9);
            occupied = value.occupied;
        });
    }
    assert!(!occupied);
    assert_eq!(
        f.calls(),
        "current_player()\nselected_first_unit()\nunit_stats_button(22)\nmf_play_sound(519)\nsend_saved_group_create(9)\n\
         current_player()\nmf_play_sound(519)\nsend_saved_group_add_selection(9)\n\
         current_player()\nmf_play_sound(519)\nsend_saved_group_select(9, false)\n\
         send_saved_group_clear(9)\nmf_play_sound(520)\nmf_play_sound(520)"
    );
}

#[test]
fn hud_group_without_selected_units_stays_empty_and_no_player_cannot_save() {
    let mut f = crate::screens::game_cpp::Fake::default();
    f.answer("current_player", &[1, 0]);
    let click = ee_iced::ButtonClick::default();
    let mut saved = None;
    hud_saved_group_click(&mut f, 0, click, false, |_, value| saved = Some(value.occupied));
    assert_eq!(saved, Some(false));
    hud_saved_group_click(&mut f, 0, click, false, |_, _| panic!("missing player"));
    assert_eq!(
        f.calls(),
        "current_player()\nselected_first_unit()\nmf_play_sound(519)\nsend_saved_group_create(0)\ncurrent_player()"
    );
}
