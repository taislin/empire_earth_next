//! The UI thread's calls on Rust-backed objects answered here (LLE/UI round 13, fork U2): the calls of
//! [`Cpp`](crate::screens::game_cpp::Cpp) marked `= tk_direct::name` in game_cpp.rs, each a one-statement C++ shim of
//! `EEUserInterface.cpp` whose statement landed on an object whose state is Rust's:
//!
//! - a toolkit control (`UITextLabel`, `UIButton`, `UIComboBox`, `UIBitmap`): its Rust object through
//!   [`ee_ui::direct`], the once-virtual members through its kind's slots ([`ee_ui::ctlslots`]);
//! - `gMouse` (its record, `EeRtsMouseFields`) and `gUnitPicker` (gamecpp picker.rs);
//! - the sound manager (ee_audio's, through the UI manager).
//!
//! As the toolkit's direct calls do, an unknown or NULL control answers 0 (or does nothing) where the C++ would have
//! crashed.
#![cfg_attr(test, allow(dead_code))]

use core::ffi::c_void;

use ee_ui::buttonobj::EeUiButtonCall as B;
use ee_ui::comboobj::EeUiComboCall as Co;
use ee_ui::controlobj::{EeUiControlCall as C, EeUiControlSlot as Slot};
use ee_ui::ctlslots::slot_long;
use ee_ui::direct::{self, Cpp};

use crate::screens::game_cpp::{EeScreensShimText, EeScreensShimULongOut};
use crate::screens::hud_direct::{differs, label_set_text, label_text, wide_bytes, BoxCallHead, CppWide, FormCallHead};
use crate::screens::hud_fields::{EeScreensStatusBarFields as SbaF, EeScreensUpgradeCallObjects};
use crate::screens::scratch::EeScreensScratch as S;
use crate::screens::uit_direct::{box_control, with_rec};

fn ui(p: usize) -> Cpp {
    p as Cpp
}

/// A shim's text (its bytes as handed over).
fn text(t: EeScreensShimText) -> &'static [u8] {
    if t.ptr.is_null() || t.len == 0 {
        &[]
    } else {
        // SAFETY: a shim's text lives for the call it is handed to
        unsafe { core::slice::from_raw_parts(t.ptr, t.len) }
    }
}

// ---- the toolkit's controls

/// `UIButton::SetText(UWideString(text), font)`.
fn button_text(c: Cpp, text: &[u8], font: usize) {
    let mut w = CppWide::from_bytes(text);
    direct::button_call(c, B::SetText, &w as *const CppWide as isize, font as isize);
    // SAFETY: made here; the button copied it
    unsafe { w.free() };
}

/// `UITextLabel::SetText(*w)` of a live `UWideString`.
fn label_set_wide(c: Cpp, w: *const CppWide) {
    // SAFETY: the caller's live string
    label_set_text(c, &unsafe { wide_bytes(w) });
}

/// `UIComboBox::AppendLine(UWideString(text))`.
fn combo_append(c: Cpp, text: &[u8]) {
    crate::screens::editor_direct::combo_append(c, text);
}

/// The control's `CopyData()` / `DrawTextA()` (its kind's slot).
fn slot(c: usize, which: Slot) -> i64 {
    slot_long(ui(c), which) as i32 as i64
}
pub(crate) fn upb_label_copy_data(label: usize) -> i64 {
    slot(label, Slot::CopyData)
}
pub(crate) fn upb_label_draw_text(label: usize) -> i64 {
    slot(label, Slot::DrawText)
}
fn sba_icon(bar: usize) -> usize {
    with_rec!(bar, StatusBar, SbaF, |r| r.mIcon) as usize
}
pub(crate) fn sba_icon_copy_data(bar: usize) -> i64 {
    slot(sba_icon(bar), Slot::CopyData)
}
pub(crate) fn sba_icon_draw_text(bar: usize) -> i64 {
    slot(sba_icon(bar), Slot::DrawText)
}

// ---- the status box's value labels (the call record's held text)

fn box_text(call: usize) -> Vec<u8> {
    // SAFETY: the shim's contract: a live EEUIFMGStatusBoxCall
    unsafe { wide_bytes(&(*(call as *const BoxCallHead)).text) }
}
/// `SBBAR(call, ctl)->mValue` / `mValue2`.
fn sb_value(call: usize, ctl: i64, second: bool) -> Cpp {
    let bar = box_control(call, ctl);
    with_rec!(bar, StatusBar, SbaF, |r| if second { r.mValue2 } else { r.mValue }) as Cpp
}
pub(crate) fn sb_value_differs(call: usize, ctl: i64) -> bool {
    differs(&box_text(call), &label_text(sb_value(call, ctl, false)))
}
pub(crate) fn sb_value2_differs(call: usize, ctl: i64) -> bool {
    differs(&box_text(call), &label_text(sb_value(call, ctl, true)))
}
pub(crate) fn sb_set_value(call: usize, ctl: i64) {
    label_set_text(sb_value(call, ctl, false), &box_text(call));
}
pub(crate) fn sb_set_value2(call: usize, ctl: i64) {
    label_set_text(sb_value(call, ctl, true), &box_text(call));
}

// ---- the improvement button's cost and help labels (`EEUIBUpgradeCall`: its pointers, then the held text)

#[repr(C)]
struct UpCallHead {
    o: EeScreensUpgradeCallObjects,
    text: CppWide,
}
fn up_call<'a>(call: usize) -> &'a UpCallHead {
    // SAFETY: the shim's contract: a live EEUIBUpgradeCall
    unsafe { &*(call as *const UpCallHead) }
}
fn cost_label(call: usize) -> Cpp {
    let button = up_call(call).o.mButton as usize;
    with_rec!(button, Upgrade, crate::screens::hud_fields::EeScreensUpgradeFields, |r| r.mCostLabel) as Cpp
}
/// `mCostLabel != NULL && *mOut != mCostLabel->GetText(0)`.
pub(crate) fn upx_cost_differs(call: usize, _a: i64, _b: i64) -> i64 {
    let label = cost_label(call);
    // SAFETY: the call's live out text
    let out = unsafe { wide_bytes(up_call(call).o.mOut as *const CppWide) };
    (!label.is_null() && differs(&out, &label_text(label))) as i64
}
pub(crate) fn upx_cost_set(call: usize, _a: i64, _b: i64) {
    label_set_wide(cost_label(call), up_call(call).o.mOut as *const CppWide);
}
pub(crate) fn up_help_label_set(label: usize, call: usize) {
    label_set_wide(ui(label), &up_call(call).text);
}

// ---- the message box

pub(crate) fn dlg_message_text(label: usize) {
    label_set_wide(ui(label), crate::screens::dialog_inputs_ffi::ee_screens_dlg_message() as *const CppWide);
}
/// The button's text: the dialog's scratch text in Tahoma 12.
pub(crate) fn dlg_button_set_text(button: usize) {
    let w = crate::screens::str_direct::scratch_handle(S::kScratchDialogText);
    let font = crate::gamecpp::globals::get!(gFontTahoma12) as isize;
    direct::button_call(ui(button), B::SetText, w as isize, font);
}

// ---- the shells' and the labels' texts

pub(crate) fn shell_button_set_text(control: usize, t: EeScreensShimText, font: usize) {
    button_text(ui(control), text(t), font);
}
pub(crate) fn shell_combo_append(control: usize, t: EeScreensShimText) {
    combo_append(ui(control), text(t));
}
pub(crate) fn sh_combo_append_text(control: usize) {
    // SAFETY: the slot's live string
    let t = unsafe { wide_bytes(crate::screens::str_direct::scratch_handle(S::kScratchShText)) };
    combo_append(ui(control), &t);
}
/// `label->AppendText(*text)`: `SetText(text, false)`.
pub(crate) fn label_append_wide(label: usize, w: usize) {
    // SAFETY: the caller's live string
    let t = direct::c_text(&unsafe { wide_bytes(w as *const CppWide) });
    direct::label_call(ui(label), ee_ui::labelobj::EeUiLabelCall::SetText, t.as_ptr() as isize, 0);
}

// ---- the unit hack's object list (the main game form's kMainGameTempObjectList combo box)

fn uh_objects(form: usize) -> Cpp {
    direct::control(ui(form), crate::screens::ui_ids::EEMainGameControl::kMainGameTempObjectList as u32)
}
/// `kControlTriggerSelectionChanged`.
const TRIGGER_SELECTION_CHANGED: isize = 1003;
pub(crate) fn uh_combo_append(form: usize, line: EeScreensShimText) {
    combo_append(uh_objects(form), text(line));
}
pub(crate) fn uh_combo_trigger(form: usize) -> usize {
    direct::control_call(uh_objects(form), C::TriggerEvent, TRIGGER_SELECTION_CHANGED, 0) as usize
}
pub(crate) fn uh_combo_set_trigger(form: usize, event: usize) {
    direct::control_call(uh_objects(form), C::SetTrigger, TRIGGER_SELECTION_CHANGED, event as isize);
}
pub(crate) fn uh_combo_select_first(form: usize) {
    direct::combo_call(uh_objects(form), Co::SetCurrentSelection, 0, 0);
}
pub(crate) fn uh_combo_clear(form: usize) {
    direct::combo_call(uh_objects(form), Co::DeleteAllEntries, 0, 0);
}
/// `GetCurrentSelection(*selection)`.
pub(crate) fn uh_combo_selection(form: usize, selection: EeScreensShimULongOut) {
    if let Some(s) = direct::combo_call(uh_objects(form), Co::Selection, 0, 0) {
        // SAFETY: the out number of the call
        unsafe { *selection.0 = s as u32 };
    }
}

// ---- gMouse, gUnitPicker, the sound manager

/// `gMouse->SetBounds(GERectangle(left, top, right, bottom))`: the bounds kept, the position clamped to them.
pub(crate) fn mouse_set_bounds(left: f32, top: f32, right: f32, bottom: f32) {
    let m = crate::gamecpp::records::g_mouse_rts();
    m.mBounds = ee_base::math::types::GeRectangle { left, top, right, bottom };
    ee_render::gfx::ffi::ee_gfx_mouse_clamp(&mut m.mPosition, &m.mBounds);
}

/// `gUnitPicker.PickUnit(GE2DPoint(x, y), flags)`: the unit under the point, referenced (0 if none).
fn pick_at(x: f32, y: f32, flags: u32) -> usize {
    let p = [x, y];
    // SAFETY: the live picker and a readable point
    unsafe {
        crate::gamecpp::picker::ee_gamecpp_picker_pick(
            crate::gamecpp::picker::unit_picker() as *mut c_void,
            p.as_ptr(),
            flags as i32,
            true,
        ) as usize
    }
}
/// The same at `gMouse->mPosition`.
pub(crate) fn pick_at_mouse(flags: u32) -> usize {
    let p = crate::gamecpp::records::g_mouse_rts().mPosition;
    pick_at(p.x, p.y, flags)
}
pub(crate) fn su_pick() -> usize {
    pick_at_mouse(0)
}
/// `R(rec)->mPicked = gUnitPicker.PickUnit(gMouse->mPosition, 0)`.
pub(crate) fn mf_pick(rec: usize) -> usize {
    let u = pick_at_mouse(0);
    // SAFETY: the host's live call record
    unsafe { (*(rec as *mut FormCallHead)).o.mPicked = u as *mut c_void };
    u
}
pub(crate) fn md_pick(rec: usize, x: f32, y: f32) -> bool {
    let u = pick_at(x, y, 0);
    // SAFETY: the host's live call record
    unsafe { (*(rec as *mut FormCallHead)).o.mPicked = u as *mut c_void };
    u != 0
}
/// `CR(ctx)->mTarget = gUnitPicker.PickUnit(gMouse->mPosition, flags)`.
pub(crate) fn cur_pick(ctx: usize, flags: u32) {
    let u = pick_at_mouse(flags);
    // SAFETY: the cursor's live read record
    unsafe { (*(ctx as *mut crate::screens::hud_direct::EeScreensCursorRead)).target = u as *mut c_void };
}

/// The icon bar's sound in slot `slot` (a sound manager id) played.
pub(crate) fn ib_sound(p: usize, slot: u32) {
    crate::screens::civ_direct::cbh_sound_play(crate::screens::uit_direct::shell_slot(p, slot) as u32);
}

// ---- the HUD controls' host cases (`ee_screenscpp_hud_ctl`, EEUIRustControl::HostOp)

/// `ee_screenscpp_hud_ctl`'s cases on the mouse, the game window, the viewport, the picker and a unit's reference,
/// answered here; `None` for the C++ host's other cases.
pub(crate) fn hud_op(ctl: *mut c_void, op: u32, a: i64, f: &[f32]) -> Option<i64> {
    use crate::screens::command_units::{EE_SCREENS_CU_PICK, EE_SCREENS_CU_UNIT_RELEASE};
    use crate::screens::hud_ctl::{
        EE_SCREENS_HC_MOUSE_BOUNDS, EE_SCREENS_HC_MOUSE_BOUNDS_WINDOW, EE_SCREENS_HC_VIEW_HAS_MOUSE,
        EE_SCREENS_HC_WINDOW_WIDTH,
    };
    let window = |height: bool| crate::screens::obj_direct::window_size(height);
    Some(match op {
        EE_SCREENS_HC_MOUSE_BOUNDS => {
            mouse_set_bounds(f[0], f[1], f[2], f[3]);
            0
        }
        EE_SCREENS_HC_MOUSE_BOUNDS_WINDOW => {
            mouse_set_bounds(0.0, 0.0, window(false) as f32, window(true) as f32);
            0
        }
        EE_SCREENS_HC_WINDOW_WIDTH => window(false) as i64,
        EE_SCREENS_HC_VIEW_HAS_MOUSE => {
            let v = ee_render::gfx::input_views::main_viewport().map(|v| v.view_rectangle).unwrap_or_default();
            let form = direct::with_fields(ctl, |r| r.mForm).unwrap_or(core::ptr::null_mut());
            let p = direct::form_call(form, ee_ui::formobj::EeUiFormCall::MouseLocation, 0, 0) as *const f32;
            if p.is_null() {
                return Some(0);
            }
            // SAFETY: the Rust form's GE2DPoint (two floats), live with the form
            let (x, y) = unsafe { (*p, *p.add(1)) };
            (x >= v.left && x <= v.right && y >= v.top && y <= v.bottom) as i64
        }
        EE_SCREENS_CU_PICK => pick_at_mouse(0) as i64,
        EE_SCREENS_CU_UNIT_RELEASE => {
            crate::gamecpp::unit_dereference(a as usize as _);
            0
        }
        _ => return None,
    })
}

// ---- the shells' host cases (`ee_screenscpp_shell`)

/// `ee_screenscpp_shell`'s cases on a toolkit combo box, slider, label or button, the mouse, the sound manager and
/// the world's current player, answered here; `None` for the C++ host's other cases.
pub(crate) fn shell_case(c: usize, op: u32, a: i64, b: i64, f: &[f32; 4]) -> Option<i64> {
    use crate::screens::shells::{
        EE_SCREENS_SH_DELETE_ALL, EE_SCREENS_SH_LABEL_NUMBER, EE_SCREENS_SH_SET_SELECTION, EE_SCREENS_SH_SLIDER_MAX,
        EE_SCREENS_SH_SLIDER_VALUE,
    };
    use crate::screens::shells_editor::EE_SCREENS_SH_BUTTON_TEXT_BYTES;
    use crate::screens::shells_paint::EE_SCREENS_SH_MOUSE_BOUNDS;
    use crate::screens::shells_saved::{EE_SCREENS_SH_SG_PLAY, EE_SCREENS_SH_SG_PLAYER};
    use ee_ui::sliderobj::EeUiSliderCall as Sl;
    let c = ui(c);
    Some(match op {
        EE_SCREENS_SH_SET_SELECTION => {
            direct::combo_call(c, Co::SetCurrentSelection, a as u32 as isize, 0);
            0
        }
        EE_SCREENS_SH_DELETE_ALL => {
            direct::combo_call(c, Co::DeleteAllEntries, 0, 0);
            0
        }
        EE_SCREENS_SH_SLIDER_VALUE => direct::slider_call(c, Sl::CurrentRangeValue, 0, 0).unwrap_or(0) as u32 as i64,
        EE_SCREENS_SH_SLIDER_MAX => direct::slider_call(c, Sl::MaxRange, 0, 0).unwrap_or(0) as i32 as i64,
        // the form's control by id, a label: SetText(long)
        EE_SCREENS_SH_LABEL_NUMBER => {
            let form = direct::with_fields(c, |r| r.mForm).unwrap_or(core::ptr::null_mut());
            let label = direct::form_call(form, ee_ui::formobj::EeUiFormCall::ControlById, a as u32 as isize, 0);
            crate::screens::hud_direct::label_set_long(label as Cpp, b as i32);
            0
        }
        EE_SCREENS_SH_BUTTON_TEXT_BYTES => {
            // SAFETY: the caller's C string
            let t = unsafe { direct::c_bytes(a as *const c_void) };
            button_text(c, &t, b as usize);
            0
        }
        EE_SCREENS_SH_MOUSE_BOUNDS => {
            mouse_set_bounds(f[0], f[1], f[2], f[3]);
            0
        }
        EE_SCREENS_SH_SG_PLAY => {
            crate::screens::civ_direct::cbh_sound_play(a as u32);
            0
        }
        EE_SCREENS_SH_SG_PLAYER => crate::screens::es_direct::current_player() as i64,
        _ => return None,
    })
}

// ---- the campaign map background's load (backgrounds_calls.rs `load_map`): its file, search path, surfaces and
// cells. The background is its toolkit record (`UIBackground` derives from `EeUiBackgroundFields` alone), the file
// specs and paths their ee_base records (fs_direct.rs), the screen and the rasterizer their ee_render objects; the
// image's attributes and load stay the C++ shims' (GESurface's file host).

use ee_render::ge::texobj::EeGeSurfaceDescription as SurfDesc;
use ee_ui::bgobj::{ee_ui_bg_call, EeUiBackgroundFields as BgF, EeUiBgCall as Bg};

fn bg(b: usize) -> *mut BgF {
    b as *mut BgF
}
/// A plain scratch slot (`&EEScratch<T>(slot)`, zeros until written).
fn scratch<'a, T>(s: S) -> &'a mut T {
    // SAFETY: the slot's storage, sized and aligned for `T`, a plain type; the UI thread's
    unsafe {
        &mut *(crate::screens::scratch::ee_screens_scratch(
            s,
            core::mem::size_of::<T>(),
            core::mem::align_of::<T>(),
            None,
        ) as *mut T)
    }
}
fn mb_directory() -> *mut ee_base::fs::spec::EeFsSpec {
    crate::screens::fs_direct::spec_slot(S::kScratchMBDirectory)
}
/// The background's texture file name (`GetTextureFileName()`).
fn mb_name(b: usize) -> Vec<u8> {
    // SAFETY: the live background's record; its name NULL or NUL-terminated
    unsafe { direct::c_bytes((*bg(b)).mName as *const c_void) }
}
/// `EEOpenSaveGameFile(GetTextureFileName(), "", EEScratch<FSFileSpec*>(kScratchMBFile))`.
pub(crate) fn mb_open_save_game_file(b: usize) -> i64 {
    open_save_game_file(&mb_name(b))
}
/// `EEOpenSaveGameFile(name, "", EEScratch<FSFileSpec*>(kScratchMBFile))`.
fn open_save_game_file(name: &[u8]) -> i64 {
    use crate::screens::ui15a_direct::ee_screenscpp_open_save_game_file;
    let t = |t: &[u8]| EeScreensShimText { ptr: t.as_ptr(), len: t.len() };
    // SAFETY: the texts for the call; the slot holds the found spec
    unsafe { ee_screenscpp_open_save_game_file(t(name), t(b""), scratch::<usize>(S::kScratchMBFile)) as i64 }
}
/// The directory spec reset to `FSFileSpec()`, its volume and directory the startup path's.
pub(crate) fn mb_directory_reset() {
    crate::screens::fs_direct::spec_reset(mb_directory());
}
pub(crate) fn mb_directory_volume() {
    crate::screens::fs_direct::set_volume_startup(mb_directory());
}
pub(crate) fn mb_directory_directory() {
    crate::screens::fs_direct::set_directory_startup(mb_directory(), b"");
}
/// `path->AddDirectory(directory, true)`.
pub(crate) fn mb_path_add(path: usize) {
    crate::screens::fs_direct::path_add_directory(path, mb_directory() as usize);
}
/// `path->FindFile(GetTextureFileName(), EEScratch<FSFileSpec*>(kScratchMBFile))`.
pub(crate) fn mb_path_find(path: usize, b: usize) -> i64 {
    path_find(path, &mb_name(b))
}
/// `path->FindFile(name, EEScratch<FSFileSpec*>(kScratchMBFile))`.
fn path_find(path: usize, name: &[u8]) -> i64 {
    use ee_base::fs::spec::EeFsString;
    let name = direct::c_text(name);
    let mut n = EeFsString::blank();
    // SAFETY: a live FSPath (the counted head, then its Rust path); a record to initialise, a C string; the slot
    unsafe {
        ee_base::ustring::ee_ustring_init_text(n.us(), name.as_ptr().cast::<core::ffi::c_char>());
        let r = ee_base::fs::path_obj::ee_fs_path_find_file(
            ee_render::ge::cppobj::counted::<ee_base::fs::path_obj::EeFsPath>(path),
            &n,
            scratch::<*mut ee_base::fs::spec::EeFsSpec>(S::kScratchMBFile),
            core::ptr::null_mut(),
        );
        n.free();
        r as i64
    }
}
/// The found file's name ends in ".png" (case blind).
pub(crate) fn mb_is_png() -> bool {
    let file = *scratch::<*mut ee_base::fs::spec::EeFsSpec>(S::kScratchMBFile);
    // SAFETY: the live found spec
    let name = unsafe { (*file).file.bytes() };
    name.len() >= 4 && name[name.len() - 4..].eq_ignore_ascii_case(b".png")
}
/// Keeps the loaded image on the background as a picture for the iced UI (`mPicture`): the found file's bytes (the
/// toolkit's own image source: the saved game's resource or the file on the search path), decoded once here.
pub(crate) fn mb_keep_picture(b: usize) {
    let file = *scratch::<*mut ee_base::fs::spec::EeFsSpec>(S::kScratchMBFile) as usize;
    let picture = ee_base::fs::spec::read_spec_bytes(file)
        .and_then(|(_, bytes)| crate::iced_ui::scenario_intro::decode_backdrop_bytes(&bytes));
    direct::with_background_mut(bg(b).cast(), |r| {
        r.mPicture = picture.map(|h| Box::new(h) as Box<dyn core::any::Any + Send + Sync>);
    });
}
/// The map picture `name` (a model-backed screen's backdrop: it has no background object), found as
/// `EEUIBMapBackground::LoadBackground` finds its file (the saved game's resources, else the startup path) and decoded
/// once, as [`mb_keep_picture`] decodes it; None when it is not found or does not decode.
pub(crate) fn map_picture(name: &[u8]) -> Option<crate::iced_ui::theme::MapBackdrop> {
    use crate::screens::obj_direct;
    obj_direct::mb_file_clear();
    mb_directory_reset();
    let mut found = open_save_game_file(name) == 0;
    if !found {
        mb_directory_volume();
        mb_directory_directory();
        let path = crate::screens::fs_direct::path_new();
        mb_path_add(path);
        found = path_find(path, name) == 0;
        obj_direct::ref_release(path);
    }
    let file = *scratch::<*mut ee_base::fs::spec::EeFsSpec>(S::kScratchMBFile) as usize;
    let picture = if found {
        ee_base::fs::spec::read_spec_bytes(file)
            .and_then(|(_, bytes)| crate::iced_ui::scenario_intro::decode_backdrop_bytes(&bytes))
    } else {
        None
    };
    if obj_direct::mb_file() {
        mb_file_delete();
    }
    picture
}
/// Drops the background's kept picture (a load starting again).
pub(crate) fn mb_forget_picture(b: usize) {
    direct::with_background_mut(bg(b).cast(), |r| r.mPicture = None);
}
/// `FSDeleteFile(EEScratch<FSFileSpec*>(kScratchMBFile))`.
pub(crate) fn mb_file_delete() {
    crate::screens::fs_direct::spec_delete(*scratch::<usize>(S::kScratchMBFile));
}

/// The active rasterizer's screen state on the UI manager's screen.
fn with_mb_rast<R>(f: impl FnOnce(&mut ee_render::ge::rastobj::EeGeRastScreen) -> R) -> R {
    let screen = direct::manager_call(
        direct::manager_of(core::ptr::null_mut()),
        ee_ui::managerobj::EeUiManagerCall::Screen,
        0,
        0,
        0,
    );
    f(crate::rts::ge_direct::rs(ee_render::ge::rastobj::ee_ge_rast_active() as usize, screen as u32))
}
pub(crate) fn mb_secondary_surface() -> usize {
    with_mb_rast(|r| r.secondary_surface as usize)
}
pub(crate) fn mb_screen() -> usize {
    with_mb_rast(|r| r.screen as usize)
}
/// `screen->CreateSurface(description, &surface)` from the scratch description into the scratch surface.
fn create_surface(screen: usize, description: S, surface: S) -> i64 {
    let d = scratch::<SurfDesc>(description) as *mut SurfDesc as *const c_void;
    crate::rts::ge_direct::screen_create_surface(screen, d, scratch::<*mut c_void>(surface)) as i64
}
pub(crate) fn mb_create_image(screen: usize) {
    create_surface(screen, S::kScratchMBDescription, S::kScratchMBImage);
}
pub(crate) fn mb_create_cell(screen: usize) -> i64 {
    create_surface(screen, S::kScratchMBCellDescription, S::kScratchMBCell)
}
/// `screen->GetTextureManager()->MakeTexture(cell)` (the screen's first member the manager, the manager's its Rust
/// object).
pub(crate) fn mb_make_texture(screen: usize) -> usize {
    // SAFETY: a live GEScreen and its texture manager; the scratch cell surface
    unsafe {
        let manager = *(screen as *const *const *mut ee_render::ge::texobj::EeGeTextureManager);
        ee_render::ge::texobj::ee_ge_texman_make(*manager, *scratch::<*mut c_void>(S::kScratchMBCell)) as usize
    }
}
/// The background's call `call` (`UIBackground::Call`, `row` in the floats' first's bits).
fn bg_call(b: usize, call: Bg, a: isize, c: isize, row: u32) {
    let mut f = [f32::from_bits(row), 0.0, 0.0, 0.0];
    // SAFETY: the live background's record; four floats
    unsafe { ee_ui_bg_call(bg(b), call, a, c, f.as_mut_ptr()) };
}
pub(crate) fn mb_columns_rows(b: usize, columns: u32, rows: u32) {
    bg_call(b, Bg::BFullSetGrid, columns as isize, rows as isize, 0);
}
pub(crate) fn mb_cell_texture_set(b: usize, texture: usize, column: u32, row: u32) {
    bg_call(b, Bg::BFullSetBitmapTexture, texture as isize, column as isize, row);
}
/// `SetTextureDescription({cell's volatility, 0, the game's bit depth, 0, cell's 3D, cell's transparency, alpha,
/// mip maps, the texture pack})`.
pub(crate) fn mb_texture_description(b: usize) {
    let cell = *scratch::<SurfDesc>(S::kScratchMBCellDescription);
    let depth = crate::gamecpp::records::settings().mGameBitDepth;
    // SAFETY: the live background's record
    unsafe {
        (*bg(b)).mTextureDescription = ee_ui::bgobj::EeUiTextureDescription {
            mSurfaceVolatility: cell.surface_volatility,
            mFrameFormat: 0,
            mPixelDepth: depth as u32,
            mNumMipLevelsToDrop: 0,
            mIs3DRenderable: cell.is_3d_renderable,
            mIsTransparencyEnabled: cell.is_transparency_enabled,
            mHasAlpha: true,
            mCreateMIPMaps: true,
            mUseTexturePack: true,
        }
    };
}
/// `SetTextureRectangle(GERectangle(0, 0, right, bottom))`.
pub(crate) fn mb_texture_rectangle(b: usize, right: f32, bottom: f32) {
    // SAFETY: the live background's record
    unsafe { (*bg(b)).mTextureRectangle = ee_ui::rect::UiRect { left: 0.0, top: 0.0, right, bottom } };
}
/// The generic background's `GetBitmap()` (its toolkit record's).
pub(crate) fn gb_bitmap(b: usize) -> usize {
    // SAFETY: the live background's record (its first base's)
    unsafe { (*bg(b)).mBitmap as usize }
}

// ---- the platform: the C runtime's locale, the FPU, the game window, the mixer's mute, the IME; the mouse's lock

/// The C runtime's `LC_ALL`, `LC_CTYPE`, `LC_NUMERIC`.
#[cfg(any(windows, target_os = "macos"))]
const LC: (i32, i32, i32) = (0, 2, 4);
#[cfg(not(any(windows, target_os = "macos")))]
const LC: (i32, i32, i32) = (6, 0, 1);
/// cbindgen:ignore
mod sys {
    use core::ffi::c_char;
    pub(crate) use ee_base::plat_sdl::exports::PlatWindowMinimize;
    extern "C" {
        pub fn setlocale(category: i32, locale: *const c_char) -> *mut c_char;
        // the platform's (ee_base plat exports)
    }
}
use sys::{setlocale, PlatWindowMinimize};
fn locale(category: i32, name: Option<&[u8]>) {
    let z = name.map(direct::c_text);
    // SAFETY: a C string or NULL (the query)
    unsafe { setlocale(category, z.as_ref().map_or(core::ptr::null(), |z| z.as_ptr().cast::<core::ffi::c_char>())) };
}
pub(crate) fn set_locale_all(name: EeScreensShimText) {
    locale(LC.0, Some(text(name)));
}
pub(crate) fn set_locale_numeric_english() {
    locale(LC.2, Some(b"English"));
}
pub(crate) fn set_locale_ctype_c() {
    locale(LC.1, Some(b"C"));
}
pub(crate) fn query_locale() {
    locale(LC.0, None);
}
/// `kFPPrecision53`.
const FP_PRECISION_53: u32 = 0x10000;
pub(crate) fn fpu_set_precision_53() {
    ee_base::util::fp::ee_util_fp_set_precision(FP_PRECISION_53);
}
pub(crate) fn fpu_precision_is_53() -> bool {
    ee_base::util::fp::ee_util_fp_precision() == FP_PRECISION_53
}
pub(crate) fn fpu_rounding_mode() -> u32 {
    ee_base::util::fp::ee_util_fp_rounding() as u32
}
pub(crate) fn fpu_set_rounding_mode(mode: u32) {
    ee_base::util::fp::ee_util_fp_set_rounding(mode);
}

fn game_window() -> *mut ee_render::ge::smallobj::EeGeWin {
    // SAFETY: the global is the game window or NULL
    unsafe { ee_render::ge::cppobj::plain(crate::gamecpp::globals::get!(gGameWindow) as usize) }
}
/// `gGameWindow->GetClientOrigin()` (the origin stored in the window).
pub(crate) fn game_window_client_origin() {
    // SAFETY: the live game window
    unsafe { ee_render::ge::smallobj::ee_ge_win_origin(game_window()) };
}
/// `PlatWindowMinimize(gGameWindow->GetOSRepresentation())`.
pub(crate) fn ui_minimize() {
    // SAFETY: the live game window's platform window
    unsafe { PlatWindowMinimize(ee_render::ge::smallobj::ee_ge_win_os(game_window()).cast()) };
}
pub(crate) fn ui_mute(muted: bool) {
    ee_audio::mixer::ffi::SPIMSetMuted(muted);
}
/// `gMouse->SetPosition(the game window's centre)`.
pub(crate) fn ui_center_mouse() {
    let w = |height: bool| (crate::screens::obj_direct::window_size(height) >> 1) as f32;
    let m = crate::gamecpp::records::g_mouse_rts();
    m.mPosition = ee_base::math::types::Ge2DPoint { x: w(false), y: w(true) };
    ee_render::gfx::ffi::ee_gfx_mouse_clamp(&mut m.mPosition, &m.mBounds);
}
pub(crate) fn mouse_input_lock_enter() {
    crate::rts::ge_direct::mouse_input_enter();
}
pub(crate) fn mouse_input_lock_leave() {
    crate::rts::ge_direct::mouse_input_leave();
}

fn ui_manager() -> Cpp {
    direct::manager_of(core::ptr::null_mut())
}
/// `gUIManager->AddIMEResultString(UWideString(text))`.
pub(crate) fn ui_ime_result(t: usize) {
    // SAFETY: the caller's C string
    let mut w = CppWide::from_bytes(&unsafe { direct::c_bytes(t as *const c_void) });
    direct::manager_call(
        ui_manager(),
        ee_ui::managerobj::EeUiManagerCall::AddImeResult,
        &w as *const CppWide as isize,
        0,
        0,
    );
    // SAFETY: made here; the manager copied it
    unsafe { w.free() };
}
/// `gUIManager->UpdateTranslatedKey(text, 1)`.
pub(crate) fn ui_translated_key(t: usize) {
    direct::manager_call(ui_manager(), ee_ui::managerobj::EeUiManagerCall::UpdateTranslatedKey, t as isize, 1, 0);
}
/// `gUIManager->ChangeIMECompositionString(UWideString(text), UString(attributes), cursor)`.
pub(crate) fn ime_composition(t: EeScreensShimText, attributes: EeScreensShimText, cursor: u32) {
    use ee_base::fs::spec::EeFsString;
    let Some(m) = direct::manager(ui_manager()) else {
        return;
    };
    let mut w = CppWide::from_bytes(text(t));
    let a = direct::c_text(text(attributes));
    let mut s = EeFsString::blank();
    // SAFETY: a record to initialise, a C string; the live manager; the two strings live for the call
    unsafe {
        ee_base::ustring::ee_ustring_init_text(s.us(), a.as_ptr().cast::<core::ffi::c_char>());
        let c = ee_ui::managerobj::EeUiImeComposition {
            string: core::ptr::from_ref(&w).cast(),
            attributes: core::ptr::from_ref(&s).cast(),
            cursor,
        };
        ee_ui::managerobj::ee_ui_manager_change_composition(&m, &c);
        s.free();
        w.free();
    }
}

// ---- the tech lists' bars (a GERhombus, Rust-made: its C++ object was its Rust primitive's pointer alone), the mini
// map's lines

use ee_render::ge::prim::EeGePrim;

fn rhombus(r: usize) -> *mut EeGePrim {
    // SAFETY: a rhombus of bars_rhombus_new (its one word)
    unsafe { *(r as *const *mut EeGePrim) }
}
/// `new GERhombus`.
pub(crate) fn bars_rhombus_new() -> usize {
    // SAFETY: the game's vertex host; the box is the rhombus until bars_rhombus_free
    let p = unsafe {
        ee_render::ge::game_hosts::ee_ge_game_prim_new(
            core::ptr::null_mut(),
            ee_render::ge::prim::EeGePrimKind::Rhombus,
        )
    };
    Box::into_raw(Box::new(p)) as usize
}
/// `delete rhombus`.
pub(crate) fn bars_rhombus_free(r: usize) {
    // SAFETY: a rhombus of bars_rhombus_new, not used again
    unsafe { ee_render::ge::prim::ee_ge_prim_destroy(*Box::from_raw(r as *mut *mut EeGePrim)) };
}
/// `SetColor(GEColor(red, green, blue))`: the four vertices'.
pub(crate) fn bars_rhombus_color(r: usize, red: f32, green: f32, blue: f32) {
    let c = [red, green, blue];
    let p = &c as *const [f32; 3] as *const c_void;
    // SAFETY: a live rhombus; four colours
    unsafe {
        ee_render::ge::prim::ee_ge_prim_vertices4(
            rhombus(r),
            ee_render::ge::bmpobj::EeGeBmpOp::VertexSetColor,
            p,
            p,
            p,
            p,
        )
    };
}
pub(crate) fn bars_rhombus_rect(r: usize, left: f32, top: f32, right: f32, bottom: f32) {
    let g = ee_base::math::types::GeRectangle { left, top, right, bottom };
    // SAFETY: a live rhombus; the rectangle for the call
    unsafe { ee_render::ge::prim::ee_ge_prim_place(rhombus(r), &g, 0.0) };
}
/// `control->GetRasterizer()->Draw(rhombus, control->GetScreenIndex())`.
pub(crate) fn bars_draw(control: usize, r: usize) -> i64 {
    let rasterizer = crate::screens::obj_direct::sh_rasterizer(control);
    let screen = crate::screens::obj_direct::sh_screen_index(control);
    // SAFETY: the control's live rasterizer; a live rhombus (its C++ object's layout)
    unsafe {
        ee_render::dx7::draw_ffi::ee_dx7r_draw_rhombus(
            crate::rts::ge_direct::dx7r(rasterizer),
            screen,
            r as *mut c_void,
        ) as i64
    }
}
/// The mini map's line `line` drawn (`GetRasterizer()->Draw(mLines[line], 1, gScreenIndex)`).
pub(crate) fn mm_draw_line(map: usize, line: u32) -> i64 {
    let l = with_rec!(map, MiniMap, crate::screens::hud_fields::EeScreensMiniMapFields, |r| r.mLines[line as usize]);
    let rasterizer = crate::screens::obj_direct::sh_rasterizer(map);
    let screen = crate::gamecpp::rast::screen_index();
    // SAFETY: the control's live rasterizer; a live line (its C++ object's layout)
    unsafe {
        ee_render::dx7::draw_ffi::ee_dx7r_draw_lines(crate::rts::ge_direct::dx7r(rasterizer), screen, l, 1) as i64
    }
}

// ---- the main group's hot keys (a UIHotKey: registered in ee_ui::direct)

use ee_ui::hotkeyobj::EeUiHotKeyCall as Hk;

fn hot_key_call(key: usize, call: Hk, a: isize, b: isize) {
    direct::hotkey_call(key as Cpp, call, a, b);
}
pub(crate) fn mg_hot_key_always_fire(key: usize) {
    if let Some(k) = direct::hotkey(key as Cpp) {
        k.set_always_fire(true);
    }
}
/// `SetModifier(kKeyShift, 0)`.
pub(crate) fn mg_hot_key_shift(key: usize) {
    hot_key_call(key, Hk::SetModifier, 225, 0);
}
pub(crate) fn mg_hot_key_delete(key: usize) {
    direct::hot_key_delete(key as Cpp);
}
pub(crate) fn mg_hot_key_pressed_event(key: usize, event: usize) {
    hot_key_call(key, Hk::SetEvent, 1, event as isize);
}
pub(crate) fn mg_hot_key_unpressed_event(key: usize, event: usize) {
    hot_key_call(key, Hk::SetEvent, 3, event as isize);
}

// ---- the backgrounds (their toolkit records), the fonts (their ee_render objects behind the reference count)

pub(crate) fn sb_background_set_visible(b: usize, visible: bool) {
    bg_call(b, Bg::SetVisibility, visible as isize, 0, 0);
}
pub(crate) fn mfb_background_visible(b: usize) -> bool {
    // SAFETY: the live background's record
    unsafe { (*bg(b)).mIsVisible }
}
/// `GetRectangle().Contains(GE2DPoint(x, y))` (edges included).
pub(crate) fn mfb_background_contains(b: usize, x: f32, y: f32) -> bool {
    // SAFETY: the live background's record
    let r = unsafe { (*bg(b)).mRectangle };
    x >= r.left && x <= r.right && y >= r.top && y <= r.bottom
}
/// `DrawBackground(GetRectangle())` (the kind's draw).
pub(crate) fn background_draw(b: usize) {
    // SAFETY: the live background's record
    let r = unsafe { (*bg(b)).mRectangle };
    let f = [r.bottom, r.left, r.right, r.top];
    // SAFETY: as above; four floats (UIF4's order)
    unsafe { ee_ui::bgobj::ee_ui_bg_virtual(bg(b), ee_ui::bgobj::EeUiBgSlot::Draw, f.as_ptr()) };
}
fn rec_form(rec: usize) -> Cpp {
    // SAFETY: the host's live call record
    unsafe { (*(rec as *const FormCallHead)).o.mForm as Cpp }
}
/// The main game form's `GetBackgroundByID(id)`.
pub(crate) fn mf_background(rec: usize, id: u32) -> usize {
    direct::form_call(rec_form(rec), ee_ui::formobj::EeUiFormCall::BackgroundById, id as isize, 0) as usize
}
/// `mUnitInfoBackground = GetBackgroundByID(0x64)`.
pub(crate) fn mf_unit_info_background(rec: usize) {
    let b = mf_background(rec, 0x64);
    let form = rec_form(rec) as usize;
    with_rec!(form, MainFormObjects, crate::screens::main_form_fields::EeScreensMainFormObjects, |r| {
        r.mUnitInfoBackground = b as *mut c_void
    });
}
/// A `GEFont*`'s Rust font.
fn font(f: usize) -> *const ee_render::ge::smallobj::EeGeFont {
    // SAFETY: a live GEFont (the reference count's head, then its Rust font)
    unsafe { ee_render::ge::cppobj::counted::<ee_render::ge::smallobj::EeGeFont>(f) }
}
/// `gFontTahoma16->GetHeight()`.
pub(crate) fn dlg_font16_height() -> f32 {
    let f = font(crate::gamecpp::globals::get!(gFontTahoma16) as usize);
    // SAFETY: the live font
    unsafe { ee_render::ge::smallobj::ee_ge_font_value(f, ee_render::ge::smallobj::EeGeFontValue::Height) as f32 }
}
/// The font has its font bitmap.
pub(crate) fn sba_font_has_bitmap(f: usize) -> bool {
    // SAFETY: the live font
    !unsafe { ee_render::ge::smallobj::ee_ge_font_bitmap(font(f)) }.is_null()
}

// ---- the main game form's (its call record's form), the upgrade and status buttons' and the main group's toolkit
// calls

use ee_ui::formobj::EeUiFormCall as F;

fn form_call(rec: usize, call: F, a: isize, b: isize) -> isize {
    direct::form_call(rec_form(rec), call, a, b)
}
pub(crate) fn mf_tooltip_shadow(rec: usize) -> bool {
    form_call(rec, F::DrawToolTipShadow, 0, 0) != 0
}
pub(crate) fn mf_set_tooltip_shadow(rec: usize, value: bool) {
    form_call(rec, F::SetDrawToolTipShadow, value as isize, 0);
}
pub(crate) fn md_captured(rec: usize) -> bool {
    form_call(rec, F::MouseCaptured, 0, 0) != 0
}
/// `GetEntityGroup(group)->GetIsEnabled()`.
pub(crate) fn md_entity_enabled(rec: usize, group: i64) -> bool {
    let g = form_call(rec, F::EntityGroup, group as u32 as isize, 0) as Cpp;
    direct::group_call(g, ee_ui::groupobj::EeUiEntityGroupCall::IsEnabled, 0) != 0
}
/// The form's mouse event `which` set to its record's event (`SetMouseWheelMoveEvent(mWheelZoom)`, the middle
/// button's pressed and unpressed `mGrabScroll`).
fn set_form_event(rec: usize, which: isize, grab: bool) {
    let form = rec_form(rec) as usize;
    let event = with_rec!(form, MainFormObjects, crate::screens::main_form_fields::EeScreensMainFormObjects, |r| {
        if grab {
            r.mGrabScroll
        } else {
            r.mWheelZoom
        }
    });
    form_call(rec, F::SetEvent, which, event as isize);
}
pub(crate) fn mf_set_wheel_event(rec: usize) {
    set_form_event(rec, 12, false);
}
pub(crate) fn mf_set_middle_pressed_event(rec: usize) {
    set_form_event(rec, 5, true);
}
pub(crate) fn mf_set_middle_unpressed_event(rec: usize) {
    set_form_event(rec, 6, true);
}
/// `AddHotKey(key, modifiers, the four events, group, always fire)`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn mf_add_hot_key(
    rec: usize,
    key: u32,
    m1: u32,
    m2: u32,
    m3: u32,
    e1: usize,
    e2: usize,
    e3: usize,
    e4: usize,
    group: u32,
    always: bool,
) {
    let Some(f) = direct::form(rec_form(rec)) else {
        return;
    };
    let e = |e: usize| e as *mut c_void;
    let u = |v: u32| v;
    // SAFETY: the live form
    unsafe {
        ee_ui::formobj::ee_ui_form_add_hot_key(
            &f,
            u(key),
            u(m1),
            u(m2),
            u(m3),
            e(e1),
            e(e2),
            e(e3),
            e(e4),
            u(group),
            always,
        )
    };
}

/// The upgrade call's button (`UPB(call)`).
fn up_button(call: usize) -> Cpp {
    up_call(call).o.mButton as Cpp
}
fn button_form(b: Cpp) -> Cpp {
    direct::with_fields(b, |r| r.mForm).unwrap_or(core::ptr::null_mut())
}
pub(crate) fn upx_update_help(call: usize, _a: i64, _b: i64) {
    direct::form_call(button_form(up_button(call)), F::UpdateHelpString, 0, 0);
}
pub(crate) fn up_help_label(call: usize) -> usize {
    direct::form_call(button_form(up_button(call)), F::HelpTextLabel, 0, 0) as usize
}
/// `GetState() == kButtonStatePressed`.
pub(crate) fn upx_pressed(call: usize, _a: i64, _b: i64) -> i64 {
    (direct::button_call(up_button(call), B::State, 0, 0).unwrap_or(0) as u32 == 2) as i64
}
pub(crate) fn upx_release_mouse(call: usize, _a: i64, _b: i64) {
    direct::control_call(up_button(call), C::ReleaseMouse, 0, 0);
}
pub(crate) fn upx_border_thickness(call: usize, a: i64, _b: i64) {
    direct::control_call(up_button(call), C::SetBorderThickness, a as u32 as isize, 0);
}
pub(crate) fn up_border_opacity(call: usize, opacity: f32) {
    direct::with_fields(up_button(call), |r| r.mBorderOpacity = opacity);
}
pub(crate) fn up_has_capture(call: usize) -> bool {
    direct::control_call(up_button(call), C::HasMouseCapture, 0, 0) != 0
}
/// The status bar's icon's `SetLocation(GE2DPoint(x, y))`.
pub(crate) fn up_icon_set_location(call: usize, x: f32, y: f32) {
    let icon = with_rec!(up_button(call) as usize, StatusBar, SbaF, |r| r.mIcon) as Cpp;
    ee_ui::ctlslots::slot_point(icon, Slot::SetLocation, x, y);
}
/// `UIButton::ButtonDown()` (the base's body), `UIButton::MouseOver()`, `UIButton::TabbedFrom()`.
pub(crate) fn upb_base_button_down(b: usize) {
    direct::button_call(ui(b), B::VirtButtonDown, 0, 0);
}
pub(crate) fn upb_base_mouse_over(b: usize) {
    direct::button_call(ui(b), B::MouseOver, 0, 0);
}
pub(crate) fn upb_capture(b: usize) {
    direct::control_call(ui(b), C::CaptureMouse, 0, 0);
}
/// `ButtonDown()` (the kind's).
pub(crate) fn upb_button_down(b: usize) {
    slot_long(ui(b), Slot::ButtonDown);
}
pub(crate) fn sbm_capture_mouse(b: usize) {
    upb_capture(b);
}
pub(crate) fn sbm_base_button_down(b: usize) {
    upb_base_button_down(b);
}
pub(crate) fn sbm_base_tabbed_from(b: usize) {
    direct::button_call(ui(b), B::TabbedFrom, 0, 0);
}
/// The call's status button's `IsMouseInside()`: its rectangle holds its form's mouse (edges included).
pub(crate) fn sbt_mouse_inside(rec: usize) -> bool {
    // SAFETY: the host's live call record
    let b = unsafe { (*(rec as *const FormCallHead)).o.mButton } as Cpp;
    let Some(r) = direct::with_fields(b, |r| r.mRectangle) else { return false };
    let p = direct::form_call(button_form(b), F::MouseLocation, 0, 0) as *const f32;
    if p.is_null() {
        return false;
    }
    // SAFETY: the form's GE2DPoint
    let (x, y) = unsafe { (*p, *p.add(1)) };
    x >= r.left && x <= r.right && y >= r.top && y <= r.bottom
}

/// The main group's owner's (the main game form's) control `control`.
fn mg_control_of(group: usize, control: u32) -> Cpp {
    direct::control(crate::screens::ui15a_direct::mg_owner(group) as Cpp, control)
}
fn display_mode(c: Cpp, mode: i64) {
    direct::control_call(c, C::SetDisplayMode, mode as isize, 0);
}
pub(crate) fn mg_hide(group: usize, control: u32) {
    display_mode(mg_control_of(group, control), crate::screens::hud_ctl::EE_SCREENS_HC_HIDDEN);
}
pub(crate) fn mg_show(group: usize, control: u32) {
    display_mode(mg_control_of(group, control), crate::screens::hud_ctl::EE_SCREENS_HC_SHOWN);
}
pub(crate) fn mg_control(group: usize, control: u32) -> usize {
    mg_control_of(group, control) as usize
}
/// The control as a status button (its first base the control).
pub(crate) fn mg_button(group: usize, control: u32) -> usize {
    mg_control(group, control)
}
pub(crate) fn mg_cancel_hidden(group: usize) -> bool {
    let c = mg_control_of(group, crate::screens::ui_ids::EEMainGameControl::kMainGameCancelUIMode as u32);
    direct::with_fields(c, |r| r.mDisplayMode as i64).unwrap_or(0) == crate::screens::hud_ctl::EE_SCREENS_HC_HIDDEN
}

// ---- a controls table's type, the UI manager's window, a shell's mouse, a sound object's sample

/// `table.GetControlType()` (a `UIControlsTable`).
pub(crate) fn ct_type(table: usize) -> u32 {
    direct::table(table as Cpp).map_or(0, |t| ee_ui::tableobj::ee_ui_controls_table_data(&t).fields.control_type as u32)
}
/// The manager's `GetRasterizer()->GetWindow(GetScreen())`'s width (`height` false) or height.
fn um_window_size(manager: usize, height: bool) -> u32 {
    use ee_ui::managerobj::EeUiManagerCall as M;
    let rasterizer = direct::manager_call(manager as Cpp, M::Rasterizer, 0, 0, 0) as usize;
    let screen = direct::manager_call(manager as Cpp, M::Screen, 0, 0, 0) as u32;
    let window = crate::rts::ge_direct::rs(rasterizer, screen).window as usize;
    // SAFETY: the screen's live window
    unsafe { ee_render::ge::smallobj::ee_ge_win_size(ee_render::ge::cppobj::plain(window), height) as u32 }
}
pub(crate) fn um_window_width(manager: usize) -> u32 {
    um_window_size(manager, false)
}
pub(crate) fn um_window_height(manager: usize) -> u32 {
    um_window_size(manager, true)
}
/// The shell control's `GetMouseLocation()` (its form's).
fn shell_mouse(c: usize) -> (f32, f32) {
    let form = direct::with_fields(ui(c), |r| r.mForm).unwrap_or(core::ptr::null_mut());
    let p = direct::form_call(form, F::MouseLocation, 0, 0) as *const f32;
    if p.is_null() {
        return (0.0, 0.0);
    }
    // SAFETY: the form's GE2DPoint
    unsafe { (*p, *p.add(1)) }
}
pub(crate) fn shell_mouse_x(c: usize) -> f32 {
    shell_mouse(c).0
}
pub(crate) fn shell_mouse_y(c: usize) -> f32 {
    shell_mouse(c).1
}
pub(crate) fn sf_sound_sample(sound: usize) -> usize {
    crate::screens::uit_pick::sound_sample_id(sound) as usize
}

// ---- the message box's edit box colours (the dialog's float registers)

fn dlg_color(first: u32) -> [f32; 4] {
    let f = crate::screens::obj_direct::dlg_float;
    [f(first), f(first + 1), f(first + 2), 0.0]
}
fn edit_color(edit: usize, call: ee_ui::editobj::EeUiEditCall, first: u32) {
    if let Some(o) = direct::get_ref::<ee_ui::editobj::EeUiEdit>(direct::Kind::Edit, ui(edit)) {
        let mut f = dlg_color(first);
        // SAFETY: a live edit box; four floats
        unsafe { ee_ui::editobj::ee_ui_edit_call(&o, call, 0, 0, 0, 0, f.as_mut_ptr()) };
    }
}
pub(crate) fn dlg_edit_selected_color(edit: usize) {
    edit_color(edit, ee_ui::editobj::EeUiEditCall::SetSelectedBgColor, 0);
}
pub(crate) fn dlg_edit_bg_color(edit: usize) {
    direct::control_set_bg(ui(edit), true, dlg_color(3));
}
pub(crate) fn dlg_edit_cursor_color(edit: usize) {
    edit_color(edit, ee_ui::editobj::EeUiEditCall::SetCursorColor, 6);
}

// ---- the scenario's dialog message (owned in `ee_sim::scenario::store`): the information panel's text, a chat entry's

/// The form's information panel (`kMainGameDialogMessage`, a UITLScrolling) shows the call's message's text.
pub(crate) fn mf_info_set_text(rec: usize) {
    // SAFETY: the host's live call record
    let m = unsafe { (*(rec as *const FormCallHead)).o.mMessage as usize as u64 };
    let c = direct::control(rec_form(rec), crate::screens::ui_ids::EEMainGameControl::kMainGameDialogMessage as u32);
    if let Some(mut obj) = ee_sim::ids::ScenarioMessageId::from_raw(m)
        .and_then(|id| ee_sim::scenario::store::with_message(id, |msg| msg.mText.to_obj()))
    {
        label_set_wide(c, &obj);
        // SAFETY: the copy made here, not used after
        unsafe { obj.free() };
    }
}
pub(crate) fn chat_entry_text_from_dialog(entry: usize, dialog: usize) {
    if let Some(t) = ee_sim::ids::ScenarioMessageId::from_raw(dialog as u64)
        .and_then(|id| ee_sim::scenario::store::with_message(id, |msg| msg.mText.bytes_vec()))
    {
        let t = std::ffi::CString::new(t).unwrap_or_default();
        crate::screens::chat_log_ffi::ee_screens_chat_entry_set_text(entry, t.as_ptr());
    }
}
/// `ee_scenario_message_free(dialog)` (the message the UI thread was posted).
pub(crate) fn uim_delete_dialog(dialog: usize) {
    // SAFETY: the posted message, not used again
    ee_sim::scenario::elements::ee_scenario_message_free(dialog);
}
/// `delete control` (the message box's control no form holds).
pub(crate) fn dlg_delete(control: usize) {
    direct::control_delete(ui(control));
}

// ---- the call records' held texts: a system chat line, the length, the suffix

/// `gUserInterface->AddChatLogEntry(text, 0)` (a white system line, posted).
fn chat_line(t: &[u8]) {
    crate::screens::es_direct::add_chat_log(EeScreensShimText { ptr: t.as_ptr(), len: t.len() }, 0);
}
pub(crate) fn upx_chat(call: usize, _a: i64, _b: i64) {
    // SAFETY: the call's live out text
    chat_line(&unsafe { wide_bytes(up_call(call).o.mOut as *const CppWide) });
}
pub(crate) fn sbt_chat_add_string() {
    // SAFETY: the slot's live string
    chat_line(&unsafe { wide_bytes(crate::screens::str_direct::scratch_handle(S::kScratchSBTString)) });
}
fn rec_text(rec: usize) -> Vec<u8> {
    // SAFETY: the host's live call record
    unsafe { wide_bytes(&(*(rec as *const FormCallHead)).text) }
}
pub(crate) fn mf_chat_log_error(rec: usize) {
    chat_line(&rec_text(rec));
}
/// `strlen(R(rec)->mText)`.
pub(crate) fn sbt_text_length(rec: usize) -> i64 {
    rec_text(rec).len() as i64
}
/// `SBC(call).mText += EEScratch<UWideString>(kScratchSBSuffix)`.
pub(crate) fn sb_text_append_suffix(call: usize) {
    let mut t = box_text(call);
    // SAFETY: the slot's live string
    t.extend(unsafe { wide_bytes(crate::screens::str_direct::scratch_handle(S::kScratchSBSuffix)) });
    // SAFETY: the call's live held text
    unsafe { crate::screens::hud_direct::wide_assign(&mut (*(call as *mut BoxCallHead)).text, &t) };
}

// ---- the shells' ops (`EEUIShell::Op`: the shell Rust registered for the control)

fn shell(c: usize, op: u32, a: i64, b: i64, f: *mut f32) -> i64 {
    // SAFETY: a control (or NULL); the floats NULL or four
    unsafe { crate::screens::shells_ffi::ee_screens_shell_op_at(c as *const c_void, op, a, b, f) }
}
pub(crate) fn shell_op(c: usize, op: u32) {
    shell(c, op, 0, 0, core::ptr::null_mut());
}
pub(crate) fn sf_shell_op(c: usize, op: u32, a: i64, b: i64, f: crate::screens::game_cpp::EeScreensShimF32Out) -> i64 {
    shell(c, op, a, b, f.0)
}
pub(crate) fn mg_icon_bar_update(c: usize) {
    shell_op(c, crate::screens::shells_icon_bar::EE_SCREENS_SKOP_IB_UPDATE);
}
pub(crate) fn dlg_set_callback(button: usize, callback: usize, data: usize) {
    use crate::screens::shells_dialog::EE_SCREENS_SKOP_DIALOG_SET_CALLBACK as OP;
    shell(button, OP, callback as i64, data as i64, core::ptr::null_mut());
}
pub(crate) fn dlg_set_close(button: usize) {
    use crate::screens::shells_dialog::EE_SCREENS_SKOP_DIALOG_SET_CLOSE as OP;
    let close = crate::screens::dialog_inputs_ffi::ee_screens_dlg_close_form() as i64;
    shell(button, OP, close, 0, core::ptr::null_mut());
}
pub(crate) fn dlg_pressed(button: usize) -> bool {
    shell(button, crate::screens::shells_dialog::EE_SCREENS_SKOP_DIALOG_PRESSED, 0, 0, core::ptr::null_mut()) != 0
}
pub(crate) fn dlg_pressed_callback(button: usize) -> usize {
    shell(button, crate::screens::shells_dialog::EE_SCREENS_SKOP_DIALOG_CALLBACK, 0, 0, core::ptr::null_mut()) as usize
}
pub(crate) fn dlg_pressed_data(button: usize) -> usize {
    shell(button, crate::screens::shells_dialog::EE_SCREENS_SKOP_DIALOG_DATA, 0, 0, core::ptr::null_mut()) as usize
}
