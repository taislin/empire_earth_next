//! Game-side logic hosts in Rust (R6 WON round 57): replaces `InitHost`, `AccountHost`, `PingLogicHost`,
//! `RoutingHost`, `ee_won_lobbycpp_call` (`StagingLogic` / `LanLogic`), and `EELobbyGameHost` in `WONLobbyPrv.cpp`.

use std::ffi::{c_void, CString};
use std::ptr::{null, null_mut};
use std::time::{SystemTime, UNIX_EPOCH};

use crate::account_data::with_fields;
use crate::dirread::ee_won_lobby_dir_update;
use crate::eegame::{EeWonEeGameCall, EeWonEeGameOp};
use crate::flow::save_tou;
use crate::gameprv::{
    self, ee_won_lobby_auth_context, ee_won_lobby_bind_udp_port, ee_won_lobby_exit, ee_won_lobby_game_screen_type,
    ee_won_lobby_is_cdkey_valid, ee_won_lobby_on_internet_screen, ee_won_lobby_play_sound, ee_won_lobby_reset_room_dir,
    ee_won_lobby_set_client_ignored, ee_won_lobby_show_internet_screen, ee_won_lobby_show_lan_screen,
    ee_won_lobby_show_login_page, ee_won_lobby_show_login_screen, ee_won_lobby_staging_bytes, show_lobby_error,
};
use crate::hostops::rc;
use crate::lobbyconf::{self, EeWonLobbyConfNum};
use crate::lobbyhost::{ee_won_lobby_sink, EeWonLobbyOp, EeWonLobbyResult};
use crate::lobbyprv::{self, ee_won_lobbyprv_my_address, ee_won_lobbyprv_tou_newer};
use crate::lobbytext;
use crate::logics::{ee_won_pingop_body, EeWonLogicOp};
use crate::logicshell::{
    ee_won_logicshell_made_killed, ee_won_logicshell_made_rust, ee_won_logicshell_made_set_slot,
    ee_won_logicshell_made_set_text, ee_won_logicshell_made_slot, promotion_link,
};
use crate::modelbuf::{self, EeWonModelBufCall};
use crate::modelobj::{self, EeWonModelCall, EeWonModelField, ModelText as MT};
use crate::netdisp::{ee_won_netdisp_call, EeWonNetDispCall};
use crate::persistobj::{self, ee_won_persist_user_number, ee_won_persist_user_set_tou, EeWonPersistCall};
use crate::prefsobj::{EeWonPrefsFlag, EeWonPrefsText};
use crate::resource::{self, EeWonLobbyRes};
use crate::routelogic::EeWonRouteLogicOp;
use crate::stagingobj::{ee_won_staging_call, EeWonStaging, EeWonStagingCall};
use crate::text_handle::{self, EE_WON_GSTR_WCHAR};
use ee_won_core::text::WonText;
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
    ee_won_ipaddr_assign, ee_won_ipaddr_free, ee_won_ipaddr_new, ee_won_ipaddr_set_host_order,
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
    ee_won_routeop_data, ee_won_routeop_set_text_wide, EeWonRouteOp, EE_WON_RTT_COMMENT, EE_WON_RTT_TEXT,
};
use ee_won_net::udpmgr::{ee_won_udpmanager_send, EeWonUdpManager};
use ee_won_net::udpops::{ee_won_udprecvop_address, EeWonUdpRecvOp};
use ee_won_net::userstatus::ee_won_userstatus_body;
use ee_won_net::wonfile::{ee_won_file_free, ee_won_file_new, ee_won_file_op, EE_WON_FILE_MODIFY_TIME};

const AUTH_TYPE_SESSION: i32 = 1;
const AUTH_TYPE_PERSISTENT: i32 = 2;
const K_INIT_FIREWALL_SOCKET: i32 = 2;
const K_ROUTING_SERVER_LIST: i32 = 0;
const K_STAGING_GAME: i32 = 0;
const K_STAGING_MY_CLIENT: i32 = 1;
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

/// Keep the displayed text alive after routing releases its temporary string.
fn chat_notice(text: isize) {
    if text == 0 {
        return;
    }
    if let Some(logic) = lobbyprv::dialog_logic() {
        let message = crate::lanview::LobbyDialog::message(0, text);
        logic.begin_notice(message, false, Box::new(|| {}));
    }
}

fn wide_units(bytes: &[u8]) -> Vec<u32> {
    if bytes.is_empty() {
        return Vec::new();
    }
    if EE_WON_GSTR_WCHAR == 2 {
        bytes.as_chunks::<2>().0.iter().map(|&c| u32::from(u16::from_ne_bytes(c))).collect()
    } else {
        bytes.as_chunks::<4>().0.iter().map(|&c| u32::from_ne_bytes(c)).collect()
    }
}

fn gstr_ptr(gstring_ptr: isize) -> isize {
    if gstring_ptr != 0 {
        // SAFETY: `gstring_ptr` is a live `GUIString*` (one `TextHandle*` pointer)
        unsafe { *(gstring_ptr as *const isize) }
    } else {
        text_handle::ee_won_gstr_empty() as isize
    }
}

fn rt_op(op: isize) -> *mut EeWonRouteOp {
    ee_won_net::cppcore::object_of(op as *mut c_void, EeWonCoreObject::RouteOp) as *mut EeWonRouteOp
}

enum RoutingText {
    Message,
    Comment,
}

impl RoutingText {
    fn read<T>(self, handle: isize, decode: impl FnOnce(&[u16]) -> T) -> T {
        let field = match self {
            Self::Message => EE_WON_RTT_TEXT,
            Self::Comment => EE_WON_RTT_COMMENT,
        };
        // SAFETY: the event holds its routing op through this synchronous read.
        // A missing route object yields the same empty text as the old sink.
        let route = unsafe { rt_op(handle).as_ref() };
        decode(route.map_or(&[], |r| r.0.text(field)))
    }

    fn string(self, handle: isize) -> String {
        self.read(handle, String::from_utf16_lossy)
    }
}

fn invitation_text(
    strings: &crate::lobbystrings::LobbyStrings,
    received: bool,
    invited: bool,
    name: &str,
    game: &str,
    comment: &str,
) -> String {
    let key = match (received, invited) {
        (true, true) => "SomeoneInvitesYou",
        (true, false) => "SomeoneUninvitesYou",
        (false, true) => "YouInviteSomeone",
        (false, false) => "YouUninviteSomeone",
    };
    let template = (!comment.is_empty())
        .then(|| strings.get("ChatCtrl", &format!("{key}Expl")))
        .flatten()
        .or_else(|| strings.get("ChatCtrl", key))
        .unwrap_or(key);
    crate::lobbystrings::chat_line(template, [name, game, ""], [game, comment])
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
    _b: isize,
    _c: isize,
    _d: isize,
) -> isize {
    use EeWonEeGameOp as Op;
    match op {
        Op::ReadByte => modelbuf::read_le(a, 1).map_or(isize::MIN, |v| (v as u8) as isize),
        Op::ReadShort => modelbuf::read_le(a, 2).map_or(isize::MIN, |v| (v as i16) as isize),
        Op::ReadBool => modelbuf::read_le(a, 1).map_or(isize::MIN, |v| isize::from((v as u8) != 0)),
        Op::ReadLong => modelbuf::read_le(a, 4).map_or(isize::MIN, |v| (v as i32) as isize),
        Op::ReadWString => modelbuf::read_wstring(a).map_or(isize::MIN, |t| lobbytext::new_units(t.units())),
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
pub(crate) fn game_init_host(obj: *mut c_void, op: EeWonLogicOp, a: isize, b: isize, c: isize, _d: isize) -> isize {
    use EeWonLogicOp as O;
    match op {
        O::Exit => {
            ee_won_lobby_exit(a as i32);
            0
        }
        O::Root => isize::from(gameprv::has_prv()),
        O::InitStatusText | O::InitStatusRes | O::InitStatusEmpty => {
            let detail = match op {
                O::InitStatusText => gstr_ptr(b),
                O::InitStatusRes => resource::string_data(c as usize),
                _ => 0,
            };
            gameprv::set_init_detail(lobbytext::won_text(detail).to_string());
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
            gameprv::set_login_enabled(b != 0);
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
        O::PromotionImage => {
            let path = gameprv::host_bytes(a, EE_WON_HTTPGET_LOCAL_PATH, 0);
            let image = std::str::from_utf8(&path).ok().filter(|path| !path.is_empty());
            gameprv::set_promotion(
                image.map(|path| crate::lanview::Promotion { image: path.into(), link: promotion_link(obj) }),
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
        O::BroadcastNoPromotion => {
            gameprv::set_promotion(None);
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
            let Some((password, email)) = with_fields(c, |v| (v.new_password.clone(), v.email.clone())) else {
                return 0;
            };
            let pw_units = password.units();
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
            let Some((name, pw, email, nl, month, day, year)) = with_fields(b, |v| {
                (v.username.clone(), v.password.clone(), v.email.clone(), v.newsletter, v.month, v.day, v.year)
            }) else {
                return 0;
            };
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
            gameprv::receive_account_profile(lobbytext::won_text(email_gstr).to_string(), nl);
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
        #[cfg(test)]
        O::RootWindow | O::KeyMod => 0,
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
                let Some(bytes) = with_fields(b, |v| utf16le_from_u32(&wide_units(&v.username))) else { return 0 };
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
                let Some(bytes) = with_fields(b, |v| utf16le_from_u32(&wide_units(&v.password))) else { return 0 };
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
        O::LastInputTick => crate::lobbyqueue::last_input() as isize,
        O::OnInternetScreen => isize::from(ee_won_lobby_on_internet_screen()),
        O::Sound => {
            ee_won_lobby_play_sound(a as usize);
            0
        }
        O::ErrorDialog => {
            show_lobby_error(a as usize, b as i32);
            0
        }
        O::AuthContext => ee_won_lobby_auth_context() as isize,
        O::Lobby => {
            // ShowLobbyTab (4) follows leaving a game. Clearing staging already
            // uncovers the Internet lobby, which has no toolkit tab selection.
            if a == 8 {
                ee_won_lobby_show_internet_screen();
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
            if !gameprv::has_prv() || lobbyconf::current_num(EeWonLobbyConfNum::CdKeyCheck) == 0 {
                return 0;
            }
            // SAFETY: `a` is a live `LobbyClient`
            let cur = modelobj::shell_get(a, EeWonModelField::ClientBlocked) != 0;
            if cur == (b != 0) {
                return 0;
            }
            // SAFETY: `a` is a live `LobbyClient`
            modelobj::shell_set(a, EeWonModelField::ClientBlocked, isize::from(b != 0));
            0
        }
        O::SetIgnored => {
            ee_won_lobby_set_client_ignored(a as *mut c_void, b != 0);
            0
        }
        O::SetLastRoom => {
            let srv = modelobj::text(a, MT::ServerName);
            let grp = modelobj::text(b, MT::GroupName);
            persist_call2(EeWonPersistCall::SetLastRoom, srv.units(), grp.units());
            0
        }
        O::ServerNum => {
            let srv = modelobj::text(a, MT::ServerName);
            let last = persist_text_units(EeWonPersistCall::Text, EeWonPrefsText::LastServerName as i64);
            isize::from(srv.units() == last.as_slice())
        }
        O::GroupNum => {
            let grp = modelobj::text(a, MT::GroupName);
            if b == 7 {
                grp.len() as isize
            } else {
                let last = persist_text_units(EeWonPersistCall::Text, EeWonPrefsText::LastRoomName as i64);
                isize::from(grp.units() == last.as_slice())
            }
        }
        O::AddFriendOfClient => {
            let name = modelobj::text(a, MT::ClientName);
            // SAFETY: `a` is a live `LobbyClient`
            let uid = modelobj::shell_get(a, EeWonModelField::ClientWonUserId) as u32;
            persist_call1(EeWonPersistCall::AddFriend, name.units(), i64::from(uid))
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
        O::EvRecvChat => {
            if let Some(route) = crate::logicshell::made_route(obj) {
                let name = |client| modelobj::text(client, MT::ClientName).to_string();
                route.record_chat(a, b as u16, c, (e != 0).then_some(e), RoutingText::Message.string(d), name);
            }
            0
        }
        O::EvJoinAttempt => {
            if let Some(route) = crate::logicshell::made_route(obj) {
                route.request_join(a, modelobj::text(a, MT::ClientName).to_string(), RoutingText::Comment.string(b));
            }
            0
        }
        O::EvInvitationRecv | O::EvInvitationSent => {
            if let Some(route) = crate::logicshell::made_route(obj) {
                let received = op == O::EvInvitationRecv;
                let (game, comment) = if received {
                    (modelobj::text(a, MT::GameName).to_string(), RoutingText::Comment.string(d))
                } else {
                    let comment = crate::lobbytext::units(crate::lobbytext::of(d))
                        .into_iter()
                        .filter_map(char::from_u32)
                        .collect();
                    (String::new(), comment)
                };
                let name = modelobj::text(b, MT::ClientName).to_string();
                route.invitation_notice(invitation_text(
                    crate::lobbystrings::strings(),
                    received,
                    c != 0,
                    &name,
                    &game,
                    &comment,
                ));
            }
            0
        }
        O::EvAlertPlain | O::EvAlertTimed => {
            let text = RoutingText::Message.read(b, |units| {
                let wide: Vec<u32> = units.iter().copied().map(u32::from).collect();
                text_handle::gstr_from_units(&wide) as isize
            });
            chat_notice(text);
            rc(false, text);
            0
        }
        O::EvNotCaptain => {
            chat_notice(resource::string_data(EeWonLobbyRes::RoutingLogic_NotCaptain_String as usize));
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
        O::GameSetMyAddress => {
            let addr = ee_won_lobbyprv_my_address(in_c as i32);
            // SAFETY: `a` is a live `LobbyGame`, `addr` is owned and freed after copy
            unsafe {
                modelobj::shell_set(a, EeWonModelField::GameAddress, addr as isize);
                ee_won_ipaddr_free(addr);
            }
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
            if let Some(logic) = crate::lobbyprv::dialog_logic() {
                let title = resource::string_data(EeWonLobbyRes::GameStagingLogic_JoinGameErrorTitle_String as usize);
                logic.begin_notice(crate::lanview::LobbyDialog::message(title, sd), true, Box::new(|| {}));
            }
            rc(false, sd);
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
        O::PlaySound => {
            ee_won_lobby_play_sound(in_c as usize);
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
            let pw = modelobj::text(a, MT::GamePassword);
            isize::from(given.as_slice() == pw.units())
        }
        O::LanClientSetName => {
            let units = u16_slice_to_u32(in_c, in_d);
            modelobj::set_text(a, MT::ClientName, WonText::from_units(&units));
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
        O::LanStagingBytes => {
            ee_won_lobby_staging_bytes(in_c as *const c_void, in_d as usize, in_b);
            0
        }
        O::SetClientIgnored => {
            ee_won_lobby_set_client_ignored(in_a, in_c != 0);
            0
        }
        O::LanChatCommandError => {
            chat_notice(resource::string_data(EeWonLobbyRes::RoutingLogic_InvalidCommand_String as usize));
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
            modelobj::set_text(a, MT::GameName, WonText::from_units(&units));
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
            ee_won_lobby_play_sound(EeWonLobbyRes::LobbyGlobal_WhisperRecv_Sound as usize);
            0
        }
        O::LanSetBroadcastPortTo => {
            let stored = (in_c as u16).wrapping_sub(lobbyconf::test_port_offset());
            persist_call(EeWonPersistCall::ChangeLanBroadcastPort, i64::from(stored), 0);
            0
        }
        O::ErrorDialogRow => {
            show_lobby_error(in_c as usize, in_d as i32);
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

#[test]
fn invitations_use_the_installed_chat_wording_and_keep_names_and_comments_literal() {
    let mut strings = crate::lobbystrings::LobbyStrings::default();
    strings.parse(include_str!("../../../src/Empire Earth/Language/WONLobby/en/_LobbyResource.cfg"));
    for (received, invited, expected) in [
        (true, true, "Ada invites you to join Match."),
        (true, false, "Ada uninvites you from Match."),
        (false, true, "You invite Ada to join your game."),
        (false, false, "You uninvite Ada from your game."),
    ] {
        assert_eq!(invitation_text(&strings, received, invited, "Ada", "Match", ""), expected);
        assert_eq!(
            invitation_text(&strings, received, invited, "Ada", "Match", "<s1> 🌍"),
            format!("{expected} (<s1> 🌍)")
        );
    }
    assert_eq!(invitation_text(&strings, true, true, "<l2>", "<s2>", "ok"), "<l2> invites you to join <s2>. (ok)");
}
