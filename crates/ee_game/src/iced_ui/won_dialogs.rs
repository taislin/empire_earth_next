//! WON Multiplayer Modals, Direct Connect, Launch Wait & Saved-Game File Dialogs
//! (Phase 2.4c, `docs/progress/iced-migration-plan.md`) in iced.
//!
//! Replaces the legacy `ee_won_gui` / `ee_won_lobby` dialog suite with safe Rust iced views.
//! 1. [`DirectConnectDialog`]: IP/Hostname + Port inputs, Recent/Saved IP history with Add/Remove/Select, Connect & Cancel.
//! 2. [`LanNameDialog`] and [`LanPortDialog`] collect the player name and validate the broadcast port.
//! 3. [`PasswordDialog`] & [`AddFriendDialog`]: Masked password prompt & add-friend username prompt.
//! 4. [`ChooseNetworkAdapterDialog`]: Selectable adapter list with Default (`0`), local interfaces, and Unknown fallback.
//! 5. [`ConnectWaitDialog`] (`EELobbyConnectDialog`): Per-player connection status rows, progress bar, Abort Launch & Leave Game.
//! 6. [`LobbyFileDialog`] (`EELobbyFileDialog`): Multiplayer saved-game list, Load, Delete (with nested Yes/No confirmation), Cancel.
//! 7. [`StatusDialog`], [`ConfirmDialog`] (OK/Cancel & Yes/No), and [`ErrorScreen`] (`errscreen.rs`).
//!
//! Every fixed text is the lobby's, by the old GUI's ids ([`Texts`], `ee_won_lobby::lobbystrings`); a dialog's own
//! title and details (a status wait's, a message box's) come with it from the lobby.

use ee_iced::{ButtonSkin, Element, FlatButton, ProbeWrap, SkinnedButton, UiRenderer};
use ee_won_lobby::lanview::{CreateGame, GameAccess};
use iced_core::{alignment, Border, Color, Font, Length, Size};
use iced_widget::{button, column, container, image, row, text, text_input, Space, Stack};

use super::theme::{self, DESIGN};
use super::toolkit_text::FontCache;
use super::won::fonts::{self as won_fonts, LobbyFontId, LobbyFonts};
use super::won::skin::{
    place_design, EtchedSeparator, NineSlicePanel, SunkenFrame3D, WonButton, WonCheck, WonCombo, WonSkinAssets,
    WonSpriteButton,
};

/// Synthetic form ID for the WON dialogs overlay.
pub const FORM_WON_DIALOGS: u32 = 0xEE00_07D1;

/// Default Empire Earth game port (used as default Direct Connect port and LAN port clash check).
pub const DEFAULT_GAME_PORT: u16 = 33334;
/// Default WON LAN broadcast port (`ee_won_lobby::prefsobj::EeWonLobbyPrefs::new`: `8585`).
pub const DEFAULT_LAN_PORT: u16 = 8585;
/// Minimum allowed LAN broadcast port.
pub const MIN_LAN_PORT: u16 = 5000;
/// Maximum allowed LAN broadcast port.
pub const MAX_LAN_PORT: u16 = 65535;

const MAX_LIST_PROBES: usize = 16;
const MAX_CONNECT_PROBES: usize = 8;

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
    /// `LobbyGlobal.Options`, `.DirectConnect`
    pub options: String,
    pub direct_connect: String,
    /// `DirectConnectDialog.Title`, `.Name`, `.Address`; `DirectConnectionOptionsCtrl.Connect`
    pub direct_connect_title: String,
    pub create_title: String,
    pub game_name: String,
    pub skill_level: String,
    pub skills: [String; 5],
    pub open_to_public: String,
    pub password_protect: String,
    pub invite_only: String,
    pub ask_to_join: String,
    pub create_game: String,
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
            direct_connect: get("LobbyGlobal", "DirectConnect"),
            create_title: get("CreateGameDialog", "Title"),
            game_name: get("CreateGameDialog", "GameName"),
            skill_level: get("CreateGameDialog", "SkillLevel"),
            skills: [
                get("CreateGameDialog", "Open"),
                get("LobbyGlobal", "Novice"),
                get("LobbyGlobal", "Intermediate"),
                get("LobbyGlobal", "Advanced"),
                get("LobbyGlobal", "Expert"),
            ],
            open_to_public: get("CreateGameDialog", "OpenToPublic"),
            password_protect: get("LobbyGlobal", "PasswordProtect"),
            invite_only: get("CreateGameDialog", "InviteOnly"),
            ask_to_join: get("CreateGameDialog", "AskToJoin"),
            create_game: get("CreateGameDialog", "CreateGame"),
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
            &self.direct_connect,
            &self.direct_connect_title,
            &self.create_title,
            &self.game_name,
            &self.skill_level,
            &self.open_to_public,
            &self.password_protect,
            &self.invite_only,
            &self.ask_to_join,
            &self.create_game,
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
        .chain(self.skills.iter())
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
const INPUT_BG: Color = Color::from_rgba(0.04, 0.05, 0.08, 0.88);
const MODAL_BACKDROP: Color = Color::from_rgba(0.0, 0.0, 0.0, 0.68);

// Modal design rectangles at 1024 x 768 (scaled to any logical viewport, e.g. 800 x 600).
const RECT_COMPACT_MODAL: [f32; 4] = [252.0, 214.0, 772.0, 554.0];

/// The lobby's own message boxes at 1024 x 768, measured from the lobby's frames (GenericDialog.cfg around
/// OkCancelDialog.cfg's body label and option buttons): the frame, then each button's rectangle. The Yes / No (OK /
/// Cancel) question (`ShowOkCancel`, a 2-line body) and the OK message (`ShowError`).
const LOBBY_QUESTION_FRAME: [f32; 4] = [357.0, 298.0, 668.0, 470.0];
const LOBBY_QUESTION_BUTTONS: [[f32; 4]; 2] = [[402.0, 421.0, 502.0, 450.0], [522.0, 421.0, 622.0, 450.0]];
const LOBBY_MESSAGE_FRAME: [f32; 4] = [317.0, 297.0, 708.0, 470.0];
const LOBBY_MESSAGE_BUTTON: [f32; 4] = [462.0, 421.0, 562.0, 450.0];
/// The lobby's one-input prompts (PasswordDialog.cfg / LANNameDialog.cfg: a 150-wide input over two 100-wide
/// buttons) and the LAN port prompt (LANPortDialog.cfg), measured at 1024 x 768.
const LOBBY_PROMPT_FRAME: [f32; 4] = [377.0, 324.0, 647.0, 443.0];
const LOBBY_PORT_FRAME: [f32; 4] = [363.0, 298.0, 661.0, 469.0];
/// The lobby's AddFriendDialog (AddFriendDialog.cfg: a 190-wide input over two 100-wide buttons).
const LOBBY_ADD_FRIEND_FRAME: [f32; 4] = [385.0, 324.0, 638.0, 443.0];
/// The lobby's dialogs laid out by GenericDialog.cfg around a list (measured from the lobby's frames at 1024 x 768):
/// the frame, its list and its buttons. The adapter dialog (ChooseNetworkAdapterDialog.cfg: a 500 x 150 Name / IP
/// list over Activate and Cancel, 100 wide, 20 apart), the connect dialog (EELobbyConnectDialog.cfg: a 300 x 300
/// list over its one button, as wide as its longer text) and the file dialog (EELobbyFileDialog.cfg: a 500 x 300
/// list over Delete, Load and Cancel spaced evenly).
const LOBBY_ADAPTER_FRAME: [f32; 4] = [232.0, 260.0, 792.0, 508.0];
const LOBBY_ADAPTER_LIST: [f32; 4] = [262.0, 299.0, 762.0, 449.0];
const LOBBY_ADAPTER_BUTTONS: [[f32; 4]; 2] = [[402.0, 459.0, 502.0, 488.0], [522.0, 459.0, 622.0, 488.0]];
/// The adapter list's columns: Name from the list's left (its width the rest), IP 150 wide, then the empty third
/// column's header to the list's right; the header 23 high.
const LOBBY_ADAPTER_IP_LEFT: f32 = 606.0;
const LOBBY_ADAPTER_IP_RIGHT: f32 = 756.0;
const LOBBY_ADAPTER_HEADER_HEIGHT: f32 = 23.0;
const LOBBY_CONNECT_FRAME: [f32; 4] = [332.0, 185.0, 692.0, 583.0];
const LOBBY_CONNECT_LIST: [f32; 4] = [362.0, 224.0, 662.0, 524.0];
const LOBBY_CONNECT_BUTTON: [f32; 4] = [457.0, 534.0, 567.0, 563.0];
const LOBBY_FILE_FRAME: [f32; 4] = [232.0, 185.0, 792.0, 583.0];
const LOBBY_FILE_LIST: [f32; 4] = [262.0, 224.0, 762.0, 524.0];
const LOBBY_FILE_BUTTONS: [[f32; 4]; 3] =
    [[312.0, 534.0, 412.0, 563.0], [462.0, 534.0, 562.0, 563.0], [612.0, 534.0, 712.0, 563.0]];
/// A lobby list's items: from 2 inside its 2-pixel sunken frame, a text row 15 high (an icon row 16), the text 7
/// from the list's left (its glyphs: the text's box a pixel left of them); the connect dialog's icon 6 from it, its
/// name 25 (its box at 24).
const LOBBY_LIST_TEXT_ROW: f32 = 15.0;
const LOBBY_LIST_ICON_ROW: f32 = 16.0;
const LOBBY_LIST_FIRST: f32 = 4.0;
const LOBBY_LIST_TEXT_LEFT: f32 = 7.0;
const LOBBY_LIST_ICON_LEFT: f32 = 6.0;
const LOBBY_LIST_ICON_TEXT_LEFT: f32 = 24.0;

/// The lobby's DirectConnectDialog at 1024 x 768, measured from the lobby's frame (DirectConnectDialog.cfg: the
/// labels, their inputs grown to the right, Add and Cancel 100 wide centred 10 under them).
struct DirectConnectLayout {
    frame: [f32; 4],
    name_label: [f32; 4],
    name_input: [f32; 4],
    address_label: [f32; 4],
    address_input: [f32; 4],
    add: [f32; 4],
    cancel: [f32; 4],
}
const LOBBY_DIRECT_CONNECT: DirectConnectLayout = DirectConnectLayout {
    frame: [357.0, 309.0, 666.0, 459.0],
    name_label: [388.0, 348.0, 453.0, 369.0],
    name_input: [453.0, 348.0, 636.0, 369.0],
    address_label: [388.0, 379.0, 453.0, 400.0],
    address_input: [453.0, 379.0, 636.0, 400.0],
    add: [406.0, 410.0, 506.0, 439.0],
    cancel: [516.0, 410.0, 616.0, 439.0],
};

/// One button of a lobby message box: its probe key, label, message and rectangle (1024 x 768).
struct BoxButton {
    key: &'static str,
    label: String,
    on_press: Message,
    rect: [f32; 4],
}

// =====================================================================================================================
// 1. Direct Connect Dialog
// =====================================================================================================================

/// `NameInput`'s and `AddressInput`'s `MaxChars` (DirectConnectDialog.cfg).
pub const DC_NAME_MAX_CHARS: usize = 80;
pub const DC_ADDRESS_MAX_CHARS: usize = 256;

/// The lobby's `DirectConnectDialog` (Direct Connect -> Add): a name for the game and its address (a host name or
/// address, with `:port` or without). Its Reset empties both; Add is always enabled (the dialog checks nothing: an
/// address the lobby cannot resolve is refused by the lobby).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DirectConnectDialog {
    pub name_input: String,
    pub address_input: String,
}

impl DirectConnectDialog {
    /// The dialog as its Reset leaves it: both inputs empty.
    pub fn new() -> Self {
        Self::default()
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

/// Validation result for [`LanPortDialog`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum LanPortError {
    Empty,
    NotANumber,
    OutOfRange,
    ClashesWithGamePort(u16),
}

/// The LAN broadcast port must be in `5000..=65535` and must not clash with `game_port`.
pub fn validate_lan_port(port_input: &str, game_port: u16) -> Result<u16, LanPortError> {
    let trimmed = port_input.trim();
    if trimmed.is_empty() {
        return Err(LanPortError::Empty);
    }
    let parsed: i32 = trimmed.parse().map_err(|_| LanPortError::NotANumber)?;
    if !(i32::from(MIN_LAN_PORT)..=i32::from(MAX_LAN_PORT)).contains(&parsed) {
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

    /// The lobby's dialog as it lists its rows (`ee_won_lobby::lanview::adapter_dialog`): its order and selection.
    pub fn from_lobby(adapters: Vec<NetworkAdapterEntry>, selected: Option<usize>) -> Self {
        let selected = selected.filter(|&i| i < adapters.len());
        ChooseNetworkAdapterDialog { adapters, selected, local_host: 0 }
    }

    /// The selected adapter's host, or `local_host` when no adapter is selected.
    pub fn selected_address(&self) -> u32 {
        self.selected.and_then(|i| self.adapters.get(i)).map(|a| a.host).unwrap_or(self.local_host)
    }
}

// =====================================================================================================================
// 5. Launch / Connection Wait Dialog (EELobbyConnectDialog)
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
// 6. Lobby Saved-Game File Dialog (EELobbyFileDialog)
// =====================================================================================================================

/// Lobby Saved-Game File modal (`EELobbyFileDialog`): the saved games' names (the lobby lists each `.ees` file of
/// its directory without the extension), Delete (the lobby asks first), Load and Cancel.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LobbyFileDialog {
    pub files: Vec<String>,
    pub selected: Option<usize>,
}

impl LobbyFileDialog {
    pub fn new(files: Vec<String>) -> Self {
        LobbyFileDialog { files, selected: None }
    }

    /// The lobby's dialog as it lists its entries (`ee_won_lobby::lanview::file_dialog`).
    pub fn from_lobby(files: Vec<String>, selected: Option<usize>) -> Self {
        let selected = selected.filter(|&i| i < files.len());
        LobbyFileDialog { files, selected }
    }

    pub fn selected_file(&self) -> Option<&str> {
        self.selected.and_then(|i| self.files.get(i)).map(String::as_str)
    }
}

// =====================================================================================================================
// 7. Status, OK/Cancel, Yes/No & Error Modals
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

/// A failed resource load can leave the lobby without any artwork or font resources.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct StartupError {
    pub title: String,
    pub details: String,
    pub ok: String,
}

impl StartupError {
    pub(super) fn view<R: UiRenderer + 'static>(&self, size: Size) -> Element<'_, Message, R> {
        let ok = ProbeWrap::new(
            "won_error_back",
            self.ok.clone(),
            button(text(&self.ok).center().width(Length::Fill)).width(112).on_press(Message::ErrorBack),
        );
        let body = column![
            text(&self.title).size(24),
            iced_widget::scrollable(text(&self.details).width(Length::Fill).center()).height(Length::Fill),
            ok,
        ]
        .align_x(alignment::Horizontal::Center)
        .spacing(16)
        .padding(24)
        .width((size.width * 0.8).min(540.0))
        .height((size.height * 0.7).min(280.0));
        container(container(body).style(container::rounded_box))
            .center(Length::Fill)
            .style(|_| container::Style { background: Some(Color::BLACK.into()), ..Default::default() })
            .into()
    }
}

/// Every WON multiplayer dialog/modal variant.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WonDialog {
    CreateGame { internet: bool, form: CreateGame },
    DirectConnect(DirectConnectDialog),
    LanName(LanNameDialog),
    LanPort(LanPortDialog),
    Password(PasswordDialog),
    AddFriend(AddFriendDialog),
    ChooseNetworkAdapter(ChooseNetworkAdapterDialog),
    ConnectWait(ConnectWaitDialog),
    LobbyFile(LobbyFileDialog),
    Status(StatusDialog),
    Confirm(ConfirmDialog),
    Error(ErrorScreen),
    StartupError(StartupError),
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
    GameNameChanged(String),
    GamePasswordChanged(String),
    GameAccessChanged(GameAccess),
    ToggleGameSkills,
    SelectGameSkill(u8),
    ConfirmGame,
    CancelGame,
    // Direct Connect
    DirectConnectNameChanged(String),
    DirectConnectAddressChanged(String),
    DirectConnectAdd,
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
    // Connect Wait
    ConnectAbortLaunch,
    ConnectLeaveGame,
    // Lobby File
    FileSelect(usize),
    FileLoad,
    FileRequestDelete,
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
    CreateGame(CreateGame),
    /// the Direct Connect dialog's Add: its name and address into the lobby's dialog
    DirectConnect {
        name: String,
        address: String,
    },
    SetLanName(String),
    SetLanPort(u16),
    SubmitPassword(String),
    AddFriend(String),
    SelectNetworkAdapter(u32),
    /// The connect dialog's one button (Abort Launch for the host, Leave Game for a player): the dialog ends
    /// cancelled; the lobby then cancels the launch or leaves the game.
    AbortLaunch,
    LeaveGame,
    /// The file dialog's Load with entry `index` selected (none: the lobby's Load with nothing selected does nothing).
    LoadSavedGame {
        index: Option<usize>,
    },
    /// The file dialog's Delete with entry `index` selected: the lobby asks, then removes it.
    DeleteSavedGame {
        index: Option<usize>,
    },
    CancelStatus,
    ConfirmAccepted,
    RetryLobby,
    DismissDialog,
}

impl Action {
    /// Whether this action corresponds to a button click that should play `mButtonDownSound`.
    pub fn plays_click_sound(&self) -> bool {
        true
    }
}

/// Graphics assets for WON dialogs.
#[derive(Clone)]
pub struct Assets {
    pub(super) won: WonSkinAssets,
    button: ButtonSkin,
    /// The lobby's fonts (`_LobbyResource.cfg`: the option buttons' MediumFont, the lists' DefaultFont, the
    /// dialogs' TitleFont)
    fonts: LobbyFonts,
}

impl Assets {
    #[cfg(test)]
    pub(crate) fn synthetic() -> Assets {
        Assets {
            won: WonSkinAssets::synthetic(),
            button: theme::synthetic_gold_button_skin(),
            fonts: LobbyFonts::for_language("en"),
        }
    }

    pub fn load() -> Result<Assets, String> {
        let won = WonSkinAssets::load()?;
        let button = theme::load_gold_button_skin()?;
        Ok(Assets { won, button, fonts: LobbyFonts::installed() })
    }
}

/// Interactive WON dialogs screen on the graphics thread.
pub struct WonDialogsScreen {
    assets: Assets,
    texts: Texts,
    dialog: WonDialog,
    skills_open: bool,
    /// the toolkit fonts the lobby's texts are laid out and drawn with (`won::fonts::lobby_text`)
    fonts: FontCache,
}

impl WonDialogsScreen {
    pub fn new(assets: Assets, texts: Texts, dialog: WonDialog) -> Self {
        WonDialogsScreen { assets, texts, dialog, skills_open: false, fonts: FontCache::default() }
    }

    /// The scale the frame is drawn at (the mono text is drawn where it is 1, see `won::fonts::lobby_text`).
    pub fn set_render_scale(&mut self, scale: f32) {
        self.fonts.set_render_scale(scale);
    }

    /// A lobby text in `font` (its glyphs placed from the element's top-left), or iced's text without the faces.
    fn lobby_text<'a, R: UiRenderer + 'static>(
        &self,
        content: &str,
        font: LobbyFontId,
        sy: f32,
        color: Color,
    ) -> Element<'a, Message, R> {
        let lobby = self.assets.fonts.get(font);
        match won_fonts::lobby_text(&self.fonts, lobby, sy, content, color) {
            Some(t) => t.into(),
            None => text(content.to_owned())
                .size(lobby.px(sy) as f32)
                .font(theme::sans(if lobby.bold {
                    iced_core::font::Weight::Bold
                } else {
                    iced_core::font::Weight::Normal
                }))
                .color(color)
                .into(),
        }
    }

    pub fn from_snapshot(assets: Assets, snapshot: Snapshot) -> Self {
        Self::new(assets, snapshot.texts, snapshot.dialog)
    }

    pub fn set_snapshot(&mut self, snapshot: Snapshot) {
        self.texts = snapshot.texts;
        self.set_dialog(snapshot.dialog);
    }

    pub fn set_dialog(&mut self, dialog: WonDialog) {
        self.skills_open = false;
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
        if !matches!(msg, Message::ToggleGameSkills) {
            self.skills_open = false;
        }
        match (&mut self.dialog, msg) {
            (WonDialog::CreateGame { form, .. }, Message::GameNameChanged(text)) => {
                form.name = text.chars().take(CreateGame::NAME_LIMIT).collect();
                Vec::new()
            }
            (WonDialog::CreateGame { form, .. }, Message::GamePasswordChanged(text)) => {
                if form.access == GameAccess::Password {
                    form.password = text.chars().take(CreateGame::PASSWORD_LIMIT).collect();
                }
                Vec::new()
            }
            (WonDialog::CreateGame { internet, form }, Message::GameAccessChanged(mode)) => {
                if form.access != mode && (*internet || matches!(mode, GameAccess::Public | GameAccess::Password)) {
                    form.access = mode;
                    form.password.clear();
                }
                Vec::new()
            }
            (WonDialog::CreateGame { .. }, Message::ToggleGameSkills) => {
                self.skills_open = !self.skills_open;
                Vec::new()
            }
            (WonDialog::CreateGame { form, .. }, Message::SelectGameSkill(skill)) if skill < 5 => {
                form.skill = skill;
                Vec::new()
            }
            (WonDialog::CreateGame { form, internet }, Message::ConfirmGame) if form.valid(*internet) => {
                vec![Action::CreateGame(form.clone())]
            }
            (WonDialog::CreateGame { .. }, Message::CancelGame) => vec![Action::DismissDialog],
            // ---- Direct Connect
            (WonDialog::DirectConnect(d), Message::DirectConnectNameChanged(v)) => {
                d.name_input = v.chars().take(DC_NAME_MAX_CHARS).collect();
                Vec::new()
            }
            (WonDialog::DirectConnect(d), Message::DirectConnectAddressChanged(v)) => {
                d.address_input = v.chars().take(DC_ADDRESS_MAX_CHARS).collect();
                Vec::new()
            }
            (WonDialog::DirectConnect(d), Message::DirectConnectAdd) => {
                vec![Action::DirectConnect { name: d.name_input.clone(), address: d.address_input.clone() }]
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
                // The saved adapter can be absent from the current discovery
                // snapshot. Leave it unchanged until the player chooses a row.
                if d.selected.is_none() {
                    vec![Action::DismissDialog]
                } else {
                    vec![Action::SelectNetworkAdapter(d.selected_address())]
                }
            }
            (WonDialog::ChooseNetworkAdapter(_), Message::AdapterCancel) => vec![Action::DismissDialog],

            // ---- Connect Wait
            (WonDialog::ConnectWait(d), Message::ConnectAbortLaunch) => {
                if d.is_host {
                    vec![Action::AbortLaunch]
                } else {
                    Vec::new()
                }
            }
            (WonDialog::ConnectWait(d), Message::ConnectLeaveGame) => {
                if d.is_host {
                    Vec::new()
                } else {
                    vec![Action::AbortLaunch]
                }
            }

            // ---- Lobby File
            (WonDialog::LobbyFile(d), Message::FileSelect(idx)) => {
                if idx < d.files.len() {
                    d.selected = Some(idx);
                }
                Vec::new()
            }
            // the lobby's Load and Delete are never disabled: they act on the selection, if any
            (WonDialog::LobbyFile(d), Message::FileLoad) => {
                vec![Action::LoadSavedGame { index: d.selected.filter(|&i| i < d.files.len()) }]
            }
            (WonDialog::LobbyFile(d), Message::FileRequestDelete) => {
                vec![Action::DeleteSavedGame { index: d.selected.filter(|&i| i < d.files.len()) }]
            }
            (WonDialog::LobbyFile(_), Message::FileCancel) => vec![Action::DismissDialog],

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
            (WonDialog::Error(_) | WonDialog::StartupError(_), Message::ErrorBack) => vec![Action::DismissDialog],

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
                    | WonDialog::CreateGame { .. }
                    | WonDialog::DirectConnect(_)
                    | WonDialog::ChooseNetworkAdapter(_)
                    | WonDialog::ConnectWait(_)
                    | WonDialog::LobbyFile(_)
            ) {
                Vec::new()
            } else {
                vec![bg, backdrop]
            };
        match &self.dialog {
            WonDialog::CreateGame { internet, form } => {
                self.push_create_game(&mut layers, form, *internet, size, sx, sy)
            }
            WonDialog::DirectConnect(d) => self.push_direct_connect(&mut layers, d, size, sx, sy),
            WonDialog::LanName(d) => self.push_lan_name(&mut layers, d, size, sx, sy),
            WonDialog::LanPort(d) => self.push_lan_port(&mut layers, d, size, sx, sy),
            WonDialog::Password(d) => self.push_password(&mut layers, d, size, sx, sy),
            WonDialog::AddFriend(d) => self.push_add_friend(&mut layers, d, size, sx, sy),
            WonDialog::ChooseNetworkAdapter(d) => self.push_choose_adapter(&mut layers, d, size, sx, sy),
            WonDialog::ConnectWait(d) => self.push_connect_wait(&mut layers, d, size, sx, sy),
            WonDialog::LobbyFile(d) => self.push_lobby_file(&mut layers, d, size, sx, sy),
            WonDialog::Status(d) => self.push_status(&mut layers, d, size, sx, sy),
            WonDialog::Confirm(d) => self.push_confirm(&mut layers, d, size, sx, sy),
            WonDialog::StartupError(d) => return d.view(size),
            WonDialog::Error(d) => self.push_error(&mut layers, d, size, sx, sy),
        }
        Stack::with_children(layers).width(Length::Fill).height(Length::Fill).into()
    }

    // =================================================================================================================
    // Dialog View Builders
    // =================================================================================================================

    /// CreateGameDialog.cfg uses two columns of exclusive access choices and a skill combo.
    #[allow(clippy::too_many_arguments)]
    fn push_create_game<'a, R: UiRenderer + 'static>(
        &'a self,
        layers: &mut Vec<Element<'a, Message, R>>,
        form: &'a CreateGame,
        internet: bool,
        size: Size,
        sx: f32,
        sy: f32,
    ) {
        let t = &self.texts;
        let won = &self.assets.won;
        let font = self.assets.fonts.get(LobbyFontId::Default);
        let px = font.px(sy) as f32;
        self.push_lobby_frame(layers, [332., 248., 692., 520.], &t.create_title, Message::CancelGame, size, sx, sy);
        self.push_lobby_label(layers, &t.game_name, [352., 294., 444., 316.], size, sy);
        Self::push_lobby_input(
            layers,
            "won_create_name",
            &form.name,
            Message::GameNameChanged,
            Message::ConfirmGame,
            [448., 294., 672., 316.],
            size,
            sx,
            sy,
        );
        self.push_lobby_label(layers, &t.skill_level, [352., 326., 444., 348.], size, sy);
        let skill = t.skills.get(usize::from(form.skill)).unwrap_or(&t.skills[0]);
        let combo: Element<'_, Message, R> = WonCombo::new(won.combo_button.clone(), skill, px, sx, sy, true)
            .lobby_font(&self.fonts, font, sy)
            .on_press_maybe(Some(Message::ToggleGameSkills))
            .into();
        layers.push(place_design(
            [448., 326., 672., 348.],
            size,
            ProbeWrap::new("won_create_skill", skill.clone(), combo),
        ));
        for (key, mode, label, x, y) in [
            ("won_create_public", GameAccess::Public, &t.open_to_public, 352., 358.),
            ("won_create_password_mode", GameAccess::Password, &t.password_protect, 352., 385.),
            ("won_create_invite", GameAccess::InviteOnly, &t.invite_only, 520., 358.),
            ("won_create_ask", GameAccess::AskToJoin, &t.ask_to_join, 520., 385.),
        ] {
            if !internet && matches!(mode, GameAccess::InviteOnly | GameAccess::AskToJoin) {
                continue;
            }
            let choice: Element<'_, Message, R> =
                WonCheck::new(won.radio.clone(), form.access == mode, label, px, sx, sy)
                    .lobby_font(&self.fonts, font, sy)
                    .on_press_maybe(Some(Message::GameAccessChanged(mode)))
                    .into();
            layers.push(place_design([x, y, x + 152., y + 22.], size, ProbeWrap::new(key, label.clone(), choice)));
        }
        if form.access == GameAccess::Password {
            self.push_lobby_label(layers, &t.password, [352., 417., 444., 439.], size, sy);
            let rect = [448., 417., 672., 439.];
            layers.push(place_design(rect, size, SunkenFrame3D { thickness: 2., fill: Some(Color::BLACK) }));
            let input = text_input("", &form.password)
                .secure(true)
                .on_input(Message::GamePasswordChanged)
                .on_submit(Message::ConfirmGame)
                .size(px)
                .padding([2. * sy, 5. * sx])
                .style(input_style);
            layers.push(place_design(
                rect,
                size,
                ProbeWrap::new("won_create_password", "*".repeat(form.password.chars().count()), input),
            ));
        }
        self.push_lobby_button(
            layers,
            "won_create_ok",
            &t.create_game,
            form.valid(internet).then_some(Message::ConfirmGame),
            [374., 459., 506., 493.],
            size,
            sx,
            sy,
        );
        self.push_lobby_button(
            layers,
            "won_create_cancel",
            &t.cancel,
            Some(Message::CancelGame),
            [518., 459., 650., 493.],
            size,
            sx,
            sy,
        );
        if self.skills_open {
            layers.push(place_design(
                [448., 348., 672., 442.],
                size,
                SunkenFrame3D { thickness: 2., fill: Some(Color::BLACK) },
            ));
            let keys = [
                "won_skill_open",
                "won_skill_novice",
                "won_skill_intermediate",
                "won_skill_advanced",
                "won_skill_expert",
            ];
            for (i, (key, name)) in keys.into_iter().zip(&t.skills).enumerate() {
                let top = 350. + i as f32 * 18.;
                layers.push(lobby_list_row(
                    [450., top, 670., top + 18.],
                    size,
                    sx,
                    i == usize::from(form.skill),
                    Message::SelectGameSkill(i as u8),
                    Some(key),
                    name.clone(),
                    lobby_text(name, px, Color::WHITE),
                ));
            }
        }
    }

    /// The lobby's DirectConnectDialog: the Name and Address labels with their inputs, Add and Cancel centred under
    /// them (DirectConnectDialog.cfg in GenericDialog.cfg), at 1024 x 768.
    fn push_direct_connect<'a, R: UiRenderer + 'static>(
        &'a self,
        layers: &mut Vec<Element<'a, Message, R>>,
        d: &'a DirectConnectDialog,
        size: Size,
        sx: f32,
        sy: f32,
    ) {
        let t = &self.texts;
        let lay = &LOBBY_DIRECT_CONNECT;
        self.push_lobby_frame(layers, lay.frame, &t.direct_connect_title, Message::DirectConnectCancel, size, sx, sy);
        self.push_lobby_label(layers, &t.direct_connect_name, lay.name_label, size, sy);
        Self::push_lobby_input(
            layers,
            "won_dc_name",
            &d.name_input,
            Message::DirectConnectNameChanged,
            Message::DirectConnectAdd,
            lay.name_input,
            size,
            sx,
            sy,
        );
        self.push_lobby_label(layers, &t.direct_connect_address, lay.address_label, size, sy);
        Self::push_lobby_input(
            layers,
            "won_dc_address",
            &d.address_input,
            Message::DirectConnectAddressChanged,
            Message::DirectConnectAdd,
            lay.address_input,
            size,
            sx,
            sy,
        );
        self.push_lobby_button(layers, "won_dc_add", &t.add, Some(Message::DirectConnectAdd), lay.add, size, sx, sy);
        self.push_lobby_button(
            layers,
            "won_dc_cancel",
            &t.cancel,
            Some(Message::DirectConnectCancel),
            lay.cancel,
            size,
            sx,
            sy,
        );
    }

    /// A lobby label (white `DefaultFont`, centred vertically) at `rect` (1024 x 768).
    fn push_lobby_label<'a, R: UiRenderer + 'static>(
        &'a self,
        layers: &mut Vec<Element<'a, Message, R>>,
        label: &str,
        rect: [f32; 4],
        size: Size,
        sy: f32,
    ) {
        layers.push(place_design(
            rect,
            size,
            container(
                text(label.to_owned())
                    .size((12.0 * sy).max(9.0))
                    .font(theme::sans(iced_core::font::Weight::Normal))
                    .color(Color::WHITE),
            )
            .height(Length::Fill)
            .align_y(alignment::Vertical::Center),
        ));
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
        self.push_list_dialog_frame(layers, frame, title, Some(close), size, sx, sy);
    }

    /// GenericDialog.cfg's frame as the lobby draws it around a list dialog (measured at 1024 x 768): the dialog
    /// back, the title (TitleFont) 30 in and 8 down (its glyphs 12 down), the close button (none on the connect dialog) 30 in from the
    /// right and 10 down, the etched rule 27 down from 25 in to 55 from the right.
    #[allow(clippy::too_many_arguments)]
    fn push_list_dialog_frame<'a, R: UiRenderer + 'static>(
        &'a self,
        layers: &mut Vec<Element<'a, Message, R>>,
        frame: [f32; 4],
        title: &str,
        close: Option<Message>,
        size: Size,
        sx: f32,
        sy: f32,
    ) {
        let won = &self.assets.won;
        let [left, top, right, _] = frame;
        layers.push(place_design(frame, size, NineSlicePanel::new(won.dialog_back.clone(), sx, sy)));
        layers.push(place_design(
            [left + 30.0, top + 8.0, right - 57.0, top + 28.0],
            size,
            self.lobby_text(title, LobbyFontId::Title, sy, Color::WHITE),
        ));
        if let Some(close) = close {
            layers.push(place_design(
                [right - 50.0, top + 10.0, right - 30.0, top + 30.0],
                size,
                WonSpriteButton::new(won.close_button.clone(), Some(close)),
            ));
        }
        layers.push(place_design([left + 25.0, top + 27.0, right - 55.0, top + 30.0], size, EtchedSeparator));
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
        // the lobby's InputBox: a 2-pixel sunken bevel
        layers.push(place_design(rect, size, SunkenFrame3D { thickness: 2.0, fill: Some(Color::BLACK) }));
        let input = text_input("", value)
            .on_input(on_input)
            .on_submit(on_submit)
            .size(LobbyFonts::installed().get(LobbyFontId::Default).px(sy) as f32)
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
        self.push_option_button(layers, key, label, on_press, rect, size, sx, sy);
    }

    /// The lobby's option button (`OptionButton`: translucent, MediumFont).
    #[allow(clippy::too_many_arguments)]
    fn push_option_button<'a, R: UiRenderer + 'static>(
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
        let medium = self.assets.fonts.get(LobbyFontId::Medium);
        let width = theme::scale_rect(rect, size).width;
        let btn: Element<'a, Message, R> =
            WonButton::new(self.assets.won.option_button.clone(), label.to_owned(), medium.px(sy) as f32, sx, sy)
                .translucent(true)
                .lobby_font(&self.fonts, medium, sy, width)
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
            [407.0, 363.0, 617.0, 384.0],
            size,
            sx,
            sy,
        );
        let ok = d.is_valid().then_some(Message::LanNameOk);
        self.push_lobby_button(layers, "won_lan_name_ok", &t.ok, ok, [407.0, 394.0, 507.0, 423.0], size, sx, sy);
        self.push_lobby_button(
            layers,
            "won_lan_name_cancel",
            &t.cancel,
            Some(Message::LanNameCancel),
            [517.0, 394.0, 617.0, 423.0],
            size,
            sx,
            sy,
        );
    }

    /// The lobby's LANPortDialog, measured from its frame at 1024 x 768: the label beside a 2-pixel sunken input,
    /// the two instruction lines 21 pixels apart, OK and Cancel under them.
    fn push_lan_port<'a, R: UiRenderer + 'static>(
        &'a self,
        layers: &mut Vec<Element<'a, Message, R>>,
        d: &'a LanPortDialog,
        size: Size,
        sx: f32,
        sy: f32,
    ) {
        let t = &self.texts;
        let [left, top, _, _] = LOBBY_PORT_FRAME;
        self.push_lobby_frame(layers, LOBBY_PORT_FRAME, &t.lan_port_title, Message::LanPortCancel, size, sx, sy);
        let line = |y: f32| [left + 30.0, top + y, left + 280.0, top + y + 18.0];
        layers.push(place_design(
            [left + 30.0, top + 39.0, left + 131.0, top + 60.0],
            size,
            container(self.lobby_text(&t.broadcast_port, LobbyFontId::Default, sy, Color::WHITE))
                .height(Length::Fill)
                .align_y(alignment::Vertical::Center),
        ));
        Self::push_lobby_input(
            layers,
            "won_lan_port_input",
            &d.port_input,
            Message::LanPortChanged,
            Message::LanPortOk,
            [left + 135.0, top + 39.0, left + 267.0, top + 60.0],
            size,
            sx,
            sy,
        );
        layers.push(place_design(
            line(70.0),
            size,
            self.lobby_text(&t.port_instructions1, LobbyFontId::Default, sy, Color::WHITE),
        ));
        let second = format!("{}{}", t.port_instructions2, d.game_port);
        layers.push(place_design(line(91.0), size, self.lobby_text(&second, LobbyFontId::Default, sy, Color::WHITE)));
        let ok = d.is_valid().then_some(Message::LanPortOk);
        self.push_lobby_button(
            layers,
            "won_lan_port_ok",
            &t.ok,
            ok,
            [left + 43.0, top + 122.0, left + 143.0, top + 151.0],
            size,
            sx,
            sy,
        );
        self.push_lobby_button(
            layers,
            "won_lan_port_cancel",
            &t.cancel,
            Some(Message::LanPortCancel),
            [left + 159.0, top + 122.0, left + 259.0, top + 151.0],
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

    /// The lobby's AddFriendDialog (AddFriendDialog.cfg in GenericDialog.cfg), measured from its frame at 1024 x 768:
    /// the prompts' title, close button and rule, the name input (a 2-pixel sunken bevel) and OK / Cancel under it.
    fn push_add_friend<'a, R: UiRenderer + 'static>(
        &'a self,
        layers: &mut Vec<Element<'a, Message, R>>,
        d: &'a AddFriendDialog,
        size: Size,
        sx: f32,
        sy: f32,
    ) {
        let t = &self.texts;
        self.push_lobby_frame(
            layers,
            LOBBY_ADD_FRIEND_FRAME,
            &t.add_friend_title,
            Message::AddFriendCancel,
            size,
            sx,
            sy,
        );
        Self::push_lobby_input(
            layers,
            "won_add_friend_input",
            &d.username_input,
            Message::AddFriendChanged,
            Message::AddFriendOk,
            [415.0, 363.0, 608.0, 384.0],
            size,
            sx,
            sy,
        );
        let ok = d.is_valid().then_some(Message::AddFriendOk);
        self.push_lobby_button(layers, "won_add_friend_ok", &t.ok, ok, [407.0, 394.0, 507.0, 423.0], size, sx, sy);
        self.push_lobby_button(
            layers,
            "won_add_friend_cancel",
            &t.cancel,
            Some(Message::AddFriendCancel),
            [517.0, 394.0, 617.0, 423.0],
            size,
            sx,
            sy,
        );
    }

    /// The lobby's ChooseNetworkAdapterDialog: the Name / IP list (its header buttons, Name sorted ascending; the
    /// rows in the lobby's order) over Activate and Cancel; measured at 1024 x 768.
    fn push_choose_adapter<'a, R: UiRenderer + 'static>(
        &'a self,
        layers: &mut Vec<Element<'a, Message, R>>,
        d: &'a ChooseNetworkAdapterDialog,
        size: Size,
        sx: f32,
        sy: f32,
    ) {
        let t = &self.texts;
        let won = &self.assets.won;
        let text_px = self.list_text_px(sy);
        self.push_list_dialog_frame(
            layers,
            LOBBY_ADAPTER_FRAME,
            &t.adapter_title,
            Some(Message::AdapterCancel),
            size,
            sx,
            sy,
        );
        let [left, top, right, bottom] = LOBBY_ADAPTER_LIST;
        layers.push(place_design(LOBBY_ADAPTER_LIST, size, SunkenFrame3D { thickness: 2.0, fill: Some(Color::BLACK) }));
        let header_top = top + 2.0;
        let header_bottom = header_top + LOBBY_ADAPTER_HEADER_HEIGHT;
        let header = |rect: [f32; 4], label: &str, sorted: bool| -> Element<'a, Message, R> {
            let mut cells: Vec<Element<'a, Message, R>> =
                vec![NineSlicePanel::new(won.list_header.frames[0].clone(), sx, sy).into()];
            if !label.is_empty() {
                let mut line = row![lobby_text(label, text_px, Color::WHITE)].align_y(alignment::Vertical::Center);
                if sorted {
                    line = line.push(Space::new().width(Length::Fixed(7.0 * sx))).push(SortArrowUp { sx, sy });
                }
                cells.push(
                    container(line)
                        .padding([0.0, 4.0 * sx])
                        .height(Length::Fill)
                        .align_y(alignment::Vertical::Center)
                        .into(),
                );
            }
            place_design(rect, size, Stack::with_children(cells))
        };
        layers.push(header([left + 2.0, header_top, LOBBY_ADAPTER_IP_LEFT, header_bottom], &t.adapter_name, true));
        layers.push(header(
            [LOBBY_ADAPTER_IP_LEFT, header_top, LOBBY_ADAPTER_IP_RIGHT, header_bottom],
            &t.adapter_ip,
            false,
        ));
        layers.push(header([LOBBY_ADAPTER_IP_RIGHT, header_top, right - 2.0, header_bottom], "", false));
        // Keep the headers fixed and every interface reachable, even on hosts with many virtual adapters.
        let rows = d.adapters.iter().enumerate().map(|(idx, adapter)| {
            let name = adapter.display_name(t).to_owned();
            let cells = row![
                container(lobby_text(&name, text_px, Color::WHITE).wrapping(iced_core::text::Wrapping::None))
                    .width(Length::Fixed((LOBBY_ADAPTER_IP_LEFT - left - LOBBY_LIST_TEXT_LEFT + 2.0) * sx))
                    .clip(true),
                lobby_text(&adapter.ip_text, text_px, Color::WHITE),
            ];
            let key = ADAPTER_ROW_KEYS.get(idx).copied();
            let item = lobby_list_item(sx, d.selected == Some(idx), Message::AdapterSelect(idx), key, name, cells);
            container(item).height(Length::Fixed(LOBBY_LIST_TEXT_ROW * sy)).width(Length::Fill).into()
        });
        let body = [left + 2.0, header_bottom + 2.0, right - 2.0, bottom - 2.0];
        let list = iced_widget::scrollable(column(rows).width(Length::Fill)).width(Length::Fill).height(Length::Fill);
        layers.push(place_design(body, size, list));
        let [activate, cancel] = LOBBY_ADAPTER_BUTTONS;
        self.push_lobby_button(
            layers,
            "won_adapter_ok",
            &t.adapter_activate,
            Some(Message::AdapterConfirm),
            activate,
            size,
            sx,
            sy,
        );
        self.push_lobby_button(
            layers,
            "won_adapter_cancel",
            &t.cancel,
            Some(Message::AdapterCancel),
            cancel,
            size,
            sx,
            sy,
        );
    }

    /// The lobby's lists' text size (DefaultFont).
    fn list_text_px(&self, sy: f32) -> f32 {
        self.assets.fonts.get(LobbyFontId::Default).px(sy) as f32
    }

    /// The lobby's EELobbyConnectDialog: the seated players' lines (the ready, searching or failed image and the
    /// name) over its one button (the dialog's default), Abort Launch for the host, Leave Game for a player; no
    /// close button (the lobby hides it: the player must press the button). Measured at 1024 x 768.
    fn push_connect_wait<'a, R: UiRenderer + 'static>(
        &'a self,
        layers: &mut Vec<Element<'a, Message, R>>,
        d: &'a ConnectWaitDialog,
        size: Size,
        sx: f32,
        sy: f32,
    ) {
        let t = &self.texts;
        let won = &self.assets.won;
        let text_px = self.list_text_px(sy);
        self.push_list_dialog_frame(layers, LOBBY_CONNECT_FRAME, &t.connect_title, None, size, sx, sy);
        let [left, top, right, bottom] = LOBBY_CONNECT_LIST;
        layers.push(place_design(LOBBY_CONNECT_LIST, size, SunkenFrame3D { thickness: 2.0, fill: Some(Color::BLACK) }));
        for (idx, p) in d.players.iter().enumerate() {
            let row_top = top + LOBBY_LIST_FIRST + idx as f32 * LOBBY_LIST_ICON_ROW;
            if row_top + LOBBY_LIST_ICON_ROW > bottom - 2.0 {
                break;
            }
            let icon = match p.state {
                ConnectPlayerState::Connected => won.ready_icon.clone(),
                ConnectPlayerState::Connecting => won.searching_icon.clone(),
                ConnectPlayerState::TimedOut | ConnectPlayerState::Failed => won.failed_icon.clone(),
            };
            layers.push(place_design(
                [left + LOBBY_LIST_ICON_LEFT, row_top, left + LOBBY_LIST_ICON_LEFT + 16.0, row_top + 16.0],
                size,
                image(icon).width(Length::Fill).height(Length::Fill),
            ));
            let name: Element<'a, Message, R> = container(lobby_text(&p.name, text_px, Color::WHITE))
                .height(Length::Fill)
                .align_y(alignment::Vertical::Center)
                .into();
            let key = CONNECT_ROW_KEYS.get(idx).copied();
            layers.push(place_design(
                [left + LOBBY_LIST_ICON_TEXT_LEFT, row_top, right - 2.0, row_top + LOBBY_LIST_ICON_ROW],
                size,
                match key {
                    Some(key) => ProbeWrap::new(key, p.name.clone(), name).into(),
                    None => name,
                },
            ));
        }
        let (key, label, message) = if d.is_host {
            ("won_connect_abort", &t.abort_launch, Message::ConnectAbortLaunch)
        } else {
            ("won_connect_leave", &t.leave_game, Message::ConnectLeaveGame)
        };
        // its button has no type: the lobby's PushButton (MenuButtons.png, opaque), drawn in its Default state (the
        // dialog's default button), its text on one line
        let px = self.assets.fonts.get(LobbyFontId::Medium).px(sy) as f32;
        let btn: Element<'a, Message, R> = WonButton::new(won.menu_button.clone(), label.to_owned(), px, sx, sy)
            .single_line(true)
            .default_button(true)
            .on_press(message)
            .into();
        layers.push(place_design(LOBBY_CONNECT_BUTTON, size, ProbeWrap::new(key, label.to_owned(), btn)));
    }

    /// The lobby's EELobbyFileDialog: the saved games' names over Delete, Load and Cancel (each always enabled, as
    /// the lobby's: Load and Delete act on the selected entry); measured at 1024 x 768.
    fn push_lobby_file<'a, R: UiRenderer + 'static>(
        &'a self,
        layers: &mut Vec<Element<'a, Message, R>>,
        d: &'a LobbyFileDialog,
        size: Size,
        sx: f32,
        sy: f32,
    ) {
        let t = &self.texts;
        let text_px = self.list_text_px(sy);
        self.push_list_dialog_frame(layers, LOBBY_FILE_FRAME, &t.file_title, Some(Message::FileCancel), size, sx, sy);
        let [left, top, right, bottom] = LOBBY_FILE_LIST;
        layers.push(place_design(LOBBY_FILE_LIST, size, SunkenFrame3D { thickness: 2.0, fill: Some(Color::BLACK) }));
        for (idx, name) in d.files.iter().enumerate() {
            let row_top = top + LOBBY_LIST_FIRST + idx as f32 * LOBBY_LIST_TEXT_ROW;
            if row_top + LOBBY_LIST_TEXT_ROW > bottom - 2.0 {
                break;
            }
            let rect = [left + 2.0, row_top, right - 2.0, row_top + LOBBY_LIST_TEXT_ROW];
            let key = FILE_ROW_KEYS.get(idx).copied();
            let cells = row![lobby_text(name, text_px, Color::WHITE)];
            layers.push(lobby_list_row(
                rect,
                size,
                sx,
                d.selected == Some(idx),
                Message::FileSelect(idx),
                key,
                name.clone(),
                cells,
            ));
        }
        let [delete, load, cancel] = LOBBY_FILE_BUTTONS;
        self.push_lobby_button(
            layers,
            "won_file_delete",
            &t.delete,
            Some(Message::FileRequestDelete),
            delete,
            size,
            sx,
            sy,
        );
        self.push_lobby_button(layers, "won_file_load", &t.load, Some(Message::FileLoad), load, size, sx, sy);
        self.push_lobby_button(layers, "won_file_cancel", &t.cancel, Some(Message::FileCancel), cancel, size, sx, sy);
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
        for b in buttons {
            self.push_option_button(layers, b.key, &b.label, Some(b.on_press), b.rect, size, sx, sy);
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

/// A lobby list's text (DefaultFont, `px` high).
fn lobby_text<'a, R: UiRenderer + 'static>(
    value: &str,
    px: f32,
    color: Color,
) -> iced_widget::Text<'a, iced_core::Theme, R> {
    text(value.to_owned()).size(px.max(8.0)).font(theme::sans(iced_core::font::Weight::Normal)).color(color)
}

/// One selectable row of a lobby list at `rect` (1024 x 768), its text `LOBBY_LIST_TEXT_LEFT` in. The lobby's
/// lists select in their SelectionColor, black on their black: a selected row looks as the others.
#[allow(clippy::too_many_arguments)]
fn lobby_list_row<'a, R: UiRenderer + 'static>(
    rect: [f32; 4],
    size: Size,
    sx: f32,
    selected: bool,
    on_press: Message,
    key: Option<&'static str>,
    label: String,
    cells: impl Into<Element<'a, Message, R>>,
) -> Element<'a, Message, R> {
    place_design(rect, size, lobby_list_item(sx, selected, on_press, key, label, cells))
}

fn lobby_list_item<'a, R: UiRenderer + 'static>(
    sx: f32,
    selected: bool,
    on_press: Message,
    key: Option<&'static str>,
    label: String,
    cells: impl Into<Element<'a, Message, R>>,
) -> Element<'a, Message, R> {
    let row_button = button(
        container(cells)
            .padding(iced_core::Padding { left: (LOBBY_LIST_TEXT_LEFT - 3.0) * sx, ..Default::default() })
            .height(Length::Fill)
            .align_y(alignment::Vertical::Center),
    )
    .on_press(on_press)
    .width(Length::Fill)
    .height(Length::Fill)
    .padding(0)
    .style(move |_, _| button::Style {
        background: selected.then_some(LOBBY_LIST_SELECTION.into()),
        text_color: Color::WHITE,
        ..Default::default()
    });
    match key {
        Some(key) => ProbeWrap::new(key, label, row_button).into(),
        None => row_button.into(),
    }
}

/// The lobby's lists' SelectionColor background (black).
const LOBBY_LIST_SELECTION: Color = Color::BLACK;

/// The list header's ascending sort mark (a 7 x 4 white triangle, its point up).
struct SortArrowUp {
    sx: f32,
    sy: f32,
}

impl<M, R: UiRenderer> iced_core::Widget<M, iced_core::Theme, R> for SortArrowUp {
    fn size(&self) -> Size<Length> {
        Size::new(Length::Fixed(7.0 * self.sx), Length::Fixed(4.0 * self.sy))
    }

    fn layout(
        &mut self,
        _tree: &mut iced_core::widget::Tree,
        _renderer: &R,
        _limits: &iced_core::layout::Limits,
    ) -> iced_core::layout::Node {
        iced_core::layout::Node::new(Size::new(7.0 * self.sx, 4.0 * self.sy))
    }

    fn draw(
        &self,
        _tree: &iced_core::widget::Tree,
        renderer: &mut R,
        _theme: &iced_core::Theme,
        _style: &iced_core::renderer::Style,
        layout: iced_core::Layout<'_>,
        _cursor: iced_core::mouse::Cursor,
        _viewport: &iced_core::Rectangle,
    ) {
        let b = layout.bounds();
        for k in 0..4 {
            let half = k as f32 * self.sx;
            renderer.fill_quad(
                iced_core::renderer::Quad {
                    bounds: iced_core::Rectangle {
                        x: b.x + 3.0 * self.sx - half,
                        y: b.y + k as f32 * self.sy,
                        width: (2.0 * k as f32 + 1.0) * self.sx,
                        height: self.sy,
                    },
                    ..Default::default()
                },
                iced_core::Background::Color(Color::WHITE),
            );
        }
    }
}

impl<'a, M: 'a, R: UiRenderer + 'a> From<SortArrowUp> for Element<'a, M, R> {
    fn from(w: SortArrowUp) -> Self {
        Element::new(w)
    }
}

fn centered_title<'a, R: UiRenderer + 'static>(title: &str, sy: f32, font: Font) -> Element<'a, Message, R> {
    container(text(title.to_owned()).size((20.0 * sy).max(12.0)).font(font).color(TITLE_GOLD))
        .width(Length::Fill)
        .align_x(alignment::Horizontal::Center)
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
