//! The Scenario Editor main shell (`EEUIFScenarioEditor`, `editor_form.rs` / `scenario_editor.rs`) in iced:
//!
//! - Top tab bar (`Map`, `Terrain`, `Elevation`, `Players`, `Units`, `Triggers`, `Areas`, `Instructions`, `Groups`,
//!   `Tech`) and toolbar (`Undo`, `Redo`, `Load`, `Save`, `Test`, `Menu`, `Hide UI`).
//! - Docked left tool sidebar powered by [`ee_iced`] editor widgets ([`PaletteList`], [`PropertyGrid`], [`TreeView`])
//!   for Terrain painting, Elevation sculpting, Unit/Object placement, Triggers/Areas hierarchy, and Map/Player/Instruction
//!   properties.
//! - Bottom status/help strip and bottom-right minimap frame.
//! - **Transparent 3D center-viewport pass-through**: [`ScenarioEditorScreen::hit_rects`] reports only the logical
//!   rectangles occupied by visible editor chrome so `iced_ui::offer()` forwards all center-viewport mouse clicks, drags,
//!   and wheel events straight through to the 3D terrain/object canvas.
//!
//! All state reads go through [`ScenarioEditorHost`] and all actions dispatch through `screens::scenario_editor_ffi` or
//! safe toolkit control triggers — never `with_world_mut`, pure safe Rust.

use ee_iced::{
    toggle_tree_node, EditorWidgetSkin, Element, FlatButton, FlatButtonSkin, PaletteItem, PaletteList, PanelSkin,
    PropertyChange, PropertyGrid, PropertyRow, PropertyValue, SkinnedPanel, TreeNode, TreeView, UiRenderer,
};
use iced_core::{alignment, Background, Border, Color, Length, Point, Rectangle, Size};
use iced_widget::{button, column, container, row, text, Space, Stack};

use super::hud::is_point_in_rects;
use super::theme::{self, DESIGN};
use crate::screens::editor_form::EDITOR_TABS;
use crate::screens::scenario_editor::{
    EE_SCREENS_SE_ALPHA_SORT, EE_SCREENS_SE_CENTER_CAMERA_ON_AREA, EE_SCREENS_SE_DELETE_ENTRY,
    EE_SCREENS_SE_DUPLICATE_ENTRY, EE_SCREENS_SE_ELEVATION_TOOL, EE_SCREENS_SE_EXIT_SCENARIO,
    EE_SCREENS_SE_HOME_ROTATION, EE_SCREENS_SE_LOAD_SCENARIO, EE_SCREENS_SE_NEW_ENTRY, EE_SCREENS_SE_NEW_PLAYER,
    EE_SCREENS_SE_OPEN_CIV_BUILDER, EE_SCREENS_SE_SAVE_SCENARIO, EE_SCREENS_SE_SHOW_TAB, EE_SCREENS_SE_TEST_SCENARIO,
};

/// The scenario editor's form id (`ui_make.rs`: `EEUIFScenarioEditor` is constructed with `u32::MAX`).
pub const FORM_SCENARIO_EDITOR: u32 = u32::MAX;

// Toolkit control IDs on `EEUIFScenarioEditor` (`editor_form.rs`, `editor_brush.rs`, `editor_elevation.rs`,
// `editor_terrain.rs`).
pub const CTL_TAB_BASE: u32 = 220;
pub const CTL_BRUSH_BASE: u32 = 2;
pub const CTL_ELEV_HILLS: u32 = 0x96;
pub const CTL_ELEV_CLIFFS: u32 = 0x97;
pub const CTL_ELEV_CLIFF_PATHS: u32 = 0xa0;
pub const CTL_TERRAIN_PAINT: u32 = 0xc8;
pub const CTL_TERRAIN_BULLDOZER: u32 = 0xca;
pub const CTL_TERRAIN_TYPE_LIST: u32 = 0xcc;
pub const CTL_TERRAIN_COLOR_LIST: u32 = 0xcf;
pub const CTL_TOOLBAR_LOAD: u32 = 10;
pub const CTL_TOOLBAR_SAVE: u32 = 11;
pub const CTL_TOOLBAR_QUICK_LOAD: u32 = 12;
pub const CTL_TOOLBAR_QUICK_SAVE: u32 = 13;
pub const CTL_TOOLBAR_TEST: u32 = 14;
pub const CTL_TOOLBAR_EXIT: u32 = 15;
pub const CTL_CIV_BUILDER: u32 = 17;
pub const CTL_LOAD_TEXT: u32 = 9;
pub const CTL_HELP_LABEL: u32 = 0x10;
pub const CTL_PLAYER_COMBO: u32 = 0x149;

// Fractional layout rectangles (1024 x 768 design, leaving the center 3D viewport completely transparent).
pub const RECT_TOP_BAR: [f32; 4] = [0.0, 0.0, 1.0, 0.044];
pub const RECT_SIDEBAR: [f32; 4] = [0.0, 0.044, 0.275, 0.950];
pub const RECT_BOTTOM_BAR: [f32; 4] = [0.0, 0.950, 1.0, 1.0];
pub const RECT_MINIMAP: [f32; 4] = [0.834, 0.779, 1.0, 0.950];
pub const RECT_SHOW_UI_BTN: [f32; 4] = [0.90, 0.0, 1.0, 0.044];

/// Brush size presets (`editor_brush.rs`, ids 2..=6).
pub const BRUSH_SIZES: [&str; 5] = ["Tiny", "Small", "Medium", "Large", "Huge"];

/// Elevation sculpting tools (`editor_elevation.rs`, ids 0x96, 0x97, 0xa0).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ElevationTool {
    Hills,
    Cliffs,
    CliffPaths,
}

impl ElevationTool {
    pub const ALL: [ElevationTool; 3] = [ElevationTool::Hills, ElevationTool::Cliffs, ElevationTool::CliffPaths];

    pub const fn label(self) -> &'static str {
        match self {
            ElevationTool::Hills => "Hills",
            ElevationTool::Cliffs => "Cliffs",
            ElevationTool::CliffPaths => "Cliff Paths",
        }
    }

    pub const fn control_id(self) -> u32 {
        match self {
            ElevationTool::Hills => CTL_ELEV_HILLS,
            ElevationTool::Cliffs => CTL_ELEV_CLIFFS,
            ElevationTool::CliffPaths => CTL_ELEV_CLIFF_PATHS,
        }
    }

    pub const fn probe_key(self) -> &'static str {
        match self {
            ElevationTool::Hills => "se_elev_hills",
            ElevationTool::Cliffs => "se_elev_cliffs",
            ElevationTool::CliffPaths => "se_elev_cliff_paths",
        }
    }
}

/// Terrain paint modes (`editor_terrain.rs`, ids 0xc8, 0xca).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TerrainPaintMode {
    Terrain,
    Bulldozer,
}

impl TerrainPaintMode {
    pub const fn control_id(self) -> u32 {
        match self {
            TerrainPaintMode::Terrain => CTL_TERRAIN_PAINT,
            TerrainPaintMode::Bulldozer => CTL_TERRAIN_BULLDOZER,
        }
    }
}

/// Top-level tabs exposed by the Scenario Editor main shell.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EditorTab {
    Map,
    Terrain,
    Elevation,
    Players,
    Units,
    Triggers,
    Areas,
    Instructions,
    Groups,
    Tech,
}

impl EditorTab {
    /// All tabs shown in the Scenario Editor top bar, in display order.
    pub const ALL: [EditorTab; 10] = [
        EditorTab::Map,
        EditorTab::Terrain,
        EditorTab::Elevation,
        EditorTab::Players,
        EditorTab::Units,
        EditorTab::Triggers,
        EditorTab::Areas,
        EditorTab::Instructions,
        EditorTab::Groups,
        EditorTab::Tech,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            EditorTab::Map => "Map",
            EditorTab::Terrain => "Terrain",
            EditorTab::Elevation => "Elevation",
            EditorTab::Players => "Players",
            EditorTab::Units => "Units",
            EditorTab::Triggers => "Triggers",
            EditorTab::Areas => "Areas",
            EditorTab::Instructions => "Instr",
            EditorTab::Groups => "Groups",
            EditorTab::Tech => "Tech",
        }
    }

    pub const fn probe_key(self) -> &'static str {
        match self {
            EditorTab::Map => "se_tab_map",
            EditorTab::Terrain => "se_tab_terrain",
            EditorTab::Elevation => "se_tab_elevation",
            EditorTab::Players => "se_tab_players",
            EditorTab::Units => "se_tab_units",
            EditorTab::Triggers => "se_tab_triggers",
            EditorTab::Areas => "se_tab_areas",
            EditorTab::Instructions => "se_tab_instructions",
            EditorTab::Groups => "se_tab_groups",
            EditorTab::Tech => "se_tab_tech",
        }
    }

    /// Underlying `EDITOR_TABS` index (0..=6) in `screens::editor_form::EDITOR_TABS`, or `None` for Tech (Civ Builder).
    pub const fn form_tab_index(self) -> Option<usize> {
        match self {
            EditorTab::Map => Some(0),
            EditorTab::Elevation => Some(1),
            EditorTab::Terrain => Some(2),
            EditorTab::Units | EditorTab::Groups => Some(3),
            EditorTab::Triggers | EditorTab::Areas => Some(4),
            EditorTab::Players => Some(5),
            EditorTab::Instructions => Some(6),
            EditorTab::Tech => None,
        }
    }

    /// Maps an `EDITOR_TABS` index (0..=6) back to the primary [`EditorTab`].
    pub const fn from_form_tab_index(idx: usize) -> Self {
        match idx {
            0 => EditorTab::Map,
            1 => EditorTab::Elevation,
            2 => EditorTab::Terrain,
            3 => EditorTab::Units,
            4 => EditorTab::Triggers,
            5 => EditorTab::Players,
            6 => EditorTab::Instructions,
            _ => EditorTab::Map,
        }
    }

    /// Whether this tab uses the shared brush size selector (`editor_form.rs`: Elevation & Terrain).
    pub const fn has_brush(self) -> bool {
        matches!(self, EditorTab::Terrain | EditorTab::Elevation)
    }

    /// Help string id from `screens::editor_form::EDITOR_TABS` (when backed by a form tab).
    pub const fn help_string_id(self) -> u32 {
        match self.form_tab_index() {
            Some(i) if i < EDITOR_TABS.len() => EDITOR_TABS[i].help,
            _ => crate::screens::editor_form::EE_SCREENS_SEFM_IDS_CIVILIZATION_BUILDER_TOOL,
        }
    }
}

/// Toolbar buttons in the Scenario Editor top-right strip.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToolbarAction {
    HomeCamera,
    QuickLoad,
    QuickSave,
    Load,
    Save,
    Test,
    MenuExit,
}

impl ToolbarAction {
    pub const fn label(self) -> &'static str {
        match self {
            ToolbarAction::HomeCamera => "Cam",
            ToolbarAction::QuickLoad => "QLoad",
            ToolbarAction::QuickSave => "QSave",
            ToolbarAction::Load => "Load",
            ToolbarAction::Save => "Save",
            ToolbarAction::Test => "Test",
            ToolbarAction::MenuExit => "Menu",
        }
    }

    pub const fn probe_key(self) -> &'static str {
        match self {
            ToolbarAction::HomeCamera => "se_btn_home_cam",
            ToolbarAction::QuickLoad => "se_btn_quick_load",
            ToolbarAction::QuickSave => "se_btn_quick_save",
            ToolbarAction::Load => "se_btn_load",
            ToolbarAction::Save => "se_btn_save",
            ToolbarAction::Test => "se_btn_test",
            ToolbarAction::MenuExit => "se_btn_exit",
        }
    }
}

/// Read-only host interface for populating a Scenario Editor [`Snapshot`] without touching `with_world_mut`.
pub trait ScenarioEditorHost {
    fn string(&mut self, id: u32) -> String;
    fn label_text(&mut self, control: u32) -> String;
    fn list_lines(&mut self, control: u32) -> Vec<String>;
    fn active_tab_index(&mut self) -> usize;
    fn ui_hidden(&mut self) -> bool;
}

/// Immutable snapshot of the Scenario Editor state sent from the UI thread to the graphics thread.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Snapshot {
    pub active_tab: EditorTab,
    pub ui_hidden: bool,
    pub active_player: usize,
    pub players: Vec<String>,
    pub brush_size: usize,
    pub terrain_mode: TerrainPaintMode,
    pub terrain_palette: Vec<PaletteItem>,
    pub selected_terrain: Option<u32>,
    pub elevation_tool: ElevationTool,
    pub elevation_props: Vec<PropertyRow>,
    pub unit_palette: Vec<PaletteItem>,
    pub selected_unit: Option<u32>,
    pub unit_props: Vec<PropertyRow>,
    pub trigger_tree: Vec<TreeNode>,
    pub selected_tree_node: Option<u32>,
    pub trigger_props: Vec<PropertyRow>,
    pub map_props: Vec<PropertyRow>,
    pub player_props: Vec<PropertyRow>,
    pub instruction_props: Vec<PropertyRow>,
    pub status_text: String,
    pub help_text: String,
}

impl Snapshot {
    /// Reads the current Scenario Editor state from `host`, filling defaults where the live form has not yet populated
    /// its sub-tab lists.
    pub fn read(host: &mut impl ScenarioEditorHost) -> Self {
        let active_tab = EditorTab::from_form_tab_index(host.active_tab_index());
        let ui_hidden = host.ui_hidden();
        let status_text = host.label_text(CTL_LOAD_TEXT);
        let help_text = {
            let live = host.label_text(CTL_HELP_LABEL);
            if live.is_empty() {
                host.string(active_tab.help_string_id())
            } else {
                live
            }
        };

        let raw_terrains = host.list_lines(CTL_TERRAIN_TYPE_LIST);
        let terrain_palette = if raw_terrains.is_empty() {
            default_terrain_palette()
        } else {
            raw_terrains
                .into_iter()
                .enumerate()
                .map(|(i, name)| PaletteItem::new(i as u32, categorize_terrain(&name), name))
                .collect()
        };
        let selected_terrain = terrain_palette.first().map(|p| p.id);

        Self {
            active_tab,
            ui_hidden,
            active_player: 0,
            players: (1..=8).map(|n| format!("Player {n}")).collect(),
            brush_size: 0,
            terrain_mode: TerrainPaintMode::Terrain,
            terrain_palette,
            selected_terrain,
            elevation_tool: ElevationTool::Hills,
            elevation_props: default_elevation_props(),
            unit_palette: default_unit_palette(),
            selected_unit: Some(0),
            unit_props: default_unit_props(),
            trigger_tree: default_trigger_tree(),
            selected_tree_node: Some(1),
            trigger_props: default_trigger_props(),
            map_props: default_map_props(),
            player_props: default_player_props(),
            instruction_props: default_instruction_props(),
            status_text: if status_text.is_empty() { "Ready".into() } else { status_text },
            help_text,
        }
    }
}

fn categorize_terrain(name: &str) -> &'static str {
    let lower = name.to_ascii_lowercase();
    if lower.contains("water") || lower.contains("ocean") || lower.contains("sea") || lower.contains("shallows") {
        "Water"
    } else if lower.contains("forest") || lower.contains("wood") || lower.contains("tree") || lower.contains("jungle") {
        "Forest"
    } else if lower.contains("rock") || lower.contains("cliff") || lower.contains("mountain") {
        "Rock"
    } else {
        "Ground"
    }
}

fn default_terrain_palette() -> Vec<PaletteItem> {
    vec![
        PaletteItem::new(0, "Ground", "Grass").with_subtitle("Temperate"),
        PaletteItem::new(1, "Ground", "Dirt Road"),
        PaletteItem::new(2, "Ground", "Desert Sand"),
        PaletteItem::new(3, "Water", "Shallow Water"),
        PaletteItem::new(4, "Water", "Deep Ocean"),
        PaletteItem::new(5, "Forest", "Oak Forest").with_subtitle("Ambients"),
        PaletteItem::new(6, "Rock", "Granite Cliff"),
    ]
}

fn default_unit_palette() -> Vec<PaletteItem> {
    vec![
        PaletteItem::new(0, "Infantry", "Citizen").with_subtitle("Worker"),
        PaletteItem::new(1, "Infantry", "Clubman"),
        PaletteItem::new(2, "Infantry", "Swordsman"),
        PaletteItem::new(3, "Cavalry", "Horseman"),
        PaletteItem::new(4, "Siege", "Catapult"),
        PaletteItem::new(5, "Building", "Town Center"),
        PaletteItem::new(6, "Building", "Barracks"),
        PaletteItem::new(7, "Nature", "Gold Mine"),
    ]
}

fn default_elevation_props() -> Vec<PropertyRow> {
    vec![
        PropertyRow {
            id: 1,
            label: "Elevation".into(),
            value: PropertyValue::Number { value: 40, min: 0, max: 64, step: 4 },
        },
        PropertyRow {
            id: 2,
            label: "Strength".into(),
            value: PropertyValue::Number { value: 10, min: 0, max: 16, step: 1 },
        },
        PropertyRow { id: 3, label: "Smooth Edges".into(), value: PropertyValue::Toggle(true) },
    ]
}

fn default_unit_props() -> Vec<PropertyRow> {
    vec![
        PropertyRow {
            id: 1,
            label: "Facing".into(),
            value: PropertyValue::Number { value: 0, min: 0, max: 315, step: 45 },
        },
        PropertyRow {
            id: 2,
            label: "Group".into(),
            value: PropertyValue::Cycle {
                options: vec!["None".into(), "Group 1".into(), "Group 2".into(), "Group 3".into()],
                selected: 0,
            },
        },
        PropertyRow { id: 3, label: "Snap Grid".into(), value: PropertyValue::Toggle(false) },
    ]
}

fn default_trigger_tree() -> Vec<TreeNode> {
    vec![
        TreeNode::branch(
            1,
            "Triggers",
            true,
            vec![
                TreeNode::branch(
                    10,
                    "Victory Condition",
                    true,
                    vec![TreeNode::leaf(101, "Cond: Destroy Enemy TC"), TreeNode::leaf(102, "Effect: Declare Victory")],
                ),
                TreeNode::leaf(11, "Reinforcements"),
            ],
        ),
        TreeNode::branch(
            2,
            "Areas",
            true,
            vec![TreeNode::leaf(201, "Start Camp"), TreeNode::leaf(202, "River Crossing")],
        ),
        TreeNode::branch(3, "Objects", false, vec![TreeNode::leaf(301, "Hero Unit")]),
    ]
}

fn default_trigger_props() -> Vec<PropertyRow> {
    vec![
        PropertyRow { id: 1, label: "Name".into(), value: PropertyValue::Text("Victory Condition".into()) },
        PropertyRow { id: 2, label: "Active".into(), value: PropertyValue::Toggle(true) },
        PropertyRow { id: 3, label: "Loop".into(), value: PropertyValue::Toggle(false) },
        PropertyRow {
            id: 4,
            label: "Operator".into(),
            value: PropertyValue::Cycle { options: vec!["AND".into(), "OR".into()], selected: 0 },
        },
    ]
}

fn default_map_props() -> Vec<PropertyRow> {
    vec![
        PropertyRow { id: 1, label: "Map Name".into(), value: PropertyValue::Text("Untitled Scenario".into()) },
        PropertyRow {
            id: 2,
            label: "Climate".into(),
            value: PropertyValue::Cycle {
                options: vec!["Temperate".into(), "Desert".into(), "Arctic".into(), "Mediterranean".into()],
                selected: 0,
            },
        },
        PropertyRow { id: 3, label: "Reveal Map".into(), value: PropertyValue::Toggle(true) },
        PropertyRow {
            id: 4,
            label: "Grid Size".into(),
            value: PropertyValue::Number { value: 100, min: 40, max: 400, step: 20 },
        },
    ]
}

fn default_player_props() -> Vec<PropertyRow> {
    vec![
        PropertyRow { id: 1, label: "Player Name".into(), value: PropertyValue::Text("Player 1".into()) },
        PropertyRow {
            id: 2,
            label: "Start Epoch".into(),
            value: PropertyValue::Number { value: 1, min: 1, max: 14, step: 1 },
        },
        PropertyRow { id: 3, label: "Human".into(), value: PropertyValue::Toggle(true) },
        PropertyRow {
            id: 4,
            label: "Starting Food".into(),
            value: PropertyValue::Number { value: 500, min: 0, max: 10000, step: 100 },
        },
    ]
}

fn default_instruction_props() -> Vec<PropertyRow> {
    vec![
        PropertyRow { id: 1, label: "Title".into(), value: PropertyValue::Text("Scenario Briefing".into()) },
        PropertyRow { id: 2, label: "Objective".into(), value: PropertyValue::Text("Defeat all enemies".into()) },
        PropertyRow { id: 3, label: "Show Intro".into(), value: PropertyValue::Toggle(true) },
    ]
}

/// GPU/CPU visual assets for [`ScenarioEditorScreen`].
#[derive(Clone, Debug)]
pub struct Assets {
    pub panel: PanelSkin,
}

impl Assets {
    /// Loads the shared silver panel skin from `Data/Textures/EEGenericBack.png`.
    pub fn load() -> Result<Self, String> {
        Ok(Self { panel: theme::load_panel_skin()? })
    }
}

/// Actions dispatched from [`ScenarioEditorScreen::update`] to the UI thread (pure safe Rust, never `with_world_mut`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    /// Dispatch a scenario editor screen event through `screens::scenario_editor_ffi::dispatch`.
    ScenarioEvent(u32),
    /// Trigger a toolkit control's `ButtonUp` on the live `EEUIFScenarioEditor` form.
    TriggerControl(u32),
    /// Select a line in a toolkit list control on the live `EEUIFScenarioEditor` form.
    SelectListLine { control: u32, line: u32 },
    /// Select the active editing player (fires `EE_SCREENS_SE_NEW_PLAYER`).
    SelectPlayer(usize),
}

/// Messages produced by the Scenario Editor widgets.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Message {
    SelectTab(EditorTab),
    Toolbar(ToolbarAction),
    ToggleHideUi,
    CyclePlayer(isize),
    SelectBrushSize(usize),
    SelectTerrainMode(TerrainPaintMode),
    SelectTerrain(u32),
    TerrainCategory(Option<String>),
    TerrainFilter(String),
    SelectElevationTool(ElevationTool),
    SelectUnit(u32),
    UnitCategory(Option<String>),
    UnitFilter(String),
    TreeSelect(u32),
    TreeToggle(u32),
    TriggerAction(u32),
    PropertyChanged(PropertyChange),
    HoverHelp(Option<String>),
}

/// Places `content` at `rect` using [`theme::place`].
fn place_rect<'a, M: 'a, R: UiRenderer + 'a>(
    rect: Rectangle,
    content: impl Into<Element<'a, M, R>>,
) -> Element<'a, M, R> {
    theme::place(content, rect.x, rect.y, Length::Fixed(rect.width), Length::Fixed(rect.height))
}

/// Converts a fractional `[left, top, right, bottom]` rectangle into logical pixels at `size`.
pub fn scale_rect(r: [f32; 4], size: Size) -> Rectangle {
    Rectangle {
        x: r[0] * size.width,
        y: r[1] * size.height,
        width: (r[2] - r[0]).max(0.0) * size.width,
        height: (r[3] - r[1]).max(0.0) * size.height,
    }
}

/// Returns `true` if `point` lies inside any Scenario Editor UI chrome rectangle (and NOT in the transparent 3D
/// center viewport).
pub fn is_point_over_editor_ui(point: Point, rects: &[Rectangle]) -> bool {
    is_point_in_rects(point, rects)
}

/// The iced Scenario Editor main shell screen.
pub struct ScenarioEditorScreen {
    assets: Assets,
    snapshot: Snapshot,
    terrain_category: Option<String>,
    terrain_filter: String,
    unit_category: Option<String>,
    unit_filter: String,
    hovered_help: Option<String>,
}

impl ScenarioEditorScreen {
    pub fn new(assets: Assets, snapshot: Snapshot) -> Self {
        Self {
            assets,
            snapshot,
            terrain_category: None,
            terrain_filter: String::new(),
            unit_category: None,
            unit_filter: String::new(),
            hovered_help: None,
        }
    }

    pub fn snapshot(&self) -> &Snapshot {
        &self.snapshot
    }

    pub fn set_snapshot(&mut self, snapshot: Snapshot) {
        self.snapshot = snapshot;
    }

    /// Refreshes live status/tab/visibility fields from the UI thread without clobbering local filter/tree edits.
    pub fn refresh_snapshot(&mut self, snapshot: Snapshot) {
        self.snapshot.status_text = snapshot.status_text;
        if !snapshot.help_text.is_empty() {
            self.snapshot.help_text = snapshot.help_text;
        }
        self.snapshot.ui_hidden = snapshot.ui_hidden;
    }

    /// Logical rectangles occupied by visible Scenario Editor panels, used by `iced_ui::offer` so the center 3D
    /// terrain canvas passes mouse clicks, drags, and wheel scrolls straight through to the editor world.
    pub fn hit_rects(&self, size: Size) -> Vec<Rectangle> {
        if self.snapshot.ui_hidden {
            vec![scale_rect(RECT_SHOW_UI_BTN, size)]
        } else {
            vec![
                scale_rect(RECT_TOP_BAR, size),
                scale_rect(RECT_SIDEBAR, size),
                scale_rect(RECT_BOTTOM_BAR, size),
                scale_rect(RECT_MINIMAP, size),
            ]
        }
    }

    /// Processes a [`Message`], updates local state, and returns any [`Action`]s for the UI thread.
    pub fn update(&mut self, message: Message) -> Vec<Action> {
        match message {
            Message::SelectTab(tab) => {
                if tab == EditorTab::Tech {
                    return vec![Action::ScenarioEvent(EE_SCREENS_SE_OPEN_CIV_BUILDER)];
                }
                self.snapshot.active_tab = tab;
                let mut actions = Vec::new();
                if let Some(idx) = tab.form_tab_index() {
                    actions.push(Action::TriggerControl(CTL_TAB_BASE + idx as u32));
                }
                if tab == EditorTab::Areas {
                    actions.push(Action::ScenarioEvent(EE_SCREENS_SE_SHOW_TAB));
                }
                actions
            }
            Message::Toolbar(act) => match act {
                ToolbarAction::HomeCamera => vec![Action::ScenarioEvent(EE_SCREENS_SE_HOME_ROTATION)],
                ToolbarAction::QuickLoad => vec![Action::TriggerControl(CTL_TOOLBAR_QUICK_LOAD)],
                ToolbarAction::QuickSave => vec![Action::TriggerControl(CTL_TOOLBAR_QUICK_SAVE)],
                ToolbarAction::Load => vec![Action::ScenarioEvent(EE_SCREENS_SE_LOAD_SCENARIO)],
                ToolbarAction::Save => vec![Action::ScenarioEvent(EE_SCREENS_SE_SAVE_SCENARIO)],
                ToolbarAction::Test => vec![Action::ScenarioEvent(EE_SCREENS_SE_TEST_SCENARIO)],
                ToolbarAction::MenuExit => vec![Action::ScenarioEvent(EE_SCREENS_SE_EXIT_SCENARIO)],
            },
            Message::ToggleHideUi => {
                self.snapshot.ui_hidden = !self.snapshot.ui_hidden;
                Vec::new()
            }
            Message::CyclePlayer(delta) => {
                if !self.snapshot.players.is_empty() {
                    let len = self.snapshot.players.len() as isize;
                    let next = (self.snapshot.active_player as isize + delta).rem_euclid(len) as usize;
                    self.snapshot.active_player = next;
                    vec![Action::SelectPlayer(next), Action::ScenarioEvent(EE_SCREENS_SE_NEW_PLAYER)]
                } else {
                    Vec::new()
                }
            }
            Message::SelectBrushSize(size_idx) => {
                let clamped = size_idx.min(BRUSH_SIZES.len() - 1);
                self.snapshot.brush_size = clamped;
                vec![Action::TriggerControl(CTL_BRUSH_BASE + clamped as u32)]
            }
            Message::SelectTerrainMode(mode) => {
                self.snapshot.terrain_mode = mode;
                vec![Action::TriggerControl(mode.control_id())]
            }
            Message::SelectTerrain(id) => {
                self.snapshot.selected_terrain = Some(id);
                vec![Action::SelectListLine { control: CTL_TERRAIN_TYPE_LIST, line: id }]
            }
            Message::TerrainCategory(cat) => {
                self.terrain_category = cat;
                Vec::new()
            }
            Message::TerrainFilter(q) => {
                self.terrain_filter = q;
                Vec::new()
            }
            Message::SelectElevationTool(tool) => {
                self.snapshot.elevation_tool = tool;
                vec![Action::TriggerControl(tool.control_id()), Action::ScenarioEvent(EE_SCREENS_SE_ELEVATION_TOOL)]
            }
            Message::SelectUnit(id) => {
                self.snapshot.selected_unit = Some(id);
                Vec::new()
            }
            Message::UnitCategory(cat) => {
                self.unit_category = cat;
                Vec::new()
            }
            Message::UnitFilter(q) => {
                self.unit_filter = q;
                Vec::new()
            }
            Message::TreeSelect(id) => {
                self.snapshot.selected_tree_node = Some(id);
                Vec::new()
            }
            Message::TreeToggle(id) => {
                toggle_tree_node(&mut self.snapshot.trigger_tree, id);
                Vec::new()
            }
            Message::TriggerAction(ev) => vec![Action::ScenarioEvent(ev)],
            Message::PropertyChanged(change) => {
                let target_rows = match self.snapshot.active_tab {
                    EditorTab::Elevation => &mut self.snapshot.elevation_props,
                    EditorTab::Units | EditorTab::Groups => &mut self.snapshot.unit_props,
                    EditorTab::Triggers | EditorTab::Areas => &mut self.snapshot.trigger_props,
                    EditorTab::Players => &mut self.snapshot.player_props,
                    EditorTab::Instructions => &mut self.snapshot.instruction_props,
                    _ => &mut self.snapshot.map_props,
                };
                apply_property_change(target_rows, change);
                Vec::new()
            }
            Message::HoverHelp(help) => {
                self.hovered_help = help;
                Vec::new()
            }
        }
    }

    fn widget_skin(&self, sy: f32) -> EditorWidgetSkin {
        EditorWidgetSkin {
            font: theme::sans(iced_core::font::Weight::Normal),
            text_size: (12.0 * sy).clamp(10.0, 18.0),
            row_height: (22.0 * sy).clamp(18.0, 32.0),
            indent_px: (12.0 * sy).clamp(8.0, 20.0),
            ..EditorWidgetSkin::default()
        }
    }

    fn flat_skin(&self, sy: f32, active: bool) -> FlatButtonSkin {
        FlatButtonSkin {
            background: if active {
                Color::from_rgba(0.18, 0.34, 0.54, 0.94)
            } else {
                Color::from_rgba(0.06, 0.08, 0.11, 0.86)
            },
            pressed_background: Color::from_rgba(0.24, 0.40, 0.60, 0.96),
            border_color: if active { theme::BUTTON_FOCUS_COLOR } else { theme::CONTROL_BORDER_COLOR },
            font: theme::sans(iced_core::font::Weight::Bold),
            text_size: (11.5 * sy).clamp(9.5, 16.0),
            text_color: if active { Color::from_rgb8(255, 240, 180) } else { Color::WHITE },
            focus_color: theme::BUTTON_FOCUS_COLOR,
        }
    }

    /// Builds the iced view at `size`. The center 3D viewport is completely transparent.
    pub fn view<R: UiRenderer + 'static>(&self, size: Size) -> Element<'_, Message, R> {
        let sx = size.width / DESIGN.width;
        let sy = size.height / DESIGN.height;

        if self.snapshot.ui_hidden {
            let show_rect = scale_rect(RECT_SHOW_UI_BTN, size);
            let btn =
                FlatButton::new(self.flat_skin(sy, true), "se_btn_show_ui", "Show UI").on_press(Message::ToggleHideUi);
            return place_rect(show_rect, btn);
        }

        let mut layers: Vec<Element<'_, Message, R>> = Vec::with_capacity(5);
        layers.push(self.view_top_bar::<R>(size, sx, sy));
        layers.push(self.view_sidebar::<R>(size, sx, sy));
        layers.push(self.view_minimap::<R>(size, sx, sy));
        layers.push(self.view_bottom_bar::<R>(size, sx, sy));

        Stack::with_children(layers).width(Length::Fill).height(Length::Fill).into()
    }

    fn view_top_bar<R: UiRenderer + 'static>(&self, size: Size, sx: f32, sy: f32) -> Element<'_, Message, R> {
        let rect = scale_rect(RECT_TOP_BAR, size);
        let bg = SkinnedPanel::new(self.assets.panel.clone(), 0.85, false, sx, sy);

        let mut items: Vec<Element<'_, Message, R>> = Vec::new();
        for tab in EditorTab::ALL {
            let active = self.snapshot.active_tab == tab;
            let btn = FlatButton::new(self.flat_skin(sy, active), tab.probe_key(), tab.label())
                .on_press(Message::SelectTab(tab))
                .on_hover(move |on| Message::HoverHelp(on.then(|| format!("{} Tab", tab.label()))));
            items.push(container(btn).width(Length::Fixed(54.0 * sx)).height(Length::Fill).into());
        }

        items.push(Space::new().width(Length::Fill).into());

        for act in [
            ToolbarAction::HomeCamera,
            ToolbarAction::QuickLoad,
            ToolbarAction::QuickSave,
            ToolbarAction::Load,
            ToolbarAction::Save,
            ToolbarAction::Test,
            ToolbarAction::MenuExit,
        ] {
            let btn = FlatButton::new(self.flat_skin(sy, false), act.probe_key(), act.label())
                .on_press(Message::Toolbar(act))
                .on_hover(move |on| Message::HoverHelp(on.then(|| act.label().to_string())));
            items.push(container(btn).width(Length::Fixed(48.0 * sx)).height(Length::Fill).into());
        }

        let hide_btn =
            FlatButton::new(self.flat_skin(sy, false), "se_btn_hide_ui", "Hide").on_press(Message::ToggleHideUi);
        items.push(container(hide_btn).width(Length::Fixed(44.0 * sx)).height(Length::Fill).into());

        let bar_row = container(row(items).spacing(3.0 * sx).align_y(alignment::Vertical::Center))
            .padding([4.0 * sy, 6.0 * sx])
            .width(Length::Fill)
            .height(Length::Fill);

        let stacked = Stack::with_children(vec![bg.into(), bar_row.into()]).width(Length::Fill).height(Length::Fill);
        place_rect(rect, stacked)
    }

    fn view_sidebar<R: UiRenderer + 'static>(&self, size: Size, sx: f32, sy: f32) -> Element<'_, Message, R> {
        let rect = scale_rect(RECT_SIDEBAR, size);
        let bg = SkinnedPanel::new(self.assets.panel.clone(), 0.84, false, sx, sy);
        let wskin = self.widget_skin(sy);

        let title = text(format!("Scenario Editor — {}", self.snapshot.active_tab.label()))
            .font(theme::sans(iced_core::font::Weight::Bold))
            .size((13.5 * sy).clamp(11.0, 19.0))
            .color(theme::BUTTON_FOCUS_COLOR);

        // Player selector row
        let player_name =
            self.snapshot.players.get(self.snapshot.active_player).map(String::as_str).unwrap_or("Player 1");
        let player_bar = row![
            text("Owner:").font(wskin.font).size(wskin.text_size).color(wskin.muted_text_color),
            button(text("<").font(wskin.font).size(wskin.text_size))
                .padding([2.0 * sy, 6.0 * sx])
                .on_press(Message::CyclePlayer(-1)),
            text(player_name)
                .font(theme::sans(iced_core::font::Weight::Bold))
                .size(wskin.text_size)
                .color(Color::WHITE)
                .width(Length::Fill)
                .align_x(alignment::Horizontal::Center),
            button(text(">").font(wskin.font).size(wskin.text_size))
                .padding([2.0 * sy, 6.0 * sx])
                .on_press(Message::CyclePlayer(1)),
        ]
        .spacing(4.0 * sx)
        .align_y(alignment::Vertical::Center)
        .width(Length::Fill);

        let mut sections: Vec<Element<'_, Message, R>> = vec![title.into(), player_bar.into()];

        // Shared Brush Size selector for Terrain and Elevation tabs
        if self.snapshot.active_tab.has_brush() {
            sections.push(self.view_brush_selector::<R>(sx, sy, &wskin));
        }

        // Tab-specific sidebar body
        match self.snapshot.active_tab {
            EditorTab::Terrain => {
                let mode_row = row![
                    container(
                        FlatButton::new(
                            self.flat_skin(sy, self.snapshot.terrain_mode == TerrainPaintMode::Terrain),
                            "se_terrain_mode_paint",
                            "Terrain",
                        )
                        .on_press(Message::SelectTerrainMode(TerrainPaintMode::Terrain)),
                    )
                    .width(Length::Fill)
                    .height(Length::Fixed(24.0 * sy)),
                    container(
                        FlatButton::new(
                            self.flat_skin(sy, self.snapshot.terrain_mode == TerrainPaintMode::Bulldozer),
                            "se_terrain_mode_bulldozer",
                            "Bulldozer",
                        )
                        .on_press(Message::SelectTerrainMode(TerrainPaintMode::Bulldozer)),
                    )
                    .width(Length::Fill)
                    .height(Length::Fixed(24.0 * sy)),
                ]
                .spacing(4.0 * sx)
                .width(Length::Fill);
                sections.push(mode_row.into());

                let palette = PaletteList::new(
                    wskin,
                    "se_terrain_palette",
                    &self.snapshot.terrain_palette,
                    self.terrain_category.as_deref(),
                    &self.terrain_filter,
                    self.snapshot.selected_terrain,
                    Message::SelectTerrain,
                    Message::TerrainCategory,
                    Message::TerrainFilter,
                )
                .view::<R>();
                sections.push(palette);
            }
            EditorTab::Elevation => {
                let mut tool_btns: Vec<Element<'_, Message, R>> = Vec::with_capacity(ElevationTool::ALL.len());
                for tool in ElevationTool::ALL {
                    let active = self.snapshot.elevation_tool == tool;
                    tool_btns.push(
                        container(
                            FlatButton::new(self.flat_skin(sy, active), tool.probe_key(), tool.label())
                                .on_press(Message::SelectElevationTool(tool)),
                        )
                        .width(Length::Fill)
                        .height(Length::Fixed(24.0 * sy))
                        .into(),
                    );
                }
                sections.push(row(tool_btns).spacing(3.0 * sx).width(Length::Fill).into());
                sections.push(
                    PropertyGrid::new(
                        wskin,
                        "se_elevation_props",
                        &self.snapshot.elevation_props,
                        Message::PropertyChanged,
                    )
                    .view::<R>(),
                );
            }
            EditorTab::Units | EditorTab::Groups => {
                let palette = PaletteList::new(
                    wskin.clone(),
                    "se_unit_palette",
                    &self.snapshot.unit_palette,
                    self.unit_category.as_deref(),
                    &self.unit_filter,
                    self.snapshot.selected_unit,
                    Message::SelectUnit,
                    Message::UnitCategory,
                    Message::UnitFilter,
                )
                .height(Length::FillPortion(65))
                .view::<R>();
                sections.push(palette);
                sections.push(
                    PropertyGrid::new(wskin, "se_unit_props", &self.snapshot.unit_props, Message::PropertyChanged)
                        .height(Length::FillPortion(35))
                        .view::<R>(),
                );
            }
            EditorTab::Triggers | EditorTab::Areas => {
                let actions_row = row![
                    container(
                        FlatButton::new(self.flat_skin(sy, false), "se_trig_new", "New")
                            .on_press(Message::TriggerAction(EE_SCREENS_SE_NEW_ENTRY)),
                    )
                    .width(Length::Fill)
                    .height(Length::Fixed(22.0 * sy)),
                    container(
                        FlatButton::new(self.flat_skin(sy, false), "se_trig_dup", "Dup")
                            .on_press(Message::TriggerAction(EE_SCREENS_SE_DUPLICATE_ENTRY)),
                    )
                    .width(Length::Fill)
                    .height(Length::Fixed(22.0 * sy)),
                    container(
                        FlatButton::new(self.flat_skin(sy, false), "se_trig_del", "Del")
                            .on_press(Message::TriggerAction(EE_SCREENS_SE_DELETE_ENTRY)),
                    )
                    .width(Length::Fill)
                    .height(Length::Fixed(22.0 * sy)),
                    container(
                        FlatButton::new(self.flat_skin(sy, false), "se_trig_sort", "Sort")
                            .on_press(Message::TriggerAction(EE_SCREENS_SE_ALPHA_SORT)),
                    )
                    .width(Length::Fill)
                    .height(Length::Fixed(22.0 * sy)),
                    container(
                        FlatButton::new(self.flat_skin(sy, false), "se_area_center", "Ctr")
                            .on_press(Message::TriggerAction(EE_SCREENS_SE_CENTER_CAMERA_ON_AREA)),
                    )
                    .width(Length::Fill)
                    .height(Length::Fixed(22.0 * sy)),
                ]
                .spacing(3.0 * sx)
                .width(Length::Fill);
                sections.push(actions_row.into());

                let tree = TreeView::new(
                    wskin.clone(),
                    "se_trigger_tree",
                    &self.snapshot.trigger_tree,
                    self.snapshot.selected_tree_node,
                    Message::TreeSelect,
                    Message::TreeToggle,
                )
                .height(Length::FillPortion(55))
                .view::<R>();
                sections.push(tree);

                let props = PropertyGrid::new(
                    wskin,
                    "se_trigger_props",
                    &self.snapshot.trigger_props,
                    Message::PropertyChanged,
                )
                .height(Length::FillPortion(45))
                .view::<R>();
                sections.push(props);
            }
            EditorTab::Players => {
                sections.push(
                    PropertyGrid::new(wskin, "se_player_props", &self.snapshot.player_props, Message::PropertyChanged)
                        .view::<R>(),
                );
            }
            EditorTab::Instructions => {
                sections.push(
                    PropertyGrid::new(
                        wskin,
                        "se_instruction_props",
                        &self.snapshot.instruction_props,
                        Message::PropertyChanged,
                    )
                    .view::<R>(),
                );
            }
            EditorTab::Map | EditorTab::Tech => {
                sections.push(
                    PropertyGrid::new(wskin, "se_map_props", &self.snapshot.map_props, Message::PropertyChanged)
                        .view::<R>(),
                );
            }
        }

        let body = container(column(sections).spacing(6.0 * sy).width(Length::Fill).height(Length::Fill))
            .padding([8.0 * sy, 8.0 * sx])
            .width(Length::Fill)
            .height(Length::Fill);

        let stacked = Stack::with_children(vec![bg.into(), body.into()]).width(Length::Fill).height(Length::Fill);
        place_rect(rect, stacked)
    }

    fn view_brush_selector<R: UiRenderer + 'static>(
        &self,
        sx: f32,
        sy: f32,
        wskin: &EditorWidgetSkin,
    ) -> Element<'_, Message, R> {
        let mut btns: Vec<Element<'_, Message, R>> = Vec::with_capacity(BRUSH_SIZES.len());
        const BRUSH_KEYS: [&str; 5] =
            ["se_brush_tiny", "se_brush_small", "se_brush_medium", "se_brush_large", "se_brush_huge"];
        for (idx, label) in BRUSH_SIZES.iter().enumerate() {
            let active = self.snapshot.brush_size == idx;
            btns.push(
                container(
                    FlatButton::new(self.flat_skin(sy, active), BRUSH_KEYS[idx], *label)
                        .on_press(Message::SelectBrushSize(idx)),
                )
                .width(Length::Fill)
                .height(Length::Fixed(22.0 * sy))
                .into(),
            );
        }
        column![
            text("Brush Size").font(wskin.font).size((wskin.text_size - 1.0).max(10.0)).color(wskin.muted_text_color),
            row(btns).spacing(2.0 * sx).width(Length::Fill),
        ]
        .spacing(2.0 * sy)
        .width(Length::Fill)
        .into()
    }

    fn view_minimap<R: UiRenderer + 'static>(&self, size: Size, sx: f32, sy: f32) -> Element<'_, Message, R> {
        let rect = scale_rect(RECT_MINIMAP, size);
        let bg = SkinnedPanel::new(self.assets.panel.clone(), 0.72, false, sx, sy);
        let inner = container(
            text("Minimap")
                .font(theme::sans(iced_core::font::Weight::Normal))
                .size((11.0 * sy).clamp(9.0, 15.0))
                .color(Color::from_rgb8(170, 185, 195)),
        )
        .padding([6.0 * sy, 8.0 * sx])
        .width(Length::Fill)
        .height(Length::Fill)
        .align_x(alignment::Horizontal::Center)
        .align_y(alignment::Vertical::Top);
        let stacked = Stack::with_children(vec![bg.into(), inner.into()]).width(Length::Fill).height(Length::Fill);
        place_rect(rect, stacked)
    }

    fn view_bottom_bar<R: UiRenderer + 'static>(&self, size: Size, sx: f32, sy: f32) -> Element<'_, Message, R> {
        let rect = scale_rect(RECT_BOTTOM_BAR, size);
        let help_str = self.hovered_help.as_deref().unwrap_or(self.snapshot.help_text.as_str());
        let bar = container(
            row![
                text(help_str)
                    .font(theme::sans(iced_core::font::Weight::Normal))
                    .size((12.0 * sy).clamp(10.0, 16.0))
                    .color(Color::WHITE)
                    .width(Length::Fill),
                text(&self.snapshot.status_text)
                    .font(theme::sans(iced_core::font::Weight::Bold))
                    .size((12.0 * sy).clamp(10.0, 16.0))
                    .color(theme::BUTTON_FOCUS_COLOR),
            ]
            .spacing(12.0 * sx)
            .align_y(alignment::Vertical::Center)
            .width(Length::Fill),
        )
        .padding([4.0 * sy, 10.0 * sx])
        .width(Length::Fill)
        .height(Length::Fill)
        .style(|_| container::Style {
            background: Some(Background::Color(Color::from_rgba(0.04, 0.05, 0.07, 0.90))),
            border: Border { color: theme::CONTROL_BORDER_COLOR, width: 1.0, radius: 0.0.into() },
            ..container::Style::default()
        });
        place_rect(rect, bar)
    }
}

fn apply_property_change(rows: &mut [PropertyRow], change: PropertyChange) {
    match change {
        PropertyChange::Text(id, val) => {
            if let Some(row) = rows.iter_mut().find(|r| r.id == id) {
                if let PropertyValue::Text(cur) = &mut row.value {
                    *cur = val;
                }
            }
        }
        PropertyChange::Number(id, val) => {
            if let Some(row) = rows.iter_mut().find(|r| r.id == id) {
                if let PropertyValue::Number { value, min, max, .. } = &mut row.value {
                    *value = val.clamp(*min, *max);
                }
            }
        }
        PropertyChange::Toggle(id, val) => {
            if let Some(row) = rows.iter_mut().find(|r| r.id == id) {
                if let PropertyValue::Toggle(cur) = &mut row.value {
                    *cur = val;
                }
            }
        }
        PropertyChange::Cycle(id, idx) => {
            if let Some(row) = rows.iter_mut().find(|r| r.id == id) {
                if let PropertyValue::Cycle { options, selected } = &mut row.value {
                    if !options.is_empty() {
                        *selected = idx.min(options.len() - 1);
                    }
                }
            }
        }
    }
}

#[cfg(test)]
#[path = "scenario_editor_tests.rs"]
mod tests;
