//! Safe handle-table API of the lock-step client (`client.rs`, `NESynchronousClient` whole in Rust).

use std::sync::atomic::{AtomicUsize, Ordering::SeqCst};
use std::sync::{Arc, Mutex};

use crate::net::client::*;
use crate::net::ffi::{EeNetQHostFn, QFfiHost};
use crate::net::ffi_comms::{comms_of, EeNetComms};
use crate::net::ffi_protocol::*;
use crate::net::ffi_server::EeNetMsgExportFn;
use crate::net::native;
use crate::net::qhost::{Ev, FileH, Msg, QHost, Thr};

/// The client's calls out besides the queues' (`client::ClientHost`); a, b, c, d as each op says, the answer as
/// isize.
#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EeNetClOp {
    WaitAny = 0,
    ThreadPriority = 1,
    ProtocolCount = 4,
    ProtocolGet = 5,
    Connect = 6,
    ConnectForXfer = 7,
    ConnClose = 8,
    ConnReceive = 9,
    ConnSend = 10,
    DetectedGameCount = 11,
    DetectedGame = 12,
    SearchForGame = 13,
    XferReceive = 14,
    XferExportSize = 15,
    MsgType = 16,
    MsgCountsTowardsThrottle = 17,
    MsgSetOriginatingSlot = 18,
    MsgS2awId = 19,
    MsgGet = 20,
    MsgNew = 21,
    MsgAddInput = 22,
    MsgExportNew = 23,
    BytesFree = 24,
    FsWrite = 25,
    FsClose = 26,
    FsDelete = 27,
    FsFree = 28,
    CreateXferFile = 29,
    IsPlaybackRecordingSession = 30,
    ConnectTimeout = 31,
    ClientSlot = 32,
    IgnoreConnectionTimeout = 33,
    SetConnectionState = 34,
    HandleMessage = 35,
    HandleUserInput = 36,
    HandleConnectionLost = 37,
    HandleStartGame = 38,
    HandleStopGame = 39,
    HandleConnectionTimeoutWarning = 40,
    ProcessLocalUserInput = 41,
    MsgImport = 42,
    MsgCanSendWhilePaused = 43,
    MsgIsAvailableToSend = 44,
    MsgSetForSpecificSlot = 45,
}

/// A message's virtual flags
#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EeNetClMsgFlag {
    CountsTowardsPlayerInputThrottle = 0,
    CanSendWhilePaused = 1,
    IsAvailableToSend = 2,
}

pub type EeNetClHostFn = fn(ctx: usize, op: EeNetClOp, a: usize, b: usize, c: usize, d: usize) -> isize;
pub type EeNetXferHeadFn = fn(msg: usize) -> (u32, u32);

/// The service the game searches for
const SERVICE: &[u8] = b"EEService";

pub struct ClFfiHost {
    ctx: usize,
    f: EeNetClHostFn,
    export: EeNetMsgExportFn,
    xfer_head: EeNetXferHeadFn,
    q: QFfiHost,
    tcp: Option<AtomicUsize>,
}

impl ClFfiHost {
    fn p(&self) -> Option<usize> {
        self.tcp.as_ref().map(|p| p.load(SeqCst))
    }
    fn call(&self, op: EeNetClOp, a: usize, b: usize, c: usize, d: usize) -> isize {
        (self.f)(self.ctx, op, a, b, c, d)
    }
}

impl QHost for ClFfiHost {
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

impl ClientHost for ClFfiHost {
    fn wait_any(&self, events: &[Ev], timeout: u32) -> i32 {
        if self.tcp.is_some() {
            return native::wait_any(events, timeout);
        }
        self.call(EeNetClOp::WaitAny, events.as_ptr() as usize, events.len(), timeout as usize, 0) as i32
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
        self.call(EeNetClOp::ThreadPriority, t, 0, 0, 0);
    }
    fn protocol_count(&self) -> u32 {
        if self.tcp.is_some() {
            return ee_net_pr_count();
        }
        self.call(EeNetClOp::ProtocolCount, 0, 0, 0, 0) as u32
    }
    fn protocol_get(&self, out: &mut usize) -> i32 {
        if let Some(slot) = &self.tcp {
            let r = ee_net_pr_get(0, out);
            slot.store(*out, SeqCst);
            return r;
        }
        self.call(EeNetClOp::ProtocolGet, out as *mut usize as usize, 0, 0, 0) as i32
    }
    fn connect(&self, name: &[u8], host: &[u8], address: &[u8], event: Ev, out: &mut usize, timeout: u32) -> i32 {
        if let Some(p) = self.p() {
            return ee_net_pr_connect(p, name, host, address, 2, event, out, timeout);
        }
        self.call(EeNetClOp::Connect, 0, event, out as *mut usize as usize, timeout as usize) as i32
    }
    fn connect_for_xfer(&self, connection: usize, event: Ev, out: &mut usize) -> i32 {
        if let Some(p) = self.p() {
            return ee_net_pr_connect_for_xfer(p, connection, 1, event, out);
        }
        self.call(EeNetClOp::ConnectForXfer, connection, event, out as *mut usize as usize, 0) as i32
    }
    fn conn_close(&self, connection: usize) -> i32 {
        if let Some(p) = self.p() {
            return ee_net_pr_close(p, connection, false);
        }
        self.call(EeNetClOp::ConnClose, connection, 0, 0, 0) as i32
    }
    fn conn_receive(&self, connection: usize, buf: &mut [u8], length: &mut u32) -> i32 {
        if let Some(p) = self.p() {
            return ee_net_pr_receive(p, connection, buf, length);
        }
        let (p, n) = (buf.as_mut_ptr() as usize, buf.len());
        self.call(EeNetClOp::ConnReceive, connection, p, n, length as *mut u32 as usize) as i32
    }
    fn conn_send(&self, connection: usize, data: &mut [u8]) -> i32 {
        if let Some(p) = self.p() {
            return ee_net_pr_send(p, connection, data);
        }
        self.call(EeNetClOp::ConnSend, connection, data.as_mut_ptr() as usize, data.len(), 0) as i32
    }
    fn detected_game_count(&self) -> u32 {
        if let Some(p) = self.p() {
            return ee_net_pr_detected_game_count(p);
        }
        self.call(EeNetClOp::DetectedGameCount, 0, 0, 0, 0) as u32
    }
    fn detected_game(&self, index: u32) -> (i32, Option<DetectedGameInfo>) {
        if let Some(p) = self.p() {
            return ee_net_pr_detected_game(p, index);
        }
        (self.call(EeNetClOp::DetectedGame, index as usize, 0, 0, 0) as i32, None)
    }
    fn search_for_game(&self, start: bool) -> i32 {
        if let Some(p) = self.p() {
            return ee_net_pr_search_for_game(p, SERVICE, start);
        }
        self.call(EeNetClOp::SearchForGame, start as usize, 0, 0, 0) as i32
    }
    fn xfer_receive(&self, buf: &mut [u8], received: &mut u32) -> i32 {
        if let Some(p) = self.p() {
            return ee_net_pr_xfer_receive(p, buf, received);
        }
        let (p, n) = (buf.as_mut_ptr() as usize, buf.len());
        self.call(EeNetClOp::XferReceive, p, n, received as *mut u32 as usize, 0) as i32
    }
    fn xfer_export_size(&self) -> u32 {
        self.call(EeNetClOp::XferExportSize, 0, 0, 0, 0) as u32
    }
    fn msg_type(&self, m: Msg) -> u8 {
        self.call(EeNetClOp::MsgType, m, 0, 0, 0) as u8
    }
    fn msg_flag(&self, m: Msg, f: MsgFlag) -> bool {
        let op = match f {
            EeNetClMsgFlag::CountsTowardsPlayerInputThrottle => EeNetClOp::MsgCountsTowardsThrottle,
            EeNetClMsgFlag::CanSendWhilePaused => EeNetClOp::MsgCanSendWhilePaused,
            EeNetClMsgFlag::IsAvailableToSend => EeNetClOp::MsgIsAvailableToSend,
        };
        self.call(op, m, 0, 0, 0) != 0
    }
    fn msg_set_slot(&self, m: Msg, originating: bool, slot: u8) {
        let op = if originating { EeNetClOp::MsgSetOriginatingSlot } else { EeNetClOp::MsgSetForSpecificSlot };
        self.call(op, m, slot as usize, 0, 0);
    }
    fn msg_s2aw_id(&self, m: Msg, out: &mut u32) -> bool {
        self.call(EeNetClOp::MsgS2awId, m, out as *mut u32 as usize, 0, 0) != 0
    }
    fn msg_get(&self, m: Msg, i: u32) -> usize {
        self.call(EeNetClOp::MsgGet, m, i as usize, 0, 0) as usize
    }
    fn msg_new(&self, message_type: u8, values: &[u32]) -> Msg {
        let p = if values.is_empty() { 0 } else { values.as_ptr() as usize };
        self.call(EeNetClOp::MsgNew, message_type as usize, p, values.len(), 0) as Msg
    }
    fn msg_import(&self, data: &[u8]) -> Msg {
        self.call(EeNetClOp::MsgImport, data.as_ptr() as usize, 0, 0, 0) as Msg
    }
    fn msg_add_input(&self, response: Msg, input: Msg) -> i32 {
        self.call(EeNetClOp::MsgAddInput, response, input, 0, 0) as i32
    }
    fn msg_export_bytes(&self, m: Msg) -> Vec<u8> {
        (self.export)(m)
    }
    fn msg_xfer_head(&self, m: Msg, _data: usize) -> (u32, u32) {
        (self.xfer_head)(m)
    }
    fn fsfile_write(&self, f: FileH, data: usize, size: u32, written: &mut u32) -> i32 {
        self.call(EeNetClOp::FsWrite, f, data, size as usize, written as *mut u32 as usize) as i32
    }
    fn fsfile_close(&self, f: FileH) {
        self.call(EeNetClOp::FsClose, f, 0, 0, 0);
    }
    fn fsfile_delete(&self, f: FileH) {
        self.call(EeNetClOp::FsDelete, f, 0, 0, 0);
    }
    fn fsfile_free(&self, f: FileH) {
        self.call(EeNetClOp::FsFree, f, 0, 0, 0);
    }
    fn create_xfer_file(&self, name: usize, size: u32) -> FileH {
        self.call(EeNetClOp::CreateXferFile, name, size as usize, 0, 0) as FileH
    }
    fn is_playback_recording_session(&self) -> bool {
        self.call(EeNetClOp::IsPlaybackRecordingSession, 0, 0, 0, 0) != 0
    }
    fn connect_timeout(&self) -> u32 {
        self.call(EeNetClOp::ConnectTimeout, 0, 0, 0, 0) as u32
    }
    fn client_slot(&self) -> u8 {
        self.call(EeNetClOp::ClientSlot, 0, 0, 0, 0) as u8
    }
    fn ignore_connection_timeout(&self) -> bool {
        self.call(EeNetClOp::IgnoreConnectionTimeout, 0, 0, 0, 0) != 0
    }
    fn set_connection_state(&self, state: i32) {
        self.call(EeNetClOp::SetConnectionState, state as usize, 0, 0, 0);
    }
    fn handle_message(&self, m: Msg) {
        self.call(EeNetClOp::HandleMessage, m, 0, 0, 0);
    }
    fn handle_user_input(&self, m: Msg) {
        self.call(EeNetClOp::HandleUserInput, m, 0, 0, 0);
    }
    fn handle_connection_lost(&self) {
        self.call(EeNetClOp::HandleConnectionLost, 0, 0, 0, 0);
    }
    fn handle_start_game(&self, offset: u32) -> u32 {
        self.call(EeNetClOp::HandleStartGame, offset as usize, 0, 0, 0) as u32
    }
    fn handle_stop_game(&self) {
        self.call(EeNetClOp::HandleStopGame, 0, 0, 0, 0);
    }
    fn handle_connection_timeout_warning(&self, remaining: u32) {
        self.call(EeNetClOp::HandleConnectionTimeoutWarning, remaining as usize, 0, 0, 0);
    }
    fn process_local_user_input(&self, m: Msg, player: u8) -> i32 {
        self.call(EeNetClOp::ProcessLocalUserInput, m, player as usize, 0, 0) as i32
    }
    fn native(&self) -> bool {
        self.tcp.is_some()
    }
}

/// Opaque handle to `NESynchronousClient` (1-based; 0 is null).
pub type EeNetClient = usize;

static CLIENT_TABLE: Mutex<Vec<Option<Arc<Client<ClFfiHost>>>>> = Mutex::new(Vec::new());

fn alloc_client(c: Arc<Client<ClFfiHost>>) -> EeNetClient {
    let mut t = CLIENT_TABLE.lock().unwrap_or_else(|e| e.into_inner());
    let h = if let Some(i) = t.iter().position(Option::is_none) {
        t[i] = Some(c.clone());
        i + 1
    } else {
        t.push(Some(c.clone()));
        t.len()
    };
    c.set_handle(h);
    h
}

fn cl(c: EeNetClient) -> Option<Arc<Client<ClFfiHost>>> {
    let idx = c.checked_sub(1)?;
    CLIENT_TABLE.lock().unwrap_or_else(|e| e.into_inner()).get(idx).and_then(|slot| slot.clone())
}

/// The constructor (protocol 0, the events, the lag simulator, the recorder).
pub fn ee_net_cl_new(
    ctx: usize,
    host: EeNetClHostFn,
    qhost: EeNetQHostFn,
    export: EeNetMsgExportFn,
    xfer_head: EeNetXferHeadFn,
    comms: EeNetComms,
    tcp: bool,
) -> EeNetClient {
    let q = QFfiHost { ctx, f: qhost, native: tcp };
    let tcp = tcp.then(|| AtomicUsize::new(0));
    let h = ClFfiHost { ctx, f: host, export, xfer_head, q, tcp };
    alloc_client(Client::new(h, comms_of(comms)))
}

/// The destructor's work, then the object freed.
pub fn ee_net_cl_free(c: EeNetClient) {
    let taken = c
        .checked_sub(1)
        .and_then(|idx| CLIENT_TABLE.lock().unwrap_or_else(|e| e.into_inner()).get_mut(idx).and_then(Option::take));
    if let Some(client) = taken {
        client.release();
    }
}

pub fn cl_main_thread(c: EeNetClient) -> u32 {
    cl(c).map_or(0, |client| client.main_thread())
}
pub fn cl_receive_thread(c: EeNetClient) -> u32 {
    cl(c).map_or(0, |client| client.receive_thread())
}
pub fn cl_lag_thread(c: EeNetClient) -> u32 {
    cl(c).map_or(0, |client| client.lag_thread())
}
pub fn cl_playback_thread(c: EeNetClient) -> u32 {
    cl(c).map_or(0, |client| client.playback_thread())
}

pub fn ee_net_cl_start_threads(c: EeNetClient) {
    if let Some(client) = cl(c) {
        client.start_threads(c);
    }
}
pub fn ee_net_cl_stop_threads(c: EeNetClient) {
    if let Some(client) = cl(c) {
        client.stop_threads();
    }
}
pub fn ee_net_cl_send_start_connect_message(c: EeNetClient, msg: usize) {
    if let Some(client) = cl(c) {
        client.send_start_connect_message(msg);
    }
}
pub fn ee_net_cl_connect_text(c: EeNetClient, name: &[u8], host: &[u8], address: &[u8]) -> i32 {
    cl(c).map_or(0, |client| client.connect(name, host, address))
}
pub fn ee_net_cl_disconnect(c: EeNetClient) -> i32 {
    cl(c).map_or(0, |client| client.disconnect())
}
pub fn ee_net_cl_detected_game(c: EeNetClient, index: u32) -> (i32, Option<DetectedGameInfo>) {
    cl(c).map_or((0, None), |client| client.detected_game(index))
}
pub fn ee_net_cl_detected_game_count(c: EeNetClient) -> u32 {
    cl(c).map_or(0, |client| client.detected_game_count())
}
pub fn ee_net_cl_search_for_game(c: EeNetClient, start: bool) -> i32 {
    cl(c).map_or(0, |client| client.search_for_game(start))
}
pub fn ee_net_cl_process_user_input(c: EeNetClient, msg: usize, player: u8, guaranteed: bool) -> i32 {
    cl(c).map_or(0, |client| client.process_user_input(msg, player, guaranteed))
}
pub fn ee_net_cl_connection(c: EeNetClient) -> usize {
    cl(c).map_or(0, |client| client.connection())
}
pub fn ee_net_cl_current_communications_tick(c: EeNetClient) -> u32 {
    cl(c).map_or(0, |client| client.current_communications_tick())
}
pub fn ee_net_cl_set_current_communications_tick(c: EeNetClient, tick: u32) {
    if let Some(client) = cl(c) {
        client.set_current_communications_tick(tick);
    }
}
pub fn ee_net_cl_current_physics_tick(c: EeNetClient) -> u32 {
    cl(c).map_or(0, |client| client.current_physics_tick())
}
pub fn ee_net_cl_set_current_physics_tick(c: EeNetClient, tick: u32) {
    if let Some(client) = cl(c) {
        client.set_current_physics_tick(tick);
    }
}
pub fn ee_net_cl_my_send_to_slot(c: EeNetClient) -> u8 {
    cl(c).map_or(0, |client| client.my_send_to_slot())
}
pub fn ee_net_cl_set_my_send_to_slot(c: EeNetClient, slot: u8) {
    if let Some(client) = cl(c) {
        client.set_my_send_to_slot(slot);
    }
}
pub fn ee_net_cl_num_connection_trys(c: EeNetClient) -> u32 {
    cl(c).map_or(0, |client| client.num_connection_trys())
}
pub fn ee_net_cl_set_max_num_connection_trys(c: EeNetClient, max: u32) {
    if let Some(client) = cl(c) {
        client.set_max_num_connection_trys(max);
    }
}
pub fn ee_net_cl_record_playback_mode(c: EeNetClient) -> u8 {
    cl(c).map_or(1, |client| client.record_playback_mode())
}
pub fn ee_net_cl_set_slow_playback(c: EeNetClient) {
    if let Some(client) = cl(c) {
        client.rec().set_slow_playback();
    }
}
pub fn ee_net_cl_set_normal_playback(c: EeNetClient) {
    if let Some(client) = cl(c) {
        client.rec().set_normal_playback();
    }
}
