//! The UI thread's shims over the game's globals and Rust exports, answered in Rust (LLE/UI round 12):
//! `EEUserInterface.cpp`'s one-statement shims that read a global the Rust stores (gamecpp globals.rs) or call an
//! export of another Rust module (the ghosts, the tech tree, the button objects, the physics' clock, the computer
//! players). Each is the shim's statement; the logic over [`Cpp`](crate::screens::game_cpp::Cpp) is unchanged.

use core::ffi::c_void;

use crate::gamecpp::globals::{get, have, set};
use crate::screens::game_cpp::EeScreensShimULongOut;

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

// ---- other modules' exports

pub(crate) fn ghost_count() -> u32 {
    ee_sim::app::ghosts::ee_app_ghost_count() as u32
}
pub(crate) fn sh_ghost_count() -> u32 {
    ghost_count()
}
pub(crate) fn pt_node_build_time(node: usize) -> i64 {
    crate::tech_tree::objects::ee_gamecpp_tech_obj_build_time(crate::tech_tree::objects::live(node)) as i64
}
pub(crate) fn sbt_node_hot_key(node: usize) -> usize {
    use crate::tech_tree::objects::{live, nd};
    super::hotkeyobj::database_key(nd(live(node)).mHotKey).0
}
/// `ee_gamecpp_order_at_cursor(&GE2DPoint(x, y), NULL)`.
pub(crate) fn md_order_at_none(x: f32, y: f32) {
    let point = ee_base::math::types::Ge2DPoint { x, y };
    crate::gamecpp::utilities::ee_gamecpp_order_at_cursor(
        core::ptr::from_ref(&point).cast::<c_void>(),
        core::ptr::null_mut(),
    );
}
/// Split the HUD timer into whole minutes and remaining seconds.
pub(crate) fn mg_minutes_seconds(time: u32, minutes: EeScreensShimULongOut, seconds: EeScreensShimULongOut) {
    (*minutes.0, *seconds.0) = crate::physics::minutes_and_seconds(get!(gPhysics), time);
}
pub(crate) fn ug_collect_computers() {
    ee_sim::ai::next_game::schedule::ee_ai_collect_computer_players()
}
pub(crate) fn civ_builder_button_blinking(blinking: bool) {
    crate::screens::civ_whole_ffi::ee_screens_cb_set_blinking(blinking);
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

use crate::screens::dialog::request::Answer;

pub(crate) fn uim_error_has_callback(data: usize) -> bool {
    // SAFETY: the live boxed answer from a popped dialog.
    unsafe { (*(data as *const Option<Answer>)).is_some() }
}

pub(crate) fn uim_error_callback(data: usize) {
    // SAFETY: the close message exclusively owns this box. The original callers supply their
    // callback's argument. A password prompt supplies the owned line until its callback returns.
    unsafe {
        match (*(data as *mut Option<Answer>)).take() {
            Some(Answer::Call(callback, argument)) => callback(argument.into_inner()),
            Some(Answer::Edit(callback, mut text)) => callback(text.as_mut_ptr().cast()),
            Some(Answer::Delete(target)) => crate::screens::save_load_ffi::delete_answered(target),
            None => {}
        }
    }
}
