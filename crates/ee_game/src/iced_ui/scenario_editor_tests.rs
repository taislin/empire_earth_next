//! Unit tests (Levels 1–3) for the iced Scenario Editor main shell (`scenario_editor.rs`).

use std::collections::{BTreeMap, BTreeSet};

use super::*;
use crate::screens::scenario_editor::EE_SCREENS_SE_NEW_ENTRY;
use ee_iced::{Rgba, TreeNode};
use iced_core::{Font, Pixels, Point, Settings, Theme};
use iced_test::simulator::Simulator;

type Cpu = iced_tiny_skia::Renderer;

const SIZE: Size = Size::new(1024.0, 768.0);

#[derive(Default)]
struct FakeEditorHost {
    strings: BTreeMap<u32, String>,
    labels: BTreeMap<u32, String>,
    lists: BTreeMap<u32, Vec<String>>,
    selections: BTreeMap<u32, usize>,
    checked: BTreeSet<u32>,
    terrain_entries: Vec<(String, String)>,
    terrain_color_ramps: Vec<Vec<[f32; 3]>>,
    active_tab: usize,
    ui_hidden: bool,
}

impl FakeEditorHost {
    fn sample() -> Self {
        let mut h = Self { active_tab: 2, ui_hidden: false, ..Default::default() };
        h.labels.insert(CTL_LOAD_TEXT, "Scenario: Troy.scn".into());
        h.labels.insert(CTL_HELP_LABEL, "Paint terrain on the 3D map".into());
        h.strings.insert(EDITOR_TABS[0].help, "Map Settings".into());
        h.strings.insert(EDITOR_TABS[2].help, "Terrain Brush".into());
        h.lists.insert(CTL_PLAYER_COMBO, vec!["Player 1".into(), "Player 2".into()]);
        h.lists.insert(CTL_MAP_WIDTH, vec!["15".into(), "25".into()]);
        h.lists.insert(CTL_MAP_HEIGHT, vec!["15".into(), "25".into()]);
        h.lists.insert(CTL_MAP_DEFAULT_TERRAIN, vec!["Grass".into()]);
        h.lists.insert(CTL_MAP_ELEVATION_FILE, vec!["<NONE>".into()]);
        h.terrain_entries = vec![
            ("Grassland".into(), "Grass".into()),
            ("Deep Ocean".into(), "Water".into()),
            ("Oak Forest".into(), "Forest".into()),
            ("Granite Cliff".into(), "Rock".into()),
        ];
        h.terrain_color_ramps =
            vec![vec![[0.6, 0.57, 0.53], [0.54, 0.51, 0.40]], vec![[0.56, 0.55, 0.44], [0.52, 0.49, 0.25]]];
        h.selections.insert(CTL_TERRAIN_COLOR_LIST, 0);
        h.lists.insert(CTL_UNIT_LIST, vec!["Citizen".into(), "Clubman".into()]);
        h.lists.insert(CTL_TRIGGER_ENTRY_LIST, vec!["Victory Condition".into(), "Reinforcements".into()]);
        h
    }
}

impl ScenarioEditorHost for FakeEditorHost {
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

    fn active_tab_index(&mut self) -> usize {
        self.active_tab
    }

    fn ui_hidden(&mut self) -> bool {
        self.ui_hidden
    }

    fn terrain_entries(&mut self) -> Vec<(String, String)> {
        self.terrain_entries.clone()
    }

    fn terrain_color_ramps(&mut self) -> Vec<Vec<[f32; 3]>> {
        self.terrain_color_ramps.clone()
    }
}

fn synthetic_assets() -> Assets {
    let panel_rgba = Rgba { width: 16, height: 16, pixels: [225, 210, 175, 255].repeat(16 * 16) };
    let buttons_rgba = Rgba { width: 256, height: 256, pixels: [120, 105, 80, 255].repeat(256 * 256) };
    let controls_sheet = Rgba { width: 128, height: 128, pixels: [180, 185, 190, 255].repeat(128 * 128) };
    Assets { chrome: EditorChromeAssets::from_textures(&panel_rgba, &buttons_rgba, &controls_sheet) }
}

fn check_snapshot(ui: &mut Simulator<'_, Message, Theme, Cpu>, name: &str) -> String {
    crate::iced_ui::golden::check(ui, name)
}

// =====================================================================================================================
// Level 1: Logic, Host Reads, Action Dispatch, Transparent 3D Viewport Hit-Testing
// =====================================================================================================================

#[test]
fn snapshot_reads_host_and_data_driven_terrains() {
    let mut host = FakeEditorHost::sample();
    host.strings.insert(20500, "Pinselgroesse".into());
    host.strings.insert(20511, "Gelaendetyp".into());
    let snap = Snapshot::read(&mut host);
    assert_eq!(snap.active_tab, EditorTab::Terrain);
    assert_eq!(snap.status_text, "Scenario: Troy.scn");
    assert_eq!(snap.help_text, "Paint terrain on the 3D map");
    assert_eq!(snap.brush_size_header, "Pinselgroesse");
    assert_eq!(snap.terrain_type_header, "Gelaendetyp");
    assert_eq!(snap.terrain_palette.len(), 4);
    assert_eq!(snap.terrain_palette[0].category, "Grass");
    assert_eq!(snap.terrain_palette[1].category, "Water");
    assert_eq!(snap.terrain_palette[2].category, "Forest");
    assert_eq!(snap.terrain_palette[3].category, "Rock");
    assert_eq!(snap.terrain_color_ramps.len(), 2);
    assert_eq!(snap.selected_terrain_color, Some(0));

    // Empty host stays empty (no demo/placeholder data)
    let mut empty = FakeEditorHost::default();
    let snap_empty = Snapshot::read(&mut empty);
    assert_eq!(snap_empty.active_tab, EditorTab::Map);
    assert!(snap_empty.terrain_palette.is_empty());
    assert_eq!(snap_empty.selected_terrain, None);
    assert!(snap_empty.terrain_color_ramps.is_empty());
    assert_eq!(snap_empty.selected_terrain_color, None);
    assert!(snap_empty.players.is_empty());
    assert!(snap_empty.unit_palette.is_empty());
    assert_eq!(snap_empty.selected_unit, None);
    assert!(snap_empty.trigger_tree.is_empty());
    assert_eq!(snap_empty.selected_tree_node, None);
    assert!(snap_empty.status_text.is_empty());
}

#[test]
fn update_dispatches_tab_toolbar_brush_and_property_actions() {
    let mut host = FakeEditorHost::sample();
    let mut snap = Snapshot::read(&mut host);
    snap.trigger_tree = vec![TreeNode::branch(1, "Triggers", true, vec![TreeNode::leaf(10, "Victory")])];
    snap.trigger_props = vec![
        PropertyRow { id: 1, label: "Name".into(), value: PropertyValue::Text("Victory".into()) },
        PropertyRow { id: 2, label: "Active".into(), value: PropertyValue::Toggle(true) },
    ];
    let mut screen = ScenarioEditorScreen::new(synthetic_assets(), snap);

    // Tab switches
    assert_eq!(screen.update(Message::SelectTab(EditorTab::Elevation)), vec![Action::TriggerControl(CTL_TAB_BASE + 1)]);
    assert_eq!(screen.snapshot().active_tab, EditorTab::Elevation);

    // Areas switches to triggers tab + fires EE_SCREENS_SE_SHOW_TAB
    assert_eq!(
        screen.update(Message::SelectTab(EditorTab::Areas)),
        vec![Action::TriggerControl(CTL_TAB_BASE + 4), Action::ScenarioEvent(EE_SCREENS_SE_SHOW_TAB)]
    );

    // Tech opens Civ Builder without leaving current tab
    assert_eq!(
        screen.update(Message::SelectTab(EditorTab::Tech)),
        vec![Action::ScenarioEvent(EE_SCREENS_SE_OPEN_CIV_BUILDER)]
    );
    assert_eq!(screen.snapshot().active_tab, EditorTab::Areas);

    // Toolbar actions
    assert_eq!(
        screen.update(Message::Toolbar(ToolbarAction::Save)),
        vec![Action::ScenarioEvent(EE_SCREENS_SE_SAVE_SCENARIO)]
    );
    assert_eq!(
        screen.update(Message::Toolbar(ToolbarAction::Load)),
        vec![Action::ScenarioEvent(EE_SCREENS_SE_LOAD_SCENARIO)]
    );
    assert_eq!(
        screen.update(Message::Toolbar(ToolbarAction::Test)),
        vec![Action::ScenarioEvent(EE_SCREENS_SE_TEST_SCENARIO)]
    );
    assert_eq!(
        screen.update(Message::Toolbar(ToolbarAction::MenuExit)),
        vec![Action::ScenarioEvent(EE_SCREENS_SE_EXIT_SCENARIO)]
    );
    assert_eq!(
        screen.update(Message::Toolbar(ToolbarAction::HomeCamera)),
        vec![Action::ScenarioEvent(EE_SCREENS_SE_HOME_ROTATION)]
    );
    assert_eq!(
        screen.update(Message::Toolbar(ToolbarAction::QuickLoad)),
        vec![Action::TriggerControl(CTL_TOOLBAR_QUICK_LOAD)]
    );
    assert_eq!(
        screen.update(Message::Toolbar(ToolbarAction::QuickSave)),
        vec![Action::TriggerControl(CTL_TOOLBAR_QUICK_SAVE)]
    );

    // Brush size, terrain mode, terrain select, elevation tool
    assert_eq!(screen.update(Message::SelectBrushSize(3)), vec![Action::TriggerControl(CTL_BRUSH_BASE + 3)]);
    assert_eq!(screen.snapshot().brush_size, 3);
    assert_eq!(
        screen.update(Message::SelectTerrainMode(TerrainPaintMode::Bulldozer)),
        vec![Action::TriggerControl(CTL_TERRAIN_BULLDOZER)]
    );
    assert_eq!(
        screen.update(Message::SelectTerrain(2)),
        vec![Action::SelectListLine { control: CTL_TERRAIN_TYPE_LIST, line: 2 }]
    );
    assert_eq!(
        screen.update(Message::SelectElevationTool(ElevationTool::Cliffs)),
        vec![Action::TriggerControl(CTL_ELEV_CLIFFS), Action::ScenarioEvent(EE_SCREENS_SE_ELEVATION_TOOL)]
    );

    // Player cycle
    assert_eq!(
        screen.update(Message::CyclePlayer(1)),
        vec![Action::SelectPlayer(1), Action::ScenarioEvent(EE_SCREENS_SE_NEW_PLAYER)]
    );
    assert_eq!(screen.snapshot().active_player, 1);

    // Trigger tree toggle and property edit
    screen.update(Message::SelectTab(EditorTab::Triggers));
    screen.update(Message::TreeToggle(1));
    assert!(!screen.snapshot().trigger_tree[0].expanded);
    screen.update(Message::PropertyChanged(PropertyChange::Toggle(2, false)));
    assert_eq!(screen.snapshot().trigger_props[1].value, PropertyValue::Toggle(false));
    assert_eq!(
        screen.update(Message::TriggerAction(EE_SCREENS_SE_NEW_ENTRY)),
        vec![Action::ScenarioEvent(EE_SCREENS_SE_NEW_ENTRY)]
    );

    // Hide UI toggle
    screen.update(Message::ToggleHideUi);
    assert!(screen.snapshot().ui_hidden);
    screen.update(Message::ToggleHideUi);
    assert!(!screen.snapshot().ui_hidden);
}

#[test]
fn center_3d_viewport_is_transparent_in_hit_rects() {
    let mut host = FakeEditorHost::sample();
    let mut snap = Snapshot::read(&mut host);
    snap.trigger_tree = vec![TreeNode::branch(1, "Triggers", true, vec![TreeNode::leaf(10, "Victory")])];
    snap.trigger_props = vec![
        PropertyRow { id: 1, label: "Name".into(), value: PropertyValue::Text("Victory".into()) },
        PropertyRow { id: 2, label: "Active".into(), value: PropertyValue::Toggle(true) },
    ];
    let mut screen = ScenarioEditorScreen::new(synthetic_assets(), snap);

    for size in [SIZE, Size::new(1920.0, 1080.0)] {
        let rects = screen.hit_rects(size);
        assert_eq!(rects.len(), 2);

        // Bottom parchment panel and minimap are hit
        assert!(is_point_over_editor_ui(Point::new(size.width * 0.50, size.height * 0.90), &rects));
        assert!(is_point_over_editor_ui(Point::new(size.width * 0.92, size.height * 0.86), &rects));

        // Entire upper 3D terrain canvas (y < 606/768) is completely open for painting & placement
        assert!(!is_point_over_editor_ui(Point::new(size.width * 0.50, size.height * 0.02), &rects));
        assert!(!is_point_over_editor_ui(Point::new(size.width * 0.10, size.height * 0.50), &rects));
        assert!(!is_point_over_editor_ui(Point::new(size.width * 0.50, size.height * 0.50), &rects));
        assert!(!is_point_over_editor_ui(Point::new(size.width * 0.70, size.height * 0.35), &rects));
        assert!(!is_point_over_editor_ui(Point::new(size.width * 0.90, size.height * 0.25), &rects));
    }

    // When UI is hidden, only the top-right Show UI button captures input
    screen.update(Message::ToggleHideUi);
    let hidden_rects = screen.hit_rects(SIZE);
    assert_eq!(hidden_rects.len(), 1);
    assert!(is_point_over_editor_ui(Point::new(SIZE.width * 0.95, SIZE.height * 0.02), &hidden_rects));
    assert!(!is_point_over_editor_ui(Point::new(SIZE.width * 0.10, SIZE.height * 0.50), &hidden_rects));
    assert!(!is_point_over_editor_ui(Point::new(SIZE.width * 0.50, SIZE.height * 0.50), &hidden_rects));
}

// =====================================================================================================================
// Level 2 & 3: Simulator Interaction, Probe Discovery, and Golden CPU Snapshots
// =====================================================================================================================

#[test]
fn simulator_clicks_tabs_toolbar_brushes_and_probes_widgets() {
    theme::load_test_fonts();
    let mut host = FakeEditorHost::sample();
    let screen = ScenarioEditorScreen::new(synthetic_assets(), Snapshot::read(&mut host));

    // Probe lists top tabs, toolbar buttons, brush sizes, and terrain palette
    let mut renderer = Cpu::new(Font::with_name("Fira Sans"), Pixels(16.0));
    let probed = ee_iced::probe::probe(screen.view::<Cpu>(SIZE), SIZE, &mut renderer);
    let keys: Vec<&str> = probed.iter().map(|p| p.key).collect();
    for expected in [
        "se_tab_map",
        "se_tab_terrain",
        "se_tab_elevation",
        "se_tab_players",
        "se_tab_units",
        "se_tab_triggers",
        "se_tab_instructions",
        "se_tab_tech",
        "se_btn_save",
        "se_btn_test",
        "se_btn_exit",
        "se_brush_tiny",
        "se_brush_huge",
        "se_terrain_palette",
    ] {
        assert!(keys.contains(&expected), "missing probed key {expected} in {keys:?}");
    }

    // Simulator clicks on Terrain tab: click "Large" brush, "Deep Ocean" terrain, "Save" toolbar, and "Tech" tab
    let save_center =
        probed.iter().find(|p| p.key == "se_btn_save").map(|p| p.bounds.center()).expect("se_btn_save bounds probed");
    let tech_center =
        probed.iter().find(|p| p.key == "se_tab_tech").map(|p| p.bounds.center()).expect("se_tab_tech bounds probed");
    let mut ui: Simulator<'_, Message, Theme, Cpu> =
        Simulator::with_size(Settings::default(), SIZE, screen.view::<Cpu>(SIZE));
    ui.click("Large").expect("brush size button found");
    ui.click("Deep Ocean").expect("terrain palette item found");
    let mut msgs: Vec<Message> = ui.into_messages().collect();

    let mut ui2: Simulator<'_, Message, Theme, Cpu> =
        Simulator::with_size(Settings::default(), SIZE, screen.view::<Cpu>(SIZE));
    ui2.point_at(save_center);
    ui2.simulate(ee_iced::events::click_at(save_center));
    ui2.point_at(tech_center);
    ui2.simulate(ee_iced::events::click_at(tech_center));
    msgs.extend(ui2.into_messages());
    assert!(msgs.contains(&Message::SelectBrushSize(3)), "expected brush size 3: {msgs:?}");
    assert!(msgs.contains(&Message::SelectTerrain(1)), "expected terrain 1: {msgs:?}");
    assert!(msgs.contains(&Message::Toolbar(ToolbarAction::Save)), "expected Save: {msgs:?}");
    assert!(msgs.contains(&Message::SelectTab(EditorTab::Tech)), "expected Tech tab: {msgs:?}");
}

#[test]
fn minimap_snapshot_and_gpu_override_roundtrip() {
    let mut host = FakeEditorHost::sample();
    let mut snap = Snapshot::read(&mut host);
    snap.trigger_tree = vec![TreeNode::branch(1, "Triggers", true, vec![TreeNode::leaf(10, "Victory")])];
    snap.trigger_props = vec![
        PropertyRow { id: 1, label: "Name".into(), value: PropertyValue::Text("Victory".into()) },
        PropertyRow { id: 2, label: "Active".into(), value: PropertyValue::Toggle(true) },
    ];
    let mut screen = ScenarioEditorScreen::new(synthetic_assets(), snap);
    assert_eq!(screen.gpu_minimap_revision(), 0);
    assert!(!screen.active_minimap().show_camera_lines);

    let cpu_mm = MinimapSnapshot::from_gpu_readback(
        16,
        16,
        [99, 136, 74, 255].repeat(16 * 16),
        [[0.4, 0.4, 0.6, 0.4], [0.6, 0.4, 0.65, 0.6], [0.65, 0.6, 0.35, 0.6], [0.35, 0.6, 0.4, 0.4]],
        false,
    );
    screen.set_gpu_minimap(42, cpu_mm.clone());
    assert_eq!(screen.gpu_minimap_revision(), 42);
    assert_eq!(screen.active_minimap(), &cpu_mm);
    assert!(screen.active_minimap().show_camera_lines);

    screen.clear_gpu_minimap();
    assert_eq!(screen.gpu_minimap_revision(), 0);
}

#[test]
fn golden_snapshots_for_editor_tabs_and_hidden_ui() {
    theme::load_test_fonts();
    let mut host = FakeEditorHost::sample();
    let mut snap = Snapshot::read(&mut host);
    snap.trigger_tree = vec![TreeNode::branch(1, "Triggers", true, vec![TreeNode::leaf(10, "Victory")])];
    snap.trigger_props = vec![
        PropertyRow { id: 1, label: "Name".into(), value: PropertyValue::Text("Victory".into()) },
        PropertyRow { id: 2, label: "Active".into(), value: PropertyValue::Toggle(true) },
    ];
    let mut screen = ScenarioEditorScreen::new(synthetic_assets(), snap);

    // 1. Terrain tab
    let h_terrain = {
        let mut ui: Simulator<'_, Message, Theme, Cpu> =
            Simulator::with_size(Settings::default(), SIZE, screen.view::<Cpu>(SIZE));
        check_snapshot(&mut ui, "scenario_editor_terrain")
    };

    // 2. Elevation tab
    screen.update(Message::SelectTab(EditorTab::Elevation));
    let h_elev = {
        let mut ui: Simulator<'_, Message, Theme, Cpu> =
            Simulator::with_size(Settings::default(), SIZE, screen.view::<Cpu>(SIZE));
        check_snapshot(&mut ui, "scenario_editor_elevation")
    };

    // 3. Units tab
    screen.update(Message::SelectTab(EditorTab::Units));
    let h_units = {
        let mut ui: Simulator<'_, Message, Theme, Cpu> =
            Simulator::with_size(Settings::default(), SIZE, screen.view::<Cpu>(SIZE));
        check_snapshot(&mut ui, "scenario_editor_units")
    };

    // 4. Triggers tab (TreeView + PropertyGrid)
    screen.update(Message::SelectTab(EditorTab::Triggers));
    let h_trig = {
        let mut ui: Simulator<'_, Message, Theme, Cpu> =
            Simulator::with_size(Settings::default(), SIZE, screen.view::<Cpu>(SIZE));
        check_snapshot(&mut ui, "scenario_editor_triggers")
    };

    // 5. Hidden UI (maximal transparent 3D viewport)
    screen.update(Message::ToggleHideUi);
    let h_hidden = {
        let mut ui: Simulator<'_, Message, Theme, Cpu> =
            Simulator::with_size(Settings::default(), SIZE, screen.view::<Cpu>(SIZE));
        check_snapshot(&mut ui, "scenario_editor_hidden_ui")
    };

    // Every state renders distinct pixels
    let hashes = [&h_terrain, &h_elev, &h_units, &h_trig, &h_hidden];
    for i in 0..hashes.len() {
        for j in (i + 1)..hashes.len() {
            assert_ne!(hashes[i], hashes[j], "snapshots {i} and {j} unexpectedly identical");
        }
    }
    let _ = TreeNode::leaf(0, "");
}

#[test]
fn toolbar_and_tab_actions_emit_valid_scenario_editor_events() {
    let mut host = FakeEditorHost::sample();
    let mut snap = Snapshot::read(&mut host);
    snap.trigger_tree = vec![TreeNode::branch(1, "Triggers", true, vec![TreeNode::leaf(10, "Victory")])];
    snap.trigger_props = vec![
        PropertyRow { id: 1, label: "Name".into(), value: PropertyValue::Text("Victory".into()) },
        PropertyRow { id: 2, label: "Active".into(), value: PropertyValue::Toggle(true) },
    ];
    let mut screen = ScenarioEditorScreen::new(synthetic_assets(), snap);
    let actions = screen.update(Message::Toolbar(ToolbarAction::MenuExit));
    assert!(actions.iter().any(|a| matches!(a, Action::ScenarioEvent(ev) if *ev == crate::screens::scenario_editor::EE_SCREENS_SE_EXIT_SCENARIO)));
    let actions = screen.update(Message::Toolbar(ToolbarAction::Save));
    assert!(actions.iter().any(|a| matches!(a, Action::ScenarioEvent(ev) if *ev == crate::screens::scenario_editor::EE_SCREENS_SE_SAVE_SCENARIO)));
}

#[test]
fn layout_fits_viewport_at_800x600_and_1920x1080() {
    let mut host = FakeEditorHost::sample();
    let screen = ScenarioEditorScreen::new(synthetic_assets(), Snapshot::read(&mut host));
    crate::iced_ui::golden::assert_layout_at_800x600_and_1920x1080("scenario_editor", |size| screen.view::<Cpu>(size));
}
