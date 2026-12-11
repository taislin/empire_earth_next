//! LanLogic as a Rust object (R6 WON round 20): the LAN and direct-connect lobby, hosting and joining peer games
//! over TCP (the host relays chat and staging) and the UDP discovery of LAN games. LanLogic.cpp's statements in
//! order over `lan` (the messages) and `lanlogic` (the decisions); its scalar state (the next client id, the
//! captain and peer-auth flags, the last host ping and broadcast times) lives here, its SmartPtrs (the dialogs, the
//! game lists, the sockets and their set, the timers, the discovery address, the clients) stay in the C++ shell
//! (`WONLobbyLan.h`). Every C++ call goes through the host table (`lobbyhost`); the pure C++ steps without a
//! decision (a socket's arming, the certificate refresh, the summary's read, the peer-auth check) are host ops.
//!
//! Re-entry as StagingLogic's: the dialogs and the status waits run the lobby, and the socket completions call back
//! in (`Cell`s behind a shared reference).

use std::ffi::c_void;
use std::ops::Deref;
use std::ptr::null_mut;
use std::sync::Arc;

use ee_won_core::handles::SyncCell;

use crate::lan::{self, GameMsg};
use crate::lanlogic::{self, EeWonLanJoinStep, EeWonLanRoute};
use crate::lanown::LanOwned;
use crate::lobbyhost::{EeWonLobbyHostFn, EeWonLobbyOp as Op, EeWonLobbyText, Host, Msg};

const DIALOG_OK: isize = 0x186a1;
const EVENT_CLIENT_ACTION: isize = 100005;
const EVENT_CHANGE_DIRECT_CONNECT: isize = 100008;
const EVENT_CHAT_COMMAND: isize = 0x186ac;

/// The inward calls (LanLogic's virtual slots and its completions). `a`, `b` pointers, `c`, `d` integers; a
/// message is `a` its `ByteBuffer*`, `c` its bytes, `d` their length.
#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
#[allow(dead_code)]
pub enum EeWonLanCall {
    /// The LAN name (1), LAN port (2), refresh (3) and LAN screen (4) buttons (`c`).
    Control = 1,
    /// A component event: `c` its type, `a` the event.
    ComponentEvent,
    HostGame,
    JoinGame,
    SendToCaptain,
    BroadcastToGame,
    /// `SendToClient(b, message)`.
    SendToClient,
    AdvertiseGame,
    RemoveGameAdvertisement,
    /// `KickClient(b)`.
    KickClient,
    LeaveGame,
    Logout,
    /// The completions (`a` the op).
    SocketClosed,
    NetworkTimer,
    RecvMsg,
    DiscoveryTimer,
    DiscoveryRecv,
    Accept,
    /// `GetMyClient()`.
    MyClient,
    /// `GetClientList()`.
    ClientList,
    /// `AddPendingSocket(a)` (a peer-authenticated socket the shell accepted).
    AddPending,
    /// HandlePeerAuthDone(`a`, the peer authentication op): its socket added as pending when the host's checks
    /// accept it (`LanPeerAuthDone`, lobbyops.rs's in the game; R6 WONLobby round 29).
    PeerAuthDone,
}

/// Where a join stands when `JoinGame` returns (its result: 0, 1, 2): failed, joined, or waiting for the
/// password dialog's answer (the staging logic is told the end: `EeWonStaging::net_join_finished`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum JoinProgress {
    Failed = 0,
    Joined = 1,
    Pending = 2,
}

/// A join's place in its loop: the game (held by the staging logic), whether it still needs the password dialog
/// and the connect.
#[derive(Clone, Copy, Debug)]
pub(crate) struct JoinState {
    game: isize,
    need_password: bool,
    need_connect: bool,
}

impl JoinState {
    fn game(&self) -> *mut c_void {
        std::ptr::with_exposed_provenance_mut(self.game as usize)
    }
}

/// The join's waits: the password dialog, the connect to the host, the host's reply.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum JoinWait {
    Password,
    Connect,
    Reply,
    /// a message box (the wrong password, another subnet)
    Notice(EeWonLobbyText),
}

/// How a join's wait ended: the password dialog's answer (None: cancelled; a test host's OK has no inputs), the
/// connect's success, the reply (-1 failed, 0 none, 1 its bytes).
#[derive(Debug)]
pub(crate) enum JoinEnd {
    Password(Option<crate::lanview::DialogAnswer>),
    Connected(bool),
    Reply(isize, Vec<u8>),
    Noticed(EeWonLobbyText),
}

/// LanLogic's scalar state (the original's 0x6c, 0x74, 0xa8, 0xb4, 0xb6).
pub struct EeWonLan {
    host: Host,
    next_client_id: SyncCell<u16>,
    is_captain: SyncCell<bool>,
    require_peer_auth: SyncCell<bool>,
    last_server_ping: SyncCell<i64>,
    last_broadcast_time: SyncCell<i64>,
    /// the members the C++ shell held (the game's object: `LanRef::new_model`; the golden's host answers them)
    owned: Option<LanOwned>,
    /// the chat lines shown since the last game was entered (the old GUI keeps them in its chat control only; an
    /// outside UI reads them here: `lanview.rs`)
    chat: std::sync::Mutex<Vec<LanChatLine>>,
}

/// One chat line the LAN game delivered: the sender's name, the text, and whether it was a whisper or a team line.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LanChatLine {
    pub sender: String,
    pub text: String,
    pub whisper: bool,
    pub team: bool,
}

/// The chat lines kept (the oldest go first).
const CHAT_KEPT: usize = 200;

/// Typed shared reference to a `LanLogic` object.
#[derive(Clone)]
pub struct LanRef(Arc<EeWonLan>);

impl Deref for LanRef {
    type Target = EeWonLan;
    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl LanRef {
    /// Creates a new `LanLogic` object.
    #[cfg(test)]
    pub fn new(logic: *mut c_void, host: EeWonLobbyHostFn) -> Self {
        Self(Arc::new(EeWonLan::new(logic, host)))
    }

    /// Creates the game's `LanLogic` for `logic`, with the model's ops answered by its Rust objects and the
    /// shell's members held here (`lanown.rs`).
    pub fn new_model(
        logic: *mut c_void,
        host: EeWonLobbyHostFn,
        clients: *mut c_void,
        lan_games: *mut c_void,
        direct_games: *mut c_void,
    ) -> Self {
        let mut l = EeWonLan::new(logic, host);
        l.host.model = true;
        l.owned = Some(LanOwned::new(clients as isize, lan_games as isize, direct_games as isize));
        Self(Arc::new(l))
    }
}

/// A client reference the Rust side holds (the original's local `SmartPtr<LobbyClient>`), given back when dropped.
struct HeldClient {
    host: Host,
    client: *mut c_void,
}

impl Drop for HeldClient {
    fn drop(&mut self) {
        if !self.client.is_null() {
            self.host.on(Op::ClientRelease, self.client);
        }
    }
}

fn units(bytes: &[u8]) -> Vec<u16> {
    bytes.as_chunks::<2>().0.iter().map(|p| u16::from_le_bytes(*p)).collect()
}

impl EeWonLan {
    pub fn new(logic: *mut c_void, call: EeWonLobbyHostFn) -> Self {
        EeWonLan {
            host: Host { logic: logic as usize, call, model: false },
            next_client_id: SyncCell::new(0),
            is_captain: SyncCell::new(false),
            require_peer_auth: SyncCell::new(false),
            last_server_ping: SyncCell::new(0),
            last_broadcast_time: SyncCell::new(0),
            owned: None,
            chat: std::sync::Mutex::new(Vec::new()),
        }
    }

    // ---- the calls out: the held members' ops answered here (lanown.rs), the rest the host's
    fn op(&self, op: Op, a: *mut c_void, b: *mut c_void, c: isize, d: isize) -> isize {
        if let Some(o) = &self.owned {
            if let Some(r) = o.op(&self.host, op, a, b, c, d) {
                return r;
            }
        }
        self.host.op(op, a, b, c, d)
    }
    fn on(&self, op: Op, a: *mut c_void) -> isize {
        self.op(op, a, null_mut(), 0, 0)
    }
    fn on_bool(&self, op: Op, a: *mut c_void) -> bool {
        self.on(op, a) != 0
    }
    fn on_ptr(&self, op: Op, a: *mut c_void) -> *mut c_void {
        self.on(op, a) as *mut c_void
    }
    fn get(&self, op: Op) -> isize {
        self.on(op, null_mut())
    }
    fn int(&self, op: Op, c: isize) -> isize {
        self.op(op, null_mut(), null_mut(), c, 0)
    }
    fn msg(&self, op: Op, m: Msg, client: *mut c_void) -> isize {
        self.op(op, m.buffer, client, m.data as isize, m.length as isize)
    }

    fn h(&self) -> &Host {
        &self.host
    }
    /// `GetNextClientId`.
    fn next_id(&self) -> u16 {
        let mut next = self.next_client_id.get();
        let id = lan::next_client_id(&mut next);
        self.next_client_id.set(next);
        id
    }
    fn ptr(&self, op: Op) -> *mut c_void {
        self.get(op) as *mut c_void
    }
    fn my_client(&self) -> *mut c_void {
        self.ptr(Op::LanMyClient)
    }
    fn held(&self, client: *mut c_void) -> HeldClient {
        HeldClient { host: *self.h(), client }
    }
    fn client_id(&self, client: *mut c_void) -> u16 {
        self.on(Op::ClientId, client) as u16
    }
    fn game_type(&self, game: *mut c_void) -> i32 {
        self.on(Op::GameType, game) as i32
    }
    /// A take op: its result and the bytes it appended.
    fn take(&self, op: Op, a: *mut c_void) -> (isize, Vec<u8>) {
        let mut v: Vec<u8> = Vec::new();
        let r = self.op(op, a, &mut v as *mut Vec<u8> as *mut c_void, 0, 0);
        (r, v)
    }
    fn take_text(&self, op: Op, a: *mut c_void) -> Vec<u16> {
        units(&self.take(op, a).1)
    }
    fn text_op(&self, op: Op, a: *mut c_void, text: &[u16]) -> isize {
        self.op(op, a, null_mut(), text.as_ptr() as isize, text.len() as isize)
    }
    fn new_client(&self, name: &[u16]) -> HeldClient {
        let c = self.text_op(Op::LanNewClient, null_mut(), name) as *mut c_void;
        self.held(c)
    }
    fn discovery_send(&self, bytes: &[u8]) {
        let address = self.ptr(Op::LanDiscoveryAddress);
        self.msg(Op::LanDiscoverySend, Msg::built(bytes), address);
    }

    /// `IsConnected`: hosting (listening) or connected to a host.
    fn is_connected(&self) -> bool {
        self.get(Op::LanListenSocket) != 0 || self.get(Op::LanServerSocket) != 0
    }

    /// Leaves the LAN game: stops certificate refresh, closes the listen, host and player sockets, clears the players.
    fn close_connections(&self) {
        self.chat.lock().unwrap_or_else(|e| e.into_inner()).clear();
        self.get(Op::LanAuthAutoRefreshOff);
        self.next_client_id.set(0);
        self.is_captain.set(false);
        self.require_peer_auth.set(false);
        self.get(Op::LanCloseSockets);
    }

    /// Host: announces the departed player and drops its socket; joiner: reports the lost host connection.
    fn handle_socket_closed(&self, op: *mut c_void) {
        let socket = self.on_ptr(Op::LanOpSocket, op);
        let have = !socket.is_null();
        let has_client = have && !self.on_ptr(Op::LanSocketClient, socket).is_null();
        let is_server = have && socket == self.ptr(Op::LanServerSocket);
        let closed = lanlogic::socket_closed(have, self.is_captain.get(), has_client, is_server);
        if closed.announce_left {
            let client = self.on_ptr(Op::LanSocketClient, socket);
            let message = lan::client_left(self.client_id(client));
            self.op(Op::LanSocketSetClient, socket, null_mut(), 0, 0);
            self.broadcast_message(Msg::built(&message), true);
        }
        if closed.forget_socket {
            self.on(Op::LanForgetSocket, socket);
        }
        if closed.lost_host {
            self.get(Op::LanLoseHost);
        }
    }

    /// Host: drops sockets silent for 5 minutes; joiner: pings the host after 2 idle minutes; then rearms.
    fn handle_network_timer(&self, op: *mut c_void) {
        if op != self.ptr(Op::LanNetworkTimer) {
            return;
        }
        if self.is_captain.get() {
            let now = self.get(Op::Now) as i64;
            let mut i = 0;
            while i < self.get(Op::LanPendingCount) {
                let socket = self.int(Op::LanPendingAt, i) as *mut c_void;
                if lan::host_socket_stale(now, self.on(Op::LanSocketLastTime, socket) as i64) {
                    self.op(Op::LanSocketClose, socket, null_mut(), 1000, 0);
                }
                i += 1;
            }
        } else if self.get(Op::LanServerSocket) != 0
            && lan::joiner_ping_due(self.get(Op::Now) as i64, self.last_server_ping.get())
        {
            self.send_message_to_captain(Msg::built(&lan::ping()));
        }
        self.get(Op::LanStartNetworkTimer);
    }

    /// Host: answers a join request: rejects other subnets (LAN) or a wrong password, else adds and announces the
    /// player.
    fn handle_join_request(&self, name: &[u16], password: &[u16], socket: *mut c_void) {
        if self.my_client().is_null() {
            return;
        }
        let game = self.ptr(Op::LanMyGame);
        if game.is_null() {
            return;
        }
        let (mut peer, mut local) = ([0u8; 2], [0u8; 2]);
        if self.game_type(game) == 1 {
            let nets = self.on(Op::LanSubnets, socket) as u32;
            peer = [nets as u8, (nets >> 8) as u8];
            local = [(nets >> 16) as u8, (nets >> 24) as u8];
        }
        let kind = self.game_type(game);
        let matches = self.text_op(Op::LanGamePasswordIs, game, password) != 0;
        let status = lan::join_status(kind, peer, local, matches);
        if status != 0 {
            self.msg(Op::LanSocketSend, Msg::built(&lan::join_refused(status)), socket);
            return;
        }
        let client = self.new_client(name);
        let id = self.next_id();
        self.op(Op::LanAddClient, client.client, null_mut(), id as isize, 0);
        let joined_name = self.take_text(Op::ClientNameTake, client.client);
        let notify = lan::client_joined(self.client_id(client.client), &joined_name);
        self.broadcast_message(Msg::built(&notify), true);
        self.op(Op::LanSocketSetClient, socket, client.client, 0, 0);
        let mut listed = Vec::new();
        let mut i = 0;
        while i < self.get(Op::LanClientCount) {
            let c = self.int(Op::LanClientAt, i) as *mut c_void;
            let id = self.client_id(c);
            listed.push((id, self.take_text(Op::ClientNameTake, c)));
            i += 1;
        }
        let me = self.my_client();
        let captain = self.client_id(me);
        let reply = lan::join_accepted(captain, self.client_id(client.client), &listed);
        self.send_message_to_client(client.client, Msg::built(&reply));
    }

    /// Reads the host's join reply into the player list and the game's captain; its status, 1 on bad data.
    fn read_join_reply(&self, m: Msg, game: *mut c_void) -> i32 {
        if m.is_none() || self.get(Op::LanServerSocket) == 0 || game.is_null() {
            return 1;
        }
        // SAFETY: the message's bytes (a Rust buffer here)
        let reply = lan::read_join_reply(unsafe { message_bytes(&m) });
        if let Some(captain) = reply.captain {
            self.op(Op::GameSetCaptainId, game, null_mut(), captain as isize, 0);
        }
        for (id, name) in &reply.clients {
            let client = self.new_client(name);
            self.op(Op::LanAddClient, client.client, null_mut(), *id as isize, 0);
            match lanlogic::reply_role(*id, reply.you, reply.captain.unwrap_or(0)) {
                1 => {
                    self.on(Op::LanSetMyClient, client.client);
                }
                2 => {
                    self.on(Op::LanServerClientIsCaptain, client.client);
                }
                _ => {}
            }
        }
        reply.status
    }

    /// Host: handles the first message of a socket that has no player yet (only join requests).
    fn handle_new_socket_message(&self, m: Msg, socket: *mut c_void) {
        if m.is_none() || socket.is_null() || !self.is_captain.get() {
            return;
        }
        // SAFETY: the message's bytes
        if let Ok(GameMsg::JoinRequest { name, password }) = lan::read_game(unsafe { message_bytes(&m) }, 0) {
            self.handle_join_request(&name, &password, socket);
        }
    }

    /// Handles a received LAN message: stamps the socket's activity (host) and dispatches it.
    fn handle_recv_msg(&self, op: *mut c_void) {
        let socket = self.on_ptr(Op::LanOpSocket, op);
        let ok = self.on_bool(Op::LanRecvOk, op);
        let has_client = ok && !self.on_ptr(Op::LanSocketClient, socket).is_null();
        let recv = lanlogic::recv(ok, self.is_captain.get(), has_client);
        if !recv.handle {
            return;
        }
        if recv.stamp {
            self.on(Op::LanSocketStamp, socket);
        }
        let (buffer, bytes) = self.take(Op::LanRecvMsgTake, op);
        let m = received(buffer, &bytes);
        if recv.new_socket {
            self.handle_new_socket_message(m, socket);
            return;
        }
        let client = self.on_ptr(Op::LanSocketClient, socket);
        self.handle_message(m, client);
    }

    /// Host: sends a message to one player, handling it directly when that is the host itself.
    fn send_message_to_client(&self, client: *mut c_void, m: Msg) {
        let captain = self.is_captain.get() && self.is_connected();
        let to_me = captain && client == self.my_client();
        let has_socket = captain && !to_me && !self.on_ptr(Op::LanClientSocket, client).is_null();
        match lanlogic::send_to_client(self.is_captain.get(), self.is_connected(), to_me, has_socket) {
            EeWonLanRoute::Local => self.handle_message(m, self.my_client()),
            EeWonLanRoute::Socket => {
                self.msg(Op::LanClientSocketSend, m, client);
            }
            _ => {}
        }
    }

    /// Sends a message to the host, or handles it directly when this player is the host.
    fn send_message_to_captain(&self, m: Msg) {
        let connected = self.is_connected();
        let has_server = self.get(Op::LanServerSocket) != 0;
        match lanlogic::send_to_captain(connected, self.is_captain.get(), has_server) {
            EeWonLanRoute::Local => self.handle_message(m, self.my_client()),
            EeWonLanRoute::Socket => {
                self.last_server_ping.set(self.get(Op::Now) as i64);
                self.msg(Op::LanServerSend, m, null_mut());
            }
            _ => {}
        }
    }

    /// Host: sends a message to every joined player, optionally handling it locally too.
    fn broadcast_message(&self, m: Msg, deliver_local: bool) {
        let captain = self.is_captain.get();
        if lanlogic::broadcast(captain, deliver_local, &[], &mut []) {
            self.handle_message(m, self.my_client());
        }
        if !captain {
            return;
        }
        let mut sockets = Vec::new();
        let mut i = 0;
        while i < self.get(Op::LanPendingCount) {
            sockets.push(self.int(Op::LanPendingAt, i) as *mut c_void);
            i += 1;
        }
        if sockets.is_empty() {
            return;
        }
        let has_client: Vec<bool> = sockets.iter().map(|s| !self.on_ptr(Op::LanSocketClient, *s).is_null()).collect();
        let mut send = vec![false; sockets.len()];
        lanlogic::broadcast(captain, false, &has_client, &mut send);
        for (socket, send) in sockets.iter().zip(send) {
            if send {
                self.msg(Op::LanSocketSend, m, *socket);
            }
        }
    }

    /// The staging message wrapped (after the type byte, no length of its own).
    fn staging(m: Msg) -> Vec<u8> {
        // SAFETY: the message's bytes (the C++ ByteBuffer's for the call)
        lan::staging(unsafe { message_bytes(&m) })
    }

    /// Adds the announced player (the host already has it) and broadcasts a client-added event.
    fn handle_client_joined(&self, id: u16, name: &[u16]) {
        let client = if self.is_captain.get() {
            let c = self.int(Op::LanFindClient, id as isize) as *mut c_void;
            if !c.is_null() {
                self.on(Op::ClientHold, c);
            }
            self.held(c)
        } else {
            let c = self.new_client(name);
            self.op(Op::LanAddClient, c.client, null_mut(), id as isize, 0);
            c
        };
        if !client.client.is_null() {
            self.op(Op::LanClientChanged, client.client, null_mut(), 0, 0);
        }
    }

    /// Removes the announced player and tells the lobby the player left the game.
    fn handle_client_left(&self, id: u16) {
        let client = self.held(self.int(Op::LanRemoveClient, id as isize) as *mut c_void);
        if !client.client.is_null() {
            self.op(Op::LanClientChanged, client.client, null_mut(), 1, 0);
            self.on(Op::ClientLeftGame, client.client);
        }
    }

    /// Host: relays a chat line to its whisper target and sender, to the sender's team, or to everyone.
    fn handle_chat_request(&self, flags: u16, text: &[u16], target: u16, sender: *mut c_void) {
        if !self.is_captain.get() {
            return;
        }
        let line = lan::chat_line(flags, self.client_id(sender), text, target);
        let m = Msg::built(&line);
        match lan::chat_route(flags) {
            lan::ChatRoute::Whisper => {
                let to = self.int(Op::LanFindClient, target as isize) as *mut c_void;
                if to.is_null() {
                    return;
                }
                self.send_message_to_client(to, m);
                if sender != to {
                    self.send_message_to_client(sender, m);
                }
            }
            lan::ChatRoute::Team => {
                let mut i = 0;
                while i < self.get(Op::LanClientCount) {
                    let c = self.int(Op::LanClientAt, i) as *mut c_void;
                    if self.op(Op::ClientIsTeammate, c, sender, 0, 0) != 0 {
                        self.send_message_to_client(c, m);
                    }
                    i += 1;
                }
            }
            lan::ChatRoute::Everyone => self.broadcast_message(m, true),
        }
    }

    /// Shows a relayed chat line unless the sender is ignored; whispers play a sound and set the reply name.
    fn handle_chat_message(&self, flags: u16, sender_id: u16, text: &[u16], target_id: u16) {
        let sender = self.int(Op::LanFindClient, sender_id as isize) as *mut c_void;
        if sender.is_null() || self.on_bool(Op::ClientIsIgnored, sender) {
            return;
        }
        let mut target = null_mut();
        let line_flags = lan::chat_line_flags(flags);
        if lan::chat_route(flags) == lan::ChatRoute::Whisper {
            target = self.int(Op::LanFindClient, target_id as isize) as *mut c_void;
            if target.is_null() {
                return;
            }
            if lanlogic::whisper_received(true, sender == self.my_client()) {
                self.on(Op::LanWhisperReceived, sender);
            }
        }
        self.record_chat(sender as isize, text, flags);
        let d = ((line_flags as isize) << 32) | text.len() as isize;
        self.op(Op::LanRecvChat, sender, target, text.as_ptr() as isize, d);
    }

    /// Dispatches a LAN message by type: player joined/left, chat request, chat line, staging.
    fn handle_message(&self, m: Msg, client: *mut c_void) {
        if m.is_none() || client.is_null() {
            return;
        }
        let offset = lanlogic::message_offset(self.is_captain.get(), client == self.my_client());
        // SAFETY: the message's bytes; the read copies what it keeps
        let read = lan::read_game(unsafe { message_bytes(&m) }, offset);
        match read {
            Ok(GameMsg::ClientJoined { id, name }) => self.handle_client_joined(id, &name),
            Ok(GameMsg::ClientLeft { id }) => self.handle_client_left(id),
            Ok(GameMsg::ChatRequest { flags, text, target }) => self.handle_chat_request(flags, &text, target, client),
            Ok(GameMsg::ChatLine { flags, sender, text, target }) => {
                self.handle_chat_message(flags, sender, &text, target)
            }
            Ok(GameMsg::Staging) => {
                // the bytes from the type byte (the read above proved they reach it)
                let rest = Msg { buffer: null_mut(), data: m.data.wrapping_add(offset), length: m.length - offset };
                self.msg(Op::LanStagingRead, rest, client);
            }
            _ => {}
        }
    }

    /// Runs the LAN name, LAN port, refresh game list and show LAN screen commands.
    fn control(&self, which: isize) {
        match which {
            1 => self.change_lan_name(),
            2 => self.change_lan_port(),
            3 => self.refresh_games(),
            4 => self.enter_lan_screen(),
            _ => {}
        }
    }

    /// Handles client actions, direct-connect list changes and chat commands.
    fn component_event(&self, kind: isize, event: *mut c_void) {
        match kind {
            EVENT_CLIENT_ACTION => self.handle_client_action(event),
            EVENT_CHANGE_DIRECT_CONNECT => self.handle_change_direct_connect(event),
            EVENT_CHAT_COMMAND => {
                let component = self.on_ptr(Op::EventComponent, event);
                self.handle_chat_command(component);
            }
            _ => {}
        }
    }

    /// Asks for a new LAN player name; [`EeWonLan::lan_name_answered`] saves it.
    fn change_lan_name(&self) {
        crate::logicshell::ask_lan_name(self.host.logic, |answer| {
            if let Some(lan) = crate::gameprv::lan_logic() {
                lan.lan_name_answered(&answer);
            }
        });
    }

    /// ChangeLanName after its dialog: the name saved when confirmed and not empty.
    pub(crate) fn lan_name_answered(&self, answer: &crate::lanview::DialogAnswer) {
        let name = answer.units(0);
        let length = if answer.accepted { name.len() } else { 0 };
        if lanlogic::lan_name_accepted(answer.result(), length) {
            crate::persistobj::lobby_call_text1(crate::persistobj::EeWonPersistCall::SetLanName, &name, 0);
            self.int(Op::BroadcastLobbyEvent, 0x186d2);
        }
    }

    /// Asks for a new LAN broadcast port; [`EeWonLan::lan_port_answered`] takes it.
    fn change_lan_port(&self) {
        let port = self.get(Op::LanBroadcastPort);
        crate::logicshell::ask_lan_port(self.host.logic, port as i32 as u16, move |answer| {
            if let Some(lan) = crate::gameprv::lan_logic() {
                lan.lan_port_answered(port, &answer);
            }
        });
    }

    /// ChangeLanPort after its dialog for the port `port`: on a change the new port saved and discovery restarted.
    pub(crate) fn lan_port_answered(&self, port: isize, answer: &crate::lanview::DialogAnswer) {
        let new_port = if answer.accepted {
            ee_won_core::guistring::to_int(&answer.units(0), 0, &ee_won_net::chat::CrtChat) as u16 as isize
        } else {
            port
        };
        if !lanlogic::lan_port_accepted(answer.result(), port as i32, new_port as i32) {
            return;
        }
        self.int(Op::LanSetBroadcastPort, new_port);
        self.start_discovery();
    }

    /// Removes a saved direct-connect game, or asks for an address and adds or renames one.
    fn handle_change_direct_connect(&self, event: *mut c_void) {
        if self.on_bool(Op::EventDirectIsDelete, event) {
            let game = self.on_ptr(Op::EventDirectGame, event);
            if !game.is_null() {
                self.on(Op::LanDirectRemove, game);
            }
        } else if self.on_bool(Op::EventDirectIsAdd, event) {
            self.get(Op::LanDirectAdd);
        }
    }

    /// Prompts for a direct-connect address and adds or renames the game (`Add` button).
    pub(crate) fn add_direct_connect(&self) {
        self.get(Op::LanDirectAdd);
    }

    /// Removes a saved direct-connect game (`Remove` button).
    pub(crate) fn remove_direct_connect(&self, game: isize) {
        if game != 0 {
            self.on(Op::LanDirectRemove, std::ptr::with_exposed_provenance_mut(game as usize));
        }
    }

    /// Opens the options popup for a player.
    fn show_client_options(&self, client: *mut c_void, room_spec: isize) {
        if self.my_client().is_null() || client.is_null() {
            return;
        }
        self.op(Op::LanShowClientOptions, client, null_mut(), room_spec, 0);
    }

    /// Handles a player action in the LAN room: options popup, ignore, unignore, whisper or kick.
    fn handle_client_action(&self, event: *mut c_void) {
        let client = self.on_ptr(Op::EventClientActionClient, event);
        let connected = self.is_connected();
        let room_spec = self.on(Op::EventClientActionRoomSpec, event) as i32;
        let action = self.on(Op::EventClientActionAction, event) as i32;
        match lanlogic::client_action(connected, room_spec, !client.is_null(), action) {
            18 => {
                let room_spec = self.on(Op::EventClientActionRoomSpec, event);
                self.show_client_options(client, room_spec);
            }
            5 => {
                self.op(Op::SetClientIgnored, client, null_mut(), 1, 8);
            }
            12 => {
                self.op(Op::SetClientIgnored, client, null_mut(), 0, 8);
            }
            16 => {
                let room_spec = self.on(Op::EventClientActionRoomSpec, event);
                self.op(Op::LanSetChatInput, client, null_mut(), room_spec, 0);
            }
            7 => {
                self.on(Op::KickClientFromLobby, client);
            }
            _ => {}
        }
    }

    /// Keeps a delivered line for an outside UI (`chat_lines`): the sender's name from its client.
    fn record_chat(&self, sender: isize, text: &[u16], flags: u16) {
        // the game's object only (a scripted host's clients are not the model's)
        if self.owned.is_none() || crate::modelobj::of(sender).is_none() {
            return;
        }
        let name = crate::modelobj::text(sender, crate::modelobj::ModelText::ClientName);
        let line = LanChatLine {
            sender: name.units().iter().copied().filter_map(char::from_u32).collect(),
            text: String::from_utf16_lossy(text),
            whisper: lan::chat_route(flags) == lan::ChatRoute::Whisper,
            team: flags & lan::CHAT_TEAM != 0,
        };
        let mut chat = self.chat.lock().unwrap_or_else(|e| e.into_inner());
        if chat.len() >= CHAT_KEPT {
            chat.remove(0);
        }
        chat.push(line);
    }

    /// The chat lines delivered since the last game was entered, oldest first.
    pub(crate) fn chat_lines(&self) -> Vec<LanChatLine> {
        self.chat.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// The direct connect dialog's answer (the game's object only: its members hold the list).
    pub(crate) fn direct_connect_answered(&self, answer: &crate::lanview::DialogAnswer) {
        if let Some(o) = &self.owned {
            o.direct_answered(&self.host, answer);
        }
    }

    /// The direct connect dialog's address resolved: its game added (the game's object only).
    pub(crate) fn direct_address_resolved(
        &self,
        answer: &crate::lanview::DialogAnswer,
        address: ee_won_net::ipobj::EeWonIpAddr,
    ) {
        if let Some(o) = &self.owned {
            o.direct_resolved(&self.host, answer, address);
        }
    }

    /// The held members (None: a test's object, whose host answers them).
    pub(crate) fn owned(&self) -> Option<&LanOwned> {
        self.owned.as_ref()
    }

    /// Sends a typed line (`team`: to the sender's team) as the chat control's Enter did; false when not in a game.
    pub(crate) fn send_chat_line(&self, text: &[u16], team: bool) -> bool {
        if !self.is_connected() || text.is_empty() {
            return false;
        }
        self.send_chat(text, if team { lan::CHAT_TEAM } else { 0 }, 0);
        true
    }

    /// Sends a chat request (text, flags, whisper target) to the host.
    fn send_chat(&self, text: &[u16], flags: u16, target: u16) {
        self.send_message_to_captain(Msg::built(&lan::chat_request(flags, text, target)));
    }

    /// Sends a typed LAN chat line, emote or whisper, or toggles ignore; else reports an error.
    fn handle_chat_command(&self, component: *mut c_void) {
        if !self.is_connected() {
            return;
        }
        let parser = self.ptr(Op::ChatParser);
        if parser.is_null() || self.on(Op::ParserRoomFlags, parser) & 8 == 0 {
            return;
        }
        let client = self.on_ptr(Op::ParserTarget, parser);
        let room_flags = self.on(Op::ParserRoomFlags, parser) as i32;
        let command = self.on(Op::ParserCommand, parser) as i32;
        let c = lanlogic::chat_command(true, room_flags, command, !client.is_null());
        match c.action {
            1 => {
                let text = self.take_text(Op::ParserTextTake, parser);
                let target = if c.whisper { self.client_id(client) } else { 0 };
                self.send_chat(&text, c.flags, target);
            }
            2 => {
                let ignored = self.on_bool(Op::ClientIsIgnored, client);
                self.op(Op::SetClientIgnored, client, null_mut(), !ignored as isize, 4);
            }
            3 => {
                self.on(Op::LanChatCommandError, component);
            }
            _ => {}
        }
    }

    /// LAN screen: clears the games and broadcasts a discovery query; direct connect: pings the shown games.
    fn refresh_games(&self) {
        match lanlogic::refresh(self.get(Op::GameScreenType) as i32) {
            1 => {
                self.get(Op::LanClearLanGames);
                if self.get(Op::LanDiscoverySocket) == 0 {
                    return;
                }
                self.discovery_send(&lan::discovery(lan::DISCOVERY_QUERY, 0));
            }
            3 => {
                self.get(Op::LanPingDirectGames);
            }
            _ => {}
        }
    }

    /// Enters the LAN screen: loads the saved direct-connect games and starts LAN discovery.
    fn enter_lan_screen(&self) {
        self.get(Op::LanEnterScreenLists);
        self.start_discovery();
        self.get(Op::ShowLanScreen);
    }

    /// Both games' peer authentication check (a direct-connect game with the CD key check on).
    fn needs_peer_auth(&self, game: *mut c_void) -> bool {
        self.game_type(game) == 3 && {
            let kind = self.game_type(game);
            lanlogic::needs_peer_auth(kind, self.get(Op::DoCDKeyCheck) != 0)
        }
    }

    /// Hosts a LAN game: certificate check for direct connect, listens on the lobby port, joins as captain.
    fn host_game(&self, game: *mut c_void) -> bool {
        self.close_connections();
        if self.needs_peer_auth(game) {
            self.require_peer_auth.set(true);
            if self.get(Op::LanRefreshCertificate) == 0 {
                return false;
            }
        }
        self.get(Op::KillFirewallTest);
        self.is_captain.set(true);
        let id = self.next_id();
        self.op(Op::LanHostMyClient, game, null_mut(), id as isize, 0);
        if self.on(Op::LanHostListen, game) == 0 {
            return false;
        }
        self.last_broadcast_time.set(0);
        self.get(Op::LanStartNetworkTimer);
        true
    }

    /// Host: closes the player's socket.
    fn kick_client(&self, client: *mut c_void) {
        if self.is_captain.get() {
            let socket = self.on_ptr(Op::LanClientSocket, client);
            self.op(Op::LanSocketClose, socket, null_mut(), 1000, 0);
        }
    }

    /// Broadcasts a LAN game's summary on the discovery port.
    fn advertise_game(&self, game: *mut c_void) {
        if lanlogic::advertises(self.game_type(game)) {
            let address = self.ptr(Op::LanDiscoveryAddress);
            self.broadcast_game_summary(game, address);
        }
    }

    /// Broadcasts that a LAN game is gone.
    fn remove_game_advertisement(&self, game: *mut c_void) {
        if lanlogic::advertises(self.game_type(game)) {
            self.broadcast_game_removed(game);
        }
    }

    /// This player hosts a LAN game and discovery is running.
    fn can_broadcast_game(&self, game: *mut c_void) -> bool {
        let discovery = self.get(Op::LanDiscoverySocket) != 0;
        let kind = if game.is_null() { 0 } else { self.game_type(game) };
        lanlogic::can_broadcast(self.is_captain.get(), discovery, !game.is_null(), kind)
    }

    /// Sends the hosted game's port and summary to an address.
    fn broadcast_game_summary(&self, game: *mut c_void, address: *mut c_void) {
        if !self.can_broadcast_game(game) {
            return;
        }
        let port = self.on(Op::GameAddressPort, game) as u16;
        let head = lan::discovery(lan::DISCOVERY_SUMMARY, port);
        self.op(Op::LanSendSummary, game, address, head.as_ptr() as isize, head.len() as isize);
    }

    /// Broadcasts a keep-alive for the hosted game, or its full summary every 30 seconds.
    fn broadcast_game_keep_alive(&self, game: *mut c_void) {
        if !self.can_broadcast_game(game) {
            return;
        }
        let now = self.get(Op::Now) as i64;
        if lan::summary_due(now, self.last_broadcast_time.get()) {
            let address = self.ptr(Op::LanDiscoveryAddress);
            self.broadcast_game_summary(game, address);
        } else {
            let port = self.on(Op::GameAddressPort, game) as u16;
            self.discovery_send(&lan::discovery(lan::DISCOVERY_KEEP_ALIVE, port));
        }
        self.last_broadcast_time.set(now);
    }

    /// Broadcasts that the hosted game is gone.
    fn broadcast_game_removed(&self, game: *mut c_void) {
        if !self.can_broadcast_game(game) {
            return;
        }
        let port = self.on(Op::GameAddressPort, game) as u16;
        self.discovery_send(&lan::discovery(lan::DISCOVERY_REMOVED, port));
    }

    /// Sends the host's keep-alive, drops LAN games unseen for 30 seconds, then rearms.
    fn handle_discovery_timer(&self, op: *mut c_void) {
        if op != self.ptr(Op::LanDiscoveryTimer) {
            return;
        }
        if self.is_captain.get() {
            let game = self.ptr(Op::LanMyGame);
            if !game.is_null() {
                self.broadcast_game_keep_alive(game);
            }
        }
        self.get(Op::LanRemoveStaleGames);
        self.get(Op::LanStartDiscoveryTimer);
    }

    /// Dispatches a discovery packet: game summary, keep-alive, removal or query.
    fn handle_discovery_recv(&self, op: *mut c_void) {
        if !self.on_bool(Op::LanDiscoveryOk, op) {
            return;
        }
        let (_, bytes) = self.take(Op::LanDiscoveryTake, op);
        let Ok((kind, port)) = lan::read_discovery(&bytes) else {
            return;
        };
        match kind {
            lan::DISCOVERY_SUMMARY => {
                self.op(Op::LanGameSummary, op, null_mut(), port as isize, 0);
            }
            lan::DISCOVERY_KEEP_ALIVE => {
                self.op(Op::LanGameKeepAlive, op, null_mut(), port as isize, 0);
            }
            lan::DISCOVERY_REMOVED => {
                self.op(Op::LanGameRemoved, op, null_mut(), port as isize, 0);
            }
            lan::DISCOVERY_QUERY => {
                let from = self.on_ptr(Op::LanRecvFrom, op);
                let game = self.ptr(Op::LanMyGame);
                if !game.is_null() {
                    self.broadcast_game_summary(game, from);
                }
            }
            _ => {}
        }
    }

    /// Opens the broadcast discovery socket, queries for LAN games and advertises the hosted game.
    fn start_discovery(&self) {
        self.get(Op::LanStopDiscovery);
        if self.get(Op::LanOpenDiscovery) != 0 {
            self.get(Op::LanStopDiscovery);
            return;
        }
        self.get(Op::LanDiscoveryArm);
        self.get(Op::LanStartDiscoveryTimer);
        self.discovery_send(&lan::discovery(lan::DISCOVERY_QUERY, 0));
        if !self.is_captain.get() {
            return;
        }
        let game = self.ptr(Op::LanMyGame);
        if !game.is_null() {
            let address = self.ptr(Op::LanDiscoveryAddress);
            self.broadcast_game_summary(game, address);
        }
    }

    /// Stops LAN discovery and clears the direct-connect games.
    fn logout(&self) {
        self.get(Op::LanStopDiscovery);
        self.get(Op::LanClearDirectGames);
    }

    /// Host: takes an accepted connection, running peer authentication first when required.
    fn handle_accept(&self, op: *mut c_void) {
        let socket = self.on_ptr(Op::LanAcceptedSocket, op);
        if socket.is_null() {
            return;
        }
        if self.require_peer_auth.get() {
            self.on(Op::LanStartPeerAuth, socket);
        } else {
            self.on(Op::LanAddPending, socket);
        }
    }

    /// Joins a LAN or direct-connect game: connects (peer auth if needed), asks again on a wrong password. The
    /// join is a state machine (P3-6 step 2): its waits (the password dialog, the connect, the host's reply) are
    /// asked in the game, the join going on from each one's end ([`EeWonLan::join_resume`]) and ending in the
    /// staging logic's [`crate::stagingobj::EeWonStaging::net_join_finished`]; a test's object has its host answer
    /// them at once.
    fn join_game(&self, game: *mut c_void) -> JoinProgress {
        self.close_connections();
        if self.needs_peer_auth(game) {
            self.require_peer_auth.set(true);
            if self.get(Op::LanRefreshCertificate) == 0 {
                return JoinProgress::Failed;
            }
        }
        self.get(Op::LanNewServerSocket);
        let need_password = self.on_bool(Op::GameHasPassword, game);
        let progress =
            self.join_top(JoinState { game: game.expose_provenance() as isize, need_password, need_connect: true });
        if progress != JoinProgress::Pending {
            self.join_ended();
        }
        progress
    }

    /// A join's end: an outside UI's preset password is over.
    fn join_ended(&self) {
        if let Some(o) = &self.owned {
            o.preset_password(None);
        }
    }

    /// The join loop's top: the password cleared, then asked when the game needs one; else the connect or the
    /// request.
    fn join_top(&self, state: JoinState) -> JoinProgress {
        self.get(Op::LanJoinPasswordClear);
        if state.need_password {
            return self.join_wait(state, JoinWait::Password);
        }
        self.join_connect(state)
    }

    /// The join past its password: the connect once, else the request.
    fn join_connect(&self, state: JoinState) -> JoinProgress {
        if state.need_connect {
            return self.join_wait(state, JoinWait::Connect);
        }
        self.join_request(state)
    }

    /// The join request with this player's name and the password sent to the host, then the wait for its reply.
    fn join_request(&self, state: JoinState) -> JoinProgress {
        let name = self.take_text(Op::LanNameTake, null_mut());
        let secret = self.take_text(Op::LanJoinPasswordTake, null_mut());
        let request = lan::join_request(&name, &secret);
        self.msg(Op::LanServerSend, Msg::built(&request), null_mut());
        self.last_server_ping.set(self.get(Op::Now) as i64);
        self.join_wait(state, JoinWait::Reply)
    }

    /// One of the join's waits. A test's object: its host's answer, the join going on at once. The game's: the
    /// password preset by an outside UI (its answer once, then a cancel), else the wait asked and the join pending
    /// until its end.
    fn join_wait(&self, state: JoinState, wait: JoinWait) -> JoinProgress {
        let Some(o) = &self.owned else {
            let ended = match wait {
                JoinWait::Password => JoinEnd::Password(
                    (self.get(Op::LanPasswordDialogRun) == DIALOG_OK).then(crate::lanview::DialogAnswer::default),
                ),
                JoinWait::Connect => {
                    let peer = self.require_peer_auth.get() as isize;
                    JoinEnd::Connected(self.op(Op::LanConnect, state.game(), null_mut(), peer, 0) != 0)
                }
                JoinWait::Reply => {
                    let (got, bytes) = self.take(Op::LanRecvReplyTake, null_mut());
                    JoinEnd::Reply(got, bytes)
                }
                JoinWait::Notice(text) => {
                    self.int(Op::MessageBox, text as isize);
                    JoinEnd::Noticed(text)
                }
            };
            return self.join_resume(state, ended);
        };
        if wait == JoinWait::Password {
            match o.take_preset_password() {
                Some(Some(units)) => {
                    o.set_join_password(units);
                    return self.join_connect(state);
                }
                Some(None) => return JoinProgress::Failed,
                None => {}
            }
        }
        // the game held over the wait (the staging logic holds it too, until a leave)
        crate::modelobj::hold(state.game);
        let resume = move |ended: JoinEnd| {
            // the join goes on while the staging logic still waits for it (a lobby closed or a game left meanwhile:
            // no join)
            let staging = crate::lobbyprv::staging().filter(|s| s.join_pending());
            if let (Some(staging), Some(lan)) = (staging, crate::gameprv::lan_logic()) {
                let progress = lan.join_resume(state, ended);
                if progress != JoinProgress::Pending {
                    lan.join_ended();
                    staging.net_join_finished(progress == JoinProgress::Joined);
                }
            }
            crate::modelobj::release(state.game);
        };
        let h = self.host;
        match wait {
            JoinWait::Password => crate::logicshell::ask_lan_password(h.logic, move |answer| {
                resume(JoinEnd::Password(answer.accepted.then_some(answer)))
            }),
            JoinWait::Connect => {
                let peer = self.require_peer_auth.get();
                crate::lobbyops::begin_lan_connect(h, state.game, o.server(), peer, move |ok| {
                    resume(JoinEnd::Connected(ok))
                })
            }
            JoinWait::Reply => crate::lobbyops::begin_lan_recv_reply(h, o.server(), move |got, bytes| {
                resume(JoinEnd::Reply(got, bytes))
            }),
            JoinWait::Notice(text) => crate::lobbyops::begin_message_box(
                crate::lobbyhost::lobby_text(text as isize),
                Box::new(move || resume(JoinEnd::Noticed(text))),
            ),
        }
        JoinProgress::Pending
    }

    /// The join after one of its waits ended (`ended`): on through the loop, or its end.
    pub(crate) fn join_resume(&self, mut state: JoinState, ended: JoinEnd) -> JoinProgress {
        match ended {
            // the password dialog: on its OK the password kept (a test's host keeps its own), else no join
            JoinEnd::Password(None) => JoinProgress::Failed,
            JoinEnd::Password(Some(answer)) => {
                if let (Some(o), false) = (&self.owned, answer.inputs.is_empty()) {
                    o.set_join_password(answer.text(0).encode_utf16().collect());
                }
                self.join_connect(state)
            }
            JoinEnd::Connected(false) => JoinProgress::Failed,
            JoinEnd::Connected(true) => {
                state.need_connect = false;
                self.join_request(state)
            }
            JoinEnd::Reply(got, _) if got < 0 => JoinProgress::Failed,
            JoinEnd::Reply(got, bytes) => {
                let m = if got == 0 {
                    Msg { buffer: null_mut(), data: std::ptr::null(), length: 0 }
                } else {
                    built_or_empty(&bytes)
                };
                let game = state.game();
                let status = self.read_join_reply(m, game);
                match lanlogic::join_step(status) {
                    EeWonLanJoinStep::Joined => {
                        self.on(Op::LanJoinArm, game);
                        JoinProgress::Joined
                    }
                    EeWonLanJoinStep::Fail => JoinProgress::Failed,
                    EeWonLanJoinStep::WrongPassword => {
                        self.join_wait(state, JoinWait::Notice(EeWonLobbyText::WrongPassword))
                    }
                    EeWonLanJoinStep::OtherSubnet => {
                        self.join_wait(state, JoinWait::Notice(EeWonLobbyText::OtherSubnet))
                    }
                    EeWonLanJoinStep::Again => self.join_top(state),
                }
            }
            // the wrong password told: asked again; another subnet told: no join
            JoinEnd::Noticed(EeWonLobbyText::WrongPassword) => {
                state.need_password = true;
                self.join_top(state)
            }
            JoinEnd::Noticed(_) => JoinProgress::Failed,
        }
    }

    /// One inward call.
    pub fn call(&self, call: EeWonLanCall, a: *mut c_void, b: *mut c_void, c: isize, d: isize) -> isize {
        let m = Msg { buffer: a, data: c as *const u8, length: d.max(0) as usize };
        match call {
            EeWonLanCall::Control => self.control(c),
            EeWonLanCall::ComponentEvent => self.component_event(c, a),
            EeWonLanCall::HostGame => return self.host_game(a) as isize,
            EeWonLanCall::JoinGame => return self.join_game(a) as isize,
            EeWonLanCall::SendToCaptain => self.send_message_to_captain(Msg::built(&Self::staging(m))),
            EeWonLanCall::BroadcastToGame => self.broadcast_message(Msg::built(&Self::staging(m)), false),
            EeWonLanCall::SendToClient => self.send_message_to_client(b, Msg::built(&Self::staging(m))),
            EeWonLanCall::AdvertiseGame => self.advertise_game(a),
            EeWonLanCall::RemoveGameAdvertisement => self.remove_game_advertisement(a),
            EeWonLanCall::KickClient => self.kick_client(b),
            EeWonLanCall::LeaveGame => self.close_connections(),
            EeWonLanCall::Logout => self.logout(),
            EeWonLanCall::SocketClosed => self.handle_socket_closed(a),
            EeWonLanCall::NetworkTimer => self.handle_network_timer(a),
            EeWonLanCall::RecvMsg => self.handle_recv_msg(a),
            EeWonLanCall::DiscoveryTimer => self.handle_discovery_timer(a),
            EeWonLanCall::DiscoveryRecv => self.handle_discovery_recv(a),
            EeWonLanCall::Accept => self.handle_accept(a),
            EeWonLanCall::MyClient => return self.get(Op::LanMyClient),
            EeWonLanCall::ClientList => return self.owned.as_ref().map_or(0, |o| o.clients()),
            EeWonLanCall::AddPending => {
                self.on(Op::LanAddPending, a);
            }
            EeWonLanCall::PeerAuthDone => {
                let socket = self.on(Op::LanPeerAuthDone, a) as *mut c_void;
                if !socket.is_null() {
                    self.on(Op::LanAddPending, socket);
                }
            }
        }
        0
    }
}

/// A received message: its C++ ByteBuffer (none when NULL) over the bytes taken from it.
fn received(buffer: isize, bytes: &[u8]) -> Msg {
    if buffer == 0 {
        Msg { buffer: null_mut(), data: std::ptr::null(), length: 0 }
    } else {
        Msg { buffer: buffer as *mut c_void, data: non_null(bytes), length: bytes.len() }
    }
}

/// A message over Rust bytes that is present even when empty.
fn built_or_empty(bytes: &[u8]) -> Msg {
    Msg { buffer: null_mut(), data: non_null(bytes), length: bytes.len() }
}

fn non_null(bytes: &[u8]) -> *const u8 {
    static EMPTY: u8 = 0;
    if bytes.is_empty() {
        &EMPTY
    } else {
        bytes.as_ptr()
    }
}

/// A message's bytes.
///
/// # Safety
/// `m.data` holds `m.length` bytes (or is NULL).
unsafe fn message_bytes<'a>(m: &Msg) -> &'a [u8] {
    if m.data.is_null() || m.length == 0 {
        &[]
    } else {
        // SAFETY: the contract
        unsafe { std::slice::from_raw_parts(m.data, m.length) }
    }
}

impl Drop for EeWonLan {
    fn drop(&mut self) {
        if let Some(o) = &self.owned {
            o.free(&self.host);
        }
    }
}

#[cfg(test)]
#[path = "lanobj_tests.rs"]
mod tests;
