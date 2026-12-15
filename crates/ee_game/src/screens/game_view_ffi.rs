//! Game data for the screen view, including player state, sound, chat and lobby slots.
//! Progress bar colours are applied to the splash screen model.
// `c_ulong` is `u32` on Windows and `u64` on LP64: the casts between it and the host's `u32` stay
#![allow(clippy::unnecessary_cast)]

use ee_audio::sound::conductorobj;
use ee_audio::sound::managerobj;

use crate::screens::game_view::{EeScreensGameView, Sound, ViewHost, EE_SCREENS_VIEW_PLAYER, EE_SCREENS_VIEW_WORLD};
use crate::screens::lobby_form::EE_SCREENS_LE_SOURCE_LOBBY;
use crate::screens::menus_ffi::Form;

impl ViewHost for Form {
    fn free_camera(&mut self) -> bool {
        super::ui_objects::manager().is_some_and(|manager| manager.session.camera.free())
    }
    fn view(&mut self, group: u32, arg: u32) -> EeScreensGameView {
        // the C++ reads (game_view_calls.rs over EEScreens.cpp's shims)
        let manager = if group == EE_SCREENS_VIEW_WORLD { super::ui_objects::manager() } else { None };
        let mut v = crate::screens::game_view_calls::view(
            &mut crate::screens::game_cpp::Ffi,
            group,
            arg,
            manager.as_ref().map(|m| m.session.camera.as_ref()),
        );
        // Resolve the player and the selected airport from one published roster.
        if group == EE_SCREENS_VIEW_WORLD || group == EE_SCREENS_VIEW_PLAYER {
            super::hud_views::dispatch(|screen| screen.fill_game_view(group, arg, &mut v));
        }
        v
    }
    fn texts(&mut self, group: u32, arg: u32) -> Vec<u8> {
        crate::screens::game_view_calls::texts(&mut crate::screens::game_cpp::Ffi, group, arg)
    }
    fn conductor(&mut self, c: usize, op: Sound, value: u32) -> u32 {
        match op {
            Sound::SetVolume => conductorobj::ee_sound_conductor_set_volume(c, f32::from_bits(value)) as u32,
            Sound::Volume => conductorobj::ee_sound_conductor_fields(c).volume.to_bits(),
            Sound::SetReverb => conductorobj::ee_sound_conductor_set_reverb(c, value) as u32,
            Sound::SetState => conductorobj::ee_sound_conductor_set_state(c, value) as u32,
            Sound::State => conductorobj::ee_sound_conductor_fields(c).state,
            _ => 0,
        }
    }
    fn sound(&mut self, m: usize, op: Sound, value: u32) -> u32 {
        match op {
            Sound::SetMasterVolume => managerobj::ee_sound_manager_set_master_volume(m, f32::from_bits(value)) as u32,
            Sound::MasterVolume => managerobj::ee_sound_manager_master_volume(m).to_bits(),
            Sound::MaxChannels => managerobj::ee_sound_manager_mixer_value(m, 1),
            Sound::SetMaxChannels => managerobj::ee_sound_manager_set_max_channels(m, value) as u32,
            Sound::Stop => managerobj::ee_sound_manager_stop(m, value, false) as u32,
            Sound::SetLatency => managerobj::ee_sound_manager_set_latency(m, value) as u32,
            _ => 0,
        }
    }
    fn chat_log_count(&mut self) -> u32 {
        crate::screens::chat_log_ffi::ee_screens_chat_log_count()
    }
    fn chat_log_text(&mut self, index: u32, which: u32) -> Vec<u8> {
        crate::screens::chat_log_ffi::text(index, which)
    }
    fn form_exists(&mut self, id: u32) -> bool {
        crate::iced_ui::form_available(id)
    }
    fn lobby_slot(&mut self, index: u32) -> (u32, bool, u32, Vec<u8>) {
        let p =
            crate::screens::lobby_calls::player(&mut crate::screens::game_cpp::Ffi, EE_SCREENS_LE_SOURCE_LOBBY, index);
        (p.r.kind as u32, p.r.is_local, p.r.color as u32, p.name)
    }
    fn set_bar_colour(&mut self, control: u32, colour: [f32; 3]) {
        crate::iced_ui::with_nav_model(crate::iced_ui::FORM_SPLASH, |m| m.set_bar_colour(control, colour));
    }
}
