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
//! - **Groups** (`screens/editor_groups.rs`): Scenario unit/object groups hierarchy (`TreeView`) and group properties
//!   (`PropertyGrid`).
//! - **Tech** (`screens/editor_tech.rs` & `editor_players.rs`): Per-player epoch range and filterable technology
//!   enable/disable palette (`PaletteList`), plus `Open Civ Builder`.
//!
//! Pure safe Rust, generic over [`ee_iced::UiRenderer`] for both `iced_wgpu` and `iced_tiny_skia`,
//! dispatching strictly through `screens::scenario_editor_ffi` and safe toolkit control triggers (never `with_world_mut`).

use ee_iced::{
    toggle_tree_node, EditorWidgetSkin, Element, FlatButton, FlatButtonSkin, PaletteItem, PaletteList, PanelSkin,
    PropertyChange, PropertyGrid, PropertyRow, PropertyValue, SkinnedPanel, TreeNode, TreeView, UiRenderer,
};
use iced_core::{alignment, Background, Border, Color, Length, Rectangle, Size};
use iced_widget::{button, column, container, row, scrollable, text, Space, Stack};

use super::theme;
use crate::screens::editor_groups::{TAB_INSTRUCTIONS, TAB_MAP, TAB_PLAYERS, TAB_TRIGGERS, TAB_UNITS};
use crate::screens::editor_map::MAP_SIZES;
use crate::screens::scenario_editor::{
    EE_SCREENS_SE_ALPHA_SORT, EE_SCREENS_SE_AREA_CHECK, EE_SCREENS_SE_CENTER_CAMERA_ON_AREA,
    EE_SCREENS_SE_DEC_PRIORITY, EE_SCREENS_SE_DELETE_ENTRY, EE_SCREENS_SE_DISPLAY_EPOCH, EE_SCREENS_SE_DUPLICATE_ENTRY,
    EE_SCREENS_SE_FIND_TEXT, EE_SCREENS_SE_INC_PRIORITY, EE_SCREENS_SE_NEW_ENTRY, EE_SCREENS_SE_NEW_PLAYER,
    EE_SCREENS_SE_OPEN_CIV_BUILDER, EE_SCREENS_SE_SHOW_TAB,
};

/// Logical form id for the iced Scenario Editor Sub-Dialogs overlay (hosted over `EEUIFScenarioEditor`,
/// `u32::MAX`, when `ui_iced.editor_subscreens` is enabled).
pub const FORM_EDITOR_SUBSCREENS: u32 = 0xFFFF_FFFE;

// Toolkit control IDs on `EEUIFScenarioEditor` (`editor_map.rs`, `editor_area.rs`, `editor_instructions.rs`,
// `editor_form.rs`).
pub const CTL_TAB_BASE: u32 = 220;
pub const CTL_MAP_CREATE: u32 = 0x65;
pub const CTL_MAP_SEED_RADIO: u32 = 0x6d;
pub const CTL_MAP_BLANK_RADIO: u32 = 0x6e;
pub const CTL_MAP_RANDOM_RADIO: u32 = 0x6f;
pub const CTL_AREA_MODE_COMBO: u32 = 0x898;
pub const CTL_AREA_CENTER_BTN: u32 = 0x89a;
pub const CTL_INSTR_MAP_FILES: u32 = 0x44d;
pub const CTL_INSTR_MOVIE_FILES: u32 = 0x44f;
pub const CTL_INSTR_SOUND_FILES: u32 = 0x451;
pub const CTL_INSTR_TEXT: u32 = 0x453;
pub const CTL_INSTR_AFTERMATH: u32 = 0x455;
pub const CTL_INSTR_HINTS: u32 = 0x457;
pub const CTL_INSTR_IMPORT: u32 = 0x459;
pub const CTL_INSTR_EXPORT: u32 = 0x45a;
pub const CTL_LOAD_TEXT: u32 = 9;
pub const CTL_HELP_LABEL: u32 = 0x10;
pub const CTL_PLAYER_COMBO: u32 = 0x149;

/// Layout bounds of the centered sub-dialog frame (fractional 1024 x 768 coordinates).
pub const RECT_DIALOG: [f32; 4] = [0.04, 0.05, 0.96, 0.95];

/// Returns `true` when `form_tab` (`screens::editor_groups::TAB_*`) is a full-screen sub-dialog tab.
pub const fn is_subscreen_tab(form_tab: usize) -> bool {
    matches!(form_tab as u32, TAB_MAP | TAB_PLAYERS | TAB_INSTRUCTIONS)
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

    pub const fn label(self) -> &'static str {
        match self {
            SubscreenKind::Map => "Map",
            SubscreenKind::Players => "Players",
            SubscreenKind::Areas => "Areas",
            SubscreenKind::Instructions => "Instructions",
            SubscreenKind::Groups => "Groups",
            SubscreenKind::Tech => "Tech",
        }
    }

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

    pub const fn label(self) -> &'static str {
        match self {
            MapMode::Blank => "Blank Map",
            MapMode::Random => "Random Map",
            MapMode::ElevationFile => "Elevation File",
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

    pub const fn label(self) -> &'static str {
        match self {
            PlayersPage::General => "General",
            PlayersPage::Diplomacy => "Diplomacy",
            PlayersPage::Ai => "AI",
            PlayersPage::GameOptions => "Game Options",
        }
    }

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
    pub const fn label(self) -> &'static str {
        match self {
            DiplomaticStance::Ally => "Ally",
            DiplomaticStance::Neutral => "Neutral",
            DiplomaticStance::Enemy => "Enemy",
        }
    }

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
    pub const fn label(self) -> &'static str {
        match self {
            AreaMode::Rectangle => "Rectangular Area",
            AreaMode::TownTile => "Town Tile",
        }
    }
}

/// Read-only host interface for populating an [`EditorSubscreensScreen`] [`Snapshot`].
pub trait EditorSubscreensHost {
    fn string(&mut self, id: u32) -> String;
    fn label_text(&mut self, control: u32) -> String;
    fn list_lines(&mut self, control: u32) -> Vec<String>;
    fn active_tab_index(&mut self) -> usize;
}

/// Immutable snapshot of Scenario Editor sub-dialog state.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Snapshot {
    pub active_subscreen: SubscreenKind,
    // Map
    pub map_mode: MapMode,
    pub map_props: Vec<PropertyRow>,
    // Players
    pub players_page: PlayersPage,
    pub players: Vec<PaletteItem>,
    pub selected_player: u32,
    pub player_general_props: Vec<PropertyRow>,
    pub player_ai_props: Vec<PropertyRow>,
    pub game_option_props: Vec<PropertyRow>,
    /// Pairwise diplomacy stances for players `0..4` (compact 4x4 editable preview).
    pub diplomacy: [[DiplomaticStance; 4]; 4],
    // Areas
    pub area_mode: AreaMode,
    pub areas_tree: Vec<TreeNode>,
    pub selected_area: Option<u32>,
    pub area_props: Vec<PropertyRow>,
    // Instructions
    pub instruction_media_props: Vec<PropertyRow>,
    pub instruction_text_props: Vec<PropertyRow>,
    // Groups
    pub groups_tree: Vec<TreeNode>,
    pub selected_group: Option<u32>,
    pub group_props: Vec<PropertyRow>,
    // Tech
    pub tech_epoch_props: Vec<PropertyRow>,
    pub tech_palette: Vec<PaletteItem>,
    pub selected_tech: Option<u32>,
    pub disabled_techs: Vec<u32>,
    // Status
    pub status_text: String,
    pub help_text: String,
}

impl Snapshot {
    /// Reads the current Scenario Editor sub-dialogs state from `host`, filling rich defaults where live lists are
    /// not yet populated.
    pub fn read(host: &mut impl EditorSubscreensHost) -> Self {
        let active_subscreen = SubscreenKind::from_form_tab_index(host.active_tab_index());
        let status_raw = host.label_text(CTL_LOAD_TEXT);
        let help_raw = host.label_text(CTL_HELP_LABEL);
        let status_text = if status_raw.is_empty() { "Scenario Editor Sub-Dialogs".into() } else { status_raw };
        let help_text = if help_raw.is_empty() {
            "Configure Map, Players, Areas, Instructions, Groups, and Tech.".into()
        } else {
            help_raw
        };

        let live_players = host.list_lines(CTL_PLAYER_COMBO);
        let players = if live_players.is_empty() {
            default_players_palette()
        } else {
            live_players
                .into_iter()
                .enumerate()
                .map(|(i, name)| PaletteItem::new(i as u32, if i == 0 { "Human" } else { "CPU" }, name))
                .collect()
        };

        let mut diplomacy = [[DiplomaticStance::Enemy; 4]; 4];
        for (i, row) in diplomacy.iter_mut().enumerate() {
            row[i] = DiplomaticStance::Ally;
        }
        diplomacy[0][1] = DiplomaticStance::Neutral;
        diplomacy[1][0] = DiplomaticStance::Neutral;

        Self {
            active_subscreen,
            map_mode: MapMode::Blank,
            map_props: default_map_props(),
            players_page: PlayersPage::General,
            players,
            selected_player: 0,
            player_general_props: default_player_general_props(),
            player_ai_props: default_player_ai_props(),
            game_option_props: default_game_option_props(),
            diplomacy,
            area_mode: AreaMode::Rectangle,
            areas_tree: default_areas_tree(),
            selected_area: Some(101),
            area_props: default_area_props(),
            instruction_media_props: default_instruction_media_props(),
            instruction_text_props: default_instruction_text_props(),
            groups_tree: default_groups_tree(),
            selected_group: Some(10),
            group_props: default_group_props(),
            tech_epoch_props: default_tech_epoch_props(),
            tech_palette: default_tech_palette(),
            selected_tech: Some(0),
            disabled_techs: vec![4],
            status_text,
            help_text,
        }
    }
}

fn default_map_props() -> Vec<PropertyRow> {
    let size_options: Vec<String> = MAP_SIZES.iter().map(|s| s.to_string()).collect();
    vec![
        PropertyRow {
            id: 1,
            label: "Width".into(),
            value: PropertyValue::Cycle { options: size_options.clone(), selected: 8 },
        },
        PropertyRow {
            id: 2,
            label: "Height".into(),
            value: PropertyValue::Cycle { options: size_options, selected: 8 },
        },
        PropertyRow {
            id: 3,
            label: "Default Terrain".into(),
            value: PropertyValue::Cycle {
                options: vec!["Grassland".into(), "Desert".into(), "Arctic".into(), "Deep Water".into()],
                selected: 0,
            },
        },
        PropertyRow {
            id: 4,
            label: "Map Style".into(),
            value: PropertyValue::Cycle {
                options: vec!["Continental".into(), "Plains".into(), "Islands".into(), "Mediterranean".into()],
                selected: 0,
            },
        },
        PropertyRow {
            id: 5,
            label: "Random Seed".into(),
            value: PropertyValue::Number { value: 42195, min: 0, max: 999_999, step: 100 },
        },
        PropertyRow {
            id: 6,
            label: "Water Depth".into(),
            value: PropertyValue::Number { value: 12, min: 1, max: 64, step: 1 },
        },
        PropertyRow {
            id: 7,
            label: "Land Height".into(),
            value: PropertyValue::Number { value: 32, min: 1, max: 64, step: 1 },
        },
    ]
}

fn default_players_palette() -> Vec<PaletteItem> {
    vec![
        PaletteItem::new(0, "Human", "Player 1").with_subtitle("Greece · Blue"),
        PaletteItem::new(1, "CPU", "Player 2").with_subtitle("Rome · Red"),
        PaletteItem::new(2, "CPU", "Player 3").with_subtitle("Egypt · Yellow"),
        PaletteItem::new(3, "CPU", "Player 4").with_subtitle("Babylon · Green"),
        PaletteItem::new(4, "World", "Gaia / Nature").with_subtitle("Neutral"),
    ]
}

fn default_player_general_props() -> Vec<PropertyRow> {
    vec![
        PropertyRow { id: 1, label: "Player Name".into(), value: PropertyValue::Text("Player 1".into()) },
        PropertyRow {
            id: 2,
            label: "Civilization".into(),
            value: PropertyValue::Cycle {
                options: vec![
                    "Custom / None".into(),
                    "Greece".into(),
                    "Rome".into(),
                    "England".into(),
                    "Germany".into(),
                ],
                selected: 1,
            },
        },
        PropertyRow {
            id: 3,
            label: "Color".into(),
            value: PropertyValue::Cycle {
                options: vec![
                    "Blue".into(),
                    "Red".into(),
                    "Yellow".into(),
                    "Green".into(),
                    "Orange".into(),
                    "Purple".into(),
                ],
                selected: 0,
            },
        },
        PropertyRow { id: 4, label: "CPU Controlled".into(), value: PropertyValue::Toggle(false) },
        PropertyRow {
            id: 5,
            label: "Food".into(),
            value: PropertyValue::Number { value: 500, min: 0, max: 50_000, step: 100 },
        },
        PropertyRow {
            id: 6,
            label: "Wood".into(),
            value: PropertyValue::Number { value: 500, min: 0, max: 50_000, step: 100 },
        },
        PropertyRow {
            id: 7,
            label: "Stone".into(),
            value: PropertyValue::Number { value: 300, min: 0, max: 50_000, step: 100 },
        },
        PropertyRow {
            id: 8,
            label: "Gold".into(),
            value: PropertyValue::Number { value: 300, min: 0, max: 50_000, step: 100 },
        },
        PropertyRow {
            id: 9,
            label: "Iron".into(),
            value: PropertyValue::Number { value: 200, min: 0, max: 50_000, step: 100 },
        },
    ]
}

fn default_player_ai_props() -> Vec<PropertyRow> {
    vec![
        PropertyRow { id: 1, label: "AI Active".into(), value: PropertyValue::Toggle(true) },
        PropertyRow { id: 2, label: "Cheating".into(), value: PropertyValue::Toggle(false) },
        PropertyRow { id: 3, label: "Can Attack".into(), value: PropertyValue::Toggle(true) },
        PropertyRow { id: 4, label: "Can Defend".into(), value: PropertyValue::Toggle(true) },
        PropertyRow { id: 5, label: "Can Build".into(), value: PropertyValue::Toggle(true) },
        PropertyRow { id: 6, label: "Can Explore".into(), value: PropertyValue::Toggle(true) },
        PropertyRow { id: 7, label: "Can Gather".into(), value: PropertyValue::Toggle(true) },
        PropertyRow {
            id: 8,
            label: "Citizen %".into(),
            value: PropertyValue::Number { value: 40, min: 0, max: 100, step: 5 },
        },
    ]
}

fn default_game_option_props() -> Vec<PropertyRow> {
    vec![
        PropertyRow {
            id: 1,
            label: "Max Players".into(),
            value: PropertyValue::Number { value: 4, min: 2, max: 16, step: 1 },
        },
        PropertyRow {
            id: 2,
            label: "Unit Limit".into(),
            value: PropertyValue::Number { value: 800, min: 100, max: 2000, step: 50 },
        },
        PropertyRow { id: 3, label: "Shared LOS".into(), value: PropertyValue::Toggle(true) },
        PropertyRow { id: 4, label: "Observer Mode".into(), value: PropertyValue::Toggle(false) },
        PropertyRow { id: 5, label: "Reveal Map".into(), value: PropertyValue::Toggle(false) },
    ]
}

fn default_areas_tree() -> Vec<TreeNode> {
    vec![TreeNode::branch(
        1,
        "Scenario Areas",
        true,
        vec![
            TreeNode::leaf(101, "Start Camp [12, 14 -> 28, 30]"),
            TreeNode::leaf(102, "River Crossing [45, 40 -> 62, 55]"),
            TreeNode::leaf(103, "Enemy Citadel [80, 75 -> 96, 92]"),
        ],
    )]
}

fn default_area_props() -> Vec<PropertyRow> {
    vec![
        PropertyRow { id: 1, label: "Area Name".into(), value: PropertyValue::Text("Start Camp".into()) },
        PropertyRow {
            id: 2,
            label: "Left X".into(),
            value: PropertyValue::Number { value: 12, min: 0, max: 400, step: 1 },
        },
        PropertyRow {
            id: 3,
            label: "Top Y".into(),
            value: PropertyValue::Number { value: 14, min: 0, max: 400, step: 1 },
        },
        PropertyRow {
            id: 4,
            label: "Right X".into(),
            value: PropertyValue::Number { value: 28, min: 0, max: 400, step: 1 },
        },
        PropertyRow {
            id: 5,
            label: "Bottom Y".into(),
            value: PropertyValue::Number { value: 30, min: 0, max: 400, step: 1 },
        },
    ]
}

fn default_instruction_media_props() -> Vec<PropertyRow> {
    vec![
        PropertyRow {
            id: 1,
            label: "Map Image (.jpg)".into(),
            value: PropertyValue::Cycle {
                options: vec!["(None)".into(), "greece_map.jpg".into(), "mediterranean.jpg".into()],
                selected: 0,
            },
        },
        PropertyRow {
            id: 2,
            label: "Intro Movie (.mpg)".into(),
            value: PropertyValue::Cycle { options: vec!["(None)".into(), "intro.mpg".into()], selected: 0 },
        },
        PropertyRow {
            id: 3,
            label: "Voiceover (.mp3)".into(),
            value: PropertyValue::Cycle { options: vec!["(None)".into(), "briefing.mp3".into()], selected: 0 },
        },
        PropertyRow {
            id: 4,
            label: "Localization File".into(),
            value: PropertyValue::Text("scenario_text.txt".into()),
        },
    ]
}

fn default_instruction_text_props() -> Vec<PropertyRow> {
    vec![
        PropertyRow {
            id: 1,
            label: "Instructions".into(),
            value: PropertyValue::Text("Establish a town and defeat the enemy.".into()),
        },
        PropertyRow {
            id: 2,
            label: "Hints".into(),
            value: PropertyValue::Text("Scout the river crossing early.".into()),
        },
        PropertyRow { id: 3, label: "History".into(), value: PropertyValue::Text("Set in the Bronze Age.".into()) },
        PropertyRow {
            id: 4,
            label: "Aftermath".into(),
            value: PropertyValue::Text("Victory secured the trade routes.".into()),
        },
    ]
}

fn default_groups_tree() -> Vec<TreeNode> {
    vec![
        TreeNode::branch(
            10,
            "Vanguard Squad (Player 1)",
            true,
            vec![TreeNode::leaf(101, "Swordsman x6"), TreeNode::leaf(102, "Archer x4")],
        ),
        TreeNode::branch(
            20,
            "Town Garrison (Player 2)",
            true,
            vec![TreeNode::leaf(201, "Spearman x5"), TreeNode::leaf(202, "Watch Tower x2")],
        ),
        TreeNode::leaf(30, "Patrol Scouts (Player 2)"),
    ]
}

fn default_group_props() -> Vec<PropertyRow> {
    vec![
        PropertyRow { id: 1, label: "Group Name".into(), value: PropertyValue::Text("Vanguard Squad".into()) },
        PropertyRow {
            id: 2,
            label: "Owner".into(),
            value: PropertyValue::Cycle {
                options: vec!["Player 1".into(), "Player 2".into(), "Player 3".into(), "Player 4".into()],
                selected: 0,
            },
        },
        PropertyRow {
            id: 3,
            label: "Stance".into(),
            value: PropertyValue::Cycle {
                options: vec!["Aggressive".into(), "Defensive".into(), "Stand Ground".into()],
                selected: 1,
            },
        },
        PropertyRow { id: 4, label: "Locked".into(), value: PropertyValue::Toggle(false) },
    ]
}

fn default_tech_epoch_props() -> Vec<PropertyRow> {
    vec![
        PropertyRow {
            id: 1,
            label: "Start Epoch".into(),
            value: PropertyValue::Number { value: 1, min: 1, max: 14, step: 1 },
        },
        PropertyRow {
            id: 2,
            label: "End Epoch".into(),
            value: PropertyValue::Number { value: 14, min: 1, max: 14, step: 1 },
        },
        PropertyRow {
            id: 3,
            label: "Current Epoch".into(),
            value: PropertyValue::Number { value: 1, min: 1, max: 14, step: 1 },
        },
    ]
}

fn default_tech_palette() -> Vec<PaletteItem> {
    vec![
        PaletteItem::new(0, "Epoch 1", "Clubman").with_subtitle("Enabled"),
        PaletteItem::new(1, "Epoch 1", "Granary").with_subtitle("Enabled"),
        PaletteItem::new(2, "Epoch 2", "Bronze Working").with_subtitle("Enabled"),
        PaletteItem::new(3, "Epoch 3", "Phalanx").with_subtitle("Enabled"),
        PaletteItem::new(4, "Epoch 4", "Catapult").with_subtitle("Disabled"),
        PaletteItem::new(5, "Epoch 5", "Knight").with_subtitle("Enabled"),
    ]
}

/// GPU/CPU visual assets for [`EditorSubscreensScreen`].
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

/// Actions dispatched from [`EditorSubscreensScreen::update`] to the UI thread (pure safe Rust, never `with_world_mut`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    /// Dispatch a scenario editor screen event through `screens::scenario_editor_ffi::dispatch`.
    ScenarioEvent(u32),
    /// Trigger a toolkit control's `ButtonUp` on the live `EEUIFScenarioEditor` form.
    TriggerControl(u32),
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
    // Groups
    GroupTreeSelect(u32),
    GroupTreeToggle(u32),
    GroupPropertyChanged(PropertyChange),
    NewGroup,
    DeleteGroup,
    // Tech
    TechEpochChanged(PropertyChange),
    SelectTech(u32),
    TechCategory(Option<String>),
    TechFilter(String),
    ToggleSelectedTech,
    EnableAllTechs,
    DisableAllTechs,
    OpenCivBuilder,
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
    player_category: Option<String>,
    player_filter: String,
    tech_category: Option<String>,
    tech_filter: String,
}

impl EditorSubscreensScreen {
    pub fn new(assets: Assets, snapshot: Snapshot) -> Self {
        Self {
            assets,
            snapshot,
            player_category: None,
            player_filter: String::new(),
            tech_category: None,
            tech_filter: String::new(),
        }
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
            Message::CreateMap => {
                self.snapshot.status_text = format!("Creating {}...", self.snapshot.map_mode.label());
                vec![Action::TriggerControl(CTL_MAP_CREATE)]
            }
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
                Vec::new()
            }
            Message::GroupTreeToggle(id) => {
                toggle_tree_node(&mut self.snapshot.groups_tree, id);
                Vec::new()
            }
            Message::GroupPropertyChanged(change) => {
                apply_property_change(&mut self.snapshot.group_props, change);
                Vec::new()
            }
            Message::NewGroup => {
                let next_id = self.snapshot.groups_tree.iter().map(|n| n.id).max().unwrap_or(0) + 10;
                self.snapshot.groups_tree.push(TreeNode::leaf(next_id, format!("New Group {next_id}")));
                self.snapshot.selected_group = Some(next_id);
                Vec::new()
            }
            Message::DeleteGroup => {
                if let Some(sel) = self.snapshot.selected_group {
                    self.snapshot.groups_tree.retain(|n| n.id != sel);
                    self.snapshot.selected_group = self.snapshot.groups_tree.first().map(|n| n.id);
                }
                Vec::new()
            }
            Message::TechEpochChanged(change) => {
                if apply_property_change(&mut self.snapshot.tech_epoch_props, change) {
                    vec![Action::ScenarioEvent(EE_SCREENS_SE_DISPLAY_EPOCH)]
                } else {
                    Vec::new()
                }
            }
            Message::SelectTech(id) => {
                self.snapshot.selected_tech = Some(id);
                Vec::new()
            }
            Message::TechCategory(cat) => {
                self.tech_category = cat;
                Vec::new()
            }
            Message::TechFilter(q) => {
                self.tech_filter = q;
                Vec::new()
            }
            Message::ToggleSelectedTech => {
                if let Some(id) = self.snapshot.selected_tech {
                    if let Some(pos) = self.snapshot.disabled_techs.iter().position(|&d| d == id) {
                        self.snapshot.disabled_techs.remove(pos);
                    } else {
                        self.snapshot.disabled_techs.push(id);
                    }
                    self.sync_tech_subtitles();
                    vec![Action::ScenarioEvent(EE_SCREENS_SE_DISPLAY_EPOCH)]
                } else {
                    Vec::new()
                }
            }
            Message::EnableAllTechs => {
                self.snapshot.disabled_techs.clear();
                self.sync_tech_subtitles();
                vec![Action::ScenarioEvent(EE_SCREENS_SE_DISPLAY_EPOCH)]
            }
            Message::DisableAllTechs => {
                self.snapshot.disabled_techs = self.snapshot.tech_palette.iter().map(|t| t.id).collect();
                self.sync_tech_subtitles();
                vec![Action::ScenarioEvent(EE_SCREENS_SE_DISPLAY_EPOCH)]
            }
            Message::OpenCivBuilder => vec![Action::ScenarioEvent(EE_SCREENS_SE_OPEN_CIV_BUILDER)],
            Message::CloseDialog => vec![Action::TriggerControl(CTL_TAB_BASE + 2)], // Return to Terrain view
        }
    }

    fn sync_tech_subtitles(&mut self) {
        for item in &mut self.snapshot.tech_palette {
            let disabled = self.snapshot.disabled_techs.contains(&item.id);
            item.subtitle = Some(if disabled { "Disabled".into() } else { "Enabled".into() });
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

    /// Builds the iced element tree for the active Scenario Editor sub-dialog.
    pub fn view<R: UiRenderer + 'static>(&self, size: Size) -> Element<'_, Message, R> {
        let sx = size.width / theme::DESIGN.width;
        let sy = size.height / theme::DESIGN.height;
        let rect = theme::scale_frac_rect(RECT_DIALOG, size);
        let title_font = theme::sans(iced_core::font::Weight::Bold);
        let body_font = theme::sans(iced_core::font::Weight::Normal);

        // Top sub-dialog tab bar + Close button
        let mut tab_row = row![].spacing(4.0).align_y(alignment::Vertical::Center);
        for kind in SubscreenKind::ALL {
            let active = self.snapshot.active_subscreen == kind;
            tab_row = tab_row.push(flat_btn::<R>(
                self.flat_skin(active),
                kind.probe_key(),
                kind.label(),
                Message::SelectSubscreen(kind),
                Length::Fixed(96.0),
                Length::Fixed(28.0),
            ));
        }
        tab_row = tab_row.push(Space::new().width(Length::Fill)).push(flat_btn::<R>(
            self.flat_skin(false),
            "esub_btn_close",
            "Return to Map",
            Message::CloseDialog,
            Length::Fixed(116.0),
            Length::Fixed(28.0),
        ));

        let header = row![
            text(format!("Scenario Editor — {}", self.snapshot.active_subscreen.label()))
                .font(title_font)
                .size(16.0)
                .color(theme::BUTTON_FOCUS_COLOR),
            Space::new().width(Length::Fill),
        ]
        .align_y(alignment::Vertical::Center);

        let body: Element<'_, Message, R> = match self.snapshot.active_subscreen {
            SubscreenKind::Map => self.view_map(),
            SubscreenKind::Players => self.view_players(),
            SubscreenKind::Areas => self.view_areas(),
            SubscreenKind::Instructions => self.view_instructions(),
            SubscreenKind::Groups => self.view_groups(),
            SubscreenKind::Tech => self.view_tech(),
        };

        let footer = container(
            row![
                text(&self.snapshot.status_text).font(title_font).size(12.0).color(theme::BUTTON_FOCUS_COLOR),
                Space::new().width(Length::Fixed(16.0)),
                text(&self.snapshot.help_text).font(body_font).size(12.0).color(Color::from_rgb8(210, 215, 220)),
            ]
            .align_y(alignment::Vertical::Center),
        )
        .width(Length::Fill)
        .padding([4.0, 8.0])
        .style(|_| container::Style {
            background: Some(Background::Color(Color::from_rgba(0.04, 0.05, 0.07, 0.90))),
            border: Border { color: theme::CONTROL_BORDER_COLOR, width: 1.0, radius: 0.0.into() },
            ..container::Style::default()
        });

        let inner =
            container(column![header, tab_row, body, footer].spacing(8.0).width(Length::Fill).height(Length::Fill))
                .width(Length::Fill)
                .height(Length::Fill)
                .padding(12.0);

        let framed = Stack::new()
            .push(SkinnedPanel::new(self.assets.panel.clone(), 0.90, false, sx, sy))
            .push(inner)
            .width(Length::Fixed(rect.width))
            .height(Length::Fixed(rect.height));

        let backdrop = container(Space::new().width(Length::Fill).height(Length::Fill))
            .width(Length::Fill)
            .height(Length::Fill)
            .style(|_| container::Style {
                background: Some(Background::Color(Color::from_rgba(0.0, 0.0, 0.0, 0.52))),
                ..container::Style::default()
            });

        Stack::new()
            .push(backdrop)
            .push(place_rect(rect, framed))
            .width(Length::Fixed(size.width))
            .height(Length::Fixed(size.height))
            .into()
    }

    fn view_map<R: UiRenderer + 'static>(&self) -> Element<'_, Message, R> {
        let mut mode_row = row![].spacing(6.0);
        for mode in MapMode::ALL {
            let active = self.snapshot.map_mode == mode;
            mode_row = mode_row.push(flat_btn::<R>(
                self.flat_skin(active),
                mode.probe_key(),
                mode.label(),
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
            flat_btn::<R>(
                self.flat_skin(false),
                "esub_map_seed_btn",
                "Randomize Seed",
                Message::RandomizeSeed,
                Length::Fixed(130.0),
                Length::Fixed(30.0),
            ),
            Space::new().width(Length::Fill),
            flat_btn::<R>(
                self.flat_skin(true),
                "esub_map_create_btn",
                "Create Map",
                Message::CreateMap,
                Length::Fixed(150.0),
                Length::Fixed(30.0),
            ),
        ]
        .spacing(8.0);

        column![mode_row, props, actions].spacing(8.0).width(Length::Fill).height(Length::Fill).into()
    }

    fn view_players<R: UiRenderer + 'static>(&self) -> Element<'_, Message, R> {
        let left = PaletteList::new(
            self.editor_skin(),
            "esub_players_list",
            &self.snapshot.players,
            self.player_category.as_deref(),
            &self.player_filter,
            Some(self.snapshot.selected_player),
            Message::SelectPlayer,
            Message::PlayerCategory,
            Message::PlayerFilter,
        )
        .width(Length::FillPortion(2))
        .height(Length::Fill)
        .view::<R>();

        let mut page_tabs = row![].spacing(4.0);
        for page in PlayersPage::ALL {
            let active = self.snapshot.players_page == page;
            page_tabs = page_tabs.push(flat_btn::<R>(
                self.flat_skin(active),
                page.probe_key(),
                page.label(),
                Message::SelectPlayersPage(page),
                Length::Fixed(104.0),
                Length::Fixed(26.0),
            ));
        }

        let page_content: Element<'_, Message, R> = match self.snapshot.players_page {
            PlayersPage::General => PropertyGrid::new(
                self.editor_skin(),
                "esub_player_general_props",
                &self.snapshot.player_general_props,
                Message::PlayerPropertyChanged,
            )
            .view::<R>(),
            PlayersPage::Ai => PropertyGrid::new(
                self.editor_skin(),
                "esub_player_ai_props",
                &self.snapshot.player_ai_props,
                Message::PlayerPropertyChanged,
            )
            .view::<R>(),
            PlayersPage::GameOptions => PropertyGrid::new(
                self.editor_skin(),
                "esub_player_options_props",
                &self.snapshot.game_option_props,
                Message::PlayerPropertyChanged,
            )
            .view::<R>(),
            PlayersPage::Diplomacy => self.view_diplomacy_matrix(),
        };

        let right = column![page_tabs, page_content].spacing(8.0).width(Length::FillPortion(3)).height(Length::Fill);

        row![left, right].spacing(10.0).width(Length::Fill).height(Length::Fill).into()
    }

    fn view_diplomacy_matrix<R: UiRenderer + 'static>(&self) -> Element<'_, Message, R> {
        let font = theme::sans(iced_core::font::Weight::Normal);
        let mut grid = column![].spacing(6.0);
        let mut header = row![Space::new().width(Length::Fixed(72.0))].spacing(6.0);
        for col in 0..4 {
            header = header.push(
                container(text(format!("P{}", col + 1)).font(font).size(13.0).color(theme::BUTTON_FOCUS_COLOR))
                    .width(Length::Fixed(86.0))
                    .align_x(alignment::Horizontal::Center),
            );
        }
        grid = grid.push(header);

        for r in 0..4 {
            let mut line = row![container(text(format!("Player {}", r + 1)).font(font).size(13.0).color(Color::WHITE))
                .width(Length::Fixed(72.0))]
            .spacing(6.0)
            .align_y(alignment::Vertical::Center);
            for c in 0..4 {
                if r == c {
                    line = line.push(
                        container(text("Self").font(font).size(12.0).color(Color::from_rgb8(160, 170, 180)))
                            .width(Length::Fixed(86.0))
                            .height(Length::Fixed(26.0))
                            .align_x(alignment::Horizontal::Center)
                            .align_y(alignment::Vertical::Center),
                    );
                } else {
                    let stance = self.snapshot.diplomacy[r][c];
                    let color = match stance {
                        DiplomaticStance::Ally => Color::from_rgb8(90, 210, 120),
                        DiplomaticStance::Neutral => Color::from_rgb8(230, 200, 90),
                        DiplomaticStance::Enemy => Color::from_rgb8(235, 95, 95),
                    };
                    let btn = button(
                        text(stance.label())
                            .font(font)
                            .size(12.0)
                            .color(color)
                            .align_x(alignment::Horizontal::Center)
                            .align_y(alignment::Vertical::Center),
                    )
                    .width(Length::Fixed(86.0))
                    .height(Length::Fixed(26.0))
                    .on_press(Message::CycleDiplomacy(r, c));
                    line = line.push(btn);
                }
            }
            grid = grid.push(line);
        }

        container(scrollable(grid).height(Length::Fill))
            .width(Length::Fill)
            .height(Length::Fill)
            .padding(10.0)
            .style(|_| container::Style {
                background: Some(Background::Color(Color::from_rgba(0.05, 0.06, 0.08, 0.88))),
                border: Border { color: theme::CONTROL_BORDER_COLOR, width: 1.0, radius: 0.0.into() },
                ..container::Style::default()
            })
            .into()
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
                "New",
                Message::AreaListEvent(EE_SCREENS_SE_NEW_ENTRY),
                Length::Fill,
                Length::Fixed(26.0),
            ),
            flat_btn::<R>(
                self.flat_skin(false),
                "esub_area_dup",
                "Dup",
                Message::AreaListEvent(EE_SCREENS_SE_DUPLICATE_ENTRY),
                Length::Fill,
                Length::Fixed(26.0),
            ),
            flat_btn::<R>(
                self.flat_skin(false),
                "esub_area_del",
                "Del",
                Message::AreaListEvent(EE_SCREENS_SE_DELETE_ENTRY),
                Length::Fill,
                Length::Fixed(26.0),
            ),
            flat_btn::<R>(
                self.flat_skin(false),
                "esub_area_up",
                "Up",
                Message::AreaListEvent(EE_SCREENS_SE_INC_PRIORITY),
                Length::Fill,
                Length::Fixed(26.0),
            ),
            flat_btn::<R>(
                self.flat_skin(false),
                "esub_area_down",
                "Down",
                Message::AreaListEvent(EE_SCREENS_SE_DEC_PRIORITY),
                Length::Fill,
                Length::Fixed(26.0),
            ),
            flat_btn::<R>(
                self.flat_skin(false),
                "esub_area_sort",
                "Sort",
                Message::AreaListEvent(EE_SCREENS_SE_ALPHA_SORT),
                Length::Fill,
                Length::Fixed(26.0),
            ),
        ]
        .spacing(4.0);

        let left = column![tree, list_btns].spacing(6.0).width(Length::FillPortion(2)).height(Length::Fill);

        let mode_row = row![
            flat_btn::<R>(
                self.flat_skin(self.snapshot.area_mode == AreaMode::Rectangle),
                "esub_area_mode_rect",
                AreaMode::Rectangle.label(),
                Message::SelectAreaMode(AreaMode::Rectangle),
                Length::Fill,
                Length::Fixed(28.0),
            ),
            flat_btn::<R>(
                self.flat_skin(self.snapshot.area_mode == AreaMode::TownTile),
                "esub_area_mode_town",
                AreaMode::TownTile.label(),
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
            "Center Camera on Area",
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
                "Import Text",
                Message::ImportText,
                Length::Fixed(120.0),
                Length::Fixed(28.0),
            ),
            flat_btn::<R>(
                self.flat_skin(false),
                "esub_instr_export",
                "Export Text",
                Message::ExportText,
                Length::Fixed(120.0),
                Length::Fixed(28.0),
            ),
            flat_btn::<R>(
                self.flat_skin(false),
                "esub_instr_find",
                "Expand ///",
                Message::FindText,
                Length::Fixed(120.0),
                Length::Fixed(28.0),
            ),
            Space::new().width(Length::Fill),
        ]
        .spacing(8.0);

        column![media, texts, actions].spacing(8.0).width(Length::Fill).height(Length::Fill).into()
    }

    fn view_groups<R: UiRenderer + 'static>(&self) -> Element<'_, Message, R> {
        let tree = TreeView::new(
            self.editor_skin(),
            "esub_groups_tree",
            &self.snapshot.groups_tree,
            self.snapshot.selected_group,
            Message::GroupTreeSelect,
            Message::GroupTreeToggle,
        )
        .width(Length::Fill)
        .height(Length::Fill)
        .view::<R>();

        let group_btns = row![
            flat_btn::<R>(
                self.flat_skin(false),
                "esub_group_new",
                "New Group",
                Message::NewGroup,
                Length::Fill,
                Length::Fixed(28.0),
            ),
            flat_btn::<R>(
                self.flat_skin(false),
                "esub_group_del",
                "Delete Group",
                Message::DeleteGroup,
                Length::Fill,
                Length::Fixed(28.0),
            ),
        ]
        .spacing(6.0);

        let left = column![tree, group_btns].spacing(6.0).width(Length::FillPortion(2)).height(Length::Fill);

        let props = PropertyGrid::new(
            self.editor_skin(),
            "esub_group_props",
            &self.snapshot.group_props,
            Message::GroupPropertyChanged,
        )
        .width(Length::FillPortion(3))
        .height(Length::Fill)
        .view::<R>();

        row![left, right_wrap(props)].spacing(10.0).width(Length::Fill).height(Length::Fill).into()
    }

    fn view_tech<R: UiRenderer + 'static>(&self) -> Element<'_, Message, R> {
        let epochs = PropertyGrid::new(
            self.editor_skin(),
            "esub_tech_epochs",
            &self.snapshot.tech_epoch_props,
            Message::TechEpochChanged,
        )
        .height(Length::Fixed(104.0))
        .view::<R>();

        let palette = PaletteList::new(
            self.editor_skin(),
            "esub_tech_palette",
            &self.snapshot.tech_palette,
            self.tech_category.as_deref(),
            &self.tech_filter,
            self.snapshot.selected_tech,
            Message::SelectTech,
            Message::TechCategory,
            Message::TechFilter,
        )
        .height(Length::Fill)
        .view::<R>();

        let actions = row![
            flat_btn::<R>(
                self.flat_skin(false),
                "esub_tech_toggle",
                "Toggle Enabled",
                Message::ToggleSelectedTech,
                Length::Fixed(130.0),
                Length::Fixed(28.0),
            ),
            flat_btn::<R>(
                self.flat_skin(false),
                "esub_tech_enable_all",
                "Enable All",
                Message::EnableAllTechs,
                Length::Fixed(100.0),
                Length::Fixed(28.0),
            ),
            flat_btn::<R>(
                self.flat_skin(false),
                "esub_tech_disable_all",
                "Disable All",
                Message::DisableAllTechs,
                Length::Fixed(100.0),
                Length::Fixed(28.0),
            ),
            Space::new().width(Length::Fill),
            flat_btn::<R>(
                self.flat_skin(true),
                "esub_tech_civ_builder",
                "Civ Builder",
                Message::OpenCivBuilder,
                Length::Fixed(120.0),
                Length::Fixed(28.0),
            ),
        ]
        .spacing(8.0);

        column![epochs, palette, actions].spacing(8.0).width(Length::Fill).height(Length::Fill).into()
    }
}

fn flat_btn<'a, R: UiRenderer + 'a>(
    skin: FlatButtonSkin,
    key: &'static str,
    label: &'static str,
    msg: Message,
    width: Length,
    height: Length,
) -> Element<'a, Message, R> {
    container(FlatButton::new(skin, key, label).on_press(msg)).width(width).height(height).into()
}

fn right_wrap<'a, M: 'a, R: UiRenderer + 'a>(el: Element<'a, M, R>) -> Element<'a, M, R> {
    container(el).width(Length::FillPortion(3)).height(Length::Fill).into()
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
