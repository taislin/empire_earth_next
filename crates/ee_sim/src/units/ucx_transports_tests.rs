use super::*;
use crate::units::uc_mock::Mock;

#[derive(Default)]
pub(crate) struct Transport {
    boarding: Boarding,
    adjacent: Option<(u64, u64)>,
    passengers: Vec<u64>,
    released: Vec<(u64, u64)>,
    unloaded: Option<(u64, [i32; 2], bool)>,
    height: f32,
    resource_at_lift: bool,
    landing: Option<(u64, [f32; 3])>,
    population: i32,
    cleared: Option<(u64, usize)>,
    fortress: Fortress,
    event: Option<(u64, [i32; 2])>,
}
impl UcxRust for Mock {
    fn boarding(&self, _: u64) -> Boarding {
        self.transport.boarding
    }
    fn pick_adjacent(&mut self, transport: u64, cargo: u64, out: &mut [f32; 3]) -> bool {
        self.transport.adjacent = Some((transport, cargo));
        *out = [4.0, 5.0, 1.0];
        true
    }
    fn unload_now(&mut self, unit: u64, cargo: u64) {
        self.transport.passengers.clear();
        self.transport.released.push((unit, cargo));
    }
    fn unload(&mut self, unit: u64, tile: [i32; 2], tower: bool) {
        self.transport.unloaded = Some((unit, tile, tower))
    }
    fn height_at(&mut self, class: u64, unit: u64, _: [f32; 3]) -> f32 {
        self.transport.resource_at_lift = self.edited(unit, UnitEdit::ResourceFrom(class));
        self.transport.height
    }
    fn destination(&mut self, unit: u64, goal: u64) -> [f32; 3] {
        assert_eq!((unit, goal), (2, 5));
        [1.0, 2.0, 0.0]
    }
    fn landing_point(&mut self, unit: u64, target: &mut [f32; 3]) {
        self.transport.landing = Some((unit, *target));
        target[2] = 9.0;
    }
    fn total_population(&self, _: u64) -> i32 {
        self.transport.population
    }
    fn clear_built(&mut self, unit: u64) {
        self.transport.cleared = Some((unit, self.log.len()))
    }
    fn fortress(&self, _: u64) -> Fortress {
        self.transport.fortress
    }
    fn unload_event(&mut self, unit: u64, tile: [i32; 2]) {
        self.transport.event = Some((unit, tile))
    }
}

#[test]
fn a_cargo_that_cannot_move_leaves_by_a_tile_around() {
    let mut h = Mock::default();
    let mut out = [0.0f32; 3];
    assert!(boarding_location(&mut h, 1, 2, 3, [4.5, 5.5, 0.0], &mut out));
    assert_eq!(h.transport.adjacent, Some((2, 3)));
    assert_eq!(out, [4.0, 5.0, 1.0]);
    assert!(h.placements.is_empty());
}

#[test]
fn a_moving_cargo_takes_a_free_placement_or_the_location() {
    let mut h = Mock::default();
    h.transport.boarding = Boarding { velocity: 1.0, domains: 4, size: 1 };
    h.placement = true;
    let mut out = [0.0f32; 3];
    assert!(boarding_location(&mut h, 1, 2, 3, [4.5, 5.5, 0.0], &mut out));
    assert_eq!((h.placements[0].x, h.placements[0].y), (4, 5));
    assert_eq!(h.placements[0].flags, [false, true, false, true]);
    // the mock's placement leaves z at -1
    assert_eq!(out[2], -1.0);
    let mut h = Mock::default();
    h.transport.boarding.velocity = 1.0;
    let mut out = [0.0f32; 3];
    assert!(!boarding_location(&mut h, 1, 2, 3, [4.5, 5.5, 0.25], &mut out));
    assert_eq!(out, [4.5, 5.5, 0.25]);
}

#[test]
fn siege_towers_unload_with_the_tower_flag() {
    let mut h = Mock::default().unit_type(UNIT_TYPE_SIEGE06_HEAVY_TOWER);
    unload_at(&mut h, 1, 2, 3, 4);
    assert_eq!(h.transport.unloaded, Some((2, [3, 4], true)));
}

#[test]
fn a_badly_hurt_transport_unloads_everyone() {
    use crate::world::{Unit, UnitClass, World};
    let mut world = World::new();
    let (first, a) = world.units_mut().insert(Box::new(Unit::new(true)), false);
    let (last, b) = world.units_mut().insert(Box::new(Unit::new(true)), false);
    let mut carrier = Box::new(Unit::new(true));
    carrier.complex.mCargo = vec![Some(first), None, Some(last)];
    let (id, transport) = world.units_mut().insert(carrier, false);
    let mut piece = Unit::new(false);
    piece.unit.mComplexUnit = Some(id);
    let mut class = UnitClass::new();
    class.fields.mCategory = 0x10;
    let unload = UnloadPassengers::read(&world, &piece, Some(&class)).unwrap();
    world.units_mut().get_mut(id).unwrap().complex.mCargo.clear();
    let mut h = Mock::default();
    unload.run(&mut h);
    assert_eq!(h.transport.released, [(transport, a), (transport, b)]);
    world.units_mut().remove(id);
    assert!(UnloadPassengers::read(&world, &piece, Some(&class)).is_none());
}

#[test]
fn a_transport_helicopter_lifts_off_after_its_set_up() {
    let mut h = Mock::default();
    h.transport.height = 6.0;
    helicopter_created(&mut h, 1, 2);
    let (unit, _, completed) = h.transform_reads[0];
    assert_eq!(unit, 2);
    assert!(h.edits[completed..].iter().any(|e| e.2 == UnitEdit::HealDelayFrom(1)));
    assert!(h.transport.resource_at_lift);
    assert_eq!(h.transform_writes[0].2, 6.0);
    assert!(h.edited(2, UnitEdit::Height(6.0)));
    let mut h = Mock::default();
    space_created(&mut h, 1, 2);
    assert!(!h.transport.resource_at_lift);
    assert!(h.edited(2, UnitEdit::ResourceFrom(1)));
    assert_eq!(h.transform_writes, [(h.edit_at(UnitEdit::ResourceFrom(1)), 2, 0.0)]);
}

#[test]
fn the_helicopter_paths_to_its_landing_point() {
    let mut h = Mock::default().with_goal(5).with_goal_kind(GOAL_EXPLORE).cruise(3.0);
    helicopter_path(&mut h, 1, 2);
    assert_eq!(h.transport.landing, Some((2, [1.0, 2.0, 3.0])));
    assert_eq!(h.ground.path, Some((2, false)));
}

#[test]
fn a_space_transport_sits_on_its_own_tile() {
    let mut h = Mock::default().with_complex(8).with_tile(4);
    space_tile(&mut h, 1, 2, true);
    space_tile(&mut h, 1, 2, false);
    assert_eq!(h.ground.tiles, [(4, 8, true), (4, 8, false)]);
}

#[test]
fn a_fortress_has_room_within_the_limit() {
    let mut h = Mock::default().weight(2);
    h.limit = 50;
    h.transport.population = 48;
    assert!(fortress_has_room(&mut h, 1, 2, 3));
    let mut h = Mock::default().weight(2);
    h.transport.population = 49;
    assert!(!fortress_has_room(&mut h, 1, 2, 3));
    let mut h = Mock::default();
    fortress_created(&mut h, 1, 2);
    assert_eq!(h.transport.cleared, Some((2, 0)));
    assert!(h.edited(2, UnitEdit::RegenerationTimer(1000)));
}

#[test]
fn a_teleporter_spends_faith_by_the_cargo_unloaded() {
    let mut h = Mock { cargo_rooms: vec![2, 6], ..Default::default() };
    h.transport.fortress = Fortress { unit_type: UNIT_TYPE_TELEPORTER, power: 250, capacity: 8 };
    fortress_unload_at(&mut h, 1, 2, 3, 4);
    // 6 aboard, then 2: 4 / 8 of 100 faith
    assert!(h.edited(2, UnitEdit::Power(200)));
    let mut h = Mock::default();
    h.transport.fortress.unit_type = UNIT_TYPE_TELEPORTER;
    fortress_unload_at(&mut h, 1, 2, 3, 4);
    assert_eq!(h.transport.event, Some((2, [3, 4])));
    assert!(h.transport.unloaded.is_none());
    let mut h = Mock::default();
    fortress_unload_at(&mut h, 1, 2, 3, 4);
    assert_eq!(h.transport.unloaded, Some((2, [3, 4], false)));
}
