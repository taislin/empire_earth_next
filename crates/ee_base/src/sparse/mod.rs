//! Sparse tile sets used by AI areas, path sub-sectors and exploration goals.
//! The owning record exposes its set through ordinary Rust borrows.

pub mod set;

use set::SparseArray;

/// A tile (`U2DPoint<long>`).
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EePoint {
    pub x: i32,
    pub y: i32,
}

/// One `U2DSparseArrayPointContainer`'s points.
#[derive(Clone, Default)]
pub struct EeSparseArray {
    pub set: SparseArray,
}
