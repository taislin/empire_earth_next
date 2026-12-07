//! The platform layer's window (include/platform/PlatWindow.h) on SDL3, and the C exports: the thin layer of SDL calls
//! over `plat_ui`, which holds the pure-Rust logic and unit tests. SDL is built statically from source (`sdl3-src`):
//! the imports in `ffi` are hand-written and checked against SDL's headers (their layouts by the golden table of
//! `plat_ui::event`).
//!
//! # FFI containment and invariants
//! - `ffi` holds all `extern "C"` SDL3 declarations and is private to `plat_sdl`.
//! - `exports` contains the thin SDL3 wrappers (`PlatWindow*`, `PlatMouse*`, `PlatCursor*`, `PlatClipboard*`,
//!   `PlatTextInput*`). All callers are in Rust.
//! - All SDL3 calls occur on the main UI thread after `PlatWindowSystemStart` and before `PlatWindowSystemStop`.
//! - The `extern "C"` blocks and the exports exist only outside `cargo test`: a test binary of this crate must not link
//!   SDL.

#![allow(non_snake_case, clippy::missing_safety_doc)]
#![cfg_attr(test, allow(dead_code, unused_imports))]

#[cfg(not(test))]
pub mod exports;
#[cfg(not(test))]
mod ffi;
