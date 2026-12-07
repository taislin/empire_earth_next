//! Generational slot-map arena (`Arena<K, T>`) for simulation object storage (Phase 3 object model).
//!
//! Design properties:
//! - Contiguous slot `Vec` with per-slot `u32` generation counters (starting at 1, skipping 0 on wrap).
//! - LIFO free list (`Vec<u32>`): the most recently freed slot is reused first, mirroring `ee_base::util::pool`
//!   (`UMemoryPool<T>`) reuse order for determinism hazards H1/H2/H3.
//! - [`Arena::with_preallocated`] pre-fills `count` slots with free list `0..count`, so initial allocations hand out
//!   `count - 1, count - 2, ..., 0` and freed slots come back immediately, matching `UMemoryPool`'s single-chunk LIFO
//!   order.
//! - Slot-order iteration (`iter`, `iter_mut`, `keys`, `values`, `values_mut`) walks slots `0..slots.len()` in
//!   ascending index order.
//! - `get2_mut` borrows two disjoint live entries simultaneously using safe `slice::split_at_mut`.

use core::marker::PhantomData;

use crate::ids::ArenaKey;

#[derive(Clone, Debug)]
struct Slot<T> {
    gen: u32,
    value: Option<T>,
}

/// Generational arena storing `T` values addressed by typed keys `K`.
#[derive(Clone, Debug)]
pub struct Arena<K: ArenaKey, T> {
    slots: Vec<Slot<T>>,
    free: Vec<u32>,
    len: usize,
    _key: PhantomData<K>,
}

impl<K: ArenaKey, T> Default for Arena<K, T> {
    fn default() -> Self {
        Self::new()
    }
}

impl<K: ArenaKey, T> Arena<K, T> {
    /// Creates an empty arena. Slots grow forward (`0, 1, 2, ...`) and freed slots are reused LIFO.
    pub fn new() -> Self {
        Self { slots: Vec::new(), free: Vec::new(), len: 0, _key: PhantomData }
    }

    /// Creates an empty arena with reserved backing capacity for `capacity` slots.
    pub fn with_capacity(capacity: usize) -> Self {
        Self { slots: Vec::with_capacity(capacity), free: Vec::new(), len: 0, _key: PhantomData }
    }

    /// Creates an empty arena with `count` preallocated empty slots whose LIFO free stack holds `0..count`.
    ///
    /// The first `count` inserts pop indices `count - 1, count - 2, ..., 0`, and any removed slot is pushed onto the
    /// top of the free stack so the next insert reuses it immediately — mirroring `ee_base::util::pool::EeUtilPool`.
    pub fn with_preallocated(count: usize) -> Self {
        assert!(u32::try_from(count).is_ok(), "arena preallocation exceeds u32::MAX");
        let mut slots = Vec::with_capacity(count);
        for _ in 0..count {
            slots.push(Slot { gen: 1, value: None });
        }
        let free = (0..count as u32).collect();
        Self { slots, free, len: 0, _key: PhantomData }
    }

    /// Number of live elements in the arena.
    pub fn len(&self) -> usize {
        self.len
    }

    /// Returns `true` if the arena holds no live elements.
    pub fn is_empty(&self) -> bool {
        self.len == 0
    }

    /// Total number of allocated slots (live + free).
    pub fn capacity(&self) -> usize {
        self.slots.len()
    }

    /// Clears all slots and resets the arena to empty.
    pub fn clear(&mut self) {
        self.slots.clear();
        self.free.clear();
        self.len = 0;
    }

    /// Inserts `value` and returns its generational key.
    ///
    /// Reuses the most recently freed slot (LIFO) if one is available; otherwise appends a new slot.
    pub fn insert(&mut self, value: T) -> K {
        self.insert_with_key(|_| value)
    }

    /// Inserts a value constructed with its own assigned key.
    pub fn insert_with_key(&mut self, f: impl FnOnce(K) -> T) -> K {
        if let Some(index) = self.free.pop() {
            let slot = &mut self.slots[index as usize];
            debug_assert!(slot.value.is_none(), "arena free list pointed to an occupied slot");
            let key = K::from_parts(index, slot.gen);
            slot.value = Some(f(key));
            self.len += 1;
            key
        } else {
            let index = u32::try_from(self.slots.len()).expect("arena exceeded u32::MAX slots");
            let gen = 1;
            let key = K::from_parts(index, gen);
            self.slots.push(Slot { gen, value: Some(f(key)) });
            self.len += 1;
            key
        }
    }

    /// Removes and returns the value for `key`, or `None` if `key` is stale or out of range.
    ///
    /// Advances the slot's generation counter (skipping 0 on wrap) and pushes the slot index onto the LIFO free list.
    pub fn remove(&mut self, key: K) -> Option<T> {
        let index = key.index() as usize;
        let slot = self.slots.get_mut(index)?;
        if slot.gen != key.gen() {
            return None;
        }
        let value = slot.value.take()?;
        let next_gen = slot.gen.wrapping_add(1);
        slot.gen = if next_gen == 0 { 1 } else { next_gen };
        self.free.push(key.index());
        self.len -= 1;
        Some(value)
    }

    /// Returns `true` if `key` refers to a currently live entry.
    pub fn contains(&self, key: K) -> bool {
        self.slots.get(key.index() as usize).is_some_and(|slot| slot.gen == key.gen() && slot.value.is_some())
    }

    /// Returns a shared reference to the live entry for `key`, or `None` if missing or stale.
    pub fn get(&self, key: K) -> Option<&T> {
        let slot = self.slots.get(key.index() as usize)?;
        if slot.gen == key.gen() {
            slot.value.as_ref()
        } else {
            None
        }
    }

    /// Returns a mutable reference to the live entry for `key`, or `None` if missing or stale.
    pub fn get_mut(&mut self, key: K) -> Option<&mut T> {
        let slot = self.slots.get_mut(key.index() as usize)?;
        if slot.gen == key.gen() {
            slot.value.as_mut()
        } else {
            None
        }
    }

    /// Returns mutable references to two disjoint live entries, or `None` if either key is invalid/stale or both keys
    /// refer to the same slot.
    pub fn get2_mut(&mut self, a: K, b: K) -> Option<(&mut T, &mut T)> {
        let ai = a.index() as usize;
        let bi = b.index() as usize;
        if ai == bi || ai >= self.slots.len() || bi >= self.slots.len() {
            return None;
        }
        let (slot_a, slot_b) = if ai < bi {
            let (left, right) = self.slots.split_at_mut(bi);
            (&mut left[ai], &mut right[0])
        } else {
            let (left, right) = self.slots.split_at_mut(ai);
            (&mut right[0], &mut left[bi])
        };
        if slot_a.gen != a.gen() || slot_b.gen != b.gen() {
            return None;
        }
        match (slot_a.value.as_mut(), slot_b.value.as_mut()) {
            (Some(va), Some(vb)) => Some((va, vb)),
            _ => None,
        }
    }

    /// Iterates over all live `(key, &value)` pairs in ascending slot-index order.
    pub fn iter(&self) -> impl Iterator<Item = (K, &T)> {
        self.slots
            .iter()
            .enumerate()
            .filter_map(|(i, slot)| slot.value.as_ref().map(|v| (K::from_parts(i as u32, slot.gen), v)))
    }

    /// Iterates over all live `(key, &mut value)` pairs in ascending slot-index order.
    pub fn iter_mut(&mut self) -> impl Iterator<Item = (K, &mut T)> {
        self.slots.iter_mut().enumerate().filter_map(|(i, slot)| {
            let gen = slot.gen;
            slot.value.as_mut().map(|v| (K::from_parts(i as u32, gen), v))
        })
    }

    /// Iterates over all live keys in ascending slot-index order.
    pub fn keys(&self) -> impl Iterator<Item = K> + '_ {
        self.slots
            .iter()
            .enumerate()
            .filter_map(|(i, slot)| slot.value.as_ref().map(|_| K::from_parts(i as u32, slot.gen)))
    }

    /// Iterates over all live `&value` references in ascending slot-index order.
    pub fn values(&self) -> impl Iterator<Item = &T> {
        self.slots.iter().filter_map(|slot| slot.value.as_ref())
    }

    /// Iterates over all live `&mut value` references in ascending slot-index order.
    pub fn values_mut(&mut self) -> impl Iterator<Item = &mut T> {
        self.slots.iter_mut().filter_map(|slot| slot.value.as_mut())
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ids::{AreaId, UnitId};

    #[test]
    fn insert_get_remove_and_len() {
        let mut arena: Arena<UnitId, &'static str> = Arena::new();
        assert!(arena.is_empty());
        assert_eq!(arena.len(), 0);

        let a = arena.insert("alpha");
        let b = arena.insert("beta");
        assert!(!arena.is_empty());
        assert_eq!(arena.len(), 2);
        assert_eq!(a.index(), 0);
        assert_eq!(b.index(), 1);
        assert!(arena.contains(a));
        assert_eq!(arena.get(a), Some(&"alpha"));
        assert_eq!(arena.get(b), Some(&"beta"));

        *arena.get_mut(b).unwrap() = "BETA";
        assert_eq!(arena.get(b), Some(&"BETA"));

        assert_eq!(arena.remove(a), Some("alpha"));
        assert_eq!(arena.len(), 1);
        assert!(!arena.contains(a));
        assert_eq!(arena.get(a), None);
        assert_eq!(arena.remove(a), None);

        arena.clear();
        assert!(arena.is_empty());
        assert_eq!(arena.capacity(), 0);
    }

    #[test]
    fn lifo_reuse_order_matches_pool() {
        // Mirrors `ee_base::util::pool` (`objects_come_last_index_first_and_a_freed_one_comes_back_first`):
        // a 4-slot preallocated chunk hands out indices [3, 2, 1, 0], and a freed slot comes back immediately.
        let mut arena: Arena<UnitId, i32> = Arena::with_preallocated(4);
        assert!(arena.is_empty());
        assert_eq!(arena.capacity(), 4);

        let a: Vec<UnitId> = (0..4).map(|i| arena.insert(i)).collect();
        assert_eq!(a.iter().map(|k| k.index()).collect::<Vec<_>>(), [3, 2, 1, 0]);

        // Free a[2] (slot 1): next insert must reuse slot 1 with an incremented generation.
        assert_eq!(arena.remove(a[2]), Some(2));
        let reused = arena.insert(20);
        assert_eq!(reused.index(), a[2].index());
        assert_ne!(reused.gen(), a[2].gen());

        // Next insert overflows the initial 4 slots and appends slot 4.
        let overflow = arena.insert(40);
        assert_eq!(overflow.index(), 4);
        assert_eq!(arena.len(), 5);

        // Multiple frees come back in strict LIFO order.
        arena.remove(a[0]); // slot 3
        arena.remove(a[3]); // slot 0
        arena.remove(reused); // slot 1
        let r1 = arena.insert(101);
        let r2 = arena.insert(102);
        let r3 = arena.insert(103);
        assert_eq!([r1.index(), r2.index(), r3.index()], [1, 0, 3]);
    }

    #[test]
    fn stale_generation_is_rejected_after_reuse() {
        let mut arena: Arena<AreaId, u32> = Arena::new();
        let k1 = arena.insert(10);
        assert_eq!(arena.remove(k1), Some(10));
        let k2 = arena.insert(20);

        assert_eq!(k1.index(), k2.index());
        assert_ne!(k1.gen(), k2.gen());

        assert!(!arena.contains(k1));
        assert_eq!(arena.get(k1), None);
        assert_eq!(arena.get_mut(k1), None);
        assert_eq!(arena.remove(k1), None);

        assert!(arena.contains(k2));
        assert_eq!(arena.get(k2), Some(&20));
    }

    #[test]
    fn get2_mut_handles_same_disjoint_and_invalid_keys() {
        let mut arena: Arena<UnitId, i32> = Arena::new();
        let a = arena.insert(1);
        let b = arena.insert(2);
        let c = arena.insert(3);
        arena.remove(c);

        // Same key returns None.
        assert!(arena.get2_mut(a, a).is_none());
        // Stale key returns None.
        assert!(arena.get2_mut(a, c).is_none());
        assert!(arena.get2_mut(c, b).is_none());
        // Out-of-bounds key returns None.
        let oob = UnitId::from_parts(999, 1);
        assert!(arena.get2_mut(a, oob).is_none());
        assert!(arena.get2_mut(oob, b).is_none());

        // Disjoint keys in ascending index order.
        {
            let (va, vb) = arena.get2_mut(a, b).expect("disjoint live keys");
            *va += 10;
            *vb += 20;
        }
        assert_eq!(arena.get(a), Some(&11));
        assert_eq!(arena.get(b), Some(&22));

        // Disjoint keys in descending index order.
        {
            let (vb, va) = arena.get2_mut(b, a).expect("disjoint live keys reversed");
            *vb += 100;
            *va += 200;
        }
        assert_eq!(arena.get(a), Some(&211));
        assert_eq!(arena.get(b), Some(&122));
    }

    #[test]
    fn iteration_is_always_in_ascending_slot_order() {
        let mut arena: Arena<UnitId, i32> = Arena::with_preallocated(4);
        let k3 = arena.insert(30); // slot 3
        let k2 = arena.insert(20); // slot 2
        let k1 = arena.insert(10); // slot 1
        let k0 = arena.insert(0); // slot 0
        arena.remove(k2);

        let pairs: Vec<(UnitId, i32)> = arena.iter().map(|(k, &v)| (k, v)).collect();
        assert_eq!(pairs, [(k0, 0), (k1, 10), (k3, 30)]);

        let keys: Vec<UnitId> = arena.keys().collect();
        assert_eq!(keys, [k0, k1, k3]);

        for (_k, v) in arena.iter_mut() {
            *v += 1;
        }
        let vals: Vec<i32> = arena.values().copied().collect();
        assert_eq!(vals, [1, 11, 31]);
    }

    #[test]
    fn insert_with_key_provides_assigned_key() {
        let mut arena: Arena<UnitId, UnitId> = Arena::new();
        let k = arena.insert_with_key(|id| id);
        assert_eq!(arena.get(k), Some(&k));
    }
}
