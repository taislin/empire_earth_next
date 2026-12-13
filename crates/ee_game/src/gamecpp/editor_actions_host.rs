//! `EESEARust.cpp` host (`ee_screenscpp_seax`) answered directly in Rust (sim round 4).
#![allow(clippy::unnecessary_cast)]
#![cfg_attr(test, allow(unused_imports, dead_code, unused_variables))]

use core::cell::RefCell;
use core::ffi::c_void;

use ee_base::math::types::{Ge3DPoint, GeTransformation};

use crate::gamecpp::records::{self as rec};
use crate::gamecpp::P;

/// cbindgen:ignore
#[cfg(not(test))]
mod sys {

    pub(crate) use ee_sim::units::eu_body::game::ee_units_eu_body;
    pub(crate) use ee_sim::units::ghost_make::game::ee_units_ghost_create;
}

#[derive(Default)]
struct SeaxScratch {
    longs: [i32; 4],
    walls: Vec<u64>,
    t: GeTransformation,
}

thread_local! {
    static SEAX: RefCell<SeaxScratch> = RefCell::new(SeaxScratch::default());
}

pub(crate) fn kept_long(index: usize) -> i32 {
    SEAX.with(|s| s.borrow().longs[index])
}

fn sep_unit(id: i32) -> usize {
    crate::rts::units::ee_rts_unit_resolve(id as u32) as usize
}

/// Wraps an optional [`SeeEventRef`] in a Rust-allocated `UIEvent`.
pub fn see_wrap(event: Option<crate::screens::editor_events::SeeEventRef>) -> usize {
    crate::screens::game_event::event_new(4, 0, crate::screens::cpp_events::ScenarioEvent(event))
}

/// `ee_screenscpp_sea_new`: allocates an `EESEARust` (`EE_SCREENS_GA_EDITOR_WHOLE`) and begins its `SewAction`.
/// cbindgen:ignore
#[allow(unused_variables)]
pub(crate) fn sea_new(kind: u32, obj: usize, args: [i32; 4]) -> usize {
    #[cfg(not(test))]
    {
        sea_new_with_payload(kind, obj, args).0.into_handle()
    }
    #[cfg(test)]
    0
}

/// The Units page also retains the typed payload while dispatching a gesture.
#[cfg(not(test))]
pub(crate) fn sea_new_with_payload(
    kind: u32,
    obj: usize,
    args: [i32; 4],
) -> (crate::gamecpp::game_actions_cpp_host::GameAction, Option<crate::screens::editor_whole::SewActionRef>) {
    let mut sew = None;
    let action = crate::gamecpp::game_actions_cpp_host::GameAction::new_with(
        crate::screens::game_actions::EE_SCREENS_GA_EDITOR_WHOLE,
        |owner| {
            let [a, b, c, d] = args;
            sew = crate::screens::editor_whole_ffi::ee_screens_sew_new(owner.data.owner, kind, obj, a, b, c, d);
            owner.mAction = sew.clone();
        },
    );
    if let Some(s) = &sew {
        crate::screens::editor_whole_ffi::ee_screens_sew_begin(s);
    }
    (action, sew)
}

/// `ee_screenscpp_seax` (was `EESEARust.cpp`).
/// cbindgen:ignore
#[allow(unused_variables)]
pub(crate) fn seax(
    op: u32,
    p: *mut c_void,
    q: *mut c_void,
    t: Option<&mut GeTransformation>,
    i: &[i32],
    f: &[f32],
) -> isize {
    use crate::screens::editor_actions::*;
    use crate::screens::editor_place::*;
    use crate::screens::editor_seax::*;
    use crate::screens::editor_whole::*;
    let iv = |idx: usize| i[idx];
    let fv = |idx: usize| f[idx];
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
            crate::gamecpp::app_direct_ops::w_create_influence_table(rec::g_world(), rec::g_rts().mMap as usize);
            0
        }
        x if x == EE_SCREENS_SEAX_SEW + EE_SCREENS_SEW_OP_LOAD_MEDIA => {
            #[cfg(not(test))]
            {
                let pl = rec::g_player(iv(0) as usize);
                let node = crate::tech_tree::objects::get(crate::tech_tree::objects::global_tree(), iv(1) as i32)
                    .expect("the database tree's node");
                ee_sim::units::host_fwd::player_class_media(
                    pl as u64,
                    crate::tech_tree::objects::nd(node).mUnitClass,
                    ee_sim::units::upgrade_media::EE_UNITS_UPGRADE_MEDIA_LOAD,
                );
            }
            0
        }
        x if x == EE_SCREENS_SEAX_SEW + EE_SCREENS_SEW_OP_UNLOAD_MEDIA => {
            #[cfg(not(test))]
            {
                let pl = rec::g_player(iv(0) as usize);
                let node = crate::tech_tree::objects::get(crate::tech_tree::objects::global_tree(), iv(1) as i32)
                    .expect("the database tree's node");
                ee_sim::units::host_fwd::player_class_media(
                    pl as u64,
                    crate::tech_tree::objects::nd(node).mUnitClass,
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
                let Some((pl, ut)) = rec::owner_and_type(u) else { return 0 };
                sys::ee_units_ghost_create(ut as i64, std::ptr::with_exposed_provenance_mut(pl), fv(0), 1);
            }
            0
        }
        x if x == EE_SCREENS_SEAX_SEP + EE_SCREENS_SEP_SET_LOCATION => {
            let u = sep_unit(iv(0));
            let val = *t.expect("placement transformation");
            ee_sim::units::ffi::place_complex_unit(u as u64, val.m).expect("live editor unit");
            0
        }
        x if x == EE_SCREENS_SEAX_SEP + EE_SCREENS_SEP_DELETE => {
            #[cfg(not(test))]
            {
                let args = [iv(0), 0, 0, 0];
                // Begin either posted its own reference or declined a stale unit.
                let action = sea_new(EE_SCREENS_SEW_DELETE_UNIT, 0, args);
                super::game_actions_cpp_host::release(action);
            }
            0
        }
        EE_SCREENS_SEAX_NEW_SCENARIO_MANAGER => {
            let wf = rec::g_fields();
            let old = wf.mScenarioManager as P;
            wf.mScenarioManager = (crate::gamecpp::new_scenario_manager() as *mut c_void).cast();
            if old != 0 {
                crate::gamecpp::app_direct_ops::st_delete_scenario(old);
            }
            0
        }
        EE_SCREENS_SEAX_NEW_ENVIRONMENT_MANAGER => {
            let wf = rec::g_fields();
            let old = wf.mEnvironmentManager as P;
            wf.mEnvironmentManager =
                (crate::gamecpp::app_direct_ops::st_new_environment_manager() as *mut c_void).cast();
            if old != 0 {
                crate::gamecpp::delete_environment(old);
            }
            0
        }
        EE_SCREENS_SEAX_MAP_SET => {
            crate::gamecpp::world_set_map(rec::g_world(), p as usize);
            0
        }
        x if x == EE_SCREENS_SEAX_SEU + EE_SCREENS_SEU_MESSAGE_TYPE => crate::lle::nemsg::message_type(p as P) as isize,
        x if x == EE_SCREENS_SEAX_SEU + EE_SCREENS_SEU_MESSAGE_UNIT => {
            crate::gamecpp::mrecord::word(p as P, 1) as usize as isize
        }
        x if x == EE_SCREENS_SEAX_SEU + EE_SCREENS_SEU_MESSAGE_RELEASE => {
            crate::lle::nemsg::release(p as P);
            0
        }
        x if x == EE_SCREENS_SEAX_SEU + EE_SCREENS_SEU_MESSAGE_UNIT_TYPE => {
            crate::gamecpp::mrecord::word(p as P, 4) as i32 as isize
        }
        x if x == EE_SCREENS_SEAX_SEU + EE_SCREENS_SEU_PICK_AT_MOUSE => {
            #[cfg(not(test))]
            {
                let mouse = crate::gamecpp::msg_direct::mouse_position();
                let pt = [mouse.x, mouse.y];
                crate::gamecpp::picker::pick_default_at(pt, 0, false) as usize as isize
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
                &[crate::gamecpp::mrecord::EeGamecppMrValue::integer(uid as i64)],
            ) as isize
        }
        x if x == EE_SCREENS_SEAX_SEU + EE_SCREENS_SEU_NEW_UNSELECT_ALL => {
            crate::gamecpp::mrecord::new_record(ee_sim::message_ids::EEMessageID::kMessageUnselectAllUnits as u8, &[])
                as isize
        }
        EE_SCREENS_SEAX_LONG_SET => {
            SEAX.with(|s| s.borrow_mut().longs[iv(0) as usize] = iv(1) as i32);
            0
        }
        EE_SCREENS_SEAX_LONG_GET => kept_long(iv(0) as usize) as isize,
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
            let (w, h) = crate::gamecpp::options::map_dimensions(iv(0) as u32);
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
                let Some(ut) = rec::try_with_unit_class(q as usize, |class| class.fields.mUnitType) else { return 0 };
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
                let tech = crate::gamecpp::pobj(pl).mTechnologies;
                let node = crate::tech_tree::objects::get(ee_sim::tech::tree_objects::tree_raw(tech), iv(1) as i32)
                    .expect("the tree's tech node");
                let cls = rec::uc_at(crate::tech_tree::objects::nd(node).mUnitClass as usize);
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
        EE_SCREENS_SEAX_GHOST_TRANSFORMATION => {
            // `p` is the ghost's id (`EE_SCREENS_SEAX_GHOST`'s `to_raw`)
            if let Some(g) = rec::ghost(p as u64) {
                *t.expect("placement transformation") = g.transformation;
            }
            0
        }
        EE_SCREENS_SEAX_CLOSEST_TILE => {
            let tr = *t.expect("placement transformation");
            let pt = Ge3DPoint { x: tr.m[0][3], y: tr.m[1][3], z: tr.m[2][3] };
            let (x, y) = crate::gamecpp::rast::terrain_of(rec::g_rts().mMap as P).closest_tile_to_point(pt);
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
            crate::gamecpp::app_direct_ops::pl_add_pending_units(p as usize, false, true);
            0
        }
        EE_SCREENS_SEAX_COMPLEX_LOCATION => {
            *t.expect("placement transformation") = rec::with_unit(p as usize, |unit| unit.physical_model.location);
            0
        }
        EE_SCREENS_SEAX_COMPLEX_MOVE_TO | EE_SCREENS_SEAX_UNIT_MOVE_TO => {
            #[cfg(not(test))]
            sys::ee_units_eu_body(ee_sim::units::eu_body::EE_UNITS_EU_DO_MOVE_TO, p, iv(0) as i64, iv(1) as i64, 1);
            0
        }
        EE_SCREENS_SEAX_T_FROM_LOCATION => {
            let loc = rec::complex_location(p as usize);
            SEAX.with(|s| s.borrow_mut().t = loc);
            0
        }
        EE_SCREENS_SEAX_T_YPR => {
            SEAX.with(|s| {
                let mut b = s.borrow_mut();
                b.t.set_orientation(ee_base::math::transform::RotationOrder::Ypr, fv(0), 0.0, 0.0);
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
                let loc = rec::with_unit(p as usize, |u| u.physical_model.location);
                ee_sim::units::cu_body::game::unload_cargo_at_matrix(
                    p as usize as u64,
                    q as usize as u32 as i64,
                    &loc.m,
                );
            }
            0
        }
        EE_SCREENS_SEAX_MINIMAP_UPDATE => {
            #[cfg(not(test))]
            crate::screens::mini_map_calls::ffi::ee_screens_mm_update();
            0
        }
        EE_SCREENS_SEAX_SCREEN_EVENT_NEW => crate::screens::cpp_events::screen_event(iv(0) as u32, 0, 0) as isize,
        EE_SCREENS_SEAX_MAP_NEW => {
            crate::gamecpp::map_more::map_new(iv(0) as i32, iv(1) as i32, iv(2) as u32, iv(3) as i32) as isize
        }
        EE_SCREENS_SEAX_PAINT_NEW => {
            #[cfg(not(test))]
            {
                let terrain = ee_data::db_tables::terrains().at(iv(0) as usize) as usize;
                let color_type = if terrain == 0 { 0 } else { rec::terrain(terrain).mColorType };
                crate::gamecpp::game_actions_cpp_host::ga_new_with(
                    crate::screens::game_actions::EE_SCREENS_GA_EDITOR_PAINT,
                    |action| {
                        action.mPaint = Some(crate::screens::editor_actions_ffi::ee_screens_sea_paint_new(
                            EE_SCREENS_SEA_PAINT_TERRAIN,
                            iv(0),
                            color_type,
                        ));
                        crate::screens::game_actions_ffi::ee_screens_ga_paint_set_area(
                            action,
                            iv(1),
                            iv(2),
                            iv(3),
                            iv(4),
                        );
                    },
                ) as isize
            }
            #[cfg(test)]
            0
        }
        _ => 0,
    }
}
