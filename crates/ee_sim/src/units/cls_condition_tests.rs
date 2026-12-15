//! cls_condition.rs's tests over a mock world: units with their records, the host's operations as a table of
//! answers, and a log of the operations asked (the statements' order).

use super::*;
use crate::units::unit_fields::{EeUnitsComplexUnitFields, EeUnitsRtsUnitFields, EeUnitsUnitFields};
use std::collections::BTreeMap;

#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
enum Trace {
    Goal,
    GoalInfo,
    GoalCondition,
    GoalElapsed,
    GoalTarget,
    Behavior,
    MoveFreely,
    LocationQueued,
    LastAttacker,
    ConditionTarget,
    CanReach,
    InReach,
    CanBeAttacked,
    DamageFactor,
    DropLocation,
    LineOfSight,
    HitDistance,
    Distance3D,
    ResponseRange,
    DistanceTo,
    EnemyInRange,
    Owner,
    OffMap,
    Cargo,
    FrameCount,
    MaxVelocity,
    Obstacle,
    AutoWaypoint,
    WaypointStep,
    Herd,
    AttackNearby,
    InitialContact,
    Waypoints,
    Position,
    GroundZ,
    Tile,
    BuildQueue,
    CanConvert,
    ConversionCost,
    AttackGoal,
    Crusader,
    SunkTopZ,
    Member,
    Launch,
    QueuedGoal,
    MineDepleted,
    SecondaryTarget,
}
struct MockUnit {
    _rts: Box<EeUnitsRtsUnitFields>,
    unit: Box<EeUnitsUnitFields>,
    cx: Box<EeUnitsComplexUnitFields>,
    class: Box<EeUnitsUnitClassFields>,
    class_obj: u64,
    location: [f32; 3],
    land_building: bool,
    stats_attack: f32,
}

#[derive(Default)]
struct Mock {
    units: BTreeMap<u64, MockUnit>,
    classes: BTreeMap<u64, Box<EeUnitsUnitClassFields>>,
    /// (op, a, b, c) -> answer; (op, a, b, c) -> f (the float out)
    answers: BTreeMap<(Trace, u64, u64, i64), i64>,
    floats: BTreeMap<(Trace, u64, u64, i64), f32>,
    points: BTreeMap<(Trace, u64), [f32; 3]>,
    landing: Option<i32>,
    goals: BTreeMap<u64, Goal>,
    behavior: ee_data::tables::EeDataUnitBehaviorFields,
    owner: Owner,
    herd: Option<ee_data::tables::EeDataAnimalFields>,
    attack: Option<AttackGoal>,
    log: Vec<(Trace, i64)>,
}

/// The first category whose kinds include `kind` and none of `not`.
fn category(kind: u64, not: u64) -> u32 {
    (0..256).find(|&c| EE_UNIT_CLASS_KINDS[c] & kind != 0 && EE_UNIT_CLASS_KINDS[c] & not == 0).unwrap() as u32
}

impl Mock {
    fn answer(&mut self, op: Trace, a: u64, b: u64, c: i64) -> i64 {
        self.log.push((op, c));
        self.answers.get(&(op, a, b, c)).copied().unwrap_or_default()
    }

    fn class(&mut self, obj: u64, category: u32, unit_type: u32) -> u64 {
        let c = EeUnitsUnitClassFields { mCategory: category as _, mUnitType: unit_type as _, ..Default::default() };
        self.classes.insert(obj, Box::new(c));
        obj
    }
    fn unit(&mut self, obj: u64, class: u64) -> u64 {
        let c = **self.classes.get(&class).unwrap();
        self.units.insert(
            obj,
            MockUnit {
                _rts: Box::default(),
                unit: Box::new(EeUnitsUnitFields { mHitPoints: 10, ..Default::default() }),
                cx: Box::default(),
                class: Box::new(c),
                class_obj: class,
                location: [0.0; 3],
                land_building: false,
                stats_attack: 0.0,
            },
        );
        obj
    }
    fn set(&mut self, op: Trace, a: u64, b: u64, c: i64, v: i64) {
        self.answers.insert((op, a, b, c), v);
    }
    fn setf(&mut self, op: Trace, a: u64, b: u64, c: i64, v: f32) {
        self.floats.insert((op, a, b, c), v);
    }
    fn asked(&self, op: Trace) -> bool {
        self.log.iter().any(|&(o, _)| o == op)
    }
}

impl CondHost for Mock {
    fn unit_snap(&mut self, obj: u64) -> CondUnit {
        let u = self.units.get(&obj).unwrap();
        CondUnit {
            uu: EeUnitsUuUnit {
                obj,
                class_obj: u.class_obj,
                complex: obj,
                location: u.location,
                land_building: u8::from(u.land_building),
                stats_attack: u.stats_attack,
                ..Default::default()
            },
            cx: (*u.cx).clone(),
            unit: *u.unit,
            class: *u.class,
        }
    }
    fn class(&mut self, class: u64) -> EeUnitsUnitClassFields {
        **self.classes.get(&class).unwrap()
    }
    fn location(&mut self, unit: u64) -> [f32; 3] {
        self.units[&unit].location
    }
    fn goal_info(&mut self, unit: u64, state: bool) -> Option<Goal> {
        let obj = self.answer(Trace::Goal, unit, 0, i64::from(state)) as u64;
        if obj == 0 {
            return None;
        }
        self.log.push((Trace::GoalInfo, 0));
        Some(self.goals.get(&obj).copied().unwrap_or_else(|| Goal::from_record(obj, None)))
    }
    /// Citizens ask only for a match. The base path needs goal flags as well.
    fn evaluate_active(&mut self, unit: u64, event: u32, flags: bool) -> GoalAnswer {
        let (active, info) = if flags {
            let info = self.goal_info(unit, false);
            (info.map_or(0, |g| g.obj), info)
        } else {
            (self.answer(Trace::Goal, unit, 0, 0) as u64, None)
        };
        if active != 0 && self.answer(Trace::GoalCondition, unit, active, i64::from(event)) != 0 {
            GoalAnswer::Matched(active)
        } else {
            GoalAnswer::Fallback(info)
        }
    }
    fn trigger_state(&mut self, unit: u64, focus: Focus) -> TriggerState {
        let int = |step, c| self.answers.get(&(step, unit, 0, c)).copied().unwrap_or_default();
        let float = |step, target| self.floats.get(&(step, unit, target, 0)).copied().unwrap_or_default();
        let point = |step| self.points.get(&(step, unit)).copied().unwrap_or_default();
        let mut state = TriggerState {
            state_goal: int(Trace::Goal, 1) as u64,
            power: self.units.get(&unit).map_or(0, |u| u.cx.mPower),
            last_attacker: int(Trace::LastAttacker, 0) as u64,
            cargo: int(Trace::Cargo, 0) as usize,
            ..Default::default()
        };
        match focus {
            Focus::CurrentGoal | Focus::ActiveGoal | Focus::Evaluate | Focus::AutoWaypoint | Focus::GoalClock(_) => {
                unreachable!("mock supplies goal answers directly")
            }
            Focus::Motion => {
                self.log.push((Trace::MaxVelocity, 0));
                state.max_velocity = float(Trace::MaxVelocity, 0);
            }
            Focus::Herd => {
                self.log.push((Trace::Herd, 0));
                state.herd = self.herd.map(|_| HerdTrigger {
                    animal: 9,
                    can_attack: self.classes[&self.units[&unit].class_obj].mAttack > 0,
                });
            }
            Focus::Unit => self.log.push((Trace::Goal, 1)),
            Focus::Terrain => {
                self.log.push((Trace::MineDepleted, 0));
                state.mine_depleted = int(Trace::MineDepleted, 0) != 0;
                state.position =
                    self.points.get(&(Trace::Position, unit)).copied().unwrap_or(self.units[&unit].location);
                state.tile = (int(Trace::Tile, 0) as i32, float(Trace::Tile, 0));
            }
            Focus::Contact => {
                state.line_of_sight = float(Trace::LineOfSight, 0);
                state.initial_contact = point(Trace::InitialContact);
            }
            Focus::Attack => {
                state.crusader = int(Trace::Crusader, 0) != 0;
                if self.goal_info(unit, true).is_some_and(|goal| goal.kind == GOAL_ATTACK_UNIT) {
                    self.log.push((Trace::AttackGoal, 0));
                    state.attack = Some(self.attack.unwrap_or_default());
                }
            }
            Focus::Target(target) => state.distance_squared = float(Trace::DistanceTo, target),
            Focus::Orders => {
                state.location_queued = int(Trace::LocationQueued, 0) != 0;
                state.fighter_goal = int(Trace::QueuedGoal, 1) != 0;
                state.secondary_target = int(Trace::SecondaryTarget, 0) != 0;
            }
        }
        state
    }
    fn goal_elapsed(&mut self, unit: u64, goal: u64, ms: u32) -> bool {
        let key = (Trace::GoalElapsed, unit, goal, i64::from(ms));
        self.log.push((key.0, key.3));
        self.answers.get(&key).copied().unwrap_or_default() != 0
    }
    fn goal_target(&mut self, unit: u64, goal: u64) -> u64 {
        let key = (Trace::GoalTarget, unit, goal, 0);
        self.log.push((key.0, key.3));
        self.answers.get(&key).copied().unwrap_or_default() as u64
    }
    fn auto_waypoint(&mut self, unit: u64) -> bool {
        let key = (Trace::AutoWaypoint, unit, 0, 0);
        self.log.push((key.0, key.3));
        self.answers.get(&key).copied().unwrap_or_default() != 0
    }
    fn waypoint_step(&mut self, unit: u64, check: WaypointCheck) -> bool {
        let key = (Trace::WaypointStep, unit, 0, check as i64);
        self.log.push((key.0, key.3));
        self.answers.get(&key).copied().unwrap_or_default() != 0
    }
    fn waypoints(&mut self, unit: u64) -> usize {
        let key = (Trace::Waypoints, unit, 0, 0);
        self.log.push((key.0, key.3));
        self.answers.get(&key).copied().unwrap_or_default() as usize
    }
    fn in_reach(&mut self, unit: u64, target: u64) -> bool {
        let key = (Trace::InReach, unit, target, 0);
        self.log.push((key.0, key.3));
        self.answers.get(&key).copied().unwrap_or_default() != 0
    }
    fn can_reach(&mut self, unit: u64, target: u64) -> bool {
        let key = (Trace::CanReach, unit, target, 0);
        self.log.push((key.0, key.3));
        self.answers.get(&key).copied().unwrap_or_default() != 0
    }
    fn condition_target(&mut self, unit: u64) -> u64 {
        let key = (Trace::ConditionTarget, unit, 0, 0);
        self.log.push((key.0, key.3));
        self.answers.get(&key).copied().unwrap_or_default() as u64
    }
    fn distance_3d(&mut self, unit: u64, _point: [f32; 3]) -> f32 {
        let key = (Trace::Distance3D, unit, 0, 0);
        self.log.push((key.0, key.3));
        self.floats.get(&key).copied().unwrap_or_default()
    }
    fn move_freely(&mut self, unit: u64) -> bool {
        let key = (Trace::MoveFreely, unit, 0, 0);
        self.log.push((key.0, key.3));
        self.answers.get(&key).copied().unwrap_or_default() != 0
    }
    fn conversion_cost(&mut self, unit: u64) -> i32 {
        let key = (Trace::ConversionCost, unit, 0, 0);
        self.log.push((key.0, key.3));
        self.answers.get(&key).copied().unwrap_or_default() as i32
    }
    fn can_damage(&mut self, class: u64, family: u32, ammo: i32) -> bool {
        let key = (Trace::CanBeAttacked, 0, class, 0);
        self.log.push((key.0, key.3));
        if self.answers.get(&key).copied().unwrap_or_default() == 0 {
            return false;
        }
        let key = (Trace::DamageFactor, u64::from(family), ammo as u64, 0);
        self.log.push((key.0, key.3));
        self.floats.get(&key).copied().unwrap_or_default() != 0.0
    }
    fn hit_distance(&mut self, unit: u64, target: u64) -> f32 {
        let key = (Trace::HitDistance, unit, target, 0);
        self.log.push((key.0, key.3));
        self.floats.get(&key).copied().unwrap_or_default()
    }
    fn enemy_in_range(&mut self, unit: u64) -> bool {
        let key = (Trace::EnemyInRange, unit, 0, 0);
        self.log.push((key.0, key.3));
        self.answers.get(&key).copied().unwrap_or_default() != 0
    }
    fn can_convert(&mut self, unit: u64, target: u64) -> bool {
        let key = (Trace::CanConvert, unit, target, 0);
        self.log.push((key.0, key.3));
        self.answers.get(&key).copied().unwrap_or_default() != 0
    }
    fn frame_count(&mut self, unit: u64) -> u32 {
        let key = (Trace::FrameCount, unit, 0, 0);
        self.log.push((key.0, key.3));
        self.answers.get(&key).copied().unwrap_or_default() as u32
    }
    fn sunk_top_z(&mut self, unit: u64) -> f32 {
        let key = (Trace::SunkTopZ, unit, 0, 0);
        self.log.push((key.0, key.3));
        self.floats.get(&key).copied().unwrap_or_default()
    }
    fn unit_behavior(&mut self, _unit: u64) -> ee_data::tables::EeDataUnitBehaviorFields {
        self.log.push((Trace::Behavior, 0));
        self.behavior
    }
    fn drop_location(&mut self, unit: u64) -> (u64, [f32; 3]) {
        let key = (Trace::DropLocation, unit, 0, 0);
        self.log.push((key.0, key.3));
        (
            self.answers.get(&key).copied().unwrap_or_default() as u64,
            self.points.get(&(key.0, key.1)).copied().unwrap_or_default(),
        )
    }
    fn response_range(&mut self, unit: u64) -> f32 {
        let key = (Trace::ResponseRange, unit, 0, 0);
        self.log.push((key.0, key.3));
        self.floats.get(&key).copied().unwrap_or_default()
    }
    fn owner(&mut self, _unit: u64) -> Owner {
        self.log.push((Trace::Owner, 0));
        self.owner
    }
    fn map_test(&mut self, unit: u64, test: MapCheck) -> bool {
        let key = (Trace::OffMap, unit, 0, test as i64);
        self.log.push((key.0, key.3));
        self.answers.get(&key).copied().unwrap_or_default() != 0
    }
    fn obstacle(&mut self, unit: u64) -> bool {
        let key = (Trace::Obstacle, unit, 0, 0);
        self.log.push((key.0, key.3));
        self.answers.get(&key).copied().unwrap_or_default() != 0
    }
    fn animal_fields(&mut self, animal: u64) -> ee_data::tables::EeDataAnimalFields {
        assert_eq!(animal, 9);
        self.herd.expect("animal requested without a herd")
    }
    fn attack_nearby(&mut self, unit: u64, class: u64, goal: u64) -> bool {
        let key = (Trace::AttackNearby, unit, class, goal as i64);
        self.log.push((key.0, key.3));
        self.answers.get(&key).copied().unwrap_or_default() != 0
    }
    fn ground_z(&mut self, unit: u64, _point: [f32; 3]) -> f32 {
        let key = (Trace::GroundZ, unit, 0, 0);
        self.log.push((key.0, key.3));
        self.floats.get(&key).copied().unwrap_or_default()
    }
    fn has_build_target(&mut self, unit: u64) -> bool {
        self.answer(Trace::BuildQueue, unit, 0, 0) != 0
    }
    fn start_next_build(&mut self, unit: u64) -> bool {
        self.answer(Trace::BuildQueue, unit, 0, 1) != 0
    }
    fn member(&mut self, unit: u64, class: u64, member: Member) -> bool {
        let key = (Trace::Member, unit, class, member as i64);
        self.log.push((key.0, key.3));
        self.answers.get(&key).copied().unwrap_or_default() != 0
    }
    fn launch(&mut self, unit: u64, clearance: bool) -> bool {
        let key = (Trace::Launch, unit, 0, i64::from(clearance));
        self.log.push((key.0, key.3));
        self.answers.get(&key).copied().unwrap_or_default() != 0
    }
    fn landing(&mut self, _class: u64, _unit: u64, _event: u32, _animal: bool) -> Option<i32> {
        self.landing
    }
}

const CLASS: u64 = 0x1000;
const UNIT: u64 = 0x100;
const ACTIVE_OBJ: u64 = 0x5000;
const STATE_OBJ: u64 = 0x6000;

fn with(category: u32) -> Mock {
    let mut m = Mock::default();
    m.class(CLASS, category, 1);
    m.unit(UNIT, CLASS);
    m
}

fn answer(m: &mut Mock, event: u32) -> i32 {
    match condition(m, CLASS, UNIT, event) {
        Answer::Value(v) => v,
        Answer::Combat(k) => panic!("a shot's answer {k:?}"),
    }
}

#[test]
fn active_goal_replay_checks_the_current_goal_only_after_a_match() {
    let mut m = Mock::default();
    m.set(Trace::Goal, UNIT, 0, 0, ACTIVE_OBJ as i64);
    m.set(Trace::Goal, UNIT, 0, 1, STATE_OBJ as i64);
    assert!(matches!(m.evaluate_active(UNIT, 4009, true), GoalAnswer::Fallback(Some(g)) if g.obj == ACTIVE_OBJ));
    assert_eq!(m.log, [(Trace::Goal, 0), (Trace::GoalInfo, 0), (Trace::GoalCondition, 4009)]);
    m.log.clear();
    m.set(Trace::GoalCondition, UNIT, ACTIVE_OBJ, 4009, 1);
    assert_eq!(active_goal_answer(&mut m, UNIT, 4009), Some(2));
    assert_eq!(m.log, [(Trace::Goal, 0), (Trace::GoalCondition, 4009), (Trace::Goal, 1)]);
}

#[test]
fn the_active_goal_answers_first_and_two_when_it_is_not_the_current_goal() {
    let mut m = with(category(EE_CLASS_KIND_LAND, 0));
    m.set(Trace::Goal, UNIT, 0, 0, ACTIVE_OBJ as i64);
    m.set(Trace::Goal, UNIT, 0, 1, STATE_OBJ as i64);
    m.set(Trace::GoalCondition, UNIT, ACTIVE_OBJ, i64::from(TRIGGER_ALWAYS_TRUE), 1);
    assert_eq!(answer(&mut m, TRIGGER_ALWAYS_TRUE), 2);
    m.set(Trace::Goal, UNIT, 0, 1, ACTIVE_OBJ as i64);
    assert_eq!(answer(&mut m, TRIGGER_ALWAYS_TRUE), 1);
    // the goal says no: the unit's own answer (a goal: no goal-less trigger)
    m.set(Trace::GoalCondition, UNIT, ACTIVE_OBJ, i64::from(TRIGGER_UNIT_HAS_GOAL), 0);
    assert_eq!(answer(&mut m, TRIGGER_UNIT_HAS_GOAL), 1);
    assert_eq!(answer(&mut m, TRIGGER_GOAL_IS_NOT_CALAMITY), 1);
}

#[test]
fn herd_triggers_require_membership_and_a_capable_parent() {
    let mut m = with(category(EE_CLASS_KIND_LAND, 0));
    assert_eq!(answer(&mut m, TRIGGER_HAS_GROUP_FLEE), 0);
    m.herd = Some(ee_data::tables::EeDataAnimalFields {
        mHasGroupFlee: true,
        mHasParentalVengeance: true,
        ..Default::default()
    });
    assert_eq!(answer(&mut m, TRIGGER_HAS_GROUP_FLEE), 1);
    assert_eq!(answer(&mut m, TRIGGER_HAS_GROUP_ATTACK), 0);
    m.classes.get_mut(&CLASS).unwrap().mAttack = 0;
    assert_eq!(answer(&mut m, TRIGGER_HAS_PARENTAL_VENGANCE), 0);
    m.classes.get_mut(&CLASS).unwrap().mAttack = 1;
    assert_eq!(answer(&mut m, TRIGGER_HAS_PARENTAL_VENGANCE), 1);
}

#[test]
fn the_goal_triggers_read_its_kind_and_flags() {
    let mut m = with(category(EE_CLASS_KIND_LAND, 0));
    assert_eq!(answer(&mut m, TRIGGER_UNIT_HAS_GOAL), 0);
    assert_eq!(answer(&mut m, TRIGGER_GOAL_IS_NOT_ATTACK), 1);
    assert_eq!(answer(&mut m, TRIGGER_GOAL_IS_NOT_PLAYER_INITIATED), 1);
    m.set(Trace::Goal, UNIT, 0, 0, ACTIVE_OBJ as i64);
    m.goals.insert(ACTIVE_OBJ, Goal { obj: ACTIVE_OBJ, kind: GOAL_ATTACK_GROUND, b1c: true, forced: false });
    assert_eq!(answer(&mut m, TRIGGER_GOAL_IS_ATTACK_LOCATION), 1);
    assert_eq!(answer(&mut m, TRIGGER_GOAL_IS_NOT_ATTACK), 0);
    assert_eq!(answer(&mut m, TRIGGER_GOAL_IS_PLAYER_INITIATED), 1);
    m.set(Trace::GoalElapsed, UNIT, ACTIVE_OBJ, 1500, 1);
    assert_eq!(answer(&mut m, TRIGGER_ONE_AND_A_HALF_SECONDS_ELAPSED), 1);
    assert_eq!(answer(&mut m, TRIGGER_TWO_SECONDS_ELAPSED), 0);
    // a forced move does not attack-move; a land unit can
    m.goals.insert(ACTIVE_OBJ, Goal { obj: ACTIVE_OBJ, kind: GOAL_LOCATION, b1c: false, forced: false });
    assert_eq!(answer(&mut m, TRIGGER_ATTACK_MOVE_ENABLED), 1);
    m.goals.insert(ACTIVE_OBJ, Goal { obj: ACTIVE_OBJ, kind: GOAL_LOCATION, b1c: false, forced: true });
    assert_eq!(answer(&mut m, TRIGGER_ATTACK_MOVE_ENABLED), 0);
}

#[test]
fn the_records_answer_in_place() {
    let mut m = with(category(EE_CLASS_KIND_LAND, 0));
    {
        let u = m.units.get_mut(&UNIT).unwrap();
        u.cx.mReloadTimer = 0;
        u.cx.mLastHitPoints = 12;
        u.cx.mGrowth = 0.5;
        u.cx.mInitialContactHeading = NO_HEADING;
        u.class.mUsesAmmunition = true;
    }
    assert_eq!(answer(&mut m, TRIGGER_RELOADED), 1);
    assert_eq!(answer(&mut m, TRIGGER_TAKING_LIGHT_DAMAGE), 1);
    assert_eq!(answer(&mut m, TRIGGER_IS_BABY), 1);
    assert_eq!(answer(&mut m, TRIGGER_IS_ADULT), 0);
    assert_eq!(answer(&mut m, TRIGGER_HAS_VALID_INITIAL_CONTACT_LOCATION), 0);
    assert_eq!(answer(&mut m, TRIGGER_AMMO_EXHAUSTED), 1);
    m.units.get_mut(&UNIT).unwrap().cx.mAmmunition = 3;
    assert_eq!(answer(&mut m, TRIGGER_AMMO_EXHAUSTED), 0);
    // the heal delay is the class's the body ran on
    m.classes.get_mut(&CLASS).unwrap().mHealDelay = 2.0;
    assert_eq!(answer(&mut m, TRIGGER_HEAL_SEARCH_TIME_ELAPSED), 1);
    // an unknown trigger is false
    assert_eq!(answer(&mut m, 1), 0);
}

#[test]
fn retaliation_needs_a_hurtable_reachable_attacker_in_range() {
    let mut m = with(category(EE_CLASS_KIND_LAND, 0));
    let enemy_class = m.class(0x2000, category(EE_CLASS_KIND_LAND, 0), 2);
    let attacker = m.unit(0x200, enemy_class);
    m.units.get_mut(&attacker).unwrap().class.mFamily = 1;
    m.units.get_mut(&UNIT).unwrap().class.mAmmoType = 4;
    m.set(Trace::LastAttacker, UNIT, 0, 0, attacker as i64);
    m.set(Trace::ConditionTarget, UNIT, 0, 0, attacker as i64);
    m.behavior.mCanTargetEnemies = true;
    m.set(Trace::CanBeAttacked, 0, enemy_class, 0, 1);
    m.setf(Trace::DamageFactor, 1, 4, 0, 0.5);
    m.setf(Trace::ResponseRange, UNIT, 0, 0, 100.0);
    m.setf(Trace::DistanceTo, UNIT, attacker, 0, 50.0);
    assert_eq!(answer(&mut m, TRIGGER_SHOULD_I_RETALIATE), 0, "not reachable");
    m.set(Trace::CanReach, UNIT, attacker, 0, 1);
    assert_eq!(answer(&mut m, TRIGGER_SHOULD_I_RETALIATE), 1);
    assert_eq!(answer(&mut m, TRIGGER_CAN_DAMAGE_ATTACKER), 1);
    assert_eq!(answer(&mut m, TRIGGER_IS_ATTACKER_IN_RETALIATION_RANGE), 1);
    // its ammunition does not hurt the attacker's family
    m.setf(Trace::DamageFactor, 1, 4, 0, 0.0);
    assert_eq!(answer(&mut m, TRIGGER_SHOULD_I_RETALIATE), 0);
    assert_eq!(answer(&mut m, TRIGGER_CAN_DAMAGE_ATTACKER), 0);
    // a player-initiated goal keeps its course
    m.setf(Trace::DamageFactor, 1, 4, 0, 0.5);
    m.set(Trace::Goal, UNIT, 0, 0, ACTIVE_OBJ as i64);
    m.goals.insert(ACTIVE_OBJ, Goal { obj: ACTIVE_OBJ, kind: GOAL_LOCATION, b1c: true, forced: false });
    assert_eq!(answer(&mut m, TRIGGER_SHOULD_I_RETALIATE), 0);
}

#[test]
fn a_defenseless_building_target_leaves_the_unit_idle() {
    let mut m = with(category(EE_CLASS_KIND_LAND, 0));
    assert_eq!(answer(&mut m, TRIGGER_UNIT_IDLE_OR_ATTACKING_DEFENSELESS_BUILDING), 1, "no goal");
    let bclass = m.class(0x3000, category(EE_CLASS_KIND_BUILDING, 0), 3);
    let target = m.unit(0x300, bclass);
    m.set(Trace::Goal, UNIT, 0, 0, ACTIVE_OBJ as i64);
    m.goals.insert(ACTIVE_OBJ, Goal { obj: ACTIVE_OBJ, kind: GOAL_ATTACK_UNIT, b1c: false, forced: false });
    m.set(Trace::GoalTarget, UNIT, ACTIVE_OBJ, 0, target as i64);
    // a unit target: only while another hits it out of reach
    assert_eq!(answer(&mut m, TRIGGER_UNIT_IDLE_OR_ATTACKING_DEFENSELESS_BUILDING), 0);
    m.set(Trace::LastAttacker, UNIT, 0, 0, 0x777);
    assert_eq!(answer(&mut m, TRIGGER_UNIT_IDLE_OR_ATTACKING_DEFENSELESS_BUILDING), 1);
    m.units.get_mut(&target).unwrap().land_building = true;
    assert_eq!(answer(&mut m, TRIGGER_UNIT_IDLE_OR_ATTACKING_DEFENSELESS_BUILDING), 1, "an unarmed building");
    m.units.get_mut(&target).unwrap().stats_attack = 5.0;
    m.set(Trace::CanBeAttacked, 0, CLASS, 0, 1);
    m.setf(Trace::DamageFactor, 0, 0, 0, 1.0);
    assert_eq!(answer(&mut m, TRIGGER_UNIT_IDLE_OR_ATTACKING_DEFENSELESS_BUILDING), 0, "an armed one");
}

#[test]
fn a_guard_closes_on_the_unit_that_hit_it() {
    let mut m = with(category(EE_CLASS_KIND_LAND, 0));
    let attacker = m.unit(0x200, CLASS);
    m.behavior.mCanTargetEnemies = true;
    m.behavior.mReturnsToInitialContactLocation = true;
    assert_eq!(answer(&mut m, TRIGGER_CAN_I_MOVE_FREELY), 0);
    m.set(Trace::Goal, UNIT, 0, 0, ACTIVE_OBJ as i64);
    m.goals.insert(ACTIVE_OBJ, Goal { obj: ACTIVE_OBJ, kind: GOAL_ATTACK_UNIT, b1c: false, forced: false });
    m.set(Trace::GoalTarget, UNIT, ACTIVE_OBJ, 0, attacker as i64);
    m.set(Trace::LastAttacker, UNIT, 0, 0, attacker as i64);
    assert_eq!(answer(&mut m, TRIGGER_CAN_I_MOVE_FREELY), 1);
    m.units.get_mut(&attacker).unwrap().unit.mHitPoints = 0;
    assert_eq!(answer(&mut m, TRIGGER_CAN_I_MOVE_FREELY), 0, "a dead attacker");
}

#[test]
fn the_shots_answer_through_combat_and_the_landing_kinds_fall_back() {
    for (kind, combat) in [
        (EE_CLASS_KIND_TORPEDO, CombatKind::Torpedo),
        (EE_CLASS_KIND_MISSILE, CombatKind::Missile),
        (EE_CLASS_KIND_PROJECTILE, CombatKind::Projectile),
    ] {
        let not = EE_CLASS_KIND_TORPEDO | EE_CLASS_KIND_MISSILE;
        let mut m = with(category(kind, if kind == EE_CLASS_KIND_PROJECTILE { not } else { 0 }));
        assert_eq!(condition(&mut m, CLASS, UNIT, TRIGGER_ALWAYS_TRUE), Answer::Combat(combat));
    }
    let mut m = with(category(EE_CLASS_KIND_LANDABLE, 0));
    assert_eq!(answer(&mut m, TRIGGER_ALWAYS_TRUE), 1, "the common answer");
    m.landing = Some(0);
    assert_eq!(answer(&mut m, TRIGGER_ALWAYS_TRUE), 0, "the landing answer");
}

#[test]
fn sunk_box_uses_world_times_model_then_scale_then_position() {
    // Noncommuting transforms catch a reversed composition. Neither translation
    // should influence the final position, even when the model has a scale.
    let mut location = GeTransformation::IDENTITY;
    location.m[0] = [0.0, -1.0, 0.0, 11.0];
    location.m[1] = [1.0, 0.0, 0.0, 17.0];
    let mut internal = GeTransformation::IDENTITY;
    internal.m[0] = [2.0, 0.0, 0.0, 5.0];
    internal.m[2] = [0.0, 0.0, 3.0, 9.0];
    let first = sunk_transform([4.0, -7.0, -2.0], location, internal, 0.5);
    let second = sunk_transform([0.0; 3], GeTransformation::IDENTITY, GeTransformation::IDENTITY, 1.0);
    assert_eq!(second, GeTransformation::IDENTITY);
    assert_eq!(first.m[0], [0.0, -0.5, 0.0, 4.0]);
    assert_eq!(first.m[1], [1.0, 0.0, 0.0, -7.0]);
    assert_eq!(first.m[2], [0.0, 0.0, 1.5, -2.0]);
}

#[test]
fn dying_is_done_by_kind() {
    // a fortress below -2; a building below -2 or a space building at once
    let mut m = with(category(EE_CLASS_KIND_FORTRESS, 0));
    m.units.get_mut(&UNIT).unwrap().location[2] = -1.0;
    assert_eq!(answer(&mut m, TRIGGER_DYING_ANIMATION_FINISHED), 0);
    m.units.get_mut(&UNIT).unwrap().location[2] = -2.5;
    assert_eq!(answer(&mut m, TRIGGER_DYING_ANIMATION_FINISHED), 1);
    let plain = EE_CLASS_KIND_GATE | EE_CLASS_KIND_MINING_BUILDING | EE_CLASS_KIND_FORTRESS;
    let mut m = with(category(
        EE_CLASS_KIND_BUILDING,
        plain | EE_CLASS_KIND_NAVAL_BUILDING | EE_CLASS_KIND_SPACE_BUILDING | EE_CLASS_KIND_BUILDING_PRIEST,
    ));
    assert_eq!(answer(&mut m, TRIGGER_DYING_ANIMATION_FINISHED), 0);
    m.units.get_mut(&UNIT).unwrap().class.mUnitType = UNIT_TYPE_SPACE_DOCK as _;
    assert_eq!(answer(&mut m, TRIGGER_DYING_ANIMATION_FINISHED), 1);
    // a ship once sunk; a spaceship at once; a helicopter below its tile
    let mut m = with(category(EE_CLASS_KIND_NAVAL, EE_CLASS_KIND_NAVAL_TRANSPORT));
    assert_eq!(answer(&mut m, TRIGGER_DYING_ANIMATION_FINISHED), 0);
    m.setf(Trace::SunkTopZ, UNIT, 0, 0, 0.5);
    assert_eq!(answer(&mut m, TRIGGER_DYING_ANIMATION_FINISHED), 0);
    assert!(m.asked(Trace::SunkTopZ));
    m.setf(Trace::SunkTopZ, UNIT, 0, 0, -0.5);
    assert_eq!(answer(&mut m, TRIGGER_DYING_ANIMATION_FINISHED), 1);
    let mut m = with(category(EE_CLASS_KIND_SPACESHIP, EE_CLASS_KIND_PLANET_SPACESHIP));
    assert_eq!(answer(&mut m, TRIGGER_DYING_ANIMATION_FINISHED), 1);
    let mut m = with(category(EE_CLASS_KIND_HELICOPTER, EE_CLASS_KIND_HELICOPTER_PRIEST));
    m.setf(Trace::Tile, UNIT, 0, 0, 3.0);
    m.units.get_mut(&UNIT).unwrap().location[2] = 3.0;
    assert_eq!(answer(&mut m, TRIGGER_DYING_ANIMATION_FINISHED), 0);
    m.units.get_mut(&UNIT).unwrap().location[2] = 2.0;
    assert_eq!(answer(&mut m, TRIGGER_DYING_ANIMATION_FINISHED), 1);
    m.set(Trace::Waypoints, UNIT, 0, 0, 2);
    assert_eq!(answer(&mut m, TRIGGER_MOVE_PREPARATION_COMPLETE), 1, "waypoints, no path flag asked");
}

#[test]
fn the_citizen_starts_its_next_build_and_its_goal_answers_its_triggers() {
    let mut m = with(category(EE_CLASS_KIND_LAND_CITIZEN, 0));
    assert_eq!(answer(&mut m, TRIGGER_BUILD_QUEUE_EMPTY), 1);
    assert_eq!(answer(&mut m, TRIGGER_BUILDING_IN_BUILD_QUEUE), 0);
    assert!(!m.log.contains(&(Trace::BuildQueue, 1)), "an empty queue pops nothing");
    m.set(Trace::BuildQueue, UNIT, 0, 0, 2);
    m.set(Trace::BuildQueue, UNIT, 0, 1, 1);
    assert_eq!(answer(&mut m, TRIGGER_BUILDING_IN_BUILD_QUEUE), 1);
    // a gather trigger: the active goal's answer, 2 when it is not the current goal; none: false
    assert_eq!(answer(&mut m, 4009), 0);
    m.set(Trace::Goal, UNIT, 0, 0, ACTIVE_OBJ as i64);
    m.set(Trace::GoalCondition, UNIT, ACTIVE_OBJ, 4009, 1);
    assert_eq!(answer(&mut m, 4009), 2);
    assert_eq!(answer(&mut m, TRIGGER_SMART_TASK_NOT_ASSIGNED), 0, "no current goal");
    m.goals.insert(ACTIVE_OBJ, Goal { obj: ACTIVE_OBJ, kind: GOAL_BUILD_REPAIR, b1c: false, forced: false });
    assert_eq!(answer(&mut m, TRIGGER_GOAL_IS_REPAIR_SITE), 1);
}

#[test]
fn the_priests_conversion_triggers() {
    let mut m = with(category(EE_CLASS_KIND_LAND_PRIEST, 0));
    let attacker = 0x200;
    m.units.get_mut(&UNIT).unwrap().cx.mPower = 50;
    m.set(Trace::ConversionCost, UNIT, 0, 0, 60);
    assert_eq!(answer(&mut m, TRIGGER_HAS_ENOUGH_MANA_FOR_CONVERSION), 0, "no attacker");
    m.set(Trace::LastAttacker, UNIT, 0, 0, attacker);
    assert_eq!(answer(&mut m, TRIGGER_HAS_ENOUGH_MANA_FOR_CONVERSION), 0);
    m.units.get_mut(&UNIT).unwrap().cx.mPower = 60;
    assert_eq!(answer(&mut m, TRIGGER_HAS_ENOUGH_MANA_FOR_CONVERSION), 1);
    m.set(Trace::CanConvert, UNIT, attacker as u64, 0, 1);
    assert_eq!(answer(&mut m, TRIGGER_ATTACKER_IS_LEGAL_CONVERSION_TARGET), 1);
    // no current goal: not a conversion
    assert_eq!(answer(&mut m, TRIGGER_GOAL_IS_NOT_CONVERSION), 1);
    assert_eq!(answer(&mut m, TRIGGER_GOAL_IS_CONVERSION), 0);
    m.set(Trace::Goal, UNIT, 0, 1, STATE_OBJ as i64);
    m.goals.insert(STATE_OBJ, Goal { obj: STATE_OBJ, kind: GOAL_ATTACK_UNIT, b1c: false, forced: false });
    m.attack = Some(AttackGoal { valid: true, ..Default::default() });
    assert_eq!(answer(&mut m, TRIGGER_GOAL_IS_CONVERSION), 1);
    assert_eq!(answer(&mut m, TRIGGER_GOAL_IS_NOT_CONVERSION), 0);
    assert_eq!(answer(&mut m, TRIGGER_CONVERT_GOAL_STILL_VALID), 1);
    assert_eq!(answer(&mut m, TRIGGER_ENEMY_UNIT_CONVERTED), 0);
    // a crusader's attack that is not a conversion
    m.set(Trace::Crusader, UNIT, 0, 0, 1);
    assert_eq!(answer(&mut m, TRIGGER_GOAL_IS_CONVERSION), 0);
    assert_eq!(answer(&mut m, TRIGGER_GOAL_IS_NOT_CONVERSION), 1);
}

#[test]
fn the_temple_asks_the_building_then_the_priest() {
    let mut m = with(category(EE_CLASS_KIND_BUILDING_PRIEST, 0));
    m.set(Trace::LastAttacker, UNIT, 0, 0, 0x200);
    m.set(Trace::CanConvert, UNIT, 0x200, 0, 1);
    assert_eq!(answer(&mut m, TRIGGER_ATTACKER_IS_LEGAL_CONVERSION_TARGET), 1);
    // the building's answer came first: its common answer asked the (absent) active goal
    assert_eq!(m.log[0].0, Trace::Goal);
    assert_eq!(answer(&mut m, TRIGGER_LAUNCHED_AIRPLANE), 1);
}

#[test]
fn the_gate_and_the_mine() {
    let mut m = with(category(EE_CLASS_KIND_GATE, 0));
    m.units.get_mut(&UNIT).unwrap().cx.mOpenFraction = 1.0;
    m.units.get_mut(&UNIT).unwrap().cx.mIsLocked = true;
    assert_eq!(answer(&mut m, TRIGGER_IS_OPEN), 1);
    assert_eq!(answer(&mut m, TRIGGER_IS_CLOSED), 0);
    assert_eq!(answer(&mut m, TRIGGER_LOCKED), 1);
    assert_eq!(answer(&mut m, TRIGGER_NOT_LOCKED), 0);
    m.set(Trace::Member, UNIT, CLASS, Member::PasserNear as i64, 1);
    assert_eq!(answer(&mut m, TRIGGER_UNIT_IN_OPENING_RANGE), 1);
    assert_eq!(answer(&mut m, TRIGGER_SPECIAL_UNIT_NOT_IN_OPENING_RANGE), 1);
    let mut m = with(category(EE_CLASS_KIND_MINING_BUILDING, 0));
    assert_eq!(answer(&mut m, TRIGGER_RESOURCE_DEPLETED), 0);
    m.set(Trace::MineDepleted, UNIT, 0, 0, 1);
    assert_eq!(answer(&mut m, TRIGGER_RESOURCE_DEPLETED), 1);
    assert!(m.asked(Trace::MineDepleted));
}

#[test]
fn the_waypoint_and_location_statements_are_the_hosts() {
    let mut m = with(category(EE_CLASS_KIND_LAND, 0));
    m.set(Trace::WaypointStep, UNIT, 0, 2, 1);
    assert_eq!(answer(&mut m, TRIGGER_ARRIVED_AT_MOVE_WAYPOINT), 1);
    assert_eq!(answer(&mut m, TRIGGER_NO_MORE_WAYPOINTS), 0);
    m.set(Trace::OffMap, UNIT, 0, 1, 1);
    assert_eq!(answer(&mut m, TRIGGER_LOCATION_IN_SPACE), 1);
    assert_eq!(answer(&mut m, TRIGGER_LOCATION_OFF_MAP), 0);
    // the bottom of space: the position at or below -6
    m.points.insert((Trace::Position, UNIT), [1.0, 1.0, -6.0]);
    assert_eq!(answer(&mut m, TRIGGER_REACHED_BOTTOM_OF_SPACE), 1);
    m.set(Trace::Tile, UNIT, 0, 0, i64::from(TERRAIN_SPACE));
    assert_eq!(answer(&mut m, TRIGGER_UNIT_HIT_SPACE), 1);
}

#[test]
fn goal_snapshot_requires_a_live_location_for_the_forced_flag() {
    let mut world = crate::World::new();
    let id = world.goals_mut().alloc(GOAL_LOCATION as u8, true, 0);
    let raw = id.to_raw();
    let location = crate::units::location::EeUnitsLocationGoal { forced_move: true, ..Default::default() };
    world.goals_mut().set_kind_state(raw, crate::world::GoalKind::Location(location));
    let g = Goal::from_world(&world, raw);
    assert_eq!((g.obj, g.kind, g.b1c, g.forced), (raw, GOAL_LOCATION, true, true));
    world.goals_mut().get_mut(id).unwrap().kind = GOAL_ATTACK_UNIT as u8;
    assert!(!Goal::from_world(&world, raw).forced);
    world.goals_mut().remove(id);
    let g = Goal::from_world(&world, raw);
    assert_eq!((g.obj, g.kind, g.b1c, g.forced), (raw, 0, false, false));
}

#[test]
fn post_evaluation_reads_follow_current_orders_but_time_the_original_generation() {
    use crate::units::goals::EeUnitsGoalQueue;
    let mut world = crate::World::new();
    let active = world.goals_mut().alloc(GOAL_LOCATION as u8, false, 1);
    world.goals_mut().get_mut(active).unwrap().start_time = 17;
    let current = world.goals_mut().alloc(GOAL_LOCATION as u8, false, 22);
    let waypoint = crate::units::location::EeUnitsLocationGoal { auto_waypoint: true, ..Default::default() };
    world.goals_mut().set_kind_state(current.to_raw(), crate::world::GoalKind::Location(waypoint));
    let mut unit = Box::new(crate::world::Unit::new(true));
    unit.complex.mGoalState = Some(current);
    unit.complex.mActiveGoal = Some(active);
    unit.push_owned_goal_queue(Box::new(EeUnitsGoalQueue {
        goals: vec![current.to_raw(), active.to_raw()],
        ..Default::default()
    }));
    let (id, handle) = world.units_mut().insert(unit, false);
    let automatic = |world: &crate::World| {
        TriggerState::read(world, world.units().get_by_handle(handle), Focus::AutoWaypoint).auto_waypoint_queued
    };
    let elapsed = |world: &crate::World| {
        TriggerState::read(world, world.units().get_by_handle(handle), Focus::GoalClock(active.to_raw())).elapsed
    };
    assert!(automatic(&world));
    assert_eq!(elapsed(&world), 0u32.wrapping_sub(17));
    assert_eq!(TriggerState::read(&world, None, Focus::GoalClock(active.to_raw())).elapsed, 0u32.wrapping_sub(17));
    world.units_mut().get_mut(id).unwrap().owned_goal_queue_mut(0).unwrap().goals.pop();
    assert!(!automatic(&world));
    world.goals_mut().remove(active);
    let replacement = world.goals_mut().alloc(GOAL_LOCATION as u8, false, 3);
    world.goals_mut().get_mut(replacement).unwrap().start_time = 35;
    assert_eq!(elapsed(&world), 0);
}

#[test]
fn order_snapshot_reads_both_queues_on_simple_units_and_drops_stale_links() {
    use crate::units::goals::EeUnitsGoalQueue;
    let mut world = crate::World::new();
    let goal = world.goals_mut().alloc(GOAL_LOCATION as u8, false, 0);
    let mut unit = Box::new(crate::world::Unit::new(false));
    for goals in [vec![0, goal.to_raw()], vec![goal.to_raw()]] {
        unit.push_owned_goal_queue(Box::new(EeUnitsGoalQueue { goals, ..Default::default() }));
    }
    let (id, handle) = world.units_mut().insert(unit, false);
    let state = TriggerState::read(&world, world.units().get_by_handle(handle), Focus::Orders);
    assert!(state.location_queued && state.fighter_goal);
    world.goals_mut().remove(goal);
    let state = TriggerState::read(&world, world.units().get_by_handle(handle), Focus::Orders);
    assert!(!state.location_queued);
    // The fighter only checks for a non-null front entry.
    assert!(state.fighter_goal);
    world.units_mut().remove(id);
    assert!(!TriggerState::read(&world, world.units().get_by_handle(handle), Focus::Orders).fighter_goal);
}

#[test]
fn behavior_answers_are_independent() {
    let mut m = with(category(EE_CLASS_KIND_LAND, 0));
    for mask in 0..16 {
        m.behavior.mCanTargetEnemies = mask & 1 != 0;
        m.behavior.mCanFlee = mask & 2 != 0;
        m.behavior.mCanPursuePastInitialContactLOS = mask & 4 != 0;
        m.behavior.mReturnsToInitialContactLocation = mask & 8 != 0;
        for (bit, event) in [
            (1, TRIGGER_CAN_I_TARGET_ENEMIES),
            (2, TRIGGER_CAN_FLEE),
            (4, TRIGGER_CAN_I_PURSUE_PAST_INITIAL_CONTACT_LOS),
            (8, TRIGGER_RETURNS_TO_INITIAL_CONTACT_LOCATION),
        ] {
            assert_eq!(answer(&mut m, event), i32::from(mask & bit != 0));
        }
    }
}
#[test]
fn the_attack_goal_flags() {
    let mut world = crate::World::new();
    let pid = crate::ids::PlayerId::new(1).unwrap();
    let other = crate::ids::PlayerId::new(2).unwrap();
    let mut player = Box::new(crate::world::Player::new());
    player.rts.mPlayerID = 1;
    player.saved.mEnemies[2] = 1;
    world.set_player(pid, player);
    let mut enemy = Box::new(crate::world::Player::new());
    enemy.rts.mPlayerID = 2;
    world.set_player(other, enemy);
    let mut t = Box::new(crate::world::Unit::new(true));
    t.rts.mPlayer = Some(other);
    t.rts.mTileNode = crate::ids::TileNodeHandle::from_u64(1);
    t.complex.mIsDisabled = true;
    let (tid, target) = world.units_mut().insert(t, true);
    world.units_mut().get_mut(tid).unwrap().unit.mComplexUnit = Some(tid);
    let mut s = Box::new(crate::world::Unit::new(true));
    s.rts.mPlayer = Some(pid);
    s.rts.mObjectKind.mValue = crate::units::kinds::EE_OBJECT_COMPLEX_UNIT;
    let (uid, unit) = world.units_mut().insert(s, true);
    let info =
        |world: &crate::World| TriggerState::read(world, world.units().get_by_handle(unit), Focus::Attack).attack;
    assert_eq!(info(&world), None);
    let goal = world.goals_mut().alloc(GOAL_ATTACK_UNIT as u8, true, 0);
    world.units_mut().get_mut(uid).unwrap().complex.mGoalState = Some(goal);
    assert_eq!(info(&world), Some(AttackGoal::default()));
    world.goals_mut().get_mut(goal).unwrap().state =
        crate::world::GoalKind::AttackUnit(crate::combat::goal_attack::EeCombatAttackGoal {
            target,
            convert: 1,
            ..Default::default()
        });
    assert_eq!(info(&world), Some(AttackGoal { valid: false, conversion: true, friendly: false }));
    world.units_mut().get_mut(tid).unwrap().complex.mDisabledReason = 0x1a;
    world.player_mut(pid).unwrap().saved.mEnemies[2] = 0;
    assert_eq!(info(&world), Some(AttackGoal { valid: true, conversion: true, friendly: true }));
    world.goals_mut().remove(goal);
    assert_eq!(info(&world), None)
}

#[test]
fn evaluation_captures_the_active_goal_and_initial_attacker_before_callbacks() {
    let mut world = crate::World::new();
    let mut source = Box::new(crate::world::Unit::new(true));
    source.rts.mObjectKind.mValue = crate::units::kinds::EE_OBJECT_COMPLEX_UNIT;
    let (key, handle) = world.units_mut().insert(source, true);
    let (foe, attacker) = world.units_mut().insert(Box::new(crate::world::Unit::new(true)), true);
    world.units_mut().get_mut(key).unwrap().complex.mLastAttacker = Some(foe);
    world.units_mut().get_mut(key).unwrap().complex.mPower = -17;
    let idle = TriggerState::read(&world, world.units().get_by_handle(handle), Focus::Evaluate);
    assert!(idle.goal.is_none() && idle.evaluation.is_none());
    assert_eq!(idle.last_attacker, attacker);
    assert_eq!(idle.power, -17);
    let active = world.goals_mut().alloc(GOAL_ATTACK_UNIT as u8, true, 0);
    world.units_mut().get_mut(key).unwrap().complex.mActiveGoal = Some(active);
    let ready = TriggerState::read(&world, world.units().get_by_handle(handle), Focus::Evaluate);
    assert!(ready.evaluation.is_some());
    assert_eq!(ready.goal.unwrap().kind, GOAL_ATTACK_UNIT);
    assert!(TriggerState::read(&world, world.units().get_by_handle(handle), Focus::CurrentGoal).goal.is_none());
    let info = TriggerState::read(&world, world.units().get_by_handle(handle), Focus::ActiveGoal);
    assert!(info.evaluation.is_none());
    assert_eq!(info.goal.unwrap().obj, active.to_raw());
    world.units_mut().remove(foe);
    assert_eq!(TriggerState::read(&world, world.units().get_by_handle(handle), Focus::Unit).last_attacker, 0);
}

#[test]
fn trigger_uses_the_borrowed_record_for_contact_terrain_and_distance() {
    let mut world = crate::World::new();
    let mut source = Box::new(crate::world::Unit::new(true));
    source.rts.mObjectKind.mValue = crate::units::kinds::EE_OBJECT_COMPLEX_UNIT;
    source.physical_model.location.m[0][3] = 3.;
    source.physical_model.location.m[1][3] = -4.;
    source.physical_model.location.m[2][3] = 0.25;
    source.complex.mSight = 2.75;
    source.complex.mInitialContactLocation.x = 7.;
    let mut target = Box::new(crate::world::Unit::new(true));
    target.rts.mObjectKind.mValue = crate::units::kinds::EE_OBJECT_COMPLEX_UNIT;
    let (id, handle) = world.units_mut().insert(target, false);
    let state = TriggerState::read(&world, Some(&source), Focus::Contact);
    assert_eq!(state.initial_contact[0], 7.);
    assert_eq!(state.line_of_sight, 2.75);
    assert_eq!(TriggerState::read(&world, Some(&source), Focus::Terrain).position, [3., -4., 0.25]);
    assert_eq!(TriggerState::read(&world, Some(&source), Focus::Target(handle)).distance_squared, 25.);
    world.units_mut().remove(id);
    assert_eq!(TriggerState::read(&world, Some(&source), Focus::Target(handle)).distance_squared, 0.);
}
