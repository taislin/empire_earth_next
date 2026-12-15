//! unit_sweep.rs: the sweep's pure choices.

use super::*;

#[test]
fn the_rings_go_row_sides_row() {
    let t = ring_tiles(5, 5, 2);
    assert_eq!(&t[..8], &[(4, 4), (5, 4), (6, 4), (4, 5), (6, 5), (4, 6), (5, 6), (6, 6)]);
    // ring 2: its top row of five, then the sides of the three middle rows, then the bottom row
    assert_eq!(t.len(), 8 + 16);
    assert_eq!(t[8], (3, 3));
    assert_eq!(t[13], (3, 4));
    assert_eq!(t[14], (7, 4));
}

#[test]
fn the_swept_models_and_categories() {
    let model = |kind| ClassInfo { model: Some(kind), ..ClassInfo::default() };
    assert!(swept(model(1), 0x10));
    assert!(swept(model(11), 0x10));
    assert!(!swept(ClassInfo::default(), 0x10), "no model");
    assert!(!swept(model(0), 0x10), "the land model");
    assert!(!swept(ClassInfo { building: true, ..model(1) }, 0x10), "a building");
    assert!(!swept(ClassInfo { land_building: true, ..model(2) }, 0x10), "a land building");
    assert!(!swept(model(5), CATEGORY_TORPEDO));
    assert!(!swept(model(9), CATEGORY_BOMB));
}

#[test]
fn producers_by_traffic_and_domain() {
    assert_eq!(producer_for(true, 1, 0), Some(Some(AIRPORT)));
    assert_eq!(producer_for(true, 3, 0), Some(Some(2)));
    assert_eq!(producer_for(true, 0, 0), Some(None));
    assert_eq!(producer_for(true, 5, 0), Some(None));
    assert_eq!(producer_for(false, 0, MOVEMENT_SPACE | MOVEMENT_SEA), Some(Some(SPACE_CARRIER)));
    assert_eq!(producer_for(false, 0, MOVEMENT_SEA), Some(Some(DOCK)));
    assert_eq!(producer_for(false, 0, 2), None);
}

#[test]
fn targets_fall_back_to_the_town() {
    assert_eq!(target_of(MOVEMENT_SPACE, 0, 9, 8, 7, 6), 9);
    assert_eq!(target_of(MOVEMENT_SPACE, 0, 0, 8, 7, 6), 6);
    assert_eq!(target_of(MOVEMENT_SEA, 0, 9, 8, 7, 6), 8);
    assert_eq!(target_of(MOVEMENT_SEA, 0, 9, 0, 7, 6), 7);
    assert_eq!(target_of(1, 2, 9, 8, 7, 6), 8);
    assert_eq!(target_of(1, 1, 9, 8, 7, 6), 6);
    assert_eq!(target_of(1, 2, 9, 0, 7, 6), 6);
}

#[test]
fn production_uses_list_order_and_rechecks_the_current_arena() {
    use crate::ids::{ClassId, StatsHandle};
    use crate::world::{unit::Unit, unit_class::UnitClass, unit_class_upgrade::UnitClassUpgrade};
    let mut world = crate::World::new();
    let class_id = ClassId::new(4);
    let class = UnitClass::new();
    let handle = class.as_handle();
    world.unit_classes_mut().insert(class_id, class);
    let mut armed = UnitClassUpgrade::new(Some(class_id));
    armed.fields.mAttack = 10.0;
    let stats = world.register_upgrade(armed);
    let mut insert = |id| {
        let mut u = Box::new(Unit::new(true));
        u.rts.mObjectKind.mValue = crate::units::kinds::EE_OBJECT_COMPLEX_UNIT;
        u.rts.mUnitID = id;
        u.unit.mUnitClass = Some(class_id);
        let (uid, h) = world.units_mut().insert(u, true);
        world.units_mut().get_mut(uid).unwrap().unit.mComplexUnit = Some(uid);
        (uid, h)
    };
    let (first, head) = insert(12);
    let (second, tail) = insert(11);
    let (last, _) = insert(10);
    world.units_mut().get_mut(first).unwrap().rts.mNext = Some(second);
    let unit = world.units_mut().get_mut(second).unwrap();
    unit.rts.mNext = Some(last);
    unit.unit.mStats = StatsHandle::from_u64(stats);
    let mut player = crate::world::Player::new();
    player.objects.mFirstUnit = crate::units::player_objects::UnitPtrHandle::from_raw(head as usize);
    let p = PlayerView::from_player(&player);
    assert_eq!(produced_unit(&world, p, handle, 10), Some((tail, true)));
    assert_eq!(produced_unit(&world, p, handle, 11), Some((head, false)));
    assert_eq!(produced_unit(&world, p, handle, 12), None);
    let mut classes = 5..9;
    let mut failed = 0;
    let request =
        Production { class: handle, index: 3, domains: 1, producer: Producer { unit: head, class: 0 }, before: 10 };
    let next = next_production(&world, p, head, &[0; 5], &mut classes, Some(request), &mut failed);
    assert!(matches!(next, Some(ProductionStep::Order { unit, attack: true, .. }) if unit == tail));
    assert_eq!((classes.start, failed), (5, 0)); // order runs before scanning another class
    world.units_mut().remove(second);
    assert_eq!(produced_unit(&world, p, handle, 10), Some((head, false)));
}

#[test]
fn completion_runs_after_placement_and_before_grounding() {
    // try_lock exposes a borrow accidentally held across placement, finish or grounding.
    struct Fixture(std::sync::Mutex<crate::World>);
    impl GameWorld for Fixture {
        fn read(&self, _: &'static Location<'static>, f: &mut dyn FnMut(&crate::World)) {
            f(&self.0.try_lock().unwrap());
        }
        fn write(&self, _: &'static Location<'static>, f: &mut dyn FnMut(&mut crate::World)) {
            f(&mut self.0.try_lock().unwrap());
        }
    }

    struct Placement<'a> {
        owner: &'a Fixture,
        unit: u64,
        player: u64,
        placed: bool,
    }
    impl PlacementHost for Placement<'_> {
        fn create_unit(&mut self, class: u64, player_id: i32, tile: (i64, i64)) -> u64 {
            assert_eq!((class, player_id, tile), (1, 2, (3, 4)));
            self.unit
        }
        fn add_pending(&mut self, player: u64) {
            assert_eq!(player, self.player);
        }
        fn flush_placements(&mut self) {
            self.owner.write(Location::caller(), &mut |w| {
                let u = w.units_mut().get_by_handle_mut(self.unit).unwrap();
                u.rts.mTileNode = crate::ids::TileNodeHandle::from_u64(u64::from(self.placed));
            });
        }
        fn place_on_ground(&mut self, unit: u64) {
            assert_eq!(unit, self.unit);
            self.owner.read(Location::caller(), &mut |w| {
                assert_eq!(w.units().get_by_handle(unit).unwrap().rts.mUnitID, if self.placed { 8 } else { 7 });
            });
        }
    }
    let mut world = crate::World::new();
    let mut p = Box::new(crate::world::Player::new());
    p.rts.mPlayerID = 2;
    let slot = crate::ids::PlayerId::new(2).unwrap();
    world.set_player(slot, p);
    let player = world.player_handle(slot);
    let mut u = Box::new(crate::world::unit::Unit::new(true));
    u.rts.mObjectKind.mValue = crate::units::kinds::EE_OBJECT_COMPLEX_UNIT;
    u.rts.mUnitID = 7;
    let (id, unit) = world.units_mut().insert(u, false);
    world.units_mut().get_mut(id).unwrap().unit.mComplexUnit = Some(id);
    let owner = Fixture(std::sync::Mutex::new(world));
    let mut host = Placement { owner: &owner, unit, player, placed: false };
    let mut finish = |complex| {
        assert_eq!(complex, unit);
        owner.write(Location::caller(), &mut |w| {
            let u = w.units_mut().get_by_handle_mut(complex).unwrap();
            assert!(u.rts.mTileNode.is_some());
            u.rts.mUnitID += 1;
        });
    };
    assert_eq!(create(&mut host, &owner, 1, player, (3, 4), &mut finish), 7);
    host.placed = true;
    assert_eq!(create(&mut host, &owner, 1, player, (3, 4), &mut finish), 8);
}

#[test]
fn production_resumes_after_callbacks_and_rechecks_the_producer() {
    use crate::ids::{ClassId, SavedUnitId, TileNodeHandle};
    use crate::world::{unit::Unit, unit_class::UnitClass, unit_class_fields::PhysicsModelHandle};
    let mut world = crate::World::new();
    for index in [2, 4] {
        let mut class = UnitClass::new();
        class.fields.mAirTrafficType = 1;
        class.fields.mCategory = 3;
        class.links.mPhysicsModel = PhysicsModelHandle::from_ptr(crate::units::pm::ee_units_pm_model(1).cast());
        world.unit_classes_mut().insert(ClassId::new(index), class);
    }
    let mut airport = Box::new(Unit::new(true));
    airport.unit.mHitPoints = 1;
    airport.unit.mUnitClass = Some(ClassId::new(2));
    airport.rts.mObjectKind.mValue = crate::units::kinds::EE_OBJECT_COMPLEX_UNIT;
    airport.rts.mUnitID = 42;
    let (id, handle) = world.units_mut().insert(airport, false);
    let u = world.units_mut().get_mut(id).unwrap();
    u.unit.mComplexUnit = Some(id);
    u.rts.mTileNode = TileNodeHandle::from_u64(id.to_raw());
    world.units_mut().register_saved_id(SavedUnitId::new(42), id);
    let mut owner = crate::world::Player::new();
    owner.objects.mFirstUnit = crate::units::player_objects::UnitPtrHandle::from_raw(handle as usize);
    let player = PlayerView::from_player(&owner);
    assert_eq!(anchor(&world, player), handle);
    let producers = [42, 0, 0, 0, 0];
    let mut failed = 0;
    let mut classes = (0..world.class_count()).step_by(2);
    let anchor = world.units().get(id).unwrap();
    assert_eq!(producer_plan(&world, anchor, 42, 2), None);
    assert_eq!(producer_plan(&world, anchor, 0, 3), None);
    let Some(ProductionStep::Produce(plan)) =
        next_production(&world, player, 100, &producers, &mut classes, None, &mut failed)
    else {
        panic!("expected the first producer request")
    };
    assert_eq!(plan.producer.class, plan.class);
    assert_eq!((plan.producer.unit, plan.index, plan.before), (handle, 2, 42));
    assert_eq!(failed, 0);
    world.units_mut().get_mut(id).unwrap().unit.mHitPoints = 0;
    assert_eq!(super::anchor(&world, player), 0);
    let replacement = producer_plan(&world, world.units().get(id).unwrap(), 42, 2).unwrap();
    assert_eq!(replacement.0, plan.class);
    // The first producer reported success without adding a unit. The same
    // scan must count that miss and the second class's now-dead producer.
    assert_eq!(next_production(&world, player, 100, &producers, &mut classes, Some(plan), &mut failed), None);
    assert_eq!(failed, 2);
}
