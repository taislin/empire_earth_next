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

use crate::screens::editor_area::{AreaMode, TriggerArea};
use std::collections::BTreeMap;

use ee_iced::{
    toggle_tree_node, BevelRect, EditorWidgetSkin, Element, FlatButton, FlatButtonSkin, PaletteItem, ProbeWrap,
    PropertyChange, PropertyGrid, PropertyRow, PropertyValue, TreeNode, TreeView, UiRenderer,
};
use iced_core::{alignment, Background, Border, Color, ContentFit, Length, Rectangle, Size};
use iced_widget::{button, column, container, image, mouse_area, row, scrollable, text, text_input, Space, Stack};

use super::scenario_editor::{self, EditorChromeAssets, ToolbarAction};
use super::theme;
use super::toolkit_text::{Align, ControlFont, FontCache, TextLayout};
use crate::gamecpp::startup::{FONT_ARIAL18, FONT_U531930, FONT_U531934, FONT_U531938};
use crate::screens::editor_groups::{TAB_INSTRUCTIONS, TAB_MAP, TAB_PLAYERS, TAB_TRIGGERS, TAB_UNITS};
use crate::screens::editor_players::{
    PlayerPage, TechArrow, TechFilter, EE_SCREENS_SEPL_IDS_ALL_PLAYERS, EE_SCREENS_SEPL_IDS_DISABLE_TECHNOLOGIES,
    EE_SCREENS_SEPL_IDS_DISPLAY_EPOCHS, EE_SCREENS_SEPL_IDS_ENABLE_TECHNOLOGIES, EE_SCREENS_SEPL_IDS_END_EPOCH,
    EE_SCREENS_SEPL_IDS_LOBBY_RESOURCES, EE_SCREENS_SEPL_IDS_MAX_PLAYERS, EE_SCREENS_SEPL_IDS_RESOURCE_NAME_FIRST,
    EE_SCREENS_SEPL_IDS_SE_ACTIVE, EE_SCREENS_SEPL_IDS_SE_CIVILIZATION, EE_SCREENS_SEPL_IDS_SE_HUMAN,
    EE_SCREENS_SEPL_IDS_SE_PLAYER, EE_SCREENS_SEPL_IDS_START_EPOCH, EE_SCREENS_SEPL_IDS_UNIT_TYPES,
};
use crate::screens::scenario_editor::{
    EE_SCREENS_SE_ALPHA_SORT, EE_SCREENS_SE_CENTER_CAMERA_ON_AREA, EE_SCREENS_SE_DEC_PRIORITY,
    EE_SCREENS_SE_DELETE_ENTRY, EE_SCREENS_SE_DUPLICATE_ENTRY, EE_SCREENS_SE_INC_PRIORITY, EE_SCREENS_SE_NEW_ENTRY,
    EE_SCREENS_SE_NEW_PLAYER, EE_SCREENS_SE_OPEN_CIV_BUILDER,
};
use help::HelpPopup;

mod instructions;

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
pub const CTL_PLAYERS_MAX_COMBO: u32 = 0x15c;
pub const CTL_PLAYERS_ALL_RES_BASE: u32 = 400;
pub const CTL_PLAYERS_ALL_END_EPOCH: u32 = 405;
pub const CTL_PLAYERS_ALL_START_EPOCH: u32 = 406;
pub const CTL_PLAYERS_ALL_CIV: u32 = 407;
pub const CTL_PLAYERS_ROW_BASE: u32 = 418;
pub const CTL_PLAYERS_ROW_STRIDE: u32 = 24;
/// A player row's controls from its base (`make_row`'s order): resources `+ 1..=+ 5`, end epoch, start epoch,
/// civilization, name, ..., the AI engine.
pub const ROW_RESOURCES: u32 = 1;
pub const ROW_END_EPOCH: u32 = 6;
pub const ROW_START_EPOCH: u32 = 7;
pub const ROW_CIV: u32 = 8;
pub const ROW_NAME: u32 = 9;
pub const ROW_COLOR: u32 = 10;
pub const ROW_CPU_ONLY: u32 = 11;
pub const ROW_SHARED_LOS: u32 = 12;
pub const ROW_ENGINE: u32 = 13;
/// A player row's eight AI check boxes from `+ 14`, its citizen percentage slider and the slider's count label.
pub const ROW_AI_FIRST: u32 = 14;
pub const ROW_SLIDER: u32 = 22;
pub const ROW_SLIDER_LABEL: u32 = 23;
/// The All Players row (ids from 400, no title, name or colour): its AI check boxes, slider and count label.
pub const CTL_PLAYERS_ALL_AI_FIRST: u32 = 408;
pub const CTL_PLAYERS_ALL_SLIDER: u32 = 416;
pub const CTL_PLAYERS_ALL_SLIDER_LABEL: u32 = 417;
/// The options page's sliders (the game's unit limit, the wonders for victory) and its five check boxes.
pub use crate::screens::editor_players::options::{
    CHECKS as CTL_OPT_CHECKS, UNIT_LIMIT as CTL_OPT_UNIT_LIMIT, WONDERS as CTL_OPT_WONDERS,
};
/// The diplomacy grid's first button: the upper triangle's pairs from here in `pair_index` order.
pub const CTL_PLAYERS_DIPLOMACY_BASE: u32 = crate::screens::editor_players::DIPLOMACY_FIRST;
pub const CTL_TECH_ENABLED_LIST: u32 = 0x154;
pub const CTL_TECH_DISABLED_LIST: u32 = 0x155;
pub const CTL_UNIT_LIST: u32 = 0x3f1;
pub const CTL_INSTR_MAP_LABEL: u32 = 0x44c;
pub const CTL_INSTR_MAP_FILES: u32 = 0x44d;
pub const CTL_INSTR_MOVIE_LABEL: u32 = 0x44e;
pub const CTL_INSTR_MOVIE_FILES: u32 = 0x44f;
pub const CTL_INSTR_SOUND_LABEL: u32 = 0x450;
pub const CTL_INSTR_SOUND_FILES: u32 = 0x451;
pub const CTL_INSTR_TEXT_LABEL: u32 = 0x452;
/// The Instructions tab's three file combo boxes (map image, movie, sound over).
pub const INSTR_FILE_COMBOS: [u32; 3] = [CTL_INSTR_MAP_FILES, CTL_INSTR_MOVIE_FILES, CTL_INSTR_SOUND_FILES];
pub const CTL_INSTR_TEXT: u32 = 0x453;
pub const CTL_INSTR_HINTS: u32 = 0x457;
/// History has its own model key despite sharing the original Hints control id.
pub const CTL_INSTR_HISTORY: u32 = crate::screens::editor_instructions::HISTORY;
/// The Instructions tab's text boxes: Enter runs the box's own Enter (the `///` text lookup's screen event).
pub const INSTR_TEXT_BOXES: [u32; 3] = [CTL_INSTR_TEXT, CTL_INSTR_HINTS, CTL_INSTR_HISTORY];
pub const CTL_INSTR_IMPORT: u32 = 0x458;
pub const CTL_INSTR_EXPORT: u32 = 0x459;
pub const CTL_INSTR_LOCALIZATION_LABEL: u32 = 0x45a;
pub const CTL_INSTR_LOCALIZATION: u32 = crate::screens::editor_instructions::LOCALIZATION;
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
const IDS_SET_ALL_PLAYERS: u32 = 20522;
const IDS_WATER_DEPTH: u32 = 30484;
const IDS_LAND_HEIGHT: u32 = 30485;
const IDS_INSTR_MAP: u32 = 20543;
const IDS_INSTR_MOVIE: u32 = 20544;
const IDS_INSTR_SOUND: u32 = 20545;
const IDS_INSTR_TEXT: u32 = 20549;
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

pub use crate::screens::editor_map::MapMode;

impl MapMode {
    pub const fn string_id(self) -> u32 {
        match self {
            MapMode::Blank => IDS_BLANK,
            MapMode::Random => IDS_RANDOM,
            MapMode::Seeded => IDS_SEED,
        }
    }

    pub const fn probe_key(self) -> &'static str {
        match self {
            MapMode::Blank => "esub_map_mode_blank",
            MapMode::Random => "esub_map_mode_random",
            MapMode::Seeded => "esub_map_mode_elev",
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
    fn map_mode(&mut self) -> MapMode {
        MapMode::from_checked(|control| self.is_checked(control))
    }
    fn is_visible(&mut self, _control: u32) -> bool {
        false
    }
    fn slider_value(&mut self, _control: u32) -> Option<i32> {
        None
    }
    /// The slider's thumb (the toolkit's thumb rectangle: left, top, right, bottom), if it is a slider.
    fn slider_thumb(&mut self, _control: u32) -> Option<[i32; 4]> {
        None
    }
    fn display_epochs(&mut self) -> bool {
        false
    }
    fn tech_filter(&mut self) -> TechFilter {
        TechFilter::default()
    }
    fn players_page(&mut self) -> usize {
        0
    }
    fn active_tab_index(&mut self) -> usize;
    fn game_options(&mut self) -> Option<crate::screens::editor_players::options::GameOptions> {
        None
    }
    fn diplomacy_grid(&mut self) -> Option<(crate::screens::editor_players::DiplomacyGrid, usize)> {
        None
    }
    fn diplomacy_stance(&mut self, _a: usize, _b: usize) -> Option<DiplomaticStance> {
        None
    }
    fn player_color_rgb(&mut self, _player_idx: usize) -> [u8; 3] {
        [0, 0, 0]
    }
    fn trigger_draft(&mut self) -> crate::screens::editor_tscreen::TriggerDraft {
        Default::default()
    }
    fn trigger_entries(&mut self) -> crate::screens::editor_tscreen::TriggerEntries {
        crate::screens::editor_tscreen::TriggerEntries::default()
    }
    fn area_state(&mut self) -> TriggerArea {
        TriggerArea::default()
    }
    /// The editor form's help label as the toolkit shows it (none while hidden).
    fn help_popup(&mut self) -> Option<HelpPopup> {
        None
    }
    /// List `control`'s window and its scroll bar's thumb, as the toolkit holds them.
    fn tech_marks(&mut self, _control: u32) -> Vec<usize> {
        Vec::new()
    }
    fn list_scroll(&mut self, _control: u32) -> Option<scroll::ListScroll> {
        None
    }
}

/// Live data for one visible player row across Players Page 1, Page 2, and AI Settings (`editor_players.rs`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PlayerRowSnapshot {
    /// The row's first control id (`CTL_PLAYERS_ROW_BASE + player * CTL_PLAYERS_ROW_STRIDE`): its resource cells are
    /// `+ 1..=+ 5`, end and start epoch `+ 6`, `+ 7`, civilization `+ 8`, name `+ 9`, AI engine `+ 13`.
    pub control_base: u32,
    pub title: String,
    pub color_rgb: [u8; 3],
    pub resources: [String; 5],
    pub start_epoch: String,
    pub end_epoch: String,
    // Page 2 (`editor_players.rs:979-993`)
    pub name: String,
    pub civilization: String,
    pub cpu_only_visible: bool,
    pub cpu_only: bool,
    pub shared_los_visible: bool,
    pub shared_los: bool,
    pub engine_visible: bool,
    pub engine: String,
    // AI Settings (`editor_players.rs:994-1003`)
    pub ai_visible: bool,
    pub ai_flags: [bool; 8],
    pub ai_citizen_pct: i32,
    pub ai_citizen_text: String,
    /// The citizen percentage slider's thumb (left and right edges, the toolkit's).
    pub ai_citizen_thumb: Option<[i32; 4]>,
}

/// A shown button of the options page's diplomacy grid: players `row` and `col` (1-based, `row < col`), allied or
/// enemies (`EESEUIBDiplomacy`'s state 0 or 1).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DiplomacyCell {
    pub control: u32,
    pub row: u32,
    pub col: u32,
    pub allies: bool,
    /// A click or a scenario load makes the pair visible.
    pub drawn: bool,
}

impl DiplomacyCell {
    /// The button's place (`make_game_page`: 23 x 23, 25 pixels apart, column `col` at `(col - 1) * 25 + 274`,
    /// row `row` at `(row - 1) * 25 + 125`).
    pub fn rect(&self) -> [f32; 4] {
        [(self.col - 1) as f32 * 25.0 + 274.0, (self.row - 1) as f32 * 25.0 + 125.0, 23.0, 23.0]
    }
}

/// The diplomacy grid's buttons in their making order: each pair `row < col` of the 16 players.
pub fn diplomacy_pairs() -> impl Iterator<Item = (u32, u32, u32)> {
    (1..=16u32).flat_map(|row| {
        let first = crate::screens::editor_players::pair_index(row);
        (row + 1..=16).map(move |col| (CTL_PLAYERS_DIPLOMACY_BASE + first + (col - row - 1), row, col))
    })
}

/// A toolkit combo box's lines and selected line (its list's), read for the drop-down the iced combo opens.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ComboSnapshot {
    pub lines: Vec<String>,
    pub selected: Option<usize>,
}

/// Live data for the Players > Options & Diplomacy page (`editor_players.rs:735-846`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GameOptionsPageSnapshot {
    pub diplomacy_title: String,
    pub options_title: String,
    pub player_count: usize,
    pub player_names: Vec<String>,
    pub unit_limit_label: String,
    pub unit_limit_value: i32,
    pub unit_limit_text: String,
    pub per_player_label: String,
    pub per_player_text: String,
    pub wonders_label: String,
    pub wonders_value: i32,
    pub wonders_text: String,
    pub check_labels: [String; 5],
    pub check_values: [bool; 5],
    pub unit_limit_thumb: Option<[i32; 4]>,
    pub wonders_thumb: Option<[i32; 4]>,
    /// The diplomacy grid's shown buttons.
    pub diplomacy_cells: Vec<DiplomacyCell>,
}

/// Live data for the Instructions full-view tab (`editor_instructions.rs`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct InstructionsFullSnapshot {
    pub map_label: String,
    pub map_file: String,
    pub movie_label: String,
    pub movie_file: String,
    pub sound_label: String,
    pub sound_file: String,
    pub instructions_label: String,
    pub instructions_text: String,
    pub hints_label: String,
    pub hints_text: String,
    pub history_label: String,
    pub history_text: String,
    pub localization_label: String,
    pub localization_text: String,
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
    pub all_players_civ: String,
    pub all_players_ai_flags: [bool; 8],
    pub all_players_ai_pct: i32,
    pub all_players_ai_text: String,
    pub all_players_ai_thumb: Option<[i32; 4]>,
    pub page2_player_label: String,
    pub page2_civ_label: String,
    pub page2_los_labels: [String; 4],
    pub ai_headers: [String; 9],
    pub player_rows: Vec<PlayerRowSnapshot>,
    /// The lines of the combo boxes the Players and Instructions tabs show, by control id (the drop-downs).
    pub combos: BTreeMap<u32, ComboSnapshot>,
    pub game_options_page: GameOptionsPageSnapshot,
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
    pub instr_full: InstructionsFullSnapshot,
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
    pub tech_marks: [Vec<usize>; 2],
    pub tech_enabled_items: Vec<String>,
    pub tech_enabled_selection: Option<usize>,
    pub tech_disabled_items: Vec<String>,
    pub tech_disabled_selection: Option<usize>,
    pub tech_display_epochs_label: String,
    pub tech_display_epochs: bool,
    // Status
    pub status_text: String,
    /// The editor form's help label, while it shows.
    pub help_popup: Option<HelpPopup>,
    /// The tech page's lists' windows and scroll bars, by control id.
    pub list_scroll: BTreeMap<u32, scroll::ListScroll>,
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
        let mut active_subscreen = SubscreenKind::from_form_tab_index(host.active_tab_index());
        let live_players_page = host.players_page();
        let players_page = if active_subscreen == SubscreenKind::Players {
            match live_players_page {
                1 => PlayersPage::Diplomacy,
                2 => PlayersPage::Ai,
                3 => {
                    active_subscreen = SubscreenKind::Tech;
                    PlayersPage::General
                }
                4 => PlayersPage::GameOptions,
                _ => PlayersPage::General,
            }
        } else {
            PlayersPage::General
        };
        let status_text = host.label_text(CTL_LOAD_TEXT);
        let help_popup = host.help_popup();
        let list_scroll = if active_subscreen == SubscreenKind::Tech {
            [CTL_TECH_ENABLED_LIST, CTL_TECH_DISABLED_LIST]
                .into_iter()
                .filter_map(|c| host.list_scroll(c).map(|l| (c, l)))
                .collect()
        } else {
            BTreeMap::new()
        };
        let help_text = host.label_text(CTL_HELP_LABEL);

        let map_mode = host.map_mode();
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

        let players_tab_labels = core::array::from_fn(|i| tr(host, PlayerPage::ALL[i].string()));
        let max_players_label = tr(host, EE_SCREENS_SEPL_IDS_MAX_PLAYERS);
        let all_players_label = tr(host, EE_SCREENS_SEPL_IDS_ALL_PLAYERS);
        let set_all_players_label = tr(host, IDS_SET_ALL_PLAYERS);
        let resources_label = tr(host, EE_SCREENS_SEPL_IDS_LOBBY_RESOURCES);
        let resource_col_labels =
            core::array::from_fn(|i| tr(host, EE_SCREENS_SEPL_IDS_RESOURCE_NAME_FIRST + i as u32));
        let start_epoch_label = tr(host, EE_SCREENS_SEPL_IDS_START_EPOCH);
        let end_epoch_label = tr(host, EE_SCREENS_SEPL_IDS_END_EPOCH);

        let max_players_text = selected_list_text(host, CTL_PLAYERS_MAX_COMBO);
        let all_players_resources = core::array::from_fn(|i| host.label_text(CTL_PLAYERS_ALL_RES_BASE + i as u32));
        let all_players_start_epoch = selected_list_text(host, CTL_PLAYERS_ALL_START_EPOCH);
        let all_players_end_epoch = selected_list_text(host, CTL_PLAYERS_ALL_END_EPOCH);

        let opt_ctl_or_str = |host: &mut dyn EditorSubscreensHost, id: u32, fallback: &str| -> String {
            let s = host.string(id);
            if s.is_empty() {
                fallback.to_string()
            } else {
                s
            }
        };

        let all_players_civ = selected_list_text(host, CTL_PLAYERS_ALL_CIV);
        let all_players_ai_flags = core::array::from_fn(|k| host.is_checked(CTL_PLAYERS_ALL_AI_FIRST + k as u32));
        let all_players_ai_pct = host.slider_value(CTL_PLAYERS_ALL_SLIDER).unwrap_or(0).clamp(0, 100);
        let all_players_ai_thumb = host.slider_thumb(CTL_PLAYERS_ALL_SLIDER);
        let all_players_ai_text = {
            let s = host.label_text(CTL_PLAYERS_ALL_SLIDER_LABEL);
            if s.is_empty() {
                all_players_ai_pct.to_string()
            } else {
                s
            }
        };
        let mut heading = |id: u32, fallback: &str| {
            let text = host.string(id);
            if text.is_empty() {
                fallback.to_string()
            } else {
                text
            }
        };
        let page2_player_label = heading(EE_SCREENS_SEPL_IDS_SE_PLAYER, "Player");
        let page2_civ_label = heading(EE_SCREENS_SEPL_IDS_SE_CIVILIZATION, "Civilization");
        let page2_los_labels =
            core::array::from_fn(|k| heading(IDS_CPU + k as u32, ["CPU", "Only", "Shared", "LOS"][k]));
        const AI_FALLBACKS: [&str; 9] = [
            "Active",
            "Cheat",
            "Attack",
            "Defend",
            "Build/Repair",
            "Explore",
            "Ignore",
            "Gather",
            "Citizen Percentage",
        ];
        let ai_headers = core::array::from_fn(|k| heading(EE_SCREENS_SEPL_IDS_SE_ACTIVE + k as u32, AI_FALLBACKS[k]));

        let human_str = tr(host, EE_SCREENS_SEPL_IDS_SE_HUMAN);
        let player_str = tr(host, EE_SCREENS_SEPL_IDS_SE_PLAYER);
        let mut player_rows = Vec::new();
        for p in 0..16u32 {
            let base = CTL_PLAYERS_ROW_BASE + p * CTL_PLAYERS_ROW_STRIDE;
            if !host.is_visible(base + 1) && !host.is_visible(base + 9) && !host.is_visible(base + 10) {
                continue;
            }
            let title = if p == 0 { human_str.clone() } else { format!("{player_str} {}", p + 1) };
            let resources = core::array::from_fn(|c| host.label_text(base + ROW_RESOURCES + c as u32));
            let end_epoch = selected_list_text(host, base + ROW_END_EPOCH);
            let start_epoch = selected_list_text(host, base + ROW_START_EPOCH);
            let civilization = selected_list_text(host, base + ROW_CIV);
            let name = host.label_text(base + ROW_NAME);
            let color_rgb = host.player_color_rgb(p as usize);
            let cpu_only_visible = host.is_visible(base + ROW_CPU_ONLY);
            let cpu_only = host.is_checked(base + ROW_CPU_ONLY);
            let shared_los_visible = host.is_visible(base + ROW_SHARED_LOS);
            let shared_los = host.is_checked(base + ROW_SHARED_LOS);
            let engine_visible = host.is_visible(base + ROW_ENGINE);
            let engine = selected_list_text(host, base + ROW_ENGINE);
            let ai_visible = host.is_visible(base + ROW_AI_FIRST);
            let ai_flags = core::array::from_fn(|k| host.is_checked(base + ROW_AI_FIRST + k as u32));
            let ai_citizen_pct = host.slider_value(base + ROW_SLIDER).unwrap_or(0).clamp(0, 100);
            let ai_citizen_thumb = host.slider_thumb(base + ROW_SLIDER);
            let ai_citizen_text = {
                let s = host.label_text(base + ROW_SLIDER_LABEL);
                if s.is_empty() {
                    ai_citizen_pct.to_string()
                } else {
                    s
                }
            };
            player_rows.push(PlayerRowSnapshot {
                control_base: base,
                title,
                color_rgb,
                resources,
                start_epoch,
                end_epoch,
                name,
                civilization,
                cpu_only_visible,
                cpu_only,
                shared_los_visible,
                shared_los,
                engine_visible,
                engine,
                ai_visible,
                ai_flags,
                ai_citizen_pct,
                ai_citizen_text,
                ai_citizen_thumb,
            });
        }

        // Game Options & Mutual Diplomacy page (`editor_players.rs:735-846`)
        let (grid, opt_player_count) = match host.diplomacy_grid() {
            Some((grid, count)) => (Some(grid), count),
            None => (None, player_rows.len().max(2)),
        };
        let mut opt_player_names = Vec::with_capacity(opt_player_count.saturating_sub(1));
        for i in 0..opt_player_count.saturating_sub(1).min(15) {
            let lbl = grid.as_ref().map(|g| g.names[i].clone()).unwrap_or_default();
            opt_player_names.push(if lbl.is_empty() && i == 0 { human_str.clone() } else { lbl });
        }
        let options = host.game_options();
        let unit_limit_value = options.map_or(500, |o| o.population.value);
        let unit_limit_thumb = options.map(|o| o.population.thumb());
        let unit_limit_text = unit_limit_value.to_string();
        let per_player_text = (unit_limit_value / opt_player_count.max(1) as i32).to_string();
        let wonders_value = options.map_or(3, |o| o.wonders.value);
        let wonders_thumb = options.map(|o| o.wonders.thumb());
        let wonders_text = wonders_value.to_string();
        const OPT_CHECK_IDS: [(u32, &str); 5] = [
            (30451, "Victory Allowed"),
            (30452, "Teams Locked"),
            (30453, "Cheat Codes"),
            (30454, "Unit Improvements"),
            (30493, "Use Carbon Resource"),
        ];
        let game_options_page = GameOptionsPageSnapshot {
            diplomacy_title: opt_ctl_or_str(
                host,
                crate::screens::editor_players::EE_SCREENS_SEPL_IDS_MUTUAL_DIPLOMACY_SETTINGS,
                "Mutual Diplomacy Settings",
            ),
            options_title: opt_ctl_or_str(
                host,
                crate::screens::editor_players::EE_SCREENS_SEPL_IDS_GAME_OPTIONS,
                "Game Options",
            ),
            player_count: opt_player_count,
            player_names: opt_player_names,
            unit_limit_label: opt_ctl_or_str(host, 30448, "Game Unit Limit"),
            unit_limit_value,
            unit_limit_text,
            per_player_label: opt_ctl_or_str(host, 30449, "Per Player"),
            per_player_text,
            wonders_label: opt_ctl_or_str(host, 30450, "Wonders For Victory"),
            wonders_value,
            wonders_text,
            check_labels: core::array::from_fn(|k| opt_ctl_or_str(host, OPT_CHECK_IDS[k].0, OPT_CHECK_IDS[k].1)),
            check_values: options.map_or([false; 5], |o| o.checks),
            unit_limit_thumb,
            wonders_thumb,
            diplomacy_cells: diplomacy_pairs()
                .filter_map(|(control, row, col)| {
                    let (allies, drawn) = if let Some(grid) = grid.as_ref() {
                        if col as usize > opt_player_count {
                            return None;
                        }
                        let pair = grid.stance(control)?;
                        (pair.allies, pair.drawn)
                    } else {
                        if !host.is_visible(control) {
                            return None;
                        }
                        (
                            host.diplomacy_stance(row as usize - 1, col as usize - 1) == Some(DiplomaticStance::Ally),
                            false,
                        )
                    };
                    Some(DiplomacyCell { control, row, col, allies, drawn })
                })
                .collect(),
        };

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
                if let Some(grid) = grid.as_ref().filter(|_| r != c) {
                    let (a, b) = (r.min(c), r.max(c));
                    let id = CTL_PLAYERS_DIPLOMACY_BASE
                        + crate::screens::editor_players::pair_index(a as u32 + 1)
                        + (b - a - 1) as u32;
                    *cell = if grid.stance(id).is_some_and(|p| p.allies) {
                        DiplomaticStance::Ally
                    } else {
                        DiplomaticStance::Enemy
                    };
                    continue;
                }
                *cell = host.diplomacy_stance(r, c).unwrap_or(if r == c {
                    DiplomaticStance::Ally
                } else {
                    DiplomaticStance::Neutral
                });
            }
        }

        let area = host.area_state();
        let area_mode = area.mode;
        let area_mode_labels = [tr(host, IDS_SELECT_RECT_AREA), tr(host, IDS_SELECT_TOWN_TILE)];
        let area_list_labels = [tr(host, IDS_AREA_NEW), tr(host, IDS_AREA_DUPLICATE), tr(host, IDS_AREA_DELETE)];
        let area_sort_labels = [tr(host, IDS_UP), tr(host, IDS_DOWN), tr(host, IDS_SORT)];
        let area_center_label = tr(host, IDS_CENTER_CAMERA_ON_AREA);
        let entries = host.trigger_entries();
        let areas_tree: Vec<TreeNode> =
            entries.names.iter().enumerate().map(|(i, name)| TreeNode::leaf(i as u32 + 1, name.clone())).collect();
        let selected_area = entries.selected.filter(|&i| (i as usize) < areas_tree.len()).map(|i| i + 1);
        let (area_rect, area_point) = (area.rectangle, area.point);
        let mut area_props = vec![PropertyRow {
            id: 1,
            label: tr(host, IDS_AREA_NAME),
            value: PropertyValue::Text(String::from_utf8_lossy(&host.trigger_draft().name).into_owned()),
        }];
        if area.has_rectangle {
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
        } else if area.has_point {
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
        let instr_full = InstructionsFullSnapshot {
            map_label: ctl_or_str(host, CTL_INSTR_MAP_LABEL, IDS_INSTR_MAP),
            map_file: selected_list_text(host, CTL_INSTR_MAP_FILES),
            movie_label: ctl_or_str(host, CTL_INSTR_MOVIE_LABEL, IDS_INSTR_MOVIE),
            movie_file: selected_list_text(host, CTL_INSTR_MOVIE_FILES),
            sound_label: ctl_or_str(host, CTL_INSTR_SOUND_LABEL, IDS_INSTR_SOUND),
            sound_file: selected_list_text(host, CTL_INSTR_SOUND_FILES),
            instructions_label: ctl_or_str(host, CTL_INSTR_TEXT_LABEL, IDS_INSTR_TEXT),
            instructions_text: host.label_text(CTL_INSTR_TEXT),
            hints_label: tr(host, IDS_INSTR_HINTS),
            hints_text: host.label_text(CTL_INSTR_HINTS),
            history_label: opt_ctl_or_str(host, 20555, "History"),
            history_text: host.label_text(CTL_INSTR_HISTORY),
            localization_label: ctl_or_str(host, CTL_INSTR_LOCALIZATION_LABEL, IDS_INSTR_LOCALIZATION),
            localization_text: host.label_text(CTL_INSTR_LOCALIZATION),
        };
        let groups_tree: Vec<TreeNode> = host
            .list_lines(CTL_UNIT_LIST)
            .into_iter()
            .enumerate()
            .map(|(i, name)| TreeNode::leaf(i as u32 + 1, name))
            .collect();
        let selected_group =
            host.list_selection(CTL_UNIT_LIST).filter(|&i| i < groups_tree.len()).map(|i| i as u32 + 1);

        let tech_player_label = tr(host, EE_SCREENS_SEPL_IDS_SE_PLAYER);
        let tech_unit_types_label = tr(host, EE_SCREENS_SEPL_IDS_UNIT_TYPES);
        let tech_enable_label = tr(host, EE_SCREENS_SEPL_IDS_ENABLE_TECHNOLOGIES);
        let tech_disable_label = tr(host, EE_SCREENS_SEPL_IDS_DISABLE_TECHNOLOGIES);
        let tech_type_labels = TechFilter::ALL.map(|filter| tr(host, filter.string()));
        let tech_active_type = host.tech_filter() as usize;
        let tech_enabled_items = host.list_lines(CTL_TECH_ENABLED_LIST);
        let tech_enabled_selection =
            host.list_selection(CTL_TECH_ENABLED_LIST).filter(|&i| i < tech_enabled_items.len());
        let tech_disabled_items = host.list_lines(CTL_TECH_DISABLED_LIST);
        let tech_disabled_selection =
            host.list_selection(CTL_TECH_DISABLED_LIST).filter(|&i| i < tech_disabled_items.len());
        let tech_display_epochs_label = tr(host, EE_SCREENS_SEPL_IDS_DISPLAY_EPOCHS);
        let tech_display_epochs = host.display_epochs();

        // the drop-downs' lines, for the tabs that show combo boxes
        let mut combo_ids = Vec::new();
        if active_subscreen == SubscreenKind::Players {
            combo_ids.extend([CTL_PLAYERS_MAX_COMBO, CTL_PLAYERS_ALL_END_EPOCH, CTL_PLAYERS_ALL_START_EPOCH]);
            combo_ids.push(CTL_PLAYERS_ALL_CIV);
            for r in &player_rows {
                let b = r.control_base;
                combo_ids.extend([b + ROW_END_EPOCH, b + ROW_START_EPOCH, b + ROW_CIV, b + ROW_ENGINE]);
            }
        } else if active_subscreen == SubscreenKind::Instructions {
            combo_ids.extend(INSTR_FILE_COMBOS);
        } else if active_subscreen == SubscreenKind::Tech {
            combo_ids.push(CTL_PLAYER_COMBO);
        }
        let combos = combo_ids
            .into_iter()
            .map(|c| {
                let lines = host.list_lines(c);
                let selected = host.list_selection(c).filter(|&i| i < lines.len());
                (c, ComboSnapshot { lines, selected })
            })
            .collect();

        Self {
            active_subscreen,
            map_mode,
            map_mode_labels,
            create_map_label,
            map_props,
            players_page,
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
            all_players_civ,
            all_players_ai_flags,
            all_players_ai_pct,
            all_players_ai_text,
            all_players_ai_thumb,
            page2_player_label,
            page2_civ_label,
            page2_los_labels,
            ai_headers,
            player_rows,
            combos,
            game_options_page,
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
            instr_full,
            groups_tree,
            selected_group,
            tech_player_label,
            tech_unit_types_label,
            tech_enable_label,
            tech_disable_label,
            tech_type_labels,
            tech_active_type,
            tech_marks: if active_subscreen == SubscreenKind::Tech {
                [host.tech_marks(CTL_TECH_ENABLED_LIST), host.tech_marks(CTL_TECH_DISABLED_LIST)]
            } else {
                Default::default()
            },
            tech_enabled_items,
            tech_enabled_selection,
            tech_disabled_items,
            tech_disabled_selection,
            tech_display_epochs_label,
            tech_display_epochs,
            status_text,
            help_popup,
            list_scroll,
            help_text,
        }
    }
}

/// The drop-down's border (the list's 2 px sunken bevel), line pitch and selection colour, measured at 1024 x 768.
const LIST_BORDER: f32 = 2.0;
const LIST_LINE_PITCH: f32 = 17.0;
const LIST_SELECTION: Color = Color::from_rgb(0.0, 0.0, 1.0);
/// Players lists allow 400 pixels, with a separate 16-line limit for the max players box.
const LIST_MAX_HEIGHT: f32 = 400.0;
const LIST_MAX_HEIGHT_MAX_PLAYERS: f32 = 16.0 * LIST_LINE_PITCH;
/// The Instructions tab's file combo boxes' width.
const INSTR_COMBO_WIDTH: f32 = 151.0;
/// The form's height the toolkit lays the list out in (`OpenListBox`'s window height).
const FORM_HEIGHT: f32 = 768.0;

/// `UIComboBox::OpenListBox`'s list for a combo box at `y` (its 19-pixel text box from there) with `lines` lines
/// and the limit `max` -> its top and height (drawn pixels): below the text box when it fits or there is more room
/// below, else above; never taller than the room on that side.
pub fn dropdown_rect(y: f32, lines: usize, max: f32) -> (f32, f32) {
    let wanted = (lines as f32 * LIST_LINE_PITCH + 2.0 * LIST_BORDER + 1.0).min(max);
    let tb_bottom = y + 18.0;
    let below = FORM_HEIGHT - tb_bottom - 1.0;
    let above = y - 1.0;
    if wanted > below && below < above {
        let h = wanted.min(above);
        (y - 1.0 - h, h + 1.0)
    } else {
        (tb_bottom + 1.0, wanted.min(below) + 1.0)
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
    ChooseEntry(u32),
    SetAreaMode(AreaMode),
    SelectPlayerPage(PlayerPage),
    SetAllPlayers,
    SelectTechFilter(TechFilter),
    SetDisplayEpochs(bool),
    ToggleDiplomacy(u32),
    MoveTechnology(TechArrow),
    /// Dispatch a scenario editor screen event through `screens::scenario_editor_ffi::dispatch`.
    ScenarioEvent(u32),
    ShowTriggerTab(super::editor_triggers::TriggerSubScreen),
    /// Trigger a toolkit control's `ButtonUp` on the live `EEUIFScenarioEditor` form.
    TriggerControl(u32),
    /// Select a line in a toolkit list box / combo box control on the live `EEUIFScenarioEditor` form.
    SelectListLine {
        control: u32,
        line: usize,
    },
    /// Select a player on the live `EEUIFScenarioEditor` form.
    SelectPlayer(usize),
    /// Commit line `line` of the toolkit combo box `control` as a click on it in the open list does
    /// (`UIComboBox`'s commit: its selection, then its `ChangeSelection` and the selection-changed trigger, so the
    /// start epoch keeps the end epoch at or after it and the max players box sets the player count).
    CommitComboLine {
        control: u32,
        line: usize,
    },
    /// Set the text of the toolkit edit box `control` (a Players cell: the tab stores its edits when it is left).
    SetEditText {
        control: u32,
        text: String,
    },
    /// Drag the player slider thumb to the design point.
    SliderDragTo {
        control: u32,
        x: i32,
        y: i32,
    },
    /// Page toward the design point where the track click ended.
    SliderReleaseAt {
        control: u32,
        x: i32,
        y: i32,
    },
    /// The player colour button `control` clicked: the next colour, or the previous (`back`: a right click).
    CycleColor {
        control: u32,
        back: bool,
    },
    /// Resolve an explicit `///` lookup against the editor draft.
    ResolveInstruction(u32),
    /// A list's scroll bar or wheel input on the toolkit's bar.
    ListScroll(scroll::ListScrollCall),
    /// The toolkit form's mouse location set to the design point (`UIForm::UpdateMouseLocation`).
    PointerAt {
        x: i32,
        y: i32,
    },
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
    ImportText,
    ExportText,
    // Groups (unit list)
    GroupTreeSelect(u32),
    // Tech (`screens/editor_players.rs:691-733`)
    SelectTechType(usize),
    SelectEnabledTech(usize),
    SelectDisabledTech(usize),
    MoveTechnology(TechArrow),
    HoldTechnology(TechArrow),
    ReleaseTechnology(TechArrow),
    ToggleDisplayEpochs,
    OpenCivBuilder,
    // Combo boxes and edit cells (Players, Instructions): open or close a drop-down, a click outside the open one
    // (it only closes it, as the toolkit's list takes that click), a line picked, a cell's new text
    ToggleCombo(u32),
    CloseCombo,
    SelectComboLine {
        control: u32,
        line: usize,
    },
    EditCell {
        control: u32,
        text: String,
    },
    // Check boxes, sliders and buttons the toolkit's controls handle (Players, the options page)
    ToggleCheck(u32),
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
    SetAllPlayers,
    CycleColor {
        control: u32,
        back: bool,
    },
    ToggleDiplomacy(u32),
    /// Enter in a text box or the localization file name.
    SubmitText(u32),
    InstructionScroll(scroll::ListScrollCall),
    RevealInstruction {
        control: u32,
        row: usize,
    },
    /// A list's scroll bar or wheel input.
    ListScroll(scroll::ListScrollCall),
    /// The pointer moved to the design point (`x`, `y`): the toolkit form's mouse location, for its controls'
    /// mouse-over and its help label (`UIForm::UpdateMouseLocation`).
    PointerMoved {
        x: i32,
        y: i32,
    },
    // Switch directly to a scenario editor form tab (0..=6)
    SwitchFormTab(usize),
    // Dialog close
    CloseDialog,
    /// A toolbar button (the editor form's own: the same call as on the other tabs).
    Toolbar(ToolbarAction),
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
    instruction_windows: [Option<instructions::Window>; 3],
    player_category: Option<String>,
    player_filter: String,
    /// The combo box whose drop-down is open (its toolkit control id).
    open_combo: Option<u32>,
    /// Single-line transfer repeats after 500ms, then every 200ms while the pointer stays down.
    held_arrow: Option<(TechArrow, Option<u64>)>,
}

/// The most characters a Players edit cell takes and whether it takes digits only (`make_row`: a resource cell 6,
/// numbers only; a name 50); `None` for a control that is no cell.
pub fn cell_limits(control: u32) -> Option<(usize, bool)> {
    // the Instructions tab: its text boxes take any length (`text_box`: no limit), the file name 0x100 characters
    if INSTR_TEXT_BOXES.contains(&control) {
        return Some((usize::MAX, false));
    }
    if control == CTL_INSTR_LOCALIZATION {
        return Some((0x100, false));
    }
    if (CTL_PLAYERS_ALL_RES_BASE..CTL_PLAYERS_ALL_RES_BASE + 5).contains(&control) {
        return Some((6, true));
    }
    let off = control.checked_sub(CTL_PLAYERS_ROW_BASE)?;
    if off >= 16 * CTL_PLAYERS_ROW_STRIDE {
        return None;
    }
    match off % CTL_PLAYERS_ROW_STRIDE {
        o if (ROW_RESOURCES..ROW_RESOURCES + 5).contains(&o) => Some((6, true)),
        ROW_NAME => Some((50, false)),
        _ => None,
    }
}

/// A typed text as the toolkit's single-line edit box keeps it (`UIEditBox::AddChar`): a numbers-only box drops
/// other characters, and the box takes at most `max` characters.
pub fn edit_filter(text: &str, max: usize, numeric: bool) -> String {
    text.chars().filter(|c| !numeric || c.is_ascii_digit()).take(max).collect()
}

impl EditorSubscreensScreen {
    /// The scale the screen is drawn at (the frame's physical pixels per logical one): its text's drop shadow
    /// depends on it.
    pub fn set_render_scale(&mut self, scale: f32) {
        self.fonts.set_render_scale(scale);
    }

    pub fn new(assets: Assets, snapshot: Snapshot) -> Self {
        let mut screen = Self {
            assets,
            snapshot,
            instruction_windows: [None, None, None],
            fonts: FontCache::default(),
            player_category: None,
            player_filter: String::new(),
            open_combo: None,
            held_arrow: None,
        };
        screen.instruction_windows = std::array::from_fn(|i| screen.instruction_window(i, 0));
        screen
    }

    /// The combo box whose drop-down is open, if any.
    pub fn open_combo(&self) -> Option<u32> {
        self.open_combo
    }

    /// Shows line `text` in the snapshot's field for combo box `control` (until the next read).
    fn show_combo_text(&mut self, control: u32, text: String) {
        let s = &mut self.snapshot;
        match control {
            CTL_PLAYERS_MAX_COMBO => s.max_players_text = text,
            CTL_PLAYERS_ALL_START_EPOCH => s.all_players_start_epoch = text,
            CTL_PLAYERS_ALL_END_EPOCH => s.all_players_end_epoch = text,
            CTL_PLAYERS_ALL_CIV => s.all_players_civ = text,
            CTL_INSTR_MAP_FILES => s.instr_full.map_file = text,
            CTL_INSTR_MOVIE_FILES => s.instr_full.movie_file = text,
            CTL_INSTR_SOUND_FILES => s.instr_full.sound_file = text,
            _ => {
                if let Some(r) = s.player_rows.iter_mut().find(|r| control.wrapping_sub(r.control_base) < 24) {
                    match control - r.control_base {
                        ROW_START_EPOCH => r.start_epoch = text,
                        ROW_END_EPOCH => r.end_epoch = text,
                        ROW_CIV => r.civilization = text,
                        ROW_ENGINE => r.engine = text,
                        _ => {}
                    }
                }
            }
        }
    }

    /// Shows `text` in the snapshot's field for edit cell `control` (until the next read).
    fn show_cell_text(&mut self, control: u32, text: String) {
        let s = &mut self.snapshot;
        let instructions = match control {
            CTL_INSTR_TEXT => Some(&mut s.instr_full.instructions_text),
            CTL_INSTR_HINTS => Some(&mut s.instr_full.hints_text),
            CTL_INSTR_HISTORY => Some(&mut s.instr_full.history_text),
            CTL_INSTR_LOCALIZATION => Some(&mut s.instr_full.localization_text),
            _ => None,
        };
        if let Some(field) = instructions {
            *field = text;
            return;
        }
        if let Some(i) = control.checked_sub(CTL_PLAYERS_ALL_RES_BASE).filter(|&i| i < 5) {
            s.all_players_resources[i as usize] = text;
        } else if let Some(r) = s.player_rows.iter_mut().find(|r| control.wrapping_sub(r.control_base) < 24) {
            match control - r.control_base {
                o if (ROW_RESOURCES..ROW_RESOURCES + 5).contains(&o) => {
                    r.resources[(o - ROW_RESOURCES) as usize] = text
                }
                ROW_NAME => r.name = text,
                _ => {}
            }
        }
    }

    /// Shows check box `control` toggled (until the next read); whether it is one the tabs show.
    fn show_check_toggled(&mut self, control: u32) -> bool {
        let s = &mut self.snapshot;
        let flag: Option<&mut bool> = if let Some(k) = control.checked_sub(CTL_PLAYERS_ALL_AI_FIRST).filter(|&k| k < 8)
        {
            Some(&mut s.all_players_ai_flags[k as usize])
        } else if let Some(k) = CTL_OPT_CHECKS.iter().position(|&c| c == control) {
            Some(&mut s.game_options_page.check_values[k])
        } else if let Some(r) = s.player_rows.iter_mut().find(|r| control.wrapping_sub(r.control_base) < 24) {
            match control - r.control_base {
                ROW_CPU_ONLY => Some(&mut r.cpu_only),
                ROW_SHARED_LOS => Some(&mut r.shared_los),
                o if (ROW_AI_FIRST..ROW_AI_FIRST + 8).contains(&o) => {
                    Some(&mut r.ai_flags[(o - ROW_AI_FIRST) as usize])
                }
                _ => None,
            }
        } else {
            None
        };
        match flag {
            Some(f) => {
                *f = !*f;
                true
            }
            None => false,
        }
    }

    pub fn snapshot(&self) -> &Snapshot {
        &self.snapshot
    }

    pub fn set_snapshot(&mut self, snapshot: Snapshot) {
        if snapshot.active_subscreen != SubscreenKind::Tech
            || snapshot.selected_player != self.snapshot.selected_player
            || snapshot.tech_active_type != self.snapshot.tech_active_type
        {
            self.held_arrow = None;
        }
        let previous = std::mem::replace(&mut self.snapshot, snapshot);
        // Preserve each scroll position across the host's regular refreshes. Imports and lookups start at line one.
        for (i, value) in self.snapshot.instr_full.fields().into_iter().enumerate() {
            if previous.instr_full.fields()[i] != value {
                self.instruction_windows[i] = self.instruction_window(i, 0);
            }
        }
    }

    pub(crate) fn cancel_tech_repeat(&mut self) {
        self.held_arrow = None;
    }

    pub(crate) fn repeat_tech_move(&mut self, now: u64) -> Option<Message> {
        let (arrow, next) = self.held_arrow.as_mut()?;
        let deadline = next.get_or_insert_with(|| now.saturating_add(500));
        if now < *deadline {
            return None;
        }
        *deadline = now.saturating_add(200);
        Some(Message::MoveTechnology(*arrow))
    }

    /// Processes a widget message, updating local state and returning zero or more UI-thread [`Action`]s.
    pub fn update(&mut self, message: Message) -> Vec<Action> {
        // a drop-down closes on any other message (the toolkit's list closes when the click leaves it)
        if !matches!(message, Message::ToggleCombo(_) | Message::EditCell { .. } | Message::PointerMoved { .. }) {
            self.open_combo = None;
        }
        match message {
            Message::SelectSubscreen(kind) => {
                self.snapshot.active_subscreen = kind;
                if kind == SubscreenKind::Tech {
                    return vec![Action::SelectPlayerPage(PlayerPage::Tech)];
                }
                let mut actions = Vec::new();
                if let Some(tab) = kind.form_tab_index() {
                    actions.push(Action::TriggerControl(CTL_TAB_BASE + tab));
                }
                if kind == SubscreenKind::Areas {
                    actions.push(Action::ShowTriggerTab(super::editor_triggers::TriggerSubScreen::Areas));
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
                self.snapshot.active_subscreen = SubscreenKind::Players;
                self.snapshot.players_page = page;
                let selected = match page {
                    PlayersPage::General => PlayerPage::Resources,
                    PlayersPage::Diplomacy => PlayerPage::Players,
                    PlayersPage::Ai => PlayerPage::Ai,
                    PlayersPage::GameOptions => PlayerPage::Options,
                };
                vec![Action::SelectPlayerPage(selected)]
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
                vec![Action::SetAreaMode(mode)]
            }
            Message::AreaTreeSelect(id) => {
                self.snapshot.selected_area = Some(id);
                vec![Action::ChooseEntry(id.saturating_sub(1))]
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
            Message::ImportText => vec![Action::TriggerControl(CTL_INSTR_IMPORT)],
            Message::ExportText => vec![Action::TriggerControl(CTL_INSTR_EXPORT)],
            Message::GroupTreeSelect(id) => {
                self.snapshot.selected_group = Some(id);
                if id > 0 {
                    vec![Action::SelectListLine { control: CTL_UNIT_LIST, line: (id - 1) as usize }]
                } else {
                    Vec::new()
                }
            }
            Message::SelectTechType(idx) => {
                if let Some(&filter) = TechFilter::ALL.get(idx) {
                    self.snapshot.tech_active_type = idx;
                    vec![Action::SelectTechFilter(filter)]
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
            Message::MoveTechnology(arrow) => vec![Action::MoveTechnology(arrow)],
            Message::HoldTechnology(arrow) => {
                if arrow.single() {
                    self.held_arrow = Some((arrow, None));
                    vec![Action::MoveTechnology(arrow)]
                } else {
                    Vec::new()
                }
            }
            Message::ReleaseTechnology(arrow) => {
                if self.held_arrow.is_some_and(|(held, _)| held == arrow) {
                    self.cancel_tech_repeat();
                }
                Vec::new()
            }
            Message::ToggleDisplayEpochs => {
                self.snapshot.tech_display_epochs = !self.snapshot.tech_display_epochs;
                vec![Action::SetDisplayEpochs(self.snapshot.tech_display_epochs)]
            }
            Message::OpenCivBuilder => vec![Action::ScenarioEvent(EE_SCREENS_SE_OPEN_CIV_BUILDER)],
            Message::ToggleCombo(control) => {
                self.open_combo = if self.open_combo == Some(control) { None } else { Some(control) };
                Vec::new()
            }
            Message::CloseCombo => Vec::new(),
            Message::SelectComboLine { control, line } => {
                let Some(combo) = self.snapshot.combos.get_mut(&control) else {
                    return Vec::new();
                };
                let Some(text) = combo.lines.get(line).cloned() else {
                    return Vec::new();
                };
                combo.selected = Some(line);
                if control == CTL_PLAYER_COMBO {
                    self.snapshot.selected_player = line as u32;
                }
                self.show_combo_text(control, text);
                vec![Action::CommitComboLine { control, line }]
            }
            Message::RevealInstruction { control, row } => {
                self.reveal_instruction(control, row);
                Vec::new()
            }
            Message::InstructionScroll(call) => {
                self.scroll_instruction(call);
                Vec::new()
            }
            Message::EditCell { control, text } => {
                let Some((max, numeric)) = cell_limits(control) else {
                    return Vec::new();
                };
                let text = edit_filter(&text, max, numeric);
                let field = INSTR_TEXT_BOXES.iter().position(|&id| id == control).map(|i| {
                    let old = self.snapshot.instr_full.fields()[i];
                    let top = if text.starts_with(old) || old.starts_with(&text) {
                        // Follow typing and backspacing at the end of the document.
                        i32::MAX as u32
                    } else {
                        self.instruction_windows[i].as_ref().map_or(0, |w| w.scroll.top as u32)
                    };
                    (i, top)
                });
                self.show_cell_text(control, text.clone());
                if let Some((i, top)) = field {
                    self.instruction_windows[i] = self.instruction_window(i, top);
                }
                vec![Action::SetEditText { control, text }]
            }
            Message::ToggleCheck(control) => {
                if self.show_check_toggled(control) {
                    vec![Action::TriggerControl(control)]
                } else {
                    Vec::new()
                }
            }
            Message::SliderDrag { control, x, y } => vec![Action::SliderDragTo { control, x, y }],
            Message::SliderRelease { control, x, y } => vec![Action::SliderReleaseAt { control, x, y }],
            Message::SetAllPlayers => vec![Action::SetAllPlayers],
            Message::ListScroll(call) => vec![Action::ListScroll(call)],
            Message::PointerMoved { x, y } => vec![Action::PointerAt { x, y }],
            Message::CycleColor { control, back } => vec![Action::CycleColor { control, back }],
            Message::ToggleDiplomacy(control) => {
                let cells = &mut self.snapshot.game_options_page.diplomacy_cells;
                match cells.iter_mut().find(|c| c.control == control) {
                    Some(cell) => {
                        cell.allies = !cell.allies;
                        cell.drawn = true;
                        vec![Action::ToggleDiplomacy(control)]
                    }
                    None => Vec::new(),
                }
            }
            Message::SubmitText(control) => {
                if INSTR_TEXT_BOXES.contains(&control) {
                    vec![Action::ResolveInstruction(control)]
                } else {
                    Vec::new()
                }
            }
            Message::SwitchFormTab(idx) => vec![Action::TriggerControl(CTL_TAB_BASE + idx as u32)],
            Message::CloseDialog => vec![Action::TriggerControl(CTL_TAB_BASE + 2)], // Return to Terrain view
            Message::Toolbar(act) => match scenario_editor::toolbar_call(act) {
                scenario_editor::ToolbarCall::Event(ev) => vec![Action::ScenarioEvent(ev)],
                scenario_editor::ToolbarCall::Control(c) => vec![Action::TriggerControl(c)],
            },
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
        let sy = size.height / theme::DESIGN.height;
        // the toolkit keeps the tabs' controls at their 1024-pixel places on a wide window; Scenfull stretches
        let sx = scenario_editor::editor_x_scale(size.width / theme::DESIGN.width, sy);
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
        } else if self.snapshot.active_subscreen == SubscreenKind::Instructions {
            self.push_instructions_full_view::<R>(&mut layers, sx, sy);
        } else {
            let body: Element<'_, Message, R> = match self.snapshot.active_subscreen {
                SubscreenKind::Map => self.view_map(),
                SubscreenKind::Players | SubscreenKind::Tech | SubscreenKind::Instructions => unreachable!(),
                SubscreenKind::Areas => self.view_areas(),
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
            Message::Toolbar,
        ));

        // 4. An open combo box's drop-down over everything; a click anywhere else only closes it
        if let Some(control) = self.open_combo {
            if let Some(list) = self.combo_dropdown::<R>(control, sx, sy) {
                layers.push(dropdown_click_catcher(Message::CloseCombo));
                layers.push(list);
            }
        }

        // 5. The form's help label over everything (the toolkit's tool tip)
        if let Some(help) = &self.snapshot.help_popup {
            layers.push(help.view::<Message, R>(&self.fonts, (sx, sy)));
        }

        let stack = Stack::with_children(layers).width(Length::Fixed(size.width)).height(Length::Fixed(size.height));
        pointer_layer(stack.into(), (sx, sy), |x, y| Message::PointerMoved { x, y })
    }

    /// Combo box `control`'s toolkit rectangle (x, y, width; 20 high) on the shown tab, at 1024 x 768.
    pub fn combo_rect(&self, control: u32) -> Option<[f32; 3]> {
        let s = &self.snapshot;
        let general = s.players_page == PlayersPage::General;
        let page2 = s.players_page == PlayersPage::Diplomacy;
        match s.active_subscreen {
            // the tech page's player box (the editor's player combo box moved onto the page)
            SubscreenKind::Tech => (control == CTL_PLAYER_COMBO).then_some([5.0, 74.0, 140.0]),
            SubscreenKind::Instructions => {
                let k = INSTR_FILE_COMBOS.iter().position(|&c| c == control)?;
                Some([[20.0, 437.0, 854.0][k], 22.0, INSTR_COMBO_WIDTH])
            }
            SubscreenKind::Players if s.players_page != PlayersPage::GameOptions => match control {
                CTL_PLAYERS_MAX_COMBO => Some([5.0, 47.0, 125.0]),
                CTL_PLAYERS_ALL_START_EPOCH if general => Some([440.0, 74.0, 175.0]),
                CTL_PLAYERS_ALL_END_EPOCH if general => Some([620.0, 74.0, 175.0]),
                CTL_PLAYERS_ALL_CIV if page2 => Some([325.0, 74.0, 175.0]),
                _ => {
                    let r = s.player_rows.iter().position(|r| control.wrapping_sub(r.control_base) < 24)?;
                    let y = 130.0 + r as f32 * 26.0;
                    let x = match control - s.player_rows[r].control_base {
                        ROW_START_EPOCH if general => 440.0,
                        ROW_END_EPOCH if general => 620.0,
                        ROW_CIV if page2 => 325.0,
                        ROW_ENGINE if page2 && s.player_rows[r].engine_visible => 605.0,
                        _ => return None,
                    };
                    Some([x, y, 175.0])
                }
            },
            _ => None,
        }
    }

    /// The toolkit's drop-down of combo box `control` (UIComboBox's list, a UILBString), measured at 1024 x 768 on
    /// the Players tab: from the combo box's left, right under its 19-pixel text box, as wide as the control (a
    /// pixel wider than the closed box), a 2 px sunken bevel around a black list, a line every 17 px from 2 px in
    /// with its text 3 px in, the selected line pure blue from its top for 16 px and as wide as the list's inside
    /// less a pixel, gold text in the screen font. As `UIComboBox::OpenListBox` it opens above the box when it does
    /// not fit below and there is more room above, never taller than the room or the list's limit; a list longer
    /// than that shows its first lines. Probed as `combo_popup` with the selected line.
    fn combo_dropdown<'a, R: UiRenderer + 'static>(
        &'a self,
        control: u32,
        sx: f32,
        sy: f32,
    ) -> Option<Element<'a, Message, R>> {
        let at = self.combo_rect(control)?;
        let combo = self.snapshot.combos.get(&control)?;
        let max = if control == CTL_PLAYERS_MAX_COMBO { LIST_MAX_HEIGHT_MAX_PLAYERS } else { LIST_MAX_HEIGHT };
        Some(toolkit_dropdown(&self.fonts, combo, at, max, (sx, sy), move |line| Message::SelectComboLine {
            control,
            line,
        }))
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
        // the combo box's own arrow (`uicontrols` 100..120 x 20..40, as the toolkit's box draws it)
        let arrow = &self.assets.chrome.controls.combo.arrow;
        let gold = Color::from_rgb8(255, 248, 32);
        let dark_bg = Color::from_rgba(0.0, 0.0, 0.0, 0.40);
        let text_layout = TextLayout {
            fonts: &self.fonts,
            window_height: sy * theme::DESIGN.height,
            designed_height: theme::DESIGN.height,
        };
        // `editor_sefmx.rs`: the Players tab's `gSeplScreenFont = gU531938` (the game's Arial 14)
        let large_font = ControlFont::global(FONT_U531938);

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

        let dark_cell = |control: u32, value: &'a str, w: f32, h: f32| -> Element<'a, Message, R> {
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
            edit_cell(theme::bevel_frame(inner, 2.0, true), control, value, text_sz)
        };

        let dark_combo = |key: &'static str, control: u32, value: &'a str, w: f32| -> Element<'a, Message, R> {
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
            let shown = closed_combo(inner_text, dark_bg, arrow, (sx, sy));
            combo_button(key, control, value, shown)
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

        // Top 5 sub-tab buttons (`editor_players.rs:678-688`: x = 0, 151, 302, 453, 604; w = 150, h = 25, 3px bevel)
        let active_tab_idx = match self.snapshot.players_page {
            PlayersPage::General => 0,
            PlayersPage::Diplomacy => 1,
            PlayersPage::Ai => 2,
            PlayersPage::GameOptions => 4,
        };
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
                bevel_btn(
                    key,
                    self.snapshot.players_tab_labels[i].as_str(),
                    150.0,
                    25.0,
                    i == active_tab_idx,
                    Some(msg),
                ),
            ));
        }

        // the editor's global fonts (`editor_players.rs` `EE_SCREENS_SEPL_FONT_*`): `gU531930`, `gU531934`,
        // `gFontArial18`
        let small_font = ControlFont::global(FONT_U531930);
        let med_font = ControlFont::global(FONT_U531934);
        let title_font = ControlFont::global(FONT_ARIAL18);
        let dark_bg_50 = Color::from_rgba(0.0, 0.0, 0.0, 0.50);

        // Draw the model thumb or derive it from the current value.
        let horiz_slider = |control: u32,
                            left: f32,
                            w: f32,
                            val: i32,
                            (min_v, max_v): (i32, i32),
                            thumb: Option<[i32; 4]>|
         -> Element<'a, Message, R> {
            let track = container(Space::new().width(Length::Fill).height(Length::Fill))
                .width(Length::Fill)
                .height(Length::Fill)
                .style(move |_| container::Style {
                    background: Some(Background::Color(dark_bg)),
                    border: Border::default(),
                    ..container::Style::default()
                });
            let track_bevel = theme::bevel_frame(track.into(), 2.0, true);
            let span = (max_v - min_v).max(1) as f32;
            let frac = ((val - min_v) as f32 / span).clamp(0.0, 1.0);
            let thumb = thumb.map(|[l, _, r, _]| (l as f32, r as f32)).unwrap_or_else(|| {
                let at = left + (frac * (w - 20.0)).round();
                (at, at + 19.0)
            });
            let thumb_x = (thumb.0 - left) * sx;
            let input = slider::EditorSliderInput::new(
                "esub_slider",
                val.to_string(),
                thumb,
                (sx, sy),
                move |p| Message::SliderDrag { control, x: p.x as i32, y: p.y as i32 },
                move |p| Message::SliderRelease { control, x: p.x as i32, y: p.y as i32 },
            );
            Stack::with_children(vec![
                track_bevel,
                theme::place(
                    image::Image::new(self.assets.chrome.scroll_thumb.clone())
                        .width(Length::Fixed(20.0 * sx))
                        .height(Length::Fixed(20.0 * sy))
                        .content_fit(ContentFit::Fill),
                    thumb_x,
                    0.0,
                    Length::Fixed(20.0 * sx),
                    Length::Fixed(20.0 * sy),
                ),
                input.into(),
            ])
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
        };

        let checkbox_icon = |checked: bool| -> Element<'a, Message, R> {
            let icon = if checked {
                &self.assets.chrome.controls.checkbox.checked
            } else {
                &self.assets.chrome.controls.checkbox.unchecked
            };
            image::Image::new(icon.clone())
                .width(Length::Fill)
                .height(Length::Fill)
                .content_fit(ContentFit::Fill)
                .into()
        };
        // a toolkit check box: a click toggles it (`UICheckBox::ButtonUp`)
        let check = |key: &'static str, control: u32, checked: bool, shown: Element<'a, Message, R>| {
            clickable(key, if checked { "1" } else { "0" }, shown, Message::ToggleCheck(control))
        };

        if self.snapshot.players_page == PlayersPage::GameOptions {
            // Game Options & Mutual Diplomacy Settings (`editor_players.rs:735-846`)
            let opt = &self.snapshot.game_options_page;
            let title_hdr = |caption: &'a str, w: f32| -> Element<'a, Message, R> {
                let rect = Rectangle { x: 0.0, y: 0.0, width: w * sx, height: 25.0 * sy };
                let inner: Element<'a, Message, R> = if let Some(placed) =
                    text_layout.label(caption, rect, title_font, 0.0, Align::Center, false, gold)
                {
                    placed.width(Length::Fill).height(Length::Fill).into()
                } else {
                    text(caption).font(font).size((15.0 * sy).clamp(11.0, 20.0)).color(gold).into()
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
            layers.push(place(
                7.0,
                50.0,
                555.0,
                25.0,
                ProbeWrap::new(
                    "esub_players_options_body",
                    opt.diplomacy_title.as_str(),
                    title_hdr(opt.diplomacy_title.as_str(), 555.0),
                )
                .into(),
            ));
            layers.push(place(600.0, 50.0, 175.0, 25.0, title_hdr(opt.options_title.as_str(), 175.0)));

            // Diplomacy grid headers: columns 2..=player_count, rows 1..player_count (23 x 23 and the names 125 x 23
            // as the toolkit draws them: its rectangles hold their last pixel)
            let count = opt.player_count.clamp(2, 16);
            for c in 0..(count - 1) {
                let x = (c + 1) as f32 * 25.0 + 274.0;
                let num_s = format!("{}", c + 2);
                let rect = Rectangle { x: 0.0, y: 0.0, width: 23.0 * sx, height: 23.0 * sy };
                let inner: Element<'a, Message, R> = if let Some(placed) =
                    text_layout.label(num_s.as_str(), rect, large_font, 0.0, Align::Center, false, gold)
                {
                    placed.width(Length::Fill).height(Length::Fill).into()
                } else {
                    text(num_s).font(font).size(text_sz).color(gold).into()
                };
                layers.push(place(
                    x,
                    100.0,
                    23.0,
                    23.0,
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
                        .into(),
                ));
            }
            for i in 0..(count - 1) {
                let y = i as f32 * 25.0 + 125.0;
                let num_s = format!("{}", i + 1);
                let rect = Rectangle { x: 0.0, y: 0.0, width: 23.0 * sx, height: 23.0 * sy };
                let inner: Element<'a, Message, R> = if let Some(placed) =
                    text_layout.label(num_s.as_str(), rect, large_font, 0.0, Align::Center, false, gold)
                {
                    placed.width(Length::Fill).height(Length::Fill).into()
                } else {
                    text(num_s).font(font).size(text_sz).color(gold).into()
                };
                layers.push(place(
                    249.0,
                    y,
                    23.0,
                    23.0,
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
                        .into(),
                ));
                let pname = opt.player_names.get(i).map(String::as_str).unwrap_or("");
                layers.push(place(7.0, y, 125.0, 23.0, dark_label(pname, 125.0, 23.0)));
            }

            // the grid's buttons (`EESEUIBDiplomacy`): the allies or enemies sprite, a click toggles the pair
            for cell in &opt.diplomacy_cells {
                let [x, y, w, h] = cell.rect();
                let picture: Element<'a, Message, R> = if cell.drawn {
                    let (normal, _) = &self.assets.chrome.diplomacy[usize::from(!cell.allies)];
                    image::Image::new(normal.clone())
                        .width(Length::Fill)
                        .height(Length::Fill)
                        .content_fit(ContentFit::Fill)
                        .into()
                } else {
                    Space::new().width(Length::Fill).height(Length::Fill).into()
                };
                let label = if cell.allies { "allies" } else { "enemies" };
                let el =
                    clickable("esub_players_diplomacy_cell", label, picture, Message::ToggleDiplomacy(cell.control));
                layers.push(place(x, y, w, h, el));
            }

            // Right column: Game Options (`editor_players.rs:790-845`: `gU531934` = Tahoma 12)
            let med_label = |caption: &'a str, w: f32, h: f32| -> Element<'a, Message, R> {
                let rect = Rectangle { x: 0.0, y: 0.0, width: w * sx, height: h * sy };
                let inner: Element<'a, Message, R> =
                    if let Some(placed) = text_layout.label(caption, rect, med_font, 0.0, Align::Left, false, gold) {
                        placed.width(Length::Fill).height(Length::Fill).into()
                    } else {
                        text(caption).font(font).size(text_sz).color(gold).into()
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
            layers.push(place(600.0, 100.0, 175.0, 14.0, med_label(opt.unit_limit_label.as_str(), 175.0, 14.0)));
            let unit_limit =
                horiz_slider(CTL_OPT_UNIT_LIMIT, 600.0, 125.0, opt.unit_limit_value, (100, 1200), opt.unit_limit_thumb);
            layers.push(place(600.0, 114.0, 125.0, 20.0, unit_limit));
            layers.push(place(725.0, 114.0, 50.0, 14.0, med_label(opt.unit_limit_text.as_str(), 50.0, 14.0)));
            layers.push(place(600.0, 134.0, 125.0, 14.0, med_label(opt.per_player_label.as_str(), 125.0, 14.0)));
            layers.push(place(725.0, 134.0, 50.0, 14.0, med_label(opt.per_player_text.as_str(), 50.0, 14.0)));
            layers.push(place(600.0, 152.0, 175.0, 14.0, med_label(opt.wonders_label.as_str(), 175.0, 14.0)));
            let wonders = horiz_slider(CTL_OPT_WONDERS, 600.0, 125.0, opt.wonders_value, (0, 6), opt.wonders_thumb);
            layers.push(place(600.0, 166.0, 125.0, 20.0, wonders));
            layers.push(place(725.0, 166.0, 50.0, 14.0, med_label(opt.wonders_text.as_str(), 50.0, 14.0)));

            // 5 option checkboxes (`0x166..0x169, 0x17c`: x=600, each 5 below the one before: y=190 + k*24, w=175,
            // h=20; the labels above are the font's 14 high, each at the one before's bottom + 1, as `make_game_page`)
            for (k, &control) in CTL_OPT_CHECKS.iter().enumerate() {
                let y = 190.0 + k as f32 * 24.0;
                let caption = opt.check_labels[k].as_str();
                let rect = Rectangle { x: 0.0, y: 0.0, width: 175.0 * sx, height: 20.0 * sy };
                let bg_row = container(
                    row![
                        container(checkbox_icon(opt.check_values[k]))
                            .width(Length::Fixed(20.0 * sx))
                            .height(Length::Fixed(20.0 * sy)),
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
                let el: Element<'a, Message, R> = if let Some(placed) =
                    text_layout.toggle(caption, rect, med_font, 0.0, false, gold)
                {
                    Stack::with_children(vec![bg_row.into(), placed.width(Length::Fill).height(Length::Fill).into()])
                        .width(Length::Fill)
                        .height(Length::Fill)
                        .into()
                } else {
                    bg_row.into()
                };
                let el = check("esub_players_option_check", control, opt.check_values[k], el);
                layers.push(place(600.0, y, 175.0, 20.0, el));
            }
            return;
        }

        // Left column shared by Page 1, Page 2, and AI Settings (`editor_players.rs:634, 662-671`)
        layers.push(place(5.0, 25.0, 125.0, 16.0, dark_hdr(self.snapshot.max_players_label.as_str(), 125.0, 16.0)));
        layers.push(place(
            5.0,
            47.0,
            124.0,
            19.0,
            dark_combo("esub_players_max_combo", CTL_PLAYERS_MAX_COMBO, self.snapshot.max_players_text.as_str(), 124.0),
        ));
        layers.push(place(5.0, 74.0, 100.0, 16.0, dark_hdr(self.snapshot.all_players_label.as_str(), 100.0, 16.0)));
        layers.push(place(
            5.0,
            91.0,
            100.0,
            25.0,
            bevel_btn(
                "esub_players_set_all",
                self.snapshot.set_all_players_label.as_str(),
                100.0,
                25.0,
                false,
                Some(Message::SetAllPlayers),
            ),
        ));

        match self.snapshot.players_page {
            PlayersPage::General => {
                // Resources header & 5 columns (`editor_players.rs:633, 637`: x=145, w=290; cols x=145+c*55, w=55, y=50)
                layers.push(place(
                    145.0,
                    25.0,
                    290.0,
                    16.0,
                    dark_hdr(self.snapshot.resources_label.as_str(), 290.0, 16.0),
                ));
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
                        dark_cell(
                            CTL_PLAYERS_ALL_RES_BASE + c as u32,
                            self.snapshot.all_players_resources[c].as_str(),
                            55.0,
                            24.0,
                        ),
                    ));
                }

                // Start Epoch / End Epoch headers & All Players combos
                layers.push(place(
                    440.0,
                    50.0,
                    175.0,
                    16.0,
                    dark_hdr(self.snapshot.start_epoch_label.as_str(), 175.0, 16.0),
                ));
                layers.push(place(
                    620.0,
                    50.0,
                    175.0,
                    16.0,
                    dark_hdr(self.snapshot.end_epoch_label.as_str(), 175.0, 16.0),
                ));
                layers.push(place(
                    440.0,
                    74.0,
                    174.0,
                    19.0,
                    dark_combo(
                        "esub_players_start_epoch",
                        CTL_PLAYERS_ALL_START_EPOCH,
                        self.snapshot.all_players_start_epoch.as_str(),
                        174.0,
                    ),
                ));
                layers.push(place(
                    620.0,
                    74.0,
                    174.0,
                    19.0,
                    dark_combo(
                        "esub_players_end_epoch",
                        CTL_PLAYERS_ALL_END_EPOCH,
                        self.snapshot.all_players_end_epoch.as_str(),
                        174.0,
                    ),
                ));
            }
            PlayersPage::Diplomacy => {
                // Page 2 headers (`editor_players.rs:643-648`): Player, Civilization, CPU/Only, Shared/LOS
                layers.push(place(
                    145.0,
                    50.0,
                    175.0,
                    16.0,
                    ProbeWrap::new(
                        "esub_players_page2_body",
                        self.snapshot.page2_player_label.as_str(),
                        dark_hdr(self.snapshot.page2_player_label.as_str(), 175.0, 16.0),
                    )
                    .into(),
                ));
                layers.push(place(
                    325.0,
                    50.0,
                    175.0,
                    16.0,
                    dark_hdr(self.snapshot.page2_civ_label.as_str(), 175.0, 16.0),
                ));
                for (k, (x, y)) in [(505.0, 25.0), (505.0, 50.0), (560.0, 25.0), (560.0, 50.0)].into_iter().enumerate()
                {
                    layers.push(place(
                        x,
                        y,
                        48.0,
                        16.0,
                        dark_hdr(self.snapshot.page2_los_labels[k].as_str(), 48.0, 16.0),
                    ));
                }
                // Row 0 (`All Players`) civilization combo
                layers.push(place(
                    325.0,
                    74.0,
                    174.0,
                    19.0,
                    dark_combo("esub_players_civ", CTL_PLAYERS_ALL_CIV, self.snapshot.all_players_civ.as_str(), 174.0),
                ));
            }
            PlayersPage::Ai => {
                // AI Settings headers (`editor_players.rs:650-661`)
                for k in 0..9 {
                    let (x, y, w) = if k == 8 {
                        (570.0, 50.0, 175.0)
                    } else {
                        (158.0 + 50.0 * k as f32, if k % 2 == 0 { 50.0 } else { 25.0 }, 75.0)
                    };
                    let hdr_el: Element<'a, Message, R> = if k == 4 {
                        // Build/Repair uses `gU531930` (Tahoma 10)
                        let rect = Rectangle { x: 0.0, y: 0.0, width: w * sx, height: 16.0 * sy };
                        let inner: Element<'a, Message, R> = if let Some(placed) = text_layout.label(
                            self.snapshot.ai_headers[k].as_str(),
                            rect,
                            small_font,
                            0.0,
                            Align::Center,
                            false,
                            gold,
                        ) {
                            placed.width(Length::Fill).height(Length::Fill).into()
                        } else {
                            text(self.snapshot.ai_headers[k].as_str()).font(font).size(text_sz).color(gold).into()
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
                    } else {
                        dark_hdr(self.snapshot.ai_headers[k].as_str(), w, 16.0)
                    };
                    let wrapped = if k == 0 {
                        ProbeWrap::new("esub_players_ai_body", self.snapshot.ai_headers[0].as_str(), hdr_el).into()
                    } else {
                        hdr_el
                    };
                    layers.push(place(x, y, w, 16.0, wrapped));
                }
                // Row 0 (`All Players`): 8 checkboxes + slider + value label
                for k in 0..8 {
                    let on = self.snapshot.all_players_ai_flags[k];
                    let control = CTL_PLAYERS_ALL_AI_FIRST + k as u32;
                    let el = check("esub_players_ai_check", control, on, checkbox_icon(on));
                    layers.push(place(182.0 + 50.0 * k as f32, 74.0, 20.0, 20.0, el));
                }
                let s = &self.snapshot;
                let pct = horiz_slider(
                    CTL_PLAYERS_ALL_SLIDER,
                    570.0,
                    116.0,
                    s.all_players_ai_pct,
                    (0, 100),
                    s.all_players_ai_thumb,
                );
                layers.push(place(570.0, 74.0, 116.0, 20.0, pct));
                let pct_rect = Rectangle { x: 0.0, y: 0.0, width: 50.0 * sx, height: 20.0 * sy };
                let pct_inner: Element<'a, Message, R> = if let Some(placed) = text_layout.label(
                    self.snapshot.all_players_ai_text.as_str(),
                    pct_rect,
                    large_font,
                    0.0,
                    Align::Left,
                    false,
                    gold,
                ) {
                    placed.width(Length::Fill).height(Length::Fill).into()
                } else {
                    text(self.snapshot.all_players_ai_text.as_str()).font(font).size(text_sz).color(gold).into()
                };
                layers.push(place(
                    691.0,
                    74.0,
                    50.0,
                    20.0,
                    container(pct_inner)
                        .width(Length::Fill)
                        .height(Length::Fill)
                        .style(move |_| container::Style {
                            background: Some(Background::Color(dark_bg_50)),
                            border: Border::default(),
                            ..container::Style::default()
                        })
                        .into(),
                ));
            }
            PlayersPage::GameOptions => unreachable!(),
        }

        // Live visible player rows (`editor_players.rs:675, 859, 895`, `y = 130 + r * 26`)
        for (r, row_data) in self.snapshot.player_rows.iter().enumerate() {
            let y = 130.0 + r as f32 * 26.0;
            let base = row_data.control_base;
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
            // `EEUIBColor`: a left click the next colour, a right click the previous (on the release)
            let swatch = mouse_area(ProbeWrap::new(
                "esub_players_color",
                row_data.title.clone(),
                theme::bevel_frame(swatch_inner, 3.0, false),
            ))
            .on_release(Message::CycleColor { control: base + ROW_COLOR, back: false })
            .on_right_release(Message::CycleColor { control: base + ROW_COLOR, back: true });
            layers.push(place(110.0, y, 25.0, 25.0, swatch.into()));

            match self.snapshot.players_page {
                PlayersPage::General => {
                    for (c, val) in row_data.resources.iter().enumerate() {
                        let control = base + ROW_RESOURCES + c as u32;
                        let cell = dark_cell(control, val.as_str(), 55.0, 24.0);
                        layers.push(place(145.0 + c as f32 * 55.0, y, 55.0, 24.0, cell));
                    }
                    let start = row_data.start_epoch.as_str();
                    let start = dark_combo("esub_players_start_epoch", base + ROW_START_EPOCH, start, 174.0);
                    layers.push(place(440.0, y, 174.0, 19.0, start));
                    let end = row_data.end_epoch.as_str();
                    let end = dark_combo("esub_players_end_epoch", base + ROW_END_EPOCH, end, 174.0);
                    layers.push(place(620.0, y, 174.0, 19.0, end));
                }
                PlayersPage::Diplomacy => {
                    let name = dark_cell(base + ROW_NAME, row_data.name.as_str(), 175.0, 20.0);
                    layers.push(place(145.0, y, 175.0, 20.0, name));
                    let civ = row_data.civilization.as_str();
                    let civ = dark_combo("esub_players_civ", base + ROW_CIV, civ, 174.0);
                    layers.push(place(325.0, y, 174.0, 19.0, civ));
                    if row_data.cpu_only_visible {
                        let on = row_data.cpu_only;
                        let el = check("esub_players_cpu_only", base + ROW_CPU_ONLY, on, checkbox_icon(on));
                        layers.push(place(519.0, y, 20.0, 20.0, el));
                    }
                    if row_data.shared_los_visible {
                        let on = row_data.shared_los;
                        let el = check("esub_players_shared_los", base + ROW_SHARED_LOS, on, checkbox_icon(on));
                        layers.push(place(574.0, y, 20.0, 20.0, el));
                    }
                    if row_data.engine_visible {
                        let engine = row_data.engine.as_str();
                        let engine = dark_combo("esub_players_engine", base + ROW_ENGINE, engine, 174.0);
                        layers.push(place(605.0, y, 174.0, 19.0, engine));
                    }
                }
                PlayersPage::Ai => {
                    if row_data.ai_visible {
                        for k in 0..8 {
                            let on = row_data.ai_flags[k];
                            let control = base + ROW_AI_FIRST + k as u32;
                            let el = check("esub_players_ai_check", control, on, checkbox_icon(on));
                            layers.push(place(182.0 + 50.0 * k as f32, y, 20.0, 20.0, el));
                        }
                        let pct = horiz_slider(
                            base + ROW_SLIDER,
                            570.0,
                            116.0,
                            row_data.ai_citizen_pct,
                            (0, 100),
                            row_data.ai_citizen_thumb,
                        );
                        layers.push(place(570.0, y, 116.0, 20.0, pct));
                        let pct_rect = Rectangle { x: 0.0, y: 0.0, width: 50.0 * sx, height: 20.0 * sy };
                        let pct_inner: Element<'a, Message, R> = if let Some(placed) = text_layout.label(
                            row_data.ai_citizen_text.as_str(),
                            pct_rect,
                            large_font,
                            0.0,
                            Align::Left,
                            false,
                            gold,
                        ) {
                            placed.width(Length::Fill).height(Length::Fill).into()
                        } else {
                            text(row_data.ai_citizen_text.as_str()).font(font).size(text_sz).color(gold).into()
                        };
                        layers.push(place(
                            691.0,
                            y,
                            50.0,
                            20.0,
                            container(pct_inner)
                                .width(Length::Fill)
                                .height(Length::Fill)
                                .style(move |_| container::Style {
                                    background: Some(Background::Color(dark_bg_50)),
                                    border: Border::default(),
                                    ..container::Style::default()
                                })
                                .into(),
                        ));
                    }
                }
                PlayersPage::GameOptions => unreachable!(),
            }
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

    /// Renders the Instructions full-view tab (`screens/editor_instructions.rs:146-210`).
    fn push_instructions_full_view<'a, R: UiRenderer + 'static>(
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
        let arrow = &self.assets.chrome.controls.combo.arrow;
        let gold = Color::from_rgb8(255, 248, 32);
        let dark_bg = Color::from_rgba(0.0, 0.0, 0.0, 0.40);
        let text_layout = TextLayout {
            fonts: &self.fonts,
            window_height: sy * theme::DESIGN.height,
            designed_height: theme::DESIGN.height,
        };
        let large_font = ControlFont::global(FONT_U531938);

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

        let dark_combo = |key: &'static str, control: u32, value: &'a str, w: f32| -> Element<'a, Message, R> {
            let box_w = (w * sx - 19.0 * sx - 4.0).max(1.0);
            let box_h = (19.0 * sy - 4.0).max(1.0);
            let rect = Rectangle { x: 0.0, y: 0.0, width: box_w, height: box_h };
            let inner_text: Element<'a, Message, R> =
                if let Some(placed) = text_layout.label(value, rect, large_font, 0.0, Align::Left, false, gold) {
                    placed.width(Length::Fill).height(Length::Fill).into()
                } else {
                    text(value).font(font).size(text_sz).color(gold).into()
                };
            let shown = closed_combo(inner_text, dark_bg, arrow, (sx, sy));
            combo_button(key, control, value, shown)
        };

        // an edit box: its text laid out as the toolkit's (a text box's lines wrapped, the file name's one line)
        // under the input that takes the typing; Enter runs the box's own Enter
        let dark_box =
            |control: u32, value: &'a str, visible: &'a str, w: f32, h: f32, lines: bool| -> Element<'a, Message, R> {
                let inner_w = (w * sx - 4.0).max(1.0);
                let inner_h = (h * sy - 4.0).max(1.0);
                let inner_text: Element<'a, Message, R> = if visible.is_empty() {
                    Space::new().width(Length::Fill).height(Length::Fill).into()
                } else {
                    let rect = Rectangle { x: 0.0, y: 0.0, width: inner_w, height: inner_h };
                    let placed = if lines {
                        text_layout.multi_line(visible, rect, large_font, 0.0, gold)
                    } else {
                        text_layout.label(visible, rect, large_font, 0.0, Align::Left, false, gold)
                    };
                    if let Some(placed) = placed {
                        placed.width(Length::Fill).height(Length::Fill).into()
                    } else {
                        text(visible).font(font).size(text_sz).color(gold).into()
                    }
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
                let shown = theme::bevel_frame(inner, 2.0, true);
                if let Some(i) = INSTR_TEXT_BOXES.iter().position(|&id| id == control) {
                    self.instruction_input(i, value, shown)
                } else {
                    edit_box(shown, control, value, text_sz, h * sy, true)
                }
            };

        let instr_btn = |key: &'static str, caption: &'a str, msg: Message| -> Element<'a, Message, R> {
            let rect =
                Rectangle { x: 0.0, y: 0.0, width: (150.0 * sx - 4.0).max(1.0), height: (20.0 * sy - 4.0).max(1.0) };
            let inner: Element<'a, Message, R> =
                if let Some(placed) = text_layout.button(caption, rect, large_font, 0.0, gold) {
                    placed.width(Length::Fill).height(Length::Fill).into()
                } else {
                    container(text(caption).font(font).size(text_sz).color(gold))
                        .width(Length::Fill)
                        .height(Length::Fill)
                        .align_x(alignment::Horizontal::Center)
                        .align_y(alignment::Vertical::Center)
                        .into()
                };
            let b = button(inner)
                .padding(0)
                .width(Length::Fill)
                .height(Length::Fill)
                .style(move |_, _| button::Style {
                    background: Some(Background::Color(dark_bg)),
                    text_color: gold,
                    border: Border::default(),
                    ..button::Style::default()
                })
                .on_press(msg);
            theme::bevel_frame(ProbeWrap::new(key, caption.to_string(), b).into(), 2.0, false)
        };

        let f = &self.snapshot.instr_full;
        // 3 file labels & file combos (`editor_instructions.rs:147-149, 165-183`)
        layers.push(place(20.0, 2.0, 150.0, 16.0, dark_hdr(f.map_label.as_str(), 150.0, 16.0)));
        layers.push(place(437.0, 2.0, 150.0, 16.0, dark_hdr(f.movie_label.as_str(), 150.0, 16.0)));
        layers.push(place(854.0, 2.0, 150.0, 16.0, dark_hdr(f.sound_label.as_str(), 150.0, 16.0)));
        layers.push(place(
            20.0,
            22.0,
            150.0,
            19.0,
            dark_combo("esub_instr_map_files", CTL_INSTR_MAP_FILES, f.map_file.as_str(), 150.0),
        ));
        layers.push(place(
            437.0,
            22.0,
            150.0,
            19.0,
            dark_combo("esub_instr_movie_files", CTL_INSTR_MOVIE_FILES, f.movie_file.as_str(), 150.0),
        ));
        layers.push(place(
            854.0,
            22.0,
            150.0,
            19.0,
            dark_combo("esub_instr_sound_files", CTL_INSTR_SOUND_FILES, f.sound_file.as_str(), 150.0),
        ));

        // Scenario Instructions, Hints, History (`editor_instructions.rs:150-164`; edit boxes reserve 19px on right for scrollbar -> 965px)
        layers.push(place(20.0, 62.0, 984.0, 16.0, dark_hdr(f.instructions_label.as_str(), 984.0, 16.0)));
        layers.push(place(20.0, 202.0, 984.0, 16.0, dark_hdr(f.hints_label.as_str(), 984.0, 16.0)));
        layers.push(place(20.0, 342.0, 984.0, 16.0, dark_hdr(f.history_label.as_str(), 984.0, 16.0)));
        let keys = ["esub_instr_text", "esub_instr_hints", "esub_instr_history"];
        for (i, value) in f.fields().into_iter().enumerate() {
            let control = INSTR_TEXT_BOXES[i];
            let window = self.instruction_windows[i].as_ref();
            let visible = window.map_or(value, |w| w.text.as_str());
            let field = dark_box(control, value, visible, 965.0, 120.0, true);
            let field = ProbeWrap::new(keys[i], value, field).into();
            let field = scroll::with_wheel(field, control, Message::InstructionScroll);
            if let Some(window) = window {
                let art = scroll::BarArt {
                    up: &self.assets.chrome.scroll_up_normal,
                    thumb: &self.assets.chrome.scroll_thumb,
                    down: &self.assets.chrome.scroll_down,
                };
                let r = window.bar;
                let (w, h) = (r.width() + 1.0, r.height() + 1.0);
                let bar = scroll::view_bar(
                    art,
                    control,
                    Some(&window.scroll),
                    (w * sx, h * sy),
                    r.top,
                    (sx, sy),
                    Message::InstructionScroll,
                );
                layers.push(place(r.left, r.top, w, h, bar));
            } else {
                // Keep the input at the same widget-tree index when a bar appears or disappears.
                layers.push(Space::new().into());
            }
            layers.push(place(20.0, instructions::TOPS[i], 965.0, 120.0, field));
        }

        // Import & Export buttons (`editor_instructions.rs:185-200`)
        layers.push(place(
            20.0,
            494.0,
            150.0,
            20.0,
            instr_btn("esub_instr_import", self.snapshot.instr_import_label.as_str(), Message::ImportText),
        ));
        layers.push(place(
            20.0,
            516.0,
            150.0,
            20.0,
            instr_btn("esub_instr_export", self.snapshot.instr_export_label.as_str(), Message::ExportText),
        ));

        // Localization Text File Name label & edit box (`editor_instructions.rs:201-208`)
        layers.push(place(200.0, 494.0, 400.0, 20.0, dark_hdr(f.localization_label.as_str(), 400.0, 20.0)));
        let file_name =
            dark_box(CTL_INSTR_LOCALIZATION, &f.localization_text, &f.localization_text, 400.0, 20.0, false);
        let file_name = ProbeWrap::new("esub_instr_localization", &f.localization_text, file_name).into();
        layers.push(place(200.0, 516.0, 400.0, 20.0, file_name));
    }

    /// Renders the Groups / Units list (`CTL_UNIT_LIST`, `0x3f1`) using the toolkit's `EE_SCREENS_SEPL_FONT_530`
    /// (`gU531930`, the game's Arial 10), yellow foreground on `YELLOW_BG` (`0.40`), blue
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
        // `editor_unit.rs`: the unit list's `EE_SCREENS_SEPL_FONT_530` (`gU531930`, the game's Arial 10)
        let unit_font = ControlFont::global(FONT_U531930);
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
        // `editor_players.rs:691-733` + `editor_sefmx.rs`: the Tech page's `gSeplScreenFont = gU531938` (Arial 14)
        let large_font = ControlFont::global(FONT_U531938);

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

        // Top 5 Players sub-tab buttons (`editor_players.rs:678-688`, tab 3 "Tech Tree" sunken)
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
            let caption = self.snapshot.players_tab_labels[i].as_str();
            let inner_rect =
                Rectangle { x: 0.0, y: 0.0, width: (150.0 * sx - 6.0).max(1.0), height: (25.0 * sy - 6.0).max(1.0) };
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
            let b = button(label_el)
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
                .on_press(msg);
            layers.push(place(
                i as f32 * 150.0,
                0.0,
                150.0,
                25.0,
                theme::bevel_frame(ProbeWrap::new(key, caption.to_string(), b).into(), 3.0, i == 3),
            ));
        }

        // Player label (`0x145`, x=5, y=50, w=140) & Player combo (`0x149`, x=5, y=74, 140x19)
        layers.push(place(
            5.0,
            50.0,
            140.0,
            16.0,
            ProbeWrap::new(
                "esub_tech_player_label",
                self.snapshot.tech_player_label.as_str(),
                make_hdr(self.snapshot.tech_player_label.as_str(), 140.0, 16.0, false),
            )
            .into(),
        ));
        let active_player_name =
            self.snapshot.players.get(self.snapshot.selected_player as usize).map(|p| p.label.as_str()).unwrap_or("");
        let p_rect = Rectangle {
            x: 0.0,
            y: 0.0,
            width: (140.0 * sx - 20.0 * sx - 4.0).max(1.0),
            height: (19.0 * sy - 4.0).max(1.0),
        };
        let p_lbl: Element<'a, Message, R> = if let Some(placed) =
            text_layout.label(active_player_name, p_rect, large_font, 0.0, Align::Left, false, gold)
        {
            placed.width(Length::Fill).height(Length::Fill).into()
        } else {
            text(active_player_name).font(font).size(text_sz).color(gold).into()
        };
        let arrow = &self.assets.chrome.controls.combo.arrow;
        let p_combo = closed_combo(p_lbl, dark_bg, arrow, (sx, sy));
        let p_combo = combo_button("esub_tech_player_combo", CTL_PLAYER_COMBO, active_player_name, p_combo);
        layers.push(place(5.0, 74.0, 140.0, 19.0, p_combo));
        layers.push(place(
            5.0,
            200.0,
            140.0,
            16.0,
            make_hdr(self.snapshot.tech_unit_types_label.as_str(), 140.0, 16.0, false),
        ));

        // Four technology filters at x=5, y=220 + i*25.
        let type_keys = ["esub_tech_type_0", "esub_tech_type_1", "esub_tech_type_2", "esub_tech_type_3"];
        let radio_label_rect = Rectangle { x: 0.0, y: 0.0, width: (120.0 * sx).max(1.0), height: 24.0 * sy };
        for (i, key) in type_keys.into_iter().enumerate() {
            let y = 220.0 + i as f32 * 25.0;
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
                container(
                    image::Image::new(radio_icon.clone())
                        .width(Length::Fixed(20.0 * sx))
                        .height(Length::Fixed(20.0 * sy))
                        .content_fit(ContentFit::Fill),
                )
                .padding(iced_core::Padding { top: 1.0 * sy, right: 0.0, bottom: 0.0, left: 0.0 })
                .height(Length::Fill)
                .align_y(alignment::Vertical::Top),
                container(lbl_el).width(Length::Fill).height(Length::Fill).align_y(alignment::Vertical::Center).style(
                    move |_| container::Style {
                        background: Some(Background::Color(dark_bg)),
                        border: Border::default(),
                        ..container::Style::default()
                    },
                ),
            ]
            .spacing(0.0)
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
                .width(Length::Fixed(20.0 * sx))
                .height(Length::Fixed(20.0 * sy))
                .content_fit(ContentFit::Fill),
            chk_lbl,
        ]
        .spacing(0.0)
        .align_y(alignment::Vertical::Center);
        let chk_btn = button(chk_row)
            .width(Length::Fill)
            .height(Length::Fill)
            .padding(0)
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

        // Enable / Disable Technologies headers (`0x147` at x=245, `0x148` at x=545; y=50, 250x16)
        layers.push(place(
            245.0,
            50.0,
            250.0,
            16.0,
            make_hdr(self.snapshot.tech_enable_label.as_str(), 250.0, 16.0, true),
        ));
        layers.push(place(
            545.0,
            50.0,
            250.0,
            16.0,
            make_hdr(self.snapshot.tech_disable_label.as_str(), 250.0, 16.0, true),
        ));

        let row_h = (17.0 * sy).max(12.0);
        let tech_list_font = self.fonts.get(super::toolkit_text::Face::Sans, 14, false);
        let tech_list_box = |control: u32,
                             title: &'a str,
                             items: &'a [String],
                             selected: Option<usize>,
                             probe_key: &'static str,
                             on_select: fn(usize) -> Message|
         -> Element<'a, Message, R> {
            let mut rows = column![].spacing(0.0).width(Length::Fill);
            // the toolkit list's window (its display line on): the scroll bar's
            let scroll = self.snapshot.list_scroll.get(&control);
            let window = scroll.map(|s| s.window(items.len())).unwrap_or(0..items.len());
            for (idx, item) in items.iter().enumerate().skip(window.start).take(window.len()) {
                let is_sel = selected == Some(idx) && (idx > 0 || scroll.is_some());
                let marked = self.snapshot.tech_marks[usize::from(control == CTL_TECH_DISABLED_LIST)]
                    .contains(&(idx - window.start));
                let item_lbl: Element<'a, Message, R> = if let Some(ref tf) = tech_list_font {
                    let mut glyphs = Vec::new();
                    let top = ((row_h - tf.line_height() as f32) * 0.5).floor().max(0.0);
                    let baseline = top + tf.ascent() as f32;
                    tf.place(item.as_str(), 0.0, baseline, &mut glyphs);
                    tf.text(glyphs, gold).width(Length::Fill).height(Length::Fixed(row_h)).into()
                } else {
                    container(text(item.as_str()).font(font).size(text_sz).color(gold))
                        .width(Length::Fill)
                        .height(Length::Fixed(row_h))
                        .align_y(alignment::Vertical::Center)
                        .padding([0.0, 2.0 * sx])
                        .into()
                };
                let row_btn =
                    button(item_lbl).width(Length::Fill).padding(0).on_press(on_select(idx)).style(move |_, status| {
                        let bg = if marked {
                            Color::from_rgb(0.38, 0.0, 0.0)
                        } else if is_sel {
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
            let inner =
                container(rows.height(Length::Fill)).width(Length::Fill).height(Length::Fill).style(move |_| {
                    container::Style {
                        background: Some(Background::Color(dark_bg)),
                        border: Border::default(),
                        ..container::Style::default()
                    }
                });
            let list_bevel = theme::bevel_frame(inner.into(), 3.0, true);
            let sb_track = theme::bevel_frame(Space::new().width(Length::Fill).height(Length::Fill).into(), 3.0, true);
            let art = scroll::BarArt {
                up: &self.assets.chrome.scroll_up_normal,
                thumb: &self.assets.chrome.scroll_thumb,
                down: &self.assets.chrome.scroll_down,
            };
            let bar = scroll::view_bar(art, control, scroll, (20.0, 443.0 * sy), 77.0, (sx, sy), Message::ListScroll);
            let sb = Stack::with_children(vec![
                column![
                    Space::new().width(Length::Fixed(21.0)).height(Length::Fixed(20.0 * sy)),
                    container(sb_track).width(Length::Fixed(21.0)).height(Length::Fill),
                    Space::new().width(Length::Fixed(21.0)).height(Length::Fixed(20.0 * sy)),
                ]
                .into(),
                bar,
            ])
            .width(Length::Fixed(21.0))
            .height(Length::Fill);
            let list_box = Stack::with_children(vec![
                list_bevel,
                theme::place(sb, 250.0 * sx - 21.0, 3.0, Length::Fixed(21.0), Length::Fixed(443.0 * sy)),
            ])
            .width(Length::Fill)
            .height(Length::Fill);
            ProbeWrap::new(
                probe_key,
                title.to_string(),
                scroll::with_wheel(list_box.into(), control, Message::ListScroll),
            )
            .into()
        };

        // 2 tech lists (`0x154` at x=245, `0x155` at x=545; y=74, 250x450)
        layers.push(place(
            245.0,
            74.0,
            250.0,
            450.0,
            tech_list_box(
                CTL_TECH_ENABLED_LIST,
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
                CTL_TECH_DISABLED_LIST,
                self.snapshot.tech_disable_label.as_str(),
                &self.snapshot.tech_disabled_items,
                self.snapshot.tech_disabled_selection,
                "esub_tech_disabled_list",
                Message::SelectDisabledTech,
            ),
        ));

        // Single transfers repeat while held, all-item transfers fire on release.
        let arrow_keys = ["esub_tech_arrow_0", "esub_tech_arrow_1", "esub_tech_arrow_2", "esub_tech_arrow_3"];
        let arrow_inner_rect =
            Rectangle { x: 0.0, y: 0.0, width: (40.0 * sx - 6.0).max(1.0), height: (25.0 * sy - 6.0).max(1.0) };
        for (k, (key, y)) in arrow_keys.into_iter().zip([240.0, 271.0, 302.0, 333.0]).enumerate() {
            let arrow = TechArrow::ALL[k];
            let caption = arrow.caption();
            let pressed = self.held_arrow.is_some_and(|(held, _)| held == arrow);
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
            let btn = button(label_el).padding(0).width(Length::Fill).height(Length::Fill).style(move |_, status| {
                let bg = match status {
                    _ if pressed => Color::from_rgba(0.12, 0.12, 0.12, 0.95),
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
            let btn: Element<'a, Message, R> = if arrow.single() {
                mouse_area(btn)
                    .on_press(Message::HoldTechnology(arrow))
                    .on_release(Message::ReleaseTechnology(arrow))
                    .on_exit(Message::ReleaseTechnology(arrow))
                    .interaction(iced_core::mouse::Interaction::Pointer)
                    .into()
            } else {
                btn.on_press(Message::MoveTechnology(arrow)).into()
            };
            layers.push(place(
                500.0,
                y,
                40.0,
                25.0,
                ProbeWrap::new(key, caption.to_string(), theme::bevel_frame(btn, 3.0, false)).into(),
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

/// The toolkit's drop-down of a combo box at `at` (x, y, width at 1024 x 768; its lines and selection `combo`, its
/// list's limit `max`), at the editor's scale: from the combo box's left, right under its 19-pixel text box, as wide
/// as the control (a pixel wider than the closed box), a 2 px sunken bevel around a black list, a line every 17 px
/// from 2 px in with its text 3 px in, the selected line pure blue from its top for 16 px and as wide as the list's
/// inside less a pixel, gold text in the screen font (`gU531938`). As `UIComboBox::OpenListBox` it opens above the
/// box when it does not fit below and there is more room above, never taller than the room or the limit; a list
/// longer than that shows its first lines. Probed as `combo_popup` with the selected line; a line's click is
/// `on_select(line)`.
pub fn toolkit_dropdown<'a, M: Clone + 'a, R: UiRenderer + 'static>(
    fonts: &FontCache,
    combo: &ComboSnapshot,
    at: [f32; 3],
    max: f32,
    (sx, sy): (f32, f32),
    on_select: impl Fn(usize) -> M,
) -> Element<'a, M, R> {
    let [cx, cy, cw] = at;
    let (top, height) = dropdown_rect(cy, combo.lines.len(), max);
    let shown = ((height - 2.0 * LIST_BORDER - 2.0) / LIST_LINE_PITCH).floor().max(0.0) as usize;
    let gold = Color::from_rgb8(255, 248, 32);
    let text_layout =
        TextLayout { fonts, window_height: sy * theme::DESIGN.height, designed_height: theme::DESIGN.height };
    let font = text_layout.font(ControlFont::global(FONT_U531938), Rectangle::default(), 0.0);
    let mut layers: Vec<Element<'a, M, R>> = vec![BevelRect::new(Color::BLACK, LIST_BORDER * sy, false).into()];
    for (i, line) in combo.lines.iter().enumerate().take(shown) {
        let line_top = LIST_BORDER + i as f32 * LIST_LINE_PITCH;
        let mut item = Stack::new();
        if combo.selected == Some(i) {
            item = item.push(
                container(Space::new())
                    .width(Length::Fixed((cw - 2.0 * LIST_BORDER - 1.0) * sx))
                    .height(Length::Fixed((LIST_LINE_PITCH - 1.0) * sy))
                    .style(|_| container::Style { background: Some(LIST_SELECTION.into()), ..Default::default() }),
            );
        }
        if let Some(f) = &font {
            // `UILBString::DrawTextA`: the line at the list's inset (its border and a pixel); the item starts at the
            // border, and the placed text stands a pixel right of and below its origin (measured: the glyphs' first
            // column at x 623 and the line's top at y 152 for the list at 620, 149)
            let glyphs = super::toolkit_text::list_row(f, line, -1.0, 0);
            item = item.push(f.text(glyphs, gold).width(Length::Fill).height(Length::Fill));
        }
        let item = button(item.width(Length::Fill).height(Length::Fill))
            .on_press(on_select(i))
            .padding(0)
            .width(Length::Fill)
            .height(Length::Fill)
            .style(|_, _| button::Style { background: None, ..button::Style::default() });
        layers.push(theme::place(
            item,
            LIST_BORDER * sx,
            line_top * sy,
            Length::Fixed((cw - 2.0 * LIST_BORDER - 1.0) * sx),
            Length::Fixed(LIST_LINE_PITCH * sy),
        ));
    }
    let list = Stack::with_children(layers).width(Length::Fixed(cw * sx)).height(Length::Fixed(height * sy));
    let selected = combo.selected.and_then(|i| combo.lines.get(i)).cloned().unwrap_or_default();
    let list = ProbeWrap::new("combo_popup", selected, list);
    theme::place(list, cx * sx, top * sy, Length::Fixed(cw * sx), Length::Fixed(height * sy))
}

/// A click anywhere outside an open drop-down: it only closes it (the toolkit's list takes that click).
pub fn dropdown_click_catcher<'a, M: Clone + 'a, R: UiRenderer + 'a>(close: M) -> Element<'a, M, R> {
    button(Space::new().width(Length::Fill).height(Length::Fill))
        .padding(0)
        .width(Length::Fill)
        .height(Length::Fill)
        .style(|_, _| button::Style { background: None, ..button::Style::default() })
        .on_press(close)
        .into()
}

/// `content` with the pointer's moves reported in design pixels (the toolkit form's mouse location: its controls'
/// mouse-over and its help label follow the pointer as on the toolkit's screen).
pub(super) fn pointer_layer<'a, M: Clone + 'a, R: UiRenderer + 'static>(
    content: Element<'a, M, R>,
    scale: (f32, f32),
    moved: impl Fn(i32, i32) -> M + 'a,
) -> Element<'a, M, R> {
    mouse_area(content)
        .on_move(move |p| {
            let d = slider::design_point(p, scale);
            moved(d.x as i32, d.y as i32)
        })
        .into()
}

/// `shown` made a click target (a toolkit control the click goes to), probed as `key` with `label`.
fn clickable<'a, R: UiRenderer + 'a>(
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

fn place_rect<'a, M: 'a, R: UiRenderer + 'a>(
    rect: Rectangle,
    content: impl Into<Element<'a, M, R>>,
) -> Element<'a, M, R> {
    theme::place(content, rect.x, rect.y, Length::Fixed(rect.width), Length::Fixed(rect.height))
}

/// A closed combo box as the toolkit draws it: its text box (the box's background under the toolkit's 2-pixel sunken
/// border, cut at the corners as it draws it: [`border::ToolkitBorder`]) with the line `text` in it, then its
/// 19-pixel arrow button.
pub(super) fn closed_combo<'a, M: 'a, R: UiRenderer + 'static>(
    text: Element<'a, M, R>,
    background: Color,
    arrow: &iced_core::image::Handle,
    (sx, sy): (f32, f32),
) -> Element<'a, M, R> {
    let text_box = Stack::with_children(vec![
        border::ToolkitBorder::new(background, 2, true, (sx, sy)).into(),
        container(text).padding(2.0).width(Length::Fill).height(Length::Fill).into(),
    ])
    .width(Length::Fill)
    .height(Length::Fill);
    row![
        text_box,
        image::Image::new(arrow.clone())
            .width(Length::Fixed(19.0 * sx))
            .height(Length::Fixed(19.0 * sy))
            .content_fit(ContentFit::Fill),
    ]
    .spacing(0.0)
    .align_y(alignment::Vertical::Center)
    .into()
}

/// A closed combo box `shown` made a button: a click opens its drop-down (`UIComboBox::MouseLButtonDown`). Probed as
/// `key` with its shown line.
fn combo_button<'a, R: UiRenderer + 'a>(
    key: &'static str,
    control: u32,
    value: &'a str,
    shown: Element<'a, Message, R>,
) -> Element<'a, Message, R> {
    let b = button(shown)
        .padding(0)
        .width(Length::Fill)
        .height(Length::Fill)
        .style(|_, _| button::Style { background: None, border: Border::default(), ..button::Style::default() })
        .on_press(Message::ToggleCombo(control));
    ProbeWrap::new(key, value.to_string(), b).into()
}

/// An edit cell: the box `shown` (its text laid out the toolkit's way) under a text input that takes the typing. The
/// input draws nothing of its own, so the cell looks as the toolkit's edit box does; each change goes to the
/// toolkit's box ([`Message::EditCell`]).
fn edit_cell<'a, R: UiRenderer + 'a>(
    shown: Element<'a, Message, R>,
    control: u32,
    value: &'a str,
    size: f32,
) -> Element<'a, Message, R> {
    let input = text_input("", value)
        .on_input(move |text| Message::EditCell { control, text })
        .size(size)
        .padding(0)
        .width(Length::Fill)
        .style(|_, _| text_input::Style {
            background: Color::TRANSPARENT.into(),
            border: Border::default(),
            icon: Color::TRANSPARENT,
            placeholder: Color::TRANSPARENT,
            value: Color::TRANSPARENT,
            selection: Color::TRANSPARENT,
        });
    let input = container(input).width(Length::Fill).height(Length::Fill).center_y(Length::Fill);
    Stack::with_children(vec![shown, input.into()]).width(Length::Fill).height(Length::Fill).into()
}

/// The editor's sliders' input layer (a file of its own: `editor_widgets/slider.rs`).
#[path = "editor_widgets/slider.rs"]
pub mod slider;

/// The toolkit's control border, drawn as the toolkit draws it (`editor_widgets/border.rs`).
#[path = "editor_widgets/border.rs"]
pub mod border;

/// The editor lists' scroll bars (`editor_widgets/scroll.rs`).
#[path = "editor_widgets/scroll.rs"]
pub mod scroll;
pub(crate) mod tech_scroll;

/// The editor form's help label (`editor_widgets/help.rs`).
#[path = "editor_widgets/help.rs"]
pub mod help;

/// An edit box: the box `shown` (its text laid out the toolkit's way) under a text input as high as the box
/// (`height`, logical pixels) that takes the typing. The input draws nothing of its own; each change goes to the
/// toolkit's box ([`Message::EditCell`]) and Enter, when `submit`, to its Enter ([`Message::SubmitText`]).
fn edit_box<'a, R: UiRenderer + 'a>(
    shown: Element<'a, Message, R>,
    control: u32,
    value: &'a str,
    size: f32,
    height: f32,
    submit: bool,
) -> Element<'a, Message, R> {
    let on_submit = submit.then_some(Message::SubmitText(control));
    typing_layer(shown, value, size, height, move |text| Message::EditCell { control, text }, on_submit)
}

/// A toolkit edit box drawn by `shown` with a text input over it that takes the typing: transparent (no background,
/// text, caret or selection of its own: the box shows the toolkit's text), as high as the box (`height`, logical
/// pixels) so a click anywhere in it focuses it; each change is `on_input(text)`, Enter `on_submit`.
pub fn typing_layer<'a, M: Clone + 'a, R: UiRenderer + 'a>(
    shown: Element<'a, M, R>,
    value: &str,
    size: f32,
    height: f32,
    on_input: impl Fn(String) -> M + 'a,
    on_submit: Option<M>,
) -> Element<'a, M, R> {
    let pad = ((height - size * 1.3) * 0.5).max(0.0);
    let mut input = text_input("", value)
        .on_input(on_input)
        .size(size)
        .padding(iced_core::Padding { top: pad, bottom: pad, left: 0.0, right: 0.0 })
        .width(Length::Fill)
        .style(|_, _| text_input::Style {
            background: Color::TRANSPARENT.into(),
            border: Border::default(),
            icon: Color::TRANSPARENT,
            placeholder: Color::TRANSPARENT,
            value: Color::TRANSPARENT,
            selection: Color::TRANSPARENT,
        });
    if let Some(m) = on_submit {
        input = input.on_submit(m);
    }
    let input = container(input).width(Length::Fill).height(Length::Fill).center_y(Length::Fill);
    Stack::with_children(vec![shown, input.into()]).width(Length::Fill).height(Length::Fill).into()
}

#[cfg(test)]
#[path = "editor_subscreens_tests.rs"]
mod tests;
