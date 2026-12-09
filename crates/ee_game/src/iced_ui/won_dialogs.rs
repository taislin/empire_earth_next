//! WON Multiplayer Modals, Direct Connect, Options, Launch Wait & Saved-Game File Dialogs
//! (Phase 2.4c, `docs/progress/iced-migration-plan.md`) in iced.
//!
//! Replaces the legacy `ee_won_gui` / `ee_won_lobby` dialog suite with safe Rust iced views behind
//! `config.yaml` `ui_iced.won_dialogs` (default `false`):
//! 1. [`DirectConnectDialog`]: IP/Hostname + Port inputs, Recent/Saved IP history with Add/Remove/Select, Connect & Cancel.
//! 2. [`LanNameDialog`] & [`LanPortDialog`]: LAN player name entry; LAN broadcast port with exact
//!    `ee_won_lobby::dialogs` validation (`5000..=65535` and not clashing with the active game port).
//! 3. [`PasswordDialog`] & [`AddFriendDialog`]: Masked password prompt & add-friend username prompt.
//! 4. [`ChooseNetworkAdapterDialog`]: Selectable adapter list with Default (`0`), local interfaces, and Unknown fallback.
//! 5. [`LobbyOptionsDialog`]: the lobby's options (`LobbyOptions`: games in progress, auto ping, sounds, music,
//!    confirmations, the dirty-word filter, anonymity) and the friends & ignore lists.
//! 6. [`ConnectWaitDialog`] (`EELobbyConnectDialog`): Per-player connection status rows, progress bar, Abort Launch & Leave Game.
//! 7. [`LobbyFileDialog`] (`EELobbyFileDialog`): Multiplayer saved-game list, Load, Delete (with nested Yes/No confirmation), Cancel.
//! 8. [`StatusDialog`], [`ConfirmDialog`] (OK/Cancel & Yes/No), and [`ErrorScreen`] (`errscreen.rs`).
//!
//! Every fixed text is the lobby's, by the old GUI's ids ([`Texts`], `ee_won_lobby::lobbystrings`); a dialog's own
//! title and details (a status wait's, a message box's) come with it from the lobby.

use ee_iced::{ButtonSkin, Element, FlatButton, ProbeWrap, SkinnedButton, SkinnedToggle, UiRenderer};
use iced_core::{alignment, Border, Color, Font, Length, Size};
use iced_widget::{button, column, container, image, row, scrollable, text, text_input, Space, Stack};

use super::theme::{self, ControlSkins, DESIGN};
use super::won::skin::{
    place_design, EtchedSeparator, NineSlicePanel, SunkenFrame3D, WonButton, WonSkinAssets, WonSpriteButton,
};

/// Synthetic form ID for the WON dialogs overlay (`ui_iced.won_dialogs`).
pub const FORM_WON_DIALOGS: u32 = 0xEE00_07D1;

/// Default Empire Earth game port (used as default Direct Connect port and LAN port clash check).
pub const DEFAULT_GAME_PORT: u16 = 33334;
/// Default WON LAN broadcast port (`ee_won_lobby::prefsobj::EeWonLobbyPrefs::new`: `8585`).
pub const DEFAULT_LAN_PORT: u16 = 8585;
/// Minimum allowed LAN broadcast port (`ee_won_lobby::dialogs::lan_port_ok`: `> 4999`).
pub const MIN_LAN_PORT: u16 = 5000;
/// Maximum allowed LAN broadcast port (`ee_won_lobby::dialogs::lan_port_ok`: `< 65536`).
pub const MAX_LAN_PORT: u16 = 65535;

const MAX_LIST_PROBES: usize = 16;
const MAX_CONNECT_PROBES: usize = 8;

const DC_HISTORY_KEYS: [&str; MAX_LIST_PROBES] = [
    "won_dc_history_0",
    "won_dc_history_1",
    "won_dc_history_2",
    "won_dc_history_3",
    "won_dc_history_4",
    "won_dc_history_5",
    "won_dc_history_6",
    "won_dc_history_7",
    "won_dc_history_8",
    "won_dc_history_9",
    "won_dc_history_10",
    "won_dc_history_11",
    "won_dc_history_12",
    "won_dc_history_13",
    "won_dc_history_14",
    "won_dc_history_15",
];

const ADAPTER_ROW_KEYS: [&str; MAX_LIST_PROBES] = [
    "won_adapter_row_0",
    "won_adapter_row_1",
    "won_adapter_row_2",
    "won_adapter_row_3",
    "won_adapter_row_4",
    "won_adapter_row_5",
    "won_adapter_row_6",
    "won_adapter_row_7",
    "won_adapter_row_8",
    "won_adapter_row_9",
    "won_adapter_row_10",
    "won_adapter_row_11",
    "won_adapter_row_12",
    "won_adapter_row_13",
    "won_adapter_row_14",
    "won_adapter_row_15",
];

const FRIEND_ROW_KEYS: [&str; MAX_LIST_PROBES] = [
    "won_opts_friend_0",
    "won_opts_friend_1",
    "won_opts_friend_2",
    "won_opts_friend_3",
    "won_opts_friend_4",
    "won_opts_friend_5",
    "won_opts_friend_6",
    "won_opts_friend_7",
    "won_opts_friend_8",
    "won_opts_friend_9",
    "won_opts_friend_10",
    "won_opts_friend_11",
    "won_opts_friend_12",
    "won_opts_friend_13",
    "won_opts_friend_14",
    "won_opts_friend_15",
];

const IGNORE_ROW_KEYS: [&str; MAX_LIST_PROBES] = [
    "won_opts_ignore_0",
    "won_opts_ignore_1",
    "won_opts_ignore_2",
    "won_opts_ignore_3",
    "won_opts_ignore_4",
    "won_opts_ignore_5",
    "won_opts_ignore_6",
    "won_opts_ignore_7",
    "won_opts_ignore_8",
    "won_opts_ignore_9",
    "won_opts_ignore_10",
    "won_opts_ignore_11",
    "won_opts_ignore_12",
    "won_opts_ignore_13",
    "won_opts_ignore_14",
    "won_opts_ignore_15",
];

const CONNECT_ROW_KEYS: [&str; MAX_CONNECT_PROBES] = [
    "won_connect_row_0",
    "won_connect_row_1",
    "won_connect_row_2",
    "won_connect_row_3",
    "won_connect_row_4",
    "won_connect_row_5",
    "won_connect_row_6",
    "won_connect_row_7",
];

const FILE_ROW_KEYS: [&str; MAX_LIST_PROBES] = [
    "won_file_row_0",
    "won_file_row_1",
    "won_file_row_2",
    "won_file_row_3",
    "won_file_row_4",
    "won_file_row_5",
    "won_file_row_6",
    "won_file_row_7",
    "won_file_row_8",
    "won_file_row_9",
    "won_file_row_10",
    "won_file_row_11",
    "won_file_row_12",
    "won_file_row_13",
    "won_file_row_14",
    "won_file_row_15",
];

/// The lobby's texts the dialogs show, from its resource files (`ee_won_lobby::lobbystrings`, the old GUI's ids:
/// `resource.name`). A dialog's own title and details (a status wait's, a message box's) come with the dialog,
/// already resolved by the lobby.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Texts {
    /// `LobbyGlobal.OK`, `.Cancel`, `.Yes`, `.No`, `.Add`, `.Remove`, `.Back`
    pub ok: String,
    pub cancel: String,
    pub yes: String,
    pub no: String,
    pub add: String,
    pub remove: String,
    pub back: String,
    /// `LobbyGlobal.Name`, `.Password`, `.UsernamePrompt`
    pub name: String,
    pub password: String,
    pub username_prompt: String,
    /// `LobbyGlobal.Options`, `.Advanced`, `.DirectConnect`
    pub options: String,
    pub advanced: String,
    pub direct_connect: String,
    /// `DirectConnectDialog.Title`, `.Name`, `.Address`; `DirectConnectionOptionsCtrl.Connect`
    pub direct_connect_title: String,
    pub direct_connect_name: String,
    pub direct_connect_address: String,
    pub connect: String,
    /// `LANNameDialog.Title`
    pub lan_name_title: String,
    /// `LANPortDialog.Title`, `.BroadcastPort`, `.PortInstructions1`, `.PortInstructions2` (the game port follows)
    pub lan_port_title: String,
    pub broadcast_port: String,
    pub port_instructions1: String,
    pub port_instructions2: String,
    /// `PasswordDialog.Title`
    pub password_title: String,
    /// `AddFriendDialog.Title`
    pub add_friend_title: String,
    /// `ChooseNetworkAdapterDialog.Title`, `.Activate`, `.AdapterName`, `.AdapterIP`, `.Default`, `.Unknown`
    pub adapter_title: String,
    pub adapter_activate: String,
    pub adapter_name: String,
    pub adapter_ip: String,
    pub adapter_default: String,
    pub adapter_unknown: String,
    /// `LobbyOptions.CommonOptionsTitle`, `.ShowGamesInProgress`, `.AutoPingGames`, `.LobbySoundEffects`,
    /// `.LobbyMusic`, `.StagingSoundEffects`, `.ShowConfirmations`, `.ChatSoundEffects`, `.FilterDirtyWords`,
    /// `.AnonymousToFriends`, `.RestoreDefaults`
    pub common_options: String,
    pub show_games_in_progress: String,
    pub auto_ping_games: String,
    pub lobby_sound_effects: String,
    pub lobby_music: String,
    pub staging_sound_effects: String,
    pub show_confirmations: String,
    pub chat_sound_effects: String,
    pub filter_dirty_words: String,
    pub anonymous_to_friends: String,
    pub restore_defaults: String,
    /// `UserListTabCtrl.Friends`, `UserListCtrl.Ignore`
    pub friends: String,
    pub ignore: String,
    /// `EELobbyConnectDialog.Title`, `.LeaveGame`, `.AbortLaunch`
    pub connect_title: String,
    pub leave_game: String,
    pub abort_launch: String,
    /// `PlayerOptionsCtrl.PlayersHeading`, `ServerListCtrl.Ping`, `GameBrowserCtrl.StatusTitle`
    pub players_heading: String,
    pub ping: String,
    pub status: String,
    /// A player's connection: `LANLogic.ConnectToGameDetails` (waiting), `GameStagingCtrl.Ready` (connected),
    /// `WONStatus.TimedOut`, `ServerListCtrl.PingFailed`
    pub state_connecting: String,
    pub state_connected: String,
    pub state_timed_out: String,
    pub state_failed: String,
    /// `EELobbyFileDialog.Title`, `.Load`, `.Delete`, `.DeleteTitle`, `.DeleteDetails`
    pub file_title: String,
    pub load: String,
    pub delete: String,
    pub delete_title: String,
    pub delete_details: String,
    /// `GameOptionsCtrl.MapType`, `EELobbyInterface.Players`
    pub map_type: String,
    pub players: String,
    /// `InitFailedCtrl.Title`, `.Retry`; `LobbyContainer.InitFailed` (an error screen without texts of its own)
    pub init_failed_title: String,
    pub retry: String,
    pub init_failed_details: String,
}

impl Texts {
    /// The texts from a lookup by resource and name (`None`: no such text; it shows its id).
    pub fn read(lookup: impl Fn(&str, &str) -> Option<String>) -> Texts {
        let get = |r: &str, n: &str| lookup(r, n).unwrap_or_else(|| format!("{r}.{n}"));
        Texts {
            ok: get("LobbyGlobal", "OK"),
            cancel: get("LobbyGlobal", "Cancel"),
            yes: get("LobbyGlobal", "Yes"),
            no: get("LobbyGlobal", "No"),
            add: get("LobbyGlobal", "Add"),
            remove: get("LobbyGlobal", "Remove"),
            back: get("LobbyGlobal", "Back"),
            name: get("LobbyGlobal", "Name"),
            password: get("LobbyGlobal", "Password"),
            username_prompt: get("LobbyGlobal", "UsernamePrompt"),
            options: get("LobbyGlobal", "Options"),
            advanced: get("LobbyGlobal", "Advanced"),
            direct_connect: get("LobbyGlobal", "DirectConnect"),
            direct_connect_title: get("DirectConnectDialog", "Title"),
            direct_connect_name: get("DirectConnectDialog", "Name"),
            direct_connect_address: get("DirectConnectDialog", "Address"),
            connect: get("DirectConnectionOptionsCtrl", "Connect"),
            lan_name_title: get("LANNameDialog", "Title"),
            lan_port_title: get("LANPortDialog", "Title"),
            broadcast_port: get("LANPortDialog", "BroadcastPort"),
            port_instructions1: get("LANPortDialog", "PortInstructions1"),
            port_instructions2: get("LANPortDialog", "PortInstructions2"),
            password_title: get("PasswordDialog", "Title"),
            add_friend_title: get("AddFriendDialog", "Title"),
            adapter_title: get("ChooseNetworkAdapterDialog", "Title"),
            adapter_activate: get("ChooseNetworkAdapterDialog", "Activate"),
            adapter_name: get("ChooseNetworkAdapterDialog", "AdapterName"),
            adapter_ip: get("ChooseNetworkAdapterDialog", "AdapterIP"),
            adapter_default: get("ChooseNetworkAdapterDialog", "Default"),
            adapter_unknown: get("ChooseNetworkAdapterDialog", "Unknown"),
            common_options: get("LobbyOptions", "CommonOptionsTitle"),
            show_games_in_progress: get("LobbyOptions", "ShowGamesInProgress"),
            auto_ping_games: get("LobbyOptions", "AutoPingGames"),
            lobby_sound_effects: get("LobbyOptions", "LobbySoundEffects"),
            lobby_music: get("LobbyOptions", "LobbyMusic"),
            staging_sound_effects: get("LobbyOptions", "StagingSoundEffects"),
            show_confirmations: get("LobbyOptions", "ShowConfirmations"),
            chat_sound_effects: get("LobbyOptions", "ChatSoundEffects"),
            filter_dirty_words: get("LobbyOptions", "FilterDirtyWords"),
            anonymous_to_friends: get("LobbyOptions", "AnonymousToFriends"),
            restore_defaults: get("LobbyOptions", "RestoreDefaults"),
            friends: get("UserListTabCtrl", "Friends"),
            ignore: get("UserListCtrl", "Ignore"),
            connect_title: get("EELobbyConnectDialog", "Title"),
            leave_game: get("EELobbyConnectDialog", "LeaveGame"),
            abort_launch: get("EELobbyConnectDialog", "AbortLaunch"),
            players_heading: get("PlayerOptionsCtrl", "PlayersHeading"),
            ping: get("ServerListCtrl", "Ping"),
            status: get("GameBrowserCtrl", "StatusTitle"),
            state_connecting: get("LANLogic", "ConnectToGameDetails"),
            state_connected: get("GameStagingCtrl", "Ready"),
            state_timed_out: get("WONStatus", "TimedOut"),
            state_failed: get("ServerListCtrl", "PingFailed"),
            file_title: get("EELobbyFileDialog", "Title"),
            load: get("EELobbyFileDialog", "Load"),
            delete: get("EELobbyFileDialog", "Delete"),
            delete_title: get("EELobbyFileDialog", "DeleteTitle"),
            delete_details: get("EELobbyFileDialog", "DeleteDetails"),
            map_type: get("GameOptionsCtrl", "MapType"),
            players: get("EELobbyInterface", "Players"),
            init_failed_title: get("InitFailedCtrl", "Title"),
            retry: get("InitFailedCtrl", "Retry"),
            init_failed_details: get("LobbyContainer", "InitFailed"),
        }
    }

    /// Every text, for the checks that each one resolves.
    pub fn all(&self) -> Vec<&str> {
        [
            &self.ok,
            &self.cancel,
            &self.yes,
            &self.no,
            &self.add,
            &self.remove,
            &self.back,
            &self.name,
            &self.password,
            &self.username_prompt,
            &self.options,
            &self.advanced,
            &self.direct_connect,
            &self.direct_connect_title,
            &self.direct_connect_name,
            &self.direct_connect_address,
            &self.connect,
            &self.lan_name_title,
            &self.lan_port_title,
            &self.broadcast_port,
            &self.port_instructions1,
            &self.port_instructions2,
            &self.password_title,
            &self.add_friend_title,
            &self.adapter_title,
            &self.adapter_activate,
            &self.adapter_name,
            &self.adapter_ip,
            &self.adapter_default,
            &self.adapter_unknown,
            &self.common_options,
            &self.show_games_in_progress,
            &self.auto_ping_games,
            &self.lobby_sound_effects,
            &self.lobby_music,
            &self.staging_sound_effects,
            &self.show_confirmations,
            &self.chat_sound_effects,
            &self.filter_dirty_words,
            &self.anonymous_to_friends,
            &self.restore_defaults,
            &self.friends,
            &self.ignore,
            &self.connect_title,
            &self.leave_game,
            &self.abort_launch,
            &self.players_heading,
            &self.ping,
            &self.status,
            &self.state_connecting,
            &self.state_connected,
            &self.state_timed_out,
            &self.state_failed,
            &self.file_title,
            &self.load,
            &self.delete,
            &self.delete_title,
            &self.delete_details,
            &self.map_type,
            &self.players,
            &self.init_failed_title,
            &self.retry,
            &self.init_failed_details,
        ]
        .into_iter()
        .map(String::as_str)
        .collect()
    }
}

// Palette matching Empire Earth's WON lobby & iced menu visual language.
const TITLE_GOLD: Color = Color::from_rgb8(236, 201, 8);
const SUBHEADER_COLOR: Color = Color::from_rgb8(218, 202, 160);
const MUTED_TEXT: Color = Color::from_rgb8(170, 175, 182);
const ERROR_RED: Color = Color::from_rgb8(245, 102, 102);
const STATUS_CONNECTED_COLOR: Color = Color::from_rgb8(110, 225, 130);
const STATUS_CONNECTING_COLOR: Color = Color::from_rgb8(240, 205, 90);
const STATUS_TIMEOUT_COLOR: Color = Color::from_rgb8(238, 154, 64);
const STATUS_FAILED_COLOR: Color = Color::from_rgb8(230, 88, 88);
const ROW_SELECTED_BG: Color = Color::from_rgba(0.14, 0.30, 0.56, 0.85);
const ROW_HOVER_BG: Color = Color::from_rgba(0.18, 0.24, 0.36, 0.65);
const ROW_ALT_BG: Color = Color::from_rgba(0.05, 0.07, 0.10, 0.55);
const HEADER_BG: Color = Color::from_rgba(0.08, 0.10, 0.14, 0.85);
const INPUT_BG: Color = Color::from_rgba(0.04, 0.05, 0.08, 0.88);
const MODAL_BACKDROP: Color = Color::from_rgba(0.0, 0.0, 0.0, 0.68);
const PROGRESS_TRACK_BG: Color = Color::from_rgba(0.06, 0.08, 0.12, 0.90);
const PROGRESS_FILL_BG: Color = Color::from_rgb8(76, 175, 102);

// Modal design rectangles at 1024 x 768 (scaled to any logical viewport, e.g. 800 x 600).
const RECT_COMPACT_MODAL: [f32; 4] = [252.0, 214.0, 772.0, 554.0];

/// The lobby's own message boxes at 1024 x 768, measured from the lobby's frames (GenericDialog.cfg around
/// OkCancelDialog.cfg's body label and option buttons): the frame, then each button's rectangle. The Yes / No (OK /
/// Cancel) question (`ShowOkCancel`, a 2-line body) and the OK message (`ShowError`).
const LOBBY_QUESTION_FRAME: [f32; 4] = [357.0, 298.0, 668.0, 470.0];
const LOBBY_QUESTION_BUTTONS: [[f32; 4]; 2] = [[402.0, 421.0, 502.0, 450.0], [522.0, 421.0, 622.0, 450.0]];
const LOBBY_MESSAGE_FRAME: [f32; 4] = [317.0, 298.0, 708.0, 470.0];
const LOBBY_MESSAGE_BUTTON: [f32; 4] = [462.0, 421.0, 562.0, 450.0];
/// The lobby's one-input prompts (PasswordDialog.cfg / LANNameDialog.cfg: a 150-wide input over two 100-wide
/// buttons) and the LAN port prompt (LANPortDialog.cfg), measured at 1024 x 768.
const LOBBY_PROMPT_FRAME: [f32; 4] = [377.0, 324.0, 647.0, 443.0];
const LOBBY_PORT_FRAME: [f32; 4] = [363.0, 299.0, 661.0, 469.0];

/// One button of a lobby message box: its probe key, label, message and rectangle (1024 x 768).
struct BoxButton {
    key: &'static str,
    label: String,
    on_press: Message,
    rect: [f32; 4],
}
const RECT_MEDIUM_MODAL: [f32; 4] = [182.0, 128.0, 842.0, 640.0];
const RECT_LARGE_MODAL: [f32; 4] = [112.0, 72.0, 912.0, 696.0];
const RECT_NESTED_CONFIRM: [f32; 4] = [282.0, 254.0, 742.0, 514.0];

// =====================================================================================================================
// 1. Direct Connect Dialog
// =====================================================================================================================

/// One saved or recent Direct Connect host entry.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DirectConnectEntry {
    pub name: String,
    pub address: String,
    pub port: u16,
}

/// What keeps a Direct Connect address from being used.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DirectConnectError {
    /// no address
    NoHost,
    /// a port outside `1..=65535`
    BadPort,
}

/// Direct Connect modal state: IP/hostname, port, saved/recent IP history with Add/Remove/Select.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DirectConnectDialog {
    pub entry_name: String,
    pub host_input: String,
    pub port_input: String,
    pub default_port: u16,
    pub history: Vec<DirectConnectEntry>,
    pub selected_history: Option<usize>,
}

impl Default for DirectConnectDialog {
    fn default() -> Self {
        Self::new(DEFAULT_GAME_PORT, Vec::new())
    }
}

impl DirectConnectDialog {
    pub fn new(default_port: u16, history: Vec<DirectConnectEntry>) -> Self {
        let selected_history = (!history.is_empty()).then_some(0);
        let (entry_name, host_input, port_input) = if let Some(first) = history.first() {
            (first.name.clone(), first.address.clone(), first.port.to_string())
        } else {
            (String::new(), String::new(), default_port.to_string())
        };
        DirectConnectDialog { entry_name, host_input, port_input, default_port, history, selected_history }
    }

    /// Parses the port input string; empty falls back to `default_port`, otherwise requires `1..=65535`.
    pub fn parsed_port(&self) -> Result<u16, DirectConnectError> {
        let trimmed = self.port_input.trim();
        if trimmed.is_empty() {
            return Ok(self.default_port);
        }
        match trimmed.parse::<u32>() {
            Ok(p) if (1..=65535).contains(&p) => Ok(p as u16),
            _ => Err(DirectConnectError::BadPort),
        }
    }

    /// Validates host and port: `Ok((host, port))`, or what is wrong (Connect and Add stay disabled).
    pub fn validate(&self) -> Result<(String, u16), DirectConnectError> {
        let host = self.host_input.trim();
        if host.is_empty() {
            return Err(DirectConnectError::NoHost);
        }
        let port = self.parsed_port()?;
        Ok((host.to_owned(), port))
    }

    pub fn can_connect(&self) -> bool {
        self.validate().is_ok()
    }
}

// =====================================================================================================================
// 2. LAN Name & LAN Port Dialogs
// =====================================================================================================================

/// Player LAN name entry modal (`LanNameDialog`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LanNameDialog {
    pub name_input: String,
}

impl LanNameDialog {
    pub fn new(initial_name: impl Into<String>) -> Self {
        LanNameDialog { name_input: initial_name.into() }
    }

    pub fn is_valid(&self) -> bool {
        !self.name_input.trim().is_empty()
    }
}

/// Validation result for [`LanPortDialog`], mirroring `ee_won_lobby::dialogs::lan_port_ok`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LanPortError {
    Empty,
    NotANumber,
    OutOfRange,
    ClashesWithGamePort(u16),
}

/// Exact port validation matching `ee_won_lobby::dialogs::lan_port_ok(port, game_port)`:
/// port must be in `5000..=65535` and must not clash with `game_port`.
pub fn validate_lan_port(port_input: &str, game_port: u16) -> Result<u16, LanPortError> {
    let trimmed = port_input.trim();
    if trimmed.is_empty() {
        return Err(LanPortError::Empty);
    }
    let parsed: i32 = trimmed.parse().map_err(|_| LanPortError::NotANumber)?;
    if parsed <= 4999 || parsed >= 65536 {
        return Err(LanPortError::OutOfRange);
    }
    if parsed == i32::from(game_port) {
        return Err(LanPortError::ClashesWithGamePort(game_port));
    }
    Ok(parsed as u16)
}

/// LAN broadcast port entry modal (`LanPortDialog`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LanPortDialog {
    pub port_input: String,
    pub game_port: u16,
}

impl Default for LanPortDialog {
    fn default() -> Self {
        Self::new(DEFAULT_LAN_PORT, DEFAULT_GAME_PORT)
    }
}

impl LanPortDialog {
    pub fn new(lan_port: u16, game_port: u16) -> Self {
        LanPortDialog { port_input: lan_port.to_string(), game_port }
    }

    pub fn validate(&self) -> Result<u16, LanPortError> {
        validate_lan_port(&self.port_input, self.game_port)
    }

    pub fn is_valid(&self) -> bool {
        self.validate().is_ok()
    }
}

// =====================================================================================================================
// 3. Password & Add Friend Dialogs
// =====================================================================================================================

/// Masked password entry modal (`PasswordDialog`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PasswordDialog {
    pub prompt: String,
    pub password_input: String,
}

impl PasswordDialog {
    pub fn new(prompt: impl Into<String>) -> Self {
        PasswordDialog { prompt: prompt.into(), password_input: String::new() }
    }

    /// `PasswordDialog::CheckInput`: OK disabled when empty.
    pub fn is_valid(&self) -> bool {
        !self.password_input.is_empty()
    }
}

/// Add Friend username prompt modal (`AddFriendDialog`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct AddFriendDialog {
    pub username_input: String,
}

impl AddFriendDialog {
    pub fn new() -> Self {
        AddFriendDialog { username_input: String::new() }
    }

    /// `AddFriendDialog::CheckInput`: username must be non-empty.
    pub fn is_valid(&self) -> bool {
        !self.username_input.trim().is_empty()
    }
}

// =====================================================================================================================
// 4. Choose Network Adapter Dialog
// =====================================================================================================================

/// One selectable network adapter row (`ChooseNetworkAdapterDialog`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct NetworkAdapterEntry {
    /// Host IPv4 address in host/WON order; `0` represents the default system adapter.
    pub host: u32,
    /// Human-readable interface name (empty: the lobby's unknown adapter text).
    pub name: String,
    /// Formatted IP address text (empty for Default `0`).
    pub ip_text: String,
}

impl NetworkAdapterEntry {
    /// The name shown: the lobby's default adapter text for `0`, its unknown text for an adapter without a name.
    pub fn display_name<'a>(&'a self, t: &'a Texts) -> &'a str {
        if self.host == 0 {
            &t.adapter_default
        } else if self.name.trim().is_empty() {
            &t.adapter_unknown
        } else {
            &self.name
        }
    }
}

/// Choose Network Adapter modal (`ChooseNetworkAdapterDialog`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ChooseNetworkAdapterDialog {
    pub adapters: Vec<NetworkAdapterEntry>,
    pub selected: Option<usize>,
    pub local_host: u32,
}

impl Default for ChooseNetworkAdapterDialog {
    fn default() -> Self {
        Self::new(Vec::new(), 0)
    }
}

impl ChooseNetworkAdapterDialog {
    /// Builds the adapter list, ensuring Default (`0`) is always present and sorted first
    /// (matching `NetworkAdapterListItem::Compare` / `ChooseNetworkAdapterDialog::Reset`).
    pub fn new(mut detected: Vec<NetworkAdapterEntry>, local_host: u32) -> Self {
        if !detected.iter().any(|a| a.host == 0) {
            detected.insert(0, NetworkAdapterEntry { host: 0, name: String::new(), ip_text: String::new() });
        }
        detected.sort_by(|a, b| match (a.host == 0, b.host == 0) {
            (true, true) => std::cmp::Ordering::Equal,
            (true, false) => std::cmp::Ordering::Less,
            (false, true) => std::cmp::Ordering::Greater,
            // named adapters by name, the unnamed (the lobby's unknown text) after them
            (false, false) => {
                (a.name.trim().is_empty(), &a.name, a.host).cmp(&(b.name.trim().is_empty(), &b.name, b.host))
            }
        });
        let selected = detected.iter().position(|a| a.host == local_host).or(Some(0));
        ChooseNetworkAdapterDialog { adapters: detected, selected, local_host }
    }

    /// Matches `ee_won_lobby::dialogs::selected_address`: selected adapter's host, or `local_host` if none selected.
    pub fn selected_address(&self) -> u32 {
        self.selected.and_then(|i| self.adapters.get(i)).map(|a| a.host).unwrap_or(self.local_host)
    }
}

// =====================================================================================================================
// 5. Lobby Options / Preferences Dialog
// =====================================================================================================================

/// Active tab inside [`LobbyOptionsDialog`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum OptionsTab {
    /// `LobbyOptions.CommonOptionsTitle`
    #[default]
    General,
    /// `LobbyGlobal.Advanced`: the chat's options
    Chat,
    /// `UserListTabCtrl.Friends`: the friends and ignore lists
    Friends,
}

/// Persisted WON Lobby preferences edited in [`LobbyOptionsDialog`] (aligned with `ee_won_lobby::prefsobj`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LobbyPreferences {
    pub show_games_in_progress: bool,
    pub lobby_sound_effects: bool,
    pub lobby_music: bool,
    pub chat_sound_effects: bool,
    pub staging_sound_effects: bool,
    pub show_confirmations: bool,
    pub auto_ping_games: bool,
    pub filter_dirty_words: bool,
    pub anonymous_to_friends: bool,
    pub friends: Vec<String>,
    pub ignored: Vec<String>,
}

impl Default for LobbyPreferences {
    fn default() -> Self {
        LobbyPreferences {
            show_games_in_progress: true,
            lobby_sound_effects: true,
            lobby_music: true,
            chat_sound_effects: true,
            staging_sound_effects: true,
            show_confirmations: true,
            auto_ping_games: true,
            filter_dirty_words: true,
            anonymous_to_friends: false,
            friends: Vec::new(),
            ignored: Vec::new(),
        }
    }
}

/// Lobby Options / Preferences modal.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LobbyOptionsDialog {
    pub active_tab: OptionsTab,
    pub prefs: LobbyPreferences,
    pub friend_input: String,
    pub selected_friend: Option<usize>,
    pub ignore_input: String,
    pub selected_ignore: Option<usize>,
}

impl LobbyOptionsDialog {
    pub fn new(prefs: LobbyPreferences) -> Self {
        let selected_friend = (!prefs.friends.is_empty()).then_some(0);
        let selected_ignore = (!prefs.ignored.is_empty()).then_some(0);
        LobbyOptionsDialog {
            active_tab: OptionsTab::General,
            prefs,
            friend_input: String::new(),
            selected_friend,
            ignore_input: String::new(),
            selected_ignore,
        }
    }
}

// =====================================================================================================================
// 6. Launch / Connection Wait Dialog (EELobbyConnectDialog)
// =====================================================================================================================

/// Per-player peer connection state during game launch.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ConnectPlayerState {
    #[default]
    Connecting,
    Connected,
    TimedOut,
    Failed,
}

impl ConnectPlayerState {
    /// The state in the lobby's words.
    pub fn label(self, t: &Texts) -> &str {
        match self {
            ConnectPlayerState::Connecting => &t.state_connecting,
            ConnectPlayerState::Connected => &t.state_connected,
            ConnectPlayerState::TimedOut => &t.state_timed_out,
            ConnectPlayerState::Failed => &t.state_failed,
        }
    }

    pub const fn color(self) -> Color {
        match self {
            ConnectPlayerState::Connecting => STATUS_CONNECTING_COLOR,
            ConnectPlayerState::Connected => STATUS_CONNECTED_COLOR,
            ConnectPlayerState::TimedOut => STATUS_TIMEOUT_COLOR,
            ConnectPlayerState::Failed => STATUS_FAILED_COLOR,
        }
    }
}

/// One player row in [`ConnectWaitDialog`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConnectPlayerRow {
    pub slot: u8,
    pub name: String,
    pub ping_ms: Option<u16>,
    pub state: ConnectPlayerState,
}

/// Launch / Connection Wait modal (`EELobbyConnectDialog`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ConnectWaitDialog {
    pub game_name: String,
    pub is_host: bool,
    pub players: Vec<ConnectPlayerRow>,
    pub status_text: String,
}

impl ConnectWaitDialog {
    pub fn new(game_name: impl Into<String>, is_host: bool, players: Vec<ConnectPlayerRow>) -> Self {
        ConnectWaitDialog { game_name: game_name.into(), is_host, players, status_text: String::new() }
    }

    /// Updates a player's connection state and optional ping by slot.
    pub fn set_player_state(&mut self, slot: u8, state: ConnectPlayerState, ping_ms: Option<u16>) -> bool {
        if let Some(p) = self.players.iter_mut().find(|p| p.slot == slot) {
            p.state = state;
            if ping_ms.is_some() {
                p.ping_ms = ping_ms;
            }
            true
        } else {
            false
        }
    }

    pub fn connected_counts(&self) -> (usize, usize) {
        let connected = self.players.iter().filter(|p| p.state == ConnectPlayerState::Connected).count();
        (connected, self.players.len())
    }

    pub fn all_connected(&self) -> bool {
        !self.players.is_empty() && self.players.iter().all(|p| p.state == ConnectPlayerState::Connected)
    }

    pub fn has_failure(&self) -> bool {
        self.players.iter().any(|p| matches!(p.state, ConnectPlayerState::TimedOut | ConnectPlayerState::Failed))
    }

    pub fn progress_fraction(&self) -> f32 {
        let (done, total) = self.connected_counts();
        if total == 0 {
            0.0
        } else {
            (done as f32 / total as f32).clamp(0.0, 1.0)
        }
    }
}

// =====================================================================================================================
// 7. Lobby Saved-Game File Dialog (EELobbyFileDialog)
// =====================================================================================================================

/// One multiplayer saved-game entry in [`LobbyFileDialog`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SavedGameEntry {
    pub name: String,
    pub map: String,
    pub date: String,
    pub players: String,
    pub path: String,
}

/// Lobby Saved-Game File modal (`EELobbyFileDialog`) with nested Yes/No delete confirmation.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LobbyFileDialog {
    pub files: Vec<SavedGameEntry>,
    pub selected: Option<usize>,
    /// Index of the file currently awaiting Yes/No delete confirmation.
    pub confirm_delete: Option<usize>,
}

impl LobbyFileDialog {
    pub fn new(files: Vec<SavedGameEntry>) -> Self {
        let selected = (!files.is_empty()).then_some(0);
        LobbyFileDialog { files, selected, confirm_delete: None }
    }

    pub fn selected_file(&self) -> Option<&SavedGameEntry> {
        self.selected.and_then(|i| self.files.get(i))
    }
}

// =====================================================================================================================
// 8. Status, OK/Cancel, Yes/No & Error Modals
// =====================================================================================================================

/// Blocking status modal (`StatusDialog`), optionally cancellable.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct StatusDialog {
    pub title: String,
    pub message: String,
    pub cancellable: bool,
}

impl StatusDialog {
    pub fn new(title: impl Into<String>, message: impl Into<String>, cancellable: bool) -> Self {
        StatusDialog { title: title.into(), message: message.into(), cancellable }
    }
}

/// Button style for [`ConfirmDialog`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ConfirmStyle {
    #[default]
    OkCancel,
    YesNo,
}

impl ConfirmStyle {
    pub fn confirm_label(self, t: &Texts) -> &str {
        match self {
            ConfirmStyle::OkCancel => &t.ok,
            ConfirmStyle::YesNo => &t.yes,
        }
    }

    pub fn cancel_label(self, t: &Texts) -> &str {
        match self {
            ConfirmStyle::OkCancel => &t.cancel,
            ConfirmStyle::YesNo => &t.no,
        }
    }
}

/// Reusable OK/Cancel or Yes/No confirmation modal (`OkCancelDialog`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ConfirmDialog {
    pub title: String,
    pub body: String,
    pub style: ConfirmStyle,
}

impl ConfirmDialog {
    pub fn ok_cancel(title: impl Into<String>, body: impl Into<String>) -> Self {
        ConfirmDialog { title: title.into(), body: body.into(), style: ConfirmStyle::OkCancel }
    }

    pub fn yes_no(title: impl Into<String>, body: impl Into<String>) -> Self {
        ConfirmDialog { title: title.into(), body: body.into(), style: ConfirmStyle::YesNo }
    }
}

/// WON Lobby error screen (`errscreen.rs`) with error title, details, Retry & Back; without a title or details of
/// its own, the lobby's init failure (`InitFailedCtrl.Title`, `LobbyContainer.InitFailed`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ErrorScreen {
    pub title: String,
    pub details: String,
    pub can_retry: bool,
}

impl Default for ErrorScreen {
    fn default() -> Self {
        Self::new(String::new(), String::new(), true)
    }
}

impl ErrorScreen {
    pub fn new(title: impl Into<String>, details: impl Into<String>, can_retry: bool) -> Self {
        ErrorScreen { title: title.into(), details: details.into(), can_retry }
    }
}

// =====================================================================================================================
// Unified WonDialog, Snapshot, Host Trait, Messages & Actions
// =====================================================================================================================

/// Every WON multiplayer dialog/modal variant.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WonDialog {
    DirectConnect(DirectConnectDialog),
    LanName(LanNameDialog),
    LanPort(LanPortDialog),
    Password(PasswordDialog),
    AddFriend(AddFriendDialog),
    ChooseNetworkAdapter(ChooseNetworkAdapterDialog),
    LobbyOptions(LobbyOptionsDialog),
    ConnectWait(ConnectWaitDialog),
    LobbyFile(LobbyFileDialog),
    Status(StatusDialog),
    Confirm(ConfirmDialog),
    Error(ErrorScreen),
}

impl Default for WonDialog {
    fn default() -> Self {
        WonDialog::Status(StatusDialog::default())
    }
}

/// Host abstraction for reading the active WON dialog snapshot on the UI thread.
pub trait WonDialogsHost {
    /// The lobby's texts (UI thread).
    fn texts(&mut self) -> Texts;
    fn active_dialog(&mut self) -> Option<WonDialog>;
}

/// Immutable snapshot of the active WON dialog sent from the UI thread.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Snapshot {
    pub dialog: WonDialog,
    pub texts: Texts,
}

impl Snapshot {
    pub fn read(host: &mut impl WonDialogsHost) -> Option<Snapshot> {
        let dialog = host.active_dialog()?;
        Some(Snapshot { dialog, texts: host.texts() })
    }
}

/// Widget messages produced by any active [`WonDialog`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Message {
    // Direct Connect
    DirectConnectNameChanged(String),
    DirectConnectHostChanged(String),
    DirectConnectPortChanged(String),
    DirectConnectSelectHistory(usize),
    DirectConnectAddHistory,
    DirectConnectRemoveHistory,
    DirectConnectSubmit,
    DirectConnectCancel,
    // LAN Name
    LanNameChanged(String),
    LanNameOk,
    LanNameCancel,
    // LAN Port
    LanPortChanged(String),
    LanPortOk,
    LanPortCancel,
    // Password
    PasswordChanged(String),
    PasswordOk,
    PasswordCancel,
    // Add Friend
    AddFriendChanged(String),
    AddFriendOk,
    AddFriendCancel,
    // Choose Network Adapter
    AdapterSelect(usize),
    AdapterConfirm,
    AdapterCancel,
    // Lobby Options
    OptionsSelectTab(OptionsTab),
    OptionsToggleShowInProgress,
    OptionsToggleLobbySfx,
    OptionsToggleLobbyMusic,
    OptionsToggleChatSfx,
    OptionsToggleStagingSfx,
    OptionsToggleConfirmations,
    OptionsToggleAutoPing,
    OptionsToggleProfanityFilter,
    OptionsToggleAnonymous,
    OptionsFriendInputChanged(String),
    OptionsSelectFriend(usize),
    OptionsAddFriend,
    OptionsRemoveFriend,
    OptionsIgnoreInputChanged(String),
    OptionsSelectIgnore(usize),
    OptionsAddIgnore,
    OptionsRemoveIgnore,
    OptionsRestoreDefaults,
    OptionsSave,
    OptionsCancel,
    // Connect Wait
    ConnectAbortLaunch,
    ConnectLeaveGame,
    // Lobby File
    FileSelect(usize),
    FileLoad,
    FileRequestDelete,
    FileConfirmDeleteYes,
    FileConfirmDeleteNo,
    FileCancel,
    // Status / Confirm / Error
    StatusCancel,
    ConfirmAccept,
    ConfirmCancel,
    ErrorRetry,
    ErrorBack,
}

/// Actions dispatched from the graphics thread back to the UI thread / WON lobby controller.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    DirectConnect { host: String, port: u16 },
    DirectConnectSaveHistory(Vec<DirectConnectEntry>),
    SetLanName(String),
    SetLanPort(u16),
    SubmitPassword(String),
    AddFriend(String),
    SelectNetworkAdapter(u32),
    SaveLobbyOptions(LobbyPreferences),
    AbortLaunch,
    LeaveGame,
    LoadSavedGame { name: String, path: String },
    DeleteSavedGame { name: String, path: String },
    CancelStatus,
    ConfirmAccepted,
    RetryLobby,
    DismissDialog,
}

impl Action {
    /// Whether this action corresponds to a button click that should play `mButtonDownSound`.
    pub fn plays_click_sound(&self) -> bool {
        !matches!(self, Action::DirectConnectSaveHistory(_))
    }
}

/// Graphics assets for WON dialogs.
#[derive(Clone)]
pub struct Assets {
    pub(super) won: WonSkinAssets,
    button: ButtonSkin,
    controls: ControlSkins,
}

impl Assets {
    #[cfg(test)]
    pub(crate) fn synthetic() -> Assets {
        Assets {
            won: WonSkinAssets::synthetic(),
            button: theme::synthetic_gold_button_skin(),
            controls: theme::synthetic_control_skins(),
        }
    }

    pub fn load() -> Result<Assets, String> {
        let won = WonSkinAssets::load()?;
        let button = theme::load_gold_button_skin()?;
        let controls = theme::load_control_skins()?;
        Ok(Assets { won, button, controls })
    }
}

/// Interactive WON dialogs screen on the graphics thread.
pub struct WonDialogsScreen {
    assets: Assets,
    texts: Texts,
    dialog: WonDialog,
}

impl WonDialogsScreen {
    pub fn new(assets: Assets, texts: Texts, dialog: WonDialog) -> Self {
        WonDialogsScreen { assets, texts, dialog }
    }

    pub fn from_snapshot(assets: Assets, snapshot: Snapshot) -> Self {
        WonDialogsScreen { assets, texts: snapshot.texts, dialog: snapshot.dialog }
    }

    pub fn set_snapshot(&mut self, snapshot: Snapshot) {
        self.texts = snapshot.texts;
        self.dialog = snapshot.dialog;
    }

    pub fn set_dialog(&mut self, dialog: WonDialog) {
        self.dialog = dialog;
    }

    pub fn dialog(&self) -> &WonDialog {
        &self.dialog
    }

    pub fn dialog_mut(&mut self) -> &mut WonDialog {
        &mut self.dialog
    }

    /// Processes a widget [`Message`], mutating dialog state and returning any [`Action`]s.
    pub fn update(&mut self, msg: Message) -> Vec<Action> {
        match (&mut self.dialog, msg) {
            // ---- Direct Connect
            (WonDialog::DirectConnect(d), Message::DirectConnectNameChanged(v)) => {
                d.entry_name = v.chars().take(32).collect();
                Vec::new()
            }
            (WonDialog::DirectConnect(d), Message::DirectConnectHostChanged(v)) => {
                d.host_input = v.chars().take(64).collect();
                Vec::new()
            }
            (WonDialog::DirectConnect(d), Message::DirectConnectPortChanged(v)) => {
                d.port_input = v.chars().take(8).collect();
                Vec::new()
            }
            (WonDialog::DirectConnect(d), Message::DirectConnectSelectHistory(idx)) => {
                if let Some(entry) = d.history.get(idx).cloned() {
                    d.selected_history = Some(idx);
                    d.entry_name = entry.name;
                    d.host_input = entry.address;
                    d.port_input = entry.port.to_string();
                }
                Vec::new()
            }
            (WonDialog::DirectConnect(d), Message::DirectConnectAddHistory) => {
                let Ok((host, port)) = d.validate() else { return Vec::new() };
                let name = if d.entry_name.trim().is_empty() { host.clone() } else { d.entry_name.trim().to_owned() };
                if let Some(existing) = d.history.iter().position(|e| e.address == host && e.port == port) {
                    d.history[existing].name = name;
                    d.selected_history = Some(existing);
                } else {
                    d.history.push(DirectConnectEntry { name, address: host, port });
                    d.selected_history = Some(d.history.len() - 1);
                }
                vec![Action::DirectConnectSaveHistory(d.history.clone())]
            }
            (WonDialog::DirectConnect(d), Message::DirectConnectRemoveHistory) => {
                let Some(idx) = d.selected_history else { return Vec::new() };
                if idx >= d.history.len() {
                    return Vec::new();
                }
                d.history.remove(idx);
                d.selected_history = if d.history.is_empty() { None } else { Some(idx.min(d.history.len() - 1)) };
                vec![Action::DirectConnectSaveHistory(d.history.clone())]
            }
            (WonDialog::DirectConnect(d), Message::DirectConnectSubmit) => {
                let Ok((host, port)) = d.validate() else { return Vec::new() };
                vec![Action::DirectConnect { host, port }]
            }
            (WonDialog::DirectConnect(_), Message::DirectConnectCancel) => vec![Action::DismissDialog],

            // ---- LAN Name
            (WonDialog::LanName(d), Message::LanNameChanged(v)) => {
                d.name_input = v.chars().take(24).collect();
                Vec::new()
            }
            (WonDialog::LanName(d), Message::LanNameOk) => {
                let trimmed = d.name_input.trim();
                if trimmed.is_empty() {
                    return Vec::new();
                }
                vec![Action::SetLanName(trimmed.to_owned())]
            }
            (WonDialog::LanName(_), Message::LanNameCancel) => vec![Action::DismissDialog],

            // ---- LAN Port
            (WonDialog::LanPort(d), Message::LanPortChanged(v)) => {
                d.port_input = v.chars().take(8).collect();
                Vec::new()
            }
            (WonDialog::LanPort(d), Message::LanPortOk) => match d.validate() {
                Ok(port) => vec![Action::SetLanPort(port)],
                Err(_) => Vec::new(),
            },
            (WonDialog::LanPort(_), Message::LanPortCancel) => vec![Action::DismissDialog],

            // ---- Password
            (WonDialog::Password(d), Message::PasswordChanged(v)) => {
                d.password_input = v.chars().take(32).collect();
                Vec::new()
            }
            (WonDialog::Password(d), Message::PasswordOk) => {
                if !d.is_valid() {
                    return Vec::new();
                }
                vec![Action::SubmitPassword(d.password_input.clone())]
            }
            (WonDialog::Password(_), Message::PasswordCancel) => vec![Action::DismissDialog],

            // ---- Add Friend
            (WonDialog::AddFriend(d), Message::AddFriendChanged(v)) => {
                d.username_input = v.chars().take(32).collect();
                Vec::new()
            }
            (WonDialog::AddFriend(d), Message::AddFriendOk) => {
                let trimmed = d.username_input.trim();
                if trimmed.is_empty() {
                    return Vec::new();
                }
                vec![Action::AddFriend(trimmed.to_owned())]
            }
            (WonDialog::AddFriend(_), Message::AddFriendCancel) => vec![Action::DismissDialog],

            // ---- Choose Network Adapter
            (WonDialog::ChooseNetworkAdapter(d), Message::AdapterSelect(idx)) => {
                if idx < d.adapters.len() {
                    d.selected = Some(idx);
                }
                Vec::new()
            }
            (WonDialog::ChooseNetworkAdapter(d), Message::AdapterConfirm) => {
                vec![Action::SelectNetworkAdapter(d.selected_address())]
            }
            (WonDialog::ChooseNetworkAdapter(_), Message::AdapterCancel) => vec![Action::DismissDialog],

            // ---- Lobby Options
            (WonDialog::LobbyOptions(d), Message::OptionsSelectTab(tab)) => {
                d.active_tab = tab;
                Vec::new()
            }
            (WonDialog::LobbyOptions(d), Message::OptionsToggleShowInProgress) => {
                d.prefs.show_games_in_progress = !d.prefs.show_games_in_progress;
                Vec::new()
            }
            (WonDialog::LobbyOptions(d), Message::OptionsToggleLobbySfx) => {
                d.prefs.lobby_sound_effects = !d.prefs.lobby_sound_effects;
                Vec::new()
            }
            (WonDialog::LobbyOptions(d), Message::OptionsToggleLobbyMusic) => {
                d.prefs.lobby_music = !d.prefs.lobby_music;
                Vec::new()
            }
            (WonDialog::LobbyOptions(d), Message::OptionsToggleChatSfx) => {
                d.prefs.chat_sound_effects = !d.prefs.chat_sound_effects;
                Vec::new()
            }
            (WonDialog::LobbyOptions(d), Message::OptionsToggleStagingSfx) => {
                d.prefs.staging_sound_effects = !d.prefs.staging_sound_effects;
                Vec::new()
            }
            (WonDialog::LobbyOptions(d), Message::OptionsToggleConfirmations) => {
                d.prefs.show_confirmations = !d.prefs.show_confirmations;
                Vec::new()
            }
            (WonDialog::LobbyOptions(d), Message::OptionsToggleAutoPing) => {
                d.prefs.auto_ping_games = !d.prefs.auto_ping_games;
                Vec::new()
            }
            (WonDialog::LobbyOptions(d), Message::OptionsToggleProfanityFilter) => {
                d.prefs.filter_dirty_words = !d.prefs.filter_dirty_words;
                Vec::new()
            }
            (WonDialog::LobbyOptions(d), Message::OptionsToggleAnonymous) => {
                d.prefs.anonymous_to_friends = !d.prefs.anonymous_to_friends;
                Vec::new()
            }
            (WonDialog::LobbyOptions(d), Message::OptionsFriendInputChanged(v)) => {
                d.friend_input = v.chars().take(32).collect();
                Vec::new()
            }
            (WonDialog::LobbyOptions(d), Message::OptionsSelectFriend(idx)) => {
                if idx < d.prefs.friends.len() {
                    d.selected_friend = Some(idx);
                }
                Vec::new()
            }
            (WonDialog::LobbyOptions(d), Message::OptionsAddFriend) => {
                let name = d.friend_input.trim().to_owned();
                if !name.is_empty() && !d.prefs.friends.iter().any(|f| f.eq_ignore_ascii_case(&name)) {
                    d.prefs.friends.push(name);
                    d.selected_friend = Some(d.prefs.friends.len() - 1);
                    d.friend_input.clear();
                }
                Vec::new()
            }
            (WonDialog::LobbyOptions(d), Message::OptionsRemoveFriend) => {
                if let Some(idx) = d.selected_friend {
                    if idx < d.prefs.friends.len() {
                        d.prefs.friends.remove(idx);
                        d.selected_friend =
                            if d.prefs.friends.is_empty() { None } else { Some(idx.min(d.prefs.friends.len() - 1)) };
                    }
                }
                Vec::new()
            }
            (WonDialog::LobbyOptions(d), Message::OptionsIgnoreInputChanged(v)) => {
                d.ignore_input = v.chars().take(32).collect();
                Vec::new()
            }
            (WonDialog::LobbyOptions(d), Message::OptionsSelectIgnore(idx)) => {
                if idx < d.prefs.ignored.len() {
                    d.selected_ignore = Some(idx);
                }
                Vec::new()
            }
            (WonDialog::LobbyOptions(d), Message::OptionsAddIgnore) => {
                let name = d.ignore_input.trim().to_owned();
                if !name.is_empty() && !d.prefs.ignored.iter().any(|f| f.eq_ignore_ascii_case(&name)) {
                    d.prefs.ignored.push(name);
                    d.selected_ignore = Some(d.prefs.ignored.len() - 1);
                    d.ignore_input.clear();
                }
                Vec::new()
            }
            (WonDialog::LobbyOptions(d), Message::OptionsRemoveIgnore) => {
                if let Some(idx) = d.selected_ignore {
                    if idx < d.prefs.ignored.len() {
                        d.prefs.ignored.remove(idx);
                        d.selected_ignore =
                            if d.prefs.ignored.is_empty() { None } else { Some(idx.min(d.prefs.ignored.len() - 1)) };
                    }
                }
                Vec::new()
            }
            (WonDialog::LobbyOptions(d), Message::OptionsRestoreDefaults) => {
                let friends = d.prefs.friends.clone();
                let ignored = d.prefs.ignored.clone();
                d.prefs = LobbyPreferences { friends, ignored, ..LobbyPreferences::default() };
                Vec::new()
            }
            (WonDialog::LobbyOptions(d), Message::OptionsSave) => vec![Action::SaveLobbyOptions(d.prefs.clone())],
            (WonDialog::LobbyOptions(_), Message::OptionsCancel) => vec![Action::DismissDialog],

            // ---- Connect Wait
            (WonDialog::ConnectWait(d), Message::ConnectAbortLaunch) => {
                if d.is_host {
                    vec![Action::AbortLaunch]
                } else {
                    Vec::new()
                }
            }
            (WonDialog::ConnectWait(_), Message::ConnectLeaveGame) => vec![Action::LeaveGame],

            // ---- Lobby File
            (WonDialog::LobbyFile(d), Message::FileSelect(idx)) => {
                if d.confirm_delete.is_none() && idx < d.files.len() {
                    d.selected = Some(idx);
                }
                Vec::new()
            }
            (WonDialog::LobbyFile(d), Message::FileLoad) => {
                if d.confirm_delete.is_some() {
                    return Vec::new();
                }
                let Some(entry) = d.selected_file() else { return Vec::new() };
                vec![Action::LoadSavedGame { name: entry.name.clone(), path: entry.path.clone() }]
            }
            (WonDialog::LobbyFile(d), Message::FileRequestDelete) => {
                if let Some(idx) = d.selected {
                    if idx < d.files.len() {
                        d.confirm_delete = Some(idx);
                    }
                }
                Vec::new()
            }
            (WonDialog::LobbyFile(d), Message::FileConfirmDeleteYes) => {
                let Some(idx) = d.confirm_delete.take() else { return Vec::new() };
                if idx >= d.files.len() {
                    return Vec::new();
                }
                let removed = d.files.remove(idx);
                d.selected = if d.files.is_empty() { None } else { Some(idx.min(d.files.len() - 1)) };
                vec![Action::DeleteSavedGame { name: removed.name, path: removed.path }]
            }
            (WonDialog::LobbyFile(d), Message::FileConfirmDeleteNo) => {
                d.confirm_delete = None;
                Vec::new()
            }
            (WonDialog::LobbyFile(d), Message::FileCancel) => {
                if d.confirm_delete.is_some() {
                    d.confirm_delete = None;
                    Vec::new()
                } else {
                    vec![Action::DismissDialog]
                }
            }

            // ---- Status / Confirm / Error
            (WonDialog::Status(d), Message::StatusCancel) => {
                if d.cancellable {
                    vec![Action::CancelStatus]
                } else {
                    Vec::new()
                }
            }
            (WonDialog::Confirm(_), Message::ConfirmAccept) => vec![Action::ConfirmAccepted],
            (WonDialog::Confirm(_), Message::ConfirmCancel) => vec![Action::DismissDialog],
            (WonDialog::Error(d), Message::ErrorRetry) => {
                if d.can_retry {
                    vec![Action::RetryLobby]
                } else {
                    Vec::new()
                }
            }
            (WonDialog::Error(_), Message::ErrorBack) => vec![Action::DismissDialog],

            _ => Vec::new(),
        }
    }

    /// Builds the iced view tree for the active WON dialog at logical `size`.
    pub fn view<R: UiRenderer + 'static>(&self, size: Size) -> Element<'_, Message, R> {
        let (sx, sy) = (size.width / DESIGN.width, size.height / DESIGN.height);
        let bg: Element<'_, Message, R> = image(self.assets.won.fleet_bg.clone())
            .width(Length::Fill)
            .height(Length::Fill)
            .content_fit(iced_core::ContentFit::Fill)
            .into();
        let backdrop: Element<'_, Message, R> = container(Space::new().width(Length::Fill).height(Length::Fill))
            .width(Length::Fill)
            .height(Length::Fill)
            .style(|_| container::Style { background: Some(MODAL_BACKDROP.into()), ..Default::default() })
            .into();

        let mut layers: Vec<Element<'_, Message, R>> =
            // the lobby's prompts and message boxes stand over the lobby's screen (its iced screen under this one in the
            // stack), as the lobby's own modal dialogs do: no backdrop of their own
            if matches!(
                self.dialog,
                WonDialog::AddFriend(_)
                    | WonDialog::Password(_)
                    | WonDialog::Error(_)
                    | WonDialog::Confirm(_)
                    | WonDialog::Status(_)
                    | WonDialog::LanName(_)
                    | WonDialog::LanPort(_)
            ) {
                Vec::new()
            } else {
                vec![bg, backdrop]
            };
        match &self.dialog {
            WonDialog::DirectConnect(d) => self.push_direct_connect(&mut layers, d, size, sx, sy),
            WonDialog::LanName(d) => self.push_lan_name(&mut layers, d, size, sx, sy),
            WonDialog::LanPort(d) => self.push_lan_port(&mut layers, d, size, sx, sy),
            WonDialog::Password(d) => self.push_password(&mut layers, d, size, sx, sy),
            WonDialog::AddFriend(d) => self.push_add_friend(&mut layers, d, size, sx, sy),
            WonDialog::ChooseNetworkAdapter(d) => self.push_choose_adapter(&mut layers, d, size, sx, sy),
            WonDialog::LobbyOptions(d) => self.push_lobby_options(&mut layers, d, size, sx, sy),
            WonDialog::ConnectWait(d) => self.push_connect_wait(&mut layers, d, size, sx, sy),
            WonDialog::LobbyFile(d) => self.push_lobby_file(&mut layers, d, size, sx, sy),
            WonDialog::Status(d) => self.push_status(&mut layers, d, size, sx, sy),
            WonDialog::Confirm(d) => self.push_confirm(&mut layers, d, size, sx, sy),
            WonDialog::Error(d) => self.push_error(&mut layers, d, size, sx, sy),
        }
        Stack::with_children(layers).width(Length::Fill).height(Length::Fill).into()
    }

    // =================================================================================================================
    // Dialog View Builders
    // =================================================================================================================

    fn push_direct_connect<'a, R: UiRenderer + 'static>(
        &'a self,
        layers: &mut Vec<Element<'a, Message, R>>,
        d: &'a DirectConnectDialog,
        size: Size,
        sx: f32,
        sy: f32,
    ) {
        let font_bold = theme::sans(iced_core::font::Weight::Bold);
        let font_norm = theme::sans(iced_core::font::Weight::Normal);
        let modal_rect = theme::scale_rect(RECT_MEDIUM_MODAL, size);
        layers.push(place_rect(NineSlicePanel::new(self.assets.won.dialog_back.clone(), sx, sy), modal_rect));

        let t = &self.texts;
        let validation = d.validate();
        let name_edit = ProbeWrap::new(
            "won_dc_name",
            d.entry_name.clone(),
            text_input("", &d.entry_name)
                .on_input(Message::DirectConnectNameChanged)
                .size((13.0 * sy).max(10.0))
                .font(font_norm)
                .padding([5.0 * sy, 8.0 * sx])
                .style(input_style),
        );
        let host_edit = ProbeWrap::new(
            "won_dc_host",
            d.host_input.clone(),
            text_input("", &d.host_input)
                .on_input(Message::DirectConnectHostChanged)
                .on_submit(Message::DirectConnectSubmit)
                .size((13.0 * sy).max(10.0))
                .font(font_norm)
                .padding([5.0 * sy, 8.0 * sx])
                .style(input_style),
        );
        let default_port = d.default_port.to_string();
        let port_edit = ProbeWrap::new(
            "won_dc_port",
            d.port_input.clone(),
            text_input(&default_port, &d.port_input)
                .on_input(Message::DirectConnectPortChanged)
                .on_submit(Message::DirectConnectSubmit)
                .size((13.0 * sy).max(10.0))
                .font(font_norm)
                .padding([5.0 * sy, 8.0 * sx])
                .style(input_style),
        );

        let small_flat = theme::flat_button_skin(0.65, (13.0 * sy).max(10.0));
        let mut add_btn = FlatButton::new(small_flat.clone(), "won_dc_add", t.add.clone());
        if validation.is_ok() {
            add_btn = add_btn.on_press(Message::DirectConnectAddHistory);
        }
        let mut remove_btn = FlatButton::new(small_flat.clone(), "won_dc_remove", t.remove.clone());
        if d.selected_history.is_some() {
            remove_btn = remove_btn.on_press(Message::DirectConnectRemoveHistory);
        }

        let mut history_rows = column![].spacing(3.0 * sy).width(Length::Fill);
        for (idx, entry) in d.history.iter().enumerate() {
            let selected = d.selected_history == Some(idx);
            let row_view = row![
                text(entry.name.clone())
                    .size((13.0 * sy).max(10.0))
                    .font(if selected { font_bold } else { font_norm })
                    .color(Color::WHITE)
                    .width(Length::FillPortion(3)),
                text(format!("{}:{}", entry.address, entry.port))
                    .size((13.0 * sy).max(10.0))
                    .font(font_norm)
                    .color(SUBHEADER_COLOR)
                    .width(Length::FillPortion(3)),
            ]
            .padding([5.0 * sy, 10.0 * sx]);
            let btn = selectable_row_button(row_view, selected, idx % 2 == 1, Message::DirectConnectSelectHistory(idx));
            let item: Element<'_, Message, R> = if let Some(&key) = DC_HISTORY_KEYS.get(idx) {
                ProbeWrap::new(key, entry.name.clone(), btn).into()
            } else {
                btn
            };
            history_rows = history_rows.push(item);
        }

        let history_box = container(scrollable(history_rows).width(Length::Fill).height(Length::Fill))
            .width(Length::Fill)
            .height(Length::Fill)
            .padding([4.0 * sy, 4.0 * sx])
            .style(list_box_style);

        // an unusable address or port shows as the input's red border
        let bad_port = matches!(validation, Err(DirectConnectError::BadPort));

        let btn_skin = scaled_button_skin(&self.assets.button, sy);
        let mut connect_btn = SkinnedButton::new(btn_skin.clone(), "won_dc_connect", t.connect.clone());
        if validation.is_ok() {
            connect_btn = connect_btn.on_press(Message::DirectConnectSubmit);
        }
        let cancel_btn =
            SkinnedButton::new(btn_skin, "won_dc_cancel", t.cancel.clone()).on_press(Message::DirectConnectCancel);

        let field_h = 30.0 * sy;
        let body = column![
            centered_title(&t.direct_connect_title, sy, font_bold),
            Space::new().height(12.0 * sy),
            row![
                text(t.direct_connect_name.clone())
                    .size((13.0 * sy).max(10.0))
                    .font(font_bold)
                    .color(Color::WHITE)
                    .width(Length::Fixed(96.0 * sx)),
                container(name_edit).width(Length::Fill).height(Length::Fixed(field_h)),
            ]
            .align_y(alignment::Vertical::Center),
            Space::new().height(8.0 * sy),
            row![
                text(t.direct_connect_address.clone())
                    .size((13.0 * sy).max(10.0))
                    .font(font_bold)
                    .color(Color::WHITE)
                    .width(Length::Fixed(96.0 * sx)),
                container(host_edit).width(Length::FillPortion(4)).height(Length::Fixed(field_h)),
                text(":")
                    .size((13.0 * sy).max(10.0))
                    .font(font_bold)
                    .color(Color::WHITE)
                    .width(Length::Fixed(14.0 * sx))
                    .align_x(alignment::Horizontal::Center),
                container(port_edit)
                    .width(Length::Fixed(92.0 * sx))
                    .height(Length::Fixed(field_h))
                    .style(move |_| error_frame(bad_port)),
            ]
            .align_y(alignment::Vertical::Center),
            Space::new().height(26.0 * sy),
            row![
                text(t.direct_connect.clone()).size((14.0 * sy).max(10.0)).font(font_bold).color(SUBHEADER_COLOR),
                Space::new().width(Length::Fill),
                container(add_btn).width(Length::Fixed(86.0 * sx)).height(Length::Fixed(28.0 * sy)),
                Space::new().width(8.0 * sx),
                container(remove_btn).width(Length::Fixed(96.0 * sx)).height(Length::Fixed(28.0 * sy)),
            ]
            .align_y(alignment::Vertical::Center),
            Space::new().height(6.0 * sy),
            history_box,
            Space::new().height(14.0 * sy),
            row![
                Space::new().width(Length::Fill),
                container(connect_btn).width(Length::Fixed(164.0 * sx)).height(Length::Fixed(40.0 * sy)),
                Space::new().width(24.0 * sx),
                container(cancel_btn).width(Length::Fixed(164.0 * sx)).height(Length::Fixed(40.0 * sy)),
                Space::new().width(Length::Fill),
            ]
            .align_y(alignment::Vertical::Center),
        ]
        .padding([20.0 * sy, 26.0 * sx])
        .width(Length::Fill)
        .height(Length::Fill);

        layers.push(place_rect(body, modal_rect));
    }

    /// A lobby prompt's frame, title, close button and separator (GenericDialog.cfg, as [`Self::push_lobby_box`]).
    #[allow(clippy::too_many_arguments)]
    fn push_lobby_frame<'a, R: UiRenderer + 'static>(
        &'a self,
        layers: &mut Vec<Element<'a, Message, R>>,
        frame: [f32; 4],
        title: &str,
        close: Message,
        size: Size,
        sx: f32,
        sy: f32,
    ) {
        let won = &self.assets.won;
        let [left, top, right, _] = frame;
        layers.push(place_design(frame, size, NineSlicePanel::new(won.dialog_back.clone(), sx, sy)));
        layers.push(place_design(
            [left + 30.0, top + 9.0, right - 57.0, top + 29.0],
            size,
            text(title.to_owned())
                .size((15.0 * sy).max(10.0))
                .font(theme::sans(iced_core::font::Weight::Bold))
                .color(Color::WHITE),
        ));
        layers.push(place_design(
            [right - 51.0, top + 9.0, right - 31.0, top + 29.0],
            size,
            WonSpriteButton::new(won.close_button.clone(), Some(close)),
        ));
        layers.push(place_design([left + 25.0, top + 33.0, right - 56.0, top + 36.0], size, EtchedSeparator));
    }

    /// A lobby input (InputBox in a sunken black frame) at `rect` (1024 x 768).
    #[allow(clippy::too_many_arguments)]
    fn push_lobby_input<'a, R: UiRenderer + 'static>(
        layers: &mut Vec<Element<'a, Message, R>>,
        key: &'static str,
        value: &'a str,
        on_input: fn(String) -> Message,
        on_submit: Message,
        rect: [f32; 4],
        size: Size,
        sx: f32,
        sy: f32,
    ) {
        layers.push(place_design(rect, size, SunkenFrame3D { thickness: 1.0, fill: Some(Color::BLACK) }));
        let input = text_input("", value)
            .on_input(on_input)
            .on_submit(on_submit)
            .size((12.0 * sy).max(9.0))
            .font(theme::sans(iced_core::font::Weight::Normal))
            .padding([2.0 * sy, 5.0 * sx])
            .style(|_, _| text_input::Style {
                background: iced_core::Background::Color(Color::TRANSPARENT),
                border: iced_core::Border::default(),
                icon: Color::WHITE,
                placeholder: MUTED_TEXT,
                value: Color::WHITE,
                selection: Color::from_rgb8(49, 106, 197),
            });
        layers.push(place_design(rect, size, ProbeWrap::new(key, value.to_owned(), input)));
    }

    /// An option button of a lobby dialog (enabled when `on_press` is given).
    #[allow(clippy::too_many_arguments)]
    fn push_lobby_button<'a, R: UiRenderer + 'static>(
        &'a self,
        layers: &mut Vec<Element<'a, Message, R>>,
        key: &'static str,
        label: &str,
        on_press: Option<Message>,
        rect: [f32; 4],
        size: Size,
        sx: f32,
        sy: f32,
    ) {
        let btn: Element<'a, Message, R> =
            WonButton::new(self.assets.won.option_button.clone(), label.to_owned(), (12.0 * sy).max(9.0), sx, sy)
                .on_press_maybe(on_press)
                .into();
        layers.push(place_design(rect, size, ProbeWrap::new(key, label.to_owned(), btn)));
    }

    /// The lobby's LANNameDialog (the PasswordDialog's layout: the input the dialog's width, OK / Cancel under it),
    /// measured from the lobby's frame at 1024 x 768.
    fn push_lan_name<'a, R: UiRenderer + 'static>(
        &'a self,
        layers: &mut Vec<Element<'a, Message, R>>,
        d: &'a LanNameDialog,
        size: Size,
        sx: f32,
        sy: f32,
    ) {
        let t = &self.texts;
        self.push_lobby_frame(layers, LOBBY_PROMPT_FRAME, &t.lan_name_title, Message::LanNameCancel, size, sx, sy);
        Self::push_lobby_input(
            layers,
            "won_lan_name_input",
            &d.name_input,
            Message::LanNameChanged,
            Message::LanNameOk,
            [407.0, 364.0, 617.0, 386.0],
            size,
            sx,
            sy,
        );
        let ok = d.is_valid().then_some(Message::LanNameOk);
        self.push_lobby_button(layers, "won_lan_name_ok", &t.ok, ok, [407.0, 393.0, 507.0, 423.0], size, sx, sy);
        self.push_lobby_button(
            layers,
            "won_lan_name_cancel",
            &t.cancel,
            Some(Message::LanNameCancel),
            [517.0, 393.0, 617.0, 423.0],
            size,
            sx,
            sy,
        );
    }

    /// The lobby's LANPortDialog: the port's label and input on one row, the two rule lines under them, OK / Cancel;
    /// measured from the lobby's frame at 1024 x 768.
    fn push_lan_port<'a, R: UiRenderer + 'static>(
        &'a self,
        layers: &mut Vec<Element<'a, Message, R>>,
        d: &'a LanPortDialog,
        size: Size,
        sx: f32,
        sy: f32,
    ) {
        let t = &self.texts;
        let [left, top, right, _] = LOBBY_PORT_FRAME;
        self.push_lobby_frame(layers, LOBBY_PORT_FRAME, &t.lan_port_title, Message::LanPortCancel, size, sx, sy);
        let body_px = (12.0 * sy).max(9.0);
        let font_norm = theme::sans(iced_core::font::Weight::Normal);
        layers.push(place_design(
            [left + 30.0, top + 36.0, left + 127.0, top + 58.0],
            size,
            container(text(t.broadcast_port.clone()).size(body_px).font(font_norm).color(Color::WHITE))
                .height(Length::Fill)
                .align_y(alignment::Vertical::Center),
        ));
        Self::push_lobby_input(
            layers,
            "won_lan_port_input",
            &d.port_input,
            Message::LanPortChanged,
            Message::LanPortOk,
            [left + 131.0, top + 36.0, left + 259.0, top + 58.0],
            size,
            sx,
            sy,
        );
        layers.push(place_design(
            [left + 30.0, top + 63.0, right - 20.0, top + 101.0],
            size,
            column![
                text(t.port_instructions1.clone()).size(body_px).font(font_norm).color(Color::WHITE),
                text(format!("{}{}", t.port_instructions2, d.game_port))
                    .size(body_px)
                    .font(font_norm)
                    .color(Color::WHITE),
            ],
        ));
        let ok = d.is_valid().then_some(Message::LanPortOk);
        self.push_lobby_button(
            layers,
            "won_lan_port_ok",
            &t.ok,
            ok,
            [left + 43.0, top + 113.0, left + 143.0, top + 142.0],
            size,
            sx,
            sy,
        );
        self.push_lobby_button(
            layers,
            "won_lan_port_cancel",
            &t.cancel,
            Some(Message::LanPortCancel),
            [left + 159.0, top + 113.0, left + 259.0, top + 142.0],
            size,
            sx,
            sy,
        );
    }

    fn push_password<'a, R: UiRenderer + 'static>(
        &'a self,
        layers: &mut Vec<Element<'a, Message, R>>,
        d: &'a PasswordDialog,
        size: Size,
        sx: f32,
        sy: f32,
    ) {
        let font_bold = theme::sans(iced_core::font::Weight::Bold);
        let font_norm = theme::sans(iced_core::font::Weight::Normal);
        let modal_rect = theme::scale_rect(RECT_COMPACT_MODAL, size);
        layers.push(place_rect(NineSlicePanel::new(self.assets.won.dialog_back.clone(), sx, sy), modal_rect));

        let t = &self.texts;
        let input = ProbeWrap::new(
            "won_password_input",
            "*".repeat(d.password_input.chars().count()),
            text_input("", &d.password_input)
                .secure(true)
                .on_input(Message::PasswordChanged)
                .on_submit(Message::PasswordOk)
                .size((14.0 * sy).max(10.0))
                .font(font_norm)
                .padding([6.0 * sy, 8.0 * sx])
                .style(input_style),
        );

        let flat_skin = theme::flat_button_skin(0.70, (14.0 * sy).max(10.0));
        let mut ok_btn = FlatButton::new(flat_skin.clone(), "won_password_ok", t.ok.clone());
        if d.is_valid() {
            ok_btn = ok_btn.on_press(Message::PasswordOk);
        }
        let cancel_btn =
            FlatButton::new(flat_skin, "won_password_cancel", t.cancel.clone()).on_press(Message::PasswordCancel);

        // the lobby's prompt (the game's name) when it gives one, then the password's label
        let body = column![
            centered_title(&t.password_title, sy, font_bold),
            Space::new().height(18.0 * sy),
            text(d.prompt.clone()).size((13.0 * sy).max(10.0)).font(font_norm).color(SUBHEADER_COLOR),
            Space::new().height(6.0 * sy),
            text(t.password.clone()).size((13.0 * sy).max(10.0)).font(font_bold).color(SUBHEADER_COLOR),
            Space::new().height(12.0 * sy),
            container(input).width(Length::Fill).height(Length::Fixed(34.0 * sy)),
            Space::new().height(Length::Fill),
            row![
                Space::new().width(Length::Fill),
                container(ok_btn).width(Length::Fixed(132.0 * sx)).height(Length::Fixed(36.0 * sy)),
                Space::new().width(20.0 * sx),
                container(cancel_btn).width(Length::Fixed(132.0 * sx)).height(Length::Fixed(36.0 * sy)),
                Space::new().width(Length::Fill),
            ],
        ]
        .padding([24.0 * sy, 28.0 * sx])
        .width(Length::Fill)
        .height(Length::Fill);

        layers.push(place_rect(body, modal_rect));
    }

    fn push_add_friend<'a, R: UiRenderer + 'static>(
        &'a self,
        layers: &mut Vec<Element<'a, Message, R>>,
        d: &'a AddFriendDialog,
        size: Size,
        sx: f32,
        sy: f32,
    ) {
        let won = &self.assets.won;
        let font_bold = theme::sans(iced_core::font::Weight::Bold);
        let font_norm = theme::sans(iced_core::font::Weight::Normal);
        let title_px = (13.0 * sy).max(9.0);
        let body_px = (12.0 * sy).max(9.0);
        let btn_px = (13.0 * sy).round().clamp(9.0, 18.0);
        // Authentic `AddFriendDialog.cfg` + `GenericDialog.cfg` bounds at 1024x768 (`[385, 324, 638, 443]`).
        let modal_rect = theme::scale_rect([385.0, 324.0, 638.0, 443.0], size);
        layers.push(place_rect(NineSlicePanel::new(won.dialog_back.clone(), sx, sy), modal_rect));

        let t = &self.texts;
        let close_btn: Element<'a, Message, R> =
            WonSpriteButton::new(won.close_button.clone(), Some(Message::AddFriendCancel)).into();
        layers.push(place_rect(
            container(text(t.add_friend_title.clone()).size(title_px).font(font_bold).color(Color::WHITE))
                .width(Length::Fill)
                .height(Length::Fill)
                .align_y(alignment::Vertical::Center),
            theme::scale_rect([415.0, 329.0, 588.0, 351.0], size),
        ));
        layers.push(place_rect(close_btn, theme::scale_rect([591.0, 330.0, 608.0, 347.0], size)));
        layers.push(place_rect(Element::from(EtchedSeparator), theme::scale_rect([405.0, 351.0, 618.0, 353.0], size)));

        layers.push(place_rect(
            SunkenFrame3D { thickness: 1.0, fill: Some(Color::BLACK) },
            theme::scale_rect([416.0, 364.0, 608.0, 384.0], size),
        ));
        let input = ProbeWrap::new(
            "won_add_friend_input",
            d.username_input.clone(),
            text_input("", &d.username_input)
                .on_input(Message::AddFriendChanged)
                .on_submit(Message::AddFriendOk)
                .size(body_px)
                .font(font_norm)
                .padding([2.0 * sy, 5.0 * sx])
                .style(|_, _| text_input::Style {
                    background: iced_core::Background::Color(Color::TRANSPARENT),
                    border: iced_core::Border::default(),
                    icon: Color::WHITE,
                    placeholder: MUTED_TEXT,
                    value: Color::WHITE,
                    selection: Color::from_rgb8(49, 106, 197),
                }),
        );
        layers.push(place_rect(input, theme::scale_rect([417.0, 365.0, 607.0, 383.0], size)));

        let mut ok_w = WonButton::new(won.option_button.clone(), t.ok.clone(), btn_px, sx, sy).translucent(true);
        if d.is_valid() {
            ok_w = ok_w.on_press(Message::AddFriendOk);
        }
        let ok_btn: Element<'a, Message, R> = ProbeWrap::new("won_add_friend_ok", t.ok.clone(), ok_w).into();
        let cancel_btn: Element<'a, Message, R> = ProbeWrap::new(
            "won_add_friend_cancel",
            t.cancel.clone(),
            WonButton::new(won.option_button.clone(), t.cancel.clone(), btn_px, sx, sy)
                .translucent(true)
                .on_press(Message::AddFriendCancel),
        )
        .into();

        layers.push(place_rect(ok_btn, theme::scale_rect([407.0, 394.0, 507.0, 423.0], size)));
        layers.push(place_rect(cancel_btn, theme::scale_rect([517.0, 394.0, 617.0, 423.0], size)));
    }

    fn push_choose_adapter<'a, R: UiRenderer + 'static>(
        &'a self,
        layers: &mut Vec<Element<'a, Message, R>>,
        d: &'a ChooseNetworkAdapterDialog,
        size: Size,
        sx: f32,
        sy: f32,
    ) {
        let font_bold = theme::sans(iced_core::font::Weight::Bold);
        let font_norm = theme::sans(iced_core::font::Weight::Normal);
        let modal_rect = theme::scale_rect(RECT_MEDIUM_MODAL, size);
        layers.push(place_rect(NineSlicePanel::new(self.assets.won.dialog_back.clone(), sx, sy), modal_rect));

        let t = &self.texts;
        let header = table_header(
            row![
                text(t.adapter_name.clone())
                    .size((13.0 * sy).max(10.0))
                    .font(font_bold)
                    .color(TITLE_GOLD)
                    .width(Length::FillPortion(4)),
                text(t.adapter_ip.clone())
                    .size((13.0 * sy).max(10.0))
                    .font(font_bold)
                    .color(TITLE_GOLD)
                    .width(Length::FillPortion(2)),
            ]
            .padding([6.0 * sy, 10.0 * sx]),
        );

        let mut rows_col = column![].spacing(3.0 * sy).width(Length::Fill);
        for (idx, adapter) in d.adapters.iter().enumerate() {
            let selected = d.selected == Some(idx);
            let name = adapter.display_name(t).to_owned();
            let ip = adapter.ip_text.clone();
            let row_view = row![
                text(name.clone())
                    .size((13.0 * sy).max(10.0))
                    .font(if selected { font_bold } else { font_norm })
                    .color(Color::WHITE)
                    .width(Length::FillPortion(4)),
                text(ip)
                    .size((13.0 * sy).max(10.0))
                    .font(font_norm)
                    .color(SUBHEADER_COLOR)
                    .width(Length::FillPortion(2)),
            ]
            .padding([6.0 * sy, 10.0 * sx]);
            let btn = selectable_row_button(row_view, selected, idx % 2 == 1, Message::AdapterSelect(idx));
            let item: Element<'_, Message, R> =
                if let Some(&key) = ADAPTER_ROW_KEYS.get(idx) { ProbeWrap::new(key, name, btn).into() } else { btn };
            rows_col = rows_col.push(item);
        }

        let list_box = container(scrollable(rows_col).width(Length::Fill).height(Length::Fill))
            .width(Length::Fill)
            .height(Length::Fill)
            .padding([4.0 * sy, 4.0 * sx])
            .style(list_box_style);

        let btn_skin = scaled_button_skin(&self.assets.button, sy);
        let activate_btn = SkinnedButton::new(btn_skin.clone(), "won_adapter_ok", t.adapter_activate.clone())
            .on_press(Message::AdapterConfirm);
        let cancel_btn =
            SkinnedButton::new(btn_skin, "won_adapter_cancel", t.cancel.clone()).on_press(Message::AdapterCancel);

        let body = column![
            centered_title(&t.adapter_title, sy, font_bold),
            Space::new().height(10.0 * sy),
            header,
            Space::new().height(4.0 * sy),
            list_box,
            Space::new().height(14.0 * sy),
            row![
                Space::new().width(Length::Fill),
                container(activate_btn).width(Length::Fixed(164.0 * sx)).height(Length::Fixed(40.0 * sy)),
                Space::new().width(24.0 * sx),
                container(cancel_btn).width(Length::Fixed(164.0 * sx)).height(Length::Fixed(40.0 * sy)),
                Space::new().width(Length::Fill),
            ],
        ]
        .padding([22.0 * sy, 26.0 * sx])
        .width(Length::Fill)
        .height(Length::Fill);

        layers.push(place_rect(body, modal_rect));
    }

    fn push_lobby_options<'a, R: UiRenderer + 'static>(
        &'a self,
        layers: &mut Vec<Element<'a, Message, R>>,
        d: &'a LobbyOptionsDialog,
        size: Size,
        sx: f32,
        sy: f32,
    ) {
        let font_bold = theme::sans(iced_core::font::Weight::Bold);
        let font_norm = theme::sans(iced_core::font::Weight::Normal);
        let modal_rect = theme::scale_rect(RECT_LARGE_MODAL, size);
        layers.push(place_rect(NineSlicePanel::new(self.assets.won.dialog_back.clone(), sx, sy), modal_rect));

        let t = &self.texts;
        let tab_btn = |tab: OptionsTab, key: &'static str, label: &str| -> Element<'_, Message, R> {
            let mut skin =
                theme::flat_button_skin(if d.active_tab == tab { 0.85 } else { 0.50 }, (13.0 * sy).max(10.0));
            if d.active_tab == tab {
                skin.border_color = TITLE_GOLD;
                skin.text_color = TITLE_GOLD;
            }
            FlatButton::new(skin, key, label).on_press(Message::OptionsSelectTab(tab)).into()
        };

        let tabs_row = row![
            container(tab_btn(OptionsTab::General, "won_opts_tab_general", &t.common_options))
                .width(Length::FillPortion(1))
                .height(Length::Fixed(32.0 * sy)),
            Space::new().width(8.0 * sx),
            container(tab_btn(OptionsTab::Chat, "won_opts_tab_chat", &t.advanced))
                .width(Length::FillPortion(1))
                .height(Length::Fixed(32.0 * sy)),
            Space::new().width(8.0 * sx),
            container(tab_btn(OptionsTab::Friends, "won_opts_tab_social", &t.friends))
                .width(Length::FillPortion(1))
                .height(Length::Fixed(32.0 * sy)),
        ];

        let mut check_skin = self.assets.controls.checkbox.clone();
        check_skin.text_size = (13.0 * sy).max(10.0);
        check_skin.icon_size = (16.0 * sy).max(12.0);

        let tab_content: Element<'_, Message, R> = match d.active_tab {
            OptionsTab::General => column![
                toggle_row(
                    &check_skin,
                    "won_opts_show_in_progress",
                    &t.show_games_in_progress,
                    d.prefs.show_games_in_progress,
                    Message::OptionsToggleShowInProgress,
                    sy
                ),
                toggle_row(
                    &check_skin,
                    "won_opts_auto_ping",
                    &t.auto_ping_games,
                    d.prefs.auto_ping_games,
                    Message::OptionsToggleAutoPing,
                    sy
                ),
                toggle_row(
                    &check_skin,
                    "won_opts_lobby_sfx",
                    &t.lobby_sound_effects,
                    d.prefs.lobby_sound_effects,
                    Message::OptionsToggleLobbySfx,
                    sy
                ),
                toggle_row(
                    &check_skin,
                    "won_opts_lobby_music",
                    &t.lobby_music,
                    d.prefs.lobby_music,
                    Message::OptionsToggleLobbyMusic,
                    sy
                ),
                toggle_row(
                    &check_skin,
                    "won_opts_staging_sfx",
                    &t.staging_sound_effects,
                    d.prefs.staging_sound_effects,
                    Message::OptionsToggleStagingSfx,
                    sy
                ),
                toggle_row(
                    &check_skin,
                    "won_opts_confirmations",
                    &t.show_confirmations,
                    d.prefs.show_confirmations,
                    Message::OptionsToggleConfirmations,
                    sy
                ),
            ]
            .spacing(8.0 * sy)
            .width(Length::Fill)
            .into(),
            OptionsTab::Chat => column![
                toggle_row(
                    &check_skin,
                    "won_opts_chat_sfx",
                    &t.chat_sound_effects,
                    d.prefs.chat_sound_effects,
                    Message::OptionsToggleChatSfx,
                    sy
                ),
                toggle_row(
                    &check_skin,
                    "won_opts_profanity",
                    &t.filter_dirty_words,
                    d.prefs.filter_dirty_words,
                    Message::OptionsToggleProfanityFilter,
                    sy
                ),
                toggle_row(
                    &check_skin,
                    "won_opts_anon",
                    &t.anonymous_to_friends,
                    d.prefs.anonymous_to_friends,
                    Message::OptionsToggleAnonymous,
                    sy
                ),
            ]
            .spacing(8.0 * sy)
            .width(Length::Fill)
            .into(),
            OptionsTab::Friends => {
                let small_flat = theme::flat_button_skin(0.65, (12.0 * sy).max(9.0));
                let friend_col = self.view_social_list(
                    &t.friends,
                    &d.prefs.friends,
                    d.selected_friend,
                    &d.friend_input,
                    "won_opts_friend_input",
                    "won_opts_friend_add",
                    "won_opts_friend_remove",
                    &FRIEND_ROW_KEYS,
                    Message::OptionsFriendInputChanged,
                    Message::OptionsSelectFriend,
                    Message::OptionsAddFriend,
                    Message::OptionsRemoveFriend,
                    &small_flat,
                    sx,
                    sy,
                    font_bold,
                    font_norm,
                );
                let ignore_col = self.view_social_list(
                    &t.ignore,
                    &d.prefs.ignored,
                    d.selected_ignore,
                    &d.ignore_input,
                    "won_opts_ignore_input",
                    "won_opts_ignore_add",
                    "won_opts_ignore_remove",
                    &IGNORE_ROW_KEYS,
                    Message::OptionsIgnoreInputChanged,
                    Message::OptionsSelectIgnore,
                    Message::OptionsAddIgnore,
                    Message::OptionsRemoveIgnore,
                    &small_flat,
                    sx,
                    sy,
                    font_bold,
                    font_norm,
                );
                row![friend_col, Space::new().width(16.0 * sx), ignore_col]
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .into()
            }
        };

        let content_panel = container(tab_content)
            .padding([14.0 * sy, 16.0 * sx])
            .width(Length::Fill)
            .height(Length::Fill)
            .style(list_box_style);

        let flat_skin = theme::flat_button_skin(0.68, (13.0 * sy).max(10.0));
        let defaults_btn = FlatButton::new(flat_skin, "won_opts_defaults", t.restore_defaults.clone())
            .on_press(Message::OptionsRestoreDefaults);
        let btn_skin = scaled_button_skin(&self.assets.button, sy);
        let save_btn =
            SkinnedButton::new(btn_skin.clone(), "won_opts_save", t.ok.clone()).on_press(Message::OptionsSave);
        let cancel_btn =
            SkinnedButton::new(btn_skin, "won_opts_cancel", t.cancel.clone()).on_press(Message::OptionsCancel);

        let body = column![
            centered_title(&t.options, sy, font_bold),
            Space::new().height(10.0 * sy),
            tabs_row,
            Space::new().height(10.0 * sy),
            content_panel,
            Space::new().height(14.0 * sy),
            row![
                container(defaults_btn).width(Length::Fixed(164.0 * sx)).height(Length::Fixed(38.0 * sy)),
                Space::new().width(Length::Fill),
                container(save_btn).width(Length::Fixed(152.0 * sx)).height(Length::Fixed(38.0 * sy)),
                Space::new().width(16.0 * sx),
                container(cancel_btn).width(Length::Fixed(152.0 * sx)).height(Length::Fixed(38.0 * sy)),
            ]
            .align_y(alignment::Vertical::Center),
        ]
        .padding([20.0 * sy, 26.0 * sx])
        .width(Length::Fill)
        .height(Length::Fill);

        layers.push(place_rect(body, modal_rect));
    }

    #[allow(clippy::too_many_arguments)]
    fn view_social_list<'a, R: UiRenderer + 'static>(
        &'a self,
        title: &'a str,
        entries: &'a [String],
        selected: Option<usize>,
        input_val: &'a str,
        input_key: &'static str,
        add_key: &'static str,
        remove_key: &'static str,
        row_keys: &'static [&'static str; MAX_LIST_PROBES],
        on_input: fn(String) -> Message,
        on_select: fn(usize) -> Message,
        on_add: Message,
        on_remove: Message,
        btn_skin: &ee_iced::FlatButtonSkin,
        sx: f32,
        sy: f32,
        font_bold: Font,
        font_norm: Font,
    ) -> Element<'a, Message, R> {
        let mut rows_col = column![].spacing(3.0 * sy).width(Length::Fill);
        for (idx, name) in entries.iter().enumerate() {
            let is_sel = selected == Some(idx);
            let row_view = row![text(name.clone())
                .size((13.0 * sy).max(10.0))
                .font(if is_sel { font_bold } else { font_norm })
                .color(Color::WHITE)]
            .padding([4.0 * sy, 8.0 * sx]);
            let btn = selectable_row_button(row_view, is_sel, idx % 2 == 1, on_select(idx));
            let item: Element<'_, Message, R> =
                if let Some(&key) = row_keys.get(idx) { ProbeWrap::new(key, name.clone(), btn).into() } else { btn };
            rows_col = rows_col.push(item);
        }

        let edit = ProbeWrap::new(
            input_key,
            input_val.to_owned(),
            text_input("", input_val)
                .on_input(on_input)
                .on_submit(on_add.clone())
                .size((12.0 * sy).max(10.0))
                .font(font_norm)
                .padding([4.0 * sy, 6.0 * sx])
                .style(input_style),
        );

        let mut add_btn = FlatButton::new(btn_skin.clone(), add_key, self.texts.add.clone());
        if !input_val.trim().is_empty() {
            add_btn = add_btn.on_press(on_add);
        }
        let mut remove_btn = FlatButton::new(btn_skin.clone(), remove_key, self.texts.remove.clone());
        if selected.is_some() {
            remove_btn = remove_btn.on_press(on_remove);
        }

        column![
            text(title.to_owned()).size((14.0 * sy).max(10.0)).font(font_bold).color(TITLE_GOLD),
            Space::new().height(4.0 * sy),
            container(scrollable(rows_col).width(Length::Fill).height(Length::Fill))
                .width(Length::Fill)
                .height(Length::Fill)
                .padding([4.0 * sy, 4.0 * sx])
                .style(list_box_style),
            Space::new().height(6.0 * sy),
            container(edit).width(Length::Fill).height(Length::Fixed(28.0 * sy)),
            Space::new().height(6.0 * sy),
            row![
                container(add_btn).width(Length::FillPortion(1)).height(Length::Fixed(28.0 * sy)),
                Space::new().width(6.0 * sx),
                container(remove_btn).width(Length::FillPortion(1)).height(Length::Fixed(28.0 * sy)),
            ],
        ]
        .width(Length::FillPortion(1))
        .height(Length::Fill)
        .into()
    }

    fn push_connect_wait<'a, R: UiRenderer + 'static>(
        &'a self,
        layers: &mut Vec<Element<'a, Message, R>>,
        d: &'a ConnectWaitDialog,
        size: Size,
        sx: f32,
        sy: f32,
    ) {
        let font_bold = theme::sans(iced_core::font::Weight::Bold);
        let font_norm = theme::sans(iced_core::font::Weight::Normal);
        let modal_rect = theme::scale_rect(RECT_MEDIUM_MODAL, size);
        layers.push(place_rect(NineSlicePanel::new(self.assets.won.dialog_back.clone(), sx, sy), modal_rect));

        let (done, total) = d.connected_counts();
        let pct = (d.progress_fraction() * 100.0).round() as u32;

        // Visual progress bar using FillPortion
        let filled_portion = ((d.progress_fraction() * 100.0).round() as u16).clamp(0, 100);
        let empty_portion = 100u16.saturating_sub(filled_portion);
        let mut bar_row = row![].width(Length::Fill).height(Length::Fixed(16.0 * sy));
        if filled_portion > 0 {
            bar_row = bar_row.push(
                container(Space::new().width(Length::Fill).height(Length::Fill))
                    .width(Length::FillPortion(filled_portion))
                    .height(Length::Fill)
                    .style(|_| container::Style { background: Some(PROGRESS_FILL_BG.into()), ..Default::default() }),
            );
        }
        if empty_portion > 0 {
            bar_row = bar_row.push(
                container(Space::new().width(Length::Fill).height(Length::Fill))
                    .width(Length::FillPortion(empty_portion))
                    .height(Length::Fill),
            );
        }
        let progress_bar = container(bar_row).width(Length::Fill).style(|_| container::Style {
            background: Some(PROGRESS_TRACK_BG.into()),
            border: Border { color: theme::CONTROL_BORDER_COLOR, width: 1.0, radius: 0.0.into() },
            ..Default::default()
        });

        let t = &self.texts;
        let header = table_header(
            row![
                text(t.players_heading.clone())
                    .size((13.0 * sy).max(10.0))
                    .font(font_bold)
                    .color(TITLE_GOLD)
                    .width(Length::FillPortion(4)),
                text(t.ping.clone())
                    .size((13.0 * sy).max(10.0))
                    .font(font_bold)
                    .color(TITLE_GOLD)
                    .width(Length::FillPortion(2)),
                text(t.status.clone())
                    .size((13.0 * sy).max(10.0))
                    .font(font_bold)
                    .color(TITLE_GOLD)
                    .width(Length::FillPortion(3)),
            ]
            .padding([6.0 * sy, 10.0 * sx]),
        );

        let mut rows_col = column![].spacing(4.0 * sy).width(Length::Fill);
        for (idx, p) in d.players.iter().enumerate() {
            let ping_str = p.ping_ms.map_or_else(|| "--".to_owned(), |ms| ms.to_string());
            let row_box = container(
                row![
                    text(p.name.clone())
                        .size((13.0 * sy).max(10.0))
                        .font(font_norm)
                        .color(Color::WHITE)
                        .width(Length::FillPortion(4)),
                    text(ping_str)
                        .size((13.0 * sy).max(10.0))
                        .font(font_norm)
                        .color(MUTED_TEXT)
                        .width(Length::FillPortion(2)),
                    text(p.state.label(t).to_owned())
                        .size((13.0 * sy).max(10.0))
                        .font(font_bold)
                        .color(p.state.color())
                        .width(Length::FillPortion(3)),
                ]
                .padding([6.0 * sy, 10.0 * sx]),
            )
            .width(Length::Fill)
            .style(move |_| container::Style {
                background: Some((if idx % 2 == 1 { ROW_ALT_BG } else { Color::TRANSPARENT }).into()),
                ..Default::default()
            });

            let item: Element<'_, Message, R> = if let Some(&key) = CONNECT_ROW_KEYS.get(idx) {
                ProbeWrap::new(key, format!("{}: {}", p.name, p.state.label(t)), row_box).into()
            } else {
                row_box.into()
            };
            rows_col = rows_col.push(item);
        }

        let list_box = container(scrollable(rows_col).width(Length::Fill).height(Length::Fill))
            .width(Length::Fill)
            .height(Length::Fill)
            .padding([4.0 * sy, 4.0 * sx])
            .style(list_box_style);

        let btn_skin = scaled_button_skin(&self.assets.button, sy);
        let leave_btn: Element<'_, Message, R> =
            SkinnedButton::new(btn_skin.clone(), "won_connect_leave", t.leave_game.clone())
                .on_press(Message::ConnectLeaveGame)
                .into();

        let actions_row: Element<'_, Message, R> = if d.is_host {
            let abort_btn: Element<'_, Message, R> =
                SkinnedButton::new(btn_skin, "won_connect_abort", t.abort_launch.clone())
                    .on_press(Message::ConnectAbortLaunch)
                    .into();
            row![
                Space::new().width(Length::Fill),
                container(abort_btn).width(Length::Fixed(186.0 * sx)).height(Length::Fixed(40.0 * sy)),
                Space::new().width(24.0 * sx),
                container(leave_btn).width(Length::Fixed(186.0 * sx)).height(Length::Fixed(40.0 * sy)),
                Space::new().width(Length::Fill),
            ]
            .into()
        } else {
            row![
                Space::new().width(Length::Fill),
                container(leave_btn).width(Length::Fixed(196.0 * sx)).height(Length::Fixed(40.0 * sy)),
                Space::new().width(Length::Fill),
            ]
            .into()
        };

        let body = column![
            centered_title(&t.connect_title, sy, font_bold),
            Space::new().height(8.0 * sy),
            row![
                text(d.game_name.clone()).size((14.0 * sy).max(10.0)).font(font_bold).color(SUBHEADER_COLOR),
                Space::new().width(Length::Fill),
                text(format!("{done} / {total} ({pct}%)"))
                    .size((13.0 * sy).max(10.0))
                    .font(font_bold)
                    .color(if d.has_failure() { STATUS_FAILED_COLOR } else { TITLE_GOLD }),
            ],
            Space::new().height(6.0 * sy),
            progress_bar,
            Space::new().height(6.0 * sy),
            text(d.status_text.clone()).size((12.0 * sy).max(10.0)).font(font_norm).color(MUTED_TEXT),
            Space::new().height(10.0 * sy),
            header,
            Space::new().height(4.0 * sy),
            list_box,
            Space::new().height(14.0 * sy),
            actions_row,
        ]
        .padding([20.0 * sy, 26.0 * sx])
        .width(Length::Fill)
        .height(Length::Fill);

        layers.push(place_rect(body, modal_rect));
    }

    fn push_lobby_file<'a, R: UiRenderer + 'static>(
        &'a self,
        layers: &mut Vec<Element<'a, Message, R>>,
        d: &'a LobbyFileDialog,
        size: Size,
        sx: f32,
        sy: f32,
    ) {
        let font_bold = theme::sans(iced_core::font::Weight::Bold);
        let font_norm = theme::sans(iced_core::font::Weight::Normal);
        let modal_rect = theme::scale_rect(RECT_LARGE_MODAL, size);
        layers.push(place_rect(NineSlicePanel::new(self.assets.won.dialog_back.clone(), sx, sy), modal_rect));

        let t = &self.texts;
        let header = table_header(
            row![
                text(t.name.clone())
                    .size((13.0 * sy).max(10.0))
                    .font(font_bold)
                    .color(TITLE_GOLD)
                    .width(Length::FillPortion(4)),
                text(t.map_type.clone())
                    .size((13.0 * sy).max(10.0))
                    .font(font_bold)
                    .color(TITLE_GOLD)
                    .width(Length::FillPortion(3)),
                text(t.players.clone())
                    .size((13.0 * sy).max(10.0))
                    .font(font_bold)
                    .color(TITLE_GOLD)
                    .width(Length::FillPortion(2)),
                // the date's column (the lobby has no heading for it)
                Space::new().width(Length::FillPortion(3)),
            ]
            .padding([6.0 * sy, 10.0 * sx]),
        );

        let mut rows_col = column![].spacing(3.0 * sy).width(Length::Fill);
        for (idx, file) in d.files.iter().enumerate() {
            let selected = d.selected == Some(idx);
            let row_view = row![
                text(file.name.clone())
                    .size((13.0 * sy).max(10.0))
                    .font(if selected { font_bold } else { font_norm })
                    .color(Color::WHITE)
                    .width(Length::FillPortion(4)),
                text(file.map.clone())
                    .size((13.0 * sy).max(10.0))
                    .font(font_norm)
                    .color(SUBHEADER_COLOR)
                    .width(Length::FillPortion(3)),
                text(file.players.clone())
                    .size((13.0 * sy).max(10.0))
                    .font(font_norm)
                    .color(Color::WHITE)
                    .width(Length::FillPortion(2)),
                text(file.date.clone())
                    .size((13.0 * sy).max(10.0))
                    .font(font_norm)
                    .color(MUTED_TEXT)
                    .width(Length::FillPortion(3)),
            ]
            .padding([6.0 * sy, 10.0 * sx]);
            let btn = selectable_row_button(row_view, selected, idx % 2 == 1, Message::FileSelect(idx));
            let item: Element<'_, Message, R> = if let Some(&key) = FILE_ROW_KEYS.get(idx) {
                ProbeWrap::new(key, file.name.clone(), btn).into()
            } else {
                btn
            };
            rows_col = rows_col.push(item);
        }

        let list_box = container(scrollable(rows_col).width(Length::Fill).height(Length::Fill))
            .width(Length::Fill)
            .height(Length::Fill)
            .padding([4.0 * sy, 4.0 * sx])
            .style(list_box_style);

        let has_sel = d.selected_file().is_some();
        let btn_skin = scaled_button_skin(&self.assets.button, sy);
        let mut load_btn = SkinnedButton::new(btn_skin.clone(), "won_file_load", t.load.clone());
        if has_sel {
            load_btn = load_btn.on_press(Message::FileLoad);
        }
        let mut delete_btn = SkinnedButton::new(btn_skin.clone(), "won_file_delete", t.delete.clone());
        if has_sel {
            delete_btn = delete_btn.on_press(Message::FileRequestDelete);
        }
        let cancel_btn =
            SkinnedButton::new(btn_skin, "won_file_cancel", t.cancel.clone()).on_press(Message::FileCancel);

        let body = column![
            centered_title(&t.file_title, sy, font_bold),
            Space::new().height(10.0 * sy),
            header,
            Space::new().height(4.0 * sy),
            list_box,
            Space::new().height(14.0 * sy),
            row![
                Space::new().width(Length::Fill),
                container(load_btn).width(Length::Fixed(164.0 * sx)).height(Length::Fixed(40.0 * sy)),
                Space::new().width(18.0 * sx),
                container(delete_btn).width(Length::Fixed(164.0 * sx)).height(Length::Fixed(40.0 * sy)),
                Space::new().width(18.0 * sx),
                container(cancel_btn).width(Length::Fixed(164.0 * sx)).height(Length::Fixed(40.0 * sy)),
                Space::new().width(Length::Fill),
            ],
        ]
        .padding([20.0 * sy, 26.0 * sx])
        .width(Length::Fill)
        .height(Length::Fill);

        layers.push(place_rect(body, modal_rect));

        // Nested Yes/No delete confirmation modal
        if let Some(del_idx) = d.confirm_delete {
            if let Some(target) = d.files.get(del_idx) {
                layers.push(
                    container(Space::new().width(Length::Fill).height(Length::Fill))
                        .width(Length::Fill)
                        .height(Length::Fill)
                        .style(|_| container::Style {
                            background: Some(Color::from_rgba(0.0, 0.0, 0.0, 0.55).into()),
                            ..Default::default()
                        })
                        .into(),
                );
                let confirm_rect = theme::scale_rect(RECT_NESTED_CONFIRM, size);
                layers.push(place_rect(NineSlicePanel::new(self.assets.won.dialog_back.clone(), sx, sy), confirm_rect));
                let flat_skin = theme::flat_button_skin(0.75, (14.0 * sy).max(10.0));
                let yes_btn = FlatButton::new(flat_skin.clone(), "won_file_confirm_yes", t.yes.clone())
                    .on_press(Message::FileConfirmDeleteYes);
                let no_btn = FlatButton::new(flat_skin, "won_file_confirm_no", t.no.clone())
                    .on_press(Message::FileConfirmDeleteNo);
                let confirm_body = column![
                    centered_title(&t.delete_title, sy, font_bold),
                    Space::new().height(16.0 * sy),
                    container(
                        text(t.delete_details.clone()).size((14.0 * sy).max(10.0)).font(font_norm).color(Color::WHITE),
                    )
                    .width(Length::Fill)
                    .align_x(alignment::Horizontal::Center),
                    Space::new().height(8.0 * sy),
                    container(
                        text(target.name.clone()).size((14.0 * sy).max(10.0)).font(font_bold).color(SUBHEADER_COLOR),
                    )
                    .width(Length::Fill)
                    .align_x(alignment::Horizontal::Center),
                    Space::new().height(Length::Fill),
                    row![
                        Space::new().width(Length::Fill),
                        container(yes_btn).width(Length::Fixed(120.0 * sx)).height(Length::Fixed(36.0 * sy)),
                        Space::new().width(20.0 * sx),
                        container(no_btn).width(Length::Fixed(120.0 * sx)).height(Length::Fixed(36.0 * sy)),
                        Space::new().width(Length::Fill),
                    ],
                ]
                .padding([24.0 * sy, 24.0 * sx])
                .width(Length::Fill)
                .height(Length::Fill);
                layers.push(place_rect(confirm_body, confirm_rect));
            }
        }
    }

    fn push_status<'a, R: UiRenderer + 'static>(
        &'a self,
        layers: &mut Vec<Element<'a, Message, R>>,
        d: &'a StatusDialog,
        size: Size,
        sx: f32,
        sy: f32,
    ) {
        let font_bold = theme::sans(iced_core::font::Weight::Bold);
        let font_norm = theme::sans(iced_core::font::Weight::Normal);
        let modal_rect = theme::scale_rect(RECT_COMPACT_MODAL, size);
        layers.push(place_rect(NineSlicePanel::new(self.assets.won.dialog_back.clone(), sx, sy), modal_rect));

        let mut col = column![
            centered_title(&d.title, sy, font_bold),
            Space::new().height(24.0 * sy),
            container(text(d.message.clone()).size((15.0 * sy).max(11.0)).font(font_norm).color(Color::WHITE))
                .width(Length::Fill)
                .align_x(alignment::Horizontal::Center),
            Space::new().height(Length::Fill),
        ]
        .padding([24.0 * sy, 28.0 * sx])
        .width(Length::Fill)
        .height(Length::Fill);

        if d.cancellable {
            let flat_skin = theme::flat_button_skin(0.72, (14.0 * sy).max(10.0));
            let cancel_btn = FlatButton::new(flat_skin, "won_status_cancel", self.texts.cancel.clone())
                .on_press(Message::StatusCancel);
            col = col.push(row![
                Space::new().width(Length::Fill),
                container(cancel_btn).width(Length::Fixed(140.0 * sx)).height(Length::Fixed(36.0 * sy)),
                Space::new().width(Length::Fill),
            ]);
        }

        layers.push(place_rect(col, modal_rect));
    }

    /// A lobby message box as the lobby draws it (GenericDialog.cfg): the dialog back in `frame`, the title on the
    /// top row (10 in from the back's padding) with the close button right of it, the separator under them, the body
    /// centred above the buttons, the option buttons.
    #[allow(clippy::too_many_arguments)]
    fn push_lobby_box<'a, R: UiRenderer + 'static>(
        &'a self,
        layers: &mut Vec<Element<'a, Message, R>>,
        frame: [f32; 4],
        title: &str,
        body: &str,
        close: Message,
        buttons: Vec<BoxButton>,
        size: Size,
        sx: f32,
        sy: f32,
    ) {
        let won = &self.assets.won;
        let font_bold = theme::sans(iced_core::font::Weight::Bold);
        let font_norm = theme::sans(iced_core::font::Weight::Normal);
        let [left, top, right, _] = frame;
        layers.push(place_design(frame, size, NineSlicePanel::new(won.dialog_back.clone(), sx, sy)));
        layers.push(place_design(
            [left + 30.0, top + 9.0, right - 40.0, top + 29.0],
            size,
            text(title.to_owned()).size((15.0 * sy).max(10.0)).font(font_bold).color(Color::WHITE),
        ));
        layers.push(place_design(
            [right - 51.0, top + 9.0, right - 31.0, top + 29.0],
            size,
            WonSpriteButton::new(won.close_button.clone(), Some(close)),
        ));
        layers.push(place_design([left + 25.0, top + 25.0, right - 55.0, top + 28.0], size, EtchedSeparator));
        let button_top = buttons.first().map_or(frame[3] - 40.0, |b| b.rect[1]);
        layers.push(place_design(
            [left + 43.0, top + 32.0, right - 45.0, button_top - 4.0],
            size,
            container(text(body.to_owned()).size((12.0 * sy).max(9.0)).font(font_norm).color(Color::WHITE).center())
                .width(Length::Fill)
                .height(Length::Fill)
                .align_x(alignment::Horizontal::Center)
                .align_y(alignment::Vertical::Center),
        ));
        let lbl_px = (12.0 * sy).max(9.0);
        for b in buttons {
            let btn: Element<'a, Message, R> =
                WonButton::new(won.option_button.clone(), b.label.clone(), lbl_px, sx, sy).on_press(b.on_press).into();
            layers.push(place_design(b.rect, size, ProbeWrap::new(b.key, b.label, btn)));
        }
    }

    fn push_confirm<'a, R: UiRenderer + 'static>(
        &'a self,
        layers: &mut Vec<Element<'a, Message, R>>,
        d: &'a ConfirmDialog,
        size: Size,
        sx: f32,
        sy: f32,
    ) {
        let buttons = vec![
            BoxButton {
                key: "won_confirm_ok",
                label: d.style.confirm_label(&self.texts).to_owned(),
                on_press: Message::ConfirmAccept,
                rect: LOBBY_QUESTION_BUTTONS[0],
            },
            BoxButton {
                key: "won_confirm_cancel",
                label: d.style.cancel_label(&self.texts).to_owned(),
                on_press: Message::ConfirmCancel,
                rect: LOBBY_QUESTION_BUTTONS[1],
            },
        ];
        self.push_lobby_box(
            layers,
            LOBBY_QUESTION_FRAME,
            &d.title,
            &d.body,
            Message::ConfirmCancel,
            buttons,
            size,
            sx,
            sy,
        );
    }

    fn push_error<'a, R: UiRenderer + 'static>(
        &'a self,
        layers: &mut Vec<Element<'a, Message, R>>,
        d: &'a ErrorScreen,
        size: Size,
        sx: f32,
        sy: f32,
    ) {
        let t = &self.texts;
        if !d.can_retry && !d.title.is_empty() {
            // the lobby's OK message (lobbyops MessageBox): its one button the lobby's OK
            let ok = BoxButton {
                key: "won_error_back",
                label: t.ok.clone(),
                on_press: Message::ErrorBack,
                rect: LOBBY_MESSAGE_BUTTON,
            };
            self.push_lobby_box(
                layers,
                LOBBY_MESSAGE_FRAME,
                &d.title,
                &d.details,
                Message::ErrorBack,
                vec![ok],
                size,
                sx,
                sy,
            );
            return;
        }
        let font_bold = theme::sans(iced_core::font::Weight::Bold);
        let font_norm = theme::sans(iced_core::font::Weight::Normal);
        let modal_rect = theme::scale_rect(RECT_COMPACT_MODAL, size);
        layers.push(place_rect(NineSlicePanel::new(self.assets.won.dialog_back.clone(), sx, sy), modal_rect));
        let title = if d.title.is_empty() { &t.init_failed_title } else { &d.title };
        let details = if d.details.is_empty() { &t.init_failed_details } else { &d.details };
        let btn_skin = scaled_button_skin(&self.assets.button, sy);
        let back_btn: Element<'_, Message, R> =
            SkinnedButton::new(btn_skin.clone(), "won_error_back", t.back.clone()).on_press(Message::ErrorBack).into();

        let buttons_row: Element<'_, Message, R> = if d.can_retry {
            let retry_btn: Element<'_, Message, R> =
                SkinnedButton::new(btn_skin, "won_error_retry", t.retry.clone()).on_press(Message::ErrorRetry).into();
            row![
                Space::new().width(Length::Fill),
                container(retry_btn).width(Length::Fixed(148.0 * sx)).height(Length::Fixed(38.0 * sy)),
                Space::new().width(20.0 * sx),
                container(back_btn).width(Length::Fixed(148.0 * sx)).height(Length::Fixed(38.0 * sy)),
                Space::new().width(Length::Fill),
            ]
            .into()
        } else {
            row![
                Space::new().width(Length::Fill),
                container(back_btn).width(Length::Fixed(164.0 * sx)).height(Length::Fixed(38.0 * sy)),
                Space::new().width(Length::Fill),
            ]
            .into()
        };

        let body = column![
            container(text(title.clone()).size((22.0 * sy).max(13.0)).font(font_bold).color(ERROR_RED))
                .width(Length::Fill)
                .align_x(alignment::Horizontal::Center),
            Space::new().height(18.0 * sy),
            container(text(details.clone()).size((14.0 * sy).max(10.0)).font(font_norm).color(Color::WHITE))
                .width(Length::Fill)
                .align_x(alignment::Horizontal::Center),
            Space::new().height(Length::Fill),
            buttons_row,
        ]
        .padding([24.0 * sy, 28.0 * sx])
        .width(Length::Fill)
        .height(Length::Fill);

        layers.push(place_rect(body, modal_rect));
    }
}

// =====================================================================================================================
// Shared View Helpers
// =====================================================================================================================

fn centered_title<'a, R: UiRenderer + 'static>(title: &str, sy: f32, font: Font) -> Element<'a, Message, R> {
    container(text(title.to_owned()).size((20.0 * sy).max(12.0)).font(font).color(TITLE_GOLD))
        .width(Length::Fill)
        .align_x(alignment::Horizontal::Center)
        .into()
}

fn toggle_row<'a, R: UiRenderer + 'static>(
    skin: &ee_iced::ToggleSkin,
    key: &'static str,
    label: &str,
    checked: bool,
    on_press: Message,
    sy: f32,
) -> Element<'a, Message, R> {
    container(SkinnedToggle::new(skin.clone(), key, label, checked).on_press(on_press))
        .height(Length::Fixed(24.0 * sy))
        .into()
}

fn table_header<'a, R: UiRenderer + 'static>(content: impl Into<Element<'a, Message, R>>) -> Element<'a, Message, R> {
    container(content)
        .width(Length::Fill)
        .style(|_| container::Style {
            background: Some(HEADER_BG.into()),
            border: Border { color: theme::CONTROL_BORDER_COLOR, width: 1.0, radius: 0.0.into() },
            ..Default::default()
        })
        .into()
}

/// A frame around an input: red while what it holds is unusable.
fn error_frame(bad: bool) -> container::Style {
    container::Style {
        border: Border { color: if bad { ERROR_RED } else { Color::TRANSPARENT }, width: 1.0, radius: 0.0.into() },
        ..Default::default()
    }
}

fn list_box_style(_theme: &iced_core::Theme) -> container::Style {
    container::Style {
        background: Some(INPUT_BG.into()),
        border: Border { color: theme::CONTROL_BORDER_COLOR, width: 1.0, radius: 0.0.into() },
        ..Default::default()
    }
}

fn selectable_row_button<'a, R: UiRenderer + 'static>(
    content: impl Into<Element<'a, Message, R>>,
    selected: bool,
    alt: bool,
    on_press: Message,
) -> Element<'a, Message, R> {
    button(content)
        .on_press(on_press)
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
        .into()
}

fn scaled_button_skin(skin: &ButtonSkin, sy: f32) -> ButtonSkin {
    let mut s = skin.clone();
    s.text_size = (16.0 * sy).max(11.0);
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
#[path = "won_dialogs_tests.rs"]
mod tests;
