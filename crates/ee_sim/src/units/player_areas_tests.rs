use super::*;
use crate::units::player::EeUnitsPlayerFields;
use crate::units::player_save::EeUnitsPlayerSaved;
use crate::units::player_stats::EeUnitsPlayerStats;
use crate::units::player_units::EeUnitsPlayerUnit;

/// The player's areas: towns and herds by address (towns 100.., herds 200..) with the units they hold or can take
/// and their tile counts; the units (1..) as the bookkeeping's records; the random draw's answer; the log of the
/// changes.
#[derive(Default)]
struct World {
    towns: Vec<u64>,
    herds: Vec<u64>,
    takes: Vec<(u64, u64)>,
    holds: Vec<(u64, u64)>,
    tiles: Vec<(u64, i32)>,
    contains: Vec<(u64, (i32, i32))>,
    units: Vec<EeUnitsPlayerUnit>,
    town_units: Vec<u64>,
    animals: Vec<u64>,
    holder: u64,
    random: i32,
    groups: Vec<(u64, u64)>,
    reject: bool,
    points: Vec<u64>,
    patrols: Vec<(u64, u64, u64)>,
    log: Vec<String>,
}

impl PlayerHost for World {
    fn next_unit(&mut self, previous: u64) -> u64 {
        if (previous as usize) < self.units.len() {
            previous + 1
        } else {
            0
        }
    }
    fn unit_info(&mut self, unit: u64) -> EeUnitsPlayerUnit {
        self.units[unit as usize - 1]
    }
    fn areas(&mut self) -> &mut dyn Areas {
        self
    }
}
impl World {
    fn list(&self, kind: AreaKind) -> &[u64] {
        match kind {
            Town => &self.towns,
            Herd => &self.herds,
        }
    }
    fn list_mut(&mut self, kind: AreaKind) -> &mut Vec<u64> {
        match kind {
            Town => &mut self.towns,
            Herd => &mut self.herds,
        }
    }
}
impl Areas for World {
    fn count(&self, kind: AreaKind) -> usize {
        self.list(kind).len()
    }
    fn at(&self, kind: AreaKind, index: usize) -> u64 {
        self.list(kind)[index]
    }
    fn town_unit(&self, unit: u64) -> bool {
        self.town_units.contains(&unit)
    }
    fn animal(&self, unit: u64) -> bool {
        self.animals.contains(&unit)
    }
    fn can_take(&self, _: AreaKind, area: u64, unit: u64) -> bool {
        self.takes.contains(&(area, unit))
    }
    fn herd_has(&self, herd: u64, unit: u64) -> bool {
        self.holds.contains(&(herd, unit))
    }
    fn add(&mut self, kind: AreaKind, area: u64, unit: u64) -> bool {
        self.log.push(format!("add {kind:?} {area} {unit}"));
        !self.reject
    }
    fn remove(&mut self, kind: AreaKind, area: u64, unit: u64) {
        self.log.push(format!("remove {kind:?} {area} {unit}"));
    }
    fn choose_herd(&mut self, _: u64, candidates: &[u64]) -> u64 {
        select_herd(
            candidates,
            self.holder,
            |herd, unit| self.holds.contains(&(herd, unit)),
            |hi| {
                self.log.push(format!("random 0 {hi}"));
                self.random
            },
        )
    }
    fn tiles(&self, area: u64) -> i32 {
        self.tiles.iter().find(|t| t.0 == area).map_or(1, |t| t.1)
    }
    fn town_contains(&self, town: u64, tile: (i32, i32)) -> bool {
        self.contains.contains(&(town, tile))
    }
    fn area_tile(&mut self, unit: u64) -> (i32, i32) {
        self.assignment_tile(unit)
    }
    fn assignment_tile(&self, unit: u64) -> (i32, i32) {
        (unit as i32 * 10, unit as i32 * 10 + 1)
    }
    fn create(&mut self, kind: AreaKind, unit: u64) -> u64 {
        self.log.push(format!("new {kind:?} {unit}"));
        match kind {
            Town => 150,
            Herd => 250,
        }
    }
    fn publish(&mut self, area: u64) {
        self.log.push(format!("publish {area}"));
    }
    fn append(&mut self, kind: AreaKind, area: u64) {
        self.log.push(format!("append {area}"));
        self.list_mut(kind).push(area);
    }
    fn unregister(&mut self, area: u64) {
        self.log.push(format!("unregister {area}"));
    }
    fn erase(&mut self, kind: AreaKind, index: usize) {
        self.log.push(format!("erase {kind:?} {index}"));
        self.list_mut(kind).remove(index);
    }
    fn delete(&mut self, _: AreaKind, area: u64) {
        self.log.push(format!("delete {area}"));
    }
    fn merge_members(&mut self, town: u64, old: u64) {
        self.log.push(format!("merge {town} {old}"));
    }
    fn group(&self, town: u64) -> u64 {
        self.groups.iter().find(|g| g.0 == town).map_or(0, |g| g.1)
    }
    fn refresh(&mut self, town: u64) {
        self.log.push(format!("refresh {town}"));
    }
    fn last_point(&self, _: u64) -> u64 {
        self.points.last().copied().unwrap_or(0)
    }
    fn remove_point(&mut self, group: u64, point: u64) {
        assert_eq!(self.points.pop(), Some(point));
        self.log.push(format!("remove {group} {point}"));
    }
    fn unpatrol(&mut self, point: u64) {
        self.log.push(format!("unpatrol {point}"));
    }
    fn kill(&mut self, point: u64) {
        self.log.push(format!("kill {point}"));
    }
    fn queue_kill(&mut self, point: u64) {
        self.log.push(format!("queue {point}"));
    }
    fn retain(&mut self, group: u64) {
        self.log.push(format!("retain {group}"));
    }
    fn release(&mut self, group: u64) {
        self.log.push(format!("release {group}"));
    }
    fn next_patrol(&self, previous: u64) -> Option<(u64, u64)> {
        self.patrols.iter().find(|u| u.0 > previous).map(|u| (u.0, u.1))
    }
    fn patrol_group(&self, goal: u64) -> u64 {
        self.patrols.iter().find(|u| u.1 == goal).unwrap().2
    }
    fn set_patrol(&mut self, goal: u64, group: u64) {
        self.log.push(format!("set {goal} {group}"));
    }
}

fn run<R>(w: &mut World, body: impl FnOnce(&mut Player<World>) -> R) -> R {
    let saved = std::rc::Rc::new(std::cell::RefCell::new(EeUnitsPlayerSaved::default()));
    let fields = std::rc::Rc::new(std::cell::RefCell::new(EeUnitsPlayerFields::default()));
    let stats = EeUnitsPlayerStats::default();
    let mut p =
        Player { h: w, backing: crate::units::player::PlayerBacking::Test { saved, fields, stats: Some(&stats) } };
    body(&mut p)
}

#[test]
fn a_town_building_joins_the_only_town_or_a_new_one() {
    let mut w = World { towns: vec![100, 101], town_units: vec![1, 2], takes: vec![(101, 1)], ..Default::default() };
    assert!(run(&mut w, |p| p.add_unit_to_town(1)));
    assert!(run(&mut w, |p| p.add_unit_to_town(2)));
    assert!(!run(&mut w, |p| p.add_unit_to_town(3)), "not a town building");
    assert_eq!(w.log, ["add Town 101 1", "new Town 2", "publish 150", "add Town 150 2", "append 150"]);
}

#[test]
fn of_several_towns_the_largest_merges_the_others() {
    let mut w = World {
        towns: vec![100, 101, 102],
        town_units: vec![1],
        takes: vec![(100, 1), (101, 1), (102, 1)],
        tiles: vec![(100, 5), (101, 9), (102, 5)],
        groups: vec![(100, 7), (101, 8)],
        patrols: vec![(1, 3, 7)],
        ..Default::default()
    };
    assert!(run(&mut w, |p| p.add_unit_to_town(1)));
    assert_eq!(
        w.log,
        [
            "merge 101 100",
            "unregister 100",
            "erase Town 0",
            "retain 7",
            "delete 100",
            "merge 101 102",
            "unregister 102",
            "erase Town 1",
            "delete 102",
            "add Town 101 1",
            "set 3 8",
            "release 7"
        ]
    );
    // a tie keeps the later of the list's walk (the first found from the back)
    let mut w = World {
        towns: vec![100, 101],
        town_units: vec![1],
        takes: vec![(100, 1), (101, 1)],
        tiles: vec![(100, 5), (101, 5)],
        ..Default::default()
    };
    run(&mut w, |p| p.add_unit_to_town(1));
    assert_eq!(w.log, ["merge 100 101", "unregister 101", "erase Town 1", "delete 101", "add Town 100 1"]);
}

#[test]
fn an_animal_joins_a_herd_by_its_holder_or_at_random() {
    let mut w = World {
        herds: vec![200, 201, 202],
        animals: vec![1],
        takes: vec![(200, 1), (201, 1), (202, 1)],
        holder: 9,
        holds: vec![(201, 9), (202, 9)],
        ..Default::default()
    };
    assert!(run(&mut w, |p| p.add_unit_to_herd(1)));
    assert_eq!(w.log, ["add Herd 201 1"]);
    w.log.clear();
    w.holds.clear();
    w.random = 0;
    run(&mut w, |p| p.add_unit_to_herd(1));
    assert_eq!(w.log, ["random 0 2", "add Herd 202 1"], "the candidates from the back: index 0 is the last herd");
    // a herd that holds it already: nothing
    w.log.clear();
    w.holds = vec![(202, 1)];
    assert!(run(&mut w, |p| p.add_unit_to_herd(1)));
    assert!(w.log.is_empty());
    // none can take it: a new herd
    w.takes.clear();
    w.holds.clear();
    run(&mut w, |p| p.add_unit_to_herd(1));
    assert_eq!(w.log, ["new Herd 1", "publish 250", "add Herd 250 1", "append 250"]);
}

#[test]
fn leaving_units_drop_the_emptied_areas() {
    let mut w = World {
        herds: vec![200, 201],
        towns: vec![100, 101],
        animals: vec![1],
        town_units: vec![2],
        holds: vec![(200, 1), (201, 1)],
        tiles: vec![(200, 0), (201, 3), (100, 0)],
        contains: vec![(100, (20, 21)), (101, (20, 21))],
        ..Default::default()
    };
    run(&mut w, |p| {
        p.remove_unit_from_herd(1);
        p.remove_unit_from_town(2);
    });
    assert_eq!(
        w.log,
        [
            "remove Herd 201 1",
            "remove Herd 200 1",
            "unregister 200",
            "erase Herd 0",
            "delete 200",
            "remove Town 101 2",
            "remove Town 100 2",
            "unregister 100",
            "erase Town 0",
            "delete 100"
        ]
    );
}

#[test]
fn the_assignments_take_the_units_no_area_holds() {
    let unit = |complex: u64, land: bool| EeUnitsPlayerUnit { complex, land_building: land, ..Default::default() };
    let mut w = World {
        units: vec![unit(1, true), unit(2, true), unit(3, false), unit(0, true)],
        towns: vec![100],
        contains: vec![(100, (10, 11))],
        town_units: vec![2],
        animals: vec![3],
        ..Default::default()
    };
    run(&mut w, |p| {
        p.assign_towns();
        p.assign_herds();
    });
    // unit 1's tile is in town 100; unit 2 joins a new town; every town gets its patrol; unit 3 a new herd
    assert_eq!(
        w.log,
        [
            "new Town 2",
            "publish 150",
            "add Town 150 2",
            "append 150",
            "refresh 150",
            "refresh 100",
            "new Herd 3",
            "publish 250",
            "add Herd 250 3",
            "append 250"
        ]
    );
}

#[test]
fn a_rejected_herd_is_deleted_without_listing() {
    let mut w = World { reject: true, ..Default::default() };
    assert!(!w.new_area(Herd, 5));
    assert!(w.herds.is_empty());
    assert_eq!(w.log, ["new Herd 5", "publish 250", "add Herd 250 5", "delete 250"]);
}
#[test]
fn patrol_points_die_before_retaining_the_group_and_deleting_the_town() {
    let mut w = World { towns: vec![10, 20], groups: vec![(20, 77)], points: vec![55], ..Default::default() };
    assert_eq!(w.merge(10, 20), 77);
    assert_eq!(
        w.log,
        [
            "merge 10 20",
            "unregister 20",
            "erase Town 1",
            "remove 77 55",
            "unpatrol 55",
            "kill 55",
            "queue 55",
            "retain 77",
            "delete 20"
        ]
    );
    w.log.clear();
    assert_eq!(w.merge(10, 20), 0);
    assert_eq!(w.log, ["merge 10 20", "unregister 20"]);
}
#[test]
fn patrol_goals_move_before_releasing_both_old_groups() {
    let mut w = World { patrols: vec![(1, 100, 62), (2, 101, 63), (3, 102, 61)], ..Default::default() };
    w.repatrol(10, &[61, 62]);
    assert!(w.log.is_empty());
    w.groups.push((10, 70));
    w.ensure_patrol(10);
    w.repatrol(10, &[61, 62]);
    assert_eq!(w.log, ["set 100 70", "set 102 70", "release 61", "release 62"]);
}
#[test]
fn only_off_map_buildings_use_the_floored_last_position() {
    let last = ee_base::math::types::Ge3DPoint { x: 7.5, y: -1.2, ..Default::default() };
    assert_eq!(assignment_tile((3, -2), OFF_MAP, last), (7, -2));
    assert_eq!(assignment_tile((3, -2), 3, last), (3, -2));
}

#[test]
fn area_sequences_are_world_owned_and_only_consume_valid_requests() {
    let mut world = crate::World::new();
    let other = crate::World::new();
    world.area_ids = AreaIds { town: i32::MAX, herd: u16::MAX };
    let Some(Reservation::Town(handle)) = reserve(&mut world, Town, 77, 0) else { panic!("missing town") };
    let town = world.towns().get(handle).unwrap();
    assert_eq!(town.town.mTownID, i32::MIN);
    assert_eq!(town.town.mPlayer.raw(), 77);
    assert_eq!(town.town.mReach, 0x100);
    assert!(town.town.mPatrolGroup.is_none());
    assert_eq!(town.area.area.area_type, 5);
    assert!(!other.towns().contains(handle));
    assert_eq!(reserve(&mut world, Herd, 77, 0), None);
    assert_eq!(world.area_ids.herd, u16::MAX);
    let class_id = crate::ids::ClassId::new(7);
    let mut class = crate::world::UnitClass::new();
    class.fields.mAnimalID = 32;
    world.unit_classes_mut().insert(class_id, class);
    let mut unit = Box::new(crate::world::unit::Unit::new(false));
    unit.unit.mUnitClass = Some(class_id);
    let (_, handle) = world.units_mut().insert(unit, false);
    assert_eq!(reserve(&mut world, Herd, 77, handle), Some(Reservation::Herd { animal: 32, id: 0 }));
    assert_eq!(other.area_ids, AreaIds::default());
    assert_eq!(world.area_ids.town, i32::MIN);
}
