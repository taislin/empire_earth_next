//! Game-side logic hosts in Rust (R6 WON round 57): replaces `InitHost`, `AccountHost`, `PingLogicHost`,
//! `RoutingHost`, `ee_won_lobbycpp_call` (`StagingLogic` / `LanLogic`), and `EELobbyGameHost` in `WONLobbyPrv.cpp`.

use std::ffi::{c_void, CString};
use std::ptr::{null, null_mut};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::dirread::ee_won_lobby_dir_update;
use crate::eegame::{EeWonEeGameCall, EeWonEeGameOp};
use crate::flow::save_tou;
use crate::gameprv::{
    self, ee_won_lobby_auth_context, ee_won_lobby_bind_udp_port, ee_won_lobby_broadcast_event,
    ee_won_lobby_broadcast_lobby_event, ee_won_lobby_dispatch_event, ee_won_lobby_do_error_dialog, ee_won_lobby_exit,
    ee_won_lobby_game_screen_type, ee_won_lobby_is_cdkey_valid, ee_won_lobby_on_internet_screen,
    ee_won_lobby_open_rust_popup, ee_won_lobby_play_sound, ee_won_lobby_reset_room_dir, ee_won_lobby_root,
    ee_won_lobby_root_window, ee_won_lobby_send_event_to, ee_won_lobby_set_client_ignored,
    ee_won_lobby_set_network_adapter, ee_won_lobby_show_error, ee_won_lobby_show_internet_screen,
    ee_won_lobby_show_lan_screen, ee_won_lobby_show_lobby_tab, ee_won_lobby_show_login_page,
    ee_won_lobby_show_login_screen, ee_won_lobby_staging_bytes,
};
use crate::hostops::rc;
use crate::lobbyconf::{self, EeWonLobbyConfNum};
use crate::lobbydlg::{ee_won_lobbydlg_of, EeWonLobbyDlgCall};
use crate::lobbyevt::{self, EeWonLobbyEvtField as EF, EeWonLobbyEvtKind as EK};
use crate::lobbyhost::{ee_won_lobby_sink, EeWonLobbyOp, EeWonLobbyResult};
use crate::lobbyids;
use crate::lobbypopup::EeWonLobbyPopupKind;
use crate::lobbyprv::{self, ee_won_lobbyprv_my_address, ee_won_lobbyprv_tou_newer};
use crate::lobbytext;
use crate::logics::{ee_won_pingop_body, EeWonLogicOp};
use crate::logicshell::{
    ee_won_logicshell_made_dialog, ee_won_logicshell_made_killed, ee_won_logicshell_made_rust,
    ee_won_logicshell_made_set_slot, ee_won_logicshell_made_set_text, ee_won_logicshell_made_slot,
    ee_won_logicshell_made_text,
};
use crate::modelbuf::{self, EeWonModelBufCall};
use crate::modelobj::{self, EeWonModelCall, EeWonModelField};
use crate::netdisp::{ee_won_netdisp_call, EeWonNetDispCall};
use crate::persistobj::{self, ee_won_persist_user_number, ee_won_persist_user_set_tou, EeWonPersistCall};
use crate::prefsobj::{EeWonPrefsFlag, EeWonPrefsText};
use crate::resource::{self, EeWonLobbyRes};
use crate::routelogic::EeWonRouteLogicOp;
use crate::stagingobj::{ee_won_staging_call, EeWonStaging, EeWonStagingCall};
use ee_won_gui::compmem;
use ee_won_gui::compobj::{ee_won_comp_call, ee_won_comp_game_host, EeWonCompCall};
use ee_won_gui::gamewin;
use ee_won_gui::guistrobj::{self, EE_WON_GSTR_WCHAR};
use ee_won_gui::winobj::{EeWonWinCall, EeWonWinField};
use ee_won_gui::wmobj::{EeWonWmCall, EeWonWmField};
use ee_won_net::authcpp::made_auth_core;
use ee_won_net::authlogin::{ee_won_auth_login_set_wide, EE_WON_AUTH_LOGIN_NAME, EE_WON_AUTH_LOGIN_PASSWORD};
use ee_won_net::authobj::{
    ee_won_authctx_is_expired, ee_won_authctx_login, ee_won_authctx_peer_num, ee_won_authctx_set_do_auto_refresh,
};
use ee_won_net::buffer::{ee_won_reader_set, ee_won_writer_append, ee_won_writer_to_bytes, EeWonReadBuffer};
use ee_won_net::cppcore::{EeWonCoreObject, EeWonCoreSocketOp};
use ee_won_net::dirlist::EeWonDirList;
use ee_won_net::hostbase::EeWonHostInit;
use ee_won_net::hostop::ee_won_hostop_num;
use ee_won_net::httpdoc::EE_WON_HTTPDOC_DOCUMENT;
use ee_won_net::httpget::EE_WON_HTTPGET_LOCAL_PATH;
use ee_won_net::ipobj::{
    ee_won_ipaddr_assign, ee_won_ipaddr_compare, ee_won_ipaddr_free, ee_won_ipaddr_new, ee_won_ipaddr_set_host_order,
    ee_won_ipaddr_set_local_host, ee_won_ipaddr_set_remember_host, ee_won_ipaddr_six, EeWonIpAddr,
};
use ee_won_net::netmade::{
    ee_won_netmade_bind_local, ee_won_netmade_host_op_init, ee_won_netmade_socket, ee_won_netmade_socketop,
    ee_won_netmade_udp_sendrecvop,
};
use ee_won_net::peerobj::EE_WON_AUTHOBJ_FIRST_COMMUNITY;
use ee_won_net::peerop::ee_won_hostop_peerauth;
use ee_won_net::qsock::{ee_won_queuesocket_queue_op, EeWonQueueSocket};
use ee_won_net::reqdir::{EE_WON_REQOP_ACCOUNT_EMAIL, EE_WON_REQOP_ACCOUNT_NEWSLETTER};
use ee_won_net::reqhost::ee_won_hostop_new_request;
use ee_won_net::reqmake::{ee_won_reqmake_create_account, ee_won_reqmake_update_account};
use ee_won_net::routeop::{
    ee_won_routeop_data, ee_won_routeop_num, ee_won_routeop_set_text_wide, ee_won_routeop_text, EeWonRouteOp,
    EE_WON_RTF_TIME, EE_WON_RTT_COMMENT, EE_WON_RTT_TEXT,
};
use ee_won_net::udpmgr::{ee_won_udpmanager_send, EeWonUdpManager};
use ee_won_net::udpops::{ee_won_udprecvop_address, EeWonUdpRecvOp};
use ee_won_net::userstatus::ee_won_userstatus_body;
use ee_won_net::wonfile::{ee_won_file_free, ee_won_file_new, ee_won_file_op, EE_WON_FILE_MODIFY_TIME};

const AUTH_TYPE_SESSION: i32 = 1;
const AUTH_TYPE_PERSISTENT: i32 = 2;
const K_INIT_ADAPTER: i32 = 0;
const K_INIT_FIREWALL_SOCKET: i32 = 2;
const K_ROUTING_SERVER_LIST: i32 = 0;
const K_ROUTING_GAME_LIST: i32 = 1;
const K_ROUTING_ROOM: i32 = 4;
const K_STAGING_GAME: i32 = 0;
const K_STAGING_MY_CLIENT: i32 = 1;
const K_STAGING_CREATE_GAME: i32 = 0;
const HTTP_DOC_OWNER_SYS: isize = 0;

fn persist_call(c: EeWonPersistCall, a: i64, b: i64) -> isize {
    persistobj::lobby_call_num(c, a, b)
}

fn persist_call1(c: EeWonPersistCall, t1: &[u32], a: i64) -> isize {
    persistobj::lobby_call_text1(c, t1, a)
}

fn persist_call2(c: EeWonPersistCall, t1: &[u32], t2: &[u32]) -> isize {
    persistobj::lobby_call_text2(c, t1, t2)
}

fn persist_text_units(c: EeWonPersistCall, a: i64) -> Vec<u32> {
    persistobj::lobby_call_text_out(c, a)
}

fn utf16le_from_u32(units: &[u32]) -> Vec<u8> {
    let mut out = Vec::with_capacity(units.len() * 2);
    for &u in units {
        if u > 0xffff {
            let v = u - 0x10000;
            out.extend_from_slice(&((0xd800 + (v >> 10)) as u16).to_le_bytes());
            out.extend_from_slice(&((0xdc00 + (v & 0x3ff)) as u16).to_le_bytes());
        } else {
            out.extend_from_slice(&(u as u16).to_le_bytes());
        }
    }
    out
}

fn file_modify_time(path: &[u8]) -> isize {
    // SAFETY: `path` is a valid byte slice
    unsafe {
        let f = ee_won_file_new(path.as_ptr(), path.len());
        let t = ee_won_file_op(f, EE_WON_FILE_MODIFY_TIME, 0, null(), 0);
        ee_won_file_free(f);
        t as i32 as isize
    }
}

fn broadcast_event(ty: i32, kind: EK, args: &[isize]) {
    let ev = lobbyevt::new_event(ty, kind, args);
    ee_won_lobby_broadcast_event(ev as *mut c_void, true);
}

fn ev_field(ev: isize, f: EF) -> isize {
    lobbyevt::shell_get(ev, f)
}

fn ev_wide_units(ev: isize, f: EF) -> Vec<u32> {
    let bytes = lobbyevt::shell_bytes(ev, f);
    if bytes.is_empty() {
        return Vec::new();
    }
    if EE_WON_GSTR_WCHAR == 2 {
        bytes.as_chunks::<2>().0.iter().map(|&c| u32::from(u16::from_ne_bytes(c))).collect()
    } else {
        bytes.as_chunks::<4>().0.iter().map(|&c| u32::from_ne_bytes(c)).collect()
    }
}

fn ev_bytes(ev: isize, f: EF) -> Vec<u8> {
    lobbyevt::shell_bytes(ev, f)
}

fn gstr_ptr(gstring_ptr: isize) -> isize {
    if gstring_ptr != 0 {
        // SAFETY: `gstring_ptr` is a live `GUIString*` (one `EeWonGstr*` pointer)
        unsafe { *(gstring_ptr as *const isize) }
    } else {
        guistrobj::ee_won_gstr_empty() as isize
    }
}

fn model_text_data(shell: isize, f: EeWonModelField) -> isize {
    // SAFETY: `shell` is a live model object
    modelobj::shell_get(shell, f)
}

fn rt_op(op: isize) -> *mut EeWonRouteOp {
    ee_won_net::cppcore::object_of(op as *mut c_void, EeWonCoreObject::RouteOp) as *mut EeWonRouteOp
}

fn rt_num(op: isize, field: i32) -> i64 {
    let r = rt_op(op);
    if r.is_null() {
        return 0;
    }
    // SAFETY: `r` is a live `EeWonRouteOp*`
    unsafe { ee_won_routeop_num(r, field) }
}

unsafe extern "C" fn u16_to_u32_sink(ctx: *mut c_void, units: *const u16, count: usize) {
    if !ctx.is_null() && !units.is_null() && count > 0 {
        // SAFETY: `ctx` is `&mut Vec<u32>`, `units` has `count` `u16` elements
        let src = unsafe { std::slice::from_raw_parts(units, count) };
        let dst = unsafe { &mut *(ctx as *mut Vec<u32>) };
        dst.extend(src.iter().map(|&u| u32::from(u)));
    }
}

fn rt_text_gstr(op: isize, which: i32) -> isize {
    let mut units = Vec::<u32>::new();
    let r = rt_op(op);
    if !r.is_null() {
        // SAFETY: `r` is a live `EeWonRouteOp*`
        unsafe { ee_won_routeop_text(r, which, u16_to_u32_sink, &mut units as *mut Vec<u32> as *mut c_void) };
    }
    guistrobj::gstr_from_units(&units) as isize
}

unsafe extern "C" fn vec_u8_sink(ctx: *mut c_void, data: *const u8, len: usize) {
    if !ctx.is_null() && !data.is_null() && len > 0 {
        // SAFETY: `ctx` is `&mut Vec<u8>`, `data` has `len` bytes
        let src = unsafe { std::slice::from_raw_parts(data, len) };
        unsafe { &mut *(ctx as *mut Vec<u8>) }.extend_from_slice(src);
    }
}

fn u16_slice_to_u32(units: isize, count: isize) -> Vec<u32> {
    if units == 0 || count <= 0 {
        return Vec::new();
    }
    // SAFETY: `units` points to `count` `u16` elements
    let src = unsafe { std::slice::from_raw_parts(units as *const u16, count as usize) };
    src.iter().map(|&u| u32::from(u)).collect()
}

/// Resolves a message buffer: existing `ByteBuffer*` (not held) or new `ByteBuffer*` from `(bytes, len)` (returned in
/// `temp_hold` so the caller releases it after use).
fn lobby_host_message(buf: *mut c_void, bytes: isize, len: isize) -> (*mut c_void, *mut c_void) {
    if !buf.is_null() {
        return (buf, null_mut());
    }
    if bytes == 0 {
        return (null_mut(), null_mut());
    }
    // SAFETY: `bytes` points to `len` bytes
    let slice = unsafe { std::slice::from_raw_parts(bytes as *const u8, len as usize) };
    let held = ee_won_net::cppnet::new_bytes(slice);
    (held, held)
}

/// `EELobbyGameHost` in Rust (replaces `WONLobbyPrv.cpp::EELobbyGameHost`).
///
/// # Safety
/// Arguments match `EeWonEeGameOp`'s FFI contract.
pub(crate) fn game_ee_game_host(
    _obj: *mut c_void,
    op: EeWonEeGameOp,
    a: isize,
    b: isize,
    _c: isize,
    _d: isize,
) -> isize {
    use EeWonEeGameOp as Op;
    match op {
        Op::ReadByte => modelbuf::read_le(a, 1).map_or(isize::MIN, |v| (v as u8) as isize),
        Op::ReadShort => modelbuf::read_le(a, 2).map_or(isize::MIN, |v| (v as i16) as isize),
        Op::ReadBool => modelbuf::read_le(a, 1).map_or(isize::MIN, |v| isize::from((v as u8) != 0)),
        Op::ReadLong => modelbuf::read_le(a, 4).map_or(isize::MIN, |v| (v as i32) as isize),
        Op::ReadWString => modelbuf::read_wstring_held(a).unwrap_or(isize::MIN),
        Op::SyncPlayer => {
            broadcast_event(lobbyids::LobbyEvent_EELobbySyncPlayer, EK::EELobbySyncPlayer, &[a]);
            0
        }
        Op::SyncOption => {
            broadcast_event(lobbyids::LobbyEvent_EELobbySyncOption, EK::EELobbySyncOption, &[a]);
            0
        }
        Op::TeamChanged => {
            broadcast_event(lobbyids::LobbyEvent_PlayerTeamChanged, EK::PlayerTeamChanged, &[isize::from(b != 0), a]);
            0
        }
        Op::LobbyEvent => {
            ee_won_lobby_broadcast_lobby_event(a as i32, true);
            0
        }
        _ => 0,
    }
}

/// `PingLogicHost` in Rust (replaces `WONLobbyPrv.cpp::PingLogicHost`).
///
/// # Safety
/// Arguments match `EeWonLogicOp`'s FFI contract.
pub(crate) fn game_ping_host(_obj: *mut c_void, op: EeWonLogicOp, a: isize, b: isize, c: isize, d: isize) -> isize {
    use EeWonLogicOp as O;
    match op {
        O::ReplyNew => modelbuf::game_writer_new_cfg(3, true),
        O::BufAppend => {
            // SAFETY: `a` is a live `GameWriteBuffer`, `b` points to `c` bytes
            unsafe { ee_won_writer_append(modelbuf::writer(a), b as *const u8, c as _) };
            0
        }
        O::WriteSummary => {
            modelbuf::game_call(a, EeWonModelBufCall::WriteSummary, b, 0, 0);
            0
        }
        O::WriteDetails => {
            if let Some(ee) = modelobj::shell_ee_ref(a) {
                ee.call(EeWonEeGameCall::WriteDetailsHook, b, 0, 0, 0);
            }
            0
        }
        O::ReplySend => {
            // SAFETY: `a` is a `UDPManager`, `b` a `GameWriteBuffer`, `c` a `UDPManagerRecvOp`
            unsafe {
                let bytes = ee_won_writer_to_bytes(modelbuf::writer(b), true);
                let bb = ee_won_net::cppnet::new_bytes((*bytes).bytes());
                drop(Box::from_raw(bytes));
                let recv =
                    ee_won_net::cppcore::object_of(c as *mut c_void, EeWonCoreObject::UdpRecv) as *const EeWonUdpRecvOp;
                let from = ee_won_udprecvop_address(recv);
                let mgr = ee_won_net::cppcore::object_of(a as *mut c_void, EeWonCoreObject::UdpManager)
                    as *mut EeWonUdpManager;
                ee_won_udpmanager_send(mgr, bb, from);
                ee_won_ipaddr_free(from);
                rc(false, bb as isize);
            }
            0
        }
        O::BufFree => {
            modelbuf::game_writer_free(a);
            0
        }
        O::ReadSummary => isize::from(modelbuf::game_call(a, EeWonModelBufCall::ReadSummary, b, 0, 0) != 0),
        O::ReadDetails => {
            modelbuf::game_call(a, EeWonModelBufCall::ReadDetails, b, 0, 0);
            0
        }
        O::BroadcastGameChanged => {
            broadcast_event(lobbyids::LobbyEvent_GameChanged, EK::GameChanged, &[2, a]);
            0
        }
        O::NewPingOp => {
            let body = ee_won_pingop_body(a, Some(game_ping_host), b as u16, c as u8);
            // SAFETY: `a` is a live `LobbyGame`
            let addr = modelobj::shell_get(a, EeWonModelField::GameAddress) as *const EeWonIpAddr;
            // SAFETY: `body` is a live ping op body, `addr` is borrowed, `d` is `UDPManager*`
            let op_ptr = unsafe { ee_won_netmade_udp_sendrecvop(body, addr, d as *mut c_void) } as isize;
            rc(true, op_ptr);
            op_ptr
        }
        _ => 0,
    }
}

/// `InitHost` in Rust (replaces `WONLobbyPrv.cpp::InitHost`).
///
/// # Safety
/// Arguments match `EeWonLogicOp`'s FFI contract.
pub(crate) fn game_init_host(obj: *mut c_void, op: EeWonLogicOp, a: isize, b: isize, c: isize, d: isize) -> isize {
    use EeWonLogicOp as O;
    match op {
        O::BroadcastLobby => {
            ee_won_lobby_broadcast_lobby_event(a as i32, true);
            0
        }
        O::Exit => {
            ee_won_lobby_exit(a as i32);
            0
        }
        O::Root => ee_won_lobby_root() as isize,
        O::InitStatusText => {
            broadcast_event(
                lobbyids::LobbyEvent_LoginInitStatus,
                EK::LoginInitStatus,
                &[resource::string_data(a as usize), gstr_ptr(b), isize::from((d & 1) != 0), d >> 8],
            );
            0
        }
        O::InitStatusRes => {
            broadcast_event(
                lobbyids::LobbyEvent_LoginInitStatus,
                EK::LoginInitStatus,
                &[
                    resource::string_data(a as usize),
                    resource::string_data(c as usize),
                    isize::from((d & 1) != 0),
                    d >> 8,
                ],
            );
            0
        }
        O::InitStatusEmpty => {
            broadcast_event(
                lobbyids::LobbyEvent_LoginInitStatus,
                EK::LoginInitStatus,
                &[
                    resource::string_data(a as usize),
                    guistrobj::ee_won_gstr_empty() as isize,
                    isize::from((d & 1) != 0),
                    d >> 8,
                ],
            );
            0
        }
        O::LoadPrefs => {
            persist_call(EeWonPersistCall::LoadGlobal, 0, 0);
            let adapter = persist_call(EeWonPersistCall::NetworkAdapter, 0, 0) as i32;
            ee_won_ipaddr_set_local_host(adapter, true);
            0
        }
        O::SysTouModifyTime => file_modify_time(&gameprv::tou_path(0)),
        O::GameTouModifyTime => file_modify_time(&gameprv::tou_path(1)),
        O::BindUdp => {
            ee_won_lobby_bind_udp_port();
            0
        }
        O::EnableLogin => {
            static IDS: [i32; 4] = [200001, 200002, 200003, 0];
            // SAFETY: `a` is a live `Container*`
            unsafe {
                ee_won_comp_call(
                    a as *mut c_void,
                    Some(ee_won_comp_game_host),
                    EeWonCompCall::EnableControlsById,
                    IDS.as_ptr() as isize,
                    isize::from(b != 0),
                    0,
                );
            }
            0
        }
        O::LobbyMusic => isize::from(persist_call(EeWonPersistCall::Flag, EeWonPrefsFlag::LobbyMusic as i64, 0) != 0),
        O::RememberHostAddress => {
            let ip = ee_won_ipaddr_new();
            // SAFETY: `ip` is a fresh `EeWonIpAddr`
            unsafe {
                ee_won_ipaddr_set_remember_host(ip, true);
                ee_won_ipaddr_free(ip);
            }
            0
        }
        O::ResetRoomDir => {
            ee_won_lobby_reset_room_dir();
            0
        }
        O::PromotionDecode => {
            let path = gameprv::host_bytes(a, EE_WON_HTTPGET_LOCAL_PATH, 0);
            let cpath = CString::new(path).unwrap_or_default();
            let wm = gamewin::ee_won_wm_default() as isize;
            if wm == 0 {
                return 0;
            }
            let win = gamewin::made::call(wm, EeWonWmCall::GetField, EeWonWmField::DefaultWindow as isize, 0);
            if win == 0 {
                return 0;
            }
            // `ee_won_win_decode_image` returns an owned reference (already 1 ref, matching `Held(DecodeImage(...))`)
            // SAFETY: `win` is the default `Window*`, `cpath` is NUL-terminated
            unsafe { gamewin::ee_won_win_decode_image(win as *mut c_void, cpath.as_ptr()) as isize }
        }
        O::PromotionBroadcast => {
            let mut n = 0usize;
            // SAFETY: `obj` is a live `RustLogic`
            let p = unsafe { ee_won_logicshell_made_text(obj, &mut n) };
            broadcast_event(
                lobbyids::LobbyEvent_SetCrossPromotion,
                EK::SetCrossPromotion,
                &[a, p as isize, n as isize],
            );
            0
        }
        O::SetPromotionLink => {
            // SAFETY: `obj` is a live `RustLogic`, `a` points to `b` bytes
            unsafe { ee_won_logicshell_made_set_text(obj, a as *const u8, b as usize) };
            0
        }
        O::SaveTOU => {
            let doc = gameprv::host_bytes(a, EE_WON_HTTPDOC_DOCUMENT, b);
            let path = gameprv::tou_path(if b == HTTP_DOC_OWNER_SYS { 0 } else { 1 });
            let cpath = CString::new(path).unwrap_or_default();
            isize::from(save_tou(&cpath, &doc))
        }
        O::BroadcastDocument => {
            broadcast_event(lobbyids::LobbyEvent_GotHTTPDocument, EK::GotHttpDocument, &[a]);
            0
        }
        O::BroadcastNoPromotion => {
            broadcast_event(
                lobbyids::LobbyEvent_SetCrossPromotion,
                EK::SetCrossPromotion,
                &[0, b"".as_ptr() as isize, 0],
            );
            0
        }
        O::FirewallSocketNew => {
            let sock = unsafe { ee_won_netmade_socket(0) };
            ee_won_logicshell_made_set_slot(obj, K_INIT_FIREWALL_SOCKET, sock);
            0
        }
        O::ShowInternet => {
            ee_won_lobby_show_internet_screen();
            0
        }
        O::SetAdapter => {
            let dlg = ee_won_logicshell_made_dialog(obj, K_INIT_ADAPTER);
            let addr = ee_won_lobbydlg_of(dlg).map_or(0, |d| d.call(EeWonLobbyDlgCall::SelectedAddress, 0, 0, 0)) as u32
                as i32;
            ee_won_lobby_set_network_adapter(addr);
            0
        }
        _ => 0,
    }
}

/// `AccountHost` in Rust (replaces `WONLobbyPrv.cpp::AccountHost`).
///
/// # Safety
/// Arguments match `EeWonLogicOp`'s FFI contract.
pub(crate) fn game_account_host(_obj: *mut c_void, op: EeWonLogicOp, a: isize, b: isize, c: isize, _d: isize) -> isize {
    use EeWonLogicOp as O;
    match op {
        O::BroadcastLobby => {
            ee_won_lobby_broadcast_lobby_event(a as i32, true);
            0
        }
        O::Exit => {
            ee_won_lobby_exit(a as i32);
            0
        }
        O::AuthContext => ee_won_lobby_auth_context() as isize,
        O::ShowCreateAccount => {
            ee_won_lobby_show_login_page(1);
            0
        }
        O::ShowLostPassword => {
            ee_won_lobby_show_login_page(2);
            0
        }
        O::ShowLostUsername => {
            ee_won_lobby_show_login_page(3);
            0
        }
        O::UpdateAccountNew => {
            let pw_units = lobbytext::units(ev_field(c, EF::NewPassword));
            let email_units = lobbytext::units(ev_field(c, EF::Email));
            let email = ee_won_gui::guistring::narrow(&email_units, EE_WON_GSTR_WCHAR as u32);
            // SAFETY: slices are valid; `a` is `ServerContext*`, `b` is `AuthContext*`
            let op_ptr = unsafe {
                let req = ee_won_reqmake_update_account(
                    pw_units.as_ptr() as *const c_void,
                    pw_units.len(),
                    4,
                    email.as_ptr(),
                    email.len(),
                );
                ee_won_hostop_new_request(req, true, a as *mut c_void, null_mut(), AUTH_TYPE_SESSION, b as *mut c_void)
            } as isize;
            rc(true, op_ptr);
            op_ptr
        }
        O::CreateAccountNew => {
            let name = ev_bytes(b, EF::UserName);
            let pw = ev_bytes(b, EF::Password);
            let email = ev_bytes(b, EF::Email);
            let nl = ev_field(b, EF::Newsletter) != 0;
            let month = ev_field(b, EF::Month) as u8;
            let day = ev_field(b, EF::Day) as u8;
            let year = ev_field(b, EF::Year) as u16;
            // SAFETY: slices are valid; `a` is `ServerContext*`
            let op_ptr = unsafe {
                let req = ee_won_reqmake_create_account(
                    name.as_ptr() as *const c_void,
                    name.len() / EE_WON_GSTR_WCHAR,
                    pw.as_ptr() as *const c_void,
                    pw.len() / EE_WON_GSTR_WCHAR,
                    EE_WON_GSTR_WCHAR as u32,
                    email.as_ptr(),
                    email.len(),
                    nl,
                    month,
                    day,
                    year,
                );
                ee_won_hostop_new_request(req, true, a as *mut c_void, null_mut(), -1, null_mut())
            } as isize;
            rc(true, op_ptr);
            op_ptr
        }
        O::BroadcastAccount => {
            let email = gameprv::host_bytes(a, EE_WON_REQOP_ACCOUNT_EMAIL, 0);
            let email_gstr = gameprv::gstr_from_ascii(&email) as isize;
            // SAFETY: `host_of(a)` is a live `EeWonHostOp*`
            let nl = unsafe { ee_won_hostop_num(gameprv::host_of(a), EE_WON_REQOP_ACCOUNT_NEWSLETTER, 1) } != 0;
            broadcast_event(
                lobbyids::LobbyEvent_QueryAccountResult,
                EK::QueryAccountResult,
                &[email_gstr, isize::from(nl)],
            );
            rc(false, email_gstr);
            0
        }
        O::UserSetTOUNow => {
            if let Some((sys, game)) = lobbyprv::tou_times() {
                // SAFETY: `a` is a live `EeWonPersistUser*`
                unsafe {
                    ee_won_persist_user_set_tou(
                        a as *mut crate::persistobj::EeWonPersistUser,
                        i64::from(sys),
                        i64::from(game),
                    );
                }
            }
            0
        }
        O::SaveGlobalPrefsNow => {
            persist_call(EeWonPersistCall::SaveGlobal, 1, 0);
            0
        }
        O::SetCurrentUser => {
            persist_call(EeWonPersistCall::SetCurrentUser, a as i64, 0);
            0
        }
        O::BroadcastLoginFields => {
            let u = guistrobj::gstr_from_units(&ev_wide_units(a, EF::UserName)) as isize;
            let p = guistrobj::gstr_from_units(&ev_wide_units(a, EF::Password)) as isize;
            rc(true, u);
            rc(true, p);
            broadcast_event(lobbyids::LobbyEvent_SetLoginFields, EK::SetLoginFields, &[u, p, 0]);
            rc(false, u);
            rc(false, p);
            0
        }
        O::RootWindow => ee_won_lobby_root_window() as isize,
        O::KeyMod => {
            gamewin::parts(a).map_or(0, |p| p.win.call(EeWonWinCall::GetField, EeWonWinField::KeyMod as isize, 0))
        }
        O::UserTOUNewer => {
            let u = a as *const crate::persistobj::EeWonPersistUser;
            // SAFETY: `u` is a live `EeWonPersistUser*`
            let (sys, game) =
                unsafe { (ee_won_persist_user_number(u, 1) as i32, ee_won_persist_user_number(u, 2) as i32) };
            isize::from(ee_won_lobbyprv_tou_newer(sys, game))
        }
        O::AuthSetUserNameOf => {
            let core = made_auth_core(a as *const c_void);
            if !core.is_null() {
                let bytes = utf16le_from_u32(&ev_wide_units(b, EF::UserName));
                // SAFETY: `core` is a live auth context, `bytes` holds UTF-16 LE bytes
                unsafe {
                    ee_won_auth_login_set_wide(
                        ee_won_authctx_login(core),
                        EE_WON_AUTH_LOGIN_NAME,
                        null(),
                        EE_WON_GSTR_WCHAR as u32,
                        0,
                        bytes.as_ptr(),
                        bytes.len(),
                        0,
                    );
                }
            }
            0
        }
        O::AuthSetPasswordOf => {
            let core = made_auth_core(a as *const c_void);
            if !core.is_null() {
                let bytes = utf16le_from_u32(&ev_wide_units(b, EF::Password));
                // SAFETY: `core` is a live auth context, `bytes` holds UTF-16 LE bytes
                unsafe {
                    ee_won_auth_login_set_wide(
                        ee_won_authctx_login(core),
                        EE_WON_AUTH_LOGIN_PASSWORD,
                        null(),
                        EE_WON_GSTR_WCHAR as u32,
                        0,
                        bytes.as_ptr(),
                        bytes.len(),
                        0,
                    );
                }
            }
            0
        }
        O::CDKeyValid => isize::from(ee_won_lobby_is_cdkey_valid()),
        _ => 0,
    }
}

/// `RoutingHost` in Rust (replaces `WONLobbyPrv.cpp::RoutingHost`).
///
/// # Safety
/// Arguments match `EeWonRouteLogicOp`'s FFI contract.
pub(crate) fn game_routing_host(
    obj: *mut c_void,
    op: EeWonRouteLogicOp,
    a: isize,
    b: isize,
    c: isize,
    d: isize,
    e: isize,
) -> isize {
    use EeWonRouteLogicOp as O;
    match op {
        O::Killed => isize::from(ee_won_logicshell_made_killed(obj)),
        O::LastInputTick => {
            let wm = gamewin::ee_won_wm_default() as isize;
            if wm != 0 {
                gamewin::made::call(wm, EeWonWmCall::GetField, EeWonWmField::LastInputTick as isize, 0) as u32 as isize
            } else {
                0
            }
        }
        O::BroadcastLobby => {
            ee_won_lobby_broadcast_lobby_event(a as i32, true);
            0
        }
        O::OnInternetScreen => isize::from(ee_won_lobby_on_internet_screen()),
        O::Sound => {
            ee_won_lobby_play_sound(resource::sound(a as usize) as *mut c_void);
            0
        }
        O::ErrorDialog => {
            ee_won_lobby_do_error_dialog(resource::string_slot(a as usize) as *const c_void, b as i32);
            0
        }
        O::AuthContext => ee_won_lobby_auth_context() as isize,
        O::Lobby => {
            match a {
                4 => ee_won_lobby_show_lobby_tab(),
                8 => ee_won_lobby_show_internet_screen(),
                _ => {}
            }
            0
        }
        O::HandleStaging => {
            let r = rt_op(a);
            if !r.is_null() {
                let mut bytes = Vec::<u8>::new();
                // SAFETY: `r` is a live `EeWonRouteOp*`
                unsafe {
                    ee_won_routeop_data(r, vec_u8_sink, &mut bytes as *mut Vec<u8> as *mut c_void);
                    if !bytes.is_empty() {
                        ee_won_lobby_staging_bytes(bytes.as_ptr() as *const c_void, bytes.len(), b as *mut c_void);
                    }
                }
            }
            0
        }
        O::SetBlocked => {
            if ee_won_lobby_root().is_null() || lobbyconf::current_num(EeWonLobbyConfNum::CdKeyCheck) == 0 {
                return 0;
            }
            // SAFETY: `a` is a live `LobbyClient`
            let cur = modelobj::shell_get(a, EeWonModelField::ClientBlocked) != 0;
            if cur == (b != 0) {
                return 0;
            }
            // SAFETY: `a` is a live `LobbyClient`
            modelobj::shell_set(a, EeWonModelField::ClientBlocked, isize::from(b != 0));
            broadcast_event(lobbyids::LobbyEvent_ClientChanged, EK::ClientChanged, &[2, a, 4]);
            0
        }
        O::SetIgnored => {
            ee_won_lobby_set_client_ignored(a as *mut c_void, b != 0, 4);
            0
        }
        O::SetLastRoom => {
            let srv = lobbytext::units(model_text_data(a, EeWonModelField::ServerName));
            let grp = lobbytext::units(model_text_data(b, EeWonModelField::GroupName));
            persist_call2(EeWonPersistCall::SetLastRoom, &srv, &grp);
            0
        }
        O::ClientOptions => {
            ee_won_lobby_open_rust_popup(EeWonLobbyPopupKind::Client, a, b, c);
            0
        }
        O::FriendOptions => {
            ee_won_lobby_open_rust_popup(EeWonLobbyPopupKind::Friend, a, b, 0);
            0
        }
        O::ServerNum => {
            let srv = lobbytext::units(model_text_data(a, EeWonModelField::ServerName));
            let last = persist_text_units(EeWonPersistCall::Text, EeWonPrefsText::LastServerName as i64);
            isize::from(srv == last)
        }
        O::GroupNum => {
            let grp = lobbytext::units(model_text_data(a, EeWonModelField::GroupName));
            if b == 7 {
                grp.len() as isize
            } else {
                let last = persist_text_units(EeWonPersistCall::Text, EeWonPrefsText::LastRoomName as i64);
                isize::from(grp == last)
            }
        }
        O::AddFriendOfClient => {
            let name = lobbytext::units(model_text_data(a, EeWonModelField::ClientName));
            // SAFETY: `a` is a live `LobbyClient`
            let uid = modelobj::shell_get(a, EeWonModelField::ClientWonUserId) as u32;
            persist_call1(EeWonPersistCall::AddFriend, &name, i64::from(uid))
        }
        O::AddFriendNamed => {
            let name = lobbytext::units(gstr_ptr(a));
            persist_call1(EeWonPersistCall::AddFriend, &name, (b as u32) as i64)
        }
        O::RSetText => {
            let r = rt_op(a);
            if !r.is_null() {
                let units = lobbytext::units(gstr_ptr(c));
                // SAFETY: `r` is a live `EeWonRouteOp*`, `units` holds `u32` (width 4)
                unsafe {
                    ee_won_routeop_set_text_wide(r, b as i32, units.as_ptr() as *const c_void, 4, units.len());
                }
            }
            0
        }
        O::BufFree => {
            modelbuf::game_writer_free(a);
            0
        }
        O::EventFindServer => {
            let sl = ee_won_logicshell_made_slot(obj, K_ROUTING_SERVER_LIST) as isize;
            let addr = ev_field(a, EF::Address);
            modelobj::shell_call(sl, EeWonModelCall::ServerListFind, addr, 0, 0)
        }
        O::EventAddressIs => {
            // SAFETY: `b` is a live `LobbyServer`, `ev_field` is a live `EeWonIpAddr*`
            let sa = modelobj::shell_get(b, EeWonModelField::ServerAddress) as *const EeWonIpAddr;
            let ea = ev_field(a, EF::Address) as *const EeWonIpAddr;
            if sa.is_null() || ea.is_null() {
                0
            } else {
                // SAFETY: both addresses are live
                isize::from(unsafe { ee_won_ipaddr_compare(sa, ea) } == 0)
            }
        }
        O::GameNameIsEvent => {
            let gn = lobbytext::units(model_text_data(a, EeWonModelField::GameName));
            let en = lobbytext::units(ev_field(b, EF::RoomName));
            isize::from(gn == en)
        }
        O::DialogNum => {
            if a != 3 {
                return 0;
            }
            let dlg = ee_won_logicshell_made_dialog(obj, K_ROUTING_ROOM) as isize;
            isize::from(dlg != 0 && compmem::parent(dlg) != 0)
        }
        O::RoomDialogEnd => {
            let wm = gamewin::ee_won_wm_default() as isize;
            let dlg = ee_won_logicshell_made_dialog(obj, K_ROUTING_ROOM) as isize;
            if wm != 0 {
                if let Some(w) = gamewin::made::wm_obj(wm) {
                    w.call(EeWonWmCall::EndDialog, -1, 0, dlg, 0);
                }
            }
            0
        }
        O::EvClientChanged => {
            broadcast_event(lobbyids::LobbyEvent_ClientChanged, EK::ClientChanged, &[c, a, b]);
            0
        }
        O::EvGroupChanged => {
            broadcast_event(lobbyids::LobbyEvent_GroupChanged, EK::GroupChanged, &[c, b, a]);
            0
        }
        O::EvFriendChanged => {
            broadcast_event(lobbyids::LobbyEvent_FriendChanged, EK::FriendChanged, &[b, a]);
            0
        }
        O::EvAnnounceFriend => {
            broadcast_event(lobbyids::LobbyEvent_AnnounceFriend, EK::AnnounceFriend, &[c, a, b, 0]);
            0
        }
        O::EvAnnounceClient => {
            let s = if b != 0 {
                model_text_data(b, EeWonModelField::GroupName)
            } else {
                guistrobj::ee_won_gstr_empty() as isize
            };
            let r = if c != 0 {
                model_text_data(c, EeWonModelField::GroupName)
            } else {
                guistrobj::ee_won_gstr_empty() as isize
            };
            broadcast_event(lobbyids::LobbyEvent_AnnounceClientLocation, EK::AnnounceClientLocation, &[a, s, r, d, 0]);
            0
        }
        O::EvGameChanged => {
            broadcast_event(lobbyids::LobbyEvent_GameChanged, EK::GameChanged, &[b, a]);
            0
        }
        O::EvInvitationRecv => {
            let name = model_text_data(a, EeWonModelField::GameName);
            // SAFETY: `a` is a live `LobbyGame`
            let gid = modelobj::shell_get(a, EeWonModelField::GameGroupId) as u16 as isize;
            let comment = rt_text_gstr(d, EE_WON_RTT_COMMENT);
            broadcast_event(
                lobbyids::LobbyEvent_GroupInvitation,
                EK::GroupInvitation,
                &[4, name, gid, b, isize::from(c != 0), 0, comment],
            );
            rc(false, comment);
            0
        }
        O::EvInvitationSent => {
            let name = model_text_data(a, EeWonModelField::GroupName);
            // SAFETY: `a` is a live `LobbyGroup`
            let gid = modelobj::shell_get(a, EeWonModelField::GroupId) as u16 as isize;
            broadcast_event(
                lobbyids::LobbyEvent_GroupInvitation,
                EK::GroupInvitation,
                &[4, name, gid, b, isize::from(c != 0), 1, gstr_ptr(d)],
            );
            0
        }
        O::EvJoinAttempt => {
            let comment = rt_text_gstr(b, EE_WON_RTT_COMMENT);
            broadcast_event(lobbyids::LobbyEvent_GroupJoinAttempt, EK::GroupJoinAttempt, &[6, a, comment]);
            rc(false, comment);
            0
        }
        O::EvRecvChat => {
            let text = rt_text_gstr(d, EE_WON_RTT_TEXT);
            broadcast_event(lobbyids::LobbyEvent_RecvChat, EK::RecvChat, &[c, e, a, (b as u16) as isize, text]);
            rc(false, text);
            0
        }
        O::EvAlertTimed => {
            let dur = rt_num(b, EE_WON_RTF_TIME) as u32 as isize;
            let text = rt_text_gstr(b, EE_WON_RTT_TEXT);
            broadcast_event(lobbyids::LobbyEvent_Alert, EK::Alert, &[4, a, dur, text]);
            rc(false, text);
            0
        }
        O::EvAlertPlain => {
            let text = rt_text_gstr(b, EE_WON_RTT_TEXT);
            broadcast_event(lobbyids::LobbyEvent_Alert, EK::Alert, &[4, a, 0, text]);
            rc(false, text);
            0
        }
        O::EvModeratedGroup => {
            let name = model_text_data(c, EeWonModelField::GroupName);
            let dur = rt_num(e, EE_WON_RTF_TIME) as u32 as isize;
            let comment = rt_text_gstr(e, EE_WON_RTT_COMMENT);
            broadcast_event(
                lobbyids::LobbyEvent_ClientModerated,
                EK::ClientModerated,
                &[a, b, name, d, dur, 1, comment],
            );
            rc(false, comment);
            0
        }
        O::EvModeratedServer => {
            let name = model_text_data(c, EeWonModelField::ServerName);
            let dur = rt_num(e, EE_WON_RTF_TIME) as u32 as isize;
            let comment = rt_text_gstr(e, EE_WON_RTT_COMMENT);
            broadcast_event(
                lobbyids::LobbyEvent_ClientModerated,
                EK::ClientModerated,
                &[a, b, name, d, dur, 1, comment],
            );
            rc(false, comment);
            0
        }
        O::EvLeftRoom => {
            broadcast_event(
                lobbyids::LobbyEvent_LeftRoom,
                EK::LeftRoom,
                &[a, isize::from(b != 0), isize::from(c != 0)],
            );
            0
        }
        O::EvSyncGameList => {
            let gl = ee_won_logicshell_made_slot(obj, K_ROUTING_GAME_LIST) as isize;
            broadcast_event(lobbyids::LobbyEvent_SyncGameList, EK::SyncGameList, &[gl]);
            0
        }
        O::EvJoinedRoom => {
            let sname = model_text_data(a, EeWonModelField::ServerName);
            let gname = model_text_data(b, EeWonModelField::GroupName);
            // SAFETY: `a` is `LobbyServer`, `b` is `LobbyGroup`
            let cid = modelobj::shell_get(a, EeWonModelField::ServerMyClientId) as u16 as isize;
            let clients = modelobj::shell_get(b, EeWonModelField::GroupClients);
            broadcast_event(lobbyids::LobbyEvent_JoinedRoom, EK::JoinedRoom, &[clients, sname, gname, cid, c]);
            0
        }
        O::EvServerChanged => {
            broadcast_event(lobbyids::LobbyEvent_ServerChanged, EK::ServerChanged, &[b, a]);
            0
        }
        O::EvSetChatInput => {
            let name = model_text_data(a, EeWonModelField::ClientName);
            broadcast_event(lobbyids::LobbyEvent_SetChatInput, EK::SetChatInput, &[2, name, b, 0]);
            0
        }
        O::EvNotCaptain => {
            let ev = lobbyevt::new_event(
                lobbyids::LobbyEvent_ChatCommandError,
                EK::ChatCommandError,
                &[resource::string_data(EeWonLobbyRes::RoutingLogic_NotCaptain_String as usize)],
            );
            ee_won_lobby_send_event_to(ev as *mut c_void, a as *mut c_void);
            0
        }
        O::StatusOpNew => {
            let sl = ee_won_logicshell_made_slot(obj, K_ROUTING_SERVER_LIST) as isize;
            let addr = modelobj::shell_call(sl, EeWonModelCall::ServerListAddressAt, a, 0, 0) as *const EeWonIpAddr;
            // SAFETY: `addr` is borrowed, `b` is `UDPManager*`
            let op_ptr =
                unsafe { ee_won_netmade_udp_sendrecvop(ee_won_userstatus_body(), addr, b as *mut c_void) } as isize;
            rc(true, op_ptr);
            op_ptr
        }
        O::DirUpdate => {
            let sl = ee_won_logicshell_made_slot(obj, K_ROUTING_SERVER_LIST);
            // SAFETY: `sl` is `LobbyServerList*`, `a` is `EeWonDirList*`
            unsafe { ee_won_lobby_dir_update(sl, a as *const EeWonDirList, None) };
            0
        }
        _ => 0,
    }
}

/// `ee_won_lobbycpp_call` in Rust (replaces `WONLobbyPrv.cpp::ee_won_lobbycpp_call` for `StagingLogic` and `LanLogic`).
///
/// # Safety
/// Arguments match `EeWonLobbyOp`'s FFI contract.
pub(crate) fn game_lobbycpp_host(
    logic: *mut c_void,
    op: EeWonLobbyOp,
    in_a: *mut c_void,
    in_b: *mut c_void,
    in_c: isize,
    in_d: isize,
) -> isize {
    use EeWonLobbyOp as O;
    let a = in_a as isize;
    let b = in_b as isize;
    match op {
        O::StSetMyClientFromNet => {
            let cl = ee_won_netdisp_call(None, EeWonNetDispCall::MyClient, 0, 0) as *mut c_void;
            ee_won_logicshell_made_set_slot(logic, K_STAGING_MY_CLIENT, cl);
            ee_won_logicshell_made_slot(logic, K_STAGING_MY_CLIENT) as isize
        }
        O::StSendJoinRequest => {
            let game = ee_won_logicshell_made_slot(logic, K_STAGING_GAME) as isize;
            let jb = modelbuf::game_call(game, EeWonModelBufCall::JoinRequest, 0, 0, 0);
            let (ptr, len) = ee_won_net::cppnet::buffer_bytes(jb as *mut c_void)
                .map_or((0, 0), |s| (s.as_ptr() as isize, s.len() as isize));
            let st = ee_won_logicshell_made_rust(logic) as *const EeWonStaging;
            ee_won_staging_call(st, EeWonStagingCall::SendToCaptain, jb as *mut c_void, null_mut(), ptr, len);
            rc(false, jb);
            0
        }
        O::StDialogGameHeld => {
            let dlg = ee_won_logicshell_made_dialog(logic, K_STAGING_CREATE_GAME);
            ee_won_lobbydlg_of(dlg).map_or(0, |d| d.call(EeWonLobbyDlgCall::GetGame, 0, 0, 0))
        }
        O::GameSetMyAddress => {
            let addr = ee_won_lobbyprv_my_address(in_c as i32);
            // SAFETY: `a` is a live `LobbyGame`, `addr` is owned and freed after copy
            unsafe {
                modelobj::shell_set(a, EeWonModelField::GameAddress, addr as isize);
                ee_won_ipaddr_free(addr);
            }
            0
        }
        O::StClientModerated => {
            let game = ee_won_logicshell_made_slot(logic, K_STAGING_GAME) as isize;
            let name = model_text_data(game, EeWonModelField::GameName);
            let empty = guistrobj::ee_won_gstr_empty() as isize;
            broadcast_event(
                lobbyids::LobbyEvent_ClientModerated,
                EK::ClientModerated,
                &[a, in_c, name, in_d >> 1, 0, isize::from((in_d & 1) != 0), empty],
            );
            0
        }
        O::GameJoinReplyHeld => modelbuf::game_call(a, EeWonModelBufCall::JoinReply, b, in_d, 0),
        O::StSendToClientBuf => {
            let (ptr, len) =
                ee_won_net::cppnet::buffer_bytes(in_a).map_or((0, 0), |s| (s.as_ptr() as isize, s.len() as isize));
            let st = ee_won_logicshell_made_rust(logic) as *const EeWonStaging;
            ee_won_staging_call(st, EeWonStagingCall::SendToClient, in_a, in_b, ptr, len);
            0
        }
        O::GameHandleJoinReply => modelbuf::game_call(a, EeWonModelBufCall::HandleJoinReply, b, 0, 0) as i16 as isize,
        O::GameHandleGameMessage => {
            if let Some(ee) = modelobj::shell_ee_ref(a) {
                let r = ee.call(EeWonEeGameCall::HandleGameMessageHook, (in_c as u8) as isize, b, in_d, 0);
                if r == isize::MIN {
                    return EeWonLobbyResult::Threw as isize;
                }
            }
            0
        }
        O::GameShowStatus => {
            let sd = modelbuf::game_call(a, EeWonModelBufCall::StatusString, (in_c as i16) as isize, 0, 0);
            let title = resource::string_slot(EeWonLobbyRes::GameStagingLogic_JoinGameErrorTitle_String as usize);
            ee_won_lobby_show_error(title as *const c_void, &sd as *const isize as *const c_void);
            rc(false, sd);
            0
        }
        O::GameDirectConnect => {
            let ev = lobbyevt::new_event(lobbyids::LobbyEvent_ChangeDirectConnect, EK::ChangeDirectConnect, &[1, a]);
            ee_won_lobby_dispatch_event(ev as *mut c_void);
            0
        }
        O::GameShowOptions => {
            ee_won_lobby_open_rust_popup(EeWonLobbyPopupKind::Game, a, 0, 0);
            0
        }
        O::PlayerReadFrom => isize::from(modelbuf::game_call(a, EeWonModelBufCall::PlayerReadFrom, b, 0, 0) != 0),
        O::WbufNew => modelbuf::game_writer_new(),
        O::WbufAppend => {
            // SAFETY: `a` is a live `GameWriteBuffer`, `in_c` points to `in_d` bytes
            unsafe { ee_won_writer_append(modelbuf::writer(a), in_c as *const u8, in_d as _) };
            0
        }
        O::ClientWritePlayer => {
            // SAFETY: `a` is a live `LobbyClient`
            let pl = modelobj::shell_get(a, EeWonModelField::ClientPlayer);
            modelbuf::game_call(pl, EeWonModelBufCall::PlayerWriteTo, b, 0, 0);
            0
        }
        O::StBroadcastWbuf => {
            let bb = modelbuf::game_writer_take(a);
            let (ptr, len) =
                ee_won_net::cppnet::buffer_bytes(bb).map_or((0, 0), |s| (s.as_ptr() as isize, s.len() as isize));
            let st = ee_won_logicshell_made_rust(logic) as *const EeWonStaging;
            ee_won_staging_call(st, EeWonStagingCall::BroadcastToGame, bb, null_mut(), ptr, len);
            rc(false, bb as isize);
            0
        }
        O::WbufFree => {
            modelbuf::game_writer_free(a);
            0
        }
        O::ClientChanged => {
            broadcast_event(lobbyids::LobbyEvent_PlayerChanged, EK::PlayerChanged, &[in_c, a]);
            0
        }
        O::ClientTeamChanged => {
            broadcast_event(lobbyids::LobbyEvent_PlayerTeamChanged, EK::PlayerTeamChanged, &[in_c, a]);
            0
        }
        O::BufSkip => {
            let r = modelbuf::reader(b);
            r.pos = r.pos.wrapping_add(in_c as _);
            0
        }
        O::HandleBytes => {
            let mut rb = EeWonReadBuffer { data: null(), length: 0, pos: 0 };
            // SAFETY: `in_c` points to `in_d` bytes
            unsafe { ee_won_reader_set(&mut rb, in_c as *const u8, in_d as _) };
            let st = ee_won_logicshell_made_rust(logic) as *const EeWonStaging;
            let data_ptr = rb.data.wrapping_add(rb.pos as usize) as isize;
            let rem = rb.length.saturating_sub(rb.pos) as isize;
            ee_won_staging_call(
                st,
                EeWonStagingCall::HandleMessage,
                &mut rb as *mut EeWonReadBuffer as *mut c_void,
                in_b,
                data_ptr,
                rem,
            );
            0
        }
        O::NetSendToCaptain => {
            let (msg, hold) = lobby_host_message(in_a, in_c, in_d);
            ee_won_netdisp_call(None, EeWonNetDispCall::SendToCaptain, msg as isize, 0);
            if !hold.is_null() {
                rc(false, hold as isize);
            }
            0
        }
        O::NetBroadcastToGame => {
            let (msg, hold) = lobby_host_message(in_a, in_c, in_d);
            ee_won_netdisp_call(None, EeWonNetDispCall::BroadcastToGame, msg as isize, 0);
            if !hold.is_null() {
                rc(false, hold as isize);
            }
            0
        }
        O::NetSendToClient => {
            let (msg, hold) = lobby_host_message(in_a, in_c, in_d);
            ee_won_netdisp_call(None, EeWonNetDispCall::SendToClient, b, msg as isize);
            if !hold.is_null() {
                rc(false, hold as isize);
            }
            0
        }
        O::BroadcastLobbyEvent => {
            ee_won_lobby_broadcast_lobby_event(in_c as i32, true);
            0
        }
        O::PlaySound => {
            ee_won_lobby_play_sound(resource::sound(in_c as usize) as *mut c_void);
            0
        }
        O::GameScreenType => ee_won_lobby_game_screen_type() as isize,
        O::ShowLoginScreen => {
            ee_won_lobby_show_login_screen();
            0
        }
        O::Exit => {
            ee_won_lobby_exit(in_c as i32);
            0
        }
        O::Now => SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs() as isize),
        O::LanGamePasswordIs => {
            let given = u16_slice_to_u32(in_c, in_d);
            let pw = lobbytext::units(model_text_data(a, EeWonModelField::GamePassword));
            isize::from(given == pw)
        }
        O::LanClientSetName => {
            let units = u16_slice_to_u32(in_c, in_d);
            let gstr = guistrobj::gstr_from_units(&units) as isize;
            rc(true, gstr);
            // SAFETY: `a` is a live `LobbyClient`
            modelobj::shell_set(a, EeWonModelField::ClientName, gstr);
            rc(false, gstr);
            0
        }
        O::LanClientChanged => {
            broadcast_event(lobbyids::LobbyEvent_ClientChanged, EK::ClientChanged, &[in_c, a, 8]);
            0
        }
        O::LanClientSocketSend => {
            let (msg, hold) = lobby_host_message(in_a, in_c, in_d);
            let sock = modelobj::shell_extra(b);
            let q = ee_won_net::cppcore::object_of(sock, EeWonCoreObject::Queue) as *const EeWonQueueSocket;
            // SAFETY: `q` is a live `EeWonQueueSocket*`
            unsafe {
                let send_op = ee_won_netmade_socketop(EeWonCoreSocketOp::SendMsg, null_mut(), msg, null(), 0);
                ee_won_queuesocket_queue_op(q, send_op, -1);
            }
            if !hold.is_null() {
                rc(false, hold as isize);
            }
            0
        }
        O::LanRecvChat => {
            let units = u16_slice_to_u32(in_c, in_d & 0xffff_ffff);
            let gstr = guistrobj::gstr_from_units(&units) as isize;
            rc(true, gstr);
            let flags = ((in_d as usize) >> 32) as u32 as isize;
            broadcast_event(lobbyids::LobbyEvent_RecvChat, EK::RecvChat, &[a, b, 8, flags, gstr]);
            rc(false, gstr);
            0
        }
        O::LanStagingBytes => {
            ee_won_lobby_staging_bytes(in_c as *const c_void, in_d as usize, in_b);
            0
        }
        O::SetClientIgnored => {
            ee_won_lobby_set_client_ignored(in_a, in_c != 0, in_d as u32);
            0
        }
        O::LanSetChatInput => {
            let name = model_text_data(a, EeWonModelField::ClientName);
            broadcast_event(lobbyids::LobbyEvent_SetChatInput, EK::SetChatInput, &[2, name, in_c, 0]);
            0
        }
        O::LanChatCommandError => {
            let ev = lobbyevt::new_event(
                lobbyids::LobbyEvent_ChatCommandError,
                EK::ChatCommandError,
                &[resource::string_data(EeWonLobbyRes::RoutingLogic_InvalidCommand_String as usize)],
            );
            ee_won_lobby_send_event_to(ev as *mut c_void, in_a);
            0
        }
        O::ShowLanScreen => {
            ee_won_lobby_show_lan_screen();
            0
        }
        O::LanNameTake => {
            let units = persist_text_units(EeWonPersistCall::Text, EeWonPrefsText::LanName as i64);
            let bytes = utf16le_from_u32(&units);
            // SAFETY: `in_b` is the sink
            unsafe { ee_won_lobby_sink(in_b, bytes.as_ptr(), bytes.len()) };
            0
        }
        O::LanSyncGameList => {
            broadcast_event(lobbyids::LobbyEvent_SyncGameList, EK::SyncGameList, &[a]);
            0
        }
        O::LanGameChanged => {
            broadcast_event(lobbyids::LobbyEvent_GameChanged, EK::GameChanged, &[in_c, a]);
            0
        }
        O::LanJoinedRoom => {
            let name = model_text_data(a, EeWonModelField::GameName);
            // SAFETY: `a` is a live `LobbyGame`
            let clients = modelobj::shell_get(a, EeWonModelField::GameClients);
            let empty = guistrobj::ee_won_gstr_empty() as isize;
            broadcast_event(
                lobbyids::LobbyEvent_JoinedRoom,
                EK::JoinedRoom,
                &[clients, empty, name, (in_c as u16) as isize, 10],
            );
            0
        }
        O::LanDirectAddressAt => {
            let src = persist_call(EeWonPersistCall::DirectAddrAt, in_c as i64, 0) as *const EeWonIpAddr;
            if !src.is_null() {
                // SAFETY: `in_a` is a live `EeWonIpAddr*`, `src` is borrowed
                unsafe { ee_won_ipaddr_assign(in_a as *mut EeWonIpAddr, src) };
            } else {
                let empty = ee_won_ipaddr_new();
                // SAFETY: `in_a` and `empty` are live `EeWonIpAddr*`
                unsafe {
                    ee_won_ipaddr_assign(in_a as *mut EeWonIpAddr, empty);
                    ee_won_ipaddr_free(empty);
                }
            }
            0
        }
        O::LanDirectNameAt => {
            let units = persist_text_units(EeWonPersistCall::DirectNameAt, in_c as i64);
            let gstr = guistrobj::gstr_from_units(&units) as isize;
            rc(true, gstr);
            // SAFETY: `a` is a live `LobbyGame`
            modelobj::shell_set(a, EeWonModelField::GameName, gstr);
            rc(false, gstr);
            0
        }
        O::LanRemoveSavedDirect => {
            // SAFETY: `a` is a live `LobbyGame`
            let addr = modelobj::shell_get(a, EeWonModelField::GameAddress);
            persist_call(EeWonPersistCall::RemoveDirect, addr as i64, 0);
            0
        }
        O::LanGameReadSummary => {
            let mut rb = EeWonReadBuffer { data: null(), length: 0, pos: 0 };
            // SAFETY: `in_c` points to `in_d` bytes
            unsafe { ee_won_reader_set(&mut rb, in_c as *const u8, in_d as _) };
            isize::from(
                modelbuf::game_call(b, EeWonModelBufCall::ReadSummary, &mut rb as *mut EeWonReadBuffer as isize, 0, 0)
                    != 0,
            )
        }
        O::LanClientOptions => {
            ee_won_lobby_open_rust_popup(EeWonLobbyPopupKind::Client, a, b, in_c);
            0
        }
        O::AuthGet => ee_won_lobby_auth_context() as isize,
        O::AuthSetAutoRefresh => {
            let core = made_auth_core(in_a);
            if !core.is_null() {
                // SAFETY: `core` is a live auth context
                unsafe { ee_won_authctx_set_do_auto_refresh(core, in_c != 0) };
            }
            0
        }
        O::AuthIsExpired => {
            let core = made_auth_core(in_a);
            if core.is_null() {
                0
            } else {
                // SAFETY: `core` is a live auth context
                isize::from(unsafe { ee_won_authctx_is_expired(core, in_c as i64) })
            }
        }
        O::AuthClearUserName => {
            let core = made_auth_core(in_a);
            if !core.is_null() {
                // SAFETY: `core` is a live auth context
                unsafe {
                    ee_won_auth_login_set_wide(
                        ee_won_authctx_login(core),
                        EE_WON_AUTH_LOGIN_NAME,
                        null(),
                        EE_WON_GSTR_WCHAR as u32,
                        0,
                        null(),
                        0,
                        0,
                    );
                }
            }
            0
        }
        O::AuthClearPassword => {
            let core = made_auth_core(in_a);
            if !core.is_null() {
                // SAFETY: `core` is a live auth context
                unsafe {
                    ee_won_auth_login_set_wide(
                        ee_won_authctx_login(core),
                        EE_WON_AUTH_LOGIN_PASSWORD,
                        null(),
                        EE_WON_GSTR_WCHAR as u32,
                        0,
                        null(),
                        0,
                        0,
                    );
                }
            }
            0
        }
        O::AuthCommunity => {
            let core = made_auth_core(in_a);
            if core.is_null() {
                0
            } else {
                // SAFETY: `core` is a live auth context
                unsafe { ee_won_authctx_peer_num(core, EE_WON_AUTHOBJ_FIRST_COMMUNITY) as u32 as isize }
            }
        }
        O::CdKeyValid => isize::from(ee_won_lobby_is_cdkey_valid()),
        O::PlayWhisperSound => {
            ee_won_lobby_play_sound(
                resource::sound(EeWonLobbyRes::LobbyGlobal_WhisperRecv_Sound as usize) as *mut c_void
            );
            0
        }
        O::LanSetBroadcastPortTo => {
            let stored = (in_c as u16).wrapping_sub(lobbyconf::test_port_offset());
            persist_call(EeWonPersistCall::ChangeLanBroadcastPort, i64::from(stored), 0);
            0
        }
        O::ErrorDialogRow => {
            ee_won_lobby_do_error_dialog(resource::string_slot(in_c as usize) as *const c_void, in_d as i32);
            0
        }
        O::LanBroadcastAddrAssign => {
            let port = (persist_call(EeWonPersistCall::LanBroadcastPort, 0, 0) as u16)
                .wrapping_add(lobbyconf::test_port_offset());
            let ip = ee_won_ipaddr_new();
            // SAFETY: `ip` and `in_a` are live `EeWonIpAddr*`
            unsafe {
                ee_won_ipaddr_set_host_order(ip, u32::MAX, port);
                ee_won_ipaddr_assign(in_a as *mut EeWonIpAddr, ip);
                ee_won_ipaddr_free(ip);
            }
            0
        }
        O::LanBindBroadcast => {
            let port = (persist_call(EeWonPersistCall::LanBroadcastPort, 0, 0) as u16)
                .wrapping_add(lobbyconf::test_port_offset());
            // SAFETY: `in_a` is a live socket
            unsafe { ee_won_netmade_bind_local(in_a, port, true) as isize }
        }
        O::LanNewPeerAuthConnect => {
            // SAFETY: `a` is a live `LobbyGame`
            let addr = modelobj::shell_get(a, EeWonModelField::GameAddress) as *const EeWonIpAddr;
            // SAFETY: `addr` is live, `in_c` is `AuthContext*`, `in_b` is socket
            let op_ptr = unsafe {
                let six = ee_won_ipaddr_six(addr) as *const u8;
                let host = ee_won_hostop_peerauth(six, true);
                ee_won_netmade_host_op_init(
                    host,
                    EeWonHostInit::PeerAuth,
                    in_c as *mut c_void,
                    in_b,
                    AUTH_TYPE_PERSISTENT,
                )
            } as isize;
            rc(true, op_ptr);
            op_ptr
        }
        O::LanNewConnect => {
            // SAFETY: `a` is a live `LobbyGame`
            let addr = modelobj::shell_get(a, EeWonModelField::GameAddress) as *const EeWonIpAddr;
            // SAFETY: `in_b` is socket, `addr` is live
            let op_ptr =
                unsafe { ee_won_netmade_socketop(EeWonCoreSocketOp::Connect, in_b, null_mut(), addr, 0) } as isize;
            rc(true, op_ptr);
            op_ptr
        }
        _ => 0,
    }
}
