//! Typed ids into the renderer's own tables (no address is ever a handle).

use std::marker::PhantomData;

/// An id of a `T` in a [`Table<T>`]: an index and the slot's generation, so a stale id finds nothing.
pub struct Id<T> {
    index: u32,
    generation: u32,
    kind: PhantomData<fn() -> T>,
}

impl<T> Id<T> {
    pub fn index(self) -> u32 {
        self.index
    }

    /// The id as an integer for a record that keeps it as one (never 0: 0 is no id). [`Id::from_raw`] decodes it.
    pub fn to_raw(self) -> u64 {
        ((u64::from(self.generation) << 32) | u64::from(self.index)).wrapping_add(1)
    }

    /// The id [`Id::to_raw`] gave (None for 0). A stale id finds nothing in its table.
    pub fn from_raw(raw: u64) -> Option<Id<T>> {
        let raw = raw.checked_sub(1)?;
        Some(Id { index: raw as u32, generation: (raw >> 32) as u32, kind: PhantomData })
    }
}

impl<T> Clone for Id<T> {
    fn clone(&self) -> Self {
        *self
    }
}
impl<T> Copy for Id<T> {}
impl<T> PartialEq for Id<T> {
    fn eq(&self, other: &Self) -> bool {
        self.index == other.index && self.generation == other.generation
    }
}
impl<T> Eq for Id<T> {}
impl<T> std::hash::Hash for Id<T> {
    fn hash<H: std::hash::Hasher>(&self, state: &mut H) {
        (self.index, self.generation).hash(state)
    }
}
impl<T> std::fmt::Debug for Id<T> {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "Id({}#{})", self.index, self.generation)
    }
}

struct Slot<T> {
    generation: u32,
    value: Option<T>,
}

/// The renderer's table of `T`s (textures, meshes, terrain chunks...): inserted, looked up and removed by [`Id`].
pub type Table<T> = TaggedTable<T, T>;

/// A renderer table keyed by an independent marker. Shared geometry can
/// hold a typed identifier without depending on the renderer's payload.
pub struct TaggedTable<T, K> {
    marker: PhantomData<fn() -> K>,
    slots: Vec<Slot<T>>,
    free: Vec<u32>,
}

impl<T, K> Default for TaggedTable<T, K> {
    fn default() -> Self {
        Self { marker: PhantomData, slots: Vec::new(), free: Vec::new() }
    }
}

impl<T, K> TaggedTable<T, K> {
    pub fn insert(&mut self, value: T) -> Id<K> {
        let index = match self.free.pop() {
            Some(index) => {
                let slot = &mut self.slots[index as usize];
                slot.generation = slot.generation.wrapping_add(1);
                slot.value = Some(value);
                index
            }
            None => {
                self.slots.push(Slot { generation: 0, value: Some(value) });
                (self.slots.len() - 1) as u32
            }
        };
        Id { index, generation: self.slots[index as usize].generation, kind: PhantomData }
    }

    pub fn get(&self, id: Id<K>) -> Option<&T> {
        self.slots.get(id.index as usize).filter(|s| s.generation == id.generation).and_then(|s| s.value.as_ref())
    }

    pub fn get_mut(&mut self, id: Id<K>) -> Option<&mut T> {
        self.slots.get_mut(id.index as usize).filter(|s| s.generation == id.generation).and_then(|s| s.value.as_mut())
    }

    pub fn remove(&mut self, id: Id<K>) -> Option<T> {
        let slot = self.slots.get_mut(id.index as usize).filter(|s| s.generation == id.generation)?;
        let value = slot.value.take()?;
        self.free.push(id.index);
        Some(value)
    }

    pub fn len(&self) -> usize {
        self.slots.iter().filter(|s| s.value.is_some()).count()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

/// Opaque animated-texture key used in graphic records.
pub enum AnimatedTextureKey {}
pub type AnimatedTextureId = Id<AnimatedTextureKey>;
