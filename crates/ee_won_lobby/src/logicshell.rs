//! The lobby logics' one C++ shell (R6 WON lobby and network round 36). AccountLogic, DialogLogic, InitLogic,
//! RoutingLogic, StagingLogic and LanLogic were six C++ classes, each a `LobbyLogic` (or `NetLogic`) whose virtuals
//! forwarded to its Rust object (logics.rs, dlglogic.rs, routelogic.rs, stagingobj.rs, lanobj.rs) and which held the
//! C++ objects its host reaches. They are one C++ class now, `RustLogic` (ee/wonapi/WONLobbyLogic.h): the kind, the
//! kind's Rust object, and counted slots for the dialogs and the other objects. This module is what the six classes'
//! virtuals, InitComponent bodies, control maps and completions were:
//!
//! - [`route`]: a virtual of a kind as the call on the kind's Rust object the class's method made (`Route`);
//! - [`dialogs`]: the dialogs a kind's InitComponent looked up (`SafeGetDialog`), in the original's order, into the
//!   shell's dialog slots; a missing one throws in the C++ hook, which answers `EE_WON_LOBBY_THROWN`: the lookups
//!   stop and the C++ entry rethrows;
//! - [`done_route`]: a completion (`LogicCompletion<T>` with a member, `RoutingOpCompletion` with its code) as the
//!   call it made, after `LogicCompletion`'s test (the logic not killed, a tracked op its tracked one);
//!   `RoutingOpCompletion` made none (routelogic.rs tests the logic and the op itself).
//!
//! PingLogic (logics.rs's Ping kind) joined the shell in R6 WON round 39: its class, its two forwarding virtuals and
//! its two `LogicCompletion<PingLogic>`s are the Ping kind's routes.
//!
//! The shell holds no Rust state: a call is routed from its arguments alone, and the kind's object is entered through
//! its own entry point, so a re-entering call is what it was.
//!
//! Reach: every LAN game runs each kind's InitComponent, control and component events, timer reset and kill hook, the
//! LAN logic's NetLogic calls and completions and the dialog logic's status completion. The routing kind's NetLogic
//! calls and the Internet completions are reached by nothing (golden: won_shell36_test over the classes as they
//! were).

use crate::dlglogic::{ee_won_dlglogic_call, ee_won_dlglogic_free, EeWonDlgLogic, EeWonDlgLogicCall as Dc};
use crate::lanobj::{EeWonLanCall as Nc, LanRef};
use crate::lobbydlg::EeWonLobbyDlgKind;
use crate::lobbydlg::EeWonLobbyDlgKind as Dk;
use crate::lobbyids::{
    ID_AddLANName, ID_ChangeLANBroadcast, ID_HostGame, ID_LeaveGame, ID_Logout, ID_RefreshGameList, ID_ShowLanScreen,
    ID_StartGame,
};
use crate::lobbyprv::EE_WON_LOBBY_THROWN;
use crate::logics::{EeWonLogicCall as Lc, LogicRef};
use crate::routelogic::{EeWonRouteLogicCall as Rc, RouteLogicRef};
use crate::stagingobj::{ee_won_staging_call, ee_won_staging_free, EeWonStaging, EeWonStagingCall as Sc};
use ee_won_net::cppnet as net;
use ee_won_net::opobj::{
    ee_won_logic_completion_runs, ee_won_op_tracker_add, ee_won_op_tracker_at, ee_won_op_tracker_kill_all,
    ee_won_op_tracker_len, EeWonOpTracker, EeWonRemoveTrackedFn,
};
use std::ffi::{c_char, c_void, CStr};

/// Which logic a shell is (its Rust object's type).
#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EeWonLogicShellKind {
    /// AccountLogic: an `EeWonLogic`.
    Account = 1,
    /// DialogLogic: an `EeWonDlgLogic`.
    Dialog,
    /// InitLogic: an `EeWonLogic`.
    Init,
    /// RoutingLogic: an `EeWonRouteLogic`.
    Routing,
    /// StagingLogic: an `EeWonStaging`.
    Staging,
    /// LanLogic: an `EeWonLan`.
    Lan,
    /// PingLogic: an `EeWonLogic` (its own C++ class until R6 WON round 39).
    Ping,
}

/// The shell's virtuals: LobbyLogic's five, then NetLogic's fourteen. Arguments: the virtual's own, in order; a
/// message call's are the buffer, the client, the buffer's bytes and their length.
#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EeWonLogicShellV {
    KillHook = 1,
    /// `a` the ComponentConfig.
    InitComponent,
    Reset,
    /// `a` the control id.
    HandleControlEvent,
    /// `a` the event, `b` its type.
    HandleComponentEvent,
    HostGame,
    JoinGame,
    GetMyClient,
    SendToCaptain,
    BroadcastToGame,
    SendToClient,
    AdvertiseGame,
    RemoveGameAdvertisement,
    /// `a` the client, `b` the ban flag.
    KickClient,
    SetGameInProgress,
    LeaveGame,
    Suspend,
    /// Answers 1 when the C++ runs `LobbyLeaveGame(0)` (LanLogic's), 0 after another kind's call.
    Resume,
    Logout,
}

/// The completions the logics' hosts make (the member each `LogicCompletion<T>` named; `RouteNotify` is
/// `RoutingOpCompletion`, its code the completion's number).
#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EeWonLogicShellDone {
    InitDns = 1,
    InitDocument,
    InitPromotionImage,
    InitDirectory,
    InitVersion,
    InitAccept,
    InitFirewall,
    RouteUserStatus,
    RouteGroups,
    RouteClosed,
    RouteNotify,
    LanSocketClosed,
    LanNetworkTimer,
    LanRecvMsg,
    LanDiscoveryTimer,
    LanDiscoveryRecv,
    LanAccept,
    LanPeerAuthDone,
    DlgStatusOp,
    /// PingLogic::HandleUDPRecv (the UDP manager's default completion).
    PingRecv,
    /// PingLogic::PingGameDone (a tracked ping's).
    PingDone,
}

/// The call a virtual or completion is on the kind's Rust object.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Route {
    /// No call; the answer.
    Answer(isize),
    /// `ee_won_logic_call(rust, call, a, b, 0)`.
    Logic(Lc, isize, isize),
    /// `ee_won_dlglogic_call(rust, call, a, 0, 0, 0, 0)`.
    Dlg(Dc, isize),
    /// `ee_won_routelogic_call(rust, call, a, b)`.
    Routing(Rc, isize, isize),
    /// `ee_won_staging_call(rust, call, a, b, c, d)`.
    Staging(Sc, isize, isize, isize, isize),
    /// `ee_won_lan_call(rust, call, a, b, c, d)`.
    Lan(Nc, isize, isize, isize, isize),
}

/// StagingLogic::HandleControlEvent's map: the host, leave, logout and start/ready buttons.
pub(crate) fn staging_control(id: isize) -> isize {
    match id as i32 {
        x if x == ID_HostGame => 1,
        x if x == ID_LeaveGame => 2,
        x if x == ID_Logout => 3,
        x if x == ID_StartGame => 4,
        _ => 0,
    }
}

/// LanLogic::HandleControlEvent's map: the LAN name, LAN port, refresh game list and show LAN screen commands.
pub(crate) fn lan_control(id: isize) -> isize {
    match id as i32 {
        x if x == ID_AddLANName => 1,
        x if x == ID_ChangeLANBroadcast => 2,
        x if x == ID_RefreshGameList => 3,
        x if x == ID_ShowLanScreen => 4,
        _ => 0,
    }
}

/// The virtual `v` of a `kind` logic as the class's method made it (`Answer(0)`: the base's empty virtual, or a
/// NetLogic virtual of a kind that is none).
pub fn route(kind: EeWonLogicShellKind, v: EeWonLogicShellV, a: isize, b: isize, c: isize, d: isize) -> Route {
    use EeWonLogicShellKind as K;
    use EeWonLogicShellV as V;
    match (kind, v) {
        (K::Account, V::HandleControlEvent) => Route::Logic(Lc::AcctControlId, a, 0),
        (K::Account, V::HandleComponentEvent) => Route::Logic(Lc::AcctEvent, a, b),
        (K::Init, V::KillHook) => Route::Logic(Lc::InitKillHook, 0, 0),
        (K::Init, V::HandleControlEvent) => Route::Logic(Lc::InitControlId, a, 0),
        (K::Init, V::HandleComponentEvent) => Route::Logic(Lc::InitEvent, b, 0),
        (K::Dialog, V::KillHook) => Route::Dlg(Dc::KillHook, 0),
        (K::Dialog, V::InitComponent) => Route::Dlg(Dc::Init, a),
        (K::Dialog, V::Reset) => Route::Dlg(Dc::Reset, 0),
        (K::Routing, V::Reset) => Route::Routing(Rc::Reset, 0, 0),
        (K::Routing, V::HandleControlEvent) => Route::Routing(Rc::ControlId, a, 0),
        (K::Routing, V::HandleComponentEvent) => Route::Routing(Rc::Event, a, b),
        (K::Routing, V::HostGame) => Route::Routing(Rc::HostGame, a, 0),
        (K::Routing, V::JoinGame) => Route::Routing(Rc::JoinGame, a, 0),
        (K::Routing, V::GetMyClient) => Route::Routing(Rc::MyClient, 0, 0),
        (K::Routing, V::SendToCaptain) => Route::Routing(Rc::SendToCaptain, a, 0),
        (K::Routing, V::BroadcastToGame) => Route::Routing(Rc::BroadcastToGame, a, 0),
        (K::Routing, V::SendToClient) => Route::Routing(Rc::SendToClient, b, a),
        (K::Routing, V::AdvertiseGame) => Route::Routing(Rc::Advertise, a, 0),
        (K::Routing, V::RemoveGameAdvertisement) => Route::Routing(Rc::RemoveAdvertisement, 0, 0),
        (K::Routing, V::KickClient) => Route::Routing(Rc::KickClient, a, b),
        (K::Routing, V::SetGameInProgress) => Route::Routing(Rc::SetGameInProgress, a, 0),
        (K::Routing, V::LeaveGame) => Route::Routing(Rc::LeaveGame, 0, 0),
        (K::Routing, V::Suspend) => Route::Routing(Rc::Suspend, 0, 0),
        (K::Routing, V::Resume) => Route::Routing(Rc::Resume, 0, 0),
        (K::Routing, V::Logout) => Route::Routing(Rc::Logout, 0, 0),
        (K::Staging, V::HandleControlEvent) => match staging_control(a) {
            0 => Route::Answer(0),
            which => Route::Staging(Sc::Control, 0, 0, which, 0),
        },
        (K::Staging, V::HandleComponentEvent) => Route::Staging(Sc::ComponentEvent, a, 0, b, 0),
        (K::Lan, V::HandleControlEvent) => match lan_control(a) {
            0 => Route::Answer(0),
            which => Route::Lan(Nc::Control, 0, 0, which, 0),
        },
        (K::Lan, V::HandleComponentEvent) => Route::Lan(Nc::ComponentEvent, a, 0, b, 0),
        (K::Lan, V::HostGame) => Route::Lan(Nc::HostGame, a, 0, 0, 0),
        (K::Lan, V::JoinGame) => Route::Lan(Nc::JoinGame, a, 0, 0, 0),
        (K::Lan, V::GetMyClient) => Route::Lan(Nc::MyClient, 0, 0, 0, 0),
        (K::Lan, V::SendToCaptain) => Route::Lan(Nc::SendToCaptain, a, 0, c, d),
        (K::Lan, V::BroadcastToGame) => Route::Lan(Nc::BroadcastToGame, a, 0, c, d),
        (K::Lan, V::SendToClient) => Route::Lan(Nc::SendToClient, a, b, c, d),
        (K::Lan, V::AdvertiseGame) => Route::Lan(Nc::AdvertiseGame, a, 0, 0, 0),
        (K::Lan, V::RemoveGameAdvertisement) => Route::Lan(Nc::RemoveGameAdvertisement, a, 0, 0, 0),
        (K::Lan, V::KickClient) => Route::Lan(Nc::KickClient, 0, a, 0, 0),
        (K::Lan, V::LeaveGame) => Route::Lan(Nc::LeaveGame, 0, 0, 0, 0),
        (K::Lan, V::Resume) => Route::Answer(1),
        (K::Lan, V::Logout) => Route::Lan(Nc::Logout, 0, 0, 0, 0),
        (K::Ping, V::InitComponent) => Route::Logic(Lc::PingInit, 0, 0),
        (K::Ping, V::HandleComponentEvent) => Route::Logic(Lc::PingEvent, a, b),
        _ => Route::Answer(0),
    }
}

/// A completion as the call its member made on the kind's object, and whether `LogicCompletion`'s test runs first
/// (`RoutingOpCompletion` had none). `None`: the completion is not this kind's.
pub(crate) fn done_route(
    kind: EeWonLogicShellKind,
    done: EeWonLogicShellDone,
    code: isize,
    op: isize,
) -> Option<(Route, bool)> {
    use EeWonLogicShellDone as D;
    use EeWonLogicShellKind as K;
    let r = match (kind, done) {
        (K::Init, D::InitDns) => Route::Logic(Lc::InitDns, op, 0),
        (K::Init, D::InitDocument) => Route::Logic(Lc::InitDocument, op, 0),
        (K::Init, D::InitPromotionImage) => Route::Logic(Lc::InitPromotionImage, op, 0),
        (K::Init, D::InitDirectory) => Route::Logic(Lc::InitDirectory, op, 0),
        (K::Init, D::InitVersion) => Route::Logic(Lc::InitVersion, op, 0),
        (K::Init, D::InitAccept) => Route::Logic(Lc::InitAccept, op, 0),
        (K::Init, D::InitFirewall) => Route::Logic(Lc::InitFirewall, op, 0),
        (K::Routing, D::RouteUserStatus) => Route::Routing(Rc::UserStatusDone, op, 0),
        (K::Routing, D::RouteGroups) => Route::Routing(Rc::GroupsDone, op, 0),
        (K::Routing, D::RouteClosed) => Route::Routing(Rc::ConnectionClosed, op, 0),
        (K::Routing, D::RouteNotify) => return Some((Route::Routing(Rc::Notify, code, op), false)),
        (K::Lan, D::LanSocketClosed) => Route::Lan(Nc::SocketClosed, op, 0, 0, 0),
        (K::Lan, D::LanNetworkTimer) => Route::Lan(Nc::NetworkTimer, op, 0, 0, 0),
        (K::Lan, D::LanRecvMsg) => Route::Lan(Nc::RecvMsg, op, 0, 0, 0),
        (K::Lan, D::LanDiscoveryTimer) => Route::Lan(Nc::DiscoveryTimer, op, 0, 0, 0),
        (K::Lan, D::LanDiscoveryRecv) => Route::Lan(Nc::DiscoveryRecv, op, 0, 0, 0),
        (K::Lan, D::LanAccept) => Route::Lan(Nc::Accept, op, 0, 0, 0),
        (K::Lan, D::LanPeerAuthDone) => Route::Lan(Nc::PeerAuthDone, op, 0, 0, 0),
        (K::Dialog, D::DlgStatusOp) => Route::Dlg(Dc::StatusOpComplete, op),
        (K::Ping, D::PingRecv) => Route::Logic(Lc::PingRecv, op, 0),
        (K::Ping, D::PingDone) => Route::Logic(Lc::PingDone, op, 0),
        _ => return None,
    };
    Some((r, true))
}

/// A dialog a kind's InitComponent looks up: the shell's dialog slot, the dialog's kind, its name in the lobby
/// layout, and the file and line the original's SafeGetComponent reported for a missing one.
#[derive(Debug, PartialEq, Eq)]
pub struct DialogRow {
    pub slot: i32,
    pub kind: Dk,
    pub name: &'static CStr,
    pub file: &'static CStr,
    pub line: i32,
}

const fn row(slot: i32, kind: Dk, name: &'static CStr, file: &'static CStr, line: i32) -> DialogRow {
    DialogRow { slot, kind, name, file, line }
}

const ACCOUNT_FILE: &CStr = c"C:\\EEX\\Empire Earth\\WONAPI\\WONLobby\\AccountLogic.cpp";
const INIT_FILE: &CStr = c"C:\\EEX\\Empire Earth\\WONAPI\\WONLobby\\InitLogic.cpp";
const ROUTING_FILE: &CStr = c"C:\\EEX\\Empire Earth\\WONAPI\\WONLobby\\RoutingLogic.cpp";

static ACCOUNT_DIALOGS: [DialogRow; 2] =
    [row(0, Dk::Credits, c"CreditsDialog", ACCOUNT_FILE, 43), row(1, Dk::Tou, c"TOUDialog", ACCOUNT_FILE, 44)];
static INIT_DIALOGS: [DialogRow; 1] = [row(0, Dk::ChooseAdapter, c"ChooseNetworkAdapterDialog", INIT_FILE, 49)];
static ROUTING_DIALOGS: [DialogRow; 6] = [
    row(0, Dk::AddFriend, c"AddFriendDialog", ROUTING_FILE, 125),
    row(1, Dk::AdminAction, c"AdminActionDialog", ROUTING_FILE, 126),
    row(2, Dk::BadUser, c"BadUserDialog", ROUTING_FILE, 127),
    row(3, Dk::CreateRoom, c"CreateRoomDialog", ROUTING_FILE, 128),
    // the slots in the members' order: the room dialog (0x84) before the password dialog (0x88)
    row(5, Dk::Password, c"PasswordDialog", ROUTING_FILE, 129),
    row(4, Dk::Room, c"RoomDialog", ROUTING_FILE, 130),
];
static STAGING_DIALOGS: [DialogRow; 1] = [row(0, Dk::CreateGame, c"CreateGameDialog", c"StagingLogic.cpp", 41)];
static LAN_DIALOGS: [DialogRow; 4] = [
    row(0, Dk::DirectConnect, c"DirectConnectDialog", c"LanLogic.cpp", 105),
    row(1, Dk::LanName, c"LanNameDialog", c"LanLogic.cpp", 106),
    row(2, Dk::LanPort, c"LanPortDialog", c"LanLogic.cpp", 107),
    row(3, Dk::Password, c"PasswordDialog", c"LanLogic.cpp", 108),
];

/// The dialogs `kind`'s InitComponent looks up, in the original's order (DialogLogic's two are its Rust object's:
/// dlglogic.rs `Init`).
pub fn dialogs(kind: EeWonLogicShellKind) -> &'static [DialogRow] {
    match kind {
        EeWonLogicShellKind::Account => &ACCOUNT_DIALOGS,
        EeWonLogicShellKind::Init => &INIT_DIALOGS,
        EeWonLogicShellKind::Routing => &ROUTING_DIALOGS,
        EeWonLogicShellKind::Staging => &STAGING_DIALOGS,
        EeWonLogicShellKind::Lan => &LAN_DIALOGS,
        EeWonLogicShellKind::Dialog | EeWonLogicShellKind::Ping => &[],
    }
}

/// The C++ hook of a dialog lookup: `SafeGetDialog(config, logic->mDialog[slot], kind, name, file, line)` under
/// WonGuard (`EE_WON_LOBBY_THROWN` when it threw).
pub type EeWonLogicShellFindFn = Option<
    fn(
        logic: *mut c_void,
        config: *mut c_void,
        slot: i32,
        kind: EeWonLobbyDlgKind,
        name: *const c_char,
        file: *const c_char,
        line: i32,
    ) -> isize,
>;

/// A logic shell's Rust object (typed `Arc` ref for converted families, raw pointer for unconverted ones).
#[derive(Clone)]
pub enum LogicObj {
    Raw(*mut c_void),
    Logic(LogicRef),
    Routing(RouteLogicRef),
    Lan(LanRef),
}

impl LogicObj {
    fn raw(&self) -> *mut c_void {
        match self {
            LogicObj::Raw(p) => *p,
            LogicObj::Logic(_) | LogicObj::Routing(_) | LogicObj::Lan(_) => std::ptr::null_mut(),
        }
    }
}

/// Runs a route on the kind's Rust object.
///
/// # Safety
/// `rust` is the live object of the route's kind.
unsafe fn run(rust: Option<&LogicObj>, r: Route) -> isize {
    match r {
        Route::Answer(x) => x,
        Route::Logic(call, a, b) => match rust {
            Some(LogicObj::Logic(l)) => l.call(call, a, b, 0),
            _ => 0,
        },
        Route::Dlg(call, a) => {
            let p = rust.map_or(std::ptr::null_mut(), LogicObj::raw);
            ee_won_dlglogic_call(p as *const EeWonDlgLogic, call, a, 0, 0, 0, 0)
        }
        Route::Routing(call, a, b) => match rust {
            Some(LogicObj::Routing(r)) => r.call(call, a, b),
            _ => 0,
        },
        Route::Staging(call, a, b, c, d) => {
            let p = rust.map_or(std::ptr::null_mut(), LogicObj::raw);
            ee_won_staging_call(p as *const EeWonStaging, call, a as *mut c_void, b as *mut c_void, c, d)
        }
        Route::Lan(call, a, b, c, d) => match rust {
            Some(LogicObj::Lan(lan)) => lan.call(call, a as *mut c_void, b as *mut c_void, c, d),
            _ => 0,
        },
    }
}

/// A virtual of the shell `logic` (a `RustLogic`) of `kind` over its Rust object. InitComponent first looks the
/// kind's dialogs up through `find` (`EE_WON_LOBBY_THROWN` from one stops and is the answer: the C++ rethrows).
///
/// # Safety
/// `rust` is the live Rust object of `kind`; `logic` and `find` are the shell and its hook; the arguments are the
/// virtual's.
#[allow(clippy::too_many_arguments)]
pub(crate) unsafe fn ee_won_logicshell_virtual(
    kind: EeWonLogicShellKind,
    rust: Option<&LogicObj>,
    v: EeWonLogicShellV,
    a: isize,
    b: isize,
    c: isize,
    d: isize,
    logic: *mut c_void,
    find: EeWonLogicShellFindFn,
) -> isize {
    if v == EeWonLogicShellV::InitComponent {
        if let Some(find) = find {
            for r in dialogs(kind) {
                if find(logic, a as *mut c_void, r.slot, r.kind, r.name.as_ptr(), r.file.as_ptr(), r.line)
                    == EE_WON_LOBBY_THROWN
                {
                    return EE_WON_LOBBY_THROWN;
                }
            }
        }
    }
    let r = route(kind, v, a, b, c, d);
    // SAFETY: the contract
    let answer = unsafe { run(rust, r) };
    // Resume answers only whether the C++ leaves the game (a call's own answer is not that): in the game the lobby's
    // staging logic leaves it here (`LobbyLeaveGame(0)`, LanLogic's) and the answer is 0
    if v == EeWonLogicShellV::Resume {
        if r != Route::Answer(1) {
            return 0;
        }
        use crate::stagingobj::EeWonStagingCall as SC;
        return crate::lobbyprv::staging_call(SC::LeaveGame, 0, 0, 0).map_or(1, |_| 0);
    }
    answer
}

/// A completion of the shell `logic` called with `op`: unless it is a checked one and the logic was killed or
/// (`check_tracker`) the op was not its tracked one, the call its member made.
///
/// # Safety
/// As [`ee_won_logicshell_virtual`]; `remove` untracks `op` from `logic` (LobbyLogic::RemoveTrackedOp).
#[allow(clippy::too_many_arguments)]
pub(crate) unsafe fn ee_won_logicshell_done(
    kind: EeWonLogicShellKind,
    rust: Option<&LogicObj>,
    done: EeWonLogicShellDone,
    code: isize,
    op: *mut c_void,
    killed: bool,
    check_tracker: bool,
    remove: EeWonRemoveTrackedFn,
    logic: *mut c_void,
) {
    let Some((r, checked)) = done_route(kind, done, code, op as isize) else {
        return;
    };
    // SAFETY: the caller's function on its logic and op
    if checked && !unsafe { ee_won_logic_completion_runs(killed, check_tracker, remove, logic, op) } {
        return;
    }
    // SAFETY: the contract
    unsafe { run(rust, r) };
}

/// A Rust-made `RustLogic` shell (`EeWonRcKind::Boxed`, R6 WON round 56): owns the op tracker, killed flag,
/// kind, 3 counted slots, InitLogic's cross-promotion link, 6 counted dialog slots, and the kind's Rust object.
pub struct MadeLogic {
    tracker: *mut EeWonOpTracker,
    killed: std::cell::Cell<bool>,
    kind: EeWonLogicShellKind,
    slots: [std::cell::Cell<*mut c_void>; 3],
    text: std::cell::RefCell<Vec<u8>>,
    dialogs: [std::cell::Cell<*mut c_void>; 6],
    rust: ee_won_core::handles::StateCell<Option<LogicObj>>,
}

/// Whether `logic` is a Rust-made `MadeLogic` (`RcBoxed` with null vtable).
pub(crate) fn is_made(logic: *const c_void) -> bool {
    // SAFETY: `logic` is a live `RefCount*` in the game; its first word is null iff Rust-made
    !logic.is_null() && ee_won_core::game::is_game() && unsafe { *(logic as *const usize) } == 0
}

fn made_of(logic: *const c_void) -> &'static MadeLogic {
    // SAFETY: `logic` is a live `MadeLogic` `RcBoxed`
    unsafe { &*(ee_won_net::rckind::boxed_data(logic) as *const MadeLogic) }
}

fn assign_rc(cell: &std::cell::Cell<*mut c_void>, obj: *mut c_void) {
    let old = cell.get();
    if old == obj {
        return;
    }
    if !obj.is_null() {
        crate::hostops::rc(true, obj as isize);
    }
    cell.set(obj);
    if !old.is_null() {
        crate::hostops::rc(false, old as isize);
    }
}

unsafe fn free_made_logic(data: *mut c_void) {
    // SAFETY: `data` came from `made_new`
    let m = unsafe { Box::from_raw(data as *mut MadeLogic) };
    // Destruction order matches C++ `RustLogic`: free `mRust` first, then `mDialog[5..0]`, then `mSlot[2..0]`, then `mTracker`
    let r = m.rust.borrow_mut().take();
    if let Some(r) = r {
        match r {
            LogicObj::Raw(p) if !p.is_null() => ee_won_logicshell_free(m.kind, p),
            LogicObj::Raw(_) => {}
            LogicObj::Logic(l) => l.free(),
            LogicObj::Routing(r) => r.free(),
            LogicObj::Lan(lan) => drop(lan),
        }
    }
    for i in (0..6).rev() {
        let d = m.dialogs[i].replace(std::ptr::null_mut());
        if !d.is_null() {
            crate::hostops::rc(false, d as isize);
        }
    }
    for i in (0..3).rev() {
        let s = m.slots[i].replace(std::ptr::null_mut());
        if !s.is_null() {
            crate::hostops::rc(false, s as isize);
        }
    }
    // SAFETY: `m.tracker` came from `ee_won_op_tracker_new`
    unsafe { ee_won_net::opobj::ee_won_op_tracker_free(m.tracker) };
}

/// Maker callback for a Rust-made `RustLogic` shell.
pub type EeWonLogicMakerFn = Option<fn(self_logic: *mut c_void) -> LogicObj>;

/// Creates a Rust-made `RustLogic` shell (0 references) of `kind` and initializes its Rust object via `make`.
pub(crate) fn ee_won_logicshell_made_new(kind: EeWonLogicShellKind, make: EeWonLogicMakerFn) -> *mut c_void {
    let rc = ee_won_net::rckind::boxed_new(
        |_shell| {
            Box::into_raw(Box::new(MadeLogic {
                // SAFETY: `ee_won_netmade_ops()` is static
                tracker: unsafe { ee_won_net::opobj::ee_won_op_tracker_new(ee_won_net::netmade::ee_won_netmade_ops()) },
                killed: std::cell::Cell::new(false),
                kind,
                slots: [const { std::cell::Cell::new(std::ptr::null_mut()) }; 3],
                text: std::cell::RefCell::new(Vec::new()),
                dialogs: [const { std::cell::Cell::new(std::ptr::null_mut()) }; 6],
                rust: ee_won_core::handles::StateCell::new(None),
            }))
            .cast()
        },
        free_made_logic,
    );
    if let Some(f) = make {
        let r = f(rc);
        *made_of(rc).rust.borrow_mut() = Some(r);
    }
    rc
}

unsafe extern "C" fn made_untrack(logic: *mut c_void, op: *mut c_void) -> bool {
    // SAFETY: `logic` is a live `MadeLogic`
    unsafe { ee_won_net::opobj::ee_won_op_tracker_remove(made_of(logic).tracker, op) }
}

fn made_find_dialog(
    logic: *mut c_void,
    config: *mut c_void,
    slot: i32,
    kind: EeWonLobbyDlgKind,
    name: *const c_char,
    file: *const c_char,
    line: i32,
) -> isize {
    // SAFETY: static C string literals from `dialogs()`
    let (name_c, file_c) = unsafe { (CStr::from_ptr(name), CStr::from_ptr(file)) };
    let d = ee_won_gui::compcfg::game_child_component(config as isize, name_c.to_bytes());
    let r = crate::lobbydlg::ee_won_lobbydlg_of(d);
    if r.is_none_or(|dlg| dlg.kind() != kind) {
        ee_won_gui::compcfg::raise_missing(name_c.to_bytes(), file_c, line);
        return EE_WON_LOBBY_THROWN;
    }
    assign_rc(&made_of(logic).dialogs[slot as usize], d);
    0
}

/// `logic->mDialog[slot].get()` for a Rust-made `MadeLogic`.
pub(crate) fn dialog_at(logic: *const c_void, slot: usize) -> *mut c_void {
    made_of(logic).dialogs[slot].get()
}

/// Runs `RustLogic::Kill()` on a Rust-made `MadeLogic`.
pub(crate) fn made_kill(logic: *mut c_void) {
    let m = made_of(logic);
    m.killed.set(true);
    // SAFETY: `m.tracker` is live
    unsafe { ee_won_op_tracker_kill_all(m.tracker) };
    made_virtual(logic, EeWonLogicShellV::KillHook, 0, 0, 0, 0);
}

/// Runs `RustLogic::V(...)` on a Rust-made `MadeLogic`.
pub(crate) fn made_virtual(logic: *mut c_void, v: EeWonLogicShellV, a: isize, b: isize, c: isize, d: isize) -> isize {
    let m = made_of(logic);
    let obj = m.rust.borrow().clone();
    // SAFETY: `logic` and `obj` are live
    unsafe { ee_won_logicshell_virtual(m.kind, obj.as_ref(), v, a, b, c, d, logic, Some(made_find_dialog)) }
}

/// C++ helpers for a Rust-made `RustLogic`.
pub(crate) fn ee_won_logicshell_made_rust(logic: *const c_void) -> *mut c_void {
    made_of(logic).rust.borrow().as_ref().map_or(std::ptr::null_mut(), LogicObj::raw)
}

/// Returns the `LogicRef` owned by a Rust-made `AccountLogic`/`InitLogic`/`PingLogic` shell, if present.
pub(crate) fn made_logic(logic: *const c_void) -> Option<LogicRef> {
    if logic.is_null() {
        return None;
    }
    match made_of(logic).rust.borrow().as_ref() {
        Some(LogicObj::Logic(l)) => Some(l.clone()),
        _ => None,
    }
}

/// Returns the `RouteLogicRef` owned by a Rust-made `RoutingLogic` shell, if present.
pub(crate) fn made_route(logic: *const c_void) -> Option<RouteLogicRef> {
    if logic.is_null() {
        return None;
    }
    match made_of(logic).rust.borrow().as_ref() {
        Some(LogicObj::Routing(r)) => Some(r.clone()),
        _ => None,
    }
}

/// Returns the `LanRef` owned by a Rust-made `LanLogic` shell, if present.
pub(crate) fn made_lan(logic: *const c_void) -> Option<LanRef> {
    if logic.is_null() {
        return None;
    }
    match made_of(logic).rust.borrow().as_ref() {
        Some(LogicObj::Lan(l)) => Some(l.clone()),
        _ => None,
    }
}

pub(crate) fn ee_won_logicshell_made_slot(logic: *const c_void, slot: i32) -> *mut c_void {
    made_of(logic).slots[slot as usize].get()
}

pub(crate) fn ee_won_logicshell_made_set_slot(logic: *mut c_void, slot: i32, obj: *mut c_void) {
    assign_rc(&made_of(logic).slots[slot as usize], obj);
}

pub(crate) fn ee_won_logicshell_made_dialog(logic: *const c_void, slot: i32) -> *mut c_void {
    made_of(logic).dialogs[slot as usize].get()
}

pub(crate) fn ee_won_logicshell_made_killed(logic: *const c_void) -> bool {
    made_of(logic).killed.get()
}

/// Stores `len` bytes from `data` into the promotion-link buffer of a Rust-made `RustLogic`.
///
/// # Safety
/// `logic` must be a live Rust-made `RustLogic`; if `len > 0`, `data` must point to `len` readable bytes.
pub(crate) unsafe fn ee_won_logicshell_made_set_text(logic: *mut c_void, data: *const u8, len: usize) {
    let mut t = made_of(logic).text.borrow_mut();
    t.clear();
    if !data.is_null() && len > 0 {
        // SAFETY: caller's slice of `len` bytes
        t.extend_from_slice(unsafe { std::slice::from_raw_parts(data, len) });
    }
}

/// Returns the promotion-link buffer pointer and writes its length into `out_len`.
///
/// # Safety
/// `logic` must be a live Rust-made `RustLogic`; `out_len` must be null or writable.
pub(crate) unsafe fn ee_won_logicshell_made_text(logic: *const c_void, out_len: *mut usize) -> *const u8 {
    let t = made_of(logic).text.borrow();
    if !out_len.is_null() {
        // SAFETY: caller's out pointer
        unsafe { *out_len = t.len() };
    }
    t.as_ptr()
}

/// A new completion of `logic` (null unbound): `ShellCompletion(logic, done, code)` with its `mCheckTracker` set
/// for a tracked run (a Rust-made completion since R6 WON round 52, holding the logic, run on the window thread:
/// [`lobby_completion`]; no reference taken yet).
fn completion(logic: *mut c_void, done: EeWonLogicShellDone, code: i32, tracked: bool) -> *mut c_void {
    if !is_made(logic) {
        return std::ptr::null_mut();
    }
    lobby_completion(logic, move |l, op| {
        let m = made_of(l);
        let obj = m.rust.borrow().clone();
        // SAFETY: `l` and `op` are live
        unsafe {
            ee_won_logicshell_done(
                m.kind,
                obj.as_ref(),
                done,
                code as isize,
                op,
                m.killed.get(),
                tracked,
                made_untrack,
                l,
            );
        }
    })
}

/// A reference held on a C++ RefCount (a `SmartPtr` member of the completion classes that went).
struct HeldCpp(usize);
impl HeldCpp {
    fn new(o: *mut c_void) -> HeldCpp {
        // SAFETY: the caller's live RefCount
        unsafe { ee_won_net::rc::add(o) };
        HeldCpp(o as usize)
    }
}
impl Drop for HeldCpp {
    fn drop(&mut self) {
        // SAFETY: the reference `new` took
        unsafe { ee_won_net::rc::release(self.0 as *mut c_void) };
    }
}

/// `LobbyCompletion<T>` (`LobbyCompletionBase` and its `LobbyCompletionEvent`, WONLobbyPrv.cpp's until R6 WON round
/// 52): a Rust-made completion holding the C++ object `held` whose call runs `run(held, op)` on the window thread,
/// at once there or posted as a window event holding the op (ee_won_gui gamewin.rs run_on_window_thread); no
/// reference taken yet.
pub(crate) fn lobby_completion(
    held: *mut c_void,
    run: impl Fn(*mut c_void, *mut c_void) + Send + Sync + 'static,
) -> *mut c_void {
    let body = std::sync::Arc::new((HeldCpp::new(held), run));
    ee_won_net::opobj::EeWonCompletion::make_with(Some(ee_won_net::opobj::ee_won_completion_new_rc), move |op| {
        let body = body.clone();
        let op = HeldCpp::new(op);
        ee_won_gui::gamewin::run_on_window_thread(Box::new(move || {
            (body.1)(body.0 .0 as *mut c_void, op.0 as *mut c_void);
            drop(op);
            drop(body);
        }));
    })
}

/// `new ShellCompletion(logic, done)` for the LAN kind's C++ host cases (WONLobbyPrv.cpp; the class went in R6 WON
/// round 52): a Rust-made completion of the shell `logic`, untracked, code 0 (null unbound).
pub(crate) fn ee_won_logicshell_completion(logic: *mut c_void, done: EeWonLogicShellDone) -> *mut c_void {
    completion(logic, done, 0, false)
}

/// `logic->mTracker`'s Rust object (null unbound).
fn tracker(logic: *mut c_void) -> *const EeWonOpTracker {
    if is_made(logic) {
        made_of(logic).tracker
    } else {
        std::ptr::null()
    }
}

/// `logic->mSlot[slot].get()` (null unbound).
pub(crate) fn slot(logic: *mut c_void, slot: i32) -> *mut c_void {
    if is_made(logic) {
        made_of(logic).slots[slot as usize].get()
    } else {
        std::ptr::null_mut()
    }
}

/// `logic->mSlot[slot] = obj` (the slot's reference; null clears it; nothing unbound).
fn set_slot(logic: *mut c_void, slot: i32, obj: *mut c_void) {
    if is_made(logic) {
        assign_rc(&made_of(logic).slots[slot as usize], obj);
    }
}

/// InitLogic's firewall test address (RustLogic's `mAddr` until R6 WON lobby and network round 42), with the shell
/// it belongs to: another shell's reads the default (invalid) address, as a new logic's member was.
static FIREWALL_ADDR: std::sync::Mutex<Option<(usize, ee_won_net::ipobj::EeWonIpAddr)>> = std::sync::Mutex::new(None);

/// The server context `LobbyGetXServers()` (`InitList(a)`'s: 1 auth, 2 account, 3 firewall, 4 patch).
fn init_list(which: isize) -> Option<*mut c_void> {
    use crate::lobbyprv::{servers, Servers as S};
    servers(match which {
        1 => S::Auth,
        2 => S::Account,
        3 => S::Firewall,
        4 => S::Patch,
        _ => return Some(std::ptr::null_mut()),
    })
}

/// `logic->mDialog[slot]`: its Rust object and its C++ `Component*` (None unbound or without the dialog).
fn dialog(logic: *mut c_void, slot: i32) -> Option<(crate::lobbydlg::LobbyDlgRef, isize)> {
    if !is_made(logic) {
        return None;
    }
    let cpp = made_of(logic).dialogs[slot as usize].get();
    let d = crate::lobbydlg::ee_won_lobbydlg_of(cpp)?;
    Some((d, cpp as isize))
}

/// `logic->mDialog[slot]->LCall(call, a, b)`.
fn dlg_lcall(
    logic: *mut c_void,
    slot: i32,
    call: crate::lobbydlg::EeWonLobbyDlgCall,
    a: isize,
    b: isize,
) -> Option<isize> {
    let (d, _) = dialog(logic, slot)?;
    Some(d.call(call, a, b, 0))
}

/// `LobbyDoDialog(logic->mDialog[slot].get())` (-1 without a lobby).
fn dlg_do(logic: *mut c_void, slot: i32) -> Option<isize> {
    let (_, cpp) = dialog(logic, slot)?;
    let r = crate::lobbyprv::dlg_call(crate::dlglogic::EeWonDlgLogicCall::DoDialog, cpp, 0, 0);
    Some(r.map_or(-1, |r| r as i32 as isize))
}

/// `LobbyDoDialog(logic->mDialog[slot])` asked instead of run (P3-6 step 2): the dialog shown modal without a
/// nested loop (shown to an external UI as `kind`; none: the lobby's own dialog only), and `then` given its answer
/// once it has ended: the external UI's ([`crate::lanview::answer_dialog`]), else read from the dialog's own
/// controls ([`crate::lobbydlg::EeWonLobbyDlg::answer`]). Without the dialog `then` runs at once with a cancel.
fn ask(
    logic: usize,
    slot: i32,
    kind: Option<crate::lanview::LobbyDialogKind>,
    then: impl FnOnce(crate::lanview::DialogAnswer) + Send + 'static,
) {
    let Some((d, cpp)) = dialog(std::ptr::with_exposed_provenance_mut(logic), slot) else {
        return then(crate::lanview::DialogAnswer::cancel());
    };
    let shown = kind.map(crate::lanview::push_dialog_asked);
    crate::lobbyprv::dlg_begin(
        cpp,
        Box::new(move |result| {
            let answer = shown.as_ref().and_then(|_| crate::lanview::take_answer()).unwrap_or_else(|| d.answer(result));
            drop(shown);
            then(answer);
        }),
    );
}

/// LanLogic's ChangeLanName dialog asked (`Reset`, then the dialog): its answer the name.
pub(crate) fn ask_lan_name(logic: usize, then: impl FnOnce(crate::lanview::DialogAnswer) + Send + 'static) {
    let shell = std::ptr::with_exposed_provenance_mut(logic);
    let _ = dlg_lcall(shell, LAN_NAME, crate::lobbydlg::EeWonLobbyDlgCall::Reset, 0, 0);
    ask(logic, LAN_NAME, Some(crate::lanview::LobbyDialogKind::LanName), then);
}

/// LanLogic's ChangeLanPort dialog asked for the broadcast port `port` (the game's port set, the port, `Reset`,
/// then the dialog): its answer the port's text.
pub(crate) fn ask_lan_port(logic: usize, port: u16, then: impl FnOnce(crate::lanview::DialogAnswer) + Send + 'static) {
    let shell = std::ptr::with_exposed_provenance_mut(logic);
    use crate::lobbydlg::EeWonLobbyDlgCall as LD;
    let game_port = crate::lobbyprv::ee_won_lobbyprv_get(crate::lobbyprv::EeWonLobbyPrvField::LobbyPort) as u16;
    let _ = dlg_lcall(shell, LAN_PORT, LD::SetGamePort, game_port as isize, 0);
    let _ = dlg_lcall(shell, LAN_PORT, LD::SetPort, port as isize, 0);
    let _ = dlg_lcall(shell, LAN_PORT, LD::Reset, 0, 0);
    ask(logic, LAN_PORT, Some(crate::lanview::LobbyDialogKind::LanPort), then);
}

/// LanLogic's direct connect dialog asked (`Reset`, then the dialog): its answer the name and the address.
pub(crate) fn ask_direct_connect(logic: usize, then: impl FnOnce(crate::lanview::DialogAnswer) + Send + 'static) {
    let shell = std::ptr::with_exposed_provenance_mut(logic);
    let _ = dlg_lcall(shell, LAN_DIRECT_CONNECT, crate::lobbydlg::EeWonLobbyDlgCall::Reset, 0, 0);
    ask(logic, LAN_DIRECT_CONNECT, Some(crate::lanview::LobbyDialogKind::DirectConnect), then);
}

/// LanLogic's join password dialog asked (`Reset`, then the dialog): its answer the password.
pub(crate) fn ask_lan_password(logic: usize, then: impl FnOnce(crate::lanview::DialogAnswer) + Send + 'static) {
    let shell = std::ptr::with_exposed_provenance_mut(logic);
    let _ = dlg_lcall(shell, LAN_PASSWORD, crate::lobbydlg::EeWonLobbyDlgCall::Reset, 0, 0);
    ask(logic, LAN_PASSWORD, Some(crate::lanview::LobbyDialogKind::Password), then);
}

/// InitLogic's network adapter dialog asked (`Reset`, then the dialog, which an external UI reads and presses as
/// the lobby's own: `lanview::adapter_dialog`): on its OK the adapter it has selected set.
pub(crate) fn ask_adapter(logic: usize) {
    let shell = std::ptr::with_exposed_provenance_mut(logic);
    let _ = dlg_lcall(shell, INIT_ADAPTER, crate::lobbydlg::EeWonLobbyDlgCall::Reset, 0, 0);
    let Some((d, cpp)) = dialog(shell, INIT_ADAPTER) else { return };
    let shown = crate::lanview::push_dialog_on(crate::lanview::LobbyDialogKind::ChooseAdapter, Some(d.clone()));
    crate::lobbyprv::dlg_begin(
        cpp,
        Box::new(move |result| {
            drop(shown);
            if result as isize == crate::lobbydlg::DIALOG_OK {
                let address = d.call(crate::lobbydlg::EeWonLobbyDlgCall::SelectedAddress, 0, 0, 0) as u32 as i32;
                crate::gameprv::ee_won_lobby_set_network_adapter(address);
            }
        }),
    );
}

/// AccountLogic's ShowCredits without its nested loop: the credits reset and scrolling, the dialog begun (an
/// external UI shows it as the lobby's Credits), its scrolling stopped once it has ended.
pub(crate) fn show_credits(logic: usize) {
    use crate::lobbydlg::EeWonLobbyDlgCall as LD;
    let shell = std::ptr::with_exposed_provenance_mut(logic);
    let _ = dlg_lcall(shell, ACCOUNT_CREDITS, LD::ResetScrolling, 0, 0);
    let _ = dlg_lcall(shell, ACCOUNT_CREDITS, LD::StartScrolling, 0, 0);
    let Some((d, cpp)) = dialog(shell, ACCOUNT_CREDITS) else { return };
    let shown = crate::lanview::push_dialog(crate::lanview::LobbyDialogKind::Credits, 0, 0);
    crate::lobbyprv::dlg_begin(
        cpp,
        Box::new(move |_| {
            drop(shown);
            d.call(LD::StopScrolling, 0, 0, 0);
        }),
    );
}

/// StagingLogic's create game dialog asked for the game type `game_type` (`SetGameType`, `Reset`, then the dialog; no
/// external UI shows it: the LAN screen hosts with its own form): its answer as [`crate::lobbydlg`]'s.
pub(crate) fn ask_create_game(
    logic: usize,
    game_type: i32,
    then: impl FnOnce(crate::lanview::DialogAnswer) + Send + 'static,
) {
    let shell = std::ptr::with_exposed_provenance_mut(logic);
    use crate::lobbydlg::EeWonLobbyDlgCall as LD;
    let _ = dlg_lcall(shell, STAGING_CREATE_GAME, LD::SetGameType, game_type as isize, 0);
    let _ = dlg_lcall(shell, STAGING_CREATE_GAME, LD::Reset, 0, 0);
    ask(logic, STAGING_CREATE_GAME, None, then);
}

/// The dialog slots (WONLobbyLogic.h's, WONLobbyLan.h's and WONLobbyStaging.h's enums).
const ROUTING_ADD_FRIEND: i32 = 0;
const ROUTING_ADMIN_ACTION: i32 = 1;
const ROUTING_BAD_USER: i32 = 2;
const ROUTING_CREATE_ROOM: i32 = 3;
const ROUTING_ROOM: i32 = 4;
const ROUTING_PASSWORD: i32 = 5;
const ACCOUNT_CREDITS: i32 = 0;
const ACCOUNT_TOU: i32 = 1;
const INIT_ADAPTER: i32 = 0;
const LAN_DIRECT_CONNECT: i32 = 0;
const LAN_NAME: i32 = 1;
const LAN_PORT: i32 = 2;
const LAN_PASSWORD: i32 = 3;
const STAGING_CREATE_GAME: i32 = 0;
/// The staging kind's slots (`kStagingGame`, `kStagingMyClient`, `kStagingJoinOp`: WONLobbyStaging.h).
const STAGING_GAME: i32 = 0;
const STAGING_MY_CLIENT: i32 = 1;
const STAGING_JOIN_OP: i32 = 2;

/// InitLogic's slots (WONLobbyLogic.h's kInitSession, kInitAcceptOp, kInitFirewallSocket).
const INIT_SESSION: i32 = 0;
const INIT_ACCEPT_OP: i32 = 1;
const INIT_FIREWALL_SOCKET: i32 = 2;
/// The firewall accept op's timeout (the original's `gLobbyAcceptTimeout`, 20000 ms; nothing changed it).
const ACCEPT_TIMEOUT: u32 = 20000;

/// `LobbyLogic::RunOp(op, completion, timeout)` (`done` none: a NULL completion) or, `tracked`, `RunTrackedOp`:
/// the op's completion set, the op tracked, run async (`LobbyRunOp`: a 0 timeout is the lobby's 60 s).
fn run_op(logic: *mut c_void, op: isize, done: Option<(EeWonLogicShellDone, i32)>, tracked: bool, timeout: u32) {
    let op = op as *mut c_void;
    let c = done.map_or(std::ptr::null_mut(), |(d, code)| completion(logic, d, code, tracked));
    net::op_set_completion(op, c);
    if tracked {
        let t = tracker(logic);
        if !t.is_null() {
            // SAFETY: the logic's live tracker and the caller's op
            unsafe { ee_won_op_tracker_add(t, op, 0) };
        }
    }
    net::op_run_async(op, if timeout == 0 { 60000 } else { timeout });
}

/// RoutingLogic's host cases of its completions and runs (RoutingLogic.cpp's until R6 WON lobby and network round
/// 40), answered here in the game (`logic` the shell; `None`: the host's).
pub(crate) fn route_op(
    logic: *mut c_void,
    op: crate::routelogic::EeWonRouteLogicOp,
    a: isize,
    b: isize,
    c: isize,
    d: isize,
) -> Option<isize> {
    use crate::dlglogic::EeWonDlgLogicCall as DC;
    use crate::lobbyprv::{dlg_call, logic_call, staging_call, Logic};
    use crate::logics::EeWonLogicCall as LC;
    use crate::resource::string_slot as res;
    use crate::routelogic::EeWonRouteLogicOp as R;
    use crate::stagingobj::EeWonStagingCall as SC;
    use EeWonLogicShellDone as D;
    if !is_made(logic) {
        return None;
    }
    let p = a as *mut c_void;
    // the lobby's dialog and ping logics (LobbyServiceSupport.cpp's forwards until R6 WON lobby and network round
    // 41; the texts resource rows)
    match op {
        R::RunWithStatus => return crate::lobbyprv::run_with_status(a, b, c, d & 0xff, (d >> 8) as u32 as isize),
        R::BadUserIds => {
            let mut ids = Vec::<u32>::new();
            dlg_lcall(logic, 2, crate::lobbydlg::EeWonLobbyDlgCall::GetIds, &mut ids as *mut Vec<u32> as isize, 0);
            for id in ids {
                // SAFETY: `a` is the `Vec<u32>` pointer passed by `routelogic.rs`
                unsafe { crate::routelogic::ee_won_routelogic_push(a as *mut c_void, u64::from(id)) };
            }
            return Some(0);
        }
        R::UserCanceledLast => return dlg_call(DC::Field, 0, 0, 0).map(|r| (r != 0) as isize),
        R::MessageBox => return dlg_call(DC::ShowError, res(a as usize), res(b as usize), 0).map(|_| 0),
        R::YesNo => return dlg_call(DC::ShowOkCancel, res(a as usize), res(b as usize), 1).map(|r| r as i32 as isize),
        // `LobbyKillPings(NULL)`, `LobbyGetNumPingsToDo()`, `LobbyPingGame(a, false)`
        R::Lobby if a == 1 => return logic_call(Logic::Ping, LC::PingKill, 0, 0, 0).map(|_| 0),
        R::Lobby if a == 6 => return logic_call(Logic::Ping, LC::PingNumToDo, 0, 0, 0).map(|r| r as i32 as isize),
        R::PingGame => return logic_call(Logic::Ping, LC::PingGame, a, 0, 0).map(|_| 0),
        // the staging logic's: `LobbyGameDisconnected(b)`, `LobbyLeaveGame(b)`, `LobbyHostGame()`, `LobbyLogout(false)`,
        // a client's leave, kick (ours or the server's) and a game's join
        R::Lobby if a == 2 => return staging_call(SC::HandleDisconnect, 0, 0, (b != 0) as isize).map(|_| 0),
        R::Lobby if a == 3 => return staging_call(SC::LeaveGame, 0, 0, (b != 0) as isize).map(|r| (r != 0) as isize),
        R::Lobby if a == 5 => return staging_call(SC::HostGame, 0, 0, 0).map(|_| 0),
        R::Lobby if a == 7 => return staging_call(SC::Logout, 0, 0, 0).map(|_| 0),
        R::ClientLeftGame => return staging_call(SC::HandleClientLeft, 0, a, 0).map(|_| 0),
        R::ClientKicked => return staging_call(SC::HandleKicked, 0, a, (b != 0) as isize).map(|_| 0),
        R::KickClient => return staging_call(SC::KickClient, 0, a, (b != 0) as isize).map(|_| 0),
        R::JoinGame => return staging_call(SC::JoinGame, a, 0, 0).map(|_| 0),
        // `GetMyLobbyGame()`, `GetMyLobbyClient()`, `LobbyGetServerList()` (the staging and routing logics' slots)
        R::MyGame => return crate::lobbyprv::my_game(),
        R::MyClient => return crate::lobbyprv::my_client(),
        R::LobbyServerList => return crate::lobbyprv::server_list(),
        // `LobbyGetChatCommandParser()`, `LobbyGetUDPManager()`
        R::Parser => return crate::lobbyprv::chat_parser(),
        R::UdpManager => return crate::lobbyprv::udp_manager(),
        // `LobbyGetAccountServers()`, `LobbyGetRoomDirServers()` held (R6 WON lobby and network round 42)
        R::AccountServers => return crate::lobbyprv::servers(crate::lobbyprv::Servers::Account).map(|p| p as isize),
        R::RoomDirServers => {
            let p = crate::lobbyprv::servers(crate::lobbyprv::Servers::RoomDir)?;
            net::ref_add(p);
            return Some(p as isize);
        }
        // the routing logic's dialogs (`DialogDo` a: 1 add friend, 2 admin action, 3 bad user, 4 create room, 5
        // password, 6 room)
        R::DialogDo => {
            let (slot, kind) = match a {
                1 => (ROUTING_ADD_FRIEND, Some(crate::lanview::LobbyDialogKind::AddFriend)),
                2 => (ROUTING_ADMIN_ACTION, None),
                3 => (ROUTING_BAD_USER, None),
                4 => (ROUTING_CREATE_ROOM, None),
                5 => (ROUTING_PASSWORD, Some(crate::lanview::LobbyDialogKind::Password)),
                6 => (ROUTING_ROOM, None),
                _ => return Some(0),
            };
            let _guard = kind.map(|k| {
                crate::lanview::push_dialog_with_input(
                    k,
                    0,
                    0,
                    crate::lanview::DialogInputTarget { logic: logic as isize, slot: slot as usize, member: 0 },
                )
            });
            return dlg_do(logic, slot);
        }
        R::DialogReset => {
            use crate::lobbydlg::EeWonLobbyDlgCall::Reset;
            match a {
                1 => dlg_lcall(logic, ROUTING_ADD_FRIEND, Reset, 0, 0)?,
                2 => dlg_lcall(logic, ROUTING_ADMIN_ACTION, Reset, b as i32 as isize, c)?,
                4 => dlg_lcall(logic, ROUTING_CREATE_ROOM, Reset, (b != 0) as isize, 0)?,
                5 => dlg_lcall(logic, ROUTING_PASSWORD, Reset, 0, 0)?,
                _ => 0,
            };
            return Some(0);
        }
        // the room directory's listing as its Rust list (`new DirList(RS(a)->GetEntities(EE_WON_REQOP_DIR_LIST))`,
        // `->empty()`, `delete`: RoutingHost's until R6 WON lobby and network round 42; DirUpdate reads it so)
        R::DirEntitiesNew => {
            let h = ee_won_net::cppcore::host_op_of(p).map_or(std::ptr::null(), |h| h as *const _);
            // SAFETY: the op's live Rust op or null (an empty listing)
            return Some(unsafe {
                ee_won_net::dirlist::ee_won_dirlist_of_op(h, ee_won_net::reqdir::EE_WON_REQOP_DIR_LIST, 0)
            } as isize);
        }
        // SAFETY: a listing DirEntitiesNew made
        R::DirListEmpty => return Some((unsafe { ee_won_net::dirlist::ee_won_dirlist_len(p.cast()) } == 0) as isize),
        R::DirListFree => {
            // SAFETY: as above, given back once
            unsafe { ee_won_net::dirlist::ee_won_dirlist_free(p.cast()) };
            return Some(0);
        }
        // the bad user dialog's `SetUserList(((RoutingOp*)a)->mRust, b != 0)` (RoutingHost's until R6 WON lobby and
        // network round 42)
        R::BadUserSet => {
            use crate::lobbydlg::EeWonLobbyDlgCall as LD;
            let list = net::route_op_rust(p) as isize;
            return dlg_lcall(logic, ROUTING_BAD_USER, LD::SetUserList, list, (b != 0) as isize).map(|_| 0);
        }
        // the admin action dialog's `ApplyToServer` (0 or 1) and `NumSeconds`
        R::DialogNum if a == 1 => {
            use crate::lobbydlg::EeWonLobbyDlgCall as LD;
            return dlg_lcall(logic, ROUTING_ADMIN_ACTION, LD::ApplyToServer, 0, 0).map(|r| (r != 0) as isize);
        }
        R::DialogNum if a == 2 => {
            use crate::lobbydlg::EeWonLobbyDlgCall as LD;
            return dlg_lcall(logic, ROUTING_ADMIN_ACTION, LD::NumSeconds, 0, 0).map(|r| r as u32 as isize);
        }
        _ => {}
    }
    match op {
        // `L->RunOp(AO(a), NULL, 0)`
        R::RunOp => run_op(logic, a, None, false, 0),
        // `L->RunOp(AO(a), new ShellCompletion(L, RouteUserStatus), 10000)`
        R::StatusOpRun => run_op(logic, a, Some((D::RouteUserStatus, 0)), false, 10000),
        // `L->RunTrackedOp(AO(a), new ShellCompletion(L, RouteGroups), 0)`
        R::RunTrackedGroups => run_op(logic, a, Some((D::RouteGroups, 0)), true, 0),
        // `RC(a)->SetOpCompletion(b, new ShellCompletion(L, RouteNotify, c))`
        R::ConnSetNotice => {
            net::routeconn_set_completion(p, b as i32, completion(logic, D::RouteNotify, c as i32, false))
        }
        // `RC(a)->SetCloseCompletion(new ShellCompletion(L, RouteClosed))`
        R::ConnSetClose => net::queue_set_close_completion(p, completion(logic, D::RouteClosed, 0, false)),
        // the game `b`'s summary advertised on the connection `a` as data object `c`: CreateDataObject(true, c, the
        // game data type "G", L"", the summary, NULL) (RoutingHost's BufNew, GameWriteSummary, ConnCreateGameObject
        // and BufFree until R6 WON lobby and network round 42)
        R::ConnAdvertise => {
            use ee_won_net::routecpp::{request, Value, EE_WON_RTQ_CREATE_DATA};
            let summary = crate::modelbuf::summary_bytes(b as *mut c_void)?;
            let n = |num: i64| Value { num, bytes: Vec::new() };
            let values = [
                n(1),
                n(c as u16 as i64),
                Value { num: 0, bytes: b"G".to_vec() },
                n(0),
                Value { num: 1, bytes: summary },
            ];
            request(p, EE_WON_RTQ_CREATE_DATA, &values, std::ptr::null_mut());
        }
        // SubscribeDataObject(0xffff, the game data type "G", false, the notice completion of code 21)
        R::ConnSubscribeGames => {
            use ee_won_net::routecpp::{request, Value, EE_WON_RTQ_READ_DATA};
            let n = |num: i64| Value { num, bytes: Vec::new() };
            let values = [n(1), n(0xffff), Value { num: 0, bytes: b"G".to_vec() }, n(0)];
            request(p, EE_WON_RTQ_READ_DATA, &values, completion(logic, D::RouteNotify, 21, false));
        }
        _ => return None,
    }
    Some(0)
}

/// PingLogic's host cases of its completions, runs, receive and tracker (PingLogic.cpp's until R6 WON lobby and
/// network round 40) and InitLogic's tracked runs, accept op and network op makers (round 41), answered here in the
/// game (`None`: the host's).
pub(crate) fn logic_op(
    logic: *mut c_void,
    op: crate::logics::EeWonLogicOp,
    a: isize,
    b: isize,
    c: isize,
    d: isize,
) -> Option<isize> {
    use crate::dlglogic::EeWonDlgLogicCall as DC;
    use crate::lobbyprv::dlg_call;
    use crate::logics::EeWonLogicOp as O;
    use crate::resource::string_slot as res;
    use EeWonLogicShellDone as D;
    if !is_made(logic) {
        return None;
    }
    // AccountLogic's boxes and status waits over the lobby's dialog logic, the screen and ping notes over the routing
    // and staging logics (LobbyServiceSupport.cpp's forwards until
    // R6 WON lobby and network round 41; the texts resource rows)
    match op {
        // AccountLogic's ops (WONLobbyPrv.cpp's until R6 WON round 53): the certificate, the account query and the
        // password and info e-mails, held
        O::GetCertNew => return Some(net::new_get_cert(a as *mut c_void) as isize),
        O::GetAccountNew => {
            let q = ee_won_net::reqmake::ee_won_reqmake_get_account();
            return Some(net::new_auth_request(q, a as *mut c_void, b as *mut c_void) as isize);
        }
        O::PasswordEmailNew | O::InfoEmailNew => {
            // SAFETY: the caller's bytes (`b` at `a`)
            let q = unsafe {
                if op == O::PasswordEmailNew {
                    ee_won_net::adminop::ee_won_reqop_password_email(a as *const u8, b as usize)
                } else {
                    ee_won_net::adminop::ee_won_reqop_info_email(a as *const u8, b as usize)
                }
            };
            return Some(net::new_request(q, c as *mut c_void) as isize);
        }
        O::YesNoRes => {
            return dlg_call(DC::ShowOkCancel, res(a as usize), res(b as usize), 1).map(|r| r as i32 as isize)
        }
        // a box shown, not waited for (P3-6 step 2: AccountLogic's invalid CD key box comes last before its return)
        O::MessageBoxRes => {
            crate::lobbyops::begin_message_box_res(a as usize, b as usize);
            return Some(0);
        }
        O::RunWithStatusRes => return crate::lobbyprv::run_with_status(a, b, c, d & 0xff, (d >> 8) as u32 as isize),
        // `LobbyEnterInternetScreen(a != 0)` (AccountLogic's), `LobbyNotifyPingChange(a)` (PingLogic's)
        O::EnterInternet => {
            use crate::routelogic::EeWonRouteLogicCall as RC;
            return crate::lobbyprv::route_call(RC::EnterInternet, (a != 0) as isize, 0).map(|_| 0);
        }
        O::NotifyPing => {
            use crate::stagingobj::EeWonStagingCall as SC;
            return crate::lobbyprv::staging_call(SC::NotifyPingChange, a, 0, 0).map(|_| 0);
        }
        // `GetMyLobbyGame()`
        O::MyGame => return crate::lobbyprv::my_game(),
        // `LobbyGetUDPManager()`
        O::UdpManager => return crate::lobbyprv::udp_manager(),
        // AccountLogic's credits and terms dialogs (a call `a` on one, its run), InitLogic's adapter dialog
        O::CreditsLCall | O::TouLCall => {
            let slot = if op == O::CreditsLCall { ACCOUNT_CREDITS } else { ACCOUNT_TOU };
            // SAFETY: the host's contract: `a` is one of the dialog's calls
            let call = unsafe { std::mem::transmute::<u32, crate::lobbydlg::EeWonLobbyDlgCall>(a as u32) };
            return dlg_lcall(logic, slot, call, 0, 0).map(|_| 0);
        }
        O::TouDo => {
            let _guard = crate::lanview::push_dialog(crate::lanview::LobbyDialogKind::TermsOfUse, 0, 0);
            return dlg_do(logic, ACCOUNT_TOU);
        }
        _ => {}
    }
    let p = a as *mut c_void;
    // the logic's bytes at `ptr`, `len` long (none for a null pointer)
    let text = |ptr: isize, len: isize| -> &[u8] {
        if ptr == 0 || len <= 0 {
            return &[];
        }
        // SAFETY: the Rust logic's own bytes, live over the call
        unsafe { std::slice::from_raw_parts(ptr as *const u8, len as usize) }
    };
    let run = |done: D| {
        run_op(logic, a, Some((done, 0)), true, 0);
        0
    };
    let r = match op {
        // `LobbyDoCDKeyCheck()`: the lobby config's flag (R6 WON lobby and network round 41)
        O::DoCDKeyCheck => crate::lobbyconf::current().is_some_and(|c| c.cd_key_check) as isize,
        // `((UDPManager*)a)->SetDefaultCompletion(new ShellCompletion(logic, PingRecv))`
        O::SetDefaultRecv => {
            net::udp_set_default_completion(a as *mut c_void, completion(logic, D::PingRecv, 0, false));
            0
        }
        // `logic->RunTrackedOp((AsyncOp*)a, new ShellCompletion(logic, PingDone), b)`
        O::RunTracked => {
            run_op(logic, a, Some((D::PingDone, 0)), true, b as u32);
            0
        }
        // InitLogic's `aLogic->RunTrackedOp((AsyncOp*)a, new ShellCompletion(aLogic, Init...), 0)`
        O::RunTrackedDns => run(D::InitDns),
        O::RunTrackedDocument => run(D::InitDocument),
        O::RunTrackedDirectory => run(D::InitDirectory),
        O::RunTrackedVersion => run(D::InitVersion),
        O::RunTrackedFirewall => run(D::InitFirewall),
        // InitLogic's accept op: `RunOp(mAcceptOp, new ShellCompletion(aLogic, InitAccept), gLobbyAcceptTimeout)`,
        // whether `a` is it, whether there is one (and a firewall socket), `mAcceptOp->Kill(true)`
        O::AcceptOpRun => {
            run_op(logic, slot(logic, INIT_ACCEPT_OP) as isize, Some((D::InitAccept, 0)), false, ACCEPT_TIMEOUT);
            0
        }
        O::IsAcceptOp => (a as *mut c_void == slot(logic, INIT_ACCEPT_OP)) as isize,
        O::HasAcceptOp => (!slot(logic, INIT_ACCEPT_OP).is_null()) as isize,
        O::HasFirewallSocket => (!slot(logic, INIT_FIREWALL_SOCKET).is_null()) as isize,
        O::AcceptOpKill => {
            net::op_kill(slot(logic, INIT_ACCEPT_OP), true);
            0
        }
        O::AcceptOpHasSocket => (!net::socketop_socket(slot(logic, INIT_ACCEPT_OP)).is_null()) as isize,
        // the accept op and firewall socket slots, the firewall address (InitHost's until R6 WON lobby and network
        // round 42): `mAcceptOp = NULL`, `= new SocketOp(Accept, socket)` (op a's socket or the firewall socket),
        // `mFirewallSocket = NULL`, `->Fn2B0D90(LobbyGetLobbyPort(), 0)`, `mAcceptOp->GetSocket()->Close()`
        O::ClearAcceptOp => {
            set_slot(logic, INIT_ACCEPT_OP, std::ptr::null_mut());
            0
        }
        O::AcceptOpNewFrom | O::AcceptOpNewFirewall => {
            let socket =
                if op == O::AcceptOpNewFrom { net::socketop_socket(p) } else { slot(logic, INIT_FIREWALL_SOCKET) };
            let accept = net::new_socket_op(
                ee_won_net::cppcore::EeWonCoreSocketOp::Accept,
                socket,
                std::ptr::null_mut(),
                None,
                0,
            );
            set_slot(logic, INIT_ACCEPT_OP, accept);
            0
        }
        O::FirewallSocketDrop => {
            set_slot(logic, INIT_FIREWALL_SOCKET, std::ptr::null_mut());
            0
        }
        O::FirewallBind => {
            let port = crate::lobbyprv::ee_won_lobbyprv_get(crate::lobbyprv::EeWonLobbyPrvField::LobbyPort) as u16;
            net::socket_bind_local(slot(logic, INIT_FIREWALL_SOCKET), port) as isize
        }
        O::AcceptOpCloseSocket => {
            net::socket_close(net::socketop_socket(slot(logic, INIT_ACCEPT_OP)));
            0
        }
        // the firewall op's `SetListenPort(LobbyGetLobbyPort())`, `LobbySetPublicAddress(its GetPublicAddr())`
        O::FirewallSetListenPort => {
            let port = crate::lobbyprv::ee_won_lobbyprv_get(crate::lobbyprv::EeWonLobbyPrvField::LobbyPort);
            net::hostop_set(p, ee_won_net::fwhost::EE_WON_FWOP_LISTEN_PORT, port, &[], std::ptr::null_mut());
            0
        }
        O::SetPublicAddress => {
            let addr = net::hostop_addr(p, ee_won_net::fwhost::EE_WON_FWOP_PUBLIC_ADDR);
            // SAFETY: the address, live over the call
            crate::lobbyprv::set_public_addr(&addr);
            0
        }
        // `mAddr = FW(a)->GetCurAddr()`; the accepted socket of op a from `mAddr`'s host
        O::SetFirewallAddress => {
            let addr = net::hostop_addr(p, ee_won_net::reqhost::EE_WON_REQHOST_CUR_ADDR);
            *FIREWALL_ADDR.lock().unwrap_or_else(|e| e.into_inner()) = Some((logic as usize, addr));
            0
        }
        O::AcceptedFromFirewall => {
            let host = FIREWALL_ADDR
                .lock()
                .unwrap_or_else(|e| e.into_inner())
                .as_ref()
                .filter(|(l, _)| *l == logic as usize)
                .map_or(0, |(_, a)| a.host());
            (net::socket_dest_addr(net::socketop_accepted(p)).host() == host) as isize
        }
        // the server lists (`LobbyGetXServers()`, InitList's): the list, its count, an address or a directory's
        // added, the directory servers emptied, the room directory's empty test
        O::InitListGet => init_list(a)? as isize,
        O::ServerCount => net::context_len(init_list(a)?) as u32 as isize,
        O::DirServers => crate::lobbyprv::servers(crate::lobbyprv::Servers::Dir)? as isize,
        O::FirewallServers => crate::lobbyprv::servers(crate::lobbyprv::Servers::Firewall)? as isize,
        O::RoomDirServersGet => crate::lobbyprv::servers(crate::lobbyprv::Servers::RoomDir)? as isize,
        O::AccountServers => crate::lobbyprv::servers(crate::lobbyprv::Servers::Account)? as isize,
        O::RoomDirEmpty => {
            (net::context_len(crate::lobbyprv::servers(crate::lobbyprv::Servers::RoomDir)?) < 1) as isize
        }
        O::DirServersRemoveAll => {
            net::context_clear(crate::lobbyprv::servers(crate::lobbyprv::Servers::Dir)?);
            0
        }
        O::ServerAddAddress => {
            net::context_add_host_port(p, text(b, c));
            0
        }
        O::ServerAddFromDir => {
            net::context_add_from_op_dir(p, b as *mut c_void, ee_won_net::reqdir::EE_WON_REQOP_DIR_LIST, c as i64);
            0
        }
        // InitLogic's network ops (WONLobbyPrv.cpp's InitHost until R6 WON lobby and network round 41): each made
        // held, or set, or run on a server list
        O::DnsOpNew => net::new_dns_test(text(a, b)) as isize,
        O::HttpDocNew => net::new_http_document(a as i32, text(b, c)) as isize,
        O::HttpDocSetConfig => {
            net::hostop_set(p, ee_won_net::httpdoc::EE_WON_HTTPDOC_CONFIG, 0, text(b, c), std::ptr::null_mut());
            0
        }
        O::HttpDocSetSession => {
            net::hostop_set(p, ee_won_net::httpdoc::EE_WON_HTTPDOC_SESSION, 0, &[], slot(logic, INIT_SESSION));
            0
        }
        O::HttpGetNew => net::new_http_get_url(text(a, b)) as isize,
        O::HttpGetSetPromotionCompletion => {
            net::op_set_completion(p, completion(logic, D::InitPromotionImage, 0, false));
            0
        }
        O::SessionAddOp => {
            net::http_session_add_op(slot(logic, INIT_SESSION), p);
            0
        }
        O::RequestNew => net::new_request(b as *mut ee_won_net::reqop::EeWonReqOp, p) as isize,
        O::FirewallOpNew => net::new_firewall(p) as isize,
        O::FirewallSetDoListen | O::FirewallSetWaitForConnect => {
            let which = if op == O::FirewallSetDoListen {
                ee_won_net::fwhost::EE_WON_FWOP_DO_LISTEN
            } else {
                ee_won_net::fwhost::EE_WON_FWOP_WAIT_FOR_CONNECT
            };
            net::hostop_set(p, which, (b != 0) as i64, &[], std::ptr::null_mut());
            0
        }
        O::ServerClear => {
            net::context_clear(p);
            0
        }
        // `mHTTPSession`'s requests killed; the firewall test socket's `Listen(1000)`
        O::KillHttp => {
            net::http_session_kill_all(slot(logic, INIT_SESSION));
            0
        }
        O::FirewallListen => net::socket_listen(slot(logic, INIT_FIREWALL_SOCKET), 1000) as isize,
        O::ServerNotifyFailed => {
            net::context_notify_failed(p, b as *mut c_void);
            0
        }
        // `((UDPManagerRecvOp*)a)->GetMsg()`: its data (NULL for none), its length in `*(size_t*)b`
        O::RecvMsg => {
            let bytes = net::buffer_bytes(net::udp_recv_msg(a as *mut c_void));
            // SAFETY: the logic's length slot
            unsafe { *(b as *mut usize) = bytes.map_or(0, |v| v.len()) };
            bytes.map_or(0, |v| v.as_ptr() as isize)
        }
        // `mTracker.GetNumTrack()`, `mTracker.KillAll()`, a tracked ping op's game (NULL for another op)
        O::NumTracked => {
            let t = tracker(logic);
            // SAFETY: the logic's live tracker
            if t.is_null() {
                0
            } else {
                unsafe { ee_won_op_tracker_len(t) as i32 as isize }
            }
        }
        O::KillTracked => {
            let t = tracker(logic);
            if !t.is_null() {
                // SAFETY: as above
                unsafe { ee_won_op_tracker_kill_all(t) };
            }
            0
        }
        O::TrackedGame => {
            let t = tracker(logic);
            if t.is_null() {
                return Some(0);
            }
            // SAFETY: the logic's live tracker; the op it gives (or null) and its ping body (or null)
            unsafe {
                let o = ee_won_op_tracker_at(t, a as usize);
                let body = ee_won_net::udpops::ee_won_udp_body_of(o, ee_won_net::udpops::EE_WON_UDP_BODY_PING);
                crate::logics::ee_won_pingop_call(body.cast(), crate::logics::EeWonPingOpCall::Field, 5) as isize
            }
        }
        _ => return None,
    };
    Some(r)
}

/// DialogLogic's `RunOp` case, `logic->RunOp((AsyncOp*)a, new ShellCompletion(logic, DlgStatusOp), b)`, in the game
/// (`None`: the host's).
pub(crate) fn dlg_op(logic: *mut c_void, op: crate::dlglogic::EeWonDlgLogicOp, a: isize, b: isize) -> Option<isize> {
    if !is_made(logic) {
        return None;
    }
    match op {
        crate::dlglogic::EeWonDlgLogicOp::RunOp => {
            run_op(logic, a, Some((EeWonLogicShellDone::DlgStatusOp, 0)), false, b as u32);
            Some(0)
        }
        // the status op's: `ForceFinish(WS_Killed)`, `Release()`, `AddRef()`, `Kill(true)`, `GetStatus()`
        crate::dlglogic::EeWonDlgLogicOp::OpForceFinishKilled => {
            net::op_force_finish(a as *mut c_void, ee_won_net::status::WS_KILLED as i32);
            Some(0)
        }
        crate::dlglogic::EeWonDlgLogicOp::ReleaseOp => {
            net::ref_release(a as *mut c_void);
            Some(0)
        }
        crate::dlglogic::EeWonDlgLogicOp::AddRefOp => {
            net::ref_add(a as *mut c_void);
            Some(0)
        }
        crate::dlglogic::EeWonDlgLogicOp::OpKill => {
            net::op_kill(a as *mut c_void, true);
            Some(0)
        }
        crate::dlglogic::EeWonDlgLogicOp::OpGetStatus => Some(net::op_status(a as *mut c_void) as isize),
        _ => None,
    }
}

/// LanLogic's host cases of its network ops, in the game (`logic` the shell; `None`: the host's).
pub(crate) fn lobby_op(
    logic: *mut c_void,
    op: crate::lobbyhost::EeWonLobbyOp,
    a: *mut c_void,
    b: *mut c_void,
    c: isize,
) -> Option<isize> {
    use crate::lobbydlg::EeWonLobbyDlgCall as LD;
    use crate::lobbyhost::EeWonLobbyOp as L;
    if !is_made(logic) {
        return None;
    }
    match op {
        // the staging logic's create game dialog
        L::StCreateDialogResetAll => dlg_lcall(logic, STAGING_CREATE_GAME, LD::Reset, 1, 0).map(|_| 0),
        // `((AsyncOp*)a)->IsKilled()`
        L::OpIsKilled => Some(net::op_killed(a) as isize),
        // the staging logic's slots: its game, its own client and the join op (WONLobbyPrv.cpp's cases on mSlot
        // until R6 WON round 55)
        L::StGame => Some(slot(logic, STAGING_GAME) as isize),
        L::StMyClient => Some(slot(logic, STAGING_MY_CLIENT) as isize),
        L::StSetGame => {
            set_slot(logic, STAGING_GAME, a);
            Some(0)
        }
        L::StClearMyClient => {
            set_slot(logic, STAGING_MY_CLIENT, std::ptr::null_mut());
            Some(0)
        }
        // `mJoinOp = new AsyncOp` (the slot's reference; the maker's given back)
        L::StJoinOpNew => {
            let op = net::new_op();
            set_slot(logic, STAGING_JOIN_OP, op);
            net::ref_release(op);
            Some(0)
        }
        L::StJoinOpIs => Some(!slot(logic, STAGING_JOIN_OP).is_null() as isize),
        L::StJoinOpGet => Some(slot(logic, STAGING_JOIN_OP) as isize),
        L::StJoinOpFinishSuccess => {
            net::op_finish(slot(logic, STAGING_JOIN_OP), 0);
            Some(0)
        }
        L::StJoinOpKillNow => {
            net::op_kill(slot(logic, STAGING_JOIN_OP), true);
            Some(0)
        }
        L::StJoinOpClear => {
            set_slot(logic, STAGING_JOIN_OP, std::ptr::null_mut());
            Some(0)
        }
        // the LAN logic's timers' and sockets' completions (WONLobbyPrv.cpp's cases until R6 WON round 53)
        L::LanTimerSetCompletion => {
            let done =
                if c == 0 { EeWonLogicShellDone::LanNetworkTimer } else { EeWonLogicShellDone::LanDiscoveryTimer };
            net::op_set_completion(a, ee_won_logicshell_completion(logic, done));
            Some(0)
        }
        L::LanArmAcceptCompletion | L::LanArmRecvCompletion | L::LanArmDiscoveryCompletion => {
            let done = match op {
                L::LanArmAcceptCompletion => EeWonLogicShellDone::LanAccept,
                L::LanArmRecvCompletion => EeWonLogicShellDone::LanRecvMsg,
                _ => EeWonLogicShellDone::LanDiscoveryRecv,
            };
            net::queue_set_repeat_completion(a, ee_won_logicshell_completion(logic, done));
            Some(0)
        }
        L::LanArmCloseCompletion => {
            net::queue_set_close_completion(
                a,
                ee_won_logicshell_completion(logic, EeWonLogicShellDone::LanSocketClosed),
            );
            Some(0)
        }
        // `*(IPAddr*)a = ((RustServerOp*)b)->AddrOf(EE_WON_DNSTEST_ADDR)`
        L::DnsOpAddrAssign => {
            let v = net::hostop_addr(b, ee_won_net::dnstest::EE_WON_DNSTEST_ADDR);
            // SAFETY: the caller's live address
            unsafe { *(a as *mut ee_won_net::ipobj::EeWonIpAddr) = v };
            Some(0)
        }
        // `l->RunTrackedOp(RustServerOpPtr(NewPeerAuthServer((AuthContext*)b, (LobbyLanSocket*)a)).get(), new
        // ShellCompletion(l, LanPeerAuthDone), 30000)` (the temporary pointer's reference held over the run)
        L::LanRunPeerAuth => {
            let o = net::new_peer_auth_server(b, a);
            net::ref_add(o);
            run_op(logic, o as isize, Some((EeWonLogicShellDone::LanPeerAuthDone, 0)), true, 30000);
            net::ref_release(o);
            Some(0)
        }
        _ => None,
    }
}

/// Frees the kind's Rust object (the shell's destructor).
///
/// # Safety
/// Frees a logic shell's Rust object (`rust` returned by the shell's maker for `kind`).
pub(crate) fn ee_won_logicshell_free(kind: EeWonLogicShellKind, rust: *mut c_void) {
    match kind {
        EeWonLogicShellKind::Account | EeWonLogicShellKind::Init | EeWonLogicShellKind::Ping => {}
        EeWonLogicShellKind::Dialog => ee_won_dlglogic_free(rust as *mut EeWonDlgLogic),
        EeWonLogicShellKind::Routing => {}
        EeWonLogicShellKind::Staging => ee_won_staging_free(rust as *mut EeWonStaging),
        EeWonLogicShellKind::Lan => {}
    }
}

#[cfg(test)]
#[path = "logicshell_tests.rs"]
mod tests;
