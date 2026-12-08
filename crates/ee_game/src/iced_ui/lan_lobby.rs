//! The LAN lobby in iced (phase 2 item 4, `docs/progress/iced-migration-plan.md`), on the lobby's own LAN logic
//! (`ee_won_lobby::lanview`, read and driven by `won/live.rs`):
//! - **the browser**: this player's LAN name, the games LAN discovery found (name, players, password, status),
//!   Refresh / Join Game / Host Game / Back;
//! - **the host form**: the game's name and an optional password (the create-game dialog's fields on the LAN);
//! - **the password prompt**: a game with a password asks for it before the join;
//! - **the game room** (when the staging screen `ui_iced.won_staging` is off): the players (team, colour, ready,
//!   kick for the host), the game's options, the room's chat, Ready / Start Game, Leave / Dissolve Game.
//!
//! Every text comes from the lobby's resource files ([`Texts`], by the old GUI's ids). The screen changes nothing
//! itself: its [`Action`]s are the lobby's actions, and the next snapshot shows their outcome. Behind
//! `config.yaml` `ui_iced.lan_lobby` (default off).

use ee_iced::{Element, ProbeWrap, UiRenderer};
use ee_won_lobby::lanview::{ClientId, GameKey};
use iced_core::{alignment, Border, Color, Font, Length, Size};
use iced_widget::{button, column, container, image, row, scrollable, text, text_input, Space};

use super::theme::{self, DESIGN};
use super::won::skin::{
    self, place_design, EtchedSeparator, NineSlicePanel, SunkenFrame3D, WonButton, WonCheck, WonCombo, WonSkinAssets,
    WonSpriteButton,
};

/// The form id iced claims for the LAN lobby.
pub const FORM_LAN_LOBBY: u32 = 30;

/// Game rows with a probe key.
pub const MAX_PROBED_GAMES: usize = 16;
/// The game's player slots.
pub const MAX_STAGING_SLOTS: usize = 8;
/// The longest LAN name (the lobby's name dialog's).
pub const MAX_NAME: usize = 24;
/// The longest game name and password the create form takes.
pub const MAX_GAME_NAME: usize = 32;
pub const MAX_PASSWORD: usize = 24;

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

const TEAM_CHAT_COLOR: Color = Color::from_rgb8(0xB0, 0xB0, 0xFF);
const WHISPER_COLOR: Color = Color::from_rgb8(0x90, 0xFF, 0x90);
const STATUS_OPEN_COLOR: Color = Color::from_rgb8(110, 225, 130);
const STATUS_PROGRESS_COLOR: Color = Color::from_rgb8(235, 175, 70);
const STATUS_FULL_COLOR: Color = Color::from_rgb8(220, 95, 95);
const ROW_SELECTED_BG: Color = skin::HILIGHT_BG;
const ROW_HOVER_BG: Color = Color::from_rgba(0.19, 0.42, 0.77, 0.45);
const INPUT_BG: Color = Color::from_rgba(0.0, 0.0, 0.0, 0.55);

/// Fallback staging sub-rects (when `LanLobby` shows its built-in staging view without `WonStaging`).
const RECT_STAGING_CHAT_INPUT: [f32; 4] = [15.0, 322.0, 434.0, 348.0];
const RECT_STAGING_CHAT_TEAM: [f32; 4] = [440.0, 322.0, 526.0, 348.0];
const RECT_STAGING_CHAT_SEND: [f32; 4] = [530.0, 322.0, 586.0, 348.0];
const RECT_STAGING_SETTINGS: [f32; 4] = [25.0, 394.0, 560.0, 672.0];
const RECT_STAGING_ROSTER: [f32; 4] = [574.0, 394.0, 998.0, 672.0];

/// The lobby's texts the screen shows, from its resource files (`ee_won_lobby::lobbystrings`, the old GUI's ids:
/// `resource.name`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Texts {
    /// `LobbyGlobal.Lan`, `.DirectConnect`, `.Game`, `.Options`, `.Help`, `RootScreen.Logout`
    pub title: String,
    pub direct_connect: String,
    pub game_tab: String,
    pub options_tab: String,
    pub help_tab: String,
    pub logout: String,
    /// `LobbyGlobal.Name`
    pub name: String,
    /// `ServerListCtrl.ListSummary` ("Games: <s1> (<s2>)")
    pub list_summary: String,
    /// `ServerListCtrl.IconName`, `.SkillName`, `.GameName`, `.Players`, `GameOptionsCtrl.StartingEpoch`, `.MapType`
    pub icon_name: String,
    pub skill_name: String,
    pub game_name: String,
    pub starting_epoch: String,
    pub map_type: String,
    pub players: String,
    /// `GameBrowserCtrl.StatusTitle`
    pub status: String,
    /// `CreateGameDialog.Open`, `LobbyGameStatus.GameFull`, `.GameInProgress`
    pub status_open: String,
    pub status_full: String,
    pub status_in_progress: String,
    /// `LobbyGlobal.PasswordProtect`
    pub password_protect: String,
    /// `LobbyGlobal.Refresh`, `ServerListCtrl.RefreshList`, `.JoinGame`, `.HostGame`, `LobbyGlobal.Back`
    pub refresh: String,
    pub refresh_list: String,
    pub join_game: String,
    pub host_game: String,
    pub back: String,
    /// `CreateGameDialog.Title`, `.GameName`, `.SkillLevel`, `.OpenToPublic`, `.CreateGame`
    pub create_title: String,
    pub create_game_name: String,
    pub skill_level: String,
    pub open_to_public: String,
    pub create_game: String,
    /// `LobbyGlobal.Password`, `.OK`, `.Cancel`
    pub password: String,
    pub ok: String,
    pub cancel: String,
    /// `PasswordDialog.Title`
    pub password_title: String,
    /// `GameStagingCtrl.Game`, `.PlayerOptions`, `.GameOptions`, `.LobbyChat`, `.TeamChat`
    pub game_prefix: String,
    pub player_options: String,
    pub game_options: String,
    pub lobby_chat: String,
    pub team_chat: String,
    /// `PlayerOptionsCtrl.PlayersHeading`, `.TeamHeading`
    pub players_heading: String,
    pub team_heading: String,
    /// `PlayerOptionsCtrl.TeamCombo1..`: the teams' names (the first is "no team")
    pub teams: Vec<String>,
    /// `GameStagingCtrl.Ready`, `.NotReady`, `.StartGame`, `.LeaveGame`, `.DissolveGame`
    pub ready: String,
    pub not_ready: String,
    pub start_game: String,
    pub leave_game: String,
    pub dissolve_game: String,
    /// `GameUserListCtrl.Kick`
    pub kick: String,
    /// `ChatCtrl.Send`
    pub send: String,
}

impl Texts {
    /// The texts from a lookup by resource and name (`None`: no such text; it shows its id).
    pub fn read(lookup: impl Fn(&str, &str) -> Option<String>) -> Texts {
        let get = |r: &str, n: &str| lookup(r, n).unwrap_or_else(|| format!("{r}.{n}"));
        let teams = (1..=8).map_while(|n| lookup("PlayerOptionsCtrl", &format!("TeamCombo{n}"))).collect();
        Texts {
            title: get("LobbyGlobal", "Lan"),
            direct_connect: get("LobbyGlobal", "DirectConnect"),
            game_tab: get("LobbyGlobal", "Game"),
            options_tab: get("LobbyGlobal", "Options"),
            help_tab: get("LobbyGlobal", "Help"),
            logout: get("RootScreen", "Logout"),
            name: get("LobbyGlobal", "Name"),
            list_summary: get("ServerListCtrl", "ListSummary"),
            icon_name: get("ServerListCtrl", "IconName"),
            skill_name: get("ServerListCtrl", "SkillName"),
            game_name: get("ServerListCtrl", "GameName"),
            starting_epoch: get("GameOptionsCtrl", "StartingEpoch"),
            map_type: get("GameOptionsCtrl", "MapType"),
            players: get("ServerListCtrl", "Players"),
            status: get("GameBrowserCtrl", "StatusTitle"),
            status_open: get("CreateGameDialog", "Open"),
            status_full: get("LobbyGameStatus", "GameFull"),
            status_in_progress: get("LobbyGameStatus", "GameInProgress"),
            password_protect: get("LobbyGlobal", "PasswordProtect"),
            refresh: get("LobbyGlobal", "Refresh"),
            refresh_list: get("ServerListCtrl", "RefreshList"),
            join_game: get("ServerListCtrl", "JoinGame"),
            host_game: get("ServerListCtrl", "HostGame"),
            back: get("LobbyGlobal", "Back"),
            create_title: get("CreateGameDialog", "Title"),
            create_game_name: get("CreateGameDialog", "GameName"),
            skill_level: get("CreateGameDialog", "SkillLevel"),
            open_to_public: get("CreateGameDialog", "OpenToPublic"),
            create_game: get("CreateGameDialog", "CreateGame"),
            password: get("LobbyGlobal", "Password"),
            ok: get("LobbyGlobal", "OK"),
            cancel: get("LobbyGlobal", "Cancel"),
            password_title: get("PasswordDialog", "Title"),
            game_prefix: get("LobbyGlobal", "Game"),
            player_options: get("GameStagingCtrl", "PlayerOptions"),
            game_options: get("GameStagingCtrl", "GameOptions"),
            lobby_chat: get("GameStagingCtrl", "LobbyChat"),
            team_chat: get("GameStagingCtrl", "TeamChat"),
            players_heading: get("PlayerOptionsCtrl", "PlayersHeading"),
            team_heading: get("PlayerOptionsCtrl", "TeamHeading"),
            teams,
            ready: get("GameStagingCtrl", "Ready"),
            not_ready: get("GameStagingCtrl", "NotReady"),
            start_game: get("GameStagingCtrl", "StartGame"),
            leave_game: get("GameStagingCtrl", "LeaveGame"),
            dissolve_game: get("GameStagingCtrl", "DissolveGame"),
            kick: get("GameUserListCtrl", "Kick"),
            send: get("ChatCtrl", "Send"),
        }
    }

    /// Team `team`'s name (its number when the texts have none).
    pub fn team(&self, team: u8) -> String {
        self.teams.get(team as usize).cloned().unwrap_or_else(|| team.to_string())
    }

    /// The number of teams a slot cycles through (at least two: none and one).
    pub fn team_count(&self) -> u8 {
        (self.teams.len() as u8).max(2)
    }
}

/// The screen's view.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ViewMode {
    #[default]
    Browser,
    CreateModal,
    PasswordPrompt,
    Staging,
}

/// A listed game's status.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum GameStatus {
    #[default]
    Open,
    InProgress,
    Full,
}

impl GameStatus {
    pub fn label(self, t: &Texts) -> &str {
        match self {
            GameStatus::Open => &t.status_open,
            GameStatus::InProgress => &t.status_in_progress,
            GameStatus::Full => &t.status_full,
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

/// One game LAN discovery found.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LanGameRow {
    pub key: GameKey,
    pub name: String,
    pub players: u16,
    pub max_players: u16,
    pub has_password: bool,
    pub in_progress: bool,
    /// the lobby lets this player join it
    pub joinable: bool,
}

impl LanGameRow {
    pub fn status(&self) -> GameStatus {
        if self.in_progress {
            GameStatus::InProgress
        } else if !self.joinable {
            GameStatus::Full
        } else {
            GameStatus::Open
        }
    }
}

/// One player of the game room (a client with its slot).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StagingPlayer {
    pub id: ClientId,
    /// its slot (None: none yet)
    pub slot: Option<u8>,
    pub name: String,
    pub team: u8,
    pub color: u8,
    /// the colour's red, green and blue
    pub color_rgb: [u8; 3],
    pub ready: bool,
    pub is_host: bool,
    pub is_local: bool,
}

/// One line of the room's chat.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ChatEntry {
    pub sender: String,
    pub text: String,
    pub team: bool,
    pub whisper: bool,
}

/// The room's options as label and value, in the lobby's words (the host reads them).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct GameSettingsSummary {
    pub game_name: String,
    pub lines: Vec<(String, String)>,
}

/// What the screen reads from the lobby (UI thread).
pub trait LanLobbyHost {
    fn texts(&mut self) -> Texts;
    fn player_name(&mut self) -> String;
    fn games(&mut self) -> Vec<LanGameRow>;
    fn in_staging(&mut self) -> bool;
    fn is_host(&mut self) -> bool;
    fn is_ready(&mut self) -> bool;
    fn staging_players(&mut self) -> Vec<StagingPlayer>;
    fn chat_log(&mut self) -> Vec<ChatEntry>;
    fn game_settings(&mut self) -> GameSettingsSummary;
}

/// The lobby's state as the screen shows it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Snapshot {
    pub mode: ViewMode,
    pub texts: Texts,
    pub player_name: String,
    pub games: Vec<LanGameRow>,
    pub selected_game: Option<GameKey>,
    pub chat: Vec<ChatEntry>,
    pub staging_players: Vec<StagingPlayer>,
    pub game_settings: GameSettingsSummary,
    pub is_host: bool,
    pub is_ready: bool,
}

impl Snapshot {
    pub fn read(host: &mut impl LanLobbyHost) -> Snapshot {
        let in_staging = host.in_staging();
        let games = host.games();
        Snapshot {
            mode: if in_staging { ViewMode::Staging } else { ViewMode::Browser },
            texts: host.texts(),
            player_name: host.player_name(),
            selected_game: games.first().map(|g| g.key),
            games,
            chat: host.chat_log(),
            staging_players: host.staging_players(),
            game_settings: host.game_settings(),
            is_host: host.is_host(),
            is_ready: host.is_ready(),
        }
    }

    /// The selected game's row.
    pub fn selected(&self) -> Option<&LanGameRow> {
        let key = self.selected_game?;
        self.games.iter().find(|g| g.key == key)
    }

    /// Every player but the host is ready (and there is one).
    pub fn all_players_ready(&self) -> bool {
        !self.staging_players.is_empty() && self.staging_players.iter().all(|p| p.is_host || p.ready)
    }

    /// `(ready, players)`.
    pub fn ready_counts(&self) -> (usize, usize) {
        let ready = self.staging_players.iter().filter(|p| p.is_host || p.ready).count();
        (ready, self.staging_players.len())
    }
}

/// The widgets' messages.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Message {
    PlayerNameChanged(String),
    SelectGame(GameKey),
    RefreshGames,
    JoinSelectedGame,
    OpenCreateModal,
    Back,
    JoinPasswordChanged(String),
    ConfirmJoin,
    CancelJoin,
    CreateGameNameChanged(String),
    CreatePasswordChanged(String),
    ConfirmCreateGame,
    CancelCreateGame,
    ChatInputChanged(String),
    ToggleTeamChat,
    SendChat,
    ToggleReady,
    LaunchGame,
    LeaveGame,
    KickPlayer(ClientId),
    CyclePlayerTeam(u8),
    CyclePlayerColor(u8),
}

/// The lobby's actions the screen asks for (run on the UI thread, `won/live.rs`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    SetPlayerName(String),
    RefreshGames,
    JoinGame {
        key: GameKey,
        password: String,
    },
    HostGame {
        name: String,
        password: String,
    },
    SendChat {
        text: String,
        team: bool,
    },
    /// a player's Ready (it toggles)
    ToggleReady,
    /// the host's Start Game
    LaunchGame,
    LeaveGame,
    KickPlayer(ClientId),
    SetSlotTeam {
        slot: u8,
        team: u8,
    },
    SetSlotColor {
        slot: u8,
        color: u8,
    },
    ExitLobby,
}

/// The screen's pictures.
#[derive(Clone)]
pub struct Assets {
    won: WonSkinAssets,
}

impl Assets {
    #[cfg(test)]
    pub(crate) fn synthetic() -> Assets {
        Assets { won: WonSkinAssets::synthetic() }
    }

    pub fn load() -> Result<Assets, String> {
        Ok(Assets { won: WonSkinAssets::load()? })
    }
}

/// The create form's fields.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CreateGameForm {
    pub game_name: String,
    pub password: String,
}

/// The LAN lobby screen (graphics thread).
pub struct LanLobbyScreen {
    assets: Assets,
    snapshot: Snapshot,
    chat_input: String,
    team_chat: bool,
    create_form: CreateGameForm,
    join_password: String,
}

impl LanLobbyScreen {
    pub fn new(assets: Assets, snapshot: Snapshot) -> Self {
        let create_form = CreateGameForm { game_name: snapshot.player_name.clone(), password: String::new() };
        LanLobbyScreen {
            assets,
            snapshot,
            chat_input: String::new(),
            team_chat: false,
            create_form,
            join_password: String::new(),
        }
    }

    /// A new snapshot on (re)open.
    pub fn set_snapshot(&mut self, snapshot: Snapshot) {
        self.snapshot = snapshot;
        self.chat_input.clear();
    }

    /// A changed snapshot: the open form and the selection stay while the lobby is still on its browser, and the
    /// name field keeps what is typed.
    pub fn refresh_snapshot(&mut self, mut snapshot: Snapshot) {
        let local_modal = matches!(self.snapshot.mode, ViewMode::CreateModal | ViewMode::PasswordPrompt);
        if local_modal && snapshot.mode == ViewMode::Browser {
            snapshot.mode = self.snapshot.mode;
        }
        if let Some(key) = self.snapshot.selected_game {
            if snapshot.games.iter().any(|g| g.key == key) {
                snapshot.selected_game = Some(key);
            }
        }
        // the name field is this screen's while it is open (the lobby keeps no empty name, so a field being
        // retyped would come back with its last letter)
        snapshot.player_name = std::mem::take(&mut self.snapshot.player_name);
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

    pub fn join_password(&self) -> &str {
        &self.join_password
    }

    pub fn team_chat(&self) -> bool {
        self.team_chat
    }

    /// One widget message: the screen's own state changes, and the lobby's actions it asks for.
    pub fn update(&mut self, msg: Message) -> Vec<Action> {
        match msg {
            Message::PlayerNameChanged(name) => {
                let name: String = name.chars().take(MAX_NAME).collect();
                self.snapshot.player_name = name.clone();
                vec![Action::SetPlayerName(name)]
            }
            Message::SelectGame(key) => {
                if self.snapshot.games.iter().any(|g| g.key == key) {
                    self.snapshot.selected_game = Some(key);
                }
                Vec::new()
            }
            Message::RefreshGames => vec![Action::RefreshGames],
            Message::JoinSelectedGame => {
                let Some(game) = self.snapshot.selected().filter(|g| g.joinable) else { return Vec::new() };
                if game.has_password {
                    self.join_password.clear();
                    self.snapshot.mode = ViewMode::PasswordPrompt;
                    return Vec::new();
                }
                vec![Action::JoinGame { key: game.key, password: String::new() }]
            }
            Message::JoinPasswordChanged(p) => {
                self.join_password = p.chars().take(MAX_PASSWORD).collect();
                Vec::new()
            }
            Message::ConfirmJoin => {
                self.snapshot.mode = ViewMode::Browser;
                let Some(game) = self.snapshot.selected() else { return Vec::new() };
                vec![Action::JoinGame { key: game.key, password: std::mem::take(&mut self.join_password) }]
            }
            Message::CancelJoin => {
                self.join_password.clear();
                self.snapshot.mode = ViewMode::Browser;
                Vec::new()
            }
            Message::OpenCreateModal => {
                if self.create_form.game_name.trim().is_empty() {
                    self.create_form.game_name = self.snapshot.player_name.clone();
                }
                self.snapshot.mode = ViewMode::CreateModal;
                Vec::new()
            }
            Message::Back => vec![Action::ExitLobby],
            Message::CreateGameNameChanged(name) => {
                self.create_form.game_name = name.chars().take(MAX_GAME_NAME).collect();
                Vec::new()
            }
            Message::CreatePasswordChanged(p) => {
                self.create_form.password = p.chars().take(MAX_PASSWORD).collect();
                Vec::new()
            }
            Message::ConfirmCreateGame => {
                let name = self.create_form.game_name.trim().to_owned();
                if name.is_empty() {
                    return Vec::new();
                }
                self.snapshot.mode = ViewMode::Browser;
                vec![Action::HostGame { name, password: self.create_form.password.clone() }]
            }
            Message::CancelCreateGame => {
                self.snapshot.mode = ViewMode::Browser;
                Vec::new()
            }
            Message::ChatInputChanged(t) => {
                self.chat_input = t;
                Vec::new()
            }
            Message::ToggleTeamChat => {
                self.team_chat = !self.team_chat;
                Vec::new()
            }
            Message::SendChat => {
                let line = self.chat_input.trim().to_owned();
                if line.is_empty() {
                    return Vec::new();
                }
                self.chat_input.clear();
                vec![Action::SendChat { text: line, team: self.team_chat }]
            }
            Message::ToggleReady => {
                if self.snapshot.is_host {
                    return Vec::new();
                }
                vec![Action::ToggleReady]
            }
            Message::LaunchGame => {
                if !self.snapshot.is_host || !self.snapshot.all_players_ready() {
                    return Vec::new();
                }
                vec![Action::LaunchGame]
            }
            Message::LeaveGame => vec![Action::LeaveGame],
            Message::KickPlayer(id) => {
                let kickable =
                    self.snapshot.is_host && self.snapshot.staging_players.iter().any(|p| p.id == id && !p.is_host);
                if kickable {
                    vec![Action::KickPlayer(id)]
                } else {
                    Vec::new()
                }
            }
            Message::CyclePlayerTeam(slot) => {
                let Some(p) = self.editable(slot) else { return Vec::new() };
                let team = (p.team + 1) % self.snapshot.texts.team_count();
                vec![Action::SetSlotTeam { slot, team }]
            }
            Message::CyclePlayerColor(slot) => {
                let Some(p) = self.editable(slot) else { return Vec::new() };
                let taken: Vec<u8> =
                    self.snapshot.staging_players.iter().filter(|o| o.slot != Some(slot)).map(|o| o.color).collect();
                let colors = ee_won_lobby::lanview::PLAYER_COLORS;
                let next = (1..colors).map(|k| (p.color + k) % colors).find(|c| !taken.contains(c));
                match next {
                    Some(color) => vec![Action::SetSlotColor { slot, color }],
                    None => Vec::new(),
                }
            }
        }
    }

    /// The player in `slot` when this player may change it (the host any, a player its own).
    fn editable(&self, slot: u8) -> Option<&StagingPlayer> {
        self.snapshot
            .staging_players
            .iter()
            .find(|p| p.slot == Some(slot))
            .filter(|p| self.snapshot.is_host || p.is_local)
    }

    /// The view at `size`.
    pub fn view<R: UiRenderer + 'static>(&self, size: Size) -> Element<'_, Message, R> {
        let (sx, sy) = (size.width / DESIGN.width, size.height / DESIGN.height);
        let t = &self.snapshot.texts;
        let mut layers: Vec<Element<'_, Message, R>> = Vec::new();
        let (active_tab, game_tab_enabled) = match self.snapshot.mode {
            ViewMode::Browser => {
                self.push_browser_layers(&mut layers, size, sx, sy);
                (0, false)
            }
            ViewMode::CreateModal => {
                self.push_browser_layers(&mut layers, size, sx, sy);
                self.push_create_modal_layers(&mut layers, size, sx, sy);
                (0, false)
            }
            ViewMode::PasswordPrompt => {
                self.push_browser_layers(&mut layers, size, sx, sy);
                self.push_password_layers(&mut layers, size, sx, sy);
                (0, false)
            }
            ViewMode::Staging => {
                self.push_staging_layers(&mut layers, size, sx, sy);
                (2, true)
            }
        };
        skin::won_root_chrome(
            &self.assets.won,
            size,
            [&t.title, &t.direct_connect, &t.game_tab, &t.options_tab, &t.help_tab],
            active_tab,
            game_tab_enabled,
            &t.logout,
            "lan_back",
            Some(Message::Back),
            layers,
        )
    }

    fn push_browser_layers<'a, R: UiRenderer + 'static>(
        &'a self,
        layers: &mut Vec<Element<'a, Message, R>>,
        size: Size,
        sx: f32,
        sy: f32,
    ) {
        let t = &self.snapshot.texts;
        let won = &self.assets.won;
        let lan = &won.layout.lan;

        // Translucent 50% black backing + 2px sunken 3D frame over `bkg_fleet.jpg` (`ServerListCtrl.cfg`: `+Translucent`)
        layers.push(place_design(
            lan.list_frame,
            size,
            SunkenFrame3D { thickness: 2.0, fill: Some(skin::TRANSLUCENT_BG) },
        ));

        // Column header bar + filter combo row (`ServerListCtrl.cfg`)
        layers.push(place_design(lan.list_header, size, self.view_list_header(sx, sy)));

        // Game list area directly over `bkg_fleet.jpg`
        layers.push(place_design(lan.list_body, size, self.view_games_list(sx, sy)));

        // Bottom-left summary (`Games: 0 (0)`)
        let count = self.snapshot.games.len().to_string();
        let summary = ee_won_lobby::lobbystrings::fill(&t.list_summary, &[&count, &count]);
        layers.push(place_design(
            lan.list_summary,
            size,
            container(text(summary).size((12.0 * sy).max(9.0)).font(normal()).color(Color::WHITE))
                .width(Length::Fill)
                .height(Length::Fill)
                .align_y(alignment::Vertical::Center),
        ));

        // Subtle inline LAN player name field (keeps `lan_player_name` probe & live input working)
        let name_input = text_input("", &self.snapshot.player_name)
            .on_input(Message::PlayerNameChanged)
            .size((11.0 * sy).max(8.0))
            .font(normal())
            .padding([2.0 * sy, 5.0 * sx])
            .style(subtle_input_style);
        layers.push(place_design(
            lan.player_name,
            size,
            ProbeWrap::new("lan_player_name", self.snapshot.player_name.clone(), name_input),
        ));

        // Bottom-right three `OptionButtons.png` buttons: Join Game, Host Game, Refresh List
        let btn_font_px = (13.0 * sy).round().clamp(9.0, 18.0);
        let joinable = self.snapshot.selected().is_some_and(|g| g.joinable);
        let join_btn: Element<'_, Message, R> =
            WonButton::new(won.option_button.clone(), t.join_game.clone(), btn_font_px, sx, sy)
                .translucent(true)
                .disabled(!joinable)
                .on_press_maybe(joinable.then_some(Message::JoinSelectedGame))
                .into();
        layers.push(place_design(lan.btn_join, size, ProbeWrap::new("lan_join", t.join_game.clone(), join_btn)));

        let host_btn: Element<'_, Message, R> =
            WonButton::new(won.option_button.clone(), t.host_game.clone(), btn_font_px, sx, sy)
                .translucent(true)
                .on_press(Message::OpenCreateModal)
                .into();
        layers.push(place_design(lan.btn_host, size, ProbeWrap::new("lan_host", t.host_game.clone(), host_btn)));

        let refresh_btn: Element<'_, Message, R> =
            WonButton::new(won.option_button.clone(), t.refresh_list.clone(), btn_font_px, sx, sy)
                .translucent(true)
                .on_press(Message::RefreshGames)
                .into();
        layers.push(place_design(
            lan.btn_refresh,
            size,
            ProbeWrap::new("lan_refresh", t.refresh_list.clone(), refresh_btn),
        ));
    }

    fn view_list_header<'a, R: UiRenderer + 'static>(&'a self, sx: f32, sy: f32) -> Element<'a, Message, R> {
        let t = &self.snapshot.texts;
        let won = &self.assets.won;
        let hdr_px = (12.0 * sy).max(8.0);

        let col_cell = |label: &str, w: Length, with_combo: bool| -> Element<'a, Message, R> {
            let hdr_bg = NineSlicePanel::new(won.header_button.frames[0].clone(), 1.0, 1.0);
            let hdr_lbl = container(text(label.to_owned()).size(hdr_px).font(normal()).color(Color::WHITE))
                .width(Length::Fill)
                .height(Length::Fill)
                .padding([0.0, 4.0 * sx])
                .align_y(alignment::Vertical::Center);
            let top_btn = container(iced_widget::Stack::new().push(hdr_bg).push(hdr_lbl))
                .width(Length::Fill)
                .height(Length::Fixed(27.0 * sy))
                .style(|_| container::Style { background: Some(skin::TRANSLUCENT_BG.into()), ..Default::default() });
            let filter_row: Element<'a, Message, R> = if with_combo {
                row![
                    Space::new().width(Length::Fill),
                    image(won.combo_button.baked_18x21[0].clone())
                        .width(Length::Fixed(18.0 * sx))
                        .height(Length::Fixed(21.0 * sy))
                        .filter_method(iced_core::image::FilterMethod::Nearest)
                        .content_fit(iced_core::ContentFit::Fill),
                ]
                .width(Length::Fill)
                .height(Length::Fixed(22.0 * sy))
                .align_y(alignment::Vertical::Top)
                .into()
            } else {
                Space::new().width(Length::Fill).height(Length::Fixed(22.0 * sy)).into()
            };
            container(column![top_btn, filter_row].width(Length::Fill)).width(w).height(Length::Fill).into()
        };

        let lan = &won.layout.lan;
        let cols = row![
            col_cell(&t.icon_name, Length::Fixed(lan.col_icon_w * sx), false),
            col_cell(&t.skill_name, Length::Fixed(lan.col_skill_w * sx), true),
            col_cell(&t.game_name, Length::Fill, true),
            col_cell(&t.starting_epoch, Length::Fixed(150.0 * sx), true),
            col_cell(&t.map_type, Length::Fixed(150.0 * sx), true),
            col_cell(&t.players, Length::Fixed(lan.col_players_w * sx), true),
            Space::new().width(Length::Fixed(4.0 * sx)),
        ]
        .width(Length::Fill)
        .height(Length::Fill);

        container(cols)
            .width(Length::Fill)
            .height(Length::Fill)
            .style(|_| container::Style {
                border: Border { color: Color::WHITE, width: 1.0, radius: 0.0.into() },
                ..Default::default()
            })
            .into()
    }

    fn view_games_list<'a, R: UiRenderer + 'static>(&'a self, sx: f32, sy: f32) -> Element<'a, Message, R> {
        let t = &self.snapshot.texts;
        let won = &self.assets.won;
        let row_px = (12.0 * sy).max(9.0);
        let mut rows = column![].spacing(1.0 * sy).width(Length::Fill);
        for (idx, game) in self.snapshot.games.iter().enumerate() {
            let selected = self.snapshot.selected_game == Some(game.key);
            let status = game.status();
            let icon_cell: Element<'a, Message, R> = if game.has_password {
                container(
                    image(won.password_icon.clone()).width(Length::Fixed(16.0 * sx)).height(Length::Fixed(16.0 * sy)),
                )
                .width(Length::Fixed(40.0 * sx))
                .align_x(alignment::Horizontal::Center)
                .into()
            } else {
                Space::new().width(Length::Fixed(40.0 * sx)).into()
            };
            let content = row![
                icon_cell,
                Space::new().width(Length::Fixed(50.0 * sx)),
                text(game.name.clone())
                    .size(row_px)
                    .font(if selected { bold() } else { normal() })
                    .color(Color::WHITE)
                    .width(Length::Fill),
                text(status.label(t).to_owned())
                    .size(row_px)
                    .font(normal())
                    .color(status.color())
                    .width(Length::Fixed(160.0 * sx)),
                Space::new().width(Length::Fixed(160.0 * sx)),
                text(format!("{}/{}", game.players, game.max_players))
                    .size(row_px)
                    .font(normal())
                    .color(Color::WHITE)
                    .width(Length::Fixed(76.0 * sx)),
            ]
            .align_y(alignment::Vertical::Center)
            .padding([3.0 * sy, 4.0 * sx]);

            let row_button: Element<'_, Message, R> = button(content)
                .on_press(Message::SelectGame(game.key))
                .width(Length::Fill)
                .padding(0)
                .style(move |_, s| {
                    let background = if selected {
                        ROW_SELECTED_BG
                    } else if matches!(s, button::Status::Hovered | button::Status::Pressed) {
                        ROW_HOVER_BG
                    } else {
                        Color::TRANSPARENT
                    };
                    button::Style {
                        background: Some(background.into()),
                        text_color: Color::WHITE,
                        ..Default::default()
                    }
                })
                .into();
            rows = rows.push(match GAME_ROW_KEYS.get(idx) {
                Some(&key) => ProbeWrap::new(key, game.name.clone(), row_button).into(),
                None => row_button,
            });
        }
        scrollable(rows).width(Length::Fill).height(Length::Fill).into()
    }

    fn input<'a, R: UiRenderer + 'static>(
        key: &'static str,
        value: &'a str,
        on_input: fn(String) -> Message,
        on_submit: Message,
        secure: bool,
        sx: f32,
        sy: f32,
    ) -> Element<'a, Message, R> {
        let field = text_input("", value)
            .on_input(on_input)
            .on_submit(on_submit)
            .secure(secure)
            .size((12.0 * sy).max(9.0))
            .font(normal())
            .padding([3.0 * sy, 6.0 * sx])
            .style(input_style);
        ProbeWrap::new(key, value.to_owned(), field).into()
    }

    fn push_create_modal_layers<'a, R: UiRenderer + 'static>(
        &'a self,
        layers: &mut Vec<Element<'a, Message, R>>,
        size: Size,
        sx: f32,
        sy: f32,
    ) {
        let t = &self.snapshot.texts;
        let f = &self.create_form;
        let won = &self.assets.won;
        let lbl_px = (12.0 * sy).max(9.0);
        let btn_px = (12.0 * sy).max(9.0);

        // `Dialog2.png` 9-slice modal directly over full-brightness browser (no dark dim backdrop)
        layers.push(place_design(
            won.layout.lan.create_modal,
            size,
            NineSlicePanel::new(won.dialog_back.clone(), sx, sy),
        ));

        // Header: title + close button + separator
        layers.push(place_design(
            [378.0, 265.0, 616.0, 283.0],
            size,
            text(t.create_title.clone()).size((14.0 * sy).max(10.0)).font(bold()).color(Color::WHITE),
        ));
        layers.push(place_design(
            [620.0, 267.0, 640.0, 287.0],
            size,
            WonSpriteButton::new(won.close_button.clone(), Some(Message::CancelCreateGame)),
        ));
        layers.push(place_design([378.0, 284.0, 615.0, 286.0], size, EtchedSeparator));

        // Game Name row
        layers.push(place_design(
            [383.0, 297.0, 466.0, 317.0],
            size,
            container(text(t.create_game_name.clone()).size(lbl_px).font(normal()).color(Color::WHITE))
                .height(Length::Fill)
                .align_y(alignment::Vertical::Center),
        ));
        layers.push(place_design(
            [470.0, 297.0, 640.0, 317.0],
            size,
            SunkenFrame3D { thickness: 2.0, fill: Some(Color::BLACK) },
        ));
        let name_field = text_input("", &f.game_name)
            .on_input(Message::CreateGameNameChanged)
            .on_submit(Message::ConfirmCreateGame)
            .size((12.0 * sy).max(9.0))
            .font(normal())
            .padding([2.0 * sy, 4.0 * sx])
            .style(subtle_input_style);
        layers.push(place_design(
            [472.0, 299.0, 638.0, 315.0],
            size,
            ProbeWrap::new("lan_create_name", f.game_name.clone(), name_field),
        ));

        // Skill Level row (display combo matching `CreateGameDialog.cfg`)
        layers.push(place_design(
            [383.0, 328.0, 466.0, 350.0],
            size,
            container(text(t.skill_level.clone()).size(lbl_px).font(normal()).color(Color::WHITE))
                .height(Length::Fill)
                .align_y(alignment::Vertical::Center),
        ));
        layers.push(place_design(
            [470.0, 328.0, 640.0, 350.0],
            size,
            WonCombo::<Message>::new(won.combo_button.clone(), t.status_open.clone(), lbl_px, sx, sy, true),
        ));

        // Radio buttons: Open to Public / Password Protect
        let has_pw = !f.password.is_empty();
        layers.push(place_design(
            [383.0, 363.0, 560.0, 383.0],
            size,
            WonCheck::<Message>::new(won.radio.clone(), !has_pw, t.open_to_public.clone(), lbl_px, sx, sy),
        ));
        layers.push(place_design(
            [383.0, 396.0, 560.0, 416.0],
            size,
            WonCheck::<Message>::new(won.radio.clone(), has_pw, t.password_protect.clone(), lbl_px, sx, sy),
        ));

        // Password input (subtle/transparent when empty, always probed for tests & password entry)
        let pw_field = text_input("", &f.password)
            .on_input(Message::CreatePasswordChanged)
            .on_submit(Message::ConfirmCreateGame)
            .size(lbl_px)
            .font(normal())
            .padding([2.0 * sy, 6.0 * sx])
            .style(if has_pw { input_style } else { subtle_input_style });
        layers.push(place_design(
            [470.0, 416.0, 639.0, 434.0],
            size,
            ProbeWrap::new("lan_create_password", f.password.clone(), pw_field),
        ));

        // Bottom centered buttons (`OptionButtons.png`): Create Game / Cancel
        let can_create = !f.game_name.trim().is_empty();
        let create_btn: Element<'_, Message, R> =
            WonButton::new(won.option_button.clone(), t.create_game.clone(), btn_px, sx, sy)
                .translucent(true)
                .disabled(!can_create)
                .on_press_maybe(can_create.then_some(Message::ConfirmCreateGame))
                .into();
        layers.push(place_design(
            [394.0, 462.0, 509.0, 491.0],
            size,
            ProbeWrap::new("lan_create_confirm", t.create_game.clone(), create_btn),
        ));

        let cancel_btn: Element<'_, Message, R> =
            WonButton::new(won.option_button.clone(), t.cancel.clone(), btn_px, sx, sy)
                .translucent(true)
                .on_press(Message::CancelCreateGame)
                .into();
        layers.push(place_design(
            [514.0, 462.0, 629.0, 491.0],
            size,
            ProbeWrap::new("lan_create_cancel", t.cancel.clone(), cancel_btn),
        ));
    }

    fn push_password_layers<'a, R: UiRenderer + 'static>(
        &'a self,
        layers: &mut Vec<Element<'a, Message, R>>,
        size: Size,
        sx: f32,
        sy: f32,
    ) {
        let t = &self.snapshot.texts;
        let won = &self.assets.won;
        let lbl_px = (12.0 * sy).max(9.0);

        layers.push(place_design(
            won.layout.lan.password_modal,
            size,
            NineSlicePanel::new(won.dialog_back.clone(), sx, sy),
        ));
        layers.push(place_design(
            [383.0, 300.0, 616.0, 320.0],
            size,
            text(t.password_title.clone()).size((14.0 * sy).max(10.0)).font(bold()).color(Color::WHITE),
        ));
        layers.push(place_design(
            [622.0, 300.0, 642.0, 320.0],
            size,
            WonSpriteButton::new(won.close_button.clone(), Some(Message::CancelJoin)),
        ));
        layers.push(place_design([378.0, 322.0, 618.0, 326.0], size, EtchedSeparator));

        layers.push(place_design(
            [383.0, 344.0, 466.0, 368.0],
            size,
            container(text(t.password.clone()).size(lbl_px).font(normal()).color(Color::WHITE))
                .height(Length::Fill)
                .align_y(alignment::Vertical::Center),
        ));
        layers.push(place_design(
            [470.0, 344.0, 639.0, 368.0],
            size,
            Self::input(
                "lan_join_password",
                &self.join_password,
                Message::JoinPasswordChanged,
                Message::ConfirmJoin,
                true,
                sx,
                sy,
            ),
        ));

        let ok_btn: Element<'_, Message, R> = WonButton::new(won.option_button.clone(), t.ok.clone(), lbl_px, sx, sy)
            .on_press(Message::ConfirmJoin)
            .into();
        layers.push(place_design(
            [397.0, 404.0, 507.0, 434.0],
            size,
            ProbeWrap::new("lan_join_confirm", t.ok.clone(), ok_btn),
        ));

        let cancel_btn: Element<'_, Message, R> =
            WonButton::new(won.option_button.clone(), t.cancel.clone(), lbl_px, sx, sy)
                .on_press(Message::CancelJoin)
                .into();
        layers.push(place_design(
            [515.0, 404.0, 625.0, 434.0],
            size,
            ProbeWrap::new("lan_join_cancel", t.cancel.clone(), cancel_btn),
        ));
    }

    fn push_staging_layers<'a, R: UiRenderer + 'static>(
        &'a self,
        layers: &mut Vec<Element<'a, Message, R>>,
        size: Size,
        sx: f32,
        sy: f32,
    ) {
        let t = &self.snapshot.texts;
        let won = &self.assets.won;
        let st = &won.layout.staging;
        let lbl_px = (12.0 * sy).max(9.0);
        let btn_px = (13.0 * sy).max(9.0);

        // Top-left Game label (`Game: <name>`)
        layers.push(place_design(
            st.game_label,
            size,
            row![
                text(format!("{}: ", t.game_prefix)).size(lbl_px).font(normal()).color(Color::WHITE),
                text(self.snapshot.game_settings.game_name.clone()).size(lbl_px).font(normal()).color(Color::WHITE),
            ],
        ));

        // Top-left chat log + input + team toggle + Send
        let mut lines = column![].spacing(2.0 * sy).width(Length::Fill);
        for entry in &self.snapshot.chat {
            let color = if entry.whisper {
                WHISPER_COLOR
            } else if entry.team {
                TEAM_CHAT_COLOR
            } else {
                Color::WHITE
            };
            lines =
                lines.push(text(format!("{}: {}", entry.sender, entry.text)).size(lbl_px).font(normal()).color(color));
        }
        layers.push(place_design(
            st.chat_log,
            size,
            container(scrollable(lines).width(Length::Fill).height(Length::Fill))
                .padding([4.0 * sy, 6.0 * sx])
                .width(Length::Fill)
                .height(Length::Fill)
                .style(framed_box_style),
        ));
        layers.push(place_design(
            RECT_STAGING_CHAT_INPUT,
            size,
            Self::input(
                "lan_chat_input",
                &self.chat_input,
                Message::ChatInputChanged,
                Message::SendChat,
                false,
                sx,
                sy,
            ),
        ));
        let team_chk: Element<'_, Message, R> =
            WonCheck::new(won.checkbox.clone(), self.team_chat, t.team_chat.clone(), (11.0 * sy).max(8.0), sx, sy)
                .on_press_maybe(Some(Message::ToggleTeamChat))
                .into();
        layers.push(place_design(
            RECT_STAGING_CHAT_TEAM,
            size,
            ProbeWrap::new("lan_chat_team", t.team_chat.clone(), team_chk),
        ));
        let send_btn: Element<'_, Message, R> =
            WonButton::new(won.option_button.clone(), t.send.clone(), lbl_px, sx, sy)
                .on_press(Message::SendChat)
                .into();
        layers.push(place_design(
            RECT_STAGING_CHAT_SEND,
            size,
            ProbeWrap::new("lan_chat_send", t.send.clone(), send_btn),
        ));

        // Middle splitter: Start Game / Ready stacked over Dissolve / Leave Game
        let (primary_key, primary_label, primary_msg, primary_disabled) = if self.snapshot.is_host {
            let ok = self.snapshot.all_players_ready();
            ("lan_launch", t.start_game.clone(), ok.then_some(Message::LaunchGame), !ok)
        } else {
            let label = if self.snapshot.is_ready { t.not_ready.clone() } else { t.ready.clone() };
            ("lan_ready", label, Some(Message::ToggleReady), false)
        };
        let primary_btn: Element<'_, Message, R> =
            WonButton::new(won.option_button.clone(), primary_label.clone(), btn_px, sx, sy)
                .disabled(primary_disabled)
                .on_press_maybe(primary_msg)
                .into();
        layers.push(place_design(st.start_btn, size, ProbeWrap::new(primary_key, primary_label, primary_btn)));

        let leave_label = if self.snapshot.is_host { t.dissolve_game.clone() } else { t.leave_game.clone() };
        let leave_btn: Element<'_, Message, R> =
            WonButton::new(won.option_button.clone(), leave_label.clone(), btn_px, sx, sy)
                .on_press(Message::LeaveGame)
                .into();
        layers.push(place_design(st.leave_btn, size, ProbeWrap::new("lan_leave", leave_label, leave_btn)));

        // Top-right user list box
        let mut users = column![].spacing(2.0 * sy).width(Length::Fill);
        for p in &self.snapshot.staging_players {
            users = users.push(text(p.name.clone()).size(lbl_px).font(normal()).color(Color::WHITE));
        }
        layers.push(place_design(
            st.user_list,
            size,
            container(scrollable(users).width(Length::Fill).height(Length::Fill))
                .padding([4.0 * sy, 8.0 * sx])
                .width(Length::Fill)
                .height(Length::Fill)
                .style(framed_box_style),
        ));

        // BottomTabCtrl: Game Options / Team Chat tabs + frame
        layers.push(place_design(
            st.bottom_tab_0,
            size,
            WonButton::<Message>::new(won.option_button.clone(), t.game_options.clone(), lbl_px, sx, sy).active(true),
        ));
        layers.push(place_design(
            st.bottom_tab_1,
            size,
            WonButton::<Message>::new(won.option_button.clone(), t.team_chat.clone(), lbl_px, sx, sy),
        ));
        layers.push(place_design(
            st.bottom_frame,
            size,
            container(Space::new().width(Length::Fill).height(Length::Fill))
                .width(Length::Fill)
                .height(Length::Fill)
                .style(framed_box_style),
        ));

        // Bottom-left Game Options summary + Bottom-right Player Roster
        layers.push(place_design(RECT_STAGING_SETTINGS, size, self.view_settings(sx, sy)));
        layers.push(place_design(RECT_STAGING_ROSTER, size, self.view_roster(sx, sy)));
    }

    fn view_roster<'a, R: UiRenderer + 'static>(&'a self, sx: f32, sy: f32) -> Element<'a, Message, R> {
        let t = &self.snapshot.texts;
        let won = &self.assets.won;
        let hdr_px = (11.0 * sy).max(8.0);
        let row_px = (11.0 * sy).max(8.0);

        let header = row![
            Space::new().width(Length::Fixed(20.0 * sx)),
            text(t.players_heading.clone())
                .size(hdr_px)
                .font(bold())
                .color(Color::WHITE)
                .width(Length::Fixed(150.0 * sx)),
            text(t.team_heading.clone()).size(hdr_px).font(bold()).color(Color::WHITE).width(Length::Fixed(46.0 * sx)),
            Space::new().width(Length::Fixed(28.0 * sx)),
            Space::new().width(Length::Fixed(28.0 * sx)),
            Space::new().width(Length::Fill),
        ]
        .spacing(6.0 * sx);

        let mut rows = column![].spacing(4.0 * sy).width(Length::Fill);
        for (idx, p) in self.snapshot.staging_players.iter().take(MAX_STAGING_SLOTS).enumerate() {
            let editable = (self.snapshot.is_host || p.is_local) && p.slot.is_some();
            let row_h = 22.0 * sy;
            let team_msg = if editable { p.slot.map(Message::CyclePlayerTeam) } else { None };
            let color_msg = if editable { p.slot.map(Message::CyclePlayerColor) } else { None };

            let team_w: Element<'_, Message, R> =
                WonCombo::new(won.combo_button.clone(), t.team(p.team), row_px, sx, sy, editable)
                    .on_press_maybe(team_msg)
                    .into();
            let [r, g, b] = p.color_rgb;
            let mut color_btn = button(Space::new().width(Length::Fill).height(Length::Fill))
                .width(Length::Fill)
                .height(Length::Fill)
                .padding(0)
                .style(move |_, _| button::Style {
                    background: Some(Color::from_rgb8(r, g, b).into()),
                    border: Border { color: Color::WHITE, width: 1.0, radius: 0.0.into() },
                    ..Default::default()
                });
            if let Some(m) = color_msg {
                color_btn = color_btn.on_press(m);
            }
            let ready_w: Element<'_, Message, R> =
                WonCheck::new(won.checkbox.clone(), p.is_host || p.ready, String::new(), row_px, sx, sy)
                    .on_press_maybe((p.is_local && !p.is_host).then_some(Message::ToggleReady))
                    .into();
            let kick_w: Element<'_, Message, R> = if self.snapshot.is_host && !p.is_host {
                let kb: Element<'_, Message, R> =
                    WonButton::new(won.option_button.clone(), t.kick.clone(), row_px, sx, sy)
                        .on_press(Message::KickPlayer(p.id))
                        .into();
                ProbeWrap::new(SLOT_KICK_KEYS[idx], t.kick.clone(), kb).into()
            } else {
                Space::new().width(Length::Fill).height(Length::Fill).into()
            };

            let number = p.slot.map_or_else(String::new, |s| format!("{}.", s + 1));
            let line = row![
                text(number).size(row_px).font(normal()).color(Color::WHITE).width(Length::Fixed(20.0 * sx)),
                container(text(p.name.clone()).size(row_px).font(normal()).color(Color::WHITE))
                    .width(Length::Fixed(150.0 * sx))
                    .height(Length::Fixed(row_h))
                    .padding([0.0, 4.0 * sx])
                    .align_y(alignment::Vertical::Center)
                    .style(framed_box_style),
                container(ProbeWrap::new(SLOT_TEAM_KEYS[idx], t.team(p.team), team_w))
                    .width(Length::Fixed(46.0 * sx))
                    .height(Length::Fixed(row_h)),
                container(ProbeWrap::new(SLOT_COLOR_KEYS[idx], String::new(), color_btn))
                    .width(Length::Fixed(24.0 * sx))
                    .height(Length::Fixed(row_h)),
                container(ProbeWrap::new(SLOT_READY_KEYS[idx], String::new(), ready_w))
                    .width(Length::Fixed(24.0 * sx))
                    .height(Length::Fixed(row_h)),
                container(kick_w).width(Length::Fixed(56.0 * sx)).height(Length::Fixed(row_h)),
            ]
            .spacing(6.0 * sx)
            .align_y(alignment::Vertical::Center);
            rows = rows.push(line);
        }

        column![header, Space::new().height(4.0 * sy), scrollable(rows).width(Length::Fill).height(Length::Fill)]
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
    }

    fn view_settings<'a, R: UiRenderer + 'static>(&'a self, sx: f32, sy: f32) -> Element<'a, Message, R> {
        let lbl_px = (11.0 * sy).max(8.0);
        let mut col = column![].spacing(6.0 * sy).width(Length::Fill);
        for (label, value) in &self.snapshot.game_settings.lines {
            col = col.push(
                column![
                    text(label.clone()).size(lbl_px).font(bold()).color(Color::WHITE),
                    container(text(value.clone()).size(lbl_px).font(normal()).color(Color::WHITE))
                        .width(Length::Fixed(160.0 * sx))
                        .padding([2.0 * sy, 5.0 * sx])
                        .style(framed_box_style),
                ]
                .spacing(2.0 * sy),
            );
        }
        col.into()
    }
}

fn bold() -> Font {
    theme::sans(iced_core::font::Weight::Bold)
}

fn normal() -> Font {
    theme::sans(iced_core::font::Weight::Normal)
}

fn framed_box_style(_theme: &iced_core::Theme) -> container::Style {
    container::Style {
        background: Some(Color::from_rgba(0.0, 0.0, 0.0, 0.25).into()),
        border: Border { color: Color::WHITE, width: 1.0, radius: 0.0.into() },
        ..Default::default()
    }
}

fn input_style(_theme: &iced_core::Theme, status: text_input::Status) -> text_input::Style {
    let border = match status {
        text_input::Status::Focused { .. } => skin::TEXT_ACTIVE,
        _ => Color::WHITE,
    };
    text_input::Style {
        background: INPUT_BG.into(),
        border: Border { color: border, width: 1.0, radius: 0.0.into() },
        icon: Color::WHITE,
        placeholder: skin::TEXT_DISABLED,
        value: Color::WHITE,
        selection: ROW_SELECTED_BG,
    }
}

fn subtle_input_style(_theme: &iced_core::Theme, status: text_input::Status) -> text_input::Style {
    let focused = matches!(status, text_input::Status::Focused { .. });
    text_input::Style {
        background: Color::from_rgba(0.0, 0.0, 0.0, if focused { 0.55 } else { 0.0 }).into(),
        border: Border {
            color: if focused { skin::TEXT_ACTIVE } else { Color::TRANSPARENT },
            width: if focused { 1.0 } else { 0.0 },
            radius: 0.0.into(),
        },
        icon: Color::WHITE,
        placeholder: Color::TRANSPARENT,
        value: if focused { Color::WHITE } else { Color::from_rgba(1.0, 1.0, 1.0, 0.0) },
        selection: ROW_SELECTED_BG,
    }
}

#[cfg(test)]
#[path = "lan_lobby_tests.rs"]
mod tests;
