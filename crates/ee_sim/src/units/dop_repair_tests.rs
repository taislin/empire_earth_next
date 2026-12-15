use super::*;

const OLD: Version = Version { major: 0, minor: 0xd0 };
const NEW: Version = Version { major: 1, minor: 0 };

#[test]
fn classless_units_forget_links_orders_and_pending_cargo_but_keep_held_slots() {
    let mut w = crate::World::new();
    let (id, _) = w.units_mut().insert(Box::new(Unit::new(true)), false);
    let mut u = Unit::new(true);
    u.complex.mOwner = Some(id);
    u.complex.mMine = Some(id);
    u.complex.mHeldUnits = vec![Some(id), None, Some(id)];
    u.complex.mCurrentResearch = 11;
    u.complex.mBuildQueue.push(EeUnitsProductionEntry::default());
    u.pending_load_refs_mut().cargo.push(77);
    assert!(carries(&u, id, 77));
    assert!(!carries(&u, id, 88));
    UnitEdit::RestoreCargo(vec![Some(id)]).apply(&mut u);
    assert!(carries(&u, id, 88));
    UnitEdit::EraseHeld(1).apply(&mut u);
    assert_eq!(u.complex.mHeldUnits, [Some(id), Some(id)]);
    UnitEdit::ClearClassless.apply(&mut u);
    assert_eq!(u.complex.mHeldUnits, [None, None]);
    assert_eq!(u.complex.mCurrentResearch, TECH_NONE);
    assert!(u.complex.mOwner.is_none() && u.complex.mMine.is_none());
    assert!(u.complex.mBuildQueue.is_empty());
    assert!(!carries(&u, id, 77));
}

#[test]
fn turret_storage_follows_the_model_preserving_only_serialized_angles() {
    let mut u = Unit::new(true);
    u.complex.mNumTurretAngles = 1;
    u.complex.mTurretAngles = vec![1., 2.];
    UnitEdit::ResizeTurrets(3).apply(&mut u);
    assert_eq!(u.complex.mTurretAngles, [1., 0., 0.]);
    assert_eq!(u.complex.mNumTurretAngles, 1);
    u.complex.mNumTurretAngles = 3;
    UnitEdit::ResizeTurrets(1).apply(&mut u);
    assert_eq!(u.complex.mTurretAngles, [1.]);
}

#[test]
fn old_saves_drop_harass_and_prefer_class_behavior_to_default() {
    let id = BehaviorId::from_index;
    for index in [3, 4] {
        assert_eq!(behavior(OLD, index, None, None, id), id(5));
        assert_eq!(behavior(OLD, index, None, id(1), id), id(1));
        assert_eq!(behavior(NEW, index, None, id(1), id), id(index as usize));
    }
    assert_eq!(behavior(NEW, 99, id(7), id(1), id), id(7));
    assert_eq!(behavior(NEW, 99, id(8), id(1), id), id(1));
}

#[test]
fn repair_restores_live_built_wonders_and_starts_timers_only_for_old_saves() {
    let wonder = Some(NODE_KIND_WONDER);
    assert_eq!(wonder_timer(OLD, wonder, 1, true), Some(false));
    assert_eq!(wonder_timer(Version { major: 0, minor: 0xe2 }, wonder, 1, true), Some(true));
    assert_eq!(wonder_timer(NEW, wonder, 1, true), Some(true));
    assert_eq!(wonder_timer(NEW, wonder, 0, true), None);
    assert_eq!(wonder_timer(NEW, wonder, 1, false), None);
    assert_eq!(wonder_timer(NEW, None, 1, true), None);
}

#[test]
fn queue_keeps_flags_and_duplicates_across_nested_repairs() {
    let entry = |tech, flag| EeUnitsProductionEntry { mTechnology: tech, mFlag: flag };
    let queue = vec![entry(1, -1), entry(3, 3), entry(200000, 5), entry(-1, 6), entry(2, 7), entry(1, 9)];
    let mut checked = Vec::new();
    let queue = repair_build_queue(queue, |id| {
        checked.push(id);
        if id == 2 {
            let nested = repair_build_queue(vec![entry(2, 42), entry(1, 13)], |inner| inner == 2);
            assert_eq!(nested, [entry(2, 42)]);
        }
        matches!(id, 1 | 2)
    });
    assert_eq!(checked, [1, 3, -1, 2, 1]);
    assert_eq!(queue, [entry(1, -1), entry(2, 7), entry(1, 9)]);
}

#[derive(Default)]
struct Goals {
    queues: Vec<Vec<u64>>,
    append: Option<u64>,
    log: Vec<&'static str>,
}
impl GoalRepair for Goals {
    fn queues(&self) -> usize {
        self.queues.len()
    }
    fn goal(&self, q: usize, i: usize) -> Option<u64> {
        self.queues[q].get(i).copied()
    }
    fn kind(&self, g: u64) -> u8 {
        g as u8
    }
    fn repair(&mut self, g: u64) -> i32 {
        self.log.push("repair");
        if let Some(extra) = self.append.take() {
            self.queues[0].push(extra);
        }
        if g == Goal::kGoalPatrol as u64 {
            3
        } else {
            0
        }
    }
    fn restore_attacker(&mut self, _: u64) {
        self.log.push("restore")
    }
    fn repatrol(&mut self) {
        self.log.push("repatrol")
    }
    fn auto(&self, _: u64) -> bool {
        true
    }
    fn resume_build(&mut self, _: u64) {
        self.log.push("build")
    }
    fn clear(&mut self, q: usize) {
        self.log.push("clear");
        self.queues[q].clear()
    }
    fn idle_after_failure(&mut self) {
        assert_eq!((ACTION_IDLE, PHYSICS_ACTION_REPAIRED), (5000, 3));
        self.log.push("idle");
    }
}

#[test]
fn repair_reads_new_goals_after_callbacks_and_clears_only_failing_queues() {
    let build = Goal::kGoalBuildRepair as u64;
    let mut goals = Goals {
        queues: vec![vec![Goal::kGoalPatrol as u64], vec![build, Goal::kGoalLocation as u64]],
        append: Some(build),
        ..Default::default()
    };
    assert_eq!(repair_goals(&mut goals, OLD, true), (0, true));
    assert_eq!(goals.log, ["repair", "repatrol", "repair", "build", "clear", "idle", "repair", "repair"]);
    assert!(goals.queues[0].is_empty());
    assert_eq!(goals.queues[1].len(), 2);
}

#[test]
fn classless_repairs_do_not_idle_or_repatrol_and_only_restore_attackers_in_old_saves() {
    let mut goals =
        Goals { queues: vec![vec![Goal::kGoalAttackUnit as u64, Goal::kGoalPatrol as u64]], ..Default::default() };
    assert_eq!(repair_goals(&mut goals, OLD, false), (3, false));
    assert_eq!(goals.log, ["repair", "restore", "repair", "clear"]);
    goals.log.clear();
    goals.queues[0].push(Goal::kGoalAttackUnit as u64);
    assert_eq!(repair_goals(&mut goals, NEW, false), (0, false));
    assert_eq!(goals.log, ["repair"]);
}

#[test]
fn only_trailing_auto_waypoints_are_popped() {
    let mut auto = vec![true, false, true, true];
    trim_waypoints(auto.len(), || {
        if auto.last() != Some(&true) {
            return false;
        }
        auto.pop();
        true
    });
    assert_eq!(auto, [true, false]);
}
