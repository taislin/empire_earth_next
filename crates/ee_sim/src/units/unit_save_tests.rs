use super::stream::{Field::*, Tape};
use super::*;

#[derive(Default)]
struct Mock {
    tape: Tape,
    ids: Vec<SavedId>,
    tile_writes: Vec<usize>,
}
impl SaveIo for Mock {
    fn transfer(&mut self, field: crate::units::save_prim::Primitive<'_>) -> i32 {
        self.tape.transfer(field)
    }
}
impl Writer for Mock {
    fn id(&mut self, key: SavedId) -> i64 {
        self.ids.push(key);
        1000
    }
    fn maximum(&mut self, key: Maximum) -> i64 {
        match key {
            Maximum::HitPoints => 50,
            Maximum::FlightTime => 20,
            Maximum::Garrison => 4,
            Maximum::Power => 0,
        }
    }
    fn scale(&mut self) -> f32 {
        0.5
    }
    fn contact(&mut self, axis: usize) -> f32 {
        1.5 + axis as f32
    }
    fn collision_tile(&mut self) -> (i64, i64) {
        self.tile_writes.push(self.tape.log.len() + 1);
        (7, 8)
    }
    fn save_build_queue(&mut self) -> i32 {
        self.tape.write(Part("build_queue"))
    }
    fn save_citizen_queue(&mut self) -> i32 {
        self.tape.write(Part("citizen_queue"))
    }
    fn save_cargo(&mut self) -> i32 {
        self.tape.write(Part("cargo"))
    }
    fn save_waypoints(&mut self) -> i32 {
        self.tape.write(Part("waypoints"))
    }
    fn save_turret_angles(&mut self) -> i32 {
        self.tape.write(Part("turret_angles"))
    }
    fn save_goal_queues(&mut self) -> i32 {
        self.tape.write(Part("goal_queues"))
    }
    fn save_held_units(&mut self) -> i32 {
        self.tape.write(Part("held_units"))
    }
    fn save_unit_variables(&mut self) -> i32 {
        self.tape.write(Part("unit_variables"))
    }
    fn save_ignored_targets(&mut self) -> i32 {
        self.tape.write(Part("ignored_targets"))
    }
    fn save_bounded_path_tiles(&mut self) -> i32 {
        self.tape.write(Part("bounded_path_tiles"))
    }
    fn save_contacts(&mut self) -> i32 {
        self.tape.write(Part("contacts"))
    }
    fn save_projectile_start(&mut self) -> i32 {
        self.tape.write(Part("projectile_start"))
    }
    fn save_location(&mut self) -> i32 {
        self.tape.write(Part("location"))
    }
    fn save_angular_velocity(&mut self) -> i32 {
        self.tape.write(Part("angular_velocity"))
    }
    fn save_orientation(&mut self) -> i32 {
        self.tape.write(Part("orientation"))
    }
    fn save_pair(&mut self) -> i32 {
        self.tape.write(Part("pair"))
    }
    fn save_color(&mut self) -> i32 {
        self.tape.write(Part("color"))
    }
    fn save_fire_effect(&mut self) -> i32 {
        self.tape.write(Part("fire_effect"))
    }
    fn save_path(&mut self) -> i32 {
        self.tape.write(Part("path"))
    }
    fn save_last_map_position(&mut self) -> i32 {
        self.tape.write(Part("last_map_position"))
    }
}
fn records() -> (EeUnitsRtsUnitFields, EeUnitsUnitFields, EeUnitsComplexUnitFields) {
    let rts = EeUnitsRtsUnitFields {
        mTileX: 12,
        mTileY: -10000,
        mUnitID: 0x0200_0031,
        mIsQueuedForDelete: true,
        mIsEditorSelected: true,
        mIsValid: true,
        ..Default::default()
    };
    let unit = EeUnitsUnitFields { mResourceType: 3, mHitPoints: 25, mResourceAmount: 400, ..Default::default() };
    let cx = EeUnitsComplexUnitFields {
        mHeight: 2.0,
        mLastHitPoints: 10,
        mFlightTime: 5,
        mGarrisonCount: 3,
        mPower: 7,
        mIsBuilt: true,
        mCollisionState: 9,
        mPlanetID: 2,
        mU32C: 77,
        mNextTriggerTime: 0xffff_0000,
        ..Default::default()
    };
    (rts, unit, cx)
}

fn fail(n: usize) -> Mock {
    Mock { tape: Tape { fail_at: Some(n), ..Default::default() }, ..Default::default() }
}
const NOW: EeUnitsUnitSaveIn = EeUnitsUnitSaveIn { major: 0, minor: 0x118, live_state: 1, running_state: 1 };

#[test]
fn base_unit_and_fraction_record_widths_and_order() {
    let (rts, unit, _) = records();
    let mut m = Mock::default();
    assert_eq!(unit_save(&mut m, &rts, &unit, &NOW), 0);
    assert_eq!(
        m.tape.log,
        [
            I32(12),
            I32(-10000),
            U32(0x02000031),
            Bool(true),
            Bool(false),
            Bool(true),
            U32(3),
            F32(0.5),
            I32(400),
            I32(0)
        ]
    );
    let mut old = Mock::default();
    assert_eq!(rts_save(&mut old, &rts, &EeUnitsUnitSaveIn { major: 0, minor: 6, ..Default::default() }), 0);
    assert_eq!(old.tape.log, [U32(0x02000031), I32(12), I32(-10000)]);
    let mut m = fail(2);
    assert_eq!(rts_save(&mut m, &rts, &NOW), 1);
    assert_eq!(m.tape.log.len(), 2);
}
#[test]
fn complex_unit_writes_every_section_in_order() {
    let (_, _, cx) = records();
    let mut m = Mock::default();
    assert_eq!(complex_save_rest(&mut m, &cx, &NOW), 0);
    let parts: Vec<_> = m.tape.log.iter().filter_map(|p| if let Part(name) = p { Some(*name) } else { None }).collect();
    assert_eq!(
        parts,
        [
            "build_queue",
            "citizen_queue",
            "cargo",
            "waypoints",
            "projectile_start",
            "location",
            "angular_velocity",
            "orientation",
            "turret_angles",
            "pair",
            "color",
            "goal_queues",
            "held_units",
            "fire_effect",
            "path",
            "unit_variables",
            "last_map_position",
            "ignored_targets",
            "bounded_path_tiles",
            "contacts"
        ]
    );
    use SavedId::*;
    assert_eq!(
        m.ids,
        [
            Frame,
            LauncherClass,
            PatrolGroup,
            PreviousPart,
            NextPart,
            HomeBase,
            Container,
            Command,
            GatheredResource,
            LastAttacker,
            Owner,
            Mine,
            ConversionEffect,
            HealEffect,
            Herd,
            Holder,
            Behavior,
            LastResource,
            Frame
        ]
    );
    for f in [F32(0.2), F32(0.25), F32(0.75), U32(0xffff_0000)] {
        assert!(m.tape.log.contains(&f));
    }
    assert_eq!(m.tape.log.len() - parts.len(), 116);
}
#[test]
fn failures_resume_at_the_original_labels() {
    let (_, _, cx) = records();
    let old = EeUnitsUnitSaveIn { live_state: 0, running_state: 0, ..NOW };
    let mut full = Mock::default();
    complex_save_rest(&mut full, &cx, &old);
    assert_eq!(full.tape.log.last(), Some(&U32(77)));
    let mut m = fail(4);
    assert_eq!(complex_save_rest(&mut m, &cx, &old), 0);
    assert_eq!(m.tape.log[4], Part("goal_queues"));
    for n in [1, full.tile_writes[0]] {
        let mut m = fail(n);
        assert_eq!(complex_save_rest(&mut m, &cx, &old), 0);
        assert_eq!(m.tape.log, full.tape.log);
    }
    let index = |p| full.tape.log.iter().position(|x| *x == Part(p)).unwrap() + 1;
    let held = index("held_units");
    let mut m = fail(held);
    complex_save_rest(&mut m, &cx, &old);
    assert_eq!(m.tape.log[held], Part("unit_variables"));
    let mut m = fail(index("unit_variables"));
    assert_eq!(complex_save_rest(&mut m, &cx, &old), 1);
    assert_eq!(m.tape.log.last(), Some(&Part("unit_variables")));
}

#[test]
fn arena_save_uses_only_the_requested_depth() {
    struct Owner(std::sync::Mutex<crate::World>);
    impl crate::world::game_hooks::GameWorld for Owner {
        fn read(&self, _: &'static std::panic::Location<'static>, f: &mut dyn FnMut(&crate::World)) {
            f(&self.0.try_lock().unwrap());
        }
        fn write(&self, _: &'static std::panic::Location<'static>, f: &mut dyn FnMut(&mut crate::World)) {
            f(&mut self.0.try_lock().unwrap());
        }
    }
    let (rts, unit, complex) = records();
    let mut world = crate::World::new();
    let mut u = Box::new(crate::world::Unit::new(true));
    u.rts = rts;
    u.unit = unit;
    u.complex = complex.clone();
    let h = world.units_mut().insert(u, false).1;
    let owner = Owner(std::sync::Mutex::new(world));
    for depth in 0..=2 {
        let mut expected = Mock::default();
        if depth == 0 {
            assert_eq!(rts_save(&mut expected, &rts, &NOW), 0);
        } else {
            assert_eq!(unit_save(&mut expected, &rts, &unit, &NOW), 0);
        }
        if depth == 2 {
            assert_eq!(complex_save_rest(&mut expected, &complex, &NOW), 0);
        }
        let mut file = Mock::default();
        assert_eq!(save_unit(&owner, &mut file, h, depth, &NOW), 0);
        assert_eq!(file.tape.log, expected.tape.log);
    }
}
