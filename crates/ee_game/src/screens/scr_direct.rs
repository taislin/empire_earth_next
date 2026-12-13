//! Screen actions and reads of the HUD, editor and game manager.

// (`c_ulong` is `u32` on Windows and `u64` on LP64: the casts between it and the calls' `u32` stay)
#![allow(clippy::unnecessary_cast)]

use crate::screens::game_cpp::{EeScreensShimOut, EeScreensShimText};
use crate::screens::ui_objects;

/// A text handed in (the bytes of the call).
fn text(t: EeScreensShimText<'_>) -> &[u8] {
    t.bytes()
}

/// The out text's bytes appended (`EEShimOut`).
fn out(o: EeScreensShimOut, bytes: &[u8]) {
    o.0.extend_from_slice(bytes);
}

// ---- forms and the manager

/// The scenario intro's manager (`EEUISCIFormManager::Get()`'s: the screens' runtime owns it, the intro screen being
/// model-backed), as the shims take it.
pub(crate) fn sci_manager() -> usize {
    crate::iced_ui::sci_form_manager()
}

/// Read the model's row before suppressing the intro track for an in-game transition.
pub(crate) fn form_music(form: u32, o: EeScreensShimOut) {
    let music = crate::iced_ui::ScreenId::from_form(form).map(crate::iced_ui::row_music).unwrap_or_default();
    out(o, &music);
}

pub(crate) fn form_set_music(form: u32, t: EeScreensShimText) {
    if let Some(screen) = crate::iced_ui::ScreenId::from_form(form) {
        crate::iced_ui::set_row_music(screen, text(t));
    }
}

/// `form->GetRectangle().Contains(form->GetMouseLocation())` (edges included).
pub(crate) fn sc_ch_mouse_inside(form: usize) -> bool {
    super::world_form::get(core::ptr::with_exposed_provenance_mut(form))
        .is_some_and(|world| world.rectangle().contains(world.mouse_location()))
}

/// Play Scenario closes the pause overlay before replacing the world with the picker.
pub(crate) fn manager_pop() {
    crate::iced_ui::close_top();
}

pub(crate) fn manager_swap(form: u32) {
    crate::iced_ui::navigate(form, true);
}

/// `gUIManager->SetMusicVolume(volume)`.
pub(crate) fn rc_ui_music_volume(volume: f32) {
    ee_audio::sound::menu_music::set_volume(crate::gamecpp::globals::get!(gSoundManager) as usize, volume);
}

// ---- the game manager's record

/// `gUIManager->GetMainGameForm() != NULL`.
pub(crate) fn gv_main_form() -> bool {
    !ui_objects::main_game_form().is_null()
}

/// `gUIManager->GetMainGameForm()`.
pub(crate) fn sci_main_form() -> usize {
    ui_objects::main_game_form() as usize
}

/// `gUIManager->GetInScenarioEditor()`.
pub(crate) fn civf_in_scenario_editor() -> bool {
    ui_objects::in_scenario_editor()
}

/// Hide the formation controls when a new formation is selected.
pub(crate) fn main_form_group_disable(group: u32) {
    crate::iced_ui::hud_model::record_group(group, false);
}

/// Update the formation panel in the HUD model.
pub(crate) fn main_form_background_visible(id: u32, visible: bool) {
    crate::iced_ui::hud_model::record_background(id, visible);
}

/// A save header's `LoadFromFile(file)` (gamecpp persist_parts.rs; `file` an `FSFileSpec*` or `FSFile*`: the same
/// address) as an `int32_t`.
pub(crate) fn header_load(header: usize, file: usize) -> i32 {
    let (header, file) = (header as *mut std::ffi::c_void, file as *mut std::ffi::c_void);
    crate::gamecpp::persist_parts::ee_gamecpp_hdr_load_from_file(header, file) as i32
}

// ---- the screens' message boxes and questions (LLE/UI round 12: were EEScreens.cpp's shims): ee/EEUIManager.h's
// DisplayMessage and DisplayQuestion, centred, their callbacks Rust's

use super::dialog::request::{Answer, Question, Request, ScreenAnswer};
use crate::screens::dialog::{EE_SCREENS_DIALOG_MESSAGE, EE_SCREENS_DIALOG_QUESTION};
use crate::screens::scratch::WideSlot as S;

fn question(t: &[u8], answers: [Option<Question>; 2]) {
    super::dialog_inputs_ffi::show(
        EE_SCREENS_DIALOG_QUESTION,
        Request::new(t.to_vec(), answers.map(|q| q.map(Answer::Question))),
        false,
    );
}

/// `gUIManager->DisplayMessage(text, true, NULL, callback, flag)`.
fn message(t: &[u8], action: Option<ScreenAnswer>, flag: bool) {
    super::dialog_inputs_ffi::show(EE_SCREENS_DIALOG_MESSAGE, Request::screen(t, action), flag);
}

/// The text of the `UWideString` scratch slot `slot`.
fn scratch_text(slot: S) -> Vec<u8> {
    let mut v = Vec::new();
    crate::screens::str_direct::out_wide(EeScreensShimOut::of(&mut v), crate::screens::str_direct::scratch(slot));
    v
}

/// Campaign messages have no associated form. Settings operates on the current options.
pub(crate) fn screen_answer(action: ScreenAnswer) {
    let event = match action {
        ScreenAnswer::NoCustomCampaigns => super::custom_campaign::EE_SCREENS_CC_NONE_FOUND,
        ScreenAnswer::CloseCampaign => super::scenario_screens::EE_SCREENS_CS_CLOSE_CALLBACK,
        ScreenAnswer::RestoreDefaults => super::settings_form::EE_SCREENS_GS_RESTORE_YES,
    };
    super::menus_ffi::ee_screens_event(event, 0, 0);
}

pub(crate) fn tp_message_none_found(t: EeScreensShimText) {
    message(text(t), Some(ScreenAnswer::NoCustomCampaigns), true)
}

pub(crate) fn tp_message_close_campaign(t: EeScreensShimText) {
    message(text(t), Some(ScreenAnswer::CloseCampaign), true)
}

pub(crate) fn tp_question(t: EeScreensShimText) {
    super::dialog_inputs_ffi::show(
        EE_SCREENS_DIALOG_QUESTION,
        Request::screen(text(t), Some(ScreenAnswer::RestoreDefaults)),
        false,
    );
}

pub(crate) fn tp_message(t: EeScreensShimText, close: bool) {
    message(text(t), None, close)
}

pub(crate) fn display_message(t: EeScreensShimText, flag: bool) {
    message(text(t), None, flag)
}

/// `gUIManager->DisplayMessage(EEScratch<UWideString>(kScratchShimMessage), true, NULL, 0, true)`.
pub(crate) fn display_shim_message() {
    message(&scratch_text(S::kScratchShimMessage), None, true)
}

/// `gUIManager->DisplayMessage(EEScratch<UWideString>(kScratchCEMMessage), true, NULL, NULL, true)`.
pub(crate) fn cem_differs_show() {
    message(&scratch_text(S::kScratchCEMMessage), None, true)
}

/// Only Yes transfers the pending save to the close queue.
pub(crate) fn tp_save_question(post: u32, t: EeScreensShimText) {
    use super::dialog::request::{Answer, PendingSave};
    let Some(save) = super::question_answers_ffi::SAVE.take() else { return };
    debug_assert_eq!(post != 0, matches!(save, PendingSave::Action(_)));
    super::dialog_inputs_ffi::show(
        EE_SCREENS_DIALOG_QUESTION,
        Request::new(text(t).to_vec(), [Some(Answer::Save(save)), None]),
        false,
    );
}

pub(crate) fn tp_go_question(yes: u32, t: EeScreensShimText) {
    question(text(t), [super::question_answers_ffi::options(yes), None])
}
pub(crate) fn tp_ce_question(_form: usize, index: u32, t: EeScreensShimText) {
    question(text(t), super::question_answers_ffi::campaign(index))
}
