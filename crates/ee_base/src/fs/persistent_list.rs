//! Persistent types registered at startup. A tag names a constructor, so
//! registration and shutdown never need a spare game object or its address.

use std::collections::{btree_map::Entry, BTreeMap};
use std::sync::{Mutex, MutexGuard};

type Constructors<T> = BTreeMap<i32, fn() -> T>;

pub struct PersistentList<T>(Mutex<Constructors<T>>);

impl<T> PersistentList<T> {
    pub const fn new() -> Self {
        Self(Mutex::new(BTreeMap::new()))
    }

    fn constructors(&self) -> MutexGuard<'_, Constructors<T>> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    /// The first registration wins. A duplicate never allocates an object.
    pub fn register(&self, tag: i32, create: fn() -> T) -> bool {
        if let Entry::Vacant(slot) = self.constructors().entry(tag) {
            slot.insert(create);
            return true;
        }
        false
    }

    pub fn create(&self, tag: i32) -> Option<T> {
        // A constructor may itself use the file system.
        let create = *self.constructors().get(&tag)?;
        Some(create())
    }

    pub fn clear(&self) {
        self.constructors().clear();
    }
}

impl<T> Default for PersistentList<T> {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn duplicate_tags_keep_the_first_constructor_until_shutdown() {
        let list = PersistentList::new();
        assert!(list.register(4, || Box::new(8)));
        assert!(!list.register(4, || panic!("duplicate constructor replaced the first")));
        assert!(list.register(1, || Box::new(16)));
        let mut first = list.create(4).unwrap();
        *first += 1;
        assert_eq!(*list.create(4).unwrap(), 8);
        assert_eq!(*list.create(1).unwrap(), 16);
        assert_eq!(list.create(5), None);
        list.clear();
        assert_eq!(list.create(4), None);
        assert_eq!(list.create(1), None);
        assert_eq!(*first, 9);
        assert!(list.register(4, || Box::new(10)));
    }
}
