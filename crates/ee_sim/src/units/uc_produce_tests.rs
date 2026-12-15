use super::*;
use std::collections::BTreeMap;

#[derive(Default)]
struct Mock {
    orders: Vec<u64>,
    reads: usize,
    buildings: Vec<(u64, u64)>,
    current: u64,
    starts: Vec<(u64, u32)>,
    gather: Vec<(u64, u64, u64)>,
    edits: Vec<(u64, UnitEdit)>,
    garrison: Vec<(u64, u64)>,
    stopped_effects: Vec<u64>,
    handed: Vec<(u64, u64)>,
    changed: Vec<u64>,
    limit: i32,
    population: i32,
    aircraft: bool,
    loaded: Vec<(u64, u64)>,
    free_checks: usize,
    lines: Vec<(u64, [i32; 2])>,
    moved: Vec<(u64, [f32; 3])>,
    coords: [i32; 2],
    queued: u64,
    targets: BTreeMap<u64, u64>,
    goal_kinds: BTreeMap<u64, u8>,
    created: Vec<(u64, u64)>,
    aligned: Vec<u64>,
    cloaked: Vec<u64>,
    sounds: Vec<(u64, u64)>,
    finds: Vec<FindPlacement>,
    classes: BTreeMap<u64, crate::units::uc_create::ClassProfile>,
    docks: Vec<bool>,
    placed: bool,
    standable: Vec<(i32, i32)>,
}

impl Mock {
    fn with_coords(mut self, x: i32, y: i32) -> Self {
        self.coords = [x, y];
        self
    }
    fn with_first_goal(mut self, goal: u64) -> Self {
        self.queued = goal;
        self
    }
    fn with_target(mut self, goal: u64, target: u64) -> Self {
        self.targets.insert(goal, target);
        self
    }
    fn with_goal_kind(mut self, goal: u64, kind: u8) -> Self {
        self.goal_kinds.insert(goal, kind);
        self
    }
    fn aircraft(mut self, id: u64, traffic: i32, weight: i32) -> Self {
        self.aircraft = true;
        let c = self.classes.entry(id).or_default();
        c.traffic = traffic;
        c.weight = weight;
        self
    }
    fn tile_size(mut self, id: u64, size: i32) -> Self {
        self.classes.entry(id).or_default().tile_size = size;
        self
    }
}

impl Production for Mock {
    fn create_for_producer(&mut self, unit: u64, class: u64, m: [[f32; 4]; 4]) -> u64 {
        if self.aircraft {
            assert_eq!([m[0][3], m[1][3]], [-10000., -10000.])
        }
        self.created.push((unit, class));
        9
    }
    fn align_yaw(&mut self, unit: u64, _: [[f32; 4]; 4], _: &mut [[f32; 4]; 4]) {
        self.aligned.push(unit);
    }
    fn container_of(&mut self, _: u64) -> u64 {
        0
    }
    fn flies_over(&mut self, _: u64) -> bool {
        false
    }
    fn cloak_at_spawn(&mut self, created: u64) {
        self.cloaked.push(created)
    }
    fn creation_sound(&mut self, producer: u64, created: u64) {
        self.sounds.push((producer, created))
    }

    fn inherit_build_target(&mut self, created: u64, goal: u64) {
        self.buildings.push((created, goal));
        self.orders.push(72);
    }
    fn can_garrison(&mut self, _: u64) -> bool {
        true
    }
    fn load_container(&mut self, goal: u64) -> u64 {
        assert_eq!(goal, 71);
        42
    }
    fn add_to_load(&mut self, container: u64, created: u64) {
        self.garrison.push((container, created))
    }
    fn add_created(&mut self, goal: u64, created: u64) {
        self.garrison.push((goal, created))
    }
    fn collision_sphere(&mut self, _: u64) -> f32 {
        0.25
    }
    fn is_citizen(&mut self, _: u64) -> bool {
        true
    }
    fn gather_instead(&mut self, created: u64, attack: u64) -> Option<u64> {
        let target = self.attack_unit_target(attack);
        self.gather.push((created, target, attack));
        Some(82)
    }
    fn goal_action(&mut self, goal: u64) -> u32 {
        assert_eq!(goal, 1);
        11
    }
    fn production_population(&mut self, _: u64) -> i32 {
        self.population
    }
    fn is_aircraft(&mut self, _: u64) -> bool {
        self.aircraft
    }
    fn traffic_load(&mut self, unit: u64, traffic: i32) -> TrafficLoad {
        assert_eq!((unit, traffic), (1, 2));
        TrafficLoad { control: crate::ids::AtcId::from_raw(1 << 32 | 2), used: 4, capacity: 8 }
    }
    fn free_weight(&mut self, unit: u64, control: Option<crate::ids::AtcId>) -> i32 {
        assert_eq!((unit, control), (1, crate::ids::AtcId::from_raw(1 << 32 | 2)));
        self.free_checks += 1;
        3
    }
    fn transport_capacity(&mut self, _: u64) -> i32 {
        8
    }
    fn load_aircraft(&mut self, unit: u64, created: u64) {
        self.loaded.push((unit, created))
    }
    fn create_carrier_aircraft(&mut self, _: u64) {
        panic!()
    }
    fn production_line(&mut self, created: u64, to: [i32; 2]) -> Vec<(i32, i32)> {
        self.lines.push((created, to));
        vec![(1, 0), (3, 0), (4, 0)]
    }
    fn set_goal_location(&mut self, goal: u64, at: [f32; 3]) {
        self.moved.push((goal, at));
    }
}
impl UcHost for Mock {
    fn queued_goal_at(&mut self, unit: u64, queue: usize, i: usize) -> Option<u64> {
        assert_eq!((unit, queue), (1, 1));
        self.reads += 1;
        self.orders.get(i).copied()
    }
    fn current_goal(&mut self, _: u64) -> u64 {
        self.current
    }
    fn start_unit_action(&mut self, unit: u64, action: u32) {
        self.starts.push((unit, action))
    }
    fn edit_unit(&mut self, unit: u64, edit: UnitEdit) {
        self.edits.push((unit, edit))
    }
    fn stop_unit_effect(&mut self, unit: u64) {
        self.stopped_effects.push(unit)
    }
    fn human_owner(&mut self, _: u64) -> bool {
        false
    }
    fn unit_type_id(&mut self, _: u64) -> u32 {
        0
    }
    fn paratrooper_bomber(&mut self, _: u64) -> bool {
        false
    }
    fn clear_goal_queue(&mut self, unit: u64) {
        assert_eq!(unit, 9);
        self.handed.clear()
    }
    fn goal_suits(&mut self, goal: u64, unit: u64) -> bool {
        assert_eq!(unit, 9);
        goal == 71
    }
    fn clone_goal(&mut self, goal: u64) -> u64 {
        assert_eq!(goal, 71);
        81
    }
    fn queue_goal(&mut self, unit: u64, goal: u64) {
        self.handed.push((unit, goal))
    }
    fn unit_action_changed(&mut self, unit: u64) {
        self.changed.push(unit)
    }
    fn population_limit(&mut self, _: u64) -> i32 {
        self.limit
    }
    fn cargo_room(&mut self, _: u64) -> i32 {
        3
    }

    fn new_location(&mut self, at: [f32; 3]) -> u64 {
        assert_eq!(at, [5.5, 6.5, 0.]);
        80
    }
    fn physical_position(&mut self, _: u64) -> [f32; 3] {
        [4.0, 3.0, 0.]
    }
    fn tile_coords(&mut self, _unit: u64) -> [i32; 2] {
        self.coords
    }
    fn first_queued_goal(&mut self, _: u64, _: usize) -> u64 {
        self.queued
    }
    fn attack_unit_target(&mut self, goal: u64) -> u64 {
        self.targets.get(&goal).copied().unwrap_or_default()
    }
    fn read_goal_location(&mut self, _goal: u64, point: &mut [f32; 3]) {
        *point = [5.5, 6.5, 0.0];
    }
    fn goal_type(&mut self, goal: u64) -> u8 {
        self.goal_kinds.get(&goal).copied().unwrap_or_default()
    }
    fn class_profile(&mut self, class: u64) -> crate::units::uc_create::ClassProfile {
        self.classes.get(&class).copied().unwrap_or_default()
    }
}

impl UcRust for Mock {
    fn find_placement(&mut self, p: &FindPlacement, m: &mut [[f32; 4]; 4]) -> bool {
        self.finds.push(*p);
        m[0][3] = 7.0;
        self.placed
    }
    fn dock_ship_placement(
        &mut self,
        _point: [f32; 3],
        _class: u64,
        _unit: u64,
        _face: bool,
        facing_only: bool,
        _m: &mut [[f32; 4]; 4],
    ) -> bool {
        self.docks.push(facing_only);
        self.placed
    }
    fn can_stand_on(&mut self, x: i32, y: i32, _unit: u64) -> bool {
        self.standable.contains(&(x, y))
    }
}

/// a class (40) that fits the population
fn base() -> Mock {
    Mock { placed: true, limit: 10, ..Default::default() }
}

#[test]
fn no_room_in_the_population_produces_nothing() {
    let mut h = Mock { population: 3, ..Mock::default() };
    assert!(!produce_unit(&mut h, 100, 1, 40, false));
    assert!(h.created.is_empty());
}

#[test]
fn an_aircraft_is_loaded_into_the_air_traffic() {
    let mut h = base().aircraft(40, 2, 3);
    assert!(produce_unit(&mut h, 100, 1, 40, true));
    assert_eq!(h.loaded, [(1, 9)]);
    assert_eq!(h.free_checks, 1);
    assert_eq!(h.reads, 0, "a loaded unit takes no goals");
    assert_eq!(h.stopped_effects, [1]);
    // full: nothing
    let mut h = base().aircraft(40, 2, 5);
    assert!(!produce_unit(&mut h, 100, 1, 40, false));
    assert_eq!(h.free_checks, 0);
    let mut h = base().aircraft(40, 2, 4);
    assert!(!produce_unit(&mut h, 100, 1, 40, false));
    assert_eq!(h.free_checks, 1);
}

#[test]
fn the_extra_population_slot_and_local_hold_both_allow_exact_fits() {
    let mut h = base().aircraft(40, 0, 3);
    h.population = 8;
    assert!(produce_unit(&mut h, 100, 1, 40, false));
    assert_eq!(h.loaded, [(1, 9)]);
    h.population = 9;
    assert!(!produce_unit(&mut h, 100, 1, 40, false));
    h.population = 0;
    h.classes.get_mut(&40).unwrap().weight = 4;
    assert!(!produce_unit(&mut h, 100, 1, 40, false));
    assert_eq!(h.loaded.len(), 1);
}

#[test]
fn a_ship_docks_and_a_land_unit_is_placed_by_the_producer() {
    let mut h = base();
    h.classes.entry(40).or_default().domains = 4;
    assert!(produce_unit(&mut h, 100, 1, 40, false));
    assert_eq!(h.docks, [true]);
    assert_eq!(h.aligned, [9]);
    assert_eq!(h.cloaked, [9]);
    assert_eq!(h.sounds, [(1, 9)]);
    let mut h = base().with_coords(12, 0).tile_size(100, 2);
    assert!(produce_unit(&mut h, 100, 1, 40, false));
    let find = h.finds[0];
    assert_eq!((find.x, find.size, find.rings, find.target, find.class), (12, 2, 5, 1, 40));
    assert_eq!(find.flags, [true, false, false, false], "a computer's search takes corners");
    // not placed: nothing
    let mut h = Mock { placed: false, ..base() };
    assert!(!produce_unit(&mut h, 100, 1, 40, false));
}

#[test]
fn the_queued_goals_are_handed_on() {
    // two queued goals: a build target (kept as such) and a location moved onto standable ground
    let mut h = base().with_first_goal(70).with_goal_kind(71, 4).with_goal_kind(80, 1);
    h.orders.push(71);
    h.current = 1;
    h.standable.extend([(1, 0), (3, 0)]);
    assert!(produce_unit(&mut h, 100, 1, 40, false));
    assert_eq!(h.buildings, [(9, 71)]);
    assert_eq!(h.reads, 3);
    assert_eq!(h.lines, [(9, [5, 6])]);
    let moved = h.finds.last().unwrap();
    assert_eq!((moved.unit, moved.rings, moved.flags), (9, 2, [true, true, true, false]));
    assert_eq!(h.moved, [(80, [7., 0., 0.])]);
    assert_eq!((moved.x, moved.y, moved.point), (3, 0, [4., 3., 0.]));
    assert_eq!(h.handed, [(9, 80)]);
    assert_eq!(h.changed, [9]);
    assert_eq!(h.starts, [(9, 11)]);
}

#[test]
fn a_citizens_attack_becomes_gathering() {
    let mut h = base().with_first_goal(70).with_goal_kind(81, 2).with_target(81, 50);
    h.orders.push(71);
    assert!(produce_unit(&mut h, 100, 1, 40, false));
    assert_eq!(h.gather, [(9, 50, 81)]);
    assert_eq!(h.handed, [(9, 82)]);
    assert_eq!(h.edits, [(9, UnitEdit::GatherBehavior)]);
}

#[test]
fn garrison_notifies_the_cloned_goal_and_the_active_load() {
    let mut h =
        base().with_first_goal(71).with_goal_kind(71, GOAL_LOAD_GARRISON).with_goal_kind(81, GOAL_LOAD_GARRISON);
    h.orders.push(71);
    assert!(produce_unit(&mut h, 100, 1, 40, false));
    assert_eq!(h.garrison, [(81, 9), (42, 9)]);
    assert_eq!(h.handed, [(9, 81)]);
    assert!(h.starts.is_empty());
}

#[test]
fn producer_uses_the_requested_controller_and_preserves_its_generation() {
    use crate::units::atc;
    let mut world = crate::World::new();
    let owner = crate::ids::PlayerId::new(1).unwrap();
    world.set_player(owner, Box::new(crate::world::Player::new()));
    let mut u = Box::new(crate::world::Unit::new(true));
    u.rts.mPlayer = Some(owner);
    let (_, producer) = world.units_mut().insert(u, true);
    let control = world.atcs_mut().insert(atc::EeUnitsAtc { max_cargo: 8, used_cargo: 3, ..Default::default() });
    world.player_mut(owner).unwrap().objects.mAirTraffic[1] = Some(control);
    assert_eq!(TrafficLoad::read(&world, producer, 0).control, None);
    assert_eq!(TrafficLoad::read(&world, producer, i32::MAX).control, None);
    let load = TrafficLoad::read(&world, producer, 2);
    assert_eq!((load.control, load.used, load.capacity), (Some(control), 3, 8));
    world.atcs_mut().remove(control);
    world.atcs_mut().insert(atc::EeUnitsAtc { max_cargo: 77, ..Default::default() });
    let stale = TrafficLoad::read(&world, producer, 2);
    assert_eq!((stale.control, stale.used, stale.capacity), (Some(control), 0, 0));
}
