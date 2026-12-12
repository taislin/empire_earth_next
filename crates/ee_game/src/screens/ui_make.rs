//! Allocate game actions, HUD and scenario editor records.

#![cfg(not(test))]
#![allow(clippy::unnecessary_cast)]

use core::ffi::c_void;
use core::mem::offset_of;
use core::ptr::{self, addr_of_mut};

use super::world_form::{self, FormSpec, Slot};

use crate::screens::uit_direct::Rec;

// ---- Layouts ----

/// HUD fields used by game actions and panel updates.
#[repr(C)]
pub(crate) struct RustMainGameForm {
    pub fields: crate::screens::main_form_fields::EeScreensMainFormFields,
    pub objects: crate::screens::main_form_fields::EeScreensMainFormObjects,
}

/// The scenario editor owns the civilization used by the player tab.
#[repr(C)]
pub(crate) struct RustScenarioEditorForm {
    pub civ: ee_sim::units::player_civ::EeGameCivFields,
}

/// Game-owned manager fields used by the UI thread.
#[repr(C)]
pub(crate) struct RustUiManager {
    pub fields: crate::screens::ui_objects::EeScreensUiManagerFields,
}

/// `EEAction` followed by `EeScreensGaFields` (`EEARust` in `ee/EEARust.h`).
#[repr(C)]
struct RustEeAction {
    ref_count: crate::preload_media::EeRefCounter,
    is_undoable: bool,
    class: u8,
}

#[repr(C)]
struct RustEeActionHead {
    action: RustEeAction,
    fields: crate::screens::game_actions::EeScreensGaFields,
}

/// Record offsets for game UI and sim types (replaced `ee_screenscpp_rec_offset`).
pub(crate) fn rec_offset(kind: Rec) -> isize {
    match kind {
        Rec::UiManager => offset_of!(RustUiManager, fields) as isize,
        Rec::MainForm => offset_of!(RustMainGameForm, fields) as isize,
        Rec::MainFormObjects => offset_of!(RustMainGameForm, objects) as isize,
        Rec::Action => offset_of!(RustEeActionHead, fields) as isize,
        Rec::UserInterface | Rec::ButtonObject | Rec::SelectedGroup => 0,
        Rec::ClassName => ee_sim::world::UnitClass::NAME_REC_OFFSET as isize,
    }
}

// ---- Rust-allocated UIEvent, GEFontBitmap, UWideString, and EEScreenCapture shims (UI round 16) ----

/// `EECreateScreenEvent(code)` exported under the old C++ shim name for `gamecpp::server_direct`.
///
/// cbindgen:ignore
pub fn ee_screenscpp_event_new(code: u32) -> *mut c_void {
    crate::screens::cpp_events::screen_event(code, 0, 0)
}

pub(crate) fn mg_hot_key_event_new(button: usize, pressed: bool) -> usize {
    crate::screens::cpp_events::screen_event(
        crate::screens::cpp_events::EE_SCREENS_EV_HOT_KEY,
        button,
        usize::from(pressed),
    ) as usize
}

pub(crate) fn uim_delete_wstring(text: usize) {
    // SAFETY: `text` is NULL or a `UWideString*` allocated by `owned::wstr_new` / `new UWideString`
    unsafe { ee_render::ge::cppobj::owned::wstr_delete(text) };
}

pub(crate) fn uh_post_screen_shot(size: i32, plain: bool) {
    let cap = Box::into_raw(Box::new(crate::gamecpp::render_to::ScreenCapture {
        width: size as i32,
        surface: ptr::null_mut(),
        done: ptr::null_mut(),
        post_game: false,
    })) as usize;
    // SAFETY: `gUserInterface` is the live UI thread
    let ui = crate::gamecpp::globals::get!(gUserInterface) as usize;
    crate::screens::editor_selt_direct::post(ui, 0x41b, cap, usize::from(plain));
}

pub(crate) fn post_cinematic_screen_shot() {
    uh_post_screen_shot(-1, true);
}

pub(crate) fn uim_capture_delete(capture: usize) {
    if capture != 0 {
        // SAFETY: `capture` was allocated by `uh_post_screen_shot`
        drop(unsafe { Box::from_raw(capture as *mut crate::gamecpp::render_to::ScreenCapture) });
    }
}

// ---- Rust-allocated UIForm family, UIManager, and EECBUIListBox (UI round 23) ----

/// Release the game callbacks before dropping the corresponding record.
///
/// # Safety
/// `form` is NULL or a live form allocated by `ui_make`.
pub(crate) unsafe fn drop_form(form: *mut c_void) {
    let Some(state) = world_form::get(form) else { return };
    state.dispatch(Slot::Destroy);
    super::world_stack::forget(form);
    state.unregister();
    // SAFETY: only these constructors register a world form, each with its own ID.
    unsafe {
        match state.id() {
            crate::iced_ui::FORM_MAIN_GAME => drop(Box::from_raw(form as *mut RustMainGameForm)),
            crate::iced_ui::FORM_SCENARIO_EDITOR => {
                let mut boxed = Box::from_raw(form as *mut RustScenarioEditorForm);
                ee_sim::units::player_civ::ee_civ_free(&mut boxed.civ);
            }
            _ => unreachable!("unknown world form"),
        }
    }
}

/// Allocates an `EEUIFMainGame` (`new EEUIFMainGame(manager, *data)`).
pub(crate) fn new_hud(data: FormSpec) -> usize {
    debug_assert_eq!(data.form_id, crate::iced_ui::FORM_MAIN_GAME);
    // SAFETY: zeroed fields/objects match C++ value-initialization
    let form = Box::into_raw(Box::new(unsafe {
        RustMainGameForm { fields: core::mem::zeroed(), objects: core::mem::zeroed() }
    }));
    world_form::register(ptr::NonNull::new(form).unwrap(), data);
    // SAFETY: the newly allocated form is live and registered for event binding.
    unsafe {
        (*form).objects.mBuildWall = crate::screens::placement_ffi::ee_screens_wall_new(false);
        (*form).objects.mBuildGate = crate::screens::placement_ffi::ee_screens_gate_new(false);
        super::main_form_fields::ee_screens_main_form_fields(form.cast(), addr_of_mut!((*form).fields));
    }
    super::main_form_ffi::construct(form.cast());
    form as usize
}

/// Allocates an `EEUIFScenarioEditor` and stores it in `manager->mScenarioEditorForm`.
pub(crate) fn um_new_editor(manager: usize) {
    let form =
        Box::into_raw(Box::new(RustScenarioEditorForm { civ: ee_sim::units::player_civ::EeGameCivFields::default() }));
    world_form::register(
        ptr::NonNull::new(form).unwrap(),
        FormSpec { form_id: crate::iced_ui::FORM_SCENARIO_EDITOR, ..FormSpec::default() },
    );
    // SAFETY: the new editor record and its owning manager are live.
    unsafe {
        (*form).civ.mName = ee_sim::wide_text::WideText::new();
        crate::civilization::ee_gamecpp_civ_init(addr_of_mut!((*form).civ).cast());
        crate::screens::editor_form_ffi::construct_editor(form.cast());
        (*(manager as *mut RustUiManager)).fields.mScenarioEditorForm = form.cast();
    }
}

/// Deletes `manager->GetScenarioEditorForm()`.
pub(crate) fn um_delete_editor(manager: usize) {
    // SAFETY: `manager` is a live `RustUiManager`
    let editor = unsafe { (*(manager as *const RustUiManager)).fields.mScenarioEditorForm };
    // SAFETY: `editor` is NULL or a live `RustScenarioEditorForm`
    unsafe { drop_form(editor) };
}

/// Allocate the UI manager and register it before the first form opens.
pub(crate) fn ui_manager_new() -> *mut c_void {
    // SAFETY: zeroed fields are initialized by `ee_screens_ui_manager_new`
    let mgr = Box::into_raw(Box::new(unsafe { RustUiManager { fields: core::mem::zeroed() } }));
    // SAFETY: the newly allocated manager is live until ui_manager_delete.
    unsafe {
        super::world_stack::reset();
        crate::screens::ui_manager_ffi::ee_screens_ui_manager_new(addr_of_mut!((*mgr).fields));
    }
    mgr.cast()
}

/// Deletes a Rust-allocated `UIManager` (`delete gUIManager`).
///
/// # Safety
/// `mgr` is NULL or a live `RustUiManager` from `ui_manager_new`.
pub(crate) unsafe fn ui_manager_delete(mgr: *mut c_void) {
    if mgr.is_null() {
        return;
    }
    // SAFETY: `mgr` is a live `RustUiManager`
    unsafe {
        let m = mgr as *mut RustUiManager;
        drop_form((*m).fields.mScenarioEditorForm);
        crate::screens::ui_objects::ee_screens_ui_manager_fields_drop(&mut *addr_of_mut!((*m).fields));
        ee_audio::sound::menu_music::release(crate::gamecpp::globals::get!(gSoundManager) as usize);
        drop_form(super::world_stack::form_by_id(crate::iced_ui::FORM_MAIN_GAME));
        super::world_stack::reset();
        // World forms release their private copies before the shared database bindings.
        crate::screens::hotkeyobj::delete_all();
        drop(Box::from_raw(m));
    }
}
