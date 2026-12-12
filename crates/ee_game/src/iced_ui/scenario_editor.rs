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
//! The shell reads snapshots from [`ScenarioEditorHost`] and submits actions through the editor bridge.

pub(crate) mod map;
pub(crate) mod terrain_scroll;

use crate::screens::editor_form::MINIMAP_SIZE;
use ee_iced::{
    toggle_tree_node, EditorWidgetSkin, Element, FlatButton, FlatButtonSkin, HudMinimap, PaletteItem, ProbeWrap,
    PropertyChange, PropertyGrid, PropertyRow, PropertyValue, Rgba, TreeNode, TreeView, UiRenderer,
};
use iced_core::{alignment, Background, Border, Color, ContentFit, Length, Point, Rectangle, Size};
use iced_widget::{button, column, container, image, row, text, Space, Stack};

use super::editor_subscreens::scroll::{self as list_scroll, BarArt, ListScroll, ListScrollCall};
use super::editor_subscreens::{self, help::HelpPopup, slider::EditorSliderInput, ComboSnapshot};
use super::editor_triggers::{DetailControl, DetailControlKind};
use super::hud::{is_point_in_rects, MinimapSnapshot};
use super::theme::{self, DESIGN};
use super::toolkit_text::{Align, ControlFont, FontCache, TextLayout};
use crate::gamecpp::startup::{FONT_U531930, FONT_U531934};
use crate::screens::editor_form::{EDITOR_TABS, TOOLBAR_BUTTONS};
use crate::screens::editor_map::MapMode;
use crate::screens::editor_unit::{UnitFilter, UnitFilters, UnitPalette, EE_SCREENS_SEUN_IDS_SORT};
use crate::screens::scenario_editor::{
    EE_SCREENS_SE_EXIT_SCENARIO, EE_SCREENS_SE_HOME_ROTATION, EE_SCREENS_SE_LOAD_SCENARIO, EE_SCREENS_SE_NEW_PLAYER,
    EE_SCREENS_SE_OPEN_CIV_BUILDER, EE_SCREENS_SE_SAVE_SCENARIO, EE_SCREENS_SE_TEST_SCENARIO,
};

/// The scenario editor's form id (`ui_make.rs`: `EEUIFScenarioEditor` is constructed with `u32::MAX`).
pub const FORM_SCENARIO_EDITOR: u32 = u32::MAX;

// Toolkit control IDs on `EEUIFScenarioEditor` (`editor_form.rs`, `editor_brush.rs`, `editor_elevation.rs`,
// `editor_terrain.rs`, `editor_map.rs`, `editor_unit.rs`, `editor_tscreen.rs`).
pub const CTL_HIDE_UI_CHECKBOX: u32 = crate::screens::editor_form::HIDE_UI;
pub const CTL_TAB_BASE: u32 = crate::screens::editor_form::TAB_BASE;

/// Whether the editor's game view covers its panels (Hide UI), from the Hide UI check box: a sub-screen's `Enter`
/// shows the box checked (the panels shown) and its `Leave` hides the box (`editor_trigx.rs` `sets_view`, the box made
/// hidden and checked in `editor_sefmx.rs`); unchecking it hides the panels. A hidden box hides nothing, whatever its
/// check. Both editor screens (this one and `editor_triggers`) read it here, from the same two control states.
pub(crate) fn ui_hidden(box_visible: bool, box_checked: bool) -> bool {
    box_visible && !box_checked
}
use crate::screens::editor_brush::BrushRow;
pub const CTL_BRUSH_BASE: u32 = BrushRow::FIRST_ID;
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
pub const CTL_ELEV_TITLE: u32 = 0x98;
pub const CTL_ELEV_STRENGTH_TITLE: u32 = 0x99;
pub const CTL_ELEV_SLIDER: u32 = 0x9d;
pub const CTL_ELEV_STRENGTH_SLIDER: u32 = 0xa2;
pub const CTL_ELEV_STRENGTH_LABEL: u32 = 0x9f;
pub const CTL_ELEV_CLIFF_PATHS: u32 = 0xa0;
pub const CTL_TERRAIN_PAINT: u32 = 0xc8;
pub const CTL_TERRAIN_BULLDOZER: u32 = 0xca;
pub const CTL_TERRAIN_TYPE_LABEL: u32 = 0xcb;
pub const CTL_TERRAIN_TYPE_LIST: u32 = 0xcc;
pub const CTL_TERRAIN_COLOR_LABEL: u32 = 0xce;
pub const CTL_TERRAIN_COLOR_LIST: u32 = 0xcf;
pub const CTL_UNIT_ROTATION: u32 = 0x3f5;

// String table IDs (`editor_map.rs`, `editor_brush.rs`, `editor_terrain.rs`, `editor_elevation.rs`, `editor_unit.rs`).
const IDS_MAP_HEIGHT: u32 = 20001;
const IDS_BLANK: u32 = 20005;
const IDS_RANDOM: u32 = 20006;
const IDS_SEED: u32 = 20007;
const IDS_DEFAULT_TERRAIN: u32 = 20008;
const IDS_CREATE_MAP: u32 = 20012;
const IDS_MAP_WIDTH: u32 = 20013;
const IDS_SE_MAP_TERRAIN: u32 = 20018;
const IDS_SE_MAP_ELEVATION: u32 = 20019;
const IDS_SE_TERRAIN: u32 = 20508;
const IDS_BULLDOZER: u32 = 20510;
const IDS_TERRAIN_TYPE: u32 = 20511;
const IDS_TERRAIN_COLOR: u32 = 20542;
const IDS_ELEVATION_FILE: u32 = 30482;
const IDS_HIDE_UI: u32 = 8538;
pub const CTL_UNIT_LIST: u32 = 0x3f1;
pub const CTL_CARGO_LIST: u32 = 0x3f2;
pub const CTL_TOOLBAR_LOAD: u32 = 10;
pub const CTL_TOOLBAR_SAVE: u32 = 11;
pub const CTL_TOOLBAR_QUICK_LOAD: u32 = crate::screens::editor_form::TOOLBAR_QUICK_LOAD;
pub const CTL_TOOLBAR_QUICK_SAVE: u32 = crate::screens::editor_form::TOOLBAR_QUICK_SAVE;
pub const CTL_TOOLBAR_TEST: u32 = 14;
pub const CTL_TOOLBAR_EXIT: u32 = 15;
pub const CTL_CIV_BUILDER: u32 = 17;
pub const CTL_LOAD_TEXT: u32 = 9;
pub const CTL_HELP_LABEL: u32 = 0x10;
pub const CTL_PLAYER_COMBO: u32 = 0x149;

/// The map tab's controls (`editor_map.rs` `kSEMap*`), in panel drawing order: the radios
/// choose which (a blank map: size and default terrain; a random one: its size and style; an elevation file: the
/// file, the seed and the four depth boxes).
pub const MAP_TAB_CONTROLS: [(u32, DetailControlKind); 25] = [
    (0x66, DetailControlKind::Label),
    (0x67, DetailControlKind::Label),
    (0x64, DetailControlKind::Label),
    (0x68, DetailControlKind::Label),
    (0x73, DetailControlKind::Label),
    (0x74, DetailControlKind::Label),
    (0x7b, DetailControlKind::Label),
    (0x7a, DetailControlKind::Label),
    (0x77, DetailControlKind::Label),
    (0x76, DetailControlKind::Label),
    (0x71, DetailControlKind::Label),
    (CTL_MAP_WIDTH, DetailControlKind::Combo),
    (CTL_MAP_HEIGHT, DetailControlKind::Combo),
    (CTL_MAP_DEFAULT_TERRAIN, DetailControlKind::Combo),
    (CTL_MAP_STYLE, DetailControlKind::Combo),
    (0x72, DetailControlKind::Combo),
    (CTL_MAP_ELEVATION_FILE, DetailControlKind::Combo),
    (CTL_MAP_BLANK_RADIO, DetailControlKind::Radio),
    (CTL_MAP_RANDOM_RADIO, DetailControlKind::Radio),
    (CTL_MAP_SEED_RADIO, DetailControlKind::Radio),
    (0x70, DetailControlKind::Edit),
    (0x7c, DetailControlKind::Edit),
    (0x7d, DetailControlKind::Edit),
    (0x79, DetailControlKind::Edit),
    (0x78, DetailControlKind::Edit),
];
/// The map tab's combo boxes' list limit (`editor_map.rs` `combo`: 0x180 pixels).
const MAP_LIST_MAX_HEIGHT: f32 = 384.0;
/// The units tab's player combo box (x, y, width at 1024 x 768) and the unit tab's radios.
const PLAYER_COMBO_AT: [f32; 3] = [0.0, 72.0, 140.0];

// Fractional layout rectangles (1024 x 768 design, matching `editor_form.rs`: PANEL = [0, 606, 1023, 767],
// MINI_MAP_SIZE = 169.84 at bottom-right; Hide UI checkbox at (849, 718, 20x20);
// leaving y = 0..606 completely transparent for the 3D world).
pub const RECT_BOTTOM_PANEL: [f32; 4] = [0.0, 606.0 / 768.0, 1.0, 1.0];
pub const RECT_UNIT_LEFT_PANEL: [f32; 4] = [0.0, 0.0, 224.0 / 1024.0, 606.0 / 768.0];
pub const RECT_MINIMAP: [f32; 4] = [(1024.0 - MINIMAP_SIZE) / 1024.0, (768.0 - MINIMAP_SIZE) / 768.0, 1.0, 1.0];
pub const RECT_HIDE_UI_CHECKBOX: [f32; 4] = [849.0 / 1024.0, 718.0 / 768.0, 869.0 / 1024.0, 738.0 / 768.0];

/// Number of brush size presets (`editor_brush.rs`, ids 2..=6).
pub const BRUSH_SIZE_COUNT: usize = BrushRow::PRESETS as usize;

use crate::screens::editor_elevation::ElevationRow;
pub use crate::screens::editor_elevation::ElevationTool;

impl ElevationTool {
    pub const fn probe_key(self) -> &'static str {
        match self {
            ElevationTool::Hills => "se_elev_hills",
            ElevationTool::Cliffs => "se_elev_cliffs",
            ElevationTool::CliffPaths => "se_elev_cliff_paths",
        }
    }
}

pub use crate::screens::editor_terrain::TerrainPaintMode;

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

/// What a toolbar button does on the toolkit: a screen event or a control's `ButtonUp`.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ToolbarCall {
    Event(u32),
    Control(u32),
}

/// The toolbar button `act`'s call (`editor_form.rs` `TOOLBAR_BUTTONS`): the same on every tab, the full-view and
/// trigger tabs' included (the buttons are the editor form's own).
pub const fn toolbar_call(act: ToolbarAction) -> ToolbarCall {
    match act {
        ToolbarAction::HomeCamera => ToolbarCall::Event(EE_SCREENS_SE_HOME_ROTATION),
        ToolbarAction::QuickLoad => ToolbarCall::Control(CTL_TOOLBAR_QUICK_LOAD),
        ToolbarAction::QuickSave => ToolbarCall::Control(CTL_TOOLBAR_QUICK_SAVE),
        ToolbarAction::Load => ToolbarCall::Event(EE_SCREENS_SE_LOAD_SCENARIO),
        ToolbarAction::Save => ToolbarCall::Event(EE_SCREENS_SE_SAVE_SCENARIO),
        ToolbarAction::Test => ToolbarCall::Event(EE_SCREENS_SE_TEST_SCENARIO),
        ToolbarAction::MenuExit => ToolbarCall::Event(EE_SCREENS_SE_EXIT_SCENARIO),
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
    fn map_mode(&mut self) -> MapMode {
        MapMode::from_checked(|control| self.is_checked(control))
    }
    fn is_visible(&mut self, _control: u32) -> bool {
        false
    }
    fn slider_value(&mut self, _control: u32) -> Option<i32> {
        None
    }
    fn unit_status(&mut self) -> std::sync::Arc<crate::screens::editor_unit::status::UnitStatus> {
        Default::default()
    }
    fn cargo(&mut self) -> crate::screens::editor_unit::classes::Cargo {
        Default::default()
    }
    fn unit_filters(&mut self) -> UnitFilters {
        UnitFilters::default()
    }
    fn unit_palette(&mut self) -> UnitPalette {
        UnitPalette::default()
    }
    fn active_tab_index(&mut self) -> usize;
    /// Brush radius in tiles. Toolkit fixtures may expose only checked radio buttons.
    fn brush_size(&mut self) -> usize {
        (0..BRUSH_SIZE_COUNT).find(|&i| self.is_checked(CTL_BRUSH_BASE + i as u32)).unwrap_or(0)
    }
    /// Sorted terrain names and categories (`dbterrain` + `dbterraintype`).
    fn terrain_entries(&mut self) -> Vec<(String, String)> {
        self.list_lines(CTL_TERRAIN_TYPE_LIST).into_iter().map(|name| (name, String::new())).collect()
    }
    fn terrain_thumbnails(&mut self) -> std::sync::Arc<[Option<iced_core::image::Handle>]> {
        Default::default()
    }
    fn terrain_preview(&mut self) -> Option<iced_core::image::Handle> {
        None
    }
    /// Terrain colour ramps (`dbterraincolor`).
    fn terrain_color_ramps(&mut self) -> Vec<Vec<[f32; 3]>> {
        Vec::new()
    }
    fn minimap(&mut self, _rect_w: f32, _rect_h: f32) -> MinimapSnapshot {
        MinimapSnapshot::default()
    }
    fn trigger_entries(&mut self) -> crate::screens::editor_tscreen::TriggerEntries {
        Default::default()
    }
    /// The active map mode's controls with their rectangles, texts, lines and checks.
    fn map_controls(&mut self) -> Vec<DetailControl> {
        Vec::new()
    }
    /// The slider's thumb (the toolkit's thumb rectangle: left, top, right, bottom), if it is a slider.
    fn slider_thumb(&mut self, _control: u32) -> Option<[i32; 4]> {
        None
    }
    /// The editor form's help label as the toolkit shows it (none while hidden).
    fn help_popup(&mut self) -> Option<HelpPopup> {
        None
    }
    /// The units tab's rotation button's step (`mRotation`, 0..7).
    fn unit_rotation(&mut self) -> u32 {
        0
    }
    /// List `control`'s window and its scroll bar's thumb, as the toolkit holds them.
    fn list_scroll(&mut self, _control: u32) -> Option<ListScroll> {
        None
    }
}

/// Immutable snapshot of the Scenario Editor state sent from the UI thread to the graphics thread.
#[derive(Clone, Debug, PartialEq)]
pub struct Snapshot {
    pub active_tab: EditorTab,
    pub ui_hidden: bool,
    pub hide_ui_visible: bool,
    pub hide_ui_label: String,
    pub active_player: usize,
    pub players: Vec<String>,
    pub brush_size: usize,
    pub brush_size_header: String,
    pub brush_size_labels: [String; 5],
    pub map_mode: MapMode,
    pub map_mode_labels: [String; 3],
    pub map_width_label: String,
    pub map_height_label: String,
    pub map_default_terrain_label: String,
    pub map_elevation_file_label: String,
    pub map_create_label: String,
    /// The map tab's shown controls ([`MAP_TAB_CONTROLS`]), read while the tab shows.
    pub map_controls: Vec<DetailControl>,
    pub terrain_mode: TerrainPaintMode,
    pub terrain_mode_labels: [String; 2],
    pub terrain_type_header: String,
    pub terrain_color_header: String,
    pub terrain_palette: Vec<PaletteItem>,
    pub selected_terrain: Option<u32>,
    pub terrain_thumbnails: std::sync::Arc<[Option<iced_core::image::Handle>]>,
    pub terrain_preview: Option<iced_core::image::Handle>,
    pub terrain_color_ramps: Vec<Vec<[f32; 3]>>,
    pub selected_terrain_color: Option<usize>,
    pub elevation_tool: ElevationTool,
    pub elevation_tool_labels: [String; 3],
    pub elevation_title: String,
    pub strength_title: String,
    pub strength_value_text: String,
    pub elevation_slider_value: i32,
    pub elevation_slider_thumb: Option<[i32; 4]>,
    pub elevation_props: Vec<PropertyRow>,
    pub unit_world_label: String,
    pub unit_players_label: String,
    pub unit_filters: UnitFilters,
    pub unit_status: std::sync::Arc<crate::screens::editor_unit::status::UnitStatus>,
    pub armor_title: String,
    pub cargo: crate::screens::editor_unit::classes::Cargo,
    pub cargo_title: String,
    pub cargo_remove: String,
    pub unit_sort_label: String,
    pub unit_sort_labels: [String; 3],
    pub unit_type_mode: UnitPalette,
    /// The rotation button's step (0..7): the straight arrow for an even step, the diagonal for an odd one, turned
    /// by `step / 2` quarter turns.
    pub unit_rotation: u32,
    /// The shown lists' windows and scroll bars (the terrain tab's two, the units tab's), by control id.
    pub list_scroll: std::collections::BTreeMap<u32, ListScroll>,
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
    /// The editor form's help label, while it shows.
    pub help_popup: Option<HelpPopup>,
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

impl Snapshot {
    /// Reads the live Scenario Editor state from `host`. Empty live lists stay empty (no demo/placeholder data).
    pub fn read(host: &mut impl ScenarioEditorHost) -> Self {
        let active_tab = EditorTab::from_form_tab_index(host.active_tab_index());
        let ui_hidden = ui_hidden(host.is_visible(CTL_HIDE_UI_CHECKBOX), host.is_checked(CTL_HIDE_UI_CHECKBOX));
        let hide_ui_visible = host.is_visible(CTL_HIDE_UI_CHECKBOX);
        let hide_ui_label = ctl_or_str(host, CTL_HIDE_UI_CHECKBOX, IDS_HIDE_UI);
        let status_text = host.label_text(CTL_LOAD_TEXT);
        let help_popup = host.help_popup();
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
        let brush_size = host.brush_size();
        let brush_size_header = tr(host, BrushRow::Header.string());
        let brush_size_labels = core::array::from_fn(|i| tr(host, BrushRow::Preset(i as u32).string()));

        let map_mode = host.map_mode();
        let map_mode_labels = [tr(host, IDS_BLANK), tr(host, IDS_RANDOM), tr(host, IDS_SEED)];
        let map_width_label = tr(host, IDS_MAP_WIDTH);
        let map_height_label = tr(host, IDS_MAP_HEIGHT);
        let map_default_terrain_label = tr(host, IDS_DEFAULT_TERRAIN);
        let map_elevation_file_label = tr(host, IDS_ELEVATION_FILE);
        let map_create_label = tr(host, IDS_CREATE_MAP);
        let map_controls = if matches!(active_tab, EditorTab::Map) { host.map_controls() } else { Vec::new() };

        let terrain_mode = if host.is_checked(CTL_TERRAIN_BULLDOZER) {
            TerrainPaintMode::Bulldozer
        } else {
            TerrainPaintMode::Terrain
        };
        let terrain_mode_labels = [tr(host, IDS_SE_TERRAIN), tr(host, IDS_BULLDOZER)];
        let terrain_type_header = tr(host, IDS_TERRAIN_TYPE);
        let terrain_color_header = tr(host, IDS_TERRAIN_COLOR);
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
            tr(host, tool.string_id())
        });
        let elevation_title = {
            let live = host.label_text(CTL_ELEV_TITLE);
            if !live.is_empty() {
                live
            } else {
                let s = host.string(IDS_SE_MAP_TERRAIN);
                if s.is_empty() {
                    "Terrain".into()
                } else {
                    s
                }
            }
        };
        let strength_title = {
            let live = host.label_text(CTL_ELEV_STRENGTH_TITLE);
            if !live.is_empty() {
                live
            } else {
                let s = host.string(IDS_SE_MAP_ELEVATION);
                if s.is_empty() {
                    "Elevation".into()
                } else {
                    s
                }
            }
        };
        let strength_value_text = {
            let live = host.label_text(CTL_ELEV_STRENGTH_LABEL);
            if live.is_empty() {
                "0".into()
            } else {
                live
            }
        };
        let slider = elevation_tool.slider();
        let elevation_slider_value =
            host.slider_value(slider).unwrap_or(elevation_tool.default_value()).clamp(0, elevation_tool.maximum());
        let elevation_slider_thumb = host.slider_thumb(slider);

        let mut unit_label = |id: u32, fallback: &str| {
            let label = host.string(id);
            if label.is_empty() {
                fallback.to_owned()
            } else {
                label
            }
        };
        let unit_world_label = unit_label(UnitFilter::World.string(), "World Player");
        let unit_players_label = unit_label(UnitFilter::Players.string(), "Players");
        let unit_sort_label = unit_label(EE_SCREENS_SEUN_IDS_SORT, "Sort");
        let unit_sort_labels =
            std::array::from_fn(|i| unit_label(UnitFilter::SORTS[i].string(), ["Alpha", "Epoch", "Family"][i]));
        let unit_filters = host.unit_filters();
        let unit_type_mode = host.unit_palette();
        let unit_rotation = host.unit_rotation() & 7;
        let scrolled: &[u32] = match active_tab {
            EditorTab::Terrain => &[CTL_TERRAIN_TYPE_LIST, CTL_TERRAIN_COLOR_LIST],
            EditorTab::Units | EditorTab::Groups => &[CTL_UNIT_LIST],
            _ => &[],
        };
        let list_scroll = scrolled.iter().filter_map(|&c| host.list_scroll(c).map(|l| (c, l))).collect();

        let unit_palette: Vec<PaletteItem> = host
            .list_lines(CTL_UNIT_LIST)
            .into_iter()
            .enumerate()
            .map(|(i, name)| PaletteItem::new(i as u32, "", name))
            .collect();
        let selected_unit = host.list_selection(CTL_UNIT_LIST).filter(|&i| i < unit_palette.len()).map(|i| i as u32);

        let (trigger_tree, selected_tree_node) = if matches!(active_tab, EditorTab::Triggers | EditorTab::Areas) {
            let entries = host.trigger_entries();
            let selected = entries.selected.filter(|&i| (i as usize) < entries.names.len()).map(|i| i + 1);
            let nodes = entries
                .names
                .iter()
                .enumerate()
                .map(|(i, label)| TreeNode::leaf(i as u32 + 1, label.clone()))
                .collect();
            (nodes, selected)
        } else {
            (Vec::new(), None)
        };

        let minimap = host.minimap(MINIMAP_SIZE, MINIMAP_SIZE);

        Self {
            active_tab,
            ui_hidden,
            hide_ui_visible,
            hide_ui_label,
            active_player,
            players,
            brush_size,
            brush_size_header,
            brush_size_labels,
            map_mode,
            map_mode_labels,
            map_width_label,
            map_height_label,
            map_default_terrain_label,
            map_elevation_file_label,
            map_create_label,
            map_controls,
            terrain_mode,
            terrain_mode_labels,
            terrain_type_header,
            terrain_color_header,
            terrain_palette,
            selected_terrain,
            terrain_thumbnails: host.terrain_thumbnails(),
            terrain_preview: host.terrain_preview(),
            terrain_color_ramps,
            selected_terrain_color,
            elevation_tool,
            elevation_tool_labels,
            elevation_title,
            strength_title,
            strength_value_text,
            elevation_slider_value,
            elevation_slider_thumb,
            elevation_props: Vec::new(),
            unit_world_label,
            unit_players_label,
            unit_filters,
            unit_status: host.unit_status(),
            armor_title: host.string(crate::screens::editor_unit::status::ARMOR),
            cargo: host.cargo(),
            cargo_title: host.string(crate::screens::editor_unit::EE_SCREENS_SEUN_IDS_CARGO),
            cargo_remove: host.string(ee_base::string_ids::IDS_SE_REMOVE),
            unit_sort_label,
            unit_sort_labels,
            unit_type_mode,
            unit_rotation,
            list_scroll,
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
            help_popup,
            help_text,
            minimap,
        }
    }
}

/// Shared Scenario Editor chrome textures (`scenpart.png`, `se buttons.png` sprites, and `uicontrols.png`).
#[derive(Clone, Debug)]
pub struct EditorChromeAssets {
    unit_art: super::hud::UnitArt,
    pub panel_bg: iced_core::image::Handle,
    pub unit_panel_bg: iced_core::image::Handle,
    /// `(normal, pressed)` 32x32 sprites for the 7 `EDITOR_TABS` + Civ Builder (index 7).
    pub tab_icons: [(iced_core::image::Handle, iced_core::image::Handle); 8],
    /// `(normal, pressed)` 32x32 sprites for the 6 `TOOLBAR_BUTTONS`.
    pub toolbar_icons: [(iced_core::image::Handle, iced_core::image::Handle); 6],
    /// `(normal, pressed)` 37x25 sprites for the 6 Units-tab palette buttons in palette order.
    pub unit_type_icons: [(iced_core::image::Handle, iced_core::image::Handle); 6],
    /// 50x50 straight rotation arrow (`0..50, 0..50` of `se buttons.png`).
    pub rotation_arrow: iced_core::image::Handle,
    /// 50x50 diagonal rotation arrow (`100..150, 0..50`), shown for an odd rotation.
    pub rotation_diagonal: iced_core::image::Handle,
    pub scroll_up: iced_core::image::Handle,
    pub scroll_up_normal: iced_core::image::Handle,
    pub scroll_down: iced_core::image::Handle,
    pub scroll_down_normal: iced_core::image::Handle,
    pub scroll_thumb: iced_core::image::Handle,
    pub alpha_sort: iced_core::image::Handle,
    /// The Players options page's diplomacy buttons' `(normal, pressed)` 23 x 23 sprites, allies then enemies
    /// (`editor_seplx::diplomacy_load`: from (0, 230) and (46, 230) of `se buttons.png`, the pressed one right of
    /// the normal).
    pub diplomacy: [(iced_core::image::Handle, iced_core::image::Handle); 2],
    pub controls: theme::ControlSkins,
}

impl EditorChromeAssets {
    /// Cuts `se buttons.png` sprites at the exact coordinates from `editor_form.rs`.
    pub fn from_textures(panel_rgba: &Rgba, buttons_rgba: &Rgba, controls_sheet: &Rgba) -> Self {
        Self::from_textures_with_unit_bg(panel_rgba, None, buttons_rgba, controls_sheet)
    }

    pub fn from_textures_with_unit_bg(
        panel_rgba: &Rgba,
        unit_panel_rgba: Option<&Rgba>,
        buttons_rgba: &Rgba,
        controls_sheet: &Rgba,
    ) -> Self {
        let s = if buttons_rgba.width >= 256 && buttons_rgba.width.is_multiple_of(256) {
            buttons_rgba.width / 256
        } else {
            1
        };
        let cut_wh = |x: u32, y: u32, w: u32, h: u32| {
            let x0 = (x * s).min(buttons_rgba.width.saturating_sub(1));
            let y0 = (y * s).min(buttons_rgba.height.saturating_sub(1));
            let x1 = ((x + w) * s).min(buttons_rgba.width);
            let y1 = ((y + h) * s).min(buttons_rgba.height);
            buttons_rgba.cut(x0..x1, y0..y1).handle()
        };
        let cut32 = |x: u32, y: u32| cut_wh(x, y, 32, 32);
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
        const UNIT_TYPE_CELLS: [(u32, u32, u32, u32); 6] = [
            (0, 146, 37, 146),
            (74, 146, 111, 146),
            (148, 146, 185, 146),
            (0, 171, 37, 171),
            (74, 171, 111, 171),
            (148, 171, 185, 171),
        ];
        let unit_type_icons: [(iced_core::image::Handle, iced_core::image::Handle); 6] = core::array::from_fn(|i| {
            let (nx, ny, px, py) = UNIT_TYPE_CELLS[i];
            (cut_wh(nx, ny, 37, 25), cut_wh(px, py, 37, 25))
        });
        let rotation_arrow = cut_wh(0, 0, 50, 50);
        let rotation_diagonal = cut_wh(100, 0, 50, 50);
        let diplomacy =
            core::array::from_fn(|i| (cut_wh(46 * i as u32, 230, 23, 23), cut_wh(46 * i as u32 + 23, 230, 23, 23)));

        let panel_bg = if panel_rgba.width >= 256 && panel_rgba.height >= 162 {
            let tiled =
                Rgba::tiles(&[panel_rgba.clone(), panel_rgba.clone(), panel_rgba.clone(), panel_rgba.clone()], 4);
            tiled.cut(0..1024, 0..162).handle()
        } else {
            panel_rgba.handle()
        };
        let unit_panel_bg = match unit_panel_rgba {
            Some(u) if u.width >= 224 && u.height >= 256 => {
                // `scenunit.png` is 256x256 tiled vertically at 255px stride to cover 224x606.
                let tile = u.cut(0..224, 0..255);
                let tiled = Rgba::tiles(&[tile.clone(), tile.clone(), tile], 1);
                tiled.cut(0..224, 0..606.min(tiled.height)).handle()
            }
            Some(u) => u.handle(),
            None => panel_bg.clone(),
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
            unit_panel_bg,
            tab_icons: tab_icons.try_into().expect("8 tab icons"),
            toolbar_icons: toolbar_icons.try_into().expect("6 toolbar icons"),
            unit_art: Default::default(),
            unit_type_icons,
            rotation_arrow,
            rotation_diagonal,
            scroll_up,
            scroll_up_normal,
            scroll_down,
            scroll_down_normal,
            scroll_thumb,
            alpha_sort,
            diplomacy,
            controls: theme::control_skins(controls_sheet),
        }
    }

    pub fn load() -> Result<Self, String> {
        let panel_rgba = theme::texture("scenpart")?;
        let unit_panel_rgba = theme::texture("scenunit").ok();
        let buttons_rgba = theme::texture("se buttons")?;
        let controls_sheet = theme::texture(theme::UI_CONTROLS_TEXTURE)?;
        let mut assets =
            Self::from_textures_with_unit_bg(&panel_rgba, unit_panel_rgba.as_ref(), &buttons_rgba, &controls_sheet);
        assets.unit_art = super::hud::UnitArt::load();
        Ok(assets)
    }
}

/// Renders the Scenario Editor bottom-left 7 tab icons + Civ Builder icon and bottom-right 6 toolbar icons. On a
/// wide window the toolkit keeps the editor's controls at their 1024-pixel places (the menus run at 768 lines with
/// the window's aspect; issue #8), so the strip's x scales as its y does, not with the window's width: the Players
/// tab stays at x 220 on a 1226 x 768 window. A window narrower than 4:3 squeezes the form's x ([`editor_x_scale`]).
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

    let sx = editor_x_scale(sx, sy);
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
    let civ_rect = Rectangle {
        x: crate::screens::editor_form::CIV_LEFT as f32 * sx,
        y: 735.0 * sy,
        width: 32.0 * sx,
        height: 32.0 * sy,
    };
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

/// The x scale of the editor's toolkit-placed controls on a window `sx` x `sy` times 1024 x 768: the height's
/// scale (they keep their 1024-pixel places on a wide window), or the width's on a window narrower than 4:3.
pub fn editor_x_scale(sx: f32, sy: f32) -> f32 {
    sx.min(sy)
}

/// The editor minimap keeps its design width on wide windows. Pass its actual
/// fraction of the window along with each event so the camera uses the same bounds.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct EditorMinimapInput {
    pub event: ee_iced::MinimapEvent,
    pub size_fraction: (f32, f32),
}

/// Renders the bottom-right editor minimap (`854.16..1024, 598.16..768`) using the live [`HudMinimap`] widget
/// (zero-readback GPU texture + camera viewport trapezoid under wgpu, or CPU pixel fallback).
pub fn view_editor_minimap<'a, M: 'a, R: UiRenderer + 'static>(
    size: Size,
    minimap: &MinimapSnapshot,
    flare: Option<ee_iced::hud_widgets::MinimapFlare>,
    on_event: impl Fn(EditorMinimapInput) -> M + 'a,
) -> Element<'a, M, R> {
    let rect = editor_rect(RECT_MINIMAP, size);
    let handle = minimap.source.to_handle();
    use crate::screens::editor_form::MINIMAP_BORDER;
    let mut mm = HudMinimap::new(handle, minimap.camera_lines, minimap.show_camera_lines).flare(flare).on_event(
        move |mut event| {
            // HudMinimap reports points inside the bevel. The shared minimap transform
            // expects coordinates relative to the outer rectangle, including the border.
            let outer = |v: f32, span: f32| (MINIMAP_BORDER + v * (span - 2.0 * MINIMAP_BORDER)) / span;
            event.u = outer(event.u, rect.width);
            event.v = outer(event.v, rect.height);
            on_event(EditorMinimapInput { event, size_fraction: (rect.width / size.width, rect.height / size.height) })
        },
    );
    if let Some((view, revision)) = minimap.source.gpu_view() {
        mm = mm.gpu_texture(view.clone(), revision);
    }
    place_rect(rect, theme::bevel_frame(mm.into(), MINIMAP_BORDER, true))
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
#[derive(Clone, Debug, PartialEq)]
pub enum Action {
    Minimap(EditorMinimapInput),
    /// Dispatch a scenario editor screen event through `screens::scenario_editor_ffi::dispatch`.
    ScenarioEvent(u32),
    ShowTriggerTab(super::editor_triggers::TriggerSubScreen),
    SelectElevationTool(ElevationTool),
    SelectUnitPalette(UnitPalette),
    SelectUnitFilter(UnitFilter),
    /// Select a zero-based entry on the current trigger page.
    ChooseEntry(u32),
    /// Activate a toolbar command, map or terrain mode, or brush preset.
    TriggerControl(u32),
    /// Pick a unit class, terrain type or terrain colour.
    SelectListLine {
        control: u32,
        line: u32,
    },
    /// Select the active editing player (fires `EE_SCREENS_SE_NEW_PLAYER`).
    SelectPlayer(usize),
    /// Select an editing player or a map option.
    CommitComboLine {
        control: u32,
        line: usize,
    },
    /// Update a map text field.
    SetEditText {
        control: u32,
        text: String,
    },
    /// Drag the elevation slider in design coordinates.
    SliderDragTo {
        control: u32,
        x: i32,
        y: i32,
    },
    /// Release the elevation slider in design coordinates.
    SliderReleaseAt {
        control: u32,
        x: i32,
        y: i32,
    },
    /// The rotation button stepped as a left (1) or right (-1) click does.
    RotateStep(i32),
    /// Scroll the visible unit or terrain list.
    ListScroll(ListScrollCall),
    RemoveCargo,
    /// The toolkit form's mouse location set to the design point (`UIForm::UpdateMouseLocation`).
    PointerAt {
        x: i32,
        y: i32,
    },
}

/// Messages produced by the Scenario Editor widgets.
#[derive(Clone, Debug, PartialEq)]
pub enum Message {
    Minimap(EditorMinimapInput),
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
    SelectUnitPalette(UnitPalette),
    SelectUnitFilter(UnitFilter),
    SelectUnit(u32),
    SelectCargo(usize),
    UnitCategory(Option<String>),
    UnitFilter(String),
    TreeSelect(u32),
    TreeToggle(u32),
    TriggerAction(u32),
    PropertyChanged(PropertyChange),
    HoverHelp(Option<String>),
    /// A toolkit radio or button clicked (its `ButtonUp`: the map tab's radios and Create Map, the units tab's
    /// owner and sort radios).
    PressControl(u32),
    // Combo boxes (the map tab's, the units tab's player box): open or close a drop-down, a click outside the open
    // one (it only closes it), a line picked
    ToggleCombo(u32),
    CloseCombo,
    SelectComboLine {
        control: u32,
        line: usize,
    },
    /// An edit box's new text (the map tab's seed and depth boxes).
    EditText {
        control: u32,
        text: String,
    },
    SliderDrag {
        control: u32,
        x: i32,
        y: i32,
    },
    SliderRelease {
        control: u32,
        x: i32,
        y: i32,
    },
    /// A terrain colour line clicked.
    SelectTerrainColor(usize),
    /// The rotation button clicked: one step forward (a left click) or back (`back`: a right click).
    Rotate {
        back: bool,
    },
    /// A list's scroll bar or wheel input.
    ListScroll(ListScrollCall),
    RemoveCargo,
    /// The pointer moved to the design point (`x`, `y`): the toolkit form's mouse location, for its controls'
    /// mouse-over and its help label (`UIForm::UpdateMouseLocation`).
    PointerMoved {
        x: i32,
        y: i32,
    },
}

/// `shown` made a click target sending `message`, probed as `key` with `label`.
fn press_el<'a, R: UiRenderer + 'a>(
    key: &'static str,
    label: &str,
    shown: Element<'a, Message, R>,
    message: Message,
) -> Element<'a, Message, R> {
    let b = button(shown)
        .padding(0)
        .width(Length::Fill)
        .height(Length::Fill)
        .style(|_, _| button::Style { background: None, border: Border::default(), ..button::Style::default() })
        .on_press(message);
    ProbeWrap::new(key, label.to_string(), b).into()
}

/// A closed combo box `shown` made a button: a click opens its drop-down (`UIComboBox::MouseLButtonDown`).
fn combo_button_el<'a, R: UiRenderer + 'a>(
    key: &'static str,
    control: u32,
    value: &str,
    shown: Element<'a, Message, R>,
) -> Element<'a, Message, R> {
    press_el(key, value, shown, Message::ToggleCombo(control))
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

/// A fractional rectangle of the editor's 1024 x 768 form placed as the toolkit places the editor's controls: y by the
/// window's height, x by [`editor_x_scale`] (the controls keep their 1024-pixel places on a wide window: the mini
/// map, the hide-UI box and the units tab's left panel stay where they are at 1024 x 768).
pub fn editor_rect(r: [f32; 4], size: Size) -> Rectangle {
    let sy = size.height / DESIGN.height;
    let sx = editor_x_scale(size.width / DESIGN.width, sy);
    Rectangle {
        x: r[0] * DESIGN.width * sx,
        y: r[1] * size.height,
        width: (r[2] - r[0]).max(0.0) * DESIGN.width * sx,
        height: (r[3] - r[1]).max(0.0) * size.height,
    }
}

/// The editor's panel art (`scenpart`) from design row `top`, `rows` rows high, across the window's width: the
/// toolkit's `DrawBackground` tiles its 256-pixel texture from the panel's left edge to the window's right edge
/// (`editor_form::panel`, `UIForm::DrawBackground`), so a wide window repeats the tiles rather than stretching them.
/// [`EditorChromeAssets::panel_bg`] is four tiles (1024 pixels); x scales by [`editor_x_scale`], y by the height.
pub fn view_panel_tiles<'a, M: 'a, R: UiRenderer + 'static>(
    chrome: &'a EditorChromeAssets,
    size: Size,
    top: f32,
    rows: f32,
) -> Element<'a, M, R> {
    let sy = size.height / DESIGN.height;
    let sx = editor_x_scale(size.width / DESIGN.width, sy);
    let strip = DESIGN.width * sx;
    let count = (size.width / strip).ceil().max(1.0) as usize;
    let tiles: Vec<Element<'a, M, R>> = (0..count)
        .map(|_| {
            image::Image::new(chrome.panel_bg.clone())
                .width(Length::Fixed(strip))
                .height(Length::Fixed(162.0 * sy))
                .content_fit(ContentFit::Fill)
                .into()
        })
        .collect();
    let strip_row = iced_widget::Row::with_children(tiles).width(Length::Shrink).height(Length::Fixed(162.0 * sy));
    let panel = container(strip_row).width(Length::Fixed(size.width)).height(Length::Fixed(rows * sy)).clip(true);
    theme::place(panel, 0.0, top * sy, Length::Fixed(size.width), Length::Fixed(rows * sy))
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
    /// The combo box whose drop-down is open (its toolkit control id).
    open_combo: Option<u32>,
}

/// The toolkit's single-line edit box's take of a typed text (`UIEditBox::AddChar`): the map tab's number boxes keep
/// six digits.
pub fn map_edit_filter(control: u32, text: &str) -> Option<String> {
    MAP_TAB_CONTROLS
        .iter()
        .any(|&(id, kind)| id == control && kind == DetailControlKind::Edit)
        .then(|| editor_subscreens::edit_filter(text, 6, true))
}

impl ScenarioEditorScreen {
    /// The scale the screen is drawn at (the frame's physical pixels per logical one): its text's drop shadow
    /// depends on it.
    pub fn set_render_scale(&mut self, scale: f32) {
        self.fonts.set_render_scale(scale);
    }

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
            open_combo: None,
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
        self.snapshot.hide_ui_visible = snapshot.hide_ui_visible;
        self.snapshot.active_player = snapshot.active_player;
        self.snapshot.players = snapshot.players;
        self.snapshot.brush_size = snapshot.brush_size;
        self.snapshot.brush_size_header = snapshot.brush_size_header;
        self.snapshot.brush_size_labels = snapshot.brush_size_labels;
        self.snapshot.map_mode = snapshot.map_mode;
        self.snapshot.map_mode_labels = snapshot.map_mode_labels;
        self.snapshot.map_width_label = snapshot.map_width_label;
        self.snapshot.map_height_label = snapshot.map_height_label;
        self.snapshot.map_default_terrain_label = snapshot.map_default_terrain_label;
        self.snapshot.map_elevation_file_label = snapshot.map_elevation_file_label;
        self.snapshot.map_create_label = snapshot.map_create_label;
        self.snapshot.map_controls = snapshot.map_controls;
        self.snapshot.terrain_mode = snapshot.terrain_mode;
        self.snapshot.terrain_mode_labels = snapshot.terrain_mode_labels;
        self.snapshot.terrain_type_header = snapshot.terrain_type_header;
        self.snapshot.terrain_color_header = snapshot.terrain_color_header;
        self.snapshot.terrain_palette = snapshot.terrain_palette;
        self.snapshot.selected_terrain = snapshot.selected_terrain;
        self.snapshot.terrain_thumbnails = snapshot.terrain_thumbnails;
        self.snapshot.terrain_preview = snapshot.terrain_preview;
        self.snapshot.terrain_color_ramps = snapshot.terrain_color_ramps;
        self.snapshot.selected_terrain_color = snapshot.selected_terrain_color;
        self.snapshot.elevation_tool = snapshot.elevation_tool;
        self.snapshot.elevation_tool_labels = snapshot.elevation_tool_labels;
        self.snapshot.elevation_title = snapshot.elevation_title;
        self.snapshot.strength_title = snapshot.strength_title;
        self.snapshot.strength_value_text = snapshot.strength_value_text;
        self.snapshot.elevation_slider_value = snapshot.elevation_slider_value;
        self.snapshot.elevation_slider_thumb = snapshot.elevation_slider_thumb;
        self.snapshot.unit_world_label = snapshot.unit_world_label;
        self.snapshot.unit_players_label = snapshot.unit_players_label;
        self.snapshot.unit_filters = snapshot.unit_filters;
        self.snapshot.unit_status = snapshot.unit_status;
        self.snapshot.armor_title = snapshot.armor_title;
        self.snapshot.cargo = snapshot.cargo;
        self.snapshot.cargo_title = snapshot.cargo_title;
        self.snapshot.cargo_remove = snapshot.cargo_remove;
        self.snapshot.unit_sort_label = snapshot.unit_sort_label;
        self.snapshot.unit_sort_labels = snapshot.unit_sort_labels;
        self.snapshot.unit_type_mode = snapshot.unit_type_mode;
        self.snapshot.unit_rotation = snapshot.unit_rotation;
        self.snapshot.list_scroll = snapshot.list_scroll;
        self.snapshot.unit_palette = snapshot.unit_palette;
        self.snapshot.selected_unit = snapshot.selected_unit;
        self.snapshot.trigger_tree = snapshot.trigger_tree;
        self.snapshot.selected_tree_node = snapshot.selected_tree_node;
        self.snapshot.status_text = snapshot.status_text;
        self.snapshot.help_popup = snapshot.help_popup;
        self.snapshot.help_text = snapshot.help_text;
        self.snapshot.minimap.refresh(snapshot.minimap);
    }

    /// Logical rectangles occupied by visible Scenario Editor panels, used by `iced_ui::offer` so the center 3D
    /// terrain canvas (`y = 0..606`) passes mouse clicks, drags, and wheel scrolls straight through to the editor world.
    pub fn hit_rects(&self, size: Size) -> Vec<Rectangle> {
        if self.snapshot.ui_hidden {
            vec![editor_rect(RECT_HIDE_UI_CHECKBOX, size)]
        } else if matches!(self.snapshot.active_tab, EditorTab::Units | EditorTab::Groups) {
            vec![
                editor_rect(RECT_UNIT_LEFT_PANEL, size),
                scale_rect(RECT_BOTTOM_PANEL, size),
                editor_rect(RECT_MINIMAP, size),
            ]
        } else {
            vec![scale_rect(RECT_BOTTOM_PANEL, size), editor_rect(RECT_MINIMAP, size)]
        }
    }

    /// The combo box whose drop-down is open, if any.
    pub fn open_combo(&self) -> Option<u32> {
        self.open_combo
    }

    /// The lines and place (x, y, width at 1024 x 768) of combo box `control`'s drop-down on the shown tab.
    fn combo_of(&self, control: u32) -> Option<(ComboSnapshot, [f32; 3], f32)> {
        let s = &self.snapshot;
        if control == CTL_PLAYER_COMBO {
            if !matches!(s.active_tab, EditorTab::Units | EditorTab::Groups) || s.unit_filters.world {
                return None;
            }
            let combo = ComboSnapshot { lines: s.players.clone(), selected: Some(s.active_player) };
            return Some((combo, PLAYER_COMBO_AT, 400.0));
        }
        let c = s.map_controls.iter().find(|c| c.id == control && c.kind == DetailControlKind::Combo)?;
        let combo = ComboSnapshot { lines: c.lines.clone(), selected: c.selected };
        Some((combo, [c.rect[0], c.rect[1], c.rect[2] - c.rect[0]], MAP_LIST_MAX_HEIGHT))
    }

    /// Processes a [`Message`], updates local state, and returns any [`Action`]s for the UI thread.
    pub fn update(&mut self, message: Message) -> Vec<Action> {
        // a drop-down closes on any other message (the toolkit's list closes when the click leaves it)
        if !matches!(
            message,
            Message::ToggleCombo(_) | Message::EditText { .. } | Message::HoverHelp(_) | Message::PointerMoved { .. }
        ) {
            self.open_combo = None;
        }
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
                    actions.push(Action::ShowTriggerTab(super::editor_triggers::TriggerSubScreen::Areas));
                }
                actions
            }
            Message::Toolbar(act) => match toolbar_call(act) {
                ToolbarCall::Event(ev) => vec![Action::ScenarioEvent(ev)],
                ToolbarCall::Control(c) => vec![Action::TriggerControl(c)],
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
                vec![Action::SelectElevationTool(tool)]
            }
            Message::SelectUnitFilter(filter) => {
                filter.select(&mut self.snapshot.unit_filters);
                vec![Action::SelectUnitFilter(filter)]
            }
            Message::SelectUnitPalette(palette) => {
                self.snapshot.unit_type_mode = palette;
                vec![Action::SelectUnitPalette(palette)]
            }
            Message::SelectCargo(line) => {
                let cargo = &mut self.snapshot.cargo;
                if !cargo.shown || line >= cargo.ids.len() {
                    return Vec::new();
                }
                cargo.select(line);
                vec![Action::SelectListLine { control: CTL_CARGO_LIST, line: line as u32 }]
            }
            Message::RemoveCargo => {
                let cargo = &self.snapshot.cargo;
                if cargo.shown && cargo.selected_id().is_some() {
                    vec![Action::RemoveCargo]
                } else {
                    Vec::new()
                }
            }
            Message::SelectUnit(id) => {
                self.snapshot.selected_unit = Some(id);
                vec![Action::SelectListLine { control: CTL_UNIT_LIST, line: id }]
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
                let Some(row) = id.checked_sub(1).filter(|&row| (row as usize) < self.snapshot.trigger_tree.len())
                else {
                    return Vec::new();
                };
                self.snapshot.selected_tree_node = Some(id);
                vec![Action::ChooseEntry(row)]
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
            Message::PressControl(control) => vec![Action::TriggerControl(control)],
            Message::ToggleCombo(control) => {
                self.open_combo = if self.open_combo == Some(control) || self.combo_of(control).is_none() {
                    None
                } else {
                    Some(control)
                };
                Vec::new()
            }
            Message::CloseCombo => Vec::new(),
            Message::SelectComboLine { control, line } => {
                let Some((combo, _, _)) = self.combo_of(control) else {
                    return Vec::new();
                };
                if line >= combo.lines.len() {
                    return Vec::new();
                }
                if control == CTL_PLAYER_COMBO {
                    self.snapshot.active_player = line;
                } else if let Some(c) = self.snapshot.map_controls.iter_mut().find(|c| c.id == control) {
                    c.selected = Some(line);
                    c.text = combo.lines[line].clone();
                }
                vec![Action::CommitComboLine { control, line }]
            }
            Message::EditText { control, text } => {
                let Some(text) = map_edit_filter(control, &text) else {
                    return Vec::new();
                };
                if let Some(c) = self.snapshot.map_controls.iter_mut().find(|c| c.id == control) {
                    c.text = text.clone();
                }
                vec![Action::SetEditText { control, text }]
            }
            Message::SliderDrag { control, x, y } => vec![Action::SliderDragTo { control, x, y }],
            Message::SliderRelease { control, x, y } => vec![Action::SliderReleaseAt { control, x, y }],
            Message::ListScroll(call) => vec![Action::ListScroll(call)],
            Message::Minimap(input) => vec![Action::Minimap(input)],
            Message::PointerMoved { x, y } => vec![Action::PointerAt { x, y }],
            Message::Rotate { back } => {
                let step = if back { -1 } else { 1 };
                self.snapshot.unit_rotation = (self.snapshot.unit_rotation as i32 + step).rem_euclid(8) as u32;
                vec![Action::RotateStep(step)]
            }
            Message::SelectTerrainColor(line) => {
                if line >= self.snapshot.terrain_color_ramps.len() {
                    return Vec::new();
                }
                self.snapshot.selected_terrain_color = Some(line);
                vec![Action::SelectListLine { control: CTL_TERRAIN_COLOR_LIST, line: line as u32 }]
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

    /// Builds the iced view at `size`, matching the original `EEUIFScenarioEditor` bottom parchment panel (`y = 606..768`)
    /// so the upper 3D viewport (`y = 0..606`) stays 100% transparent.
    pub fn view<R: UiRenderer + 'static>(&self, size: Size) -> Element<'_, Message, R> {
        let sy = size.height / DESIGN.height;
        // the toolkit keeps the editor's controls at their 1024-pixel places on a wide window
        let sx = editor_x_scale(size.width / DESIGN.width, sy);

        let hide_rect = editor_rect(RECT_HIDE_UI_CHECKBOX, size);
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

        // 1. Bottom parchment panel (`scenpart.png` tiles at y = 606..768, to the window's right edge)
        layers.push(view_panel_tiles::<Message, R>(&self.assets.chrome, size, 606.0, 162.0));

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

        // 4. Bottom-right minimap (`854.16..1024, 598.16..768`) + Hide-UI corner checkbox (only when visible)
        layers.push(view_editor_minimap::<Message, R>(
            size,
            self.active_minimap(),
            self.snapshot.minimap.flare.clone(),
            Message::Minimap,
        ));
        if self.snapshot.hide_ui_visible {
            layers.push(hide_ui_layer);
        }

        // 5. An open combo box's drop-down over everything; a click anywhere else only closes it
        if let Some((control, (combo, at, max))) = self.open_combo.and_then(|c| self.combo_of(c).map(|o| (c, o))) {
            layers.push(editor_subscreens::dropdown_click_catcher(Message::CloseCombo));
            layers.push(editor_subscreens::toolkit_dropdown(&self.fonts, &combo, at, max, (sx, sy), move |line| {
                Message::SelectComboLine { control, line }
            }));
        }

        // 6. The form's help label over everything (the toolkit's tool tip)
        if let Some(help) = &self.snapshot.help_popup {
            layers.push(help.view::<Message, R>(&self.fonts, (sx, sy)));
        }

        let stack = Stack::with_children(layers).width(Length::Fill).height(Length::Fill);
        editor_subscreens::pointer_layer(stack.into(), (sx, sy), |x, y| Message::PointerMoved { x, y })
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

        // the toolkit's closed combo box: its bevelled box and the 19-pixel arrow (as the Players tab's)
        let make_combo = |value: &'a str| -> Element<'a, Message, R> {
            let line = container(text(value).font(font).size(text_sz).color(gold))
                .width(Length::Fill)
                .height(Length::Fill)
                .align_y(alignment::Vertical::Center)
                .padding([0.0, 1.0 * sx]);
            editor_subscreens::closed_combo(line.into(), dark_bg, arrow, (sx, sy))
        };

        // a white-on-black box (`editor_map.rs` `number_box`: background 1.0, white text)
        let make_white_box = |value: &'a str| -> Element<'a, Message, R> {
            container(text(value).font(font).size(text_sz).color(Color::WHITE))
                .width(Length::Fill)
                .height(Length::Fill)
                .align_y(alignment::Vertical::Center)
                .padding([0.0, 3.0 * sx])
                .style(|_| container::Style {
                    background: Some(Background::Color(Color::BLACK)),
                    border: Border::default(),
                    ..container::Style::default()
                })
                .into()
        };

        match self.snapshot.active_tab {
            EditorTab::Map | EditorTab::Tech => {
                // the tab's controls where and while the toolkit shows them (`editor_map.rs`; the radios switch
                // which): labels, combo boxes, the three radios, the number boxes and Create Map
                for c in &self.snapshot.map_controls {
                    let [l, t, r, b] = c.rect;
                    let (w, h) = (r - l, b - t);
                    let el: Element<'a, Message, R> = match c.kind {
                        DetailControlKind::Label if c.id == 0x71 => make_white_box(c.text.as_str()),
                        DetailControlKind::Label => make_header(c.text.as_str()),
                        DetailControlKind::Combo => {
                            combo_button_el("se_map_combo", c.id, c.text.as_str(), make_combo(c.text.as_str()))
                        }
                        DetailControlKind::Radio => {
                            let mode = self.snapshot.map_mode.radio_control();
                            let icon = if c.id == mode { radio_on } else { radio_off };
                            let lbl = container(text(c.text.as_str()).font(font).size(text_sz).color(gold))
                                .width(Length::Fill)
                                .height(Length::Fill)
                                .align_y(alignment::Vertical::Center)
                                .padding([0.0, 3.0 * sx])
                                .style(move |_| container::Style {
                                    background: Some(Background::Color(dark_bg)),
                                    border: Border::default(),
                                    ..container::Style::default()
                                });
                            let shown = Stack::with_children(vec![
                                theme::place(
                                    image::Image::new(icon.clone()).content_fit(ContentFit::Fill),
                                    0.0,
                                    2.0 * sy,
                                    Length::Fixed(16.0 * sx),
                                    Length::Fixed(16.0 * sy),
                                ),
                                theme::place(lbl, 20.0 * sx, 0.0, Length::Fixed(80.0 * sx), Length::Fixed(19.0 * sy)),
                            ])
                            .width(Length::Fill)
                            .height(Length::Fill)
                            .into();
                            press_el("se_map_radio", c.text.as_str(), shown, Message::PressControl(c.id))
                        }
                        DetailControlKind::Edit => {
                            let shown = make_white_box(c.text.as_str());
                            let shown = theme::bevel_frame(shown, 2.0, true);
                            let control = c.id;
                            let typed = move |text| Message::EditText { control, text };
                            editor_subscreens::typing_layer(shown, c.text.as_str(), text_sz, h * sy, typed, None)
                        }
                        _ => continue,
                    };
                    let (w, h) = if c.kind == DetailControlKind::Radio { (100.0, 20.0) } else { (w, h) };
                    let h = if c.kind == DetailControlKind::Combo { 19.0 } else { h };
                    layers.push(place(l, t, w, h, el));
                }

                // Create Map button (`editor_map.rs`: x=25, y=699, w=260, h=21, black fill + gray border; its
                // `ButtonUp` makes the map)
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
                )
                .on_press(Message::PressControl(CTL_MAP_CREATE));
                let [l, t, r, b] = crate::screens::editor_map::MapRow::from_id(CTL_MAP_CREATE).unwrap().bounds();
                layers.push(place(l, t, r - l + 1., b - t + 1., create_btn.into()));
            }
            EditorTab::Terrain => {
                let text_layout = TextLayout {
                    fonts: &self.fonts,
                    window_height: sy * DESIGN.height,
                    designed_height: DESIGN.height,
                };
                // `gSeplScreenFont`'s small font (`EE_SCREENS_SEFMX_FONT_SMALL`: `gU531930`, the game's Arial 10)
                let small_font = ControlFont::global(FONT_U531930);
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

                if !crate::screens::editor_terrain::TerrainRow::Types.visible(self.snapshot.terrain_mode) {
                    return;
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
                // a list's scroll bar (the toolkit's: its thumb, arrows, slider and wheel); `top` the bar's design top
                let make_scrollbar = |control: u32, top: f32| -> Element<'_, Message, R> {
                    let scroll = self.snapshot.list_scroll.get(&control);
                    let art = BarArt {
                        up: &self.assets.chrome.scroll_up_normal,
                        thumb: &self.assets.chrome.scroll_thumb,
                        down: &self.assets.chrome.scroll_down_normal,
                    };
                    list_scroll::view_bar(art, control, scroll, (19.0, 81.0 * sy), top, (sx, sy), Message::ListScroll)
                };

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
                let row_font = {
                    let f = ControlFont::global(FONT_U531930);
                    self.fonts.get(f.face, f.px, f.bold)
                };
                let mut rows: Vec<Element<'_, Message, R>> = Vec::with_capacity(self.snapshot.terrain_palette.len());
                let window = self
                    .snapshot
                    .list_scroll
                    .get(&CTL_TERRAIN_TYPE_LIST)
                    .map(|l| l.window(self.snapshot.terrain_palette.len()))
                    .unwrap_or(0..self.snapshot.terrain_palette.len());
                for item in &self.snapshot.terrain_palette[window] {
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
                    // The original list reserves the first sixteen design pixels of each line for the texture.
                    let row_content = if let Some(Some(handle)) = self.snapshot.terrain_thumbnails.get(item.id as usize)
                    {
                        let icon = image::Image::new(handle.clone())
                            .width(Length::Fixed(16. * sx))
                            .height(Length::Fixed(row_h))
                            .content_fit(ContentFit::Fill);
                        Stack::with_children(vec![row_content, icon.into()])
                            .width(Length::Fill)
                            .height(Length::Fill)
                            .into()
                    } else {
                        row_content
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
                let type_rows = container(column(rows).spacing(0.0).width(Length::Fill).height(Length::Fill))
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
                let list_el: Element<'_, Message, R> = Stack::with_children(vec![
                    type_bevel,
                    theme::place(
                        make_scrollbar(CTL_TERRAIN_TYPE_LIST, 638.0),
                        200.0 * sx - 20.0,
                        2.0,
                        Length::Fixed(19.0),
                        Length::Fixed(81.0 * sy),
                    ),
                ])
                .width(Length::Fill)
                .height(Length::Fill)
                .into();
                layers.push(place(
                    250.0,
                    636.0,
                    200.0,
                    85.0,
                    ProbeWrap::new(
                        "se_terrain_palette",
                        self.snapshot.terrain_type_header.clone(),
                        list_scroll::with_wheel(list_el, CTL_TERRAIN_TYPE_LIST, Message::ListScroll),
                    )
                    .into(),
                ));

                // Terrain Color list (header x=455, y=621,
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
                let color_window = self
                    .snapshot
                    .list_scroll
                    .get(&CTL_TERRAIN_COLOR_LIST)
                    .map(|l| l.window(self.snapshot.terrain_color_ramps.len()))
                    .unwrap_or(0..self.snapshot.terrain_color_ramps.len());
                let color_top = color_window.start;
                for (line, ramp) in
                    self.snapshot.terrain_color_ramps.iter().enumerate().skip(color_top).take(color_window.len())
                {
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
                    // a click on a line selects it (`EESEUITerrainColorLB`'s line)
                    let cells = row(cells).spacing(0.0).width(Length::Fill).height(Length::Fixed(row_h));
                    let cells = button(cells)
                        .padding(0)
                        .width(Length::Fill)
                        .height(Length::Fixed(row_h))
                        .style(|_, _| button::Style { background: None, ..button::Style::default() })
                        .on_press(Message::SelectTerrainColor(line));
                    swatch_rows.push(cells.into());
                }
                let mut color_stack: Vec<Element<'_, Message, R>> = vec![
                    column(swatch_rows).spacing(0.0).width(Length::Fill).height(Length::Fill).into(),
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
                if let Some(sel_idx) = self.snapshot.selected_terrain_color.filter(|&i| i >= color_top) {
                    let sel_y = (sel_idx - color_top) as f32 * row_h;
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
                        make_scrollbar(CTL_TERRAIN_COLOR_LIST, 638.0),
                        120.0 * sx - 20.0,
                        2.0,
                        Length::Fixed(19.0),
                        Length::Fixed(81.0 * sy),
                    ),
                ])
                .width(Length::Fill)
                .height(Length::Fill)
                .into();
                let color_box = list_scroll::with_wheel(color_box, CTL_TERRAIN_COLOR_LIST, Message::ListScroll);
                layers.push(place(455.0, 636.0, 120.0, 85.0, color_box));

                if let Some(handle) = &self.snapshot.terrain_preview {
                    let [x, y, r, b] = crate::screens::editor_terrain::TerrainRow::Preview.bounds();
                    let preview = image::Image::new(handle.clone())
                        .content_fit(ContentFit::Fill)
                        .width(Length::Fill)
                        .height(Length::Fill);
                    layers.push(place(x, y, r - x + 1., b - y + 1., preview.into()));
                } else {
                    // Keep a neutral swatch for missing textures.
                    let swatch = container(Space::new().width(Length::Fill).height(Length::Fill))
                        .width(Length::Fill)
                        .height(Length::Fill)
                        .style(|_| container::Style {
                            background: Some(Background::Color(Color::from_rgb8(115, 130, 110))),
                            ..container::Style::default()
                        });
                    layers.push(place(584.0, 647.0, 64.0, 64.0, swatch.into()));
                }
            }
            EditorTab::Elevation => {
                let text_layout = TextLayout {
                    fonts: &self.fonts,
                    window_height: sy * DESIGN.height,
                    designed_height: DESIGN.height,
                };
                // `gSeplScreenFont`'s small font and `gU531934` (the editor's global fonts)
                let small_font = ControlFont::global(FONT_U531930);
                let med_font = ControlFont::global(FONT_U531934);

                // Brush Size (`editor_brush.rs`: x=5, y=616)
                self.push_brush_group::<R>(layers, sx, sy, font, text_sz);

                // 3 vertical elevation radios (`editor_elevation.rs:102-131`: x=130, y=616, w=140, h=20, +1px gap;
                // `gU531934` Tahoma 12, `LABEL_BG = 0.4` dark bg right of 20x20 radio bitmap)
                for (i, tool) in ElevationTool::ALL.into_iter().enumerate() {
                    let label = self.snapshot.elevation_tool_labels[i].as_str();
                    let active = self.snapshot.elevation_tool == tool;
                    let icon = if active { radio_on } else { radio_off };
                    let [x, y, w, h] = ElevationRow::Radio(tool).bounds();
                    let rect = Rectangle { x: 0.0, y: 0.0, width: w * sx, height: h * sy };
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
                        if let Some(placed) = text_layout.toggle(label, rect, med_font, 0.0, false, gold) {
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
                        .on_press(Message::SelectElevationTool(tool));
                    layers.push(place(x, y, w, h, ProbeWrap::new(tool.probe_key(), label.to_string(), btn).into()));
                }

                // Terrain & Elevation headers (`editor_elevation.rs:141-145`: x=280, y=616/628, w=60, h=11)
                let make_elev_hdr = |caption: &'a str, w: f32, h: f32| -> Element<'a, Message, R> {
                    let hrect = Rectangle { x: 0.0, y: 0.0, width: w * sx, height: h * sy };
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
                let tool = self.snapshot.elevation_tool;
                if ElevationRow::Value.visible(tool) {
                    let slider_id = tool.slider();
                    for (row, caption) in [
                        (ElevationRow::Terrain, self.snapshot.elevation_title.as_str()),
                        (ElevationRow::Elevation, self.snapshot.strength_title.as_str()),
                    ] {
                        let [x, y, w, h] = row.bounds();
                        layers.push(place(x, y, w, h, make_elev_hdr(caption, w, h)));
                    }

                    // The inset track begins inside the two-pixel bevel.
                    let [slider_x, outer_y, slider_w, outer_h] = ElevationRow::Slider(tool).bounds();
                    let slider_y = outer_y + 2.0;
                    let slider_h = outer_h - 3.0;
                    let track = container(Space::new().width(Length::Fill).height(Length::Fill))
                        .width(Length::Fill)
                        .height(Length::Fill)
                        .style(move |_| container::Style {
                            background: Some(Background::Color(dark_bg)),
                            border: Border::default(),
                            ..container::Style::default()
                        });
                    let track_bevel = theme::bevel_frame(track.into(), 2.0, true);
                    let frac = (self.snapshot.elevation_slider_value as f32 / tool.maximum() as f32).clamp(0.0, 1.0);
                    // the thumb where the toolkit's is (its value's place before the first read)
                    let thumb =
                        self.snapshot.elevation_slider_thumb.map(|[_, t, _, b]| (t as f32, b as f32)).unwrap_or_else(
                            || {
                                let at = slider_y + (frac * (slider_h - 20.0)).round();
                                (at, at + 19.0)
                            },
                        );
                    let thumb_y = (thumb.0 - slider_y) * sy;
                    let input = EditorSliderInput::new(
                        "se_elevation_slider",
                        self.snapshot.elevation_slider_value.to_string(),
                        thumb,
                        (sx, sy),
                        move |p| Message::SliderDrag { control: slider_id, x: p.x as i32, y: p.y as i32 },
                        move |p| Message::SliderRelease { control: slider_id, x: p.x as i32, y: p.y as i32 },
                    )
                    .vertical();
                    let slider_el = Stack::with_children(vec![
                        track_bevel,
                        theme::place(
                            image::Image::new(self.assets.chrome.scroll_thumb.clone())
                                .width(Length::Fixed(20.0 * sx))
                                .height(Length::Fixed(20.0 * sy))
                                .content_fit(ContentFit::Fill),
                            0.0,
                            thumb_y,
                            Length::Fixed(20.0 * sx),
                            Length::Fixed(20.0 * sy),
                        ),
                        input.into(),
                    ])
                    .width(Length::Fill)
                    .height(Length::Fill);
                    layers.push(place(slider_x, slider_y, slider_w, slider_h, slider_el.into()));

                    let [x, y, w, h] = ElevationRow::Value.bounds();
                    layers.push(place(x, y, w, h, make_elev_hdr(self.snapshot.strength_value_text.as_str(), w, h)));
                }
            }
            EditorTab::Units | EditorTab::Groups => {
                let text_layout = TextLayout {
                    fonts: &self.fonts,
                    window_height: sy * DESIGN.height,
                    designed_height: DESIGN.height,
                };
                let med_font = ControlFont::global(FONT_U531934);
                let sel_blue = Color::from_rgb8(0, 0, 255);
                let combo_arrow = &self.assets.chrome.controls.combo.arrow;

                let status = &self.snapshot.unit_status;
                if status.shown {
                    use crate::screens::editor_unit::status::UnitStatus;
                    let art = &self.assets.chrome.unit_art;
                    let picture = |handle| {
                        image::Image::new(handle)
                            .width(Length::Fill)
                            .height(Length::Fill)
                            .content_fit(ContentFit::Fill)
                            .into()
                    };
                    if let Some(handle) = status.portrait.icon_id.and_then(|id| art.portrait(id)) {
                        layers.push(place(6.0, 619.0, 31.0, 31.0, picture(handle)));
                    }
                    let progress = status.portrait.progress;
                    if progress.training.is_some() || progress.improvement.is_some() {
                        layers.push(place(
                            6.0,
                            619.0,
                            31.0,
                            31.0,
                            ee_iced::PortraitProgressOverlay::new(progress.training, progress.improvement).into(),
                        ));
                    }
                    let name = text(status.name.as_str()).font(font).size(12.0 * sy).color(Color::BLACK);
                    layers.push(place(
                        40.0,
                        619.0,
                        200.0,
                        15.0,
                        ProbeWrap::new("se_unit_name", status.name.clone(), name).into(),
                    ));
                    for (row, bar) in status.bars.iter().enumerate() {
                        if let Some(bar) = bar {
                            let bar = bar.widget(&art.icons, font, sy, Color::BLACK, Color::WHITE);
                            layers.push(place(6.0, 656.0 + row as f32 * 37.0, 51.0, 35.0, bar.into()));
                        }
                    }
                    if status.rows[5..].iter().any(Option::is_some) {
                        let title =
                            text(self.snapshot.armor_title.as_str()).font(font).size(12.0 * sy).color(Color::BLACK);
                        layers.push(place(156.0, 634.0, 85.0, 17.0, title.into()));
                    }
                    for (row, stat) in status.rows.iter().enumerate() {
                        let Some(stat) = stat else { continue };
                        let [x, y, w] = UnitStatus::row_rect(row).map(|n| n as f32);
                        if let Some(handle) = stat.icon.and_then(|id| art.icons.get(&id)) {
                            layers.push(place(x, y, 17.0, 17.0, picture(handle.clone())));
                        }
                        let label = text(stat.value.as_str())
                            .font(font)
                            .size(12.0 * sy)
                            .color(Color::BLACK)
                            .width(Length::Fill)
                            .align_x(iced_core::alignment::Horizontal::Right);
                        layers.push(place(
                            x + 19.0,
                            y,
                            w,
                            17.0,
                            ProbeWrap::new("se_unit_stat", stat.value.clone(), label).into(),
                        ));
                    }
                }

                let cargo = &self.snapshot.cargo;
                if cargo.shown {
                    let caption =
                        container(text(self.snapshot.cargo_title.as_str()).font(font).size(14.0 * sy).color(gold))
                            .width(Length::Fill)
                            .height(Length::Fill)
                            .style(move |_| container::Style {
                                background: Some(Background::Color(dark_bg)),
                                ..Default::default()
                            });
                    layers.push(place(260.0, 613.0, 225.0, 16.0, caption.into()));
                    let scroll = list_scroll::ListTrack::CARGO.window(cargo.top, cargo.labels.len());
                    let mut rows = Vec::new();
                    for line in scroll.window(cargo.labels.len()) {
                        let name = &cargo.labels[line];
                        let selected = cargo.selected == Some(line);
                        let row = button(text(name.as_str()).font(font).size(14.0 * sy).color(gold))
                            .width(Length::Fill)
                            .height(Length::Fixed(17.0 * sy))
                            .padding(0)
                            .style(move |_, _| button::Style {
                                background: selected.then_some(Background::Color(sel_blue)),
                                text_color: gold,
                                ..button::Style::default()
                            })
                            .on_press(Message::SelectCargo(line));
                        rows.push(ProbeWrap::new("se_cargo_row", name.clone(), row).into());
                    }
                    let body = container(column(rows).spacing(0.0).width(Length::Fill).height(Length::Fill))
                        .width(Length::Fill)
                        .height(Length::Fill)
                        .padding(3)
                        .style(move |_| container::Style {
                            background: Some(Background::Color(dark_bg)),
                            ..Default::default()
                        });
                    let mut parts = vec![theme::bevel_frame(body.into(), 3.0, true)];
                    if scroll.thumb.is_some() {
                        let art = BarArt {
                            up: &self.assets.chrome.scroll_up_normal,
                            thumb: &self.assets.chrome.scroll_thumb,
                            down: &self.assets.chrome.scroll_down_normal,
                        };
                        let bar = list_scroll::view_bar(
                            art,
                            CTL_CARGO_LIST,
                            Some(&scroll),
                            (20.0, 93.0 * sy),
                            636.0,
                            (sx, sy),
                            Message::ListScroll,
                        );
                        parts.push(theme::place(
                            bar,
                            201.0 * sx,
                            3.0 * sy,
                            Length::Fixed(20.0 * sx),
                            Length::Fixed(93.0 * sy),
                        ));
                    }
                    let list = Stack::with_children(parts).width(Length::Fill).height(Length::Fill);
                    layers.push(place(
                        260.0,
                        633.0,
                        225.0,
                        99.0,
                        list_scroll::with_wheel(list.into(), CTL_CARGO_LIST, Message::ListScroll),
                    ));
                    let remove = FlatButton::new(
                        FlatButtonSkin {
                            background: Color::BLACK,
                            pressed_background: Color::from_rgb(0.15, 0.15, 0.15),
                            border_color: Color::from_rgb8(130, 130, 130),
                            font,
                            text_size: 14.0 * sy,
                            text_color: Color::WHITE,
                            focus_color: theme::BUTTON_FOCUS_COLOR,
                        },
                        "se_remove_cargo",
                        self.snapshot.cargo_remove.as_str(),
                    )
                    .on_press(Message::RemoveCargo);
                    layers.push(place(486.0, 707.0, 100.0, 25.0, remove.into()));
                }

                // 1. Left vertical panel background (`scenunit.png`, 0..224, 0..606)
                layers.push(place(
                    0.0,
                    0.0,
                    224.0,
                    606.0,
                    image::Image::new(self.assets.chrome.unit_panel_bg.clone())
                        .width(Length::Fill)
                        .height(Length::Fill)
                        .content_fit(ContentFit::Fill)
                        .into(),
                ));

                // Two 37px-wide cells overlap by two pixels at each 35px step.
                for (i, palette) in UnitPalette::ALL.into_iter().enumerate() {
                    let active = self.snapshot.unit_type_mode == palette;
                    let icon = if active {
                        &self.assets.chrome.unit_type_icons[i].1
                    } else {
                        &self.assets.chrome.unit_type_icons[i].0
                    };
                    let shown = image::Image::new(icon.clone())
                        .width(Length::Fill)
                        .height(Length::Fill)
                        .content_fit(ContentFit::Fill);
                    let el = press_el("se_unit_type", "", shown.into(), Message::SelectUnitPalette(palette));
                    layers.push(place(i as f32 * 35.0, 0.0, 37.0, 25.0, el));
                }

                // Helper for full-width dark-bg radio button (`editor_unit.rs:285`: font height ~20, bg=0.4)
                let make_unit_radio = |caption: &'a str, active: bool, w: f32| -> Element<'a, Message, R> {
                    let icon = if active { radio_on } else { radio_off };
                    let r_rect = Rectangle { x: 0.0, y: 0.0, width: w * sx, height: 20.0 * sy };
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
                    if let Some(placed) = text_layout.toggle(caption, r_rect, med_font, 0.0, false, gold) {
                        Stack::with_children(vec![
                            bg_row.into(),
                            placed.width(Length::Fill).height(Length::Fill).into(),
                        ])
                        .width(Length::Fill)
                        .height(Length::Fill)
                        .into()
                    } else {
                        bg_row.into()
                    }
                };

                // 3. World Player / Players radios (`editor_unit.rs:333-336`: x=0, y=30 & 51, w=140, h=20)
                let s = &self.snapshot;
                for (y, label, filter) in [
                    (30.0, s.unit_world_label.as_str(), UnitFilter::World),
                    (51.0, s.unit_players_label.as_str(), UnitFilter::Players),
                ] {
                    let radio = make_unit_radio(label, filter.checked(s.unit_filters), 140.0);
                    let radio = press_el("se_unit_owner_radio", label, radio, Message::SelectUnitFilter(filter));
                    layers.push(place(0.0, y, 140.0, 20.0, radio));
                }

                // 4. Only player-owned units need an owner combo.
                if !s.unit_filters.world {
                    let active_player_name =
                        self.snapshot.players.get(self.snapshot.active_player).map(String::as_str).unwrap_or("");
                    let p_box_rect = Rectangle {
                        x: 0.0,
                        y: 0.0,
                        width: (140.0 * sx - 19.0 * sx - 4.0).max(1.0),
                        height: (19.0 * sy - 4.0).max(1.0),
                    };
                    let p_lbl: Element<'_, Message, R> = if let Some(placed) =
                        text_layout.label(active_player_name, p_box_rect, med_font, 0.0, Align::Left, false, gold)
                    {
                        placed.width(Length::Fill).height(Length::Fill).into()
                    } else {
                        text(active_player_name).font(font).size(text_sz).color(gold).into()
                    };
                    let p_combo = editor_subscreens::closed_combo(p_lbl, dark_bg, combo_arrow, (sx, sy));
                    let p_combo = combo_button_el("se_player_combo", CTL_PLAYER_COMBO, active_player_name, p_combo);
                    layers.push(place(0.0, 72.0, 140.0, 19.0, p_combo));
                }

                // 5. Sort label (`editor_unit.rs:338`: x=145, y=30, w=67, h=16) & Alpha/Epoch/Family radios
                let sort_rect = Rectangle { x: 0.0, y: 0.0, width: 67.0 * sx, height: 16.0 * sy };
                let sort_lbl: Element<'_, Message, R> = if let Some(placed) = text_layout.label(
                    self.snapshot.unit_sort_label.as_str(),
                    sort_rect,
                    med_font,
                    0.0,
                    Align::Left,
                    false,
                    gold,
                ) {
                    placed.width(Length::Fill).height(Length::Fill).into()
                } else {
                    text(self.snapshot.unit_sort_label.as_str()).font(font).size(text_sz).color(gold).into()
                };
                layers.push(place(
                    145.0,
                    30.0,
                    67.0,
                    16.0,
                    container(sort_lbl)
                        .width(Length::Fill)
                        .height(Length::Fill)
                        .style(move |_| container::Style {
                            background: Some(Background::Color(dark_bg)),
                            border: Border::default(),
                            ..container::Style::default()
                        })
                        .into(),
                ));
                for (i, filter) in UnitFilter::SORTS.into_iter().enumerate() {
                    let label = self.snapshot.unit_sort_labels[i].as_str();
                    let radio = make_unit_radio(label, filter.checked(s.unit_filters), 67.0);
                    let radio = press_el("se_unit_sort_radio", label, radio, Message::SelectUnitFilter(filter));
                    layers.push(place(145.0, 47.0 + i as f32 * 21.0, 67.0, 20.0, radio));
                }

                // 6. Unit class list (`editor_unit.rs:351-359`: 0, 125, 212x481; Tahoma 10, blue selection, 3px bevel + scrollbar)
                let row_h = 12.0 * sy;
                let row_font = {
                    let f = ControlFont::global(FONT_U531930);
                    self.fonts.get(f.face, f.px, f.bold)
                };
                let mut rows: Vec<Element<'_, Message, R>> = Vec::with_capacity(self.snapshot.unit_palette.len());
                let unit_window = self
                    .snapshot
                    .list_scroll
                    .get(&CTL_UNIT_LIST)
                    .map(|l| l.window(self.snapshot.unit_palette.len()))
                    .unwrap_or(0..self.snapshot.unit_palette.len());
                for item in &self.snapshot.unit_palette[unit_window] {
                    let is_sel = self.snapshot.selected_unit == Some(item.id);
                    let row_content: Element<'_, Message, R> = if let Some(ref tf) = row_font {
                        let mut glyphs = Vec::new();
                        let baseline = tf.ascent() as f32;
                        tf.place(item.label.as_str(), 0.0, baseline, &mut glyphs);
                        tf.text(glyphs, gold).width(Length::Fill).height(Length::Fill).into()
                    } else {
                        container(text(item.label.as_str()).font(font).size(text_sz).color(gold))
                            .padding([0.0, 2.0 * sx])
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
                            background: if is_sel { Some(Background::Color(sel_blue)) } else { None },
                            text_color: gold,
                            border: Border::default(),
                            ..button::Style::default()
                        })
                        .on_press(Message::SelectUnit(item.id));
                    rows.push(b.into());
                }
                let list_rows = container(column(rows).spacing(0.0).width(Length::Fill).height(Length::Fill))
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .style(move |_| container::Style {
                        background: Some(Background::Color(dark_bg)),
                        border: Border::default(),
                        ..container::Style::default()
                    });
                let list_bevel = theme::bevel_frame(list_rows.into(), 3.0, true);
                let scroll = self.snapshot.list_scroll.get(&CTL_UNIT_LIST);
                let art = BarArt {
                    up: &self.assets.chrome.scroll_up_normal,
                    thumb: &self.assets.chrome.scroll_thumb,
                    down: &self.assets.chrome.scroll_down_normal,
                };
                let unit_sb = list_scroll::view_bar(
                    art,
                    CTL_UNIT_LIST,
                    scroll,
                    (20.0, 475.0 * sy),
                    128.0,
                    (sx, sy),
                    Message::ListScroll,
                );
                let list_el = Stack::with_children(vec![
                    list_bevel,
                    theme::place(unit_sb, 212.0 * sx - 21.0, 3.0, Length::Fixed(20.0), Length::Fixed(475.0 * sy)),
                ])
                .width(Length::Fill)
                .height(Length::Fill);
                let list_el = list_scroll::with_wheel(list_el.into(), CTL_UNIT_LIST, Message::ListScroll);
                layers.push(place(
                    0.0,
                    125.0,
                    212.0,
                    481.0,
                    ProbeWrap::new("se_unit_palette", "Units", list_el).into(),
                ));

                // 7. Rotation arrow button in bottom panel (`editor_seunx.rs:489`: 500, 633, 50x50)
                // `EEUIFSEBRotation`: the straight or diagonal arrow turned by the step's quarter turns; a left click
                // steps forward, a right click back (on the release, as the button)
                let r = self.snapshot.unit_rotation;
                let arrow =
                    if r & 1 == 0 { &self.assets.chrome.rotation_arrow } else { &self.assets.chrome.rotation_diagonal };
                let turn = (r >> 1) as f32 * core::f32::consts::FRAC_PI_2;
                let picture = image::Image::new(arrow.clone())
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .content_fit(ContentFit::Fill)
                    .rotation(iced_core::Rotation::Floating(iced_core::Radians(turn)));
                let button = iced_widget::mouse_area(ProbeWrap::new("se_unit_rotation", r.to_string(), picture))
                    .on_release(Message::Rotate { back: false })
                    .on_right_release(Message::Rotate { back: true });
                layers.push(place(500.0, 633.0, 50.0, 50.0, button.into()));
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
        let [r, g, b] = BrushRow::FOREGROUND;
        let gold = Color::from_rgb8(r, g, b);
        let dark_bg = Color::from_rgba(0.0, 0.0, 0.0, BrushRow::OPACITY);
        let text_layout =
            TextLayout { fonts: &self.fonts, window_height: sy * DESIGN.height, designed_height: DESIGN.height };
        // the brush group's `gSeplScreenFont` (the small font, `gU531930`)
        let small_font = ControlFont::global(FONT_U531930);

        let scaled = |row: BrushRow| {
            let [x, y, w, h] = row.bounds();
            Rectangle { x: x * sx, y: y * sy, width: w * sx, height: h * sy }
        };
        let header = scaled(BrushRow::Header);
        let hdr_rect = Rectangle { x: 0.0, y: 0.0, ..header };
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
        layers.push(place_rect(header, hdr));

        for (idx, &key) in BRUSH_KEYS.iter().enumerate() {
            let label = self.snapshot.brush_size_labels[idx].as_str();
            let active = self.snapshot.brush_size == idx;
            let icon = if active { radio_on } else { radio_off };
            let bounds = scaled(BrushRow::Preset(idx as u32));
            let r_rect = Rectangle { x: 0.0, y: 0.0, ..bounds };
            // Brush radios set `0.4` dark background on the full 100x20 control (behind the icon too).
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
            layers.push(place_rect(bounds, ProbeWrap::new(key, label.to_string(), btn)));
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
