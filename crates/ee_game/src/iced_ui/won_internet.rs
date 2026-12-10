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

use ee_iced::{Element, ProbeWrap, UiRenderer};
use iced_core::{alignment, Border, Color, Font, Length, Size};
use iced_widget::{button, column, container, image, row, scrollable, text, text_input, Space, Stack};

use super::theme::{self, DESIGN};
use super::toolkit_text::FontCache;
use super::won::fonts::{LobbyFontId, LobbyFonts};
use super::won::skin::{
    self, place_design, place_in_tab_bg, EtchedSeparator, NineSlicePanel, SunkenFrame3D, WonButton, WonCheck,
    WonSkinAssets, WonSpriteButton,
};

/// Form ID associated with the WON Internet lobby & account screens.
pub const FORM_WON_INTERNET: u32 = 31;

/// Maximum number of room rows probed in the Room List sidebar.
pub const MAX_PROBED_ROOMS: usize = 12;
/// Maximum number of game rows probed in the Game List table.
pub const MAX_PROBED_GAMES: usize = 16;
/// Maximum number of player rows probed in the Player List sidebar.
pub const MAX_PROBED_PLAYERS: usize = 16;

/// The lobby's texts the screens show, from its resource files (`ee_won_lobby::lobbystrings`, the old GUI's ids:
/// `resource.name`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Texts {
    /// `LobbyGlobal.QuickPlay`, `.Lobby`, `.Game`, `.Lan`, `.DirectConnect`: the mode tabs
    pub quick_play: String,
    pub lobby: String,
    pub game: String,
    pub lan: String,
    pub direct_connect: String,
    /// `LobbyGlobal.Options`, `CreditsDialog.Credits`, `LobbyGlobal.Back`
    pub options: String,
    pub credits: String,
    pub back: String,
    /// `LoginStatusCtrl.Status`
    pub status: String,
    /// `RoomLabelCtrl.LabelDisconnected`, `RoutingLogic.ConnectTitle`, `LobbyContainer.InitComplete`: the
    /// connection's states (signed in shows the user's name)
    pub disconnected: String,
    pub connecting: String,
    pub connected: String,
    /// `LobbyGlobal.Login`, `.UsernamePrompt`, `.Password`
    pub login: String,
    pub username: String,
    pub password: String,
    /// `LoginCtrl.RememberPassword`, `.CreateNewUser`
    pub remember_password: String,
    pub create_new_user: String,
    /// `LoginStatusCtrl.OtherMultiplayer`
    pub other_multiplayer: String,
    /// `InitFailedCtrl.Title`, `.Retry`, `LobbyContainer.DNSLookupFailed`, `.InitFailed`
    pub init_failed_title: String,
    pub init_failed_desc: String,
    pub init_failed_status: String,
    pub retry: String,
    /// `GettingStartedCtrl.DescText`, `.LostPassword`, `.LostUsername`, `LobbyGlobal.Help`
    pub getting_started_desc: String,
    pub lost_password: String,
    pub lost_username: String,
    pub help: String,
    /// `MOTDCtrl.Title`, `LobbyGlobal.News`
    pub announcements: String,
    pub news: String,
    /// `CreateAccountCtrl.Title`, `.ReEnterPassword`, `.Email`, `.Birthdate`, `.Month`, `.Day`, `.Year`,
    /// `.Newsletter`, `.Create`
    pub create_title: String,
    pub reenter_password: String,
    pub email: String,
    pub birthdate: String,
    pub birth_month: String,
    pub birth_day: String,
    pub birth_year: String,
    pub newsletter: String,
    pub create: String,
    /// `CreateAccountCtrl.UsernameDesc`, `.PasswordDesc`, `.ConfirmPasswordDesc`, `.EmailDesc`: the fields' rules
    pub username_desc: String,
    pub password_desc: String,
    pub confirm_password_desc: String,
    pub email_desc: String,
    /// `TOUDialog.Title`, `.AgreeText`, `.CheckText`, `.Accept`, `.Reject`
    pub tou_title: String,
    pub tou_agree: String,
    pub tou_check: String,
    pub accept: String,
    pub reject: String,
    /// `CreditsDialog.Title`, `.Close`
    pub credits_title: String,
    pub close: String,
    /// `RootScreen.Logout`
    pub logout: String,
    /// `LobbyOptions.DefaultName`: the name of a user without one
    pub default_name: String,
    /// `RoomDialog.Title`, `MainInternetTab.ChangeRoom`, `LobbyGlobal.CreateRoom`, `CreateRoomDialog.Title`,
    /// `.RoomName`
    pub rooms_title: String,
    pub change_room: String,
    pub create_room: String,
    pub create_room_title: String,
    pub room_name: String,
    /// `LobbyGlobal.PasswordProtect`
    pub password_protect: String,
    /// `ServerListCtrl.ListSummary` ("Games: <s1> (<s2>)"), `.NoFilter`, `.OpenFilter`
    pub list_summary: String,
    pub no_filter: String,
    pub open_filter: String,
    /// `ServerListCtrl.IconName`, `.GameName`, `.StartingEpoch`, `.MapType`, `.Players`, `.SkillName`,
    /// `GameBrowserCtrl.StatusTitle`, `ServerListCtrl.Ping`
    pub icon_name: String,
    pub game_name: String,
    pub starting_epoch: String,
    pub map_type: String,
    pub players: String,
    pub skill: String,
    pub status_title: String,
    pub ping: String,
    /// `LobbyGlobal.Novice`, `.Intermediate`, `.Advanced`, `.Expert`: skill levels 1 to 4 (0 is any: no text)
    pub skill_levels: [String; 4],
    /// `CreateGameDialog.Open`, `LobbyGameStatus.GameInProgress`, `.GameFull`
    pub status_open: String,
    pub status_in_progress: String,
    pub status_full: String,
    /// `ServerListCtrl.JoinGame`, `.HostGame`, `LobbyGlobal.Refresh`, `ServerListCtrl.RefreshList`
    pub join_game: String,
    pub host_game: String,
    pub refresh: String,
    pub refresh_list: String,
    /// `UserListTabCtrl.Users`, `.Friends`
    pub users: String,
    pub friends: String,
    /// `UserListCtrl.Whisper`, `.Ignore`, `.Unignore`, `ClientOptionsCtrl.AddToFriends`
    pub whisper: String,
    pub ignore: String,
    pub unignore: String,
    pub add_friend: String,
    /// `ChatCommandLogic.Moderator`: a moderator's mark
    pub moderator: String,
    /// `ChatCommandLogic.Whisper`: the whisper commands ("w, whisper, t, tell")
    pub whisper_commands: String,
    /// `GameStagingCtrl.LobbyChat`, `ChatCtrl.Send`
    pub lobby_chat: String,
    pub send: String,
    /// `ChatCtrl.NormalChat`, `.YouWhisper`, `.SomeoneWhispersToYou`: chat lines (`<l1>` the sender, `<l2>` the
    /// receiver, `<s1>` the text; colour and font marks are dropped)
    pub normal_chat: String,
    pub you_whisper: String,
    pub whispers_to_you: String,
    /// `AdminActionDialog.Warn`, `.Mute`, `.UnMute`, `.Kick`, `.Ban`
    pub warn: String,
    pub mute: String,
    pub unmute: String,
    pub kick: String,
    pub ban: String,
    /// `AdminActionDialog.Duration`, `.Minutes`, `.Explanation`
    pub duration: String,
    pub minutes: String,
    pub explanation: String,
    /// `LobbyGlobal.OK`, `.Cancel`, `.Remove`
    pub ok: String,
    pub cancel: String,
    pub remove: String,
    /// `BadUserDialog.Title`, `.XMinutes` ("<s1> minutes")
    pub bad_users_title: String,
    pub x_minutes: String,
    /// `RoutingLogic.RequireName`, `LobbyGameStatus.InvalidPassword`, `WONStatus.InvalidUserName`
    pub require_name: String,
    pub invalid_password: String,
    pub invalid_user_name: String,
}

impl Texts {
    /// The texts from a lookup by resource and name (`None`: no such text; it shows its id).
    pub fn read(lookup: impl Fn(&str, &str) -> Option<String>) -> Texts {
        let get = |r: &str, n: &str| lookup(r, n).unwrap_or_else(|| format!("{r}.{n}"));
        Texts {
            quick_play: get("LobbyGlobal", "QuickPlay"),
            lobby: get("LobbyGlobal", "Lobby"),
            game: get("LobbyGlobal", "Game"),
            lan: get("LobbyGlobal", "Lan"),
            direct_connect: get("LobbyGlobal", "DirectConnect"),
            options: get("LobbyGlobal", "Options"),
            credits: get("CreditsDialog", "Credits"),
            back: get("LobbyGlobal", "Back"),
            status: get("LoginStatusCtrl", "Status"),
            disconnected: get("RoomLabelCtrl", "LabelDisconnected"),
            connecting: get("RoutingLogic", "ConnectTitle"),
            connected: get("LobbyContainer", "InitComplete"),
            login: get("LobbyGlobal", "Login"),
            username: get("LobbyGlobal", "UsernamePrompt"),
            password: get("LobbyGlobal", "Password"),
            remember_password: get("LoginCtrl", "RememberPassword"),
            create_new_user: get("LoginCtrl", "CreateNewUser"),
            other_multiplayer: get("LoginStatusCtrl", "OtherMultiplayer"),
            init_failed_title: get("InitFailedCtrl", "Title"),
            init_failed_desc: get("LobbyContainer", "DNSLookupFailed"),
            init_failed_status: get("LobbyContainer", "InitFailed"),
            retry: get("InitFailedCtrl", "Retry"),
            getting_started_desc: get("GettingStartedCtrl", "DescText"),
            lost_password: get("GettingStartedCtrl", "LostPassword"),
            lost_username: get("GettingStartedCtrl", "LostUsername"),
            help: get("LobbyGlobal", "Help"),
            announcements: get("MOTDCtrl", "Title"),
            news: get("LobbyGlobal", "News"),
            create_title: get("CreateAccountCtrl", "Title"),
            reenter_password: get("CreateAccountCtrl", "ReEnterPassword"),
            email: get("CreateAccountCtrl", "Email"),
            birthdate: get("CreateAccountCtrl", "Birthdate"),
            birth_month: get("CreateAccountCtrl", "Month"),
            birth_day: get("CreateAccountCtrl", "Day"),
            birth_year: get("CreateAccountCtrl", "Year"),
            newsletter: get("CreateAccountCtrl", "Newsletter"),
            create: get("CreateAccountCtrl", "Create"),
            username_desc: get("CreateAccountCtrl", "UsernameDesc"),
            password_desc: get("CreateAccountCtrl", "PasswordDesc"),
            confirm_password_desc: get("CreateAccountCtrl", "ConfirmPasswordDesc"),
            email_desc: get("CreateAccountCtrl", "EmailDesc"),
            tou_title: get("TOUDialog", "Title"),
            tou_agree: get("TOUDialog", "AgreeText"),
            tou_check: get("TOUDialog", "CheckText"),
            accept: get("TOUDialog", "Accept"),
            reject: get("TOUDialog", "Reject"),
            credits_title: get("CreditsDialog", "Title"),
            close: get("CreditsDialog", "Close"),
            logout: get("RootScreen", "Logout"),
            default_name: get("LobbyOptions", "DefaultName"),
            rooms_title: get("RoomDialog", "Title"),
            change_room: get("MainInternetTab", "ChangeRoom"),
            create_room: get("LobbyGlobal", "CreateRoom"),
            create_room_title: get("CreateRoomDialog", "Title"),
            room_name: get("CreateRoomDialog", "RoomName"),
            password_protect: get("LobbyGlobal", "PasswordProtect"),
            list_summary: get("ServerListCtrl", "ListSummary"),
            no_filter: get("ServerListCtrl", "NoFilter"),
            open_filter: get("ServerListCtrl", "OpenFilter"),
            icon_name: get("ServerListCtrl", "IconName"),
            game_name: get("ServerListCtrl", "GameName"),
            starting_epoch: get("GameOptionsCtrl", "StartingEpoch"),
            map_type: get("GameOptionsCtrl", "MapType"),
            players: get("ServerListCtrl", "Players"),
            skill: get("ServerListCtrl", "SkillName"),
            status_title: get("GameBrowserCtrl", "StatusTitle"),
            ping: get("ServerListCtrl", "Ping"),
            skill_levels: [
                get("LobbyGlobal", "Novice"),
                get("LobbyGlobal", "Intermediate"),
                get("LobbyGlobal", "Advanced"),
                get("LobbyGlobal", "Expert"),
            ],
            status_open: get("CreateGameDialog", "Open"),
            status_in_progress: get("LobbyGameStatus", "GameInProgress"),
            status_full: get("LobbyGameStatus", "GameFull"),
            join_game: get("ServerListCtrl", "JoinGame"),
            host_game: get("ServerListCtrl", "HostGame"),
            refresh: get("LobbyGlobal", "Refresh"),
            refresh_list: get("ServerListCtrl", "RefreshList"),
            users: get("UserListTabCtrl", "Users"),
            friends: get("UserListTabCtrl", "Friends"),
            whisper: get("UserListCtrl", "Whisper"),
            ignore: get("UserListCtrl", "Ignore"),
            unignore: get("UserListCtrl", "Unignore"),
            add_friend: get("ClientOptionsCtrl", "AddToFriends"),
            moderator: get("ChatCommandLogic", "Moderator"),
            whisper_commands: get("ChatCommandLogic", "Whisper"),
            lobby_chat: get("GameStagingCtrl", "LobbyChat"),
            send: get("ChatCtrl", "Send"),
            normal_chat: get("ChatCtrl", "NormalChat"),
            you_whisper: get("ChatCtrl", "YouWhisper"),
            whispers_to_you: get("ChatCtrl", "SomeoneWhispersToYou"),
            warn: get("AdminActionDialog", "Warn"),
            mute: get("AdminActionDialog", "Mute"),
            unmute: get("AdminActionDialog", "UnMute"),
            kick: get("AdminActionDialog", "Kick"),
            ban: get("AdminActionDialog", "Ban"),
            duration: get("AdminActionDialog", "Duration"),
            minutes: get("AdminActionDialog", "Minutes"),
            explanation: get("AdminActionDialog", "Explanation"),
            ok: get("LobbyGlobal", "OK"),
            cancel: get("LobbyGlobal", "Cancel"),
            remove: get("LobbyGlobal", "Remove"),
            bad_users_title: get("BadUserDialog", "Title"),
            x_minutes: get("BadUserDialog", "XMinutes"),
            require_name: get("RoutingLogic", "RequireName"),
            invalid_password: get("LobbyGameStatus", "InvalidPassword"),
            invalid_user_name: get("WONStatus", "InvalidUserName"),
        }
    }

    /// A mode tab's name.
    pub fn tab(&self, tab: RootTab) -> &str {
        match tab {
            RootTab::Internet => &self.lobby,
            RootTab::Lan => &self.lan,
            RootTab::DirectConnect => &self.direct_connect,
        }
    }

    /// The connection's state (signed in: the user's name, `username`).
    pub fn connection(&self, status: ConnectionStatus, username: &str) -> String {
        match status {
            ConnectionStatus::Disconnected => self.disconnected.clone(),
            ConnectionStatus::Connecting => self.connecting.clone(),
            ConnectionStatus::Connected => self.connected.clone(),
            ConnectionStatus::Authenticated => format!("{} {}", self.username, self.user_name(username)),
        }
    }

    /// `name`, or the name of a user without one.
    pub fn user_name<'a>(&'a self, name: &'a str) -> &'a str {
        if name.is_empty() {
            &self.default_name
        } else {
            name
        }
    }

    /// A game's state.
    pub fn game_status(&self, status: GameStatus) -> &str {
        match status {
            GameStatus::Open => &self.status_open,
            GameStatus::InProgress => &self.status_in_progress,
            GameStatus::Full => &self.status_full,
        }
    }

    /// Skill level `level` (`ee_won_lobby::dialogs::skill_level`, 0 to 4; 0, any level, has no text).
    pub fn skill_level(&self, level: u8) -> &str {
        match level {
            1..=4 => &self.skill_levels[level as usize - 1],
            _ => "",
        }
    }

    /// A moderator's action.
    pub fn admin_kind(&self, kind: AdminActionKind) -> &str {
        match kind {
            AdminActionKind::Warn => &self.warn,
            AdminActionKind::Mute => &self.mute,
            AdminActionKind::Unmute => &self.unmute,
            AdminActionKind::Kick => &self.kick,
            AdminActionKind::Ban => &self.ban,
        }
    }

    /// A chat filter's name (`None`: every line).
    pub fn channel(&self, channel: Option<ChatChannel>) -> &str {
        match channel {
            None => &self.lobby_chat,
            Some(ChatChannel::Room) => &self.lobby,
            Some(ChatChannel::Whisper) => &self.whisper,
            Some(ChatChannel::System | ChatChannel::Motd) => &self.status_title,
        }
    }

    /// A form's error.
    pub fn error(&self, error: FormError) -> &str {
        match error {
            FormError::NameRequired => &self.require_name,
            FormError::PasswordRequired => &self.invalid_password,
            FormError::UsernameLength => &self.username_desc,
            FormError::UsernameCharacters => &self.invalid_user_name,
            FormError::PasswordLength => &self.password_desc,
            FormError::PasswordMismatch => &self.confirm_password_desc,
            FormError::Email => &self.email_desc,
            FormError::TermsNotAccepted => &self.tou_agree,
        }
    }

    /// A chat line: its template filled (`<l1>` the sender, `<l2>` the receiver, `<s1>` the text), the template's
    /// colour, font and link marks dropped.
    pub fn chat_line(&self, entry: &WonChatEntry) -> String {
        let template = match (entry.channel, &entry.recipient) {
            (ChatChannel::System | ChatChannel::Motd, _) => return entry.text.clone(),
            (ChatChannel::Whisper, Some(_)) => &self.you_whisper,
            (ChatChannel::Whisper, None) => &self.whispers_to_you,
            (ChatChannel::Room, _) => &self.normal_chat,
        };
        fill_marks(template, &entry.sender, entry.recipient.as_deref().unwrap_or(""), &entry.text)
    }
}

/// A lobby chat template filled: `<l1>`/`<l2>` (names), `<s1>` (the text); `<cN>` and `<fN>` (colours, fonts) and
/// the `<<` escape (a literal `<`) handled.
fn fill_marks(template: &str, l1: &str, l2: &str, s1: &str) -> String {
    let mut out = String::new();
    let mut rest = template;
    while let Some(start) = rest.find('<') {
        out.push_str(&rest[..start]);
        let after = &rest[start + 1..];
        if let Some(stripped) = after.strip_prefix('<') {
            out.push('<');
            rest = stripped;
            continue;
        }
        let Some(end) = after.find('>') else {
            out.push_str(&rest[start..]);
            return out;
        };
        match &after[..end] {
            "l1" => out.push_str(l1),
            "l2" => out.push_str(l2),
            "s1" => out.push_str(s1),
            _ => {}
        }
        rest = &after[end + 1..];
    }
    out.push_str(rest);
    out
}

/// Why a form cannot be sent (its text: [`Texts::error`]).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FormError {
    /// a room without a name
    NameRequired,
    /// a password-protected room without a password
    PasswordRequired,
    UsernameLength,
    UsernameCharacters,
    PasswordLength,
    PasswordMismatch,
    Email,
    TermsNotAccepted,
}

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
const ROW_SELECTED_BG: Color = skin::HILIGHT_BG;
const ROW_HOVER_BG: Color = Color::from_rgba(0.19, 0.42, 0.77, 0.45);
const ROW_ALT_BG: Color = Color::from_rgba(0.05, 0.07, 0.10, 0.45);
const INPUT_BG: Color = Color::BLACK;
const MODAL_BACKDROP: Color = Color::from_rgba(0.0, 0.0, 0.0, 0.65);
const LOGIN_PANEL_BG: Color = Color::from_rgba(13.0 / 255.0, 13.0 / 255.0, 13.0 / 255.0, 0.5);
const LOGIN_TITLE_COLOR: Color = Color::from_rgb8(0xFF, 0xFF, 0x55);
const MOTD_LINE_COLOR: Color = Color::from_rgb8(0xB0, 0xB0, 0xB0);

/// Top-level multiplayer mode tabs in [`WonRootScreen`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum RootTab {
    #[default]
    Internet,
    Lan,
    DirectConnect,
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
    /// The player's marks in `texts`' words (moderator, friend, muted, ignored), each in brackets.
    pub fn badges(&self, texts: &Texts) -> String {
        [
            (self.is_moderator, &texts.moderator),
            (self.is_friend, &texts.friends),
            (self.is_muted, &texts.mute),
            (self.is_ignored, &texts.ignore),
        ]
        .into_iter()
        .filter(|(on, _)| *on)
        .map(|(_, mark)| format!("[{mark}]"))
        .collect::<Vec<_>>()
        .join(" ")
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
    pub error: Option<FormError>,
}

/// Form state for WON Account Creation (`CreateAccountCtrl.cfg`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CreateAccountForm {
    pub username: String,
    pub password: String,
    pub confirm_password: String,
    pub email: String,
    pub birth_month: String,
    pub birth_day: String,
    pub birth_year: String,
    pub newsletter: bool,
    pub tou_accepted: bool,
    pub error: Option<FormError>,
}

/// Form state for Create Room modal.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CreateRoomForm {
    pub name: String,
    pub password_protected: bool,
    pub password: String,
    pub error: Option<FormError>,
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

/// Result of parsing a chat input line (a whisper: `/<whisper command> <user> <msg>`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ParsedChat {
    Room(String),
    Whisper { target: String, text: String },
}

/// Matches `ee_won_lobby::dialogs::create_enabled` (`CreateRoomDialog::CheckInput`):
/// requires a non-empty room name, and a non-empty password when password protection is enabled.
pub fn check_name_and_password(name: &str, password_required: bool, password: &str) -> Result<(), FormError> {
    if name.trim().is_empty() {
        return Err(FormError::NameRequired);
    }
    if password_required && password.trim().is_empty() {
        return Err(FormError::PasswordRequired);
    }
    Ok(())
}

/// The shortest user name and password (`CreateAccountCtrl.UsernameDesc`, `.PasswordDesc`).
const MIN_USERNAME: usize = 2;
const MIN_PASSWORD: usize = 4;

/// Validates WON Login credentials.
pub fn validate_login(username: &str, password: &str) -> Result<(), FormError> {
    let user = username.trim();
    if user.chars().count() < MIN_USERNAME {
        return Err(FormError::UsernameLength);
    }
    if user.chars().any(char::is_whitespace) {
        return Err(FormError::UsernameCharacters);
    }
    if password.chars().count() < MIN_PASSWORD {
        return Err(FormError::PasswordLength);
    }
    Ok(())
}

/// Validates WON Create Account form fields, including TOU acceptance gating.
pub fn validate_create_account(form: &CreateAccountForm) -> Result<(), FormError> {
    let user = form.username.trim();
    if user.chars().count() < MIN_USERNAME || user.len() > 24 {
        return Err(FormError::UsernameLength);
    }
    if !user.chars().all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-') {
        return Err(FormError::UsernameCharacters);
    }
    if form.password.chars().count() < MIN_PASSWORD || form.password.len() > 32 {
        return Err(FormError::PasswordLength);
    }
    if form.password != form.confirm_password {
        return Err(FormError::PasswordMismatch);
    }
    let email = form.email.trim();
    let valid_email = match email.split_once('@') {
        Some((local, domain)) => {
            !local.is_empty() && domain.contains('.') && !domain.starts_with('.') && !domain.ends_with('.')
        }
        None => false,
    };
    if !valid_email {
        return Err(FormError::Email);
    }
    if !form.tou_accepted {
        return Err(FormError::TermsNotAccepted);
    }
    Ok(())
}

/// The whisper commands of a `ChatCommandLogic.Whisper` text ("w, whisper, t, tell"): the names, without the `/`.
pub fn whisper_commands(list: &str) -> impl Iterator<Item = &str> {
    list.split(',').map(str::trim).filter(|c| !c.is_empty())
}

/// Parses a chat input line into either a room message or a direct message: `/<command> <user> <msg>` with one of
/// the whisper commands `whisper` (a `ChatCommandLogic.Whisper` text: [`whisper_commands`]).
pub fn parse_chat_input(raw: &str, whisper: &str) -> Option<ParsedChat> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let command = trimmed.strip_prefix('/').and_then(|rest| rest.split_once(char::is_whitespace));
    if let Some((_, rest)) = command.filter(|(name, _)| whisper_commands(whisper).any(|c| c.eq_ignore_ascii_case(name)))
    {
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
    /// The lobby's texts (UI thread).
    fn texts(&mut self) -> Texts;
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
    /// Optional authoritative sub-view from the live lobby (None in standalone tests).
    fn active_sub_view(&mut self) -> Option<WonSubView> {
        None
    }
}

/// Immutable snapshot of WON Internet lobby & account state read on the UI thread.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WonInternetSnapshot {
    pub texts: Texts,
    pub active_tab: RootTab,
    pub sub_view: WonSubView,
    pub host_sub_view: Option<WonSubView>,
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
            texts: Texts::default(),
            active_tab: RootTab::Internet,
            sub_view: WonSubView::Login,
            host_sub_view: None,
            connection_status: ConnectionStatus::Disconnected,
            motd: String::new(),
            server_news: String::new(),
            username: String::new(),
            is_logged_in: false,
            is_moderator: false,
            tou_text: String::new(),
            credits_text: String::new(),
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
        let host_sub_view = host.active_sub_view();
        WonInternetSnapshot {
            texts: host.texts(),
            active_tab: RootTab::Internet,
            sub_view: host_sub_view.unwrap_or(if is_logged_in { WonSubView::InternetLobby } else { WonSubView::Login }),
            host_sub_view,
            connection_status: host.connection_status(),
            motd: host.motd(),
            server_news: host.server_news(),
            username: host.username(),
            is_logged_in,
            is_moderator: host.is_moderator(),
            tou_text: host.tou_text(),
            credits_text: host.credits_text(),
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
    RetryInit,
    // Create Account & TOU
    CreateUsernameChanged(String),
    CreatePasswordChanged(String),
    CreateConfirmPasswordChanged(String),
    CreateEmailChanged(String),
    CreateBirthMonthChanged(String),
    CreateBirthDayChanged(String),
    CreateBirthYearChanged(String),
    ToggleNewsletter,
    ToggleTouAgreeCheck,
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
    OpenCreateAccount,
    OpenTou,
    OpenCredits,
    BackToMainMenu,
    RetryInit,
    Login { username: String, password: String, remember_password: bool },
    CreateAccount { username: String, password: String, email: String },
    AcceptTou,
    DeclineTou,
    CloseCredits,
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
    pub(super) won: WonSkinAssets,
    /// The lobby's fonts (the installed translation's `_LobbyResource.cfg` fonts, `won::fonts`).
    fonts: LobbyFonts,
}

impl Assets {
    #[cfg(test)]
    pub(crate) fn synthetic() -> Assets {
        Assets { won: WonSkinAssets::synthetic(), fonts: LobbyFonts::for_language("en") }
    }

    pub fn load() -> Result<Assets, String> {
        Ok(Assets { won: WonSkinAssets::load()?, fonts: LobbyFonts::installed() })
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
    /// the toolkit fonts the lobby's texts are laid out and drawn with (`won::fonts::lobby_text`)
    fonts: FontCache,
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
    /// The scale the frame is drawn at (the mono text is drawn where it is 1, see `won::fonts::lobby_text`).
    pub fn set_render_scale(&mut self, scale: f32) {
        self.fonts.set_render_scale(scale);
    }

    /// A lobby text in `font` (its glyphs placed from the element's top-left, `won::fonts::lobby_text`), or iced's
    /// text without the faces.
    fn lobby_text<'a, R: UiRenderer + 'static>(
        &self,
        content: &str,
        font: LobbyFontId,
        sy: f32,
        color: Color,
    ) -> Element<'a, Message, R> {
        let lobby = self.assets.fonts.get(font);
        match super::won::fonts::lobby_text(&self.fonts, lobby, sy, content, color) {
            Some(t) => t.into(),
            None => self.iced_text(content, lobby, sy, color),
        }
    }

    /// A lobby label in `font`, the element its text's size (`won::fonts::lobby_sized_label`: a container places it
    /// as the lobby's `Label` places its text), or iced's text without the faces.
    fn label<'a, R: UiRenderer + 'static>(
        &self,
        content: &str,
        font: LobbyFontId,
        sy: f32,
        color: Color,
    ) -> Element<'a, Message, R> {
        let lobby = self.assets.fonts.get(font);
        match super::won::fonts::lobby_sized_label(&self.fonts, lobby, sy, content, color) {
            Some(t) => t.into(),
            None => self.iced_text(content, lobby, sy, color),
        }
    }

    /// A wrapping lobby label (`Label` with `Wrap: true`) `width` pixels wide in `font`
    /// (`won::fonts::lobby_paragraph`), each line centred when `centred`; or iced's text without the faces.
    #[allow(clippy::too_many_arguments)]
    fn paragraph<'a, R: UiRenderer + 'static>(
        &self,
        content: &str,
        font: LobbyFontId,
        sy: f32,
        color: Color,
        width: f32,
        centred: bool,
    ) -> Element<'a, Message, R> {
        let lobby = self.assets.fonts.get(font);
        match super::won::fonts::lobby_paragraph(&self.fonts, lobby, sy, content, color, width, centred) {
            Some(t) => t.into(),
            None => {
                let align = if centred { alignment::Horizontal::Center } else { alignment::Horizontal::Left };
                text(content.to_owned())
                    .size(lobby.px(sy) as f32)
                    .font(Self::iced_font(lobby))
                    .color(color)
                    .width(width)
                    .align_x(align)
                    .into()
            }
        }
    }

    /// iced's font for a lobby font (no built-in faces: the tests' fallback).
    fn iced_font(lobby: super::won::fonts::LobbyFont) -> iced_core::Font {
        theme::sans(if lobby.bold { iced_core::font::Weight::Bold } else { iced_core::font::Weight::Normal })
    }

    fn iced_text<'a, R: UiRenderer + 'static>(
        &self,
        content: &str,
        lobby: super::won::fonts::LobbyFont,
        sy: f32,
        color: Color,
    ) -> Element<'a, Message, R> {
        text(content.to_owned()).size(lobby.px(sy) as f32).font(Self::iced_font(lobby)).color(color).into()
    }

    /// The lobby's option button (`OptionButton`) labelled `label` in its MediumFont (`won::fonts::lobby_label`).
    fn option_button(&self, label: impl Into<String>, sx: f32, sy: f32) -> WonButton<Message> {
        let medium = self.assets.fonts.get(LobbyFontId::Medium);
        WonButton::new(self.assets.won.option_button.clone(), label, medium.px(sy) as f32, sx, sy).lobby_font(
            &self.fonts,
            medium,
            sy,
            f32::INFINITY,
        )
    }

    /// The lobby's pictures to upload before the first frame ([`WonSkinAssets::preload_images`]).
    pub fn preload_images(&self) -> Vec<iced_core::image::Handle> {
        self.assets.won.preload_images()
    }

    pub fn new(assets: Assets, snapshot: WonInternetSnapshot) -> Self {
        let login_form = LoginForm { username: snapshot.username.clone(), ..LoginForm::default() };
        WonRootScreen {
            fonts: FontCache::default(),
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
        if let Some(sv) = snapshot.host_sub_view {
            snapshot.sub_view = sv;
        } else {
            snapshot.sub_view = self.snapshot.sub_view;
        }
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
                vec![WonInternetAction::OpenCredits]
            }
            Message::CloseCredits => {
                self.snapshot.sub_view = self.credits_return_view;
                vec![WonInternetAction::CloseCredits]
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
                    self.login_form.error = Some(err);
                    Vec::new()
                }
            },
            Message::OpenCreateAccount => {
                self.create_account_form.error = None;
                self.snapshot.sub_view = WonSubView::CreateAccount;
                vec![WonInternetAction::OpenCreateAccount]
            }
            Message::RetryInit => {
                self.snapshot.connection_status = ConnectionStatus::Connecting;
                vec![WonInternetAction::RetryInit]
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
            Message::CreateBirthMonthChanged(v) => {
                self.create_account_form.birth_month = v.chars().filter(char::is_ascii_digit).take(2).collect();
                Vec::new()
            }
            Message::CreateBirthDayChanged(v) => {
                self.create_account_form.birth_day = v.chars().filter(char::is_ascii_digit).take(2).collect();
                Vec::new()
            }
            Message::CreateBirthYearChanged(v) => {
                self.create_account_form.birth_year = v.chars().filter(char::is_ascii_digit).take(4).collect();
                Vec::new()
            }
            Message::ToggleNewsletter => {
                self.create_account_form.newsletter = !self.create_account_form.newsletter;
                Vec::new()
            }
            Message::ToggleTouAgreeCheck => {
                self.create_account_form.tou_accepted = !self.create_account_form.tou_accepted;
                self.create_account_form.error = None;
                Vec::new()
            }
            Message::OpenTou => {
                if self.snapshot.sub_view != WonSubView::TermsOfUse {
                    self.tou_return_view = self.snapshot.sub_view;
                    self.snapshot.sub_view = WonSubView::TermsOfUse;
                }
                vec![WonInternetAction::OpenTou]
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
                    self.create_account_form.error = Some(err);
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
                        self.create_room_form.error = Some(err);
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
                        let command =
                            whisper_commands(&self.snapshot.texts.whisper_commands).next().unwrap_or_default();
                        self.chat_input = format!("/{command} {} ", p.name);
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
                let Some(parsed) = parse_chat_input(&self.chat_input, &self.snapshot.texts.whisper_commands) else {
                    return Vec::new();
                };
                self.chat_input.clear();
                let sender = self.snapshot.texts.user_name(&self.snapshot.username).to_owned();
                match parsed {
                    ParsedChat::Room(text) => {
                        self.snapshot.chat.push(WonChatEntry {
                            timestamp: String::new(),
                            sender,
                            recipient: None,
                            text: text.clone(),
                            channel: ChatChannel::Room,
                        });
                        vec![WonInternetAction::SendRoomChat(text)]
                    }
                    ParsedChat::Whisper { target, text } => {
                        self.snapshot.chat.push(WonChatEntry {
                            timestamp: String::new(),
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
                reason: reason.to_owned(),
                remaining_mins,
            });
        }
    }

    /// Builds the iced view tree for the active WON Internet sub-view at logical `size`.
    pub fn view<R: UiRenderer + 'static>(&self, size: Size) -> Element<'_, Message, R> {
        let (sx, sy) = (size.width / DESIGN.width, size.height / DESIGN.height);
        let won = &self.assets.won;

        if matches!(
            self.snapshot.sub_view,
            WonSubView::Login | WonSubView::CreateAccount | WonSubView::TermsOfUse | WonSubView::Credits
        ) {
            let mut layers: Vec<Element<'_, Message, R>> = vec![iced_widget::image(won.main_bg.clone())
                .width(Length::Fill)
                .height(Length::Fill)
                .content_fit(iced_core::ContentFit::Fill)
                .into()];
            match self.snapshot.sub_view {
                WonSubView::Login => self.login_view().push_login_layers(&mut layers, size, sx, sy, true),
                WonSubView::CreateAccount => self.login_view().push_create_account_layers(&mut layers, size, sx, sy),
                WonSubView::TermsOfUse => self.login_view().push_tou_layers(&mut layers, size, sx, sy),
                WonSubView::Credits => self.login_view().push_credits_layers(&mut layers, size, sx, sy),
                WonSubView::Root | WonSubView::InternetLobby => {}
            }
            return Stack::with_children(layers).width(Length::Fill).height(Length::Fill).into();
        }

        let t = &self.snapshot.texts;
        let mut content_layers: Vec<Element<'_, Message, R>> = Vec::new();
        if self.snapshot.sub_view == WonSubView::InternetLobby {
            self.lobby_view().push_lobby_layers(&mut content_layers, size, sx, sy);
            return skin::won_internet_chrome_tabs(
                won,
                size,
                [&t.quick_play, &t.lobby, &t.game, &t.news, &t.options, &t.help],
                [None, Some("won_tab_internet"), None, None, Some("won_nav_options"), Some("won_nav_credits")],
                [
                    None,
                    Some(Message::SelectRootTab(RootTab::Internet)),
                    None,
                    None,
                    Some(Message::OpenOptions),
                    Some(Message::OpenCredits),
                ],
                1,
                false,
                t.logout.as_str(),
                "won_lobby_logout",
                Some(Message::Logout),
                content_layers,
            );
        }
        let (active_tab, logout_label, logout_key, logout_msg) = match self.snapshot.sub_view {
            WonSubView::Root => {
                self.push_root_overview(&mut content_layers, size, sx, sy);
                let tab_idx = match self.snapshot.active_tab {
                    RootTab::Internet => 0,
                    RootTab::Lan => 1,
                    RootTab::DirectConnect => 2,
                };
                (tab_idx, t.back.as_str(), "won_bottom_back", Some(Message::BackToMainMenu))
            }
            WonSubView::InternetLobby
            | WonSubView::Login
            | WonSubView::CreateAccount
            | WonSubView::TermsOfUse
            | WonSubView::Credits => (0, t.back.as_str(), "won_bottom_back", Some(Message::BackToMainMenu)),
        };

        skin::won_root_chrome_tabs(
            won,
            size,
            [&t.lobby, &t.lan, &t.direct_connect, &t.options, &t.credits],
            [
                Some("won_tab_internet"),
                Some("won_tab_lan"),
                Some("won_tab_direct"),
                Some("won_nav_options"),
                Some("won_nav_credits"),
            ],
            [
                Some(Message::SelectRootTab(RootTab::Internet)),
                Some(Message::SelectRootTab(RootTab::Lan)),
                Some(Message::SelectRootTab(RootTab::DirectConnect)),
                Some(Message::OpenOptions),
                Some(Message::OpenCredits),
            ],
            active_tab,
            true,
            logout_label,
            logout_key,
            logout_msg,
            content_layers,
        )
    }

    fn push_root_overview<'a, R: UiRenderer + 'static>(
        &'a self,
        layers: &mut Vec<Element<'a, Message, R>>,
        size: Size,
        sx: f32,
        sy: f32,
    ) {
        let won = &self.assets.won;
        let tab_bg = won.layout.root.tab_bg;
        let ly = &won.layout.internet;
        let t = &self.snapshot.texts;

        // Left translucent WON panel: active mode heading, connection status, Login action
        layers.push(place_in_tab_bg(
            ly.root_left_panel,
            tab_bg,
            size,
            SunkenFrame3D { thickness: 1.0, fill: Some(LOGIN_PANEL_BG) },
        ));
        let left_body = column![
            self.label(t.tab(self.snapshot.active_tab), LobbyFontId::Title, sy, LOGIN_TITLE_COLOR),
            Space::new().height(14.0 * sy),
            self.label(
                &format!("{}: {}", t.status, t.connection(self.snapshot.connection_status, &self.snapshot.username)),
                LobbyFontId::Bold,
                sy,
                self.snapshot.connection_status.color()
            ),
            Space::new().height(Length::Fill),
        ]
        .padding([12.0 * sy, 14.0 * sx])
        .width(Length::Fill)
        .height(Length::Fill);
        layers.push(place_in_tab_bg(ly.root_left_panel, tab_bg, size, left_body));

        let enter_btn: Element<'a, Message, R> =
            self.option_button(t.login.as_str(), sx, sy).translucent(true).on_press(Message::EnterInternetMode).into();
        layers.push(place_in_tab_bg(
            ly.root_enter_btn,
            tab_bg,
            size,
            ProbeWrap::new("won_root_enter_internet", t.login.clone(), enter_btn),
        ));

        // Right translucent WON panel: MOTDCtrl-style Announcements & News
        layers.push(place_in_tab_bg(
            ly.root_right_panel,
            tab_bg,
            size,
            SunkenFrame3D { thickness: 1.0, fill: Some(LOGIN_PANEL_BG) },
        ));
        layers.push(place_in_tab_bg(
            ly.root_right_divider,
            tab_bg,
            size,
            container(Space::new())
                .width(Length::Fill)
                .height(Length::Fill)
                .style(|_| container::Style { background: Some(MOTD_LINE_COLOR.into()), ..Default::default() }),
        ));
        let news_body = column![
            self.label(&t.announcements, LobbyFontId::Title, sy, LOGIN_TITLE_COLOR),
            Space::new().height(12.0 * sy),
            self.label(&self.snapshot.motd, LobbyFontId::Bold, sy, MOTD_COLOR),
            Space::new().height(14.0 * sy),
            self.label(&t.news, LobbyFontId::Title, sy, SUBHEADER_COLOR),
            Space::new().height(6.0 * sy),
            scrollable(self.paragraph(
                &self.snapshot.server_news,
                LobbyFontId::Default,
                sy,
                Color::WHITE,
                (ly.root_right_panel[2] - ly.root_right_panel[0] - 24.0) * sx,
                false,
            ))
            .width(Length::Fill)
            .height(Length::Fill),
        ]
        .padding([8.0 * sy, 12.0 * sx])
        .width(Length::Fill)
        .height(Length::Fill);
        layers.push(place_in_tab_bg(ly.root_right_panel, tab_bg, size, news_body));
    }
}

impl<'a> WonLoginView<'a> {
    fn push_login_layers<R: UiRenderer + 'static>(
        &self,
        layers: &mut Vec<Element<'a, Message, R>>,
        size: Size,
        sx: f32,
        sy: f32,
        probed: bool,
    ) {
        let s = self.screen;
        let won = &s.assets.won;
        let ly = &won.layout.login;
        let t = &s.snapshot.texts;

        self.push_login_top_left_and_options(layers, size, sx, sy, probed);

        // 3. Right panel: `MOTDCtrl` ("Announcements")
        layers.push(place_design(ly.right_panel, size, SunkenFrame3D { thickness: 1.0, fill: Some(LOGIN_PANEL_BG) }));
        layers.push(place_design(
            [ly.right_panel[0] + 5.0, ly.right_panel[1] + 5.0, ly.right_panel[2] - 5.0, ly.right_divider[1]],
            size,
            self.screen.label(&t.announcements, LobbyFontId::Title, sy, LOGIN_TITLE_COLOR),
        ));
        layers.push(place_design(
            ly.right_divider,
            size,
            container(Space::new())
                .width(Length::Fill)
                .height(Length::Fill)
                .style(|_| container::Style { background: Some(MOTD_LINE_COLOR.into()), ..Default::default() }),
        ));
        if !s.snapshot.motd.is_empty() || !s.snapshot.server_news.is_empty() {
            let motd_col = column![
                self.screen.label(&s.snapshot.motd, LobbyFontId::Bold, sy, MOTD_COLOR),
                Space::new().height(8.0 * sy),
                scrollable(self.screen.paragraph(
                    &s.snapshot.server_news,
                    LobbyFontId::Default,
                    sy,
                    Color::WHITE,
                    (ly.right_panel[2] - ly.right_panel[0] - 20.0) * sx,
                    false,
                ))
                .width(Length::Fill)
                .height(Length::Fill),
            ]
            .padding([6.0 * sy, 8.0 * sx])
            .width(Length::Fill)
            .height(Length::Fill);
            layers.push(place_design(
                [ly.right_panel[0] + 2.0, ly.right_divider[3] + 4.0, ly.right_panel[2] - 2.0, ly.right_panel[3] - 2.0],
                size,
                motd_col,
            ));
        }

        self.push_login_status_bar(layers, size, sx, sy, probed);
    }

    fn push_login_top_left_and_options<R: UiRenderer + 'static>(
        &self,
        layers: &mut Vec<Element<'a, Message, R>>,
        size: Size,
        sx: f32,
        sy: f32,
        probed: bool,
    ) {
        let maybe_probe =
            |key: &'static str, label: String, inner: Element<'a, Message, R>| -> Element<'a, Message, R> {
                if probed {
                    ProbeWrap::new(key, label, inner).into()
                } else {
                    inner
                }
            };
        let s = self.screen;
        let won = &s.assets.won;
        let ly = &won.layout.login;
        let t = &s.snapshot.texts;
        let font_norm = theme::sans(iced_core::font::Weight::Normal);
        // the lobby's DefaultFont (`won::fonts`)
        let body_px = self.screen.assets.fonts.get(LobbyFontId::Default).px(sy) as f32;
        let init_failed = s.snapshot.connection_status == ConnectionStatus::Disconnected;

        // 1. Top-left panel: `InitFailedCtrl` when init failed, else `LoginCtrl`
        layers.push(place_design(ly.top_left, size, SunkenFrame3D { thickness: 1.0, fill: Some(LOGIN_PANEL_BG) }));
        if init_failed {
            layers.push(place_design(
                [ly.top_left[0] + 5.0, ly.top_left[1] + 5.0, ly.top_left[2] - 5.0, ly.top_left[1] + 24.0],
                size,
                self.screen.label(&t.init_failed_title, LobbyFontId::Title, sy, LOGIN_TITLE_COLOR),
            ));
            // InitFailedCtrl's DescLabel: wrapped, each line centred, 10 in and 30 narrower than the panel, centred
            // on the panel's height (VertCenterLayout)
            let desc_width = ly.top_left[2] - ly.top_left[0] - 30.0;
            let desc = container(self.screen.paragraph(
                &t.init_failed_desc,
                LobbyFontId::Default,
                sy,
                Color::WHITE,
                desc_width * sx,
                true,
            ))
            .width(Length::Fill)
            .height(Length::Fill)
            .align_y(alignment::Vertical::Center);
            layers.push(place_design(
                [ly.top_left[0] + 10.0, ly.top_left[1], ly.top_left[0] + 10.0 + desc_width, ly.top_left[3]],
                size,
                desc,
            ));
            let retry_btn: Element<'a, Message, R> = self
                .screen
                .option_button(t.retry.as_str(), sx, sy)
                .translucent(true)
                .on_press(Message::RetryInit)
                .into();
            layers.push(place_design(
                ly.init_retry_btn,
                size,
                maybe_probe("won_login_retry", t.retry.clone(), retry_btn),
            ));
        } else {
            let user_input = text_input("", &s.login_form.username)
                .on_input(Message::LoginUsernameChanged)
                .on_submit(Message::SubmitLogin)
                .size(body_px)
                .font(font_norm)
                .padding([3.0 * sy, 6.0 * sx])
                .style(transparent_input_style);
            let user_probed: Element<'a, Message, R> =
                maybe_probe("won_login_username", s.login_form.username.clone(), user_input.into());

            let pass_input = text_input("", &s.login_form.password)
                .secure(true)
                .on_input(Message::LoginPasswordChanged)
                .on_submit(Message::SubmitLogin)
                .size(body_px)
                .font(font_norm)
                .padding([3.0 * sy, 6.0 * sx])
                .style(transparent_input_style);
            let pass_probed: Element<'a, Message, R> =
                maybe_probe("won_login_password", "*".repeat(s.login_form.password.len()), pass_input.into());

            let remember_toggle: Element<'a, Message, R> = maybe_probe(
                "won_login_remember",
                t.remember_password.clone(),
                WonCheck::new(
                    won.checkbox.clone(),
                    s.login_form.remember_password,
                    t.remember_password.as_str(),
                    body_px,
                    sx,
                    sy,
                )
                .lobby_font(&s.fonts, s.assets.fonts.get(LobbyFontId::Default), sy)
                .on_press_maybe(Some(Message::ToggleRememberPassword))
                .into(),
            );

            let create_btn: Element<'a, Message, R> = maybe_probe(
                "won_login_create",
                t.create_new_user.clone(),
                self.screen
                    .option_button(t.create_new_user.as_str(), sx, sy)
                    .translucent(true)
                    .on_press(Message::OpenCreateAccount)
                    .into(),
            );
            let can_login = !s.login_form.username.trim().is_empty() && !s.login_form.password.is_empty();
            let login_btn: Element<'a, Message, R> = maybe_probe(
                "won_login_submit",
                t.login.clone(),
                self.screen
                    .option_button(t.login.as_str(), sx, sy)
                    .translucent(true)
                    .disabled(!can_login)
                    .on_press(Message::SubmitLogin)
                    .into(),
            );

            // Exact `LoginCtrl.cfg` layout inside `ly.top_left` (`[157, 194, 502, 379]`)
            layers.push(place_design(
                [ly.top_left[0] + 5.0, ly.top_left[1] + 5.0, ly.top_left[2] - 5.0, ly.top_left[1] + 24.0],
                size,
                self.screen.label(&t.login, LobbyFontId::Title, sy, LOGIN_TITLE_COLOR),
            ));
            layers.push(place_design(
                [167.0, 226.0, 248.0, 249.0],
                size,
                container(self.screen.label(&t.username, LobbyFontId::Default, sy, Color::WHITE))
                    .height(Length::Fill)
                    .align_y(alignment::Vertical::Center),
            ));
            layers.push(place_design(
                [250.0, 226.0, 463.0, 249.0],
                size,
                SunkenFrame3D { thickness: 2.0, fill: Some(Color::BLACK) },
            ));
            layers.push(place_design([252.0, 228.0, 461.0, 247.0], size, user_probed));
            layers.push(place_design(
                [463.0, 227.0, 481.0, 248.0],
                size,
                image(won.combo_button.baked_18x21[0].clone())
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .filter_method(iced_core::image::FilterMethod::Nearest)
                    .content_fit(iced_core::ContentFit::Fill),
            ));
            layers.push(place_design(
                [167.0, 259.0, 248.0, 281.0],
                size,
                container(self.screen.label(&t.password, LobbyFontId::Default, sy, Color::WHITE))
                    .height(Length::Fill)
                    .align_y(alignment::Vertical::Center),
            ));
            layers.push(place_design(
                [250.0, 259.0, 482.0, 282.0],
                size,
                SunkenFrame3D { thickness: 2.0, fill: Some(Color::BLACK) },
            ));
            layers.push(place_design([252.0, 261.0, 480.0, 280.0], size, pass_probed));
            layers.push(place_design([250.0, 290.0, 482.0, 310.0], size, remember_toggle));
            if let Some(err) = s.login_form.error {
                layers.push(place_design(
                    [167.0, 312.0, 492.0, 328.0],
                    size,
                    self.screen.label(t.error(err), LobbyFontId::Bold, sy, ERROR_RED),
                ));
            }
            layers.push(place_design([180.0, 332.0, 324.0, 361.0], size, create_btn));
            layers.push(place_design([334.0, 332.0, 478.0, 361.0], size, login_btn));
        }

        // 2. Bottom-left panel: `GettingStartedCtrl` ("Options")
        layers.push(place_design(ly.bottom_left, size, SunkenFrame3D { thickness: 1.0, fill: Some(LOGIN_PANEL_BG) }));
        layers.push(place_design(
            [ly.bottom_left[0] + 5.0, ly.bottom_left[1] + 5.0, ly.bottom_left[2] - 5.0, ly.bottom_left[1] + 24.0],
            size,
            self.screen.label(&t.options, LobbyFontId::Title, sy, LOGIN_TITLE_COLOR),
        ));
        layers.push(place_design(
            [
                ly.bottom_left[0] + 20.0,
                ly.bottom_left[1] + 30.0,
                ly.bottom_left[2] - 20.0,
                ly.btn_lost_password[1] - 4.0,
            ],
            size,
            self.screen.paragraph(
                &t.getting_started_desc,
                LobbyFontId::Default,
                sy,
                Color::WHITE,
                // DescLabel is 40 narrower than the panel (GettingStartedCtrl.cfg); the lobby breaks its lines a little
                // short of that (measured at 1024 x 768: "...play on the" / "LAN or connect directly..."; at 305 the
                // word wrap kept "LAN" on the first line, at 290 it moved "the" to the second)
                (ly.bottom_left[2] - ly.bottom_left[0] - 48.0) * sx,
                false,
            ),
        ));

        let lost_pw_btn: Element<'a, Message, R> =
            self.screen.option_button(t.lost_password.as_str(), sx, sy).translucent(true).disabled(init_failed).into();
        layers.push(place_design(
            ly.btn_lost_password,
            size,
            maybe_probe("won_login_lost_password", t.lost_password.clone(), lost_pw_btn),
        ));

        let help_btn: Element<'a, Message, R> =
            self.screen.option_button(t.help.as_str(), sx, sy).translucent(true).on_press(Message::OpenTou).into();
        layers.push(place_design(ly.btn_help, size, maybe_probe("won_login_tou", t.help.clone(), help_btn)));

        let lost_user_btn: Element<'a, Message, R> =
            self.screen.option_button(t.lost_username.as_str(), sx, sy).translucent(true).disabled(init_failed).into();
        layers.push(place_design(
            ly.btn_lost_username,
            size,
            maybe_probe("won_login_lost_username", t.lost_username.clone(), lost_user_btn),
        ));

        let motd_btn: Element<'a, Message, R> = self
            .screen
            .option_button(t.announcements.as_str(), sx, sy)
            .translucent(true)
            .on_press(Message::OpenRootOverview)
            .into();
        layers.push(place_design(
            ly.btn_announcements,
            size,
            maybe_probe("won_login_overview", t.announcements.clone(), motd_btn),
        ));
    }

    fn push_login_status_bar<R: UiRenderer + 'static>(
        &self,
        layers: &mut Vec<Element<'a, Message, R>>,
        size: Size,
        sx: f32,
        sy: f32,
        probed: bool,
    ) {
        let s = self.screen;
        let won = &s.assets.won;
        let ly = &won.layout.login;
        let t = &s.snapshot.texts;
        let init_failed = s.snapshot.connection_status == ConnectionStatus::Disconnected;

        // 4. Bottom status bar: `LoginStatusCtrl` ("Status", status message, "Other Multiplayer", "Back")
        layers.push(place_design(ly.status_bar, size, SunkenFrame3D { thickness: 1.0, fill: Some(LOGIN_PANEL_BG) }));
        let status_text = if init_failed {
            t.init_failed_status.clone()
        } else {
            t.connection(s.snapshot.connection_status, &s.snapshot.username)
        };
        let status_row = row![
            self.screen.label(&t.status, LobbyFontId::Title, sy, LOGIN_TITLE_COLOR),
            Space::new().width(10.0 * sx),
            self.screen.label(&status_text, LobbyFontId::Default, sy, Color::WHITE),
        ]
        .align_y(alignment::Vertical::Center)
        .padding([0.0, 5.0 * sx]);
        layers.push(place_design(
            [ly.status_bar[0], ly.status_bar[1], ly.btn_other_multiplayer[0] - 8.0, ly.status_bar[3]],
            size,
            container(status_row).width(Length::Fill).height(Length::Fill).align_y(alignment::Vertical::Center),
        ));

        let lan_btn: Element<'a, Message, R> = self
            .screen
            .option_button(t.other_multiplayer.as_str(), sx, sy)
            .translucent(true)
            .on_press(Message::SelectRootTab(RootTab::Lan))
            .into();
        let lan_el: Element<'a, Message, R> =
            if probed { ProbeWrap::new("won_tab_lan", t.other_multiplayer.clone(), lan_btn).into() } else { lan_btn };
        layers.push(place_design(ly.btn_other_multiplayer, size, lan_el));

        let back_btn: Element<'a, Message, R> = self
            .screen
            .option_button(t.back.as_str(), sx, sy)
            .translucent(true)
            .on_press(Message::BackToMainMenu)
            .into();
        let back_el: Element<'a, Message, R> =
            if probed { ProbeWrap::new("won_bottom_back", t.back.clone(), back_btn).into() } else { back_btn };
        layers.push(place_design(ly.btn_back, size, back_el));
    }

    fn push_create_account_layers<R: UiRenderer + 'static>(
        &self,
        layers: &mut Vec<Element<'a, Message, R>>,
        size: Size,
        sx: f32,
        sy: f32,
    ) {
        let s = self.screen;
        let won = &s.assets.won;
        let ly = &won.layout.login;
        let f = &s.create_account_form;
        let t = &s.snapshot.texts;
        let font_norm = theme::sans(iced_core::font::Weight::Normal);
        // the lobby's DefaultFont (`won::fonts`)
        let body_px = self.screen.assets.fonts.get(LobbyFontId::Default).px(sy) as f32;

        // Authentic `LoginScreen.cfg`: left panels (`LoginCtrl` + `GettingStartedCtrl`) and bottom `LoginStatusCtrl`
        // stay visible while `RightPanel` swaps `MOTDCtrl` for `CreateAccountCtrl`.
        self.push_login_top_left_and_options(layers, size, sx, sy, true);

        // Right panel: `CreateAccountCtrl` (`SunkenFrame3D` with translucent dark fill)
        layers.push(place_design(ly.right_panel, size, SunkenFrame3D { thickness: 1.0, fill: Some(LOGIN_PANEL_BG) }));

        let mk_input =
            |val: &str, secure: bool, key: &'static str, on_input: fn(String) -> Message| -> Element<'a, Message, R> {
                let mut ti = text_input("", val)
                    .on_input(on_input)
                    .size(body_px)
                    .font(font_norm)
                    .padding([2.0 * sy, 5.0 * sx])
                    .style(transparent_input_style);
                if secure {
                    ti = ti.secure(true);
                }
                let probe_val = if secure { "*".repeat(val.len()) } else { val.to_owned() };
                Stack::with_children(vec![
                    Element::from(SunkenFrame3D { thickness: 2.0, fill: Some(Color::BLACK) }),
                    container(ProbeWrap::new(key, probe_val, ti))
                        .padding([2.0 * sy, 2.0 * sx])
                        .width(Length::Fill)
                        .height(Length::Fill)
                        .into(),
                ])
                .width(Length::Fill)
                .height(Length::Fill)
                .into()
            };

        let newsletter_check: Element<'a, Message, R> = ProbeWrap::new(
            "won_create_newsletter",
            t.newsletter.clone(),
            WonCheck::new(won.checkbox.clone(), f.newsletter, t.newsletter.as_str(), body_px, sx, sy)
                .lobby_font(&self.screen.fonts, self.screen.assets.fonts.get(LobbyFontId::Default), sy)
                .on_press_maybe(Some(Message::ToggleNewsletter)),
        )
        .into();

        let can_create = validate_create_account(f).is_ok();
        let submit_btn: Element<'a, Message, R> = ProbeWrap::new(
            "won_create_submit",
            t.create.clone(),
            self.screen
                .option_button(t.create.as_str(), sx, sy)
                .translucent(true)
                .disabled(!can_create)
                .on_press(Message::SubmitCreateAccount),
        )
        .into();

        // Exact `CreateAccountCtrl.cfg` layout inside `ly.right_panel` (`[522, 194, 867, 584]`)
        layers.push(place_design(
            [527.0, 199.0, 862.0, 218.0],
            size,
            self.screen.lobby_text(&t.create_title, LobbyFontId::Title, sy, LOGIN_TITLE_COLOR),
        ));
        // the labels in DefaultFont (mono at 1:1), centred on their 22-pixel rows; the descriptions from their tops
        let lbl = |s: &'a str| -> Element<'a, Message, R> {
            container(self.screen.lobby_text(s, LobbyFontId::Default, sy, Color::WHITE))
                .padding(iced_core::Padding { top: (3.0 * sy).round(), ..iced_core::Padding::ZERO })
                .into()
        };
        let desc = |s: &'a str| -> Element<'a, Message, R> {
            self.screen.lobby_text(s, LobbyFontId::Default, sy, Color::WHITE)
        };

        // Row 1: Username
        layers.push(place_design([537.0, 226.0, 665.0, 248.0], size, lbl(t.username.as_str())));
        layers.push(place_design(
            [671.0, 226.0, 847.0, 248.0],
            size,
            mk_input(&f.username, false, "won_create_user", Message::CreateUsernameChanged),
        ));
        if f.username.trim().len() < 2 {
            layers.push(place_design([537.0, 252.0, 847.0, 270.0], size, desc(t.username_desc.as_str())));
        }

        // Row 2: Password
        layers.push(place_design([537.0, 278.0, 665.0, 300.0], size, lbl(t.password.as_str())));
        layers.push(place_design(
            [671.0, 278.0, 847.0, 300.0],
            size,
            mk_input(&f.password, true, "won_create_pass", Message::CreatePasswordChanged),
        ));
        if f.password.len() < 4 {
            layers.push(place_design([537.0, 304.0, 847.0, 322.0], size, desc(t.password_desc.as_str())));
        }

        // Row 3: Confirm Password
        layers.push(place_design([537.0, 330.0, 665.0, 352.0], size, lbl(t.reenter_password.as_str())));
        layers.push(place_design(
            [671.0, 330.0, 847.0, 352.0],
            size,
            mk_input(&f.confirm_password, true, "won_create_confirm", Message::CreateConfirmPasswordChanged),
        ));
        if f.password != f.confirm_password {
            layers.push(place_design([537.0, 356.0, 847.0, 374.0], size, desc(t.confirm_password_desc.as_str())));
        }

        // Row 4: Email
        layers.push(place_design([537.0, 382.0, 665.0, 404.0], size, lbl(t.email.as_str())));
        layers.push(place_design(
            [671.0, 382.0, 847.0, 404.0],
            size,
            mk_input(&f.email, false, "won_create_email", Message::CreateEmailChanged),
        ));
        if !f.email.contains('@') || !f.email.contains('.') {
            layers.push(place_design([537.0, 408.0, 847.0, 426.0], size, desc(t.email_desc.as_str())));
        }

        // Row 5: Birthdate (MM / DD / YYYY)
        layers.push(place_design([537.0, 434.0, 665.0, 456.0], size, lbl(t.birthdate.as_str())));
        layers.push(place_design(
            [671.0, 434.0, 704.0, 456.0],
            size,
            mk_input(&f.birth_month, false, "won_create_month", Message::CreateBirthMonthChanged),
        ));
        layers.push(place_design([707.0, 434.0, 715.0, 456.0], size, lbl("/")));
        layers.push(place_design(
            [718.0, 434.0, 750.0, 456.0],
            size,
            mk_input(&f.birth_day, false, "won_create_day", Message::CreateBirthDayChanged),
        ));
        layers.push(place_design([753.0, 434.0, 761.0, 456.0], size, lbl("/")));
        layers.push(place_design(
            [764.0, 434.0, 811.0, 456.0],
            size,
            mk_input(&f.birth_year, false, "won_create_year", Message::CreateBirthYearChanged),
        ));
        layers.push(place_design(
            [672.0, 458.0, 704.0, 474.0],
            size,
            container(self.screen.label(&t.birth_month, LobbyFontId::Default, sy, Color::WHITE)).center_x(Length::Fill),
        ));
        layers.push(place_design(
            [718.0, 458.0, 750.0, 474.0],
            size,
            container(self.screen.label(&t.birth_day, LobbyFontId::Default, sy, Color::WHITE)).center_x(Length::Fill),
        ));
        layers.push(place_design(
            [764.0, 458.0, 811.0, 474.0],
            size,
            container(self.screen.label(&t.birth_year, LobbyFontId::Default, sy, Color::WHITE)).center_x(Length::Fill),
        ));

        // Newsletter checkbox & centered Create button
        layers.push(place_design([537.0, 481.0, 855.0, 515.0], size, newsletter_check));
        if let Some(err) = f.error {
            layers.push(place_design(
                [537.0, 520.0, 855.0, 534.0],
                size,
                self.screen.label(t.error(err), LobbyFontId::Bold, sy, ERROR_RED),
            ));
        }
        layers.push(place_design([644.0, 535.0, 744.0, 563.0], size, submit_btn));
        self.push_login_status_bar(layers, size, sx, sy, true);
    }

    fn push_tou_layers<R: UiRenderer + 'static>(
        &self,
        layers: &mut Vec<Element<'a, Message, R>>,
        size: Size,
        sx: f32,
        sy: f32,
    ) {
        let s = self.screen;
        let won = &s.assets.won;
        let dlg_rect = won.layout.internet.tou_dialog;
        let t = &s.snapshot.texts;
        // the lobby's DefaultFont (`won::fonts`)
        let body_px = self.screen.assets.fonts.get(LobbyFontId::Default).px(sy) as f32;

        // Authentic `TOUDialog.cfg` + `GenericDialog.cfg` (`Dialog2.png` 9-slice frame) over live `LoginScreen`
        self.push_login_layers(layers, size, sx, sy, false);
        layers.push(place_design(dlg_rect, size, NineSlicePanel::new(won.dialog_back.clone(), sx, sy)));

        let close_btn: Element<'a, Message, R> = ProbeWrap::new(
            "won_tou_close",
            t.close.clone(),
            WonSpriteButton::new(won.close_button.clone(), Some(Message::DeclineTou)),
        )
        .into();

        let terms = s.snapshot.tou_text.clone();
        let tou_box: Element<'a, Message, R> = Stack::with_children(vec![
            Element::from(SunkenFrame3D { thickness: 2.0, fill: Some(Color::BLACK) }),
            container(
                scrollable(self.screen.paragraph(&terms, LobbyFontId::Default, sy, Color::WHITE, 330.0 * sx, false))
                    .width(Length::Fill)
                    .height(Length::Fill),
            )
            .padding([6.0 * sy, 8.0 * sx])
            .width(Length::Fill)
            .height(Length::Fill)
            .into(),
        ])
        .width(Length::Fill)
        .height(Length::Fill)
        .into();

        let agree_check: Element<'a, Message, R> = ProbeWrap::new(
            "won_tou_agree_check",
            t.tou_check.clone(),
            WonCheck::new(
                won.checkbox.clone(),
                s.create_account_form.tou_accepted,
                t.tou_check.as_str(),
                body_px,
                sx,
                sy,
            )
            .lobby_font(&self.screen.fonts, self.screen.assets.fonts.get(LobbyFontId::Default), sy)
            .on_press_maybe(Some(Message::ToggleTouAgreeCheck)),
        )
        .into();

        let accept_btn: Element<'a, Message, R> = ProbeWrap::new(
            "won_tou_accept",
            t.accept.clone(),
            self.screen
                .option_button(t.accept.as_str(), sx, sy)
                .translucent(true)
                .disabled(!s.create_account_form.tou_accepted)
                .on_press(Message::AcceptTou),
        )
        .into();
        let decline_btn: Element<'a, Message, R> = ProbeWrap::new(
            "won_tou_decline",
            t.reject.clone(),
            self.screen.option_button(t.reject.as_str(), sx, sy).translucent(true).on_press(Message::DeclineTou),
        )
        .into();

        layers.push(place_design(
            [332.0, 159.0, 670.0, 178.0],
            size,
            self.screen.label(&t.tou_title, LobbyFontId::Title, sy, Color::WHITE),
        ));
        layers.push(place_design([672.0, 159.0, 690.0, 177.0], size, close_btn));
        layers.push(place_design([332.0, 180.0, 692.0, 182.0], size, EtchedSeparator));
        layers.push(place_design(
            [337.0, 194.0, 687.0, 212.0],
            size,
            self.screen.label(&t.tou_agree, LobbyFontId::Default, sy, Color::WHITE),
        ));
        layers.push(place_design([337.0, 217.0, 687.0, 517.0], size, tou_box));
        layers.push(place_design([337.0, 530.0, 687.0, 550.0], size, agree_check));
        layers.push(place_design([432.0, 565.0, 507.0, 594.0], size, accept_btn));
        layers.push(place_design([517.0, 565.0, 592.0, 594.0], size, decline_btn));
    }

    fn push_credits_layers<R: UiRenderer + 'static>(
        &self,
        layers: &mut Vec<Element<'a, Message, R>>,
        size: Size,
        sx: f32,
        sy: f32,
    ) {
        let s = self.screen;
        let won = &s.assets.won;
        let dlg_rect = won.layout.internet.credits_dialog;
        let t = &s.snapshot.texts;

        // Authentic `CreditsDialog.cfg` + `GenericDialog.cfg` (`Dialog2.png` 9-slice frame) over live `LoginScreen`
        self.push_login_layers(layers, size, sx, sy, false);
        layers.push(place_design(dlg_rect, size, NineSlicePanel::new(won.dialog_back.clone(), sx, sy)));

        let close_x: Element<'a, Message, R> = ProbeWrap::new(
            "won_credits_close_x",
            t.close.clone(),
            WonSpriteButton::new(won.close_button.clone(), Some(Message::CloseCredits)),
        )
        .into();

        let credits_box: Element<'a, Message, R> = Stack::with_children(vec![
            Element::from(SunkenFrame3D { thickness: 1.0, fill: Some(Color::WHITE) }),
            container(
                scrollable(self.screen.paragraph(
                    &s.snapshot.credits_text,
                    LobbyFontId::Default,
                    sy,
                    Color::BLACK,
                    261.0 * sx,
                    true,
                ))
                .width(Length::Fill)
                .height(Length::Fill),
            )
            .padding([8.0 * sy, 10.0 * sx])
            .width(Length::Fill)
            .height(Length::Fill)
            .into(),
        ])
        .width(Length::Fill)
        .height(Length::Fill)
        .into();

        let close_btn: Element<'a, Message, R> = ProbeWrap::new(
            "won_credits_close",
            t.close.clone(),
            self.screen.option_button(t.close.as_str(), sx, sy).translucent(true).on_press(Message::CloseCredits),
        )
        .into();

        layers.push(place_design(
            [367.0, 231.0, 634.0, 249.0],
            size,
            self.screen.label(&t.credits_title, LobbyFontId::Title, sy, Color::WHITE),
        ));
        layers.push(place_design([636.0, 231.0, 654.0, 249.0], size, close_x));
        layers.push(place_design([367.0, 251.0, 657.0, 253.0], size, EtchedSeparator));
        layers.push(place_design([372.0, 263.0, 653.0, 485.0], size, credits_box));
        layers.push(place_design([583.0, 494.0, 656.0, 523.0], size, close_btn));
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
        let won = &s.assets.won;
        let tab_bg = won.layout.root.tab_bg;
        let ly = &won.layout.internet;
        let font_norm = theme::sans(iced_core::font::Weight::Normal);

        let show_rooms_sidebar = !s.snapshot.rooms.is_empty();
        if !show_rooms_sidebar {
            self.push_main_internet_tab_layers(layers, size, sx, sy);
            return;
        }
        // 1. Top-left: Room List sidebar (`SunkenFrame3D` translucent WON panel)
        layers.push(place_in_tab_bg(
            ly.rooms_panel,
            tab_bg,
            size,
            SunkenFrame3D { thickness: 2.0, fill: Some(skin::TRANSLUCENT_BG) },
        ));
        let rooms_content = self.view_room_list(sx, sy);
        layers.push(place_in_tab_bg(
            ly.rooms_panel,
            tab_bg,
            size,
            container(rooms_content).padding([6.0 * sy, 8.0 * sx]).width(Length::Fill).height(Length::Fill),
        ));

        // 2. Top: ServerListCtrl Game List
        layers.push(place_in_tab_bg(
            ly.games_panel,
            tab_bg,
            size,
            SunkenFrame3D { thickness: 1.0, fill: Some(skin::TRANSLUCENT_BG) },
        ));
        let games_content = self.view_game_list(sx, sy);
        layers.push(place_in_tab_bg(
            ly.games_panel,
            tab_bg,
            size,
            container(games_content).padding([4.0 * sy, 6.0 * sx]).width(Length::Fill).height(Length::Fill),
        ));

        // 3. Middle horizontal splitter bar
        layers.push(place_in_tab_bg(ly.splitter_bar, tab_bg, size, SunkenFrame3D { thickness: 1.0, fill: None }));
        let active_room = s
            .snapshot
            .selected_room
            .and_then(|i| s.snapshot.rooms.get(i))
            .map(|r| r.name.as_str())
            .unwrap_or(s.snapshot.texts.disconnected.as_str());
        let splitter_row = row![
            self.screen.label(&s.snapshot.texts.change_room, LobbyFontId::Bold, sy, Color::WHITE),
            Space::new().width(8.0 * sx),
            self.screen.label(active_room, LobbyFontId::Default, sy, Color::WHITE),
            Space::new().width(Length::Fill),
        ]
        .align_y(alignment::Vertical::Center)
        .padding([0.0, 8.0 * sx]);
        layers.push(place_in_tab_bg(
            ly.splitter_bar,
            tab_bg,
            size,
            container(splitter_row).width(Length::Fill).height(Length::Fill).align_y(alignment::Vertical::Center),
        ));

        // 4. Bottom-left: ChatCtrl
        layers.push(place_in_tab_bg(
            ly.chat_panel,
            tab_bg,
            size,
            SunkenFrame3D { thickness: 1.0, fill: Some(skin::TRANSLUCENT_BG) },
        ));
        let chat_content = self.view_chat_panel(sx, sy, font_norm);
        layers.push(place_in_tab_bg(
            ly.chat_panel,
            tab_bg,
            size,
            container(chat_content).padding([4.0 * sy, 6.0 * sx]).width(Length::Fill).height(Length::Fill),
        ));

        // 5. Bottom-right: UserListTabCtrl
        layers.push(place_in_tab_bg(
            ly.users_panel,
            tab_bg,
            size,
            SunkenFrame3D { thickness: 1.0, fill: Some(skin::TRANSLUCENT_BG) },
        ));
        let players_content = self.view_player_list(sx, sy);
        layers.push(place_in_tab_bg(
            ly.users_panel,
            tab_bg,
            size,
            container(players_content).padding([4.0 * sy, 6.0 * sx]).width(Length::Fill).height(Length::Fill),
        ));

        // 6. Optional Lobby Modal overlay (`GenericDialog.cfg` / `Dialog2.png`)
        self.push_active_lobby_modal(layers, size, sx, sy);
    }

    fn push_active_lobby_modal<R: UiRenderer + 'static>(
        &self,
        layers: &mut Vec<Element<'a, Message, R>>,
        size: Size,
        sx: f32,
        sy: f32,
    ) {
        match &self.screen.lobby_modal {
            LobbyModal::None => {}
            LobbyModal::CreateRoom => self.push_create_room_modal(layers, size, sx, sy),
            LobbyModal::AdminAction { target_name, .. } => {
                self.push_admin_action_modal(layers, size, sx, sy, target_name);
            }
            LobbyModal::BadUserList => self.push_bad_user_modal(layers, size, sx, sy),
        }
    }

    /// Authentic `MainInternetTab.cfg` layout at `1024x768`: full-width `ServerListCtrl` on top,
    /// horizontal `UpDownSplit` bar with `Change Room` + room label + splitter arrows, `ChatCtrl` on
    /// bottom-left, and tabbed `UserListTabCtrl` (`Users` / `Friends` + `Whisper` / `Ignore`) on bottom-right.
    fn push_main_internet_tab_layers<R: UiRenderer + 'static>(
        &self,
        layers: &mut Vec<Element<'a, Message, R>>,
        size: Size,
        sx: f32,
        sy: f32,
    ) {
        let s = self.screen;
        let won = &s.assets.won;
        let tab_bg = won.layout.root.tab_bg;
        let lan = &won.layout.lan;
        let t = &s.snapshot.texts;
        let font_norm = theme::sans(iced_core::font::Weight::Normal);

        // 1. Top `ServerListCtrl`: 2px sunken translucent frame + 7-column header + game rows
        layers.push(place_in_tab_bg(
            [9.0, 104.0, 1015.0, 330.0],
            tab_bg,
            size,
            SunkenFrame3D { thickness: 2.0, fill: Some(skin::TRANSLUCENT_BG) },
        ));
        layers.push(place_in_tab_bg([11.0, 106.0, 1013.0, 156.0], tab_bg, size, self.view_main_server_header(sx, sy)));
        // the Skill header's own 1-pixel rule down its left side, through the filter row (`ServerListCtrl.cfg`)
        let skill_x = 11.0 + lan.col_icon_w;
        layers.push(place_in_tab_bg(
            [skill_x, 106.0, skill_x + 1.0, 156.0],
            tab_bg,
            size,
            container(Space::new().width(Length::Fill).height(Length::Fill))
                .width(Length::Fill)
                .height(Length::Fill)
                .style(|_| container::Style { background: Some(Color::WHITE.into()), ..Default::default() }),
        ));

        let visible = s.snapshot.filtered_games();
        let mut rows_col = column![].spacing(2.0 * sy).width(Length::Fill);
        for (vis_idx, (orig_idx, game)) in visible.iter().enumerate() {
            let selected = s.snapshot.selected_game == Some(*orig_idx);
            let name_lbl = if game.has_password { format!("* {}", game.name) } else { game.name.clone() };
            let r = row![
                Space::new().width(Length::Fixed(lan.col_icon_w * sx)),
                container(self.screen.label(t.skill_level(game.skill_level), LobbyFontId::Default, sy, MUTED_TEXT))
                    .width(Length::Fixed(lan.col_skill_w * sx)),
                container(self.screen.label(
                    &name_lbl,
                    if selected { LobbyFontId::Bold } else { LobbyFontId::Default },
                    sy,
                    Color::WHITE
                ))
                .width(Length::Fill),
                Space::new().width(Length::Fixed(300.0 * sx)),
                container(self.screen.label(
                    &format!("{}/{}", game.players, game.max_players),
                    LobbyFontId::Default,
                    sy,
                    Color::WHITE
                ))
                .width(Length::Fixed(lan.col_players_w * sx)),
                container(self.screen.label(&game.ping_ms.to_string(), LobbyFontId::Default, sy, MUTED_TEXT))
                    .width(Length::Fixed(lan.col_ping_w * sx)),
            ]
            .align_y(alignment::Vertical::Center)
            .padding([3.0 * sy, 4.0 * sx]);
            let btn: Element<'a, Message, R> = button(r)
                .on_press(Message::SelectGame(*orig_idx))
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
        layers.push(place_in_tab_bg(
            [11.0, 156.0, 1013.0, 328.0],
            tab_bg,
            size,
            scrollable(rows_col).width(Length::Fill).height(Length::Fill),
        ));

        // Bottom-left `Games: 0 (0)` summary + Join Game / Host Game / Refresh List buttons
        let count = visible.len().to_string();
        let summary = ee_won_lobby::lobbystrings::fill(&t.list_summary, &[&count, &count]);
        // the summary label's text (DefaultFont) 2 below the label's top, as on the LAN screen
        layers.push(place_in_tab_bg(
            [14.0, 360.0, 180.0, 378.0],
            tab_bg,
            size,
            container(s.lobby_text(&summary, LobbyFontId::Default, sy, Color::WHITE))
                .padding(iced_core::Padding { top: (2.0 * sy).round(), ..iced_core::Padding::ZERO }),
        ));

        let can_join =
            s.snapshot.selected_game.and_then(|i| s.snapshot.games.get(i)).is_some_and(WonGameRow::is_joinable);
        let join_btn: Element<'a, Message, R> = ProbeWrap::new(
            "won_game_join",
            t.join_game.clone(),
            self.screen
                .option_button(t.join_game.as_str(), sx, sy)
                .translucent(true)
                .disabled(!can_join)
                .on_press_maybe(can_join.then_some(Message::JoinSelectedGame)),
        )
        .into();
        let host_btn: Element<'a, Message, R> = ProbeWrap::new(
            "won_game_host",
            t.host_game.clone(),
            self.screen.option_button(t.host_game.as_str(), sx, sy).translucent(true).on_press(Message::HostGame),
        )
        .into();
        let refresh_btn: Element<'a, Message, R> = ProbeWrap::new(
            "won_game_refresh",
            t.refresh_list.clone(),
            self.screen
                .option_button(t.refresh_list.as_str(), sx, sy)
                .translucent(true)
                .on_press(Message::RefreshGames),
        )
        .into();
        layers.push(place_in_tab_bg([545.0, 335.0, 685.0, 375.0], tab_bg, size, join_btn));
        layers.push(place_in_tab_bg([705.0, 335.0, 845.0, 375.0], tab_bg, size, host_btn));
        layers.push(place_in_tab_bg([865.0, 335.0, 1005.0, 375.0], tab_bg, size, refresh_btn));

        // 2. Horizontal splitter bar (`y = 384..405`) with `Change Room` button + room label + up/down arrows
        layers.push(place_in_tab_bg(
            [9.0, 384.0, 1015.0, 405.0],
            tab_bg,
            size,
            SunkenFrame3D { thickness: 2.0, fill: None },
        ));
        let change_room_btn: Element<'a, Message, R> = self
            .screen
            .option_button(t.change_room.as_str(), sx, sy)
            .translucent(true)
            .single_line(true)
            .on_press(Message::OpenCreateRoomModal)
            .into();
        layers.push(place_in_tab_bg([14.0, 388.0, 138.0, 403.0], tab_bg, size, change_room_btn));
        layers.push(place_in_tab_bg(
            [144.0, 387.0, 975.0, 403.0],
            tab_bg,
            size,
            // the room label (RoomLabelCtrl.cfg: BoldFont)
            s.lobby_text(&t.disconnected, LobbyFontId::Bold, sy, Color::WHITE),
        ));
        let arrow_box = |glyph: &'static str| -> Element<'a, Message, R> {
            container(self.screen.label(glyph, LobbyFontId::Bold, sy, Color::from_rgb8(200, 200, 200)))
                .width(Length::Fill)
                .height(Length::Fill)
                .align_x(alignment::Horizontal::Center)
                .align_y(alignment::Vertical::Center)
                .style(|_| container::Style {
                    background: Some(Color::from_rgba(0.0, 0.0, 0.0, 0.75).into()),
                    border: Border { color: Color::from_rgb8(113, 111, 100), width: 1.0, radius: 0.0.into() },
                    ..Default::default()
                })
                .into()
        };
        layers.push(place_in_tab_bg([979.0, 387.0, 996.0, 403.0], tab_bg, size, arrow_box("^")));
        layers.push(place_in_tab_bg([996.0, 387.0, 1013.0, 403.0], tab_bg, size, arrow_box("v")));

        // 3. Bottom-left `ChatCtrl`: 2px sunken translucent log + bottom input bar & `Send` button
        layers.push(place_in_tab_bg(
            [9.0, 410.0, 758.0, 657.0],
            tab_bg,
            size,
            SunkenFrame3D { thickness: 2.0, fill: Some(skin::TRANSLUCENT_BG) },
        ));
        let mut lines = column![].spacing(2.0 * sy).width(Length::Fill);
        for entry in s.snapshot.filtered_chat() {
            let stamp = if entry.timestamp.is_empty() { String::new() } else { format!("[{}] ", entry.timestamp) };
            let line = row![
                self.screen.label(&stamp, LobbyFontId::Default, sy, TIMESTAMP_COLOR),
                self.screen.label(&t.chat_line(entry), LobbyFontId::Default, sy, entry.channel.color()),
            ]
            .align_y(alignment::Vertical::Center);
            lines = lines.push(line);
        }
        layers.push(place_in_tab_bg(
            [11.0, 412.0, 756.0, 655.0],
            tab_bg,
            size,
            container(scrollable(lines).width(Length::Fill).height(Length::Fill))
                .padding([4.0 * sy, 6.0 * sx])
                .width(Length::Fill)
                .height(Length::Fill),
        ));
        layers.push(place_in_tab_bg(
            [9.0, 662.0, 758.0, 687.0],
            tab_bg,
            size,
            SunkenFrame3D { thickness: 2.0, fill: Some(skin::TRANSLUCENT_BG) },
        ));
        let chat_edit = text_input("", &s.chat_input)
            .on_input(Message::ChatInputChanged)
            .on_submit(Message::SendChat)
            .size((11.5 * sy).max(9.0))
            .font(font_norm)
            .padding([2.0 * sy, 6.0 * sx])
            .style(|_, _| text_input::Style {
                background: iced_core::Background::Color(Color::TRANSPARENT),
                border: Border::default(),
                icon: Color::WHITE,
                placeholder: MUTED_TEXT,
                value: Color::WHITE,
                selection: Color::from_rgb8(49, 106, 197),
            });
        layers.push(place_in_tab_bg(
            [11.0, 664.0, 695.0, 685.0],
            tab_bg,
            size,
            ProbeWrap::new("won_chat_input", s.chat_input.clone(), chat_edit),
        ));
        let send_btn: Element<'a, Message, R> = ProbeWrap::new(
            "won_chat_send",
            t.send.clone(),
            self.screen
                .option_button(t.send.as_str(), sx, sy)
                .translucent(true)
                .single_line(true)
                .disabled(s.chat_input.trim().is_empty())
                .on_press(Message::SendChat),
        )
        .into();
        layers.push(place_in_tab_bg([696.0, 664.0, 756.0, 685.0], tab_bg, size, send_btn));

        // 4. Bottom-right `UserListTabCtrl`: `Users` / `Friends` tabs + `tab_border` + user list + `Whisper` / `Ignore`
        //    (measured at 1024 x 768: the tabs 29 tall, the border and the list under them)
        let friends_tab: Element<'a, Message, R> =
            self.screen.option_button(t.friends.as_str(), sx, sy).translucent(true).single_line(true).into();
        let users_tab: Element<'a, Message, R> =
            self.screen.option_button(t.users.as_str(), sx, sy).translucent(true).single_line(true).into();
        layers.push(place_in_tab_bg([848.0, 412.0, 929.0, 439.0], tab_bg, size, friends_tab));
        layers.push(place_in_tab_bg(
            [768.0, 438.0, 1015.0, 687.0],
            tab_bg,
            size,
            NineSlicePanel::new(won.tab_border.clone(), sx, sy),
        ));
        layers.push(place_in_tab_bg([768.0, 410.0, 847.0, 439.0], tab_bg, size, users_tab));

        layers.push(place_in_tab_bg(
            [773.0, 443.0, 1009.0, 648.0],
            tab_bg,
            size,
            SunkenFrame3D { thickness: 2.0, fill: Some(skin::TRANSLUCENT_BG) },
        ));
        let mut p_col = column![].spacing(2.0 * sy).width(Length::Fill);
        for (idx, p) in s.snapshot.players.iter().enumerate() {
            let selected = s.snapshot.selected_player == Some(idx);
            let p_row = row![container(self.screen.label(
                &p.name,
                if selected || p.is_local { LobbyFontId::Bold } else { LobbyFontId::Default },
                sy,
                Color::WHITE
            ))]
            .padding([3.0 * sy, 5.0 * sx]);
            let btn: Element<'a, Message, R> = button(p_row)
                .on_press(Message::SelectPlayer(idx))
                .width(Length::Fill)
                .padding(0)
                .style(row_button_style(selected, idx % 2 == 1))
                .into();
            p_col = p_col.push(btn);
        }
        layers.push(place_in_tab_bg(
            [775.0, 445.0, 1007.0, 646.0],
            tab_bg,
            size,
            scrollable(p_col).width(Length::Fill).height(Length::Fill),
        ));

        let has_remote_target = s.selected_player().is_some_and(|p| !p.is_local);
        let ignore_label = if s.selected_player().is_some_and(|p| p.is_ignored) { &t.unignore } else { &t.ignore };
        let whisper_btn: Element<'a, Message, R> = ProbeWrap::new(
            "won_player_whisper",
            t.whisper.clone(),
            self.screen
                .option_button(t.whisper.as_str(), sx, sy)
                .translucent(true)
                .disabled(!has_remote_target)
                .on_press_maybe(has_remote_target.then_some(Message::PrepareWhisperSelected)),
        )
        .into();
        let ignore_btn: Element<'a, Message, R> = ProbeWrap::new(
            "won_player_ignore",
            ignore_label.clone(),
            self.screen
                .option_button(ignore_label.as_str(), sx, sy)
                .translucent(true)
                .disabled(!has_remote_target)
                .on_press_maybe(has_remote_target.then_some(Message::ToggleIgnoreSelected)),
        )
        .into();
        layers.push(place_in_tab_bg([803.0, 653.0, 885.0, 681.0], tab_bg, size, whisper_btn));
        layers.push(place_in_tab_bg([890.0, 653.0, 978.0, 681.0], tab_bg, size, ignore_btn));

        self.push_active_lobby_modal(layers, size, sx, sy);
    }

    fn view_main_server_header<R: UiRenderer + 'static>(&self, sx: f32, sy: f32) -> Element<'a, Message, R> {
        let s = self.screen;
        let t = &s.snapshot.texts;
        let won = &s.assets.won;
        let lan = &won.layout.lan;
        let col_cell = |label: &'a str, w: Length, with_combo: bool| -> Element<'a, Message, R> {
            let hdr_bg = NineSlicePanel::new(won.header_button.frames[0].clone(), 1.0, 1.0);
            // the header button's text (DefaultFont) 12 in and 6 down, as on the LAN screen's list
            let hdr_lbl = container(s.lobby_text(label, LobbyFontId::Default, sy, Color::WHITE))
                .width(Length::Fill)
                .height(Length::Fill)
                .clip(true)
                .padding(iced_core::Padding {
                    left: (12.0 * sx).round(),
                    top: (6.0 * sy).round(),
                    ..iced_core::Padding::ZERO
                });
            let top_btn = container(Stack::new().push(hdr_bg).push(hdr_lbl))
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

        let cols = row![
            col_cell(t.icon_name.as_str(), Length::Fixed(lan.col_icon_w * sx), false),
            col_cell(t.skill.as_str(), Length::Fixed(lan.col_skill_w * sx), true),
            col_cell(t.game_name.as_str(), Length::Fill, true),
            col_cell(t.starting_epoch.as_str(), Length::Fixed(150.0 * sx), true),
            col_cell(t.map_type.as_str(), Length::Fixed(150.0 * sx), true),
            col_cell(t.players.as_str(), Length::Fixed(lan.col_players_w * sx), true),
            col_cell(t.ping.as_str(), Length::Fixed(lan.col_ping_w * sx), true),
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

    fn view_room_list<R: UiRenderer + 'static>(&self, sx: f32, sy: f32) -> Element<'a, Message, R> {
        let s = self.screen;
        let mut col = column![].spacing(2.0 * sy).width(Length::Fill);
        for (idx, room) in s.snapshot.rooms.iter().enumerate() {
            let selected = s.snapshot.selected_room == Some(idx);
            let label = if room.has_password { format!("* {}", room.name) } else { room.name.clone() };
            let r_row = row![
                container(self.screen.label(
                    &label,
                    if selected { LobbyFontId::Bold } else { LobbyFontId::Default },
                    sy,
                    Color::WHITE
                ))
                .width(Length::Fill),
                self.screen.label(&format!("{}", room.user_count), LobbyFontId::Default, sy, SUBHEADER_COLOR),
            ]
            .padding([3.0 * sy, 5.0 * sx])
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

        let create_btn: Element<'a, Message, R> = ProbeWrap::new(
            "won_room_create",
            s.snapshot.texts.create_room.clone(),
            self.screen
                .option_button(s.snapshot.texts.create_room.as_str(), sx, sy)
                .translucent(true)
                .on_press(Message::OpenCreateRoomModal),
        )
        .into();

        column![
            self.screen.label(&s.snapshot.texts.rooms_title, LobbyFontId::Bold, sy, LOGIN_TITLE_COLOR),
            Space::new().height(4.0 * sy),
            scrollable(col).width(Length::Fill).height(Length::Fill),
            Space::new().height(4.0 * sy),
            container(create_btn).width(Length::Fill).height(Length::Fixed(26.0 * sy)),
        ]
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
    }

    fn view_game_list<R: UiRenderer + 'static>(&self, sx: f32, sy: f32) -> Element<'a, Message, R> {
        let s = self.screen;
        let won = &s.assets.won;
        let t = &s.snapshot.texts;
        let visible = s.snapshot.filtered_games();
        let hdr_px = (11.0 * sy).round().clamp(8.5, 14.0);

        let filter_btn = |f: GameFilter, key: &'static str, label: &'a str| -> Element<'a, Message, R> {
            let active = s.snapshot.game_filter == f;
            ProbeWrap::new(
                key,
                label,
                self.screen
                    .option_button(label, sx, sy)
                    .translucent(true)
                    .active(active)
                    .on_press(Message::SetGameFilter(f)),
            )
            .into()
        };

        let filter_name = match s.snapshot.game_filter {
            GameFilter::All => &t.no_filter,
            GameFilter::OpenOnly => &t.open_filter,
        };
        let filter_inner =
            filter_name.strip_prefix('(').and_then(|inner| inner.strip_suffix(')')).unwrap_or(filter_name);
        let summary = ee_won_lobby::lobbystrings::fill(&t.list_summary, &[&visible.len().to_string(), filter_inner]);
        let title_bar = row![
            self.screen.label(&summary, LobbyFontId::Bold, sy, LOGIN_TITLE_COLOR),
            Space::new().width(Length::Fill),
            container(filter_btn(GameFilter::All, "won_filter_all", &t.no_filter))
                .width(Length::Fixed(84.0 * sx))
                .height(Length::Fixed(22.0 * sy)),
            Space::new().width(6.0 * sx),
            container(filter_btn(GameFilter::OpenOnly, "won_filter_open", &t.open_filter))
                .width(Length::Fixed(68.0 * sx))
                .height(Length::Fixed(22.0 * sy)),
        ]
        .align_y(alignment::Vertical::Center);

        let hdr_cell = |label: &'a str, portion: u16| -> Element<'a, Message, R> {
            container(WonButton::new(won.header_button.clone(), label, hdr_px, sx, sy))
                .width(Length::FillPortion(portion))
                .height(Length::Fixed(22.0 * sy))
                .into()
        };
        let header = row![
            hdr_cell(t.game_name.as_str(), 4),
            hdr_cell(t.players.as_str(), 2),
            hdr_cell(t.skill.as_str(), 2),
            hdr_cell(t.status_title.as_str(), 3),
            hdr_cell(t.ping.as_str(), 1),
        ]
        .width(Length::Fill);

        let mut rows_col = column![].spacing(2.0 * sy).width(Length::Fill);
        for (vis_idx, (orig_idx, game)) in visible.into_iter().enumerate() {
            let selected = s.snapshot.selected_game == Some(orig_idx);
            let name_lbl = if game.has_password { format!("* {}", game.name) } else { game.name.clone() };
            let r = row![
                container(self.screen.label(
                    &name_lbl,
                    if selected { LobbyFontId::Bold } else { LobbyFontId::Default },
                    sy,
                    Color::WHITE
                ))
                .width(Length::FillPortion(4)),
                container(self.screen.label(
                    &format!("{}/{}", game.players, game.max_players),
                    LobbyFontId::Default,
                    sy,
                    Color::WHITE
                ))
                .width(Length::FillPortion(2)),
                container(self.screen.label(t.skill_level(game.skill_level), LobbyFontId::Default, sy, MUTED_TEXT))
                    .width(Length::FillPortion(2)),
                container(self.screen.label(t.game_status(game.status), LobbyFontId::Bold, sy, game.status.color()))
                    .width(Length::FillPortion(3)),
                container(self.screen.label(&game.ping_ms.to_string(), LobbyFontId::Default, sy, MUTED_TEXT))
                    .width(Length::FillPortion(1)),
            ]
            .align_y(alignment::Vertical::Center)
            .padding([3.0 * sy, 6.0 * sx]);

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

        let can_join =
            s.snapshot.selected_game.and_then(|i| s.snapshot.games.get(i)).is_some_and(WonGameRow::is_joinable);
        let join_btn: Element<'a, Message, R> = ProbeWrap::new(
            "won_game_join",
            t.join_game.clone(),
            self.screen
                .option_button(t.join_game.as_str(), sx, sy)
                .translucent(true)
                .disabled(!can_join)
                .on_press_maybe(can_join.then_some(Message::JoinSelectedGame)),
        )
        .into();
        let host_btn: Element<'a, Message, R> = ProbeWrap::new(
            "won_game_host",
            t.host_game.clone(),
            self.screen.option_button(t.host_game.as_str(), sx, sy).translucent(true).on_press(Message::HostGame),
        )
        .into();
        let refresh_btn: Element<'a, Message, R> = ProbeWrap::new(
            "won_game_refresh",
            t.refresh.clone(),
            self.screen.option_button(t.refresh.as_str(), sx, sy).translucent(true).on_press(Message::RefreshGames),
        )
        .into();

        column![
            title_bar,
            Space::new().height(4.0 * sy),
            header,
            Space::new().height(2.0 * sy),
            scrollable(rows_col).width(Length::Fill).height(Length::Fill),
            Space::new().height(4.0 * sy),
            row![
                Space::new().width(Length::Fill),
                container(join_btn).width(Length::Fixed(128.0 * sx)).height(Length::Fixed(28.0 * sy)),
                Space::new().width(10.0 * sx),
                container(host_btn).width(Length::Fixed(128.0 * sx)).height(Length::Fixed(28.0 * sy)),
                Space::new().width(10.0 * sx),
                container(refresh_btn).width(Length::Fixed(128.0 * sx)).height(Length::Fixed(28.0 * sy)),
            ],
        ]
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
    }

    fn view_player_list<R: UiRenderer + 'static>(&self, sx: f32, sy: f32) -> Element<'a, Message, R> {
        let s = self.screen;
        let mut col = column![].spacing(2.0 * sy).width(Length::Fill);
        for (idx, p) in s.snapshot.players.iter().enumerate() {
            let selected = s.snapshot.selected_player == Some(idx);
            let badges = p.badges(&s.snapshot.texts);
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
            let p_row = row![container(self.screen.label(
                &label,
                if selected || p.is_local { LobbyFontId::Bold } else { LobbyFontId::Default },
                sy,
                name_color
            ))]
            .padding([3.0 * sy, 5.0 * sx]);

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

        let has_remote_target = s.selected_player().is_some_and(|p| !p.is_local);
        let t = &s.snapshot.texts;
        let ignore_label = if s.selected_player().is_some_and(|p| p.is_ignored) { &t.unignore } else { &t.ignore };
        let opt_btn = |key: &'static str, label: &'a str, msg: Option<Message>| -> Element<'a, Message, R> {
            ProbeWrap::new(
                key,
                label,
                self.screen.option_button(label, sx, sy).translucent(true).disabled(msg.is_none()).on_press_maybe(msg),
            )
            .into()
        };

        let whisper_btn = opt_btn(
            "won_player_whisper",
            t.whisper.as_str(),
            has_remote_target.then_some(Message::PrepareWhisperSelected),
        );
        let friend_btn = opt_btn(
            "won_player_friend",
            t.add_friend.as_str(),
            has_remote_target.then_some(Message::AddSelectedFriend),
        );
        let ignore_btn = opt_btn(
            "won_player_ignore",
            ignore_label.as_str(),
            has_remote_target.then_some(Message::ToggleIgnoreSelected),
        );
        let bad_users_btn = opt_btn("won_player_bad_users", t.bad_users_title.as_str(), Some(Message::OpenBadUserList));

        let mut action_rows = column![
            row![
                container(whisper_btn).width(Length::Fill).height(Length::Fixed(22.0 * sy)),
                Space::new().width(4.0 * sx),
                container(friend_btn).width(Length::Fill).height(Length::Fixed(22.0 * sy)),
            ],
            Space::new().height(3.0 * sy),
            row![
                container(ignore_btn).width(Length::Fill).height(Length::Fixed(22.0 * sy)),
                Space::new().width(4.0 * sx),
                container(bad_users_btn).width(Length::Fill).height(Length::Fixed(22.0 * sy)),
            ],
        ];

        if s.snapshot.is_moderator {
            let admin_btn = opt_btn(
                "won_player_admin",
                t.options.as_str(),
                has_remote_target.then_some(Message::OpenAdminActionModal),
            );
            action_rows = action_rows
                .push(Space::new().height(3.0 * sy))
                .push(container(admin_btn).width(Length::Fill).height(Length::Fixed(22.0 * sy)));
        }

        column![
            self.screen.label(
                &format!("{} ({})", t.users, s.snapshot.players.len()),
                LobbyFontId::Bold,
                sy,
                LOGIN_TITLE_COLOR
            ),
            Space::new().height(4.0 * sy),
            scrollable(col).width(Length::Fill).height(Length::Fill),
            Space::new().height(4.0 * sy),
            action_rows,
        ]
        .width(Length::Fill)
        .height(Length::Fill)
        .into()
    }

    fn view_chat_panel<R: UiRenderer + 'static>(&self, sx: f32, sy: f32, font_norm: Font) -> Element<'a, Message, R> {
        let s = self.screen;
        let t = &s.snapshot.texts;
        let chan_btn = |ch: Option<ChatChannel>, key: &'static str| -> Element<'a, Message, R> {
            let active = s.snapshot.chat_filter == ch;
            let label = t.channel(ch);
            ProbeWrap::new(
                key,
                label,
                self.screen
                    .option_button(label, sx, sy)
                    .translucent(true)
                    .active(active)
                    .on_press(Message::SetChatFilter(ch)),
            )
            .into()
        };

        let header = row![
            container(chan_btn(None, "won_chat_all")).width(Length::Fixed(96.0 * sx)).height(Length::Fixed(22.0 * sy)),
            Space::new().width(4.0 * sx),
            container(chan_btn(Some(ChatChannel::Room), "won_chat_room"))
                .width(Length::Fixed(62.0 * sx))
                .height(Length::Fixed(22.0 * sy)),
            Space::new().width(4.0 * sx),
            container(chan_btn(Some(ChatChannel::Whisper), "won_chat_whisper"))
                .width(Length::Fixed(78.0 * sx))
                .height(Length::Fixed(22.0 * sy)),
            Space::new().width(4.0 * sx),
            container(chan_btn(Some(ChatChannel::System), "won_chat_system"))
                .width(Length::Fixed(68.0 * sx))
                .height(Length::Fixed(22.0 * sy)),
        ]
        .align_y(alignment::Vertical::Center);

        let mut lines = column![].spacing(2.0 * sy).width(Length::Fill);
        for entry in s.snapshot.filtered_chat() {
            let stamp = if entry.timestamp.is_empty() { String::new() } else { format!("[{}] ", entry.timestamp) };
            let line = row![
                self.screen.label(&stamp, LobbyFontId::Default, sy, TIMESTAMP_COLOR),
                self.screen.label(&t.chat_line(entry), LobbyFontId::Default, sy, entry.channel.color()),
            ]
            .align_y(alignment::Vertical::Center);
            lines = lines.push(line);
        }

        let log_box: Element<'a, Message, R> = Stack::with_children(vec![
            Element::from(SunkenFrame3D { thickness: 1.0, fill: None }),
            container(scrollable(lines).width(Length::Fill).height(Length::Fill))
                .padding([4.0 * sy, 6.0 * sx])
                .width(Length::Fill)
                .height(Length::Fill)
                .into(),
        ])
        .width(Length::Fill)
        .height(Length::Fill)
        .into();

        let chat_edit = text_input("", &s.chat_input)
            .on_input(Message::ChatInputChanged)
            .on_submit(Message::SendChat)
            .size((11.5 * sy).max(9.0))
            .font(font_norm)
            .padding([4.0 * sy, 6.0 * sx])
            .style(input_style);
        let chat_edit_probed: Element<'a, Message, R> =
            ProbeWrap::new("won_chat_input", s.chat_input.clone(), chat_edit).into();
        let send_btn: Element<'a, Message, R> = ProbeWrap::new(
            "won_chat_send",
            t.send.clone(),
            self.screen.option_button(t.send.as_str(), sx, sy).translucent(true).on_press(Message::SendChat),
        )
        .into();

        column![
            header,
            Space::new().height(4.0 * sy),
            log_box,
            Space::new().height(4.0 * sy),
            row![
                container(chat_edit_probed).width(Length::Fill).height(Length::Fixed(24.0 * sy)),
                Space::new().width(6.0 * sx),
                container(send_btn).width(Length::Fixed(76.0 * sx)).height(Length::Fixed(24.0 * sy)),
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
        let won = &s.assets.won;
        let modal_rect = won.layout.internet.lobby_modal;
        let f = &s.create_room_form;
        let t = &s.snapshot.texts;
        let font_norm = theme::sans(iced_core::font::Weight::Normal);

        layers.push(modal_backdrop());
        layers.push(place_design(modal_rect, size, NineSlicePanel::new(won.dialog_back.clone(), sx, sy)));

        let close_x: Element<'a, Message, R> =
            WonSpriteButton::new(won.close_button.clone(), Some(Message::CancelLobbyModal)).into();

        let name_in = text_input("", &f.name)
            .on_input(Message::CreateRoomNameChanged)
            .on_submit(Message::ConfirmCreateRoom)
            .size((12.0 * sy).max(9.0))
            .font(font_norm)
            .padding([4.0 * sy, 6.0 * sx])
            .style(input_style);
        let name_probed: Element<'a, Message, R> =
            ProbeWrap::new("won_create_room_name", f.name.clone(), name_in).into();

        let pw_toggle: Element<'a, Message, R> = ProbeWrap::new(
            "won_create_room_pw_toggle",
            t.password_protect.clone(),
            WonCheck::new(
                won.checkbox.clone(),
                f.password_protected,
                t.password_protect.as_str(),
                (12.0 * sy).max(9.0),
                sx,
                sy,
            )
            .lobby_font(&s.fonts, s.assets.fonts.get(LobbyFontId::Default), sy)
            .on_press_maybe(Some(Message::ToggleCreateRoomPassword)),
        )
        .into();

        let pw_in = text_input("", &f.password)
            .secure(true)
            .on_input(Message::CreateRoomPasswordChanged)
            .on_submit(Message::ConfirmCreateRoom)
            .size((12.0 * sy).max(9.0))
            .font(font_norm)
            .padding([4.0 * sy, 6.0 * sx])
            .style(input_style);
        let pw_probed: Element<'a, Message, R> =
            ProbeWrap::new("won_create_room_pw", "*".repeat(f.password.len()), pw_in).into();

        let error_line: Element<'a, Message, R> = match f.error {
            Some(e) => self.screen.label(t.error(e), LobbyFontId::Bold, sy, ERROR_RED),
            None => Space::new().height(14.0 * sy).into(),
        };

        let confirm_btn: Element<'a, Message, R> = ProbeWrap::new(
            "won_create_room_confirm",
            t.create.clone(),
            self.screen.option_button(t.create.as_str(), sx, sy).translucent(true).on_press(Message::ConfirmCreateRoom),
        )
        .into();
        let cancel_btn: Element<'a, Message, R> = ProbeWrap::new(
            "won_create_room_cancel",
            t.cancel.clone(),
            self.screen.option_button(t.cancel.as_str(), sx, sy).translucent(true).on_press(Message::CancelLobbyModal),
        )
        .into();

        let body = column![
            row![
                container(self.screen.label(&t.create_room_title, LobbyFontId::Bold, sy, LOGIN_TITLE_COLOR))
                    .width(Length::Fill),
                container(close_x).width(Length::Fixed(20.0 * sx)).height(Length::Fixed(20.0 * sy)),
            ]
            .align_y(alignment::Vertical::Center),
            Space::new().height(4.0 * sy),
            container(Element::from(EtchedSeparator)).width(Length::Fill).height(Length::Fixed(2.0)),
            Space::new().height(12.0 * sy),
            self.screen.label(&t.room_name, LobbyFontId::Bold, sy, Color::WHITE),
            Space::new().height(4.0 * sy),
            container(name_probed).width(Length::Fill).height(Length::Fixed(26.0 * sy)),
            Space::new().height(10.0 * sy),
            container(pw_toggle).height(Length::Fixed(22.0 * sy)),
            Space::new().height(6.0 * sy),
            container(pw_probed).width(Length::Fill).height(Length::Fixed(26.0 * sy)),
            Space::new().height(8.0 * sy),
            error_line,
            Space::new().height(Length::Fill),
            row![
                Space::new().width(Length::Fill),
                container(confirm_btn).width(Length::Fixed(124.0 * sx)).height(Length::Fixed(30.0 * sy)),
                Space::new().width(14.0 * sx),
                container(cancel_btn).width(Length::Fixed(124.0 * sx)).height(Length::Fixed(30.0 * sy)),
                Space::new().width(Length::Fill),
            ],
        ]
        .padding([16.0 * sy, 28.0 * sx])
        .width(Length::Fill)
        .height(Length::Fill);

        layers.push(place_design(modal_rect, size, body));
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
        let won = &s.assets.won;
        let modal_rect = won.layout.internet.lobby_modal;
        let f = &s.admin_form;
        let t = &s.snapshot.texts;
        let font_norm = theme::sans(iced_core::font::Weight::Normal);

        layers.push(modal_backdrop());
        layers.push(place_design(modal_rect, size, NineSlicePanel::new(won.dialog_back.clone(), sx, sy)));

        let close_x: Element<'a, Message, R> =
            WonSpriteButton::new(won.close_button.clone(), Some(Message::CancelLobbyModal)).into();

        let mut kind_row = row![].spacing(4.0 * sx);
        for (i, kind) in AdminActionKind::ALL.into_iter().enumerate() {
            let active = f.kind == kind;
            let key = match i {
                0 => "won_admin_warn",
                1 => "won_admin_mute",
                2 => "won_admin_unmute",
                3 => "won_admin_kick",
                _ => "won_admin_ban",
            };
            let label = t.admin_kind(kind);
            kind_row = kind_row.push(
                container(ProbeWrap::new(
                    key,
                    label,
                    self.screen
                        .option_button(label, sx, sy)
                        .translucent(true)
                        .active(active)
                        .on_press(Message::SelectAdminActionKind(kind)),
                ))
                .width(Length::Fill)
                .height(Length::Fixed(26.0 * sy)),
            );
        }

        let dur_str = f.duration_mins.to_string();
        let dur_in = text_input("", &dur_str)
            .on_input(Message::AdminDurationChanged)
            .size((12.0 * sy).max(9.0))
            .font(font_norm)
            .padding([4.0 * sy, 6.0 * sx])
            .style(input_style);
        let comment_in = text_input("", &f.comment)
            .on_input(Message::AdminCommentChanged)
            .size((12.0 * sy).max(9.0))
            .font(font_norm)
            .padding([4.0 * sy, 6.0 * sx])
            .style(input_style);

        let ok_btn: Element<'a, Message, R> = ProbeWrap::new(
            "won_admin_confirm",
            t.ok.clone(),
            self.screen.option_button(t.ok.as_str(), sx, sy).translucent(true).on_press(Message::ConfirmAdminAction),
        )
        .into();
        let cancel_btn: Element<'a, Message, R> = ProbeWrap::new(
            "won_admin_cancel",
            t.cancel.clone(),
            self.screen.option_button(t.cancel.as_str(), sx, sy).translucent(true).on_press(Message::CancelLobbyModal),
        )
        .into();

        let body = column![
            row![
                container(self.screen.label(
                    &format!("{}: {target_name}", t.admin_kind(f.kind)),
                    LobbyFontId::Bold,
                    sy,
                    LOGIN_TITLE_COLOR
                ))
                .width(Length::Fill),
                container(close_x).width(Length::Fixed(20.0 * sx)).height(Length::Fixed(20.0 * sy)),
            ]
            .align_y(alignment::Vertical::Center),
            Space::new().height(4.0 * sy),
            container(Element::from(EtchedSeparator)).width(Length::Fill).height(Length::Fixed(2.0)),
            Space::new().height(10.0 * sy),
            kind_row,
            Space::new().height(10.0 * sy),
            self.screen.label(&format!("{} ({})", t.duration, t.minutes), LobbyFontId::Bold, sy, Color::WHITE),
            Space::new().height(4.0 * sy),
            container(dur_in).width(Length::Fixed(120.0 * sx)).height(Length::Fixed(26.0 * sy)),
            Space::new().height(10.0 * sy),
            self.screen.label(&t.explanation, LobbyFontId::Bold, sy, Color::WHITE),
            Space::new().height(4.0 * sy),
            container(comment_in).width(Length::Fill).height(Length::Fixed(26.0 * sy)),
            Space::new().height(Length::Fill),
            row![
                Space::new().width(Length::Fill),
                container(ok_btn).width(Length::Fixed(124.0 * sx)).height(Length::Fixed(30.0 * sy)),
                Space::new().width(14.0 * sx),
                container(cancel_btn).width(Length::Fixed(124.0 * sx)).height(Length::Fixed(30.0 * sy)),
                Space::new().width(Length::Fill),
            ],
        ]
        .padding([16.0 * sy, 28.0 * sx])
        .width(Length::Fill)
        .height(Length::Fill);

        layers.push(place_design(modal_rect, size, body));
    }

    fn push_bad_user_modal<R: UiRenderer + 'static>(
        &self,
        layers: &mut Vec<Element<'a, Message, R>>,
        size: Size,
        sx: f32,
        sy: f32,
    ) {
        let s = self.screen;
        let won = &s.assets.won;
        let modal_rect = won.layout.internet.lobby_modal;

        layers.push(modal_backdrop());
        layers.push(place_design(modal_rect, size, NineSlicePanel::new(won.dialog_back.clone(), sx, sy)));

        let close_x: Element<'a, Message, R> =
            WonSpriteButton::new(won.close_button.clone(), Some(Message::CancelLobbyModal)).into();

        let t = &s.snapshot.texts;
        let mut list = column![].spacing(4.0 * sy).width(Length::Fill);
        for b in &s.snapshot.bad_users {
            let kind = [(b.is_banned, &t.ban), (b.is_muted, &t.mute)]
                .into_iter()
                .filter(|(on, _)| *on)
                .map(|(_, name)| name.as_str())
                .collect::<Vec<_>>()
                .join(", ");
            let time = ee_won_lobby::lobbystrings::fill(&t.x_minutes, &[&b.remaining_mins.to_string()]);
            let remove_btn: Element<'a, Message, R> = ProbeWrap::new(
                "won_bad_user_remove",
                t.remove.clone(),
                self.screen
                    .option_button(t.remove.as_str(), sx, sy)
                    .translucent(true)
                    .on_press(Message::RemoveBadUser(b.name.clone())),
            )
            .into();
            list = list.push(
                row![
                    container(self.screen.label(
                        &format!("{} ({kind}, {time}) - {}", b.name, b.reason),
                        LobbyFontId::Default,
                        sy,
                        Color::WHITE
                    ))
                    .width(Length::Fill),
                    container(remove_btn).width(Length::Fixed(76.0 * sx)).height(Length::Fixed(22.0 * sy)),
                ]
                .align_y(alignment::Vertical::Center),
            );
        }

        let close_btn: Element<'a, Message, R> = ProbeWrap::new(
            "won_bad_users_close",
            t.close.clone(),
            self.screen.option_button(t.close.as_str(), sx, sy).translucent(true).on_press(Message::CancelLobbyModal),
        )
        .into();

        let list_box: Element<'a, Message, R> = Stack::with_children(vec![
            Element::from(SunkenFrame3D { thickness: 1.0, fill: Some(INPUT_BG) }),
            container(scrollable(list).width(Length::Fill).height(Length::Fill))
                .padding([6.0 * sy, 8.0 * sx])
                .width(Length::Fill)
                .height(Length::Fill)
                .into(),
        ])
        .width(Length::Fill)
        .height(Length::Fill)
        .into();

        let body = column![
            row![
                container(self.screen.label(&t.bad_users_title, LobbyFontId::Bold, sy, LOGIN_TITLE_COLOR))
                    .width(Length::Fill),
                container(close_x).width(Length::Fixed(20.0 * sx)).height(Length::Fixed(20.0 * sy)),
            ]
            .align_y(alignment::Vertical::Center),
            Space::new().height(4.0 * sy),
            container(Element::from(EtchedSeparator)).width(Length::Fill).height(Length::Fixed(2.0)),
            Space::new().height(10.0 * sy),
            list_box,
            Space::new().height(12.0 * sy),
            row![
                Space::new().width(Length::Fill),
                container(close_btn).width(Length::Fixed(124.0 * sx)).height(Length::Fixed(30.0 * sy)),
                Space::new().width(Length::Fill),
            ],
        ]
        .padding([16.0 * sy, 28.0 * sx])
        .width(Length::Fill)
        .height(Length::Fill);

        layers.push(place_design(modal_rect, size, body));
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

fn transparent_input_style(_theme: &iced_core::Theme, _status: text_input::Status) -> text_input::Style {
    text_input::Style {
        background: Color::TRANSPARENT.into(),
        border: Border::default(),
        icon: Color::WHITE,
        placeholder: MUTED_TEXT,
        value: Color::WHITE,
        selection: ROW_SELECTED_BG,
    }
}

#[cfg(test)]
#[path = "won_internet_tests.rs"]
mod tests;
