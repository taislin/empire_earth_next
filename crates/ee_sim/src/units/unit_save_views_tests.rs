//! The save's view answers over real [`Unit`]s in a local [`crate::World`], against a recording host.

use super::*;
use crate::ids::UnitId;
use crate::world::unit::Unit;
use crate::world::unit_class::UnitClass;
use crate::world::unit_class_upgrade::UnitClassUpgrade;

fn insert_unit(world: &mut crate::World, id: u32, kind: u8) -> (UnitId, u64) {
    let mut u = Box::new(Unit::new(kind == crate::units::kinds::EE_OBJECT_COMPLEX_UNIT));
    u.rts.mUnitID = id;
    u.rts.mObjectKind.mValue = kind;
    world.units_mut().insert(u, kind == crate::units::kinds::EE_OBJECT_COMPLEX_UNIT)
}

fn addr<T>(v: &T) -> usize {
    v as *const T as usize
}

/// Records every op the views pass on; answers 0 (and 77 for the queries, so a pass-through shows).
#[derive(Default)]
struct Rec {
    ops: Vec<(i32, u32, i64)>,
}

impl SaveHost for Rec {
    fn op(&mut self, op: i32, index: u32, io: &mut EeUnitsUnitSaveIo) -> i32 {
        self.ops.push((op, index, io.i));
        io.i = 77;
        0
    }
}

fn ask(world: &crate::World, id: UnitId, op: i32, index: u32) -> (i64, Vec<(i32, u32, i64)>) {
    let handle = world.units().handle_of(id).expect("unit in world");
    let mut rec = Rec::default();
    let mut io = EeUnitsUnitSaveIo::default();
    {
        let mut h = ViewSaveHost { inner: &mut rec, unit: handle };
        h.run_op(Some(world), op, index, &mut io);
    }
    (io.i, rec.ops)
}

const NONE_ID: i64 = u32::MAX as i64;

#[test]
fn ids_from_pointer_members() {
    let mut world = crate::World::new();
    let (u_id, _) = insert_unit(&mut world, 5, 2);
    let (base_id, _) = insert_unit(&mut world, 9, 2);
    let (transport_id, _) = insert_unit(&mut world, 11, 2);
    let mut tclass = UnitClass::new();
    tclass.fields.mTransportCapacity = 4;
    let tclass_id = crate::ids::ClassId::new(1);
    world.unit_classes_mut().insert(tclass_id, tclass);
    world.units_mut().get_mut(transport_id).unwrap().unit.mUnitClass = Some(tclass_id);
    let herd = crate::astar::objects::new_herd(0);
    // SAFETY: `herd` was just allocated by `new_herd`.
    unsafe { (*crate::astar::objects::herd_fields_ptr(herd)).mID = 321 };
    {
        let u = world.units_mut().get_mut(u_id).unwrap();
        u.complex.mHomeBase = Some(base_id);
        u.complex.mContainer = Some(transport_id);
        u.complex.mHerd = crate::ids::HerdHandle::from_raw(herd as usize);
        u.physical_model.frame = 6;
        u.complex.mConversionEffect = crate::world::unit_fields::EeUnitsEffectHandle { mValue: 0xffff_ffff };
        u.complex.mHealEffect = crate::world::unit_fields::EeUnitsEffectHandle { mValue: 3 };
    }
    // Verify safe UnitView::of_id_in resolves the arena unit directly.
    {
        let t = crate::units::rec::read_token();
        let v = UnitView::of_id_in(&t, &world, u_id).expect("unit view");
        assert_eq!(v.id(), 5);
    }
    assert_eq!(ask(&world, u_id, EE_UNITS_UNIT_SAVE_ID, EE_UNITS_UNIT_SAVE_ID_HOME_BASE).0, 9);
    assert_eq!(ask(&world, u_id, EE_UNITS_UNIT_SAVE_ID, EE_UNITS_UNIT_SAVE_ID_OWNER).0, NONE_ID);
    assert_eq!(ask(&world, u_id, EE_UNITS_UNIT_SAVE_ID, EE_UNITS_UNIT_SAVE_ID_CONTAINER).0, 11);
    world.class_mut(tclass_id).unwrap().fields.mTransportCapacity = 0;
    assert_eq!(ask(&world, u_id, EE_UNITS_UNIT_SAVE_ID, EE_UNITS_UNIT_SAVE_ID_CONTAINER).0, NONE_ID);
    assert_eq!(ask(&world, u_id, EE_UNITS_UNIT_SAVE_ID, EE_UNITS_UNIT_SAVE_ID_HERD).0, 321);
    crate::astar::objects::delete_herd_storage(herd);
    assert_eq!(ask(&world, u_id, EE_UNITS_UNIT_SAVE_ID, EE_UNITS_UNIT_SAVE_ID_FRAME).0, 6);
    assert_eq!(ask(&world, u_id, EE_UNITS_UNIT_SAVE_ID, EE_UNITS_UNIT_SAVE_ID_COMMAND).0, 0);
    assert_eq!(ask(&world, u_id, EE_UNITS_UNIT_SAVE_ID, EE_UNITS_UNIT_SAVE_ID_LAUNCHER_CLASS).0, 0);
    // `(long)` of the uint32_t value: -1 where long is 32 bits
    assert_eq!(
        ask(&world, u_id, EE_UNITS_UNIT_SAVE_ID, EE_UNITS_UNIT_SAVE_ID_CONVERSION_EFFECT).0,
        0xffff_ffffu32 as i32 as i64
    );
    assert_eq!(ask(&world, u_id, EE_UNITS_UNIT_SAVE_ID, EE_UNITS_UNIT_SAVE_ID_HEAL_EFFECT).0, 3);
    // no behaviour set or out-of-range index returns 8; valid index 0..8 round-trips directly
    assert_eq!(ask(&world, u_id, EE_UNITS_UNIT_SAVE_ID, EE_UNITS_UNIT_SAVE_ID_BEHAVIOR).0, 8);
    world.units_mut().get_mut(u_id).unwrap().complex.mBehavior = Some(crate::ids::BehaviorId::new(3));
    assert_eq!(ask(&world, u_id, EE_UNITS_UNIT_SAVE_ID, EE_UNITS_UNIT_SAVE_ID_BEHAVIOR).0, 3);
    world.units_mut().get_mut(u_id).unwrap().complex.mBehavior = Some(crate::ids::BehaviorId::new(8));
    assert_eq!(ask(&world, u_id, EE_UNITS_UNIT_SAVE_ID, EE_UNITS_UNIT_SAVE_ID_BEHAVIOR).0, 8);
}

#[test]
fn queries_and_fallbacks() {
    let mut world = crate::World::new();
    let (u_id, u_handle) = insert_unit(&mut world, 5, 2);
    let mut stats = UnitClassUpgrade::new(None);
    stats.fields.mMaxHitPoints = 250;
    stats.fields.mPower = 12;
    {
        let u = world.units_mut().get_mut(u_id).unwrap();
        u.unit.mStats = crate::ids::StatsHandle::from_raw(addr(&*stats));
        u.complex.mCollisionTile.mX = 3;
        u.complex.mCollisionTile.mY = -4;
        u.complex.mInitialContactLocation = ee_base::math::types::Ge3DPoint { x: 1.0, y: 2.0, z: 3.5 };
        u.physical_model.scale = 1.25;
    }
    assert_eq!(ask(&world, u_id, EE_UNITS_UNIT_SAVE_MAX, EE_UNITS_UNIT_SAVE_MAX_HIT_POINTS).0, 250);
    assert_eq!(ask(&world, u_id, EE_UNITS_UNIT_SAVE_MAX, EE_UNITS_UNIT_SAVE_MAX_POWER).0, 12);
    assert_eq!(ask(&world, u_id, EE_UNITS_UNIT_SAVE_COLLISION_TILE, 1).0, -4);
    let mut rec = Rec::default();
    let mut io = EeUnitsUnitSaveIo::default();
    ViewSaveHost { inner: &mut rec, unit: u_handle }.run_op(
        Some(&world),
        EE_UNITS_UNIT_SAVE_FLOAT,
        EE_UNITS_UNIT_SAVE_FLOAT_CONTACT_Z,
        &mut io,
    );
    assert_eq!(io.f, 3.5);
    assert!(rec.ops.is_empty());
    // no stats: the C++ host's (its own outcome)
    world.units_mut().get_mut(u_id).unwrap().unit.mStats = None;
    let (v, ops) = ask(&world, u_id, EE_UNITS_UNIT_SAVE_MAX, EE_UNITS_UNIT_SAVE_MAX_POWER);
    assert_eq!((v, ops.len()), (77, 1));
    // a section of a deque and an EEUnit's id: the C++ host's
    assert_eq!(ask(&world, u_id, EE_UNITS_UNIT_SAVE_SECTION, EE_UNITS_UNIT_SAVE_SECTION_WAYPOINTS).1.len(), 1);
    let (plain_id, _) = insert_unit(&mut world, 1, 1);
    assert_eq!(ask(&world, plain_id, EE_UNITS_UNIT_SAVE_ID, EE_UNITS_UNIT_SAVE_ID_HOME_BASE).0, 77);
}

#[test]
fn sections_write_with_the_original_overloads() {
    let mut world = crate::World::new();
    let (u_id, _) = insert_unit(&mut world, 5, 2);
    let (a_id, a_h) = insert_unit(&mut world, 21, 2);
    let (b_id, b_h) = insert_unit(&mut world, 22, 2);
    {
        let u = world.units_mut().get_mut(u_id).unwrap();
        u.complex.mHeldUnits = vec![Some(a_id), Some(b_id)];
        u.complex.mBuildQueue = vec![
            crate::world::unit_fields::EeUnitsProductionEntry { mTechnology: 7, mFlag: 1 },
            crate::world::unit_fields::EeUnitsProductionEntry { mTechnology: 8, mFlag: 0 },
        ];
        u.add_contact_head(b_h);
        u.add_contact_head(a_h);
    }
    let long = EE_UNITS_UNIT_SAVE_WRITE_LONG;
    let ulong = EE_UNITS_UNIT_SAVE_WRITE_ULONG;
    let ops = ask(&world, u_id, EE_UNITS_UNIT_SAVE_SECTION, EE_UNITS_UNIT_SAVE_SECTION_HELD_UNITS).1;
    assert_eq!(ops, vec![(long, 0, 2), (ulong, 0, 21), (ulong, 0, 22)]);
    let ops = ask(&world, u_id, EE_UNITS_UNIT_SAVE_SECTION, EE_UNITS_UNIT_SAVE_SECTION_BUILD_QUEUE).1;
    assert_eq!(ops, vec![(long, 0, 2), (long, 0, 7), (ulong, 0, 1), (long, 0, 8), (ulong, 0, 0)]);
    let ops = ask(&world, u_id, EE_UNITS_UNIT_SAVE_SECTION, EE_UNITS_UNIT_SAVE_SECTION_CONTACTS).1;
    assert_eq!(ops, vec![(ulong, 0, 2), (ulong, 0, 21), (ulong, 0, 22)]);
    let ops = ask(&world, u_id, EE_UNITS_UNIT_SAVE_SECTION, EE_UNITS_UNIT_SAVE_SECTION_UNIT_VARIABLES).1;
    assert_eq!(ops, vec![(long, 0, 0)]);
    let ops = ask(&world, u_id, EE_UNITS_UNIT_SAVE_SECTION, EE_UNITS_UNIT_SAVE_SECTION_BOUNDED_PATH_TILES).1;
    assert_eq!(ops, vec![(ulong, 0, 0)]);
}

#[test]
fn a_failed_write_stops_the_loop() {
    struct Fail(Vec<i32>);
    impl SaveHost for Fail {
        fn op(&mut self, op: i32, _index: u32, _io: &mut EeUnitsUnitSaveIo) -> i32 {
            self.0.push(op);
            if self.0.len() == 2 {
                5
            } else {
                0
            }
        }
    }
    let mut world = crate::World::new();
    let (u_id, u_handle) = insert_unit(&mut world, 5, 2);
    world.units_mut().get_mut(u_id).unwrap().complex.mUnitVariables = vec![1, 2, 3];
    let mut f = Fail(Vec::new());
    let r = ViewSaveHost { inner: &mut f, unit: u_handle }.run_op(
        Some(&world),
        EE_UNITS_UNIT_SAVE_SECTION,
        EE_UNITS_UNIT_SAVE_SECTION_UNIT_VARIABLES,
        &mut EeUnitsUnitSaveIo::default(),
    );
    assert_eq!((r, f.0.len()), (5, 2));
}

#[test]
fn load_stores_in_place() {
    let mut world = crate::World::new();
    let (u_id, _) = insert_unit(&mut world, 5, 2);
    let mut rec = Rec::default();
    let mut set = |index: u32, i: i64| {
        let mut io = EeUnitsUnitSaveIo { i, ..Default::default() };
        if !load_set_in(&mut world, u_id, index, &io) {
            rec.op(EE_UNITS_UNIT_LOAD_SET, index, &mut io);
        }
    };
    set(EE_UNITS_UNIT_LOAD_SET_HOME_BASE, 0xffff_ffff);
    set(EE_UNITS_UNIT_LOAD_SET_OWNER, 0xffff_ffff);
    set(EE_UNITS_UNIT_LOAD_SET_MINE_UNSET, 0);
    set(EE_UNITS_UNIT_LOAD_SET_COLLISION_TILE_Y, -7);
    set(EE_UNITS_UNIT_LOAD_SET_FRAME, 4);
    set(EE_UNITS_UNIT_LOAD_SET_HERD, 12);
    // the scale's rule and the actions are the C++ host's
    set(EE_UNITS_UNIT_LOAD_SET_SCALE, 0);
    set(EE_UNITS_UNIT_LOAD_SET_ACTION, 3);
    // saved unit ids are stored in pending_load_refs until RepairPointers resolves them to Option<UnitId>
    let u = world.units().get(u_id).unwrap();
    let pending = u.pending_load_refs().expect("pending load refs");
    assert_eq!(pending.home_base, 0xffff_ffff);
    assert_eq!(pending.owner, 0xffff_ffff);
    assert_eq!(pending.mine, u32::MAX);
    assert!(u.complex.mHomeBase.is_none() && u.complex.mOwner.is_none() && u.complex.mMine.is_none());
    assert_eq!(
        (u.complex.mCollisionTile.mY, u.physical_model.frame, crate::ids::HerdHandle::opt_raw(u.complex.mHerd)),
        (-7, 4, 12)
    );
    assert_eq!(
        rec.ops.iter().map(|o| o.1).collect::<Vec<_>>(),
        vec![EE_UNITS_UNIT_LOAD_SET_SCALE, EE_UNITS_UNIT_LOAD_SET_ACTION]
    );
}
