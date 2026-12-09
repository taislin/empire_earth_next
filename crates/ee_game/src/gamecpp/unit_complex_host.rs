//! `EEComplexUnit.cpp` hosts answered directly in Rust (sim round 4):
//! `ee_units_cu_host`, `ee_units_eu_host`, and `ee_units_dm_host`.
#![allow(clippy::unnecessary_cast, clippy::not_unsafe_ptr_arg_deref, clippy::missing_safety_doc)]
#![cfg_attr(test, allow(unused_imports, dead_code, unused_variables))]

use core::cell::RefCell;
use core::ffi::{c_char, c_void, CStr};

use ee_base::fs::spec::EeFsSpec;
use ee_base::fs::CppFile;

use crate::gamecpp::records::{self as rec};
use crate::gamecpp::wstr;

fn gobj_of(a: u64) -> *const crate::preload_media::EeGameGraphicObject {
    a as usize as *const crate::preload_media::EeGameGraphicObject
}

/// `EEOrbital` / `EEWheel` layout (no vtable, 16 bytes, ee/EEGraphicObject.h, ee/EEWheel.h).
#[repr(C)]
#[derive(Clone, Copy)]
struct EeSubPart {
    model: *mut c_void,
    a: f32,
    b: f32,
}

/// cbindgen:ignore
#[cfg(not(test))]
mod sys {
    pub(crate) use crate::screens::civ_whole_ffi::ee_screens_aem_collect;
    use core::ffi::c_void;
    pub(crate) use ee_sim::units::dm_dop::game::ee_units_dm_dop;
    pub(crate) use ee_sim::units::dop_more::game::ee_units_dop_more;
    pub(crate) use ee_sim::units::script::ee_units_script_action_name;
    pub(crate) use ee_sim::units::unit_bulk::ee_units_complex_dump;
    extern "C" {
        pub fn fwrite(ptr: *const c_void, size: usize, nmemb: usize, stream: *mut c_void) -> usize;
    }
}

fn dump_write(file: *mut c_void, text: &str) {
    #[cfg(not(test))]
    // SAFETY: `file` is the dump's open `FILE*`
    super::fwrite_bytes(file as usize, text.as_bytes());
    #[cfg(test)]
    let _ = (file, text);
}

fn class_name_ptr(cls: usize) -> *const c_char {
    let u = rec::at_head_mut::<ee_sim::world::UnitClass>(rec::class_ptr(cls) as usize, 0).name_ustring();
    if u.is_null() {
        core::ptr::null()
    } else {
        rec::at_head_mut::<ee_base::ustring::EeUString>(u as usize, 0).string
    }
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
    use ee_sim::units::cu_cargo::EE_UNITS_CU_CONTACT_ADD_HEAD;
    use ee_sim::units::cu_dump::*;
    use ee_sim::units::cu_life::*;
    use ee_sim::units::cu_misc::*;
    use ee_sim::units::cu_small::*;
    use ee_sim::units::cu_world::*;
    use ee_sim::units::u12a_small::*;
    let u = unit as usize;
    let unit = core::ptr::with_exposed_provenance_mut::<c_void>(u);
    #[allow(unused_unsafe)]
    unsafe {
        match op {
            EE_UNITS_CU_T_POOL_NEW
            | EE_UNITS_CU_T_NODE_POOL_SET_SIZE
            | EE_UNITS_CU_T_POOL_SET_SIZE
            | EE_UNITS_CU_T_POOL_DUMP_STATS
            | EE_UNITS_CU_T_POOL_RELEASE
            | EE_UNITS_CU_S_LEAKED_GET
            | EE_UNITS_CU_S_POOL_DELETE
            | EE_UNITS_CU_CONTACT_ADD_HEAD
            | EE_UNITS_CU_CONTACTS_CLEAR
            | EE_UNITS_CU_CONTACTS_REMOVE
            | EE_UNITS_CU_RESET_GOAL_QUEUES
            | EE_UNITS_CU_RESIZE_GOAL_QUEUES => {
                #[cfg(not(test))]
                {
                    super::unit_objs::complex_pool_op(op, unit, a, b, c)
                }
                #[cfg(test)]
                0
            }
            EE_UNITS_CU_T_LEAKED_ZERO_REFERENCES => {
                let leaked_u = CU_LEAKED.with(|v| v.borrow()[b as usize]);
                let handled = crate::gamecpp::records::with_units_mut(|units| {
                    crate::gamecpp::records::unit_id_in(units, leaked_u as u64)
                        .is_some_and(|id| units.set_holders(id, 0))
                });
                if !handled {
                    *(leaked_u as *mut i32) = 0;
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
                    let lu = CU_LEAKED.with(|v| v.borrow()[b as usize]);
                    let cls = rec::unit_class(lu);
                    let cname = CStr::from_ptr(class_name_ptr(cls)).to_string_lossy();
                    let r = rec::rts(lu);
                    let cx = rec::cx(lu);
                    let cmd_type = *(ee_sim::ids::ActionHandle::opt_raw(cx.mCommand) as *const u32);
                    let aname = CStr::from_ptr(sys::ee_units_script_action_name(cmd_type)).to_string_lossy();
                    let line = format!(
                        "Leaking Unit: {} at ({},{}). UnitID: {} with action:{}, with {:.6} growth rate\n",
                        cname, r.mTileX, r.mTileY, r.mUnitID, aname, cx.mGrowth
                    );
                    write_fs_str(core::ptr::with_exposed_provenance_mut::<EeFsSpec>(a as usize), line.as_bytes());
                }
                0
            }
            EE_UNITS_CU_S_INSURANCE_CHAT_LINE => {
                let pl = a as usize;
                let text = CStr::from_ptr(core::ptr::with_exposed_provenance::<c_char>(b as usize)).to_bytes();
                wstr::add_chat_line(crate::gamecpp::pcolor(pl), b"", text, 5000, 2);
                0
            }
            EE_UNITS_CU_DEBUG_DEAD_CITIZEN => 0,
            EE_UNITS_CU_CANCEL_PATHS => {
                #[cfg(not(test))]
                {
                    ee_sim::astar::pm::call(ee_sim::astar::pm::PathCall::CancelPaths {
                        unit: u as u64,
                        auto_paths: true,
                    });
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
            EE_UNITS_CU_NEW_ORBITAL => {
                let begin = (*gobj_of(a)).mOrbitals.first.cast::<*const EeSubPart>();
                let src = *(*begin.add(b as usize));
                rec::cx(u).mOrbitals[b as usize] = ee_sim::world::unit_fields::EeUnitsOrbital {
                    model: src.model as usize,
                    speed: src.a,
                    angle: src.b,
                };
                0
            }
            EE_UNITS_CU_MODEL_WHEEL_COUNT | EE_UNITS_CU_GRAPHIC_WHEEL_COUNT => {
                let (begin, end) = ((*gobj_of(a)).mWheels.first, (*gobj_of(a)).mWheels.last);
                if begin.is_null() || end <= begin {
                    0
                } else {
                    end.offset_from(begin) as i64
                }
            }
            EE_UNITS_CU_NEW_WHEEL => {
                let begin = (*gobj_of(a)).mWheels.first.cast::<*const EeSubPart>();
                let src = *(*begin.add(b as usize));
                rec::cx(u).mWheels[b as usize] =
                    ee_sim::world::unit_fields::EeUnitsWheel { model: src.model as usize, radius: src.a, angle: src.b };
                0
            }
            EE_UNITS_CU_DUMP_PART => {
                #[cfg(not(test))]
                {
                    let un = rec::un(u);
                    sys::ee_units_complex_dump(
                        b as u32,
                        rec::rts(u),
                        un,
                        rec::cx(u),
                        rec::uc(rec::class_handle(un.mUnitClass)),
                        rec::stats(ee_sim::ids::StatsHandle::opt_raw(un.mStats)),
                        &*(core::ptr::with_exposed_provenance::<c_void>(c as usize))
                            .cast::<ee_sim::units::unit_bulk::EeUnitsComplexDumpIn>(),
                        dump_write,
                        core::ptr::with_exposed_provenance_mut::<c_void>(a as usize),
                    );
                }
                0
            }
            EE_UNITS_CU_DUMP_GOAL => {
                #[cfg(not(test))]
                {
                    let q = (*(u as *const ee_sim::world::unit::Unit)).goal_queues()[b as usize]
                        as *const ee_sim::units::goals::EeUnitsGoalQueue;
                    let goal =
                        (*q).goal(c as usize).unwrap_or(0) as usize as *const ee_sim::units::goal_obj::EeUnitsGoalBase;
                    crate::gamecpp::unit_ai_host::ee_gamecpp_goal_dump(
                        goal,
                        core::ptr::with_exposed_provenance_mut::<c_void>(a as usize),
                    );
                }
                0
            }
            EE_UNITS_CU_DUMP_WAYPOINT => {
                #[cfg(not(test))]
                {
                    let wp = &(*(u as *const ee_sim::world::unit::Unit))
                        .waypoints
                        .as_deref()
                        .expect("live complex unit waypoints")[b as usize];
                    let line = format!(
                        "OUT OF SYNCH DUMP:  Waypoint[{}]: X:{:.6}, Y:{:.6}, Z:{:.6}\n",
                        b as i32, wp.location[0] as f64, wp.location[1] as f64, wp.location[2] as f64
                    );
                    sys::fwrite(
                        line.as_ptr().cast(),
                        1,
                        line.len(),
                        core::ptr::with_exposed_provenance_mut::<c_void>(a as usize),
                    );
                }
                0
            }
            EE_UNITS_CU_DESCRIBE_GOAL => {
                let goal = rec::cx(u).mGoalState.map_or(0, ee_sim::ids::GoalId::to_raw) as usize
                    as *const ee_sim::units::goal_obj::EeUnitsGoalBase;
                crate::gamecpp::unit_ai_host::ee_gamecpp_goal_debug_line(
                    goal,
                    core::ptr::with_exposed_provenance_mut::<c_void>(a as usize),
                );
                0
            }
            EE_UNITS_CU_COLLECT_EFFECTS => {
                #[cfg(not(test))]
                {
                    let loc = &(*(u as *const ee_sim::world::unit::Unit)).physical_model.location;
                    let (x, y) = (loc.m[0][3], loc.m[1][3]);
                    if let Some(io_f) = io_f {
                        io_f[0] = x;
                        io_f[1] = y;
                    }
                    let list = core::ptr::addr_of_mut!(rec::cx(u).mAreaEffects).cast();
                    sys::ee_screens_aem_collect(f32::from_bits(b as u32), x, y, c as u32, list, unit);
                }
                0
            }
            EE_UNITS_CU_AFFECTING_KIND => {
                let ae = rec::cx(u).mAffectingAreaEffects.items()[b as usize] as usize;
                let ae_fields =
                    (ae + core::mem::size_of::<usize>()) as *const ee_sim::tech::area_effect::EeAreaEffectFields;
                let tmpl = (*ae_fields).mTemplate as usize;
                let tmpl_fields = (tmpl + core::mem::size_of::<i32>())
                    as *const ee_sim::tech::area_effect::EeAreaEffectTemplateFields;
                (*tmpl_fields).mKind as i64
            }
            EE_UNITS_CU_SET_OUT_EFFECT => {
                let ae = rec::cx(u).mAffectingAreaEffects.items()[b as usize] as usize;
                let ae_fields =
                    (ae + core::mem::size_of::<usize>()) as *const ee_sim::tech::area_effect::EeAreaEffectFields;
                let tmpl = (*ae_fields).mTemplate as usize;
                let links_off = (core::mem::size_of::<i32>()
                    + core::mem::size_of::<ee_sim::tech::area_effect::EeAreaEffectTemplateFields>()
                    + core::mem::align_of::<usize>()
                    - 1)
                    & !(core::mem::align_of::<usize>() - 1);
                // EeAreaEffectTemplateLinks starts with mGraphicEffect: *mut c_void
                let geff = *((tmpl + links_off) as *const *mut c_void);
                *(a as usize as *mut *mut c_void) = geff;
                0
            }
            EE_UNITS_CU_SCRATCH_ORBITAL_NEW => {
                let begin = (*gobj_of(a)).mOrbitals.first.cast::<*const EeSubPart>();
                let src = *(*begin.add(b as usize));
                ee_sim::units::set_scratch_orbital(
                    b as usize,
                    ee_sim::world::unit_fields::EeUnitsOrbital {
                        model: src.model as usize,
                        speed: src.a,
                        angle: src.b,
                    },
                );
                0
            }
            EE_UNITS_CU_SCRATCH_WHEEL_NEW => {
                let begin = (*gobj_of(a)).mWheels.first.cast::<*const EeSubPart>();
                let src = *(*begin.add(b as usize));
                ee_sim::units::set_scratch_wheel(
                    b as usize,
                    ee_sim::world::unit_fields::EeUnitsWheel { model: src.model as usize, radius: src.a, angle: src.b },
                );
                0
            }
            EE_UNITS_CU_SCRATCH_TILES_SHUFFLE => {
                let slice = core::slice::from_raw_parts_mut(a as usize as *mut [i32; 2], b as usize);
                ee_sim::units::uu_direct::ai_random_shuffle(slice, |lo, hi| {
                    crate::gamecpp::app_direct::random_long(lo as i32, hi as i32) as i32
                });
                0
            }
            _ => 0,
        }
    }
}

/// `ee_units_eu_host` (was `EEComplexUnit.cpp`).
/// cbindgen:ignore
pub fn eu_host(op: i32, unit: u64) -> i64 {
    use ee_sim::units::eu_describe::EE_UNITS_EUM_CLASS_NAME;
    use ee_sim::units::eu_more::EE_UNITS_EUM_DELETE;
    match op {
        EE_UNITS_EUM_DELETE => {
            #[cfg(not(test))]
            super::unit_objs::unit_delete(core::ptr::with_exposed_provenance_mut(unit as usize));
            0
        }
        EE_UNITS_EUM_CLASS_NAME => class_name_ptr(rec::unit_class(unit as usize)) as usize as i64,
        _ => 0,
    }
}

/// Rust-owned `EEComplexDoppelganger` (was `EEDoppelganger` + `EeUnitsComplexDopFields`).
#[repr(C)]
struct ComplexDoppelgangerObj {
    base: ee_sim::units::obj_fields::EeUnitsDopFields,
    complex: ee_sim::units::obj_fields::EeUnitsComplexDopFields,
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
            let dops = crate::gamecpp::map::tile_doppelgangers(a as usize);
            dops[b as usize] as i64
        }
        EE_UNITS_DM_NEW => {
            #[cfg(not(test))]
            {
                let null = core::ptr::null_mut();
                if b != 0 {
                    // SAFETY: the record is plain data, valid all-zero (no Vec, Box or reference)
                    let mut obj: Box<ComplexDoppelgangerObj> = Box::new(unsafe { super::mem_zeroed() });
                    let ptr = (&mut *obj as *mut ComplexDoppelgangerObj).cast::<c_void>();
                    sys::ee_units_dm_dop(EE_UNITS_DM_DG_DO_RESET, ptr, null, null, null);
                    obj.base.mIsComplex = true;
                    sys::ee_units_dop_more(EE_UNITS_DOPX_DO_RESET, ptr, 0, 0);
                    Box::into_raw(obj) as usize as i64
                } else {
                    // SAFETY: the record is plain data, valid all-zero (no Vec, Box or reference)
                    let mut obj: Box<ee_sim::units::obj_fields::EeUnitsDopFields> =
                        Box::new(unsafe { super::mem_zeroed() });
                    obj.mIsComplex = false;
                    let ptr = (&mut *obj as *mut ee_sim::units::obj_fields::EeUnitsDopFields).cast::<c_void>();
                    sys::ee_units_dm_dop(EE_UNITS_DM_DG_DO_RESET, ptr, null, null, null);
                    Box::into_raw(obj) as usize as i64
                }
            }
            #[cfg(test)]
            0
        }
        EE_UNITS_DM_COMPLEX_POOL_DELETE => {
            #[cfg(not(test))]
            if a != 0 {
                let mut obj = super::take_boxed::<ComplexDoppelgangerObj>(a as usize);
                // SAFETY: the statement on the objects its body handed in (host contract, unverified: census-laundering.md)
                unsafe {
                    ee_sim::units::dop_calls::ee_units_dop_call(
                        EE_UNITS_DC_CLEAR,
                        core::ptr::from_mut(&mut *obj).cast(),
                        core::ptr::null_mut(),
                        0,
                        0,
                    )
                };
                obj.base.mIsComplex = false;
            }
            0
        }
        EE_UNITS_DM_POOL_DELETE => {
            #[cfg(not(test))]
            if a != 0 {
                let mut obj = super::take_boxed::<ee_sim::units::obj_fields::EeUnitsDopFields>(a as usize);
                // SAFETY: the statement on the objects its body handed in (host contract, unverified: census-laundering.md)
                unsafe {
                    ee_sim::units::dop_calls::ee_units_dop_call(
                        EE_UNITS_DC_CLEAR,
                        core::ptr::from_mut(&mut *obj).cast(),
                        core::ptr::null_mut(),
                        0,
                        0,
                    )
                };
            }
            0
        }
        _ => 0,
    }
}
