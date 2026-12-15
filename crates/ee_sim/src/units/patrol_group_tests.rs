//! patrol_group.rs over a mock world: units on tiles, a file of words, a log of the world calls.

use std::collections::BTreeMap;

use super::*;
use crate::world::game_hooks::{with_world, with_world_mut};

const G: u64 = 0x1000;

#[test]
fn patrol_ids_are_independent_and_reset_with_the_world() {
    let mut a = crate::World::new();
    let mut b = crate::World::new();
    assert_eq!(a.patrol_groups_mut().take_id(), 0);
    assert_eq!(a.patrol_groups_mut().take_id(), 1);
    assert_eq!(b.patrol_groups_mut().take_id(), 0);
    a.clear();
    assert_eq!(a.patrol_groups_mut().take_id(), 0);
    assert_eq!(b.patrol_groups_mut().take_id(), 1);
}

#[derive(Default)]
struct Mock {
    points: BTreeMap<u64, Vec<u64>>,
    fields: BTreeMap<u64, GroupFields>,
    tiles: BTreeMap<u64, (i64, i64)>,
    groups: BTreeMap<u64, u64>,
    ids: BTreeMap<u64, u32>,
    next_unit: u64,
    log: Vec<String>,
    file: Vec<u32>,
    read_at: usize,
    fail_read_at: Option<usize>,
    refuse_select: Option<u64>,
    release_during_detach: Option<u64>,
}

impl Mock {
    fn new() -> Mock {
        Mock { next_unit: 0x100, ..Default::default() }
    }
    fn unit(&mut self, x: i64, y: i64) -> u64 {
        let u = self.next_unit;
        self.next_unit += 0x10;
        self.tiles.insert(u, (x, y));
        self.ids.insert(u, u as u32 + 7);
        u
    }
    fn with_points(&mut self, tiles: &[(i64, i64)]) -> Vec<u64> {
        let v: Vec<u64> = tiles.iter().map(|&(x, y)| self.unit(x, y)).collect();
        for &u in &v {
            self.groups.insert(u, G);
        }
        self.points.insert(G, v.clone());
        v
    }
}

impl Mock {
    fn save_snapshot(&mut self, group: u64) -> PatrolSave {
        PatrolSave {
            fields: self.fields(group),
            ids: self.points(group).into_iter().map(|u| self.ids[&u]).collect(),
            next_id: with_world(|w| w.patrol_groups().next_id),
        }
    }
}

impl PatrolGroupHost for Mock {
    fn points(&mut self, group: u64) -> Vec<u64> {
        self.points.get(&group).cloned().unwrap_or_default()
    }
    fn set_points(&mut self, group: u64, points: &[u64]) {
        self.points.insert(group, points.to_vec());
    }
    fn fields(&mut self, group: u64) -> GroupFields {
        self.fields.get(&group).copied().unwrap_or_default()
    }
    fn make_loop(&mut self, group: u64) {
        self.fields.entry(group).or_default().is_loop = true;
    }
    fn load_fields(&mut self, group: u64, fields: GroupFields, next_id_floor: u32) {
        crate::world::game_hooks::with_world_mut(|world| {
            let pg = world.patrol_groups_mut();
            pg.next_id = pg.next_id.max(next_id_floor);
        });
        self.fields.insert(group, fields);
    }
    fn unit_tile(&mut self, unit: u64) -> (i64, i64) {
        self.tiles[&unit]
    }
    fn distance_squared_to_tile(&mut self, unit: u64, x: i64, y: i64) -> f32 {
        let (ux, uy) = self.tiles[&unit];
        ((ux - x) * (ux - x) + (uy - y) * (uy - y)) as f32
    }
    fn tile_at(&mut self, x: f32, y: f32, probe: u64) -> (f32, bool) {
        let tile = (x as i64, y as i64);
        let has = probe != 0 && self.tiles.get(&probe) == Some(&tile);
        ((tile.0 + tile.1) as f32 * 0.5, has)
    }
    fn create_point(&mut self, group: u64, x: f32, y: f32, player: u32) -> u64 {
        let u = self.unit(x as i64, y as i64);
        self.groups.insert(u, group);
        self.log.push(format!("create {u:x} {x} {y} p{player}"));
        u
    }
    fn set_patrol_group(&mut self, unit: u64, group: u64) {
        self.groups.insert(unit, group);
        self.log.push(format!("group {unit:x} {group:x}"));
    }
    fn patrol_group_of(&mut self, unit: u64) -> u64 {
        self.groups.get(&unit).copied().unwrap_or(0)
    }
    fn kill_unit(&mut self, unit: u64, kill: bool) {
        self.log.push(format!("kill {unit:x} {kill}"));
    }
    fn remove_from_player(&mut self, unit: u64, group: u64) {
        self.log.push(format!("remove {unit:x} {group:x}"));
    }
    fn try_select(&mut self, player: u64, unit: u64, flag: bool) -> bool {
        self.log.push(format!("select {player:x} {unit:x} {flag}"));
        self.refuse_select != Some(unit)
    }
    fn find_unit(&mut self, id: u32) -> u64 {
        self.ids.iter().find(|(_, &i)| i == id).map(|(&u, _)| u).unwrap_or(0)
    }
    fn live_state(&mut self, major: u32, minor: u32) -> bool {
        (major, minor) >= (0, 254)
    }
    fn write_u32(&mut self, value: u32) -> i32 {
        self.file.push(value);
        0
    }
    fn write_bool(&mut self, value: bool) -> i32 {
        self.file.push(value as u32);
        0
    }
    fn read_u32(&mut self, value: &mut u32) -> i32 {
        if self.fail_read_at == Some(self.read_at) || self.read_at >= self.file.len() {
            return 5;
        }
        *value = self.file[self.read_at];
        self.read_at += 1;
        0
    }
    fn read_bool(&mut self, value: &mut bool) -> i32 {
        let mut v = 0;
        let r = self.read_u32(&mut v);
        if r == 0 {
            *value = v != 0;
        }
        r
    }
}

#[test]
fn nearest_takes_the_first_of_equals() {
    let mut m = Mock::new();
    let p = m.with_points(&[(10, 10), (2, 2), (4, 0), (0, 4)]);
    assert_eq!(nearest(G, 2, 2, &mut m), p[1]);
    // (4,0) and (0,4) are equally near (2,2)... from (2,2) itself p[1]; from (2,0): (4,0) at 4, (2,2) at 4: first
    assert_eq!(nearest(G, 2, 0, &mut m), p[1]);
    assert_eq!(nearest(0x9999, 0, 0, &mut m), 0);
}

#[test]
fn next_and_previous_wrap_by_loop() {
    let mut m = Mock::new();
    let p = m.with_points(&[(0, 0), (5, 0), (9, 0)]);
    assert_eq!(next(G, 0, &mut m), p[0]);
    assert_eq!(next(G, p[0], &mut m), p[1]);
    assert_eq!(next(G, p[2], &mut m), 0);
    assert_eq!(previous(G, p[0], &mut m), 0);
    assert_eq!(previous(G, p[2], &mut m), p[1]);
    m.fields.insert(G, GroupFields { is_loop: true, ..Default::default() });
    assert_eq!(next(G, p[2], &mut m), p[0]);
    assert_eq!(previous(G, p[0], &mut m), p[2]);
    // a unit not on the route: its nearest point's index
    let stray = m.unit(8, 1);
    assert_eq!(index_of(G, stray, &mut m), 2);
    assert_eq!(next(G, stray, &mut m), p[0]);
    assert_eq!(previous(G, stray, &mut m), p[1]);
}

#[test]
fn one_point_patrol_returns_to_its_point() {
    let mut m = Mock::new();
    let p = m.with_points(&[(3, 3)]);
    assert_eq!(next(G, p[0], &mut m), p[0]);
    assert_eq!(previous(G, p[0], &mut m), 0);
    assert_eq!(last(G, &mut m), p[0]);
}

#[test]
fn add_point_appends_or_closes_the_loop() {
    let mut m = Mock::new();
    add_point(G, 3.7, 4.2, 2, &mut m);
    add_point(G, 6.0, 1.0, 2, &mut m);
    assert_eq!(m.points[&G].len(), 2);
    assert!(!m.fields(G).is_loop);
    add_point(G, 3.1, 4.9, 2, &mut m);
    assert_eq!(m.points[&G].len(), 2);
    assert!(m.fields(G).is_loop);
    assert_eq!(m.log[0], format!("create {:x} 3.7 4.2 p2", m.points[&G][0]));
}

#[test]
fn insert_goes_after_the_given_point() {
    let mut m = Mock::new();
    let p = m.with_points(&[(0, 0), (5, 0)]);
    insert_point_at(G, 2.0, 0.0, 1, p[0], &mut m);
    let v = m.points[&G].clone();
    assert_eq!(v.len(), 3);
    assert_eq!(v[0], p[0]);
    assert_eq!(v[2], p[1]);
    assert_eq!(m.tiles[&v[1]], (2, 0));
    append_point(G, [7.0, 0.0, 0.0], 1, &mut m);
    assert_eq!(m.tiles[m.points[&G].last().unwrap()], (7, 0));
}

#[test]
fn remove_releases_the_empty_group() {
    let mut m = Mock::new();
    let p = m.with_points(&[(0, 0), (5, 0)]);
    remove_unit(G, p[0], &mut m);
    assert!(m.log.is_empty());
    remove_unit(G, p[1], &mut m);
    assert_eq!(m.log, vec![format!("remove {:x} {G:x}", p[1])]);
}

#[test]
fn set_points_kills_adds_and_orders() {
    let mut m = Mock::new();
    let p = m.with_points(&[(0, 0), (5, 0), (9, 9)]);
    set_points(G, &[(9, 9), (1, 1), (0, 0)], 3, &mut m);
    let v = m.points[&G].clone();
    assert_eq!(v.len(), 3);
    assert_eq!(v[0], p[2]);
    assert_eq!(m.tiles[&v[1]], (1, 1));
    assert_eq!(v[2], p[0]);
    assert!(m.fields(G).is_loop);
    assert_eq!(m.log[0], format!("group {:x} 0", p[1]));
    assert_eq!(m.log[1], format!("kill {:x} true", p[1]));
}

#[test]
fn destroy_detaches_and_kills_every_point() {
    let mut m = Mock::new();
    let p = m.with_points(&[(0, 0), (5, 0)]);
    destroy(G, &mut m);
    assert!(m.points[&G].is_empty());
    assert_eq!(
        m.log,
        vec![
            format!("group {:x} 0", p[0]),
            format!("kill {:x} false", p[0]),
            format!("group {:x} 0", p[1]),
            format!("kill {:x} false", p[1]),
        ]
    );
}

#[test]
fn select_stops_at_the_first_refusal() {
    let mut m = Mock::new();
    let p = m.with_points(&[(0, 0), (5, 0), (6, 0)]);
    m.refuse_select = Some(p[1]);
    select(G, 0x77, true, &mut m);
    assert_eq!(m.log.len(), 2);
}

#[test]
fn a_broken_patrol_archive_preserves_read_ids_and_reserves_its_number() {
    let mut groups = PatrolGroups::new();
    for fail in 0..=6 {
        let mut host = Mock::new();
        host.file = vec![88, 2, 23, 44, 1, 1, 77];
        host.fail_read_at = Some(fail);
        let (handle, result) = RestoredRoute::read(GroupFields::default(), 0, 254, &mut host).install(&mut groups);
        assert_eq!(result, 5);
        assert_eq!(groups.next_id, fail as u32 + 1);
        let record = groups.get_raw(handle).unwrap();
        assert_eq!(record.fields.id, if fail == 0 { 0 } else { 88 });
        assert_eq!(record.points, [23, 44][..fail.saturating_sub(2).min(2)]);
        assert_eq!(record.refs, 1);
    }
}

#[test]
fn a_town_patrol_has_a_reference_for_each_owner_and_is_appended_in_order() {
    use crate::units::player_lists::PlayerList;
    let mut world = crate::World::new();
    let mut player = Box::new(crate::world::Player::new());
    player.lists = Some(Box::default());
    let handle = world.register_unplaced_player(player);
    let first = TownPatrol(handle).attach(&mut world);
    let second = TownPatrol(handle).attach(&mut world);
    let lists = world.player_by_handle(handle).unwrap().lists.as_deref().unwrap();
    assert_eq!(lists[PlayerList::Patrols], [first.to_raw(), second.to_raw()]);
    let route = world.patrol_groups().get(second).unwrap();
    assert_eq!(route.id(), 1);
    assert!(route.is_town_patrol());
    assert_eq!(route.refs, 2);
}

#[test]
fn a_unit_holds_the_lone_patrol_allocated_for_its_staged_owner() {
    use crate::units::cu_records::Change;
    let mut world = crate::World::new();
    let mut owner = Box::new(crate::world::Player::new());
    owner.rts.mPlayerID = 7;
    let player = world.register_unplaced_player(owner);
    let (group, id) = NewLone(player).allocate(&mut world);
    assert_eq!(id, 7);
    let (unit, handle) = world.units_mut().insert(Box::new(crate::world::Unit::new(true)), false);
    Change::PatrolGroup(group).apply(&mut world, handle);
    assert_eq!(world.units().get(unit).unwrap().complex.mPatrolGroup, PatrolGroupId::from_raw(group));
    assert_eq!(world.patrol_groups().get_raw(group).unwrap().refs, 2);
}

#[test]
fn a_patrol_save_resolves_all_ids_and_the_counter_in_its_own_world() {
    let mut world = crate::World::new();
    let group = new_group_in(world.patrol_groups_mut());
    let mut unit = Box::new(crate::world::Unit::new(false));
    unit.rts.mUnitID = 99;
    let (_, handle) = world.units_mut().insert(unit, false);
    world.patrol_groups_mut().get_raw_mut(group).unwrap().points = vec![handle, 0, handle];
    let route = world.patrol_groups().get_raw(group).unwrap();
    let saved = route.snapshot(&world);
    assert_eq!(saved.ids, [99, 0, 99]);
    assert_eq!(saved.next_id, 1);
    assert_eq!(saved.fields.id, 0);
}

#[test]
fn save_load_repair_round_trip_and_the_id_counter() {
    crate::world::game_hooks::with_world_mut(|world| super::super::ffi::set_clearing_in(world, false));
    let mut m = Mock::new();
    for expected in 0..2 {
        let handle = with_world_mut(|w| new_group_in(w.patrol_groups_mut()));
        assert_eq!(with_world(|w| w.patrol_groups().get_raw(handle).unwrap().id()), expected);
        assert!(dereference(handle, &mut m));
    }
    let p = m.with_points(&[(0, 0), (5, 0)]);
    m.fields.insert(G, GroupFields { id: 9, is_loop: true, is_town_patrol: true });
    assert_eq!(save(m.save_snapshot(G), 0, 254, &mut m), 0);
    assert_eq!(m.file, vec![9, 2, m.ids[&p[0]], m.ids[&p[1]], 1, 1, 2]);
    // the old format: no town flag, no counter
    let mut old = Mock::new();
    old.points.insert(G, Vec::new());
    old.fields.insert(G, GroupFields { id: 4, ..Default::default() });
    assert_eq!(save(old.save_snapshot(G), 0, 253, &mut old), 0);
    assert_eq!(old.file, vec![4, 0, 0]);

    let words = m.file.clone();
    let mut l = Mock::new();
    let a = l.unit(0, 0);
    let b = l.unit(5, 0);
    l.ids.insert(a, words[2]);
    l.ids.insert(b, words[3]);
    l.file = words;
    l.file[6] = 40;
    assert_eq!(load(G, 0, 254, &mut l), 0);
    assert_eq!(l.fields(G), GroupFields { id: 9, is_loop: true, is_town_patrol: true });
    assert_eq!(with_world(|w| w.patrol_groups().next_id), 40);
    let next = with_world_mut(|w| new_group_in(w.patrol_groups_mut()));
    assert_eq!(with_world(|w| w.patrol_groups().get_raw(next).unwrap().id()), 40);
    assert!(dereference(next, &mut m));
    assert_eq!(l.points[&G], vec![u64::from(l.ids[&a]), u64::from(l.ids[&b])]);
    assert_eq!(repair_pointers(G, &mut l), 0);
    assert_eq!(l.points[&G], vec![a, b]);
    assert_eq!(l.groups[&a], G);
    // a saved id with no unit: 3, the points before it kept
    let mut r = Mock::new();
    let c = r.unit(0, 0);
    r.points.insert(G, vec![u64::from(r.ids[&c]), 12345]);
    assert_eq!(repair_pointers(G, &mut r), 3);
    assert_eq!(r.points[&G], vec![c]);
    // a read error stops the load
    let mut e = Mock::new();
    e.file = vec![1, 3, 10, 11, 12, 0];
    e.fail_read_at = Some(3);
    assert_eq!(load(G, 0, 254, &mut e), 5);
    assert_eq!(e.points[&G].len(), 1);
    crate::world::game_hooks::with_world_mut(|world| super::super::ffi::set_clearing_in(world, false));
}

#[test]
fn the_walk_over_two_points() {
    let mut m = Mock::new();
    let p = m.with_points(&[(0, 0), (5, 0)]);
    assert_eq!(next(G, p[0], &mut m), p[1]);
    assert_eq!(index_of(G, p[1], &mut m), 1);
    assert_eq!(nearest(G, 4, 1, &mut m), p[1]);
    assert_eq!(last(G, &mut m), p[1]);
}

/// A host whose groups are the state objects (the game's Ffi's side for points and fields), the world calls the
/// mock's.
struct ObjectHost(Mock);

impl PatrolGroupHost for ObjectHost {
    fn points(&mut self, group: u64) -> Vec<u64> {
        with_world(|w| w.patrol_groups().get_raw(group).unwrap().points.clone())
    }
    fn set_points(&mut self, group: u64, points: &[u64]) {
        set_group_points(group, points)
    }
    fn take_points(&mut self, group: u64) -> Vec<u64> {
        TakePoints(group).apply()
    }
    fn remove_point(&mut self, group: u64, unit: u64) -> bool {
        RemovePoint { group, unit }.apply()
    }
    fn close_route(&mut self, group: u64, points: &[u64]) {
        SetPoints { group, points: Some(points), close: true }.apply();
    }
    fn fields(&mut self, group: u64) -> GroupFields {
        with_world(|w| w.patrol_groups().get_raw(group).unwrap().fields)
    }
    fn make_loop(&mut self, group: u64) {
        SetPoints { group, points: None, close: true }.apply();
    }
    fn load_fields(&mut self, group: u64, fields: GroupFields, next_id_floor: u32) {
        LoadFields { group, fields, floor: next_id_floor }.apply();
    }
    fn unit_tile(&mut self, unit: u64) -> (i64, i64) {
        self.0.unit_tile(unit)
    }
    fn distance_squared_to_tile(&mut self, unit: u64, x: i64, y: i64) -> f32 {
        self.0.distance_squared_to_tile(unit, x, y)
    }
    fn tile_at(&mut self, x: f32, y: f32, probe: u64) -> (f32, bool) {
        self.0.tile_at(x, y, probe)
    }
    fn create_point(&mut self, group: u64, x: f32, y: f32, player: u32) -> u64 {
        self.0.create_point(group, x, y, player)
    }
    fn set_patrol_group(&mut self, unit: u64, group: u64) {
        if let Some(route) = self.0.release_during_detach.take() {
            assert_eq!(group, 0);
            assert_eq!(with_world(|w| w.patrol_groups().get_raw(route).unwrap().points.clone()), [unit]);
            assert!(!dereference(route, self));
            assert_eq!(with_world(|w| w.patrol_groups().get_raw(route).unwrap().points.clone()), [unit]);
        }
        self.0.set_patrol_group(unit, group)
    }
    fn patrol_group_of(&mut self, unit: u64) -> u64 {
        self.0.patrol_group_of(unit)
    }
    fn kill_unit(&mut self, unit: u64, kill: bool) {
        self.0.kill_unit(unit, kill)
    }
    fn remove_from_player(&mut self, unit: u64, group: u64) {
        self.0.remove_from_player(unit, group)
    }
    fn try_select(&mut self, player: u64, unit: u64, flag: bool) -> bool {
        self.0.try_select(player, unit, flag)
    }
    fn find_unit(&mut self, id: u32) -> u64 {
        self.0.find_unit(id)
    }
    fn live_state(&mut self, major: u32, minor: u32) -> bool {
        self.0.live_state(major, minor)
    }
    fn write_u32(&mut self, value: u32) -> i32 {
        self.0.write_u32(value)
    }
    fn write_bool(&mut self, value: bool) -> i32 {
        self.0.write_bool(value)
    }
    fn read_u32(&mut self, value: &mut u32) -> i32 {
        self.0.read_u32(value)
    }
    fn read_bool(&mut self, value: &mut bool) -> i32 {
        self.0.read_bool(value)
    }
}

#[test]
fn the_group_object_counts_references_and_kills_its_points_last() {
    let mut host = ObjectHost(Mock::new());
    let group = with_world_mut(|w| new_group_in(w.patrol_groups_mut()));
    let f = with_world(|w| w.patrol_groups().get_raw(group).unwrap().fields);
    assert!(!f.is_loop && !f.is_town_patrol);
    add_point(group, 3.5, 4.5, 1, &mut host);
    add_point(group, 6.5, 7.5, 1, &mut host);
    assert_eq!(with_world(|w| w.patrol_groups().get_raw(group).unwrap().points.clone()).len(), 2);
    reference(group);
    assert!(!dereference(group, &mut host));
    let log_before = host.0.log.len();
    // the last reference: the destructor's body detaches and kills both points, then the object goes
    assert!(dereference(group, &mut host));
    assert_eq!(host.0.log.len() - log_before, 4);
}

#[test]
fn a_reference_given_back_during_the_body_wraps() {
    let mut host = ObjectHost(Mock::new());
    let group = with_world_mut(|w| new_group_in(w.patrol_groups_mut()));
    reference(group);
    let point = host.0.unit(3, 4);
    set_group_points(group, &[point]);
    host.0.release_during_detach = Some(group);
    assert!(!dereference(group, &mut host));
    assert!(dereference(group, &mut host));
    assert!(host.0.release_during_detach.is_none());
    assert!(with_world(|w| w.patrol_groups().get_raw(group).is_none()));
}

#[test]
fn a_truncated_counter_keeps_loaded_flags_without_advancing_ids() {
    crate::world::game_hooks::with_world_mut(|world| super::super::ffi::set_clearing_in(world, false));
    let group = with_world_mut(|w| new_group_in(w.patrol_groups_mut()));
    let mut host = ObjectHost(Mock::new());
    host.0.file = vec![22, 0, 1, 1, 65];
    host.0.fail_read_at = Some(4);
    assert_eq!(load(group, 0, 254, &mut host), 5);
    assert_eq!(with_world(|w| w.patrol_groups().next_id), 1);
    assert_eq!(with_world(|w| w.patrol_groups().get_raw(group).unwrap().id()), 22);
    assert!(with_world(|w| w.patrol_groups().get_raw(group).unwrap().is_town_patrol()));
    for (saved, expected) in [(65, 65), (3, 65)] {
        let mut loader = ObjectHost(Mock::new());
        loader.0.file = vec![23, 0, 0, 0, saved];
        assert_eq!(load(group, 0, 254, &mut loader), 0);
        assert_eq!(with_world(|w| w.patrol_groups().next_id), expected);
        assert!(!with_world(|w| w.patrol_groups().get_raw(group).unwrap().is_town_patrol()));
    }
    assert!(dereference(group, &mut host));
    crate::world::game_hooks::with_world_mut(|world| super::super::ffi::set_clearing_in(world, false));
}

#[test]
fn closest_world_point_keeps_the_first_equal_distance() {
    let mut world = crate::World::new();
    let mut point = |x| {
        let mut unit = Box::new(crate::world::Unit::new(true));
        unit.physical_model.location.m[0][3] = x;
        unit.physical_model.location.m[1][3] = -3.0;
        world.units_mut().insert(unit, true).1
    };
    let (a, b) = (point(3.0), point(5.0));
    let mut route = EeUnitsPatrolGroup::default();
    assert_eq!(route.closest(world.units(), [4, -3]), 0);
    route.points.extend([a, b]);
    assert_eq!(route.closest(world.units(), [4, -3]), a);
    assert_eq!(route.closest(world.units(), [6, -3]), b);
    let mut off_route = Box::new(crate::world::Unit::new(true));
    off_route.rts.mTileX = 4;
    off_route.rts.mTileY = -3;
    let off_route = world.units_mut().insert(off_route, true).1;
    assert_eq!(route.neighbor(world.units(), off_route, Direction::Next), b);
    assert_eq!(route.neighbor(world.units(), off_route, Direction::Previous), 0);
    route.fields.is_loop = true;
    assert_eq!(route.neighbor(world.units(), off_route, Direction::Previous), b);
    assert_eq!(route.neighbor(world.units(), b, Direction::Next), a);
    route.points.reverse();
    assert_eq!(route.closest(world.units(), [4, -3]), b);
}

#[test]
fn insertion_uses_the_order_after_creation_and_returns_only_requested_snapshots() {
    let mut world = crate::World::new();
    let group = new_group_in(world.patrol_groups_mut());
    let route = world.patrol_groups_mut().get_raw_mut(group).unwrap();
    route.fields.is_loop = true;
    route.points = vec![9, 12, 15];
    let snapshot = InsertPoint { group, after: 12, unit: 13, editing: true }.apply_in(&mut world).unwrap();
    assert_eq!(snapshot.points, [9, 12, 13, 15]);
    assert!(snapshot.fields.is_loop);
    assert!(InsertPoint { group, after: 0, unit: 21, editing: false }.apply_in(&mut world).is_none());
    assert_eq!(world.patrol_groups().get_raw(group).unwrap().points(), [9, 12, 13, 15, 21]);
    assert_eq!(snapshot.points, [9, 12, 13, 15]);
}

#[test]
fn only_the_selected_patrol_is_retained() {
    let mut host = ObjectHost(Mock::new());
    let first = with_world_mut(|w| new_group_in(w.patrol_groups_mut()));
    let other = with_world_mut(|w| new_group_in(w.patrol_groups_mut()));
    assert_eq!(reference_matching(|_| None), None);
    let chosen = reference_matching(|w| {
        assert!(w.patrol_groups().get_raw(first).is_some());
        PatrolGroupId::from_raw(other)
    });
    assert_eq!(chosen.map(PatrolGroupId::to_raw), Some(other));
    assert!(dereference(first, &mut host));
    assert!(!dereference(other, &mut host));
    assert!(dereference(other, &mut host));
}

#[test]
fn outgoing_patrol_ids_survive_until_the_last_unit_is_released() {
    let mut host = ObjectHost(Mock::new());
    crate::world::game_hooks::with_world_mut(|world| super::super::ffi::set_clearing_in(world, false));
    let first = with_world_mut(|w| new_group_in(w.patrol_groups_mut()));
    crate::world::game_hooks::with_world_mut(|world| super::super::ffi::set_clearing_in(world, true));
    let last = with_world_mut(|w| new_group_in(w.patrol_groups_mut()));
    assert_eq!(with_world(|w| w.patrol_groups().get_raw(first).unwrap().id()), 0);
    assert_eq!(with_world(|w| w.patrol_groups().get_raw(last).unwrap().id()), 1);
    assert!(dereference(first, &mut host));
    assert!(dereference(last, &mut host));
    crate::world::game_hooks::with_world_mut(|world| super::super::ffi::set_clearing_in(world, false));
    let incoming = with_world_mut(|w| new_group_in(w.patrol_groups_mut()));
    assert_eq!(with_world(|w| w.patrol_groups().get_raw(incoming).unwrap().id()), 0);
    assert!(dereference(incoming, &mut host));
}

#[test]
fn route_edits_stay_with_their_own_arena_even_when_handles_match() {
    let mut first = crate::World::new();
    let mut second = crate::World::new();
    let group = new_group_in(first.patrol_groups_mut());
    assert_eq!(group, new_group_in(second.patrol_groups_mut()));
    let id = PatrolGroupId::from_raw(group).unwrap();
    SetPoints { group, points: Some(&[8, 11, 8]), close: true }.apply_in(&mut first);
    assert!(!RemovePoint { group, unit: 8 }.apply_in(&mut first));
    let route = first.patrol_groups().get(id).unwrap();
    assert!(route.is_loop());
    assert_eq!(route.points(), &[11, 8]);
    let route = second.patrol_groups().get(id).unwrap();
    assert!(!route.is_loop());
    assert!(route.points().is_empty());
    assert_eq!(ReleaseRoute(id).apply_in(&mut first), Some(vec![11, 8]));
    assert_eq!(first.patrol_groups().get(id).unwrap().points(), &[11, 8]);
    RetireRoute(id).apply_in(&mut first);
    assert!(first.patrol_groups().get(id).is_none());
    assert_eq!(ReleaseRoute(id).apply_in(&mut second), Some(Vec::new()));
    assert!(second.patrol_groups().get(id).is_none());
}

#[test]
fn repairing_patrol_ids_uses_the_units_player_and_retains_only_the_match() {
    use crate::units::dop_records::{RecordUpdate, RestorePatrol};
    use crate::units::player_lists::PlayerList;
    use crate::units::rec;
    use crate::world::Unit;
    use crate::World;
    let mut world = World::new();
    let id = crate::ids::PlayerId::new(3).unwrap();
    let mut owner = Box::new(crate::world::Player::new());
    owner.lists = Some(Box::default());
    let first = new_group_in(world.patrol_groups_mut());
    let second = new_group_in(world.patrol_groups_mut());
    owner.lists.as_mut().unwrap()[PlayerList::Patrols].extend([0, first, second]);
    world.set_player(id, owner);
    let mut unit = Box::new(Unit::new(true));
    unit.rts.mPlayer = Some(id);
    unit.pending_load_refs_mut().patrol_group = 1;
    let (_, target) = world.units_mut().insert(unit, false);
    assert_eq!(RestorePatrol(7).apply(&mut world, target), 7);
    assert_eq!(rec::unit_in(&world, target).unwrap().complex.mPatrolGroup, PatrolGroupId::from_raw(second));

    for (saved, expected) in [(0, 3), (7, 3), (u32::MAX, 7)] {
        rec::unit_mut_in(&mut world, target).unwrap().pending_load_refs_mut().patrol_group = saved;
        assert_eq!(RestorePatrol(7).apply(&mut world, target), expected);
        assert!(rec::unit_in(&world, target).unwrap().complex.mPatrolGroup.is_none());
    }

    assert_eq!(world.patrol_groups().get_raw(first).unwrap().refs, 1);
    assert_eq!(world.patrol_groups().get_raw(second).unwrap().refs, 2);
}
