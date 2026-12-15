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

use ee_base::ts::safe::OwnedSection;
use ee_sim::netmsg::session::{self as logic, client_record, server_record};
use ee_sim::world::farm_orders::FarmOrders;
use ee_sim::world::game_hooks::SharedWorld;
use std::sync::{Arc, Weak};

use super::net::Net;
use super::server::SS_SLOT_NONE;
use super::server_direct as sd;
use super::wstr;
use super::P;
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

use ee_sim::netmsg::bodies::LoadingReplies;

enum Role {
    Server(Box<EeGamecppServerTail>, LoadingReplies),
    Client(EeGamecppClientTail),
}

// Keep the exact client/server generation. Numeric ee_net slots can be
// recycled when a client is replaced by a migrated server.
enum FarmTransport {
    Server(Weak<ee_net::net::server::Server<ee_net::net::ffi_server::SvFfiHost>>),
    Client(Weak<ee_net::net::client::Client<ee_net::net::ffi_client::ClFfiHost>>),
}

impl FarmOrders for FarmTransport {
    fn replant(&self, unit_id: u32) {
        // Both transports consume the record, even on rejection. Allocate
        // only once the owning transport has been retained for the call.
        let message = || {
            super::mrecord::new_record(
                ee_sim::message_ids::EEMessageID::kMessageReplantFarms as u8,
                &[super::mrecord::EeGamecppMrValue::integer(i64::from(unit_id))],
            )
        };
        match self {
            Self::Server(weak) => {
                if let Some(server) = weak.upgrade() {
                    server.process_local_user_input(message(), 0xff);
                }
            }
            Self::Client(weak) => {
                if let Some(client) = weak.upgrade() {
                    client.process_user_input(message(), 0xff, false);
                }
            }
        }
    }
}

fn publish(id: P, transport: FarmTransport) {
    let owner: Arc<dyn FarmOrders> = Arc::new(transport);
    let mut table = sessions();
    let session = table.live.get_mut(&id).expect("new session");
    assert!(!session.closing);
    let shared = session.world.upgrade().expect("publishing a live game");
    session.farms = Some(owner.clone());
    super::globals::set!(gCommunications, core::ptr::without_provenance_mut::<c_void>(id));
    shared.farms.register(&owner);
}

fn detach(id: P) {
    let registration = sessions().live.get_mut(&id).and_then(|s| Some((s.farms.take()?, s.world.upgrade()?)));
    if let Some((owner, world)) = registration {
        world.farms.unregister(&owner);
    }
}

pub(crate) fn clear_communications() {
    let id = super::globals::swap!(gCommunications, core::ptr::null_mut());
    detach(id as P);
}

struct Session {
    world: Weak<SharedWorld>,
    random: Arc<ee_base::random::RandomStream>,
    farms: Option<Arc<dyn FarmOrders>>,
    net: Net,
    role: Role,
    closing: bool,
}

// Network callbacks receive a session ID. Register it before creating the
// transport, and keep it live until the worker threads and callbacks stop.
// IDs never reuse a previous session's slot, even if ee_net reuses its own.
struct Sessions {
    next: P,
    live: BTreeMap<P, Session>,
}

fn sessions() -> MutexGuard<'static, Sessions> {
    static SESSIONS: Mutex<Sessions> = Mutex::new(Sessions { next: 1, live: BTreeMap::new() });
    SESSIONS.lock().unwrap_or_else(|e| e.into_inner())
}

fn create_session(comms: usize, role: Role) -> (P, Arc<ee_sim::app::capture::Recording>) {
    let shared = crate::sim_world::shared();
    (sessions().insert(comms, role, &shared), shared.recording.clone())
}

impl Sessions {
    fn insert(&mut self, comms: usize, role: Role, shared: &Arc<SharedWorld>) -> P {
        let session = Session {
            world: Arc::downgrade(shared),
            random: shared.random.clone(),
            net: Net { comms, server: 0, client: 0 },
            role,
            closing: false,
            farms: None,
        };
        let id = self.next;
        self.next = id.checked_add(1).expect("session IDs exhausted");
        self.live.insert(id, session);
        id
    }
}

pub(super) fn handles(id: P) -> Net {
    sessions().live.get(&id).map(|s| s.net).unwrap_or_default()
}

// Read and update plain fields only. Do not invoke network callbacks here.
pub fn with_server_tail<R>(server: P, f: impl FnOnce(&mut EeGamecppServerTail) -> R) -> R {
    let mut table = sessions();
    let session = table.live.get_mut(&server).expect("server session is live");
    let Role::Server(fields, _) = &mut session.role else { panic!("expected server session") };
    f(fields)
}

pub(super) fn with_replies<R>(server: P, edit: impl FnOnce(&mut LoadingReplies) -> R) -> Option<R> {
    let mut table = sessions();
    let Role::Server(_, replies) = &mut table.live.get_mut(&server)?.role else { return None };
    Some(edit(replies))
}

pub fn with_client_tail<R>(client: P, f: impl FnOnce(&mut EeGamecppClientTail) -> R) -> R {
    let mut table = sessions();
    let session = table.live.get_mut(&client).expect("client session is live");
    let Role::Client(fields) = &mut session.role else { panic!("expected client session") };
    f(fields)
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

// Never borrow the mutable communications record to acquire a lock. The
// network threads share these sections and stop before their removal.
#[derive(Clone, Copy, Eq, Ord, PartialEq, PartialOrd)]
pub(super) enum SessionLock {
    Fast,
    Search,
    Attempt,
}

static LOCKS: Mutex<BTreeMap<(P, SessionLock), Arc<OwnedSection>>> = Mutex::new(BTreeMap::new());

fn install_locks(key: P, kinds: &[SessionLock]) {
    for &kind in kinds {
        let section = Arc::new(OwnedSection::default());
        let previous = LOCKS.lock().unwrap().insert((key, kind), section);
        assert!(previous.is_none());
    }
}

fn remove_locks(key: P) {
    LOCKS.lock().unwrap().retain(|&(id, _), _| id != key);
}

pub(super) fn session_lock(key: P, kind: SessionLock, enter: bool) {
    // Drop the table lock before blocking so the owner can leave.
    let section = LOCKS.lock().unwrap().get(&(key, kind)).cloned().expect("session lock is live");
    if enter {
        section.enter();
    } else {
        section.leave();
    }
}

/// EEServer's constructor body: the members, the fast selection, the three locks (search, fast selection, attempt).
fn server_init(s: P) {
    with_server_tail(s, |t| {
        server_members(t);
        server_reset_fast(t);
    });
    send_to_clear();
    sd::firewall_clear();
    install_locks(s, &[SessionLock::Search, SessionLock::Fast, SessionLock::Attempt]);
}

/// EEServer's destructor body: the threads stopped, the three locks released.
fn server_drop(s: P) {
    ee_net::net::ffi_server::ee_net_sv_stop_threads(handles(s).server);
    remove_locks(s);
    send_to_clear();
    sd::firewall_clear();
}

/// EEClient's constructor body: the members, the fast selection, the lock.
fn client_init(c: P) {
    with_client_tail(c, |t| {
        client_members(t);
        client_reset_fast(t);
    });
    install_locks(c, &[SessionLock::Fast]);
}

/// EEClient's destructor body.
fn client_drop(c: P) {
    ee_net::net::ffi_client::ee_net_cl_stop_threads(handles(c).client);
    remove_locks(c);
}

/// Allocate the server before installing its network callbacks.
pub fn server_new(name: &[u8], network_adapter: u32, ct: u32, pt: u32, allow_new: bool, announce: bool) {
    let comms = ee_net::net::ffi_comms::ee_net_comms_new(ct);
    let (id, recording) = create_session(comms, Role::Server(Box::new(server_record()), LoadingReplies::default()));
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
    let name_bytes = name.split(|&byte| byte == 0).next().unwrap_or_default();
    let server = ee_net::net::ffi_server::ee_net_sv_new_game(
        id,
        ee_net::net::ffi_server::ServerCallbacks {
            call: server_game_host,
            report_laggers: |server, slots, warning| {
                ee_sim::netmsg::session::report_laggers(&mut Frame::new(server, true), slots, warning);
            },
        },
        server_mm_host,
        crate::lle::nemsg::queue_host,
        crate::lle::nemsg::message_io(recording),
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
    sessions().live.get_mut(&id).expect("new session").net.server = server;
    server_init(id);
    publish(id, FarmTransport::Server(ee_net::net::ffi_server::downgrade(server)));
}

/// Allocates and constructs an `EEClient` (`new EEClient`).
///
/// # Safety
/// Must be called on the main thread when the network subsystem is initialized.
pub fn client_new() {
    let comms = ee_net::net::ffi_comms::ee_net_comms_new(0);
    let (id, recording) = create_session(comms, Role::Client(client_record()));
    let client = ee_net::net::ffi_client::ee_net_cl_new(
        id,
        client_game_host,
        crate::lle::nemsg::queue_host,
        crate::lle::nemsg::message_io(recording),
        comms,
        true,
    );
    sessions().live.get_mut(&id).expect("new session").net.client = client;
    client_init(id);
    publish(id, FarmTransport::Client(ee_net::net::ffi_client::downgrade(client)));
}

fn begin_close(id: P) -> Option<(Net, bool)> {
    let mut table = sessions();
    let session = table.live.get_mut(&id)?;
    if session.closing {
        return None;
    }
    session.closing = true;
    Some((session.net, matches!(session.role, Role::Server(..))))
}

/// Stop workers without holding the session table. A nested delete during
/// disconnection cannot free the handles a second time.
pub fn comms_delete(id: P) {
    let Some((net, server)) = begin_close(id) else { return };
    detach(id);
    if server {
        server_drop(id);
        ee_net::net::ffi_server::ee_net_sv_free(net.server);
    } else {
        client_drop(id);
        ee_net::net::ffi_client::ee_net_cl_free(net.client);
    }
    sessions().live.remove(&id);
    ee_net::net::ffi_comms::ee_net_comms_free(net.comms);
}

/// EEClient::ResetFastSelection.
pub fn ee_gamecpp_client_reset_fast(client: P) {
    with_client_tail(client, client_reset_fast);
}

pub(super) struct Frame {
    pub comms: P,
    pub server: bool,
    pub incoming: logic::LobbyPlayer,
    pub version: Vec<u8>,
    pub protocol: P,
}

impl Frame {
    /// Retain the transport's world for one message, without holding the
    /// session table across dispatch or a reentrant disconnect.
    pub(super) fn message_world(&self, active: &Arc<SharedWorld>) -> Option<Arc<SharedWorld>> {
        let world = sessions().live.get(&self.comms)?.world.upgrade()?;
        Arc::ptr_eq(&world, active).then_some(world)
    }

    /// Draw only from the game that registered this transport. A trace
    /// observer may inspect the session table or trigger a disconnect.
    pub(super) fn start_draw(&self) {
        let random = sessions().live.get(&self.comms).map(|s| s.random.clone());
        if let Some(random) = random {
            random.generate_int(0, i32::MAX);
        }
    }

    fn session(&mut self) -> logic::Session<'_, Self> {
        let server = self.server;
        logic::Session::new(self, server)
    }

    pub(super) fn new(comms: P, server: bool) -> Self {
        let incoming = logic::LobbyPlayer { fields: crate::app::game_options::player_default(), name: Vec::new() };
        Self { comms, server, incoming, version: Vec::new(), protocol: 0 }
    }
}

/// A client's connection request (firewall flag, version, name, binary checksum) on the server: its player (team 0,
/// human, the default citizens, no ping, not ready), its firewall flag, then the request checked and answered
/// (ProcessConnectionRequest); the request released.
pub fn take_connection_request(server: P, request: P) {
    let mut frame = Frame::new(server, true);
    let incoming = &mut frame.incoming;
    incoming.name = crate::lle::netrecord::string(request, 2);
    incoming.fields.mTeam = 0;
    incoming.fields.mType = 1;
    incoming.fields.mStartingCitizens = citizens_default();
    incoming.fields.mPing = 0.0;
    incoming.fields.mIsReady = false;
    let origin = crate::lle::nemsg::originating_slot(request);
    sd::firewall_insert(origin, crate::lle::netrecord::value(request, 0) != 0);
    frame.version = crate::lle::netrecord::string(request, 1);
    let checksum = crate::lle::netrecord::value(request, 3) as u32;
    logic::connection_request(&mut frame.session(), i64::from(origin), i64::from(checksum));
    crate::lle::nemsg::release(request);
}

/// The connection response (error, send-to slot, lobby slot) sent to `slot` from the server's, the slot forgotten
/// after it when `unregister`.
pub fn send_connection_response(server: P, slot: i64, error: i64, send_to: i64, ui_slot: i64, unregister: bool) {
    let response = sd::new_connection_response(server, error, send_to, ui_slot);
    crate::lle::nemsg::set_originating_slot(response as usize, SLOT_SERVER);
    let engine = handles(server).server;
    ee_net::net::ffi_server::ee_net_sv_send_message_to(engine, slot as u8, response, true);
    crate::lle::nemsg::release(response);
    if unregister {
        ee_net::net::ffi_server::ee_net_sv_unregister_slot(engine, slot as u8);
    }
}

/// A lobby slot's player options sent to everyone (a copy of the plain members and the name; the loaded type, the
/// local flag and the transfer id as a new player has them), then the slot's line refreshed.
pub fn send_full_player_information(server: P, options: P) {
    let from = *super::records::opt_player_mut(options);
    let player = EeAppOptionsPlayerFields {
        mType: from.mType,
        mColor: from.mColor,
        mTeam: from.mTeam,
        mStartingCitizens: from.mStartingCitizens,
        mPing: from.mPing,
        mIsReady: from.mIsReady,
        mSlot: from.mSlot,
        mB36: from.mB36,
        mEngine: from.mEngine,
        ..crate::app::game_options::player_default()
    };
    let name = wstr::bytes(sd::player_name_of(options));
    let info = super::mrecord::new_full_player(&player, &name);
    handles(server).local_input(info, SS_SLOT_NONE as u8);
    super::msg_direct::ui_lobby_update_player(i64::from(player.mSlot), 8);
}

/// `EENewFullPlayer(player, player.mName)`: a lobby slot player's message.
pub fn new_player_info(player: P) -> P {
    let name = wstr::bytes(sd::player_name_of(player));
    let fields = *super::records::opt_player_mut(player);
    super::mrecord::new_full_player(&fields, &name)
}

/// Send the removal response and unregister the network slot before refreshing the lobby.
#[cfg(not(test))]
pub(crate) fn refuse_slot(server: P, slot: u8) {
    let send_to = ee_gamecpp_server_send_to_slot(slot);
    send_connection_response(server, i64::from(send_to), CONNECTION_REMOVED_BY_HOST, SS_SLOT_NONE, 0xff, true);
    send_to_erase(slot);
}

/// A human slot's connection quality sent to everyone (under the options' read lock).
pub fn send_ping_stat(server: P, player: i64, ping: f32) {
    super::msg_direct::lobby_read_lock();
    // SAFETY: the options' slot's plain members, read under the lock
    let kind = super::records::opt_player_mut(sd::lobby_player(player)).mType;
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
        handles(server).local_input(message, 0xff);
    }
    super::msg_direct::lobby_read_unlock();
}

/// EEServer::HandleXferStatus: a file transfer's progress sent for the lobby slot of the network slot.
fn server_xfer_status(server: P, slot: u8, percent: u8, xfer_id: u32, status: u8) {
    let s = server as P;
    let player = lobby_slot(slot) as i64;
    // ProcessLocalUserInput(new NEMRecord(kNetMessageXferStatus, {player, percent, id, status}), kSlotNone)
    let values = [player as u8 as u32, percent as u32, xfer_id, status as u32];
    let message = crate::lle::nemsg::make_fixed(ee_net::msgid::NEMessageID::kNetMessageXferStatus as u8, &values);
    handles(s).local_input(message, 0xff);
}

// ---- the engine's calls out to the game (were NESynchronousServer::GameHost<EEServer>,
// GameMessageManagerHost<EEServer> and EEClient::Host over EEServer's and EEClient's one-line members)

/// Each entry owns its scratch player registers through nested session calls.
pub(crate) fn boot(server: P, slot: i64, booted: bool, exiting: bool) {
    logic::boot(&mut Frame::new(server, true).session(), slot, booted, exiting);
}
pub(crate) fn reconnect_wait_timed_out(server: P) {
    logic::reconnect_wait_timed_out(&mut Frame::new(server, true).session());
}
pub(super) fn send_slot_info(server: P) {
    logic::send_slot_info(&mut Frame::new(server, true).session());
}

/// `IsPlayerPresent`: a world player index that holds a player.
fn player_present(player: u8) -> bool {
    (player as u32) < crate::gamecpp::records::g_rts().mNumPlayers
        && crate::gamecpp::records::g_player(player as usize) != 0
}

/// `gWorldTable.GetLongValue(kWorldStartingCitizensDefault)`.
pub fn citizens_default() -> u32 {
    let row = ee_data::world_constants::EEWorldConstant::kWorldStartingCitizensDefault as u32;
    ee_data::tables::ee_data_world_entry(row).mLongValue as u32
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
    let comms = super::globals::get!(gCommunications) as P;
    let server = handles(comms).is_server();
    let mut frame = Frame::new(comms, server);
    if server {
        logic::server_remove(&mut frame.session(), i64::from(player), booted, out_of_synch, exiting);
    } else {
        logic::client_remove(&mut frame.session(), i64::from(player), out_of_synch, exiting);
    }
}

/// The server's calls out to the game (`ServerCallbacks`, the context the `EEServer`), then the engine's
/// (the engine messages).
fn server_game_host(
    server: P,
    op: ee_net::net::ffi_server::EeNetSvOp,
    a: usize,
    b: usize,
    c: usize,
    _d: usize,
) -> isize {
    use ee_net::net::ffi_server::EeNetSvOp as S;
    match op {
        S::BootPlayer => {
            boot(server, a as u8 as i64, b != 0, c != 0);
            0
        }
        // ServerSlot28: the world has no teams
        S::ServerSlot28 => (!crate::sim_world::has_teams()) as isize,
        // TEST ONLY: the fixture's communications tick hold (fixture `commhold`; never set in a production game)
        S::TestPhysicsTickHold => crate::fixture::scene::comm_hold_at(a as u32).map_or(0, |pt| pt as isize),
        S::IsMigrating => with_server_tail(server, |t| t.mIsMigrating) as isize,
        S::BeforeRemovingPlayers => 0,
        S::HandleReconnectWaitTimedOut => {
            reconnect_wait_timed_out(server);
            0
        }
        S::PlayerSendToSlot => isize::from(player_send_to_slot(a as u8)),
        S::FilterPlayerInput => logic::filter_input(&mut Frame::new(server, true).session(), a as u64) as isize,
        S::PrepareLocalInput => {
            logic::local_input(&mut Frame::new(server, true).session(), a as u64);
            0
        }
        S::IsPlayerPresent => player_present(a as u8) as isize,
        S::ProcessSystemMessage => {
            logic::system_message(&mut Frame::new(server, true).session(), a as u64);
            0
        }
        _ => crate::lle::nemsg::server_host(op, a, b),
    }
}

/// The server's message manager's calls out to the game (`EeNetMmHostFn`), then the engine messages.
fn server_mm_host(server: P, op: ee_net::net::ffi::EeNetMmOp, a: usize, b: usize, c: usize, d: usize) -> isize {
    use ee_net::net::ffi::EeNetMmOp as M;
    match op {
        M::ProcessSystemMessage => {
            logic::system_message(&mut Frame::new(server, true).session(), a as u64);
            0
        }
        M::XferStatus => {
            server_xfer_status(server, a as u8, b as u8, c as u32, d as u8);
            0
        }
        // a transfer's file spec, the manager's own copy (FSFileSpec's copy constructor: the names, closed, read)
        M::FileClone => sd::file_clone(a as P) as isize,
        M::FileFree => {
            sd::file_free(a as P);
            0
        }
        _ => crate::lle::nemsg::manager_host(server, op, a, b),
    }
}

/// The client's calls out to the game, falling back to engine messages.
fn client_game_host(
    client: P,
    op: ee_net::net::ffi_client::EeNetClOp,
    a: usize,
    b: usize,
    _c: usize,
    _d: usize,
) -> isize {
    use ee_net::net::ffi_client::EeNetClOp as C;
    match op {
        // a server migration in progress
        C::IsPlaybackRecordingSession => with_client_tail(client, |t| t.mIsMigrating) as isize,
        // the network adapter preference (gNetworkAdapter)
        C::ConnectTimeout => super::global_objects::with_pref(|p| p.mNetworkAdapter as u32 as isize),
        // 0xff until the server accepts it
        C::ClientSlot => with_client_tail(client, |t| t.mUISlotNumber) as isize,
        // set once booted
        C::IgnoreConnectionTimeout => with_client_tail(client, |t| t.mIgnoreConnectionTimeout) as isize,
        // 0 could not connect (back to the game list), 1 connecting, 4 connecting with retries
        C::SetConnectionState => {
            logic::connection_state(&mut Frame::new(client, false).session(), a as u32 as i32 as i64);
            0
        }
        C::HandleMessage => {
            logic::client_message(&mut Frame::new(client, false).session(), a as u64);
            0
        }
        C::HandleUserInput => {
            logic::local_input(&mut Frame::new(client, false).session(), a as u64);
            0
        }
        C::HandleConnectionLost => {
            logic::connection_lost(&mut Frame::new(client, false).session());
            0
        }
        C::HandleStartGame => {
            logic::client_start_game(&mut Frame::new(client, false).session());
            0
        }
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
        _ => crate::lle::nemsg::client_host(op, a, b),
    }
}

#[cfg(test)]
mod tests {
    use super::super::server::SS_SLOT_SERVER;
    use super::*;

    #[test]
    fn selection_locks_are_recursive_and_scoped_to_one_session() {
        let first = usize::MAX;
        let second = first - 1;
        for key in [first, second] {
            install_locks(key, &[SessionLock::Fast]);
        }
        let weak = {
            let locks = LOCKS.lock().unwrap();
            Arc::downgrade(&locks[&(first, SessionLock::Fast)])
        };
        for enter in [true, true, false, false] {
            session_lock(first, SessionLock::Fast, enter);
        }
        remove_locks(first);
        assert!(weak.upgrade().is_none());
        session_lock(second, SessionLock::Fast, true);
        session_lock(second, SessionLock::Fast, false);
        remove_locks(second);
    }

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
    fn communications_callbacks_start_with_only_the_comms_handle() {
        let (server, _) = create_session(41, Role::Server(Box::new(server_record()), LoadingReplies::default()));
        let (client, _) = create_session(43, Role::Client(client_record()));
        for (id, expected) in [(server, 41), (client, 43)] {
            let net = handles(id);
            assert_eq!(net.comms, expected);
            assert_eq!((net.server, net.client), (0, 0));
        }
        with_client_tail(client, |t| {
            assert_eq!(t.mUISlotNumber, 0);
            assert!(!t.mAllowServerMigration);
        });
        assert_eq!(with_server_tail(server, |t| t.mVoted), [false; 256]);
        assert_eq!(with_replies(client, |_| ()), None);
        assert_eq!(with_replies(server, |_| ()), Some(()));
        sessions().live.remove(&server);
        assert_eq!(with_replies(server, |_| ()), None);
        sessions().live.remove(&client);
    }

    #[test]
    fn start_draw_releases_session_table_and_ignores_retired_transports() {
        let owner = Arc::new(SharedWorld::default());
        let session = sessions().insert(44, Role::Client(client_record()), &owner);
        let frame = Frame::new(session, false);
        let random = &owner.random;
        let mut expected = ee_base::random::EeURandom { seed: random.seed(), ..Default::default() };
        random.set_trace(Some(Arc::new(move |_, _| {
            assert_eq!(handles(session).comms, 44);
        })));
        frame.start_draw();
        random.set_trace(None);
        assert_eq!(random.seed(), expected.next_in_series());
        sessions().live.remove(&session);
        frame.start_draw();
        assert_eq!(random.seed(), expected.seed);
    }

    #[test]
    fn an_in_flight_message_keeps_its_world_across_transport_replacement() {
        let first = Arc::new(SharedWorld::default());
        let weak = Arc::downgrade(&first);
        let id = sessions().insert(42, Role::Client(client_record()), &first);
        let frame = Frame::new(id, false);
        let second = Arc::new(SharedWorld::default());
        assert!(frame.message_world(&second).is_none());
        let live = frame.message_world(&first).unwrap();
        assert!(Arc::ptr_eq(&first, &live));
        sessions().live.remove(&id);
        drop(first);

        let replacement = sessions().insert(42, Role::Client(client_record()), &second);
        assert!(frame.message_world(&live).is_none());
        assert!(Arc::ptr_eq(&second, &Frame::new(replacement, false).message_world(&second).unwrap()));
        assert!(Arc::ptr_eq(&live, &weak.upgrade().unwrap()));
        drop(live);
        assert!(weak.upgrade().is_none());
        sessions().live.remove(&replacement);
    }

    #[test]
    fn closing_sessions_stay_visible_during_callbacks_and_cannot_close_twice() {
        let (first, _) = create_session(42, Role::Client(client_record()));
        assert_eq!(begin_close(first).map(|(net, _)| net.comms), Some(42));
        assert!(begin_close(first).is_none());
        std::thread::spawn(move || with_client_tail(first, |t| t.mHasLeftGame = true)).join().unwrap();
        assert!(with_client_tail(first, |t| t.mHasLeftGame));
        sessions().live.remove(&first);
        let (next, _) = create_session(42, Role::Client(client_record()));
        assert_ne!(first, next);
        assert!(begin_close(first).is_none());
        assert_eq!(handles(first).comms, 0);
        assert!(!with_client_tail(next, |t| t.mHasLeftGame));
        sessions().live.remove(&next);
    }

    #[test]
    fn the_constructors_set_what_the_cpp_set() {
        let mut t = server_record();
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
        let mut c = client_record();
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
