//! The simulation: the units, combat, path finding, formations, the random maps, the tech tree, the scenarios, the
//! computer players, the game messages and the simulation parts of the app.

// `c_long`/`c_ulong` are `i32`/`u32` on Windows and `i64`/`u64` on Linux and macOS: a cast or `from` that one data
// model needs is to the same type on the other. The Windows gate keeps both lints; off Windows they would flag
// only those.
#![cfg_attr(not(windows), allow(clippy::unnecessary_cast, clippy::useless_conversion))]

/// The crate ee_ai before the restructure.
pub mod ai;
pub mod app;
/// Generational slot-map arena for simulation objects (Phase 3 object model).
pub mod arena;
/// The crate ee_astar before the restructure.
pub mod astar;
/// The crate ee_combat before the restructure.
pub mod combat;
/// The computer player and its economy: the AI Thread's port, lane B.
pub mod cp;
/// The crate ee_formations before the restructure.
pub mod formations;
/// The game's named constants (effect kinds, table indices, improvements, save tags, resources, storms, AI kinds, terrain types, calamities) for the C++ headers.
pub mod game_ids;
/// Model-triangle hit tests and physical model walks (moved out of ee_render::ge, R4.2).
pub mod geom;
/// The game's functions the simulation calls: a table ee_game registers at startup.
pub mod host;
/// Typed simulation object identifiers (Phase 3 object model).
pub mod ids;
/// The game network message type ids for the C++ headers.
pub mod message_ids;
/// The crate ee_netmsg before the restructure.
pub mod netmsg;
/// Orders the simulation may rely on: only what std documents (MODERNIZATION_PLAN G14).
pub mod order;
/// The records C++ classes derive from or embed (include/rust/sim/records.h, declaring no function).
pub mod records;
/// The crate ee_rmap before the restructure.
pub mod rmap;
/// The random map's named constants (script tokens, object kinds, map characteristics) for the C++ headers.
pub mod rmap_ids;
/// The save versions' predicates (EESaveHas*), under their C++ names.
pub mod save_versions;
// G14 (docs/MODERNIZATION_PLAN.md, clippy.toml): the units and scenario modules are being rewritten by the port
// lanes; their uses (units/boarding.rs `sort_unstable` of ids, units/step.rs `partial_cmp`, scenario/lists.rs
// `binary_search_by_key` on unique ids) move to crate::order when those lanes are done
/// The crate ee_scenario before the restructure.
#[allow(clippy::disallowed_methods, clippy::disallowed_types)]
pub mod scenario;
/// The crate ee_tech before the restructure.
pub mod tech;
/// The civilization power ids and the calamity capture event ids for the C++ headers.
pub mod tech_consts;
/// The tech tree's named ids (epochs, techs, prerequisite bits) for the C++ headers.
pub mod tech_tree_ids;
/// The map's terrain: the height field, its queries, edits and codec (moved out of ee_render, R0).
pub mod terrain;
/// The units' named constants (unit types, categories, families, class flags, action and trigger ids) for the C++ headers.
pub mod unit_ids;
// G14: as scenario's
/// The crate ee_units before the restructure.
#[allow(clippy::disallowed_methods, clippy::disallowed_types)]
pub mod units;
/// An owned `UWideString` value: the text a sim record keeps.
pub mod wide_text;
/// The world's objects as Rust reads them in place: the records, the layout, the views (the world views' lane).
pub mod world;

pub use world::World;
