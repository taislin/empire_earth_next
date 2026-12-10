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
/// cbindgen:ignore
#[allow(clippy::unnecessary_cast)] // c_ulong is u32 on Windows, u64 on LP64
pub fn ee_units_unit_file(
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
    use crate::units::rec::{with_unit, with_unit_mut};
    let file = ctx.file;
    let mut f = CppFile(file);
    let unit = ctx.unit;
    let r: i32 = match op {
        EE_UNITS_UNIT_SAVE_PART => match index {
            EE_UNITS_UNIT_SAVE_PART_PROJECTILE_START => {
                let pt = with_unit(unit, |u| u.complex.mProjectileStart).unwrap_or_default();
                ee_data::value_codecs::point_3d_save(&pt, CppFile(file))
            }
            EE_UNITS_UNIT_SAVE_PART_LOCATION => {
                let loc = with_unit(unit, |u| u.physical_model.location).unwrap_or_default();
                ee_data::value_codecs::transform_save(&loc, CppFile(file))
            }
            EE_UNITS_UNIT_SAVE_PART_ANGULAR_VELOCITY => {
                let v = with_unit(unit, |u| u.complex.mAngularVelocity).unwrap_or_default();
                ee_data::value_codecs::orientation_save(&v, CppFile(file))
            }
            EE_UNITS_UNIT_SAVE_PART_ORIENTATION => {
                let v = with_unit(unit, |u| u.complex.mOrientation).unwrap_or_default();
                ee_data::value_codecs::orientation_save(&v, CppFile(file))
            }
            EE_UNITS_UNIT_SAVE_PART_U0DC => {
                let p = with_unit(unit, |u| u.complex.mU0DC).unwrap_or_default();
                let mut pair = [p.x, p.y];
                ee_base::math::u2d::point_io_float(&mut f, &mut pair, true)
            }
            EE_UNITS_UNIT_SAVE_PART_COLOR => {
                let c = with_unit(unit, |u| u.complex.mColor).unwrap_or_default();
                ee_data::value_codecs::color_save(&[c.red, c.green, c.blue], CppFile(file))
            }
            EE_UNITS_UNIT_SAVE_PART_FIRE_EFFECT => {
                let v = with_unit(unit, |u| u.complex.mFireEffect.mValue).unwrap_or(0);
                f.write_u32(v) as i32
            }
            EE_UNITS_UNIT_SAVE_PART_LAST_MAP_POSITION => {
                let pt = with_unit(unit, |u| u.complex.mLastMapPosition).unwrap_or_default();
                ee_data::value_codecs::point_3d_save(&pt, CppFile(file))
            }
            _ => 0,
        },
        // ---- dop_save.rs's statements
        EE_UNITS_DOPS_WAYPOINT_COUNT => {
            io.i = with_unit(unit, |u| u.waypoints.as_deref().map_or(0, |w| w.len() as i64)).unwrap_or(0);
            0
        }
        EE_UNITS_DOPS_WAYPOINT_SAVE_LOCATION => {
            let loc = with_unit(unit, |u| u.waypoints.as_deref().map_or([0.0; 3], |ws| ws[index as usize].location))
                .unwrap_or([0.0; 3]);
            let pt = ee_base::math::types::Ge3DPoint { x: loc[0], y: loc[1], z: loc[2] };
            ee_data::value_codecs::point_3d_save(&pt, CppFile(file))
        }
        EE_UNITS_DOPS_WAYPOINT_DISTANCE => {
            io.f = with_unit(unit, |u| u.waypoints.as_deref().map_or(0.0, |ws| ws[index as usize].distance))
                .unwrap_or(0.0);
            0
        }
        EE_UNITS_DOPS_WAYPOINT_START_DISTANCE => {
            io.f = with_unit(unit, |u| u.waypoints.as_deref().map_or(0.0, |ws| ws[index as usize].start_distance))
                .unwrap_or(0.0);
            0
        }
        EE_UNITS_DOPS_MODEL_PARTS => {
            // the unit's model's turret parts (the repair host's statement: a C++ vector)
            io.i = crate::units::dop_repair::game::model_parts(unit);
            0
        }
        EE_UNITS_DOPS_GOAL_QUEUE_SAVE => {
            let q = crate::units::goals::with_queue(unit, index as usize, |q| q.clone())
                .unwrap_or_else(|| crate::units::goals::EeUnitsGoalQueue { unit, ..Default::default() });
            crate::units::goals::ee_units_gq_save_file(&q, file, ctx.major, ctx.minor)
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
            let tile = GOAL_TILE.get();
            let mut pair = [tile.x, tile.y];
            ee_base::math::u2d::point_io_long(&mut f, &mut pair, true)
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
            let t = LOCATION.get();
            with_unit_mut(unit, |u| u.physical_model.location = t);
            0
        }
        EE_UNITS_DOPS_TILE_LOAD => {
            let tile = GOAL_TILE.get();
            let mut pair = [tile.x, tile.y];
            let r = ee_base::math::u2d::point_io_long(&mut f, &mut pair, false);
            GOAL_TILE.set(U2DPointLong { x: pair[0], y: pair[1] });
            r
        }
        EE_UNITS_DOPS_ADD_PENDING => {
            let tile = GOAL_TILE.get();
            let unit_id = with_unit(unit, |u| u.rts.mUnitID as u32).unwrap_or(0);
            crate::astar::pm::call(crate::astar::pm::PathCall::AddPending {
                unit: unit_id,
                tile: (tile.x as i32, tile.y as i32),
            });
            0
        }
        EE_UNITS_DOPS_LOADING_SCENARIO => {
            io.i = i64::from(crate::world::game_hooks::loading_scenario());
            0
        }
        EE_UNITS_DOPS_SET_SCALE => {
            with_unit_mut(unit, |u| u.physical_model.scale = io.f);
            0
        }
        EE_UNITS_DOPS_DEREFERENCE_LAST_ATTACKER => {
            let attacker = with_unit(unit, |u| u.complex.mLastAttacker).flatten();
            crate::units::cu_fwd_view::unit_dereference(crate::units::rec::unit_handle(attacker));
            0
        }
        EE_UNITS_DOPS_DEREFERENCE_OWNER => {
            let owner = with_unit(unit, |u| u.complex.mOwner).flatten();
            crate::units::cu_fwd_view::unit_dereference(crate::units::rec::unit_handle(owner));
            0
        }
        EE_UNITS_DOPS_WAYPOINTS_CLEAR => {
            with_unit_mut(unit, |u| {
                if let Some(ws) = u.waypoints.as_deref_mut() {
                    ws.clear();
                }
            });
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
            with_unit_mut(unit, |u| {
                if let Some(ws) = u.waypoints.as_deref_mut() {
                    ws.push_back(w);
                }
            });
            0
        }
        EE_UNITS_DOPS_GOAL_QUEUE_LOAD => {
            let mut q = crate::units::goals::with_queue(unit, index as usize, |q| {
                let taken = std::mem::take(q);
                q.unit = unit;
                taken
            })
            .unwrap_or_else(|| crate::units::goals::EeUnitsGoalQueue { unit, ..Default::default() });
            let r = crate::units::goals::ee_units_gq_load_file(&mut q, file, ctx.major, ctx.minor);
            crate::units::goals::with_queue(unit, index as usize, |slot| *slot = q);
            r
        }
        EE_UNITS_DOPS_SPARE_QUEUE_LOAD => {
            let q = ctx.spare.as_mut().expect("spare goal queue for complex load");
            crate::units::goals::ee_units_gq_load_file(q, file, ctx.major, ctx.minor)
        }
        EE_UNITS_DOPS_READ_CONVERSION_EFFECT => {
            let mut v = with_unit(unit, |u| u.complex.mConversionEffect.mValue).unwrap_or(0);
            let r = f.read_u32(&mut v) as i32;
            with_unit_mut(unit, |u| u.complex.mConversionEffect.mValue = v);
            r
        }
        EE_UNITS_DOPS_READ_HEAL_EFFECT => {
            let mut v = with_unit(unit, |u| u.complex.mHealEffect.mValue).unwrap_or(0);
            let r = f.read_u32(&mut v) as i32;
            with_unit_mut(unit, |u| u.complex.mHealEffect.mValue = v);
            r
        }
        // ---- the loads (unit_load.rs)
        EE_UNITS_UNIT_LOAD_TURRET_ANGLE => {
            let mut v = with_unit(unit, |u| u.complex.mTurretAngles[index as usize]).unwrap_or(0.0);
            let r = f.read_f32(&mut v) as i32;
            with_unit_mut(unit, |u| u.complex.mTurretAngles[index as usize] = v);
            r
        }
        EE_UNITS_UNIT_LOAD_PART => match index {
            EE_UNITS_UNIT_LOAD_PART_PROJECTILE_START => {
                let mut pt = with_unit(unit, |u| u.complex.mProjectileStart).unwrap_or_default();
                let r = ee_data::value_codecs::point_3d_load(&mut pt, CppFile(file));
                with_unit_mut(unit, |u| u.complex.mProjectileStart = pt);
                r
            }
            EE_UNITS_UNIT_LOAD_PART_ANGULAR_VELOCITY => {
                let mut v = with_unit(unit, |u| u.complex.mAngularVelocity).unwrap_or_default();
                let r = ee_data::value_codecs::orientation_load(&mut v, CppFile(file));
                with_unit_mut(unit, |u| u.complex.mAngularVelocity = v);
                r
            }
            EE_UNITS_UNIT_LOAD_PART_ORIENTATION => {
                let mut v = with_unit(unit, |u| u.complex.mOrientation).unwrap_or_default();
                let r = ee_data::value_codecs::orientation_load(&mut v, CppFile(file));
                with_unit_mut(unit, |u| u.complex.mOrientation = v);
                r
            }
            EE_UNITS_UNIT_LOAD_PART_U0DC => {
                let p = with_unit(unit, |u| u.complex.mU0DC).unwrap_or_default();
                let mut pair = [p.x, p.y];
                let r = ee_base::math::u2d::point_io_float(&mut f, &mut pair, false);
                with_unit_mut(unit, |u| {
                    u.complex.mU0DC.x = pair[0];
                    u.complex.mU0DC.y = pair[1];
                });
                r
            }
            EE_UNITS_UNIT_LOAD_PART_COLOR => {
                let c = with_unit(unit, |u| u.complex.mColor).unwrap_or_default();
                let mut rgb = [c.red, c.green, c.blue];
                let r = ee_data::value_codecs::color_load(&mut rgb, CppFile(file));
                with_unit_mut(unit, |u| {
                    u.complex.mColor.red = rgb[0];
                    u.complex.mColor.green = rgb[1];
                    u.complex.mColor.blue = rgb[2];
                });
                r
            }
            EE_UNITS_UNIT_LOAD_PART_FIRE_EFFECT => {
                let mut v = with_unit(unit, |u| u.complex.mFireEffect.mValue).unwrap_or(0);
                let r = f.read_u32(&mut v) as i32;
                with_unit_mut(unit, |u| u.complex.mFireEffect.mValue = v);
                r
            }
            EE_UNITS_UNIT_LOAD_PART_LAST_MAP_POSITION => {
                let mut pt = with_unit(unit, |u| u.complex.mLastMapPosition).unwrap_or_default();
                let r = ee_data::value_codecs::point_3d_load(&mut pt, CppFile(file));
                with_unit_mut(unit, |u| u.complex.mLastMapPosition = pt);
                r
            }
            EE_UNITS_UNIT_LOAD_PART_CONTACT_X => {
                let mut v = with_unit(unit, |u| u.complex.mInitialContactLocation.x).unwrap_or(0.0);
                let r = f.read_f32(&mut v) as i32;
                with_unit_mut(unit, |u| u.complex.mInitialContactLocation.x = v);
                r
            }
            EE_UNITS_UNIT_LOAD_PART_CONTACT_Y => {
                let mut v = with_unit(unit, |u| u.complex.mInitialContactLocation.y).unwrap_or(0.0);
                let r = f.read_f32(&mut v) as i32;
                with_unit_mut(unit, |u| u.complex.mInitialContactLocation.y = v);
                r
            }
            EE_UNITS_UNIT_LOAD_PART_CONTACT_Z => {
                let mut v = with_unit(unit, |u| u.complex.mInitialContactLocation.z).unwrap_or(0.0);
                let r = f.read_f32(&mut v) as i32;
                with_unit_mut(unit, |u| u.complex.mInitialContactLocation.z = v);
                r
            }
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
