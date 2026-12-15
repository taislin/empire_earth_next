//! A loaded model's handle (R4.5b step 6): a node (a root or a sub-model) of the model cache (ee_render
//! `model_cache`), as the records that hold a model keep it (a graphic object's parts, a unit's physical model, the
//! tag points, the turrets, orbitals and wheels). An index and its slot's generation: a stale handle finds nothing,
//! and no address is a handle.

use std::num::NonZeroU32;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct ModelHandle {
    index: u32,
    generation: NonZeroU32,
}

impl ModelHandle {
    pub const fn new(index: u32, generation: NonZeroU32) -> ModelHandle {
        ModelHandle { index, generation }
    }

    pub const fn index(self) -> u32 {
        self.index
    }

    pub const fn generation(self) -> NonZeroU32 {
        self.generation
    }

    /// The handle as an integer for a host operation that passes it as one (never 0: 0 is no model).
    /// [`ModelHandle::from_raw`] decodes it.
    pub fn to_raw(self) -> u64 {
        (u64::from(self.generation.get()) << 32) | u64::from(self.index)
    }

    /// The handle [`ModelHandle::to_raw`] gave (None for 0, no model).
    pub fn from_raw(raw: u64) -> Option<ModelHandle> {
        Some(ModelHandle { index: raw as u32, generation: NonZeroU32::new((raw >> 32) as u32)? })
    }

    /// [`ModelHandle::to_raw`] of an optional handle (0 for none).
    pub fn raw_of(handle: Option<ModelHandle>) -> u64 {
        handle.map_or(0, ModelHandle::to_raw)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_handle_round_trips_through_its_integer_and_none_is_zero() {
        let h = ModelHandle::new(7, NonZeroU32::new(3).unwrap());
        assert_eq!(ModelHandle::from_raw(h.to_raw()), Some(h));
        assert_eq!(ModelHandle::from_raw(0), None);
        assert_eq!(ModelHandle::raw_of(None), 0);
        assert_eq!(std::mem::size_of::<Option<ModelHandle>>(), 8);
    }
}
