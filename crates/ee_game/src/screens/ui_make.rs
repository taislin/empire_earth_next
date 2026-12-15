//! Allocate game actions, HUD and scenario editor records.

#![cfg(not(test))]
#![allow(clippy::unnecessary_cast)]

use core::ffi::c_void;
use core::ptr;

use super::world_form::{self, FormSpec, Slot};

pub(super) use super::main_form_fields::RustMainGameForm;

// ---- Rust-allocated UIEvent, GEFontBitmap, UWideString, and EEScreenCapture shims (UI round 16) ----

/// `EECreateScreenEvent(code)` exported under the old C++ shim name for `gamecpp::server_direct`.
///
/// cbindgen:ignore
pub fn ee_screenscpp_event_new(code: u32) -> usize {
    crate::screens::cpp_events::screen_event(code, 0, 0)
}

pub(crate) fn mg_hot_key_event_new(button: usize, pressed: bool) -> usize {
    crate::screens::cpp_events::screen_event(
        crate::screens::cpp_events::EE_SCREENS_EV_HOT_KEY,
        button,
        usize::from(pressed),
    )
}

pub(crate) fn uim_delete_wstring(text: usize) {
    if text != 0 {
        crate::gamecpp::str_free(text);
    }
}

pub(crate) fn uh_post_screen_shot(size: i32, plain: bool) {
    if let Some(ui) = super::ui_objects::ui().filter(|ui| ui.mThread.is_some()) {
        let id = crate::gamecpp::render_to::ScreenCapture::request(size);
        if ui.post(0x41b, id as *mut c_void, usize::from(plain) as *mut c_void, true) != 0 {
            crate::gamecpp::render_to::ScreenCapture::remove(id);
        }
    }
}

pub(crate) fn post_cinematic_screen_shot() {
    uh_post_screen_shot(-1, true);
}

pub(crate) fn uim_capture_delete(capture: usize) {
    crate::gamecpp::render_to::ScreenCapture::remove(capture);
}

// ---- Rust-allocated UIForm family, UIManager, and EECBUIListBox (UI round 23) ----

/// Only the registered allocation can be destroyed, even during a recursive callback.
pub(crate) fn drop_form(form: *mut c_void) {
    let Some(state) = world_form::get(form) else { return };
    if !state.begin_destroy() {
        return;
    }
    let form = ptr::with_exposed_provenance_mut::<c_void>(state.address());
    state.dispatch(Slot::Destroy);
    super::world_stack::forget(form);
    state.unregister();
    if state.id() == crate::iced_ui::FORM_MAIN_GAME {
        super::main_form_fields::remove_objects(state.address());
    }
}

pub(crate) fn new_hud(
    data: FormSpec,
    owner: &'static crate::sim_world::WorldCell,
    session: std::sync::Arc<ee_sim::world::game_hooks::SharedWorld>,
) -> usize {
    let form = world_form::register_hud(data, owner, session);
    super::main_form_ffi::construct(form);
    form as usize
}

/// Allocates an `EEUIFScenarioEditor` and stores it in `manager->mScenarioEditorForm`.
pub(crate) fn um_new_editor(manager: usize) {
    let Some(owner) = super::ui_objects::manager_for(manager) else { return };
    let mut editor = crate::civilization::EeGameCivFields::default();
    crate::civilization::ee_gamecpp_civ_init(&mut editor);
    let form = world_form::register_editor(editor);
    super::editor_form_ffi::construct_editor(form, owner.owner, owner.session.clone());
    if let Some(fields) = super::ui_objects::manager_for(manager) {
        fields.set_editor_form(form);
    } else {
        // Construction may reenter teardown. Do not attach to a replacement manager.
        drop_form(form);
    }
}

/// Deletes `manager->GetScenarioEditorForm()`.
pub(crate) fn um_delete_editor(manager: usize) {
    drop_form(super::obj_direct::um_editor_form(manager) as *mut c_void);
}

/// Allocate the UI manager and register it before the first form opens.
pub(crate) fn ui_manager_new(
    owner: &'static crate::sim_world::WorldCell,
    session: std::sync::Arc<ee_sim::world::game_hooks::SharedWorld>,
) -> *mut c_void {
    super::world_stack::reset();
    super::ui_manager_ffi::new_manager(owner, session).cast()
}

/// Retain the manager across editor and HUD teardown. The global was already taken.
pub(crate) fn ui_manager_delete(mgr: *mut c_void) {
    let Some(manager) = super::ui_objects::manager_for(mgr as usize) else { return };
    um_delete_editor(mgr as usize);
    super::ui_objects::forget_manager(&manager);
    ee_audio::sound::menu_music::release(crate::gamecpp::globals::get!(gSoundManager) as usize);
    drop_form(super::world_stack::form_by_id(crate::iced_ui::FORM_MAIN_GAME));
    super::world_stack::reset();
    // World forms release their private copies before the shared database bindings.
    crate::screens::hotkeyobj::delete_all();
}
