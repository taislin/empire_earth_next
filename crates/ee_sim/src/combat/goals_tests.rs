//! goals.rs: the trigger tests and steps over mock hosts (every lazy read and operation, in order).

use super::*;

/// Fixed answers per read code; the codes read, in order.
#[derive(Default)]
struct Answers {
    answers: Vec<(Read, u32)>,
    asked: Vec<Read>,
}

impl Answers {
    fn with(answers: &[(Read, u32)]) -> Self {
        Answers { answers: answers.to_vec(), asked: Vec::new() }
    }
}

impl Answers {
    fn answer(&mut self, tag: Read) -> u32 {
        self.asked.push(tag);
        self.answers.iter().find(|(c, _)| *c == tag).map_or(0, |(_, v)| *v)
    }
}

impl Triggers for Answers {
    fn line_of_sight(&mut self) -> f32 {
        f32::from_bits(self.answer(Read::LineOfSight))
    }
    fn in_range_to_hit(&mut self) -> bool {
        self.answer(Read::InRangeToHit) != 0
    }
    fn in_reach(&mut self) -> bool {
        self.answer(Read::InReach) != 0
    }
    fn seen(&mut self) -> bool {
        self.answer(Read::Seen) != 0
    }
    fn faces_arch(&mut self) -> bool {
        self.answer(Read::FacesArch) != 0
    }
    fn faces(&mut self) -> bool {
        self.answer(Read::Faces) != 0
    }
    fn faces_moving(&mut self) -> bool {
        self.answer(Read::FacesMoving) != 0
    }
    fn distance_squared(&mut self) -> f32 {
        f32::from_bits(self.answer(Read::DistanceSquared))
    }
    fn bordering(&mut self) -> bool {
        self.answer(Read::Bordering) != 0
    }
    fn line_blocked(&mut self) -> bool {
        self.answer(Read::LineBlocked) != 0
    }
    fn gate_closed(&mut self) -> bool {
        self.answer(Read::GateClosed) != 0
    }
    fn still_reachable(&mut self) -> bool {
        self.answer(Read::StillReachable) != 0
    }
    fn enemy_in_range(&mut self) -> bool {
        self.answer(Read::EnemyInRange) != 0
    }
    fn base(&mut self) -> i32 {
        self.answer(Read::Base) as i32
    }
    fn can_reach_tile(&mut self) -> bool {
        self.answer(Read::CanReachTile) != 0
    }
    fn faces_point(&mut self) -> bool {
        self.answer(Read::FacesPoint) != 0
    }
    fn heal_in_range(&mut self) -> bool {
        self.answer(Read::HealInRange) != 0
    }
    fn repairable(&mut self) -> bool {
        self.answer(Read::Repairable) != 0
    }
    fn impact_unit(&mut self) -> bool {
        self.answer(Read::ImpactUnit) != 0
    }
    fn targetable(&mut self) -> bool {
        self.answer(Read::Targetable) != 0
    }
    fn ground_impact(&mut self) -> bool {
        self.answer(Read::GroundImpact) != 0
    }
    fn water_impact(&mut self) -> bool {
        self.answer(Read::WaterImpact) != 0
    }
}
fn rec(kind: CombatGoal, event: u32) -> EeCombatConditionIn {
    EeCombatConditionIn { kind: kind as i32, event, goal_kind: -1, ..Default::default() }
}

fn target(mut r: EeCombatConditionIn) -> EeCombatConditionIn {
    r.has_target = 1;
    r.target_hp = 100;
    r.target_max_hp = 200;
    r.target_tile = [10, 12];
    r.goal_tile = [10, 12];
    r.target_complex = 1;
    r
}

fn run(mut r: EeCombatConditionIn, answers: &[(Read, u32)]) -> (EeCombatConditionOut, Vec<Read>, EeCombatConditionIn) {
    let mut host = Answers::with(answers);
    let kinds = [
        CombatGoal::AttackUnit,
        CombatGoal::AttackGround,
        CombatGoal::Heal,
        CombatGoal::Projectile,
        CombatGoal::Missile,
        CombatGoal::Torpedo,
    ];
    let out = condition(kinds[r.kind as usize], &mut r, &mut host);
    (out, host.asked, r)
}

fn result(r: EeCombatConditionIn, answers: &[(Read, u32)]) -> i32 {
    run(r, answers).0.result
}

#[test]
fn a_destroyed_target_and_the_hidden_test_it_falls_into() {
    let base = target(rec(CombatGoal::AttackUnit, T_ENEMY_UNIT_DESTROYED));
    assert_eq!(result(EeCombatConditionIn { target_hp: 0, ..base }, &[]), 1);
    assert_eq!(result(EeCombatConditionIn { target_tile: [OFF_MAP, 3], ..base }, &[]), 1);
    assert_eq!(result(base, &[]), 0);
    let hidden = EeCombatConditionIn { target_cloakable: 1, target_cloaked: 1, target_enemy: 1, ..base };
    assert_eq!(result(hidden, &[]), 1, "a living cloaked enemy counts as destroyed");
    assert_eq!(result(EeCombatConditionIn { target_cloak_radius: 3, ..hidden }, &[]), 0);
    assert_eq!(result(EeCombatConditionIn { target_same_player: 1, ..hidden }, &[]), 0);
    assert_eq!(result(EeCombatConditionIn { target_enemy: 0, ..hidden }, &[]), 0);
    assert_eq!(result(EeCombatConditionIn { event: T_ENEMY_UNIT_UNDETECTABLE, ..hidden }, &[]), 1);
    assert_eq!(result(EeCombatConditionIn { event: T_ENEMY_UNIT_UNDETECTABLE, has_target: 0, ..hidden }, &[]), 0);
    let (_, asked, r) = run(hidden, &[]);
    assert!(asked.is_empty());
    assert_eq!(r.reads, 0);
}

#[test]
fn the_weapon_range_test_of_a_converting_crusader_is_the_range_to_hit() {
    let base = target(rec(CombatGoal::AttackUnit, T_UNIT_IN_WEAPON_RANGE));
    let (out, asked, r) = run(EeCombatConditionIn { convert: 1, crusader: 1, ..base }, &[(Read::InRangeToHit, 1)]);
    assert_eq!((out.result, asked), (1, vec![Read::InRangeToHit]));
    assert_eq!((r.reads, r.log[0]), (1, EeCombatRead { code: Read::InRangeToHit as i32, value: 1 }));
    let (out, asked, _) = run(EeCombatConditionIn { convert: 1, ..base }, &[(Read::InRangeToHit, 1)]);
    assert_eq!((out.result, asked), (0, vec![Read::InReach]));
}

#[test]
fn the_sight_tests_read_the_line_of_sight_only_when_the_original_does() {
    let base = target(rec(CombatGoal::AttackUnit, T_ENEMY_UNIT_NO_LONGER_VISIBLE));
    let los = (Read::LineOfSight, 4.0f32.to_bits());
    // a human player's unit: no line of sight read
    let (out, asked, _) = run(EeCombatConditionIn { human: 1, ..base }, &[los]);
    assert_eq!((out.result, asked), (1, vec![Read::Seen]));
    // a computer's: the range past the line of sight, then the seen test
    let (out, asked, r) = run(EeCombatConditionIn { range: 5.0, ..base }, &[los, (Read::Seen, 1)]);
    assert_eq!((out.result, asked), (0, vec![Read::LineOfSight, Read::Seen]));
    assert_eq!(r.log[0].value, 4.0f32.to_bits());
    let (out, asked, _) = run(EeCombatConditionIn { range: 4.0, ..base }, &[los]);
    assert_eq!((out.result, asked), (0, vec![Read::LineOfSight]));
    // left the line of sight: the seen test past it, else the squared distance against its square
    let left = EeCombatConditionIn { event: T_ENEMY_UNIT_LEFT_LOS, ..base };
    let (out, asked, _) = run(EeCombatConditionIn { range: 5.0, ..left }, &[los]);
    assert_eq!((out.result, asked), (1, vec![Read::LineOfSight, Read::Seen]));
    let far = (Read::DistanceSquared, 16.5f32.to_bits());
    let (out, asked, _) = run(EeCombatConditionIn { range: 1.0, ..left }, &[los, far]);
    assert_eq!((out.result, asked), (1, vec![Read::LineOfSight, Read::DistanceSquared]));
    assert_eq!(
        result(EeCombatConditionIn { range: 1.0, ..left }, &[los, (Read::DistanceSquared, 16.0f32.to_bits())]),
        0
    );
}

#[test]
fn the_attack_goals_plain_triggers() {
    let base = target(rec(CombatGoal::AttackUnit, 0));
    let at = |event, r: EeCombatConditionIn| result(EeCombatConditionIn { event, ..r }, &[(Read::LineBlocked, 1)]);
    assert_eq!(at(T_UNIT_NOT_ON_MAP, EeCombatConditionIn { target_tile: [OFF_MAP, 0], ..base }), 1);
    assert_eq!(at(T_UNIT_NOT_ON_MAP, base), 0);
    assert_eq!(at(T_READY_TO_FIRE_AGAIN, EeCombatConditionIn { reload_timer: 5, reload_time: 5, ..base }), 1);
    assert_eq!(at(T_READY_TO_FIRE_AGAIN, EeCombatConditionIn { reload_timer: 4, reload_time: 5, ..base }), 0);
    assert_eq!(at(T_ATTACKER_IS_RANGED_UNIT, EeCombatConditionIn { range: 1.0, ..base }), 0);
    assert_eq!(at(T_ATTACKER_IS_RANGED_UNIT, EeCombatConditionIn { range: 1.5, ..base }), 1);
    let building = EeCombatConditionIn { target_land_building: 1, ..base };
    assert_eq!(at(T_TARGET_IS_NOT_DEFENSIVE_BUILDING, building), 1);
    assert_eq!(at(T_TARGET_IS_NOT_DEFENSIVE_BUILDING, EeCombatConditionIn { target_attack: 2.0, ..building }), 0);
    assert_eq!(at(T_TARGET_IS_NOT_DEFENSIVE_BUILDING, EeCombatConditionIn { has_target: 0, ..building }), 0);
    assert_eq!(at(T_BLOCKED_BY_WALL, base), 1);
    let (out, asked, _) = run(EeCombatConditionIn { event: T_BLOCKED_BY_WALL, fire_over_walls: 1, ..base }, &[]);
    assert_eq!((out.result, asked.len()), (0, 0), "a unit firing over walls asks nothing");
    assert_eq!(at(T_ENEMY_IS_BUILDING, EeCombatConditionIn { target_family: FAMILY_BUILDING, ..base }), 1);
    assert_eq!(at(T_ENEMY_IS_BUILDING, base), 0);
    // cease fire: never at war with an enemy's unit; otherwise unless the unit is in a herd
    let enemy = EeCombatConditionIn { target_enemy: 1, ..base };
    assert_eq!(at(T_CEASE_FIRE, enemy), 0);
    assert_eq!(at(T_CEASE_FIRE, base), 1);
    assert_eq!(at(T_CEASE_FIRE, EeCombatConditionIn { herd: 1, ..base }), 0);
    assert_eq!(at(T_CEASE_FIRE, EeCombatConditionIn { target_same_player: 1, ..enemy }), 1);
    let moved = EeCombatConditionIn { target_tile: [11, 12], ..base };
    assert_eq!((at(T_ENEMY_UNIT_MOVED, moved), at(T_ENEMY_UNIT_MOVED, base)), (1, 0));
    assert_eq!((at(T_ENEMY_UNIT_HAS_NOT_MOVED_ONE_TILE, moved), at(T_ENEMY_UNIT_HAS_NOT_MOVED_ONE_TILE, base)), (0, 1));
    // moving: a living complex target with speed the unit does not face
    let moving = EeCombatConditionIn { event: T_ENEMY_UNIT_MOVING, target_velocity: 0.5, ..base };
    assert_eq!(run(moving, &[]).1, vec![Read::FacesMoving]);
    assert_eq!(result(moving, &[]), 1);
    assert_eq!(result(moving, &[(Read::FacesMoving, 1)]), 0);
    assert!(run(EeCombatConditionIn { target_velocity: 0.0, ..moving }, &[]).1.is_empty());
    assert!(run(EeCombatConditionIn { target_complex: 0, ..moving }, &[]).1.is_empty());
    // the common goal: only the facing-not-required trigger
    assert_eq!(at(T_UNIT_FACING_NOT_REQUIRED, base), 1);
    assert_eq!(at(77, base), 0);
}

#[test]
fn the_attack_goals_host_triggers_are_one_read_each() {
    for (event, code) in [
        (T_ENEMY_UNIT_INSIDE_FIRING_ARCH, Read::FacesArch),
        (T_FACING_ENEMY_UNIT, Read::Faces),
        (T_UNIT_ON_TILE_BORDERING_TARGET, Read::Bordering),
        (T_TARGET_IS_SPECIAL_ENEMY, Read::GateClosed),
        (T_ENEMY_UNIT_REACHABLE, Read::StillReachable),
        (T_ENEMY_UNIT_IN_LOS, Read::EnemyInRange),
    ] {
        let r = target(rec(CombatGoal::AttackUnit, event));
        assert_eq!(run(r, &[(code, 1)]).0.result, 1);
        let (out, asked, _) = run(r, &[]);
        assert_eq!((out.result, asked), (0, vec![code]));
    }
}

#[test]
fn the_attack_ground_goals_triggers() {
    let base = rec(CombatGoal::AttackGround, 0);
    let at = |event, r: EeCombatConditionIn, a: &[(Read, u32)]| run(EeCombatConditionIn { event, ..r }, a);
    assert_eq!(at(T_LOCATION_IN_WEAPON_RANGE, base, &[(Read::CanReachTile, 1)]).0.result, 1);
    assert_eq!(at(T_LOCATION_INSIDE_FIRING_ARCH, base, &[]).1, vec![Read::FacesPoint]);
    assert_eq!(at(T_ATTACKER_IS_RANGED_UNIT, EeCombatConditionIn { range: 2.0, ..base }, &[]).0.result, 1);
    // ready to fire: the timer at 0 (not the attack goal's timer against the reload time)
    assert_eq!(at(T_READY_TO_FIRE_AGAIN, EeCombatConditionIn { reload_time: 9, ..base }, &[]).0.result, 1);
    assert_eq!(
        at(T_READY_TO_FIRE_AGAIN, EeCombatConditionIn { reload_timer: 9, reload_time: 9, ..base }, &[]).0.result,
        0
    );
    assert_eq!(at(T_FLY_OFF_MAP_AFTER_ATTACK, EeCombatConditionIn { paratrooper_bomber: 1, ..base }, &[]).0.result, 1);
    assert_eq!(at(T_UNIT_FACING_NOT_REQUIRED, base, &[]).0.result, 1);
    assert!(at(T_UNIT_FACING_NOT_REQUIRED, base, &[]).1.is_empty());
}

#[test]
fn the_heal_goals_triggers() {
    let base = target(rec(CombatGoal::Heal, 0));
    let at = |event, r: EeCombatConditionIn, a: &[(Read, u32)]| run(EeCombatConditionIn { event, ..r }, a);
    // out of sight: only a human player's healer asks
    assert_eq!(at(T_HEALEE_NO_LONGER_VISIBLE, base, &[]).1.len(), 0);
    assert_eq!(at(T_HEALEE_NO_LONGER_VISIBLE, base, &[]).0.result, 0);
    let human = EeCombatConditionIn { human: 1, ..base };
    assert_eq!(at(T_HEALEE_NO_LONGER_VISIBLE, human, &[]).0.result, 1);
    assert_eq!(at(T_HEALEE_NO_LONGER_VISIBLE, human, &[(Read::Seen, 1)]).0.result, 0);
    assert_eq!(at(T_HEALEE_DESTROYED, EeCombatConditionIn { target_hp: 0, ..base }, &[]).0.result, 1);
    assert_eq!(at(T_HEALEE_DESTROYED, base, &[]).0.result, 0);
    assert_eq!(at(T_FACING_HEALEE, base, &[]).1, vec![Read::Faces]);
    assert_eq!(at(T_GOAL_IS_HEAL, base, &[]).0.result, 1);
    assert_eq!(at(T_HEALEE_IN_HEALING_RANGE, base, &[]).1, vec![Read::HealInRange]);
    // needs healing: repairable, at or below the threshold (100 of 200), not an enemy's
    let needs = EeCombatConditionIn { heal_threshold: 0.5, ..base };
    let rep = [(Read::Repairable, 1)];
    assert_eq!(at(T_TARGET_NEEDS_HEALING, needs, &rep).0.result, 1);
    assert_eq!(at(T_TARGET_NEEDS_HEALING, EeCombatConditionIn { target_hp: 101, ..needs }, &rep).0.result, 0);
    assert_eq!(at(T_TARGET_NEEDS_HEALING, EeCombatConditionIn { target_enemy_of: 1, ..needs }, &rep).0.result, 0);
    let ours = EeCombatConditionIn { target_enemy_of: 1, target_same_player: 1, ..needs };
    assert_eq!(at(T_TARGET_NEEDS_HEALING, ours, &rep).0.result, 1);
    let (out, asked, _) = at(T_TARGET_NEEDS_HEALING, needs, &[]);
    assert_eq!((out.result, asked), (0, vec![Read::Repairable]));
    // the location goal's test for the others
    let (out, asked, _) = at(T_UNIT_FACING_NOT_REQUIRED, base, &[(Read::Base, 1)]);
    assert_eq!((out.result, asked), (1, vec![Read::Base]));
}

#[test]
fn a_shot_that_hits_a_unit_attacks_it() {
    let base = rec(CombatGoal::Projectile, T_PROJECTILE_HIT_UNIT);
    let found = (Read::ImpactUnit, 1);
    let (out, asked, _) = run(base, &[found, (Read::Targetable, 1)]);
    assert_eq!(out, EeCombatConditionOut { result: 1, action: EE_COMBAT_CONDITION_ATTACK_IMPACT_UNIT });
    assert_eq!(asked, vec![Read::ImpactUnit, Read::Targetable]);
    // a unit its class may not target: a hit without an attack
    assert_eq!(run(base, &[found]).0, EeCombatConditionOut { result: 1, action: EE_COMBAT_CONDITION_NONE });
    assert_eq!(run(base, &[]).0, EeCombatConditionOut::default());
    // the missile attacks anything it hits, and with nothing hit ends when its lifetime flag is 0
    let missile = EeCombatConditionIn { kind: CombatGoal::Missile as i32, ..base };
    let (out, asked, _) = run(missile, &[found]);
    assert_eq!(out, EeCombatConditionOut { result: 1, action: EE_COMBAT_CONDITION_ATTACK_IMPACT_UNIT });
    assert_eq!(asked, vec![Read::ImpactUnit]);
    assert_eq!(run(missile, &[]).0.result, 1);
    assert_eq!(run(EeCombatConditionIn { cloaked: 1, ..missile }, &[]).0.result, 0);
}

#[test]
fn the_shots_other_triggers() {
    for kind in [CombatGoal::Projectile, CombatGoal::Missile] {
        let base = rec(kind, 0);
        let at = |event, r: EeCombatConditionIn, a: &[(Read, u32)]| run(EeCombatConditionIn { event, ..r }, a);
        for event in [T_DYING_ANIMATION_FINISHED, T_RESOURCES_ROTTED_AWAY, T_UNIT_ROTTED_AWAY] {
            let attacking = EeCombatConditionIn { goal_kind: GOAL_ATTACK_UNIT, ..base };
            let (out, asked, _) = at(event, attacking, &[]);
            assert_eq!((out.result, asked.len()), (1, 0));
            assert_eq!(at(event, base, &[(Read::Base, 5)]).0.result, 1, "the base test's long as a flag");
            assert_eq!(at(event, base, &[]).0.result, 0);
        }
        assert_eq!(at(T_PROJECTILE_HIT_GROUND, base, &[(Read::GroundImpact, 1)]).0.result, 1);
        assert_eq!(at(T_PROJECTILE_HIT_WATER, base, &[]).1, vec![Read::WaterImpact]);
        assert_eq!(at(T_NEW_TARGET_SELECTED, base, &[]).0.result, 1);
        // a target no longer valid: dead, or put into a container; only under an attack-unit goal
        let goal = target(EeCombatConditionIn { goal_kind: GOAL_ATTACK_UNIT, ..base });
        assert_eq!(at(T_UNIT_TARGET_NO_LONGER_VALID, goal, &[]).0.result, 0);
        assert_eq!(at(T_UNIT_TARGET_NO_LONGER_VALID, EeCombatConditionIn { target_hp: 0, ..goal }, &[]).0.result, 1);
        assert_eq!(
            at(T_UNIT_TARGET_NO_LONGER_VALID, EeCombatConditionIn { target_container: 1, ..goal }, &[]).0.result,
            1
        );
        let other = EeCombatConditionIn { goal_kind: 3, target_hp: 0, ..goal };
        assert_eq!(at(T_UNIT_TARGET_NO_LONGER_VALID, other, &[]).0.result, 0);
        // the base class's long, returned as it is
        let (out, asked, _) = at(4242, base, &[(Read::Base, 7)]);
        assert_eq!((out.result, asked), (7, vec![Read::Base]));
    }
    // the flight time: the projectile's own test, the missile's goes to the base class
    let p = EeCombatConditionIn {
        event: T_FLIGHT_TIME_ALARM,
        flight_time: 3,
        flight_time_max: 3,
        ..rec(CombatGoal::Projectile, 0)
    };
    assert_eq!(run(p, &[]).0.result, 1);
    assert_eq!(run(EeCombatConditionIn { flight_time: 2, ..p }, &[]).0.result, 0);
    let (out, asked, _) = run(EeCombatConditionIn { kind: CombatGoal::Missile as i32, ..p }, &[(Read::Base, 0)]);
    assert_eq!((out.result, asked), (0, vec![Read::Base]));
    // space: nothing for the missile, the base class for the projectile
    let s = rec(CombatGoal::Missile, T_UNIT_HIT_SPACE);
    assert!(run(s, &[]).1.is_empty());
    assert_eq!(run(EeCombatConditionIn { kind: CombatGoal::Projectile as i32, ..s }, &[]).1, vec![Read::Base]);
}

#[test]
fn the_torpedo_ignores_water_and_hands_the_rest_to_the_missile() {
    let base = rec(CombatGoal::Torpedo, 0);
    let (out, asked, _) = run(EeCombatConditionIn { event: T_PROJECTILE_HIT_WATER, ..base }, &[]);
    assert_eq!((out.result, asked.len()), (0, 0));
    assert_eq!(
        run(EeCombatConditionIn { event: T_PROJECTILE_HIT_GROUND, ..base }, &[(Read::GroundImpact, 1)]).0.result,
        1
    );
    let (out, asked, _) = run(EeCombatConditionIn { event: T_PROJECTILE_HIT_UNIT, ..base }, &[(Read::Base, 1)]);
    assert_eq!((out, asked), (EeCombatConditionOut { result: 1, action: 0 }, vec![Read::Base]));
}

#[test]
fn the_read_log_keeps_the_first_four_and_counts_them_all() {
    let mut r = rec(CombatGoal::AttackUnit, 0);
    let mut host = Answers::default();
    let mut reads = Reads { rec: &mut r, host: &mut host };
    for tag in [Read::LineOfSight, Read::InRangeToHit, Read::InReach, Read::Seen, Read::FacesArch, Read::Faces] {
        reads.record(tag, 0);
    }
    assert_eq!(r.reads, 6);
    assert_eq!(r.log.map(|e| e.code), [1, 2, 3, 4]);
    let mut full = EeCombatConditionIn { reads: 4, ..rec(CombatGoal::AttackUnit, 0) };
    let mut host = Answers::default();
    Reads { rec: &mut full, host: &mut host }.record(Read::FacesArch, 1);
    assert_eq!((full.reads, full.log), (5, [EeCombatRead::default(); 4]));
}

// ---- the steps

/// Answers per operation; the operations issued with their arguments.
#[derive(Default)]
struct World {
    answers: Vec<(Step, i32)>,
    issued: Vec<(Step, i32)>,
}

impl Actions for World {
    fn physics_action(&mut self, arg: i32) {
        self.answer(Step::PhysicsAction, arg);
    }
    fn faces(&mut self) -> bool {
        self.answer(Step::Faces, 0) != 0
    }
    fn animation(&mut self) -> i32 {
        self.answer(Step::Animation, 0)
    }
    fn set_animation(&mut self, arg: i32) {
        self.answer(Step::SetAnimation, arg);
    }
    fn drop_path(&mut self) {
        self.answer(Step::DropPath, 0);
    }
    fn retarget_gate(&mut self) {
        self.answer(Step::RetargetGate, 0);
    }
    fn shot_frames(&mut self, source: ShotSource) -> (i32, i32) {
        let set = match source {
            ShotSource::Unit => self.answer(Step::AttackFrameSet, 0),
            ShotSource::Ground { over_walls: true } if self.answer(Step::FiringHigh, 0) != 0 => HIGH_FIRING_ANIMATION,
            ShotSource::Ground { .. } => 0,
        };
        (set, self.answer(Step::SoundFrame, set))
    }
    fn frame(&mut self) -> i32 {
        self.answer(Step::Frame, 0)
    }
    fn fire_shot(&mut self) {
        self.answer(Step::FireShot, 0);
    }
    fn reload_timer(&mut self, arg: i32) {
        self.answer(Step::ReloadTimer, arg);
    }
    fn search_timer(&mut self, arg: i32) {
        self.answer(Step::SearchTimer, arg);
    }
    fn path_attempts(&mut self, arg: i32) {
        self.answer(Step::PathAttempts, arg);
    }
}
impl World {
    fn answer(&mut self, op: Step, arg: i32) -> i32 {
        self.issued.push((op, arg));
        self.answers.iter().find(|(o, _)| *o == op).map_or(0, |(_, v)| *v)
    }
}

fn plan(
    kind: CombatGoal,
    command: u32,
    fire_over_walls: i32,
    answers: &[(Step, i32)],
) -> (Vec<(Step, i32)>, EeCombatStepIn) {
    let mut r = EeCombatStepIn { kind: kind as i32, command, reload_time: 1500, fire_over_walls, ..Default::default() };
    let mut world = World { answers: answers.to_vec(), issued: Vec::new() };
    step(kind, &mut r, &mut world);
    let logged: Vec<_> = r.log[..r.count as usize].iter().map(|o| (o.op, o.arg)).collect();
    assert_eq!(logged, world.issued.iter().map(|&(o, arg)| (o as i32, arg)).collect::<Vec<_>>());
    (world.issued, r)
}

#[test]
fn the_attack_step_fires_on_the_sets_sound_frame_else_draws_a_reload_timer() {
    let frames = [(Step::AttackFrameSet, 3), (Step::SoundFrame, 7), (Step::Frame, 7)];
    let (issued, r) = plan(CombatGoal::AttackUnit, A_ATTACK_ENEMY_UNIT, 0, &frames);
    assert_eq!(
        issued,
        vec![
            (Step::PhysicsAction, 1),
            (Step::AttackFrameSet, 0),
            (Step::SoundFrame, 3),
            (Step::SetAnimation, 3),
            (Step::Frame, 0),
            (Step::FireShot, 0),
            (Step::SearchTimer, 0),
            (Step::DropPath, 0),
            (Step::PathAttempts, 0),
        ]
    );
    // reads keep their answers, actions 0
    assert_eq!(r.log[1].value, 3);
    assert_eq!(r.log[2].value, 7);
    assert_eq!(r.log[5].value, 0);
    let (issued, _) = plan(CombatGoal::AttackUnit, A_ATTACK_ENEMY_UNIT, 0, &frames[..2]);
    assert_eq!(issued[5], (Step::ReloadTimer, 1500));
}

#[test]
fn the_facing_steps_turn_until_they_face() {
    let turning = [
        (Step::PhysicsAction, 1),
        (Step::Faces, 0),
        (Step::Animation, 0),
        (Step::SetAnimation, TURNING_ANIMATION),
        (Step::DropPath, 0),
    ];
    for (kind, command) in [(CombatGoal::AttackUnit, A_FACE_ENEMY_UNIT), (CombatGoal::Heal, A_TURN_TO_FACE_HEALEE)] {
        assert_eq!(plan(kind, command, 0, &[]).0, turning);
        // already turning: no new animation; facing: no animation read
        let (issued, _) = plan(kind, command, 0, &[(Step::Animation, TURNING_ANIMATION)]);
        assert_eq!(issued, [turning[0], turning[1], turning[2], turning[4]]);
        let (issued, _) = plan(kind, command, 0, &[(Step::Faces, 1)]);
        assert_eq!(issued, [turning[0], turning[1], turning[4]]);
    }
    assert!(plan(CombatGoal::Heal, A_FACE_ENEMY_UNIT, 0, &[]).0.is_empty());
    assert_eq!(plan(CombatGoal::AttackUnit, A_CHANGE_TARGET_FOR_SPECIAL_ENEMY, 0, &[]).0, [(Step::RetargetGate, 0)]);
    assert!(plan(CombatGoal::AttackUnit, A_ATTACK_LOCATION, 0, &[]).0.is_empty());
}

#[test]
fn the_attack_ground_step_fires_high_over_walls() {
    let (issued, _) = plan(CombatGoal::AttackGround, A_FACE_LOCATION, 0, &[]);
    assert_eq!(issued, [(Step::PhysicsAction, 1), (Step::DropPath, 0)]);
    // no firing-high read for a unit that cannot fire over walls: set 0
    let (issued, _) = plan(CombatGoal::AttackGround, A_ATTACK_LOCATION, 0, &[(Step::FiringHigh, 1)]);
    assert_eq!(issued[1], (Step::SoundFrame, 0));
    let (issued, _) = plan(CombatGoal::AttackGround, A_ATTACK_ENEMY_UNIT, 1, &[(Step::FiringHigh, 1)]);
    assert_eq!(
        &issued[..4],
        [
            (Step::PhysicsAction, 1),
            (Step::FiringHigh, 0),
            (Step::SoundFrame, HIGH_FIRING_ANIMATION),
            (Step::SetAnimation, HIGH_FIRING_ANIMATION),
        ]
    );
    // the sound frame 0 equals the frame 0: a shot
    assert!(issued.contains(&(Step::FireShot, 0)));
    let (issued, _) = plan(CombatGoal::AttackGround, A_ATTACK_LOCATION, 1, &[]);
    assert_eq!(issued[2], (Step::SoundFrame, 0));
}

#[test]
fn the_step_log_keeps_the_first_twelve_and_counts_them_all() {
    let mut r = EeCombatStepIn::default();
    let mut world = World::default();
    let mut p = Plan { rec: &mut r, host: &mut world };
    for op in 1..=14 {
        p.log(Step::SearchTimer, op * 10, 0);
    }
    assert_eq!(r.count, 14);
    assert_eq!(r.log[11], EeCombatStepOp { op: 12, arg: 120, value: 0 });
}

#[test]
fn captured_tags_and_signed_base_results_keep_their_wire_values() {
    let (out, _, trigger) = run(rec(CombatGoal::Torpedo, T_PROJECTILE_HIT_UNIT), &[(Read::Base, u32::MAX)]);
    assert_eq!(out.result, -1);
    assert_eq!(trigger.kind, 5);
    assert_eq!(trigger.log[0], EeCombatRead { code: 14, value: u32::MAX });
    let (_, _, shot) = run(rec(CombatGoal::Projectile, T_PROJECTILE_HIT_UNIT), &[(Read::ImpactUnit, 1)]);
    assert_eq!((shot.kind, shot.reads), (3, 2));
    assert_eq!(shot.log[..2], [EeCombatRead { code: 19, value: 1 }, EeCombatRead { code: 20, value: 0 }]);
    let (_, step) = plan(CombatGoal::AttackUnit, A_ATTACK_ENEMY_UNIT, 0, &[(Step::SoundFrame, 4)]);
    assert_eq!(step.kind, 0);
    assert_eq!(step.log[..9].iter().map(|entry| entry.op).collect::<Vec<_>>(), [1, 7, 8, 4, 9, 11, 12, 5, 13]);
}
