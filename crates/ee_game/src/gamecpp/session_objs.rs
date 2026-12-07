//! The game's lock-step server and client objects' own bodies (were EEServer.cpp's and EEClient.cpp's members): the
//! constructors' members and locks, the destructors, the fast selection's reset, the session's frame
//! (`EESession`), a client's connection request, the connection response sent to a slot, a refused client, a slot's
//! full player information, a ping statistic, the first free player slot, the warning sounds, a transfer's progress.
//! The C++ calls and members were one-statement cases of EEServer.cpp's `EECore11OpC2` (the file went in game core
//! round 24: they are server_direct.rs').
//!
//! Network code: a single-player game makes a server (the constructor, the destructor) but sends nothing; the rest
//! only a LAN game (the lead's gates) runs.

use std::collections::BTreeMap;
use std::ffi::c_void;
use std::sync::{Mutex, MutexGuard};

use ee_base::ts::{ee_ts_section_free, ee_ts_section_new, EeTsSection};
use ee_base::ustring::EeUWideStringObj;
use ee_sim::app::teams_ffi;
use ee_sim::netmsg::session::{
    ee_netmsg_session, EeNetSessCall, EE_NETMSG_SESS_DO_BOOT, EE_NETMSG_SESS_DO_CLIENT_MESSAGE,
    EE_NETMSG_SESS_DO_CONNECTION_LOST, EE_NETMSG_SESS_DO_CONNECTION_REQUEST, EE_NETMSG_SESS_DO_CONNECTION_STATE,
    EE_NETMSG_SESS_DO_FILTER, EE_NETMSG_SESS_DO_LAGGERS, EE_NETMSG_SESS_DO_LOCAL_INPUT,
    EE_NETMSG_SESS_DO_RECONNECT_TIMED_OUT, EE_NETMSG_SESS_DO_REMOVE, EE_NETMSG_SESS_DO_START_GAME,
    EE_NETMSG_SESS_DO_SYSTEM_MESSAGE,
};

use super::server::{ee_gamecpp_session_host, SS_SLOT_NONE};
use super::server_direct as sd;
use super::wstr::{self, WStr};
use super::{h, hp, Owned, O, P};
use crate::app::game_options::EeAppOptionsPlayerFields;

/// `kConnectionRemovedByHost` (rust/net/msgid.h; EEServer.cpp asserts it).
const CONNECTION_REMOVED_BY_HOST: i64 = 5;

/// The server's network slot of each lobby slot (was EEServer's `mSendToSlots`, a `std::map`: kept in key order, an
/// insert keeps a key's first value). One server at a time: its constructor and destructor clear it.
static SEND_TO_SLOTS: Mutex<BTreeMap<u8, u8>> = Mutex::new(BTreeMap::new());

fn send_to_slots() -> MutexGuard<'static, BTreeMap<u8, u8>> {
    SEND_TO_SLOTS.lock().unwrap_or_else(|e| e.into_inner())
}

/// EEServer::GetSendToSlot: a lobby slot's network slot, 0xff when none.
pub fn ee_gamecpp_server_send_to_slot(lobby: u8) -> u8 {
    send_to_slots().get(&lobby).copied().unwrap_or(0xff)
}

/// EEServer::GetLobbySlot: the first lobby slot (in slot order) that uses a network slot, 0 when none.
pub fn lobby_slot(send_to: u8) -> u8 {
    send_to_slots().iter().find(|(_, &v)| v == send_to).map_or(0, |(&k, _)| k)
}

/// The send-to slots cleared (a connection request; the server made or deleted).
pub fn send_to_clear() {
    send_to_slots().clear();
}

/// A lobby slot's network slot, unless it has one already (`std::map::insert`).
pub fn send_to_insert(lobby: u8, send_to: u8) {
    send_to_slots().entry(lobby).or_insert(send_to);
}

/// A lobby slot's network slot forgotten.
pub fn send_to_erase(lobby: u8) {
    send_to_slots().remove(&lobby);
}

/// EEServer's and EEClient's plain tails: their records (ee_sim records.rs).
pub(crate) use ee_sim::records::{EeClientFields as EeGamecppClientTail, EeServerFields as EeGamecppServerTail};

/// A live server's plain tail (no C++ call that changes it while the closure runs).
pub fn with_server_tail<R>(server: P, f: impl FnOnce(&mut EeGamecppServerTail) -> R) -> R {
    // SAFETY: the live server's members from mVoted on
    f(unsafe { &mut *crate::gamecpp::records::server_fields(server) })
}

/// A live client's plain tail (as with_server_tail).
pub fn with_client_tail<R>(client: P, f: impl FnOnce(&mut EeGamecppClientTail) -> R) -> R {
    // SAFETY: the live client's members from mHasLeftGame on
    f(unsafe { &mut *crate::gamecpp::records::client_fields(client) })
}

/// The constructor's members (the votes, the loads, the lag mask, the flags), in the C++'s order.
pub fn server_members(t: &mut EeGamecppServerTail) {
    t.mVoteEdict = 0;
    t.mVoted = [false; 256];
    t.mYesVotes = 0;
    t.mNoVotes = 0;
    t.mNumVotes = 0;
    t.mNumLoadResponses = 0;
    t.mLoadState = 0;
    t.mNumDroppedLoaders = 0;
    t.mHasLeftGame = false;
    t.mLagMask = 0;
    t.mIsMigrating = false;
}

/// ResetFastSelection: no selection executing, id 0, empty table.
pub fn server_reset_fast(t: &mut EeGamecppServerTail) {
    t.mIsExecutingSelection = false;
    t.mU348 = 0;
    t.mFastSelectionID = 0;
    t.mFastSelection = [0; 16];
}

/// The client's constructor's members: no lobby slot yet, server migration allowed.
pub fn client_members(t: &mut EeGamecppClientTail) {
    t.mUISlotNumber = 0xff;
    t.mHasLeftGame = false;
    t.mIsMigrating = false;
    t.mAllowServerMigration = true;
    t.mIgnoreConnectionTimeout = false;
    t.mIsServerLost = false;
    t.mHasLoaded = false;
    t.mServerLostAfterLoading = false;
    t.mWasBooted = false;
}

/// EEClient::ResetFastSelection.
pub fn client_reset_fast(t: &mut EeGamecppClientTail) {
    t.mIsExecutingSelection = false;
    t.mUF2 = 0;
    t.mFastSelectionID = 0;
    t.mFastSelection = [0; 16];
}

/// The first player index below `max` whose world player is NULL (`present(i)` false), else 0xff.
pub fn free_player_slot(max: u8, mut present: impl FnMut(u8) -> bool) -> u8 {
    (0..max).find(|&i| !present(i)).unwrap_or(0xff)
}

/// `EEServer`'s locks after its record (ee/EEServer.h: mAttemptToRemovePlayerLock, mSearchForSlotLock,
/// mFastSelectionLock; the C++ asserts their offset).
#[repr(C)]
struct ServerObject {
    head: ee_sim::world::heads::ServerHead,
    attempt: *mut EeTsSection,
    search: *mut EeTsSection,
    fast: *mut EeTsSection,
}

/// `EEClient`'s lock after its record (ee/EEClient.h: mFastSelectionLock).
#[repr(C)]
struct ClientObject {
    head: ee_sim::world::heads::ClientHead,
    fast: *mut EeTsSection,
}

fn server_object<'a>(server: P) -> &'a mut ServerObject {
    // SAFETY: a live EEServer (the callers'): its head and the three lock pointers
    unsafe { &mut *(server as *mut ServerObject) }
}

fn client_object<'a>(client: P) -> &'a mut ClientObject {
    // SAFETY: a live EEClient: its head and the lock pointer
    unsafe { &mut *(client as *mut ClientObject) }
}

/// The server's `mSearchForSlotLock`.
pub fn server_search_lock(server: P) -> *mut EeTsSection {
    server_object(server).search
}

/// The server's `mAttemptToRemovePlayerLock`.
pub fn server_attempt_lock(server: P) -> *mut EeTsSection {
    server_object(server).attempt
}

/// The server's `mFastSelectionLock` (the selection executes hold it).
pub fn server_fast_lock(server: P) -> *mut EeTsSection {
    server_object(server).fast
}

/// The client's `mFastSelectionLock`.
pub fn client_fast_lock(client: P) -> *mut EeTsSection {
    client_object(client).fast
}

/// EEServer's constructor body: the members, the fast selection, the three locks (search, fast selection, attempt).
pub fn ee_gamecpp_server_init(server: *mut c_void) {
    let s = server as P;
    // SAFETY: the server's plain tail, no C++ call while written
    unsafe {
        let t = &mut *crate::gamecpp::records::server_fields(s);
        server_members(t);
        server_reset_fast(t);
    }
    send_to_clear();
    sd::firewall_clear();
    let o = server_object(s);
    o.search = ee_ts_section_new();
    o.fast = ee_ts_section_new();
    o.attempt = ee_ts_section_new();
}

/// EEServer's destructor body: the threads stopped, the three locks released.
pub fn ee_gamecpp_server_drop(server: *mut c_void) {
    let s = server as P;
    ee_net::net::ffi_server::ee_net_sv_stop_threads(super::net::net(server).server);
    let o = server_object(s);
    // SAFETY: the locks the constructor made, not used again
    unsafe {
        ee_ts_section_free(o.search);
        ee_ts_section_free(o.fast);
        ee_ts_section_free(o.attempt);
    }
    send_to_clear();
    sd::firewall_clear();
}

/// EEClient's constructor body: the members, the fast selection, the lock.
pub fn ee_gamecpp_client_init(client: *mut c_void) {
    let c = client as P;
    // SAFETY: the client's plain tail, no C++ call while written
    unsafe {
        let t = &mut *crate::gamecpp::records::client_fields(c);
        client_members(t);
        client_reset_fast(t);
    }
    client_object(c).fast = ee_ts_section_new();
}

/// EEClient's destructor body.
pub fn ee_gamecpp_client_drop(client: *mut c_void) {
    let c = client as P;
    ee_net::net::ffi_client::ee_net_cl_stop_threads(super::net::net(client).client);
    // SAFETY: the lock the constructor made, not used again
    unsafe { ee_ts_section_free(client_object(c).fast) };
}

/// Allocates zeroed memory for `EEServer`/`EEClient` (shared with `EEServer::operator new` in `EEServer.h`).
pub fn ee_gamecpp_comms_alloc(size: usize) -> *mut c_void {
    // SAFETY: standard C allocator, zeroed
    unsafe { libc::calloc(1, size.max(1)) }
}

/// Frees memory allocated by `ee_gamecpp_comms_alloc`.
///
/// # Safety
/// `ptr` came from `ee_gamecpp_comms_alloc` (or is NULL) and is not used after.
pub unsafe fn ee_gamecpp_comms_free(ptr: *mut c_void) {
    if !ptr.is_null() {
        libc::free(ptr);
    }
}

/// `NESynchronousCommunications` 3-handle head (`mComms`, `mServer`, `mClient`).
#[repr(C)]
struct CommsHeadPtrs {
    comms: ee_net::net::ffi_comms::EeNetComms,
    server: ee_net::net::ffi_server::EeNetServer,
    client: ee_net::net::ffi_client::EeNetClient,
}

fn server_game_host_safe(
    ctx: usize,
    op: ee_net::net::ffi_server::EeNetSvOp,
    a: usize,
    b: usize,
    c: usize,
    d: usize,
) -> isize {
    // SAFETY: `ctx` is a live `EEServer` pointer.
    unsafe { ee_gamecpp_server_game_host(ctx as *mut c_void, op, a, b, c, d) }
}

fn server_mm_host_safe(ctx: usize, op: ee_net::net::ffi::EeNetMmOp, a: usize, b: usize, c: usize, d: usize) -> isize {
    // SAFETY: `ctx` is a live `EEServer` pointer.
    unsafe { ee_gamecpp_server_mm_host(ctx as *mut c_void, op, a, b, c, d) }
}

fn client_game_host_safe(
    ctx: usize,
    op: ee_net::net::ffi_client::EeNetClOp,
    a: usize,
    b: usize,
    c: usize,
    d: usize,
) -> isize {
    // SAFETY: `ctx` is a live `EEClient` pointer.
    unsafe { ee_gamecpp_client_game_host(ctx as *mut c_void, op, a, b, c, d) }
}

/// Allocates and constructs an `EEServer` (`new EEServer(...)`).
///
/// # Safety
/// `name` is a valid NUL-terminated string.
pub unsafe fn server_new(
    name: *const core::ffi::c_char,
    network_adapter: u32,
    ct: u32,
    pt: u32,
    allow_new: bool,
    announce: bool,
) -> *mut c_void {
    let raw = ee_gamecpp_comms_alloc(core::mem::size_of::<ServerObject>());
    let comms = ee_net::net::ffi_comms::ee_net_comms_new(ct as u32);
    let net = &mut *(raw as *mut CommsHeadPtrs);
    net.comms = comms;
    let (max_pts, min_pts, pt_thresh, max_ct, ct_up, ct_down) = super::global_objects::with_pref(|p| {
        (
            p.mMaxPTsPerSecond as u32,
            p.mMinPTsPerSecond as u32,
            100.0f32 / p.mPTRateTuningThreshold as f32,
            p.mMaxCTSendInterval as u32,
            p.mCTSendIntervalStepUp as u32,
            p.mCTSendIntervalStepDown as u32,
        )
    });
    let name_bytes = if name.is_null() { &b""[..] } else { core::ffi::CStr::from_ptr(name).to_bytes() };
    net.server = ee_net::net::ffi_server::ee_net_sv_new_game(
        raw as usize,
        server_game_host_safe,
        server_mm_host_safe,
        crate::lle::nemsg::queue_host_safe,
        crate::lle::nemsg::export_msg_bytes,
        crate::lle::nemsg::copy_xfer_block,
        comms,
        16,
        0x15e,
        0x3c,
        max_pts,
        min_pts,
        pt_thresh,
        max_ct,
        ct_up,
        ct_down,
        ct as u32,
        pt as u32,
        name_bytes,
        allow_new,
        announce,
        network_adapter as u32,
    );
    ee_gamecpp_server_init(raw);
    raw
}

/// Allocates and constructs an `EEClient` (`new EEClient`).
///
/// # Safety
/// Must be called on the main thread when the network subsystem is initialized.
pub unsafe fn client_new() -> *mut c_void {
    let raw = ee_gamecpp_comms_alloc(core::mem::size_of::<ClientObject>());
    let comms = ee_net::net::ffi_comms::ee_net_comms_new(0);
    let net = &mut *(raw as *mut CommsHeadPtrs);
    net.comms = comms;
    net.client = ee_net::net::ffi_client::ee_net_cl_new(
        raw as usize,
        client_game_host_safe,
        crate::lle::nemsg::queue_host_safe,
        crate::lle::nemsg::export_msg_bytes,
        crate::lle::nemsg::read_xfer_head,
        comms,
        true,
    );
    ee_gamecpp_client_init(raw);
    raw
}

/// Destroys and frees an `EEServer` or `EEClient` (`EEDeleteCommunications`).
///
/// # Safety
/// `comms` is NULL or a live `EEServer`/`EEClient` allocated via `ee_gamecpp_comms_alloc`.
pub unsafe fn comms_delete(comms: *mut c_void) {
    if comms.is_null() {
        return;
    }
    let net = &*(comms as *const CommsHeadPtrs);
    if net.server != 0 {
        ee_gamecpp_server_drop(comms);
        ee_net::net::ffi_server::ee_net_sv_free(net.server);
    } else {
        ee_gamecpp_client_drop(comms);
        ee_net::net::ffi_client::ee_net_cl_free(net.client);
    }
    ee_net::net::ffi_comms::ee_net_comms_free(net.comms);
    ee_gamecpp_comms_free(comms);
}

/// EEClient::ResetFastSelection.
pub fn ee_gamecpp_client_reset_fast(client: *mut c_void) {
    // SAFETY: the client's plain tail
    unsafe { client_reset_fast(&mut *crate::gamecpp::records::client_fields(client as P)) }
}

/// The session host as ee_sim's host type.
fn session_host(op: u32, call: &mut EeNetSessCall) -> i64 {
    // SAFETY: live call record passed by ee_netmsg_session
    unsafe { ee_gamecpp_session_host(op, (call as *mut EeNetSessCall).cast()) }
}

/// EESession: the server's (`server`) or client's member `what` (EE_NETMSG_SESS_DO_*) over the session host, in a
/// frame of its own (a join request's player and version for a connection request).
///
/// # Safety
/// `comms` is the live server or client; `player` and `version` are NULL or live for the call.
pub unsafe fn ee_gamecpp_session(
    comms: *mut c_void,
    server: bool,
    what: u32,
    a: i64,
    b: i64,
    c: i64,
    d: i64,
    player: *const c_void,
    version: *const c_void,
) -> i64 {
    let registers = [hp(O::OptionsPlayerNew, 0, &[]), hp(O::OptionsPlayerNew, 0, &[])];
    let mut frame =
        Frame { comms: comms as P, server, registers, player: player as P, version: version as P, protocol: 0 };
    let r = ee_netmsg_session(session_host, core::ptr::from_mut(&mut frame).cast(), server, what, a, b, c, d);
    for register in registers {
        h(O::OptionsPlayerDelete, register, &[]);
    }
    r
}

/// The session host's frame (was EEServer.cpp's EESessionFrame), one per EESession call: the communications object
/// and whether it is the server, the bodies' two lobby slot registers (EEGameOptionsPlayers), a join request's player
/// and version, protocol 0 for the slot info.
pub struct Frame {
    pub comms: P,
    pub server: bool,
    pub registers: [P; 2],
    pub player: P,
    pub version: P,
    pub protocol: P,
}

/// The frame the session host was handed.
pub fn with_frame<R>(f: P, op: impl FnOnce(&mut Frame) -> R) -> R {
    // SAFETY: the live frame of the current ee_gamecpp_session call (the host's context)
    op(unsafe { &mut *(f as *mut Frame) })
}

/// A frame's register: 0, 1, or the join request's player (EE_NETMSG_SESS_R_IN).
pub fn register(f: P, r: i64) -> P {
    with_frame(f, |frame| {
        if r == ee_sim::netmsg::session::EE_NETMSG_SESS_R_IN {
            frame.player
        } else {
            frame.registers[r as usize]
        }
    })
}

/// A lobby slot player's plain members.
///
/// # Safety
/// `player` is a live EEGameOptionsPlayer; no C++ call while the reference is held.
unsafe fn fields<'a>(player: P) -> &'a mut EeAppOptionsPlayerFields {
    &mut *crate::gamecpp::records::opt_player_fields(player)
}

/// A client's connection request (firewall flag, version, name, binary checksum) on the server: its player (team 0,
/// human, the default citizens, no ping, not ready), its firewall flag, then the request checked and answered
/// (ProcessConnectionRequest); the request released.
pub fn take_connection_request(server: P, request: P) {
    let player = Owned::new(O::OptionsPlayerNew, O::OptionsPlayerDelete);
    wstr::assign_from(sd::player_name_of(player.0), sd::record_string(request, 2));
    let citizens = citizens_default();
    // SAFETY: the new player's plain members
    unsafe {
        let r = fields(player.0);
        r.mTeam = 0;
        r.mType = 1;
        r.mStartingCitizens = citizens as u32;
        r.mPing = 0.0;
        r.mIsReady = false;
    }
    let origin = i64::from(crate::lle::nemsg::originating_slot(request));
    let behind_firewall = crate::lle::netrecord::value(&mut crate::lle::netrecord::Native, request, 0) != 0;
    sd::firewall_insert(origin as u8, behind_firewall);
    let version = WStr::new();
    wstr::assign_from(version.0, sd::record_string(request, 1));
    // the request's fourth member, the binary checksum
    let checksum = crate::lle::netrecord::value(&mut crate::lle::netrecord::Native, request as usize, 3) as u32 as i64;
    // SAFETY: the server, the player and the version live through the call
    unsafe {
        ee_gamecpp_session(
            server as *mut c_void,
            true,
            EE_NETMSG_SESS_DO_CONNECTION_REQUEST,
            origin,
            checksum,
            0,
            0,
            player.0 as *const c_void,
            version.0 as *const c_void,
        );
    }
    crate::lle::nemsg::release(request);
}

/// The connection response (error, send-to slot, lobby slot) sent to `slot` from the server's, the slot forgotten
/// after it when `unregister`.
pub fn send_connection_response(server: P, slot: i64, error: i64, send_to: i64, ui_slot: i64, unregister: bool) {
    let response = sd::new_connection_response(server, error, send_to, ui_slot);
    crate::lle::nemsg::set_originating_slot(response as usize, SLOT_SERVER);
    let engine = super::net::net(server as *const c_void).server;
    ee_net::net::ffi_server::ee_net_sv_send_message_to(engine, slot as u8, response, true);
    crate::lle::nemsg::release(response);
    if unregister {
        ee_net::net::ffi_server::ee_net_sv_unregister_slot(engine, slot as u8);
    }
}

/// A lobby slot's player options sent to everyone (a copy of the plain members and the name; the loaded type, the
/// local flag and the transfer id as a new player has them), then the slot's line refreshed.
pub fn send_full_player_information(server: P, options: P) {
    let player = Owned::new(O::OptionsPlayerNew, O::OptionsPlayerDelete);
    // SAFETY: two live players' plain members, no C++ call while held
    let slot = unsafe {
        let from = *fields(options);
        let to = fields(player.0);
        to.mType = from.mType;
        to.mColor = from.mColor;
        to.mTeam = from.mTeam;
        to.mStartingCitizens = from.mStartingCitizens;
        to.mPing = from.mPing;
        to.mIsReady = from.mIsReady;
        to.mSlot = from.mSlot;
        to.mB36 = from.mB36;
        to.mEngine = from.mEngine;
        to.mSlot
    };
    sd::player_name_copy(player.0, options);
    let info = new_player_info(player.0);
    super::net::net(server as *const c_void).local_input(info as *mut c_void, SS_SLOT_NONE as u8);
    super::msg_direct::ui_lobby_update_player(slot as i64, 8);
}

/// `EENewFullPlayer(player, player.mName)`: a lobby slot player's message.
pub fn new_player_info(player: P) -> P {
    // SAFETY: a live player's plain members and name
    unsafe {
        super::mrecord::ee_gamecpp_new_full_player(
            crate::gamecpp::records::opt_player_fields(player),
            sd::player_name_of(player) as *const c_void,
        ) as P
    }
}

/// EEServer::RefuseClient: the client removed from its lobby slot (removed-by-host response), its slot forgotten and
/// the slot's info sent again.
///
/// # Safety
/// `server` and `player` are live.
pub unsafe fn ee_gamecpp_server_refuse(server: *mut c_void, player: *mut c_void) {
    let (s, p) = (server as P, player as P);
    let slot = fields(p).mSlot as i64;
    let send_to = ee_gamecpp_server_send_to_slot(slot as u8) as i64;
    send_connection_response(s, send_to, CONNECTION_REMOVED_BY_HOST, SS_SLOT_NONE, 0xff, true);
    send_to_erase(slot as u8);
    send_full_player_information(s, p);
}

/// A human slot's connection quality sent to everyone (under the options' read lock).
pub fn send_ping_stat(server: P, player: i64, ping: f32) {
    super::msg_direct::lobby_read_lock();
    // SAFETY: the options' slot's plain members, read under the lock
    let kind = unsafe { (*sd::lobby_player_fields(player)).mType };
    if kind == 1 || kind == 2 {
        // kMessageUpdatePingStat {(unsigned char) player, the ping (a float)} to the server's local input
        let values = [
            super::mrecord::EeGamecppMrValue::integer(player as u8 as i64),
            super::mrecord::EeGamecppMrValue {
                floats: [ping, 0.0, 0.0],
                is_float: true,
                ..super::mrecord::EeGamecppMrValue::integer(0)
            },
        ];
        let message =
            super::mrecord::new_record(ee_sim::message_ids::EEMessageID::kMessageUpdatePingStat as u8, &values);
        super::net::net(server as *const c_void).local_input(message as *mut c_void, 0xff);
    }
    super::msg_direct::lobby_read_unlock();
}

/// EEServer::HandleXferStatus: a file transfer's progress sent for the lobby slot of the network slot.
pub fn ee_gamecpp_server_xfer_status(server: *mut c_void, slot: u8, percent: u8, xfer_id: u32, status: u8) {
    let s = server as P;
    let player = lobby_slot(slot) as i64;
    // ProcessLocalUserInput(new NEMRecord(kNetMessageXferStatus, {player, percent, id, status}), kSlotNone)
    let values = [player as u8 as u32, percent as u32, xfer_id, status as u32];
    let message = crate::lle::nemsg::make_fixed(
        ee_net::msgid::NEMessageID::kNetMessageXferStatus as u8,
        values.as_ptr(),
        values.len(),
    );
    super::net::net(s as *const c_void).local_input(message as *mut c_void, 0xff);
}

// ---- the engine's calls out to the game (were NESynchronousServer::GameHost<EEServer>,
// GameMessageManagerHost<EEServer> and EEClient::Host over EEServer's and EEClient's one-line members)

/// The session member `what` on the communications object `comms` (the server's when `server`), no join request.
fn session(comms: *mut c_void, server: bool, what: u32, a: i64, b: i64, c: i64, d: i64) -> i64 {
    // SAFETY: the engine's live server or client
    unsafe { ee_gamecpp_session(comms, server, what, a, b, c, d, std::ptr::null(), std::ptr::null()) }
}

/// `IsPlayerPresent`: a world player index that holds a player.
fn player_present(player: u8) -> bool {
    (player as u32) < crate::gamecpp::records::g_rts().mNumPlayers
        && crate::gamecpp::records::g_player(player as usize) != 0
}

/// `gWorldTable.GetLongValue(kWorldStartingCitizensDefault)`.
pub fn citizens_default() -> i64 {
    let row = ee_data::world_constants::EEWorldConstant::kWorldStartingCitizensDefault as u32;
    ee_data::tables::ee_data_world_entry(row).mLongValue as u32 as i64
}

/// `kSlotServer`.
pub const SLOT_SERVER: u8 = 0xfe;

/// `GetPlayerSendToSlot`: a world player's network slot, 0xff when the player is not present.
pub fn player_send_to_slot(player: u8) -> u8 {
    if player_present(player) {
        super::message::prts(crate::gamecpp::records::g_player(player as usize)).mSlot
    } else {
        0xff
    }
}

/// `ExecuteRemovePlayer` on `gCommunications` (the server's or the client's): a player left.
pub fn remove_player(player: u8, booted: bool, out_of_synch: bool, exiting: bool) {
    let comms = super::globals::get!(gCommunications) as *mut c_void;
    let server = super::net::net(comms).server != 0;
    session(comms, server, EE_NETMSG_SESS_DO_REMOVE, player as i64, booted as i64, out_of_synch as i64, exiting as i64);
}

/// The server's calls out to the game (`EeNetSvHostFn`, the context the `EEServer`), then the engine's
/// (ee_lle_ne_server_host).
///
/// # Safety
/// `server` is the live `EEServer`; the arguments as each op of `EeNetSvOp` says.
pub unsafe fn ee_gamecpp_server_game_host(
    server: *mut c_void,
    op: ee_net::net::ffi_server::EeNetSvOp,
    a: usize,
    b: usize,
    c: usize,
    d: usize,
) -> isize {
    use ee_net::net::ffi_server::EeNetSvOp as S;
    let s = server;
    match op {
        S::BootPlayer => {
            session(s, true, EE_NETMSG_SESS_DO_BOOT, a as u8 as i64, (b != 0) as i64, (c != 0) as i64, 0);
            0
        }
        // ServerSlot28: the world has no teams
        S::ServerSlot28 => (teams_ffi::count() == 0) as isize,
        S::IsMigrating => with_server_tail(s as P, |t| t.mIsMigrating) as isize,
        S::BeforeRemovingPlayers => 0,
        S::HandleReconnectWaitTimedOut => {
            session(s, true, EE_NETMSG_SESS_DO_RECONNECT_TIMED_OUT, 0, 0, 0, 0);
            0
        }
        S::PlayerSendToSlot => isize::from(player_send_to_slot(a as u8)),
        S::FilterPlayerInput => (session(s, true, EE_NETMSG_SESS_DO_FILTER, a as i64, 0, 0, 0) != 0) as isize,
        S::PrepareLocalInput => {
            session(s, true, EE_NETMSG_SESS_DO_LOCAL_INPUT, a as i64, 0, 0, 0);
            0
        }
        S::IsPlayerPresent => player_present(a as u8) as isize,
        // the slots (a, b of them) and the warning flag
        S::ReportLaggers => {
            session(
                s,
                true,
                EE_NETMSG_SESS_DO_LAGGERS,
                if b == 0 { 0 } else { a as i64 },
                b as i64,
                (c != 0) as i64,
                0,
            );
            0
        }
        S::ProcessSystemMessage => {
            session(s, true, EE_NETMSG_SESS_DO_SYSTEM_MESSAGE, a as i64, 0, 0, 0);
            0
        }
        // the messages: ee_game lle nemsg.rs
        // SAFETY: the caller's arguments
        _ => unsafe { crate::lle::nemsg::ee_lle_ne_server_host(server, op, a, b, c, d) },
    }
}

/// The server's message manager's calls out to the game (`EeNetMmHostFn`), then the engine's (ee_lle_ne_mm_host).
///
/// # Safety
/// As [`ee_gamecpp_server_game_host`], with `EeNetMmOp`'s arguments.
pub unsafe fn ee_gamecpp_server_mm_host(
    server: *mut c_void,
    op: ee_net::net::ffi::EeNetMmOp,
    a: usize,
    b: usize,
    c: usize,
    d: usize,
) -> isize {
    use ee_net::net::ffi::EeNetMmOp as M;
    match op {
        M::ProcessSystemMessage => {
            session(server, true, EE_NETMSG_SESS_DO_SYSTEM_MESSAGE, a as i64, 0, 0, 0);
            0
        }
        M::XferStatus => {
            ee_gamecpp_server_xfer_status(server, a as u8, b as u8, c as u32, d as u8);
            0
        }
        // a transfer's file spec, the manager's own copy (FSFileSpec's copy constructor: the names, closed, read)
        M::FileClone => sd::file_clone(a as P) as isize,
        M::FileFree => {
            sd::file_free(a as P);
            0
        }
        // the messages, the responses, the file's reads: ee_game lle nemsg.rs
        // SAFETY: the caller's arguments
        _ => unsafe { crate::lle::nemsg::ee_lle_ne_mm_host(server, op, a, b, c, d) },
    }
}

/// The client's calls out to the game (`EeNetClHostFn`, the context the `EEClient`), then the engine's
/// (ee_lle_ne_client_host).
///
/// # Safety
/// `client` is the live `EEClient`; the arguments as each op of `EeNetClOp` says.
pub unsafe fn ee_gamecpp_client_game_host(
    client: *mut c_void,
    op: ee_net::net::ffi_client::EeNetClOp,
    a: usize,
    b: usize,
    c: usize,
    d: usize,
) -> isize {
    use ee_net::net::ffi_client::EeNetClOp as C;
    let do_session = |what: u32, x: i64| {
        session(client, false, what, x, 0, 0, 0);
        0
    };
    match op {
        // the local file of an incoming transfer (NULL: a short name, an unknown extension, the file there)
        C::CreateXferFile => {
            // SAFETY: the transfer's NUL-terminated name
            let name = unsafe { std::ffi::CStr::from_ptr(a as *const std::ffi::c_char) };
            let mut wide = EeUWideStringObj::from_bytes(name.to_bytes());
            let file = super::server::ee_gamecpp_client_xfer_file(core::ptr::from_ref(&wide).cast(), b as u32);
            // SAFETY: the name made above, not kept by the call
            unsafe { wide.free() };
            file as isize
        }
        // a server migration in progress
        C::IsPlaybackRecordingSession => with_client_tail(client as P, |t| t.mIsMigrating) as isize,
        // the network adapter preference (gNetworkAdapter)
        // SAFETY: the preference's place in gGamePreferences
        C::ConnectTimeout => unsafe { *(super::global_objects::gNetworkAdapter.0 as *const u32) as isize },
        // 0xff until the server accepts it
        C::ClientSlot => with_client_tail(client as P, |t| t.mUISlotNumber) as isize,
        // set once booted
        C::IgnoreConnectionTimeout => with_client_tail(client as P, |t| t.mIgnoreConnectionTimeout) as isize,
        // 0 could not connect (back to the game list), 1 connecting, 4 connecting with retries
        C::SetConnectionState => do_session(EE_NETMSG_SESS_DO_CONNECTION_STATE, a as u32 as i32 as i64),
        C::HandleMessage => do_session(EE_NETMSG_SESS_DO_CLIENT_MESSAGE, a as i64),
        C::HandleUserInput => do_session(EE_NETMSG_SESS_DO_LOCAL_INPUT, a as i64),
        C::HandleConnectionLost => do_session(EE_NETMSG_SESS_DO_CONNECTION_LOST, 0),
        C::HandleStartGame => do_session(EE_NETMSG_SESS_DO_START_GAME, 0),
        C::HandleStopGame => 0,
        C::HandleConnectionTimeoutWarning => {
            super::server::ee_gamecpp_client_timeout_warning(a as u32);
            0
        }
        // the transfer's file spec (CreateXferFile's)
        C::FsFree => {
            sd::file_free(a as P);
            0
        }
        // the messages, the file: ee_game lle nemsg.rs
        // SAFETY: the caller's arguments
        _ => unsafe { crate::lle::nemsg::ee_lle_ne_client_host(client, op, a, b, c, d) },
    }
}

/// The communications object (the server or the client) of a session frame.
pub fn frame_server(f: P) -> P {
    with_frame(f, |fr| fr.comms)
}

#[cfg(test)]
mod tests {
    use super::super::server::SS_SLOT_SERVER;
    use super::*;

    #[test]
    fn the_send_to_slots_keep_the_maps_order_and_first_insert() {
        send_to_clear();
        assert_eq!(ee_gamecpp_server_send_to_slot(3), 0xff);
        assert_eq!(lobby_slot(7), 0);
        send_to_insert(5, 7);
        send_to_insert(2, 7);
        send_to_insert(5, 9);
        assert_eq!(ee_gamecpp_server_send_to_slot(5), 7);
        assert_eq!(lobby_slot(7), 2);
        send_to_erase(2);
        assert_eq!(lobby_slot(7), 5);
        send_to_clear();
        assert_eq!(ee_gamecpp_server_send_to_slot(5), 0xff);
    }

    #[test]
    fn the_tails_have_the_cpp_offsets() {
        assert_eq!(std::mem::offset_of!(EeGamecppServerTail, mVoteEdict), 256);
        assert_eq!(std::mem::offset_of!(EeGamecppServerTail, mLagMask), 262);
        assert_eq!(std::mem::offset_of!(EeGamecppServerTail, mNumVotes), 264);
        assert_eq!(std::mem::offset_of!(EeGamecppServerTail, mNumDroppedLoaders), 267);
        assert_eq!(std::mem::offset_of!(EeGamecppServerTail, mFastSelection), 268);
        assert_eq!(std::mem::offset_of!(EeGamecppServerTail, mU348), 284);
        assert_eq!(std::mem::offset_of!(EeGamecppServerTail, mHasLeftGame), 288);
        assert_eq!(std::mem::offset_of!(EeGamecppClientTail, mUISlotNumber), 1);
        assert_eq!(std::mem::offset_of!(EeGamecppClientTail, mUF2), 18);
        assert_eq!(std::mem::offset_of!(EeGamecppClientTail, mIsExecutingSelection), 20);
        assert_eq!(std::mem::offset_of!(EeGamecppClientTail, mWasBooted), 27);
    }

    #[test]
    fn the_constructors_set_what_the_cpp_set() {
        let mut t: EeGamecppServerTail = unsafe { std::mem::zeroed() };
        t.mVoted[7] = true;
        t.mVoteEdict = 3;
        t.mHasLeftGame = true;
        t.mFastSelection[15] = 9;
        t.mIsExecutingSelection = true;
        server_members(&mut t);
        server_reset_fast(&mut t);
        assert!(!t.mVoted.iter().any(|&v| v));
        assert_eq!(
            (t.mVoteEdict, t.mHasLeftGame, t.mFastSelection, t.mIsExecutingSelection),
            (0, false, [0; 16], false)
        );
        let mut c: EeGamecppClientTail = unsafe { std::mem::zeroed() };
        c.mWasBooted = true;
        c.mFastSelectionID = 4;
        client_members(&mut c);
        client_reset_fast(&mut c);
        assert_eq!(
            (c.mUISlotNumber, c.mAllowServerMigration, c.mWasBooted, c.mFastSelectionID),
            (0xff, true, false, 0)
        );
    }

    #[test]
    fn the_free_slot_is_the_first_empty_below_the_maximum() {
        assert_eq!(free_player_slot(4, |i| i < 2), 2);
        assert_eq!(free_player_slot(4, |_| true), 0xff);
        assert_eq!(free_player_slot(0, |_| false), 0xff);
        assert_eq!(free_player_slot(3, |_| false), 0);
    }

    #[test]
    fn the_slot_constants_are_the_engine_s() {
        assert_eq!((SS_SLOT_SERVER, SS_SLOT_NONE, CONNECTION_REMOVED_BY_HOST), (0xfe, 0xff, 5));
    }
}
