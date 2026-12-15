//! Unit tests (Levels 1–3) for the iced Scenario Editor main shell (`scenario_editor.rs`).

use std::collections::{BTreeMap, BTreeSet};

use super::super::editor_subscreens::help::HelpPopup;
use super::super::editor_subscreens::scroll::{ListScroll, ListScrollCall};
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
    visible: BTreeSet<u32>,
    terrain_entries: Vec<(String, String)>,
    terrain_preview: Option<iced_core::image::Handle>,
    terrain_color_ramps: Vec<Vec<[f32; 3]>>,
    active_tab: usize,
    entries: crate::screens::editor_tscreen::TriggerEntries,
    ui_hidden: bool,
    /// The shown controls' rectangles, texts, lines and checks (`controls`).
    controls: Vec<DetailControl>,
    thumbs: BTreeMap<u32, [i32; 4]>,
    rotation: u32,
    scrolls: BTreeMap<u32, ListScroll>,
    help: Option<HelpPopup>,
}

fn ctl(id: u32, kind: DetailControlKind, rect: [f32; 4], text: &str) -> DetailControl {
    DetailControl {
        id,
        kind,
        rect,
        text: text.into(),
        checked: false,
        centered: false,
        lines: Vec::new(),
        selected: None,
        thumb: None,
    }
}

/// The map tab as the toolkit shows a blank map's controls at 1024 x 768 (`editor_map.rs`), or a random one's.
fn map_tab_controls(random: bool) -> Vec<DetailControl> {
    use DetailControlKind as K;
    let combo = |id, rect, lines: &[&str], sel: usize| {
        let mut c = ctl(id, K::Combo, rect, lines[sel]);
        c.lines = lines.iter().map(|s| s.to_string()).collect();
        c.selected = Some(sel);
        c
    };
    let radio = |id, y: f32, text, on| {
        let mut c = ctl(id, K::Radio, [25.0, y, 125.0, y + 20.0], text);
        c.checked = on;
        c
    };
    let sizes = ["15", "25", "35", "45", "55", "65"];
    let mut v = vec![
        radio(CTL_MAP_BLANK_RADIO, 616.0, "Blank", !random),
        radio(CTL_MAP_RANDOM_RADIO, 636.0, "Random", random),
        radio(CTL_MAP_SEED_RADIO, 656.0, "Seed", false),
    ];
    if random {
        v.push(ctl(0x73, K::Label, [130.0, 616.0, 285.0, 627.0], "Map Size"));
        v.push(combo(0x72, [130.0, 631.0, 285.0, 651.0], &["Tiny", "Small", "Medium", "Large"], 1));
        v.push(ctl(0x68, K::Label, [130.0, 654.0, 284.0, 665.0], "Map Style"));
        v.push(combo(CTL_MAP_STYLE, [130.0, 669.0, 285.0, 689.0], &["Continental", "Islands"], 0));
    } else {
        v.push(ctl(0x66, K::Label, [130.0, 616.0, 205.0, 627.0], "Map Width"));
        v.push(ctl(0x67, K::Label, [210.0, 616.0, 285.0, 627.0], "Map Height"));
        v.push(combo(CTL_MAP_WIDTH, [130.0, 631.0, 205.0, 651.0], &sizes, 0));
        v.push(combo(CTL_MAP_HEIGHT, [210.0, 631.0, 285.0, 651.0], &sizes, 0));
        v.push(ctl(0x64, K::Label, [130.0, 654.0, 284.0, 665.0], "Default Terrain"));
        v.push(combo(CTL_MAP_DEFAULT_TERRAIN, [130.0, 669.0, 285.0, 689.0], &["Grass"], 0));
    }
    v.push(ctl(0x74, K::Label, [299.0, 616.0, 499.0, 627.0], "Elevation File"));
    v.push(combo(CTL_MAP_ELEVATION_FILE, [299.0, 631.0, 499.0, 651.0], &["<NONE>"], 0));
    v
}

impl FakeEditorHost {
    /// Populates the string table entries read by [`Snapshot::read`] (matching `ee_base::string_ids`).
    fn with_strings(active_tab: usize) -> Self {
        let mut h = Self { active_tab, ui_hidden: false, ..Default::default() };
        for (id, text) in [
            (8538, "Hide UI"),
            (20001, "Map Height"),
            (20005, "Blank"),
            (20006, "Random"),
            (20007, "Seed"),
            (20008, "Default Terrain"),
            (20012, "Create Map"),
            (20013, "Map Width"),
            (20500, "Brush Size"),
            (20501, "Tiny"),
            (20502, "Small"),
            (20503, "Medium"),
            (20504, "Large"),
            (20505, "Huge"),
            (20508, "Terrain"),
            (20510, "Bulldozer"),
            (20511, "Terrain Type"),
            (20542, "Terrain Color"),
            (30465, "Paint Hills"),
            (30466, "Paint Cliffs"),
            (30467, "Paint Cliff Paths"),
            (30482, "Elevation File"),
        ] {
            h.strings.insert(id, text.into());
        }
        h
    }

    fn sample() -> Self {
        let mut h = Self::with_strings(2);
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
        h.entries.names = ["Victory Condition".into(), "Reinforcements".into()].into();
        h.visible.insert(CTL_HIDE_UI_CHECKBOX);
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
        // the Hide UI box is checked while the panels show
        if control == CTL_HIDE_UI_CHECKBOX {
            return !self.ui_hidden;
        }
        self.checked.contains(&control)
    }

    fn is_visible(&mut self, control: u32) -> bool {
        self.visible.contains(&control)
    }

    fn active_tab_index(&mut self) -> usize {
        self.active_tab
    }

    fn terrain_entries(&mut self) -> Vec<(String, String)> {
        self.terrain_entries.clone()
    }

    fn terrain_thumbnails(&mut self) -> std::sync::Arc<[Option<iced_core::image::Handle>]> {
        vec![self.terrain_preview.clone()].into()
    }
    fn terrain_preview(&mut self) -> Option<iced_core::image::Handle> {
        self.terrain_preview.clone()
    }
    fn terrain_color_ramps(&mut self) -> Vec<Vec<[f32; 3]>> {
        self.terrain_color_ramps.clone()
    }

    fn trigger_entries(&mut self) -> crate::screens::editor_tscreen::TriggerEntries {
        self.entries.clone()
    }

    fn map_controls(&mut self) -> Vec<DetailControl> {
        self.controls.iter().filter(|c| MAP_TAB_CONTROLS.contains(&(c.id, c.kind))).cloned().collect()
    }

    fn slider_thumb(&mut self, control: u32) -> Option<[i32; 4]> {
        self.thumbs.get(&control).copied()
    }

    fn unit_rotation(&mut self) -> u32 {
        self.rotation
    }

    fn list_scroll(&mut self, control: u32) -> Option<ListScroll> {
        self.scrolls.get(&control).copied()
    }

    fn help_popup(&mut self) -> Option<HelpPopup> {
        self.help.clone()
    }
}

fn synthetic_assets() -> Assets {
    synthetic_assets_with_panel(None)
}

fn synthetic_assets_with_panel(unit: Option<&Rgba>) -> Assets {
    let panel_rgba = Rgba { width: 16, height: 16, pixels: [225, 210, 175, 255].repeat(16 * 16) };
    let buttons_rgba = Rgba { width: 256, height: 256, pixels: [120, 105, 80, 255].repeat(256 * 256) };
    let controls_sheet = Rgba { width: 128, height: 128, pixels: [180, 185, 190, 255].repeat(128 * 128) };
    Assets { chrome: EditorChromeAssets::from_textures_with_unit_bg(&panel_rgba, unit, &buttons_rgba, &controls_sheet) }
}

fn check_snapshot(ui: &mut Simulator<'_, Message, Theme, Cpu>, name: &str) -> String {
    crate::iced_ui::golden::check(ui, name)
}

// =====================================================================================================================
// Level 1: Logic, Host Reads, Action Dispatch, Transparent 3D Viewport Hit-Testing
// =====================================================================================================================

#[test]
fn trigger_page_maps_entries_and_clicks_between_rows_and_tree_ids() {
    let mut host = FakeEditorHost::sample();
    host.entries.selected = Some(1);
    assert!(Snapshot::read(&mut host).trigger_tree.is_empty());
    host.active_tab = 4;
    let mut screen = ScenarioEditorScreen::new(synthetic_assets(), Snapshot::read(&mut host));
    assert_eq!(screen.snapshot().selected_tree_node, Some(2));
    assert!(screen.update(Message::TreeSelect(0)).is_empty());
    assert!(screen.update(Message::TreeSelect(3)).is_empty());
    assert_eq!(screen.update(Message::TreeSelect(1)), vec![Action::ChooseEntry(0)]);
    assert_eq!(screen.snapshot().selected_tree_node, Some(1));
    host.entries.names = ["Victory Condition".into()].into();
    screen.refresh_snapshot(Snapshot::read(&mut host));
    assert_eq!(screen.snapshot().selected_tree_node, None);
}

#[test]
fn refreshed_preview_tracks_the_palette_selection() {
    let mut host = FakeEditorHost::sample();
    let mut editor = ScenarioEditorScreen::new(synthetic_assets(), Snapshot::read(&mut host));
    assert!(editor.snapshot().terrain_preview.is_none());
    let image = iced_core::image::Handle::from_rgba(1, 1, vec![12u8, 120, 124, 255]);
    host.terrain_preview = Some(image.clone());
    editor.refresh_snapshot(Snapshot::read(&mut host));
    assert_eq!(editor.snapshot().terrain_preview.as_ref(), Some(&image));
    assert_eq!(editor.snapshot().terrain_thumbnails[0].as_ref(), Some(&image));
}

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
    let mut empty = FakeEditorHost::with_strings(0);
    let snap_empty = Snapshot::read(&mut empty);
    assert_eq!(snap_empty.active_tab, EditorTab::Map);
    assert_eq!(snap_empty.elevation_tool_labels, ["Paint Hills", "Paint Cliffs", "Paint Cliff Paths"]);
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
#[should_panic(expected = "missing string table entry")]
fn missing_string_table_entry_panics_in_tests() {
    let mut empty = FakeEditorHost::default();
    let _ = Snapshot::read(&mut empty);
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

    // Open Triggers first so that Areas receives the page switch.
    assert_eq!(
        screen.update(Message::SelectTab(EditorTab::Areas)),
        vec![
            Action::TriggerControl(CTL_TAB_BASE + 4),
            Action::ShowTriggerTab(crate::iced_ui::editor_triggers::TriggerSubScreen::Areas)
        ]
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
        vec![Action::SelectElevationTool(ElevationTool::Cliffs)]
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

    // Hide UI toggle emits toolkit control trigger action
    assert_eq!(screen.update(Message::ToggleHideUi), vec![Action::TriggerControl(CTL_HIDE_UI_CHECKBOX)]);
    assert!(screen.snapshot().ui_hidden);
    assert_eq!(screen.update(Message::ToggleHideUi), vec![Action::TriggerControl(CTL_HIDE_UI_CHECKBOX)]);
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

    // When UI is hidden, only the toolkit's Hide UI checkbox (849..869, 718..738) captures input
    screen.update(Message::ToggleHideUi);
    let hidden_rects = screen.hit_rects(SIZE);
    assert_eq!(hidden_rects.len(), 1);
    assert!(is_point_over_editor_ui(Point::new(859.0, 728.0), &hidden_rects));
    assert!(!is_point_over_editor_ui(Point::new(SIZE.width * 0.95, SIZE.height * 0.02), &hidden_rects));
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
        "se_chk_hide_ui",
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
    let mut msgs: Vec<Message> = ui.into_messages().filter(|m| !matches!(m, Message::PointerMoved { .. })).collect();

    let mut ui2: Simulator<'_, Message, Theme, Cpu> =
        Simulator::with_size(Settings::default(), SIZE, screen.view::<Cpu>(SIZE));
    ui2.point_at(save_center);
    ui2.simulate(ee_iced::events::click_at(save_center));
    ui2.point_at(tech_center);
    ui2.simulate(ee_iced::events::click_at(tech_center));
    msgs.extend(ui2.into_messages().filter(|m| !matches!(m, Message::PointerMoved { .. })));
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
    for viewport in crate::iced_ui::golden::LAYOUT_VIEWPORTS {
        let mut renderer = Cpu::new(Font::DEFAULT, Pixels(16.0));
        let probed = ee_iced::probe::probe(screen.view::<Cpu>(viewport), viewport, &mut renderer);
        assert!(!probed.is_empty());
        for p in &probed {
            let b = p.bounds;
            assert!(b.width > 0.0 && b.height > 0.0, "{} non-positive {b:?}", p.key);
            assert!(
                b.x >= -1.0
                    && b.y >= -1.0
                    && b.x + b.width <= viewport.width + 1.0
                    && b.y + b.height <= viewport.height + 1.0,
                "{} out of bounds {b:?} at {viewport:?}",
                p.key
            );
        }
        // Check non-overlap for all sibling pairs except `se_chk_hide_ui` (849..869, 718..738), which intentionally
        // sits on the toolkit's bottom-left minimap corner over `hud_minimap` and the corner of `se_btn_exit`.
        for i in 0..probed.len() {
            for j in (i + 1)..probed.len() {
                let (ka, kb) = (probed[i].key, probed[j].key);
                if matches!(
                    (ka, kb),
                    ("se_btn_exit" | "hud_minimap", "se_chk_hide_ui")
                        | ("se_chk_hide_ui", "se_btn_exit" | "hud_minimap")
                ) {
                    continue;
                }
                // a list's scroll bar lies over its list's right edge, as the toolkit's bar does
                if ka.starts_with("list_scroll_") || kb.starts_with("list_scroll_") {
                    continue;
                }
                let (a, b) = (probed[i].bounds, probed[j].bounds);
                let overlaps = a.x < b.x + b.width - 1.5
                    && a.x + a.width > b.x + 1.5
                    && a.y < b.y + b.height - 1.5
                    && a.y + a.height > b.y + 1.5;
                assert!(
                    !overlaps,
                    "scenario_editor: widgets `{ka}` ({a:?}) and `{kb}` ({b:?}) overlap at {viewport:?}"
                );
            }
        }
    }
}

fn render_rgba(s: &ScenarioEditorScreen) -> Vec<u8> {
    use iced_core::renderer::Headless;
    let mut r = Cpu::new(Font::with_name("Fira Sans"), Pixels(16.0));
    let mut elem = s.view::<Cpu>(SIZE);
    let mut tree = iced_core::widget::Tree::new(&elem);
    let node = elem.as_widget_mut().layout(&mut tree, &r, &iced_core::layout::Limits::new(Size::ZERO, SIZE));
    let viewport = Rectangle::with_size(SIZE);
    elem.as_widget().draw(
        &tree,
        &mut r,
        &Theme::Dark,
        &iced_core::renderer::Style { text_color: Color::WHITE },
        iced_core::Layout::new(&node),
        iced_core::mouse::Cursor::Unavailable,
        &viewport,
    );
    r.screenshot(iced_core::Size::new(SIZE.width as u32, SIZE.height as u32), 1.0, Color::BLACK)
}

#[test]
fn units_panel_tiles_its_own_art_and_leaves_the_world_clear() {
    theme::load_test_fonts();
    let marker = [19, 211, 97, 255];
    let mut unit = Rgba { width: 256, height: 256, pixels: [90, 78, 130, 255].repeat(256 * 256) };
    unit.pixels[40 * 256 * 4..41 * 256 * 4].copy_from_slice(&marker.repeat(256));
    let assets = synthetic_assets_with_panel(Some(&unit));
    let mut host = units_host();
    let mut screen = ScenarioEditorScreen::new(assets, Snapshot::read(&mut host));
    let pixels = render_rgba(&screen);
    let has_marker = |frame: &[u8], y: usize, x: std::ops::Range<usize>| {
        frame[(y * 1024 + x.start) * 4..(y * 1024 + x.end) * 4].as_chunks::<4>().0.contains(&marker)
    };
    for y in [40, 295, 550] {
        assert!(has_marker(&pixels, y, 0..224), "missing Units tile at row {y}");
        assert!(!has_marker(&pixels, y, 224..1024));
    }
    screen.update(Message::ToggleHideUi);
    assert!(!has_marker(&render_rgba(&screen), 40, 0..224));
}

#[test]
fn hide_ui_checkbox_dispatches_roundtrips_and_matches_toolkit_checked_state() {
    theme::load_test_fonts();

    let mut host = FakeEditorHost::sample();
    // Build assets with distinct checked (green) vs unchecked (red) checkbox sprites so we verify visual state.
    let mut assets = synthetic_assets();
    assets.chrome.controls.checkbox.checked = iced_core::image::Handle::from_rgba(2, 2, [0, 220, 0, 255].repeat(4));
    assets.chrome.controls.checkbox.unchecked = iced_core::image::Handle::from_rgba(2, 2, [220, 0, 0, 255].repeat(4));

    let mut screen = ScenarioEditorScreen::new(assets, Snapshot::read(&mut host));
    assert!(!screen.snapshot().ui_hidden);

    // 1. Visible mode: checkbox is probed at (849, 718, 20x20), renders checked (green), and clicking emits ToggleHideUi.
    let mut renderer = Cpu::new(Font::with_name("Fira Sans"), Pixels(16.0));
    let probed_vis = ee_iced::probe::probe(screen.view::<Cpu>(SIZE), SIZE, &mut renderer);
    let chk_vis = probed_vis.iter().find(|p| p.key == "se_chk_hide_ui").expect("visible mode draws se_chk_hide_ui");
    assert!((chk_vis.bounds.x - 849.0).abs() < 1.0 && (chk_vis.bounds.y - 718.0).abs() < 1.0);
    assert!((chk_vis.bounds.width - 20.0).abs() < 1.0 && (chk_vis.bounds.height - 20.0).abs() < 1.0);

    let px_vis = render_rgba(&screen);
    let idx = (728 * 1024 + 859) * 4;
    assert!(px_vis[idx + 1] > 180 && px_vis[idx] < 50, "visible Hide UI should render checked (green) sprite");

    let mut ui_vis: Simulator<'_, Message, Theme, Cpu> =
        Simulator::with_size(Settings::default(), SIZE, screen.view::<Cpu>(SIZE));
    ui_vis.point_at(chk_vis.bounds.center());
    ui_vis.simulate(ee_iced::events::click_at(chk_vis.bounds.center()));
    let msgs: Vec<Message> = ui_vis.into_messages().filter(|m| !matches!(m, Message::PointerMoved { .. })).collect();
    assert_eq!(msgs, vec![Message::ToggleHideUi]);

    // 2. Dispatching ToggleHideUi emits Action::TriggerControl(CTL_HIDE_UI_CHECKBOX); host updates & refresh_snapshot keeps ui_hidden=true.
    assert_eq!(screen.update(Message::ToggleHideUi), vec![Action::TriggerControl(CTL_HIDE_UI_CHECKBOX)]);
    assert!(screen.snapshot().ui_hidden);
    host.ui_hidden = true;
    screen.refresh_snapshot(Snapshot::read(&mut host));
    assert!(screen.snapshot().ui_hidden, "refresh_snapshot must keep ui_hidden=true once host reflects toggle");

    // 3. Hidden mode: only checkbox is probed at (849, 718, 20x20), renders unchecked (red), and clicking emits ToggleHideUi.
    let probed_hid = ee_iced::probe::probe(screen.view::<Cpu>(SIZE), SIZE, &mut renderer);
    assert_eq!(probed_hid.len(), 1);
    assert_eq!(probed_hid[0].key, "se_chk_hide_ui");
    let px_hid = render_rgba(&screen);
    assert!(px_hid[idx] > 180 && px_hid[idx + 1] < 50, "hidden Hide UI should render unchecked (red) sprite");

    let mut ui_hid: Simulator<'_, Message, Theme, Cpu> =
        Simulator::with_size(Settings::default(), SIZE, screen.view::<Cpu>(SIZE));
    ui_hid.point_at(probed_hid[0].bounds.center());
    ui_hid.simulate(ee_iced::events::click_at(probed_hid[0].bounds.center()));
    assert_eq!(
        ui_hid.into_messages().filter(|m| !matches!(m, Message::PointerMoved { .. })).collect::<Vec<_>>(),
        vec![Message::ToggleHideUi]
    );

    assert_eq!(screen.update(Message::ToggleHideUi), vec![Action::TriggerControl(CTL_HIDE_UI_CHECKBOX)]);
    host.ui_hidden = false;
    screen.refresh_snapshot(Snapshot::read(&mut host));
    assert!(!screen.snapshot().ui_hidden);
}

#[test]
fn both_editor_screens_read_hide_ui_from_the_box_alike() {
    // (visible, checked) -> hidden: a hidden box hides nothing, an unchecked shown box hides the panels
    for (visible, checked, hidden) in
        [(true, true, false), (true, false, true), (false, false, false), (false, true, false)]
    {
        assert_eq!(ui_hidden(visible, checked), hidden, "visible {visible} checked {checked}");
    }
}

// ---- P3-5b: the map tab, the units tab, the elevation slider and the toolbar made live

fn map_screen(random: bool) -> ScenarioEditorScreen {
    let mut host = FakeEditorHost::sample();
    host.active_tab = 0;
    host.controls = map_tab_controls(random);
    if random {
        host.checked.insert(CTL_MAP_RANDOM_RADIO);
    }
    ScenarioEditorScreen::new(synthetic_assets(), Snapshot::read(&mut host))
}

fn click_at(ui: &mut Simulator<'_, Message, Theme, Cpu>, at: Point) {
    ui.point_at(at);
    ui.simulate(ee_iced::events::click_at(at));
}

#[test]
fn the_map_tab_reads_the_shown_controls_only_while_it_shows() {
    let screen = map_screen(false);
    let ids: Vec<u32> = screen.snapshot().map_controls.iter().map(|c| c.id).collect();
    assert!(ids.contains(&CTL_MAP_WIDTH) && ids.contains(&CTL_MAP_BLANK_RADIO));
    assert!(!ids.contains(&CTL_MAP_STYLE), "the random map's style box is hidden on a blank map");
    let mut host = FakeEditorHost::sample();
    host.controls = map_tab_controls(false);
    assert!(Snapshot::read(&mut host).map_controls.is_empty(), "the terrain tab reads none");
}

#[test]
fn map_tab_radios_combos_boxes_and_create_reach_the_toolkit() {
    let mut screen = map_screen(false);
    assert_eq!(
        screen.update(Message::PressControl(CTL_MAP_RANDOM_RADIO)),
        vec![Action::TriggerControl(CTL_MAP_RANDOM_RADIO)]
    );
    assert_eq!(screen.update(Message::PressControl(CTL_MAP_CREATE)), vec![Action::TriggerControl(CTL_MAP_CREATE)]);
    // a combo box opens, picks a line and commits it; a second click closes it; another message closes it
    assert_eq!(screen.update(Message::ToggleCombo(CTL_MAP_WIDTH)), vec![]);
    assert_eq!(screen.open_combo(), Some(CTL_MAP_WIDTH));
    screen.update(Message::ToggleCombo(CTL_MAP_WIDTH));
    assert_eq!(screen.open_combo(), None);
    screen.update(Message::ToggleCombo(CTL_MAP_WIDTH));
    assert_eq!(
        screen.update(Message::SelectComboLine { control: CTL_MAP_WIDTH, line: 3 }),
        vec![Action::CommitComboLine { control: CTL_MAP_WIDTH, line: 3 }]
    );
    assert_eq!(screen.open_combo(), None);
    let width = screen.snapshot().map_controls.iter().find(|c| c.id == CTL_MAP_WIDTH).unwrap();
    assert_eq!((width.text.as_str(), width.selected), ("45", Some(3)));
    assert_eq!(screen.update(Message::SelectComboLine { control: CTL_MAP_WIDTH, line: 6 }), vec![]);
    // a hidden box does not open
    screen.update(Message::ToggleCombo(CTL_MAP_STYLE));
    assert_eq!(screen.open_combo(), None);
    // the number boxes keep six digits; other controls are no boxes
    assert_eq!(map_edit_filter(0x70, "12a3456789"), Some("123456".into()));
    assert_eq!(map_edit_filter(CTL_MAP_WIDTH, "1"), None);
    assert_eq!(screen.update(Message::EditText { control: CTL_MAP_WIDTH, text: "1".into() }), vec![]);
    assert_eq!(
        screen.update(Message::EditText { control: 0x7c, text: "4x2".into() }),
        vec![Action::SetEditText { control: 0x7c, text: "42".into() }]
    );
}

#[test]
fn units_tab_owner_controls_player_box_and_dispatches_list_changes() {
    let mut host = FakeEditorHost::sample();
    host.active_tab = 3;
    let mut screen = ScenarioEditorScreen::new(synthetic_assets(), Snapshot::read(&mut host));
    assert_eq!(
        screen.update(Message::SelectUnit(1)),
        vec![Action::SelectListLine { control: CTL_UNIT_LIST, line: 1 }],
        "the unit to place is the toolkit list's line"
    );
    assert_eq!(
        screen.update(Message::SelectUnitFilter(UnitFilter::World)),
        vec![Action::SelectUnitFilter(UnitFilter::World)]
    );
    screen.update(Message::ToggleCombo(CTL_PLAYER_COMBO));
    assert_eq!(screen.open_combo(), None);
    assert_eq!(screen.update(Message::SelectComboLine { control: CTL_PLAYER_COMBO, line: 1 }), vec![]);
    assert_eq!(
        screen.update(Message::SelectUnitFilter(UnitFilter::Players)),
        vec![Action::SelectUnitFilter(UnitFilter::Players)]
    );
    screen.update(Message::ToggleCombo(CTL_PLAYER_COMBO));
    assert_eq!(screen.open_combo(), Some(CTL_PLAYER_COMBO));
    assert_eq!(
        screen.update(Message::SelectComboLine { control: CTL_PLAYER_COMBO, line: 1 }),
        vec![Action::CommitComboLine { control: CTL_PLAYER_COMBO, line: 1 }]
    );
    assert_eq!(screen.snapshot().active_player, 1);
    assert_eq!(
        screen.update(Message::SelectTerrainColor(1)),
        vec![Action::SelectListLine { control: CTL_TERRAIN_COLOR_LIST, line: 1 }]
    );
    assert_eq!(screen.update(Message::SelectTerrainColor(5)), vec![]);
    assert_eq!(
        screen.update(Message::SliderDrag { control: CTL_ELEV_SLIDER, x: 300, y: 660 }),
        vec![Action::SliderDragTo { control: CTL_ELEV_SLIDER, x: 300, y: 660 }]
    );
}

#[test]
fn the_toolbar_does_the_same_on_every_tab() {
    assert_eq!(toolbar_call(ToolbarAction::Save), ToolbarCall::Event(EE_SCREENS_SE_SAVE_SCENARIO));
    assert_eq!(toolbar_call(ToolbarAction::QuickSave), ToolbarCall::Control(CTL_TOOLBAR_QUICK_SAVE));
    assert_eq!(toolbar_call(ToolbarAction::MenuExit), ToolbarCall::Event(EE_SCREENS_SE_EXIT_SCENARIO));
}

#[test]
fn simulator_clicks_the_map_tab_and_picks_a_size() {
    theme::load_test_fonts();
    let mut screen = map_screen(false);
    let mut ui: Simulator<'_, Message, Theme, Cpu> =
        Simulator::with_size(Settings::default(), SIZE, screen.view::<Cpu>(SIZE));
    click_at(&mut ui, Point::new(60.0, 646.0));
    click_at(&mut ui, Point::new(150.0, 640.0));
    click_at(&mut ui, Point::new(100.0, 709.0));
    let msgs: Vec<Message> = ui.into_messages().filter(|m| !matches!(m, Message::PointerMoved { .. })).collect();
    assert_eq!(
        msgs,
        vec![
            Message::PressControl(CTL_MAP_RANDOM_RADIO),
            Message::ToggleCombo(CTL_MAP_WIDTH),
            Message::PressControl(CTL_MAP_CREATE)
        ]
    );
    screen.update(Message::ToggleCombo(CTL_MAP_WIDTH));
    // the list opens above the box (no room below): six lines of 17 from 2 px in, ending a pixel above it
    let mut renderer = Cpu::new(Font::with_name("Fira Sans"), Pixels(16.0));
    let probed = ee_iced::probe::probe(screen.view::<Cpu>(SIZE), SIZE, &mut renderer);
    let popup = probed.iter().find(|p| p.key == "combo_popup").expect("the drop-down is probed");
    let (top, h) = editor_subscreens::dropdown_rect(631.0, 6, 384.0);
    assert_eq!((popup.bounds.x, popup.bounds.y, popup.bounds.height), (130.0, top, h));
    let mut ui: Simulator<'_, Message, Theme, Cpu> =
        Simulator::with_size(Settings::default(), SIZE, screen.view::<Cpu>(SIZE));
    click_at(&mut ui, Point::new(160.0, top + 2.0 + 2.0 * 17.0 + 8.0));
    let msgs: Vec<Message> = ui.into_messages().filter(|m| !matches!(m, Message::PointerMoved { .. })).collect();
    assert_eq!(msgs, vec![Message::SelectComboLine { control: CTL_MAP_WIDTH, line: 2 }]);
}

#[test]
fn simulator_drags_the_elevation_slider_and_clicks_the_units_tab() {
    theme::load_test_fonts();
    let mut host = FakeEditorHost::sample();
    host.active_tab = 1;
    host.thumbs.insert(CTL_ELEV_SLIDER, [297, 650, 316, 669]);
    let screen = ScenarioEditorScreen::new(synthetic_assets(), Snapshot::read(&mut host));
    let mut ui: Simulator<'_, Message, Theme, Cpu> =
        Simulator::with_size(Settings::default(), SIZE, screen.view::<Cpu>(SIZE));
    ui.point_at(Point::new(306.0, 655.0));
    ui.simulate([iced_core::Event::Mouse(iced_core::mouse::Event::ButtonPressed(iced_core::mouse::Button::Left))]);
    ui.point_at(Point::new(306.0, 690.0));
    ui.simulate([iced_core::Event::Mouse(iced_core::mouse::Event::CursorMoved { position: Point::new(306.0, 690.0) })]);
    ui.simulate([iced_core::Event::Mouse(iced_core::mouse::Event::ButtonReleased(iced_core::mouse::Button::Left))]);
    let msgs: Vec<Message> = ui.into_messages().filter(|m| !matches!(m, Message::PointerMoved { .. })).collect();
    assert_eq!(msgs, vec![Message::SliderDrag { control: CTL_ELEV_SLIDER, x: 306, y: 685 }]);

    let mut host = FakeEditorHost::sample();
    host.active_tab = 3;
    let screen = ScenarioEditorScreen::new(synthetic_assets(), Snapshot::read(&mut host));
    let mut ui: Simulator<'_, Message, Theme, Cpu> =
        Simulator::with_size(Settings::default(), SIZE, screen.view::<Cpu>(SIZE));
    click_at(&mut ui, Point::new(60.0, 61.0));
    click_at(&mut ui, Point::new(60.0, 81.0));
    click_at(&mut ui, Point::new(170.0, 78.0));
    click_at(&mut ui, Point::new(80.0, 12.0));
    let msgs: Vec<Message> = ui.into_messages().filter(|m| !matches!(m, Message::PointerMoved { .. })).collect();
    assert_eq!(
        msgs,
        vec![
            Message::SelectUnitFilter(UnitFilter::Players),
            Message::ToggleCombo(CTL_PLAYER_COMBO),
            Message::SelectUnitFilter(UnitFilter::SORTS[1]),
            Message::SelectUnitPalette(UnitPalette::Naval),
        ]
    );
}

#[test]
fn unit_palette_messages_change_the_active_icon_and_request_a_refresh() {
    let mut screen = map_screen(false);
    for palette in UnitPalette::ALL {
        assert_eq!(screen.update(Message::SelectUnitPalette(palette)), vec![Action::SelectUnitPalette(palette)]);
        assert_eq!(screen.snapshot.unit_type_mode, palette);
    }
}

#[test]
fn golden_snapshots_for_the_live_map_tab() {
    theme::load_test_fonts();
    let mut screen = map_screen(false);
    let mut ui: Simulator<'_, Message, Theme, Cpu> =
        Simulator::with_size(Settings::default(), SIZE, screen.view::<Cpu>(SIZE));
    let blank = check_snapshot(&mut ui, "scenario_editor_map_blank");
    drop(ui);
    screen.update(Message::ToggleCombo(CTL_MAP_WIDTH));
    let mut ui: Simulator<'_, Message, Theme, Cpu> =
        Simulator::with_size(Settings::default(), SIZE, screen.view::<Cpu>(SIZE));
    let open = check_snapshot(&mut ui, "scenario_editor_map_width_list");
    let screen = map_screen(true);
    let mut ui: Simulator<'_, Message, Theme, Cpu> =
        Simulator::with_size(Settings::default(), SIZE, screen.view::<Cpu>(SIZE));
    let random = check_snapshot(&mut ui, "scenario_editor_map_random");
    assert_ne!(blank, open);
    assert_ne!(blank, random);
}

#[test]
fn wide_window_tiles_the_panel_and_keeps_the_controls_places() {
    // 1226 x 768: the panel art repeats its 256-pixel tiles to the right edge; the mini map, the hide-UI box and the
    // tabs' controls stay at their 1024-pixel places
    theme::load_test_fonts();
    let wide = Size::new(1226.0, 768.0);
    let screen = map_screen(false);
    let mm = editor_rect(RECT_MINIMAP, wide);
    assert!((mm.x - (1024.0 - 169.84)).abs() < 1e-3 && (mm.width - 169.84).abs() < 1e-3, "{mm:?}");
    let hide = editor_rect(RECT_HIDE_UI_CHECKBOX, wide);
    assert_eq!((hide.x, hide.y), (849.0, 718.0));
    assert_eq!(screen.hit_rects(wide)[0].width, 1226.0, "the panel reaches the right edge");
    let mut renderer = Cpu::new(Font::with_name("Fira Sans"), Pixels(16.0));
    let probed = ee_iced::probe::probe(screen.view::<Cpu>(wide), wide, &mut renderer);
    let create = probed.iter().find(|p| p.key == "se_btn_create_map").expect("create").bounds;
    assert_eq!((create.x, create.y), (25.0, 699.0));
    let mut ui: Simulator<'_, Message, Theme, Cpu> =
        Simulator::with_size(Settings::default(), wide, screen.view::<Cpu>(wide));
    check_snapshot(&mut ui, "scenario_editor_map_wide");
}

// ---- P3-5c: the rotation button, the lists' scroll bars, the help label

fn units_host() -> FakeEditorHost {
    let mut host = FakeEditorHost::sample();
    host.active_tab = 3;
    host.lists.insert(CTL_UNIT_LIST, (0..60).map(|i| format!("Unit {i}")).collect());
    host
}

#[test]
fn the_rotation_button_steps_the_toolkits_and_draws_its_step() {
    let mut host = units_host();
    host.rotation = 3;
    let mut screen = ScenarioEditorScreen::new(synthetic_assets(), Snapshot::read(&mut host));
    assert_eq!(screen.snapshot().unit_rotation, 3);
    assert_eq!(screen.update(Message::Rotate { back: false }), vec![Action::RotateStep(1)]);
    assert_eq!(screen.snapshot().unit_rotation, 4);
    assert_eq!(screen.update(Message::Rotate { back: true }), vec![Action::RotateStep(-1)]);
    screen.update(Message::Rotate { back: true });
    screen.update(Message::Rotate { back: true });
    screen.update(Message::Rotate { back: true });
    screen.update(Message::Rotate { back: true });
    assert_eq!(screen.snapshot().unit_rotation, 7, "back from 0 wraps to 7");
}

#[test]
fn selected_unit_shows_name_and_stats_and_clears_on_deselection() {
    use crate::screens::editor_unit::status::Stat;
    theme::load_test_fonts();
    let mut snapshot = Snapshot::read(&mut units_host());
    let status = std::sync::Arc::make_mut(&mut snapshot.unit_status);
    status.shown = true;
    status.name = "Citizen".into();
    status.rows[5] = Some(Stat { icon: Some(42), value: "7+1".into() });
    let mut screen = ScenarioEditorScreen::new(synthetic_assets(), snapshot);
    let mut renderer = Cpu::new(Font::with_name("Fira Sans"), Pixels(16.0));
    let probed = ee_iced::probe::probe(screen.view::<Cpu>(SIZE), SIZE, &mut renderer);
    assert!(probed.iter().any(|item| item.key == "se_unit_name" && item.label == "Citizen"));
    let stat = probed.iter().find(|item| item.key == "se_unit_stat").unwrap();
    assert_eq!(stat.label, "7+1");
    assert_eq!(stat.bounds.position(), Point::new(175.0, 654.0));
    screen.snapshot.unit_status = Default::default();
    let probed = ee_iced::probe::probe(screen.view::<Cpu>(SIZE), SIZE, &mut renderer);
    assert!(!probed.iter().any(|item| matches!(item.key, "se_unit_name" | "se_unit_stat")));
}

#[test]
fn cargo_list_click_and_remove_use_the_selected_passenger() {
    theme::load_test_fonts();
    let mut snapshot = Snapshot::read(&mut units_host());
    snapshot.cargo.shown = true;
    snapshot.cargo.refill(vec![(4, b"Rider".to_vec()), (9, b"Archer".to_vec())]);
    snapshot.cargo_title = "Cargo".into();
    snapshot.cargo_remove = "Remove".into();
    let mut screen = ScenarioEditorScreen::new(synthetic_assets(), snapshot);
    let mut ui: Simulator<'_, Message, Theme, Cpu> =
        Simulator::with_size(Settings::default(), SIZE, screen.view::<Cpu>(SIZE));
    click_at(&mut ui, Point::new(281.0, 661.0));
    click_at(&mut ui, Point::new(520.0, 717.0));
    let msgs: Vec<_> = ui.into_messages().filter(|m| !matches!(m, Message::PointerMoved { .. })).collect();
    assert_eq!(msgs, [Message::SelectCargo(1), Message::RemoveCargo]);
    assert_eq!(screen.update(Message::SelectCargo(1)), [Action::SelectListLine { control: CTL_CARGO_LIST, line: 1 }]);
    assert_eq!(screen.snapshot.cargo.selected_id(), Some(4));
    assert_eq!(screen.update(Message::RemoveCargo), [Action::RemoveCargo]);
    screen.snapshot.cargo.refill(Vec::new());
    assert!(screen.update(Message::RemoveCargo).is_empty());
}

#[test]
fn simulator_rotates_with_either_button_and_scrolls_the_unit_list() {
    theme::load_test_fonts();
    let mut host = units_host();
    host.scrolls
        .insert(CTL_UNIT_LIST, ListScroll { top: 10, shown: 39, thumb: Some([192, 160, 211, 179]), track_top: None });
    let screen = ScenarioEditorScreen::new(synthetic_assets(), Snapshot::read(&mut host));
    let mut ui: Simulator<'_, Message, Theme, Cpu> =
        Simulator::with_size(Settings::default(), SIZE, screen.view::<Cpu>(SIZE));
    // the rotation button (500, 633, 50 x 50): a left and a right click
    ui.point_at(Point::new(525.0, 658.0));
    ui.simulate([
        iced_core::Event::Mouse(iced_core::mouse::Event::ButtonPressed(iced_core::mouse::Button::Left)),
        iced_core::Event::Mouse(iced_core::mouse::Event::ButtonReleased(iced_core::mouse::Button::Left)),
        iced_core::Event::Mouse(iced_core::mouse::Event::ButtonPressed(iced_core::mouse::Button::Right)),
        iced_core::Event::Mouse(iced_core::mouse::Event::ButtonReleased(iced_core::mouse::Button::Right)),
    ]);
    // the unit list's bar (x 191.. at 1024 x 768): its down arrow, the first shown line (line 10), the wheel
    click_at(&mut ui, Point::new(200.0, 595.0));
    click_at(&mut ui, Point::new(60.0, 133.0));
    ui.point_at(Point::new(100.0, 300.0));
    ui.simulate([iced_core::Event::Mouse(iced_core::mouse::Event::WheelScrolled {
        delta: iced_core::mouse::ScrollDelta::Lines { x: 0.0, y: -1.0 },
    })]);
    let msgs: Vec<Message> = ui.into_messages().filter(|m| !matches!(m, Message::PointerMoved { .. })).collect();
    assert_eq!(
        msgs,
        vec![
            Message::Rotate { back: false },
            Message::Rotate { back: true },
            Message::ListScroll(ListScrollCall::Step { control: CTL_UNIT_LIST, by: 1 }),
            Message::SelectUnit(10),
            Message::ListScroll(ListScrollCall::Wheel { control: CTL_UNIT_LIST, by: 1 }),
        ]
    );
}

#[test]
fn the_list_scroll_reaches_the_toolkit_and_hidden_bars_draw_nothing() {
    let mut host = units_host();
    host.active_tab = 2;
    host.scrolls.insert(CTL_TERRAIN_TYPE_LIST, ListScroll { top: 1, shown: 5, thumb: None, track_top: None });
    let mut screen = ScenarioEditorScreen::new(synthetic_assets(), Snapshot::read(&mut host));
    assert_eq!(screen.snapshot().list_scroll[&CTL_TERRAIN_TYPE_LIST].top, 1);
    let call = ListScrollCall::Drag { control: CTL_TERRAIN_COLOR_LIST, x: 560, y: 650 };
    assert_eq!(screen.update(Message::ListScroll(call.clone())), vec![Action::ListScroll(call)]);
}

#[test]
fn the_help_label_draws_over_the_editor() {
    theme::load_test_fonts();
    let mut host = units_host();
    host.rotation = 5;
    host.help = HelpPopup::new([520, 665, 700, 680], "Rotate the selected units");
    host.scrolls
        .insert(CTL_UNIT_LIST, ListScroll { top: 10, shown: 39, thumb: Some([192, 160, 211, 179]), track_top: None });
    let screen = ScenarioEditorScreen::new(synthetic_assets(), Snapshot::read(&mut host));
    assert!(screen.snapshot().help_popup.is_some());
    let mut ui: Simulator<'_, Message, Theme, Cpu> =
        Simulator::with_size(Settings::default(), SIZE, screen.view::<Cpu>(SIZE));
    check_snapshot(&mut ui, "scenario_editor_units_rotated_scrolled_help");
}

#[test]
fn the_pointer_is_the_toolkit_forms_mouse_location() {
    theme::load_test_fonts();
    let mut screen = ScenarioEditorScreen::new(synthetic_assets(), Snapshot::read(&mut units_host()));
    let mut ui: Simulator<'_, Message, Theme, Cpu> =
        Simulator::with_size(Settings::default(), SIZE, screen.view::<Cpu>(SIZE));
    let at = Point::new(300.5, 640.9);
    ui.point_at(at);
    ui.simulate([iced_core::Event::Mouse(iced_core::mouse::Event::CursorMoved { position: at })]);
    let msgs: Vec<Message> = ui.into_messages().collect();
    assert_eq!(msgs, vec![Message::PointerMoved { x: 300, y: 640 }]);
    assert_eq!(screen.update(Message::PointerMoved { x: 300, y: 640 }), vec![Action::PointerAt { x: 300, y: 640 }]);
    // the pointer's move leaves an open drop-down open
    screen.update(Message::ToggleCombo(CTL_PLAYER_COMBO));
    screen.update(Message::PointerMoved { x: 1, y: 1 });
    assert_eq!(screen.open_combo(), Some(CTL_PLAYER_COMBO));
}

#[test]
fn minimap_drag_and_order_follow_the_inset_on_wide_windows() {
    use iced_core::{mouse, Event};
    theme::load_test_fonts();
    let mut screen = ScenarioEditorScreen::new(synthetic_assets(), Snapshot::read(&mut units_host()));
    let size = Size::new(1600.0, 768.0);
    let mut ui: Simulator<'_, Message, Theme, Cpu> =
        Simulator::with_size(Settings::default(), size, screen.view::<Cpu>(size));
    let rect = editor_rect(RECT_MINIMAP, size);
    let p = rect.center();
    let drag = Point::new(p.x + 40.0, p.y);
    ui.point_at(p);
    ui.simulate([
        Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)),
        Event::Mouse(mouse::Event::CursorMoved { position: drag }),
        Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)),
        Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Right)),
    ]);
    let messages: Vec<_> = ui.into_messages().collect();
    let events: Vec<_> = messages
        .into_iter()
        .flat_map(|msg| screen.update(msg))
        .filter_map(|a| match a {
            Action::Minimap(input) => Some(input),
            _ => None,
        })
        .collect();
    assert_eq!(events.len(), 3, "{events:?}");
    assert!((events[0].event.u - 0.5).abs() < 0.01);
    assert!((events[0].size_fraction.0 * size.width - MINIMAP_SIZE).abs() < 0.01);
    assert!(events[1].event.drag);
    assert!(((events[1].event.u - events[0].event.u) * MINIMAP_SIZE - 40.0).abs() < 0.5);
    assert_eq!(events[2].event.button, ee_iced::MinimapButton::Right);
}
