//! The iced Single Player Load Game (form 13), In-Game Load Game (form 4), and Scenario Picker (form 20) screens:
//! logic, host snapshot reading, layout scaling, headless simulator interaction on the CPU renderer, fixture probe
//! order, and pixel snapshots in `crates/ee_game/snapshots/`.

use super::*;
use crate::iced_ui::nav::GameState;
use crate::screens::factories::EE_SCREENS_CPP_CANCEL_LOAD;
use crate::screens::save_load::{
    save_load_event_for, scenario_load_event_for, sp_load_event_for, EE_SCREENS_SL_LOAD_GAME,
    EE_SCREENS_SL_LOAD_SCENARIO,
};
use iced_core::{Settings, Theme};
use iced_test::simulator::Simulator;

type Cpu = iced_tiny_skia::Renderer;

const SIZE: Size = Size::new(1024.0, 768.0);

fn load_game_snapshot(selected: Option<usize>) -> Snapshot {
    Snapshot {
        title: "Load Saved Game".into(),
        list_label: "Saved Games:".into(),
        load_label: "Load".into(),
        cancel_label: "Cancel".into(),
        delete_label: "Delete".into(),
        files: vec!["AutoSave_01".into(), "Caesar_Conquest".into(), "QuickSave".into()],
        selected,
    }
}

fn scenario_snapshot(selected: Option<usize>) -> Snapshot {
    Snapshot {
        title: "Play Scenario".into(),
        list_label: "Scenarios:".into(),
        load_label: "Load".into(),
        cancel_label: "Cancel".into(),
        delete_label: "Delete".into(),
        files: vec!["Battle_of_Troy".into(), "Pacific_Landing".into()],
        selected,
    }
}

fn screen(kind: FilePickerKind, snap: Snapshot) -> FilePicker {
    theme::load_test_fonts();
    FilePicker::new(kind, Assets::synthetic(), snap)
}

fn simulator(s: &FilePicker) -> Simulator<'_, Message, Theme, Cpu> {
    Simulator::with_size(Settings::default(), SIZE, s.view::<Cpu>(SIZE))
}

// ---- Level 1: logic

#[test]
fn the_buttons_events_are_their_factorys() {
    let game = GameState { screen_active: true, in_editor: false };
    let events = |kind: FilePickerKind, game| kind.buttons().map(|c| kind.control_event(c, game));
    assert_eq!(
        events(FilePickerKind::LoadGame, game),
        [41, 43, 44].map(|id| Some(sp_load_event_for(id))),
        "form 13's Load, Cancel, Delete"
    );
    assert_eq!(FilePickerKind::LoadGame.buttons(), [1, 2, 3]);
    assert_eq!(
        events(FilePickerKind::Scenario, game),
        [101, 103, 104].map(|id| Some(scenario_load_event_for(id))),
        "form 20's"
    );
    assert_eq!(FilePickerKind::Scenario.buttons(), [0, 1, 2]);
    // form 4: Cancel opens the form the load was made for (the factory's EEUIECancel); in the editor before the game
    // screen its Load loads a scenario
    assert_eq!(
        events(FilePickerKind::InGameLoad, game),
        [
            Some(save_load_event_for(13, true, false)),
            Some(EE_SCREENS_CPP_CANCEL_LOAD),
            Some(save_load_event_for(11, true, false))
        ]
    );
    assert_eq!(FilePickerKind::InGameLoad.control_event(1, game), Some(EE_SCREENS_SL_LOAD_GAME));
    let editor = GameState { screen_active: false, in_editor: true };
    assert_eq!(FilePickerKind::InGameLoad.control_event(1, editor), Some(EE_SCREENS_SL_LOAD_SCENARIO));
    // no event: the list, the labels
    for control in [4, 5, 6] {
        assert_eq!(FilePickerKind::InGameLoad.control_event(control, game), None);
    }
}

#[test]
fn buttons_press_their_controls() {
    for kind in [FilePickerKind::LoadGame, FilePickerKind::InGameLoad, FilePickerKind::Scenario] {
        let mut s = screen(kind, load_game_snapshot(Some(0)));
        let [load, cancel, delete] = kind.buttons();
        assert_eq!(s.update(Message::Load), vec![Action::Press(load)]);
        assert_eq!(s.update(Message::Cancel), vec![Action::Press(cancel)]);
        assert_eq!(s.update(Message::Delete), vec![Action::Press(delete)]);
    }
    let mut in_game = screen(FilePickerKind::InGameLoad, load_game_snapshot(Some(0)));
    assert_eq!(
        in_game.update(Message::SelectFile(0)),
        vec![Action::SelectLine { form: 4, control: 4, line: 0 }, Action::Press(1)]
    );
}

#[test]
fn selecting_file_updates_selection_and_second_click_loads() {
    let mut s = screen(FilePickerKind::LoadGame, load_game_snapshot(None));
    assert_eq!(s.selected(), None);
    assert_eq!(s.files().len(), 3);

    // First click selects line 1
    assert_eq!(s.update(Message::SelectFile(1)), vec![Action::SelectLine { form: 13, control: 4, line: 1 }]);
    assert_eq!(s.selected(), Some(1));

    // Second click on already-selected line 1 triggers load
    assert_eq!(
        s.update(Message::SelectFile(1)),
        vec![Action::SelectLine { form: 13, control: 4, line: 1 }, Action::Press(1)]
    );

    // Out-of-bounds index is ignored
    assert!(s.update(Message::SelectFile(99)).is_empty());
    assert_eq!(s.selected(), Some(1));
}

#[test]
fn snapshot_reads_strings_files_and_selection_from_model() {
    let mut model = crate::iced_ui::nav::Model::default();
    let read = |kind, model: &crate::iced_ui::nav::Model| {
        let mut snap = Snapshot::localized(kind, |id| format!("S{id}"));
        snap.read_model(kind, model);
        snap
    };
    let control = FilePickerKind::LoadGame.list_control();
    model.list_append(control, b"Alpha");
    model.list_append(control, b"Beta");
    model.list_select(control, 1, false);
    let snap = read(FilePickerKind::LoadGame, &model);
    assert_eq!(snap.title, "S7059");
    assert_eq!(snap.list_label, "S7005");
    assert_eq!(snap.load_label, "S7000");
    assert_eq!(snap.cancel_label, "S7004");
    assert_eq!(snap.delete_label, "S7003");
    assert_eq!(snap.files, ["Alpha", "Beta"]);
    assert_eq!(snap.selected, Some(1));

    model.list_clear(control);
    model.list_append(control, b"QuickSave");
    model.list_select(control, 0, false);
    let ig = read(FilePickerKind::InGameLoad, &model);
    assert_eq!(ig.title, "S7059");
    assert_eq!(ig.list_label, "S7005");
    assert_eq!(ig.files, ["QuickSave"]);
    assert_eq!(ig.selected, Some(0));
    // the lobby's load screen titles form 4 itself (its label, the model's)
    model.set_label(FilePickerKind::InGameLoad.text_controls()[0], b"Play Scenario");
    assert_eq!(read(FilePickerKind::InGameLoad, &model).title, "Play Scenario");

    let scen = read(FilePickerKind::Scenario, &model);
    assert_eq!(scen.title, "S7082");
    assert_eq!(scen.list_label, "S7081");
    assert!(scen.files.is_empty());
    assert_eq!(scen.selected, None);
}

#[test]
fn layout_scales_fractionally_with_viewport() {
    let r = theme::scale_frac_rect(RECT_BTN_LOAD, Size::new(800.0, 600.0));
    assert_eq!(r.x, 300.0);
    assert_eq!(r.y, 556.0);
    let r2 = theme::scale_frac_rect(RECT_PANEL, SIZE);
    assert_eq!(r2, iced_core::Rectangle { x: 128.0, y: 96.0, width: 769.0, height: 596.0 });
}

// ---- Level 2: interaction

#[test]
fn every_button_clicks_to_its_message() {
    for kind in [FilePickerKind::LoadGame, FilePickerKind::InGameLoad, FilePickerKind::Scenario] {
        let s = screen(kind, load_game_snapshot(Some(0)));
        for (label, expected) in [("Load", Message::Load), ("Cancel", Message::Cancel), ("Delete", Message::Delete)] {
            let mut ui = simulator(&s);
            ui.click(label).unwrap_or_else(|e| panic!("{label}: {e:?}"));
            let messages: Vec<Message> = ui.into_messages().collect();
            assert_eq!(messages, vec![expected], "{kind:?} {label}");
        }
    }
}

#[test]
fn clicking_a_file_row_emits_select_file() {
    let s = screen(FilePickerKind::Scenario, scenario_snapshot(Some(0)));
    let mut ui = simulator(&s);
    ui.click("Pacific_Landing").expect("click scenario row");
    let messages: Vec<Message> = ui.into_messages().collect();
    assert_eq!(messages, vec![Message::SelectFile(1)]);
}

#[test]
fn the_fixture_lists_controls_in_toolkit_order() {
    for (kind, snap) in [
        (FilePickerKind::LoadGame, load_game_snapshot(Some(1))),
        (FilePickerKind::InGameLoad, load_game_snapshot(Some(1))),
        (FilePickerKind::Scenario, scenario_snapshot(Some(0))),
    ] {
        let s = screen(kind, snap);
        let mut renderer = Cpu::new(iced_core::Font::DEFAULT, iced_core::Pixels(16.0));
        let found = ee_iced::probe::probe(s.view::<Cpu>(SIZE), SIZE, &mut renderer);
        let keys: Vec<&str> = found.iter().map(|p| p.key).collect();
        assert_eq!(keys, ["load", "cancel", "delete", "file_list"], "{kind:?}");
        assert_eq!(found[0].label, "Load");
        assert_eq!(found[1].label, "Cancel");
        assert_eq!(found[2].label, "Delete");
    }
}

// ---- Level 3: pixels

fn check(ui: &mut Simulator<'_, Message, Theme, Cpu>, name: &str) -> String {
    crate::iced_ui::golden::check(ui, name)
}

#[test]
fn pixels_load_game_and_scenario_picker() {
    let load_plain = {
        let s = screen(FilePickerKind::LoadGame, load_game_snapshot(None));
        let mut ui = simulator(&s);
        check(&mut ui, "load_game_plain")
    };
    let load_selected = {
        let s = screen(FilePickerKind::LoadGame, load_game_snapshot(Some(1)));
        let mut ui = simulator(&s);
        check(&mut ui, "load_game_selected")
    };
    let in_game_plain = {
        let s = screen(FilePickerKind::InGameLoad, load_game_snapshot(None));
        let mut ui = simulator(&s);
        check(&mut ui, "in_game_load_plain")
    };
    let in_game_selected = {
        let s = screen(FilePickerKind::InGameLoad, load_game_snapshot(Some(1)));
        let mut ui = simulator(&s);
        check(&mut ui, "in_game_load_selected")
    };
    let scen_plain = {
        let s = screen(FilePickerKind::Scenario, scenario_snapshot(Some(0)));
        let mut ui = simulator(&s);
        check(&mut ui, "scenario_picker_plain")
    };
    assert_ne!(load_plain, load_selected);
    assert_ne!(load_plain, in_game_plain);
    assert_ne!(in_game_plain, in_game_selected);
    assert_ne!(load_plain, scen_plain);
}

#[test]
fn layout_fits_viewport_at_800x600_and_1920x1080() {
    let s = screen(FilePickerKind::LoadGame, load_game_snapshot(Some(0)));
    crate::iced_ui::golden::assert_layout_at_800x600_and_1920x1080("file_picker_load", |size| s.view::<Cpu>(size));
    let s_ig = screen(FilePickerKind::InGameLoad, load_game_snapshot(Some(0)));
    crate::iced_ui::golden::assert_layout_at_800x600_and_1920x1080("file_picker_in_game_load", |size| {
        s_ig.view::<Cpu>(size)
    });
    let s2 = screen(FilePickerKind::Scenario, scenario_snapshot(Some(0)));
    crate::iced_ui::golden::assert_layout_at_800x600_and_1920x1080("file_picker_scenario", |size| s2.view::<Cpu>(size));
}
