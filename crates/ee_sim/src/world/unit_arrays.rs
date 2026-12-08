//! Rust-owned raw-pointer array trait ([`RawArray`]) still used by scenario record arrays (`scenario/elements.rs`),
//! plus safe helpers for `EEComplexUnit`'s owned `Vec` containers.

use std::mem::ManuallyDrop;
use std::ptr::null_mut;

use super::unit_fields::EeUnitsComplexUnitFields;

/// Borrows `count` initialized elements starting at `addr` (empty if `addr == 0` or `count == 0`).
pub(crate) fn slice_at<'a, T>(addr: usize, count: usize) -> &'a [T] {
    if addr == 0 || count == 0 {
        return &[];
    }
    // SAFETY: caller guarantees `count` initialized `T`s at `addr` for `'a`.
    unsafe { std::slice::from_raw_parts(std::ptr::with_exposed_provenance(addr), count) }
}

/// Mutably borrows `count` initialized elements starting at `addr` (empty if `addr == 0` or `count == 0`).
pub(crate) fn slice_at_mut<'a, T>(addr: usize, count: usize) -> &'a mut [T] {
    if addr == 0 || count == 0 {
        return &mut [];
    }
    // SAFETY: caller guarantees `count` exclusively-borrowed `T`s at `addr` for `'a`.
    unsafe { std::slice::from_raw_parts_mut(std::ptr::with_exposed_provenance_mut(addr), count) }
}

/// Borrows a single initialized `T` at non-zero `addr`.
#[inline]
pub(crate) fn ref_at<'a, T>(addr: usize) -> &'a T {
    &slice_at::<T>(addr, 1)[0]
}

/// Mutably borrows a single initialized `T` at non-zero `addr`.
#[inline]
pub(crate) fn mut_at<'a, T>(addr: usize) -> &'a mut T {
    &mut slice_at_mut::<T>(addr, 1)[0]
}

/// Copies the bytes of a NUL-terminated C string at `addr` (empty if `addr == 0`).
pub(crate) fn cstr_bytes_at(addr: usize) -> Vec<u8> {
    if addr == 0 {
        return Vec::new();
    }
    // SAFETY: caller guarantees a live NUL-terminated C string at `addr`.
    unsafe { std::ffi::CStr::from_ptr(std::ptr::with_exposed_provenance(addr)) }.to_bytes().to_vec()
}

/// An array member's parts.
pub trait RawArray {
    type T;
    fn parts(&mut self) -> (&mut *mut Self::T, &mut usize, &mut usize);
    fn data(&self) -> (*mut Self::T, usize);

    /// The elements.
    fn as_slice(&self) -> &[Self::T] {
        let (data, count) = self.data();
        slice_at(data as usize, count)
    }
    /// The elements, writable.
    fn as_mut_slice(&mut self) -> &mut [Self::T] {
        let (data, count) = self.data();
        slice_at_mut(data as usize, count)
    }
    fn len(&self) -> usize {
        self.data().1
    }
    fn is_empty(&self) -> bool {
        self.len() == 0
    }
    /// `f` on the array as a `Vec` (the record reads empty meanwhile; its storage kept or handed back).
    fn with<R>(&mut self, f: impl FnOnce(&mut Vec<Self::T>) -> R) -> R {
        let (data, count, capacity) = self.parts();
        let mut v = if data.is_null() || *capacity == 0 {
            Vec::new()
        } else {
            // SAFETY: the parts of a Vec this module made (or zeroed: handled above)
            unsafe { Vec::from_raw_parts(*data, *count, *capacity) }
        };
        *data = null_mut();
        *count = 0;
        *capacity = 0;
        let r = f(&mut v);
        let mut v = ManuallyDrop::new(v);
        let (data, count, capacity) = self.parts();
        *capacity = v.capacity();
        *count = v.len();
        *data = if *capacity == 0 { null_mut() } else { v.as_mut_ptr() };
        r
    }
    fn push(&mut self, value: Self::T) {
        self.with(|v| v.push(value));
    }
    fn insert(&mut self, at: usize, value: Self::T) {
        self.with(|v| v.insert(at, value));
    }
    fn remove(&mut self, at: usize) {
        self.with(|v| {
            v.remove(at);
        });
    }
    fn clear(&mut self) {
        self.with(|v| v.clear());
    }
    /// `*this = other` (the elements copied, this array's storage reused)
    fn assign(&mut self, other: &[Self::T])
    where
        Self::T: Copy,
    {
        self.with(|v| {
            v.clear();
            v.extend_from_slice(other);
        });
    }
    /// The storage freed, the array zeroed.
    fn free(&mut self) {
        self.with(|v| *v = Vec::new());
    }
    /// The parts zeroed without freeing (the constructor's: the member is not yet initialized).
    fn init(&mut self) {
        let (data, count, capacity) = self.parts();
        *data = null_mut();
        *count = 0;
        *capacity = 0;
    }
}

/// Clears all owned `Vec` containers on `EEComplexUnit`.
pub fn clear(f: &mut EeUnitsComplexUnitFields) {
    f.mCargo.clear();
    f.mBuildQueue.clear();
    f.mHeldUnits.clear();
    f.mUnitVariables.clear();
    f.mBoundedPathTiles.clear();
    f.mCitizenBuildQueue.clear();
    f.mIgnoredTargets.clear();
}

/// Frees the backing storage of all owned `Vec` containers on `EEComplexUnit`.
pub fn free(f: &mut EeUnitsComplexUnitFields) {
    f.mCargo = Vec::new();
    f.mBuildQueue = Vec::new();
    f.mHeldUnits = Vec::new();
    f.mUnitVariables = Vec::new();
    f.mBoundedPathTiles = Vec::new();
    f.mCitizenBuildQueue = Vec::new();
    f.mIgnoredTargets = Vec::new();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ids::UnitId;

    #[test]
    fn grows_erases_and_frees() {
        let mut f = EeUnitsComplexUnitFields::default();
        assert!(f.mCargo.is_empty());
        for i in 1..=5u32 {
            f.mCargo.push(Some(UnitId::from_parts(i, 1)));
        }
        f.mCargo.remove(1);
        f.mCargo.insert(0, Some(UnitId::from_parts(9, 1)));
        let cargo: Vec<u32> = f.mCargo.iter().map(|c| c.unwrap().index()).collect();
        assert_eq!(cargo, [9, 1, 3, 4, 5]);
        f.mCargo.clear();
        assert!(f.mCargo.is_empty() && f.mCargo.capacity() > 0);
        free(&mut f);
        assert!(f.mCargo.is_empty() && f.mCargo.capacity() == 0);
    }
}
