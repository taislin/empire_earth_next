use super::*;
use crate::combat::goal_objects::test_file::Field;
use crate::combat::goal_objects::test_file::File;
use crate::combat::goals::CombatGoal;
use crate::units::goal_obj::GoalFile;

use crate::combat::goal_dispatch::body;
use crate::units::rust_goal::GoalAction;
use std::collections::BTreeMap;

#[derive(Debug, PartialEq)]
enum Event {
    Read,
    Reference,
    Dereference,
    Release,
    Tell(u64, [u32; 3]),
    Heal,
    CanHeal,
}

/// A mock world: units by handle (location, id, references, complex unit, hit points), the file, every operation.
#[derive(Default)]
struct World {
    capture: Option<(usize, u64, u64, GoalCapture)>,
    step: Option<(CombatGoal, u64, u64, u64)>,
    condition: Option<(CombatGoal, u64, u32, u64, u64)>,
    next_goal: u64,
    allocated: Option<(u8, bool)>,
    records: Option<Box<crate::World>>,
    units: BTreeMap<u64, Unit>,
    found: BTreeMap<u32, u64>,
    file: File<7>,
    log: Vec<Event>,
    can_heal: bool,
    env: (bool, i32),
}

#[derive(Clone, Default)]
struct Unit {
    location: [f32; 3],
    id: u32,
    refs: i32,
    released: i32,
    complex: u64,
    hp: i32,
}

impl World {
    fn new_goal(&mut self) -> u64 {
        let handle = 0x7_0000 + self.next_goal;
        self.next_goal += 0x10;
        handle
    }

    fn unit(&mut self, h: u64) -> &mut Unit {
        self.units.entry(h).or_default()
    }
}

impl GoalHost for World {
    fn file(&mut self) -> impl GoalFile + '_ {
        &mut self.file
    }
    fn capture(&mut self, unit: u64, target: u64, sample: GoalCapture) {
        self.capture = Some((self.log.len(), unit, target, sample));
    }
    fn step(&mut self, kind: CombatGoal, unit: u64, goal: u64, target: u64) {
        self.step = Some((kind, unit, goal, target));
    }
    fn evaluate(&mut self, kind: CombatGoal, unit: u64, event: u32, target: u64, goal: u64) -> i32 {
        self.condition = Some((kind, unit, event, target, goal));
        1
    }

    fn records_world(&self) -> Option<&crate::World> {
        self.records.as_deref()
    }
    fn allocate_goal(&mut self, kind: u8, arg: bool) -> u64 {
        self.allocated = Some((kind, arg));
        0x5_0000 + u64::from(kind)
    }
    fn location(&mut self, u: u64) -> [u32; 3] {
        self.log.push(Event::Read);
        self.unit(u).location.map(f32::to_bits)
    }
    fn reference(&mut self, u: u64) {
        self.log.push(Event::Reference);
        self.unit(u).refs += 1;
    }
    fn dereference(&mut self, u: u64) {
        self.log.push(Event::Dereference);
        self.unit(u).refs -= 1;
    }
    fn release_heal_effect(&mut self, u: u64) {
        self.log.push(Event::Release);
        self.unit(u).released += 1;
    }
    fn unit_id(&mut self, u: u64) -> u32 {
        self.log.push(Event::Read);
        self.unit(u).id
    }
    fn text_id(&mut self, u: u64) -> u32 {
        self.unit_id(u)
    }
    fn complex(&mut self, u: u64) -> u64 {
        self.log.push(Event::Read);
        self.unit(u).complex
    }
    fn find_unit(&mut self, id: u32, _: bool) -> u64 {
        self.log.push(Event::Read);
        self.found.get(&id).copied().unwrap_or(0)
    }
    fn set_hit_points(&mut self, u: u64, hp: i32) {
        self.log.push(Event::Heal);
        self.unit(u).hp = hp;
    }
    fn can_heal(&mut self, _: u64, _: u64) -> bool {
        self.log.push(Event::CanHeal);
        self.can_heal
    }
    fn heal_environment(&mut self) -> (bool, i32) {
        self.log.push(Event::Read);
        self.env
    }
    fn text_health(&mut self, u: u64) -> i32 {
        self.log.push(Event::Read);
        self.unit(u).hp
    }
    fn text_tile(&mut self, _: u64) -> (i32, i32) {
        self.log.push(Event::Read);
        (12, 34)
    }
    fn max_hit_points(&mut self, _: u64) -> i32 {
        self.log.push(Event::Read);
        200
    }
    fn tell_group(&mut self, u: u64, point: [u32; 3]) {
        self.log.push(Event::Tell(u, point));
    }
    fn class_name(&mut self, _unit: u64) -> String {
        "Medic".to_owned()
    }
}

fn bits(p: [f32; 3]) -> [u32; 3] {
    [p[0].to_bits(), p[1].to_bits(), p[2].to_bits()]
}

fn world() -> World {
    let mut w = World::default();
    *w.unit(0x100) = Unit { location: [3.5, -1.25, 2.0], id: 0x0200_0041, hp: 50, ..Default::default() };
    *w.unit(0x200) = Unit { location: [7.0, 8.0, 0.0], id: 0x0200_0042, hp: 90, ..Default::default() };
    w
}

#[test]
fn the_goal_is_made_at_its_targets_position_and_holds_it() {
    let mut w = world();
    let goal = w.new_goal();
    create(&mut w, goal, 0x100);
    assert_eq!(heal_of(goal), EeCombatHealGoal { location: bits([3.5, -1.25, 2.0]), target: 0x100, elapsed: 0 });
    assert_eq!(w.unit(0x100).refs, 1);
    // the load's goal: nothing
    let empty = w.new_goal();
    create_empty(empty);
    assert_eq!(heal_of(empty), EeCombatHealGoal::default());
    // a new target: the reference moved, the clock restarted, the location kept
    put(goal, EeCombatHealGoal { elapsed: 300, ..heal_of(goal) });
    replace_unit(&mut w, goal, 0x999, 0x200);
    assert_eq!(heal_of(goal).target, 0x100, "another unit replaced: nothing");
    replace_unit(&mut w, goal, 0x100, 0x200);
    let x = heal_of(goal);
    assert_eq!((x.target, x.elapsed, x.location), (0x200, 0, bits([3.5, -1.25, 2.0])));
    assert_eq!((w.unit(0x100).refs, w.unit(0x200).refs), (0, 1));
    // the destructor ends the target's heal effect and lets it go
    destroy(&mut w, goal);
    assert_eq!((w.unit(0x200).refs, w.unit(0x200).released), (0, 1));
    destroy(&mut w, empty);
    assert_eq!(w.log.iter().filter(|o| **o == Event::Release).count(), 1);
    crate::combat::goal_objects::goal_drop(goal);
    crate::combat::goal_objects::goal_drop(empty);
}

#[test]
fn the_checksum_and_the_location() {
    let mut w = world();
    let goal = w.new_goal();
    create(&mut w, goal, 0x100);
    put(goal, EeCombatHealGoal { elapsed: 0x7fff_ffff, ..heal_of(goal) });
    // the id plus the elapsed time, wrapping as the original's long sum
    assert_eq!(checksum(&mut w, goal), 0x0200_0041i32.wrapping_add(0x7fff_ffff));
    // the goal location is where the target is now; the destination tells the group
    w.unit(0x100).location = [9.0, 9.5, 1.0];
    assert_eq!(location(&mut w, goal, [1, 2, 3]), bits([9.0, 9.5, 1.0]));
    assert_eq!(destination(&mut w, goal, 0x300, [1, 2, 3]), bits([9.0, 9.5, 1.0]));
    let told = w.log.last().unwrap();
    assert_eq!(told, &Event::Tell(0x300, bits([9.0, 9.5, 1.0])));
    // without a target: 0, and the point as it was
    let empty = w.new_goal();
    create_empty(empty);
    assert_eq!(checksum(&mut w, empty), 0);
    assert_eq!(location(&mut w, empty, [1, 2, 3]), [1, 2, 3]);
    crate::combat::goal_objects::goal_drop(goal);
    crate::combat::goal_objects::goal_drop(empty);
}

#[test]
fn save_and_load_write_no_base_goal_and_load_the_saved_id() {
    let mut w = world();
    let goal = w.new_goal();
    create(&mut w, goal, 0x100);
    put(goal, EeCombatHealGoal { elapsed: 640, ..heal_of(goal) });
    assert_eq!(save(&mut w, goal), 0);
    assert_eq!(w.file.fields, [Field::Bool(true), Field::U32(0x0200_0041), Field::U32(640)]);
    let loaded = w.new_goal();
    create_empty(loaded);
    assert_eq!(load(&mut w, loaded), 0);
    // the id in the target's place, the location not saved (0, 0, 0 as the load's goal had)
    assert_eq!(heal_of(loaded), EeCombatHealGoal { location: [0; 3], target: 0x0200_0041, elapsed: 640 });
    // a goal without a target writes the flag only
    let empty = w.new_goal();
    create_empty(empty);
    let mut v = World::default();
    assert_eq!(save(&mut v, empty), 0);
    assert_eq!(v.file.fields, [Field::Bool(false)]);
    assert_eq!(load(&mut v, empty), 0);
    assert_eq!(heal_of(empty), EeCombatHealGoal::default());
    // a failed read of the elapsed time keeps the id read before it
    w.file.read_at = 0;
    w.file.fail_at = Some(2);
    let failed = w.new_goal();
    create_empty(failed);
    assert_eq!(load(&mut w, failed), 7);
    assert_eq!((heal_of(failed).target, heal_of(failed).elapsed), (0x0200_0041, 0));
    // a failed id read keeps no target
    w.file.read_at = 0;
    w.file.fail_at = Some(1);
    let failed2 = w.new_goal();
    create_empty(failed2);
    assert_eq!(load(&mut w, failed2), 7);
    assert_eq!(heal_of(failed2).target, 0);
    for k in [goal, loaded, empty, failed, failed2] {
        crate::combat::goal_objects::goal_drop(k);
    }
}

#[test]
fn repair_finds_the_complex_unit_or_answers_three() {
    let mut w = world();
    w.found.insert(0x41, 0x500);
    w.unit(0x500).complex = 0x100;
    w.found.insert(0x43, 0x600);
    let goal = w.new_goal();
    put(goal, EeCombatHealGoal { target: 0x41, elapsed: 5, ..Default::default() });
    assert_eq!(repair(&mut w, goal), 0);
    assert_eq!((heal_of(goal).target, w.unit(0x100).refs), (0x100, 1));
    // the unit gone: 3, no target
    put(goal, EeCombatHealGoal { target: 0x42, ..Default::default() });
    assert_eq!(repair(&mut w, goal), 3);
    assert_eq!(heal_of(goal).target, 0);
    // a unit without a complex unit: 3, no target
    put(goal, EeCombatHealGoal { target: 0x43, ..Default::default() });
    assert_eq!(repair(&mut w, goal), 3);
    assert_eq!(heal_of(goal).target, 0);
    // no target: nothing looked up
    let before = w.log.len();
    assert_eq!(repair(&mut w, goal), 0);
    assert_eq!(w.log.len(), before);
    crate::combat::goal_objects::goal_drop(goal);
}

#[test]
fn the_work_heals_each_full_second_over_the_stores_reads() {
    use crate::combat::store::{EeCombatStoredStats, EeCombatStoredUnit};
    let mut records = Box::<crate::World>::default();
    let (healer, target) = (0x7_1100u64, 0x7_1200u64);
    records.combat_records.put_unit(EeCombatStoredUnit {
        object: healer,
        player: 0x9,
        command: 16001,
        stats: 0x7_1300,
        ..Default::default()
    });
    records.combat_records.put_unit(EeCombatStoredUnit {
        object: target,
        player: 0x9,
        hit_points: 150,
        stats: 0x7_1400,
        ..Default::default()
    });
    records.combat_records.put_stats(0x7_1300, EeCombatStoredStats { healing_points: 30, ..Default::default() });
    records.combat_records.put_stats(0x7_1400, EeCombatStoredStats { max_hit_points: 170, ..Default::default() });
    let mut w = World { env: (false, 400), records: Some(records), ..Default::default() };
    let goal = w.new_goal();
    put(goal, EeCombatHealGoal { target, elapsed: 700, ..Default::default() });
    work(&mut w, goal, healer);
    // 700 + 400 past a second: 100 left, the target healed to its maximum
    assert_eq!(heal_of(goal).elapsed, 100);
    assert_eq!(w.unit(target).hp, 170);
    assert_eq!(w.capture, Some((w.log.len(), healer, target, GoalCapture::HealWork { elapsed: 100 })));
    // not yet a second: the clock only
    w.unit(target).hp = 0;
    work(&mut w, goal, healer);
    assert_eq!((heal_of(goal).elapsed, w.unit(target).hp), (500, 0));
    // in a cinematic: nothing, the capture still made
    w.env = (true, 400);
    work(&mut w, goal, healer);
    assert_eq!(heal_of(goal).elapsed, 500);
    assert_eq!(w.capture, Some((w.log.len(), healer, target, GoalCapture::HealWork { elapsed: 500 })));
    crate::combat::goal_objects::goal_drop(goal);
}

fn run(op: GoalAction, goal: u64, a: u64, b: u64, w: &mut World, point: &mut [f32; 3]) -> (i64, String) {
    let mut text = String::new();
    let r = body(op, GOAL_HEAL_UNIT, goal, a, b, point, w, &mut |t: &str| text.push_str(t));
    (r, text)
}

#[test]
fn the_heal_goal_through_the_dispatch() {
    let mut w = world();
    let goal = w.new_goal();
    let mut p = [0.0f32; 3];
    run(GoalAction::NewHeal, goal, 0x100, 0, &mut w, &mut p);
    assert_eq!(heal_of(goal).target, 0x100);
    put(goal, EeCombatHealGoal { elapsed: 250, ..heal_of(goal) });
    // the inherited debug line (the location goal's, the auto-waypoint flag false) and the texts
    assert_eq!(run(GoalAction::DebugLine, goal, 0, 0, &mut w, &mut p).1, "loc 3.50,-1.25,2.00: auto(0)");
    assert_eq!(
        run(GoalAction::Dump, goal, 0, 0, &mut w, &mut p).1,
        "OUT OF SYNCH DUMP:  EEUGHealUnit - Healee unit id is #02000041\n\
         OUT OF SYNCH DUMP:  EEUGHealUnit - Elasped Time in Milliseconds 250\n"
    );
    assert_eq!(
        run(GoalAction::DebugText, goal, 0, 0, &mut w, &mut p).1,
        "Heal\nTarget Unit: Medic at (12,34)\nTarget Health: 50/200 (25.00%)\n"
    );
    assert_eq!(run(GoalAction::Checksum, goal, 0, 0, &mut w, &mut p).0, 0x0200_0041 + 250);
    assert_eq!(run(GoalAction::StartAction, goal, 0, 0, &mut w, &mut p).0, 16002);
    assert_eq!(run(GoalAction::MaxPathAttempts, goal, 0, 0, &mut w, &mut p).0, 3);
    // Start does nothing
    let before = w.log.len();
    run(GoalAction::Start, goal, 0x300, 0, &mut w, &mut p);
    assert_eq!(w.log.len(), before);
    // the location and destination are the target's position
    run(GoalAction::Location, goal, 0, 0, &mut w, &mut p);
    assert_eq!(p, [3.5, -1.25, 2.0]);
    let mut q = [0.0f32; 3];
    run(GoalAction::Destination, goal, 0x300, 0, &mut w, &mut q);
    assert_eq!(q, p);
    // the step and the trigger test preserve the heal kind (2), the target and the goal
    run(GoalAction::Step, goal, 0x300, 0, &mut w, &mut p);
    assert_eq!(w.step, Some((CombatGoal::Heal, 0x300, goal, 0x100)));
    run(GoalAction::Evaluate, goal, 0x300, 9015, &mut w, &mut p);
    assert_eq!(w.condition, Some((CombatGoal::Heal, 0x300, 9015, 0x100, goal)));
    // Suits: EECanHeal on the target, CBGO with the heal kind
    w.can_heal = true;
    assert_eq!(run(GoalAction::Suits, goal, 0x300, 0, &mut w, &mut p).0, 1);
    assert_eq!(
        w.capture,
        Some((w.log.len(), 0x300, 0x100, GoalCapture::Suits { kind: GOAL_HEAL_UNIT, result: true, point: [0; 3] }))
    );
    // the clone: a new goal of the kind for the same target at its position now
    w.unit(0x100).location = [1.0, 2.0, 3.0];
    let copy = run(GoalAction::Clone, goal, 0, 1, &mut w, &mut p).0 as u64;
    assert_eq!(w.allocated, Some((15, true)));
    assert_eq!(heal_of(copy), EeCombatHealGoal { location: bits([1.0, 2.0, 3.0]), target: 0x100, elapsed: 0 });
    assert_eq!(w.unit(0x100).refs, 2);
    // replace and save through the dispatch
    run(GoalAction::ReplaceUnit, copy, 0x100, 0x200, &mut w, &mut p);
    assert_eq!(heal_of(copy).target, 0x200);
    assert_eq!(run(GoalAction::Save, copy, 0, 0, &mut w, &mut p).0, 0);
    assert_eq!(w.file.fields[1], Field::U32(0x0200_0042));
    // work goes to the body (no store records: the target's command is none, nothing healed)
    run(GoalAction::Work, copy, 0x300, 0, &mut w, &mut p);
    assert_eq!(w.capture, Some((w.log.len(), 0x300, 0x200, GoalCapture::HealWork { elapsed: heal_of(copy).elapsed })));
    put(copy, EeCombatHealGoal { target: 0x77, ..heal_of(copy) });
    assert_eq!(run(GoalAction::Repair, copy, 0, 0, &mut w, &mut p).0, 3);
    // the destructor: the effect released, the record gone
    run(GoalAction::Destroy, goal, 0, 0, &mut w, &mut p);
    run(GoalAction::Destroy, copy, 0, 0, &mut w, &mut p);
    assert_eq!(w.unit(0x100).released, 1);
    assert_eq!((has_heal_state(goal), has_heal_state(copy)), (false, false));
}

#[test]
fn a_debug_text_without_a_target_and_the_load_kind() {
    let mut w = World::default();
    let goal = w.new_goal();
    let mut p = [0.0f32; 3];
    body(GoalAction::HealNewEmpty, GOAL_HEAL_UNIT, goal, 0x100, 0, &mut p, &mut w, &mut |_| {});
    assert_eq!(heal_of(goal), EeCombatHealGoal::default());
    assert_eq!(run(GoalAction::DebugText, goal, 0, 0, &mut w, &mut p).1, "Heal\n");
    assert_eq!(
        run(GoalAction::Dump, goal, 0, 0, &mut w, &mut p).1,
        "OUT OF SYNCH DUMP:  EEUGHealUnit - Healee unit id is #ffffffff\n\
         OUT OF SYNCH DUMP:  EEUGHealUnit - Elasped Time in Milliseconds 0\n"
    );
    assert_eq!(run(GoalAction::DebugLine, goal, 0, 0, &mut w, &mut p).1, "loc 0.00,0.00,0.00: auto(0)");
    // the carrier landing's SetLocation
    ee_combat_heal_set_location(goal, 1.0f32.to_bits(), 0, 0);
    assert_eq!(run(GoalAction::DebugLine, goal, 0, 0, &mut w, &mut p).1, "loc 1.00,0.00,0.00: auto(0)");
    let mut out = EeCombatHealGoal::default();
    ee_combat_heal_get(goal, &mut out);
    assert_eq!(out.location[0], 1.0f32.to_bits());
    crate::combat::goal_objects::goal_drop(goal);
}
