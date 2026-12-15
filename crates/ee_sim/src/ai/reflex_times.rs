//! The militia and naval-flight timers are per game and player slot. A
//! resource or script callback can inspect the world, so only update a
//! timestamp here. An issued order always runs after this operation.

use std::sync::atomic::{AtomicU32, Ordering::Relaxed};

#[derive(Debug)]
pub(super) struct ReflexTimes {
    militia: [AtomicU32; 64],
    naval: [AtomicU32; 64],
}

impl Default for ReflexTimes {
    fn default() -> Self {
        Self { militia: [const { AtomicU32::new(0) }; 64], naval: [const { AtomicU32::new(0) }; 64] }
    }
}

impl ReflexTimes {
    pub(super) fn reset(&self) {
        for stamp in self.militia.iter().chain(&self.naval) {
            stamp.store(0, Relaxed);
        }
    }

    pub(super) fn too_soon(&self, player: u32, militia: bool, now: u32, ms: u32) -> bool {
        let stamps = if militia { &self.militia } else { &self.naval };
        let stamp = &stamps[player.min(63) as usize];
        // A timestamp does not publish any other data. Keep a rejected
        // attempt from extending the interval, including after loading an
        // earlier save or rolling the game clock over.
        stamp.try_update(Relaxed, Relaxed, |last| (last == 0 || now < last || now - last >= ms).then_some(now)).is_err()
    }
}

#[cfg(test)]
mod tests {
    use crate::ai::Session;

    #[test]
    fn each_game_and_action_has_its_own_clock() {
        let a = Session::default();
        let b = Session::default();
        assert!(!a.reflexes.too_soon(3, true, 5000, 4000));
        assert!(a.reflexes.too_soon(3, true, 8999, 4000));
        assert!(!a.reflexes.too_soon(3, false, 8999, 4000));
        assert!(!b.reflexes.too_soon(3, true, 8999, 4000));
        assert!(!a.reflexes.too_soon(3, true, 9000, 4000));
        a.reflexes.reset();
        assert!(!a.reflexes.too_soon(3, true, 9001, 4000));
        assert!(!a.reflexes.too_soon(3, false, 9001, 4000));
        assert!(b.reflexes.too_soon(3, true, 9001, 4000));
    }

    #[test]
    fn last_slot_and_zero_and_rewinding_clocks() {
        let session = Session::default();
        let try_at = |id, time| session.reflexes.too_soon(id, false, time, 4000);
        assert!(!try_at(63, 0));
        assert!(!try_at(64, 1));
        assert!(try_at(63, 2));
        assert!(!try_at(62, 2));
        assert!(!try_at(64, u32::MAX));
        assert!(!try_at(63, 2));
        assert!(try_at(63, 3));
    }
}
