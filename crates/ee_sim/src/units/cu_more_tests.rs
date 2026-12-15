use super::*;
use crate::units::cu_records::{ClassField, Query, Trace};
use std::collections::BTreeMap;

/// A recording host: each statement asked (op, a, b, c, f in); its answer from `answers` keyed by (op, a) and its
/// floats out from `floats` keyed by op.
#[derive(Default)]
struct Mock {
    log: Vec<(Trace, u64, i64, i64, [f32; 4])>,
    answers: BTreeMap<(Trace, u64), i64>,
    floats: BTreeMap<Trace, [f32; 4]>,
    placed: Option<[[f32; 4]; 4]>,
}

impl Mock {
    fn answer(mut self, op: Trace, a: u64, v: i64) -> Self {
        self.answers.insert((op, a), v);
        self
    }
    fn float(mut self, op: Trace, f: [f32; 4]) -> Self {
        self.floats.insert(op, f);
        self
    }
    fn ops(&self) -> Vec<Trace> {
        self.log.iter().map(|e| e.0).collect()
    }
    fn asked(&self, op: Trace) -> (Trace, u64, i64, i64, [f32; 4]) {
        *self.log.iter().find(|e| e.0 == op).unwrap()
    }
}

impl CuHost for Mock {
    fn pm_set_location(&mut self, unit: u64, m: &[[f32; 4]; 4]) {
        self.placed = Some(*m);
        self.record(Trace::SetLocation, unit, 0, 0, 0, &mut [0.; 4]);
    }
    fn set_unit_transformation(&mut self, unit: u64, target: u64, m: &[[f32; 4]; 4]) {
        assert_eq!(target, unit);
        self.placed = Some(*m);
        self.record(Trace::ApplyTransformation, unit, 0, 0, 0, &mut [0.; 4]);
    }
    fn record(&mut self, op: Trace, unit: u64, a: u64, b: i64, c: i64, f: &mut [f32; 4]) -> i64 {
        assert_eq!(unit, 1);
        self.log.push((op, a, b, c, *f));
        if let Some(v) = self.floats.get(&op) {
            *f = *v;
        }
        *self.answers.get(&(op, a)).unwrap_or(&0)
    }
}

impl CuMoreHost for Mock {
    fn effect_top(&mut self, unit: u64, current_frame: bool) -> f32 {
        let mut f = [0.; 4];
        self.record(Trace::EffectTop, unit, 0, i64::from(current_frame), 0, &mut f);
        f[2]
    }
    fn location_transform(&mut self, unit: u64) -> GeTransformation {
        let mut f = [0.; 4];
        self.record(Trace::LocationOut, unit, 0, 0, 0, &mut f);
        let mut t = GeTransformation::IDENTITY;
        for (row, value) in t.m.iter_mut().take(3).zip(f) {
            row[3] = value;
        }
        t
    }
    fn ground_point(&mut self, unit: u64, p: [f32; 3]) -> [f32; 3] {
        self.record(Trace::GroundPoint, unit, 0, 0, 0, &mut [p[0], p[1], p[2], 0.]);
        p
    }
    fn terrain_tilt(&mut self, t: &GeTransformation, axis: SlopeAxis) -> f32 {
        assert_eq!(t.m.map(|row| row[3]), [1.0, 2.0, 3.0, 1.0]);
        let key = match axis {
            SlopeAxis::Pitch => Trace::TerrainPitch,
            SlopeAxis::Roll => Trace::TerrainRoll,
        };
        let mut f = [0.; 4];
        self.record(key, 1, 0, 0, 0, &mut f);
        f[0]
    }
    fn target_point(&mut self, target: u64) -> TargetPoint {
        let mut f = [0.; 4];
        if self.record(Trace::TopPointOf, 1, target, 0, 0, &mut f) != 0 {
            TargetPoint::ModelTop([f[0], f[1], f[2]])
        } else {
            self.record(Trace::PositionOf, 1, target, 0, 0, &mut [0.; 4]);
            TargetPoint::Position([0.; 3])
        }
    }
    fn project_target(&mut self, target: u64, point: [f32; 3]) -> [f32; 3] {
        self.record(Trace::ApplyOf, 1, target, 0, 0, &mut [point[0], point[1], point[2], 0.]);
        point
    }
    fn queue_uncaptured(&mut self, unit: u64, technology: i32, front: bool) {
        self.record(Trace::QueueUncaptured, unit, 0, i64::from(technology), i64::from(front), &mut [0.0; 4]);
    }
}

#[test]
fn the_tqrs_tag_is_the_capture_tags_order() {
    assert_eq!(TQRS, 0x5352_5154);
}

#[test]
fn queue_research_records_tqrs_around_the_body() {
    let mut h = Mock::default();
    assert!(queue_research(&mut h, 1, 7, true, None).is_none());
    assert_eq!(h.ops(), vec![Trace::QueueUncaptured]);
    let mut h = Mock::default()
        .answer(Trace::Read(Query::PlayerId), 0, 2)
        .answer(Trace::Read(Query::UnitId), 0, 30)
        .answer(Trace::Read(Query::Class(ClassField::UnitType)), 0, 40)
        .answer(Trace::Read(Query::QueueSize), 0, 1);
    let record = queue_research(&mut h, 1, 7, false, Some(Default::default())).unwrap();
    let words: Vec<u32> = [2u32, 30, 40, 7, 0, 1, 1].to_vec();
    let bytes: Vec<u8> = words.iter().flat_map(|w| w.to_le_bytes()).collect();
    assert_eq!(record.data, bytes);
    let at = h.ops().iter().position(|o| *o == Trace::QueueUncaptured).unwrap();
    assert_eq!(h.ops()[at - 1], Trace::Read(Query::QueueSize));
    assert_eq!(h.ops()[at + 1], Trace::Read(Query::QueueSize));
}

#[test]
fn turrets_offsets_and_heights() {
    let mut h = Mock::default();
    resize_turret_angles(&mut h, 1, 2);
    assert_eq!(
        h.ops(),
        vec![Trace::SetClearTurrets, Trace::SetNewTurrets, Trace::SetResetTurret, Trace::SetResetTurret]
    );
    let mut h = Mock::default();
    resize_turret_angles(&mut h, 1, 0);
    assert_eq!(h.ops(), vec![Trace::SetClearTurrets, Trace::SetClearTurrets]);
    let mut h = Mock::default().answer(Trace::Read(Query::Class(ClassField::TileSize)), 0, 3);
    assert_eq!(add_center_offset(&mut h, 1, 2.0, 5.0), (3.5, 6.5));
    let mut h = Mock::default();
    assert_eq!(add_center_offset(&mut h, 1, 2.0, 5.0), (2.5, 5.5));
    // half built: half the scaled top
    let mut h = Mock::default()
        .float(Trace::EffectTop, [0.0, 0.0, 4.0, 0.0])
        .answer(Trace::ReadFloat(FloatField::Scale), 0, i64::from(1.5f32.to_bits()))
        .answer(Trace::Read(Query::HitPoints), 0, 5)
        .answer(Trace::Read(Query::MaxHitPoints), 0, 10);
    assert_eq!(effect_height(&mut h, 1, true), 3.0);
    assert_eq!(h.asked(Trace::EffectTop).2, 1);
}

fn assert_pose(h: &Mock, p: [f32; 3], yaw: f32, roll: f32) {
    let mut expected = GeTransformation::IDENTITY;
    for (row, coord) in expected.m.iter_mut().zip(p) {
        row[3] = coord;
    }
    expected.set_orientation(RotationOrder::Ypr, yaw, 0., roll);
    assert_eq!(h.placed, Some(expected.m));
}

#[test]
fn facing_a_point_and_a_square() {
    let mut h = Mock::default().float(Trace::LocationOut, [1.0, 1.0, 0.0, 0.0]);
    face_toward(&mut h, 1, [1.0, 3.0, 0.0]);
    assert_pose(&h, [1.0, 1.0, 0.0], um_arctan2(-0.0, 2.0), 0.0);
    assert_eq!(*h.ops().last().unwrap(), Trace::ApplyTransformation);
    // a 3x3 square at (4, 4): its centre tile (5, 5), facing from (5.5, 1.5)
    let mut h = Mock::default().float(Trace::LocationOut, [5.5, 1.5, 0.0, 0.0]);
    face_toward_square(&mut h, 1, 4, 4, 3);
    assert_pose(&h, [5.5, 1.5, 0.0], um_arctan2(-0.0, 4.0), 0.0);
}

#[test]
fn facing_a_target() {
    // a large target: its square
    let mut h = Mock::default()
        .answer(Trace::Peer(Query::Class(ClassField::TileSize)), 9, 2)
        .answer(Trace::Peer(Query::TileX), 9, 3)
        .answer(Trace::Peer(Query::TileY), 9, 4);
    face_target(&mut h, 1, 9);
    assert!(h.placed.is_some());
    assert!(!h.ops().contains(&Trace::TopPointOf));
    // a modelled target: its top point scaled in x and y
    let mut h = Mock::default().answer(Trace::TopPointOf, 9, 1).float(Trace::TopPointOf, [1.0, 2.0, 3.0, 0.0]).answer(
        Trace::PeerFloat(FloatField::ComplexScale),
        9,
        i64::from(2.0f32.to_bits()),
    );
    face_target(&mut h, 1, 9);
    assert_eq!(h.asked(Trace::ApplyOf).4, [2.0, 4.0, 3.0, 0.0]);
    assert!(!h.ops().contains(&Trace::PositionOf));
    let mut h = Mock::default();
    face_target(&mut h, 1, 9);
    assert!(h.ops().windows(2).any(|pair| pair == [Trace::TopPointOf, Trace::PositionOf]));
    assert!(!h.ops().contains(&Trace::ApplyOf));
}

#[test]
fn placing_on_the_ground() {
    let mut h = Mock::default()
        .answer(Trace::Read(Query::Class(ClassField::Rolls)), 0, 1)
        .float(Trace::TerrainRoll, [0.25, 0.0, 0.0, 0.0]);
    place_on_ground(&mut h, 1, [1.0, 2.0, 3.0]);
    assert_eq!(h.asked(Trace::GroundPoint).4, [1.0, 2.0, 3.0, 0.0]);
    assert_pose(&h, [1., 2., 3.], um_arctan2(-0.0, 1.0), 0.25);
    assert!(!h.ops().contains(&Trace::TerrainPitch));
    assert_eq!(*h.ops().last().unwrap(), Trace::SetLocation);
}

#[test]
fn nested_placement_keeps_the_outer_point_transform_and_up_vector() {
    let mut outer = Geometry { point: [1.0, 2.0, 3.0], ..Geometry::default() };
    outer.position_at_point();
    outer.apply_up();
    let mut nested = Geometry { point: [4.0, 5.0, 6.0], ..Geometry::default() };
    nested.transform.m[1][1] = -1.0;
    nested.position_at_point();
    nested.apply_up();
    assert_eq!(nested.vector, [0.0, -1.0, 0.0]);
    assert_eq!(outer.vector, [0.0, 1.0, 0.0]);
    assert_eq!(outer.point, [1.0, 2.0, 3.0]);
    assert_eq!(outer.transform.m.map(|row| row[3]), [1.0, 2.0, 3.0, 1.0]);
}
