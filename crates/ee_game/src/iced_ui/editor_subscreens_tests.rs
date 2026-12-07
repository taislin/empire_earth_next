//! Unit tests (Levels 1–3) for the iced Scenario Editor Sub-Dialogs (`editor_subscreens.rs`).

use std::collections::BTreeMap;

use super::*;
use ee_iced::Rgba;
use iced_core::{Font, Pixels, Settings, Theme};
use iced_test::simulator::Simulator;

type Cpu = iced_tiny_skia::Renderer;

const SIZE: Size = Size::new(1024.0, 768.0);

#[derive(Default)]
struct FakeSubscreensHost {
    strings: BTreeMap<u32, String>,
    labels: BTreeMap<u32, String>,
    lists: BTreeMap<u32, Vec<String>>,
    active_tab: usize,
}

impl FakeSubscreensHost {
    fn sample(tab: usize) -> Self {
        let mut h = Self { active_tab: tab, ..Default::default() };
        h.labels.insert(CTL_LOAD_TEXT, "Scenario: Marathon.scn".into());
        h.labels.insert(CTL_HELP_LABEL, "Edit scenario sub-dialog settings".into());
        h.lists.insert(CTL_PLAYER_COMBO, vec!["Athens".into(), "Persia".into(), "Sparta".into()]);
        h
    }
}

impl EditorSubscreensHost for FakeSubscreensHost {
    fn string(&mut self, id: u32) -> String {
        self.strings.get(&id).cloned().unwrap_or_default()
    }

    fn label_text(&mut self, control: u32) -> String {
        self.labels.get(&control).cloned().unwrap_or_default()
    }

    fn list_lines(&mut self, control: u32) -> Vec<String> {
        self.lists.get(&control).cloned().unwrap_or_default()
    }

    fn active_tab_index(&mut self) -> usize {
        self.active_tab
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
// Level 1: Logic, Host Reads, Sub-Dialog Switching, Property & Action Dispatch
// =====================================================================================================================

#[test]
fn snapshot_reads_host_and_maps_form_tabs() {
    let mut host = FakeSubscreensHost::sample(TAB_PLAYERS as usize);
    let snap = Snapshot::read(&mut host);
    assert_eq!(snap.active_subscreen, SubscreenKind::Players);
    assert_eq!(snap.status_text, "Scenario: Marathon.scn");
    assert_eq!(snap.help_text, "Edit scenario sub-dialog settings");
    assert_eq!(snap.players.len(), 3);
    assert_eq!(snap.players[0].label, "Athens");
    assert_eq!(snap.players[0].category, "Human");
    assert_eq!(snap.players[1].category, "CPU");

    assert!(is_subscreen_tab(TAB_MAP as usize));
    assert!(is_subscreen_tab(TAB_PLAYERS as usize));
    assert!(is_subscreen_tab(TAB_INSTRUCTIONS as usize));
    assert!(!is_subscreen_tab(2)); // Terrain

    // Empty host gets clean defaults
    let mut empty = FakeSubscreensHost::default();
    let snap_empty = Snapshot::read(&mut empty);
    assert_eq!(snap_empty.active_subscreen, SubscreenKind::Map);
    assert_eq!(snap_empty.players.len(), 5);
}

#[test]
fn map_subscreen_updates_mode_properties_and_create() {
    let mut host = FakeSubscreensHost::sample(TAB_MAP as usize);
    let mut screen = EditorSubscreensScreen::new(synthetic_assets(), Snapshot::read(&mut host));

    assert_eq!(
        screen.update(Message::SelectMapMode(MapMode::Random)),
        vec![Action::TriggerControl(CTL_MAP_RANDOM_RADIO)]
    );
    assert_eq!(screen.snapshot().map_mode, MapMode::Random);

    let old_seed = screen.snapshot().map_props[4].value.clone();
    screen.update(Message::RandomizeSeed);
    assert_ne!(screen.snapshot().map_props[4].value, old_seed);

    screen.update(Message::MapPropertyChanged(PropertyChange::Number(6, 20)));
    assert_eq!(screen.snapshot().map_props[5].value, PropertyValue::Number { value: 20, min: 1, max: 64, step: 1 });

    assert_eq!(screen.update(Message::CreateMap), vec![Action::TriggerControl(CTL_MAP_CREATE)]);
    assert!(screen.snapshot().status_text.contains("Random Map"));
}

#[test]
fn players_areas_instructions_groups_tech_dispatch_correctly() {
    let mut host = FakeSubscreensHost::sample(TAB_MAP as usize);
    let mut screen = EditorSubscreensScreen::new(synthetic_assets(), Snapshot::read(&mut host));

    // Players subscreen
    assert_eq!(
        screen.update(Message::SelectSubscreen(SubscreenKind::Players)),
        vec![Action::TriggerControl(CTL_TAB_BASE + TAB_PLAYERS)]
    );
    assert_eq!(
        screen.update(Message::SelectPlayer(1)),
        vec![Action::SelectPlayer(1), Action::ScenarioEvent(EE_SCREENS_SE_NEW_PLAYER)]
    );
    screen.update(Message::SelectPlayersPage(PlayersPage::Diplomacy));
    let before = screen.snapshot().diplomacy[0][2];
    screen.update(Message::CycleDiplomacy(0, 2));
    assert_eq!(screen.snapshot().diplomacy[0][2], before.next());
    assert_eq!(screen.snapshot().diplomacy[2][0], before.next());

    // Areas subscreen
    assert_eq!(
        screen.update(Message::SelectSubscreen(SubscreenKind::Areas)),
        vec![Action::TriggerControl(CTL_TAB_BASE + TAB_TRIGGERS), Action::ScenarioEvent(EE_SCREENS_SE_SHOW_TAB)]
    );
    assert_eq!(
        screen.update(Message::SelectAreaMode(AreaMode::TownTile)),
        vec![Action::ScenarioEvent(EE_SCREENS_SE_AREA_CHECK)]
    );
    assert_eq!(screen.update(Message::CenterOnArea), vec![Action::ScenarioEvent(EE_SCREENS_SE_CENTER_CAMERA_ON_AREA)]);
    assert_eq!(
        screen.update(Message::AreaListEvent(EE_SCREENS_SE_NEW_ENTRY)),
        vec![Action::ScenarioEvent(EE_SCREENS_SE_NEW_ENTRY)]
    );
    screen.update(Message::AreaTreeToggle(1));
    assert!(!screen.snapshot().areas_tree[0].expanded);

    // Instructions subscreen
    assert_eq!(
        screen.update(Message::SelectSubscreen(SubscreenKind::Instructions)),
        vec![Action::TriggerControl(CTL_TAB_BASE + TAB_INSTRUCTIONS)]
    );
    assert_eq!(screen.update(Message::ImportText), vec![Action::TriggerControl(CTL_INSTR_IMPORT)]);
    assert_eq!(screen.update(Message::ExportText), vec![Action::TriggerControl(CTL_INSTR_EXPORT)]);
    assert_eq!(screen.update(Message::FindText), vec![Action::ScenarioEvent(EE_SCREENS_SE_FIND_TEXT)]);

    // Groups subscreen
    screen.update(Message::SelectSubscreen(SubscreenKind::Groups));
    let count = screen.snapshot().groups_tree.len();
    screen.update(Message::NewGroup);
    assert_eq!(screen.snapshot().groups_tree.len(), count + 1);
    screen.update(Message::DeleteGroup);
    assert_eq!(screen.snapshot().groups_tree.len(), count);

    // Tech subscreen
    screen.update(Message::SelectSubscreen(SubscreenKind::Tech));
    assert_eq!(
        screen.update(Message::TechEpochChanged(PropertyChange::Number(1, 3))),
        vec![Action::ScenarioEvent(EE_SCREENS_SE_DISPLAY_EPOCH)]
    );
    screen.update(Message::SelectTech(0));
    assert_eq!(screen.update(Message::ToggleSelectedTech), vec![Action::ScenarioEvent(EE_SCREENS_SE_DISPLAY_EPOCH)]);
    assert!(screen.snapshot().disabled_techs.contains(&0));
    screen.update(Message::EnableAllTechs);
    assert!(screen.snapshot().disabled_techs.is_empty());
    screen.update(Message::DisableAllTechs);
    assert_eq!(screen.snapshot().disabled_techs.len(), screen.snapshot().tech_palette.len());
    assert_eq!(screen.update(Message::OpenCivBuilder), vec![Action::ScenarioEvent(EE_SCREENS_SE_OPEN_CIV_BUILDER)]);

    // Close dialog
    assert_eq!(screen.update(Message::CloseDialog), vec![Action::TriggerControl(CTL_TAB_BASE + 2)]);
}

// =====================================================================================================================
// Level 2 & 3: Simulator Interaction, Probe Keys, and CPU Golden Snapshots
// =====================================================================================================================

#[test]
fn simulator_probes_and_clicks_subscreens() {
    theme::load_test_fonts();
    let mut host = FakeSubscreensHost::sample(TAB_MAP as usize);
    let mut screen = EditorSubscreensScreen::new(synthetic_assets(), Snapshot::read(&mut host));

    let mut renderer = Cpu::new(Font::with_name("Fira Sans"), Pixels(16.0));
    let probed = ee_iced::probe::probe(screen.view::<Cpu>(SIZE), SIZE, &mut renderer);
    let keys: Vec<&str> = probed.iter().map(|p| p.key).collect();
    for kind in SubscreenKind::ALL {
        assert!(keys.contains(&kind.probe_key()), "missing tab probe key {}", kind.probe_key());
    }
    assert!(keys.contains(&"esub_map_props"));
    assert!(keys.contains(&"esub_map_create_btn"));
    assert!(keys.contains(&"esub_btn_close"));

    // Click Players tab via Simulator
    let mut ui: Simulator<'_, Message, Theme, Cpu> =
        Simulator::with_size(Settings::default(), SIZE, screen.view::<Cpu>(SIZE));
    ui.click("Players").expect("click Players tab");
    let msgs: Vec<Message> = ui.into_messages().collect();
    assert!(msgs.contains(&Message::SelectSubscreen(SubscreenKind::Players)));

    // Switch to Areas and click Center Camera on Area
    screen.update(Message::SelectSubscreen(SubscreenKind::Areas));
    let mut ui: Simulator<'_, Message, Theme, Cpu> =
        Simulator::with_size(Settings::default(), SIZE, screen.view::<Cpu>(SIZE));
    ui.click("Center Camera on Area").expect("click Center Camera on Area");
    let msgs: Vec<Message> = ui.into_messages().collect();
    assert!(msgs.contains(&Message::CenterOnArea));
}

#[test]
fn golden_snapshots_for_editor_subscreens() {
    theme::load_test_fonts();
    let mut host = FakeSubscreensHost::sample(TAB_MAP as usize);
    let mut screen = EditorSubscreensScreen::new(synthetic_assets(), Snapshot::read(&mut host));

    let mut hashes = Vec::new();
    for (kind, name) in [
        (SubscreenKind::Map, "editor_subscreens_map"),
        (SubscreenKind::Players, "editor_subscreens_players"),
        (SubscreenKind::Areas, "editor_subscreens_areas"),
        (SubscreenKind::Instructions, "editor_subscreens_instructions"),
        (SubscreenKind::Groups, "editor_subscreens_groups"),
        (SubscreenKind::Tech, "editor_subscreens_tech"),
    ] {
        screen.update(Message::SelectSubscreen(kind));
        let mut ui: Simulator<'_, Message, Theme, Cpu> =
            Simulator::with_size(Settings::default(), SIZE, screen.view::<Cpu>(SIZE));
        let h = check_snapshot(&mut ui, name);
        hashes.push((name, h));
    }

    // All 6 subscreen renders produce distinct pixel hashes
    for i in 0..hashes.len() {
        for j in (i + 1)..hashes.len() {
            assert_ne!(hashes[i].1, hashes[j].1, "{} and {} should differ", hashes[i].0, hashes[j].0);
        }
    }
}
