//! The UI manager's lobby setters and background-table reads answered in Rust (LLE/UI round 12): `EEUserInterface.cpp`'s
//! one-statement shims over `gWorld.GetLobbyOptions()` (its record, `EeAppOptionsFields`, and its slots' records) and
//! over a `UIBackgroundTable` (its only base is its record, `EeUiBgTableFields`). The logic over
//! [`Cpp`](crate::screens::game_cpp::Cpp) is unchanged.

// (`c_ulong` is `u32` on Windows and `u64` on LP64: the casts between it and the calls' numbers stay)
#![allow(clippy::unnecessary_cast)]

use ee_data::world_constants::EEWorldConstant;
use ee_sim::app::options_fields::EeAppOptionsPlayerFields;
use ee_ui::bgtableobj::EeUiBgTableFields;

use crate::gamecpp::{global_objects, records};

/// `gWorld.GetLobbyOptions().mPlayers[slot]`'s record (the slot's first base).
fn slot<'a>(i: u32) -> &'a mut EeAppOptionsPlayerFields {
    // SAFETY: the world's options live for the process; a slot index below sixteen (the callers')
    unsafe { &mut *(global_objects::opt_slot(records::lobby_options_ptr(), i) as *mut EeAppOptionsPlayerFields) }
}

pub(crate) fn lobby_set_map_size(v: u32) {
    records::lobby_options().mMapSize = v as _;
}
pub(crate) fn lobby_set_load_type(v: u32) {
    records::lobby_options().mLoadType = v as _;
}
/// `mEpochStart = kTechEpochPrehistoric`.
pub(crate) fn lobby_set_epoch_prehistoric() {
    records::lobby_options().mEpochStart = 0;
}
pub(crate) fn lobby_set_variant(v: u32) {
    records::lobby_options().mVariant = v as _;
}
pub(crate) fn lobby_player_set_type(i: u32, v: u32) {
    slot(i).mType = v as u32;
}
pub(crate) fn lobby_player_set_slot(i: u32, v: u32) {
    slot(i).mSlot = v as u32;
}
pub(crate) fn lobby_player_set_color(i: u32, v: u32) {
    slot(i).mColor = v as u32;
}
pub(crate) fn lobby_player_set_citizens(i: u32, v: u32) {
    slot(i).mStartingCitizens = v as u32;
}
pub(crate) fn lobby_player_set_local(i: u32, v: bool) {
    slot(i).mIsLocal = v;
}
pub(crate) fn lobby_player_set_ready(i: u32, v: bool) {
    slot(i).mIsReady = v;
}

// ---- a background table's reads

fn table<'a>(t: usize) -> &'a EeUiBgTableFields {
    // SAFETY: a live UIBackgroundTable (the callers'), whose record is its only base
    unsafe { &*(t as *const EeUiBgTableFields) }
}
pub(crate) fn bt_type(t: usize) -> u32 {
    table(t).mBackgroundType as u32
}
pub(crate) fn bt_form_id(t: usize) -> u32 {
    table(t).mFormID as u32
}
pub(crate) fn bt_attribute1(t: usize) -> bool {
    table(t).mAttribute1
}
pub(crate) fn bt_attribute2(t: usize) -> bool {
    table(t).mAttribute2
}
pub(crate) fn bt_attribute3(t: usize) -> bool {
    table(t).mAttribute3
}

// ---- the world table (`gWorldTable.GetLongValue(constant)`)

/// `gWorldTable.GetLongValue(constant)`.
pub(crate) fn world_long(constant: u32) -> i64 {
    ee_data::tables::ee_data_world_entry(constant).mLongValue as i64
}
pub(crate) fn sbt_world_long(constant: i64) -> i64 {
    world_long(constant as u32)
}
pub(crate) fn upx_refusal_interval(_call: usize, _a: i64, _b: i64) -> i64 {
    world_long(EEWorldConstant::kWorldRefusalMessageInterval as u32)
}
pub(crate) fn pt_points_max() -> i64 {
    world_long(EEWorldConstant::kWorldUnitImprovementPointsMax as u32)
}
pub(crate) fn group_conversions_max() -> i32 {
    world_long(EEWorldConstant::kWorldConversionsStatisticMax as u32) as i32
}
