//! The platform layer, the leaves (utilities, errors, time, threads, strings, codecs, files, input), the GE math and
//! the PNG reader and the JPEG decoder: what every other crate of the game builds on.

// `c_long`/`c_ulong` are `i32`/`u32` on Windows and `i64`/`u64` on Linux and macOS: a cast or `from` that one data
// model needs is to the same type on the other. The Windows gate keeps both lints; off Windows they would flag
// only those.
#![cfg_attr(not(windows), allow(clippy::unnecessary_cast, clippy::useless_conversion))]

/// The crate ee_codec before the restructure.
pub mod codec;
/// The crate ee_error before the restructure.
pub mod error;
/// The crate ee_fs before the restructure.
pub mod fs;
/// The crate ee_input before the restructure.
pub mod input;
/// The JPEG decoder (libjpeg 6b's, in Rust; moved from ee_won_gui).
/// cbindgen:ignore
pub mod jpeg;
/// The LLE's named constants (input codes, file origins, OS types, music transitions) for its C++ headers.
pub mod lle_enums;
pub mod math;
/// Host name, IPv4 parsing/formatting, DNS resolution, reverse lookup, and local adapter enumeration.
/// cbindgen:ignore
pub mod net_info;
/// The crate ee_panic before the restructure.
/// cbindgen:ignore
pub mod panic;
/// The crate ee_plat_core before the restructure.
/// cbindgen:ignore
pub mod plat_core;
/// The crate ee_plat_sys before the restructure.
/// cbindgen:ignore
pub mod plat_sys;
/// The crate ee_plat_ui before the restructure.
/// cbindgen:ignore
pub mod plat_ui;
/// Main-thread window management and input delivery.
/// cbindgen:ignore
pub mod plat_winit;
pub mod png;
/// The crate ee_random before the restructure.
pub mod random;
// the one-statement C++ shims' trait maker (cpp_shims!) and their recording fake
/// Where a record base sits in its C++ class, computed over the class's head (the start-up check `ee/EERecordBase.h`).
pub mod record_head;
/// The records C++ classes derive from or embed (include/rust/base/records.h, declaring no function).
pub mod records;
pub mod render_ids;
pub mod shim;
/// The sparse point set (`U2DSparseArrayPointContainer`; was ee_sim::astar's sparse.rs).
pub mod sparse;
/// The language's string ids by name (the whole table; ee/EEStringIDs.h keeps the C++'s).
/// cbindgen:ignore
pub mod string_ids;
/// The crate ee_time before the restructure.
pub mod time;
/// The crate ee_ts before the restructure.
pub mod ts;
/// The crate ee_ustring before the restructure.
pub mod ustring;
/// The crate ee_util before the restructure.
pub mod util;
/// YAML on serde-saphyr, with the game's options (docs/MODERNIZATION_PLAN.md A5).
/// cbindgen:ignore
pub mod yaml;
