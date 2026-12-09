//! The class bodies' hosts' statements that were one call of a unit or class member whose inline body (ee/EEUnit.h)
//! is one call of a Rust entry point (the units' lane, round 13): the entry point is called here with the arguments
//! the member passed on, before the C++ host is asked; their cases left the hosts' switches. As the members: a
//! `long` truncated, an `unsigned long` zero-extended, a bool 0 or 1, the base records' addresses for the
//! record-taking entry points (`SetVelocity`, `GetNumGoalQueues`, `CanMoveOnTerrain`), the transformation's x and y
//! (its last column) for `SetTransformation`.

#![cfg(not(test))]
// `c_long` is 32 bits on Windows and 64 elsewhere: the casts are needed there
#![allow(clippy::unnecessary_cast)]

use crate::units::uc_view::{Ctx, Kind};
use std::os::raw::c_void;
use std::ptr::{null, null_mut};

use crate::units::cls_dispatch::*;
use crate::units::cls_status_host::*;
use crate::units::cu_body::*;
use crate::units::cu_cargo::*;
use crate::units::cu_life::*;
use crate::units::cu_misc::*;
use crate::units::cu_more::*;
use crate::units::cu_small::*;
use crate::units::cu_world::*;
use crate::units::eu_body::*;
use crate::units::u12a_small::*;
use crate::units::uc_anim::*;
use crate::units::uc_body::*;
use crate::units::uc_class::EE_UNITS_UC_REGISTER_CLASS;
use crate::units::uc_create::*;
use crate::units::uc_media::*;
use crate::units::uc_produce::*;
use crate::units::uc_rest::*;
use crate::units::uca_air::*;
use crate::units::ucb_gate::*;
use crate::units::ucb_release::*;
use crate::units::ucg_ground::*;
use crate::units::ucg_sea::*;
use crate::units::uck_kinds::*;
use crate::units::ucp_people::*;
use crate::units::ucs_impact::*;
use crate::units::ucs_shots::*;
use crate::units::ucx_transports::*;

use crate::units::cu_body::game::ee_units_cu_body;
use crate::units::cu_more::game::ee_units_cu_more;
use crate::units::cu_small::game::ee_units_cu_small;
use crate::units::eu_body::game::{ee_units_eu_body, ee_units_eu_can_gather};
use crate::units::u12a_small::game::ee_units_cu_tiny;
use crate::units::uc_create::game::call as uc_call;
use crate::units::uc_produce::game::ee_units_uc_produce;
use crate::units::uc_rest::game::call as uc_rest_call;
use crate::units::ucb_release::game::ee_units_ucb_call;
use crate::units::uck_dispatch::game::run_dispatch;
use crate::units::uck_kinds::game::ee_units_uck_call;
use crate::units::ucp_people::game::ee_units_ucp_call;

fn p(h: u64) -> *mut c_void {
    std::ptr::with_exposed_provenance_mut(h as usize)
}

fn ptr_ref<T>(h: u64) -> *const T {
    std::ptr::with_exposed_provenance(h as usize)
}

fn ptr_mut<T>(h: u64) -> *mut T {
    std::ptr::with_exposed_provenance_mut(h as usize)
}

/// A statement's answer: 0 (the member returned nothing, or its answer was dropped).
fn done(_: i64) -> i64 {
    0
}

fn long(v: i64) -> i64 {
    v as i32 as i64
}

/// `SetVelocity(v)` of the complex unit `unit`.
fn set_velocity(x: &Ctx<'_>, unit: u64, v: f32) -> Option<i64> {
    let bc = crate::units::rec::unit_view(x.t, unit)?.stats()?.upgrade().fields.mBC;
    crate::units::rec::with_unit_mut(unit, |u| {
        crate::units::cu_inline::set_velocity(&mut u.complex, bc, v);
        0
    })
}

/// The unit's `mStats->GetMaxVelocity()`.
fn max_velocity(x: &Ctx<'_>) -> Option<f32> {
    Some(x.u()?.stats()?.upgrade().fields.mMaxVelocity)
}

/// `SetTransformation(*m, true)` of the complex unit `unit`.
///
fn set_transformation(unit: u64, m: u64) -> i64 {
    crate::units::u12a_small::game::set_transformation_handle(unit, m, true);
    0
}

/// `player->mAirTraffic[kind - 1]` (an `EeUnitsAtc*`).
fn player_atc(player: u64, kind: i64) -> *mut crate::units::atc::EeUnitsAtc {
    ptr_mut(crate::units::uc_view::player_atc(player, kind))
}

/// `ee_units_uca_call(EE_UNITS_UCA_DO_CARRIER_AIRCRAFT, NULL, carrier, 0, player, 0, NULL)`.
fn carrier_aircraft(carrier: u64, player: i64) -> i64 {
    done(crate::units::uca_air::game::call(EE_UNITS_UCA_DO_CARRIER_AIRCRAFT, [0, carrier], player))
}

/// `(int64_t)(uint32_t)x | (int64_t)((uint64_t)(uint32_t)y << 32)`: `CreateUnit`'s tile.
fn xy(x: i64, y: i64) -> i64 {
    (x as u32 as u64 | ((y as u32 as u64) << 32)) as i64
}

fn dispatch_create(row: usize, objs: [u64; 2], arg: i64, player: i64, foundation: bool) -> i64 {
    crate::units::uck_dispatch::game::call(row, [objs[0], 0, objs[1]], [arg, player * 2 + i64::from(foundation)], None)
}

/// `class->CreateUnit(tile, player, foundation, creator)` (`ee_units_uck_dispatch`: the member's one call).
pub(crate) fn create_unit(class: u64, creator: u64, tile: i64, player: i64, foundation: bool) -> i64 {
    dispatch_create(crate::units::cls_dispatch::EE_UNITS_BODY_CREATE_UNIT, [class, creator], tile, player, foundation)
}

/// `class->CreateUnitAt(*m, player, foundation, creator)`.
pub(crate) fn create_unit_at(class: u64, creator: u64, m: u64, player: i64, foundation: bool) -> i64 {
    dispatch_create(
        crate::units::cls_dispatch::EE_UNITS_BODY_CREATE_UNIT_AT,
        [class, creator],
        m as i64,
        player,
        foundation,
    )
}

/// The new unit's `mComplexUnit` (`GetComplexUnit()`, the member read; 0 for no unit).
///
/// `unit->mComplexUnit` (0 when `unit` is 0 or not in the arena).
pub(crate) fn complex_of(unit: i64) -> i64 {
    crate::units::rec::complex_handle(unit as u64) as i64
}

/// The class's `mCategory` (as `FindResourceOfKind` passes it: 32 bits).
fn category(x: &Ctx<'_>) -> Option<u32> {
    Some(x.cls()?.unit_class().fields.mCategory as u32)
}

/// The class's `mPhysicsModel`.
fn physics_model(x: &Ctx<'_>) -> Option<crate::world::unit_class_fields::PhysicsModelHandle> {
    Some(x.cls()?.links().mPhysicsModel)
}

/// The live unit `h` the body handed over.
fn unit_of<'t>(x: &Ctx<'t>, h: u64) -> Option<crate::world::view::UnitView<'t>> {
    crate::units::rec::unit_view(x.t, h)
}

/// The statement `op` of the host `kind` when it is such a call.
pub(crate) fn fwd_view(kind: Kind, x: &Ctx<'_>, op: i32, b: i64, c: i64, f: &mut [f32; 4]) -> Option<i64> {
    let (class, unit, a) = (x.class, x.unit, x.a);
    let (k, u, o, n) = (p(class), p(unit), p(a), null_mut::<c_void>());
    {
        use crate::world::unit_arrays::{mut_at, ref_at};
        let v = match (kind, op) {
            // the class host's (every kind's host passes them on)
            (_, EE_UNITS_UC_DROP_PATH) => {
                crate::units::waypoints::ee_units_waypoints_drop(unit);
                0
            }
            (_, EE_UNITS_UC_SET_ANIMATION) => done(ee_units_cu_body(EE_UNITS_CU_DO_SET_ANIMATION, u, long(b), -1, 0)),
            (_, EE_UNITS_UC_LOAD_CARGO) => done(ee_units_cu_body(EE_UNITS_CU_DO_LOAD_CARGO, u, a as i64, 1, 0)),
            (_, EE_UNITS_UC_R_SET_TRANSFORMATION) => set_transformation(unit, a),
            (_, EE_UNITS_UC_R_BASE_LOAD_MEDIA) => {
                done(uc_call(EE_UNITS_UC_DO_BASE_LOAD_MEDIA, [class, 0, a], [0, 0], None, None))
            }
            (_, EE_UNITS_UC_R_BASE_UNLOAD_MEDIA) => {
                done(uc_call(EE_UNITS_UC_DO_BASE_UNLOAD_MEDIA, [class, 0, a], [0, 0], None, None))
            }
            (_, EE_UNITS_UC_R_CAN_REACH) => i64::from(ee_units_cu_small(EE_UNITS_CU_S_DO_CAN_REACH_UNIT, u, o, 0) != 0),
            (_, EE_UNITS_UC_R_FACES_POINT) => {
                i64::from(crate::units::ucn_noted::ee_units_ucn_faces_point(class, unit, f[0], f[1], b != 0))
            }
            (_, EE_UNITS_UC_CLASS_FLIES_OVER) => {
                i64::from(run_dispatch(EE_UNITS_BODY_FLIES_OVER as usize, (a, 0), (0, 0, 0), None) != 0)
            }
            (_, EE_UNITS_UC_IS_LAND_BUILDING) => {
                i64::from(run_dispatch(EE_UNITS_BODY_IS_LAND_BUILDING as usize, (a, 0), (0, 0, 0), None) != 0)
            }
            (_, EE_UNITS_UC_CLOAKABLE_CHAIN) => {
                crate::units::player_rest::game::ee_units_cloak_chain(a, 0, true);
                0
            }
            (_, EE_UNITS_UC_CLEAR_GOAL_QUEUE) => done(ee_units_cu_body(EE_UNITS_CU_DO_CLEAR_GOAL_QUEUE, o, 0, 0, 0)),
            (_, EE_UNITS_UC_PRODUCE_UNIT) => i64::from(ee_units_uc_produce(k, u, o, true)),
            (_, EE_UNITS_UC_PLAY_NO_EFFECT) => done(ee_units_cu_body(EE_UNITS_CU_DO_PLAY_EFFECT, u, 100000, 0, 0)),
            (_, EE_UNITS_UC_UPDATE_ORBITALS) => {
                done(uc_rest_call(EE_UNITS_UC_DO_R_UPDATE_ORBITALS, (0, unit), (0, 0, 0)))
            }
            (_, EE_UNITS_UC_UPDATE_CAMOUFLAGE_TIMER) => {
                ee_units_st_camouflage(class, unit);
                0
            }
            (_, EE_UNITS_UC_UPDATE_EFFECTS) => {
                done(ee_units_uck_call(EE_UNITS_UCK_DO_UPDATE_EFFECTS, k, u, 0, 0, 0, 0.0))
            }
            (_, EE_UNITS_UC_UPDATE_RELOAD_TIMER) => done(ee_units_ucp_call(EE_UNITS_UCP_DO_RELOAD_TIMER, n, u, 0, 0)),
            (_, EE_UNITS_UC_UPDATE_TARGET_SEARCH_TIMER) => {
                done(ee_units_ucp_call(EE_UNITS_UCP_DO_TARGET_SEARCH_TIMER, n, u, 0, 0))
            }
            (_, EE_UNITS_UC_UPDATE_RESOURCES_ROTTING) | (Kind::Ground, EE_UNITS_UCG_RESOURCES_ROTTING) => {
                done(ee_units_ucp_call(EE_UNITS_UCP_DO_RESOURCES_ROTTING, n, u, 0, 0))
            }
            (_, EE_UNITS_UC_STOP) => set_velocity(x, a, 0.0)?,
            (_, EE_UNITS_UC_SET_OWNER) => done(ee_units_cu_tiny(EE_UNITS_CU_T_DO_SET_OWNER, o, u, 0, 0, 0.0, 0.0, 0.0)),
            (_, EE_UNITS_UC_START_ACTION) => done(ee_units_cu_body(EE_UNITS_CU_DO_START_ACTION, o, long(b), 0, 0)),
            (_, EE_UNITS_UC_SET_GOAL) => {
                crate::units::goals::ee_units_unit_set_goal(a, b as u64, false, 0);
                0
            }
            (_, EE_UNITS_UC_SET_GOAL_SELF) => {
                crate::units::goals::ee_units_unit_set_goal(unit, a, false, 0);
                0
            }
            (_, EE_UNITS_UC_SIMPLE_UNIT_CREATED) => {
                done(run_dispatch(EE_UNITS_BODY_SIMPLE_UNIT_CREATED as usize, (class, 0), (a, 0, 0), None))
            }
            (_, EE_UNITS_UC_GROUND_LOCATION) => {
                let mut pt = [f[0], f[1], f[2]];
                let r =
                    done(run_dispatch(EE_UNITS_BODY_GROUND_LOCATION as usize, (class, 0), (0, 0, 0), Some(&mut pt)));
                f[..3].copy_from_slice(&pt);
                r
            }
            (_, EE_UNITS_UC_NUM_GOAL_QUEUES) => {
                i64::from(crate::units::cls_answers::num_goal_queues(x.cls()?.fields().get()))
            }
            (_, EE_UNITS_UC_UNIT_CREATED) => {
                done(run_dispatch(EE_UNITS_BODY_UNIT_CREATED as usize, (class, a), (0, 0, 0), None))
            }
            (_, EE_UNITS_UC_SET_HIT_POINTS_OF) => {
                done(ee_units_eu_body(EE_UNITS_EU_DO_SET_HIT_POINTS, o, long(b), 0, 0))
            }
            (_, EE_UNITS_UC_SET_HIT_POINTS_SELF) => {
                done(ee_units_eu_body(EE_UNITS_EU_DO_SET_HIT_POINTS, u, long(b), 0, 0))
            }
            (_, EE_UNITS_UC_SET_FULL_HIT_POINTS) => {
                let max = x.u()?.stats()?.max_hit_points();
                done(ee_units_eu_body(EE_UNITS_EU_DO_SET_HIT_POINTS, u, max, 0, 0))
            }
            (_, EE_UNITS_UC_MOVE_TO) => done(ee_units_eu_body(EE_UNITS_EU_DO_MOVE_TO, o, long(b), long(c), 1)),
            (_, EE_UNITS_UC_SET_ANIMATION_OF) | (Kind::Buildings, EE_UNITS_UCB_SET_ANIMATION_OF) => {
                done(ee_units_cu_body(EE_UNITS_CU_DO_SET_ANIMATION, o, long(b), -1, 0))
            }
            (_, EE_UNITS_UC_SET_VELOCITY_OF) => set_velocity(x, a, f[0])?,
            (_, EE_UNITS_UC_START_ACTION_SELF)
            | (Kind::Air, EE_UNITS_UCA_START_ACTION)
            | (Kind::Buildings, EE_UNITS_UCB_START_ACTION) => {
                done(ee_units_cu_body(EE_UNITS_CU_DO_START_ACTION, u, long(b), 0, 0))
            }
            (_, EE_UNITS_UC_CLASS_ACTION_CHANGED)
            | (Kind::Air, EE_UNITS_UCA_ACTION_CHANGED)
            | (Kind::Buildings, EE_UNITS_UCB_ACTION_CHANGED) => {
                done(ee_units_uck_call(EE_UNITS_UCK_DO_ACTION_CHANGED, k, u, 0, 0, 0, 0.0))
            }
            (_, EE_UNITS_UC_ACTION_CHANGED) => {
                let of = x.o()?.class()?.handle();
                done(ee_units_uck_call(EE_UNITS_UCK_DO_ACTION_CHANGED, p(of), o, 0, 0, 0, 0.0))
            }
            (_, EE_UNITS_UC_ACTION_CHANGED_SELF) => {
                let of = x.u()?.class()?.handle();
                done(ee_units_uck_call(EE_UNITS_UCK_DO_ACTION_CHANGED, p(of), u, 0, 0, 0, 0.0))
            }
            (_, EE_UNITS_UC_SET_ANIMATION_FRAME) => {
                done(ee_units_cu_small(EE_UNITS_CU_S_DO_SET_ANIMATION_FRAME, u, n, b as u32 as i64))
            }
            (_, EE_UNITS_UC_RELEASE_SOUND) => done(ee_units_cu_small(EE_UNITS_CU_S_DO_RELEASE_SOUND, u, n, 0)),
            (_, EE_UNITS_UC_SET_SOUND) => done(ee_units_cu_small(EE_UNITS_CU_S_DO_SET_SOUND, u, o, 0)),
            (_, EE_UNITS_UC_FIRE_SHOT) => {
                crate::units::ucn_noted::ee_units_ucn_fire_shot(class, unit);
                0
            }
            // the air classes'
            (Kind::Air, EE_UNITS_UCA_APPROACH_CARRIER) => {
                crate::units::ucn_noted::ee_units_ucn_approach_carrier(class, unit, b != 0);
                0
            }
            (Kind::Air, EE_UNITS_UCA_SET_HOME_BASE) => {
                done(ee_units_cu_body(EE_UNITS_CU_DO_SET_HOME_BASE, u, a as i64, 0, 0))
            }
            (Kind::Air, EE_UNITS_UCA_TAKE_OFF_CARRIER) => {
                crate::units::ucn_noted::ee_units_ucn_take_off_from_carrier(class, unit);
                0
            }
            (Kind::Air, EE_UNITS_UCA_APPROACH_RUNWAY) => {
                crate::units::ucn_noted::ee_units_ucn_approach_runway(class, unit, b as i32 as i32, c as i32 as i32);
                0
            }
            (Kind::Air, EE_UNITS_UCA_TAKE_OFF_RUNWAY) => {
                crate::units::ucn_noted::ee_units_ucn_take_off_from_runway(
                    class,
                    unit,
                    b as i32 as i32,
                    c as i32 as i32,
                );
                0
            }
            (Kind::Air, EE_UNITS_UCA_CLEAR_GOALS) | (Kind::People, EE_UNITS_UCP_CLEAR_GOALS) => {
                done(ee_units_cu_body(EE_UNITS_CU_DO_CLEAR_GOALS, u, 0, 0, 0))
            }
            (Kind::Air, EE_UNITS_UCA_KILL) => done(ee_units_cu_body(EE_UNITS_CU_DO_KILL, u, 1, 0, 0)),
            (Kind::Air, EE_UNITS_UCA_RETURN_TO_AIRPORT) => {
                crate::units::ucn_noted::ee_units_ucn_return_to_airport(class, unit);
                0
            }
            (Kind::Air, EE_UNITS_UCA_SET_ANIMATION) => {
                done(ee_units_cu_body(EE_UNITS_CU_DO_SET_ANIMATION, u, long(b), -1, 0))
            }
            (Kind::Air, EE_UNITS_UCA_LOAD_CARGO) => {
                done(ee_units_cu_body(EE_UNITS_CU_DO_LOAD_CARGO, u, a as i64, 1, 0))
            }
            (Kind::Air, EE_UNITS_UCA_DROP_PATH_OF) => {
                crate::units::waypoints::ee_units_waypoints_drop(a);
                0
            }
            (Kind::Air, EE_UNITS_UCA_DROP_PATH) => {
                crate::units::waypoints::ee_units_waypoints_drop(unit);
                0
            }
            // the buildings'
            (Kind::Buildings, EE_UNITS_UCB_SET_TRANSFORMATION_OF) => set_transformation(a, b as u64),
            (Kind::Buildings, EE_UNITS_UCB_GET_PART) => {
                crate::units::ucn_noted::ee_units_ucn_gate_part(class, a, b as i32) as i64
            }
            (Kind::Buildings, EE_UNITS_UCB_PART_LEFT_OUT) => {
                i64::from(run_dispatch(EE_UNITS_BODY_IS_PART_LEFT_OUT as usize, (class, a), (0, 0, 0), None) != 0)
            }
            (Kind::Buildings, EE_UNITS_UCB_GATE_BASE_SURROUNDING) => {
                done(uc_rest_call(EE_UNITS_UC_DO_R_BASE_SURROUNDING, (class, a), (b as u64, long(c), 1)))
            }
            (Kind::Buildings, EE_UNITS_UCB_BASE_SURROUNDING) => {
                done(uc_rest_call(EE_UNITS_UC_DO_R_BASE_SURROUNDING, (class, unit), (a, long(b), i64::from(c != 0))))
            }
            (Kind::Buildings, EE_UNITS_UCB_BUILDING_UNIT_CREATED) => {
                done(ee_units_ucb_call(EE_UNITS_UCB_DO_UNIT_CREATED, [class, unit, 0], [0, 0], None))
            }
            (Kind::Buildings, EE_UNITS_UCB_SPACE_SET_BUILT) => {
                done(ee_units_cu_body(EE_UNITS_CU_DO_SET_BUILT, u, 1, 0, 1))
            }
            (Kind::Buildings, EE_UNITS_UCB_SET_BUILT) => {
                done(ee_units_cu_body(EE_UNITS_CU_DO_SET_BUILT, u, long(b), long(c & 1), long(c >> 1)))
            }
            (Kind::Buildings, EE_UNITS_UCB_REFRESH_GOALS) => {
                crate::units::goals::ee_units_unit_refresh_goals(a);
                0
            }
            (Kind::Buildings, EE_UNITS_UCB_REFRESH_ACTIVE) => {
                crate::units::goals::ee_units_unit_refresh_active_goal(a);
                0
            }
            (Kind::Buildings, EE_UNITS_UCB_FIND_PASSENGER) => {
                ee_units_cu_body(EE_UNITS_CU_DO_FIND_PASSENGER, u, b as u32 as i64, 0, 0)
            }
            (Kind::Buildings, EE_UNITS_UCB_UNLOAD_BY_ID) => {
                ee_units_cu_body(EE_UNITS_CU_DO_UNLOAD_CARGO_BY_ID, u, b as u32 as i64, a as i64, 0)
            }
            (Kind::Buildings, EE_UNITS_UCB_LOAD_CARGO) => {
                done(ee_units_cu_body(EE_UNITS_CU_DO_LOAD_CARGO, u, a as i64, 0, 0))
            }
            (Kind::Buildings, EE_UNITS_UCB_SET_HOME_BASE) => {
                done(ee_units_cu_body(EE_UNITS_CU_DO_SET_HOME_BASE, o, unit as i64, 0, 0))
            }
            (Kind::Buildings, EE_UNITS_UCB_UPDATE_HEAL_SEARCH) => {
                done(ee_units_ucp_call(EE_UNITS_UCP_DO_HEAL_SEARCH_TIMER, n, u, 0, 0))
            }
            (Kind::Buildings, EE_UNITS_UCB_REGENERATE_POWER) => {
                ee_units_st_power(class, unit);
                0
            }
            (Kind::Buildings, EE_UNITS_UCB_PRIEST_CONVERSION) => {
                done(ee_units_ucp_call(EE_UNITS_UCP_DO_UPDATE_CONVERSION, k, u, 0, 0))
            }
            (Kind::Buildings, EE_UNITS_UCB_RELEASE_CONVERSION) | (Kind::People, EE_UNITS_UCP_RELEASE_CONVERSION) => {
                done(ee_units_cu_body(EE_UNITS_CU_DO_RELEASE_CONVERSION_EFFECT, u, 0, 0, 0))
            }
            (Kind::Buildings, EE_UNITS_UCB_HIDE_CONVERSION) => {
                done(ee_units_ucp_call(EE_UNITS_UCP_DO_HIDE_CONVERSION, k, u, 0, 0))
            }
            (Kind::Buildings, EE_UNITS_UCB_CAN_GATHER) => {
                // SAFETY: the resource the body handed over
                let (tx, ty) = crate::units::rec::unit_view(x.t, b as u64)?.tile_xy();
                i64::from(ee_units_eu_can_gather(o, p(b as u64), tx, ty, 0, 0) != 0)
            }
            // the ground classes'
            (Kind::Ground, EE_UNITS_UCG_SET_TRANSFORMATION) => set_transformation(unit, a),
            (Kind::Ground, EE_UNITS_UCG_BASE_CREATE_AT) => {
                // SAFETY: a live record (host contract, unverified: census-laundering.md)
                let m = *unsafe { ref_at::<[[f32; 4]; 4]>(a as usize) };
                let w = EE_UNITS_UC_DO_BASE_CREATE_UNIT_AT;
                uc_call(w, [class, 0, c as u64], [long(b >> 1), b & 1], None, Some(m))
            }
            (Kind::Ground, EE_UNITS_UCG_SET_LOCATION_OF) => {
                done(ee_units_cu_tiny(EE_UNITS_CU_T_DO_SET_LOCATION, o, null(), 1, 0, f[0], f[1], f[2]))
            }
            // the people's
            (Kind::People, EE_UNITS_UCP_UPDATE_FANATICISM) => {
                done(ee_units_cu_body(EE_UNITS_CU_DO_UPDATE_FANATICISM_COLOR, u, 0, 0, 0))
            }
            // the shots'
            (Kind::Shots, EE_UNITS_UCS_PLACE_ON_GROUND) => {
                ee_units_cu_more(EE_UNITS_CUM_DO_PLACE_ON_GROUND, unit, 0, 0, 0, f[0], f[1], f[2], None, None);
                0
            }
            (Kind::Shots, EE_UNITS_UCS_CAN_MOVE) => {
                let me = x.u()?;
                let terrain = me.tile()?.terrain_type();
                let stats = me.stats();
                let classf = x.cls()?;
                i64::from(
                    crate::units::cls_answers::ee_units_cls_can_move_on_terrain(
                        classf.fields().get(),
                        stats.map(|s| s.fields().get()),
                        terrain as i32,
                    ) != 0,
                )
            }
            (Kind::Shots, EE_UNITS_UCS_FULL_SPEED) => set_velocity(x, unit, max_velocity(x)?)?,
            (Kind::Shots, EE_UNITS_UCS_UNLOAD_NOW) => {
                done(ee_units_cu_body(EE_UNITS_CU_DO_UNLOAD_CARGO_NOW, u, a as i64, 0, 0))
            }
            (Kind::Shots, EE_UNITS_UCS_LAUNCH_SHOT) => {
                done(uc_call(EE_UNITS_UC_DO_LAUNCH_SHOT, [class, unit, a], [b, 0], Some([f[0], f[1], f[2]]), None))
            }
            // the transports'
            (Kind::Transports, EE_UNITS_UCX_UNLOAD_AT_TILE) => {
                done(ee_units_cu_body(EE_UNITS_CU_DO_UNLOAD_CARGO_AT_TILE, u, long(b), long(c), i64::from(a != 0)))
            }
            (Kind::Transports, EE_UNITS_UCX_UNLOAD_NOW_OF) => {
                done(ee_units_cu_body(EE_UNITS_CU_DO_UNLOAD_CARGO_NOW, o, b, 0, 0))
            }
            (Kind::Transports, EE_UNITS_UCX_SET_TRANSFORMATION) => set_transformation(unit, a),
            (Kind::Transports, EE_UNITS_UCX_SET_BUILT) => done(ee_units_cu_body(EE_UNITS_CU_DO_SET_BUILT, u, 0, 1, 1)),
            // the one-call statements of the class, ground, buildings and air hosts (units round 16, fork C)
            (_, EE_UNITS_UC_REGISTER_CLASS) => done(uc_rest_call(EE_UNITS_UC_DO_R_REGISTER_CLASS, (0, 0), (a, 0, 0))),
            (_, EE_UNITS_UC_ATC_CARGO) => {
                // SAFETY: a live record (host contract, unverified: census-laundering.md)
                unsafe { ref_at::<crate::units::atc::EeUnitsAtc>(player_atc(x.u()?.player()?.handle(), b) as usize) }
                    .cargo(c as i32) as i64
            }
            (_, EE_UNITS_UC_ATC_FREE_WEIGHT) => {
                crate::units::atc::host_free_cargo_weight(player_atc(x.u()?.player()?.handle(), b), u) as i64
            }
            (_, EE_UNITS_UC_CARRIER_AIRCRAFT) => carrier_aircraft(a, -1),
            (_, EE_UNITS_UCG_CARRIER_AIRCRAFT) => carrier_aircraft(a, i64::from(x.u()?.player()?.id())),
            (_, EE_UNITS_UC_R_LANDING_POINT) | (_, EE_UNITS_UCA_LANDING_POINT) => {
                let mut pt = [f[0], f[1], f[2]];
                crate::units::landing::ee_units_find_landing_point(unit, &mut pt);
                f[..3].copy_from_slice(&pt);
                0
            }
            (_, EE_UNITS_UC_R_UPGRADE_INIT) | (_, EE_UNITS_UC_R_UPGRADE_INIT_FINISH) => {
                let s = crate::world::view::StatsView::of(x.t, a)?;
                // SAFETY: a live, unaliased record (host contract, unverified: census-laundering.md)
                let (sf, cf) = (unsafe { mut_at(s.fields().ptr() as usize) }, unsafe {
                    ref_at(s.class()?.fields().ptr() as usize)
                });
                if op == EE_UNITS_UC_R_UPGRADE_INIT {
                    crate::units::stats::init(sf, cf);
                } else {
                    crate::units::stats::init_finish(sf, cf);
                }
                0
            }
            (_, EE_UNITS_UCB_WALL_GATE_FIT) => i64::from(crate::units::ucn_noted::ee_units_ucn_wall_gate_fit(
                b as i32,
                (b >> 32) as i32,
                c as i32,
                (c >> 32) as u32,
                a,
            )),
            (_, EE_UNITS_UCB_TURN_GATE_PART) => {
                // SAFETY: a live, unaliased record (host contract, unverified: census-laundering.md)
                crate::units::ucn_noted::turn_gate_part(unsafe { mut_at(a as usize) }, b as i32, c as i32) as i64
            }
            (_, EE_UNITS_UCB_LINK_PART) => {
                let (from, to) = (x.o()?.complex_unit_handle(), unit_of(x, b as u64)?.complex_unit_handle());
                done(ee_units_cu_body(EE_UNITS_CU_DO_LINK_PART, p(from), to as i64, 0, 0))
            }
            (_, EE_UNITS_UCB_ATC_REMOVE_TAKEOFF) => {
                let atc = crate::units::uc_view::air_traffic(&x.o()?)?;
                crate::units::atc::host_remove_from_takeoff_queues(p(atc).cast(), o);
                0
            }
            (_, EE_UNITS_UCB_NAVY_YARD_FACING) => {
                let (tx, ty) = x.u()?.tile_xy();
                i64::from(crate::units::ucn_noted::ee_units_ucn_facing(1, tx as i32, ty as i32))
            }
            (_, EE_UNITS_UCB_SPACE_DOCK_YAW) => {
                let (tx, ty) = x.u()?.tile_xy();
                let w = crate::units::uu_cloak::EE_UNITS_CK_DO_SPACE_DOCK_YAW;
                let r = crate::units::uu_cloak::game::ee_units_ck_body(w, 0, 0, long(tx + 1), long(ty + 1));
                f[0] = f32::from_bits(r as u32);
                0
            }
            (_, EE_UNITS_UCB_SET_MINE) => {
                done(ee_units_cu_body(EE_UNITS_CU_DO_SET_MINE, p(x.o()?.complex_unit_handle()), b, 0, 0))
            }
            (_, EE_UNITS_UCA_ATC_REMOVE_PLANE) => {
                let home = p(x.u()?.home_base_handle());
                crate::units::atc::host_remove_plane(o.cast(), home, u);
                0
            }
            (_, EE_UNITS_UCA_FIND_NEAREST_AIRPORT) => {
                crate::units::atc::host_find_nearest_airport(o.cast(), u) as usize as i64
            }
            // SAFETY: a live record (host contract, unverified: census-laundering.md)
            (_, EE_UNITS_UCA_ATC_SLOT_COUNT) => {
                unsafe { ref_at::<crate::units::atc::EeUnitsAtc>(o as usize) }.slot_count() as i64
            }
            (_, EE_UNITS_UCA_ATC_SLOT_AIRPORT) => {
                // SAFETY: a live record (host contract, unverified: census-laundering.md)
                unsafe { ref_at::<crate::units::atc::EeUnitsAtc>(o as usize) }.slot_airport(b as u32) as usize as i64
            }
            (_, EE_UNITS_UCA_ATC_QUEUE_LANDING) => {
                let home = p(x.u()?.home_base_handle());
                crate::units::atc::host_queue_request(o.cast(), home, u, 1) as i64
            }
            (_, EE_UNITS_UCA_ATC_ADD_WEIGHT) => {
                let atc = crate::units::uc_view::air_traffic(&x.u()?)?;
                crate::units::atc::host_add_cargo_weight(p(atc).cast(), u);
                0
            }
            // the one-call statements of round 17 (fork B): the members' Rust bodies, as the members called them
            (_, EE_UNITS_UC_HEAL_IN_RANGE) => {
                let target = crate::combat::goal_heal::ee_combat_heal_target(a);
                i64::from(crate::combat::cg_query::cgq_heal_in_range(unit, target))
            }
            (_, EE_UNITS_UC_R_FIND_RESOURCE_OF_KIND) => {
                let category = category(x)?;
                let (range, of_kind) = (f[0].to_bits() as i32, f[1].to_bits());
                crate::units::ucn_noted::ee_units_ucn_resource_of_kind(
                    class, category, unit, a, b as u64, range, of_kind, c as u64, true,
                ) as i64
            }
            (_, EE_UNITS_UC_R_HEIGHT_AT) | (_, EE_UNITS_UCX_HEIGHT_AT) | (_, EE_UNITS_UCA_HEIGHT_AT) => {
                f[0] = crate::units::ucn_noted::ee_units_ucn_height_at(class, unit, f[0], f[1], f[2]);
                0
            }
            (_, EE_UNITS_UC_CREATE_UNIT) => {
                let player = i64::from(x.u()?.player()?.id());
                complex_of(create_unit(a, 0, xy(long(b), long(c)), player, false))
            }
            (_, EE_UNITS_UC_CREATE_UNIT_FOR) => create_unit(a, 0, b, long(c), false),
            (_, EE_UNITS_UC_CREATE_UNIT_BY) => create_unit(a, unit, b, long(c), false),
            (_, EE_UNITS_UC_CREATE_AT_FOR) => create_unit_at(a, 0, b as u64, long(c), false),
            (_, EE_UNITS_UC_CREATE_AT_BY) => create_unit_at(a, unit, b as u64, long(c), false),
            (_, EE_UNITS_UCG_CREATE_PLANE) => complex_of(create_unit_at(a, unit, b as u64, 0, false)),
            (_, EE_UNITS_UCA_CREATE_CARRIED) => complex_of(create_unit_at(a, unit, b as u64, long(c), false)),
            (_, EE_UNITS_UCG_BASE_SIMPLE_CREATED) => {
                let max = x.o()?.stats()?.max_hit_points();
                done(ee_units_eu_body(EE_UNITS_EU_DO_SET_HIT_POINTS, o, max, 0, 0))
            }
            (_, EE_UNITS_UCB_SET_HEALTH) => {
                let max = x.o()?.stats()?.max_hit_points();
                let hp = ((max as i32 as f32) * f[0]).round_ties_even() as i32 as i64;
                done(ee_units_eu_body(EE_UNITS_EU_DO_SET_HIT_POINTS, o, hp, 0, 0))
            }
            (_, EE_UNITS_UCB_START_ACTION_OF) => {
                let complex = x.o()?.complex_unit_handle();
                done(ee_units_cu_body(EE_UNITS_CU_DO_START_ACTION, p(complex), long(b), 0, 0))
            }
            (_, EE_UNITS_UCB_NEXT_WAYPOINT) | (_, EE_UNITS_UCA_NEXT_WAYPOINT) => {
                match crate::units::waypoints::with_list(unit, |l| l.path_start()).flatten() {
                    Some((point, _)) => {
                        f[..3].copy_from_slice(&point);
                        0
                    }
                    None => i64::from(crate::units::waypoints::EE_UNITS_WAYPOINTS_NONE),
                }
            }
            (_, EE_UNITS_UCA_EXPLORE_CENTER) => {
                let w = crate::units::rust_goal::EE_UNITS_GOAL_EXPLORE_TILE;
                let mut pt = [0.0f32; 3];
                crate::units::goal_calls::ee_units_goal_explore_center(w, ptr_ref(a), &mut pt);
                f[0] = pt[0];
                f[1] = pt[1];
                0
            }
            (_, EE_UNITS_UCA_GROUND_TARGET) => {
                let t = crate::combat::goal_objects::ee_combat_ground_target_point(a);
                f[..3].copy_from_slice(&[t.x, t.y, t.z]);
                0
            }
            (_, EE_UNITS_UCA_COMPUTE_ROLL) => {
                let model = physics_model(x)?;
                if model.is_null() {
                    return None;
                }
                // EEPhysicsModel's one member, its kind (a long)
                // SAFETY: a live record (host contract, unverified: census-laundering.md)
                let kind = *unsafe { ref_at::<i32>(model.as_ptr() as usize) };
                let roll = crate::units::pm::ee_units_pm_compute_roll(kind, u, f[0]);
                crate::units::rec::with_unit_mut(unit, |me| {
                    if me.complex.mF220 != roll {
                        me.complex.mF220 = roll;
                    }
                })?;
                0
            }
            _ => return None,
        };
        Some(v)
    }
}
