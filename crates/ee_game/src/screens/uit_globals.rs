//! The UI thread's shims over the game's globals and Rust exports, answered in Rust (LLE/UI round 12):
//! `EEUserInterface.cpp`'s one-statement shims that read a global the Rust stores (gamecpp globals.rs) or call an
//! export of another Rust module (the ghosts, the tech tree, the button objects, the physics' clock, the computer
//! players). Each is the shim's statement; the logic over [`Cpp`](crate::screens::game_cpp::Cpp) is unchanged.

use core::ffi::c_void;

use crate::gamecpp::globals::{get, have, set};
use crate::screens::game_cpp::EeScreensShimULongOut;
use crate::screens::hud_fields::EeScreensPortraitFields as PtF;
use crate::screens::uit_direct::with_rec;

// ---- the globals

pub(crate) fn communications() -> usize {
    get!(gCommunications) as usize
}
pub(crate) fn comms_present() -> bool {
    have!(gCommunications)
}
pub(crate) fn ug_has_communications() -> bool {
    have!(gCommunications)
}
pub(crate) fn conductor() -> usize {
    get!(gConductor) as usize
}
pub(crate) fn sound_manager() -> usize {
    get!(gSoundManager) as usize
}
pub(crate) fn uim_has_manager() -> bool {
    have!(gUIManager)
}
pub(crate) fn sh_has_user_interface() -> bool {
    have!(gUserInterface)
}
pub(crate) fn mm_free_camera() -> bool {
    get!(gFreeCamera)
}
pub(crate) fn ug_free_camera() -> bool {
    get!(gFreeCamera)
}
pub(crate) fn ug_sight_on() {
    set!(gSightUpdatesEnabled, true);
}
pub(crate) fn sb_icons_set_loaded(loaded: bool) {
    set!(sIconsLoaded, loaded);
}

// ---- other modules' exports

pub(crate) fn ghost_count() -> u32 {
    ee_sim::app::ghosts::ee_app_ghost_count() as u32
}
pub(crate) fn sh_ghost_count() -> u32 {
    ghost_count()
}
pub(crate) fn upx_time(_call: usize, _a: i64, _b: i64) -> i64 {
    ee_base::time::ee_time_get() as i64
}
pub(crate) fn pt_node_build_time(node: usize) -> i64 {
    crate::tech_tree::objects::ee_gamecpp_tech_obj_build_time(crate::tech_tree::objects::live(node)) as i64
}
pub(crate) fn sbt_node_hot_key(node: usize) -> usize {
    crate::tech_tree::host::ee_gamecpp_tech_node_hot_key(crate::tech_tree::objects::live(node)) as usize
}
/// `ee_gamecpp_order_at_cursor(&GE2DPoint(x, y), NULL)`.
pub(crate) fn md_order_at_none(x: f32, y: f32) {
    let point = ee_base::math::types::Ge2DPoint { x, y };
    crate::gamecpp::utilities::ee_gamecpp_order_at_cursor(
        core::ptr::from_ref(&point).cast::<c_void>(),
        core::ptr::null_mut(),
    );
}
/// `ee_physics_minutes_and_seconds(gPhysics, minutes, seconds, time)`.
pub(crate) fn mg_minutes_seconds(time: u32, minutes: EeScreensShimULongOut, seconds: EeScreensShimULongOut) {
    let physics = get!(gPhysics);
    // SAFETY: the live physics; the caller's outs
    unsafe { crate::physics::ee_physics_minutes_and_seconds(physics, minutes.0, seconds.0, time as _) }
}
pub(crate) fn ug_collect_computers() {
    ee_sim::ai::next_game::schedule::ee_ai_collect_computer_players()
}
pub(crate) fn civ_builder_button_blinking(blinking: bool) {
    crate::screens::civ_whole_ffi::ee_screens_cb_set_blinking(blinking);
}
pub(crate) fn sbm_hot_key_up(button: usize) {
    crate::screens::status_button_calls::ffi::ee_screens_sbt_hot_key_up(button)
}

// ---- the button objects (`EEButtonObject`'s reference)

pub(crate) fn ib_button_acquire(button: usize) {
    crate::gamecpp::db_media::ee_gamecpp_db_button_acquire(button as *mut c_void);
}
pub(crate) fn ib_button_release(button: usize) {
    crate::gamecpp::db_media::ee_gamecpp_db_button_release(button as *mut c_void);
}
/// The portrait's unit class button (`PT(p)->mButton`) acquired.
pub(crate) fn pt_button_acquire(p: usize) {
    ib_button_acquire(with_rec!(p, Portrait, PtF, |r| r.mButton as usize))
}
pub(crate) fn pt_button_release(p: usize) {
    ib_button_release(with_rec!(p, Portrait, PtF, |r| r.mButton as usize))
}

/// `gMusicManager->Start()`.
pub(crate) fn ug_music() {
    crate::gamecpp::music_io::request_start(get!(gMusicManager))
}
/// `gCommunications->IsClient()`: its client member set (the communications' head: no vtable).
pub(crate) fn ug_is_client() -> bool {
    let c = get!(gCommunications) as *const ee_base::record_head::NESynchronousCommunicationsHead;
    // SAFETY: the live communications' head
    unsafe { !(*c).client.is_null() }
}
/// `gPhysics->GetGameClock()` (its saved block's member).
pub(crate) fn sbt_game_clock() -> f32 {
    let r = crate::physics::rec(get!(gPhysics) as usize);
    // SAFETY: the live physics' saved block
    unsafe { (*r).mGameClock }
}

/// A message box's callback data (`EEUIFErrorCallbackData`, ee/EEUIManager.h): the callback and its form.
struct ErrorCallbackData {
    callback: Option<unsafe extern "C" fn(form: *mut c_void)>,
    data: *mut c_void,
}
pub(crate) fn uim_error_has_callback(data: usize) -> bool {
    // SAFETY: the live callback data
    unsafe { (*(data as *const ErrorCallbackData)).callback.is_some() }
}
/// `data->mCallback(data->mData)`.
pub(crate) fn uim_error_callback(data: usize) {
    // SAFETY: the live callback data; the callback takes its form
    unsafe {
        let d = &*(data as *const ErrorCallbackData);
        if let Some(f) = d.callback {
            f(d.data)
        }
    }
}
