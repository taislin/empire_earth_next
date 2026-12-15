const ACTION_IDLE: u32 = crate::unit_ids::EEUnitActionID::kActionIdle as u32;
use super::fixture::Event;
use super::*;
use crate::units::uc_mock::Mock;

#[test]
fn a_projectile_starts_at_full_speed_advancing() {
    let mut h = Mock::default().with_physical([1.0, 2.0, 3.0]);
    projectile_created(&mut h, 1, 2);
    assert!(h.edited(2, UnitEdit::Contact(Ge3DPoint { x: 1., y: 2., z: 3. })));
    let tail = &h.ops()[h.edit_at(UnitEdit::FullSpeed)..];
    assert!(tail.is_empty());
    assert_eq!(h.animations, [(2, ANIMATION_FLIGHT)]);
    assert_eq!(h.start_actions, [(2, ACTION_IDLE), (2, ACTION_ADVANCE)]);
    assert_eq!(h.class_actions.last(), Some(&(1, 2, h.log.len(), h.edits.len())));
    assert_eq!(h.action_at, h.log.len());
}

#[test]
fn an_icbm_waits_stopped() {
    let mut h = Mock::default().unit_type(i64::from(UNIT_TYPE_CP_ICBM));
    missile_created(&mut h, 1, 2);
    assert!(h.edited(2, UnitEdit::Velocity(0.)));
    assert_eq!(h.start_actions, [(2, ACTION_IDLE)]);
}

#[test]
fn a_projectile_launches_at_the_ballistic_pitch() {
    let mut h = Mock::default();
    h.shots.speed = 10.;
    assert!(projectile_launch(&mut h, 1, 2, [5.0, 5.0, 0.0]));
    assert!(h.edited(2, UnitEdit::FlightTime(0)));
    assert!(h.shots.events.contains(&Event::Pitch([5., 5., 0.])));
    // the identity faces y: yaw 0; the pitch 0 (the host wrote none): full launch speed
    assert!(h.edited(2, UnitEdit::Velocity(10.)));
    assert_eq!(h.tile_updates, [(2, h.edits.len(), [0.; 3])]);
}

#[test]
fn a_bomb_drops_pitched_down_by_its_tilt() {
    let mut h = Mock::default();
    h.shots.speed = 4.;
    h.shots.pitch = -0.25;
    assert!(bomb_launch(&mut h, 1, 2));
    let pitch = h.orientation(2).pitch;
    assert_eq!(pitch, um_arccos(-0.0) - HALF_PI - 0.25);
    assert!(h.edited(2, UnitEdit::Velocity(um_cos(pitch) * 4.)));
}

#[test]
fn a_missile_waits_its_launch_delay() {
    let mut h = Mock::default();
    assert!(missile_launch(&mut h, 1, 2));
    assert!(h.edited(2, UnitEdit::LaunchTimers));
    assert_eq!(h.edits, [(h.log.len(), 2, UnitEdit::LaunchTimers), (h.log.len(), 2, UnitEdit::Velocity(0.))]);
    assert_eq!(h.tile_updates, [(2, 0, [0.; 3])]);
}

#[test]
fn a_still_projectile_leaves_no_trail() {
    let mut h = Mock::default().with_life(&[true]);
    h.shots.trail = 1;
    projectile_effects(&mut h, 1, 2);
    assert!(h.trail_reads.is_empty());
    assert!(!h.shots.events.contains(&Event::Detail));
    let mut h = Mock::default();
    projectile_effects(&mut h, 1, 2);
    assert!(h.ops().is_empty());
    assert_eq!(h.life_reads, [2]);
}

#[test]
fn an_sas_bomb_blinks_its_target() {
    let mut h = Mock::default()
        .with_goal(5)
        .with_goal_kind(GOAL_ATTACK_UNIT)
        .with_target(8)
        .unit_type(i64::from(UNIT_TYPE_BOMB_FOR_SAS_EXPLOSIVE_EXPERT));
    h.shots.flight = 1700;
    bomb_update(&mut h, 1, 2);
    assert!(h.edited(8, UnitEdit::Tinted(true)));
    assert!(h.edited(8, UnitEdit::Color(GeColor { red: 0.9, green: 0., blue: 0.2 })));
    assert_eq!(h.shots.events.last(), Some(&Event::Update));
}

#[test]
fn a_carrier_drops_its_first_bomb() {
    let mut h = Mock::default().with_passengers(2);
    h.shots.drop_target = 30;
    h.shots.cargo = 40;
    launch_stored(&mut h, 1, 2);
    assert_eq!(h.shots.events, [Event::Unload(40), Event::Launch(30, 40)]);
    assert_eq!(h.start_actions, [(40, ACTION_ADVANCE)]);
    assert_eq!(h.changed_actions, [40]);
}

#[test]
fn a_unit_on_a_large_targets_footprint_is_on_it() {
    let mut h = Mock::default().with_complex(50).with_tiles(&[1, 2, 7]);
    h.shots.tiles = vec![7];
    h.shots.size = 2;
    assert!(on_target_tiles(&mut h, 2, 3));
    assert_eq!(h.tile_queries.len(), 3);
    let mut h = Mock::default().with_complex(50);
    h.shots.tiles = vec![7, 7];
    h.shots.size = 1;
    assert!(on_target_tiles(&mut h, 2, 3));
    assert!(h.tile_queries.is_empty());
    let mut h = Mock::default();
    h.shots.tiles = vec![7, 8];
    assert!(!on_target_tiles(&mut h, 2, 3));
}

#[test]
fn missing_launcher_does_not_hide_a_live_units_transform() {
    let mut world = crate::World::new();
    let mut unit = Box::new(crate::world::Unit::new(true));
    unit.physical_model.location.m[0][3] = 18.5;
    let (id, handle) = world.units_mut().insert(unit, true);
    let before = LaunchSnapshot::read(&world, handle);
    assert_eq!(before.launcher.speed, None);
    assert_eq!(position(&before.transform)[0], 18.5);
    world.units_mut().remove(id).unwrap();
    let after = LaunchSnapshot::read(&world, handle);
    assert_eq!(after.transform, GeTransformation::IDENTITY);
}

#[test]
fn a_moving_projectile_checks_detail_and_emits_its_linked_trail_once() {
    let mut h = Mock::default().with_life(&[true]);
    h.velocity = -1.;
    h.shots.trail = 7;
    projectile_effects(&mut h, 1, 2);
    assert_eq!(h.velocity_reads, [2]);
    assert_eq!(h.shots.events, [Event::Detail]);
    assert_eq!(h.trail_emissions, [(1, 2, 0)]);
}
