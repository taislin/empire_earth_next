//! `EEUnitAI.cpp` hosts answered directly in Rust (sim round 3): unit AI script file I/O,
//! goal host (`GoalOp`), group host (`ee_units_group_host`), and unit helper host (`ee_units_uh_host`).
#![allow(clippy::unnecessary_cast, clippy::not_unsafe_ptr_arg_deref, clippy::missing_safety_doc)]

use core::cell::RefCell;
use core::ffi::{c_void, CStr};
use core::ptr::{addr_of, null_mut};

use ee_base::fs::path_obj::EeFsPath;
use ee_base::fs::spec::{EeFsSpec, EeFsString, TempSpec};
use ee_base::fs::CppFile;
use ee_base::ustring::EeUWideStringObj;
use ee_render::ge::cppobj;
use ee_sim::combat::goal_attack::EE_COMBAT_G_VERIFY_TARGET;
use ee_sim::combat::goal_dispatch::EE_COMBAT_G_CLASS_NAME;
use ee_sim::units::goal_obj::{ee_units_goal_register_host, EeUnitsGoalBase};
use ee_sim::units::goal_split::*;
use ee_sim::units::group_host::{
    EeUnitsGroupIo, EE_UNITS_GROUP_OP_AREA_EFFECT_RADIUS, EE_UNITS_GROUP_OP_POST_SAVED_GROUP_DO,
};
use ee_sim::units::rust_goal::{
    ee_units_rust_goal, EeUnitsGoalContext, EeUnitsGoalHost, EeUnitsGoalIo, EE_UNITS_GOAL_DEBUG_LINE,
    EE_UNITS_GOAL_DUMP, EE_UNITS_GOAL_HOST_APPEND_CLASS_NAME,
};
use ee_sim::units::script::{
    EE_UNITS_SCRIPT_H_CLOSE, EE_UNITS_SCRIPT_H_DELETE, EE_UNITS_SCRIPT_H_FIND, EE_UNITS_SCRIPT_H_GET_LENGTH,
    EE_UNITS_SCRIPT_H_NAME, EE_UNITS_SCRIPT_H_OPEN, EE_UNITS_SCRIPT_H_READ,
};
use ee_sim::units::uh_body::{EE_UNITS_UH_TILE_DOPPELGANGERS, EE_UNITS_UH_TILE_DOPPELGANGER_UNIT};

use crate::gamecpp::global_objects as gobj;
use crate::gamecpp::globals as g;
use crate::gamecpp::records::{self as rec};
use crate::gamecpp::{wstr, P};
use crate::physics::EePhysicsObject;

/// `IDS_HAS_STARTED_CONSTRUCTING_WONDER` (ee/EEStringIDs.h).
const IDS_HAS_STARTED_CONSTRUCTING_WONDER: i64 = 30478;
/// `kFileAccessRead` (lle/FSFile.h).
const FILE_ACCESS_READ: u32 = 1;
/// `keeucwTotal` (ee/EEUnitClassKinds.h).
#[allow(dead_code)]
const WEAPON_TOTAL: i32 = 6;

/// cbindgen:ignore
#[cfg(not(test))]
mod sys {
    pub(crate) use ee_sim::units::ghost_make::game::ee_units_ghost_build_walls;
    pub(crate) use ee_sim::units::uu_body::game::ee_units_ub_body;
    pub(crate) use ee_sim::units::uu_ffi::ee_units_uu_targetable;
    pub(crate) use ee_sim::units::uu_search::game::ee_units_sr_search_target;
}

unsafe fn class_name_ptr(cls: usize) -> *const core::ffi::c_char {
    (*rec::class_ptr(cls)).name_ustring().as_ref().map_or(core::ptr::null(), |r| r.string)
}

thread_local! {
    static SCRIPT_NAME: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
}

/// `ee_units_cls_cond_host`: the unit AI script file's read (was `EEUnitAI.cpp`).
/// cbindgen:ignore
pub fn cls_cond_host(op: i32, a: u64, b: u64, c: i64, d: i64) -> i64 {
    unsafe {
        match op {
            EE_UNITS_SCRIPT_H_NAME => {
                let bytes = if a == 0 || b == 0 {
                    &[][..]
                } else {
                    core::slice::from_raw_parts(core::ptr::with_exposed_provenance::<u8>(a as usize), b as usize)
                };
                SCRIPT_NAME.with(|s| {
                    let mut v = s.borrow_mut();
                    v.clear();
                    v.extend_from_slice(bytes);
                });
                0
            }
            EE_UNITS_SCRIPT_H_FIND => SCRIPT_NAME.with(|s| {
                let name = s.borrow();
                let mut full = Vec::with_capacity(16 + name.len() + 4);
                full.extend_from_slice(b"Unit AI Scripts\\");
                full.extend_from_slice(&name);
                full.extend_from_slice(b".tai");
                let mut fs_name = EeFsString::from_bytes(&full);
                let path = cppobj::counted::<EeFsPath>(g::get!(gDataPath) as usize);
                let mut dir = TempSpec::startup();
                let r = (*path).find_file(
                    &fs_name,
                    &mut *core::ptr::with_exposed_provenance_mut::<*mut EeFsSpec>(a as usize),
                    &mut dir.0,
                ) as i64;
                fs_name.free();
                r
            }),
            EE_UNITS_SCRIPT_H_OPEN => {
                CppFile(core::ptr::with_exposed_provenance_mut(a as usize)).open(FILE_ACCESS_READ) as i64
            }
            EE_UNITS_SCRIPT_H_GET_LENGTH => {
                CppFile(core::ptr::with_exposed_provenance_mut(a as usize))
                    .length(&mut *core::ptr::with_exposed_provenance_mut::<u32>(b as usize));
                0
            }
            EE_UNITS_SCRIPT_H_READ => {
                let len = c as u32 as usize;
                let buf = if len == 0 {
                    &mut []
                } else {
                    core::slice::from_raw_parts_mut(core::ptr::with_exposed_provenance_mut::<u8>(b as usize), len)
                };
                let (_, got) =
                    CppFile(core::ptr::with_exposed_provenance_mut(a as usize)).as_file_mut().read_bytes(buf);
                if let Some(n) = got {
                    *core::ptr::with_exposed_provenance_mut::<u32>(d as usize) = n;
                }
                0
            }
            EE_UNITS_SCRIPT_H_CLOSE => {
                CppFile(core::ptr::with_exposed_provenance_mut(a as usize)).close();
                0
            }
            EE_UNITS_SCRIPT_H_DELETE => {
                #[cfg(not(test))]
                crate::screens::fs_direct::spec_delete(a as usize);
                0
            }
            _ => 0,
        }
    }
}

/// `WonderStartedChat`: notice of another player's wonder in the chat log.
unsafe fn wonder_started_chat(unit: usize, target: usize) {
    let mut fmt = EeUWideStringObj::new();
    let mut name = EeUWideStringObj::new();
    wstr::resource(&mut fmt as *mut _ as P, IDS_HAS_STARTED_CONSTRUCTING_WONDER);
    let target_class = rec::unit_class(target);
    wstr::resource(&mut name as *mut _ as P, rec::uc(target_class).mNameStringID as i64);
    let pl = rec::unit_player(unit);
    let pl_name = (*ee_sim::units::player_objects::names_of(pl as u64)).mName.as_obj().string();
    let fmt_ptr = fmt.string();
    let name_ptr = name.string();
    let mut out = vec![0u8; 512];
    libc::snprintf(out.as_mut_ptr().cast(), out.len(), fmt_ptr, pl_name, name_ptr);
    let len = out.iter().position(|&b| b == 0).unwrap_or(out.len());
    wstr::add_chat_text(&out[..len]);
    fmt.free();
    name.free();
}

/// `GoalOp`: world host for unit goals (was `EEUnitAI.cpp`).
pub fn goal_host_op(
    ctx: ee_sim::units::rust_goal::GoalHostCtx,
    op: i32,
    targets: [u64; 2],
    io: &mut EeUnitsGoalIo,
) -> i64 {
    let [a, b] = targets;
    // SAFETY: live goal context and io arguments from `ee_units_rust_goal`
    unsafe {
        let ctx = ctx.as_ptr::<EeUnitsGoalContext>();
        match op {
            EE_UNITS_GOAL_HOST_X_HAS_TEXT => i64::from(!ctx.is_null() && !(*ctx).text.is_null()),
            EE_UNITS_GOAL_HOST_X_APPEND_TEXT => {
                let bytes = core::slice::from_raw_parts(io.text, io.len);
                wstr::append((*ctx).text as usize, bytes);
                0
            }
            EE_UNITS_GOAL_HOST_X_APPEND_DUMP => {
                let bytes = core::slice::from_raw_parts(io.text, io.len);
                if !bytes.is_empty() && !(*ctx).dump.is_null() {
                    libc::fwrite(bytes.as_ptr().cast(), 1, bytes.len(), (*ctx).dump.cast());
                }
                0
            }
            EE_UNITS_GOAL_HOST_APPEND_CLASS_NAME => {
                let class = rec::unit_class(a as usize);
                wstr::append((*ctx).text as usize, (*rec::class_ptr(class)).name_str().as_bytes());
                0
            }
            EE_UNITS_GOAL_HOST_X_RANDOM_CONTINENT => {
                let cm = &*addr_of!(gobj::gContinentManager).cast::<ee_sim::astar::cm::EeAStarCmRecord>();
                let ph = g::get!(gPhysics) as *const EePhysicsObject;
                let rnd = addr_of!((*ph).random) as usize as u64;
                ee_sim::astar::cm_query::random_continent(cm, 0, rnd) as i64
            }
            EE_UNITS_GOAL_HOST_X_NODE_NEW_CLASS => {
                let data = (*ee_sim::tech::tree_objects::node(a as usize)).mData;
                let ev_id = (*data).mResearchedEvent;
                let ev = ee_sim::scenario::event::ee_scenario_ev_event(ev_id);
                let eff_idx = *(*ev).mEffects;
                let eff = ee_sim::scenario::event::ee_scenario_ev_effect_at(eff_idx as u32);
                (*eff).mNewUnitClass as i64
            }
            EE_UNITS_GOAL_HOST_X_MAIN_GAME_FORM => crate::screens::ui_objects::main_game_form() as usize as i64,
            EE_UNITS_GOAL_HOST_X_REFRESH_GROUP => {
                if let Some(rec) =
                    crate::screens::main_form_fields::record(crate::screens::ui_objects::main_game_form())
                {
                    (*rec).mRefreshGroup = true;
                }
                0
            }
            EE_UNITS_GOAL_HOST_X_WONDER_CHAT => {
                wonder_started_chat(a as usize, b as usize);
                0
            }
            EE_COMBAT_G_VERIFY_TARGET => {
                #[cfg(not(test))]
                {
                    let target = io.i[0] as u64;
                    let class = rec::unit_class(target as usize) as u64;
                    if sys::ee_units_uu_targetable(a, class, 0) == 0 {
                        ee_base::error::verify(
                            "EEUnitAI.cpp",
                            729,
                            "ee_units_uu_targetable(inA, target->GetClass(), 0) != 0",
                        );
                    }
                    let w = rec::uc(class as P).mWeapon;
                    if !(0..WEAPON_TOTAL).contains(&w) {
                        ee_base::error::verify("EEUnitAI.cpp", 730, "weapon >= 0 && weapon < keeucwTotal");
                    }
                }
                0
            }
            EE_COMBAT_G_CLASS_NAME => {
                let class = rec::unit_class(a as usize);
                if class == 0 {
                    0
                } else {
                    class_name_ptr(class) as usize as i64
                }
            }
            _ => 0,
        }
    }
}

/// Registers [`goal_host_op`] with `ee_sim` (was `EEUnitAI.cpp`'s static `sGoalHostRegistered`).
pub(crate) fn register_goal_host() {
    ee_units_goal_register_host(goal_host_op);
}

/// `EEUGRust::DumpOutOfSynch(FILE*)` (was `EEUnitAI.cpp`).
pub unsafe fn ee_gamecpp_goal_dump(goal: *const EeUnitsGoalBase, file: *mut c_void) {
    let mut ctx = EeUnitsGoalContext { file: null_mut(), text: null_mut(), dump: file };
    let host = EeUnitsGoalHost { context: core::ptr::from_mut(&mut ctx).cast(), op: goal_host_op };
    let mut io = EeUnitsGoalIo::default();
    let k = ee_sim::units::goal_obj::goal_kind_at(goal as usize);
    ee_units_rust_goal(EE_UNITS_GOAL_DUMP, k, goal as usize as u64, 0, 0, &mut io, &host);
}

/// `EEUGRust::GetDebugLine(UWideString&)` (was `EEUnitAI.cpp`).
pub unsafe fn ee_gamecpp_goal_debug_line(goal: *const EeUnitsGoalBase, text: *mut c_void) {
    let mut ctx = EeUnitsGoalContext { file: null_mut(), text, dump: null_mut() };
    let host = EeUnitsGoalHost { context: core::ptr::from_mut(&mut ctx).cast(), op: goal_host_op };
    let mut io = EeUnitsGoalIo::default();
    let k = ee_sim::units::goal_obj::goal_kind_at(goal as usize);
    ee_units_rust_goal(EE_UNITS_GOAL_DEBUG_LINE, k, goal as usize as u64, 0, 0, &mut io, &host);
}

/// `EEUnitGoal::GetAttackTarget()` (was `EEUnitAI.cpp`).
pub unsafe fn ee_gamecpp_goal_attack_target(goal: *const EeUnitsGoalBase) -> *mut c_void {
    ee_sim::combat::goal_attack::ee_combat_attack_of(goal as usize as u64).target as usize as *mut c_void
}

/// `ee_units_group_host` (was `EEUnitAI.cpp`).
/// cbindgen:ignore
pub fn group_host(op: i32, _a: u64, _b: u64, c: i64, _d: i64, io: Option<&mut EeUnitsGroupIo>) -> i64 {
    match op {
        EE_UNITS_GROUP_OP_POST_SAVED_GROUP_DO => {
            crate::screens::ui_objects::ui_post(0x435, c as i32 as isize as *mut c_void, null_mut());
            0
        }
        EE_UNITS_GROUP_OP_AREA_EFFECT_RADIUS => {
            #[cfg(not(test))]
            if let Some(io) = io {
                io.f = crate::screens::civ_direct::aem_template_radius(c as usize);
            }
            #[cfg(test)]
            let _ = io;
            0
        }
        _ => 0,
    }
}

/// `ee_units_uh_host` (was `EEUnitAI.cpp`).
/// cbindgen:ignore
pub fn uh_host(op: i32, _a: u64, b: u64, c: i64, _d: i64) -> i64 {
    match op {
        EE_UNITS_UH_TILE_DOPPELGANGERS => crate::gamecpp::map::tile_doppelgangers(b as P).len() as i64,
        EE_UNITS_UH_TILE_DOPPELGANGER_UNIT => {
            let d = crate::gamecpp::map::tile_doppelgangers(b as P)[c as usize];
            rec::dop::unit(d) as i64
        }
        _ => 0,
    }
}

/// Unused `CStr` import guard helper for clippy.
#[allow(dead_code)]
fn _cstr_marker(_: &CStr) {}

// ---- EEFOFindNewTargetNearOldTarget.cpp hosts

/// `ee_units_uu_host_sound_view` (was `EEFOFindNewTargetNearOldTarget.cpp`).
/// cbindgen:ignore
pub fn uu_host_sound_view(which: i32, location: Option<&[f32; 3]>, out_values: Option<&mut [f32; 4]>) -> f32 {
    use ee_sim::units::uu_world::{
        EE_UNITS_UU_SOUND_CAMERA, EE_UNITS_UU_SOUND_CAMERA_POINT, EE_UNITS_UU_SOUND_SEEN, EE_UNITS_UU_SOUND_Y_CLIP,
        EE_UNITS_UU_SOUND_ZOOM,
    };
    unsafe {
        match which {
            EE_UNITS_UU_SOUND_SEEN => {
                let loc = *location.unwrap_or(&[0.0; 3]);
                let x = loc[0].floor() as i32 as u32;
                let y = loc[1].floor() as i32 as u32;
                let map = rec::g_rts().mMap as P;
                let tile = if map == 0 {
                    0
                } else {
                    let sz = (*crate::gamecpp::map::map_rts(map)).mSize as u32;
                    if x < sz && y < sz {
                        crate::gamecpp::map::map_rts_tile(map, (y * sz + x) as i64)
                    } else {
                        0
                    }
                };
                if tile == 0 {
                    return 0.0;
                }
                let pl = crate::gamecpp::gameops_direct::world_current_player(0, &[], &[]) as P;
                let pl_id = (*rec::pl_rts(pl)).mPlayerID;
                let sees_all = (*rec::pl_rts(pl)).mSeesAll;
                let vis = if sees_all { 2 } else { (*(tile as *const ee_sim::world::Tile)).visibility(pl_id as usize) };
                if vis > 1 {
                    1.0
                } else {
                    0.0
                }
            }
            EE_UNITS_UU_SOUND_CAMERA_POINT => {
                if let (Some(loc), Some(out)) = (location, out_values) {
                    let mut pt = ee_base::math::types::Ge3DPoint { x: 0.0, y: 0.0, z: 0.0 };
                    let mut dist = 0.0f32;
                    crate::gamecpp::utilities::ee_gamecpp_camera_point(
                        loc.as_ptr().cast(),
                        core::ptr::from_mut(&mut pt).cast(),
                        &mut dist,
                    );
                    out[0] = pt.x;
                    out[1] = pt.y;
                    out[2] = pt.z;
                    out[3] = dist;
                }
                0.0
            }
            EE_UNITS_UU_SOUND_CAMERA => {
                let t = rec::g_rts().mTransformation;
                if let Some(out) = out_values {
                    out[0] = t.m[0][3];
                    out[1] = t.m[1][3];
                    out[2] = t.m[2][3];
                }
                0.0
            }
            EE_UNITS_UU_SOUND_Y_CLIP => (*crate::gamecpp::rast::game_viewport()).y_clipping_plane,
            EE_UNITS_UU_SOUND_ZOOM => (*crate::gamecpp::camera_io::fields()).mZoom,
            _ => 0.0,
        }
    }
}

/// `ee_units_uu_host_world` (was `EEFOFindNewTargetNearOldTarget.cpp`).
/// cbindgen:ignore
pub fn uu_host_world(which: i32, a: u64, b: u64, _c: u64, _x: i32, _y: i32, _f: f32) -> u64 {
    unsafe {
        match which {
            25 => {
                if a != 0 {
                    (*(core::ptr::with_exposed_provenance_mut::<ee_sim::world::Tile>(a as usize))).add_unit(b);
                }
                0
            }
            35 => {
                #[cfg(not(test))]
                {
                    let ed = crate::gamecpp::server_direct::form_by_id(35)
                        as *const crate::screens::editor_form_ffi::EeScreensSeForm;
                    let group = crate::screens::editor_form_ffi::ee_screens_sefm_get(
                        ed,
                        crate::screens::editor_form::EE_SCREENS_SEFM_GROUP
                            + crate::screens::editor_ids::EE_SCREENS_SE_EDITOR_TAB_UNITS as u32,
                    );
                    let tab = crate::screens::editor_groups_ffi::ee_screens_segr_tab(group as *const _);
                    crate::screens::editor_unit_ffi::ee_screens_seun_get(tab.cast(), 2) as i32 as i64 as u64
                }
                #[cfg(test)]
                0
            }
            _ => 0,
        }
    }
}

/// `ee_units_uu_host_units_len` (was `EEFOFindNewTargetNearOldTarget.cpp`).
/// cbindgen:ignore
pub fn uu_host_units_len(units: u64) -> u32 {
    let ptrs = core::ptr::with_exposed_provenance::<*const usize>(units as usize);
    // SAFETY: live unit vector handle
    unsafe {
        let (begin, end) = (*ptrs, *ptrs.add(1));
        if begin.is_null() || end <= begin {
            0
        } else {
            end.offset_from(begin) as u32
        }
    }
}

/// `ee_units_uu_host_units_get` (was `EEFOFindNewTargetNearOldTarget.cpp`).
/// cbindgen:ignore
pub fn uu_host_units_get(units: u64, out: &mut [u64]) {
    let ptrs = core::ptr::with_exposed_provenance::<*const usize>(units as usize);
    // SAFETY: live unit vector handle
    unsafe {
        let (begin, end) = (*ptrs, *ptrs.add(1));
        if !begin.is_null() && end > begin {
            let len = (end.offset_from(begin) as usize).min(out.len());
            for (dst, i) in out.iter_mut().zip(0..len) {
                *dst = *begin.add(i) as u64;
            }
        }
    }
}

// ---- EEUnitClass.cpp upgrade lock host

/// `ee_units_upgrade_host` (was `EEUnitClass.cpp`).
/// cbindgen:ignore
pub fn upgrade_host(op: i32) -> i32 {
    use ee_sim::units::upgrade_media::{
        EE_UNITS_UPGRADE_OP_DATABASE_ENTER, EE_UNITS_UPGRADE_OP_DATABASE_LEAVE, EE_UNITS_UPGRADE_OP_UPGRADE_ENTER,
        EE_UNITS_UPGRADE_OP_UPGRADE_LEAVE,
    };
    static DB_LOCK: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
    static UPG_LOCK: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
    let lock = |cell: &std::sync::OnceLock<usize>| {
        *cell.get_or_init(|| ee_base::ts::ee_ts_section_new() as usize) as *const ee_base::ts::EeTsSection
    };
    // SAFETY: static `OnceLock` sections created by `ee_ts_section_new`
    unsafe {
        match op {
            EE_UNITS_UPGRADE_OP_DATABASE_ENTER => ee_base::ts::ee_ts_section_enter(lock(&DB_LOCK)),
            EE_UNITS_UPGRADE_OP_DATABASE_LEAVE => ee_base::ts::ee_ts_section_leave(lock(&DB_LOCK)),
            EE_UNITS_UPGRADE_OP_UPGRADE_ENTER => ee_base::ts::ee_ts_section_enter(lock(&UPG_LOCK)),
            EE_UNITS_UPGRADE_OP_UPGRADE_LEAVE => ee_base::ts::ee_ts_section_leave(lock(&UPG_LOCK)),
            _ => {}
        }
    }
    0
}

// ---- EEComplexUnit.cpp hosts

/// `ee_units_dop_host` (was `EEComplexUnit.cpp`).
/// cbindgen:ignore
pub fn dop_host(op: i32, unit: u64, _a: u64, b: i64, _c: i64) -> i64 {
    if op == ee_sim::units::dop_repair::EE_UNITS_DOP_ADD_WONDER {
        let pl = rec::unit_player(unit as usize);
        crate::gamecpp::gameops_direct::pl_add_wonder(pl, &[unit as i64, i64::from(b != 0)], &[]);
    }
    0
}

/// `ee_rtsucpp_dummy_head`, `_head_first_slot`, `_link_new`, `_link_delete` (was `EEComplexUnit.cpp`).
/// The world's unit list head when `link` is it, else 0.
pub fn rtsucpp_dummy_head(link: usize) -> usize {
    let head = rec::g_world() + core::mem::offset_of!(gobj::WorldM, mUnits);
    if link == head {
        link
    } else {
        0
    }
}

/// The head's first slot (its first member).
pub fn rtsucpp_head_first_slot(head: usize) -> *mut usize {
    head as *mut usize
}

#[repr(C)]
struct RtsUnitLink {
    unit: *mut c_void,
    next: *mut c_void,
}

/// A new unit list link (unlinked).
pub fn rtsucpp_link_new() -> usize {
    Box::into_raw(Box::new(RtsUnitLink { unit: null_mut(), next: null_mut() })) as usize
}

/// Frees a link [`rtsucpp_link_new`] made (0: nothing).
///
/// # Safety
/// `link` is 0 or a link `rtsucpp_link_new` made, freed once.
pub unsafe fn rtsucpp_link_delete(link: usize) {
    if link != 0 {
        drop(unsafe { Box::from_raw(link as *mut RtsUnitLink) });
    }
}

/// Scratch state for `ee_units_ub_host` (was `EEFOFindNewTargetNearOldTarget.cpp`).
#[derive(Default)]
struct UbScratch {
    cost: u32,
    attr: [u32; 2],
    string_id: i32,
    category: Vec<u8>,
    attribute: Vec<u8>,
    area: [i32; 4], // [bottom, left, right, top]
    format: Vec<u8>,
    message: Vec<u8>,
    name: Vec<u8>,
    upgrades: Vec<u32>,
    units: Vec<u64>,
    tiles: Vec<[i32; 2]>,
    corners: Vec<i32>,
}

thread_local! {
    static UB_SCRATCH: RefCell<UbScratch> = RefCell::new(UbScratch::default());
}

fn res_string_bytes(id: i32) -> Option<Vec<u8>> {
    let s = wstr::WStr::new();
    (wstr::resource(s.0, id as i64) == 0).then(|| wstr::bytes(s.0))
}

/// `ee_units_ub_host` (was `EEFOFindNewTargetNearOldTarget.cpp`).
/// cbindgen:ignore
#[allow(unused_variables, unused_mut)]
pub fn ub_host(op: i32, a: u64, b: u64, c: i64, d: i64, e: i64, io_f: Option<&mut [f32; 4]>) -> i64 {
    use ee_sim::units::uu_body::*;
    let player_civ =
        |pl: u64| -> usize { pl as usize + core::mem::offset_of!(ee_sim::world::heads::PlayerHead, civilization) };
    unsafe {
        match op {
            EE_UNITS_UB_HAS_UPGRADE => {
                #[cfg(not(test))]
                {
                    sys::ee_units_ub_body(EE_UNITS_UB_DO_HAS_CIVILIZATION_UPGRADE, player_civ(a) as u64, 0, c, 0, 0)
                }
                #[cfg(test)]
                0
            }
            EE_UNITS_UB_AVAILABLE_POINTS => crate::civilization::fields(player_civ(a) as P).mAvailablePoints as i64,
            EE_UNITS_UB_CAN_AFFORD => {
                let mut cost: u32 = 0;
                let ok =
                    crate::civilization::ee_gamecpp_civ_can_afford(player_civ(a) as *mut c_void, c as u32, &mut cost);
                UB_SCRATCH.with(|s| s.borrow_mut().cost = cost);
                i64::from(ok)
            }
            EE_UNITS_UB_SET_POINTS_AND_MAX => {
                let cost = UB_SCRATCH.with(|s| s.borrow().cost);
                let f = crate::civilization::fields(player_civ(a) as P);
                let max = f.mMaxPoints.wrapping_add(cost);
                f.mAvailablePoints = max;
                f.mMaxPoints = max;
                0
            }
            EE_UNITS_UB_BUY => {
                let pid = (*rec::pl_rts(a as usize)).mPlayerID as i32;
                crate::civilization::ee_gamecpp_civ_buy(player_civ(a) as *mut c_void, c as u32, pid, true);
                0
            }
            EE_UNITS_UB_SET_POINTS => {
                crate::civilization::fields(player_civ(a) as P).mAvailablePoints = c as u32;
                0
            }
            EE_UNITS_UB_NO_TARGET_TRACE => 0,
            EE_UNITS_UB_AREA_TOP => {
                UB_SCRATCH.with(|s| s.borrow_mut().area[3] = c as i32);
                0
            }
            EE_UNITS_UB_AREA_BOTTOM => {
                UB_SCRATCH.with(|s| s.borrow_mut().area[0] = c as i32);
                0
            }
            EE_UNITS_UB_AREA_LEFT => {
                UB_SCRATCH.with(|s| s.borrow_mut().area[1] = c as i32);
                0
            }
            EE_UNITS_UB_AREA_RIGHT => {
                UB_SCRATCH.with(|s| s.borrow_mut().area[2] = c as i32);
                0
            }
            EE_UNITS_UB_SUM_OTHERS_INFLUENCE => {
                let area = UB_SCRATCH.with(|s| s.borrow().area);
                let tbl_ptr = rec::g_fields().mInfluenceTable as *const usize;
                let rust_tbl = *tbl_ptr as *const ee_sim::cp::influence::EeCpInfluence;
                let region_size = *(tbl_ptr.add(1) as *const i32);
                let rect = ee_sim::cp::influence::EeCpRect {
                    left: (area[1] / region_size) as i32,
                    top: (area[3] / region_size) as i32,
                    right: (area[2] / region_size) as i32,
                    bottom: (area[0] / region_size) as i32,
                };
                (*rust_tbl).sum_others_value(c as u32, rect) as i64
            }
            EE_UNITS_UB_SEARCH_TARGET => {
                #[cfg(not(test))]
                {
                    let area = UB_SCRATCH.with(|s| s.borrow().area);
                    #[allow(clippy::unnecessary_cast)]
                    {
                        sys::ee_units_sr_search_target(
                            a,
                            area[1] as i32,
                            area[3] as i32,
                            area[2] as i32,
                            area[0] as i32,
                            c as i32,
                            d as i32,
                            f32::from_bits(e as u32),
                        ) as i64
                    }
                }
                #[cfg(test)]
                0
            }
            EE_UNITS_UB_SPLIT_ATTRIBUTE => {
                let mut cat: u32 = 0;
                let mut idx: u32 = 0;
                #[cfg(not(test))]
                crate::screens::civ_manager_ffi::ee_screens_civm_split(c as u32, &mut cat, &mut idx);
                UB_SCRATCH.with(|s| {
                    let mut b = s.borrow_mut();
                    b.attr[0] = cat;
                    b.attr[1] = idx;
                });
                0
            }
            EE_UNITS_UB_LOOKUP_LEVEL => {
                let upg = c as u32;
                let Some(f) = io_f else {
                    return 0;
                };
                let (mut v, mut b) = (f[0], f[1]);
                let ok = ee_sim::tech::civ::ee_tech_civ_category_level(upg >> 16, upg & 0xffff, &mut v, &mut b);
                f[0] = v;
                f[1] = b;
                i64::from(ok)
            }
            EE_UNITS_UB_CATEGORY_NAME_ID => {
                let cat = UB_SCRATCH.with(|s| s.borrow().attr[0] as u32);
                let mut sid: i32 = 0;
                #[cfg(not(test))]
                let ok = crate::screens::civ_manager_ffi::ee_screens_civm_category_name_id(cat, &mut sid);
                #[cfg(test)]
                let ok = {
                    let _ = cat;
                    false
                };
                UB_SCRATCH.with(|s| s.borrow_mut().string_id = sid);
                i64::from(ok)
            }
            EE_UNITS_UB_CATEGORY_STRING => {
                let sid = UB_SCRATCH.with(|s| s.borrow().string_id);
                if let Some(bytes) = res_string_bytes(sid) {
                    UB_SCRATCH.with(|s| s.borrow_mut().category = bytes);
                    1
                } else {
                    0
                }
            }
            EE_UNITS_UB_LEVEL_NAME_ID => {
                let lvl = UB_SCRATCH.with(|s| s.borrow().attr[1] as u32);
                let sid = ee_sim::tech::civ::ee_tech_civ_level_name_id(lvl) as i32;
                UB_SCRATCH.with(|s| s.borrow_mut().string_id = sid);
                0
            }
            EE_UNITS_UB_ATTRIBUTE_STRING => {
                let sid = UB_SCRATCH.with(|s| s.borrow().string_id);
                if let Some(bytes) = res_string_bytes(sid) {
                    UB_SCRATCH.with(|s| s.borrow_mut().attribute = bytes);
                    1
                } else {
                    0
                }
            }
            EE_UNITS_UB_IS_POWER_LEVEL => {
                let lvl = UB_SCRATCH.with(|s| s.borrow().attr[1] as u32);
                i64::from(ee_sim::tech::civ::ee_tech_civ_is_power_level(lvl))
            }
            EE_UNITS_UB_LEVEL_TEXT => {
                let text = UB_SCRATCH.with(|s| {
                    let b = s.borrow();
                    let mut v = Vec::with_capacity(b.category.len() + b.attribute.len() + 24);
                    v.extend_from_slice(&b.category);
                    v.extend_from_slice(b": ");
                    v.extend_from_slice(&b.attribute);
                    v.extend_from_slice(format!(" {}%", c as i32).as_bytes());
                    v
                });
                (*(core::ptr::with_exposed_provenance_mut::<EeUWideStringObj>(a as usize))).assign_bytes(&text);
                0
            }
            EE_UNITS_UB_POWER_TEXT => {
                let text = UB_SCRATCH.with(|s| s.borrow().attribute.clone());
                (*(core::ptr::with_exposed_provenance_mut::<EeUWideStringObj>(a as usize))).assign_bytes(&text);
                0
            }
            EE_UNITS_UB_STRINGS_RESET => {
                UB_SCRATCH.with(|s| {
                    let mut b = s.borrow_mut();
                    b.format.clear();
                    b.message.clear();
                    b.name.clear();
                });
                0
            }
            EE_UNITS_UB_POWER_NAME => {
                let sid = (c as u32 as i32).wrapping_add(32780); // IDS_CIV_POWER_BASE
                if let Some(bytes) = res_string_bytes(sid) {
                    UB_SCRATCH.with(|s| s.borrow_mut().name = bytes);
                }
                0
            }
            EE_UNITS_UB_UPGRADES_COPY => {
                let pl = rec::unit_player(a as usize) as u64;
                let items = crate::civilization::fields(player_civ(pl) as P).mPurchasedUpgrades.as_slice().to_vec();
                UB_SCRATCH.with(|s| s.borrow_mut().upgrades = items);
                0
            }
            EE_UNITS_UB_UPGRADES_SHUFFLE => {
                let mut items = UB_SCRATCH.with(|s| core::mem::take(&mut s.borrow_mut().upgrades));
                ee_sim::units::uu_direct::ai_random_shuffle(&mut items, |lo, hi| {
                    crate::gamecpp::app_direct::random_long(lo as i32, hi as i32) as i32
                });
                UB_SCRATCH.with(|s| s.borrow_mut().upgrades = items);
                0
            }
            EE_UNITS_UB_UPGRADES_COUNT => UB_SCRATCH.with(|s| s.borrow().upgrades.len() as i64),
            EE_UNITS_UB_UPGRADE_AT => UB_SCRATCH.with(|s| s.borrow().upgrades[c as usize] as i64),
            EE_UNITS_UB_UPGRADE_NAME => {
                #[cfg(not(test))]
                {
                    let tmp = wstr::WStr::new();
                    let ok = sys::ee_units_ub_body(EE_UNITS_UB_DO_UPGRADE_TEXT, 0, tmp.0 as u64, c, 0, 0);
                    let bytes = wstr::bytes(tmp.0);
                    UB_SCRATCH.with(|s| s.borrow_mut().name = bytes);
                    ok
                }
                #[cfg(test)]
                0
            }
            EE_UNITS_UB_ADAPTATION_FORMAT => {
                if let Some(bytes) = res_string_bytes(32900) {
                    // IDS_ACQUIRED_THROUGH_ADAPTATION
                    UB_SCRATCH.with(|s| s.borrow_mut().format = bytes);
                }
                0
            }
            EE_UNITS_UB_ADAPTATION_MESSAGE => {
                UB_SCRATCH.with(|s| {
                    let mut b = s.borrow_mut();
                    let msg = if let Some(pos) = b.format.windows(2).position(|w| w == b"%s") {
                        let mut out = Vec::with_capacity(b.format.len() + b.name.len());
                        out.extend_from_slice(&b.format[..pos]);
                        out.extend_from_slice(&b.name);
                        out.extend_from_slice(&b.format[pos + 2..]);
                        out
                    } else {
                        b.format.clone()
                    };
                    b.message = msg;
                });
                0
            }
            EE_UNITS_UB_ADAPTATION_CHAT => {
                let pl = rec::unit_player(a as usize);
                let msg = UB_SCRATCH.with(|s| s.borrow().message.clone());
                wstr::add_chat_line(
                    crate::gamecpp::pcolor(pl),
                    &wstr::bytes(crate::gamecpp::player_name(pl)),
                    &msg,
                    wstr::chat_time().wrapping_mul(2),
                    0,
                );
                0
            }
            EE_UNITS_UB_REPLANT_FARMS => {
                let uid = rec::rts(a as usize).mUnitID;
                let msg = crate::gamecpp::mrecord::new_record(
                    ee_sim::message_ids::EEMessageID::kMessageReplantFarms as u8,
                    &[crate::gamecpp::mrecord::EeGamecppMrValue {
                        integer: uid as i64,
                        floats: [0.0; 3],
                        is_float: false,
                        string: core::ptr::null(),
                        list: core::ptr::null(),
                        list_count: 0,
                        list_element: 0,
                    }],
                );
                crate::gamecpp::net::global().local_input(msg as *mut c_void, 0xff);
                0
            }
            EE_UNITS_UB_UNITS_OF_TYPE => {
                #[cfg(not(test))]
                {
                    let pid = (*rec::pl_rts(a as usize)).mPlayerID as i32;
                    let mut units = UB_SCRATCH.with(|s| core::mem::take(&mut s.borrow_mut().units));
                    let n = ee_sim::units::uu_ffi::player_units_of_type(c as i32, pid, &mut units);
                    UB_SCRATCH.with(|s| s.borrow_mut().units = units);
                    i64::from(n)
                }
                #[cfg(test)]
                0
            }
            EE_UNITS_UB_LIST_UNIT => UB_SCRATCH.with(|s| s.borrow().units[c as usize] as i64),
            EE_UNITS_UB_UNIT_TILES => {
                #[cfg(not(test))]
                {
                    let mut tiles = UB_SCRATCH.with(|s| core::mem::take(&mut s.borrow_mut().tiles));
                    ee_sim::units::uu_ffi::unit_tiles(1, a, &mut tiles);
                    UB_SCRATCH.with(|s| s.borrow_mut().tiles = tiles);
                }
                0
            }
            EE_UNITS_UB_UNITS_ON_TILES => {
                #[cfg(not(test))]
                {
                    let (tiles, mut units) = UB_SCRATCH.with(|s| {
                        let mut b = s.borrow_mut();
                        (b.tiles.clone(), core::mem::take(&mut b.units))
                    });
                    ee_sim::units::uu_ffi::units_on(&tiles, &mut units);
                    UB_SCRATCH.with(|s| s.borrow_mut().units = units);
                }
                0
            }
            EE_UNITS_UB_LIST_SIZE => UB_SCRATCH.with(|s| s.borrow().units.len() as i64),
            EE_UNITS_UB_LISTS_CLEAR => {
                UB_SCRATCH.with(|s| {
                    let mut b = s.borrow_mut();
                    b.units.clear();
                    b.tiles.clear();
                });
                0
            }
            EE_UNITS_UB_BUILD_WALL_GHOSTS => {
                #[cfg(not(test))]
                {
                    let corners = UB_SCRATCH.with(|s| s.borrow().corners.clone());
                    let corners_hdr: [*const i32; 3] = [
                        corners.as_ptr(),
                        corners.as_ptr().add(corners.len()),
                        corners.as_ptr().add(corners.capacity()),
                    ];
                    let args = ee_sim::units::ghost_make::EeUnitsGhostWalls {
                        tiles: core::ptr::with_exposed_provenance::<c_void>(a as usize),
                        corners: corners_hdr.as_ptr().cast(),
                        technology: c,
                        player: core::ptr::with_exposed_provenance_mut::<c_void>(b as usize),
                        rotation: 0.0,
                    };
                    sys::ee_units_ghost_build_walls(&args);
                }
                0
            }
            EE_UNITS_UB_CORNERS_CLEAR => {
                UB_SCRATCH.with(|s| s.borrow_mut().corners.clear());
                0
            }
            _ => 0,
        }
    }
}

/// `ee_units_ghost_host` (was `EEComplexUnit.cpp`).
/// cbindgen:ignore
pub fn ghost_host(op: i32, ghost: u64, a: u64, b: i64, c: i64) -> i64 {
    use ee_sim::units::ghost_body::*;
    use ee_sim::units::ghost_make::EE_UNITS_GHOST_NEW;
    use ee_sim::units::ghost_more::{EE_UNITS_GHOST_M_CLASS_NAME, EE_UNITS_GHOST_M_START_FRAME};
    let ghost = core::ptr::with_exposed_provenance_mut::<c_void>(ghost as usize);
    #[allow(unused_unsafe)]
    unsafe {
        let g_fields = || &*(ghost as *const ee_sim::units::obj_fields::EeUnitsGhostFields);
        let ghost_model = || -> usize {
            let gf = g_fields();
            let pl = gf.mPlayer as usize as u64;
            let cls = gf.mUnitClass as usize;
            let ut = (*rec::uc_fields(cls)).mUnitType as usize;
            let upg = ee_sim::units::player_upgrades::at(pl, ut);
            (*(upg as *const ee_sim::world::stats_fields::EeUnitsUnitClassUpgradeLinks)).mModel.raw()
        };
        match op {
            EE_UNITS_GHOST_HAS_AREA_EFFECT_3 => {
                #[cfg(not(test))]
                {
                    let pid = (*rec::pl_rts(g_fields().mPlayer as usize)).mPlayerID;
                    i64::from(
                        !crate::screens::civ_whole_ffi::ee_screens_aem_find(
                            addr_of!(gobj::gAEManager).cast_mut().cast(),
                            3,
                            (b as i32) as f32,
                            (c as i32) as f32,
                            pid,
                            true,
                            null_mut(),
                        )
                        .is_null(),
                    )
                }
                #[cfg(test)]
                0
            }
            EE_UNITS_GHOST_VIEW_CONTAINS => {
                let r = (*crate::gamecpp::rast::game_viewport()).view_rectangle;
                let pt = *(core::ptr::with_exposed_provenance::<ee_base::math::types::Ge2DPoint>(a as usize));
                i64::from(pt.x >= r.left && pt.x <= r.right && pt.y >= r.top && pt.y <= r.bottom)
            }
            EE_UNITS_GHOST_POINT_UNIT_OR_TILE => i64::from(crate::gamecpp::utilities::ee_gamecpp_point_unit_or_tile(
                core::ptr::with_exposed_provenance::<c_void>(a as usize),
                b as usize as *mut *mut c_void,
                core::ptr::with_exposed_provenance_mut::<c_void>(c as usize),
                true,
            )),
            EE_UNITS_GHOST_GET_MODEL => {
                let _ = ghost_model();
                0
            }
            EE_UNITS_GHOST_PICK_UNIT => {
                #[cfg(not(test))]
                {
                    crate::gamecpp::picker::ee_gamecpp_picker_pick(
                        crate::gamecpp::picker::unit_picker() as *mut c_void,
                        core::ptr::with_exposed_provenance::<f32>(a as usize),
                        0,
                        true,
                    ) as usize as i64
                }
                #[cfg(test)]
                0
            }
            EE_UNITS_GHOST_POINT_TILE_XY => {
                let xy = core::ptr::with_exposed_provenance_mut::<i32>(c as usize);
                crate::gamecpp::utilities::ee_gamecpp_point_tile_xy(
                    core::ptr::with_exposed_provenance::<c_void>(a as usize),
                    b as usize as *mut *mut c_void,
                    xy,
                    xy.add(1),
                    true,
                );
                0
            }
            EE_UNITS_GHOST_NEW => {
                #[cfg(not(test))]
                {
                    let unit_type = rec::uc(a as usize).mUnitType;
                    let obj = Box::into_raw(Box::new(EeGhostUnitObj {
                        fields: core::mem::zeroed(),
                        m_transformation: ee_base::math::types::GeTransformation::IDENTITY,
                    }));
                    ee_sim::units::ghost_more::ee_units_ghost_more(
                        ee_sim::units::ghost_more::EE_UNITS_GHOST_M_DO_CONSTRUCT,
                        obj.cast(),
                        core::ptr::with_exposed_provenance_mut::<c_void>(b as usize),
                        unit_type as i64,
                        c,
                    );
                    obj as usize as i64
                }
                #[cfg(test)]
                0
            }
            EE_UNITS_GHOST_M_START_FRAME => {
                let model = ghost_model();
                let frames = (*(model as *const ee_data::tables::EeDataGraphicObjectFields)).mStartFrames;
                frames[b as usize] as i64
            }
            EE_UNITS_GHOST_M_CLASS_NAME => class_name_ptr(g_fields().mUnitClass as usize) as usize as i64,
            _ => 0,
        }
    }
}

/// Rust-allocated `EEGhostUnit` (`EeUnitsGhostFields` base + `GETransformation mTransformation`).
#[cfg(not(test))]
#[repr(C)]
pub(crate) struct EeGhostUnitObj {
    pub fields: ee_sim::records::EeUnitsGhostFields,
    pub m_transformation: ee_base::math::types::GeTransformation,
}
