use super::*;
#[test]
fn step_capture_uses_the_cbgs_tag() {
    assert_eq!(TAG_CBGS, 0x5347_4243);
}
#[test]
fn heal_only_reads_and_sets_the_transform_on_completed_facing() {
    assert!(heal_location_condition(9014, || unreachable!(), |_| unreachable!()));
    assert!(!heal_location_condition(1, || unreachable!(), |_| unreachable!()));
    let mut turned = false;
    assert!(heal_location_condition(
        9015,
        || GeTransformation { m: [[1., 0., 0., 0.], [0., 1., 0., 0.], [0., 0., 1., 0.], [0., 0., 0., 1.]] },
        |_| turned = true
    ));
    assert!(turned);
}
#[test]
fn ground_tile_floors_negative_coordinates() {
    assert_eq!(ground_tile(2.5, -0.5), (2, -1));
}
