//! The WON Internet / Online Multiplayer Lobby & Account screens (Phase 2.4b) in iced:
//! - **Multiplayer Root / Mode Shell (`WonRootScreen`)**: mode navigation tabs (Internet, LAN, Direct Connect),
//!   Options, Credits, Back to Main Menu, MOTD / Server News panel, and connection status indicator.
//! - **WON Account / Login & Create Account View (`WonLoginView`)**: username, masked password, Remember Password
//!   toggle, Login button, Create Account sub-view with email/password/TOU validation, scrollable Terms of Use
//!   (`TOUDialog`) with Accept/Decline, and scrollable Credits (`CreditsDialog`).
//! - **Internet Lobby Browser & Chat Rooms (`WonInternetLobbyView`)**: Room List sidebar with Create Room modal
//!   (validated via [`check_name_and_password`]), Game List table with Open/All filtering and Join/Host/Refresh,
//!   Player List sidebar with Friend/Muted/Ignored/Mod badges + Whisper/Add Friend/Ignore/Admin Action modal +
//!   Bad User list viewer, and Multi-channel Chat (Room, Whispers, System/MOTD) with `/w` whisper parsing.
//!
//! Pure-Rust, 0-`unsafe` state machine over [`WonInternetHost`], wired in `iced_ui/mod.rs` behind
//! `config.yaml` `ui_iced.won_internet` (default `false`).

use ee_iced::{
    ButtonSkin, Element, FlatButton, PanelSkin, ProbeWrap, SkinnedButton, SkinnedPanel, SkinnedToggle, UiRenderer,
};
use iced_core::{alignment, Border, Color, Font, Length, Size};
use iced_widget::{button, column, container, image, row, scrollable, text, text_input, Space, Stack};

use super::theme::{self, ControlSkins, DESIGN};

/// Form ID associated with the WON Internet lobby & account screens.
pub const FORM_WON_INTERNET: u32 = 31;

/// Maximum number of room rows probed in the Room List sidebar.
pub const MAX_PROBED_ROOMS: usize = 12;
/// Maximum number of game rows probed in the Game List table.
pub const MAX_PROBED_GAMES: usize = 16;
/// Maximum number of player rows probed in the Player List sidebar.
pub const MAX_PROBED_PLAYERS: usize = 16;

/// Skill level labels matching `ee_won_lobby::dialogs::skill_level` (0..=4).
pub const SKILL_LEVELS: [&str; 5] = ["Any", "Novice", "Intermediate", "Advanced", "Expert"];

/// Default Terms of Use text displayed in `TOUDialog`.
pub const DEFAULT_TOU_TEXT: &str = "\
WON / EMPIRE EARTH ONLINE TERMS OF USE\n\n\
1. Conduct: Respect all players in chat rooms and multiplayer games. Harassment, hate speech, \
impersonation of moderators, and disruptive flooding are prohibited.\n\n\
2. Fair Play: Cheating, exploiting desynchronization bugs, or modifying multiplayer data files \
to gain an unfair advantage will result in account suspension or ban.\n\n\
3. Moderation: Room moderators may issue warnings, mutes, kicks, or bans to enforce community \
standards. Repeated violations are recorded in the Bad User list.\n\n\
4. Account Security: Keep your WON account password confidential. You are responsible for all \
activity conducted under your account.\n\n\
By clicking Accept, you agree to abide by these Terms of Use.";

/// Default Credits text displayed in `CreditsDialog`.
pub const DEFAULT_CREDITS_TEXT: &str = "\
EMPIRE EARTH MULTIPLAYER & WON LOBBY CREDITS\n\n\
Stainless Steel Studios\n\
  Original Empire Earth Design & Engineering\n\n\
Sierra / WON.net\n\
  WONLobby Multiplayer Architecture & Services\n\n\
Empire Earth Next Port\n\
  Safe Rust iced UI Migration (Phase 2.4b)\n\
  Pure-Rust Networking & Lobby Modernization";

const ROOM_ROW_KEYS: [&str; MAX_PROBED_ROOMS] = [
    "won_room_0",
    "won_room_1",
    "won_room_2",
    "won_room_3",
    "won_room_4",
    "won_room_5",
    "won_room_6",
    "won_room_7",
    "won_room_8",
    "won_room_9",
    "won_room_10",
    "won_room_11",
];

const GAME_ROW_KEYS: [&str; MAX_PROBED_GAMES] = [
    "won_game_0",
    "won_game_1",
    "won_game_2",
    "won_game_3",
    "won_game_4",
    "won_game_5",
    "won_game_6",
    "won_game_7",
    "won_game_8",
    "won_game_9",
    "won_game_10",
    "won_game_11",
    "won_game_12",
    "won_game_13",
    "won_game_14",
    "won_game_15",
];

const PLAYER_ROW_KEYS: [&str; MAX_PROBED_PLAYERS] = [
    "won_player_0",
    "won_player_1",
    "won_player_2",
    "won_player_3",
    "won_player_4",
    "won_player_5",
    "won_player_6",
    "won_player_7",
    "won_player_8",
    "won_player_9",
    "won_player_10",
    "won_player_11",
    "won_player_12",
    "won_player_13",
    "won_player_14",
    "won_player_15",
];

/// Palette constants matching Empire Earth's lobby visual language.
const TITLE_GOLD: Color = Color::from_rgb8(236, 201, 8);
const SUBHEADER_COLOR: Color = Color::from_rgb8(218, 202, 160);
const MUTED_TEXT: Color = Color::from_rgb8(170, 175, 182);
const ERROR_RED: Color = Color::from_rgb8(240, 100, 100);
const SYSTEM_CHAT_COLOR: Color = Color::from_rgb8(240, 205, 90);
const WHISPER_COLOR: Color = Color::from_rgb8(175, 130, 245);
const MOTD_COLOR: Color = Color::from_rgb8(110, 215, 240);
const TIMESTAMP_COLOR: Color = Color::from_rgb8(135, 145, 158);
const STATUS_OPEN_COLOR: Color = Color::from_rgb8(110, 225, 130);
const STATUS_PROGRESS_COLOR: Color = Color::from_rgb8(235, 175, 70);
const STATUS_FULL_COLOR: Color = Color::from_rgb8(220, 95, 95);
const BADGE_MOD_COLOR: Color = Color::from_rgb8(245, 195, 65);
const BADGE_FRIEND_COLOR: Color = Color::from_rgb8(110, 225, 130);
const ROW_SELECTED_BG: Color = Color::from_rgba(0.14, 0.30, 0.56, 0.85);
const ROW_HOVER_BG: Color = Color::from_rgba(0.18, 0.24, 0.36, 0.65);
const ROW_ALT_BG: Color = Color::from_rgba(0.05, 0.07, 0.10, 0.55);
const HEADER_BG: Color = Color::from_rgba(0.08, 0.10, 0.14, 0.85);
const INPUT_BG: Color = Color::from_rgba(0.04, 0.05, 0.08, 0.88);
const MODAL_BACKDROP: Color = Color::from_rgba(0.0, 0.0, 0.0, 0.70);

/// Design rectangles at 1024 x 768.
const RECT_TOP_NAV: [f32; 4] = [20.0, 14.0, 1004.0, 68.0];
const RECT_BOTTOM_BAR: [f32; 4] = [20.0, 704.0, 1004.0, 754.0];

// Root view panels
const RECT_ROOT_LEFT: [f32; 4] = [20.0, 78.0, 520.0, 696.0];
const RECT_ROOT_RIGHT: [f32; 4] = [532.0, 78.0, 1004.0, 696.0];

// Login & Create Account panels
const RECT_LOGIN_BOX: [f32; 4] = [60.0, 102.0, 560.0, 658.0];
const RECT_LOGIN_MOTD: [f32; 4] = [580.0, 102.0, 964.0, 658.0];
const RECT_DIALOG_LARGE: [f32; 4] = [132.0, 92.0, 892.0, 676.0];

// Internet Lobby layout (3-column top + bottom chat)
const RECT_ROOMS_SIDEBAR: [f32; 4] = [20.0, 78.0, 232.0, 466.0];
const RECT_GAMES_CENTER: [f32; 4] = [242.0, 78.0, 774.0, 466.0];
const RECT_PLAYERS_SIDEBAR: [f32; 4] = [784.0, 78.0, 1004.0, 466.0];
const RECT_LOBBY_CHAT: [f32; 4] = [20.0, 476.0, 1004.0, 696.0];

// Lobby modal overlay
const RECT_LOBBY_MODAL: [f32; 4] = [232.0, 148.0, 792.0, 600.0];

/// Top-level multiplayer mode tabs in [`WonRootScreen`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RootTab {
    #[default]
    Internet,
    Lan,
    DirectConnect,
}

impl RootTab {
    pub const fn label(self) -> &'static str {
        match self {
            RootTab::Internet => "Internet",
            RootTab::Lan => "LAN",
            RootTab::DirectConnect => "Direct Connect",
        }
    }
}

/// Connection status indicator shown in the header.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ConnectionStatus {
    #[default]
    Disconnected,
    Connecting,
    Connected,
    Authenticated,
}

impl ConnectionStatus {
    pub const fn label(self) -> &'static str {
        match self {
            ConnectionStatus::Disconnected => "Offline",
            ConnectionStatus::Connecting => "Connecting...",
            ConnectionStatus::Connected => "Connected to WON",
            ConnectionStatus::Authenticated => "Signed In",
        }
    }

    pub const fn color(self) -> Color {
        match self {
            ConnectionStatus::Disconnected => STATUS_FULL_COLOR,
            ConnectionStatus::Connecting => STATUS_PROGRESS_COLOR,
            ConnectionStatus::Connected | ConnectionStatus::Authenticated => STATUS_OPEN_COLOR,
        }
    }
}

/// Active sub-view within the WON Internet shell.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum WonSubView {
    Root,
    #[default]
    Login,
    CreateAccount,
    TermsOfUse,
    Credits,
    InternetLobby,
}

/// Active modal over [`WonSubView::InternetLobby`].
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum LobbyModal {
    #[default]
    None,
    CreateRoom,
    AdminAction {
        target_id: u16,
        target_name: String,
    },
    BadUserList,
}

/// Filter applied to the Internet Lobby game list.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum GameFilter {
    #[default]
    All,
    OpenOnly,
}

/// Joinability status of a game in the Internet Lobby.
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

/// Channel tag for multi-channel lobby chat.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ChatChannel {
    #[default]
    Room,
    Whisper,
    System,
    Motd,
}

impl ChatChannel {
    pub const fn tag(self) -> &'static str {
        match self {
            ChatChannel::Room => "Room",
            ChatChannel::Whisper => "Whisper",
            ChatChannel::System => "System",
            ChatChannel::Motd => "MOTD",
        }
    }

    pub const fn color(self) -> Color {
        match self {
            ChatChannel::Room => Color::WHITE,
            ChatChannel::Whisper => WHISPER_COLOR,
            ChatChannel::System => SYSTEM_CHAT_COLOR,
            ChatChannel::Motd => MOTD_COLOR,
        }
    }
}

/// Moderator admin action kinds (`AdminActionDialog`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum AdminActionKind {
    #[default]
    Warn,
    Mute,
    Unmute,
    Kick,
    Ban,
}

impl AdminActionKind {
    pub const ALL: [AdminActionKind; 5] = [
        AdminActionKind::Warn,
        AdminActionKind::Mute,
        AdminActionKind::Unmute,
        AdminActionKind::Kick,
        AdminActionKind::Ban,
    ];

    pub const fn label(self) -> &'static str {
        match self {
            AdminActionKind::Warn => "Warn",
            AdminActionKind::Mute => "Mute",
            AdminActionKind::Unmute => "Unmute",
            AdminActionKind::Kick => "Kick",
            AdminActionKind::Ban => "Ban",
        }
    }
}

/// One chat room in the Room List sidebar.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WonRoomRow {
    pub id: u32,
    pub name: String,
    pub user_count: u16,
    pub max_users: u16,
    pub has_password: bool,
}

/// One hosted game in the Internet Lobby game list table.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WonGameRow {
    pub id: u32,
    pub name: String,
    pub host: String,
    pub players: u8,
    pub max_players: u8,
    pub skill_level: u8,
    pub status: GameStatus,
    pub ping_ms: u16,
    pub has_password: bool,
}

impl WonGameRow {
    pub fn is_joinable(&self) -> bool {
        self.status == GameStatus::Open && self.players < self.max_players
    }

    pub fn skill_label(&self) -> &'static str {
        SKILL_LEVELS.get(self.skill_level as usize).copied().unwrap_or(SKILL_LEVELS[0])
    }
}

/// One player in the Internet Lobby Player List sidebar.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WonPlayerRow {
    pub id: u16,
    pub name: String,
    pub is_friend: bool,
    pub is_muted: bool,
    pub is_ignored: bool,
    pub is_moderator: bool,
    pub is_local: bool,
}

impl WonPlayerRow {
    /// Formats inline status badges for display (`[Mod]`, `[Friend]`, `[Muted]`, `[Ignored]`).
    pub fn badges(&self) -> String {
        let mut parts = Vec::new();
        if self.is_moderator {
            parts.push("[Mod]");
        }
        if self.is_friend {
            parts.push("[Friend]");
        }
        if self.is_muted {
            parts.push("[Muted]");
        }
        if self.is_ignored {
            parts.push("[Ignored]");
        }
        parts.join(" ")
    }
}

/// One entry in the moderator Bad User list (`BadUserDialog`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct BadUserEntry {
    pub name: String,
    pub is_banned: bool,
    pub is_muted: bool,
    pub reason: String,
    pub remaining_mins: u32,
}

/// One line in the multi-channel lobby chat log.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WonChatEntry {
    pub timestamp: String,
    pub sender: String,
    pub recipient: Option<String>,
    pub text: String,
    pub channel: ChatChannel,
}

/// Form state for WON Account Login.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LoginForm {
    pub username: String,
    pub password: String,
    pub remember_password: bool,
    pub error: Option<String>,
}

/// Form state for WON Account Creation.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CreateAccountForm {
    pub username: String,
    pub password: String,
    pub confirm_password: String,
    pub email: String,
    pub tou_accepted: bool,
    pub error: Option<String>,
}

/// Form state for Create Room modal.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CreateRoomForm {
    pub name: String,
    pub password_protected: bool,
    pub password: String,
    pub error: Option<String>,
}

/// Form state for Admin Action modal.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AdminActionForm {
    pub kind: AdminActionKind,
    pub duration_mins: u32,
    pub comment: String,
}

impl Default for AdminActionForm {
    fn default() -> Self {
        AdminActionForm { kind: AdminActionKind::Warn, duration_mins: 10, comment: String::new() }
    }
}

/// Result of parsing a chat input line (supports `/w <user> <msg>` and `/whisper <user> <msg>`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ParsedChat {
    Room(String),
    Whisper { target: String, text: String },
}

/// Matches `ee_won_lobby::dialogs::create_enabled` (`CreateRoomDialog::CheckInput`):
/// requires a non-empty room name, and a non-empty password when password protection is enabled.
pub fn check_name_and_password(name: &str, password_required: bool, password: &str) -> Result<(), &'static str> {
    if name.trim().is_empty() {
        return Err("Room name cannot be empty.");
    }
    if password_required && password.trim().is_empty() {
        return Err("Password is required when room is password-protected.");
    }
    Ok(())
}

/// Validates WON Login credentials.
pub fn validate_login(username: &str, password: &str) -> Result<(), &'static str> {
    let user = username.trim();
    if user.len() < 3 {
        return Err("Username must be at least 3 characters.");
    }
    if user.chars().any(char::is_whitespace) {
        return Err("Username cannot contain spaces.");
    }
    if password.len() < 4 {
        return Err("Password must be at least 4 characters.");
    }
    Ok(())
}

/// Validates WON Create Account form fields, including TOU acceptance gating.
pub fn validate_create_account(form: &CreateAccountForm) -> Result<(), &'static str> {
    let user = form.username.trim();
    if user.len() < 3 || user.len() > 24 {
        return Err("Username must be 3 to 24 characters.");
    }
    if !user.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-') {
        return Err("Username may only contain letters, digits, '_' or '-'.");
    }
    if form.password.len() < 4 || form.password.len() > 32 {
        return Err("Password must be 4 to 32 characters.");
    }
    if form.password != form.confirm_password {
        return Err("Passwords do not match.");
    }
    let email = form.email.trim();
    let valid_email = match email.split_once('@') {
        Some((local, domain)) => {
            !local.is_empty() && domain.contains('.') && !domain.starts_with('.') && !domain.ends_with('.')
        }
        None => false,
    };
    if !valid_email {
        return Err("Please enter a valid email address.");
    }
    if !form.tou_accepted {
        return Err("You must accept the Terms of Use before creating an account.");
    }
    Ok(())
}

/// Parses a chat input line into either a room message or a `/w` / `/whisper` direct message.
pub fn parse_chat_input(raw: &str) -> Option<ParsedChat> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    if let Some(rest) = trimmed.strip_prefix("/w ").or_else(|| trimmed.strip_prefix("/whisper ")) {
        let rest = rest.trim();
        let mut parts = rest.splitn(2, char::is_whitespace);
        let target = parts.next()?.trim();
        let msg = parts.next()?.trim();
        if target.is_empty() || msg.is_empty() {
            return None;
        }
        return Some(ParsedChat::Whisper { target: target.to_owned(), text: msg.to_owned() });
    }
    Some(ParsedChat::Room(trimmed.to_owned()))
}

/// Host abstraction for reading WON Internet state without live sockets or `unsafe`.
pub trait WonInternetHost {
    fn connection_status(&mut self) -> ConnectionStatus;
    fn motd(&mut self) -> String;
    fn server_news(&mut self) -> String;
    fn username(&mut self) -> String;
    fn is_logged_in(&mut self) -> bool;
    fn is_moderator(&mut self) -> bool;
    fn tou_text(&mut self) -> String;
    fn credits_text(&mut self) -> String;
    fn rooms(&mut self) -> Vec<WonRoomRow>;
    fn games(&mut self) -> Vec<WonGameRow>;
    fn players(&mut self) -> Vec<WonPlayerRow>;
    fn bad_users(&mut self) -> Vec<BadUserEntry>;
    fn chat_log(&mut self) -> Vec<WonChatEntry>;
}

/// Immutable snapshot of WON Internet lobby & account state read on the UI thread.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WonInternetSnapshot {
    pub active_tab: RootTab,
    pub sub_view: WonSubView,
    pub connection_status: ConnectionStatus,
    pub motd: String,
    pub server_news: String,
    pub username: String,
    pub is_logged_in: bool,
    pub is_moderator: bool,
    pub tou_text: String,
    pub credits_text: String,
    pub rooms: Vec<WonRoomRow>,
    pub selected_room: Option<usize>,
    pub games: Vec<WonGameRow>,
    pub selected_game: Option<usize>,
    pub game_filter: GameFilter,
    pub players: Vec<WonPlayerRow>,
    pub selected_player: Option<usize>,
    pub bad_users: Vec<BadUserEntry>,
    pub chat: Vec<WonChatEntry>,
    pub chat_filter: Option<ChatChannel>,
}

/// Alias matching the sibling `iced_ui` module convention.
pub type Snapshot = WonInternetSnapshot;

impl Default for WonInternetSnapshot {
    fn default() -> Self {
        WonInternetSnapshot {
            active_tab: RootTab::Internet,
            sub_view: WonSubView::Login,
            connection_status: ConnectionStatus::Connected,
            motd: String::from("Welcome to Empire Earth Online (WON.net)."),
            server_news: String::from("Server status: All regions online. Have fun and play fair!"),
            username: String::new(),
            is_logged_in: false,
            is_moderator: false,
            tou_text: DEFAULT_TOU_TEXT.to_owned(),
            credits_text: DEFAULT_CREDITS_TEXT.to_owned(),
            rooms: Vec::new(),
            selected_room: None,
            games: Vec::new(),
            selected_game: None,
            game_filter: GameFilter::All,
            players: Vec::new(),
            selected_player: None,
            bad_users: Vec::new(),
            chat: Vec::new(),
            chat_filter: None,
        }
    }
}

impl WonInternetSnapshot {
    /// Builds a [`WonInternetSnapshot`] by querying `host`.
    pub fn read(host: &mut impl WonInternetHost) -> Self {
        let is_logged_in = host.is_logged_in();
        let rooms = host.rooms();
        let games = host.games();
        let players = host.players();
        let selected_room = (!rooms.is_empty()).then_some(0);
        let selected_game = (!games.is_empty()).then_some(0);
        let selected_player = (!players.is_empty()).then_some(0);
        let tou = host.tou_text();
        let credits = host.credits_text();
        WonInternetSnapshot {
            active_tab: RootTab::Internet,
            sub_view: if is_logged_in { WonSubView::InternetLobby } else { WonSubView::Login },
            connection_status: host.connection_status(),
            motd: host.motd(),
            server_news: host.server_news(),
            username: host.username(),
            is_logged_in,
            is_moderator: host.is_moderator(),
            tou_text: if tou.is_empty() { DEFAULT_TOU_TEXT.to_owned() } else { tou },
            credits_text: if credits.is_empty() { DEFAULT_CREDITS_TEXT.to_owned() } else { credits },
            rooms,
            selected_room,
            games,
            selected_game,
            game_filter: GameFilter::All,
            players,
            selected_player,
            bad_users: host.bad_users(),
            chat: host.chat_log(),
            chat_filter: None,
        }
    }

    /// Returns `(original_index, &WonGameRow)` matching the active [`GameFilter`].
    pub fn filtered_games(&self) -> Vec<(usize, &WonGameRow)> {
        self.games
            .iter()
            .enumerate()
            .filter(|(_, g)| match self.game_filter {
                GameFilter::All => true,
                GameFilter::OpenOnly => g.is_joinable(),
            })
            .collect()
    }

    /// Returns chat lines matching the active channel filter (`None` = all channels).
    pub fn filtered_chat(&self) -> Vec<&WonChatEntry> {
        self.chat
            .iter()
            .filter(|c| match self.chat_filter {
                None => true,
                Some(ch) => c.channel == ch,
            })
            .collect()
    }
}

/// Messages produced by WON Internet widgets.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Message {
    // Root navigation shell
    SelectRootTab(RootTab),
    OpenRootOverview,
    OpenOptions,
    OpenCredits,
    CloseCredits,
    BackToMainMenu,
    EnterInternetMode,
    // Login view
    LoginUsernameChanged(String),
    LoginPasswordChanged(String),
    ToggleRememberPassword,
    SubmitLogin,
    OpenCreateAccount,
    // Create Account & TOU
    CreateUsernameChanged(String),
    CreatePasswordChanged(String),
    CreateConfirmPasswordChanged(String),
    CreateEmailChanged(String),
    OpenTou,
    AcceptTou,
    DeclineTou,
    SubmitCreateAccount,
    CancelCreateAccount,
    // Internet Lobby: rooms
    SelectRoom(usize),
    OpenCreateRoomModal,
    CreateRoomNameChanged(String),
    ToggleCreateRoomPassword,
    CreateRoomPasswordChanged(String),
    ConfirmCreateRoom,
    CancelLobbyModal,
    // Internet Lobby: games
    SetGameFilter(GameFilter),
    SelectGame(usize),
    JoinSelectedGame,
    HostGame,
    RefreshGames,
    // Internet Lobby: players & moderation
    SelectPlayer(usize),
    PrepareWhisperSelected,
    AddSelectedFriend,
    ToggleIgnoreSelected,
    OpenAdminActionModal,
    SelectAdminActionKind(AdminActionKind),
    AdminDurationChanged(String),
    AdminCommentChanged(String),
    ConfirmAdminAction,
    OpenBadUserList,
    RemoveBadUser(String),
    // Internet Lobby: chat
    SetChatFilter(Option<ChatChannel>),
    ChatInputChanged(String),
    SendChat,
    Logout,
}

/// Actions dispatched from the graphics thread back to the UI thread / `ee_won_lobby`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum WonInternetAction {
    SelectRootTab(RootTab),
    OpenOptions,
    BackToMainMenu,
    Login { username: String, password: String, remember_password: bool },
    CreateAccount { username: String, password: String, email: String },
    AcceptTou,
    DeclineTou,
    JoinRoom { room_id: u32, room_name: String },
    CreateRoom { name: String, password: Option<String> },
    JoinGame { game_id: u32, game_name: String },
    HostGame,
    RefreshGames,
    SendRoomChat(String),
    SendWhisper { target: String, text: String },
    AddFriend(String),
    ToggleIgnore { player_id: u16, player_name: String, ignored: bool },
    AdminAction { kind: AdminActionKind, target_id: u16, target_name: String, duration_mins: u32, comment: String },
    RemoveBadUser(String),
    Logout,
}

/// Alias matching the sibling `iced_ui` module convention.
pub type Action = WonInternetAction;

/// Graphics assets for the WON Internet screens.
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
            background: theme::synthetic_background(88),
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

/// Interactive state of the WON Internet Root, Login, and Lobby screens on the graphics thread.
pub struct WonRootScreen {
    assets: Assets,
    snapshot: WonInternetSnapshot,
    login_form: LoginForm,
    create_account_form: CreateAccountForm,
    create_room_form: CreateRoomForm,
    admin_form: AdminActionForm,
    lobby_modal: LobbyModal,
    chat_input: String,
    tou_return_view: WonSubView,
    credits_return_view: WonSubView,
}

/// View helper for rendering the WON Account / Login & Create Account screens.
pub struct WonLoginView<'a> {
    screen: &'a WonRootScreen,
}

/// View helper for rendering the WON Internet Lobby Browser & Chat Rooms screen.
pub struct WonInternetLobbyView<'a> {
    screen: &'a WonRootScreen,
}

impl WonRootScreen {
    pub fn new(assets: Assets, snapshot: WonInternetSnapshot) -> Self {
        let login_form = LoginForm { username: snapshot.username.clone(), ..LoginForm::default() };
        WonRootScreen {
            assets,
            snapshot,
            login_form,
            create_account_form: CreateAccountForm::default(),
            create_room_form: CreateRoomForm::default(),
            admin_form: AdminActionForm::default(),
            lobby_modal: LobbyModal::None,
            chat_input: String::new(),
            tou_return_view: WonSubView::Login,
            credits_return_view: WonSubView::Login,
        }
    }

    /// Replaces the snapshot on (re)open.
    pub fn set_snapshot(&mut self, snapshot: WonInternetSnapshot) {
        self.login_form.username = snapshot.username.clone();
        self.login_form.error = None;
        self.snapshot = snapshot;
        self.lobby_modal = LobbyModal::None;
        self.chat_input.clear();
    }

    /// Live refresh from the UI thread: preserves open modals, chat draft, and local selections where still valid.
    pub fn refresh_snapshot(&mut self, mut snapshot: WonInternetSnapshot) {
        snapshot.sub_view = self.snapshot.sub_view;
        snapshot.active_tab = self.snapshot.active_tab;
        snapshot.game_filter = self.snapshot.game_filter;
        snapshot.chat_filter = self.snapshot.chat_filter;
        if let Some(prev) = self.snapshot.selected_room {
            if prev < snapshot.rooms.len() {
                snapshot.selected_room = Some(prev);
            }
        }
        if let Some(prev) = self.snapshot.selected_game {
            if prev < snapshot.games.len() {
                snapshot.selected_game = Some(prev);
            }
        }
        if let Some(prev) = self.snapshot.selected_player {
            if prev < snapshot.players.len() {
                snapshot.selected_player = Some(prev);
            }
        }
        self.snapshot = snapshot;
    }

    pub fn sub_view(&self) -> WonSubView {
        self.snapshot.sub_view
    }

    pub fn active_tab(&self) -> RootTab {
        self.snapshot.active_tab
    }

    pub fn snapshot(&self) -> &WonInternetSnapshot {
        &self.snapshot
    }

    pub fn login_form(&self) -> &LoginForm {
        &self.login_form
    }

    pub fn create_account_form(&self) -> &CreateAccountForm {
        &self.create_account_form
    }

    pub fn create_room_form(&self) -> &CreateRoomForm {
        &self.create_room_form
    }

    pub fn lobby_modal(&self) -> &LobbyModal {
        &self.lobby_modal
    }

    pub fn chat_input(&self) -> &str {
        &self.chat_input
    }

    pub fn login_view(&self) -> WonLoginView<'_> {
        WonLoginView { screen: self }
    }

    pub fn lobby_view(&self) -> WonInternetLobbyView<'_> {
        WonInternetLobbyView { screen: self }
    }

    /// Processes a widget [`Message`], mutating local UI state and returning any [`WonInternetAction`]s.
    pub fn update(&mut self, msg: Message) -> Vec<WonInternetAction> {
        match msg {
            Message::SelectRootTab(tab) => {
                self.snapshot.active_tab = tab;
                if tab == RootTab::Internet {
                    self.snapshot.sub_view =
                        if self.snapshot.is_logged_in { WonSubView::InternetLobby } else { WonSubView::Login };
                } else {
                    self.snapshot.sub_view = WonSubView::Root;
                }
                vec![WonInternetAction::SelectRootTab(tab)]
            }
            Message::OpenRootOverview => {
                self.snapshot.sub_view = WonSubView::Root;
                Vec::new()
            }
            Message::OpenOptions => vec![WonInternetAction::OpenOptions],
            Message::OpenCredits => {
                if self.snapshot.sub_view != WonSubView::Credits {
                    self.credits_return_view = self.snapshot.sub_view;
                    self.snapshot.sub_view = WonSubView::Credits;
                }
                Vec::new()
            }
            Message::CloseCredits => {
                self.snapshot.sub_view = self.credits_return_view;
                Vec::new()
            }
            Message::BackToMainMenu => vec![WonInternetAction::BackToMainMenu],
            Message::EnterInternetMode => {
                self.snapshot.active_tab = RootTab::Internet;
                self.snapshot.sub_view =
                    if self.snapshot.is_logged_in { WonSubView::InternetLobby } else { WonSubView::Login };
                Vec::new()
            }
            Message::LoginUsernameChanged(v) => {
                self.login_form.username = v.chars().take(24).collect();
                self.login_form.error = None;
                Vec::new()
            }
            Message::LoginPasswordChanged(v) => {
                self.login_form.password = v.chars().take(32).collect();
                self.login_form.error = None;
                Vec::new()
            }
            Message::ToggleRememberPassword => {
                self.login_form.remember_password = !self.login_form.remember_password;
                Vec::new()
            }
            Message::SubmitLogin => match validate_login(&self.login_form.username, &self.login_form.password) {
                Ok(()) => {
                    let username = self.login_form.username.trim().to_owned();
                    let password = self.login_form.password.clone();
                    let remember_password = self.login_form.remember_password;
                    self.login_form.error = None;
                    self.snapshot.username = username.clone();
                    self.snapshot.is_logged_in = true;
                    self.snapshot.connection_status = ConnectionStatus::Authenticated;
                    self.snapshot.sub_view = WonSubView::InternetLobby;
                    vec![WonInternetAction::Login { username, password, remember_password }]
                }
                Err(err) => {
                    self.login_form.error = Some(err.to_owned());
                    Vec::new()
                }
            },
            Message::OpenCreateAccount => {
                self.create_account_form.error = None;
                self.snapshot.sub_view = WonSubView::CreateAccount;
                Vec::new()
            }
            Message::CreateUsernameChanged(v) => {
                self.create_account_form.username = v.chars().take(24).collect();
                self.create_account_form.error = None;
                Vec::new()
            }
            Message::CreatePasswordChanged(v) => {
                self.create_account_form.password = v.chars().take(32).collect();
                self.create_account_form.error = None;
                Vec::new()
            }
            Message::CreateConfirmPasswordChanged(v) => {
                self.create_account_form.confirm_password = v.chars().take(32).collect();
                self.create_account_form.error = None;
                Vec::new()
            }
            Message::CreateEmailChanged(v) => {
                self.create_account_form.email = v.chars().take(64).collect();
                self.create_account_form.error = None;
                Vec::new()
            }
            Message::OpenTou => {
                if self.snapshot.sub_view != WonSubView::TermsOfUse {
                    self.tou_return_view = self.snapshot.sub_view;
                    self.snapshot.sub_view = WonSubView::TermsOfUse;
                }
                Vec::new()
            }
            Message::AcceptTou => {
                self.create_account_form.tou_accepted = true;
                self.create_account_form.error = None;
                self.snapshot.sub_view = self.tou_return_view;
                vec![WonInternetAction::AcceptTou]
            }
            Message::DeclineTou => {
                self.create_account_form.tou_accepted = false;
                self.snapshot.sub_view = self.tou_return_view;
                vec![WonInternetAction::DeclineTou]
            }
            Message::SubmitCreateAccount => match validate_create_account(&self.create_account_form) {
                Ok(()) => {
                    let username = self.create_account_form.username.trim().to_owned();
                    let password = self.create_account_form.password.clone();
                    let email = self.create_account_form.email.trim().to_owned();
                    self.create_account_form.error = None;
                    self.login_form.username = username.clone();
                    self.snapshot.username = username.clone();
                    self.snapshot.is_logged_in = true;
                    self.snapshot.connection_status = ConnectionStatus::Authenticated;
                    self.snapshot.sub_view = WonSubView::InternetLobby;
                    vec![WonInternetAction::CreateAccount { username, password, email }]
                }
                Err(err) => {
                    self.create_account_form.error = Some(err.to_owned());
                    Vec::new()
                }
            },
            Message::CancelCreateAccount => {
                self.create_account_form.error = None;
                self.snapshot.sub_view = WonSubView::Login;
                Vec::new()
            }
            Message::SelectRoom(idx) => {
                let Some(room) = self.snapshot.rooms.get(idx) else { return Vec::new() };
                self.snapshot.selected_room = Some(idx);
                vec![WonInternetAction::JoinRoom { room_id: room.id, room_name: room.name.clone() }]
            }
            Message::OpenCreateRoomModal => {
                self.create_room_form = CreateRoomForm::default();
                self.lobby_modal = LobbyModal::CreateRoom;
                Vec::new()
            }
            Message::CreateRoomNameChanged(v) => {
                self.create_room_form.name = v.chars().take(32).collect();
                self.create_room_form.error = None;
                Vec::new()
            }
            Message::ToggleCreateRoomPassword => {
                self.create_room_form.password_protected = !self.create_room_form.password_protected;
                if !self.create_room_form.password_protected {
                    self.create_room_form.password.clear();
                }
                self.create_room_form.error = None;
                Vec::new()
            }
            Message::CreateRoomPasswordChanged(v) => {
                self.create_room_form.password = v.chars().take(24).collect();
                self.create_room_form.error = None;
                Vec::new()
            }
            Message::ConfirmCreateRoom => {
                match check_name_and_password(
                    &self.create_room_form.name,
                    self.create_room_form.password_protected,
                    &self.create_room_form.password,
                ) {
                    Ok(()) => {
                        let name = self.create_room_form.name.trim().to_owned();
                        let password =
                            self.create_room_form.password_protected.then(|| self.create_room_form.password.clone());
                        let next_id = self.snapshot.rooms.iter().map(|r| r.id).max().unwrap_or(100) + 1;
                        self.snapshot.rooms.push(WonRoomRow {
                            id: next_id,
                            name: name.clone(),
                            user_count: 1,
                            max_users: 64,
                            has_password: password.is_some(),
                        });
                        self.snapshot.selected_room = Some(self.snapshot.rooms.len() - 1);
                        self.lobby_modal = LobbyModal::None;
                        vec![WonInternetAction::CreateRoom { name, password }]
                    }
                    Err(err) => {
                        self.create_room_form.error = Some(err.to_owned());
                        Vec::new()
                    }
                }
            }
            Message::CancelLobbyModal => {
                self.lobby_modal = LobbyModal::None;
                Vec::new()
            }
            Message::SetGameFilter(filter) => {
                self.snapshot.game_filter = filter;
                // Keep selection valid within filtered list.
                let visible = self.snapshot.filtered_games();
                if let Some(sel) = self.snapshot.selected_game {
                    if !visible.iter().any(|(i, _)| *i == sel) {
                        self.snapshot.selected_game = visible.first().map(|(i, _)| *i);
                    }
                } else {
                    self.snapshot.selected_game = visible.first().map(|(i, _)| *i);
                }
                Vec::new()
            }
            Message::SelectGame(idx) => {
                if idx < self.snapshot.games.len() {
                    self.snapshot.selected_game = Some(idx);
                }
                Vec::new()
            }
            Message::JoinSelectedGame => {
                let Some(idx) = self.snapshot.selected_game else { return Vec::new() };
                let Some(game) = self.snapshot.games.get(idx) else { return Vec::new() };
                if !game.is_joinable() {
                    return Vec::new();
                }
                vec![WonInternetAction::JoinGame { game_id: game.id, game_name: game.name.clone() }]
            }
            Message::HostGame => vec![WonInternetAction::HostGame],
            Message::RefreshGames => vec![WonInternetAction::RefreshGames],
            Message::SelectPlayer(idx) => {
                if idx < self.snapshot.players.len() {
                    self.snapshot.selected_player = Some(idx);
                }
                Vec::new()
            }
            Message::PrepareWhisperSelected => {
                if let Some(p) = self.selected_player() {
                    if !p.is_local {
                        self.chat_input = format!("/w {} ", p.name);
                    }
                }
                Vec::new()
            }
            Message::AddSelectedFriend => {
                let Some(idx) = self.snapshot.selected_player else { return Vec::new() };
                let Some(p) = self.snapshot.players.get_mut(idx) else { return Vec::new() };
                if p.is_local {
                    return Vec::new();
                }
                p.is_friend = true;
                vec![WonInternetAction::AddFriend(p.name.clone())]
            }
            Message::ToggleIgnoreSelected => {
                let Some(idx) = self.snapshot.selected_player else { return Vec::new() };
                let Some(p) = self.snapshot.players.get_mut(idx) else { return Vec::new() };
                if p.is_local {
                    return Vec::new();
                }
                p.is_ignored = !p.is_ignored;
                vec![WonInternetAction::ToggleIgnore {
                    player_id: p.id,
                    player_name: p.name.clone(),
                    ignored: p.is_ignored,
                }]
            }
            Message::OpenAdminActionModal => {
                if !self.snapshot.is_moderator {
                    return Vec::new();
                }
                let Some((target_id, target_name)) =
                    self.selected_player().filter(|p| !p.is_local).map(|p| (p.id, p.name.clone()))
                else {
                    return Vec::new();
                };
                self.admin_form = AdminActionForm::default();
                self.lobby_modal = LobbyModal::AdminAction { target_id, target_name };
                Vec::new()
            }
            Message::SelectAdminActionKind(kind) => {
                self.admin_form.kind = kind;
                Vec::new()
            }
            Message::AdminDurationChanged(val) => {
                let digits: String = val.chars().filter(char::is_ascii_digit).take(4).collect();
                self.admin_form.duration_mins = digits.parse().unwrap_or(0);
                Vec::new()
            }
            Message::AdminCommentChanged(val) => {
                self.admin_form.comment = val.chars().take(120).collect();
                Vec::new()
            }
            Message::ConfirmAdminAction => {
                let LobbyModal::AdminAction { target_id, target_name } = self.lobby_modal.clone() else {
                    return Vec::new();
                };
                if !self.snapshot.is_moderator {
                    self.lobby_modal = LobbyModal::None;
                    return Vec::new();
                }
                let kind = self.admin_form.kind;
                let duration_mins = self.admin_form.duration_mins;
                let comment = self.admin_form.comment.trim().to_owned();

                match kind {
                    AdminActionKind::Mute => {
                        if let Some(p) = self.snapshot.players.iter_mut().find(|p| p.id == target_id) {
                            p.is_muted = true;
                        }
                        self.upsert_bad_user(&target_name, false, true, &comment, duration_mins);
                    }
                    AdminActionKind::Unmute => {
                        if let Some(p) = self.snapshot.players.iter_mut().find(|p| p.id == target_id) {
                            p.is_muted = false;
                        }
                        self.snapshot.bad_users.retain(|b| !(b.name == target_name && !b.is_banned));
                    }
                    AdminActionKind::Kick => {
                        self.snapshot.players.retain(|p| p.id != target_id);
                    }
                    AdminActionKind::Ban => {
                        self.snapshot.players.retain(|p| p.id != target_id);
                        self.upsert_bad_user(&target_name, true, false, &comment, duration_mins);
                    }
                    AdminActionKind::Warn => {}
                }

                self.snapshot.chat.push(WonChatEntry {
                    timestamp: String::from("Now"),
                    sender: String::from("Moderator"),
                    recipient: None,
                    text: format!("{} applied to {target_name}.", kind.label()),
                    channel: ChatChannel::System,
                });
                self.lobby_modal = LobbyModal::None;
                vec![WonInternetAction::AdminAction { kind, target_id, target_name, duration_mins, comment }]
            }
            Message::OpenBadUserList => {
                self.lobby_modal = LobbyModal::BadUserList;
                Vec::new()
            }
            Message::RemoveBadUser(name) => {
                self.snapshot.bad_users.retain(|b| b.name != name);
                if let Some(p) = self.snapshot.players.iter_mut().find(|p| p.name == name) {
                    p.is_muted = false;
                }
                vec![WonInternetAction::RemoveBadUser(name)]
            }
            Message::SetChatFilter(filter) => {
                self.snapshot.chat_filter = filter;
                Vec::new()
            }
            Message::ChatInputChanged(v) => {
                self.chat_input = v.chars().take(240).collect();
                Vec::new()
            }
            Message::SendChat => {
                let Some(parsed) = parse_chat_input(&self.chat_input) else {
                    return Vec::new();
                };
                self.chat_input.clear();
                let sender = if self.snapshot.username.is_empty() {
                    String::from("Player")
                } else {
                    self.snapshot.username.clone()
                };
                match parsed {
                    ParsedChat::Room(text) => {
                        self.snapshot.chat.push(WonChatEntry {
                            timestamp: String::from("Now"),
                            sender,
                            recipient: None,
                            text: text.clone(),
                            channel: ChatChannel::Room,
                        });
                        vec![WonInternetAction::SendRoomChat(text)]
                    }
                    ParsedChat::Whisper { target, text } => {
                        self.snapshot.chat.push(WonChatEntry {
                            timestamp: String::from("Now"),
                            sender,
                            recipient: Some(target.clone()),
                            text: text.clone(),
                            channel: ChatChannel::Whisper,
                        });
                        vec![WonInternetAction::SendWhisper { target, text }]
                    }
                }
            }
            Message::Logout => {
                self.snapshot.is_logged_in = false;
                self.snapshot.connection_status = ConnectionStatus::Connected;
                self.snapshot.sub_view = WonSubView::Login;
                self.lobby_modal = LobbyModal::None;
                vec![WonInternetAction::Logout]
            }
        }
    }

    fn selected_player(&self) -> Option<&WonPlayerRow> {
        self.snapshot.selected_player.and_then(|i| self.snapshot.players.get(i))
    }

    fn upsert_bad_user(&mut self, name: &str, is_banned: bool, is_muted: bool, reason: &str, remaining_mins: u32) {
        if let Some(entry) = self.snapshot.bad_users.iter_mut().find(|b| b.name == name) {
            entry.is_banned |= is_banned;
            entry.is_muted |= is_muted;
            if !reason.is_empty() {
                entry.reason = reason.to_owned();
            }
            entry.remaining_mins = remaining_mins;
        } else {
            self.snapshot.bad_users.push(BadUserEntry {
                name: name.to_owned(),
                is_banned,
                is_muted,
                reason: if reason.is_empty() { String::from("Moderator action") } else { reason.to_owned() },
                remaining_mins,
            });
        }
    }

    /// Builds the iced view tree for the active WON Internet sub-view at logical `size`.
    pub fn view<R: UiRenderer + 'static>(&self, size: Size) -> Element<'_, Message, R> {
        let (sx, sy) = (size.width / DESIGN.width, size.height / DESIGN.height);
        let bg: Element<'_, Message, R> = image(self.assets.background.clone())
            .width(Length::Fill)
            .height(Length::Fill)
            .content_fit(iced_core::ContentFit::Fill)
            .into();

        let mut layers: Vec<Element<'_, Message, R>> = vec![bg];
        self.push_top_nav(&mut layers, size, sx, sy);

        match self.snapshot.sub_view {
            WonSubView::Root => self.push_root_overview(&mut layers, size, sx, sy),
            WonSubView::Login => self.login_view().push_login_layers(&mut layers, size, sx, sy),
            WonSubView::CreateAccount => self.login_view().push_create_account_layers(&mut layers, size, sx, sy),
            WonSubView::TermsOfUse => self.login_view().push_tou_layers(&mut layers, size, sx, sy),
            WonSubView::Credits => self.login_view().push_credits_layers(&mut layers, size, sx, sy),
            WonSubView::InternetLobby => self.lobby_view().push_lobby_layers(&mut layers, size, sx, sy),
        }

        Stack::with_children(layers).width(Length::Fill).height(Length::Fill).into()
    }

    fn push_top_nav<'a, R: UiRenderer + 'static>(
        &'a self,
        layers: &mut Vec<Element<'a, Message, R>>,
        size: Size,
        sx: f32,
        sy: f32,
    ) {
        let font_bold = theme::sans(iced_core::font::Weight::Bold);
        let font_norm = theme::sans(iced_core::font::Weight::Normal);
        let nav_rect = theme::scale_rect(RECT_TOP_NAV, size);
        layers.push(place_rect(SkinnedPanel::new(self.assets.gold_panel.clone(), 0.82, false, sx, sy), nav_rect));

        let tab_btn = |tab: RootTab, key: &'static str| -> Element<'a, Message, R> {
            let active = self.snapshot.active_tab == tab;
            let mut skin = theme::flat_button_skin(if active { 0.85 } else { 0.45 }, (13.0 * sy).max(10.0));
            if active {
                skin.background = ROW_SELECTED_BG;
                skin.border_color = TITLE_GOLD;
                skin.text_color = TITLE_GOLD;
            }
            FlatButton::new(skin, key, tab.label()).on_press(Message::SelectRootTab(tab)).into()
        };

        let util_skin = theme::flat_button_skin(0.55, (12.0 * sy).max(9.0));
        let options_btn: Element<'a, Message, R> =
            FlatButton::new(util_skin.clone(), "won_nav_options", "Options").on_press(Message::OpenOptions).into();
        let credits_btn: Element<'a, Message, R> =
            FlatButton::new(util_skin.clone(), "won_nav_credits", "Credits").on_press(Message::OpenCredits).into();
        let back_btn: Element<'a, Message, R> =
            FlatButton::new(util_skin, "won_nav_back", "Main Menu").on_press(Message::BackToMainMenu).into();

        let btn_h = (32.0 * sy).max(20.0);
        let nav_row = row![
            text("MULTIPLAYER").size((18.0 * sy).max(11.0)).font(font_bold).color(TITLE_GOLD),
            Space::new().width(14.0 * sx),
            container(tab_btn(RootTab::Internet, "won_tab_internet"))
                .width(Length::Fixed(104.0 * sx))
                .height(Length::Fixed(btn_h)),
            Space::new().width(6.0 * sx),
            container(tab_btn(RootTab::Lan, "won_tab_lan"))
                .width(Length::Fixed(86.0 * sx))
                .height(Length::Fixed(btn_h)),
            Space::new().width(6.0 * sx),
            container(tab_btn(RootTab::DirectConnect, "won_tab_direct"))
                .width(Length::Fixed(128.0 * sx))
                .height(Length::Fixed(btn_h)),
            Space::new().width(Length::Fill),
            text(self.snapshot.connection_status.label())
                .size((12.0 * sy).max(9.0))
                .font(font_norm)
                .color(self.snapshot.connection_status.color()),
            Space::new().width(12.0 * sx),
            container(options_btn).width(Length::Fixed(78.0 * sx)).height(Length::Fixed(btn_h)),
            Space::new().width(6.0 * sx),
            container(credits_btn).width(Length::Fixed(76.0 * sx)).height(Length::Fixed(btn_h)),
            Space::new().width(6.0 * sx),
            container(back_btn).width(Length::Fixed(92.0 * sx)).height(Length::Fixed(btn_h)),
        ]
        .align_y(alignment::Vertical::Center)
        .padding([0.0, 14.0 * sx]);

        layers.push(place_rect(
            container(nav_row).width(Length::Fill).height(Length::Fill).align_y(alignment::Vertical::Center),
            nav_rect,
        ));
    }

    fn push_root_overview<'a, R: UiRenderer + 'static>(
        &'a self,
        layers: &mut Vec<Element<'a, Message, R>>,
        size: Size,
        sx: f32,
        sy: f32,
    ) {
        let font_bold = theme::sans(iced_core::font::Weight::Bold);
        let font_norm = theme::sans(iced_core::font::Weight::Normal);

        let left_rect = theme::scale_rect(RECT_ROOT_LEFT, size);
        layers.push(place_rect(SkinnedPanel::new(self.assets.panel.clone(), 0.80, true, sx, sy), left_rect));

        let mode_desc = match self.snapshot.active_tab {
            RootTab::Internet => "Sign in with your WON account to browse rooms, chat, and join Internet games.",
            RootTab::Lan => "Play on your Local Area Network with automatic UDP game discovery.",
            RootTab::DirectConnect => "Connect directly to a host IP address and port.",
        };
        let btn_skin = scaled_button_skin(&self.assets.button, sy);
        let enter_btn: Element<'a, Message, R> =
            SkinnedButton::new(btn_skin, "won_root_enter_internet", "Enter Internet Lobby")
                .on_press(Message::EnterInternetMode)
                .into();

        let left_body = column![
            text(format!("{} MODE", self.snapshot.active_tab.label().to_uppercase()))
                .size((20.0 * sy).max(12.0))
                .font(font_bold)
                .color(TITLE_GOLD),
            Space::new().height(12.0 * sy),
            text(mode_desc).size((14.0 * sy).max(10.0)).font(font_norm).color(Color::WHITE),
            Space::new().height(18.0 * sy),
            text(format!("Connection: {}", self.snapshot.connection_status.label()))
                .size((14.0 * sy).max(10.0))
                .font(font_bold)
                .color(self.snapshot.connection_status.color()),
            Space::new().height(Length::Fill),
            container(enter_btn).width(Length::Fixed(280.0 * sx)).height(Length::Fixed(48.0 * sy)),
        ]
        .padding([20.0 * sy, 20.0 * sx])
        .width(Length::Fill)
        .height(Length::Fill);
        layers.push(place_rect(left_body, left_rect));

        let right_rect = theme::scale_rect(RECT_ROOT_RIGHT, size);
        layers.push(place_rect(SkinnedPanel::new(self.assets.panel.clone(), 0.80, false, sx, sy), right_rect));
        let news_body = column![
            text("MESSAGE OF THE DAY").size((16.0 * sy).max(11.0)).font(font_bold).color(TITLE_GOLD),
            Space::new().height(8.0 * sy),
            text(self.snapshot.motd.clone()).size((14.0 * sy).max(10.0)).font(font_norm).color(MOTD_COLOR),
            Space::new().height(20.0 * sy),
            text("SERVER NEWS").size((16.0 * sy).max(11.0)).font(font_bold).color(SUBHEADER_COLOR),
            Space::new().height(8.0 * sy),
            scrollable(
                text(self.snapshot.server_news.clone()).size((13.0 * sy).max(10.0)).font(font_norm).color(Color::WHITE)
            )
            .width(Length::Fill)
            .height(Length::Fill),
        ]
        .padding([20.0 * sy, 20.0 * sx])
        .width(Length::Fill)
        .height(Length::Fill);
        layers.push(place_rect(news_body, right_rect));

        self.push_bottom_back_bar(layers, size, sx, sy);
    }

    fn push_bottom_back_bar<'a, R: UiRenderer + 'static>(
        &'a self,
        layers: &mut Vec<Element<'a, Message, R>>,
        size: Size,
        sx: f32,
        sy: f32,
    ) {
        let bar_rect = theme::scale_rect(RECT_BOTTOM_BAR, size);
        let btn_skin = scaled_button_skin(&self.assets.button, sy);
        let back_btn: Element<'a, Message, R> = SkinnedButton::new(btn_skin, "won_bottom_back", "Back to Main Menu")
            .on_press(Message::BackToMainMenu)
            .into();
        let bar = row![
            Space::new().width(Length::Fill),
            container(back_btn).width(Length::Fixed(240.0 * sx)).height(Length::Fixed(bar_rect.height)),
        ]
        .width(Length::Fill)
        .height(Length::Fill);
        layers.push(place_rect(bar, bar_rect));
    }
}

impl<'a> WonLoginView<'a> {
    fn push_login_layers<R: UiRenderer + 'static>(
        &self,
        layers: &mut Vec<Element<'a, Message, R>>,
        size: Size,
        sx: f32,
        sy: f32,
    ) {
        let s = self.screen;
        let font_bold = theme::sans(iced_core::font::Weight::Bold);
        let font_norm = theme::sans(iced_core::font::Weight::Normal);

        let box_rect = theme::scale_rect(RECT_LOGIN_BOX, size);
        layers.push(place_rect(SkinnedPanel::new(s.assets.gold_panel.clone(), 0.86, true, sx, sy), box_rect));

        let user_input = text_input("WON Username...", &s.login_form.username)
            .on_input(Message::LoginUsernameChanged)
            .on_submit(Message::SubmitLogin)
            .size((14.0 * sy).max(10.0))
            .font(font_norm)
            .padding([6.0 * sy, 8.0 * sx])
            .style(input_style);
        let user_probed: Element<'a, Message, R> =
            ProbeWrap::new("won_login_username", s.login_form.username.clone(), user_input).into();

        let pass_input = text_input("Password...", &s.login_form.password)
            .secure(true)
            .on_input(Message::LoginPasswordChanged)
            .on_submit(Message::SubmitLogin)
            .size((14.0 * sy).max(10.0))
            .font(font_norm)
            .padding([6.0 * sy, 8.0 * sx])
            .style(input_style);
        let pass_probed: Element<'a, Message, R> =
            ProbeWrap::new("won_login_password", "*".repeat(s.login_form.password.len()), pass_input).into();

        let mut check_skin = s.assets.controls.checkbox.clone();
        check_skin.text_size = (13.0 * sy).max(10.0);
        check_skin.icon_size = (16.0 * sy).max(12.0);
        let remember_toggle: Element<'a, Message, R> =
            SkinnedToggle::new(check_skin, "won_login_remember", "Remember Password", s.login_form.remember_password)
                .on_press(Message::ToggleRememberPassword)
                .into();

        let btn_skin = scaled_button_skin(&s.assets.button, sy);
        let login_btn: Element<'a, Message, R> =
            SkinnedButton::new(btn_skin.clone(), "won_login_submit", "Login").on_press(Message::SubmitLogin).into();
        let create_btn: Element<'a, Message, R> = SkinnedButton::new(btn_skin, "won_login_create", "Create Account")
            .on_press(Message::OpenCreateAccount)
            .into();

        let flat_skin = theme::flat_button_skin(0.60, (12.0 * sy).max(9.0));
        let tou_btn: Element<'a, Message, R> =
            FlatButton::new(flat_skin.clone(), "won_login_tou", "Terms of Use").on_press(Message::OpenTou).into();
        let overview_btn: Element<'a, Message, R> = FlatButton::new(flat_skin, "won_login_overview", "Mode Overview")
            .on_press(Message::OpenRootOverview)
            .into();

        let error_line: Element<'a, Message, R> = match &s.login_form.error {
            Some(err) => text(err.clone()).size((13.0 * sy).max(10.0)).font(font_bold).color(ERROR_RED).into(),
            None => Space::new().height(16.0 * sy).into(),
        };

        let field_h = 34.0 * sy;
        let login_col = column![
            text("WON ACCOUNT LOGIN").size((22.0 * sy).max(12.0)).font(font_bold).color(TITLE_GOLD),
            Space::new().height(6.0 * sy),
            text("Sign in to join Empire Earth Internet rooms & games.")
                .size((13.0 * sy).max(10.0))
                .font(font_norm)
                .color(SUBHEADER_COLOR),
            Space::new().height(18.0 * sy),
            text("Username:").size((13.0 * sy).max(10.0)).font(font_bold).color(Color::WHITE),
            Space::new().height(4.0 * sy),
            container(user_probed).width(Length::Fill).height(Length::Fixed(field_h)),
            Space::new().height(12.0 * sy),
            text("Password:").size((13.0 * sy).max(10.0)).font(font_bold).color(Color::WHITE),
            Space::new().height(4.0 * sy),
            container(pass_probed).width(Length::Fill).height(Length::Fixed(field_h)),
            Space::new().height(12.0 * sy),
            container(remember_toggle).height(Length::Fixed(24.0 * sy)),
            Space::new().height(10.0 * sy),
            error_line,
            Space::new().height(Length::Fill),
            row![
                container(login_btn).width(Length::Fill).height(Length::Fixed(44.0 * sy)),
                Space::new().width(14.0 * sx),
                container(create_btn).width(Length::Fill).height(Length::Fixed(44.0 * sy)),
            ],
            Space::new().height(12.0 * sy),
            row![
                container(tou_btn).width(Length::Fill).height(Length::Fixed(30.0 * sy)),
                Space::new().width(12.0 * sx),
                container(overview_btn).width(Length::Fill).height(Length::Fixed(30.0 * sy)),
            ],
        ]
        .padding([24.0 * sy, 26.0 * sx])
        .width(Length::Fill)
        .height(Length::Fill);

        layers.push(place_rect(login_col, box_rect));

        // Right-hand MOTD & Server News panel
        let motd_rect = theme::scale_rect(RECT_LOGIN_MOTD, size);
        layers.push(place_rect(SkinnedPanel::new(s.assets.panel.clone(), 0.80, false, sx, sy), motd_rect));
        let motd_col = column![
            text("SERVER MOTD & NEWS").size((16.0 * sy).max(11.0)).font(font_bold).color(TITLE_GOLD),
            Space::new().height(10.0 * sy),
            text(s.snapshot.motd.clone()).size((14.0 * sy).max(10.0)).font(font_bold).color(MOTD_COLOR),
            Space::new().height(14.0 * sy),
            scrollable(
                text(s.snapshot.server_news.clone()).size((13.0 * sy).max(10.0)).font(font_norm).color(Color::WHITE)
            )
            .width(Length::Fill)
            .height(Length::Fill),
        ]
        .padding([22.0 * sy, 20.0 * sx])
        .width(Length::Fill)
        .height(Length::Fill);
        layers.push(place_rect(motd_col, motd_rect));

        s.push_bottom_back_bar(layers, size, sx, sy);
    }

    fn push_create_account_layers<R: UiRenderer + 'static>(
        &self,
        layers: &mut Vec<Element<'a, Message, R>>,
        size: Size,
        sx: f32,
        sy: f32,
    ) {
        let s = self.screen;
        let f = &s.create_account_form;
        let font_bold = theme::sans(iced_core::font::Weight::Bold);
        let font_norm = theme::sans(iced_core::font::Weight::Normal);

        let dlg_rect = theme::scale_rect(RECT_DIALOG_LARGE, size);
        layers.push(place_rect(SkinnedPanel::new(s.assets.gold_panel.clone(), 0.88, true, sx, sy), dlg_rect));

        let mk_input = |placeholder: &'static str,
                        val: &str,
                        secure: bool,
                        key: &'static str,
                        on_input: fn(String) -> Message|
         -> Element<'a, Message, R> {
            let mut ti = text_input(placeholder, val)
                .on_input(on_input)
                .size((14.0 * sy).max(10.0))
                .font(font_norm)
                .padding([6.0 * sy, 8.0 * sx])
                .style(input_style);
            if secure {
                ti = ti.secure(true);
            }
            let probe_val = if secure { "*".repeat(val.len()) } else { val.to_owned() };
            ProbeWrap::new(key, probe_val, ti).into()
        };

        let tou_status = if f.tou_accepted { "Terms of Use: Accepted" } else { "Terms of Use: Not Yet Accepted" };
        let tou_color = if f.tou_accepted { STATUS_OPEN_COLOR } else { STATUS_PROGRESS_COLOR };

        let flat_skin = theme::flat_button_skin(0.65, (13.0 * sy).max(10.0));
        let view_tou_btn: Element<'a, Message, R> =
            FlatButton::new(flat_skin, "won_create_view_tou", "View Terms of Use").on_press(Message::OpenTou).into();

        let btn_skin = scaled_button_skin(&s.assets.button, sy);
        let submit_btn: Element<'a, Message, R> =
            SkinnedButton::new(btn_skin.clone(), "won_create_submit", "Create Account")
                .on_press(Message::SubmitCreateAccount)
                .into();
        let cancel_btn: Element<'a, Message, R> = SkinnedButton::new(btn_skin, "won_create_cancel", "Back to Login")
            .on_press(Message::CancelCreateAccount)
            .into();

        let error_line: Element<'a, Message, R> = match &f.error {
            Some(err) => text(err.clone()).size((13.0 * sy).max(10.0)).font(font_bold).color(ERROR_RED).into(),
            None => Space::new().height(16.0 * sy).into(),
        };

        let label_w = 170.0 * sx;
        let field_h = 34.0 * sy;
        let body = column![
            text("CREATE WON ACCOUNT").size((22.0 * sy).max(12.0)).font(font_bold).color(TITLE_GOLD),
            Space::new().height(16.0 * sy),
            row![
                text("Username:")
                    .size((14.0 * sy).max(10.0))
                    .font(font_bold)
                    .color(Color::WHITE)
                    .width(Length::Fixed(label_w)),
                container(mk_input(
                    "3-24 characters...",
                    &f.username,
                    false,
                    "won_create_user",
                    Message::CreateUsernameChanged
                ))
                .width(Length::Fill)
                .height(Length::Fixed(field_h)),
            ]
            .align_y(alignment::Vertical::Center),
            Space::new().height(10.0 * sy),
            row![
                text("Password:")
                    .size((14.0 * sy).max(10.0))
                    .font(font_bold)
                    .color(Color::WHITE)
                    .width(Length::Fixed(label_w)),
                container(mk_input(
                    "4-32 characters...",
                    &f.password,
                    true,
                    "won_create_pass",
                    Message::CreatePasswordChanged
                ))
                .width(Length::Fill)
                .height(Length::Fixed(field_h)),
            ]
            .align_y(alignment::Vertical::Center),
            Space::new().height(10.0 * sy),
            row![
                text("Confirm Password:")
                    .size((14.0 * sy).max(10.0))
                    .font(font_bold)
                    .color(Color::WHITE)
                    .width(Length::Fixed(label_w)),
                container(mk_input(
                    "Re-enter password...",
                    &f.confirm_password,
                    true,
                    "won_create_confirm",
                    Message::CreateConfirmPasswordChanged
                ))
                .width(Length::Fill)
                .height(Length::Fixed(field_h)),
            ]
            .align_y(alignment::Vertical::Center),
            Space::new().height(10.0 * sy),
            row![
                text("Email:")
                    .size((14.0 * sy).max(10.0))
                    .font(font_bold)
                    .color(Color::WHITE)
                    .width(Length::Fixed(label_w)),
                container(mk_input(
                    "player@example.com",
                    &f.email,
                    false,
                    "won_create_email",
                    Message::CreateEmailChanged
                ))
                .width(Length::Fill)
                .height(Length::Fixed(field_h)),
            ]
            .align_y(alignment::Vertical::Center),
            Space::new().height(14.0 * sy),
            row![
                text(tou_status).size((13.0 * sy).max(10.0)).font(font_bold).color(tou_color),
                Space::new().width(Length::Fill),
                container(view_tou_btn).width(Length::Fixed(180.0 * sx)).height(Length::Fixed(32.0 * sy)),
            ]
            .align_y(alignment::Vertical::Center),
            Space::new().height(10.0 * sy),
            error_line,
            Space::new().height(Length::Fill),
            row![
                Space::new().width(Length::Fill),
                container(submit_btn).width(Length::Fixed(220.0 * sx)).height(Length::Fixed(44.0 * sy)),
                Space::new().width(24.0 * sx),
                container(cancel_btn).width(Length::Fixed(220.0 * sx)).height(Length::Fixed(44.0 * sy)),
                Space::new().width(Length::Fill),
            ],
        ]
        .padding([26.0 * sy, 32.0 * sx])
        .width(Length::Fill)
        .height(Length::Fill);

        layers.push(place_rect(body, dlg_rect));
    }

    fn push_tou_layers<R: UiRenderer + 'static>(
        &self,
        layers: &mut Vec<Element<'a, Message, R>>,
        size: Size,
        sx: f32,
        sy: f32,
    ) {
        let s = self.screen;
        let font_bold = theme::sans(iced_core::font::Weight::Bold);
        let font_norm = theme::sans(iced_core::font::Weight::Normal);

        let dlg_rect = theme::scale_rect(RECT_DIALOG_LARGE, size);
        layers.push(place_rect(SkinnedPanel::new(s.assets.gold_panel.clone(), 0.90, true, sx, sy), dlg_rect));

        let tou_box = container(
            scrollable(
                text(s.snapshot.tou_text.clone()).size((13.0 * sy).max(10.0)).font(font_norm).color(Color::WHITE),
            )
            .width(Length::Fill)
            .height(Length::Fill),
        )
        .padding([12.0 * sy, 14.0 * sx])
        .width(Length::Fill)
        .height(Length::Fill)
        .style(|_| container::Style {
            background: Some(INPUT_BG.into()),
            border: Border { color: theme::CONTROL_BORDER_COLOR, width: 1.0, radius: 0.0.into() },
            ..Default::default()
        });

        let btn_skin = scaled_button_skin(&s.assets.button, sy);
        let accept_btn: Element<'a, Message, R> =
            SkinnedButton::new(btn_skin.clone(), "won_tou_accept", "Accept").on_press(Message::AcceptTou).into();
        let decline_btn: Element<'a, Message, R> =
            SkinnedButton::new(btn_skin, "won_tou_decline", "Decline").on_press(Message::DeclineTou).into();

        let body = column![
            text("TERMS OF USE").size((22.0 * sy).max(12.0)).font(font_bold).color(TITLE_GOLD),
            Space::new().height(12.0 * sy),
            tou_box,
            Space::new().height(16.0 * sy),
            row![
                Space::new().width(Length::Fill),
                container(accept_btn).width(Length::Fixed(180.0 * sx)).height(Length::Fixed(42.0 * sy)),
                Space::new().width(24.0 * sx),
                container(decline_btn).width(Length::Fixed(180.0 * sx)).height(Length::Fixed(42.0 * sy)),
                Space::new().width(Length::Fill),
            ],
        ]
        .padding([24.0 * sy, 28.0 * sx])
        .width(Length::Fill)
        .height(Length::Fill);

        layers.push(place_rect(body, dlg_rect));
    }

    fn push_credits_layers<R: UiRenderer + 'static>(
        &self,
        layers: &mut Vec<Element<'a, Message, R>>,
        size: Size,
        sx: f32,
        sy: f32,
    ) {
        let s = self.screen;
        let font_bold = theme::sans(iced_core::font::Weight::Bold);
        let font_norm = theme::sans(iced_core::font::Weight::Normal);

        let dlg_rect = theme::scale_rect(RECT_DIALOG_LARGE, size);
        layers.push(place_rect(SkinnedPanel::new(s.assets.gold_panel.clone(), 0.90, true, sx, sy), dlg_rect));

        let credits_box = container(
            scrollable(
                text(s.snapshot.credits_text.clone()).size((14.0 * sy).max(10.0)).font(font_norm).color(Color::WHITE),
            )
            .width(Length::Fill)
            .height(Length::Fill),
        )
        .padding([14.0 * sy, 16.0 * sx])
        .width(Length::Fill)
        .height(Length::Fill)
        .style(|_| container::Style {
            background: Some(INPUT_BG.into()),
            border: Border { color: theme::CONTROL_BORDER_COLOR, width: 1.0, radius: 0.0.into() },
            ..Default::default()
        });

        let btn_skin = scaled_button_skin(&s.assets.button, sy);
        let close_btn: Element<'a, Message, R> =
            SkinnedButton::new(btn_skin, "won_credits_close", "Close").on_press(Message::CloseCredits).into();

        let body = column![
            text("MULTIPLAYER CREDITS").size((22.0 * sy).max(12.0)).font(font_bold).color(TITLE_GOLD),
            Space::new().height(12.0 * sy),
            credits_box,
            Space::new().height(16.0 * sy),
            row![
                Space::new().width(Length::Fill),
                container(close_btn).width(Length::Fixed(180.0 * sx)).height(Length::Fixed(42.0 * sy)),
                Space::new().width(Length::Fill),
            ],
        ]
        .padding([24.0 * sy, 28.0 * sx])
        .width(Length::Fill)
        .height(Length::Fill);

        layers.push(place_rect(body, dlg_rect));
    }
}

impl<'a> WonInternetLobbyView<'a> {
    fn push_lobby_layers<R: UiRenderer + 'static>(
        &self,
        layers: &mut Vec<Element<'a, Message, R>>,
        size: Size,
        sx: f32,
        sy: f32,
    ) {
        let s = self.screen;
        let font_bold = theme::sans(iced_core::font::Weight::Bold);
        let font_norm = theme::sans(iced_core::font::Weight::Normal);

        // 1. Room List Sidebar
        let rooms_rect = theme::scale_rect(RECT_ROOMS_SIDEBAR, size);
        layers.push(place_rect(SkinnedPanel::new(s.assets.panel.clone(), 0.78, false, sx, sy), rooms_rect));
        let rooms_content = self.view_room_list(sx, sy, font_bold, font_norm);
        layers.push(place_rect(
            container(rooms_content).padding([10.0 * sy, 10.0 * sx]).width(Length::Fill).height(Length::Fill),
            rooms_rect,
        ));

        // 2. Center Game List Table
        let games_rect = theme::scale_rect(RECT_GAMES_CENTER, size);
        layers.push(place_rect(SkinnedPanel::new(s.assets.panel.clone(), 0.78, true, sx, sy), games_rect));
        let games_content = self.view_game_list(sx, sy, font_bold, font_norm);
        layers.push(place_rect(
            container(games_content).padding([10.0 * sy, 12.0 * sx]).width(Length::Fill).height(Length::Fill),
            games_rect,
        ));

        // 3. Right Player List Sidebar
        let players_rect = theme::scale_rect(RECT_PLAYERS_SIDEBAR, size);
        layers.push(place_rect(SkinnedPanel::new(s.assets.panel.clone(), 0.78, false, sx, sy), players_rect));
        let players_content = self.view_player_list(sx, sy, font_bold, font_norm);
        layers.push(place_rect(
            container(players_content).padding([10.0 * sy, 10.0 * sx]).width(Length::Fill).height(Length::Fill),
            players_rect,
        ));

        // 4. Bottom Multi-channel Chat Panel
        let chat_rect = theme::scale_rect(RECT_LOBBY_CHAT, size);
        layers.push(place_rect(SkinnedPanel::new(s.assets.panel.clone(), 0.78, false, sx, sy), chat_rect));
        let chat_content = self.view_chat_panel(sx, sy, font_bold, font_norm);
        layers.push(place_rect(
            container(chat_content).padding([8.0 * sy, 12.0 * sx]).width(Length::Fill).height(Length::Fill),
            chat_rect,
        ));

        // 5. Bottom action bar (Logout / Back)
        let bar_rect = theme::scale_rect(RECT_BOTTOM_BAR, size);
        let btn_skin = scaled_button_skin(&s.assets.button, sy);
        let logout_btn: Element<'a, Message, R> =
            SkinnedButton::new(btn_skin.clone(), "won_lobby_logout", "Logout").on_press(Message::Logout).into();
        let back_btn: Element<'a, Message, R> = SkinnedButton::new(btn_skin, "won_lobby_back", "Back to Main Menu")
            .on_press(Message::BackToMainMenu)
            .into();
        let bottom_row = row![
            text(format!(
                "Signed in as: {}",
                if s.snapshot.username.is_empty() { "Guest" } else { &s.snapshot.username }
            ))
            .size((13.0 * sy).max(10.0))
            .font(font_bold)
            .color(SUBHEADER_COLOR),
            Space::new().width(Length::Fill),
            container(logout_btn).width(Length::Fixed(160.0 * sx)).height(Length::Fixed(bar_rect.height)),
            Space::new().width(14.0 * sx),
            container(back_btn).width(Length::Fixed(210.0 * sx)).height(Length::Fixed(bar_rect.height)),
        ]
        .align_y(alignment::Vertical::Center)
        .width(Length::Fill)
        .height(Length::Fill);
        layers.push(place_rect(bottom_row, bar_rect));

        // 6. Optional Lobby Modal overlay
        match &s.lobby_modal {
            LobbyModal::None => {}
            LobbyModal::CreateRoom => self.push_create_room_modal(layers, size, sx, sy),
            LobbyModal::AdminAction { target_name, .. } => {
                self.push_admin_action_modal(layers, size, sx, sy, target_name);
            }
            LobbyModal::BadUserList => self.push_bad_user_modal(layers, size, sx, sy),
        }
    }

    fn view_room_list<R: UiRenderer + 'static>(
        &self,
        sx: f32,
        sy: f32,
        font_bold: Font,
        font_norm: Font,
    ) -> Element<'a, Message, R> {
        let s = self.screen;
        let mut col = column![].spacing(3.0 * sy).width(Length::Fill);
        for (idx, room) in s.snapshot.rooms.iter().enumerate() {
            let selected = s.snapshot.selected_room == Some(idx);
            let label = if room.has_password { format!("[Lock] {}", room.name) } else { room.name.clone() };
            let r_row = row![
                text(label)
                    .size((12.0 * sy).max(9.0))
                    .font(if selected { font_bold } else { font_norm })
                    .color(Color::WHITE)
                    .width(Length::Fill),
                text(format!("{}", room.user_count)).size((11.0 * sy).max(9.0)).font(font_norm).color(SUBHEADER_COLOR),
            ]
            .padding([4.0 * sy, 6.0 * sx])
            .align_y(alignment::Vertical::Center);

            let btn: Element<'a, Message, R> = button(r_row)
                .on_press(Message::SelectRoom(idx))
                .width(Length::Fill)
                .padding(0)
                .style(row_button_style(selected, idx % 2 == 1))
                .into();
            let item: Element<'a, Message, R> = if let Some(&key) = ROOM_ROW_KEYS.get(idx) {
                ProbeWrap::new(key, room.name.clone(), btn).into()
            } else {
                btn
            };
            col = col.push(item);
        }

        let flat_skin = theme::flat_button_skin(0.65, (12.0 * sy).max(9.0));
        let create_btn: Element<'a, Message, R> =
            FlatButton::new(flat_skin, "won_room_create", "Create Room").on_press(Message::OpenCreateRoomModal).into();

        column![
            text("CHAT ROOMS").size((14.0 * sy).max(10.0)).font(font_bold).color(TITLE_GOLD),
            Space::new().height(6.0 * sy),
            scrollable(col).width(Length::Fill).height(Length::Fill),
            Space::new().height(6.0 * sy),
            container(create_btn).width(Length::Fill).height(Length::Fixed(28.0 * sy)),
        ]
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
    }

    fn view_game_list<R: UiRenderer + 'static>(
        &self,
        sx: f32,
        sy: f32,
        font_bold: Font,
        font_norm: Font,
    ) -> Element<'a, Message, R> {
        let s = self.screen;
        let visible = s.snapshot.filtered_games();

        let filter_btn = |f: GameFilter, key: &'static str, label: &'static str| -> Element<'a, Message, R> {
            let active = s.snapshot.game_filter == f;
            let mut skin = theme::flat_button_skin(if active { 0.85 } else { 0.45 }, (11.0 * sy).max(9.0));
            if active {
                skin.background = ROW_SELECTED_BG;
                skin.border_color = TITLE_GOLD;
                skin.text_color = TITLE_GOLD;
            }
            FlatButton::new(skin, key, label).on_press(Message::SetGameFilter(f)).into()
        };

        let title_bar = row![
            text("INTERNET GAMES").size((14.0 * sy).max(10.0)).font(font_bold).color(TITLE_GOLD),
            Space::new().width(Length::Fill),
            container(filter_btn(GameFilter::All, "won_filter_all", "All"))
                .width(Length::Fixed(56.0 * sx))
                .height(Length::Fixed(24.0 * sy)),
            Space::new().width(6.0 * sx),
            container(filter_btn(GameFilter::OpenOnly, "won_filter_open", "Open"))
                .width(Length::Fixed(64.0 * sx))
                .height(Length::Fixed(24.0 * sy)),
        ]
        .align_y(alignment::Vertical::Center);

        let header = container(
            row![
                text("Game Name")
                    .size((11.0 * sy).max(9.0))
                    .font(font_bold)
                    .color(TITLE_GOLD)
                    .width(Length::FillPortion(4)),
                text("Host").size((11.0 * sy).max(9.0)).font(font_bold).color(TITLE_GOLD).width(Length::FillPortion(2)),
                text("Plr").size((11.0 * sy).max(9.0)).font(font_bold).color(TITLE_GOLD).width(Length::FillPortion(1)),
                text("Skill")
                    .size((11.0 * sy).max(9.0))
                    .font(font_bold)
                    .color(TITLE_GOLD)
                    .width(Length::FillPortion(2)),
                text("Status")
                    .size((11.0 * sy).max(9.0))
                    .font(font_bold)
                    .color(TITLE_GOLD)
                    .width(Length::FillPortion(2)),
                text("Ping").size((11.0 * sy).max(9.0)).font(font_bold).color(TITLE_GOLD).width(Length::FillPortion(1)),
            ]
            .padding([4.0 * sy, 6.0 * sx]),
        )
        .style(|_| container::Style {
            background: Some(HEADER_BG.into()),
            border: Border { color: theme::CONTROL_BORDER_COLOR, width: 1.0, radius: 0.0.into() },
            ..Default::default()
        })
        .width(Length::Fill);

        let mut rows_col = column![].spacing(3.0 * sy).width(Length::Fill);
        if visible.is_empty() {
            rows_col = rows_col.push(
                container(
                    text("No games match the current filter.")
                        .size((13.0 * sy).max(10.0))
                        .font(font_norm)
                        .color(MUTED_TEXT),
                )
                .padding([20.0 * sy, 8.0 * sx])
                .width(Length::Fill)
                .align_x(alignment::Horizontal::Center),
            );
        } else {
            for (vis_idx, (orig_idx, game)) in visible.into_iter().enumerate() {
                let selected = s.snapshot.selected_game == Some(orig_idx);
                let name_lbl = if game.has_password { format!("[Lock] {}", game.name) } else { game.name.clone() };
                let r = row![
                    text(name_lbl)
                        .size((11.0 * sy).max(9.0))
                        .font(if selected { font_bold } else { font_norm })
                        .color(Color::WHITE)
                        .width(Length::FillPortion(4)),
                    text(game.host.clone())
                        .size((11.0 * sy).max(9.0))
                        .font(font_norm)
                        .color(SUBHEADER_COLOR)
                        .width(Length::FillPortion(2)),
                    text(format!("{}/{}", game.players, game.max_players))
                        .size((11.0 * sy).max(9.0))
                        .font(font_norm)
                        .color(Color::WHITE)
                        .width(Length::FillPortion(1)),
                    text(game.skill_label())
                        .size((11.0 * sy).max(9.0))
                        .font(font_norm)
                        .color(MUTED_TEXT)
                        .width(Length::FillPortion(2)),
                    text(game.status.label())
                        .size((11.0 * sy).max(9.0))
                        .font(font_bold)
                        .color(game.status.color())
                        .width(Length::FillPortion(2)),
                    text(format!("{}ms", game.ping_ms))
                        .size((11.0 * sy).max(9.0))
                        .font(font_norm)
                        .color(MUTED_TEXT)
                        .width(Length::FillPortion(1)),
                ]
                .align_y(alignment::Vertical::Center)
                .padding([4.0 * sy, 6.0 * sx]);

                let btn: Element<'a, Message, R> = button(r)
                    .on_press(Message::SelectGame(orig_idx))
                    .width(Length::Fill)
                    .padding(0)
                    .style(row_button_style(selected, vis_idx % 2 == 1))
                    .into();
                let item: Element<'a, Message, R> = if let Some(&key) = GAME_ROW_KEYS.get(vis_idx) {
                    ProbeWrap::new(key, game.name.clone(), btn).into()
                } else {
                    btn
                };
                rows_col = rows_col.push(item);
            }
        }

        let flat_skin = theme::flat_button_skin(0.65, (12.0 * sy).max(9.0));
        let can_join =
            s.snapshot.selected_game.and_then(|i| s.snapshot.games.get(i)).is_some_and(WonGameRow::is_joinable);
        let mut join_btn = FlatButton::new(flat_skin.clone(), "won_game_join", "Join");
        if can_join {
            join_btn = join_btn.on_press(Message::JoinSelectedGame);
        }
        let host_btn = FlatButton::new(flat_skin.clone(), "won_game_host", "Host Game").on_press(Message::HostGame);
        let refresh_btn = FlatButton::new(flat_skin, "won_game_refresh", "Refresh").on_press(Message::RefreshGames);

        column![
            title_bar,
            Space::new().height(6.0 * sy),
            header,
            Space::new().height(3.0 * sy),
            scrollable(rows_col).width(Length::Fill).height(Length::Fill),
            Space::new().height(6.0 * sy),
            row![
                container(join_btn).width(Length::Fill).height(Length::Fixed(28.0 * sy)),
                Space::new().width(8.0 * sx),
                container(host_btn).width(Length::Fill).height(Length::Fixed(28.0 * sy)),
                Space::new().width(8.0 * sx),
                container(refresh_btn).width(Length::Fill).height(Length::Fixed(28.0 * sy)),
            ],
        ]
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
    }

    fn view_player_list<R: UiRenderer + 'static>(
        &self,
        sx: f32,
        sy: f32,
        font_bold: Font,
        font_norm: Font,
    ) -> Element<'a, Message, R> {
        let s = self.screen;
        let mut col = column![].spacing(3.0 * sy).width(Length::Fill);
        for (idx, p) in s.snapshot.players.iter().enumerate() {
            let selected = s.snapshot.selected_player == Some(idx);
            let badges = p.badges();
            let name_color = if p.is_moderator {
                BADGE_MOD_COLOR
            } else if p.is_friend {
                BADGE_FRIEND_COLOR
            } else if p.is_ignored || p.is_muted {
                MUTED_TEXT
            } else {
                Color::WHITE
            };
            let label = if badges.is_empty() { p.name.clone() } else { format!("{} {badges}", p.name) };
            let p_row = row![text(label)
                .size((11.0 * sy).max(9.0))
                .font(if selected || p.is_local { font_bold } else { font_norm })
                .color(name_color)]
            .padding([4.0 * sy, 6.0 * sx]);

            let btn: Element<'a, Message, R> = button(p_row)
                .on_press(Message::SelectPlayer(idx))
                .width(Length::Fill)
                .padding(0)
                .style(row_button_style(selected, idx % 2 == 1))
                .into();
            let item: Element<'a, Message, R> = if let Some(&key) = PLAYER_ROW_KEYS.get(idx) {
                ProbeWrap::new(key, p.name.clone(), btn).into()
            } else {
                btn
            };
            col = col.push(item);
        }

        let flat_skin = theme::flat_button_skin(0.60, (11.0 * sy).max(9.0));
        let has_remote_target = s.selected_player().is_some_and(|p| !p.is_local);

        let mut whisper_btn = FlatButton::new(flat_skin.clone(), "won_player_whisper", "Whisper");
        let mut friend_btn = FlatButton::new(flat_skin.clone(), "won_player_friend", "Add Friend");
        let mut ignore_btn = FlatButton::new(flat_skin.clone(), "won_player_ignore", "Ignore");
        if has_remote_target {
            whisper_btn = whisper_btn.on_press(Message::PrepareWhisperSelected);
            friend_btn = friend_btn.on_press(Message::AddSelectedFriend);
            ignore_btn = ignore_btn.on_press(Message::ToggleIgnoreSelected);
        }

        let mut action_rows = column![
            row![
                container(whisper_btn).width(Length::Fill).height(Length::Fixed(24.0 * sy)),
                Space::new().width(4.0 * sx),
                container(friend_btn).width(Length::Fill).height(Length::Fixed(24.0 * sy)),
            ],
            Space::new().height(4.0 * sy),
            row![
                container(ignore_btn).width(Length::Fill).height(Length::Fixed(24.0 * sy)),
                Space::new().width(4.0 * sx),
                container(
                    FlatButton::new(flat_skin.clone(), "won_player_bad_users", "Bad Users")
                        .on_press(Message::OpenBadUserList)
                )
                .width(Length::Fill)
                .height(Length::Fixed(24.0 * sy)),
            ],
        ];

        if s.snapshot.is_moderator {
            let mut admin_btn = FlatButton::new(flat_skin, "won_player_admin", "Admin Action");
            if has_remote_target {
                admin_btn = admin_btn.on_press(Message::OpenAdminActionModal);
            }
            action_rows = action_rows
                .push(Space::new().height(4.0 * sy))
                .push(container(admin_btn).width(Length::Fill).height(Length::Fixed(24.0 * sy)));
        }

        column![
            text(format!("PLAYERS ({})", s.snapshot.players.len()))
                .size((14.0 * sy).max(10.0))
                .font(font_bold)
                .color(TITLE_GOLD),
            Space::new().height(6.0 * sy),
            scrollable(col).width(Length::Fill).height(Length::Fill),
            Space::new().height(6.0 * sy),
            action_rows,
        ]
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
    }

    fn view_chat_panel<R: UiRenderer + 'static>(
        &self,
        sx: f32,
        sy: f32,
        font_bold: Font,
        font_norm: Font,
    ) -> Element<'a, Message, R> {
        let s = self.screen;
        let chan_btn = |ch: Option<ChatChannel>, key: &'static str, label: &'static str| -> Element<'a, Message, R> {
            let active = s.snapshot.chat_filter == ch;
            let mut skin = theme::flat_button_skin(if active { 0.85 } else { 0.45 }, (11.0 * sy).max(9.0));
            if active {
                skin.background = ROW_SELECTED_BG;
                skin.border_color = TITLE_GOLD;
                skin.text_color = TITLE_GOLD;
            }
            FlatButton::new(skin, key, label).on_press(Message::SetChatFilter(ch)).into()
        };

        let header = row![
            text("LOBBY CHAT").size((13.0 * sy).max(10.0)).font(font_bold).color(SUBHEADER_COLOR),
            Space::new().width(10.0 * sx),
            container(chan_btn(None, "won_chat_all", "All"))
                .width(Length::Fixed(48.0 * sx))
                .height(Length::Fixed(22.0 * sy)),
            Space::new().width(4.0 * sx),
            container(chan_btn(Some(ChatChannel::Room), "won_chat_room", "Room"))
                .width(Length::Fixed(58.0 * sx))
                .height(Length::Fixed(22.0 * sy)),
            Space::new().width(4.0 * sx),
            container(chan_btn(Some(ChatChannel::Whisper), "won_chat_whisper", "Whispers"))
                .width(Length::Fixed(78.0 * sx))
                .height(Length::Fixed(22.0 * sy)),
            Space::new().width(4.0 * sx),
            container(chan_btn(Some(ChatChannel::System), "won_chat_system", "System"))
                .width(Length::Fixed(66.0 * sx))
                .height(Length::Fixed(22.0 * sy)),
        ]
        .align_y(alignment::Vertical::Center);

        let mut lines = column![].spacing(2.0 * sy).width(Length::Fill);
        for entry in s.snapshot.filtered_chat() {
            let body_text = match (&entry.channel, &entry.recipient) {
                (ChatChannel::Whisper, Some(to)) => format!("-> {to}: {}", entry.text),
                (ChatChannel::System | ChatChannel::Motd, _) => entry.text.clone(),
                _ => format!("{}: {}", entry.sender, entry.text),
            };
            let line = row![
                text(format!("[{}] ", entry.timestamp))
                    .size((11.0 * sy).max(9.0))
                    .font(font_norm)
                    .color(TIMESTAMP_COLOR),
                text(format!("[{}] ", entry.channel.tag()))
                    .size((11.0 * sy).max(9.0))
                    .font(font_bold)
                    .color(entry.channel.color()),
                text(body_text).size((12.0 * sy).max(9.0)).font(font_norm).color(entry.channel.color()),
            ]
            .align_y(alignment::Vertical::Center);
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

        let chat_edit = text_input("Type message or /w <user> <text>...", &s.chat_input)
            .on_input(Message::ChatInputChanged)
            .on_submit(Message::SendChat)
            .size((12.0 * sy).max(9.0))
            .font(font_norm)
            .padding([5.0 * sy, 8.0 * sx])
            .style(input_style);
        let chat_edit_probed: Element<'a, Message, R> =
            ProbeWrap::new("won_chat_input", s.chat_input.clone(), chat_edit).into();
        let send_btn: Element<'a, Message, R> =
            FlatButton::new(theme::flat_button_skin(0.65, (12.0 * sy).max(9.0)), "won_chat_send", "Send")
                .on_press(Message::SendChat)
                .into();

        column![
            header,
            Space::new().height(4.0 * sy),
            log_box,
            Space::new().height(5.0 * sy),
            row![
                container(chat_edit_probed).width(Length::Fill).height(Length::Fixed(28.0 * sy)),
                Space::new().width(8.0 * sx),
                container(send_btn).width(Length::Fixed(88.0 * sx)).height(Length::Fixed(28.0 * sy)),
            ]
            .align_y(alignment::Vertical::Center),
        ]
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
    }

    fn push_create_room_modal<R: UiRenderer + 'static>(
        &self,
        layers: &mut Vec<Element<'a, Message, R>>,
        size: Size,
        sx: f32,
        sy: f32,
    ) {
        let s = self.screen;
        let f = &s.create_room_form;
        let font_bold = theme::sans(iced_core::font::Weight::Bold);
        let font_norm = theme::sans(iced_core::font::Weight::Normal);

        layers.push(modal_backdrop());
        let modal_rect = theme::scale_rect(RECT_LOBBY_MODAL, size);
        layers.push(place_rect(SkinnedPanel::new(s.assets.gold_panel.clone(), 0.92, true, sx, sy), modal_rect));

        let name_in = text_input("Room name...", &f.name)
            .on_input(Message::CreateRoomNameChanged)
            .on_submit(Message::ConfirmCreateRoom)
            .size((14.0 * sy).max(10.0))
            .font(font_norm)
            .padding([6.0 * sy, 8.0 * sx])
            .style(input_style);
        let name_probed: Element<'a, Message, R> =
            ProbeWrap::new("won_create_room_name", f.name.clone(), name_in).into();

        let mut check_skin = s.assets.controls.checkbox.clone();
        check_skin.text_size = (13.0 * sy).max(10.0);
        check_skin.icon_size = (16.0 * sy).max(12.0);
        let pw_toggle: Element<'a, Message, R> =
            SkinnedToggle::new(check_skin, "won_create_room_pw_toggle", "Password Protected", f.password_protected)
                .on_press(Message::ToggleCreateRoomPassword)
                .into();

        let pw_in = text_input("Room password...", &f.password)
            .secure(true)
            .on_input(Message::CreateRoomPasswordChanged)
            .on_submit(Message::ConfirmCreateRoom)
            .size((14.0 * sy).max(10.0))
            .font(font_norm)
            .padding([6.0 * sy, 8.0 * sx])
            .style(input_style);
        let pw_probed: Element<'a, Message, R> =
            ProbeWrap::new("won_create_room_pw", "*".repeat(f.password.len()), pw_in).into();

        let error_line: Element<'a, Message, R> = match &f.error {
            Some(e) => text(e.clone()).size((12.0 * sy).max(9.0)).font(font_bold).color(ERROR_RED).into(),
            None => Space::new().height(16.0 * sy).into(),
        };

        let flat_skin = theme::flat_button_skin(0.72, (14.0 * sy).max(10.0));
        let confirm_btn: Element<'a, Message, R> =
            FlatButton::new(flat_skin.clone(), "won_create_room_confirm", "Create")
                .on_press(Message::ConfirmCreateRoom)
                .into();
        let cancel_btn: Element<'a, Message, R> =
            FlatButton::new(flat_skin, "won_create_room_cancel", "Cancel").on_press(Message::CancelLobbyModal).into();

        let body = column![
            text("CREATE CHAT ROOM").size((20.0 * sy).max(12.0)).font(font_bold).color(TITLE_GOLD),
            Space::new().height(16.0 * sy),
            text("Room Name:").size((13.0 * sy).max(10.0)).font(font_bold).color(Color::WHITE),
            Space::new().height(4.0 * sy),
            container(name_probed).width(Length::Fill).height(Length::Fixed(34.0 * sy)),
            Space::new().height(12.0 * sy),
            container(pw_toggle).height(Length::Fixed(24.0 * sy)),
            Space::new().height(8.0 * sy),
            container(pw_probed).width(Length::Fill).height(Length::Fixed(34.0 * sy)),
            Space::new().height(10.0 * sy),
            error_line,
            Space::new().height(Length::Fill),
            row![
                Space::new().width(Length::Fill),
                container(confirm_btn).width(Length::Fixed(140.0 * sx)).height(Length::Fixed(36.0 * sy)),
                Space::new().width(18.0 * sx),
                container(cancel_btn).width(Length::Fixed(140.0 * sx)).height(Length::Fixed(36.0 * sy)),
                Space::new().width(Length::Fill),
            ],
        ]
        .padding([24.0 * sy, 28.0 * sx])
        .width(Length::Fill)
        .height(Length::Fill);

        layers.push(place_rect(body, modal_rect));
    }

    fn push_admin_action_modal<R: UiRenderer + 'static>(
        &self,
        layers: &mut Vec<Element<'a, Message, R>>,
        size: Size,
        sx: f32,
        sy: f32,
        target_name: &str,
    ) {
        let s = self.screen;
        let f = &s.admin_form;
        let font_bold = theme::sans(iced_core::font::Weight::Bold);
        let font_norm = theme::sans(iced_core::font::Weight::Normal);

        layers.push(modal_backdrop());
        let modal_rect = theme::scale_rect(RECT_LOBBY_MODAL, size);
        layers.push(place_rect(SkinnedPanel::new(s.assets.gold_panel.clone(), 0.92, true, sx, sy), modal_rect));

        let mut kind_row = row![].spacing(6.0 * sx);
        for (i, kind) in AdminActionKind::ALL.into_iter().enumerate() {
            let active = f.kind == kind;
            let mut skin = theme::flat_button_skin(if active { 0.85 } else { 0.50 }, (12.0 * sy).max(9.0));
            if active {
                skin.background = ROW_SELECTED_BG;
                skin.border_color = TITLE_GOLD;
                skin.text_color = TITLE_GOLD;
            }
            let key = match i {
                0 => "won_admin_warn",
                1 => "won_admin_mute",
                2 => "won_admin_unmute",
                3 => "won_admin_kick",
                _ => "won_admin_ban",
            };
            kind_row = kind_row.push(
                container(FlatButton::new(skin, key, kind.label()).on_press(Message::SelectAdminActionKind(kind)))
                    .width(Length::Fill)
                    .height(Length::Fixed(28.0 * sy)),
            );
        }

        let dur_str = f.duration_mins.to_string();
        let dur_in = text_input("Minutes...", &dur_str)
            .on_input(Message::AdminDurationChanged)
            .size((13.0 * sy).max(10.0))
            .font(font_norm)
            .padding([5.0 * sy, 8.0 * sx])
            .style(input_style);
        let comment_in = text_input("Reason / comment...", &f.comment)
            .on_input(Message::AdminCommentChanged)
            .size((13.0 * sy).max(10.0))
            .font(font_norm)
            .padding([5.0 * sy, 8.0 * sx])
            .style(input_style);

        let flat_skin = theme::flat_button_skin(0.72, (14.0 * sy).max(10.0));
        let ok_btn: Element<'a, Message, R> = FlatButton::new(flat_skin.clone(), "won_admin_confirm", "Apply")
            .on_press(Message::ConfirmAdminAction)
            .into();
        let cancel_btn: Element<'a, Message, R> =
            FlatButton::new(flat_skin, "won_admin_cancel", "Cancel").on_press(Message::CancelLobbyModal).into();

        let body = column![
            text(format!("ADMIN ACTION: {target_name}")).size((20.0 * sy).max(12.0)).font(font_bold).color(TITLE_GOLD),
            Space::new().height(14.0 * sy),
            kind_row,
            Space::new().height(14.0 * sy),
            text("Duration (minutes):").size((13.0 * sy).max(10.0)).font(font_bold).color(Color::WHITE),
            Space::new().height(4.0 * sy),
            container(dur_in).width(Length::Fixed(140.0 * sx)).height(Length::Fixed(32.0 * sy)),
            Space::new().height(12.0 * sy),
            text("Reason:").size((13.0 * sy).max(10.0)).font(font_bold).color(Color::WHITE),
            Space::new().height(4.0 * sy),
            container(comment_in).width(Length::Fill).height(Length::Fixed(32.0 * sy)),
            Space::new().height(Length::Fill),
            row![
                Space::new().width(Length::Fill),
                container(ok_btn).width(Length::Fixed(140.0 * sx)).height(Length::Fixed(36.0 * sy)),
                Space::new().width(18.0 * sx),
                container(cancel_btn).width(Length::Fixed(140.0 * sx)).height(Length::Fixed(36.0 * sy)),
                Space::new().width(Length::Fill),
            ],
        ]
        .padding([24.0 * sy, 28.0 * sx])
        .width(Length::Fill)
        .height(Length::Fill);

        layers.push(place_rect(body, modal_rect));
    }

    fn push_bad_user_modal<R: UiRenderer + 'static>(
        &self,
        layers: &mut Vec<Element<'a, Message, R>>,
        size: Size,
        sx: f32,
        sy: f32,
    ) {
        let s = self.screen;
        let font_bold = theme::sans(iced_core::font::Weight::Bold);
        let font_norm = theme::sans(iced_core::font::Weight::Normal);

        layers.push(modal_backdrop());
        let modal_rect = theme::scale_rect(RECT_LOBBY_MODAL, size);
        layers.push(place_rect(SkinnedPanel::new(s.assets.gold_panel.clone(), 0.92, true, sx, sy), modal_rect));

        let flat_skin = theme::flat_button_skin(0.65, (12.0 * sy).max(9.0));
        let mut list = column![].spacing(4.0 * sy).width(Length::Fill);
        if s.snapshot.bad_users.is_empty() {
            list = list
                .push(text("No banned or muted users.").size((13.0 * sy).max(10.0)).font(font_norm).color(MUTED_TEXT));
        } else {
            for b in &s.snapshot.bad_users {
                let kind = match (b.is_banned, b.is_muted) {
                    (true, true) => "Banned & Muted",
                    (true, false) => "Banned",
                    (false, true) => "Muted",
                    (false, false) => "Flagged",
                };
                let remove_btn: Element<'a, Message, R> =
                    FlatButton::new(flat_skin.clone(), "won_bad_user_remove", "Remove")
                        .on_press(Message::RemoveBadUser(b.name.clone()))
                        .into();
                list = list.push(
                    row![
                        text(format!("{} ({kind}, {}m) - {}", b.name, b.remaining_mins, b.reason))
                            .size((12.0 * sy).max(9.0))
                            .font(font_norm)
                            .color(Color::WHITE)
                            .width(Length::Fill),
                        container(remove_btn).width(Length::Fixed(80.0 * sx)).height(Length::Fixed(24.0 * sy)),
                    ]
                    .align_y(alignment::Vertical::Center),
                );
            }
        }

        let close_btn: Element<'a, Message, R> =
            FlatButton::new(theme::flat_button_skin(0.72, (14.0 * sy).max(10.0)), "won_bad_users_close", "Close")
                .on_press(Message::CancelLobbyModal)
                .into();

        let body = column![
            text("BAD USER LIST").size((20.0 * sy).max(12.0)).font(font_bold).color(TITLE_GOLD),
            Space::new().height(12.0 * sy),
            container(scrollable(list).width(Length::Fill).height(Length::Fill))
                .padding([8.0 * sy, 10.0 * sx])
                .width(Length::Fill)
                .height(Length::Fill)
                .style(|_| container::Style {
                    background: Some(INPUT_BG.into()),
                    border: Border { color: theme::CONTROL_BORDER_COLOR, width: 1.0, radius: 0.0.into() },
                    ..Default::default()
                }),
            Space::new().height(14.0 * sy),
            row![
                Space::new().width(Length::Fill),
                container(close_btn).width(Length::Fixed(140.0 * sx)).height(Length::Fixed(36.0 * sy)),
                Space::new().width(Length::Fill),
            ],
        ]
        .padding([24.0 * sy, 28.0 * sx])
        .width(Length::Fill)
        .height(Length::Fill);

        layers.push(place_rect(body, modal_rect));
    }
}

fn modal_backdrop<'a, R: UiRenderer + 'static>() -> Element<'a, Message, R> {
    container(Space::new().width(Length::Fill).height(Length::Fill))
        .width(Length::Fill)
        .height(Length::Fill)
        .style(|_| container::Style { background: Some(MODAL_BACKDROP.into()), ..Default::default() })
        .into()
}

fn row_button_style(selected: bool, alt: bool) -> impl Fn(&iced_core::Theme, button::Status) -> button::Style {
    move |_, status| {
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
    }
}

fn scaled_button_skin(skin: &ButtonSkin, sy: f32) -> ButtonSkin {
    let mut s = skin.clone();
    s.text_size = (16.0 * sy).max(10.0);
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
#[path = "won_internet_tests.rs"]
mod tests;
