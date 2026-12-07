//! TEST ONLY: the game's answers to the capture sweeps' host operations (unit_sweep.rs `EE_UNITS_SWEEP_OP_*`: the
//! units sweep of EE-SIM --unit-sweep and the active groups' sweep, ag_sweep.rs). Game core round 26: was
//! EEPhysicsSweep.cpp's `ee_units_sweep_host`, whose cases each made one C++ call; every one of those calls is Rust
//! now (the class bodies, the goals' constructors, the groups, the units' bodies), called here by path, and the few
//! ee_game exports through their C names.
#![cfg(not(test))]

use std::os::raw::c_void;
use std::ptr::null_mut;

use crate::combat::goal_dispatch::{EE_COMBAT_GOAL_NEW_ATTACK, EE_COMBAT_GOAL_NEW_GROUND, EE_COMBAT_GOAL_NEW_HEAL};
use crate::units::cls_dispatch::{
    EE_UNITS_BODY_CREATE_UNIT, EE_UNITS_BODY_IS_BUILDING, EE_UNITS_BODY_IS_LAND_BUILDING,
};
use crate::units::goal_calls::{
    ee_units_goal_new_call, ee_units_goal_new_io, ee_units_goal_new_location, ee_units_goal_new_point,
    ee_units_goal_point, ee_units_location_goal_set_group,
};
use crate::units::group_obj::{ee_units_player_groups_len, ee_units_player_groups_push, EeUnitsGroup};
use crate::units::rust_goal::{
    EE_UNITS_GOAL_LOCATION, EE_UNITS_GOAL_NEW_EXPLORE, EE_UNITS_GOAL_NEW_GATHER, EE_UNITS_GOAL_NEW_PATROL,
    EE_UNITS_GOAL_NEW_UNLOAD,
};
use crate::units::unit_sweep::*;

/// `PLAYER_GROUPS_PENDING` (rust/sim/units.h `EE_UNITS_PLAYER_GROUPS_PENDING`)
use crate::units::group_obj::EE_UNITS_PLAYER_GROUPS_PENDING as PENDING;
/// `true ? 13 : 14`: the group's `AddMember(unit, true)`
const GROUP_ADD_MEMBER: i32 = 13;
/// the goal kinds (`EEUnitGoal::New*`'s first argument)
const KIND_ATTACK_UNIT: u8 = 2;
const KIND_GATHER: u8 = 6;
const KIND_UNLOAD: u8 = 8;
const KIND_PATROL: u8 = 9;
const KIND_EXPLORE: u8 = 10;
const KIND_HEAL: u8 = 15;

fn p(h: u64) -> *mut c_void {
    h as usize as *mut c_void
}

/// The class `class`'s plain fields.
///
/// `EEClassBody(class, row)` (ee/EEUnitKind.h)
fn body(class: u64, row: usize) -> u8 {
    crate::units::uu_host::class_read(class, |c| {
        let category = c.category() as u32;
        if category < 256 {
            crate::units::cls_dispatch::EE_UNIT_CLASS_BODIES[row][category as usize]
        } else {
            0
        }
    })
}

/// `EEUnit::GetPosition(out)`: a complex unit's location, else its tile's centre at the tile's height.
fn position(unit: u64) -> [f32; 3] {
    crate::units::uu_host::read(|t| {
        let Some(u) = crate::units::rec::unit_view(t, unit) else { return [0.0; 3] };
        if u.is_complex() {
            return u.location();
        }
        let (x, y) = u.tile_xy();
        [x as f32 + 0.5, y as f32 + 0.5, u.tile().map_or(0.0, |tile| tile.height())]
    })
}

/// The sweeps' host: operation `op` on the objects `a`, `b` and the values `c`, `d`; `pt` the four floats a call
/// reads or writes (unit_sweep.rs).
pub fn sweep(op: i32, a: u64, b: u64, c: i64, d: i64, pt: &mut [f32; 4]) -> i64 {
    let goal = |g: *mut crate::units::goal_obj::EeUnitsGoalBase| g as usize as i64;
    // SAFETY: the operations' live objects on the simulation thread
    unsafe {
        match op {
            EE_UNITS_SWEEP_OP_IS_BUILDING => i64::from(body(a, EE_UNITS_BODY_IS_BUILDING) == 1),
            EE_UNITS_SWEEP_OP_IS_LAND_BUILDING => {
                crate::units::cu_fwd_view::class_test(EE_UNITS_BODY_IS_LAND_BUILDING, a)
            }
            EE_UNITS_SWEEP_OP_IS_AIRCRAFT => crate::units::cu_fwd_view::is_aircraft(a),
            EE_UNITS_SWEEP_OP_MODEL_KIND => {
                // `mPhysicsModel->mKind` (EEPhysicsModel: its kind, the gPhysicsModels index, is its one member)
                let model = (*(a as usize as *const crate::world::UnitClass)).links.mPhysicsModel.raw();
                if model != 0 {
                    *(model as *const i32) as i64
                } else {
                    0xff
                }
            }
            EE_UNITS_SWEEP_OP_CREATE_UNIT => {
                let id = (*crate::world::player_fields::rts_of(b)).mPlayerID as i64;
                crate::units::uck_dispatch::game::ee_units_uck_dispatch(
                    EE_UNITS_BODY_CREATE_UNIT,
                    p(a),
                    null_mut(),
                    0,
                    i64::from(c as i32 as u32) | ((d as i32 as u32 as u64) << 32) as i64,
                    id * 2,
                    null_mut(),
                )
            }
            EE_UNITS_SWEEP_OP_ADD_PENDING => {
                let groups = &mut *(*crate::world::player_fields::objects_of(a)).mGroupLists.as_ptr();
                (crate::host::game().ee_rts_eeplayer_add_pending_units)(p(a), groups, false, true);
                0
            }
            EE_UNITS_SWEEP_OP_FLUSH_PLACEMENTS => {
                (crate::host::game().ee_rts_world_flush_queued_placements)();
                0
            }
            EE_UNITS_SWEEP_OP_SET_BUILT => {
                let cx = crate::units::rec::complex_handle(a);
                crate::units::cu_body::game::ee_units_cu_body(
                    crate::units::cu_body::EE_UNITS_CU_DO_SET_BUILT,
                    p(cx),
                    1,
                    0,
                    1,
                );
                0
            }
            EE_UNITS_SWEEP_OP_PLACE_ON_GROUND => {
                (crate::host::game().ee_gamecpp_map_place_on_ground)(p(a));
                0
            }
            EE_UNITS_SWEEP_OP_PRODUCE_UNIT => {
                let class = crate::units::rec::unit_class_handle(a);
                i64::from(crate::units::uc_produce::game::ee_units_uc_produce(p(class), p(a), p(b), false))
            }
            EE_UNITS_SWEEP_OP_NEW_ATTACK_ORDER | EE_UNITS_SWEEP_OP_GOAL_ATTACK_UNIT => {
                goal(ee_units_goal_new_call(KIND_ATTACK_UNIT, true, EE_COMBAT_GOAL_NEW_ATTACK, a, b, 0, 0, 0))
            }
            EE_UNITS_SWEEP_OP_POSITION => {
                let [x, y, z] = position(a);
                pt[..3].copy_from_slice(&[x, y, z]);
                0
            }
            EE_UNITS_SWEEP_OP_NEW_LOCATION_ORDER => {
                goal(ee_units_goal_new_location(false, pt[0], pt[1], pt[2], true, false, 0.0, false, 0))
            }
            EE_UNITS_SWEEP_OP_SET_GOAL => {
                crate::units::goals::ee_units_unit_set_goal(a, b, false, 0);
                0
            }
            EE_UNITS_SWEEP_OP_GROUP_NEW => crate::units::group_host::ee_units_group_new(2, p(a), 0) as usize as i64,
            EE_UNITS_SWEEP_OP_ADD_MEMBER => {
                crate::units::group_host::ee_units_group_do(a as usize as *mut EeUnitsGroup, GROUP_ADD_MEMBER, p(b));
                0
            }
            EE_UNITS_SWEEP_OP_SET_FORMATION => {
                crate::units::group_host::ee_units_group_set_formation(a as usize as *mut EeUnitsGroup, p(b));
                0
            }
            EE_UNITS_SWEEP_OP_GROUP_SET_GOAL => {
                crate::units::group_host::ee_units_group_set_goal(a as usize as *mut EeUnitsGroup, p(b), c != 0);
                0
            }
            EE_UNITS_SWEEP_OP_ADD_PENDING_GROUP => {
                let player = crate::units::group_obj::player_of(a);
                let groups = (*crate::world::player_fields::objects_of(player)).mGroupLists.as_ptr();
                ee_units_player_groups_push(&mut *groups, PENDING, a as usize as *mut EeUnitsGroup);
                0
            }
            EE_UNITS_SWEEP_OP_PLAN => {
                crate::units::ag_host::ee_units_ag_plan(a);
                0
            }
            EE_UNITS_SWEEP_OP_TOWN_PATROL => {
                let town = &*crate::astar::objects::town_fields_ptr(a);
                town.mPatrolGroup as usize as i64
            }
            EE_UNITS_SWEEP_OP_RANDOM => crate::units::uc_view::physics_random_range(0, 0x3fff_ffff) as i64,
            EE_UNITS_SWEEP_OP_GOAL_LOCATION => {
                let mut out = [pt[0], pt[1], pt[2]];
                ee_units_goal_point(EE_UNITS_GOAL_LOCATION, a as usize as *const _, 0, &mut out, true);
                pt[..3].copy_from_slice(&out);
                0
            }
            EE_UNITS_SWEEP_OP_GROUP_MOVEMENT => {
                ee_units_location_goal_set_group(a, 0, u8::from(b != 0));
                0
            }
            EE_UNITS_SWEEP_OP_PENDING_GROUPS => {
                let groups = (*crate::world::player_fields::objects_of(a)).mGroupLists.as_ptr();
                ee_units_player_groups_len(&*groups, PENDING) as i64
            }
            EE_UNITS_SWEEP_OP_TELL => {
                let at = [pt[0], pt[1], pt[2]];
                crate::units::group_host::ee_units_group_tell(a as usize as *mut EeUnitsGroup, p(b), at);
                0
            }
            // the goals (ag_sweep.rs): unit a, target b (a unit or a patrol group), the point
            EE_UNITS_SWEEP_OP_GOAL_MOVE => {
                goal(ee_units_goal_new_location(true, pt[0], pt[1], pt[2], true, pt[3] != 0.0, pt[3], false, 0))
            }
            EE_UNITS_SWEEP_OP_GOAL_ATTACK_GROUND => goal(ee_units_goal_new_point(
                crate::unit_ids::EEUnitGoalKind::kGoalAttackGround as u8,
                true,
                EE_COMBAT_GOAL_NEW_GROUND,
                pt[0],
                pt[1],
                pt[2],
            )),
            EE_UNITS_SWEEP_OP_GOAL_GATHER => {
                goal(ee_units_goal_new_io(KIND_GATHER, true, EE_UNITS_GOAL_NEW_GATHER, a, b, None))
            }
            EE_UNITS_SWEEP_OP_GOAL_HEAL => {
                goal(ee_units_goal_new_io(KIND_HEAL, true, EE_COMBAT_GOAL_NEW_HEAL, a, 0, None))
            }
            EE_UNITS_SWEEP_OP_GOAL_EXPLORE => {
                goal(ee_units_goal_new_io(KIND_EXPLORE, true, EE_UNITS_GOAL_NEW_EXPLORE, 0, 0, None))
            }
            EE_UNITS_SWEEP_OP_GOAL_UNLOAD => goal(ee_units_goal_new_call(
                KIND_UNLOAD,
                true,
                EE_UNITS_GOAL_NEW_UNLOAD,
                a,
                0,
                pt[0] as i32 as i64,
                pt[1] as i32 as i64,
                0,
            )),
            EE_UNITS_SWEEP_OP_GOAL_PATROL => {
                let last = crate::units::patrol_group::game_last(b);
                goal(ee_units_goal_new_io(KIND_PATROL, true, EE_UNITS_GOAL_NEW_PATROL, b, last, None))
            }
            _ => 0,
        }
    }
}
