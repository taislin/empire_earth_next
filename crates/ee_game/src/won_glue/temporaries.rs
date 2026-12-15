//! Temporary records used during synchronous lobby calls. Only the integer
//! handle crosses the dispatcher. A nested callback can release or allocate
//! other records without invalidating an active reader or borrowing the table.

use std::collections::BTreeMap;
use std::rc::Rc;

pub(super) struct Handles<T> {
    next: isize,
    live: BTreeMap<isize, Rc<T>>,
}

impl<T> Handles<T> {
    pub(super) const fn new() -> Self {
        Self { next: 1, live: BTreeMap::new() }
    }

    pub(super) fn insert(&mut self, value: T) -> isize {
        let id = self.next;
        self.next = id.checked_add(1).expect("exhausted lobby handles");
        self.live.insert(id, Rc::new(value));
        id
    }

    pub(super) fn get(&self, id: isize) -> Option<Rc<T>> {
        self.live.get(&id).cloned()
    }

    pub(super) fn remove(&mut self, id: isize) -> Option<Rc<T>> {
        self.live.remove(&id)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;

    #[test]
    fn releasing_a_nested_save_keeps_the_current_reader_alive() {
        let saves = RefCell::new(Handles::new());
        let first = saves.borrow_mut().insert("first save");
        assert_ne!(first, 0);
        let reader = saves.borrow().get(first).unwrap();
        let weak = Rc::downgrade(&reader);
        let nested = saves.borrow_mut().insert("nested save");
        drop(saves.borrow_mut().remove(first));
        assert!(saves.borrow().get(first).is_none());
        assert!(saves.borrow_mut().remove(first).is_none());
        assert_eq!(*reader, "first save");
        assert_eq!(*saves.borrow().get(nested).unwrap(), "nested save");
        drop(reader);
        assert!(weak.upgrade().is_none());
        let next = saves.borrow_mut().insert("next save");
        assert_ne!(next, first);
    }

    #[test]
    fn address_snapshots_retain_order_and_signed_host_values_after_clear() {
        let lists = RefCell::new(Handles::new());
        let mut scratch = vec![42isize, -1];
        let id = lists.borrow_mut().insert(scratch.clone());
        scratch.clear();
        let other = lists.borrow_mut().insert(vec![24]);
        assert_eq!(&*lists.borrow().get(id).unwrap(), &[42, -1]);
        assert_eq!(&*lists.borrow().get(other).unwrap(), &[24]);
        assert!(lists.borrow().get(0).is_none());
    }
}
