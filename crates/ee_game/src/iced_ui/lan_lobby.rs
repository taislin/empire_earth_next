//! The LAN browser, Direct Connect, Options, Help, and the host and password forms.
//! The game room is owned by `won_staging`. The browser reads its snapshot through
//! `won/lan.rs` and sends actions to the lobby on the UI thread.

use ee_iced::{Element, ProbeWrap, UiRenderer};
use ee_won_lobby::lanview::{GameKey, HelpAction, HelpBrowserState, LanTab, LobbyOptionFlag, LobbyOptionsState};
use iced_core::{alignment, Border, Color, Font, Length, Size};
use iced_widget::{button, column, container, image, row, scrollable, text, text_input, Space};

use super::theme::{self, DESIGN};
use super::toolkit_text::{Face, FontCache};
use super::won::browser;
use super::won::fonts::{self as won_fonts, LobbyFontId, LobbyFonts};
use super::won::server_details::{self as info, Choice, Server};
use super::won::server_list::{self, Column};
use super::won::skin::{
    self, place_design, place_in_tab_bg, EtchedFrame3D, EtchedSeparator, NineSlicePanel, SunkenFrame3D, WonButton,
    WonCheck, WonCombo, WonSkinAssets, WonSpriteButton,
};

/// The form id iced claims for the LAN lobby.
pub const FORM_LAN_LOBBY: u32 = 30;

/// Game rows with a probe key.
pub const MAX_PROBED_GAMES: usize = 16;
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
const STATUS_OPEN_COLOR: Color = Color::from_rgb8(110, 225, 130);
const STATUS_PROGRESS_COLOR: Color = Color::from_rgb8(235, 175, 70);
const STATUS_FULL_COLOR: Color = Color::from_rgb8(220, 95, 95);
/// The lobby's game list selects in its SelectionColor: black (the rows' translucent backing turns black).
const ROW_SELECTED_BG: Color = Color::BLACK;
const INPUT_BG: Color = Color::from_rgba(0.0, 0.0, 0.0, 0.55);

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
    pub server_labels: server_list::Labels,
    pub game_info: info::Labels,
    /// `ServerListCtrl.IconName`, `.SkillName`, `.GameName`, `.GameAddress`, `.Players`, `.Ping`,
    /// `GameOptionsCtrl.StartingEpoch`, `.MapType`
    pub icon_name: String,
    pub skill_name: String,
    pub game_name: String,
    pub game_address: String,
    pub starting_epoch: String,
    pub map_type: String,
    pub players: String,
    pub ping: String,
    /// `LobbyGlobal.Add`, `.Remove`
    pub add: String,
    pub remove: String,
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
    /// `LobbyOptions.*`
    pub common_options_title: String,
    pub show_banners: String,
    pub lobby_sound_effects: String,
    pub chat_sound_effects: String,
    pub staging_sound_effects: String,
    pub lobby_music: String,
    pub show_games_in_progress: String,
    pub show_confirmations: String,
    pub default_tab_label: String,
    pub connection_speed_label: String,
    pub connection_speeds: Vec<String>,
    pub username_label: String,
    pub network_options_title: String,
    pub public_address_label: String,
    pub local_address_label: String,
    pub lan_broadcast_port_label: String,
    pub change_label: String,
    pub choose_network_adapter: String,
    pub reset_filters: String,
    pub restore_defaults: String,
    pub browser: browser::Labels,
}

impl Texts {
    /// The texts from a lookup by resource and name (`None`: no such text; it shows its id).
    pub fn read(lookup: impl Fn(&str, &str) -> Option<String>) -> Texts {
        let get = |r: &str, n: &str| lookup(r, n).unwrap_or_else(|| format!("{r}.{n}"));
        let connection_speeds = (1..=6).map_while(|n| lookup("LobbyOptions", &format!("Speed{n}"))).collect();
        Texts {
            title: get("LobbyGlobal", "Lan"),
            direct_connect: get("LobbyGlobal", "DirectConnect"),
            game_tab: get("LobbyGlobal", "Game"),
            options_tab: get("LobbyGlobal", "Options"),
            help_tab: get("LobbyGlobal", "Help"),
            logout: get("RootScreen", "Logout"),
            name: get("LobbyGlobal", "Name"),
            server_labels: server_list::Labels::read(get),
            game_info: info::Labels::read(get),
            list_summary: get("ServerListCtrl", "ListSummary"),
            icon_name: get("ServerListCtrl", "IconName"),
            skill_name: get("ServerListCtrl", "SkillName"),
            game_name: get("ServerListCtrl", "GameName"),
            game_address: get("ServerListCtrl", "GameAddress"),
            starting_epoch: get("GameOptionsCtrl", "StartingEpoch"),
            map_type: get("GameOptionsCtrl", "MapType"),
            players: get("ServerListCtrl", "Players"),
            ping: get("ServerListCtrl", "Ping"),
            add: get("LobbyGlobal", "Add"),
            remove: get("LobbyGlobal", "Remove"),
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
            common_options_title: get("LobbyOptions", "CommonOptionsTitle"),
            show_banners: get("LobbyOptions", "ShowBanners"),
            lobby_sound_effects: get("LobbyOptions", "LobbySoundEffects"),
            chat_sound_effects: get("LobbyOptions", "ChatSoundEffects"),
            staging_sound_effects: get("LobbyOptions", "StagingSoundEffects"),
            lobby_music: get("LobbyOptions", "LobbyMusic"),
            show_games_in_progress: get("LobbyOptions", "ShowGamesInProgress"),
            show_confirmations: get("LobbyOptions", "ShowConfirmations"),
            default_tab_label: get("LobbyOptions", "DefaultTab"),
            connection_speed_label: get("LobbyOptions", "ConnectionSpeed"),
            connection_speeds,
            username_label: get("LobbyOptions", "UsernamePrompt"),
            network_options_title: get("LobbyOptions", "NetworkOptionsTitle"),
            public_address_label: get("LobbyOptions", "PublicAddress"),
            local_address_label: get("LobbyOptions", "LocalAddress"),
            lan_broadcast_port_label: get("LobbyOptions", "LANBroadcastPort"),
            change_label: get("LobbyOptions", "Change"),
            choose_network_adapter: get("LobbyOptions", "ChooseNetworkAdapter"),
            reset_filters: get("LobbyOptions", "ResetFilters"),
            restore_defaults: get("LobbyOptions", "RestoreDefaults"),
            browser: browser::Labels::read(get),
        }
    }
}

/// The screen's view.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum ViewMode {
    #[default]
    Browser,
    CreateModal,
    PasswordPrompt,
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

/// One game LAN discovery or Direct Connect found.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LanGameRow {
    pub key: GameKey,
    pub name: String,
    pub address: String,
    pub players: u16,
    pub max_players: u16,
    pub ping: Option<u16>,
    pub has_password: bool,
    pub in_progress: bool,
    /// the lobby lets this player join it
    pub joinable: bool,
    /// the skill level (0 open .. 4 expert: the Skill column's icon)
    pub skill: u8,
    /// the row's details are open (the Icon column's open / closed arrow)
    pub details: info::Details,
    /// the Starting Epoch column's text (the game's starting epoch, in the lobby's words)
    pub starting_epoch: String,
    /// the Map Type column's text (the random map's type, or the game type's name)
    pub map_type: String,
}

impl LanGameRow {
    fn server(&self, tab: LanTab) -> Server {
        if tab == LanTab::DirectConnect {
            Server::Direct(self.key)
        } else {
            Server::Lan(self.key)
        }
    }
    fn target(&self, tab: LanTab) -> info::Target {
        info::Target { server: self.server(tab), name: self.name.clone() }
    }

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

/// What the screen reads from the lobby (UI thread).
pub trait LanLobbyHost {
    fn in_staging(&mut self) -> bool {
        false
    }
    fn texts(&mut self) -> Texts;
    fn active_tab(&mut self) -> LanTab {
        LanTab::Lan
    }
    fn player_name(&mut self) -> String;
    fn pending_pings(&mut self) -> usize {
        0
    }
    fn games(&mut self) -> Vec<LanGameRow>;
    fn direct_games(&mut self) -> Vec<LanGameRow> {
        Vec::new()
    }
    fn lobby_options(&mut self) -> LobbyOptionsState {
        LobbyOptionsState::default()
    }
    fn help_state(&mut self) -> HelpBrowserState {
        HelpBrowserState::default()
    }
}

/// The lobby's state as the screen shows it.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Snapshot {
    pub mode: ViewMode,
    pub active_tab: LanTab,
    pub in_staging: bool,
    pub texts: Texts,
    pub player_name: String,
    pub pending_pings: usize,
    pub games: Vec<LanGameRow>,
    pub direct_games: Vec<LanGameRow>,
    pub selected_game: Option<GameKey>,
    pub server_lists: [server_list::Filters; 2],
    pub options: LobbyOptionsState,
    pub help: HelpBrowserState,
}

impl Snapshot {
    pub fn read(host: &mut impl LanLobbyHost) -> Snapshot {
        Snapshot {
            mode: ViewMode::Browser,
            active_tab: host.active_tab(),
            in_staging: host.in_staging(),
            texts: host.texts(),
            player_name: host.player_name(),
            // The first snapshot has no selection. Later ones keep a clicked row in `refresh_snapshot`.
            selected_game: None,
            server_lists: Default::default(),
            games: host.games(),
            pending_pings: host.pending_pings(),
            direct_games: host.direct_games(),
            options: host.lobby_options(),
            help: host.help_state(),
        }
    }

    /// The active tab's game list (Direct Connect list on `DirectConnect`, else LAN list).
    pub fn active_games(&self) -> &[LanGameRow] {
        if self.active_tab == LanTab::DirectConnect {
            &self.direct_games
        } else {
            &self.games
        }
    }

    fn filters(&self) -> &server_list::Filters {
        &self.server_lists[usize::from(self.active_tab == LanTab::DirectConnect)]
    }

    fn visible_games(&self) -> Vec<(usize, &LanGameRow)> {
        self.filters().visible(self.active_games(), &self.texts.server_labels)
    }

    fn visible_key(&self, key: GameKey) -> Option<&LanGameRow> {
        self.active_games().iter().find(|g| g.key == key && self.filters().matches(*g, &self.texts.server_labels))
    }

    /// The selected game's row.
    pub fn selected(&self) -> Option<&LanGameRow> {
        let key = self.selected_game?;
        self.visible_key(key)
    }
}

/// The widgets' messages.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Message {
    SelectTab(LanTab),
    PlayerNameChanged(String),
    SelectGame(GameKey),
    AddDirectConnect,
    RemoveDirectConnect,
    RefreshGames,
    StopRefresh,
    ServerList(server_list::Edit),
    GameInfo(info::Event),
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
    ToggleOptionFlag(LobbyOptionFlag),
    CycleDefaultTab,
    CycleConnectionSpeed,
    CycleLanUsername,
    AddLanUsername,
    RemoveLanUsername,
    ChangeLanBroadcastPort,
    ChooseNetworkAdapter,
    ResetFilters,
    RestoreDefaults,
    HelpBack,
    HelpForward,
    HelpStop,
    HelpRefresh,
    HelpHome,
    HelpFindChanged(String),
    HelpToggleCaseSensitive,
    HelpFindNext,
    HelpFindPrev,
}

/// The lobby's actions the screen asks for (run on the UI thread, `won/lan.rs`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Action {
    Inspect(info::Target, info::Request),
    Preset(server_list::PresetChange),
    SelectTab(LanTab),
    AddDirectConnect,
    RemoveDirectConnect(GameKey),
    SetPlayerName(String),
    RefreshGames,
    StopRefresh,
    JoinGame { target: info::Target, password: String },
    HostGame { name: String, password: String },
    SetOptionFlag { flag: LobbyOptionFlag, value: bool },
    SetDefaultTab(String),
    SetConnectionSpeed(usize),
    AddLanUsername,
    RemoveLanUsername,
    ChangeLanBroadcastPort,
    ChooseNetworkAdapter,
    ResetFilters,
    RestoreDefaults,
    HelpAction(HelpAction),
    ExitLobby,
}

/// The screen's pictures.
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

/// The create form's fields.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct CreateGameForm {
    pub game_name: String,
    pub password: String,
}

/// The LAN lobby screen (graphics thread).
pub struct LanLobbyScreen {
    game_menu: info::Menu,
    assets: Assets,
    /// the toolkit fonts the lobby's texts are laid out and drawn with
    fonts: FontCache,
    snapshot: Snapshot,
    create_form: CreateGameForm,
    join_password: String,
    help_find_query: String,
    help_case_sensitive: bool,
}

impl LanLobbyScreen {
    /// The lobby's pictures to upload before the first frame ([`WonSkinAssets::preload_images`]).
    pub fn preload_images(&self) -> Vec<iced_core::image::Handle> {
        self.assets.won.preload_images()
    }

    /// The scale the frame is drawn at (the mono text is drawn where it is 1, see `won::fonts::lobby_text`).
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
        let create_form = CreateGameForm { game_name: snapshot.player_name.clone(), password: String::new() };
        LanLobbyScreen {
            assets,
            game_menu: Default::default(),
            fonts: FontCache::default(),
            snapshot,
            create_form,
            join_password: String::new(),
            help_find_query: String::new(),
            help_case_sensitive: false,
        }
    }

    /// A new snapshot on (re)open.
    pub fn set_snapshot(&mut self, snapshot: Snapshot) {
        self.join_password.clear();
        self.game_menu.close();
        self.snapshot = snapshot;
    }

    /// A changed snapshot: the open form and the selection stay while the lobby is still on its browser, and the
    /// name field keeps what is typed.
    pub fn refresh_snapshot(&mut self, mut snapshot: Snapshot) {
        let local_modal = matches!(self.snapshot.mode, ViewMode::CreateModal | ViewMode::PasswordPrompt);
        if local_modal && snapshot.mode == ViewMode::Browser {
            snapshot.mode = self.snapshot.mode;
        }
        snapshot.server_lists = std::mem::take(&mut self.snapshot.server_lists);
        if let Some(old) = self.snapshot.selected() {
            snapshot.selected_game = snapshot
                .visible_key(old.key)
                .filter(|row| {
                    row.server(snapshot.active_tab) == old.server(self.snapshot.active_tab) && row.name == old.name
                })
                .map(|row| row.key);
        }
        if snapshot.mode == ViewMode::PasswordPrompt
            && !snapshot.selected().is_some_and(|game| game.joinable && game.has_password)
        {
            self.join_password.clear();
            snapshot.mode = ViewMode::Browser;
        }
        // the name field is this screen's while it is open (the lobby keeps no empty name, so a field being
        // retyped would come back with its last letter)
        self.game_menu.retain(|target| {
            snapshot
                .active_games()
                .iter()
                .any(|g| g.server(snapshot.active_tab) == target.server && g.name == target.name)
        });
        snapshot.player_name = std::mem::take(&mut self.snapshot.player_name);
        self.snapshot = snapshot;
    }

    pub fn mode(&self) -> ViewMode {
        self.snapshot.mode
    }

    pub fn snapshot(&self) -> &Snapshot {
        &self.snapshot
    }

    pub fn create_form(&self) -> &CreateGameForm {
        &self.create_form
    }

    pub fn join_password(&self) -> &str {
        &self.join_password
    }

    /// One widget message: the screen's own state changes, and the lobby's actions it asks for.
    pub fn update(&mut self, msg: Message) -> Vec<Action> {
        if !matches!(msg, Message::GameInfo(_)) {
            self.game_menu.close();
        }
        match msg {
            Message::OpenCreateModal
            | Message::ConfirmCreateGame
            | Message::JoinSelectedGame
            | Message::ConfirmJoin
            | Message::PlayerNameChanged(_)
                if self.snapshot.in_staging =>
            {
                Vec::new()
            }
            Message::SelectTab(tab) => {
                if tab == LanTab::Game {
                    return self.snapshot.in_staging.then_some(Action::SelectTab(tab)).into_iter().collect();
                }
                if self.snapshot.active_tab != tab {
                    self.snapshot.selected_game = None;
                    self.snapshot.active_tab = tab;
                }
                vec![Action::SelectTab(tab)]
            }
            Message::PlayerNameChanged(name) => {
                let name: String = name.chars().take(MAX_NAME).collect();
                self.snapshot.player_name = name.clone();
                vec![Action::SetPlayerName(name)]
            }
            Message::GameInfo(event) => {
                if self.snapshot.mode != ViewMode::Browser
                    || !matches!(self.snapshot.active_tab, LanTab::Lan | LanTab::DirectConnect)
                {
                    return vec![];
                }
                let Some(game) = self.snapshot.active_games().iter().find(|g| {
                    g.server(self.snapshot.active_tab) == event.0.server
                        && g.name == event.0.name
                        && self.snapshot.visible_key(g.key).is_some()
                }) else {
                    return vec![];
                };
                if !self.game_menu.accept(&event, &game.details, !self.snapshot.in_staging && game.joinable) {
                    return vec![];
                }
                match event.1 {
                    Choice::Join | Choice::Activate => {
                        self.snapshot.selected_game = Some(game.key);
                        self.update(Message::JoinSelectedGame)
                    }
                    Choice::Remove => vec![Action::RemoveDirectConnect(game.key)],
                    Choice::Request(request) => vec![Action::Inspect(event.0, request)],
                    _ => vec![],
                }
            }
            Message::ServerList(edit) => {
                let tab = usize::from(self.snapshot.active_tab == LanTab::DirectConnect);
                let preset = self.snapshot.server_lists[tab].edit(edit);
                if self.snapshot.selected().is_none() {
                    self.snapshot.selected_game = None;
                }
                preset.map(Action::Preset).into_iter().collect()
            }
            Message::SelectGame(key) => {
                if self.snapshot.visible_key(key).is_some() {
                    self.snapshot.selected_game = Some(key);
                }
                Vec::new()
            }
            Message::AddDirectConnect => vec![Action::AddDirectConnect],
            Message::RemoveDirectConnect => {
                if self.snapshot.active_tab != LanTab::DirectConnect {
                    return Vec::new();
                }
                let Some(game) = self.snapshot.selected() else { return Vec::new() };
                vec![Action::RemoveDirectConnect(game.key)]
            }
            Message::StopRefresh => vec![Action::StopRefresh],
            Message::RefreshGames => vec![Action::RefreshGames],
            Message::JoinSelectedGame => {
                let Some(game) = self.snapshot.selected().filter(|g| g.joinable) else { return Vec::new() };
                if game.has_password {
                    self.join_password.clear();
                    self.snapshot.mode = ViewMode::PasswordPrompt;
                    return Vec::new();
                }
                vec![Action::JoinGame { target: game.target(self.snapshot.active_tab), password: String::new() }]
            }
            Message::JoinPasswordChanged(p) => {
                self.join_password = p.chars().take(MAX_PASSWORD).collect();
                Vec::new()
            }
            Message::ConfirmJoin => {
                if self.snapshot.mode != ViewMode::PasswordPrompt {
                    return vec![];
                }
                self.snapshot.mode = ViewMode::Browser;
                let password = std::mem::take(&mut self.join_password);
                let Some(game) = self.snapshot.selected().filter(|g| g.joinable && g.has_password) else {
                    return vec![];
                };
                vec![Action::JoinGame { target: game.target(self.snapshot.active_tab), password }]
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
            Message::ToggleOptionFlag(flag) => {
                let slot = match flag {
                    LobbyOptionFlag::ShowBanners => &mut self.snapshot.options.show_banners,
                    LobbyOptionFlag::LobbySoundEffects => &mut self.snapshot.options.lobby_sound_effects,
                    LobbyOptionFlag::ChatSoundEffects => &mut self.snapshot.options.chat_sound_effects,
                    LobbyOptionFlag::StagingSoundEffects => &mut self.snapshot.options.staging_sound_effects,
                    LobbyOptionFlag::LobbyMusic => &mut self.snapshot.options.lobby_music,
                    LobbyOptionFlag::ShowGamesInProgress => &mut self.snapshot.options.show_games_in_progress,
                    LobbyOptionFlag::ShowConfirmations => &mut self.snapshot.options.show_confirmations,
                };
                *slot = !*slot;
                vec![Action::SetOptionFlag { flag, value: *slot }]
            }
            Message::CycleDefaultTab => {
                let t = &self.snapshot.texts;
                let choices = [&t.title, &t.direct_connect, &t.options_tab, &t.help_tab];
                let cur = choices
                    .iter()
                    .position(|c| c.eq_ignore_ascii_case(&self.snapshot.options.default_tab))
                    .unwrap_or(0);
                let next = choices[(cur + 1) % choices.len()].clone();
                self.snapshot.options.default_tab = next.clone();
                vec![Action::SetDefaultTab(next)]
            }
            Message::CycleConnectionSpeed => {
                let count = self.snapshot.texts.connection_speeds.len().max(1);
                let next = (self.snapshot.options.connection_speed_index + 1) % count;
                self.snapshot.options.connection_speed_index = next;
                vec![Action::SetConnectionSpeed(next)]
            }
            Message::CycleLanUsername => {
                let names = &self.snapshot.options.usernames;
                if names.len() <= 1 {
                    return Vec::new();
                }
                let cur = names.iter().position(|n| n == &self.snapshot.options.selected_username).unwrap_or(0);
                let next = names[(cur + 1) % names.len()].clone();
                self.snapshot.options.selected_username = next.clone();
                self.snapshot.player_name = next.clone();
                vec![Action::SetPlayerName(next)]
            }
            Message::AddLanUsername => vec![Action::AddLanUsername],
            Message::RemoveLanUsername => vec![Action::RemoveLanUsername],
            Message::ChangeLanBroadcastPort => vec![Action::ChangeLanBroadcastPort],
            Message::ChooseNetworkAdapter => vec![Action::ChooseNetworkAdapter],
            Message::ResetFilters => {
                self.snapshot.server_lists = Default::default();
                vec![Action::ResetFilters]
            }
            Message::RestoreDefaults => {
                self.snapshot.server_lists = Default::default();
                vec![Action::RestoreDefaults]
            }
            Message::HelpBack => vec![Action::HelpAction(HelpAction::Back)],
            Message::HelpForward => vec![Action::HelpAction(HelpAction::Forward)],
            Message::HelpStop => vec![Action::HelpAction(HelpAction::Stop)],
            Message::HelpRefresh => vec![Action::HelpAction(HelpAction::Refresh)],
            Message::HelpHome => vec![Action::HelpAction(HelpAction::Home)],
            Message::HelpFindChanged(q) => {
                self.help_find_query = q.chars().take(80).collect();
                Vec::new()
            }
            Message::HelpToggleCaseSensitive => {
                self.help_case_sensitive = !self.help_case_sensitive;
                Vec::new()
            }
            Message::HelpFindNext => vec![Action::HelpAction(HelpAction::FindNext {
                query: self.help_find_query.clone(),
                case_sensitive: self.help_case_sensitive,
            })],
            Message::HelpFindPrev => vec![Action::HelpAction(HelpAction::FindPrev {
                query: self.help_find_query.clone(),
                case_sensitive: self.help_case_sensitive,
            })],
        }
    }

    /// The view at `size`.
    pub fn view<R: UiRenderer + 'static>(&self, size: Size) -> Element<'_, Message, R> {
        let (sx, sy) = (size.width / DESIGN.width, size.height / DESIGN.height);
        let t = &self.snapshot.texts;
        let mut layers: Vec<Element<'_, Message, R>> = Vec::new();
        match self.snapshot.mode {
            ViewMode::Browser => match self.snapshot.active_tab {
                LanTab::Options => self.push_options_layers(&mut layers, size, sx, sy),
                LanTab::Help => self.push_help_layers(&mut layers, size, sx, sy),
                _ => self.push_browser_layers(&mut layers, size),
            },
            ViewMode::CreateModal => {
                self.push_browser_layers(&mut layers, size);
                self.push_create_modal_layers(&mut layers, size, sx, sy);
            }
            ViewMode::PasswordPrompt => {
                self.push_browser_layers(&mut layers, size);
                self.push_password_layers(&mut layers, size, sx, sy);
            }
        }
        skin::won_root_chrome_tabs(
            &self.assets.won,
            size,
            [&t.title, &t.direct_connect, &t.game_tab, &t.options_tab, &t.help_tab],
            [
                Some("lan_tab_lan"),
                Some("lan_tab_direct"),
                Some("lan_tab_game"),
                Some("lan_tab_options"),
                Some("lan_tab_help"),
            ],
            [
                Some(Message::SelectTab(LanTab::Lan)),
                Some(Message::SelectTab(LanTab::DirectConnect)),
                self.snapshot.in_staging.then_some(Message::SelectTab(LanTab::Game)),
                Some(Message::SelectTab(LanTab::Options)),
                Some(Message::SelectTab(LanTab::Help)),
            ],
            self.snapshot.active_tab.index(),
            self.snapshot.in_staging,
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
    ) {
        let t = &self.snapshot.texts;
        let won = &self.assets.won;
        let lan = &won.layout.lan;
        // The tab bar and banner keep their native pixel sizes at every resolution.
        // Fit both rows of interactive headers inside the area between them.
        let tab_bg = won.layout.root.tab_bg;
        let sx = 1.0 + (size.width.round() - DESIGN.width) / (tab_bg[2] - tab_bg[0]);
        let sy = 1.0 + (size.height.round() - DESIGN.height) / (tab_bg[3] - tab_bg[1]);
        let is_direct = self.snapshot.active_tab == LanTab::DirectConnect;

        // Translucent 50% black backing + 2px sunken 3D frame over `bkg_fleet.jpg` (`ServerListCtrl.cfg`: `+Translucent`)
        layers.push(place_in_tab_bg(
            lan.list_frame,
            tab_bg,
            size,
            SunkenFrame3D { thickness: 2.0, fill: Some(skin::TRANSLUCENT_BG) },
        ));

        // Column header bar + filter combo row (`ServerListCtrl.cfg`)
        layers.push(place_in_tab_bg(lan.list_header, tab_bg, size, self.view_list_header(sx, sy, is_direct)));
        // the Skill header's own 1-pixel rule down its left side, through the filter row (`ServerListCtrl.cfg`
        // `Container Skill`: `RectangleComponent Rect { OutlineColor: (STD,Text); Width: 1 }`, SameLeft SameHeight)
        let skill_x = lan.list_header[0] + lan.col_icon_w;
        layers.push(place_in_tab_bg(
            [skill_x, lan.list_header[1], skill_x + 1.0, lan.list_header[3]],
            tab_bg,
            size,
            container(Space::new().width(Length::Fill).height(Length::Fill))
                .width(Length::Fill)
                .height(Length::Fill)
                .style(|_| container::Style { background: Some(Color::WHITE.into()), ..Default::default() }),
        ));

        // Game list area directly over `bkg_fleet.jpg`
        layers.push(place_in_tab_bg(lan.list_body, tab_bg, size, self.view_games_list(sx, sy, is_direct)));

        // Bottom-left summary (`Games: 0 (0)`)
        let pending = self.snapshot.pending_pings;
        let (refresh, summary) = t.server_labels.status(
            pending,
            &t.refresh_list,
            &t.list_summary,
            self.snapshot.visible_games().len(),
            &self.snapshot.active_games().len().to_string(),
        );
        layers.push(place_in_tab_bg(
            lan.list_summary,
            tab_bg,
            size,
            // the summary label's text (DefaultFont) 2 below the label's top, as the lobby draws it
            container(self.lobby_cell(&summary, LobbyFontId::Default, Color::WHITE, 0.0, sy))
                .padding(iced_core::Padding { top: (2.0 * sy).round(), ..iced_core::Padding::ZERO }),
        ));

        if is_direct {
            // Direct Connect `Add` and `Remove` buttons (`DirectConnectCtrl.cfg`)
            let add_btn: Element<'_, Message, R> =
                self.option_button(t.add.clone(), sx, sy).translucent(true).on_press(Message::AddDirectConnect).into();
            layers.push(place_in_tab_bg(
                lan.btn_add,
                tab_bg,
                size,
                ProbeWrap::new("lan_dc_add", t.add.clone(), add_btn),
            ));

            let has_sel = self.snapshot.selected().is_some();
            let remove_btn: Element<'_, Message, R> = self
                .option_button(t.remove.clone(), sx, sy)
                .translucent(true)
                .disabled(!has_sel)
                .on_press_maybe(has_sel.then_some(Message::RemoveDirectConnect))
                .into();
            layers.push(place_in_tab_bg(
                lan.btn_remove,
                tab_bg,
                size,
                ProbeWrap::new("lan_dc_remove", t.remove.clone(), remove_btn),
            ));
        } else {
            // Subtle inline LAN player name field (keeps `lan_player_name` probe & live input working)
            let name_input = text_input("", &self.snapshot.player_name)
                .on_input_maybe((!self.snapshot.in_staging).then_some(Message::PlayerNameChanged))
                .size((11.0 * sy).max(8.0))
                .font(normal())
                .padding([2.0 * sy, 5.0 * sx])
                .style(subtle_input_style);
            layers.push(place_in_tab_bg(
                lan.player_name,
                tab_bg,
                size,
                ProbeWrap::new("lan_player_name", self.snapshot.player_name.clone(), name_input),
            ));
        }

        // Bottom-right three `OptionButtons.png` buttons: Join Game, Host Game, Refresh List
        let joinable = !self.snapshot.in_staging && self.snapshot.selected().is_some_and(|g| g.joinable);
        let join_btn: Element<'_, Message, R> = self
            .option_button(t.join_game.clone(), sx, sy)
            .translucent(true)
            .disabled(!joinable)
            .on_press_maybe(joinable.then_some(Message::JoinSelectedGame))
            .into();
        layers.push(place_in_tab_bg(
            lan.btn_join,
            tab_bg,
            size,
            ProbeWrap::new("lan_join", t.join_game.clone(), join_btn),
        ));

        let host_btn: Element<'_, Message, R> = self
            .option_button(t.host_game.clone(), sx, sy)
            .translucent(true)
            .disabled(self.snapshot.in_staging)
            .on_press_maybe((!self.snapshot.in_staging).then_some(Message::OpenCreateModal))
            .into();
        layers.push(place_in_tab_bg(
            lan.btn_host,
            tab_bg,
            size,
            ProbeWrap::new("lan_host", t.host_game.clone(), host_btn),
        ));

        let refresh_btn: Element<'_, Message, R> = self
            .option_button(refresh.to_owned(), sx, sy)
            .translucent(true)
            .on_press(if pending == 0 { Message::RefreshGames } else { Message::StopRefresh })
            .into();
        layers.push(place_in_tab_bg(
            lan.btn_refresh,
            tab_bg,
            size,
            ProbeWrap::new("lan_refresh", refresh.to_owned(), refresh_btn),
        ));
    }

    fn push_options_layers<'a, R: UiRenderer + 'static>(
        &'a self,
        layers: &mut Vec<Element<'a, Message, R>>,
        size: Size,
        sx: f32,
        sy: f32,
    ) {
        let t = &self.snapshot.texts;
        let o = &self.snapshot.options;
        let won = &self.assets.won;
        let opt = &won.layout.options;
        let lbl_px = self.assets.fonts.get(LobbyFontId::Default).px(sy) as f32;
        let default = self.assets.fonts.get(LobbyFontId::Default);

        // Outer 2px sunken frame (`CommonOptions.cfg` `Frame`) over full-brightness `bkg_fleet.jpg`
        layers.push(place_design(opt.outer_frame, size, SunkenFrame3D { thickness: 2.0, fill: None }));

        // ---- Common Options framed group (`MSEtchedFrameGroup`)
        layers.push(place_design(opt.common_frame, size, EtchedFrame3D { fill: Some(skin::TRANSLUCENT_BG) }));
        layers.push(place_design(
            opt.common_title,
            size,
            self.lobby_cell(&t.common_options_title, LobbyFontId::Title, skin::TEXT_ACTIVE, 0.0, sy),
        ));

        let checks: [(&'static str, LobbyOptionFlag, bool, &str); 7] = [
            ("lan_opt_banners", LobbyOptionFlag::ShowBanners, o.show_banners, &t.show_banners),
            ("lan_opt_lobby_sfx", LobbyOptionFlag::LobbySoundEffects, o.lobby_sound_effects, &t.lobby_sound_effects),
            ("lan_opt_chat_sfx", LobbyOptionFlag::ChatSoundEffects, o.chat_sound_effects, &t.chat_sound_effects),
            (
                "lan_opt_staging_sfx",
                LobbyOptionFlag::StagingSoundEffects,
                o.staging_sound_effects,
                &t.staging_sound_effects,
            ),
            ("lan_opt_music", LobbyOptionFlag::LobbyMusic, o.lobby_music, &t.lobby_music),
            (
                "lan_opt_in_progress",
                LobbyOptionFlag::ShowGamesInProgress,
                o.show_games_in_progress,
                &t.show_games_in_progress,
            ),
            ("lan_opt_confirm", LobbyOptionFlag::ShowConfirmations, o.show_confirmations, &t.show_confirmations),
        ];
        for (i, (key, flag, checked, label)) in checks.into_iter().enumerate() {
            let y0 = opt.check_y0 + (i as f32) * opt.check_step;
            let chk: Element<'_, Message, R> =
                WonCheck::new(won.checkbox.clone(), checked, label.to_owned(), lbl_px, sx, sy)
                    .lobby_font(&self.fonts, default, sy)
                    .on_press_maybe(Some(Message::ToggleOptionFlag(flag)))
                    .into();
            layers.push(place_design(
                [opt.check_x0, y0, opt.check_x1, y0 + opt.check_h],
                size,
                ProbeWrap::new(key, label.to_owned(), chk),
            ));
        }

        // Right column of Common Options: Default Tab, Connection Speed, Username + Add/Remove
        let default_tab_val = if o.default_tab.is_empty() { t.title.clone() } else { o.default_tab.clone() };
        let tab_combo: Element<'_, Message, R> =
            WonCombo::new(won.combo_button.clone(), default_tab_val.clone(), lbl_px, sx, sy, true)
                .lobby_font(&self.fonts, default, sy)
                .on_press_maybe(Some(Message::CycleDefaultTab))
                .into();
        layers.push(place_design(
            opt.default_tab_combo,
            size,
            ProbeWrap::new("lan_opt_default_tab", default_tab_val, tab_combo),
        ));
        layers.push(place_design(
            opt.default_tab_label,
            size,
            container(
                text(t.default_tab_label.trim_end_matches(':').to_owned())
                    .size(lbl_px)
                    .font(normal())
                    .color(Color::WHITE),
            )
            .width(Length::Fill)
            .height(Length::Fill)
            .align_y(alignment::Vertical::Center),
        ));

        let speed_val = t
            .connection_speeds
            .get(o.connection_speed_index)
            .or_else(|| t.connection_speeds.first())
            .cloned()
            .unwrap_or_default();
        let speed_combo: Element<'_, Message, R> =
            WonCombo::new(won.combo_button.clone(), speed_val.clone(), lbl_px, sx, sy, true)
                .lobby_font(&self.fonts, default, sy)
                .on_press_maybe(Some(Message::CycleConnectionSpeed))
                .into();
        layers.push(place_design(opt.speed_combo, size, ProbeWrap::new("lan_opt_speed", speed_val, speed_combo)));
        layers.push(place_design(
            opt.speed_label,
            size,
            container(
                text(t.connection_speed_label.trim_end_matches(':').to_owned())
                    .size(lbl_px)
                    .font(normal())
                    .color(Color::WHITE),
            )
            .width(Length::Fill)
            .height(Length::Fill)
            .align_y(alignment::Vertical::Center),
        ));

        let user_val = if o.selected_username.is_empty() {
            self.snapshot.player_name.clone()
        } else {
            o.selected_username.clone()
        };
        let user_combo: Element<'_, Message, R> =
            WonCombo::new(won.combo_button.clone(), user_val.clone(), lbl_px, sx, sy, true)
                .lobby_font(&self.fonts, default, sy)
                .on_press_maybe(Some(Message::CycleLanUsername))
                .into();
        layers.push(place_design(opt.username_combo, size, ProbeWrap::new("lan_opt_username", user_val, user_combo)));
        layers.push(place_design(
            opt.username_label,
            size,
            container(
                text(t.username_label.trim_end_matches(':').to_owned()).size(lbl_px).font(normal()).color(Color::WHITE),
            )
            .width(Length::Fill)
            .height(Length::Fill)
            .align_y(alignment::Vertical::Center),
        ));

        let add_user_btn: Element<'_, Message, R> =
            self.option_button(t.add.clone(), sx, sy).translucent(true).on_press(Message::AddLanUsername).into();
        layers.push(place_design(
            opt.btn_add_user,
            size,
            ProbeWrap::new("lan_opt_user_add", t.add.clone(), add_user_btn),
        ));

        let remove_user_btn: Element<'_, Message, R> =
            self.option_button(t.remove.clone(), sx, sy).translucent(true).on_press(Message::RemoveLanUsername).into();
        layers.push(place_design(
            opt.btn_remove_user,
            size,
            ProbeWrap::new("lan_opt_user_remove", t.remove.clone(), remove_user_btn),
        ));

        // ---- Advanced Network Options framed group (`MSEtchedFrameGroup`)
        layers.push(place_design(opt.network_frame, size, EtchedFrame3D { fill: Some(skin::TRANSLUCENT_BG) }));
        layers.push(place_design(
            opt.network_title,
            size,
            self.lobby_cell(&t.network_options_title, LobbyFontId::Title, skin::TEXT_ACTIVE, 0.0, sy),
        ));
        layers.push(place_design(
            opt.public_addr,
            size,
            text(format!("{} {}", t.public_address_label, o.public_address))
                .size(lbl_px)
                .font(normal())
                .color(Color::WHITE),
        ));
        layers.push(place_design(
            opt.local_addr,
            size,
            text(format!("{} {}", t.local_address_label, o.local_address))
                .size(lbl_px)
                .font(normal())
                .color(Color::WHITE),
        ));
        layers.push(place_design(
            opt.broadcast_port,
            size,
            container(
                text(format!("{} {}", t.lan_broadcast_port_label, o.lan_broadcast_port))
                    .size(lbl_px)
                    .font(normal())
                    .color(Color::WHITE),
            )
            .width(Length::Fill)
            .height(Length::Fill)
            .align_y(alignment::Vertical::Center),
        ));

        let change_port_btn: Element<'_, Message, R> = self
            .option_button(t.change_label.clone(), sx, sy)
            .translucent(true)
            .on_press(Message::ChangeLanBroadcastPort)
            .into();
        layers.push(place_design(
            opt.btn_change_port,
            size,
            ProbeWrap::new("lan_opt_change_port", t.change_label.clone(), change_port_btn),
        ));

        let adapter_btn: Element<'_, Message, R> = self
            .option_button(t.choose_network_adapter.clone(), sx, sy)
            .translucent(true)
            .on_press(Message::ChooseNetworkAdapter)
            .into();
        layers.push(place_design(
            opt.btn_choose_adapter,
            size,
            ProbeWrap::new("lan_opt_adapter", t.choose_network_adapter.clone(), adapter_btn),
        ));

        // ---- Bottom-right Reset Filters / Restore Defaults buttons
        let reset_btn: Element<'_, Message, R> = self
            .option_button(t.reset_filters.clone(), sx, sy)
            .translucent(true)
            .on_press(Message::ResetFilters)
            .into();
        layers.push(place_design(
            opt.btn_reset_filters,
            size,
            ProbeWrap::new("lan_opt_reset_filters", t.reset_filters.clone(), reset_btn),
        ));

        let restore_btn: Element<'_, Message, R> = self
            .option_button(t.restore_defaults.clone(), sx, sy)
            .translucent(true)
            .on_press(Message::RestoreDefaults)
            .into();
        layers.push(place_design(
            opt.btn_restore_defaults,
            size,
            ProbeWrap::new("lan_opt_restore_defaults", t.restore_defaults.clone(), restore_btn),
        ));
    }

    fn push_help_layers<'a, R: UiRenderer + 'static>(
        &'a self,
        layers: &mut Vec<Element<'a, Message, R>>,
        size: Size,
        sx: f32,
        sy: f32,
    ) {
        let page = browser::View {
            labels: &self.snapshot.texts.browser,
            state: &self.snapshot.help,
            fonts: &self.fonts,
            lobby_fonts: &self.assets.fonts,
            won: &self.assets.won,
            query: &self.help_find_query,
            case_sensitive: self.help_case_sensitive,
            internet: false,
            selected: None,
            status: &self.snapshot.help.status,
        };
        layers.extend(page.layers(size, sx, sy).into_iter().map(|layer| {
            layer.map(|event| match event {
                browser::Event::Back => Message::HelpBack,
                browser::Event::Forward => Message::HelpForward,
                browser::Event::Stop => Message::HelpStop,
                browser::Event::Refresh => Message::HelpRefresh,
                browser::Event::Home => Message::HelpHome,
                browser::Event::FindChanged(q) => Message::HelpFindChanged(q),
                browser::Event::FindNext => Message::HelpFindNext,
                browser::Event::FindPrev => Message::HelpFindPrev,
                browser::Event::ToggleCaseSensitive => Message::HelpToggleCaseSensitive,
            })
        }));
    }

    fn view_list_header<'a, R: UiRenderer + 'static>(
        &'a self,
        sx: f32,
        sy: f32,
        is_direct: bool,
    ) -> Element<'a, Message, R> {
        let t = &self.snapshot.texts;
        let won = &self.assets.won;

        let header = server_list::Header {
            filters: self.snapshot.filters(),
            labels: &t.server_labels,
            skin: won,
            scale: [sx, sy],
            message: Message::ServerList,
        };
        let col_cell = |col: Column, label: &str, w: Length| -> Element<'a, Message, R> {
            let title = header.filters.title(col, label);
            let hdr_bg = NineSlicePanel::new(won.header_button.frames[0].clone(), 1.0, 1.0);
            // the header button's text (DefaultFont) 12 in and 6 down, as the lobby's TransparentHeader draws it
            let hdr_lbl =
                container(self.lobby_cell(&title, LobbyFontId::Default, Color::WHITE, (12.0 * sx).round(), sy))
                    .width(Length::Fill)
                    .height(Length::Fill)
                    .clip(true)
                    .padding(iced_core::Padding { top: (6.0 * sy).round(), ..iced_core::Padding::ZERO });
            let top_btn = container(iced_widget::Stack::new().push(hdr_bg).push(hdr_lbl))
                .width(Length::Fill)
                .height(Length::Fixed(27.0 * sy))
                .style(|_| container::Style { background: Some(skin::TRANSLUCENT_BG.into()), ..Default::default() });
            header.cell(col, label, w, top_btn.into())
        };

        let lan = &won.layout.lan;
        let cols: Element<'a, Message, R> = if is_direct {
            row![
                col_cell(Column::Icon, &t.icon_name, Length::Fixed(lan.col_icon_w * sx)),
                col_cell(Column::Skill, &t.skill_name, Length::Fixed(lan.col_skill_w * sx)),
                col_cell(Column::Name, &t.game_name, Length::Fill),
                col_cell(Column::Address, &t.game_address, Length::Fixed(lan.col_address_w * sx)),
                col_cell(Column::Epoch, &t.starting_epoch, Length::Fixed(150.0 * sx)),
                col_cell(Column::MapType, &t.map_type, Length::Fixed(150.0 * sx)),
                col_cell(Column::Players, &t.players, Length::Fixed(lan.col_players_w * sx)),
                col_cell(Column::Ping, &t.ping, Length::Fixed(lan.col_ping_w * sx)),
                Space::new().width(Length::Fixed(4.0 * sx)),
            ]
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
        } else {
            row![
                col_cell(Column::Icon, &t.icon_name, Length::Fixed(lan.col_icon_w * sx)),
                col_cell(Column::Skill, &t.skill_name, Length::Fixed(lan.col_skill_w * sx)),
                col_cell(Column::Name, &t.game_name, Length::Fill),
                col_cell(Column::Epoch, &t.starting_epoch, Length::Fixed(150.0 * sx)),
                col_cell(Column::MapType, &t.map_type, Length::Fixed(150.0 * sx)),
                col_cell(Column::Players, &t.players, Length::Fixed(lan.col_players_w * sx)),
                Space::new().width(Length::Fixed(4.0 * sx)),
            ]
            .width(Length::Fill)
            .height(Length::Fill)
            .into()
        };

        container(cols)
            .width(Length::Fill)
            .height(Length::Fill)
            .style(|_| container::Style {
                border: Border { color: Color::WHITE, width: 1.0, radius: 0.0.into() },
                ..Default::default()
            })
            .into()
    }

    /// A lobby text (`won::fonts::lobby_text`) at `(x, y)` from its cell's top-left, design pixels.
    fn lobby_cell<'a, R: UiRenderer + 'static>(
        &self,
        content: &str,
        font: LobbyFontId,
        color: Color,
        x: f32,
        sy: f32,
    ) -> Element<'a, Message, R> {
        let lobby = self.assets.fonts.get(font);
        let label: Element<'a, Message, R> = match won_fonts::lobby_text(&self.fonts, lobby, sy, content, color) {
            Some(t) => t.into(),
            None => text(content.to_owned())
                .size(lobby.px(sy) as f32)
                .font(if lobby.bold { bold() } else { normal() })
                .color(color)
                .into(),
        };
        container(label).padding(iced_core::Padding { left: x, ..iced_core::Padding::ZERO }).into()
    }

    /// The game list's rows as the lobby's `ServerDetailsItem` paints them (`srvlistctl.rs` `paint_column`): each
    /// row the list font's height (or the details arrow's, 16) plus 2 tall, from the list area's top-left 2 pixels
    /// in; the columns the header's (`ServerListCtrl.cfg`: Icon 40, Skill 50, GameName the rest, Address 140 on the
    /// Direct Connect tab, Epoch and MapType 150, NumPlayers 70, Ping 50 but on the LAN tab). Icon: the details
    /// arrow at 15 and the game's icon (the password's) at 0, centred in the row; Skill: its icon below 5; GameName
    /// in the bold font at 5; Address, Epoch and MapType at 0; NumPlayers centred. The text is the list's colour
    /// (grey for a game in progress); the selected row black (the lobby's SelectionColor).
    fn view_games_list<'a, R: UiRenderer + 'static>(
        &'a self,
        sx: f32,
        sy: f32,
        is_direct: bool,
    ) -> Element<'a, Message, R> {
        let won = &self.assets.won;
        let lan = &won.layout.lan;
        let default_font = self.assets.fonts.get(LobbyFontId::Default);
        let line_h = self.fonts.get(Face::Sans, default_font.px(sy), false).map_or(16.0, |f| f.line_height() as f32);
        let row_h = (line_h.max(16.0 * sy) + 2.0 * sy).round();
        let icon = 16.0 * sy;
        let icon_y = ((row_h - icon) / 2.0).floor();
        let mut rows = column![].width(Length::Fill);
        for (idx, (_, game)) in self.snapshot.visible_games().into_iter().enumerate() {
            let selected = self.snapshot.selected_game == Some(game.key);
            let color = if game.in_progress { won.layout.skin.text_disabled } else { Color::WHITE };
            let at = |x: f32, y: f32, e: Element<'a, Message, R>| -> Element<'a, Message, R> {
                container(e).padding(iced_core::Padding { left: x, top: y, ..iced_core::Padding::ZERO }).into()
            };
            let picture = |h: &iced_core::image::Handle| -> Element<'a, Message, R> {
                image(h.clone())
                    .width(Length::Fixed(icon))
                    .height(Length::Fixed(icon))
                    .filter_method(iced_core::image::FilterMethod::Nearest)
                    .into()
            };
            let info = info::Row {
                target: game.target(self.snapshot.active_tab),
                joinable: !self.snapshot.in_staging && game.joinable,
                details: &game.details,
                map: &game.map_type,
                labels: &self.snapshot.texts.game_info,
                menu: &self.game_menu,
                skin: won,
                scale: [sx, sy],
                message: Message::GameInfo,
            };
            let arrow = if game.details.show { &won.game_open_icon } else { &won.game_closed_icon };
            let mut icon_cell = iced_widget::Stack::new().push(at((15.0 * sx).round(), icon_y, picture(arrow)));
            if game.has_password {
                icon_cell = icon_cell.push(at(0.0, icon_y, picture(&won.password_icon)));
            }
            let skill_cell: Element<'a, Message, R> = match game.skill {
                s @ 1..=4 => at(0.0, icon_y, picture(&won.skill_icons[usize::from(s) - 1])),
                _ => Space::new().into(),
            };
            let players = format!("{}/{}", game.players, game.max_players);
            let players_w =
                self.fonts.get(Face::Sans, default_font.px(sy), false).map_or(0.0, |f| f.measure(&players) as f32);
            let players_x = ((lan.col_players_w * sx - players_w) / 2.0).floor().max(0.0);
            let cell = |w: Length, e: Element<'a, Message, R>| -> Element<'a, Message, R> {
                container(e).width(w).height(Length::Fill).clip(true).into()
            };
            let fixed = |w: f32| Length::Fixed((w * sx).round());
            let mut cells = row![
                info.toggle(cell(fixed(lan.col_icon_w), icon_cell.into()), idx == 0),
                cell(fixed(lan.col_skill_w), skill_cell),
                cell(Length::Fill, self.lobby_cell(&game.name, LobbyFontId::Bold, color, (5.0 * sx).round(), sy)),
            ];
            if is_direct {
                cells = cells.push(cell(
                    fixed(lan.col_address_w),
                    self.lobby_cell(&game.address, LobbyFontId::Default, color, 0.0, sy),
                ));
            }
            cells = cells
                .push(cell(fixed(150.0), self.lobby_cell(&game.starting_epoch, LobbyFontId::Default, color, 0.0, sy)))
                .push(cell(fixed(150.0), self.lobby_cell(&game.map_type, LobbyFontId::Default, color, 0.0, sy)))
                .push(cell(
                    fixed(lan.col_players_w),
                    self.lobby_cell(&players, LobbyFontId::Default, color, players_x, sy),
                ));
            if is_direct {
                let ping = if game.details.pinging {
                    self.snapshot.texts.game_info.pinging.clone()
                } else {
                    game.ping.map_or_else(String::new, |p| p.to_string())
                };
                cells = cells
                    .push(cell(fixed(lan.col_ping_w), self.lobby_cell(&ping, LobbyFontId::Default, color, 0.0, sy)));
            }
            // the header's 4-pixel end, less the list's 2-pixel inset
            cells = cells.push(Space::new().width(fixed(2.0)));
            let content = cells.width(Length::Fill).height(Length::Fixed(row_h));

            let row_button: Element<'_, Message, R> = info
                .button(content, Message::SelectGame(game.key), selected)
                .style(move |_, _| button::Style {
                    background: Some(if selected { ROW_SELECTED_BG } else { Color::TRANSPARENT }.into()),
                    text_color: Color::WHITE,
                    ..Default::default()
                })
                .into();
            rows = rows.push(info.wrap(
                idx == 0,
                match GAME_ROW_KEYS.get(idx) {
                    Some(&key) => ProbeWrap::new(key, game.name.clone(), row_button).into(),
                    None => row_button,
                },
            ));
        }
        container(scrollable(rows).width(Length::Fill).height(Length::Fill))
            .padding(iced_core::Padding {
                left: (2.0 * sx).round(),
                top: (2.0 * sy).round(),
                ..iced_core::Padding::ZERO
            })
            .into()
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
        let create_btn: Element<'_, Message, R> = self
            .option_button(t.create_game.clone(), sx, sy)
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
            self.option_button(t.cancel.clone(), sx, sy).translucent(true).on_press(Message::CancelCreateGame).into();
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

        layers.push(place_design(
            won.layout.lan.password_modal,
            size,
            NineSlicePanel::new(won.dialog_back.clone(), sx, sy),
        ));
        // the lobby's PasswordDialog at 1024 x 768 (measured from its frame: GenericDialog.cfg's title, close button
        // and rule as every lobby prompt draws them): the title (TitleFont) 30 in and 8 down, the close button 30 in
        // from the right and 10 down, the etched rule 27 down from 25 in to 55 from the right, the password input
        // (no label, a 2-pixel sunken bevel) the dialog's width, OK and Cancel (100 x 29) below it 10 apart
        let [left, top, right, _] = won.layout.lan.password_modal;
        layers.push(place_design(
            [left + 30.0, top + 8.0, right - 57.0, top + 28.0],
            size,
            self.lobby_cell(&t.password_title, LobbyFontId::Title, Color::WHITE, 0.0, sy),
        ));
        layers.push(place_design(
            [right - 50.0, top + 10.0, right - 30.0, top + 30.0],
            size,
            WonSpriteButton::new(won.close_button.clone(), Some(Message::CancelJoin)),
        ));
        layers.push(place_design([left + 25.0, top + 27.0, right - 55.0, top + 30.0], size, EtchedSeparator));
        let input_rect = [407.0, 363.0, 617.0, 384.0];
        layers.push(place_design(input_rect, size, SunkenFrame3D { thickness: 2.0, fill: Some(Color::BLACK) }));
        let field = text_input("", &self.join_password)
            .on_input(Message::JoinPasswordChanged)
            .on_submit(Message::ConfirmJoin)
            .secure(true)
            .size(self.assets.fonts.get(LobbyFontId::Default).px(sy) as f32)
            .font(normal())
            .padding([2.0 * sy, 4.0 * sx])
            .style(browser::black_input_style);
        layers.push(place_design(
            input_rect,
            size,
            ProbeWrap::new("lan_join_password", self.join_password.clone(), field),
        ));

        let ok_btn: Element<'_, Message, R> =
            self.option_button(t.ok.clone(), sx, sy).on_press(Message::ConfirmJoin).into();
        layers.push(place_design(
            [407.0, 394.0, 507.0, 423.0],
            size,
            ProbeWrap::new("lan_join_confirm", t.ok.clone(), ok_btn),
        ));

        let cancel_btn: Element<'_, Message, R> =
            self.option_button(t.cancel.clone(), sx, sy).on_press(Message::CancelJoin).into();
        layers.push(place_design(
            [517.0, 394.0, 617.0, 423.0],
            size,
            ProbeWrap::new("lan_join_cancel", t.cancel.clone(), cancel_btn),
        ));
    }
}

fn bold() -> Font {
    theme::sans(iced_core::font::Weight::Bold)
}

fn normal() -> Font {
    theme::sans(iced_core::font::Weight::Normal)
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
