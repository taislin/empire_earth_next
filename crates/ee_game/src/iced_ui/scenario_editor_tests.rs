//! Unit tests (Levels 1–3) for the iced Scenario Editor main shell (`scenario_editor.rs`).

use std::collections::BTreeMap;

use super::*;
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
        h.lists.insert(
            CTL_TERRAIN_TYPE_LIST,
            vec!["Grassland".into(), "Deep Ocean".into(), "Oak Forest".into(), "Granite Cliff".into()],
        );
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

    fn active_tab_index(&mut self) -> usize {
        self.active_tab
    }

    fn ui_hidden(&mut self) -> bool {
        self.ui_hidden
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
// Level 1: Logic, Host Reads, Action Dispatch, Transparent 3D Viewport Hit-Testing
// =====================================================================================================================

#[test]
fn snapshot_reads_host_and_categorizes_terrains() {
    let mut host = FakeEditorHost::sample();
    let snap = Snapshot::read(&mut host);
    assert_eq!(snap.active_tab, EditorTab::Terrain);
    assert_eq!(snap.status_text, "Scenario: Troy.scn");
    assert_eq!(snap.help_text, "Paint terrain on the 3D map");
    assert_eq!(snap.terrain_palette.len(), 4);
    assert_eq!(snap.terrain_palette[0].category, "Ground");
    assert_eq!(snap.terrain_palette[1].category, "Water");
    assert_eq!(snap.terrain_palette[2].category, "Forest");
    assert_eq!(snap.terrain_palette[3].category, "Rock");

    // Empty host falls back to built-in default terrain palette
    let mut empty = FakeEditorHost::default();
    let snap_empty = Snapshot::read(&mut empty);
    assert_eq!(snap_empty.active_tab, EditorTab::Map);
    assert!(!snap_empty.terrain_palette.is_empty());
    assert_eq!(snap_empty.status_text, "Ready");
}

#[test]
fn update_dispatches_tab_toolbar_brush_and_property_actions() {
    let mut host = FakeEditorHost::sample();
    let mut screen = ScenarioEditorScreen::new(synthetic_assets(), Snapshot::read(&mut host));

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
    let mut screen = ScenarioEditorScreen::new(synthetic_assets(), Snapshot::read(&mut host));

    for size in [SIZE, Size::new(1920.0, 1080.0)] {
        let rects = screen.hit_rects(size);
        assert_eq!(rects.len(), 4);

        // Chrome areas are hit
        assert!(is_point_over_editor_ui(Point::new(size.width * 0.5, size.height * 0.02), &rects)); // top bar
        assert!(is_point_over_editor_ui(Point::new(size.width * 0.10, size.height * 0.50), &rects)); // sidebar
        assert!(is_point_over_editor_ui(Point::new(size.width * 0.50, size.height * 0.98), &rects)); // bottom bar
        assert!(is_point_over_editor_ui(Point::new(size.width * 0.92, size.height * 0.86), &rects)); // minimap

        // Center 3D terrain canvas is completely open for painting & placement
        assert!(!is_point_over_editor_ui(Point::new(size.width * 0.50, size.height * 0.50), &rects));
        assert!(!is_point_over_editor_ui(Point::new(size.width * 0.70, size.height * 0.35), &rects));
        assert!(!is_point_over_editor_ui(Point::new(size.width * 0.90, size.height * 0.25), &rects));
        assert!(!is_point_over_editor_ui(Point::new(size.width * 0.40, size.height * 0.85), &rects));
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
        "se_tab_areas",
        "se_tab_instructions",
        "se_tab_groups",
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

    // Simulator clicks on Terrain tab: click "Large" brush, "Deep Ocean" terrain, "Save" toolbar, "Tech" tab
    let mut ui: Simulator<'_, Message, Theme, Cpu> =
        Simulator::with_size(Settings::default(), SIZE, screen.view::<Cpu>(SIZE));
    ui.click("Large").expect("brush size button found");
    ui.click("Deep Ocean").expect("terrain palette item found");
    ui.click("Save").expect("save toolbar button found");
    ui.click("Tech").expect("tech tab button found");
    let msgs: Vec<Message> = ui.into_messages().collect();
    assert!(msgs.contains(&Message::SelectBrushSize(3)), "expected brush size 3: {msgs:?}");
    assert!(msgs.contains(&Message::SelectTerrain(1)), "expected terrain 1: {msgs:?}");
    assert!(msgs.contains(&Message::Toolbar(ToolbarAction::Save)), "expected Save: {msgs:?}");
    assert!(msgs.contains(&Message::SelectTab(EditorTab::Tech)), "expected Tech tab: {msgs:?}");
}

#[test]
fn golden_snapshots_for_editor_tabs_and_hidden_ui() {
    theme::load_test_fonts();
    let mut host = FakeEditorHost::sample();
    let mut screen = ScenarioEditorScreen::new(synthetic_assets(), Snapshot::read(&mut host));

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
