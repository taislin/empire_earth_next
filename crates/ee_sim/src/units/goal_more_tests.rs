use super::*;
use crate::units::goal_split::UnitRead;
use std::collections::BTreeMap;

/// A recording host: each statement asked (op, a, b, i[0], f[0..3]), its answer from `answers` keyed by (op, i[0])
/// (0 by default); X_BOARDING_FIND writes `point` into f[3..6].
#[derive(Default)]
struct Mock {
    beams: Vec<(u64, [f32; 3], usize)>,
    log: Vec<(GoalOp, u64, u64, i64, [f32; 3])>,
    answers: BTreeMap<(GoalOp, i64), i64>,
    point: [f32; 3],
    lists: Vec<Vec<u64>>,
}

impl Mock {
    fn answer(mut self, op: GoalOp, i0: i64, value: i64) -> Self {
        self.answers.insert((op, i0), value);
        self
    }
    fn ops(&self) -> Vec<GoalOp> {
        self.log.iter().map(|e| e.0).collect()
    }
}

impl GoalSplitHost for Mock {
    fn beam_effect(&mut self, unit: u64, resource: u64) -> u32 {
        let at = self.position(resource);
        self.beams.push((unit, at, self.log.len()));
        0
    }
    fn raw(&mut self, op: GoalOp, a: u64, b: u64, io: &mut EeUnitsGoalIo) -> i64 {
        self.log.push((op, a, b, io.i[0], [io.f[0], io.f[1], io.f[2]]));
        if op == GoalOp::SurroundingFill {
            io.tiles.extend([(5, 6), (-1, 7)]);
        }
        if matches!(op, GoalOp::SelectNextResource | GoalOp::LookupResourceOfKind) {
            self.lists.push(io.list.clone());
        }
        if op == GoalOp::BoardingFind {
            assert_eq!(&io.f[3..6], &[4.0, 5.0, 6.0]);
            io.f[3..6].copy_from_slice(&self.point);
        }
        *self.answers.get(&(op, io.i[0])).unwrap_or(&0)
    }
    fn read(&mut self, _unit: u64, _what: UnitRead) -> i64 {
        0
    }
    fn position(&mut self, unit: u64) -> [f32; 3] {
        [unit as f32, 2.0, 3.0]
    }
    fn deposit_load(&mut self, _unit: u64, _container: u64) {}
    fn deposit(&mut self, _unit: u64, _container: u64) -> Option<crate::units::goal_split::Deposit> {
        unreachable!()
    }
    fn gather_time(&mut self, _unit: u64, _resource: u64) -> i32 {
        unreachable!()
    }
}

#[test]
fn other_operations_are_not_split() {
    let mut h = Mock::default();
    assert_eq!(split_more(&mut h, GoalOp::CanLoad, 1, 2, &mut EeUnitsGoalIo::default()), None);
    assert!(h.log.is_empty());
}

#[test]
fn boarding_hands_the_out_point_in_and_back() {
    let mut h = Mock { point: [7.0, 8.0, 9.0], ..Default::default() };
    let mut io = EeUnitsGoalIo::default();
    io.f[..6].copy_from_slice(&[1.0, 2.0, 3.0, 4.0, 5.0, 6.0]);
    assert_eq!(split_more(&mut h, GoalOp::Boarding, 10, 11, &mut io), Some(0));
    assert_eq!(&io.f[..6], &[1.0, 2.0, 3.0, 7.0, 8.0, 9.0]);
    assert_eq!(h.log, vec![(GoalOp::BoardingFind, 10, 11, 0, [1.0, 2.0, 3.0])]);
}

#[test]
fn surrounding_tiles_go_onto_the_sink() {
    let mut h = Mock::default();
    let mut io = EeUnitsGoalIo { tiles: vec![(1, 2)], ..Default::default() };
    split_more(&mut h, GoalOp::SurroundingTiles, 3, 0, &mut io);
    assert_eq!(io.tiles, [(1, 2), (5, 6), (-1, 7)]);
    assert_eq!(h.ops(), [GoalOp::SurroundingFill]);
    assert_eq!(h.log[0].1, 3);
}

#[test]
fn resource_searches_take_the_handed_units() {
    let passed = [21u64, 22];
    let mut h = Mock::default().answer(GoalOp::SelectNextResource, 4, 99);
    let mut io = EeUnitsGoalIo { list: passed.to_vec(), ..Default::default() };
    io.i[0] = 4;
    assert_eq!(split_more(&mut h, GoalOp::NextResource, 1, 2, &mut io), Some(99));
    assert_eq!(h.ops(), [GoalOp::SelectNextResource]);
    assert_eq!(io.list, passed);
    let mut next = EeUnitsGoalIo::default();
    next.i[..4].copy_from_slice(&[3, 2, 1, 77]);
    split_more(&mut h, GoalOp::ResourceOfKind, 1, 2, &mut next);
    assert_eq!(h.lists, [passed.to_vec(), vec![]]);
    assert_eq!(h.log[1].3, 3);
}

#[test]
fn the_mining_beam_starts_at_the_resource() {
    let mut h = Mock::default();
    split_more(&mut h, GoalOp::MiningBeam, 1, 6, &mut EeUnitsGoalIo::default());
    assert_eq!(h.beams, [(1, [6.0, 2.0, 3.0], 0)]);
    assert_eq!(h.log[0].2, 0);
    assert_eq!(h.ops(), &[GoalOp::SetFireEffect]);
}
