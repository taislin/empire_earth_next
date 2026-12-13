//! Engine and game queues exchange nonzero integers. Odd IDs are engine
//! messages, even IDs are game messages. An ID is never reused, so a late
//! release cannot affect an unrelated record.
use std::collections::BTreeMap;
use std::sync::{Mutex, MutexGuard};

use super::nemsg::MessageHeader;

pub(crate) trait Message {
    fn header(&mut self) -> &mut MessageHeader;
}

struct Records<T> {
    next: usize,
    live: BTreeMap<usize, T>,
}

pub(crate) struct Messages<T>(Mutex<Records<T>>);

impl<T: Message> Messages<T> {
    pub(crate) const fn new(first: usize) -> Self {
        assert!(matches!(first, 1 | 2));
        Self(Mutex::new(Records { next: first, live: BTreeMap::new() }))
    }

    fn records(&self) -> MutexGuard<'_, Records<T>> {
        self.0.lock().unwrap_or_else(|e| e.into_inner())
    }

    pub(crate) fn insert(&self, record: T) -> usize {
        let mut table = self.records();
        let id = table.next;
        table.next = id.checked_add(2).expect("message handles exhausted");
        table.live.insert(id, record);
        id
    }

    /// Only local field accesses belong under the table lock. Take a snapshot
    /// before dispatching a callback, executing a message or exporting inputs.
    pub(crate) fn try_with<R>(&self, id: usize, f: impl FnOnce(&mut T) -> R) -> Option<R> {
        self.records().live.get_mut(&id).map(f)
    }

    pub(crate) fn with<R>(&self, id: usize, f: impl FnOnce(&mut T) -> R) -> R {
        self.try_with(id, f).expect("invalid message handle")
    }

    pub(crate) fn with_header<R>(&self, id: usize, f: impl FnOnce(&mut MessageHeader) -> R) -> R {
        self.with(id, |record| f(record.header()))
    }

    pub(crate) fn release(&self, id: usize) {
        let mut table = self.records();
        let Some(record) = table.live.get_mut(&id) else { return };
        if record.header().release() {
            let removed = table.live.remove(&id);
            drop(table);
            // A tick owns references to its inputs, including other ticks.
            drop(removed);
        }
    }

    #[cfg(test)]
    pub(crate) fn contains(&self, id: usize) -> bool {
        self.records().live.contains_key(&id)
    }
}
