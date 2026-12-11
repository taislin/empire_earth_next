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
    strings: BTreeMap<u32, String>,
    edits: BTreeMap<u32, String>,
    lists: BTreeMap<u32, Vec<String>>,
    selected: BTreeMap<u32, usize>,
    combos: BTreeMap<u32, Vec<String>>,
    combo_sel: BTreeMap<u32, usize>,
    unlocked: bool,
}

impl FakeCampaignEditorHost {
    fn with_strings() -> Self {
        let mut h = Self::default();
        for (id, s) in [
            (7084, "Campaign Name"),
            (7064, "Civilization Name"),
            (7086, "Author's Name"),
            (7087, "Author's E-mail"),
            (7169, "Background Image"),
            (30205, "Password:"),
            (7042, "Campaigns"),
            (7088, "Campaign Description"),
            (7089, "Available Scenarios"),
            (7090, "Scenarios in Campaign"),
            (7128, "Custom Assets"),
            (7033, "New"),
            (7001, "Save"),
            (7003, "Delete"),
            (7021, "OK"),
            (7035, "Add"),
            (7036, "Remove"),
            (7091, "Up"),
            (7092, "Down"),
            (7063, "Back"),
            (30202, "Scenario Editor"),
            (20009, "<NONE>"),
        ] {
            h.strings.insert(id, s.into());
        }
        h
    }

    fn sample() -> Self {
        let mut h = Self { unlocked: true, ..Self::with_strings() };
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
    fn string(&mut self, id: u32) -> String {
        self.strings.get(&id).cloned().unwrap_or_default()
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
    let background = Rgba { width: 16, height: 16, pixels: [210, 195, 165, 255].repeat(16 * 16) }.handle();
    let button_rgba = Rgba { width: 256, height: 256, pixels: [90, 110, 75, 255].repeat(256 * 256) };
    let button = theme::gold_button_skin(&button_rgba);
    let sheet = Rgba { width: 128, height: 128, pixels: [180, 185, 190, 255].repeat(128 * 128) };
    let controls = theme::control_skins(&sheet);
    let fonts = super::fonts(&crate::iced_ui::ui_db::UiDb::repo()).expect("form 24's fonts");
    Assets { background, button, controls, fonts }
}

fn check_snapshot(ui: &mut Simulator<'_, Message, Theme, Cpu>, name: &str) -> String {
    crate::iced_ui::golden::check(ui, name)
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

    let mut empty = FakeCampaignEditorHost::with_strings();
    let snap_empty = Snapshot::read(&mut empty);
    assert_eq!(snap_empty.backgrounds, vec!["<NONE>"]);
    assert!(!snap_empty.unlocked);
    assert_eq!(snap_empty.labels[0], "Campaign Name");
    assert_eq!(snap_empty.action_labels[0], "New");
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
    ui.click("Add").expect("click Add");
    ui.click("Save").expect("click Save");
    ui.click("Back").expect("click Back");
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

#[test]
fn layout_fits_viewport_at_800x600_and_1920x1080() {
    let mut host = FakeCampaignEditorHost::sample();
    let screen = CampaignEditorScreen::new(synthetic_assets(), Snapshot::read(&mut host));
    crate::iced_ui::golden::assert_layout_at_800x600_and_1920x1080("campaign_editor", |size| screen.view::<Cpu>(size));
}

#[test]
fn the_assets_list_selects_a_line_as_the_toolkits_list_does() {
    theme::load_test_fonts();
    let mut host = FakeCampaignEditorHost::sample();
    let mut screen = CampaignEditorScreen::new(synthetic_assets(), Snapshot::read(&mut host));
    let mut renderer = Cpu::new(Font::with_name("Fira Sans"), Pixels(16.0));
    let probed = ee_iced::probe::probe(screen.view::<Cpu>(SIZE), SIZE, &mut renderer);
    let list = probed.iter().find(|p| p.key == "ce_list_assets").expect("the assets list").bounds;
    let mut ui: Simulator<'_, Message, Theme, Cpu> =
        Simulator::with_size(Settings::default(), SIZE, screen.view::<Cpu>(SIZE));
    let at = iced_core::Point::new(list.x + 20.0, list.y + 4.0);
    ui.point_at(at);
    ui.simulate(ee_iced::events::click_at(at));
    let msgs: Vec<Message> = ui.into_messages().collect();
    assert_eq!(msgs, vec![Message::SelectAsset(0)]);
    // the line's selection is the list's own: no toolkit action; a line past the list clears it
    assert_eq!(screen.update(Message::SelectAsset(1)), vec![]);
    let probed = ee_iced::probe::probe(screen.view::<Cpu>(SIZE), SIZE, &mut renderer);
    let label = &probed.iter().find(|p| p.key == "ce_list_assets").expect("the assets list").label;
    assert_eq!(label, "briefing.mp3");
    screen.update(Message::SelectAsset(9));
    // new lines clear it
    screen.update(Message::SelectAsset(1));
    let mut other = FakeCampaignEditorHost::sample();
    other.lists.insert(CTL_ASSETS_LIST, vec!["rome_bg.jpg".into()]);
    screen.set_snapshot(Snapshot::read(&mut other));
    let probed = ee_iced::probe::probe(screen.view::<Cpu>(SIZE), SIZE, &mut renderer);
    let label = &probed.iter().find(|p| p.key == "ce_list_assets").expect("the assets list").label;
    assert_eq!(label, "1 items");
}
