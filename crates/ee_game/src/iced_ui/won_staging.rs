//! The EE multiplayer game room (staging) in iced (Phase 2.4d, `docs/progress/iced-migration-plan.md`):
//! - **The eight player slots (+ observers when the lobby has them)**: the host sets an empty slot open, to a
//!   computer player or closed (`PlayerOptionsCtrl.UserNameCombo*`), and each player's team and colour (the lobby's
//!   palette, unique per slot); ready marks; the host's kick and ban.
//! - **The game's options** (the host edits them, the others read them): the game type and its file, the map type
//!   (the game's random map generators), map size, starting and ending epoch, resources, game variant, difficulty,
//!   game speed, the unit limit, and the rule flags (reveal map, lock teams, lock speed, custom civilizations).
//! - **The game file's transfer** (a scenario or a saved game): each player's percentage.
//! - **The game room's chat, Ready (the others), Start Game and Leave / Dissolve Game.**
//!
//! Every text is the lobby's, by the old GUI's ids (`ee_won_lobby::lobbystrings`: [`Texts`]); the lists the
//! game's option values index are `GameOptionsCtrl`'s, the map types and colours come from the game. A pure-Rust
//! state machine over [`WonStagingHost`] with zero `unsafe`, wired in `iced_ui/mod.rs`.

use super::won::chat::{parse_chat_commands, with_history, ChatInput, ParsedChat, Recall};
use ee_iced::{Element, ProbeWrap, UiRenderer};
use ee_won_lobby::lanview::{GameWhisper, InternetTab, JoinRequest, LanTab, StagingBrowser, WhisperTarget};
use iced_core::{alignment, Border, Color, Font, Length, Size};
use iced_widget::{button, column, container, scrollable, text, text_input, Space};

use super::theme::{self, DESIGN};
use super::toolkit_text::FontCache;
use super::won::fonts::{self as won_fonts, LobbyFontId, LobbyFonts};
use super::won::skin::{
    self, place_design, NineSlicePanel, SunkenFrame3D, WonButton, WonCheck, WonCombo, WonSkinAssets,
};

/// Synthetic form ID for the iced WON/Multiplayer Staging Room screen.
pub const FORM_WON_STAGING: u32 = 0xEE00_24D0;

/// Number of playable slots in Empire Earth multiplayer (`EELobbyGame::mSlots[8]`).
pub const MAX_PLAYER_SLOTS: usize = 8;
/// Number of dedicated observer slots shown below the player matrix (when the lobby reports any).
pub const MAX_OBSERVER_SLOTS: usize = 2;
/// Unit limit choices in `EELobbyGameOptionsCtrl` (`50..=1200` in steps of 50).
pub const UNIT_LIMIT_STEP: u32 = 50;
pub const UNIT_LIMIT_COUNT: usize = 24;
/// Number of Wonders choices (`WondersOff`, `"1"`..=`"6"`).
pub const WONDERS_COUNT: usize = 7;

/// Unit limit option labels (`"50"`, `"100"`, ..., `"1200"`).
pub fn unit_limit_options() -> Vec<String> {
    (1..=UNIT_LIMIT_COUNT).map(|i| (i as u32 * UNIT_LIMIT_STEP).to_string()).collect()
}

/// Index into [`unit_limit_options`] for a raw unit limit (`0` or out of range clamps to `0..UNIT_LIMIT_COUNT`).
pub fn unit_limit_index(limit: u32) -> usize {
    (limit / UNIT_LIMIT_STEP).saturating_sub(1).min((UNIT_LIMIT_COUNT - 1) as u32) as usize
}

/// Raw unit limit for an index into [`unit_limit_options`].
pub fn unit_limit_from_index(idx: usize) -> u32 {
    ((idx.min(UNIT_LIMIT_COUNT - 1) + 1) as u32) * UNIT_LIMIT_STEP
}

const USER_KEYS: [&str; MAX_PLAYER_SLOTS + MAX_OBSERVER_SLOTS] = [
    "ws_user_0",
    "ws_user_1",
    "ws_user_2",
    "ws_user_3",
    "ws_user_4",
    "ws_user_5",
    "ws_user_6",
    "ws_user_7",
    "ws_user_8",
    "ws_user_9",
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

const SLOT_OBSERVE_KEYS: [&str; MAX_PLAYER_SLOTS] = [
    "ws_slot_observe_0",
    "ws_slot_observe_1",
    "ws_slot_observe_2",
    "ws_slot_observe_3",
    "ws_slot_observe_4",
    "ws_slot_observe_5",
    "ws_slot_observe_6",
    "ws_slot_observe_7",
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

const SLOT_CITIZENS_KEYS: [&str; MAX_PLAYER_SLOTS] = [
    "ws_slot_citizens_0",
    "ws_slot_citizens_1",
    "ws_slot_citizens_2",
    "ws_slot_citizens_3",
    "ws_slot_citizens_4",
    "ws_slot_citizens_5",
    "ws_slot_citizens_6",
    "ws_slot_citizens_7",
];

const OBS_KIND_KEYS: [&str; MAX_OBSERVER_SLOTS] = ["ws_obs_kind_0", "ws_obs_kind_1"];
const OBS_KICK_KEYS: [&str; MAX_OBSERVER_SLOTS] = ["ws_obs_kick_0", "ws_obs_kick_1"];
const OBS_BAN_KEYS: [&str; MAX_OBSERVER_SLOTS] = ["ws_obs_ban_0", "ws_obs_ban_1"];
const OBS_READY_KEYS: [&str; MAX_OBSERVER_SLOTS] = ["ws_obs_ready_0", "ws_obs_ready_1"];

/// Bottom tab of the staging room (`GameStagingCtrl.cfg`'s `BottomTabCtrl`).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum StagingTab {
    #[default]
    GameOptions,
    TeamChat,
}

impl StagingTab {
    pub const fn from_index(idx: u8) -> Self {
        match idx {
            1 => StagingTab::TeamChat,
            _ => StagingTab::GameOptions,
        }
    }

    pub const fn index(self) -> u8 {
        match self {
            StagingTab::GameOptions => 0,
            StagingTab::TeamChat => 1,
        }
    }
}

/// Design-space (`1024x768`) rectangles for the staging room's `Team Chat` tab and inactive/active tab states.
const BOTTOM_TAB_0_INACTIVE: [f32; 4] = [16.0, 361.0, 141.0, 387.0];
const BOTTOM_TAB_1_ACTIVE: [f32; 4] = [139.0, 359.0, 238.0, 388.0];
const TEAM_CHAT_LOG: [f32; 4] = [19.0, 392.0, 1005.0, 647.0];
const TEAM_CHAT_INPUT_BOX: [f32; 4] = [19.0, 652.0, 1005.0, 677.0];
const TEAM_CHAT_INPUT: [f32; 4] = [21.0, 654.0, 941.0, 675.0];
const TEAM_CHAT_SEND: [f32; 4] = [942.0, 654.0, 1003.0, 676.0];
const ENTERING_CHAT_COLOR: Color = Color::from_rgb8(0x99, 0x99, 0x99);

/// Palette constants matching WON Lobby's staging room (`_LobbySkin.cfg`).
const MUTED_TEXT: Color = skin::TEXT_DISABLED;
const SYSTEM_CHAT_COLOR: Color = Color::from_rgb8(0xAA, 0xAA, 0xFF);
const STATUS_GOOD_COLOR: Color = Color::from_rgb8(110, 225, 130);
const STATUS_WARN_COLOR: Color = Color::from_rgb8(235, 180, 65);
const STATUS_BAD_COLOR: Color = Color::from_rgb8(230, 95, 95);
const ROW_SELECTED_BG: Color = skin::HILIGHT_BG;

/// The lobby's texts the screen shows, from its resource files (`ee_won_lobby::lobbystrings`, the old GUI's ids:
/// `resource.name`). The numbered lists are the ones the game's option values index (`GameOptionsCtrl`: "keep these
/// numbered options in this order because they are looked up by id").
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Texts {
    /// `GameOptionsCtrl.GameType1..`: Random Map, Saved Game, Scenario (option 0's values)
    pub game_types: Vec<String>,
    /// `GameOptionsCtrl.MapSize1..`
    pub map_sizes: Vec<String>,
    /// `GameOptionsCtrl.Epoch1..`
    pub epochs: Vec<String>,
    /// `GameOptionsCtrl.Resources1..`
    pub resources: Vec<String>,
    /// `GameOptionsCtrl.GameVariant1..`
    pub variants: Vec<String>,
    /// `GameOptionsCtrl.Difficulty1..`
    pub difficulties: Vec<String>,
    /// `GameOptionsCtrl.GameSpeed1..`
    pub speeds: Vec<String>,
    /// `GameOptionsCtrl.GameType`, `.MapType`, `.MapSize`, `.StartingEpoch`, `.EndingEpoch`, `.Resources`,
    /// `.GameVariant`, `.DifficultyLevel`, `.GameSpeed`, `.GameUnitLimit`
    pub game_type: String,
    pub map_type: String,
    pub map_size: String,
    pub starting_epoch: String,
    pub ending_epoch: String,
    pub resources_label: String,
    pub game_variant: String,
    pub difficulty: String,
    pub game_speed: String,
    pub unit_limit: String,
    /// `GameOptionsCtrl.NumberOfWonders`, `.WondersOff`
    pub wonders_label: String,
    pub wonders_off: String,
    /// `GameOptionsCtrl.RevealMap`, `.LockTeams`, `.LockSpeed`, `.UseCustomCivs`, `.VictoryAllowed`
    pub reveal_map: String,
    pub lock_teams: String,
    pub lock_speed: String,
    pub custom_civs: String,
    pub victory_allowed: String,
    /// `LobbyGlobal.Lan`, `.DirectConnect`, `.Game`, `.Options`, `.Help`, `RootScreen.Logout`
    pub lan_tab: String,
    pub quick_play_tab: String,
    pub lobby_tab: String,
    pub news_tab: String,
    pub direct_connect_tab: String,
    pub game_tab: String,
    pub options_tab: String,
    pub help_tab: String,
    pub logout: String,
    /// `GameStagingCtrl.Game`, `.GameOptions`, `.LobbyChat`, `.TeamChat`
    pub game_prefix: String,
    pub game_options: String,
    pub lobby_chat: String,
    pub team_chat: String,
    /// `ChatCtrl.NormalChat` ("<l1>: <c1><s1>"): a line in a chat room (the team's room too: its lines need no
    /// "(Team)", which `.TeamChat` puts on a team line shown in another room)
    pub normal_chat_line: String,
    pub emote: String,
    /// `GameStagingCtrl.Ready`, `.NotReady`, `.StartGame`, `.LeaveGame`, `.DissolveGame`
    pub ready: String,
    pub not_ready: String,
    pub start_game: String,
    pub leave_game: String,
    pub dissolve_game: String,
    /// `PlayerOptionsCtrl.PlayersHeading`, `.TeamHeading`, `.CitizensHeading`
    pub players_heading: String,
    pub team_heading: String,
    pub citizens_heading: String,
    /// `PlayerOptionsCtrl.SlotOpen`, `.SlotComputer`, `.SlotClosed`, `.Observe`
    pub slot_open: String,
    pub slot_computer: String,
    pub slot_closed: String,
    pub observe: String,
    /// `PlayerOptionsCtrl.TransferPercent` ("<s1>%")
    pub transfer_percent: String,
    /// `GameUserListCtrl.Kick`, `.Ban`
    pub kick: String,
    pub ban: String,
    /// `ChatCtrl.PlayerKicked`, `.PlayerBanned` (with the chat's markup: `<l1>` the player, `<cN>` colours)
    pub player_kicked: String,
    pub player_banned: String,
    /// `ChatCtrl.Send`
    pub send: String,
    pub ask_to_join: String,
    pub ask_to_join_expl: String,
    pub whisper_commands: String,
    pub reply_commands: String,
    pub clear_commands: String,
    pub you_whisper: String,
    pub whispers_to_you: String,
    pub accept: String,
    pub reject: String,
    /// `ChatCtrl.EnteringRoom` (`"<c9>Entering <c8><s1>"`)
    pub entering_room: String,
    /// `EELobbyGame.EveryoneOnSameTeam`
    pub everyone_on_same_team: String,
    /// `LobbyGlobal.Cancel`
    pub cancel: String,
}

impl Texts {
    /// The texts from a lookup by resource and name (`None`: no such text; it shows its id).
    pub fn read(lookup: impl Fn(&str, &str) -> Option<String>) -> Texts {
        let get = |r: &str, n: &str| lookup(r, n).unwrap_or_else(|| format!("{r}.{n}"));
        let options_lookup =
            |prefix: &str| (1..).map_while(|n| lookup("GameOptionsCtrl", &format!("{prefix}{n}"))).collect();
        Texts {
            game_types: options_lookup("GameType"),
            map_sizes: options_lookup("MapSize"),
            epochs: options_lookup("Epoch"),
            resources: options_lookup("Resources"),
            variants: options_lookup("GameVariant"),
            difficulties: options_lookup("Difficulty"),
            speeds: options_lookup("GameSpeed"),
            game_type: get("GameOptionsCtrl", "GameType"),
            map_type: get("GameOptionsCtrl", "MapType"),
            map_size: get("GameOptionsCtrl", "MapSize"),
            starting_epoch: get("GameOptionsCtrl", "StartingEpoch"),
            ending_epoch: get("GameOptionsCtrl", "EndingEpoch"),
            resources_label: get("GameOptionsCtrl", "Resources"),
            game_variant: get("GameOptionsCtrl", "GameVariant"),
            difficulty: get("GameOptionsCtrl", "DifficultyLevel"),
            game_speed: get("GameOptionsCtrl", "GameSpeed"),
            unit_limit: get("GameOptionsCtrl", "GameUnitLimit"),
            wonders_label: get("GameOptionsCtrl", "NumberOfWonders"),
            wonders_off: get("GameOptionsCtrl", "WondersOff"),
            reveal_map: get("GameOptionsCtrl", "RevealMap"),
            lock_teams: get("GameOptionsCtrl", "LockTeams"),
            lock_speed: get("GameOptionsCtrl", "LockSpeed"),
            custom_civs: get("GameOptionsCtrl", "UseCustomCivs"),
            victory_allowed: get("GameOptionsCtrl", "VictoryAllowed"),
            quick_play_tab: get("LobbyGlobal", "QuickPlay"),
            lobby_tab: get("LobbyGlobal", "Lobby"),
            news_tab: get("LobbyGlobal", "News"),
            lan_tab: get("LobbyGlobal", "Lan"),
            direct_connect_tab: get("LobbyGlobal", "DirectConnect"),
            game_tab: get("LobbyGlobal", "Game"),
            options_tab: get("LobbyGlobal", "Options"),
            help_tab: get("LobbyGlobal", "Help"),
            logout: get("RootScreen", "Logout"),
            game_prefix: get("LobbyGlobal", "Game"),
            game_options: get("GameStagingCtrl", "GameOptions"),
            lobby_chat: get("GameStagingCtrl", "LobbyChat"),
            team_chat: get("GameStagingCtrl", "TeamChat"),
            normal_chat_line: get("ChatCtrl", "NormalChat"),
            emote: get("ChatCtrl", "Emote"),
            ready: get("GameStagingCtrl", "Ready"),
            not_ready: get("GameStagingCtrl", "NotReady"),
            start_game: get("GameStagingCtrl", "StartGame"),
            leave_game: get("GameStagingCtrl", "LeaveGame"),
            dissolve_game: get("GameStagingCtrl", "DissolveGame"),
            players_heading: get("PlayerOptionsCtrl", "PlayersHeading"),
            team_heading: get("PlayerOptionsCtrl", "TeamHeading"),
            citizens_heading: get("PlayerOptionsCtrl", "CitizensHeading"),
            slot_open: get("PlayerOptionsCtrl", "SlotOpen"),
            slot_computer: get("PlayerOptionsCtrl", "SlotComputer"),
            slot_closed: get("PlayerOptionsCtrl", "SlotClosed"),
            observe: get("PlayerOptionsCtrl", "Observe"),
            transfer_percent: get("PlayerOptionsCtrl", "TransferPercent"),
            kick: get("GameUserListCtrl", "Kick"),
            ban: get("GameUserListCtrl", "Ban"),
            player_kicked: get("ChatCtrl", "PlayerKicked"),
            player_banned: get("ChatCtrl", "PlayerBanned"),
            send: get("ChatCtrl", "Send"),
            ask_to_join: get("ChatCtrl", "SomeoneAsksToJoin"),
            ask_to_join_expl: get("ChatCtrl", "SomeoneAsksToJoinExpl"),
            whisper_commands: get("ChatCommandLogic", "Whisper"),
            reply_commands: get("ChatCommandLogic", "Reply"),
            clear_commands: get("ChatCommandLogic", "Clear"),
            you_whisper: get("ChatCtrl", "YouWhisper"),
            whispers_to_you: get("ChatCtrl", "SomeoneWhispersToYou"),
            accept: get("ChatCtrl", "Accept"),
            reject: get("ChatCtrl", "Reject"),
            entering_room: get("ChatCtrl", "EnteringRoom"),
            everyone_on_same_team: get("EELobbyGame", "EveryoneOnSameTeam"),
            cancel: get("LobbyGlobal", "Cancel"),
        }
    }

    /// The Wonders combo entries (`WondersOff`, `"1"`..=`"6"`).
    pub fn wonders_options(&self) -> Vec<String> {
        let mut opts = Vec::with_capacity(WONDERS_COUNT);
        opts.push(self.wonders_off.clone());
        for n in 1..WONDERS_COUNT {
            opts.push(n.to_string());
        }
        opts
    }

    /// A percentage in the lobby's words (`TransferPercent`).
    pub fn percent(&self, pct: u8) -> String {
        ee_won_lobby::lobbystrings::fill(&self.transfer_percent, &[&pct.to_string()])
    }

    /// A slot's or an observer's occupant as the slot list names it.
    fn slot_label(&self, kind: &SlotKind) -> String {
        match kind {
            SlotKind::Open => self.slot_open.clone(),
            SlotKind::Closed => self.slot_closed.clone(),
            SlotKind::Computer => self.slot_computer.clone(),
            SlotKind::Human { name, .. } => name.clone(),
        }
    }

    fn observer_label(&self, kind: &ObserverKind) -> String {
        match kind {
            ObserverKind::Open => self.observe.clone(),
            ObserverKind::Closed => self.slot_closed.clone(),
            ObserverKind::Human { name, .. } => name.clone(),
        }
    }
}

/// A chat line of the lobby's (`ChatCtrl`'s markup) as plain text: `<l1>` is `name`, the colour and font marks
/// (`<cN>`, `<fN>`) go.
pub fn chat_text(markup: &str, name: &str) -> String {
    chat_text_with(markup, name, None)
}

/// [`chat_text`] with the said text for `<s1>` (`ChatCtrl.NormalChat`, `.TeamChat`).
pub fn chat_text_with(markup: &str, name: &str, said: Option<&str>) -> String {
    let mut out = String::with_capacity(markup.len() + name.len());
    let mut rest = markup;
    while let Some(start) = rest.find('<') {
        out.push_str(&rest[..start]);
        let tail = &rest[start..];
        // a mark: `<`, its kind (an ASCII letter), digits, `>`
        let kind = tail.as_bytes().get(1).copied();
        let digits = tail.get(2..).map_or(0, |d| d.bytes().take_while(u8::is_ascii_digit).count());
        let closed = digits > 0 && tail.as_bytes().get(2 + digits) == Some(&b'>');
        match kind {
            Some(b'c' | b'f') if closed => rest = &tail[3 + digits..],
            Some(b'l') if closed && digits == 1 && tail.as_bytes()[2] == b'1' => {
                out.push_str(name);
                rest = &tail[3 + digits..];
            }
            Some(b's') if closed && digits == 1 && tail.as_bytes()[2] == b'1' && said.is_some() => {
                out.push_str(said.unwrap_or_default());
                rest = &tail[3 + digits..];
            }
            _ => {
                out.push('<');
                rest = &tail[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

/// Kind of occupant in a player slot (`EELobbyPlayerSlot` option 0: open, computer, closed; or a client).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub enum SlotKind {
    #[default]
    Open,
    Closed,
    Computer,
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
        matches!(self, SlotKind::Human { .. } | SlotKind::Computer)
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

    /// Next non-human slot kind when the host cycles an empty or computer slot (`UserNameCombo`'s order).
    pub fn next_non_human(&self) -> SlotKind {
        match self {
            SlotKind::Open => SlotKind::Computer,
            SlotKind::Computer => SlotKind::Closed,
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
    pub team: TeamChoice,
    /// the lobby's player colour (an index into [`Snapshot::colors`])
    pub color_idx: u8,
    /// starting citizen count (`1..=20`, slot option 3; `PlayerOptionsCtrl.cfg` `CitizenCombo`)
    pub citizens: u8,
    /// Slot option 4. Observers still occupy a human slot and must ready up.
    pub observing: bool,
    pub ready: bool,
}

impl PlayerSlot {
    fn is_playing(&self) -> bool {
        self.kind.is_active_player() && !self.observing
    }

    pub fn open(slot_index: u8) -> Self {
        PlayerSlot {
            slot_index,
            kind: SlotKind::Open,
            team: TeamChoice::None,
            color_idx: slot_index,
            citizens: 5,
            observing: false,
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

/// Multiplayer game type (option 0; `GameOptionsCtrl.GameType1..3`'s order).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum GameMode {
    #[default]
    RandomMap,
    SavedGame,
    Scenario,
}

impl GameMode {
    pub const fn index(self) -> usize {
        match self {
            GameMode::RandomMap => 0,
            GameMode::SavedGame => 1,
            GameMode::Scenario => 2,
        }
    }

    pub const fn from_index(idx: usize) -> Self {
        match idx {
            1 => GameMode::SavedGame,
            2 => GameMode::Scenario,
            _ => GameMode::RandomMap,
        }
    }
}

/// The game's options (`EELobbyGame`'s 16 options: the ones the room shows), each list option as its value.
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
    pub variant_idx: usize,
    pub difficulty_idx: usize,
    pub game_speed_idx: usize,
    /// option 9, a number (`50..=1200` in steps of 50)
    pub unit_limit: u32,
    /// option 10 (`0` = Off, `1..=6` = number of wonders)
    pub wonders_idx: usize,
    pub reveal_map: bool,
    pub lock_teams: bool,
    pub lock_speed: bool,
    pub custom_civs_allowed: bool,
    /// option 15 (`VictoryCheck`, `GameOptionsCtrl.VictoryAllowed`)
    pub victory_allowed: bool,
}

impl Default for GameSettings {
    fn default() -> Self {
        GameSettings {
            game_name: String::new(),
            game_mode: GameMode::RandomMap,
            selected_file: None,
            map_type_idx: 0,
            map_size_idx: 2,
            starting_epoch_idx: 0,
            ending_epoch_idx: 13,
            resources_idx: 1,
            variant_idx: 0,
            difficulty_idx: 1,
            game_speed_idx: 1,
            unit_limit: 400,
            wonders_idx: 0,
            reveal_map: false,
            lock_teams: false,
            lock_speed: false,
            custom_civs_allowed: true,
            victory_allowed: false,
        }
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

    /// This player's percentage (100 when it has no transfer).
    pub fn player_percent(&self, player_id: u16) -> u8 {
        self.players.iter().find(|p| p.player_id == player_id).map_or(100, |p| p.percent.min(100))
    }
}

/// One entry in the staging room chat log.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct ChatEntry {
    pub sender: String,
    pub text: String,
    pub is_system: bool,
    pub emote: bool,
    pub is_team: bool,
    pub whisper: Option<GameWhisper>,
}

impl ChatEntry {
    fn display(&self, t: &Texts) -> (String, Color) {
        if self.is_system {
            return (format!("* {}", self.text), SYSTEM_CHAT_COLOR);
        }
        let private = super::won_internet::ChatChannel::Whisper.color();
        let (template, recipient, color) = match &self.whisper {
            Some(GameWhisper::Incoming(_)) => (&t.whispers_to_you, "", private),
            Some(GameWhisper::Outgoing(name)) => (&t.you_whisper, name.as_str(), private),
            None if self.emote => (&t.emote, "", Color::WHITE),
            None if self.is_team => {
                return (chat_text_with(&t.normal_chat_line, &self.sender, Some(&self.text)), Color::WHITE)
            }
            None => return (format!("{}: {}", self.sender, self.text), Color::WHITE),
        };
        (ee_won_lobby::lobbystrings::chat_line(template, [&self.sender, recipient, ""], [&self.text, ""]), color)
    }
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

/// Host abstraction for reading staging room state without live sockets or `ee_won_gui`.
pub trait WonStagingHost {
    fn chat_peers(&mut self) -> Vec<WhisperTarget> {
        Vec::new()
    }
    fn join_requests(&mut self) -> Vec<JoinRequest> {
        Vec::new()
    }
    fn internet(&mut self) -> bool {
        false
    }
    /// The lobby's texts (the installed language's).
    fn texts(&mut self) -> Texts;
    /// The random map types' names (the game's generators, as the old GUI's map type combo lists them): the map
    /// type option is an index into them.
    fn map_types(&mut self) -> Vec<String>;
    /// The lobby's player colours (red, green, blue): a slot's colour is an index into them.
    fn colors(&mut self) -> Vec<[u8; 3]>;
    fn local_player_id(&mut self) -> u16;
    fn local_player_name(&mut self) -> String;
    fn is_host(&mut self) -> bool;
    fn slots(&mut self) -> Vec<PlayerSlot>;
    /// The observers (none: the lobby has no observer slots, and the room shows none).
    fn observers(&mut self) -> Vec<ObserverSlot>;
    fn settings(&mut self) -> GameSettings;
    fn file_transfer(&mut self) -> Option<FileTransferState>;
    fn chat_log(&mut self) -> Vec<ChatEntry>;
    fn status_banner(&mut self) -> String;
    /// Active bottom tab (`Game Options` vs `Team Chat`) from the live staging `BottomTabCtrl`.
    fn active_tab(&mut self) -> StagingTab {
        StagingTab::GameOptions
    }
}

/// Immutable snapshot of the staging room read on the UI thread.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Snapshot {
    pub texts: Texts,
    pub map_types: Vec<String>,
    pub colors: Vec<[u8; 3]>,
    pub local_player_id: u16,
    pub local_player_name: String,
    pub is_host: bool,
    pub slots: Vec<PlayerSlot>,
    pub observers: Vec<ObserverSlot>,
    pub settings: GameSettings,
    pub file_transfer: Option<FileTransferState>,
    pub chat: Vec<ChatEntry>,
    pub status_banner: String,
    pub active_tab: StagingTab,
    pub internet: bool,
    pub chat_peers: Vec<WhisperTarget>,
    pub join_requests: Vec<JoinRequest>,
}

impl Default for Snapshot {
    fn default() -> Self {
        Snapshot {
            texts: Texts::default(),
            map_types: Vec::new(),
            colors: Vec::new(),
            local_player_id: 1,
            local_player_name: String::new(),
            is_host: true,
            slots: (0..MAX_PLAYER_SLOTS as u8).map(PlayerSlot::open).collect(),
            observers: Vec::new(),
            settings: GameSettings::default(),
            file_transfer: None,
            chat: Vec::new(),
            status_banner: String::new(),
            active_tab: StagingTab::GameOptions,
            internet: false,
            chat_peers: Vec::new(),
            join_requests: Vec::new(),
        }
    }
}

/// The `idx`th entry of `list` (empty past its end).
fn entry(list: &[String], idx: usize) -> &str {
    list.get(idx).map_or("", String::as_str)
}

impl Snapshot {
    fn roster(&self) -> impl Iterator<Item = WhisperTarget> + '_ {
        let players = self.slots.iter().filter_map(|slot| match &slot.kind {
            SlotKind::Human { player_id, name, .. } => Some((*player_id, name)),
            _ => None,
        });
        let observers = self.observers.iter().filter_map(|slot| match &slot.kind {
            ObserverKind::Human { player_id, name, .. } => Some((*player_id, name)),
            _ => None,
        });
        players.chain(observers).map(|(player_id, name)| {
            let id = ee_won_lobby::lanview::ClientId(player_id);
            let user_id = self.chat_peers.iter().find(|p| p.id == id && p.name == *name).map_or(0, |p| p.user_id);
            WhisperTarget { id, user_id, name: name.clone() }
        })
    }

    fn named_peer(&self, name: &str) -> Option<&WhisperTarget> {
        let mut peers = self.chat_peers.iter().filter(|peer| peer.name.eq_ignore_ascii_case(name));
        let peer = peers.next()?;
        peers.next().is_none().then_some(peer)
    }

    fn reply_target(&self) -> Option<&WhisperTarget> {
        self.chat
            .iter()
            .rev()
            .find_map(|line| match &line.whisper {
                Some(GameWhisper::Incoming(peer)) => Some(peer),
                _ => None,
            })
            .filter(|peer| self.chat_peers.contains(peer))
    }

    /// Builds a [`Snapshot`] by querying `host`.
    pub fn read(host: &mut impl WonStagingHost) -> Snapshot {
        let mut slots = host.slots();
        while slots.len() < MAX_PLAYER_SLOTS {
            slots.push(PlayerSlot::open(slots.len() as u8));
        }
        slots.truncate(MAX_PLAYER_SLOTS);

        let mut observers = host.observers();
        observers.truncate(MAX_OBSERVER_SLOTS);

        Snapshot {
            texts: host.texts(),
            map_types: host.map_types(),
            colors: host.colors(),
            local_player_id: host.local_player_id(),
            local_player_name: host.local_player_name(),
            is_host: host.is_host(),
            slots,
            observers,
            settings: host.settings(),
            file_transfer: host.file_transfer(),
            chat: host.chat_log(),
            status_banner: host.status_banner(),
            active_tab: host.active_tab(),
            internet: host.internet(),
            chat_peers: host.chat_peers(),
            join_requests: host.join_requests(),
        }
    }

    /// The number of player colours (at least one).
    pub fn color_count(&self) -> u8 {
        u8::try_from(self.colors.len()).unwrap_or(u8::MAX).max(1)
    }

    /// Player colour `idx` (grey when the lobby has none).
    pub fn color(&self, idx: u8) -> Color {
        self.colors.get(idx as usize).map_or(MUTED_TEXT, |&[r, g, b]| Color::from_rgb8(r, g, b))
    }

    pub fn map_type_label(&self) -> &str {
        entry(&self.map_types, self.settings.map_type_idx)
    }

    pub fn map_size_label(&self) -> &str {
        entry(&self.texts.map_sizes, self.settings.map_size_idx)
    }

    pub fn game_type_label(&self) -> &str {
        entry(&self.texts.game_types, self.settings.game_mode.index())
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
        self.slots.iter().filter(|s| s.is_playing()).count()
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
            if s.is_playing() {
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
        if self.active_player_count() < 2 || !self.slots.iter().any(|s| s.kind.is_human() && !s.observing) {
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
    CycleSlotTeam(usize),
    SetSlotTeam(usize, TeamChoice),
    CycleSlotColor(usize),
    SetSlotColor(usize, u8),
    CycleSlotCitizens(usize),
    SetSlotCitizens(usize, u8),
    ToggleObserve(usize),
    SelectUser(WhisperTarget),
    KickSelected(WhisperTarget),
    KickPlayer(u16),
    BanPlayer(u16),
    CycleObserverKind(usize),
    // Game settings (Host-only)
    GameModeSelected(usize),
    MapTypeSelected(usize),
    MapSizeSelected(usize),
    StartEpochSelected(usize),
    EndEpochSelected(usize),
    ResourcesSelected(usize),
    VariantSelected(usize),
    DifficultySelected(usize),
    GameSpeedSelected(usize),
    UnitLimitSelected(usize),
    WondersSelected(usize),
    ToggleRevealMap,
    ToggleLockTeams,
    ToggleLockSpeed,
    ToggleCustomCivs,
    ToggleVictory,
    // File transfer progress update
    UpdateTransferProgress { player_id: u16, percent: u8, status: TransferStatus },
    // Chat & bottom tabs
    ChatInputChanged(String),
    RecallChat(Recall),
    SendChat,
    TeamChatInputChanged(String),
    RecallTeamChat(Recall),
    SendTeamChat,
    SelectTab(StagingTab),
    Browse(StagingBrowser),
    AnswerJoin { key: u64, accept: bool },
    // Ready & launch
    ToggleReady,
    LaunchGame,
    LeaveGame,
}

/// Actions dispatched from the graphics thread back to the UI thread / `ee_won_lobby`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    SetSlotKind { slot: usize, kind: SlotKind },
    SetSlotTeam { slot: usize, team: TeamChoice },
    SetSlotColor { slot: usize, color_idx: u8 },
    SetSlotCitizens { slot: usize, citizens: u8 },
    SetObserving { slot: usize, observing: bool },
    KickPlayer { player_id: u16, ban: bool },
    SetObserverKind { slot: usize, kind: ObserverKind },
    SetGameMode(GameMode),
    SetMapType(usize),
    SetMapSize(usize),
    SetEpochRange { start: usize, end: usize },
    SetResources(usize),
    SetVariant(usize),
    SetDifficulty(usize),
    SetGameSpeed(usize),
    SetUnitLimit(u32),
    SetWonders(usize),
    SetFlag { name: &'static str, value: bool },
    SendChat(String),
    SendTeamChat(String),
    ClearChat { team: bool },
    ChatCommand { line: String, team: bool },
    SendWhisper { target: WhisperTarget, text: String },
    SelectTab(StagingTab),
    Browse(StagingBrowser),
    AnswerJoin { key: u64, accept: bool },
    SetReady(bool),
    LaunchGame,
    LeaveGame,
}

/// Graphics assets for the Multiplayer Staging Room screen.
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

/// Interactive state of the Multiplayer Staging Room screen on the graphics thread.
pub struct WonStagingScreen {
    assets: Assets,
    snapshot: Snapshot,
    chat_input: ChatInput,
    team_chat_input: ChatInput,
    selected_user: Option<WhisperTarget>,
    fonts: FontCache,
}

impl WonStagingScreen {
    /// The lobby's pictures to upload before the first frame ([`WonSkinAssets::preload_images`]).
    pub fn preload_images(&self) -> Vec<iced_core::image::Handle> {
        self.assets.won.preload_images()
    }

    /// The scale the screen is drawn at (the frame's physical pixels per logical one): its text's drop shadow
    /// depends on it.
    pub fn set_render_scale(&mut self, scale: f32) {
        self.fonts.set_render_scale(scale);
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

    pub fn new(assets: Assets, snapshot: Snapshot) -> Self {
        WonStagingScreen {
            assets,
            snapshot,
            chat_input: ChatInput::default(),
            team_chat_input: ChatInput::default(),
            selected_user: None,
            fonts: FontCache::default(),
        }
    }

    /// Replaces the snapshot on (re)open.
    pub fn set_snapshot(&mut self, snapshot: Snapshot) {
        self.snapshot = snapshot;
        self.chat_input = ChatInput::default();
        self.team_chat_input = ChatInput::default();
        self.selected_user = None;
    }

    /// Live refresh from the UI thread: preserves local chat drafts.
    pub fn refresh_snapshot(&mut self, snapshot: Snapshot) {
        // Routing IDs can be recycled after a disconnect. Keep a selection only for the same person.
        if self.snapshot.settings.game_name != snapshot.settings.game_name
            || self.snapshot.is_host != snapshot.is_host
            || self.selected_user.as_ref().is_some_and(|target| !snapshot.roster().any(|peer| peer == *target))
        {
            self.selected_user = None;
        }
        self.snapshot = snapshot;
    }

    fn kick_target(&self) -> Option<&WhisperTarget> {
        self.selected_user
            .as_ref()
            .filter(|target| self.snapshot.is_host && target.id.0 != self.snapshot.local_player_id)
    }

    pub fn snapshot(&self) -> &Snapshot {
        &self.snapshot
    }

    pub fn chat_input(&self) -> &str {
        &self.chat_input.value
    }

    pub fn team_chat_input(&self) -> &str {
        &self.team_chat_input.value
    }

    fn push_system_chat(&mut self, msg: impl Into<String>) {
        self.snapshot.chat.push(ChatEntry {
            sender: String::new(),
            text: msg.into(),
            is_system: true,
            is_team: false,
            whisper: None,
            emote: false,
        });
    }

    fn edit_chat(&mut self, value: String, team: bool) {
        let t = &self.snapshot.texts;
        let input = if team { &mut self.team_chat_input } else { &mut self.chat_input };
        input.edit_message(value, &t.whisper_commands, &t.reply_commands, self.snapshot.reply_target(), |name| {
            self.snapshot.named_peer(name).cloned()
        });
    }

    fn submit_chat(&mut self, team: bool) -> Vec<Action> {
        let t = &self.snapshot.texts;
        let input = if team { &mut self.team_chat_input } else { &mut self.chat_input };
        let Some(parsed) = parse_chat_commands(&input.value, &t.whisper_commands, &t.reply_commands, &t.clear_commands)
        else {
            return Vec::new();
        };
        let action = match parsed {
            ParsedChat::Whisper { target, text } => {
                let Some(peer) = self.snapshot.named_peer(&target) else { return Vec::new() };
                if !input.submit_whisper(peer) {
                    return Vec::new();
                }
                Action::SendWhisper { target: peer.clone(), text }
            }
            ParsedChat::Clear => {
                input.submit();
                self.snapshot.chat.retain(|entry| entry.is_team != team);
                Action::ClearChat { team }
            }
            ParsedChat::Reply(text) => {
                let Some(target) = input.reply(&t.whisper_commands, self.snapshot.reply_target(), &text) else {
                    return Vec::new();
                };
                Action::SendWhisper { target, text }
            }
            ParsedChat::Room(line) if line.starts_with('/') => {
                input.submit();
                Action::ChatCommand { line, team }
            }
            ParsedChat::Room(text) => {
                input.submit();
                let sender = self.snapshot.local_player_name.clone();
                self.snapshot.chat.push(ChatEntry {
                    sender,
                    text: text.clone(),
                    is_system: false,
                    is_team: team,
                    whisper: None,
                    emote: false,
                });
                if team {
                    Action::SendTeamChat(text)
                } else {
                    Action::SendChat(text)
                }
            }
        };
        vec![action]
    }

    fn can_edit_slot(&self, slot_idx: usize) -> bool {
        let Some(slot) = self.snapshot.slots.get(slot_idx) else { return false };
        slot.is_playing() && (self.snapshot.is_host || slot.kind.is_local())
    }

    /// Assigns `target_color` to `slot_idx`, swapping with any other active slot holding that color
    /// so all active slots maintain distinct colors.
    fn assign_unique_color(&mut self, slot_idx: usize, target_color: u8) -> Vec<Action> {
        let color = target_color % self.snapshot.color_count();
        let old_color = self.snapshot.slots[slot_idx].color_idx;
        if old_color == color {
            return Vec::new();
        }
        let conflict = self
            .snapshot
            .slots
            .iter()
            .enumerate()
            .find(|(i, s)| *i != slot_idx && s.is_playing() && s.color_idx == color)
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
        let n = self.snapshot.color_count();
        let current = self.snapshot.slots[slot_idx].color_idx % n;
        for step in 1..=n {
            let candidate = ((u16::from(current) + u16::from(step)) % u16::from(n)) as u8;
            let taken = self
                .snapshot
                .slots
                .iter()
                .enumerate()
                .any(|(i, s)| i != slot_idx && s.is_playing() && s.color_idx == candidate);
            if !taken {
                return candidate;
            }
        }
        ((u16::from(current) + 1) % u16::from(n)) as u8
    }

    /// Ensures a newly activated AI slot has a distinct color from existing active slots.
    fn ensure_distinct_color_for(&mut self, slot_idx: usize) {
        let color = self.snapshot.slots[slot_idx].color_idx;
        let taken = self
            .snapshot
            .slots
            .iter()
            .enumerate()
            .any(|(i, s)| i != slot_idx && s.is_playing() && s.color_idx == color);
        if taken {
            self.snapshot.slots[slot_idx].color_idx = self.next_unique_color(slot_idx);
        }
    }

    /// A host-only setting changed to `idx` of a list of `len` entries: `apply` runs;
    /// nothing for a client or an index past the list.
    fn set_option(&mut self, idx: usize, len: usize, apply: impl FnOnce(&mut GameSettings) -> Action) -> Vec<Action> {
        if !self.snapshot.is_host || idx >= len {
            return Vec::new();
        }
        vec![apply(&mut self.snapshot.settings)]
    }

    /// Processes a widget [`Message`], mutating local UI state and returning any [`Action`]s.
    pub fn update(&mut self, msg: Message) -> Vec<Action> {
        let texts = &self.snapshot.texts;
        let (sizes, epochs, resources, variants, difficulties, speeds, map_types) = (
            texts.map_sizes.len(),
            texts.epochs.len(),
            texts.resources.len(),
            texts.variants.len(),
            texts.difficulties.len(),
            texts.speeds.len(),
            self.snapshot.map_types.len(),
        );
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
                let activating = kind == SlotKind::Computer;
                self.snapshot.slots[idx].kind = kind.clone();
                if activating {
                    self.ensure_distinct_color_for(idx);
                }
                if !kind.is_human() {
                    self.snapshot.slots[idx].ready = false;
                    self.snapshot.slots[idx].observing = false;
                }
                vec![Action::SetSlotKind { slot: idx, kind }]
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
                self.snapshot.slots[idx].team = team;
                vec![Action::SetSlotTeam { slot: idx, team }]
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
            Message::CycleSlotCitizens(idx) => {
                if !self.snapshot.is_host || self.snapshot.settings.game_mode != GameMode::RandomMap {
                    return Vec::new();
                }
                let Some(slot) = self.snapshot.slots.get(idx) else { return Vec::new() };
                if !slot.is_playing() {
                    return Vec::new();
                }
                let vals = &self.assets.won.layout.staging.citizen_values;
                let cur = slot.citizens.clamp(1, 20);
                let next = vals
                    .iter()
                    .position(|&v| v == cur)
                    .map(|p| vals[(p + 1) % vals.len()])
                    .unwrap_or_else(|| if cur >= 20 { 1 } else { cur + 1 });
                self.update(Message::SetSlotCitizens(idx, next))
            }
            Message::SetSlotCitizens(idx, citizens) => {
                if !self.snapshot.is_host || self.snapshot.settings.game_mode != GameMode::RandomMap {
                    return Vec::new();
                }
                let Some(slot) = self.snapshot.slots.get_mut(idx) else { return Vec::new() };
                if !slot.is_playing() {
                    return Vec::new();
                }
                let clamped = citizens.clamp(1, 20);
                if slot.citizens == clamped {
                    return Vec::new();
                }
                slot.citizens = clamped;
                vec![Action::SetSlotCitizens { slot: idx, citizens: clamped }]
            }
            Message::ToggleObserve(idx) => {
                let Some(slot) = self.snapshot.slots.get_mut(idx) else { return Vec::new() };
                if !slot.kind.is_local() {
                    return Vec::new();
                }
                slot.observing = !slot.observing;
                vec![Action::SetObserving { slot: idx, observing: slot.observing }]
            }
            Message::SelectUser(target) => {
                self.selected_user = self.snapshot.roster().find(|peer| *peer == target);
                Vec::new()
            }
            Message::KickSelected(target) => {
                if self.kick_target() != Some(&target) {
                    return Vec::new();
                }
                self.remove_human_player(target.id.0, false)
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
                if !self.snapshot.is_host || idx >= self.snapshot.texts.game_types.len() {
                    return Vec::new();
                }
                let mode = GameMode::from_index(idx);
                if self.snapshot.settings.game_mode == mode {
                    return Vec::new();
                }
                self.snapshot.settings.game_mode = mode;
                if mode == GameMode::RandomMap {
                    self.snapshot.settings.selected_file = None;
                    self.snapshot.file_transfer = None;
                }
                vec![Action::SetGameMode(mode)]
            }
            Message::MapTypeSelected(idx) => self.set_option(idx, map_types, |s| {
                s.map_type_idx = idx;
                Action::SetMapType(idx)
            }),
            Message::MapSizeSelected(idx) => self.set_option(idx, sizes, |s| {
                s.map_size_idx = idx;
                Action::SetMapSize(idx)
            }),
            Message::StartEpochSelected(idx) => self.set_option(idx, epochs, |s| {
                s.starting_epoch_idx = idx;
                s.ending_epoch_idx = s.ending_epoch_idx.max(idx);
                Action::SetEpochRange { start: idx, end: s.ending_epoch_idx }
            }),
            Message::EndEpochSelected(idx) => self.set_option(idx, epochs, |s| {
                s.ending_epoch_idx = idx;
                s.starting_epoch_idx = s.starting_epoch_idx.min(idx);
                Action::SetEpochRange { start: s.starting_epoch_idx, end: idx }
            }),
            Message::ResourcesSelected(idx) => self.set_option(idx, resources, |s| {
                s.resources_idx = idx;
                Action::SetResources(idx)
            }),
            Message::VariantSelected(idx) => self.set_option(idx, variants, |s| {
                s.variant_idx = idx;
                Action::SetVariant(idx)
            }),
            Message::DifficultySelected(idx) => self.set_option(idx, difficulties, |s| {
                s.difficulty_idx = idx;
                Action::SetDifficulty(idx)
            }),
            Message::GameSpeedSelected(idx) => self.set_option(idx, speeds, |s| {
                s.game_speed_idx = idx;
                Action::SetGameSpeed(idx)
            }),
            Message::UnitLimitSelected(idx) => self.set_option(idx, UNIT_LIMIT_COUNT, |s| {
                let limit = unit_limit_from_index(idx);
                s.unit_limit = limit;
                Action::SetUnitLimit(limit)
            }),
            Message::WondersSelected(idx) => self.set_option(idx, WONDERS_COUNT, |s| {
                s.wonders_idx = idx;
                Action::SetWonders(idx)
            }),
            Message::ToggleRevealMap => self.toggle_flag("reveal_map", |s| &mut s.reveal_map),
            Message::ToggleLockTeams => self.toggle_flag("lock_teams", |s| &mut s.lock_teams),
            Message::ToggleLockSpeed => self.toggle_flag("lock_speed", |s| &mut s.lock_speed),
            Message::ToggleCustomCivs => self.toggle_flag("custom_civs_allowed", |s| &mut s.custom_civs_allowed),
            Message::ToggleVictory => self.toggle_flag("victory_allowed", |s| &mut s.victory_allowed),
            Message::UpdateTransferProgress { player_id, percent, status } => {
                if let Some(ft) = self.snapshot.file_transfer.as_mut() {
                    if let Some(p) = ft.players.iter_mut().find(|p| p.player_id == player_id) {
                        p.percent = percent.min(100);
                        p.status = status;
                    }
                }
                Vec::new()
            }
            Message::RecallChat(direction) => {
                self.chat_input.recall(direction);
                Vec::new()
            }
            Message::ChatInputChanged(text) => {
                self.edit_chat(text, false);
                Vec::new()
            }
            Message::SendChat => self.submit_chat(false),
            Message::RecallTeamChat(direction) => {
                self.team_chat_input.recall(direction);
                Vec::new()
            }
            Message::TeamChatInputChanged(text) => {
                self.edit_chat(text, true);
                Vec::new()
            }
            Message::SendTeamChat => self.submit_chat(true),
            Message::AnswerJoin { key, accept } => {
                if !self.snapshot.internet || !self.snapshot.is_host {
                    return Vec::new();
                }
                let Some(index) = self.snapshot.join_requests.iter().position(|r| r.key == key) else {
                    return Vec::new();
                };
                self.snapshot.join_requests.remove(index);
                vec![Action::AnswerJoin { key, accept }]
            }
            Message::Browse(page) => {
                if matches!(page, StagingBrowser::Internet(_)) != self.snapshot.internet
                    || page == StagingBrowser::Lan(LanTab::Game)
                {
                    return vec![];
                }
                vec![Action::Browse(page)]
            }
            Message::SelectTab(tab) => {
                if self.snapshot.active_tab == tab {
                    return Vec::new();
                }
                self.snapshot.active_tab = tab;
                vec![Action::SelectTab(tab)]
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
                if !self.snapshot.can_launch() {
                    return Vec::new();
                }
                vec![Action::LaunchGame]
            }
            Message::LeaveGame => vec![Action::LeaveGame],
        }
    }

    fn toggle_flag(&mut self, name: &'static str, field: impl FnOnce(&mut GameSettings) -> &mut bool) -> Vec<Action> {
        if !self.snapshot.is_host {
            return Vec::new();
        }
        let flag = field(&mut self.snapshot.settings);
        *flag = !*flag;
        vec![Action::SetFlag { name, value: *flag }]
    }

    /// The host removes player `player_id` (a kick, or a ban): its slot opens, its transfer goes, and the chat says
    /// so in the lobby's words (`ChatCtrl.PlayerKicked` / `.PlayerBanned`).
    fn remove_human_player(&mut self, player_id: u16, ban: bool) -> Vec<Action> {
        if !self.snapshot.is_host || player_id == self.snapshot.local_player_id {
            return Vec::new();
        }
        let mut removed = None;
        for slot in &mut self.snapshot.slots {
            if let SlotKind::Human { player_id: pid, name, is_host: false, .. } = &slot.kind {
                if *pid == player_id {
                    removed = Some(name.clone());
                    slot.kind = SlotKind::Open;
                    slot.observing = false;
                    slot.ready = false;
                    break;
                }
            }
        }
        if removed.is_none() {
            for obs in &mut self.snapshot.observers {
                if let ObserverKind::Human { player_id: pid, name, .. } = &obs.kind {
                    if *pid == player_id {
                        removed = Some(name.clone());
                        obs.kind = ObserverKind::Open;
                        break;
                    }
                }
            }
        }
        let Some(name) = removed else { return Vec::new() };
        if self.selected_user.as_ref().is_some_and(|peer| peer.id.0 == player_id) {
            self.selected_user = None;
        }
        if let Some(ft) = self.snapshot.file_transfer.as_mut() {
            ft.players.retain(|p| p.player_id != player_id);
        }
        let markup = if ban { &self.snapshot.texts.player_banned } else { &self.snapshot.texts.player_kicked };
        let line = chat_text(markup, &name);
        self.push_system_chat(line);
        vec![Action::KickPlayer { player_id, ban }]
    }

    /// Helper to render a single-line WON label using the toolkit's font metrics (`toolkit_text`) when available.
    fn won_label<'a, R: UiRenderer + 'static>(
        &self,
        content: &str,
        font: LobbyFontId,
        scale: f32,
        color: Color,
    ) -> Element<'a, Message, R> {
        let lobby = self.assets.fonts.get(font);
        let (px, bold) = (lobby.px(scale), lobby.bold);
        if let Some(text) = won_fonts::lobby_text(&self.fonts, lobby, scale, content, color) {
            text.into()
        } else {
            let weight = if bold { iced_core::font::Weight::Bold } else { iced_core::font::Weight::Normal };
            text(content.to_owned()).size(px as f32).font(theme::sans(weight)).color(color).into()
        }
    }

    // A scrollable gives its children unbounded height. Measure each wrapped row instead of using
    // the fill-height labels that work in the fixed panels.
    fn chat_label<'a, R: UiRenderer + 'static>(
        &self,
        content: &str,
        sy: f32,
        color: Color,
        width: f32,
    ) -> Element<'a, Message, R> {
        let lobby = self.assets.fonts.get(LobbyFontId::Default);
        match won_fonts::lobby_paragraph(&self.fonts, lobby, sy, content, color, width, false) {
            Some(t) => t.into(),
            None => text(content.to_owned())
                .size(lobby.px(sy) as f32)
                .font(theme::sans(iced_core::font::Weight::Normal))
                .color(color)
                .width(width)
                .into(),
        }
    }

    /// Builds the iced view tree for the staging room at logical `size`.
    pub fn view<R: UiRenderer + 'static>(&self, size: Size) -> Element<'_, Message, R> {
        let (sx, sy) = (size.width / DESIGN.width, size.height / DESIGN.height);
        let font_bold = theme::sans(iced_core::font::Weight::Bold);
        let font_norm = theme::sans(iced_core::font::Weight::Normal);
        let t = &self.snapshot.texts;
        let won = &self.assets.won;
        // the lobby's fonts at the surface's scale (the lobby's surface is 1024 x 768): the text `DefaultFont`, the
        // push and option buttons and the option tabs `MediumFont` (`_LobbySkin.cfg`)
        let fonts = &self.assets.fonts;
        let lbl_px = fonts.get(LobbyFontId::Default).px(sy) as f32;
        let btn_px = fonts.get(LobbyFontId::Medium).px(sy) as f32;
        let tab_px = btn_px;

        let mut layers: Vec<Element<'_, Message, R>> = Vec::new();

        let mut st = won.layout.staging.clone();
        // Root tabs keep their native pixel height. On a shorter viewport leave the game title below
        // them and shorten the two scroll areas, keeping their bottom edges aligned with their inputs.
        if sy > 0.0 && sy < 1.0 {
            let offset = st.game_label[1] / sy - st.game_label[1];
            st.game_label[1] += offset;
            st.game_label[3] += offset;
            st.chat_log[1] += offset;
            st.user_list[1] += offset;
            // The banner also keeps its native pixel height.
            let footer = DESIGN.height - won.layout.root.tab_bg[3];
            st.bottom_frame[3] -= footer / sy - footer;
        }

        // 1. GameLabel (`Game: <name>`, bold via toolkit_text metrics)
        let game_title = format!("{}: {}", t.game_prefix, self.snapshot.settings.game_name);
        layers.push(place_design(
            st.game_label,
            size,
            self.won_label::<R>(&game_title, LobbyFontId::Bold, sy, Color::WHITE),
        ));

        // 2. Top-left GameChat (`GameStagingCtrl.cfg`)
        let mut lines = column![].spacing(1.0 * sy).width(Length::Fill);
        let width = ((st.chat_log[2] - st.chat_log[0] - 12.) * sx - 12.).max(1.);
        for entry in self.snapshot.chat.iter().filter(|e| !e.is_team) {
            let (line_str, color) = entry.display(t);
            let line = self.chat_label::<R>(&line_str, sy, color, width);
            lines = lines.push(line);
        }
        // Pending join decisions stay next to the latest message in a long transcript.
        if self.snapshot.internet && self.snapshot.is_host {
            for request in &self.snapshot.join_requests {
                let template = if request.comment.is_empty() { &t.ask_to_join } else { &t.ask_to_join_expl };
                let line = ee_won_lobby::lobbystrings::chat_line(
                    template,
                    [&request.player, &t.accept, &t.reject],
                    [&request.comment, ""],
                );
                let answer = |label: &str, accept: bool| {
                    let button = self
                        .option_button(label, sx, sy)
                        .translucent(true)
                        .on_press(Message::AnswerJoin { key: request.key, accept });
                    container(button).width(110. * sx).height(24. * sy)
                };
                lines = lines
                    .push(text(line).size(lbl_px).color(SYSTEM_CHAT_COLOR))
                    .push(iced_widget::row![answer(&t.accept, true), answer(&t.reject, false)].spacing(4. * sx));
            }
        }
        layers.push(place_design(
            st.chat_log,
            size,
            SunkenFrame3D { thickness: 2.0, fill: Some(skin::TRANSLUCENT_BG) },
        ));
        layers.push(place_design(
            [st.chat_log[0] + 2.0, st.chat_log[1] + 2.0, st.chat_log[2] - 2.0, st.chat_log[3] - 2.0],
            size,
            container(scrollable(lines).anchor_bottom().width(Length::Fill).height(Length::Fill))
                .padding([2.0 * sy, 4.0 * sx])
                .width(Length::Fill)
                .height(Length::Fill),
        ));

        layers.push(place_design(
            [st.chat_input_box[0] + 2.0, st.chat_input_box[1] + 2.0, st.chat_send[0], st.chat_input_box[3] - 2.0],
            size,
            container(Space::new().width(Length::Fill).height(Length::Fill))
                .width(Length::Fill)
                .height(Length::Fill)
                .style(translucent_box_style),
        ));
        layers.push(place_design(st.chat_input_box, size, SunkenFrame3D { thickness: 2.0, fill: None }));
        let chat_edit = text_input("", &self.chat_input.value)
            .on_input(Message::ChatInputChanged)
            .on_submit(Message::SendChat)
            .size(lbl_px)
            .font(font_norm)
            .padding([2.0 * sy, 4.0 * sx])
            .style(transparent_input_style);
        layers.push(place_design(
            st.chat_input,
            size,
            ProbeWrap::new(
                "ws_chat_input",
                self.chat_input.value.clone(),
                with_history(chat_edit, Message::RecallChat),
            ),
        ));

        let send_btn: Element<'_, Message, R> = self
            .option_button(t.send.clone(), sx, sy)
            .translucent(true)
            .single_line(true)
            .on_press(Message::SendChat)
            .into();
        layers.push(place_design(st.chat_send, size, ProbeWrap::new("ws_chat_send", t.send.clone(), send_btn)));

        // 3. Middle splitter buttons: Start Game / Ready stacked over Dissolve / Leave Game
        let (primary_key, primary_label, primary_msg, primary_disabled) = if self.snapshot.is_host {
            let ok = self.snapshot.can_launch();
            ("ws_launch", t.start_game.clone(), ok.then_some(Message::LaunchGame), !ok)
        } else {
            let label = if self.snapshot.local_is_ready() { t.not_ready.clone() } else { t.ready.clone() };
            let ok = self.snapshot.local_can_ready();
            ("ws_ready", label, ok.then_some(Message::ToggleReady), !ok)
        };
        let primary_btn: Element<'_, Message, R> = self
            .option_button(primary_label.clone(), sx, sy)
            .translucent(true)
            .single_line(true)
            .disabled(primary_disabled)
            .on_press_maybe(primary_msg)
            .into();
        layers.push(place_design(st.start_btn, size, ProbeWrap::new(primary_key, primary_label, primary_btn)));

        let leave_label = if self.snapshot.is_host { t.dissolve_game.clone() } else { t.leave_game.clone() };
        let leave_btn: Element<'_, Message, R> = self
            .option_button(leave_label.clone(), sx, sy)
            .translucent(true)
            .single_line(true)
            .on_press(Message::LeaveGame)
            .into();
        layers.push(place_design(st.leave_btn, size, ProbeWrap::new("ws_leave", leave_label, leave_btn)));

        // 4. Top-right GameUserList (`GameUserListCtrl.cfg`) + Kick button
        let mut users = column![].spacing(1.0 * sy).width(Length::Fill);
        let width = ((st.user_list[2] - st.user_list[0] - 56.) * sx - 12.).max(1.);
        for (key, peer) in USER_KEYS.into_iter().zip(self.snapshot.roster()) {
            let selected = self.selected_user.as_ref() == Some(&peer);
            let label = self.chat_label::<R>(&peer.name, sy, Color::WHITE, width);
            let row = button(label)
                .padding(0)
                .width(Length::Fill)
                .style(move |_, status| button::Style {
                    background: if selected {
                        Some(skin::HILIGHT_BG.into())
                    } else if matches!(status, button::Status::Hovered | button::Status::Pressed) {
                        Some(Color { a: 0.45, ..skin::HILIGHT_BG }.into())
                    } else {
                        None
                    },
                    text_color: Color::WHITE,
                    ..Default::default()
                })
                .on_press(Message::SelectUser(peer.clone()));
            users = users.push(ProbeWrap::new(key, peer.name, row));
        }
        layers.push(place_design(
            st.user_list,
            size,
            SunkenFrame3D { thickness: 2.0, fill: Some(skin::TRANSLUCENT_BG) },
        ));
        layers.push(place_design(
            [st.user_list[0] + 2.0, st.user_list[1] + 2.0, st.user_list[2] - 2.0, st.user_list[3] - 2.0],
            size,
            container(scrollable(users).width(Length::Fill).height(Length::Fill))
                .padding(iced_core::Padding { top: 2.0 * sy, right: 6.0 * sx, bottom: 2.0 * sy, left: 46.0 * sx })
                .width(Length::Fill)
                .height(Length::Fill),
        ));
        let kick = self
            .option_button(t.kick.clone(), sx, sy)
            .translucent(true)
            .single_line(true)
            .disabled(self.kick_target().is_none())
            .on_press_maybe(self.kick_target().cloned().map(Message::KickSelected));
        layers.push(place_design(st.kick_btn, size, ProbeWrap::new("ws_user_kick", t.kick.clone(), kick)));

        // 5. BottomTabCtrl: Game Options / Team Chat tabs + translucent TabBorder frame
        let team_active = self.snapshot.active_tab == StagingTab::TeamChat;
        let tab0_rect = if team_active { BOTTOM_TAB_0_INACTIVE } else { st.bottom_tab_0 };
        let tab1_rect = if team_active { BOTTOM_TAB_1_ACTIVE } else { st.bottom_tab_1 };
        let tab0_btn: Element<'_, Message, R> =
            WonButton::<Message>::new(won.option_button.clone(), t.game_options.clone(), tab_px, sx, sy)
                .translucent(true)
                .single_line(true)
                .on_press(Message::SelectTab(StagingTab::GameOptions))
                .into();
        let tab1_btn: Element<'_, Message, R> =
            WonButton::<Message>::new(won.option_button.clone(), t.team_chat.clone(), tab_px, sx, sy)
                .translucent(true)
                .single_line(true)
                .on_press(Message::SelectTab(StagingTab::TeamChat))
                .into();
        let tab0_elem =
            place_design(tab0_rect, size, ProbeWrap::new("ws_tab_game_options", t.game_options.clone(), tab0_btn));
        let tab1_elem =
            place_design(tab1_rect, size, ProbeWrap::new("ws_tab_team_chat", t.team_chat.clone(), tab1_btn));

        // Inactive tab renders behind the tab frame; active tab renders in front (raised).
        let (inactive_tab, active_tab) = if team_active { (tab0_elem, tab1_elem) } else { (tab1_elem, tab0_elem) };
        layers.push(inactive_tab);
        layers.push(place_design(st.bottom_frame, size, NineSlicePanel::new(won.tab_border.clone(), sx, sy)));
        layers.push(place_design(
            st.bottom_frame,
            size,
            container(Space::new().width(Length::Fill).height(Length::Fill))
                .width(Length::Fill)
                .height(Length::Fill)
                .style(translucent_box_style),
        ));
        layers.push(active_tab);
        if team_active {
            self.push_team_chat_layers(&mut layers, size, sx, sy, st.bottom_frame[3], font_norm);
        } else {
            // 6. Bottom-left GameOptionsCtrl (exact 3-column layout matching `GameOptionsCtrl.cfg`)
            self.push_game_options_layers(&mut layers, size, sx, sy, font_bold);
            // 7. Bottom-right PlayerOptionsCtrl (exact 8-row layout matching `PlayerOptionsCtrl.cfg`)
            self.push_player_options_layers(&mut layers, size, sx, sy, st.bottom_frame[3], font_norm);
        }

        if self.snapshot.internet {
            let browse = |tab| Some(Message::Browse(StagingBrowser::Internet(tab)));
            return skin::won_internet_chrome_tabs(
                won,
                size,
                [&t.quick_play_tab, &t.lobby_tab, &t.game_tab, &t.news_tab, &t.options_tab, &t.help_tab],
                [Some("ws_quick_play"), Some("ws_lobby"), None, Some("ws_news"), Some("ws_options"), Some("ws_help")],
                [
                    browse(InternetTab::QuickPlay),
                    browse(InternetTab::Lobby),
                    None,
                    browse(InternetTab::News),
                    browse(InternetTab::Options),
                    browse(InternetTab::Help),
                ],
                2,
                true,
                &t.logout,
                "ws_logout",
                Some(Message::LeaveGame),
                layers,
            );
        }
        let browse = |tab| Some(Message::Browse(StagingBrowser::Lan(tab)));
        skin::won_root_chrome_tabs(
            won,
            size,
            [&t.lan_tab, &t.direct_connect_tab, &t.game_tab, &t.options_tab, &t.help_tab],
            [Some("ws_lan"), Some("ws_direct"), None, Some("ws_options"), Some("ws_help")],
            [browse(LanTab::Lan), browse(LanTab::DirectConnect), None, browse(LanTab::Options), browse(LanTab::Help)],
            2,
            true,
            &t.logout,
            "ws_logout",
            Some(Message::LeaveGame),
            layers,
        )
    }

    fn push_team_chat_layers<'a, R: UiRenderer + 'static>(
        &'a self,
        layers: &mut Vec<Element<'a, Message, R>>,
        size: Size,
        sx: f32,
        sy: f32,
        bottom: f32,
        font_norm: Font,
    ) {
        let t = &self.snapshot.texts;
        let dy = bottom - self.assets.won.layout.staging.bottom_frame[3];
        let shift = |[l, t, r, b]: [f32; 4]| [l, t + dy, r, b + dy];
        let mut log = TEAM_CHAT_LOG;
        log[3] += dy;
        // the team chat's text `DefaultFont`, its Send button `MediumFont` (the lobby's fonts, `won::fonts`)
        let lbl_px = self.assets.fonts.get(LobbyFontId::Default).px(sy) as f32;

        let mut lines = column![].spacing(1.0 * sy).width(Length::Fill);
        let width = ((TEAM_CHAT_LOG[2] - TEAM_CHAT_LOG[0] - 12.) * sx - 12.).max(1.);
        if !self.snapshot.settings.game_name.is_empty() && !t.entering_room.is_empty() {
            let filled = ee_won_lobby::lobbystrings::fill(&t.entering_room, &[&self.snapshot.settings.game_name]);
            let entering = chat_text(&filled, "");
            lines = lines.push(self.chat_label::<R>(&entering, sy, ENTERING_CHAT_COLOR, width));
        }
        for entry in self.snapshot.chat.iter().filter(|e| e.is_team) {
            let (line_str, color) = entry.display(t);
            lines = lines.push(self.chat_label::<R>(&line_str, sy, color, width));
        }
        layers.push(place_design(log, size, SunkenFrame3D { thickness: 2.0, fill: None }));
        layers.push(place_design(
            [TEAM_CHAT_LOG[0] + 2.0, TEAM_CHAT_LOG[1] + 2.0, TEAM_CHAT_LOG[2] - 2.0, log[3] - 2.0],
            size,
            container(scrollable(lines).anchor_bottom().width(Length::Fill).height(Length::Fill))
                .padding([2.0 * sy, 4.0 * sx])
                .width(Length::Fill)
                .height(Length::Fill),
        ));

        layers.push(place_design(shift(TEAM_CHAT_INPUT_BOX), size, SunkenFrame3D { thickness: 2.0, fill: None }));
        let team_edit = text_input("", &self.team_chat_input.value)
            .on_input(Message::TeamChatInputChanged)
            .on_submit(Message::SendTeamChat)
            .size(lbl_px)
            .font(font_norm)
            .padding([2.0 * sy, 4.0 * sx])
            .style(transparent_input_style);
        layers.push(place_design(
            shift(TEAM_CHAT_INPUT),
            size,
            ProbeWrap::new(
                "ws_team_chat_input",
                self.team_chat_input.value.clone(),
                with_history(team_edit, Message::RecallTeamChat),
            ),
        ));

        let send_btn: Element<'a, Message, R> = self
            .option_button(t.send.clone(), sx, sy)
            .translucent(true)
            .single_line(true)
            .on_press(Message::SendTeamChat)
            .into();
        layers.push(place_design(
            shift(TEAM_CHAT_SEND),
            size,
            ProbeWrap::new("ws_team_chat_send", t.send.clone(), send_btn),
        ));
    }

    fn push_game_options_layers<'a, R: UiRenderer + 'static>(
        &'a self,
        layers: &mut Vec<Element<'a, Message, R>>,
        size: Size,
        sx: f32,
        sy: f32,
        font_bold: Font,
    ) {
        let g = &self.snapshot.settings;
        let t = &self.snapshot.texts;
        let won = &self.assets.won;
        let is_host = self.snapshot.is_host;
        // `GameOptionsCtrl.cfg`: the headings `BoldFont`, the values `DefaultFont`
        let lbl_px = self.assets.fonts.get(LobbyFontId::Default).px(sy) as f32;
        let val_px = lbl_px;

        let mut push_combo = |x0: f32,
                              y0: f32,
                              label: &str,
                              key: &'static str,
                              options: &[String],
                              selected: usize,
                              on_select: fn(usize) -> Message| {
            layers.push(place_design(
                [x0, y0 + 2.0, x0 + 150.0, y0 + 16.0],
                size,
                self.won_label::<R>(label, LobbyFontId::Bold, sy, Color::WHITE),
            ));
            let current = options.get(selected).cloned().unwrap_or_default();
            let next_msg =
                if is_host && !options.is_empty() { Some(on_select((selected + 1) % options.len())) } else { None };
            let combo: Element<'a, Message, R> =
                WonCombo::new(won.combo_button.clone(), current.clone(), val_px, sx, sy, is_host)
                    .lobby_font(&self.fonts, self.assets.fonts.get(LobbyFontId::Default), sy)
                    .on_press_maybe(next_msg)
                    .into();
            let elem: Element<'a, Message, R> =
                if is_host { ProbeWrap::new(key, current, combo).into() } else { combo };
            let total_w = 169.0;
            layers.push(place_design([x0, y0 + 16.0, x0 + total_w, y0 + 39.0], size, elem));
        };

        let unit_limits = unit_limit_options();
        let wonders_opts = t.wonders_options();
        let st = &won.layout.staging;
        let c1 = st.options_col1_x;
        let c2 = st.options_col2_x;
        let c3 = st.options_col3_x;
        let oy = st.options_y0;
        let step = st.options_row_step;

        // Column 1 (`GameOptionsCtrl.cfg`)
        push_combo(c1, oy, &t.game_type, "ws_game_mode", &t.game_types, g.game_mode.index(), Message::GameModeSelected);
        push_combo(c1, oy + step, &t.map_size, "ws_map_size", &t.map_sizes, g.map_size_idx, Message::MapSizeSelected);
        push_combo(
            c1,
            oy + 2.0 * step,
            &t.map_type,
            "ws_map_type",
            &self.snapshot.map_types,
            g.map_type_idx,
            Message::MapTypeSelected,
        );
        push_combo(
            c1,
            oy + 3.0 * step,
            &t.resources_label,
            "ws_resources",
            &t.resources,
            g.resources_idx,
            Message::ResourcesSelected,
        );
        push_combo(
            c1,
            oy + 4.0 * step,
            &t.unit_limit,
            "ws_unit_limit",
            &unit_limits,
            unit_limit_index(g.unit_limit),
            Message::UnitLimitSelected,
        );
        push_combo(
            c1,
            oy + 5.0 * step,
            &t.difficulty,
            "ws_difficulty",
            &t.difficulties,
            g.difficulty_idx,
            Message::DifficultySelected,
        );

        // Column 2 (`GameOptionsCtrl.cfg`)
        push_combo(
            c2,
            oy,
            &t.starting_epoch,
            "ws_epoch_start",
            &t.epochs,
            g.starting_epoch_idx,
            Message::StartEpochSelected,
        );
        push_combo(
            c2,
            oy + step,
            &t.ending_epoch,
            "ws_epoch_end",
            &t.epochs,
            g.ending_epoch_idx,
            Message::EndEpochSelected,
        );
        push_combo(
            c2,
            oy + 2.0 * step,
            &t.game_variant,
            "ws_variant",
            &t.variants,
            g.variant_idx,
            Message::VariantSelected,
        );
        push_combo(
            c2,
            oy + 3.0 * step,
            &t.wonders_label,
            "ws_wonders",
            &wonders_opts,
            g.wonders_idx,
            Message::WondersSelected,
        );
        push_combo(
            c2,
            oy + 4.0 * step,
            &t.game_speed,
            "ws_game_speed",
            &t.speeds,
            g.game_speed_idx,
            Message::GameSpeedSelected,
        );

        // Column 3 checkboxes (`GameOptionsCtrl.cfg`: RevealMapCheck .. VictoryCheck; Victory hidden in Random Map)
        let cy0 = st.options_check_y0;
        let cstep = st.options_check_step;
        let mut checks = vec![
            (cy0, "ws_reveal_map", &t.reveal_map, g.reveal_map, Message::ToggleRevealMap),
            (cy0 + cstep, "ws_custom_civs", &t.custom_civs, g.custom_civs_allowed, Message::ToggleCustomCivs),
            (cy0 + 2.0 * cstep, "ws_lock_teams", &t.lock_teams, g.lock_teams, Message::ToggleLockTeams),
            (cy0 + 3.0 * cstep, "ws_lock_speed", &t.lock_speed, g.lock_speed, Message::ToggleLockSpeed),
        ];
        if g.game_mode != GameMode::RandomMap {
            checks.push((
                cy0 + 4.0 * cstep,
                "ws_victory",
                &t.victory_allowed,
                g.victory_allowed,
                Message::ToggleVictory,
            ));
        }
        for (y0, key, label, checked, msg) in checks {
            let chk: Element<'a, Message, R> =
                WonCheck::new(won.checkbox.clone(), checked, label.clone(), lbl_px, sx, sy)
                    .disabled(!is_host)
                    .on_press_maybe(is_host.then_some(msg))
                    .into();
            layers.push(place_design([c3, y0, c3 + 151.0, y0 + 20.0], size, ProbeWrap::new(key, label.clone(), chk)));
        }

        if let Some(ft) = &self.snapshot.file_transfer {
            layers.push(place_design(
                [415.0, 588.0, 568.0, 624.0],
                size,
                column![
                    text(ft.file_name.clone()).size(lbl_px).font(font_bold).color(skin::TEXT_ACTIVE),
                    text(t.percent(ft.overall_percent())).size(lbl_px).font(font_bold).color(STATUS_GOOD_COLOR),
                ],
            ));
        }

        if matches!(self.snapshot.launch_readiness(), Err(LaunchBlockReason::AllSameTeam)) {
            layers.push(place_design(
                [415.0, 534.0, 568.0, 586.0],
                size,
                text(t.everyone_on_same_team.clone()).size(lbl_px).font(font_bold).color(STATUS_WARN_COLOR),
            ));
        }
    }

    fn push_player_options_layers<'a, R: UiRenderer + 'static>(
        &'a self,
        layers: &mut Vec<Element<'a, Message, R>>,
        size: Size,
        sx: f32,
        sy: f32,
        bottom: f32,
        font_norm: Font,
    ) {
        let t = &self.snapshot.texts;
        let won = &self.assets.won;
        let st = &won.layout.staging;
        let is_host = self.snapshot.is_host;
        let is_random_map = self.snapshot.settings.game_mode == GameMode::RandomMap;
        // `PlayerOptionsCtrl.cfg`: the headings `BoldFont`, the rows `DefaultFont`
        let row_px = self.assets.fonts.get(LobbyFontId::Default).px(sy) as f32;
        let hy = st.player_header_y;
        let name_x0 = 605.0;
        let name_x1 = name_x0 + st.player_name_w;

        // Header labels (`PlayerOptionsCtrl.cfg`)
        layers.push(place_design(
            [name_x0, hy + 1.0, name_x1, hy + 18.0],
            size,
            self.won_label::<R>(&t.players_heading, LobbyFontId::Bold, sy, Color::WHITE),
        ));
        layers.push(place_design(
            [name_x1 + 10.0, hy + 1.0, name_x1 + 49.0, hy + 18.0],
            size,
            self.won_label::<R>(&t.team_heading, LobbyFontId::Bold, sy, Color::WHITE),
        ));
        layers.push(place_design(
            [845.0, hy + 1.0, 905.0, hy + 18.0],
            size,
            self.won_label::<R>(&t.citizens_heading, LobbyFontId::Bold, sy, Color::WHITE),
        ));
        layers.push(place_design(
            [908.0, hy + 1.0, 984.0, hy + 18.0],
            size,
            self.won_label::<R>(&t.observe, LobbyFontId::Bold, sy, Color::WHITE),
        ));

        // Keep all eight seats and any observer rows inside the panel above the banner.
        let observers = self.snapshot.observers.len().min(MAX_OBSERVER_SLOTS);
        let rows = MAX_PLAYER_SLOTS + observers;
        let last_height = if observers == 0 { 24.0 } else { 20.0 };
        let step = st.player_row_step.min((bottom - 5.0 - last_height - st.player_row_y0) / (rows - 1) as f32);
        // 8 player slot rows (`PlayerOptionsCtrl.cfg`)
        for (idx, slot) in self.snapshot.slots.iter().take(MAX_PLAYER_SLOTS).enumerate() {
            let y0 = st.player_row_y0 + idx as f32 * step;
            let y1 = y0 + 23.0;
            let active = slot.is_playing();
            let can_edit = self.can_edit_slot(idx);
            let can_edit_citizens = is_host && is_random_map;

            // Row number (`1.` .. `8.`)
            layers.push(place_design(
                [580.0, y0, 602.0, y1],
                size,
                container(text(format!("{}.", idx + 1)).size(row_px).font(font_norm).color(Color::WHITE))
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .align_x(alignment::Horizontal::Center)
                    .align_y(alignment::Vertical::Center),
            ));

            // Player Name / Slot Kind combo (`x = 605..755`)
            let slot_label = t.slot_label(&slot.kind);
            let show_kind_btn = is_host && idx > 0;
            let kind_msg = if is_host && !slot.kind.is_human() { Some(Message::CycleSlotKind(idx)) } else { None };
            let kind_combo: Element<'a, Message, R> =
                WonCombo::new(won.combo_button.clone(), slot_label.clone(), row_px, sx, sy, show_kind_btn)
                    .lobby_font(&self.fonts, self.assets.fonts.get(LobbyFontId::Default), sy)
                    .on_press_maybe(kind_msg)
                    .into();
            let kind_elem: Element<'a, Message, R> = if is_host && !slot.kind.is_human() {
                ProbeWrap::new(SLOT_KIND_KEYS[idx], slot_label, kind_combo).into()
            } else {
                kind_combo
            };
            layers.push(place_design([605.0, y0, 755.0, y1], size, kind_elem));

            if active {
                // Team combo (`x = 765..801`)
                let team_label = slot.team.label().to_owned();
                let team_combo: Element<'a, Message, R> =
                    WonCombo::new(won.combo_button.clone(), team_label.clone(), row_px, sx, sy, can_edit)
                        .lobby_font(&self.fonts, self.assets.fonts.get(LobbyFontId::Default), sy)
                        .on_press_maybe(can_edit.then_some(Message::CycleSlotTeam(idx)))
                        .into();
                layers.push(place_design(
                    [765.0, y0, 802.0, y1],
                    size,
                    ProbeWrap::new(SLOT_TEAM_KEYS[idx], team_label, team_combo),
                ));

                // Color swatch (`x = 812..835`)
                let swatch_color = self.snapshot.color(slot.color_idx);
                let mut swatch = button(Space::new().width(Length::Fill).height(Length::Fill))
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .padding(0)
                    .style(move |_, _| button::Style {
                        background: Some(swatch_color.into()),
                        border: Border { color: Color::WHITE, width: 1.0, radius: 0.0.into() },
                        ..Default::default()
                    });
                if can_edit {
                    swatch = swatch.on_press(Message::CycleSlotColor(idx));
                }
                layers.push(place_design(
                    [812.0, y0, 834.0, y0 + 22.0],
                    size,
                    ProbeWrap::new(SLOT_COLOR_KEYS[idx], String::new(), swatch),
                ));

                // Live per-slot CitizenCombo (`PlayerOptionsCtrl.cfg`: `1..=20`, host-only in RandomMap)
                let citizens_label = slot.citizens.clamp(1, 20).to_string();
                let citizens_combo: Element<'a, Message, R> =
                    WonCombo::new(won.combo_button.clone(), citizens_label.clone(), row_px, sx, sy, can_edit_citizens)
                        .lobby_font(&self.fonts, self.assets.fonts.get(LobbyFontId::Default), sy)
                        .on_press_maybe(can_edit_citizens.then_some(Message::CycleSlotCitizens(idx)))
                        .into();
                layers.push(place_design(
                    [845.0, y0, 895.0, y1],
                    size,
                    ProbeWrap::new(SLOT_CITIZENS_KEYS[idx], citizens_label, citizens_combo),
                ));
            }
            // Observe checkbox (`x = 915..935`) or Kick/Ban probes for non-host human when host
            if let SlotKind::Human { player_id, is_host: target_host, .. } = &slot.kind {
                if is_host && !*target_host {
                    let kick_btn: Element<'a, Message, R> =
                        WonButton::new(won.option_button.clone(), t.kick.clone(), (9.0 * sy).max(7.0), sx, sy)
                            .translucent(true)
                            .on_press(Message::KickPlayer(*player_id))
                            .into();
                    let ban_btn: Element<'a, Message, R> =
                        WonButton::new(won.option_button.clone(), t.ban.clone(), (9.0 * sy).max(7.0), sx, sy)
                            .translucent(true)
                            .on_press(Message::BanPlayer(*player_id))
                            .into();
                    layers.push(place_design(
                        [914.0, y0, 954.0, y1],
                        size,
                        ProbeWrap::new(SLOT_KICK_KEYS[idx], t.kick.clone(), kick_btn),
                    ));
                    layers.push(place_design(
                        [958.0, y0, 998.0, y1],
                        size,
                        ProbeWrap::new(SLOT_BAN_KEYS[idx], t.ban.clone(), ban_btn),
                    ));
                } else {
                    let obs: Element<'a, Message, R> =
                        WonCheck::<Message>::new(won.checkbox.clone(), slot.observing, String::new(), row_px, sx, sy)
                            .disabled(!slot.kind.is_local())
                            .on_press_maybe(slot.kind.is_local().then_some(Message::ToggleObserve(idx)))
                            .into();
                    layers.push(place_design(
                        [914.0, y0 + 1.0, 934.0, y1 + 1.0],
                        size,
                        ProbeWrap::new(SLOT_OBSERVE_KEYS[idx], String::new(), obs),
                    ));
                }
            }
        }

        // Optional observer rows (only rendered when host provides observers)
        for (idx, obs) in self.snapshot.observers.iter().take(MAX_OBSERVER_SLOTS).enumerate() {
            let y0 = st.player_row_y0 + (MAX_PLAYER_SLOTS + idx) as f32 * step;
            let label = t.observer_label(&obs.kind);
            let is_human_obs = matches!(obs.kind, ObserverKind::Human { .. });
            let kind_msg = if is_host && !is_human_obs { Some(Message::CycleObserverKind(idx)) } else { None };
            let combo: Element<'a, Message, R> =
                WonCombo::new(won.combo_button.clone(), label.clone(), row_px, sx, sy, is_host)
                    .lobby_font(&self.fonts, self.assets.fonts.get(LobbyFontId::Default), sy)
                    .on_press_maybe(kind_msg)
                    .into();
            layers.push(place_design(
                [605.0, y0, 755.0, y0 + 20.0],
                size,
                ProbeWrap::new(OBS_KIND_KEYS[idx], label, combo),
            ));
            if let ObserverKind::Human { player_id, ready, .. } = &obs.kind {
                if is_host {
                    let kb: Element<'a, Message, R> =
                        WonButton::new(won.option_button.clone(), t.kick.clone(), (9.0 * sy).max(7.0), sx, sy)
                            .on_press(Message::KickPlayer(*player_id))
                            .into();
                    let bb: Element<'a, Message, R> =
                        WonButton::new(won.option_button.clone(), t.ban.clone(), (9.0 * sy).max(7.0), sx, sy)
                            .on_press(Message::BanPlayer(*player_id))
                            .into();
                    layers.push(place_design(
                        [914.0, y0, 954.0, y0 + 20.0],
                        size,
                        ProbeWrap::new(OBS_KICK_KEYS[idx], t.kick.clone(), kb),
                    ));
                    layers.push(place_design(
                        [958.0, y0, 998.0, y0 + 20.0],
                        size,
                        ProbeWrap::new(OBS_BAN_KEYS[idx], t.ban.clone(), bb),
                    ));
                }
                let ready_w: Element<'a, Message, R> =
                    WonCheck::<Message>::new(won.checkbox.clone(), *ready, String::new(), row_px, sx, sy).into();
                layers.push(place_design(
                    [880.0, y0, 904.0, y0 + 20.0],
                    size,
                    ProbeWrap::new(OBS_READY_KEYS[idx], String::new(), ready_w),
                ));
            }
        }
    }
}

fn translucent_box_style(_theme: &iced_core::Theme) -> container::Style {
    container::Style { background: Some(skin::TRANSLUCENT_BG.into()), ..Default::default() }
}

fn transparent_input_style(_theme: &iced_core::Theme, _status: text_input::Status) -> text_input::Style {
    text_input::Style {
        background: Color::TRANSPARENT.into(),
        border: Border::default(),
        icon: Color::WHITE,
        placeholder: skin::TEXT_DISABLED,
        value: Color::WHITE,
        selection: ROW_SELECTED_BG,
    }
}

#[cfg(test)]
#[path = "won_staging_tests.rs"]
mod tests;
