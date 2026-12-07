//! `extern "C"` for the scenario editor's main form whole in Rust (`editor_form.rs`): the object
//! `EEUIFScenarioEditor` holds, made, built, called and freed by it, its slots read and set by its accessors, its
//! selection read by `GetSelectedUnit`, and the trigger-only save run by its Ctrl+S event. The shared control ops
//! (below 100) are `ee_screenscpp_sepl` (`Scenario Editor/EESERBUnitTypes.cpp`), the form's own `editor_sefmx.rs`
//! (over `ee_screenscpp_sefmx`, `Scenario Editor/EEUIFScenarioEditor.cpp`).

use core::ffi::c_void;

use crate::screens::editor_form::*;
use crate::screens::editor_players::SeplHost;
use crate::screens::editor_sefmx::{
    cpp, EE_SCREENS_SEFMX_BASE_COPY_DATA, EE_SCREENS_SEFMX_BASE_UPDATE_KEYBOARD, EE_SCREENS_SEFMX_BASE_UPDATE_MOUSE,
};

struct Host;

impl SeplHost for Host {
    fn op(&mut self, op: u32, p: [usize; 3], i: &mut [i32; 4], f: &mut [f32; 4]) -> i32 {
        let p = p.map(|x| x as *mut c_void);
        unsafe {
            if op >= 800 {
                let p = p.map(|x| x as usize);
                if let Some(r) = crate::screens::editor_direct::sefm(op, p, i) {
                    return r;
                }
                crate::screens::editor_sefmx::compose(&mut crate::screens::editor_sefmx::cpp, op, p, i, f)
            } else {
                crate::screens::editor_world::host(op, i, f, |i, f| {
                    crate::screens::editor_direct::sepl(op, p.as_ptr(), i, f)
                })
            }
        }
    }
}

/// The editor form (opaque to C++).
pub struct EeScreensSeForm(EditorForm);

/// The live editor form's object (one at a time: `gUIManager->mScenarioEditorForm`'s `mRust`), NULL without one.
static EDITOR: core::sync::atomic::AtomicPtr<EeScreensSeForm> =
    core::sync::atomic::AtomicPtr::new(core::ptr::null_mut());

/// The live editor form's object (`EEUIFScenarioEditor::mRust`), NULL without one.
pub(crate) fn editor_rust() -> *const EeScreensSeForm {
    EDITOR.load(core::sync::atomic::Ordering::Acquire)
}

/// The form's object over the C++ `EEUIFScenarioEditor` `shell`, empty until `EE_SCREENS_SEFM_BUILD` (the shell
/// stores it first: the build's controls call back into it). Freed by `ee_screens_sefm_free`.
pub fn ee_screens_sefm_new(shell: *mut c_void) -> *mut EeScreensSeForm {
    Box::into_raw(Box::new(EeScreensSeForm(EditorForm::new(shell as usize))))
}

/// `EEUIFScenarioEditor`'s constructor after `UIForm`'s (`shell` the C++ form): its rectangle (0, 0, 1023, 767),
/// the form's object made into `*out` (the build's controls call back into it), built, the civilization builder's
/// points, the music file name `<NONE>`.
///
/// # Safety
/// `out` is the shell's `mRust`.
pub unsafe fn ee_screens_sefm_construct(shell: *mut c_void, out: *mut *mut EeScreensSeForm) {
    construct(&mut crate::screens::editor_sefmx::cpp, shell as usize, || {
        let form = ee_screens_sefm_new(shell);
        unsafe { *out = form };
        EDITOR.store(form, core::sync::atomic::Ordering::Release);
        editors().insert(shell as usize, form as usize);
        unsafe { (*form).0.build(&mut Host) };
    });
}

/// The editor forms' Rust objects by their C++ form (`UIForm*`).
static EDITORS: std::sync::Mutex<std::collections::BTreeMap<usize, usize>> =
    std::sync::Mutex::new(std::collections::BTreeMap::new());

fn editors() -> std::sync::MutexGuard<'static, std::collections::BTreeMap<usize, usize>> {
    EDITORS.lock().unwrap_or_else(|e| e.into_inner())
}

/// The Rust object of the manager's editor form (`gUIManager->GetScenarioEditorForm()->mRust`; NULL without one).
#[cfg(not(test))]
fn manager_editor() -> *const EeScreensSeForm {
    let form = crate::screens::ui_objects::editor_form();
    editors().get(&(form as usize)).copied().unwrap_or(0) as *const EeScreensSeForm
}

/// `gUIManager->GetScenarioEditorForm()->GetSelectUnits()` (the unit tab's selection box; NULL without an editor).
#[cfg(not(test))]
pub(crate) fn manager_editor_select_units() -> usize {
    use crate::screens::editor_form::EE_SCREENS_SEFM_GROUP;
    // SAFETY: the live form's object (or NULL), its unit tab group's tab (or NULL)
    unsafe {
        let group = ee_screens_sefm_get(manager_editor(), EE_SCREENS_SEFM_GROUP + 3); // kEditorTabUnits
        if group == 0 {
            return 0;
        }
        let tab = crate::screens::editor_groups_ffi::ee_screens_segr_tab(group as *const _);
        crate::screens::editor_unit_ffi::ee_screens_seun_handle(
            tab as *const _,
            crate::screens::editor_unit_ffi::EE_SCREENS_SEUN_GET_SELECT_UNITS,
        ) as usize
    }
}

/// `gUIManager->GetScenarioEditorForm()->GetBrushGroup()` (NULL without an editor).
#[cfg(not(test))]
pub(crate) fn manager_editor_brush_group() -> *const crate::screens::editor_seplx::EeScreensSeBrushGroup {
    // SAFETY: the live form's object (or NULL)
    unsafe {
        ee_screens_sefm_get(manager_editor(), crate::screens::editor_form::EE_SCREENS_SEFM_BRUSH_GROUP) as *const _
    }
}

/// The scenario editor form's (`EEUIFScenarioEditor`) members by slot (LLE/UI round 11: once EEUserInterface.cpp's
/// form kind host): its Rust object's; `None` for the slots it does not override (UIForm's run). `f` a rectangle in
/// `UIF4`'s order.
#[cfg(not(test))]
pub(crate) fn editor_slot(form: *mut c_void, slot: ee_ui::formobj::EeUiFormSlot, f: *mut f32) -> Option<isize> {
    use ee_ui::formobj::EeUiFormSlot as S;
    let o = editors().get(&(form as usize)).copied()? as *mut EeScreensSeForm;
    let call = |what: u32, r: *const f32| {
        // SAFETY: the live form's object
        unsafe { ee_screens_sefm_call(o, what, 0, core::ptr::null_mut(), r) as i32 as isize }
    };
    Some(match slot {
        S::UpdateKeyboard => call(EE_SCREENS_SEFM_UPDATE_KEYBOARD_WHOLE, core::ptr::null()),
        S::Open => {
            call(EE_SCREENS_SEFM_OPEN, core::ptr::null());
            0
        }
        S::DrawBackground => {
            // SAFETY: ee_ui_form_virtual's four floats (bottom, left, right, top)
            let r = unsafe { [*f.add(1), *f.add(3), *f.add(2), *f] };
            call(EE_SCREENS_SEFM_DRAW_BACKGROUND, r.as_ptr())
        }
        S::Close => {
            // SAFETY: the live editor form
            unsafe { crate::screens::editor_sefmx::ee_screens_sefm_close(form) };
            0
        }
        S::CopyData => call(EE_SCREENS_SEFM_COPY_DATA_WHOLE, core::ptr::null()),
        S::UpdateMouse => call(EE_SCREENS_SEFM_UPDATE_MOUSE_WHOLE, core::ptr::null()),
        S::Destroy => {
            editors().remove(&(form as usize));
            // SAFETY: made by the constructor, freed once (the form's destructor body)
            unsafe { ee_screens_sefm_free(o) };
            0
        }
        _ => return None,
    })
}

/// The destructor: the events released and the controls deleted (the original's order), the object freed.
///
/// # Safety
/// `form` comes from `ee_screens_sefm_new` (or is NULL) and is not used again.
pub unsafe fn ee_screens_sefm_free(form: *mut EeScreensSeForm) {
    if form.is_null() {
        return;
    }
    unsafe { (*form).0.destroy(&mut Host) };
    let _ = EDITOR.compare_exchange(
        form,
        core::ptr::null_mut(),
        core::sync::atomic::Ordering::AcqRel,
        core::sync::atomic::Ordering::Acquire,
    );
    drop(unsafe { Box::from_raw(form) });
}

/// The form's slot `slot` (`EE_SCREENS_SEFM_*`: a control, an event, a flag, the current tab ...); 0 for none.
///
/// # Safety
/// `form` comes from `ee_screens_sefm_new` (or is NULL).
pub unsafe fn ee_screens_sefm_get(form: *const EeScreensSeForm, slot: u32) -> usize {
    if form.is_null() {
        return 0;
    }
    unsafe { (*form).0.get(slot) }
}

/// The form's slot `slot` set to `value`.
///
/// # Safety
/// `form` comes from `ee_screens_sefm_new` (or is NULL).
pub unsafe fn ee_screens_sefm_set(form: *const EeScreensSeForm, slot: u32, value: usize) {
    if !form.is_null() {
        unsafe { (*form).0.set(slot, value) };
    }
}

/// The selection's size (`index` = -1) or its unit `index`'s id (`EEUnitHandle`'s 0xffffffff past the end).
///
/// # Safety
/// `form` comes from `ee_screens_sefm_new` (or is NULL).
pub unsafe fn ee_screens_sefm_selected(form: *const EeScreensSeForm, index: isize) -> u32 {
    if form.is_null() {
        return if index < 0 { 0 } else { u32::MAX };
    }
    let f = unsafe { &(*form).0 };
    if index < 0 {
        f.selected_count() as u32
    } else {
        f.selected_id(index as usize)
    }
}

/// One of the form's members (`EE_SCREENS_SEFM_BUILD` ...): `a` its number (a flag, the tab's control group | its
/// tab << 8), `p` its object (a unit, a load event, the load text's `UWideString`), `r` its rectangle (four floats or
/// NULL). Returns the member's result (`DrawBackground`'s, the trigger-only save's) or whether the form's own
/// `UpdateKeyboard` / `UpdateMouse` runs.
///
/// # Safety
/// `form` comes from `ee_screens_sefm_new` (or is NULL); `r` is NULL or points at four floats.
pub unsafe fn ee_screens_sefm_call(
    form: *const EeScreensSeForm,
    what: u32,
    a: i32,
    p: *mut c_void,
    r: *const f32,
) -> i32 {
    if form.is_null() {
        return 0;
    }
    let f = unsafe { &(*form).0 };
    let rect: [f32; 4] = if r.is_null() { [0.0; 4] } else { unsafe { core::ptr::read(r as *const [f32; 4]) } };
    let h = &mut Host;
    let p = p as usize;
    match what {
        EE_SCREENS_SEFM_BUILD => f.build(h),
        EE_SCREENS_SEFM_SELECT_TAB => f.select_tab(h, (a & 0xff) as u32, (a >> 8) as usize),
        EE_SCREENS_SEFM_LEAVE_TAB => f.leave_tab(h),
        EE_SCREENS_SEFM_ENTER_FULL_VIEW => f.enter_full_view(h),
        EE_SCREENS_SEFM_LEAVE_FULL_VIEW => f.leave_full_view(h),
        EE_SCREENS_SEFM_EXIT_EDITOR => f.exit_editor(h, a != 0),
        EE_SCREENS_SEFM_STORE_GROUP => f.store_group(h),
        EE_SCREENS_SEFM_RESUME_GROUP => f.resume_group(h),
        EE_SCREENS_SEFM_POST_LOAD_EVENT => f.post_suspended(h, EE_SCREENS_SEFM_POST_40B, p),
        EE_SCREENS_SEFM_POST_SHOW_LOADED => f.post_suspended(h, EE_SCREENS_SEFM_POST_40C, p),
        EE_SCREENS_SEFM_OPEN => f.open(h),
        EE_SCREENS_SEFM_COPY_DATA => f.copy_data(h),
        EE_SCREENS_SEFM_DRAW_BACKGROUND => return f.draw_background(h, rect),
        EE_SCREENS_SEFM_UPDATE_KEYBOARD => return i32::from(f.update_keyboard(h)),
        EE_SCREENS_SEFM_UPDATE_MOUSE => return i32::from(f.update_mouse(h)),
        EE_SCREENS_SEFM_SELECT_UNIT => f.select_unit(h, p),
        EE_SCREENS_SEFM_DESELECT_UNIT => f.deselect_unit(h, p),
        EE_SCREENS_SEFM_DESELECT_FIRST => f.deselect_first(h),
        EE_SCREENS_SEFM_CLEAR_SELECTION => f.clear_selection(h),
        EE_SCREENS_SEFM_SET_GAME_VIEW => f.set_game_view(h, rect, a != 0),
        EE_SCREENS_SEFM_SET_LOAD_TEXT => f.set_load_text(h, p, a == 0),
        EE_SCREENS_SEFM_SAVE_TRIGGERS => return save_triggers(),
        EE_SCREENS_SEFM_COPY_DATA_WHOLE => {
            f.copy_data(h);
            return whole(&mut cpp, f.shell(), true, EE_SCREENS_SEFMX_BASE_COPY_DATA);
        }
        EE_SCREENS_SEFM_UPDATE_KEYBOARD_WHOLE => {
            let own = f.update_keyboard(h);
            return whole(&mut cpp, f.shell(), own, EE_SCREENS_SEFMX_BASE_UPDATE_KEYBOARD);
        }
        EE_SCREENS_SEFM_UPDATE_MOUSE_WHOLE => {
            let own = f.update_mouse(h);
            return whole(&mut cpp, f.shell(), own, EE_SCREENS_SEFMX_BASE_UPDATE_MOUSE);
        }
        _ => {}
    }
    0
}

/// The trigger-only save (Ctrl+S): the scenario saved to ScenarioTriggers.scn, the report written; the open's
/// result.
pub(crate) fn save_triggers() -> i32 {
    EditorForm::save_triggers(&mut Host)
}
