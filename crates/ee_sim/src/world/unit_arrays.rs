//! The array members of records ([`VecMember`]: scenario record arrays, `scenario/elements.rs`, and the area effect lists),
//! plus safe helpers for `EEComplexUnit`'s owned `Vec` containers.

use super::unit_fields::EeUnitsComplexUnitFields;

/// Borrows `count` initialized elements starting at `addr` (empty if `addr == 0` or `count == 0`).
///
/// # Safety
/// `addr` is 0 or the exposed address of `count` initialized `T`s that stay live and unwritten for `'a`.
pub(crate) unsafe fn slice_at<'a, T>(addr: usize, count: usize) -> &'a [T] {
    if addr == 0 || count == 0 {
        return &[];
    }
    // SAFETY: caller guarantees `count` initialized `T`s at `addr` for `'a`.
    unsafe { std::slice::from_raw_parts(std::ptr::with_exposed_provenance(addr), count) }
}

/// Mutably borrows `count` initialized elements starting at `addr` (empty if `addr == 0` or `count == 0`).
///
/// # Safety
/// `addr` is 0 or the exposed address of `count` initialized `T`s that stay live for `'a` and are reached through
/// no other reference meanwhile.
pub(crate) unsafe fn slice_at_mut<'a, T>(addr: usize, count: usize) -> &'a mut [T] {
    if addr == 0 || count == 0 {
        return &mut [];
    }
    // SAFETY: caller guarantees `count` exclusively-borrowed `T`s at `addr` for `'a`.
    unsafe { std::slice::from_raw_parts_mut(std::ptr::with_exposed_provenance_mut(addr), count) }
}

/// Borrows a single initialized `T` at non-zero `addr`.
///
/// # Safety
/// As [`slice_at`] for one `T`; `addr` is not 0.
#[inline]
pub(crate) unsafe fn ref_at<'a, T>(addr: usize) -> &'a T {
    // SAFETY: the caller's contract
    &(unsafe { slice_at::<T>(addr, 1) })[0]
}

/// Mutably borrows a single initialized `T` at non-zero `addr`.
///
/// # Safety
/// As [`slice_at_mut`] for one `T`; `addr` is not 0.
#[inline]
pub(crate) unsafe fn mut_at<'a, T>(addr: usize) -> &'a mut T {
    // SAFETY: the caller's contract
    &mut (unsafe { slice_at_mut::<T>(addr, 1) })[0]
}

/// Copies the bytes of a NUL-terminated C string at `addr` (empty if `addr == 0`).
///
/// # Safety
/// `addr` is 0 or the exposed address of a live NUL-terminated C string.
pub(crate) unsafe fn cstr_bytes_at(addr: usize) -> Vec<u8> {
    if addr == 0 {
        return Vec::new();
    }
    // SAFETY: caller guarantees a live NUL-terminated C string at `addr`.
    unsafe { std::ffi::CStr::from_ptr(std::ptr::with_exposed_provenance(addr)) }.to_bytes().to_vec()
}

/// An array member of a record: a `Vec` the record owns (were raw `Vec` parts until the census-laundering fix).
pub trait VecMember {
    type T;
    fn vec(&self) -> &Vec<Self::T>;
    fn vec_mut(&mut self) -> &mut Vec<Self::T>;

    /// The elements.
    fn as_slice(&self) -> &[Self::T] {
        self.vec()
    }
    /// The elements, writable.
    fn as_mut_slice(&mut self) -> &mut [Self::T] {
        self.vec_mut()
    }
    fn len(&self) -> usize {
        self.vec().len()
    }
    fn is_empty(&self) -> bool {
        self.vec().is_empty()
    }
    /// `f` on the array as a `Vec` (the record reads empty meanwhile; its storage kept or handed back).
    fn with<R>(&mut self, f: impl FnOnce(&mut Vec<Self::T>) -> R) -> R {
        let mut v = std::mem::take(self.vec_mut());
        let r = f(&mut v);
        *self.vec_mut() = v;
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
    /// The storage freed, the array emptied.
    fn free(&mut self) {
        self.with(|v| *v = Vec::new());
    }
}

/// [`VecMember`] for a record type whose `items` field is its `Vec`.
#[macro_export]
macro_rules! vec_member {
    ($t:ty, $item:ty) => {
        impl $crate::world::unit_arrays::VecMember for $t {
            type T = $item;
            fn vec(&self) -> &Vec<$item> {
                &self.items
            }
            fn vec_mut(&mut self) -> &mut Vec<$item> {
                &mut self.items
            }
        }
    };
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
