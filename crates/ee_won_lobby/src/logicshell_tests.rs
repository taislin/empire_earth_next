//! The shell's routes against the six classes' methods as they were (WONLobbyAccountLogic.h, WONLobbyDialogLogic.h,
//! WONLobbyRoutingLogic.h, WONLobbyStaging.h, WONLobbyLan.h and their units at 71c097464). The C++ golden is
//! won_shell36_test (the classes as they were, their calls logged).

use super::*;
use EeWonLogicShellDone as D;
use EeWonLogicShellKind as K;
use EeWonLogicShellV as V;

const KINDS: [K; 6] = [K::Account, K::Dialog, K::Init, K::Routing, K::Staging, K::Lan];
const VIRTUALS: [V; 17] = [
    V::KillHook,
    V::InitComponent,
    V::Reset,
    V::HostGame,
    V::JoinGame,
    V::GetMyClient,
    V::SendToCaptain,
    V::BroadcastToGame,
    V::SendToClient,
    V::AdvertiseGame,
    V::RemoveGameAdvertisement,
    V::KickClient,
    V::SetGameInProgress,
    V::LeaveGame,
    V::Suspend,
    V::Resume,
    V::Logout,
];
const DONES: [D; 19] = [
    D::InitDns,
    D::InitDocument,
    D::InitPromotionImage,
    D::InitDirectory,
    D::InitVersion,
    D::InitAccept,
    D::InitFirewall,
    D::RouteUserStatus,
    D::RouteGroups,
    D::RouteClosed,
    D::RouteNotify,
    D::LanSocketClosed,
    D::LanNetworkTimer,
    D::LanRecvMsg,
    D::LanDiscoveryTimer,
    D::LanDiscoveryRecv,
    D::LanAccept,
    D::LanPeerAuthDone,
    D::DlgStatusOp,
];

fn r(kind: K, v: V) -> Route {
    route(kind, v, 11, 22, 33, 44)
}

#[test]
fn the_account_and_init_logics_virtuals() {
    for v in VIRTUALS {
        assert_eq!(r(K::Account, v), Route::Answer(0));
        let init = if v == V::KillHook { Route::Logic(Lc::InitKillHook, 0, 0) } else { Route::Answer(0) };
        assert_eq!(r(K::Init, v), init);
    }
}

#[test]
fn the_dialog_logics_virtuals() {
    assert_eq!(r(K::Dialog, V::KillHook), Route::Dlg(Dc::KillHook, 0));
    assert_eq!(r(K::Dialog, V::InitComponent), Route::Dlg(Dc::Init, 11));
    assert_eq!(r(K::Dialog, V::Reset), Route::Dlg(Dc::Reset, 0));
    for v in &VIRTUALS[3..] {
        assert_eq!(r(K::Dialog, *v), Route::Answer(0), "{v:?}");
    }
}

#[test]
fn the_routing_logics_virtuals() {
    let want = [
        (V::KillHook, Route::Answer(0)),
        (V::InitComponent, Route::Answer(0)),
        (V::Reset, Route::Routing(Rc::Reset, 0, 0)),
        (V::HostGame, Route::Routing(Rc::HostGame, 11, 0)),
        (V::JoinGame, Route::Routing(Rc::JoinGame, 11, 0)),
        (V::GetMyClient, Route::Routing(Rc::MyClient, 0, 0)),
        (V::SendToCaptain, Route::Routing(Rc::SendToCaptain, 11, 0)),
        (V::BroadcastToGame, Route::Routing(Rc::BroadcastToGame, 11, 0)),
        // SendToClient(client, data): the shell's message arguments are the buffer, then the client
        (V::SendToClient, Route::Routing(Rc::SendToClient, 22, 11)),
        (V::AdvertiseGame, Route::Routing(Rc::Advertise, 11, 0)),
        (V::RemoveGameAdvertisement, Route::Routing(Rc::RemoveAdvertisement, 0, 0)),
        (V::KickClient, Route::Routing(Rc::KickClient, 11, 22)),
        (V::SetGameInProgress, Route::Routing(Rc::SetGameInProgress, 11, 0)),
        (V::LeaveGame, Route::Routing(Rc::LeaveGame, 0, 0)),
        (V::Suspend, Route::Routing(Rc::Suspend, 0, 0)),
        (V::Resume, Route::Routing(Rc::Resume, 0, 0)),
        (V::Logout, Route::Routing(Rc::Logout, 0, 0)),
    ];
    assert_eq!(want.len(), VIRTUALS.len());
    for (v, w) in want {
        assert_eq!(r(K::Routing, v), w, "{v:?}");
    }
}

#[test]
fn the_staging_logics_virtuals() {
    for v in VIRTUALS {
        assert_eq!(r(K::Staging, v), Route::Answer(0), "{v:?}");
    }
}

#[test]
fn the_lan_logics_virtuals() {
    let want = [
        (V::KillHook, Route::Answer(0)),
        (V::InitComponent, Route::Answer(0)),
        (V::Reset, Route::Answer(0)),
        (V::HostGame, Route::Lan(Nc::HostGame, 11, 0, 0, 0)),
        (V::JoinGame, Route::Lan(Nc::JoinGame, 11, 0, 0, 0)),
        (V::GetMyClient, Route::Lan(Nc::MyClient, 0, 0, 0, 0)),
        // CallMessage: the buffer, the client (none), the bytes and their length
        (V::SendToCaptain, Route::Lan(Nc::SendToCaptain, 11, 0, 33, 44)),
        (V::BroadcastToGame, Route::Lan(Nc::BroadcastToGame, 11, 0, 33, 44)),
        (V::SendToClient, Route::Lan(Nc::SendToClient, 11, 22, 33, 44)),
        (V::AdvertiseGame, Route::Lan(Nc::AdvertiseGame, 11, 0, 0, 0)),
        (V::RemoveGameAdvertisement, Route::Lan(Nc::RemoveGameAdvertisement, 11, 0, 0, 0)),
        // KickClient(client, ban): Call(KickClient, NULL, client)
        (V::KickClient, Route::Lan(Nc::KickClient, 0, 11, 0, 0)),
        (V::SetGameInProgress, Route::Answer(0)),
        (V::LeaveGame, Route::Lan(Nc::LeaveGame, 0, 0, 0, 0)),
        (V::Suspend, Route::Answer(0)),
        // Resume: the C++ runs LobbyLeaveGame(0)
        (V::Resume, Route::Answer(1)),
        (V::Logout, Route::Lan(Nc::Logout, 0, 0, 0, 0)),
    ];
    assert_eq!(want.len(), VIRTUALS.len());
    for (v, w) in want {
        assert_eq!(r(K::Lan, v), w, "{v:?}");
    }
}

#[test]
fn only_lan_resume_asks_for_the_leave() {
    for kind in KINDS {
        for v in VIRTUALS {
            let asks = r(kind, v) == Route::Answer(1);
            assert_eq!(asks, kind == K::Lan && v == V::Resume, "{kind:?} {v:?}");
        }
    }
}

#[test]
fn the_completions() {
    let want = [
        (K::Init, D::InitDns, Route::Logic(Lc::InitDns, 9, 0), true),
        (K::Init, D::InitDocument, Route::Logic(Lc::InitDocument, 9, 0), true),
        (K::Init, D::InitPromotionImage, Route::Logic(Lc::InitPromotionImage, 9, 0), true),
        (K::Init, D::InitDirectory, Route::Logic(Lc::InitDirectory, 9, 0), true),
        (K::Init, D::InitVersion, Route::Logic(Lc::InitVersion, 9, 0), true),
        (K::Init, D::InitAccept, Route::Logic(Lc::InitAccept, 9, 0), true),
        (K::Init, D::InitFirewall, Route::Logic(Lc::InitFirewall, 9, 0), true),
        (K::Routing, D::RouteUserStatus, Route::Routing(Rc::UserStatusDone, 9, 0), true),
        (K::Routing, D::RouteGroups, Route::Routing(Rc::GroupsDone, 9, 0), true),
        (K::Routing, D::RouteClosed, Route::Routing(Rc::ConnectionClosed, 9, 0), true),
        // RoutingOpCompletion: its code, then the op; no test of the logic or the tracker
        (K::Routing, D::RouteNotify, Route::Routing(Rc::Notify, 5, 9), false),
        (K::Lan, D::LanSocketClosed, Route::Lan(Nc::SocketClosed, 9, 0, 0, 0), true),
        (K::Lan, D::LanNetworkTimer, Route::Lan(Nc::NetworkTimer, 9, 0, 0, 0), true),
        (K::Lan, D::LanRecvMsg, Route::Lan(Nc::RecvMsg, 9, 0, 0, 0), true),
        (K::Lan, D::LanDiscoveryTimer, Route::Lan(Nc::DiscoveryTimer, 9, 0, 0, 0), true),
        (K::Lan, D::LanDiscoveryRecv, Route::Lan(Nc::DiscoveryRecv, 9, 0, 0, 0), true),
        (K::Lan, D::LanAccept, Route::Lan(Nc::Accept, 9, 0, 0, 0), true),
        (K::Lan, D::LanPeerAuthDone, Route::Lan(Nc::PeerAuthDone, 9, 0, 0, 0), true),
        (K::Dialog, D::DlgStatusOp, Route::Dlg(Dc::StatusOpComplete, 9), true),
    ];
    assert_eq!(want.len(), DONES.len());
    for (kind, done, route, checked) in want {
        assert_eq!(done_route(kind, done, 5, 9), Some((route, checked)), "{done:?}");
        // a completion of another kind's logic is no call
        for other in KINDS {
            if other != kind {
                assert_eq!(done_route(other, done, 5, 9), None, "{other:?} {done:?}");
            }
        }
    }
}

#[test]
fn routing_and_lan_init_do_not_need_dialogs_or_a_window() {
    for kind in [K::Routing, K::Lan] {
        assert_eq!(route(kind, V::InitComponent, 0, 0, 0, 0), Route::Answer(0));
    }
}

extern "C" fn untrack_never(_logic: *mut c_void, _op: *mut c_void) -> bool {
    panic!("a completion of another kind tests nothing");
}

#[test]
fn a_completion_of_another_kind_does_nothing() {
    // SAFETY: no object is entered: the completion is not the kind's
    unsafe {
        ee_won_logicshell_done(
            K::Staging,
            None,
            D::InitDns,
            0,
            std::ptr::null_mut(),
            false,
            true,
            untrack_never,
            std::ptr::null_mut(),
        )
    };
}

#[test]
fn the_routes_as_numbers() {
    assert_eq!(route(K::Lan, V::SendToClient, 1, 2, 3, 4), Route::Lan(Nc::SendToClient, 1, 2, 3, 4));
    assert_eq!(route(K::Lan, V::Resume, 1, 2, 3, 4), Route::Answer(1));
    assert_eq!(done_route(K::Routing, D::RouteNotify, 21, 7), Some((Route::Routing(Rc::Notify, 21, 7), false)));
    assert_eq!(done_route(K::Account, D::RouteNotify, 21, 7), None);
}
