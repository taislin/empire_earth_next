//! The LAN lobby as an outside UI sees it (the iced screens, docs/progress/iced-migration-plan.md phase 2 item 4):
//! typed reads of the lobby's LAN state and the actions a screen performs, over the objects the old GUI drives
//! (LanLogic, StagingLogic, the model's games and clients, the EE game's slots and options). Nothing here is a
//! handle: games are keyed by their address, clients by their id, slots by their index.
//!
//! UI thread only (the lobby's message loop). An action may run one of the lobby's modal loops (a confirmation, the
//! join's status wait) before it returns.

use crate::eegame::{EeGameRef, EeWonEeGameCall as G};
use crate::lanobj::LanChatLine;
use crate::modelobj::{self, EeWonModelCall as MC, EeWonModelField as MF, ModelText};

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
    pub show_details: bool,
    /// the EE game's options the summary carried (the Starting Epoch and Map Type columns), None for a plain game
    pub options: Option<GameOptions>,
}

/// One client of the current game.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LanClient {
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
    if !is_open() {
        return LanTab::Lan;
    }
    LanTab::from_raw(crate::gameprv::lan_active_tab())
}

/// Switches the active top tab on the WON LAN screen.
pub fn set_active_tab(tab: LanTab) {
    if is_open() {
        crate::gameprv::lan_set_active_tab(tab as i32);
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
    is_open() && crate::gameprv::login_screen_on_create_account()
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
        crate::gameprv::ee_won_lobby_show_lobby_tab();
    }
}

/// TEST ONLY: switches `LobbyContainer` to `LoginScreen`.
#[cfg(feature = "test_profile")]
pub fn internet_show_login_screen() {
    if is_open() {
        crate::gameprv::ee_won_lobby_show_login_screen();
    }
}

/// Switches `LobbyContainer` to `LanScreen`.
pub fn show_lan_screen() {
    if is_open() {
        crate::gameprv::ee_won_lobby_show_lan_screen();
    }
}

/// Switches `LoginScreen`'s right panel to Create Account (`LobbyShowCreateAccount` / page 1).
pub fn open_create_account() {
    if is_open() {
        crate::gameprv::ee_won_lobby_show_login_page(1);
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
    if !is_open() {
        return false;
    }
    let Some(me) = crate::lobbyprv::route_call(crate::routelogic::EeWonRouteLogicCall::MyClient, 0, 0) else {
        return false;
    };
    me != 0 && modelobj::call(me, MC::ClientModerator, 0, 0, 0) != 0
}

/// The players in the current Internet routing room, in list order.
pub fn internet_players() -> Vec<LanClient> {
    if !is_open() {
        return Vec::new();
    }
    let Some(list) = crate::lobbyprv::route_call(crate::routelogic::EeWonRouteLogicCall::ClientList, 0, 0) else {
        return Vec::new();
    };
    if list == 0 {
        return Vec::new();
    }
    let me = crate::lobbyprv::route_call(crate::routelogic::EeWonRouteLogicCall::MyClient, 0, 0).unwrap_or(0);
    (0..modelobj::call(list, MC::ListCount, 0, 0, 0))
        .map(|i| modelobj::call(list, MC::ListAt, i, 0, 0))
        .filter(|&c| c != 0)
        .map(|c| {
            let ping = modelobj::call(c, MC::ClientPing, 0, 0, 0) as u16;
            LanClient {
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
            let ping = u16::try_from(raw_ping).ok().filter(|&p| p < 0xfffe);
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
                show_details: modelobj::get(g, MF::GameShowDetails) != 0,
                options: modelobj::shell_ee_ref(g).map(|ee| read_options(&ee)),
            })
        })
        .collect()
}

/// The games LAN discovery found, in the list's order.
pub fn games() -> Vec<LanGame> {
    let Some(lan) = crate::gameprv::lan_logic() else { return Vec::new() };
    let Some(owned) = lan.owned() else { return Vec::new() };
    read_game_list(owned.lan_games())
}

/// The games saved in the Direct Connect list, in the list's order.
pub fn direct_games() -> Vec<LanGame> {
    let Some(lan) = crate::gameprv::lan_logic() else { return Vec::new() };
    let Some(owned) = lan.owned() else { return Vec::new() };
    read_game_list(owned.direct_games())
}

/// The discovered or direct-connect game with the key `key` (its shell; 0: gone).
fn find_game(key: GameKey) -> isize {
    let Some(lan) = crate::gameprv::lan_logic() else { return 0 };
    let Some(owned) = lan.owned() else { return 0 };
    for list in [owned.lan_games(), owned.direct_games()] {
        if let Some(g) = modelobj::game_list_games(list)
            .into_iter()
            .find(|&g| modelobj::game_address(g).is_some_and(|a| a.six() == key.0))
        {
            return g;
        }
    }
    0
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

/// The chat lines of the current game, oldest first.
pub fn chat() -> Vec<LanChatLine> {
    crate::gameprv::lan_logic().map(|l| l.chat_lines()).unwrap_or_default()
}

/// Active bottom tab index of the live staging room's `BottomTabCtrl` (`0` = Game Options, `1` = Team Chat).
pub fn staging_bottom_tab() -> u8 {
    use ee_won_gui::tabobj::{EeWonTabCall as T, EeWonTabField as F};
    let Some(tab) = crate::lobbyctl::active_staging_bottom_tab() else { return 0 };
    let id = tab.call(T::GetField, F::CurTabId as isize, 0) as i32;
    u8::try_from(id).unwrap_or(0)
}

/// Switches the live staging room's `BottomTabCtrl` to `tab` (`0` = Game Options, `1` = Team Chat).
pub fn set_staging_bottom_tab(tab: u8) {
    use ee_won_gui::tabobj::EeWonTabCall as T;
    if let Some(ctrl) = crate::lobbyctl::active_staging_bottom_tab() {
        ctrl.call(T::SetCurTab, tab as isize, 1);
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
    let c = crate::eecolor::palette(i as usize);
    [(c >> 16) as u8, (c >> 8) as u8, c as u8]
}

// ---- the actions

/// Clears the list and asks the LAN again (the Refresh button).
pub fn refresh() {
    crate::gameprv::lan_refresh_games();
}

/// Joins the discovered game `key`, with `password` for a game that has one (the password dialog is not asked;
/// a wrong password ends the join after the lobby's message). The join goes on behind the lobby's status waits
/// (`in_staging` once it is in). False when the game is gone.
pub fn join(key: GameKey, password: &str) -> bool {
    let game = find_game(key);
    let Some(lan) = crate::gameprv::lan_logic() else { return false };
    if game == 0 {
        return false;
    }
    let owned = lan.owned();
    if let Some(o) = owned {
        o.preset_password(Some(password.encode_utf16().collect()));
    }
    // the lobby's own: the game's shell is held by the list while the join copies it
    modelobj::hold(game);
    let _ = crate::lobbyprv::staging_call(crate::stagingobj::EeWonStagingCall::JoinGame, game, 0, 0);
    modelobj::release(game);
    // the preset is the LAN logic's until the join ends (its connect and reply waits are asked)
    true
}

/// Hosts a game named `name` (`password` empty: open to all) without the create dialog.
pub fn host(name: &str, password: &str) {
    if let Some(staging) = crate::lobbyprv::staging() {
        staging.host_game_named(&units(name), &units(password));
    }
}

/// Sends a chat line to the current game (`team`: to this player's team); false when not in a game.
pub fn send_chat(line: &str, team: bool) -> bool {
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

/// Changes a slot's option (the host any slot's; a player its own team and colour). The host refuses a change it
/// does not allow and the slot shows its value again.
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
    let speed_idx = crate::lobbyctl::connection_speed_index(speed).clamp(0, 5) as usize;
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

/// The Options tab's check box of `flag` set to `value` as a person's click does: the lobby's own handler
/// (`LobbyOptionsCtrl::HandleButton`) saves and applies it (the lobby music stopped or resumed, the click sound
/// muted, the games list told to show or hide the games in progress) and the tab's check box shows it.
pub fn set_lobby_option_flag(flag: LobbyOptionFlag, value: bool) {
    if !is_open() {
        return;
    }
    if !crate::lobbyctl::apply_lobby_option(option_button_id(flag), value) {
        // no options tab built yet: the preference alone, as the tab reads it when it is
        use crate::prefsobj::EeWonPrefsFlag as F;
        let f = match flag {
            LobbyOptionFlag::ShowBanners => F::CrossPromotion,
            LobbyOptionFlag::LobbySoundEffects => F::LobbySoundEffects,
            LobbyOptionFlag::ChatSoundEffects => F::ChatSoundEffects,
            LobbyOptionFlag::StagingSoundEffects => F::StagingSoundEffects,
            LobbyOptionFlag::LobbyMusic => F::LobbyMusic,
            LobbyOptionFlag::ShowGamesInProgress => F::ShowGamesInProgress,
            LobbyOptionFlag::ShowConfirmations => F::ShowConfirmations,
        };
        crate::persistobj::game_num(crate::persistobj::EeWonPersistCall::ChangeFlag, f as i64, i64::from(value));
    }
}

/// The Options tab's check box of `flag`: its control id (LobbyOptionsCtrl.cpp).
fn option_button_id(flag: LobbyOptionFlag) -> isize {
    match flag {
        LobbyOptionFlag::ShowBanners => 3,
        LobbyOptionFlag::LobbySoundEffects => 6,
        LobbyOptionFlag::ChatSoundEffects => 2,
        LobbyOptionFlag::StagingSoundEffects => 12,
        LobbyOptionFlag::LobbyMusic => 5,
        LobbyOptionFlag::ShowGamesInProgress => 11,
        LobbyOptionFlag::ShowConfirmations => 10,
    }
}

/// The Internet options' own check boxes (LobbyOptionsCtrl(false)'s, besides [`LobbyOptionFlag`]'s).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum InternetOptionFlag {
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
    let id = match flag {
        InternetOptionFlag::AutoPingGames => 1,
        InternetOptionFlag::FilterDirtyWords => 0x30d55,
        InternetOptionFlag::AnonymousToFriends => 0x30d56,
    };
    let _ = crate::lobbyctl::apply_lobby_option(id, value);
}

/// The Internet options' own flags (auto ping, the dirty-word filter, the anonymity) as saved.
pub fn internet_option_flags() -> [(InternetOptionFlag, bool); 3] {
    use crate::prefsobj::EeWonPrefsFlag as F;
    if !is_open() {
        return [
            (InternetOptionFlag::AutoPingGames, false),
            (InternetOptionFlag::FilterDirtyWords, false),
            (InternetOptionFlag::AnonymousToFriends, false),
        ];
    }
    [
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
    let speed = crate::lobbyctl::connection_speed(index.min(5) as i32) as i64;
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
        crate::persistobj::game_num(crate::persistobj::EeWonPersistCall::RestoreDefaults, 0, 0);
    }
}

/// Reads the live Help tab text and navigation state from `LanScreen`'s `HelpTab` (`GameBrowserCtrl`).
pub fn help_state() -> HelpBrowserState {
    if !is_open() {
        return HelpBrowserState::default();
    }
    let help_comp = crate::gameprv::lan_help_tab();
    if help_comp == 0 {
        return HelpBrowserState::default();
    }
    let Some(ctl) = crate::lobbyctl::lobbyctl_of_handle(help_comp) else {
        return HelpBrowserState::default();
    };
    let browser_comp = ctl.browser_component();
    let text = ee_won_gui::browserobj::lookup(browser_comp).map(|b| b.page_text()).unwrap_or_default();
    HelpBrowserState { text, status: String::new(), can_back: false, can_forward: false, can_stop: false }
}

/// Dispatches a navigation or find action to `LanScreen`'s `HelpTab` (`GameBrowserCtrl` / `BrowserComponent`).
pub fn help_action(action: HelpAction) {
    if !is_open() {
        return;
    }
    let help_comp = crate::gameprv::lan_help_tab();
    if help_comp == 0 {
        return;
    }
    let Some(ctl) = crate::lobbyctl::lobbyctl_of_handle(help_comp) else {
        return;
    };
    match action {
        HelpAction::Home => {
            ctl.call(crate::lobbyctl::EeWonLobbyCtlCall::ResetBrowser, 0, 0, 0);
        }
        HelpAction::Refresh => {
            let browser_comp = ctl.browser_component();
            if let Some(browser) = ee_won_gui::browserobj::lookup(browser_comp) {
                browser.call(ee_won_gui::browserobj::EeWonBrowserCall::Refresh, 0, 0, 0, 0, 0);
            }
        }
        HelpAction::Back
        | HelpAction::Forward
        | HelpAction::Stop
        | HelpAction::FindNext { .. }
        | HelpAction::FindPrev { .. } => {}
    }
}

/// Which kind of modal dialog `lobbyops.rs` / `logicshell.rs` is currently running on the UI thread.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LobbyDialogKind {
    /// `Op::MessageBox | Op::MessageBoxRows` (OK-only message/error box).
    MessageBox,
    /// `Op::YesNo` (Yes/No confirmation dialog).
    YesNo,
    /// `Op::RunOpWithStatusMode | Op::RunOpWithStatusRows` (async operation status wait).
    StatusWait { cancelable: bool },
    /// `TOUDialog` (`AccountLogic::ShowTOU`).
    TermsOfUse,
    /// `CreditsDialog` (`AccountLogic::ShowCredits`).
    Credits,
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

#[derive(Clone, Copy, Debug)]
pub(crate) struct DialogInputTarget {
    pub logic: isize,
    pub slot: usize,
    pub member: isize,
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

#[derive(Clone)]
struct DialogEntry {
    dialog: LobbyDialog,
    input: Option<DialogInputTarget>,
    /// asked with an answer ([`push_dialog_asked`]): the external UI's answer, once given
    asked: bool,
    answer: Option<DialogAnswer>,
    /// the lobby's dialog whose rows and buttons an external UI reads and presses
    lobby_dialog: Option<crate::lobbydlg::LobbyDlgRef>,
    /// the adapter dialog's adapters' names by host (its list holds them as cell texts)
    adapter_names: Vec<(u32, String)>,
}

impl DialogEntry {
    fn new(dialog: LobbyDialog, input: Option<DialogInputTarget>) -> DialogEntry {
        DialogEntry { dialog, input, asked: false, answer: None, lobby_dialog: None, adapter_names: Vec::new() }
    }
}

thread_local! {
    static DIALOG_STACK: std::cell::RefCell<Vec<DialogEntry>> = const { std::cell::RefCell::new(Vec::new()) };
}

/// RAII guard that removes its [`LobbyDialog`] entry when the modal loop returns.
pub(crate) struct DialogGuard {
    _private: (),
}

impl Drop for DialogGuard {
    fn drop(&mut self) {
        DIALOG_STACK.with(|s| {
            s.borrow_mut().pop();
        });
    }
}

/// Pushes the active modal dialog for the duration of a `lobbyops.rs` dialog call.
pub(crate) fn push_dialog(kind: LobbyDialogKind, title_ptr: isize, details_ptr: isize) -> DialogGuard {
    let dialog = LobbyDialog { kind, title: text(title_ptr), details: text(details_ptr) };
    DIALOG_STACK.with(|s| s.borrow_mut().push(DialogEntry::new(dialog, None)));
    DialogGuard { _private: () }
}

/// Pushes the active modal dialog with its title and details as texts.
pub(crate) fn push_dialog_texts(kind: LobbyDialogKind, title: String, details: String) -> DialogGuard {
    let dialog = LobbyDialog { kind, title, details };
    DIALOG_STACK.with(|s| s.borrow_mut().push(DialogEntry::new(dialog, None)));
    DialogGuard { _private: () }
}

/// Pushes the active modal dialog `kind` for the duration of the lobby's run of its dialog `lobby_dialog`: an
/// external UI reads its rows from that dialog and presses its buttons ([`adapter_dialog`], [`connect_dialog`],
/// [`file_dialog`]).
pub(crate) fn push_dialog_on(kind: LobbyDialogKind, lobby_dialog: Option<crate::lobbydlg::LobbyDlgRef>) -> DialogGuard {
    let dialog = LobbyDialog { kind, title: String::new(), details: String::new() };
    let mut entry = DialogEntry::new(dialog, None);
    entry.lobby_dialog = lobby_dialog;
    if kind == LobbyDialogKind::ChooseAdapter {
        entry.adapter_names = crate::ctlgame::adapter_list()
            .into_iter()
            .map(|(name, host)| (host, name.iter().map(|&b| b as char).collect()))
            .collect();
    }
    DIALOG_STACK.with(|s| s.borrow_mut().push(entry));
    DialogGuard { _private: () }
}

/// Pushes the active modal dialog along with the `InputBox` slot that receives text
/// submitted from an external UI (`submit_add_friend` / `submit_password`).
pub(crate) fn push_dialog_with_input(
    kind: LobbyDialogKind,
    title_ptr: isize,
    details_ptr: isize,
    target: DialogInputTarget,
) -> DialogGuard {
    let dialog = LobbyDialog { kind, title: text(title_ptr), details: text(details_ptr) };
    DIALOG_STACK.with(|s| s.borrow_mut().push(DialogEntry::new(dialog, Some(target))));
    DialogGuard { _private: () }
}

/// Pushes the dialog the lobby logic asked for an answer (`logicshell.rs`'s `ask`) until it ends: an external UI
/// answers it with [`answer_dialog`].
pub(crate) fn push_dialog_asked(kind: LobbyDialogKind) -> DialogGuard {
    let dialog = LobbyDialog { kind, title: String::new(), details: String::new() };
    let mut entry = DialogEntry::new(dialog, None);
    entry.asked = true;
    DIALOG_STACK.with(|s| s.borrow_mut().push(entry));
    DialogGuard { _private: () }
}

/// The top dialog's answer from an external UI, taken (None: none given, or no dialog).
pub(crate) fn take_answer() -> Option<DialogAnswer> {
    DIALOG_STACK.with(|s| s.borrow_mut().last_mut().and_then(|e| e.answer.take()))
}

/// Answers the lobby's dialog `kind` when it is the one up and was asked for an answer: the lobby logic takes
/// `answer` once the dialog has ended (its accepted ends it as OK, else as Cancel). Returns `false` without it.
pub fn answer_dialog(kind: LobbyDialogKind, answer: DialogAnswer) -> bool {
    let accepted = answer.accepted;
    let taken = DIALOG_STACK.with(|s| match s.borrow_mut().last_mut() {
        Some(e) if e.asked && e.dialog.kind == kind => {
            e.answer = Some(answer);
            true
        }
        _ => false,
    });
    if taken {
        end_dialog(accepted);
    }
    taken
}

/// Pushes the active modal dialog for the duration of a `lobbyops.rs` dialog call, its title and details the lobby's
/// resource strings `title_row` and `details_row` (`resource::string_slot`'s rows: the slot is a `GUIString`, not its
/// data, so the texts are read by row).
pub(crate) fn push_dialog_rows(kind: LobbyDialogKind, title_row: usize, details_row: usize) -> DialogGuard {
    let read = |row: usize| crate::resource::text(row).into_iter().filter_map(char::from_u32).collect::<String>();
    let dialog = LobbyDialog { kind, title: read(title_row), details: read(details_row) };
    DIALOG_STACK.with(|s| s.borrow_mut().push(DialogEntry::new(dialog, None)));
    DialogGuard { _private: () }
}

/// The lobby's active modal dialog (UI thread; `None` when no `lobbyops.rs` dialog is running).
pub fn active_dialog() -> Option<LobbyDialog> {
    DIALOG_STACK.with(|s| s.borrow().last().map(|e| e.dialog.clone()))
}

/// Number of currently nested `lobbyops.rs` modal dialogs on the UI thread (`0` when none).
pub fn dialog_depth() -> usize {
    DIALOG_STACK.with(|s| s.borrow().len())
}

/// Ends the lobby's active modal dialog loop (`true` = OK/Yes, `false` = Cancel/No).
pub fn end_dialog(accepted: bool) {
    let manager = ee_won_gui::gamewin::ee_won_wm_default() as isize;
    if let Some(wm) = ee_won_gui::gamewin::made::wm_obj(manager) {
        let result = if accepted { DIALOG_OK } else { DIALOG_CANCEL };
        wm.call(ee_won_gui::wmobj::EeWonWmCall::EndDialog, result as isize, 0, 0, 0);
    }
}

/// The top dialog when it is `kind` and runs on a lobby dialog: that dialog and the entry.
fn top_dialog(kind: LobbyDialogKind) -> Option<(crate::lobbydlg::LobbyDlgRef, DialogEntry)> {
    let entry = DIALOG_STACK.with(|s| s.borrow().last().cloned())?;
    if entry.dialog.kind != kind {
        return None;
    }
    let dlg = entry.lobby_dialog.clone()?;
    Some((dlg, entry))
}

/// One row of the lobby's adapter dialog: its adapter (0 the default row), the adapter's name (empty: the lobby's
/// unknown text; the default row has none) and its address (none on the default row), as the dialog lists them.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AdapterRow {
    pub host: u32,
    pub name: String,
    pub address: String,
}

/// The lobby's running adapter dialog: its rows in the list's order and the selected row (None: no adapter dialog).
pub fn adapter_dialog() -> Option<(Vec<AdapterRow>, Option<usize>)> {
    let (dlg, entry) = top_dialog(LobbyDialogKind::ChooseAdapter)?;
    let (hosts, selected) = dlg.adapter_rows();
    let rows = hosts
        .into_iter()
        .map(|host| {
            if host == 0 {
                return AdapterRow { host, name: String::new(), address: String::new() };
            }
            let name = entry.adapter_names.iter().find(|(h, _)| *h == host).map(|(_, n)| n.clone()).unwrap_or_default();
            let mut ip = ee_won_net::ipobj::EeWonIpAddr::default();
            ip.set_host_order(host, 0);
            let address = ip.host_string(true).iter().map(|&b| b as char).collect();
            AdapterRow { host, name, address }
        })
        .collect();
    Some((rows, selected))
}

/// The adapter dialog's Activate with adapter `host`'s row selected (the lobby then uses the selected adapter, as
/// after its own Activate). Returns `false` without the dialog or that row.
pub fn activate_adapter(host: u32) -> bool {
    let Some((dlg, _)) = top_dialog(LobbyDialogKind::ChooseAdapter) else { return false };
    if !dlg.adapter_select(host) {
        return false;
    }
    end_dialog(true);
    true
}

/// A line of the lobby's connect dialog.
pub use crate::lobbydlg::ConnectLine;

/// One line of the lobby's connect dialog: the slot's player and its image.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ConnectRow {
    pub slot: u8,
    pub name: String,
    pub line: ConnectLine,
}

/// The lobby's running connect dialog: whether this player hosts the game (its button Abort Launch, else Leave
/// Game) and its lines (None: no connect dialog).
pub fn connect_dialog() -> Option<(bool, Vec<ConnectRow>)> {
    let (dlg, _) = top_dialog(LobbyDialogKind::ConnectWait)?;
    let names = slots();
    let rows = dlg
        .connect_lines()
        .into_iter()
        .map(|(slot, line)| {
            let name = names.get(slot as usize).map(|s| s.name.clone()).unwrap_or_default();
            ConnectRow { slot, name, line }
        })
        .collect();
    Some((is_captain(), rows))
}

/// The lobby's running file dialog: its entries (the saved games' names) in the list's order and the selected one
/// (None: no file dialog).
pub fn file_dialog() -> Option<(Vec<String>, Option<usize>)> {
    let (dlg, _) = top_dialog(LobbyDialogKind::LobbyFile)?;
    Some(dlg.file_entries())
}

/// The file dialog's Load with entry `index` selected (none: as selected; the lobby's own load: a file it cannot use
/// is refused with its message, the dialog stays). Returns `false` without the dialog or that entry.
pub fn load_saved_game(index: Option<usize>) -> bool {
    match top_dialog(LobbyDialogKind::LobbyFile) {
        Some((dlg, _)) => dlg.file_load(index),
        None => false,
    }
}

/// The file dialog's Delete with entry `index` selected (none: as selected; the lobby's question, then the file
/// removed on a yes). Returns `false` without the dialog or that entry.
pub fn delete_saved_game(index: Option<usize>) -> bool {
    match top_dialog(LobbyDialogKind::LobbyFile) {
        Some((dlg, _)) => dlg.file_delete(index),
        None => false,
    }
}

/// The game room's Game Type chosen as the lobby's combo box chooses it (`EELobbyGameOptionsCtrl::ChangeGameType`):
/// a saved game (1) through the lobby's file dialog, the room reverting when it is cancelled. The host's only.
pub fn choose_game_type(selection: u32) {
    if is_open() && is_captain() {
        crate::lobbyctl::choose_game_type(selection as isize);
    }
}

/// A text typed into the lobby's dialog `expected` that is still run by its nested loop (the routing logic's add
/// friend and password dialogs): the text set into its input, the dialog ended with OK, the answer kept on the entry.
fn submit_dialog_text(expected: LobbyDialogKind, value: &str) -> bool {
    let entry = DIALOG_STACK.with(|s| s.borrow().last().cloned());
    let Some(entry) = entry else {
        return false;
    };
    if entry.dialog.kind != expected {
        return false;
    }
    if entry.asked {
        return answer_dialog(expected, DialogAnswer::ok(vec![value.to_owned()]));
    }
    if let Some(target) = entry.input {
        let _ = crate::lobbytext::set_dialog_input(target, value);
    }
    DIALOG_STACK.with(|s| {
        if let Some(e) = s.borrow_mut().last_mut() {
            e.answer = Some(DialogAnswer::ok(vec![value.to_owned()]));
        }
    });
    end_dialog(true);
    true
}

/// Submits the entered friend name to the active `AddFriendDialog` and ends the modal loop with `DIALOG_OK`.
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

/// Submits the entered password to the active `PasswordDialog` and ends the modal loop with `DIALOG_OK`.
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
fn top_answer() -> Option<(LobbyDialogKind, DialogAnswer)> {
    DIALOG_STACK.with(|s| s.borrow().last().and_then(|e| Some((e.dialog.kind, e.answer.clone()?))))
}

#[cfg(test)]
mod tests {
    use super::*;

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
    fn without_a_lobby_nothing_is_read_and_no_action_runs() {
        assert!(!is_open());
        assert!(!in_game());
        assert!(games().is_empty());
        assert!(clients().is_empty());
        assert!(slots().is_empty());
        assert_eq!(options(), None);
        assert!(!join(GameKey([10, 0, 0, 1, 0x82, 0x35]), ""));
        assert!(!send_chat("hi", false));
        assert!(!on_login_screen());
        assert!(!internet_init_failed());
        assert!(!internet_retry_init());
        assert!(!internet_is_moderator());
        assert!(internet_players().is_empty());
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
    fn dialog_stack_pushes_and_pops_with_raii() {
        assert_eq!(active_dialog(), None);
        {
            let _g1 = push_dialog(LobbyDialogKind::MessageBox, 0, 0);
            assert_eq!(
                active_dialog(),
                Some(LobbyDialog { kind: LobbyDialogKind::MessageBox, title: String::new(), details: String::new() })
            );
            {
                let _g2 = push_dialog(LobbyDialogKind::YesNo, 0, 0);
                assert_eq!(
                    active_dialog(),
                    Some(LobbyDialog { kind: LobbyDialogKind::YesNo, title: String::new(), details: String::new() })
                );
            }
            assert_eq!(
                active_dialog(),
                Some(LobbyDialog { kind: LobbyDialogKind::MessageBox, title: String::new(), details: String::new() })
            );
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
            // a kind pushed without a lobby dialog under it has no rows
            let _g = push_dialog_on(LobbyDialogKind::LobbyFile, None);
            assert_eq!(active_dialog().map(|d| d.kind), Some(LobbyDialogKind::LobbyFile));
            assert_eq!(file_dialog(), None);
            assert_eq!(connect_dialog(), None);
        }
        {
            let _g = push_dialog_texts(LobbyDialogKind::YesNo, "Delete File?".into(), "Sure?".into());
            let d = active_dialog().expect("the question");
            assert_eq!(
                (d.kind, d.title.as_str(), d.details.as_str()),
                (LobbyDialogKind::YesNo, "Delete File?", "Sure?")
            );
        }
        assert_eq!(active_dialog(), None);
    }

    #[test]
    fn submit_lan_name_and_port_require_their_own_asked_dialog() {
        assert!(!submit_lan_name("lanhost"));
        assert!(!submit_lan_port(8600));
        {
            let _g = push_dialog_asked(LobbyDialogKind::LanName);
            assert!(!submit_lan_port(8600));
            assert!(submit_lan_name("lanhost"));
            assert_eq!(top_answer(), Some((LobbyDialogKind::LanName, DialogAnswer::ok(vec!["lanhost".into()]))));
            assert_eq!(take_answer(), Some(DialogAnswer::ok(vec!["lanhost".into()])));
            assert_eq!(take_answer(), None);
        }
        {
            let _g = push_dialog_asked(LobbyDialogKind::LanPort);
            assert!(!submit_lan_name("wrong-dialog"));
            assert!(submit_lan_port(8600));
            assert_eq!(top_answer(), Some((LobbyDialogKind::LanPort, DialogAnswer::ok(vec!["8600".into()]))));
        }
        {
            // a dialog run by its own loop is not answered this way
            let _g = push_dialog(LobbyDialogKind::LanName, 0, 0);
            assert!(!submit_lan_name("lanhost"));
        }
    }

    #[test]
    fn submit_direct_connect_requires_its_dialog_and_takes_both_inputs() {
        assert!(!submit_direct_connect("loopback", "127.0.0.1"));
        {
            let _g = push_dialog_asked(LobbyDialogKind::DirectConnect);
            assert!(!submit_lan_name("wrong-dialog"));
            assert!(submit_direct_connect("loopback", "127.0.0.1:33350"));
            let (kind, answer) = top_answer().expect("the answer");
            assert_eq!(kind, LobbyDialogKind::DirectConnect);
            assert!(answer.accepted);
            assert_eq!((answer.text(0), answer.text(1), answer.text(2)), ("loopback", "127.0.0.1:33350", ""));
            assert_eq!(answer.result(), DIALOG_OK);
        }
        assert!(!submit_direct_connect("loopback", "127.0.0.1"));
    }

    #[test]
    fn an_answer_cancelled_ends_its_dialog_with_cancel() {
        let _g = push_dialog_asked(LobbyDialogKind::LanPort);
        assert!(answer_dialog(LobbyDialogKind::LanPort, DialogAnswer::cancel()));
        let answer = take_answer().expect("the answer");
        assert_eq!(answer.result(), DIALOG_CANCEL);
        assert_eq!(answer.units(0), Vec::<u32>::new());
    }

    #[test]
    fn submit_add_friend_and_password_require_matching_active_dialog() {
        assert!(!submit_add_friend("Alice"));
        assert!(!submit_password("secret"));
        assert_eq!(top_answer(), None);

        {
            let _g = push_dialog_with_input(
                LobbyDialogKind::AddFriend,
                0,
                0,
                DialogInputTarget { logic: 0, slot: 0, member: 0 },
            );
            assert!(!submit_password("wrong-dialog"));
            assert!(submit_add_friend("Alice"));
            assert_eq!(top_answer(), Some((LobbyDialogKind::AddFriend, DialogAnswer::ok(vec!["Alice".into()]))));
        }

        {
            let _g = push_dialog_with_input(
                LobbyDialogKind::Password,
                0,
                0,
                DialogInputTarget { logic: 0, slot: 5, member: 0 },
            );
            assert!(!submit_add_friend("wrong-dialog"));
            assert!(submit_password("hunter2"));
            assert_eq!(top_answer(), Some((LobbyDialogKind::Password, DialogAnswer::ok(vec!["hunter2".into()]))));
        }
    }
}
