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

use crate::app::game_options::{EeAppOptionsFields, EeAppOptionsPlayerFields};
use crate::gamecpp::{global_objects, records};
use crate::screens::form_managers::with_sci_fields;
use crate::screens::uit_direct::{sbt_game_resources, with_unit};

// ---- the game options (`GOPT(o)`: the lobby's or the game's; `gWorld.mLobbyOptions`; gGameState's)

/// `GOPT(o)`'s record (its first base, at the object's start) over `f` (`default` for NULL).
fn with_opt<R>(o: usize, default: R, f: impl FnOnce(&EeAppOptionsFields) -> R) -> R {
    if o == 0 {
        return default;
    }
    f(records::opt_mut(o))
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
/// `gGameState.mGameOptions.mIsMultiplayer = multiplayer`.
pub(crate) fn sc_game_state_multiplayer(multiplayer: bool) {
    records::g_state_options().mIsMultiplayer = multiplayer;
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
    let level = sbt_game_resources() as i32 as isize as usize;
    crate::gamecpp::app_direct::resource_level_amount(level, index as usize) as u32
}

// ---- the game options' players (`GOP(p)`)

/// `GOP(p)`'s record (its first base) over `f` (`default` for NULL).
fn with_player<R>(p: usize, default: R, f: impl FnOnce(&mut EeAppOptionsPlayerFields) -> R) -> R {
    if p == 0 {
        return default;
    }
    f(records::opt_player_mut(p))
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

/// `gWorld.mCameraControl.mMode` (0 before the camera exists).
fn camera_mode() -> i32 {
    crate::gamecpp::camera_io::mode()
}

pub(crate) fn gv_settings_zoom() -> bool {
    global_objects::with_pref(|s| s.mZoomEnabled)
}
/// `mZoomStyle = gWorld.mCameraControl.mMode`.
pub(crate) fn sc_mg_zoom_style() {
    let mode = camera_mode();
    global_objects::with_pref(|s| s.mZoomStyle = mode);
}
pub(crate) fn sc_pgs_set_page(page: i32) {
    global_objects::with_pref(|s| s.mLastOpenPostGameStatsPage = page);
}
/// `(int32_t)gWorld.mCameraControl.mMode`.
pub(crate) fn gv_camera_mode() -> i32 {
    camera_mode() as i32
}
pub(crate) fn sc_cam_freeze(frozen: bool) {
    ee_render::gfx::input_views::set_mouse_frozen(frozen)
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
/// `hidden_flags |= kHiddenFlagMoved` (the complex unit's see-through flag).
pub(crate) fn sc_complex_mark_moved(complex: usize) {
    with_unit(complex, (), |c| c.or_hidden_flags(ee_sim::units::hidden::EE_UNITS_HIDDEN_MOVED))
}

// ---- the scenario intro manager's flags (`SCI(m)`), the main game form's

pub(crate) fn sci_set_info_blinking(form: usize, blinking: bool) {
    super::main_form_fields::with_fields(form, |r| r.mInfoBlinking = blinking);
}

// ---- the scenario intro manager's open files (its record's `FSFileSpec*`s) (LLE/UI round 4, fork D)

pub(crate) fn sci_map(m: usize) -> usize {
    with_sci_fields(m, |f| f.mMap)
}
pub(crate) fn sci_file(m: usize) -> usize {
    with_sci_fields(m, |f| f.mFile)
}
pub(crate) fn sci_sound(m: usize) -> usize {
    with_sci_fields(m, |f| f.mSound)
}
pub(crate) fn sci_map_null(m: usize) {
    with_sci_fields(m, |f| f.mMap = 0)
}
pub(crate) fn sci_file_null(m: usize) {
    with_sci_fields(m, |f| f.mFile = 0)
}
pub(crate) fn sci_sound_null(m: usize) {
    with_sci_fields(m, |f| f.mSound = 0)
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
fn spec_assign(spec: usize, file: usize) {
    use ee_base::fs::cppfile::CppFile;
    let mut dst = CppFile(spec as *mut _);
    let src = CppFile(file as *mut _);
    if spec == file {
        // Assignment resets open/search state even for the same spec. Snapshot the name first.
        let copy = ee_base::fs::spec::TempSpec::clone_from(src.as_file().as_spec());
        dst.as_file_mut().as_spec_mut().assign(&copy.0);
    } else {
        dst.as_file_mut().as_spec_mut().assign(src.as_file().as_spec());
    }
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
    with_sci_fields(m, |f| f.mFile = file);
    r as i64
}

// ---- a save header's record (player/tech round 10: gamecpp persist_parts.rs)

/// `header->SetMajorVersion(kSaveGameMajorVersion)`.
#[cfg(not(test))]
pub(crate) fn header_set_major(header: usize) {
    crate::gamecpp::persist_parts::hdr_mut(header).mMajorVersion = global_objects::kSaveGameMajorVersion;
}

/// `header->SetMinorVersion(kSaveGameMinorVersion)`.
#[cfg(not(test))]
pub(crate) fn header_set_minor(header: usize) {
    crate::gamecpp::persist_parts::hdr_mut(header).mMinorVersion = global_objects::kSaveGameMinorVersion;
}

/// `EEScratch<EEPSaveGameHeader*>(kScratchLobbyHeader)->mNumPlayers`.
#[cfg(not(test))]
pub(crate) fn gv_header_players() -> u32 {
    let h = crate::screens::es_direct::lobby_header();
    crate::gamecpp::persist_parts::hdr_mut(h).mNumPlayers as u32
}

#[test]
fn option_and_player_shims_preserve_widths_and_null_defaults() {
    let mut options = EeAppOptionsFields { mEpochStart: -2, mLoadType: u32::MAX, ..Default::default() };
    let o = core::ptr::from_mut(&mut options) as usize;
    assert_eq!(lo_epoch_start(o), -2);
    assert_eq!(lo_load_type(o), i64::from(u32::MAX));
    assert_eq!(lo_epoch_start(0), 0);
    assert!(!lo_multiplayer(0));

    let mut player = EeAppOptionsPlayerFields::default();
    let p = core::ptr::from_mut(&mut player) as usize;
    lp_set_kind(p, (1_u64 << 32) + 3);
    lp_set_loaded_type(p, -1);
    lp_set_is_ready(p, true);
    assert_eq!(lp_kind(p), 3);
    assert_eq!(lp_loaded_type(p), -1);
    assert!(lp_is_ready(p));
    lp_set_is_ready(0, true);
    assert!(!lp_is_ready(0));
}

#[test]
fn intro_spec_assignment_preserves_names_on_self_assignment_and_resets_access() {
    use ee_base::fs::spec::TempSpec;

    let mut source = TempSpec::new();
    source.0.volume.assign_bytes(b"disk");
    source.0.directory.assign_bytes(b"scenarios/");
    source.0.file.assign_bytes(b"test.scn");
    let mut target = TempSpec::new();
    let read_access = target.0.file_access;
    let dst = core::ptr::from_mut(&mut target.0) as usize;
    spec_assign(dst, core::ptr::from_mut(&mut source.0) as usize);
    source.0.file.assign_bytes(b"other.scn");
    target.0.file_access = 2;
    let same = core::ptr::from_mut(&mut target.0) as usize;
    spec_assign(same, same);
    assert_eq!(target.0.volume.bytes(), b"disk");
    assert_eq!(target.0.directory.bytes(), b"scenarios/");
    assert_eq!(target.0.file.bytes(), b"test.scn");
    assert_eq!(target.0.file_access, read_access);
}
