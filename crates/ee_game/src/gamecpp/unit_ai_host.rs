//! `EEUnitAI.cpp` hosts answered directly in Rust (sim round 3): unit AI script file I/O,
//! goal host (`GoalOp`), and unit helper host (`ee_units_uh_host`).
#![allow(clippy::unnecessary_cast, clippy::not_unsafe_ptr_arg_deref, clippy::missing_safety_doc)]

use core::cell::RefCell;
use core::ffi::{c_void, CStr};

use ee_base::fs::path_obj::FoundFile;
use ee_base::ustring::EeUWideStringObj;
use ee_sim::combat::goal_attack::EE_COMBAT_G_VERIFY_TARGET;
use ee_sim::units::goal_obj::ee_units_goal_register_host;
use ee_sim::units::goal_split::*;
use ee_sim::units::rust_goal::{
    run_goal, EeUnitsGoalContext, EeUnitsGoalHost, EeUnitsGoalIo, EE_UNITS_GOAL_DEBUG_LINE, EE_UNITS_GOAL_DUMP,
    EE_UNITS_GOAL_HOST_APPEND_CLASS_NAME,
};
use ee_sim::units::script::{read_script, ScriptFile};
use ee_sim::units::uh_body::{EE_UNITS_UH_TILE_DOPPELGANGERS, EE_UNITS_UH_TILE_DOPPELGANGER_UNIT};

use crate::gamecpp::global_objects as gobj;
use crate::gamecpp::records::{self as rec};
use crate::gamecpp::{wstr, P};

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
    pub(crate) use ee_sim::units::uu_body::game::ee_units_ub_body;
    pub(crate) use ee_sim::units::uu_ffi::ee_units_uu_targetable;
    pub(crate) use ee_sim::units::uu_search::game::ee_units_sr_search_target;
}

struct UnitScript(Option<FoundFile>);
impl ScriptFile for UnitScript {
    fn find(&mut self, name: &[u8]) -> bool {
        self.0 = super::startup::with_data_path(|path| path.find_owned(name).ok()).flatten();
        self.0.is_some()
    }
    fn open(&mut self) -> bool {
        self.0.as_mut().is_some_and(|f| f.file_mut().open(FILE_ACCESS_READ) == 0)
    }
    fn length(&self) -> u32 {
        let mut len = 0;
        if let Some(f) = &self.0 {
            f.file().length(&mut len);
        }
        len
    }
    fn read_bytes(&mut self, bytes: &mut [u8]) {
        if let Some(f) = &mut self.0 {
            f.file_mut().read_bytes(bytes);
        }
    }
    fn close(&mut self) {
        self.0 = None;
    }
}

pub fn load_unit_script(name: &[u8]) -> Option<Vec<u8>> {
    read_script(&mut UnitScript(None), name)
}

/// `WonderStartedChat`: notice of another player's wonder in the chat log.
fn wonder_started_chat(unit: usize, target: usize) {
    use crate::screens::editor_selt::{c_format, EeScreensSeltArg as Arg};
    let mut fmt = EeUWideStringObj::new();
    let mut name = EeUWideStringObj::new();
    wstr::resource(&mut fmt as *mut _ as P, IDS_HAS_STARTED_CONSTRUCTING_WONDER);
    let target_class = rec::unit_class(target);
    wstr::resource(&mut name as *mut _ as P, rec::uc(target_class).mNameStringID as i64);
    let pl = rec::unit_player(unit);
    let pl_name = rec::ref_of(ee_sim::units::player_objects::names_of(pl as u64)).mName.bytes_vec();
    let out = c_format(fmt.bytes(), &[Arg::Text(&pl_name), Arg::Text(name.bytes())]);
    wstr::add_chat_text(&out);
    wstr::free_wide(&mut fmt);
    wstr::free_wide(&mut name);
}

/// `GoalOp`: world host for unit goals (was `EEUnitAI.cpp`).
pub fn goal_host_op(ctx: &EeUnitsGoalContext, op: i32, targets: [u64; 2], io: &mut EeUnitsGoalIo) -> i64 {
    let [a, b] = targets;
    match op {
        EE_UNITS_GOAL_HOST_X_HAS_TEXT => i64::from(!ctx.text.is_null()),
        EE_UNITS_GOAL_HOST_X_APPEND_TEXT => {
            wstr::append(ctx.text as usize, io.text.as_bytes());
            0
        }
        EE_UNITS_GOAL_HOST_X_APPEND_DUMP => {
            ctx.dump.borrow_mut().push_str(&io.text);
            0
        }
        EE_UNITS_GOAL_HOST_APPEND_CLASS_NAME => {
            if let Some(name) = rec::try_with_unit_class(a as usize, |class| class.name_str().to_owned()) {
                wstr::append(ctx.text as usize, name.as_bytes());
            }
            0
        }
        EE_UNITS_GOAL_HOST_X_RANDOM_CONTINENT => super::app_direct::goal_random_continent() as i64,
        EE_UNITS_GOAL_HOST_X_NODE_NEW_CLASS => {
            let node = crate::tech_tree::objects::live(a as usize);
            let ev_id = crate::tech_tree::objects::nd(node).mResearchedEvent;
            let eff_idx = ee_sim::scenario::event::event_effect_index(ev_id, 0).expect("researched event effect");
            let eff = ee_sim::scenario::event::effect_by_index(eff_idx as u32).expect("event effect");
            eff.mNewUnitClass as i64
        }
        EE_UNITS_GOAL_HOST_X_MAIN_GAME_FORM => crate::screens::ui_objects::main_game_form() as usize as i64,
        EE_UNITS_GOAL_HOST_X_REFRESH_GROUP => {
            crate::gamecpp::records::with_main_form(|r| r.mRefreshGroup = true);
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
        _ => 0,
    }
}

/// Registers [`goal_host_op`] with `ee_sim` (was `EEUnitAI.cpp`'s static `sGoalHostRegistered`).
pub(crate) fn register_goal_host() {
    ee_units_goal_register_host(goal_host_op);
}

fn run_goal_cmd(cmd: i32, goal: u64, ctx: EeUnitsGoalContext) -> String {
    let host = EeUnitsGoalHost { context: ctx, op: goal_host_op };
    let mut io = EeUnitsGoalIo::default();
    let k = ee_sim::units::goal_obj::goal_kind_at(goal as usize);
    run_goal((cmd, k), goal, (0, 0), &mut io, &host);
    host.context.dump.into_inner()
}

pub(crate) fn goal_dump(goal: usize) -> String {
    if goal == 0 {
        return String::new();
    }
    run_goal_cmd(EE_UNITS_GOAL_DUMP, goal as u64, EeUnitsGoalContext::default())
}

/// `EEUGRust::GetDebugLine(UWideString&)` (was `EEUnitAI.cpp`).
pub fn ee_gamecpp_goal_debug_line(goal: u64, text: *mut c_void) {
    let ctx = EeUnitsGoalContext { text, ..Default::default() };
    run_goal_cmd(EE_UNITS_GOAL_DEBUG_LINE, goal, ctx);
}

/// `ee_units_uh_host` (was `EEUnitAI.cpp`).
/// cbindgen:ignore
pub fn uh_host(op: i32, _a: u64, b: u64, c: i64, _d: i64) -> i64 {
    match op {
        EE_UNITS_UH_TILE_DOPPELGANGERS => crate::gamecpp::map::tile_doppelgangers(b as P).len() as i64,
        EE_UNITS_UH_TILE_DOPPELGANGER_UNIT => {
            crate::gamecpp::map::tile_doppelgangers(b as P).get(c as usize).map_or(0, |&d| rec::dop::unit(d) as i64)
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
    match which {
        EE_UNITS_UU_SOUND_SEEN => {
            let loc = *location.unwrap_or(&[0.0; 3]);
            let x = loc[0].floor() as i32 as u32;
            let y = loc[1].floor() as i32 as u32;
            let token = rec::world_read();
            let Some(world) = ee_sim::world::view::WorldView::global(&token) else { return 0.0 };
            let Some(tile) = world.map().and_then(|map| map.tile(i64::from(x), i64::from(y))) else {
                return 0.0;
            };
            if world
                .current_player()
                .is_some_and(|player| player.sees_all() || tile.visibility(player.id() as usize) > 1)
            {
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
        EE_UNITS_UU_SOUND_Y_CLIP => rec::ref_of(crate::gamecpp::rast::game_viewport()).y_clipping_plane,
        EE_UNITS_UU_SOUND_ZOOM => crate::gamecpp::camera_io::zoom(),
        _ => 0.0,
    }
}

/// `ee_units_uu_host_world` (was `EEFOFindNewTargetNearOldTarget.cpp`).
/// cbindgen:ignore
pub fn uu_host_world(which: i32, a: u64, b: u64, _c: u64, _x: i32, _y: i32, _f: f32) -> u64 {
    match which {
        25 => {
            if a != 0 {
                rec::at_head_mut::<ee_sim::world::Tile>(a as usize, 0).add_unit(b);
            }
            0
        }
        35 => {
            #[cfg(not(test))]
            {
                // UW_UNIT_UNDER_MOUSE uses -1 for an empty view. A form registry
                // token cannot be dereferenced as a Rust scenario editor form.
                use crate::screens::{editor_groups::TAB_UNITS, editor_groups_ffi::unit_tab};
                unit_tab(TAB_UNITS as usize + 1).map_or(-1, |tab| tab.state().under_mouse) as i64 as u64
            }
            #[cfg(test)]
            0
        }
        _ => 0,
    }
}

// ---- EEUnitClass.cpp upgrade lock host

/// `ee_units_upgrade_host` (was `EEUnitClass.cpp`).
/// cbindgen:ignore
pub fn upgrade_host(op: i32) -> i32 {
    use ee_base::ts::safe::OwnedSection;
    use ee_sim::units::upgrade_media::{
        EE_UNITS_UPGRADE_OP_DATABASE_ENTER, EE_UNITS_UPGRADE_OP_DATABASE_LEAVE, EE_UNITS_UPGRADE_OP_UPGRADE_ENTER,
        EE_UNITS_UPGRADE_OP_UPGRADE_LEAVE,
    };
    use std::sync::LazyLock;
    static DB_LOCK: LazyLock<OwnedSection> = LazyLock::new(OwnedSection::default);
    static UPG_LOCK: LazyLock<OwnedSection> = LazyLock::new(OwnedSection::default);
    match op {
        EE_UNITS_UPGRADE_OP_DATABASE_ENTER => DB_LOCK.enter(),
        EE_UNITS_UPGRADE_OP_DATABASE_LEAVE => DB_LOCK.leave(),
        EE_UNITS_UPGRADE_OP_UPGRADE_ENTER => UPG_LOCK.enter(),
        EE_UNITS_UPGRADE_OP_UPGRADE_LEAVE => UPG_LOCK.leave(),
        _ => {}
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

/// `ee_rtsucpp_dummy_head`, `_head_first_slot` (was `EEComplexUnit.cpp`).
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
    use ee_sim::units::player_objects::{with_player_civ, with_player_civ_mut};
    use ee_sim::units::uu_body::*;
    match op {
        EE_UNITS_UB_HAS_UPGRADE => with_player_civ(a, |_, civ| {
            i64::from(civ.mPurchasedUpgrades.as_slice().iter().any(|&item| i64::from(item) == c))
        })
        .unwrap_or_default(),
        EE_UNITS_UB_AVAILABLE_POINTS => {
            with_player_civ(a, |_, civ| i64::from(civ.mAvailablePoints)).unwrap_or_default()
        }
        EE_UNITS_UB_CAN_AFFORD => {
            let (ok, cost) = crate::civilization::price(a, c as u32);
            UB_SCRATCH.with(|s| s.borrow_mut().cost = cost);
            i64::from(ok)
        }
        EE_UNITS_UB_SET_POINTS_AND_MAX => {
            let cost = UB_SCRATCH.with(|s| s.borrow().cost);
            with_player_civ_mut(a, |_, f| {
                let max = f.mMaxPoints.wrapping_add(cost);
                f.mAvailablePoints = max;
                f.mMaxPoints = max;
            });
            0
        }
        EE_UNITS_UB_BUY => {
            crate::civilization::buy_for_player(a, c as u32);
            0
        }
        EE_UNITS_UB_SET_POINTS => {
            with_player_civ_mut(a, |_, civ| civ.mAvailablePoints = c as u32);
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
            crate::physics::sum_others_influence(c as u32, area)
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
            #[cfg(not(test))]
            let (cat, idx) = crate::screens::civ_manager_ffi::ee_screens_civm_split(c as u32);
            #[cfg(test)]
            let (cat, idx) = (0, 0);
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
            let category = UB_SCRATCH.with(|s| s.borrow().attr[0] as u32);
            let name_id = ee_sim::tech::civ::ee_tech_civ_category(category).map(|entry| entry.mNameID);
            UB_SCRATCH.with(|s| s.borrow_mut().string_id = name_id.unwrap_or(0));
            i64::from(name_id.is_some())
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
            wstr::assign(a as usize, &text);
            0
        }
        EE_UNITS_UB_POWER_TEXT => {
            let text = UB_SCRATCH.with(|s| s.borrow().attribute.clone());
            wstr::assign(a as usize, &text);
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
            let items = with_player_civ(pl, |_, civ| civ.mPurchasedUpgrades.as_slice().to_vec()).unwrap_or_default();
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
                &crate::gamecpp::player_name(pl),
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
                &[crate::gamecpp::mrecord::EeGamecppMrValue::integer(uid as i64)],
            );
            crate::gamecpp::net::global().local_input(msg, 0xff);
            0
        }
        EE_UNITS_UB_UNITS_OF_TYPE => {
            #[cfg(not(test))]
            {
                let Some(pid) = ee_sim::units::player::with_player(a, |pl| pl.raw_id() as i32) else {
                    UB_SCRATCH.with(|s| s.borrow_mut().units.clear());
                    return 0;
                };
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
        _ => 0,
    }
}

/// Answer a single placement preview query with caller-owned outputs.
pub fn ghost_host(ghost: u64, request: ee_sim::units::ghost_body::GhostRequest<'_>) -> i64 {
    use ee_sim::units::ghost_body::GhostRequest::*;
    // the ghost's record by value (`ghost` its id's `to_raw`; a gone one reads as the default)
    let g_fields = || rec::ghost(ghost).map(|g| g.fields).unwrap_or_default();
    let ghost_model = || {
        let gf = g_fields();
        let unit_type = rec::with_class_at(gf.mUnitClass?.index(), |class| class.unit_class().fields.mUnitType)?;
        let upgrade = ee_sim::units::player_upgrades::upgrade(gf.mPlayer.raw() as u64, i64::from(unit_type));
        ee_sim::world::unit_class_upgrade::with_upgrade(upgrade, |record| record.links.mModel.raw() as u64)
    };
    match request {
        AreaEffect { x, y } => {
            #[cfg(not(test))]
            {
                let pid = rec::pl_rts_mut(g_fields().mPlayer.raw()).mPlayerID;
                i64::from(
                    crate::screens::civ_whole_ffi::ee_screens_aem_find(3, x as f32, y as f32, pid, true, None)
                        .is_some(),
                )
            }
            #[cfg(test)]
            {
                let _ = (x, y);
                0
            }
        }
        ViewContains(pt) => {
            let r = crate::gamecpp::rast::game_viewport_ref().view_rectangle;
            i64::from(pt.x >= r.left && pt.x <= r.right && pt.y >= r.top && pt.y <= r.bottom)
        }
        Ground(mut screen, out) => {
            let mut tile = core::ptr::null_mut();
            let mut point = ee_base::math::types::Ge3DPoint::default();
            let found = crate::gamecpp::utilities::ee_gamecpp_point_unit_or_tile(
                core::ptr::from_mut(&mut screen).cast_const().cast(),
                &mut tile,
                core::ptr::from_mut(&mut point).cast(),
                true,
            );
            *out = [point.x, point.y, point.z];
            i64::from(found)
        }
        Model => {
            let _ = ghost_model();
            0
        }
        PickUnit(pt) => {
            #[cfg(not(test))]
            {
                crate::gamecpp::picker::pick_default_at([pt.x, pt.y], 0, true) as i64
            }
            #[cfg(test)]
            {
                let _ = pt;
                0
            }
        }
        Tile(mut screen, [x, y]) => {
            let mut tile = core::ptr::null_mut();
            crate::gamecpp::utilities::ee_gamecpp_point_tile_xy(
                core::ptr::from_mut(&mut screen).cast_const().cast(),
                &mut tile,
                x,
                y,
                true,
            );
            0
        }
        StartFrame(index) => ghost_model()
            .and_then(crate::preload_media::graphic_object_fields_by_handle)
            .and_then(|model| model.mStartFrames.get(index).copied())
            .map_or(0, i64::from),
    }
}
