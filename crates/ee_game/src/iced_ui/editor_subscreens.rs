//! Scenario Editor sub-dialogs in iced (`docs/progress/iced-migration-plan.md`, Phase 2.5):
//!
//! - **Map** (`screens/editor_map.rs`, `EEUIFSEMap`): Blank / Random / Elevation File map generation, size, terrain,
//!   style, seed, elevation cutoff/depth parameters, and `Create Map`.
//! - **Players** (`screens/editor_players.rs`, `EESEPlayerScreen`): Player selector, General / Diplomacy / AI / Game
//!   Options sub-pages, player attributes, diplomacy stance matrix, and AI flags.
//! - **Areas** (`screens/editor_area.rs`, `EESETSArea`): Scenario areas hierarchy (`TreeView`), Rectangular vs Town
//!   Tile mode, coordinates inspector (`PropertyGrid`), list management, and `Center Camera`.
//! - **Instructions** (`screens/editor_instructions.rs`, `EESEInstructions`): Map/Movie/Sound media files,
//!   Instructions/Hints/History/Aftermath texts, Localization file, Import/Export, and `///` text lookup.
//! - **Groups** (`screens/editor_unit.rs`): Scenario unit list view (`TreeView`) and properties (`PropertyGrid`).
//! - **Tech** (`screens/editor_players.rs`): Per-player tech tree page with 4 unit-type radios, Enabled/Disabled tech
//!   lists, 4 move-arrow buttons (`>`, `<`, `>>`, `<<`), and `Display Epochs` checkbox.
//!
//! Pure safe Rust, generic over [`ee_iced::UiRenderer`] for both `iced_wgpu` and `iced_tiny_skia`,
//! dispatching strictly through `screens::scenario_editor_ffi` and safe toolkit control triggers (never `with_world_mut`).

use ee_iced::{
    toggle_tree_node, EditorWidgetSkin, Element, FlatButton, FlatButtonSkin, PaletteItem, ProbeWrap, PropertyChange,
    PropertyGrid, PropertyRow, PropertyValue, TreeNode, TreeView, UiRenderer,
};
use iced_core::{alignment, Background, Border, Color, ContentFit, Length, Rectangle, Size};
use iced_widget::{button, column, container, image, row, scrollable, text, Space, Stack};

use super::scenario_editor::{self, EditorChromeAssets, ToolbarAction};
use super::theme;
use super::toolkit_text::{Align, ControlFont, FontCache, FontScale, TextLayout};
use crate::screens::editor_groups::{TAB_INSTRUCTIONS, TAB_MAP, TAB_PLAYERS, TAB_TRIGGERS, TAB_UNITS};
use crate::screens::editor_players::{
    EE_SCREENS_SEPL_IDS_ALL_PLAYERS, EE_SCREENS_SEPL_IDS_DISABLE_TECHNOLOGIES, EE_SCREENS_SEPL_IDS_DISPLAY_EPOCHS,
    EE_SCREENS_SEPL_IDS_ENABLE_TECHNOLOGIES, EE_SCREENS_SEPL_IDS_END_EPOCH, EE_SCREENS_SEPL_IDS_LOBBY_RESOURCES,
    EE_SCREENS_SEPL_IDS_MAX_PLAYERS, EE_SCREENS_SEPL_IDS_RESOURCE_NAME_FIRST, EE_SCREENS_SEPL_IDS_SE_HUMAN,
    EE_SCREENS_SEPL_IDS_SE_PLAYER, EE_SCREENS_SEPL_IDS_SE_UNIT_GROUP_FIRST, EE_SCREENS_SEPL_IDS_START_EPOCH,
    EE_SCREENS_SEPL_IDS_UNIT_TYPES,
};
use crate::screens::scenario_editor::{
    EE_SCREENS_SE_ALPHA_SORT, EE_SCREENS_SE_AREA_CHECK, EE_SCREENS_SE_CENTER_CAMERA_ON_AREA,
    EE_SCREENS_SE_DEC_PRIORITY, EE_SCREENS_SE_DELETE_ENTRY, EE_SCREENS_SE_DUPLICATE_ENTRY, EE_SCREENS_SE_FIND_TEXT,
    EE_SCREENS_SE_INC_PRIORITY, EE_SCREENS_SE_NEW_ENTRY, EE_SCREENS_SE_NEW_PLAYER, EE_SCREENS_SE_OPEN_CIV_BUILDER,
    EE_SCREENS_SE_SHOW_TAB,
};

// Toolkit control IDs on `EEUIFScenarioEditor` (`editor_map.rs`, `editor_players.rs`, `editor_area.rs`,
// `editor_instructions.rs`, `editor_form.rs`).
pub const CTL_TAB_BASE: u32 = 220;
pub const CTL_MAP_CREATE: u32 = 0x65;
pub const CTL_MAP_WIDTH_LABEL: u32 = 0x66;
pub const CTL_MAP_HEIGHT_LABEL: u32 = 0x67;
pub const CTL_MAP_STYLE_LABEL: u32 = 0x68;
pub const CTL_MAP_DEFAULT_TERRAIN: u32 = 0x69;
pub const CTL_MAP_STYLE: u32 = 0x6a;
pub const CTL_MAP_WIDTH: u32 = 0x6b;
pub const CTL_MAP_HEIGHT: u32 = 0x6c;
pub const CTL_MAP_SEED_RADIO: u32 = 0x6d;
pub const CTL_MAP_BLANK_RADIO: u32 = 0x6e;
pub const CTL_MAP_RANDOM_RADIO: u32 = 0x6f;
pub const CTL_MAP_SEED_EDIT: u32 = 0x70;
pub const CTL_MAP_SEED_LABEL: u32 = 0x71;
pub const CTL_MAP_LAND_HEIGHT_LABEL: u32 = 0x77;
pub const CTL_MAP_LAND_HEIGHT: u32 = 0x79;
pub const CTL_MAP_WATER_DEPTH_LABEL: u32 = 0x7b;
pub const CTL_MAP_WATER_DEPTH: u32 = 0x7c;
pub const CTL_PLAYERS_TABS: [u32; 5] = [0x12c, 0x15d, 0x170, 0x12d, 0x15a];
pub const CTL_PLAYERS_RES_TITLE: u32 = 0x12e;
pub const CTL_PLAYERS_RES_COL_BASE: u32 = 0x12f;
pub const CTL_PLAYERS_START_EPOCH_LABEL: u32 = 0x13b;
pub const CTL_PLAYERS_ALL_LABEL: u32 = 0x143;
pub const CTL_PLAYERS_MAX_LABEL: u32 = 0x15b;
pub const CTL_PLAYERS_MAX_COMBO: u32 = 0x15c;
pub const CTL_PLAYERS_END_EPOCH_LABEL: u32 = 0x16b;
pub const CTL_PLAYERS_ALL_RES_BASE: u32 = 400;
pub const CTL_PLAYERS_ALL_END_EPOCH: u32 = 405;
pub const CTL_PLAYERS_ALL_START_EPOCH: u32 = 406;
pub const CTL_PLAYERS_ROW_BASE: u32 = 418;
pub const CTL_PLAYERS_ROW_STRIDE: u32 = 24;
pub const CTL_PLAYERS_DIPLOMACY_BASE: u32 = 1245;
pub const CTL_TECH_PLAYER_LABEL: u32 = 0x145;
pub const CTL_TECH_UNIT_TYPES_LABEL: u32 = 0x146;
pub const CTL_TECH_ENABLE_LABEL: u32 = 0x147;
pub const CTL_TECH_DISABLE_LABEL: u32 = 0x148;
pub const CTL_TECH_UNIT_TYPE_BASE: u32 = 0x14a;
pub const CTL_TECH_ENABLED_LIST: u32 = 0x154;
pub const CTL_TECH_DISABLED_LIST: u32 = 0x155;
pub const CTL_TECH_SELECT_BASE: u32 = 0x156;
pub const CTL_TECH_DISPLAY_EPOCH: u32 = 0x15e;
pub const CTL_UNIT_LIST: u32 = 0x3f1;
pub const CTL_AREA_ENTRY_LIST: u32 = 0x7da;
pub const CTL_AREA_NAME_EDIT: u32 = 0x7db;
pub const CTL_AREA_NAME_LABEL: u32 = 0x7dc;
pub const CTL_AREA_MODE_COMBO: u32 = 0x898;
pub const CTL_AREA_CENTER_BTN: u32 = 0x89a;
pub const CTL_INSTR_MAP_LABEL: u32 = 0x44c;
pub const CTL_INSTR_MAP_FILES: u32 = 0x44d;
pub const CTL_INSTR_MOVIE_LABEL: u32 = 0x44e;
pub const CTL_INSTR_MOVIE_FILES: u32 = 0x44f;
pub const CTL_INSTR_SOUND_LABEL: u32 = 0x450;
pub const CTL_INSTR_SOUND_FILES: u32 = 0x451;
pub const CTL_INSTR_TEXT_LABEL: u32 = 0x452;
pub const CTL_INSTR_TEXT: u32 = 0x453;
pub const CTL_INSTR_AFTERMATH_LABEL: u32 = 0x454;
pub const CTL_INSTR_AFTERMATH: u32 = 0x455;
pub const CTL_INSTR_HINTS_LABEL: u32 = 0x456;
pub const CTL_INSTR_HINTS: u32 = 0x457;
pub const CTL_INSTR_IMPORT: u32 = 0x458;
pub const CTL_INSTR_EXPORT: u32 = 0x459;
pub const CTL_INSTR_LOCALIZATION_LABEL: u32 = 0x45a;
pub const CTL_INSTR_LOCALIZATION: u32 = 0x45b;
pub const CTL_LOAD_TEXT: u32 = 9;
pub const CTL_HELP_LABEL: u32 = 0x10;
pub const CTL_PLAYER_COMBO: u32 = 0x149;

// String table IDs (`editor_map.rs`, `editor_players.rs`, `editor_area.rs`, `editor_instructions.rs`, `editor_tscreen.rs`).
const IDS_MAP_HEIGHT: u32 = 20001;
const IDS_MAP_STYLE: u32 = 20002;
const IDS_BLANK: u32 = 20005;
const IDS_RANDOM: u32 = 20006;
const IDS_SEED: u32 = 20007;
const IDS_DEFAULT_TERRAIN: u32 = 20008;
const IDS_CREATE_MAP: u32 = 20012;
const IDS_MAP_WIDTH: u32 = 20013;
const IDS_PLAYERS_TABS: [u32; 5] = [20519, 20520, 20565, 20521, 20546];
const IDS_SET_ALL_PLAYERS: u32 = 20522;
const IDS_WATER_DEPTH: u32 = 30484;
const IDS_LAND_HEIGHT: u32 = 30485;
const IDS_INSTR_MAP: u32 = 20543;
const IDS_INSTR_MOVIE: u32 = 20544;
const IDS_INSTR_SOUND: u32 = 20545;
const IDS_INSTR_TEXT: u32 = 20549;
const IDS_INSTR_AFTERMATH: u32 = 20550;
const IDS_INSTR_HINTS: u32 = 20551;
const IDS_INSTR_IMPORT: u32 = 30471;
const IDS_INSTR_EXPORT: u32 = 30472;
const IDS_INSTR_LOCALIZATION: u32 = 30473;
const IDS_AREA_NEW: u32 = 30304;
const IDS_AREA_DUPLICATE: u32 = 30305;
const IDS_AREA_DELETE: u32 = 30306;
const IDS_AREA_NAME: u32 = 30307;
const IDS_CENTER_CAMERA_ON_AREA: u32 = 30325;
const IDS_SELECT_RECT_AREA: u32 = 30700;
const IDS_SELECT_TOWN_TILE: u32 = 30702;
const IDS_UP: u32 = 7091;
const IDS_DOWN: u32 = 7092;
const IDS_SORT: u32 = 20541;
const IDS_CPU: u32 = 30455;

/// Layout bounds of the centered sub-dialog frame (fractional 1024 x 768 coordinates).
pub const RECT_DIALOG: [f32; 4] = [0.04, 0.05, 0.96, 0.95];

/// Returns `true` when `form_tab` (`screens::editor_groups::TAB_*`) is a full-view sub-screen tab
/// (`editor_form.rs`: only `TAB_PLAYERS` and `TAB_INSTRUCTIONS` have `full_view: true`).
pub const fn is_subscreen_tab(form_tab: usize) -> bool {
    matches!(form_tab as u32, TAB_PLAYERS | TAB_INSTRUCTIONS)
}

/// The six Scenario Editor sub-dialogs handled by [`EditorSubscreensScreen`].
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SubscreenKind {
    Map,
    Players,
    Areas,
    Instructions,
    Groups,
    Tech,
}

impl SubscreenKind {
    pub const ALL: [SubscreenKind; 6] = [
        SubscreenKind::Map,
        SubscreenKind::Players,
        SubscreenKind::Areas,
        SubscreenKind::Instructions,
        SubscreenKind::Groups,
        SubscreenKind::Tech,
    ];

    pub const fn probe_key(self) -> &'static str {
        match self {
            SubscreenKind::Map => "esub_tab_map",
            SubscreenKind::Players => "esub_tab_players",
            SubscreenKind::Areas => "esub_tab_areas",
            SubscreenKind::Instructions => "esub_tab_instructions",
            SubscreenKind::Groups => "esub_tab_groups",
            SubscreenKind::Tech => "esub_tab_tech",
        }
    }

    /// Underlying `EEUIFScenarioEditor` tab group index (`editor_groups::TAB_*`), if backed by a form tab.
    pub const fn form_tab_index(self) -> Option<u32> {
        match self {
            SubscreenKind::Map => Some(TAB_MAP),
            SubscreenKind::Players | SubscreenKind::Tech => Some(TAB_PLAYERS),
            SubscreenKind::Areas => Some(TAB_TRIGGERS),
            SubscreenKind::Instructions => Some(TAB_INSTRUCTIONS),
            SubscreenKind::Groups => Some(TAB_UNITS),
        }
    }

    /// Maps an `EEUIFScenarioEditor` tab group index to the corresponding [`SubscreenKind`].
    pub const fn from_form_tab_index(idx: usize) -> Self {
        match idx as u32 {
            TAB_MAP => SubscreenKind::Map,
            TAB_PLAYERS => SubscreenKind::Players,
            TAB_INSTRUCTIONS => SubscreenKind::Instructions,
            TAB_TRIGGERS => SubscreenKind::Areas,
            TAB_UNITS => SubscreenKind::Groups,
            _ => SubscreenKind::Map,
        }
    }
}

/// Map creation mode (`editor_map.rs`: Blank, Random, Elevation File).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MapMode {
    Blank,
    Random,
    ElevationFile,
}

impl MapMode {
    pub const ALL: [MapMode; 3] = [MapMode::Blank, MapMode::Random, MapMode::ElevationFile];

    pub const fn string_id(self) -> u32 {
        match self {
            MapMode::Blank => IDS_BLANK,
            MapMode::Random => IDS_RANDOM,
            MapMode::ElevationFile => IDS_SEED,
        }
    }

    pub const fn probe_key(self) -> &'static str {
        match self {
            MapMode::Blank => "esub_map_mode_blank",
            MapMode::Random => "esub_map_mode_random",
            MapMode::ElevationFile => "esub_map_mode_elev",
        }
    }

    pub const fn radio_control(self) -> u32 {
        match self {
            MapMode::Blank => CTL_MAP_BLANK_RADIO,
            MapMode::Random => CTL_MAP_RANDOM_RADIO,
            MapMode::ElevationFile => CTL_MAP_SEED_RADIO,
        }
    }
}

/// Sub-pages of the Players sub-dialog (`editor_players.rs`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlayersPage {
    General,
    Diplomacy,
    Ai,
    GameOptions,
}

impl PlayersPage {
    pub const ALL: [PlayersPage; 4] =
        [PlayersPage::General, PlayersPage::Diplomacy, PlayersPage::Ai, PlayersPage::GameOptions];

    pub const fn probe_key(self) -> &'static str {
        match self {
            PlayersPage::General => "esub_players_page_general",
            PlayersPage::Diplomacy => "esub_players_page_diplomacy",
            PlayersPage::Ai => "esub_players_page_ai",
            PlayersPage::GameOptions => "esub_players_page_options",
        }
    }
}

/// Diplomatic stance between two players (`editor_players.rs`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DiplomaticStance {
    Ally,
    Neutral,
    Enemy,
}

impl DiplomaticStance {
    pub const fn next(self) -> Self {
        match self {
            DiplomaticStance::Ally => DiplomaticStance::Neutral,
            DiplomaticStance::Neutral => DiplomaticStance::Enemy,
            DiplomaticStance::Enemy => DiplomaticStance::Ally,
        }
    }
}

/// Area selection mode (`editor_area.rs`: rectangular area vs town tile anchor).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum AreaMode {
    Rectangle,
    TownTile,
}

impl AreaMode {
    pub const fn string_id(self) -> u32 {
        match self {
            AreaMode::Rectangle => IDS_SELECT_RECT_AREA,
            AreaMode::TownTile => IDS_SELECT_TOWN_TILE,
        }
    }
}

/// Read-only host interface for populating an [`EditorSubscreensScreen`] [`Snapshot`].
pub trait EditorSubscreensHost {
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
    fn diplomacy_stance(&mut self, _a: usize, _b: usize) -> Option<DiplomaticStance> {
        None
    }
    fn player_color_rgb(&mut self, _player_idx: usize) -> [u8; 3] {
        [0, 0, 0]
    }
    fn area_state(&mut self) -> ([f32; 4], [f32; 2], u32) {
        ([0.0; 4], [0.0; 2], 0)
    }
}

/// Live data for one visible player row on Players Page 1 (`editor_players.rs`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PlayerRowSnapshot {
    pub title: String,
    pub color_rgb: [u8; 3],
    pub resources: [String; 5],
    pub start_epoch: String,
    pub end_epoch: String,
}

/// Immutable snapshot of Scenario Editor sub-dialog state.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Snapshot {
    pub active_subscreen: SubscreenKind,
    // Map
    pub map_mode: MapMode,
    pub map_mode_labels: [String; 3],
    pub create_map_label: String,
    pub map_props: Vec<PropertyRow>,
    // Players
    pub players_page: PlayersPage,
    pub players_tab_labels: [String; 5],
    pub max_players_label: String,
    pub all_players_label: String,
    pub set_all_players_label: String,
    pub resources_label: String,
    pub resource_col_labels: [String; 5],
    pub start_epoch_label: String,
    pub end_epoch_label: String,
    pub max_players_text: String,
    pub all_players_resources: [String; 5],
    pub all_players_start_epoch: String,
    pub all_players_end_epoch: String,
    pub player_rows: Vec<PlayerRowSnapshot>,
    pub players: Vec<PaletteItem>,
    pub selected_player: u32,
    pub player_general_props: Vec<PropertyRow>,
    pub player_ai_props: Vec<PropertyRow>,
    pub game_option_props: Vec<PropertyRow>,
    /// Pairwise diplomacy stances for players `0..4`.
    pub diplomacy: [[DiplomaticStance; 4]; 4],
    // Areas
    pub area_mode: AreaMode,
    pub area_mode_labels: [String; 2],
    pub area_list_labels: [String; 3],
    pub area_sort_labels: [String; 3],
    pub area_center_label: String,
    pub areas_tree: Vec<TreeNode>,
    pub selected_area: Option<u32>,
    pub area_props: Vec<PropertyRow>,
    // Instructions
    pub instr_import_label: String,
    pub instr_export_label: String,
    pub instruction_media_props: Vec<PropertyRow>,
    pub instruction_text_props: Vec<PropertyRow>,
    // Groups (unit list `CTL_UNIT_LIST`)
    pub groups_tree: Vec<TreeNode>,
    pub selected_group: Option<u32>,
    // Tech (`screens/editor_players.rs:691-733`: Player label 0x145, 4 type buttons, 2 lists, 4 arrows, 1 checkbox)
    pub tech_player_label: String,
    pub tech_unit_types_label: String,
    pub tech_enable_label: String,
    pub tech_disable_label: String,
    pub tech_type_labels: [String; 4],
    pub tech_active_type: usize,
    pub tech_enabled_items: Vec<String>,
    pub tech_enabled_selection: Option<usize>,
    pub tech_disabled_items: Vec<String>,
    pub tech_disabled_selection: Option<usize>,
    pub tech_arrow_labels: [String; 4],
    pub tech_display_epochs_label: String,
    pub tech_display_epochs: bool,
    // Status
    pub status_text: String,
    pub help_text: String,
}

fn selected_list_text(host: &mut impl EditorSubscreensHost, control: u32) -> String {
    let lines = host.list_lines(control);
    let sel = host.list_selection(control).unwrap_or(0);
    lines.get(sel).cloned().unwrap_or_default()
}

fn tr(host: &mut impl EditorSubscreensHost, id: u32) -> String {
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

fn ctl_or_str(host: &mut impl EditorSubscreensHost, control: u32, id: u32) -> String {
    let s = host.label_text(control);
    if !s.is_empty() {
        s
    } else {
        tr(host, id)
    }
}

fn read_combo_row(host: &mut impl EditorSubscreensHost, ids: (u32, u32, u32, u32)) -> PropertyRow {
    let (id, label_ctl, label_id, control) = ids;
    let label = if label_ctl != 0 { ctl_or_str(host, label_ctl, label_id) } else { tr(host, label_id) };
    let options = host.list_lines(control);
    let selected = host.list_selection(control).filter(|&i| i < options.len()).unwrap_or(0);
    PropertyRow { id, label, value: PropertyValue::Cycle { options, selected } }
}

fn read_number_edit(host: &mut impl EditorSubscreensHost, control: u32) -> i32 {
    host.label_text(control).trim().parse::<i32>().unwrap_or(0)
}

impl Snapshot {
    /// Reads the live Scenario Editor sub-dialogs state from `host`. Empty live lists stay empty (no demo/placeholder data).
    pub fn read(host: &mut impl EditorSubscreensHost) -> Self {
        let active_subscreen = SubscreenKind::from_form_tab_index(host.active_tab_index());
        let status_text = host.label_text(CTL_LOAD_TEXT);
        let help_text = host.label_text(CTL_HELP_LABEL);

        let map_mode = if host.is_checked(CTL_MAP_RANDOM_RADIO) {
            MapMode::Random
        } else if host.is_checked(CTL_MAP_SEED_RADIO) {
            MapMode::ElevationFile
        } else {
            MapMode::Blank
        };
        let map_mode_labels = core::array::from_fn(|i| {
            let mode = MapMode::ALL[i];
            ctl_or_str(host, mode.radio_control(), mode.string_id())
        });
        let create_map_label = ctl_or_str(host, CTL_MAP_CREATE, IDS_CREATE_MAP);
        let map_props = vec![
            read_combo_row(host, (1, CTL_MAP_WIDTH_LABEL, IDS_MAP_WIDTH, CTL_MAP_WIDTH)),
            read_combo_row(host, (2, CTL_MAP_HEIGHT_LABEL, IDS_MAP_HEIGHT, CTL_MAP_HEIGHT)),
            read_combo_row(host, (3, 0, IDS_DEFAULT_TERRAIN, CTL_MAP_DEFAULT_TERRAIN)),
            read_combo_row(host, (4, CTL_MAP_STYLE_LABEL, IDS_MAP_STYLE, CTL_MAP_STYLE)),
            PropertyRow {
                id: 5,
                label: ctl_or_str(host, CTL_MAP_SEED_LABEL, IDS_SEED),
                value: PropertyValue::Number {
                    value: read_number_edit(host, CTL_MAP_SEED_EDIT),
                    min: 0,
                    max: 999_999,
                    step: 100,
                },
            },
            PropertyRow {
                id: 6,
                label: ctl_or_str(host, CTL_MAP_WATER_DEPTH_LABEL, IDS_WATER_DEPTH),
                value: PropertyValue::Number {
                    value: read_number_edit(host, CTL_MAP_WATER_DEPTH),
                    min: 0,
                    max: 64,
                    step: 1,
                },
            },
            PropertyRow {
                id: 7,
                label: ctl_or_str(host, CTL_MAP_LAND_HEIGHT_LABEL, IDS_LAND_HEIGHT),
                value: PropertyValue::Number {
                    value: read_number_edit(host, CTL_MAP_LAND_HEIGHT),
                    min: 0,
                    max: 64,
                    step: 1,
                },
            },
        ];

        let players_tab_labels = core::array::from_fn(|i| ctl_or_str(host, CTL_PLAYERS_TABS[i], IDS_PLAYERS_TABS[i]));
        let max_players_label = ctl_or_str(host, CTL_PLAYERS_MAX_LABEL, EE_SCREENS_SEPL_IDS_MAX_PLAYERS);
        let all_players_label = ctl_or_str(host, CTL_PLAYERS_ALL_LABEL, EE_SCREENS_SEPL_IDS_ALL_PLAYERS);
        let set_all_players_label = tr(host, IDS_SET_ALL_PLAYERS);
        let resources_label = ctl_or_str(host, CTL_PLAYERS_RES_TITLE, EE_SCREENS_SEPL_IDS_LOBBY_RESOURCES);
        let resource_col_labels = core::array::from_fn(|i| {
            ctl_or_str(host, CTL_PLAYERS_RES_COL_BASE + i as u32, EE_SCREENS_SEPL_IDS_RESOURCE_NAME_FIRST + i as u32)
        });
        let start_epoch_label = ctl_or_str(host, CTL_PLAYERS_START_EPOCH_LABEL, EE_SCREENS_SEPL_IDS_START_EPOCH);
        let end_epoch_label = ctl_or_str(host, CTL_PLAYERS_END_EPOCH_LABEL, EE_SCREENS_SEPL_IDS_END_EPOCH);

        let max_players_text = selected_list_text(host, CTL_PLAYERS_MAX_COMBO);
        let all_players_resources = core::array::from_fn(|i| host.label_text(CTL_PLAYERS_ALL_RES_BASE + i as u32));
        let all_players_start_epoch = selected_list_text(host, CTL_PLAYERS_ALL_START_EPOCH);
        let all_players_end_epoch = selected_list_text(host, CTL_PLAYERS_ALL_END_EPOCH);

        let human_str = tr(host, EE_SCREENS_SEPL_IDS_SE_HUMAN);
        let player_str = tr(host, EE_SCREENS_SEPL_IDS_SE_PLAYER);
        let mut player_rows = Vec::new();
        for p in 0..16u32 {
            let base = CTL_PLAYERS_ROW_BASE + p * CTL_PLAYERS_ROW_STRIDE;
            if !host.is_visible(base + 1) {
                continue;
            }
            let title = if p == 0 { human_str.clone() } else { format!("{player_str} {}", p + 1) };
            let resources = core::array::from_fn(|c| host.label_text(base + 1 + c as u32));
            let end_epoch = selected_list_text(host, base + 6);
            let start_epoch = selected_list_text(host, base + 7);
            let color_rgb = host.player_color_rgb(p as usize);
            player_rows.push(PlayerRowSnapshot { title, color_rgb, resources, start_epoch, end_epoch });
        }

        let cpu_str = tr(host, IDS_CPU);
        let players: Vec<PaletteItem> = host
            .list_lines(CTL_PLAYER_COMBO)
            .into_iter()
            .enumerate()
            .map(|(i, name)| PaletteItem::new(i as u32, if i == 0 { human_str.clone() } else { cpu_str.clone() }, name))
            .collect();
        let selected_player = host.list_selection(CTL_PLAYER_COMBO).filter(|&i| i < players.len()).unwrap_or(0) as u32;

        let mut diplomacy = [[DiplomaticStance::Neutral; 4]; 4];
        for (r, row) in diplomacy.iter_mut().enumerate() {
            for (c, cell) in row.iter_mut().enumerate() {
                *cell = host.diplomacy_stance(r, c).unwrap_or(if r == c {
                    DiplomaticStance::Ally
                } else {
                    DiplomaticStance::Neutral
                });
            }
        }

        let area_mode =
            if host.list_selection(CTL_AREA_MODE_COMBO) == Some(1) { AreaMode::TownTile } else { AreaMode::Rectangle };
        let area_mode_lines = host.list_lines(CTL_AREA_MODE_COMBO);
        let area_mode_labels = [
            area_mode_lines
                .first()
                .filter(|s| !s.is_empty())
                .cloned()
                .unwrap_or_else(|| tr(host, AreaMode::Rectangle.string_id())),
            area_mode_lines
                .get(1)
                .filter(|s| !s.is_empty())
                .cloned()
                .unwrap_or_else(|| tr(host, AreaMode::TownTile.string_id())),
        ];
        let area_list_labels = [tr(host, IDS_AREA_NEW), tr(host, IDS_AREA_DUPLICATE), tr(host, IDS_AREA_DELETE)];
        let area_sort_labels = [tr(host, IDS_UP), tr(host, IDS_DOWN), tr(host, IDS_SORT)];
        let area_center_label = ctl_or_str(host, CTL_AREA_CENTER_BTN, IDS_CENTER_CAMERA_ON_AREA);
        let areas_tree: Vec<TreeNode> = host
            .list_lines(CTL_AREA_ENTRY_LIST)
            .into_iter()
            .enumerate()
            .map(|(i, name)| TreeNode::leaf(i as u32 + 1, name))
            .collect();
        let selected_area =
            host.list_selection(CTL_AREA_ENTRY_LIST).filter(|&i| i < areas_tree.len()).map(|i| i as u32 + 1);
        let (area_rect, area_point, area_flags) = host.area_state();
        let mut area_props = vec![PropertyRow {
            id: 1,
            label: ctl_or_str(host, CTL_AREA_NAME_LABEL, IDS_AREA_NAME),
            value: PropertyValue::Text(host.label_text(CTL_AREA_NAME_EDIT)),
        }];
        if (area_flags & 2) != 0 {
            area_props.extend([
                PropertyRow {
                    id: 2,
                    label: "X1".into(),
                    value: PropertyValue::Number { value: area_rect[0].round() as i32, min: 0, max: 400, step: 1 },
                },
                PropertyRow {
                    id: 3,
                    label: "Y1".into(),
                    value: PropertyValue::Number { value: area_rect[1].round() as i32, min: 0, max: 400, step: 1 },
                },
                PropertyRow {
                    id: 4,
                    label: "X2".into(),
                    value: PropertyValue::Number { value: area_rect[2].round() as i32, min: 0, max: 400, step: 1 },
                },
                PropertyRow {
                    id: 5,
                    label: "Y2".into(),
                    value: PropertyValue::Number { value: area_rect[3].round() as i32, min: 0, max: 400, step: 1 },
                },
            ]);
        } else if (area_flags & 4) != 0 {
            area_props.extend([
                PropertyRow {
                    id: 2,
                    label: "X".into(),
                    value: PropertyValue::Number { value: area_point[0].round() as i32, min: 0, max: 400, step: 1 },
                },
                PropertyRow {
                    id: 3,
                    label: "Y".into(),
                    value: PropertyValue::Number { value: area_point[1].round() as i32, min: 0, max: 400, step: 1 },
                },
            ]);
        }

        let instr_import_label = ctl_or_str(host, CTL_INSTR_IMPORT, IDS_INSTR_IMPORT);
        let instr_export_label = ctl_or_str(host, CTL_INSTR_EXPORT, IDS_INSTR_EXPORT);
        let instruction_media_props = vec![
            read_combo_row(host, (1, CTL_INSTR_MAP_LABEL, IDS_INSTR_MAP, CTL_INSTR_MAP_FILES)),
            read_combo_row(host, (2, CTL_INSTR_MOVIE_LABEL, IDS_INSTR_MOVIE, CTL_INSTR_MOVIE_FILES)),
            read_combo_row(host, (3, CTL_INSTR_SOUND_LABEL, IDS_INSTR_SOUND, CTL_INSTR_SOUND_FILES)),
            PropertyRow {
                id: 4,
                label: ctl_or_str(host, CTL_INSTR_LOCALIZATION_LABEL, IDS_INSTR_LOCALIZATION),
                value: PropertyValue::Text(host.label_text(CTL_INSTR_LOCALIZATION)),
            },
        ];
        let instruction_text_props = vec![
            PropertyRow {
                id: 1,
                label: ctl_or_str(host, CTL_INSTR_TEXT_LABEL, IDS_INSTR_TEXT),
                value: PropertyValue::Text(host.label_text(CTL_INSTR_TEXT)),
            },
            PropertyRow {
                id: 2,
                label: ctl_or_str(host, CTL_INSTR_HINTS_LABEL, IDS_INSTR_HINTS),
                value: PropertyValue::Text(host.label_text(CTL_INSTR_HINTS)),
            },
            PropertyRow {
                id: 3,
                label: ctl_or_str(host, CTL_INSTR_AFTERMATH_LABEL, IDS_INSTR_AFTERMATH),
                value: PropertyValue::Text(host.label_text(CTL_INSTR_AFTERMATH)),
            },
        ];

        let groups_tree: Vec<TreeNode> = host
            .list_lines(CTL_UNIT_LIST)
            .into_iter()
            .enumerate()
            .map(|(i, name)| TreeNode::leaf(i as u32 + 1, name))
            .collect();
        let selected_group =
            host.list_selection(CTL_UNIT_LIST).filter(|&i| i < groups_tree.len()).map(|i| i as u32 + 1);

        let tech_player_label = ctl_or_str(host, CTL_TECH_PLAYER_LABEL, EE_SCREENS_SEPL_IDS_SE_PLAYER);
        let tech_unit_types_label = ctl_or_str(host, CTL_TECH_UNIT_TYPES_LABEL, EE_SCREENS_SEPL_IDS_UNIT_TYPES);
        let tech_enable_label = ctl_or_str(host, CTL_TECH_ENABLE_LABEL, EE_SCREENS_SEPL_IDS_ENABLE_TECHNOLOGIES);
        let tech_disable_label = ctl_or_str(host, CTL_TECH_DISABLE_LABEL, EE_SCREENS_SEPL_IDS_DISABLE_TECHNOLOGIES);
        let tech_type_labels = core::array::from_fn(|i| {
            ctl_or_str(host, CTL_TECH_UNIT_TYPE_BASE + i as u32, EE_SCREENS_SEPL_IDS_SE_UNIT_GROUP_FIRST + i as u32)
        });
        let tech_active_type = (0..4).find(|&i| host.is_checked(CTL_TECH_UNIT_TYPE_BASE + i as u32)).unwrap_or(0);
        let tech_enabled_items = host.list_lines(CTL_TECH_ENABLED_LIST);
        let tech_enabled_selection =
            host.list_selection(CTL_TECH_ENABLED_LIST).filter(|&i| i < tech_enabled_items.len());
        let tech_disabled_items = host.list_lines(CTL_TECH_DISABLED_LIST);
        let tech_disabled_selection =
            host.list_selection(CTL_TECH_DISABLED_LIST).filter(|&i| i < tech_disabled_items.len());
        const DEFAULT_TECH_ARROWS: [&str; 4] = [">", "<", ">>", "<<"];
        let tech_arrow_labels = core::array::from_fn(|i| {
            let s = host.label_text(CTL_TECH_SELECT_BASE + i as u32);
            if s.is_empty() {
                DEFAULT_TECH_ARROWS[i].to_string()
            } else {
                s
            }
        });
        let tech_display_epochs_label = ctl_or_str(host, CTL_TECH_DISPLAY_EPOCH, EE_SCREENS_SEPL_IDS_DISPLAY_EPOCHS);
        let tech_display_epochs = host.is_checked(CTL_TECH_DISPLAY_EPOCH);

        Self {
            active_subscreen,
            map_mode,
            map_mode_labels,
            create_map_label,
            map_props,
            players_page: PlayersPage::General,
            players_tab_labels,
            max_players_label,
            all_players_label,
            set_all_players_label,
            resources_label,
            resource_col_labels,
            start_epoch_label,
            end_epoch_label,
            max_players_text,
            all_players_resources,
            all_players_start_epoch,
            all_players_end_epoch,
            player_rows,
            players,
            selected_player,
            player_general_props: Vec::new(),
            player_ai_props: Vec::new(),
            game_option_props: Vec::new(),
            diplomacy,
            area_mode,
            area_mode_labels,
            area_list_labels,
            area_sort_labels,
            area_center_label,
            areas_tree,
            selected_area,
            area_props,
            instr_import_label,
            instr_export_label,
            instruction_media_props,
            instruction_text_props,
            groups_tree,
            selected_group,
            tech_player_label,
            tech_unit_types_label,
            tech_enable_label,
            tech_disable_label,
            tech_type_labels,
            tech_active_type,
            tech_enabled_items,
            tech_enabled_selection,
            tech_disabled_items,
            tech_disabled_selection,
            tech_arrow_labels,
            tech_display_epochs_label,
            tech_display_epochs,
            status_text,
            help_text,
        }
    }
}

/// GPU/CPU visual assets for [`EditorSubscreensScreen`].
#[derive(Clone, Debug)]
pub struct Assets {
    pub full_bg: iced_core::image::Handle,
    pub chrome: EditorChromeAssets,
}

impl Assets {
    /// Loads the tiled `scenfull` backdrop (`scenfull_1_1..3_4.png`) and shared editor chrome.
    pub fn load() -> Result<Self, String> {
        Ok(Self { full_bg: theme::tiled_background("scenfull", 4, 3)?, chrome: EditorChromeAssets::load()? })
    }
}

/// Actions dispatched from [`EditorSubscreensScreen::update`] to the UI thread (pure safe Rust, never `with_world_mut`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    /// Dispatch a scenario editor screen event through `screens::scenario_editor_ffi::dispatch`.
    ScenarioEvent(u32),
    /// Trigger a toolkit control's `ButtonUp` on the live `EEUIFScenarioEditor` form.
    TriggerControl(u32),
    /// Select a line in a toolkit list box / combo box control on the live `EEUIFScenarioEditor` form.
    SelectListLine { control: u32, line: usize },
    /// Select a player on the live `EEUIFScenarioEditor` form.
    SelectPlayer(usize),
}

/// Messages produced by [`EditorSubscreensScreen`] widgets.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Message {
    SelectSubscreen(SubscreenKind),
    // Map
    SelectMapMode(MapMode),
    MapPropertyChanged(PropertyChange),
    CreateMap,
    RandomizeSeed,
    // Players
    SelectPlayersPage(PlayersPage),
    SelectPlayer(u32),
    PlayerCategory(Option<String>),
    PlayerFilter(String),
    PlayerPropertyChanged(PropertyChange),
    CycleDiplomacy(usize, usize),
    // Areas
    SelectAreaMode(AreaMode),
    AreaTreeSelect(u32),
    AreaTreeToggle(u32),
    AreaPropertyChanged(PropertyChange),
    AreaListEvent(u32),
    CenterOnArea,
    // Instructions
    InstructionMediaChanged(PropertyChange),
    InstructionTextChanged(PropertyChange),
    ImportText,
    ExportText,
    FindText,
    // Groups (unit list)
    GroupTreeSelect(u32),
    // Tech (`screens/editor_players.rs:691-733`)
    SelectTechType(usize),
    SelectEnabledTech(usize),
    SelectDisabledTech(usize),
    TechMoveArrow(usize),
    ToggleDisplayEpochs,
    OpenCivBuilder,
    // Switch directly to a scenario editor form tab (0..=6)
    SwitchFormTab(usize),
    // Dialog close
    CloseDialog,
}

/// Applies a [`PropertyChange`] to the matching row in `rows`.
fn apply_property_change(rows: &mut [PropertyRow], change: PropertyChange) -> bool {
    let target_id = match &change {
        PropertyChange::Text(id, _)
        | PropertyChange::Number(id, _)
        | PropertyChange::Toggle(id, _)
        | PropertyChange::Cycle(id, _) => *id,
    };
    let Some(row) = rows.iter_mut().find(|r| r.id == target_id) else {
        return false;
    };
    match (change, &mut row.value) {
        (PropertyChange::Text(_, v), PropertyValue::Text(dst)) => *dst = v,
        (PropertyChange::Number(_, v), PropertyValue::Number { value, min, max, .. }) => *value = v.clamp(*min, *max),
        (PropertyChange::Toggle(_, v), PropertyValue::Toggle(dst)) => *dst = v,
        (PropertyChange::Cycle(_, idx), PropertyValue::Cycle { options, selected }) if idx < options.len() => {
            *selected = idx;
        }
        _ => return false,
    }
    true
}

/// The iced Scenario Editor Sub-Dialogs screen.
pub struct EditorSubscreensScreen {
    assets: Assets,
    snapshot: Snapshot,
    fonts: FontCache,
    player_category: Option<String>,
    player_filter: String,
}

impl EditorSubscreensScreen {
    pub fn new(assets: Assets, snapshot: Snapshot) -> Self {
        Self { assets, snapshot, fonts: FontCache::default(), player_category: None, player_filter: String::new() }
    }

    pub fn snapshot(&self) -> &Snapshot {
        &self.snapshot
    }

    pub fn set_snapshot(&mut self, snapshot: Snapshot) {
        self.snapshot = snapshot;
    }

    /// Processes a widget message, updating local state and returning zero or more UI-thread [`Action`]s.
    pub fn update(&mut self, message: Message) -> Vec<Action> {
        match message {
            Message::SelectSubscreen(kind) => {
                self.snapshot.active_subscreen = kind;
                let mut actions = Vec::new();
                if let Some(tab) = kind.form_tab_index() {
                    actions.push(Action::TriggerControl(CTL_TAB_BASE + tab));
                }
                if kind == SubscreenKind::Areas {
                    actions.push(Action::ScenarioEvent(EE_SCREENS_SE_SHOW_TAB));
                }
                actions
            }
            Message::SelectMapMode(mode) => {
                self.snapshot.map_mode = mode;
                vec![Action::TriggerControl(mode.radio_control())]
            }
            Message::MapPropertyChanged(change) => {
                apply_property_change(&mut self.snapshot.map_props, change);
                Vec::new()
            }
            Message::CreateMap => vec![Action::TriggerControl(CTL_MAP_CREATE)],
            Message::RandomizeSeed => {
                if let Some(row) = self.snapshot.map_props.iter_mut().find(|r| r.id == 5) {
                    if let PropertyValue::Number { value, min, max, .. } = &mut row.value {
                        *value =
                            ((*value).wrapping_mul(1103515245).wrapping_add(12345) & 0x000f_ffff).clamp(*min, *max);
                    }
                }
                Vec::new()
            }
            Message::SelectPlayersPage(page) => {
                self.snapshot.players_page = page;
                Vec::new()
            }
            Message::SelectPlayer(id) => {
                self.snapshot.selected_player = id;
                if let Some(p) = self.snapshot.players.iter().find(|p| p.id == id) {
                    if let Some(row) = self.snapshot.player_general_props.iter_mut().find(|r| r.id == 1) {
                        row.value = PropertyValue::Text(p.label.clone());
                    }
                }
                vec![Action::SelectPlayer(id as usize), Action::ScenarioEvent(EE_SCREENS_SE_NEW_PLAYER)]
            }
            Message::PlayerCategory(cat) => {
                self.player_category = cat;
                Vec::new()
            }
            Message::PlayerFilter(q) => {
                self.player_filter = q;
                Vec::new()
            }
            Message::PlayerPropertyChanged(change) => {
                match self.snapshot.players_page {
                    PlayersPage::General => {
                        apply_property_change(&mut self.snapshot.player_general_props, change);
                    }
                    PlayersPage::Ai => {
                        apply_property_change(&mut self.snapshot.player_ai_props, change);
                    }
                    PlayersPage::GameOptions => {
                        apply_property_change(&mut self.snapshot.game_option_props, change);
                    }
                    PlayersPage::Diplomacy => {}
                }
                Vec::new()
            }
            Message::CycleDiplomacy(a, b) => {
                if a < 4 && b < 4 && a != b {
                    let next = self.snapshot.diplomacy[a][b].next();
                    self.snapshot.diplomacy[a][b] = next;
                    self.snapshot.diplomacy[b][a] = next;
                }
                Vec::new()
            }
            Message::SelectAreaMode(mode) => {
                self.snapshot.area_mode = mode;
                vec![Action::ScenarioEvent(EE_SCREENS_SE_AREA_CHECK)]
            }
            Message::AreaTreeSelect(id) => {
                self.snapshot.selected_area = Some(id);
                Vec::new()
            }
            Message::AreaTreeToggle(id) => {
                toggle_tree_node(&mut self.snapshot.areas_tree, id);
                Vec::new()
            }
            Message::AreaPropertyChanged(change) => {
                apply_property_change(&mut self.snapshot.area_props, change);
                Vec::new()
            }
            Message::AreaListEvent(ev) => vec![Action::ScenarioEvent(ev)],
            Message::CenterOnArea => vec![Action::ScenarioEvent(EE_SCREENS_SE_CENTER_CAMERA_ON_AREA)],
            Message::InstructionMediaChanged(change) => {
                apply_property_change(&mut self.snapshot.instruction_media_props, change);
                Vec::new()
            }
            Message::InstructionTextChanged(change) => {
                apply_property_change(&mut self.snapshot.instruction_text_props, change);
                Vec::new()
            }
            Message::ImportText => vec![Action::TriggerControl(CTL_INSTR_IMPORT)],
            Message::ExportText => vec![Action::TriggerControl(CTL_INSTR_EXPORT)],
            Message::FindText => vec![Action::ScenarioEvent(EE_SCREENS_SE_FIND_TEXT)],
            Message::GroupTreeSelect(id) => {
                self.snapshot.selected_group = Some(id);
                if id > 0 {
                    vec![Action::SelectListLine { control: CTL_UNIT_LIST, line: (id - 1) as usize }]
                } else {
                    Vec::new()
                }
            }
            Message::SelectTechType(idx) => {
                if idx < 4 {
                    self.snapshot.tech_active_type = idx;
                    vec![Action::TriggerControl(CTL_TECH_UNIT_TYPE_BASE + idx as u32)]
                } else {
                    Vec::new()
                }
            }
            Message::SelectEnabledTech(idx) => {
                self.snapshot.tech_enabled_selection = Some(idx);
                vec![Action::SelectListLine { control: CTL_TECH_ENABLED_LIST, line: idx }]
            }
            Message::SelectDisabledTech(idx) => {
                self.snapshot.tech_disabled_selection = Some(idx);
                vec![Action::SelectListLine { control: CTL_TECH_DISABLED_LIST, line: idx }]
            }
            Message::TechMoveArrow(idx) => {
                if idx < 4 {
                    vec![Action::TriggerControl(CTL_TECH_SELECT_BASE + idx as u32)]
                } else {
                    Vec::new()
                }
            }
            Message::ToggleDisplayEpochs => {
                self.snapshot.tech_display_epochs = !self.snapshot.tech_display_epochs;
                vec![Action::TriggerControl(CTL_TECH_DISPLAY_EPOCH)]
            }
            Message::OpenCivBuilder => vec![Action::ScenarioEvent(EE_SCREENS_SE_OPEN_CIV_BUILDER)],
            Message::SwitchFormTab(idx) => vec![Action::TriggerControl(CTL_TAB_BASE + idx as u32)],
            Message::CloseDialog => vec![Action::TriggerControl(CTL_TAB_BASE + 2)], // Return to Terrain view
        }
    }

    fn editor_skin(&self) -> EditorWidgetSkin {
        EditorWidgetSkin {
            font: theme::sans(iced_core::font::Weight::Normal),
            text_size: 13.0,
            row_height: 24.0,
            ..EditorWidgetSkin::default()
        }
    }

    fn flat_skin(&self, active: bool) -> FlatButtonSkin {
        let mut s = theme::flat_button_skin(if active { 0.85 } else { 0.55 }, 13.0);
        if active {
            s.background = Color::from_rgba(0.18, 0.34, 0.54, 0.92);
            s.border_color = theme::BUTTON_FOCUS_COLOR;
            s.text_color = Color::from_rgb8(255, 240, 180);
        }
        s
    }

    /// Full-view editor tabs (`Players`, `Instructions`) cover the entire window.
    pub fn hit_rects(&self, size: Size) -> Vec<Rectangle> {
        vec![Rectangle { x: 0.0, y: 0.0, width: size.width, height: size.height }]
    }

    /// Builds the iced element tree for the active full-view Scenario Editor sub-screen (`scenfull` parchment backdrop).
    pub fn view<R: UiRenderer + 'static>(&self, size: Size) -> Element<'_, Message, R> {
        let sx = size.width / theme::DESIGN.width;
        let sy = size.height / theme::DESIGN.height;
        let mut layers: Vec<Element<'_, Message, R>> = Vec::with_capacity(32);

        // 1. Full-screen tiled parchment backdrop (`scenfull_1_1..3_4.png`)
        layers.push(
            image::Image::new(self.assets.full_bg.clone())
                .width(Length::Fill)
                .height(Length::Fill)
                .content_fit(ContentFit::Fill)
                .into(),
        );

        // 2. Active sub-screen body
        if self.snapshot.active_subscreen == SubscreenKind::Players {
            self.push_players_full_view::<R>(&mut layers, sx, sy);
        } else if self.snapshot.active_subscreen == SubscreenKind::Tech {
            self.push_tech_full_view::<R>(&mut layers, sx, sy);
        } else {
            let body: Element<'_, Message, R> = match self.snapshot.active_subscreen {
                SubscreenKind::Map => self.view_map(),
                SubscreenKind::Players | SubscreenKind::Tech => unreachable!(),
                SubscreenKind::Areas => self.view_areas(),
                SubscreenKind::Instructions => self.view_instructions(),
                SubscreenKind::Groups => self.view_groups(sx, sy),
            };
            let content_rect = Rectangle { x: 16.0 * sx, y: 16.0 * sy, width: 992.0 * sx, height: 700.0 * sy };
            layers.push(place_rect(content_rect, container(body).width(Length::Fill).height(Length::Fill)));
        }

        // 3. Bottom-left 7 tab icons + Civ Builder + bottom-right 6 toolbar icons (`se buttons.png`, no minimap)
        let active_tab_idx = self.snapshot.active_subscreen.form_tab_index().map(|i| i as usize);
        layers.extend(scenario_editor::view_editor_icon_strip::<Message, R>(
            &self.assets.chrome,
            sx,
            sy,
            active_tab_idx,
            Message::SwitchFormTab,
            Message::OpenCivBuilder,
            |act| match act {
                ToolbarAction::MenuExit => Message::CloseDialog,
                _ => Message::CloseDialog,
            },
        ));

        Stack::with_children(layers).width(Length::Fixed(size.width)).height(Length::Fixed(size.height)).into()
    }

    fn push_players_full_view<'a, R: UiRenderer + 'static>(
        &'a self,
        layers: &mut Vec<Element<'a, Message, R>>,
        sx: f32,
        sy: f32,
    ) {
        let place = |x: f32, y: f32, w: f32, h: f32, el: Element<'a, Message, R>| -> Element<'a, Message, R> {
            place_rect(Rectangle { x: x * sx, y: y * sy, width: w * sx, height: h * sy }, el)
        };
        let font = theme::sans(iced_core::font::Weight::Normal);
        let text_sz = (11.5 * sy).clamp(9.0, 16.0);
        let arrow = &self.assets.chrome.scroll_down_normal;
        let gold = Color::from_rgb8(255, 248, 32);
        let dark_bg = Color::from_rgba(0.0, 0.0, 0.0, 0.40);
        let text_layout = TextLayout {
            fonts: &self.fonts,
            window_height: sy * theme::DESIGN.height,
            designed_height: theme::DESIGN.height,
        };
        // `editor_sefmx.rs`: Players tab uses `gSeplScreenFont = gU531938` (Arial 14).
        let large_font = ControlFont::tahoma(14, false, FontScale::Table);

        let dark_hdr = |caption: &'a str, w: f32, h: f32| -> Element<'a, Message, R> {
            let rect = Rectangle { x: 0.0, y: 0.0, width: w * sx, height: h * sy };
            let inner: Element<'a, Message, R> =
                if let Some(placed) = text_layout.label(caption, rect, large_font, 0.0, Align::Center, false, gold) {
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

        let dark_label = |caption: &'a str, w: f32, h: f32| -> Element<'a, Message, R> {
            let rect = Rectangle { x: 0.0, y: 0.0, width: w * sx, height: h * sy };
            let inner: Element<'a, Message, R> =
                if let Some(placed) = text_layout.label(caption, rect, large_font, 0.0, Align::Left, false, gold) {
                    placed.width(Length::Fill).height(Length::Fill).into()
                } else {
                    container(text(caption).font(font).size(text_sz).color(gold))
                        .padding([0.0, 2.0 * sx])
                        .align_y(alignment::Vertical::Center)
                        .into()
                };
            container(inner)
                .width(Length::Fill)
                .height(Length::Fill)
                .style(move |_| container::Style {
                    background: Some(Background::Color(dark_bg)),
                    border: Border::default(),
                    ..container::Style::default()
                })
                .into()
        };

        let dark_cell = |value: &'a str, w: f32, h: f32| -> Element<'a, Message, R> {
            let rect = Rectangle { x: 0.0, y: 0.0, width: (w * sx - 4.0).max(1.0), height: (h * sy - 4.0).max(1.0) };
            let inner_text: Element<'a, Message, R> =
                if let Some(placed) = text_layout.label(value, rect, large_font, 0.0, Align::Left, false, gold) {
                    placed.width(Length::Fill).height(Length::Fill).into()
                } else {
                    container(text(value).font(font).size(text_sz).color(gold))
                        .padding([0.0, 2.0 * sx])
                        .align_y(alignment::Vertical::Center)
                        .into()
                };
            let inner = container(inner_text)
                .width(Length::Fill)
                .height(Length::Fill)
                .style(move |_| container::Style {
                    background: Some(Background::Color(dark_bg)),
                    border: Border::default(),
                    ..container::Style::default()
                })
                .into();
            theme::bevel_frame(inner, 2.0, true)
        };

        let dark_combo = |value: &'a str, w: f32| -> Element<'a, Message, R> {
            let box_w = (w * sx - 19.0 * sx - 4.0).max(1.0);
            let box_h = (19.0 * sy - 4.0).max(1.0);
            let rect = Rectangle { x: 0.0, y: 0.0, width: box_w, height: box_h };
            let inner_text: Element<'a, Message, R> =
                if let Some(placed) = text_layout.label(value, rect, large_font, 0.0, Align::Left, false, gold) {
                    placed.width(Length::Fill).height(Length::Fill).into()
                } else {
                    container(text(value).font(font).size(text_sz).color(gold))
                        .padding([0.0, 2.0 * sx])
                        .align_y(alignment::Vertical::Center)
                        .into()
                };
            let box_inner = container(inner_text)
                .width(Length::Fill)
                .height(Length::Fill)
                .style(move |_| container::Style {
                    background: Some(Background::Color(dark_bg)),
                    border: Border::default(),
                    ..container::Style::default()
                })
                .into();
            row![
                theme::bevel_frame(box_inner, 2.0, true),
                image::Image::new(arrow.clone())
                    .width(Length::Fixed(19.0 * sx))
                    .height(Length::Fixed(19.0 * sy))
                    .content_fit(ContentFit::Fill),
            ]
            .spacing(0.0)
            .align_y(alignment::Vertical::Center)
            .into()
        };

        let bevel_btn = |key: &'static str,
                         caption: &'a str,
                         w: f32,
                         h: f32,
                         sunken: bool,
                         on_press: Option<Message>|
         -> Element<'a, Message, R> {
            let inner_rect =
                Rectangle { x: 0.0, y: 0.0, width: (w * sx - 6.0).max(1.0), height: (h * sy - 6.0).max(1.0) };
            let label_el: Element<'a, Message, R> =
                if let Some(placed) = text_layout.button(caption, inner_rect, large_font, 0.0, Color::WHITE) {
                    placed.width(Length::Fill).height(Length::Fill).into()
                } else {
                    container(text(caption).font(font).size(text_sz).color(Color::WHITE))
                        .width(Length::Fill)
                        .height(Length::Fill)
                        .align_x(alignment::Horizontal::Center)
                        .align_y(alignment::Vertical::Center)
                        .into()
                };
            let mut b = button(label_el).padding(0).width(Length::Fill).height(Length::Fill).style(|_, status| {
                let bg = match status {
                    button::Status::Pressed => Color::from_rgba(0.12, 0.12, 0.12, 0.95),
                    _ => Color::BLACK,
                };
                button::Style {
                    background: Some(Background::Color(bg)),
                    text_color: Color::WHITE,
                    border: Border::default(),
                    ..button::Style::default()
                }
            });
            if let Some(msg) = on_press {
                b = b.on_press(msg);
            }
            theme::bevel_frame(ProbeWrap::new(key, caption.to_string(), b).into(), 3.0, sunken)
        };

        // Top 5 sub-tab buttons (`editor_players.rs:678-688`: x = 0, 150, 300, 450, 600; w = 150, h = 25, 3px bevel)
        let sub_tabs = [
            (PlayersPage::General, "esub_players_general"),
            (PlayersPage::Diplomacy, "esub_players_diplomacy"),
            (PlayersPage::Ai, "esub_players_ai"),
            (PlayersPage::General, "esub_tab_tech"),
            (PlayersPage::GameOptions, "esub_players_options"),
        ];
        for (i, (page, key)) in sub_tabs.into_iter().enumerate() {
            let msg =
                if i == 3 { Message::SelectSubscreen(SubscreenKind::Tech) } else { Message::SelectPlayersPage(page) };
            layers.push(place(
                i as f32 * 150.0,
                0.0,
                150.0,
                25.0,
                bevel_btn(key, self.snapshot.players_tab_labels[i].as_str(), 150.0, 25.0, i == 0, Some(msg)),
            ));
        }

        // Left column (`editor_players.rs:634, 662-671`, `editor_sepl.rs:533-535`:
        // Max Players x=5,y=25,w=125,h=16; combo y=47,w=124,h=19; All Players y=74,h=16; Set All Players y=91,w=100,h=25)
        layers.push(place(5.0, 25.0, 125.0, 16.0, dark_hdr(self.snapshot.max_players_label.as_str(), 125.0, 16.0)));
        layers.push(place(5.0, 47.0, 124.0, 19.0, dark_combo(self.snapshot.max_players_text.as_str(), 124.0)));
        layers.push(place(5.0, 74.0, 100.0, 16.0, dark_hdr(self.snapshot.all_players_label.as_str(), 100.0, 16.0)));
        layers.push(place(
            5.0,
            91.0,
            100.0,
            25.0,
            bevel_btn("esub_players_set_all", self.snapshot.set_all_players_label.as_str(), 100.0, 25.0, false, None),
        ));

        // Resources header & 5 columns (`editor_players.rs:633, 637`: x=145, w=290; cols x=145+c*55, w=55, y=50)
        layers.push(place(145.0, 25.0, 290.0, 16.0, dark_hdr(self.snapshot.resources_label.as_str(), 290.0, 16.0)));
        for c in 0..5 {
            layers.push(place(
                145.0 + c as f32 * 55.0,
                50.0,
                55.0,
                16.0,
                dark_hdr(self.snapshot.resource_col_labels[c].as_str(), 55.0, 16.0),
            ));
            layers.push(place(
                145.0 + c as f32 * 55.0,
                74.0,
                55.0,
                24.0,
                dark_cell(self.snapshot.all_players_resources[c].as_str(), 55.0, 24.0),
            ));
        }

        // Start Epoch / End Epoch headers & All Players combos (`editor_players.rs:640-641, 883-884`: x=440 & 620)
        layers.push(place(440.0, 50.0, 175.0, 16.0, dark_hdr(self.snapshot.start_epoch_label.as_str(), 175.0, 16.0)));
        layers.push(place(620.0, 50.0, 175.0, 16.0, dark_hdr(self.snapshot.end_epoch_label.as_str(), 175.0, 16.0)));
        layers.push(place(440.0, 74.0, 174.0, 19.0, dark_combo(self.snapshot.all_players_start_epoch.as_str(), 174.0)));
        layers.push(place(620.0, 74.0, 174.0, 19.0, dark_combo(self.snapshot.all_players_end_epoch.as_str(), 174.0)));

        // Live visible player rows (`editor_players.rs:675, 859, 895`, `editor_sepl.rs:539`:
        // y = 130 + r * 26, title label x=5,w=100,h=24 (no bevel); color swatch x=110,w=25,h=25 (3px raised bevel))
        for (r, row_data) in self.snapshot.player_rows.iter().enumerate() {
            let y = 130.0 + r as f32 * 26.0;
            layers.push(place(5.0, y, 100.0, 24.0, dark_label(row_data.title.as_str(), 100.0, 24.0)));
            let [cr, cg, cb] = row_data.color_rgb;
            let swatch = Color::from_rgb8(cr, cg, cb);
            let swatch_inner = container(Space::new().width(Length::Fill).height(Length::Fill))
                .width(Length::Fill)
                .height(Length::Fill)
                .style(move |_| container::Style {
                    background: Some(Background::Color(swatch)),
                    border: Border::default(),
                    ..container::Style::default()
                })
                .into();
            layers.push(place(110.0, y, 25.0, 25.0, theme::bevel_frame(swatch_inner, 3.0, false)));
            for (c, val) in row_data.resources.iter().enumerate() {
                layers.push(place(145.0 + c as f32 * 55.0, y, 55.0, 24.0, dark_cell(val.as_str(), 55.0, 24.0)));
            }
            layers.push(place(440.0, y, 174.0, 19.0, dark_combo(row_data.start_epoch.as_str(), 174.0)));
            layers.push(place(620.0, y, 174.0, 19.0, dark_combo(row_data.end_epoch.as_str(), 174.0)));
        }
    }

    fn view_map<R: UiRenderer + 'static>(&self) -> Element<'_, Message, R> {
        let mut mode_row = row![].spacing(6.0);
        for (i, mode) in MapMode::ALL.into_iter().enumerate() {
            let active = self.snapshot.map_mode == mode;
            mode_row = mode_row.push(flat_btn::<R>(
                self.flat_skin(active),
                mode.probe_key(),
                self.snapshot.map_mode_labels[i].as_str(),
                Message::SelectMapMode(mode),
                Length::Fixed(130.0),
                Length::Fixed(28.0),
            ));
        }

        let props = PropertyGrid::new(
            self.editor_skin(),
            "esub_map_props",
            &self.snapshot.map_props,
            Message::MapPropertyChanged,
        )
        .width(Length::Fill)
        .height(Length::Fill)
        .view::<R>();

        let actions = row![
            Space::new().width(Length::Fill),
            flat_btn::<R>(
                self.flat_skin(true),
                "esub_map_create_btn",
                self.snapshot.create_map_label.as_str(),
                Message::CreateMap,
                Length::Fixed(150.0),
                Length::Fixed(30.0),
            ),
        ]
        .spacing(8.0);

        column![mode_row, props, actions].spacing(8.0).width(Length::Fill).height(Length::Fill).into()
    }

    fn view_areas<R: UiRenderer + 'static>(&self) -> Element<'_, Message, R> {
        let tree = TreeView::new(
            self.editor_skin(),
            "esub_areas_tree",
            &self.snapshot.areas_tree,
            self.snapshot.selected_area,
            Message::AreaTreeSelect,
            Message::AreaTreeToggle,
        )
        .width(Length::Fill)
        .height(Length::Fill)
        .view::<R>();

        let list_btns = row![
            flat_btn::<R>(
                self.flat_skin(false),
                "esub_area_new",
                self.snapshot.area_list_labels[0].as_str(),
                Message::AreaListEvent(EE_SCREENS_SE_NEW_ENTRY),
                Length::Fill,
                Length::Fixed(26.0),
            ),
            flat_btn::<R>(
                self.flat_skin(false),
                "esub_area_dup",
                self.snapshot.area_list_labels[1].as_str(),
                Message::AreaListEvent(EE_SCREENS_SE_DUPLICATE_ENTRY),
                Length::Fill,
                Length::Fixed(26.0),
            ),
            flat_btn::<R>(
                self.flat_skin(false),
                "esub_area_del",
                self.snapshot.area_list_labels[2].as_str(),
                Message::AreaListEvent(EE_SCREENS_SE_DELETE_ENTRY),
                Length::Fill,
                Length::Fixed(26.0),
            ),
            flat_btn::<R>(
                self.flat_skin(false),
                "esub_area_up",
                self.snapshot.area_sort_labels[0].as_str(),
                Message::AreaListEvent(EE_SCREENS_SE_INC_PRIORITY),
                Length::Fixed(34.0),
                Length::Fixed(26.0),
            ),
            flat_btn::<R>(
                self.flat_skin(false),
                "esub_area_down",
                self.snapshot.area_sort_labels[1].as_str(),
                Message::AreaListEvent(EE_SCREENS_SE_DEC_PRIORITY),
                Length::Fixed(44.0),
                Length::Fixed(26.0),
            ),
            flat_btn::<R>(
                self.flat_skin(false),
                "esub_area_sort",
                self.snapshot.area_sort_labels[2].as_str(),
                Message::AreaListEvent(EE_SCREENS_SE_ALPHA_SORT),
                Length::Fixed(40.0),
                Length::Fixed(26.0),
            ),
        ]
        .spacing(4.0);

        let left = column![tree, list_btns].spacing(6.0).width(Length::FillPortion(2)).height(Length::Fill);

        let mode_row = row![
            flat_btn::<R>(
                self.flat_skin(self.snapshot.area_mode == AreaMode::Rectangle),
                "esub_area_mode_rect",
                self.snapshot.area_mode_labels[0].as_str(),
                Message::SelectAreaMode(AreaMode::Rectangle),
                Length::Fill,
                Length::Fixed(28.0),
            ),
            flat_btn::<R>(
                self.flat_skin(self.snapshot.area_mode == AreaMode::TownTile),
                "esub_area_mode_town",
                self.snapshot.area_mode_labels[1].as_str(),
                Message::SelectAreaMode(AreaMode::TownTile),
                Length::Fill,
                Length::Fixed(28.0),
            ),
        ]
        .spacing(6.0);

        let props = PropertyGrid::new(
            self.editor_skin(),
            "esub_area_props",
            &self.snapshot.area_props,
            Message::AreaPropertyChanged,
        )
        .view::<R>();

        let center_btn = flat_btn::<R>(
            self.flat_skin(true),
            "esub_area_center",
            self.snapshot.area_center_label.as_str(),
            Message::CenterOnArea,
            Length::Fill,
            Length::Fixed(30.0),
        );

        let right =
            column![mode_row, props, center_btn].spacing(8.0).width(Length::FillPortion(3)).height(Length::Fill);

        row![left, right].spacing(10.0).width(Length::Fill).height(Length::Fill).into()
    }

    fn view_instructions<R: UiRenderer + 'static>(&self) -> Element<'_, Message, R> {
        let media = PropertyGrid::new(
            self.editor_skin(),
            "esub_instr_media",
            &self.snapshot.instruction_media_props,
            Message::InstructionMediaChanged,
        )
        .height(Length::Fixed(130.0))
        .view::<R>();

        let texts = PropertyGrid::new(
            self.editor_skin(),
            "esub_instr_texts",
            &self.snapshot.instruction_text_props,
            Message::InstructionTextChanged,
        )
        .height(Length::Fill)
        .view::<R>();

        let actions = row![
            flat_btn::<R>(
                self.flat_skin(false),
                "esub_instr_import",
                self.snapshot.instr_import_label.as_str(),
                Message::ImportText,
                Length::Fixed(120.0),
                Length::Fixed(28.0),
            ),
            flat_btn::<R>(
                self.flat_skin(false),
                "esub_instr_export",
                self.snapshot.instr_export_label.as_str(),
                Message::ExportText,
                Length::Fixed(120.0),
                Length::Fixed(28.0),
            ),
            flat_btn::<R>(
                self.flat_skin(false),
                "esub_instr_find",
                "///",
                Message::FindText,
                Length::Fixed(64.0),
                Length::Fixed(28.0),
            ),
            Space::new().width(Length::Fill),
        ]
        .spacing(8.0);

        column![media, texts, actions].spacing(8.0).width(Length::Fill).height(Length::Fill).into()
    }

    /// Renders the Groups / Units list (`CTL_UNIT_LIST`, `0x3f1`) using the toolkit's `EE_SCREENS_SEPL_FONT_530`
    /// (`ControlFont::tahoma(12, false, FontScale::Table)`), yellow foreground on `YELLOW_BG` (`0.40`), blue
    /// selection highlight, and sunken 2px bevel frame (`screens/editor_unit.rs:351-359`).
    fn view_groups<R: UiRenderer + 'static>(&self, sx: f32, sy: f32) -> Element<'_, Message, R> {
        let font = theme::sans(iced_core::font::Weight::Normal);
        let text_sz = (12.0 * sy).clamp(9.0, 16.0);
        let gold = Color::from_rgb8(255, 248, 32);
        let dark_bg = Color::from_rgba(0.0, 0.0, 0.0, 0.40);
        let sel_blue = Color::from_rgb8(0, 0, 255);
        let text_layout = TextLayout {
            fonts: &self.fonts,
            window_height: sy * theme::DESIGN.height,
            designed_height: theme::DESIGN.height,
        };
        let unit_font = ControlFont::tahoma(12, false, FontScale::Table);
        let row_h = (18.0 * sy).max(14.0);
        let row_rect = Rectangle { x: 0.0, y: 0.0, width: (980.0 * sx).max(1.0), height: row_h };

        let mut rows = column![].spacing(0.0).width(Length::Fill);
        for node in &self.snapshot.groups_tree {
            let is_sel = self.snapshot.selected_group == Some(node.id);
            let row_label: Element<'_, Message, R> = if let Some(placed) =
                text_layout.label(node.label.as_str(), row_rect, unit_font, 0.0, Align::Left, false, gold)
            {
                placed.width(Length::Fill).height(Length::Fixed(row_h)).into()
            } else {
                container(text(node.label.as_str()).font(font).size(text_sz).color(gold))
                    .width(Length::Fill)
                    .height(Length::Fixed(row_h))
                    .align_y(alignment::Vertical::Center)
                    .padding([0.0, 4.0 * sx])
                    .into()
            };
            let row_btn = button(row_label)
                .width(Length::Fill)
                .padding([0.0, 4.0 * sx])
                .on_press(Message::GroupTreeSelect(node.id))
                .style(move |_, status| {
                    let bg = if is_sel {
                        sel_blue
                    } else if matches!(status, button::Status::Hovered) {
                        Color::from_rgba(0.0, 0.0, 0.75, 0.45)
                    } else {
                        Color::TRANSPARENT
                    };
                    button::Style {
                        background: Some(Background::Color(bg)),
                        text_color: gold,
                        border: Border::default(),
                        ..button::Style::default()
                    }
                });
            rows = rows.push(row_btn);
        }

        let inner = container(scrollable(rows).height(Length::Fill)).width(Length::Fill).height(Length::Fill).style(
            move |_| container::Style {
                background: Some(Background::Color(dark_bg)),
                border: Border::default(),
                ..container::Style::default()
            },
        );
        let list_box = theme::bevel_frame(inner.into(), 2.0, true);

        let label = self
            .snapshot
            .selected_group
            .and_then(|id| self.snapshot.groups_tree.iter().find(|n| n.id == id))
            .map(|n| n.label.clone())
            .unwrap_or_default();
        ProbeWrap::new("esub_groups_tree", label, list_box).into()
    }

    /// Renders the Tech view at the toolkit's exact absolute positions and styling (`screens/editor_players.rs:691-733`):
    /// - `page_label` headers (`0x145` Player, `0x146` Unit Types, `0x147` Enable, `0x148` Disable) using the
    ///   screen's `gSeplScreenFont` (`gU531938` = Tahoma 14) in yellow on `YELLOW_BG` (`0.40`)
    /// - 4 unit-type radio buttons (`0x14a..=0x14d`) at `x=5, y=220..`, `140x24` (+2px gap)
    /// - `Display Epochs` checkbox (`0x15e`) at `(5, 370, 150x20)` in `EE_SCREENS_SEPL_FONT_538`
    /// - 2 tech lists (`0x154`, `0x155`) at `(245, 74, 250x450)` and `(545, 74, 250x450)` with sunken 2px bevel
    /// - 4 beveled select/arrow buttons (`0x156..=0x159`) at `x=500, y=[240, 271, 302, 333]`, `40x25`
    fn push_tech_full_view<'a, R: UiRenderer + 'static>(
        &'a self,
        layers: &mut Vec<Element<'a, Message, R>>,
        sx: f32,
        sy: f32,
    ) {
        let place = |x: f32, y: f32, w: f32, h: f32, el: Element<'a, Message, R>| -> Element<'a, Message, R> {
            place_rect(Rectangle { x: x * sx, y: y * sy, width: w * sx, height: h * sy }, el)
        };
        let font = theme::sans(iced_core::font::Weight::Normal);
        let text_sz = (11.5 * sy).clamp(9.0, 16.0);
        let gold = Color::from_rgb8(255, 248, 32);
        let dark_bg = Color::from_rgba(0.0, 0.0, 0.0, 0.40);
        let sel_blue = Color::from_rgb8(0, 0, 255);
        let text_layout = TextLayout {
            fonts: &self.fonts,
            window_height: sy * theme::DESIGN.height,
            designed_height: theme::DESIGN.height,
        };
        // `editor_players.rs:691-733` + `editor_sefmx.rs`: Tech page uses `gSeplScreenFont = gU531938` (Tahoma 14).
        let large_font = ControlFont::tahoma(14, false, FontScale::Table);

        let make_hdr = |label: &'a str, w: f32, h: f32, centered: bool| -> Element<'a, Message, R> {
            let rect = Rectangle { x: 0.0, y: 0.0, width: w * sx, height: h * sy };
            let align = if centered { Align::Center } else { Align::Left };
            let inner: Element<'a, Message, R> =
                if let Some(placed) = text_layout.label(label, rect, large_font, 0.0, align, false, gold) {
                    placed.width(Length::Fill).height(Length::Fill).into()
                } else {
                    container(text(label).font(font).size(text_sz).color(gold))
                        .padding([0.0, 2.0 * sx])
                        .align_y(alignment::Vertical::Center)
                        .into()
                };
            let mut c = container(inner).width(Length::Fill).height(Length::Fill).style(move |_| container::Style {
                background: Some(Background::Color(dark_bg)),
                border: Border::default(),
                ..container::Style::default()
            });
            if centered {
                c = c.align_x(alignment::Horizontal::Center);
            }
            c.into()
        };

        // Player label (`0x145`, x=5, y=50, w=140) & Unit Types label (`0x146`, x=5, y=200, w=140)
        layers.push(place(
            5.0,
            50.0,
            140.0,
            18.0,
            ProbeWrap::new(
                "esub_tech_player_label",
                self.snapshot.tech_player_label.as_str(),
                make_hdr(self.snapshot.tech_player_label.as_str(), 140.0, 18.0, false),
            )
            .into(),
        ));
        layers.push(place(
            5.0,
            200.0,
            140.0,
            18.0,
            make_hdr(self.snapshot.tech_unit_types_label.as_str(), 140.0, 18.0, false),
        ));

        // 4 unit-type radio buttons (`0x14a..=0x14d`, x=5, y=220 + i*26, 140x24; `EE_SCREENS_SEPL_UNIT_TYPE`)
        let type_keys = ["esub_tech_type_0", "esub_tech_type_1", "esub_tech_type_2", "esub_tech_type_3"];
        let radio_label_rect = Rectangle { x: 0.0, y: 0.0, width: (120.0 * sx).max(1.0), height: 24.0 * sy };
        for (i, key) in type_keys.into_iter().enumerate() {
            let y = 220.0 + i as f32 * 26.0;
            let active = self.snapshot.tech_active_type == i;
            let radio_icon = if active {
                &self.assets.chrome.controls.radio.checked
            } else {
                &self.assets.chrome.controls.radio.unchecked
            };
            let caption = self.snapshot.tech_type_labels[i].as_str();
            let lbl_el: Element<'a, Message, R> = if let Some(placed) =
                text_layout.label(caption, radio_label_rect, large_font, 0.0, Align::Left, false, gold)
            {
                placed.width(Length::Fill).height(Length::Fill).into()
            } else {
                text(caption).font(font).size(text_sz).color(gold).into()
            };
            let radio_row = row![
                image::Image::new(radio_icon.clone())
                    .width(Length::Fixed(16.0 * sx))
                    .height(Length::Fixed(16.0 * sy))
                    .content_fit(ContentFit::Fill),
                container(lbl_el).width(Length::Fill).height(Length::Fill).align_y(alignment::Vertical::Center).style(
                    move |_| container::Style {
                        background: Some(Background::Color(dark_bg)),
                        border: Border::default(),
                        ..container::Style::default()
                    },
                ),
            ]
            .spacing(3.0 * sx)
            .align_y(alignment::Vertical::Center);
            let radio_btn = button(radio_row)
                .padding(0)
                .width(Length::Fill)
                .height(Length::Fill)
                .style(|_, _| button::Style {
                    background: None,
                    text_color: Color::from_rgb8(255, 248, 32),
                    border: Border::default(),
                    ..button::Style::default()
                })
                .on_press(Message::SelectTechType(i));
            layers.push(place(5.0, y, 140.0, 24.0, ProbeWrap::new(key, caption, radio_btn).into()));
        }

        // Display Epochs checkbox (`0x15e`, x=5, y=370, w=150; `EE_SCREENS_SEPL_FONT_538` + `YELLOW_BG`)
        let chk_icon = if self.snapshot.tech_display_epochs {
            &self.assets.chrome.controls.checkbox.checked
        } else {
            &self.assets.chrome.controls.checkbox.unchecked
        };
        let chk_rect = Rectangle { x: 0.0, y: 0.0, width: (130.0 * sx).max(1.0), height: 20.0 * sy };
        let chk_lbl: Element<'a, Message, R> = if let Some(placed) = text_layout.label(
            self.snapshot.tech_display_epochs_label.as_str(),
            chk_rect,
            large_font,
            0.0,
            Align::Left,
            false,
            gold,
        ) {
            placed.width(Length::Fill).height(Length::Fill).into()
        } else {
            text(self.snapshot.tech_display_epochs_label.as_str()).font(font).size(text_sz).color(gold).into()
        };
        let chk_row = row![
            image::Image::new(chk_icon.clone())
                .width(Length::Fixed(16.0 * sx))
                .height(Length::Fixed(16.0 * sy))
                .content_fit(ContentFit::Fill),
            chk_lbl,
        ]
        .spacing(4.0 * sx)
        .align_y(alignment::Vertical::Center);
        let chk_btn = button(chk_row)
            .width(Length::Fill)
            .height(Length::Fill)
            .padding([0.0, 2.0 * sx])
            .style(move |_, _| button::Style {
                background: Some(Background::Color(dark_bg)),
                text_color: gold,
                border: Border::default(),
                ..button::Style::default()
            })
            .on_press(Message::ToggleDisplayEpochs);
        layers.push(place(
            5.0,
            370.0,
            150.0,
            20.0,
            ProbeWrap::new("esub_tech_display_epochs", self.snapshot.tech_display_epochs_label.as_str(), chk_btn)
                .into(),
        ));

        // Enable / Disable Technologies headers (`0x147` at x=245, `0x148` at x=545; y=50, 250x20)
        layers.push(place(
            245.0,
            50.0,
            250.0,
            20.0,
            make_hdr(self.snapshot.tech_enable_label.as_str(), 250.0, 20.0, true),
        ));
        layers.push(place(
            545.0,
            50.0,
            250.0,
            20.0,
            make_hdr(self.snapshot.tech_disable_label.as_str(), 250.0, 20.0, true),
        ));

        let row_h = (19.0 * sy).max(14.0);
        let list_row_rect = Rectangle { x: 0.0, y: 0.0, width: (242.0 * sx).max(1.0), height: row_h };
        let tech_list_box = |title: &'a str,
                             items: &'a [String],
                             selected: Option<usize>,
                             probe_key: &'static str,
                             on_select: fn(usize) -> Message|
         -> Element<'a, Message, R> {
            let mut rows = column![].spacing(0.0).width(Length::Fill);
            for (idx, item) in items.iter().enumerate() {
                let is_sel = selected == Some(idx);
                let item_lbl: Element<'a, Message, R> = if let Some(placed) =
                    text_layout.label(item.as_str(), list_row_rect, large_font, 0.0, Align::Left, false, gold)
                {
                    placed.width(Length::Fill).height(Length::Fixed(row_h)).into()
                } else {
                    container(text(item.as_str()).font(font).size(text_sz).color(gold))
                        .width(Length::Fill)
                        .height(Length::Fixed(row_h))
                        .align_y(alignment::Vertical::Center)
                        .padding([0.0, 4.0 * sx])
                        .into()
                };
                let row_btn =
                    button(item_lbl).width(Length::Fill).padding([0.0, 4.0 * sx]).on_press(on_select(idx)).style(
                        move |_, status| {
                            let bg = if is_sel {
                                sel_blue
                            } else if matches!(status, button::Status::Hovered) {
                                Color::from_rgba(0.0, 0.0, 0.75, 0.45)
                            } else {
                                Color::TRANSPARENT
                            };
                            button::Style {
                                background: Some(Background::Color(bg)),
                                text_color: gold,
                                border: Border::default(),
                                ..button::Style::default()
                            }
                        },
                    );
                rows = rows.push(row_btn);
            }
            let inner = container(scrollable(rows).height(Length::Fill))
                .width(Length::Fill)
                .height(Length::Fill)
                .style(move |_| container::Style {
                    background: Some(Background::Color(dark_bg)),
                    border: Border::default(),
                    ..container::Style::default()
                });
            let list_box = theme::bevel_frame(inner.into(), 2.0, true);
            ProbeWrap::new(probe_key, title.to_string(), list_box).into()
        };

        // 2 tech lists (`0x154` at x=245, `0x155` at x=545; y=74, 250x450)
        layers.push(place(
            245.0,
            74.0,
            250.0,
            450.0,
            tech_list_box(
                self.snapshot.tech_enable_label.as_str(),
                &self.snapshot.tech_enabled_items,
                self.snapshot.tech_enabled_selection,
                "esub_tech_enabled_list",
                Message::SelectEnabledTech,
            ),
        ));
        layers.push(place(
            545.0,
            74.0,
            250.0,
            450.0,
            tech_list_box(
                self.snapshot.tech_disable_label.as_str(),
                &self.snapshot.tech_disabled_items,
                self.snapshot.tech_disabled_selection,
                "esub_tech_disabled_list",
                Message::SelectDisabledTech,
            ),
        ));

        // 4 beveled arrow buttons (`0x156..=0x159`, x=500, y=[240, 271, 302, 333], 40x25; `EE_SCREENS_SEPL_SELECT`)
        let arrow_keys = ["esub_tech_arrow_0", "esub_tech_arrow_1", "esub_tech_arrow_2", "esub_tech_arrow_3"];
        let arrow_inner_rect =
            Rectangle { x: 0.0, y: 0.0, width: (40.0 * sx - 6.0).max(1.0), height: (25.0 * sy - 6.0).max(1.0) };
        for (k, (key, y)) in arrow_keys.into_iter().zip([240.0, 271.0, 302.0, 333.0]).enumerate() {
            let caption = self.snapshot.tech_arrow_labels[k].as_str();
            let label_el: Element<'a, Message, R> =
                if let Some(placed) = text_layout.button(caption, arrow_inner_rect, large_font, 0.0, Color::WHITE) {
                    placed.width(Length::Fill).height(Length::Fill).into()
                } else {
                    container(text(caption).font(font).size(text_sz).color(Color::WHITE))
                        .width(Length::Fill)
                        .height(Length::Fill)
                        .align_x(alignment::Horizontal::Center)
                        .align_y(alignment::Vertical::Center)
                        .into()
                };
            let btn = button(label_el)
                .padding(0)
                .width(Length::Fill)
                .height(Length::Fill)
                .style(|_, status| {
                    let bg = match status {
                        button::Status::Pressed => Color::from_rgba(0.12, 0.12, 0.12, 0.95),
                        _ => Color::BLACK,
                    };
                    button::Style {
                        background: Some(Background::Color(bg)),
                        text_color: Color::WHITE,
                        border: Border::default(),
                        ..button::Style::default()
                    }
                })
                .on_press(Message::TechMoveArrow(k));
            layers.push(place(
                500.0,
                y,
                40.0,
                25.0,
                ProbeWrap::new(key, caption.to_string(), theme::bevel_frame(btn.into(), 3.0, false)).into(),
            ));
        }
    }
}

fn flat_btn<'a, R: UiRenderer + 'a>(
    skin: FlatButtonSkin,
    key: &'static str,
    label: &'a str,
    msg: Message,
    width: Length,
    height: Length,
) -> Element<'a, Message, R> {
    container(FlatButton::new(skin, key, label).on_press(msg)).width(width).height(height).into()
}

fn place_rect<'a, M: 'a, R: UiRenderer + 'a>(
    rect: Rectangle,
    content: impl Into<Element<'a, M, R>>,
) -> Element<'a, M, R> {
    theme::place(content, rect.x, rect.y, Length::Fixed(rect.width), Length::Fixed(rect.height))
}

#[cfg(test)]
#[path = "editor_subscreens_tests.rs"]
mod tests;
