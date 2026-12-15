//! The unit host's goal constructions (`ee_units_host_goal_new`, EEUnitHost.cpp until the units' round 4): a group
//! command's `EeGoalSpec` made into a goal object here, with the same `EEUGRust::New*` operations the C++ called
//! (each a [`goal_new`] and one body call), and the goal's release (`delete`: the kind's destroy, the object).
//!
//! [`plan`] is the pure part: what a spec makes (the kind, the argument, the body operation and its handles and
//! block), the units resolved by id; [`make`] carries a plan out.

use crate::units::rust_goal::GoalAction;
use std::ffi::c_void;

use crate::units::build::GOAL_BUILD_REPAIR;
use crate::units::gather::GOAL_GATHER;
use crate::units::goal_obj::{self, GoalMutation, GoalSeed};
use crate::units::host::EeGoalSpec;
use crate::units::host::EE_UNIT_ID_NONE;
use crate::units::location::GOAL_LOCATION;
use crate::units::rust_goal::{
    EeUnitsGoalIo, GOAL_CAST_CALAMITY, GOAL_EXPLORE, GOAL_HEAL_UNIT, GOAL_PATROL, GOAL_UNLOAD_TRANSPORT,
};

/// `kGoalAttackUnit`, `kGoalAttackGround` (ee/EEUnitGoal.h).
pub(crate) const GOAL_ATTACK_UNIT: u8 = 2;
pub(crate) const GOAL_ATTACK_GROUND: u8 = 3;

/// What a spec makes: `EEUnitGoal::Make(kind, arg)`, then the body `op` with `a`, `b` and the block (`i`, `f`); a
/// location goal's group movement set afterwards (`SetUseGroupMovement`) when given.
#[derive(Debug, Clone, PartialEq)]
pub struct GoalPlan {
    pub kind: u8,
    pub arg: bool,
    pub op: GoalAction,
    pub a: u64,
    pub b: u64,
    pub i: [i64; 4],
    pub f: [f32; 4],
    pub group_movement: Option<bool>,
}

impl GoalPlan {
    fn new(kind: u8, arg: bool, op: GoalAction, a: u64, b: u64) -> Self {
        GoalPlan { kind, arg, op, a, b, i: [0; 4], f: [0.0; 4], group_movement: None }
    }
}

/// The location goal's block (`NewLocationGoal`: forced move, facing, auto waypoint, group path state; the point
/// and the yaw).
fn location(arg: bool, forced: bool, face: bool, point: [f32; 3], yaw: f32) -> GoalPlan {
    let mut p = GoalPlan::new(GOAL_LOCATION, arg, GoalAction::NewLocation, 0, 0);
    p.i = [i64::from(forced), i64::from(face), 0, 0];
    p.f = [point[0], point[1], point[2], yaw];
    p
}

/// The plan of `spec` (None: the C++ returned NULL, a required unit is gone).
/// `unit(id)` is the unit's object (0 for none), `complex_of(object)` its `mComplexUnit`, `player_of(object)` its
/// `mPlayer`.
pub fn plan(
    spec: &EeGoalSpec,
    unit: &dyn Fn(u32) -> u64,
    complex_of: &dyn Fn(u64) -> u64,
    player_of: &dyn Fn(u64) -> u64,
) -> Option<GoalPlan> {
    use EeGoalSpec::*;
    let resolve_required = |id| {
        let handle = unit(id);
        (handle != 0).then_some(handle)
    };
    Some(match *spec {
        Explore { b1c } => GoalPlan::new(GOAL_EXPLORE, b1c, GoalAction::NewExplore, 0, 0),
        AttackGround { point, b1c } => {
            let mut p = GoalPlan::new(GOAL_ATTACK_GROUND, b1c, GoalAction::NewGround, 0, 0);
            p.f[..3].copy_from_slice(&point);
            p
        }
        AttackUnit { attacker, target, b1c, convert } => {
            let target = resolve_required(target)?;
            GoalPlan::new(GOAL_ATTACK_UNIT, b1c, GoalAction::NewAttack { convert }, unit(attacker), target)
        }
        Gather { resource, dropoff, b1c } => {
            GoalPlan::new(GOAL_GATHER, b1c, GoalAction::NewGather, unit(resource), unit(dropoff))
        }
        Heal { target, b1c } => GoalPlan::new(GOAL_HEAL_UNIT, b1c, GoalAction::NewHeal, resolve_required(target)?, 0),
        Patrol { b1c } => GoalPlan::new(GOAL_PATROL, b1c, GoalAction::PatrolNewEmpty, 0, 0),
        PatrolRoute { route, target, b1c } => {
            GoalPlan::new(GOAL_PATROL, b1c, GoalAction::NewPatrol, route.0 as usize as u64, unit(target))
        }
        Location { point, forced, rotating, facing, group_movement } => {
            let mut p = location(true, forced, rotating, point, facing);
            p.group_movement = Some(group_movement);
            p
        }
        Unload { first, tile, b1c } => {
            let mut p = GoalPlan::new(
                GOAL_UNLOAD_TRANSPORT,
                b1c,
                GoalAction::NewUnload,
                complex_of(resolve_required(first)?),
                0,
            );
            p.i[..2].copy_from_slice(&tile.map(|v| i64::from(v as i32)));
            p
        }
        Move { point: [x, y], b1c } => location(b1c, true, false, [x, y, 0.], 0.),
        Build { target, b1c } => {
            let target = resolve_required(target)?;
            GoalPlan::new(GOAL_BUILD_REPAIR, b1c, GoalAction::NewBuild, player_of(target), target)
        }
        Cast { caster, target, tile: [x, y], technology, b1c } => {
            let mut p = GoalPlan::new(
                GOAL_CAST_CALAMITY,
                b1c,
                GoalAction::NewCalamity,
                resolve_required(caster)?,
                unit(target),
            );
            p.i[..3].copy_from_slice(&[x, y, technology].map(i64::from));
            p
        }
    })
}

/// Resolve the complete plan under the caller's borrow. Looking the unit up
/// through the host here would re-enter the world for each goal argument.
fn plan_in(w: &crate::World, spec: &EeGoalSpec) -> Option<GoalPlan> {
    let units = w.units();
    let unit = |id| w.unit_ids.resolve(id, crate::units::ffi::UnitLookup::Live) as u64;
    let complex_of = |u: u64| units.get_by_handle(u).map_or(0, |unit| units.handle_of_opt(unit.unit.mComplexUnit));
    let player_of =
        |u: u64| units.get_by_handle(u).map_or(0, |unit| crate::units::rec::player_handle_in(w, unit.rts.mPlayer));
    plan(spec, &unit, &complex_of, &player_of)
}

/// Seed self-contained orders in the allocation borrow. Orders acquiring
/// external references must keep their original constructor and callback order.
/// Without a registered host even a location only receives its final movement edit.
fn prepare(plan: GoalPlan, has_host: bool) -> (GoalSeed, bool, Option<GoalPlan>) {
    let deferred = |p: GoalPlan| (GoalSeed::Bare(p.kind), p.arg, Some(p));
    if !has_host {
        return deferred(plan);
    }
    let [x, y, z, yaw] = plan.f;
    let seed = match (plan.kind, plan.op, plan.group_movement) {
        (GOAL_LOCATION, GoalAction::NewLocation, movement) => {
            GoalSeed::Location(crate::units::location::EeUnitsLocationGoal {
                location: [x, y, z],
                yaw,
                forced_move: plan.i[0] != 0,
                should_face: plan.i[1] != 0,
                auto_waypoint: plan.i[2] != 0,
                group_movement: movement.unwrap_or(false),
                group_path_state: plan.i[3] as u8,
            })
        }
        (GOAL_ATTACK_GROUND, GoalAction::NewGround, None) => GoalSeed::Ground([x, y, z]),
        (GOAL_PATROL, GoalAction::PatrolNewEmpty, None) => GoalSeed::Patrol,
        (GOAL_EXPLORE, GoalAction::NewExplore, None) => GoalSeed::Explore,
        _ => return deferred(plan),
    };
    (seed, plan.arg, None)
}

enum Order<'a> {
    Spec(&'a EeGoalSpec),
    Plan(&'a GoalPlan),
}
impl GoalMutation for Order<'_> {
    type Pending = Option<(u64, Option<GoalPlan>)>;
    fn prepare_in(self, world: &mut crate::World, registered: bool) -> Self::Pending {
        let plan = match self {
            Self::Spec(spec) => plan_in(world, spec)?,
            Self::Plan(plan) => plan.clone(),
        };
        let (seed, arg, deferred) = prepare(plan, registered);
        Some((seed.insert_in(world, arg, registered)?, deferred))
    }
}

fn make_from(owner: Option<&dyn crate::world::game_hooks::GameWorld>, order: Order<'_>) -> Option<u64> {
    let (service, prepared) = order.commit_for(owner);
    let (goal, deferred) = prepared?;
    if let Some(body) = deferred {
        initialize(owner, service, goal, &body);
    }
    Some(goal)
}

/// Resolve all handles and allocate before any constructor can re-enter the World.
pub fn new_goal(spec: &EeGoalSpec) -> *mut c_void {
    make_from(None, Order::Spec(spec)).unwrap_or(0) as usize as *mut c_void
}

/// Resolve all handles in `owner` and allocate before any constructor can re-enter the World.
pub fn new_goal_in(owner: &dyn crate::world::game_hooks::GameWorld, spec: &EeGoalSpec) -> u64 {
    make_from(Some(owner), Order::Spec(spec)).unwrap_or(0)
}

/// `goal->Clone()`: the kind's clone with the goal's own argument. The copy's handle.
pub fn clone(goal: u64) -> u64 {
    crate::units::goal_obj::clone_goal(goal)
}

/// `goal->Clone()` in `owner`: the kind's clone with the goal's own argument.
pub fn clone_in(owner: &dyn crate::world::game_hooks::GameWorld, goal: u64) -> u64 {
    crate::units::goal_obj::clone_goal_in(owner, goal)
}

/// The cargo test follows the saved ID index and its store fallback.
pub(super) fn can_unload_in(world: &crate::World, unit: u32) -> bool {
    if unit == EE_UNIT_ID_NONE {
        return false;
    }
    let key = crate::world::unit::UnitKey::SavedOrLegacy(crate::ids::SavedUnitId::new(unit));
    let Some((_, source)) = key.resolve(world) else {
        return false;
    };
    let carries = source.unit.mUnitClass.and_then(|id| world.class(id)).is_some_and(|c| {
        matches!(c.fields.mCategory, 0x10 | 0x11 | 0x12 | 0x21 | 0x1d) || c.fields.mIsParatrooperBomber
    });
    carries
        && source.unit.mComplexUnit.and_then(|id| world.units().get(id)).is_some_and(|u| !u.complex.mCargo.is_empty())
}

/// SetTransport follows the live registry, which may still refer to an
/// older generation during reload. Invoke only after releasing the arena.
pub(super) fn transport_assignment(
    world: &crate::World,
    goal: u64,
    unit: u32,
) -> (crate::units::goal_obj::GoalCall, u64) {
    let units = world.units();
    let complex =
        crate::units::ffi::resolve_unit_in(world, unit).map_or(0, |u| units.handle_of_opt(u.unit.mComplexUnit));
    let call = crate::units::goal_obj::GoalCall::from_record(
        world.goals().service,
        goal,
        GoalAction::UnloadSetTransport,
        world.goals().get_raw(goal),
    );
    (call, complex)
}

/// The unload goal's `CanUnloadAtDestination()`.
pub fn can_unload(goal: u64) -> bool {
    crate::units::goal_obj::invoke(goal, GoalAction::UnloadCanUnload, (0, 0)) != 0
}

/// The unload goal's `CanUnloadAtDestination()` in `owner`.
pub fn can_unload_goal_in(owner: &dyn crate::world::game_hooks::GameWorld, goal: u64) -> bool {
    crate::units::goal_obj::invoke_in(owner, goal, GoalAction::UnloadCanUnload, (0, 0)) != 0
}

/// Carries out a plan: the goal made, its body called, the group movement set. The goal's handle.
pub fn make(p: &GoalPlan) -> u64 {
    make_from(None, Order::Plan(p)).expect("a resolved plan has no missing inputs")
}

/// Carries out a plan in `owner`.
pub fn make_in(owner: &dyn crate::world::game_hooks::GameWorld, p: &GoalPlan) -> u64 {
    make_from(Some(owner), Order::Plan(p)).expect("a resolved plan has no missing inputs")
}

fn initialize(
    owner: Option<&dyn crate::world::game_hooks::GameWorld>,
    service: Option<goal_obj::GoalServiceFn>,
    goal: u64,
    p: &GoalPlan,
) {
    let mut io = EeUnitsGoalIo::default();
    io.i[..4].copy_from_slice(&p.i);
    io.f[..4].copy_from_slice(&p.f);
    crate::units::goal_obj::initialize_for_owner(owner, service, goal, p.kind, p.op, (p.a, p.b), &mut io);
    if let Some(g) = p.group_movement {
        crate::units::goal_calls::set_group_movement_for_owner(owner, goal, g);
    }
}

#[cfg(test)]
#[path = "goal_spec_tests.rs"]
mod tests;
