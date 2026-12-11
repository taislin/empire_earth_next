//! The game's `WONLobbyPrv` singleton, lifecycle globals (`gLobbyData`, `gLobbyInitError`, `gLobbyFailureDialog`,
//! `gLobbyInitFailed`) and all `Lobby*` free functions over them in Rust (R6 WON round 56).
//!
//! Replaces `WONLobbyPrv`'s C++ class, `PrvHost` (~70 cases), `ErrorScreenHost`, `RunHost`, `NetHost`, and the
//! `gLobbyData` free functions in `WONLobbyPrv.cpp`. Never holds `STATE`'s lock across a callback.

use std::ffi::c_void;
use std::ptr::{null, null_mut};
use std::sync::Mutex;

use crate::chatobj;
use crate::dlglogic::{ee_won_dlglogic_new, EeWonDlgLogicCall};
use crate::hostops::rc;
use crate::lanobj::{EeWonLanCall, LanRef};
use crate::lobbyconf::{self, EeWonLobbyConfNum};
use crate::lobbyctl::{ee_won_lobbyctl_of, EeWonLobbyCtlCall};
use crate::lobbyevt::{self, EeWonLobbyEvtKind};
use crate::lobbyprv::{
    self, ee_won_lobbyprv_call, ee_won_lobbyprv_drop, ee_won_lobbyprv_get, ee_won_lobbyprv_set, EeWonLobbyPrvCall,
    EeWonLobbyPrvField, EeWonLobbyPrvOp, EE_WON_LOBBY_THROWN,
};
use crate::lobbyscreens::{ee_won_lobbyscreens_game_call, ee_won_lobbyscreens_make, EeWonLobbyScreensCall};
use crate::logicmgr::{ee_won_logicmgr_call, ee_won_logicmgr_free, ee_won_logicmgr_new, EeWonLogicMgrCall};
use crate::logics::{EeWonLogicCall, EeWonLogicKind, LogicRef};
use crate::logicshell::{self, EeWonLogicShellKind, EeWonLogicShellV};
use crate::modelobj::{self, EeWonModelField, EeWonModelKind};
use crate::persistobj::{self, EeWonPersistCall};
use crate::resource::{self, EeWonLobbyRes};
use crate::rootscreen::{ee_won_rootscreen_made_call, EeWonRootScreenCall};
use crate::routelogic::{EeWonRouteLogicCall, RouteLogicRef};
use crate::stagingobj::{ee_won_staging_call, ee_won_staging_new_model, EeWonStaging, EeWonStagingCall};
use ee_won_core::sound::SoundCall;
use ee_won_gui::cfgkind::EeWonCfgKind;
use ee_won_gui::compcfg::{ee_won_cc_table_made, ee_won_cfg_made_new, game_config_error, set_resource_folder};
use ee_won_gui::compobj::{self, EeWonCompCall};
use ee_won_gui::gamewin;
use ee_won_gui::guistrobj::{self, EeWonGstr};
use ee_won_gui::listenobj::ee_won_listener_func;
use ee_won_gui::soundobj::{ee_won_sound_call, EeWonSound};
use ee_won_gui::wmobj::{ee_won_wm_user_event, EeWonWmCall, EeWonWmPopup};
use ee_won_net::authcpp::{ee_won_authctx_made_new, made_auth_core};
use ee_won_net::authlogin::{ee_won_auth_login_set_wide, EE_WON_AUTH_LOGIN_CDKEY, EE_WON_AUTH_LOGIN_SET_COMMUNITY};
use ee_won_net::authobj::{ee_won_authctx_kill, ee_won_authctx_login, ee_won_authctx_set_server_context};
use ee_won_net::cdkeystore::{
    ee_won_cdkey_obj_bytes, ee_won_cdkey_obj_call, ee_won_cdkey_obj_free, ee_won_cdkey_obj_new, EeWonCdKeyCall,
    EeWonCdKeyObj,
};
use ee_won_net::cfgobject::ee_won_cfgo_parse_top_level;
use ee_won_net::cfgparser::{
    ee_won_cfgp_abort_reason, ee_won_cfgp_add_define, ee_won_cfgp_free, ee_won_cfgp_new, ee_won_cfgp_open_file,
    ee_won_cfgp_set_field, EeWonCfgParser, EeWonCfgpField,
};
use ee_won_net::netmade::ee_won_netmade_udp_manager;
use ee_won_net::servctx::ee_won_ctx_make;
use ee_won_net::udpmgr::{ee_won_udpmanager_bind_lobby, ee_won_udpmanager_close, EeWonUdpManager};

/// The lobby's private state (`WONLobbyPrv`), owned in Rust.
struct GamePrv {
    persistent_data: usize,
    config: usize,
    lobby_container: usize,
    init_error: usize,
    // 0: Account, 1: Dialog, 2: Init, 3: Routing, 4: Staging, 5: Lan, 6: Ping
    logics: [usize; 7],
    logic_mgr: usize,
    udp_manager: usize,
    timer_event: usize,
    // 0: Account, 1: Auth, 2: Dir, 3: RoomDir, 4: Firewall, 5: Patch
    servers: [usize; 6],
    auth_context: usize,
    cd_key: usize,
    login_community: Vec<u16>,
    sys_tou_path: Vec<u8>,
    game_tou_path: Vec<u8>,
    chat_parser: usize,
    cur_game_type: i32,
    // Init() temporary locals
    tmp_parser: usize,
    tmp_comp_cfg: usize,
    tmp_table: usize,
}

struct Globals {
    prv: Option<Box<GamePrv>>,
    init_error: usize,
    failure_dialog: usize,
    init_failed: bool,
}

static GLOBALS: Mutex<Globals> =
    Mutex::new(Globals { prv: None, init_error: 0, failure_dialog: 0, init_failed: false });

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
    let e = guistrobj::ee_won_gstr_empty() as usize;
    rc(true, e as isize);
    e
}

pub(crate) fn gstr_from_ascii(s: &[u8]) -> usize {
    let units: Vec<u32> = s.iter().map(|&b| b as u32).collect();
    guistrobj::gstr_from_units(&units) as usize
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
    rc_drop_val(p.tmp_comp_cfg);
    rc_drop_val(p.tmp_table);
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
    rc_drop_val(p.timer_event);
    rc_drop_val(p.udp_manager);
    for l in p.logics.into_iter().rev() {
        rc_drop_val(l);
    }
    rc_drop_val(p.init_error);
    rc_drop_val(p.lobby_container);
    rc_drop_val(p.config);
    rc_drop_val(p.persistent_data);
}

// ---- Accessors for other Rust modules (errscreen, lobbyrun, netdisp, persistobj)

pub(crate) fn has_prv() -> bool {
    lock().prv.is_some()
}

pub(crate) fn game_persist() -> Option<persistobj::PersistRef> {
    let pd = lock().prv.as_ref().map_or(0, |p| p.persistent_data);
    persistobj::made_persist(pd as *const c_void)
}

pub(crate) fn lobby_container() -> usize {
    lock().prv.as_ref().map_or(0, |p| p.lobby_container)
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
    lock().init_failed
}

#[cfg(feature = "test_profile")]
pub(crate) fn clear_init_failed() {
    lock().init_failed = false;
}

/// `((Window*)window)->RunDialog(gLobbyFailureDialog)` driven from the game's pump (the lobby driver): a loop begun
/// on the game's window manager with the failure dialog begun in it; the dialog's end exits the loop, and the loop's
/// end runs `on_end` (at once without a manager).
pub(crate) fn begin_failure_dialog(window: isize, on_end: ee_won_gui::wmobj::DialogEnd) {
    if let Err(on_end) = gamewin::begin_loop(on_end) {
        return on_end(0);
    }
    if gamewin::begin_dialog(window, failure_dialog() as isize, Box::new(|_| gamewin::exit_loop())).is_err() {
        gamewin::exit_loop();
    }
}

pub(crate) fn failure_dialog() -> usize {
    lock().failure_dialog
}

pub(crate) fn set_failure_dialog(dlg: usize) {
    let old = {
        let mut g = lock();
        rc_assign(&mut g.failure_dialog, dlg)
    };
    rc_drop_val(old);
}

pub(crate) fn init_error_data() -> usize {
    let mut g = lock();
    if g.init_error == 0 {
        g.init_error = gstr_empty_held();
    }
    g.init_error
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
            let old = rc_assign(&mut p.init_error, guistrobj::ee_won_gstr_empty() as usize);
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
            let mut slot = p.init_error as *mut EeWonGstr;
            // SAFETY: `slot` and `add` are live `EeWonGstr*`s
            unsafe { crate::lobbytext::append_text(&mut slot, add as isize) };
            p.init_error = slot as usize;
            rc_drop_val(add);
            0
        }
        O::ComponentConfigNew => {
            let c = ee_won_cfg_made_new(EeWonCfgKind::Container) as usize;
            let old = rc_assign(&mut p.tmp_comp_cfg, c);
            rc_drop_val(old);
            0
        }
        O::LobbyContainerNew => {
            let c = ee_won_lobbyscreens_make() as usize;
            let old = rc_assign(&mut p.lobby_container, c);
            rc_drop_val(old);
            0
        }
        O::SetResourceFolder => {
            let mut dir = ee_won_net::hostnative::file_directory();
            dir.extend_from_slice(prv_text(a));
            set_resource_folder(&dir);
            0
        }
        O::DefineAdd => {
            // SAFETY: `a` points to `[k_ptr, k_len, v_ptr, v_len]`
            let t = unsafe { &*(a as *const [usize; 4]) };
            // SAFETY: `tmp_parser` and slices are valid
            unsafe {
                ee_won_cfgp_add_define(
                    p.tmp_parser as *mut EeWonCfgParser,
                    t[0] as *const u8,
                    t[1],
                    t[2] as *const u8,
                    t[3],
                    false,
                );
            }
            0
        }
        O::ReadMaster => {
            // SAFETY: all pointers are live
            let r = unsafe {
                ee_won_gui::cfgload::ee_won_cfg_load(
                    None,
                    null_mut(),
                    p.tmp_comp_cfg as *mut c_void,
                    p.lobby_container as *mut c_void,
                    c"_LobbyMaster.cfg".as_ptr(),
                    p.tmp_table as *mut c_void,
                    p.tmp_parser as *mut c_void,
                )
            };
            if r == 2 {
                return EE_WON_LOBBY_THROWN;
            }
            isize::from(r == 1)
        }
        O::ErrorFromConfig => {
            let err = game_config_error(p.tmp_comp_cfg as *const c_void) as usize;
            let old = rc_assign(&mut p.init_error, err);
            rc_drop_val(old);
            0
        }
        O::LogicMgrInit => {
            let r = ee_won_logicmgr_call(p.logic_mgr, EeWonLogicMgrCall::Init, p.tmp_comp_cfg as isize, 0);
            if r == EE_WON_LOBBY_THROWN {
                EE_WON_LOBBY_THROWN
            } else {
                1
            }
        }
        O::InitFuncRun => {
            if a != 0 {
                // SAFETY: `a` is `fn(*mut c_void)` from `add_loader`
                let f: fn(*mut c_void) = unsafe { std::mem::transmute(a) };
                f(p.tmp_comp_cfg as *mut c_void);
                if ee_won_net::exc::kind() != ee_won_net::exc::EeWonExcKind::None {
                    return EE_WON_LOBBY_THROWN;
                }
            }
            1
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
        O::ResDone => {
            let old = rc_assign(&mut p.tmp_table, 0);
            rc_drop_val(old);
            0
        }
        O::ComponentConfigDone => {
            let old = rc_assign(&mut p.tmp_comp_cfg, 0);
            rc_drop_val(old);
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
            ee_won_logicmgr_call(p.logic_mgr, EeWonLogicMgrCall::Kill, 0, 0);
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
            ee_won_logicmgr_call(p.logic_mgr, EeWonLogicMgrCall::AddLogic, p.logics[idx] as isize, 0);
            0
        }
        O::ResInit => {
            let t = if a != 0 { a as usize } else { ee_won_cc_table_made() as usize };
            let old = rc_assign(&mut p.tmp_table, t);
            rc_drop_val(old);
            // `ResourceConfigTable::mTable` is the `RcBoxed` data at +16
            // SAFETY: `t` is a live `RcBoxed` resource table
            unsafe { ee_won_net::rckind::boxed_data(t as *const c_void) as isize }
        }
        O::ResGuiInit => {
            ee_won_gui::guireg::game_config_init();
            0
        }
        _ => 0,
    }
}

// ---- Lifecycle and free functions (replaces WONLobbyPrv.cpp's gLobbyData free functions)

extern "C" fn lobby_timer_callback(_param: i32) {
    let mgr = lock().prv.as_ref().map_or(0, |p| p.logic_mgr);
    if mgr != 0 {
        ee_won_logicmgr_call(mgr, EeWonLogicMgrCall::DispatchTimerEvent, 0, 0);
    }
}

unsafe extern "C" fn lobby_logic_event_hook(event: *mut c_void) {
    let mgr = lock().prv.as_ref().map_or(0, |p| p.logic_mgr);
    if mgr != 0 && !event.is_null() {
        // SAFETY: `event` is a live `ComponentEvent*`
        let kind = compobj::event_rec(event as isize).map_or(0, |r| unsafe { (*r).kind });
        ee_won_logicmgr_call(mgr, EeWonLogicMgrCall::HandleComponentEvent, event as isize, kind as isize);
    }
}

pub(crate) fn lobby_add_logic_listener(comp: *mut c_void) {
    if !comp.is_null() {
        let listener = ee_won_listener_func(Some(lobby_logic_event_hook));
        crate::widgets::kcall(comp as isize, EeWonCompCall::AddListener, listener as isize, 0);
    }
}

fn lobby_install_event_hooks() {
    let container = lobby_container();
    if container == 0 {
        return;
    }
    lobby_add_logic_listener(container as *mut c_void);
    let ev = ee_won_wm_user_event(Some(lobby_timer_callback), 0) as usize;
    let old = {
        let mut g = lock();
        if let Some(p) = g.prv.as_mut() {
            rc_assign(&mut p.timer_event, ev)
        } else {
            0
        }
    };
    rc_drop_val(old);
    let wm = gamewin::ee_won_wm_default() as isize;
    if wm != 0 {
        gamewin::made::call(wm, EeWonWmCall::AddTimerEvent, ev as isize, 0);
    }
}

fn lobby_remove_event_hooks() {
    let (container, timer) = {
        let g = lock();
        match g.prv.as_ref() {
            Some(p) => (p.lobby_container, p.timer_event),
            None => return,
        }
    };
    crate::widgets::kcall(container as isize, EeWonCompCall::AddListener, 0, 0);
    let wm = gamewin::ee_won_wm_default() as isize;
    if wm != 0 {
        gamewin::made::call(wm, EeWonWmCall::RemoveTimerEvent, timer as isize, 0);
        gamewin::made::call(wm, EeWonWmCall::ClearSubscriptions, 0, 0);
    }
}

/// `LobbyAddComponentLoader(table, initFunc)`: creates and initializes the lobby singleton in Rust.
pub(crate) fn add_loader(table: *mut c_void, init_func: Option<fn(*mut c_void)>) -> bool {
    let (old_err, old_dlg, old_prv) = {
        let mut g = lock();
        let e = rc_assign(&mut g.init_error, guistrobj::ee_won_gstr_empty() as usize);
        g.init_failed = false;
        let d = rc_assign(&mut g.failure_dialog, 0);
        let p = g.prv.take();
        (e, d, p)
    };
    rc_drop_val(old_err);
    rc_drop_val(old_dlg);
    if let Some(p) = old_prv {
        drop_prv(p);
    }

    let mut prv = Box::new(GamePrv {
        persistent_data: 0,
        config: 0,
        lobby_container: 0,
        init_error: gstr_empty_held(),
        logics: [0; 7],
        logic_mgr: ee_won_logicmgr_new(None),
        udp_manager: 0,
        timer_event: 0,
        servers: [0; 6],
        auth_context: 0,
        cd_key: unsafe { ee_won_cdkey_obj_new(null(), 0) } as usize,
        login_community: Vec::new(),
        sys_tou_path: Vec::new(),
        game_tou_path: Vec::new(),
        chat_parser: 0,
        cur_game_type: 0,
        tmp_parser: 0,
        tmp_comp_cfg: 0,
        tmp_table: 0,
    });
    let raw = &mut *prv as *mut GamePrv as *mut c_void;
    {
        lock().prv = Some(prv);
    }
    // Construct + Init without holding `GLOBALS`'s lock (re-entrant calls read `GLOBALS`)
    ee_won_lobbyprv_call(raw, Some(game_prv_host), EeWonLobbyPrvCall::Construct, 0, 0);
    let ok = ee_won_lobbyprv_call(
        raw,
        Some(game_prv_host),
        EeWonLobbyPrvCall::Init,
        table as isize,
        init_func.map_or(0, |f| f as usize as isize),
    );
    if ok == 0 || ok == EE_WON_LOBBY_THROWN {
        let wm = gamewin::ee_won_wm_default() as isize;
        if wm != 0 {
            gamewin::made::call(wm, EeWonWmCall::ClearSubscriptions, 0, 0);
        }
        let (old_e, dropped) = {
            let mut g = lock();
            let err = g.prv.as_ref().map_or(0, |p| p.init_error);
            let oe = rc_assign(&mut g.init_error, err);
            g.init_failed = true;
            (oe, g.prv.take())
        };
        rc_drop_val(old_e);
        if let Some(p) = dropped {
            drop_prv(p);
        }
        return false;
    }
    lobby_install_event_hooks();
    true
}

/// `LobbyShutdown()`: clears failure state, logs out, destroys the lobby, stops music and unloads resources.
pub(crate) fn ee_won_lobby_shutdown() {
    let (old_dlg, old_err, raw, staging_rust) = {
        let mut g = lock();
        let d = rc_assign(&mut g.failure_dialog, 0);
        g.init_failed = false;
        let e = rc_assign(&mut g.init_error, guistrobj::ee_won_gstr_empty() as usize);
        let raw = g.prv.as_mut().map_or(null_mut(), |p| &mut **p as *mut GamePrv as *mut c_void);
        let st = g.prv.as_ref().map_or(0, |p| p.logics[4]);
        let st_rust = if st != 0 { logicshell::ee_won_logicshell_made_rust(st as *const c_void) as usize } else { 0 };
        (d, e, raw, st_rust)
    };
    rc_drop_val(old_dlg);
    rc_drop_val(old_err);
    if raw.is_null() {
        return;
    }
    if staging_rust != 0 {
        ee_won_staging_call(staging_rust as *mut EeWonStaging, EeWonStagingCall::Logout, null_mut(), null_mut(), 0, 0);
    }
    ee_won_lobbyprv_call(raw, Some(game_prv_host), EeWonLobbyPrvCall::Destroy, 0, 0);
    lobby_remove_event_hooks();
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
        ee_won_lobby_broadcast_lobby_event(100050, true);
    }
}

/// `LobbyBroadcastEvent(event, sendNow)`.
pub(crate) fn ee_won_lobby_broadcast_event(event: *mut c_void, send_now: bool) {
    let c = lobby_container();
    if c != 0 {
        crate::widgets::kcall(c as isize, EeWonCompCall::FireBroadcast, event as isize, isize::from(send_now));
    }
}

/// `LobbyBroadcastLobbyEvent(type, broadcast)`.
pub(crate) fn ee_won_lobby_broadcast_lobby_event(ty: i32, broadcast: bool) {
    let c = lobby_container();
    if c == 0 {
        return;
    }
    let ev = compobj::new_comp_event(0, ty, 0);
    rc(true, ev);
    crate::widgets::kcall(c as isize, EeWonCompCall::FireBroadcast, ev, isize::from(broadcast));
    rc(false, ev);
}

/// `LobbySendEventTo(event, target)`.
pub(crate) fn ee_won_lobby_send_event_to(event: *mut c_void, target: *mut c_void) {
    if event.is_null() {
        return;
    }
    rc(true, event as isize);
    let c = lobby_container();
    if c != 0 && !target.is_null() {
        if let Some(rec) = compobj::event_rec(event as isize) {
            // SAFETY: live event record
            unsafe {
                if (*rec).comp == 0 {
                    (*rec).comp = c as isize;
                }
                (*rec).broadcast = 1;
            }
        }
        crate::widgets::kcall(target as isize, EeWonCompCall::HandleEvent, event as isize, 0);
    }
    rc(false, event as isize);
}

/// `LobbyDispatchEvent(event)`.
#[allow(clippy::not_unsafe_ptr_arg_deref)]
pub(crate) fn ee_won_lobby_dispatch_event(event: *mut c_void) {
    if event.is_null() {
        return;
    }
    rc(true, event as isize);
    let c = lobby_container();
    if c != 0 {
        if let Some(rec) = compobj::event_rec(event as isize) {
            // SAFETY: live event record
            unsafe {
                if (*rec).comp == 0 {
                    (*rec).comp = c as isize;
                }
            }
        }
        // SAFETY: `event` is live
        unsafe { lobby_logic_event_hook(event) };
    }
    rc(false, event as isize);
}

fn screens_call(call: EeWonLobbyScreensCall, a: isize) -> isize {
    let c = lobby_container();
    if c == 0 {
        return 0;
    }
    ee_won_lobbyscreens_game_call(c as *mut c_void, call, a)
}

/// Screen queries and switches (`LobbyShow*`, `LobbyOn*`, `LobbyGet*`).
pub(crate) fn ee_won_lobby_show_lobby_tab() {
    let inet = screens_call(EeWonLobbyScreensCall::Screen, 1);
    if inet != 0 {
        ee_won_rootscreen_made_call(inet as *mut c_void, EeWonRootScreenCall::ShowLobbyTab, 0);
    }
}

fn login_screen_ctl_call(login: isize, call: EeWonLobbyCtlCall, a: isize) -> isize {
    if login == 0 {
        return 0;
    }
    ee_won_lobbyctl_of(login as *const c_void, u32::MAX).map_or(0, |ctl| ctl.call(call, a, 0, 0))
}

fn login_screen_call(call: EeWonLobbyCtlCall, a: isize) -> isize {
    let login = screens_call(EeWonLobbyScreensCall::Screen, 0);
    login_screen_ctl_call(login, call, a)
}

pub(crate) fn ee_won_lobby_show_login_page(page: i32) {
    login_screen_call(EeWonLobbyCtlCall::Page, page as isize);
}

pub(crate) fn login_screen_on_create_account() -> bool {
    let create = login_screen_call(EeWonLobbyCtlCall::Field, crate::netctl::LS_CREATE as isize);
    create != 0 && ee_won_gui::compmem::is_visible(create)
}

pub(crate) fn ee_won_lobby_on_internet_screen() -> bool {
    screens_call(EeWonLobbyScreensCall::OnInternet, 0) != 0
}

pub fn ee_won_lobby_on_lan_screen() -> bool {
    screens_call(EeWonLobbyScreensCall::OnLan, 0) != 0
}

/// Active tab id of `LanScreen`'s `TabCtrl` (`0 = LAN`, `1 = Direct Connect`, `2 = Game`, `3 = Options`, `4 = Help`).
pub(crate) fn lan_active_tab() -> i32 {
    let lan = screens_call(EeWonLobbyScreensCall::Screen, 2);
    if lan == 0 {
        return 0;
    }
    crate::rootscreen::cur_tab_id(lan).unwrap_or(0)
}

/// Switches `LanScreen`'s `TabCtrl` to `tab_id`.
pub(crate) fn lan_set_active_tab(tab_id: i32) {
    let lan = screens_call(EeWonLobbyScreensCall::Screen, 2);
    if lan != 0 {
        crate::rootscreen::set_cur_tab(lan, tab_id);
    }
}

/// The `HelpTab` (`GameBrowserCtrl`) component of `LanScreen` (`0` if unavailable).
pub(crate) fn lan_help_tab() -> isize {
    let lan = screens_call(EeWonLobbyScreensCall::Screen, 2);
    if lan == 0 {
        return 0;
    }
    crate::rootscreen::help_tab_component(lan).unwrap_or(0)
}

pub fn ee_won_lobby_on_login_screen() -> bool {
    screens_call(EeWonLobbyScreensCall::OnLogin, 0) != 0
}

pub fn ee_won_lobby_game_screen_type() -> i32 {
    screens_call(EeWonLobbyScreensCall::GameScreenType, 0) as i32
}

pub(crate) fn ee_won_lobby_color_scheme() -> *mut c_void {
    let c = lobby_container();
    if c == 0 {
        return null_mut();
    }
    crate::widgets::kcall(c as isize, EeWonCompCall::ColorScheme, 0, 0) as *mut c_void
}

pub fn ee_won_lobby_root_window() -> *mut c_void {
    let c = lobby_container();
    if c == 0 {
        return null_mut();
    }
    crate::widgets::kcall(c as isize, EeWonCompCall::RootWindow, 0, 0) as *mut c_void
}

pub(crate) fn ee_won_lobby_root() -> *mut c_void {
    lobby_container() as *mut c_void
}

pub(crate) fn ee_won_lobby_current_screen() -> *mut c_void {
    if ee_won_lobby_on_internet_screen() {
        return screens_call(EeWonLobbyScreensCall::Screen, 1) as *mut c_void;
    }
    if ee_won_lobby_on_lan_screen() {
        return screens_call(EeWonLobbyScreensCall::Screen, 2) as *mut c_void;
    }
    if ee_won_lobby_on_login_screen() {
        return screens_call(EeWonLobbyScreensCall::Screen, 0) as *mut c_void;
    }
    null_mut()
}

fn show_screen(call: EeWonLobbyScreensCall, idx: isize) {
    if !has_prv() {
        return;
    }
    screens_call(call, 0);
    let scr = screens_call(EeWonLobbyScreensCall::Screen, idx);
    if scr != 0 {
        let ev = compobj::new_comp_event(0, 100014, 0);
        crate::widgets::kcall(scr, EeWonCompCall::BroadcastDown, ev, 0);
    }
}

pub(crate) fn ee_won_lobby_show_internet_screen() {
    show_screen(EeWonLobbyScreensCall::ShowInternet, 1);
}

pub(crate) fn ee_won_lobby_show_lan_screen() {
    show_screen(EeWonLobbyScreensCall::ShowLan, 2);
}

pub(crate) fn ee_won_lobby_show_login_screen() {
    show_screen(EeWonLobbyScreensCall::ShowLogin, 0);
}

/// `LobbyGetRoomChatParser(flags)`.
pub(crate) fn ee_won_lobby_room_chat_parser(flags: i32) -> *mut c_void {
    let cp = lock().prv.as_ref().map_or(0, |p| p.chat_parser);
    if cp == 0 {
        return null_mut();
    }
    let clients = if ee_won_lobby_on_internet_screen() {
        lobbyprv::route_call(EeWonRouteLogicCall::ClientList, 0, 0).unwrap_or(0)
    } else if ee_won_lobby_on_lan_screen() {
        lan_logic().map_or(0, |r| r.call(EeWonLanCall::ClientList, null_mut(), null_mut(), 0, 0))
    } else {
        0
    };
    chatobj::with_parser_mut(cp as isize, |parser| parser.set_client_list(clients, flags));
    cp as *mut c_void
}

/// `LobbyOpenPopup(popup, flags, x, y)`.
pub(crate) fn ee_won_lobby_open_popup(popup: *mut c_void, flags: i32, x: i32, y: i32) {
    let c = lobby_container();
    if c == 0 {
        return;
    }
    let win = ee_won_lobby_root_window();
    if !win.is_null() {
        lobby_add_logic_listener(popup);
        let params = EeWonWmPopup {
            parent: 0,
            popup: popup as isize,
            input: 0,
            owner: c as isize,
            flags,
            x,
            y,
            avoid: Default::default(),
        };
        gamewin::open_popup(c as isize, params);
    }
}

/// `LobbyOpenRustPopup(kind, a, b, c)`.
pub(crate) fn ee_won_lobby_open_rust_popup(k: crate::lobbypopup::EeWonLobbyPopupKind, a: isize, b: isize, c: isize) {
    let popup = crate::lobbypopup::ee_won_lobbypopup_make(k, None);
    rc(true, popup as isize);
    if let Some(obj) = crate::lobbypopup::ee_won_lobbypopup_of(popup) {
        obj.call(crate::lobbypopup::EeWonLobbyPopupCall::Init, a, b, c);
    }
    ee_won_lobby_open_popup(popup, 0x23e7, -1, -1); // PopupFlag_StandardPopup
    rc(false, popup as isize);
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
pub(crate) fn ee_won_lobby_play_sound(sound: *mut c_void) {
    if has_prv() && ee_won_lobbyprv_get(EeWonLobbyPrvField::Suspended) == 0 && !sound.is_null() {
        // SAFETY: `sound` is a live `EeWonSound*`
        unsafe { ee_won_sound_call(sound as *mut EeWonSound, SoundCall::Play, 0) };
    }
}

/// `LobbyDoDialog(dialog)`.
pub(crate) fn ee_won_lobby_do_dialog(dialog: *mut c_void) -> i32 {
    lobbyprv::dlg_call(EeWonDlgLogicCall::DoDialog, dialog as isize, 0, 0).map_or(-1, |r| r as i32)
}

/// `LobbyDoErrorDialog(title, status)` (`title` is a `const GUIString*`): the status box with the status's text,
/// shown, not waited for (P3-6 step 2); its text given back once it has ended.
pub(crate) fn ee_won_lobby_do_error_dialog(title: *const c_void, status: i32) {
    if !has_prv() {
        return;
    }
    let text = crate::lobbytext::ee_won_lobby_status_string(status) as isize;
    let Some(d) = lobbyprv::dialog_logic() else {
        rc(false, text);
        return;
    };
    // the box reads the text's slot as it is set up
    let slot = std::ptr::from_ref(&text).expose_provenance() as isize;
    d.begin_status(
        title.expose_provenance() as isize,
        slot,
        false,
        Box::new(move || {
            rc(false, text);
        }),
    );
}

/// The file dialog's delete question (`LobbyMessageBoxYesNo` of its title and details, with the warning sound)
/// without the nested loop: `then` gets its result once it has ended (a No without a lobby). An external UI draws it
/// as the lobby's YesNo over the file dialog.
pub(crate) fn ask_file_delete(then: ee_won_gui::wmobj::DialogEnd) {
    let title = crate::eeresource::named(c"gEELobbyFileDialog_DeleteTitle");
    let details = crate::eeresource::named(c"gEELobbyFileDialog_DeleteDetails");
    let shown = crate::lanview::push_dialog_texts(
        crate::lanview::LobbyDialogKind::YesNo,
        crate::eeresource::named_text(c"gEELobbyFileDialog_DeleteTitle"),
        crate::eeresource::named_text(c"gEELobbyFileDialog_DeleteDetails"),
    );
    let end: ee_won_gui::wmobj::DialogEnd = Box::new(move |result| {
        drop(shown);
        then(result);
    });
    match lobbyprv::dialog_logic() {
        Some(d) => {
            d.begin_ok_cancel(title.expose_provenance() as isize, details.expose_provenance() as isize, true, true, end)
        }
        None => end(100002),
    }
}

/// `SafeGetDialog` + AddRef for `GlueHost`'s `FindConnectDialog` / `FindFileDialog`.
/// Finds a dialog of `kind` named `name` inside `config`, holding one reference.
pub(crate) fn find_dialog_held(
    config: *mut c_void,
    kind: crate::lobbydlg::EeWonLobbyDlgKind,
    name: &std::ffi::CStr,
    file: &std::ffi::CStr,
    line: i32,
) -> *mut c_void {
    let d = ee_won_gui::compcfg::game_child_component(config as isize, name.to_bytes());
    let r = crate::lobbydlg::ee_won_lobbydlg_of(d);
    if r.is_none_or(|dlg| dlg.kind() != kind) {
        ee_won_gui::compcfg::raise_missing(name.to_bytes(), file, line);
        return null_mut();
    }
    if !d.is_null() {
        rc(true, d as isize);
    }
    d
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

/// `LobbySetClientIgnored(client, ignored, roomSpec)`.
pub(crate) fn ee_won_lobby_set_client_ignored(client: *mut c_void, ignored: bool, room_spec: u32) {
    if !has_prv() || client.is_null() {
        return;
    }
    if (modelobj::get(client as isize, EeWonModelField::ClientIgnored) != 0) == ignored {
        return;
    }
    modelobj::set(client as isize, EeWonModelField::ClientIgnored, isize::from(ignored));
    let name = modelobj::text(client as isize, modelobj::ModelText::ClientName);
    persistobj::lobby_call_text1(EeWonPersistCall::SetIgnored, name.units(), i64::from(ignored));
    let ev =
        crate::ctlgame::new_event(100031, EeWonLobbyEvtKind::ClientChanged, &[client as isize, room_spec as isize, 2]);
    ee_won_lobby_broadcast_event(ev as *mut c_void, true);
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
    // SAFETY: `lobbyrun.rs` answers all ops in Rust in the game
    crate::lobbyrun::ee_won_lobbyrun_call(None, crate::lobbyrun::EeWonRunCall::Exit, status as isize);
}

/// `LobbyGetContainer()` C++ entry.
pub(crate) fn ee_won_lobby_get_container() -> *mut c_void {
    // SAFETY: `errscreen.rs` answers all ops in Rust in the game
    crate::errscreen::ee_won_lobby_error_container(None) as *mut c_void
}

/// `GetMyLobbyPlayer()` C++ entry.
pub(crate) fn ee_won_lobby_my_player() -> *mut c_void {
    crate::netdisp::ee_won_netdisp_call(None, crate::netdisp::EeWonNetDispCall::MyPlayer, 0, 0) as *mut c_void
}

/// `ee_won_lobbyprv_game_op`: answers `ErrorScreenHost`, `RunHost`, and `NetHost` ops in Rust.
pub(crate) fn errscreen_op(op: crate::errscreen::EeWonErrScreenOp) -> Option<isize> {
    use crate::errscreen::EeWonErrScreenOp as O;
    if !compobj::is_real_game() {
        return None;
    }
    Some(match op {
        O::PrvExists => isize::from(has_prv()),
        O::PrvContainer => lobby_container() as isize,
        O::InitFailed => isize::from(init_failed()),
        O::FailureExists => isize::from(failure_dialog() != 0),
        O::FailureGet => failure_dialog() as isize,
        O::InitError => init_error_data() as isize,
        O::FailureSet => {
            set_failure_dialog(crate::errscreen::ee_won_lobby_error_dialog() as usize);
            0
        }
        _ => return None,
    })
}

pub(crate) fn run_op(op: crate::lobbyrun::EeWonRunOp, a: isize) -> Option<isize> {
    use crate::lobbyrun::EeWonRunOp as O;
    if !compobj::is_real_game() {
        return None;
    }
    Some(match op {
        O::InitFailedWithDialog => isize::from(init_failed() && failure_dialog() != 0),
        O::FailureWindow => crate::widgets::kcall(failure_dialog() as isize, EeWonCompCall::RootWindow, 0, 0),
        O::WindowRunFailureDialog => {
            let wm = gamewin::ee_won_wm_default() as isize;
            if wm != 0 {
                gamewin::made::call(wm, EeWonWmCall::DoDialog, a, failure_dialog() as isize)
            } else {
                0
            }
        }
        O::HasData => isize::from(has_prv()),
        O::BroadcastLobbyEvent => {
            ee_won_lobby_broadcast_lobby_event(a as i32, true);
            0
        }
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
    if !compobj::is_real_game() {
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

static EE_LOBBY_BYTES: Mutex<Vec<u8>> = Mutex::new(Vec::new());
static DLG_NEW_WINDOW: Mutex<usize> = Mutex::new(0);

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

/// Remaining `LobbyCtrlHost` ops answered in Rust (`ctlgame.rs::ctl_op` delegates here).
pub(crate) fn ctl_op(op: crate::lobbyctl::EeWonLobbyCtlOp, a: isize, b: isize) -> Option<isize> {
    use crate::lobbyctl::EeWonLobbyCtlOp as O;
    if !compobj::is_real_game() {
        return None;
    }
    Some(match op {
        O::BroadcastWhisper => {
            let name = crate::lobbytext::GuiText::new(&modelobj::text(a, modelobj::ModelText::ClientName));
            let ev = crate::ctlgame::new_event(
                crate::lobbyids::LobbyEvent_SetChatInput,
                EeWonLobbyEvtKind::SetChatInput,
                &[2, name.data(), b as i32 as isize, 0],
            );
            ee_won_lobby_broadcast_event(ev as *mut c_void, true);
            0
        }
        O::BroadcastLobbyEvent => {
            ee_won_lobby_broadcast_lobby_event(a as i32, b != 0);
            0
        }
        O::ResetNetworkAdapter => {
            let addr = persistobj::lobby_call_num(EeWonPersistCall::NetworkAdapter, 0, 0) as i32;
            ee_won_lobby_set_network_adapter(addr);
            0
        }
        O::CurrentScreen => ee_won_lobby_current_screen() as isize,
        O::OnLoginScreen => isize::from(ee_won_lobby_on_login_screen()),
        O::OnLanScreen => isize::from(ee_won_lobby_on_lan_screen()),
        O::IconSetRes => {
            ee_won_gui::compmade::ee_won_image_comp_set(a as *mut c_void, resource::image(b as usize) as *mut c_void);
            0
        }
        O::MyPlayerReady => {
            let p = ee_won_lobby_my_player() as isize;
            if p != 0 {
                isize::from(modelobj::get(p, EeWonModelField::PlayerReady) != 0)
            } else {
                0
            }
        }
        O::BytesOfHttpDocSys => {
            *EE_LOBBY_BYTES.lock().unwrap_or_else(|e| e.into_inner()) = host_bytes(
                a,
                ee_won_net::httpdoc::EE_WON_HTTPDOC_PATH,
                ee_won_net::httpdoc::EeWonHttpDocOwner::HTTPDocOwner_Sys as isize,
            );
            0
        }
        O::BytesOfHttpDocGame => {
            *EE_LOBBY_BYTES.lock().unwrap_or_else(|e| e.into_inner()) = host_bytes(
                a,
                ee_won_net::httpdoc::EE_WON_HTTPDOC_PATH,
                ee_won_net::httpdoc::EeWonHttpDocOwner::HTTPDocOwner_Game as isize,
            );
            0
        }
        O::BytesLen => EE_LOBBY_BYTES.lock().unwrap_or_else(|e| e.into_inner()).len() as isize,
        O::BytesCopy => {
            let bytes = EE_LOBBY_BYTES.lock().unwrap_or_else(|e| e.into_inner());
            let n = (b as usize).min(bytes.len());
            if a != 0 && n > 0 {
                // SAFETY: caller's destination buffer of at least `n` bytes
                unsafe { std::ptr::copy_nonoverlapping(bytes.as_ptr(), a as *mut u8, n) };
            }
            0
        }
        O::BytesDrop => {
            EE_LOBBY_BYTES.lock().unwrap_or_else(|e| e.into_inner()).clear();
            0
        }
        O::RoomChatParser => ee_won_lobby_room_chat_parser(a as i32) as isize,
        O::AuthContext => ee_won_lobby_auth_context() as isize,
        O::InputSetAuthName => {
            let units = auth_login_units(b, 1);
            let u16s: Vec<u16> = units.iter().map(|&u| u as u16).collect();
            if let Some(inp) = crate::widgets::input(a) {
                inp.call(ee_won_gui::inputobj::EeWonInputCall::SetText, u16s.as_ptr() as isize, u16s.len() as isize, 1);
            }
            0
        }
        O::AuthPassword => {
            let units = auth_login_units(a, 2);
            let g = guistrobj::gstr_from_units(&units);
            // SAFETY: fresh text; caller expects 1 ref (Held)
            unsafe { guistrobj::gstr_ref(g) };
            g as isize
        }
        O::HttpDocIsMotd => {
            let h = host_of(a);
            if h.is_null() {
                0
            } else {
                // SAFETY: live `EeWonHostOp*`
                isize::from(
                    unsafe { ee_won_net::hostop::ee_won_hostop_num(h, ee_won_net::httpdoc::EE_WON_HTTPDOC_TYPE, 0) }
                        == ee_won_net::httpdoc::EeWonHttpDocType::HTTPDocType_MOTD as i64,
                )
            }
        }
        _ => return None,
    })
}

/// Remaining `LobbyDialogHost` ops answered in Rust (`lobbydlg.rs::op` delegates here).
pub(crate) fn dlg_op(dialog: isize, op: crate::lobbydlg::EeWonLobbyDlgOp, a: isize, b: isize) -> Option<isize> {
    use crate::lobbydlg::EeWonLobbyDlgOp as O;
    if !compobj::is_real_game() {
        return None;
    }
    Some(match op {
        O::RootWidth => ee_won_gui::compmem::width(lobby_container() as isize) as isize,
        O::RootHeight => ee_won_gui::compmem::height(lobby_container() as isize) as isize,
        O::BrowserShowTou => {
            let sys = tou_path(0);
            let game = tou_path(1);
            if let Some(br) = ee_won_gui::browserobj::lookup(a) {
                br.call(
                    ee_won_gui::browserobj::EeWonBrowserCall::ShowFiles,
                    sys.as_ptr() as isize,
                    sys.len() as isize,
                    game.as_ptr() as isize,
                    game.len() as isize,
                    0,
                );
            }
            0
        }
        O::HttpDocType => {
            let op_ptr = lobbyevt::shell_get(a, lobbyevt::EeWonLobbyEvtField::Op);
            let h = host_of(op_ptr);
            if h.is_null() {
                0
            } else {
                // SAFETY: live `EeWonHostOp*`
                unsafe {
                    ee_won_net::hostop::ee_won_hostop_num(h, ee_won_net::httpdoc::EE_WON_HTTPDOC_TYPE, 0) as isize
                }
            }
        }
        O::IdsClear => {
            if a != 0 {
                // SAFETY: `a` is `&mut Vec<u32>` from `logicshell.rs::route_op(BadUserIds)`
                unsafe { (&mut *(a as *mut Vec<u32>)).clear() };
            }
            0
        }
        O::IdsPush => {
            if a != 0 {
                // SAFETY: `a` is `&mut Vec<u32>` from `logicshell.rs::route_op(BadUserIds)`
                unsafe { (&mut *(a as *mut Vec<u32>)).push(b as u32) };
            }
            0
        }
        O::CreditsPlace => {
            let parent = ee_won_gui::compmem::parent(b);
            let left = if parent != 0 { ee_won_gui::compmem::left(parent) } else { 0 };
            let top = if parent != 0 { ee_won_gui::compmem::top(parent) } else { 0 };
            ee_won_gui::layoutobj::add_child(dialog, a, 0x5003, b, left, top, 0, 0);
            0
        }
        O::DefaultFontStringWidth => {
            let wm = gamewin::ee_won_wm_default() as isize;
            let font = if wm != 0 { gamewin::made::call(wm, EeWonWmCall::GetDefaultFont, 0, 0) } else { 0 };
            if font == 0 || a == 0 {
                0
            } else {
                // SAFETY: `a` is `const GUIString*` (its first word is `GUIStringData*`)
                let data = unsafe { *(a as *const isize) };
                crate::widgets::font_string_width(ee_won_gui::platfont::made_plat_font(font).as_ref(), data)
            }
        }
        O::DoDialog => ee_won_lobby_do_dialog(dialog as *mut c_void) as isize,
        O::EndDialog => {
            let wm = gamewin::ee_won_wm_default() as isize;
            if let Some(w) = gamewin::made::wm_obj(wm) {
                w.call(EeWonWmCall::EndDialog, b as i32 as isize, a, dialog, 0);
            }
            0
        }
        _ => return None,
    })
}

/// `DialogLogicHost` ops answered in Rust (`dlglogic.rs::op` delegates here).
pub(crate) fn dlglogic_op(op: crate::dlglogic::EeWonDlgLogicOp, a: isize, b: isize, c: isize) -> Option<isize> {
    use crate::dlglogic::EeWonDlgLogicOp as O;
    use crate::lobbydlg::EeWonLobbyDlgKind as DK;
    use ee_won_gui::winobj::{EeWonWinCall, EeWonWinField};
    if !compobj::is_real_game() {
        return None;
    }
    Some(match op {
        O::FindOkCancel | O::FindStatus => {
            let (kind, name, line) = if op == O::FindStatus {
                (DK::Status, c"StatusDialog", 49)
            } else {
                (DK::OkCancel, c"OkCancelDialog", 48)
            };
            let d = ee_won_gui::compcfg::game_child_component(a, name.to_bytes());
            let r = crate::lobbydlg::ee_won_lobbydlg_of(d);
            if r.is_none_or(|dlg| dlg.kind() != kind) {
                ee_won_gui::compcfg::raise_missing(name.to_bytes(), c"DialogLogic.cpp", line);
                return Some(0);
            }
            if !d.is_null() {
                rc(true, d as isize);
            }
            d as isize
        }
        O::EndDialog => {
            let wm = gamewin::ee_won_wm_default() as isize;
            if let Some(w) = gamewin::made::wm_obj(wm) {
                w.call(EeWonWmCall::EndDialog, -1, 0, a, 0);
            }
            0
        }
        O::LobbyRoot => lobby_container() as isize,
        O::RootWindow => ee_won_lobby_root_window() as isize,
        O::WindowClose => {
            if let Some(p) = gamewin::parts(a) {
                p.win.call(EeWonWinCall::Close, 0, 0);
            }
            0
        }
        O::SetClientSize => {
            if let Some(p) = gamewin::parts(a) {
                p.win.call(EeWonWinCall::SetClientSize, b as i32 as isize, c as i32 as isize);
            }
            0
        }
        O::WindowRoot => gamewin::parts(a).map_or(0, |p| p.root),
        O::WindowCenter => {
            if let Some(p) = gamewin::parts(a) {
                p.win.call(EeWonWinCall::Center, 1, 0);
            }
            0
        }
        O::CenterLayout => {
            ee_won_gui::layoutobj::add_center(a, &[b], true, true);
            0
        }
        O::WindowShow => {
            if let Some(p) = gamewin::parts(a) {
                p.win.call(EeWonWinCall::Show, 1, 0);
            }
            0
        }
        O::RunDialog => {
            let wm = gamewin::ee_won_wm_default() as isize;
            if wm != 0 {
                gamewin::made::call(wm, EeWonWmCall::DoDialog, a, b)
            } else {
                0
            }
        }
        O::SoundEffects => {
            let r = persistobj::lobby_call_num(
                EeWonPersistCall::Flag,
                crate::prefsobj::EeWonPrefsFlag::LobbySoundEffects as i64,
                0,
            );
            isize::from(r != 0)
        }
        O::PlayErrorSound => {
            ee_won_lobby_play_sound(resource::sound(EeWonLobbyRes::LobbyGlobal_Error_Sound as usize) as *mut c_void);
            0
        }
        O::WmDefault => gamewin::ee_won_wm_default() as isize,
        O::WmPopupsOf => isize::from(
            gamewin::made::call(a, EeWonWmCall::GetField, ee_won_gui::wmobj::EeWonWmField::OwnWindow as isize, 0) != 0,
        ),
        O::NewWindowMake => {
            let w = gamewin::ee_won_win_made_new() as usize;
            let old = {
                let mut g = DLG_NEW_WINDOW.lock().unwrap_or_else(|e| e.into_inner());
                rc_assign(&mut g, w)
            };
            rc_drop_val(old);
            0
        }
        O::NewWindowOneComponent => {
            let w = *DLG_NEW_WINDOW.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(p) = gamewin::parts(w as isize) {
                p.win.call(EeWonWinCall::SetField, EeWonWinField::OneComponent as isize, 1);
            }
            0
        }
        O::NewWindowGet => *DLG_NEW_WINDOW.lock().unwrap_or_else(|e| e.into_inner()) as isize,
        O::NewWindowDrop => {
            let old = {
                let mut g = DLG_NEW_WINDOW.lock().unwrap_or_else(|e| e.into_inner());
                rc_assign(&mut g, 0)
            };
            rc_drop_val(old);
            0
        }
        O::WindowSetParent => {
            if let Some(p) = gamewin::parts(a) {
                p.win.call(EeWonWinCall::SetParent, b, 0);
            }
            0
        }
        O::WindowSetPopupStyle => {
            if let Some(p) = gamewin::parts(a) {
                p.win.call(EeWonWinCall::SetField, EeWonWinField::Style as isize, 0x22);
            }
            0
        }
        O::WindowCreatePopup => {
            if let Some(pw) = gamewin::parts(a).and_then(|p| p.plat) {
                let rect: [i32; 4] = [0, 0, 100, 100];
                pw.call(ee_won_gui::platwin::EeWonPlatWinCall::Create, rect.as_ptr() as isize, 0, 0, 0);
            }
            0
        }
        O::WindowListenRoot => {
            if let Some(p) = gamewin::parts(a) {
                lobby_add_logic_listener(p.root as *mut c_void);
            }
            0
        }
        O::WindowRootSetScheme => {
            if let Some(p) = gamewin::parts(a) {
                crate::widgets::kcall(p.root, EeWonCompCall::SetColorScheme, ee_won_lobby_color_scheme() as isize, 0);
            }
            0
        }
        O::InvalidateRect => {
            crate::widgets::kcall(a, EeWonCompCall::InvalidateRect, b, 0);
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
