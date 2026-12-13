//! The UI thread's calls on Rust-backed objects answered here (LLE/UI round 13, fork U2): the calls of
//! [`Cpp`](crate::screens::game_cpp::Cpp) marked `= tk_direct::name` in game_cpp.rs, each a one-statement C++ shim of
//! `EEUserInterface.cpp` whose statement landed on an object whose state is Rust's:
//!
//! - `gMouse` (its record, `EeRtsMouseFields`) and `gUnitPicker` (gamecpp picker.rs);
//! - the sound manager (ee_audio's, through the UI manager).
#![cfg_attr(test, allow(dead_code))]

use core::ffi::c_void;

use crate::screens::game_cpp::EeScreensShimText;
use crate::screens::hud_direct::{BoxCallHead, CppWide, EeScreensCursorRead as CursorRead, FormCallHead};
use crate::screens::scratch::WideSlot as S;

// ---- gMouse, gUnitPicker, the sound manager

/// `gMouse->SetBounds(GERectangle(left, top, right, bottom))`: the bounds kept, the position clamped to them.
pub(crate) fn mouse_set_bounds(left: f32, top: f32, right: f32, bottom: f32) {
    ee_render::gfx::input_views::set_mouse_bounds(ee_base::math::types::GeRectangle { left, top, right, bottom }, true);
}

/// `gUnitPicker.PickUnit(GE2DPoint(x, y), flags)`: the unit under the point, referenced (0 if none).
fn pick_at(x: f32, y: f32, flags: u32) -> usize {
    crate::gamecpp::picker::pick_default_at([x, y], flags as i32, true)
}
/// The same at `gMouse->mPosition`.
pub(crate) fn pick_at_mouse(flags: u32) -> usize {
    let p = ee_render::gfx::input_views::mouse_position().unwrap_or_default();
    pick_at(p.x, p.y, flags)
}
pub(crate) fn su_pick() -> usize {
    pick_at_mouse(0)
}
/// `R(rec)->mPicked = gUnitPicker.PickUnit(gMouse->mPosition, 0)`.
pub(crate) fn mf_pick(rec: &mut FormCallHead) -> usize {
    let u = pick_at_mouse(0);
    rec.o.mPicked = crate::gamecpp::records::arena_unit_id(u as u64);
    u
}
pub(crate) fn md_pick(rec: &mut FormCallHead, x: f32, y: f32) -> bool {
    let u = pick_at(x, y, 0);
    rec.o.mPicked = crate::gamecpp::records::arena_unit_id(u as u64);
    u != 0
}
/// `CR(ctx)->mTarget = gUnitPicker.PickUnit(gMouse->mPosition, flags)`.
pub(crate) fn cur_pick(ctx: &mut CursorRead, flags: u32) {
    let u = pick_at_mouse(flags);
    ctx.target = u as *mut c_void;
}

// ---- the HUD controls' host cases (`ee_screenscpp_hud_ctl`, EEUIRustControl::HostOp)

/// Give each lookup its own file. A nested preview must not overwrite the
/// outer preview's file or release its archive member.
fn map_file(name: &[u8]) -> Option<crate::gamecpp::OwnedPtr> {
    use crate::gamecpp::OwnedPtr;
    use ee_base::{
        fs::{path_obj::EeFsPath, spec::TempSpec, status},
        ustring::OwnedUString,
    };

    let mut resource = 0;
    let result = crate::screens::ui15a_direct::ee_screenscpp_open_save_game_file(
        EeScreensShimText::of(name),
        EeScreensShimText::of(b""),
        &mut resource,
    );
    let resource = OwnedPtr::new(resource, crate::screens::fs_direct::spec_delete);
    if result == status::OK {
        return Some(resource);
    }

    let path = EeFsPath::startup_directory_path(b"");
    let mut directory = TempSpec::startup();
    let mut file = core::ptr::null_mut();
    let result = path.find_file(&OwnedUString::from_bytes(name), &mut file, &mut directory.0);
    let file = OwnedPtr::new(file as usize, crate::screens::fs_direct::spec_delete);
    (result == status::OK).then_some(file)
}

/// Decode the map once for the iced model, preferring the saved game resource.
pub(crate) fn map_picture(name: &[u8]) -> Option<crate::iced_ui::theme::MapBackdrop> {
    let file = map_file(name)?;
    let (_, bytes) = ee_base::fs::spec::read_spec_bytes(file.0)?;
    crate::iced_ui::scenario_intro::decode_backdrop_bytes(&bytes)
}

// ---- the platform: the C runtime's locale, the FPU, the game window, the mixer's mute, the mouse's lock

use ee_base::plat_winit::exports::PlatWindowMinimize;

pub(crate) fn set_locale_all(name: EeScreensShimText) {
    crate::native_runtime::set_startup_locale(name.bytes());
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

/// Refresh the stored client origin before a pointer update.
pub(crate) fn game_window_client_origin() {
    crate::gamecpp::app_direct_ops::window_client_origin();
}
pub(crate) fn ui_minimize() {
    let window = super::obj_direct::game_window_os(super::obj_direct::game_window());
    if window != 0 {
        PlatWindowMinimize(core::ptr::with_exposed_provenance_mut(window));
    }
}
pub(crate) fn ui_mute(muted: bool) {
    ee_audio::mixer::ffi::SPIMSetMuted(muted);
}
/// `gMouse->SetPosition(the game window's centre)`.
pub(crate) fn ui_center_mouse() {
    let w = |height: bool| (crate::screens::obj_direct::window_size(height) >> 1) as f32;
    ee_render::gfx::input_views::set_mouse_position(ee_base::math::types::Ge2DPoint { x: w(false), y: w(true) });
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

fn rec_form(rec: &FormCallHead) -> *mut c_void {
    rec.o.mForm
}
pub(crate) fn mf_tooltip_shadow(rec: &FormCallHead) -> bool {
    super::world_form::get(rec_form(rec)).is_some_and(|form| form.tooltip_shadow())
}
pub(crate) fn mf_set_tooltip_shadow(rec: &FormCallHead, value: bool) {
    if let Some(form) = super::world_form::get(rec_form(rec)) {
        form.set_tooltip_shadow(value);
    }
}
/// Mouse modes inspect the same panel visibility as the HUD renderer.
pub(crate) fn md_entity_enabled(_rec: &FormCallHead, group: i64) -> bool {
    crate::iced_ui::hud_model::group_enabled(group as u32)
}
/// `AddHotKey(key, modifiers, the four events, group, always fire)`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn mf_add_hot_key(
    rec: &FormCallHead,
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
pub(crate) fn mf_info_set_text(rec: &FormCallHead) {
    let text = rec
        .o
        .mMessage
        .and_then(|id| ee_sim::scenario::store::with_message(id, |msg| msg.mText.bytes_vec()))
        .unwrap_or_default();
    crate::iced_ui::hud_model::record_label(crate::iced_ui::hud::CTL_DIALOG_MESSAGE, &text);
}

pub(crate) fn chat_entry_text_from_dialog(entry: usize, dialog: usize) {
    if let Some(t) = ee_sim::ids::ScenarioMessageId::from_raw(dialog as u64)
        .and_then(|id| ee_sim::scenario::store::with_message(id, |msg| msg.mText.bytes_vec()))
    {
        crate::screens::chat_log_ffi::ee_screens_chat_entry_set_text(entry, t);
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
    let value = CppWide { rec: crate::screens::str_direct::scratch(S::kScratchSBTString) };
    let bytes = value.bytes().to_vec();
    chat_line(&bytes);
}
pub(crate) fn mf_chat_log_error(rec: &FormCallHead) {
    let bytes = rec.text.bytes().to_vec();
    chat_line(&bytes);
}
/// `strlen(R(rec)->mText)`.
pub(crate) fn sbt_text_length(rec: &FormCallHead) -> i64 {
    rec.text.bytes().len() as i64
}
/// `SBC(call).mText += EEScratch<UWideString>(kScratchSBSuffix)`.
pub(crate) fn sb_text_append_suffix(call: &mut BoxCallHead) {
    let mut text = call.text.bytes().to_vec();
    let suffix = CppWide { rec: crate::screens::str_direct::scratch(S::kScratchSBSuffix) };
    text.extend_from_slice(suffix.bytes());
    call.text.assign_bytes(&text);
}
