//! Saved objects repair their links in registration order, interleaving
//! game-owned managers with units from the simulation arena.
use crate::ids::DoppelgangerId;
use std::sync::Mutex;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Restorable {
    Effects(usize),
    Environment(usize),
    Calamities(usize),
    Doppelganger(DoppelgangerId),
}

#[derive(Default, Debug)]
pub struct Restorables(Mutex<Vec<Restorable>>);

impl Restorables {
    pub fn push(&self, item: Restorable) {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).push(item);
    }

    /// Before the repair pass starts, forget an object that a later chunk
    /// superseded. Its replacement joins at its own position in the stream.
    /// Release the queue lock before the loader invokes any destructor.
    pub fn unregister(&self, old: Restorable) {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).retain(|item| *item != old);
    }

    /// Read one entry and release the lock before repair. Entries appended
    /// during a repair are visible to the next iteration of the same pass.
    pub fn at(&self, index: usize) -> Option<Restorable> {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).get(index).copied()
    }

    pub fn clear(&self) {
        self.0.lock().unwrap_or_else(|e| e.into_inner()).clear();
    }
}

#[cfg(test)]
mod tests {
    use super::{DoppelgangerId, Restorable::*, Restorables};

    #[test]
    fn replaced_managers_rejoin_after_interleaved_unit_repairs() {
        let queue = Restorables::default();
        let a = Doppelganger(DoppelgangerId::from_raw(1 << 32).unwrap());
        let b = Doppelganger(DoppelgangerId::from_raw((1 << 32) + 1).unwrap());
        for item in [Effects(7), a, Environment(8), Calamities(9), b] {
            queue.push(item);
        }
        queue.unregister(Environment(8));
        queue.push(Environment(10));
        queue.unregister(Effects(7));
        queue.push(Effects(8));
        queue.unregister(Calamities(9));
        queue.push(Calamities(11));
        assert_eq!(queue.at(0), Some(a));
        assert_eq!(queue.at(1), Some(b));
        assert_eq!(queue.at(2), Some(Environment(10)));
        assert_eq!(queue.at(3), Some(Effects(8)));
        assert_eq!(queue.at(4), Some(Calamities(11)));
        assert_eq!(queue.at(5), None);
    }

    #[test]
    fn mixed_repair_order_includes_registrations_during_the_pass() {
        let queue = Restorables::default();
        let other = Restorables::default();
        let d = Doppelganger(DoppelgangerId::from_raw(1 << 32).unwrap());
        queue.push(Effects(7));
        queue.push(d);
        queue.push(Environment(9));
        other.push(Effects(1));
        let mut seen = Vec::new();
        while let Some(item) = queue.at(seen.len()) {
            seen.push(item);
            if item == d {
                queue.push(Calamities(5));
            }
        }
        assert_eq!(seen, [Effects(7), d, Environment(9), Calamities(5)]);
        queue.clear();
        assert_eq!(queue.at(0), None);
        assert_eq!(other.at(0), Some(Effects(1)));
    }
}
