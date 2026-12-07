//! The LAN Lobby screens (Phase 2.4, `docs/progress/iced-migration-plan.md`) in iced:
//! - **LAN Browser / Room Screen**: player name input, available LAN games table, chat log & input, Refresh / Join
//!   Game / Host Game / Back buttons.
//! - **Host / Create Game Modal**: game name, optional password, max players combo, map/game type combo, Create /
//!   Cancel buttons.
//! - **Game Staging Room**: player roster (slots, names, team/civ/color/ready controls, kick for host), game settings
//!   summary, staging chat log & input, Ready / Launch Game (host) / Leave buttons.
//!
//! Pure-Rust state machine over [`LanLobbyHost`] with safe Rust only, wired to `ee_won_lobby` in `iced_ui/mod.rs`
//! behind `config.yaml` `ui_iced.lan_lobby` (default `false`).

use ee_iced::{
    ButtonSkin, Element, FlatButton, PanelSkin, ProbeWrap, SkinnedButton, SkinnedCombo, SkinnedPanel, SkinnedToggle,
    UiRenderer,
};
use iced_core::{alignment, Border, Color, Font, Length, Size};
use iced_widget::{button, column, container, image, row, scrollable, text, text_input, Space, Stack};

use super::theme::{self, ControlSkins, DESIGN};

/// Form ID associated with the LAN lobby screen (`EEFormID::kFormMultiplayer`).
pub const FORM_LAN_LOBBY: u32 = 30;

/// Maximum number of game rows probed in the LAN browser table.
pub const MAX_PROBED_GAMES: usize = 16;
/// Maximum number of player slots in the staging room.
pub const MAX_STAGING_SLOTS: usize = 8;

/// Available max-player options in the Create Game modal.
pub const MAX_PLAYER_OPTIONS: [&str; 5] = ["2", "3", "4", "6", "8"];
/// Parsed max-player counts corresponding to [`MAX_PLAYER_OPTIONS`].
pub const MAX_PLAYER_VALUES: [u8; 5] = [2, 3, 4, 6, 8];

/// Available map / game type presets in the Create Game modal.
pub const MAP_TYPE_OPTIONS: [&str; 5] = ["Continental", "Plains", "Islands", "Mediterranean", "Highlands"];

/// Standard civilization choices cycled in the staging room.
pub const CIV_OPTIONS: [&str; 8] =
    ["Random", "Ancient Greece", "Assyria", "Babylon", "England", "Franks", "Germany", "Russia"];

/// Standard player color labels & RGB swatches (Empire Earth's 8 multiplayer colors).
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

const GAME_ROW_KEYS: [&str; MAX_PROBED_GAMES] = [
    "lan_game_row_0",
    "lan_game_row_1",
    "lan_game_row_2",
    "lan_game_row_3",
    "lan_game_row_4",
    "lan_game_row_5",
    "lan_game_row_6",
    "lan_game_row_7",
    "lan_game_row_8",
    "lan_game_row_9",
    "lan_game_row_10",
    "lan_game_row_11",
    "lan_game_row_12",
    "lan_game_row_13",
    "lan_game_row_14",
    "lan_game_row_15",
];

const SLOT_TEAM_KEYS: [&str; MAX_STAGING_SLOTS] = [
    "lan_slot_team_0",
    "lan_slot_team_1",
    "lan_slot_team_2",
    "lan_slot_team_3",
    "lan_slot_team_4",
    "lan_slot_team_5",
    "lan_slot_team_6",
    "lan_slot_team_7",
];

const SLOT_CIV_KEYS: [&str; MAX_STAGING_SLOTS] = [
    "lan_slot_civ_0",
    "lan_slot_civ_1",
    "lan_slot_civ_2",
    "lan_slot_civ_3",
    "lan_slot_civ_4",
    "lan_slot_civ_5",
    "lan_slot_civ_6",
    "lan_slot_civ_7",
];

const SLOT_COLOR_KEYS: [&str; MAX_STAGING_SLOTS] = [
    "lan_slot_color_0",
    "lan_slot_color_1",
    "lan_slot_color_2",
    "lan_slot_color_3",
    "lan_slot_color_4",
    "lan_slot_color_5",
    "lan_slot_color_6",
    "lan_slot_color_7",
];

const SLOT_READY_KEYS: [&str; MAX_STAGING_SLOTS] = [
    "lan_slot_ready_0",
    "lan_slot_ready_1",
    "lan_slot_ready_2",
    "lan_slot_ready_3",
    "lan_slot_ready_4",
    "lan_slot_ready_5",
    "lan_slot_ready_6",
    "lan_slot_ready_7",
];

const SLOT_KICK_KEYS: [&str; MAX_STAGING_SLOTS] = [
    "lan_slot_kick_0",
    "lan_slot_kick_1",
    "lan_slot_kick_2",
    "lan_slot_kick_3",
    "lan_slot_kick_4",
    "lan_slot_kick_5",
    "lan_slot_kick_6",
    "lan_slot_kick_7",
];

/// Palette constants matching Empire Earth's lobby visual language.
const TITLE_GOLD: Color = Color::from_rgb8(236, 201, 8);
const SUBHEADER_COLOR: Color = Color::from_rgb8(218, 202, 160);
const MUTED_TEXT: Color = Color::from_rgb8(170, 175, 182);
const SYSTEM_CHAT_COLOR: Color = Color::from_rgb8(240, 205, 90);
const STATUS_OPEN_COLOR: Color = Color::from_rgb8(110, 225, 130);
const STATUS_PROGRESS_COLOR: Color = Color::from_rgb8(235, 175, 70);
const STATUS_FULL_COLOR: Color = Color::from_rgb8(220, 95, 95);
const ROW_SELECTED_BG: Color = Color::from_rgba(0.14, 0.30, 0.56, 0.85);
const ROW_HOVER_BG: Color = Color::from_rgba(0.18, 0.24, 0.36, 0.65);
const ROW_ALT_BG: Color = Color::from_rgba(0.05, 0.07, 0.10, 0.55);
const HEADER_BG: Color = Color::from_rgba(0.08, 0.10, 0.14, 0.85);
const INPUT_BG: Color = Color::from_rgba(0.04, 0.05, 0.08, 0.88);
const MODAL_BACKDROP: Color = Color::from_rgba(0.0, 0.0, 0.0, 0.68);

/// Design rectangles at 1024 x 768.
const RECT_HEADER: [f32; 4] = [24.0, 16.0, 1000.0, 72.0];
const RECT_PLAYER_BAR: [f32; 4] = [24.0, 82.0, 1000.0, 128.0];
const RECT_GAMES_PANEL: [f32; 4] = [24.0, 138.0, 1000.0, 444.0];
const RECT_BROWSER_CHAT_PANEL: [f32; 4] = [24.0, 454.0, 1000.0, 686.0];
const RECT_BOTTOM_BAR: [f32; 4] = [24.0, 698.0, 1000.0, 752.0];

const RECT_MODAL: [f32; 4] = [252.0, 154.0, 772.0, 586.0];

const RECT_STAGING_ROSTER: [f32; 4] = [24.0, 82.0, 700.0, 460.0];
const RECT_STAGING_SETTINGS: [f32; 4] = [712.0, 82.0, 1000.0, 460.0];
const RECT_STAGING_CHAT: [f32; 4] = [24.0, 470.0, 1000.0, 686.0];

/// Active sub-view of the LAN Lobby.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ViewMode {
    #[default]
    Browser,
    CreateModal,
    Staging,
}

/// Joinability status of a discovered LAN game.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum GameStatus {
    #[default]
    Open,
    InProgress,
    Full,
}

impl GameStatus {
    pub const fn label(self) -> &'static str {
        match self {
            GameStatus::Open => "Open",
            GameStatus::InProgress => "In Progress",
            GameStatus::Full => "Full",
        }
    }

    pub const fn color(self) -> Color {
        match self {
            GameStatus::Open => STATUS_OPEN_COLOR,
            GameStatus::InProgress => STATUS_PROGRESS_COLOR,
            GameStatus::Full => STATUS_FULL_COLOR,
        }
    }
}

/// One discovered LAN game row in the browser table.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LanGameRow {
    pub id: u32,
    pub name: String,
    pub host: String,
    pub players: u8,
    pub max_players: u8,
    pub ping_ms: u16,
    pub has_password: bool,
    pub map_type: String,
    pub status: GameStatus,
}

impl LanGameRow {
    pub fn is_joinable(&self) -> bool {
        self.status == GameStatus::Open && self.players < self.max_players
    }
}

/// One player slot in the Game Staging Room.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StagingPlayer {
    pub id: u16,
    pub slot: u8,
    pub name: String,
    pub team: u8,
    pub civ: String,
    pub color_idx: u8,
    pub ready: bool,
    pub is_host: bool,
    pub is_local: bool,
    pub ping_ms: u16,
}

/// One line in the browser or staging chat log.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ChatEntry {
    pub sender: String,
    pub text: String,
    pub is_system: bool,
}

/// Game settings summary shown in the staging room's side panel.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct GameSettingsSummary {
    pub game_name: String,
    pub map_type: String,
    pub map_size: String,
    pub starting_epoch: String,
    pub ending_epoch: String,
    pub resources: String,
    pub max_players: u8,
}

impl Default for GameSettingsSummary {
    fn default() -> Self {
        GameSettingsSummary {
            game_name: String::from("LAN Game"),
            map_type: String::from("Continental"),
            map_size: String::from("Medium"),
            starting_epoch: String::from("Prehistoric Age"),
            ending_epoch: String::from("Nano Age"),
            resources: String::from("Standard"),
            max_players: 4,
        }
    }
}

/// Form state for the Host / Create Game modal.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CreateGameForm {
    pub game_name: String,
    pub password: String,
    pub max_players_idx: usize,
    pub map_type_idx: usize,
}

impl Default for CreateGameForm {
    fn default() -> Self {
        CreateGameForm {
            game_name: String::from("Empire Earth LAN"),
            password: String::new(),
            max_players_idx: 2, // 4 players
            map_type_idx: 0,    // Continental
        }
    }
}

impl CreateGameForm {
    pub fn max_players(&self) -> u8 {
        MAX_PLAYER_VALUES.get(self.max_players_idx).copied().unwrap_or(4)
    }

    pub fn map_type(&self) -> &'static str {
        MAP_TYPE_OPTIONS.get(self.map_type_idx).copied().unwrap_or(MAP_TYPE_OPTIONS[0])
    }
}

/// Host abstraction for reading LAN lobby state without live sockets or `ee_won_gui`.
pub trait LanLobbyHost {
    fn player_name(&mut self) -> String;
    fn games(&mut self) -> Vec<LanGameRow>;
    fn chat_log(&mut self) -> Vec<ChatEntry>;
    fn in_staging(&mut self) -> bool;
    fn is_host(&mut self) -> bool;
    fn is_ready(&mut self) -> bool;
    fn staging_players(&mut self) -> Vec<StagingPlayer>;
    fn game_settings(&mut self) -> GameSettingsSummary;
    fn status_banner(&mut self) -> String;
}

/// Immutable snapshot of LAN lobby state read on the UI thread.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Snapshot {
    pub mode: ViewMode,
    pub player_name: String,
    pub games: Vec<LanGameRow>,
    pub selected_game: Option<usize>,
    pub chat: Vec<ChatEntry>,
    pub staging_players: Vec<StagingPlayer>,
    pub game_settings: GameSettingsSummary,
    pub is_host: bool,
    pub is_ready: bool,
    pub status_banner: String,
}

impl Snapshot {
    /// Builds a [`Snapshot`] by querying `host`.
    pub fn read(host: &mut impl LanLobbyHost) -> Snapshot {
        let in_staging = host.in_staging();
        let games = host.games();
        let selected_game = (!games.is_empty()).then_some(0);
        Snapshot {
            mode: if in_staging { ViewMode::Staging } else { ViewMode::Browser },
            player_name: host.player_name(),
            games,
            selected_game,
            chat: host.chat_log(),
            staging_players: host.staging_players(),
            game_settings: host.game_settings(),
            is_host: host.is_host(),
            is_ready: host.is_ready(),
            status_banner: host.status_banner(),
        }
    }

    /// Returns true if all non-host players in staging are ready (and there is at least 1 player).
    pub fn all_players_ready(&self) -> bool {
        !self.staging_players.is_empty() && self.staging_players.iter().all(|p| p.is_host || p.ready)
    }

    /// Counts `(ready_count, total_count)` among staging players.
    pub fn ready_counts(&self) -> (usize, usize) {
        let ready = self.staging_players.iter().filter(|p| p.is_host || p.ready).count();
        (ready, self.staging_players.len())
    }
}

/// Messages produced by LAN Lobby widgets.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Message {
    // Browser / Room screen
    PlayerNameChanged(String),
    SelectGame(usize),
    RefreshGames,
    JoinSelectedGame,
    OpenCreateModal,
    Back,
    ChatInputChanged(String),
    SendChat,
    // Create Game modal
    CreateGameNameChanged(String),
    CreatePasswordChanged(String),
    CreateMaxPlayersSelected(usize),
    CreateMapTypeSelected(usize),
    ConfirmCreateGame,
    CancelCreateGame,
    // Staging Room
    ToggleReady,
    LaunchGame,
    LeaveGame,
    KickPlayer(u16),
    CyclePlayerTeam(u16),
    CyclePlayerCiv(u16),
    CyclePlayerColor(u16),
}

/// Actions dispatched from the graphics thread back to the UI thread / `ee_won_lobby`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    SetPlayerName(String),
    RefreshGames,
    JoinGame { game_id: u32, game_name: String },
    HostGame { game_name: String, password: String, max_players: u8, map_type: String },
    SendChat(String),
    SetReady(bool),
    LaunchGame,
    LeaveGame,
    KickPlayer(u16),
    SetPlayerTeam { player_id: u16, team: u8 },
    SetPlayerCiv { player_id: u16, civ: String },
    SetPlayerColor { player_id: u16, color_idx: u8 },
    ExitLobby,
}

/// Graphics assets for the LAN Lobby screens.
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
            background: theme::synthetic_background(72),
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

/// Interactive state of the LAN Lobby screen on the graphics thread.
pub struct LanLobbyScreen {
    assets: Assets,
    snapshot: Snapshot,
    chat_input: String,
    create_form: CreateGameForm,
}

impl LanLobbyScreen {
    pub fn new(assets: Assets, snapshot: Snapshot) -> Self {
        let mut create_form = CreateGameForm::default();
        if !snapshot.player_name.is_empty() {
            create_form.game_name = format!("{}'s Game", snapshot.player_name);
        }
        LanLobbyScreen { assets, snapshot, chat_input: String::new(), create_form }
    }

    /// Replaces the snapshot on (re)open.
    pub fn set_snapshot(&mut self, snapshot: Snapshot) {
        self.snapshot = snapshot;
        self.chat_input.clear();
    }

    /// Live refresh from the UI thread: preserves local chat draft, selected game if still valid, and open modal.
    pub fn refresh_snapshot(&mut self, mut snapshot: Snapshot) {
        if self.snapshot.mode == ViewMode::CreateModal && snapshot.mode == ViewMode::Browser {
            snapshot.mode = ViewMode::CreateModal;
        }
        if let Some(prev) = self.snapshot.selected_game {
            if prev < snapshot.games.len() {
                snapshot.selected_game = Some(prev);
            }
        }
        self.snapshot = snapshot;
    }

    pub fn mode(&self) -> ViewMode {
        self.snapshot.mode
    }

    pub fn snapshot(&self) -> &Snapshot {
        &self.snapshot
    }

    pub fn chat_input(&self) -> &str {
        &self.chat_input
    }

    pub fn create_form(&self) -> &CreateGameForm {
        &self.create_form
    }

    /// Processes a widget [`Message`], mutating local UI state and returning any [`Action`]s for `ee_won_lobby`.
    pub fn update(&mut self, msg: Message) -> Vec<Action> {
        match msg {
            Message::PlayerNameChanged(name) => {
                let trimmed_len = name.chars().take(24).collect::<String>();
                self.snapshot.player_name = trimmed_len.clone();
                vec![Action::SetPlayerName(trimmed_len)]
            }
            Message::SelectGame(idx) => {
                if idx < self.snapshot.games.len() {
                    self.snapshot.selected_game = Some(idx);
                }
                Vec::new()
            }
            Message::RefreshGames => vec![Action::RefreshGames],
            Message::JoinSelectedGame => {
                let Some(idx) = self.snapshot.selected_game else { return Vec::new() };
                let Some(game) = self.snapshot.games.get(idx) else { return Vec::new() };
                if !game.is_joinable() {
                    return Vec::new();
                }
                vec![Action::JoinGame { game_id: game.id, game_name: game.name.clone() }]
            }
            Message::OpenCreateModal => {
                if self.create_form.game_name.trim().is_empty() {
                    self.create_form.game_name = if self.snapshot.player_name.is_empty() {
                        String::from("Empire Earth LAN")
                    } else {
                        format!("{}'s Game", self.snapshot.player_name)
                    };
                }
                self.snapshot.mode = ViewMode::CreateModal;
                Vec::new()
            }
            Message::Back => vec![Action::ExitLobby],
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
                let sender = if self.snapshot.player_name.is_empty() {
                    String::from("Player")
                } else {
                    self.snapshot.player_name.clone()
                };
                self.snapshot.chat.push(ChatEntry { sender, text: trimmed.clone(), is_system: false });
                vec![Action::SendChat(trimmed)]
            }
            Message::CreateGameNameChanged(name) => {
                self.create_form.game_name = name.chars().take(32).collect();
                Vec::new()
            }
            Message::CreatePasswordChanged(pw) => {
                self.create_form.password = pw.chars().take(24).collect();
                Vec::new()
            }
            Message::CreateMaxPlayersSelected(idx) => {
                if idx < MAX_PLAYER_OPTIONS.len() {
                    self.create_form.max_players_idx = idx;
                }
                Vec::new()
            }
            Message::CreateMapTypeSelected(idx) => {
                if idx < MAP_TYPE_OPTIONS.len() {
                    self.create_form.map_type_idx = idx;
                }
                Vec::new()
            }
            Message::ConfirmCreateGame => {
                let game_name = self.create_form.game_name.trim().to_owned();
                if game_name.is_empty() {
                    return Vec::new();
                }
                let max_players = self.create_form.max_players();
                let map_type = self.create_form.map_type().to_owned();
                let password = self.create_form.password.clone();
                self.snapshot.mode = ViewMode::Staging;
                self.snapshot.is_host = true;
                self.snapshot.is_ready = true;
                self.snapshot.game_settings.game_name = game_name.clone();
                self.snapshot.game_settings.map_type = map_type.clone();
                self.snapshot.game_settings.max_players = max_players;
                vec![Action::HostGame { game_name, password, max_players, map_type }]
            }
            Message::CancelCreateGame => {
                self.snapshot.mode = ViewMode::Browser;
                Vec::new()
            }
            Message::ToggleReady => {
                let next = !self.snapshot.is_ready;
                self.snapshot.is_ready = next;
                if let Some(p) = self.snapshot.staging_players.iter_mut().find(|p| p.is_local) {
                    p.ready = next;
                }
                vec![Action::SetReady(next)]
            }
            Message::LaunchGame => {
                if !self.snapshot.is_host || !self.snapshot.all_players_ready() {
                    return Vec::new();
                }
                vec![Action::LaunchGame]
            }
            Message::LeaveGame => {
                self.snapshot.mode = ViewMode::Browser;
                self.snapshot.is_host = false;
                self.snapshot.is_ready = false;
                self.snapshot.staging_players.clear();
                vec![Action::LeaveGame]
            }
            Message::KickPlayer(player_id) => {
                if !self.snapshot.is_host {
                    return Vec::new();
                }
                let can_kick = self.snapshot.staging_players.iter().any(|p| p.id == player_id && !p.is_host);
                if !can_kick {
                    return Vec::new();
                }
                self.snapshot.staging_players.retain(|p| p.id != player_id);
                vec![Action::KickPlayer(player_id)]
            }
            Message::CyclePlayerTeam(player_id) => {
                let Some(p) = self.snapshot.staging_players.iter_mut().find(|p| p.id == player_id) else {
                    return Vec::new();
                };
                if !self.snapshot.is_host && !p.is_local {
                    return Vec::new();
                }
                p.team = (p.team % 4) + 1;
                vec![Action::SetPlayerTeam { player_id, team: p.team }]
            }
            Message::CyclePlayerCiv(player_id) => {
                let Some(p) = self.snapshot.staging_players.iter_mut().find(|p| p.id == player_id) else {
                    return Vec::new();
                };
                if !self.snapshot.is_host && !p.is_local {
                    return Vec::new();
                }
                let cur = CIV_OPTIONS.iter().position(|&c| c == p.civ).unwrap_or(0);
                let next = CIV_OPTIONS[(cur + 1) % CIV_OPTIONS.len()].to_owned();
                p.civ = next.clone();
                vec![Action::SetPlayerCiv { player_id, civ: next }]
            }
            Message::CyclePlayerColor(player_id) => {
                let Some(p) = self.snapshot.staging_players.iter_mut().find(|p| p.id == player_id) else {
                    return Vec::new();
                };
                if !self.snapshot.is_host && !p.is_local {
                    return Vec::new();
                }
                p.color_idx = (p.color_idx + 1) % (COLOR_OPTIONS.len() as u8);
                vec![Action::SetPlayerColor { player_id, color_idx: p.color_idx }]
            }
        }
    }

    /// Builds the iced view tree for the active LAN lobby sub-view at logical `size`.
    pub fn view<R: UiRenderer + 'static>(&self, size: Size) -> Element<'_, Message, R> {
        let (sx, sy) = (size.width / DESIGN.width, size.height / DESIGN.height);
        let bg: Element<'_, Message, R> = image(self.assets.background.clone())
            .width(Length::Fill)
            .height(Length::Fill)
            .content_fit(iced_core::ContentFit::Fill)
            .into();

        match self.snapshot.mode {
            ViewMode::Browser => {
                let mut layers: Vec<Element<'_, Message, R>> = vec![bg];
                self.push_browser_layers(&mut layers, size, sx, sy);
                Stack::with_children(layers).width(Length::Fill).height(Length::Fill).into()
            }
            ViewMode::CreateModal => {
                let mut layers: Vec<Element<'_, Message, R>> = vec![bg];
                self.push_browser_layers(&mut layers, size, sx, sy);
                self.push_create_modal_layers(&mut layers, size, sx, sy);
                Stack::with_children(layers).width(Length::Fill).height(Length::Fill).into()
            }
            ViewMode::Staging => {
                let mut layers: Vec<Element<'_, Message, R>> = vec![bg];
                self.push_staging_layers(&mut layers, size, sx, sy);
                Stack::with_children(layers).width(Length::Fill).height(Length::Fill).into()
            }
        }
    }

    fn push_browser_layers<'a, R: UiRenderer + 'static>(
        &'a self,
        layers: &mut Vec<Element<'a, Message, R>>,
        size: Size,
        sx: f32,
        sy: f32,
    ) {
        let font_bold = theme::sans(iced_core::font::Weight::Bold);
        let font_norm = theme::sans(iced_core::font::Weight::Normal);

        // Header banner
        let hdr_rect = theme::scale_rect(RECT_HEADER, size);
        layers.push(place_rect(SkinnedPanel::new(self.assets.gold_panel.clone(), 0.78, false, sx, sy), hdr_rect));
        let header_row = row![
            text("LAN MULTIPLAYER LOBBY").size((24.0 * sy).max(12.0)).font(font_bold).color(TITLE_GOLD),
            Space::new().width(Length::Fill),
            text(self.snapshot.status_banner.clone())
                .size((13.0 * sy).max(10.0))
                .font(font_norm)
                .color(SUBHEADER_COLOR),
        ]
        .align_y(alignment::Vertical::Center)
        .padding([0.0, 18.0 * sx]);
        layers.push(place_rect(
            container(header_row).width(Length::Fill).height(Length::Fill).align_y(alignment::Vertical::Center),
            hdr_rect,
        ));

        // Player name bar
        let player_rect = theme::scale_rect(RECT_PLAYER_BAR, size);
        layers.push(place_rect(SkinnedPanel::new(self.assets.panel.clone(), 0.72, false, sx, sy), player_rect));
        let name_input = text_input("Enter player name...", &self.snapshot.player_name)
            .on_input(Message::PlayerNameChanged)
            .size((14.0 * sy).max(10.0))
            .font(font_norm)
            .padding([5.0 * sy, 8.0 * sx])
            .style(input_style);
        let name_probed: Element<'_, Message, R> =
            ProbeWrap::new("lan_player_name", self.snapshot.player_name.clone(), name_input).into();
        let player_bar = row![
            text("Player Name:").size((14.0 * sy).max(10.0)).font(font_bold).color(Color::WHITE),
            Space::new().width(10.0 * sx),
            container(name_probed).width(Length::Fixed(260.0 * sx)),
            Space::new().width(Length::Fill),
            text(format!("{} game(s) found", self.snapshot.games.len()))
                .size((13.0 * sy).max(10.0))
                .font(font_norm)
                .color(MUTED_TEXT),
        ]
        .align_y(alignment::Vertical::Center)
        .padding([0.0, 18.0 * sx]);
        layers.push(place_rect(
            container(player_bar).width(Length::Fill).height(Length::Fill).align_y(alignment::Vertical::Center),
            player_rect,
        ));

        // Available LAN Games table
        let games_rect = theme::scale_rect(RECT_GAMES_PANEL, size);
        layers.push(place_rect(SkinnedPanel::new(self.assets.panel.clone(), 0.76, true, sx, sy), games_rect));
        let games_content = self.view_games_table(sx, sy, font_bold, font_norm);
        layers.push(place_rect(
            container(games_content).padding([12.0 * sy, 16.0 * sx]).width(Length::Fill).height(Length::Fill),
            games_rect,
        ));

        // Browser Chat panel
        let chat_rect = theme::scale_rect(RECT_BROWSER_CHAT_PANEL, size);
        layers.push(place_rect(SkinnedPanel::new(self.assets.panel.clone(), 0.76, false, sx, sy), chat_rect));
        let chat_content = self.view_chat_panel("LAN Room Chat", sx, sy, font_bold, font_norm);
        layers.push(place_rect(
            container(chat_content).padding([10.0 * sy, 16.0 * sx]).width(Length::Fill).height(Length::Fill),
            chat_rect,
        ));

        // Bottom action buttons
        let btn_skin = scaled_button_skin(&self.assets.button, sy);
        let selected_joinable =
            self.snapshot.selected_game.and_then(|i| self.snapshot.games.get(i)).is_some_and(LanGameRow::is_joinable);

        let bar_rect = theme::scale_rect(RECT_BOTTOM_BAR, size);
        let btn_w = 216.0 * sx;
        let btn_h = bar_rect.height;

        let refresh_btn: Element<'_, Message, R> =
            SkinnedButton::new(btn_skin.clone(), "lan_refresh", "Refresh").on_press(Message::RefreshGames).into();
        let mut join_btn_raw = SkinnedButton::new(btn_skin.clone(), "lan_join", "Join Game");
        if selected_joinable {
            join_btn_raw = join_btn_raw.on_press(Message::JoinSelectedGame);
        }
        let join_btn: Element<'_, Message, R> = join_btn_raw.into();
        let host_btn: Element<'_, Message, R> =
            SkinnedButton::new(btn_skin.clone(), "lan_host", "Host Game").on_press(Message::OpenCreateModal).into();
        let back_btn: Element<'_, Message, R> =
            SkinnedButton::new(btn_skin, "lan_back", "Back").on_press(Message::Back).into();

        let btn_row = row![
            container(refresh_btn).width(Length::Fixed(btn_w)).height(Length::Fixed(btn_h)),
            Space::new().width(Length::Fill),
            container(join_btn).width(Length::Fixed(btn_w)).height(Length::Fixed(btn_h)),
            Space::new().width(Length::Fill),
            container(host_btn).width(Length::Fixed(btn_w)).height(Length::Fixed(btn_h)),
            Space::new().width(Length::Fill),
            container(back_btn).width(Length::Fixed(btn_w)).height(Length::Fixed(btn_h)),
        ]
        .width(Length::Fill)
        .height(Length::Fill);
        layers.push(place_rect(btn_row, bar_rect));
    }

    fn view_games_table<'a, R: UiRenderer + 'static>(
        &'a self,
        sx: f32,
        sy: f32,
        font_bold: Font,
        font_norm: Font,
    ) -> Element<'a, Message, R> {
        let header = container(
            row![
                text("Game Name")
                    .size((13.0 * sy).max(10.0))
                    .font(font_bold)
                    .color(TITLE_GOLD)
                    .width(Length::FillPortion(4)),
                text("Host")
                    .size((13.0 * sy).max(10.0))
                    .font(font_bold)
                    .color(TITLE_GOLD)
                    .width(Length::FillPortion(3)),
                text("Map").size((13.0 * sy).max(10.0)).font(font_bold).color(TITLE_GOLD).width(Length::FillPortion(2)),
                text("Players")
                    .size((13.0 * sy).max(10.0))
                    .font(font_bold)
                    .color(TITLE_GOLD)
                    .width(Length::FillPortion(1)),
                text("Ping")
                    .size((13.0 * sy).max(10.0))
                    .font(font_bold)
                    .color(TITLE_GOLD)
                    .width(Length::FillPortion(1)),
                text("Status")
                    .size((13.0 * sy).max(10.0))
                    .font(font_bold)
                    .color(TITLE_GOLD)
                    .width(Length::FillPortion(2)),
            ]
            .padding([6.0 * sy, 10.0 * sx]),
        )
        .style(|_| container::Style {
            background: Some(HEADER_BG.into()),
            border: Border { color: theme::CONTROL_BORDER_COLOR, width: 1.0, radius: 0.0.into() },
            ..Default::default()
        })
        .width(Length::Fill);

        let mut rows_col = column![].spacing(3.0 * sy).width(Length::Fill);
        if self.snapshot.games.is_empty() {
            rows_col = rows_col.push(
                container(
                    text("No LAN games found. Click Refresh or Host Game.")
                        .size((14.0 * sy).max(10.0))
                        .font(font_norm)
                        .color(MUTED_TEXT),
                )
                .padding([24.0 * sy, 12.0 * sx])
                .width(Length::Fill)
                .align_x(alignment::Horizontal::Center),
            );
        } else {
            for (idx, game) in self.snapshot.games.iter().enumerate() {
                let selected = self.snapshot.selected_game == Some(idx);
                let name_label = if game.has_password { format!("[Lock] {}", game.name) } else { game.name.clone() };
                let row_content = row![
                    text(name_label.clone())
                        .size((13.0 * sy).max(10.0))
                        .font(if selected { font_bold } else { font_norm })
                        .color(Color::WHITE)
                        .width(Length::FillPortion(4)),
                    text(game.host.clone())
                        .size((13.0 * sy).max(10.0))
                        .font(font_norm)
                        .color(SUBHEADER_COLOR)
                        .width(Length::FillPortion(3)),
                    text(game.map_type.clone())
                        .size((13.0 * sy).max(10.0))
                        .font(font_norm)
                        .color(MUTED_TEXT)
                        .width(Length::FillPortion(2)),
                    text(format!("{}/{}", game.players, game.max_players))
                        .size((13.0 * sy).max(10.0))
                        .font(font_norm)
                        .color(Color::WHITE)
                        .width(Length::FillPortion(1)),
                    text(format!("{} ms", game.ping_ms))
                        .size((13.0 * sy).max(10.0))
                        .font(font_norm)
                        .color(MUTED_TEXT)
                        .width(Length::FillPortion(1)),
                    text(game.status.label())
                        .size((13.0 * sy).max(10.0))
                        .font(font_bold)
                        .color(game.status.color())
                        .width(Length::FillPortion(2)),
                ]
                .align_y(alignment::Vertical::Center)
                .padding([5.0 * sy, 10.0 * sx]);

                let alt = idx % 2 == 1;
                let row_btn: Element<'_, Message, R> = button(row_content)
                    .on_press(Message::SelectGame(idx))
                    .width(Length::Fill)
                    .padding(0)
                    .style(move |_, status| {
                        let bg = if selected {
                            ROW_SELECTED_BG
                        } else if matches!(status, button::Status::Hovered | button::Status::Pressed) {
                            ROW_HOVER_BG
                        } else if alt {
                            ROW_ALT_BG
                        } else {
                            Color::TRANSPARENT
                        };
                        button::Style {
                            background: Some(bg.into()),
                            text_color: Color::WHITE,
                            border: Border {
                                color: if selected { TITLE_GOLD } else { Color::TRANSPARENT },
                                width: if selected { 1.0 } else { 0.0 },
                                radius: 0.0.into(),
                            },
                            ..Default::default()
                        }
                    })
                    .into();

                let item: Element<'_, Message, R> = if let Some(&key) = GAME_ROW_KEYS.get(idx) {
                    ProbeWrap::new(key, game.name.clone(), row_btn).into()
                } else {
                    row_btn
                };
                rows_col = rows_col.push(item);
            }
        }

        column![
            text("Available LAN Games").size((15.0 * sy).max(11.0)).font(font_bold).color(SUBHEADER_COLOR),
            Space::new().height(6.0 * sy),
            header,
            Space::new().height(4.0 * sy),
            scrollable(rows_col).width(Length::Fill).height(Length::Fill),
        ]
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
    }

    fn view_chat_panel<'a, R: UiRenderer + 'static>(
        &'a self,
        title: &'static str,
        sx: f32,
        sy: f32,
        font_bold: Font,
        font_norm: Font,
    ) -> Element<'a, Message, R> {
        let mut lines = column![].spacing(3.0 * sy).width(Length::Fill);
        for entry in &self.snapshot.chat {
            let line = if entry.is_system {
                text(format!("* {}", entry.text)).size((13.0 * sy).max(10.0)).font(font_norm).color(SYSTEM_CHAT_COLOR)
            } else {
                text(format!("{}: {}", entry.sender, entry.text))
                    .size((13.0 * sy).max(10.0))
                    .font(font_norm)
                    .color(Color::WHITE)
            };
            lines = lines.push(line);
        }

        let log_box = container(scrollable(lines).width(Length::Fill).height(Length::Fill))
            .padding([6.0 * sy, 8.0 * sx])
            .width(Length::Fill)
            .height(Length::Fill)
            .style(|_| container::Style {
                background: Some(INPUT_BG.into()),
                border: Border { color: theme::CONTROL_BORDER_COLOR, width: 1.0, radius: 0.0.into() },
                ..Default::default()
            });

        let chat_edit = text_input("Type a chat message...", &self.chat_input)
            .on_input(Message::ChatInputChanged)
            .on_submit(Message::SendChat)
            .size((13.0 * sy).max(10.0))
            .font(font_norm)
            .padding([5.0 * sy, 8.0 * sx])
            .style(input_style);
        let chat_edit_probed: Element<'_, Message, R> =
            ProbeWrap::new("lan_chat_input", self.chat_input.clone(), chat_edit).into();

        let send_btn: Element<'_, Message, R> =
            FlatButton::new(theme::flat_button_skin(0.65, (13.0 * sy).max(10.0)), "lan_chat_send", "Send")
                .on_press(Message::SendChat)
                .into();

        let input_row = row![
            container(chat_edit_probed).width(Length::Fill).height(Length::Fixed(30.0 * sy)),
            Space::new().width(8.0 * sx),
            container(send_btn).width(Length::Fixed(96.0 * sx)).height(Length::Fixed(30.0 * sy)),
        ]
        .align_y(alignment::Vertical::Center);

        column![
            text(title).size((14.0 * sy).max(10.0)).font(font_bold).color(SUBHEADER_COLOR),
            Space::new().height(4.0 * sy),
            log_box,
            Space::new().height(6.0 * sy),
            input_row,
        ]
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
    }

    fn push_create_modal_layers<'a, R: UiRenderer + 'static>(
        &'a self,
        layers: &mut Vec<Element<'a, Message, R>>,
        size: Size,
        sx: f32,
        sy: f32,
    ) {
        let font_bold = theme::sans(iced_core::font::Weight::Bold);
        let font_norm = theme::sans(iced_core::font::Weight::Normal);

        // Dimmed backdrop
        layers.push(
            container(Space::new().width(Length::Fill).height(Length::Fill))
                .width(Length::Fill)
                .height(Length::Fill)
                .style(|_| container::Style { background: Some(MODAL_BACKDROP.into()), ..Default::default() })
                .into(),
        );

        let modal_rect = theme::scale_rect(RECT_MODAL, size);
        layers.push(place_rect(SkinnedPanel::new(self.assets.gold_panel.clone(), 0.92, true, sx, sy), modal_rect));

        let game_name_input = text_input("Game name...", &self.create_form.game_name)
            .on_input(Message::CreateGameNameChanged)
            .on_submit(Message::ConfirmCreateGame)
            .size((14.0 * sy).max(10.0))
            .font(font_norm)
            .padding([6.0 * sy, 8.0 * sx])
            .style(input_style);
        let game_name_probed: Element<'_, Message, R> =
            ProbeWrap::new("lan_create_name", self.create_form.game_name.clone(), game_name_input).into();

        let password_input = text_input("Optional password...", &self.create_form.password)
            .on_input(Message::CreatePasswordChanged)
            .size((14.0 * sy).max(10.0))
            .font(font_norm)
            .padding([6.0 * sy, 8.0 * sx])
            .style(input_style);
        let password_probed: Element<'_, Message, R> =
            ProbeWrap::new("lan_create_password", self.create_form.password.clone(), password_input).into();

        let mut combo_skin = self.assets.controls.combo.clone();
        combo_skin.text_size = (14.0 * sy).max(10.0);

        let max_players_combo: Element<'_, Message, R> = SkinnedCombo::new(
            combo_skin.clone(),
            "lan_create_max_players",
            MAX_PLAYER_OPTIONS.iter().map(|s| (*s).to_owned()).collect(),
            self.create_form.max_players_idx,
            Message::CreateMaxPlayersSelected,
        )
        .into();

        let map_type_combo: Element<'_, Message, R> = SkinnedCombo::new(
            combo_skin,
            "lan_create_map_type",
            MAP_TYPE_OPTIONS.iter().map(|s| (*s).to_owned()).collect(),
            self.create_form.map_type_idx,
            Message::CreateMapTypeSelected,
        )
        .into();

        let flat_skin = theme::flat_button_skin(0.70, (15.0 * sy).max(11.0));
        let mut create_btn = FlatButton::new(flat_skin.clone(), "lan_create_confirm", "Create");
        if !self.create_form.game_name.trim().is_empty() {
            create_btn = create_btn.on_press(Message::ConfirmCreateGame);
        }
        let cancel_btn = FlatButton::new(flat_skin, "lan_create_cancel", "Cancel").on_press(Message::CancelCreateGame);

        let field_h = 32.0 * sy;
        let label_w = 150.0 * sx;

        let body = column![
            container(text("HOST LAN GAME").size((22.0 * sy).max(12.0)).font(font_bold).color(TITLE_GOLD))
                .width(Length::Fill)
                .align_x(alignment::Horizontal::Center),
            Space::new().height(18.0 * sy),
            row![
                text("Game Name:")
                    .size((14.0 * sy).max(10.0))
                    .font(font_bold)
                    .color(Color::WHITE)
                    .width(Length::Fixed(label_w)),
                container(game_name_probed).width(Length::Fill).height(Length::Fixed(field_h)),
            ]
            .align_y(alignment::Vertical::Center),
            Space::new().height(12.0 * sy),
            row![
                text("Password (opt):")
                    .size((14.0 * sy).max(10.0))
                    .font(font_bold)
                    .color(Color::WHITE)
                    .width(Length::Fixed(label_w)),
                container(password_probed).width(Length::Fill).height(Length::Fixed(field_h)),
            ]
            .align_y(alignment::Vertical::Center),
            Space::new().height(12.0 * sy),
            row![
                text("Max Players:")
                    .size((14.0 * sy).max(10.0))
                    .font(font_bold)
                    .color(Color::WHITE)
                    .width(Length::Fixed(label_w)),
                container(max_players_combo).width(Length::Fill).height(Length::Fixed(field_h)),
            ]
            .align_y(alignment::Vertical::Center),
            Space::new().height(12.0 * sy),
            row![
                text("Map / Game Type:")
                    .size((14.0 * sy).max(10.0))
                    .font(font_bold)
                    .color(Color::WHITE)
                    .width(Length::Fixed(label_w)),
                container(map_type_combo).width(Length::Fill).height(Length::Fixed(field_h)),
            ]
            .align_y(alignment::Vertical::Center),
            Space::new().height(Length::Fill),
            row![
                Space::new().width(Length::Fill),
                container(create_btn).width(Length::Fixed(140.0 * sx)).height(Length::Fixed(36.0 * sy)),
                Space::new().width(20.0 * sx),
                container(cancel_btn).width(Length::Fixed(140.0 * sx)).height(Length::Fixed(36.0 * sy)),
                Space::new().width(Length::Fill),
            ]
            .align_y(alignment::Vertical::Center),
        ]
        .padding([24.0 * sy, 28.0 * sx])
        .width(Length::Fill)
        .height(Length::Fill);

        layers.push(place_rect(body, modal_rect));
    }

    fn push_staging_layers<'a, R: UiRenderer + 'static>(
        &'a self,
        layers: &mut Vec<Element<'a, Message, R>>,
        size: Size,
        sx: f32,
        sy: f32,
    ) {
        let font_bold = theme::sans(iced_core::font::Weight::Bold);
        let font_norm = theme::sans(iced_core::font::Weight::Normal);

        // Header banner
        let hdr_rect = theme::scale_rect(RECT_HEADER, size);
        layers.push(place_rect(SkinnedPanel::new(self.assets.gold_panel.clone(), 0.78, false, sx, sy), hdr_rect));
        let role_badge = if self.snapshot.is_host { "HOST" } else { "CLIENT" };
        let header_row = row![
            text(format!("STAGING ROOM - {}", self.snapshot.game_settings.game_name))
                .size((22.0 * sy).max(12.0))
                .font(font_bold)
                .color(TITLE_GOLD),
            Space::new().width(Length::Fill),
            text(role_badge).size((14.0 * sy).max(10.0)).font(font_bold).color(STATUS_OPEN_COLOR),
        ]
        .align_y(alignment::Vertical::Center)
        .padding([0.0, 18.0 * sx]);
        layers.push(place_rect(
            container(header_row).width(Length::Fill).height(Length::Fill).align_y(alignment::Vertical::Center),
            hdr_rect,
        ));

        // Player Roster Panel
        let roster_rect = theme::scale_rect(RECT_STAGING_ROSTER, size);
        layers.push(place_rect(SkinnedPanel::new(self.assets.panel.clone(), 0.78, true, sx, sy), roster_rect));
        let roster_content = self.view_staging_roster(sx, sy, font_bold, font_norm);
        layers.push(place_rect(
            container(roster_content).padding([12.0 * sy, 14.0 * sx]).width(Length::Fill).height(Length::Fill),
            roster_rect,
        ));

        // Game Settings Summary Panel
        let settings_rect = theme::scale_rect(RECT_STAGING_SETTINGS, size);
        layers.push(place_rect(SkinnedPanel::new(self.assets.panel.clone(), 0.78, false, sx, sy), settings_rect));
        let settings_content = self.view_settings_summary(sx, sy, font_bold, font_norm);
        layers.push(place_rect(
            container(settings_content).padding([12.0 * sy, 14.0 * sx]).width(Length::Fill).height(Length::Fill),
            settings_rect,
        ));

        // Staging Chat Panel
        let chat_rect = theme::scale_rect(RECT_STAGING_CHAT, size);
        layers.push(place_rect(SkinnedPanel::new(self.assets.panel.clone(), 0.76, false, sx, sy), chat_rect));
        let chat_content = self.view_chat_panel("Game Staging Chat", sx, sy, font_bold, font_norm);
        layers.push(place_rect(
            container(chat_content).padding([10.0 * sy, 16.0 * sx]).width(Length::Fill).height(Length::Fill),
            chat_rect,
        ));

        // Bottom action bar
        let bar_rect = theme::scale_rect(RECT_BOTTOM_BAR, size);
        let btn_skin = scaled_button_skin(&self.assets.button, sy);
        let btn_w = 240.0 * sx;
        let btn_h = bar_rect.height;

        let primary_btn: Element<'_, Message, R> = if self.snapshot.is_host {
            let mut b = SkinnedButton::new(btn_skin.clone(), "lan_launch", "Launch Game");
            if self.snapshot.all_players_ready() {
                b = b.on_press(Message::LaunchGame);
            }
            b.into()
        } else {
            let label = if self.snapshot.is_ready { "Not Ready" } else { "Ready" };
            SkinnedButton::new(btn_skin.clone(), "lan_ready", label).on_press(Message::ToggleReady).into()
        };

        let leave_btn: Element<'_, Message, R> =
            SkinnedButton::new(btn_skin, "lan_leave", "Leave").on_press(Message::LeaveGame).into();

        let btn_row = row![
            Space::new().width(Length::Fill),
            container(primary_btn).width(Length::Fixed(btn_w)).height(Length::Fixed(btn_h)),
            Space::new().width(36.0 * sx),
            container(leave_btn).width(Length::Fixed(btn_w)).height(Length::Fixed(btn_h)),
            Space::new().width(Length::Fill),
        ]
        .width(Length::Fill)
        .height(Length::Fill);
        layers.push(place_rect(btn_row, bar_rect));
    }

    fn view_staging_roster<'a, R: UiRenderer + 'static>(
        &'a self,
        sx: f32,
        sy: f32,
        font_bold: Font,
        font_norm: Font,
    ) -> Element<'a, Message, R> {
        let header = container(
            row![
                text("#").size((12.0 * sy).max(10.0)).font(font_bold).color(TITLE_GOLD).width(Length::Fixed(24.0 * sx)),
                text("Player")
                    .size((12.0 * sy).max(10.0))
                    .font(font_bold)
                    .color(TITLE_GOLD)
                    .width(Length::FillPortion(3)),
                text("Team")
                    .size((12.0 * sy).max(10.0))
                    .font(font_bold)
                    .color(TITLE_GOLD)
                    .width(Length::Fixed(66.0 * sx)),
                text("Civilization")
                    .size((12.0 * sy).max(10.0))
                    .font(font_bold)
                    .color(TITLE_GOLD)
                    .width(Length::FillPortion(3)),
                text("Color")
                    .size((12.0 * sy).max(10.0))
                    .font(font_bold)
                    .color(TITLE_GOLD)
                    .width(Length::Fixed(64.0 * sx)),
                text("Ready?")
                    .size((12.0 * sy).max(10.0))
                    .font(font_bold)
                    .color(TITLE_GOLD)
                    .width(Length::Fixed(62.0 * sx)),
                text("").size((12.0 * sy).max(10.0)).font(font_bold).color(TITLE_GOLD).width(Length::Fixed(56.0 * sx)),
            ]
            .spacing(6.0 * sx)
            .padding([5.0 * sy, 8.0 * sx]),
        )
        .style(|_| container::Style {
            background: Some(HEADER_BG.into()),
            border: Border { color: theme::CONTROL_BORDER_COLOR, width: 1.0, radius: 0.0.into() },
            ..Default::default()
        })
        .width(Length::Fill);

        let small_flat = theme::flat_button_skin(0.55, (12.0 * sy).max(9.0));
        let mut check_skin = self.assets.controls.checkbox.clone();
        check_skin.text_size = (12.0 * sy).max(9.0);
        check_skin.icon_size = (16.0 * sy).max(12.0);

        let mut rows_col = column![].spacing(5.0 * sy).width(Length::Fill);
        for (idx, p) in self.snapshot.staging_players.iter().take(MAX_STAGING_SLOTS).enumerate() {
            let can_edit = self.snapshot.is_host || p.is_local;
            let row_h = 28.0 * sy;
            let name_display = if p.is_host { format!("{} (Host)", p.name) } else { p.name.clone() };

            let mut team_btn = FlatButton::new(small_flat.clone(), SLOT_TEAM_KEYS[idx], format!("T{}", p.team));
            if can_edit {
                team_btn = team_btn.on_press(Message::CyclePlayerTeam(p.id));
            }

            let mut civ_btn = FlatButton::new(small_flat.clone(), SLOT_CIV_KEYS[idx], p.civ.clone());
            if can_edit {
                civ_btn = civ_btn.on_press(Message::CyclePlayerCiv(p.id));
            }

            let (color_name, color_rgb) = COLOR_OPTIONS.get(p.color_idx as usize).copied().unwrap_or(COLOR_OPTIONS[0]);
            let mut color_skin = small_flat.clone();
            color_skin.background = Color::from_rgba(color_rgb.r, color_rgb.g, color_rgb.b, 0.72);
            color_skin.pressed_background = color_rgb;
            let mut color_btn = FlatButton::new(color_skin, SLOT_COLOR_KEYS[idx], color_name);
            if can_edit {
                color_btn = color_btn.on_press(Message::CyclePlayerColor(p.id));
            }

            let mut ready_toggle = SkinnedToggle::new(
                check_skin.clone(),
                SLOT_READY_KEYS[idx],
                if p.is_host { "Host" } else { "" },
                p.is_host || p.ready,
            );
            if p.is_local && !p.is_host {
                ready_toggle = ready_toggle.on_press(Message::ToggleReady);
            }

            let kick_cell: Element<'_, Message, R> = if self.snapshot.is_host && !p.is_host {
                FlatButton::new(small_flat.clone(), SLOT_KICK_KEYS[idx], "Kick")
                    .on_press(Message::KickPlayer(p.id))
                    .into()
            } else {
                Space::new().width(Length::Fill).height(Length::Fill).into()
            };

            let player_row = container(
                row![
                    text(format!("{}", p.slot + 1))
                        .size((13.0 * sy).max(10.0))
                        .font(font_bold)
                        .color(MUTED_TEXT)
                        .width(Length::Fixed(24.0 * sx)),
                    text(name_display)
                        .size((13.0 * sy).max(10.0))
                        .font(if p.is_local { font_bold } else { font_norm })
                        .color(if p.is_local { TITLE_GOLD } else { Color::WHITE })
                        .width(Length::FillPortion(3)),
                    container(team_btn).width(Length::Fixed(66.0 * sx)).height(Length::Fixed(row_h)),
                    container(civ_btn).width(Length::FillPortion(3)).height(Length::Fixed(row_h)),
                    container(color_btn).width(Length::Fixed(64.0 * sx)).height(Length::Fixed(row_h)),
                    container(ready_toggle).width(Length::Fixed(62.0 * sx)).height(Length::Fixed(row_h)),
                    container(kick_cell).width(Length::Fixed(56.0 * sx)).height(Length::Fixed(row_h)),
                ]
                .spacing(6.0 * sx)
                .align_y(alignment::Vertical::Center)
                .padding([3.0 * sy, 8.0 * sx]),
            )
            .style(move |_| container::Style {
                background: Some((if idx % 2 == 1 { ROW_ALT_BG } else { Color::TRANSPARENT }).into()),
                ..Default::default()
            })
            .width(Length::Fill);

            rows_col = rows_col.push(player_row);
        }

        column![
            text("Player Roster").size((15.0 * sy).max(11.0)).font(font_bold).color(SUBHEADER_COLOR),
            Space::new().height(6.0 * sy),
            header,
            Space::new().height(4.0 * sy),
            scrollable(rows_col).width(Length::Fill).height(Length::Fill),
        ]
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
    }

    fn view_settings_summary<'a, R: UiRenderer + 'static>(
        &'a self,
        sx: f32,
        sy: f32,
        font_bold: Font,
        font_norm: Font,
    ) -> Element<'a, Message, R> {
        let g = &self.snapshot.game_settings;
        let (ready, total) = self.snapshot.ready_counts();
        let entries = [
            ("Game", g.game_name.clone()),
            ("Map Type", g.map_type.clone()),
            ("Map Size", g.map_size.clone()),
            ("Start Epoch", g.starting_epoch.clone()),
            ("End Epoch", g.ending_epoch.clone()),
            ("Resources", g.resources.clone()),
            ("Max Players", g.max_players.to_string()),
            ("Players Ready", format!("{ready} / {total}")),
        ];

        let mut col = column![
            text("Game Settings").size((15.0 * sy).max(11.0)).font(font_bold).color(TITLE_GOLD),
            Space::new().height(10.0 * sy),
        ]
        .spacing(8.0 * sy)
        .width(Length::Fill);

        for (label, value) in entries {
            col = col.push(
                row![
                    text(format!("{label}:"))
                        .size((13.0 * sy).max(10.0))
                        .font(font_bold)
                        .color(SUBHEADER_COLOR)
                        .width(Length::Fixed(104.0 * sx)),
                    text(value).size((13.0 * sy).max(10.0)).font(font_norm).color(Color::WHITE),
                ]
                .align_y(alignment::Vertical::Center),
            );
        }

        col.into()
    }
}

fn scaled_button_skin(skin: &ButtonSkin, sy: f32) -> ButtonSkin {
    let mut s = skin.clone();
    s.text_size = (18.0 * sy).max(11.0);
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
#[path = "lan_lobby_tests.rs"]
mod tests;
