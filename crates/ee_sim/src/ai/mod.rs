//! The computer player's leaves (docs/RUST_PLAN.md R5a.8): what of the AI host cannot change how an AI plays.
//!
//! - `next_save`: the next engine's state block of a saved game ("EENS");
//! - `units_save`: the per-unit Lua interface's block ("EENU");
//! - `json`, `manifest`: the AI manifest (`Data/ai/ais.json`) and its checks;
//! - `seat`: the lobby's choices, a choice by name, the resolve of random at the game's start;
//! - `names`: the next engine's name tables (result codes and reasons, events, resources, classes and techs);
//! - `lua_value`: the Lua runtime's value tree (`EECPLuaValue`): the key order, equality, text, the memory's bytes,
//!   the seed and SplitMix64;
//! - `units_lua`: the per-unit bindings' Lua helpers (argument readers, result pushers, the units filter);
//! - `lua_host`: the Lua runtime's state (`EECPLuaState`'s body) over Lua 5.5 (mlua-sys, vendored);
//! - `lua_sort`: `table.sort` with a fixed pivot choice;
//! - `binding_trace` (TEST ONLY): the trace of the bindings' calls, the port's golden;
//! - `units_state`: the per-unit interface's state (`EECPUnitsState`): the held set, the events, the enemy memory,
//!   the danger layers and the route;
//! - `units_bind` (the game only): its hooks and the `ai.*` bindings over the world views and one C++ host;
//! - `next_state`, `next_value`, `next_game` (the game only): the next engine (EECPNext*.cpp before): its per-player
//!   record, the view and its table, the tick, the army's memory, the gather safety, the strategy step, the save;
//! - `ffi`: the C ABI the C++ (`EECPNextLua.cpp`, `EECPNextUnits.cpp`, `EECPEngine.cpp`, `EECPNext.cpp`) calls.
//!
//! The C++ keeps its objects (the states, the manifest's entries) and hands plain values over. `golden` checks every
//! piece against what the unmodified C++ gave (a scratch driver over the original functions).

pub mod binding_trace;
pub mod chat;
mod inputs;
pub use inputs::{Inputs, LuaModules};
pub mod json;
pub mod llm;
// Lua's C API, declared by lua.h: not in the headers
/// cbindgen:ignore
pub mod lua_api;
pub mod lua_host;
mod lua_sort;
pub mod lua_value;
pub mod manifest;
pub mod military;
pub mod names;
pub mod names_db;
pub mod next_game;
pub mod next_save;
mod next_scan;
pub mod next_state;
mod next_sync;
pub use next_sync::checksum;
pub mod next_value;
pub mod offer;
pub mod personality;
mod reflex_times;
pub mod resign;
pub mod seat;
pub mod switches;
pub mod trace_line;
mod units_area;
pub mod units_bind;
pub mod units_command;
mod units_events;
pub mod units_lua;
mod units_research;
pub mod units_save;
pub mod units_state;
mod wall_scan;

#[cfg(test)]
mod golden;
#[cfg(test)]
mod golden_lua;

/// AI services owned by one simulation world. Some callers run while the world
/// is already borrowed, so these short operations use their own locks.
#[derive(Debug, Default)]
pub struct Session {
    inputs: std::sync::OnceLock<Inputs>,
    modules: std::sync::OnceLock<LuaModules>,
    switches: std::sync::OnceLock<switches::Switches>,
    pub(crate) shared: std::sync::Arc<crate::world::game_hooks::SharedWorld>,
    traces: trace_line::Traces,
    reflexes: reflex_times::ReflexTimes,
    inbox: chat::Inbox,
    names: names_db::Tables,
    llm: llm::Client,
}

impl Session {
    pub(crate) fn with_shared(shared: std::sync::Arc<crate::world::game_hooks::SharedWorld>) -> Self {
        Self {
            shared,
            inputs: Default::default(),
            modules: Default::default(),
            switches: Default::default(),
            traces: Default::default(),
            reflexes: Default::default(),
            inbox: Default::default(),
            names: Default::default(),
            llm: Default::default(),
        }
    }

    pub(crate) fn clear(&self) {
        self.inbox.clear();
        self.llm.clear();
    }
}

/// Typed handle to a live computer player (`EEComputerPlayer*` / `Player` address; 0 = null).
#[cfg_attr(test, allow(dead_code))]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct CpHandle(pub(crate) u64);

#[cfg_attr(test, allow(dead_code))]
impl CpHandle {
    /// Snapshot the publication from this installed or staged player before
    /// calling game code. No player reference or arena guard spans the callback.
    pub(super) fn read_world<R>(self, read: impl FnOnce(&crate::world::WorldRead) -> R) -> R {
        let publication = crate::world::RecordRead::scope(|records| {
            crate::world::view::WorldPublication::for_player(crate::units::rec::player_view(records, self.0))
        });
        read(&publication.read())
    }

    #[inline]
    pub fn from_ptr(p: *mut std::ffi::c_void) -> Self {
        Self(p as u64)
    }

    #[inline]
    pub(crate) fn is_null(self) -> bool {
        self.0 == 0
    }

    #[inline]
    pub(crate) fn as_ptr(self) -> *mut std::ffi::c_void {
        std::ptr::with_exposed_provenance_mut(self.0 as usize)
    }
}

impl From<*mut std::ffi::c_void> for CpHandle {
    #[inline]
    fn from(p: *mut std::ffi::c_void) -> Self {
        Self(p as u64)
    }
}

impl From<u64> for CpHandle {
    #[inline]
    fn from(h: u64) -> Self {
        Self(h)
    }
}

/// Shared-read helper for a live player handle inside `ai`.
#[cfg_attr(test, allow(dead_code))]
pub(crate) fn player_view<'t>(
    t: &'t crate::world::WorldRead,
    player: impl Into<CpHandle>,
) -> Option<crate::world::PlayerView<'t>> {
    crate::units::rec::player_view(t, player.into().0)
}

/// Shared-read helper for a live upgrade/stats handle inside `ai`.
#[cfg_attr(test, allow(dead_code))]
pub(crate) fn stats_view<'t>(t: &'t crate::world::WorldRead, handle: u64) -> Option<crate::world::StatsView<'t>> {
    crate::units::rec::stats_view(t, handle)
}

/// Resolves a transitional unit handle to a typed [`crate::ids::UnitId`] inside an existing [`crate::World`] borrow.
#[cfg_attr(test, allow(dead_code))]
#[inline]
pub(crate) fn unit_id_in(w: &crate::World, handle: u64) -> Option<crate::ids::UnitId> {
    w.units().id_of_handle(handle)
}

/// Resets a computer player's AI engine to next (`1`) and frees any prior next/units states.
#[cfg(not(test))]
pub fn reset_cp_states(cp: u64) {
    next_game::retire_scripts(CpHandle(cp), units_state::Retirement::Reset);
}
