//! `EEARust.cpp` host (`ee_screenscpp_ga`) answered directly in Rust (sim round 4).
#![allow(clippy::unnecessary_cast, clippy::not_unsafe_ptr_arg_deref, clippy::missing_safety_doc)]
#![cfg_attr(test, allow(unused_imports, dead_code, unused_variables))]

use core::cell::RefCell;
use core::ffi::{c_char, c_void};
use core::mem::offset_of;
use core::ptr::{addr_of, addr_of_mut, null_mut};

use ee_base::fs::spec::EeFsSpec;
use ee_base::math::types::{Ge2DPoint, Ge3DPoint, GeRectangle};
use ee_base::time::{
    ee_time_get, ee_time_poll_is_running, ee_time_poll_poll, ee_time_poll_start, ee_time_poll_stop, EeTimePoll,
};
use ee_base::ustring::{EeUStringObj, EeUWideStringObj};

use crate::gamecpp::global_objects as gobj;
use crate::gamecpp::records::{self as rec};
use crate::gamecpp::P;

/// `EEAction` base (no vtable, `UReferenceCounter` + `mIsUndoable` + `mClass`).
#[repr(C)]
pub(crate) struct EeActionHead {
    pub ref_kind: usize,
    pub references: u32,
    pub _pad: u32,
    pub is_undoable: bool,
    pub class: u8,
}

/// `EEARust` layout (no vtable, Rust-allocated via [`ga_new`]).
#[repr(C)]
pub(crate) struct EeARustObj {
    pub action: EeActionHead,
    pub fields: crate::screens::game_actions::EeScreensGaFields,
    pub point: Ge2DPoint,
    pub edges: GeRectangle,
    pub poll: EeTimePoll,
    pub text: EeUWideStringObj,
    pub player_name: EeUWideStringObj,
    pub game_name: EeUWideStringObj,
    pub file_name: EeUStringObj,
    pub description: EeUStringObj,
    pub name: EeUStringObj,
    pub detected_name: EeUWideStringObj,
    pub players: Vec<u32>,
}

const _: () = {
    assert!(offset_of!(EeARustObj, fields) == offset_of!(crate::screens::actions::RustAction, ga));
    assert!(offset_of!(EeActionHead, ref_kind) == 0);
    assert!(offset_of!(EeActionHead, references) == core::mem::size_of::<usize>());
};

unsafe fn ga_delete(object: *mut c_void) {
    let mut b = Box::from_raw(object as *mut EeARustObj);
    #[cfg(not(test))]
    crate::screens::game_actions_ffi::ee_screens_ga_free(&mut *addr_of_mut!(b.fields));
    b.detected_name.free();
    b.name.free();
    b.description.free();
    b.file_name.free();
    b.game_name.free();
    b.player_name.free();
    b.text.free();
}

/// Allocates a new `EEARust` (`EeRefKind::ActionRust`) in Rust (replaces C++ `ee_screenscpp_ga_new`).
pub(crate) fn ga_new(kind: u32) -> *mut c_void {
    // SAFETY: zero-initializing plain POD structs and initializing fresh boxed fields
    unsafe {
        let ref_kind =
            ee_base::util::refcount::ee_ref_kind_rust(ee_base::util::refcount::EeRefKind::ActionRust, ga_delete);
        let mut poll: EeTimePoll = core::mem::zeroed();
        ee_base::time::ee_time_poll_init(&mut poll, 10, 0, false);
        let obj = Box::new(EeARustObj {
            action: EeActionHead { ref_kind, references: 1, _pad: 0, is_undoable: false, class: 0 },
            fields: core::mem::zeroed(),
            point: core::mem::zeroed(),
            edges: core::mem::zeroed(),
            poll,
            text: EeUWideStringObj::new(),
            player_name: EeUWideStringObj::new(),
            game_name: EeUWideStringObj::new(),
            file_name: EeUStringObj::new(),
            description: EeUStringObj::new(),
            name: EeUStringObj::new(),
            detected_name: EeUWideStringObj::new(),
            players: Vec::new(),
        });
        let p = Box::into_raw(obj);
        #[cfg(not(test))]
        crate::screens::game_actions_ffi::ee_screens_ga_init(&mut *addr_of_mut!((*p).fields), kind);
        #[cfg(test)]
        let _ = kind;
        p.cast()
    }
}

/// Allocates an `EEAResetAllPlayerInfo` (`EEARust(EE_SCREENS_GA_RESET_PLAYERS)` with `players`).
pub(crate) unsafe fn reset_players_new(players: &[u32]) -> usize {
    let p = ga_new(crate::screens::game_actions::EE_SCREENS_GA_RESET_PLAYERS) as *mut EeARustObj;
    (&mut *p).players.extend_from_slice(players);
    p as usize
}

/// `FSMemoryFile` layout (`lle/FSFileSpec.h`, no vtable).
#[repr(C)]
struct FsMemoryFileObj {
    spec: EeFsSpec,
    temp_name: EeUStringObj,
    state: *mut c_void,
    owns_state: bool,
}

fn ga_obj(r: *mut c_void) -> *mut EeARustObj {
    (r as usize - offset_of!(EeARustObj, fields)) as *mut EeARustObj
}

fn cstr_bytes(p: *const c_char) -> &'static [u8] {
    crate::gamecpp::cstr_bytes(p)
}

fn set_spec_file_bytes(spec: *mut EeFsSpec, bytes: &[u8]) {
    crate::gamecpp::records::ref_mut(spec).file.assign_bytes(bytes);
}

/// cbindgen:ignore
#[cfg(not(test))]
mod sys {
    pub(crate) use crate::screens::actions_ffi::ee_screens_actions_post;
    pub(crate) use crate::screens::civ_whole_ffi::ee_screens_civ_apply_file;
    pub(crate) use crate::screens::single_player_ffi::ee_screens_valid_name;

    pub(crate) use ee_render::gfx::ffi_manager::ee_gfx_manager_find;
    pub(crate) use ee_render::gfx::geffect_table::ee_gfx_geffect_get;
    pub(crate) use ee_sim::combat::cg_query::ee_units_cgq_is_seen_by;
    pub(crate) use ee_sim::units::eu_body::game::ee_units_eu_can_gather;
    pub(crate) use ee_sim::units::player_econ::game::ee_units_player_econ;
    pub(crate) use ee_sim::units::player_events::ee_units_events_next;
    pub(crate) use ee_sim::units::uck_dispatch::game::ee_units_uck_dispatch;
    pub(crate) use ee_sim::units::uu_fill::game::ee_units_lf_can_heal;
}

#[repr(C)]
struct NeCommsObj {
    comms: ee_net::net::ffi_comms::EeNetComms,
    server: ee_net::net::ffi_server::EeNetServer,
    client: ee_net::net::ffi_client::EeNetClient,
}

#[derive(Default)]
struct GaScratch {
    msg: Vec<u8>,
    fmt: Vec<u8>,
    addr: Vec<u8>,
}

thread_local! {
    static GA_FARMERS: RefCell<Vec<u64>> = const { RefCell::new(Vec::new()) };
    static GA_SCRATCH: RefCell<GaScratch> = RefCell::new(GaScratch::default());
}

fn ga_comms() -> *const NeCommsObj {
    crate::gamecpp::globals::get!(gCommunications) as *const NeCommsObj
}

fn ga_format_s(fmt: &[u8], arg: &[u8]) -> Vec<u8> {
    let mut out = Vec::with_capacity(fmt.len() + arg.len() + 1);
    let mut replaced = false;
    let mut idx = 0;
    while idx < fmt.len() {
        if !replaced && idx + 1 < fmt.len() && fmt[idx] == b'%' && fmt[idx + 1] == b's' {
            out.extend_from_slice(arg);
            replaced = true;
            idx += 2;
        } else {
            out.push(fmt[idx]);
            idx += 1;
        }
    }
    out.push(0);
    out
}

unsafe fn ga_sink_ustring(ctx: *mut c_void, data: *const u8, len: usize) {
    let bytes = if !data.is_null() && len > 0 { core::slice::from_raw_parts(data, len) } else { &[] };
    (*(ctx as *mut EeUStringObj)).assign_bytes(bytes);
}

unsafe fn ga_sink_uwstring(ctx: *mut c_void, data: *const u8, len: usize) {
    let bytes = if !data.is_null() && len > 0 { core::slice::from_raw_parts(data, len) } else { &[] };
    (*(ctx as *mut EeUWideStringObj)).assign_bytes(bytes);
}

const fn ga_k(op: u32, field: i64) -> u32 {
    (op << 8) | (field as u32)
}

fn as_unit(p: *mut c_void, is_complex: i64) -> usize {
    let _ = is_complex;
    p as usize
}

fn as_complex(p: *mut c_void, is_complex: i64) -> usize {
    if is_complex != 0 {
        p as usize
    } else if !p.is_null() {
        rec::complex_of(p as usize)
    } else {
        0
    }
}

/// `ee_screenscpp_ga` (was `EEARust.cpp`).
/// cbindgen:ignore
#[allow(unused_variables)]
pub unsafe fn ga(op: u32, r: *mut c_void, p: *mut c_void, i: *mut i64, f: *mut f32) -> i64 {
    use crate::screens::game_actions::*;
    use crate::screens::game_actions_host::*;
    let iv = |idx: usize| *i.add(idx);
    let fv = |idx: usize| *f.add(idx);
    let cur_pl = || rec::g_player(rec::g_fields().mCurrentPlayer as usize);
    match op {
        EE_SCREENS_GA_OP_SEND | EE_SCREENS_GAH_N_INPUT => {
            crate::gamecpp::net::global().local_input(p, 0xff);
            0
        }
        EE_SCREENS_GA_OP_MESSAGE_RELEASE => {
            crate::lle::nemsg::release(p as P);
            0
        }
        EE_SCREENS_GA_OP_SAVED_GROUP_RESET => {
            crate::gamecpp::msg_direct::statistics_record(cur_pl(), 1, 0x15, 1);
            0
        }
        EE_SCREENS_GA_OP_PICK => {
            #[cfg(not(test))]
            {
                let pt = [fv(0), fv(1)];
                crate::gamecpp::picker::ee_gamecpp_picker_pick(
                    crate::gamecpp::picker::unit_picker() as *mut c_void,
                    pt.as_ptr(),
                    0,
                    iv(0) != 0,
                ) as usize as i64
            }
            #[cfg(test)]
            0
        }
        EE_SCREENS_GA_OP_CAN_GATHER => {
            #[cfg(not(test))]
            {
                let other = iv(0) as usize;
                let rts = rec::rts(other);
                i64::from(
                    sys::ee_units_eu_can_gather(p, other as *mut c_void, rts.mTileX as i64, rts.mTileY as i64, 0, 0)
                        != 0,
                )
            }
            #[cfg(test)]
            0
        }
        EE_SCREENS_GA_OP_CAN_HEAL => {
            #[cfg(not(test))]
            {
                i64::from(sys::ee_units_lf_can_heal(p as usize as u64, iv(0) as u64) != 0)
            }
            #[cfg(test)]
            0
        }
        x if x == ga_k(EE_SCREENS_GA_OP_UNIT, EE_SCREENS_GA_U_PROTECTED) => {
            let cx = rec::cx(as_complex(p, iv(1)));
            i64::from(cx.mIsDisabled && (cx.mDisabledReason == 0x1a || cx.mDisabledReason == 0x1c))
        }
        x if x == ga_k(EE_SCREENS_GA_OP_UNIT, EE_SCREENS_GA_U_SEEN) => {
            #[cfg(not(test))]
            {
                i64::from(sys::ee_units_cgq_is_seen_by(as_unit(p, iv(1)) as u64, cur_pl() as u64, true))
            }
            #[cfg(test)]
            0
        }
        x if x == ga_k(EE_SCREENS_GA_OP_UNIT, EE_SCREENS_GA_U_IMPROVEMENT_LEVEL) => {
            let stats = ee_sim::ids::StatsHandle::opt_raw(rec::un(as_unit(p, iv(1))).mStats);
            (*(stats as *const ee_sim::world::UnitClassUpgrade)).levels()[iv(2) as usize] as i64
        }
        x if x == ga_k(EE_SCREENS_GA_OP_CLASS, EE_SCREENS_GA_C_LAND_BUILDING) => {
            #[cfg(not(test))]
            {
                let cls = rec::unit_class(as_unit(p, iv(1)));
                i64::from(
                    sys::ee_units_uck_dispatch(
                        ee_sim::units::cls_dispatch::EE_UNITS_BODY_IS_LAND_BUILDING,
                        core::ptr::with_exposed_provenance_mut(cls),
                        null_mut(),
                        0,
                        0,
                        0,
                        null_mut(),
                    ) != 0,
                )
            }
            #[cfg(test)]
            0
        }
        EE_SCREENS_GAH_P_EVENT => {
            #[cfg(not(test))]
            {
                let next = crate::sim_world::with_world_mut(|w| {
                    w.player_by_handle_mut(cur_pl() as u64)
                        .and_then(|pl| pl.events.events.as_deref_mut())
                        .and_then(sys::ee_units_events_next)
                });
                let xy = i.add(1) as *mut i32;
                match next {
                    Some((x, y)) => {
                        *xy = x;
                        *xy.add(1) = y;
                        1
                    }
                    None => {
                        *xy = 0;
                        *xy.add(1) = 0;
                        0
                    }
                }
            }
            #[cfg(test)]
            0
        }
        EE_SCREENS_GAH_PT_CALL => {
            let pt = [fv(0), fv(1)];
            let tile_out = i.add(1) as *mut *mut c_void;
            let x_out = i.add(2) as *mut i32;
            let y_out = i.add(3) as *mut i32;
            i64::from(crate::gamecpp::utilities::ee_gamecpp_point_tile_xy(
                pt.as_ptr().cast(),
                tile_out,
                x_out,
                y_out,
                iv(0) != 0,
            ))
        }
        x if x == ga_k(EE_SCREENS_GA_OP_TILE, EE_SCREENS_GA_T_DOPPEL_COUNT) => {
            crate::gamecpp::map::tile_doppelgangers(p as usize).len() as i64
        }
        x if x == ga_k(EE_SCREENS_GA_OP_TILE, EE_SCREENS_GA_T_DOPPEL_PLAYER) => {
            let dop = crate::gamecpp::map::tile_doppelgangers(p as usize)[iv(1) as usize];
            rec::unit_player(rec::dop::unit(dop)) as i64
        }
        x if x == ga_k(EE_SCREENS_GA_OP_TILE, EE_SCREENS_GA_T_DOPPEL_UNIT) => {
            let dop = crate::gamecpp::map::tile_doppelgangers(p as usize)[iv(1) as usize];
            rec::dop::unit(dop) as i64
        }
        EE_SCREENS_GAH_FD_CLEAR => {
            GA_FARMERS.with(|v| v.borrow_mut().clear());
            0
        }
        EE_SCREENS_GAH_FD_FILL => {
            #[cfg(not(test))]
            {
                let (_, v) = ee_sim::units::uu_ffi::farm_drop_sites(p as usize as u64);
                GA_FARMERS.with(|s| s.borrow_mut().extend(v));
            }
            0
        }
        EE_SCREENS_GAH_FD_SIZE => GA_FARMERS.with(|v| v.borrow().len() as i64),
        EE_SCREENS_GAH_FD_FIRST_ID => GA_FARMERS.with(|v| rec::rts(v.borrow()[0] as usize).mUnitID as i64),
        EE_SCREENS_GAH_M_CLOSEST => {
            let pt = Ge3DPoint { x: fv(0), y: fv(1), z: fv(2) };
            let (x, y) = crate::gamecpp::rast::terrain_of(rec::g_rts().mMap as P).closest_tile_to_point(pt);
            (*(i.add(1) as *mut i32), *(i.add(2) as *mut i32)) = (x, y);
            0
        }
        EE_SCREENS_GAH_FX_CREATE => {
            #[cfg(not(test))]
            {
                let pt = Ge3DPoint { x: fv(0), y: fv(1), z: fv(2) };
                let geff = sys::ee_gfx_geffect_get(iv(0) as u32);
                crate::gamecpp::fx_world::ee_gamecpp_fw_unit_to_point(
                    crate::gamecpp::fx_world::current(),
                    p,
                    &pt,
                    geff,
                    i.add(1) as *mut u32,
                    0,
                );
            }
            0
        }
        EE_SCREENS_GAH_FX_LOCAL => {
            #[cfg(not(test))]
            {
                let handle = *(i.add(2) as *const u32);
                let eff = sys::ee_gfx_manager_find(crate::gamecpp::fx_world::current().cast(), handle);
                let rec_ptr = *(eff as *const *mut c_void);
                crate::gamecpp::fx_world::ee_gamecpp_fw_set_local(rec_ptr.cast(), iv(1) as i32);
            }
            0
        }
        // ---- Sim Round 6: cases ported from Empire Earth.cpp ee_screenscpp_ga_cpp
        EE_SCREENS_GA_OP_POST => {
            #[cfg(not(test))]
            sys::ee_screens_actions_post(ga_obj(r).cast());
            0
        }
        EE_SCREENS_GA_OP_ACTION => ga_obj(r) as usize as i64,
        x if x == ga_k(EE_SCREENS_GA_OP_MINI_MAP, EE_SCREENS_GA_MM_APPLY) => {
            #[cfg(not(test))]
            {
                let pt = (*ga_obj(r)).point;
                let m = crate::gamecpp::global_objects::minimap_transformation().m;
                let out = f as *mut Ge2DPoint;
                (*out).x = pt.y * m[0][1] + pt.x * m[0][0] + m[0][3];
                (*out).y = pt.x * m[1][0] + pt.y * m[1][1] + m[1][3];
            }
            0
        }
        x if x == ga_k(EE_SCREENS_GA_OP_SCROLL, EE_SCREENS_GA_S_EDGES) => {
            *(f as *mut GeRectangle) = (*ga_obj(r)).edges;
            0
        }
        x if x == ga_k(EE_SCREENS_GA_OP_SCROLL, EE_SCREENS_GA_S_POLL_RUNNING) => {
            i64::from(ee_time_poll_is_running(&(*ga_obj(r)).poll))
        }
        x if x == ga_k(EE_SCREENS_GA_OP_SCROLL, EE_SCREENS_GA_S_POLL) => {
            ee_time_poll_poll(&mut (*ga_obj(r)).poll) as i64
        }
        x if x == ga_k(EE_SCREENS_GA_OP_SCROLL, EE_SCREENS_GA_S_POLL_START) => {
            ee_time_poll_start(&mut (*ga_obj(r)).poll);
            0
        }
        x if x == ga_k(EE_SCREENS_GA_OP_SCROLL, EE_SCREENS_GA_S_POLL_STOP) => {
            ee_time_poll_stop(&mut (*ga_obj(r)).poll);
            0
        }
        x if x == ga_k(EE_SCREENS_GA_OP_NET, EE_SCREENS_GA_N_VALID_NAME) => {
            #[cfg(not(test))]
            {
                let a = ga_obj(r);
                let ws = if iv(1) != 0 { &(*a).game_name } else { &(*a).player_name };
                i64::from(sys::ee_screens_valid_name(ws.string(), ws.length()))
            }
            #[cfg(test)]
            0
        }
        EE_SCREENS_GAH_N_PLAYER_NAME => {
            let dst = gobj::gPlayerName.0 as *mut EeUWideStringObj;
            (*dst).assign(&(*ga_obj(r)).player_name);
            0
        }
        EE_SCREENS_GAH_N_HOST_NAME => {
            let dst = (addr_of!(gobj::gGamePreferences) as usize + gobj::SET_HOST_GAME_NAME) as *mut EeUWideStringObj;
            (*dst).assign(&(*ga_obj(r)).game_name);
            0
        }
        EE_SCREENS_GAH_N_OPT_COPY => {
            let dst = (rec::g_world() + core::mem::offset_of!(gobj::WorldM, mLobbyOptions)) as *mut c_void;
            let src = (addr_of!(gobj::gGamePreferences) as usize + gobj::SET_OPTIONS) as *const c_void;
            crate::gamecpp::options::ee_gamecpp_options_assign(dst, src);
            0
        }
        EE_SCREENS_GAH_N_SIERRA_ID => {
            let dst = (addr_of!(gobj::gGamePreferences) as usize + gobj::SET_SIERRA_USER_ID) as *mut EeUWideStringObj;
            (*dst).assign(&(*ga_obj(r)).player_name);
            0
        }
        x if x == ga_k(EE_SCREENS_GA_OP_NET, EE_SCREENS_GA_N_DETECTED_MATCH) => {
            let a = ga_obj(r);
            i64::from((*a).description.bytes() == b"EEService" && (*a).detected_name.bytes() == (*a).game_name.bytes())
        }
        EE_SCREENS_GAH_N_CLEAR_TEXT => {
            (*ga_obj(r)).text.assign_str("");
            0
        }
        EE_SCREENS_GAH_N_CLEAR_GAME_NAME => {
            (*ga_obj(r)).game_name.assign_str("");
            0
        }
        EE_SCREENS_GAH_N_CLEAR_NAME => {
            (*ga_obj(r)).name.assign_str("");
            0
        }
        EE_SCREENS_GAH_N_KEEP_TEXT => {
            let pl = rec::g_player(iv(1) as usize);
            let names = (pl + offset_of!(ee_sim::world::heads::PlayerHead, names))
                as *const ee_sim::units::player_objects::EeUnitsPlayerNames;
            (*ga_obj(r)).text.assign_bytes((*names).mName.bytes());
            0
        }
        EE_SCREENS_GAH_N_KEEP_HUMAN => {
            let pl = rec::g_player(iv(1) as usize);
            let names = (pl + offset_of!(ee_sim::world::heads::PlayerHead, names))
                as *const ee_sim::units::player_objects::EeUnitsPlayerNames;
            (*ga_obj(r)).name.assign_bytes((*names).mHumanName.bytes());
            0
        }
        EE_SCREENS_GAH_N_KEEP_GAME_NAME => {
            let pl = rec::g_player(iv(1) as usize);
            let names = (pl + offset_of!(ee_sim::world::heads::PlayerHead, names))
                as *const ee_sim::units::player_objects::EeUnitsPlayerNames;
            (*ga_obj(r)).game_name.assign_bytes((*names).mName.bytes());
            0
        }
        EE_SCREENS_GAH_E_APPLY_IMPROVEMENT => {
            #[cfg(not(test))]
            {
                let u = p as usize;
                let pl = rec::unit_player(u) as u64;
                let cls = rec::unit_class(u);
                let ut = (*rec::uc_fields(cls)).mUnitType as i32;
                if let Some(refs) = ee_sim::units::player::refs_of(pl) {
                    sys::ee_units_player_econ(
                        &refs,
                        ee_sim::units::player_econ::EE_UNITS_ECON_APPLY_IMPROVEMENT,
                        null_mut(),
                        i64::from(ut),
                        i64::from((*ga_obj(r)).fields.mImprovement as i32),
                        i64::from(iv(1) != 0),
                        0,
                        0,
                        0.0,
                        null_mut(),
                    );
                }
            }
            0
        }
        x if x == ga_k(EE_SCREENS_GA_OP_EDITOR, EE_SCREENS_GA_E_RESET_COUNT) => {
            let a = ga_obj(r);
            (&*a).players.len() as i64
        }
        EE_SCREENS_GAH_E_APPLY_CIV => {
            #[cfg(not(test))]
            {
                let a = ga_obj(r);
                let pl_idx = (&*a).players[iv(1) as usize] as usize;
                let pl = rec::g_player(pl_idx);
                let names = (pl + offset_of!(ee_sim::world::heads::PlayerHead, names))
                    as *const ee_sim::units::player_objects::EeUnitsPlayerNames;
                sys::ee_screens_civ_apply_file((*names).mCivilizationFile.as_obj().string(), pl as *mut c_void);
            }
            0
        }
        x if x == ga_k(EE_SCREENS_GA_OP_EDITOR, EE_SCREENS_GA_E_SAVE) => {
            let a = ga_obj(r);
            crate::gamecpp::persist_save::ee_gamecpp_ps_save_game(
                addr_of!((*a).file_name).cast(),
                ee_time_get() as u32,
                (*a).fields.mFlag,
                addr_of!((*a).description).cast(),
            ) as i64
        }
        EE_SCREENS_GAH_E_SPEC_QUICK => {
            let a = ga_obj(r);
            let mut buf = b"EEQuickSave".to_vec();
            buf.extend_from_slice((*a).name.bytes());
            set_spec_file_bytes(p as *mut EeFsSpec, &buf);
            0
        }
        EE_SCREENS_GAH_E_SPEC_FILE_NAME => {
            let a = ga_obj(r);
            (*(p as *mut EeFsSpec)).file.assign(&(*a).file_name);
            0
        }
        EE_SCREENS_GAH_E_TEXT_NAME => {
            let a = ga_obj(r);
            let mut buf = b"EEQuickSave".to_vec();
            buf.extend_from_slice((*a).name.bytes());
            buf.push(0);
            let out = crate::gamecpp::persist_text::ee_gamecpp_save_text_name(
                buf.as_ptr().cast(),
                (buf.len() - 1) as u32,
                true,
            );
            (*a).file_name.assign_bytes(cstr_bytes(out));
            0
        }
        EE_SCREENS_GAH_E_WRITE => {
            let a = ga_obj(r);
            crate::gamecpp::persist_save::ee_gamecpp_ps_write_save(
                addr_of!((*a).file_name).cast(),
                ee_time_get() as u32,
                p,
                p,
            );
            0
        }
        EE_SCREENS_GAH_E_SAVE_INTO => {
            #[cfg(not(test))]
            {
                let mf = p as *const FsMemoryFileObj;
                let st = &mut *((*mf).state as *mut ee_base::fs::EeFsMemFile);
                st.save_prefixed(&mut ee_base::fs::CppFile(iv(1) as usize as *mut c_void));
            }
            0
        }
        EE_SCREENS_GA_OP_SELECT_UNITS => {
            #[cfg(not(test))]
            {
                crate::gamecpp::msg_objs::ee_gamecpp_msg_select_units(p, iv(1) as i32, iv(0) as u8) as usize as i64
            }
            #[cfg(test)]
            0
        }
        EE_SCREENS_GAH_N_CHAT_APPEND => {
            let text = (*ga_obj(r)).text.string();
            ee_ui::direct::label_call(p, ee_ui::labelobj::EeUiLabelCall::SetText, text as isize, 0);
            0
        }
        EE_SCREENS_GAH_N_CHAT_BAR => {
            ee_ui::direct::label_call(p, ee_ui::labelobj::EeUiLabelCall::ScrollBar, 0, 0).unwrap_or(0) as i64
        }
        EE_SCREENS_GAH_N_CHAT_MAX => {
            let sb = ee_ui::direct::label_call(p, ee_ui::labelobj::EeUiLabelCall::ScrollBar, 0, 0).unwrap_or(0)
                as *mut c_void;
            let sl = ee_ui::direct::get_ref::<ee_ui::scrollbarobj::EeUiScrollBar>(ee_ui::direct::Kind::ScrollBar, sb)
                .map_or(null_mut(), |sb_obj| {
                    ee_ui::scrollbarobj::ee_ui_scroll_bar_call(
                        &sb_obj,
                        ee_ui::scrollbarobj::EeUiScrollBarCall::Slider,
                        0,
                        0,
                        null_mut(),
                    ) as *mut c_void
                });
            ee_ui::direct::slider_call(sl, ee_ui::sliderobj::EeUiSliderCall::MaxRange, 0, 0).unwrap_or(0) as i32 as i64
        }
        EE_SCREENS_GAH_N_CHAT_CURRENT => {
            let sb = ee_ui::direct::label_call(p, ee_ui::labelobj::EeUiLabelCall::ScrollBar, 0, 0).unwrap_or(0)
                as *mut c_void;
            let sl = ee_ui::direct::get_ref::<ee_ui::scrollbarobj::EeUiScrollBar>(ee_ui::direct::Kind::ScrollBar, sb)
                .map_or(null_mut(), |sb_obj| {
                    ee_ui::scrollbarobj::ee_ui_scroll_bar_call(
                        &sb_obj,
                        ee_ui::scrollbarobj::EeUiScrollBarCall::Slider,
                        0,
                        0,
                        null_mut(),
                    ) as *mut c_void
                });
            ee_ui::direct::slider_call(sl, ee_ui::sliderobj::EeUiSliderCall::CurrentRangeValue, 0, 0).unwrap_or(0)
                as i32 as i64
        }
        EE_SCREENS_GAH_N_CHAT_START_LINE => {
            ee_ui::direct::label_call(
                p,
                ee_ui::labelobj::EeUiLabelCall::SetStartingDisplayLine,
                iv(1) as u32 as isize,
                0,
            );
            0
        }
        EE_SCREENS_GAH_N_STRING => {
            let mut s = crate::screens::hud_direct::resource_string(iv(1)).unwrap_or(b"").to_vec();
            s.push(0);
            GA_SCRATCH.with(|sc| sc.borrow_mut().msg = s);
            0
        }
        EE_SCREENS_GAH_N_SHOW => {
            #[cfg(not(test))]
            {
                let cb: Option<crate::gamecpp::server_direct::Callback> = if iv(2) != 0 {
                    Some(core::mem::transmute::<extern "C" fn(*mut c_void), crate::gamecpp::server_direct::Callback>(
                        crate::screens::single_player_ffi::ee_screens_join_restart_client,
                    ))
                } else {
                    None
                };
                let mgr = ee_ui::direct::manager_of(null_mut());
                GA_SCRATCH.with(|sc| {
                    let b = sc.borrow();
                    let text = b.msg.strip_suffix(&[0]).unwrap_or(&b.msg);
                    crate::gamecpp::server_direct::error_display(
                        mgr,
                        crate::screens::dialog::EE_SCREENS_DIALOG_MESSAGE,
                        text,
                        null_mut(),
                        cb,
                        None,
                        true,
                    );
                });
            }
            0
        }
        EE_SCREENS_GAH_N_PAUSE | EE_SCREENS_GAH_E_PAUSE => {
            let c = ga_comms();
            if !c.is_null() && (*c).server != 0 {
                ee_net::net::ffi_server::ee_net_sv_pause_game((*c).server, true);
            }
            0
        }
        EE_SCREENS_GAH_N_UNPAUSE | EE_SCREENS_GAH_E_UNPAUSE => {
            let c = ga_comms();
            if !c.is_null() && (*c).server != 0 {
                ee_net::net::ffi_server::ee_net_sv_pause_game((*c).server, false);
            }
            0
        }
        EE_SCREENS_GAH_N_CLIENT_START => {
            let c = ga_comms();
            if !c.is_null() && (*c).client != 0 {
                ee_net::net::ffi_client::ee_net_cl_start_threads((*c).client);
            }
            0
        }
        EE_SCREENS_GAH_N_SERVER_START => {
            let c = ga_comms();
            if !c.is_null() && (*c).server != 0 {
                ee_net::net::ffi_server::ee_net_sv_start_threads((*c).server);
            }
            0
        }
        x if x == ga_k(EE_SCREENS_GA_OP_NET, EE_SCREENS_GA_N_PUBLISHED) => {
            let c = ga_comms();
            i64::from(
                !c.is_null()
                    && (*c).server != 0
                    && ee_net::net::ffi_server::ee_net_sv_get(
                        (*c).server,
                        ee_net::net::ffi_server::EeNetSvGet::GameWasPublished,
                    ) != 0,
            )
        }
        EE_SCREENS_GAH_N_FORMAT => {
            let s = crate::screens::hud_direct::resource_string(iv(1)).unwrap_or(b"").to_vec();
            GA_SCRATCH.with(|sc| sc.borrow_mut().fmt = s);
            0
        }
        EE_SCREENS_GAH_N_PRINT_TEXT => {
            let arg = (*ga_obj(r)).text.bytes();
            GA_SCRATCH.with(|sc| {
                let mut sc = sc.borrow_mut();
                sc.msg = ga_format_s(&sc.fmt, arg);
            });
            0
        }
        EE_SCREENS_GAH_N_PRINT_GAME => {
            let arg = (*ga_obj(r)).game_name.bytes();
            GA_SCRATCH.with(|sc| {
                let mut sc = sc.borrow_mut();
                sc.msg = ga_format_s(&sc.fmt, arg);
            });
            0
        }
        EE_SCREENS_GAH_N_CHAT_LOG => {
            #[cfg(not(test))]
            {
                let ui = crate::gamecpp::globals::get!(gUserInterface)
                    as *const crate::screens::ui_objects::EeScreensUserInterfaceFields;
                let time = ee_data::tables::ee_data_world_entry(
                    ee_data::world_constants::EEWorldConstant::kWorldChatLogDisplayTime as u32,
                )
                .mLongValue as u32
                    * 3;
                let head =
                    crate::screens::chat_log_ffi::EeScreensChatLogHead { colour: [1.0, 1.0, 1.0], kind: 2, time };
                GA_SCRATCH.with(|sc| {
                    let b = sc.borrow();
                    let ptr = if b.msg.is_empty() { c"".as_ptr() } else { b.msg.as_ptr().cast() };
                    let entry = crate::screens::chat_log_ffi::ee_screens_chat_entry_new(head, c" > ".as_ptr(), ptr);
                    crate::screens::ui_objects_ffi::ee_screens_ui_post(ui, 0x418, entry.cast(), null_mut());
                });
            }
            0
        }
        EE_SCREENS_GAH_N_ADDRESS_GAME => {
            let mut s = (*ga_obj(r)).game_name.bytes().to_vec();
            s.push(0);
            GA_SCRATCH.with(|sc| sc.borrow_mut().addr = s);
            0
        }
        EE_SCREENS_GAH_N_ADDRESS_NAME => {
            let mut s = (*ga_obj(r)).name.bytes().to_vec();
            s.push(0);
            GA_SCRATCH.with(|sc| sc.borrow_mut().addr = s);
            0
        }
        EE_SCREENS_GAH_N_SEARCH_OFF => {
            let c = ga_comms();
            if !c.is_null() {
                if (*c).server != 0 {
                    ee_net::net::ffi_server::ee_net_sv_search_for_game((*c).server, false);
                } else if (*c).client != 0 {
                    ee_net::net::ffi_client::ee_net_cl_search_for_game((*c).client, false);
                }
            }
            0
        }
        EE_SCREENS_GAH_N_CONNECT => {
            let c = ga_comms();
            GA_SCRATCH.with(|sc| {
                let b = sc.borrow();
                let addr = if b.addr.is_empty() {
                    &b""[..]
                } else {
                    let end = b.addr.iter().position(|&x| x == 0).unwrap_or(b.addr.len());
                    &b.addr[..end]
                };
                ee_net::net::ffi_client::ee_net_cl_connect_text((*c).client, addr, b"EEService", b"") as i64
            })
        }
        EE_SCREENS_GAH_N_NEW_REQUEST => {
            #[cfg(not(test))]
            {
                let a = ga_obj(r);
                let vals = [i64::from(iv(1) != 0), crate::gamecpp::globals::get!(gBinaryChecksum) as i64];
                let strs: [*const c_char; 2] = [
                    (*(addr_of!(crate::gamecpp::global_objects::gGameVersion) as *const EeUWideStringObj)).string(),
                    (*a).player_name.string(),
                ];
                crate::lle::netrecord::new_filled(
                    ee_net::msgid::NEMessageID::kNetMessageClientConnectionRequest as u8,
                    &vals,
                    &strs,
                ) as usize as i64
            }
            #[cfg(test)]
            0
        }
        EE_SCREENS_GAH_N_SEND_START => {
            let c = ga_comms();
            ee_net::net::ffi_client::ee_net_cl_send_start_connect_message((*c).client, p as usize);
            0
        }
        EE_SCREENS_GAH_N_OPEN_EVENT => {
            let lobby = ee_ui::direct::form_by_id(ee_ui::direct::manager_of(null_mut()), 26); // kFormLobby
            ee_ui::direct::form_call(lobby, ee_ui::formobj::EeUiFormCall::SetEvent, 0, p as isize);
            0
        }
        x if x == ga_k(EE_SCREENS_GA_OP_NET, EE_SCREENS_GA_N_DETECTED_COUNT) => {
            let c = ga_comms();
            ee_net::net::ffi_client::ee_net_cl_detected_game_count((*c).client) as i64
        }
        x if x == ga_k(EE_SCREENS_GA_OP_NET, EE_SCREENS_GA_N_DETECTED) => {
            let c = ga_comms();
            let a = ga_obj(r);
            let (res, game) = ee_net::net::ffi_client::ee_net_cl_detected_game((*c).client, iv(1) as u32);
            if let Some((name, host, address)) = game {
                ga_sink_ustring(addr_of_mut!((*a).file_name).cast(), name.as_ptr(), name.len());
                ga_sink_ustring(addr_of_mut!((*a).description).cast(), host.as_ptr(), host.len());
                ga_sink_uwstring(addr_of_mut!((*a).detected_name).cast(), address.as_ptr(), address.len());
            }
            res as i64
        }
        x if x == ga_k(EE_SCREENS_GA_OP_NET, EE_SCREENS_GA_N_CONNECT_DETECTED) => {
            let c = ga_comms();
            let a = ga_obj(r);
            ee_net::net::ffi_client::ee_net_cl_connect_text(
                (*c).client,
                (*a).file_name.bytes(),
                (*a).description.bytes(),
                (*a).detected_name.bytes(),
            ) as i64
        }
        EE_SCREENS_GAH_N_SEND_TO_SERVER => {
            let c = ga_comms();
            ee_net::net::ffi_server::ee_net_sv_set_send_to_slot_for_player(
                (*c).server,
                rec::g_fields().mCurrentPlayer as u8,
                ee_net::msgid::NESlot::kSlotServer as u8,
            );
            0
        }
        EE_SCREENS_GAH_N_WAIT_START => {
            let c = ga_comms();
            ee_net::net::ffi_server::ee_net_sv_start_waiting_for_reconnects((*c).server, iv(1) as u32);
            0
        }
        EE_SCREENS_GAH_N_MY_SLOT_NONE => {
            let c = ga_comms();
            ee_net::net::ffi_client::ee_net_cl_set_my_send_to_slot((*c).client, ee_net::msgid::NESlot::kSlotNone as u8);
            0
        }
        EE_SCREENS_GAH_N_NEW_RECONNECT => {
            let c = ga_comms();
            let cts = ee_net::net::ffi_comms::ee_net_comms_get(
                (*c).comms,
                ee_net::net::ffi_comms::EeNetCommsField::CtsProcessed,
            ) as i64;
            let vals = [cts, rec::g_fields().mCurrentPlayer as i64];
            crate::lle::netrecord::new_filled(
                ee_net::msgid::NEMessageID::kNetMessageClientReconnectionRequest as u8,
                &vals,
                &[],
            ) as usize as i64
        }
        EE_SCREENS_GAH_E_SHOW_UNIT => {
            #[cfg(not(test))]
            {
                let se = crate::screens::editor_form_ffi::editor_rust();
                let grp = crate::screens::editor_form_ffi::ee_screens_sefm_get(
                    se,
                    crate::screens::editor_form::EE_SCREENS_SEFM_GROUP
                        + crate::screens::editor_ids::EE_SCREENS_SE_EDITOR_TAB_UNITS as u32,
                ) as *const crate::screens::editor_groups_ffi::EeScreensSeGroup;
                let tab = crate::screens::editor_groups_ffi::ee_screens_segr_tab(grp)
                    as *const crate::screens::editor_unit_ffi::EeScreensSeUnit;
                crate::screens::editor_unit_ffi::ee_screens_seun_call(
                    tab,
                    crate::screens::editor_unit_ffi::EE_SCREENS_SEUN_SHOW_UNIT,
                    0,
                    0.0,
                    0.0,
                    p,
                );
            }
            0
        }
        EE_SCREENS_GAH_E_HELP => {
            let form = rec::ui_manager().mScenarioEditorForm;
            ee_ui::direct::form_call(form, ee_ui::formobj::EeUiFormCall::UpdateHelpString, 0, 0);
            0
        }
        EE_SCREENS_GAH_E_POST406 => {
            #[cfg(not(test))]
            {
                let a = ga_obj(r);
                let pl_idx = (&*a).players[iv(1) as usize] as usize;
                let pl = rec::g_player(pl_idx);
                let tech = (*ee_sim::units::player_objects::objects_of(pl as u64)).mTechnologies;
                let start_epoch =
                    crate::tech_tree::objects::with_tree(ee_sim::tech::tree_objects::tree_raw(tech), |t| {
                        t.mStartEpoch as usize
                    });
                let se = crate::screens::editor_form_ffi::editor_rust();
                let lt = crate::screens::editor_form_ffi::ee_screens_sefm_get(
                    se,
                    crate::screens::editor_form::EE_SCREENS_SEFM_LOAD_THREAD,
                ) as *const crate::screens::editor_selt_direct::EeScreensSeLoadThread;
                ee_base::ts::ee_ts_thread_post(
                    (*lt).mThread.cast(),
                    0x406,
                    pl_idx as *mut c_void,
                    start_epoch as *mut c_void,
                    true,
                );
            }
            0
        }
        x if x == ga_k(EE_SCREENS_GA_OP_EDITOR, EE_SCREENS_GA_E_RESET_POST403) => {
            #[cfg(not(test))]
            {
                let a = ga_obj(r);
                let pl_idx = (&*a).players[iv(1) as usize] as usize;
                let se = crate::screens::editor_form_ffi::editor_rust();
                let lt = crate::screens::editor_form_ffi::ee_screens_sefm_get(
                    se,
                    crate::screens::editor_form::EE_SCREENS_SEFM_LOAD_THREAD,
                ) as *const crate::screens::editor_selt_direct::EeScreensSeLoadThread;
                ee_base::ts::ee_ts_thread_post((*lt).mThread.cast(), 0x403, pl_idx as *mut c_void, null_mut(), true);
            }
            0
        }
        x if x == ga_k(EE_SCREENS_GA_OP_EDITOR, EE_SCREENS_GA_E_RESET_POST407) => {
            #[cfg(not(test))]
            {
                let a = ga_obj(r);
                let pl_idx = (&*a).players[iv(1) as usize] as usize;
                let pl = rec::g_player(pl_idx);
                let tech = (*ee_sim::units::player_objects::objects_of(pl as u64)).mTechnologies;
                let start_epoch =
                    crate::tech_tree::objects::with_tree(ee_sim::tech::tree_objects::tree_raw(tech), |t| {
                        t.mStartEpoch as usize
                    });
                let se = crate::screens::editor_form_ffi::editor_rust();
                let lt = crate::screens::editor_form_ffi::ee_screens_sefm_get(
                    se,
                    crate::screens::editor_form::EE_SCREENS_SEFM_LOAD_THREAD,
                ) as *const crate::screens::editor_selt_direct::EeScreensSeLoadThread;
                ee_base::ts::ee_ts_thread_post(
                    (*lt).mThread.cast(),
                    0x407,
                    pl_idx as *mut c_void,
                    start_epoch as *mut c_void,
                    true,
                );
            }
            0
        }
        x if x == ga_k(EE_SCREENS_GA_OP_EDITOR, EE_SCREENS_GA_E_RESUME_GROUP) => {
            #[cfg(not(test))]
            {
                let se = crate::screens::editor_form_ffi::editor_rust();
                crate::screens::editor_form_ffi::ee_screens_sefm_call(
                    se,
                    crate::screens::editor_form::EE_SCREENS_SEFM_RESUME_GROUP,
                    0,
                    null_mut(),
                    core::ptr::null(),
                );
            }
            0
        }
        x if x == ga_k(EE_SCREENS_GA_OP_EDITOR, EE_SCREENS_GA_E_OBJECT_SELECTION) => {
            #[cfg(not(test))]
            {
                let se = crate::screens::editor_form_ffi::editor_rust();
                let grp = crate::screens::editor_form_ffi::ee_screens_sefm_get(
                    se,
                    crate::screens::editor_form::EE_SCREENS_SEFM_GROUP
                        + crate::screens::editor_ids::EE_SCREENS_SE_EDITOR_TAB_TRIGGERS as u32,
                ) as *const crate::screens::editor_groups_ffi::EeScreensSeGroup;
                let tab = crate::screens::editor_groups_ffi::ee_screens_segr_tab(grp)
                    as *const crate::screens::editor_tscreen_ffi::EeScreensSeTriggerTab;
                crate::screens::editor_tscreen_ffi::ee_screens_sets_sub_op(
                    tab,
                    crate::screens::editor_ids::EE_SCREENS_SE_TRIGGER_SCREEN_OBJECT as u32,
                    crate::screens::editor_object::EE_SCREENS_SEOB_UPDATE_SELECTION,
                    0,
                    0,
                );
            }
            0
        }
        x if x == ga_k(EE_SCREENS_GA_OP_EDITOR, EE_SCREENS_GA_E_LOAD_TEXT) => {
            #[cfg(not(test))]
            {
                let a = ga_obj(r);
                let se = crate::screens::editor_form_ffi::editor_rust();
                let has = i32::from((*a).text.length() > 0);
                crate::screens::editor_form_ffi::ee_screens_sefm_call(
                    se,
                    crate::screens::editor_form::EE_SCREENS_SEFM_SET_LOAD_TEXT,
                    has,
                    addr_of_mut!((*a).text).cast(),
                    core::ptr::null(),
                );
            }
            0
        }
        EE_SCREENS_GAH_N_NEW_SERVER => {
            let name = (*ga_obj(r)).game_name.string();
            let adapter = gobj::with_pref(|p| p.mNetworkAdapter as u32);
            crate::gamecpp::globals::set!(
                gCommunications,
                crate::gamecpp::session_objs::server_new(name, adapter, 0, 0, false, iv(1) != 0)
            );
            0
        }
        EE_SCREENS_GAH_N_EVENT => {
            let ev = iv(1) as usize;
            if ev == 0 {
                0
            } else {
                ee_ui::eventobj::event_new(ee_ui::eventobj::EeUiEventKind::Screen, ev, 0, 0) as usize as i64
            }
        }
        EE_SCREENS_GAH_N_NEW_MIGRATED => {
            let adapter = gobj::with_pref(|p| p.mNetworkAdapter as u32);
            crate::gamecpp::globals::set!(
                gCommunications,
                crate::gamecpp::session_objs::server_new(
                    c"Migrated Server".as_ptr(),
                    adapter,
                    iv(1) as u32,
                    iv(2) as u32,
                    false,
                    false,
                )
            );
            0
        }
        _ => 0,
    }
}
