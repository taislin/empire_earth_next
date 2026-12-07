//! The Graphics Engine (`src/Low-Level Engine/Graphics Engine`, docs/RUST_PLAN.md R4.3), moving to Rust leaf by leaf
//! behind its C++ classes. So far: the math and geometry (`GE2DPoint`, `GE3DPoint`, `GEVector`, `GE3DLine`,
//! `GE3DPlane`, `GETransformation`, `GEOrientation`, `GEQuaternion`, `GEBoundingBox`, `GERectangle`), the
//! engine's table trigonometry (`UMath.cpp`), `GEPhysicalModel`'s per-triangle tests, and `GEModel`'s geometry (`model_geom.rs`) and the model it
//! stores (`model_store.rs`, decoded from a glTF by `ee_openformats`; the `.cem` reader and writer were retired under
//! D9), the pixel formats and a frame's store into a surface (`pixel.rs`), `GETexture`'s surface planning and
//! `GETextureSet`'s grid (`texture.rs`), and the texture and model managers' decisions, names and texture pack
//! (`managers.rs`) and the two managers, `GETexture`, `GEModel`, `GEBitmap` and `GEFontBitmap` whole (`manobj.rs`,
//! `texobj.rs`, `texobj_tex.rs`, `modobj.rs`, `bmpobj.rs`, `fbobj.rs`) and `GETerrainMesh`'s drawing half (`tmobj.rs`,
//! `terrain_water.rs`; its terrain, the heights, tiles, queries, edits and codec the simulation uses, is
//! `ee_sim::terrain` since R0), `GEViewport`'s matrices, planes and
//! frustum (`viewport.rs`), `UpdateVisibleTerrain` as a plan the
//! C++ fills its lists from (`terrain_visible.rs`), `GEPhysicalModel`'s viewport test and its walks over the C++ models
//! (`physical_walk.rs`), `GEBitmap`'s and
//! `GERhombus`'s corners and stretched coordinates (`bitmap.rs`), and the text: `GEText`'s extent and `GEFontBitmap`'s
//! cell layout, alpha pass and draw plan (`font.rs`).
//!
//! The simulation calls this math everywhere (unit positions, distances, orientations, bounding boxes), so it is
//! deterministic code under RUST_PLAN 2.1: `f32` operations in the C++'s order, no fused multiply-add, `lrintf`
//! (`um::lrintf`) for `UMFloatToLong`, std's `sqrt` (exact, like the C++'s) and no `libm` crate. The tests compare
//! every function with golden values from the real C++ (`golden.rs`).
// the C++'s shapes are kept on purpose: its comparisons, its operand order, its index loops
#![allow(
    clippy::approx_constant,
    clippy::excessive_precision,
    clippy::neg_cmp_op_on_partial_ord,
    clippy::manual_range_contains,
    clippy::assign_op_pattern,
    clippy::needless_range_loop
)]

pub mod bitmap;
pub mod bmpobj;
pub mod cppobj;
pub mod fbobj;
pub mod font;
pub mod font_ffi;
pub mod game_hosts;
#[cfg(test)]
mod golden;
#[cfg(test)]
mod golden_font;
#[cfg(test)]
mod golden_model_geom;
#[cfg(test)]
mod golden_physical;
#[cfg(test)]
mod golden_physical_walk;
#[cfg(test)]
mod golden_visible;
pub mod light;
pub mod list2d;
pub mod manager_ffi;
/// cbindgen:ignore
pub mod managers;
pub mod manobj;
pub mod model_ffi;
pub mod model_geom;
pub mod model_store;
pub mod modobj;
/// cbindgen:ignore
pub mod physical;
pub mod physical_walk;
/// cbindgen:ignore
pub mod pixel;
pub mod prim;
pub mod rastobj;
pub mod smallobj;
/// `GEInitialize` and `GEShutdown`: the engine's start-up over one-statement C++ shims.
pub mod startup;
pub mod surface_px;
pub mod terrain_visible;
/// cbindgen:ignore
pub mod terrain_volume;
pub mod terrain_water;
pub mod texobj;
pub mod texobj_tex;
pub mod texset;
/// cbindgen:ignore
pub mod texture;
pub mod texture_ffi;
pub mod tmobj;
// the value types' modules (lle/GERust.h's C ABI), under their old paths
pub use crate::geval::{io, values, vertarr, viewport};
