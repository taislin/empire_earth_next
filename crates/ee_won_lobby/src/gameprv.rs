//! The game's `WONLobbyPrv` singleton, lifecycle globals (`gLobbyData`, `gLobbyInitError`,
//! `gLobbyInitFailed`) and all `Lobby*` free functions over them in Rust (R6 WON round 56).
//!
//! Replaces `WONLobbyPrv`'s C++ class, `PrvHost` (~70 cases), `ErrorScreenHost`, `RunHost`, `NetHost`, and the
//! `gLobbyData` free functions in `WONLobbyPrv.cpp`. Never holds `STATE`'s lock across a callback.

use std::ffi::c_void;
use std::ptr::{null, null_mut};
use std::sync::Mutex;

use crate::chatobj;
use crate::dlglogic::ee_won_dlglogic_new;
use crate::hostops::rc;
use crate::lanobj::{EeWonLanCall, LanRef};
use crate::lobby_data::set_resource_folder;
use crate::lobbyconf::{self, EeWonLobbyConfNum};
use crate::lobbyprv::{
    self, ee_won_lobbyprv_call, ee_won_lobbyprv_drop, ee_won_lobbyprv_get, ee_won_lobbyprv_set, EeWonLobbyPrvCall,
    EeWonLobbyPrvField, EeWonLobbyPrvOp, EE_WON_LOBBY_THROWN,
};
use crate::logicmgr::{ee_won_logicmgr_call, ee_won_logicmgr_free, ee_won_logicmgr_new, EeWonLogicMgrCall};
use crate::logics::{EeWonLogicCall, EeWonLogicKind, LogicRef};
use crate::logicshell::{self, EeWonLogicShellKind, EeWonLogicShellV};
use crate::modelobj::{self, EeWonModelField, EeWonModelKind};
use crate::persistobj::{self, EeWonPersistCall};
use crate::resource::{self, EeWonLobbyRes};
use crate::routelogic::RouteLogicRef;
use crate::stagingobj::{ee_won_staging_call, ee_won_staging_new_model, EeWonStaging, EeWonStagingCall};
use crate::text_handle::{self, TextHandle};
use ee_won_core::game::is_game as is_real_game;
use ee_won_core::sound::SoundCall;
use ee_won_net::authcpp::{ee_won_authctx_made_new, made_auth_core};
use ee_won_net::authlogin::{ee_won_auth_login_set_wide, EE_WON_AUTH_LOGIN_CDKEY, EE_WON_AUTH_LOGIN_SET_COMMUNITY};
use ee_won_net::authobj::{ee_won_authctx_kill, ee_won_authctx_login, ee_won_authctx_set_server_context};
use ee_won_net::cdkeystore::{
    ee_won_cdkey_obj_bytes, ee_won_cdkey_obj_call, ee_won_cdkey_obj_free, ee_won_cdkey_obj_new, EeWonCdKeyCall,
    EeWonCdKeyObj,
};
use ee_won_net::cfgobject::ee_won_cfgo_parse_top_level;
use ee_won_net::cfgparser::{
    ee_won_cfgp_abort_reason, ee_won_cfgp_free, ee_won_cfgp_new, ee_won_cfgp_open_file, ee_won_cfgp_set_field,
    EeWonCfgParser, EeWonCfgpField,
};
use ee_won_net::netmade::ee_won_netmade_udp_manager;
use ee_won_net::servctx::ee_won_ctx_make;
use ee_won_net::udpmgr::{ee_won_udpmanager_bind_lobby, ee_won_udpmanager_close, EeWonUdpManager};

/// The lobby's private state (`WONLobbyPrv`), owned in Rust.
struct GamePrv {
    persistent_data: usize,
    config: usize,
    login_enabled: bool,
    init_detail: String,
    motd: String,
    return_after_game: bool,
    init_error: usize,
    // 0: Account, 1: Dialog, 2: Init, 3: Routing, 4: Staging, 5: Lan, 6: Ping
    logics: [usize; 7],
    logic_mgr: usize,
    udp_manager: usize,
    // 0: Account, 1: Auth, 2: Dir, 3: RoomDir, 4: Firewall, 5: Patch
    servers: [usize; 6],
    auth_context: usize,
    cd_key: usize,
    screen: Screen,
    promotion: Option<std::sync::Arc<crate::lanview::Promotion>>,
    browser: crate::lanview::LanBrowser,
    login_page: LoginPage,
    login_help: std::sync::Arc<str>,
    profile: crate::lanview::AccountProfile,
    login_community: Vec<u16>,
    sys_tou_path: Vec<u8>,
    game_tou_path: Vec<u8>,
    chat_parser: usize,
    cur_game_type: i32,
    // Init() temporary locals
    tmp_parser: usize,
}

struct Globals {
    prv: Option<Box<GamePrv>>,
    init_error: Option<String>,
}

static GLOBALS: Mutex<Globals> = Mutex::new(Globals { prv: None, init_error: None });

fn lock() -> std::sync::MutexGuard<'static, Globals> {
    GLOBALS.lock().unwrap_or_else(|e| e.into_inner())
}

fn rc_assign(slot: &mut usize, new_val: usize) -> usize {
    let old = *slot;
    if old == new_val {
        return 0;
    }
    if new_val != 0 {
        rc(true, new_val as isize);
    }
    *slot = new_val;
    old
}

fn rc_drop_val(v: usize) {
    if v != 0 {
        rc(false, v as isize);
    }
}

fn gstr_empty_held() -> usize {
    let e = text_handle::ee_won_gstr_empty() as usize;
    rc(true, e as isize);
    e
}

pub(crate) fn gstr_from_ascii(s: &[u8]) -> usize {
    let units: Vec<u32> = s.iter().map(|&b| b as u32).collect();
    text_handle::gstr_from_units(&units) as usize
}

/// Drops a `GamePrv` outside `GLOBALS`'s lock (matches C++ `~WONLobbyPrv` destruction order).
fn drop_prv(mut p: Box<GamePrv>) {
    let mgr = p.logic_mgr;
    p.logic_mgr = 0;
    if mgr != 0 {
        ee_won_logicmgr_free(mgr);
    }
    // Notify `lobbyprv.rs` that this owner is gone
    ee_won_lobbyprv_drop(&mut *p as *mut GamePrv as *mut c_void);
    // Free temporaries if any remain
    if p.tmp_parser != 0 {
        // SAFETY: owned parser
        unsafe { ee_won_cfgp_free(p.tmp_parser as *mut EeWonCfgParser) };
    }
    // Reverse member order of C++ `WONLobbyPrv`
    rc_drop_val(p.chat_parser);
    if p.cd_key != 0 {
        // SAFETY: owned `EeWonCdKeyObj*`
        unsafe { ee_won_cdkey_obj_free(p.cd_key as *mut EeWonCdKeyObj) };
    }
    rc_drop_val(p.auth_context);
    for s in p.servers.into_iter().rev() {
        rc_drop_val(s);
    }
    rc_drop_val(p.udp_manager);
    for l in p.logics.into_iter().rev() {
        rc_drop_val(l);
    }
    rc_drop_val(p.init_error);
    rc_drop_val(p.config);
    rc_drop_val(p.persistent_data);
}

// ---- Accessors for other Rust modules (lobbyrun, netdisp, persistobj)

pub(crate) fn has_prv() -> bool {
    lock().prv.is_some()
}

pub(crate) fn set_promotion(promotion: Option<crate::lanview::Promotion>) {
    if let Some(session) = lock().prv.as_mut() {
        session.promotion = promotion.map(std::sync::Arc::new);
    }
}

pub(crate) fn promotion() -> Option<std::sync::Arc<crate::lanview::Promotion>> {
    lock().prv.as_ref()?.promotion.clone()
}

pub(crate) fn game_persist() -> Option<persistobj::PersistRef> {
    let pd = lock().prv.as_ref().map_or(0, |p| p.persistent_data);
    persistobj::made_persist(pd as *const c_void)
}

pub(crate) fn set_login_enabled(enabled: bool) {
    if let Some(session) = lock().prv.as_mut() {
        session.login_enabled = enabled;
    }
}

pub fn login_enabled() -> bool {
    lock().prv.as_ref().is_some_and(|p| p.login_enabled)
}

pub(crate) fn set_init_detail(detail: String) {
    if let Some(session) = lock().prv.as_mut() {
        session.init_detail = detail;
    }
}

pub fn init_detail() -> String {
    lock().prv.as_ref().map(|p| p.init_detail.clone()).unwrap_or_default()
}

fn announcement(game: &str, system: &str) -> String {
    match (game, system) {
        ("", text) | (text, "") => text.to_owned(),
        _ => format!("{game}\n{system}"),
    }
}

/// Replace this session's announcement. Late messages after lobby shutdown are discarded.
pub fn set_message_of_the_day(game: &str, system: &str) {
    if let Some(session) = lock().prv.as_mut() {
        session.motd = announcement(game, system);
    }
}

pub fn message_of_the_day() -> String {
    lock().prv.as_ref().map(|p| p.motd.clone()).unwrap_or_default()
}

/// Only a connected launch suspends a lobby for the duration of a game.
pub(crate) fn expect_game_return() {
    if let Some(session) = lock().prv.as_mut() {
        session.return_after_game = true;
    }
}

/// HUD close consumes the return once. Closing the lobby drops the request with its session.
pub fn take_game_return() -> bool {
    lock().prv.as_mut().is_some_and(|session| std::mem::take(&mut session.return_after_game))
}

pub(crate) fn logic_shell(idx: usize) -> usize {
    lock().prv.as_ref().map_or(0, |p| p.logics[idx])
}

/// The LAN logic's Rust object (its shell is logic 5; None: no lobby).
pub(crate) fn lan_logic() -> Option<crate::lanobj::LanRef> {
    logicshell::made_lan(logic_shell(5) as *const c_void)
}

pub(crate) fn cur_game_type() -> i32 {
    lock().prv.as_ref().map_or(0, |p| p.cur_game_type)
}

pub(crate) fn set_cur_game_type(ty: i32) {
    if let Some(p) = lock().prv.as_mut() {
        p.cur_game_type = ty;
    }
}

pub(crate) fn init_failed() -> bool {
    lock().init_error.is_some()
}

#[cfg(feature = "test_profile")]
pub(crate) fn clear_init_failed() {
    lock().init_error = None;
}

pub(crate) fn init_error() -> Option<String> {
    lock().init_error.clone()
}

pub(crate) fn reset_room_dir() {
    let old = {
        let mut g = lock();
        let Some(p) = g.prv.as_mut() else { return };
        let dir = p.servers[2];
        rc_assign(&mut p.servers[3], dir)
    };
    rc_drop_val(old);
}

// ---- Makers for the 7 logics

fn make_account(self_logic: *mut c_void) -> logicshell::LogicObj {
    logicshell::LogicObj::Logic(LogicRef::new(
        EeWonLogicKind::Account,
        self_logic,
        Some(crate::gamelogic::game_account_host),
    ))
}

fn make_dialog(self_logic: *mut c_void) -> logicshell::LogicObj {
    logicshell::LogicObj::Raw(ee_won_dlglogic_new(self_logic, None).cast())
}

fn make_init(self_logic: *mut c_void) -> logicshell::LogicObj {
    let sess = unsafe {
        ee_won_net::rustref::ee_won_rustref_make(
            ee_won_net::cppcore::EeWonCoreObject::HttpSession,
            ee_won_net::cppcore::bound_core(),
        )
    };
    logicshell::ee_won_logicshell_made_set_slot(self_logic, 0, sess);
    logicshell::LogicObj::Logic(LogicRef::new(EeWonLogicKind::Init, self_logic, Some(crate::gamelogic::game_init_host)))
}

fn make_routing(self_logic: *mut c_void) -> logicshell::LogicObj {
    let sl = modelobj::made_new(EeWonModelKind::ServerList);
    let gl = modelobj::made_new_game_list(2);
    logicshell::ee_won_logicshell_made_set_slot(self_logic, 0, sl);
    logicshell::ee_won_logicshell_made_set_slot(self_logic, 1, gl);
    logicshell::LogicObj::Routing(RouteLogicRef::new_model(self_logic, crate::gamelogic::game_routing_host, sl, gl))
}

fn make_staging(self_logic: *mut c_void) -> logicshell::LogicObj {
    logicshell::LogicObj::Raw(ee_won_staging_new_model(self_logic, Some(crate::gamelogic::game_lobbycpp_host)).cast())
}

fn make_lan(self_logic: *mut c_void) -> logicshell::LogicObj {
    let cl = modelobj::made_new(EeWonModelKind::ClientList);
    let g1 = modelobj::made_new_game_list(1);
    let g3 = modelobj::made_new_game_list(3);
    logicshell::LogicObj::Lan(LanRef::new_model(self_logic, Some(crate::gamelogic::game_lobbycpp_host), cl, g1, g3))
}

fn make_ping(self_logic: *mut c_void) -> logicshell::LogicObj {
    logicshell::LogicObj::Logic(LogicRef::new(EeWonLogicKind::Ping, self_logic, Some(crate::gamelogic::game_ping_host)))
}

// ---- PrvHost in Rust (replaces WONLobbyPrv.cpp's PrvHost completely)

unsafe extern "C" fn vec_sink(ctx: *mut c_void, data: *const u8, len: usize) {
    if !ctx.is_null() && !data.is_null() && len > 0 {
        // SAFETY: `ctx` is `&mut Vec<u8>`, `data` has `len` bytes
        unsafe { (&mut *(ctx as *mut Vec<u8>)).extend_from_slice(std::slice::from_raw_parts(data, len)) };
    }
}

fn prv_text(a: isize) -> &'static [u8] {
    // SAFETY: `a` points to `[ptr, len]` from `lobbyprv.rs`
    let t = unsafe { &*(a as *const [usize; 2]) };
    if t[0] == 0 || t[1] == 0 {
        &[]
    } else {
        // SAFETY: `t[0]` has `t[1]` bytes
        unsafe { std::slice::from_raw_parts(t[0] as *const u8, t[1]) }
    }
}

fn game_prv_host(prv_ptr: *mut c_void, op: EeWonLobbyPrvOp, a: isize) -> isize {
    use EeWonLobbyPrvOp as O;
    // SAFETY: `prv_ptr` is the live `GamePrv` being constructed/inited/destroyed
    let p = unsafe { &mut *(prv_ptr as *mut GamePrv) };
    let default_file = b"WONLobby.cfg";
    match op {
        O::InitErrorClear => {
            let old = rc_assign(&mut p.init_error, text_handle::ee_won_gstr_empty() as usize);
            rc_drop_val(old);
            0
        }
        O::ParserNew => {
            p.tmp_parser = ee_won_cfgp_new() as usize;
            0
        }
        O::ParserWarningsAsErrors => {
            // SAFETY: `tmp_parser` is live
            unsafe { ee_won_cfgp_set_field(p.tmp_parser as *mut EeWonCfgParser, EeWonCfgpField::WarningsAsErrors, 1) };
            0
        }
        O::ParserOpenDefault => {
            let mut path = ee_won_net::hostnative::file_directory();
            path.extend_from_slice(default_file);
            let mut st: i32 = 0;
            // SAFETY: `tmp_parser` and `path` are valid
            let r = unsafe {
                ee_won_cfgp_open_file(p.tmp_parser as *mut EeWonCfgParser, path.as_ptr(), path.len(), &mut st)
            };
            if st != 0 {
                let msg = ee_won_net::file::ee_won_file_status_text(st);
                // SAFETY: static C string
                let bytes = unsafe { std::ffi::CStr::from_ptr(msg) }.to_bytes();
                ee_won_net::exc::raise_file(bytes);
                return EE_WON_LOBBY_THROWN;
            }
            isize::from(r)
        }
        O::ErrorNotFound => {
            let mut msg = b"Couldn't find ".to_vec();
            msg.extend_from_slice(default_file);
            let g = gstr_from_ascii(&msg);
            let old = std::mem::replace(&mut p.init_error, g);
            rc_drop_val(old);
            0
        }
        O::ParseTopLevel => {
            // `p.config` is a Rust-made `CfgObjectExt`: `mObj` is at offset +24 (sizeof(RefCount)+sizeof(void*))
            let cfg_obj = unsafe {
                *((p.config + 3 * std::mem::size_of::<usize>()) as *const *mut ee_won_net::cfgobject::EeWonCfgObject)
            };
            // SAFETY: `cfg_obj` and `tmp_parser` are live
            let r = unsafe { ee_won_cfgo_parse_top_level(cfg_obj, p.tmp_parser as *mut c_void, null(), 0, null_mut()) };
            if r < 0 {
                return EE_WON_LOBBY_THROWN;
            }
            isize::from(r != 0)
        }
        O::ErrorParseHead => {
            let mut msg = default_file.to_vec();
            msg.extend_from_slice(b" error: ");
            let g = gstr_from_ascii(&msg);
            let old = std::mem::replace(&mut p.init_error, g);
            rc_drop_val(old);
            0
        }
        O::ErrorParseReason => {
            let mut reason = Vec::<u8>::new();
            // SAFETY: `tmp_parser` is live
            unsafe {
                ee_won_cfgp_abort_reason(
                    p.tmp_parser as *mut EeWonCfgParser,
                    vec_sink,
                    &mut reason as *mut Vec<u8> as *mut c_void,
                );
            }
            let add = gstr_from_ascii(&reason);
            let mut slot = p.init_error as *mut TextHandle;
            // SAFETY: `slot` and `add` are live `TextHandle*`s
            unsafe { crate::lobbytext::append_text(&mut slot, add as isize) };
            p.init_error = slot as usize;
            rc_drop_val(add);
            0
        }
        O::SetResourceFolder => {
            let mut dir = ee_won_net::hostnative::file_directory();
            dir.extend_from_slice(prv_text(a));
            set_resource_folder(&dir);
            0
        }
        O::ReadMaster => match crate::lobby_data::load() {
            Ok(()) => 1,
            Err(reason) => {
                let old = std::mem::replace(&mut p.init_error, gstr_from_ascii(reason.as_bytes()));
                rc_drop_val(old);
                0
            }
        },
        O::LogicMgrInit => {
            let r = ee_won_logicmgr_call(p.logic_mgr, EeWonLogicMgrCall::Init, 0);
            if r == EE_WON_LOBBY_THROWN {
                EE_WON_LOBBY_THROWN
            } else {
                1
            }
        }
        O::InitErrorSet => {
            let g = gstr_from_ascii(prv_text(a));
            let old = std::mem::replace(&mut p.init_error, g);
            rc_drop_val(old);
            0
        }
        O::ChatParserInitCommands => {
            chatobj::with_parser_mut(p.chat_parser as isize, |cp| cp.init_commands());
            0
        }
        O::ParserFree => {
            let parser = std::mem::replace(&mut p.tmp_parser, 0);
            if parser != 0 {
                // SAFETY: owned parser
                unsafe { ee_won_cfgp_free(parser as *mut EeWonCfgParser) };
            }
            0
        }
        O::LogicMgrKill => {
            ee_won_logicmgr_call(p.logic_mgr, EeWonLogicMgrCall::Kill, 0);
            0
        }
        O::UdpIs => isize::from(p.udp_manager != 0),
        O::UdpClose => {
            let u = ee_won_net::cppcore::object_of(
                p.udp_manager as *mut c_void,
                ee_won_net::cppcore::EeWonCoreObject::UdpManager,
            );
            if !u.is_null() {
                // SAFETY: live UDP manager
                unsafe { ee_won_udpmanager_close(u as *mut EeWonUdpManager) };
            }
            0
        }
        O::UdpClear => {
            let old = rc_assign(&mut p.udp_manager, 0);
            rc_drop_val(old);
            0
        }
        O::AuthIs => isize::from(p.auth_context != 0),
        O::AuthKill => {
            let core = made_auth_core(p.auth_context as *const c_void);
            if !core.is_null() {
                // SAFETY: live auth context
                unsafe { ee_won_authctx_kill(core) };
            }
            0
        }
        O::AuthClear => {
            let old = rc_assign(&mut p.auth_context, 0);
            rc_drop_val(old);
            0
        }
        O::CommunitySet => {
            // `a` points to `(ptr: *const u16, len: usize)` from `lobby_init_auth`
            let t = unsafe { &*(a as *const [usize; 2]) };
            p.login_community.clear();
            if t[0] != 0 && t[1] > 0 {
                // SAFETY: `t[0]` has `t[1]` UTF-16 units
                p.login_community.extend_from_slice(unsafe { std::slice::from_raw_parts(t[0] as *const u16, t[1]) });
            }
            0
        }
        O::AuthSetCommunity => {
            let core = made_auth_core(p.auth_context as *const c_void);
            if !core.is_null() {
                // SAFETY: live auth context and community slice
                unsafe {
                    ee_won_auth_login_set_wide(
                        ee_won_authctx_login(core),
                        EE_WON_AUTH_LOGIN_SET_COMMUNITY,
                        p.login_community.as_ptr().cast(),
                        2,
                        p.login_community.len(),
                        null(),
                        0,
                        0,
                    );
                }
            }
            0
        }
        O::CdKeySetProduct => {
            let s = prv_text(a);
            // SAFETY: `cd_key` is live
            unsafe {
                ee_won_cdkey_obj_call(
                    p.cd_key as *mut EeWonCdKeyObj,
                    EeWonCdKeyCall::SetProduct,
                    s.as_ptr(),
                    s.len() as isize,
                )
            };
            0
        }
        O::CdKeyLoad => {
            // SAFETY: `cd_key` is live; 2 = local machine, default Sierra registry path
            unsafe {
                ee_won_cdkey_obj_call(
                    p.cd_key as *mut EeWonCdKeyObj,
                    EeWonCdKeyCall::LoadRegistry,
                    c"SOFTWARE\\Sierra\\CDKeys".as_ptr().cast(),
                    2,
                )
            };
            0
        }
        O::AuthSetCdKey => {
            let core = made_auth_core(p.auth_context as *const c_void);
            if !core.is_null() {
                let mut key_bytes = Vec::<u8>::new();
                // SAFETY: `cd_key` is live
                unsafe {
                    ee_won_cdkey_obj_bytes(
                        p.cd_key as *const EeWonCdKeyObj,
                        1,
                        vec_sink,
                        &mut key_bytes as *mut Vec<u8> as *mut c_void,
                    );
                    let has = ee_won_cdkey_obj_call(p.cd_key as *mut EeWonCdKeyObj, EeWonCdKeyCall::HasKey, null(), 0);
                    let valid =
                        ee_won_cdkey_obj_call(p.cd_key as *mut EeWonCdKeyObj, EeWonCdKeyCall::IsValid, null(), 0);
                    let flags = i64::from(has) | (i64::from(valid) << 1);
                    ee_won_auth_login_set_wide(
                        ee_won_authctx_login(core),
                        EE_WON_AUTH_LOGIN_CDKEY,
                        p.login_community.as_ptr().cast(),
                        2,
                        p.login_community.len(),
                        key_bytes.as_ptr(),
                        key_bytes.len(),
                        flags,
                    );
                }
            }
            0
        }
        O::CurGameTypeClear => {
            p.cur_game_type = 0;
            0
        }
        O::SysTouPath => {
            p.sys_tou_path = ee_won_net::hostnative::file_directory();
            p.sys_tou_path.extend_from_slice(b"_wonsystou_m.txt");
            0
        }
        O::GameTouPath => {
            p.game_tou_path = ee_won_net::hostnative::file_directory();
            p.game_tou_path.extend_from_slice(b"_wongametou_m.txt");
            0
        }
        O::ConfigNew => {
            let cfg = lobbyconf::ee_won_lobbyconf_made() as usize;
            let old = rc_assign(&mut p.config, cfg);
            rc_drop_val(old);
            // `LobbyConfig::mConf` is at offset +32 (`4 * sizeof(void*)` in `CfgObjectExt`)
            // SAFETY: `cfg` is a live `CfgObjectExt`
            unsafe { *((cfg + 4 * std::mem::size_of::<usize>()) as *const isize) }
        }
        O::PersistentDataNew => {
            let pd = persistobj::made_new() as usize;
            let old = rc_assign(&mut p.persistent_data, pd);
            rc_drop_val(old);
            0
        }
        O::ChatParserNew => {
            let cp = chatobj::made_new() as usize;
            let old = rc_assign(&mut p.chat_parser, cp);
            rc_drop_val(old);
            cp as isize
        }
        O::UdpNew => {
            let u = unsafe { ee_won_netmade_udp_manager() } as usize;
            let old = rc_assign(&mut p.udp_manager, u);
            rc_drop_val(old);
            u as isize
        }
        O::AccountServersNew
        | O::AuthServersNew
        | O::DirServersNew
        | O::RoomDirServersNew
        | O::FirewallServersNew
        | O::PatchServersNew => {
            let idx = match op {
                O::AccountServersNew => 0,
                O::AuthServersNew => 1,
                O::DirServersNew => 2,
                O::RoomDirServersNew => 3,
                O::FirewallServersNew => 4,
                _ => 5,
            };
            let s = ee_won_ctx_make() as usize;
            let old = rc_assign(&mut p.servers[idx], s);
            rc_drop_val(old);
            s as isize
        }
        O::AuthContextNew => {
            let ac = ee_won_authctx_made_new() as usize;
            let old = rc_assign(&mut p.auth_context, ac);
            rc_drop_val(old);
            0
        }
        O::AuthSetServers => {
            let core = made_auth_core(p.auth_context as *const c_void);
            if !core.is_null() {
                // SAFETY: `core` and `p.servers[1]` (auth servers) are live
                unsafe { ee_won_authctx_set_server_context(core, p.servers[1] as *mut c_void) };
            }
            0
        }
        O::AccountLogicNew
        | O::DialogLogicNew
        | O::InitLogicNew
        | O::RoutingLogicNew
        | O::StagingLogicNew
        | O::LanLogicNew
        | O::PingLogicNew => {
            let (idx, kind, maker): (usize, EeWonLogicShellKind, logicshell::EeWonLogicMakerFn) = match op {
                O::AccountLogicNew => (0, EeWonLogicShellKind::Account, Some(make_account)),
                O::DialogLogicNew => (1, EeWonLogicShellKind::Dialog, Some(make_dialog)),
                O::InitLogicNew => (2, EeWonLogicShellKind::Init, Some(make_init)),
                O::RoutingLogicNew => (3, EeWonLogicShellKind::Routing, Some(make_routing)),
                O::StagingLogicNew => (4, EeWonLogicShellKind::Staging, Some(make_staging)),
                O::LanLogicNew => (5, EeWonLogicShellKind::Lan, Some(make_lan)),
                _ => (6, EeWonLogicShellKind::Ping, Some(make_ping)),
            };
            let l = logicshell::ee_won_logicshell_made_new(kind, maker) as usize;
            let old = rc_assign(&mut p.logics[idx], l);
            rc_drop_val(old);
            match kind {
                EeWonLogicShellKind::Account
                | EeWonLogicShellKind::Init
                | EeWonLogicShellKind::Ping
                | EeWonLogicShellKind::Routing => l as isize,
                _ => logicshell::ee_won_logicshell_made_rust(l as *const c_void) as isize,
            }
        }
        O::AddAccountLogic
        | O::AddDialogLogic
        | O::AddStagingLogic
        | O::AddInitLogic
        | O::AddLanLogic
        | O::AddRoutingLogic
        | O::AddPingLogic => {
            let idx = match op {
                O::AddAccountLogic => 0,
                O::AddDialogLogic => 1,
                O::AddInitLogic => 2,
                O::AddRoutingLogic => 3,
                O::AddStagingLogic => 4,
                O::AddLanLogic => 5,
                _ => 6,
            };
            ee_won_logicmgr_call(p.logic_mgr, EeWonLogicMgrCall::AddLogic, p.logics[idx] as isize);
            0
        }
    }
}

// ---- Lifecycle and free functions (replaces WONLobbyPrv.cpp's gLobbyData free functions)

pub(crate) fn dispatch_timer() {
    let mgr = lock().prv.as_ref().map_or(0, |p| p.logic_mgr);
    if mgr != 0 {
        ee_won_logicmgr_call(mgr, EeWonLogicMgrCall::DispatchTimerEvent, 0);
    }
}

/// Create and initialize the lobby session.
pub(crate) fn add_loader() -> bool {
    crate::lanview::reset_credits();
    let old_prv = {
        let mut g = lock();
        g.init_error = None;
        g.prv.take()
    };
    if let Some(p) = old_prv {
        drop_prv(p);
    }

    let mut prv = Box::new(GamePrv {
        persistent_data: 0,
        config: 0,
        login_enabled: false,
        init_detail: String::new(),
        motd: String::new(),
        return_after_game: false,
        init_error: gstr_empty_held(),
        logics: [0; 7],
        logic_mgr: ee_won_logicmgr_new(None),
        udp_manager: 0,
        servers: [0; 6],
        auth_context: 0,
        cd_key: unsafe { ee_won_cdkey_obj_new(null(), 0) } as usize,
        screen: Screen::Login,
        promotion: None,
        browser: Default::default(),
        login_page: LoginPage::default(),
        login_help: Default::default(),
        profile: Default::default(),
        login_community: Vec::new(),
        sys_tou_path: Vec::new(),
        game_tou_path: Vec::new(),
        chat_parser: 0,
        cur_game_type: 0,
        tmp_parser: 0,
    });
    let raw = &mut *prv as *mut GamePrv as *mut c_void;
    {
        lock().prv = Some(prv);
    }
    // Construct + Init without holding `GLOBALS`'s lock (re-entrant calls read `GLOBALS`)
    ee_won_lobbyprv_call(raw, Some(game_prv_host), EeWonLobbyPrvCall::Construct, 0, 0);
    let ok = ee_won_lobbyprv_call(raw, Some(game_prv_host), EeWonLobbyPrvCall::Init, 0, 0);
    if ok == 0 || ok == EE_WON_LOBBY_THROWN {
        let dropped = {
            let mut g = lock();
            let err = g.prv.as_ref().map_or(0, |p| p.init_error);
            // Keep only the text, as the failed lobby and its GUI strings are about to be released.
            g.init_error = Some(crate::lobbytext::won_text(err as isize).to_string());
            g.prv.take()
        };
        if let Some(p) = dropped {
            drop_prv(p);
        }
        return false;
    }
    true
}

/// `LobbyShutdown()`: clears failure state, logs out, destroys the lobby, stops music and unloads resources.
pub(crate) fn ee_won_lobby_shutdown() {
    let (raw, staging_rust) = {
        let mut g = lock();
        g.init_error = None;
        let raw = g.prv.as_mut().map_or(null_mut(), |p| &mut **p as *mut GamePrv as *mut c_void);
        let st = g.prv.as_ref().map_or(0, |p| p.logics[4]);
        let st_rust = if st != 0 { logicshell::ee_won_logicshell_made_rust(st as *const c_void) as usize } else { 0 };
        (raw, st_rust)
    };
    if raw.is_null() {
        return;
    }
    if staging_rust != 0 {
        ee_won_staging_call(staging_rust as *mut EeWonStaging, EeWonStagingCall::Logout, null_mut(), null_mut(), 0, 0);
    }
    ee_won_lobbyprv_call(raw, Some(game_prv_host), EeWonLobbyPrvCall::Destroy, 0, 0);
    crate::eesound::res_sound(EeWonLobbyRes::LobbyGlobal_LobbyMusic_Sound, SoundCall::Stop, 0);
    resource::clear_all();
    let dropped = lock().prv.take();
    if let Some(p) = dropped {
        drop_prv(p);
    }
}

/// `gLobbyData->InitAuth(community, hashFileListStr)` (`community` is UTF-16 units).
pub(crate) fn init_auth(community: &[u16], hash_files: Option<&std::ffi::CStr>) {
    let raw = lock().prv.as_mut().map_or(null_mut(), |p| &mut **p as *mut GamePrv as *mut c_void);
    if raw.is_null() {
        return;
    }
    let pair: [usize; 2] = [community.as_ptr() as usize, community.len()];
    ee_won_lobbyprv_call(
        raw,
        Some(game_prv_host),
        EeWonLobbyPrvCall::InitAuth,
        &pair as *const [usize; 2] as isize,
        hash_files.map_or(0, |s| s.as_ptr() as isize),
    );
}

/// `LobbyBindUDPPort()`.
pub(crate) fn ee_won_lobby_bind_udp_port() {
    let base = lobbyconf::current().map_or(8888, |c| c.num(EeWonLobbyConfNum::LobbyPort) as u16);
    let port = base.wrapping_add(lobbyconf::test_port_offset());
    let udp = lock().prv.as_ref().map_or(0, |p| p.udp_manager);
    let u = ee_won_net::cppcore::object_of(udp as *mut c_void, ee_won_net::cppcore::EeWonCoreObject::UdpManager);
    // SAFETY: `u` is null or live `EeWonUdpManager`
    let bound = unsafe { ee_won_udpmanager_bind_lobby(u as *mut EeWonUdpManager, port) };
    ee_won_lobbyprv_set(EeWonLobbyPrvField::LobbyPort, bound as i64);
}

/// `LobbySetNetworkAdapter(address)`.
pub(crate) fn ee_won_lobby_set_network_adapter(address: i32) {
    let mut changed = false;
    if ee_won_net::ipobj::ee_won_ipaddr_local_host() != address {
        changed = true;
        if !ee_won_net::ipobj::ee_won_ipaddr_set_local_host(address, true) {
            return;
        }
    }
    let saved = persistobj::lobby_call_num(EeWonPersistCall::NetworkAdapter, 0, 0) as i32;
    if ee_won_net::ipobj::ee_won_ipaddr_local_host() != saved {
        persistobj::lobby_call_num(EeWonPersistCall::SaveNetworkAdapter, 0, 0);
    }
    if changed {
        ee_won_lobby_bind_udp_port();
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Screen {
    Login,
    Internet,
    Lan,
}

impl Screen {
    fn game_type(self, tab: crate::lanview::LanTab) -> i32 {
        use crate::lanview::LanTab;
        match (self, tab) {
            (Self::Internet, _) => 2,
            (Self::Lan, LanTab::Lan) => 1,
            (Self::Lan, LanTab::DirectConnect) => 3,
            _ => 0,
        }
    }
}

fn current_screen() -> Option<Screen> {
    lock().prv.as_ref().map(|p| p.screen)
}

/// Access the session-owned browser. Query staging and dispatch events outside this lock.
pub(crate) fn with_lan<T: Default>(f: impl FnOnce(&crate::lanview::LanBrowser) -> T) -> T {
    lock().prv.as_ref().map(|p| f(&p.browser)).unwrap_or_default()
}

/// The right panel belongs to this lobby session, independent of window visibility.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum LoginPage {
    #[default]
    Announcements,
    CreateAccount,
    LostPassword,
    LostUsername,
    Help,
}

impl LoginPage {
    fn from_index(index: i32) -> Option<Self> {
        match index {
            0 => Some(Self::Announcements),
            1 => Some(Self::CreateAccount),
            2 => Some(Self::LostPassword),
            3 => Some(Self::LostUsername),
            _ => None,
        }
    }
}

pub(crate) fn ee_won_lobby_show_login_page(page: i32) {
    if let Some(page) = LoginPage::from_index(page) {
        if let Some(prv) = lock().prv.as_mut() {
            prv.login_page = page;
        }
    }
}

pub(crate) fn open_login_help(text: String) {
    if let Some(session) = lock().prv.as_mut() {
        session.login_help = text.into();
        session.login_page = LoginPage::Help;
    }
}

pub fn login_help() -> std::sync::Arc<str> {
    lock().prv.as_ref().map(|session| session.login_help.clone()).unwrap_or_default()
}

pub fn login_page() -> LoginPage {
    lock().prv.as_ref().map(|prv| prv.login_page).unwrap_or_default()
}

pub(crate) fn ee_won_lobby_on_internet_screen() -> bool {
    current_screen() == Some(Screen::Internet)
}

pub fn ee_won_lobby_on_lan_screen() -> bool {
    current_screen() == Some(Screen::Lan)
}

pub fn ee_won_lobby_on_login_screen() -> bool {
    current_screen() == Some(Screen::Login)
}

pub fn ee_won_lobby_game_screen_type() -> i32 {
    current_screen().map_or(0, |screen| screen.game_type(crate::lanview::active_tab()))
}

pub(crate) fn ee_won_lobby_show_internet_screen() {
    if let Some(p) = lock().prv.as_mut() {
        p.screen = Screen::Internet;
    }
}

pub(crate) fn ee_won_lobby_show_lan_screen() {
    {
        let mut g = lock();
        let Some(p) = g.prv.as_mut() else { return };
        p.screen = Screen::Lan;
    }
    crate::lanview::enter_browser();
}

pub(crate) fn ee_won_lobby_show_login_screen() {
    if let Some(p) = lock().prv.as_mut() {
        p.screen = Screen::Login;
        p.login_page = LoginPage::Announcements;
        p.profile = Default::default();
    }
}

/// `GetLobbyAuthContext()`.
pub(crate) fn ee_won_lobby_auth_context() -> *mut c_void {
    let (auth, comm) = {
        let g = lock();
        let Some(p) = g.prv.as_ref() else { return null_mut() };
        (p.auth_context, p.login_community.clone())
    };
    if lobbyconf::current_num(EeWonLobbyConfNum::CrcCheck) != 0 {
        let core = made_auth_core(auth as *const c_void);
        if !core.is_null() {
            // SAFETY: live auth context
            unsafe { lobbyprv::hash_login(ee_won_authctx_login(core), &comm) };
        }
    }
    auth as *mut c_void
}

/// `LobbyIsCDKeyValid()`.
pub(crate) fn ee_won_lobby_is_cdkey_valid() -> bool {
    let key = lock().prv.as_ref().map_or(0, |p| p.cd_key);
    if key == 0 {
        return false;
    }
    // SAFETY: `key` is live
    unsafe { ee_won_cdkey_obj_call(key as *mut EeWonCdKeyObj, EeWonCdKeyCall::IsValid, null(), 0) }
}

/// `LobbyPlaySound(sound)`.
pub(crate) fn ee_won_lobby_play_sound(row: usize) {
    if has_prv() && ee_won_lobbyprv_get(EeWonLobbyPrvField::Suspended) == 0 {
        resource::sound_call(row, SoundCall::Play, 0);
    }
}

/// `LobbyDoErrorDialog(title, status)` uses the title resource row and the status text,
/// copied to the model before its temporary status text is released.
pub(crate) fn show_lobby_error(title_row: usize, status: i32) {
    if !has_prv() {
        return;
    }
    let Some(logic) = lobbyprv::dialog_logic() else { return };
    let text = crate::lobbytext::status_string(status);
    let dialog = crate::lanview::LobbyDialog::message(resource::string_data(title_row), text);
    rc(false, text);
    logic.begin_notice(dialog, false, Box::new(|| {}));
}

/// The file dialog's delete question (`LobbyMessageBoxYesNo` of its title and details, with the warning sound)
/// without the nested loop: `then` gets its result once it has ended (a No without a lobby). An external UI draws it
/// as the lobby's YesNo over the file dialog.
pub(crate) fn ask_file_delete(then: Box<dyn FnOnce(bool) + Send>) {
    let Some(logic) = lobbyprv::dialog_logic() else { return then(false) };
    let dialog = crate::lanview::LobbyDialog {
        kind: crate::lanview::LobbyDialogKind::YesNo,
        title: crate::eeresource::named_text(c"gEELobbyFileDialog_DeleteTitle"),
        details: crate::eeresource::named_text(c"gEELobbyFileDialog_DeleteDetails"),
    };
    logic.begin_question(dialog, then);
}

/// `StagingHandleBytes(gLobbyData->mStagingLogic, ReadBuffer(data, len), client)`.
pub(crate) fn ee_won_lobby_staging_bytes(data: *const c_void, len: usize, client: *mut c_void) {
    let st = logic_shell(4);
    if st == 0 {
        return;
    }
    let mut rb = ee_won_net::buffer::EeWonReadBuffer::new(data.cast(), len as u32);
    let r = logicshell::ee_won_logicshell_made_rust(st as *const c_void);
    ee_won_staging_call(
        r as *mut EeWonStaging,
        EeWonStagingCall::HandleMessage,
        &mut rb as *mut _ as *mut c_void,
        client,
        data as isize,
        len as isize,
    );
}

/// Update the client model and saved ignore list.
pub(crate) fn ee_won_lobby_set_client_ignored(client: *mut c_void, ignored: bool) {
    if !has_prv() || client.is_null() {
        return;
    }
    if (modelobj::get(client as isize, EeWonModelField::ClientIgnored) != 0) == ignored {
        return;
    }
    modelobj::set(client as isize, EeWonModelField::ClientIgnored, isize::from(ignored));
    let name = modelobj::text(client as isize, modelobj::ModelText::ClientName);
    persistobj::lobby_call_text1(EeWonPersistCall::SetIgnored, name.units(), i64::from(ignored));
}

/// Copies `mSysTOUPath` (`which == 0`) or `mGameTOUPath` (`which == 1`) into `out` (returns length).
pub(crate) fn tou_path(which: i32) -> Vec<u8> {
    let g = lock();
    let Some(p) = g.prv.as_ref() else { return Vec::new() };
    if which == 0 {
        p.sys_tou_path.clone()
    } else {
        p.game_tou_path.clone()
    }
}

/// `LobbyResetRoomDir()` C++ entry (for `InitHost::ResetRoomDir`).
pub(crate) fn ee_won_lobby_reset_room_dir() {
    reset_room_dir();
}

/// `LobbyExit(status)` C++ entry.
pub(crate) fn ee_won_lobby_exit(status: i32) {
    crate::lobbyrun::exit_with_status(status);
}

pub(crate) fn run_op(op: crate::lobbyrun::EeWonRunOp) -> Option<isize> {
    use crate::lobbyrun::EeWonRunOp as O;
    if !is_real_game() {
        return None;
    }
    Some(match op {
        O::HasData => isize::from(has_prv()),
        O::NetSuspend => {
            crate::netdisp::ee_won_netdisp_call(None, crate::netdisp::EeWonNetDispCall::Suspend, 0, 0);
            0
        }
        O::MusicOn => {
            let r = persistobj::lobby_call_num(
                EeWonPersistCall::Flag,
                crate::prefsobj::EeWonPrefsFlag::LobbyMusic as i64,
                0,
            );
            isize::from(r != 0)
        }
        O::NetResume => {
            crate::netdisp::ee_won_netdisp_call(None, crate::netdisp::EeWonNetDispCall::Resume, 0, 0);
            0
        }
        O::InitLogicInit => {
            lobbyprv::logic_call(lobbyprv::Logic::Init, EeWonLogicCall::InitInit, 0, 0, 0);
            0
        }
        _ => return None,
    })
}

pub(crate) fn netdisp_op(op: crate::netdisp::EeWonNetDispOp, a: isize, b: isize, c: isize) -> Option<isize> {
    use crate::netdisp::EeWonNetDispOp as O;
    if !is_real_game() {
        return None;
    }
    let lv = |logic: isize, v: EeWonLogicShellV, x: isize, y: isize, z: isize, w: isize| {
        logicshell::made_virtual(logic as *mut c_void, v, x, y, z, w)
    };
    let lv_msg = |logic: isize, v: EeWonLogicShellV, buf: isize, cl: isize| {
        let (ptr, len) = if buf != 0 {
            // `ByteBuffer::mBytes` is at offset +16 (`2 * sizeof(void*)`)
            // SAFETY: `buf` is a live `ByteBuffer*`
            let bytes = unsafe {
                *((buf as usize + 2 * std::mem::size_of::<usize>())
                    as *const *const ee_won_net::buffer::EeWonByteBuffer)
            };
            // SAFETY: `bytes` is a live `EeWonByteBuffer*`
            unsafe {
                (
                    ee_won_net::buffer::ee_won_bytes_data(bytes) as isize,
                    ee_won_net::buffer::ee_won_bytes_length(bytes) as isize,
                )
            }
        } else {
            (0, 0)
        };
        lv(logic, v, buf, cl, ptr, len)
    };
    Some(match op {
        O::HasData => isize::from(has_prv()),
        O::LanLogic => logic_shell(5) as isize,
        O::RoutingLogic => logic_shell(3) as isize,
        O::CurGameType => cur_game_type() as isize,
        O::SetCurGameType => {
            set_cur_game_type(a as i32);
            0
        }
        O::HostGame => isize::from(lv(a, EeWonLogicShellV::HostGame, b, 0, 0, 0) != 0),
        // 0 failed, 1 joined, 2 pending (the LAN logic's password asked: `lanobj::JoinProgress`)
        O::JoinGame => lv(a, EeWonLogicShellV::JoinGame, b, 0, 0, 0).clamp(0, 2),
        O::MyClient => lv(a, EeWonLogicShellV::GetMyClient, 0, 0, 0, 0),
        O::OnInternetScreen => isize::from(ee_won_lobby_on_internet_screen()),
        O::OnLanScreen => isize::from(ee_won_lobby_on_lan_screen()),
        O::RoutingLogout => {
            lv(logic_shell(3) as isize, EeWonLogicShellV::Logout, 0, 0, 0, 0);
            0
        }
        O::LanLogout => {
            lv(logic_shell(5) as isize, EeWonLogicShellV::Logout, 0, 0, 0, 0);
            0
        }
        O::AdvertiseGame => {
            lv(a, EeWonLogicShellV::AdvertiseGame, b, 0, 0, 0);
            0
        }
        O::SendToCaptain => {
            lv_msg(a, EeWonLogicShellV::SendToCaptain, b, 0);
            0
        }
        O::BroadcastToGame => {
            lv_msg(a, EeWonLogicShellV::BroadcastToGame, b, 0);
            0
        }
        O::SendToClient => {
            lv_msg(a, EeWonLogicShellV::SendToClient, c, b);
            0
        }
        O::RemoveGameAdvertisement => {
            lv(a, EeWonLogicShellV::RemoveGameAdvertisement, b, 0, 0, 0);
            0
        }
        O::LeaveGame => {
            lv(a, EeWonLogicShellV::LeaveGame, b, 0, 0, 0);
            0
        }
        O::KickClient => {
            lv(a, EeWonLogicShellV::KickClient, b, isize::from(c != 0), 0, 0);
            0
        }
        O::SetGameInProgress => {
            lv(a, EeWonLogicShellV::SetGameInProgress, isize::from(b != 0), 0, 0, 0);
            0
        }
        O::Suspend => {
            lv(a, EeWonLogicShellV::Suspend, 0, 0, 0, 0);
            0
        }
        O::Resume => {
            lv(a, EeWonLogicShellV::Resume, 0, 0, 0, 0);
            0
        }
        _ => return None,
    })
}

// ---- LobbyCtrlHost, LobbyDialogHost, DialogLogicHost in Rust (R6 WON round 56)

pub(crate) fn host_of(op: isize) -> *mut ee_won_net::hostop::EeWonHostOp {
    ee_won_net::cppcore::object_of(op as *mut c_void, ee_won_net::cppcore::EeWonCoreObject::HostOp)
        as *mut ee_won_net::hostop::EeWonHostOp
}

pub(crate) fn host_bytes(op: isize, field: i32, idx: isize) -> Vec<u8> {
    let mut out = Vec::<u8>::new();
    let h = host_of(op);
    if !h.is_null() {
        // SAFETY: `h` is a live `EeWonHostOp*`
        unsafe {
            ee_won_net::hostop::ee_won_hostop_bytes(
                h,
                field,
                idx as i64,
                vec_sink,
                &mut out as *mut Vec<u8> as *mut c_void,
            );
        }
    }
    out
}

unsafe extern "C" fn wide_u32_sink(ctx: *mut c_void, chars: *const c_void, count: usize) {
    if !ctx.is_null() && !chars.is_null() && count > 0 {
        // SAFETY: `ctx` is `&mut Vec<u32>`, `chars` has `count` `u16` units (width 2)
        let src = unsafe { std::slice::from_raw_parts(chars as *const u16, count) };
        let dst = unsafe { &mut *(ctx as *mut Vec<u32>) };
        dst.extend(src.iter().map(|&u| u as u32));
    }
}

fn auth_login_units(auth: isize, which: i32) -> Vec<u32> {
    let core = made_auth_core(auth as *const c_void);
    let mut out = Vec::<u32>::new();
    if !core.is_null() {
        // SAFETY: live auth context
        unsafe {
            ee_won_net::authlogin::ee_won_auth_login_text_wide(
                ee_won_authctx_login(core),
                which,
                2,
                wide_u32_sink,
                &mut out as *mut Vec<u32> as *mut c_void,
            );
        }
    }
    out
}

pub(crate) fn account_profile() -> crate::lanview::AccountProfile {
    lock().prv.as_ref().map(|p| p.profile.clone()).unwrap_or_default()
}

pub(crate) fn receive_account_profile(email: String, newsletter: bool) {
    if let Some(p) = lock().prv.as_mut() {
        p.profile.revision = p.profile.revision.wrapping_add(1);
        p.profile.email = email;
        p.profile.newsletter = newsletter;
        p.profile.password_error = false;
    }
}

/// UpdateAccountCtrl checked the current password before either request. Keep the
/// authenticated value local to the session and out of the screen snapshot.
pub(crate) fn allow_profile_request(entered: &str) -> bool {
    let auth = lock().prv.as_ref().map_or(0, |p| p.auth_context);
    let valid = auth != 0
        && !entered.is_empty()
        && entered.encode_utf16().map(u32::from).eq(auth_login_units(auth as isize, 2));
    if let Some(p) = lock().prv.as_mut() {
        p.profile.password_error = !valid;
    }
    valid
}

/// `DialogLogicHost` ops answered in Rust (`dlglogic.rs::op` delegates here).
pub(crate) fn dlglogic_op(op: crate::dlglogic::EeWonDlgLogicOp) -> Option<isize> {
    use crate::dlglogic::EeWonDlgLogicOp as O;
    if !is_real_game() {
        return None;
    }
    Some(match op {
        O::LobbySuspended => (lobbyprv::ee_won_lobbyprv_get(lobbyprv::EeWonLobbyPrvField::Suspended) != 0) as isize,
        O::SoundEffects => {
            let r = persistobj::lobby_call_num(
                EeWonPersistCall::Flag,
                crate::prefsobj::EeWonPrefsFlag::LobbySoundEffects as i64,
                0,
            );
            isize::from(r != 0)
        }
        O::PlayErrorSound => {
            ee_won_lobby_play_sound(EeWonLobbyRes::LobbyGlobal_Error_Sound as usize);
            0
        }
        _ => return None,
    })
}

// ---- Safe bridge exports for the iced LAN lobby (Phase 2.4)

/// Returns true when the WON lobby is initialized and currently on the LAN screen.
pub fn lan_is_active() -> bool {
    has_prv() && ee_won_lobby_on_lan_screen()
}

/// Returns true when the local player is the host (captain) of the active staging room.
pub fn lan_is_captain() -> bool {
    lobbyprv::staging_call(EeWonStagingCall::IAmCaptain, 0, 0, 0).unwrap_or(0) != 0
}

/// Returns true when the local player is marked ready in the active staging room.
pub fn lan_is_ready() -> bool {
    lobbyprv::staging_call(EeWonStagingCall::IAmReady, 0, 0, 0).unwrap_or(0) != 0
}

/// Reads the current saved LAN player name from `LobbyPersistentData`.
pub fn lan_player_name() -> String {
    if !has_prv() {
        return String::new();
    }
    let units = persistobj::lobby_call_text_out(EeWonPersistCall::Text, 1);
    units.into_iter().filter_map(char::from_u32).collect()
}

/// Updates the saved LAN player name in `LobbyPersistentData`.
pub fn lan_set_player_name(name: &str) {
    if !has_prv() || name.is_empty() {
        return;
    }
    let units: Vec<u32> = name.chars().map(u32::from).collect();
    persistobj::lobby_call_text1(EeWonPersistCall::SetLanName, &units, 0);
}

/// Triggers a LAN game list refresh (`LanLogic` control 3: `ID_RefreshGameList`).
pub fn lan_refresh_games() {
    let _ = lobbyprv::lan_call(EeWonLanCall::Control, 3);
}

/// Triggers hosting a game via `StagingLogic` control 1 (`ID_HostGame`).
pub fn lan_host_game() {
    let _ = lobbyprv::staging_call(EeWonStagingCall::Control, 0, 0, 1);
}

/// Triggers leaving the current staged game via `StagingLogic` control 2 (`ID_LeaveGame`).
pub fn lan_leave_game() {
    let _ = lobbyprv::staging_call(EeWonStagingCall::Control, 0, 0, 2);
}

/// Toggles ready (client) or launches the game (host) via `StagingLogic` control 4 (`ID_StartGame`).
pub fn lan_toggle_ready_or_start() {
    let _ = lobbyprv::staging_call(EeWonStagingCall::Control, 0, 0, 4);
}

/// Exits the WON lobby back to the main menu (`LobbyExit(0)`).
pub fn lan_exit_lobby() {
    if has_prv() {
        ee_won_lobby_exit(0);
    }
}

#[cfg(test)]
#[path = "gameprv_tests.rs"]
mod tests;
