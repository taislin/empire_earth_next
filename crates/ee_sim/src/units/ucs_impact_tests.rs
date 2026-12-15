use super::*;
use crate::units::uc_mock::Mock;
use crate::units::ucs_shots::fixture::Event;

#[test]
fn a_projectile_above_the_ground_has_not_hit() {
    // a projectile launched high, still above the ground: the test reads the ground and stops
    let mut h = Mock::default();
    h.shots.flight = 2000;
    h.shots.start_z = 10.;
    h.shots.position = [4.5, 5.5, 3.];
    h.shots.floor = 1.;
    h.shots.has_tile = true;
    assert!(!projectile_ground(&mut h, 1, 2));
    assert!(h.shots.events.contains(&Event::Tile([4, 5])));
    assert!(h.shots.events.contains(&Event::Capture(false)));
    assert!(!h.shots.events.iter().any(|e| matches!(e, Event::Attack(_))));
}

#[test]
fn a_projectile_on_the_ground_attacks_it() {
    let mut h = Mock::default();
    h.shots.flight = 2000;
    h.shots.start_z = 10.;
    h.shots.position = [4.5, 5.5, 0.5];
    h.shots.floor = 1.;
    h.shots.has_tile = true;
    assert!(projectile_ground(&mut h, 1, 2));
    let index = |event| h.shots.events.iter().position(|e| e == &event).unwrap();
    assert!(index(Event::Capture(false)) < index(Event::Attack([4.5, 5.5, 1.])));
}

#[test]
fn the_water_tests_are_captured_as_cbwi() {
    let mut h = Mock::default();
    missile_water(&mut h, 1, 2);
    assert!(h.shots.events.contains(&Event::Capture(true)));
    let mut h = Mock::default();
    projectile_water(&mut h, 1, 2);
    assert!(h.shots.events.contains(&Event::Capture(true)));
    let mut h = Mock::default();
    torpedo_ground(&mut h, 1, 2);
    assert!(h.shots.events.contains(&Event::Capture(false)));
}

#[test]
fn a_missile_without_a_goal_reads_its_record_in_order() {
    let mut h = Mock::default();
    h.shots.flight = 5;
    missile_ground(&mut h, 1, 2);
    assert_eq!(&h.shots.events[..4], &[Event::Goal, Event::Location, Event::Flight, Event::Launcher]);
    assert!(h.goal_queries.is_empty());
}

#[test]
fn impact_distinguishes_missing_publication_from_two_off_map_tiles() {
    let mut world = crate::World::new();
    let mut map = Box::new(crate::world::Map::new(1.0));
    map.rts.mSize = 1;
    map.rts.mU19561C = 1;
    map.reserve_tiles(1);
    map.reset_grid(1);
    let (index, _) = map.take_next_tile(0.0).unwrap();
    map.set_grid_slot(0, 0, Some(index));
    world.install_map(map);
    let published = world.map().unwrap().as_handle();
    let mut u = crate::world::Unit::new(false);
    u.rts.mTileX = 0;
    u.rts.mTileY = 0;
    u.rts.mTile = None;
    let (id, handle) = world.units_mut().insert(Box::new(u), true);
    let unpublished = ImpactSite::new(&world, handle, 0).unwrap();
    assert!(!unpublished.same_tile(-1, -1));
    assert!(!unpublished.projectile().1);
    let site = ImpactSite::new(&world, handle, published).unwrap();
    assert!(site.same_tile(-1, -1));
    assert!(!site.same_tile(0, 0));
    assert!(site.projectile().1);
    world.units_mut().get_mut(id).unwrap().rts.mTile = Some(crate::ids::TilePos::new(0, 0));
    let site = ImpactSite::new(&world, handle, published).unwrap();
    assert!(site.same_tile(0, 0));
    assert!(!site.same_tile(-1, -1));
    assert!(ImpactSite::new(&world, 0, published).is_none());
}
