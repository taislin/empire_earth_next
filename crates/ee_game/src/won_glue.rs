//! The EE lobby glue's field ops on the game's records (R6 WON lobby and network round 41): the options' and the
//! players' fields the glue reads and writes (ee_won_lobby gluesplit.rs maps a field to its op) were one C++ case
//! each in EELobbyGlueHost.cpp; they are answered here on `EeAppOptionsFields` and `EeAppOptionsPlayerFields`, the
//! records `EEGameOptions` and `EEGameOptionsPlayer` derive from (first and only bases, so the C++ object's address
//! is the record's). The game's options are `gWorld.mLobbyOptions` (gamecpp `LobbyOptions`); the player being made
//! is the glue host's `sEELobbyPlayer` (its `PlayerRecord` op). Bound with the game's glue host
//! ([`ee_app_won_glue_set_game_host`]); the drivers' scripted hosts still see every op.

use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use ee_won_lobby::eeglue::EeWonEeGlueOp as Op;
use ee_won_lobby::gluesplit::Out;

use crate::app::game_options::{EeAppOptionsFields, EeAppOptionsPlayerFields};

/// `gWorld.mLobbyOptions`' record.
fn lobby<'a>() -> &'a mut EeAppOptionsFields {
    crate::gamecpp::records::lobby_options()
}

/// `sEELobbyPlayer`'s record (the player being made).
fn made<'a>(out: Out) -> &'a mut EeAppOptionsPlayerFields {
    crate::gamecpp::records::at_head_mut(out(Op::PlayerRecord, 0, 0, 0, 0, 0, 0) as usize, 0)
}

/// `sEELobbyHostMe`'s record (the host's own player: `HostMe`).
fn host_me<'a>(out: Out) -> &'a mut EeAppOptionsPlayerFields {
    crate::gamecpp::records::at_head_mut(out(Op::HostMe, 0, 0, 0, 0, 0, 0) as usize, 0)
}

/// The start's copied player's type (the glue host's `sEELobbyStartPlayer.mType`; the copy had no other reader).
static START_TYPE: AtomicUsize = AtomicUsize::new(0);

/// `gMouse->mPointer = (long)a`.
#[cfg(not(test))]
fn mouse_set_pointer(a: isize) {
    crate::gamecpp::records::g_mouse_rts().mPointer = a as i32;
}
#[cfg(test)]
fn mouse_set_pointer(_: isize) {}

/// `(long)x` of an `unsigned long` member, as the `intptr_t` the case returned.
fn ul(x: u32) -> isize {
    x as i32 as isize
}

/// `(unsigned long)(long)a`: the case's `= (long)a` into an `unsigned long` member.
fn to_ul(a: isize) -> u32 {
    a as i32 as u32
}

/// The leaf field op `op` with its first argument `a` (`None`: not a field op).
fn field(op: Op, a: isize, out: Out) -> Option<isize> {
    // SAFETY: the ops' contract: `a` is a live `EEGameOptions*` (the options' reads) or `EEGameOptionsPlayer*` (a
    // player's reads), each its record's address
    let o = || crate::gamecpp::records::at_head_mut::<EeAppOptionsFields>(a as usize, 0);
    let p = || crate::gamecpp::records::at_head_mut::<EeAppOptionsPlayerFields>(a as usize, 0);
    Some(match op {
        Op::OptGetMapSize => ul(o().mMapSize),
        Op::OptGetResources => ul(o().mResources),
        Op::OptGetEpochStart => o().mEpochStart as isize,
        Op::OptGetEpochEnd => o().mEpochEnd as isize,
        Op::OptGetVariant => ul(o().mVariant),
        Op::OptGetDifficulty => ul(o().mDifficulty),
        Op::OptGetGameSpeed => ul(o().mGameSpeed),
        Op::OptGetUnitLimit => ul(o().mUnitLimit),
        Op::OptGetWondersForVictory => ul(o().mWondersForVictory),
        Op::OptGetRevealMap => o().mRevealMap as isize,
        Op::OptGetAllowCustomCivs => o().mAllowCustomCivs as isize,
        Op::OptGetLockTeams => o().mLockTeams as isize,
        Op::OptGetLockSpeed => o().mLockSpeed as isize,
        Op::OptGetVictory => o().mVictory as isize,
        Op::PlayerGetType => ul(p().mType),
        Op::PlayerGetLoadedType => p().mLoadedType as isize,
        Op::PlayerGetSlot => ul(p().mSlot),
        Op::PlayerGetColor => ul(p().mColor),
        Op::PlayerGetTeam => ul(p().mTeam),
        Op::PlayerGetStartingCitizens => ul(p().mStartingCitizens),
        Op::PlayerGetIsLocal => p().mIsLocal as isize,
        Op::PlayerGetIsReady => p().mIsReady as isize,
        Op::PlayerGetB36 => p().mB36 as isize,
        _ => return set(op, a, out),
    })
}

/// The writes: the game's options' fields (`gWorld.mLobbyOptions`) and the player being made's.
fn set(op: Op, a: isize, out: Out) -> Option<isize> {
    let b = a != 0;
    match op {
        Op::OptionsSetMultiplayer => lobby().mIsMultiplayer = true,
        Op::OptionsClearCheats => lobby().mCheatCodes = false,
        Op::OptSetLoadType => lobby().mLoadType = to_ul(a),
        Op::OptSetMapSize => lobby().mMapSize = to_ul(a),
        Op::OptSetResources => lobby().mResources = to_ul(a),
        Op::OptSetEpochStart => lobby().mEpochStart = a as i32,
        Op::OptSetEpochEnd => lobby().mEpochEnd = a as i32,
        Op::OptSetVariant => lobby().mVariant = to_ul(a),
        Op::OptSetDifficulty => lobby().mDifficulty = to_ul(a),
        Op::OptSetGameSpeed => lobby().mGameSpeed = to_ul(a),
        Op::OptSetUnitLimit => lobby().mUnitLimit = to_ul(a),
        Op::OptSetWondersForVictory => lobby().mWondersForVictory = to_ul(a),
        Op::OptSetRevealMap => lobby().mRevealMap = b,
        Op::OptSetAllowCustomCivs => lobby().mAllowCustomCivs = b,
        Op::OptSetLockTeams => lobby().mLockTeams = b,
        Op::OptSetLockSpeed => lobby().mLockSpeed = b,
        Op::OptSetVictory => lobby().mVictory = b,
        Op::PlayerType => return Some(made(out).mType as isize),
        Op::PlayerSetType => made(out).mType = to_ul(a),
        Op::PlayerSetLoadedType => made(out).mLoadedType = a as i32,
        Op::PlayerSetSlot => made(out).mSlot = to_ul(a),
        Op::PlayerSetColor => made(out).mColor = to_ul(a),
        Op::PlayerSetTeam => made(out).mTeam = to_ul(a),
        Op::PlayerSetStartingCitizens => made(out).mStartingCitizens = to_ul(a),
        Op::PlayerSetIsLocal => made(out).mIsLocal = b,
        Op::PlayerSetIsReady => made(out).mIsReady = b,
        Op::PlayerSetB36 => made(out).mB36 = b,
        // R6 WON lobby and network round 42: the host's player, the start's player type, the window mode, the mouse
        Op::HostMeReady => host_me(out).mIsReady = true,
        Op::HostMeHuman => host_me(out).mType = 1,
        // `sEELobbyStartPlayer = gWorld.GetLobbyOptions().mPlayers[a]`: only its type was read (`StartPlayerType`)
        Op::StartPlayerCopy => {
            let lobby = lobby() as *mut EeAppOptionsFields as isize;
            // SAFETY: `&mPlayers[a]` of the live options, a player's record address
            let player = crate::gamecpp::records::at_head_mut::<EeAppOptionsPlayerFields>(
                out(Op::OptionsPlayerAt, lobby, a, 0, 0, 0, 0) as usize,
                0,
            );
            START_TYPE.store(player.mType as usize, Ordering::Relaxed);
        }
        Op::StartPlayerType => return Some(START_TYPE.load(Ordering::Relaxed) as isize),
        // SAFETY: gGamePreferences' settings, alive for the process
        Op::MouseSetPointer => mouse_set_pointer(a),
        _ => return None,
    }
    Some(0)
}

/// Rust-owned `EEGameOptionsPlayer` (`EeAppOptionsPlayerFields` followed by `UWideString`).
#[cfg(not(test))]
#[repr(C)]
struct LobbyPlayer {
    fields: EeAppOptionsPlayerFields,
    name: *mut ee_base::ustring::EeUWideString,
}

#[cfg(not(test))]
fn static_lobby_player(cell: &std::sync::OnceLock<usize>) -> isize {
    *cell.get_or_init(|| {
        let fields = crate::app::game_options::player_default();
        let name = ee_base::ustring::ee_uwstring_new();
        Box::into_raw(Box::new(LobbyPlayer { fields, name })) as usize
    }) as isize
}

#[cfg(not(test))]
fn lobby_player_record() -> isize {
    static PLAYER: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
    static_lobby_player(&PLAYER)
}

#[cfg(not(test))]
fn lobby_host_me() -> isize {
    static HOST_ME: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
    static_lobby_player(&HOST_ME)
}

/// Rust-owned `UWideString` (`EeUWideString*` wrapper) for `sEELocalAddress` / `NEProtocol::GetLocalAddress`.
#[cfg(not(test))]
fn static_wide_string(cell: &std::sync::OnceLock<usize>) -> usize {
    *cell.get_or_init(|| Box::into_raw(Box::new(ee_base::ustring::ee_uwstring_new())) as usize)
}

/// Rust-owned `EEAction` subclass with one pointer payload (`EEALobbyAction` or `EESimEditorAction`).
#[repr(C)]
struct RefCounterLayout {
    kind: usize,
    ref_count: u32,
}

#[repr(C)]
struct ActionHeadLayout {
    counter: RefCounterLayout,
    is_undoable: bool,
    class: u8,
}

#[repr(C)]
struct RustSimpleAction {
    head: ActionHeadLayout,
    payload: usize,
}

unsafe fn free_rust_simple_action(p: *mut c_void) {
    drop(Box::from_raw(p.cast::<RustSimpleAction>()));
}

/// Allocates a counted `EEAction` (`EeRefKind::Action`) with `class` (`kEEActionLobbyCall` = 1 or `kEEActionSimStep` = 2)
/// and one pointer-sized payload (`mFunc` or `mState`).
pub(crate) fn new_rust_simple_action(class: u8, payload: usize) -> usize {
    // SAFETY: registers our Box destructor for `EeRefKind::Action`
    let kind = unsafe {
        ee_base::util::refcount::ee_ref_kind_rust(ee_base::util::refcount::EeRefKind::Action, free_rust_simple_action)
    };
    Box::into_raw(Box::new(RustSimpleAction {
        head: ActionHeadLayout { counter: RefCounterLayout { kind, ref_count: 1 }, is_undoable: false, class },
        payload,
    })) as usize
}

/// `WonHooks::Core()`: the game's WON network core table (was `ee/wonapi/WONRouting.h`).
#[cfg(not(test))]
const WON_CORE_HOOKS: ee_won_net::cppcore::EeWonCoreHooks = ee_won_net::cppcore::EeWonCoreHooks {
    ref_add: Some(ee_won_net::rc::ee_won_rc_add),
    ref_release: Some(ee_won_net::rc::ee_won_rc_release),
    completion_call: None,
    object_of: None,
    socketop_duplicate: Some(ee_won_net::virt::ee_won_virt_socketop_duplicate),
    new_op: Some(ee_won_net::netmade::ee_won_netmade_op),
    new_completion: Some(ee_won_net::opobj::ee_won_completion_new_rc),
    new_socket_op: Some(ee_won_net::netmade::ee_won_netmade_socketop),
    new_queue_socket: Some(ee_won_net::netmade::ee_won_netmade_queue_socket),
    new_udp_recv_op: Some(ee_won_net::netmade::ee_won_netmade_udp_recvop),
    udp_check: None,
    udp_response_check: core::ptr::null_mut(),
    socket_bind_local: Some(ee_won_net::netmade::ee_won_netmade_bind_local),
    bytes_of: Some(ee_won_net::buffer::ee_won_bytes_made_of),
    socketop_continue: Some(ee_won_net::virt::ee_won_virt_socketop_continue),
    socketop_start: Some(ee_won_net::virt::ee_won_virt_socketop_start),
    socket_thread_add: Some(ee_won_net::cppcore::ee_won_cpp_socket_thread_add),
    bytes_adopt: Some(ee_won_net::buffer::ee_won_bytes_made_adopt),
    transform: None,
    socket_duplicate: Some(ee_won_net::netmade::ee_won_netmade_duplicate),
    socket_hook: Some(ee_won_net::virt::ee_won_virt_socket_hook),
    new_route_op: Some(ee_won_net::netmade::ee_won_netmade_route_op),
    route_virtual: Some(ee_won_net::virt::ee_won_virt_route),
    new_http_conn: Some(ee_won_net::rustref::ee_won_rustref_new_conn),
};

/// Ensures WON lobby glue is registered once (pure Rust; replaces `EEWonFrontHost.inl` static init).
#[cfg_attr(test, allow(dead_code))]
pub(crate) fn init_won_glue() {
    static ONCE: std::sync::Once = std::sync::Once::new();
    ONCE.call_once(|| {
        ee_app_won_glue_init();
    });
}

/// One-time static initialization for the WON lobby in the game (replaces `WONLobbyPrv.cpp`'s static initializers).
pub fn ee_app_won_glue_init() {
    #[cfg(not(test))]
    {
        ee_won_lobby::init_runtime();
        // SAFETY: `&WON_CORE_HOOKS` is `'static`
        unsafe {
            ee_won_net::netmade::ee_won_netmade_bind(&WON_CORE_HOOKS);
            ee_won_lobby::resource::init_rust_slots();
        }
        ee_won_lobby::gluesplit::set_field_layer(field);
        ee_won_lobby::eesound::ee_won_eesound_register(Some(sound_host));
        ee_won_lobby::eegame::set_game_layer(eegame_layer);
        ee_won_lobby::eeglue::ee_won_eeglue_set_game_host(Some(glue_host));
    }
}

/// The EE game host's ops on the game (EELobbyGlueHost.cpp's EELobbyGameHost cases until R6 WON lobby and network
/// round 46): the random map types' count and the binary checksum (`EELobbyGetVersion`'s).
#[cfg(not(test))]
fn eegame_layer(op: ee_won_lobby::eegame::EeWonEeGameOp) -> Option<isize> {
    use ee_won_lobby::eegame::EeWonEeGameOp as G;
    match op {
        G::NumMapTypes => {
            Some(crate::gamecpp::with_world_read_lock(ee_sim::rmap::object::ee_rmap_generator_count) as isize)
        }
        G::VersionChecksum => Some(crate::gamecpp::globals::get!(gBinaryChecksum) as isize),
        // `NewGUIStringData(StringToWString(std::string(gGameVersion), -1))` (no reference; R6 WON round 52)
        G::VersionTextNew => {
            Some(ee_won_lobby::gluesplit::game::new_utf8(&crate::gamecpp::server_direct::game_version()))
        }
        _ => None,
    }
}

/// `gEELobbyOpen` and `gEELobbyShown` (EELobbyGlueHost.cpp's statics until R6 WON lobby and network round 45).
static LOBBY_OPEN: AtomicBool = AtomicBool::new(false);
static LOBBY_SHOWN: AtomicBool = AtomicBool::new(false);

/// A host can send StartLoading before the joining UI has finished ConnectWait. In the driven
/// lobby the UI keeps processing thread messages during that wait. Posting the splash too soon
/// would put the game form on top of it. Only delay the UI post, leaving simulation setup in order.
#[derive(PartialEq, Eq)]
enum JoinLoad {
    Idle,
    Connecting,
    Pending,
}

impl JoinLoad {
    fn defer(&mut self) -> bool {
        if *self == Self::Idle {
            return false;
        }
        *self = Self::Pending;
        true
    }

    fn finish(&mut self) -> bool {
        std::mem::replace(self, Self::Idle) == Self::Pending
    }
}

fn join_load() -> std::sync::MutexGuard<'static, JoinLoad> {
    static LOAD: std::sync::Mutex<JoinLoad> = std::sync::Mutex::new(JoinLoad::Idle);
    LOAD.lock().unwrap_or_else(|e| e.into_inner())
}

pub(crate) fn defer_join_loading() -> bool {
    join_load().defer()
}

/// `sEELobbyAddressList` (the hosts of LobbyGetNetAddresses' list) and `sEELobbyColor` (EELobbyGlueHost.cpp's).
#[cfg(not(test))]
static ADDRESSES: std::sync::Mutex<Vec<isize>> = std::sync::Mutex::new(Vec::new());
#[cfg(not(test))]
static PLAYER_COLOR: std::sync::Mutex<[f32; 3]> = std::sync::Mutex::new([0.0; 3]);

/// `EEIsLobbyOpen()` (`which` 0) or `EELobbyIsShown()` (1).
pub fn ee_app_won_lobby_state(which: i32) -> bool {
    if which == 0 { &LOBBY_OPEN } else { &LOBBY_SHOWN }.load(Ordering::Acquire)
}

/// The game's entry points into the lobby (EELobbyGlueHost.cpp's functions until R6 WON round 53; the renderer's and
/// the user interface's shims call them): the lobby lock, the lobby's state and
/// the glue's calls.
#[cfg(not(test))]
pub mod entry {
    use super::*;
    use ee_won_lobby::eeglue::EeWonEeGlueCall as GL;

    /// `gEELobbyCriticalSection` (a recursive critical section, made at its first use).
    fn section() -> &'static ee_base::ts::EeTsSection {
        static SECTION: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
        let raw = *SECTION.get_or_init(|| ee_base::ts::ee_ts_section_new() as usize);
        crate::gamecpp::records::at_head_mut(raw, 0)
    }
    /// `EELobbyLock()`: the lobby's lock (shared with the renderer).
    pub fn lobby_lock() {
        section().enter(&ee_base::ts::PlatHost);
    }
    /// `EELobbyUnlock()`.
    pub fn lobby_unlock() {
        section().leave(&ee_base::ts::PlatHost);
    }
    /// `EELobbyIsShown()`.
    pub fn lobby_shown() -> bool {
        ee_app_won_lobby_state(1)
    }
    /// `EEIsLobbyOpen()`.
    pub fn lobby_open() -> bool {
        ee_app_won_lobby_state(0)
    }
    /// `EESetQuitFlag()`.
    pub fn set_quit_flag() {
        glue(GL::SetQuitFlag, 0);
    }
    /// `EELobbyShutdown()`.
    pub fn lobby_shutdown() {
        glue(GL::Shutdown, 0);
    }
    /// `EELobbyOpen` (the action the lobby posts).
    extern "C" fn open() {
        glue(GL::Open, 0);
    }
    /// `EEStartExternalLobby()`: asks the user interface thread to open the external lobby.
    pub fn start_external_lobby() {
        glue(GL::PostAction, open as *const () as isize);
    }
}

/// `gEELobbyWindowManager`: the lobby's WONAPI core (`WONAPICoreEx`'s Rust object; no C++ object since R6 WON
/// round 53).
#[cfg(not(test))]
static CORE: AtomicUsize = AtomicUsize::new(0);

/// The game's glue host: [`host`]'s answer, else 0 (the C++ host's cases are gone).
#[cfg(not(test))]
unsafe extern "C" fn glue_host(op: Op, a: isize, b: isize, c: isize, _: isize, _: isize, _: isize) -> isize {
    host(op, a, b, c).unwrap_or(0)
}

/// An op of the C++ glue host alone (its statics' addresses: `PlayerRecord`, `HostMe`): 0, the C++ host is gone.
#[cfg(not(test))]
fn cpp_out(_: Op, _: isize, _: isize, _: isize, _: isize, _: isize, _: isize) -> isize {
    0
}

/// A call into the glue (`EELobbyShow(a)` ...: `Glue(call, a)`); 0.
#[cfg(not(test))]
fn glue(call: ee_won_lobby::eeglue::EeWonEeGlueCall, a: isize) -> isize {
    // SAFETY: the calls' arguments as the C++ entry points gave them
    unsafe { ee_won_lobby::eeglue::ee_won_eeglue_call(call, a, 0, 0) };
    0
}

/// cbindgen:ignore
#[cfg(not(test))]
mod crt {
    extern "C" {
        pub fn rand() -> core::ffi::c_int;
    }
}

/// `EELobbyReturnFromGame` (the action the lobby posts).
#[cfg(not(test))]
extern "C" fn return_from_game() {
    if !crate::iced_ui::defer_lobby_return() {
        glue(ee_won_lobby::eeglue::EeWonEeGlueCall::ReturnFromGame, 0);
    }
}

/// Queue the return after HUD close so the summary swap can finish before the lobby resumes.
#[cfg(not(test))]
pub(crate) fn post_return_from_game() {
    glue(ee_won_lobby::eeglue::EeWonEeGlueCall::PostAction, return_from_game as *const () as isize);
}

/// `EELobbyStartHostedGame` (the action the lobby posts).
#[cfg(not(test))]
extern "C" fn start_hosted_game() {
    glue(ee_won_lobby::eeglue::EeWonEeGlueCall::StartHostedGame, 0);
}

/// `sEELobbyMapIndex` (OptGetMapTypeIndex's: EERMFindGenerator's index, kept when the type is not found).
#[cfg(not(test))]
static MAP_INDEX: AtomicUsize = AtomicUsize::new(0);

/// A read/write lock member (`TSReadWriteLock*`, the Thread System's Rust lock) at `at`: read (0), read unlock (1),
/// write (2) or write unlock (3).
#[cfg(not(test))]
fn rw_lock(at: usize, how: u8) -> isize {
    let lock = crate::gamecpp::ts_lock(*crate::gamecpp::records::at_head_mut::<usize>(at, 0));
    match how {
        0 => lock.read_lock(&ee_base::ts::PlatHost),
        1 => lock.read_unlock(&ee_base::ts::PlatHost),
        2 => lock.write_lock(&ee_base::ts::PlatHost),
        _ => lock.write_unlock(&ee_base::ts::PlatHost),
    }
    0
}

/// `*to = *from` of two `EEGameOptionsPlayer`s (their records, then the names); 0.
#[cfg(not(test))]
fn copy_player(to: usize, from: usize) -> isize {
    use crate::gamecpp::global_objects as gobj;
    let name = gobj::opt_slot_name(0, 0) - gobj::opt_slot(0, 0);
    // SAFETY: two live slots' records
    *crate::gamecpp::records::at_head_mut::<EeAppOptionsPlayerFields>(to, 0) =
        *crate::gamecpp::records::at_head_mut::<EeAppOptionsPlayerFields>(from, 0);
    crate::gamecpp::wstr::assign_from(to + name, from + name);
    0
}

/// `*p = EEGameOptionsPlayer()` (the default record, the name ""); 0.
#[cfg(not(test))]
fn clear_player(p: usize) -> isize {
    use crate::gamecpp::global_objects as gobj;
    // SAFETY: a live slot's record
    *crate::gamecpp::records::at_head_mut::<EeAppOptionsPlayerFields>(p, 0) =
        crate::app::game_options::player_default();
    crate::gamecpp::preferences::set_text(p + gobj::opt_slot_name(0, 0) - gobj::opt_slot(0, 0), true, b"");
    0
}

/// EELobbyGlueHost.cpp's cases on the game's options, communications, rasterizer, window and user interface
/// (R6 WON lobby and network round 46): the options' and the world's locks, the default options, the slots and the
/// players being made, the map type's generator; the server's and the client's Rust objects (gamecpp net.rs); the
/// lobby's surfaces; the UI thread's quit post and action queue.
#[cfg(not(test))]
fn game_host(op: Op, a: isize, b: isize, _out: Out) -> Option<isize> {
    unsafe {
        use crate::gamecpp::global_objects as gobj;
        use crate::gamecpp::globals::get;
        use crate::gamecpp::records::{lobby_options_ptr, server_fields};
        use ee_net::net::ffi_server::EeNetSvSet;
        let lobby_lock = || lobby_options_ptr() + gobj::OPT_LOCK;
        let defaults = || gobj::prefs() + gobj::PREFS_SETTINGS + gobj::SET_OPTIONS;
        let net = crate::gamecpp::net::global;
        let comm = || get!(gCommunications) as usize;
        let p = |x: isize| x as usize;
        Some(match op {
            // the options' and the world's locks
            Op::OptionsReadLock => rw_lock(lobby_lock(), 0),
            Op::OptionsReadUnlock => rw_lock(lobby_lock(), 1),
            Op::OptionsWriteLock => rw_lock(lobby_lock(), 2),
            Op::OptionsEnd => rw_lock(lobby_lock(), 3),
            Op::WorldWriteLock => {
                crate::gamecpp::world_write_lock(true);
                0
            }
            Op::WorldWriteUnlock => {
                crate::gamecpp::world_write_lock(false);
                0
            }
            // the options and their slots
            Op::DefaultOptions => defaults() as isize,
            Op::OptionsPlayerAt => gobj::opt_slot(p(a), b as u32) as isize,
            Op::OptionsCopyLobby => {
                crate::gamecpp::options::ee_gamecpp_options_assign(
                    lobby_options_ptr() as *mut c_void,
                    defaults() as *const c_void,
                );
                0
            }
            Op::SetLastGameOptions => {
                crate::gamecpp::preferences::ee_gamecpp_prefs_set_last_options(
                    gobj::prefs() as *mut c_void,
                    lobby_options_ptr() as *const c_void,
                );
                0
            }
            Op::PlayerGetNameEmpty => {
                let name = p(a) + gobj::opt_slot_name(0, 0) - gobj::opt_slot(0, 0);
                crate::gamecpp::preferences::get_text(name, true).is_empty() as isize
            }
            Op::PlayerNew => clear_player(lobby_player_record() as usize),
            Op::HostMeNew => clear_player(lobby_host_me() as usize),
            Op::PlayerCommit => {
                copy_player(gobj::opt_slot(lobby_options_ptr(), a as u32), lobby_player_record() as usize)
            }
            Op::PlayerCopyTo => copy_player(p(a), lobby_player_record() as usize),
            Op::PlayerRecord => lobby_player_record(),
            Op::HostMe => lobby_host_me(),
            Op::ServerNew => {
                #[cfg(not(test))]
                {
                    let adapter = crate::gamecpp::global_objects::with_pref(|p| p.mNetworkAdapter as u32);
                    crate::gamecpp::globals::set!(
                        gCommunications,
                        crate::gamecpp::session_objs::server_new(c"TestGame".as_ptr(), adapter, 0, 0, false, false)
                    );
                }
                0
            }
            Op::ProtocolLocalAddress => {
                static PROTO_ADDR: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
                let addr = static_wide_string(&PROTO_ADDR);
                let local = ee_net::net::ffi_protocol::ee_net_pr_local_address(a as usize, b as u32);
                crate::gamecpp::wstr::assign(addr, &local);
                addr as isize
            }
            Op::GameAddressSet | Op::GameAddressRef => {
                static LOCAL_ADDR: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
                let addr = static_wide_string(&LOCAL_ADDR);
                if op == Op::GameAddressSet {
                    let host = ee_won_lobby::gluesplit::game::game_address_host(a);
                    crate::gamecpp::wstr::assign(addr, &host);
                    0
                } else {
                    addr as isize
                }
            }
            Op::ActionNew => new_rust_simple_action(1, a as usize) as isize,
            Op::ActionDereference => {
                crate::screens::obj_direct::ref_release(a as usize);
                0
            }
            // the map type: a generator's name, a name's generator
            Op::OptionMapTypeGenerator => {
                let name =
                    crate::gamecpp::with_world_read_lock(|| ee_sim::rmap::object::generator_text(a as u32, false));
                crate::gamecpp::preferences::set_text(lobby_options_ptr() + gobj::OPT_MAP_TYPE, true, name.as_bytes());
                0
            }
            Op::MapIndexClear => {
                MAP_INDEX.store(0, Ordering::Relaxed);
                0
            }
            Op::OptGetMapTypeIndex => {
                let mut index = MAP_INDEX.load(Ordering::Relaxed) as u32;
                let name = crate::gamecpp::wstr::bytes(p(a) + gobj::OPT_MAP_TYPE);
                if let Some(found) =
                    crate::gamecpp::with_world_read_lock(|| ee_sim::rmap::object::find_generator_index(&name))
                {
                    index = found;
                }
                MAP_INDEX.store(index as usize, Ordering::Relaxed);
                index as i32 as isize
            }
            // the communications (their Rust objects)
            Op::CommIsServer => (net().server != 0) as isize,
            Op::ServerStartThreads => {
                ee_net::net::ffi_server::ee_net_sv_start_threads(net().server);
                0
            }
            Op::ServerPublished => {
                (ee_net::net::ffi_server::ee_net_sv_get(
                    net().server,
                    ee_net::net::ffi_server::EeNetSvGet::GameWasPublished,
                ) != 0) as isize
            }
            Op::ServerAllowNewPlayersOff => {
                ee_net::net::ffi_server::ee_net_sv_allow_new_players(net().server, false);
                0
            }
            Op::ServerSetLoadingState => {
                net().sv_set(EeNetSvSet::GameState, 2);
                0
            }
            Op::ServerStopPing => {
                net().sv_set(EeNetSvSet::Ping, 0);
                0
            }
            Op::ServerResetXfer => {
                let server = net().server;
                ee_net::net::ffi_protocol::ee_net_pr_reset(
                    ee_net::net::ffi_server::ee_net_sv_protocol(server),
                    ee_net::net::ffi_server::ee_net_sv_server(server),
                    true,
                    0,
                );
                0
            }
            // SAFETY (the two): gCommunications is the live EEServer
            Op::ServerClearLoadResponses => {
                (*server_fields(comm())).mNumLoadResponses = 0;
                0
            }
            Op::ServerSetLoadState => {
                (*server_fields(comm())).mLoadState = 1;
                0
            }
            Op::ClientStartThreads | Op::ClientStartThreadsDynamic => {
                ee_net::net::ffi_client::ee_net_cl_start_threads(net().client);
                0
            }
            // the user interface thread: the quit post, the action queue
            Op::PostQuit => {
                let thread = crate::gamecpp::records::user_interface().mThread;
                // SAFETY: the UI object's live thread
                ee_base::ts::ee_ts_thread_post(thread.cast(), 0x12, std::ptr::null_mut(), std::ptr::null_mut(), false);
                0
            }
            Op::UiPostAction => {
                crate::screens::actions_ffi::ee_screens_actions_post(a as *mut c_void);
                0
            }
            // the lobby's surfaces and the game window
            Op::SecondarySurface => crate::gamecpp::rast::rast().secondary_surface() as isize,
            // SAFETY (the two): the caller's live GESurface
            Op::SurfaceWidth => ({ ee_render::ge::cppobj::surface_logical_size(p(a), false) }) as i32 as isize,
            Op::SurfaceHeight => ({ ee_render::ge::cppobj::surface_logical_size(p(a), true) }) as i32 as isize,
            Op::GameOsWindow => {
                let window = get!(gGameWindow) as usize;
                // SAFETY: gGameWindow is the live game window (a GEWindow: its only member is its Rust object)
                {
                    let w = ee_render::ge::cppobj::plain::<ee_render::ge::smallobj::EeGeWin>(window);
                    ee_render::ge::smallobj::ee_ge_win_os(w) as isize
                }
            }
            _ => return None,
        })
    }
}

/// `ShellExecuteA(GetDesktopWindow(), "open", path, NULL, directory, SW_SHOWNORMAL) > 32` (Sierra Update is a Windows
/// program: elsewhere it never opens, so it never launches).
#[cfg(all(not(test), windows))]
fn shell_open(path: &[u8], directory: &[u8]) -> bool {
    use windows_sys::Win32::UI::Shell::ShellExecuteA;
    use windows_sys::Win32::UI::WindowsAndMessaging::{GetDesktopWindow, SW_SHOWNORMAL};
    let z = |b: &[u8]| b.iter().copied().chain([0]).collect::<Vec<u8>>();
    let (path, directory) = (z(path), z(directory));
    // SAFETY: NUL-ended texts for the call
    let r = unsafe {
        ShellExecuteA(
            GetDesktopWindow(),
            c"open".as_ptr().cast(),
            path.as_ptr(),
            std::ptr::null(),
            directory.as_ptr(),
            SW_SHOWNORMAL,
        )
    };
    r as isize > 32
}

/// EELobbyJoinGame's locals (`sEELobbyJoinAddress`, `sEELobbyJoinService`, `sEELobbyJoinGameName`,
/// `sEELobbyJoinName`: EELobbyGlueHost.cpp's statics until R6 WON round 52), the game's UTF-8 texts.
#[cfg(not(test))]
struct Join {
    address: Vec<u8>,
    service: Vec<u8>,
    game_name: Vec<u8>,
    name: Vec<u8>,
}
#[cfg(not(test))]
static JOIN: std::sync::Mutex<Join> =
    std::sync::Mutex::new(Join { address: Vec::new(), service: Vec::new(), game_name: Vec::new(), name: Vec::new() });

/// `sEELobbyJoinRequest`: the joiner's connection request (the client and the communications own it once sent).
#[cfg(not(test))]
static JOIN_REQUEST: AtomicUsize = AtomicUsize::new(0);

/// `new NEMRecord(kNetMessageClientConnectionRequest, {behind_firewall, gBinaryChecksum}, {gGameVersion, name})`.
#[cfg(not(test))]
fn connection_request(behind_firewall: bool, name: &[u8]) -> usize {
    use crate::gamecpp::{server_direct as sd, wstr};
    let checksum: u32 = crate::gamecpp::globals::get!(gBinaryChecksum);
    let values = [behind_firewall as u32, checksum];
    let id = ee_net::msgid::NEMessageID::kNetMessageClientConnectionRequest as u8;
    let m = crate::lle::nemsg::make_fixed(id, values.as_ptr(), values.len());
    // (the members: the firewall flag, the version, the player's name, the checksum)
    wstr::assign(sd::record_string(m, 1), &sd::game_version());
    wstr::assign(sd::record_string(m, 2), name);
    m
}

/// EELobbySavedGame (EELobbyGlueHost.cpp's struct until R6 WON round 52): a saved game's header (`EEPSaveGameHeader`)
/// and file (`FSFileSpec`), the game's objects.
#[cfg(not(test))]
struct SavedGame {
    header: usize,
    spec: usize,
}

/// A saved game SaveAlloc made.
#[cfg(not(test))]
fn save<'a>(s: isize) -> &'a SavedGame {
    // SAFETY: the glue's live saved game
    crate::gamecpp::records::at_head_mut::<SavedGame>(s as usize, 0)
}

/// `sEELobbySaveLength` (the file's length GetLength wrote).
#[cfg(not(test))]
static SAVE_LENGTH: AtomicUsize = AtomicUsize::new(0);

/// `offsetof(EEPSaveGameHeader, mGameOptions)`: the options follow the header's record, at their pointer alignment
/// (EELobbyGlueHost.cpp asserts it).
#[cfg(not(test))]
const SAVE_HEADER_OPTIONS_AT: usize =
    std::mem::size_of::<crate::gamecpp::persist_parts::EeGameSaveHeaderFields>().next_multiple_of(8);

/// EELobbyGlueHost.cpp's cases on the game's files, strings, messages, players and communications (R6 WON round 52):
/// EELobbyRunSierraUpdate's file and message (the file an `FSFileSpec` of the game's, the message the UTF-8 text a
/// Box holds), a WONFile's name and size, the player and map type names, the network object's delete and the client.
#[cfg(not(test))]
fn lobby_host(op: Op, a: isize, b: isize) -> Option<isize> {
    unsafe {
        use crate::gamecpp::global_objects as gobj;
        use crate::gamecpp::server_direct as files;
        use crate::screens::game_cpp::{Cpp, EeScreensShimText as Text, Ffi};
        use ee_base::fs::spec::EeFsSpec;
        use ee_won_lobby::gluesplit::game as lobby_game;
        let spec = |f: isize| core::ptr::with_exposed_provenance_mut::<EeFsSpec>(f as usize);
        let message = |m: isize| m as *mut Vec<u8>;
        Some(match op {
            // EELobbyRunSierraUpdate's file and message
            Op::SierraFileNew => crate::gamecpp::hp(crate::gamecpp::O::FileSpecNew, 0, &[]) as isize,
            Op::SierraFileFree => {
                files::file_free(a as usize);
                0
            }
            Op::SierraSetVolume => {
                files::file_set_volume_startup(a as usize);
                0
            }
            Op::SierraSetDirectory => {
                use ee_base::ustring::ee_ustring_startup_path;
                // SAFETY: a live spec; the startup directory Rust's
                {
                    let dir = &mut (*spec(a)).directory;
                    dir.assign(&*ee_ustring_startup_path(true));
                    dir.append_str("Sierra Update\\");
                }
                0
            }
            Op::SierraSetFile => {
                files::file_set_file(a as usize, b"SierraUp.exe");
                0
            }
            #[cfg(windows)]
            Op::SierraOpen => files::file_open(a as usize, 1) as isize,
            #[cfg(windows)]
            Op::SierraClose => {
                files::file_close(a as usize);
                0
            }
            #[cfg(windows)]
            Op::SierraLaunch => {
                // SAFETY: a live spec
                let s = { &*spec(a) };
                let directory = [s.volume.bytes(), s.directory.bytes()].concat();
                shell_open(&[directory.as_slice(), s.file.bytes()].concat(), &directory) as isize
            }
            #[cfg(not(windows))]
            Op::SierraOpen | Op::SierraClose | Op::SierraLaunch => 0,
            Op::MessageNew => Box::into_raw(Box::new(Vec::<u8>::new())) as isize,
            Op::SierraFailMessage => {
                let id = 32817; // IDS_UNABLE_TO_LAUNCH_UPDATE_UTILITY
                                // SAFETY: a message MessageNew made
                *message(a) = crate::screens::game_calls::string(id);
                0
            }
            Op::MessageShow => {
                // SAFETY: a message MessageNew made
                Ffi.display_message(Text::of(&*message(a)), true);
                0
            }
            Op::MessageFree => {
                // SAFETY: a message MessageNew made, not used again
                drop(Box::from_raw(message(a)));
                0
            }
            // a saved game file's name and size (`WONFile(a)`)
            Op::FileName | Op::FileSize => {
                // SAFETY: the glue's NUL-ended path
                let path = { std::ffi::CStr::from_ptr(a as *const std::ffi::c_char) }.to_bytes();
                let mut f = ee_won_net::wonfile::EeWonFile::new(path);
                if op == Op::FileSize {
                    f.size() as isize
                } else {
                    lobby_game::held_utf8(f.file_name())
                }
            }
            // the names: a saved game's player (`EELobbyToGUIString`), the lobby's map type and the player being made
            // (`EELobbyToWideString`), the game's player name from the staging client
            Op::OptionsPlayerName => {
                lobby_game::held_utf8(&crate::gamecpp::wstr::bytes(gobj::opt_slot_name(a as usize, b as u32)))
            }
            Op::OptionMapTypeName => {
                let to = crate::gamecpp::records::lobby_options_ptr() + gobj::OPT_MAP_TYPE;
                crate::gamecpp::wstr::assign(to, &lobby_game::utf8_of(a));
                0
            }
            Op::PlayerSetName => {
                let p = lobby_player_record() as usize;
                crate::gamecpp::wstr::assign(
                    p + gobj::opt_slot_name(0, 0) - gobj::opt_slot(0, 0),
                    &lobby_game::utf8_of(a),
                );
                0
            }
            Op::SetPlayerNameFromClient => {
                let to = gobj::prefs() + gobj::PREFS_SETTINGS + gobj::SET_PLAYER_NAME;
                crate::gamecpp::wstr::assign(to, &lobby_game::my_client_name());
                0
            }
            // a saved game's header and file (EELobbyGetSavedGameInfo's and EELobbyLoadSavedGame's locals)
            Op::SaveAlloc => {
                let header = crate::gamecpp::persist_parts::ee_gamecpp_hdr_new() as usize;
                let spec = crate::gamecpp::hp(crate::gamecpp::O::FileSpecNew, 0, &[]);
                Box::into_raw(Box::new(SavedGame { header, spec })) as isize
            }
            Op::SaveFree => {
                // SAFETY: a saved game SaveAlloc made, not used again
                let s = { Box::from_raw(a as *mut SavedGame) };
                files::file_free(s.spec);
                // SAFETY: the header ee_gamecpp_hdr_new made, not used after
                crate::gamecpp::persist_parts::ee_gamecpp_hdr_delete(s.header as *mut core::ffi::c_void);
                0
            }
            Op::SaveSetFile => {
                // SAFETY: the glue's NUL-ended path
                let path = { std::ffi::CStr::from_ptr(b as *const std::ffi::c_char) }.to_bytes();
                files::file_set_file(save(a).spec, path);
                0
            }
            Op::SaveOpen => files::file_open(save(a).spec, 1) as isize,
            Op::SaveClose => {
                files::file_close(save(a).spec);
                0
            }
            Op::SaveLengthClear => {
                SAVE_LENGTH.store(0, Ordering::Relaxed);
                0
            }
            Op::SaveGetLength => {
                let mut length: u32 = 0;
                ee_base::fs::CppFile(save(a).spec as *mut _).length(&mut length);
                SAVE_LENGTH.store(length as usize, Ordering::Relaxed);
                0
            }
            Op::SaveLengthValue => SAVE_LENGTH.load(Ordering::Relaxed) as u32 as isize,
            Op::SaveSetMajor | Op::SaveSetMinor => {
                let h = crate::gamecpp::persist_parts::hdr(save(a).header);
                // SAFETY: the saved game's live header
                {
                    if op == Op::SaveSetMajor {
                        (*h).mMajorVersion = gobj::kSaveGameMajorVersion;
                    } else {
                        (*h).mMinorVersion = gobj::kSaveGameMinorVersion;
                    }
                }
                0
            }
            Op::SaveLoadFile => {
                let s = save(a);
                let r = crate::gamecpp::persist_parts::ee_gamecpp_hdr_load_from_file(s.header as _, s.spec as _);
                (r == 0) as isize
            }
            // SAFETY: the saved game's live header
            Op::SaveChecksum => ({ (*crate::gamecpp::persist_parts::hdr(save(a).header)).mChecksum }) as isize,
            // the original copied the header's options into the saved game's own; the glue reads them before the free
            Op::SaveOptions => (save(a).header + SAVE_HEADER_OPTIONS_AT) as isize,
            // the host's and the joiner's connection requests (EELobbyHostGame's, EELobbyJoinGame's)
            Op::HostRequest => {
                let me = gobj::opt_player_name(lobby_host_me() as usize);
                let m = connection_request(a != 0, &crate::gamecpp::wstr::bytes(me));
                crate::gamecpp::net::global().local_input(m as *mut c_void, 0xff);
                0
            }
            Op::JoinSetService | Op::JoinSetGameName | Op::JoinSetAddress | Op::JoinSetName => {
                let mut j = JOIN.lock().unwrap_or_else(|e| e.into_inner());
                match op {
                    Op::JoinSetService => j.service = b"EEService".to_vec(),
                    Op::JoinSetGameName => j.game_name.clear(),
                    Op::JoinSetAddress => j.address = lobby_game::my_game_host(),
                    _ => j.name = lobby_game::my_client_name(),
                }
                0
            }
            Op::JoinConnect => {
                *join_load() = JoinLoad::Connecting;
                let j = JOIN.lock().unwrap_or_else(|e| e.into_inner());
                let client = crate::gamecpp::net::global().client;
                let r = ee_net::net::ffi_client::ee_net_cl_connect_text(client, &j.address, &j.service, &j.game_name);
                (r == 0) as isize
            }
            Op::JoinRequestNew => {
                let name = JOIN.lock().unwrap_or_else(|e| e.into_inner()).name.clone();
                JOIN_REQUEST.store(connection_request(a != 0, &name), Ordering::Release);
                0
            }
            Op::JoinSendStart => {
                let m = JOIN_REQUEST.load(Ordering::Acquire);
                ee_net::net::ffi_client::ee_net_cl_send_start_connect_message(crate::gamecpp::net::global().client, m);
                0
            }
            Op::JoinProcessRequest => {
                let m = JOIN_REQUEST.load(Ordering::Acquire) as *mut c_void;
                crate::gamecpp::net::global().local_input(m, 0xff);
                0
            }
            // the network objects
            Op::CommDelete => {
                Ffi.delete_communications();
                // A cancelled connection cannot start loading on a later launch.
                *join_load() = JoinLoad::Idle;
                0
            }
            Op::ClientNew => {
                Ffi.new_client();
                0
            }
            _ => return None,
        })
    }
}

/// EELobbyGlueHost.cpp's cases on the game's Rust objects (`None`: the C++ host's): menu music, the input devices and the platform's window, pointer and text input (ee_base), the game's mouse
/// record, the random map types, the preferences, the lobby's state and the glue's own entry points.
#[cfg(not(test))]
fn host(op: Op, a: isize, b: isize, c: isize) -> Option<isize> {
    unsafe {
        if let Some(r) = game_host(op, a, b, &cpp_out) {
            return Some(r);
        }
        if let Some(r) = lobby_host(op, a, b) {
            return Some(r);
        }
        use crate::gamecpp::globals::{get, have, set};
        use crate::rts::mouse::MouseCpp;
        use ee_base::input::system as input;
        use ee_base::plat_winit::exports::PlatCursorSet;
        use ee_base::plat_winit::exports::PlatCursorShow;
        use ee_base::plat_winit::exports::PlatMouseGetState;
        use ee_base::plat_winit::exports::PlatMouseWarp;
        use ee_base::plat_winit::exports::PlatTextInputStart;
        use ee_base::plat_winit::exports::PlatWindowGetClientSize;
        use ee_base::shim::ShimFfi;
        use ee_won_lobby::eeglue::EeWonEeGlueCall as GL;
        use ee_won_lobby::gluesplit::game as lobby_game;
        let mouse = || get!(gMouse) as usize;
        let map_name = |i: isize| {
            let text = crate::gamecpp::with_world_read_lock(|| ee_sim::rmap::object::generator_text(i as u32, true));
            lobby_game::held_utf8(text.as_bytes())
        };
        let w = |x: isize| x as *mut c_void;
        Some(match op {
            // Lobby resources and the glue's entry points
            Op::ResourceDestroy => {
                ee_won_lobby::eeresource::ee_won_eeresource_destroy();
                0
            }
            Op::LobbyClose => glue(GL::Close, 0),
            Op::Hide => {
                let result = glue(GL::Hide, 0);
                // The lobby is suspended and its return is armed. Post outside the lock.
                let pending = join_load().finish();
                if pending {
                    crate::screens::ui_objects::ui_post_start_loading();
                }
                result
            }
            Op::JoinGame => glue(GL::JoinGame, 0),
            Op::SierraUpdate => glue(GL::RunSierraUpdate, 0),
            Op::Show => glue(GL::Show, 1),
            Op::GlueInit => glue(GL::Init, 0),
            Op::PostStartHostedGame => glue(GL::PostAction, start_hosted_game as *const () as isize),
            // the random map types
            Op::NumMapTypes => {
                crate::gamecpp::with_world_read_lock(ee_sim::rmap::object::ee_rmap_generator_count) as isize
            }
            Op::MapTypeTextHeld => map_name(a),
            // the lobby's run functions (lobbyrun.rs over WONLobbyPrv.cpp's host; LobbyRun itself is driven from the
            // game's pump: eeglue's `drive_run`)
            Op::LobbySuspend => {
                ee_won_lobby::lobbyrun::game_run(ee_won_lobby::lobbyrun::EeWonRunCall::Suspend);
                0
            }
            Op::LobbyResume => {
                ee_won_lobby::lobbyrun::game_run(ee_won_lobby::lobbyrun::EeWonRunCall::Resume);
                0
            }
            Op::LobbyStart => {
                ee_won_lobby::lobbyrun::game_run(ee_won_lobby::lobbyrun::EeWonRunCall::Start);
                0
            }
            // the local addresses (LobbyGetNetAddresses' hosts: the glue reads only their handles) and the local host
            Op::LocalHost => ee_won_net::ipobj::ee_won_ipaddr_local_host() as isize,
            Op::AddressListFill => {
                unsafe extern "C" fn sink(list: *mut c_void, _: *const u8, _: usize, host: u32) {
                    // SAFETY: the list below, for the call
                    (*(list as *mut Vec<isize>)).push(host as i32 as isize);
                }
                let mut list = ADDRESSES.lock().unwrap_or_else(|e| e.into_inner());
                list.clear();
                // SAFETY: the sink and its list, for the call
                ee_won_net::ffi_net::ee_won_ipaddr_local_addresses(
                    false,
                    sink,
                    &mut *list as *mut Vec<isize> as *mut c_void,
                );
                0
            }
            Op::AddressVectorNew => {
                Box::into_raw(Box::new(ADDRESSES.lock().unwrap_or_else(|e| e.into_inner()).clone())) as isize
            }
            Op::AddressListClear => {
                ADDRESSES.lock().unwrap_or_else(|e| e.into_inner()).clear();
                0
            }
            // SAFETY (the three): a vector AddressVectorNew made, not yet freed
            Op::AddressesCount => (*(a as *const Vec<isize>)).len() as isize,
            Op::AddressHandle => (&*(a as *const Vec<isize>))[b as usize],
            Op::AddressesFree => {
                drop(Box::from_raw(a as *mut Vec<isize>));
                0
            }
            // `sEELobbyColor = EEGetPlayerColor(a)` and its channels (EEColorTable's main colour: ee_data's table)
            Op::PlayerColorGet => {
                let mut rgb = PLAYER_COLOR.lock().unwrap_or_else(|e| e.into_inner());
                ee_data::tables::ee_data_player_color(a as u32 as usize, 0, &mut rgb);
                0
            }
            Op::PlayerColorRed | Op::PlayerColorGreen | Op::PlayerColorBlue => {
                let k = [Op::PlayerColorRed, Op::PlayerColorGreen, Op::PlayerColorBlue].iter().position(|&x| x == op);
                // SAFETY: the caller's float
                *(a as *mut f32) = PLAYER_COLOR.lock().unwrap_or_else(|e| e.into_inner())[k.unwrap_or(0)];
                0
            }
            // the lobby's state, the preferences, the options
            Op::SetOpenTrue | Op::SetOpenFalse => {
                LOBBY_OPEN.store(op == Op::SetOpenTrue, Ordering::Release);
                0
            }
            Op::SetShown => {
                LOBBY_SHOWN.store(a != 0, Ordering::Release);
                0
            }
            Op::IsLobbyOpen => LOBBY_OPEN.load(Ordering::Acquire) as isize,
            Op::IsShown => LOBBY_SHOWN.load(Ordering::Acquire) as isize,
            // the lobby's boxes
            Op::BoxReadError | Op::BoxNotInGame | Op::BoxDissolved => {
                use ee_won_lobby::resource::EeWonLobbyRes as R;
                let named = |n: &std::ffi::CStr| lobby_game::ee_string(n);
                if op == Op::BoxDissolved {
                    let r = |row| lobby_game::lobby_string(row);
                    lobby_game::message_box(
                        r(R::RoutingLogic_GameDissolvedTitle_String),
                        r(R::RoutingLogic_GameDissolvedDetails_String),
                    );
                } else if op == Op::BoxReadError {
                    lobby_game::message_box(
                        named(c"gEELobbyInterface_LoadGameError"),
                        named(c"gEELobbyInterface_ErrorReadingFile"),
                    );
                } else {
                    let text = lobby_game::format_held(named(c"gEELobbyInterface_PlayerNotInGame"), a);
                    lobby_game::message_box(named(c"gEELobbyInterface_LoadGameError"), &text as *const isize as isize);
                    lobby_game::release(text);
                }
                0
            }
            // the lobby's WONAPI core (apicore.rs; the C++ hands its table)
            Op::CoreNew => {
                if let Some(h) = ee_net::net::tokio_host::runtime_handle() {
                    ee_won_net::runtime::set_runtime(h.inner().clone());
                }
                let table = ee_won_net::cppcore::core()
                    .map_or(std::ptr::null(), |c| c as *const ee_won_net::cppcore::EeWonCoreHooks);
                // SAFETY: the library's static table and the socket thread's
                let core = {
                    ee_won_net::apicore::ee_won_api_new(
                        std::ptr::null_mut(),
                        table,
                        ee_won_net::sockthread::ee_won_api_socket_hooks(),
                    )
                };
                CORE.store(core as usize, Ordering::Release);
                0
            }
            Op::CoreSetPumpThread | Op::CoreStartup | Op::CoreShutdown | Op::CoreDelete => {
                use ee_won_net::apicore as api;
                let core = CORE.load(Ordering::Acquire) as *mut api::EeWonApiCore;
                // SAFETY: the core CoreNew made (freed once, by CoreDelete)
                {
                    match op {
                        Op::CoreSetPumpThread => api::ee_won_api_set(core, 0, true),
                        Op::CoreStartup => api::ee_won_api_startup(core),
                        Op::CoreShutdown => api::ee_won_api_shutdown(core),
                        _ => api::ee_won_api_free(core),
                    }
                }
                0
            }
            Op::CoreClear => {
                CORE.store(0, Ordering::Release);
                0
            }
            // the lobby lock and the root window's manager (the C++ makes and frees the root)
            Op::LobbyLock => {
                entry::lobby_lock();
                0
            }
            Op::LobbyUnlock => {
                entry::lobby_unlock();
                0
            }
            // `ProcessGuaranteedLocalUserInput(new EEMRecord(kMessageStartLoading, {(unsigned char)a, rand()}), 0xff)`
            Op::StartLoading => {
                // SAFETY: the CRT's generator, as the C++ called it
                let values = [i64::from(a as u8), i64::from(crt::rand())]
                    .map(crate::gamecpp::mrecord::EeGamecppMrValue::integer);
                let id = ee_sim::message_ids::EEMessageID::kMessageStartLoading as u8;
                crate::screens::es_direct::guaranteed_local(
                    crate::gamecpp::mrecord::new_record(id, &values) as *mut c_void
                );
                0
            }
            Op::SetNetworkAdapter => {
                crate::gamecpp::global_objects::with_pref(|p| p.mNetworkAdapter = a as i32);
                0
            }
            Op::IsMultiplayerGame => lobby().mIsMultiplayer as isize,
            // `sEELobbyStartTime = TMGetTime()`: the time had no reader
            Op::StartTimeSet => 0,
            Op::SeedRandom => {
                // SAFETY: the C library's generator (the start's rand() reads it)
                libc::srand(ee_base::time::ee_time_get());
                0
            }
            // Menu music and frame synchronization.
            Op::HasSoundManager => have!(gSoundManager) as isize,
            Op::RedrawAll => {
                crate::frame::request_redraw();
                0
            }
            Op::UiLockCopy => {
                crate::frame::enter();
                0
            }
            Op::UiUnlockCopy => {
                crate::frame::leave();
                0
            }
            Op::MusicVolumeRestore => music_volume(crate::gamecpp::global_objects::with_pref(|p| p.mMusicVolume)),
            // the communications and the user interface (their pointers)
            Op::CommExists => have!(gCommunications) as isize,
            Op::CommClear => {
                set!(gCommunications, core::ptr::null_mut());
                0
            }
            Op::HasUserInterface => have!(gUserInterface) as isize,
            // the input devices (ee_base input)
            Op::KeyboardExists => !input::system_keyboard().is_null() as isize,
            Op::KeyboardSuspend => {
                ee_base::input::ffi::ee_input_keyboard_suspend(input::system_keyboard());
                0
            }
            Op::KeyboardResume => {
                input::ee_input_keyboard_resume_now(input::system_keyboard());
                0
            }
            Op::MouseInputExists => !input::system_mouse().is_null() as isize,
            Op::MouseInputSuspend => {
                input::ee_input_mouse_suspend_window(input::system_mouse());
                0
            }
            Op::MouseInputResume => {
                input::ee_input_mouse_resume_window(input::system_mouse());
                0
            }
            // the game's mouse (its record)
            Op::MouseExists => have!(gMouse) as isize,
            Op::MousePosition => {
                // SAFETY: the live mouse's position into the caller's GE2DPoint
                *(a as *mut ee_base::math::types::Ge2DPoint) = *ShimFfi.position(mouse());
                0
            }
            Op::MouseSetPosition => {
                let m = mouse();
                // SAFETY: the live mouse's position and bounds; `a` two floats (SetPosition's statements)
                {
                    let at = ShimFfi.position(m);
                    let xy = a as *const f32;
                    (*at).x = *xy;
                    (*at).y = *xy.add(1);
                    ee_render::gfx::ffi::ee_gfx_mouse_clamp(&mut *at, &*ShimFfi.bounds(m));
                }
                0
            }
            // the platform's window, pointer and text input (each the caller's window and outputs, as the C++ passed them)
            Op::TextInputStart => {
                // SAFETY: as above
                PlatTextInputStart(w(a).cast(), 0, 0, 0, 0);
                0
            }
            Op::CursorShow => {
                PlatCursorShow(a as i32);
                0
            }
            Op::CursorSetDefault => {
                PlatCursorSet(core::ptr::null_mut());
                0
            }
            Op::ClientSize | Op::MouseGetState => {
                let pair = if matches!(op, Op::ClientSize) {
                    let (width, height) = PlatWindowGetClientSize(w(a).cast());
                    [width, height]
                } else {
                    PlatMouseGetState(w(a).cast()).0
                };
                // SAFETY: both lobby operations supply a writable [i32; 2].
                (b as *mut [i32; 2]).write(pair);
                0
            }
            Op::MouseWarp => {
                PlatMouseWarp(w(a).cast(), b as i32, c as i32);
                0
            }
            _ => return None,
        })
    }
}

#[cfg(not(test))]
fn music_volume(v: f32) -> isize {
    ee_audio::sound::menu_music::set_volume(crate::gamecpp::globals::get!(gSoundManager) as usize, v);
    0
}

/// The lobby's sounds' host (EELobbySound.cpp's ops; EELobbyGlueHost.cpp's until R6 WON lobby and network round 45):
/// the sound manager's menu music and samples.
#[cfg(not(test))]
unsafe extern "C" fn sound_host(_: *mut c_void, op: ee_won_lobby::eesound::EeWonEeSoundOp, a: isize) -> isize {
    use crate::gamecpp::globals::{get, have};
    use ee_audio::sound::managerobj as sm;
    use ee_won_lobby::eesound::EeWonEeSoundOp as S;
    let m = || get!(gSoundManager) as usize;
    match op {
        S::MusicVolumeOn => music_volume(crate::gamecpp::global_objects::with_pref(|p| p.mMusicVolume)),
        S::MusicVolumeOff => music_volume(0.0),
        S::HasSoundManager => have!(gSoundManager) as isize,
        S::Unload => {
            sm::ee_sound_manager_unload(m(), a as u32);
            0
        }
        S::Play => sm::ee_sound_manager_play(m(), a as u32, 1.0, 0.0, 1.0, false) as isize,
        S::Stop => {
            sm::ee_sound_manager_stop(m(), a as u32, false);
            0
        }
        S::Load => {
            let name = std::ffi::CStr::from_ptr(a as *const std::ffi::c_char).to_bytes();
            sm::ee_sound_manager_load(m(), name, 0, 1) as isize
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn join_loading_posts_once_in_either_order() {
        let mut early = JoinLoad::Connecting;
        assert!(early.defer());
        assert!(early.finish());
        assert!(!early.finish());

        let mut late = JoinLoad::Connecting;
        assert!(!late.finish());
        assert!(!late.defer());
    }

    #[test]
    fn the_reads_cast_as_the_cases_did() {
        let opts = EeAppOptionsFields { mMapSize: 3, mEpochStart: -1, mRevealMap: true, ..Default::default() };
        let pl = EeAppOptionsPlayerFields { mType: 2, mLoadedType: -1, mB36: true, ..Default::default() };
        let out = |_: Op, _: isize, _: isize, _: isize, _: isize, _: isize, _: isize| 0;
        let a = &opts as *const _ as isize;
        assert_eq!(field(Op::OptGetMapSize, a, &out), Some(3));
        assert_eq!(field(Op::OptGetEpochStart, a, &out), Some(-1));
        assert_eq!(field(Op::OptGetRevealMap, a, &out), Some(1));
        let a = &pl as *const _ as isize;
        assert_eq!(field(Op::PlayerGetType, a, &out), Some(2));
        assert_eq!(field(Op::PlayerGetLoadedType, a, &out), Some(-1));
        assert_eq!(field(Op::PlayerGetB36, a, &out), Some(1));
        assert_eq!(field(Op::OptGetMapTypeIndex, a, &out), None);
    }

    #[test]
    fn the_player_being_made_is_written_through_its_record() {
        let pl = std::cell::UnsafeCell::new(EeAppOptionsPlayerFields::default());
        let at = pl.get() as isize;
        let out = move |op: Op, _: isize, _: isize, _: isize, _: isize, _: isize, _: isize| {
            assert_eq!(op, Op::PlayerRecord);
            at
        };
        assert_eq!(field(Op::PlayerSetColor, 5, &out), Some(0));
        assert_eq!(field(Op::PlayerSetIsReady, 7, &out), Some(0));
        assert_eq!(field(Op::PlayerType, 0, &out), Some(0));
        let r: &EeAppOptionsPlayerFields = crate::gamecpp::records::at_head_mut(at as usize, 0);
        assert_eq!((r.mColor, r.mIsReady), (5, true));
    }

    #[test]
    fn rust_simple_action_matches_action_head_layout() {
        use crate::screens::actions::ActionHead;
        assert_eq!(std::mem::size_of::<ActionHeadLayout>(), std::mem::size_of::<ActionHead>());
        assert_eq!(std::mem::offset_of!(ActionHeadLayout, is_undoable), std::mem::offset_of!(ActionHead, mIsUndoable));
        assert_eq!(std::mem::offset_of!(ActionHeadLayout, class), std::mem::offset_of!(ActionHead, mClass));
        assert_eq!(std::mem::offset_of!(RustSimpleAction, payload), std::mem::size_of::<ActionHead>());
    }
}
