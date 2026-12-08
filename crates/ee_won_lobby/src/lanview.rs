//! The LAN lobby as an outside UI sees it (the iced screens, docs/progress/iced-migration-plan.md phase 2 item 4):
//! typed reads of the lobby's LAN state and the actions a screen performs, over the objects the old GUI drives
//! (LanLogic, StagingLogic, the model's games and clients, the EE game's slots and options). Nothing here is a
//! handle: games are keyed by their address, clients by their id, slots by their index.
//!
//! UI thread only (the lobby's message loop). An action may run one of the lobby's modal loops (a confirmation, the
//! join's status wait) before it returns.

use crate::eegame::{EeGameRef, EeWonEeGameCall as G};
use crate::lanobj::LanChatLine;
use crate::modelobj::{self, EeWonModelCall as MC, EeWonModelField as MF};

/// A LAN game's key: its address's six wire bytes (the IP address and the game's port).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct GameKey(pub [u8; 6]);

/// A client's id in the current game (the host's numbering).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ClientId(pub u16);

/// One game LAN discovery found.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LanGame {
    pub key: GameKey,
    pub name: String,
    /// players in the game and the slots it has (`GameNumPlayers`, `GameOpenSlots`)
    pub players: u16,
    pub max_players: u16,
    pub has_password: bool,
    pub in_progress: bool,
    /// the game's join status is "can join" (`GameJoinStatus` 0)
    pub joinable: bool,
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
                name: text(modelobj::get(c, MF::ClientName)),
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
    text(modelobj::get(g, MF::GameName))
}

/// The games LAN discovery found, in the list's order.
pub fn games() -> Vec<LanGame> {
    let Some(lan) = crate::gameprv::lan_logic() else { return Vec::new() };
    let Some(owned) = lan.owned() else { return Vec::new() };
    modelobj::game_list_games(owned.lan_games())
        .into_iter()
        .filter(|&g| g != 0)
        .filter_map(|g| {
            let address = modelobj::game_address(g)?;
            Some(LanGame {
                key: GameKey(address.six()),
                name: text(modelobj::get(g, MF::GameName)),
                players: modelobj::get(g, MF::GameNumPlayers).clamp(0, u16::MAX as isize) as u16,
                max_players: modelobj::get(g, MF::GameOpenSlots).clamp(0, u16::MAX as isize) as u16,
                has_password: modelobj::get(g, MF::GameHasPassword) != 0,
                in_progress: modelobj::get(g, MF::GameInProgress) != 0,
                joinable: modelobj::call(g, MC::GameJoinStatus, 0, 0, 0) as i16 == 0,
            })
        })
        .collect()
}

/// The discovered game with the key `key` (its shell; 0: gone).
fn find_game(key: GameKey) -> isize {
    let Some(lan) = crate::gameprv::lan_logic() else { return 0 };
    let Some(owned) = lan.owned() else { return 0 };
    modelobj::game_list_games(owned.lan_games())
        .into_iter()
        .find(|&g| modelobj::game_address(g).is_some_and(|a| a.six() == key.0))
        .unwrap_or(0)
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
                name: text(modelobj::get(c, MF::ClientName)),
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
    let ee = my_ee_game()?;
    let mut out = GameOptions::default();
    for option in GameOption::ALL {
        out.0[option as usize] = ee.call(G::GetOption, option as isize, 0, 0, 0) as u32;
    }
    Some(out)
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
/// a wrong password ends the join after the lobby's message). False when the game is gone.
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
    if let Some(o) = owned {
        o.preset_password(None);
    }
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

/// Which kind of modal dialog `lobbyops.rs` is currently running on the UI thread.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum LobbyDialogKind {
    /// `Op::MessageBox | Op::MessageBoxRows` (OK-only message/error box).
    MessageBox,
    /// `Op::YesNo` (Yes/No confirmation dialog).
    YesNo,
    /// `Op::RunOpWithStatusMode | Op::RunOpWithStatusRows` (async operation status wait).
    StatusWait { cancelable: bool },
}

/// Description of the lobby's active modal dialog, readable by an external UI (`iced_ui::won_dialogs`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LobbyDialog {
    pub kind: LobbyDialogKind,
    pub title: String,
    pub details: String,
}

thread_local! {
    static DIALOG_STACK: std::cell::RefCell<Vec<LobbyDialog>> = const { std::cell::RefCell::new(Vec::new()) };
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
    DIALOG_STACK.with(|s| s.borrow_mut().push(dialog));
    DialogGuard { _private: () }
}

/// The lobby's active modal dialog (UI thread; `None` when no `lobbyops.rs` dialog is running).
pub fn active_dialog() -> Option<LobbyDialog> {
    DIALOG_STACK.with(|s| s.borrow().last().cloned())
}

/// Number of currently nested `lobbyops.rs` modal dialogs on the UI thread (`0` when none).
pub fn dialog_depth() -> usize {
    DIALOG_STACK.with(|s| s.borrow().len())
}

/// Ends the lobby's active modal dialog loop (`true` = OK/Yes, `false` = Cancel/No).
pub fn end_dialog(accepted: bool) {
    const DIALOG_OK: isize = 100_001;
    const DIALOG_CANCEL: isize = 100_002;
    let manager = ee_won_gui::gamewin::ee_won_wm_default() as isize;
    if let Some(wm) = ee_won_gui::gamewin::made::wm_obj(manager) {
        let result = if accepted { DIALOG_OK } else { DIALOG_CANCEL };
        wm.call(ee_won_gui::wmobj::EeWonWmCall::EndDialog, result, 0, 0, 0);
    }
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
}
