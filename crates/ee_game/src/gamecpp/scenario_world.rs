//! Game services used by the active scenario run.
use super::records::{g_fields, g_player, g_world};
use crate::app::camera::EeAppCameraKey;
use ee_base::math::types::{Ge3DPoint, GeTransformation};
use ee_sim::scenario::store::ScenarioCameraKey;
use std::ffi::c_void;

impl ee_sim::scenario::effect_bindings::ScenarioServices for super::scenario_host::Game {
    fn remove_player(won: bool, player: u32) {
        super::world::ee_gamecpp_world_remove_player(g_world() as *mut c_void, won, player);
    }
    fn set_time_of_day(hour: f32) {
        super::world::ee_gamecpp_world_set_time_of_day(g_world() as *mut c_void, hour);
    }
    fn set_game_speed(speed: f32) {
        super::app_direct::set_game_speed(g_world(), speed);
    }
    fn redraw_minimap() {
        super::minimap::redraw_if_installed();
    }
    fn enable_environment(enabled: bool) {
        super::weather::ee_gamecpp_env_set_enabled(g_fields().mEnvironmentManager as *mut c_void, enabled);
    }
    fn start_camera_path() {
        super::camera_io::start_path();
    }
    fn move_camera(units: [usize; 2], points: [Ge3DPoint; 2], tracking: [bool; 2], duration: f32, zoom: f32) {
        super::scenario_host::camera_move_to(
            units[0],
            points[0],
            tracking[0],
            duration,
            units[1],
            points[1],
            tracking[1],
            zoom,
            0.,
            0.,
        );
    }
    fn camera_offset() -> Ge3DPoint {
        // SAFETY: camera effects run on the simulation thread while the game camera is live.
        unsafe { (*super::camera_io::fields()).mEndOffset }
    }
    fn unit_focus(unit: usize) -> Ge3DPoint {
        super::camera_host::unit_point(super::records::UnitKey::Handle(unit))
    }
    fn unit_turn(unit: usize) -> GeTransformation {
        super::camera_io::unit_turn(unit)
    }
    fn append_camera_key(key: ScenarioCameraKey) {
        super::camera_io::add_key(EeAppCameraKey {
            mT00: key.view_turn,
            mT40: key.offset_turn,
            mOffset: key.offset,
            mFocus: key.focus,
            mWait: key.wait,
            mRate: key.rate,
            mChanged: key.changed,
        });
    }
    fn has_main_form() -> bool {
        !crate::screens::ui_objects::main_game_form().is_null()
    }
    fn refresh_group() {
        super::records::with_main_form(|r| r.mRefreshGroup = true);
    }
    fn add_civilization_points(player: u32, points: i32) {
        let player = g_player(player as usize);
        crate::civilization::ee_gamecpp_civ_add_points(player as u64, points);
    }
    fn blink_civilization() {
        crate::screens::civ_whole_ffi::ee_screens_cb_set_blinking(true);
    }
    fn blink_scenario() {
        crate::screens::sci_calls::ffi::ee_screens_sci_set_blinking(true);
    }
    fn scenario_form() -> usize {
        crate::screens::sci_calls::ffi::ee_screens_sci_get() as usize
    }
    fn fade_screen(visible: bool) {
        super::scenario_host::graphics_post(if visible { 0x506 } else { 0x507 }, 3000);
    }
    fn register_sound(sample: u32, instance: u32) {
        let manager = super::globals::get!(gSoundManager) as usize;
        ee_audio::sound::managerobj::ee_sound_manager_register_one_shot(manager, sample, instance);
    }
}
