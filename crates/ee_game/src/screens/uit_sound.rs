//! The UI thread's sound calls and controls' toolkit members answered in Rust (LLE/UI round 12): `EEUserInterface.cpp`'s one-statement shims over
//! `gSoundManager` (the Rust sound manager itself: `SESoundManager` is a view of it) and the sound objects' sample
//! ids (`EESoundObject::Get(id)->GetSampleID()`). The logic over [`Cpp`](crate::screens::game_cpp::Cpp) is unchanged.

use ee_audio::sound::managerobj::{
    ee_sound_manager_master_volume, ee_sound_manager_play, ee_sound_manager_set_master_volume,
    ee_sound_manager_stop_all_one_shots,
};
use ee_sim::game_ids::EESoundID;
use ee_ui::buttonobj::EeUiButtonCall;
use ee_ui::controlobj::EeUiControlCall;
use ee_ui::direct;

use crate::gamecpp::gameops_direct::sound_object_get;
use crate::gamecpp::globals::get;

fn manager() -> usize {
    get!(gSoundManager) as usize
}

/// `gSoundManager->Play(EESoundObject::Get(id)->GetSampleID(), 1.0f, 0.0f, 1.0f, false, NULL)`.
fn play_object(id: u32) {
    let object = sound_object_get(0, &[id as i64], &[]) as usize;
    // SAFETY: a live sound object's member (the world layout's offset)
    let sample = crate::preload_media::sound_sample_id(object);
    ee_sound_manager_play(manager(), sample, 1.0, 0.0, 1.0, false);
}

pub(crate) fn mf_play_sound(sound: i64) {
    play_object(sound as u32)
}
/// The improvement button's sound `which` (0 `kSoundButton2`, 1 `kSoundButton1`).
pub(crate) fn up_sound(which: u32) {
    play_object(if which == 0 { EESoundID::kSoundButton2 } else { EESoundID::kSoundButton1 } as u32)
}
pub(crate) fn pt_sound() {
    play_object(EESoundID::kSoundButton1 as u32)
}
pub(crate) fn ug_stop_one_shots() {
    ee_sound_manager_stop_all_one_shots(manager());
}
pub(crate) fn master_volume() -> f32 {
    ee_sound_manager_master_volume(manager())
}
pub(crate) fn ui_set_master_volume(volume: f32) {
    ee_sound_manager_set_master_volume(manager(), volume);
}
/// `gSoundManager->SetMasterVolume(gMasterVolume)` (the preferences' sound volume).
pub(crate) fn mf_master_volume() {
    ui_set_master_volume(crate::gamecpp::records::settings().mSoundVolume)
}

// ---- the controls' toolkit members (the Rust control by its C++ pointer: ee_ui::direct)

/// `SetAlwaysDirty(true)`.
pub(crate) fn cu_always_dirty(control: usize) {
    direct::with_fields(control as direct::Cpp, |r| r.mAlwaysDirty = true);
}
pub(crate) fn su_always_dirty(control: usize) {
    cu_always_dirty(control)
}
/// `ReleaseCapturedMouse()`.
pub(crate) fn mm_release(control: usize) {
    direct::control_call(control as direct::Cpp, EeUiControlCall::ReleaseMouse, 0, 0);
}
/// `SetBorderOpacity(opacity)`.
pub(crate) fn upb_border_opacity(button: usize, opacity: f32) {
    direct::with_fields(button as direct::Cpp, |r| r.mBorderOpacity = opacity);
}
/// `SetBorderThickness(thickness)`.
pub(crate) fn upb_border_thickness(button: usize, thickness: u32) {
    direct::control_call(button as direct::Cpp, EeUiControlCall::SetBorderThickness, thickness as isize, 0);
}
/// `GetState()`.
pub(crate) fn sbm_state(button: usize) -> u32 {
    direct::button_call(button as direct::Cpp, EeUiButtonCall::State, 0, 0).unwrap_or(0) as u32
}
/// The status button's button object (`SBB(button)->mButtonObject`) released / acquired.
pub(crate) fn sbt_object_release(button: usize) {
    let o = crate::screens::uit_direct::with_rec!(
        button,
        StatusButtonObjects,
        crate::screens::hud_fields::EeScreensStatusButtonObjects,
        |r| r.mButtonObject
    );
    crate::gamecpp::db_media::ee_gamecpp_db_button_release(o);
}
pub(crate) fn sbt_object_acquire(button: usize) {
    let o = crate::screens::uit_direct::with_rec!(
        button,
        StatusButtonObjects,
        crate::screens::hud_fields::EeScreensStatusButtonObjects,
        |r| r.mButtonObject
    );
    crate::gamecpp::db_media::ee_gamecpp_db_button_acquire(o);
}
