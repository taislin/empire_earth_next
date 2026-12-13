//! The computer player and its economy (the AI Thread's port, lane B): what of `EEComputerPlayer`, its placement,
//! resource centres, towns, herds and the influence table moved into Rust whole.
//!
//! - `fields`: `EEComputerPlayer`'s plain members as the record the class derives from ([`fields::EeCpFields`]);
//! - `objects`: its pointer members and engine, the record after it ([`objects::EeCpObjects`]);
//! - `influence`: `EEInfluenceTable` whole (the regions' influence by player, the enemies' sums);
//! - `init`: `Init`'s tuning values from the behaviour table;
//! - `save`: the class's `Load` and `Save` (one field order for both);
//! - `player`: the per-difficulty scales, their setters, `ScaleCost`, `SetNextAttackTime`, `RestoreManagers`' fields;
//! - `timers`: the experiments' timers (Rust's) and the resource state's save blocks;
//! - `file`: the saved game's primitives as these loads and saves use them;
//! - `placement`: `EECPPlacement` whole (the site searches, `CanBuildAt`, the "unit near" tests, the epoch's classes,
//!   the verbs' `EECPNextPlaceSearch`); `resource_center`: `EECPResourceCenter`'s bodies; `place_host`: the world
//!   both ask ([`place_host::PlaceHost`]); `place_game`: its game host and their C ABI;
//! - `events`: `EEComputerPlayer`'s own bodies (the population cap, the centres' grouping, the favourite types,
//!   the civilization's pick, the retired units, the pending epoch, `AvoidsEnemies`) over [`events::PlayerHost`];
//! - `legacy_load`: the readers that step over a retail file's deleted C++ manager blocks (`EECPLegacyLoad.cpp`);
//! - `herd`: `EEHerd` whole (its members as the record the class derives from, its lists, every body) over
//!   [`herd::HerdHost`]; `herd_game`: its game host and C ABI;
//! - `town`: `EETown`'s bodies (its counters as the record the class derives from) over [`town::TownHost`];
//!   `town_game`: its game host and C ABI;
//! - `lists`: the computer player's lists (the resource centres whole, with their forwarders' PLCE records, the
//!   favourite types' history, the units to kill, the danger zones);
//! - `place_capture`: TEST ONLY, the PLCE and CPEV capture scopes (was EECPPlaceCapture.cpp);
//! - `player_game`: `EEComputerPlayer`'s members in the game (the events, the tick, the start, the load and save's
//!   C++ parts, the favourite screener, the hero count) over `ee_cp_player_host`; `player_ops`: their rules;
//! - `ffi`: the C ABI the C++ calls (`rust/sim/cp.h`).

pub mod events;
#[cfg(test)]
mod events_tests;
pub mod ffi;
pub mod fields;
pub mod file;
pub mod herd;
pub mod herd_game;
#[cfg(test)]
mod herd_tests;
pub mod herd_world;
pub mod influence;
pub mod init;
pub mod legacy_load;
pub mod lists;
#[cfg(test)]
mod lists_tests;
pub mod objects;
pub mod place_capture;
pub mod place_game;
pub mod place_host;
pub mod place_world;
pub mod placement;
#[cfg(test)]
mod placement_tests;
pub mod player;
pub mod player_game;
/// cbindgen:ignore
pub mod player_ops;
pub mod player_world;
pub mod resource_center;
#[cfg(test)]
mod resource_center_tests;
pub mod save;
pub mod timers;
pub mod town;
pub mod town_game;
#[cfg(test)]
mod town_tests;
pub mod town_world;

/// Single shared-read boundary into the simulation's owned [`crate::World`] for `cp`.
#[cfg_attr(test, allow(dead_code))]
#[track_caller]
pub(crate) fn cp_world<R>(f: impl FnOnce(&crate::World) -> R) -> R {
    crate::world::game_hooks::with_world(f)
}

/// Simulation-thread [`crate::world::WorldRead`] helper for `cp`.
#[cfg_attr(test, allow(dead_code))]
pub(crate) fn cp_world_read<R>(f: impl FnOnce(&crate::world::WorldRead) -> R) -> R {
    crate::units::rec::with_read(f)
}

/// Towns and herds share the two runtime transition flags. Fetch the
/// runtime record once, before changing patrol or herd membership.
#[cfg(not(test))]
fn transition_flags() -> i64 {
    cp_world_read(|token| {
        let Some(runtime) = crate::world::WorldView::global(token) else { return 0 };
        let fields = runtime.fields().get();
        i64::from(fields.mLoadingSavedGame) | (i64::from(fields.mClearing) << 1)
    })
}

/// Single exclusive-write boundary into the simulation's owned [`crate::World`] for `cp`.
#[cfg_attr(test, allow(dead_code))]
#[track_caller]
pub(crate) fn cp_world_mut<R>(f: impl FnOnce(&mut crate::World) -> R) -> R {
    crate::world::game_hooks::with_world_mut(f)
}

/// Resolves a transitional unit handle to a typed [`crate::ids::UnitId`] inside an existing [`crate::World`] borrow.
#[cfg_attr(test, allow(dead_code))]
#[inline]
pub(crate) fn unit_id_in(w: &crate::World, handle: u64) -> Option<crate::ids::UnitId> {
    w.units().id_of_handle(handle)
}

/// A host argument is a handle. Across a callback retain the generational
/// key instead, so a replacement at the same address cannot be mistaken for it.
enum UnitKey {
    Handle(u64),
    Id(crate::ids::UnitId),
}

impl From<u64> for UnitKey {
    fn from(handle: u64) -> Self {
        Self::Handle(handle)
    }
}

impl From<crate::ids::UnitId> for UnitKey {
    fn from(id: crate::ids::UnitId) -> Self {
        Self::Id(id)
    }
}

/// Read a unit and its links together. Only owned facts may cross this
/// boundary. Run script, placement and goal callbacks after the read ends.
fn read_unit<R>(
    key: impl Into<UnitKey>,
    read: impl FnOnce(&crate::World, crate::world::UnitView<'_>) -> R,
) -> Option<R> {
    let key = key.into();
    cp_world(|w| {
        let u = match key {
            UnitKey::Handle(h) => crate::world::UnitView::from_world_handle(w, h),
            UnitKey::Id(id) => crate::world::UnitView::from_world_id(w, id),
        }?;
        Some(read(w, u))
    })
}

/// Shared-read helper for a live player handle inside `cp`.
#[cfg_attr(test, allow(dead_code))]
pub(crate) fn cp_player_view<'t>(t: &'t crate::world::WorldRead, handle: u64) -> Option<crate::world::PlayerView<'t>> {
    crate::units::rec::player_view(t, handle)
}

/// Shared-read helper for a live unit-class handle inside `cp`.
#[cfg_attr(test, allow(dead_code))]
pub(crate) fn cp_class_view<'t>(t: &'t crate::world::WorldRead, handle: u64) -> Option<crate::world::ClassView<'t>> {
    crate::units::rec::class_view(t, handle)
}
