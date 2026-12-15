//! The units stepped every tick, in their order (RUST_PLAN R5b.4 leaf 6, the tick's first store field):
//! `EEWorld::mUpdateUnits` as a list of unit ids.
//!
//! Active list changes and save restoration write this order directly. The
//! tick traverses it in reverse, resolving each address just before the step.
//!
//! Determinism: a `Vec` in the deque's order; nothing here draws, sorts or hashes.

/// The ids in the deque's order.
#[derive(Default, Debug, Clone, PartialEq, Eq)]
pub struct UpdateOrder {
    ids: Vec<u32>,
}

impl UpdateOrder {
    pub const fn new() -> Self {
        UpdateOrder { ids: Vec::new() }
    }

    /// `mUpdateUnits.push_back`.
    pub fn push(&mut self, id: u32) {
        self.ids.push(id);
    }

    /// `mUpdateUnits.erase(std::find(..., unit))`: the first entry of `id`, the others keeping their order. False
    /// when there is none (the C++ erases only what its find found).
    pub fn erase(&mut self, id: u32) -> bool {
        match self.ids.iter().position(|&i| i == id) {
            Some(at) => {
                self.ids.remove(at);
                true
            }
            None => false,
        }
    }

    /// `mUpdateUnits.clear()`.
    pub fn clear(&mut self) {
        self.ids.clear();
    }

    /// The whole list replaced (a load's saved order, EEPWorldHelper's `RestoreUnitOrder`).
    pub fn reset(&mut self, ids: &[u32]) {
        self.ids.clear();
        self.ids.extend_from_slice(ids);
    }

    pub fn ids(&self) -> &[u32] {
        &self.ids
    }

    pub fn len(&self) -> usize {
        self.ids.len()
    }

    pub fn is_empty(&self) -> bool {
        self.ids.is_empty()
    }

    /// TEST ONLY: the deque's ids (in its order) against this list: 0 when they are the same, else the first index
    /// where they differ plus 1 (the shorter list's length plus 1 when one is the other's start).
    pub fn check(&self, deque: &[u32]) -> u32 {
        match self.ids.iter().zip(deque).position(|(a, b)| a != b) {
            Some(at) => at as u32 + 1,
            None if self.ids.len() != deque.len() => self.ids.len().min(deque.len()) as u32 + 1,
            None => 0,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn push_and_erase_keep_the_deques_order() {
        let mut o = UpdateOrder::new();
        for id in [5, 3, 9, 3, 7] {
            o.push(id);
        }
        // the first 3 goes, the second stays where it is
        assert!(o.erase(3));
        assert_eq!(o.ids(), &[5, 9, 3, 7]);
        assert!(!o.erase(42));
        assert!(o.erase(7));
        assert_eq!(o.ids(), &[5, 9, 3]);
        o.clear();
        assert!(o.is_empty());
        o.reset(&[1, 2, 3]);
        assert_eq!((o.len(), o.ids()), (3, &[1u32, 2, 3][..]));
    }

    #[test]
    fn check_names_the_first_difference() {
        let mut o = UpdateOrder::new();
        o.reset(&[10, 11, 12]);
        assert_eq!(o.check(&[10, 11, 12]), 0);
        assert_eq!(o.check(&[10, 12, 11]), 2);
        assert_eq!(o.check(&[10, 11]), 3);
        assert_eq!(o.check(&[10, 11, 12, 13]), 4);
        assert_eq!(o.check(&[]), 1);
        assert_eq!(UpdateOrder::new().check(&[]), 0);
    }

    #[test]
    fn active_list_reordering_and_tick_updates_share_the_world_order() {
        use crate::app::active::StepList;
        use crate::app::active_ffi::{active_list_in, active_set_list_in};

        let mut world = crate::World::new();
        active_set_list_in(&mut world, StepList::Update, &[0xfe00_0001, 0xfe00_0002]);
        assert_eq!(world.update_order.ids(), [0xfe00_0001, 0xfe00_0002]);
        assert!(world.update_order.erase(0xfe00_0001));
        assert_eq!(active_list_in(&world, StepList::Update), [0xfe00_0002]);
    }
}
