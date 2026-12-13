//! The shots' plain statements over the world views (the units' lane, round 13): each `EE_COMBAT_SHOT_*` read or
//! operation of EEUnitClassShots.cpp's `EEShotOp` and `EEShotOp64` that reads or stores one member of a Rust record
//! (the unit's, its class's, its stats', its tile's, its player's, the physics') or calls a Rust entry point the
//! unit's or class's inline member called, answered here (over the host's `unit` and `class`) before the C++ host
//! is asked; their cases left the C++ switches. The answers convert as the C++ did (`(int32_t)` of a `long`, a
//! float's bits, a bool 0 or 1).
#![cfg(not(test))]
// `c_long` is 32 bits on Windows and 64 elsewhere: the casts are needed there
#![allow(clippy::unnecessary_cast)]

use crate::combat::shots::*;
use crate::combat::world_views::{read_world, stats_in, write_unit};
use crate::world::view::{ClassView, TileView, UnitView, WorldView};
use std::os::raw::c_void;

/// A read or an operation of `EEShotOp` on the shot `unit` of `class` (None for the C++ host's).
pub(crate) fn shot_op(
    capture: crate::combat::cg_query::CaptureScope,
    unit: u64,
    class: u64,
    op: i32,
    arg: i32,
) -> Option<i32> {
    use crate::units::cu_body::game::ee_units_cu_body;
    use crate::units::cu_body::*;
    use crate::units::cu_cargo::*;
    let p = |h: u64| core::ptr::with_exposed_provenance_mut::<c_void>(h as usize);
    let null = |q: *mut c_void| i32::from(!q.is_null());
    Some(match op {
        // ---- reads
        EE_COMBAT_SHOT_R_CLASS_ROTTING_TIME
        | EE_COMBAT_SHOT_R_TILE_HEIGHT
        | EE_COMBAT_SHOT_R_SPLASH_EFFECT
        | EE_COMBAT_SHOT_R_DEATH_EFFECT
        | EE_COMBAT_SHOT_R_DEATH_SOUND
        | EE_COMBAT_SHOT_R_CARGO
        | EE_COMBAT_SHOT_R_LINE_OF_SIGHT
        | EE_COMBAT_SHOT_R_COMPLEX_GOAL_KIND
        | EE_COMBAT_SHOT_R_REMAINS
        | EE_COMBAT_SHOT_R_IS_PROJECTILE
        | EE_COMBAT_SHOT_R_POPULATION_COST
        | EE_COMBAT_SHOT_R_PHYSICS_MODEL
        | EE_COMBAT_SHOT_R_TICK => read_world(|w| {
            let u = || UnitView::from_world_handle(w, unit);
            let k = || ClassView::from_world_handle(w, class);
            Some(match op {
                EE_COMBAT_SHOT_R_CLASS_ROTTING_TIME => k()?.unit_class().fields.mRottingTime as i32,
                EE_COMBAT_SHOT_R_TILE_HEIGHT => u()?.tile_in(w)?.height().to_bits() as i32,
                EE_COMBAT_SHOT_R_SPLASH_EFFECT => null(k()?.links().mSplashEffect.as_ptr().cast()),
                EE_COMBAT_SHOT_R_DEATH_EFFECT => null(k()?.links().mDeathEffect.as_ptr().cast()),
                EE_COMBAT_SHOT_R_DEATH_SOUND => null(stats_in(w, &u()?)?.links().mDeathSound.as_ptr().cast()),
                EE_COMBAT_SHOT_R_CARGO => u()?.cargo_len() as u32 as i32,
                EE_COMBAT_SHOT_R_LINE_OF_SIGHT => {
                    let u = u()?;
                    let sight: f32 = stats_in(w, &u)?.upgrade().fields.mLineOfSight;
                    (sight + u.sight()).to_bits() as i32
                }
                EE_COMBAT_SHOT_R_COMPLEX_GOAL_KIND => {
                    let gid = u()?.complex_unit_in(w)?.goal_id()?;
                    i32::from(w.goals().get(gid).map_or(0, |g| g.kind))
                }
                EE_COMBAT_SHOT_R_REMAINS => i32::from(k()?.links().mRemainsClass.is_some()),
                EE_COMBAT_SHOT_R_IS_PROJECTILE => i32::from(k()?.unit_class().fields.mIsProjectile),
                EE_COMBAT_SHOT_R_POPULATION_COST => u()?.class_in(w)?.unit_class().fields.mWeight as i32,
                EE_COMBAT_SHOT_R_PHYSICS_MODEL => null(k()?.links().mPhysicsModel.as_ptr().cast()),
                _ => WorldView::from_world(w)?.tick_ms() as i32,
            })
        })?,
        // ---- operations
        // `theClass->CreateRemainsUnit(theUnit)` (its inline body's one call)
        EE_COMBAT_SHOT_CREATE_REMAINS => {
            let w = crate::units::uc_create::EE_UNITS_UC_DO_CREATE_REMAINS_UNIT;
            crate::units::uc_create::game::call(w, [class, unit, 0], [0, 0], None, None);
            0
        }
        EE_COMBAT_SHOT_SET_ANIMATION => {
            ee_units_cu_body(EE_UNITS_CU_DO_SET_ANIMATION, p(unit), i64::from(arg), -1, 0);
            0
        }
        EE_COMBAT_SHOT_SET_ROTTING
        | EE_COMBAT_SHOT_PHYSICS_ACTION
        | EE_COMBAT_SHOT_SET_FLIGHT_TIME
        | EE_COMBAT_SHOT_SET_CLOAKED => {
            write_unit(unit, |u| match op {
                EE_COMBAT_SHOT_SET_ROTTING => u.complex.mRottingAwayTime = arg as i32,
                EE_COMBAT_SHOT_PHYSICS_ACTION => u.complex.mCurrentPhysicsAction = arg as u32,
                EE_COMBAT_SHOT_SET_FLIGHT_TIME => u.complex.mFlightTime = arg as i32,
                _ => u.complex.mCloaked = arg as i32 as u32,
            })?;
            0
        }
        EE_COMBAT_SHOT_DROP_PATH => {
            crate::units::waypoints::ee_units_waypoints_drop(unit);
            0
        }
        EE_COMBAT_SHOT_KILL_CARGO => {
            ee_units_cu_body(EE_UNITS_CU_DO_KILL_CARGO, p(unit), 0, 0, 0);
            0
        }
        EE_COMBAT_SHOT_FIRE_SHOT => {
            crate::units::ucn_noted::ee_units_ucn_fire_shot(class, unit);
            0
        }
        EE_COMBAT_SHOT_SET_HIT_POINTS => {
            let w = crate::units::eu_body::EE_UNITS_EU_DO_SET_HIT_POINTS;
            crate::units::eu_body::game::ee_units_eu_body(w, p(unit), i64::from(arg), 0, 0);
            0
        }
        EE_COMBAT_SHOT_START_ACTION => {
            ee_units_cu_body(EE_UNITS_CU_DO_START_ACTION, p(unit), arg as i32 as i64, 0, 0);
            0
        }
        EE_COMBAT_SHOT_ACTION_CHANGED => {
            let mut host = crate::units::uck_kinds::game::GameK::default();
            host.scratch.capture = capture;
            crate::units::uck_kinds::action_changed(&mut host, class, unit);
            0
        }
        EE_COMBAT_SHOT_POPULATION => {
            let player = read_world(|w| UnitView::from_world_handle(w, unit)?.player_in(w).map(|pl| pl.handle()))?;
            crate::units::rec::with_player_mut(player, |pl| pl.saved.mPopulationCount -= arg as i32)?;
            0
        }
        EE_COMBAT_SHOT_ORBITALS => {
            let w = crate::units::uc_rest::EE_UNITS_UC_DO_R_UPDATE_ORBITALS;
            crate::units::uc_rest::game::call(w, (0, unit), (0, 0, 0));
            0
        }
        EE_COMBAT_SHOT_EFFECTS => {
            let w = crate::units::uck_kinds::EE_UNITS_UCK_DO_UPDATE_EFFECTS;
            crate::units::uck_kinds::game::ee_units_uck_call(w, p(class), p(unit), 0, 0, 0, 0.0);
            0
        }
        EE_COMBAT_SHOT_SET_OPACITY => {
            let mut f = [f32::from_bits(arg as u32), 0.0, 0.0];
            let w = crate::units::uca_air::EE_UNITS_UCA_DO_OPACITY_CHAIN;
            crate::units::uca_air::game::run_uca(w, (0, unit), &mut f);
            0
        }
        _ => return None,
    })
}

/// A statement of `EEShotOp64` on the shot `unit` (`a` an object, `f` floats out; None for the C++ host's).
pub(crate) fn shot_x(unit: u64, op: i32, a: u64, f: &mut [f32; 4]) -> Option<i64> {
    if op == EE_COMBAT_SHOT_X_GROUND_POINT {
        // the world map's ground point of f (EEPhysics.cpp)
        let out = (crate::host::game().ee_units_pm_host_ground_point)(f[0], f[1], f[2]);
        f[..3].copy_from_slice(&out);
        return Some(0);
    }
    read_world(|w| {
        let o = || UnitView::from_world_handle(w, a);
        Some(match op {
            EE_COMBAT_SHOT_X_UNIT_TYPE_OF => o()?.class_in(w)?.unit_type() as i64,
            EE_COMBAT_SHOT_X_TILE_X_OF => o()?.tile_xy().0,
            EE_COMBAT_SHOT_X_TILE_Y_OF => o()?.tile_xy().1,
            EE_COMBAT_SHOT_X_COMPLEX_OF => o()?.complex_unit_handle_in(w) as i64,
            EE_COMBAT_SHOT_X_CONTAINER_OF => {
                let o = o()?;
                o.container_id().and_then(|id| w.units().handle_of(id)).unwrap_or(0) as i64
            }
            EE_COMBAT_SHOT_X_TILE_HEIGHT => {
                f[0] = TileView::from_world_handle(w, a)?.height();
                0
            }
            EE_COMBAT_SHOT_X_GOAL_STATE => UnitView::from_world_handle(w, unit)?.goal_handle() as i64,
            EE_COMBAT_SHOT_X_DEATH_SOUND => {
                let s = stats_in(w, &UnitView::from_world_handle(w, unit)?)?;
                s.links().mDeathSound.raw() as i64
            }
            EE_COMBAT_SHOT_X_LOCATION => {
                f[..3].copy_from_slice(&UnitView::from_world_handle(w, unit)?.location_in(w));
                0
            }
            _ => return None,
        })
    })
}
