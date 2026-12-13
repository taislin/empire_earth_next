//! EEWorld's ghost units (game core lane, round 15; was the C++'s `EEWorld::mGhostUnits`, a
//! `std::vector<EEGhostUnit*>` at +0x9c0 whose standard-library size moved every later member of the world): the
//! placement ghosts of the build gate and the scenario editor, in the order they were added. The ghosts are the
//! world's (`World::ghost`); the list holds their ids. The ghosts' own lock (`mGhostUnitsLock`) stays the callers'
//! to hold around a walk, as before; the list's mutex only keeps each call whole.

use crate::ids::GhostId;
use crate::world::game_hooks::{with_world, with_world_mut};

/// [`count`] operating directly on `w`.
pub fn count_in(w: &crate::World) -> usize {
    w.app_ghosts.len()
}

/// The number of ghosts (`EEWorld::GetNumGhostUnits`).
pub fn count() -> usize {
    with_world(count_in)
}

/// [`at`] operating directly on `w`.
pub fn at_in(w: &crate::World, i: usize) -> Option<GhostId> {
    w.app_ghosts.get(i).copied()
}

/// The ghost `i` (`mGhostUnits[i]`), None past the end.
pub fn at(i: usize) -> Option<GhostId> {
    with_world(|w| at_in(w, i))
}

/// `mGhostUnits.size()`.
pub fn ee_app_ghost_count() -> usize {
    count()
}

/// [`push`] operating directly on `w`.
pub fn push_in(w: &mut crate::World, ghost: GhostId) {
    w.app_ghosts.push(ghost);
}

/// `mGhostUnits.push_back(ghost)` (EEWorld::AddGhostUnit).
pub fn push(ghost: GhostId) {
    with_world_mut(|w| push_in(w, ghost));
}

/// [`pop`] operating directly on `w`.
pub fn pop_in(w: &mut crate::World) -> Option<GhostId> {
    w.app_ghosts.pop()
}

/// `mGhostUnits.back()` then `pop_back()`: the last ghost taken off the list (None when there is none).
pub fn pop() -> Option<GhostId> {
    with_world_mut(pop_in)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_ghosts_keep_their_order_and_pop_from_the_back() {
        let (a, b) = (GhostId::from_parts(0, 1), GhostId::from_parts(1, 1));
        assert_eq!(ee_app_ghost_count(), 0);
        assert!(pop().is_none());
        push(a);
        push(b);
        assert_eq!((count(), at(0), at(1), at(2)), (2, Some(a), Some(b), None));
        assert_eq!(pop(), Some(b));
        assert_eq!(pop(), Some(a));
        assert_eq!(count(), 0);
    }
}
