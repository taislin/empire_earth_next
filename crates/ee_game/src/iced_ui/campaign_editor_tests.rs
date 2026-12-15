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
    labels: BTreeMap<u32, String>,
    lists: BTreeMap<u32, Vec<String>>,
    selected: BTreeMap<u32, usize>,
    combos: BTreeMap<u32, Vec<String>>,
    combo_sel: BTreeMap<u32, usize>,
    unlocked: bool,
    description_scroll: Option<EditScroll>,
    description_top: Option<u32>,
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

    fn label(&mut self, control: u32) -> String {
        self.labels.get(&control).cloned().unwrap_or_default()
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

    fn description_scroll(&mut self) -> Option<EditScroll> {
        self.description_scroll.clone()
    }

    fn description_top(&mut self) -> Option<u32> {
        self.description_top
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
    assert!(screen.update(Message::SelectCampaign(0)).is_empty(), "the initial row is already selected");
    assert_eq!(
        screen.update(Message::SelectCampaign(1)),
        vec![Action::SelectListLine { control: CTL_FILE_LIST, line: 1 }]
    );
    assert!(screen.update(Message::SelectCampaign(1)).is_empty(), "no second load on a double click");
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
fn locked_campaign_shows_read_only_labels_and_keeps_common_controls_active() {
    theme::load_test_fonts();
    let mut host = FakeCampaignEditorHost::sample();
    let mut screen = CampaignEditorScreen::new(synthetic_assets(), Snapshot::read(&mut host));
    screen.update(Message::SelectAsset(0));
    host.unlocked = false;
    host.labels.insert(25, "Author from the label".into());
    host.labels.insert(27, "A locked campaign".into());
    screen.set_snapshot(Snapshot::read(&mut host));
    assert_eq!(screen.snapshot().author, "Author from the label");
    assert_eq!(screen.snapshot().description, "A locked campaign");
    assert_eq!(screen.snapshot().background_label, "");
    assert_eq!(screen.selected_asset, None);

    let mut renderer = Cpu::new(Font::with_name("Fira Sans"), Pixels(16.0));
    let probes = ee_iced::probe::probe(screen.view::<Cpu>(SIZE), SIZE, &mut renderer);
    let keys: Vec<_> = probes.iter().map(|p| p.key).collect();
    for key in [
        "ce_input_name",
        "ce_input_civ",
        "ce_input_author",
        "ce_input_email",
        "ce_input_description",
        "ce_bg_next",
        "ce_btn_save",
        "ce_btn_add",
        "ce_btn_remove",
        "ce_btn_move_up",
        "ce_btn_move_down",
        "ce_list_available",
        "ce_list_scenarios",
        "ce_list_assets",
    ] {
        assert!(!keys.contains(&key), "editable control present while locked: {key}");
    }
    for key in [
        "ce_input_password",
        "ce_btn_password_ok",
        "ce_btn_new",
        "ce_btn_delete",
        "ce_list_campaigns",
        "ce_btn_editor",
        "ce_btn_main_menu",
    ] {
        assert!(keys.contains(&key), "missing common control: {key}");
    }

    let mut ui: Simulator<'_, Message, Theme, Cpu> =
        Simulator::with_size(Settings::default(), SIZE, screen.view::<Cpu>(SIZE));
    // Save, Add and the first available scenario are now labels.
    for (x, y) in [(225.0, 86.0), (512.0, 441.0), (50.0, 427.0)] {
        let at = iced_core::Point::new(x, y);
        ui.point_at(at);
        ui.simulate(ee_iced::events::click_at(at));
    }
    ui.click("OK").expect("submit password");
    ui.click("Back").expect("exit campaign editor");
    assert_eq!(ui.into_messages().collect::<Vec<_>>(), [Message::SubmitPassword, Message::CloseToMainMenu]);

    let locked = screen.snapshot().clone();
    for message in [
        Message::AuthorChanged("changed".into()),
        Message::CycleBackground(1),
        Message::SelectAvailable(0),
        Message::AddScenario,
        Message::SaveCampaign,
    ] {
        assert!(screen.update(message).is_empty());
    }
    assert_eq!(screen.snapshot(), &locked);
    assert_eq!(
        screen.update(Message::PasswordChanged("test".into())),
        [Action::SetEditText { control: CTL_PASSWORD_EDIT, text: "test".into() }]
    );
    assert!(screen.update(Message::SubmitPassword).contains(&Action::Event(EE_SCREENS_CE_PASSWORD)));
    assert!(screen.update(Message::SaveCampaign).is_empty(), "wait for the host to confirm");

    host.unlocked = true;
    screen.set_snapshot(Snapshot::read(&mut host));
    assert_eq!(screen.snapshot().author, "Homer");
    assert_eq!(screen.update(Message::SaveCampaign), [Action::Event(EE_SCREENS_CE_SAVE)]);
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

/// The description box's toolkit state with 30 lines, lines 4..19 shown, and its bar at the box's right (the
/// thumb a third down).
fn overflowing_description() -> EditScroll {
    EditScroll {
        lines: (1..=30).map(|i| format!("Description line {i}")).collect(),
        scroll: edit_scroll::ListScroll { top: 4, shown: 15, thumb: Some([994, 200, 1012, 260]), track_top: None },
        bar: [993, 137, 1012, 382],
    }
}

#[test]
fn the_description_box_shows_the_toolkits_lines_and_bar() {
    theme::load_test_fonts();
    let mut host = FakeCampaignEditorHost::sample();
    // the lines fit: no bar, the box keeps the bar's 20 pixels
    host.description_scroll = Some(EditScroll {
        lines: vec!["A three-part Bronze Age campaign.".into()],
        scroll: edit_scroll::ListScroll { top: 0, shown: 15, thumb: None, track_top: None },
        bar: [993, 137, 1012, 382],
    });
    let screen = CampaignEditorScreen::new(synthetic_assets(), Snapshot::read(&mut host));
    let mut renderer = Cpu::new(Font::with_name("Fira Sans"), Pixels(16.0));
    let probed = ee_iced::probe::probe(screen.view::<Cpu>(SIZE), SIZE, &mut renderer);
    let fitted = probed.iter().find(|p| p.key == "ce_input_description").expect("the description box").bounds;
    assert!(!probed.iter().any(|p| p.key == "list_scroll_slider"), "no bar while the lines fit");

    host.description_scroll = Some(overflowing_description());
    let screen = CampaignEditorScreen::new(synthetic_assets(), Snapshot::read(&mut host));
    let probed = ee_iced::probe::probe(screen.view::<Cpu>(SIZE), SIZE, &mut renderer);
    let wide = probed.iter().find(|p| p.key == "ce_input_description").expect("the description box").bounds;
    assert!(wide.width > fitted.width + 15.0, "the box widens over the bar: {fitted:?} -> {wide:?}");
    assert!(probed.iter().any(|p| p.key == "list_scroll_slider"), "the bar shows while the lines overflow");

    // the arrows step the toolkit's bar
    let mut ui: Simulator<'_, Message, Theme, Cpu> =
        Simulator::with_size(Settings::default(), SIZE, screen.view::<Cpu>(SIZE));
    for at in [iced_core::Point::new(1002.0, 145.0), iced_core::Point::new(1002.0, 375.0)] {
        ui.point_at(at);
        ui.simulate(ee_iced::events::click_at(at));
    }
    let msgs: Vec<Message> = ui.into_messages().collect();
    let calls: Vec<Message> =
        [-1, 1].map(|by| Message::DescriptionScroll(ListScrollCall::Step { control: CTL_DESCRIPTION_EDIT, by })).into();
    assert_eq!(msgs, calls);
    // an arrow steps the bar a line within its range (on another screen: this one's picture is the golden's)
    let mut stepped = CampaignEditorScreen::new(synthetic_assets(), Snapshot::read(&mut host));
    assert_eq!(stepped.update(calls[1].clone()), vec![Action::DescriptionTop(5)]);
    assert_eq!(stepped.update(calls[0].clone()), vec![Action::DescriptionTop(4)]);
    // the wheel is not the box's
    let wheel = Message::DescriptionScroll(ListScrollCall::Wheel { control: CTL_DESCRIPTION_EDIT, by: 1 });
    assert_eq!(stepped.update(wheel), vec![]);

    let mut ui: Simulator<'_, Message, Theme, Cpu> =
        Simulator::with_size(Settings::default(), SIZE, screen.view::<Cpu>(SIZE));
    check_snapshot(&mut ui, "campaign_editor_description_scrolled");
}

#[test]
fn the_model_backed_description_box_wraps_and_scrolls_its_text_as_the_toolkits_box() {
    theme::load_test_fonts();
    let mut host = FakeCampaignEditorHost::sample();
    host.description_top = Some(0);
    let screen = CampaignEditorScreen::new(synthetic_assets(), Snapshot::read(&mut host));
    let es = screen.snapshot().description_scroll.clone().expect("laid out from the text");
    assert_eq!(es.lines, ["A three-part Bronze Age campaign."]);
    assert_eq!((es.scroll.top, es.scroll.thumb), (0, None), "the lines fit: no bar");
    assert!(es.scroll.shown > 10, "{es:?}");
    // a long text wraps at word breaks into more lines than the box shows: its bar, its thumb at the top
    let text: String = (0..60).map(|i| format!("word{i} ")).collect();
    host.edits.insert(CTL_DESCRIPTION_EDIT, text.clone());
    let mut screen = CampaignEditorScreen::new(synthetic_assets(), Snapshot::read(&mut host));
    let es = screen.snapshot().description_scroll.clone().unwrap();
    assert!(es.lines.len() > 1 && es.lines.concat() == text, "{:?}", es.lines);
    let text: String = (0..40).map(|i| format!("line {i}\n")).collect();
    host.edits.insert(CTL_DESCRIPTION_EDIT, text);
    screen.set_snapshot(Snapshot::read(&mut host));
    let es = screen.snapshot().description_scroll.clone().unwrap();
    let thumb = es.scroll.thumb.expect("the bar");
    assert_eq!(es.scroll.track_top, Some(thumb[1]));
    // its arrows step the box's value, which the screen lays out again and hands to its model
    let step = |by| Message::DescriptionScroll(ListScrollCall::Step { control: CTL_DESCRIPTION_EDIT, by });
    assert_eq!(screen.update(step(1)), vec![Action::DescriptionTop(1)]);
    let es = screen.snapshot().description_scroll.clone().unwrap();
    assert_eq!(es.scroll.top, 1);
    assert!(es.scroll.thumb.unwrap()[1] > thumb[1]);
    // typing sets the text: the bar back at the top
    screen.update(Message::DescriptionChanged("short".into()));
    assert_eq!(screen.snapshot().description_top, Some(0));
}

#[test]
fn the_buttons_events_are_their_triggers() {
    assert_eq!(control_event(4), Some(crate::screens::campaign_editor::EE_SCREENS_CE_SAVE));
    assert_eq!(control_event(21), Some(crate::screens::campaign_editor::EE_SCREENS_CE_MAIN_SCREEN));
    assert_eq!(control_event(39), Some(crate::screens::campaign_editor::EE_SCREENS_CE_PASSWORD));
    assert_eq!(control_event(10), None, "the campaign list's event is its selection's");
}
