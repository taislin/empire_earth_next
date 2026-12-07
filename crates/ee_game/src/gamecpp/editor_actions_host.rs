//! `EESEARust.cpp` host (`ee_screenscpp_seax`) answered directly in Rust (sim round 4).
#![allow(clippy::unnecessary_cast, clippy::not_unsafe_ptr_arg_deref, clippy::missing_safety_doc)]
#![cfg_attr(test, allow(unused_imports, dead_code, unused_variables))]

use core::cell::RefCell;
use core::ffi::c_void;
use core::ptr::{addr_of, null_mut};

use ee_base::fs::spec::EeFsSpec;
use ee_base::fs::CppFile;
use ee_base::math::types::{Ge3DPoint, GeRectangle, GeTransformation};

use crate::gamecpp::global_objects as gobj;
use crate::gamecpp::globals as g;
use crate::gamecpp::records::{self as rec};
use crate::gamecpp::P;
use crate::rts::mouse::EeRtsMouseFields;

/// cbindgen:ignore
#[cfg(not(test))]
mod sys {

    pub(crate) use ee_sim::units::cu_body::game::ee_units_cu_body;
    pub(crate) use ee_sim::units::eu_body::game::ee_units_eu_body;
    pub(crate) use ee_sim::units::ffi::ee_units_store_set_location;
    pub(crate) use ee_sim::units::ghost_make::game::ee_units_ghost_create;
}

#[repr(C)]
struct EeGameOptionsPlayerObj {
    fields: ee_sim::app::options_fields::EeAppOptionsPlayerFields,
    name: ee_base::ustring::EeUWideStringObj,
}

#[repr(C)]
struct EeGameOptionsObj {
    fields: ee_sim::app::options_fields::EeAppOptionsFields,
    players: [EeGameOptionsPlayerObj; 16],
    campaign_name: ee_base::ustring::EeUWideStringObj,
    scenario_name: ee_base::ustring::EeUWideStringObj,
    map_type: ee_base::ustring::EeUWideStringObj,
    map_name: ee_base::ustring::EeUWideStringObj,
    lock: *mut ee_base::ts::EeTsLock,
}

#[derive(Default)]
struct SeaxScratch {
    longs: [i32; 4],
    walls: Vec<u64>,
    read_count: u32,
    sel: u32,
    t: GeTransformation,
    rect: GeRectangle,
}

unsafe fn parse_c_atoi(ptr: *const core::ffi::c_char) -> i32 {
    if ptr.is_null() {
        return 0;
    }
    let bytes = core::ffi::CStr::from_ptr(ptr).to_bytes();
    let mut idx = 0;
    while idx < bytes.len() && bytes[idx].is_ascii_whitespace() {
        idx += 1;
    }
    let mut neg = false;
    if idx < bytes.len() {
        if bytes[idx] == b'-' {
            neg = true;
            idx += 1;
        } else if bytes[idx] == b'+' {
            idx += 1;
        }
    }
    let mut val: i64 = 0;
    while idx < bytes.len() && bytes[idx].is_ascii_digit() {
        val = val.wrapping_mul(10).wrapping_add((bytes[idx] - b'0') as i64);
        idx += 1;
    }
    if neg {
        -val as i32
    } else {
        val as i32
    }
}

thread_local! {
    static SEAX: RefCell<SeaxScratch> = RefCell::new(SeaxScratch::default());
}

unsafe fn sep_unit(id: i32) -> usize {
    crate::rts::units::ee_rts_unit_resolve(id as u32) as usize
}

/// Wraps an optional [`SeeEventRef`] in a Rust-allocated `UIEvent`.
pub fn see_wrap(event: Option<crate::screens::editor_events::SeeEventRef>) -> *mut c_void {
    let payload = event.map(|e| e as std::sync::Arc<dyn core::any::Any + Send + Sync>);
    ee_ui::eventobj::event_new_payload(ee_ui::eventobj::EeUiEventKind::ScenarioEditor, 0, 0, 0, payload)
}

/// `ee_screenscpp_sea_new`: allocates an `EESEARust` (`EE_SCREENS_GA_EDITOR_WHOLE`) and begins its `SewAction`.
/// cbindgen:ignore
#[allow(unused_variables)]
pub unsafe fn sea_new(kind: u32, obj: *mut c_void, args: *const i32) -> *mut c_void {
    #[cfg(not(test))]
    {
        let act =
            crate::gamecpp::game_actions_cpp_host::ga_new(crate::screens::game_actions::EE_SCREENS_GA_EDITOR_WHOLE)
                as *mut crate::gamecpp::game_actions_cpp_host::EeARustObj;
        let sew = crate::screens::editor_whole_ffi::ee_screens_sew_new(
            act.cast(),
            kind,
            obj,
            *args,
            *args.add(1),
            *args.add(2),
            *args.add(3),
        );
        (*act).fields.mAction = sew.clone();
        if let Some(ref s) = sew {
            crate::screens::editor_whole_ffi::ee_screens_sew_begin(s);
        }
        act.cast()
    }
    #[cfg(test)]
    null_mut()
}

/// `ee_screenscpp_seax` (was `EESEARust.cpp`).
/// cbindgen:ignore
#[allow(unused_variables)]
pub unsafe fn seax(op: u32, p: *mut c_void, q: *mut c_void, t: *mut f32, i: *mut i32, f: *mut f32) -> isize {
    use crate::screens::editor_actions::*;
    use crate::screens::editor_place::*;
    use crate::screens::editor_seax::*;
    use crate::screens::editor_whole::*;
    let iv = |idx: usize| *i.add(idx);
    let fv = |idx: usize| *f.add(idx);
    match op {
        x if x == EE_SCREENS_SEAX_SEW + EE_SCREENS_SEW_OP_CONTINENTS_CLEAR => {
            ee_sim::astar::cm_inline::clear_world(rec::g_rts().mMap as usize as u64);
            0
        }
        x if x == EE_SCREENS_SEAX_SEW + EE_SCREENS_SEW_OP_CONTINENTS_BUILD => {
            ee_sim::astar::cm_inline::build_regions_world(rec::g_rts().mMap as usize as u64);
            0
        }
        x if x == EE_SCREENS_SEAX_SEW + EE_SCREENS_SEW_OP_INFLUENCE => {
            crate::gamecpp::h(
                crate::gamecpp::O::WCreateInfluenceTable,
                rec::g_world(),
                &[rec::g_rts().mMap as usize as i64],
            );
            0
        }
        x if x == EE_SCREENS_SEAX_SEW + EE_SCREENS_SEW_OP_LOAD_MEDIA => {
            #[cfg(not(test))]
            {
                let pl = rec::g_player(iv(0) as usize);
                let node = crate::tech_tree::objects::ee_gamecpp_tech_obj_get(
                    addr_of!(gobj::gTechTree) as *mut c_void,
                    iv(1) as i32,
                ) as *const ee_sim::tech::nodes::EeTechNodeFields;
                ee_sim::units::host_fwd::player_class_media(
                    pl as u64,
                    (*(*node).mData).mUnitClass,
                    ee_sim::units::upgrade_media::EE_UNITS_UPGRADE_MEDIA_LOAD,
                );
            }
            0
        }
        x if x == EE_SCREENS_SEAX_SEW + EE_SCREENS_SEW_OP_UNLOAD_MEDIA => {
            #[cfg(not(test))]
            {
                let pl = rec::g_player(iv(0) as usize);
                let node = crate::tech_tree::objects::ee_gamecpp_tech_obj_get(
                    addr_of!(gobj::gTechTree) as *mut c_void,
                    iv(1) as i32,
                ) as *const ee_sim::tech::nodes::EeTechNodeFields;
                ee_sim::units::host_fwd::player_class_media(
                    pl as u64,
                    (*(*node).mData).mUnitClass,
                    ee_sim::units::upgrade_media::EE_UNITS_UPGRADE_MEDIA_UNLOAD,
                );
            }
            0
        }
        x if x == EE_SCREENS_SEAX_SEP + EE_SCREENS_SEP_LOAD_MEDIA => {
            #[cfg(not(test))]
            {
                let pl = rec::g_player(iv(0) as usize);
                ee_sim::units::host_fwd::player_class_media(
                    pl as u64,
                    iv(1) as i32,
                    ee_sim::units::upgrade_media::EE_UNITS_UPGRADE_MEDIA_LOAD,
                );
            }
            0
        }
        x if x == EE_SCREENS_SEAX_SEP + EE_SCREENS_SEP_LIFT => {
            #[cfg(not(test))]
            {
                let u = sep_unit(iv(0));
                sys::ee_units_eu_body(
                    ee_sim::units::eu_body::EE_UNITS_EU_DO_MOVE_TO,
                    u as *mut c_void,
                    -10000,
                    -10000,
                    1,
                );
            }
            0
        }
        x if x == EE_SCREENS_SEAX_SEP + EE_SCREENS_SEP_GHOST_FOR => {
            #[cfg(not(test))]
            {
                let u = sep_unit(iv(0));
                let (cls, pl) = (rec::unit_class(u), rec::unit_player(u));
                let ut = (*rec::uc_fields(cls)).mUnitType;
                sys::ee_units_ghost_create(ut as i64, std::ptr::with_exposed_provenance_mut(pl), fv(0), 1);
            }
            0
        }
        x if x == EE_SCREENS_SEAX_SEP + EE_SCREENS_SEP_SET_LOCATION => {
            let u = sep_unit(iv(0));
            let val = *(t as *const GeTransformation);
            let cx = rec::complex_of(u);
            let (in_store, unit_id) = rec::with_unit_mut(cx, |unit| {
                unit.physical_model.location = val;
                (unit.rts.mInUnitStore, unit.rts.mUnitID as u32)
            });
            #[cfg(not(test))]
            if in_store {
                sys::ee_units_store_set_location(
                    unit_id,
                    cx as u64,
                    val.m[0][3].to_bits(),
                    val.m[1][3].to_bits(),
                    val.m[2][3].to_bits(),
                );
            }
            0
        }
        x if x == EE_SCREENS_SEAX_SEP + EE_SCREENS_SEP_DELETE => {
            #[cfg(not(test))]
            {
                let args = [iv(0), 0, 0, 0];
                sea_new(EE_SCREENS_SEW_DELETE_UNIT, null_mut(), args.as_ptr());
            }
            0
        }
        x if x == EE_SCREENS_SEAX_SEU + EE_SCREENS_SEU_SET_MESSAGE => {
            let a = p as *mut crate::gamecpp::game_actions_cpp_host::EeARustObj;
            (*a).fields.mMessage = q;
            0
        }
        EE_SCREENS_SEAX_NEW_SCENARIO_MANAGER => {
            let wf = rec::g_fields();
            let old = wf.mScenarioManager as P;
            wf.mScenarioManager =
                (crate::gamecpp::h(crate::gamecpp::O::StNewScenarioManager, 0, &[]) as usize as *mut c_void).cast();
            if old != 0 {
                crate::gamecpp::h(crate::gamecpp::O::StDeleteScenario, old, &[]);
            }
            0
        }
        EE_SCREENS_SEAX_NEW_ENVIRONMENT_MANAGER => {
            let wf = rec::g_fields();
            let old = wf.mEnvironmentManager as P;
            wf.mEnvironmentManager =
                (crate::gamecpp::h(crate::gamecpp::O::StNewEnvironmentManager, 0, &[]) as usize as *mut c_void).cast();
            if old != 0 {
                crate::gamecpp::h(crate::gamecpp::O::StDeleteEnvironment, old, &[]);
            }
            0
        }
        EE_SCREENS_SEAX_MAP_SET => {
            crate::gamecpp::h(crate::gamecpp::O::WSetMap, rec::g_world(), &[p as usize as i64]);
            0
        }
        x if x == EE_SCREENS_SEAX_SEU + EE_SCREENS_SEU_MESSAGE_TYPE => crate::lle::nemsg::message_type(p as P) as isize,
        x if x == EE_SCREENS_SEAX_SEU + EE_SCREENS_SEU_MESSAGE_UNIT => {
            let at = crate::gamecpp::mrecord::ee_gamecpp_mrecord_field(p, 1, 4) as *const u32;
            at.read_unaligned() as usize as isize
        }
        x if x == EE_SCREENS_SEAX_SEU + EE_SCREENS_SEU_MESSAGE_RELEASE => {
            crate::lle::nemsg::release(p as P);
            0
        }
        x if x == EE_SCREENS_SEAX_SEU + EE_SCREENS_SEU_MESSAGE_UNIT_TYPE => {
            let at = crate::gamecpp::mrecord::ee_gamecpp_mrecord_field(p, 4, 4) as *const i32;
            at.read_unaligned() as isize
        }
        x if x == EE_SCREENS_SEAX_SEU + EE_SCREENS_SEU_PICK_AT_MOUSE => {
            #[cfg(not(test))]
            {
                let mouse = g::get!(gMouse) as *const EeRtsMouseFields;
                let pt = [(*mouse).mPosition.x, (*mouse).mPosition.y];
                crate::gamecpp::picker::ee_gamecpp_picker_pick(
                    crate::gamecpp::picker::unit_picker() as *mut c_void,
                    pt.as_ptr(),
                    0,
                    false,
                ) as usize as isize
            }
            #[cfg(test)]
            0
        }
        x if x == EE_SCREENS_SEAX_SEU + EE_SCREENS_SEU_UNIT_RELEASE => {
            crate::gamecpp::unit_dereference(p as usize);
            0
        }
        x if x == EE_SCREENS_SEAX_SEU + EE_SCREENS_SEU_NEW_TOGGLE => {
            let uid = rec::with_unit(p as usize, |unit| unit.rts.mUnitID);
            crate::gamecpp::mrecord::new_record(
                ee_sim::message_ids::EEMessageID::kMessageAddUnitToSelectedGroup as u8,
                &[crate::gamecpp::mrecord::EeGamecppMrValue {
                    integer: uid as i64,
                    floats: [0.0; 3],
                    is_float: false,
                    string: core::ptr::null(),
                    list: core::ptr::null(),
                    list_count: 0,
                    list_element: 0,
                }],
            ) as isize
        }
        x if x == EE_SCREENS_SEAX_SEU + EE_SCREENS_SEU_NEW_UNSELECT_ALL => {
            crate::gamecpp::mrecord::new_record(ee_sim::message_ids::EEMessageID::kMessageUnselectAllUnits as u8, &[])
                as isize
        }
        x if x == EE_SCREENS_SEAX_SEU + EE_SCREENS_SEU_MESSAGE_RECTANGLE => {
            let at = crate::gamecpp::mrecord::ee_gamecpp_mrecord_field(p, 3, core::mem::size_of::<GeRectangle>())
                as *const GeRectangle;
            let r = at.read_unaligned();
            SEAX.with(|s| {
                let mut b = s.borrow_mut();
                b.rect = r;
                (&b.rect as *const GeRectangle) as usize as isize
            })
        }
        EE_SCREENS_SEAX_LONG_SET => {
            SEAX.with(|s| s.borrow_mut().longs[iv(0) as usize] = iv(1) as i32);
            0
        }
        EE_SCREENS_SEAX_LONG_GET => SEAX.with(|s| s.borrow().longs[iv(0) as usize] as i32 as isize),
        EE_SCREENS_SEAX_RAISE => {
            let mut l = SEAX.with(|s| s.borrow().longs);
            crate::gamecpp::map_more::ee_gamecpp_map_raise(
                rec::g_rts().mMap.cast(),
                &mut l[0],
                &mut l[1],
                &mut l[2],
                &mut l[3],
                fv(0),
                fv(1),
                fv(2),
                fv(3),
                iv(0) != 0,
            );
            SEAX.with(|s| s.borrow_mut().longs = l);
            0
        }
        EE_SCREENS_SEAX_UNIT_REFERENCE | EE_SCREENS_SEAX_COMPLEX_REFERENCE => {
            crate::gamecpp::unit_reference(p as usize);
            0
        }
        EE_SCREENS_SEAX_UNIT_DEREFERENCE | EE_SCREENS_SEAX_COMPLEX_DEREFERENCE => {
            crate::gamecpp::unit_dereference(p as usize);
            0
        }
        EE_SCREENS_SEAX_OPTIONS_DIMENSIONS => {
            let (mut w, mut h) = (0 as i32, 0 as i32);
            crate::gamecpp::options::ee_gamecpp_options_map_dimensions(p, &mut w, &mut h);
            SEAX.with(|s| {
                let mut b = s.borrow_mut();
                b.longs[0] = w;
                b.longs[1] = h;
            });
            0
        }
        EE_SCREENS_SEAX_PLAYER_LOAD_BUTTONS => {
            #[cfg(not(test))]
            {
                let cls = rec::unit_class(q as usize);
                let ut = (*rec::uc_fields(cls)).mUnitType;
                ee_sim::units::host_fwd::player_class_media(
                    p as usize as u64,
                    ut as i32,
                    ee_sim::units::upgrade_media::EE_UNITS_UPGRADE_MEDIA_LOAD_BUTTONS,
                );
            }
            0
        }
        EE_SCREENS_SEAX_WALLS_CLEAR => {
            SEAX.with(|s| s.borrow_mut().walls.clear());
            0
        }
        EE_SCREENS_SEAX_PLAN_WALL => {
            #[cfg(not(test))]
            {
                let pl = rec::g_player(iv(0) as usize);
                let tech = (*ee_sim::units::player_objects::objects_of(pl as u64)).mTechnologies;
                let node = crate::tech_tree::objects::ee_gamecpp_tech_obj_get(tech.cast(), iv(1) as i32)
                    as *const ee_sim::tech::nodes::EeTechNodeFields;
                let cls = rec::uc_at((*(*node).mData).mUnitClass as usize);
                let mut walls = SEAX.with(|s| core::mem::take(&mut s.borrow_mut().walls));
                ee_sim::units::uu_ffi::plan_wall(
                    fv(0),
                    fv(1),
                    fv(2),
                    fv(3),
                    cls as u64,
                    pl as u64,
                    false,
                    true,
                    &mut walls,
                );
                SEAX.with(|s| s.borrow_mut().walls = walls);
            }
            0
        }
        EE_SCREENS_SEAX_SPEC_READ => {
            let len = iv(0) as u32 as usize;
            let buf = if len == 0 { &mut [] } else { core::slice::from_raw_parts_mut(q.cast::<u8>(), len) };
            let (_, got) = CppFile(p).as_file_mut().read_bytes(buf);
            SEAX.with(|s| s.borrow_mut().read_count = got.unwrap_or(0));
            0
        }
        EE_SCREENS_SEAX_READ_COUNT => SEAX.with(|s| s.borrow().read_count as isize),
        EE_SCREENS_SEAX_GHOST_TRANSFORMATION => {
            let src = (p as usize + core::mem::size_of::<ee_sim::units::obj_fields::EeUnitsGhostFields>())
                as *const GeTransformation;
            *(t as *mut GeTransformation) = *src;
            0
        }
        EE_SCREENS_SEAX_CLOSEST_TILE => {
            let tr = *(t as *const GeTransformation);
            let pt = Ge3DPoint { x: tr.m[0][3], y: tr.m[1][3], z: tr.m[2][3] };
            let (mut x, mut y) = (0 as i32, 0 as i32);
            let mesh = crate::gamecpp::rast::mesh_of(rec::g_rts().mMap as P);
            ee_render::ge::tmobj::ee_ge_tm_closest_tile_point(mesh, &pt, &mut x, &mut y);
            SEAX.with(|s| {
                let mut b = s.borrow_mut();
                b.longs[0] = x;
                b.longs[1] = y;
            });
            0
        }
        EE_SCREENS_SEAX_PLAYER_UNLOAD_MEDIA => {
            #[cfg(not(test))]
            ee_sim::units::host_fwd::player_class_media(
                p as usize as u64,
                iv(0) as i32,
                ee_sim::units::upgrade_media::EE_UNITS_UPGRADE_MEDIA_UNLOAD,
            );
            0
        }
        EE_SCREENS_SEAX_UNIT_SET_POWER => {
            let (cx_id, stats) = rec::with_unit(p as usize, |unit| {
                (unit.unit.mComplexUnit, ee_sim::ids::StatsHandle::opt_raw(unit.unit.mStats))
            });
            let stats_pow = rec::stats(stats).mPower;
            if let Some(cid) = cx_id {
                rec::with_units_mut(|units| {
                    if let Some(unit) = units.get_mut(cid) {
                        unit.complex.mPower = stats_pow;
                    }
                });
            }
            0
        }
        EE_SCREENS_SEAX_PLAYER_ADD_PENDING => {
            crate::gamecpp::h(crate::gamecpp::O::PlAddPendingUnits, p as usize, &[0, 1]);
            0
        }
        EE_SCREENS_SEAX_COMPLEX_LOCATION => {
            *(t as *mut GeTransformation) = rec::with_unit(p as usize, |unit| unit.physical_model.location);
            0
        }
        EE_SCREENS_SEAX_COMPLEX_MOVE_TO | EE_SCREENS_SEAX_UNIT_MOVE_TO => {
            #[cfg(not(test))]
            sys::ee_units_eu_body(ee_sim::units::eu_body::EE_UNITS_EU_DO_MOVE_TO, p, iv(0) as i64, iv(1) as i64, 1);
            0
        }
        EE_SCREENS_SEAX_T_FROM_LOCATION => {
            let loc = rec::with_units(|units| {
                let cid = units.get_by_handle(p as u64).and_then(|u| u.unit.mComplexUnit).expect("live complex unit");
                units.get(cid).expect("live complex unit").physical_model.location
            });
            SEAX.with(|s| s.borrow_mut().t = loc);
            0
        }
        EE_SCREENS_SEAX_T_YPR => {
            SEAX.with(|s| {
                let mut b = s.borrow_mut();
                ee_base::math::ffi::ee_ge_t_set_orientation(&mut b.t, 4, fv(0), 0.0, 0.0);
            });
            0
        }
        EE_SCREENS_SEAX_T_APPLY => {
            #[cfg(not(test))]
            {
                let cx = rec::complex_ptr(p as usize);
                let tr = SEAX.with(|s| s.borrow().t);
                ee_sim::units::u12a_small::game::ee_units_cu_set_transformation(cx as usize as u64, &tr.m, true);
            }
            0
        }
        EE_SCREENS_SEAX_COMPLEX_UNLOAD => {
            #[cfg(not(test))]
            {
                let loc = (*(p as *const ee_sim::world::unit::Unit)).physical_model.location;
                sys::ee_units_cu_body(
                    ee_sim::units::cu_cargo::EE_UNITS_CU_DO_UNLOAD_CARGO_AT,
                    p,
                    q as usize as u32 as i64,
                    (&loc as *const GeTransformation) as usize as i64,
                    0,
                );
            }
            0
        }
        EE_SCREENS_SEAX_RADIO_CHECKED => {
            let form = rec::ui_manager().mScenarioEditorForm;
            let ctl =
                ee_ui::direct::form_call(form, ee_ui::formobj::EeUiFormCall::ControlById, iv(0) as u32 as isize, 0)
                    as ee_ui::direct::Cpp;
            isize::from(
                ee_ui::direct::button_call(ctl, ee_ui::buttonobj::EeUiButtonCall::RadioIsChecked, 0, 0).unwrap_or(0)
                    != 0,
            )
        }
        EE_SCREENS_SEAX_MINIMAP_UPDATE => {
            #[cfg(not(test))]
            crate::screens::mini_map_calls::ffi::ee_screens_mm_update(g::get!(gMiniMap) as usize);
            0
        }
        EE_SCREENS_SEAX_OPTIONS_NEW => {
            let mut opts = Box::new(core::mem::zeroed::<EeGameOptionsObj>());
            for pl in &mut opts.players {
                pl.name = ee_base::ustring::EeUWideStringObj::new();
                pl.fields = crate::app::game_options::player_default();
            }
            opts.campaign_name = ee_base::ustring::EeUWideStringObj::new();
            opts.scenario_name = ee_base::ustring::EeUWideStringObj::new();
            opts.map_type = ee_base::ustring::EeUWideStringObj::new();
            opts.map_name = ee_base::ustring::EeUWideStringObj::new();
            let ptr = Box::into_raw(opts);
            crate::gamecpp::options::ee_gamecpp_options_init(ptr.cast());
            ptr as usize as isize
        }
        EE_SCREENS_SEAX_OPTIONS_DELETE => {
            if !p.is_null() {
                let mut opts = Box::from_raw(p as *mut EeGameOptionsObj);
                ee_base::ts::ee_ts_lock_free(opts.lock);
                for pl in &mut opts.players {
                    pl.name.free();
                }
                opts.campaign_name.free();
                opts.scenario_name.free();
                opts.map_type.free();
                opts.map_name.free();
                drop(opts);
            }
            0
        }
        EE_SCREENS_SEAX_ELEVATION_SELECTION => {
            let form = rec::ui_manager().mScenarioEditorForm;
            let ctl = ee_ui::direct::form_call(
                form,
                ee_ui::formobj::EeUiFormCall::ControlById,
                crate::screens::editor_ids::EE_SCREENS_SE_MAP_ELEVATION_FILE as u32 as isize,
                0,
            ) as ee_ui::direct::Cpp;
            let mut sel: u32 = 0;
            if ee_ui::direct::is(ee_ui::direct::Kind::Combo, ctl) {
                ee_ui::direct::combo_current_selection(ctl, &mut sel);
            }
            SEAX.with(|s| s.borrow_mut().sel = sel);
            0
        }
        EE_SCREENS_SEAX_SELECTION_GET => SEAX.with(|s| s.borrow().sel as isize),
        EE_SCREENS_SEAX_SPEC_FILE => {
            let form = rec::ui_manager().mScenarioEditorForm;
            let ctl = ee_ui::direct::form_call(
                form,
                ee_ui::formobj::EeUiFormCall::ControlById,
                crate::screens::editor_ids::EE_SCREENS_SE_MAP_ELEVATION_FILE as u32 as isize,
                0,
            ) as ee_ui::direct::Cpp;
            let sel = SEAX.with(|s| s.borrow().sel);
            let list = ee_ui::direct::combo_list(ctl);
            let mut bytes = ee_ui::direct::list_line(list, sel as isize).unwrap_or_default();
            bytes.extend_from_slice(if iv(0) != 0 { b".txt" } else { b".dat" });
            (*(p as *mut EeFsSpec)).file.assign_bytes(&bytes);
            0
        }
        EE_SCREENS_SEAX_EDIT_INT => {
            let form = rec::ui_manager().mScenarioEditorForm;
            let ctl =
                ee_ui::direct::form_call(form, ee_ui::formobj::EeUiFormCall::ControlById, iv(0) as u32 as isize, 0)
                    as ee_ui::direct::Cpp;
            let line = ee_ui::direct::edit_call(ctl, ee_ui::editobj::EeUiEditCall::Line, 0, 0).unwrap_or(0)
                as *const core::ffi::c_char;
            parse_c_atoi(line) as isize
        }
        EE_SCREENS_SEAX_SCREEN_EVENT_NEW => {
            let ev = iv(0) as u32 as usize;
            if ev == 0 {
                0
            } else {
                ee_ui::eventobj::event_new(ee_ui::eventobj::EeUiEventKind::Screen, ev, 0, 0) as isize
            }
        }
        EE_SCREENS_SEAX_MAP_NEW => {
            crate::gamecpp::map_more::map_new(iv(0) as i32, iv(1) as i32, iv(2) as u32, iv(3) as i32) as isize
        }
        EE_SCREENS_SEAX_PAINT_NEW => {
            #[cfg(not(test))]
            {
                let act = crate::gamecpp::game_actions_cpp_host::ga_new(
                    crate::screens::game_actions::EE_SCREENS_GA_EDITOR_PAINT,
                ) as *mut crate::gamecpp::game_actions_cpp_host::EeARustObj;
                let terrain =
                    ee_data::db_tables::terrains().at(iv(0) as usize) as *const ee_data::tables::EeDataTerrainFields;
                let color_type = if terrain.is_null() { 0 } else { (*terrain).mColorType as i32 };
                (*act).fields.mPaint = Some(crate::screens::editor_actions_ffi::ee_screens_sea_paint_new(
                    EE_SCREENS_SEA_PAINT_TERRAIN,
                    iv(0),
                    color_type,
                ));
                act as isize
            }
            #[cfg(test)]
            0
        }
        _ => 0,
    }
}
