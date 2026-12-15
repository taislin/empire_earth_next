//! Integration tests exercise ee_sim as a dependency, outside its unit-test cfg.
use ee_sim::world::game_hooks::{self, WorldAccess};
use ee_sim::World;

#[test]
fn standalone_owners_keep_separate_state_on_the_same_thread() {
    let first = WorldAccess::new(World::new());
    let second = WorldAccess::new(World::new());
    first.update(|world| {
        world.note_tick();
        assert_eq!(second.inspect(World::tick_count), 0);
    });
    assert_eq!(first.inspect(World::tick_count), 1);
    assert_eq!(second.inspect(World::tick_count), 0);
    assert!(!game_hooks::is_installed());
}

#[test]
fn reentrant_access_still_fails_and_releases_the_borrow() {
    let owner = WorldAccess::new(World::new());
    let result = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        owner.inspect(|_| owner.update(World::note_tick));
    }));
    assert!(result.is_err());
    owner.update(World::note_tick);
    assert_eq!(owner.inspect(World::tick_count), 1);
}

#[cfg(not(feature = "test-world"))]
#[test]
fn optional_probes_do_not_create_an_implicit_world() {
    assert_eq!(game_hooks::try_with_world(|_| unreachable!()), None::<()>);
    let read = ee_sim::world::WorldRead::unpublished();
    assert!(ee_sim::world::UnitView::of(&read, 1).is_none());
    assert!(ee_sim::world::UnitView::of(&read, ee_sim::ids::SavedUnitId::new(7)).is_none());
    assert!(read.view().is_none());
    assert!(!game_hooks::is_installed());
}

#[cfg(feature = "test-world")]
#[test]
fn dependent_test_fixture_is_shared_only_on_its_thread() {
    game_hooks::with_world_mut(World::note_tick);
    assert_eq!(game_hooks::try_with_world(World::tick_count), Some(1));
    let other = std::thread::spawn(|| game_hooks::with_world(World::tick_count));
    assert_eq!(other.join().unwrap(), 0);
    assert_eq!(game_hooks::with_world(World::tick_count), 1);
}

#[cfg(feature = "test-world")]
#[test]
fn optional_probe_propagates_nested_access_errors() {
    let result =
        std::panic::catch_unwind(|| game_hooks::with_world_mut(|_| game_hooks::try_with_world(World::tick_count)));
    assert!(result.is_err());
    assert_eq!(game_hooks::try_with_world(World::tick_count), Some(0));
}

#[test]
fn recording_access_is_independent_of_a_state_borrow() {
    use std::sync::Arc;
    let owner = WorldAccess::new(World::new());
    let other = WorldAccess::new(World::new());
    let recording = owner.recording();
    assert!(!Arc::ptr_eq(&recording, &other.recording()));
    owner.update(|world| {
        assert!(Arc::ptr_eq(&recording, &owner.recording()));
        world.clear();
    });
    assert!(Arc::ptr_eq(&recording, &owner.recording()));
}

/// A restore callback is an input to one world. Scheduling another world's
/// restore and random draws between ticks must not alter any later observation.
#[test]
fn interleaving_a_second_session_preserves_the_entire_input_trace() {
    fn start(seed: u32) -> WorldAccess {
        let owner = WorldAccess::new(World::new());
        owner.shared().clock.publish();
        owner.shared().fixups.after_load_world(Box::new(move |world| {
            world.shared.random.set_seed(seed);
            world.shared.clock.update(|clock| clock.mCurrentTick = 7);
        }));
        owner
    }

    fn step(owner: &WorldAccess, elapsed: i32) -> (u64, u32, i32, i32, u32) {
        owner.shared().fixups.run(|task| assert!(owner.update(|world| task.apply(world)).is_none()));
        owner.update(|world| {
            world.note_tick();
            world.shared.clock.update(|clock| {
                clock.mCurrentTick += 1;
                clock.mGameTime += elapsed;
            });
            let clock = world.shared.clock.snapshot().unwrap();
            let draw = world.shared.random.generate_int(0, 1000);
            (world.tick_count(), clock.mCurrentTick, clock.mGameTime, draw, world.shared.random.seed())
        })
    }

    let input = [62, 63, 62, 63, 125, 250];
    let baseline = start(123);
    let expected = input.map(|elapsed| step(&baseline, elapsed));
    assert_eq!((expected[0].0, expected[0].1, expected[0].2), (1, 8, 62));
    let replay = start(123);
    let other = start(456);
    for (elapsed, expected_tick) in input.into_iter().zip(expected) {
        other.update(|world| {
            world.shared.random.generate();
            assert_eq!(step(&replay, elapsed), expected_tick);
        });
        step(&other, elapsed * 2);
    }
    assert_eq!(other.shared().clock.saved().mGameTime, 1250);
    assert!(!game_hooks::is_installed());
}

#[test]
fn shutdown_only_reaches_the_owners_session() {
    let first = World::new();
    let second = World::new();
    first.shared.clock.set_presentation_ms(u32::MAX);
    assert_eq!(second.shared.clock.presentation_ms(), 0);
    assert_eq!(first.shared.clock.presentation_ms(), u32::MAX);
    let observer = first.shared.clone();
    assert!(!observer.shutting_down());
    first.shared.begin_shutdown();
    assert!(observer.shutting_down());
    assert!(!second.shared.shutting_down());
}

#[test]
fn map_attempts_resolve_includes_from_their_own_inputs() {
    let mut map = ee_sim::rmap::object::RandomMap::default();
    map.sc.map_size = 2;
    map.sc.player_count = 4;
    for moons in [1, 3, 1] {
        map.set_random_map_values(b"main", |name| match name {
            b"main" => Some(b"#include \"settings\"\n".to_vec()),
            b"settings" => Some(format!("NumMoons {moons}\n").into_bytes()),
            _ => None,
        });
        assert_eq!(map.sc.num_moons, moons);
    }
    assert!(!game_hooks::is_installed());
}

#[test]
fn standalone_worlds_keep_tech_pricing_and_unit_lookups_isolated_without_hooks() {
    use ee_sim::tech::pricing::PreparedCost;
    use ee_sim::units::ffi::{resolve_unit_in, set_clearing_in, UnitLookup};

    let first = WorldAccess::new(World::new());
    let second = WorldAccess::new(World::new());

    let setup = |owner: &WorldAccess, food_cost: i32| {
        owner.update(|world| {
            let tree = world.tech_mut().new_tree();
            let node = world.tech_mut().new_node(false);
            let data = world.tech_mut().new_data();
            world.tech_mut().fields_mut(node).mTree = Some(tree);
            world.tech_mut().fields_mut(node).mData = Some(data);
            world.tech_mut().node_data_mut(node).unwrap().fields.mCosts[2] = food_cost;
            node
        })
    };

    let node_a = setup(&first, 120);
    let node_b = setup(&second, 350);
    assert_eq!(node_a, node_b);

    let cost_a = first.inspect(|w| PreparedCost::in_world(w, node_a, 3).resource(2, 1.0));
    let cost_b = second.inspect(|w| PreparedCost::in_world(w, node_b, 3).resource(2, 1.0));
    assert_eq!(cost_a, 120);
    assert_eq!(cost_b, 350);

    first.update(|w| {
        assert_eq!(UnitLookup::Live.resolve_in(w, 7), 0);
        assert!(resolve_unit_in(w, 7).is_none());
        let _ = set_clearing_in(w, true);
        let _ = set_clearing_in(w, false);
    });
    assert!(!game_hooks::is_installed());
}

#[test]
fn standalone_worlds_keep_classes_groups_areas_and_doppelgangers_isolated_without_hooks() {
    use ee_sim::cp::herd_game::{delete_herd_in, new_herd_in};
    use ee_sim::cp::town_game::{delete_town_in, new_town_in};
    use ee_sim::ids::{ClassId, PlayerId};
    use ee_sim::units::dm_body::{self, DmHost};
    use ee_sim::units::group_host::GameGroups;
    use ee_sim::units::group_obj::{self, GroupHost};
    use ee_sim::units::rec::ClassRef;
    use ee_sim::world::game_hooks::GameWorld;
    use ee_sim::world::group::GroupKind;
    use ee_sim::world::{Player, UnitClass};

    struct TestOwner(std::sync::Mutex<World>);
    impl TestOwner {
        fn inspect<R>(&self, f: impl FnOnce(&World) -> R) -> R {
            f(&self.0.lock().unwrap())
        }
        fn update<R>(&self, f: impl FnOnce(&mut World) -> R) -> R {
            f(&mut self.0.lock().unwrap())
        }
    }
    impl GameWorld for TestOwner {
        fn read(&self, _: &'static std::panic::Location<'static>, f: &mut dyn FnMut(&World)) {
            f(&self.0.lock().unwrap());
        }
        fn write(&self, _: &'static std::panic::Location<'static>, f: &mut dyn FnMut(&mut World)) {
            f(&mut self.0.lock().unwrap());
        }
    }

    let first = TestOwner(std::sync::Mutex::new(World::new()));
    let second = TestOwner(std::sync::Mutex::new(World::new()));

    let setup = |owner: &TestOwner, unit_type: u32| {
        owner.update(|w| {
            let mut cls = UnitClass::new();
            cls.fields.mUnitType = unit_type;
            let cls_handle = w.unit_classes_mut().insert(ClassId::new(1), cls);
            let pid = PlayerId::new(1).unwrap();
            let tree = w.tech_mut().new_tree();
            w.tech_mut().tree_fields_mut(tree).mCurrentEpoch = unit_type as i32;
            let mut pl = Box::new(Player::new());
            pl.rts.mPlayerID = 1;
            pl.objects.mTechnologies = Some(tree);
            let pl_handle = pl.as_handle();
            w.set_player(pid, pl);
            let mut u = Box::new(ee_sim::world::Unit::new(true));
            u.rts.mObjectKind.mValue = ee_sim::units::kinds::EE_OBJECT_COMPLEX_UNIT;
            u.rts.mPlayer = Some(pid);
            u.unit.mHitPoints = 100;
            u.unit.mUnitClass = Some(ClassId::new(1));
            u.complex.mIsCommandable = true;
            u.physical_model.location.m[0][3] = unit_type as f32;
            let (uid, unit_handle) = w.units_mut().insert(u, true);
            w.units_mut().get_mut(uid).unwrap().unit.mComplexUnit = Some(uid);
            ee_sim::astar::world_view::install_manager(w, |mut rec| {
                rec.width = 4;
                rec.height = 4;
                Box::into_raw(Box::new(rec))
            });
            (cls_handle, pl_handle, unit_handle)
        })
    };

    let (cls_a, player_a, unit_a) = setup(&first, 111);
    let (cls_b, player_b, unit_b) = setup(&second, 222);

    assert_eq!(first.inspect(|w| ClassRef::Slot(ClassId::new(1)).resolve(w).unwrap().fields.mUnitType), 111);
    assert_eq!(second.inspect(|w| ClassRef::Slot(ClassId::new(1)).resolve(w).unwrap().fields.mUnitType), 222);
    assert!(first.inspect(|w| ClassRef::Handle(cls_b).resolve(w).is_none()));
    assert!(second.inspect(|w| ClassRef::Handle(cls_a).resolve(w).is_none()));

    let mut groups_a = GameGroups::for_owner(&first);
    let mut groups_b = GameGroups::for_owner(&second);
    let group_a = group_obj::new(&mut groups_a, GroupKind::Active, player_a, 0) as u64;
    let group_b = group_obj::new(&mut groups_b, GroupKind::Active, player_b, 0) as u64;
    assert_eq!(groups_a.inspect(|w, _| group_obj::len(w, group_a as _)), 0);
    assert_eq!(groups_b.inspect(|w, _| group_obj::len(w, group_b as _)), 0);
    group_obj::add(&mut groups_a, group_a as _, unit_a);
    group_obj::add(&mut groups_b, group_b as _, unit_b);
    assert_eq!(groups_a.inspect(|w, _| group_obj::len(w, group_a as _)), 1);
    assert_eq!(groups_b.inspect(|w, _| group_obj::len(w, group_b as _)), 1);
    group_obj::clear(&mut groups_a, group_a as _);
    group_obj::clear(&mut groups_b, group_b as _);
    assert_eq!(groups_a.inspect(|w, _| group_obj::len(w, group_a as _)), 0);
    assert_eq!(groups_b.inspect(|w, _| group_obj::len(w, group_b as _)), 0);
    assert_eq!(ee_sim::units::unit_geom::position_of_for(&first, unit_a), [111.0, 0.0, 0.0]);
    assert_eq!(ee_sim::units::unit_geom::position_of_for(&second, unit_b), [222.0, 0.0, 0.0]);
    assert!(ee_sim::units::rec::with_unit_in(&first, unit_a, |u| u.as_handle() == unit_a).unwrap_or(false));
    assert!(ee_sim::units::rec::with_unit_in(&first, unit_b, |_| ()).is_none());
    assert_eq!(groups_a.path_area_at(0, 0), 0);
    assert_eq!(groups_b.path_area_at(0, 0), 0);
    assert_eq!(groups_a.continent_at(0, 0), 0);
    assert_eq!(groups_b.continent_at(0, 0), 0);
    assert_eq!(groups_a.subsector_at(0, 0), (0, 0));
    assert_eq!(groups_b.subsector_at(0, 0), (0, 0));
    assert_eq!(
        first.inspect(|w| {
            ee_sim::world::PlayerView::from_world_handle(w, player_a)
                .and_then(|p| p.tech_tree())
                .map_or(0, |t| t.current_epoch())
        }),
        111
    );
    assert_eq!(
        second.inspect(|w| {
            ee_sim::world::PlayerView::from_world_handle(w, player_b)
                .and_then(|p| p.tech_tree())
                .map_or(0, |t| t.current_epoch())
        }),
        222
    );
    groups_a.clear_area_outlines_if_shown();
    groups_b.clear_area_outlines_if_shown();
    ee_sim::units::player_body::set_selected_viewed_unit(&mut groups_a, player_a, unit_a);
    ee_sim::units::player_body::set_selected_viewed_unit(&mut groups_b, player_b, unit_b);
    assert_eq!(
        first.inspect(|w| w.player_by_handle(player_a).unwrap().objects.mSelectedViewedUnit.raw()),
        unit_a as usize
    );
    assert_eq!(
        second.inspect(|w| w.player_by_handle(player_b).unwrap().objects.mSelectedViewedUnit.raw()),
        unit_b as usize
    );
    ee_sim::units::player_body::set_selected_viewed_unit(&mut groups_a, player_a, 0);
    ee_sim::units::player_body::set_selected_viewed_unit(&mut groups_b, player_b, 0);

    let town_a = new_town_in(&first, player_a, 1);
    let town_b = new_town_in(&second, player_b, 1);
    let herd_a = new_herd_in(&first, player_a, (3, 1));
    let herd_b = new_herd_in(&second, player_b, (4, 1));
    assert!(second.inspect(|w| w.towns().get(town_a).is_none()));
    assert!(first.inspect(|w| w.towns().get(town_b).is_none()));
    delete_town_in(&first, town_a);
    delete_town_in(&second, town_b);
    delete_herd_in(&first, herd_a);
    delete_herd_in(&second, herd_b);

    let dm_a = dm_body::game::Game::for_owner(&first);
    let dm_b = dm_body::game::Game::for_owner(&second);
    assert_eq!(dm_a.read(|w| ClassRef::Slot(ClassId::new(1)).resolve(w).unwrap().fields.mUnitType), 111);
    assert_eq!(dm_b.read(|w| ClassRef::Slot(ClassId::new(1)).resolve(w).unwrap().fields.mUnitType), 222);
    assert!(!game_hooks::is_installed());
}
