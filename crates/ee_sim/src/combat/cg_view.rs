//! The combat goals' hosts' plain statements over the world views (the units' lane, round 13, second leg): the
//! statements of EECombatGoals.cpp's `ee_units_cg_host`, `EEQueryRead`, `EEQueryHandle`, `EEQueryAct` and
//! `EEWorldOp` that read or store one member of a Rust record (the unit's, its class's, its stats') or that called
//! a unit or class member whose inline body is one call of a Rust entry point, answered here before the C++ is
//! asked (cg_goal.rs and cg_query.rs for the first, reads.rs for the query host, world.rs and cg_world.rs for the
//! world host); their cases left the C++. The answers convert as the C++ returns did.
#![cfg(not(test))]
// `c_long` is 32 bits on Windows and 64 elsewhere: the casts are needed there
#![allow(clippy::unnecessary_cast)]

use crate::combat::cg_goal::*;
use crate::combat::cg_query::*;
use crate::combat::cg_world::*;
use crate::combat::reads::*;
use crate::combat::world::*;
use crate::combat::world_views::{read_unit, read_world, stats_in, write_unit};
use crate::world::view::{ClassView, StatsView, UnitView};
use std::cell::RefCell;
use std::os::raw::c_void;

fn p(h: u64) -> *mut c_void {
    core::ptr::with_exposed_provenance_mut(h as usize)
}

/// `ee_units_cg_host`'s statement `op` (`unit` the goal's unit, `a` an object, `b`, `c` values, `f` floats out).
pub(crate) fn cg_plain(op: i32, unit: u64, a: u64, b: i64, c: i64, f: &mut [f32; 4]) -> Option<i64> {
    let class_of = |h: u64| read_world(|w| UnitView::from_world_handle(w, h)?.class_in(w).map(|k| k.handle()));
    Some(match op {
        // units round 21: the statements that were one call of a Rust body (the kinds' dispatcher, the goal
        // calls, the reads' entry points) or record reads
        EE_UNITS_CG_GROUND_IMPACT | EE_UNITS_CG_WATER_IMPACT => {
            use crate::units::cls_dispatch::{EE_UNITS_BODY_CHECK_GROUND_IMPACT, EE_UNITS_BODY_CHECK_WATER_IMPACT};
            let row = if op == EE_UNITS_CG_GROUND_IMPACT {
                EE_UNITS_BODY_CHECK_GROUND_IMPACT
            } else {
                EE_UNITS_BODY_CHECK_WATER_IMPACT
            };
            let r = crate::units::uck_dispatch::game::run_dispatch(row, (a, unit), (0, 0, 0), None);
            i64::from(r != 0)
        }
        EE_UNITS_CG_ATTACK_IMPACT => {
            use crate::combat::goal_dispatch::EE_COMBAT_GOAL_NEW_ATTACK;
            use crate::units::goal_calls::ee_units_goal_new_call;
            let goal = ee_units_goal_new_call(2, false, EE_COMBAT_GOAL_NEW_ATTACK, unit, a, 0, 0, 0);
            crate::units::goals::ee_units_unit_set_goal(unit, goal, false, 0);
            0
        }
        EE_UNITS_CG_IN_RANGE_TO_HIT => {
            i64::from(cgq_world(EE_COMBAT_WORLD_IN_RANGE_TO_HIT, unit, a, 0, None, None) != 0)
        }
        EE_UNITS_CG_SEEN => i64::from(ee_units_cgq_is_seen_by(a, player_of(unit), b != 0)),
        EE_UNITS_CG_GATE_CLOSED => i64::from(cgq_gate_closed(unit, a)),
        EE_UNITS_CG_STILL_REACHABLE => i64::from(cgq_still_reachable(unit, a)),
        EE_UNITS_CG_HEAL_IN_RANGE => i64::from(cgq_heal_in_range(unit, a)),
        EE_UNITS_CG_ENEMY_IN_RANGE => i64::from(cgq_is_enemy_within_range(unit)),
        EE_UNITS_CG_MISSILE_CONDITION => {
            use crate::combat::goals::EE_COMBAT_GOAL_MISSILE;
            let target = cgq_shot_target(unit);
            i64::from(ee_units_cg_condition(EE_COMBAT_GOAL_MISSILE, unit, b as u32, target, 0, a) as u32)
        }
        EE_UNITS_CG_REPAIRABLE => read_world(|w| {
            let o = UnitView::from_world_handle(w, a)?;
            let hp = o.hit_points();
            Some(i64::from(hp > 0 && hp < stats_in(w, &o)?.max_hit_points() && o.is_built()))
        })?,
        EE_UNITS_CG_RETARGET_GATE => {
            use crate::combat::goal_dispatch::EE_COMBAT_GOAL_RETARGET_GATE;
            crate::units::goal_obj::invoke(a, EE_COMBAT_GOAL_RETARGET_GATE, (0, 0));
            0
        }
        // units round 20 (fork C): the owner's kind tag; EEGetAttackFrameSet over the records
        EE_UNITS_CG_HUMAN => crate::units::cu_fwd_view::human(crate::units::cu_fwd_view::owner(unit)),
        EE_UNITS_CG_ATTACK_FRAME_SET => i64::from(crate::units::cu_fwd_view::attack_frame_set(unit)),
        // units round 17: members whose inline body is one Rust call
        EE_UNITS_CG_FACES => {
            let class = class_of(unit)?;
            i64::from(crate::units::ucn_noted::ee_units_ucn_faces_target(class, unit, a, b != 0))
        }
        EE_UNITS_CG_SOUND_FRAME => {
            let model = crate::units::host_fwd::unit_model(unit);
            crate::units::rec::with_graphic_fields(model, |g| g.mSound1Frames[b as usize] as i32 as i64).unwrap_or(0)
        }
        EE_UNITS_CG_FACES_POINT => {
            let class = class_of(unit)?;
            let g = crate::combat::goal_objects::ee_combat_ground_target_point(a);
            i64::from(crate::units::ucn_noted::ee_units_ucn_faces_point(class, unit, g.x, g.y, true))
        }
        EE_UNITS_CG_IN_REACH => {
            let w = crate::units::u12a_small::EE_UNITS_CU_T_DO_IS_IN_REACH;
            let r = crate::units::u12a_small::game::ee_units_cu_tiny(w, p(unit), p(a), 0, 0, 0.0, 0.0, 0.0);
            i64::from(r != 0)
        }
        EE_UNITS_CG_CAN_REACH_TILE => {
            use crate::units::{cu_body::game::ee_units_cu_body, cu_world::EE_UNITS_CU_DO_CAN_REACH_TILE};
            let r = ee_units_cu_body(EE_UNITS_CU_DO_CAN_REACH_TILE, p(unit), b as i32 as i64, c as i32 as i64, 0);
            i64::from(r != 0)
        }
        // units round 16 (fork C): the one-call statements
        EE_UNITS_CG_DISTANCE_SQUARED => {
            f[0] = crate::cp::place_world::ee_cp_distance_squared_to_unit(unit, a);
            0
        }
        EE_UNITS_CG_BORDERING => {
            let w = crate::units::cu_small::EE_UNITS_CU_S_DO_IS_ON_TILE_BORDERING;
            let r = crate::units::cu_small::game::ee_units_cu_small(w, p(unit), p(a), 0);
            i64::from(r != 0)
        }
        EE_UNITS_CG_FIND_IMPACT => crate::units::ucn_noted::ee_units_ucn_impact_unit(unit) as i64,
        EE_UNITS_CG_TARGET_COMPLEX => {
            read_world(|w| Some(UnitView::from_world_handle(w, a)?.complex_unit_handle_in(w) as i64))?
        }
        EE_UNITS_CG_STATS_SCALE => {
            f[0] = read_world(|w| stats_in(w, &UnitView::from_world_handle(w, unit)?).map(|s| s.scale()))?;
            0
        }
        EE_UNITS_CG_LINE_OF_SIGHT => {
            f[0] = read_world(|w| {
                let u = UnitView::from_world_handle(w, unit)?;
                let sight: f32 = stats_in(w, &u)?.upgrade().fields.mLineOfSight;
                Some(sight + u.sight())
            })?;
            0
        }
        EE_UNITS_CG_CLASS => {
            read_world(|w| Some(UnitView::from_world_handle(w, a)?.class_in(w).map_or(0, |k| k.handle() as i64)))?
        }
        EE_UNITS_CG_PHYSICS_ACTION | EE_UNITS_CG_SEARCH_TIMER => {
            write_unit(unit, |u| match op {
                EE_UNITS_CG_PHYSICS_ACTION => u.complex.mCurrentPhysicsAction = b as u32,
                _ => {
                    if u.complex.mTargetSearchTimer != b as i32 {
                        u.complex.mTargetSearchTimer = b as i32;
                    }
                }
            })?;
            0
        }
        EE_UNITS_CG_ANIMATION => {
            read_world(|w| Some(UnitView::from_world_handle(w, unit)?.complex_fields().mAnimation as i32 as i64))?
        }
        EE_UNITS_CG_SET_ANIMATION => {
            crate::units::cu_body::game::ee_units_cu_body(
                crate::units::cu_body::EE_UNITS_CU_DO_SET_ANIMATION,
                p(unit),
                b as i32 as i64,
                -1,
                0,
            );
            0
        }
        EE_UNITS_CG_DROP_PATH => {
            crate::units::waypoints::ee_units_waypoints_drop(unit);
            0
        }
        EE_UNITS_CG_FRAME => {
            read_world(|w| Some(UnitView::from_world_handle(w, unit)?.model_frame_in(w) as i32 as i64))?
        }
        EE_UNITS_CG_FIRE_SHOT => {
            let class = class_of(unit)?;
            crate::units::ucn_noted::ee_units_ucn_fire_shot(class, unit);
            0
        }
        EE_UNITS_CG_FIRING_HIGH => {
            read_world(|w| Some(i64::from(UnitView::from_world_handle(w, unit)?.complex_fields().mIsFiringHigh)))?
        }
        EE_UNITS_CG_TURRET_ANGLE => {
            f[0] =
                read_world(|w| Some(UnitView::from_world_handle(w, unit)?.complex_fields().mTurretAngles[c as usize]))?;
            0
        }
        // the goals' accessors and the unit's timers, each inline over a Rust entry point or a record member
        // (units round 14): the attack goal `a`'s tile, convert flag and target, the heal goal's target, the
        // goal's path attempts, the reload and target search timers
        EE_UNITS_CG_ATTACK_TILE_X => crate::combat::goal_attack::ee_combat_attack_of(a).tile[0] as i32 as i64,
        EE_UNITS_CG_ATTACK_TILE_Y => crate::combat::goal_attack::ee_combat_attack_of(a).tile[1] as i32 as i64,
        EE_UNITS_CG_CONVERT => i64::from(crate::combat::goal_attack::ee_combat_attack_of(a).convert != 0),
        EE_UNITS_CG_ATTACK_TARGET => crate::combat::goal_attack::ee_combat_attack_of(a).target as i64,
        EE_UNITS_CG_HEAL_TARGET => crate::combat::goal_heal::ee_combat_heal_target(a) as i64,
        EE_UNITS_CG_PATH_ATTEMPTS => {
            use crate::units::goal_calls::ee_units_goal_set_path_attempts;
            ee_units_goal_set_path_attempts(a, b as i32);
            0
        }
        EE_UNITS_CG_RELOAD_TIMER => {
            use crate::units::cu_body::game::ee_units_cu_body;
            use crate::units::cu_world::EE_UNITS_CU_DO_SET_RANDOM_RELOAD_TIMER;
            ee_units_cu_body(EE_UNITS_CU_DO_SET_RANDOM_RELOAD_TIMER, p(unit), b as i32 as i64, 0, 0);
            0
        }
        _ => return None,
    })
}

/// `unit->mPhysicalModel.GetLocation()`'s 4x4 matrix.
pub(crate) fn cg_location(unit: u64) -> [[f32; 4]; 4] {
    read_world(|w| UnitView::from_world_handle(w, unit).map_or([[0.0; 4]; 4], |u| u.transform_in(w)))
}

/// `unit->SetTransformation(*m, true)` (its x and y are its last column).
pub(crate) fn cg_set_transformation(unit: u64, m: &ee_base::math::types::GeTransformation) {
    crate::units::u12a_small::game::set_transformation_of(unit, &m.m, true);
}

/// `EEQueryRead`'s plain reads of `object`.
pub(crate) fn query_plain_read(w: &crate::World, code: i32, object: u64) -> Option<u32> {
    let o = || UnitView::from_world_handle(w, object);
    Some(match code {
        EE_COMBAT_Q_SCALE => o()?.model_scale_in(w).to_bits(),
        // units round 18: a Rust-owned array of the unit's record
        EE_COMBAT_Q_IGNORED_COUNT => w.units().get_by_handle(object)?.complex.mIgnoredTargets.len() as u32,
        EE_COMBAT_Q_LINE_OF_SIGHT => {
            let o = o()?;
            let sight: f32 = stats_in(w, &o)?.upgrade().fields.mLineOfSight;
            (sight + o.sight()).to_bits()
        }
        EE_COMBAT_Q_CONTACT_X => o()?.contact_location()[0].to_bits(),
        EE_COMBAT_Q_CONTACT_Y => o()?.contact_location()[1].to_bits(),
        EE_COMBAT_Q_CONTACT_Z => o()?.contact_location()[2].to_bits(),
        EE_COMBAT_Q_PROJECTILE_CATEGORY => {
            let class = o()?.class_in(w)?;
            class
                .links()
                .mProjectileClass
                .and_then(|cid| w.class(cid))
                .map_or(EE_COMBAT_Q_NONE, |k| k.fields.mCategory as u32)
        }
        EE_COMBAT_Q_TARGETS_ENEMIES => {
            let b = crate::world::unit_fields::behavior_fields(w.units().get_by_handle(object)?.complex.mBehavior)?;
            u32::from(b.mCanTargetEnemies)
        }
        EE_COMBAT_Q_SPARKS_EFFECT => u32::from(!o()?.class_in(w)?.links().mImpactSparksEffect.is_null()),
        _ => return None,
    })
}

/// The player handle of the unit `unit` (`GetPlayer()`, 0 none).
fn player_of(unit: u64) -> u64 {
    crate::units::rec::unit_player_handle(unit)
}

/// `EEQueryRead`'s statements on the call's context (units round 16): its goal's reads and the cases that were one
/// call of a Rust entry point with the context's unit or class.
pub(crate) fn query_context_read(ctx: &RefCell<QueryContext>, code: i32, object: u64, arg: i32) -> Option<u32> {
    let (unit, goal, class) = {
        let c = ctx.borrow();
        (c.unit, c.goal, c.class)
    };
    Some(match code {
        // units round 20 (fork C): were EEQueryRead's (the unit sets: app unit_sets.rs; the calls' Rust bodies)
        EE_COMBAT_Q_UNIT_SET => read_world(|w| {
            let cid = w.units().get_by_handle(object)?.unit.mUnitClass?;
            let unit_type = w.class(cid)?.fields.mUnitType as u32;
            Some(u32::from(crate::app::unit_sets::contains_in(w, arg as u32 as usize, unit_type)))
        })?,
        EE_COMBAT_Q_PASSABLE => {
            use crate::units::unit_calls::{game::ee_units_unit_call, EE_UNITS_VC_IS_PASSABLE_BY};
            u32::from(ee_units_unit_call(EE_UNITS_VC_IS_PASSABLE_BY, p(object), unit as i64, 0, 0, 0) != 0)
        }
        EE_COMBAT_Q_IGNORED => u32::from(
            crate::units::cu_small::game::ee_units_cu_small(
                crate::units::cu_small::EE_UNITS_CU_S_DO_IS_TARGET_IGNORED,
                p(unit),
                p(object),
                1,
            ) != 0,
        ),
        crate::combat::leaves::EE_COMBAT_Q_WAYPOINTS => {
            read_unit(object, |u| u.waypoints.as_deref().map_or(0, |w| w.len() as u32)).unwrap_or(0)
        }
        crate::combat::reads::EE_COMBAT_Q_PATH_ATTEMPTS => crate::units::goal_obj::goal_path_attempts(goal) as u32,
        EE_COMBAT_Q_TARGETABLE => {
            let class = crate::units::rec::unit_class_handle(object);
            u32::from(crate::units::uu_ffi::ee_units_uu_targetable(if arg != 0 { unit } else { 0 }, class, 0))
        }
        EE_COMBAT_Q_CAN_REACH_UNIT => u32::from(
            crate::units::cu_small::game::ee_units_cu_small(
                crate::units::cu_small::EE_UNITS_CU_S_DO_CAN_REACH_UNIT,
                p(unit),
                p(object),
                0,
            ) != 0,
        ),
        EE_COMBAT_Q_ATTACK_REACHABLE => u32::from(cgq_attack_reachable_from_zero(unit, object)),
        EE_COMBAT_Q_SEEN => u32::from(ee_units_cgq_is_seen_by(object, player_of(unit), true)),
        EE_COMBAT_Q_HIT_DISTANCE_SQUARED => cgq_hit_distance_squared(unit, object, -10000.0, -10000.0).to_bits(),
        EE_COMBAT_Q_IN_RANGE_TO_HIT => {
            u32::from(cgq_world(EE_COMBAT_WORLD_IN_RANGE_TO_HIT, unit, object, 0, None, None) != 0)
        }
        EE_COMBAT_Q_BALLISTIC_HIT => {
            let what = crate::units::uu_body::EE_UNITS_UB_DO_CAN_BALLISTIC_HIT;
            u32::from(crate::units::uu_body::game::ee_units_ub_body(what, unit, object, 0, 0, 0) != 0)
        }
        EE_COMBAT_Q_CONTACT_RANGE => u32::from(cgq_in_contact_range_bits(unit, object, arg)),
        // `EEQueryShotClass(mClass)`: a projectile class, ammunition, a muzzle flash, a shot effect
        EE_COMBAT_Q_SHOT_CLASS => shot_class(class)?,
        _ => return None,
    })
}

/// `EEQueryShotClass(class)`: what FireShot's class has (a projectile class, ammunition, a muzzle flash, a shot
/// effect).
fn shot_class(class: u64) -> Option<u32> {
    crate::combat::world_views::read_class(class, |k| {
        let l = &k.links;
        let uses: bool = k.fields.mUsesAmmunition;
        let has = |b: bool, flag: u32| if b { flag } else { 0 };
        has(l.mProjectileClass.is_some(), EE_COMBAT_SHOT_CLASS_PROJECTILE)
            | has(uses, EE_COMBAT_SHOT_CLASS_AMMUNITION)
            | has(!l.mMuzzleFlashEffect.is_null(), EE_COMBAT_SHOT_CLASS_MUZZLE_FLASH)
            | has(!l.mShotEffect.is_null(), EE_COMBAT_SHOT_CLASS_SHOT_EFFECT)
    })
}

/// `EEQueryHandle`'s statements on the call's context: its goal's attack target.
pub(crate) fn query_context_handle(ctx: &RefCell<QueryContext>, code: i32) -> Option<u64> {
    Some(match code {
        EE_COMBAT_H_TARGET => {
            let goal = ctx.borrow().goal;
            crate::combat::goal_attack::ee_combat_attack_of(goal).target
        }
        _ => return None,
    })
}

/// `EEQueryAct`'s statement `code` on the call's context (units round 20, fork C: was the C++'s IgnoreTarget)
pub(crate) fn query_context_act(ctx: &RefCell<QueryContext>, code: i32, object: u64) -> Option<()> {
    match code {
        EE_COMBAT_A_IGNORE => {
            let what = crate::units::cu_small::EE_UNITS_CU_S_DO_IGNORE_TARGET;
            let unit = ctx.borrow().unit;
            crate::units::cu_small::game::ee_units_cu_small(what, p(unit), p(object), 0);
            Some(())
        }
        _ => None,
    }
}

/// `EEWorldOp`'s statements on the call's context and the ones that were one call of a Rust entry point (units
/// round 16).
pub(crate) fn world_context(
    ctx: &RefCell<QueryContext>,
    code: i32,
    object: u64,
    other: u64,
    a: &mut EeCombatWorldArgs,
) -> Option<u64> {
    let class_h = ctx.borrow().class;
    let class = p(class_h);
    {
        Some(match code {
            EE_COMBAT_W_UE_CLEAR => {
                ctx.borrow_mut().effect = 0;
                0
            }
            EE_COMBAT_W_UE_HAS => u64::from(ctx.borrow().effect != 0),
            // units round 20 (fork C): were EEWorldOp's (the goals' set, the targets' ignore list, the reach, the
            // last attacker's count, the hit: their Rust bodies)
            EE_COMBAT_W_AG_SET_GOAL => {
                let goal = ctx.borrow().attacked_goal;
                crate::units::goals::ee_units_unit_set_goal(object, goal, true, 0);
                0
            }
            EE_COMBAT_W_HELP_SET_GOAL => {
                let goal = ctx.borrow().help_goal;
                crate::units::goals::ee_units_unit_set_goal(object, goal, true, 0);
                0
            }
            EE_COMBAT_W_IS_IGNORED => u64::from(
                crate::units::cu_small::game::ee_units_cu_small(
                    crate::units::cu_small::EE_UNITS_CU_S_DO_IS_TARGET_IGNORED,
                    p(object),
                    p(other),
                    1,
                ) != 0,
            ),
            EE_COMBAT_W_OTHER_CONTINENT => {
                let what = crate::units::cu_world::EE_UNITS_CU_DO_IS_ON_OTHER_CONTINENT_THAN;
                u64::from(crate::units::cu_body::game::ee_units_cu_body(what, p(object), other as i64, 0, 0) != 0)
            }
            EE_COMBAT_W_DEREFERENCE_LAST_ATTACKER => {
                let r = crate::combat::world_views::read_world(|w| {
                    let units = w.units();
                    units.get_by_handle(object).map_or(0, |u| units.handle_of_opt(u.complex.mLastAttacker))
                });
                crate::units::cu_fwd_view::unit_dereference(r);
                0
            }
            crate::combat::damage::EE_COMBAT_W_TAKE_HIT => {
                let owner = crate::units::cu_fwd_view::owner(other);
                let id = crate::combat::world_views::read_player(owner, |pl| pl.rts.mPlayerID as u32).unwrap_or(0);
                crate::units::eu_hit::game::ee_units_eu_take_hit(p(object), p(other), a[0] as i32 as i64, id, 1);
                0
            }
            // units round 20 (fork C): `CreateUnitEffect(object, mEffect, NULL, false, 0, 0)` (world effects.rs)
            EE_COMBAT_W_UE_CREATE => {
                let effect = ctx.borrow().effect;
                crate::units::cu_fwd_view::unit_effect(object, effect, false);
                0
            }
            EE_COMBAT_W_UE_GET => {
                if let Some(effect) = crate::units::cu_world::immunity_graphic(object) {
                    ctx.borrow_mut().effect = effect as u64;
                    1
                } else {
                    0
                }
            }
            EE_COMBAT_W_LAUNCH_STORED_MISSILE => {
                let what = crate::units::ucs_shots::EE_UNITS_UCS_DO_LAUNCH_STORED;
                crate::units::ucs_shots::game::ee_units_ucs_call(what, (class as usize as u64, object), 0, None);
                0
            }
            EE_COMBAT_W_RELOAD => {
                let what = crate::units::cu_world::EE_UNITS_CU_DO_SET_RANDOM_RELOAD_TIMER;
                crate::units::cu_body::game::ee_units_cu_body(what, p(object), a[0] as i32 as i64, 0, 0);
                0
            }
            EE_COMBAT_W_FIND_DROP => {
                let pt = ctx.borrow().point;
                let mut arr = [pt.x, pt.y, pt.z];
                let r = ee_units_cgq_find_drop_location(object, 0, &mut arr);
                ctx.borrow_mut().point = ee_base::math::types::Ge3DPoint { x: arr[0], y: arr[1], z: arr[2] };
                r
            }
            EE_COMBAT_W_LINE_BLOCKED_AT => {
                let mut blocker: u64 = 0;
                let (mut x, mut y): (i32, i32) = (0, 0);
                let blocked =
                    crate::units::uu_line::game::ee_units_lf_line_blocked(object, other, &mut blocker, &mut x, &mut y)
                        != 0;
                a[0] = blocker as i64;
                a[1] = i64::from(x);
                a[2] = i64::from(y);
                u64::from(blocked)
            }
            EE_COMBAT_W_LAUNCH_SHOT | EE_COMBAT_W_LAUNCH_FROM_TURRET => {
                let what = if code == EE_COMBAT_W_LAUNCH_SHOT {
                    crate::units::uc_create::EE_UNITS_UC_DO_LAUNCH_SHOT
                } else {
                    crate::units::uc_create::EE_UNITS_UC_DO_LAUNCH_FROM_TURRET
                };
                let pt = ctx.borrow().point;
                let arr = [pt.x, pt.y, pt.z];
                crate::units::uc_create::game::call(
                    what,
                    [class as usize as u64, object, other],
                    [0, 0],
                    Some(arr),
                    None,
                );
                0
            }
            EE_COMBAT_W_ATTACK_REACHABLE => {
                let [mut x, mut y] = ctx.borrow().tile;
                let r = u64::from(cgq_is_attack_reachable(object, other, &mut x, &mut y));
                ctx.borrow_mut().tile = [x, y];
                r
            }
            crate::combat::leaves::EE_COMBAT_W_NEW_TARGET_NEAR_OLD => {
                let what = crate::units::uu_body::EE_UNITS_UB_DO_FIND_NEW_TARGET_NEAR_OLD;
                crate::units::uu_body::game::ee_units_ub_body(what, object, other, 0, 0, 0);
                0
            }
            EE_COMBAT_W_SEEN_BY_OWNER => u64::from(ee_units_cgq_is_seen_by(object, player_of(other), true)),
            _ => return None,
        })
    }
}

/// `EEWorldOp`'s reads of the call's class (the host's `mClass`) and of the rules (units round 16).
pub(crate) fn world_class_plain(code: i32, class: u64) -> Option<u64> {
    let rules = &crate::tech::civ::rules().combat;
    Some(match code {
        EE_COMBAT_W_HC_SHOT_EFFECT => u64::from(
            crate::combat::world_views::read_class(class, |c| !c.links.mShotEffect.is_null()).unwrap_or(false),
        ),
        // `EEGetRules().mCombat`'s `long`s (the C++ rules mirror the Rust ones: tech::civ::rules)
        EE_COMBAT_W_RULE_MINIMUM_DAMAGE => rules.minimum_damage as i32 as i64 as u64,
        EE_COMBAT_W_RULE_TRAMPLE_DAMAGE => rules.trample_damage as i32 as i64 as u64,
        // and its floats, as their bits (units round 17)
        EE_COMBAT_W_RULE_ELEVATION_STEP => u64::from(rules.elevation_step.to_bits()),
        EE_COMBAT_W_RULE_ALLY_FACTOR => u64::from(rules.ally_factor.to_bits()),
        EE_COMBAT_W_RULE_HERD_ALLY_FACTOR => u64::from(rules.herd_ally_factor.to_bits()),
        EE_COMBAT_W_RULE_TRAMPLE_THRESHOLD => u64::from(rules.trample_threshold.to_bits()),
        EE_COMBAT_W_RULE_DEAD_FOOD_SHARE => u64::from(rules.dead_food_share.to_bits()),
        _ => return None,
    })
}

/// `EEQueryHandle`'s plain reads of `object`.
pub(crate) fn query_plain_handle(code: i32, object: u64) -> Option<u64> {
    match code {
        EE_COMBAT_H_GOAL_TARGET => Some(crate::combat::cg_query::cgq_shot_target(object)),
        crate::combat::leaves::EE_COMBAT_H_ACTIVE_GOAL_TARGET => {
            let goal = read_world(|w| UnitView::from_world_handle(w, object).map(|u| u.active_goal_handle()))?;
            Some(crate::combat::goal_attack::ee_combat_attack_of(goal).target)
        }
        EE_COMBAT_H_TILE_PREV | EE_COMBAT_H_TILE_NEXT => read_unit(object, |u| {
            u.tile_node.map_or(0, |l| if code == EE_COMBAT_H_TILE_NEXT { l.next as u64 } else { l.prev as u64 })
        }),
        EE_COMBAT_H_COMPLEX | EE_COMBAT_H_PREVIOUS_PART | EE_COMBAT_H_OWNER => read_world(|w| {
            let o = UnitView::from_world_handle(w, object);
            if code == EE_COMBAT_H_COMPLEX {
                return Some(o.map_or(0, |u| u.complex_unit_handle_in(w)));
            }
            let u = o?;
            let id = if code == EE_COMBAT_H_OWNER { u.owner_id() } else { u.previous_part_id() };
            Some(id.and_then(|id| w.units().handle_of(id)).unwrap_or(0))
        }),
        _ => None,
    }
}

/// `EEQueryAct`'s one-member stores on `object`.
pub(crate) fn query_plain_act(code: i32, object: u64, arg: i32) -> Option<()> {
    write_unit(object, |u| {
        let cx = &mut u.complex;
        match code {
            EE_COMBAT_A_FIRING_HIGH => cx.mIsFiringHigh = true,
            EE_COMBAT_A_WEAPON_TAG => cx.mWeaponTagPoint = arg as u32,
            _ => return None,
        }
        Some(())
    })?
}

/// `EEWorldOp`'s plain statements (`object`, `other` the handles, `args` the block).
pub(crate) fn world_plain(code: i32, object: u64, other: u64, args: &EeCombatWorldArgs) -> Option<u64> {
    let bits = |v: f32| u64::from(v.to_bits());
    let long = |v: i32| v as i64 as u64;
    {
        Some(match code {
            // units round 18: the ignored targets are a Rust-owned array of the unit's record (was a deque)
            EE_COMBAT_W_IGN_TILE_X
            | EE_COMBAT_W_IGN_TILE_Y
            | EE_COMBAT_W_IGN_FROM_X
            | EE_COMBAT_W_IGN_FROM_Y
            | EE_COMBAT_W_IGN_UNIT_ID
            | EE_COMBAT_W_IGN_TIME => {
                let i = args[0] as usize;
                read_unit(object, |u| {
                    let ign = &u.complex.mIgnoredTargets;
                    match code {
                        EE_COMBAT_W_IGN_TILE_X => long(ign[i].mTileX),
                        EE_COMBAT_W_IGN_TILE_Y => long(ign[i].mTileY),
                        EE_COMBAT_W_IGN_FROM_X => long(ign[i].mFromX),
                        EE_COMBAT_W_IGN_FROM_Y => long(ign[i].mFromY),
                        EE_COMBAT_W_IGN_UNIT_ID => u64::from(ign[i].mUnitID),
                        _ => u64::from(ign[i].mTime),
                    }
                })?
            }
            EE_COMBAT_W_IGN_ERASE_TO_END
            | EE_COMBAT_W_IGN_ERASE_RANGE
            | EE_COMBAT_W_IGN_PUSH_FRONT
            | EE_COMBAT_W_IGN_SET_TILE_X
            | EE_COMBAT_W_IGN_SET_TILE_Y
            | EE_COMBAT_W_IGN_SET_FROM_X
            | EE_COMBAT_W_IGN_SET_FROM_Y
            | EE_COMBAT_W_IGN_SET_UNIT_ID
            | EE_COMBAT_W_IGN_SET_TIME
            | EE_COMBAT_W_IGNORED_TIME => {
                let i = args[0] as usize;
                write_unit(object, |u| {
                    let ign = &mut u.complex.mIgnoredTargets;
                    match code {
                        EE_COMBAT_W_IGN_ERASE_TO_END => {
                            ign.truncate(i);
                            0
                        }
                        EE_COMBAT_W_IGN_ERASE_RANGE => {
                            drop(ign.drain(i..args[1] as usize));
                            0
                        }
                        EE_COMBAT_W_IGN_PUSH_FRONT => {
                            ign.insert(0, crate::world::unit_fields::EeUnitsIgnoredTarget::default());
                            0
                        }
                        EE_COMBAT_W_IGNORED_TIME => {
                            ign[i].mTime = args[1] as u32;
                            0
                        }
                        _ => {
                            let front = &mut ign[0];
                            match code {
                                EE_COMBAT_W_IGN_SET_TILE_X => front.mTileX = args[0] as i32,
                                EE_COMBAT_W_IGN_SET_TILE_Y => front.mTileY = args[0] as i32,
                                EE_COMBAT_W_IGN_SET_FROM_X => front.mFromX = args[0] as i32,
                                EE_COMBAT_W_IGN_SET_FROM_Y => front.mFromY = args[0] as i32,
                                EE_COMBAT_W_IGN_SET_UNIT_ID => front.mUnitID = args[0] as u32,
                                _ => front.mTime = args[0] as u32,
                            }
                            0
                        }
                    }
                })?
            }
            EE_COMBAT_W_HAS_LAST_ATTACKER => read_unit(object, |u| u64::from(u.complex.mLastAttacker.is_some()))?,
            EE_COMBAT_W_CLEAR_LAST_ATTACKER => {
                write_unit(object, |u| {
                    u.complex.mLastAttacker = None;
                })?;
                0
            }
            EE_COMBAT_W_HC_CATEGORY
            | EE_COMBAT_W_HC_SPECIAL_ATTACK
            | EE_COMBAT_W_HC_LAUNCHER
            | EE_COMBAT_W_HC_UPGRADE_AREA
            | EE_COMBAT_W_HC_CLASS_ATTACK
            | EE_COMBAT_W_HC_CLASS_AREA
            | EE_COMBAT_W_HC_CLASS_AMMO
            | EE_COMBAT_W_HC_CLASS_WEAPON
            | EE_COMBAT_W_HC_CLASS_CATEGORY
            | EE_COMBAT_W_HC_CLASS_FRIENDLY
            | EE_COMBAT_W_RING_TILE_X
            | EE_COMBAT_W_RING_TILE_Y
            | EE_COMBAT_W_RING_TILE_SIZE => read_world(|w| {
                let u = || UnitView::from_world_handle(w, object);
                let o = || UnitView::from_world_handle(w, other);
                let k = || ClassView::from_world_handle(w, args[0] as u64);
                Some(match code {
                    EE_COMBAT_W_HC_CATEGORY => u()?.class_in(w)?.category(),
                    EE_COMBAT_W_HC_SPECIAL_ATTACK => u64::from(u()?.complex_fields().mIsSpecialAttack),
                    EE_COMBAT_W_HC_LAUNCHER => {
                        u()?.launcher_class_id().and_then(|id| w.unit_classes().handle_at(id.index())).unwrap_or(0)
                    }
                    EE_COMBAT_W_HC_UPGRADE_AREA => {
                        bits(StatsView::from_world_handle(w, args[0] as u64)?.upgrade().fields.mAreaEffect)
                    }
                    EE_COMBAT_W_HC_CLASS_ATTACK => bits(k()?.unit_class().fields.mAttack as f32),
                    EE_COMBAT_W_HC_CLASS_AREA => bits(k()?.unit_class().fields.mAreaEffect),
                    EE_COMBAT_W_HC_CLASS_AMMO => long(k()?.unit_class().fields.mAmmoType),
                    EE_COMBAT_W_HC_CLASS_WEAPON => long(k()?.unit_class().fields.mWeapon),
                    EE_COMBAT_W_HC_CLASS_CATEGORY => k()?.category(),
                    EE_COMBAT_W_HC_CLASS_FRIENDLY => bits(k()?.unit_class().fields.mFriendlyDamageFactor),
                    EE_COMBAT_W_RING_TILE_X => o()?.tile_xy().0 as u64,
                    EE_COMBAT_W_RING_TILE_Y => o()?.tile_xy().1 as u64,
                    EE_COMBAT_W_RING_TILE_SIZE => o()?.class_in(w)?.tile_size() as u64,
                    _ => return None,
                })
            })?,
            EE_COMBAT_W_ACTION_CHANGED => {
                let class = read_world(|w| Some(UnitView::from_world_handle(w, object)?.class_in(w)?.handle()))?;
                let w = crate::units::uck_kinds::EE_UNITS_UCK_DO_ACTION_CHANGED;
                crate::units::uck_kinds::game::ee_units_uck_call(w, p(class), p(object), 0, 0, 0, 0.0);
                0
            }
            EE_COMBAT_W_START_ACTION => {
                crate::units::cu_body::game::ee_units_cu_body(
                    crate::units::cu_body::EE_UNITS_CU_DO_START_ACTION,
                    p(object),
                    args[0] as u32 as i32 as i64,
                    0,
                    0,
                );
                0
            }
            EE_COMBAT_W_IGNORE => {
                let w = crate::units::cu_small::EE_UNITS_CU_S_DO_IGNORE_TARGET;
                crate::units::cu_small::game::ee_units_cu_small(w, p(object), p(other), 0);
                0
            }
            _ => return None,
        })
    }
}
