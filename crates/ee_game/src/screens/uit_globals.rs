//! The UI thread's shims over the game's globals and Rust exports, answered in Rust (LLE/UI round 12):
//! `EEUserInterface.cpp`'s one-statement shims that read a global the Rust stores (gamecpp globals.rs) or call an
//! export of another Rust module (the ghosts, the tech tree, the button objects, the physics' clock, the computer
//! players). Each is the shim's statement; the logic over [`Cpp`](crate::screens::game_cpp::Cpp) is unchanged.

use core::ffi::c_void;

use crate::gamecpp::globals::{get, have};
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
pub(crate) fn ug_sight_on() {
    let _guard = crate::gamecpp::WorldReadGuard::acquire();
    ee_sim::units::uu_cases::set_sight_updates(true);
}

// ---- other modules' exports

pub(crate) fn ghost_count(rec: &super::hud_direct::FormCallHead) -> u32 {
    rec.owner.map_or(0, |owner| owner.inspect(std::panic::Location::caller(), ee_sim::app::ghosts::count_in) as u32)
}
pub(crate) fn pt_node_build_time(owner: Option<&crate::sim_world::WorldCell>, node: usize) -> i64 {
    let node = crate::tech_tree::objects::live(node);
    match owner {
        Some(owner) => owner
            .inspect(std::panic::Location::caller(), |world| ee_sim::tech::tree_objects::build_time(world, node))
            as i64,
        None => crate::tech_tree::objects::node_build_time(node),
    }
}
pub(crate) fn sbt_node_hot_key(node: usize) -> usize {
    use crate::tech_tree::objects::{live, nd};
    super::hotkeyobj::database_key(nd(live(node)).mHotKey).0
}
/// `ee_gamecpp_order_at_cursor(&GE2DPoint(x, y), NULL)`.
pub(crate) fn md_order_at_none(x: f32, y: f32) {
    let Some(ui) = super::ui_objects::ui() else { return };
    let point = ee_base::math::types::Ge2DPoint { x, y };
    crate::gamecpp::utilities::ee_gamecpp_order_at_cursor(
        ui.owner,
        &ui.session,
        core::ptr::from_ref(&point).cast::<c_void>(),
        core::ptr::null_mut(),
    );
}
/// Split the HUD timer into whole minutes and remaining seconds.
pub(crate) fn mg_minutes_seconds(time: u32, minutes: EeScreensShimULongOut, seconds: EeScreensShimULongOut) {
    (*minutes.0, *seconds.0) = crate::physics::minutes_and_seconds(get!(gPhysics), time);
}
pub(crate) fn civ_builder_button_blinking(blinking: bool) {
    crate::screens::civ_whole_ffi::ee_screens_cb_set_blinking(blinking);
}

/// `gMusicManager->Start()`.
pub(crate) fn ug_music() {
    crate::gamecpp::music_io::request_start()
}
pub(crate) fn ug_is_client() -> bool {
    crate::gamecpp::net::global().is_client()
}
/// `gPhysics->GetGameClock()` (its saved block's member).
pub(crate) fn sbt_game_clock() -> f32 {
    crate::physics::hud_game_clock()
}

use crate::screens::dialog::request::Answer;

pub(crate) fn uim_error_has_callback(data: usize) -> bool {
    super::ui_objects::ui().is_some_and(|ui| ui.has_answer(data))
}

pub(crate) fn uim_error_callback(data: usize) {
    // Remove the answer first. A callback can pop a nested dialog or destroy the UI.
    match super::ui_objects::ui().and_then(|ui| ui.take_answer(data)) {
        Some(Answer::Handler(handler, text)) => handler(&text),
        Some(Answer::Question(question)) => super::question_answers_ffi::dispatch(question),
        Some(Answer::Boot { player, accepted }) => super::lobby_form_ffi::answer_boot(player, accepted),
        Some(Answer::Localization(job)) => super::editor_selt_ffi::post_localization(job),
        Some(Answer::Screen(action)) => super::scr_direct::screen_answer(action),
        Some(Answer::Save(save)) => super::question_answers_ffi::submit_save(save),
        Some(Answer::Delete(target)) => crate::screens::save_load_ffi::delete_answered(target),
        None => {}
    }
}
