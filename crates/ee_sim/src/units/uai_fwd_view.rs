//! EEUnitAI.cpp's hosts' statements that were one call of a unit, class or goal member whose inline body is one call
//! of a Rust entry point (the units' lane, round 17, fork B): the trigger host's (`ee_units_cls_cond_host`: the
//! conditions, the unit AI's statements, AIStep's calls) and the update and `ActionChanged` host's
//! (`ee_units_upd_read`, `ee_units_upd_act`) answered here with the entry point the member called, before the C++
//! host is asked; their cases left the switches. As the members: a `long` truncated, an `unsigned long`
//! zero-extended, a bool 0 or 1; the inline setters (`SetOpenFraction`, `SetHeight`) store when the value differs.

#![cfg(not(test))]
// `c_long` is 32 bits on Windows and 64 elsewhere: the casts are needed there
#![allow(clippy::unnecessary_cast)]

use std::ffi::c_void;
use std::ptr::null_mut;
use std::sync::atomic::{AtomicBool, Ordering};

use crate::units::actions::*;
use crate::units::ai::{EE_UNITS_AI_H_ACTION_CHANGED, EE_UNITS_AI_H_START_ACTION};
use crate::units::cls_condition::{
    EeUnitsCondIo, EE_UNITS_COND_CAN_BE_ATTACKED, EE_UNITS_COND_CAN_CONVERT, EE_UNITS_COND_DAMAGE_FACTOR,
    EE_UNITS_COND_DISTANCE_3D, EE_UNITS_COND_ENEMY_IN_RANGE, EE_UNITS_COND_HIT_DISTANCE, EE_UNITS_COND_MAX_VELOCITY,
};
use crate::units::cu_body::EE_UNITS_CU_DO_START_ACTION;
use crate::units::cu_world::EE_UNITS_CU_DO_FIND_PASSENGER;
use crate::units::rec::{with_unit, with_unit_mut};
use crate::units::uai_cond::{
    EE_UNITS_UAI_ATTACK_GOAL, EE_UNITS_UAI_ATTACK_TARGET, EE_UNITS_UAI_CAN_CONVERT, EE_UNITS_UAI_CITIZEN_QUEUE_SIZE,
    EE_UNITS_UAI_CONVERT_ATTACK, EE_UNITS_UAI_CONVERT_FLAG, EE_UNITS_UAI_FIND_NEARBY_TARGET,
    EE_UNITS_UAI_FIND_PASSENGER, EE_UNITS_UAI_FIND_TARGET_NEAR, EE_UNITS_UAI_GOAL_FORCED_MOVE,
    EE_UNITS_UAI_IS_LAND_BUILDING, EE_UNITS_UAI_NEW_ATTACK, EE_UNITS_UAI_NEW_BUILD_REPAIR, EE_UNITS_UAI_NOTICE_FOREIGN,
    EE_UNITS_UAI_SET_GOAL, EE_UNITS_UAI_WORLD_UNIT,
};
use crate::units::upd_entry::EeUnitsUpdateContext;
use crate::units::upd_split::*;
use crate::units::update::{
    EE_UNITS_UPD_CONTINUE_PRODUCTION, EE_UNITS_UPD_DONE, EE_UNITS_UPD_GOAL_WORK, EE_UNITS_UPD_HIDE_CONVERSION_EFFECTS,
    EE_UNITS_UPD_REFRESH_SOUND, EE_UNITS_UPD_REGENERATE_POWER, EE_UNITS_UPD_ROTTING, EE_UNITS_UPD_R_IS_PRIEST,
    EE_UNITS_UPD_TURRETS,
};
use crate::world::unit_fields::bool_byte;

fn p(h: u64) -> *mut c_void {
    std::ptr::with_exposed_provenance_mut(h as usize)
}

fn ptr_const<T>(h: u64) -> *const T {
    std::ptr::with_exposed_provenance(h as usize)
}

fn ptr_mut<T>(h: u64) -> *mut T {
    std::ptr::with_exposed_provenance_mut(h as usize)
}

/// `mUnitClass`
pub(crate) fn class_of(unit: u64) -> u64 {
    crate::units::rec::unit_class_handle(unit)
}

/// `class->ActionChanged(unit)` (its inline body's one call)
pub(crate) fn action_changed(class: u64, unit: u64) -> i64 {
    crate::units::uck_kinds::game::call(
        crate::units::uck_kinds::EE_UNITS_UCK_DO_ACTION_CHANGED,
        [class, unit, 0],
        [0, 0],
        0.0,
    );
    0
}

pub(crate) fn cu_body(stmt: i32, unit: u64, args: [i64; 2]) -> i64 {
    // SAFETY: live complex unit handle
    crate::units::cu_body::game::ee_units_cu_body(stmt, p(unit), args[0], args[1], 0)
}

/// `unit->StartAction(action)`
pub(crate) fn start_action(unit: u64, action: i64) -> i64 {
    cu_body(EE_UNITS_CU_DO_START_ACTION, unit, [action as i32 as i64, 0]);
    0
}

/// `unit->FindPassenger(id)`
pub(crate) fn find_passenger(unit: u64, id: u32) -> i64 {
    cu_body(EE_UNITS_CU_DO_FIND_PASSENGER, unit, [id as i64, 0])
}

/// `unit->GetNextWaypointPoint(*point)`
pub(crate) fn next_waypoint_point(unit: u64, point: &mut [f32; 3]) -> i64 {
    match crate::units::waypoints::with_list(unit, |l| l.path_start()).flatten() {
        Some((p, _)) => {
            *point = p;
            0
        }
        None => i64::from(crate::units::waypoints::EE_UNITS_WAYPOINTS_NONE),
    }
}

/// `unit->DistanceSquared3D(point)`
fn distance_3d(unit: u64, point: [f32; 3]) -> f32 {
    crate::units::uc_rest::game::call_f(crate::units::uc_rest::EE_UNITS_UC_DO_R_DISTANCE_3D, [0, unit, 0], point)
}

thread_local! {
    /// `ee_units_cls_cond_host`'s `sCondPoint` (drop location and ground point).
    static COND_POINT: std::cell::Cell<[f32; 3]> = const { std::cell::Cell::new([0.0; 3]) };
}

/// EECanConvert's out flag between the trigger host's CAN_CONVERT and CONVERT_FLAG (EEUnitAI.cpp's `sCondFlag`)
static CONVERT_FLAG: AtomicBool = AtomicBool::new(false);

/// `player->NoticeForeignUnit(unit)`: a player meets another when it first sees a unit of a non-gaia player.
pub(crate) fn notice_foreign(player: u64, unit: u64) {
    let owner = crate::units::cu_fwd_view::owner(unit);
    let non_gaia = crate::units::rec::with_player(owner, |p| p.id() != 0).unwrap_or(false);
    if non_gaia {
        crate::units::rec::with_player_mut(player, |p| {
            if p.saved.mCombatState == 0 {
                p.saved.mCombatState = 1;
            }
        });
    }
}

/// `EEDamageFactor(row, column)`
fn damage_factor(row: i32, column: i32) -> f32 {
    crate::combat::damage_table::ee_combat_damage_factor(row, column)
}

/// `goal` when it is a goal of `kind` (the C++ `EERustGoalCast`), else 0
pub(crate) fn goal_of_kind(goal: usize, kind: u8) -> usize {
    if goal != 0 && crate::units::goal_obj::goal_kind_at(goal) == kind {
        goal
    } else {
        0
    }
}

/// `EEUGRust::NewAttackUnit(attacker, target, arg, false)`
pub(crate) fn new_attack(attacker: u64, target: u64, arg: bool) -> usize {
    crate::units::goal_spec::make(&crate::units::goal_spec::GoalPlan {
        kind: 2,
        arg,
        op: crate::combat::goal_dispatch::EE_COMBAT_GOAL_NEW_ATTACK,
        a: attacker,
        b: target,
        i: [0; 4],
        f: [0.0; 4],
        group_movement: None,
    }) as usize
}

thread_local! {
    /// `ee_units_cls_cond_host`'s sunk-test locals (`sCondSunkPosition`, `sCondSunkTransformation`, `sCondSunkBox`).
    static COND_SUNK_POS: std::cell::Cell<[f32; 3]> = const { std::cell::Cell::new([0.0; 3]) };
    static COND_SUNK_XFORM: std::cell::Cell<ee_base::math::types::GeTransformation> =
        const { std::cell::Cell::new(ee_base::math::types::GeTransformation::IDENTITY) };
    static COND_SUNK_TOP_Z: std::cell::Cell<f32> = const { std::cell::Cell::new(0.0) };
}

/// The answer of the trigger host's statement `op` when its member's body is Rust (None: the host's).
pub(crate) fn cond_fwd(op: i32, a: u64, b: u64, c: i64, d: i64, mut io: Option<&mut EeUnitsCondIo>) -> Option<i64> {
    // SAFETY: the host's contract: each statement calls the member's Rust body on live objects, as its C++ did
    unsafe {
        Some(match op {
            // `gWorld.mMap->mTerrainMesh->GetIsValidTile(c, d)` (sim round 1)
            crate::units::uai_cond::EE_UNITS_UAI_VALID_TILE => {
                crate::units::host_fwd::world_mesh_q(crate::units::host_fwd::MAP_Q_VALID_TILE, c, d)
            }
            crate::units::uai_cond::EE_UNITS_UAI_FIND_DROP => {
                let mut pt = COND_POINT.get();
                let res = crate::combat::cg_query::ee_units_cgq_find_drop_location(a, 0, &mut pt);
                COND_POINT.set(pt);
                res as i64
            }
            crate::units::uai_cond::EE_UNITS_UAI_POINT => {
                io.as_mut()?.p = COND_POINT.get();
                0
            }
            crate::units::uai_cond::EE_UNITS_UAI_CLEAR_POINT => {
                COND_POINT.set([0.0; 3]);
                0
            }
            crate::units::uai_cond::EE_UNITS_UAI_GROUND_POINT => {
                let input = io.as_ref()?.p;
                let pt = (crate::host::game().ee_units_map_ground_point)(0, input);
                COND_POINT.set(pt);
                0
            }
            crate::units::uai_cond::EE_UNITS_UAI_POINT_Z => {
                io.as_mut()?.f = COND_POINT.get()[2];
                0
            }
            crate::units::uai_cond::EE_UNITS_UAI_STRAY => {
                let m = crate::units::host_fwd::unit_transform(a);
                let (tx, ty, height) = with_unit(a, |u| (u.rts.mTileX, u.rts.mTileY, u.complex.mHeight))?;
                let pt = ee_base::math::types::Ge3DPoint { x: tx as f32 + 0.5, y: ty as f32 + 0.5, z: height };
                let dist = ee_base::math::types::GeTransformation { m }.distance_to_point(pt);
                let max = f32::from_bits(crate::units::host_fwd::world_float(
                    ee_data::world_constants::EEWorldConstant::kWorldTileStrayDistance as u32,
                    false,
                ) as u32);
                i64::from(dist > max)
            }
            EE_UNITS_COND_DISTANCE_3D => {
                let io = io.as_mut()?;
                io.f = distance_3d(a, io.p);
                0
            }
            // units round 22 (were the C++ host's): the computer player's and the default attack response range
            crate::units::uai_cond::EE_UNITS_UAI_CP_RESPONSE_RANGE => {
                let player = crate::units::rec::unit_player_handle(a);
                let t = crate::world::WorldRead::begin();
                let cp = crate::world::view::PlayerView::of(&t, player)?.computer_player_handle();
                io.as_mut()?.f = (*crate::cp::player_game::ee_cp_pl_fields(cp)).mMaxAttackResponseRange;
                0
            }
            crate::units::uai_cond::EE_UNITS_UAI_DEFAULT_RESPONSE_RANGE => {
                io.as_mut()?.f = ee_data::tables::cp_behavior(48).mFloatValue;
                0
            }
            // units round 21 (fork E): `mBehavior->CanMoveFreely(a)`; `gPhysics->GetRandom(p[0], p[1])` (floats)
            crate::units::cls_condition::EE_UNITS_COND_MOVE_FREELY => {
                i64::from(crate::combat::cg_context::moves_freely(a)?)
            }
            crate::units::uai_cond::EE_UNITS_UAI_RANDOM => {
                let io = io.as_mut()?;
                io.f = crate::units::uc_view::physics_generate() * (io.p[1] - io.p[0]) + io.p[0];
                0
            }
            // units round 21 (fork E): `gWorld.mMap->GetTile(c, d)` is a space tile
            crate::units::uai_cond::EE_UNITS_UAI_SPACE_TILE => crate::units::goal_fwd_view::world_map(|m| {
                i64::from(m.tile(c as i32 as i64, d as i32 as i64).is_some_and(|t| t.terrain_type() == 12))
            }),
            // units round 21 (fork G): `((EEHerd*)b)->GetAnimal()`'s group attack, parental vengeance, group flee
            crate::units::uai_cond::EE_UNITS_UAI_HERD_GROUP_ATTACK => {
                i64::from((*crate::cp::herd_world::herd_animal(b)).mHasGroupAttack)
            }
            crate::units::uai_cond::EE_UNITS_UAI_HERD_PARENTAL => {
                i64::from((*crate::cp::herd_world::herd_animal(b)).mHasParentalVengeance)
            }
            crate::units::uai_cond::EE_UNITS_UAI_HERD_GROUP_FLEE => {
                i64::from((*crate::cp::herd_world::herd_animal(b)).mHasGroupFlee)
            }
            // units round 21 (fork G): `gUnitAIWaitScale` (0x4c2374: 4000, which nothing writes)
            crate::units::uai_cond::EE_UNITS_UAI_WAIT_SCALE => 4000,
            // units round 21 (fork G): `EEGetConversionCost(a)` (uc_host_fwd.rs)
            crate::units::cls_condition::EE_UNITS_COND_CONVERSION_COST => crate::units::uc_host_fwd::conversion_cost(a),
            EE_UNITS_UAI_CONVERT_ATTACK => i64::from(crate::combat::goal_attack::ee_combat_attack_of(b).convert != 0),
            EE_UNITS_UAI_FIND_PASSENGER => find_passenger(a, c as u32),
            EE_UNITS_AI_H_START_ACTION => start_action(a, c),
            EE_UNITS_AI_H_ACTION_CHANGED => action_changed(class_of(a), a),
            // units round 20 (fork C): the target's class's IsLandBuilding (uck_dispatch.rs); the record's queue
            EE_UNITS_UAI_IS_LAND_BUILDING => crate::units::cu_fwd_view::class_test(
                crate::units::cls_dispatch::EE_UNITS_BODY_IS_LAND_BUILDING,
                class_of(b),
            ),
            // units round 21 (fork B): the trigger host's one-call statements
            EE_UNITS_COND_CAN_BE_ATTACKED => {
                let class = &(*ptr_const::<crate::world::UnitClass>(b)).fields;
                i64::from(bool_byte(std::ptr::addr_of!(class.mIsFlare)) == 0)
            }
            EE_UNITS_COND_DAMAGE_FACTOR => {
                io.as_mut()?.f = damage_factor(c as i32 as i32, d as i32 as i32);
                0
            }
            EE_UNITS_COND_HIT_DISTANCE => {
                io.as_mut()?.f = crate::combat::cg_query::cgq_hit_distance_squared(a, b, -10000.0, -10000.0);
                0
            }
            EE_UNITS_COND_ENEMY_IN_RANGE => i64::from(crate::combat::cg_query::cgq_is_enemy_within_range(a)),
            EE_UNITS_COND_MAX_VELOCITY => {
                io.as_mut()?.f =
                    crate::units::pm_flight::unit_rate(a, crate::units::pm_flight::EE_UNITS_PM_RATE_MAX_VELOCITY);
                0
            }
            // `ee_units_ucp_can_convert(a, b, &flag)`; the flag (EECanConvert's out) read by CONVERT_FLAG
            EE_UNITS_COND_CAN_CONVERT | EE_UNITS_UAI_CAN_CONVERT => {
                let mut flag = CONVERT_FLAG.load(Ordering::Relaxed);
                let r = crate::units::ucp_people::game::ee_units_ucp_can_convert(p(a), p(b), &mut flag);
                CONVERT_FLAG.store(flag, Ordering::Relaxed);
                i64::from(r)
            }
            EE_UNITS_UAI_CONVERT_FLAG => i64::from(CONVERT_FLAG.load(Ordering::Relaxed)),
            EE_UNITS_UAI_NOTICE_FOREIGN => {
                notice_foreign(crate::units::cu_fwd_view::owner(a), b);
                0
            }
            EE_UNITS_UAI_GOAL_FORCED_MOVE => {
                i64::from(crate::units::goal_calls::ee_units_location_goal_of(b).forced_move)
            }
            EE_UNITS_UAI_FIND_TARGET_NEAR => {
                let f = io.as_ref()?.f.to_bits() as i64;
                let w = crate::units::uu_body::EE_UNITS_UB_DO_FIND_TARGET_NEAR;
                crate::units::uu_body::game::ee_units_ub_body(w, a, 0, c as i32 as i64, d as i32 as i64, f)
            }
            EE_UNITS_UAI_FIND_NEARBY_TARGET => {
                let w = crate::units::uu_body::EE_UNITS_UB_DO_FIND_NEARBY_TARGET;
                crate::units::uu_body::game::ee_units_ub_body(w, a, 0, 0, 0, 0)
            }
            EE_UNITS_UAI_NEW_ATTACK => new_attack(a, b, false) as i64,
            EE_UNITS_UAI_SET_GOAL => {
                crate::units::goals::ee_units_unit_set_goal(a, b, c != 0, 0);
                0
            }
            // `EEUGRust::NewBuildRepair(theUnit->GetPlayer(), b, true)`
            EE_UNITS_UAI_NEW_BUILD_REPAIR => {
                let op = crate::units::rust_goal::EE_UNITS_GOAL_NEW_BUILD;
                let owner = crate::units::cu_fwd_view::owner(a);
                crate::units::goal_calls::ee_units_goal_new_io(4, true, op, owner, b, None) as usize as i64
            }
            EE_UNITS_UAI_ATTACK_GOAL => {
                let goal =
                    with_unit(a, |u| u.complex.mGoalState.map_or(0, crate::ids::GoalId::to_raw) as usize).unwrap_or(0);
                goal_of_kind(goal, 2) as i64
            }
            EE_UNITS_UAI_ATTACK_TARGET => crate::combat::goal_attack::ee_combat_attack_of(b).target as i64,
            EE_UNITS_UAI_WORLD_UNIT => crate::world::game_hooks::world_unit(c as u32 as u32) as i64,
            EE_UNITS_UAI_CITIZEN_QUEUE_SIZE => with_unit(a, |u| u.complex.mCitizenBuildQueue.len() as i64).unwrap_or(0),
            crate::units::cls_condition::EE_UNITS_COND_FRAME_COUNT => {
                let model = crate::units::host_fwd::unit_model(a);
                let anim = with_unit(a, |u| u.complex.mAnimation as usize).unwrap_or(0);
                (*crate::units::rec::graphic(model)).mFrameCounts[anim] as i64
            }
            crate::units::cls_condition::EE_UNITS_COND_SUNK_POSITION => {
                let pos = crate::units::host_fwd::unit_position(a);
                COND_SUNK_POS.with(|cell| cell.set(pos));
                0
            }
            crate::units::cls_condition::EE_UNITS_COND_SUNK_LOCATE => {
                let gm = crate::units::host_fwd::unit_pm_model(a);
                let frame = crate::units::host_fwd::unit_frame(a);
                let mut internal = [[0.0f32; 4]; 4];
                (crate::host::game().ee_units_gemod_internal_transform)(gm, frame, &mut internal);
                let loc = ee_base::math::types::GeTransformation { m: crate::units::host_fwd::unit_transform(a) };
                let applied = loc.compose(&ee_base::math::types::GeTransformation { m: internal });
                COND_SUNK_XFORM.with(|cell| cell.set(applied));
                0
            }
            crate::units::cls_condition::EE_UNITS_COND_SUNK_SCALE => {
                let s = crate::units::host_fwd::unit_scale(a);
                COND_SUNK_XFORM.with(|cell| {
                    let mut t = cell.get();
                    t.scale(s, s, s);
                    cell.set(t);
                });
                0
            }
            crate::units::cls_condition::EE_UNITS_COND_SUNK_SET_X => {
                let pos = COND_SUNK_POS.with(|cell| cell.get());
                COND_SUNK_XFORM.with(|cell| {
                    let mut t = cell.get();
                    t.m[0][3] = pos[0];
                    cell.set(t);
                });
                0
            }
            crate::units::cls_condition::EE_UNITS_COND_SUNK_SET_Y => {
                let pos = COND_SUNK_POS.with(|cell| cell.get());
                COND_SUNK_XFORM.with(|cell| {
                    let mut t = cell.get();
                    t.m[1][3] = pos[1];
                    cell.set(t);
                });
                0
            }
            crate::units::cls_condition::EE_UNITS_COND_SUNK_SET_Z => {
                let pos = COND_SUNK_POS.with(|cell| cell.get());
                COND_SUNK_XFORM.with(|cell| {
                    let mut t = cell.get();
                    t.m[2][3] = pos[2];
                    cell.set(t);
                });
                0
            }
            crate::units::cls_condition::EE_UNITS_COND_SUNK_BOX => {
                let gm = crate::units::host_fwd::unit_pm_model(a);
                let frame = crate::units::host_fwd::unit_frame(a);
                let t = COND_SUNK_XFORM.with(|cell| cell.get());
                let z = (crate::host::game().ee_units_gemod_box_transform_top_z)(gm, frame, &t.m);
                COND_SUNK_TOP_Z.with(|cell| cell.set(z));
                0
            }
            crate::units::cls_condition::EE_UNITS_COND_SUNK_TOP_Z => {
                io?.f = COND_SUNK_TOP_Z.with(|cell| cell.get());
                0
            }
            _ => return None,
        })
    }
}

/// `unit->mGoalState->Call(op, unit)` (`Work`, `Step`, the face-yaw call)
fn goal_state_call(unit: u64, op: i32) -> i64 {
    let goal = with_unit(unit, |u| u.complex.mGoalState.map_or(0, crate::ids::GoalId::to_raw)).unwrap_or(0);
    crate::units::goal_obj::invoke(goal, op, (unit, 0))
}

/// The update host's read `code` of the context's class and unit when it is one Rust call (None: the C++ host's).
pub(crate) fn upd_read_fwd(ctx: &EeUnitsUpdateContext, code: i32) -> Option<i64> {
    let class = ctx.mClass as usize as u64;
    Some(match code {
        EE_UNITS_UPD_R_IS_PRIEST => {
            i64::from(crate::units::uc_is::ee_units_uc_is(class, crate::units::uc_is::EE_UNITS_UC_IS_PRIEST))
        }
        // the calamity manager's `IsCalamityActive(0x17)`
        crate::units::update::EE_UNITS_UPD_R_CALAMITY_CAMOUFLAGE => {
            i64::from((crate::host::game().ee_units_g_calamity_active)(0x17))
        }
        // units round 21 (fork E): `gPhysics->GetRandom()` (its bits)
        EE_UNITS_ACT_R_RANDOM => i64::from(crate::units::uc_view::physics_generate().to_bits()),
        crate::units::update::EE_UNITS_UPD_R_WORK_TIME_FACTOR => {
            i64::from(crate::units::host_fwd::game_variant_fields().mWorkTimeFactor.to_bits())
        }
        _ => return None,
    })
}

/// The update host's operation `code` of the context's class and unit when it is one Rust call (None: the C++
/// host's).
///
/// # Safety
/// `ctx` is a sequence's live `EEUpdateContext`; `a` the case's object or value.
pub(crate) fn upd_act_fwd(ctx: &mut EeUnitsUpdateContext, code: i32, a: i64, b: i64) -> Option<i64> {
    let x = std::ptr::from_mut(ctx);
    // SAFETY: the caller's contract; each call is the C++ case's, on the same live objects
    unsafe {
        let (class, unit) = ((*x).mClass as usize as u64, (*x).mUnit as usize as u64);
        Some(match code {
            crate::units::actions::EE_UNITS_ACT_PLACE_TRACK_DECAL => {
                (crate::host::game().ee_gamecpp_fx_place_track_decal)(p(unit));
                0
            }
            crate::units::update::EE_UNITS_UPD_SAVED_GROUPS_RESET => {
                let player = crate::units::rec::unit_player_handle(unit);
                crate::units::player_stats::player_record(player, 1, 7, 1);
                0
            }
            EE_UNITS_UPD_X_QUEUE_TAKEOFF => {
                let airport = a as u64;
                let player = crate::units::rec::unit_player_handle(airport);
                let idx = (*crate::units::rec::class(airport)).mAirTrafficType as usize - 1;
                let atc = (*crate::units::player_objects::objects_of(player)).mAirTraffic[idx].as_ptr();
                crate::units::atc::host_queue_request(atc, p(unit), p(airport), 0);
                0
            }
            EE_UNITS_UPD_X_PLAY_SAMPLE => {
                let fp = ptr_const::<f32>(b as u64);
                (crate::host::game().ee_units_snd_play_sample)(p(a as u64), *fp, *fp.add(1), *fp.add(2), false, true);
                0
            }
            EE_UNITS_UPD_X_GATE_SOUND => {
                (crate::host::game().ee_units_snd_get)(crate::game_ids::EESoundID::kSoundGate as u32) as usize as i64
            }
            EE_UNITS_UPD_X_PLAY_SOUND => {
                let fp = ptr_const::<f32>(b as u64);
                (crate::host::game().ee_units_snd_play)(p(a as u64), *fp, *fp.add(1), *fp.add(2));
                0
            }
            crate::units::actions::EE_UNITS_ACT_RANDOM_ANIMATION_TIME => {
                let model = crate::units::host_fwd::unit_stats_model(unit) as u64;
                let anim = with_unit(unit, |u| u.complex.mAnimation as usize).unwrap_or(0);
                let hold = (*crate::units::rec::graphic(model)).mHoldTimes[anim] as i32;
                let t = crate::units::uc_view::physics_random_range(0, hold) as u32;
                with_unit_mut(unit, |u| u.complex.mAnimationTime = t);
                0
            }
            // units round 21 (fork E): `ee_rts_player_kill_unit(unit->mPlayer, a, false)`
            EE_UNITS_UPD_X_KILL_UNIT => {
                let player = std::ptr::with_exposed_provenance_mut::<c_void>(
                    crate::units::rec::unit_player_handle(unit) as usize,
                );
                (crate::host::game().ee_rts_player_kill_unit)(player, p(a as u64), false);
                0
            }
            EE_UNITS_UPD_REGENERATE_POWER => {
                crate::units::cls_status_host::ee_units_st_power(class, unit);
                0
            }
            // `GetLastLinked(unit)->SetOpenFraction(a's float)`
            EE_UNITS_UPD_X_LINKED_OPEN_FRACTION => {
                let w = crate::units::uc_rest::EE_UNITS_UC_DO_R_LAST_LINKED;
                let linked = crate::units::uc_rest::game::call(w, (class, 0), (unit, 0, 0));
                if linked == 0 {
                    return None;
                }
                let v = f32::from_bits(a as u32);
                with_unit_mut(linked as u64, |u| {
                    if u.complex.mOpenFraction != v {
                        u.complex.mOpenFraction = v;
                    }
                });
                0
            }
            EE_UNITS_UPD_X_ACTION_CHANGED_OF => action_changed(class_of(a as u64), a as u64),
            EE_UNITS_ACT_CLOAK_CHAIN => {
                crate::units::player_rest::game::ee_units_cloak_chain(unit, 1, true);
                0
            }
            EE_UNITS_ACT_MOVE_TO_TILE_CENTRE => {
                let w = crate::units::uc_create::EE_UNITS_UC_DO_MOVE_TO_TILE_CENTRE;
                crate::units::uc_create::game::call(w, [class, unit, 0], [0, 0], None, None);
                0
            }
            EE_UNITS_ACT_FLEE => {
                crate::units::cls_move_host::ee_units_mv_flee(class, unit);
                0
            }
            EE_UNITS_ACT_FIND_PATH => {
                crate::units::cls_move_host::ee_units_mv_find_path(class, unit);
                0
            }
            EE_UNITS_UPD_X_FIND_STORAGE => {
                crate::units::ucn_noted::ee_units_ucn_find_storage(class, unit, a != 0) as i64
            }
            EE_UNITS_UPD_X_EXITING_PASSENGER => {
                let exiting = with_unit(unit, |u| u.complex.mExitingUnitID as u32).unwrap_or(0);
                find_passenger(unit, exiting)
            }
            EE_UNITS_UPD_X_NEXT_WAYPOINT_POINT => next_waypoint_point(unit, &mut *ptr_mut::<[f32; 3]>(a as u64)),
            // `unit->SetHeight(class->GetHeightAt(unit, *a))`
            EE_UNITS_UPD_X_SET_HEIGHT_AT => {
                let q = *ptr_const::<[f32; 3]>(a as u64);
                let h = crate::units::ucn_noted::ee_units_ucn_height_at(class, unit, q[0], q[1], q[2]);
                with_unit_mut(unit, |u| {
                    if u.complex.mHeight != h {
                        u.complex.mHeight = h;
                    }
                });
                0
            }
            EE_UNITS_ACT_CLASS_ACTION_CHANGED => action_changed(class, unit),
            // units round 21 (fork B): the update host's one-call statements
            EE_UNITS_UPD_TURRETS => {
                if crate::units::pm_host::model_parts(unit) != 0 {
                    let w = crate::units::uc_anim::EE_UNITS_UC_DO_TURN_TURRETS;
                    crate::units::uc_create::game::call(w, [class_of(unit), unit, 0], [0, 0], None, None);
                }
                0
            }
            EE_UNITS_UPD_REFRESH_SOUND | EE_UNITS_ACT_HEAL => {
                use crate::units::uc_body::{EE_UNITS_UC_DO_HEAL, EE_UNITS_UC_DO_REFRESH_SOUND};
                let w = if code == EE_UNITS_ACT_HEAL { EE_UNITS_UC_DO_HEAL } else { EE_UNITS_UC_DO_REFRESH_SOUND };
                crate::units::uc_body::game::ee_units_uc_body(w, p(class), p(unit));
                0
            }
            EE_UNITS_UPD_ROTTING => {
                let w = crate::units::ucp_people::EE_UNITS_UCP_DO_ROTTING_TIME;
                crate::units::ucp_people::game::ee_units_ucp_call(w, null_mut(), p(unit), 0, 0) as i32 as i64
            }
            EE_UNITS_UPD_HIDE_CONVERSION_EFFECTS | EE_UNITS_ACT_HIDE_CONVERSION_EFFECTS => {
                let w = crate::units::ucp_people::EE_UNITS_UCP_DO_HIDE_CONVERSION;
                crate::units::ucp_people::game::ee_units_ucp_call(w, p(class), p(unit), 0, 0);
                0
            }
            EE_UNITS_UPD_GOAL_WORK => goal_state_call(unit, crate::units::rust_goal::EE_UNITS_GOAL_WORK),
            EE_UNITS_ACT_GOAL_STEP => goal_state_call(unit, crate::units::rust_goal::EE_UNITS_GOAL_STEP),
            EE_UNITS_ACT_FACE_YAW => {
                i64::from(goal_state_call(unit, crate::units::rust_goal::EE_UNITS_GOAL_FACE_YAW) != 0)
            }
            // `UpdateDone` is empty
            EE_UNITS_UPD_DONE => 0,
            EE_UNITS_UPD_CONTINUE_PRODUCTION => {
                let should_start =
                    with_unit(unit, |u| u.complex.mProductionTime == 0 && !u.complex.mBuildQueue.is_empty())
                        .unwrap_or(false);
                if should_start {
                    let w = crate::units::cu_body::EE_UNITS_CU_DO_START_PRODUCTION;
                    crate::units::cu_body::game::ee_units_cu_body(w, p(unit), 0, 0, 0);
                }
                0
            }
            // `GetLastLinkedCarrier(unit)->SetOpenFraction(a's float)`
            EE_UNITS_UPD_X_CARRIER_OPEN_FRACTION => {
                let w = crate::units::uc_rest::EE_UNITS_UC_DO_R_LAST_LINKED;
                let linked = crate::units::uc_rest::game::call(w, (class, 0), (unit, 0, 0));
                let v = f32::from_bits(a as u32);
                let found = if linked == 0 {
                    false
                } else {
                    crate::units::rec::with_units_mut(|units| {
                        let Some(carrier_id) = units.get_by_handle(linked as u64).and_then(|u| u.complex.mPreviousPart)
                        else {
                            return false;
                        };
                        if let Some(u) = units.get_mut(carrier_id) {
                            if u.complex.mOpenFraction != v {
                                u.complex.mOpenFraction = v;
                            }
                        }
                        true
                    })
                };
                if !found {
                    return None;
                }
                0
            }
            EE_UNITS_ACT_NEXT_WAYPOINT => {
                crate::units::cls_move_host::ee_units_mv_next_waypoint(class, unit);
                0
            }
            // `class->FindTargetNear(unit, mStats->GetLineOfSight(), &healee)`
            EE_UNITS_UPD_X_FIND_HEALEE => {
                let sight = (*crate::units::rec::stats(unit)).mLineOfSight.to_bits() as i64;
                let mut healee = (*x).mHealee as usize as u64;
                let r = crate::units::uc_rest::game::find_target_near((class, unit), sight, &mut healee);
                (*x).mHealee = std::ptr::with_exposed_provenance_mut(healee as usize);
                i64::from(r)
            }
            EE_UNITS_UPD_X_SET_HEAL_GOAL => {
                let op = crate::combat::goal_dispatch::EE_COMBAT_GOAL_NEW_HEAL;
                let healee = (*x).mHealee as usize as u64;
                let goal = crate::units::goal_calls::ee_units_goal_new_io(15, false, op, healee, 0, None);
                crate::units::goals::ee_units_unit_set_goal(unit, goal as usize as u64, a != 0, 0);
                0
            }
            // `NewLocation(&mInitialContactLocation, false, false, true, mInitialContactHeading, false, 0)`
            EE_UNITS_UPD_X_RETURN_TO_CONTACT => {
                let (at, heading) =
                    with_unit(unit, |u| (u.complex.mInitialContactLocation, u.complex.mInitialContactHeading))?;
                let goal = crate::units::goal_calls::ee_units_goal_new_location(
                    false, at.x, at.y, at.z, false, true, heading, false, 0,
                );
                crate::units::goals::ee_units_unit_set_goal(unit, goal as usize as u64, a != 0, 0);
                0
            }
            // `NewGather(NULL, a, false)`
            EE_UNITS_UPD_X_GATHER_AT => {
                let op = crate::units::rust_goal::EE_UNITS_GOAL_NEW_GATHER;
                let goal = crate::units::goal_calls::ee_units_goal_new_io(6, false, op, 0, a as u64, None);
                crate::units::goals::ee_units_unit_set_goal(unit, goal as usize as u64, false, 0);
                0
            }
            EE_UNITS_UPD_X_ATTACK_GOAL => {
                let goal = with_unit(unit, |u| u.complex.mGoalState.map_or(0, crate::ids::GoalId::to_raw) as usize)
                    .unwrap_or(0);
                goal_of_kind(goal, 2) as i64
            }
            EE_UNITS_UPD_X_ATTACK_TARGET => crate::combat::goal_attack::ee_combat_attack_of(a as u64).target as i64,
            EE_UNITS_UPD_X_SET_ATTACK_TARGET => {
                let op = crate::combat::goal_dispatch::EE_COMBAT_GOAL_SET_TARGET;
                crate::units::goal_obj::ee_units_goal_call(op, ptr_const(a as u64), b as u64, 0, null_mut());
                0
            }
            // `ee_units_uck_sound(class, unit, sound a, &b[0], &b[1], &b[2])`
            EE_UNITS_UPD_X_SOUND_PARAMETERS => {
                let f = ptr_mut::<f32>(b as u64);
                crate::units::uck_dispatch::game::ee_units_uck_sound(
                    p(class),
                    p(unit),
                    p(a as u64),
                    &mut *f,
                    &mut *f.add(1),
                    &mut *f.add(2),
                );
                0
            }
            _ => return None,
        })
    }
}
