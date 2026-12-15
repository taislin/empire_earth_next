use super::*;
use crate::astar::continent_grid::EePoint;

fn ptr_of(m: &Modifier) -> *const c_void {
    handle(m) as *const c_void
}

#[test]
fn a_modifier_lives_until_its_last_reference() {
    let m = new(Kind::WallsDoNotBlock);
    assert_eq!(Arc::strong_count(&m), 1);
    let m2 = lookup(handle(&m)).unwrap();
    assert_eq!(Arc::strong_count(&m), 2);
    drop(m2);
    assert_eq!(Arc::strong_count(&m), 1);
    // null is no modifier
    assert!(lookup(0).is_none());
    assert!(TileModifier::resolve(&crate::World::new(), ptr::null()).is_none());
    assert_eq!(handle_of(None), 0);
    assert_eq!(handle_of(Some(&m)), handle(&m));
}

#[test]
fn the_attackable_modifier_drops_both_units_last() {
    let m = new(Kind::Attackable { unit: 0x10, target: 0x20, range_squared: 25.0 });
    let refs = m.refs.changes.clone();
    let m2 = lookup(handle(&m)).unwrap();
    drop(m2);
    assert!(refs.lock().unwrap().is_empty());
    // a goal's reference outlives the maker's
    let held = lookup(handle(&m)).unwrap();
    drop(m);
    assert!(refs.lock().unwrap().is_empty());
    drop(held);
    assert_eq!(*refs.lock().unwrap(), vec![(0x10, -1), (0x20, -1)]);
}

#[test]
fn attackable_modifiers_track_balanced_references_independently() {
    let a = new_attackable(0x10, 0x20);
    let b = new_attackable(0x10, 0x30);
    let first = a.refs.changes.clone();
    let second = b.refs.changes.clone();
    drop(a);
    assert_eq!(*first.lock().unwrap(), [(0x10, 1), (0x20, 1), (0x10, -1), (0x20, -1)]);
    assert_eq!(*second.lock().unwrap(), [(0x10, 1), (0x30, 1)]);
    drop(b);
    assert_eq!(*second.lock().unwrap(), [(0x10, 1), (0x30, 1), (0x10, -1), (0x30, -1)]);
}

#[test]
fn the_machine_types_modifiers_and_their_goals() {
    let g = Arc::new(Mutex::new(EeAStarPathGoalRec::new()));
    assert!(new_for_machine(1, false, &g).is_none());
    let plain = new_for_machine(2, false, &g).unwrap();
    let bounded = new_for_machine(0x10, true, &g).unwrap();
    assert_eq!(plain.kind, Kind::PlainSea);
    assert!(Arc::ptr_eq(plain.goal.lock().unwrap().as_ref().unwrap(), &g));
    assert!(plain.bounded_goal.lock().unwrap().is_none());
    assert_eq!(bounded.kind, Kind::BoundedSpace);
    assert!(Arc::ptr_eq(bounded.bounded_goal.lock().unwrap().as_ref().unwrap(), &g));
    // a plain modifier is no bounded one: the bounded goal's attach gets none
    let other = Arc::new(Mutex::new(EeAStarPathGoalRec::new()));
    assert!(plain.attach(&other, false));
    assert!(Arc::ptr_eq(plain.goal.lock().unwrap().as_ref().unwrap(), &other));
    assert!(!plain.attach(&other, true));
    assert!(bounded.attach(&other, true));
    assert!(Arc::ptr_eq(bounded.goal.lock().unwrap().as_ref().unwrap(), &other));
    assert!(Arc::ptr_eq(bounded.bounded_goal.lock().unwrap().as_ref().unwrap(), &other));
}

#[test]
fn the_flat_costs() {
    let query = |kind| TileModifier { modifier: new(kind), map: 0 };
    let a = query(Kind::Attackable { unit: 0, target: 0, range_squared: 0.0 });
    let w = query(Kind::WallsDoNotBlock);
    let p = query(Kind::WallPather);
    assert_eq!(a.cost(0, 0, 1, 1, 0, 0), 10);
    assert_eq!(w.cost(0, 0, 1, 0, 0, 0), 10);
    assert_eq!(w.cost(0, 0, 1, 1, 0, 0), 14);
    assert_eq!(p.cost(3, 3, 3, 4, 0, 0), 10);
    assert_eq!(p.cost(3, 3, 4, 4, 0, 0), 14);
    // the storm planners are no tile modifiers: the base's answers
    let r = query(Kind::StormRain);
    assert_eq!(r.cost(0, 0, 1, 1, 0, 0), 1);
    assert!(r.can_enter(7, 0, 0, false));
    assert!(!r.can_enter(0, 0, 0, false));
    assert!(r.modifier.kind.graph_can_enter(&crate::astar::graph_search::EeAStarGraphGoalRec::new(), 5, 0));
}

#[test]
fn the_attackable_modifier_moves_the_goal_onto_a_node_in_range() {
    let mut goal = EeAStarPathGoalRec::new();
    goal.destination = EePoint { x: 10, y: 10 };
    goal.goal = EePoint { x: 10, y: 10 };
    let g = Arc::new(Mutex::new(goal));
    let m = new(Kind::Attackable { unit: 0, target: 0, range_squared: 9.0 });
    m.attach(&g, false);
    m.attach(&g, true);
    assert!(m.check_node(None));
    assert!(!m.check_node(Some((14, 10))), "16 is out of range");
    assert_eq!(g.lock().unwrap().destination, EePoint { x: 10, y: 10 });
    assert!(m.check_node(Some((13, 10))), "9 is in range");
    assert_eq!(g.lock().unwrap().destination, EePoint { x: 13, y: 10 });
    assert_eq!(g.lock().unwrap().goal, EePoint { x: 13, y: 10 });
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
    assert_eq!(e.kind.save(&mut out), Some(SAVED_ENEMY_AVOIDANCE));
    assert_eq!((out.modifier_player, out.modifier_enemy, out.weights[4]), (3, 2, 1.5));
    out.modifier = SAVED_ENEMY_AVOIDANCE as i32;
    let back = from_saved(&out).unwrap();
    assert_eq!(back.kind, Kind::EnemyAvoidance(i));
    let r = new(Kind::StormSnow);
    assert_eq!(r.kind.save(&mut out), Some(SAVED_STORM_SNOW));
    let t = new(Kind::WallsDoNotBlock);
    assert_eq!(t.kind.save(&mut out), None, "a tile modifier is no route planner");
    for (kind, want) in [(2, Some(Kind::WallPlanner(Influence::default()))), (9, Some(Kind::StormRain)), (5, None)] {
        let s = EePathSavedGraph { modifier: kind, ..Default::default() };
        assert_eq!(from_saved(&s).map(|m| m.kind), want);
    }
}

#[test]
fn a_modifier_unregisters_without_borrowing_the_world_again() {
    let m = new(Kind::WallsDoNotBlock);
    let key = handle(&m);
    let registry = world_view::read_world(|world| world.path_modifiers.0.clone());
    assert!(registry.lock().unwrap().contains_key(&key));
    world_view::write_world(|_| drop(m));
    assert!(!registry.lock().unwrap().contains_key(&key));
    assert!(lookup(key).is_none());
}

#[test]
fn a_different_world_cannot_resolve_a_live_modifier() {
    let m = new(Kind::StormRain);
    let key = handle(&m);
    let other = crate::World::new();
    assert!(!other.path_modifiers.0.lock().unwrap().contains_key(&key));
    assert!(Arc::ptr_eq(&lookup(key).unwrap(), &m));
}

#[test]
fn tile_query_keeps_the_modifier_alive_only_in_its_own_world() {
    let m = new(Kind::WallsDoNotBlock);
    let handle = ptr_of(&m);
    let other = crate::World::new();
    assert!(TileModifier::resolve(&other, handle).is_none());
    let query = world_view::read_world(|w| TileModifier::resolve(w, handle)).unwrap();
    drop(m);
    assert_eq!(query.cost(0, 0, 1, 1, 0, 0), 14);
    assert!(lookup(handle as u64).is_some());
    drop(query);
    assert!(lookup(handle as u64).is_none());
}

#[test]
fn sector_costs_and_corner_links_use_the_same_area_table() {
    use crate::astar::cm::EeAStarCmTable::{PathSectors, PathSubSectors};
    use crate::astar::objects::AreaTable;
    use crate::astar::sector_rec::EeAStarSubSectorLink;
    let mut areas = AreaTable::new();
    let (_, a) = areas.alloc(PathSectors);
    let (_, b) = areas.alloc(PathSectors);
    let (_, from) = areas.alloc(PathSubSectors);
    let (_, to) = areas.alloc(PathSubSectors);
    areas.sub_mut(from).unwrap().rec.sector = a;
    areas.sub_mut(to).unwrap().rec.sector = a;
    assert_eq!(SectorStep::read(&areas, from, to).cost(), 1);
    areas.sub_mut(to).unwrap().rec.sector = b;
    areas.sector_mut(b).unwrap().center.x = 3;
    assert_eq!(SectorStep::read(&areas, from, to).cost(), 10);
    areas.sector_mut(b).unwrap().center.y = 4;
    assert_eq!(SectorStep::read(&areas, from, to).cost(), 14);

    let mut flags = [false; 17];
    areas.sub_mut(from).unwrap().rec.id = 7;
    areas.sub_mut(from).unwrap().rec.kind = 3;
    assert!(has_passable_link(&areas, &flags, areas.sub(to).unwrap(), from));
    areas.sub_mut(to).unwrap().rec.lists.insert_link(EeAStarSubSectorLink { id: 7, first: 0, second: from });
    assert!(!has_passable_link(&areas, &flags, areas.sub(to).unwrap(), from));
    flags[3] = true;
    assert!(has_passable_link(&areas, &flags, areas.sub(to).unwrap(), from));
}

#[test]
fn avoidance_penalizes_only_hostile_neighbors_and_only_once() {
    use crate::world::{view_tests::FakeWorld, Player};
    let mut world = FakeWorld::default();
    let mut player = Box::new(Player::new());
    let mut enemy = Box::new(Player::new());
    player.rts.mPlayerID = 1;
    player.saved.mEnemies[2] = 1;
    enemy.rts.mPlayerID = 2;
    world.rts.mPlayers[1] = std::ptr::from_mut(&mut *player).cast();
    world.rts.mPlayers[2] = std::ptr::from_mut(&mut *enemy).cast();
    let view = WorldView::fixture(&world);
    let mut table = crate::cp::influence::EeCpInfluence::new(90, 9, 3);
    let step =
        SectorStep { location: crate::astar::hull::EeHullPoint::new(18, 18), kind: 0, straight: false, other: true };
    table.add(1, 20, 19, 19);
    table.add(2, 30, 36, 18);
    assert_eq!(step.avoidance_cost(&view, &table, 9, 1), 14);
    table.add(2, 10, 9, 18);
    table.add(2, 15, 27, 27);
    assert_eq!(step.avoidance_cost(&view, &table, 9, 1), 364);
    assert_eq!(step.avoidance_cost(&view, &table, 0, 1), 14);
    assert_eq!(step.avoidance_cost(&view, &table, 9, 2), 14);
}

#[test]
fn storm_draws_follow_the_same_stream_as_weather_and_only_that_session() {
    let shaper = new_storm_shaper(AStarRect::default(), AStarRect::default(), 3, true, false);
    let (weather, query) = world_view::read_world(|w| {
        assert!(Arc::ptr_eq(&w.shared.environment.random, &w.shared.random));
        (w.shared.environment.clone(), TileModifier::resolve(w, ptr_of(&shaper)).unwrap())
    });
    let mut expected = ee_base::random::EeURandom { seed: weather.random.seed(), ..Default::default() };
    assert_eq!(weather.random.generate().to_bits(), expected.generate().to_bits());
    let other = crate::World::new();
    let accepted = query.with_view(|view| modifiers::ModView::random_at_most(view, 0.5));
    assert_eq!(accepted, expected.generate() <= 0.5);
    assert_eq!(weather.random.seed(), expected.seed);
    assert_eq!(other.shared.random.seed(), 1);
}
