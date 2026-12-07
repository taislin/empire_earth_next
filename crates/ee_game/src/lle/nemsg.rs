//! The network messages as Rust objects (LLE/UI round 7, from `src/Low-Level Engine/Network Engine/NEMessage.cpp` and
//! `Network Engine.cpp`, both gone): the calls the engine's server, client, message manager and queues make on a
//! message (`NEMessage`'s virtuals and members) answered by the message's kind, the type byte's
//! (`ee_netmsg_message_kind`): an engine message is an `NEMRecord` (netrecord.rs), a game message an `EEMRecord`
//! (gamecpp mrecord.rs). Game core round 23: the classes have no vtable; every call the C++ made on a message
//! (`NEMessage`'s members, inline in lle/NEMessage.h) is an export here, answered by the kind, and the last
//! `Dereference` deletes it by its kind. Only what needs the C++ class stays C++: the objects' construction and
//! deletion and the byte blocks' `new[]`/`delete[]`, the calls `NEMessage::RegisterKnownMessages` registers
//! (lle/NEMessage.h `kNECppCalls`), and the game's deletion (`EEMessage::RegisterKnownMessages`). The hosts' cases
//! are each the statement the C++ host made.
//!
//! The objects' layout (lle/NEMessage.h, ee/EEMessage.h): the reference count (a C `unsigned long`, at 0: no
//! vtable), then `NEMessage`'s four header bytes (type, for-specific slot, originating slot, reserved);
//! `NEMRecord`'s members at the next pointer boundary (a C++ static_assert pins them); `EEMessage`'s
//! `mFastSelectionID` and `mCanSendWhenOut` where the ABI puts them after the header (the C++ hands their address).

use core::ffi::{c_char, c_void};

use ee_net::msgid::{NEMessageID, NESlot};
use ee_net::net::ffi::{EeNetMmOp, EeNetQOp};
use ee_net::net::ffi_client::EeNetClOp;
use ee_net::net::ffi_comms::EeNetCommsField;
use ee_net::net::ffi_server::EeNetSvOp;
use ee_sim::netmsg::ffi::{ee_netmsg_fixed_size, ee_netmsg_message_kind, EE_NETMSG_KIND_ENGINE, EE_NETMSG_KIND_GAME};
use ee_sim::netmsg::ne_records::{ee_netmsg_ne_type, EE_NETMSG_NE_PAUSED, EE_NETMSG_NE_THROTTLE};
use ee_sim::netmsg::records::{ee_netmsg_record_flags, EE_NETMSG_RECORD_PAUSED};

/// `NEMessage::mReferenceCount`'s offset (the first member: no vtable).
pub(crate) const COUNT_AT: usize = 0;
/// `NEMessage::mType`'s offset, after the count (then `mForSpecificSlot`, `mOriginatingSlot`, `mReserved`).
pub(crate) const TYPE_AT: usize = COUNT_AT + core::mem::size_of::<u32>();
/// `NEMRecord::mRecord`'s offset (then `mStrings[2]`, `mPlayerInputs`).
pub(crate) const RECORD_FIELDS_AT: usize = (TYPE_AT + 4 + 7) & !7;

/// `new NEMRecord(data)` (a Rust record, netrecord.rs).
pub fn make_from(data: *mut u8) -> usize {
    // SAFETY: received bytes of an engine type
    unsafe { super::netrecord::new_from(data) }
}

/// `new NEMRecord(type, values, count)`.
pub fn make_fixed(message_type: u8, values: *const u32, count: usize) -> usize {
    // SAFETY: the caller's `count` values
    let v: Vec<i64> = if count == 0 {
        Vec::new()
    } else {
        unsafe { core::slice::from_raw_parts(values, count) }.iter().map(|&x| i64::from(x)).collect()
    };
    // SAFETY: no strings
    unsafe { super::netrecord::new_filled(message_type, &v, &[]) }
}

/// `new unsigned char[size]`.
pub fn bytes_new(size: usize) -> *mut u8 {
    // SAFETY: libc::malloc of at least 1 byte
    unsafe { libc::malloc(size.max(1)).cast() }
}

/// `delete[] bytes`.
pub fn bytes_delete(bytes: *mut u8) {
    if !bytes.is_null() {
        // SAFETY: block allocated by `bytes_new`
        unsafe { libc::free(bytes.cast()) };
    }
}

fn byte(m: usize, at: usize) -> u8 {
    // SAFETY: a live message (the callers' contract): its header bytes
    unsafe { *((m + at) as *const u8) }
}

fn set_byte(m: usize, at: usize, v: u8) {
    // SAFETY: as `byte`
    unsafe { *((m + at) as *mut u8) = v }
}

/// `GetType()`.
pub fn message_type(m: usize) -> u8 {
    byte(m, TYPE_AT)
}

/// `SetType(type)`.
pub fn set_message_type(m: usize, t: u8) {
    set_byte(m, TYPE_AT, t)
}

/// `GetForSpecificSlot()`.
pub fn for_specific_slot(m: usize) -> u8 {
    byte(m, TYPE_AT + 1)
}

/// `GetOriginatingSlot()`.
pub fn originating_slot(m: usize) -> u8 {
    byte(m, TYPE_AT + 2)
}

fn kind(m: usize) -> u8 {
    ee_netmsg_message_kind(message_type(m))
}

/// `SetOriginatingSlot(slot)`.
pub fn set_originating_slot(m: usize, slot: u8) {
    set_byte(m, TYPE_AT + 2, slot)
}

/// `EEGameMessageCast(m) != NULL`: a game type's message (an `EEMRecord`).
pub fn is_game(m: usize) -> bool {
    kind(m) == EE_NETMSG_KIND_GAME
}

/// `Reference()`.
pub fn reference(m: usize) {
    // SAFETY: a live message's count
    unsafe { *((m + COUNT_AT) as *mut u32) += 1 }
}

/// `Dereference()`: the last reference deletes it, by its kind (the engine record and the game record are Rust's,
/// a driver's stand-in game message its registered deletion).
pub fn release(m: usize) {
    // SAFETY: a live message's count
    let count = unsafe { &mut *((m + COUNT_AT) as *mut u32) };
    *count -= 1;
    if *count != 0 {
        return;
    }
    // SAFETY: the registered deletions, on the message whose last reference this was
    unsafe {
        if kind(m) == EE_NETMSG_KIND_ENGINE {
            super::netrecord::free(m)
        } else {
            crate::gamecpp::mrecord::free_record(m)
        }
    }
}

/// `GetIsAvailableToSend()`: `EEMessage`'s `!gLocalPlayerOut || mCanSendWhenOut`, else `NEMessage`'s true.
pub fn is_available_to_send(m: usize) -> bool {
    if kind(m) != EE_NETMSG_KIND_GAME {
        return true;
    }
    // `mCanSendWhenOut` follows `mFastSelectionID`
    !crate::gamecpp::globals::get!(gLocalPlayerOut) || byte(m, crate::gamecpp::mrecord::FAST_ID_AT + 1) != 0
}

/// `GetCanSendWhilePaused()`: the type's flag (`NEMRecord`'s, `EEMRecord`'s), else `NEMessage`'s false.
pub fn can_send_while_paused(m: usize) -> bool {
    let t = message_type(m);
    match kind(m) {
        EE_NETMSG_KIND_ENGINE => ee_netmsg_ne_type(t).flags & EE_NETMSG_NE_PAUSED != 0,
        EE_NETMSG_KIND_GAME => ee_netmsg_record_flags(t) & EE_NETMSG_RECORD_PAUSED != 0,
        _ => false,
    }
}

/// `GetCountsTowardsPlayerInputThrottle()`: `NEMRecord`'s flag, else `NEMessage`'s true.
pub fn counts_towards_throttle(m: usize) -> bool {
    match kind(m) {
        EE_NETMSG_KIND_ENGINE => ee_netmsg_ne_type(message_type(m)).flags & EE_NETMSG_NE_THROTTLE != 0,
        _ => true,
    }
}

/// `GetSendToAllAndWaitMessageID(out)`.
pub fn s2aw_id(m: usize, out: &mut u32) -> bool {
    match kind(m) {
        EE_NETMSG_KIND_ENGINE => super::netrecord::s2aw_id(&mut super::netrecord::Native, m, out),
        EE_NETMSG_KIND_GAME => crate::gamecpp::mrecord::wait_id(m, out),
        _ => false,
    }
}

/// `SetSendToAllAndWaitMessageID(id)`.
pub fn set_s2aw_id(m: usize, id: u32) {
    match kind(m) {
        EE_NETMSG_KIND_ENGINE => super::netrecord::set_s2aw_id(&mut super::netrecord::Native, m, id),
        EE_NETMSG_KIND_GAME => crate::gamecpp::mrecord::set_wait_id(m, id),
        _ => {}
    }
}

/// `IsResponse(other)`.
pub fn is_response(m: usize, other: usize) -> bool {
    match kind(m) {
        EE_NETMSG_KIND_ENGINE => super::netrecord::is_response(&mut super::netrecord::Native, m, other),
        EE_NETMSG_KIND_GAME => crate::gamecpp::mrecord::is_response(m, other),
        _ => false,
    }
}

/// `ExportSize()`.
pub fn export_size(m: usize) -> u32 {
    match kind(m) {
        EE_NETMSG_KIND_ENGINE => super::netrecord::export_size(&mut super::netrecord::Native, m),
        _ => crate::gamecpp::mrecord::export_size(m),
    }
}

/// `ExportMessage(out, size)`: a new `new[]` block.
pub fn export(m: usize, out: &mut *mut u8, size: &mut u32) {
    match kind(m) {
        EE_NETMSG_KIND_ENGINE => super::netrecord::export(&mut super::netrecord::Native, m, out, size),
        _ => crate::gamecpp::mrecord::export(m, out, size),
    }
}

/// `GetMessageLabel()`: the type's label (an engine record's or a game record's).
pub fn label(m: usize) -> *const c_char {
    let t = message_type(m);
    match kind(m) {
        EE_NETMSG_KIND_ENGINE => ee_netmsg_ne_type(t).label,
        _ => ee_sim::netmsg::records::ee_netmsg_record_label(t),
    }
}

/// `Execute()`: an engine record has no body; a game record runs its type's
/// ([`crate::gamecpp::mrecord::execute`], unframed).
pub fn execute(m: usize) {
    if kind(m) == EE_NETMSG_KIND_ENGINE {
        return;
    }
    crate::gamecpp::mrecord::execute(m, 0)
}

/// `NEMessage::ConvertMemoryToMessage(data)`: the registered builder's message (NULL for a type with none).
///
/// # Safety
/// `data` holds a received message (NULL fails the check).
pub(crate) unsafe fn convert_memory(data: *mut u8) -> *mut c_void {
    super::netrecord::verify_at(!data.is_null(), 31, c"inMemory != NULL");
    // SAFETY: the function's contract
    unsafe { ee_sim::netmsg::ne_records::ee_netmsg_build(data) }
}

/// `NEMRecord::Value(i)` of an engine message.
fn value(m: usize, i: u32) -> usize {
    super::netrecord::value(&mut super::netrecord::Native, m, i)
}

/// `AddPlayerInput(input)`.
fn add_input(m: usize, input: usize) -> i32 {
    super::netrecord::add_player_input(&mut super::netrecord::Native, m, input)
}

/// The transfer message's (fixed) size (`NEMRecord::XferExportSize`).
fn xfer_export_size() -> u32 {
    ee_netmsg_fixed_size(ee_netmsg_ne_type(NEMessageID::kNetMessageXferMessage as u8).class_id)
}

// ---- the C++ file calls of the hosts (ee_base fs cppfile.rs: by the file's kind)

use ee_base::fs::cppfile as f;

/// The client's calls out to the engine (`NESynchronousClient::GameHost`'s default): the messages, the transfer's
/// file; 0 for an op none of these answer.
///
/// # Safety
/// The arguments as each op of `EeNetClOp` says.
pub unsafe fn ee_lle_ne_client_host(
    _client: *mut c_void,
    op: EeNetClOp,
    a: usize,
    b: usize,
    c: usize,
    d: usize,
) -> isize {
    use EeNetClOp as O;
    // SAFETY: the function's contract (each op's pointers)
    unsafe {
        match op {
            O::XferExportSize => xfer_export_size() as isize,
            O::MsgType => message_type(a) as isize,
            O::MsgCountsTowardsThrottle => counts_towards_throttle(a) as isize,
            O::MsgCanSendWhilePaused => can_send_while_paused(a) as isize,
            O::MsgIsAvailableToSend => is_available_to_send(a) as isize,
            O::MsgSetOriginatingSlot => {
                set_byte(a, TYPE_AT + 2, b as u8);
                0
            }
            O::MsgSetForSpecificSlot => {
                set_byte(a, TYPE_AT + 1, b as u8);
                0
            }
            O::MsgS2awId => s2aw_id(a, &mut *(b as *mut u32)) as isize,
            O::MsgGet => value(a, b as u32) as isize,
            O::MsgNew => make_fixed(a as u8, b as *const u32, c) as isize,
            O::MsgImport => make_from(a as *mut u8) as isize,
            O::MsgAddInput => add_input(a, b) as isize,
            O::MsgExportNew => {
                export(a, &mut *(b as *mut *mut u8), &mut *(c as *mut u32));
                0
            }
            O::BytesFree => {
                bytes_delete(a as *mut u8);
                0
            }
            O::FsWrite => f::file_write(a as *mut c_void, b as *const u8, c as u32, d as *mut u32) as isize,
            O::FsClose => {
                f::file_close(a as *mut c_void);
                0
            }
            O::FsDelete => {
                f::file_delete(a as *mut c_void);
                0
            }
            // (ProcessLocalUserInput: the Rust client's own, ee_net client.rs local_user_input; FsFree and the game's
            // calls: GameHost)
            _ => 0,
        }
    }
}

/// The server's calls out to the engine (`NESynchronousServer::GameHost`'s default): the messages; 0 for an op
/// none of these answer.
///
/// # Safety
/// The arguments as each op of `EeNetSvOp` says.
pub unsafe fn ee_lle_ne_server_host(
    _server: *mut c_void,
    op: EeNetSvOp,
    a: usize,
    b: usize,
    c: usize,
    _d: usize,
) -> isize {
    use EeNetSvOp as O;
    // SAFETY: the function's contract (each op's pointers)
    unsafe {
        match op {
            O::SimMode => ee_base::plat_core::sim::gPlatSimMode.get() as isize,
            O::MsgType => message_type(a) as isize,
            O::MsgSetOriginatingSlot => {
                set_byte(a, TYPE_AT + 2, b as u8);
                0
            }
            O::MsgSetForSpecificSlot => {
                set_byte(a, TYPE_AT + 1, b as u8);
                0
            }
            O::MsgCanSendWhilePaused => can_send_while_paused(a) as isize,
            O::MsgIsAvailableToSend => is_available_to_send(a) as isize,
            O::MsgSlot => originating_slot(a) as isize,
            O::MsgGet => value(a, b as u32) as isize,
            O::MsgNew => make_fixed(a as u8, b as *const u32, c) as isize,
            O::MsgTickResponseInput => {
                let mut found = 0usize;
                let r = super::netrecord::player_input(&mut super::netrecord::Native, a, b as u32, &mut found);
                if r == 0 {
                    *(c as *mut usize) = found;
                }
                r as isize
            }
            O::MsgAddInput => add_input(a, b) as isize,
            O::MsgSetS2awId => {
                set_s2aw_id(a, b as u32);
                0
            }
            O::MsgExportNew => {
                export(a, &mut *(b as *mut *mut u8), &mut *(c as *mut u32));
                0
            }
            O::BytesFree => {
                bytes_delete(a as *mut u8);
                0
            }
            _ => 0,
        }
    }
}

/// The message manager's calls out that reach the engine (`NESynchronousServer::GameMessageManagerHost`'s default):
/// the messages, the published server's responses, a transfer's file spec (the manager's own copy); 0 for an op
/// none of these answer (ForceCt, LastCtMessageId, StartSendToAllAndWait and Time are the Rust server's; MsgSendTo,
/// MsgTick, ResetClientConnection and XferSend its host's, ee_net ffi_server.rs; FileClone and FileFree: GameHost).
///
/// # Safety
/// `server` is the C++ `NESynchronousServer`; the arguments as each op of `EeNetMmOp` says.
pub unsafe fn ee_lle_ne_mm_host(server: *mut c_void, op: EeNetMmOp, a: usize, b: usize, c: usize, _d: usize) -> isize {
    use EeNetMmOp as O;
    // SAFETY: the function's contract (each op's pointers)
    unsafe {
        match op {
            O::MsgReference => {
                reference(a);
                0
            }
            O::MsgDereference => {
                release(a);
                0
            }
            O::MsgType => message_type(a) as isize,
            O::MsgIsResponse => is_response(a, b) as isize,
            O::MsgSlot => originating_slot(a) as isize,
            O::NewResponse => {
                // the sent message's first member: the tick's tick, the pause's or unpause's unique ID
                let sent = value(b, 0) as u32;
                let response = if a == NEMessageID::kNetMessageCommunicationsTick as usize {
                    // NESynchronousCommunications' fields (its mComms, its first member: no vtable)
                    let comms = *(server as *const usize);
                    let get = |field| ee_net::net::ffi_comms::ee_net_comms_get(comms, field);
                    let values = [
                        get(EeNetCommsField::CtsProcessed),
                        sent,
                        get(EeNetCommsField::AveragePhysicsUpdateTime) as u16 as u32,
                    ];
                    make_fixed(NEMessageID::kNetMessageCommunicationsTickResponse as u8, values.as_ptr(), values.len())
                } else {
                    let t = if a == NEMessageID::kNetMessageUnPauseGame as usize {
                        NEMessageID::kNetMessageUnPauseGameResponse
                    } else {
                        NEMessageID::kNetMessagePauseGameResponse
                    };
                    make_fixed(t as u8, &sent, 1)
                };
                set_byte(response, TYPE_AT + 2, NESlot::kSlotServer as u8);
                response as isize
            }
            O::FileIsOpen => f::file_is_open(a as *mut c_void) as isize,
            O::FileOpen => (f::file_open(a as *mut c_void, 1) == 0) as isize,
            O::FileClose => {
                f::file_close(a as *mut c_void);
                0
            }
            O::FileLength => {
                let mut length: u32 = 0;
                f::file_length(a as *mut c_void, &mut length);
                length as u32 as isize
            }
            O::FileRead => {
                let mut read: u32 = 0;
                if f::file_read(a as *mut c_void, b as *mut u8, 0x400, &mut read) != 0 {
                    return -1;
                }
                read as u32 as isize
            }
            O::FileName => {
                let p = f::file_name(a as *mut c_void) as *const c_char;
                if p.is_null() || b == 0 || c == 0 {
                    return 0;
                }
                let bytes = core::ffi::CStr::from_ptr(p).to_bytes();
                let n = bytes.len().min(c);
                core::ptr::copy_nonoverlapping(bytes.as_ptr(), b as *mut u8, n);
                n as isize
            }
            _ => 0,
        }
    }
}

/// Safe helper: exports `msg` to a `Vec<u8>` and frees the C++ buffer.
pub fn export_msg_bytes(msg: usize) -> Vec<u8> {
    let mut ptr: *mut u8 = core::ptr::null_mut();
    let mut size: u32 = 0;
    // SAFETY: `msg` is a live `NEMessage`.
    unsafe {
        export(msg, &mut ptr, &mut size);
        if ptr.is_null() || size == 0 {
            if !ptr.is_null() {
                bytes_delete(ptr);
            }
            return Vec::new();
        }
        let out = core::slice::from_raw_parts(ptr, size as usize).to_vec();
        bytes_delete(ptr);
        out
    }
}

/// Safe helper: copies `data` into `NEMXferMessage`'s data buffer (member 2).
pub fn copy_xfer_block(msg: usize, data: &[u8]) {
    if data.is_empty() {
        return;
    }
    // SAFETY: `msg` is a freshly allocated `NEMXferMessage` with space for `data.len()` bytes.
    unsafe {
        let dst = value(msg, 2) as *mut u8;
        if !dst.is_null() {
            core::ptr::copy_nonoverlapping(data.as_ptr(), dst, data.len());
        }
    }
}

/// Safe helper: reads `(xfer_id, file_size)` from the first 8 bytes of `NEMXferMessage`'s data buffer (member 2).
pub fn read_xfer_head(msg: usize) -> (u32, u32) {
    // SAFETY: `msg` is a received `NEMXferMessage` with at least 8 bytes of header data.
    unsafe {
        let data = value(msg, 2) as *const u8;
        let head = core::slice::from_raw_parts(data, 8);
        (u32::from_le_bytes(head[0..4].try_into().unwrap()), u32::from_le_bytes(head[4..8].try_into().unwrap()))
    }
}

/// Safe adapter for `ee_lle_ne_queue_host` matching `ee_net::net::ffi::EeNetQHostFn`.
pub fn queue_host_safe(ctx: usize, op: EeNetQOp, a: usize, b: usize, c: usize, d: usize) -> isize {
    // SAFETY: `ctx` is a live `EEServer`/`EEClient` pointer.
    unsafe { ee_lle_ne_queue_host(ctx as *mut c_void, op, a, b, c, d) }
}

/// The lag simulator's and the recorder's calls out that reach the engine (`QueueHost`, the server's and the
/// client's): the messages and the recording's file (the clock, the events, the threads, Verify, FpuStart and
/// FpuCheck are ee_net native.rs'; Deliver the owner's).
///
/// # Safety
/// The arguments as each op of `EeNetQOp` says.
pub unsafe fn ee_lle_ne_queue_host(
    _owner: *mut c_void,
    op: EeNetQOp,
    a: usize,
    b: usize,
    c: usize,
    _d: usize,
) -> isize {
    use EeNetQOp as O;
    let file = a as *mut c_void;
    // SAFETY: the function's contract (each op's pointers)
    unsafe {
        match op {
            O::MsgReference => {
                reference(a);
                0
            }
            O::MsgDereference => {
                release(a);
                0
            }
            O::MsgExportSize => export_size(a) as isize,
            O::MsgExport => {
                let mut data: *mut u8 = core::ptr::null_mut();
                let mut size: u32 = 0;
                export(a, &mut data, &mut size);
                if !data.is_null() {
                    core::ptr::copy_nonoverlapping(data, b as *mut u8, (size as usize).min(c));
                }
                bytes_delete(data);
                size as isize
            }
            O::MsgFromBytes => convert_memory(a as *mut u8) as isize,
            O::FileCreate => f::file_create(file) as isize,
            O::FileDelete => f::file_delete(file) as isize,
            O::FileOpen => f::file_open(file, b as u32) as isize,
            O::FileClose => {
                f::file_close(file);
                0
            }
            O::FileWrite => {
                let mut written: u32 = 0;
                f::file_write(file, b as *const u8, c as u32, &mut written) as isize
            }
            O::FileWriteU32 => {
                let v = b as u32;
                f::file_write(file, core::ptr::from_ref(&v).cast(), 4, core::ptr::null_mut()) as isize
            }
            O::FileReadU32 => f::file_read(file, b as *mut u8, 4, core::ptr::null_mut()) as isize,
            O::FileRead => {
                let mut read: u32 = 0;
                f::file_read(file, b as *mut u8, c as u32, &mut read) as isize
            }
            _ => 0,
        }
    }
}
