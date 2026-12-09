//! The world's objects as Rust reads them in place ("Rust layout, C++ allocation"; docs/progress/world-views.md).
//!
//! The records the C++ classes derive from are defined here ([`unit_fields`], [`unit_class_fields`],
//! [`stats_fields`], [`player_fields`], [`map_fields`]; ee_sim::units re-exports them at their old paths). [`view`]
//! holds the typed read-only views over them (`UnitView`, `ClassView`, `StatsView`, `PlayerView`, `MapView`,
//! `TileView`, `WorldView`), each bound to a [`WorldRead`] token. [`check`] is the TEST ONLY VWCK digest the C++
//! compares with its own every tick.

pub mod check;
/// The C++ classes the game core's records point to (opaque).
pub mod cxx;
/// cbindgen:ignore
pub mod effects;
/// cbindgen:ignore
pub mod game_hooks;
pub mod goal;
pub mod group;
pub mod heads;
pub mod map;
pub mod map_fields;
pub mod player;
pub mod player_fields;
pub mod state;
pub mod stats_fields;
pub mod tech_view;
pub mod unit;
pub mod unit_arrays;
pub mod unit_class;
pub mod unit_class_fields;
pub mod unit_class_upgrade;
pub mod unit_fields;
pub mod view;
#[cfg(test)]
pub(crate) mod view_tests;

pub use goal::{Goal, GoalKind, Goals};
pub use group::{Group, GroupKind, Groups};
pub use map::{Map, MapRenderSlot, Tile};
pub use player::{ComputerPlayer, Player};
pub use state::World;
pub use tech_view::{NodeView, TechTreeView};
pub use unit::{Unit, UnitEntry, UnitLife, UnitPhysicalModel, Units};
pub use unit_class::{UnitClass, UnitClassTable};
pub use unit_class_upgrade::UnitClassUpgrade;
pub use view::{
    ClassView, GroupView, MapView, PlayerView, Record, StatsView, TileView, UnitView, WorldRead, WorldView,
};

/// A C++ read of the world through Rust views begins on this thread (counted per thread in debug builds,
/// `view::read_depth`).
pub fn ee_world_read_begin() {
    std::mem::forget(
        // SAFETY: the C++ caller holds the world until its `ee_world_read_end` (the contract of the pair)
        WorldRead::begin(),
    );
}

/// The read `ee_world_read_begin` opened ends.
pub fn ee_world_read_end() {
    WorldRead::end_forgotten();
}
