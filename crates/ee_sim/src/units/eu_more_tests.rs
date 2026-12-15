use super::*;
use crate::ids::UnitId;
use crate::world::Unit;

#[derive(Debug, PartialEq)]
enum Event {
    ComplexReset,
    Move((i32, i32)),
    Free(u8),
    Retire(UnitId),
    Removed,
    Media(bool, bool),
    Deactivate,
    Invalidate,
    Release(u64),
    Reference(u64),
    Draw(i32, i32),
    Regrow(i32, i32),
    Renew(u32),
}
use Event::*;

struct Fixture {
    world: crate::World,
    log: Vec<Event>,
    rock: bool,
    due: bool,
}
impl Fixture {
    fn new() -> Self {
        Self { world: crate::World::new(), log: vec![], rock: false, due: true }
    }
    fn add(&mut self) -> (UnitId, u64) {
        self.world.units_mut().insert(Box::new(Unit::new(true)), false)
    }
    fn unit(&self, u: u64) -> &Unit {
        rec::unit_in(&self.world, u).unwrap()
    }
}
impl UnitRecords for Fixture {
    fn records<R>(&mut self, change: impl FnOnce(&mut crate::World) -> R) -> R {
        change(&mut self.world)
    }
}
impl Lifecycle for Fixture {
    fn reset_complex(&mut self, u: u64) {
        let unit = self.unit(u);
        assert_eq!(unit.rts.mObjectKind.mValue, EE_OBJECT_COMPLEX_UNIT);
        assert_eq!(unit.rts.mUnitID, u32::MAX);
        assert_eq!(unit.rts.mTileX, -10000);
        assert_eq!(unit.unit.mHitPoints, 0);
        assert!(unit.waypoints.is_some());
        self.log.push(ComplexReset)
    }
    fn move_to(&mut self, _: u64, tile: (i32, i32)) {
        self.log.push(Move(tile))
    }
    fn free_node(&mut self, u: u64) {
        self.log.push(Free(self.unit(u).rts.mObjectKind.mValue))
    }
    fn retire(&mut self, id: UnitId) {
        assert_eq!(self.world.units().holders(id), Some(0));
        self.log.push(Retire(id))
    }
    fn removed(&mut self, _: u64) {
        self.log.push(Removed)
    }
    fn media(&mut self, _: u64, load: bool, bg: bool) {
        self.log.push(Media(load, bg))
    }
    fn invalidate(&mut self, u: u64) {
        // Observe the real queued deactivation before invalidating its unit.
        let waiting = crate::app::active::Lists::InWorld(&std::cell::RefCell::new(&mut self.world)).take_unborn();
        if !waiting.is_empty() {
            assert_eq!(waiting, [u]);
            assert_eq!(self.unit(u).unit.mHitPoints, 0);
            self.log.push(Deactivate)
        }
        self.log.push(Invalidate)
    }
    fn release(&mut self, u: u64) {
        self.log.push(Release(u))
    }
    fn reference(&mut self, u: u64) {
        self.log.push(Reference(u))
    }
}
impl Forest for Fixture {
    fn kind(&self, _: u64) -> u32 {
        if self.rock {
            0x2fb
        } else {
            1
        }
    }
    fn due_forest(&mut self, unit: u64) -> Option<Regrowth> {
        assert!(!self.rock);
        self.due.then(|| Regrowth::capture(&self.world, unit, 40))
    }
    fn citizen(&self, by: u64) -> bool {
        by == 7
    }
    fn draw(&mut self, _: &Regrowth, min: i32, max: i32) -> i32 {
        self.log.push(Draw(min, max));
        min
    }
    fn regrow(&mut self, site: &Regrowth, r: i32, c: i32) {
        assert_eq!(site.forest, 40);
        assert_eq!(site.tile, (0, 0));
        self.world.shared.clock.update(|tick| tick.mGameTime = i32::MAX);
        self.world.shared.clock.publish();
        self.log.push(Regrow(r, c))
    }
    fn renew(&mut self, _: u64, next: u32) {
        self.log.push(Renew(next))
    }
}

#[test]
fn remove_unloads_in_the_background_unless_shutting_down() {
    let mut h = Fixture::new();
    let (_, u) = h.add();
    remove(&mut h, u, true);
    assert_eq!(h.log, [Removed, Media(false, true), Invalidate]);
    h.log.clear();
    h.world.shared.begin_shutdown();
    let class = crate::ids::ClassId::new(1);
    h.world.unit_classes_mut().insert(class, crate::world::UnitClass::new());
    let unit = h.world.units_mut().get_by_handle_mut(u).unwrap();
    unit.unit.mUnitClass = Some(class);
    unit.rts.mUnitID = u32::MAX;
    UnitEdit::ComplexSelf.apply_in(&mut h.world, u);
    UnitEdit::HitPoints(5).apply_in(&mut h.world, u);
    remove(&mut h, u, true);
    assert_eq!(h.log, [Removed, Media(false, false), Deactivate, Invalidate]);
    h.log.clear();
    remove(&mut h, u, false);
    load_media(&mut h, u, true);
    assert_eq!(h.log, [Removed, Media(false, false), Deactivate, Invalidate, Media(true, true)]);
}

#[test]
fn copy_from_scales_the_health_fraction() {
    use crate::ids::{ClassId, PlayerId};
    use crate::world::{Player, UnitClass, UnitClassUpgrade};
    let mut h = Fixture::new();
    let mut owner = Box::new(Player::new());
    owner.rts.mPlayerID = 1;
    owner.objects.upgrades = vec![0; 3];
    let [from, to] = [(1, 10), (2, 15)].map(|(idx, max)| {
        let mut class = UnitClass::new();
        class.fields.mUnitType = idx;
        let id = ClassId::new(idx as u16);
        h.world.unit_classes_mut().insert(id, class);
        let mut upgrade = UnitClassUpgrade::new(Some(id));
        upgrade.fields.mMaxHitPoints = max;
        owner.objects.upgrades[idx as usize] = h.world.register_upgrade(upgrade);
        let mut u = Box::new(Unit::new(false));
        u.unit.mUnitClass = Some(id);
        u.rts.mPlayer = PlayerId::new(1);
        u.rts.mObjectKind.mValue = EE_OBJECT_UNIT;
        h.world.units_mut().insert(u, false).1
    });
    h.world.set_player(PlayerId::new(1).unwrap(), owner);
    let u = rec::unit_mut_in(&mut h.world, from).unwrap();
    u.unit.mHitPoints = 7;
    u.unit.mResourceType = 3;
    u.unit.mResourceAmount = 91;
    copy_from(&mut h, to, from);
    let u = &h.unit(to).unit;
    assert_eq!((u.mHitPoints, u.mResourceType, u.mResourceAmount), (10, 3, 91));
}

#[test]
fn the_inits() {
    let mut h = Fixture::new();
    let (id, u) = h.add();
    h.world.units_mut().set_holders(id, 0);
    init_at(&mut h, u, 0, (-2, 3), 0);
    assert_eq!(h.log, [Move((-2, 3))]);
    assert!(h.unit(u).rts.mIsValid);
    assert!(h.unit(u).rts.mTileNode.is_none());
    assert_eq!(h.world.units().holders(id), Some(1));
    assert_eq!(h.unit(u).unit.mComplexUnit, None);
    h.world.units_mut().set_holders(id, 2);
    h.log.clear();
    init_complex(&mut h, u, 0, 0);
    assert!(h.log.is_empty());
    assert!(h.unit(u).rts.mIsValid);
    assert_eq!(h.unit(u).rts.mTileNode, crate::ids::TileNodeHandle::from_u64(id.to_raw()));
    assert_eq!(h.world.units().holders(id), Some(2));
    assert_eq!(h.unit(u).unit.mComplexUnit, Some(id));
}

#[test]
fn regrowing_a_forest() {
    let mut h = Fixture::new();
    regrow_forest(&mut h, 1, 7);
    assert_eq!(h.log, [Draw(0, 2), Draw(1, 2), Regrow(0, 1), Draw(125000, 275000), Renew(i32::MAX as u32 + 125000)]);
    h.log.clear();
    regrow_forest(&mut h, 1, 0);
    assert_eq!(h.log, [Regrow(3, 3), Draw(125000, 275000), Renew(i32::MAX as u32 + 125000)]);
    h.log.clear();
    h.due = false;
    regrow_forest(&mut h, 1, 7);
    h.rock = true;
    regrow_forest(&mut h, 1, 7);
    assert!(h.log.is_empty());
}

#[test]
fn the_last_attacker_moves_its_reference() {
    let mut h = Fixture::new();
    let (_, u) = h.add();
    let (_, a) = h.add();
    let (id, b) = h.add();
    set_last_attacker(&mut h, u, a);
    set_last_attacker(&mut h, u, a);
    set_last_attacker(&mut h, u, b);
    assert_eq!(h.log, [Reference(a), Release(a), Reference(b)]);
    assert_eq!(h.unit(u).complex.mLastAttacker, Some(id));
}

#[test]
fn clear_and_last_dereference_in_the_originals_order() {
    let mut h = Fixture::new();
    let mut unit = Box::new(Unit::new(true));
    unit.rts.mIsValid = true;
    let (id, u) = publish(&mut h, unit, false, true);
    assert_eq!(h.unit(u).rts.mObjectKind.mValue, EE_OBJECT_UNIT);
    assert_eq!(h.unit(u).rts.mTileY, -10000);
    h.world.units_mut().get_mut(id).unwrap().rts.mIsValid = true;
    h.log.clear();
    clear(&mut h, u);
    assert!(!h.unit(u).rts.mIsValid);
    last_dereference(&mut h, u);
    assert_eq!(h.log, [Free(EE_OBJECT_UNIT), Retire(id)]);
}

#[test]
fn the_constructors_and_the_destructor_in_the_originals_order() {
    let mut h = Fixture::new();
    let mut unit = Box::new(Unit::new(true));
    unit.complex.mDisabledReason = 4;
    unit.complex.mFlightTime = 12;
    unit.unit.mHitPoints = 15;
    h.world.units_mut().configure_diagnostics(true, false);
    let (id, u) = publish(&mut h, unit, true, true);
    finish_complex(&mut h, u);
    assert_eq!(h.unit(u).complex.mDisabledReason, 0);
    assert_eq!(h.world.units().holders(id), Some(0));
    UnitEdit::ComplexSelf.apply_in(&mut h.world, u);
    let class_id = crate::ids::ClassId::new(1);
    let mut class = crate::world::UnitClass::new();
    class.fields.mCategory = 3;
    h.world.unit_classes_mut().insert(class_id, class);
    let craft = h.world.units_mut().get_mut(id).unwrap();
    craft.unit.mUnitClass = Some(class_id);
    craft.complex.mAmmunition = 1;
    craft.complex.mTargetSearchTimer = 3;
    UnitEdit::SurvivedHit(2).apply_in(&mut h.world, u);
    assert_eq!(h.unit(u).complex.mTargetSearchTimer, 0);
    assert_eq!(h.unit(u).complex.mFlightTime, 12);
    UnitEdit::SurvivedHit(1).apply_in(&mut h.world, u);
    assert_eq!(h.unit(u).unit.mHitPoints, 1);
    UnitEdit::Tile(10, 20).apply_in(&mut h.world, u);
    assert_eq!(h.unit(u).complex.mFlightTime, 0);
    assert_eq!(h.unit(u).rts.mTile, None);
    h.world.units_mut().get_mut(id).unwrap().rts.mIsValid = false;
    destroy(&mut h, id);
    assert!(h.world.units().get(id).is_none());
    destroy(&mut h, id);
    assert_eq!(h.log, [ComplexReset, Free(EE_OBJECT_UNIT)]);
}
#[test]
fn unlink_clears_the_tile_link_and_never_removes_a_reused_slot() {
    use crate::world::unit::{RtsUnitLink, Unit, Units};
    let mut units = Units::new();
    let (id, handle) = units.insert(Box::new(Unit::new(false)), false);
    units.get_mut(id).unwrap().tile_node = Some(RtsUnitLink::default());
    let old = unlink_unit(&mut units, id).unwrap();
    assert!(old.unit.tile_node.is_none());
    assert!(units.get_by_handle(handle).is_none());
    let (new_id, _) = units.insert(Box::new(Unit::new(false)), false);
    assert!(unlink_unit(&mut units, id).is_none());
    assert!(units.get(new_id).is_some());
}

#[test]
fn rts_link_and_deferred_id_are_retired_together() {
    let mut h = Fixture::new();
    let (id, unit) = h.add();
    initialize_rts(&mut h.world, unit, true);
    assert!(h.unit(unit).tile_node.is_some());
    assert_eq!(h.unit(unit).rts.mTileNode, crate::ids::TileNodeHandle::from_u64(id.to_raw()));
    assert_eq!(release_node(&mut h.world, unit, None), Err(id));
    let key = 120;
    let record = h.world.units_mut().get_mut(id).unwrap();
    record.rts.mUnitID = key;
    record.rts.mIsValid = false;
    record.rts.mInUnitStore = true;
    h.world.unit_ids.register(key, unit as usize);
    h.world.with_unit_store_ctx(|store, _| {
        store.insert(crate::units::store::EeUnitRecord { id: key, object: unit, ..Default::default() })
    });
    rts_free_node(&mut h, unit);
    let u = h.unit(unit);
    assert!(u.tile_node.is_none() && u.rts.mTileNode.is_none() && u.rts.mIsNodeFreed);
    assert!(!u.rts.mInUnitStore);
    assert!(h.world.with_unit_store_ctx(|store, _| store.get(key).is_none()));
    assert_eq!(h.world.unit_ids.resolve(key, crate::units::ffi::UnitLookup::Live), 0);
    assert_eq!(h.world.unit_ids.resolve(key, crate::units::ffi::UnitLookup::Held), unit as usize);
    rts_free_node(&mut h, unit);
    assert_eq!(h.world.unit_ids.resolve(key, crate::units::ffi::UnitLookup::Held), 0);
    initialize_rts(&mut h.world, unit, false);
    let u = h.unit(unit);
    assert!(u.rts.mIsValid && !u.rts.mIsNodeFreed && u.tile_node.is_none());
    assert_eq!(u.rts.mUnitID, u32::MAX);
}

#[test]
fn replacement_after_verification_keeps_its_link() {
    let mut h = Fixture::new();
    let (id, unit) = h.add();
    initialize_rts(&mut h.world, unit, true);
    assert_eq!(release_node(&mut h.world, unit, None), Err(id));
    let old = h.world.units_mut().remove(id).unwrap();
    let (new, handle) = h.world.units_mut().insert(old.unit, false);
    assert_ne!(new, id);
    assert_eq!(handle, unit);
    initialize_rts(&mut h.world, handle, true);
    assert_eq!(release_node(&mut h.world, unit, Some(id)), Ok(()));
    assert!(h.unit(handle).rts.mTileNode.is_some());
}

#[test]
fn rts_and_unit_resets_apply_independently_and_keep_the_dynamic_kind() {
    let mut h = Fixture::new();
    let (id, unit) = h.add();
    let record = h.world.units_mut().get_mut(id).unwrap();
    record.rts.mObjectKind.mValue = EE_OBJECT_COMPLEX_UNIT;
    record.unit.mHitPoints = 25;
    record.rts.mUnitID = 55;
    h.rts_reset(unit);
    assert_eq!(h.unit(unit).rts.mUnitID, u32::MAX);
    assert_eq!(h.unit(unit).unit.mHitPoints, 25);
    reset(&mut h, unit);
    assert_eq!(h.unit(unit).unit.mHitPoints, 0);
    assert_eq!(h.unit(unit).rts.mObjectKind.mValue, EE_OBJECT_COMPLEX_UNIT);
}

#[test]
fn pool_policy_belongs_to_the_publishing_world() {
    let mut heap = Fixture::new();
    let mut pool = Fixture::new();
    heap.world.units_mut().configure_diagnostics(true, true);
    for _ in 0..2 {
        let (_, handle) = publish(&mut pool, Box::new(Unit::new(true)), true, false);
        publish(&mut heap, Box::new(Unit::new(true)), true, false);
        assert_eq!(pool.world.units().pooled_handles(), [handle]);
        assert!(heap.world.units().pooled_handles().is_empty());
        drop(pool.world.units_mut().drain_all());
        drop(heap.world.units_mut().drain_all());
    }
}
