//! The logics' host cases whose statements are Rust (R6 WONLobby round 29): an op StagingLogic's and LanLogic's
//! Rust objects send to the C++ host (LobbyLogicHost.cpp, LanLogicHost.cpp) that was a run of C++ statements with
//! decisions between them is answered here in the game; each C++ statement is a one-statement case of the host, or
//! an op netops.rs answers over the network objects' Rust (`OpStatusOf`, `SocketListen`, the new socket ops).
//! Reached from lobbyhost.rs's `Host::op` in the game, after netops; the drivers' scripted hosts never reach it, so
//! the logics' goldens see the ops as before. won_lobbyops_test runs the deleted cases (as they were) against these
//! over one stand-in world.

use crate::lobbyhost::EeWonLobbyOp as Op;
use crate::resource::EeWonLobbyRes as Res;
use ee_won_net::ipobj::EeWonIpAddr;
use ee_won_net::rc::WonObj;
use std::ffi::c_void;
use std::ptr::null_mut;

/// The calls out: the op through the same dispatch the moved op came by.
pub(crate) type Out<'a> = &'a dyn Fn(Op, *mut c_void, *mut c_void, isize, isize) -> isize;

const WS_SUCCESS: isize = 0;
/// A read past its buffer's end (the host's `EeWonLobbyResult::Threw`).
const THREW: isize = crate::lobbyhost::EeWonLobbyResult::Threw as isize;

/// A box's or status wait's two resource rows as the host's `c` (`MessageBoxRows`, `RunOpWithStatusRows`).
fn rows(title: Res, details: Res) -> isize {
    title as isize | (details as isize) << 16
}

fn p(v: isize) -> *mut c_void {
    v as *mut c_void
}

/// `RunOpWithStatusRows` without its nested loop: the AsyncOp `wait_op` run behind the status dialog with the
/// resource strings `title` and `details`, `then` run once the dialog has ended (at once without a lobby: the
/// operation not run).
pub(crate) fn begin_with_status_rows(wait_op: WonObj, title: Res, details: Res, then: Box<dyn FnOnce() + Send>) {
    let shown = crate::lanview::push_dialog_rows(
        crate::lanview::LobbyDialogKind::StatusWait { cancelable: true },
        title as usize,
        details as usize,
    );
    let then: Box<dyn FnOnce() + Send> = Box::new(move || {
        drop(shown);
        then();
    });
    let Some(d) = crate::lobbyprv::dialog_logic() else { return then() };
    let (t, s) = (crate::resource::string_slot(title as usize), crate::resource::string_slot(details as usize));
    d.begin_op_with_status(wait_op, t, s, 1, 0, then);
}

/// A message box (`MessageBox`'s, `MessageBoxRows`') with the resource rows `rows` without the nested loop: `then`
/// runs once it has ended.
pub(crate) fn begin_message_box(rows: isize, then: Box<dyn FnOnce() + Send>) {
    let (title_row, details_row) = (rows & 0xffff, (rows >> 16) & 0xffff);
    let shown = crate::lanview::push_dialog_rows(
        crate::lanview::LobbyDialogKind::MessageBox,
        title_row as usize,
        details_row as usize,
    );
    crate::lobbyprv::begin_error(
        title_row,
        details_row,
        Box::new(move || {
            drop(shown);
            then();
        }),
    );
}

/// `StJoinOpRun` without its nested loop: the join op run behind the status dialog; once it has ended the op
/// cleared and `then` run.
pub(crate) fn begin_st_join_op_run(h: crate::lobbyhost::Host, then: impl FnOnce() + Send + 'static) {
    let join_op = WonObj::from_addr(h.op(Op::StJoinOpGet, null_mut(), null_mut(), 0, 0) as usize);
    begin_with_status_rows(
        join_op,
        Res::GameStagingLogic_GettingGameInfoTitle_String,
        Res::GameStagingLogic_GettingGameInfoDetails_String,
        Box::new(move || {
            h.op(Op::StJoinOpClear, null_mut(), null_mut(), 0, 0);
            then();
        }),
    );
}

/// The `YesNo` op's question (the resource rows `rows`) without the nested loop: `then` gets its result once it
/// has ended.
pub(crate) fn begin_yes_no(rows: isize, then: ee_won_gui::wmobj::DialogEnd) {
    let (title_row, details_row) = (rows & 0xffff, (rows >> 16) & 0xffff);
    let shown = crate::lanview::push_dialog_rows(
        crate::lanview::LobbyDialogKind::YesNo,
        title_row as usize,
        details_row as usize,
    );
    crate::lobbyprv::begin_ok_cancel(
        title_row,
        details_row,
        false,
        Box::new(move |result| {
            drop(shown);
            then(result);
        }),
    );
}

/// A message box of the resource rows `title` and `details` (logicshell's `MessageBoxRes`), shown, not waited for.
pub(crate) fn begin_message_box_res(title: usize, details: usize) {
    begin_message_box((title | details << 16) as isize, Box::new(|| {}));
}

/// `LanConnectTo` without its nested loop: a PeerAuthOp (`peer`) or ConnectOp to the game on the socket `server`
/// run behind the status dialog; `then` gets whether it succeeded once the dialog has ended.
pub(crate) fn begin_lan_connect(
    h: crate::lobbyhost::Host,
    game: isize,
    server: isize,
    peer: bool,
    then: impl FnOnce(bool) + Send + 'static,
) {
    let connect = WonObj::from_addr(if peer {
        let auth = h.op(Op::AuthGet, null_mut(), null_mut(), 0, 0);
        h.op(Op::LanNewPeerAuthConnect, p(game), p(server), auth, 0)
    } else {
        h.op(Op::LanNewConnect, p(game), p(server), 0, 0)
    } as usize);
    begin_with_status_rows(
        connect,
        Res::LANLogic_ConnectToGameTitle_String,
        Res::LANLogic_ConnectToGameDetails_String,
        Box::new(move || {
            let ok = h.op(Op::OpStatusOf, connect.ptr(), null_mut(), 0, 0) == WS_SUCCESS;
            h.op(Op::RefRelease, connect.ptr(), null_mut(), 0, 0);
            then(ok);
        }),
    );
}

/// `LanRecvReply` without its nested loop: a RecvMsgOp on the socket `server` run behind the status dialog; `then`
/// gets -1 (failed), 0 (no message) or 1 and the message's bytes once the dialog has ended.
pub(crate) fn begin_lan_recv_reply(
    h: crate::lobbyhost::Host,
    server: isize,
    then: impl FnOnce(isize, Vec<u8>) + Send + 'static,
) {
    let reply = WonObj::from_addr(h.op(Op::LanNewRecvMsg, p(server), null_mut(), 0, 0) as usize);
    begin_with_status_rows(
        reply,
        Res::LANLogic_RegisterTitle_String,
        Res::LANLogic_RegisterDetails_String,
        Box::new(move || {
            let mut bytes: Vec<u8> = Vec::new();
            let result = if h.op(Op::OpStatusOf, reply.ptr(), null_mut(), 0, 0) != WS_SUCCESS {
                -1
            } else {
                let sink = std::ptr::from_mut(&mut bytes).cast();
                (h.op(Op::LanRecvMsgTake, reply.ptr(), sink, 0, 0) != 0) as isize
            };
            h.op(Op::RefRelease, reply.ptr(), null_mut(), 0, 0);
            then(result, bytes);
        }),
    );
}

/// [`lobby_op`] in the game only: while the network core is bound (as netops.rs's answers; the model-mode tests
/// and the drivers' scripted hosts never bind it).
pub(crate) fn game_lobby_op(op: Op, a: *mut c_void, b: *mut c_void, c: isize, d: isize, out: Out) -> Option<isize> {
    if !ee_won_net::cppnet::bound() {
        return None;
    }
    use crate::dlglogic::EeWonDlgLogicCall as DC;
    use crate::lobbyconf::{num_of, EeWonLobbyConfNum as N};
    use crate::lobbyprv::{dlg_call, logic_call, run_with_status, staging_call, Logic as L};
    use crate::logics::EeWonLogicCall as LC;
    use crate::netdisp::EeWonNetDispCall as NC;
    use crate::resource::string_slot;
    use crate::stagingobj::EeWonStagingCall as SC;
    if let Some(r) = crate::modelobj::game_lobby_op(op, a as isize, b as isize, c) {
        return Some(r);
    }
    match op {
        Op::LobbyConfigGet => return Some(crate::lobbyconf::ee_won_lobbyconf_current() as isize),
        Op::FirewallTestDone => return Some(crate::lobbyprv::firewall_flag(false)),
        Op::BehindFirewall => return Some(crate::lobbyprv::firewall_flag(true)),
        Op::DoCDKeyCheck => return Some(crate::lobbyconf::current().is_some_and(|c| c.cd_key_check) as isize),
        // `GetMyLobbyGame()` (the staging logic's slot)
        Op::LanMyGame => return crate::lobbyprv::my_game(),
        // `LobbyGetChatCommandParser()`
        Op::ChatParser => return crate::lobbyprv::chat_parser(),
        // the network entry points (LobbyStagingSupport.cpp's Lobby* forwards, R6 WON lobby and network round 41)
        Op::NetHostGame => return crate::netdisp::game_call(NC::HostGame, a as isize, 0).map(|r| (r != 0) as isize),
        // 0, 1, or 2: pending (the staging logic is told the end: `EeWonStaging::net_join_finished`)
        Op::NetJoinGame => return crate::netdisp::game_call(NC::JoinGame, a as isize, 0),
        Op::NetAdvertiseGame => return crate::netdisp::game_call(NC::AdvertiseGame, 0, 0).map(|_| 0),
        Op::NetLogout => return crate::netdisp::game_call(NC::Logout, 0, 0).map(|_| 0),
        Op::NetLeaveGame => return crate::netdisp::game_call(NC::LeaveGame, a as isize, 0).map(|_| 0),
        Op::NetRemoveGameAdvertisement => {
            return crate::netdisp::game_call(NC::RemoveGameAdvertisement, a as isize, 0).map(|_| 0)
        }
        Op::NetKickClient => {
            return crate::netdisp::game_call(NC::KickClient, b as isize, (c != 0) as isize).map(|_| 0)
        }
        Op::NetSetGameInProgress => {
            return crate::netdisp::game_call(NC::SetGameInProgress, (c != 0) as isize, 0).map(|_| 0)
        }
        // the lobby's dialog, ping and init logics (LobbyServiceSupport.cpp's forwards until R6 WON lobby and network
        // round 41): a box's or status wait's texts are resource rows (MessageBox's and YesNo's a text code)
        // a box is shown, not waited for (P3-6 step 2): what follows it goes on while it is up
        Op::MessageBox | Op::MessageBoxRows => {
            let rows = if op == Op::MessageBoxRows { c } else { crate::lobbyhost::lobby_text(c) };
            begin_message_box(rows, Box::new(|| {}));
            return Some(0);
        }
        Op::YesNo => {
            let rows = crate::lobbyhost::lobby_text(c);
            let (title, details) =
                (string_slot((rows & 0xffff) as usize), string_slot(((rows >> 16) & 0xffff) as usize));
            let _dialog = crate::lanview::push_dialog_rows(
                crate::lanview::LobbyDialogKind::YesNo,
                (rows & 0xffff) as usize,
                ((rows >> 16) & 0xffff) as usize,
            );
            return dlg_call(DC::ShowOkCancel, title, details, 1).map(|r| r as i32 as isize);
        }
        Op::RunOpWithStatusMode => {
            let (title_row, details_row) = (c & 0xffff, (c >> 16) & 0xffff);
            let _dialog = crate::lanview::push_dialog_rows(
                crate::lanview::LobbyDialogKind::StatusWait { cancelable: true },
                title_row as usize,
                details_row as usize,
            );
            return run_with_status(a as isize, title_row, details_row, d, 500);
        }
        Op::RunOpWithStatusRows => {
            let (title_row, details_row) = (c & 0xffff, (c >> 16) & 0xffff);
            let _dialog = crate::lanview::push_dialog_rows(
                crate::lanview::LobbyDialogKind::StatusWait { cancelable: true },
                title_row as usize,
                details_row as usize,
            );
            return run_with_status(a as isize, title_row, details_row, 1, 0);
        }
        Op::KillPings => return logic_call(L::Ping, LC::PingKill, 0, 0, 0).map(|_| 0),
        // `LobbyPingGame(g, false)`, `LobbyPingGame(g, true)`, `LobbyQueryGameDetails(g)`: PingGame(g, details, force)
        Op::LanPingGame => return logic_call(L::Ping, LC::PingGame, a as isize, 0, 0).map(|_| 0),
        Op::LanPingGameNotify => return logic_call(L::Ping, LC::PingGame, a as isize, 0, 1).map(|_| 0),
        Op::QueryGameDetails => return logic_call(L::Ping, LC::PingGame, a as isize, 1, 1).map(|_| 0),
        Op::KillFirewallTest => return logic_call(L::Init, LC::InitKillFirewall, 0, 0, 0).map(|_| 0),
        // the staging logic's: a client's leave, a kick from our game, the connection lost
        Op::ClientLeftGame => return staging_call(SC::HandleClientLeft, 0, a as isize, 0).map(|_| 0),
        Op::KickClientFromLobby => return staging_call(SC::KickClient, 0, a as isize, 0).map(|_| 0),
        Op::LanGameDisconnected => return staging_call(SC::HandleDisconnect, 0, 0, 1).map(|_| 0),
        // the game's summary appended to the sink `b`, made by the game's model host (LanLogicHost.cpp's
        // GameWriteSummary and WbufSink until R6 WON lobby and network round 42)
        Op::LanSummaryTake => {
            if let Some(bytes) = crate::modelbuf::summary_bytes(a) {
                // SAFETY: the logic's sink, live over the call
                unsafe { crate::lobbyhost::ee_won_lobby_sink(b, bytes.as_ptr(), bytes.len()) };
                return Some(0);
            }
        }
        Op::ConfigAllowJoinWithoutPing => return Some(num_of(a as isize, N::AllowJoinGameWithoutPing)),
        // the certificate made current by the staging logic before the host or join (`begin_refresh_certificate`):
        // only checked here, never waited for
        Op::LanRefreshCertificate => return Some(certificate_current(out)),
        Op::ConfigLobbyPortTest => {
            return Some(num_of(a as isize, N::LobbyPort) + crate::lobbyconf::test_port_offset() as isize)
        }
        _ => {}
    }
    lobby_op(op, a, b, c, d, out)
}

/// The op answered here (`None`: the host's).
pub(crate) fn lobby_op(op: Op, a: *mut c_void, b: *mut c_void, c: isize, d: isize, out: Out) -> Option<isize> {
    let on = |op: Op, x: *mut c_void| out(op, x, null_mut(), 0, 0);
    let r = match op {
        // ---- the cases composed over one-statement cases (R6 WON round 32)
        Op::LanNewClient => {
            let client = on(Op::LanClientAlloc, null_mut());
            out(Op::LanClientSetName, p(client), null_mut(), c, d);
            client
        }
        Op::LanNewTimer => {
            let timer = on(Op::LanTimerAlloc, null_mut());
            out(Op::LanTimerSetCompletion, p(timer), null_mut(), c, 0);
            timer
        }
        Op::GameNewCopy => {
            let game = on(Op::GameCreateHeld, a);
            out(Op::GameCopyFrom, p(game), a, 0, 0);
            game
        }
        // ---- StagingLogic's (LobbyLogicHost.cpp)
        Op::StJoinOpFinish => {
            if on(Op::StJoinOpIs, null_mut()) != 0 {
                on(Op::StJoinOpFinishSuccess, null_mut());
            }
            0
        }
        Op::StJoinOpRun => {
            let r = rows(
                Res::GameStagingLogic_GettingGameInfoTitle_String,
                Res::GameStagingLogic_GettingGameInfoDetails_String,
            );
            out(Op::RunOpWithStatusRows, p(on(Op::StJoinOpGet, null_mut())), null_mut(), r, 0);
            on(Op::StJoinOpClear, null_mut());
            0
        }
        Op::StJoinOpKill => {
            if on(Op::StJoinOpIs, null_mut()) != 0 {
                on(Op::StJoinOpKillNow, null_mut());
                on(Op::StJoinOpClear, null_mut());
            }
            0
        }
        Op::StLogoutTail => {
            on(Op::StCreateDialogResetAll, null_mut());
            on(Op::NetLogout, null_mut());
            out(Op::KillPings, null_mut(), null_mut(), 0, 0);
            on(Op::ShowLoginScreen, null_mut());
            on(Op::SaveGlobalPrefs, null_mut());
            on(Op::SaveUserPrefs, null_mut());
            on(Op::LogonSoundStop, null_mut());
            0
        }
        Op::GameLeaveNet => {
            on(Op::GameClearPlayers, a);
            on(Op::StClearMyClient, null_mut());
            on(Op::GamePreNetLeave, a);
            on(Op::NetLeaveGame, a);
            on(Op::GamePostNetLeave, a);
            0
        }
        Op::GameSetInProgressNet => {
            out(Op::GameSetInProgress, a, null_mut(), (c != 0) as isize, 0);
            out(Op::NetSetGameInProgress, null_mut(), null_mut(), (c != 0) as isize, 0);
            on(Op::NetAdvertiseGame, null_mut());
            0
        }
        Op::GamePingAndNotify => {
            on(Op::LanPingGameNotify, a);
            out(Op::LanGameChanged, a, null_mut(), 2, 0);
            0
        }
        Op::GameShowDetails => {
            on(Op::QueryGameDetails, a);
            out(Op::GameSetShowDetails, a, null_mut(), 1, 0);
            out(Op::LanGameChanged, a, null_mut(), 2, 0);
            0
        }
        Op::GameHideDetails => {
            out(Op::GameSetShowDetails, a, null_mut(), 0, 0);
            out(Op::LanGameChanged, a, null_mut(), 2, 0);
            0
        }
        Op::AllowJoinWithoutPing => {
            let config = on(Op::LobbyConfigGet, null_mut());
            if config == 0 {
                -1
            } else {
                on(Op::ConfigAllowJoinWithoutPing, p(config))
            }
        }
        // ---- LanLogic's (LanLogicHost.cpp)
        Op::LanAuthAutoRefreshOff => {
            let auth = on(Op::AuthGet, null_mut());
            if auth != 0 {
                out(Op::AuthSetAutoRefresh, p(auth), null_mut(), 0, 0);
            }
            0
        }
        Op::LanWhisperReceived => {
            if on(Op::ChatSoundEffects, null_mut()) != 0 {
                on(Op::PlayWhisperSound, null_mut());
            }
            let parser = on(Op::ChatParser, null_mut());
            if parser != 0 {
                out(Op::ParserSetInputName, p(parser), a, 0, 0);
            }
            0
        }
        Op::LanSetBroadcastPort => {
            out(Op::LanSetBroadcastPortTo, null_mut(), null_mut(), c as i32 as isize, 0);
            out(Op::BroadcastLobbyEvent, null_mut(), null_mut(), 0x186d2, 0);
            0
        }
        // a fresh login certificate (anonymous) unless the current one is valid; false on a bad CD key or failure
        Op::LanRefreshCertificate => {
            let auth = p(on(Op::AuthGet, null_mut()));
            if auth.is_null() {
                return Some(0);
            }
            if on(Op::CdKeyValid, null_mut()) == 0 {
                let r = rows(Res::AccountLogic_InvalidCDKeyTitle_String, Res::AccountLogic_InvalidCDKeyDetails_String);
                out(Op::MessageBoxRows, null_mut(), null_mut(), r, 0);
                return Some(0);
            }
            if out(Op::AuthIsExpired, auth, null_mut(), 120, 0) == 0 {
                out(Op::AuthSetAutoRefresh, auth, null_mut(), 1, 0);
                return Some(1);
            }
            on(Op::AuthClearUserName, auth);
            on(Op::AuthClearPassword, auth);
            let cert = p(on(Op::GetCertNew, auth));
            let r = rows(Res::LobbyContainer_LoginTitle_String, Res::LobbyContainer_LoginDetails_String);
            out(Op::RunOpWithStatusRows, cert, null_mut(), r, 0);
            // (the op's reference is given back at the end, as the original's SmartPtr's)
            if on(Op::OpStatusOf, cert) != WS_SUCCESS {
                on(Op::RefRelease, cert);
                return Some(0);
            }
            out(Op::AuthSetAutoRefresh, auth, null_mut(), 1, 0);
            on(Op::RefRelease, cert);
            1
        }
        Op::LanStartPeerAuth => {
            let auth = on(Op::AuthGet, null_mut());
            if auth != 0 {
                out(Op::LanRunPeerAuth, a, p(auth), 0, 0);
            }
            0
        }
        // LanLogic::HandlePeerAuthDone (the host): a peer-authenticated socket whose certificate has the lobby's
        // community is accepted, another closed
        Op::LanPeerAuthDone => {
            let socket = on(Op::PeerAuthSocket, a);
            if on(Op::OpSucceededOf, a) == 0 {
                out(Op::LanSocketClose, p(socket), null_mut(), 1000, 0);
                return Some(0);
            }
            let auth = on(Op::AuthGet, null_mut());
            if auth == 0 {
                return Some(0);
            }
            let community = on(Op::AuthCommunity, p(auth));
            if out(Op::PeerAuthPermits, a, null_mut(), community as u32 as isize, 0) == 0 {
                out(Op::LanSocketClose, p(socket), null_mut(), 1000, 0);
                return Some(0);
            }
            socket
        }
        Op::LanListen => {
            let status = on(Op::LanBindLobbyPort, a);
            if status != 0 {
                out(Op::ErrorDialogRow, null_mut(), null_mut(), Res::LANLogic_SocketBindError_String as isize, status);
                return Some(0);
            }
            let status = out(Op::SocketListen, a, null_mut(), 1000, 0);
            if status != 0 {
                out(
                    Op::ErrorDialogRow,
                    null_mut(),
                    null_mut(),
                    Res::LANLogic_SocketListenError_String as isize,
                    status,
                );
                return Some(0);
            }
            on(Op::LanArmAcceptCompletion, a);
            on(Op::LanArmAcceptOp, a);
            1
        }
        // port: the discovery port is bound with address reuse (the original bound it exclusively), so that two
        // lobbies on one machine both receive the broadcasts
        Op::LanNewDiscovery => {
            on(Op::LanBroadcastAddrAssign, a);
            let socket = on(Op::LanNewQueueSocket, null_mut());
            let status = on(Op::LanBindBroadcast, p(socket));
            // SAFETY: the caller's status slot (lobbyhost.rs documents `b`)
            unsafe { *(b as *mut isize) = status };
            socket
        }
        Op::LanArmDiscovery => {
            on(Op::LanArmDiscoveryCompletion, a);
            on(Op::LanArmDiscoveryOp, a);
            0
        }
        Op::LanConnectTo => {
            let connect = if c != 0 {
                let auth = on(Op::AuthGet, null_mut());
                out(Op::LanNewPeerAuthConnect, a, b, auth, 0)
            } else {
                out(Op::LanNewConnect, a, b, 0, 0)
            };
            let r = rows(Res::LANLogic_ConnectToGameTitle_String, Res::LANLogic_ConnectToGameDetails_String);
            out(Op::RunOpWithStatusRows, p(connect), null_mut(), r, 0);
            let ok = on(Op::OpStatusOf, p(connect)) == WS_SUCCESS;
            on(Op::RefRelease, p(connect));
            ok as isize
        }
        Op::LanRecvReply => {
            let reply = p(on(Op::LanNewRecvMsg, a));
            let r = rows(Res::LANLogic_RegisterTitle_String, Res::LANLogic_RegisterDetails_String);
            out(Op::RunOpWithStatusRows, reply, null_mut(), r, 0);
            let result = if on(Op::OpStatusOf, reply) != WS_SUCCESS {
                -1
            } else {
                (out(Op::LanRecvMsgTake, reply, b, 0, 0) != 0) as isize
            };
            on(Op::RefRelease, reply);
            result
        }
        Op::LanArmSocket => {
            on(Op::LanArmCloseCompletion, a);
            on(Op::LanArmRecvCompletion, a);
            on(Op::LanArmRecvOp, a);
            0
        }
        // ---- R6 WON lobby and network round 36: the hosts' last compound cases
        // LobbyLogicHost.cpp's: every client's player made not ready, each change broadcast
        Op::GameResetReadyFlags => {
            let iter = on(Op::GameClientsIterNew, a);
            while on(Op::ClientsIterHasMore, p(iter)) != 0 {
                let mut client: *mut c_void = null_mut();
                let player = out(Op::ClientsIterNext, p(iter), &mut client as *mut *mut c_void as *mut c_void, 0, 0);
                if player != 0 && !client.is_null() {
                    out(Op::PlayerSetReady, p(player), null_mut(), 0, 0);
                    out(Op::ClientChanged, client, null_mut(), 2, 0);
                }
            }
            on(Op::ClientsIterFree, p(iter));
            0
        }
        // the game's join reply for the client `d` (read from `b`), sent to it: 1 sent, 0 none, Threw
        Op::GameJoinReplySend => {
            let reply = out(Op::GameJoinReplyHeld, a, b, 0, d);
            if reply == THREW || reply == 0 {
                return Some(reply);
            }
            out(Op::StSendToClientBuf, p(reply), p(d), 0, 0);
            on(Op::RefRelease, p(reply));
            1
        }
        // a new player read from `b` and set on the client `a`: 1, 0 when the read failed, Threw
        Op::ClientReadPlayer => {
            let player = on(Op::PlayerCreateHeld, null_mut());
            let read = out(Op::PlayerReadFrom, p(player), b, 0, 0);
            if read != THREW && read != 0 {
                out(Op::ClientSetPlayer, a, p(player), 0, 0);
            }
            on(Op::RefRelease, p(player));
            match read {
                THREW => THREW,
                0 => 0,
                _ => 1,
            }
        }
        // the player-joined message of the client `a` (its head, then the player) broadcast to the game
        Op::ClientBroadcastJoined => {
            let id = on(Op::ClientId, a) as u16;
            let head =
                crate::staging::room_message(&crate::staging::RoomMsg { kind: 3, id, flag: false, ping: 0, rest: 0 });
            let buffer = on(Op::WbufNew, null_mut());
            out(Op::WbufAppend, p(buffer), null_mut(), head.as_ptr() as isize, head.len() as isize);
            out(Op::ClientWritePlayer, a, p(buffer), 0, 0);
            on(Op::StBroadcastWbuf, p(buffer));
            on(Op::WbufFree, p(buffer));
            0
        }
        // a new op run behind the status box with the texts `c` (the text code) in the mode `d` for half a second:
        // whether it was killed (the box cancelled)
        Op::RunWaitOp => {
            let wait = on(Op::LanTimerAlloc, null_mut());
            out(Op::RunOpWithStatusMode, p(wait), null_mut(), crate::lobbyhost::lobby_text(c), d);
            let killed = on(Op::OpIsKilled, p(wait));
            on(Op::RefRelease, p(wait));
            killed
        }
        // LanLogicHost.cpp's: the third and fourth address bytes of the socket's peer and of this machine
        Op::LanSubnets => on(Op::LanPeerSubnet, a) | on(Op::LanLocalSubnet, null_mut()) << 16,
        // a staging message past its type byte to the staging logic (nothing when the byte is missing: the
        // original's read threw and was caught)
        Op::LanStagingRead => {
            if d >= 1 {
                out(Op::LanStagingBytes, null_mut(), b, c + 1, d - 1);
            }
            0
        }
        // the game's summary appended to the sink `b`
        Op::LanSummaryTake => {
            let buffer = on(Op::WbufNew, null_mut());
            out(Op::GameWriteSummary, a, p(buffer), 0, 0);
            out(Op::WbufSink, p(buffer), b, 0, 0);
            on(Op::WbufFree, p(buffer));
            0
        }
        // the summary in the receive op `a`'s packet, past its type byte and port, read into the game `b`: its
        // result, or Threw (a packet too short for the head, or the summary's own read)
        Op::LanReadSummary => {
            let mut packet: Vec<u8> = Vec::new();
            out(Op::LanDiscoveryTake, a, &mut packet as *mut Vec<u8> as *mut c_void, 0, 0);
            match packet.get(3..) {
                Some(rest) => out(Op::LanGameReadSummary, null_mut(), b, rest.as_ptr() as isize, rest.len() as isize),
                None => THREW,
            }
        }
        _ => return None,
    };
    let _ = d;
    Some(r)
}

/// HandleChangeDirectConnect's address after its dialog's OK with the address text `host`: the default port (the
/// config's, else the lobby's) unless the text has one; a text that is no dotted address resolved by a DNS op
/// (`new_dns`, held) to wait on.
pub(crate) enum DirectAddress {
    Ready(EeWonIpAddr),
    Resolve { dns: isize, port: u16 },
}

/// [`DirectAddress`] of the text `host`.
fn direct_address_start(host: &[u8], new_dns: &dyn Fn(&[u8]) -> isize, out: Out) -> DirectAddress {
    let on = |op: Op, x: *mut c_void| out(op, x, null_mut(), 0, 0);
    let config = on(Op::LobbyConfigGet, null_mut());
    let config_port = if config != 0 { on(Op::ConfigLobbyPortTest, p(config)) } else { 0 };
    let port =
        crate::lanlogic::direct_default_port(config != 0, config_port as i32, on(Op::LobbyPort, null_mut()) as i32)
            as u16;
    let mut address = EeWonIpAddr::default();
    address.set_no_dns(host, port);
    if address.valid {
        return DirectAddress::Ready(address);
    }
    DirectAddress::Resolve { dns: new_dns(host), port }
}

/// The address the DNS op `dns` resolved after its wait (its port the default `port` unless it has one), the op
/// given back. None when it did not resolve.
fn direct_address_resolved(dns: isize, port: u16, out: Out) -> Option<EeWonIpAddr> {
    let release = || out(Op::RefRelease, p(dns), null_mut(), 0, 0);
    if out(Op::OpSucceededOf, p(dns), null_mut(), 0, 0) == 0 {
        release();
        return None;
    }
    let mut address = EeWonIpAddr::default();
    out(Op::DnsOpAddrAssign, &mut address as *mut EeWonIpAddr as *mut c_void, p(dns), 0, 0);
    if address.port() == 0 {
        address.set_port(port);
    }
    release();
    Some(address)
}

/// The direct connect address of the text `host`, the DNS op run behind the status box in a nested wait (a test's
/// world: its `out` answers the wait at once).
#[cfg(test)]
pub(crate) fn direct_address(host: &[u8], new_dns: &dyn Fn(&[u8]) -> isize, out: Out) -> Option<EeWonIpAddr> {
    match direct_address_start(host, new_dns, out) {
        DirectAddress::Ready(address) => Some(address),
        DirectAddress::Resolve { dns, port } => {
            let r = rows(Res::LANLogic_CheckingAddressTitle_String, Res::LANLogic_CheckingAddressDetails_String);
            out(Op::RunOpWithStatusRows, p(dns), null_mut(), r, 0);
            direct_address_resolved(dns, port, out)
        }
    }
}

/// The ops out through the host `h` (an [`Out`] for the compositions run from a continuation).
fn host_out(h: crate::lobbyhost::Host) -> impl Fn(Op, *mut c_void, *mut c_void, isize, isize) -> isize {
    move |op, a, b, c, d| h.op(op, a, b, c, d)
}

/// The direct connect address of the text `host` in the game: a DNS op's wait behind the status box begun, not
/// run; `then` gets the address (None: it did not resolve).
pub(crate) fn begin_direct_address(
    host: &[u8],
    h: crate::lobbyhost::Host,
    then: impl FnOnce(Option<EeWonIpAddr>) + Send + 'static,
) {
    let new_dns = |host: &[u8]| ee_won_net::cppnet::new_dns_test(host) as isize;
    match direct_address_start(host, &new_dns, &host_out(h)) {
        DirectAddress::Ready(address) => then(Some(address)),
        DirectAddress::Resolve { dns, port } => begin_with_status_rows(
            WonObj::from_addr(dns as usize),
            Res::LANLogic_CheckingAddressTitle_String,
            Res::LANLogic_CheckingAddressDetails_String,
            Box::new(move || then(direct_address_resolved(dns, port, &host_out(h)))),
        ),
    }
}

/// `RunWaitOp` without its nested loop: the status wait of the text code `text`, a new timer op run behind the
/// status box in the mode `mode` for half a second, begun; `then` gets whether it was killed (the box cancelled).
pub(crate) fn begin_run_wait_op(
    h: crate::lobbyhost::Host,
    text: crate::lobbyhost::EeWonLobbyText,
    mode: i32,
    then: impl FnOnce(bool) + Send + 'static,
) {
    let wait = WonObj::from_addr(h.op(Op::LanTimerAlloc, null_mut(), null_mut(), 0, 0) as usize);
    let rows = crate::lobbyhost::lobby_text(text as isize);
    let (title_row, details_row) = ((rows & 0xffff) as usize, ((rows >> 16) & 0xffff) as usize);
    let shown = crate::lanview::push_dialog_rows(
        crate::lanview::LobbyDialogKind::StatusWait { cancelable: true },
        title_row,
        details_row,
    );
    let end: Box<dyn FnOnce() + Send> = Box::new(move || {
        drop(shown);
        let killed = h.op(Op::OpIsKilled, wait.ptr(), null_mut(), 0, 0) != 0;
        h.op(Op::RefRelease, wait.ptr(), null_mut(), 0, 0);
        then(killed);
    });
    let Some(d) = crate::lobbyprv::dialog_logic() else { return end() };
    let (t, s) = (crate::resource::string_slot(title_row), crate::resource::string_slot(details_row));
    d.begin_op_with_status(wait, t, s, mode, 500, end);
}

/// `LanRefreshCertificate` in the game, its wait begun (the staging logic's step before a direct-connect game's host
/// or join with the CD key check): a current login certificate (anonymous) unless the one held is still valid;
/// `then` gets whether there is one (false on a bad CD key, after its box, or when the refresh failed).
pub(crate) fn begin_refresh_certificate(h: crate::lobbyhost::Host, then: impl FnOnce(bool) + Send + 'static) {
    let on = |op: Op, x: isize| h.op(op, p(x), null_mut(), 0, 0);
    let auth = on(Op::AuthGet, 0);
    if auth == 0 {
        return then(false);
    }
    if on(Op::CdKeyValid, 0) == 0 {
        let r = rows(Res::AccountLogic_InvalidCDKeyTitle_String, Res::AccountLogic_InvalidCDKeyDetails_String);
        return begin_message_box(r, Box::new(move || then(false)));
    }
    if h.op(Op::AuthIsExpired, p(auth), null_mut(), 120, 0) == 0 {
        h.op(Op::AuthSetAutoRefresh, p(auth), null_mut(), 1, 0);
        return then(true);
    }
    on(Op::AuthClearUserName, auth);
    on(Op::AuthClearPassword, auth);
    let cert = WonObj::from_addr(on(Op::GetCertNew, auth) as usize);
    begin_with_status_rows(
        cert,
        Res::LobbyContainer_LoginTitle_String,
        Res::LobbyContainer_LoginDetails_String,
        Box::new(move || {
            let ok = h.op(Op::OpStatusOf, cert.ptr(), null_mut(), 0, 0) == WS_SUCCESS;
            if ok {
                h.op(Op::AuthSetAutoRefresh, p(auth), null_mut(), 1, 0);
            }
            h.op(Op::RefRelease, cert.ptr(), null_mut(), 0, 0);
            then(ok);
        }),
    );
}

/// `LanRefreshCertificate` in the game, after the staging logic made the certificate current
/// ([`begin_refresh_certificate`]): checked only, never waited for (1: a current one, its auto refresh on).
fn certificate_current(out: Out) -> isize {
    let auth = out(Op::AuthGet, null_mut(), null_mut(), 0, 0);
    if auth == 0 || out(Op::AuthIsExpired, p(auth), null_mut(), 120, 0) != 0 {
        return 0;
    }
    out(Op::AuthSetAutoRefresh, p(auth), null_mut(), 1, 0);
    1
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    fn run(op: Op, a: isize, c: isize, answer: &dyn Fn(Op) -> isize) -> (Option<isize>, Vec<String>) {
        let log = RefCell::new(Vec::new());
        let out = |op: Op, a: *mut c_void, b: *mut c_void, c: isize, _: isize| {
            log.borrow_mut().push(format!("{op:?} {:#x} {:#x} {c:#x}", a as isize, b as isize));
            answer(op)
        };
        let r = lobby_op(op, a as *mut c_void, null_mut(), c, 0, &out);
        (r, log.into_inner())
    }

    #[test]
    fn the_round_32_compositions_keep_the_statement_order() {
        use std::cell::RefCell;
        let log = RefCell::new(Vec::new());
        let out = |op: Op, a: *mut c_void, _b: *mut c_void, c: isize, _d: isize| {
            log.borrow_mut().push(format!("{op:?} {} {c}", a as isize));
            if matches!(op, Op::LanClientAlloc | Op::LanTimerAlloc | Op::GameCreateHeld) {
                77
            } else {
                5
            }
        };
        let run = |op: Op, a: isize, c: isize| {
            log.borrow_mut().clear();
            let r = lobby_op(op, p(a), null_mut(), c, 3, &out);
            (r, log.borrow().clone())
        };
        assert_eq!(
            run(Op::LanNewClient, 0, 9),
            (Some(77), vec!["LanClientAlloc 0 0".into(), "LanClientSetName 77 9".into()])
        );
        assert_eq!(run(Op::LanNewTimer, 0, 1).1, vec!["LanTimerAlloc 0 0", "LanTimerSetCompletion 77 1"]);
        assert_eq!(
            run(Op::GameNewCopy, 40, 0),
            (Some(77), vec!["GameCreateHeld 40 0".into(), "GameCopyFrom 77 0".into()])
        );
    }

    /// `lobby_op` with all four arguments, the calls logged with theirs.
    fn run4(
        op: Op,
        a: isize,
        b: isize,
        c: isize,
        d: isize,
        answer: &dyn Fn(Op, usize) -> isize,
    ) -> (Option<isize>, Vec<String>) {
        let log = RefCell::new(Vec::new());
        let out = |op: Op, a: *mut c_void, b: *mut c_void, c: isize, d: isize| {
            let n = log.borrow().len();
            // (the appended bytes are the arm's own: their address is not a value to compare)
            let known = |x: isize| if op == Op::WbufAppend && x == c { "ptr".to_string() } else { format!("{x:#x}") };
            log.borrow_mut().push(format!(
                "{op:?} {} {} {} {}",
                known(a as isize),
                known(b as isize),
                known(c),
                known(d)
            ));
            answer(op, n)
        };
        let r = lobby_op(op, a as *mut c_void, b as *mut c_void, c, d, &out);
        (r, log.into_inner())
    }

    #[test]
    fn round_36_the_ready_flags_reset() {
        // two clients: the first with a player, the second without (Next leaves the client and answers 0)
        let (r, ops) = run4(Op::GameResetReadyFlags, 0x10, 0, 0, 0, &|op, n| match op {
            Op::GameClientsIterNew => 0x50,
            Op::ClientsIterHasMore => (n < 6) as isize,
            Op::ClientsIterNext => 0, // the out client stays NULL: no player change
            _ => 0,
        });
        assert_eq!(r, Some(0));
        assert_eq!(ops.first().unwrap(), "GameClientsIterNew 0x10 0x0 0x0 0x0");
        assert_eq!(ops.last().unwrap(), "ClientsIterFree 0x50 0x0 0x0 0x0");
        assert!(ops.iter().all(|o| !o.starts_with("PlayerSetReady") && !o.starts_with("ClientChanged")));
        // an empty game: the iterator made and freed
        let (_, ops) =
            run4(Op::GameResetReadyFlags, 0x10, 0, 0, 0, &|op, _| if op == Op::GameClientsIterNew { 0x50 } else { 0 });
        assert_eq!(ops.len(), 3);
    }

    #[test]
    fn round_36_the_join_reply() {
        let threw = THREW;
        // the read threw: nothing sent, nothing released
        let (r, ops) = run4(Op::GameJoinReplySend, 0x10, 0x20, 0, 0x30, &|_, _| threw);
        assert_eq!((r, ops.len()), (Some(threw), 1));
        assert_eq!(ops[0], "GameJoinReplyHeld 0x10 0x20 0x0 0x30");
        // no reply
        let (r, ops) = run4(Op::GameJoinReplySend, 0x10, 0x20, 0, 0x30, &|_, _| 0);
        assert_eq!((r, ops.len()), (Some(0), 1));
        // a reply: sent to the client, then released
        let (r, ops) = run4(Op::GameJoinReplySend, 0x10, 0x20, 0, 0x30, &|op, _| {
            if op == Op::GameJoinReplyHeld {
                0x40
            } else {
                0
            }
        });
        assert_eq!(r, Some(1));
        assert_eq!(
            ops[1..],
            ["StSendToClientBuf 0x40 0x30 0x0 0x0".to_string(), "RefRelease 0x40 0x0 0x0 0x0".to_string()]
        );
    }

    #[test]
    fn round_36_the_player_read() {
        for (read, want, set) in [(1, 1, true), (0, 0, false), (THREW, THREW, false)] {
            let (r, ops) = run4(Op::ClientReadPlayer, 0x10, 0x20, 0, 0, &|op, _| match op {
                Op::PlayerCreateHeld => 0x60,
                Op::PlayerReadFrom => read,
                _ => 0,
            });
            assert_eq!(r, Some(want));
            assert_eq!(ops[0], "PlayerCreateHeld 0x0 0x0 0x0 0x0");
            assert_eq!(ops[1], "PlayerReadFrom 0x60 0x20 0x0 0x0");
            assert_eq!(ops.iter().any(|o| o == "ClientSetPlayer 0x10 0x60 0x0 0x0"), set);
            // the player's reference goes on every path
            assert_eq!(ops.last().unwrap(), "RefRelease 0x60 0x0 0x0 0x0");
        }
    }

    #[test]
    fn round_36_the_joined_broadcast_and_the_summary() {
        let (r, ops) = run4(Op::ClientBroadcastJoined, 0x10, 0, 0, 0, &|op, _| match op {
            Op::ClientId => 7,
            Op::WbufNew => 0x70,
            _ => 0,
        });
        assert_eq!(r, Some(0));
        let head =
            crate::staging::room_message(&crate::staging::RoomMsg { kind: 3, id: 7, flag: false, ping: 0, rest: 0 });
        assert_eq!(
            ops,
            [
                "ClientId 0x10 0x0 0x0 0x0".to_string(),
                "WbufNew 0x0 0x0 0x0 0x0".to_string(),
                format!("WbufAppend 0x70 0x0 ptr {:#x}", head.len()),
                "ClientWritePlayer 0x10 0x70 0x0 0x0".to_string(),
                "StBroadcastWbuf 0x70 0x0 0x0 0x0".to_string(),
                "WbufFree 0x70 0x0 0x0 0x0".to_string(),
            ]
        );
        let (r, ops) = run4(Op::LanSummaryTake, 0x10, 0x20, 0, 0, &|op, _| if op == Op::WbufNew { 0x70 } else { 0 });
        assert_eq!(r, Some(0));
        assert_eq!(
            ops,
            [
                "WbufNew 0x0 0x0 0x0 0x0",
                "GameWriteSummary 0x10 0x70 0x0 0x0",
                "WbufSink 0x70 0x20 0x0 0x0",
                "WbufFree 0x70 0x0 0x0 0x0"
            ]
        );
    }

    #[test]
    fn round_36_the_wait_the_subnets_and_the_staging_bytes() {
        // the wait op: made, run with the text code's rows in the mode, asked, released
        let (r, ops) = run4(Op::RunWaitOp, 0, 0, 6, 2, &|op, _| match op {
            Op::LanTimerAlloc => 0x80,
            Op::OpIsKilled => 1,
            _ => 0,
        });
        assert_eq!(r, Some(1));
        assert_eq!(ops[0], "LanTimerAlloc 0x0 0x0 0x0 0x0");
        assert_eq!(ops[1], format!("RunOpWithStatusMode 0x80 0x0 {:#x} 0x2", crate::lobbyhost::lobby_text(6)));
        assert_eq!(ops[2..], ["OpIsKilled 0x80 0x0 0x0 0x0".to_string(), "RefRelease 0x80 0x0 0x0 0x0".to_string()]);
        // the subnets: the peer's two bytes low, this machine's high
        let (r, _) =
            run4(Op::LanSubnets, 0x10, 0, 0, 0, &|op, _| if op == Op::LanPeerSubnet { 0x0201 } else { 0x0403 });
        assert_eq!(r, Some(0x0403_0201));
        // a staging message: past its type byte; an empty one is not passed on
        let (r, ops) = run4(Op::LanStagingRead, 0, 0x20, 0x5000, 4, &|_, _| 9);
        assert_eq!((r, ops), (Some(0), vec!["LanStagingBytes 0x0 0x20 0x5001 0x3".to_string()]));
        let (r, ops) = run4(Op::LanStagingRead, 0, 0x20, 0x5000, 1, &|_, _| 9);
        assert_eq!((r, ops), (Some(0), vec!["LanStagingBytes 0x0 0x20 0x5001 0x0".to_string()]));
        let (r, ops) = run4(Op::LanStagingRead, 0, 0x20, 0x5000, 0, &|_, _| 9);
        assert_eq!((r, ops.len()), (Some(0), 0));
    }

    /// A packet handed to the take op's sink.
    fn give(b: *mut c_void, bytes: &[u8]) {
        // SAFETY: the sink is the arm's Vec
        unsafe { crate::lobbyhost::ee_won_lobby_sink(b, bytes.as_ptr(), bytes.len()) };
    }

    #[test]
    fn round_36_the_summary_read() {
        let run = |packet: &'static [u8], answer: isize| {
            let log = RefCell::new(Vec::new());
            let out = |op: Op, a: *mut c_void, b: *mut c_void, _c: isize, d: isize| {
                log.borrow_mut().push(format!("{op:?} {:#x} {d}", a as isize));
                if op == Op::LanDiscoveryTake {
                    give(b, packet);
                    return 0;
                }
                answer
            };
            let r = lobby_op(Op::LanReadSummary, p(0x10), p(0x20), 0, 0, &out);
            (r, log.into_inner())
        };
        // the head (a type byte and a port) and three summary bytes
        assert_eq!(
            run(&[1, 2, 3, 4, 5, 6], 1),
            (Some(1), vec!["LanDiscoveryTake 0x10 0".to_string(), "LanGameReadSummary 0x0 3".to_string()])
        );
        assert_eq!(run(&[1, 2, 3], 0).0, Some(0));
        assert_eq!(run(&[1, 2, 3], THREW).0, Some(THREW));
        // too short for the head: the original's ReadByte or ReadShort threw
        for short in [&[][..], &[1][..], &[1, 2][..]] {
            let short: &'static [u8] = short.to_vec().leak();
            assert_eq!(run(short, 1), (Some(THREW), vec!["LanDiscoveryTake 0x10 0".to_string()]));
        }
    }

    #[test]
    fn round_36_the_direct_connect_address() {
        let ask = |host: &'static [u8], config: isize, dns_ok: isize, dns_port: u16| {
            let log = RefCell::new(Vec::new());
            let out = |op: Op, a: *mut c_void, _b: *mut c_void, _c: isize, _d: isize| {
                log.borrow_mut().push(format!("{op:?}"));
                match op {
                    Op::LobbyConfigGet => config,
                    Op::ConfigLobbyPortTest => 2500,
                    Op::LobbyPort => 2300,
                    Op::OpSucceededOf => dns_ok,
                    Op::DnsOpAddrAssign => {
                        let mut found = EeWonIpAddr::default();
                        found.set_no_dns(b"10.1.2.3", dns_port);
                        // SAFETY: `a` is the arm's address
                        unsafe { ee_won_net::ipobj::ee_won_ipaddr_assign(a as *mut EeWonIpAddr, &found) };
                        0
                    }
                    _ => 0,
                }
            };
            let new_dns = |h: &[u8]| {
                log.borrow_mut().push(format!("NewDns {}", String::from_utf8_lossy(h)));
                0x90
            };
            let address = direct_address(host, &new_dns, &out);
            (address.as_ref().map(|a| a.valid), address.map_or(0, |a| a.port()), log.into_inner())
        };
        // a dotted address without a port: the config's port, no DNS
        let (valid, port, ops) = ask(b"1.2.3.4", 0x40, 1, 0);
        assert_eq!((valid, port), (Some(true), crate::lanlogic::direct_default_port(true, 2500, 2300) as u16));
        assert!(!ops.iter().any(|o| o.starts_with("NewDns")));
        // its own port wins
        let (_, port, _) = ask(b"1.2.3.4:999", 0x40, 1, 0);
        assert_eq!(port, 999);
        // no config: the lobby's port, the config's not asked
        let (_, port, ops) = ask(b"1.2.3.4", 0, 1, 0);
        assert_eq!(port, crate::lanlogic::direct_default_port(false, 0, 2300) as u16);
        assert!(!ops.iter().any(|o| o == "ConfigLobbyPortTest"));
        // a name: the DNS op run behind the status box; failed: released, no address
        let (valid, _, ops) = ask(b"some.host", 0x40, 0, 0);
        assert_eq!(valid, None);
        assert_eq!(ops[ops.len() - 4..], ["NewDns some.host", "RunOpWithStatusRows", "OpSucceededOf", "RefRelease"]);
        // resolved without a port: the default port; with one: its own
        let (valid, port, ops) = ask(b"some.host", 0x40, 1, 0);
        assert_eq!((valid, port), (Some(true), crate::lanlogic::direct_default_port(true, 2500, 2300) as u16));
        assert_eq!(ops[ops.len() - 2..], ["DnsOpAddrAssign", "RefRelease"]);
        let (_, port, _) = ask(b"some.host", 0x40, 1, 4242);
        assert_eq!(port, 4242);
    }

    #[test]
    fn the_certificate_refresh() {
        // no context
        assert_eq!(run(Op::LanRefreshCertificate, 0, 0, &|_| 0), (Some(0), vec!["AuthGet 0x0 0x0 0x0".to_string()]));
        // valid and not expired: auto refresh on
        let (r, ops) = run(Op::LanRefreshCertificate, 0, 0, &|op| if op == Op::AuthIsExpired { 0 } else { 0x40 });
        assert_eq!(r, Some(1));
        assert_eq!(ops.last().unwrap(), "AuthSetAutoRefresh 0x40 0x0 0x1");
        // expired: a new certificate, failed
        let (r, ops) = run(Op::LanRefreshCertificate, 0, 0, &|op| if op == Op::OpStatusOf { -5 } else { 0x40 });
        assert_eq!(r, Some(0));
        assert_eq!(ops.len(), 9);
        assert_eq!(ops[8], "RefRelease 0x40 0x0 0x0");
        let (r, ops) = run(Op::LanRefreshCertificate, 0, 0, &|op| if op == Op::OpStatusOf { 0 } else { 0x40 });
        assert_eq!(r, Some(1));
        assert_eq!(ops[8], "AuthSetAutoRefresh 0x40 0x0 0x1");
        assert_eq!(ops[9], "RefRelease 0x40 0x0 0x0");
    }

    #[test]
    fn the_listen_and_its_errors() {
        let (r, ops) = run(Op::LanListen, 0x10, 0, &|op| if op == Op::LanBindLobbyPort { 7 } else { 0 });
        assert_eq!(r, Some(0));
        assert_eq!(ops[1], format!("ErrorDialogRow 0x0 0x0 {:#x}", Res::LANLogic_SocketBindError_String as isize));
        let (r, ops) = run(Op::LanListen, 0x10, 0, &|_| 0);
        assert_eq!(r, Some(1));
        assert_eq!(ops.len(), 4);
        assert_eq!(run(Op::StGame, 0, 0, &|_| 0).0, None);
    }
}
