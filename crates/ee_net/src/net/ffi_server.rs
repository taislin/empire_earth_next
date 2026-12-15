//! Safe handle-table API of `NESynchronousServer` whole in Rust (`server.rs`).

use ee_base::lle_enums::ESError;
use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};
use std::sync::{Arc, Mutex};

use crate::net::ffi::{EeNetMmHostFn, EeNetMmOp, EeNetQHostFn, MessageIo, QFfiHost};
use crate::net::ffi_comms::{comms_of, EeNetComms};
use crate::net::ffi_protocol::*;
use crate::net::native;
use crate::net::qhost::*;
use crate::net::server::{Server, ServerArgs, ServerHost};

/// The messages' flags the server reads
#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EeNetSvMsgFlag {
    CanSendWhilePaused = 0,
    IsAvailableToSend = 1,
}

/// The server's calls out; a, b, c, d as each op says, the answer as isize.
#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EeNetSvOp {
    /// events, their count, a timeout -> TSEvent::WaitAny (the index, kTSWaitTimeout, kTSWaitFailed)
    WaitAny = 0,
    /// a thread: SetPriority(PLAT_PRIORITY_TIME_CRITICAL)
    ThreadPriority = 1,
    /// ms: PlatSleep
    Sleep = 2,
    /// -> gPlatSimMode
    SimMode = 3,
    /// -> NEProtocol::GetCount()
    ProtocolCount = 6,
    /// an NEProtocol** -> NEProtocol::GetProtocol(0, out)
    ProtocolGet = 7,
    /// protocol, the three events (input, xfer input, xfer accept), an NEServer**, allow -> Publish's result
    Publish = 8,
    /// protocol, server, allow: AllowNewConnections
    AllowNewConnections = 9,
    /// protocol, server: AcceptForXfer
    AcceptForXfer = 10,
    /// protocol, start -> SearchForGame
    SearchForGame = 11,
    /// server, slot, data, size -> SendTo
    ServerSendTo = 12,
    /// server, a 0x200-byte buffer, a uint32_t* size, a uint32_t* index -> ReceiveFrom
    ServerReceiveFrom = 13,
    /// server: Close()
    ServerClose = 14,
    /// a message -> GetType()
    MsgType = 15,
    /// a message, a slot: SetOriginatingSlot
    MsgSetOriginatingSlot = 16,
    /// a message -> GetCanSendWhilePaused()
    MsgCanSendWhilePaused = 17,
    /// an engine message, a member (NEMRecord's numbering) -> its value (the players' inputs: their count)
    MsgGet = 18,
    /// a tick, an input -> AddPlayerInput
    MsgAddInput = 21,
    /// a message, an id: SetSendToAllAndWaitMessageID
    MsgSetS2awId = 22,
    /// slot, booted, exiting: BootPlayer
    BootPlayer = 25,
    /// -> ServerSlot28()
    ServerSlot28 = 26,
    /// -> IsMigrating()
    IsMigrating = 27,
    /// BeforeRemovingPlayers()
    BeforeRemovingPlayers = 28,
    /// HandleReconnectWaitTimedOut()
    HandleReconnectWaitTimedOut = 29,
    /// a player -> GetPlayerSendToSlot
    PlayerSendToSlot = 30,
    /// a message -> FilterPlayerInput
    FilterPlayerInput = 31,
    /// a message: PrepareLocalInput
    PrepareLocalInput = 32,
    /// a player -> IsPlayerPresent
    IsPlayerPresent = 33,
    /// a message: ProcessSystemMessage
    ProcessSystemMessage = 35,
    /// a message -> GetOriginatingSlot()
    MsgSlot = 37,
    /// a message, a slot: SetForSpecificSlot
    MsgSetForSpecificSlot = 38,
    /// a message -> GetIsAvailableToSend()
    MsgIsAvailableToSend = 39,
    /// TEST ONLY: the server's physics tick -> the fixture's `commhold` tick the communications ticks stop at (0:
    /// none; always 0 in a production game)
    TestPhysicsTickHold = 40,
}

/// The fields the accessors read (`ee_net_sv_get`)
#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EeNetSvGet {
    CurrentCommunicationsTick = 0,
    CurrentPhysicsTick = 1,
    GameState = 2,
    GameWasPublished = 3,
    LastCtMessageId = 4,
    MaxPlayers = 5,
    NumberOfPlayers = 6,
    ProcessingSendToAllAndWait = 7,
    PTsPerCt = 8,
    RestartCt = 9,
    SendInterval = 10,
    IsOos = 11,
    PTsPerSecond = 12,
    NextChecksumCt = 13,
    ReconnectCount = 14,
    LowestReconnectCt = 15,
    WaitForReconnectsTime = 16,
    Ping = 17,
    Protocol = 18,
    TempOutOfSynchPTs = 19,
}

/// The fields the accessors write (`ee_net_sv_set`)
#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EeNetSvSet {
    CurrentCommunicationsTick = 0,
    CurrentPhysicsTick = 1,
    GameState = 2,
    LastCtMessageId = 3,
    RestartCt = 4,
    TempOutOfSynchPTs = 5,
    Ping = 6,
}

/// The events the inline members set (`ee_net_sv_set_event`)
#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EeNetSvEvent {
    StartGame = 0,
    StopGame = 1,
    ResumeMigratedGame = 2,
    ForceNextCt = 3,
}

/// Server callbacks. The slot list belongs to the tuner for the duration of the call.
#[derive(Clone, Copy)]
pub struct ServerCallbacks {
    pub call: fn(ctx: usize, op: EeNetSvOp, a: usize, b: usize, c: usize, d: usize) -> isize,
    pub report_laggers: fn(ctx: usize, slots: &[u8], warning: bool),
}

/// The constructor's arguments (NESynchronousServer's).
pub struct EeNetSvArgs {
    pub max_players: u8,
    pub default_send_interval: u32,
    pub pts_per_ct: u8,
    pub max_pts_per_second: u32,
    pub min_pts_per_second: u32,
    pub cost_factor: f32,
    pub max_send_interval: u32,
    pub send_interval_increment: u32,
    pub send_interval_decrement: u32,
    pub current_communications_tick: u32,
    pub current_physics_tick: u32,
    pub allow_new_connections: bool,
    pub tcp: bool,
    pub name: Vec<u8>,
    pub announce: bool,
    pub network_adapter: u32,
}

/// The service the game publishes and searches for
const SERVICE: &[u8] = b"EEService";
/// `kMessageXferMessage` (NEMessage.h)
const MSG_XFER_MESSAGE: u8 = 0x10;

/// The server's own protocol state (with `tcp`): the constructor's publish arguments, the protocol and published
/// server it got.
struct SvTcp {
    name: Vec<u8>,
    announce: bool,
    adapter: u32,
    protocol: AtomicUsize,
    server: AtomicUsize,
}

impl SvTcp {
    fn p(&self) -> usize {
        self.protocol.load(SeqCst)
    }
}

pub struct SvFfiHost {
    ctx: usize,
    callbacks: ServerCallbacks,
    mm: EeNetMmHostFn,
    q: QFfiHost,
    tcp: Option<SvTcp>,
}

impl SvFfiHost {
    fn mm_tcp(&self, t: &SvTcp, op: EeNetMmOp, a: usize, b: usize, _c: usize, _d: usize) -> Option<isize> {
        let server = t.server.load(SeqCst);
        match op {
            EeNetMmOp::MsgSendTo => {
                let mut data = self.msg_export_bytes(b);
                let r = ee_net_pr_send_to(t.p(), server, false, a as u32, &mut data);
                Some(r as u32 as isize)
            }
            EeNetMmOp::ResetClientConnection => {
                ee_net_pr_reset(t.p(), server, false, a as u32);
                Some(0)
            }
            EeNetMmOp::MsgTick => Some(self.msg_get(a, 0) as isize),
            _ => None,
        }
    }
    fn call(&self, op: EeNetSvOp, a: usize, b: usize, c: usize, d: usize) -> isize {
        (self.callbacks.call)(self.ctx, op, a, b, c, d)
    }
}

impl QHost for SvFfiHost {
    fn time(&self) -> u32 {
        self.q.time()
    }
    fn verify(&self, unit: u32, line: u32) {
        self.q.verify(unit, line)
    }
    fn fpu_start(&self) {
        self.q.fpu_start()
    }
    fn fpu_check(&self) {
        self.q.fpu_check()
    }
    fn event_new(&self) -> Ev {
        self.q.event_new()
    }
    fn event_free(&self, e: Ev) {
        self.q.event_free(e)
    }
    fn event_set(&self, e: Ev) {
        self.q.event_set(e)
    }
    fn event_clear(&self, e: Ev) {
        self.q.event_clear(e)
    }
    fn event_wait(&self, e: Ev, timeout: u32) -> i32 {
        self.q.event_wait(e, timeout)
    }
    fn thread_new(&self, kind: u32, obj: usize, out: &mut Thr) -> i32 {
        self.q.thread_new(kind, obj, out)
    }
    fn thread_name(&self, t: Thr, name: &str) {
        self.q.thread_name(t, name)
    }
    fn thread_free(&self, t: Thr) {
        self.q.thread_free(t)
    }
    fn msg_reference(&self, m: Msg) {
        self.q.msg_reference(m)
    }
    fn msg_dereference(&self, m: Msg) {
        self.q.msg_dereference(m)
    }
    fn msg_export_size(&self, m: Msg) -> u32 {
        self.q.msg_export_size(m)
    }
    fn msg_export(&self, m: Msg, buf: &mut [u8]) -> u32 {
        self.q.msg_export(m, buf)
    }
    fn msg_from_bytes(&self, data: Option<&[u8]>) -> Msg {
        self.q.msg_from_bytes(data)
    }
    fn deliver(&self, kind: u32, m: Msg) -> i32 {
        self.q.deliver(kind, m)
    }
    fn file_create(&self, f: FileH) -> i32 {
        self.q.file_create(f)
    }
    fn file_delete(&self, f: FileH) -> i32 {
        self.q.file_delete(f)
    }
    fn file_open(&self, f: FileH, access: u32) -> i32 {
        self.q.file_open(f, access)
    }
    fn file_close(&self, f: FileH) {
        self.q.file_close(f)
    }
    fn file_write(&self, f: FileH, data: &[u8]) -> i32 {
        self.q.file_write(f, data)
    }
    fn file_write_u32(&self, f: FileH, value: u32) -> i32 {
        self.q.file_write_u32(f, value)
    }
    fn file_read_u32(&self, f: FileH, value: &mut u32) -> i32 {
        self.q.file_read_u32(f, value)
    }
    fn file_read(&self, f: FileH, buf: &mut [u8]) -> i32 {
        self.q.file_read(f, buf)
    }
}

impl ServerHost for SvFfiHost {
    fn wait_any(&self, events: &[Ev], timeout: u32) -> i32 {
        if self.tcp.is_some() {
            return native::wait_any(events, timeout);
        }
        self.call(EeNetSvOp::WaitAny, events.as_ptr() as usize, events.len(), timeout as usize, 0) as i32
    }
    fn real_time(&self) -> u32 {
        if self.tcp.is_some() {
            return native::real_time();
        }
        self.time()
    }
    fn wait_any_real(&self, events: &[Ev], timeout: u32) -> i32 {
        if self.tcp.is_some() {
            return native::wait_any_real(events, timeout);
        }
        self.wait_any(events, timeout)
    }
    fn thread_priority(&self, t: Thr) {
        if self.tcp.is_some() {
            return native::thread_priority(t);
        }
        self.call(EeNetSvOp::ThreadPriority, t, 0, 0, 0);
    }
    fn sleep(&self, ms: u32) {
        if self.tcp.is_some() {
            return native::sleep(ms);
        }
        self.call(EeNetSvOp::Sleep, ms as usize, 0, 0, 0);
    }
    fn sleep_real(&self, ms: u32) {
        if self.tcp.is_some() {
            return native::sleep_real(ms);
        }
        self.sleep(ms);
    }
    fn sim_mode(&self) -> bool {
        if self.tcp.is_some() {
            return ee_base::plat_core::sim::gPlatSimMode.get() != 0;
        }
        self.call(EeNetSvOp::SimMode, 0, 0, 0, 0) != 0
    }
    fn mm(&self, op: EeNetMmOp, a: usize, b: usize, c: usize, d: usize) -> isize {
        if let Some(t) = &self.tcp {
            if let Some(r) = self.mm_tcp(t, op, a, b, c, d) {
                return r;
            }
        }
        (self.mm)(self.ctx, op, a, b, c, d)
    }
    fn mm_xfer_send(&self, slot: u8, status: u8, data: &[u8]) -> bool {
        if let Some(t) = &self.tcp {
            let server = t.server.load(SeqCst);
            let x = self.msg_new(MSG_XFER_MESSAGE, &[status as u32, data.len() as u32]);
            if !data.is_empty() {
                (self.q.io.set_transfer_data)(x, data);
            }
            let mut exported = self.msg_export_bytes(x);
            self.msg_dereference(x);
            let r = ee_net_pr_send_to(t.p(), server, true, slot as u32, &mut exported);
            return r == 0;
        }
        (self.mm)(self.ctx, EeNetMmOp::XferSend, slot as usize, status as usize, data.as_ptr() as usize, data.len())
            != 0
    }
    fn mm_file_read(&self, f: usize, buf: &mut [u8; 0x400]) -> Option<u32> {
        let (status, count) = (self.q.io.file_read)(f, buf);
        (status == 0).then_some(count)
    }
    fn mm_file_name(&self, f: usize) -> Vec<u8> {
        let mut name = (self.q.io.file_name)(f);
        name.truncate(512);
        name
    }
    fn protocol_count(&self) -> u32 {
        if self.tcp.is_some() {
            return ee_net_pr_count();
        }
        self.call(EeNetSvOp::ProtocolCount, 0, 0, 0, 0) as u32
    }
    fn protocol_get(&self, out: &mut usize) -> i32 {
        if let Some(t) = &self.tcp {
            let r = ee_net_pr_get(0, out);
            t.protocol.store(*out, SeqCst);
            return r;
        }
        self.call(EeNetSvOp::ProtocolGet, out as *mut usize as usize, 0, 0, 0) as i32
    }
    fn publish(&self, protocol: usize, events: &[Ev; 3], server: &mut usize, allow: bool) -> i32 {
        if let Some(t) = &self.tcp {
            let r = ee_net_pr_publish(protocol, SERVICE, &t.name, 2, *events, server, allow, t.announce, t.adapter);
            t.server.store(*server, SeqCst);
            return r;
        }
        let e = events.as_ptr() as usize;
        self.call(EeNetSvOp::Publish, protocol, e, server as *mut usize as usize, allow as usize) as i32
    }
    fn allow_new_connections(&self, protocol: usize, server: usize, allow: bool) {
        if self.tcp.is_some() {
            ee_net_pr_allow_new_connections(protocol, server, allow);
            return;
        }
        self.call(EeNetSvOp::AllowNewConnections, protocol, server, allow as usize, 0);
    }
    fn accept_for_xfer(&self, protocol: usize, server: usize) {
        if self.tcp.is_some() {
            let mut connection = 0;
            ee_net_pr_accept(protocol, server, true, &mut connection);
            return;
        }
        self.call(EeNetSvOp::AcceptForXfer, protocol, server, 0, 0);
    }
    fn search_for_game(&self, protocol: usize, start: bool) -> i32 {
        if self.tcp.is_some() {
            return ee_net_pr_search_for_game(protocol, SERVICE, start);
        }
        self.call(EeNetSvOp::SearchForGame, protocol, start as usize, 0, 0) as i32
    }
    fn server_send_to(&self, server: usize, slot: u8, data: &mut [u8]) -> i32 {
        if let Some(t) = &self.tcp {
            return ee_net_pr_send_to(t.p(), server, false, slot as u32, data);
        }
        self.call(EeNetSvOp::ServerSendTo, server, slot as usize, data.as_mut_ptr() as usize, data.len()) as i32
    }
    fn server_receive_from(&self, server: usize, buf: &mut [u8], size: &mut u32, index: &mut u32) -> i32 {
        if let Some(t) = &self.tcp {
            let n = 0x200.min(buf.len());
            return ee_net_pr_receive_from(t.p(), server, &mut buf[..n], size, index);
        }
        let (b, s, i) = (buf.as_mut_ptr() as usize, size as *mut u32 as usize, index as *mut u32 as usize);
        self.call(EeNetSvOp::ServerReceiveFrom, server, b, s, i) as i32
    }
    fn server_close(&self, server: usize) {
        if let Some(t) = &self.tcp {
            ee_net_pr_close(t.p(), server, true);
            return;
        }
        self.call(EeNetSvOp::ServerClose, server, 0, 0, 0);
    }
    fn msg_type(&self, m: Msg) -> u8 {
        self.call(EeNetSvOp::MsgType, m, 0, 0, 0) as u8
    }
    fn msg_set_slot(&self, m: Msg, originating: bool, slot: u8) {
        let op = if originating { EeNetSvOp::MsgSetOriginatingSlot } else { EeNetSvOp::MsgSetForSpecificSlot };
        self.call(op, m, slot as usize, 0, 0);
    }
    fn msg_flag(&self, m: Msg, f: crate::net::server::MsgFlag) -> bool {
        let op = match f {
            EeNetSvMsgFlag::CanSendWhilePaused => EeNetSvOp::MsgCanSendWhilePaused,
            EeNetSvMsgFlag::IsAvailableToSend => EeNetSvOp::MsgIsAvailableToSend,
        };
        self.call(op, m, 0, 0, 0) != 0
    }
    fn msg_slot(&self, m: Msg) -> u8 {
        self.call(EeNetSvOp::MsgSlot, m, 0, 0, 0) as u8
    }
    fn msg_get(&self, m: Msg, i: u32) -> u32 {
        self.call(EeNetSvOp::MsgGet, m, i as usize, 0, 0) as u32
    }
    fn msg_new(&self, message_type: u8, values: &[u32]) -> Msg {
        (self.q.io.make_fixed)(message_type, values)
    }
    fn msg_tick_response_input(&self, m: Msg, i: u32, out: &mut Msg) -> i32 {
        (self.q.io.player_input)(m, i, out)
    }
    fn msg_add_input(&self, tick: Msg, input: Msg) -> i32 {
        self.call(EeNetSvOp::MsgAddInput, tick, input, 0, 0) as i32
    }
    fn msg_set_s2aw_id(&self, m: Msg, id: u32) {
        self.call(EeNetSvOp::MsgSetS2awId, m, id as usize, 0, 0);
    }
    fn msg_export_bytes(&self, m: Msg) -> Vec<u8> {
        (self.q.io.export)(m)
    }
    fn boot_player(&self, slot: u8, was_booted: bool, game_is_exiting: bool) {
        self.call(EeNetSvOp::BootPlayer, slot as usize, was_booted as usize, game_is_exiting as usize, 0);
    }
    fn server_slot28(&self) -> bool {
        self.call(EeNetSvOp::ServerSlot28, 0, 0, 0, 0) != 0
    }
    fn test_physics_tick_hold(&self, pt: u32) -> Option<u32> {
        // 0: no hold (every host's answer to an op it does not know)
        u32::try_from(self.call(EeNetSvOp::TestPhysicsTickHold, pt as usize, 0, 0, 0)).ok().filter(|&at| at != 0)
    }
    fn is_migrating(&self) -> bool {
        self.call(EeNetSvOp::IsMigrating, 0, 0, 0, 0) != 0
    }
    fn before_removing_players(&self) {
        self.call(EeNetSvOp::BeforeRemovingPlayers, 0, 0, 0, 0);
    }
    fn handle_reconnect_wait_timed_out(&self) {
        self.call(EeNetSvOp::HandleReconnectWaitTimedOut, 0, 0, 0, 0);
    }
    fn player_send_to_slot(&self, player: u8) -> u8 {
        self.call(EeNetSvOp::PlayerSendToSlot, player as usize, 0, 0, 0) as u8
    }
    fn filter_player_input(&self, m: Msg) -> bool {
        self.call(EeNetSvOp::FilterPlayerInput, m, 0, 0, 0) != 0
    }
    fn prepare_local_input(&self, m: Msg) {
        self.call(EeNetSvOp::PrepareLocalInput, m, 0, 0, 0);
    }
    fn is_player_present(&self, player: u8) -> bool {
        self.call(EeNetSvOp::IsPlayerPresent, player as usize, 0, 0, 0) != 0
    }
    fn report_laggers(&self, slots: &[u8], warning: bool) {
        (self.callbacks.report_laggers)(self.ctx, slots, warning);
    }
    fn process_system_message(&self, m: Msg) {
        self.call(EeNetSvOp::ProcessSystemMessage, m, 0, 0, 0);
    }
}

/// Opaque handle to `NESynchronousServer` (1-based; 0 is null).
pub type EeNetServer = usize;

static SERVER_TABLE: Mutex<Vec<Option<Arc<Server<SvFfiHost>>>>> = Mutex::new(Vec::new());

fn alloc_server(s: Arc<Server<SvFfiHost>>) -> EeNetServer {
    let mut t = SERVER_TABLE.lock().unwrap_or_else(|e| e.into_inner());
    let h = if let Some(i) = t.iter().position(Option::is_none) {
        t[i] = Some(s.clone());
        i + 1
    } else {
        t.push(Some(s.clone()));
        t.len()
    };
    s.set_handle(h);
    h
}

/// Bind to this exact transport. A reused numeric slot must never receive
/// local input intended for a previous communications session.
pub fn downgrade(handle: EeNetServer) -> std::sync::Weak<Server<SvFfiHost>> {
    sv(handle).as_ref().map(Arc::downgrade).unwrap_or_default()
}

fn sv(s: EeNetServer) -> Option<Arc<Server<SvFfiHost>>> {
    let idx = s.checked_sub(1)?;
    SERVER_TABLE.lock().unwrap_or_else(|e| e.into_inner()).get(idx).and_then(|slot| slot.clone())
}

/// `NESynchronousServer`'s constructor as the game calls it.
#[allow(clippy::too_many_arguments)]
pub fn ee_net_sv_new_game(
    ctx: usize,
    host: ServerCallbacks,
    mmhost: EeNetMmHostFn,
    qhost: EeNetQHostFn,
    io: MessageIo,
    comms: EeNetComms,
    max_players: u8,
    default_send_interval: u32,
    pts_per_ct: u8,
    max_pts_per_second: u32,
    min_pts_per_second: u32,
    cost_factor: f32,
    max_send_interval: u32,
    send_interval_increment: u32,
    send_interval_decrement: u32,
    current_communications_tick: u32,
    current_physics_tick: u32,
    name: &[u8],
    allow_new_connections: bool,
    announce: bool,
    network_adapter: u32,
) -> EeNetServer {
    let args = EeNetSvArgs {
        max_players,
        default_send_interval,
        pts_per_ct,
        max_pts_per_second,
        min_pts_per_second,
        cost_factor,
        max_send_interval,
        send_interval_increment,
        send_interval_decrement,
        current_communications_tick,
        current_physics_tick,
        allow_new_connections,
        tcp: true,
        name: name.to_vec(),
        announce,
        network_adapter,
    };
    ee_net_sv_new(ctx, host, mmhost, qhost, io, &args, comms)
}

/// The constructor (published or not: `ee_net_sv_get(s, GameWasPublished)`).
#[allow(clippy::too_many_arguments)]
pub fn ee_net_sv_new(
    ctx: usize,
    host: ServerCallbacks,
    mmhost: EeNetMmHostFn,
    qhost: EeNetQHostFn,
    io: MessageIo,
    a: &EeNetSvArgs,
    comms: EeNetComms,
) -> EeNetServer {
    let tcp = a.tcp.then(|| SvTcp {
        name: a.name.clone(),
        announce: a.announce,
        adapter: a.network_adapter,
        protocol: AtomicUsize::new(0),
        server: AtomicUsize::new(0),
    });
    let q = QFfiHost { ctx, f: qhost, io, native: a.tcp };
    let h = SvFfiHost { ctx, callbacks: host, mm: mmhost, q, tcp };
    let sa = ServerArgs {
        max_players: a.max_players,
        default_send_interval: a.default_send_interval,
        pts_per_ct: a.pts_per_ct,
        max_pts_per_second: a.max_pts_per_second,
        min_pts_per_second: a.min_pts_per_second,
        cost_factor: a.cost_factor,
        max_send_interval: a.max_send_interval,
        send_interval_increment: a.send_interval_increment,
        send_interval_decrement: a.send_interval_decrement,
        current_communications_tick: a.current_communications_tick,
        current_physics_tick: a.current_physics_tick,
        allow_new_connections: a.allow_new_connections,
    };
    alloc_server(Server::new(h, comms_of(comms), sa))
}

/// The destructor's work, then the object freed.
pub fn ee_net_sv_free(s: EeNetServer) {
    let taken = s
        .checked_sub(1)
        .and_then(|idx| SERVER_TABLE.lock().unwrap_or_else(|e| e.into_inner()).get_mut(idx).and_then(Option::take));
    if let Some(srv) = taken {
        srv.release();
    }
}

pub fn sv_main_thread(s: EeNetServer) -> u32 {
    sv(s).map_or(0, |srv| srv.main_thread())
}
pub fn sv_send_thread(s: EeNetServer) -> u32 {
    sv(s).map_or(0, |srv| srv.send_thread())
}
pub fn sv_xfer_thread(s: EeNetServer) -> u32 {
    sv(s).map_or(0, |srv| srv.xfer_thread())
}
pub fn sv_playback_thread(s: EeNetServer) -> u32 {
    sv(s).map_or(0, |srv| srv.playback_thread())
}

pub fn ee_net_sv_start_threads(s: EeNetServer) {
    if let Some(srv) = sv(s) {
        srv.start_threads(s);
    }
}
pub fn ee_net_sv_stop_threads(s: EeNetServer) {
    if let Some(srv) = sv(s) {
        srv.stop_threads();
    }
}
pub fn ee_net_sv_get(s: EeNetServer, field: EeNetSvGet) -> u32 {
    sv(s).map_or(0, |srv| srv.field(field))
}
pub fn ee_net_sv_set(s: EeNetServer, field: EeNetSvSet, value: u32) {
    if let Some(srv) = sv(s) {
        srv.set_field(field, value);
    }
}
pub fn ee_net_sv_protocol(s: EeNetServer) -> usize {
    sv(s).map_or(0, |srv| srv.protocol())
}
pub fn ee_net_sv_server(s: EeNetServer) -> usize {
    sv(s).map_or(0, |srv| srv.server())
}
pub fn ee_net_sv_set_event(s: EeNetServer, which: EeNetSvEvent) {
    if let Some(srv) = sv(s) {
        srv.set_event(which);
    }
}
pub fn ee_net_sv_allow_new_players(s: EeNetServer, allow: bool) {
    if let Some(srv) = sv(s) {
        srv.allow_new_players(allow);
    }
}
pub fn ee_net_sv_clear_send_to_slot_array(s: EeNetServer) {
    if let Some(srv) = sv(s) {
        srv.clear_send_to_slot_array();
    }
}
pub fn ee_net_sv_set_send_to_slot_for_player(s: EeNetServer, player: u8, slot: u8) {
    if let Some(srv) = sv(s) {
        srv.set_send_to_slot_for_player(player, slot);
    }
}
pub fn ee_net_sv_send_to_slot_for_player(s: EeNetServer, player: u8) -> u8 {
    sv(s).map_or(0, |srv| srv.send_to_slot_for_player(player))
}
pub fn ee_net_sv_set_send_interval(s: EeNetServer, interval: u32) {
    if let Some(srv) = sv(s) {
        srv.set_send_interval(interval);
    }
}
pub fn ee_net_sv_start_waiting_for_reconnects(s: EeNetServer, time: u32) {
    if let Some(srv) = sv(s) {
        srv.start_waiting_for_reconnects(time);
    }
}
pub fn ee_net_sv_lock_send_communications_tick(s: EeNetServer) {
    if let Some(srv) = sv(s) {
        srv.lock_send_communications_tick();
    }
}
pub fn ee_net_sv_unlock_send_communications_tick(s: EeNetServer) {
    if let Some(srv) = sv(s) {
        srv.unlock_send_communications_tick();
    }
}
pub fn ee_net_sv_sim_communications_tick(s: EeNetServer) {
    if let Some(srv) = sv(s) {
        srv.sim_communications_tick();
    }
}
pub fn ee_net_sv_record_playback_mode(s: EeNetServer) -> u8 {
    sv(s).map_or(1, |srv| srv.record_playback_mode())
}
pub fn ee_net_sv_abort_xfer(s: EeNetServer, id: u32) {
    if let Some(srv) = sv(s) {
        srv.abort_xfer(id);
    }
}
pub fn ee_net_sv_broadcast_message(s: EeNetServer, msg: usize) -> i32 {
    sv(s).map_or(0, |srv| srv.broadcast_message(msg))
}
pub fn ee_net_sv_message_manager_current_number(s: EeNetServer) -> u32 {
    sv(s).map_or(0, |srv| srv.mm().current_number())
}
pub fn ee_net_sv_set_message_manager_lowest_cts(s: EeNetServer, ct: u32) {
    if let Some(srv) = sv(s) {
        srv.mm().set_lowest_cts(ct);
    }
}
pub fn ee_net_sv_log_checksum_response(s: EeNetServer, tick: u32, checksum: u32, slot: u8) {
    if let Some(srv) = sv(s) {
        srv.log_checksum_response(tick, checksum, slot);
    }
}
pub fn ee_net_sv_log_response(s: EeNetServer, msg: usize) -> i32 {
    if let Some(srv) = sv(s) {
        srv.log_response(msg);
    }
    0
}
pub fn ee_net_sv_pause_game(s: EeNetServer, pause: bool) {
    if let Some(srv) = sv(s) {
        srv.pause_game(pause);
    }
}
pub fn ee_net_sv_process_local_user_input(s: EeNetServer, msg: usize, player: u8) -> i32 {
    sv(s).map_or(0, |srv| srv.process_local_user_input(msg, player))
}
pub fn ee_net_sv_register_slot(s: EeNetServer, slot: u8) {
    if let Some(srv) = sv(s) {
        srv.register_slot(slot);
    }
}
pub fn ee_net_sv_unregister_slot(s: EeNetServer, slot: u8) {
    if let Some(srv) = sv(s) {
        srv.unregister_slot(slot);
    }
}
pub fn ee_net_sv_remove_player_from_game_in_progress(
    s: EeNetServer,
    slot: u8,
    was_booted: bool,
    is_oos: bool,
    game_is_exiting: bool,
) {
    if let Some(srv) = sv(s) {
        srv.remove_player_from_game_in_progress(slot, was_booted, is_oos, game_is_exiting);
    }
}
pub fn ee_net_sv_search_for_game(s: EeNetServer, start: bool) -> i32 {
    sv(s).map_or(0, |srv| srv.search_for_game(start))
}
pub fn ee_net_sv_send_message_to(s: EeNetServer, slot: u8, msg: usize, guaranteed: bool) -> u32 {
    sv(s).map_or(0, |srv| srv.send_message_to(slot, msg, guaranteed))
}
pub fn ee_net_sv_send_message_to_all(s: EeNetServer, msg: usize, guaranteed: bool) -> u32 {
    sv(s).map_or(0, |srv| srv.send_message_to_all(msg, guaranteed))
}
pub fn ee_net_sv_send_to_all_and_wait(s: EeNetServer, msg: usize, timeout: u32, retries: u32) -> i32 {
    sv(s).map_or(0, |srv| srv.send_to_all_and_wait(msg, timeout, retries))
}
/// Queue the producer's reference, or drop it if the server has already closed.
pub fn enqueue_owned(s: EeNetServer, message: crate::net::server::OwnedMessage, timeout: u32, retries: u32) {
    if let Some(server) = sv(s) {
        server.enqueue_owned(message, timeout, retries);
    }
}
pub fn ee_net_sv_tune_server(s: EeNetServer) -> bool {
    sv(s).is_some_and(|srv| srv.tune_server())
}
pub fn ee_net_sv_xfer_file_to_client(s: EeNetServer, spec: usize, user_data: u32, slot: u8, id: &mut u32) -> i32 {
    let Some(srv) = sv(s) else {
        return ESError::kErrorNotFound as i32;
    };
    let mut x = 0;
    if !srv.xfer_file_to_client(spec, user_data, slot, &mut x) {
        return ESError::kErrorNotFound as i32;
    }
    *id = x;
    ESError::kErrorOK as i32
}
pub fn ee_net_sv_queue_lengths(s: EeNetServer) -> (u32, u32) {
    sv(s).map_or((0, 0), |srv| {
        let (i, w) = srv.queue_lengths();
        (i as u32, w as u32)
    })
}
