//! Unit tests (Levels 1–3) for the iced In-Game Save Game dialog (form 3, `in_game_scenario_save_game_screen`).

use super::*;
use crate::screens::save_load::save_load_event_for;
use iced_core::{Settings, Theme};
use iced_test::simulator::Simulator;

type Cpu = iced_tiny_skia::Renderer;

const SIZE: Size = Size::new(1024.0, 768.0);

struct FakeSaveHost {
    files: Vec<String>,
    selected: u32,
    edit_text: String,
    in_editor: bool,
}

impl SaveLoadHost for FakeSaveHost {
    fn call(&mut self, op: u32, _a: u32, _b: u32, _c: u32) -> u32 {
        match op {
            EE_SCREENS_OP_FORM_LIST_COUNT => self.files.len() as u32,
            EE_SCREENS_OP_FORM_LIST_SELECTED => self.selected,
            EE_SCREENS_GAME_IN_EDITOR => self.in_editor as u32,
            _ => 0,
        }
    }

    fn text(&mut self, which: u32, arg: u32) -> Vec<u8> {
        match which {
            EE_SCREENS_TEXT_EDIT => self.edit_text.as_bytes().to_vec(),
            EE_SCREENS_TEXT_FORM_LIST_DATA => {
                let idx = (arg & 0xffff) as usize;
                self.files.get(idx).map_or(Vec::new(), |s| s.as_bytes().to_vec())
            }
            _ => Vec::new(),
        }
    }

    fn put_text(&mut self, _which: u32, _arg: u32, _text: &[u8]) -> u32 {
        0
    }

    fn string(&mut self, id: u32) -> Vec<u8> {
        format!("S{id}").into_bytes()
    }
}

fn sample_snapshot(in_editor: bool) -> Snapshot {
    Snapshot {
        title: "Save".into(),
        save_as_label: "Save As:".into(),
        list_label: "Saved Games".into(),
        delete_label: "Delete".into(),
        save_label: "Save".into(),
        cancel_label: "Cancel".into(),
        file_name: "QuickSave".into(),
        files: vec!["AutoSave".into(), "QuickSave".into(), "Roman_Epoch4".into()],
        selected: Some(1),
        in_editor,
    }
}

fn simulator(s: &SaveGameDialog) -> Simulator<'_, Message, Theme, Cpu> {
    Simulator::with_size(Settings::default(), SIZE, s.view::<Cpu>(SIZE))
}

// ---- Level 1: Logic

#[test]
fn snapshot_read_populates_labels_files_and_edit_text() {
    let mut host = FakeSaveHost {
        files: vec!["Alpha".into(), "Beta".into()],
        selected: 0,
        edit_text: "Alpha".into(),
        in_editor: false,
    };
    let snap = Snapshot::read(&mut host);
    assert_eq!(snap.title, "S7001");
    assert_eq!(snap.save_as_label, "S7002");
    assert_eq!(snap.delete_label, "S7003");
    assert_eq!(snap.cancel_label, "S7004");
    assert_eq!(snap.list_label, "S7005");
    assert_eq!(snap.file_name, "Alpha");
    assert_eq!(snap.files, vec!["Alpha", "Beta"]);
    assert_eq!(snap.selected, Some(0));
    assert!(!snap.in_editor);
}

#[test]
fn update_actions_match_save_load_events_for_game_and_editor() {
    theme::load_test_fonts();
    let mut game_dlg = SaveGameDialog::new(Assets::synthetic(), sample_snapshot(false));
    assert_eq!(game_dlg.update(Message::Save), vec![Action::Event(save_load_event_for(14, true, false))]);
    assert_eq!(game_dlg.update(Message::Delete), vec![Action::Event(save_load_event_for(12, true, false))]);
    assert_eq!(game_dlg.update(Message::Cancel), vec![Action::Event(save_load_event_for(16, true, false))]);

    let mut editor_dlg = SaveGameDialog::new(Assets::synthetic(), sample_snapshot(true));
    assert_eq!(editor_dlg.update(Message::Save), vec![Action::Event(save_load_event_for(14, false, true))]);
}

#[test]
fn selecting_file_updates_edit_box_and_second_click_saves() {
    theme::load_test_fonts();
    let mut dlg = SaveGameDialog::new(Assets::synthetic(), sample_snapshot(false));
    // Clicking a different file selects it and copies its name into the Save As box.
    let first = dlg.update(Message::SelectFile(2));
    assert_eq!(dlg.selected(), Some(2));
    assert_eq!(dlg.file_name(), "Roman_Epoch4");
    assert_eq!(
        first,
        vec![
            Action::SelectLine { form: FORM_SAVE_GAME, control: CONTROL_FILE_LIST, line: 2 },
            Action::SetEditText { control: CONTROL_SAVE_NAME, text: "Roman_Epoch4".into() },
            Action::Event(EE_SCREENS_SL_DISPLAY_NEW_FILE),
        ]
    );
    // Second click on the same file also dispatches Save.
    let second = dlg.update(Message::SelectFile(2));
    assert_eq!(second.last(), Some(&Action::Event(EE_SCREENS_SL_SAVE_GAME)));
}

#[test]
fn typing_name_emits_set_edit_text_and_refresh_preserves_in_progress_text() {
    theme::load_test_fonts();
    let mut dlg = SaveGameDialog::new(Assets::synthetic(), sample_snapshot(false));
    assert_eq!(
        dlg.update(Message::NameChanged("MyEmpire".into())),
        vec![Action::SetEditText { control: CONTROL_SAVE_NAME, text: "MyEmpire".into() }]
    );
    assert_eq!(dlg.file_name(), "MyEmpire");
    dlg.refresh_list(sample_snapshot(false));
    assert_eq!(dlg.file_name(), "MyEmpire");
}

// ---- Level 2: Interaction

#[test]
fn buttons_and_list_rows_click_and_probe_matches() {
    theme::load_test_fonts();
    let dlg = SaveGameDialog::new(Assets::synthetic(), sample_snapshot(false));

    let mut ui = simulator(&dlg);
    ui.find("Save As:").expect("save as label");
    ui.find("Saved Games").expect("list label");
    ui.click("Delete").expect("Delete button");
    let msgs: Vec<Message> = ui.into_messages().collect();
    assert_eq!(msgs, vec![Message::Delete]);

    let mut ui = simulator(&dlg);
    ui.click("Cancel").expect("Cancel button");
    let msgs: Vec<Message> = ui.into_messages().collect();
    assert_eq!(msgs, vec![Message::Cancel]);

    let mut ui = simulator(&dlg);
    ui.click("Roman_Epoch4").expect("file list item");
    let msgs: Vec<Message> = ui.into_messages().collect();
    assert_eq!(msgs, vec![Message::SelectFile(2)]);

    let mut renderer = Cpu::new(iced_core::Font::DEFAULT, iced_core::Pixels(16.0));
    let found = ee_iced::probe::probe(dlg.view::<Cpu>(SIZE), SIZE, &mut renderer);
    let keys: Vec<&str> = found.iter().map(|p| p.key).collect();
    assert_eq!(keys, vec!["save_name", "file_list", "delete", "save", "cancel"]);
    assert_eq!(found[2].bounds, delete_button_rect(SIZE));
    assert_eq!(found[3].bounds, save_button_rect(SIZE));
    assert_eq!(found[4].bounds, cancel_button_rect(SIZE));
}

// ---- Level 3: Pixels

fn check(ui: &mut Simulator<'_, Message, Theme, Cpu>, name: &str) -> String {
    let path = format!("{}/snapshots/{name}", env!("CARGO_MANIFEST_DIR"));
    let snapshot = ui.snapshot(&Theme::Dark).expect("a snapshot");
    assert!(
        snapshot.matches_hash(&path).expect("the golden"),
        "{name}: the pixels changed (snapshots/{name}-tiny-skia.sha256)"
    );
    std::fs::read_to_string(format!("{path}-tiny-skia.sha256")).expect("the golden")
}

#[test]
fn pixels_populated_and_empty() {
    theme::load_test_fonts();
    let populated = {
        let dlg = SaveGameDialog::new(Assets::synthetic(), sample_snapshot(false));
        let mut ui = simulator(&dlg);
        check(&mut ui, "save_game_populated")
    };
    let empty = {
        let mut snap = sample_snapshot(false);
        snap.files.clear();
        snap.selected = None;
        snap.file_name.clear();
        let dlg = SaveGameDialog::new(Assets::synthetic(), snap);
        let mut ui = simulator(&dlg);
        check(&mut ui, "save_game_empty")
    };
    assert_ne!(populated, empty);
}
