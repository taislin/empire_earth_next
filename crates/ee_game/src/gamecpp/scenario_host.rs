//! `EEScenarioManager.cpp` host functions answered directly in Rust (sim round 2).
#![allow(clippy::unnecessary_cast, clippy::not_unsafe_ptr_arg_deref, clippy::missing_safety_doc)]

use core::ffi::c_void;
use core::ptr::{addr_of, null_mut};

use ee_audio::sound::managerobj::{ee_sound_manager_set_latency, ee_sound_manager_stop_all_one_shots};
use ee_base::math::types::Ge3DPoint;
use ee_render::ge::smallobj::ee_ge_win_size;
use ee_sim::scenario::elements::ee_scenario_message_clone;

use crate::app::camera::{EeAppCameraMove, EE_APP_CAMERA_NO_UNIT};
use crate::gamecpp::app_direct;
use crate::gamecpp::camera_io;
use crate::gamecpp::global_objects as gobj;
use crate::gamecpp::globals as g;
use crate::gamecpp::records::{g_fields, g_physics_saved, g_player, g_rts, g_world, rts};
use crate::gamecpp::{wstr, P};
use crate::physics::ee_physics_out_of_synch_checksum;

pub(crate) fn camera_move_to(
    unit_a: usize,
    loc_a: Ge3DPoint,
    flag_a: bool,
    duration: f32,
    unit_b: usize,
    loc_b: Ge3DPoint,
    flag_b: bool,
    zoom: f32,
    yaw: f32,
    pitch: f32,
) {
    #[cfg(not(test))]
    {
        let id = |u: usize| -> u32 {
            if u == 0 {
                EE_APP_CAMERA_NO_UNIT
            } else {
                crate::rts::units::unit_handle_id(rts(u))
            }
        };
        let m = EeAppCameraMove {
            unit_a: id(unit_a),
            location_a: loc_a,
            flag_a,
            duration,
            unit_b: id(unit_b),
            location_b: loc_b,
            flag_b,
            zoom,
            turn_yaw: yaw,
            turn_pitch: pitch,
        };
        camera_io::move_to(&m);
    }
    #[cfg(test)]
    let _ = (unit_a, loc_a, flag_a, duration, unit_b, loc_b, flag_b, zoom, yaw, pitch);
}

pub(crate) fn graphics_post(msg: u32, value: usize) {
    let gfx = g::get!(gGraphics) as usize;
    if gfx != 0 {
        crate::rts::graphics::post_direct(gfx, msg, (value, 0));
    }
}

enum ScCmd<'a> {
    WinSize(usize, bool),
    #[cfg(not(test))]
    PostDialog(&'a ee_sim::scenario::elements::EESMDialogMessage),
}

fn exec_sc(cmd: ScCmd<'_>) -> i64 {
    // SAFETY: the game owns the live window during the size query
    unsafe {
        match cmd {
            ScCmd::WinSize(win, height) => ee_ge_win_size(super::cppobj_plain(win), height) as i64,
            #[cfg(not(test))]
            ScCmd::PostDialog(msg) => {
                crate::screens::ui_objects::ui_post_with(0x422, || {
                    core::ptr::without_provenance_mut(ee_scenario_message_clone(msg) as usize)
                });
                0
            }
        }
    }
}

pub(crate) struct Game;
impl ee_sim::scenario::entry::ScenarioGame for Game {
    const GROUP_MARKER: ee_sim::units::ag::MarkerSender = super::message::group_marker;
    fn last_checksum() -> u32 {
        let physics = g::get!(gPhysics);
        if physics.is_null() {
            return 0;
        }
        crate::gamecpp::records::physics_obj(physics as P).members.mLastOutOfSynchChecksum
    }
    fn checksum(flags: u32) -> u32 {
        ee_physics_out_of_synch_checksum(g::get!(gPhysics), false, flags)
    }
    fn restore_checksum(value: u32) -> u32 {
        let physics = g::get!(gPhysics);
        if physics.is_null() {
            return 0;
        }
        crate::gamecpp::records::physics_obj(physics as P).members.mLastOutOfSynchChecksum = value;
        value
    }
    fn tick_seconds() -> f32 {
        g_physics_saved().mTickSeconds
    }
    fn dialog_paused() -> bool {
        !g::have!(gCommunications)
            || crate::gamecpp::net::global().get(ee_net::net::ffi_comms::EeNetCommsField::IsGamePaused) != 0
    }
    fn line_start() -> [f32; 2] {
        let s = g_rts().mLine.start;
        [s.x, s.y]
    }
    fn side_scroll_speed() -> f32 {
        gobj::with_pref(|p| p.mSideScrollSpeed)
    }
    fn camera() -> Option<ee_sim::scenario::world_views::ScenarioCamera> {
        camera_io::scenario_controls()
    }
    fn camera_set_start(x: f32, y: f32) {
        let mut s = g_rts().mLine.start;
        s.x = x;
        s.y = y;
        camera_io::set_location(&s, false, true);
    }
    fn letterbox() -> f32 {
        g::get!(gF4BE374)
    }
    fn latency(value: u32) {
        ee_sound_manager_set_latency(g::get!(gSoundManager) as usize, value);
    }
    fn hide_messages() {
        crate::screens::ui_objects::UiSignal::HideMessages.post();
    }
    fn stop_sounds() {
        ee_sound_manager_stop_all_one_shots(g::get!(gSoundManager) as usize);
    }
    fn letterbox_out() {
        graphics_post(0x509, 3000);
    }
    fn letterbox_in() {
        graphics_post(0x508, 3000);
    }
    fn fade_in() {
        graphics_post(0x506, 0);
    }
    fn save_game_speed() -> f32 {
        let s = g_rts().mGameSpeed;
        g_fields().mSavedGameSpeed = s;
        s
    }
    fn restore_game_speed() {
        app_direct::set_game_speed(g_world(), g_fields().mSavedGameSpeed);
    }
    fn close_main_form() {
        crate::screens::ui_objects::ui_post(0x419, crate::screens::ui_objects::main_game_form(), null_mut());
    }
    fn ui_state(state: u32) {
        crate::screens::main_form_ffi::set_ui_state_of(crate::screens::ui_objects::main_game_form(), state as i64);
    }
    fn cursor_lock(locked: bool) {
        crate::gamecpp::records::with_main_form(|r| r.mIsCursorLocked = locked);
    }
    fn mouse_pointer(index: i32) {
        ee_render::gfx::input_views::set_mouse_pointer(index);
    }
    fn center_mouse() {
        let win = g::get!(gGameWindow) as usize;
        let x = (exec_sc(ScCmd::WinSize(win, false)) / 2) as f32;
        let y = (exec_sc(ScCmd::WinSize(win, true)) / 2) as f32;
        ee_render::gfx::input_views::set_mouse_position(ee_base::records::Ge2DPoint { x, y });
    }
    fn post_dialog(msg: &ee_sim::scenario::elements::EESMDialogMessage) {
        exec_sc(ScCmd::PostDialog(msg));
    }
    fn message_move(unit: u64, scroll_speed: i32, facing: bool) {
        let u = unit as usize;
        let off = Ge3DPoint { x: -10000.0, y: 0.0, z: 0.0 };
        let (ub, yaw) = if facing { (u, 3.1415927f32) } else { (0, 0.0f32) };
        camera_move_to(u, off, true, scroll_speed as f32, ub, off, false, 0.1, yaw, 0.0);
    }
    fn unload_media(player: u32, unit_class: i32) {
        let pl = g_player(player as usize);
        crate::gamecpp::player_class_media(pl, unit_class, ee_sim::units::upgrade_media::EE_UNITS_UPGRADE_MEDIA_UNLOAD);
    }
}

/// The campaign's sound folder ("" outside a campaign).
fn sme_sound_path() -> Vec<u8> {
    let opts = crate::gamecpp::records::world_options_ptr(g_world());
    let fields = crate::gamecpp::records::world_options_mut(g_world());
    if !wstr::bytes(opts + gobj::OPT_CAMPAIGN_NAME).is_empty() && fields.mCampaignChecksum > 0 {
        wstr::narrow::bytes(addr_of!(gobj::gU52A280) as usize)
    } else {
        Vec::new()
    }
}

impl ee_sim::scenario::effect_bindings::EffectBindings for Game {
    fn unit_action(action: ee_sim::units::uu_body::UnitAction) {
        super::unit_ai_host::apply_unit_action(action);
    }
    fn play_creation_sound(sound: u64) {
        crate::sim_world::shared().sounds.play(sound as usize, ee_sim::units::audio::Playback::DefaultVolume);
    }
    fn scenario_sound(index: u32) -> usize {
        crate::preload_media::sound_get(index) as usize
    }
    fn play_scenario_sound(sound: usize) {
        crate::preload_media::play_sound(sound, 1.0, 0.0, 1.0);
    }
    fn sound_path() -> Vec<u8> {
        sme_sound_path()
    }
    fn load_sound(path: &[u8]) -> (u32, u32) {
        super::startup::load_sound(path, false)
    }
    fn chat_log(text: &[u8], color: u32) {
        wstr::add_chat_line([0.0, 0.0, 0.0], b"", text, color, 1);
    }
    fn display(text: &[u8]) {
        super::server_direct::display_message(text, false, true);
    }
    fn load_graphic(index: u32) -> Option<(usize, std::sync::Arc<ee_sim::world::graphic_effects::GraphicEffects>)> {
        crate::preload_media::load_graphic_effect(index)
    }
    fn unload_graphic(graphic: usize) {
        crate::preload_media::effect_unload(graphic);
    }
    fn weather(tiles: &[[i32; 2]], graphic: usize) {
        super::fx_world::ee_gamecpp_fw_weather(super::fx_world::current(), tiles, graphic as *mut c_void, null_mut());
    }
    fn placed(point: &Ge3DPoint, graphic: usize) {
        super::fx_world::ee_gamecpp_fw_placed(super::fx_world::current(), point, graphic as *mut c_void, null_mut());
    }
    fn between(units: [u64; 2], graphic: usize) {
        super::fx_world::ee_gamecpp_fw_between_units(
            super::fx_world::current(),
            units[0] as *mut c_void,
            units[1] as *mut c_void,
            graphic as *mut c_void,
            null_mut(),
        );
    }
    fn on_unit(unit: u64, graphic: usize) {
        super::fx_world::ee_gamecpp_fw_unit_effect(
            super::fx_world::current(),
            unit as *mut c_void,
            graphic as *mut c_void,
            null_mut(),
            false,
            0,
            0,
        );
    }
}
