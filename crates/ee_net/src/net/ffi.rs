//! Host op enums and safe host adapters for the Network Engine's Rust objects (`msgmgr`, `lagloss`, `recplay`).

use crate::net::msgmgr::{File, Host, Msg};
use crate::net::native;
use crate::net::qhost::{Ev, FileH, Msg as QMsg, QHost, Thr};

/// Shared operations for the lock-step client, server, and playback queues.
/// A received packet is decoded by the session that owns the network queue.
pub type MessageImporter = dyn Fn(&[u8]) -> Msg + Send + Sync;

/// Message and file handles are opaque. The caller owns all buffers, including
/// the returned transfer block, so callbacks never retain temporary addresses.
pub struct MessageIo {
    pub export: fn(Msg) -> Vec<u8>,
    pub import: Box<MessageImporter>,
    pub make_fixed: fn(u8, &[u32]) -> Msg,
    pub wait_id: fn(Msg, &mut u32) -> bool,
    pub player_input: fn(Msg, u32, &mut Msg) -> i32,
    pub import_transfer: fn(&[u8]) -> Msg,
    pub transfer_data: fn(Msg) -> Vec<u8>,
    pub set_transfer_data: fn(Msg, &[u8]),
    pub create_transfer_file: fn(&[u8], u32) -> FileH,
    pub file_name: fn(FileH) -> Vec<u8>,
    pub file_write: fn(FileH, &[u8]) -> (i32, u32),
    pub file_read: fn(FileH, &mut [u8]) -> (i32, u32),
    pub file_read_u32: fn(FileH, &mut u32) -> i32,
}

/// A message manager's calls out (`msgmgr::Host`); a, b, c, d as each op says, the answer as isize.
#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EeNetMmOp {
    /// a message: Reference()
    MsgReference = 0,
    /// a message: Dereference()
    MsgDereference = 1,
    /// a message -> GetType()
    MsgType = 2,
    /// a sent message, a response -> sent->IsResponse(response)
    MsgIsResponse = 3,
    /// a message -> GetOriginatingSlot()
    MsgSlot = 4,
    /// a slot, a message: exported and sent by the protocol's SendTo -> its result
    MsgSendTo = 5,
    /// a communications tick -> GetCurrentCommunicationsTick()
    MsgTick = 6,
    /// a kind (tick, pause, unpause), the server's message -> its response from the server's slot (one reference)
    NewResponse = 7,
    /// -> the server's mLastTickReceived
    LastTick = 8,
    /// a tick: the server's mLastTickReceived = tick
    SetLastTick = 9,
    /// -> the server's mNumberOfCTsProcessedInPhysics
    CtsProcessed = 10,
    /// -> GetAveragePhysicsUpdateTime()
    AvgPhysics = 11,
    /// a message: ProcessSystemMessage(message)
    ProcessSystemMessage = 12,
    /// mSendThreadForceCTEvent->Set()
    ForceCt = 13,
    /// -> mLastCTMessageID
    LastCtMessageId = 14,
    /// number, type, timeout, retries: the server's send-to-all-and-wait fields, then mWaitForResponseEvent->Set()
    StartSendToAllAndWait = 15,
    /// -> TMGetTime()
    Time = 16,
    /// a slot: ResetClientConnection(slot)
    ResetClientConnection = 17,
    /// slot, percent, transfer id, status: HandleXferStatus
    XferStatus = 18,
    /// slot, status, data, size: an NEMXferMessage sent by XferSendTo -> 1 when it went
    XferSend = 19,
    /// an FSFileSpec& -> a new FSFileSpec, its copy
    FileClone = 20,
    /// a copy: deleted
    FileFree = 21,
    /// a copy -> GetIsOpen()
    FileIsOpen = 22,
    /// a copy -> 1 when Open(kFileAccessRead) is kErrorOK
    FileOpen = 23,
    /// a copy: Close()
    FileClose = 24,
    /// a copy -> GetLength()
    FileLength = 25,
    /// a copy, a 1 KB buffer -> the size Read gave, or -1 when it failed
    FileRead = 26,
    /// a copy, a buffer ptr, its len -> bytes written into buffer
    FileName = 27,
}

pub type EeNetMmHostFn = fn(ctx: usize, op: EeNetMmOp, a: usize, b: usize, c: usize, d: usize) -> isize;

/// The message manager's calls out as one function.
pub trait MmCall {
    fn mm_call(&self, op: EeNetMmOp, a: usize, b: usize, c: usize, d: usize) -> isize;
    fn mm_xfer_send(&self, slot: u8, status: u8, data: &[u8]) -> bool;
    fn mm_file_read(&self, f: File, buf: &mut [u8; 0x400]) -> Option<u32>;
    fn mm_file_name(&self, f: File) -> Vec<u8>;
}

/// The manager's host (`msgmgr::Host`) over a call.
pub struct MmVia<C: MmCall>(pub C);

impl<C: MmCall> MmVia<C> {
    fn call(&self, op: EeNetMmOp, a: usize, b: usize, c: usize, d: usize) -> isize {
        self.0.mm_call(op, a, b, c, d)
    }
}

impl<C: MmCall> Host for MmVia<C> {
    fn msg_reference(&self, m: Msg) {
        self.call(EeNetMmOp::MsgReference, m, 0, 0, 0);
    }
    fn msg_dereference(&self, m: Msg) {
        self.call(EeNetMmOp::MsgDereference, m, 0, 0, 0);
    }
    fn msg_type(&self, m: Msg) -> u8 {
        self.call(EeNetMmOp::MsgType, m, 0, 0, 0) as u8
    }
    fn msg_is_response(&self, sent: Msg, resp: Msg) -> bool {
        self.call(EeNetMmOp::MsgIsResponse, sent, resp, 0, 0) != 0
    }
    fn msg_slot(&self, m: Msg) -> u8 {
        self.call(EeNetMmOp::MsgSlot, m, 0, 0, 0) as u8
    }
    fn msg_send_to(&self, slot: u8, m: Msg) -> u32 {
        self.call(EeNetMmOp::MsgSendTo, slot as usize, m, 0, 0) as u32
    }
    fn msg_tick(&self, m: Msg) -> u32 {
        self.call(EeNetMmOp::MsgTick, m, 0, 0, 0) as u32
    }
    fn new_response(&self, kind: u8, m: Msg) -> Msg {
        self.call(EeNetMmOp::NewResponse, kind as usize, m, 0, 0) as Msg
    }
    fn last_tick(&self) -> i32 {
        self.call(EeNetMmOp::LastTick, 0, 0, 0, 0) as i32
    }
    fn set_last_tick(&self, tick: u32) {
        self.call(EeNetMmOp::SetLastTick, tick as usize, 0, 0, 0);
    }
    fn cts_processed(&self) -> u32 {
        self.call(EeNetMmOp::CtsProcessed, 0, 0, 0, 0) as u32
    }
    fn avg_physics(&self) -> u32 {
        self.call(EeNetMmOp::AvgPhysics, 0, 0, 0, 0) as u32
    }
    fn process_system_message(&self, m: Msg) {
        self.call(EeNetMmOp::ProcessSystemMessage, m, 0, 0, 0);
    }
    fn force_ct(&self) {
        self.call(EeNetMmOp::ForceCt, 0, 0, 0, 0);
    }
    fn last_ct_message_id(&self) -> u32 {
        self.call(EeNetMmOp::LastCtMessageId, 0, 0, 0, 0) as u32
    }
    fn start_send_to_all_and_wait(&self, number: u32, kind: u8, timeout: u32, retries: u32) {
        self.call(EeNetMmOp::StartSendToAllAndWait, number as usize, kind as usize, timeout as usize, retries as usize);
    }
    fn time(&self) -> u32 {
        self.call(EeNetMmOp::Time, 0, 0, 0, 0) as u32
    }
    fn reset_client_connection(&self, slot: u8) {
        self.call(EeNetMmOp::ResetClientConnection, slot as usize, 0, 0, 0);
    }
    fn xfer_status(&self, slot: u8, percent: u8, id: u32, status: u8) {
        self.call(EeNetMmOp::XferStatus, slot as usize, percent as usize, id as usize, status as usize);
    }
    fn xfer_send(&self, slot: u8, status: u8, data: &[u8]) -> bool {
        self.0.mm_xfer_send(slot, status, data)
    }
    fn file_clone(&self, spec: usize) -> File {
        self.call(EeNetMmOp::FileClone, spec, 0, 0, 0) as File
    }
    fn file_free(&self, f: File) {
        self.call(EeNetMmOp::FileFree, f, 0, 0, 0);
    }
    fn file_is_open(&self, f: File) -> bool {
        self.call(EeNetMmOp::FileIsOpen, f, 0, 0, 0) != 0
    }
    fn file_open(&self, f: File) -> bool {
        self.call(EeNetMmOp::FileOpen, f, 0, 0, 0) != 0
    }
    fn file_close(&self, f: File) {
        self.call(EeNetMmOp::FileClose, f, 0, 0, 0);
    }
    fn file_length(&self, f: File) -> u32 {
        self.call(EeNetMmOp::FileLength, f, 0, 0, 0) as u32
    }
    fn file_read(&self, f: File, buf: &mut [u8; 0x400]) -> Option<u32> {
        self.0.mm_file_read(f, buf)
    }
    fn file_name(&self, f: File) -> Vec<u8> {
        self.0.mm_file_name(f)
    }
}

/// The queues' calls out (`qhost::QHost`); a, b, c, d as each op says, the answer as isize.
#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EeNetQOp {
    /// -> TMGetTime()
    Time = 0,
    /// unit (0 NELagLossSimulator.cpp, 1 NERecordPlayback.cpp, 2 NETimestampedMessage.cpp), line: a failed ESVERIFY_AT
    Verify = 1,
    /// UMSetFloatingPointPrecision(kFPPrecision53)
    FpuStart = 2,
    /// the thread loop's precision and rounding check
    FpuCheck = 3,
    /// -> a new TSEvent (TSScheduler::CreateEvent), NULL when it failed
    EventNew = 4,
    /// an event: TSScheduler::DestroyEvent
    EventFree = 5,
    /// an event: Set()
    EventSet = 6,
    /// an event: Clear()
    EventClear = 7,
    /// an event, a timeout -> Wait(timeout)
    EventWait = 8,
    /// kind (0 the lag thread, 1 the playback thread), the Rust object, a TSThread** -> CreateThread's result
    ThreadNew = 9,
    /// a thread, a name, its length: SetName
    ThreadName = 10,
    /// a thread: TSScheduler::DestroyThread
    ThreadFree = 11,
    /// a message: Reference()
    MsgReference = 12,
    /// a message: Dereference()
    MsgDereference = 13,
    /// a message -> ExportSize()
    MsgExportSize = 14,
    /// kind (0 the lag simulator's receive callback, 1 its send callback, 2 the recorder's callback), a message ->
    /// the send callback's result
    Deliver = 17,
    /// a file -> Create()
    FileCreate = 18,
    /// a file -> Delete()
    FileDelete = 19,
    /// a file, an access -> Open(access)
    FileOpen = 20,
    /// a file: Close()
    FileClose = 21,
    /// a file, a value -> Write(value) (4 bytes)
    FileWriteU32 = 23,
}

pub type EeNetQHostFn = fn(ctx: usize, op: EeNetQOp, a: usize, b: usize, c: usize, d: usize) -> isize;

/// The queues' host (`qhost::QHost`) over a safe Rust host function; with `native` true, clock/events/threads/verify/fpu
/// call `native.rs` directly instead of the host function.
pub struct QFfiHost {
    pub ctx: usize,
    pub f: EeNetQHostFn,
    pub io: MessageIo,
    pub native: bool,
}

impl QFfiHost {
    pub fn call(&self, op: EeNetQOp, a: usize, b: usize, c: usize, d: usize) -> isize {
        (self.f)(self.ctx, op, a, b, c, d)
    }
}

impl QHost for QFfiHost {
    fn time(&self) -> u32 {
        if self.native {
            return native::time();
        }
        self.call(EeNetQOp::Time, 0, 0, 0, 0) as u32
    }
    fn verify(&self, unit: u32, line: u32) {
        if self.native {
            return native::verify(unit, line);
        }
        self.call(EeNetQOp::Verify, unit as usize, line as usize, 0, 0);
    }
    fn fpu_start(&self) {
        if self.native {
            return native::fpu_start();
        }
        self.call(EeNetQOp::FpuStart, 0, 0, 0, 0);
    }
    fn fpu_check(&self) {
        if self.native {
            return native::fpu_check();
        }
        self.call(EeNetQOp::FpuCheck, 0, 0, 0, 0);
    }
    fn event_new(&self) -> Ev {
        if self.native {
            return native::event_new();
        }
        self.call(EeNetQOp::EventNew, 0, 0, 0, 0) as Ev
    }
    fn event_free(&self, e: Ev) {
        if self.native {
            return native::event_free(e);
        }
        self.call(EeNetQOp::EventFree, e, 0, 0, 0);
    }
    fn event_set(&self, e: Ev) {
        if self.native {
            return native::event_set(e);
        }
        self.call(EeNetQOp::EventSet, e, 0, 0, 0);
    }
    fn event_clear(&self, e: Ev) {
        if self.native {
            return native::event_clear(e);
        }
        self.call(EeNetQOp::EventClear, e, 0, 0, 0);
    }
    fn event_wait(&self, e: Ev, timeout: u32) -> i32 {
        if self.native {
            return native::event_wait(e, timeout);
        }
        self.call(EeNetQOp::EventWait, e, timeout as usize, 0, 0) as i32
    }
    fn thread_new(&self, kind: u32, obj: usize, out: &mut Thr) -> i32 {
        if self.native {
            return native::thread_new(kind, obj, out);
        }
        self.call(EeNetQOp::ThreadNew, kind as usize, obj, out as *mut Thr as usize, 0) as i32
    }
    fn thread_name(&self, t: Thr, name: &str) {
        if self.native {
            return native::thread_name(t, name);
        }
        self.call(EeNetQOp::ThreadName, t, name.as_ptr() as usize, name.len(), 0);
    }
    fn thread_free(&self, t: Thr) {
        if self.native {
            return native::thread_free(t);
        }
        self.call(EeNetQOp::ThreadFree, t, 0, 0, 0);
    }
    fn msg_reference(&self, m: QMsg) {
        self.call(EeNetQOp::MsgReference, m, 0, 0, 0);
    }
    fn msg_dereference(&self, m: QMsg) {
        self.call(EeNetQOp::MsgDereference, m, 0, 0, 0);
    }
    fn msg_export_size(&self, m: QMsg) -> u32 {
        self.call(EeNetQOp::MsgExportSize, m, 0, 0, 0) as u32
    }
    fn msg_export(&self, m: QMsg, buf: &mut [u8]) -> u32 {
        let bytes = (self.io.export)(m);
        let n = buf.len().min(bytes.len());
        buf[..n].copy_from_slice(&bytes[..n]);
        bytes.len() as u32
    }
    fn msg_from_bytes(&self, data: Option<&[u8]>) -> QMsg {
        data.map_or(0, &self.io.import)
    }
    fn deliver(&self, kind: u32, m: QMsg) -> i32 {
        self.call(EeNetQOp::Deliver, kind as usize, m, 0, 0) as i32
    }
    fn file_create(&self, f: FileH) -> i32 {
        self.call(EeNetQOp::FileCreate, f, 0, 0, 0) as i32
    }
    fn file_delete(&self, f: FileH) -> i32 {
        self.call(EeNetQOp::FileDelete, f, 0, 0, 0) as i32
    }
    fn file_open(&self, f: FileH, access: u32) -> i32 {
        self.call(EeNetQOp::FileOpen, f, access as usize, 0, 0) as i32
    }
    fn file_close(&self, f: FileH) {
        self.call(EeNetQOp::FileClose, f, 0, 0, 0);
    }
    fn file_write(&self, f: FileH, data: &[u8]) -> i32 {
        (self.io.file_write)(f, data).0
    }
    fn file_write_u32(&self, f: FileH, value: u32) -> i32 {
        self.call(EeNetQOp::FileWriteU32, f, value as usize, 0, 0) as i32
    }
    fn file_read_u32(&self, f: FileH, value: &mut u32) -> i32 {
        (self.io.file_read_u32)(f, value)
    }
    fn file_read(&self, f: FileH, buf: &mut [u8]) -> i32 {
        (self.io.file_read)(f, buf).0
    }
}
