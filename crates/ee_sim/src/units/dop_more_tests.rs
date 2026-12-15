use super::*;
fn image(dop: u64) -> crate::units::obj_fields::DoppelgangerObj {
    crate::world::game_hooks::with_world(|w| *w.doppelganger(doppelganger_id(dop).unwrap()).unwrap())
}
fn configure(dop: u64, edit: impl FnOnce(&mut crate::units::obj_fields::DoppelgangerObj)) {
    crate::world::game_hooks::with_world_mut(|w| edit(w.doppelganger_mut(doppelganger_id(dop).unwrap()).unwrap()));
}
fn view() -> u64 {
    crate::world::game_hooks::with_world_mut(|w| w.register_doppelganger(Default::default()).to_raw())
}
#[test]
fn saved_links_are_unsigned_unit_and_signed_player_before_airport_placement() {
    use crate::units::{player_objects::HumanPlayerHandle, player_objects::UnitPtrHandle};
    let mut world = crate::World::new();
    let mut object = crate::units::obj_fields::DoppelgangerObj::default();
    object.base.mUnit = UnitPtrHandle::from_raw(u32::MAX as usize);
    object.base.mPlayer = HumanPlayerHandle::from_raw(u32::MAX as usize);
    object.base.mIsComplex = true;
    let id = world.register_doppelganger(object);
    let saved = TakeImage.apply(&mut world, id.to_raw());
    assert_eq!((saved.unit, saved.player, saved.model), (u32::MAX, -1, Some(0)));
    let mut class = crate::world::UnitClass::new();
    class.fields.mUnitType = crate::unit_ids::EEUnitTypeID::kUnitTypeAirport as u32;
    let kind = crate::ids::ClassId::new(3);
    world.unit_classes_mut().insert(kind, class);
    let mut unit = Box::new(crate::world::Unit::new(true));
    unit.unit.mUnitClass = Some(kind);
    let (_, handle) = world.units_mut().insert(unit, false);
    world.doppelganger_mut(id).unwrap().base.mUnit = UnitPtrHandle::from_raw(handle as usize);
    let model = GraphicObjectHandle::from_raw(12);
    assert_eq!(PlaceModel { model, last: 4 }.apply(&mut world, id.to_raw()), Some((true, 0, 0)));
}
#[test]
fn clear_unloads_before_reset_and_preserves_the_transform() {
    let dop = view();
    configure(dop, |d| {
        d.complex.mModel = GraphicObjectHandle::from_raw(40);
        d.complex.mTransformation.m[1][3] = 5.;
        d.complex.mIsFoundation = true;
        d.complex.mFrame = 77;
    });
    let mut called = false;
    release_model(dop, GraphicObjectHandle::from_raw(40), |model| {
        assert_eq!(model.raw(), 40);
        assert_eq!(image(dop).complex.mFrame, 77);
        called = true;
    });
    assert!(called);
    let record = image(dop).complex;
    assert_eq!((record.mTileX, record.mTileY, record.mFrame), (-10000, -10000, 0));
    assert_eq!(record.mTransformation.m[1][3], 5.);
    assert!(record.mModel.is_null() && !record.mIsFoundation);
    release_model(dop, record.mModel, |_| panic!("already cleared"));
}
#[test]
fn simple_images_do_not_consume_a_model_index() {
    let dop = view();
    configure(dop, |d| {
        d.base.mIsComplex = false;
        d.complex.mModel = GraphicObjectHandle::from_raw(33);
    });
    assert_eq!(TakeImage.commit_in(&crate::astar::world_view::RegisteredWorld, dop).model, None);
    assert_eq!(image(dop).complex.mModel.raw(), 33);
}

#[test]
fn only_a_repaired_and_loaded_model_is_placed() {
    let dop = view();
    for (repair, load) in [(false, true), (true, false), (true, true)] {
        configure(dop, |d| {
            d.base.mIsComplex = true;
            d.complex.mModel = GraphicObjectHandle::from_raw(33);
            d.complex.mTileY = 5;
            d.complex.mFrame = 24;
        });
        let placed = restore_model(
            dop,
            TakeImage.commit_in(&crate::astar::world_view::RegisteredWorld, dop).model.unwrap(),
            || {
                assert!(image(dop).complex.mModel.is_null());
                repair
            },
            |id| {
                assert!(repair);
                assert_eq!(id, 33);
                load.then(|| GraphicObjectHandle::from_raw(40))
            },
            |model| {
                assert_eq!(model.raw(), 40);
                12
            },
        );
        assert_eq!(placed, (repair && load).then_some((false, 0, 5)));
        let r = image(dop).complex;
        assert_eq!((r.mFrame, r.mModel.raw()), if repair && load { (11, 40) } else { (24, 0) });
    }
}
#[test]
fn legacy_foundations_exclude_farms_and_built_units() {
    let mut unit = crate::world::Unit::new(true);
    unit.unit.mHitPoints = 1;
    unit.complex.mIsBuilt = false;
    assert!(old_foundation(&mut unit, true, 0));
    assert!(!old_foundation(&mut unit, true, crate::unit_ids::EEUnitTypeID::kUnitTypeFarm as u32));
    assert!(!old_foundation(&mut unit, false, 0));
    unit.complex.mIsBuilt = true;
    assert!(!old_foundation(&mut unit, true, 0));
}

#[test]
fn commit_in_isolates_record_updates_across_two_independent_worlds() {
    use crate::units::dop_records::FoundationMedia;
    use crate::world::game_hooks::{GameWorld, WorldAccess};
    use std::panic::Location;
    use std::sync::Mutex;

    struct LocalOwner(Mutex<WorldAccess>);
    impl GameWorld for LocalOwner {
        fn read(&self, caller: &'static Location<'static>, f: &mut dyn FnMut(&crate::World)) {
            self.0.try_lock().expect("non-reentrant read").read(caller, f);
        }
        fn write(&self, caller: &'static Location<'static>, f: &mut dyn FnMut(&mut crate::World)) {
            self.0.try_lock().expect("non-reentrant write").write(caller, f);
        }
    }

    let make_owner = |unit_type: u32, model_raw: usize, frame: u32| {
        let mut w = crate::World::new();
        let cid = crate::ids::ClassId::new(3);
        let mut cls = crate::world::UnitClass::new();
        cls.fields.mCategory = 2;
        cls.fields.mUnitType = unit_type;
        w.unit_classes_mut().insert(cid, cls);

        let mut u = Box::new(crate::world::Unit::new(true));
        u.unit.mUnitClass = Some(cid);
        u.unit.mHitPoints = 1;
        u.complex.mIsBuilt = false;
        let (uid, uhandle) = w.units_mut().insert(u, false);

        let mut obj = crate::units::obj_fields::DoppelgangerObj::default();
        obj.base.mIsComplex = true;
        obj.complex.mModel = GraphicObjectHandle::from_raw(model_raw);
        obj.complex.mFrame = frame;
        obj.complex.mTileX = 4;
        obj.complex.mTileY = 7;
        let did = w.register_doppelganger(obj);
        (LocalOwner(Mutex::new(WorldAccess::new(w))), uid, uhandle, did)
    };

    let (owner_a, uid_a, uhandle_a, did_a) = make_owner(43, 101, 25);
    let (owner_b, uid_b, uhandle_b, did_b) = make_owner(77, 202, 5);
    assert_eq!(uid_a, uid_b);
    assert_eq!(did_a, did_b);
    let dop_raw = did_a.to_raw();

    // FinishFractions in world A marks only world A's unit as foundation and reports its class kind.
    let media_a = (RecordEdit::FinishFractions { legacy: true }).commit_in(&owner_a, uhandle_a);
    assert_eq!(media_a, Some(FoundationMedia { player: 0, kind: 43 }));
    assert!((&owner_a as &dyn GameWorld).inspect(|w| w.units().get(uid_a).unwrap().complex.mIsFoundation));
    assert!(!(&owner_b as &dyn GameWorld).inspect(|w| w.units().get(uid_b).unwrap().complex.mIsFoundation));
    let media_b = (RecordEdit::FinishFractions { legacy: true }).commit_in(&owner_b, uhandle_b);
    assert_eq!(media_b, Some(FoundationMedia { player: 0, kind: 77 }));
    assert!((&owner_b as &dyn GameWorld).inspect(|w| w.units().get(uid_b).unwrap().complex.mIsFoundation));

    // TakeImage + restore_model_in in world A leaves world B's identically numbered doppelganger untouched.
    let taken_a = TakeImage.commit_in(&owner_a, dop_raw);
    assert_eq!(taken_a.model, Some(101));
    assert_eq!((&owner_b as &dyn GameWorld).inspect(|w| w.doppelganger(did_b).unwrap().complex.mModel.raw()), 202);

    let placed_a =
        restore_model_in(&owner_a, dop_raw, 101, || true, |_| Some(GraphicObjectHandle::from_raw(555)), |_| 10);
    assert_eq!(placed_a, Some((false, 4, 7)));
    assert_eq!(
        (&owner_a as &dyn GameWorld).inspect(|w| {
            let c = &w.doppelganger(did_a).unwrap().complex;
            (c.mModel.raw(), c.mFrame)
        }),
        (555, 9)
    );
    assert_eq!(
        (&owner_b as &dyn GameWorld).inspect(|w| {
            let c = &w.doppelganger(did_b).unwrap().complex;
            (c.mModel.raw(), c.mFrame)
        }),
        (202, 5)
    );

    // release_model_in in world A resets only world A's doppelganger.
    let mut unloaded = 0;
    release_model_in(&owner_a, dop_raw, GraphicObjectHandle::from_raw(555), |m| unloaded = m.raw());
    assert_eq!(unloaded, 555);
    assert!((&owner_a as &dyn GameWorld).inspect(|w| w.doppelganger(did_a).unwrap().complex.mModel.is_null()));
    assert_eq!((&owner_b as &dyn GameWorld).inspect(|w| w.doppelganger(did_b).unwrap().complex.mModel.raw()), 202);
}
