//! `EEComplexUnit.cpp` hosts answered directly in Rust (sim round 4):
//! `ee_units_cu_host`, `ee_units_eu_host`, and `ee_units_dm_host`.
#![allow(clippy::unnecessary_cast, clippy::not_unsafe_ptr_arg_deref, clippy::missing_safety_doc)]
#![cfg_attr(test, allow(unused_imports, dead_code, unused_variables))]

use core::cell::RefCell;
use core::ffi::c_void;

use ee_base::fs::spec::EeFsSpec;
use ee_base::fs::CppFile;

use crate::gamecpp::records::{self as rec};
use crate::gamecpp::wstr;

/// cbindgen:ignore
#[cfg(not(test))]
mod sys {
    pub(crate) use crate::screens::civ_whole_ffi::ee_screens_aem_collect;
    pub(crate) use ee_sim::units::dm_dop::game::ee_units_dm_dop;
    pub(crate) use ee_sim::units::dop_more::game::ee_units_dop_more;
}

pub(crate) fn insurance_notice(player: u64, text: &[u8]) {
    wstr::add_chat_line(crate::gamecpp::pcolor(player as usize), b"", text, 5000, 2);
}

fn write_fs_str(spec: *mut EeFsSpec, s: &[u8]) {
    CppFile(spec.cast()).as_file_mut().write_bytes(s);
}

thread_local! {
    static CU_LEAKED: RefCell<Vec<usize>> = const { RefCell::new(Vec::new()) };
}

/// Callback for `EEComplexUnit::sMemoryPool.GetUsed` (called from `ee_units_cu_cpp_pool`).
/// cbindgen:ignore
pub fn cu_leaked_push(unit: usize) {
    CU_LEAKED.with(|v| v.borrow_mut().push(unit));
}

/// `ee_units_cu_host` (was `EEComplexUnit.cpp`).
/// cbindgen:ignore
#[allow(unused_variables)]
pub fn cu_host(op: i32, unit: u64, a: u64, b: i64, c: i64, io_f: Option<&mut [f32; 4]>) -> i64 {
    use ee_sim::units::cu_body::*;
    use ee_sim::units::cu_dump::EE_UNITS_CU_DESCRIBE_GOAL;
    use ee_sim::units::cu_life::*;
    use ee_sim::units::cu_misc::*;
    use ee_sim::units::cu_small::*;
    use ee_sim::units::cu_world::*;
    use ee_sim::units::u12a_small::*;
    let u = unit as usize;
    let unit = core::ptr::with_exposed_provenance_mut::<c_void>(u);
    match op {
        EE_UNITS_CU_T_POOL_NEW
        | EE_UNITS_CU_T_NODE_POOL_SET_SIZE
        | EE_UNITS_CU_T_POOL_SET_SIZE
        | EE_UNITS_CU_T_POOL_DUMP_STATS
        | EE_UNITS_CU_T_POOL_RELEASE
        | EE_UNITS_CU_S_LEAKED_GET
        | EE_UNITS_CU_S_POOL_DELETE
        | EE_UNITS_CU_RESET_GOAL_QUEUES
        | EE_UNITS_CU_RESIZE_GOAL_QUEUES => {
            #[cfg(not(test))]
            {
                super::unit_objs::complex_pool_op(op, unit, b, c)
            }
            #[cfg(test)]
            0
        }
        EE_UNITS_CU_T_LEAKED_ZERO_REFERENCES => {
            if let Some(handle) = CU_LEAKED.with(|v| v.borrow().get(b as usize).copied()) {
                rec::with_units_mut(|units| {
                    if let Some(id) = rec::unit_id_in(units, handle as u64) {
                        units.set_holders(id, 0);
                    }
                });
            }
            0
        }
        EE_UNITS_CU_S_LEAKED_CLEAR => {
            CU_LEAKED.with(|v| v.borrow_mut().clear());
            0
        }
        EE_UNITS_CU_S_LEAKED_COUNT => CU_LEAKED.with(|v| v.borrow().len() as i64),
        EE_UNITS_CU_S_LEAKED_HEADER => {
            write_fs_str(
                core::ptr::with_exposed_provenance_mut::<EeFsSpec>(a as usize),
                b"\n\n**********LEAKED UNITS*********\n\n",
            );
            0
        }
        EE_UNITS_CU_S_LEAKED_LINE => {
            #[cfg(not(test))]
            {
                let Some(lu) = CU_LEAKED.with(|v| v.borrow().get(b as usize).copied()) else {
                    return 0;
                };
                let Some((x, y, id, cmd, growth)) = rec::try_with_unit(lu, |unit| {
                    (unit.rts.mTileX, unit.rts.mTileY, unit.rts.mUnitID, unit.complex.mCommand, unit.complex.mGrowth)
                }) else {
                    return 0;
                };
                let cname = rec::try_with_unit_class(lu, |class| class.name_str().to_owned()).unwrap_or_default();
                let cmd_type = ee_sim::units::script::action_kind(ee_sim::ids::ActionHandle::opt_raw(cmd) as u64)
                    .unwrap_or_default();
                let raw = ee_sim::units::script::action_name(cmd_type);
                let aname = String::from_utf8_lossy(raw.strip_suffix(b"\0").unwrap_or(raw));
                let line = format!(
                        "Leaking Unit: {cname} at ({x},{y}). UnitID: {id} with action:{aname}, with {growth:.6} growth rate\n"
                    );
                write_fs_str(core::ptr::with_exposed_provenance_mut::<EeFsSpec>(a as usize), line.as_bytes());
            }
            0
        }
        EE_UNITS_CU_DEBUG_DEAD_CITIZEN => 0,
        EE_UNITS_CU_CANCEL_PATHS => {
            #[cfg(not(test))]
            {
                ee_sim::astar::pm::call(ee_sim::astar::pm::PathCall::CancelPaths { unit: u as u64, auto_paths: true });
            }
            0
        }
        EE_UNITS_CU_UI_UPDATE_JIT => {
            crate::gamecpp::msg_direct::ui_update_jit();
            0
        }
        EE_UNITS_CU_PART_REPLANT => {
            let uid = rec::rts(a as usize).mUnitID;
            let msg = crate::gamecpp::mrecord::new_record(
                ee_sim::message_ids::EEMessageID::kMessageReplantFarms as u8,
                &[crate::gamecpp::mrecord::EeGamecppMrValue::integer(uid as i64)],
            );
            crate::gamecpp::net::global().local_input(msg, 0xff);
            0
        }
        EE_UNITS_CU_NEW_ORBITAL => {
            if let Some(src) = crate::preload_media::graphic_orbital(a as usize, b as usize) {
                rec::cx(u).mOrbitals[b as usize] = src;
            }
            0
        }
        EE_UNITS_CU_MODEL_WHEEL_COUNT | EE_UNITS_CU_GRAPHIC_WHEEL_COUNT => {
            crate::preload_media::graphic_wheel_count(a as usize) as i64
        }
        EE_UNITS_CU_NEW_WHEEL => {
            if let Some(src) = crate::preload_media::graphic_wheel(a as usize, b as usize) {
                rec::cx(u).mWheels[b as usize] = src;
            }
            0
        }
        EE_UNITS_CU_DESCRIBE_GOAL => {
            let goal = rec::cx(u).mGoalState.map_or(0, ee_sim::ids::GoalId::to_raw);
            crate::gamecpp::unit_ai_host::ee_gamecpp_goal_debug_line(
                goal,
                core::ptr::with_exposed_provenance_mut::<c_void>(a as usize),
            );
            0
        }
        EE_UNITS_CU_COLLECT_EFFECTS => {
            #[cfg(not(test))]
            {
                let Some((x, y)) = rec::try_with_unit(u, |unit| {
                    let loc = &unit.physical_model.location;
                    (loc.m[0][3], loc.m[1][3])
                }) else {
                    return 0;
                };
                if let Some(io_f) = io_f {
                    io_f[0] = x;
                    io_f[1] = y;
                }
                sys::ee_screens_aem_collect(f32::from_bits(b as u32), x, y, c as u32, u);
            }
            0
        }
        EE_UNITS_CU_AFFECTING_KIND | EE_UNITS_CU_AFFECTING_GRAPHIC => {
            let Some(effect) =
                rec::try_with_unit(u, |unit| unit.complex.mAffectingAreaEffects.items().get(b as usize).copied())
                    .flatten()
            else {
                return 0;
            };
            let (kind, graphic) = crate::screens::area_effect_obj::affecting_template(effect.raw());
            if op == EE_UNITS_CU_AFFECTING_KIND {
                i64::from(kind)
            } else {
                graphic as i64
            }
        }
        _ => 0,
    }
}

/// `ee_units_eu_host` (was `EEComplexUnit.cpp`).
/// cbindgen:ignore
pub fn eu_host(op: i32, unit: u64) -> i64 {
    use ee_sim::units::eu_more::EE_UNITS_EUM_DELETE;
    match op {
        EE_UNITS_EUM_DELETE => {
            #[cfg(not(test))]
            super::unit_objs::unit_delete(core::ptr::with_exposed_provenance_mut(unit as usize));
            0
        }
        _ => 0,
    }
}

/// `ee_units_dm_host` (was `EEComplexUnit.cpp` / `EEDoppelgangerManager`).
/// cbindgen:ignore
pub fn dm_host(op: i32, a: u64, b: i64, _c: i64) -> i64 {
    use ee_sim::units::dm_body::{
        EE_UNITS_DM_COMPLEX_POOL_DELETE, EE_UNITS_DM_DOPPELGANGER_AT, EE_UNITS_DM_NEW, EE_UNITS_DM_NUM_DOPPELGANGERS,
        EE_UNITS_DM_POOL_DELETE,
    };
    use ee_sim::units::dm_dop::EE_UNITS_DM_DG_DO_RESET;
    use ee_sim::units::dop_calls::EE_UNITS_DC_CLEAR;
    use ee_sim::units::dop_more::EE_UNITS_DOPX_DO_RESET;
    match op {
        EE_UNITS_DM_NUM_DOPPELGANGERS => {
            let dops = crate::gamecpp::map::tile_doppelgangers(a as usize);
            dops.len() as i64
        }
        EE_UNITS_DM_DOPPELGANGER_AT => {
            // the doppelganger crosses the manager's integer answer as its id (`to_raw`)
            let dops = crate::gamecpp::map::tile_doppelgangers(a as usize);
            dops[b as usize].to_raw() as i64
        }
        EE_UNITS_DM_NEW => {
            #[cfg(not(test))]
            {
                let null = core::ptr::null_mut();
                let is_complex = b != 0;
                let handle = ee_sim::units::obj_fields::new_doppelganger(is_complex);
                sys::ee_units_dm_dop(EE_UNITS_DM_DG_DO_RESET, handle, null, null, null);
                if is_complex {
                    ee_sim::units::obj_fields::with_doppelganger_mut(handle, |d| d.base.mIsComplex = true);
                    sys::ee_units_dop_more(EE_UNITS_DOPX_DO_RESET, handle, 0, 0);
                }
                handle as i64
            }
            #[cfg(test)]
            0
        }
        EE_UNITS_DM_COMPLEX_POOL_DELETE => {
            #[cfg(not(test))]
            if a != 0 {
                ee_sim::units::dop_calls::ee_units_dop_call(EE_UNITS_DC_CLEAR, a, core::ptr::null_mut(), 0, 0);
                ee_sim::units::obj_fields::with_doppelganger_mut(a, |d| d.base.mIsComplex = false);
                let _ = ee_sim::units::obj_fields::remove_doppelganger(a);
            }
            0
        }
        EE_UNITS_DM_POOL_DELETE => {
            #[cfg(not(test))]
            if a != 0 {
                ee_sim::units::dop_calls::ee_units_dop_call(EE_UNITS_DC_CLEAR, a, core::ptr::null_mut(), 0, 0);
                let _ = ee_sim::units::obj_fields::remove_doppelganger(a);
            }
            0
        }
        _ => 0,
    }
}
