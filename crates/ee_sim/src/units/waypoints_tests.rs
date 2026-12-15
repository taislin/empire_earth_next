use super::*;

fn w(x: f32, y: f32, z: f32, distance: f32, start_distance: f32) -> EeUnitsWaypoint {
    EeUnitsWaypoint { location: [x, y, z], distance, start_distance }
}

#[test]
fn the_waypoint_is_the_cpp_element() {
    assert_eq!(std::mem::size_of::<EeUnitsWaypoint>(), 20);
    assert_eq!(std::mem::offset_of!(EeUnitsWaypoint, distance), 12);
    assert_eq!(std::mem::offset_of!(EeUnitsWaypoint, start_distance), 16);
}

#[test]
fn add_sums_the_steps_from_the_unit_then_the_last_waypoint() {
    let mut l = EeUnitsWaypoints::default();
    l.add([3.0, 4.0, 0.0], [0.0, 0.0, 0.0]);
    assert_eq!(l.get(0), Some(&w(3.0, 4.0, 0.0, 5.0, 0.0)));
    // the second step starts from the first waypoint, not the unit
    l.add([3.0, 4.0, 12.0], [100.0, 100.0, 100.0]);
    assert_eq!(l.get(1), Some(&w(3.0, 4.0, 12.0, 17.0, 5.0)));
    // the float sum in the original's order: ((dx * dx + dy * dy) + dz * dz)
    let mut m = EeUnitsWaypoints::default();
    let (a, b) = ([0.1f32, 0.2, 0.3], [1.7f32, -2.9, 0.05]);
    m.add(b, a);
    let (dx, dy, dz) = (b[0] - a[0], b[1] - a[1], b[2] - a[2]);
    assert_eq!(m.get(0).unwrap().distance.to_bits(), ((dx * dx + dy * dy) + dz * dz).sqrt().to_bits());
}

#[test]
fn path_start_and_second() {
    let mut l = EeUnitsWaypoints::default();
    assert_eq!(l.path_start(), None);
    assert_eq!(l.second(), None);
    l.push_back(w(1.0, 1.0, 0.0, 4.0, 2.5));
    assert_eq!(l.path_start(), Some(([1.0, 1.0, 0.0], 1.5)));
    assert_eq!(l.second(), None);
    l.push_back(w(2.0, 1.0, 0.0, 9.0, 4.0));
    assert_eq!(l.path_start(), Some(([1.0, 1.0, 0.0], 6.5)));
    assert_eq!(l.second(), Some([2.0, 1.0, 0.0]));
    l.pop_front();
    assert_eq!(l.path_start(), Some(([2.0, 1.0, 0.0], 5.0)));
}

#[test]
fn the_snapping_goal_kinds() {
    // location, attack unit, build/repair, 6, load transport, load garrison (SnapLastWaypoint's test)
    let kinds: Vec<u8> = (0..=255u8).filter(|&k| snaps_to_goal(k)).collect();
    assert_eq!(kinds, vec![1, 2, 4, 6, 7, 12]);
}

#[test]
fn take_path_skips_the_units_own_tile() {
    let p = [[5.5, 5.5, 0.0], [4.5, 5.5, 0.0], [3.2, 2.9, 0.0]];
    assert_eq!(take_path_skip((3, 2), &p), 2);
    assert_eq!(take_path_skip((3, 3), &p), 1);
    // a one-point path never skips two
    assert_eq!(take_path_skip((3, 2), &p[2..]), 1);
    assert_eq!(take_path_skip((3, 2), &[]), 1);
    // UMFloor of a negative coordinate
    assert_eq!(take_path_skip((-1, 0), &[[0.0, 0.0, 0.0], [-0.5, 0.5, 0.0]]), 2);
}

#[test]
fn thin_path_keeps_both_ends_and_every_step() {
    let p: Vec<[f32; 3]> = (0..10).map(|i| [i as f32, 0.0, 0.0]).collect();
    let xs = |v: Vec<[f32; 3]>| v.iter().map(|p| p[0] as i32).collect::<Vec<_>>();
    assert_eq!(xs(thin_path(&p, 3)), vec![0, 3, 6, 9]);
    assert_eq!(xs(thin_path(&p, 4)), vec![0, 4, 8, 9]);
    assert_eq!(xs(thin_path(&p, 1)), (0..10).collect::<Vec<_>>());
    // a negative step (the priest ship's sphere rounds below 0): C++'s remainder, the dividend's sign
    assert_eq!(xs(thin_path(&p, -3)), vec![0, 3, 6, 9]);
    assert!(thin_path(&[], 2).is_empty());
}

#[test]
fn merge_appends_the_waypoints_after_the_one_on_the_path() {
    let mut path = vec![[0.5, 0.5, 0.0], [1.5, 0.5, 0.0], [2.5, 0.5, 0.0]];
    let wps = [[9.5, 9.5, 0.0], [2.2, 0.7, 0.0], [3.5, 0.5, 0.0], [4.5, 0.5, 0.0]];
    merge(&mut path, &wps);
    assert_eq!(path.len(), 5);
    assert_eq!(path[3], [3.5, 0.5, 0.0]);
    assert_eq!(path[4], [4.5, 0.5, 0.0]);
    let mut other = vec![[0.5, 0.5, 0.0]];
    merge(&mut other, &[[7.5, 7.5, 0.0]]);
    assert_eq!(other.len(), 1);
}

#[test]
fn the_list_members() {
    let mut l = EeUnitsWaypoints::default();
    assert_eq!(l.len(), 0);
    assert!(l.get(0).is_none());
    assert_eq!(l.path_start(), None);
    l.push_back(w(1.0, 2.0, 3.0, 4.0, 1.0));
    l.push_back(w(5.0, 6.0, 7.0, 8.0, 4.0));
    assert_eq!(l.len(), 2);
    assert_eq!(l.get(1), Some(&w(5.0, 6.0, 7.0, 8.0, 4.0)));
    assert_eq!(l.path_start(), Some(([1.0, 2.0, 3.0], 7.0)));
    assert_eq!(l.second(), Some([5.0, 6.0, 7.0]));
    let mut m = EeUnitsWaypoints::default();
    m.clone_from(&l);
    assert_eq!(m.len(), 2);
    l.clear();
    assert_eq!(l.len(), 0);
    assert_eq!(m.len(), 2);
    assert_eq!(l.second(), None);
}

#[test]
fn taking_waypoints_resets_collisions_even_without_a_list() {
    let mut unit = crate::world::Unit::new(true);
    unit.waypoints = None;
    unit.complex.mCollisionResolutionCount = 3.5;
    assert!(!take_waypoints(&mut unit, PathRemoval::Next));
    assert_eq!(unit.complex.mCollisionResolutionCount, 0.0);
    let mut list = EeUnitsWaypoints::default();
    list.add([1.0, 0.0, 0.0], [0.0; 3]);
    list.add([2.0, 0.0, 0.0], [0.0; 3]);
    unit.waypoints = Some(Box::new(list));
    assert!(take_waypoints(&mut unit, PathRemoval::Next));
    assert_eq!(unit.waypoints.as_deref().unwrap().len(), 1);
    unit.complex.mCollisionResolutionCount = 3.5;
    take_waypoints(&mut unit, PathRemoval::All);
    assert_eq!(unit.complex.mCollisionResolutionCount, 0.0);
    assert!(unit.waypoints.as_deref().unwrap().is_empty());
}

#[test]
fn tile_scan_stops_before_off_map_points_and_resumes_in_order() {
    let points = [[1.0, 2.0, 0.0], [-0.5, 2.0, 0.0], [3.7, 2.0, 0.0], [3.0, 2.0, 0.0]];
    let mut index = 0;
    assert!(!scan_tiles(&points, &mut index, (3, 2), |x, _| x >= 0));
    assert_eq!(index, 1);
    index += 1;
    assert!(scan_tiles(&points, &mut index, (3, 2), |x, _| x >= 0));
    assert_eq!(index, 2);
    assert!(!scan_tiles(&points, &mut index, (4, 2), |_, _| true));
    assert_eq!(index, points.len());
}

#[test]
fn off_map_waypoint_uses_the_borrowed_world_terrain() {
    let mut world = crate::World::new();
    let mut map = crate::world::Map::new(1.0);
    map.terrain.create_flat_mesh(8, 8);
    let point = ee_base::math::types::Ge3DPoint::new(-12.0, 2.5, 0.0);
    let (x, y) = map.terrain.closest_tile_to_point(point);
    world.install_map(Box::new(map));
    let waypoint = w(point.x, point.y, point.z, 1.0, 0.0);
    let mut unit = crate::world::Unit::new(true);
    let mut list = EeUnitsWaypoints::default();
    list.push_back(waypoint);
    unit.waypoints = Some(Box::new(list));
    let (uid, _) = world.units_mut().insert(Box::new(unit), false);
    assert_eq!(waypoint_at_tile_in(&world, uid, x, y), Some(waypoint));
    assert_eq!(waypoint_at_tile_in(&world, uid, x + 1, y), None);
}

#[test]
fn reversed_path_uses_one_origin_and_filters_edges_before_summing() {
    let mut unit = crate::world::Unit::new(true);
    unit.physical_model.location.m[0][3] = 1.;
    unit.waypoints = Some(Box::default());
    let points = [[4., 4., 12.], [6., 0., 1.], [4., 4., 0.]];
    let border = Some((6, 10, 8));
    PathEdit::AppendReversed(&points).apply(&mut unit, border);
    assert_eq!(unit.waypoints.as_ref().unwrap().path_start(), Some(([4., 4., 0.], 17.)));
    let edge = [6.1, 0.1, 0.];
    PathEdit::Add { at: edge, snap: true }.apply(&mut unit, border);
    assert_eq!(unit.waypoints.as_ref().unwrap().len(), 3);
    PathEdit::SnapLast([6.8, 0.5, 1.]).apply(&mut unit, border);
    assert_eq!(unit.waypoints.as_ref().unwrap().len(), 2);
    PathEdit::SnapLast([4., 4., 1.]).apply(&mut unit, border);
    assert_eq!(unit.waypoints.as_ref().unwrap().path_start(), Some(([4., 4., 0.], 6.)));
}

#[test]
fn arrival_and_path_removal_reset_different_collision_fields() {
    let mut unit = crate::world::Unit::new(true);
    unit.complex.mCollisionState = 2;
    unit.complex.mCollisionResolutionCount = 3.;
    assert!(!PathEdit::ClearCollision { require_arrival: true }.apply(&mut unit, None));
    assert_eq!(unit.complex.mCollisionState, 2);
    assert!(!PathEdit::Remove(PathRemoval::Next).apply(&mut unit, None));
    assert_eq!(unit.complex.mCollisionResolutionCount, 0.);
    assert_eq!(unit.complex.mCollisionState, 2);
    unit.complex.mHasArrived = true;
    assert!(PathEdit::ClearCollision { require_arrival: true }.apply(&mut unit, None));
    assert_eq!(unit.complex.mCollisionState, 0);
}

#[test]
fn waypoint_flags_follow_the_live_goal_and_the_original_move_generation() {
    use crate::units::location::{EeUnitsLocationGoal, GOAL_LOCATION};
    let mut world = crate::World::new();
    let original = world.goals_mut().alloc(GOAL_LOCATION, false, 0);
    let current = world.goals_mut().alloc(GOAL_LOCATION, true, 0);
    world.goals_mut().set_kind_state(
        original.to_raw(),
        crate::world::goal::GoalKind::Location(EeUnitsLocationGoal { forced_move: true, ..Default::default() }),
    );
    let mut unit = Box::new(crate::world::Unit::new(true));
    unit.complex.mGoalState = Some(current);
    let (_, handle) = world.units_mut().insert(unit, false);
    assert_eq!(waypoint_flags(&world, handle, WaypointSource::Group(Some(original.to_raw()))), (true, true));
    world.goals_mut().remove(original);
    assert_eq!(waypoint_flags(&world, handle, WaypointSource::Group(Some(original.to_raw()))), (true, false));
    assert_eq!(waypoint_flags(&world, handle, WaypointSource::Individual { forced: true }), (true, true));
    world.goals_mut().remove(current);
    assert_eq!(waypoint_flags(&world, handle, WaypointSource::Group(None)), (false, false));
}

#[test]
fn group_route_plans_against_old_order_and_resumes_at_callback_replacement() {
    use crate::units::dop_records::RecordUpdate;
    use crate::units::goals::EeUnitsGoalQueue;
    use crate::units::location::{EeUnitsLocationGoal, GOAL_LOCATION};
    use crate::world::GoalKind;
    let mut world = crate::World::new();
    let mut map = Box::new(crate::world::map::Map::new(1.0));
    map.rts.mSize = 1;
    map.rts.mU19561C = 1;
    map.reserve_tiles(1);
    map.reset_grid(1);
    let (index, _) = map.take_next_tile(0.0).unwrap();
    map.set_grid_slot(0, 0, Some(index));
    world.install_map(map);
    let first = world.goals_mut().alloc(GOAL_LOCATION, false, 0);
    let replacement = world.goals_mut().alloc(GOAL_LOCATION, false, 0);
    for id in [first, replacement] {
        world.goals_mut().set_kind_state(
            id.to_raw(),
            GoalKind::Location(EeUnitsLocationGoal { location: [5.2, 6.0, 0.0], ..Default::default() }),
        );
    }
    let mut unit = Box::new(crate::world::Unit::new(true));
    unit.complex.mGoalState = Some(first);
    unit.unit.mHitPoints = 10;
    unit.rts.mObjectKind.mValue = crate::units::kinds::EE_OBJECT_COMPLEX_UNIT;
    unit.rts.mTile = Some(crate::ids::TilePos::new(0, 0));
    unit.push_owned_goal_queue(Box::new(EeUnitsGoalQueue { goals: vec![first.to_raw()], ..Default::default() }));
    let (key, handle) = world.units_mut().insert(unit, false);
    let points = [[0.; 3], [1.; 3], [2.; 3], [3.; 3]];
    let route = GroupPath { map: None, path: &points }.apply(&mut world, handle).unwrap();
    assert_eq!(route.original, Some(first.to_raw()));
    assert!(!route.keep_attack);
    assert_eq!(route.points, &points[3..]);
    world.units_mut().get_mut(key).unwrap().owned_goal_queue_mut(0).unwrap().goals[0] = replacement.to_raw();
    assert!(ResumeRoute { replaced: false }.apply(&mut world, handle));
    assert_eq!(world.units().get(key).unwrap().complex.mGoalState, Some(replacement));
    for (id, state) in [(first, 3), (replacement, 4)] {
        let Some(GoalKind::Location(l)) = world.goals().kind_state(id.to_raw()) else { panic!() };
        assert_eq!(l.group_path_state, state);
    }
    let unit = world.units_mut().get_mut(key).unwrap();
    unit.rts.mTileX = 5;
    unit.rts.mTileY = 6;
    assert!(!ResumeRoute { replaced: false }.apply(&mut world, handle));
}

#[test]
fn snapping_rechecks_the_current_goal_after_the_location_callback() {
    let mut world = crate::World::new();
    let goal = world.goals_mut().alloc(crate::units::location::GOAL_LOCATION, false, 0);
    let mut unit = Box::new(crate::world::Unit::new(true));
    unit.complex.mGoalState = Some(goal);
    unit.waypoints = Some(Box::default());
    let (id, handle) = world.units_mut().insert(unit, false);
    assert!(matches!(Snap::prepare(&world, handle, true), Snap::Ready(Some(_))));
    assert!(matches!(Snap::prepare(&world, handle, false), Snap::Ready(None)));
    let mut step = UnitStep::new(&mut world, handle, false);
    assert!(step.edit_path(PathEdit::Add { at: [4.1, 2., 0.], snap: true }));
    assert!(matches!(Snap::prepare(&world, handle, true), Snap::Location(_call)));
    // Resolving the location cleared the goal. The final waypoint still
    // snaps, but there is no goal left to receive PathTaken.
    world.units_mut().get_mut(id).unwrap().complex.mGoalState = None;
    let at = [4.5, 2.5, 1.];
    assert!(UnitStep::new(&mut world, handle, false).finish_snap(at, true).is_none());
    assert_eq!(world.units().get(id).unwrap().waypoints.as_deref().unwrap().back().unwrap().location, at);
}
