use super::*;
#[derive(Default)]
struct Mock {
    hp: i32,
    amount: i32,
    category: i64,
    kind: i64,
    complex: bool,
    log: Vec<&'static str>,
}
impl UnitLife for Mock {
    fn points(&self) -> i64 {
        i64::from(self.hp)
    }
    fn write_points(&mut self, v: i32) {
        self.hp = v;
        self.log.push("write")
    }
    fn refresh(&mut self) {
        self.log.push("refresh")
    }
    fn begin_death(&mut self) {
        self.log.push("sight off")
    }
    fn complex(&self) -> bool {
        self.complex
    }
    fn death_effects(&mut self) {
        self.log.push("effects")
    }
    fn class(&self) -> (i64, i64) {
        (self.category, self.kind)
    }
    fn clear_resource(&mut self) {
        self.amount = 0;
        self.log.push("clear")
    }
    fn take(&mut self, v: i32) -> i32 {
        self.amount -= v;
        self.amount
    }
    fn restore_sight(&mut self) {
        self.log.push("sight on")
    }
    fn leave_minimap(&mut self) {
        self.log.push("minimap")
    }
    fn release_camera(&mut self) {
        self.log.push("camera")
    }
    fn taken(&mut self, keep: bool) {
        self.log.push(if keep { "keep" } else { "taken" })
    }
    fn remove(&mut self) {
        self.log.push("remove")
    }
}

struct Moves<'a> {
    log: Vec<&'static str>,
    destination: Option<bool>,
    on_entry: Option<&'a mut dyn FnMut()>,
}

impl Default for Moves<'_> {
    fn default() -> Self {
        Self { log: Vec::new(), destination: Some(true), on_entry: None }
    }
}

impl Relocation for Moves<'_> {
    fn prepare(&mut self, _: &MoveOrigin, _: (i64, i64)) {
        self.log.push("sight")
    }
    fn leave(&mut self, o: &MoveOrigin, to: (i64, i64)) -> bool {
        let same = within_region(o.coords, to, 8);
        if !same {
            self.log.push("leave region")
        }
        self.log.push("leave tile");
        same
    }
    fn relocate(&mut self, world: &mut crate::World, unit: u64, to: (i64, i64)) -> Option<bool> {
        self.log.push("relocate");
        set_moved_coordinates(world.units_mut().get_by_handle_mut(unit).unwrap(), to);
        self.destination
    }
    fn enter(&mut self, _: (i64, i64), same: bool) {
        self.log.push("enter tile");
        if !same {
            self.log.push("enter region")
        }
        if let Some(action) = &mut self.on_entry {
            action();
        }
    }
}

struct MoveOwner<'a> {
    world: &'a std::cell::RefCell<crate::World>,
    edits: usize,
}
impl crate::units::eu_more::UnitRecords for MoveOwner<'_> {
    fn records<R>(&mut self, change: impl FnOnce(&mut crate::World) -> R) -> R {
        self.edits += 1;
        change(&mut self.world.borrow_mut())
    }
}

fn moving_pair(xs: [i32; 2]) -> (std::cell::RefCell<crate::World>, [u64; 2]) {
    let mut world = crate::World::new();
    let class = crate::ids::ClassId::new(1);
    world.unit_classes_mut().insert(class, crate::world::UnitClass::new());
    let mut after = crate::units::placement::HEAD;
    let handles = xs.map(|x| {
        let (id, handle) = world.units_mut().insert(Box::new(crate::world::Unit::new(true)), false);
        let u = world.units_mut().get_mut(id).unwrap();
        u.unit.mUnitClass = Some(class);
        u.unit.mComplexUnit = Some(id);
        u.rts.mIsValid = true;
        u.rts.mTileX = x;
        u.rts.mUnitID = if after == crate::units::placement::HEAD { 1 } else { 2 };
        u.tile_node = Some(Default::default());
        crate::units::placement::link_in(&mut world, handle, after);
        after = handle as usize;
        handle
    });
    (std::cell::RefCell::new(world), handles)
}

#[test]
fn a_move_within_a_region_keeps_the_region() {
    let (world, [unit, other]) = moving_pair([10, 11]);
    let mut owner = MoveOwner { world: &world, edits: 0 };
    let mut entry = || {
        let mut w = world.borrow_mut();
        assert_eq!(w.units().first_placed().unwrap().as_handle(), unit);
        w.units_mut().get_by_handle_mut(unit).unwrap().rts.mTileX = 12;
    };
    let mut h = Moves { on_entry: Some(&mut entry), ..Default::default() };
    update_move(
        &mut owner,
        &mut h,
        unit,
        MoveOrigin { coords: (10, 10), on_tile: true, ..Default::default() },
        (11, 10),
    );
    assert_eq!(h.log, ["sight", "leave tile", "relocate", "enter tile"]);
    assert_eq!(world.borrow().units().first_placed().unwrap().as_handle(), other);
    assert_eq!(owner.edits, 2);
}
#[test]
fn a_move_into_another_region_updates_the_influence() {
    let (world, [unit, other]) = moving_pair([7, 8]);
    let mut owner = MoveOwner { world: &world, edits: 0 };
    let mut h = Moves::default();
    update_move(&mut owner, &mut h, unit, MoveOrigin { coords: (7, 0), on_tile: true, ..Default::default() }, (9, 0));
    assert_eq!(h.log, ["sight", "leave region", "leave tile", "relocate", "enter tile", "enter region"]);
    assert_eq!(world.borrow().units().first_placed().unwrap().as_handle(), other);
}

#[test]
fn leaving_the_map_sorts_in_the_position_edit_but_a_missing_map_cancels_sorting() {
    for destination in [Some(false), None] {
        let (world, [other, unit]) = moving_pair([7, 8]);
        let mut owner = MoveOwner { world: &world, edits: 0 };
        let mut h = Moves { destination, ..Default::default() };
        update_move(
            &mut owner,
            &mut h,
            unit,
            MoveOrigin { coords: (8, 0), on_tile: true, ..Default::default() },
            (OFF_MAP, 0),
        );
        assert_eq!(owner.edits, 1);
        assert_eq!(h.log, ["sight", "leave region", "leave tile", "relocate"]);
        assert_eq!(
            world.borrow().units().first_placed().unwrap().as_handle(),
            if destination.is_some() { unit } else { other }
        );
    }
}

#[test]
fn returning_to_the_map_activates_and_sorts_in_one_edit_after_entry() {
    let (world, [unit, other]) = moving_pair([OFF_MAP as i32, 7]);
    let mut owner = MoveOwner { world: &world, edits: 0 };
    let mut h = Moves::default();
    update_move(
        &mut owner,
        &mut h,
        unit,
        MoveOrigin { coords: (OFF_MAP, 0), complex: true, ..Default::default() },
        (9, 0),
    );
    assert_eq!(owner.edits, 2);
    let w = world.borrow();
    assert_eq!(w.units().first_placed().unwrap().as_handle(), other);
    assert_eq!(crate::app::active_ffi::active_list_in(&w, crate::app::active::StepList::Activate), [1]);
}

#[test]
fn unchanged_initial_and_normal_moves_have_distinct_collision_and_visibility_work() {
    let mut world = crate::World::new();
    let (key, handle) = world.units_mut().insert(Box::new(crate::world::Unit::new(true)), false);
    let unit = world.units_mut().get_mut(key).unwrap();
    unit.rts.mTileX = 3;
    unit.rts.mTileY = 4;
    unit.unit.mComplexUnit = Some(key);
    unit.complex.mCollisionResolutionCount = 7.0;
    assert!(begin_move(&mut world, handle, (3, 4), true).is_none());
    assert!(begin_move(&mut world, handle, (5, 6), false).is_none());
    let unit = world.units().get(key).unwrap();
    assert_eq!((unit.rts.mTileX, unit.rts.mTileY), (5, 6));
    assert_eq!(unit.complex.mCollisionResolutionCount, 7.0);
    assert!(begin_move(&mut world, handle, (OFF_MAP, 6), true).is_some());
    assert_eq!(world.units().get(key).unwrap().complex.mCollisionResolutionCount, 7.0);
    let origin = begin_move(&mut world, handle, (8, 9), true).unwrap();
    assert_eq!(origin.coords, (5, 6));
    let unit = world.units().get(key).unwrap();
    assert_eq!((unit.complex.mF24C, unit.complex.mCollisionResolutionCount), (7.0, 0.0));
    assert_eq!((unit.rts.mTileX, unit.rts.mTileY), (5, 6));
}

#[test]
fn a_simple_units_death_plays_its_effects_and_reports_it() {
    let mut h = Mock { hp: 5, kind: UNIT_TYPE_FARM, amount: 3, ..Default::default() };
    kill(&mut h, true, false, true);
    assert_eq!(h.log, ["sight off", "write", "effects", "clear", "sight on", "minimap", "camera", "keep"]);
    assert_eq!((h.hp, h.amount), (0, 0));
    h.log.clear();
    kill(&mut h, true, false, false);
    assert!(h.log.is_empty());
    h.hp = 10;
    h.complex = true;
    kill(&mut h, true, false, false);
    assert_eq!(h.log, ["sight off", "write", "clear", "sight on", "minimap", "camera"]);
}

#[test]
fn gathering_uses_the_current_target_and_player_records() {
    use crate::ids::{ClassId, PlayerId, StatsHandle, TilePos};
    use crate::world::{unit_class_upgrade::UnitClassUpgrade, Map, Player, Unit, UnitClass};
    let mut world = crate::World::new();
    let mine = PlayerId::new(1).unwrap();
    let theirs = PlayerId::new(2).unwrap();
    let mut p = Box::new(Player::new());
    p.rts.mPlayerID = 1;
    p.saved.mEnemies[2] = 1;
    world.set_player(mine, p);
    let mut p = Box::new(Player::new());
    p.rts.mPlayerID = 2;
    world.set_player(theirs, p);
    let mut stats = UnitClassUpgrade::new(None);
    stats.fields.mMaxHitPoints = 10;
    stats.fields.mCarryAmount = 1;
    let stats = StatsHandle::from_u64(world.register_upgrade(stats));
    let mut citizen = Unit::new(true);
    citizen.rts.mPlayer = Some(mine);
    citizen.unit.mStats = stats;

    let class = ClassId::new(2);
    let mut farm = UnitClass::new();
    farm.fields.mUnitType = UNIT_TYPE_FARM as u32;
    world.unit_classes_mut().insert(class, farm);
    let mut resource = Unit::new(true);
    resource.unit.mStats = stats;
    resource.unit.mResourceAmount = 10;
    resource.unit.mResourceType = 2;
    resource.unit.mUnitClass = Some(class);
    resource.rts.mPlayer = Some(mine);
    let (id, _) = world.units_mut().insert(Box::new(Unit::new(true)), false);
    resource.unit.mComplexUnit = Some(id);
    let land = |w: &crate::World, r: &Unit| can_gather(w, &citizen, CATEGORY_LAND_CITIZEN, r, (4, 5), (true, false));
    resource.unit.mHitPoints = 10;
    assert!(!land(&world, &resource));
    world.units_mut().get_mut(id).unwrap().complex.mIsBuilt = true;
    assert!(land(&world, &resource));
    assert!(!can_gather(&world, &citizen, CATEGORY_LAND_CITIZEN, &resource, (4, 5), (false, false)));
    resource.unit.mHitPoints = 4;
    assert!(!land(&world, &resource));
    resource.unit.mUnitClass = None;
    assert!(!land(&world, &resource));
    resource.unit.mHitPoints = 0;
    assert!(land(&world, &resource));
    resource.unit.mHitPoints = 4;
    resource.rts.mPlayer = Some(theirs);
    assert!(land(&world, &resource));

    let mut map = Box::new(Map::new(1.0));
    map.rts.mSize = 1;
    map.reserve_tiles(1);
    map.reset_grid(1);
    let (idx, _) = map.take_next_tile(0.0).unwrap();
    map.set_grid_slot(0, 0, Some(idx));
    map.tile_mut(0, 0).unwrap().set_terrain_type(TERRAIN_DEEP_WATER as i32);
    world.install_map(map);
    resource.rts.mTile = Some(TilePos::new(0, 0));
    assert!(!land(&world, &resource));

    let ship = ClassId::new(3);
    let mut naval = UnitClass::new();
    naval.fields.mCategory = CATEGORY_NAVAL as u32;
    world.unit_classes_mut().insert(ship, naval);
    resource.unit.mUnitClass = Some(ship);
    resource.unit.mResourceAmount = 0;
    let sea = |r: &Unit, ignore| can_gather(&world, &citizen, CATEGORY_NAVAL_CITIZEN, r, (0, 0), (true, ignore));
    assert!(!sea(&resource, false));
    assert!(sea(&resource, true));
    resource.rts.mPlayer = Some(mine);
    assert!(!sea(&resource, true));
}

#[test]
fn the_nearest_footprint_tile_walks_the_edge() {
    // a 3-tile unit at (10, 10); this unit at (14, 11): the nearest edge tile is (12, 11), distance 4
    assert_eq!(nearest_footprint_tile((14, 11), (10, 10), 3), (4.0, 12, 11));
    assert_eq!(nearest_footprint_tile((1, 1), (0, 0), 1), (2.0, 0, 0));
    assert_eq!(nearest_footprint_tile((11, 11), (10, 10), 3), (1.0, 10, 11));
}

#[test]
fn the_area_tile_of_a_large_unit_is_found_around_it() {
    assert_eq!(find_area_tile((5, 5), None, 2, 1, (50, 50), |x, y| (x, y) == (4, 5) || x == 6), (4, 5));
    assert_eq!(
        find_area_tile((0, 0), None, 2, 1, (2, 2), |x, y| {
            assert!((0..2).contains(&x) && (0..2).contains(&y));
            false
        }),
        (0, 0)
    );
}

#[test]
fn hit_points_set_and_an_exhausted_resource_leaves() {
    let mut h = Mock { hp: 5, category: CATEGORY_RESOURCE, amount: 12, ..Default::default() };
    set_hit_points(&mut h, 5);
    assert_eq!(h.log, ["refresh"]);
    h.log.clear();
    deplete_resource(&mut h, 10);
    assert_eq!(h.amount, 2);
    assert!(h.log.is_empty());
    deplete_resource(&mut h, 10);
    assert_eq!(h.amount, 0);
    assert_eq!(h.log, ["clear", "minimap", "taken", "remove"]);
}

#[test]
fn movement_reads_links_before_marking_and_only_changes_coordinates() {
    let mut world = crate::World::new();
    let (id, _) = world.units_mut().insert(Box::new(crate::world::Unit::new(true)), true);
    let u = world.units_mut().get_mut(id).unwrap();
    u.rts.mTileX = 12;
    u.rts.mTileY = -17;
    u.unit.mComplexUnit = Some(id);
    u.hidden_flags.store(2, std::sync::atomic::Ordering::Relaxed);
    let origin = MoveOrigin::read(&world, world.units().get(id).unwrap());
    assert_eq!(
        origin,
        MoveOrigin { off_map_time: 0, coords: (12, -17), regions: 0, on_tile: false, complex: true, owner: 0 }
    );
    let u = world.units_mut().get_mut(id).unwrap();
    set_moved_coordinates(u, (i64::from(i32::MAX) + 1, -10000));
    assert_eq!((u.rts.mTileX, u.rts.mTileY), (i32::MIN, -10000));
    assert_eq!(u.hidden_flags.load(std::sync::atomic::Ordering::Relaxed), 18);
    assert_eq!(u.unit.mComplexUnit, Some(id));
    assert!(u.rts.mTile.is_none());
}

#[test]
fn a_stationary_obstacle_checks_visibility_before_linking_even_without_a_map() {
    let mut world = crate::World::new();
    let class = crate::ids::ClassId::new(1);
    let mut item = crate::world::UnitClass::new();
    item.fields.mIsObstacle = true;
    item.fields.mIsProjectile = false;
    item.fields.mDomains = 0;
    item.fields.mMaxVelocity = 0.;
    world.unit_classes_mut().insert(class, item);
    let mut unit = Box::new(crate::world::Unit::new(true));
    let old = crate::ids::TilePos::new(2, 3);
    unit.rts.mTile = Some(old);
    unit.rts.mObjectKind.mValue = crate::units::kinds::EE_OBJECT_COMPLEX_UNIT;
    unit.unit.mUnitClass = Some(class);
    let (key, handle) = world.units_mut().insert(unit, true);
    use crate::units::hidden::EE_UNITS_HIDDEN_HIDDEN;
    use std::sync::atomic::Ordering;
    world.units().get(key).unwrap().hidden_flags.store(EE_UNITS_HIDDEN_HIDDEN, Ordering::Relaxed);
    assert!(begin_move(&mut world, handle, (9, 7), false).is_none());
    let unit = world.units().get(key).unwrap();
    assert_eq!((unit.rts.mTileX, unit.rts.mTileY, unit.rts.mTile), (9, 7, Some(old)));
    assert_eq!(unit.hidden_flags.load(Ordering::Relaxed) & EE_UNITS_HIDDEN_HIDDEN, 0);
    world.units_mut().remove(key);
    assert_eq!(write_position(&mut world, handle, (4, 5)), None);
}

#[test]
fn the_passenger_search_uses_its_original_tile_and_the_carriers_class() {
    use crate::astar::cm::{EeAStarCmRecord, EeAStarCmTable};
    let mut world = crate::World::new();
    let class = crate::ids::ClassId::new(7);
    let mut carrier_class = crate::world::UnitClass::new();
    carrier_class.fields.mTileSize = 2;
    world.unit_classes_mut().insert(class, carrier_class);
    let mut carrier = Box::new(crate::world::Unit::new(true));
    carrier.rts.mTileX = 1;
    carrier.rts.mTileY = 1;
    carrier.unit.mUnitClass = Some(class);
    let (carrier, _) = world.units_mut().insert(carrier, true);
    let mut passenger = Box::new(crate::world::Unit::new(true));
    passenger.complex.mContainer = Some(carrier);
    passenger.rts.mTileX = 5;
    passenger.rts.mTileY = 5;
    let (_, handle) = world.units_mut().insert(passenger, true);
    let mut cm = EeAStarCmRecord::new();
    cm.width = 8;
    cm.height = 8;
    let land = world.areas_mut().alloc(EeAStarCmTable::Continents).1;
    world.areas_mut().continent_mut(land).unwrap().rec.category = 1;
    cm.tables_mut().tables[EeAStarCmTable::Continents as usize] = vec![0, land];
    let mut grid = vec![0u16; 64];
    grid[4 * 8 + 5] = 1;
    grid[5 * 8 + 4] = 1;
    cm.continent_ids = Some(grid.into_boxed_slice());
    assert_eq!(area_tile_in(&world, &cm, handle, true, 1, false), (5, 5));
    assert_eq!(area_tile_in(&world, &cm, handle, true, 1, true), (4, 5));
    assert_eq!(area_tile_in(&world, &cm, handle, false, 1, true), (1, 1));
    cm.continent_ids.as_mut().unwrap()[9] = 1;
    assert_eq!(area_tile_in(&world, &cm, handle, true, 1, true), (1, 1));
}
