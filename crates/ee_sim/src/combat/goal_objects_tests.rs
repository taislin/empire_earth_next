use super::*;
use crate::combat::goal_objects::test_file::Field;
use crate::combat::goal_objects::test_file::File;
use crate::units::goal_obj::GoalFile;

#[derive(Debug, PartialEq)]
enum Event {
    Reach(u64, [i32; 2]),
    Location(u64),
    Tell(u64, [u32; 3]),
}

/// A mock world: a reachable flag, the unit's location, a file of float bits; every operation logged.
#[derive(Default)]
struct Mock {
    reach: bool,
    location: [u32; 3],
    file: File<3>,
    log: Vec<Event>,
}

impl GoalHost for Mock {
    fn file(&mut self) -> impl GoalFile + '_ {
        &mut self.file
    }
    fn allocate_goal(&mut self, _kind: u8, _arg: bool) -> u64 {
        panic!("unexpected goal allocation")
    }
    fn can_reach(&mut self, u: u64, tile: [i32; 2]) -> bool {
        self.log.push(Event::Reach(u, tile));
        self.reach
    }
    fn location(&mut self, u: u64) -> [u32; 3] {
        self.log.push(Event::Location(u));
        self.location
    }
    fn tell_group(&mut self, u: u64, point: [u32; 3]) {
        self.log.push(Event::Tell(u, point));
    }
}

const GOAL: u64 = 0x5000;
const UNIT: u64 = 0x600;

#[test]
fn the_destination_is_the_unit_when_the_tile_is_reachable_else_the_target() {
    ground_create(GOAL, [10.75, -3.25, 1.5]);
    let mut h =
        Mock { reach: true, location: [1.0f32.to_bits(), 2.0f32.to_bits(), 0.5f32.to_bits()], ..Default::default() };
    let out = ground_destination(&mut h, GOAL, UNIT);
    assert_eq!(out, h.location);
    // UMFloor of the target's x and y: 10 and -4
    assert_eq!(h.log, [Event::Reach(UNIT, [10, -4]), Event::Location(UNIT), Event::Tell(UNIT, h.location)]);
    let mut h = Mock::default();
    let out = ground_destination(&mut h, GOAL, UNIT);
    assert_eq!(out, bits([10.75, -3.25, 1.5]));
    assert_eq!(h.log, [Event::Reach(UNIT, [10, -4]), Event::Tell(UNIT, out)]);
    goal_drop(GOAL);
}

#[test]
fn the_checksum_sums_the_raw_bits() {
    let goal = GOAL + 1;
    ground_create(goal, [-1.0, 2.0, 3.0]);
    let want = ((-1.0f32).to_bits() as i32).wrapping_add(2.0f32.to_bits() as i32).wrapping_add(3.0f32.to_bits() as i32);
    assert_eq!(ground_checksum(goal), want);
    goal_drop(goal);
    assert_eq!(ground_checksum(goal), 0, "no record: 0, 0, 0");
}

#[test]
fn save_and_load_round_trip_and_stop_at_the_first_error() {
    let goal = GOAL + 2;
    ground_create(goal, [4.0, 5.0, 6.0]);
    let mut h = Mock::default();
    assert_eq!(ground_save(&mut h, goal), 0);
    assert_eq!(h.file.fields, bits([4.0, 5.0, 6.0]).map(Field::Float));
    let other = GOAL + 3;
    ground_create(other, [0.0, 0.0, 0.0]);
    assert_eq!(ground_load(&mut h, other), 0);
    let mut t = [0.0f32; 3];
    ee_combat_ground_target(other, &mut t);
    assert_eq!(t, [4.0, 5.0, 6.0]);
    // a failed second write: one coordinate written, the error answered
    let mut h = Mock::default();
    h.file.fail_at = Some(1);
    assert_eq!(ground_save(&mut h, goal), 3);
    assert_eq!(h.file.fields.len(), 1);
    // a failed second read: the first coordinate read is kept, the rest as before
    let mut h = Mock::default();
    h.file.fields = bits([7.0, 8.0, 9.0]).map(Field::Float).to_vec();
    h.file.fail_at = Some(1);
    assert_eq!(ground_load(&mut h, other), 3);
    ee_combat_ground_target(other, &mut t);
    assert_eq!(t, [7.0, 5.0, 6.0]);
    h.file.closed = true;
    assert_eq!(ground_load(&mut h, other), 4);
    assert_eq!(ground_save(&mut h, goal), 4);
    assert_eq!(ground_target_bits(other), bits(t));
    goal_drop(goal);
    goal_drop(other);
}

#[test]
fn part_flags_follow_the_owning_world_and_reject_removed_links() {
    use crate::world::{Unit, UnitView};
    let mut w = crate::World::new();
    let (prev, _) = w.units_mut().insert(Box::new(Unit::new(true)), false);
    let (next, _) = w.units_mut().insert(Box::new(Unit::new(true)), false);
    let mut middle = Box::new(Unit::new(true));
    middle.rts.mObjectKind.mValue = crate::units::kinds::EE_OBJECT_COMPLEX_UNIT;
    middle.complex.mNextPart = Some(next);
    middle.complex.mPreviousPart = Some(prev);
    let (_, handle) = w.units_mut().insert(middle, false);
    let flags = |world: &crate::World| linked_parts(world, &UnitView::from_world_handle(world, handle).unwrap());
    assert_eq!(flags(&w), 3);
    w.units_mut().remove(next).unwrap();
    assert_eq!(flags(&w), 2);
    w.units_mut().remove(prev).unwrap();
    assert_eq!(flags(&w), 0);
}

#[test]
fn goal_records_preserve_float_bits_signed_tiles_and_heal_status() {
    use crate::combat::capture_fold::Batch;
    fn check(sample: GoalCapture, expected: Batch, words: &[u32]) {
        sample.emit([0x01020304, 8], -4, |batch, bytes| {
            assert_eq!(batch, expected);
            assert_eq!(bytes, words.iter().flat_map(|v| v.to_le_bytes()).collect::<Vec<_>>());
        });
    }
    let point = [0x7fc0_0102, 0x8000_0000, 12];
    check(
        GoalCapture::Destination { kind: 2, grouped: true, point, tile: [-7, i32::MIN] },
        Batch::GoalObjects,
        &[1, 2, 0x01020304, 8, 1, 0x7fc0_0102, 0x8000_0000, 12, 0xfffffff9, 0x80000000],
    );
    check(
        GoalCapture::Suits { kind: 3, result: false, point },
        Batch::GoalObjects,
        &[2, 3, 0x01020304, 8, 0, 0x7fc0_0102, 0x8000_0000, 12, 0, 0],
    );
    check(GoalCapture::HealWork { elapsed: 100 }, Batch::Shots, &[6, 0x01020304, 8, 0xfffffffc, 100]);
}
