use super::*;
use crate::combat::goal_objects::test_file::File;
use crate::combat::goals::CombatGoal;
use crate::units::goal_obj::GoalFile;
use crate::units::rust_goal::GoalAction;

/// A host that logs every operation and answers from a small table.
#[derive(Default)]
struct Log {
    file: File<3>,
    capture: Option<(usize, u64, u64, GoalCapture)>,
    step: Option<(CombatGoal, u64, u64, u64)>,
    condition: Option<(CombatGoal, u64, u32, u64, u64)>,
    projectile_reads: Vec<u64>,
    allocated: Option<(u8, bool)>,
    projectile: bool,
    attempts: i32,
    id: u32,
    hp: i32,
}

impl GoalHost for Log {
    fn file(&mut self) -> impl GoalFile + '_ {
        &mut self.file
    }
    fn capture(&mut self, unit: u64, target: u64, sample: GoalCapture) {
        self.capture = Some((self.projectile_reads.len(), unit, target, sample));
    }
    fn step(&mut self, kind: CombatGoal, unit: u64, goal: u64, target: u64) {
        self.step = Some((kind, unit, goal, target));
    }
    fn evaluate(&mut self, kind: CombatGoal, unit: u64, event: u32, target: u64, goal: u64) -> i32 {
        self.condition = Some((kind, unit, event, target, goal));
        1
    }

    fn allocate_goal(&mut self, kind: u8, arg: bool) -> u64 {
        self.allocated = Some((kind, arg));
        0x9002
    }
    fn has_projectile(&mut self, u: u64) -> bool {
        self.projectile_reads.push(u);
        self.projectile
    }
    fn path_attempts(&mut self, _: u64) -> i32 {
        self.attempts
    }
    fn text_id(&mut self, _: u64) -> u32 {
        self.id
    }
    fn text_health(&mut self, _: u64) -> i32 {
        self.hp
    }
}

fn run(op: GoalAction, kind: u8, goal: u64, a: u64, b: u64, h: &mut Log, point: &mut [f32; 3]) -> (i64, String) {
    let mut text = String::new();
    let r = body(op, kind, goal, a, b, point, h, &mut |t: &str| text.push_str(t));
    (r, text)
}

#[test]
fn the_ground_goal_through_the_dispatch() {
    let goal = 0x9001;
    let mut h = Log::default();
    let mut p = [1.5f32, -2.25, 0.0];
    run(GoalAction::NewGround, GOAL_ATTACK_GROUND, goal, 0, 0, &mut h, &mut p);
    let mut q = [0.0f32; 3];
    run(GoalAction::Location, GOAL_ATTACK_GROUND, goal, 0, 0, &mut h, &mut q);
    assert_eq!(q, p);
    let (_, line) = run(GoalAction::DebugLine, GOAL_ATTACK_GROUND, goal, 0, 0, &mut h, &mut q);
    assert_eq!(line, " attack grnd 1.50,-2.25:");
    let (_, dump) = run(GoalAction::Dump, GOAL_ATTACK_GROUND, goal, 0, 0, &mut h, &mut q);
    assert_eq!(dump, "OUT OF SYNCH DUMP:  Attack Ground Location(1.500000, -2.250000, 0.000000)\n");
    assert_eq!(run(GoalAction::StartAction, GOAL_ATTACK_GROUND, goal, 0, 0, &mut h, &mut q).0, 2013);
    assert_eq!(run(GoalAction::MaxPathAttempts, GOAL_ATTACK_GROUND, goal, 0, 0, &mut h, &mut q).0, 3);
    // Suits: the projectile class, CBGO with the target point
    h.projectile = true;
    assert_eq!(run(GoalAction::Suits, GOAL_ATTACK_GROUND, goal, 0x50, 0, &mut h, &mut q).0, 1);
    assert_eq!(
        h.capture,
        Some((1, 0x50, 0, GoalCapture::Suits { kind: GOAL_ATTACK_GROUND, result: true, point: bits_of(p) }))
    );
    // the clone: a new goal object of the kind with the base goal's flag, the same target

    assert_eq!(run(GoalAction::Clone, GOAL_ATTACK_GROUND, goal, 0, 1, &mut h, &mut q).0, 0x9002);
    assert_eq!(h.allocated, Some((GOAL_ATTACK_GROUND, true)));
    let mut r = [0.0f32; 3];
    run(GoalAction::Location, GOAL_ATTACK_GROUND, 0x9002, 0, 0, &mut h, &mut r);
    assert_eq!(r, p);
    run(GoalAction::Destroy, GOAL_ATTACK_GROUND, goal, 0, 0, &mut h, &mut q);
    run(GoalAction::Destroy, GOAL_ATTACK_GROUND, 0x9002, 0, 0, &mut h, &mut q);
    run(GoalAction::Location, GOAL_ATTACK_GROUND, goal, 0, 0, &mut h, &mut q);
    assert_eq!(q, [0.0; 3], "the record went");
}

#[test]
fn the_attack_goal_through_the_dispatch() {
    let goal = 0x9101;
    let mut h = Log::default();
    let mut p = [0.0f32; 3];
    body(GoalAction::AttackNewEmpty, GOAL_ATTACK_UNIT, goal, 0, 0, &mut p, &mut h, &mut |_| {});
    let mut x = attack_of(goal);
    x.sidestep = 4;
    x.target = 0x77;
    crate::combat::goal_attack::put(goal, x);
    // SetPathAttempts(0) clears the sidestep count; another value keeps it
    run(GoalAction::SetPathAttempts, GOAL_ATTACK_UNIT, goal, 5, 0, &mut h, &mut p);
    assert_eq!(attack_of(goal).sidestep, 4);
    run(GoalAction::SetPathAttempts, GOAL_ATTACK_UNIT, goal, 0, 0, &mut h, &mut p);
    assert_eq!(attack_of(goal).sidestep, 0);
    // the path attempts plus one
    h.attempts = 6;
    assert_eq!(run(GoalAction::MaxPathAttempts, GOAL_ATTACK_UNIT, goal, 0, 0, &mut h, &mut p).0, 7);
    // the owner
    run(GoalAction::SetOwner, GOAL_ATTACK_UNIT, goal, 0x66, 0, &mut h, &mut p);
    assert_eq!(attack_of(goal).attacker, 0x66);
    // the step and the trigger test preserve the kind, the target and the goal
    run(GoalAction::Step, GOAL_ATTACK_UNIT, goal, 0x66, 0, &mut h, &mut p);
    assert_eq!(h.step, Some((CombatGoal::AttackUnit, 0x66, goal, 0x77)));
    assert_eq!(run(GoalAction::Evaluate, GOAL_ATTACK_UNIT, goal, 0x66, 2013, &mut h, &mut p).0, 1);
    assert_eq!(h.condition, Some((CombatGoal::AttackUnit, 0x66, 2013, 0x77, goal)));
    // the debug line
    h.id = 0x0300_0042;
    h.hp = 25;
    assert_eq!(
        run(GoalAction::DebugLine, GOAL_ATTACK_UNIT, goal, 0, 0, &mut h, &mut p).1,
        "attack unit (uid 66, hp 25):"
    );
    crate::combat::goal_objects::goal_drop(goal);
}

#[test]
fn live_goal_diagnostics_preserve_unanswered_read_defaults() {
    let table = EeCombatGoalTable { context: Default::default(), op: |_| panic!("unexpected diagnostic service") };
    let mut host = TableHost(&table);
    assert_eq!(host.text_id(0x100), 0);
    assert_eq!(host.text_tile(0x100), (0, 0));
    assert_eq!(host.text_health(0x100), 0);
}
