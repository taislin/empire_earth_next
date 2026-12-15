//! StagingLogic as a Rust object (R6 WON round 20): the lobby's game room, hosting, joining and leaving games, the
//! ready flags, pings, kicks and the start message. StagingLogic.cpp's statements in order; its scalar state
//! (the join status, the staging and ready flags, the last all-ready time) lives here, its SmartPtrs (the game,
//! our client, the join op, the create-game dialog) stay in the C++ shell (`WONLobbyStaging.h`), which the lobby's
//! other code reads. Every C++ call goes through the one host table (`lobbyhost`).
//!
//! Re-entry: the modal dialogs and the join's status wait run the lobby, whose messages come back into this object
//! (`HandleMessage` finishing the join): the state is `Cell`s behind a shared reference, read again after every
//! call out.

use std::ffi::c_void;
use std::ptr::null_mut;
use std::sync::atomic::{AtomicBool, AtomicI16, AtomicI64, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

use crate::flow;
use crate::lanobj::JoinProgress;
use crate::lobbyhost::{EeWonLobbyHostFn, EeWonLobbyOp as Op, EeWonLobbyResult, EeWonLobbySound, EeWonLobbyText};
use crate::lobbyhost::{HeldGame, Host, Msg};
use crate::staging::{self, RoomMsg};

/// `NetJoinGame`'s result when the join goes on after a dialog's answer (`lanobj::JoinProgress::Pending`).
const JOIN_PENDING: isize = 2;
/// The dialogs' OK / Yes (100001).
const DIALOG_OK: isize = 0x186a1;
/// The lobby events the room broadcasts: entered, left, changed.
const LOBBY_EVENT_ENTERED_STAGING: isize = 0x186bd;
const LOBBY_EVENT_LEFT_STAGING: isize = 0x186c0;
const LOBBY_EVENT_STAGING_CHANGED: isize = 0x186dd;

/// A read buffer's `ReadBufferException` (the original's `HandleMessage` caught it and did nothing more).
struct Threw;

fn threw(r: isize) -> Result<isize, Threw> {
    if r == EeWonLobbyResult::Threw as isize {
        Err(Threw)
    } else {
        Ok(r)
    }
}

/// The inward calls (StagingLogic's methods the lobby calls). `a`, `b` pointers, `c`, `d` integers; a message is
/// `a` its `ByteBuffer*`, `c` its bytes, `d` their length.
#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EeWonStagingCall {
    /// The host (1), leave (2), logout (3) and start/ready (4) buttons (`c`).
    Control = 1,
    /// `HandleMessage(*a, b)`: `c` the bytes from the buffer's position, `d` their length.
    HandleMessage = 3,
    SendToCaptain,
    BroadcastToGame,
    /// `SendToClient(b, message)`.
    SendToClient,
    IAmCaptain,
    IAmReady,
    JoinGame,
    HostGame,
    Logout,
    /// `KickClient(b, c)`.
    KickClient,
    HandleDisconnect,
    /// `HandleClientLeft(b)`.
    HandleClientLeft,
    /// `HandleKicked(b, c)`.
    HandleKicked,
    ResetReadyFlags,
    SetGameInProgress,
    LeaveGame,
    NotifyStagingChange,
    NotifyPingChange,
}

/// StagingLogic's state (the original's members 0x4c..0x54).
pub struct EeWonStaging {
    host: Host,
    join_status: AtomicI16,
    in_staging: AtomicBool,
    /// The room, including a LAN room with no toolkit controls, owns the selected page.
    pub(crate) browser: ee_won_core::handles::SyncCell<Option<crate::lanview::StagingBrowser>>,
    pub(crate) bottom_tab: ee_won_core::handles::SyncCell<crate::lanview::StagingBottomTab>,
    last_ready: AtomicBool,
    last_all_ready: AtomicBool,
    last_ready_time: AtomicI64,
    /// the list's game a join is pending for (the network logic asked a dialog: `net_join_finished` ends it), held
    pending_join: Mutex<Option<isize>>,
    /// the network logic's host of the game is pending over its waits (the routing logic's, in the game): ended by
    /// [`EeWonStaging::net_host_finished`]
    host_pending: AtomicBool,
}

/// A join's two games: the list's (`list`, its status shown on a refusal) and its copy, the room's (`room`).
#[derive(Clone, Copy)]
struct JoinGames {
    list: isize,
    room: isize,
}

impl JoinGames {
    fn list(self) -> *mut c_void {
        std::ptr::with_exposed_provenance_mut(self.list as usize)
    }

    fn room(self) -> *mut c_void {
        std::ptr::with_exposed_provenance_mut(self.room as usize)
    }
}

/// A host asked for, carried over its warning question: the game screen's type and an outside UI's preset name and
/// password (none: the create game dialog asks them).
struct HostRequest {
    game_type: crate::staging::LobbyGameType,
    preset: Option<(Vec<u32>, Vec<u32>)>,
}

/// In the game, a direct-connect game of the raw type `game_type` with the CD key check on authenticates its peers:
/// its certificate is made current before the network logic's host or join (which only checks it then).
fn needs_certificate(game_type: isize) -> bool {
    ee_won_net::cppnet::bound()
        && crate::lanlogic::needs_peer_auth(
            game_type as i32,
            crate::lobbyconf::current().is_some_and(|c| c.cd_key_check),
        )
}

/// The ping check's verdict: join, stop, ask the join's question first, or wait for the ping's reply.
enum PingVerdict {
    Join,
    Stop,
    Ask,
    Wait,
}

/// The list's game a join started from, held while the join's questions are asked (in the game; a driver's world's
/// games are made-up values), given back when dropped.
struct ListGameHold {
    game: isize,
    held: bool,
}

impl ListGameHold {
    fn new(game: isize) -> Self {
        let held = ee_won_net::cppnet::bound();
        if held {
            crate::modelobj::hold(game);
        }
        ListGameHold { game, held }
    }

    fn ptr(&self) -> *mut c_void {
        std::ptr::with_exposed_provenance_mut(self.game as usize)
    }
}

impl Drop for ListGameHold {
    fn drop(&mut self) {
        if self.held {
            crate::modelobj::release(self.game);
        }
    }
}

/// Leaves the half-joined or half-hosted game when dropped unless disarmed (the original's StagingLeaveOnError:
/// `LobbyLeaveGame(false)`, this object's `LeaveGame`).
struct LeaveOnError<'a> {
    staging: &'a EeWonStaging,
    leave: bool,
}

impl Drop for LeaveOnError<'_> {
    fn drop(&mut self) {
        if self.leave {
            self.staging.leave_game(false);
        }
    }
}

fn room(kind: u8, id: u16, flag: bool, ping: u16) -> Vec<u8> {
    staging::room_message(&RoomMsg { kind, id, flag, ping, rest: 0 })
}

impl EeWonStaging {
    pub fn new(logic: *mut c_void, call: EeWonLobbyHostFn) -> Self {
        EeWonStaging {
            host: Host { logic: logic as usize, call, model: false },
            join_status: AtomicI16::new(0),
            in_staging: AtomicBool::new(false),
            browser: ee_won_core::handles::SyncCell::new(None),
            bottom_tab: ee_won_core::handles::SyncCell::new(Default::default()),
            last_ready: AtomicBool::new(false),
            last_all_ready: AtomicBool::new(false),
            last_ready_time: AtomicI64::new(0),
            pending_join: Mutex::new(None),
            host_pending: AtomicBool::new(false),
        }
    }

    /// The C++ shell (the lobby's `RustLogic`) this object belongs to.
    pub(crate) fn shell(&self) -> *mut c_void {
        self.host.logic as *mut c_void
    }
    fn h(&self) -> &Host {
        &self.host
    }
    fn game(&self) -> *mut c_void {
        self.h().get(Op::StGame) as *mut c_void
    }
    fn my_client(&self) -> *mut c_void {
        self.h().get(Op::StMyClient) as *mut c_void
    }
    fn find_client(&self, id: u16) -> *mut c_void {
        let g = self.game();
        self.h().op(Op::GameFindClient, g, null_mut(), id as isize, 0) as *mut c_void
    }
    fn client_id(&self, client: *mut c_void) -> u16 {
        self.h().on(Op::ClientId, client) as u16
    }
    fn client_event(&self, op: Op, client: *mut c_void, kind: isize) {
        self.h().op(op, client, null_mut(), kind, 0);
    }
    fn teammate_of_me(&self, client: *mut c_void) -> bool {
        let me = self.my_client();
        self.h().op(Op::ClientIsTeammate, client, me, 0, 0) != 0
    }
    fn message_box(&self, text: EeWonLobbyText) {
        self.h().int(Op::MessageBox, text as isize);
    }
    fn yes_no(&self, text: EeWonLobbyText) -> isize {
        self.h().int(Op::YesNo, text as isize)
    }
    fn lobby_event(&self, kind: isize) {
        self.h().int(Op::BroadcastLobbyEvent, kind);
    }
    fn show_status(&self, game: *mut c_void, status: i16) {
        self.h().op(Op::GameShowStatus, game, null_mut(), status as isize, 0);
    }

    /// `IAmCaptain`: we host the current game.
    pub fn i_am_captain(&self) -> bool {
        let g = self.game();
        !g.is_null() && self.h().on_bool(Op::GameIsHost, g)
    }

    /// `IAmReady`: our own player is ready.
    pub fn i_am_ready(&self) -> bool {
        let c = self.my_client();
        !c.is_null() && self.h().on_bool(Op::ClientIsReady, c)
    }

    /// Host: answers a client's request to join and announces the new player to the game, then re-advertises it.
    fn handle_join_request(&self, buffer: *mut c_void, client: *mut c_void) -> Result<(), Threw> {
        let g = self.game();
        if threw(self.h().op(Op::GameJoinReplySend, g, buffer, 0, client as isize))? == 0 {
            return Ok(());
        }
        if !self.h().on_ptr(Op::ClientPlayer, client).is_null() {
            self.h().on(Op::ClientBroadcastJoined, client);
            self.h().get(Op::NetAdvertiseGame);
        }
        Ok(())
    }

    /// Takes the host's answer to our join request and finishes the waiting join.
    fn handle_join_reply(&self, buffer: *mut c_void) -> Result<(), Threw> {
        let g = self.game();
        let status = threw(self.h().op(Op::GameHandleJoinReply, g, buffer, 0, 0))?;
        self.join_status.store(status as i16, Ordering::Relaxed);
        self.h().get(Op::StJoinOpFinish);
        Ok(())
    }

    /// Adds a player announced by the host to its client, reports the change and plays the joined sound.
    fn handle_player_joined(&self, m: &RoomMsg, buffer: *mut c_void) -> Result<(), Threw> {
        let client = self.find_client(m.id);
        if client.is_null() {
            return Ok(());
        }
        let has_player = self.h().on_bool(Op::ClientHasPlayer, client);
        let captain = self.h().on_bool(Op::ClientHasPlayer, client) && self.i_am_captain();
        match flow::player_joined(has_player, captain) {
            0 => {
                if threw(self.h().op(Op::ClientReadPlayer, client, buffer, 0, 0))? == 0 {
                    return Ok(());
                }
            }
            2 => return Ok(()),
            _ => {}
        }
        self.client_event(Op::ClientChanged, client, 0);
        if self.teammate_of_me(client) {
            self.client_event(Op::ClientTeamChanged, client, 0);
        }
        let g = self.game();
        self.h().op(Op::GameHandlePlayerJoined, g, client, 0, 0);
        if self.h().get(Op::StagingSoundEffects) != 0 {
            self.h().int(Op::PlaySound, EeWonLobbySound::PlayerJoined as isize);
        }
        if self.last_all_ready.load(Ordering::Relaxed) {
            let ready = self.h().on_bool(Op::ClientIsReady, client);
            self.last_all_ready.store(flow::joined_keeps_all_ready(true, ready), Ordering::Relaxed);
        }
        self.notify_staging_change();
        Ok(())
    }

    /// Host: broadcasts a player's changed ready flag to the game.
    fn handle_ready_request(&self, m: &RoomMsg, client: *mut c_void) {
        let id = self.client_id(client);
        self.broadcast_to_game(Msg::built(&room(staging::READY_CHANGED, id, m.flag, 0)));
    }

    /// Sets a player's ready flag as announced by the host and updates the all-ready state.
    fn handle_ready_changed(&self, m: &RoomMsg) {
        let client = self.find_client(m.id);
        if client.is_null() || self.h().on_ptr(Op::ClientPlayer, client).is_null() {
            return;
        }
        self.h().op(Op::ClientPlayerSetReady, client, null_mut(), m.flag as isize, 0);
        self.update_ready_state();
        self.client_event(Op::ClientChanged, client, 2);
    }

    /// Host: broadcasts the ping a player reported to the game.
    fn handle_ping_report(&self, m: &RoomMsg, client: *mut c_void) {
        let id = self.client_id(client);
        self.broadcast_to_game(Msg::built(&room(staging::PING_CHANGED, id, false, m.ping)));
    }

    /// Sets a player's ping as announced by the host.
    fn handle_ping_changed(&self, m: &RoomMsg) {
        let client = self.find_client(m.id);
        if !client.is_null() && !self.h().on_ptr(Op::ClientPlayer, client).is_null() {
            self.h().op(Op::ClientPlayerSetPing, client, null_mut(), m.ping as isize, 0);
            self.client_event(Op::ClientChanged, client, 2);
        }
    }

    /// Leaves the game and tells the player when the host dissolved it.
    fn handle_game_dissolved(&self) {
        self.leave_game(false);
        self.message_box(EeWonLobbyText::GameDissolved);
    }

    /// Clears every player's ready flag in the game and updates the all-ready state.
    pub fn reset_ready_flags(&self) {
        let g = self.game();
        if g.is_null() {
            return;
        }
        self.h().on(Op::GameResetReadyFlags, g);
        self.update_ready_state();
    }

    /// Host: marks the game as in progress or not and re-advertises it.
    pub fn set_game_in_progress(&self, in_progress: bool) {
        let g = self.game();
        if g.is_null() {
            return;
        }
        let current = self.h().on_bool(Op::GameIsInProgress, g);
        if !flow::sets_in_progress(true, current, in_progress, self.i_am_captain()) {
            return;
        }
        self.h().op(Op::GameSetInProgressNet, g, null_mut(), in_progress as isize, 0);
    }

    /// Leaves the lobby to start the game when the host says so; the host also marks the game in progress.
    fn handle_start_game(&self) {
        let captain = self.i_am_captain();
        if captain {
            self.set_game_in_progress(true);
        }
        self.h().int(Op::Exit, staging::start_exit_code(captain) as isize);
    }

    /// Handles the host's announcement that a client was kicked or banned.
    fn handle_client_kicked(&self, m: &RoomMsg) {
        let client = self.find_client(m.id);
        if !client.is_null() {
            self.handle_kicked(client, m.flag);
        }
    }

    /// Dispatches a game room message by type, passing unknown types to the game; while joining only the reply
    /// counts.
    ///
    /// # Safety
    /// `data` holds `length` bytes.
    pub unsafe fn handle_message(&self, buffer: *mut c_void, client: *mut c_void, data: *const u8, length: usize) {
        if self.game().is_null() || client.is_null() {
            return;
        }
        let read = {
            let bytes: &[u8] = if data.is_null() || length == 0 {
                &[]
            } else {
                // SAFETY: the contract; the slice ends before any call out
                unsafe { std::slice::from_raw_parts(data, length) }
            };
            staging::read_room(bytes, self.join_status.load(Ordering::Relaxed) == 1)
        };
        let m = match read {
            Ok(Some(m)) => m,
            _ => return,
        };
        self.h().op(Op::BufSkip, null_mut(), buffer, m.rest as isize, 0);
        let roles = staging::Roles {
            sender_is_captain: self.h().on_bool(Op::ClientIsGameCaptain, client),
            i_am_captain: self.i_am_captain(),
            sender_has_player: self.h().on_bool(Op::ClientHasPlayer, client),
            sender_ready: self.h().on_bool(Op::ClientIsReady, client),
        };
        if !staging::room_accepts(&m, &roles) {
            return;
        }
        // a handler whose read threw (Err) stops there, as the original's catch did
        match m.kind {
            staging::JOIN_REQUEST => {
                let _ = self.handle_join_request(buffer, client);
            }
            staging::JOIN_REPLY => {
                let _ = self.handle_join_reply(buffer);
            }
            staging::PLAYER_JOINED => {
                let _ = self.handle_player_joined(&m, buffer);
            }
            staging::READY_REQUEST => self.handle_ready_request(&m, client),
            staging::READY_CHANGED => self.handle_ready_changed(&m),
            staging::GAME_DISSOLVED => self.handle_game_dissolved(),
            staging::START_GAME => self.handle_start_game(),
            staging::PING_REPORT => self.handle_ping_report(&m, client),
            staging::PING_CHANGED => self.handle_ping_changed(&m),
            staging::CLIENT_KICKED => self.handle_client_kicked(&m),
            kind => {
                let g = self.game();
                let _ = threw(self.h().op(Op::GameHandleGameMessage, g, buffer, kind as isize, client as isize));
            }
        }
    }

    /// Handles a game room message held in a byte buffer.
    fn handle_message_buffer(&self, m: Msg, client: *mut c_void) {
        if !m.is_none() {
            self.h().msg(Op::HandleBytes, m, client);
        }
    }

    /// Sends a message to the host; the host handles its own message directly.
    pub fn send_to_captain(&self, m: Msg) {
        let have = !self.game().is_null();
        match flow::send_to_captain(have, self.i_am_captain()) {
            flow::EeWonStageRoute::Local => self.handle_message_buffer(m, self.my_client()),
            flow::EeWonStageRoute::Net => {
                self.h().msg(Op::NetSendToCaptain, m, null_mut());
            }
            _ => {}
        }
    }

    /// Host: handles a message itself and sends it to every client in the game.
    pub fn broadcast_to_game(&self, m: Msg) {
        let have = !self.game().is_null();
        if flow::broadcast(have, self.i_am_captain()) == flow::EeWonStageRoute::LocalAndNet {
            self.handle_message_buffer(m, self.my_client());
            self.h().msg(Op::NetBroadcastToGame, m, null_mut());
        }
    }

    /// Host: sends a message to one client in the game.
    pub fn send_to_client(&self, client: *mut c_void, m: Msg) {
        let have = !self.game().is_null();
        if flow::send_to_client(have, self.i_am_captain()) == flow::EeWonStageRoute::Net {
            self.h().msg(Op::NetSendToClient, m, client);
        }
    }

    /// Runs the host, leave, logout and start/ready buttons.
    pub fn control(&self, which: isize) {
        match which {
            1 => self.host_game(),
            2 => self.leave_game_then(true, |_| {}),
            3 => self.leave_game_then(true, |s| {
                s.h().get(Op::StLogoutTail);
            }),
            4 => self.toggle_ready(),
            _ => {}
        }
    }

    /// Leaves the game (confirming if asked: a nested question), logs out, saves the settings and returns to the
    /// login screen (the logout button's asks its question: `control`).
    pub fn logout(&self, confirm: bool) -> bool {
        if !self.leave_game(confirm) {
            return false;
        }
        self.h().get(Op::StLogoutTail);
        true
    }

    /// Asks the host to set our ready flag.
    fn send_ready(&self, ready: bool) {
        self.send_to_captain(Msg::built(&room(staging::READY_REQUEST, 0, ready, 0)));
    }

    /// Host: tells every client in the game that it is dissolved.
    fn send_game_dissolved(&self) {
        if !self.i_am_captain() {
            return;
        }
        self.broadcast_to_game(Msg::built(&room(staging::GAME_DISSOLVED, 0, false, 0)));
    }

    /// Tells every client in the game to start it.
    fn send_start_game(&self) {
        self.broadcast_to_game(Msg::built(&room(staging::START_GAME, 0, false, 0)));
    }

    /// Host: starts the game when it can; others toggle their ready flag if the game allows it.
    fn toggle_ready(&self) {
        let have = !self.my_client().is_null() && !self.game().is_null();
        let captain = have && self.i_am_captain();
        let ready = have && {
            let c = self.my_client();
            self.h().on_bool(Op::ClientIsReady, c)
        };
        let t = flow::toggle_ready(have, have, captain, ready);
        if t.action == 1 {
            let g = self.game();
            if self.h().on_bool(Op::GameCanStartAndTry, g) {
                self.send_start_game();
            }
        } else if t.action == 2 {
            if t.ask_can_ready {
                let g = self.game();
                if !self.h().on_bool(Op::GameCanReady, g) {
                    return;
                }
            }
            self.last_ready.store(t.want_ready, Ordering::Relaxed);
            self.send_ready(t.want_ready);
        }
    }

    /// Hosts a new game from the create-game dialog after firewall warnings, entering its game room.
    pub fn host_game(&self) {
        self.leave_game_then(true, |s| s.host(None));
    }

    /// Hosts a new game named `name` (a `password`, or empty: open to all) without the create-game dialog: an
    /// outside UI's own create form (`lanview::host`).
    pub(crate) fn host_game_named(&self, name: &[u32], password: &[u32]) {
        let preset = Some((name.to_vec(), password.to_vec()));
        self.leave_game_then(true, move |s| s.host(preset));
    }

    /// The create-game dialog's game, made from an outside UI's answers: its name and password, this machine's
    /// address, then made the staging game (as `StTakeDialogGame`).
    fn preset_game(&self, game_type: isize, name: &[u32], password: &[u32]) -> HeldGame {
        use crate::modelobj::ModelText as T;
        let g = crate::modelobj::made_new_game(game_type);
        crate::hostops::rc(true, g as isize);
        for (field, text) in [(T::GameName, name), (T::GamePassword, password)] {
            if !text.is_empty() {
                crate::modelobj::set_text(g as isize, field, ee_won_core::text::WonText::from_units(text));
            }
        }
        self.h().op(Op::GameSetMyAddress, g, null_mut(), game_type, 0);
        self.h().on(Op::StSetGame, g);
        HeldGame::new(*self.h(), g)
    }

    /// Host after the current game was left (`host_game`, `host_game_named`).
    fn host(&self, preset: Option<(Vec<u32>, Vec<u32>)>) {
        let kind = self.h().get(Op::GameScreenType);
        let confirm = kind != 0 && kind != 1 && self.h().get(Op::ShowConfirmations) != 0;
        let done = confirm && self.h().get(Op::FirewallTestDone) != 0;
        let behind = done && self.h().get(Op::BehindFirewall) != 0;
        let warning = flow::host_warning(kind as i32, confirm, done, behind);
        // (no game screen: no host; the screens are a LAN, an Internet or a direct-connect one)
        let Some(game_type) = crate::staging::LobbyGameType::from_raw(kind).filter(|_| warning >= 0) else {
            return;
        };
        if warning != 0 {
            // the firewall warning asked; its Yes hosts
            let text = if warning == 1 { EeWonLobbyText::ConnectWarning1 } else { EeWonLobbyText::ConnectWarning2 };
            let request = HostRequest { game_type, preset };
            return self.yes_then(text, move |s| s.host_warned(request));
        }
        self.host_warned(HostRequest { game_type, preset });
    }

    /// Host after its warnings: the preset game hosted, or the create game dialog asked.
    fn host_warned(&self, request: HostRequest) {
        // a direct-connect game with the CD key check: the certificate made current first (its wait asked)
        if needs_certificate(request.game_type.raw()) {
            return crate::lobbyops::begin_refresh_certificate(*self.h(), move |current| {
                if let (true, Some(staging)) = (current, crate::lobbyprv::staging()) {
                    staging.host_certified(request);
                }
            });
        }
        self.host_certified(request);
    }

    /// Host with a current certificate: the preset game hosted, or the create game dialog asked.
    fn host_certified(&self, request: HostRequest) {
        let game_type = request.game_type.raw();
        match request.preset {
            Some((name, password)) => self.host_with(self.preset_game(game_type, &name, &password)),
            // the create game dialog asked; its OK hosts the game it describes
            None => {
                crate::lanview::create::ask(request.game_type == crate::staging::LobbyGameType::Internet, move |form| {
                    if let Some(staging) = crate::lobbyprv::staging() {
                        staging.host_with(staging.answered_game(game_type, &form));
                    }
                })
            }
        }
    }

    /// The model prompt supplies one access mode and a checked skill selection.
    fn answered_game(&self, game_type: isize, form: &crate::lanview::CreateGame) -> HeldGame {
        use crate::lanview::GameAccess;
        use crate::modelobj::{EeWonModelField as F, ModelText as T};
        use ee_won_core::text::WonText;
        let g = crate::modelobj::made_new_game(game_type);
        crate::hostops::rc(true, g as isize);
        crate::modelobj::set_text(g as isize, T::GameName, WonText::from(form.name.as_str()));
        if form.access == GameAccess::Password {
            crate::modelobj::set_text(g as isize, T::GamePassword, WonText::from(form.password.as_str()));
        }
        crate::modelobj::set(g as isize, F::GameAskToJoin, isize::from(form.access == GameAccess::AskToJoin));
        crate::modelobj::set(g as isize, F::GameInviteOnly, isize::from(form.access == GameAccess::InviteOnly));
        crate::modelobj::set(g as isize, F::GameSkill, isize::from(form.skill));
        self.h().op(Op::GameSetMyAddress, g, null_mut(), game_type, 0);
        self.h().on(Op::StSetGame, g);
        HeldGame::new(*self.h(), g)
    }

    /// Host's end with its game: the network game made, this player its host, the game advertised and the game
    /// room entered.
    fn host_with(&self, game: HeldGame) {
        let g = game.game;
        self.join_status.store(0, Ordering::Relaxed);
        let mut cleanup = LeaveOnError { staging: self, leave: true };
        if !self.h().on_bool(Op::GamePreNetCreate, g) {
            return;
        }
        match self.h().on(Op::NetHostGame, g) {
            0 => return,
            // in the game the routing logic's host waits (asked): the room's game stays (the staging slot holds it)
            // until `net_host_finished`
            JOIN_PENDING => {
                cleanup.leave = false;
                self.host_pending.store(true, Ordering::Relaxed);
                return;
            }
            _ => {}
        }
        cleanup.leave = !self.hosted_net(g);
    }

    /// A pending host's network part over (`hosted` its result): the rest of the host as `host_with` runs it, the
    /// game left when it failed. Nothing without a pending host.
    pub(crate) fn net_host_finished(&self, hosted: bool) {
        if !self.host_pending.swap(false, Ordering::Relaxed) {
            return;
        }
        let g = self.game();
        if g.is_null() {
            return;
        }
        if !(hosted && self.hosted_net(g)) {
            self.leave_game(false);
        }
    }

    /// The host after the network logic's (`NetHostGame`): this player the game's host and in its room; false
    /// when a step failed (the caller leaves the game).
    fn hosted_net(&self, g: *mut c_void) -> bool {
        let me = self.h().get(Op::StSetMyClientFromNet) as *mut c_void;
        if me.is_null() {
            return false;
        }
        self.h().op(Op::GameBecomeHost, g, me, 0, 0);
        if !self.h().on_bool(Op::GamePostNetCreate, g) {
            return false;
        }
        let me = self.my_client();
        self.h().op(Op::GameAddHostClient, g, me, 0, 0);
        self.in_staging.store(true, Ordering::Relaxed);
        self.last_ready_time.store(0, Ordering::Relaxed);
        self.last_all_ready.store(self.h().on_bool(Op::GameAreAllReady, g), Ordering::Relaxed);
        self.last_ready.store(self.i_am_ready(), Ordering::Relaxed);
        self.h().get(Op::NetAdvertiseGame);
        self.lobby_event(LOBBY_EVENT_ENTERED_STAGING);
        true
    }

    /// For an Internet game not yet pinged, waits for a ping reply or asks to join anyway; `then` runs when the join
    /// goes on (after the question's Yes, which is asked).
    fn verify_ping_then(&self, game: *mut c_void, then: impl FnOnce(&EeWonStaging) + Send + 'static) {
        match self.verify_ping_before_join(game) {
            PingVerdict::Join => then(self),
            PingVerdict::Ask => self.yes_then(EeWonLobbyText::ConnectWarning3, then),
            PingVerdict::Wait => self.wait_ping(game.expose_provenance() as isize, then),
            PingVerdict::Stop => {}
        }
    }

    /// The ping wait without its nested loop (the game's): while the game pings, a half-second status wait asked
    /// (`RunWaitOp`'s; its cancel stops the join), then the reply checked; `then` runs when it replied.
    fn wait_ping(&self, game: isize, then: impl FnOnce(&EeWonStaging) + Send + 'static) {
        let g = std::ptr::with_exposed_provenance_mut(game as usize);
        if self.h().on_bool(Op::GameIsPinging, g) {
            return crate::lobbyops::begin_run_wait_op(*self.h(), EeWonLobbyText::VerifyingPing, 2, move |killed| {
                if killed {
                    return;
                }
                if let Some(staging) = crate::lobbyprv::staging() {
                    staging.wait_ping(game, then);
                }
            });
        }
        if !self.h().on_bool(Op::GamePingReplied, g) {
            self.message_box(EeWonLobbyText::NoPingReply);
            return;
        }
        then(self);
    }

    /// For an Internet game not yet pinged, waits for a ping reply (a nested status wait), or the join's question
    /// is to be asked.
    fn verify_ping_before_join(&self, game: *mut c_void) -> PingVerdict {
        if self.h().on(Op::GameType, game) != 2 || self.h().on_bool(Op::GamePingReplied, game) {
            return PingVerdict::Join;
        }
        let allow = self.h().get(Op::AllowJoinWithoutPing);
        let wait = allow >= 0 && allow == 0;
        let kind = self.h().on(Op::GameType, game) as i32;
        let replied = self.h().on_bool(Op::GamePingReplied, game);
        let show = !wait && self.h().get(Op::ShowConfirmations) != 0;
        match flow::verify_ping(kind, replied, allow >= 0, allow == 1, show) {
            1 => {
                self.h().on(Op::GamePingAndNotify, game);
                // the game's waits are asked (`wait_ping`); a driver's world answers RunWaitOp at once
                if ee_won_net::cppnet::bound() {
                    return PingVerdict::Wait;
                }
                while self.h().on_bool(Op::GameIsPinging, game) {
                    let text = EeWonLobbyText::VerifyingPing as isize;
                    if self.h().op(Op::RunWaitOp, null_mut(), null_mut(), text, 2) != 0 {
                        return PingVerdict::Stop;
                    }
                }
                if !self.h().on_bool(Op::GamePingReplied, game) {
                    self.message_box(EeWonLobbyText::NoPingReply);
                    return PingVerdict::Stop;
                }
            }
            2 => return PingVerdict::Ask,
            _ => {}
        }
        PingVerdict::Join
    }

    /// Joins a game from the list: checks ping and status, connects, waits for the host's reply and enters the room.
    pub fn join_game(&self, in_game: *mut c_void) {
        if in_game.is_null() {
            return;
        }
        let current = self.game();
        if !current.is_null() && self.h().op(Op::GameIsSameGame, in_game, current, 0, 0) != 0 {
            self.message_box(EeWonLobbyText::AlreadyJoined);
            return;
        }
        // the list's game held over the join's questions (the ping warning, the leave), in the game
        let list = ListGameHold::new(in_game.expose_provenance() as isize);
        self.verify_ping_then(in_game, move |s| s.join_verified(list));
    }

    /// The join after its ping check: refused by the list's game's join status (shown), else the current game left
    /// first (its question asked), then the join.
    fn join_verified(&self, list: ListGameHold) {
        let in_game = list.ptr();
        let status = self.h().on(Op::GameJoinStatus, in_game) as i16;
        if status != 0 {
            if flow::join_status_shown(status) {
                self.show_status(in_game, status);
            }
            return;
        }
        // the whole hold moves into the continuation (a field alone would be captured and the hold dropped here)
        self.leave_game_then(true, move |s| s.join_certified(list));
    }

    /// The join after the leave: for a direct-connect game with the CD key check the certificate made current first
    /// (its wait asked), then the join.
    fn join_certified(&self, list: ListGameHold) {
        // (the game's type read in the game only: a driver's world records no op here)
        if ee_won_net::cppnet::bound() && needs_certificate(self.h().on(Op::GameType, list.ptr())) {
            return crate::lobbyops::begin_refresh_certificate(*self.h(), move |current| {
                if let (true, Some(staging)) = (current, crate::lobbyprv::staging()) {
                    staging.join_left(list.game);
                }
                drop(list);
            });
        }
        self.join_left(list.game);
    }

    /// The join after the current game was left: a copy of the list's game `in_game` made the room's, then the
    /// network's join.
    fn join_left(&self, list_game: isize) {
        let in_game = std::ptr::with_exposed_provenance_mut(list_game as usize);
        let mut cleanup = LeaveOnError { staging: self, leave: true };
        let game = HeldGame::new(*self.h(), self.h().on_ptr(Op::GameNewCopy, in_game));
        let g = game.game;
        self.h().on(Op::StSetGame, g);
        self.join_status.store(1, Ordering::Relaxed);
        if !self.h().on_bool(Op::GamePreNetJoin, g) {
            return;
        }
        // in the game the join's waits are asked: the join is pending over them (the list's game held for its
        // status), ended by `net_join_finished` or `join_op_ended`; a wait that ended at once has ended it
        let asked = ee_won_net::cppnet::bound();
        if asked {
            self.set_pending_join(list_game);
        }
        let progress = match self.h().on(Op::NetJoinGame, g) {
            0 => JoinProgress::Failed,
            JOIN_PENDING => JoinProgress::Pending,
            _ => self.joined_net(JoinGames { list: list_game, room: g.expose_provenance() as isize }),
        };
        if progress == JoinProgress::Pending {
            // the room's game stays (the staging slot holds it) until the join's end
            cleanup.leave = false;
            return;
        }
        if asked {
            if let Some(held) = self.pending_join.lock().unwrap_or_else(|e| e.into_inner()).take() {
                crate::modelobj::release(held);
            }
        }
        cleanup.leave = progress == JoinProgress::Failed;
        drop(game);
    }

    /// The join after the network logic's (`NetJoinGame`): this player's client, the game's join request and the
    /// wait for its reply (asked in the game: [`EeWonStaging::join_op_ended`] goes on), then the room entered.
    fn joined_net(&self, games: JoinGames) -> JoinProgress {
        let g = games.room();
        if self.h().get(Op::StSetMyClientFromNet) == 0 || !self.h().on_bool(Op::GamePostNetJoin, g) {
            return JoinProgress::Failed;
        }
        self.h().get(Op::StJoinOpNew);
        self.h().get(Op::StSendJoinRequest);
        if ee_won_net::cppnet::bound() {
            let h = *self.h();
            crate::lobbyops::begin_st_join_op_run(h, || {
                if let Some(staging) = crate::lobbyprv::staging() {
                    staging.join_op_ended();
                }
            });
            return JoinProgress::Pending;
        }
        self.h().get(Op::StJoinOpRun);
        self.join_replied(games)
    }

    /// The join after the wait for the host's reply: its status shown when it refused (no join), else the room
    /// entered.
    fn join_replied(&self, games: JoinGames) -> JoinProgress {
        let status = self.join_status.load(Ordering::Relaxed);
        if status != 0 {
            if flow::join_status_shown(status) {
                self.show_status(games.list(), status);
            }
            return JoinProgress::Failed;
        }
        self.in_staging.store(true, Ordering::Relaxed);
        self.last_ready_time.store(0, Ordering::Relaxed);
        self.last_all_ready.store(self.h().on_bool(Op::GameAreAllReady, games.room()), Ordering::Relaxed);
        self.last_ready.store(self.i_am_ready(), Ordering::Relaxed);
        self.lobby_event(LOBBY_EVENT_ENTERED_STAGING);
        JoinProgress::Joined
    }

    /// A join waits for a dialog or the host's reply (`net_join_finished`, `join_op_ended` go on).
    pub(crate) fn join_pending(&self) -> bool {
        self.pending_join.lock().unwrap_or_else(|e| e.into_inner()).is_some()
    }

    /// The list's game `in_game` the pending join's (held; another one given back).
    fn set_pending_join(&self, in_game: isize) {
        let mut pending = self.pending_join.lock().unwrap_or_else(|e| e.into_inner());
        if *pending == Some(in_game) {
            return;
        }
        crate::modelobj::hold(in_game);
        if let Some(old) = pending.replace(in_game) {
            crate::modelobj::release(old);
        }
    }

    /// A pending join's step done with `progress`: still pending, or over (the game left when it failed).
    fn pending_join_step(&self, progress: JoinProgress) {
        if progress == JoinProgress::Pending {
            return;
        }
        let Some(in_game) = self.pending_join.lock().unwrap_or_else(|e| e.into_inner()).take() else { return };
        if progress == JoinProgress::Failed {
            self.leave_game(false);
        }
        crate::modelobj::release(in_game);
    }

    /// The pending join's game while the room still has a game: the list's and the room's.
    fn pending_games(&self) -> Option<JoinGames> {
        let in_game = (*self.pending_join.lock().unwrap_or_else(|e| e.into_inner()))?;
        let g = self.game();
        if g.is_null() {
            self.pending_join_step(JoinProgress::Failed);
            return None;
        }
        Some(JoinGames { list: in_game, room: g.expose_provenance() as isize })
    }

    /// A pending join's network part over (the network logic's join went on after its waits: `joined` its
    /// result): the rest of the join as `join_game` runs it. Nothing without a pending join.
    pub(crate) fn net_join_finished(&self, joined: bool) {
        let Some(games) = self.pending_games() else { return };
        let progress = if joined { self.joined_net(games) } else { JoinProgress::Failed };
        self.pending_join_step(progress);
    }

    /// The pending join's wait for the host's reply over: the join's end.
    pub(crate) fn join_op_ended(&self) {
        let Some(games) = self.pending_games() else { return };
        let progress = self.join_replied(games);
        self.pending_join_step(progress);
    }

    /// This player entered the game's staging room (hosted it, or the join completed); false while a join still
    /// runs (its password, its connect) and after leaving.
    pub fn in_staging(&self) -> bool {
        self.in_staging.load(Ordering::Relaxed)
    }

    /// Leaves or dissolves the current game, confirming if asked; false only when the player cancels.
    pub fn leave_game(&self, confirm: bool) -> bool {
        if self.game().is_null() {
            return true;
        }
        if let Some(text) = self.leave_question(confirm) {
            if self.yes_no(text) != DIALOG_OK {
                return false;
            }
        }
        self.leave_now()
    }

    /// The leave's question, when one is asked (`confirm` and the lobby's confirmations on): dissolve the game
    /// (the host) or leave it.
    fn leave_question(&self, confirm: bool) -> Option<EeWonLobbyText> {
        let show = confirm && self.h().get(Op::ShowConfirmations) != 0;
        match flow::leave_confirm(confirm, show, self.i_am_captain()) {
            0 => None,
            1 => Some(EeWonLobbyText::DissolveGame),
            _ => Some(EeWonLobbyText::LeaveGame),
        }
    }

    /// `leave_game` with its question asked (P3-6 step 2): `then` runs once the game is left (at once without a
    /// game or a question); a No ends it there. A driver's world asks its host (`YesNo`) at once.
    fn leave_game_then(&self, confirm: bool, then: impl FnOnce(&EeWonStaging) + Send + 'static) {
        if self.game().is_null() {
            return then(self);
        }
        let Some(text) = self.leave_question(confirm) else {
            self.leave_now();
            return then(self);
        };
        self.yes_then(text, move |s| {
            s.leave_now();
            then(s);
        });
    }

    /// `leave_game(confirm)` for a caller that goes on after it (the routing logic's connect and Quick Play, in the
    /// game): its question asked, `then` gets whether the game was left (false on a No).
    pub(crate) fn leave_game_asked(&self, confirm: bool, then: impl FnOnce(bool) + Send + 'static) {
        if self.game().is_null() {
            return then(true);
        }
        let Some(text) = self.leave_question(confirm) else { return then(self.leave_now()) };
        crate::lobbyops::begin_yes_no(
            crate::lobbyhost::lobby_text(text as isize),
            Box::new(move |yes| {
                if !yes {
                    return then(false);
                }
                then(crate::lobbyprv::staging().is_none_or(|s| s.leave_now()));
            }),
        );
    }

    /// The lobby's Yes/No question `text` asked (P3-6 step 2): `then` runs on its Yes, in the game once the question
    /// has ended (the staging logic found again: none, no `then`); a driver's world answers `YesNo` at once.
    fn yes_then(&self, text: EeWonLobbyText, then: impl FnOnce(&EeWonStaging) + Send + 'static) {
        if !ee_won_net::cppnet::bound() {
            if self.yes_no(text) == DIALOG_OK {
                then(self);
            }
            return;
        }
        crate::lobbyops::begin_yes_no(
            crate::lobbyhost::lobby_text(text as isize),
            Box::new(move |yes| {
                if !yes {
                    return;
                }
                if let Some(staging) = crate::lobbyprv::staging() {
                    then(&staging);
                }
            }),
        );
    }

    /// The leave after its question: the host's game dissolved, the game left and the room's event; true.
    fn leave_now(&self) -> bool {
        if self.game().is_null() {
            return true;
        }
        if self.i_am_captain() {
            self.send_game_dissolved();
            let g = self.game();
            self.h().on(Op::NetRemoveGameAdvertisement, g);
        }
        if self.game().is_null() {
            return true;
        }
        self.h().get(Op::StJoinOpKill);
        let g = self.game();
        let game = HeldGame::new(*self.h(), self.h().on_ptr(Op::GameHold, g));
        self.h().on(Op::StSetGame, null_mut());
        // a join still waiting for the network logic's dialog is over
        if let Some(pending) = self.pending_join.lock().unwrap_or_else(|e| e.into_inner()).take() {
            crate::modelobj::release(pending);
        }
        self.h().on(Op::GameLeaveNet, game.game);
        self.last_ready_time.store(0, Ordering::Relaxed);
        if self.in_staging.load(Ordering::Relaxed) {
            self.lobby_event(LOBBY_EVENT_LEFT_STAGING);
            self.in_staging.store(false, Ordering::Relaxed);
            self.browser.set(None);
            self.bottom_tab.set(Default::default());
        }
        drop(game);
        true
    }

    /// Leaves the game after losing the connection, optionally telling the player.
    pub fn handle_disconnect(&self, show_error: bool) {
        if !self.game().is_null() {
            self.leave_game(false);
            if show_error {
                self.message_box(EeWonLobbyText::Disconnected);
            }
        }
    }

    /// Reports a kick or ban from the game; when it is us, leaves the game and tells the player.
    pub fn handle_kicked(&self, client: *mut c_void, ban: bool) {
        let g = self.game();
        if client.is_null() || g.is_null() {
            return;
        }
        let is_me = client == self.my_client();
        let kind = self.h().on(Op::GameType, g) as i32;
        let k = flow::kicked(ban, kind, is_me);
        let kind_and_me = ((k.kind as isize) << 1) | is_me as isize;
        self.h().op(Op::StClientModerated, client, null_mut(), k.flags as isize, kind_and_me);
        if k.message == 0 {
            return;
        }
        self.leave_game(false);
        self.message_box(if k.message == 1 { EeWonLobbyText::Banned } else { EeWonLobbyText::Kicked });
    }

    /// Removes a departed player from the game, reports it and re-advertises the game when hosting.
    pub fn handle_client_left(&self, client: *mut c_void) {
        let has_player = self.h().on_bool(Op::ClientHasPlayer, client);
        if !flow::client_left(has_player, !self.game().is_null()) {
            return;
        }
        self.client_event(Op::ClientChanged, client, 1);
        if self.teammate_of_me(client) {
            self.client_event(Op::ClientTeamChanged, client, 1);
        }
        let g = self.game();
        self.h().op(Op::GameRemoveClient, g, client, 0, 0);
        if self.i_am_captain() {
            self.h().get(Op::NetAdvertiseGame);
        }
        self.notify_staging_change();
    }

    /// Reports our new ping to the current game's host.
    pub fn notify_ping_change(&self, game: *mut c_void) {
        let have = !self.game().is_null();
        let captain = have && self.i_am_captain();
        let same = have && !captain && {
            let current = self.game();
            self.h().op(Op::GameIsSameGame, game, current, 0, 0) != 0
        };
        if !flow::reports_ping(have, captain, same) {
            return;
        }
        let ping = self.h().on(Op::GamePing, game) as u16;
        self.send_to_captain(Msg::built(&room(staging::PING_REPORT, 0, false, ping)));
    }

    /// Host: kicks or bans a client from the game and tells everyone.
    pub fn kick_client(&self, client: *mut c_void, ban: bool) {
        let have = !self.game().is_null();
        if !flow::kicks(!client.is_null(), have, self.i_am_captain()) {
            return;
        }
        let id = self.client_id(client);
        self.broadcast_to_game(Msg::built(&room(staging::CLIENT_KICKED, id, ban, 0)));
        self.h().op(Op::NetKickClient, null_mut(), client, ban as isize, 0);
    }

    /// Tells the lobby screens that the game room changed.
    pub fn notify_staging_change(&self) {
        self.lobby_event(LOBBY_EVENT_STAGING_CHANGED);
    }

    /// Plays the all-ready sound (at most every 15 s) or the not-ready sound when the game's ready state changes.
    fn update_ready_state(&self) {
        self.notify_staging_change();
        let g = self.game();
        if g.is_null() {
            return;
        }
        let all_ready = self.h().on_bool(Op::GameAreAllReady, g);
        let is_host = self.h().on_bool(Op::GameIsHost, g);
        let i_am_ready = self.i_am_ready();
        let now = self.h().get(Op::Now) as i64;
        let o = staging::ready_state(&staging::ReadyInput {
            all_ready,
            last_all_ready: self.last_all_ready.load(Ordering::Relaxed),
            now,
            last_ready_time: self.last_ready_time.load(Ordering::Relaxed),
            is_host,
            last_ready: self.last_ready.load(Ordering::Relaxed),
            i_am_ready,
        });
        self.last_all_ready.store(o.last_all_ready, Ordering::Relaxed);
        self.last_ready.store(o.last_ready, Ordering::Relaxed);
        self.last_ready_time.store(o.last_ready_time, Ordering::Relaxed);
        if o.sound != staging::EeWonReadySound::Silent && self.h().get(Op::StagingSoundEffects) != 0 {
            let sound = if o.sound == staging::EeWonReadySound::AllReady {
                EeWonLobbySound::AllReady
            } else {
                EeWonLobbySound::AllNotReady
            };
            self.h().int(Op::PlaySound, sound as isize);
        }
    }

    /// One inward call.
    #[allow(clippy::not_unsafe_ptr_arg_deref)]
    pub fn call(&self, call: EeWonStagingCall, a: *mut c_void, b: *mut c_void, c: isize, d: isize) -> isize {
        let m = Msg { buffer: a, data: c as *const u8, length: d.max(0) as usize };
        match call {
            EeWonStagingCall::Control => self.control(c),
            // SAFETY: HandleMessage's caller passes valid bytes for the call
            EeWonStagingCall::HandleMessage => unsafe { self.handle_message(a, b, m.data, m.length) },
            EeWonStagingCall::SendToCaptain => self.send_to_captain(m),
            EeWonStagingCall::BroadcastToGame => self.broadcast_to_game(m),
            EeWonStagingCall::SendToClient => self.send_to_client(b, m),
            EeWonStagingCall::IAmCaptain => return self.i_am_captain() as isize,
            EeWonStagingCall::IAmReady => return self.i_am_ready() as isize,
            EeWonStagingCall::JoinGame => self.join_game(a),
            EeWonStagingCall::HostGame => self.host_game(),
            EeWonStagingCall::Logout => return self.logout(c != 0) as isize,
            EeWonStagingCall::KickClient => self.kick_client(b, c != 0),
            EeWonStagingCall::HandleDisconnect => self.handle_disconnect(c != 0),
            EeWonStagingCall::HandleClientLeft => self.handle_client_left(b),
            EeWonStagingCall::HandleKicked => self.handle_kicked(b, c != 0),
            EeWonStagingCall::ResetReadyFlags => self.reset_ready_flags(),
            EeWonStagingCall::SetGameInProgress => self.set_game_in_progress(c != 0),
            EeWonStagingCall::LeaveGame => return self.leave_game(c != 0) as isize,
            EeWonStagingCall::NotifyStagingChange => self.notify_staging_change(),
            EeWonStagingCall::NotifyPingChange => self.notify_ping_change(a),
        }
        0
    }
}

static STAGINGS: OnceLock<Mutex<Vec<Option<Arc<EeWonStaging>>>>> = OnceLock::new();

fn stagings() -> std::sync::MutexGuard<'static, Vec<Option<Arc<EeWonStaging>>>> {
    STAGINGS.get_or_init(|| Mutex::new(Vec::new())).lock().unwrap()
}

fn staging_insert(s: EeWonStaging) -> *mut EeWonStaging {
    let x = Arc::new(s);
    let mut g = stagings();
    let idx = if let Some(pos) = g.iter().position(|slot| slot.is_none()) {
        g[pos] = Some(x);
        pos + 1
    } else {
        g.push(Some(x));
        g.len()
    };
    idx as *mut EeWonStaging
}

/// The staging object with the id `id` (the logic's `mRust`, an index from 1).
pub(crate) fn staging_at(id: usize) -> Option<Arc<EeWonStaging>> {
    let g = stagings();
    id.checked_sub(1).and_then(|i| g.get(i).and_then(|s| s.clone()))
}

pub(crate) fn shell_of(staging: *const EeWonStaging) -> *mut c_void {
    staging_at(staging as usize).map_or(null_mut(), |s| s.shell())
}

/// As `ee_won_staging_new`, with the model's ops answered by its Rust objects (the game's).
pub(crate) fn ee_won_staging_new_model(logic: *mut c_void, host: EeWonLobbyHostFn) -> *mut EeWonStaging {
    let mut l = EeWonStaging::new(logic, host);
    l.host.model = true;
    staging_insert(l)
}

#[cfg(test)]
pub(crate) fn ee_won_staging_new(logic: *mut c_void, host: EeWonLobbyHostFn) -> *mut EeWonStaging {
    staging_insert(EeWonStaging::new(logic, host))
}

pub(crate) fn ee_won_staging_free(staging: *mut EeWonStaging) {
    let id = staging as usize;
    let mut g = stagings();
    if let Some(slot) = id.checked_sub(1).and_then(|i| g.get_mut(i)) {
        *slot = None;
    }
}

/// One of StagingLogic's methods (`EeWonStagingCall`).
pub(crate) fn ee_won_staging_call(
    staging: *const EeWonStaging,
    call: EeWonStagingCall,
    a: *mut c_void,
    b: *mut c_void,
    c: isize,
    d: isize,
) -> isize {
    staging_at(staging as usize).map_or(0, |s| s.call(call, a, b, c, d))
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::collections::VecDeque;

    // the golden: won_stagingobj_test's traces of the original StagingLogic.cpp over its scripted host
    const GOLDEN: &str = include_str!("golden_stagingobj.txt");

    thread_local! {
        static EXPECT: RefCell<VecDeque<String>> = const { RefCell::new(VecDeque::new()) };
        static MISMATCH: RefCell<Option<String>> = const { RefCell::new(None) };
    }

    fn hex(data: *const u8, length: isize) -> String {
        if data.is_null() {
            return "-".into();
        }
        // SAFETY: the bytes the object passed (a Vec it holds or the test's)
        let bytes = unsafe { std::slice::from_raw_parts(data, length as usize) };
        bytes.iter().map(|b| format!("{b:02x}")).collect()
    }

    fn is_message_op(op: Op) -> bool {
        matches!(op, Op::HandleBytes | Op::NetSendToCaptain | Op::NetBroadcastToGame | Op::NetSendToClient)
    }

    fn replay(_logic: *mut c_void, op: Op, a: *mut c_void, b: *mut c_void, c: isize, d: isize) -> isize {
        let got = if is_message_op(op) {
            format!("{} {:x} {:x} m:{}", op as u32, a as usize, b as usize, hex(c as *const u8, d))
        } else {
            format!("{} {:x} {:x} {} {}", op as u32, a as usize, b as usize, c, d)
        };
        let want = EXPECT.with(|e| e.borrow_mut().pop_front()).unwrap_or_default();
        let (head, result) = want.split_once(" -> ").unwrap_or((&want, "0"));
        if head != got {
            MISMATCH.with(|m| {
                m.borrow_mut().get_or_insert_with(|| format!("want {want} got {got}"));
            });
        }
        result.parse().unwrap_or(0)
    }

    // Decode the archived list input without adding a widget entry point to staging.
    fn replay_room_action(staging: &EeWonStaging, kind: isize, event: *mut c_void) {
        match kind {
            100001 => {}
            100027 => {
                staging.join_game(staging.h().on_ptr(Op::EventJoinGame, event));
            }
            100017 => {
                let g = staging.h().on_ptr(Op::EventActionGame, event);
                if g.is_null() {
                    return;
                }
                let action = staging.h().on(Op::EventAction, event) as i32;
                let kind = staging.h().on(Op::GameType, g) as i32;
                match flow::game_action(action, kind) {
                    7 => {
                        staging.h().on(Op::GameShowOptions, g);
                    }
                    1 => staging.join_game(g),
                    2 => {
                        staging.h().on(Op::GamePingAndNotify, g);
                    }
                    3 => {
                        staging.h().on(Op::GameShowDetails, g);
                    }
                    5 => {
                        staging.h().on(Op::GameHideDetails, g);
                    }
                    6 => {
                        staging.h().on(Op::GameDirectConnect, g);
                    }
                    _ => {}
                }
            }
            _ => panic!("unknown archived staging action {kind}"),
        }
    }

    fn call_of(n: u32) -> EeWonStagingCall {
        use EeWonStagingCall::*;
        match n {
            1 => Control,
            3 => HandleMessage,
            4 => SendToCaptain,
            5 => BroadcastToGame,
            6 => SendToClient,
            7 => IAmCaptain,
            8 => IAmReady,
            9 => JoinGame,
            10 => HostGame,
            11 => Logout,
            12 => KickClient,
            13 => HandleDisconnect,
            14 => HandleClientLeft,
            15 => HandleKicked,
            16 => ResetReadyFlags,
            17 => SetGameInProgress,
            18 => LeaveGame,
            19 => NotifyStagingChange,
            20 => NotifyPingChange,
            _ => panic!("unknown recorded call {n}"),
        }
    }

    fn unhex(s: &str) -> Vec<u8> {
        (0..s.len() / 2).map(|i| u8::from_str_radix(&s[2 * i..2 * i + 2], 16).unwrap()).collect()
    }

    #[test]
    fn the_object_makes_the_original_calls_in_order() {
        let mut sequences = 0;
        let mut calls = 0;
        let mut ops = 0;
        for block in GOLDEN.split("## ").filter(|b| !b.is_empty()) {
            let mut lines = block.lines();
            let name = lines.next().unwrap();
            let staging = EeWonStaging::new(0x51 as *mut c_void, Some(replay));
            let mut lines = lines.peekable();
            while let Some(line) = lines.next() {
                let rest = line.strip_prefix("== ").expect("a call line");
                let (head, message) = rest.split_once(" m:").unwrap();
                let f: Vec<&str> = head.split(' ').collect();
                let code: u32 = f[0].parse().unwrap();
                let a = usize::from_str_radix(f[1], 16).unwrap() as *mut c_void;
                let b = usize::from_str_radix(f[2], 16).unwrap() as *mut c_void;
                let mut c: isize = f[3].parse().unwrap();
                let bytes = if message == "-" { None } else { Some(unhex(message)) };
                let mut d = 0;
                let empty = [0u8; 1];
                if let Some(v) = &bytes {
                    c = if v.is_empty() { empty.as_ptr() as isize } else { v.as_ptr() as isize };
                    d = v.len() as isize;
                }
                let mut expect = VecDeque::new();
                let mut result = 0;
                for l in lines.by_ref() {
                    if let Some(r) = l.strip_prefix("=> ") {
                        result = r.parse().unwrap();
                        break;
                    }
                    expect.push_back(l.to_string());
                }
                ops += expect.len();
                EXPECT.with(|e| *e.borrow_mut() = expect);
                let got = if code == 2 {
                    replay_room_action(&staging, c, a);
                    0
                } else {
                    staging.call(call_of(code), a, b, c, d)
                };
                let left = EXPECT.with(|e| e.borrow().len());
                let mismatch = MISMATCH.with(|m| m.borrow_mut().take());
                assert_eq!(mismatch, None, "sequence {name}: {line}");
                assert_eq!(left, 0, "sequence {name}: {line}: {left} ops not made");
                assert_eq!(got, result, "sequence {name}: {line}");
                calls += 1;
            }
            sequences += 1;
        }
        assert_eq!((sequences, calls, ops), (107, 642, 3515));
    }

    fn none(_: *mut c_void, _: Op, _: *mut c_void, _: *mut c_void, _: isize, _: isize) -> isize {
        0
    }

    #[test]
    fn without_a_game_nothing_happens() {
        let s = EeWonStaging::new(null_mut(), Some(none));
        assert!(s.leave_game(true));
        assert!(!s.i_am_captain() && !s.i_am_ready());
        assert_eq!(s.call(EeWonStagingCall::Logout, null_mut(), null_mut(), 1, 0), 1);
        let p = ee_won_staging_new(null_mut(), None);
        ee_won_staging_free(p);
    }
}
