//! Combat triggers and steps with stable CBTC and CBGS capture tags.
#[repr(i32)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CombatGoal {
    AttackUnit = 0,
    AttackGround = 1,
    Heal = 2,
    Projectile = 3,
    Missile = 4,
    Torpedo = 5,
}
#[repr(i32)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Read {
    LineOfSight = 1,
    InRangeToHit = 2,
    InReach = 3,
    Seen = 4,
    FacesArch = 5,
    Faces = 6,
    FacesMoving = 7,
    DistanceSquared = 8,
    Bordering = 9,
    LineBlocked = 10,
    GateClosed = 11,
    StillReachable = 12,
    EnemyInRange = 13,
    Base = 14,
    CanReachTile = 15,
    FacesPoint = 16,
    HealInRange = 17,
    Repairable = 18,
    ImpactUnit = 19,
    Targetable = 20,
    GroundImpact = 21,
    WaterImpact = 22,
}
/// No action.
pub const EE_COMBAT_CONDITION_NONE: i32 = 0;
/// `inUnit->SetGoal(new EEUGAttackUnit(inUnit, <the impact unit>, false, false), 0, 0)`.
pub const EE_COMBAT_CONDITION_ATTACK_IMPACT_UNIT: i32 = 1;

/// One lazy read and its answer.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EeCombatRead {
    /// Capture tag
    pub code: i32,
    /// 0/1, the `long` result, or an f32's bits
    pub value: u32,
}

/// A trigger test's reads (the capture's CBTC layout). The store fills everything above `reads`; the test logs its
/// lazy reads.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct EeCombatConditionIn {
    /// Capture tag
    pub kind: i32,
    pub event: u32,
    pub unit_id: u32,
    /// the target's id (0 without one)
    pub target_id: u32,
    /// the unit's goal's `mKind` (-1 without one)
    pub goal_kind: i32,
    /// the unit's player `IsHuman`
    pub human: i32,
    /// the unit's `mStats->mRange`
    pub range: f32,
    pub reload_timer: i32,
    /// `mStats->mReloadTime`
    pub reload_time: i32,
    /// `mStats->mCanFireOverWalls`
    pub fire_over_walls: i32,
    /// `mHerd != NULL`
    pub herd: i32,
    /// the unit's class `IsCrusader`
    pub crusader: i32,
    /// the attack goal's `mIsConvert`
    pub convert: i32,
    /// the class's `mIsParatrooperBomber`
    pub paratrooper_bomber: i32,
    /// the unit's `mCloaked` (a missile's lifetime flag)
    pub cloaked: u32,
    /// `mFlightTime` and `mStats->mFlightTime`
    pub flight_time: i32,
    pub flight_time_max: i32,
    /// the class's `GetHealThreshold()`
    pub heal_threshold: f32,
    /// the target: the attack goal's, the heal goal's, or (shots) the attack-unit goal's
    pub has_target: i32,
    pub target_hp: i32,
    pub target_tile: [i32; 2],
    /// the attack goal's last known target tile
    pub goal_tile: [i32; 2],
    /// the target's complex unit is there, its velocity, cloak and container
    pub target_complex: i32,
    pub target_velocity: f32,
    pub target_cloakable: i32,
    /// `GetIsCloaked()`
    pub target_cloaked: i32,
    /// the target class's `mCloakRadius`
    pub target_cloak_radius: i32,
    pub target_container: i32,
    /// the target's player is the unit's
    pub target_same_player: i32,
    /// the unit's player is at war with the target's (`mEnemies[target player] != 0`)
    pub target_enemy: i32,
    /// the target's player is at war with the unit's
    pub target_enemy_of: i32,
    /// the target class's `mFamily`, `mCategory`, `IsLandBuilding()`
    pub target_family: u32,
    pub target_category: u32,
    pub target_land_building: i32,
    /// the target's `mStats->mAttack`, `mStats->mMaxHitPoints`
    pub target_attack: f32,
    pub target_max_hp: i32,
    /// the lazy reads made (may exceed the log's 4)
    pub reads: i32,
    pub log: [EeCombatRead; 4],
}

/// A trigger test's outcome.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EeCombatConditionOut {
    /// the test's value (`bool` 0/1; the shots' `long`)
    pub result: i32,
    /// `EE_COMBAT_CONDITION_*`
    pub action: i32,
}

#[repr(i32)]
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Step {
    PhysicsAction = 1,
    Faces = 2,
    Animation = 3,
    SetAnimation = 4,
    DropPath = 5,
    RetargetGate = 6,
    AttackFrameSet = 7,
    SoundFrame = 8,
    Frame = 9,
    FireShot = 10,
    ReloadTimer = 11,
    SearchTimer = 12,
    PathAttempts = 13,
    FiringHigh = 14,
}
/// One operation of a step, its argument and (a read) its answer.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EeCombatStepOp {
    /// Capture tag
    pub op: i32,
    pub arg: i32,
    pub value: i32,
}

/// A goal step's reads and its plan (the capture's CBGS layout). The store fills everything above `count`; the step
/// logs its operations.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EeCombatStepIn {
    /// CombatGoal capture tag
    pub kind: i32,
    /// the unit's command's `mType` (0 without one)
    pub command: u32,
    pub unit_id: u32,
    /// the target's id (0 without one; attack ground: 0)
    pub target_id: u32,
    /// `mStats->mReloadTime`, `mStats->mCanFireOverWalls`
    pub reload_time: i32,
    pub fire_over_walls: i32,
    /// the operations issued (may exceed the log's 12)
    pub count: i32,
    pub log: [EeCombatStepOp; 12],
}

// ---- the trigger tests

// the triggers (ee/EEUnitAction.h)
const T_FLIGHT_TIME_ALARM: u32 = 1000;
const T_FLY_OFF_MAP_AFTER_ATTACK: u32 = 1009;
const T_ENEMY_UNIT_DESTROYED: u32 = 2003;
const T_UNIT_IN_WEAPON_RANGE: u32 = 2013;
const T_UNIT_NOT_ON_MAP: u32 = 2022;
const T_ENEMY_UNIT_LEFT_LOS: u32 = 2023;
const T_ENEMY_UNIT_MOVING: u32 = 2025;
const T_ENEMY_UNIT_NO_LONGER_VISIBLE: u32 = 2026;
const T_FACING_ENEMY_UNIT: u32 = 2027;
const T_ENEMY_UNIT_INSIDE_FIRING_ARCH: u32 = 2028;
const T_READY_TO_FIRE_AGAIN: u32 = 2031;
const T_UNIT_ON_TILE_BORDERING_TARGET: u32 = 2032;
const T_ATTACKER_IS_RANGED_UNIT: u32 = 2033;
const T_ENEMY_UNIT_MOVED: u32 = 2034;
const T_CEASE_FIRE: u32 = 2036;
const T_ENEMY_IS_BUILDING: u32 = 2038;
const T_BLOCKED_BY_WALL: u32 = 2042;
const T_TARGET_IS_NOT_DEFENSIVE_BUILDING: u32 = 2046;
const T_LOCATION_INSIDE_FIRING_ARCH: u32 = 2053;
const T_LOCATION_IN_WEAPON_RANGE: u32 = 2054;
const T_TARGET_IS_SPECIAL_ENEMY: u32 = 2055;
const T_ENEMY_UNIT_HAS_NOT_MOVED_ONE_TILE: u32 = 2056;
const T_ENEMY_UNIT_UNDETECTABLE: u32 = 2059;
const T_ENEMY_UNIT_REACHABLE: u32 = 5005;
const T_ENEMY_UNIT_IN_LOS: u32 = 5015;
const T_UNIT_HIT_SPACE: u32 = 5033;
const T_DYING_ANIMATION_FINISHED: u32 = 6000;
const T_RESOURCES_ROTTED_AWAY: u32 = 6001;
const T_UNIT_ROTTED_AWAY: u32 = 6002;
const T_UNIT_FACING_NOT_REQUIRED: u32 = 9014;
const T_PROJECTILE_HIT_UNIT: u32 = 14000;
const T_PROJECTILE_HIT_GROUND: u32 = 14001;
const T_PROJECTILE_HIT_WATER: u32 = 14002;
const T_UNIT_TARGET_NO_LONGER_VALID: u32 = 14003;
const T_NEW_TARGET_SELECTED: u32 = 14004;
const T_TARGET_NEEDS_HEALING: u32 = 18001;
const T_HEALEE_IN_HEALING_RANGE: u32 = 18002;
const T_GOAL_IS_HEAL: u32 = 18003;
const T_FACING_HEALEE: u32 = 18004;
const T_HEALEE_DESTROYED: u32 = 18005;
const T_HEALEE_NO_LONGER_VISIBLE: u32 = 18006;

// the actions a step switches on (ee/EEUnitAction.h)
const A_ATTACK_ENEMY_UNIT: u32 = 2001;
const A_ATTACK_LOCATION: u32 = 2002;
const A_FACE_ENEMY_UNIT: u32 = 2012;
const A_FACE_LOCATION: u32 = 2027;
const A_CHANGE_TARGET_FOR_SPECIAL_ENEMY: u32 = 2031;
const A_TURN_TO_FACE_HEALEE: u32 = 16002;

// kGoalAttackUnit (ee/EEUnitGoal.h), kUnitFamilyBuilding (ee/EEUnitClassIDs.h), the off-map tile, the turning set
const GOAL_ATTACK_UNIT: i32 = 2;
const FAMILY_BUILDING: u32 = 3;
const OFF_MAP: i32 = -10000;
const TURNING_ANIMATION: i32 = 0xd;
pub(super) const HIGH_FIRING_ANIMATION: i32 = 8;

pub(super) trait Triggers {
    fn line_of_sight(&mut self) -> f32;
    fn in_range_to_hit(&mut self) -> bool;
    fn in_reach(&mut self) -> bool;
    fn seen(&mut self) -> bool;
    fn faces_arch(&mut self) -> bool;
    fn faces(&mut self) -> bool;
    fn faces_moving(&mut self) -> bool;
    fn distance_squared(&mut self) -> f32;
    fn bordering(&mut self) -> bool;
    fn line_blocked(&mut self) -> bool;
    fn gate_closed(&mut self) -> bool;
    fn still_reachable(&mut self) -> bool;
    fn enemy_in_range(&mut self) -> bool;
    fn base(&mut self) -> i32;
    fn can_reach_tile(&mut self) -> bool;
    fn faces_point(&mut self) -> bool;
    fn heal_in_range(&mut self) -> bool;
    fn repairable(&mut self) -> bool;
    fn impact_unit(&mut self) -> bool;
    fn targetable(&mut self) -> bool;
    fn ground_impact(&mut self) -> bool;
    fn water_impact(&mut self) -> bool;
}
/// The record and the host: every lazy read goes through here, logged in order.
struct Reads<'a, H: Triggers> {
    rec: &'a mut EeCombatConditionIn,
    host: &'a mut H,
}

impl<H: Triggers> Reads<'_, H> {
    fn record(&mut self, tag: Read, value: u32) {
        let code = tag as i32;
        if let Ok(at) = usize::try_from(self.rec.reads) {
            if let Some(slot) = self.rec.log.get_mut(at) {
                *slot = EeCombatRead { code, value };
            }
        }
        self.rec.reads = self.rec.reads.wrapping_add(1);
    }
    fn flag(&mut self, tag: Read, test: impl FnOnce(&mut H) -> bool) -> bool {
        let answer = test(self.host);
        self.record(tag, u32::from(answer));
        answer
    }
    fn float(&mut self, tag: Read, measure: impl FnOnce(&mut H) -> f32) -> f32 {
        let value = measure(self.host);
        self.record(tag, value.to_bits());
        value
    }
    fn base(&mut self) -> i32 {
        let result = self.host.base();
        self.record(Read::Base, result as u32);
        result
    }
}

pub(super) fn condition(
    kind: CombatGoal,
    rec: &mut EeCombatConditionIn,
    host: &mut impl Triggers,
) -> EeCombatConditionOut {
    let mut r = Reads { rec, host };
    match kind {
        CombatGoal::AttackUnit => goal_out(attack_unit(&mut r)),
        CombatGoal::AttackGround => goal_out(attack_ground(&mut r)),
        CombatGoal::Heal => goal_out(heal(&mut r)),
        CombatGoal::Projectile => shot(&mut r, false),
        CombatGoal::Missile => shot(&mut r, true),
        CombatGoal::Torpedo => torpedo(&mut r),
    }
}

fn goal_out(result: bool) -> EeCombatConditionOut {
    EeCombatConditionOut { result: i32::from(result), action: EE_COMBAT_CONDITION_NONE }
}

/// `EEUnitGoal::EvaluateCondition`.
fn goal_base(event: u32) -> bool {
    event == T_UNIT_FACING_NOT_REQUIRED
}

/// `EEUGAttackUnit::EvaluateCondition`.
fn attack_unit<H: Triggers>(r: &mut Reads<'_, H>) -> bool {
    let i = *r.rec;
    match i.event {
        // a living target falls through to the hidden test (the original's switch)
        T_ENEMY_UNIT_DESTROYED => i.target_hp <= 0 || i.target_tile[0] == OFF_MAP || undetectable(&i),
        T_ENEMY_UNIT_UNDETECTABLE => undetectable(&i),
        T_UNIT_NOT_ON_MAP => i.target_tile[0] == OFF_MAP,
        T_UNIT_IN_WEAPON_RANGE => {
            if i.convert != 0 && i.crusader != 0 {
                r.flag(Read::InRangeToHit, H::in_range_to_hit)
            } else {
                r.flag(Read::InReach, H::in_reach)
            }
        }
        T_ENEMY_UNIT_NO_LONGER_VISIBLE => {
            (i.human != 0 || i.range > r.float(Read::LineOfSight, H::line_of_sight)) && !r.flag(Read::Seen, H::seen)
        }
        T_ENEMY_UNIT_INSIDE_FIRING_ARCH => r.flag(Read::FacesArch, H::faces_arch),
        T_ENEMY_UNIT_LEFT_LOS => {
            let minimum = r.float(Read::LineOfSight, H::line_of_sight);
            if i.range > minimum {
                !r.flag(Read::Seen, H::seen)
            } else {
                r.float(Read::DistanceSquared, H::distance_squared) > minimum * minimum
            }
        }
        T_ENEMY_UNIT_MOVING => {
            i.target_complex != 0 && i.target_velocity > 0.0 && !r.flag(Read::FacesMoving, H::faces_moving)
        }
        T_FACING_ENEMY_UNIT => r.flag(Read::Faces, H::faces),
        T_READY_TO_FIRE_AGAIN => i.reload_timer >= i.reload_time,
        T_UNIT_ON_TILE_BORDERING_TARGET => r.flag(Read::Bordering, H::bordering),
        T_ATTACKER_IS_RANGED_UNIT => i.range > 1.0,
        T_TARGET_IS_NOT_DEFENSIVE_BUILDING => {
            i.has_target != 0 && i.target_land_building != 0 && i.target_attack == 0.0
        }
        T_BLOCKED_BY_WALL => i.fire_over_walls == 0 && r.flag(Read::LineBlocked, H::line_blocked),
        T_ENEMY_IS_BUILDING => i.target_family == FAMILY_BUILDING,
        T_CEASE_FIRE => !(i.target_same_player == 0 && i.target_enemy != 0) && i.herd == 0,
        T_ENEMY_UNIT_MOVED => i.target_tile != i.goal_tile,
        T_TARGET_IS_SPECIAL_ENEMY => r.flag(Read::GateClosed, H::gate_closed),
        T_ENEMY_UNIT_HAS_NOT_MOVED_ONE_TILE => i.target_tile == i.goal_tile,
        T_ENEMY_UNIT_REACHABLE => r.flag(Read::StillReachable, H::still_reachable),
        T_ENEMY_UNIT_IN_LOS => r.flag(Read::EnemyInRange, H::enemy_in_range),
        event => goal_base(event),
    }
}

/// A cloaked enemy the unit cannot see through (the attack goal's hidden test).
fn undetectable(i: &EeCombatConditionIn) -> bool {
    i.has_target != 0
        && i.target_cloakable != 0
        && i.target_cloaked != 0
        && i.target_same_player == 0
        && i.target_enemy != 0
        && i.target_cloak_radius == 0
}

/// `EEUGAttackGround::EvaluateCondition`.
fn attack_ground<H: Triggers>(r: &mut Reads<'_, H>) -> bool {
    let i = *r.rec;
    match i.event {
        T_LOCATION_IN_WEAPON_RANGE => r.flag(Read::CanReachTile, H::can_reach_tile),
        T_LOCATION_INSIDE_FIRING_ARCH => r.flag(Read::FacesPoint, H::faces_point),
        T_ATTACKER_IS_RANGED_UNIT => i.range > 1.0,
        T_READY_TO_FIRE_AGAIN => i.reload_timer == 0,
        T_FLY_OFF_MAP_AFTER_ATTACK => i.paratrooper_bomber != 0,
        event => goal_base(event),
    }
}

/// `EEUGHealUnit::EvaluateCondition`.
fn heal<H: Triggers>(r: &mut Reads<'_, H>) -> bool {
    let i = *r.rec;
    match i.event {
        T_HEALEE_NO_LONGER_VISIBLE => !(i.human == 0 || r.flag(Read::Seen, H::seen)),
        T_HEALEE_DESTROYED => i.target_hp <= 0,
        T_FACING_HEALEE => r.flag(Read::Faces, H::faces),
        T_GOAL_IS_HEAL => true,
        T_HEALEE_IN_HEALING_RANGE => r.flag(Read::HealInRange, H::heal_in_range),
        T_TARGET_NEEDS_HEALING => {
            // the original divides the hit points as floats (a `long` over a `long` promoted to float)
            r.flag(Read::Repairable, H::repairable)
                && i.target_hp as f32 / i.target_max_hp as f32 <= i.heal_threshold
                && (i.target_same_player != 0 || i.target_enemy_of == 0)
        }
        _ => r.base() != 0,
    }
}

/// `EEUCProjectile::EvaluateCondition` (`missile` false) and `EEUCMissile::EvaluateCondition`.
fn shot<H: Triggers>(r: &mut Reads<'_, H>, missile: bool) -> EeCombatConditionOut {
    let i = *r.rec;
    let mut action = EE_COMBAT_CONDITION_NONE;
    let flag = match i.event {
        T_PROJECTILE_HIT_UNIT => {
            if r.flag(Read::ImpactUnit, H::impact_unit) {
                // the missile attacks whatever it hit; the projectile only a unit its class may target
                if missile || r.flag(Read::Targetable, H::targetable) {
                    action = EE_COMBAT_CONDITION_ATTACK_IMPACT_UNIT;
                }
                true
            } else {
                // a missile whose lifetime ran out (mCloaked 0) hits nothing
                missile && i.cloaked == 0
            }
        }
        T_DYING_ANIMATION_FINISHED | T_RESOURCES_ROTTED_AWAY | T_UNIT_ROTTED_AWAY => {
            i.goal_kind == GOAL_ATTACK_UNIT || r.base() != 0
        }
        T_FLIGHT_TIME_ALARM if !missile => i.flight_time >= i.flight_time_max,
        T_PROJECTILE_HIT_GROUND => r.flag(Read::GroundImpact, H::ground_impact),
        T_UNIT_TARGET_NO_LONGER_VALID => {
            i.goal_kind == GOAL_ATTACK_UNIT && (i.target_hp < 1 || (i.target_complex != 0 && i.target_container != 0))
        }
        T_PROJECTILE_HIT_WATER => r.flag(Read::WaterImpact, H::water_impact),
        T_NEW_TARGET_SELECTED => true,
        T_UNIT_HIT_SPACE if missile => false,
        // the base class's test, its `long` returned as it is
        _ => return EeCombatConditionOut { result: r.base(), action },
    };
    EeCombatConditionOut { result: i32::from(flag), action }
}

/// `EEUCTorpedo::EvaluateCondition` (the other triggers: `EEUCMissile`'s test, a host read).
fn torpedo<H: Triggers>(r: &mut Reads<'_, H>) -> EeCombatConditionOut {
    let result = match r.rec.event {
        T_PROJECTILE_HIT_GROUND => i32::from(r.flag(Read::GroundImpact, H::ground_impact)),
        T_PROJECTILE_HIT_WATER => 0,
        _ => r.base(),
    };
    EeCombatConditionOut { result, action: EE_COMBAT_CONDITION_NONE }
}

// ---- the steps

#[derive(Clone, Copy)]
pub(super) enum ShotSource {
    Unit,
    Ground { over_walls: bool },
}
pub(super) trait Actions {
    fn physics_action(&mut self, arg: i32);
    fn faces(&mut self) -> bool;
    fn animation(&mut self) -> i32;
    fn set_animation(&mut self, arg: i32);
    fn drop_path(&mut self);
    fn retarget_gate(&mut self);
    fn shot_frames(&mut self, source: ShotSource) -> (i32, i32);
    fn frame(&mut self) -> i32;
    fn fire_shot(&mut self);
    fn reload_timer(&mut self, arg: i32);
    fn search_timer(&mut self, arg: i32);
    fn path_attempts(&mut self, arg: i32);
}
struct Plan<'a, H: Actions> {
    rec: &'a mut EeCombatStepIn,
    host: &'a mut H,
}
impl<H: Actions> Plan<'_, H> {
    fn log(&mut self, tag: Step, arg: i32, value: i32) {
        let op = tag as i32;
        if let Ok(at) = usize::try_from(self.rec.count) {
            if let Some(slot) = self.rec.log.get_mut(at) {
                *slot = EeCombatStepOp { op, arg, value };
            }
        }
        self.rec.count = self.rec.count.wrapping_add(1);
    }
    fn stop(&mut self) {
        self.host.physics_action(1);
        self.log(Step::PhysicsAction, 1, 0);
    }
    fn drop_path(&mut self) {
        self.host.drop_path();
        self.log(Step::DropPath, 0, 0);
    }
    fn set_animation(&mut self, set: i32) {
        self.host.set_animation(set);
        self.log(Step::SetAnimation, set, 0);
    }
    fn face(&mut self) {
        self.stop();
        let faces = self.host.faces();
        self.log(Step::Faces, 0, faces.into());
        if !faces {
            let animation = self.host.animation();
            self.log(Step::Animation, 0, animation);
            if animation != TURNING_ANIMATION {
                self.set_animation(TURNING_ANIMATION);
            }
        }
        self.drop_path();
    }
    fn fire(&mut self, source: ShotSource) {
        let (set, sound) = self.host.shot_frames(source);
        match source {
            ShotSource::Unit => self.log(Step::AttackFrameSet, 0, set),
            ShotSource::Ground { over_walls: true } => {
                self.log(Step::FiringHigh, 0, (set == HIGH_FIRING_ANIMATION).into())
            }
            ShotSource::Ground { over_walls: false } => {}
        }
        self.log(Step::SoundFrame, set, sound);
        self.set_animation(set);
        let frame = self.host.frame();
        self.log(Step::Frame, 0, frame);
        if sound == frame {
            self.host.fire_shot();
            self.log(Step::FireShot, 0, 0);
        } else {
            let reload = self.rec.reload_time;
            self.host.reload_timer(reload);
            self.log(Step::ReloadTimer, reload, 0);
        }
        self.host.search_timer(0);
        self.log(Step::SearchTimer, 0, 0);
        self.drop_path();
        self.host.path_attempts(0);
        self.log(Step::PathAttempts, 0, 0);
    }
}
pub(super) fn step(kind: CombatGoal, rec: &mut EeCombatStepIn, host: &mut impl Actions) {
    let mut p = Plan { rec, host };
    match (kind, p.rec.command) {
        (CombatGoal::AttackUnit, A_CHANGE_TARGET_FOR_SPECIAL_ENEMY) => {
            p.host.retarget_gate();
            p.log(Step::RetargetGate, 0, 0);
        }
        (CombatGoal::AttackUnit, A_FACE_ENEMY_UNIT) | (CombatGoal::Heal, A_TURN_TO_FACE_HEALEE) => p.face(),
        (CombatGoal::AttackUnit, A_ATTACK_ENEMY_UNIT) => {
            p.stop();
            p.fire(ShotSource::Unit);
        }
        (CombatGoal::AttackGround, A_FACE_LOCATION) => {
            p.stop();
            p.drop_path();
        }
        (CombatGoal::AttackGround, A_ATTACK_ENEMY_UNIT | A_ATTACK_LOCATION) => {
            p.stop();
            p.fire(ShotSource::Ground { over_walls: p.rec.fire_over_walls != 0 });
        }
        _ => {}
    }
}

#[cfg(test)]
#[path = "goals_tests.rs"]
mod logic_tests;

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_records_are_the_capture_layout() {
        // every field 4 bytes, no padding (ee/EECombatFormulas.h's capture writes the bytes)
        assert_eq!(std::mem::size_of::<EeCombatRead>(), 8);
        assert_eq!(std::mem::size_of::<EeCombatConditionIn>(), 39 * 4 + 4 * 8);
        assert_eq!(std::mem::size_of::<EeCombatConditionOut>(), 8);
        assert_eq!(std::mem::size_of::<EeCombatStepOp>(), 12);
        assert_eq!(std::mem::size_of::<EeCombatStepIn>(), 7 * 4 + 12 * 12);
    }
}
