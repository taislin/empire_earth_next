//! The UI thread's world reads answered in Rust (LLE/UI round 12): `EEUserInterface.cpp`'s one-statement shims over
//! `gWorld` (its records: the players, the local player's selected group, the units, the lag status, the options)
//! and the exports that take one of them. Each is the shim's statement; the logic over
//! [`Cpp`](crate::screens::game_cpp::Cpp) is unchanged.

use core::ffi::c_void;

use ee_sim::units::group_obj::EeUnitsGroup;

use crate::gamecpp::records;
use crate::screens::es_direct;
use crate::screens::uit_direct::{rec, Rec};

/// `gWorld.GetCurrentPlayer()`.
pub(crate) fn mg_current_player() -> usize {
    es_direct::current_player()
}
/// `gWorld.GetCurrentPlayer()->mSelectedGroup`'s group record.
fn selected_group() -> *mut EeUnitsGroup {
    let group = crate::gamecpp::message::selected_group(es_direct::current_player() as _) as usize;
    rec::<EeUnitsGroup>(group, Rec::SelectedGroup)
}
pub(crate) fn selected_count() -> u32 {
    // SAFETY: the local player's live selected group
    ee_sim::units::group_host::ee_units_group_len(selected_group()) as u32
}
pub(crate) fn mf_selected_count() -> i64 {
    selected_count() as i64
}
/// The selected group's unit `i` (its `EEComplexUnit*`).
pub(crate) fn sbt_unit(i: i64) -> usize {
    // SAFETY: as selected_count
    ee_sim::units::group_host::ee_units_group_unit(selected_group(), i as i32) as usize
}
pub(crate) fn selected_first_unit() -> usize {
    sbt_unit(0)
}
pub(crate) fn mg_world_unit(id: u32) -> usize {
    es_direct::world_unit(id as u64)
}
/// `gWorld.mPlayers[player] == NULL || gWorld.mPlayers[player] == gWorld.GetCurrentPlayer()`.
pub(crate) fn uh_player_skipped(player: i32) -> bool {
    let p = records::g_player(player as usize);
    p == 0 || p == es_direct::current_player()
}
pub(crate) fn player_refresh_town_groups(player: u32) {
    // SAFETY: the world's live player
    {
        ee_sim::units::player_kind::ee_units_player_refresh_town_groups(
            records::g_player(player as usize) as *mut c_void
        )
    }
}
/// `gWorld.mUnitImprovementsAllowed == true`.
pub(crate) fn upx_allowed(_call: usize, _a: i64, _b: i64) -> i64 {
    records::world(records::g_world()).mUnitImprovementsAllowed as i64
}
pub(crate) fn mf_lag_status() -> i64 {
    records::world(records::g_world()).mLagStatus as i64
}
/// `ee_gamecpp_options_set_defaults(&gWorld.mLobbyOptions)`.
pub(crate) fn ug_options_defaults() {
    crate::gamecpp::options::ee_gamecpp_options_set_defaults(records::lobby_options_ptr() as *mut c_void)
}
/// `ee_gamecpp_options_can_buy_civilization(&gWorld.mGameOptions)`.
pub(crate) fn ug_can_buy_civ() -> bool {
    crate::gamecpp::options::ee_gamecpp_options_can_buy_civilization(
        records::world_options_ptr(records::g_world()) as *mut c_void
    )
}
/// `ee_units_group_len((EEGroup*)group)` (an `EEGroup`'s only base is its record).
pub(crate) fn group_count(group: usize) -> u32 {
    // SAFETY: a live group
    ee_sim::units::group_host::ee_units_group_len(group as *mut EeUnitsGroup) as u32
}
/// The group's first unit (its `EEComplexUnit*`).
pub(crate) fn group_first_unit(group: usize) -> usize {
    // SAFETY: a live group
    ee_sim::units::group_host::ee_units_group_unit(group as *mut EeUnitsGroup, 0) as usize
}
