//! The LAN lobby as an outside UI sees it (the iced screens, docs/progress/iced-migration-plan.md phase 2 item 4):
//! typed reads of the lobby's LAN state and the actions a screen performs, over the objects the old GUI drives
//! (LanLogic, StagingLogic, the model's games and clients, the EE game's slots and options). Nothing here is a
//! handle: games are keyed by their address, clients by their id, slots by their index.
//!
//! UI thread only. An action may leave a dialog on the stack until a later pass of the game pump.

mod account;
pub mod server;
pub use crate::account_validation::is_valid_birth_date;
pub use account::{
    account_profile, login_names, request_profile, submit_account, AccountHelp, AccountProfile, AccountRequest,
    LoginNames, ProfileUpdate,
};

use crate::eegame::{EeGameRef, EeWonEeGameCall as G};
use crate::lanobj::LanChatLine;
use crate::modelobj::{self, EeWonModelCall as MC, EeWonModelField as MF, ModelText};

/// The current server banner, after its download to the local WON cache has completed.
/// The image and destination belong to the session. A new download can reuse the same path.
#[derive(Clone, Debug)]
pub struct Promotion {
    pub image: std::path::PathBuf,
    pub link: String,
}

/// A disabled or absent promotion uses the bundled artwork.
pub fn promotion() -> Option<std::sync::Arc<Promotion>> {
    let banner = crate::gameprv::promotion()?;
    prefs_flag(crate::prefsobj::EeWonPrefsFlag::CrossPromotion).then_some(banner)
}

/// A LAN game's key: its address's six wire bytes (the IP address and the game's port).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct GameKey(pub [u8; 6]);

/// A client's id in the current game (the host's numbering).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ClientId(pub u16);

/// Active top tab of the WON LAN screen (`LanScreen.cfg` `TabCtrl` order).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LanTab {
    #[default]
    Lan = 0,
    DirectConnect = 1,
    Game = 2,
    Options = 3,
    Help = 4,
}

impl LanTab {
    pub fn from_raw(id: i32) -> LanTab {
        match id {
            1 => LanTab::DirectConnect,
            2 => LanTab::Game,
            3 => LanTab::Options,
            4 => LanTab::Help,
            _ => LanTab::Lan,
        }
    }

    pub const fn index(self) -> usize {
        self as usize
    }
}

/// Browser page opened over a joined game. The staging room owns this until the
/// player returns to Game or the connection ends.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum StagingBrowser {
    Lan(LanTab),
    Internet(InternetTab),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InternetTab {
    QuickPlay,
    Lobby,
    News,
    Options,
    Help,
}

pub fn staging_browser() -> Option<StagingBrowser> {
    if !is_open() {
        return None;
    }
    crate::lobbyprv::staging().filter(|room| room.in_staging())?.browser.get()
}

pub fn show_staging_browser(page: Option<StagingBrowser>) {
    if !is_open() {
        return;
    }
    if let Some(room) = crate::lobbyprv::staging().filter(|room| room.in_staging()) {
        match page {
            Some(StagingBrowser::Lan(LanTab::Game)) => (),
            Some(StagingBrowser::Lan(_)) if !on_lan_screen() => (),
            Some(StagingBrowser::Internet(_)) if !on_internet_screen() => (),
            _ => room.browser.set(page),
        }
    }
}

/// A toggleable boolean preference in the WON lobby Options tab.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LobbyOptionFlag {
    ShowBanners,
    LobbySoundEffects,
    ChatSoundEffects,
    StagingSoundEffects,
    LobbyMusic,
    ShowGamesInProgress,
    ShowConfirmations,
}

/// Live state of the WON lobby `Options` tab (`LanOptions.cfg` / `CommonOptions.cfg`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LobbyOptionsState {
    pub show_banners: bool,
    pub lobby_sound_effects: bool,
    pub chat_sound_effects: bool,
    pub staging_sound_effects: bool,
    pub lobby_music: bool,
    pub show_games_in_progress: bool,
    pub show_confirmations: bool,
    pub default_tab: String,
    pub connection_speed_index: usize,
    pub usernames: Vec<String>,
    pub selected_username: String,
    pub public_address: String,
    pub local_address: String,
    pub lan_broadcast_port: u16,
}

/// Live state of the WON lobby `Help` tab (`GameBrowserCtrl.cfg` / `BrowserComponent`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct HelpBrowserState {
    pub text: String,
    pub status: String,
    pub can_back: bool,
    pub can_forward: bool,
    pub can_stop: bool,
}

/// Navigation or search action on the WON lobby `Help` tab.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum HelpAction {
    Back,
    Forward,
    Stop,
    Refresh,
    Home,
    FindNext { query: String, case_sensitive: bool },
    FindPrev { query: String, case_sensitive: bool },
}

/// One game LAN discovery or Direct Connect found.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LanGame {
    pub key: GameKey,
    pub name: String,
    pub address: String,
    /// players in the game and the slots it has (`GameNumPlayers`, `GameOpenSlots`)
    pub players: u16,
    pub max_players: u16,
    pub ping: Option<u16>,
    pub has_password: bool,
    pub in_progress: bool,
    /// the game's join status is "can join" (`GameJoinStatus` 0)
    pub joinable: bool,
    /// the game's skill level (`GameSkill`: 0 open .. 4 expert; the list draws an icon below 5)
    pub skill: u8,
    /// the row's details are shown (`GameShowDetails`: the open / closed arrow of the Icon column)
    pub details: server::Details,
    /// the EE game's options the summary carried (the Starting Epoch and Map Type columns), None for a plain game
    pub options: Option<GameOptions>,
}

/// One client of the current game.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LanClient {
    pub user_id: u32,
    pub id: ClientId,
    pub name: String,
    pub captain: bool,
    pub ready: bool,
    /// the last ping in milliseconds (None: none measured)
    pub ping: Option<u16>,
    pub is_me: bool,
}

/// What a slot of the EE game holds (the slot's option 0).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum SlotState {
    #[default]
    Open,
    Computer,
    Closed,
    Client,
    Reserved,
}

impl SlotState {
    fn from_raw(v: u8) -> SlotState {
        match v {
            1 => SlotState::Computer,
            2 => SlotState::Closed,
            3 => SlotState::Client,
            4 => SlotState::Reserved,
            _ => SlotState::Open,
        }
    }

    /// The slot option's value.
    pub fn raw(self) -> u8 {
        match self {
            SlotState::Open => 0,
            SlotState::Computer => 1,
            SlotState::Closed => 2,
            SlotState::Client => 3,
            SlotState::Reserved => 4,
        }
    }
}

/// One of the EE game's eight player slots.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Slot {
    pub index: u8,
    pub state: SlotState,
    /// the client's (or a reserved slot's) name
    pub name: String,
    pub client: Option<ClientId>,
    pub team: u8,
    pub color: u8,
    /// starting citizen count (`1..=20`, slot option 3)
    pub citizens: u8,
    /// A human observer occupies a regular slot but does not play.
    pub observing: bool,
    /// the game file's transfer to this slot's player, in percent
    pub transfer_percent: u8,
}

/// The slot options a player or the host changes (the slot's option index).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum SlotOption {
    State = 0,
    Team = 1,
    Color = 2,
    Citizens = 3,
    Observe = 4,
}

/// The EE game's options (`GetOption(i)`, eeglue's table).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum GameOption {
    GameType = 0,
    MapSize = 1,
    MapType = 2,
    Resources = 3,
    StartEpoch = 4,
    EndEpoch = 5,
    Variant = 6,
    Difficulty = 7,
    Speed = 8,
    UnitLimit = 9,
    Wonders = 10,
    RevealMap = 11,
    CustomCivs = 12,
    LockTeams = 13,
    LockSpeed = 14,
    Victory = 15,
}

impl GameOption {
    pub const ALL: [GameOption; 16] = [
        GameOption::GameType,
        GameOption::MapSize,
        GameOption::MapType,
        GameOption::Resources,
        GameOption::StartEpoch,
        GameOption::EndEpoch,
        GameOption::Variant,
        GameOption::Difficulty,
        GameOption::Speed,
        GameOption::UnitLimit,
        GameOption::Wonders,
        GameOption::RevealMap,
        GameOption::CustomCivs,
        GameOption::LockTeams,
        GameOption::LockSpeed,
        GameOption::Victory,
    ];
}

/// The current game's options, indexed by [`GameOption`].
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct GameOptions(pub [u32; 16]);

impl GameOptions {
    pub fn get(&self, option: GameOption) -> u32 {
        self.0[option as usize]
    }
}

/// The game file being sent to the players (a saved game or a scenario).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Transfer {
    pub file_name: String,
    /// the host has the whole file (a joiner: it arrived)
    pub have_file: bool,
}

fn text(p: isize) -> String {
    crate::lobbytext::units(p).into_iter().filter_map(char::from_u32).collect()
}

fn units(s: &str) -> Vec<u32> {
    s.chars().map(u32::from).collect()
}

/// The lobby is open (its logics exist).
pub fn is_open() -> bool {
    crate::gameprv::has_prv()
}

/// The lobby shows its LAN screen.
pub fn on_lan_screen() -> bool {
    is_open() && crate::gameprv::ee_won_lobby_on_lan_screen()
}

/// The active top tab on the WON LAN screen (`LAN`, `Direct Connect`, `Game`, `Options`, `Help`).
pub fn active_tab() -> LanTab {
    if let Some(StagingBrowser::Lan(tab)) = staging_browser() {
        tab
    } else if in_staging() {
        LanTab::Game
    } else {
        crate::gameprv::with_lan(|lan| lan.selected.get())
    }
}

/// The LAN browser keeps the selection behind a staging room. Leaving the game
/// uncovers that selection without depending on a toolkit TabSelected event.
#[derive(Default)]
pub(crate) struct LanBrowser {
    selected: std::cell::Cell<LanTab>,
    help: std::cell::RefCell<Option<String>>,
    documents: std::cell::RefCell<Option<std::sync::Arc<InternetDocuments>>>,
}

impl LanBrowser {
    fn select(&self, tab: LanTab) -> bool {
        tab != LanTab::Game && self.selected.replace(tab) != tab
    }

    fn enter(&self, preference: &str) -> bool {
        self.help.borrow_mut().take();
        let tabs = [
            (LanTab::Lan, "Lan"),
            (LanTab::DirectConnect, "DirectConnect"),
            (LanTab::Options, "Options"),
            (LanTab::Help, "Help"),
        ];
        tabs.into_iter()
            .find(|(_, key)| crate::lobbystrings::text("LobbyGlobal", key) == preference)
            .is_some_and(|(tab, _)| self.select(tab))
    }
}

pub(crate) fn enter_browser() {
    let preference = prefs_text(crate::prefsobj::EeWonPrefsText::TabSelect);
    if crate::gameprv::with_lan(|lan| lan.enter(&preference)) {
        save_browser_preferences();
    }
}

fn save_browser_preferences() {
    crate::persistobj::game_num(crate::persistobj::EeWonPersistCall::SaveUser, 0, 0);
}

/// Switch the browser tab when the model has enabled it.
pub fn set_active_tab(tab: LanTab) {
    if in_staging() {
        show_staging_browser((tab != LanTab::Game).then_some(StagingBrowser::Lan(tab)));
    } else if is_open() && crate::gameprv::with_lan(|lan| lan.select(tab)) {
        save_browser_preferences();
    }
}

/// The lobby shows its Internet screens (the login or the rooms).
pub fn on_internet_screen() -> bool {
    is_open() && crate::gameprv::ee_won_lobby_on_internet_screen()
}

/// The lobby shows its Internet login screen.
pub fn on_login_screen() -> bool {
    is_open() && crate::gameprv::ee_won_lobby_on_login_screen()
}

/// The WON online initialization failed (`gLobbyData->mInitFailed` or `InitLogic` has active start-up errors).
pub fn internet_init_failed() -> bool {
    if !is_open() {
        return false;
    }
    if crate::gameprv::init_failed() {
        return true;
    }
    crate::lobbyprv::logic_call(crate::lobbyprv::Logic::Init, crate::logics::EeWonLogicCall::InitField, 0, 0, 0)
        .is_some_and(|errors| errors != 0)
}

/// Startup warnings that support the original Ignore action. A mixed failure
/// that also affects required services can only be retried.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InitWarning {
    NoConnection,
    MissingAccountServer,
    Both,
}

fn login_init() -> Option<crate::logics::LogicRef> {
    if !on_login_screen() || crate::gameprv::init_failed() {
        return None;
    }
    crate::logicshell::made_logic(crate::lobbyprv::logic(crate::lobbyprv::Logic::Init)?)
}

pub fn internet_init_warning() -> Option<InitWarning> {
    login_init()?.init_warning()
}

pub fn internet_ignore_warning(warning: InitWarning) -> bool {
    login_init().is_some_and(|logic| logic.ignore_warning(warning))
}

/// Retries WON online initialization (`InitLogic::Start(true)`, same as `InitFailedCtrl.RetryButton`).
pub fn internet_retry_init() -> bool {
    if !is_open() {
        return false;
    }
    crate::lobbyprv::logic_call(crate::lobbyprv::Logic::Init, crate::logics::EeWonLogicCall::InitStart, 1, 0, 0)
        .is_some()
}

/// TEST ONLY: completes WON online initialization without contacting remote Sierra servers (enables `LoginCtrl`).
#[cfg(feature = "test_profile")]
pub fn internet_simulate_init_complete() -> bool {
    if !is_open() {
        return false;
    }
    crate::gameprv::clear_init_failed();
    crate::lobbyprv::logic_call(
        crate::lobbyprv::Logic::Init,
        crate::logics::EeWonLogicCall::InitSimulateComplete,
        0,
        0,
        0,
    )
    .is_some()
}

/// Whether `LoginScreen`'s right panel is currently showing `CreateAccountCtrl`.
pub fn internet_on_create_account() -> bool {
    is_open() && crate::gameprv::login_page() == crate::gameprv::LoginPage::CreateAccount
}

/// TEST ONLY: switches `LoginScreen`'s right panel (`0` = MOTD, `1` = Create Account, `2` = Lost Password, `3` = Lost Username).
#[cfg(feature = "test_profile")]
pub fn internet_show_login_page(page: i32) {
    if is_open() {
        crate::gameprv::ee_won_lobby_show_login_page(page);
    }
}

/// TEST ONLY: switches `LobbyContainer` to `InternetScreen` (Lobby & Rooms tab).
#[cfg(feature = "test_profile")]
pub fn internet_show_internet_screen() {
    if is_open() {
        crate::gameprv::ee_won_lobby_show_internet_screen();
    }
}

/// TEST ONLY: switches `LobbyContainer` to `LoginScreen`.
#[cfg(feature = "test_profile")]
pub fn internet_show_login_screen() {
    if is_open() {
        crate::gameprv::ee_won_lobby_show_login_screen();
    }
}

/// Enter through LAN logic so it loads saved games and starts discovery before showing the screen.
pub fn show_lan_screen() {
    if is_open() {
        let _ = crate::lobbyprv::lan_call(crate::lanobj::EeWonLanCall::Control, 4);
    }
}

/// Select the requested tab after switching screens, which restores the last tab.
pub fn open_lan_tab(tab: LanTab) {
    show_lan_screen();
    set_active_tab(tab);
}

/// The Internet root may show login or the current routing session. Only AccountLogic can sign in.
pub fn return_to_internet() {
    if is_open() && !on_internet_screen() {
        crate::gameprv::ee_won_lobby_show_login_screen();
        crate::gameprv::ee_won_lobby_show_login_page(0);
    }
}

/// Route through AccountLogic so the session requests terms before creating an account.
pub fn open_create_account() {
    account::show_panel(account::AccountPanel::Create);
}

/// LoginHelpCtrl is a local page, available even if the lobby failed to initialize.
pub fn open_login_help() {
    if on_login_screen() {
        crate::gameprv::open_login_help(document("help/loginhelp.html"));
    }
}

/// Opens the modal Terms of Use dialog (`AccountLogic::ShowTOU`).
pub fn open_tou() {
    if is_open() {
        crate::lobbyprv::logic_call(
            crate::lobbyprv::Logic::Account,
            crate::logics::EeWonLogicCall::AcctShowTOU,
            0,
            0,
            0,
        );
    }
}

/// Opens the modal Credits dialog (`AccountLogic::ShowCredits`).
pub fn open_credits() {
    if is_open() {
        crate::lobbyprv::logic_call(
            crate::lobbyprv::Logic::Account,
            crate::logics::EeWonLogicCall::AcctCredits,
            0,
            0,
            0,
        );
    }
}

/// TEST ONLY: opens the modal Terms of Use dialog (`AccountLogic::ShowTOU`).
#[cfg(feature = "test_profile")]
pub fn internet_show_tou() {
    open_tou();
}

/// TEST ONLY: opens the modal Credits dialog (`AccountLogic::ShowCredits`).
#[cfg(feature = "test_profile")]
pub fn internet_show_credits() {
    open_credits();
}

/// TEST ONLY: opens the modal Add Friend dialog (`RoutingLogic` `ID_AddFriend`).
#[cfg(feature = "test_profile")]
pub fn internet_show_add_friend() {
    if is_open() {
        crate::lobbyprv::route_call(crate::routelogic::EeWonRouteLogicCall::Control, 2, 0);
    }
}

/// Whether this player is a moderator in the current Internet routing room.
pub fn internet_is_moderator() -> bool {
    internet_route().is_some_and(|route| route.moderated_chat().is_some())
}

/// The latest routing event directed at a form in the Internet lobby. Keep it in the
/// snapshot until superseded so a coalesced pump cannot lose the request.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum InternetPrompt {
    ChooseRoom,
    CreateRoom,
    Moderate { id: ClientId, name: String, kind: ModerationKind },
    Restrictions,
}

pub fn internet_prompt() -> Option<(u64, InternetPrompt)> {
    internet_route()?.prompt()
}

/// A row belongs to one server response and one list. WON names need not be unique.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct RestrictionKey {
    pub server_wide: bool,
    pub revision: u64,
    pub user_id: u32,
    pub muted: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InternetRestriction {
    pub key: RestrictionKey,
    pub name: String,
    pub reason: String,
    pub remaining_mins: u32,
}

pub fn internet_restrictions() -> Vec<InternetRestriction> {
    internet_route().map(|route| route.restrictions()).unwrap_or_default()
}

pub fn internet_refresh_restrictions() {
    if let Some(route) = internet_route() {
        route.refresh_restrictions();
    }
}

pub fn internet_remove_restriction(key: RestrictionKey) {
    if let Some(route) = internet_route() {
        route.remove_restriction(key);
    }
}

/// The routing server indexes games by group, independent of the LAN address list.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InternetGame {
    pub details: server::Details,
    pub options: Option<GameOptions>,
    pub id: u16,
    pub name: String,
    pub host: String,
    pub players: u8,
    pub capacity: u8,
    pub skill: u8,
    pub join_allowed: bool,
    pub in_progress: bool,
    pub password: bool,
    pub ping: Option<u16>,
}

fn internet_game(server: isize, game: isize) -> Option<InternetGame> {
    if game == 0 {
        return None;
    }
    let id = modelobj::get(game, MF::GameGroupId) as u16;
    if id == u16::MAX {
        return None;
    }
    let captain = modelobj::get(game, MF::GameCaptainId) as u16;
    let host = if server != 0 && captain != u16::MAX {
        modelobj::call(server, MC::ServerGetClient, captain as isize, 0, 0)
    } else {
        0
    };
    let count = |field| modelobj::get(game, field).clamp(0, u8::MAX as isize) as u8;
    let options = modelobj::shell_ee_ref(game).map(|ee| read_options(&ee));
    Some(InternetGame {
        details: server::details(game, options),
        options,
        id,
        name: modelobj::text(game, ModelText::GameName).to_string(),
        host: if host == 0 { String::new() } else { modelobj::text(host, ModelText::ClientName).to_string() },
        players: count(MF::GameNumPlayers),
        capacity: count(MF::GameOpenSlots),
        skill: count(MF::GameSkill),
        join_allowed: modelobj::call(game, MC::GameJoinStatus, 0, 0, 0) == 0,
        in_progress: modelobj::get(game, MF::GameInProgress) != 0,
        password: modelobj::get(game, MF::GameHasPassword) != 0,
        ping: u16::try_from(modelobj::get(game, MF::GamePing)).ok().filter(|p| *p < 0xfffc),
    })
}

pub fn internet_games() -> Vec<InternetGame> {
    let Some(route) = internet_route() else { return Vec::new() };
    let Some((server, games)) = route.current_games() else { return Vec::new() };
    modelobj::game_list_games(games).into_iter().filter_map(|g| internet_game(server, g)).collect()
}

fn selected_game(games: isize, id: u32, name: &str) -> Option<isize> {
    let id = u16::try_from(id).ok().filter(|id| *id != u16::MAX)?;
    let game = modelobj::call(games, MC::GameListGetId, id as isize, 0, 0);
    (game != 0
        && modelobj::text(game, ModelText::GameName).to_string() == name
        && modelobj::call(game, MC::GameJoinStatus, 0, 0, 0) == 0)
        .then_some(game)
}

/// Re-resolve the row before joining. The game may have filled, started or been replaced since the last frame.
pub fn internet_join_game(id: u32, name: &str) {
    if in_staging() {
        return;
    }
    let Some(route) = internet_route() else { return };
    let Some((_, games)) = route.current_games() else { return };
    let Some(game) = selected_game(games, id, name) else { return };
    join_staged_game(game);
}

fn join_staged_game(game: isize) {
    // Retain the game until staging copies it, even if callbacks change the list.
    modelobj::hold(game);
    let _ = crate::lobbyprv::staging_call(crate::stagingobj::EeWonStagingCall::JoinGame, game, 0, 0);
    modelobj::release(game);
}

/// The same group number on another server identifies a different room.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct RoomId {
    pub address: u32,
    pub port: u16,
    /// A server entry joins its preferred public chat group.
    pub group: Option<u16>,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InternetRoom {
    pub id: RoomId,
    pub name: String,
    pub users: u16,
    pub capacity: u16,
    pub password: bool,
}

/// Game types used by QuickPlayCtrl and the routing server.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
#[repr(i32)]
pub enum QuickPlaySkill {
    #[default]
    Novice = 1,
    Intermediate = 2,
    Advanced = 3,
    Expert = 4,
}

pub fn internet_quick_play(skill: QuickPlaySkill) {
    if in_staging() {
        return;
    }
    if let Some(route) = internet_route() {
        route.play_skill(skill);
    }
}

/// The persisted tab is the translated caption, as on the LAN screen.
pub fn internet_prefers_quick_play() -> bool {
    let selected = prefs_text(crate::prefsobj::EeWonPrefsText::TabSelect);
    !selected.is_empty() && selected == crate::lobbystrings::text("LobbyGlobal", "QuickPlay")
}

pub fn internet_user_name() -> String {
    use crate::persistobj::{self, EeWonPersistCall};
    let user = persistobj::game_num(EeWonPersistCall::CurrentUser, 0, 0);
    let t = persistobj::user_text(user, 0);
    let name = text(t);
    crate::lobbytext::release(t);
    name
}

fn internet_route() -> Option<crate::routelogic::RouteLogicRef> {
    if !on_internet_screen() {
        return None;
    }
    crate::logicshell::made_route(crate::lobbyprv::logic(crate::lobbyprv::Logic::Routing)?)
}

pub(crate) fn chat_room(endpoint: RoomId, group: isize) -> Option<InternetRoom> {
    if group == 0 {
        return None;
    }
    let kind = crate::model::group_kind(modelobj::get(group, MF::GroupFlags) as u32);
    if !kind.chat {
        return None;
    }
    Some(InternetRoom {
        id: RoomId { group: Some(modelobj::get(group, MF::GroupId) as u16), ..endpoint },
        name: modelobj::text(group, ModelText::GroupName).to_string(),
        users: modelobj::get(group, MF::GroupNumClients) as u16,
        capacity: modelobj::get(group, MF::GroupMaxClients) as u16,
        password: kind.password,
    })
}

fn endpoint(server: isize) -> RoomId {
    let addr = modelobj::server_address(server).sa;
    RoomId { address: addr.mAddress, port: addr.mPort, group: None }
}

/// The accepted room, independent of a pending choice in the browser.
pub fn internet_current_room() -> Option<RoomId> {
    use crate::routelogic::EeWonRouteLogicCall as Call;
    let route = internet_route()?;
    let current = route.call(Call::Field, 0, 0);
    let chat = route.call(Call::Field, 1, 0);
    if current == 0 || chat == 0 {
        return None;
    }
    Some(RoomId { group: Some(modelobj::get(chat, MF::GroupId) as u16), ..endpoint(current) })
}

pub fn internet_refresh_rooms() {
    if let Some(route) = internet_route() {
        route.refresh_rooms();
    }
}

fn extend_chat_rooms(rooms: &mut Vec<InternetRoom>, server: isize) {
    let id = endpoint(server);
    rooms.extend(
        (0..modelobj::call(server, MC::ServerGroupCount, 0, 0, 0))
            .filter_map(|i| chat_room(id, modelobj::call(server, MC::ServerGroupAt, i, 0, 0))),
    );
}

/// Validate the server row against the current directory before requesting its chat groups.
pub fn internet_preview_server(id: RoomId, name: &str) {
    if id.group.is_some() {
        return;
    }
    let Some(route) = internet_route() else { return };
    let server = route
        .available_servers()
        .find(|&s| endpoint(s) == id && modelobj::text(s, ModelText::ServerName).to_string() == name);
    if let Some(server) = server {
        route.query_server_groups(server);
    }
}

/// Existing rooms first, followed by the available routing servers. When automatic
/// join fails, the player can still select a server without an active connection.
pub fn internet_rooms() -> Vec<InternetRoom> {
    let Some(route) = internet_route() else { return Vec::new() };
    let current = route.call(crate::routelogic::EeWonRouteLogicCall::Field, 0, 0);
    let mut rooms = Vec::new();
    if current != 0 {
        extend_chat_rooms(&mut rooms, current);
    }
    for server in route.available_servers() {
        if server == current {
            continue;
        }
        rooms.push(InternetRoom {
            id: endpoint(server),
            name: modelobj::text(server, ModelText::ServerName).to_string(),
            users: modelobj::call(server, MC::ServerNumClientsNow, 0, 0, 0).clamp(0, u16::MAX as isize) as u16,
            capacity: 0,
            password: false,
        });
        extend_chat_rooms(&mut rooms, server);
    }
    rooms
}

pub fn internet_create_room(name: &str, password: Option<&str>) {
    if let Some(route) = internet_route() {
        route.create_current_room(name, password);
    }
}

/// Ignore a click if the group disappeared or its id was reused after the snapshot.
pub fn internet_join_room(id: RoomId, name: &str) {
    let Some(route) = internet_route() else { return };
    let current = route.call(crate::routelogic::EeWonRouteLogicCall::Field, 0, 0);
    let Some(group_id) = id.group else {
        if let Some(server) = route.available_servers().find(|&server| {
            server != current
                && endpoint(server) == id
                && modelobj::text(server, ModelText::ServerName).to_string() == name
        }) {
            route.join_server_room(server);
        }
        return;
    };
    if group_id == u16::MAX {
        return;
    }
    let address = RoomId { group: None, ..id };
    let server = if current != 0 && endpoint(current) == address {
        current
    } else if let Some(server) = route.available_servers().find(|&s| endpoint(s) == address) {
        server
    } else {
        return;
    };
    let group = modelobj::call(server, MC::ServerGroup, group_id as isize, 0, 0);
    if chat_room(id, group)
        .is_some_and(|room| room.id == id && room.name == name && (room.capacity == 0 || room.users < room.capacity))
    {
        route.join_selected_room(server, group_id);
    }
}

/// Account-wide friend status. Anonymous accounts expose no location.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FriendStatus {
    Offline,
    Locating,
    Online,
    InChat,
    InGame,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InternetFriend {
    pub user_id: u32,
    pub name: String,
    pub status: FriendStatus,
    pub location: String,
}

/// Friend identities persist across servers. Client IDs only identify a connection.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InternetFriendAction {
    Add,
    Refresh,
    Locate(u32),
    Remove(u32),
    JoinRoom(u32),
}

pub fn internet_friends() -> Vec<InternetFriend> {
    internet_route().map_or_else(Vec::new, |route| route.friends())
}

pub fn internet_friend_action(action: InternetFriendAction) {
    if let Some(route) = internet_route() {
        route.selected_friend_action(action);
    }
}

/// Capabilities and public status for the selected user's options menu.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct PlayerOptions {
    pub user_id: u32,
    pub away: bool,
    pub blocked: Option<bool>,
    pub invited: Option<bool>,
    pub anonymous: bool,
    pub chat: String,
    pub game: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum PlayerCommand {
    Away(bool),
    Block(bool),
    Invite(bool),
    Ignore(bool),
    Friend(bool),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InternetPlayer {
    pub id: ClientId,
    pub name: String,
    pub options: PlayerOptions,
    pub is_me: bool,
    pub friend: bool,
    pub muted: bool,
    pub ignored: bool,
    pub moderator: bool,
}

/// The players in the current Internet routing room, in list order.
pub fn internet_players() -> Vec<InternetPlayer> {
    use crate::routelogic::EeWonRouteLogicCall as Call;
    let Some(route) = internet_route() else { return Vec::new() };
    let list = route.call(Call::ClientList, 0, 0);
    if list == 0 {
        return Vec::new();
    }
    let me = route.call(Call::MyClient, 0, 0);
    let server = route.call(Call::Field, 0, 0);
    let captain = me != 0 && modelobj::get(me, MF::ClientGameCaptain) != 0;
    let blocking = crate::lobbyconf::current_num(crate::lobbyconf::EeWonLobbyConfNum::CdKeyCheck) != 0;
    (0..modelobj::call(list, MC::ListCount, 0, 0, 0))
        .map(|i| modelobj::call(list, MC::ListAt, i, 0, 0))
        .filter(|&c| c != 0)
        .map(|c| {
            let mut player = internet_player(c, me);
            if c != me && captain && modelobj::get(c, MF::ClientGameGroupId) != modelobj::get(me, MF::ClientGameGroupId)
            {
                player.options.invited = Some(modelobj::get(c, MF::ClientInvited) != 0);
            }
            if c != me && blocking {
                player.options.blocked = Some(modelobj::get(c, MF::ClientBlocked) != 0);
            }
            if server != 0 && !player.options.anonymous {
                let group_name = |field| {
                    let id = modelobj::get(c, field) as u16;
                    if id == u16::MAX {
                        return String::new();
                    }
                    let group = modelobj::call(server, MC::ServerGroup, id as isize, 0, 0);
                    if group == 0 {
                        String::new()
                    } else {
                        modelobj::text(group, ModelText::GroupName).to_string()
                    }
                };
                player.options.chat = group_name(MF::ClientChatGroupId);
                player.options.game = group_name(MF::ClientGameGroupId);
            }
            player
        })
        .collect()
}

pub(crate) fn internet_player(c: isize, me: isize) -> InternetPlayer {
    InternetPlayer {
        id: ClientId(modelobj::get(c, MF::ClientId) as u16),
        name: modelobj::text(c, ModelText::ClientName).to_string(),
        options: PlayerOptions {
            user_id: modelobj::get(c, MF::ClientWonUserId) as u32,
            away: modelobj::call(c, MC::ClientAway, 0, 0, 0) != 0,
            anonymous: modelobj::call(c, MC::ClientAnonymous, 0, 0, 0) != 0,
            ..Default::default()
        },
        is_me: c == me,
        friend: modelobj::get(c, MF::ClientIsFriend) != 0,
        ignored: modelobj::get(c, MF::ClientIgnored) != 0,
        muted: modelobj::call(c, MC::ClientMuted, 0, 0, 0) != 0,
        moderator: modelobj::call(c, MC::ClientModerator, 0, 0, 0) != 0,
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum InternetPlayerAction {
    Menu { user_id: u32, command: PlayerCommand },
    AddFriend,
    Ignore(bool),
    Moderate(Moderation),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ModerationKind {
    Warn,
    Mute,
    Unmute,
    Kick,
    Ban,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Moderation {
    pub kind: ModerationKind,
    pub duration_mins: u32,
    pub comment: String,
}

/// Only resolve the selected player on the lobby thread. The list may have changed since the click.
pub fn internet_player_action(id: ClientId, name: &str, user_id: u32, action: InternetPlayerAction) {
    let Some(route) = internet_route() else { return };
    let list = route.call(crate::routelogic::EeWonRouteLogicCall::ClientList, 0, 0);
    if list == 0 {
        return;
    }
    let client = modelobj::call(list, MC::ListFind, id.0 as isize, 0, 0);
    if client != 0
        && modelobj::get(client, MF::ClientWonUserId) as u32 == user_id
        && modelobj::text(client, ModelText::ClientName).to_string() == name
    {
        route.selected_player_action(client, action);
    }
}

/// Identity captured when a private message arrives. The routing client id can be
/// reassigned after a disconnect.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct WhisperTarget {
    pub id: ClientId,
    pub user_id: u32,
    pub name: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum GameWhisper {
    Incoming(WhisperTarget),
    Outgoing(String),
}

pub fn game_peers() -> Vec<WhisperTarget> {
    clients()
        .into_iter()
        .filter(|c| !c.is_me)
        .map(|c| WhisperTarget { id: c.id, user_id: c.user_id, name: c.name })
        .collect()
}

/// Recheck identity against the current game's roster at dispatch, even for
/// a LAN player where the assigned id may be reused after a disconnect.
pub fn send_game_whisper(target: &WhisperTarget, text: &str) {
    if !in_staging() || text.trim().is_empty() || text.chars().count() > 256 || !game_peers().contains(target) {
        return;
    }
    if on_internet_screen() {
        if let Some(route) = internet_route() {
            route.send_game_whisper(target, text);
        }
    } else if let Some(lan) = crate::gameprv::lan_logic() {
        lan.send_whisper(&text.encode_utf16().collect::<Vec<_>>(), target.id);
    }
}

pub fn reply_target() -> Option<WhisperTarget> {
    internet_route()?.reply_target()
}

pub fn reply_to_whisper(target: &WhisperTarget, text: &str) {
    if let Some(route) = internet_route() {
        route.reply_to_whisper(target, text);
    }
}

/// Only an outgoing whisper needs a recipient name for the lobby's chat templates.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum InternetChatChannel {
    Emote,
    System,
    Room,
    IncomingWhisper,
    OutgoingWhisper(String),
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct InternetChatLine {
    pub sender: String,
    pub channel: InternetChatChannel,
    pub text: String,
}

/// Slash commands are parsed on the lobby thread against its current client
/// list. Do not hold the parser mutex while the network logic reads it back.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ChatField {
    Room,
    Game,
    Team,
}

impl ChatField {
    pub(crate) fn room_flags(self) -> u32 {
        match self {
            Self::Room => 5,
            Self::Game | Self::Team => {
                let network = if on_internet_screen() { 4 } else { 8 };
                network | 2 | if self == Self::Team { 0x10 } else { 0 }
            }
        }
    }
}

pub fn chat_command(field: ChatField, line: &str) {
    use crate::routelogic::EeWonRouteLogicCall as Call;
    use crate::{chatobj, lobbyprv};
    if !line.starts_with('/') || line.chars().count() > 256 {
        return;
    }
    let Some(parser) = lobbyprv::chat_parser() else { return };
    let route = internet_route();
    let team = field == ChatField::Team;
    let list = if field == ChatField::Room {
        let Some(route) = route.as_ref() else { return };
        route.call(Call::ClientList, 0, 0)
    } else {
        let game = my_game();
        if game == 0 {
            return;
        }
        modelobj::get(game, MF::GameClients)
    };
    let me = if let Some(route) = route.as_ref() { route.call(Call::MyClient, 0, 0) } else { my_client() };
    if me == 0 || list == 0 {
        return;
    }
    let notices = chatobj::with_parser_mut(parser, |p| p.prepare_command(line, field, list, me));
    if let Some(notices) = notices {
        for text in notices {
            if field == ChatField::Room {
                if let Some(route) = route.as_ref() {
                    route.invitation_notice(text);
                }
            } else {
                let entry = LanChatLine { team, text, system: true, ..Default::default() };
                if let Some(route) = route.as_ref() {
                    route.push_game_line(entry);
                } else if !on_internet_screen() {
                    if let Some(lan) = crate::gameprv::lan_logic() {
                        lan.push_game_line(entry);
                    }
                }
            }
        }
    } else if let Some(route) = route {
        route.chat_input(0);
    } else if !on_internet_screen() {
        if let Some(lan) = crate::gameprv::lan_logic() {
            lan.handle_chat_command(std::ptr::null_mut());
        }
    }
    chatobj::with_parser_mut(parser, |p| p.finish_command());
}

/// Clear only the visible chat buffer. This is local to the current session.
pub fn clear_room_chat() {
    if let Some(route) = internet_route() {
        route.clear_room_chat();
    }
}

pub fn clear_game_chat(team: bool) {
    if on_internet_screen() {
        if let Some(route) = internet_route() {
            route.clear_game_chat(team);
        }
    } else if let Some(lan) = crate::gameprv::lan_logic() {
        lan.clear_game_chat(team);
    }
}

pub fn internet_chat_lines() -> Vec<InternetChatLine> {
    internet_route().map(|route| route.chat_lines()).unwrap_or_default()
}

/// The target may have left since the input was composed. Never turn a failed whisper into room chat.
pub fn internet_send_chat(text: &str, target: Option<&WhisperTarget>) {
    let Some(route) = internet_route() else { return };
    let recipient = if let Some(peer) = target {
        let Some(id) = whisper_recipient(&internet_players(), peer) else { return };
        Some(id.0)
    } else {
        None
    };
    route.send_chat_line(text, recipient);
}

fn whisper_recipient(players: &[InternetPlayer], target: &WhisperTarget) -> Option<ClientId> {
    let mut matches = players.iter().filter(|p| p.name.eq_ignore_ascii_case(&target.name));
    let player = matches.next()?;
    (!player.is_me
        && matches.next().is_none()
        && !target.name.trim().is_empty()
        && player.id == target.id
        && player.options.user_id == target.user_id)
        .then_some(player.id)
}

/// Logs out of the Internet routing server and returns to the login screen.
pub fn internet_logout() {
    if !is_open() {
        return;
    }
    crate::lobbyprv::route_call(crate::routelogic::EeWonRouteLogicCall::Logout, 0, 0);
}

/// Refreshes the Internet game list via RoutingLogic (or LAN games when not on Internet).
pub fn internet_refresh_games() {
    if !is_open() {
        return;
    }
    if on_internet_screen() {
        crate::lobbyprv::route_call(crate::routelogic::EeWonRouteLogicCall::Control, 6, 0);
    } else {
        crate::gameprv::lan_refresh_games();
    }
}

/// This player is in a game (hosting or joined): the staging logic has a game.
pub fn in_game() -> bool {
    my_game() != 0
}

/// This player is in the game's staging room, as the lobby shows it: the lobby switches to its staging screen when
/// the game is entered (hosted, or the join completed), not while a join still asks for its password or connects.
pub fn in_staging() -> bool {
    is_open() && crate::lobbyprv::staging().is_some_and(|s| s.in_staging())
}

fn my_game() -> isize {
    if !is_open() {
        return 0;
    }
    crate::lobbyprv::my_game().unwrap_or(0)
}

fn my_client() -> isize {
    if !is_open() {
        return 0;
    }
    crate::lobbyprv::my_client().unwrap_or(0)
}

fn my_ee_game() -> Option<EeGameRef> {
    modelobj::shell_ee_ref(my_game())
}

/// This player hosts the current game.
pub fn is_captain() -> bool {
    crate::gameprv::lan_is_captain()
}

/// This player is marked ready in the current game.
pub fn is_ready() -> bool {
    crate::gameprv::lan_is_ready()
}

/// The current game's name (empty: none).
pub fn game_name() -> String {
    let g = my_game();
    if g == 0 {
        return String::new();
    }
    modelobj::text(g, ModelText::GameName).to_string()
}

fn format_six_addr(six: [u8; 6]) -> String {
    format!("{}.{}.{}.{}", six[2], six[3], six[4], six[5])
}

fn read_game_list(list: isize) -> Vec<LanGame> {
    modelobj::game_list_games(list)
        .into_iter()
        .filter(|&g| g != 0)
        .filter_map(|g| {
            let address = modelobj::game_address(g)?;
            let six = address.six();
            let raw_ping = modelobj::get(g, MF::GamePing);
            let ping = u16::try_from(raw_ping).ok().filter(|&p| p < 0xfffc);
            let options = modelobj::shell_ee_ref(g).map(|ee| read_options(&ee));
            Some(LanGame {
                key: GameKey(six),
                name: modelobj::text(g, ModelText::GameName).to_string(),
                address: format_six_addr(six),
                players: modelobj::get(g, MF::GameNumPlayers).clamp(0, u16::MAX as isize) as u16,
                max_players: modelobj::get(g, MF::GameOpenSlots).clamp(0, u16::MAX as isize) as u16,
                ping,
                has_password: modelobj::get(g, MF::GameHasPassword) != 0,
                in_progress: modelobj::get(g, MF::GameInProgress) != 0,
                joinable: modelobj::call(g, MC::GameJoinStatus, 0, 0, 0) as i16 == 0,
                skill: modelobj::get(g, MF::GameSkill).clamp(0, u8::MAX as isize) as u8,
                details: server::details(g, options),
                options,
            })
        })
        .collect()
}

/// The games LAN discovery found, in the list's order.
pub fn games() -> Vec<LanGame> {
    let Some(lan) = crate::gameprv::lan_logic() else { return Vec::new() };
    let Some(owned) = lan.owned() else { return Vec::new() };
    visible_games(read_game_list(owned.lan_games()), prefs_flag(crate::prefsobj::EeWonPrefsFlag::ShowGamesInProgress))
}

// Match ServerListCtrl::FilterEntries for LAN discovery. Direct Connect always includes saved addresses.
fn visible_games(mut games: Vec<LanGame>, show_in_progress: bool) -> Vec<LanGame> {
    if !show_in_progress {
        games.retain(|game| !game.in_progress);
    }
    games
}

/// The games saved in the Direct Connect list, in the list's order.
pub fn direct_games() -> Vec<LanGame> {
    let Some(lan) = crate::gameprv::lan_logic() else { return Vec::new() };
    let Some(owned) = lan.owned() else { return Vec::new() };
    read_game_list(owned.direct_games())
}

/// Opens the lobby's Direct Connect dialog to add a new direct-connect game address.
pub fn add_direct_connect() {
    if let Some(lan) = crate::gameprv::lan_logic() {
        lan.add_direct_connect();
    }
}

/// Removes a saved direct-connect game by its key. Returns `true` if the game was found and removed.
pub fn remove_direct_connect(key: GameKey) -> bool {
    let Some(lan) = crate::gameprv::lan_logic() else { return false };
    let Some(owned) = lan.owned() else { return false };
    let Some(game) = modelobj::game_list_games(owned.direct_games())
        .into_iter()
        .find(|&g| modelobj::game_address(g).is_some_and(|a| a.six() == key.0))
    else {
        return false;
    };
    lan.remove_direct_connect(game);
    true
}

/// The current game's clients in id order.
pub fn clients() -> Vec<LanClient> {
    let g = my_game();
    if g == 0 {
        return Vec::new();
    }
    let list = modelobj::get(g, MF::GameClients);
    if list == 0 {
        return Vec::new();
    }
    let me = my_client();
    (0..modelobj::call(list, MC::ListCount, 0, 0, 0))
        .map(|i| modelobj::call(list, MC::ListAt, i, 0, 0))
        .filter(|&c| c != 0)
        .map(|c| {
            let ping = modelobj::call(c, MC::ClientPing, 0, 0, 0) as u16;
            LanClient {
                user_id: modelobj::get(c, MF::ClientWonUserId) as u32,
                id: ClientId(modelobj::get(c, MF::ClientId) as u16),
                name: modelobj::text(c, ModelText::ClientName).to_string(),
                captain: modelobj::get(c, MF::ClientGameCaptain) != 0,
                ready: modelobj::call(c, MC::ClientIsReady, 0, 0, 0) != 0,
                ping: (ping < 0xfffe).then_some(ping),
                is_me: c == me,
            }
        })
        .collect()
}

/// An Ask To Join line in an Internet host's game chat. A repeated request from
/// the same player receives a new key so a stale click cannot answer it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct JoinRequest {
    pub key: u64,
    pub player: String,
    pub comment: String,
}

pub fn join_requests() -> Vec<JoinRequest> {
    internet_route().map(|route| route.join_requests()).unwrap_or_default()
}

pub fn answer_join_request(key: u64, accept: bool) {
    if let Some(route) = internet_route() {
        route.answer_join_request(key, accept);
    }
}

/// The chat lines of the current game, oldest first.
pub fn chat() -> Vec<LanChatLine> {
    if on_internet_screen() {
        return internet_route().map(|route| route.game_lines()).unwrap_or_default();
    }
    crate::gameprv::lan_logic().map(|l| l.chat_lines()).unwrap_or_default()
}

/// The staging room's bottom tab (`GameStagingCtrl`'s `BottomTabCtrl`, in its tab order).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum StagingBottomTab {
    #[default]
    GameOptions = 0,
    TeamChat = 1,
}

/// The staging room's Game Type (the game options' Game Type combo box, in its line order).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum StagingGameType {
    #[default]
    RandomMap = 0,
    SavedGame = 1,
    Scenario = 2,
}

impl StagingGameType {
    /// The combo box's line.
    pub const fn raw(self) -> isize {
        self as isize
    }
}

/// The selected page belongs to the live staging session.
pub fn staging_bottom_tab() -> StagingBottomTab {
    crate::lobbyprv::staging().map_or(Default::default(), |room| room.bottom_tab.get())
}

pub fn set_staging_bottom_tab(tab: StagingBottomTab) {
    if let Some(room) = crate::lobbyprv::staging().filter(|room| room.in_staging()) {
        room.bottom_tab.set(tab);
    }
}

/// The current game's eight slots (empty: no game).
pub fn slots() -> Vec<Slot> {
    let Some(ee) = my_ee_game() else { return Vec::new() };
    (0..8u8)
        .map(|i| {
            let s = i as isize;
            let raw = |k: isize| ee.call(G::SlotRawOption, s, k, 0, 0) as u8;
            let client = ee.call(G::SlotClient, s, 0, 0, 0);
            Slot {
                index: i,
                state: SlotState::from_raw(raw(0)),
                name: text(ee.call(G::SlotGetName, s, 0, 0, 0)),
                client: (client != 0).then(|| ClientId(modelobj::get(client, MF::ClientId) as u16)),
                team: raw(1),
                color: raw(2),
                citizens: raw(3),
                observing: raw(4) != 0,
                transfer_percent: raw(5),
            }
        })
        .collect()
}

/// The slot this player has (None: none, or no game).
pub fn my_slot() -> Option<u8> {
    let slot = my_ee_game()?.call(G::GetMySlot, 0, 0, 0, 0);
    u8::try_from(slot).ok().filter(|&s| s < 8)
}

/// The current game's options (None: no game).
pub fn options() -> Option<GameOptions> {
    Some(read_options(&my_ee_game()?))
}

/// An EE game's options.
fn read_options(ee: &EeGameRef) -> GameOptions {
    let mut out = GameOptions::default();
    for option in GameOption::ALL {
        out.0[option as usize] = ee.call(G::GetOption, option as isize, 0, 0, 0) as u32;
    }
    out
}

/// The game file being sent (None: a random map, or no game).
pub fn transfer() -> Option<Transfer> {
    let ee = my_ee_game()?;
    if ee.call(G::HasGameFile, 0, 0, 0, 0) == 0 {
        return None;
    }
    Some(Transfer {
        file_name: text(ee.call(G::GetGameFileName, 0, 0, 0, 0)),
        have_file: ee.call(G::Field, 1, 0, 0, 0) != 0,
    })
}

/// The number of player colours.
pub const PLAYER_COLORS: u8 = 16;

/// The lobby's player colour `i` (below [`PLAYER_COLORS`]) as red, green and blue.
pub fn player_color(i: u8) -> [u8; 3] {
    let c = crate::player_colors::palette(i as usize);
    [(c >> 16) as u8, (c >> 8) as u8, c as u8]
}

// ---- the actions

/// Clears the list and asks the LAN again (the Refresh button).
pub fn refresh() {
    crate::gameprv::lan_refresh_games();
}

/// Join the same browser entry that was selected. An address can appear in both
/// lists, or be reused by a new game while the password prompt is open.
pub fn join(server: server::Server, name: &str, password: &str) -> bool {
    if in_staging() || matches!(server, server::Server::Internet(_)) {
        return false;
    }
    let Some(game) = server::find(server) else { return false };
    if modelobj::text(game, ModelText::GameName).to_string() != name
        || modelobj::call(game, MC::GameJoinStatus, 0, 0, 0) as i16 != 0
    {
        return false;
    }
    let Some(lan) = crate::gameprv::lan_logic() else { return false };
    let owned = lan.owned();
    if let Some(o) = owned {
        o.preset_password(Some(password.encode_utf16().collect()));
    }
    join_staged_game(game);
    // the preset is the LAN logic's until the join ends (its connect and reply waits are asked)
    true
}

/// Hosts a game named `name` (`password` empty: open to all) without the create dialog.
pub fn host(name: &str, password: &str) {
    if in_staging() {
        return;
    }
    if let Some(staging) = crate::lobbyprv::staging() {
        staging.host_game_named(&units(name), &units(password));
    }
}

/// Sends a chat line to the current game (`team`: to this player's team); false when not in a game.
pub fn send_chat(line: &str, team: bool) -> bool {
    if on_internet_screen() {
        return internet_route().is_some_and(|route| route.send_game_line(line, team));
    }
    let units: Vec<u16> = line.encode_utf16().collect();
    crate::gameprv::lan_logic().is_some_and(|l| l.send_chat_line(&units, team))
}

/// Toggles this player's ready flag, or, for the host, starts the game when everyone is ready.
pub fn toggle_ready_or_start() {
    crate::gameprv::lan_toggle_ready_or_start();
}

/// Leaves the current game (the host dissolves it); the lobby may ask to confirm.
pub fn leave() {
    crate::gameprv::lan_leave_game();
}

/// The host removes a client (`ban`: for good).
pub fn kick(id: ClientId, ban: bool) {
    let g = my_game();
    if g == 0 || !is_captain() {
        return;
    }
    let list = modelobj::get(g, MF::GameClients);
    let client = if list == 0 { 0 } else { modelobj::call(list, MC::ListFind, id.0 as isize, 0, 0) };
    if client == 0 {
        return;
    }
    let _ = crate::lobbyprv::staging_call(crate::stagingobj::EeWonStagingCall::KickClient, 0, client, ban as isize);
}

/// Requests a slot option change. Players may set their own team, colour and observer status.
/// A rejected change restores the slot's previous value.
pub fn set_slot_option(slot: u8, option: SlotOption, value: u8) {
    if let Some(ee) = my_ee_game() {
        ee.call(G::ChangePlayerOption, slot as isize, option as isize, value as isize, 0);
    }
}

/// The host changes a game option (sent to every player).
pub fn set_option(option: GameOption, value: u32) {
    if !is_captain() {
        return;
    }
    if let Some(ee) = my_ee_game() {
        ee.call(G::ChangeOption, option as isize, value as isize, 1, 0);
    }
}

/// Leaves the lobby for the main menu.
pub fn exit_lobby() {
    crate::gameprv::lan_exit_lobby();
}

/// Sets the name this player has on the LAN.
pub fn set_player_name(name: &str) {
    crate::gameprv::lan_set_player_name(name);
}

/// The name this player has on the LAN.
pub fn player_name() -> String {
    crate::gameprv::lan_player_name()
}

fn prefs_flag(flag: crate::prefsobj::EeWonPrefsFlag) -> bool {
    crate::persistobj::game_num(crate::persistobj::EeWonPersistCall::Flag, flag as i64, 0) != 0
}

fn prefs_text(field: crate::prefsobj::EeWonPrefsText) -> String {
    let Some(t) = crate::persistobj::game_text_out(crate::persistobj::EeWonPersistCall::Text, field as i64, 0) else {
        return String::new();
    };
    let s = text(t);
    crate::lobbytext::release(t);
    s
}

fn public_address_string() -> String {
    String::from_utf8_lossy(&crate::lobbyprv::public_addr().host_string(true)).into_owned()
}

/// Reads the live WON lobby Options tab state from `LobbyPersistentData` and the network layer.
pub fn lobby_options() -> LobbyOptionsState {
    use crate::persistobj::EeWonPersistCall as PC;
    use crate::prefsobj::{EeWonPrefsFlag as F, EeWonPrefsText as T};
    if !is_open() {
        return LobbyOptionsState::default();
    }
    let speed = crate::persistobj::game_num(PC::ConnectionSpeed, 0, 0) as i32;
    let speed_idx = crate::lobby_options::connection_speed_index(speed).clamp(0, 5) as usize;
    let port = crate::persistobj::game_num(PC::LanBroadcastPort, 0, 0).clamp(0, u16::MAX as isize) as u16;
    let name_count = crate::persistobj::game_num(PC::LanNameCount, 0, 0).max(0) as usize;
    let mut usernames = Vec::with_capacity(name_count);
    for i in 0..name_count {
        if let Some(p) = crate::persistobj::game_text_out(PC::LanNameAt, i as i64, 0) {
            usernames.push(text(p));
            crate::lobbytext::release(p);
        }
    }
    let selected_username = prefs_text(T::LanName);
    if !selected_username.is_empty() && !usernames.contains(&selected_username) {
        usernames.insert(0, selected_username.clone());
    }
    LobbyOptionsState {
        show_banners: prefs_flag(F::CrossPromotion),
        lobby_sound_effects: prefs_flag(F::LobbySoundEffects),
        chat_sound_effects: prefs_flag(F::ChatSoundEffects),
        staging_sound_effects: prefs_flag(F::StagingSoundEffects),
        lobby_music: prefs_flag(F::LobbyMusic),
        show_games_in_progress: prefs_flag(F::ShowGamesInProgress),
        show_confirmations: prefs_flag(F::ShowConfirmations),
        default_tab: prefs_text(T::TabSelect),
        connection_speed_index: speed_idx,
        usernames,
        selected_username,
        public_address: public_address_string(),
        local_address: String::from_utf8_lossy(&ee_won_net::ipobj::local_addr().host_string(true)).into_owned(),
        lan_broadcast_port: port,
    }
}

/// Save the setting and apply any immediate effects to lobby sound or discovery.
pub fn set_lobby_option_flag(flag: LobbyOptionFlag, value: bool) {
    use crate::prefsobj::EeWonPrefsFlag as F;
    if !is_open() {
        return;
    }
    let pref = match flag {
        LobbyOptionFlag::ShowBanners => F::CrossPromotion,
        LobbyOptionFlag::LobbySoundEffects => F::LobbySoundEffects,
        LobbyOptionFlag::ChatSoundEffects => F::ChatSoundEffects,
        LobbyOptionFlag::StagingSoundEffects => F::StagingSoundEffects,
        LobbyOptionFlag::LobbyMusic => F::LobbyMusic,
        LobbyOptionFlag::ShowGamesInProgress => F::ShowGamesInProgress,
        LobbyOptionFlag::ShowConfirmations => F::ShowConfirmations,
    };
    crate::lobby_options::set(pref, value);
}

/// The Internet options' own check boxes (LobbyOptionsCtrl(false)'s, besides [`LobbyOptionFlag`]'s).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InternetOptionFlag {
    AutoAfk,
    AutoPingGames,
    FilterDirtyWords,
    AnonymousToFriends,
}

/// An Internet options check box set as a person's click does (the lobby's own handler, as
/// [`set_lobby_option_flag`]).
pub fn set_internet_option_flag(flag: InternetOptionFlag, value: bool) {
    if !is_open() {
        return;
    }
    use crate::prefsobj::EeWonPrefsFlag as F;
    let pref = match flag {
        InternetOptionFlag::AutoAfk => F::DoAutoAfk,
        InternetOptionFlag::AutoPingGames => F::AutoPingGames,
        InternetOptionFlag::FilterDirtyWords => F::FilterDirtyWords,
        InternetOptionFlag::AnonymousToFriends => F::AnonymousToFriends,
    };
    crate::lobby_options::set(pref, value);
}

/// The Internet options' own flags (auto ping, the dirty-word filter, the anonymity) as saved.
pub fn internet_option_flags() -> [(InternetOptionFlag, bool); 4] {
    use crate::prefsobj::EeWonPrefsFlag as F;
    if !is_open() {
        return [
            (InternetOptionFlag::AutoAfk, false),
            (InternetOptionFlag::AutoPingGames, false),
            (InternetOptionFlag::FilterDirtyWords, false),
            (InternetOptionFlag::AnonymousToFriends, false),
        ];
    }
    [
        (InternetOptionFlag::AutoAfk, prefs_flag(F::DoAutoAfk)),
        (InternetOptionFlag::AutoPingGames, prefs_flag(F::AutoPingGames)),
        (InternetOptionFlag::FilterDirtyWords, prefs_flag(F::FilterDirtyWords)),
        (InternetOptionFlag::AnonymousToFriends, prefs_flag(F::AnonymousToFriends)),
    ]
}

/// Updates the `Default Tab` preference (`TabSelect`).
pub fn set_default_tab(name: &str) {
    if !is_open() {
        return;
    }
    let gstr = crate::gameprv::gstr_from_ascii(name.as_bytes()) as isize;
    crate::persistobj::game_call_text(crate::persistobj::EeWonPersistCall::ChangeTabSelect, gstr, 0);
    crate::lobbytext::release(gstr);
}

/// Updates the `Connection Speed` preference by combo index (`0..6`).
pub fn set_connection_speed_index(index: usize) {
    if !is_open() {
        return;
    }
    let speed = crate::lobby_options::connection_speed(index.min(5) as i32) as i64;
    crate::persistobj::game_num(crate::persistobj::EeWonPersistCall::ChangeConnectionSpeed, speed, 0);
}

/// Opens the lobby's `Add` LAN username dialog (`LanLogic` control 1).
pub fn add_lan_name_dialog() {
    if is_open() {
        let _ = crate::lobbyprv::lan_call(crate::lanobj::EeWonLanCall::Control, 1);
    }
}

/// Removes the currently selected LAN username (`LobbyRemoveLanName`).
pub fn remove_lan_name() {
    if is_open() {
        crate::persistobj::game_num(crate::persistobj::EeWonPersistCall::RemoveLanName, 0, 0);
    }
}

/// Opens the lobby's `LAN Broadcast Port` change dialog (`LanLogic` control 2).
pub fn change_lan_broadcast_port_dialog() {
    if is_open() {
        let _ = crate::lobbyprv::lan_call(crate::lanobj::EeWonLanCall::Control, 2);
    }
}

/// Opens the lobby's `Choose Network Adapter...` dialog (`InitLogic` control 3).
pub fn choose_network_adapter_dialog() {
    if is_open() {
        let _ = crate::lobbyprv::logic_call(
            crate::lobbyprv::Logic::Init,
            crate::logics::EeWonLogicCall::InitControl,
            3,
            0,
            0,
        );
    }
}

/// Resets server list filters (`LobbyResetFilters`).
pub fn reset_filters() {
    if is_open() {
        crate::persistobj::game_num(crate::persistobj::EeWonPersistCall::ResetFilters, 0, 0);
    }
}

/// Restores default lobby options (`LobbyRestoreDefaults`).
pub fn restore_defaults() {
    if is_open() {
        use crate::persistobj::{game_num, EeWonPersistCall as PC};
        game_num(PC::RestoreDefaults, 0, 0);
        crate::gameprv::ee_won_lobby_set_network_adapter(game_num(PC::NetworkAdapter, 0, 0) as i32);
    }
}

/// LanScreen.cfg declares the browser's local document independently of the
/// language resources. Only its HomeLocation is needed by the model.
fn home_location(config: &str) -> &str {
    location_from(config.lines()).unwrap_or("help/HelpRoot.html")
}

fn location_from<'a>(mut lines: impl Iterator<Item = &'a str>) -> Option<&'a str> {
    lines.find_map(|line| {
        let (key, value) = line.trim().split_once(':')?;
        if !key.trim().eq_ignore_ascii_case("HomeLocation") {
            return None;
        }
        let value = value.trim();
        if let Some(quoted) = value.strip_prefix('"') {
            return quoted.split_once('"').map(|(s, _)| s);
        }
        value.split_whitespace().next()
    })
}

/// Both browser tabs in InternetScreen.cfg share the LAN Help document reader.
/// The server bulletin shown at login is a separate resource.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct InternetDocuments {
    pub news: HelpBrowserState,
    pub help: HelpBrowserState,
}

fn tab_home<'a>(config: &'a str, tab: &str) -> Option<&'a str> {
    let mut lines = config.lines();
    lines.find(|line| {
        let mut words = line.split_whitespace();
        words.next() == Some("GameBrowserCtrl") && words.next() == Some(tab)
    })?;
    location_from(lines.take_while(|line| !line.trim_start().starts_with('}')))
}

fn read_documents() -> InternetDocuments {
    let config = read_local(crate::lobby_data::resource_file(b"InternetScreen.cfg"))
        .map(|b| crate::lobbystrings::decode(&b))
        .unwrap_or_default();
    let load = |location: &str| {
        let address = location
            .strip_prefix('@')
            .and_then(|name| crate::lobbystrings::strings().get("LobbyGlobal", name))
            .unwrap_or(location);
        HelpBrowserState { text: document(address), ..Default::default() }
    };
    InternetDocuments {
        news: load(tab_home(&config, "NewsTab").unwrap_or("@CommunityURL")),
        help: load(tab_home(&config, "HelpTab").unwrap_or("help/HelpRoot.html")),
    }
}

/// Share decoded pages between UI snapshots until Home or Refresh.
pub fn internet_documents() -> std::sync::Arc<InternetDocuments> {
    crate::gameprv::with_lan(|browser| {
        browser.documents.borrow_mut().get_or_insert_with(|| std::sync::Arc::new(read_documents())).clone()
    })
}

pub fn reload_internet_documents() {
    crate::gameprv::with_lan(|browser| {
        browser.documents.borrow_mut().take();
    });
}

fn help_page() -> String {
    let cfg = read_local(crate::lobby_data::resource_file(b"LanScreen.cfg"))
        .map(|b| crate::lobbystrings::decode(&b))
        .unwrap_or_default();
    document(home_location(&cfg))
}

fn document(location: &str) -> String {
    use crate::lobby_data::resource_file;
    use ee_won_net::httpget::{url_kind, EE_WON_URL_FTP, EE_WON_URL_HTTP};
    if matches!(url_kind(location.as_bytes()), EE_WON_URL_HTTP | EE_WON_URL_FTP) {
        return format!("{location}\n\n(a web page: the lobby shows no web pages)");
    }
    let path = resource_file(location.as_bytes());
    local_page(path.clone()).unwrap_or_else(|| format!("(no page: {})", String::from_utf8_lossy(&path)))
}

/// Load the LAN Help home document once per visit. The local reader handles HTML,
/// text encoding, and the platform's case-insensitive resource paths.
pub fn help_state() -> HelpBrowserState {
    crate::gameprv::with_lan(|lan| {
        if lan.selected.get() != LanTab::Help {
            return HelpBrowserState::default();
        }
        let mut page = lan.help.borrow_mut();
        let text = page.get_or_insert_with(help_page);
        HelpBrowserState { text: text.clone(), ..Default::default() }
    })
}

/// The local viewer has one document and no navigation history.
pub fn help_action(action: HelpAction) {
    if matches!(action, HelpAction::Home | HelpAction::Refresh) {
        crate::gameprv::with_lan(|lan| {
            lan.help.borrow_mut().take();
        });
    }
}

/// Which kind of modal dialog `lobbyops.rs` / `logicshell.rs` is currently running on the UI thread.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LobbyDialogKind {
    /// Lobby initialization failed before any screens could be created.
    StartupError,
    /// `Op::MessageBox | Op::MessageBoxRows` (OK-only message/error box).
    MessageBox,
    /// `Op::YesNo` (Yes/No confirmation dialog).
    YesNo,
    /// `Op::RunOpWithStatusMode | Op::RunOpWithStatusRows` (async operation status wait).
    StatusWait {
        cancelable: bool,
    },
    /// `TOUDialog` (`AccountLogic::ShowTOU`).
    TermsOfUse,
    /// `CreditsDialog` (`AccountLogic::ShowCredits`).
    Credits,
    CreateGame {
        internet: bool,
    },
    /// `AddFriendDialog` (`RoutingLogic`).
    AddFriend,
    /// `PasswordDialog` (`RoutingLogic` / `LanLogic`).
    Password,
    /// `LANNameDialog` (`LanLogic` control 1: Options -> Add).
    LanName,
    /// `LANPortDialog` (`LanLogic` control 2: Options -> Change).
    LanPort,
    /// `ChooseNetworkAdapterDialog` (`InitLogic` control 3: Options -> Choose Network Adapter).
    ChooseAdapter,
    /// `EELobbyConnectDialog` (the launch's wait for every player's connection).
    ConnectWait,
    /// `EELobbyFileDialog` (the game room's saved games: Game Type -> Saved Game).
    LobbyFile,
    /// `DirectConnectDialog` (`LanLogic`'s Direct Connect -> Add: a name and an address).
    DirectConnect,
}

/// Description of the lobby's active modal dialog, readable by an external UI (`iced_ui::won_dialogs`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LobbyDialog {
    pub kind: LobbyDialogKind,
    pub title: String,
    pub details: String,
}

/// A lobby dialog's answer: whether it was accepted (its OK) and the texts of its inputs, in the dialog's order.
/// The lobby logic takes it where it asked ([`answer_dialog`]): from an external UI's model, or read from the lobby's
/// own dialog when that one was answered.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct DialogAnswer {
    pub accepted: bool,
    pub inputs: Vec<String>,
}

impl DialogAnswer {
    /// An OK with these inputs.
    pub fn ok(inputs: Vec<String>) -> Self {
        DialogAnswer { accepted: true, inputs }
    }

    /// A cancel (no inputs).
    pub fn cancel() -> Self {
        DialogAnswer::default()
    }

    /// The dialog's result as its run gave it (`DIALOG_OK` or `DIALOG_CANCEL`).
    pub(crate) fn result(&self) -> i32 {
        if self.accepted {
            DIALOG_OK
        } else {
            DIALOG_CANCEL
        }
    }

    /// Input `i`'s text as the lobby's text units (`wchar_t`; empty past the inputs).
    pub(crate) fn units(&self, i: usize) -> Vec<u32> {
        ee_won_core::text::WonText::from(self.text(i)).units().to_vec()
    }

    /// Input `i`'s text (empty past the inputs).
    pub(crate) fn text(&self, i: usize) -> &str {
        self.inputs.get(i).map_or("", String::as_str)
    }
}

/// `DIALOG_OK`, `DIALOG_CANCEL`: the results of a dialog's OK and Cancel.
const DIALOG_OK: i32 = 100_001;
const DIALOG_CANCEL: i32 = 100_002;

type ResumeInput = Box<dyn FnOnce(DialogAnswer) + Send>;

enum DialogOwner {
    Connect(connect::Wait),
    CreateGame(Box<dyn FnOnce(CreateGame) + Send>),
    Input { wait: Option<ee_won_net::rc::WonObj>, then: ResumeInput },
    Adapter { rows: Vec<AdapterRow>, selected: Option<usize> },
    Files(files::SavedGames),
}

struct DialogEntry {
    dialog: LobbyDialog,
    owner: DialogOwner,
}

/// A configured credits line with its resolved RGB colour.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CreditLine {
    pub text: String,
    pub color: u32,
}

thread_local! {
    static CREDITS: std::cell::RefCell<Vec<CreditLine>> = const { std::cell::RefCell::new(Vec::new()) };
}

pub(crate) fn reset_credits() {
    CREDITS.with(|rows| rows.borrow_mut().clear());
}

pub(crate) fn add_credit(text: String, color: u32) {
    CREDITS.with(|rows| {
        let mut rows = rows.borrow_mut();
        // ScrollingTextComponent::AddLine inherits the previous colour when omitted.
        let color = if color == u32::MAX { rows.last().map_or(0, |r| r.color) } else { color };
        rows.push(CreditLine { text, color });
    });
}

/// CreditsDialog.cfg and its optional game include, in configuration order.
pub fn active_credits() -> Vec<CreditLine> {
    if active_dialog_kind() == Some(LobbyDialogKind::Credits) {
        CREDITS.with(|rows| rows.borrow().clone())
    } else {
        Vec::new()
    }
}

thread_local! {
    static DIALOG_STACK: std::cell::RefCell<Vec<DialogEntry>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// Ask for an input without constructing a toolkit dialog or entering the window manager.
pub(crate) fn ask_input(kind: LobbyDialogKind, then: impl FnOnce(DialogAnswer) + Send + 'static) {
    ask_prompt(LobbyDialog { kind, title: String::new(), details: String::new() }, then);
}

pub(crate) fn ask_prompt(dialog: LobbyDialog, then: impl FnOnce(DialogAnswer) + Send + 'static) {
    let entry = DialogEntry { dialog, owner: DialogOwner::Input { wait: None, then: Box::new(then) } };
    DIALOG_STACK.with(|s| s.borrow_mut().push(entry));
}

/// Register before starting the operation because it can finish during RunOp.
pub(crate) fn ask_status(dialog: LobbyDialog, wait: ee_won_net::rc::WonObj, then: impl FnOnce() + Send + 'static) {
    let entry = DialogEntry { dialog, owner: DialogOwner::Input { wait: Some(wait), then: Box::new(move |_| then()) } };
    DIALOG_STACK.with(|s| s.borrow_mut().push(entry));
}

/// Complete the wait for this operation, even when covered by another prompt. If the caller
/// wants acknowledgement, keep the continuation until the result message is dismissed.
pub(crate) fn finish_status(wait: ee_won_net::rc::WonObj, result: Option<i32>) -> bool {
    let mut resume = None;
    let found = DIALOG_STACK.with(|s| {
        let mut stack = s.borrow_mut();
        let Some(i) =
            stack.iter().rposition(|entry| matches!(entry.owner, DialogOwner::Input {wait: Some(w), ..} if w == wait))
        else {
            return false;
        };
        if let Some(status) = result {
            let message = crate::lobbytext::status_string(status);
            let dialog = &mut stack[i].dialog;
            dialog.kind = LobbyDialogKind::MessageBox;
            dialog.details = text(message);
            crate::lobbytext::release(message);
        } else if let DialogOwner::Input { then, .. } = stack.remove(i).owner {
            resume = Some(then);
        }
        true
    });
    if let Some(then) = resume {
        then(DialogAnswer::default());
    }
    found
}

/// Read a resource with the platform's binary reader (including case-insensitive paths).
pub(crate) fn read_local(path: Vec<u8>) -> Option<Vec<u8>> {
    let path = std::ffi::CString::new(path).ok()?;
    let mut file = ee_won_net::file::EeWonFileReader::new();
    if !file.open_path(&path) {
        return None;
    }
    let mut bytes = Vec::new();
    let mut buf = [0; 4096];
    loop {
        let (count, _) = file.read_some(&mut buf);
        if count <= 0 {
            break;
        }
        bytes.extend_from_slice(&buf[..count as usize]);
    }
    Some(bytes)
}

fn local_page(path: Vec<u8>) -> Option<String> {
    read_local(path).map(|bytes| ee_won_net::plaintext::page_text(&bytes, false))
}

/// Load both documents once per request. A missing document leaves the other readable.
pub(crate) fn ask_terms(paths: [Vec<u8>; 2], then: impl FnOnce(bool) + Send + 'static) {
    let pages = paths.into_iter().filter_map(local_page).filter(|page| !page.is_empty()).collect::<Vec<_>>();
    let dialog = LobbyDialog { kind: LobbyDialogKind::TermsOfUse, title: String::new(), details: pages.join("\n\n") };
    ask_prompt(dialog, move |answer| then(answer.accepted));
}

/// The driver must route prompt input to the model before the underlying screen.
pub fn model_dialog_active() -> bool {
    active_dialog_kind().is_some()
}

/// Pop before calling the continuation. A password reply may immediately ask again or start a wait.
pub fn answer_dialog(kind: LobbyDialogKind, answer: DialogAnswer) -> bool {
    let resume = DIALOG_STACK.with(|s| {
        let mut stack = s.borrow_mut();
        let entry = stack.last()?;
        if entry.dialog.kind != kind || !matches!(entry.owner, DialogOwner::Input { .. }) {
            return None;
        }
        Some(stack.pop()?.owner)
    });
    let Some(DialogOwner::Input { then, .. }) = resume else { return false };
    then(answer);
    true
}

/// Finish suspended joins and release their held game references before a lobby run ends.
pub(crate) fn cancel_input_dialogs() {
    while let Some(owner) = DIALOG_STACK.with(|s| s.borrow_mut().pop().map(|e| e.owner)) {
        match owner {
            DialogOwner::Input { then, .. } => then(DialogAnswer::cancel()),
            DialogOwner::Files(files) => (files.then)(false),
            _ => {}
        }
    }
}

impl LobbyDialog {
    pub(crate) fn from_rows(kind: LobbyDialogKind, title_row: usize, details_row: usize) -> Self {
        let read = |row: usize| crate::resource::text(row).into_iter().filter_map(char::from_u32).collect::<String>();
        Self { kind, title: read(title_row), details: read(details_row) }
    }

    pub(crate) fn message(title: isize, details: isize) -> Self {
        Self { kind: LobbyDialogKind::MessageBox, title: text(title), details: text(details) }
    }
}

/// The lobby's active modal dialog (UI thread; `None` when no `lobbyops.rs` dialog is running).
pub fn active_dialog() -> Option<LobbyDialog> {
    DIALOG_STACK.with(|s| s.borrow().last().map(|e| e.dialog.clone()))
}

/// Inspect the active kind without copying its document text during event routing.
pub fn active_dialog_kind() -> Option<LobbyDialogKind> {
    DIALOG_STACK.with(|s| s.borrow().last().map(|e| e.dialog.kind))
}

/// Read only the requested document, or empty text when another prompt is on top.
pub fn active_dialog_details(kind: LobbyDialogKind) -> String {
    DIALOG_STACK.with(|s| {
        s.borrow().last().filter(|e| e.dialog.kind == kind).map(|e| e.dialog.details.clone()).unwrap_or_default()
    })
}

/// Number of currently nested `lobbyops.rs` modal dialogs on the UI thread (`0` when none).
pub fn dialog_depth() -> usize {
    DIALOG_STACK.with(|s| s.borrow().len())
}

/// Answers the top model prompt (`true` = OK/Yes, `false` = Cancel/No).
pub fn end_dialog(accepted: bool) {
    if active_dialog_kind() == Some(LobbyDialogKind::ConnectWait) {
        return connect::cancel();
    }
    if create::cancel() || close_adapter(None) || files::close(false) {
        return;
    }
    if let Some(kind) = active_dialog_kind() {
        answer_dialog(kind, DialogAnswer { accepted, inputs: Vec::new() });
    }
}

/// One row of the lobby's adapter dialog: its adapter (0 the default row), the adapter's name (empty: the lobby's
/// unknown text; the default row has none) and its address (none on the default row), as the dialog lists them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AdapterRow {
    pub host: u32,
    pub name: String,
    pub address: String,
}

/// `LobbyGetNetAddresses(aList, true)`: this machine's adapters, each its name and address (host order). TEST ONLY:
/// In the test profile the LAN harness sets `EE_TEST_FAKE_ADAPTER=<name>,<a.b.c.d>` for both endpoints.
/// The fixture row supplements the real interfaces, which vary by machine.
fn adapter_list() -> Vec<(Vec<u8>, u32)> {
    #[allow(unused_mut)]
    let mut list = ee_won_net::ipaddr::local_addresses(true);
    #[cfg(feature = "test_profile")]
    if let Some(fake) = std::env::var("EE_TEST_FAKE_ADAPTER").ok().as_deref().and_then(fake_adapter) {
        list.push(fake);
    }
    list
}

/// `<name>,<a.b.c.d>` -> the adapter's name and host-order address.
#[cfg(any(test, feature = "test_profile"))]
fn fake_adapter(spec: &str) -> Option<(Vec<u8>, u32)> {
    let (name, address) = spec.rsplit_once(',')?;
    let ip: std::net::Ipv4Addr = address.trim().parse().ok()?;
    Some((name.trim().as_bytes().to_vec(), u32::from(ip)))
}

/// Take a single snapshot of the local adapters, including the fixture adapter in the test profile.
pub(crate) fn ask_adapter() {
    push_adapter(adapter_list(), ee_won_net::ipobj::ee_won_ipaddr_local_host() as u32);
}

fn push_adapter(adapters: Vec<(Vec<u8>, u32)>, local: u32) {
    let mut rows = vec![AdapterRow { host: 0, name: String::new(), address: String::new() }];
    for (name, host) in adapters {
        let mut ip = ee_won_net::ipobj::EeWonIpAddr::default();
        ip.set_host_order(host, 0);
        rows.push(AdapterRow {
            host,
            name: String::from_utf8_lossy(&name).into_owned(),
            address: ip.host_string(true).into_iter().map(char::from).collect(),
        });
    }
    // Reset selected the last matching adapter during insertion. EndUpdate then sorted
    // by the displayed name, keeping the default first and the selection on the same row.
    let selected = rows.iter().rposition(|row| row.host == local);
    let mut ordered: Vec<_> = rows.into_iter().enumerate().collect();
    let label = |row: &AdapterRow| {
        if row.name.is_empty() {
            crate::resource::text(crate::resource::EeWonLobbyRes::ChooseNetworkAdapterDialog_Unknown_String as usize)
        } else {
            units(&row.name)
        }
    };
    ordered.sort_by(|(_, a), (_, b)| {
        ee_won_core::items::adapter_order(a.host as i32, b.host as i32)
            .unwrap_or_else(|| {
                ee_won_core::guistring::compare_no_case(&label(a), &label(b), &ee_won_net::chat::CrtChat)
            })
            .cmp(&0)
    });
    let selected = ordered.iter().position(|(original, _)| Some(*original) == selected);
    let rows = ordered.into_iter().map(|(_, row)| row).collect();
    let entry = DialogEntry {
        dialog: LobbyDialog { kind: LobbyDialogKind::ChooseAdapter, title: String::new(), details: String::new() },
        owner: DialogOwner::Adapter { rows, selected },
    };
    DIALOG_STACK.with(|s| s.borrow_mut().push(entry));
}

/// The adapter prompt's rows and selected index, sorted by name after the default row.
pub fn adapter_dialog() -> Option<(Vec<AdapterRow>, Option<usize>)> {
    DIALOG_STACK.with(|s| match &s.borrow().last()?.owner {
        DialogOwner::Adapter { rows, selected } => Some((rows.clone(), *selected)),
        _ => None,
    })
}

fn close_adapter(host: Option<u32>) -> bool {
    DIALOG_STACK.with(|s| {
        let mut stack = s.borrow_mut();
        let Some(DialogOwner::Adapter { rows, .. }) = stack.last().map(|e| &e.owner) else { return false };
        if host.is_some_and(|host| !rows.iter().any(|row| row.host == host)) {
            return false;
        }
        stack.pop();
        true
    })
}

/// Only activate a row from the current prompt. Rebinding can broadcast lobby events, so pop it first.
pub fn activate_adapter(host: u32) -> bool {
    if !close_adapter(Some(host)) {
        return false;
    }
    crate::gameprv::ee_won_lobby_set_network_adapter(host as i32);
    true
}

#[path = "lanview_create.rs"]
pub(crate) mod create;
pub use create::{create_game_defaults, submit_create_game, CreateGame, GameAccess};

#[path = "lanview_connect.rs"]
pub(crate) mod connect;
pub use connect::{connect_dialog, ConnectLine, ConnectRow};

#[path = "lanview_files.rs"]
mod files;
pub(crate) use files::ask_saved_game;
pub use files::{delete_saved_game, file_dialog, load_saved_game};

/// The game room's Game Type chosen as the lobby's combo box chooses it (`EELobbyGameOptionsCtrl::ChangeGameType`):
/// a saved game (1) through the lobby's file dialog, the room reverting when it is cancelled. The host's only.
pub fn choose_game_type(choice: StagingGameType) {
    if !in_staging() || !is_captain() {
        return;
    }
    let owner = my_game();
    if choice == StagingGameType::SavedGame {
        // Keep the old game type until a load succeeds. A cancelled picker or
        // one that outlived its room cannot change a later hosted game.
        ask_saved_game(move |loaded| {
            if loaded && in_staging() && my_game() == owner && is_captain() {
                if let Some(game) = my_ee_game() {
                    game.call(G::SetOption, 0, StagingGameType::SavedGame.raw(), 0, 0);
                    game.call(G::SendGameState, 0, 0, 0, 0);
                }
            }
        });
    } else if let Some(game) = my_ee_game() {
        // ChangeGameType treats every other choice as a random map and
        // reopens slots reserved by the previous save.
        game.call(G::SetOption, 0, StagingGameType::RandomMap.raw(), 0, 0);
        for slot in 0..8 {
            if game.call(G::SlotRawOption, slot, 0, 0, 0) == isize::from(SlotState::Reserved.raw()) {
                game.call(G::SlotSetOpen, slot, 0, 0, 0);
            }
        }
        game.call(G::SendGameState, 0, 0, 0, 0);
    }
}

/// A text typed into the lobby's asked dialog `expected` (the routing logic's add friend and password dialogs): its
/// answer, an OK with the text.
fn submit_dialog_text(expected: LobbyDialogKind, value: &str) -> bool {
    answer_dialog(expected, DialogAnswer::ok(vec![value.to_owned()]))
}

/// Submits the entered friend name to the active `AddFriendDialog`.
/// Returns `false` if no `AddFriendDialog` is active.
pub fn submit_add_friend(name: &str) -> bool {
    submit_dialog_text(LobbyDialogKind::AddFriend, name)
}

/// Answers the active `LANNameDialog` with OK and the name (the lobby saves it as after its own OK). Returns
/// `false` if no `LANNameDialog` is active.
pub fn submit_lan_name(name: &str) -> bool {
    answer_dialog(LobbyDialogKind::LanName, DialogAnswer::ok(vec![name.to_owned()]))
}

/// Answers the active `LANPortDialog` with OK and the port. Returns `false` if no `LANPortDialog` is active.
pub fn submit_lan_port(port: u16) -> bool {
    answer_dialog(LobbyDialogKind::LanPort, DialogAnswer::ok(vec![port.to_string()]))
}

/// The LAN port dialog's ports: the LAN broadcast port it edits and the game's port it must differ from.
pub fn lan_port_dialog_ports() -> (u16, u16) {
    let game = crate::lobbyprv::ee_won_lobbyprv_get(crate::lobbyprv::EeWonLobbyPrvField::LobbyPort) as u16;
    (lobby_options().lan_broadcast_port, game)
}

/// Submits the entered password to the active `PasswordDialog`.
/// Returns `false` if no `PasswordDialog` is active.
pub fn submit_password(password: &str) -> bool {
    submit_dialog_text(LobbyDialogKind::Password, password)
}

/// Answers the active `DirectConnectDialog` with a name and an address (its Add): the lobby resolves the address
/// and adds (or renames) the game in the Direct Connect list. Returns `false` if no `DirectConnectDialog` is active.
pub fn submit_direct_connect(name: &str, address: &str) -> bool {
    answer_dialog(LobbyDialogKind::DirectConnect, DialogAnswer::ok(vec![name.to_owned(), address.to_owned()]))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn discovery_respects_show_games_in_progress() {
        let open = LanGame::default();
        let running = LanGame { in_progress: true, ..Default::default() };
        let games = vec![running, open.clone()];
        assert_eq!(visible_games(games.clone(), true), games);
        assert_eq!(visible_games(games, false), [open]);
    }

    #[test]
    fn internet_browser_resolves_home_within_each_tab_only() {
        let config = r#"//         GameBrowserCtrl HelpTab
        GameBrowserCtrl NewsTab
        {
            HomeLocation: @CommunityURL
        }
        GameBrowserCtrl HelpTab
        {
            HomeLocation: "https://example.invalid/Help" // default HelpRoot.html
        }"#;
        assert_eq!(tab_home(config, "NewsTab"), Some("@CommunityURL"));
        assert_eq!(tab_home(config, "HelpTab"), Some("https://example.invalid/Help"));
        assert_eq!(tab_home(config, "OtherTab"), None);
        let page = document("https://example.invalid/Help");
        assert!(page.starts_with("https://example.invalid/Help"));
        assert!(page.contains("the lobby shows no web pages"));
    }

    #[test]
    fn help_home_follows_the_installed_configuration() {
        assert_eq!(home_location(""), "help/HelpRoot.html");
        assert_eq!(home_location("  HomeLocation: \"help/French Edition.html\" // title"), "help/French Edition.html");
        assert_eq!(home_location("//HomeLocation: ignored\nhomelocation: help/page.htm"), "help/page.htm");
    }

    #[test]
    fn browser_tabs_restore_preferences_and_keep_the_previous_tab_behind_a_game() {
        let browser = LanBrowser::default();
        assert_eq!(browser.selected.get(), LanTab::Lan);
        assert!(browser.select(LanTab::DirectConnect));
        assert!(!browser.select(LanTab::DirectConnect));
        assert!(!browser.select(LanTab::Game));
        assert_eq!(browser.selected.get(), LanTab::DirectConnect);
        browser.help.replace(Some(String::from("cached")));
        assert!(!browser.enter("missing tab"));
        assert!(browser.help.borrow().is_none());
        assert_eq!(browser.selected.get(), LanTab::DirectConnect);
        assert!(browser.enter(&crate::lobbystrings::text("LobbyGlobal", "Help")));
        assert_eq!(browser.selected.get(), LanTab::Help);
    }

    #[test]
    fn slot_states_round_trip_their_option_values() {
        for raw in 0..5u8 {
            assert_eq!(SlotState::from_raw(raw).raw(), raw);
        }
        assert_eq!(SlotState::from_raw(9), SlotState::Open);
    }

    #[test]
    fn options_read_by_their_index() {
        let mut o = GameOptions::default();
        o.0[GameOption::MapSize as usize] = 3;
        o.0[GameOption::Victory as usize] = 1;
        assert_eq!(o.get(GameOption::MapSize), 3);
        assert_eq!(o.get(GameOption::Victory), 1);
        assert_eq!(GameOption::ALL.iter().enumerate().filter(|(i, o)| **o as usize != *i).count(), 0);
    }

    #[test]
    fn internet_game_selection_checks_current_group_name_and_join_status() {
        let kind = crate::staging::GAME_INTERNET as isize;
        let list = modelobj::made_new_game_list(kind) as isize;
        modelobj::hold(list);
        let g = modelobj::made_new_game_held(kind);
        modelobj::set(g, MF::GameGroupId, 14);
        modelobj::set_text(g, ModelText::GameName, ee_won_core::text::WonText::from("Match"));
        modelobj::set(g, MF::GameOpenSlots, 4);
        modelobj::set(g, MF::GameNumPlayers, 3);
        modelobj::set(g, MF::GamePing, 0xfffe);
        modelobj::set(g, MF::GameHasPassword, 1);
        modelobj::call(list, MC::GameListAdd, g, 0, 0);
        let row = internet_game(0, g).unwrap();
        assert_eq!((row.id, row.name.as_str(), row.players, row.capacity), (14, "Match", 3, 4));
        assert!(row.password && row.ping.is_none());
        assert_eq!(selected_game(list, 14, "Match"), Some(g));
        assert_eq!(selected_game(list, 14, "Old"), None);
        assert_eq!(selected_game(list, 65550, "Match"), None);
        assert_eq!(selected_game(list, 15, "Match"), None);
        modelobj::set(g, MF::GameNumPlayers, 4);
        assert_eq!(selected_game(list, 14, "Match"), None);
        modelobj::set(g, MF::GameNumPlayers, 3);
        modelobj::set(g, MF::GameInProgress, 1);
        assert_eq!(selected_game(list, 14, "Match"), None);
        modelobj::release(g);
        modelobj::release(list);
    }

    #[test]
    fn without_a_lobby_nothing_is_read_and_no_action_runs() {
        assert!(!is_open());
        assert!(!in_game());
        assert!(games().is_empty());
        assert!(internet_games().is_empty());
        internet_join_game(14, "Match");
        assert!(clients().is_empty());
        assert!(slots().is_empty());
        assert_eq!(options(), None);
        let key = GameKey([10, 0, 0, 1, 0x82, 0x35]);
        for target in [server::Server::Lan(key), server::Server::Direct(key), server::Server::Internet(1)] {
            assert!(!join(target, "Missing", ""));
        }
        assert!(!send_chat("hi", false));
        assert!(!on_login_screen());
        assert!(!internet_init_failed());
        assert!(!internet_retry_init());
        assert!(!internet_is_moderator());
        assert!(internet_players().is_empty());
        assert!(internet_chat_lines().is_empty());
        internet_send_chat("test", None);
        internet_send_chat("test", Some(&WhisperTarget { id: ClientId(7), user_id: 42, name: "someone".into() }));
    }

    #[test]
    fn whispers_require_a_unique_current_remote_player() {
        let mut players = vec![InternetPlayer {
            id: ClientId(0x4007),
            name: "Alice".into(),
            options: PlayerOptions::default(),
            is_me: false,
            friend: false,
            ignored: false,
            muted: false,
            moderator: false,
        }];
        let target = WhisperTarget { id: ClientId(0x4007), user_id: 0, name: "alice".into() };
        assert_eq!(whisper_recipient(&players, &target), Some(ClientId(0x4007)));
        assert_eq!(whisper_recipient(&players, &WhisperTarget { name: "Al".into(), ..target.clone() }), None);
        assert_eq!(whisper_recipient(&players, &WhisperTarget { user_id: 1, ..target.clone() }), None);
        assert_eq!(whisper_recipient(&players, &WhisperTarget { id: ClientId(0x4008), ..target.clone() }), None);
        players[0].is_me = true;
        assert_eq!(whisper_recipient(&players, &target), None);
        players.push(InternetPlayer { id: ClientId(0x4008), is_me: false, ..players[0].clone() });
        assert_eq!(whisper_recipient(&players, &target), None);
    }

    #[test]
    fn init_logic_error_state_and_retry_restart() {
        use crate::logics::{EeWonLogic, EeWonLogicCall as C, EeWonLogicKind, EeWonLogicOp as Op};
        use std::cell::Cell;

        thread_local! {
            static DNS_STARTS: Cell<u32> = const { Cell::new(0) };
        }

        DNS_STARTS.with(|n| n.set(0));
        let init = EeWonLogic::new(
            EeWonLogicKind::Init,
            std::ptr::null_mut(),
            Some(|_, op, _, _, _, _| match op {
                Op::DnsReady | Op::DnsTestReady => 1,
                Op::OpStatus => -1, // failed DNS lookup
                Op::RunDnsTest => {
                    DNS_STARTS.with(|n| n.set(n.get() + 1));
                    0
                }
                _ => 0,
            }),
        );
        assert_eq!(init.call(C::InitField, 0, 0, 0), 0, "no init errors initially");

        // Failing DNS test sets InitLogic's error bitmask.
        init.call(C::InitDns, 1, 0, 0);
        assert_ne!(init.call(C::InitField, 0, 0, 0), 0, "failed DNS sets InitLogic errors");

        // Retry (`InitStart` with retry=1) clears errors and restarts the DNS test.
        init.call(C::InitStart, 1, 0, 0);
        assert_eq!(init.call(C::InitField, 0, 0, 0), 0, "retry clears InitLogic errors");
        assert_eq!(DNS_STARTS.with(Cell::get), 1, "retry restarts DNS test");
    }

    #[test]
    fn answering_a_prompt_reveals_the_previous_one() {
        assert_eq!(active_dialog(), None);
        {
            ask_input(LobbyDialogKind::MessageBox, |_| {});
            assert_eq!(
                active_dialog(),
                Some(LobbyDialog { kind: LobbyDialogKind::MessageBox, title: String::new(), details: String::new() })
            );
            {
                ask_input(LobbyDialogKind::YesNo, |_| {});
                assert_eq!(
                    active_dialog(),
                    Some(LobbyDialog { kind: LobbyDialogKind::YesNo, title: String::new(), details: String::new() })
                );
                end_dialog(true);
            }
            assert_eq!(
                active_dialog(),
                Some(LobbyDialog { kind: LobbyDialogKind::MessageBox, title: String::new(), details: String::new() })
            );
            end_dialog(true);
        }
        assert_eq!(active_dialog(), None);
    }

    #[test]
    fn the_lobby_dialogs_an_external_ui_reads_need_their_own_running_dialog() {
        assert_eq!(adapter_dialog(), None);
        assert_eq!(connect_dialog(), None);
        assert_eq!(file_dialog(), None);
        assert!(!activate_adapter(0));
        assert!(!load_saved_game(Some(0)));
        assert!(!delete_saved_game(None));
        {
            ask_prompt(
                LobbyDialog { kind: LobbyDialogKind::YesNo, title: "Delete File?".into(), details: "Sure?".into() },
                |_| {},
            );
            let d = active_dialog().expect("the question");
            assert_eq!(
                (d.kind, d.title.as_str(), d.details.as_str()),
                (LobbyDialogKind::YesNo, "Delete File?", "Sure?")
            );
            end_dialog(false);
        }
        assert_eq!(active_dialog(), None);
    }

    #[test]
    fn a_fake_adapter_is_a_name_and_a_dotted_address() {
        assert_eq!(fake_adapter("Fixture Adapter,10.11.12.13"), Some((b"Fixture Adapter".to_vec(), 0x0a0b_0c0d)));
        assert_eq!(fake_adapter("no address"), None);
        assert_eq!(fake_adapter("x,300.1.1.1"), None);
    }

    #[test]
    fn adapter_prompt_populates_discovered_interfaces_and_the_optional_fixture() {
        let expected = adapter_list();
        ask_adapter();
        let (rows, _) = adapter_dialog().unwrap();
        assert_eq!(rows.len(), 1 + expected.len());
        for (name, host) in expected {
            assert!(rows[1..].iter().any(|row| row.host == host
                && row.name == String::from_utf8_lossy(&name)
                && row.address == std::net::Ipv4Addr::from(host).to_string()));
        }
        end_dialog(false);
    }

    #[test]
    fn adapter_end_update_sorts_names_without_case_and_tracks_the_selected_row() {
        let names = ["ens3", "ens4", "ens5", "worktunnel", "docker0", "Fixture Adapter"];
        let adapters = names.iter().enumerate().map(|(i, name)| (name.as_bytes().to_vec(), i as u32 + 1)).collect();
        push_adapter(adapters, 5);
        let (rows, selected) = adapter_dialog().unwrap();
        assert_eq!(rows.iter().map(|row| row.host).collect::<Vec<_>>(), [0, 5, 1, 2, 3, 6, 4]);
        assert_eq!(selected, Some(1));
        end_dialog(false);
    }

    #[test]
    fn adapter_prompt_keeps_default_order_and_selection_without_a_toolkit_list() {
        let host = u32::from_be_bytes([192, 0, 2, 9]);
        push_adapter(vec![("réseau".as_bytes().to_vec(), host), (Vec::new(), host)], host);
        assert!(model_dialog_active());
        let (rows, selected) = adapter_dialog().unwrap();
        assert_eq!(selected, Some(2));
        assert_eq!(rows[0], AdapterRow { host: 0, name: String::new(), address: String::new() });
        assert_eq!(rows[1], AdapterRow { host, name: "réseau".into(), address: "192.0.2.9".into() });
        assert!(rows[2].name.is_empty());
        assert!(!activate_adapter(host + 1));
        assert!(close_adapter(Some(host)));
        assert!(!model_dialog_active());
        push_adapter(Vec::new(), 0);
        assert_eq!(adapter_dialog().unwrap().1, Some(0));
        end_dialog(false);
        assert_eq!(adapter_dialog(), None);
        push_adapter(Vec::new(), host);
        assert_eq!(adapter_dialog().unwrap().1, None);
        cancel_input_dialogs();
        assert_eq!(dialog_depth(), 0);
    }

    #[test]
    fn input_answers_resume_once_and_may_immediately_open_the_next_prompt() {
        let (tx, rx) = std::sync::mpsc::channel();
        ask_input(LobbyDialogKind::LanName, move |answer| {
            assert!(!model_dialog_active());
            tx.send(answer).unwrap();
            ask_input(LobbyDialogKind::LanPort, move |answer| tx.send(answer).unwrap());
        });
        assert!(model_dialog_active());
        assert!(!submit_lan_port(8600));
        assert!(submit_lan_name("lanhost"));
        assert_eq!(rx.try_recv().unwrap(), DialogAnswer::ok(vec!["lanhost".into()]));
        assert!(!submit_lan_name("again"));
        assert!(submit_lan_port(8600));
        assert_eq!(rx.try_recv().unwrap(), DialogAnswer::ok(vec!["8600".into()]));
        assert!(!submit_lan_port(8600));
        assert_eq!(active_dialog(), None);
    }

    #[test]
    fn direct_connect_preserves_both_fields_even_if_an_underlying_wait_ends() {
        let wait = ee_won_net::rc::WonObj::from_addr(0x4000);
        ask_status(
            LobbyDialog {
                kind: LobbyDialogKind::StatusWait { cancelable: false },
                title: String::new(),
                details: String::new(),
            },
            wait,
            || {},
        );
        let (tx, rx) = std::sync::mpsc::channel();
        ask_input(LobbyDialogKind::DirectConnect, move |answer| tx.send(answer).unwrap());
        assert!(finish_status(wait, None));
        assert_eq!(dialog_depth(), 1);
        assert!(!submit_lan_name("wrong-dialog"));
        assert!(submit_direct_connect("loopback", "127.0.0.1:33350"));
        assert_eq!(rx.try_recv().unwrap(), DialogAnswer::ok(vec!["loopback".into(), "127.0.0.1:33350".into()]));
        assert!(!submit_direct_connect("loopback", "127.0.0.1"));
    }

    #[test]
    fn shutdown_cancels_covered_prompts() {
        let (tx, rx) = std::sync::mpsc::channel();
        ask_input(LobbyDialogKind::Password, move |answer| tx.send(answer).unwrap());
        ask_input(LobbyDialogKind::MessageBox, |_| {});
        assert!(model_dialog_active());
        assert!(!submit_password("covered"));
        cancel_input_dialogs();
        assert_eq!(rx.try_recv().unwrap(), DialogAnswer::cancel());
        assert_eq!(dialog_depth(), 0);
    }

    #[test]
    fn credits_keep_blank_rows_and_inherit_colours_until_resource_reload() {
        reset_credits();
        add_credit("Intro".into(), u32::MAX);
        add_credit("Title".into(), 0x80);
        add_credit(String::new(), u32::MAX);
        add_credit("Name".into(), 0x800000);
        add_credit("Next".into(), u32::MAX);
        assert!(active_credits().is_empty());
        ask_input(LobbyDialogKind::Credits, |_| {});
        let rows = active_credits();
        let lines: Vec<_> = rows.iter().map(|r| (r.text.as_str(), r.color)).collect();
        assert_eq!(lines, [("Intro", 0), ("Title", 0x80), ("", 0x80), ("Name", 0x800000), ("Next", 0x800000)]);
        end_dialog(false);
        assert!(active_credits().is_empty());
        reset_credits();
        ask_input(LobbyDialogKind::Credits, |_| {});
        assert!(active_credits().is_empty());
        end_dialog(false);
    }

    #[test]
    fn terms_prompt_reads_and_keeps_both_pages_until_accept_or_decline() {
        let dir = std::env::temp_dir().join(format!("ee_won_lobby_terms_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let (sys, game) = (dir.join("system.txt"), dir.join("game.txt"));
        std::fs::write(&sys, b"System\r\nterms").unwrap();
        std::fs::write(&game, b"Game terms").unwrap();
        let paths = [sys.to_str().unwrap().as_bytes().to_vec(), game.to_str().unwrap().as_bytes().to_vec()];
        let (tx, rx) = std::sync::mpsc::channel();
        let accept = tx.clone();
        ask_terms(paths.clone(), move |yes| accept.send(yes).unwrap());
        std::fs::remove_file(sys).unwrap();
        assert_eq!(active_dialog_kind(), Some(LobbyDialogKind::TermsOfUse));
        assert_eq!(active_dialog_details(LobbyDialogKind::TermsOfUse), "System\nterms\n\nGame terms");
        assert_eq!(active_dialog_details(LobbyDialogKind::Credits), "");
        end_dialog(true);
        assert!(rx.try_recv().unwrap());
        ask_terms(paths, move |yes| tx.send(yes).unwrap());
        assert_eq!(active_dialog_details(LobbyDialogKind::TermsOfUse), "Game terms");
        end_dialog(false);
        assert!(!rx.try_recv().unwrap());
        std::fs::remove_file(game).unwrap();
        std::fs::remove_dir(dir).unwrap();
    }

    #[test]
    fn routing_inputs_do_not_need_a_toolkit_shell() {
        let (tx, rx) = std::sync::mpsc::channel();
        let friend = tx.clone();
        ask_input(LobbyDialogKind::AddFriend, move |answer| friend.send(answer).unwrap());
        assert!(!submit_password("wrong-dialog"));
        assert!(submit_add_friend("Alice"));
        assert_eq!(rx.try_recv().unwrap(), DialogAnswer::ok(vec!["Alice".into()]));
        ask_input(LobbyDialogKind::Password, move |answer| tx.send(answer).unwrap());
        assert!(!submit_add_friend("wrong-dialog"));
        end_dialog(false);
        assert_eq!(rx.try_recv().unwrap(), DialogAnswer::cancel());
        assert!(!submit_password("late"));
    }
}
