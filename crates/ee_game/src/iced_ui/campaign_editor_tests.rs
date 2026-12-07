//! Unit tests (Levels 1–3) for the iced Campaign Editor screen (`campaign_editor.rs`, form 24).

use std::collections::BTreeMap;

use super::*;
use crate::screens::campaign_editor::event_for_control;
use ee_iced::Rgba;
use iced_core::{Font, Pixels, Settings, Theme};
use iced_test::simulator::Simulator;

type Cpu = iced_tiny_skia::Renderer;

const SIZE: Size = Size::new(1024.0, 768.0);

#[derive(Default)]
struct FakeCampaignEditorHost {
    edits: BTreeMap<u32, String>,
    lists: BTreeMap<u32, Vec<String>>,
    selected: BTreeMap<u32, usize>,
    combos: BTreeMap<u32, Vec<String>>,
    combo_sel: BTreeMap<u32, usize>,
    unlocked: bool,
}

impl FakeCampaignEditorHost {
    fn sample() -> Self {
        let mut h = Self { unlocked: true, ..Default::default() };
        h.edits.insert(CTL_NAME_EDIT, "Greek Odyssey".into());
        h.edits.insert(CTL_CIVILIZATION_EDIT, "Ancient Greece".into());
        h.edits.insert(CTL_AUTHOR_EDIT, "Homer".into());
        h.edits.insert(CTL_EMAIL_EDIT, "homer@athens.gr".into());
        h.edits.insert(CTL_DESCRIPTION_EDIT, "A three-part Bronze Age campaign.".into());
        h.combos.insert(CTL_BACKGROUND_COMBO, vec!["(None)".into(), "greece_bg.jpg".into(), "rome_bg.jpg".into()]);
        h.combo_sel.insert(CTL_BACKGROUND_COMBO, 1);
        h.lists.insert(CTL_FILE_LIST, vec!["Greek Odyssey.eec".into(), "Roman Triumph.eec".into()]);
        h.selected.insert(CTL_FILE_LIST, 0);
        h.lists.insert(CTL_AVAILABLE_LIST, vec!["Troy.scn".into(), "Marathon.scn".into(), "Thermopylae.scn".into()]);
        h.selected.insert(CTL_AVAILABLE_LIST, 2);
        h.lists.insert(CTL_SCENARIOS_LIST, vec!["Troy.scn".into(), "Marathon.scn".into()]);
        h.selected.insert(CTL_SCENARIOS_LIST, 1);
        h.lists.insert(CTL_ASSETS_LIST, vec!["greece_bg.jpg".into(), "briefing.mp3".into()]);
        h
    }
}

impl CampaignEditorUiHost for FakeCampaignEditorHost {
    fn string(&mut self, _id: u32) -> String {
        String::new()
    }

    fn edit_text(&mut self, control: u32) -> String {
        self.edits.get(&control).cloned().unwrap_or_default()
    }

    fn list_lines(&mut self, control: u32) -> Vec<String> {
        self.lists.get(&control).cloned().unwrap_or_default()
    }

    fn list_selected(&mut self, control: u32) -> Option<usize> {
        self.selected.get(&control).copied()
    }

    fn combo_lines(&mut self, control: u32) -> Vec<String> {
        self.combos.get(&control).cloned().unwrap_or_default()
    }

    fn combo_selected(&mut self, control: u32) -> Option<usize> {
        self.combo_sel.get(&control).copied()
    }

    fn is_unlocked(&mut self) -> bool {
        self.unlocked
    }
}

fn synthetic_assets() -> Assets {
    let mut pixels = Vec::with_capacity(64 * 64 * 4);
    for y in 0..64u32 {
        for x in 0..64u32 {
            let color = if x >= 57 {
                [160, 185, 195, 255]
            } else if (49..56).contains(&x) && y < 7 {
                [210, 225, 230, 255]
            } else if x < 28 && y < 38 {
                [190, 190, 175, 255]
            } else {
                [0, 0, 0, 0]
            };
            pixels.extend_from_slice(&color);
        }
    }
    Assets { panel: PanelSkin::cut(&Rgba { width: 64, height: 64, pixels }) }
}

fn check_snapshot(ui: &mut Simulator<'_, Message, Theme, Cpu>, name: &str) -> String {
    let path = format!("{}/snapshots/{name}", env!("CARGO_MANIFEST_DIR"));
    let snapshot = ui.snapshot(&Theme::Dark).expect("a snapshot");
    assert!(
        snapshot.matches_hash(&path).expect("the golden"),
        "{name}: the pixels changed (snapshots/{name}-tiny-skia.sha256)"
    );
    std::fs::read_to_string(format!("{path}-tiny-skia.sha256")).expect("the golden")
}

// =====================================================================================================================
// Level 1: Logic, Host Reads, Scenario Add/Remove/Reorder, and Event-Code Verification
// =====================================================================================================================

#[test]
fn snapshot_reads_host_and_handles_empty_defaults() {
    let mut host = FakeCampaignEditorHost::sample();
    let snap = Snapshot::read(&mut host);
    assert_eq!(snap.name, "Greek Odyssey");
    assert_eq!(snap.author, "Homer");
    assert_eq!(snap.selected_background, 1);
    assert_eq!(snap.campaigns.len(), 2);
    assert_eq!(snap.campaign_scenarios, vec!["Troy.scn", "Marathon.scn"]);
    assert!(snap.unlocked);

    let mut empty = FakeCampaignEditorHost::default();
    let snap_empty = Snapshot::read(&mut empty);
    assert_eq!(snap_empty.backgrounds, vec!["(None)"]);
    assert!(!snap_empty.unlocked);
    assert!(snap_empty.status_text.contains("Locked"));
}

#[test]
fn update_handles_metadata_scenario_reorder_and_matches_toolkit_event_ids() {
    let mut host = FakeCampaignEditorHost::sample();
    let mut screen = CampaignEditorScreen::new(synthetic_assets(), Snapshot::read(&mut host));

    // Metadata edits
    assert_eq!(
        screen.update(Message::NameChanged("Iliad".into())),
        vec![
            Action::SetEditText { control: CTL_NAME_EDIT, text: "Iliad".into() },
            Action::Event(event_for_control(192)),
        ]
    );
    assert_eq!(
        screen.update(Message::DescriptionChanged("Siege of Troy".into())),
        vec![Action::SetEditText { control: CTL_DESCRIPTION_EDIT, text: "Siege of Troy".into() }]
    );

    // Background cycling
    assert_eq!(
        screen.update(Message::CycleBackground(1)),
        vec![Action::SelectComboLine { control: CTL_BACKGROUND_COMBO, line: 2 }]
    );
    assert_eq!(screen.snapshot().selected_background, 2);

    // Add scenario (Thermopylae.scn is selected at index 2)
    assert_eq!(screen.update(Message::AddScenario), vec![Action::Event(event_for_control(190))]);
    assert_eq!(screen.snapshot().campaign_scenarios, vec!["Troy.scn", "Marathon.scn", "Thermopylae.scn"]);
    assert_eq!(screen.snapshot().selected_scenario, Some(2));

    // Move Up (Thermopylae moves from 2 -> 1)
    assert_eq!(screen.update(Message::MoveScenarioUp), vec![Action::Event(event_for_control(195))]);
    assert_eq!(screen.snapshot().campaign_scenarios, vec!["Troy.scn", "Thermopylae.scn", "Marathon.scn"]);
    assert_eq!(screen.snapshot().selected_scenario, Some(1));

    // Move Down (Thermopylae moves back 1 -> 2)
    assert_eq!(screen.update(Message::MoveScenarioDown), vec![Action::Event(event_for_control(196))]);
    assert_eq!(screen.snapshot().campaign_scenarios, vec!["Troy.scn", "Marathon.scn", "Thermopylae.scn"]);
    assert_eq!(screen.snapshot().selected_scenario, Some(2));

    // Remove scenario
    assert_eq!(screen.update(Message::RemoveScenario), vec![Action::Event(event_for_control(197))]);
    assert_eq!(screen.snapshot().campaign_scenarios, vec!["Troy.scn", "Marathon.scn"]);

    // Campaign file actions & navigation match dbuicontrolevents 191, 193, 194, 198, 199, 200, 202
    assert_eq!(screen.update(Message::NewCampaign), vec![Action::Event(event_for_control(202))]);
    assert_eq!(screen.update(Message::SaveCampaign), vec![Action::Event(event_for_control(193))]);
    assert_eq!(screen.update(Message::DeleteCampaign), vec![Action::Event(event_for_control(191))]);
    assert_eq!(
        screen.update(Message::SelectCampaign(1)),
        vec![Action::SelectListLine { control: CTL_FILE_LIST, line: 1 }, Action::Event(event_for_control(194))]
    );
    assert_eq!(screen.update(Message::OpenScenarioEditor), vec![Action::Event(event_for_control(199))]);
    assert_eq!(screen.update(Message::CloseToMainMenu), vec![Action::Event(event_for_control(198))]);
    screen.update(Message::PasswordChanged("secret".into()));
    assert_eq!(
        screen.update(Message::SubmitPassword),
        vec![
            Action::SetEditText { control: CTL_PASSWORD_EDIT, text: "secret".into() },
            Action::Event(event_for_control(200))
        ]
    );
}

// =====================================================================================================================
// Level 2 & 3: Simulator Interaction, Probe Discovery, and CPU Golden Snapshots
// =====================================================================================================================

#[test]
fn simulator_probes_and_clicks_campaign_editor() {
    theme::load_test_fonts();
    let mut host = FakeCampaignEditorHost::sample();
    let screen = CampaignEditorScreen::new(synthetic_assets(), Snapshot::read(&mut host));

    let mut renderer = Cpu::new(Font::with_name("Fira Sans"), Pixels(16.0));
    let probed = ee_iced::probe::probe(screen.view::<Cpu>(SIZE), SIZE, &mut renderer);
    let keys: Vec<&str> = probed.iter().map(|p| p.key).collect();
    for expected in [
        "ce_input_name",
        "ce_input_civ",
        "ce_input_author",
        "ce_input_email",
        "ce_input_description",
        "ce_btn_new",
        "ce_btn_save",
        "ce_btn_delete",
        "ce_list_campaigns",
        "ce_list_available",
        "ce_list_scenarios",
        "ce_list_assets",
        "ce_btn_add",
        "ce_btn_remove",
        "ce_btn_move_up",
        "ce_btn_move_down",
        "ce_btn_editor",
        "ce_btn_main_menu",
    ] {
        assert!(keys.contains(&expected), "missing probe key {expected}");
    }

    let mut ui: Simulator<'_, Message, Theme, Cpu> =
        Simulator::with_size(Settings::default(), SIZE, screen.view::<Cpu>(SIZE));
    ui.click("Add >>").expect("click Add >>");
    ui.click("Save").expect("click Save");
    ui.click("Main Menu").expect("click Main Menu");
    let msgs: Vec<Message> = ui.into_messages().collect();
    assert!(msgs.contains(&Message::AddScenario));
    assert!(msgs.contains(&Message::SaveCampaign));
    assert!(msgs.contains(&Message::CloseToMainMenu));
}

#[test]
fn golden_snapshots_for_campaign_editor() {
    theme::load_test_fonts();
    let mut host = FakeCampaignEditorHost::sample();
    let mut screen = CampaignEditorScreen::new(synthetic_assets(), Snapshot::read(&mut host));

    let h_plain = {
        let mut ui_plain: Simulator<'_, Message, Theme, Cpu> =
            Simulator::with_size(Settings::default(), SIZE, screen.view::<Cpu>(SIZE));
        check_snapshot(&mut ui_plain, "campaign_editor_plain")
    };

    // Mutate state (add scenario + move up) and verify a distinct golden snapshot
    screen.update(Message::AddScenario);
    screen.update(Message::MoveScenarioUp);
    let h_edited = {
        let mut ui_edited: Simulator<'_, Message, Theme, Cpu> =
            Simulator::with_size(Settings::default(), SIZE, screen.view::<Cpu>(SIZE));
        check_snapshot(&mut ui_edited, "campaign_editor_edited")
    };

    assert_ne!(h_plain, h_edited, "edited campaign editor should render different pixels");
}
