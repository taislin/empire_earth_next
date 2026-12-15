//! The UI manager's lobby setters and background-table reads answered in Rust (LLE/UI round 12): `EEUserInterface.cpp`'s
//! one-statement shims over `gWorld.GetLobbyOptions()` (its record, `EeAppOptionsFields`, and its slots' records) and
//! over a `UIBackgroundTable` (its only base is its record, `EeUiBgTableFields`). The logic over
//! [`Cpp`](crate::screens::game_cpp::Cpp) is unchanged.

// (`c_ulong` is `u32` on Windows and `u64` on LP64: the casts between it and the calls' numbers stay)
#![allow(clippy::unnecessary_cast)]

use ee_data::world_constants::EEWorldConstant;
use ee_sim::app::options_fields::EeAppOptionsPlayerFields;

use crate::gamecpp::global_objects::with_lobby_options;

/// The lobby numbers slots from zero. Keep the exclusive access inside a
/// scalar field update, and reject out-of-range ids before indexing.
fn edit_slot(i: u32, edit: impl FnOnce(&mut EeAppOptionsPlayerFields)) {
    let Some(player) = i.checked_add(1).and_then(|id| i32::try_from(id).ok()) else { return };
    with_lobby_options(|options| {
        if let Some(slot) = options.player_mut(player) {
            edit(slot);
        }
    });
}

pub(crate) fn lobby_set_map_size(v: u32) {
    with_lobby_options(|options| options.fields_mut().mMapSize = v);
}
pub(crate) fn lobby_set_load_type(v: u32) {
    with_lobby_options(|options| options.fields_mut().mLoadType = v);
}
/// `mEpochStart = kTechEpochPrehistoric`.
pub(crate) fn lobby_set_epoch_prehistoric() {
    with_lobby_options(|options| options.fields_mut().mEpochStart = 0);
}
pub(crate) fn lobby_set_variant(v: u32) {
    with_lobby_options(|options| options.fields_mut().mVariant = v);
}
pub(crate) fn lobby_player_set_type(i: u32, v: u32) {
    edit_slot(i, |slot| slot.mType = v);
}
pub(crate) fn lobby_player_set_slot(i: u32, v: u32) {
    edit_slot(i, |slot| slot.mSlot = v);
}
pub(crate) fn lobby_player_set_color(i: u32, v: u32) {
    edit_slot(i, |slot| slot.mColor = v);
}
pub(crate) fn lobby_player_set_citizens(i: u32, v: u32) {
    edit_slot(i, |slot| slot.mStartingCitizens = v);
}
pub(crate) fn lobby_player_set_local(i: u32, v: bool) {
    edit_slot(i, |slot| slot.mIsLocal = v);
}
pub(crate) fn lobby_player_set_ready(i: u32, v: bool) {
    edit_slot(i, |slot| slot.mIsReady = v);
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
