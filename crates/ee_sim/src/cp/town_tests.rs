//! The town over a fake world: buildings by address, the tile set and hull as a list.

use std::collections::BTreeMap;

use super::town::*;

const PLAYER: u64 = 0x7000;

#[derive(Default)]
struct World {
    units: BTreeMap<u64, EeTownUnit>,
    tiles: Vec<Point>,
    patrol_points: usize,
    created: usize,
    /// the connected continents: (id, category, the closest points' separation)
    continents: Vec<(u16, i64, i32)>,
    closest_asked: usize,
}

impl World {
    fn building(&mut self, p: u64, x: i32, y: i32, influence: i32, unit_type: i32, wall: bool) {
        let u = EeTownUnit {
            influence: influence as _,
            wall,
            unit_type: unit_type as _,
            area_x: x as _,
            area_y: y as _,
            player: PLAYER,
            ..Default::default()
        };
        self.units.insert(p, u);
    }
}
impl TownHost for World {
    fn unit(&self, unit: u64) -> EeTownUnit {
        self.units[&unit]
    }
    fn is_town_unit(&self, _: u64) -> bool {
        true
    }
    fn has_tiles(&self) -> bool {
        !self.tiles.is_empty()
    }
    fn hull_contains(&self, p: Point) -> bool {
        self.tiles.contains(&p)
    }
    fn hull_points(&self) -> Vec<Point> {
        self.tiles.clone()
    }
    fn insert_tile(&mut self, p: Point) {
        if !self.contains_tile(p) {
            self.tiles.push(p)
        }
    }
    fn contains_tile(&self, p: Point) -> bool {
        self.tiles.contains(&p)
    }
    fn remove_tile(&mut self, p: Point) {
        self.tiles.retain(|&q| q != p)
    }
    fn tiles(&self, _: Option<u64>) -> Vec<Point> {
        self.tiles.clone()
    }
    fn create(&mut self, _: &[Point]) {
        self.created += 1;
    }
    fn set_hull(&mut self, _: &[Point]) {
        self.created += 1;
    }
    fn clear_hull(&mut self) {}
    fn closest_hull(&self, _: Point) -> Point {
        self.tiles.first().copied().unwrap_or_default()
    }
    fn continent_at(&self, _: Point) -> u16 {
        1
    }
    fn connected(&self, _: u16) -> Vec<u16> {
        self.continents.iter().map(|c| c.0).collect()
    }
    fn category(&self, id: u16) -> i64 {
        self.continents.iter().find(|c| c.0 == id).map_or(-1, |c| c.1)
    }
    fn closest_points(&mut self, id: u16) -> Option<(Point, Point)> {
        let d = self.continents.iter().find(|c| c.0 == id)?.2;
        self.closest_asked += 1;
        Some(((0, 0), (d, 0)))
    }
    fn find_patrol(&mut self, _: &mut EeTownFields) {}
    fn new_patrol(&mut self, f: &mut EeTownFields) {
        f.mPatrolGroup = crate::ids::PatrolGroupId::from_raw(0x1_0000_0001);
    }
    fn set_patrol(&mut self, _: &EeTownFields, points: &[Point]) {
        self.patrol_points = points.len();
    }
    fn drop_patrol(&mut self, f: &mut EeTownFields) {
        f.mPatrolGroup = None;
    }
    fn flags(&self) -> (bool, bool) {
        (false, false)
    }
}

fn fields() -> EeTownFields {
    EeTownFields {
        mPlayer: crate::units::player_objects::HumanPlayerHandle::from_raw(PLAYER as usize),
        ..Default::default()
    }
}

#[test]
fn a_town_checks_the_owner_before_accepting_its_first_unit() {
    let mut w = World::default();
    w.building(7, 1, 2, 10, 0x24, false);
    let mut f = EeTownFields::default();
    assert!(!Town::new(&mut w, &mut f).can_take(7));
    f = fields();
    assert!(Town::new(&mut w, &mut f).can_take(7));
}

#[test]
fn buildings_count_and_walls_count_a_tenth() {
    let mut w = World::default();
    w.building(0x100, 10, 10, 50, 0x24, false);
    w.building(0x200, 11, 10, 25, 0x30, true);
    w.building(0x300, 40, 40, 10, 0x30, false);
    let mut f = fields();
    let mut t = Town::new(&mut w, &mut f);
    t.reset();
    assert!(t.add_unit(0x100));
    assert!(t.add_unit(0x200));
    // too far from the hull for CanTake (the reach is 256 squared tiles; AddUnit itself takes any once there are tiles)
    assert!(!t.can_take(0x300));
    assert_eq!((f.mNumUnits, f.mNumDocks, f.mNumWalls, f.mL80, f.mValue), (2, 1, 1, 1, 52));
    assert_eq!((f.mContinent, f.mReach), (1, 0x100));
    // the second tile made a hull of two points: a patrol group with them
    assert!(f.mPatrolGroup.is_some());
    assert_eq!(w.patrol_points, 2);
}

#[test]
fn a_removal_counts_down_to_zero_at_least() {
    let mut w = World::default();
    w.building(0x100, 10, 10, 50, 0x42, false);
    let mut f = fields();
    let mut t = Town::new(&mut w, &mut f);
    t.reset();
    t.add_unit(0x100);
    assert_eq!(f.mNumAirports, 1);
    let mut t = Town::new(&mut w, &mut f);
    assert!(t.remove_unit(0x100));
    // an empty town takes any building: its tile is not there, the counters stay at 0
    assert!(!t.remove_unit(0x100));
    assert_eq!((f.mNumAirports, f.mNumUnits, f.mL80, f.mValue), (0, 0, 0, 0));
    assert!(w.tiles.is_empty());
}

#[test]
fn a_merge_adds_the_counters_and_tiles() {
    let mut w = World::default();
    let mut f = EeTownFields { mNumUnits: 2, mValue: 10, ..Default::default() };
    let o = EeTownFields { mNumUnits: 3, mValue: 5, mNumDocks: 1, ..Default::default() };
    w.tiles = vec![(1, 1), (2, 2)];
    Town::new(&mut w, &mut f).merge(0x900, &o);
    assert_eq!((f.mNumUnits, f.mValue, f.mNumDocks), (5, 15, 1));
}

#[test]
fn near_water_asks_the_water_and_space_continents_only() {
    // from the last: a cliff (3: not asked), a space continent 9 tiles off, a water continent 11 tiles off
    let mut w = World { tiles: vec![(1, 1)], continents: vec![(2, 2, 11), (3, 4, 9), (4, 3, 1)], ..Default::default() };
    let mut f = EeTownFields { mContinent: 1, ..Default::default() };
    assert!(!Town::new(&mut w, &mut f).update_near_water());
    assert_eq!((f.mNearWater, f.mNearMapEdge, w.closest_asked), (false, true, 2));
}

/// A town body's copy is merged back member by member: what the body changed lands, and a member written in place
/// meanwhile by nested code (the patrol group's holders) is kept.
#[test]
fn a_bodys_changes_merge_over_a_nested_write() {
    let before = EeTownFields { mNumUnits: 3, ..Default::default() };
    let mut after = before;
    after.mNumUnits = 4;
    let mut stored = before;
    stored.mPatrolGroup = crate::ids::PatrolGroupId::from_raw(0x1_0000_0001);
    let nested = stored.mPatrolGroup;
    stored.merge_changed(&before, after);
    assert_eq!((stored.mNumUnits, stored.mPatrolGroup), (4, nested));
}
