//! Game-side ownership of the simulation [`ee_sim::World`] (Phase 3 object model).
//!
//! `ee_game` owns the single [`World`] instance and passes `&mut World` into simulation ticks and command entry points
//! (and `&World` to read-only observers such as render, HUD and editor).
//!
//! Transitional C-style callbacks in `ee_game` and `ee_sim` (registered via `ee_sim::world::game_hooks`) reach the
//! same single [`World`] through [`with_world`] (shared read) and [`with_world_mut`] (exclusive write). Neither lock
//! is held across opaque host callbacks, so same-thread re-entry cannot deadlock and never synthesizes a temporary
//! `World::new()`.

use std::panic::Location;
#[cfg(not(test))]
use std::sync::{Mutex, OnceLock};

use ee_sim::World;

#[cfg(not(test))]
struct SimWorldOwner {
    world: Mutex<World>,
}

#[cfg(not(test))]
static WORLD: OnceLock<SimWorldOwner> = OnceLock::new();

#[cfg(not(test))]
fn owner() -> &'static SimWorldOwner {
    WORLD.get_or_init(|| SimWorldOwner { world: Mutex::new(World::new()) })
}

/// Runs `f` with shared read access to the game's [`World`], tracking `caller` for nesting checks.
#[cfg(not(test))]
pub fn with_world_at<R>(caller: &'static Location<'static>, f: impl FnOnce(&World) -> R) -> R {
    let _held = ee_sim::world::game_hooks::WorldHeld::enter(caller);
    let guard = owner().world.lock().unwrap_or_else(|e| e.into_inner());
    f(&guard)
}

/// Runs `f` with exclusive mutable access to the game's [`World`], tracking `caller` for nesting checks.
#[cfg(not(test))]
pub fn with_world_mut_at<R>(caller: &'static Location<'static>, f: impl FnOnce(&mut World) -> R) -> R {
    let _held = ee_sim::world::game_hooks::WorldHeld::enter(caller);
    let mut guard = owner().world.lock().unwrap_or_else(|e| e.into_inner());
    f(&mut guard)
}

/// The unit tests (no hooks registered): ee_sim's own fallback World, so that ee_game's accesses and ee_sim's reach
/// one World as in the game, with the same nesting check.
#[cfg(test)]
pub fn with_world_at<R>(caller: &'static Location<'static>, f: impl FnOnce(&World) -> R) -> R {
    ee_sim::world::game_hooks::with_world_at(caller, f)
}

/// As [`with_world_at`] (the unit tests).
#[cfg(test)]
pub fn with_world_mut_at<R>(caller: &'static Location<'static>, f: impl FnOnce(&mut World) -> R) -> R {
    ee_sim::world::game_hooks::with_world_mut_at(caller, f)
}

/// Runs `f` with shared read access to the game's [`World`].
#[track_caller]
pub fn with_world<R>(f: impl FnOnce(&World) -> R) -> R {
    with_world_at(Location::caller(), f)
}

/// Runs `f` with exclusive mutable access to the game's [`World`].
#[track_caller]
pub fn with_world_mut<R>(f: impl FnOnce(&mut World) -> R) -> R {
    with_world_mut_at(Location::caller(), f)
}

/// Resets the game's [`World`] state between games.
pub fn reset_world() {
    with_world_mut(World::clear);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn world_persists_wp_d_arenas_and_resets() {
        reset_world();
        let (goal_id, group_id) = with_world_mut(|w| {
            let gid = w.goals_mut().alloc(6, true, 500);
            let grid = w.groups_mut().alloc(ee_sim::world::Group { units: vec![42, 99], ..Default::default() });
            (gid, grid)
        });
        with_world(|w| {
            assert_eq!(w.goal_kind(goal_id), Some(6));
            assert_eq!(w.group_len(group_id), Some(2));
        });
        reset_world();
        with_world(|w| {
            assert!(w.goals().is_empty());
            assert!(w.groups().is_empty());
            assert!(w.patrol_groups().is_empty());
        });
    }
}
