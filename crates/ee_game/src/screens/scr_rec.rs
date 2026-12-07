//! EEScreens.cpp's member shims Rust answers itself (LLE/UI lane, round 4, the data records pass): the calls of
//! [`Cpp`](crate::screens::game_cpp::Cpp) marked `= scr_rec::name` in game_cpp.rs. Each was a one-statement C++
//! shim that read or wrote one member of a Rust C-layout record a C++ class derives from: the game options'
//! and their players' (`EeAppOptionsFields`, `EeAppOptionsPlayerFields`, each its class's first base), the
//! settings', the camera's, the mouse's, the units', the scenario intro manager's and the main game form's. The
//! reaches are uit_direct.rs' helpers.
//!
//! The C++ casts are kept (`long` sign-extends, `unsigned long` zero-extends); where the C++ would have crashed on
//! a NULL object, the Rust answers 0 or does nothing.

// (`c_ulong` is `u32` on Windows and `u64` on LP64: the casts between it and the calls' numbers stay)
#![allow(clippy::unnecessary_cast)]
#![cfg_attr(test, allow(dead_code))]

use ee_sim::world::unit_fields::EeUnitsUnitFields;

use crate::app::game_options::{EeAppOptionsFields, EeAppOptionsPlayerFields};
use crate::screens::form_managers::sci_fields;
use crate::screens::main_form_fields::EeScreensMainFormFields as MfF;
use crate::screens::uit_direct::{with_mouse, with_options, with_rec, with_unit};

// ---- the game options (`GOPT(o)`: the lobby's or the game's; `gWorld.mLobbyOptions`; gGameState's)

/// `GOPT(o)`'s record (its first base, at the object's start) over `f` (`default` for NULL).
fn with_opt<R>(o: usize, default: R, f: impl FnOnce(&mut EeAppOptionsFields) -> R) -> R {
    if o == 0 {
        return default;
    }
    // SAFETY: the shim's contract: a live EEGameOptions, whose plain members are its first base
    f(unsafe { &mut *(o as *mut EeAppOptionsFields) })
}

/// `gWorld.mLobbyOptions`' record over `f`.
fn with_lobby<R>(f: impl FnOnce(&mut EeAppOptionsFields) -> R) -> R {
    f(crate::gamecpp::records::lobby_options())
}

pub(crate) fn options_set_load_type(load_type: i32) {
    with_lobby(|o| o.mLoadType = load_type as u32)
}
pub(crate) fn options_set_multiplayer(multiplayer: bool) {
    with_lobby(|o| o.mIsMultiplayer = multiplayer)
}
pub(crate) fn options_set_difficulty(level: i32) {
    with_lobby(|o| o.mDifficulty = level as u32)
}
/// `gWorld.GetLobbyOptions().mIsMultiplayer = false`.
pub(crate) fn world_lobby_single() {
    with_lobby(|o| o.mIsMultiplayer = false)
}
/// `gGameState.mGameOptions.mIsMultiplayer = multiplayer` (gGameStateIsMultiplayer is its address).
pub(crate) fn sc_game_state_multiplayer(multiplayer: bool) {
    // SAFETY: the reference global's constant address of gGameState's bool member
    unsafe { *crate::gamecpp::global_objects::gGameStateIsMultiplayer.0 = multiplayer as u8 }
}

/// `(int64_t)mLoadType` and the other `unsigned long`s (zero-extended); `mEpochStart`, `mEpochEnd` are `long`s.
pub(crate) fn lo_load_type(o: usize) -> i64 {
    with_opt(o, 0, |o| o.mLoadType as i64)
}
pub(crate) fn lo_map_size(o: usize) -> i64 {
    with_opt(o, 0, |o| o.mMapSize as i64)
}
pub(crate) fn lo_resources(o: usize) -> i64 {
    with_opt(o, 0, |o| o.mResources as i64)
}
pub(crate) fn lo_epoch_start(o: usize) -> i64 {
    with_opt(o, 0, |o| o.mEpochStart as i64)
}
pub(crate) fn lo_epoch_end(o: usize) -> i64 {
    with_opt(o, 0, |o| o.mEpochEnd as i64)
}
pub(crate) fn lo_unit_limit(o: usize) -> i64 {
    with_opt(o, 0, |o| o.mUnitLimit as i64)
}
pub(crate) fn lo_wonders(o: usize) -> i64 {
    with_opt(o, 0, |o| o.mWondersForVictory as i64)
}
pub(crate) fn lo_variant(o: usize) -> i64 {
    with_opt(o, 0, |o| o.mVariant as i64)
}
pub(crate) fn lo_difficulty(o: usize) -> i64 {
    with_opt(o, 0, |o| o.mDifficulty as i64)
}
pub(crate) fn lo_speed(o: usize) -> i64 {
    with_opt(o, 0, |o| o.mGameSpeed as i64)
}
pub(crate) fn lo_multiplayer(o: usize) -> bool {
    with_opt(o, false, |o| o.mIsMultiplayer)
}
pub(crate) fn lo_record_games(o: usize) -> bool {
    with_opt(o, false, |o| o.mRecordGames)
}
pub(crate) fn lo_custom_civs(o: usize) -> bool {
    with_opt(o, false, |o| o.mAllowCustomCivs)
}
pub(crate) fn lo_reveal_map(o: usize) -> bool {
    with_opt(o, false, |o| o.mRevealMap)
}
pub(crate) fn lo_lock_teams(o: usize) -> bool {
    with_opt(o, false, |o| o.mLockTeams)
}
pub(crate) fn lo_lock_speed(o: usize) -> bool {
    with_opt(o, false, |o| o.mLockSpeed)
}
pub(crate) fn lo_cheat_codes(o: usize) -> bool {
    with_opt(o, false, |o| o.mCheatCodes)
}
pub(crate) fn lo_victory(o: usize) -> bool {
    with_opt(o, false, |o| o.mVictory)
}

/// `(uint32_t)EEGetResourceLevel(gWorld.mGameOptions.mResources)->mAmounts[index]` (0 for no level or an index
/// past the five).
pub(crate) fn pgs_level(index: u32) -> u32 {
    let level = with_options(0, |o| o.mResources as i32 as isize as usize);
    let r = ee_data::tables::ee_data_list_get(ee_data::tables::EeDataList::StartingResources, level)
        as *const ee_data::tables::EeDataStartingResourcesFields;
    if r.is_null() {
        return 0;
    }
    // SAFETY: the list's live record
    unsafe { (*r).mAmounts.get(index as usize).map_or(0, |&a| a as u32) }
}

// ---- the game options' players (`GOP(p)`)

/// `GOP(p)`'s record (its first base) over `f` (`default` for NULL).
fn with_player<R>(p: usize, default: R, f: impl FnOnce(&mut EeAppOptionsPlayerFields) -> R) -> R {
    if p == 0 {
        return default;
    }
    // SAFETY: the shim's contract: a live EEGameOptionsPlayer, whose plain members are its first base
    f(unsafe { &mut *(p as *mut EeAppOptionsPlayerFields) })
}

pub(crate) fn lp_kind(p: usize) -> u64 {
    with_player(p, 0, |p| p.mType as u64)
}
pub(crate) fn lp_loaded_type(p: usize) -> i64 {
    with_player(p, 0, |p| p.mLoadedType as i64)
}
pub(crate) fn lp_ping(p: usize) -> f32 {
    with_player(p, 0.0, |p| p.mPing)
}
pub(crate) fn lp_slot(p: usize) -> u64 {
    with_player(p, 0, |p| p.mSlot as u64)
}
pub(crate) fn lp_color(p: usize) -> u64 {
    with_player(p, 0, |p| p.mColor as u64)
}
pub(crate) fn lp_team(p: usize) -> u64 {
    with_player(p, 0, |p| p.mTeam as u64)
}
pub(crate) fn lp_citizens(p: usize) -> u64 {
    with_player(p, 0, |p| p.mStartingCitizens as u64)
}
pub(crate) fn lp_transfer(p: usize) -> u64 {
    with_player(p, 0, |p| p.mTransferID as u64)
}
pub(crate) fn lp_is_local(p: usize) -> bool {
    with_player(p, false, |p| p.mIsLocal)
}
pub(crate) fn lp_is_ready(p: usize) -> bool {
    with_player(p, false, |p| p.mIsReady)
}
pub(crate) fn lp_b36(p: usize) -> bool {
    with_player(p, false, |p| p.mB36)
}
pub(crate) fn lp_engine(p: usize) -> u64 {
    with_player(p, 0, |p| p.mEngine as u64)
}
/// `mType = (decltype(mType))v` and the other `unsigned long`s (truncated to the member's width).
pub(crate) fn lp_set_kind(p: usize, v: u64) {
    with_player(p, (), |p| p.mType = v as u32)
}
pub(crate) fn lp_set_loaded_type(p: usize, v: i64) {
    with_player(p, (), |p| p.mLoadedType = v as i32)
}
pub(crate) fn lp_set_slot(p: usize, v: u64) {
    with_player(p, (), |p| p.mSlot = v as u32)
}
pub(crate) fn lp_set_color(p: usize, v: u64) {
    with_player(p, (), |p| p.mColor = v as u32)
}
pub(crate) fn lp_set_team(p: usize, v: u64) {
    with_player(p, (), |p| p.mTeam = v as u32)
}
pub(crate) fn lp_set_citizens(p: usize, v: u64) {
    with_player(p, (), |p| p.mStartingCitizens = v as u32)
}
pub(crate) fn lp_set_transfer(p: usize, v: u64) {
    with_player(p, (), |p| p.mTransferID = v as u32)
}
pub(crate) fn lp_set_engine(p: usize, v: u64) {
    with_player(p, (), |p| p.mEngine = v as u32)
}
pub(crate) fn lp_set_ping(p: usize, v: f32) {
    with_player(p, (), |p| p.mPing = v)
}
pub(crate) fn lp_set_is_local(p: usize, v: bool) {
    with_player(p, (), |p| p.mIsLocal = v)
}
pub(crate) fn lp_set_is_ready(p: usize, v: bool) {
    with_player(p, (), |p| p.mIsReady = v)
}
pub(crate) fn lp_set_b36(p: usize, v: bool) {
    with_player(p, (), |p| p.mB36 = v)
}

// ---- the settings, the camera, the mouse

/// gGamePreferences.mSettings' plain members (a static object's base).
fn settings<'a>() -> &'a mut crate::app::settings::EeAppSettingsFields {
    // SAFETY: the static preferences' settings record
    unsafe { &mut *crate::gamecpp::global_objects::settings() }
}

/// `gWorld.mCameraControl.mMode` (0 before the camera exists).
fn camera_mode() -> i32 {
    let f = crate::gamecpp::camera_io::fields();
    if f.is_null() {
        return 0;
    }
    // SAFETY: the world's camera's record
    unsafe { (*f).mMode }
}

pub(crate) fn gv_settings_zoom() -> bool {
    settings().mZoomEnabled
}
/// `mZoomStyle = gWorld.mCameraControl.mMode`.
pub(crate) fn sc_mg_zoom_style() {
    settings().mZoomStyle = camera_mode()
}
pub(crate) fn sc_pgs_set_page(page: i32) {
    settings().mLastOpenPostGameStatsPage = page as i32
}
/// `(int32_t)gWorld.mCameraControl.mMode`.
pub(crate) fn gv_camera_mode() -> i32 {
    camera_mode() as i32
}
pub(crate) fn sc_cam_freeze(frozen: bool) {
    with_mouse(|m| m.mIsFrozen = frozen)
}
// the world's camera (were EEScreens.cpp's `gWorld.mCameraControl.X()` shims)
pub(crate) fn sc_mg_set_camera_mode(mode: u32) {
    crate::gamecpp::camera_io::set_mode(mode as i32)
}
pub(crate) fn sc_cam_revolve(x: f32, y: f32) {
    crate::gamecpp::camera_io::revolve(x, y)
}
pub(crate) fn sc_cam_rotate(x: f32, y: f32) {
    crate::gamecpp::camera_io::rotate(x, y)
}
pub(crate) fn sc_cam_scroll(x: f32, y: f32) {
    crate::gamecpp::camera_io::scroll(x, y)
}
/// `ResetZoom`: `SetZoom(1.0f)`.
pub(crate) fn sc_cam_reset_zoom() {
    crate::gamecpp::camera_io::set_zoom(1.0)
}
pub(crate) fn sc_cam_changed() {
    crate::gamecpp::camera_io::set_changed()
}
pub(crate) fn sc_cam_set_zoom(zoom: f32) {
    crate::gamecpp::camera_io::set_zoom(zoom)
}
pub(crate) fn gv_zoom() -> f32 {
    crate::gamecpp::camera_io::zoom()
}

// ---- the units

pub(crate) fn unit_has_class(unit: usize) -> bool {
    with_unit(unit, false, |u| u.class().is_some())
}
/// `(uint32_t)mUnitClass->mCommands[index]` (0 past the nine).
pub(crate) fn unit_class_command(unit: usize, index: u32) -> u32 {
    crate::screens::uit_direct::mg_class_command(unit, index) as u32
}
pub(crate) fn sc_complex_can_be_hidden(complex: usize) -> bool {
    with_unit(complex, false, |c| c.complex_fields().mCanBeHidden)
}
/// `mHiddenFlags |= kHiddenFlagMoved` (the complex unit's EEUnit record).
pub(crate) fn sc_complex_mark_moved(complex: usize) {
    with_unit(complex, (), |c| {
        let f = c.fields().ptr() as *mut EeUnitsUnitFields;
        // SAFETY: the live unit's record (the UI thread writes it as the C++ did)
        unsafe { (*f).mHiddenFlags |= ee_sim::units::hidden::EE_UNITS_HIDDEN_MOVED }
    })
}

// ---- the scenario intro manager's flags (`SCI(m)`), the main game form's

pub(crate) fn sci_set_info_blinking(form: usize, blinking: bool) {
    with_rec!(form, MainForm, MfF, |r| r.mInfoBlinking = blinking)
}

// ---- the scenario intro manager's open files (its record's `FSFileSpec*`s) (LLE/UI round 4, fork D)

pub(crate) fn sci_map(m: usize) -> usize {
    sci_fields(m).mMap as usize
}
pub(crate) fn sci_file(m: usize) -> usize {
    sci_fields(m).mFile as usize
}
pub(crate) fn sci_sound(m: usize) -> usize {
    sci_fields(m).mSound as usize
}
pub(crate) fn sci_map_null(m: usize) {
    sci_fields(m).mMap = core::ptr::null_mut()
}
pub(crate) fn sci_file_null(m: usize) {
    sci_fields(m).mFile = core::ptr::null_mut()
}
pub(crate) fn sci_sound_null(m: usize) {
    sci_fields(m).mSound = core::ptr::null_mut()
}

// ---- the lead unit's (ee_sim's), called directly (LLE/UI round 4, fork D)

/// `(uint64_t)ee_units_uu_lead_unit_id(player)`.
pub(crate) fn lead_unit_id(player: u64) -> u64 {
    ee_sim::units::uu_ffi::ee_units_uu_lead_unit_id(player) as u64
}

// ---- the scenario intro manager's files, answered on its record (LLE/UI round 12: were EEScreens.cpp's shims)

/// `EEShimOut(out, static_cast<FSFileSpec*>(m->mFile)->GetFile())`.
#[cfg(not(test))]
pub(crate) fn sci_file_name(m: usize, o: crate::screens::game_cpp::EeScreensShimOut) {
    crate::screens::fs_direct::spec_file(sci_file(m), o)
}

/// `*spec = *static_cast<FSFileSpec*>(file)`.
#[cfg(not(test))]
fn spec_assign(spec: usize, file: usize) {
    // SAFETY: two live specs
    unsafe { ee_base::fs::spec::ee_fs_spec_assign(spec as *mut _, file as *const _) }
}

#[cfg(not(test))]
pub(crate) fn sci_spec_from_map(m: usize, spec: usize) {
    spec_assign(spec, sci_map(m))
}
#[cfg(not(test))]
pub(crate) fn sci_spec_from_file(m: usize, spec: usize) {
    spec_assign(spec, sci_file(m))
}
#[cfg(not(test))]
pub(crate) fn sci_spec_from_sound(m: usize, spec: usize) {
    spec_assign(spec, sci_sound(m))
}

/// `gDataPath->FindFile(UString(name), (FSFileSpec*&)m->mFile)`.
#[cfg(not(test))]
pub(crate) fn sci_find_file(m: usize, name: crate::screens::game_cpp::EeScreensShimText) -> i64 {
    let mut file = sci_file(m);
    let r = crate::screens::fs_direct::data_find_file(name, crate::screens::game_cpp::EeScreensShimPtrOut(&mut file));
    sci_fields(m).mFile = file as *mut _;
    r as i64
}

// ---- a save header's record (player/tech round 10: gamecpp persist_parts.rs)

/// `header->SetMajorVersion(kSaveGameMajorVersion)`.
#[cfg(not(test))]
pub(crate) fn header_set_major(header: usize) {
    // SAFETY: a live header's record
    unsafe {
        (*crate::gamecpp::persist_parts::hdr(header as _)).mMajorVersion =
            crate::gamecpp::global_objects::kSaveGameMajorVersion
    };
}

/// `header->SetMinorVersion(kSaveGameMinorVersion)`.
#[cfg(not(test))]
pub(crate) fn header_set_minor(header: usize) {
    // SAFETY: a live header's record
    unsafe {
        (*crate::gamecpp::persist_parts::hdr(header as _)).mMinorVersion =
            crate::gamecpp::global_objects::kSaveGameMinorVersion
    };
}

/// `EEScratch<EEPSaveGameHeader*>(kScratchLobbyHeader)->mNumPlayers`.
#[cfg(not(test))]
pub(crate) fn gv_header_players() -> u32 {
    let h = crate::screens::es_direct::lobby_header();
    // SAFETY: the lobby's live header (the caller's: a header is loaded)
    unsafe { (*crate::gamecpp::persist_parts::hdr(h as _)).mNumPlayers as u32 }
}
