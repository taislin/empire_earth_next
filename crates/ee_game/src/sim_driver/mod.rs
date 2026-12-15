//! EE-SIM's driver (TEST ONLY; docs/progress/app-core.md): the headless simulation's command line, its menus and
//! lobby driven as the harness drives them, the run on the physics thread's after-tick, the samples and the end of
//! the run, the JSON report, and `--games`' several games in one process. The host ([`host`], [`sim_ops`]): the
//! UI's controls, the world lock, the sweeps of the simulation capture, the checksum line's and the state dump's
//! reads, the platform switches and the C library's streams (the C++ left: EETestFixture.cpp's `ee_simcpp_sim`).
//!
//! - [`options`]: the options and their parsing (the C library's `atol`, `atof`, `strtoul`).
//! - [`report`]: the samples and the report's text.
//! - [`lobby`]: the lobby's choices and a combo's line by name.
//! - [`digest`]: the editor gate's world digest (the map, the mesh, the units) over the world views.
//! - [`driver`]: the driver: its state, the after-tick, the menus, a game, the batch.
//! - [`editor`]: the scenario editor script's runner and language (--editor-script).
//! - [`sed_steps`], [`sed_digest`], [`sed_host`]: the editor script's steps and digests over the editor's C++ objects
//!   (EETestFixture.cpp the C++ host).
//! - [`combat_sweep`]: the combat formulas' capture sweep over the world views (TEST ONLY).
//! - [`sim_host`], [`sim_ops`]: the host's reads and drives and the capture's sweeps (sim_ops.rs answers most itself).
//! - [`ffi`]: EE-SIM's entry and C ABI.

pub mod combat_sweep;
pub mod digest;
pub mod driver;
pub mod dump;
pub mod editor;
pub mod fault;
pub mod ffi;
pub mod finite;
pub mod host;
pub mod lobby;
pub mod options;
pub mod report;
pub mod sed_digest;
pub mod sed_host;
pub mod sed_run;
pub mod sed_steps;
pub mod sim_host;
pub mod sim_ops;
/// cbindgen:ignore
pub mod stdio;

#[cfg(test)]
mod tests;
