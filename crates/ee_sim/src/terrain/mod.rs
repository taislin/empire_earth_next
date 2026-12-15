//! The map's terrain (`GETerrainMesh`'s data and the queries and edits the simulation makes on it), moved out of the
//! renderer (R0 of docs/progress/renderer-simplification-plan.md): the height field the map owns (`field.rs`), its
//! queries (`view.rs`: heights, normals, closest tiles, line hits), its edits, fog-of-war counts and file codec
//! (`mesh.rs`), and the map's raise, smooth and line picks (`raise.rs`).
//!
//! The simulation calls this math everywhere (unit positions, the random map, the editor), so it is deterministic
//! code under RUST_PLAN 2.1: `f32` operations in the C++'s order, no fused multiply-add, `lrintf` for
//! `UMFloatToLong`. The tests compare with golden values from the real C++.
// the C++'s shapes are kept on purpose: its comparisons, its operand order, its index loops
#![allow(
    clippy::excessive_precision,
    clippy::neg_cmp_op_on_partial_ord,
    clippy::manual_range_contains,
    clippy::assign_op_pattern,
    clippy::needless_range_loop
)]

pub mod field;
#[cfg(test)]
mod golden;
#[cfg(test)]
mod golden_mesh;
#[cfg(test)]
mod golden_view;
pub mod ground;
pub mod mesh;
pub mod raise;
pub mod view;

pub use field::{ColorSetId, ColourFractal, MapEdge, TerrainField};
pub use mesh::GeTmTile;
pub use view::{GeTerrainView, GeTmPoint, GeTmRow};
