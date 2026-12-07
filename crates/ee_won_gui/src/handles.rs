//! Safe 1-based opaque handle tables for internal GUI objects.
//!
//! Each table encodes a 1-based slot index and a unique non-zero 8-bit tag into a `usize`
//! (`(slot << 8) | tag`), so handles are always non-null (`>= 256`), never collide across tables
//! (e.g. in [`crate::registry`]), and can be round-tripped through opaque `*mut T` / `*const T`
//! FFI signatures without dereferencing raw pointers.

use std::sync::{Arc, Mutex, RwLock, RwLockReadGuard, RwLockWriteGuard};

/// Thread-safe drop-in replacement for `RefCell` on shared GUI and lobby objects.
#[derive(Default, Debug)]
pub struct StateCell<T>(RwLock<T>);

impl<T> StateCell<T> {
    pub const fn new(value: T) -> Self {
        Self(RwLock::new(value))
    }
    pub fn borrow(&self) -> RwLockReadGuard<'_, T> {
        self.0.read().unwrap_or_else(|e| e.into_inner())
    }
    pub fn borrow_mut(&self) -> RwLockWriteGuard<'_, T> {
        self.0.write().unwrap_or_else(|e| e.into_inner())
    }
}

pub struct HandleTable<T> {
    tag: u8,
    slots: Mutex<Vec<Slot<T>>>,
}

/// A table slot: its object, and its generation (bumped each time the object is removed, so a handle to an
/// earlier object of the slot no longer matches).
struct Slot<T> {
    generation: u32,
    value: Option<Arc<T>>,
}

/// The generation's bits in a handle (above the slot and the tag).
const GEN_SHIFT: u32 = 32;
const GEN_MASK: u32 = 0x00ff_ffff;
const SLOT_MASK: usize = 0x00ff_ffff;

impl<T> HandleTable<T> {
    pub(crate) const fn new(tag: u8) -> Self {
        Self { tag, slots: Mutex::new(Vec::new()) }
    }

    fn encode(&self, idx: usize, generation: u32) -> usize {
        ((generation as usize & GEN_MASK as usize) << GEN_SHIFT) | ((idx + 1) << 8) | usize::from(self.tag)
    }

    /// The slot index of `handle` and its generation, if the handle is this table's.
    fn decode(&self, handle: usize) -> Option<(usize, u32)> {
        if handle == 0 || (handle & 0xff) != usize::from(self.tag) {
            return None;
        }
        let idx = ((handle >> 8) & SLOT_MASK).checked_sub(1)?;
        Some((idx, (handle >> GEN_SHIFT) as u32 & GEN_MASK))
    }

    pub(crate) fn insert(&self, value: T) -> usize {
        let mut slots = self.slots.lock().unwrap_or_else(|e| e.into_inner());
        let arc = Arc::new(value);
        if let Some(i) = slots.iter().position(|s| s.value.is_none()) {
            slots[i].value = Some(arc);
            return self.encode(i, slots[i].generation);
        }
        assert!(slots.len() < SLOT_MASK, "handle table {} full", self.tag);
        slots.push(Slot { generation: 0, value: Some(arc) });
        self.encode(slots.len() - 1, 0)
    }

    pub(crate) fn get(&self, handle: usize) -> Option<Arc<T>> {
        let (idx, generation) = self.decode(handle)?;
        let slots = self.slots.lock().unwrap_or_else(|e| e.into_inner());
        let slot = slots.get(idx).filter(|s| s.generation & GEN_MASK == generation)?;
        slot.value.as_ref().map(Arc::clone)
    }

    pub(crate) fn remove(&self, handle: usize) -> Option<Arc<T>> {
        let (idx, generation) = self.decode(handle)?;
        let mut slots = self.slots.lock().unwrap_or_else(|e| e.into_inner());
        let slot = slots.get_mut(idx).filter(|s| s.generation & GEN_MASK == generation)?;
        let v = slot.value.take();
        if v.is_some() {
            slot.generation = slot.generation.wrapping_add(1);
        }
        v
    }
}

pub trait Handled: Sized + 'static {
    #[doc(hidden)]
    fn handle_table() -> &'static HandleTable<Self>;
}

pub fn lookup<T: Handled>(handle: usize) -> Option<Arc<T>> {
    T::handle_table().get(handle)
}

pub(crate) fn remove<T: Handled>(handle: usize) -> Option<Arc<T>> {
    T::handle_table().remove(handle)
}

/// A typed handle-table id: never a pointer, so it cannot be dereferenced or mistaken for a `Box` address.
/// [`Handle::raw`] is the value C-layout memory and the registry store; 0 is none.
pub struct Handle<T>(usize, std::marker::PhantomData<fn() -> T>);

impl<T> Clone for Handle<T> {
    fn clone(&self) -> Self {
        *self
    }
}
impl<T> Copy for Handle<T> {}
impl<T> PartialEq for Handle<T> {
    fn eq(&self, other: &Self) -> bool {
        self.0 == other.0
    }
}
impl<T> Eq for Handle<T> {}
impl<T> std::fmt::Debug for Handle<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Handle({:#x})", self.0)
    }
}

impl<T> Handle<T> {
    /// No object.
    pub const NONE: Self = Handle(0, std::marker::PhantomData);
    /// The handle a raw value names (a value [`Handle::raw`] gave, or 0).
    pub const fn from_raw(raw: usize) -> Self {
        Handle(raw, std::marker::PhantomData)
    }
    /// The raw value (for C-layout slots and the registry).
    pub const fn raw(self) -> usize {
        self.0
    }
    /// Whether it names no object.
    pub const fn is_none(self) -> bool {
        self.0 == 0
    }
}

impl<T: Handled> Handle<T> {
    /// The object, if it is still in its table.
    pub fn get(self) -> Option<Arc<T>> {
        lookup::<T>(self.0)
    }
}

/// Inserts `value` into its table and returns its typed handle.
pub(crate) fn insert_handle<T: Handled>(value: T) -> Handle<T> {
    Handle::from_raw(T::handle_table().insert(value))
}

/// A `Cell` for shared GUI and lobby objects (they are shared across threads, so `Sync`): a `Copy` value under a lock.
#[derive(Default, Debug)]
pub struct SyncCell<T: Copy>(Mutex<T>);

impl<T: Copy> SyncCell<T> {
    pub const fn new(value: T) -> Self {
        Self(Mutex::new(value))
    }
    pub fn get(&self) -> T {
        *self.0.lock().unwrap_or_else(|e| e.into_inner())
    }
    pub fn set(&self, value: T) {
        *self.0.lock().unwrap_or_else(|e| e.into_inner()) = value;
    }
    pub fn replace(&self, value: T) -> T {
        std::mem::replace(&mut *self.0.lock().unwrap_or_else(|e| e.into_inner()), value)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    struct Probe(u32);
    static PROBES: HandleTable<Probe> = HandleTable::new(250);
    impl Handled for Probe {
        fn handle_table() -> &'static HandleTable<Self> {
            &PROBES
        }
    }

    #[test]
    fn a_stale_handle_finds_nothing_after_its_slot_is_reused() {
        let a = insert_handle(Probe(1));
        assert_eq!(a.get().map(|p| p.0), Some(1));
        assert!(remove::<Probe>(a.raw()).is_some());
        assert!(a.get().is_none());
        // the slot is reused for a new object: the old handle still finds nothing, the new one its object
        let b = insert_handle(Probe(2));
        assert_eq!(a.raw() & 0xffff_ffff, b.raw() & 0xffff_ffff, "same slot and tag");
        assert_ne!(a, b);
        assert!(a.get().is_none());
        assert!(remove::<Probe>(a.raw()).is_none(), "a stale remove leaves the new object");
        assert_eq!(b.get().map(|p| p.0), Some(2));
        assert!(remove::<Probe>(b.raw()).is_some());
        // other tables' values and 0 are never this table's
        assert!(Handle::<Probe>::NONE.get().is_none());
        assert!(lookup::<Probe>(b.raw() & !0xff | 1).is_none());
    }
}
