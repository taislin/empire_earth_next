//! The screens' calls answered in Rust that were one-statement `ee_screenscpp_*` shims of EEUserInterface.cpp and
//! EEScreens.cpp (LLE/UI round 8), each a Rust export called on a game global: the physics' posts, the preloading's
//! wait, the scenario editor's creation, the mini map's texture, the data paths, the exit, the preferences, the
//! WON object's release and the camera's grab.

use crate::gamecpp::globals::get;

/// `ee_physics_post(gPhysics, 0x509)`.
pub fn physics_post_init() {
    crate::physics::ee_physics_post(get!(gPhysics), 0x509);
}

/// `ee_physics_run_owed_ticks(gPhysics)`.
pub fn physics_run_owed_ticks() {
    crate::physics::ee_physics_run_owed_ticks(get!(gPhysics));
}

/// `ee_physics_init(gPhysics)`.
pub fn physics_init() {
    crate::physics::ee_physics_init(get!(gPhysics));
}

/// `ee_physics_post(gPhysics, 0x508)` (the dialog shown).
pub fn sc_mg_show_dialog() -> u32 {
    crate::physics::ee_physics_post(get!(gPhysics), 0x508) as u32
}

/// `ee_preload_wait_for_queue(gDataPreLoading)`.
pub fn ug_wait_preload() {
    crate::preload::ee_preload_wait_for_queue(get!(gDataPreLoading));
}

/// `EEUIManager::CreateScenarioEditor` on gUIManager.
pub fn ug_create_editor() {
    crate::screens::ui_manager_calls::create_editor(&mut crate::screens::game_cpp::Ffi, get!(gUIManager) as usize);
}

/// The mini map's world texture updated (gMiniMap).
pub fn mm_update_world_texture() {
    crate::gamecpp::minimap::ee_gamecpp_minimap_update_world_texture(get!(gMiniMap));
}

/// `ee_gamecpp_startup_set_data_paths()`.
pub fn set_data_paths() {
    crate::gamecpp::startup::ee_gamecpp_startup_set_data_paths();
}

/// `ee_gamecpp_startup_data_paths()` (the single player screen's).
pub fn rc_show_single_player() {
    crate::gamecpp::startup::ee_gamecpp_startup_data_paths();
}

/// `ee_gamecpp_exit_game()`.
pub fn rc_go_exit() {
    crate::gamecpp::utilities::ee_gamecpp_exit_game();
}

/// `ee_gamecpp_prefs_is_not_korean()`.
pub fn gv_not_korean() -> bool {
    crate::gamecpp::preferences::ee_gamecpp_prefs_is_not_korean()
}

/// The texture resolution preference set.
pub fn rc_texture_resolution(value: i32) {
    crate::gamecpp::preferences::ee_gamecpp_prefs_texture_resolution(value);
}

/// `delete gWonNet`'s object `won` (its Rust object freed).
pub fn sc_won_net_delete(won: usize) {
    // SAFETY: the caller's live WON object, released once
    unsafe { ee_won_lobby::wonnet::ee_won_wonnet_free(won as *mut _) }
}

/// The grab scroll released (`ee_screens_camera_grab_reset(0)`).
pub fn mfb_release_grab_scroll() {
    crate::screens::camera_ffi::ee_screens_camera_grab_reset(0);
}

/// `&gWorld` (gamecpp global_objects.rs' storage).
fn world() -> *mut core::ffi::c_void {
    crate::gamecpp::global_objects::gWorld.as_mut_ptr().cast()
}

/// `gWorld.ClearGhostUnits()`.
pub fn world_clear_ghosts() {
    crate::gamecpp::world::ee_gamecpp_world_clear_ghosts(world());
}

/// `gWorld.mMap->PrepareSave()` (scenario/RTS 5: was EEUserInterface.cpp's shim).
pub fn ug_prepare_save() {
    let map = crate::gamecpp::map::world_map() as *mut core::ffi::c_void;
    crate::gamecpp::map::ee_gamecpp_map_sight_pass(map, 2, core::ptr::null_mut());
}

/// `gWorld.RestartUnits()`.
pub fn ug_restart_units() {
    crate::gamecpp::world::ee_gamecpp_world_sight_all(world(), true);
}

/// The world's computer players given the AI their game options name (a scenario's or the editor's seats).
pub fn ug_apply_engines() {
    crate::gamecpp::world::apply_engines(world() as usize);
}

/// `gGameState.Clear()`.
pub fn ug_state_clear() {
    crate::gamecpp::state::ee_gamecpp_state_clear(crate::gamecpp::global_objects::gGameState.as_mut_ptr().cast());
}

/// `gWorld.UnpauseGame()` (game core 24: was EEScreens.cpp's shim).
pub fn sc_cl_unpause() {
    crate::gamecpp::world::ee_gamecpp_world_pause(false);
}

/// `gWorld.SetNumPlayers(gWorld.mMaxPlayers)` (game core 24: was EEUserInterface.cpp's shim).
pub fn ug_max_players() {
    let max = crate::gamecpp::records::world(world() as usize).mMaxPlayers;
    crate::gamecpp::world::ee_gamecpp_world_set_count(world(), false, max as u32);
}

/// `gWorld.Clear()` (game core 24: was EEUserInterface.cpp's shim).
pub fn ug_world_clear() {
    crate::gamecpp::world::clear_g_world();
}

/// `gGamePreferences.Save()` (game core 24: was EEScreens.cpp's shim; nonzero -> true, as the C++ `bool` return).
pub fn preferences_save() -> bool {
    crate::gamecpp::preferences::save_g_prefs() != 0
}

/// `(int32_t)gGamePreferences.Save()` (game core 24: was EEScreens.cpp's shim).
pub fn sc_preferences_save() -> i32 {
    crate::gamecpp::preferences::save_g_prefs()
}

/// `EESetGameViewRectangle(GERectangle(left, top, right, bottom))` (game core 24: was EEScreens.cpp's shim).
pub fn set_game_view(left: f32, top: f32, right: f32, bottom: f32) {
    let r = ee_base::math::types::GeRectangle { bottom, left, right, top };
    // SAFETY: a live rectangle for the call
    unsafe { crate::gamecpp::startup::ee_gamecpp_startup_game_view(&r) };
}

/// `gMusicManager->Start()` (LLE/UI round 12: was EEScreens.cpp's shim).
pub fn rc_music_start() {
    crate::gamecpp::music_io::request_start(get!(gMusicManager));
}

/// `gMusicManager->Stop()`.
pub fn rc_music_stop() {
    let manager = get!(gMusicManager);
    // SAFETY: the live music manager
    unsafe { crate::gamecpp::music_io::ee_musiccpp_request_stop(manager) };
}

/// `gMouse->SetSensitivity(value)` (its RTSMouse record's member).
pub fn rc_mouse_sensitivity(value: f32) {
    crate::gamecpp::records::g_mouse_rts().mSensitivity = value;
}

/// `EECreateScreenEvent(event)` (EEScreens.cpp's event maker, shared with the toolkit's).
pub fn screen_event_new(event: u32) -> usize {
    crate::gamecpp::server_direct::new_screen_event(event)
}
