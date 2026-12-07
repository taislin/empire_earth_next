use super::*;
use crate::astar::continent_grid::EePoint;

fn ptr_of(m: &Modifier) -> *const c_void {
    handle(m) as *const c_void
}

#[test]
fn a_modifier_lives_until_its_last_reference() {
    let m = new(Kind::WallsDoNotBlock);
    assert_eq!(Rc::strong_count(&m), 1);
    let m2 = clone_from_handle(ptr_of(&m)).unwrap();
    assert_eq!(Rc::strong_count(&m), 2);
    drop(m2);
    assert_eq!(Rc::strong_count(&m), 1);
    // null is no modifier
    assert!(clone_from_handle(ptr::null()).is_none());
    assert!(with_handle(ptr::null(), |_| ()).is_none());
    assert_eq!(handle_of(None), 0);
    assert_eq!(handle_of(Some(&m)), handle(&m));
}

#[test]
fn the_attackable_modifier_drops_both_units_last() {
    cpp::UNIT_REFS.with(|r| r.borrow_mut().clear());
    let m = new(Kind::Attackable { unit: 0x10, target: 0x20, range_squared: 25.0 });
    let m2 = clone_from_handle(ptr_of(&m)).unwrap();
    drop(m2);
    assert!(cpp::UNIT_REFS.with(|r| r.borrow().is_empty()));
    // a goal's reference outlives the maker's
    let held = clone_from_handle(ptr_of(&m)).unwrap();
    drop(m);
    assert!(cpp::UNIT_REFS.with(|r| r.borrow().is_empty()));
    drop(held);
    assert_eq!(cpp::UNIT_REFS.with(|r| r.borrow().clone()), vec![(0x10, -1), (0x20, -1)]);
}

#[test]
fn the_machine_types_modifiers_and_their_goals() {
    let g = Rc::new(RefCell::new(EeAStarPathGoalRec::new()));
    assert!(new_for_machine(1, false, &g).is_none());
    let plain = new_for_machine(2, false, &g).unwrap();
    let bounded = new_for_machine(0x10, true, &g).unwrap();
    assert_eq!(plain.kind, Kind::PlainSea);
    assert!(Rc::ptr_eq(plain.goal.borrow().as_ref().unwrap(), &g));
    assert!(plain.bounded_goal.borrow().is_none());
    assert_eq!(bounded.kind, Kind::BoundedSpace);
    assert!(Rc::ptr_eq(bounded.bounded_goal.borrow().as_ref().unwrap(), &g));
    // a plain modifier is no bounded one: the bounded goal's attach gets none
    let other = Rc::new(RefCell::new(EeAStarPathGoalRec::new()));
    assert!(plain.attach(&other, false));
    assert!(Rc::ptr_eq(plain.goal.borrow().as_ref().unwrap(), &other));
    assert!(!plain.attach(&other, true));
    assert!(bounded.attach(&other, true));
    assert!(Rc::ptr_eq(bounded.goal.borrow().as_ref().unwrap(), &other));
    assert!(Rc::ptr_eq(bounded.bounded_goal.borrow().as_ref().unwrap(), &other));
}

#[test]
fn the_flat_costs() {
    let a = new(Kind::Attackable { unit: 0, target: 0, range_squared: 0.0 });
    let w = new(Kind::WallsDoNotBlock);
    let p = new(Kind::WallPather);
    assert_eq!(a.cost(0, 0, 1, 1, 0, 0), 10);
    assert_eq!(w.cost(0, 0, 1, 0, 0, 0), 10);
    assert_eq!(w.cost(0, 0, 1, 1, 0, 0), 14);
    assert_eq!(p.cost(3, 3, 3, 4, 0, 0), 10);
    assert_eq!(p.cost(3, 3, 4, 4, 0, 0), 14);
    // the storm planners are no tile modifiers: the base's answers
    let r = new(Kind::StormRain);
    assert_eq!(r.cost(0, 0, 1, 1, 0, 0), 1);
    assert!(r.can_enter(7, 0, 0, false));
    assert!(!r.can_enter(0, 0, 0, false));
    assert!(r.graph_can_enter(&crate::astar::graph_search::EeAStarGraphGoalRec::new(), 5, 0));
}

#[test]
fn the_attackable_modifier_moves_the_goal_onto_a_node_in_range() {
    let mut goal = EeAStarPathGoalRec::new();
    goal.destination = EePoint { x: 10, y: 10 };
    goal.goal = EePoint { x: 10, y: 10 };
    let g = Rc::new(RefCell::new(goal));
    let m = new(Kind::Attackable { unit: 0, target: 0, range_squared: 9.0 });
    m.attach(&g, false);
    m.attach(&g, true);
    assert!(m.check_node(None));
    assert!(!m.check_node(Some((14, 10))), "16 is out of range");
    assert_eq!(g.borrow().destination, EePoint { x: 10, y: 10 });
    assert!(m.check_node(Some((13, 10))), "9 is in range");
    assert_eq!(g.borrow().destination, EePoint { x: 13, y: 10 });
    assert_eq!(g.borrow().goal, EePoint { x: 13, y: 10 });
    // the plain bounded ones only test for the end
    let s = new(Kind::BoundedSea);
    assert!(s.check_node(None));
    assert!(!s.check_node(Some((1, 1))));
    let storm = new(Kind::Storm(StormShaper { max_steps: 0, ..Default::default() }));
    assert!(storm.check_node(Some((1, 1))), "no steps left");
}

#[test]
fn the_squared_distance_is_two_float_terms() {
    assert_eq!(distance_squared_f(0, 0, 3, 4), 25.0);
    assert_eq!(distance_squared_f(-2, 5, 1, 1), 25.0);
    // large terms each rounded to a float before the sum
    assert_eq!(distance_squared_f(0, 0, 16_777_217, 0), 16_777_217i64.pow(2) as i32 as f32);
}

#[test]
fn the_saved_route_planners_come_back() {
    let mut out = EePathSavedGraph::default();
    let mut i = Influence { player: 3, enemy: 2, ..Default::default() };
    i.weights[4] = 1.5;
    let e = new(Kind::EnemyAvoidance(i));
    assert_eq!(e.save(&mut out), Some(SAVED_ENEMY_AVOIDANCE));
    assert_eq!((out.modifier_player, out.modifier_enemy, out.weights[4]), (3, 2, 1.5));
    out.modifier = SAVED_ENEMY_AVOIDANCE as i32;
    let back = from_saved(&out).unwrap();
    assert_eq!(back.kind, Kind::EnemyAvoidance(i));
    let r = new(Kind::StormSnow);
    assert_eq!(r.save(&mut out), Some(SAVED_STORM_SNOW));
    let t = new(Kind::WallsDoNotBlock);
    assert_eq!(t.save(&mut out), None, "a tile modifier is no route planner");
    for (kind, want) in [(2, Some(Kind::WallPlanner(Influence::default()))), (9, Some(Kind::StormRain)), (5, None)] {
        let s = EePathSavedGraph { modifier: kind, ..Default::default() };
        assert_eq!(from_saved(&s).map(|m| m.kind), want);
    }
}
