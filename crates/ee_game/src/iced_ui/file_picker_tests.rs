//! The iced Single Player Load Game (form 13), In-Game Load Game (form 4), and Scenario Picker (form 20) screens:
//! logic, host snapshot reading, layout scaling, headless simulator interaction on the CPU renderer, fixture probe
//! order, and pixel snapshots in `crates/ee_game/snapshots/`.

use super::*;
use crate::screens::save_load::{save_load_event_for, scenario_load_event_for, sp_load_event_for};
use iced_core::{Settings, Theme};
use iced_test::simulator::Simulator;

type Cpu = iced_tiny_skia::Renderer;

const SIZE: Size = Size::new(1024.0, 768.0);

struct FakeSaveLoadHost {
    files: Vec<String>,
    selected: Option<u32>,
    in_editor: bool,
    screen_active: bool,
}

impl SaveLoadHost for FakeSaveLoadHost {
    fn call(&mut self, op: u32, _a: u32, _b: u32, _c: u32) -> u32 {
        match op {
            EE_SCREENS_OP_FORM_LIST_COUNT => self.files.len() as u32,
            EE_SCREENS_OP_FORM_LIST_SELECTED => self.selected.unwrap_or(u32::MAX),
            EE_SCREENS_GAME_IN_EDITOR => u32::from(self.in_editor),
            EE_SCREENS_GAME_SCREEN_ACTIVE => u32::from(self.screen_active),
            _ => 0,
        }
    }

    fn text(&mut self, which: u32, arg: u32) -> Vec<u8> {
        if which == EE_SCREENS_TEXT_FORM_LIST_DATA {
            let line = (arg & 0xffff) as usize;
            return self.files.get(line).map(|s| s.as_bytes().to_vec()).unwrap_or_default();
        }
        Vec::new()
    }

    fn put_text(&mut self, _which: u32, _arg: u32, _text: &[u8]) -> u32 {
        0
    }

    fn string(&mut self, id: u32) -> Vec<u8> {
        format!("S{id}").into_bytes()
    }
}

fn load_game_snapshot(selected: Option<usize>) -> Snapshot {
    Snapshot {
        title: "Load Saved Game".into(),
        list_label: "Saved Games:".into(),
        load_label: "Load".into(),
        cancel_label: "Cancel".into(),
        delete_label: "Delete".into(),
        files: vec!["AutoSave_01".into(), "Caesar_Conquest".into(), "QuickSave".into()],
        selected,
        in_editor: false,
        screen_active: true,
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
        in_editor: false,
        screen_active: false,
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
fn toolkit_events_match_save_load_factories() {
    assert_eq!(FilePickerKind::LoadGame.load_event(), sp_load_event_for(41));
    assert_eq!(FilePickerKind::LoadGame.load_event(), sp_load_event_for(42));
    assert_eq!(FilePickerKind::LoadGame.cancel_event(), sp_load_event_for(43));
    assert_eq!(FilePickerKind::LoadGame.delete_event(), sp_load_event_for(44));

    assert_eq!(FilePickerKind::InGameLoad.load_event(), save_load_event_for(13, true, false));
    assert_eq!(FilePickerKind::InGameLoad.load_event(), save_load_event_for(17, true, false));
    assert_eq!(FilePickerKind::InGameLoad.cancel_event(), save_load_event_for(15, true, false));
    assert_eq!(FilePickerKind::InGameLoad.delete_event(), save_load_event_for(11, true, false));

    assert_eq!(FilePickerKind::Scenario.load_event(), scenario_load_event_for(101));
    assert_eq!(FilePickerKind::Scenario.load_event(), scenario_load_event_for(102));
    assert_eq!(FilePickerKind::Scenario.cancel_event(), scenario_load_event_for(103));
    assert_eq!(FilePickerKind::Scenario.delete_event(), scenario_load_event_for(104));
}

#[test]
fn buttons_emit_their_save_load_events() {
    for kind in [FilePickerKind::LoadGame, FilePickerKind::Scenario] {
        let mut s = screen(kind, load_game_snapshot(Some(0)));
        assert_eq!(s.update(Message::Load), vec![Action::Event(kind.load_event())]);
        assert_eq!(s.update(Message::Cancel), vec![Action::Event(kind.cancel_event())]);
        assert_eq!(s.update(Message::Delete), vec![Action::Event(kind.delete_event())]);
    }
    // Form 4 (InGameLoad): Cancel triggers toolkit control 2 (`EEUIECancel`); editor mode loads scenario.
    let mut in_game = screen(FilePickerKind::InGameLoad, load_game_snapshot(Some(0)));
    assert_eq!(in_game.update(Message::Load), vec![Action::Event(EE_SCREENS_SL_LOAD_GAME)]);
    assert_eq!(in_game.update(Message::Cancel), vec![Action::TriggerControl(IN_GAME_LOAD_CANCEL_CONTROL)]);
    assert_eq!(in_game.update(Message::Delete), vec![Action::Event(EE_SCREENS_SL_DELETE)]);

    let mut editor_snap = load_game_snapshot(Some(0));
    editor_snap.in_editor = true;
    editor_snap.screen_active = false;
    let mut in_editor = screen(FilePickerKind::InGameLoad, editor_snap);
    assert_eq!(in_editor.update(Message::Load), vec![Action::Event(EE_SCREENS_SL_LOAD_SCENARIO)]);
    assert_eq!(
        in_editor.update(Message::SelectFile(0)),
        vec![Action::SelectLine { form: 4, control: 4, line: 0 }, Action::Event(EE_SCREENS_SL_LOAD_SCENARIO)]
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
        vec![Action::SelectLine { form: 13, control: 4, line: 1 }, Action::Event(EE_SCREENS_SPL_LOAD),]
    );

    // Out-of-bounds index is ignored
    assert!(s.update(Message::SelectFile(99)).is_empty());
    assert_eq!(s.selected(), Some(1));
}

#[test]
fn snapshot_reads_strings_files_and_selection_from_host() {
    let mut host = FakeSaveLoadHost {
        files: vec!["Alpha".into(), "Beta".into()],
        selected: Some(1),
        in_editor: false,
        screen_active: true,
    };
    let snap = Snapshot::read(&mut host, FilePickerKind::LoadGame);
    assert_eq!(snap.title, "S7059");
    assert_eq!(snap.list_label, "S7005");
    assert_eq!(snap.load_label, "S7000");
    assert_eq!(snap.cancel_label, "S7004");
    assert_eq!(snap.delete_label, "S7003");
    assert_eq!(snap.files, ["Alpha", "Beta"]);
    assert_eq!(snap.selected, Some(1));

    let mut ig_host =
        FakeSaveLoadHost { files: vec!["QuickSave".into()], selected: Some(0), in_editor: true, screen_active: false };
    let ig = Snapshot::read(&mut ig_host, FilePickerKind::InGameLoad);
    assert_eq!(ig.title, "S7059");
    assert_eq!(ig.list_label, "S7005");
    assert_eq!(ig.files, ["QuickSave"]);
    assert_eq!(ig.selected, Some(0));
    assert!(ig.in_editor);
    assert!(!ig.screen_active);

    let mut empty_host = FakeSaveLoadHost { files: Vec::new(), selected: None, in_editor: false, screen_active: false };
    let scen = Snapshot::read(&mut empty_host, FilePickerKind::Scenario);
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
