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
    assert!(!ee_sim::app::capture::ee_app_capture_active());
    let read = ee_sim::world::WorldRead::begin();
    assert!(ee_sim::world::UnitView::of(&read, 1).is_none());
    assert!(ee_sim::world::UnitView::by_id(&read, 7).is_none());
    assert_eq!(game_hooks::world_address(), 0);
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
