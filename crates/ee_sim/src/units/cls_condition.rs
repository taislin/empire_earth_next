//! The unit classes' trigger answers (R5b.4, the thirty-fourth round): `EEUnitClass::EvaluateCondition`'s dispatch by
//! the class's kind and every kind's body (the citizens', priests', buildings', gate's, mine's, ships', helicopters',
//! spaceships' and the fortress's), and the common answer every kind falls back on (`BaseEvaluateCondition`,
//! EEUnitAI.cpp 0x62e47a), over the unit records and [`CondHost`].
//!
//! Each answer is 0 (false), 1 (true) or 2 (true from an active goal that is not the unit's current goal). The
//! shots' kinds (torpedo, missile, projectile) answer through ee_combat's goals ([`Answer::Combat`]); the landing
//! kinds through cls_air.rs (the host's `landing`).
//!
//! The reads with no record (the goals, the behaviour, the herd, the attackers, the reach and damage tests, the
//! path manager's statements) are the host's operations, each the original's expression or statement; the unit's
//! and its class's plain members are read from their records in place at the moment the original read them, so a
//! statement that changes the unit (an obstacle's wait, a path refresh) is seen by the reads after it. Pinned by
//! USST kind 2 (every trigger's answer, golden from the C++ bodies).
//!
//! The original bodies: the common one 0x62e47a; the citizen's 0x60d10e, the priest's 0x60dd2d, the building's
//! 0x60fb85, the temple's 0x6100c1, the fortress's 0x610357, the gate's 0x611c35, the priest helicopter's 0x613344,
//! the helicopter transport's 0x6137f8, the mine's 0x61726d, the ship's 0x617eb2, the dock's 0x6183f8, the fishing
//! boat's 0x618664, the priest ship's 0x618942, the spaceship's 0x61a59e and 0x61ab3b, the submarine's 0x61b010.

// the original's statements as written (a flag set in a match arm, its float constants' bits)
// `c_long` is 32 bits on Windows and 64 on LP64 (the casts are needed there)
#![allow(clippy::float_cmp, clippy::unnecessary_cast)]

use crate::units::kinds::*;
use crate::units::unit_class_fields::EeUnitsUnitClassFields;
use crate::units::uu::EeUnitsUuUnit;
use ee_base::math::types::{Ge3DPoint, GeTransformation};

/// What `EvaluateCondition` answers for a class.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Answer {
    /// the answer (0, 1 or 2)
    Value(i32),
    /// a shot's: ee_combat's goal condition answers (`CombatGoal::Torpedo`, the missile's member, the projectile's)
    Combat(CombatKind),
}

/// The shot kinds whose triggers ee_combat answers.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CombatKind {
    Torpedo,
    Missile,
    Projectile,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WaypointCheck {
    Empty,
    Next,
    Arrived,
    Last,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Member {
    SelectRelease,
    EruptVolcano,
    HasSunk,
    EnemiesNear,
    PasserNear,
}
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum MapCheck {
    OffMap,
    Space,
    Stray,
}

/// Safe unit snapshot for condition evaluation.
#[derive(Clone, Default)]
pub struct CondUnit {
    pub uu: EeUnitsUuUnit,
    pub cx: crate::units::unit_fields::EeUnitsComplexUnitFields,
    pub unit: crate::units::unit_fields::EeUnitsUnitFields,
    pub class: EeUnitsUnitClassFields,
}

/// Active goals can answer a trigger directly. Otherwise the base trigger
/// uses the flags captured before the goal ran, if it requested those flags.
pub enum GoalAnswer {
    Matched(u64),
    Fallback(Option<Goal>),
    /// No goal body ran, so the first trigger read still describes the unit.
    Inactive {
        last_attacker: u64,
        cargo: usize,
    },
}

/// Which linked records the trigger needs in addition to the unit's own state.
/// Queue traversal and target lookups are deliberately opt-in.
#[derive(Clone, Copy)]
pub enum Focus {
    CurrentGoal,
    ActiveGoal,
    Evaluate,
    Herd,
    Unit,
    Terrain,
    Orders,
    AutoWaypoint,
    GoalClock(u64),
    Motion,
    Attack,
    Contact,
    Target(u64),
}

#[derive(Default)]
pub struct TriggerState {
    pub(super) goal: Option<Goal>,
    pub(super) evaluation: Option<crate::units::goal_obj::GoalCall>,
    pub herd: Option<HerdTrigger>,
    pub state_goal: u64,
    pub power: i32,
    pub last_attacker: u64,
    pub cargo: usize,
    pub position: [f32; 3],
    pub line_of_sight: f32,
    pub initial_contact: [f32; 3],
    pub distance_squared: f32,
    pub tile: (i32, f32),
    pub crusader: bool,
    pub attack: Option<AttackGoal>,
    pub mine_depleted: bool,
    pub location_queued: bool,
    pub auto_waypoint_queued: bool,
    pub elapsed: u32,
    pub max_velocity: f32,
    pub fighter_goal: bool,
    pub secondary_target: bool,
}

pub struct HerdTrigger {
    pub animal: u64,
    pub can_attack: bool,
}

/// A secondary target only counts for a live attack goal with a surviving target.
fn has_secondary_target(world: &crate::World, u: &crate::world::Unit) -> bool {
    let Some(goal) = u.complex.mGoalState.and_then(|id| world.goals().get(id)) else { return false };
    if goal.kind != crate::combat::goal_dispatch::GOAL_ATTACK_UNIT {
        return false;
    }
    let crate::world::GoalKind::AttackUnit(attack) = &goal.state else { return false };
    world.units().get_by_handle(attack.target).is_some_and(|u| u.unit.mHitPoints > 0)
}

/// Resolve both the goal and its target against the same unit generation.
fn attack_goal(world: &crate::World, unit: u64, id: crate::ids::GoalId) -> Option<AttackGoal> {
    use crate::units::{cu_records::Query, rec};
    let goal = world.goals().get(id)?;
    if goal.kind != crate::combat::goal_dispatch::GOAL_ATTACK_UNIT {
        return None;
    }
    let crate::world::GoalKind::AttackUnit(attack) = &goal.state else {
        return Some(AttackGoal::default());
    };
    let target = attack.target;
    let on_map = rec::unit_in(world, target).is_some_and(|u| u.rts.mTileNode.is_some());
    Some(AttackGoal {
        valid: target != 0
            && (!on_map
                || Query::ComplexDisabled.get(world, target) == 0
                || Query::ComplexProtected.get(world, target) != 0),
        friendly: target != 0
            && (Query::SamePlayer(target).get(world, unit) != 0 || Query::Stance(target).get(world, unit) == 0),
        conversion: attack.convert != 0,
    })
}

impl TriggerState {
    /// Capture related values before a trigger can call back into the game.
    pub(crate) fn read(world: &crate::World, source: Option<&crate::world::Unit>, focus: Focus) -> Self {
        // Evaluating an active goal may replace it or change its start time.
        // Read the original generation against the current simulation clock.
        if let Focus::GoalClock(goal) = focus {
            let start = crate::units::goal_obj::goal_start_time_in(world, goal);
            let now = crate::world::WorldView::from_world(world).map_or(0, |view| view.game_time() as u32);
            return TriggerState { elapsed: now.wrapping_sub(start), ..Default::default() };
        }
        let Some(u) = source else { return Self::default() };
        // A herd and the member's attack capability must describe the
        // same generation. Read the animal table after releasing the world.
        if matches!(focus, Focus::Herd) {
            let herd = {
                let handle = crate::ids::HerdHandle::opt_raw(u.complex.mHerd) as u64;
                (handle != 0).then(|| HerdTrigger {
                    animal: world.areas().herd_fields(handle).map_or(0, |herd| herd.mAnimal),
                    can_attack: u
                        .unit
                        .mUnitClass
                        .and_then(|id| world.class(id))
                        .is_some_and(|class| class.fields.mAttack > 0),
                })
            };
            return TriggerState { herd, ..Default::default() };
        }
        if matches!(focus, Focus::Motion) {
            let max_velocity = crate::units::pm_flight::rates_in(world, u).linear.max;
            return TriggerState { max_velocity, ..Default::default() };
        }
        // Orders are also available for simple units.
        if matches!(focus, Focus::Orders | Focus::AutoWaypoint) {
            if matches!(focus, Focus::AutoWaypoint) {
                let automatic = u
                    .complex
                    .mGoalState
                    .is_some_and(|goal| crate::units::goals::auto_waypoint_in(world.goals(), goal.to_raw()));
                return TriggerState {
                    auto_waypoint_queued: automatic && u.owned_goal_queue(0).is_some_and(|q| q.len() > 1),
                    ..Default::default()
                };
            }
            return TriggerState {
                location_queued: u.owned_goal_queue(0).is_some_and(|queue| {
                    queue.goals.iter().any(|&id| Goal::from_world(world, id).is_unforced_location())
                }),
                fighter_goal: u.owned_goal_queue(1).and_then(|queue| queue.goals.first()).is_some_and(|&id| id != 0),
                secondary_target: has_secondary_target(world, u),
                ..Default::default()
            };
        }
        if u.rts.mObjectKind.mValue != crate::units::kinds::EE_OBJECT_COMPLEX_UNIT {
            return TriggerState::default();
        }
        let cx = &u.complex;
        let mut state = TriggerState {
            state_goal: cx.mGoalState.map_or(0, crate::ids::GoalId::to_raw),
            power: cx.mPower,
            last_attacker: world.units().handle_of_opt(cx.mLastAttacker),
            cargo: cx.mCargo.len(),
            ..Default::default()
        };
        match focus {
            Focus::CurrentGoal | Focus::ActiveGoal | Focus::Evaluate => {
                let id = match focus {
                    Focus::CurrentGoal => cx.mGoalState,
                    _ => cx.mActiveGoal,
                };
                if let Some(id) = id {
                    let link = crate::units::goal_obj::GoalLink::read(world, Some(id));
                    state.goal = Some(Goal::from_record(link.handle, link.record));
                    if matches!(focus, Focus::Evaluate) {
                        state.evaluation = Some(link.prepare(crate::units::rust_goal::GoalAction::Evaluate));
                    }
                }
            }
            Focus::Terrain => {
                let m = &u.physical_model.location.m;
                state.position = [m[0][3], m[1][3], m[2][3]];
                if let Some(tile) = u.rts.mTile.and_then(|pos| world.map()?.tile_at_pos(pos)) {
                    state.tile = (tile.terrain_type(), tile.height());
                }
                state.mine_depleted = cx
                    .mMine
                    .and_then(|id| world.units().get(id))
                    .is_none_or(|m| !m.rts.mIsValid || m.unit.mResourceAmount <= 0);
            }
            Focus::Contact => {
                let base =
                    u.unit.mStats.and_then(|id| world.upgrade(id.raw_u64())).map_or(0., |s| s.fields.mLineOfSight);
                state.line_of_sight = base + cx.mSight;
                let p = cx.mInitialContactLocation;
                state.initial_contact = [p.x, p.y, p.z];
            }
            Focus::Attack => {
                state.attack = cx.mGoalState.and_then(|id| attack_goal(world, u.as_handle(), id));
                state.crusader = u
                    .unit
                    .mUnitClass
                    .and_then(|id| world.class(id))
                    .is_some_and(|class| matches!(class.fields.mUnitType, 0x2e6..=0x2e9));
            }
            Focus::Target(target) => {
                if let Some(other) = world.units().get_by_handle(target) {
                    state.distance_squared = crate::units::unit_geom::distance_squared_y_first(
                        crate::units::unit_geom::physical_xy(Some(u)),
                        crate::units::unit_geom::physical_xy(Some(other)),
                    );
                }
            }
            Focus::Unit | Focus::Motion | Focus::Orders | Focus::AutoWaypoint | Focus::GoalClock(_) | Focus::Herd => {}
        }
        state
    }
}

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub struct Owner {
    pub computer: bool,
    pub human: bool,
}

#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub struct AttackGoal {
    pub valid: bool,
    pub conversion: bool,
    pub friendly: bool,
}

/// The world the trigger answers ask.
pub trait CondHost {
    /// a unit's snapshot
    fn unit_snap(&mut self, obj: u64) -> CondUnit;
    /// Resolve the active or state goal and its flags together when the host
    /// owns both records. Replay hosts retain the original operation order.
    fn goal_info(&mut self, unit: u64, state: bool) -> Option<Goal>;
    fn evaluate_active(&mut self, unit: u64, event: u32, flags: bool) -> GoalAnswer;
    /// a class object's record
    fn class(&mut self, class: u64) -> EeUnitsUnitClassFields;
    /// unit `a`'s location (`mPhysicalModel.GetLocation()`'s x, y, z)
    fn location(&mut self, unit: u64) -> [f32; 3];
    fn trigger_state(&mut self, unit: u64, focus: Focus) -> TriggerState;
    fn goal_elapsed(&mut self, unit: u64, goal: u64, ms: u32) -> bool;
    fn goal_target(&mut self, unit: u64, goal: u64) -> u64;
    fn auto_waypoint(&mut self, unit: u64) -> bool;
    fn waypoint_step(&mut self, unit: u64, check: WaypointCheck) -> bool;
    fn waypoints(&mut self, unit: u64) -> usize;
    fn in_reach(&mut self, unit: u64, target: u64) -> bool;
    fn can_reach(&mut self, unit: u64, target: u64) -> bool;
    fn condition_target(&mut self, unit: u64) -> u64;
    fn distance_3d(&mut self, unit: u64, point: [f32; 3]) -> f32;
    fn move_freely(&mut self, unit: u64) -> bool;
    fn conversion_cost(&mut self, unit: u64) -> i32;
    fn can_damage(&mut self, class: u64, family: u32, ammo: i32) -> bool;
    fn hit_distance(&mut self, unit: u64, target: u64) -> f32;
    fn enemy_in_range(&mut self, unit: u64) -> bool;
    fn can_convert(&mut self, unit: u64, target: u64) -> bool;
    fn frame_count(&mut self, unit: u64) -> u32;
    fn sunk_top_z(&mut self, unit: u64) -> f32;
    fn unit_behavior(&mut self, unit: u64) -> ee_data::tables::EeDataUnitBehaviorFields;
    fn drop_location(&mut self, unit: u64) -> (u64, [f32; 3]);
    fn response_range(&mut self, unit: u64) -> f32;
    fn owner(&mut self, unit: u64) -> Owner;
    fn map_test(&mut self, unit: u64, test: MapCheck) -> bool;
    fn obstacle(&mut self, unit: u64) -> bool;
    fn animal_fields(&mut self, animal: u64) -> ee_data::tables::EeDataAnimalFields;
    fn attack_nearby(&mut self, unit: u64, class: u64, goal: u64) -> bool;
    fn ground_z(&mut self, unit: u64, point: [f32; 3]) -> f32;
    fn has_build_target(&mut self, unit: u64) -> bool;
    fn start_next_build(&mut self, unit: u64) -> bool;
    fn member(&mut self, unit: u64, class: u64, member: Member) -> bool;
    fn launch(&mut self, unit: u64, clearance: bool) -> bool;
    /// the landing kinds' answer (cls_air.rs; None: the common one)
    fn landing(&mut self, class: u64, unit: u64, event: u32, animal: bool) -> Option<i32>;
}

// the triggers
const TRIGGER_CAN_I_TARGET_ENEMIES: u32 = 2047;
const TRIGGER_AM_I_UNDER_ATTACK: u32 = 2037;
const TRIGGER_ATTACK_MOVE_ENABLED: u32 = 2029;
const TRIGGER_AMMO_EXHAUSTED: u32 = 2058;
const TRIGGER_RELOADED: u32 = 2044;
const TRIGGER_ATTACKER_IS_NOT_BUILDING: u32 = 2043;
const TRIGGER_ATTACKER_IS_REACHABLE: u32 = 2040;
const TRIGGER_CAN_DAMAGE_ATTACKER: u32 = 2041;
const TRIGGER_CAN_FLEE: u32 = 2045;
const TRIGGER_CAN_I_MOVE_FREELY: u32 = 2050;
const TRIGGER_CAN_I_PURSUE_PAST_INITIAL_CONTACT_LOS: u32 = 2051;
const TRIGGER_ENEMY_INSIDE_INITIAL_CONTACT_LOS: u32 = 2048;
const TRIGGER_ENEMY_WITHIN_MINIMUM_RANGE: u32 = 2035;
const TRIGGER_HAS_VALID_INITIAL_CONTACT_LOCATION: u32 = 2052;
const TRIGGER_IS_ATTACKER_IN_RETALIATION_RANGE: u32 = 2039;
const TRIGGER_RETURNS_TO_INITIAL_CONTACT_LOCATION: u32 = 2049;
const TRIGGER_UNIT_IDLE_OR_ATTACKING_DEFENSELESS_BUILDING: u32 = 2057;
const TRIGGER_ATTACKER_IN_WEAPON_RANGE: u32 = 2060;
const TRIGGER_GOAL_IS_LOCATION: u32 = 5009;
const TRIGGER_SAFE_LOCATION_FOUND: u32 = 11001;
const TRIGGER_TAKING_LIGHT_DAMAGE: u32 = 5000;
const TRIGGER_GOAL_IS_UNIT: u32 = 5010;
const TRIGGER_ENEMY_UNIT_IN_LOS: u32 = 5015;
const TRIGGER_OWNER_IS_COMPUTER: u32 = 5014;
const TRIGGER_OWNER_IS_HUMAN: u32 = 5013;
const TRIGGER_GOAL_IS_PLAYER_INITIATED: u32 = 5016;
const TRIGGER_ONE_SECOND_ELAPSED: u32 = 5024;
const TRIGGER_GOAL_IS_ATTACK_LOCATION: u32 = 5023;
const TRIGGER_UNIT_HAS_GOAL: u32 = 5022;
const TRIGGER_GOAL_IS_CALAMITY: u32 = 5020;
const TRIGGER_GOAL_IS_EXPLORE: u32 = 5017;
const TRIGGER_TWO_SECONDS_ELAPSED: u32 = 5025;
const TRIGGER_LOCATION_OFF_MAP: u32 = 5027;
const TRIGGER_LOCATION_IN_SPACE: u32 = 5031;
const TRIGGER_GOAL_IS_NOT_CALAMITY: u32 = 5030;
const TRIGGER_LOCATION_WAY_OFF_MAP: u32 = 5028;
const TRIGGER_ONE_AND_A_HALF_SECONDS_ELAPSED: u32 = 5029;
const TRIGGER_THREE_SECONDS_ELAPSED: u32 = 5026;
const TRIGGER_CARGO_IS_EMPTY: u32 = 5032;
const TRIGGER_UNIT_HIT_SPACE: u32 = 5033;
const TRIGGER_REACHED_BOTTOM_OF_SPACE: u32 = 5034;
const TRIGGER_DYING_ANIMATION_FINISHED: u32 = 6000;
const TRIGGER_CAN_I_MOVE: u32 = 8012;
const TRIGGER_MOVE_PREPARATION_COMPLETE: u32 = 8000;
const TRIGGER_UNIT_ROTTED_AWAY: u32 = 6002;
const TRIGGER_RESOURCE_DEPLETED: u32 = 4008;
const TRIGGER_RESOURCES_ROTTED_AWAY: u32 = 6001;
const TRIGGER_OBSTACLE_DETECTED: u32 = 9000;
const TRIGGER_SHOULD_MOVE_TO_NEXT_AUTO_WAYPOINT: u32 = 9016;
const TRIGGER_GOAL_IS_PATROL: u32 = 9013;
const TRIGGER_NO_MORE_WAYPOINTS: u32 = 9006;
const TRIGGER_NEXT_WAYPOINT_RETRIEVED: u32 = 9005;
const TRIGGER_NEXT_PATROL_POINT_RETRIEVED: u32 = 8010;
const TRIGGER_ARRIVED_AT_MOVE_WAYPOINT: u32 = 9004;
const TRIGGER_ONE_WAYPOINT_REMAINING: u32 = 9017;
const TRIGGER_IS_ADULT: u32 = 19005;
const TRIGGER_IS_BABY: u32 = 19004;
const TRIGGER_HEAL_SEARCH_TIME_ELAPSED: u32 = 18000;
const TRIGGER_GOAL_IS_NOT_ATTACK: u32 = 12014;
const TRIGGER_HAS_GROUP_ATTACK: u32 = 19006;
const TRIGGER_CAN_I_SEE_ENEMY: u32 = 20002;
const TRIGGER_ENEMY_UNIT_SPOTTED: u32 = 5004;
const TRIGGER_SHOULD_I_RETALIATE: u32 = 20001;
const TRIGGER_SHOULD_I_RUN: u32 = 20000;
const TRIGGER_GOAL_IS_NOT_PLAYER_INITIATED: u32 = 5021;
const TRIGGER_HAS_PARENTAL_VENGANCE: u32 = 19008;
const TRIGGER_HAS_GROUP_FLEE: u32 = 19007;
const TRIGGER_ALWAYS_TRUE: u32 = 5018;
// the citizens'
const TRIGGER_BUILDING_IN_BUILD_QUEUE: u32 = 4024;
const TRIGGER_BUILD_QUEUE_EMPTY: u32 = 4032;
const TRIGGER_SMART_TASK_NOT_ASSIGNED: u32 = 4033;
const TRIGGER_GOAL_IS_REPAIR_SITE: u32 = 5011;
/// the citizens' triggers their active goal answers
const CITIZEN_GOAL_TRIGGERS: [u32; 22] = [
    2001, // BuildingDestroyed
    4001, // BuildingRepaired
    4003, // ResourceCapacityFilled
    4005, // ResourceCapacityEmpty
    4006, // NewResourceFound
    4008, // ResourceDepleted
    4009, // ResourceInRange
    4010, // StorageInRange
    4011, // StorageFound
    4014, // RepairSiteInRange
    4020, // StorageDestroyed
    4021, // BuildSiteClear
    4022, // BuildSiteVisible
    4023, // BuildSiteValid
    4026, // ResourceAccessible
    4027, // WaitingAreaInRange
    4028, // ResourceTargetIsTree
    4029, // OpenPositionAvailable
    4031, // GoalIsBuild
    5007, // GoalIsResource
    5008, // GoalIsStorage
    5019, // GoalIsWaitingArea
];
// the priests'
const TRIGGER_ATTACKER_IS_LEGAL_CONVERSION_TARGET: u32 = 15009;
const TRIGGER_HAS_ENOUGH_MANA_FOR_CONVERSION: u32 = 15008;
const TRIGGER_CONVERT_GOAL_STILL_VALID: u32 = 15006;
const TRIGGER_GOAL_IS_NOT_CONVERSION: u32 = 15005;
const TRIGGER_GOAL_IS_CONVERSION: u32 = 15004;
const TRIGGER_ENEMY_UNIT_CONVERTED: u32 = 15001;
// the buildings'
const TRIGGER_AIRPLANE_AVAILABLE_TO_LAUNCH: u32 = 13000;
const TRIGGER_CHOOSE_RANDOM_VOLCANO_TARGET: u32 = 2030;
const TRIGGER_SECONDARY_TARGET_FOUND: u32 = 1004;
const TRIGGER_CALAMITY_TARGET_STILL_VALID: u32 = 15007;
const TRIGGER_NO_LAUNCH_REQUESTS: u32 = 13003;
const TRIGGER_TAKEOFF_CLEARANCE_GRANTED: u32 = 13001;
const TRIGGER_LAUNCHED_AIRPLANE: u32 = 13002;
const TRIGGER_FIGHTER_HAS_GOAL: u32 = 16000;
// the gate's
const TRIGGER_IS_OPEN: u32 = 17000;
const TRIGGER_IS_CLOSED: u32 = 17001;
const TRIGGER_LOCKED: u32 = 17004;
const TRIGGER_NOT_LOCKED: u32 = 17005;
const TRIGGER_SPECIAL_UNIT_IN_OPENING_RANGE: u32 = 17006;
const TRIGGER_SPECIAL_UNIT_NOT_IN_OPENING_RANGE: u32 = 17007;
const TRIGGER_UNIT_IN_OPENING_RANGE: u32 = 17002;
const TRIGGER_UNIT_NOT_IN_OPENING_RANGE: u32 = 17003;

const GOAL_LOCATION: u32 = 1;
const GOAL_ATTACK_UNIT: u32 = 2;
const GOAL_ATTACK_GROUND: u32 = 3;
const GOAL_BUILD_REPAIR: u32 = 4;
const GOAL_PATROL: u32 = 9;
const GOAL_EXPLORE: u32 = 10;
const GOAL_CAST_CALAMITY: u32 = 11;
const FAMILY_BUILDING: u32 = 3;
const TERRAIN_SPACE: i32 = 12;
const UNIT_TYPE_CAPITOL: u32 = 0x29;
const UNIT_TYPE_SPACE_TURRET: u32 = 0x302;
const UNIT_TYPE_ORBITAL_SPACE_STATION: u32 = 0x31f;
const UNIT_TYPE_SPACE_DOCK: u32 = 0x2d8;
/// the "no heading" marker of `mInitialContactHeading` (EEUnitAI.cpp `kUnitAINoHeading`)
const NO_HEADING: f32 = -10000.0;
/// `kUnitAIDiveDepth`: the bottom of space
const DIVE_DEPTH: f32 = -6.0;
/// `kBuildingSunk`: below it a building is gone; the fortress's the same
const BUILDING_SUNK: f32 = -2.0;
/// `kGateOpen`, `kGateClosed`: the gate's open fraction
const GATE_OPEN: f32 = 1.0;
const GATE_CLOSED: f32 = 0.0;

/// A goal's kind and flags.
#[derive(Clone, Copy, Debug)]
pub struct Goal {
    pub(super) obj: u64,
    kind: u32,
    b1c: bool,
    forced: bool,
}

impl Goal {
    pub(crate) fn is_unforced_location(self) -> bool {
        self.kind == GOAL_LOCATION && !self.forced
    }

    pub(crate) fn from_world(world: &crate::World, obj: u64) -> Self {
        Self::from_record(obj, world.goals().get_raw(obj))
    }

    pub(super) fn from_record(obj: u64, record: Option<&crate::world::Goal>) -> Self {
        let Some(goal) = record else {
            return Self { obj, kind: 0, b1c: false, forced: false };
        };
        let kind = u32::from(goal.kind);
        let forced =
            kind == GOAL_LOCATION && matches!(&goal.state, crate::world::GoalKind::Location(l) if l.forced_move);
        Self { obj, kind, b1c: goal.b1c, forced }
    }
}

/// The unit, its class (the `this` the body ran on) and the event.
struct Ctx {
    class: u64,
    cls: EeUnitsUnitClassFields,
    unit: u64,
    event: u32,
}

impl Ctx {
    fn cls(&self) -> &EeUnitsUnitClassFields {
        &self.cls
    }
}

fn goal<H: CondHost + ?Sized>(h: &mut H, unit: u64, state: bool) -> Option<Goal> {
    h.goal_info(unit, state)
}

/// A unit's records (the complex unit's, the unit's and its class's).
struct Rec(
    EeUnitsUuUnit,
    crate::units::unit_fields::EeUnitsComplexUnitFields,
    crate::units::unit_fields::EeUnitsUnitFields,
    EeUnitsUnitClassFields,
);

impl Rec {
    fn cx(&self) -> &crate::units::unit_fields::EeUnitsComplexUnitFields {
        &self.1
    }
    fn unit(&self) -> &crate::units::unit_fields::EeUnitsUnitFields {
        &self.2
    }
    fn hit_points(&self) -> i32 {
        self.unit().mHitPoints as i32
    }
    fn resource_amount(&self) -> i32 {
        self.unit().mResourceAmount as i32
    }
    fn class(&self) -> &EeUnitsUnitClassFields {
        &self.3
    }
    fn flag(&self, field: &bool) -> bool {
        *field
    }
}

fn rec<H: CondHost + ?Sized>(h: &mut H, unit: u64) -> Rec {
    let s = h.unit_snap(unit);
    Rec(s.uu, s.cx, s.unit, s.class)
}

/// The class's kinds (its category's entry).
pub fn class_kinds(cls: &EeUnitsUnitClassFields) -> u64 {
    EE_UNIT_CLASS_KINDS[(cls.mCategory & 0xff) as usize]
}

/// `EEUnitClass::CanAttackMove()` by the kinds.
pub fn can_attack_move(kinds: u64) -> bool {
    if kinds & EE_CLASS_KIND_AIR_ANIMAL != 0 {
        return false;
    }
    kinds
        & (EE_CLASS_KIND_HELICOPTER_TRANSPORT
            | EE_CLASS_KIND_BASIC_PRIEST
            | EE_CLASS_KIND_HELICOPTER
            | EE_CLASS_KIND_LAND
            | EE_CLASS_KIND_LANDABLE
            | EE_CLASS_KIND_NAVAL
            | EE_CLASS_KIND_SPACESHIP
            | EE_CLASS_KIND_SUBMERGED_NAVAL)
        != 0
}

/// `EEUnitClass::EvaluateCondition`: the kinds tested deepest first, as the vtables resolved an override.
pub fn condition<H: CondHost + ?Sized>(h: &mut H, class: u64, unit: u64, event: u32) -> Answer {
    let cls = h.class(class);
    let x = Ctx { class, cls, unit, event };
    let k = class_kinds(x.cls());
    let v = if k & EE_CLASS_KIND_AIR_ANIMAL != 0 {
        landing(h, &x, true)
    } else if k & EE_CLASS_KIND_FORTRESS != 0 {
        fortress(h, &x)
    } else if k & EE_CLASS_KIND_BUILDING_PRIEST != 0 {
        building_priest(h, &x)
    } else if k & EE_CLASS_KIND_GATE != 0 {
        gate(h, &x)
    } else if k & EE_CLASS_KIND_HELICOPTER_PRIEST != 0 {
        helicopter(h, &x, true)
    } else if k & (EE_CLASS_KIND_HELICOPTER_TRANSPORT | EE_CLASS_KIND_HELICOPTER) != 0 {
        helicopter(h, &x, false)
    } else if k & EE_CLASS_KIND_MINING_BUILDING != 0 {
        mining_building(h, &x)
    } else if k & (EE_CLASS_KIND_NAVAL_BUILDING | EE_CLASS_KIND_SPACE_BUILDING) != 0 {
        naval_building(h, &x)
    } else if k & EE_CLASS_KIND_NAVAL_CITIZEN != 0 {
        ship(h, &x, citizen)
    } else if k & EE_CLASS_KIND_NAVAL_PRIEST != 0 {
        ship(h, &x, priest)
    } else if k & (EE_CLASS_KIND_NAVAL_TRANSPORT | EE_CLASS_KIND_NAVAL) != 0 {
        ship(h, &x, base_of)
    } else if k & EE_CLASS_KIND_SPACE_TRANSPORT != 0 {
        spaceship(h, &x)
    } else if k & EE_CLASS_KIND_TORPEDO != 0 {
        return Answer::Combat(CombatKind::Torpedo);
    } else if k & EE_CLASS_KIND_BASIC_CITIZEN != 0 {
        citizen(h, &x)
    } else if k & EE_CLASS_KIND_BASIC_PRIEST != 0 {
        priest(h, &x)
    } else if k & EE_CLASS_KIND_BUILDING != 0 {
        building(h, &x)
    } else if k & EE_CLASS_KIND_LANDABLE != 0 {
        landing(h, &x, false)
    } else if k & EE_CLASS_KIND_MISSILE != 0 {
        return Answer::Combat(CombatKind::Missile);
    } else if k & EE_CLASS_KIND_PROJECTILE != 0 {
        return Answer::Combat(CombatKind::Projectile);
    } else if k & EE_CLASS_KIND_SPACESHIP != 0 {
        spaceship(h, &x)
    } else if k & EE_CLASS_KIND_SUBMERGED_NAVAL != 0 {
        submerged_naval(h, &x)
    } else {
        base_of(h, &x)
    };
    Answer::Value(v)
}

fn landing<H: CondHost + ?Sized>(h: &mut H, x: &Ctx, animal: bool) -> i32 {
    match h.landing(x.class, x.unit, x.event, animal) {
        Some(v) => v,
        None => base_of(h, x),
    }
}

fn base_of<H: CondHost + ?Sized>(h: &mut H, x: &Ctx) -> i32 {
    base(h, x.class, &x.cls, x.unit, x.event)
}

/// `FortressEvaluateCondition`: sunk below -2 when dying.
fn fortress<H: CondHost + ?Sized>(h: &mut H, x: &Ctx) -> i32 {
    if x.event != TRIGGER_DYING_ANIMATION_FINISHED {
        return base_of(h, x);
    }
    i32::from(h.location(x.unit)[2] < BUILDING_SUNK)
}

/// `HelicopterPriestEvaluateCondition` (`priest`) and the helicopters' and helicopter transports': dying done below
/// its tile's height, the move prepared with waypoints; the others the priest's or the common answer.
fn helicopter<H: CondHost + ?Sized>(h: &mut H, x: &Ctx, is_priest: bool) -> i32 {
    match x.event {
        TRIGGER_DYING_ANIMATION_FINISHED => {
            let terrain = h.trigger_state(x.unit, Focus::Terrain);
            i32::from(terrain.position[2] < terrain.tile.1)
        }
        TRIGGER_MOVE_PREPARATION_COMPLETE => i32::from(h.waypoints(x.unit) > 0),
        _ if is_priest => priest(h, x),
        _ => base_of(h, x),
    }
}

/// `SpaceshipEvaluateCondition` and the space transport's (`SpaceshipVirtualA0`): dying done at once, the move
/// prepared with waypoints.
fn spaceship<H: CondHost + ?Sized>(h: &mut H, x: &Ctx) -> i32 {
    match x.event {
        TRIGGER_DYING_ANIMATION_FINISHED => 1,
        TRIGGER_MOVE_PREPARATION_COMPLETE => i32::from(h.waypoints(x.unit) > 0),
        _ => base_of(h, x),
    }
}

/// The ships' (naval, naval transport, naval citizen and priest): dying done once sunk below the water; the others
/// `other`'s.
fn ship<H: CondHost + ?Sized>(h: &mut H, x: &Ctx, other: fn(&mut H, &Ctx) -> i32) -> i32 {
    if x.event != TRIGGER_DYING_ANIMATION_FINISHED {
        return other(h, x);
    }
    i32::from(sunk(h, x.unit))
}

/// Apply the model's internal transform in world orientation, then scale. The
/// original ship test replaces the entire translation with GetPosition *last*.
pub(crate) fn sunk_transform(
    position: [f32; 3],
    location: GeTransformation,
    internal: GeTransformation,
    scale: f32,
) -> GeTransformation {
    let mut transform = location.compose(&internal);
    transform.scale(scale, scale, scale);
    for (row, value) in transform.m.iter_mut().zip(position) {
        row[3] = value;
    }
    transform
}

/// The ship and naval building are sunk only when their whole box lies below water.
pub(crate) fn sunk<H: CondHost + ?Sized>(h: &mut H, unit: u64) -> bool {
    h.sunk_top_z(unit) < 0.0
}

/// `SubmergedNavalEvaluateCondition`: dying done below the ground.
fn submerged_naval<H: CondHost + ?Sized>(h: &mut H, x: &Ctx) -> i32 {
    if x.event != TRIGGER_DYING_ANIMATION_FINISHED {
        return base_of(h, x);
    }
    let point = h.trigger_state(x.unit, Focus::Terrain).position;
    let z = point[2];
    let height = h.ground_z(x.unit, point);
    i32::from(z < height)
}

/// `BasicCitizenEvaluateCondition`.
fn citizen<H: CondHost + ?Sized>(h: &mut H, x: &Ctx) -> i32 {
    let flag = match x.event {
        TRIGGER_BUILDING_IN_BUILD_QUEUE => h.has_build_target(x.unit) && h.start_next_build(x.unit),
        TRIGGER_BUILD_QUEUE_EMPTY => !h.has_build_target(x.unit),
        // true while the citizen still has a goal (EEUnitClassPeople.cpp's note on the original's sense)
        TRIGGER_SMART_TASK_NOT_ASSIGNED => goal(h, x.unit, true).is_some(),
        TRIGGER_GOAL_IS_REPAIR_SITE => goal(h, x.unit, false).is_some_and(|g| g.kind == GOAL_BUILD_REPAIR),
        e if CITIZEN_GOAL_TRIGGERS.contains(&e) => return active_goal_answer(h, x.unit, e).unwrap_or(0),
        _ => return base_of(h, x),
    };
    i32::from(flag)
}

/// The active goal's answer: 1, or 2 when it is not the current goal; None when it has none or answers false.
fn active_goal_answer<H: CondHost + ?Sized>(h: &mut H, unit: u64, event: u32) -> Option<i32> {
    let GoalAnswer::Matched(active) = h.evaluate_active(unit, event, false) else { return None };
    let state = h.trigger_state(unit, Focus::Unit).state_goal;
    Some(if active != state { 2 } else { 1 })
}

/// `BasicPriestEvaluateCondition`: the conversion triggers.
fn priest<H: CondHost + ?Sized>(h: &mut H, x: &Ctx) -> i32 {
    let u = x.unit;
    let flag = match x.event {
        TRIGGER_ATTACKER_IS_LEGAL_CONVERSION_TARGET => {
            let attacker = h.trigger_state(u, Focus::Unit).last_attacker;
            attacker != 0 && h.can_convert(u, attacker)
        }
        TRIGGER_HAS_ENOUGH_MANA_FOR_CONVERSION => {
            let state = h.trigger_state(u, Focus::Unit);
            state.last_attacker != 0 && state.power >= h.conversion_cost(u)
        }
        TRIGGER_CONVERT_GOAL_STILL_VALID => h.trigger_state(u, Focus::Attack).attack.is_some_and(|g| g.valid),
        TRIGGER_GOAL_IS_NOT_CONVERSION => {
            let state = h.trigger_state(u, Focus::Attack);
            state.attack.is_none_or(|g| state.crusader && !g.conversion)
        }
        TRIGGER_GOAL_IS_CONVERSION => {
            let state = h.trigger_state(u, Focus::Attack);
            state.attack.is_some_and(|g| !state.crusader || g.conversion)
        }
        TRIGGER_ENEMY_UNIT_CONVERTED => h.trigger_state(u, Focus::Attack).attack.is_some_and(|g| g.friendly),
        _ => return base_of(h, x),
    };
    i32::from(flag)
}

fn member<H: CondHost + ?Sized>(h: &mut H, x: &Ctx, which: Member) -> bool {
    h.member(x.unit, x.class, which)
}

/// `BuildingEvaluateCondition`.
fn building<H: CondHost + ?Sized>(h: &mut H, x: &Ctx) -> i32 {
    let u = x.unit;
    let flag = match x.event {
        TRIGGER_DYING_ANIMATION_FINISHED => {
            let t = rec(h, u).class().mUnitType as u32;
            t == UNIT_TYPE_SPACE_TURRET
                || t == UNIT_TYPE_ORBITAL_SPACE_STATION
                || t == UNIT_TYPE_SPACE_DOCK
                || h.location(u)[2] < BUILDING_SUNK
        }
        TRIGGER_ENEMY_UNIT_SPOTTED => {
            let built = rec(h, u);
            if built.flag(&built.cx().mIsBuilt) {
                return base_of(h, x);
            }
            false
        }
        TRIGGER_AIRPLANE_AVAILABLE_TO_LAUNCH => member(h, x, Member::SelectRelease),
        TRIGGER_CHOOSE_RANDOM_VOLCANO_TARGET => member(h, x, Member::EruptVolcano),
        TRIGGER_SECONDARY_TARGET_FOUND => h.trigger_state(u, Focus::Orders).secondary_target,
        TRIGGER_CALAMITY_TARGET_STILL_VALID => x.cls().mUnitType as u32 == UNIT_TYPE_CAPITOL,
        TRIGGER_NO_LAUNCH_REQUESTS => h.launch(u, false),
        TRIGGER_TAKEOFF_CLEARANCE_GRANTED => h.launch(u, true),
        TRIGGER_LAUNCHED_AIRPLANE => true,
        _ => return base_of(h, x),
    };
    i32::from(flag)
}

/// `BuildingPriestEvaluateCondition`: the building's answer, the conversion triggers the priest's (both asked).
fn building_priest<H: CondHost + ?Sized>(h: &mut H, x: &Ctx) -> i32 {
    let answer = building(h, x);
    match x.event {
        TRIGGER_ENEMY_UNIT_CONVERTED
        | TRIGGER_GOAL_IS_CONVERSION
        | TRIGGER_CONVERT_GOAL_STILL_VALID
        | TRIGGER_HAS_ENOUGH_MANA_FOR_CONVERSION
        | TRIGGER_ATTACKER_IS_LEGAL_CONVERSION_TARGET => priest(h, x),
        _ => answer,
    }
}

/// `GateEvaluateCondition`.
fn gate<H: CondHost + ?Sized>(h: &mut H, x: &Ctx) -> i32 {
    let r = rec(h, x.unit);
    let flag = match x.event {
        TRIGGER_IS_OPEN => r.cx().mOpenFraction == GATE_OPEN,
        TRIGGER_IS_CLOSED => r.cx().mOpenFraction == GATE_CLOSED,
        TRIGGER_LOCKED => r.flag(&r.cx().mIsLocked),
        TRIGGER_NOT_LOCKED => !r.flag(&r.cx().mIsLocked),
        TRIGGER_SPECIAL_UNIT_IN_OPENING_RANGE => member(h, x, Member::EnemiesNear),
        TRIGGER_SPECIAL_UNIT_NOT_IN_OPENING_RANGE => !member(h, x, Member::EnemiesNear),
        TRIGGER_UNIT_IN_OPENING_RANGE => member(h, x, Member::PasserNear),
        TRIGGER_UNIT_NOT_IN_OPENING_RANGE => !member(h, x, Member::PasserNear),
        _ => return building(h, x),
    };
    i32::from(flag)
}

/// `MiningBuildingEvaluateCondition`: the resource depleted when its mine is gone or empty.
fn mining_building<H: CondHost + ?Sized>(h: &mut H, x: &Ctx) -> i32 {
    if x.event != TRIGGER_RESOURCE_DEPLETED {
        return building(h, x);
    }
    i32::from(h.trigger_state(x.unit, Focus::Terrain).mine_depleted)
}

/// `NavalBuildingEvaluateCondition` (the space buildings' too).
fn naval_building<H: CondHost + ?Sized>(h: &mut H, x: &Ctx) -> i32 {
    let flag = match x.event {
        TRIGGER_FIGHTER_HAS_GOAL => h.trigger_state(x.unit, Focus::Orders).fighter_goal,
        TRIGGER_AIRPLANE_AVAILABLE_TO_LAUNCH => member(h, x, Member::SelectRelease),
        TRIGGER_DYING_ANIMATION_FINISHED => member(h, x, Member::HasSunk),
        _ => return building(h, x),
    };
    i32::from(flag)
}

fn queued<H: CondHost + ?Sized>(h: &mut H, unit: u64) -> bool {
    h.trigger_state(unit, Focus::Orders).location_queued
}

/// `EEUnitClass::BaseEvaluateCondition` (`class`, `cls`: the class it ran on): the active goal answers first (2
/// when it is not the current goal), then the unit's triggers.
pub fn base<H: CondHost + ?Sized>(h: &mut H, class: u64, this: &EeUnitsUnitClassFields, unit: u64, event: u32) -> i32 {
    let u = unit;
    let (g, idle) = match h.evaluate_active(u, event, true) {
        GoalAnswer::Matched(active) => {
            // The goal callback may have replaced the current goal.
            let state = h.trigger_state(u, Focus::Unit).state_goal;
            return if active != state { 2 } else { 1 };
        }
        GoalAnswer::Fallback(info) => (info, None),
        GoalAnswer::Inactive { last_attacker, cargo } => (None, Some((last_attacker, cargo))),
    };
    // Only reuse the initial read at the start of a branch. After any host
    // operation we must resolve the unit and its links again.
    let initial_attacker = |h: &mut H| idle.map_or_else(|| h.trigger_state(u, Focus::Unit).last_attacker, |x| x.0);
    let kind = g.map_or(0, |g| g.kind);
    let b1c = g.is_some_and(|g| g.b1c);
    let elapsed = |h: &mut H, ms: u32| g.is_some_and(|g| h.goal_elapsed(u, g.obj, ms));
    let flag = match event {
        TRIGGER_CAN_I_TARGET_ENEMIES => h.unit_behavior(u).mCanTargetEnemies || queued(h, u),
        TRIGGER_AM_I_UNDER_ATTACK => initial_attacker(h) != 0 && h.condition_target(u) != 0,
        TRIGGER_ATTACK_MOVE_ENABLED => {
            kind == GOAL_LOCATION && can_attack_move(class_kinds(this)) && !g.is_some_and(|g| g.forced)
        }
        TRIGGER_AMMO_EXHAUSTED => {
            let r = rec(h, u);
            r.cx().mAmmunition == 0 && r.flag(&r.class().mUsesAmmunition)
        }
        TRIGGER_RELOADED => rec(h, u).cx().mReloadTimer == 0,
        TRIGGER_ATTACKER_IS_NOT_BUILDING => {
            let attacker = initial_attacker(h);
            attacker != 0 && rec(h, attacker).class().mFamily as u32 != FAMILY_BUILDING
        }
        TRIGGER_ATTACKER_IS_REACHABLE => {
            let attacker = initial_attacker(h);
            attacker != 0 && h.can_reach(u, attacker)
        }
        TRIGGER_CAN_DAMAGE_ATTACKER => {
            let attacker = initial_attacker(h);
            if attacker == 0 {
                false
            } else {
                let a = rec(h, attacker);
                let ammo = rec(h, u).class().mAmmoType as i32;
                h.can_damage(a.0.class_obj, a.class().mFamily as u32, ammo)
            }
        }
        TRIGGER_CAN_FLEE => h.unit_behavior(u).mCanFlee && !queued(h, u),
        TRIGGER_CAN_I_MOVE_FREELY => {
            let mut flag = h.move_freely(u) || queued(h, u);
            // port (EEUnitAI.cpp's note): a guard closes on the unit that hit it
            if !flag
                && {
                    let b = h.unit_behavior(u);
                    b.mReturnsToInitialContactLocation && b.mCanTargetEnemies
                }
                && kind == GOAL_ATTACK_UNIT
            {
                let attacker = h.trigger_state(u, Focus::Unit).last_attacker;
                if attacker != 0
                    && g.is_some_and(|g| h.goal_target(u, g.obj) == attacker)
                    && rec(h, attacker).hit_points() > 0
                {
                    flag = true;
                }
            }
            flag
        }
        TRIGGER_CAN_I_PURSUE_PAST_INITIAL_CONTACT_LOS => {
            h.unit_behavior(u).mCanPursuePastInitialContactLOS || queued(h, u)
        }
        TRIGGER_ENEMY_INSIDE_INITIAL_CONTACT_LOS => {
            if kind != GOAL_ATTACK_UNIT && kind != GOAL_ATTACK_GROUND {
                false
            } else {
                let (_, drop) = h.drop_location(u);
                let location = Ge3DPoint { x: drop[0], y: drop[1], z: 0.0 };
                let state = h.trigger_state(u, Focus::Contact);
                let range = state.line_of_sight;
                let [x, y, z] = state.initial_contact;
                let contact = Ge3DPoint { x, y, z };
                contact.distance_to_squared(location) <= range * range
            }
        }
        TRIGGER_ENEMY_WITHIN_MINIMUM_RANGE => {
            if kind != GOAL_ATTACK_UNIT && kind != GOAL_ATTACK_GROUND {
                false
            } else {
                let (target, drop) = h.drop_location(u);
                let range = this.mMinRange;
                let distance =
                    if kind == GOAL_ATTACK_UNIT { h.hit_distance(u, target) } else { h.distance_3d(u, drop) };
                distance < range * range
            }
        }
        TRIGGER_HAS_VALID_INITIAL_CONTACT_LOCATION => rec(h, u).cx().mInitialContactHeading != NO_HEADING,
        TRIGGER_IS_ATTACKER_IN_RETALIATION_RANGE => {
            let attacker = h.trigger_state(u, Focus::Unit).last_attacker;
            attacker != 0 && {
                let range = h.response_range(u);
                h.trigger_state(u, Focus::Target(attacker)).distance_squared < range
            }
        }
        TRIGGER_RETURNS_TO_INITIAL_CONTACT_LOCATION => {
            h.unit_behavior(u).mReturnsToInitialContactLocation && !queued(h, u)
        }
        TRIGGER_UNIT_IDLE_OR_ATTACKING_DEFENSELESS_BUILDING => idle_or_defenseless(h, u, g),
        TRIGGER_ATTACKER_IN_WEAPON_RANGE => {
            let attacker = initial_attacker(h);
            attacker != 0 && h.in_reach(u, attacker) && {
                let r = rec(h, u);
                r.flag(&r.cx().mIsBuilt)
            }
        }
        TRIGGER_GOAL_IS_LOCATION | TRIGGER_SAFE_LOCATION_FOUND => g.is_some() && kind == GOAL_LOCATION,
        TRIGGER_TAKING_LIGHT_DAMAGE => {
            let r = rec(h, u);
            r.cx().mLastHitPoints as i32 > r.hit_points()
        }
        TRIGGER_GOAL_IS_UNIT => g.is_some() && kind == GOAL_ATTACK_UNIT,
        TRIGGER_ENEMY_UNIT_IN_LOS => h.enemy_in_range(u),
        TRIGGER_OWNER_IS_COMPUTER => h.owner(u).computer,
        TRIGGER_OWNER_IS_HUMAN => h.owner(u).human,
        TRIGGER_GOAL_IS_PLAYER_INITIATED => b1c,
        TRIGGER_ONE_SECOND_ELAPSED => elapsed(h, 1000),
        TRIGGER_GOAL_IS_ATTACK_LOCATION => g.is_some() && kind == GOAL_ATTACK_GROUND,
        TRIGGER_UNIT_HAS_GOAL => g.is_some(),
        TRIGGER_GOAL_IS_CALAMITY => g.is_some() && kind == GOAL_CAST_CALAMITY,
        TRIGGER_GOAL_IS_EXPLORE => g.is_some() && kind == GOAL_EXPLORE,
        TRIGGER_TWO_SECONDS_ELAPSED => elapsed(h, 2000),
        TRIGGER_LOCATION_OFF_MAP => h.map_test(u, MapCheck::OffMap),
        TRIGGER_LOCATION_IN_SPACE => h.map_test(u, MapCheck::Space),
        TRIGGER_GOAL_IS_NOT_CALAMITY => g.is_none() || kind != GOAL_CAST_CALAMITY,
        TRIGGER_LOCATION_WAY_OFF_MAP => h.map_test(u, MapCheck::Stray),
        TRIGGER_ONE_AND_A_HALF_SECONDS_ELAPSED => elapsed(h, 1500),
        TRIGGER_THREE_SECONDS_ELAPSED => elapsed(h, 3000),
        TRIGGER_CARGO_IS_EMPTY => idle.map_or_else(|| h.trigger_state(u, Focus::Unit).cargo, |x| x.1) == 0,
        TRIGGER_UNIT_HIT_SPACE => {
            let state = h.trigger_state(u, Focus::Terrain);
            state.tile.0 == TERRAIN_SPACE && state.position[2] <= 0.0
        }
        TRIGGER_REACHED_BOTTOM_OF_SPACE => {
            let point = h.trigger_state(u, Focus::Terrain).position;
            point[2] <= DIVE_DEPTH
        }
        TRIGGER_DYING_ANIMATION_FINISHED => {
            let r = rec(h, u);
            r.flag(&r.cx().mIsAnimationPaused) || h.frame_count(u) == 1
        }
        TRIGGER_CAN_I_MOVE => h.trigger_state(u, Focus::Motion).max_velocity > 0.1,
        TRIGGER_MOVE_PREPARATION_COMPLETE => {
            let r = rec(h, u);
            r.flag(&r.cx().mIsPathDone) && h.waypoints(u) > 0
        }
        TRIGGER_UNIT_ROTTED_AWAY => rec(h, u).cx().mRottingAwayTime == 0,
        TRIGGER_RESOURCE_DEPLETED | TRIGGER_RESOURCES_ROTTED_AWAY => rec(h, u).resource_amount() == 0,
        TRIGGER_OBSTACLE_DETECTED => h.obstacle(u),
        TRIGGER_SHOULD_MOVE_TO_NEXT_AUTO_WAYPOINT => g.is_some() && h.auto_waypoint(u),
        TRIGGER_GOAL_IS_PATROL => g.is_some() && kind == GOAL_PATROL,
        TRIGGER_NO_MORE_WAYPOINTS => h.waypoint_step(u, WaypointCheck::Empty),
        TRIGGER_NEXT_WAYPOINT_RETRIEVED => h.waypoint_step(u, WaypointCheck::Next),
        TRIGGER_NEXT_PATROL_POINT_RETRIEVED => h.waypoints(u) > 0,
        TRIGGER_ARRIVED_AT_MOVE_WAYPOINT => h.waypoint_step(u, WaypointCheck::Arrived),
        TRIGGER_ONE_WAYPOINT_REMAINING => h.waypoint_step(u, WaypointCheck::Last),
        TRIGGER_IS_ADULT => rec(h, u).cx().mGrowth >= 1.0,
        TRIGGER_IS_BABY => rec(h, u).cx().mGrowth < 1.0,
        TRIGGER_HEAL_SEARCH_TIME_ELAPSED => this.mHealDelay != 0.0 && rec(h, u).cx().mHealSearchTimer == 0.0,
        TRIGGER_GOAL_IS_NOT_ATTACK => kind != GOAL_ATTACK_UNIT && kind != GOAL_ATTACK_GROUND,
        TRIGGER_HAS_GROUP_ATTACK | TRIGGER_HAS_GROUP_FLEE | TRIGGER_HAS_PARENTAL_VENGANCE => {
            h.trigger_state(u, Focus::Herd).herd.is_some_and(|herd| {
                let animal = h.animal_fields(herd.animal);
                match event {
                    TRIGGER_HAS_GROUP_ATTACK => animal.mHasGroupAttack,
                    TRIGGER_HAS_GROUP_FLEE => animal.mHasGroupFlee,
                    _ => animal.mHasParentalVengeance && herd.can_attack,
                }
            })
        }
        TRIGGER_CAN_I_SEE_ENEMY => {
            if !h.unit_behavior(u).mCanTargetEnemies && !queued(h, u) {
                false
            } else {
                attack_nearby(h, class, u, g)
            }
        }
        TRIGGER_ENEMY_UNIT_SPOTTED => attack_nearby(h, class, u, g),
        TRIGGER_SHOULD_I_RETALIATE => should_retaliate(h, u, g),
        TRIGGER_SHOULD_I_RUN => {
            h.unit_behavior(u).mCanFlee
                && !queued(h, u)
                && h.trigger_state(u, Focus::Unit).last_attacker != 0
                && h.condition_target(u) != 0
                && !b1c
        }
        TRIGGER_GOAL_IS_NOT_PLAYER_INITIATED => !b1c,
        TRIGGER_ALWAYS_TRUE => true,
        _ => false,
    };
    i32::from(flag)
}

fn attack_nearby<H: CondHost + ?Sized>(h: &mut H, class: u64, unit: u64, g: Option<Goal>) -> bool {
    h.attack_nearby(unit, class, g.map_or(0, |g| g.obj))
}

/// `UnitIdleOrAttackingDefenselessBuilding`: idle, or attacking a building that cannot hurt it; (a port) attacking a
/// unit out of its reach while another hits it.
fn idle_or_defenseless<H: CondHost + ?Sized>(h: &mut H, u: u64, g: Option<Goal>) -> bool {
    let Some(g) = g else { return true };
    if g.kind != GOAL_ATTACK_UNIT {
        return false;
    }
    let target = h.goal_target(u, g.obj);
    let t = rec(h, target);
    if t.0.land_building == 0 {
        let attacker = h.trigger_state(u, Focus::Unit).last_attacker;
        return attacker != 0 && attacker != target && !h.in_reach(u, target);
    }
    if t.0.stats_attack != 0.0 {
        let own = rec(h, u);
        let ammo = t.class().mAmmoType as i32;
        let family = own.class().mFamily as u32;
        return !h.can_damage(own.0.class_obj, family, ammo);
    }
    true
}

/// `ShouldIRetaliate`.
fn should_retaliate<H: CondHost + ?Sized>(h: &mut H, u: u64, g: Option<Goal>) -> bool {
    if h.trigger_state(u, Focus::Unit).last_attacker == 0 {
        return false;
    }
    let attacker = h.condition_target(u);
    if attacker == 0 || (!h.unit_behavior(u).mCanTargetEnemies && !queued(h, u)) || g.is_some_and(|g| g.b1c) {
        return false;
    }
    let a = rec(h, attacker);
    let ammo = rec(h, u).class().mAmmoType as i32;
    if !h.can_damage(a.0.class_obj, a.class().mFamily as u32, ammo) {
        return false;
    }
    if let Some(g) = g {
        if g.kind != GOAL_ATTACK_UNIT {
            return false;
        }
        let target = h.goal_target(u, g.obj);
        let t = rec(h, target);
        if t.0.land_building == 0 {
            return false;
        }
        if t.0.stats_attack != 0.0 {
            let own = rec(h, u);
            let ammo = t.class().mAmmoType as i32;
            if h.can_damage(own.0.class_obj, own.class().mFamily as u32, ammo) {
                return false;
            }
        }
    }
    let range = h.response_range(u);
    h.trigger_state(u, Focus::Target(attacker)).distance_squared < range && h.can_reach(u, attacker)
}

#[cfg(test)]
#[path = "cls_condition_tests.rs"]
mod tests;
