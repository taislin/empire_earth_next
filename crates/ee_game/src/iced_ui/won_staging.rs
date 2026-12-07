//! The EE Multiplayer Game Staging Room & Scenario Transfer screen (Phase 2.4d,
//! `docs/progress/iced-migration-plan.md`) in iced:
//! - **8-Player Slot Matrix (+ 2 Observer Slots)**: Host-controlled slot kind (Open, Closed,
//!   Computer Easy/Standard/Hard, or Human player with name + ping badge), per-slot Civilization
//!   picker (Random + standard & custom civs), Team selector (`-` / `1..=8` / `?`), Color swatch
//!   picker enforcing unique colors (with conflict swap), Ready indicator/toggle, and Host Kick /
//!   Ban actions.
//! - **Full EE Multiplayer Game Settings Panel** (Host-editable, read-only for clients): Game Mode
//!   (Random Map / Scenario / Saved Game + Load Scenario / Load Save button), Map Type, Map Size,
//!   Starting & Ending Epochs (Prehistoric..Space), Resources, Population Limit, Game Speed,
//!   Victory Condition, Difficulty, and 6 rule checkboxes (Reveal Map, Lock Teams, Lock Speed,
//!   Allow Cheats, Record Game, Custom Civs Allowed).
//! - **Scenario / Map File Transfer Progress (`eexfer.rs` parity)**: Status banner + per-player
//!   progress bars (`0%..100%`, Complete / Transferring / Waiting / Failed) gating client Ready
//!   and host Launch until all transfers complete.
//! - **Staging Chat & Launch Controls**: Game-room chat log (system notices + player messages),
//!   chat input, Ready toggle (clients), Launch Game with `5..=1` countdown (host), and Leave Game.
//!
//! Pure-Rust state machine over [`WonStagingHost`] with zero `unsafe`, wired in `iced_ui/mod.rs`
//! behind `config.yaml` `ui_iced.won_staging` (default `false`).

use ee_iced::{
    ButtonSkin, Element, FlatButton, PanelSkin, ProbeWrap, SkinnedButton, SkinnedCombo, SkinnedPanel, SkinnedToggle,
    UiRenderer,
};
use iced_core::{alignment, Border, Color, Font, Length, Size};
use iced_widget::{column, container, image, row, scrollable, text, text_input, Space, Stack};

use super::theme::{self, ControlSkins, DESIGN};

/// Synthetic form ID for the iced WON/Multiplayer Staging Room screen.
pub const FORM_WON_STAGING: u32 = 0xEE00_24D0;

/// Number of playable slots in Empire Earth multiplayer (`EELobbyGame::mSlots[8]`).
pub const MAX_PLAYER_SLOTS: usize = 8;
/// Number of dedicated observer slots shown below the player matrix.
pub const MAX_OBSERVER_SLOTS: usize = 2;
/// Default launch countdown duration in seconds (`5..=1`).
pub const LAUNCH_COUNTDOWN_SECS: u8 = 5;

/// Game mode choices.
pub const GAME_MODE_OPTIONS: [&str; 3] = ["Random Map", "Scenario", "Saved Game"];

/// Map type choices.
pub const MAP_TYPE_OPTIONS: [&str; 7] =
    ["Continental", "Plains", "Islands", "Mediterranean", "Highlands", "Large Islands", "Tournament Islands"];

/// Map size choices (Tiny..Gigantic).
pub const MAP_SIZE_OPTIONS: [&str; 6] = ["Tiny", "Small", "Medium", "Large", "Huge", "Gigantic"];

/// All 15 Empire Earth epochs (Prehistoric..Space).
pub const EPOCH_OPTIONS: [&str; 15] = [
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

/// Starting resources choices.
pub const RESOURCE_OPTIONS: [&str; 4] = ["Low", "Standard", "High", "Tournament"];

/// Population limit choices.
pub const POP_LIMIT_OPTIONS: [&str; 6] = ["200", "400", "600", "800", "1000", "1200"];
/// Parsed population limit values matching [`POP_LIMIT_OPTIONS`].
pub const POP_LIMIT_VALUES: [u16; 6] = [200, 400, 600, 800, 1000, 1200];

/// Game speed choices (Very Slow..Very Fast).
pub const GAME_SPEED_OPTIONS: [&str; 5] = ["Very Slow", "Slow", "Normal", "Fast", "Very Fast"];

/// Victory condition choices.
pub const VICTORY_OPTIONS: [&str; 5] = ["Standard", "Conquest", "Wonder", "Regicide", "Tournament"];

/// AI difficulty choices.
pub const DIFFICULTY_OPTIONS: [&str; 3] = ["Easy", "Standard", "Hard"];

/// Standard civilization choices (Random + EE civs).
pub const STANDARD_CIV_OPTIONS: [&str; 12] = [
    "Random",
    "Ancient Greece",
    "Assyria",
    "Babylon",
    "Byzantine",
    "England",
    "Franks",
    "Germany",
    "Italy",
    "Novaya Russia",
    "Russia",
    "United States",
];

/// Extra custom civilization entries available when `custom_civs_allowed` is enabled.
pub const CUSTOM_CIV_OPTIONS: [&str; 2] = ["Custom: Roman Empire", "Custom: Ottoman Empire"];

/// Empire Earth's 8 multiplayer player colors.
pub const COLOR_OPTIONS: [(&str, Color); 8] = [
    ("Blue", Color::from_rgb(0.20, 0.45, 0.90)),
    ("Red", Color::from_rgb(0.85, 0.20, 0.20)),
    ("Yellow", Color::from_rgb(0.92, 0.80, 0.15)),
    ("Green", Color::from_rgb(0.20, 0.72, 0.28)),
    ("Orange", Color::from_rgb(0.92, 0.50, 0.12)),
    ("Cyan", Color::from_rgb(0.18, 0.78, 0.85)),
    ("Purple", Color::from_rgb(0.65, 0.28, 0.82)),
    ("Gray", Color::from_rgb(0.62, 0.65, 0.68)),
];

const SLOT_KIND_KEYS: [&str; MAX_PLAYER_SLOTS] = [
    "ws_slot_kind_0",
    "ws_slot_kind_1",
    "ws_slot_kind_2",
    "ws_slot_kind_3",
    "ws_slot_kind_4",
    "ws_slot_kind_5",
    "ws_slot_kind_6",
    "ws_slot_kind_7",
];

const SLOT_CIV_KEYS: [&str; MAX_PLAYER_SLOTS] = [
    "ws_slot_civ_0",
    "ws_slot_civ_1",
    "ws_slot_civ_2",
    "ws_slot_civ_3",
    "ws_slot_civ_4",
    "ws_slot_civ_5",
    "ws_slot_civ_6",
    "ws_slot_civ_7",
];

const SLOT_TEAM_KEYS: [&str; MAX_PLAYER_SLOTS] = [
    "ws_slot_team_0",
    "ws_slot_team_1",
    "ws_slot_team_2",
    "ws_slot_team_3",
    "ws_slot_team_4",
    "ws_slot_team_5",
    "ws_slot_team_6",
    "ws_slot_team_7",
];

const SLOT_COLOR_KEYS: [&str; MAX_PLAYER_SLOTS] = [
    "ws_slot_color_0",
    "ws_slot_color_1",
    "ws_slot_color_2",
    "ws_slot_color_3",
    "ws_slot_color_4",
    "ws_slot_color_5",
    "ws_slot_color_6",
    "ws_slot_color_7",
];

const SLOT_READY_KEYS: [&str; MAX_PLAYER_SLOTS] = [
    "ws_slot_ready_0",
    "ws_slot_ready_1",
    "ws_slot_ready_2",
    "ws_slot_ready_3",
    "ws_slot_ready_4",
    "ws_slot_ready_5",
    "ws_slot_ready_6",
    "ws_slot_ready_7",
];

const SLOT_KICK_KEYS: [&str; MAX_PLAYER_SLOTS] = [
    "ws_slot_kick_0",
    "ws_slot_kick_1",
    "ws_slot_kick_2",
    "ws_slot_kick_3",
    "ws_slot_kick_4",
    "ws_slot_kick_5",
    "ws_slot_kick_6",
    "ws_slot_kick_7",
];

const SLOT_BAN_KEYS: [&str; MAX_PLAYER_SLOTS] = [
    "ws_slot_ban_0",
    "ws_slot_ban_1",
    "ws_slot_ban_2",
    "ws_slot_ban_3",
    "ws_slot_ban_4",
    "ws_slot_ban_5",
    "ws_slot_ban_6",
    "ws_slot_ban_7",
];

const OBS_KIND_KEYS: [&str; MAX_OBSERVER_SLOTS] = ["ws_obs_kind_0", "ws_obs_kind_1"];
const OBS_KICK_KEYS: [&str; MAX_OBSERVER_SLOTS] = ["ws_obs_kick_0", "ws_obs_kick_1"];
const OBS_BAN_KEYS: [&str; MAX_OBSERVER_SLOTS] = ["ws_obs_ban_0", "ws_obs_ban_1"];

/// Palette constants matching Empire Earth's staging room visual language.
const TITLE_GOLD: Color = Color::from_rgb8(236, 201, 8);
const SUBHEADER_COLOR: Color = Color::from_rgb8(218, 202, 160);
const MUTED_TEXT: Color = Color::from_rgb8(170, 175, 182);
const SYSTEM_CHAT_COLOR: Color = Color::from_rgb8(240, 205, 90);
const STATUS_GOOD_COLOR: Color = Color::from_rgb8(110, 225, 130);
const STATUS_WARN_COLOR: Color = Color::from_rgb8(235, 180, 65);
const STATUS_BAD_COLOR: Color = Color::from_rgb8(230, 95, 95);
const PING_GOOD_COLOR: Color = Color::from_rgb8(115, 225, 130);
const PING_MED_COLOR: Color = Color::from_rgb8(240, 195, 75);
const PING_HIGH_COLOR: Color = Color::from_rgb8(235, 95, 95);
const ROW_ALT_BG: Color = Color::from_rgba(0.05, 0.07, 0.10, 0.55);
const HEADER_BG: Color = Color::from_rgba(0.08, 0.10, 0.14, 0.85);
const INPUT_BG: Color = Color::from_rgba(0.04, 0.05, 0.08, 0.88);
const READONLY_BG: Color = Color::from_rgba(0.05, 0.06, 0.09, 0.65);
const PROGRESS_TRACK_BG: Color = Color::from_rgba(0.08, 0.10, 0.14, 0.90);
const ROW_SELECTED_BG: Color = Color::from_rgba(0.14, 0.30, 0.56, 0.85);

/// Design rectangles at 1024 x 768.
const RECT_HEADER: [f32; 4] = [16.0, 10.0, 1008.0, 56.0];
const RECT_TRANSFER_BANNER: [f32; 4] = [16.0, 62.0, 668.0, 146.0];
const RECT_SLOTS_FULL: [f32; 4] = [16.0, 62.0, 668.0, 492.0];
const RECT_SLOTS_WITH_XFER: [f32; 4] = [16.0, 152.0, 668.0, 492.0];
const RECT_CHAT: [f32; 4] = [16.0, 498.0, 668.0, 700.0];
const RECT_SETTINGS: [f32; 4] = [676.0, 62.0, 1008.0, 700.0];
const RECT_BOTTOM_BAR: [f32; 4] = [16.0, 708.0, 1008.0, 756.0];

/// AI difficulty for computer-controlled player slots.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AiDifficulty {
    Easy,
    #[default]
    Standard,
    Hard,
}

impl AiDifficulty {
    pub const fn label(self) -> &'static str {
        match self {
            AiDifficulty::Easy => "CPU (Easy)",
            AiDifficulty::Standard => "CPU (Std)",
            AiDifficulty::Hard => "CPU (Hard)",
        }
    }
}

/// Kind of occupant in a player slot (`EELobbyPlayerSlot` option 0).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum SlotKind {
    #[default]
    Open,
    Closed,
    Computer(AiDifficulty),
    Human {
        player_id: u16,
        name: String,
        ping_ms: u16,
        is_host: bool,
        is_local: bool,
    },
}

impl SlotKind {
    pub fn is_human(&self) -> bool {
        matches!(self, SlotKind::Human { .. })
    }

    pub fn is_active_player(&self) -> bool {
        matches!(self, SlotKind::Human { .. } | SlotKind::Computer(_))
    }

    pub fn is_host(&self) -> bool {
        matches!(self, SlotKind::Human { is_host: true, .. })
    }

    pub fn is_local(&self) -> bool {
        matches!(self, SlotKind::Human { is_local: true, .. })
    }

    pub fn human_id(&self) -> Option<u16> {
        match self {
            SlotKind::Human { player_id, .. } => Some(*player_id),
            _ => None,
        }
    }

    pub fn display_label(&self) -> String {
        match self {
            SlotKind::Open => String::from("Open"),
            SlotKind::Closed => String::from("Closed"),
            SlotKind::Computer(diff) => diff.label().to_owned(),
            SlotKind::Human { name, is_host, .. } => {
                if *is_host {
                    format!("{name} (Host)")
                } else {
                    name.clone()
                }
            }
        }
    }

    /// Next non-human slot kind when host cycles an empty/AI slot.
    pub fn next_non_human(&self) -> SlotKind {
        match self {
            SlotKind::Open => SlotKind::Computer(AiDifficulty::Easy),
            SlotKind::Computer(AiDifficulty::Easy) => SlotKind::Computer(AiDifficulty::Standard),
            SlotKind::Computer(AiDifficulty::Standard) => SlotKind::Computer(AiDifficulty::Hard),
            SlotKind::Computer(AiDifficulty::Hard) => SlotKind::Closed,
            SlotKind::Closed => SlotKind::Open,
            SlotKind::Human { .. } => self.clone(),
        }
    }
}

/// Team assignment for a player slot (`-`, `1..=8`, or `?`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TeamChoice {
    #[default]
    None,
    Numbered(u8),
    Random,
}

impl TeamChoice {
    pub fn label(self) -> String {
        match self {
            TeamChoice::None => String::from("-"),
            TeamChoice::Numbered(n) => n.to_string(),
            TeamChoice::Random => String::from("?"),
        }
    }

    pub fn next(self) -> Self {
        match self {
            TeamChoice::None => TeamChoice::Numbered(1),
            TeamChoice::Numbered(n) if n < 8 => TeamChoice::Numbered(n + 1),
            TeamChoice::Numbered(_) => TeamChoice::Random,
            TeamChoice::Random => TeamChoice::None,
        }
    }
}

/// One row of the 8-player staging matrix.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlayerSlot {
    pub slot_index: u8,
    pub kind: SlotKind,
    pub civ: String,
    pub team: TeamChoice,
    pub color_idx: u8,
    pub ready: bool,
}

impl PlayerSlot {
    pub fn open(slot_index: u8) -> Self {
        PlayerSlot {
            slot_index,
            kind: SlotKind::Open,
            civ: String::from("Random"),
            team: TeamChoice::None,
            color_idx: slot_index % (COLOR_OPTIONS.len() as u8),
            ready: false,
        }
    }
}

/// Occupant of one observer slot.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum ObserverKind {
    #[default]
    Open,
    Closed,
    Human {
        player_id: u16,
        name: String,
        ping_ms: u16,
        is_local: bool,
        ready: bool,
    },
}

impl ObserverKind {
    pub fn display_label(&self) -> String {
        match self {
            ObserverKind::Open => String::from("Open Observer"),
            ObserverKind::Closed => String::from("Closed"),
            ObserverKind::Human { name, .. } => format!("{name} (Obs)"),
        }
    }

    pub fn next_non_human(&self) -> Self {
        match self {
            ObserverKind::Open => ObserverKind::Closed,
            ObserverKind::Closed => ObserverKind::Open,
            ObserverKind::Human { .. } => self.clone(),
        }
    }
}

/// One observer slot below the 8 player slots.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ObserverSlot {
    pub slot_index: u8,
    pub kind: ObserverKind,
}

impl ObserverSlot {
    pub fn open(slot_index: u8) -> Self {
        ObserverSlot { slot_index, kind: ObserverKind::Open }
    }
}

/// Multiplayer game mode.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum GameMode {
    #[default]
    RandomMap,
    Scenario,
    SavedGame,
}

impl GameMode {
    pub const fn index(self) -> usize {
        match self {
            GameMode::RandomMap => 0,
            GameMode::Scenario => 1,
            GameMode::SavedGame => 2,
        }
    }

    pub const fn from_index(idx: usize) -> Self {
        match idx {
            1 => GameMode::Scenario,
            2 => GameMode::SavedGame,
            _ => GameMode::RandomMap,
        }
    }

    pub const fn label(self) -> &'static str {
        GAME_MODE_OPTIONS[self.index()]
    }
}

/// Full Empire Earth multiplayer game settings (`EELobbyGame` 16 options).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GameSettings {
    pub game_name: String,
    pub game_mode: GameMode,
    pub selected_file: Option<String>,
    pub map_type_idx: usize,
    pub map_size_idx: usize,
    pub starting_epoch_idx: usize,
    pub ending_epoch_idx: usize,
    pub resources_idx: usize,
    pub pop_limit_idx: usize,
    pub game_speed_idx: usize,
    pub victory_idx: usize,
    pub difficulty_idx: usize,
    pub reveal_map: bool,
    pub lock_teams: bool,
    pub lock_speed: bool,
    pub allow_cheats: bool,
    pub record_game: bool,
    pub custom_civs_allowed: bool,
}

impl Default for GameSettings {
    fn default() -> Self {
        GameSettings {
            game_name: String::from("Empire Earth Multiplayer"),
            game_mode: GameMode::RandomMap,
            selected_file: None,
            map_type_idx: 0,       // Continental
            map_size_idx: 2,       // Medium
            starting_epoch_idx: 0, // Prehistoric Age
            ending_epoch_idx: 13,  // Nano Age
            resources_idx: 1,      // Standard
            pop_limit_idx: 2,      // 600
            game_speed_idx: 2,     // Normal
            victory_idx: 0,        // Standard
            difficulty_idx: 1,     // Standard
            reveal_map: false,
            lock_teams: false,
            lock_speed: false,
            allow_cheats: false,
            record_game: false,
            custom_civs_allowed: true,
        }
    }
}

impl GameSettings {
    pub fn map_type_label(&self) -> &'static str {
        MAP_TYPE_OPTIONS.get(self.map_type_idx).copied().unwrap_or(MAP_TYPE_OPTIONS[0])
    }

    pub fn map_size_label(&self) -> &'static str {
        MAP_SIZE_OPTIONS.get(self.map_size_idx).copied().unwrap_or(MAP_SIZE_OPTIONS[2])
    }

    pub fn starting_epoch_label(&self) -> &'static str {
        EPOCH_OPTIONS.get(self.starting_epoch_idx).copied().unwrap_or(EPOCH_OPTIONS[0])
    }

    pub fn ending_epoch_label(&self) -> &'static str {
        EPOCH_OPTIONS.get(self.ending_epoch_idx).copied().unwrap_or(EPOCH_OPTIONS[13])
    }

    pub fn resources_label(&self) -> &'static str {
        RESOURCE_OPTIONS.get(self.resources_idx).copied().unwrap_or(RESOURCE_OPTIONS[1])
    }

    pub fn pop_limit_value(&self) -> u16 {
        POP_LIMIT_VALUES.get(self.pop_limit_idx).copied().unwrap_or(600)
    }

    pub fn pop_limit_label(&self) -> &'static str {
        POP_LIMIT_OPTIONS.get(self.pop_limit_idx).copied().unwrap_or(POP_LIMIT_OPTIONS[2])
    }

    pub fn game_speed_label(&self) -> &'static str {
        GAME_SPEED_OPTIONS.get(self.game_speed_idx).copied().unwrap_or(GAME_SPEED_OPTIONS[2])
    }

    pub fn victory_label(&self) -> &'static str {
        VICTORY_OPTIONS.get(self.victory_idx).copied().unwrap_or(VICTORY_OPTIONS[0])
    }

    pub fn difficulty_label(&self) -> &'static str {
        DIFFICULTY_OPTIONS.get(self.difficulty_idx).copied().unwrap_or(DIFFICULTY_OPTIONS[1])
    }
}

/// Transfer state for one remote player (`eexfer.rs` parity).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum TransferStatus {
    #[default]
    Waiting,
    Transferring,
    Complete,
    Failed,
}

impl TransferStatus {
    pub const fn label(self) -> &'static str {
        match self {
            TransferStatus::Waiting => "Waiting",
            TransferStatus::Transferring => "Transferring",
            TransferStatus::Complete => "Complete",
            TransferStatus::Failed => "Failed",
        }
    }

    pub const fn color(self) -> Color {
        match self {
            TransferStatus::Waiting => MUTED_TEXT,
            TransferStatus::Transferring => STATUS_WARN_COLOR,
            TransferStatus::Complete => STATUS_GOOD_COLOR,
            TransferStatus::Failed => STATUS_BAD_COLOR,
        }
    }
}

/// Per-player file transfer progress record.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct PlayerTransfer {
    pub player_id: u16,
    pub player_name: String,
    pub percent: u8,
    pub status: TransferStatus,
}

/// Active scenario/map/save file transfer state (`EELobbyFileTransfer`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FileTransferState {
    pub file_name: String,
    pub file_size_bytes: u64,
    pub checksum: u32,
    pub players: Vec<PlayerTransfer>,
}

impl FileTransferState {
    pub fn all_complete(&self) -> bool {
        self.players.iter().all(|p| p.status == TransferStatus::Complete && p.percent >= 100)
    }

    pub fn completed_count(&self) -> usize {
        self.players.iter().filter(|p| p.status == TransferStatus::Complete && p.percent >= 100).count()
    }

    pub fn overall_percent(&self) -> u8 {
        if self.players.is_empty() {
            return 100;
        }
        let sum: u32 = self.players.iter().map(|p| u32::from(p.percent.min(100))).sum();
        (sum / (self.players.len() as u32)) as u8
    }

    pub fn player_complete(&self, player_id: u16) -> bool {
        self.players
            .iter()
            .find(|p| p.player_id == player_id)
            .is_none_or(|p| p.status == TransferStatus::Complete && p.percent >= 100)
    }
}

/// One entry in the staging room chat log.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ChatEntry {
    pub sender: String,
    pub text: String,
    pub is_system: bool,
}

/// Why the Host's Launch button is currently blocked, if at all.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LaunchBlockReason {
    NotHost,
    NotEnoughPlayers,
    PlayersNotReady,
    TransfersIncomplete,
    AllSameTeam,
}

impl LaunchBlockReason {
    pub const fn message(self) -> &'static str {
        match self {
            LaunchBlockReason::NotHost => "Only the host can launch.",
            LaunchBlockReason::NotEnoughPlayers => "Need at least 2 players.",
            LaunchBlockReason::PlayersNotReady => "Waiting for players to ready.",
            LaunchBlockReason::TransfersIncomplete => "Waiting for file transfers.",
            LaunchBlockReason::AllSameTeam => "All players on the same team.",
        }
    }
}

/// Host abstraction for reading staging room state without live sockets or `ee_won_gui`.
pub trait WonStagingHost {
    fn local_player_id(&mut self) -> u16;
    fn local_player_name(&mut self) -> String;
    fn is_host(&mut self) -> bool;
    fn slots(&mut self) -> Vec<PlayerSlot>;
    fn observers(&mut self) -> Vec<ObserverSlot>;
    fn settings(&mut self) -> GameSettings;
    fn file_transfer(&mut self) -> Option<FileTransferState>;
    fn chat_log(&mut self) -> Vec<ChatEntry>;
    fn status_banner(&mut self) -> String;
}

/// Immutable snapshot of the staging room read on the UI thread.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Snapshot {
    pub local_player_id: u16,
    pub local_player_name: String,
    pub is_host: bool,
    pub slots: Vec<PlayerSlot>,
    pub observers: Vec<ObserverSlot>,
    pub settings: GameSettings,
    pub file_transfer: Option<FileTransferState>,
    pub chat: Vec<ChatEntry>,
    pub status_banner: String,
    pub countdown_secs: Option<u8>,
}

impl Default for Snapshot {
    fn default() -> Self {
        Snapshot {
            local_player_id: 1,
            local_player_name: String::from("Player"),
            is_host: true,
            slots: (0..MAX_PLAYER_SLOTS as u8).map(PlayerSlot::open).collect(),
            observers: (0..MAX_OBSERVER_SLOTS as u8).map(ObserverSlot::open).collect(),
            settings: GameSettings::default(),
            file_transfer: None,
            chat: Vec::new(),
            status_banner: String::from("Staging Room"),
            countdown_secs: None,
        }
    }
}

impl Snapshot {
    /// Builds a [`Snapshot`] by querying `host`.
    pub fn read(host: &mut impl WonStagingHost) -> Snapshot {
        let mut slots = host.slots();
        while slots.len() < MAX_PLAYER_SLOTS {
            slots.push(PlayerSlot::open(slots.len() as u8));
        }
        slots.truncate(MAX_PLAYER_SLOTS);

        let mut observers = host.observers();
        while observers.len() < MAX_OBSERVER_SLOTS {
            observers.push(ObserverSlot::open(observers.len() as u8));
        }
        observers.truncate(MAX_OBSERVER_SLOTS);

        Snapshot {
            local_player_id: host.local_player_id(),
            local_player_name: host.local_player_name(),
            is_host: host.is_host(),
            slots,
            observers,
            settings: host.settings(),
            file_transfer: host.file_transfer(),
            chat: host.chat_log(),
            status_banner: host.status_banner(),
            countdown_secs: None,
        }
    }

    /// Available civilization choices given `custom_civs_allowed`.
    pub fn available_civs(&self) -> Vec<&'static str> {
        let mut list = STANDARD_CIV_OPTIONS.to_vec();
        if self.settings.custom_civs_allowed {
            list.extend_from_slice(&CUSTOM_CIV_OPTIONS);
        }
        list
    }

    /// Whether the local player is currently marked ready.
    pub fn local_is_ready(&self) -> bool {
        if self.is_host {
            return true;
        }
        for s in &self.slots {
            if s.kind.is_local() {
                return s.ready;
            }
        }
        for o in &self.observers {
            if let ObserverKind::Human { is_local: true, ready, .. } = o.kind {
                return ready;
            }
        }
        false
    }

    /// Whether the local client is allowed to toggle Ready (`EELobbyGame::CanReadyHook`).
    pub fn local_can_ready(&self) -> bool {
        if self.is_host {
            return false;
        }
        self.file_transfer.as_ref().is_none_or(|ft| ft.player_complete(self.local_player_id))
    }

    /// Counts `(ready_humans, total_humans)` across player and observer slots.
    pub fn human_ready_counts(&self) -> (usize, usize) {
        let mut ready = 0usize;
        let mut total = 0usize;
        for s in &self.slots {
            if let SlotKind::Human { is_host, .. } = s.kind {
                total += 1;
                if is_host || s.ready {
                    ready += 1;
                }
            }
        }
        for o in &self.observers {
            if let ObserverKind::Human { ready: r, .. } = o.kind {
                total += 1;
                if r {
                    ready += 1;
                }
            }
        }
        (ready, total)
    }

    /// Number of active playing slots (human players + computer AI).
    pub fn active_player_count(&self) -> usize {
        self.slots.iter().filter(|s| s.kind.is_active_player()).count()
    }

    /// Whether all file transfers (if any) have completed.
    pub fn all_transfers_complete(&self) -> bool {
        self.file_transfer.as_ref().is_none_or(FileTransferState::all_complete)
    }

    /// Whether every active player is on the same numbered team (`TryStartGameHook` check).
    pub fn all_on_same_numbered_team(&self) -> bool {
        let mut first: Option<u8> = None;
        let mut count = 0usize;
        for s in &self.slots {
            if s.kind.is_active_player() {
                count += 1;
                match s.team {
                    TeamChoice::Numbered(t) => match first {
                        None => first = Some(t),
                        Some(prev) if prev != t => return false,
                        Some(_) => {}
                    },
                    TeamChoice::None | TeamChoice::Random => return false,
                }
            }
        }
        count >= 2 && first.is_some()
    }

    /// Checks whether the host can launch the game, returning `Err(reason)` if blocked.
    pub fn launch_readiness(&self) -> Result<(), LaunchBlockReason> {
        if !self.is_host {
            return Err(LaunchBlockReason::NotHost);
        }
        if self.active_player_count() < 2 {
            return Err(LaunchBlockReason::NotEnoughPlayers);
        }
        if !self.all_transfers_complete() {
            return Err(LaunchBlockReason::TransfersIncomplete);
        }
        let (ready, total) = self.human_ready_counts();
        if total == 0 || ready < total {
            return Err(LaunchBlockReason::PlayersNotReady);
        }
        if self.all_on_same_numbered_team() {
            return Err(LaunchBlockReason::AllSameTeam);
        }
        Ok(())
    }

    /// Returns `true` if all launch preconditions are satisfied.
    pub fn can_launch(&self) -> bool {
        self.launch_readiness().is_ok()
    }
}

/// Messages produced by staging room widgets and timers.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Message {
    // Player & observer slot controls
    CycleSlotKind(usize),
    SetSlotKind(usize, SlotKind),
    CycleSlotCiv(usize),
    SetSlotCiv(usize, String),
    CycleSlotTeam(usize),
    SetSlotTeam(usize, TeamChoice),
    CycleSlotColor(usize),
    SetSlotColor(usize, u8),
    KickPlayer(u16),
    BanPlayer(u16),
    CycleObserverKind(usize),
    // Game settings (Host-only)
    GameModeSelected(usize),
    RequestLoadFile,
    MapTypeSelected(usize),
    MapSizeSelected(usize),
    StartEpochSelected(usize),
    EndEpochSelected(usize),
    ResourcesSelected(usize),
    PopLimitSelected(usize),
    GameSpeedSelected(usize),
    VictorySelected(usize),
    DifficultySelected(usize),
    ToggleRevealMap,
    ToggleLockTeams,
    ToggleLockSpeed,
    ToggleAllowCheats,
    ToggleRecordGame,
    ToggleCustomCivs,
    // File transfer progress update
    UpdateTransferProgress { player_id: u16, percent: u8, status: TransferStatus },
    // Chat
    ChatInputChanged(String),
    SendChat,
    // Ready, countdown & launch
    ToggleReady,
    LaunchGame,
    CancelCountdown,
    TickCountdown,
    LeaveGame,
}

/// Actions dispatched from the graphics thread back to the UI thread / `ee_won_lobby`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    SetSlotKind { slot: usize, kind: SlotKind },
    SetSlotCiv { slot: usize, civ: String },
    SetSlotTeam { slot: usize, team: TeamChoice },
    SetSlotColor { slot: usize, color_idx: u8 },
    KickPlayer { player_id: u16, ban: bool },
    SetObserverKind { slot: usize, kind: ObserverKind },
    SetGameMode(GameMode),
    BrowseGameFile(GameMode),
    SetMapType(usize),
    SetMapSize(usize),
    SetEpochRange { start: usize, end: usize },
    SetResources(usize),
    SetPopLimit(u16),
    SetGameSpeed(usize),
    SetVictory(usize),
    SetDifficulty(usize),
    SetFlag { name: &'static str, value: bool },
    SendChat(String),
    SetReady(bool),
    StartCountdown(u8),
    CancelCountdown,
    LaunchGame,
    LeaveGame,
}

/// Graphics assets for the Multiplayer Staging Room screen.
#[derive(Clone)]
pub struct Assets {
    background: iced_core::image::Handle,
    panel: PanelSkin,
    gold_panel: PanelSkin,
    button: ButtonSkin,
    controls: ControlSkins,
}

impl Assets {
    #[cfg(test)]
    pub(crate) fn synthetic() -> Assets {
        Assets {
            background: theme::synthetic_background(64),
            panel: theme::synthetic_panel_skin(),
            gold_panel: theme::synthetic_gold_panel_skin(),
            button: theme::synthetic_gold_button_skin(),
            controls: theme::synthetic_control_skins(),
        }
    }

    pub fn load() -> Result<Assets, String> {
        let background = theme::tiled_background("bkg_caesar_battle", 4, 3)?;
        let panel = theme::load_panel_skin()?;
        let gold_panel = theme::load_gold_panel_skin()?;
        let button = theme::load_gold_button_skin()?;
        let controls = theme::load_control_skins()?;
        Ok(Assets { background, panel, gold_panel, button, controls })
    }
}

/// Interactive state of the Multiplayer Staging Room screen on the graphics thread.
pub struct WonStagingScreen {
    assets: Assets,
    snapshot: Snapshot,
    chat_input: String,
}

impl WonStagingScreen {
    pub fn new(assets: Assets, snapshot: Snapshot) -> Self {
        WonStagingScreen { assets, snapshot, chat_input: String::new() }
    }

    /// Replaces the snapshot on (re)open.
    pub fn set_snapshot(&mut self, snapshot: Snapshot) {
        self.snapshot = snapshot;
        self.chat_input.clear();
    }

    /// Live refresh from the UI thread: preserves local chat draft and active countdown if still valid.
    pub fn refresh_snapshot(&mut self, mut snapshot: Snapshot) {
        if let Some(secs) = self.snapshot.countdown_secs {
            if snapshot.can_launch() {
                snapshot.countdown_secs = Some(secs);
            }
        }
        self.snapshot = snapshot;
    }

    pub fn snapshot(&self) -> &Snapshot {
        &self.snapshot
    }

    pub fn chat_input(&self) -> &str {
        &self.chat_input
    }

    fn push_system_chat(&mut self, msg: impl Into<String>) {
        self.snapshot.chat.push(ChatEntry { sender: String::new(), text: msg.into(), is_system: true });
    }

    fn cancel_countdown_if_active(&mut self, actions: &mut Vec<Action>) {
        if self.snapshot.countdown_secs.take().is_some() {
            self.push_system_chat("Launch countdown cancelled.");
            actions.push(Action::CancelCountdown);
        }
    }

    fn can_edit_slot(&self, slot_idx: usize) -> bool {
        let Some(slot) = self.snapshot.slots.get(slot_idx) else { return false };
        if self.snapshot.is_host {
            slot.kind.is_active_player()
        } else {
            slot.kind.is_local()
        }
    }

    /// Assigns `target_color` to `slot_idx`, swapping with any other active slot holding that color
    /// so all active slots maintain distinct colors.
    fn assign_unique_color(&mut self, slot_idx: usize, target_color: u8) -> Vec<Action> {
        let color = target_color % (COLOR_OPTIONS.len() as u8);
        let old_color = self.snapshot.slots[slot_idx].color_idx;
        if old_color == color {
            return Vec::new();
        }
        let conflict = self
            .snapshot
            .slots
            .iter()
            .enumerate()
            .find(|(i, s)| *i != slot_idx && s.kind.is_active_player() && s.color_idx == color)
            .map(|(i, _)| i);

        self.snapshot.slots[slot_idx].color_idx = color;
        let mut actions = vec![Action::SetSlotColor { slot: slot_idx, color_idx: color }];
        if let Some(other) = conflict {
            self.snapshot.slots[other].color_idx = old_color;
            actions.push(Action::SetSlotColor { slot: other, color_idx: old_color });
        }
        actions
    }

    /// Picks the next color for `slot_idx`, preferring an unused color and swapping if all are taken.
    fn next_unique_color(&self, slot_idx: usize) -> u8 {
        let n = COLOR_OPTIONS.len() as u8;
        let current = self.snapshot.slots[slot_idx].color_idx % n;
        for step in 1..=n {
            let candidate = (current + step) % n;
            let taken = self
                .snapshot
                .slots
                .iter()
                .enumerate()
                .any(|(i, s)| i != slot_idx && s.kind.is_active_player() && s.color_idx == candidate);
            if !taken {
                return candidate;
            }
        }
        (current + 1) % n
    }

    /// Ensures a newly activated AI slot has a distinct color from existing active slots.
    fn ensure_distinct_color_for(&mut self, slot_idx: usize) {
        let color = self.snapshot.slots[slot_idx].color_idx;
        let taken = self
            .snapshot
            .slots
            .iter()
            .enumerate()
            .any(|(i, s)| i != slot_idx && s.kind.is_active_player() && s.color_idx == color);
        if taken {
            self.snapshot.slots[slot_idx].color_idx = self.next_unique_color(slot_idx);
        }
    }

    /// Processes a widget [`Message`], mutating local UI state and returning any [`Action`]s.
    pub fn update(&mut self, msg: Message) -> Vec<Action> {
        match msg {
            Message::CycleSlotKind(idx) => {
                if !self.snapshot.is_host {
                    return Vec::new();
                }
                let Some(slot) = self.snapshot.slots.get(idx) else { return Vec::new() };
                if slot.kind.is_human() {
                    return Vec::new();
                }
                let next = slot.kind.next_non_human();
                self.update(Message::SetSlotKind(idx, next))
            }
            Message::SetSlotKind(idx, kind) => {
                if !self.snapshot.is_host {
                    return Vec::new();
                }
                let Some(slot) = self.snapshot.slots.get(idx) else { return Vec::new() };
                if slot.kind.is_host() || slot.kind == kind {
                    return Vec::new();
                }
                let mut actions = Vec::new();
                self.cancel_countdown_if_active(&mut actions);
                let activating = matches!(kind, SlotKind::Computer(_));
                self.snapshot.slots[idx].kind = kind.clone();
                if activating {
                    self.ensure_distinct_color_for(idx);
                }
                if !kind.is_human() {
                    self.snapshot.slots[idx].ready = false;
                }
                actions.push(Action::SetSlotKind { slot: idx, kind });
                actions
            }
            Message::CycleSlotCiv(idx) => {
                if !self.can_edit_slot(idx) {
                    return Vec::new();
                }
                let civs = self.snapshot.available_civs();
                let cur = civs.iter().position(|&c| c == self.snapshot.slots[idx].civ).unwrap_or(0);
                let next = civs[(cur + 1) % civs.len()].to_owned();
                self.update(Message::SetSlotCiv(idx, next))
            }
            Message::SetSlotCiv(idx, civ) => {
                if !self.can_edit_slot(idx) {
                    return Vec::new();
                }
                let civs = self.snapshot.available_civs();
                if !civs.iter().any(|&c| c == civ) {
                    return Vec::new();
                }
                self.snapshot.slots[idx].civ = civ.clone();
                vec![Action::SetSlotCiv { slot: idx, civ }]
            }
            Message::CycleSlotTeam(idx) => {
                if !self.can_edit_slot(idx) {
                    return Vec::new();
                }
                if self.snapshot.settings.lock_teams && !self.snapshot.is_host {
                    return Vec::new();
                }
                let next = self.snapshot.slots[idx].team.next();
                self.update(Message::SetSlotTeam(idx, next))
            }
            Message::SetSlotTeam(idx, team) => {
                if !self.can_edit_slot(idx) {
                    return Vec::new();
                }
                if self.snapshot.settings.lock_teams && !self.snapshot.is_host {
                    return Vec::new();
                }
                let mut actions = Vec::new();
                self.cancel_countdown_if_active(&mut actions);
                self.snapshot.slots[idx].team = team;
                actions.push(Action::SetSlotTeam { slot: idx, team });
                actions
            }
            Message::CycleSlotColor(idx) => {
                if !self.can_edit_slot(idx) {
                    return Vec::new();
                }
                let next = self.next_unique_color(idx);
                self.assign_unique_color(idx, next)
            }
            Message::SetSlotColor(idx, color_idx) => {
                if !self.can_edit_slot(idx) {
                    return Vec::new();
                }
                self.assign_unique_color(idx, color_idx)
            }
            Message::KickPlayer(player_id) => self.remove_human_player(player_id, false),
            Message::BanPlayer(player_id) => self.remove_human_player(player_id, true),
            Message::CycleObserverKind(idx) => {
                if !self.snapshot.is_host {
                    return Vec::new();
                }
                let Some(obs) = self.snapshot.observers.get_mut(idx) else { return Vec::new() };
                if matches!(obs.kind, ObserverKind::Human { .. }) {
                    return Vec::new();
                }
                let next = obs.kind.next_non_human();
                obs.kind = next.clone();
                vec![Action::SetObserverKind { slot: idx, kind: next }]
            }
            Message::GameModeSelected(idx) => {
                if !self.snapshot.is_host || idx >= GAME_MODE_OPTIONS.len() {
                    return Vec::new();
                }
                let mode = GameMode::from_index(idx);
                if self.snapshot.settings.game_mode == mode {
                    return Vec::new();
                }
                let mut actions = Vec::new();
                self.cancel_countdown_if_active(&mut actions);
                self.snapshot.settings.game_mode = mode;
                if mode == GameMode::RandomMap {
                    self.snapshot.settings.selected_file = None;
                    self.snapshot.file_transfer = None;
                }
                self.push_system_chat(format!("Host changed Game Mode to {}.", mode.label()));
                actions.push(Action::SetGameMode(mode));
                actions
            }
            Message::RequestLoadFile => {
                if !self.snapshot.is_host || self.snapshot.settings.game_mode == GameMode::RandomMap {
                    return Vec::new();
                }
                vec![Action::BrowseGameFile(self.snapshot.settings.game_mode)]
            }
            Message::MapTypeSelected(idx) => {
                if !self.snapshot.is_host || idx >= MAP_TYPE_OPTIONS.len() {
                    return Vec::new();
                }
                let mut actions = Vec::new();
                self.cancel_countdown_if_active(&mut actions);
                self.snapshot.settings.map_type_idx = idx;
                self.push_system_chat(format!("Host changed Map Type to {}.", MAP_TYPE_OPTIONS[idx]));
                actions.push(Action::SetMapType(idx));
                actions
            }
            Message::MapSizeSelected(idx) => {
                if !self.snapshot.is_host || idx >= MAP_SIZE_OPTIONS.len() {
                    return Vec::new();
                }
                let mut actions = Vec::new();
                self.cancel_countdown_if_active(&mut actions);
                self.snapshot.settings.map_size_idx = idx;
                self.push_system_chat(format!("Host changed Map Size to {}.", MAP_SIZE_OPTIONS[idx]));
                actions.push(Action::SetMapSize(idx));
                actions
            }
            Message::StartEpochSelected(idx) => {
                if !self.snapshot.is_host || idx >= EPOCH_OPTIONS.len() {
                    return Vec::new();
                }
                let mut actions = Vec::new();
                self.cancel_countdown_if_active(&mut actions);
                self.snapshot.settings.starting_epoch_idx = idx;
                if self.snapshot.settings.ending_epoch_idx < idx {
                    self.snapshot.settings.ending_epoch_idx = idx;
                }
                let end = self.snapshot.settings.ending_epoch_idx;
                self.push_system_chat(format!("Host changed Starting Epoch to {}.", EPOCH_OPTIONS[idx]));
                actions.push(Action::SetEpochRange { start: idx, end });
                actions
            }
            Message::EndEpochSelected(idx) => {
                if !self.snapshot.is_host || idx >= EPOCH_OPTIONS.len() {
                    return Vec::new();
                }
                let mut actions = Vec::new();
                self.cancel_countdown_if_active(&mut actions);
                self.snapshot.settings.ending_epoch_idx = idx;
                if self.snapshot.settings.starting_epoch_idx > idx {
                    self.snapshot.settings.starting_epoch_idx = idx;
                }
                let start = self.snapshot.settings.starting_epoch_idx;
                self.push_system_chat(format!("Host changed Ending Epoch to {}.", EPOCH_OPTIONS[idx]));
                actions.push(Action::SetEpochRange { start, end: idx });
                actions
            }
            Message::ResourcesSelected(idx) => {
                if !self.snapshot.is_host || idx >= RESOURCE_OPTIONS.len() {
                    return Vec::new();
                }
                let mut actions = Vec::new();
                self.cancel_countdown_if_active(&mut actions);
                self.snapshot.settings.resources_idx = idx;
                self.push_system_chat(format!("Host changed Resources to {}.", RESOURCE_OPTIONS[idx]));
                actions.push(Action::SetResources(idx));
                actions
            }
            Message::PopLimitSelected(idx) => {
                if !self.snapshot.is_host || idx >= POP_LIMIT_OPTIONS.len() {
                    return Vec::new();
                }
                let mut actions = Vec::new();
                self.cancel_countdown_if_active(&mut actions);
                self.snapshot.settings.pop_limit_idx = idx;
                let val = POP_LIMIT_VALUES[idx];
                self.push_system_chat(format!("Host changed Population Limit to {val}."));
                actions.push(Action::SetPopLimit(val));
                actions
            }
            Message::GameSpeedSelected(idx) => {
                if !self.snapshot.is_host || idx >= GAME_SPEED_OPTIONS.len() {
                    return Vec::new();
                }
                let mut actions = Vec::new();
                self.cancel_countdown_if_active(&mut actions);
                self.snapshot.settings.game_speed_idx = idx;
                self.push_system_chat(format!("Host changed Game Speed to {}.", GAME_SPEED_OPTIONS[idx]));
                actions.push(Action::SetGameSpeed(idx));
                actions
            }
            Message::VictorySelected(idx) => {
                if !self.snapshot.is_host || idx >= VICTORY_OPTIONS.len() {
                    return Vec::new();
                }
                let mut actions = Vec::new();
                self.cancel_countdown_if_active(&mut actions);
                self.snapshot.settings.victory_idx = idx;
                self.push_system_chat(format!("Host changed Victory Condition to {}.", VICTORY_OPTIONS[idx]));
                actions.push(Action::SetVictory(idx));
                actions
            }
            Message::DifficultySelected(idx) => {
                if !self.snapshot.is_host || idx >= DIFFICULTY_OPTIONS.len() {
                    return Vec::new();
                }
                let mut actions = Vec::new();
                self.cancel_countdown_if_active(&mut actions);
                self.snapshot.settings.difficulty_idx = idx;
                self.push_system_chat(format!("Host changed Difficulty to {}.", DIFFICULTY_OPTIONS[idx]));
                actions.push(Action::SetDifficulty(idx));
                actions
            }
            Message::ToggleRevealMap => self.toggle_flag("reveal_map", "Reveal Map", |s| &mut s.reveal_map),
            Message::ToggleLockTeams => self.toggle_flag("lock_teams", "Lock Teams", |s| &mut s.lock_teams),
            Message::ToggleLockSpeed => self.toggle_flag("lock_speed", "Lock Speed", |s| &mut s.lock_speed),
            Message::ToggleAllowCheats => self.toggle_flag("allow_cheats", "Allow Cheats", |s| &mut s.allow_cheats),
            Message::ToggleRecordGame => self.toggle_flag("record_game", "Record Game", |s| &mut s.record_game),
            Message::ToggleCustomCivs => {
                let actions = self.toggle_flag("custom_civs_allowed", "Custom Civs", |s| &mut s.custom_civs_allowed);
                if !self.snapshot.settings.custom_civs_allowed {
                    for slot in &mut self.snapshot.slots {
                        if CUSTOM_CIV_OPTIONS.iter().any(|&c| c == slot.civ) {
                            slot.civ = String::from("Random");
                        }
                    }
                }
                actions
            }
            Message::UpdateTransferProgress { player_id, percent, status } => {
                if let Some(ft) = self.snapshot.file_transfer.as_mut() {
                    if let Some(p) = ft.players.iter_mut().find(|p| p.player_id == player_id) {
                        p.percent = percent.min(100);
                        p.status = status;
                    }
                }
                Vec::new()
            }
            Message::ChatInputChanged(text) => {
                self.chat_input = text;
                Vec::new()
            }
            Message::SendChat => {
                let trimmed = self.chat_input.trim().to_owned();
                if trimmed.is_empty() {
                    return Vec::new();
                }
                self.chat_input.clear();
                let sender = if self.snapshot.local_player_name.is_empty() {
                    String::from("Player")
                } else {
                    self.snapshot.local_player_name.clone()
                };
                self.snapshot.chat.push(ChatEntry { sender, text: trimmed.clone(), is_system: false });
                vec![Action::SendChat(trimmed)]
            }
            Message::ToggleReady => {
                if !self.snapshot.local_can_ready() {
                    return Vec::new();
                }
                let next = !self.snapshot.local_is_ready();
                let mut changed = false;
                for slot in &mut self.snapshot.slots {
                    if slot.kind.is_local() {
                        slot.ready = next;
                        changed = true;
                        break;
                    }
                }
                if !changed {
                    for obs in &mut self.snapshot.observers {
                        if let ObserverKind::Human { is_local: true, ready, .. } = &mut obs.kind {
                            *ready = next;
                            changed = true;
                            break;
                        }
                    }
                }
                if !changed {
                    return Vec::new();
                }
                vec![Action::SetReady(next)]
            }
            Message::LaunchGame => {
                if !self.snapshot.can_launch() || self.snapshot.countdown_secs.is_some() {
                    return Vec::new();
                }
                self.snapshot.countdown_secs = Some(LAUNCH_COUNTDOWN_SECS);
                self.push_system_chat(format!("Launching game in {LAUNCH_COUNTDOWN_SECS}..."));
                vec![Action::StartCountdown(LAUNCH_COUNTDOWN_SECS)]
            }
            Message::CancelCountdown => {
                if !self.snapshot.is_host {
                    return Vec::new();
                }
                let mut actions = Vec::new();
                self.cancel_countdown_if_active(&mut actions);
                actions
            }
            Message::TickCountdown => {
                let Some(secs) = self.snapshot.countdown_secs else { return Vec::new() };
                if !self.snapshot.can_launch() {
                    let mut actions = Vec::new();
                    self.cancel_countdown_if_active(&mut actions);
                    return actions;
                }
                if secs <= 1 {
                    self.snapshot.countdown_secs = None;
                    self.push_system_chat("Game launching!");
                    vec![Action::LaunchGame]
                } else {
                    let next = secs - 1;
                    self.snapshot.countdown_secs = Some(next);
                    self.push_system_chat(format!("Launching game in {next}..."));
                    Vec::new()
                }
            }
            Message::LeaveGame => {
                self.snapshot.countdown_secs = None;
                vec![Action::LeaveGame]
            }
        }
    }

    fn toggle_flag(
        &mut self,
        name: &'static str,
        display: &'static str,
        field: impl FnOnce(&mut GameSettings) -> &mut bool,
    ) -> Vec<Action> {
        if !self.snapshot.is_host {
            return Vec::new();
        }
        let mut actions = Vec::new();
        self.cancel_countdown_if_active(&mut actions);
        let flag = field(&mut self.snapshot.settings);
        *flag = !*flag;
        let value = *flag;
        self.push_system_chat(format!("Host turned {display} {}.", if value { "ON" } else { "OFF" }));
        actions.push(Action::SetFlag { name, value });
        actions
    }

    fn remove_human_player(&mut self, player_id: u16, ban: bool) -> Vec<Action> {
        if !self.snapshot.is_host {
            return Vec::new();
        }
        let verb = if ban { "banned" } else { "kicked" };
        for slot in &mut self.snapshot.slots {
            if let SlotKind::Human { player_id: pid, name, is_host, .. } = &slot.kind {
                if *pid == player_id && !*is_host {
                    let removed_name = name.clone();
                    slot.kind = SlotKind::Open;
                    slot.ready = false;
                    let mut actions = Vec::new();
                    self.cancel_countdown_if_active(&mut actions);
                    if let Some(ft) = self.snapshot.file_transfer.as_mut() {
                        ft.players.retain(|p| p.player_id != player_id);
                    }
                    self.push_system_chat(format!("{removed_name} was {verb} from the game."));
                    actions.push(Action::KickPlayer { player_id, ban });
                    return actions;
                }
            }
        }
        for obs in &mut self.snapshot.observers {
            if let ObserverKind::Human { player_id: pid, name, .. } = &obs.kind {
                if *pid == player_id {
                    let removed_name = name.clone();
                    obs.kind = ObserverKind::Open;
                    let mut actions = Vec::new();
                    self.cancel_countdown_if_active(&mut actions);
                    if let Some(ft) = self.snapshot.file_transfer.as_mut() {
                        ft.players.retain(|p| p.player_id != player_id);
                    }
                    self.push_system_chat(format!("{removed_name} (Observer) was {verb} from the game."));
                    actions.push(Action::KickPlayer { player_id, ban });
                    return actions;
                }
            }
        }
        Vec::new()
    }

    /// Builds the iced view tree for the staging room at logical `size`.
    pub fn view<R: UiRenderer + 'static>(&self, size: Size) -> Element<'_, Message, R> {
        let (sx, sy) = (size.width / DESIGN.width, size.height / DESIGN.height);
        let font_bold = theme::sans(iced_core::font::Weight::Bold);
        let font_norm = theme::sans(iced_core::font::Weight::Normal);

        let bg: Element<'_, Message, R> = image(self.assets.background.clone())
            .width(Length::Fill)
            .height(Length::Fill)
            .content_fit(iced_core::ContentFit::Fill)
            .into();

        let mut layers: Vec<Element<'_, Message, R>> = vec![bg];

        // 1. Header bar
        let hdr_rect = theme::scale_rect(RECT_HEADER, size);
        layers.push(place_rect(SkinnedPanel::new(self.assets.gold_panel.clone(), 0.80, false, sx, sy), hdr_rect));
        let role_badge = if self.snapshot.is_host { "HOST" } else { "CLIENT" };
        let role_color = if self.snapshot.is_host { STATUS_GOOD_COLOR } else { SUBHEADER_COLOR };
        let status_text = if let Some(secs) = self.snapshot.countdown_secs {
            format!("LAUNCHING IN {secs}...")
        } else {
            self.snapshot.status_banner.clone()
        };
        let status_color = if self.snapshot.countdown_secs.is_some() { STATUS_WARN_COLOR } else { SUBHEADER_COLOR };
        let header_row = row![
            text(format!("STAGING ROOM - {}", self.snapshot.settings.game_name))
                .size((20.0 * sy).max(11.0))
                .font(font_bold)
                .color(TITLE_GOLD),
            Space::new().width(Length::Fill),
            text(status_text).size((13.0 * sy).max(9.0)).font(font_bold).color(status_color),
            Space::new().width(14.0 * sx),
            text(role_badge).size((13.0 * sy).max(9.0)).font(font_bold).color(role_color),
        ]
        .align_y(alignment::Vertical::Center)
        .padding([0.0, 16.0 * sx]);
        layers.push(place_rect(
            container(header_row).width(Length::Fill).height(Length::Fill).align_y(alignment::Vertical::Center),
            hdr_rect,
        ));

        // 2. Optional Scenario / Map File Transfer Banner
        if let Some(ft) = &self.snapshot.file_transfer {
            let xfer_rect = theme::scale_rect(RECT_TRANSFER_BANNER, size);
            layers.push(place_rect(SkinnedPanel::new(self.assets.panel.clone(), 0.82, false, sx, sy), xfer_rect));
            let xfer_content = self.view_transfer_panel(ft, sx, sy, font_bold, font_norm);
            layers.push(place_rect(
                container(xfer_content).padding([6.0 * sy, 12.0 * sx]).width(Length::Fill).height(Length::Fill),
                xfer_rect,
            ));
        }

        // 3. 8-Player + Observer Slot Matrix
        let slots_rect = theme::scale_rect(
            if self.snapshot.file_transfer.is_some() { RECT_SLOTS_WITH_XFER } else { RECT_SLOTS_FULL },
            size,
        );
        layers.push(place_rect(SkinnedPanel::new(self.assets.panel.clone(), 0.80, true, sx, sy), slots_rect));
        let slots_content = self.view_slot_matrix(sx, sy, font_bold, font_norm);
        layers.push(place_rect(
            container(slots_content).padding([8.0 * sy, 12.0 * sx]).width(Length::Fill).height(Length::Fill),
            slots_rect,
        ));

        // 4. Staging Chat Panel
        let chat_rect = theme::scale_rect(RECT_CHAT, size);
        layers.push(place_rect(SkinnedPanel::new(self.assets.panel.clone(), 0.78, false, sx, sy), chat_rect));
        let chat_content = self.view_chat_panel(sx, sy, font_bold, font_norm);
        layers.push(place_rect(
            container(chat_content).padding([8.0 * sy, 12.0 * sx]).width(Length::Fill).height(Length::Fill),
            chat_rect,
        ));

        // 5. Full EE Multiplayer Game Settings Panel
        let settings_rect = theme::scale_rect(RECT_SETTINGS, size);
        layers.push(place_rect(SkinnedPanel::new(self.assets.panel.clone(), 0.82, false, sx, sy), settings_rect));
        let settings_content = self.view_settings_panel(sx, sy, font_bold, font_norm);
        layers.push(place_rect(
            container(settings_content).padding([10.0 * sy, 12.0 * sx]).width(Length::Fill).height(Length::Fill),
            settings_rect,
        ));

        // 6. Bottom Action Bar
        let bar_rect = theme::scale_rect(RECT_BOTTOM_BAR, size);
        let btn_skin = scaled_button_skin(&self.assets.button, sy);
        let btn_w = 230.0 * sx;
        let btn_h = bar_rect.height;

        let primary_btn: Element<'_, Message, R> = if self.snapshot.is_host {
            if let Some(secs) = self.snapshot.countdown_secs {
                SkinnedButton::new(btn_skin.clone(), "ws_cancel_launch", format!("Cancel ({secs}s)"))
                    .on_press(Message::CancelCountdown)
                    .into()
            } else {
                let mut b = SkinnedButton::new(btn_skin.clone(), "ws_launch", "Launch Game");
                if self.snapshot.can_launch() {
                    b = b.on_press(Message::LaunchGame);
                }
                b.into()
            }
        } else {
            let label = if self.snapshot.local_is_ready() { "Not Ready" } else { "Ready" };
            let mut b = SkinnedButton::new(btn_skin.clone(), "ws_ready", label);
            if self.snapshot.local_can_ready() {
                b = b.on_press(Message::ToggleReady);
            }
            b.into()
        };

        let leave_btn: Element<'_, Message, R> =
            SkinnedButton::new(btn_skin, "ws_leave", "Leave Game").on_press(Message::LeaveGame).into();

        let btn_row = row![
            Space::new().width(Length::Fill),
            container(primary_btn).width(Length::Fixed(btn_w)).height(Length::Fixed(btn_h)),
            Space::new().width(32.0 * sx),
            container(leave_btn).width(Length::Fixed(btn_w)).height(Length::Fixed(btn_h)),
            Space::new().width(Length::Fill),
        ]
        .width(Length::Fill)
        .height(Length::Fill);
        layers.push(place_rect(btn_row, bar_rect));

        Stack::with_children(layers).width(Length::Fill).height(Length::Fill).into()
    }

    fn view_transfer_panel<'a, R: UiRenderer + 'static>(
        &'a self,
        ft: &'a FileTransferState,
        sx: f32,
        sy: f32,
        font_bold: Font,
        font_norm: Font,
    ) -> Element<'a, Message, R> {
        let kb = ft.file_size_bytes.div_ceil(1024);
        let done = ft.completed_count();
        let total = ft.players.len();
        let banner_color = if ft.all_complete() { STATUS_GOOD_COLOR } else { STATUS_WARN_COLOR };
        let header = row![
            text(format!("Scenario Transfer: {} ({kb} KB)", ft.file_name))
                .size((12.0 * sy).max(9.0))
                .font(font_bold)
                .color(TITLE_GOLD),
            Space::new().width(Length::Fill),
            text(format!("{done}/{total} Complete ({}%)", ft.overall_percent()))
                .size((11.0 * sy).max(9.0))
                .font(font_bold)
                .color(banner_color),
        ]
        .align_y(alignment::Vertical::Center);

        let mut rows = column![].spacing(3.0 * sy).width(Length::Fill);
        for p in &ft.players {
            let pct = p.percent.min(100);
            let fill_portion = u16::from(pct).max(1);
            let rem_portion = u16::from(100u8.saturating_sub(pct));
            let bar_color = p.status.color();
            let bar_inner: Element<'_, Message, R> = if pct == 0 {
                Space::new().width(Length::Fill).height(Length::Fill).into()
            } else if rem_portion == 0 {
                container(Space::new().width(Length::Fill).height(Length::Fill))
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .style(move |_| container::Style { background: Some(bar_color.into()), ..Default::default() })
                    .into()
            } else {
                row![
                    container(Space::new().width(Length::Fill).height(Length::Fill))
                        .width(Length::FillPortion(fill_portion))
                        .height(Length::Fill)
                        .style(move |_| container::Style { background: Some(bar_color.into()), ..Default::default() }),
                    Space::new().width(Length::FillPortion(rem_portion)).height(Length::Fill),
                ]
                .width(Length::Fill)
                .height(Length::Fill)
                .into()
            };

            let progress_bar = container(bar_inner)
                .width(Length::FillPortion(4))
                .height(Length::Fixed(12.0 * sy))
                .style(|_| container::Style {
                    background: Some(PROGRESS_TRACK_BG.into()),
                    border: Border { color: theme::CONTROL_BORDER_COLOR, width: 1.0, radius: 0.0.into() },
                    ..Default::default()
                });

            rows = rows.push(
                row![
                    text(p.player_name.clone())
                        .size((11.0 * sy).max(9.0))
                        .font(font_norm)
                        .color(Color::WHITE)
                        .width(Length::Fixed(110.0 * sx)),
                    progress_bar,
                    Space::new().width(8.0 * sx),
                    text(format!("{pct:>3}%"))
                        .size((11.0 * sy).max(9.0))
                        .font(font_bold)
                        .color(Color::WHITE)
                        .width(Length::Fixed(38.0 * sx)),
                    text(p.status.label())
                        .size((11.0 * sy).max(9.0))
                        .font(font_bold)
                        .color(p.status.color())
                        .width(Length::Fixed(84.0 * sx)),
                ]
                .align_y(alignment::Vertical::Center),
            );
        }

        column![header, Space::new().height(4.0 * sy), scrollable(rows).width(Length::Fill).height(Length::Fill)]
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
    }

    fn view_slot_matrix<'a, R: UiRenderer + 'static>(
        &'a self,
        sx: f32,
        sy: f32,
        font_bold: Font,
        font_norm: Font,
    ) -> Element<'a, Message, R> {
        let hdr_sz = (11.0 * sy).max(9.0);
        let header = container(
            row![
                text("#").size(hdr_sz).font(font_bold).color(TITLE_GOLD).width(Length::Fixed(18.0 * sx)),
                text("Player / Slot").size(hdr_sz).font(font_bold).color(TITLE_GOLD).width(Length::FillPortion(4)),
                text("Civilization").size(hdr_sz).font(font_bold).color(TITLE_GOLD).width(Length::FillPortion(3)),
                text("Team").size(hdr_sz).font(font_bold).color(TITLE_GOLD).width(Length::Fixed(38.0 * sx)),
                text("Color").size(hdr_sz).font(font_bold).color(TITLE_GOLD).width(Length::Fixed(52.0 * sx)),
                text("Ping").size(hdr_sz).font(font_bold).color(TITLE_GOLD).width(Length::Fixed(42.0 * sx)),
                text("Rdy").size(hdr_sz).font(font_bold).color(TITLE_GOLD).width(Length::Fixed(36.0 * sx)),
                text("Actions").size(hdr_sz).font(font_bold).color(TITLE_GOLD).width(Length::Fixed(78.0 * sx)),
            ]
            .spacing(4.0 * sx)
            .padding([4.0 * sy, 6.0 * sx]),
        )
        .style(|_| container::Style {
            background: Some(HEADER_BG.into()),
            border: Border { color: theme::CONTROL_BORDER_COLOR, width: 1.0, radius: 0.0.into() },
            ..Default::default()
        })
        .width(Length::Fill);

        let small_flat = theme::flat_button_skin(0.55, (11.0 * sy).max(8.0));
        let mut check_skin = self.assets.controls.checkbox.clone();
        check_skin.text_size = (10.0 * sy).max(8.0);
        check_skin.icon_size = (14.0 * sy).max(10.0);

        let mut rows_col = column![].spacing(3.0 * sy).width(Length::Fill);
        let row_h = (25.0 * sy).max(18.0);
        let cell_sz = (11.0 * sy).max(9.0);

        for (idx, slot) in self.snapshot.slots.iter().take(MAX_PLAYER_SLOTS).enumerate() {
            let can_edit = self.can_edit_slot(idx);
            let active = slot.kind.is_active_player();
            let is_local = slot.kind.is_local();

            // Slot / Player cell
            let kind_cell: Element<'_, Message, R> = if self.snapshot.is_host && !slot.kind.is_human() {
                FlatButton::new(small_flat.clone(), SLOT_KIND_KEYS[idx], slot.kind.display_label())
                    .on_press(Message::CycleSlotKind(idx))
                    .into()
            } else {
                let text_color = if is_local {
                    TITLE_GOLD
                } else if slot.kind.is_human() {
                    Color::WHITE
                } else {
                    MUTED_TEXT
                };
                container(
                    text(slot.kind.display_label())
                        .size(cell_sz)
                        .font(if is_local || slot.kind.is_host() { font_bold } else { font_norm })
                        .color(text_color),
                )
                .width(Length::Fill)
                .height(Length::Fill)
                .align_y(alignment::Vertical::Center)
                .padding([0.0, 4.0 * sx])
                .into()
            };

            // Civ cell
            let civ_cell: Element<'_, Message, R> = if active {
                let mut b = FlatButton::new(small_flat.clone(), SLOT_CIV_KEYS[idx], slot.civ.clone());
                if can_edit {
                    b = b.on_press(Message::CycleSlotCiv(idx));
                }
                b.into()
            } else {
                Space::new().width(Length::Fill).height(Length::Fill).into()
            };

            // Team cell
            let team_cell: Element<'_, Message, R> = if active {
                let mut b = FlatButton::new(small_flat.clone(), SLOT_TEAM_KEYS[idx], slot.team.label());
                if can_edit && (self.snapshot.is_host || !self.snapshot.settings.lock_teams) {
                    b = b.on_press(Message::CycleSlotTeam(idx));
                }
                b.into()
            } else {
                Space::new().width(Length::Fill).height(Length::Fill).into()
            };

            // Color cell
            let color_cell: Element<'_, Message, R> = if active {
                let (cname, crgb) = COLOR_OPTIONS.get(slot.color_idx as usize).copied().unwrap_or(COLOR_OPTIONS[0]);
                let mut cskin = small_flat.clone();
                cskin.background = Color::from_rgba(crgb.r, crgb.g, crgb.b, 0.78);
                cskin.pressed_background = crgb;
                let mut b = FlatButton::new(cskin, SLOT_COLOR_KEYS[idx], cname);
                if can_edit {
                    b = b.on_press(Message::CycleSlotColor(idx));
                }
                b.into()
            } else {
                Space::new().width(Length::Fill).height(Length::Fill).into()
            };

            // Ping cell
            let ping_cell: Element<'_, Message, R> = match &slot.kind {
                SlotKind::Human { ping_ms, is_host, .. } => {
                    let (label, color) = if *is_host {
                        (String::from("HOST"), PING_GOOD_COLOR)
                    } else {
                        (format!("{ping_ms}ms"), ping_color(*ping_ms))
                    };
                    container(text(label).size((10.0 * sy).max(8.0)).font(font_bold).color(color))
                        .width(Length::Fill)
                        .height(Length::Fill)
                        .align_y(alignment::Vertical::Center)
                        .into()
                }
                _ => Space::new().width(Length::Fill).height(Length::Fill).into(),
            };

            // Ready cell
            let ready_cell: Element<'_, Message, R> = match &slot.kind {
                SlotKind::Human { is_host, is_local, .. } => {
                    let mut toggle =
                        SkinnedToggle::new(check_skin.clone(), SLOT_READY_KEYS[idx], "", *is_host || slot.ready);
                    if *is_local && !*is_host && self.snapshot.local_can_ready() {
                        toggle = toggle.on_press(Message::ToggleReady);
                    }
                    container(toggle)
                        .width(Length::Fill)
                        .height(Length::Fill)
                        .align_x(alignment::Horizontal::Center)
                        .align_y(alignment::Vertical::Center)
                        .into()
                }
                _ => Space::new().width(Length::Fill).height(Length::Fill).into(),
            };

            // Kick / Ban actions (Host only, non-host human)
            let act_cell: Element<'_, Message, R> = if self.snapshot.is_host {
                if let SlotKind::Human { player_id, is_host: false, .. } = slot.kind {
                    row![
                        container(
                            FlatButton::new(small_flat.clone(), SLOT_KICK_KEYS[idx], "Kick")
                                .on_press(Message::KickPlayer(player_id)),
                        )
                        .width(Length::FillPortion(1))
                        .height(Length::Fill),
                        container(
                            FlatButton::new(small_flat.clone(), SLOT_BAN_KEYS[idx], "Ban")
                                .on_press(Message::BanPlayer(player_id)),
                        )
                        .width(Length::FillPortion(1))
                        .height(Length::Fill),
                    ]
                    .spacing(2.0 * sx)
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .into()
                } else {
                    Space::new().width(Length::Fill).height(Length::Fill).into()
                }
            } else {
                Space::new().width(Length::Fill).height(Length::Fill).into()
            };

            let player_row = container(
                row![
                    text(format!("{}", idx + 1))
                        .size(cell_sz)
                        .font(font_bold)
                        .color(MUTED_TEXT)
                        .width(Length::Fixed(18.0 * sx)),
                    container(kind_cell).width(Length::FillPortion(4)).height(Length::Fixed(row_h)),
                    container(civ_cell).width(Length::FillPortion(3)).height(Length::Fixed(row_h)),
                    container(team_cell).width(Length::Fixed(38.0 * sx)).height(Length::Fixed(row_h)),
                    container(color_cell).width(Length::Fixed(52.0 * sx)).height(Length::Fixed(row_h)),
                    container(ping_cell).width(Length::Fixed(42.0 * sx)).height(Length::Fixed(row_h)),
                    container(ready_cell).width(Length::Fixed(36.0 * sx)).height(Length::Fixed(row_h)),
                    container(act_cell).width(Length::Fixed(78.0 * sx)).height(Length::Fixed(row_h)),
                ]
                .spacing(4.0 * sx)
                .align_y(alignment::Vertical::Center)
                .padding([2.0 * sy, 6.0 * sx]),
            )
            .style(move |_| container::Style {
                background: Some((if idx % 2 == 1 { ROW_ALT_BG } else { Color::TRANSPARENT }).into()),
                ..Default::default()
            })
            .width(Length::Fill);

            rows_col = rows_col.push(player_row);
        }

        // Observer Slots section
        rows_col = rows_col.push(
            container(text("Observers").size((11.0 * sy).max(9.0)).font(font_bold).color(SUBHEADER_COLOR))
                .padding([4.0 * sy, 6.0 * sx]),
        );

        for (idx, obs) in self.snapshot.observers.iter().take(MAX_OBSERVER_SLOTS).enumerate() {
            let obs_kind_cell: Element<'_, Message, R> =
                if self.snapshot.is_host && !matches!(obs.kind, ObserverKind::Human { .. }) {
                    FlatButton::new(small_flat.clone(), OBS_KIND_KEYS[idx], obs.kind.display_label())
                        .on_press(Message::CycleObserverKind(idx))
                        .into()
                } else {
                    let is_local = matches!(obs.kind, ObserverKind::Human { is_local: true, .. });
                    container(
                        text(obs.kind.display_label())
                            .size(cell_sz)
                            .font(if is_local { font_bold } else { font_norm })
                            .color(if is_local { TITLE_GOLD } else { MUTED_TEXT }),
                    )
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .align_y(alignment::Vertical::Center)
                    .padding([0.0, 4.0 * sx])
                    .into()
                };

            let (ping_txt, rdy_txt, obs_actions): (String, &str, Element<'_, Message, R>) = match &obs.kind {
                ObserverKind::Human { player_id, ping_ms, ready, .. } => {
                    let act: Element<'_, Message, R> = if self.snapshot.is_host {
                        row![
                            container(
                                FlatButton::new(small_flat.clone(), OBS_KICK_KEYS[idx], "Kick")
                                    .on_press(Message::KickPlayer(*player_id)),
                            )
                            .width(Length::FillPortion(1))
                            .height(Length::Fill),
                            container(
                                FlatButton::new(small_flat.clone(), OBS_BAN_KEYS[idx], "Ban")
                                    .on_press(Message::BanPlayer(*player_id)),
                            )
                            .width(Length::FillPortion(1))
                            .height(Length::Fill),
                        ]
                        .spacing(2.0 * sx)
                        .width(Length::Fill)
                        .height(Length::Fill)
                        .into()
                    } else {
                        Space::new().width(Length::Fill).height(Length::Fill).into()
                    };
                    (format!("{ping_ms}ms"), if *ready { "Rdy" } else { "..." }, act)
                }
                _ => (String::new(), "", Space::new().width(Length::Fill).height(Length::Fill).into()),
            };

            let obs_row = container(
                row![
                    text(format!("O{}", idx + 1))
                        .size(cell_sz)
                        .font(font_bold)
                        .color(MUTED_TEXT)
                        .width(Length::Fixed(18.0 * sx)),
                    container(obs_kind_cell).width(Length::FillPortion(7)).height(Length::Fixed(row_h)),
                    container(text(ping_txt).size((10.0 * sy).max(8.0)).font(font_bold).color(PING_GOOD_COLOR))
                        .width(Length::Fixed(42.0 * sx))
                        .height(Length::Fixed(row_h))
                        .align_y(alignment::Vertical::Center),
                    container(text(rdy_txt).size((10.0 * sy).max(8.0)).font(font_bold).color(STATUS_GOOD_COLOR))
                        .width(Length::Fixed(36.0 * sx))
                        .height(Length::Fixed(row_h))
                        .align_y(alignment::Vertical::Center),
                    container(obs_actions).width(Length::Fixed(78.0 * sx)).height(Length::Fixed(row_h)),
                ]
                .spacing(4.0 * sx)
                .align_y(alignment::Vertical::Center)
                .padding([2.0 * sy, 6.0 * sx]),
            )
            .style(move |_| container::Style {
                background: Some((if idx % 2 == 1 { ROW_ALT_BG } else { Color::TRANSPARENT }).into()),
                ..Default::default()
            })
            .width(Length::Fill);

            rows_col = rows_col.push(obs_row);
        }

        column![header, Space::new().height(3.0 * sy), scrollable(rows_col).width(Length::Fill).height(Length::Fill)]
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
    }

    fn view_settings_panel<'a, R: UiRenderer + 'static>(
        &'a self,
        sx: f32,
        sy: f32,
        font_bold: Font,
        font_norm: Font,
    ) -> Element<'a, Message, R> {
        let g = &self.snapshot.settings;
        let is_host = self.snapshot.is_host;
        let label_sz = (11.0 * sy).max(9.0);
        let row_h = (22.0 * sy).max(17.0);
        let label_w = 104.0 * sx;

        let mut combo_skin = self.assets.controls.combo.clone();
        combo_skin.text_size = (11.0 * sy).max(9.0);

        let make_picker = |label: &'static str,
                           key: &'static str,
                           options: &[&'static str],
                           selected: usize,
                           on_select: fn(usize) -> Message|
         -> Element<'a, Message, R> {
            let value_text = options.get(selected).copied().unwrap_or("");
            let control: Element<'a, Message, R> = if is_host {
                SkinnedCombo::new(
                    combo_skin.clone(),
                    key,
                    options.iter().map(|s| (*s).to_owned()).collect(),
                    selected,
                    on_select,
                )
                .into()
            } else {
                container(text(value_text).size(label_sz).font(font_norm).color(Color::WHITE))
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .padding([2.0 * sy, 6.0 * sx])
                    .align_y(alignment::Vertical::Center)
                    .style(|_| container::Style {
                        background: Some(READONLY_BG.into()),
                        border: Border { color: theme::CONTROL_BORDER_COLOR, width: 1.0, radius: 0.0.into() },
                        ..Default::default()
                    })
                    .into()
            };

            row![
                text(format!("{label}:"))
                    .size(label_sz)
                    .font(font_bold)
                    .color(SUBHEADER_COLOR)
                    .width(Length::Fixed(label_w)),
                container(control).width(Length::Fill).height(Length::Fixed(row_h)),
            ]
            .align_y(alignment::Vertical::Center)
            .spacing(4.0 * sx)
            .into()
        };

        let title_suffix = if is_host { "" } else { " (Read-Only)" };
        let mut col = column![
            text(format!("GAME SETTINGS{title_suffix}")).size((14.0 * sy).max(10.0)).font(font_bold).color(TITLE_GOLD),
            Space::new().height(4.0 * sy),
            make_picker(
                "Game Mode",
                "ws_game_mode",
                &GAME_MODE_OPTIONS,
                g.game_mode.index(),
                Message::GameModeSelected
            ),
        ]
        .spacing(5.0 * sy)
        .width(Length::Fill);

        // Scenario / Save file row when applicable
        if g.game_mode != GameMode::RandomMap {
            let file_label = g.selected_file.as_deref().unwrap_or("None selected");
            let btn_label = if g.game_mode == GameMode::Scenario { "Load Scenario" } else { "Load Save" };
            let file_row: Element<'_, Message, R> = if is_host {
                let load_btn =
                    FlatButton::new(theme::flat_button_skin(0.65, (11.0 * sy).max(9.0)), "ws_load_file", btn_label)
                        .on_press(Message::RequestLoadFile);
                row![
                    text(file_label)
                        .size((10.0 * sy).max(8.0))
                        .font(font_norm)
                        .color(STATUS_WARN_COLOR)
                        .width(Length::Fill),
                    container(load_btn).width(Length::Fixed(104.0 * sx)).height(Length::Fixed(row_h)),
                ]
                .align_y(alignment::Vertical::Center)
                .spacing(4.0 * sx)
                .into()
            } else {
                text(format!("File: {file_label}"))
                    .size((10.0 * sy).max(8.0))
                    .font(font_norm)
                    .color(STATUS_WARN_COLOR)
                    .into()
            };
            col = col.push(file_row);
        }

        col = col
            .push(make_picker("Map Type", "ws_map_type", &MAP_TYPE_OPTIONS, g.map_type_idx, Message::MapTypeSelected))
            .push(make_picker("Map Size", "ws_map_size", &MAP_SIZE_OPTIONS, g.map_size_idx, Message::MapSizeSelected))
            .push(make_picker(
                "Start Epoch",
                "ws_epoch_start",
                &EPOCH_OPTIONS,
                g.starting_epoch_idx,
                Message::StartEpochSelected,
            ))
            .push(make_picker(
                "End Epoch",
                "ws_epoch_end",
                &EPOCH_OPTIONS,
                g.ending_epoch_idx,
                Message::EndEpochSelected,
            ))
            .push(make_picker(
                "Resources",
                "ws_resources",
                &RESOURCE_OPTIONS,
                g.resources_idx,
                Message::ResourcesSelected,
            ))
            .push(make_picker(
                "Pop Limit",
                "ws_pop_limit",
                &POP_LIMIT_OPTIONS,
                g.pop_limit_idx,
                Message::PopLimitSelected,
            ))
            .push(make_picker(
                "Game Speed",
                "ws_game_speed",
                &GAME_SPEED_OPTIONS,
                g.game_speed_idx,
                Message::GameSpeedSelected,
            ))
            .push(make_picker("Victory", "ws_victory", &VICTORY_OPTIONS, g.victory_idx, Message::VictorySelected))
            .push(make_picker(
                "Difficulty",
                "ws_difficulty",
                &DIFFICULTY_OPTIONS,
                g.difficulty_idx,
                Message::DifficultySelected,
            ));

        // 6 rule checkboxes (2 columns x 3 rows)
        let mut check_skin = self.assets.controls.checkbox.clone();
        check_skin.text_size = (11.0 * sy).max(9.0);
        check_skin.icon_size = (15.0 * sy).max(11.0);

        let make_check =
            |key: &'static str, label: &'static str, checked: bool, msg: Message| -> Element<'a, Message, R> {
                let mut t = SkinnedToggle::new(check_skin.clone(), key, label, checked);
                if is_host {
                    t = t.on_press(msg);
                }
                container(t).width(Length::FillPortion(1)).height(Length::Fixed((20.0 * sy).max(16.0))).into()
            };

        col = col
            .push(Space::new().height(4.0 * sy))
            .push(row![
                make_check("ws_reveal_map", "Reveal Map", g.reveal_map, Message::ToggleRevealMap),
                make_check("ws_lock_teams", "Lock Teams", g.lock_teams, Message::ToggleLockTeams),
            ])
            .push(row![
                make_check("ws_lock_speed", "Lock Speed", g.lock_speed, Message::ToggleLockSpeed),
                make_check("ws_allow_cheats", "Allow Cheats", g.allow_cheats, Message::ToggleAllowCheats),
            ])
            .push(row![
                make_check("ws_record_game", "Record Game", g.record_game, Message::ToggleRecordGame),
                make_check("ws_custom_civs", "Custom Civs", g.custom_civs_allowed, Message::ToggleCustomCivs),
            ]);

        // Launch readiness summary footer
        let (ready_h, total_h) = self.snapshot.human_ready_counts();
        let (summary_text, summary_color) = match self.snapshot.launch_readiness() {
            Ok(()) => (format!("All Ready ({ready_h}/{total_h}) - Ready to Launch"), STATUS_GOOD_COLOR),
            Err(LaunchBlockReason::NotHost) => {
                if self.snapshot.local_can_ready() {
                    (format!("Ready: {ready_h}/{total_h} human(s)"), SUBHEADER_COLOR)
                } else {
                    (String::from("Downloading scenario file..."), STATUS_WARN_COLOR)
                }
            }
            Err(reason) => (reason.message().to_owned(), STATUS_WARN_COLOR),
        };

        col = col.push(Space::new().height(Length::Fill)).push(
            container(text(summary_text).size((11.0 * sy).max(9.0)).font(font_bold).color(summary_color))
                .padding([5.0 * sy, 8.0 * sx])
                .width(Length::Fill)
                .style(|_| container::Style {
                    background: Some(HEADER_BG.into()),
                    border: Border { color: theme::CONTROL_BORDER_COLOR, width: 1.0, radius: 0.0.into() },
                    ..Default::default()
                }),
        );

        col.height(Length::Fill).into()
    }

    fn view_chat_panel<'a, R: UiRenderer + 'static>(
        &'a self,
        sx: f32,
        sy: f32,
        font_bold: Font,
        font_norm: Font,
    ) -> Element<'a, Message, R> {
        let mut lines = column![].spacing(2.0 * sy).width(Length::Fill);
        for entry in &self.snapshot.chat {
            let line = if entry.is_system {
                text(format!("* {}", entry.text)).size((12.0 * sy).max(9.0)).font(font_norm).color(SYSTEM_CHAT_COLOR)
            } else {
                text(format!("{}: {}", entry.sender, entry.text))
                    .size((12.0 * sy).max(9.0))
                    .font(font_norm)
                    .color(Color::WHITE)
            };
            lines = lines.push(line);
        }

        let log_box = container(scrollable(lines).width(Length::Fill).height(Length::Fill))
            .padding([5.0 * sy, 8.0 * sx])
            .width(Length::Fill)
            .height(Length::Fill)
            .style(|_| container::Style {
                background: Some(INPUT_BG.into()),
                border: Border { color: theme::CONTROL_BORDER_COLOR, width: 1.0, radius: 0.0.into() },
                ..Default::default()
            });

        let chat_edit = text_input("Type a message to the staging room...", &self.chat_input)
            .on_input(Message::ChatInputChanged)
            .on_submit(Message::SendChat)
            .size((12.0 * sy).max(9.0))
            .font(font_norm)
            .padding([4.0 * sy, 8.0 * sx])
            .style(input_style);
        let chat_edit_probed: Element<'_, Message, R> =
            ProbeWrap::new("ws_chat_input", self.chat_input.clone(), chat_edit).into();

        let send_btn: Element<'_, Message, R> =
            FlatButton::new(theme::flat_button_skin(0.65, (12.0 * sy).max(9.0)), "ws_chat_send", "Send")
                .on_press(Message::SendChat)
                .into();

        let input_row = row![
            container(chat_edit_probed).width(Length::Fill).height(Length::Fixed(28.0 * sy)),
            Space::new().width(6.0 * sx),
            container(send_btn).width(Length::Fixed(84.0 * sx)).height(Length::Fixed(28.0 * sy)),
        ]
        .align_y(alignment::Vertical::Center);

        column![
            text("Game Room Chat").size((13.0 * sy).max(10.0)).font(font_bold).color(SUBHEADER_COLOR),
            Space::new().height(3.0 * sy),
            log_box,
            Space::new().height(5.0 * sy),
            input_row,
        ]
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
    }
}

fn ping_color(ping_ms: u16) -> Color {
    if ping_ms <= 80 {
        PING_GOOD_COLOR
    } else if ping_ms <= 180 {
        PING_MED_COLOR
    } else {
        PING_HIGH_COLOR
    }
}

fn scaled_button_skin(skin: &ButtonSkin, sy: f32) -> ButtonSkin {
    let mut s = skin.clone();
    s.text_size = (17.0 * sy).max(11.0);
    s
}

fn place_rect<'a, M: 'a, R: UiRenderer + 'a>(
    content: impl Into<Element<'a, M, R>>,
    rect: iced_core::Rectangle,
) -> Element<'a, M, R> {
    theme::place(content, rect.x, rect.y, Length::Fixed(rect.width), Length::Fixed(rect.height))
}

fn input_style(_theme: &iced_core::Theme, status: text_input::Status) -> text_input::Style {
    let border_color = match status {
        text_input::Status::Focused { .. } => TITLE_GOLD,
        text_input::Status::Hovered => Color::WHITE,
        _ => theme::CONTROL_BORDER_COLOR,
    };
    text_input::Style {
        background: INPUT_BG.into(),
        border: Border { color: border_color, width: 1.0, radius: 0.0.into() },
        icon: Color::WHITE,
        placeholder: MUTED_TEXT,
        value: Color::WHITE,
        selection: ROW_SELECTED_BG,
    }
}

#[cfg(test)]
#[path = "won_staging_tests.rs"]
mod tests;
