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
    draft: crate::screens::editor_tscreen::TriggerDraft,
    entries: crate::screens::editor_tscreen::TriggerEntries,
    area_state: TriggerArea,
    options: Option<crate::screens::editor_players::options::GameOptions>,
    thumbs: BTreeMap<u32, [i32; 4]>,
}

impl FakeSubscreensHost {
    /// Populates the string table entries read by [`Snapshot::read`] (matching `ee_base::string_ids`).
    fn with_strings(tab: usize) -> Self {
        let mut h = Self { active_tab: tab, ..Default::default() };
        for (id, text) in [
            (7091, "Up"),
            (7092, "Down"),
            (20001, "Map Height"),
            (20002, "Map Style"),
            (20005, "Blank"),
            (20006, "Random"),
            (20007, "Seed"),
            (20008, "Default Terrain"),
            (20012, "Create Map"),
            (20013, "Map Width"),
            (20519, "Player Page 1"),
            (20520, "Player Page 2"),
            (20521, "Tech Tree"),
            (20522, "Set All Players"),
            (20523, "Player"),
            (20528, "Enable Technologies"),
            (20529, "Disable Technologies"),
            (20530, "Unit Types"),
            (20531, "Units"),
            (20532, "Buildings"),
            (20533, "Technologies"),
            (20534, "Wonders"),
            (20541, "Sort"),
            (20543, "Map Image"),
            (20544, "Movie"),
            (20545, "Sound Over"),
            (20546, "Options"),
            (20547, "Display Epochs"),
            (20548, "End Epoch"),
            (20549, "Scenario Instructions"),
            (20550, "Aftermath"),
            (20551, "Hints"),
            (20552, "Human"),
            (20565, "AI Settings"),
            (30116, "Food"),
            (30117, "Wood"),
            (30118, "Stone"),
            (30119, "Gold"),
            (30120, "Iron"),
            (30304, "New"),
            (30305, "Duplicate"),
            (30306, "Delete"),
            (30307, "Name"),
            (30325, "Center Camera On Area"),
            (30455, "CPU"),
            (30471, "Import"),
            (30472, "Export"),
            (30473, "Localization Text File Name"),
            (30484, "Water Depth"),
            (30485, "Land Height"),
            (30700, "Select Rectangular Area"),
            (30702, "Select Town Tile"),
            (EE_SCREENS_SEPL_IDS_MAX_PLAYERS, "Max Players"),
            (EE_SCREENS_SEPL_IDS_ALL_PLAYERS, "All Players"),
            (EE_SCREENS_SEPL_IDS_LOBBY_RESOURCES, "Resources"),
            (EE_SCREENS_SEPL_IDS_START_EPOCH, "Start Epoch"),
        ] {
            h.strings.insert(id, text.into());
        }
        h
    }

    fn sample(tab: usize) -> Self {
        let mut h = Self::with_strings(tab);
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
        h.entries.names = vec!["Start Camp".into(), "River Crossing".into()].into();
        h.entries.selected = Some(0);
        h.draft.set(false, b"Start Camp");
        h.lists.insert(CTL_UNIT_LIST, vec!["Clubman".into(), "Slinger".into()]);
        h.selections.insert(CTL_UNIT_LIST, 0);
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

    fn trigger_draft(&mut self) -> crate::screens::editor_tscreen::TriggerDraft {
        self.draft.clone()
    }
    fn trigger_entries(&mut self) -> crate::screens::editor_tscreen::TriggerEntries {
        self.entries.clone()
    }
    fn area_state(&mut self) -> TriggerArea {
        self.area_state
    }

    fn slider_thumb(&mut self, control: u32) -> Option<[i32; 4]> {
        self.thumbs.get(&control).copied()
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
    let mut empty = FakeSubscreensHost::with_strings(0);
    let snap_empty = Snapshot::read(&mut empty);
    assert_eq!(snap_empty.active_subscreen, SubscreenKind::Map);
    assert!(snap_empty.players.is_empty());
    assert!(snap_empty.player_rows.is_empty());
    assert!(snap_empty.areas_tree.is_empty());
    assert_eq!(snap_empty.selected_area, None);
    assert!(snap_empty.groups_tree.is_empty());
    assert_eq!(snap_empty.selected_group, None);
    assert!(snap_empty.tech_enabled_items.is_empty());
    assert!(snap_empty.tech_disabled_items.is_empty());
    assert_eq!(snap_empty.tech_enabled_selection, None);
    assert_eq!(snap_empty.tech_disabled_selection, None);
    assert!(snap_empty.status_text.is_empty());
    assert!(snap_empty.help_text.is_empty());
    // No hardcoded MAP_SIZES fallback when live map width combo is empty
    assert_eq!(snap_empty.map_props[0].value, PropertyValue::Cycle { options: Vec::new(), selected: 0 });
    // No hardcoded area coords when no area is selected
    assert_eq!(snap_empty.area_props.len(), 1);
}

#[test]
#[should_panic(expected = "missing string table entry")]
fn missing_string_table_entry_panics_in_tests() {
    let mut empty = FakeSubscreensHost::default();
    let _ = Snapshot::read(&mut empty);
}

#[test]
fn snapshot_reads_live_diplomacy_colors_area_epochs_and_tech_selection() {
    let mut h = FakeSubscreensHost::sample(TAB_PLAYERS as usize);
    h.diplomacy.insert((0, 1), DiplomaticStance::Enemy);
    h.diplomacy.insert((1, 0), DiplomaticStance::Enemy);
    h.diplomacy.insert((0, 2), DiplomaticStance::Ally);
    h.player_colors.insert(0, [12, 34, 56]);
    h.player_colors.insert(1, [200, 100, 50]);
    h.area_state = TriggerArea { rectangle: [10.0, 20.0, 80.0, 90.0], has_rectangle: true, ..Default::default() };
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
    assert_eq!(snap.tech_enabled_selection, None);
    assert_eq!(snap.tech_disabled_selection, Some(0));
    assert_eq!(snap.start_epoch_label, "Startepoche");
    assert_eq!(snap.set_all_players_label, "Set All Players");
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
        vec![
            Action::TriggerControl(CTL_TAB_BASE + TAB_TRIGGERS),
            Action::ShowTriggerTab(crate::iced_ui::editor_triggers::TriggerSubScreen::Areas)
        ]
    );
    assert_eq!(
        screen.update(Message::SelectAreaMode(AreaMode::TownTile)),
        vec![Action::SetAreaMode(AreaMode::TownTile)]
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

    // Groups (unit list) subscreen
    screen.update(Message::SelectSubscreen(SubscreenKind::Groups));
    assert_eq!(
        screen.update(Message::GroupTreeSelect(2)),
        vec![Action::SelectListLine { control: CTL_UNIT_LIST, line: 1 }]
    );
    assert_eq!(screen.snapshot().selected_group, Some(2));

    // Tech subscreen (`screens/editor_players.rs:691-733`)
    screen.update(Message::SelectSubscreen(SubscreenKind::Tech));
    assert_eq!(screen.update(Message::SelectTechType(2)), vec![Action::SelectTechFilter(TechFilter::Heroes)]);
    assert_eq!(screen.snapshot().tech_active_type, 2);
    assert_eq!(
        screen.update(Message::SelectEnabledTech(1)),
        vec![Action::SelectListLine { control: CTL_TECH_ENABLED_LIST, line: 1 }]
    );
    assert_eq!(
        screen.update(Message::SelectDisabledTech(0)),
        vec![Action::SelectListLine { control: CTL_TECH_DISABLED_LIST, line: 0 }]
    );
    assert_eq!(
        screen.update(Message::HoldTechnology(TechArrow::Right)),
        vec![Action::MoveTechnology(TechArrow::Right)]
    );
    assert_eq!(screen.repeat_tech_move(100), None);
    assert_eq!(screen.repeat_tech_move(599), None);
    assert_eq!(screen.repeat_tech_move(600), Some(Message::MoveTechnology(TechArrow::Right)));
    assert_eq!(screen.repeat_tech_move(799), None);
    assert_eq!(screen.repeat_tech_move(800), Some(Message::MoveTechnology(TechArrow::Right)));
    screen.update(Message::ReleaseTechnology(TechArrow::Right));
    assert_eq!(screen.repeat_tech_move(1200), None);
    assert_eq!(
        screen.update(Message::MoveTechnology(TechArrow::AllLeft)),
        vec![Action::MoveTechnology(TechArrow::AllLeft)]
    );
    assert_eq!(screen.repeat_tech_move(2000), None);
    assert_eq!(screen.update(Message::ToggleDisplayEpochs), vec![Action::SetDisplayEpochs(true)]);
    assert!(screen.snapshot().tech_display_epochs);
    assert_eq!(screen.update(Message::ToggleDisplayEpochs), vec![Action::SetDisplayEpochs(false)]);
    assert!(!screen.snapshot().tech_display_epochs);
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
    let msgs: Vec<Message> = ui.into_messages().filter(|m| !matches!(m, Message::PointerMoved { .. })).collect();
    assert!(msgs.contains(&Message::SelectPlayersPage(PlayersPage::Ai)));

    // Switch to Areas and click Center Camera On Area
    screen.update(Message::SelectSubscreen(SubscreenKind::Areas));
    let mut ui: Simulator<'_, Message, Theme, Cpu> =
        Simulator::with_size(Settings::default(), SIZE, screen.view::<Cpu>(SIZE));
    ui.click("Center Camera On Area").expect("click Center Camera On Area");
    let msgs: Vec<Message> = ui.into_messages().filter(|m| !matches!(m, Message::PointerMoved { .. })).collect();
    assert!(msgs.contains(&Message::CenterOnArea));

    // Switch to Tech and verify toolkit exact positions (`screens/editor_players.rs:691-733`)
    screen.update(Message::SelectSubscreen(SubscreenKind::Tech));
    let probed_tech = ee_iced::probe::probe(screen.view::<Cpu>(SIZE), SIZE, &mut renderer);
    let find_rect = |key: &str| {
        probed_tech.iter().find(|p| p.key == key).unwrap_or_else(|| panic!("missing tech probe key {key}")).bounds
    };
    let player_lbl = find_rect("esub_tech_player_label");
    assert_eq!((player_lbl.x, player_lbl.y, player_lbl.width), (5.0, 50.0, 140.0));
    for i in 0..4 {
        let r = find_rect(&format!("esub_tech_type_{i}"));
        assert_eq!((r.x, r.y, r.width, r.height), (5.0, 220.0 + i as f32 * 25.0, 140.0, 24.0));
    }
    let enabled = find_rect("esub_tech_enabled_list");
    assert_eq!((enabled.x, enabled.y, enabled.width, enabled.height), (245.0, 74.0, 250.0, 450.0));
    let disabled = find_rect("esub_tech_disabled_list");
    assert_eq!((disabled.x, disabled.y, disabled.width, disabled.height), (545.0, 74.0, 250.0, 450.0));
    for (k, y) in [240.0, 271.0, 302.0, 333.0].into_iter().enumerate() {
        let r = find_rect(&format!("esub_tech_arrow_{k}"));
        assert_eq!((r.x, r.y), (500.0, y));
    }
    let display_epochs = find_rect("esub_tech_display_epochs");
    assert_eq!((display_epochs.x, display_epochs.y), (5.0, 370.0));

    // Switch to Groups and verify the unit list is probed without the removed invented PropertyGrid
    screen.update(Message::SelectSubscreen(SubscreenKind::Groups));
    let probed_groups = ee_iced::probe::probe(screen.view::<Cpu>(SIZE), SIZE, &mut renderer);
    let group_keys: Vec<&str> = probed_groups.iter().map(|p| p.key).collect();
    assert!(group_keys.contains(&"esub_groups_tree"), "missing esub_groups_tree in {group_keys:?}");
    assert!(!group_keys.contains(&"esub_group_props"), "invented esub_group_props should be removed");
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

    screen.update(Message::SelectSubscreen(SubscreenKind::Players));
    for (page, name) in [
        (PlayersPage::Diplomacy, "editor_subscreens_players_page2"),
        (PlayersPage::Ai, "editor_subscreens_players_ai"),
        (PlayersPage::GameOptions, "editor_subscreens_players_options"),
    ] {
        screen.update(Message::SelectPlayersPage(page));
        let mut ui: Simulator<'_, Message, Theme, Cpu> =
            Simulator::with_size(Settings::default(), SIZE, screen.view::<Cpu>(SIZE));
        let h = check_snapshot(&mut ui, name);
        hashes.push((name, h));
    }

    // All 9 subscreen/players-page renders produce distinct pixel hashes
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
    assert!(actions
        .iter()
        .any(|a| matches!(a, Action::ShowTriggerTab(crate::iced_ui::editor_triggers::TriggerSubScreen::Areas))));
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

// Combo boxes and edit cells (P3-5 step 0): the drop-downs and cells the toolkit's controls had
// =====================================================================================================================

const EPOCHS: [&str; 15] = [
    "Prehistoric Age",
    "Stone Age",
    "Copper Age",
    "Bronze Age",
    "Dark Age",
    "Middle Ages",
    "Renaissance",
    "Imperial Age",
    "Industrial Age",
    "Atomic Age - WW1",
    "Atomic Age - WW2",
    "Atomic Age - Modern",
    "Digital Age",
    "Nano Age",
    "Space Age",
];

/// The sample's Players tab with the editor's real combo lines: every epoch, the civilizations, the AI engines.
fn players_host() -> FakeSubscreensHost {
    let mut h = FakeSubscreensHost::sample(TAB_PLAYERS as usize);
    let epochs: Vec<String> = EPOCHS.iter().map(|s| s.to_string()).collect();
    let civs: Vec<String> = ["None", "Babylonians", "Greeks", "Romans"].iter().map(|s| s.to_string()).collect();
    h.lists.insert(CTL_PLAYERS_MAX_COMBO, (2..=16).map(|n| format!("{n} Players")).collect());
    for (ctl, sel) in [(CTL_PLAYERS_ALL_START_EPOCH, 0), (CTL_PLAYERS_ALL_END_EPOCH, 14)] {
        h.lists.insert(ctl, epochs.clone());
        h.selections.insert(ctl, sel);
    }
    h.lists.insert(CTL_PLAYERS_ALL_CIV, civs.clone());
    for p in 0..2u32 {
        let base = CTL_PLAYERS_ROW_BASE + p * CTL_PLAYERS_ROW_STRIDE;
        h.lists.insert(base + ROW_END_EPOCH, epochs.clone());
        h.selections.insert(base + ROW_END_EPOCH, 14);
        h.lists.insert(base + ROW_START_EPOCH, epochs.clone());
        h.selections.insert(base + ROW_START_EPOCH, 0);
        h.lists.insert(base + ROW_CIV, civs.clone());
        h.selections.insert(base + ROW_CIV, 0);
        h.labels.insert(base + ROW_NAME, format!("Player {}", p + 1));
        h.visible.insert(base + ROW_NAME);
    }
    let engine = CTL_PLAYERS_ROW_BASE + CTL_PLAYERS_ROW_STRIDE + ROW_ENGINE;
    h.visible.insert(engine);
    h.lists.insert(engine, vec!["Classic".into(), "Classic Lua".into()]);
    h.selections.insert(engine, 1);
    h
}

#[test]
fn player_pages_dispatch_typed_selections_including_the_tech_tree() {
    let mut screen = EditorSubscreensScreen::new(synthetic_assets(), Snapshot::read(&mut players_host()));
    for (shown, target) in [
        (PlayersPage::General, PlayerPage::Resources),
        (PlayersPage::Diplomacy, PlayerPage::Players),
        (PlayersPage::Ai, PlayerPage::Ai),
        (PlayersPage::GameOptions, PlayerPage::Options),
    ] {
        assert_eq!(screen.update(Message::SelectPlayersPage(shown)), vec![Action::SelectPlayerPage(target)]);
    }
    assert_eq!(
        screen.update(Message::SelectSubscreen(SubscreenKind::Tech)),
        vec![Action::SelectPlayerPage(PlayerPage::Tech)]
    );
}

struct PlayersPageHost(FakeSubscreensHost, usize);

impl EditorSubscreensHost for PlayersPageHost {
    fn diplomacy_grid(&mut self) -> Option<(crate::screens::editor_players::DiplomacyGrid, usize)> {
        if !self.0.visible.contains(&CTL_PLAYERS_DIPLOMACY_BASE) {
            return None;
        }
        let mut grid = crate::screens::editor_players::DiplomacyGrid::default();
        grid.toggle(CTL_PLAYERS_DIPLOMACY_BASE);
        grid.hide_sprites_for_test();
        Some((grid, 3))
    }
    fn string(&mut self, id: u32) -> String {
        self.0.string(id)
    }
    fn label_text(&mut self, control: u32) -> String {
        self.0.label_text(control)
    }
    fn list_lines(&mut self, control: u32) -> Vec<String> {
        self.0.list_lines(control)
    }
    fn list_selection(&mut self, control: u32) -> Option<usize> {
        self.0.list_selection(control)
    }
    fn is_checked(&mut self, control: u32) -> bool {
        self.0.is_checked(control)
    }
    fn is_visible(&mut self, control: u32) -> bool {
        self.0.is_visible(control)
    }
    fn players_page(&mut self) -> usize {
        self.1
    }
    fn active_tab_index(&mut self) -> usize {
        self.0.active_tab_index()
    }
    fn diplomacy_stance(&mut self, a: usize, b: usize) -> Option<DiplomaticStance> {
        self.0.diplomacy_stance(a, b)
    }
    fn game_options(&mut self) -> Option<crate::screens::editor_players::options::GameOptions> {
        self.0.options
    }
    fn slider_thumb(&mut self, control: u32) -> Option<[i32; 4]> {
        self.0.slider_thumb(control)
    }
}

fn players_screen(page: usize) -> EditorSubscreensScreen {
    let mut host = PlayersPageHost(players_host(), page);
    EditorSubscreensScreen::new(synthetic_assets(), Snapshot::read(&mut host))
}

const HUMAN_END_EPOCH: u32 = CTL_PLAYERS_ROW_BASE + ROW_END_EPOCH;

#[test]
fn snapshot_reads_the_shown_combo_boxes_lines() {
    let screen = players_screen(0);
    let s = screen.snapshot();
    assert_eq!(s.player_rows[0].control_base, CTL_PLAYERS_ROW_BASE);
    assert_eq!(s.player_rows[1].control_base, CTL_PLAYERS_ROW_BASE + CTL_PLAYERS_ROW_STRIDE);
    let end = &s.combos[&HUMAN_END_EPOCH];
    assert_eq!((end.lines.len(), end.selected), (15, Some(14)));
    assert_eq!(s.combos[&CTL_PLAYERS_MAX_COMBO].lines.len(), 15);
    assert!(s.combos.contains_key(&CTL_PLAYERS_ALL_CIV));
    // the Map tab reads none
    let mut host = FakeSubscreensHost::sample(TAB_MAP as usize);
    assert!(Snapshot::read(&mut host).combos.is_empty());
}

#[test]
fn dropdown_opens_below_the_box_or_above_it_as_the_toolkit() {
    // measured: the Human row's End Epoch list (620, 130): from y 149, 261 pixels high (15 lines of 17, a 2 px
    // bevel, inclusive edges)
    assert_eq!(dropdown_rect(130.0, 15, LIST_MAX_HEIGHT), (149.0, 261.0));
    // the limit caps it
    assert_eq!(dropdown_rect(130.0, 40, LIST_MAX_HEIGHT), (149.0, 401.0));
    // a box low on the form with more room above opens upwards, ending a pixel above the box
    let (top, h) = dropdown_rect(600.0, 15, LIST_MAX_HEIGHT);
    assert_eq!(top + h, 600.0);
    assert_eq!(h, 261.0);
    // no room either side beyond the room above
    let (top, h) = dropdown_rect(700.0, 60, 2000.0);
    assert_eq!((top, h), (0.0, 700.0));
}

#[test]
fn cells_take_what_the_toolkit_edit_boxes_take() {
    assert_eq!(cell_limits(CTL_PLAYERS_ALL_RES_BASE), Some((6, true)));
    assert_eq!(cell_limits(CTL_PLAYERS_ALL_RES_BASE + 4), Some((6, true)));
    assert_eq!(cell_limits(CTL_PLAYERS_ALL_RES_BASE + 5), None, "the All Players end epoch is a combo box");
    assert_eq!(cell_limits(CTL_PLAYERS_ROW_BASE + ROW_RESOURCES), Some((6, true)));
    assert_eq!(cell_limits(CTL_PLAYERS_ROW_BASE + 15 * CTL_PLAYERS_ROW_STRIDE + ROW_NAME), Some((50, false)));
    assert_eq!(cell_limits(CTL_PLAYERS_ROW_BASE + ROW_END_EPOCH), None);
    assert_eq!(cell_limits(CTL_PLAYERS_ROW_BASE + 16 * CTL_PLAYERS_ROW_STRIDE + ROW_NAME), None);
    assert_eq!(edit_filter("12a34b5678", 6, true), "123456");
    assert_eq!(edit_filter("Ramses II", 50, false), "Ramses II");
    assert_eq!(edit_filter(&"x".repeat(60), 50, false).len(), 50);
}

#[test]
fn combo_opens_picks_a_line_and_commits_it_on_the_toolkit() {
    let mut screen = players_screen(0);
    assert_eq!(screen.update(Message::ToggleCombo(HUMAN_END_EPOCH)), vec![]);
    assert_eq!(screen.open_combo(), Some(HUMAN_END_EPOCH));
    // a second click on it closes it
    screen.update(Message::ToggleCombo(HUMAN_END_EPOCH));
    assert_eq!(screen.open_combo(), None);
    // a click elsewhere only closes it
    screen.update(Message::ToggleCombo(HUMAN_END_EPOCH));
    assert_eq!(screen.update(Message::CloseCombo), vec![]);
    assert_eq!(screen.open_combo(), None);

    screen.update(Message::ToggleCombo(HUMAN_END_EPOCH));
    let actions = screen.update(Message::SelectComboLine { control: HUMAN_END_EPOCH, line: 8 });
    assert_eq!(actions, vec![Action::CommitComboLine { control: HUMAN_END_EPOCH, line: 8 }]);
    assert_eq!(screen.open_combo(), None);
    assert_eq!(screen.snapshot().player_rows[0].end_epoch, "Industrial Age");
    assert_eq!(screen.snapshot().combos[&HUMAN_END_EPOCH].selected, Some(8));
    // a line past the list does nothing
    assert_eq!(screen.update(Message::SelectComboLine { control: HUMAN_END_EPOCH, line: 15 }), vec![]);

    for (ctl, line, check) in [
        (CTL_PLAYERS_MAX_COMBO, 2usize, "4 Players"),
        (CTL_PLAYERS_ALL_START_EPOCH, 3, "Bronze Age"),
        (CTL_PLAYERS_ALL_END_EPOCH, 12, "Digital Age"),
    ] {
        assert_eq!(
            screen.update(Message::SelectComboLine { control: ctl, line }),
            vec![Action::CommitComboLine { control: ctl, line }]
        );
        let s = screen.snapshot();
        let shown = match ctl {
            CTL_PLAYERS_MAX_COMBO => &s.max_players_text,
            CTL_PLAYERS_ALL_START_EPOCH => &s.all_players_start_epoch,
            _ => &s.all_players_end_epoch,
        };
        assert_eq!(shown, check);
    }
}

#[test]
fn cells_send_the_filtered_text_to_the_toolkit() {
    let mut screen = players_screen(0);
    let food = CTL_PLAYERS_ROW_BASE + ROW_RESOURCES;
    let actions = screen.update(Message::EditCell { control: food, text: "2500x0".into() });
    assert_eq!(actions, vec![Action::SetEditText { control: food, text: "25000".into() }]);
    assert_eq!(screen.snapshot().player_rows[0].resources[0], "25000");
    let actions = screen.update(Message::EditCell { control: CTL_PLAYERS_ALL_RES_BASE + 2, text: "77".into() });
    assert_eq!(actions, vec![Action::SetEditText { control: CTL_PLAYERS_ALL_RES_BASE + 2, text: "77".into() }]);
    assert_eq!(screen.snapshot().all_players_resources[2], "77");
    let name = CTL_PLAYERS_ROW_BASE + CTL_PLAYERS_ROW_STRIDE + ROW_NAME;
    let actions = screen.update(Message::EditCell { control: name, text: "Ramses".into() });
    assert_eq!(actions, vec![Action::SetEditText { control: name, text: "Ramses".into() }]);
    assert_eq!(screen.snapshot().player_rows[1].name, "Ramses");
    // not a cell
    assert_eq!(screen.update(Message::EditCell { control: HUMAN_END_EPOCH, text: "1".into() }), vec![]);
}

#[test]
fn combo_rects_follow_the_shown_page() {
    let mut screen = players_screen(0);
    assert_eq!(screen.combo_rect(HUMAN_END_EPOCH), Some([620.0, 130.0, 175.0]));
    assert_eq!(
        screen.combo_rect(CTL_PLAYERS_ROW_BASE + CTL_PLAYERS_ROW_STRIDE + ROW_START_EPOCH),
        Some([440.0, 156.0, 175.0])
    );
    assert_eq!(screen.combo_rect(CTL_PLAYERS_MAX_COMBO), Some([5.0, 47.0, 125.0]));
    assert_eq!(screen.combo_rect(CTL_PLAYERS_ROW_BASE + ROW_CIV), None, "page 2's");
    screen.update(Message::SelectPlayersPage(PlayersPage::Diplomacy));
    assert_eq!(screen.combo_rect(CTL_PLAYERS_ROW_BASE + ROW_CIV), Some([325.0, 130.0, 175.0]));
    assert_eq!(screen.combo_rect(HUMAN_END_EPOCH), None);
    let engine = CTL_PLAYERS_ROW_BASE + CTL_PLAYERS_ROW_STRIDE + ROW_ENGINE;
    assert_eq!(screen.combo_rect(engine), Some([605.0, 156.0, 175.0]));
    assert_eq!(screen.combo_rect(CTL_PLAYERS_ROW_BASE + ROW_ENGINE), None, "the human's engine is hidden");
}

fn click_at(ui: &mut Simulator<'_, Message, Theme, Cpu>, at: iced_core::Point) {
    ui.point_at(at);
    ui.simulate(ee_iced::events::click_at(at));
}

#[test]
fn simulator_opens_the_epoch_list_and_picks_a_line() {
    theme::load_test_fonts();
    let mut screen = players_screen(0);
    let mut ui: Simulator<'_, Message, Theme, Cpu> =
        Simulator::with_size(Settings::default(), SIZE, screen.view::<Cpu>(SIZE));
    // the exercise's point: the Human row's End Epoch box
    click_at(&mut ui, iced_core::Point::new(707.0, 139.0));
    let msgs: Vec<Message> = ui.into_messages().filter(|m| !matches!(m, Message::PointerMoved { .. })).collect();
    assert_eq!(msgs, vec![Message::ToggleCombo(HUMAN_END_EPOCH)]);
    for m in msgs {
        screen.update(m);
    }

    // the drop-down is where the toolkit draws its list, probed for the fixture
    let mut renderer = Cpu::new(Font::with_name("Fira Sans"), Pixels(16.0));
    let probed = ee_iced::probe::probe(screen.view::<Cpu>(SIZE), SIZE, &mut renderer);
    let popup = probed.iter().find(|p| p.key == "combo_popup").expect("the drop-down is probed");
    assert_eq!((popup.bounds.x, popup.bounds.y, popup.bounds.width, popup.bounds.height), (620.0, 149.0, 175.0, 261.0));

    // line 3 (Bronze Age) is 17 px a line from 2 px in
    let mut ui: Simulator<'_, Message, Theme, Cpu> =
        Simulator::with_size(Settings::default(), SIZE, screen.view::<Cpu>(SIZE));
    click_at(&mut ui, iced_core::Point::new(680.0, 149.0 + 2.0 + 3.0 * 17.0 + 8.0));
    let msgs: Vec<Message> = ui.into_messages().filter(|m| !matches!(m, Message::PointerMoved { .. })).collect();
    assert_eq!(msgs, vec![Message::SelectComboLine { control: HUMAN_END_EPOCH, line: 3 }]);

    // a click outside the list only closes it (the Player Page 2 tab under it is not pressed)
    let mut ui: Simulator<'_, Message, Theme, Cpu> =
        Simulator::with_size(Settings::default(), SIZE, screen.view::<Cpu>(SIZE));
    click_at(&mut ui, iced_core::Point::new(225.0, 12.0));
    let msgs: Vec<Message> = ui.into_messages().filter(|m| !matches!(m, Message::PointerMoved { .. })).collect();
    assert_eq!(msgs, vec![Message::CloseCombo]);
}

#[test]
fn simulator_types_into_a_resource_cell() {
    theme::load_test_fonts();
    let screen = players_screen(0);
    let mut ui: Simulator<'_, Message, Theme, Cpu> =
        Simulator::with_size(Settings::default(), SIZE, screen.view::<Cpu>(SIZE));
    // the Human row's Food cell (145, 130, 55 x 24), clicked past its text (the caret at the end)
    click_at(&mut ui, iced_core::Point::new(196.0, 142.0));
    ui.typewrite("7");
    let msgs: Vec<Message> = ui.into_messages().filter(|m| !matches!(m, Message::PointerMoved { .. })).collect();
    assert!(
        msgs.contains(&Message::EditCell { control: CTL_PLAYERS_ROW_BASE + ROW_RESOURCES, text: "150007".into() }),
        "{msgs:?}"
    );
}

#[test]
fn simulator_opens_page2_and_instructions_combo_boxes() {
    theme::load_test_fonts();
    let mut screen = players_screen(1);
    assert_eq!(screen.snapshot().players_page, PlayersPage::Diplomacy);
    let mut ui: Simulator<'_, Message, Theme, Cpu> =
        Simulator::with_size(Settings::default(), SIZE, screen.view::<Cpu>(SIZE));
    // Player 2's AI engine (605, 156)
    click_at(&mut ui, iced_core::Point::new(690.0, 165.0));
    let msgs: Vec<Message> = ui.into_messages().filter(|m| !matches!(m, Message::PointerMoved { .. })).collect();
    let engine = CTL_PLAYERS_ROW_BASE + CTL_PLAYERS_ROW_STRIDE + ROW_ENGINE;
    assert_eq!(msgs, vec![Message::ToggleCombo(engine)]);

    let mut host = FakeSubscreensHost::sample(TAB_INSTRUCTIONS as usize);
    host.lists.insert(CTL_INSTR_MAP_FILES, vec!["none".into(), "marathon.jpg".into()]);
    host.selections.insert(CTL_INSTR_MAP_FILES, 0);
    screen.set_snapshot(Snapshot::read(&mut host));
    assert_eq!(screen.snapshot().combos[&CTL_INSTR_MAP_FILES].lines.len(), 2);
    let mut ui: Simulator<'_, Message, Theme, Cpu> =
        Simulator::with_size(Settings::default(), SIZE, screen.view::<Cpu>(SIZE));
    click_at(&mut ui, iced_core::Point::new(60.0, 31.0));
    let msgs: Vec<Message> = ui.into_messages().filter(|m| !matches!(m, Message::PointerMoved { .. })).collect();
    assert_eq!(msgs, vec![Message::ToggleCombo(CTL_INSTR_MAP_FILES)]);
    screen.update(Message::ToggleCombo(CTL_INSTR_MAP_FILES));
    assert_eq!(
        screen.update(Message::SelectComboLine { control: CTL_INSTR_MAP_FILES, line: 1 }),
        vec![Action::CommitComboLine { control: CTL_INSTR_MAP_FILES, line: 1 }]
    );
    assert_eq!(screen.snapshot().instr_full.map_file, "marathon.jpg");
}

#[test]
fn golden_snapshots_for_open_combo_boxes() {
    theme::load_test_fonts();
    let mut hashes = Vec::new();
    let mut screen = players_screen(0);
    screen.update(Message::ToggleCombo(HUMAN_END_EPOCH));
    let mut ui: Simulator<'_, Message, Theme, Cpu> =
        Simulator::with_size(Settings::default(), SIZE, screen.view::<Cpu>(SIZE));
    hashes.push(check_snapshot(&mut ui, "editor_subscreens_players_epoch_list"));
    drop(ui);
    screen.update(Message::ToggleCombo(CTL_PLAYERS_MAX_COMBO));
    let mut ui: Simulator<'_, Message, Theme, Cpu> =
        Simulator::with_size(Settings::default(), SIZE, screen.view::<Cpu>(SIZE));
    hashes.push(check_snapshot(&mut ui, "editor_subscreens_players_max_list"));

    let mut screen = players_screen(1);
    screen.update(Message::ToggleCombo(CTL_PLAYERS_ROW_BASE + ROW_CIV));
    let mut ui: Simulator<'_, Message, Theme, Cpu> =
        Simulator::with_size(Settings::default(), SIZE, screen.view::<Cpu>(SIZE));
    hashes.push(check_snapshot(&mut ui, "editor_subscreens_players_civ_list"));
    assert_ne!(hashes[0], hashes[1]);
    assert_ne!(hashes[1], hashes[2]);
}

#[test]
fn wide_window_keeps_the_toolkit_places() {
    // 1226 x 768: the tabs' controls and the bottom strip stay at their 1024-pixel places, Scenfull stretches
    theme::load_test_fonts();
    let wide = Size::new(1226.0, 768.0);
    let screen = players_screen(0);
    let mut renderer = Cpu::new(Font::with_name("Fira Sans"), Pixels(16.0));
    let probed = ee_iced::probe::probe(screen.view::<Cpu>(wide), wide, &mut renderer);
    let at = |key: &str| probed.iter().find(|p| p.key == key).unwrap_or_else(|| panic!("{key}")).bounds;
    assert_eq!(at("se_tab_players").x, 220.0);
    assert_eq!(at("se_tab_instructions").x, 264.0);
    let end = probed.iter().filter(|p| p.key == "esub_players_end_epoch").nth(1).expect("the Human row's").bounds;
    assert_eq!((end.x, end.y), (620.0, 130.0));
    let mut ui: Simulator<'_, Message, Theme, Cpu> =
        Simulator::with_size(Settings::default(), wide, screen.view::<Cpu>(wide));
    // the exercise's clicks: the tabs 44 pixels apart from x 15
    click_at(&mut ui, iced_core::Point::new(44.0 * 6.0 + 15.0, 750.0));
    let msgs: Vec<Message> = ui.into_messages().filter(|m| !matches!(m, Message::PointerMoved { .. })).collect();
    assert_eq!(msgs, vec![Message::SwitchFormTab(6)]);
}

// ---- P3-5b: the Players tab's check boxes, sliders, Set All Players, colours, the diplomacy grid and the
// Instructions tab's text boxes

const HUMAN: u32 = CTL_PLAYERS_ROW_BASE;
const PLAYER2: u32 = CTL_PLAYERS_ROW_BASE + CTL_PLAYERS_ROW_STRIDE;

/// The Players tab on `page` with the AI rows shown (player 2 a computer), sliders and the options page's grid.
fn live_players_host(page: usize) -> PlayersPageHost {
    let mut h = players_host();
    for k in 0..8 {
        h.visible.insert(PLAYER2 + ROW_AI_FIRST + k);
    }
    h.checked.insert(PLAYER2 + ROW_AI_FIRST);
    h.checked.insert(PLAYER2 + ROW_AI_FIRST + 3);
    h.checked.insert(CTL_PLAYERS_ALL_AI_FIRST + 7);
    h.labels.insert(PLAYER2 + ROW_SLIDER_LABEL, "30".into());
    h.thumbs.insert(PLAYER2 + ROW_SLIDER, [600, 156, 619, 175]);
    h.thumbs.insert(CTL_PLAYERS_ALL_SLIDER, [570, 74, 589, 93]);
    h.visible.insert(PLAYER2 + ROW_CPU_ONLY);
    h.visible.insert(PLAYER2 + ROW_SHARED_LOS);
    h.checked.insert(PLAYER2 + ROW_SHARED_LOS);
    // the options page: three players, their pairs (1-2 allies, 1-3 and 2-3 enemies), the unit limit's thumb
    for (control, _, _) in diplomacy_pairs().filter(|&(_, r, c)| r <= 3 && c <= 3) {
        h.visible.insert(control);
    }
    h.diplomacy.insert((0, 1), DiplomaticStance::Ally);
    h.diplomacy.insert((0, 2), DiplomaticStance::Enemy);
    h.diplomacy.insert((1, 2), DiplomaticStance::Enemy);
    // These rules place the 500 limit at x=640 in the original fixture.
    let mut options = crate::screens::editor_players::options::GameOptions::new(0, [100, 1160, 500, 0]);
    options.checks[1] = true;
    h.options = Some(options);
    PlayersPageHost(h, page)
}

fn live_players_screen(page: usize) -> EditorSubscreensScreen {
    EditorSubscreensScreen::new(synthetic_assets(), Snapshot::read(&mut live_players_host(page)))
}

#[test]
fn snapshot_reads_the_checks_thumbs_grid_and_history() {
    let s = live_players_screen(2).snapshot().clone();
    let p2 = &s.player_rows[1];
    assert_eq!(p2.ai_flags, [true, false, false, true, false, false, false, false]);
    assert_eq!(p2.ai_citizen_thumb, Some([600, 156, 619, 175]));
    assert_eq!((p2.cpu_only_visible, p2.cpu_only, p2.shared_los), (true, false, true));
    assert!(s.all_players_ai_flags[7]);
    let grid = &s.game_options_page.diplomacy_cells;
    assert_eq!(grid.len(), 3, "the pairs of three players");
    assert_eq!((grid[0].control, grid[0].row, grid[0].col, grid[0].allies), (CTL_PLAYERS_DIPLOMACY_BASE, 1, 2, true));
    assert_eq!((grid[1].control, grid[1].col, grid[1].allies), (CTL_PLAYERS_DIPLOMACY_BASE + 1, 3, false));
    assert_eq!((grid[2].control, grid[2].row, grid[2].col), (CTL_PLAYERS_DIPLOMACY_BASE + 15, 2, 3));
    assert_eq!(grid[2].rect(), [324.0, 150.0, 23.0, 23.0]);
    assert_eq!(s.game_options_page.unit_limit_thumb, Some([640, 114, 659, 133]));
    assert!(s.game_options_page.check_values[1]);
    // the history box is the second box of the hints box's id
    let mut host = FakeSubscreensHost::sample(TAB_INSTRUCTIONS as usize);
    host.labels.insert(CTL_INSTR_HINTS, "a hint".into());
    host.labels.insert(CTL_INSTR_HISTORY, "a history".into());
    let s = Snapshot::read(&mut host);
    assert_eq!((s.instr_full.hints_text.as_str(), s.instr_full.history_text.as_str()), ("a hint", "a history"));
}

#[test]
fn the_pairs_follow_the_toolkits_making_order() {
    let pairs: Vec<_> = diplomacy_pairs().collect();
    assert_eq!(pairs.len(), 120);
    assert_eq!(pairs[0], (1245, 1, 2));
    assert_eq!(pairs[14], (1259, 1, 16));
    assert_eq!(pairs[15], (1260, 2, 3));
    assert_eq!(pairs[119], (1364, 15, 16));
}

#[test]
fn checks_sliders_and_buttons_reach_the_toolkit_controls() {
    let mut screen = live_players_screen(2);
    // a check box shows toggled and its ButtonUp toggles the toolkit's
    let flag = PLAYER2 + ROW_AI_FIRST + 3;
    assert_eq!(screen.update(Message::ToggleCheck(flag)), vec![Action::TriggerControl(flag)]);
    assert!(!screen.snapshot().player_rows[1].ai_flags[3]);
    let all = CTL_PLAYERS_ALL_AI_FIRST + 2;
    assert_eq!(screen.update(Message::ToggleCheck(all)), vec![Action::TriggerControl(all)]);
    assert!(screen.snapshot().all_players_ai_flags[2]);
    let los = PLAYER2 + ROW_SHARED_LOS;
    screen.update(Message::ToggleCheck(los));
    assert!(!screen.snapshot().player_rows[1].shared_los);
    assert_eq!(screen.update(Message::ToggleCheck(CTL_OPT_CHECKS[4])), vec![Action::TriggerControl(CTL_OPT_CHECKS[4])]);
    assert!(screen.snapshot().game_options_page.check_values[4]);
    // not a check box the tabs show
    assert_eq!(screen.update(Message::ToggleCheck(PLAYER2 + ROW_END_EPOCH)), vec![]);
    // sliders: the drag and the release go to the toolkit's slider (its value, trigger and count label)
    let slider = PLAYER2 + ROW_SLIDER;
    assert_eq!(
        screen.update(Message::SliderDrag { control: slider, x: 640, y: 160 }),
        vec![Action::SliderDragTo { control: slider, x: 640, y: 160 }]
    );
    assert_eq!(
        screen.update(Message::SliderRelease { control: slider, x: 680, y: 160 }),
        vec![Action::SliderReleaseAt { control: slider, x: 680, y: 160 }]
    );
    assert_eq!(screen.update(Message::SetAllPlayers), vec![Action::SetAllPlayers]);
    let color = HUMAN + ROW_COLOR;
    assert_eq!(
        screen.update(Message::CycleColor { control: color, back: true }),
        vec![Action::CycleColor { control: color, back: true }]
    );
    // the grid: a shown pair toggles, an unknown one does nothing
    let pair = CTL_PLAYERS_DIPLOMACY_BASE + 1;
    assert_eq!(screen.update(Message::ToggleDiplomacy(pair)), vec![Action::ToggleDiplomacy(pair)]);
    assert!(screen.snapshot().game_options_page.diplomacy_cells[1].allies);
    assert_eq!(screen.update(Message::ToggleDiplomacy(CTL_PLAYERS_DIPLOMACY_BASE + 100)), vec![]);
    // the toolbar is the editor form's
    assert_eq!(
        screen.update(Message::Toolbar(ToolbarAction::Save)),
        vec![Action::ScenarioEvent(crate::screens::scenario_editor::EE_SCREENS_SE_SAVE_SCENARIO)]
    );
}

#[test]
fn instructions_edit_the_complete_draft_and_forward_lookup_requests() {
    let mut screen = EditorSubscreensScreen::new(
        synthetic_assets(),
        Snapshot::read(&mut FakeSubscreensHost::sample(TAB_INSTRUCTIONS as usize)),
    );
    assert_eq!(cell_limits(CTL_INSTR_HISTORY), Some((usize::MAX, false)));
    assert_eq!(cell_limits(CTL_INSTR_LOCALIZATION), Some((0x100, false)));
    let actions = screen.update(Message::EditCell { control: CTL_INSTR_HISTORY, text: "///12".into() });
    assert_eq!(actions, vec![Action::SetEditText { control: CTL_INSTR_HISTORY, text: "///12".into() }]);
    assert_eq!(screen.snapshot().instr_full.history_text, "///12");
    let long = "x".repeat(300);
    let actions = screen.update(Message::EditCell { control: CTL_INSTR_LOCALIZATION, text: long });
    assert_eq!(actions, vec![Action::SetEditText { control: CTL_INSTR_LOCALIZATION, text: "x".repeat(256) }]);
    assert_eq!(screen.update(Message::SubmitText(CTL_INSTR_TEXT)), vec![Action::ResolveInstruction(CTL_INSTR_TEXT)]);
    assert_eq!(screen.update(Message::SubmitText(HUMAN + ROW_NAME)), vec![]);
}

#[test]
fn simulator_clicks_checks_the_slider_set_all_and_the_colour() {
    theme::load_test_fonts();
    let screen = live_players_screen(2);
    let mut ui: Simulator<'_, Message, Theme, Cpu> =
        Simulator::with_size(Settings::default(), SIZE, screen.view::<Cpu>(SIZE));
    // player 2's Defend box (182 + 3 * 50, 156), the All Players row's Gather box, Set All Players (5, 91)
    click_at(&mut ui, iced_core::Point::new(342.0, 166.0));
    click_at(&mut ui, iced_core::Point::new(542.0, 84.0));
    click_at(&mut ui, iced_core::Point::new(55.0, 103.0));
    // the slider: a press on its thumb (600..619), a drag, the release
    ui.point_at(iced_core::Point::new(605.0, 165.0));
    ui.simulate([iced_core::Event::Mouse(iced_core::mouse::Event::ButtonPressed(iced_core::mouse::Button::Left))]);
    ui.simulate([iced_core::Event::Mouse(iced_core::mouse::Event::CursorMoved {
        position: iced_core::Point::new(630.0, 166.0),
    })]);
    ui.simulate([iced_core::Event::Mouse(iced_core::mouse::Event::ButtonReleased(iced_core::mouse::Button::Left))]);
    // the colour swatch (110, 156): a right click is the previous colour
    ui.point_at(iced_core::Point::new(120.0, 166.0));
    ui.simulate([
        iced_core::Event::Mouse(iced_core::mouse::Event::ButtonPressed(iced_core::mouse::Button::Right)),
        iced_core::Event::Mouse(iced_core::mouse::Event::ButtonReleased(iced_core::mouse::Button::Right)),
    ]);
    let msgs: Vec<Message> = ui.into_messages().filter(|m| !matches!(m, Message::PointerMoved { .. })).collect();
    assert_eq!(
        msgs,
        vec![
            Message::ToggleCheck(PLAYER2 + ROW_AI_FIRST + 3),
            Message::ToggleCheck(CTL_PLAYERS_ALL_AI_FIRST + 7),
            Message::SetAllPlayers,
            Message::SliderDrag { control: PLAYER2 + ROW_SLIDER, x: 625, y: 166 },
            Message::CycleColor { control: PLAYER2 + ROW_COLOR, back: true },
        ]
    );
}

#[test]
fn simulator_transfers_one_or_all_in_both_directions() {
    theme::load_test_fonts();
    let mut screen = live_players_screen(3);
    assert_eq!(screen.snapshot().active_subscreen, SubscreenKind::Tech);
    for (k, arrow) in TechArrow::ALL.into_iter().enumerate() {
        let mut ui: Simulator<'_, Message, Theme, Cpu> =
            Simulator::with_size(Settings::default(), SIZE, screen.view::<Cpu>(SIZE));
        click_at(&mut ui, iced_core::Point::new(520.0, 252.0 + k as f32 * 31.0));
        let messages: Vec<_> = ui.into_messages().collect();
        let actions: Vec<_> = messages
            .into_iter()
            .flat_map(|message| screen.update(message))
            .filter(|a| matches!(a, Action::MoveTechnology(_)))
            .collect();
        assert_eq!(actions, vec![Action::MoveTechnology(arrow)]);
        assert_eq!(screen.held_arrow, None);
    }
}

#[test]
fn simulator_toggles_a_pair_and_an_option_and_types_the_history() {
    theme::load_test_fonts();
    let screen = live_players_screen(4);
    let mut ui: Simulator<'_, Message, Theme, Cpu> =
        Simulator::with_size(Settings::default(), SIZE, screen.view::<Cpu>(SIZE));
    click_at(&mut ui, iced_core::Point::new(335.0, 160.0));
    click_at(&mut ui, iced_core::Point::new(700.0, 249.0));
    let msgs: Vec<Message> = ui.into_messages().filter(|m| !matches!(m, Message::PointerMoved { .. })).collect();
    assert_eq!(
        msgs,
        vec![Message::ToggleDiplomacy(CTL_PLAYERS_DIPLOMACY_BASE + 15), Message::ToggleCheck(CTL_OPT_CHECKS[2])]
    );

    let screen = EditorSubscreensScreen::new(
        synthetic_assets(),
        Snapshot::read(&mut FakeSubscreensHost::sample(TAB_INSTRUCTIONS as usize)),
    );
    let mut ui: Simulator<'_, Message, Theme, Cpu> =
        Simulator::with_size(Settings::default(), SIZE, screen.view::<Cpu>(SIZE));
    // the History box (20, 360, 965 x 120), clicked near its top: the whole box takes the click
    click_at(&mut ui, iced_core::Point::new(400.0, 365.0));
    ui.typewrite("A");
    ui.tap_key(iced_core::keyboard::key::Named::Enter);
    let msgs: Vec<Message> = ui.into_messages().filter(|m| !matches!(m, Message::PointerMoved { .. })).collect();
    assert!(msgs.contains(&Message::EditCell { control: CTL_INSTR_HISTORY, text: "A".into() }), "{msgs:?}");
    assert!(msgs.contains(&Message::EditCell { control: CTL_INSTR_HISTORY, text: "A\n".into() }), "{msgs:?}");
    assert!(!msgs.contains(&Message::SubmitText(CTL_INSTR_HISTORY)), "{msgs:?}");
}

#[test]
fn golden_snapshots_for_checked_boxes_moved_sliders_and_the_grid() {
    theme::load_test_fonts();
    let screen = live_players_screen(2);
    let mut ui: Simulator<'_, Message, Theme, Cpu> =
        Simulator::with_size(Settings::default(), SIZE, screen.view::<Cpu>(SIZE));
    let ai = check_snapshot(&mut ui, "editor_subscreens_players_ai_checked");
    let screen = live_players_screen(4);
    let mut ui: Simulator<'_, Message, Theme, Cpu> =
        Simulator::with_size(Settings::default(), SIZE, screen.view::<Cpu>(SIZE));
    let grid = check_snapshot(&mut ui, "editor_subscreens_players_options_grid");
    let mut host = FakeSubscreensHost::sample(TAB_INSTRUCTIONS as usize);
    host.labels.insert(CTL_INSTR_TEXT, "Hold the river crossing until the reinforcements arrive.".into());
    host.labels.insert(CTL_INSTR_LOCALIZATION, "marathon.txt".into());
    let screen = EditorSubscreensScreen::new(synthetic_assets(), Snapshot::read(&mut host));
    let mut ui: Simulator<'_, Message, Theme, Cpu> =
        Simulator::with_size(Settings::default(), SIZE, screen.view::<Cpu>(SIZE));
    let instr = check_snapshot(&mut ui, "editor_subscreens_instructions_texts");
    assert_ne!(ai, grid);
    assert_ne!(grid, instr);
}

// ---- P3-5c: the diplomacy buttons blank until clicked, the help label, the tech lists' scroll bars

#[test]
fn a_diplomacy_button_draws_its_sprite_once_clicked() {
    theme::load_test_fonts();
    let mut screen = live_players_screen(4);
    let mut ui: Simulator<'_, Message, Theme, Cpu> =
        Simulator::with_size(Settings::default(), SIZE, screen.view::<Cpu>(SIZE));
    let blank = check_snapshot(&mut ui, "editor_subscreens_players_options_grid");
    drop(ui);
    // the toggle shows the pair's new state; the others stay blank
    screen.update(Message::ToggleDiplomacy(CTL_PLAYERS_DIPLOMACY_BASE + 1));
    let mut ui: Simulator<'_, Message, Theme, Cpu> =
        Simulator::with_size(Settings::default(), SIZE, screen.view::<Cpu>(SIZE));
    let shown = check_snapshot(&mut ui, "editor_subscreens_players_options_pair_shown");
    assert_ne!(blank, shown, "the clicked pair's sprite draws");
    drop(ui);
    // the pointer resting on it: the form's help label under it (the toolkit's rectangle and text)
    let mut snapshot = screen.snapshot().clone();
    snapshot.help_popup =
        HelpPopup::new([310, 168, 604, 183], "Players currently Allies.  Click to make them Enemies.");
    screen.set_snapshot(snapshot);
    let mut ui: Simulator<'_, Message, Theme, Cpu> =
        Simulator::with_size(Settings::default(), SIZE, screen.view::<Cpu>(SIZE));
    let help = check_snapshot(&mut ui, "editor_subscreens_players_options_pair_help");
    assert_ne!(shown, help, "the help label draws");
}

#[test]
fn the_help_label_and_the_tech_lists_scroll_come_from_the_toolkit() {
    struct Host(PlayersPageHost, Option<HelpPopup>);
    impl EditorSubscreensHost for Host {
        fn string(&mut self, id: u32) -> String {
            self.0.string(id)
        }
        fn label_text(&mut self, control: u32) -> String {
            self.0.label_text(control)
        }
        fn list_lines(&mut self, control: u32) -> Vec<String> {
            self.0.list_lines(control)
        }
        fn active_tab_index(&mut self) -> usize {
            self.0.active_tab_index()
        }
        fn players_page(&mut self) -> usize {
            3
        }
        fn help_popup(&mut self) -> Option<HelpPopup> {
            self.1.clone()
        }
        fn list_scroll(&mut self, control: u32) -> Option<scroll::ListScroll> {
            (control == CTL_TECH_ENABLED_LIST).then_some(scroll::ListScroll {
                top: 1,
                shown: 2,
                thumb: None,
                track_top: None,
            })
        }
    }
    let help = HelpPopup::new([310, 168, 560, 183], "Players currently Allies.");
    let mut host = Host(live_players_host(3), help.clone());
    let mut screen = EditorSubscreensScreen::new(synthetic_assets(), Snapshot::read(&mut host));
    let s = screen.snapshot();
    assert_eq!(s.active_subscreen, SubscreenKind::Tech);
    assert_eq!(s.help_popup, help);
    assert_eq!(s.list_scroll.len(), 1);
    let call = scroll::ListScrollCall::Step { control: CTL_TECH_DISABLED_LIST, by: -1 };
    assert_eq!(screen.update(Message::ListScroll(call.clone())), vec![Action::ListScroll(call)]);
}

#[test]
fn instructions_scroll_independently_without_truncating_the_edits() {
    use iced_core::{mouse, Event, Point};
    theme::load_test_fonts();
    let mut host = FakeSubscreensHost::sample(TAB_INSTRUCTIONS as usize);
    let document = (0..30).map(|i| format!("Line {i}")).collect::<Vec<_>>().join("\n");
    for control in INSTR_TEXT_BOXES {
        host.labels.insert(control, document.clone());
    }
    // Snapshot::read includes the text even while another tab is showing.
    let mut snapshot = Snapshot::read(&mut host);
    snapshot.active_subscreen = SubscreenKind::Players;
    let mut screen = EditorSubscreensScreen::new(synthetic_assets(), snapshot);
    screen.update(Message::SelectSubscreen(SubscreenKind::Instructions));
    let mut renderer = Cpu::new(Font::DEFAULT, Pixels(16.0));
    let probed = ee_iced::probe::probe(screen.view::<Cpu>(SIZE), SIZE, &mut renderer);
    for key in ["esub_instr_text", "esub_instr_hints", "esub_instr_history", "esub_instr_localization"] {
        assert!(probed.iter().any(|p| p.key == key), "{key}");
    }
    assert_eq!(probed.iter().filter(|p| p.key == "list_scroll_down").count(), 3);
    let mut ui: Simulator<'_, Message, Theme, Cpu> =
        Simulator::with_size(Settings::default(), SIZE, screen.view::<Cpu>(SIZE));
    click_at(&mut ui, Point::new(995.0, 188.0));
    ui.point_at(Point::new(50.0, 260.0));
    ui.simulate([Event::Mouse(mouse::Event::WheelScrolled { delta: mouse::ScrollDelta::Lines { x: 0.0, y: -1.0 } })]);
    let messages: Vec<_> = ui.into_messages().collect();
    for msg in messages {
        if matches!(msg, Message::InstructionScroll(_)) {
            assert!(screen.update(msg).is_empty());
        }
    }
    screen.set_snapshot(Snapshot::read(&mut host));
    let tops = screen.instruction_windows.each_ref().map(|window| window.as_ref().unwrap().scroll.top);
    assert_eq!(tops, [1, 1, 0]);
    assert!(screen.instruction_windows[0].as_ref().unwrap().text.starts_with("Line 1\n"));
    let control = CTL_INSTR_HISTORY;
    let text = format!("{document}\nLast line");
    let actions = screen.update(Message::EditCell { control, text: text.clone() });
    assert_eq!(actions, vec![Action::SetEditText { control, text }]);
    assert!(screen.instruction_windows[2].as_ref().unwrap().text.ends_with("Last line"));
    host.labels.insert(control, "short".to_owned());
    screen.set_snapshot(Snapshot::read(&mut host));
    assert!(screen.instruction_windows[2].is_none());
    assert_eq!(screen.instruction_windows[1].as_ref().unwrap().scroll.top, 1);
}

#[test]
fn instructions_publish_only_the_commit_at_the_composition_caret() {
    use iced_core::{
        input_method::Event::{Commit, Preedit},
        Event, Point,
    };
    theme::load_test_fonts();
    let mut host = FakeSubscreensHost::sample(TAB_INSTRUCTIONS as usize);
    host.labels.insert(CTL_INSTR_HINTS, "First\nSecond".into());
    let screen = EditorSubscreensScreen::new(synthetic_assets(), Snapshot::read(&mut host));
    let mut ui: Simulator<'_, Message, Theme, Cpu> =
        Simulator::with_size(Settings::default(), SIZE, screen.view::<Cpu>(SIZE));
    click_at(&mut ui, Point::new(23.0, 244.0));
    ui.simulate([
        Event::InputMethod(Preedit("ka".into(), Some(0..2))),
        Event::Window(iced_core::window::Event::RedrawRequested(iced_core::time::Instant::now())),
        Event::InputMethod(Commit("か".into())),
    ]);
    let edits = ui.into_messages().filter(|m| matches!(m, Message::EditCell { .. })).collect::<Vec<_>>();
    assert_eq!(edits, vec![Message::EditCell { control: CTL_INSTR_HINTS, text: "First\nかSecond".into() }]);
}

#[test]
fn instructions_place_the_caret_at_a_clicked_line_and_resolve_lookup_on_enter() {
    use iced_core::{keyboard::key::Named, Point};
    theme::load_test_fonts();
    let mut host = FakeSubscreensHost::sample(TAB_INSTRUCTIONS as usize);
    host.labels.insert(CTL_INSTR_HINTS, "First\nSecond\nThird".into());
    let screen = EditorSubscreensScreen::new(synthetic_assets(), Snapshot::read(&mut host));
    let mut ui: Simulator<'_, Message, Theme, Cpu> =
        Simulator::with_size(Settings::default(), SIZE, screen.view::<Cpu>(SIZE));
    click_at(&mut ui, Point::new(23.0, 244.0));
    ui.typewrite("é");
    ui.tap_key(Named::Home);
    ui.tap_key(Named::ArrowDown);
    ui.tap_key(Named::End);
    ui.tap_key(Named::Enter);
    ui.typewrite("Fourth");
    ui.tap_key(Named::ArrowUp);
    ui.tap_key(Named::Home);
    ui.tap_key(Named::Backspace);
    click_at(&mut ui, Point::new(35.0, 365.0));
    ui.typewrite("///20549");
    ui.tap_key(Named::Enter);
    let msgs = ui.into_messages().collect::<Vec<_>>();
    for text in ["First\néSecond\nThird", "First\néSecond\nThird\nFourth", "First\néSecondThird\nFourth"] {
        assert!(msgs.contains(&Message::EditCell { control: CTL_INSTR_HINTS, text: text.into() }), "{msgs:?}");
    }
    assert!(msgs.contains(&Message::SubmitText(CTL_INSTR_HISTORY)), "{msgs:?}");
    assert_eq!(msgs.iter().filter(|msg| matches!(msg, Message::SubmitText(_))).count(), 1);
}

#[test]
fn instructions_end_and_home_stay_on_the_same_soft_wrapped_row() {
    use iced_core::{keyboard::key::Named, Point};
    theme::load_test_fonts();
    let mut host = FakeSubscreensHost::sample(TAB_INSTRUCTIONS as usize);
    let document = "wide words ".repeat(30);
    host.labels.insert(CTL_INSTR_TEXT, document.clone());
    let screen = EditorSubscreensScreen::new(synthetic_assets(), Snapshot::read(&mut host));
    let mut ui: Simulator<'_, Message, Theme, Cpu> =
        Simulator::with_size(Settings::default(), SIZE, screen.view::<Cpu>(SIZE));
    click_at(&mut ui, Point::new(33.0, 85.0));
    ui.tap_key(Named::End);
    ui.tap_key(Named::Home);
    ui.typewrite("X");
    let msgs = ui.into_messages().collect::<Vec<_>>();
    assert!(msgs.contains(&Message::EditCell { control: CTL_INSTR_TEXT, text: format!("X{document}") }), "{msgs:?}");
}
