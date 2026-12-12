//! Screen actions and reads of the HUD, editor and game manager.

// (`c_ulong` is `u32` on Windows and `u64` on LP64: the casts between it and the calls' `u32` stay)
#![allow(clippy::unnecessary_cast)]

use core::ffi::c_void;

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

/// Dispatch to a live game's event with no originating form.
pub(crate) fn event_process(event: usize, entity: usize) {
    // SAFETY: the caller holds the event and its optional originating entity.
    unsafe { crate::screens::game_event::process(event as *mut c_void, core::ptr::null_mut(), entity as *mut c_void) };
}

/// A save header's `LoadFromFile(file)` (gamecpp persist_parts.rs; `file` an `FSFileSpec*` or `FSFile*`: the same
/// address) as an `int32_t`.
pub(crate) fn header_load(header: usize, file: usize) -> i32 {
    let (header, file) = (header as *mut std::ffi::c_void, file as *mut std::ffi::c_void);
    crate::gamecpp::persist_parts::ee_gamecpp_hdr_load_from_file(header, file) as i32
}

// ---- the screens' message boxes and questions (LLE/UI round 12: were EEScreens.cpp's shims): ee/EEUIManager.h's
// DisplayMessage and DisplayQuestion, centred, their callbacks Rust's

use crate::gamecpp::server_direct::{error_display, Callback};
use crate::screens::dialog::{EE_SCREENS_DIALOG_MESSAGE, EE_SCREENS_DIALOG_QUESTION};
use crate::screens::question_answers_ffi::{
    answer, EE_SCREENS_QA_BOOT, EE_SCREENS_QA_CE_NO, EE_SCREENS_QA_CE_YES, EE_SCREENS_QA_GO_YES, EE_SCREENS_QA_SAVE_YES,
};
use crate::screens::scratch::{ee_screens_scratch, EeScreensScratch as S};

/// `manager->DisplayQuestion(text, true, data, yes, no)`.
fn question(t: &[u8], data: *mut c_void, yes: Option<Callback>, no: Option<Callback>) {
    error_display(EE_SCREENS_DIALOG_QUESTION, t, data, yes, no, false);
}

/// `gUIManager->DisplayMessage(text, true, NULL, callback, flag)`.
fn message(t: &[u8], callback: Option<Callback>, flag: bool) {
    error_display(EE_SCREENS_DIALOG_MESSAGE, t, core::ptr::null_mut(), callback, None, flag);
}

/// The text of the `UWideString` scratch slot `slot`.
fn scratch_text(slot: S) -> Vec<u8> {
    let mut v = Vec::new();
    crate::screens::str_direct::out_wide(EeScreensShimOut::of(&mut v), crate::screens::str_direct::scratch(slot));
    v
}

/// The plain pointer of the scratch slot `slot`.
fn scratch_ptr(slot: S) -> *mut c_void {
    // SAFETY: a plain slot, sized and aligned for a pointer (zeros until written)
    unsafe {
        *(ee_screens_scratch(slot, core::mem::size_of::<usize>(), core::mem::align_of::<usize>(), None)
            as *const *mut c_void)
    }
}

/// The custom campaign form's no-campaigns message, closed.
unsafe extern "C" fn no_custom_campaigns(form: *mut c_void) {
    // SAFETY: the event's form (the message's data)
    unsafe {
        crate::screens::menus_ffi::ee_screens_event(
            crate::screens::custom_campaign::EE_SCREENS_CC_NONE_FOUND,
            form,
            core::ptr::null_mut(),
        )
    };
}

/// The campaign's open-error message, closed.
unsafe extern "C" fn close_campaign(form: *mut c_void) {
    // SAFETY: as above
    unsafe {
        crate::screens::menus_ffi::ee_screens_event(
            crate::screens::scenario_screens::EE_SCREENS_CS_CLOSE_CALLBACK,
            form,
            core::ptr::null_mut(),
        )
    };
}

/// The settings form's Restore Default question, answered yes.
unsafe extern "C" fn restore_default_yes(form: *mut c_void) {
    // SAFETY: as above
    unsafe {
        crate::screens::menus_ffi::ee_screens_event(
            crate::screens::settings_form::EE_SCREENS_GS_RESTORE_YES,
            form,
            core::ptr::null_mut(),
        )
    };
}

/// The overwrite question, answered no: the pending save dropped (`((EEAction*)object)->Dereference()`).
unsafe extern "C" fn drop_save(object: *mut c_void) {
    // SAFETY: the pending save action (the question's data)
    unsafe { crate::screens::question_answers_ffi::save_release(object) };
}

pub(crate) fn tp_message_none_found(t: EeScreensShimText) {
    message(text(t), Some(no_custom_campaigns), true)
}

pub(crate) fn tp_message_close_campaign(t: EeScreensShimText) {
    message(text(t), Some(close_campaign), true)
}

pub(crate) fn tp_question(form: usize, t: EeScreensShimText) {
    question(text(t), core::ptr::with_exposed_provenance_mut(form), Some(restore_default_yes), None)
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

/// The save's overwrite question: its yes the answer `post`, its no the save dropped.
pub(crate) fn tp_save_question(post: u32, t: EeScreensShimText) {
    let save = scratch_ptr(S::kScratchSaveObject);
    question(text(t), save, answer(EE_SCREENS_QA_SAVE_YES, post), Some(drop_save))
}

/// The lobby's boot question on the slot copy.
pub(crate) fn tp_le_boot_question(t: EeScreensShimText) {
    let copy = scratch_ptr(S::kScratchLobbyBoot);
    question(text(t), copy, answer(EE_SCREENS_QA_BOOT, 0), answer(EE_SCREENS_QA_BOOT, 1))
}

/// The in-game options' questions (`manager->DisplayQuestion(text, true, NULL, <yes>, 0)`).
pub(crate) fn tp_go_question(yes: u32, t: EeScreensShimText) {
    question(text(t), core::ptr::null_mut(), answer(EE_SCREENS_QA_GO_YES, yes), None)
}

/// The campaign editor's questions on its form.
pub(crate) fn tp_ce_question(form: usize, index: u32, t: EeScreensShimText) {
    question(
        text(t),
        core::ptr::with_exposed_provenance_mut(form),
        answer(EE_SCREENS_QA_CE_YES, index),
        answer(EE_SCREENS_QA_CE_NO, index),
    )
}
