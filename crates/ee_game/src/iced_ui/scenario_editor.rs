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
    toggle_tree_node, EditorWidgetSkin, Element, FlatButton, FlatButtonSkin, HudMinimap, PaletteItem, ProbeWrap,
    PropertyChange, PropertyGrid, PropertyRow, PropertyValue, Rgba, TreeNode, TreeView, UiRenderer,
};
use iced_core::{alignment, Background, Border, Color, ContentFit, Length, Point, Rectangle, Size};
use iced_widget::{button, column, container, image, row, scrollable, text, Space, Stack};

use super::hud::{is_point_in_rects, MinimapSnapshot};
use super::theme::{self, DESIGN};
use super::toolkit_text::{Align, ControlFont, Face, FontCache, FontScale, TextLayout};
use crate::screens::editor_form::{EDITOR_TABS, TOOLBAR_BUTTONS};
use crate::screens::scenario_editor::{
    EE_SCREENS_SE_ELEVATION_TOOL, EE_SCREENS_SE_EXIT_SCENARIO, EE_SCREENS_SE_HOME_ROTATION,
    EE_SCREENS_SE_LOAD_SCENARIO, EE_SCREENS_SE_NEW_PLAYER, EE_SCREENS_SE_OPEN_CIV_BUILDER, EE_SCREENS_SE_SAVE_SCENARIO,
    EE_SCREENS_SE_SHOW_TAB, EE_SCREENS_SE_TEST_SCENARIO,
};

/// The scenario editor's form id (`ui_make.rs`: `EEUIFScenarioEditor` is constructed with `u32::MAX`).
pub const FORM_SCENARIO_EDITOR: u32 = u32::MAX;

// Toolkit control IDs on `EEUIFScenarioEditor` (`editor_form.rs`, `editor_brush.rs`, `editor_elevation.rs`,
// `editor_terrain.rs`, `editor_map.rs`, `editor_unit.rs`, `editor_tscreen.rs`).
pub const CTL_HIDE_UI_CHECKBOX: u32 =
    crate::screens::editor_ids::EE_SCREENS_SE_SCENARIO_EDITOR_HIDE_UI_CHECK_BOX as u32;
pub const CTL_TAB_BASE: u32 = 220;
pub const CTL_BRUSH_BASE: u32 = 2;
pub const CTL_MAP_CREATE: u32 = 0x65;
pub const CTL_MAP_WIDTH_LABEL: u32 = 0x66;
pub const CTL_MAP_HEIGHT_LABEL: u32 = 0x67;
pub const CTL_MAP_DEFAULT_TERRAIN: u32 = 0x69;
pub const CTL_MAP_STYLE: u32 = 0x6a;
pub const CTL_MAP_WIDTH: u32 = 0x6b;
pub const CTL_MAP_HEIGHT: u32 = 0x6c;
pub const CTL_MAP_SEED_RADIO: u32 = 0x6d;
pub const CTL_MAP_BLANK_RADIO: u32 = 0x6e;
pub const CTL_MAP_RANDOM_RADIO: u32 = 0x6f;
pub const CTL_MAP_ELEVATION_FILE_LABEL: u32 = 0x74;
pub const CTL_MAP_ELEVATION_FILE: u32 = 0x75;
pub const CTL_ELEV_HILLS: u32 = 0x96;
pub const CTL_ELEV_CLIFFS: u32 = 0x97;
pub const CTL_ELEV_CLIFF_PATHS: u32 = 0xa0;
pub const CTL_TERRAIN_PAINT: u32 = 0xc8;
pub const CTL_TERRAIN_BULLDOZER: u32 = 0xca;
pub const CTL_TERRAIN_TYPE_LABEL: u32 = 0xcb;
pub const CTL_TERRAIN_TYPE_LIST: u32 = 0xcc;
pub const CTL_TERRAIN_COLOR_LABEL: u32 = 0xce;
pub const CTL_TERRAIN_COLOR_LIST: u32 = 0xcf;

// String table IDs (`editor_map.rs`, `editor_brush.rs`, `editor_terrain.rs`).
const IDS_MAP_HEIGHT: u32 = 20001;
const IDS_BLANK: u32 = 20005;
const IDS_RANDOM: u32 = 20006;
const IDS_SEED: u32 = 20007;
const IDS_DEFAULT_TERRAIN: u32 = 20008;
const IDS_CREATE_MAP: u32 = 20012;
const IDS_MAP_WIDTH: u32 = 20013;
const IDS_BRUSH_SIZE: u32 = 20500;
const IDS_SE_TINY: u32 = 20501;
const IDS_SE_TERRAIN: u32 = 20508;
const IDS_BULLDOZER: u32 = 20510;
const IDS_TERRAIN_TYPE: u32 = 20511;
const IDS_TERRAIN_COLOR: u32 = 20542;
const IDS_PAINT_HILLS: u32 = 30465;
const IDS_PAINT_CLIFFS: u32 = 30466;
const IDS_PAINT_CLIFF_PATHS: u32 = 30467;
const IDS_ELEVATION_FILE: u32 = 30482;
const IDS_HIDE_UI: u32 = 8538;
pub const CTL_UNIT_LIST: u32 = 0x3f1;
pub const CTL_TRIGGER_ENTRY_LIST: u32 = 0x7da;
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

// Fractional layout rectangles (1024 x 768 design, matching `editor_form.rs`: PANEL = [0, 606, 1023, 767],
// MINI_MAP_SIZE = 169.84 at bottom-right; Hide UI checkbox `editor_shells.rs:420` at (849, 718, 20x20);
// leaving y = 0..606 completely transparent for the 3D world).
pub const RECT_BOTTOM_PANEL: [f32; 4] = [0.0, 606.0 / 768.0, 1.0, 1.0];
pub const RECT_MINIMAP: [f32; 4] = [(1024.0 - 169.84) / 1024.0, (768.0 - 169.84) / 768.0, 1.0, 1.0];
pub const RECT_HIDE_UI_CHECKBOX: [f32; 4] = [849.0 / 1024.0, 718.0 / 768.0, 869.0 / 1024.0, 738.0 / 768.0];

/// Number of brush size presets (`editor_brush.rs`, ids 2..=6).
pub const BRUSH_SIZE_COUNT: usize = 5;

/// Elevation sculpting tools (`editor_elevation.rs`, ids 0x96, 0x97, 0xa0).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ElevationTool {
    Hills,
    Cliffs,
    CliffPaths,
}

impl ElevationTool {
    pub const ALL: [ElevationTool; 3] = [ElevationTool::Hills, ElevationTool::Cliffs, ElevationTool::CliffPaths];

    pub const fn string_id(self) -> u32 {
        match self {
            ElevationTool::Hills => IDS_PAINT_HILLS,
            ElevationTool::Cliffs => IDS_PAINT_CLIFFS,
            ElevationTool::CliffPaths => IDS_PAINT_CLIFF_PATHS,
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
    fn list_selection(&mut self, _control: u32) -> Option<usize> {
        None
    }
    fn is_checked(&mut self, _control: u32) -> bool {
        false
    }
    fn is_visible(&mut self, _control: u32) -> bool {
        false
    }
    fn active_tab_index(&mut self) -> usize;
    fn ui_hidden(&mut self) -> bool;
    /// Live `(name, category)` pairs from `EESEUITerrainTypeLB` (`dbterrain` + `dbterraintype`).
    fn terrain_entries(&mut self) -> Vec<(String, String)> {
        self.list_lines(CTL_TERRAIN_TYPE_LIST).into_iter().map(|name| (name, String::new())).collect()
    }
    /// Live terrain color ramps from `EESEUITerrainColorLB` (`dbterraincolor`).
    fn terrain_color_ramps(&mut self) -> Vec<Vec<[f32; 3]>> {
        Vec::new()
    }
    fn minimap(&mut self, _rect_w: f32, _rect_h: f32) -> MinimapSnapshot {
        MinimapSnapshot::default()
    }
}

/// Immutable snapshot of the Scenario Editor state sent from the UI thread to the graphics thread.
#[derive(Clone, Debug, PartialEq)]
pub struct Snapshot {
    pub active_tab: EditorTab,
    pub ui_hidden: bool,
    pub hide_ui_label: String,
    pub active_player: usize,
    pub players: Vec<String>,
    pub brush_size: usize,
    pub brush_size_header: String,
    pub brush_size_labels: [String; 5],
    pub map_mode_index: usize,
    pub map_mode_labels: [String; 3],
    pub map_width_label: String,
    pub map_height_label: String,
    pub map_default_terrain_label: String,
    pub map_elevation_file_label: String,
    pub map_create_label: String,
    pub map_width_text: String,
    pub map_height_text: String,
    pub map_default_terrain_text: String,
    pub map_elevation_file_text: String,
    pub terrain_mode: TerrainPaintMode,
    pub terrain_mode_labels: [String; 2],
    pub terrain_type_header: String,
    pub terrain_color_header: String,
    pub terrain_palette: Vec<PaletteItem>,
    pub selected_terrain: Option<u32>,
    pub terrain_color_ramps: Vec<Vec<[f32; 3]>>,
    pub selected_terrain_color: Option<usize>,
    pub elevation_tool: ElevationTool,
    pub elevation_tool_labels: [String; 3],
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
    pub minimap: MinimapSnapshot,
}

fn tr(host: &mut impl ScenarioEditorHost, id: u32) -> String {
    let s = host.string(id);
    if s.is_empty() {
        #[cfg(test)]
        panic!("missing string table entry for IDS {id}");
        #[cfg(not(test))]
        format!("<missing:{id}>")
    } else {
        s
    }
}

fn ctl_or_str(host: &mut impl ScenarioEditorHost, control: u32, id: u32) -> String {
    let s = host.label_text(control);
    if !s.is_empty() {
        s
    } else {
        tr(host, id)
    }
}

fn selected_list_text(host: &mut impl ScenarioEditorHost, control: u32) -> String {
    let lines = host.list_lines(control);
    let sel = host.list_selection(control).unwrap_or(0);
    lines.get(sel).cloned().unwrap_or_default()
}

impl Snapshot {
    /// Reads the live Scenario Editor state from `host`. Empty live lists stay empty (no demo/placeholder data).
    pub fn read(host: &mut impl ScenarioEditorHost) -> Self {
        let active_tab = EditorTab::from_form_tab_index(host.active_tab_index());
        let ui_hidden = host.ui_hidden();
        let hide_ui_label = ctl_or_str(host, CTL_HIDE_UI_CHECKBOX, IDS_HIDE_UI);
        let status_text = host.label_text(CTL_LOAD_TEXT);
        let help_text = {
            let live = host.label_text(CTL_HELP_LABEL);
            if live.is_empty() {
                host.string(active_tab.help_string_id())
            } else {
                live
            }
        };

        let players = host.list_lines(CTL_PLAYER_COMBO);
        let active_player = host.list_selection(CTL_PLAYER_COMBO).filter(|&i| i < players.len()).unwrap_or(0);
        let brush_size = (0..BRUSH_SIZE_COUNT).find(|&i| host.is_checked(CTL_BRUSH_BASE + i as u32)).unwrap_or(0);
        let brush_size_header = tr(host, IDS_BRUSH_SIZE);
        let brush_size_labels =
            core::array::from_fn(|i| ctl_or_str(host, CTL_BRUSH_BASE + i as u32, IDS_SE_TINY + i as u32));

        let map_mode_index = if host.is_checked(CTL_MAP_RANDOM_RADIO) {
            1
        } else if host.is_checked(CTL_MAP_SEED_RADIO) {
            2
        } else {
            0
        };
        let map_mode_labels = [
            ctl_or_str(host, CTL_MAP_BLANK_RADIO, IDS_BLANK),
            ctl_or_str(host, CTL_MAP_RANDOM_RADIO, IDS_RANDOM),
            ctl_or_str(host, CTL_MAP_SEED_RADIO, IDS_SEED),
        ];
        let map_width_label = ctl_or_str(host, CTL_MAP_WIDTH_LABEL, IDS_MAP_WIDTH);
        let map_height_label = ctl_or_str(host, CTL_MAP_HEIGHT_LABEL, IDS_MAP_HEIGHT);
        let map_default_terrain_label = tr(host, IDS_DEFAULT_TERRAIN);
        let map_elevation_file_label = ctl_or_str(host, CTL_MAP_ELEVATION_FILE_LABEL, IDS_ELEVATION_FILE);
        let map_create_label = ctl_or_str(host, CTL_MAP_CREATE, IDS_CREATE_MAP);
        let map_width_text = selected_list_text(host, CTL_MAP_WIDTH);
        let map_height_text = selected_list_text(host, CTL_MAP_HEIGHT);
        let map_default_terrain_text = selected_list_text(host, CTL_MAP_DEFAULT_TERRAIN);
        let map_elevation_file_text = selected_list_text(host, CTL_MAP_ELEVATION_FILE);

        let terrain_mode = if host.is_checked(CTL_TERRAIN_BULLDOZER) {
            TerrainPaintMode::Bulldozer
        } else {
            TerrainPaintMode::Terrain
        };
        let terrain_mode_labels = [
            ctl_or_str(host, CTL_TERRAIN_PAINT, IDS_SE_TERRAIN),
            ctl_or_str(host, CTL_TERRAIN_BULLDOZER, IDS_BULLDOZER),
        ];
        let terrain_type_header = ctl_or_str(host, CTL_TERRAIN_TYPE_LABEL, IDS_TERRAIN_TYPE);
        let terrain_color_header = ctl_or_str(host, CTL_TERRAIN_COLOR_LABEL, IDS_TERRAIN_COLOR);
        let terrain_palette: Vec<PaletteItem> = host
            .terrain_entries()
            .into_iter()
            .enumerate()
            .map(|(i, (name, category))| PaletteItem::new(i as u32, category, name))
            .collect();
        let selected_terrain = host
            .list_selection(CTL_TERRAIN_TYPE_LIST)
            .filter(|&i| i < terrain_palette.len())
            .map(|i| i as u32)
            .or_else(|| terrain_palette.first().map(|p| p.id));
        let terrain_color_ramps = host.terrain_color_ramps();
        let selected_terrain_color =
            host.list_selection(CTL_TERRAIN_COLOR_LIST).filter(|&i| i < terrain_color_ramps.len());

        let elevation_tool = if host.is_checked(CTL_ELEV_CLIFFS) {
            ElevationTool::Cliffs
        } else if host.is_checked(CTL_ELEV_CLIFF_PATHS) {
            ElevationTool::CliffPaths
        } else {
            ElevationTool::Hills
        };
        let elevation_tool_labels = core::array::from_fn(|i| {
            let tool = ElevationTool::ALL[i];
            ctl_or_str(host, tool.control_id(), tool.string_id())
        });

        let unit_palette: Vec<PaletteItem> = host
            .list_lines(CTL_UNIT_LIST)
            .into_iter()
            .enumerate()
            .map(|(i, name)| PaletteItem::new(i as u32, "", name))
            .collect();
        let selected_unit = host.list_selection(CTL_UNIT_LIST).filter(|&i| i < unit_palette.len()).map(|i| i as u32);

        let trigger_tree: Vec<TreeNode> = host
            .list_lines(CTL_TRIGGER_ENTRY_LIST)
            .into_iter()
            .enumerate()
            .map(|(i, label)| TreeNode::leaf(i as u32 + 1, label))
            .collect();
        let selected_tree_node =
            host.list_selection(CTL_TRIGGER_ENTRY_LIST).filter(|&i| i < trigger_tree.len()).map(|i| i as u32 + 1);

        let minimap = host.minimap(169.84, 169.84);

        Self {
            active_tab,
            ui_hidden,
            hide_ui_label,
            active_player,
            players,
            brush_size,
            brush_size_header,
            brush_size_labels,
            map_mode_index,
            map_mode_labels,
            map_width_label,
            map_height_label,
            map_default_terrain_label,
            map_elevation_file_label,
            map_create_label,
            map_width_text,
            map_height_text,
            map_default_terrain_text,
            map_elevation_file_text,
            terrain_mode,
            terrain_mode_labels,
            terrain_type_header,
            terrain_color_header,
            terrain_palette,
            selected_terrain,
            terrain_color_ramps,
            selected_terrain_color,
            elevation_tool,
            elevation_tool_labels,
            elevation_props: Vec::new(),
            unit_palette,
            selected_unit,
            unit_props: Vec::new(),
            trigger_tree,
            selected_tree_node,
            trigger_props: Vec::new(),
            map_props: Vec::new(),
            player_props: Vec::new(),
            instruction_props: Vec::new(),
            status_text,
            help_text,
            minimap,
        }
    }
}

/// Shared Scenario Editor chrome textures (`scenpart.png`, `se buttons.png` sprites, and `uicontrols.png`).
#[derive(Clone, Debug)]
pub struct EditorChromeAssets {
    pub panel_bg: iced_core::image::Handle,
    /// `(normal, pressed)` 32x32 sprites for the 7 `EDITOR_TABS` + Civ Builder (index 7).
    pub tab_icons: [(iced_core::image::Handle, iced_core::image::Handle); 8],
    /// `(normal, pressed)` 32x32 sprites for the 6 `TOOLBAR_BUTTONS`.
    pub toolbar_icons: [(iced_core::image::Handle, iced_core::image::Handle); 6],
    pub scroll_up: iced_core::image::Handle,
    pub scroll_up_normal: iced_core::image::Handle,
    pub scroll_down: iced_core::image::Handle,
    pub scroll_down_normal: iced_core::image::Handle,
    pub scroll_thumb: iced_core::image::Handle,
    pub alpha_sort: iced_core::image::Handle,
    pub controls: theme::ControlSkins,
}

impl EditorChromeAssets {
    /// Cuts `se buttons.png` sprites at the exact coordinates from `editor_form.rs`.
    pub fn from_textures(panel_rgba: &Rgba, buttons_rgba: &Rgba, controls_sheet: &Rgba) -> Self {
        let s = if buttons_rgba.width >= 256 && buttons_rgba.width.is_multiple_of(256) {
            buttons_rgba.width / 256
        } else {
            1
        };
        let cut32 = |x: u32, y: u32| {
            let x0 = (x * s).min(buttons_rgba.width.saturating_sub(1));
            let y0 = (y * s).min(buttons_rgba.height.saturating_sub(1));
            let x1 = ((x + 32) * s).min(buttons_rgba.width);
            let y1 = ((y + 32) * s).min(buttons_rgba.height);
            buttons_rgba.cut(x0..x1, y0..y1).handle()
        };
        let mut tab_icons: Vec<(iced_core::image::Handle, iced_core::image::Handle)> = Vec::with_capacity(8);
        for t in &EDITOR_TABS {
            tab_icons
                .push((cut32(t.normal[0] as u32, t.normal[1] as u32), cut32(t.pressed[0] as u32, t.pressed[1] as u32)));
        }
        // Civ Builder button (editor_form.rs:727-728)
        tab_icons.push((cut32(192, 116), cut32(224, 116)));

        let mut toolbar_icons: Vec<(iced_core::image::Handle, iced_core::image::Handle)> = Vec::with_capacity(6);
        for t in &TOOLBAR_BUTTONS {
            toolbar_icons.push((cut32(t.normal[0], t.normal[1]), cut32(t.pressed[0], t.pressed[1])));
        }
        let panel_bg = if panel_rgba.width >= 256 && panel_rgba.height >= 162 {
            let tiled =
                Rgba::tiles(&[panel_rgba.clone(), panel_rgba.clone(), panel_rgba.clone(), panel_rgba.clone()], 4);
            tiled.cut(0..1024, 0..162).handle()
        } else {
            panel_rgba.handle()
        };
        let cs = if controls_sheet.width >= 128 && controls_sheet.width.is_multiple_of(128) {
            controls_sheet.width / 128
        } else {
            1
        };
        let scroll_up = controls_sheet.cut(60 * cs..80 * cs, 20 * cs..40 * cs).handle();
        let scroll_up_normal = controls_sheet.cut(40 * cs..60 * cs, 20 * cs..40 * cs).handle();
        let scroll_down = controls_sheet.cut(100 * cs..120 * cs, 20 * cs..40 * cs).handle();
        let scroll_down_normal = controls_sheet.cut(80 * cs..100 * cs, 20 * cs..40 * cs).handle();
        let scroll_thumb = controls_sheet.cut(80 * cs..100 * cs, 40 * cs..60 * cs).handle();
        let alpha_sort = controls_sheet.cut(40 * cs..60 * cs, 60 * cs..80 * cs).handle();
        Self {
            panel_bg,
            tab_icons: tab_icons.try_into().expect("8 tab icons"),
            toolbar_icons: toolbar_icons.try_into().expect("6 toolbar icons"),
            scroll_up,
            scroll_up_normal,
            scroll_down,
            scroll_down_normal,
            scroll_thumb,
            alpha_sort,
            controls: theme::control_skins(controls_sheet),
        }
    }

    pub fn load() -> Result<Self, String> {
        let panel_rgba = theme::texture("scenpart")?;
        let buttons_rgba = theme::texture("se buttons")?;
        let controls_sheet = theme::texture(theme::UI_CONTROLS_TEXTURE)?;
        Ok(Self::from_textures(&panel_rgba, &buttons_rgba, &controls_sheet))
    }
}

/// Renders the Scenario Editor bottom-left 7 tab icons + Civ Builder icon and bottom-right 6 toolbar icons.
pub fn view_editor_icon_strip<'a, M: Clone + 'a, R: UiRenderer + 'static>(
    chrome: &'a EditorChromeAssets,
    sx: f32,
    sy: f32,
    active_tab_idx: Option<usize>,
    on_tab: impl Fn(usize) -> M,
    on_civ_builder: M,
    on_toolbar: impl Fn(ToolbarAction) -> M,
) -> Vec<Element<'a, M, R>> {
    const TAB_KEYS: [&str; 7] = [
        "se_tab_map",
        "se_tab_elevation",
        "se_tab_terrain",
        "se_tab_units",
        "se_tab_triggers",
        "se_tab_players",
        "se_tab_instructions",
    ];
    const TAB_LABELS: [&str; 7] = ["Map", "Elevation", "Terrain", "Units", "Triggers", "Players", "Instr"];
    const TOOLBAR_ACTIONS: [ToolbarAction; 6] = [
        ToolbarAction::QuickLoad,
        ToolbarAction::QuickSave,
        ToolbarAction::Save,
        ToolbarAction::Load,
        ToolbarAction::Test,
        ToolbarAction::MenuExit,
    ];

    let mut out = Vec::with_capacity(14);
    for (i, t) in EDITOR_TABS.iter().enumerate() {
        let active = active_tab_idx == Some(i);
        let icon = if active { &chrome.tab_icons[i].1 } else { &chrome.tab_icons[i].0 };
        let rect = Rectangle { x: (t.order as f32 * 44.0) * sx, y: 735.0 * sy, width: 32.0 * sx, height: 32.0 * sy };
        let btn = button(
            image::Image::new(icon.clone()).width(Length::Fill).height(Length::Fill).content_fit(ContentFit::Fill),
        )
        .padding(0)
        .width(Length::Fill)
        .height(Length::Fill)
        .style(|_, _| button::Style { background: None, border: Border::default(), ..button::Style::default() })
        .on_press(on_tab(i));
        out.push(place_rect(rect, ProbeWrap::new(TAB_KEYS[i], TAB_LABELS[i], btn)));
    }

    // Civ Builder icon at x = rect(TAB_BUTTON + 6)[2] + 12 = (6*44 + 31) + 12 = 307, y = 735
    let civ_rect = Rectangle { x: 307.0 * sx, y: 735.0 * sy, width: 32.0 * sx, height: 32.0 * sy };
    let civ_btn = button(
        image::Image::new(chrome.tab_icons[7].0.clone())
            .width(Length::Fill)
            .height(Length::Fill)
            .content_fit(ContentFit::Fill),
    )
    .padding(0)
    .width(Length::Fill)
    .height(Length::Fill)
    .style(|_, _| button::Style { background: None, border: Border::default(), ..button::Style::default() })
    .on_press(on_civ_builder);
    out.push(place_rect(civ_rect, ProbeWrap::new("se_tab_tech", "Tech", civ_btn)));

    // 6 Toolbar buttons at their exact `TOOLBAR_BUTTONS` positions
    for (i, tb) in TOOLBAR_BUTTONS.iter().enumerate() {
        let act = TOOLBAR_ACTIONS[i];
        let rect = Rectangle { x: tb.x as f32 * sx, y: tb.y as f32 * sy, width: 32.0 * sx, height: 32.0 * sy };
        let btn = button(
            image::Image::new(chrome.toolbar_icons[i].0.clone())
                .width(Length::Fill)
                .height(Length::Fill)
                .content_fit(ContentFit::Fill),
        )
        .padding(0)
        .width(Length::Fill)
        .height(Length::Fill)
        .style(|_, _| button::Style { background: None, border: Border::default(), ..button::Style::default() })
        .on_press(on_toolbar(act));
        out.push(place_rect(rect, ProbeWrap::new(act.probe_key(), act.probe_key(), btn)));
    }
    out
}

/// Renders the bottom-right editor minimap (`854.16..1024, 598.16..768`) using the live [`HudMinimap`] widget
/// (zero-readback GPU texture + camera viewport trapezoid under wgpu, or CPU pixel fallback).
pub fn view_editor_minimap<'a, M: 'a, R: UiRenderer + 'static>(
    size: Size,
    minimap: &MinimapSnapshot,
) -> Element<'a, M, R> {
    let rect = scale_rect(RECT_MINIMAP, size);
    let handle = minimap.source.to_handle();
    let mut mm = HudMinimap::new(handle, minimap.camera_lines, minimap.show_camera_lines);
    if let Some((view, revision)) = minimap.source.gpu_view() {
        mm = mm.gpu_texture(view.clone(), revision);
    }
    // `editor_sefmx_direct.rs` creates the editor `EEUIMiniMap` with `border = 3` (`make_mini_map(..., 8, 3)`),
    // which draws a 3 px sunken bevel frame and insets the map + camera trapezoid by 3 px on every side.
    place_rect(rect, theme::bevel_frame(mm.into(), 3.0, true))
}

/// GPU/CPU visual assets for [`ScenarioEditorScreen`].
#[derive(Clone, Debug)]
pub struct Assets {
    pub chrome: EditorChromeAssets,
}

impl Assets {
    /// Loads `scenpart.png`, `se buttons.png`, and `uicontrols.png`.
    pub fn load() -> Result<Self, String> {
        Ok(Self { chrome: EditorChromeAssets::load()? })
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
    fonts: FontCache,
    gpu_minimap: Option<(u64, MinimapSnapshot)>,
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
            fonts: FontCache::default(),
            gpu_minimap: None,
            terrain_category: None,
            terrain_filter: String::new(),
            unit_category: None,
            unit_filter: String::new(),
            hovered_help: None,
        }
    }

    pub fn gpu_minimap_revision(&self) -> u64 {
        self.gpu_minimap.as_ref().map(|(rev, _)| *rev).unwrap_or(0)
    }

    pub fn set_gpu_minimap(&mut self, revision: u64, snapshot: MinimapSnapshot) {
        self.gpu_minimap = Some((revision, snapshot));
    }

    pub fn clear_gpu_minimap(&mut self) {
        self.gpu_minimap = None;
    }

    pub fn active_minimap(&self) -> &MinimapSnapshot {
        self.gpu_minimap.as_ref().map(|(_, m)| m).unwrap_or(&self.snapshot.minimap)
    }

    pub fn snapshot(&self) -> &Snapshot {
        &self.snapshot
    }

    pub fn set_snapshot(&mut self, snapshot: Snapshot) {
        self.snapshot = snapshot;
    }

    /// Refreshes live fields from the UI thread without clobbering local filter state.
    pub fn refresh_snapshot(&mut self, snapshot: Snapshot) {
        self.snapshot.active_tab = snapshot.active_tab;
        self.snapshot.ui_hidden = snapshot.ui_hidden;
        self.snapshot.active_player = snapshot.active_player;
        self.snapshot.players = snapshot.players;
        self.snapshot.brush_size = snapshot.brush_size;
        self.snapshot.brush_size_header = snapshot.brush_size_header;
        self.snapshot.brush_size_labels = snapshot.brush_size_labels;
        self.snapshot.map_mode_index = snapshot.map_mode_index;
        self.snapshot.map_mode_labels = snapshot.map_mode_labels;
        self.snapshot.map_width_label = snapshot.map_width_label;
        self.snapshot.map_height_label = snapshot.map_height_label;
        self.snapshot.map_default_terrain_label = snapshot.map_default_terrain_label;
        self.snapshot.map_elevation_file_label = snapshot.map_elevation_file_label;
        self.snapshot.map_create_label = snapshot.map_create_label;
        self.snapshot.map_width_text = snapshot.map_width_text;
        self.snapshot.map_height_text = snapshot.map_height_text;
        self.snapshot.map_default_terrain_text = snapshot.map_default_terrain_text;
        self.snapshot.map_elevation_file_text = snapshot.map_elevation_file_text;
        self.snapshot.terrain_mode = snapshot.terrain_mode;
        self.snapshot.terrain_mode_labels = snapshot.terrain_mode_labels;
        self.snapshot.terrain_type_header = snapshot.terrain_type_header;
        self.snapshot.terrain_color_header = snapshot.terrain_color_header;
        self.snapshot.terrain_palette = snapshot.terrain_palette;
        self.snapshot.selected_terrain = snapshot.selected_terrain;
        self.snapshot.terrain_color_ramps = snapshot.terrain_color_ramps;
        self.snapshot.selected_terrain_color = snapshot.selected_terrain_color;
        self.snapshot.elevation_tool = snapshot.elevation_tool;
        self.snapshot.elevation_tool_labels = snapshot.elevation_tool_labels;
        self.snapshot.unit_palette = snapshot.unit_palette;
        self.snapshot.selected_unit = snapshot.selected_unit;
        self.snapshot.trigger_tree = snapshot.trigger_tree;
        self.snapshot.selected_tree_node = snapshot.selected_tree_node;
        self.snapshot.status_text = snapshot.status_text;
        self.snapshot.help_text = snapshot.help_text;
        if snapshot.minimap.source.to_handle().is_some() || snapshot.minimap.source.gpu_view().is_some() {
            self.snapshot.minimap = snapshot.minimap;
        }
    }

    /// Logical rectangles occupied by visible Scenario Editor panels, used by `iced_ui::offer` so the center 3D
    /// terrain canvas (`y = 0..606`) passes mouse clicks, drags, and wheel scrolls straight through to the editor world.
    pub fn hit_rects(&self, size: Size) -> Vec<Rectangle> {
        if self.snapshot.ui_hidden {
            vec![scale_rect(RECT_HIDE_UI_CHECKBOX, size)]
        } else {
            vec![scale_rect(RECT_BOTTOM_PANEL, size), scale_rect(RECT_MINIMAP, size)]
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
                vec![Action::TriggerControl(CTL_HIDE_UI_CHECKBOX)]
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
                let clamped = size_idx.min(BRUSH_SIZE_COUNT - 1);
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

    /// Builds the iced view at `size`, matching the original `EEUIFScenarioEditor` bottom parchment panel (`y = 606..768`)
    /// so the upper 3D viewport (`y = 0..606`) stays 100% transparent.
    pub fn view<R: UiRenderer + 'static>(&self, size: Size) -> Element<'_, Message, R> {
        let sx = size.width / DESIGN.width;
        let sy = size.height / DESIGN.height;

        let hide_rect = scale_rect(RECT_HIDE_UI_CHECKBOX, size);
        let hide_ui_icon = if self.snapshot.ui_hidden {
            &self.assets.chrome.controls.checkbox.unchecked
        } else {
            &self.assets.chrome.controls.checkbox.checked
        };
        let hide_ui_chk = button(
            image::Image::new(hide_ui_icon.clone())
                .width(Length::Fill)
                .height(Length::Fill)
                .content_fit(ContentFit::Fill),
        )
        .padding(0)
        .width(Length::Fill)
        .height(Length::Fill)
        .style(|_, _| button::Style { background: None, border: Border::default(), ..button::Style::default() })
        .on_press(Message::ToggleHideUi);
        let hide_ui_layer =
            place_rect(hide_rect, ProbeWrap::new("se_chk_hide_ui", self.snapshot.hide_ui_label.as_str(), hide_ui_chk));

        if self.snapshot.ui_hidden {
            return hide_ui_layer;
        }

        let mut layers: Vec<Element<'_, Message, R>> = Vec::with_capacity(32);

        // 1. Bottom parchment panel (`scenpart.png` at y = 606..768)
        let panel_rect = scale_rect(RECT_BOTTOM_PANEL, size);
        layers.push(place_rect(
            panel_rect,
            image::Image::new(self.assets.chrome.panel_bg.clone())
                .width(Length::Fill)
                .height(Length::Fill)
                .content_fit(ContentFit::Fill),
        ));

        // 2. Tab-specific controls inside the bottom panel (x = 0..850, y = 614..732)
        self.push_tab_controls::<R>(&mut layers, sx, sy);

        // 3. Bottom-left 7 tab icons + Civ Builder + bottom-right 6 toolbar icons (`se buttons.png`)
        layers.extend(view_editor_icon_strip::<Message, R>(
            &self.assets.chrome,
            sx,
            sy,
            self.snapshot.active_tab.form_tab_index(),
            |idx| Message::SelectTab(EditorTab::from_form_tab_index(idx)),
            Message::SelectTab(EditorTab::Tech),
            Message::Toolbar,
        ));

        // 4. Bottom-right minimap (`854.16..1024, 598.16..768`) + Hide-UI corner checkbox (`849, 718, 20x20`)
        layers.push(view_editor_minimap::<Message, R>(size, self.active_minimap()));
        layers.push(hide_ui_layer);

        Stack::with_children(layers).width(Length::Fill).height(Length::Fill).into()
    }

    fn push_tab_controls<'a, R: UiRenderer + 'static>(
        &'a self,
        layers: &mut Vec<Element<'a, Message, R>>,
        sx: f32,
        sy: f32,
    ) {
        let place = |x: f32, y: f32, w: f32, h: f32, el: Element<'a, Message, R>| -> Element<'a, Message, R> {
            place_rect(Rectangle { x: x * sx, y: y * sy, width: w * sx, height: h * sy }, el)
        };
        let font = theme::sans(iced_core::font::Weight::Normal);
        let text_sz = (11.0 * sy).clamp(8.5, 16.0);
        let gold = Color::from_rgb8(255, 248, 32);
        let dark_bg = Color::from_rgba(0.0, 0.0, 0.0, 0.40);
        let radio_on = &self.assets.chrome.controls.radio.checked;
        let radio_off = &self.assets.chrome.controls.radio.unchecked;
        let arrow = &self.assets.chrome.controls.combo.arrow;

        let make_header = |caption: &'a str| -> Element<'a, Message, R> {
            container(text(caption).font(font).size(text_sz).color(gold))
                .width(Length::Fill)
                .height(Length::Fill)
                .align_x(alignment::Horizontal::Center)
                .align_y(alignment::Vertical::Center)
                .style(move |_| container::Style {
                    background: Some(Background::Color(dark_bg)),
                    border: Border::default(),
                    ..container::Style::default()
                })
                .into()
        };

        let make_combo = |value: &'a str| -> Element<'a, Message, R> {
            row![
                container(text(value).font(font).size(text_sz).color(gold))
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .align_y(alignment::Vertical::Center)
                    .padding([0.0, 3.0 * sx])
                    .style(move |_| container::Style {
                        background: Some(Background::Color(dark_bg)),
                        border: Border::default(),
                        ..container::Style::default()
                    }),
                image::Image::new(arrow.clone())
                    .width(Length::Fixed(16.0 * sx))
                    .height(Length::Fixed(16.0 * sy))
                    .content_fit(ContentFit::Fill),
            ]
            .spacing(1.0 * sx)
            .align_y(alignment::Vertical::Center)
            .into()
        };

        match self.snapshot.active_tab {
            EditorTab::Map | EditorTab::Tech => {
                // Blank / Random / Seed radio buttons (`editor_map.rs`: x=25, y=616/636/656; radio icon 25..41,
                // dark label box 45..125)
                for i in 0..3 {
                    let icon = if i == self.snapshot.map_mode_index { radio_on } else { radio_off };
                    let y = 616.0 + i as f32 * 20.0;
                    layers.push(place(
                        25.0,
                        y + 2.0,
                        16.0,
                        16.0,
                        image::Image::new(icon.clone())
                            .width(Length::Fill)
                            .height(Length::Fill)
                            .content_fit(ContentFit::Fill)
                            .into(),
                    ));
                    let lbl =
                        container(text(self.snapshot.map_mode_labels[i].as_str()).font(font).size(text_sz).color(gold))
                            .width(Length::Fill)
                            .height(Length::Fill)
                            .align_y(alignment::Vertical::Center)
                            .padding([0.0, 3.0 * sx])
                            .style(move |_| container::Style {
                                background: Some(Background::Color(dark_bg)),
                                border: Border::default(),
                                ..container::Style::default()
                            });
                    layers.push(place(45.0, y, 80.0, 19.0, lbl.into()));
                }
                // Map Width, Map Height, Default Terrain, Elevation File (`editor_map.rs` exact rects, live values)
                layers.push(place(130.0, 616.0, 75.0, 11.0, make_header(self.snapshot.map_width_label.as_str())));
                layers.push(place(130.0, 631.0, 75.0, 19.0, make_combo(self.snapshot.map_width_text.as_str())));
                layers.push(place(210.0, 616.0, 75.0, 11.0, make_header(self.snapshot.map_height_label.as_str())));
                layers.push(place(210.0, 631.0, 75.0, 19.0, make_combo(self.snapshot.map_height_text.as_str())));
                layers.push(place(
                    130.0,
                    654.0,
                    154.0,
                    11.0,
                    make_header(self.snapshot.map_default_terrain_label.as_str()),
                ));
                layers.push(place(
                    130.0,
                    669.0,
                    155.0,
                    19.0,
                    make_combo(self.snapshot.map_default_terrain_text.as_str()),
                ));
                layers.push(place(
                    299.0,
                    616.0,
                    200.0,
                    11.0,
                    make_header(self.snapshot.map_elevation_file_label.as_str()),
                ));
                layers.push(place(
                    299.0,
                    631.0,
                    200.0,
                    19.0,
                    make_combo(self.snapshot.map_elevation_file_text.as_str()),
                ));

                // Create Map button (`editor_map.rs`: x=25, y=699, w=260, h=21, black fill + gray border)
                let create_btn = FlatButton::new(
                    FlatButtonSkin {
                        background: Color::BLACK,
                        pressed_background: Color::from_rgba(0.15, 0.15, 0.15, 0.95),
                        border_color: Color::from_rgb8(130, 130, 130),
                        font,
                        text_size: text_sz,
                        text_color: Color::WHITE,
                        focus_color: theme::BUTTON_FOCUS_COLOR,
                    },
                    "se_btn_create_map",
                    self.snapshot.map_create_label.as_str(),
                );
                layers.push(place(25.0, 699.0, 260.0, 21.0, create_btn.into()));
            }
            EditorTab::Terrain => {
                let text_layout = TextLayout {
                    fonts: &self.fonts,
                    window_height: sy * DESIGN.height,
                    designed_height: DESIGN.height,
                };
                let small_font = ControlFont::tahoma(10, false, FontScale::Table);
                let yellow_sel = Color::from_rgb8(255, 255, 0);

                // Brush Size (`editor_brush.rs`: x=5, y=616)
                self.push_brush_group::<R>(layers, sx, sy, font, text_sz);

                // Terrain / Bulldozer radio buttons (`editor_terrain.rs`: x=115, y=621 and 645; 20x20 radio bitmap
                // at x=115..135, dark label box at x=135..240, height=20)
                for (i, (mode, key)) in [
                    (TerrainPaintMode::Terrain, "se_terrain_mode_paint"),
                    (TerrainPaintMode::Bulldozer, "se_terrain_mode_bulldozer"),
                ]
                .into_iter()
                .enumerate()
                {
                    let label = self.snapshot.terrain_mode_labels[i].as_str();
                    let active = self.snapshot.terrain_mode == mode;
                    let icon = if active { radio_on } else { radio_off };
                    let y = 621.0 + i as f32 * 24.0;
                    let rect = Rectangle { x: 0.0, y: 0.0, width: 125.0 * sx, height: 20.0 * sy };
                    let bg_row = row![
                        image::Image::new(icon.clone())
                            .width(Length::Fixed(20.0 * sx))
                            .height(Length::Fixed(20.0 * sy))
                            .content_fit(ContentFit::Fill),
                        container(Space::new().width(Length::Fill).height(Length::Fill))
                            .width(Length::Fill)
                            .height(Length::Fill)
                            .style(move |_| container::Style {
                                background: Some(Background::Color(dark_bg)),
                                border: Border::default(),
                                ..container::Style::default()
                            }),
                    ]
                    .width(Length::Fill)
                    .height(Length::Fill);
                    let content: Element<'_, Message, R> =
                        if let Some(placed) = text_layout.toggle(label, rect, small_font, 0.0, false, gold) {
                            Stack::with_children(vec![
                                bg_row.into(),
                                placed.width(Length::Fill).height(Length::Fill).into(),
                            ])
                            .width(Length::Fill)
                            .height(Length::Fill)
                            .into()
                        } else {
                            row![
                                image::Image::new(icon.clone())
                                    .width(Length::Fixed(20.0 * sx))
                                    .height(Length::Fixed(20.0 * sy))
                                    .content_fit(ContentFit::Fill),
                                container(text(label).font(font).size(text_sz).color(gold))
                                    .width(Length::Fill)
                                    .height(Length::Fill)
                                    .align_y(alignment::Vertical::Center)
                                    .padding([0.0, 3.0 * sx])
                                    .style(move |_| container::Style {
                                        background: Some(Background::Color(dark_bg)),
                                        border: Border::default(),
                                        ..container::Style::default()
                                    }),
                            ]
                            .width(Length::Fill)
                            .height(Length::Fill)
                            .into()
                        };
                    let btn = button(content)
                        .padding(0)
                        .width(Length::Fill)
                        .height(Length::Fill)
                        .style(|_, _| button::Style {
                            background: None,
                            border: Border::default(),
                            ..button::Style::default()
                        })
                        .on_press(Message::SelectTerrainMode(mode));
                    layers.push(place(115.0, y, 125.0, 20.0, ProbeWrap::new(key, label.to_string(), btn).into()));
                }

                // Toolkit `UIListBox` header with `toolkit_text`
                let make_tk_header = |caption: &'a str, w: f32| -> Element<'a, Message, R> {
                    let hrect = Rectangle { x: 0.0, y: 0.0, width: w * sx, height: 11.0 * sy };
                    let inner: Element<'a, Message, R> = if let Some(placed) =
                        text_layout.label(caption, hrect, small_font, 0.0, Align::Center, false, gold)
                    {
                        placed.width(Length::Fill).height(Length::Fill).into()
                    } else {
                        text(caption).font(font).size(text_sz).color(gold).into()
                    };
                    container(inner)
                        .width(Length::Fill)
                        .height(Length::Fill)
                        .align_x(alignment::Horizontal::Center)
                        .align_y(alignment::Vertical::Center)
                        .style(move |_| container::Style {
                            background: Some(Background::Color(dark_bg)),
                            border: Border::default(),
                            ..container::Style::default()
                        })
                        .into()
                };

                // Toolkit `UIScrollBar` placed inside the list box at `x = right - 20` (`w = 19`, overlapping the
                // inner pixel of the right 2px bevel): normal up arrow, thumb, transparent track, normal down arrow.
                let make_scrollbar = || -> Element<'_, Message, R> {
                    let sb_w = 19.0;
                    let sb_btn = 20.0;
                    column![
                        image::Image::new(self.assets.chrome.scroll_up_normal.clone())
                            .width(Length::Fixed(sb_w))
                            .height(Length::Fixed(sb_btn))
                            .content_fit(ContentFit::Fill),
                        image::Image::new(self.assets.chrome.scroll_thumb.clone())
                            .width(Length::Fixed(sb_w))
                            .height(Length::Fixed(sb_btn))
                            .content_fit(ContentFit::Fill),
                        Space::new().width(Length::Fixed(sb_w)).height(Length::Fill),
                        image::Image::new(self.assets.chrome.scroll_down_normal.clone())
                            .width(Length::Fixed(sb_w))
                            .height(Length::Fixed(sb_btn))
                            .content_fit(ContentFit::Fill),
                        Space::new().width(Length::Fixed(sb_w)).height(Length::Fixed(1.0)),
                    ]
                    .width(Length::Fixed(sb_w))
                    .height(Length::Fill)
                    .into()
                };
                let hidden_sb = scrollable::Direction::Vertical(scrollable::Scrollbar::hidden());

                // Terrain Type list (`editor_terrain.rs`: header x=250, y=621, w=200, h=11; list y=636, h=85;
                // 2px sunken bevel wraps the list, scrollbar overlays x = 200 - 20..199)
                layers.push(place(
                    250.0,
                    621.0,
                    200.0,
                    11.0,
                    make_tk_header(self.snapshot.terrain_type_header.as_str(), 200.0),
                ));
                let row_h = 16.0 * sy;
                let row_font = self.fonts.get(Face::Sans, 10, false);
                let mut rows: Vec<Element<'_, Message, R>> = Vec::with_capacity(self.snapshot.terrain_palette.len());
                for item in &self.snapshot.terrain_palette {
                    let is_sel = self.snapshot.selected_terrain == Some(item.id);
                    let border = if is_sel {
                        Border { color: yellow_sel, width: 1.0, radius: 0.0.into() }
                    } else {
                        Border::default()
                    };
                    let row_content: Element<'_, Message, R> = if let Some(ref tf) = row_font {
                        let mut glyphs = Vec::new();
                        let baseline = tf.ascent() as f32 + 1.0;
                        tf.place(item.label.as_str(), 16.0 * sx, baseline, &mut glyphs);
                        tf.text(glyphs, gold).width(Length::Fill).height(Length::Fill).into()
                    } else {
                        container(text(item.label.as_str()).font(font).size(text_sz).color(gold))
                            .padding([0.0, 16.0 * sx])
                            .width(Length::Fill)
                            .height(Length::Fill)
                            .align_y(alignment::Vertical::Center)
                            .into()
                    };
                    let b = button(row_content)
                        .width(Length::Fill)
                        .height(Length::Fixed(row_h))
                        .padding(0)
                        .style(move |_, _| button::Style {
                            background: None,
                            text_color: gold,
                            border,
                            ..button::Style::default()
                        })
                        .on_press(Message::SelectTerrain(item.id));
                    rows.push(b.into());
                }
                let type_rows = container(
                    scrollable(column(rows).spacing(0.0).width(Length::Fill)).direction(hidden_sb).height(Length::Fill),
                )
                .width(Length::Fill)
                .height(Length::Fill)
                .style(move |_| container::Style {
                    background: Some(Background::Color(dark_bg)),
                    border: Border::default(),
                    ..container::Style::default()
                });
                let type_bevel = theme::bevel_frame(
                    row![type_rows, Space::new().width(Length::Fixed(18.0))]
                        .width(Length::Fill)
                        .height(Length::Fill)
                        .into(),
                    2.0,
                    true,
                );
                let list_el = Stack::with_children(vec![
                    type_bevel,
                    theme::place(
                        make_scrollbar(),
                        200.0 * sx - 20.0,
                        2.0,
                        Length::Fixed(19.0),
                        Length::Fixed(81.0 * sy),
                    ),
                ])
                .width(Length::Fill)
                .height(Length::Fill);
                layers.push(place(
                    250.0,
                    636.0,
                    200.0,
                    85.0,
                    ProbeWrap::new("se_terrain_palette", self.snapshot.terrain_type_header.clone(), list_el).into(),
                ));

                // Terrain Color list (`editor_terrain.rs` & `editor_setnx.rs::color_draw`: header x=455, y=621,
                // w=120, h=11; list y=636, h=85; discrete vertical color swatches drawn FIRST, then `0.4` dark
                // overlay `C_BASE_DRAW` drawn ON TOP, then selection frame; 2px sunken bevel + scrollbar)
                layers.push(place(
                    455.0,
                    621.0,
                    120.0,
                    11.0,
                    make_tk_header(self.snapshot.terrain_color_header.as_str(), 120.0),
                ));
                let swatch_area_w = (120.0 * sx - 4.0 - 20.0).max(1.0);
                let mut swatch_rows: Vec<Element<'_, Message, R>> =
                    Vec::with_capacity(self.snapshot.terrain_color_ramps.len());
                for ramp in &self.snapshot.terrain_color_ramps {
                    let colors = ramp.len();
                    if colors == 0 {
                        swatch_rows.push(Space::new().width(Length::Fill).height(Length::Fixed(row_h)).into());
                        continue;
                    }
                    let col_w = ((swatch_area_w / colors as f32) as u32).max(1) as f32;
                    let mut cells: Vec<Element<'_, Message, R>> = Vec::with_capacity(colors);
                    for c in ramp {
                        let rgb = Color::from_rgb(c[0].clamp(0.0, 1.0), c[1].clamp(0.0, 1.0), c[2].clamp(0.0, 1.0));
                        cells.push(
                            container(Space::new().width(Length::Fill).height(Length::Fill))
                                .width(Length::Fixed(col_w))
                                .height(Length::Fixed(row_h))
                                .style(move |_| container::Style {
                                    background: Some(Background::Color(rgb)),
                                    border: Border::default(),
                                    ..container::Style::default()
                                })
                                .into(),
                        );
                    }
                    swatch_rows.push(row(cells).spacing(0.0).width(Length::Fill).height(Length::Fixed(row_h)).into());
                }
                let mut color_stack: Vec<Element<'_, Message, R>> = vec![
                    scrollable(column(swatch_rows).spacing(0.0).width(Length::Fill))
                        .direction(hidden_sb)
                        .height(Length::Fill)
                        .into(),
                    // `C_BASE_DRAW` 0.4 dark overlay ON TOP of the color swatches (~0.6x brightness)
                    container(Space::new().width(Length::Fill).height(Length::Fill))
                        .width(Length::Fill)
                        .height(Length::Fill)
                        .style(move |_| container::Style {
                            background: Some(Background::Color(dark_bg)),
                            border: Border::default(),
                            ..container::Style::default()
                        })
                        .into(),
                ];
                if let Some(sel_idx) = self.snapshot.selected_terrain_color {
                    let sel_y = sel_idx as f32 * row_h;
                    if sel_y < 81.0 * sy {
                        let sel_frame = container(Space::new().width(Length::Fill).height(Length::Fill))
                            .width(Length::Fill)
                            .height(Length::Fill)
                            .style(move |_| container::Style {
                                background: None,
                                border: Border { color: yellow_sel, width: 1.0, radius: 0.0.into() },
                                ..container::Style::default()
                            });
                        color_stack.push(theme::place(sel_frame, 0.0, sel_y, Length::Fill, Length::Fixed(row_h)));
                    }
                }
                let color_inner = Stack::with_children(color_stack).width(Length::Fill).height(Length::Fill);
                let color_bevel = theme::bevel_frame(
                    row![color_inner, Space::new().width(Length::Fixed(18.0))]
                        .width(Length::Fill)
                        .height(Length::Fill)
                        .into(),
                    2.0,
                    true,
                );
                let color_box = Stack::with_children(vec![
                    color_bevel,
                    theme::place(
                        make_scrollbar(),
                        120.0 * sx - 20.0,
                        2.0,
                        Length::Fixed(19.0),
                        Length::Fixed(81.0 * sy),
                    ),
                ])
                .width(Length::Fill)
                .height(Length::Fill)
                .into();
                layers.push(place(455.0, 636.0, 120.0, 85.0, color_box));

                // Terrain texture preview box (`editor_terrain.rs`: x = r[2] + 10 = 584, y = 647, 64x64)
                let preview = container(Space::new().width(Length::Fill).height(Length::Fill))
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .style(|_| container::Style {
                        background: Some(Background::Color(Color::from_rgb8(115, 130, 110))),
                        border: Border::default(),
                        ..container::Style::default()
                    });
                layers.push(place(584.0, 647.0, 64.0, 64.0, preview.into()));
            }
            EditorTab::Elevation => {
                self.push_brush_group::<R>(layers, sx, sy, font, text_sz);
                let mut tool_btns: Vec<Element<'_, Message, R>> = Vec::with_capacity(ElevationTool::ALL.len());
                for (i, tool) in ElevationTool::ALL.into_iter().enumerate() {
                    let active = self.snapshot.elevation_tool == tool;
                    tool_btns.push(
                        container(
                            FlatButton::new(
                                self.flat_skin(sy, active),
                                tool.probe_key(),
                                self.snapshot.elevation_tool_labels[i].as_str(),
                            )
                            .on_press(Message::SelectElevationTool(tool)),
                        )
                        .width(Length::Fill)
                        .height(Length::Fixed(22.0 * sy))
                        .into(),
                    );
                }
                layers.push(place(115.0, 621.0, 260.0, 24.0, row(tool_btns).spacing(4.0 * sx).into()));
                layers.push(place(
                    115.0,
                    650.0,
                    360.0,
                    78.0,
                    PropertyGrid::new(
                        self.widget_skin(sy),
                        "se_elevation_props",
                        &self.snapshot.elevation_props,
                        Message::PropertyChanged,
                    )
                    .view::<R>(),
                ));
            }
            EditorTab::Units | EditorTab::Groups => {
                let mut rows: Vec<Element<'_, Message, R>> = Vec::with_capacity(self.snapshot.unit_palette.len());
                for item in &self.snapshot.unit_palette {
                    let is_sel = self.snapshot.selected_unit == Some(item.id);
                    let fg = if is_sel { Color::from_rgb8(255, 240, 140) } else { Color::WHITE };
                    let b = button(text(item.label.as_str()).font(font).size(text_sz).color(fg))
                        .width(Length::Fill)
                        .padding([1.0 * sy, 4.0 * sx])
                        .on_press(Message::SelectUnit(item.id));
                    rows.push(b.into());
                }
                let unit_list = container(scrollable(column(rows).width(Length::Fill)).height(Length::Fill))
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .style(|_| container::Style {
                        background: Some(Background::Color(Color::from_rgba(0.0, 0.0, 0.0, 0.45))),
                        border: Border { color: theme::CONTROL_BORDER_COLOR, width: 1.0, radius: 0.0.into() },
                        ..container::Style::default()
                    });
                layers.push(place(
                    10.0,
                    618.0,
                    280.0,
                    110.0,
                    ProbeWrap::new("se_unit_palette", "Units", unit_list).into(),
                ));
                layers.push(place(
                    300.0,
                    618.0,
                    360.0,
                    110.0,
                    PropertyGrid::new(
                        self.widget_skin(sy),
                        "se_unit_props",
                        &self.snapshot.unit_props,
                        Message::PropertyChanged,
                    )
                    .view::<R>(),
                ));
            }
            EditorTab::Triggers | EditorTab::Areas => {
                let wskin = self.widget_skin(sy);
                layers.push(place(
                    10.0,
                    618.0,
                    340.0,
                    110.0,
                    TreeView::new(
                        wskin.clone(),
                        "se_trigger_tree",
                        &self.snapshot.trigger_tree,
                        self.snapshot.selected_tree_node,
                        Message::TreeSelect,
                        Message::TreeToggle,
                    )
                    .view::<R>(),
                ));
                layers.push(place(
                    360.0,
                    618.0,
                    380.0,
                    110.0,
                    PropertyGrid::new(
                        wskin,
                        "se_trigger_props",
                        &self.snapshot.trigger_props,
                        Message::PropertyChanged,
                    )
                    .view::<R>(),
                ));
            }
            EditorTab::Players | EditorTab::Instructions => {
                let props = if self.snapshot.active_tab == EditorTab::Players {
                    &self.snapshot.player_props
                } else {
                    &self.snapshot.instruction_props
                };
                layers.push(place(
                    10.0,
                    618.0,
                    420.0,
                    110.0,
                    PropertyGrid::new(self.widget_skin(sy), "se_player_props", props, Message::PropertyChanged)
                        .view::<R>(),
                ));
            }
        }
    }

    fn push_brush_group<'a, R: UiRenderer + 'static>(
        &'a self,
        layers: &mut Vec<Element<'a, Message, R>>,
        sx: f32,
        sy: f32,
        font: iced_core::Font,
        text_sz: f32,
    ) {
        const BRUSH_KEYS: [&str; 5] =
            ["se_brush_tiny", "se_brush_small", "se_brush_medium", "se_brush_large", "se_brush_huge"];
        let radio_on = &self.assets.chrome.controls.radio.checked;
        let radio_off = &self.assets.chrome.controls.radio.unchecked;
        let gold = Color::from_rgb8(255, 248, 32);
        let dark_bg = Color::from_rgba(0.0, 0.0, 0.0, 0.40);
        let text_layout =
            TextLayout { fonts: &self.fonts, window_height: sy * DESIGN.height, designed_height: DESIGN.height };
        let small_font = ControlFont::tahoma(10, false, FontScale::Table);

        let hdr_rect = Rectangle { x: 0.0, y: 0.0, width: 100.0 * sx, height: 11.0 * sy };
        let hdr_inner: Element<'_, Message, R> = if let Some(placed) = text_layout.label(
            self.snapshot.brush_size_header.as_str(),
            hdr_rect,
            small_font,
            0.0,
            Align::Center,
            false,
            gold,
        ) {
            placed.width(Length::Fill).height(Length::Fill).into()
        } else {
            text(self.snapshot.brush_size_header.as_str()).font(font).size(text_sz).color(gold).into()
        };
        let hdr = container(hdr_inner)
            .width(Length::Fill)
            .height(Length::Fill)
            .align_x(alignment::Horizontal::Center)
            .align_y(alignment::Vertical::Center)
            .style(move |_| container::Style {
                background: Some(Background::Color(dark_bg)),
                ..container::Style::default()
            });
        layers.push(place_rect(Rectangle { x: 5.0 * sx, y: 616.0 * sy, width: 100.0 * sx, height: 11.0 * sy }, hdr));

        for (idx, &key) in BRUSH_KEYS.iter().enumerate() {
            let label = self.snapshot.brush_size_labels[idx].as_str();
            let active = self.snapshot.brush_size == idx;
            let icon = if active { radio_on } else { radio_off };
            let r_rect = Rectangle { x: 0.0, y: 0.0, width: 100.0 * sx, height: 20.0 * sy };
            // `editor_setnx.rs`: brush radios set `0.4` dark background on the full 100x20 control (behind the icon too).
            let bg_row = container(
                row![
                    image::Image::new(icon.clone())
                        .width(Length::Fixed(20.0 * sx))
                        .height(Length::Fixed(20.0 * sy))
                        .content_fit(ContentFit::Fill),
                    Space::new().width(Length::Fill).height(Length::Fill),
                ]
                .width(Length::Fill)
                .height(Length::Fill),
            )
            .width(Length::Fill)
            .height(Length::Fill)
            .style(move |_| container::Style {
                background: Some(Background::Color(dark_bg)),
                border: Border::default(),
                ..container::Style::default()
            });
            let content: Element<'_, Message, R> =
                if let Some(placed) = text_layout.toggle(label, r_rect, small_font, 0.0, false, gold) {
                    Stack::with_children(vec![bg_row.into(), placed.width(Length::Fill).height(Length::Fill).into()])
                        .width(Length::Fill)
                        .height(Length::Fill)
                        .into()
                } else {
                    row![
                        image::Image::new(icon.clone())
                            .width(Length::Fixed(20.0 * sx))
                            .height(Length::Fixed(20.0 * sy))
                            .content_fit(ContentFit::Fill),
                        container(text(label).font(font).size(text_sz).color(gold))
                            .width(Length::Fill)
                            .height(Length::Fill)
                            .align_y(alignment::Vertical::Center)
                            .padding([0.0, 3.0 * sx])
                            .style(move |_| container::Style {
                                background: Some(Background::Color(dark_bg)),
                                border: Border::default(),
                                ..container::Style::default()
                            }),
                    ]
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .into()
                };
            let btn = button(content)
                .padding(0)
                .width(Length::Fill)
                .height(Length::Fill)
                .style(|_, _| button::Style { background: None, border: Border::default(), ..button::Style::default() })
                .on_press(Message::SelectBrushSize(idx));
            layers.push(place_rect(
                Rectangle { x: 5.0 * sx, y: (627.0 + idx as f32 * 20.0) * sy, width: 100.0 * sx, height: 20.0 * sy },
                ProbeWrap::new(key, label.to_string(), btn),
            ));
        }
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
