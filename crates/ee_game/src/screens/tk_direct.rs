//! The UI thread's calls on Rust-backed objects answered here (LLE/UI round 13, fork U2): the calls of
//! [`Cpp`](crate::screens::game_cpp::Cpp) marked `= tk_direct::name` in game_cpp.rs, each a one-statement C++ shim of
//! `EEUserInterface.cpp` whose statement landed on an object whose state is Rust's:
//!
//! - `gMouse` (its record, `EeRtsMouseFields`) and `gUnitPicker` (gamecpp picker.rs);
//! - the sound manager (ee_audio's, through the UI manager).
#![cfg_attr(test, allow(dead_code))]

use core::ffi::c_void;

use crate::screens::game_cpp::EeScreensShimText;
use crate::screens::hud_direct::{wide_bytes, BoxCallHead, FormCallHead};
use crate::screens::scratch::EeScreensScratch as S;

/// A shim's text (its bytes as handed over).
fn text(t: EeScreensShimText<'_>) -> &[u8] {
    t.bytes()
}

// ---- the status box's value labels (the call record's held text)

pub(crate) fn box_text(call: usize) -> Vec<u8> {
    // SAFETY: the shim's contract: a live EEUIFMGStatusBoxCall
    unsafe { wide_bytes(&(*(call as *const BoxCallHead)).text) }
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

// ---- the HUD controls' host cases (`ee_screenscpp_hud_ctl`, EEUIRustControl::HostOp)

// Find campaign and scenario maps in the save resources or on the data path.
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
/// `EEOpenSaveGameFile(name, "", EEScratch<FSFileSpec*>(kScratchMBFile))`.
fn open_save_game_file(name: &[u8]) -> i64 {
    use crate::screens::ui15a_direct::ee_screenscpp_open_save_game_file;
    let t = EeScreensShimText::of;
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
/// `path->FindFile(name, EEScratch<FSFileSpec*>(kScratchMBFile))`.
fn path_find(path: usize, name: &[u8]) -> i64 {
    use ee_base::fs::spec::EeFsString;
    let name = ee_base::plat_ui::font::c_terminated(name);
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
/// Decode the map once for the iced model, preferring the saved game resource.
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
/// `FSDeleteFile(EEScratch<FSFileSpec*>(kScratchMBFile))`.
pub(crate) fn mb_file_delete() {
    crate::screens::fs_direct::spec_delete(*scratch::<usize>(S::kScratchMBFile));
}

// ---- the platform: the C runtime's locale, the FPU, the game window, the mixer's mute, the mouse's lock

/// The C runtime's `LC_ALL`, `LC_CTYPE`, `LC_NUMERIC`.
#[cfg(any(windows, target_os = "macos"))]
const LC: (i32, i32, i32) = (0, 2, 4);
#[cfg(not(any(windows, target_os = "macos")))]
const LC: (i32, i32, i32) = (6, 0, 1);
/// cbindgen:ignore
mod sys {
    use core::ffi::c_char;
    pub(crate) use ee_base::plat_winit::exports::PlatWindowMinimize;
    extern "C" {
        pub fn setlocale(category: i32, locale: *const c_char) -> *mut c_char;
        // the platform's (ee_base plat exports)
    }
}
use sys::{setlocale, PlatWindowMinimize};
fn locale(category: i32, name: Option<&[u8]>) {
    let z = name.map(ee_base::plat_ui::font::c_terminated);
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

// ---- the main group's hot keys (a UIHotKey registered by the input layer)

use crate::screens::hotkeyobj::hotkey;
use ee_base::input::hotkey::{HotKey, HotKeyEvent};

pub(crate) fn mg_hot_key_always_fire(key: usize) {
    if let Some(k) = hotkey(HotKey(key)) {
        k.set_always_fire(true);
    }
}
/// `SetModifier(kKeyShift, 0)`.
pub(crate) fn mg_hot_key_shift(key: usize) {
    if let Some(k) = hotkey(HotKey(key)) {
        k.set_modifier(0xe1, 0);
    }
}
pub(crate) fn mg_hot_key_delete(key: usize) {
    crate::screens::hotkeyobj::EeUiHotKey::destroy(HotKey(key));
}
pub(crate) fn mg_hot_key_pressed_event(key: usize, event: usize) {
    if let Some(k) = hotkey(HotKey(key)) {
        k.set_event(HotKeyEvent::JustPressed, event);
    }
}
pub(crate) fn mg_hot_key_unpressed_event(key: usize, event: usize) {
    if let Some(k) = hotkey(HotKey(key)) {
        k.set_event(HotKeyEvent::JustUnpressed, event);
    }
}

fn rec_form(rec: usize) -> *mut c_void {
    // SAFETY: the host's live call record
    unsafe { (*(rec as *const FormCallHead)).o.mForm }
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
pub(crate) fn mf_tooltip_shadow(rec: usize) -> bool {
    super::world_form::get(rec_form(rec)).is_some_and(|form| form.tooltip_shadow())
}
pub(crate) fn mf_set_tooltip_shadow(rec: usize, value: bool) {
    if let Some(form) = super::world_form::get(rec_form(rec)) {
        form.set_tooltip_shadow(value);
    }
}
/// Mouse modes inspect the same panel visibility as the HUD renderer.
pub(crate) fn md_entity_enabled(_rec: usize, group: i64) -> bool {
    crate::iced_ui::hud_model::group_enabled(group as u32)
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
    super::ui14a_direct::Shortcuts(rec_form(rec).cast()).bind(group, key, [m1, m2, m3], [e1, e2, e3, e4], always);
}

pub(crate) fn mg_hide(_group: usize, control: u32) {
    crate::iced_ui::hud_model::record_visible(control, false);
}
pub(crate) fn mg_show(_group: usize, control: u32) {
    crate::iced_ui::hud_model::record_visible(control, true);
}
pub(crate) fn mg_cancel_hidden(_group: usize) -> bool {
    crate::iced_ui::hud_model::cancel_hidden()
}

// ---- the scenario's dialog message (owned in `ee_sim::scenario::store`): the information panel's text, a chat entry's

/// Copy the posted text while the scenario message still owns it.
pub(crate) fn mf_info_set_text(rec: usize) {
    // SAFETY: the host's live call record
    let m = unsafe { (*(rec as *const FormCallHead)).o.mMessage as usize as u64 };
    let text = ee_sim::ids::ScenarioMessageId::from_raw(m)
        .and_then(|id| ee_sim::scenario::store::with_message(id, |msg| msg.mText.bytes_vec()))
        .unwrap_or_default();
    crate::iced_ui::hud_model::record_label(crate::iced_ui::hud::CTL_DIALOG_MESSAGE, &text);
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

// ---- the call records' held texts: a system chat line, the length, the suffix

/// `gUserInterface->AddChatLogEntry(text, 0)` (a white system line, posted).
pub(crate) fn chat_line(t: &[u8]) {
    crate::screens::es_direct::add_chat_log(EeScreensShimText::of(t), 0);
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
