//! The engine's sparse point set (`U2DSparseArrayPointContainer`, `include/lle/U2DSparseArray.h`): `set` is the set,
//! this module its C ABI. The C++ class owns a handle (`EeSparseArray`) and its members are inline forwarders over
//! this module's header, rust/base/sparse.h, which names nothing else (the AI's areas, path sub sectors and the
//! explore goal hold their tiles in one; the AI's A* searches, ee_sim::astar, re-export it).

#![deny(unsafe_op_in_unsafe_fn)]

pub mod set;

use set::SparseArray;

/// A tile (`U2DPoint<long>`).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EePoint {
    pub x: i32,
    pub y: i32,
}

/// One `U2DSparseArrayPointContainer`'s points (opaque to C++).
#[derive(Clone, Default)]
pub struct EeSparseArray {
    pub set: SparseArray,
}

/// `Size()`.
///
/// # Safety
/// `s` a live set.
pub unsafe fn ee_sparse_size(s: *const EeSparseArray) -> i32 {
    // SAFETY: the caller's contract
    unsafe { &*s }.set.size()
}

/// `Contains(point)`.
///
/// # Safety
/// `s` a live set.
pub unsafe fn ee_sparse_contains(s: *const EeSparseArray, x: i32, y: i32) -> bool {
    // SAFETY: the caller's contract
    unsafe { &*s }.set.contains(EePoint { x, y })
}

/// `GetClosestPoint(point)`.
///
/// # Safety
/// `s` a live set.
pub unsafe fn ee_sparse_closest_point(s: *const EeSparseArray, x: i32, y: i32) -> EePoint {
    // SAFETY: the caller's contract
    unsafe { &*s }.set.closest_point(EePoint { x, y })
}
