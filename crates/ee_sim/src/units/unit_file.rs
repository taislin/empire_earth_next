//! A unit's Load or Save (units round 18, fork B; were EEComplexDoppelganger.cpp's `EEUnitFile` and
//! `EEUnitSaveOperation`): [`ee_units_unit_file`] runs unit_save.rs's or unit_load.rs's body over the records of the
//! unit's parts with [`operation`] as its host: the file's primitives, then the statements the views do not answer
//! (cu_view.rs `save_view`, dop_fwd_view.rs), each as the original made it.

#![cfg(not(test))]

use crate::units::dop_save::*;
use crate::units::unit_load::*;
use crate::units::unit_save::*;
use ee_base::fs::{CppFile, FsFile, FsWrite};
use ee_base::math::types::{GeTransformation, U2DPointLong};
use std::cell::Cell;
use std::ffi::{c_int, c_void};

/// The save's or load's context (the original's `EEUnitSaveContext`): the unit (its `RTSUnit*`), the file, the
/// version and the complex unit's stand-in goal queue (a load's queues past its own).
struct Context {
    unit: u64,
    file: *mut c_void,
    major: u32,
    minor: u32,
    spare: Option<crate::units::goals::EeUnitsGoalQueue>,
}

thread_local! {
    /// the shared locals of the original's operations: the path goal's tile, the loaded location, the loaded waypoint
    static GOAL_TILE: Cell<U2DPointLong> = const { Cell::new(U2DPointLong { x: 0, y: 0 }) };
    static LOCATION: Cell<GeTransformation> = const { Cell::new(GeTransformation::IDENTITY) };
    static WAYPOINT: Cell<crate::units::waypoints::EeUnitsWaypoint> =
        Cell::new(crate::units::waypoints::EeUnitsWaypoint::default());
}

/// `RTSUnit::Load`/`Save` (`depth` 0), `EEUnit`'s (1) and `EEComplexUnit`'s (2) on `unit`: the result.
///
/// # Safety
/// `unit` a live unit of at least the depth's class; `file` a live C++ `FSFile*`. (Declared by hand in ee/RTSUnit.h,
/// which includes no function header.)
/// cbindgen:ignore
#[allow(clippy::unnecessary_cast)] // c_ulong is u32 on Windows, u64 on LP64
pub unsafe fn ee_units_unit_file(
    load: bool,
    unit: *mut c_void,
    depth: c_int,
    major: u32,
    minor: u32,
    file: *mut c_void,
) -> i32 {
    let u = unit as usize as u64;
    let is_complex = depth >= 2;
    let spare = (load && is_complex).then(|| crate::units::goals::EeUnitsGoalQueue { unit: u, ..Default::default() });
    let mut ctx = Context { unit: u, file, major, minor, spare };
    let input = EeUnitsUnitSaveIn {
        major: major as u32,
        minor: minor as u32,
        live_state: u8::from(is_complex && crate::save_versions::EESaveHasLiveState(major, minor)),
        running_state: u8::from(is_complex && crate::save_versions::EESaveHasRunningState(major, minor)),
    };
    let mut op_fn = |op: i32, index: u32, io: &mut EeUnitsUnitSaveIo| -> i32 {
        if crate::units::save_prim::is_primitive(op) {
            return crate::units::save_prim::game::ee_units_save_primitive(
                crate::units::player_save::SaveCtx::from_ptr(ctx.file),
                op,
                io,
            );
        }
        statement(&mut ctx, op, index, io)
    };
    let r = if load {
        ee_units_unit_load(&mut op_fn, u, depth, &input)
    } else {
        ee_units_unit_save(&mut op_fn, u, depth, &input)
    };
    if let Some(mut spare) = ctx.spare {
        spare.clear_owned(&mut crate::units::goals::Goals);
    }
    r as i32
}

/// One statement of [`operation`] (its switch).
#[allow(clippy::unnecessary_cast)] // c_long/c_ulong are 32-bit on Windows, 64-bit on LP64
fn statement(ctx: &mut Context, op: i32, index: u32, io: &mut EeUnitsUnitSaveIo) -> i32 {
    let file = ctx.file;
    let mut f = CppFile(file);
    let unit = ctx.unit;
    // SAFETY: the caller's contract (the complex statements are asked of a complex unit only)
    unsafe {
        let cx = crate::units::rec::complex(unit);
        let (location, waypoints) = crate::units::rec::with_unit_mut(unit, |u| {
            (std::ptr::addr_of_mut!(u.physical_model.location).cast::<c_void>(), u.waypoints_mut_ptr())
        })
        .unwrap_or((std::ptr::null_mut(), std::ptr::null_mut()));
        let r: i32 = match op {
            EE_UNITS_UNIT_SAVE_PART => match index {
                EE_UNITS_UNIT_SAVE_PART_PROJECTILE_START => {
                    ee_data::value_codecs::point_3d_save(&(*cx).mProjectileStart, CppFile(file))
                }
                EE_UNITS_UNIT_SAVE_PART_LOCATION => {
                    ee_data::value_codecs::transform_save(&*location.cast::<GeTransformation>(), CppFile(file))
                }
                EE_UNITS_UNIT_SAVE_PART_ANGULAR_VELOCITY => {
                    ee_data::value_codecs::orientation_save(&(*cx).mAngularVelocity, CppFile(file))
                }
                EE_UNITS_UNIT_SAVE_PART_ORIENTATION => {
                    ee_data::value_codecs::orientation_save(&(*cx).mOrientation, CppFile(file))
                }
                EE_UNITS_UNIT_SAVE_PART_U0DC => {
                    ee_base::math::u2d::ee_u2d_point_io(file, (&raw mut (*cx).mU0DC).cast(), true, true)
                }
                EE_UNITS_UNIT_SAVE_PART_COLOR => {
                    let c = (*cx).mColor;
                    ee_data::value_codecs::color_save(&[c.red, c.green, c.blue], CppFile(file))
                }
                EE_UNITS_UNIT_SAVE_PART_FIRE_EFFECT => f.write_u32((*cx).mFireEffect.mValue) as i32,
                EE_UNITS_UNIT_SAVE_PART_LAST_MAP_POSITION => {
                    ee_data::value_codecs::point_3d_save(&(*cx).mLastMapPosition, CppFile(file))
                }
                _ => 0,
            },
            // ---- dop_save.rs's statements
            EE_UNITS_DOPS_WAYPOINT_COUNT => {
                io.i = (*waypoints).len() as i64;
                0
            }
            EE_UNITS_DOPS_WAYPOINT_SAVE_LOCATION => {
                let w = &(&*waypoints)[index as usize];
                let pt = ee_base::math::types::Ge3DPoint { x: w.location[0], y: w.location[1], z: w.location[2] };
                ee_data::value_codecs::point_3d_save(&pt, CppFile(file))
            }
            EE_UNITS_DOPS_WAYPOINT_DISTANCE => {
                io.f = (&*waypoints)[index as usize].distance;
                0
            }
            EE_UNITS_DOPS_WAYPOINT_START_DISTANCE => {
                io.f = (&*waypoints)[index as usize].start_distance;
                0
            }
            EE_UNITS_DOPS_MODEL_PARTS => {
                // the unit's model's turret parts (the repair host's statement: a C++ vector)
                io.i = crate::units::dop_repair::game::model_parts(unit);
                0
            }
            EE_UNITS_DOPS_GOAL_QUEUE_SAVE => {
                let q = crate::units::goals::unit_queues(unit)[index as usize];
                crate::units::goals::ee_units_gq_save_file(&*q, file, ctx.major, ctx.minor)
            }
            EE_UNITS_DOPS_PATH_GOAL => {
                let goal = match crate::astar::pm::call(crate::astar::pm::PathCall::PathGoal { unit }) {
                    crate::astar::pm::PathReply::Goal(goal) => goal,
                    _ => None,
                };
                let (x, y) = goal.unwrap_or((0, 0));
                GOAL_TILE.set(U2DPointLong { x: x as i32, y: y as i32 });
                io.b = u8::from(goal.is_none());
                0
            }
            EE_UNITS_DOPS_TILE_SAVE => {
                let mut tile = GOAL_TILE.get();
                ee_base::math::u2d::ee_u2d_point_io(file, (&raw mut tile).cast(), false, true)
            }
            EE_UNITS_DOPS_TILE_RESET => {
                GOAL_TILE.set(U2DPointLong { x: 0, y: 0 });
                0
            }
            // `mHerd->HasUnit(this)`: a read whose answer the original dropped
            EE_UNITS_DOPS_HERD_HAS_UNIT => 0,
            EE_UNITS_DOPS_LOCATION_LOAD => {
                let mut t = LOCATION.get();
                let r = ee_data::value_codecs::transform_load(&mut t, CppFile(file));
                LOCATION.set(t);
                r
            }
            EE_UNITS_DOPS_SET_LOCATION => {
                *location.cast::<GeTransformation>() = LOCATION.get();
                0
            }
            EE_UNITS_DOPS_TILE_LOAD => {
                let mut tile = GOAL_TILE.get();
                let r = ee_base::math::u2d::ee_u2d_point_io(file, (&raw mut tile).cast(), false, false);
                GOAL_TILE.set(tile);
                r
            }
            EE_UNITS_DOPS_ADD_PENDING => {
                let tile = GOAL_TILE.get();
                crate::astar::pm::call(crate::astar::pm::PathCall::AddPending {
                    unit: (*crate::units::rec::rts(unit)).mUnitID as u32,
                    tile: (tile.x as i32, tile.y as i32),
                });
                0
            }
            EE_UNITS_DOPS_LOADING_SCENARIO => {
                io.i = i64::from(crate::world::game_hooks::loading_scenario());
                0
            }
            EE_UNITS_DOPS_SET_SCALE => {
                crate::units::rec::with_unit_mut(unit, |u| u.physical_model.scale = io.f);
                0
            }
            EE_UNITS_DOPS_DEREFERENCE_LAST_ATTACKER => {
                crate::units::cu_fwd_view::unit_dereference(crate::units::rec::unit_handle((*cx).mLastAttacker));
                0
            }
            EE_UNITS_DOPS_DEREFERENCE_OWNER => {
                crate::units::cu_fwd_view::unit_dereference(crate::units::rec::unit_handle((*cx).mOwner));
                0
            }
            EE_UNITS_DOPS_WAYPOINTS_CLEAR => {
                (*waypoints).clear();
                0
            }
            EE_UNITS_DOPS_WAYPOINT_LOAD_LOCATION => {
                let mut w = WAYPOINT.get();
                let mut pt = ee_base::math::types::Ge3DPoint { x: w.location[0], y: w.location[1], z: w.location[2] };
                let r = ee_data::value_codecs::point_3d_load(&mut pt, CppFile(file));
                w.location = [pt.x, pt.y, pt.z];
                WAYPOINT.set(w);
                r
            }
            EE_UNITS_DOPS_SET_WAYPOINT_DISTANCE => {
                WAYPOINT.set(crate::units::waypoints::EeUnitsWaypoint { distance: io.f, ..WAYPOINT.get() });
                0
            }
            EE_UNITS_DOPS_SET_WAYPOINT_START_DISTANCE => {
                WAYPOINT.set(crate::units::waypoints::EeUnitsWaypoint { start_distance: io.f, ..WAYPOINT.get() });
                0
            }
            EE_UNITS_DOPS_WAYPOINT_PUSH => {
                let w = WAYPOINT.get();
                (*waypoints).push_back(w);
                0
            }
            EE_UNITS_DOPS_GOAL_QUEUE_LOAD => {
                let q = &mut *crate::units::goals::unit_queues(unit)[index as usize];
                crate::units::goals::ee_units_gq_load_file(q, file, ctx.major, ctx.minor)
            }
            EE_UNITS_DOPS_SPARE_QUEUE_LOAD => {
                let q = ctx.spare.as_mut().expect("spare goal queue for complex load");
                crate::units::goals::ee_units_gq_load_file(q, file, ctx.major, ctx.minor)
            }
            EE_UNITS_DOPS_READ_CONVERSION_EFFECT => f.read_u32(&mut (*cx).mConversionEffect.mValue) as i32,
            EE_UNITS_DOPS_READ_HEAL_EFFECT => f.read_u32(&mut (*cx).mHealEffect.mValue) as i32,
            // ---- the loads (unit_load.rs)
            EE_UNITS_UNIT_LOAD_TURRET_ANGLE => f.read_f32(&mut (&mut (*cx).mTurretAngles)[index as usize]) as i32,
            EE_UNITS_UNIT_LOAD_PART => match index {
                EE_UNITS_UNIT_LOAD_PART_PROJECTILE_START => {
                    ee_data::value_codecs::point_3d_load(&mut (*cx).mProjectileStart, CppFile(file))
                }
                EE_UNITS_UNIT_LOAD_PART_ANGULAR_VELOCITY => {
                    ee_data::value_codecs::orientation_load(&mut (*cx).mAngularVelocity, CppFile(file))
                }
                EE_UNITS_UNIT_LOAD_PART_ORIENTATION => {
                    ee_data::value_codecs::orientation_load(&mut (*cx).mOrientation, CppFile(file))
                }
                EE_UNITS_UNIT_LOAD_PART_U0DC => {
                    ee_base::math::u2d::ee_u2d_point_io(file, (&raw mut (*cx).mU0DC).cast(), true, false)
                }
                EE_UNITS_UNIT_LOAD_PART_COLOR => {
                    let mut rgb = [(*cx).mColor.red, (*cx).mColor.green, (*cx).mColor.blue];
                    let r = ee_data::value_codecs::color_load(&mut rgb, CppFile(file));
                    (*cx).mColor.red = rgb[0];
                    (*cx).mColor.green = rgb[1];
                    (*cx).mColor.blue = rgb[2];
                    r
                }
                EE_UNITS_UNIT_LOAD_PART_FIRE_EFFECT => f.read_u32(&mut (*cx).mFireEffect.mValue) as i32,
                EE_UNITS_UNIT_LOAD_PART_LAST_MAP_POSITION => {
                    ee_data::value_codecs::point_3d_load(&mut (*cx).mLastMapPosition, CppFile(file))
                }
                EE_UNITS_UNIT_LOAD_PART_CONTACT_X => f.read_f32(&mut (*cx).mInitialContactLocation.x) as i32,
                EE_UNITS_UNIT_LOAD_PART_CONTACT_Y => f.read_f32(&mut (*cx).mInitialContactLocation.y) as i32,
                EE_UNITS_UNIT_LOAD_PART_CONTACT_Z => f.read_f32(&mut (*cx).mInitialContactLocation.z) as i32,
                _ => 0,
            },
            EE_UNITS_UNIT_LOAD_SET if index == EE_UNITS_UNIT_LOAD_SET_TURRETS => {
                crate::units::cu_more::game::ee_units_cu_more(
                    crate::units::cu_more::EE_UNITS_CUM_DO_RESIZE_TURRETS,
                    unit,
                    io.i as i32 as u32 as i64,
                    0,
                    0,
                    0.0,
                    0.0,
                    0.0,
                    None,
                    None,
                );
                0
            }
            _ => 0,
        };
        r as i32
    }
}
