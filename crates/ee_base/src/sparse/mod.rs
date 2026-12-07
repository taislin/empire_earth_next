//! The engine's sparse point set (`U2DSparseArrayPointContainer`, `include/lle/U2DSparseArray.h`): `set` is the set,
//! this module its C ABI. The C++ class owns a handle (`EeSparseArray`) and its members are inline forwarders over
//! this module's header, rust/base/sparse.h, which names nothing else (the AI's areas, path sub sectors and the
//! explore goal hold their tiles in one; the AI's A* searches, ee_sim::astar, re-export it).

#![deny(unsafe_op_in_unsafe_fn)]

pub mod set;

use set::{PointList, SparseArray};
use std::ffi::c_void;

/// A tile (`U2DPoint<long>`).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EePoint {
    pub x: i32,
    pub y: i32,
}

/// One `U2DSparseArrayPointContainer`'s points (opaque to C++), with the scratch list its point lists come back in.
#[derive(Clone, Default)]
pub struct EeSparseArray {
    pub set: SparseArray,
    scratch: Vec<EePoint>,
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

/// `Insert(point)`.
///
/// # Safety
/// `s` a live set.
pub unsafe fn ee_sparse_insert(s: *mut EeSparseArray, x: i32, y: i32) {
    // SAFETY: the caller's contract
    unsafe { &mut *s }.set.insert(EePoint { x, y });
}

/// `Remove(point)`.
///
/// # Safety
/// `s` a live set.
pub unsafe fn ee_sparse_remove(s: *mut EeSparseArray, x: i32, y: i32) -> bool {
    // SAFETY: the caller's contract
    unsafe { &mut *s }.set.remove(EePoint { x, y })
}

/// `BuildPointList(step)` (`extremes` false) or `GetOnlyExtremeEdgePoints` (true): the list in the set's scratch,
/// its length in `count`.
///
/// # Safety
/// `s` a live set, `count` valid; the pointer lives until the next call on `s`.
pub unsafe fn ee_sparse_points(s: *mut EeSparseArray, extremes: bool, step: i32, count: *mut usize) -> *const EePoint {
    // SAFETY: the caller's contract
    unsafe {
        let s = &mut *s;
        let list = if extremes { PointList::Extremes } else { PointList::All(step) };
        s.set.points(list, &mut s.scratch);
        *count = s.scratch.len();
        s.scratch.as_ptr()
    }
}

/// `GetClosestPoint(point)`.
///
/// # Safety
/// `s` a live set.
pub unsafe fn ee_sparse_closest_point(s: *const EeSparseArray, x: i32, y: i32) -> EePoint {
    // SAFETY: the caller's contract
    unsafe { &*s }.set.closest_point(EePoint { x, y })
}

/// `GetRandomPoint(random)`: `generate(random)` is the caller's `URandom::Generate()`, called in the C++'s order.
///
/// # Safety
/// `s` a live set; `generate` must not reach `s`.
pub unsafe fn ee_sparse_random_point(
    s: *const EeSparseArray,
    generate: extern "C" fn(*mut c_void) -> f32,
    random: *mut c_void,
) -> EePoint {
    // SAFETY: the caller's contract
    let set = &unsafe { &*s }.set;
    set.random_point(&mut || generate(random))
}
