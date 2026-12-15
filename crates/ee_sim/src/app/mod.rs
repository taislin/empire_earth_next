//! The simulation parts of the app and world lane (from ee_app): the map, the storms, the cheats, the end-of-game
//! statistics (`EEWorld::RecordStatistics`), the world's active unit lists, the teams, the edict vote, the simulation
//! capture's writer, its records' helpers and its PLST record (TEST ONLY).

pub mod active;
pub mod active_ffi;
#[cfg(test)]
mod active_tests;
pub mod capture;
pub mod capture_record;
pub mod cheats;
#[cfg(test)]
mod cheats_tests;
pub mod ghosts;
pub mod map;
#[cfg(test)]
mod map_tests;
pub mod minimap;
pub mod minimap_state;
#[cfg(test)]
mod minimap_tests;
pub mod options_fields;
pub mod player_capture;
pub mod sight_capture;
pub mod statistics;
#[cfg(test)]
mod statistics_tests;
pub mod storm;
#[cfg(test)]
mod storm_tests;
pub mod team_save;
pub mod teams;
pub mod teams_ffi;
#[cfg(test)]
mod teams_tests;
pub mod unit_sets;
pub mod voting;
