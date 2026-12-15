use super::*;
use crate::units::uc_mock::Mock;

#[derive(Default)]
pub(crate) struct Ground {
    at: [i32; 2],
    queued: bool,
    pub tiles: Vec<(u64, u64, bool)>,
    pub hull: Hull,
    pub waypoints: (usize, [f32; 3]),
    health: Option<u64>,
    plane: Option<[f32; 3]>,
    unload: Option<(u64, [i32; 2])>,
    pub path: Option<(u64, bool)>,
}

impl UcgRust for Mock {
    fn tile_status(&self, _: u64) -> ([i32; 2], bool) {
        (self.ground.at, self.ground.queued)
    }
    fn tile_membership(&mut self, tile: u64, unit: u64, add: bool) {
        self.ground.tiles.push((tile, unit, add))
    }
    fn initialize_health(&mut self, unit: u64) {
        self.ground.health = Some(unit)
    }
    fn create_plane(&mut self, _: u64, _: u64, t: &GeTransformation) -> u64 {
        self.ground.plane = Some([t.m[0][3], t.m[1][3], t.m[2][3]]);
        40
    }
    fn carrier_aircraft(&mut self, caller: u64, plane: u64) {
        assert_eq!((caller, plane), (2, 40))
    }
    fn unload_goal(&mut self, plane: u64, tile: [i32; 2]) -> u64 {
        self.ground.unload = Some((plane, tile));
        41
    }
    fn hull(&self, _: u64) -> Hull {
        self.ground.hull
    }
    fn waypoints(&self, _: u64) -> (usize, [f32; 3]) {
        self.ground.waypoints
    }
}
impl PathToward for Mock {
    fn path_toward(&mut self, unit: u64, _from: [f32; 3], _to: [f32; 3], snap: bool) {
        self.ground.path = Some((unit, snap));
    }
}

#[test]
fn a_footprint_is_walked_from_its_own_tile() {
    let mut h = Mock::default().tile_size(2).with_tile(9);
    h.ground.at = [5, 6];
    ambient_tiles(&mut h, 1, 2, true);
    let tiles: Vec<(i64, i64)> = h.tile_queries.iter().map(|&[x, y]| (i64::from(x), i64::from(y))).collect();
    assert_eq!(tiles, [(5, 6), (5, 7), (6, 6), (6, 7)]);
    assert_eq!(h.ground.tiles, [(9, 2, true); 4]);
    let mut h = Mock::default().tile_size(1).with_tile(9);
    ambient_tiles(&mut h, 1, 2, false);
    assert_eq!(h.ground.tiles, [(9, 2, false)]);
}

#[test]
fn a_resource_queued_for_deletion_stays_off_its_tiles() {
    let mut h = Mock::default().tile_size(1);
    h.ground.queued = true;
    resource_add(&mut h, 1, 2);
    assert!(h.tile_queries.is_empty());
}

#[test]
fn new_units_take_the_class_resource() {
    let mut h = Mock::default();
    resource_created(&mut h, 1, 7);
    assert_eq!(h.ground.health, Some(7));
    assert!(h.edited(7, UnitEdit::ResourceFrom(1)));
    let mut h = Mock::default().unit_type(i64::from(UNIT_TYPE_RADIO_MAN));
    land_created(&mut h, 1, 2);
    assert!(h.edited(2, UnitEdit::ResourceFrom(1)));
    assert!(h.edited(2, UnitEdit::PowerFromClass));
    assert!(h.edits[h.class_actions[0].3..].iter().any(|e| e.2 == UnitEdit::ResourceFrom(1)));
}

#[test]
fn the_paratroop_plane_comes_in_beyond_the_map() {
    let mut h = Mock::default().cruise(3.0).with_location([7.5, 8.5, 0.0]);
    let start = approach_tile([1, 3], |x, y| x == 1 && (y == 3 || y == 4 || y == 6));
    call_paratroop_plane(&mut h, 1, 2, start);
    assert_eq!(h.class_queries, [UNIT_TYPE_PARATROOPER_PLANE]);
    assert_eq!(h.ground.plane, Some([1.0, 4.0, 3.0]));
    assert_eq!(h.ground.unload, Some((40, [7, 8])));
    assert!(h.edited(40, UnitEdit::FlightTime(1_000_000)));
    assert_eq!(h.goals_queued, [(40, 41)]);
    assert_eq!(h.ground.path, Some((40, true)));
    assert_eq!(h.start_actions, [(40, ACTION_FLY)]);
}

#[test]
fn a_new_ship_sits_at_sea_level() {
    let mut h = Mock::default();
    naval_created(&mut h, 1, 2);
    let (unit, _, completed) = h.transform_reads[0];
    assert_eq!(unit, 2);
    assert!(h.edits[completed..].iter().any(|e| e.2 == UnitEdit::HealDelayFrom(1)));
    let (at, id, z) = h.transform_writes[0];
    assert!(at >= h.class_actions[0].2);
    assert_eq!((id, z), (2, 0.0));
}

#[test]
fn a_ship_arrives_slow_or_at_its_last_tile() {
    let mut h = Mock::default();
    assert!(naval_arrived(&mut h, 1, 2, 0.01));
    let mut h = Mock::default();
    h.ground.waypoints = (2, [0.5, 0.5, 3.0]);
    h.ground.hull.radius = 1.0;
    assert!(naval_arrived(&mut h, 1, 2, 0.5));
    assert!(!naval_arrived(&mut h, 1, 2, 2.0));
    let mut h = Mock::default();
    h.ground.waypoints = (0, [0.5, 0.5, 3.0]);
    assert!(!naval_arrived(&mut h, 1, 2, 0.5));
}

#[test]
fn a_fish_rots_by_its_command() {
    let mut h = Mock::default().with_command(ACTION_RESOURCES_ROTTING);
    update_resource_unit(&mut h, 1, 2);
    assert_eq!(h.ticks, [TickCall::Orbitals(2), TickCall::Resources(2)]);
    assert_eq!(h.command_reads, [(2, 0)]);
}
