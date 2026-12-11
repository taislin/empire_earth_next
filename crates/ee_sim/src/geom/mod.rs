//! Model-triangle hit tests and physical model walks (`GEPhysicalModel.cpp`), moved out of `ee_render::ge` so
//! simulation combat/collision math does not depend on the renderer.
//!
//! Deterministic simulation math (RUST_PLAN 2.1): every `f32` operation, comparison, and loop order matches the
//! original C++ bit-for-bit.

#![allow(clippy::manual_range_contains, clippy::assign_op_pattern)]

pub mod collision;
#[cfg(test)]
mod collision_tests;
#[cfg(test)]
mod golden_physical;
pub mod model_handle;
pub mod physical;
pub mod physical_walk;
