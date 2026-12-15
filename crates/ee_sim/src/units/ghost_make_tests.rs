use super::*;
use crate::units::{ghost_body::tests::Mock, obj_fields::GhostObj};

#[test]
fn an_airport_brings_three_runways() {
    let mut h = Mock::default();
    create(&mut h, UNIT_TYPE_AIRPORT, 9, 0.5, false);
    assert_eq!(h.count(), 4);
    assert!(!h.locked.get());
    let mut expected = GhostObj::default();
    expected.yaw(0.5);
    for (i, (c, o)) in h.records.iter().enumerate() {
        assert_eq!(c.kind, if i == 0 { UNIT_TYPE_AIRPORT } else { UNIT_TYPE_AIRPORT_RUNWAY });
        assert_eq!(o.transformation, expected.transformation);
    }
}

#[test]
fn a_granary_brings_its_farms_and_robotic_pieces_turn() {
    let mut h = Mock::default();
    create(&mut h, UNIT_TYPE_GRANARY, 9, 0.5, false);
    assert_eq!(h.count(), 9);
    assert_eq!(h.parts, [0, 1, 2, 3, 5, 6, 7, 8]);
    let mut expected = GhostObj::default();
    expected.yaw(WALL_ROTATIONS[2]);
    assert_eq!(h.records[5].1.transformation, expected.transformation);
    assert_eq!(h.records[5].1.fields.mAnimation, ANIMATION_CORNER as i32);
    preview_placement(&mut h);
    assert_eq!(h.placement(3).tile, crate::units::uu_tiles::slot_tile([10, 10], 2));
    create(&mut h, UNIT_TYPE_GRANARY, 9, 0.5, true);
    assert_eq!(h.count(), 1);
}

#[test]
fn a_gate_has_three_turned_parts() {
    let mut h = Mock::default();
    create_gate(&mut h, 0.25, 50, 9);
    assert_eq!(h.turns, [(2, 0), (2, 2), (2, 4)]);
    assert_eq!(h.count(), 3);
    assert!(h.records.iter().all(|(_, o)| o.fields.mNoMedia));
}

#[test]
fn wall_ghosts_stand_on_the_ground_of_their_tiles() {
    let mut h = Mock::default();
    build_wall_ghosts(&mut h, &[[3, 4], [-1, 7]], &[2, 6], 12, 9, 0.);
    assert_eq!(h.corners, [2, 6]);
    assert!(h.changed);
    assert_eq!(h.placement(1).position(), [3.5, 4.5, 3.]);
    assert_eq!(h.placement(2).position(), [-0.5, 7.5, 0.]);
    assert!(h.placement(1).placeable);
    assert!(!h.placement(2).placeable);
}

#[test]
fn nested_preview_keeps_each_wall_plan_intact() {
    let mut h = Mock { nested: Some(Box::default()), ..Default::default() };
    build_wall_ghosts(&mut h, &[[1, 2], [3, 4]], &[0, 6], 12, 9, 0.);
    let inner = h.nested.as_ref().unwrap();
    assert_eq!(inner.placement(1).tile, [77, 88]);
    assert_eq!(inner.corners, [5]);
    assert_eq!(h.placement(1).tile, [1, 2]);
    assert_eq!(h.placement(2).tile, [3, 4]);
    assert_eq!(h.corners, [0, 6]);
}
