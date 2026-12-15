use super::*;
use crate::units::uc_mock::Mock;

#[derive(Debug, PartialEq)]
enum Event {
    Path([f32; 3], bool),
    Waypoint(u64, [f32; 3], bool),
    Aim(u64),
    Landing([f32; 3]),
    Start(i32),
    Explore,
    Step,
    Map([i32; 2]),
    TileHeight(u64),
    Traffic,
    Remove,
    Load,
    Home(u64),
    Commandable(bool),
    Height(f32),
    Return,
    Refuel,
    Animation,
    Takeoff((i32, i32)),
    Search([i32; 2], f32),
    Attack(u64, u64),
    NewLocation([f32; 3], bool),
    SetGoal(u64),
    Changed,
    Drop,
    DropPath,
    Orientation,
    Kill,
    FlightTime(u64, i32),
    Ground(u64, [f32; 3], bool),
    Patrol(u64),
}
use Event::*;

#[derive(Default)]
struct Flight {
    kind: u8,
    tile: [i32; 2],
    size: i32,
    target: u64,
    cruise: f32,
    traffic_type: i32,
    traffic: bool,
    nearest: u64,
    home: u64,
    container: u64,
    slots: Vec<u64>,
    facing: u32,
    height: f32,
    nearby: u64,
    drop_at: [f32; 3],
    events: Vec<Event>,
    base: Mock,
}

impl UcHost for Flight {
    fn start_unit_action(&mut self, u: u64, a: u32) {
        self.base.start_unit_action(u, a)
    }
    fn unit_action_changed(&mut self, u: u64) {
        self.base.unit_action_changed(u)
    }
    fn class_action_changed(&mut self, c: u64, u: u64) {
        self.base.class_action_changed(c, u)
    }

    fn edit_unit(&mut self, unit: u64, edit: UnitEdit) {
        match &edit {
            UnitEdit::Commandable(v) => self.events.push(Commandable(*v)),
            UnitEdit::Orientation(_) => self.events.push(Orientation),
            UnitEdit::FlightTime(ms) => self.events.push(FlightTime(unit, *ms)),
            UnitEdit::FlightHeight(v) => self.events.push(Height(*v)),
            _ => {}
        }
        self.base.edit_unit(unit, edit);
    }
}

impl UcaRust for Flight {
    fn physics_model(&self, _: u64) -> Option<i32> {
        Some(1)
    }
    fn angular_velocity(&self, _: u64) -> GeOrientation {
        GeOrientation { yaw: 0.5, pitch: 0.2, roll: 0.1 }
    }
    fn compute_roll(&mut self, model: i32, unit: u64, yaw: f32) -> f32 {
        assert_eq!((model, unit, yaw), (1, 2, 0.5));
        0.75
    }
    fn goal(&mut self, _: u64) -> u64 {
        if self.kind != 0 {
            8
        } else {
            0
        }
    }
    fn goal_kind(&mut self, _: u64) -> u8 {
        self.kind
    }
    fn patrol_tile(&mut self, goal: u64) -> [i32; 2] {
        self.events.push(Patrol(goal));
        self.tile
    }
    fn location_point(&mut self, _: u64) -> [f32; 3] {
        [4., 5., 6.]
    }
    fn explore_center(&mut self, _: u64) -> [f32; 3] {
        self.events.push(Explore);
        [0.; 3]
    }
    fn start_action(&mut self, _: u64, action: i32) {
        self.events.push(Start(action));
    }
    fn step_goal(&mut self, _: u64, _: u64) {
        self.events.push(Step);
    }
    fn traffic_type(&mut self, _: u64) -> i32 {
        self.traffic_type
    }
    fn ground_target(&mut self, _: u64) -> [f32; 3] {
        unreachable!()
    }
    fn goal_location(&mut self, _: u64) -> [f32; 3] {
        unreachable!()
    }
    fn destination(&mut self, _: u64, _: u64, _: &mut [f32; 3]) {
        unreachable!()
    }
    fn attack_target(&mut self, _: u64) -> u64 {
        self.target
    }
    fn complex(&mut self, _: u64) -> u64 {
        0
    }
    fn has_projectile(&mut self, _: u64) -> bool {
        false
    }
    fn drop_location(&mut self, _: u64, target: &mut [f32; 3]) -> u64 {
        self.events.push(Drop);
        *target = self.drop_at;
        0
    }
    fn location(&mut self, _: u64) -> [f32; 3] {
        [0.; 3]
    }
    fn footprint(&mut self, _: u64) -> ([i32; 2], i32) {
        (self.tile, self.size)
    }
    fn tile_xy(&mut self, _: u64) -> [i32; 2] {
        self.tile
    }
    fn cruise(&mut self, _: u64) -> f32 {
        self.cruise
    }
    fn landing_point(&mut self, _: u64, target: &mut [f32; 3]) {
        self.events.push(Landing(*target));
    }
    fn map_tile(&mut self, xy: [i32; 2]) -> u64 {
        self.events.push(Map(xy));
        0
    }
    fn closest_tile(&mut self, _: [f32; 3]) -> u64 {
        5
    }
    fn tile_height(&mut self, tile: u64) -> f32 {
        self.events.push(TileHeight(tile));
        -2.
    }
    fn approach_carrier(&mut self, _: u64, _: u64, _: bool) {
        unreachable!()
    }
    fn traffic(&mut self, _: u64) -> Option<AtcId> {
        self.events.push(Traffic);
        if self.traffic {
            AtcId::from_raw(1 << 32 | 7)
        } else {
            None
        }
    }
    fn remove_plane(&mut self, control: Option<AtcId>, _: u64) {
        assert!(control.is_some());
        self.events.push(Remove);
    }
    fn load_at_home(&mut self, _: u64) {
        self.events.push(Load);
    }
    fn set_home(&mut self, _: u64, airport: u64) {
        self.events.push(Home(airport));
    }
    fn take_off_carrier(&mut self, _: u64, _: u64) {
        unreachable!()
    }
    fn nearest_airport(&mut self, _: Option<AtcId>, _: u64) -> u64 {
        self.nearest
    }
    fn home(&mut self, _: u64) -> u64 {
        self.home
    }
    fn home_facing(&mut self, _: u64) -> u32 {
        self.facing
    }
    fn approach_runway(&mut self, _: u64, _: u64, _: (i32, i32)) {
        unreachable!()
    }
    fn targets_enemies(&mut self, _: u64) -> bool {
        true
    }
    fn nearby_target(&mut self, _: u64, tile: [i32; 2], radius: f32) -> u64 {
        self.events.push(Search(tile, radius));
        self.nearby
    }
    fn set_attack_target(&mut self, goal: u64, enemy: u64) {
        self.events.push(Attack(goal, enemy));
    }
    fn clear_goals(&mut self, _: u64) {
        unreachable!()
    }
    fn goal_flag(&mut self, _: u64) -> bool {
        true
    }
    fn new_location(&mut self, target: [f32; 3], flag: bool) -> u64 {
        self.events.push(NewLocation(target, flag));
        60
    }
    fn set_goal(&mut self, _: u64, goal: u64) {
        self.events.push(SetGoal(goal));
    }
    fn goal_action(&mut self, _: u64) -> i32 {
        0
    }
    fn action_changed(&mut self, _: u64, _: u64) {
        self.events.push(Changed);
    }
    fn airport_slot(&mut self, control: Option<AtcId>, index: u32, _: u64) -> Option<(u64, u64)> {
        control?;
        Some((*self.slots.get(index as usize)?, self.container))
    }
    fn kill(&mut self, _: u64) {
        self.events.push(Kill);
    }
    fn return_to_airport(&mut self, _: u64, _: u64) {
        self.events.push(Return);
    }
    fn take_off_runway(&mut self, _: u64, _: u64, dir: (i32, i32)) {
        self.events.push(Takeoff(dir));
    }
    fn refuel(&mut self, _: u64, _: u64) {
        self.events.push(Refuel);
    }
    fn takeoff_animation(&mut self, _: u64) {
        self.events.push(Animation);
    }
    fn waypoint(&mut self, _: u64) -> Option<[f32; 3]> {
        Some([0.; 3])
    }
    fn height_at(&mut self, _: u64, _: u64, _: [f32; 3]) -> f32 {
        self.height
    }
    fn queue_landing(&mut self, _: Option<AtcId>, _: u64) -> i32 {
        unreachable!()
    }
    fn attack_ground(&mut self, unit: u64, target: [f32; 3], flag: bool) {
        self.events.push(Ground(unit, target, flag));
    }
    fn velocity(&mut self, _: u64) -> f32 {
        unreachable!()
    }
    fn range(&mut self, _: u64) -> f32 {
        unreachable!()
    }
    fn hit_distance_squared(&mut self, _: u64, _: u64) -> f32 {
        unreachable!()
    }
    fn add_weight(&mut self, _: u64) {
        unreachable!()
    }
    fn transform(&mut self, _: u64) -> GeTransformation {
        GeTransformation::IDENTITY
    }
    fn bomb_offset(&mut self, _: u64) -> [f32; 3] {
        [0., 0., 0.5]
    }
    fn bomb_parameters(&mut self, _: u64, _: u64) -> [f32; 3] {
        [2., 0., 1.]
    }
    fn area_effect(&mut self, _: u64) -> f32 {
        0.
    }
    fn ammunition(&mut self, _: u64) -> u32 {
        0
    }
    fn drop_path(&mut self, _: u64) {
        self.events.push(DropPath);
    }
    fn ground_under(&mut self, _: u64) -> f32 {
        0.
    }
    fn path_toward(&mut self, _: u64, _: [f32; 3], to: [f32; 3], snap: bool) {
        self.events.push(Path(to, snap));
    }
    fn add_waypoint_at(&mut self, unit: u64, p: [f32; 3], snap: bool) {
        self.events.push(Waypoint(unit, p, snap));
    }
    fn aim_point(&mut self, unit: u64, target: [f32; 3]) -> [f32; 3] {
        self.events.push(Aim(unit));
        [target[0] + 1., target[1], target[2]]
    }
}

#[test]
fn a_location_goal_flies_at_cruise_height_to_its_landing_point() {
    let mut h = Flight { kind: K::kGoalLocation as u8, cruise: 3., ..Default::default() };
    fly_to_goal(&mut h, 1, 2, [0.; 3]);
    assert_eq!(h.events, [Landing([4., 5., 3.]), Path([4., 5., 3.], true)]);
}

#[test]
fn an_explore_goal_without_a_target_finds_an_area_first() {
    let mut h = Flight { kind: K::kGoalExplore as u8, traffic_type: 2, ..Default::default() };
    fly_to_goal(&mut h, 1, 2, [0.; 3]);
    assert_eq!(
        h.events,
        [
            Explore,
            Start(ACTION_FIND_UNEXPLORED_AREA),
            Step,
            Explore,
            Start(ACTION_CONTINUE_TO_TAXI),
            Landing([0.; 3]),
            Path([0.; 3], true)
        ]
    );
}

#[test]
fn patrol_uses_one_signed_tile_pair() {
    let mut h = Flight { kind: K::kGoalPatrol as u8, tile: [-2, -9], cruise: 2., ..Default::default() };
    fly_to_goal(&mut h, 1, 2, [0.; 3]);
    assert_eq!(h.events, [Patrol(8), Landing([-1.5, -8.5, 2.]), Path([-1.5, -8.5, 2.], true)]);
}

#[test]
fn an_attack_on_a_simple_unit_flies_to_its_footprint_centre() {
    let mut h = Flight { kind: K::kGoalAttackUnit as u8, target: 30, size: 2, tile: [10, 20], ..Default::default() };
    fly_to_goal(&mut h, 1, 2, [0.; 3]);
    assert_eq!(h.events, [Landing([11., 21., 0.]), Path([11., 21., 0.], true)]);
}

#[test]
fn ground_height_is_never_below_sea_level() {
    let mut h = Flight::default();
    assert_eq!(ground_height(&mut h, 1, [-1.5, 2.5, 0.]), 0.);
    assert_eq!(h.events, [Map([-2, 2]), TileHeight(5)]);
}

#[test]
fn the_carrier_boards_its_plane_in_order() {
    let mut h = Flight { traffic: true, ..Default::default() };
    board_carrier(&mut h, (1, 2));
    assert_eq!(h.events, [Traffic, Remove, Load, Home(0), Commandable(true), Height(0.)]);
}

#[test]
fn the_nearest_airport_is_kept_for_the_next_operation() {
    let mut h = Flight { nearest: 44, ..Default::default() };
    let airport = find_nearest_airport(&mut h, (1, 2));
    assert_eq!(airport, 44);
    set_home_base_found(&mut h, (1, 2), airport);
    assert_eq!(h.events, [Traffic, Home(44)]);
}

#[test]
fn a_takeoff_without_a_home_base_finds_its_container_airport() {
    let mut h = Flight { traffic: true, container: 51, slots: vec![50, 51], ..Default::default() };
    takeoff(&mut h, (1, 2));
    assert_eq!(h.events, [Traffic, Home(51), Return]);
}

#[test]
fn a_takeoff_from_a_runway_sets_flight_ammunition_and_height() {
    let mut h = Flight { home: 50, traffic_type: 3, facing: 2, height: 4.5, ..Default::default() };
    takeoff(&mut h, (1, 2));
    assert_eq!(h.events, [Traffic, Takeoff((1, 0)), Refuel, Animation, Height(4.5)]);
}

#[test]
fn a_secondary_target_near_the_first_is_taken() {
    let mut h = Flight { kind: K::kGoalAttackUnit as u8, target: 30, tile: [4, 5], nearby: 31, ..Default::default() };
    choose_secondary_target(&mut h, (1, 2));
    assert_eq!(h.events, [Search([4, 5], 3.), Attack(8, 31)]);
    h.nearby = 0;
    h.events.clear();
    choose_secondary_target(&mut h, (1, 2));
    assert_eq!(h.events, [Search([4, 5], 3.), NewLocation([4.5, 5.5, 0.], true), SetGoal(60), Start(0), Changed]);
}

#[test]
fn the_death_roll_copies_the_yaw_into_the_roll() {
    let mut h = Flight::default();
    death_roll(&mut h, 1, 2, false);
    assert!(matches!(
        h.base.edits.as_slice(),
        [
            (_, 2, UnitEdit::Roll(0.75)),
            (_, 2, UnitEdit::AngularVelocity(GeOrientation { yaw: 0.5, pitch: 0.2, roll: 0.5 }))
        ]
    ));
}

#[test]
fn a_bomb_lands_on_a_target_right_below() {
    let mut h = Flight { kind: K::kGoalAttackUnit as u8, drop_at: [0., 0., -2.], ..Default::default() };
    assert!(bomb_on_target(&mut h, 1, 2));
    assert_eq!(h.events, [Drop]);
    let mut h = Flight::default();
    assert!(!bomb_on_target(&mut h, 1, 2));
    assert!(h.events.is_empty());
}

#[test]
fn bomber_retargets_ground_with_the_original_goal_flag() {
    let mut h = Flight { kind: K::kGoalAttackUnit as u8, drop_at: [3., 4., 5.], ..Default::default() };
    bomber_ground_goal(&mut h, (1, 2));
    assert_eq!(h.events, [Drop, Ground(2, [3., 4., 5.], true)]);
}
#[test]
fn the_carrier_fills_with_its_best_fighter() {
    #[derive(Default)]
    struct Fleet {
        available: Option<usize>,
        loaded: Vec<u64>,
    }
    impl Carrier for Fleet {
        fn owner(&self, carrier: u64) -> i32 {
            assert_eq!(carrier, 2);
            3
        }
        fn fighter(&self, player: i32, priority: usize) -> Option<usize> {
            assert_eq!(player, 3);
            if self.available.is_some() {
                assert!(priority <= 1);
            }
            (self.available == Some(priority)).then_some(77)
        }
        fn aircraft_and_cargo(&self, _: u64, index: usize) -> (u64, i32) {
            assert_eq!(index, if self.available.is_some() { 77 } else { 0x1f });
            (88, 1)
        }
        fn capacity(&self, _: u64) -> i32 {
            3
        }
        fn create_fighter(&mut self, carrier: u64, class: u64, at: GeTransformation, player: i32) -> u64 {
            assert_eq!((carrier, class, player), (2, 88, 3));
            assert_eq!((at.m[0][3], at.m[1][3]), (-10000., -10000.));
            90 + self.loaded.len() as u64
        }
        fn embark(&mut self, carrier: u64, aircraft: u64) {
            assert_eq!(carrier, 2);
            self.loaded.push(aircraft);
        }
    }
    for available in [Some(1), None] {
        let mut h = Fleet { available, ..Default::default() };
        carrier_aircraft(&mut h, 2, -1);
        assert_eq!(h.loaded, [90, 91]);
    }
}

#[test]
fn a_plane_leaving_flies_off_the_map() {
    let mut h = Flight::default();
    let instruction = crate::units::script::AircraftDeparture {
        distance: 1000.0,
        flight_time_ms: 1_000_000,
        transfer_to_neutral: |unit| {
            assert_eq!(unit, 2);
            70
        },
    };
    let on_map = DeparturePlan::project([3., 4.], instruction, |xy| xy == [600, 800]);
    assert_eq!(on_map.tile, [NO_TILE, NO_TILE]);
    let plan = DeparturePlan::project([3., 4.], instruction, |xy| h.map_tile(xy) != 0);
    fly_off_map(&mut h, 1, 2, plan);
    assert_eq!(
        h.events,
        [
            Map([600, 800]),
            FlightTime(70, 1_000_000),
            NewLocation([600.5, 800.5, 0.], true),
            DropPath,
            Waypoint(70, [600.5, 800.5, 0.], true),
            SetGoal(60)
        ]
    );
    assert_eq!(h.base.start_actions, [(70, ACTION_FLY)]);
}

#[test]
fn the_air_animal_lands_two_waypoints_ahead() {
    let mut h = Flight { traffic: true, cruise: 4., ..Default::default() };
    assert!(air_animal_return(&mut h, 1, 2));
    assert_eq!(
        h.events,
        [
            Traffic,
            DropPath,
            Waypoint(2, [0., 3., 0.], true),
            Waypoint(2, [0., 7., 3.], true),
            Orientation,
            Landing([0., 0., 4.]),
            Path([0., 0., 4.], true)
        ]
    );
    let mut h = Flight::default();
    assert!(air_animal_return(&mut h, 1, 2));
    assert_eq!(h.events, [Traffic]);
}

#[test]
fn the_spaceship_dies_without_an_airport() {
    let mut h = Flight::default();
    spaceship_holding(&mut h, 1, 2);
    assert_eq!(h.events, [Traffic, Kill]);
    let mut h = Flight { home: 5, tile: [2, 0], ..Default::default() };
    spaceship_holding(&mut h, 1, 2);
    assert_eq!(h.events, [Traffic, DropPath, Path([3.5, 1.5, 0.], true), Commandable(false), Height(0.)]);
}

#[test]
fn the_helicopter_aims_at_its_target() {
    let mut h = Flight { kind: K::kGoalAttackUnit as u8, ..Default::default() };
    helicopter_path(&mut h, 1, 2);
    assert_eq!(h.events, [Drop, Aim(2), Landing([1., 0., 0.]), Path([1., 0., 0.], false)]);
}
#[test]
fn the_opacity_chain_stops_at_a_part_already_set() {
    use crate::world::unit::{Unit, Units};
    let mut units = Units::new();
    let (head, handle) = units.insert(Box::new(Unit::new(true)), false);
    let (middle, _) = units.insert(Box::new(Unit::new(true)), false);
    let (tail, _) = units.insert(Box::new(Unit::new(true)), false);
    units.get_mut(head).unwrap().complex.mNextPart = Some(middle);
    units.get_mut(middle).unwrap().complex.mNextPart = Some(tail);
    units.get_mut(head).unwrap().complex.mOpacity = 1.;
    units.get_mut(middle).unwrap().complex.mOpacity = 0.5;
    units.get_mut(tail).unwrap().complex.mOpacity = 1.;
    set_opacity(&mut units, handle, 0.5);
    assert_eq!(units.get(head).unwrap().complex.mOpacity, 0.5);
    assert_eq!(units.get(tail).unwrap().complex.mOpacity, 1.);
    set_opacity(&mut units, handle, 0.);
    for id in [head, middle, tail] {
        assert_eq!(units.get(id).unwrap().complex.mOpacity, 0.);
    }
}

#[test]
fn an_airport_slot_uses_the_current_container_after_each_home_change() {
    use crate::units::atc;
    let mut world = crate::World::new();
    let mut insert = || world.units_mut().insert(Box::new(crate::world::Unit::new(true)), true);
    let (a, first) = insert();
    let (b, second) = insert();
    let (plane, aircraft) = insert();
    let slots = [first, second].map(|base| atc::Slot::new(std::ptr::with_exposed_provenance_mut(base as usize)));
    let control = world.atcs_mut().insert(atc::EeUnitsAtc { slots: slots.into(), ..Default::default() });
    world.units_mut().get_mut(plane).unwrap().complex.mContainer = Some(a);
    assert_eq!(atc::airport_slot(&world, control, 0, aircraft), Some((first, first)));
    world.units_mut().get_mut(plane).unwrap().complex.mContainer = Some(b);
    assert_eq!(atc::airport_slot(&world, control, 1, aircraft), Some((second, second)));
    world.units_mut().remove(b);
    assert_eq!(atc::airport_slot(&world, control, 0, aircraft), Some((first, 0)));
    world.atcs_mut().remove(control);
    assert_eq!(atc::airport_slot(&world, control, 0, aircraft), None);
}
