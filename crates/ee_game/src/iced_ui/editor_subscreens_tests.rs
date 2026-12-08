//! Unit tests (Levels 1–3) for the iced Scenario Editor Sub-Dialogs (`editor_subscreens.rs`).

use std::collections::{BTreeMap, BTreeSet};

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
    selections: BTreeMap<u32, usize>,
    checked: BTreeSet<u32>,
    visible: BTreeSet<u32>,
    active_tab: usize,
    diplomacy: BTreeMap<(usize, usize), DiplomaticStance>,
    player_colors: BTreeMap<usize, [u8; 3]>,
    area_state: ([f32; 4], [f32; 2], u32),
}

impl FakeSubscreensHost {
    fn sample(tab: usize) -> Self {
        let mut h = Self { active_tab: tab, ..Default::default() };
        h.labels.insert(CTL_LOAD_TEXT, "Scenario: Marathon.scn".into());
        h.labels.insert(CTL_HELP_LABEL, "Edit scenario sub-dialog settings".into());
        h.lists.insert(CTL_PLAYER_COMBO, vec!["Athens".into(), "Persia".into(), "Sparta".into()]);
        h.lists.insert(CTL_PLAYERS_MAX_COMBO, vec!["2 Players".into(), "3 Players".into()]);
        h.selections.insert(CTL_PLAYERS_MAX_COMBO, 0);
        for i in 0..5u32 {
            h.labels.insert(CTL_PLAYERS_ALL_RES_BASE + i, "1000".into());
        }
        h.lists.insert(CTL_PLAYERS_ALL_START_EPOCH, vec!["Prehistoric Age".into()]);
        h.lists.insert(CTL_PLAYERS_ALL_END_EPOCH, vec!["Space Age".into()]);
        for p in 0..2u32 {
            let base = CTL_PLAYERS_ROW_BASE + p * CTL_PLAYERS_ROW_STRIDE;
            h.visible.insert(base + 1);
            for (c, val) in ["15000", "15000", "5000", "10000", "10000"].iter().enumerate() {
                h.labels.insert(base + 1 + c as u32, (*val).into());
            }
            h.lists.insert(base + 6, vec!["Space Age".into()]);
            h.lists.insert(base + 7, vec!["Prehistoric Age".into()]);
        }
        h.lists.insert(CTL_AREA_ENTRY_LIST, vec!["Start Camp".into(), "River Crossing".into()]);
        h.selections.insert(CTL_AREA_ENTRY_LIST, 0);
        h.labels.insert(CTL_AREA_NAME_EDIT, "Start Camp".into());
        h.lists.insert(CTL_TECH_ENABLED_LIST, vec!["Clubman".into(), "Granary".into()]);
        h.selections.insert(CTL_TECH_ENABLED_LIST, 0);
        h.lists.insert(CTL_TECH_DISABLED_LIST, vec!["Catapult".into()]);
        h.player_colors.insert(0, [0, 0, 255]);
        h.player_colors.insert(1, [255, 0, 0]);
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

    fn list_selection(&mut self, control: u32) -> Option<usize> {
        self.selections.get(&control).copied()
    }

    fn is_checked(&mut self, control: u32) -> bool {
        self.checked.contains(&control)
    }

    fn is_visible(&mut self, control: u32) -> bool {
        self.visible.contains(&control)
    }

    fn active_tab_index(&mut self) -> usize {
        self.active_tab
    }

    fn diplomacy_stance(&mut self, a: usize, b: usize) -> Option<DiplomaticStance> {
        self.diplomacy.get(&(a, b)).copied()
    }

    fn player_color_rgb(&mut self, player_idx: usize) -> [u8; 3] {
        self.player_colors.get(&player_idx).copied().unwrap_or([0, 0, 0])
    }

    fn area_state(&mut self) -> ([f32; 4], [f32; 2], u32) {
        self.area_state
    }
}

fn synthetic_assets() -> Assets {
    let full_bg = Rgba { width: 16, height: 16, pixels: [220, 205, 175, 255].repeat(16 * 16) }.handle();
    let panel_rgba = Rgba { width: 16, height: 16, pixels: [225, 210, 175, 255].repeat(16 * 16) };
    let buttons_rgba = Rgba { width: 256, height: 256, pixels: [120, 105, 80, 255].repeat(256 * 256) };
    let controls_sheet = Rgba { width: 128, height: 128, pixels: [180, 185, 190, 255].repeat(128 * 128) };
    Assets { full_bg, chrome: EditorChromeAssets::from_textures(&panel_rgba, &buttons_rgba, &controls_sheet) }
}

fn check_snapshot(ui: &mut Simulator<'_, Message, Theme, Cpu>, name: &str) -> String {
    crate::iced_ui::golden::check(ui, name)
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

    assert!(!is_subscreen_tab(TAB_MAP as usize));
    assert!(is_subscreen_tab(TAB_PLAYERS as usize));
    assert!(is_subscreen_tab(TAB_INSTRUCTIONS as usize));
    assert!(!is_subscreen_tab(2)); // Terrain

    // Empty host stays empty (no demo/placeholder data)
    let mut empty = FakeSubscreensHost::default();
    let snap_empty = Snapshot::read(&mut empty);
    assert_eq!(snap_empty.active_subscreen, SubscreenKind::Map);
    assert!(snap_empty.players.is_empty());
    assert!(snap_empty.player_rows.is_empty());
    assert!(snap_empty.areas_tree.is_empty());
    assert_eq!(snap_empty.selected_area, None);
    assert!(snap_empty.groups_tree.is_empty());
    assert_eq!(snap_empty.selected_group, None);
    assert!(snap_empty.tech_palette.is_empty());
    assert_eq!(snap_empty.selected_tech, None);
    assert!(snap_empty.status_text.is_empty());
    assert!(snap_empty.help_text.is_empty());
    // No hardcoded MAP_SIZES fallback when live map width combo is empty
    assert_eq!(snap_empty.map_props[0].value, PropertyValue::Cycle { options: Vec::new(), selected: 0 });
    // No hardcoded area coords when no area is selected
    assert_eq!(snap_empty.area_props.len(), 1);
}

#[test]
fn snapshot_reads_live_diplomacy_colors_area_epochs_and_tech_selection() {
    let mut h = FakeSubscreensHost::sample(TAB_PLAYERS as usize);
    h.diplomacy.insert((0, 1), DiplomaticStance::Enemy);
    h.diplomacy.insert((1, 0), DiplomaticStance::Enemy);
    h.diplomacy.insert((0, 2), DiplomaticStance::Ally);
    h.player_colors.insert(0, [12, 34, 56]);
    h.player_colors.insert(1, [200, 100, 50]);
    h.area_state = ([10.0, 20.0, 80.0, 90.0], [0.0, 0.0], 1 | 2);
    // Live map sizes from combo
    h.lists.insert(CTL_MAP_WIDTH, vec!["50".into(), "100".into()]);
    h.selections.insert(CTL_MAP_WIDTH, 1);
    // Live tech selection on disabled list (no enabled selection)
    h.selections.remove(&CTL_TECH_ENABLED_LIST);
    h.selections.insert(CTL_TECH_DISABLED_LIST, 0);
    // Live epochs for player 0 (start = index 2 -> epoch 3, end = index 9 -> epoch 10)
    let row0 = CTL_PLAYERS_ROW_BASE;
    h.selections.insert(row0 + 7, 2);
    h.selections.insert(row0 + 6, 9);
    // Localized string table labels
    h.strings.insert(EE_SCREENS_SEPL_IDS_SE_HUMAN, "Mensch".into());
    h.strings.insert(EE_SCREENS_SEPL_IDS_SE_PLAYER, "Spieler".into());
    h.strings.insert(EE_SCREENS_SEPL_IDS_START_EPOCH, "Startepoche".into());

    let snap = Snapshot::read(&mut h);
    assert_eq!(snap.diplomacy[0][1], DiplomaticStance::Enemy);
    assert_eq!(snap.diplomacy[0][2], DiplomaticStance::Ally);
    assert_eq!(snap.player_rows[0].color_rgb, [12, 34, 56]);
    assert_eq!(snap.player_rows[1].color_rgb, [200, 100, 50]);
    assert_eq!(snap.player_rows[0].title, "Mensch");
    assert_eq!(snap.player_rows[1].title, "Spieler 2");
    assert_eq!(snap.map_props[0].value, PropertyValue::Cycle { options: vec!["50".into(), "100".into()], selected: 1 });
    assert_eq!(snap.area_props.len(), 5);
    assert_eq!(snap.area_props[1].value, PropertyValue::Number { value: 10, min: 0, max: 400, step: 1 });
    assert_eq!(snap.area_props[4].value, PropertyValue::Number { value: 90, min: 0, max: 400, step: 1 });
    assert_eq!(snap.selected_tech, Some(2));
    assert_eq!(snap.tech_epoch_props[0].label, "Startepoche");
    assert_eq!(snap.tech_epoch_props[0].value, PropertyValue::Number { value: 3, min: 1, max: 14, step: 1 });
    assert_eq!(snap.tech_epoch_props[1].value, PropertyValue::Number { value: 10, min: 1, max: 14, step: 1 });
}

#[test]
fn map_subscreen_updates_mode_properties_and_create() {
    let mut host = FakeSubscreensHost::sample(TAB_MAP as usize);
    let mut snap = Snapshot::read(&mut host);
    snap.areas_tree = vec![TreeNode::branch(1, "Areas", true, vec![TreeNode::leaf(101, "Start Camp")])];
    let mut screen = EditorSubscreensScreen::new(synthetic_assets(), snap);

    assert_eq!(
        screen.update(Message::SelectMapMode(MapMode::Random)),
        vec![Action::TriggerControl(CTL_MAP_RANDOM_RADIO)]
    );
    assert_eq!(screen.snapshot().map_mode, MapMode::Random);

    let old_seed = screen.snapshot().map_props[4].value.clone();
    screen.update(Message::RandomizeSeed);
    assert_ne!(screen.snapshot().map_props[4].value, old_seed);

    screen.update(Message::MapPropertyChanged(PropertyChange::Number(6, 20)));
    assert_eq!(screen.snapshot().map_props[5].value, PropertyValue::Number { value: 20, min: 0, max: 64, step: 1 });

    assert_eq!(screen.update(Message::CreateMap), vec![Action::TriggerControl(CTL_MAP_CREATE)]);
    assert!(screen.snapshot().status_text.contains("Random Map"));
}

#[test]
fn players_areas_instructions_groups_tech_dispatch_correctly() {
    let mut host = FakeSubscreensHost::sample(TAB_MAP as usize);
    let mut snap = Snapshot::read(&mut host);
    snap.areas_tree = vec![TreeNode::branch(1, "Areas", true, vec![TreeNode::leaf(101, "Start Camp")])];
    let mut screen = EditorSubscreensScreen::new(synthetic_assets(), snap);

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
    let mut host = FakeSubscreensHost::sample(TAB_PLAYERS as usize);
    let mut screen = EditorSubscreensScreen::new(synthetic_assets(), Snapshot::read(&mut host));

    let mut renderer = Cpu::new(Font::with_name("Fira Sans"), Pixels(16.0));
    let probed = ee_iced::probe::probe(screen.view::<Cpu>(SIZE), SIZE, &mut renderer);
    let keys: Vec<&str> = probed.iter().map(|p| p.key).collect();
    for expected in ["se_tab_map", "se_tab_players", "se_tab_triggers", "se_tab_terrain", "esub_players_general"] {
        assert!(keys.contains(&expected), "missing probe key {expected} in {keys:?}");
    }

    // Click AI Settings sub-tab via Simulator
    let mut ui: Simulator<'_, Message, Theme, Cpu> =
        Simulator::with_size(Settings::default(), SIZE, screen.view::<Cpu>(SIZE));
    ui.click("AI Settings").expect("click AI Settings");
    let msgs: Vec<Message> = ui.into_messages().collect();
    assert!(msgs.contains(&Message::SelectPlayersPage(PlayersPage::Ai)));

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
    let mut snap = Snapshot::read(&mut host);
    snap.areas_tree = vec![TreeNode::branch(1, "Areas", true, vec![TreeNode::leaf(101, "Start Camp")])];
    let mut screen = EditorSubscreensScreen::new(synthetic_assets(), snap);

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

#[test]
fn emitted_subscreen_events_are_valid_scenario_editor_events() {
    let mut host = FakeSubscreensHost::sample(0);
    let mut screen = EditorSubscreensScreen::new(synthetic_assets(), Snapshot::read(&mut host));
    let actions = screen.update(Message::SelectSubscreen(SubscreenKind::Areas));
    assert!(actions.iter().any(
        |a| matches!(a, Action::ScenarioEvent(ev) if *ev == crate::screens::scenario_editor::EE_SCREENS_SE_SHOW_TAB)
    ));
    let actions = screen.update(Message::CenterOnArea);
    assert!(actions.iter().any(|a| matches!(a, Action::ScenarioEvent(ev) if *ev == crate::screens::scenario_editor::EE_SCREENS_SE_CENTER_CAMERA_ON_AREA)));
}

#[test]
fn layout_fits_viewport_at_800x600_and_1920x1080() {
    let mut host = FakeSubscreensHost::sample(0);
    let screen = EditorSubscreensScreen::new(synthetic_assets(), Snapshot::read(&mut host));
    crate::iced_ui::golden::assert_layout_at_800x600_and_1920x1080("editor_subscreens", |size| {
        screen.view::<Cpu>(size)
    });
}
