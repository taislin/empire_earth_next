//! The screens' toolkit calls Rust answers itself (LLE/UI lane, round 3): the calls of
//! [`Cpp`](crate::screens::game_cpp::Cpp) marked `= scr_direct::name` in game_cpp.rs. Each was a one-statement C++
//! shim of `UI Events/EEScreens.cpp` or `Civilization Builder/EECivilizationBuilder.cpp` that is only a chain of the
//! toolkit's non-virtual forwarders (UIForm, UIManager, UIControl, the label, button, combo box, list, file list,
//! background, hot key and entity group members, each one inward call on the Rust object) or a read of the game
//! UI manager's Rust record (`EEUIManager`'s `mMainGameForm`, `mInScenarioEditor`: ui_objects.rs). The Rust makes
//! the same inward calls through `ee_ui::direct`, as civ_direct.rs does; the logic over `Cpp` and its tests on the
//! recording fake are unchanged.
//!
//! An unknown or NULL object answers 0 (or nothing), where the C++ would have crashed.

// (`c_ulong` is `u32` on Windows and `u64` on LP64: the casts between it and the calls' `u32` stay)
#![allow(clippy::unnecessary_cast)]

use core::ffi::c_void;

use ee_render::ge::smallobj::{ee_ge_text_color, ee_ge_text_font, ee_ge_text_string, EeGeText};
use ee_ui::bgobj::{EeUiBackgroundFields, EeUiBgCall};
use ee_ui::buttonobj::EeUiButtonCall;
use ee_ui::comboobj::EeUiComboCall;
use ee_ui::controlobj::EeUiControlCall;
use ee_ui::direct::{self, Cpp as UiCpp, Kind};
use ee_ui::filelistobj::{ee_ui_file_list_call, EeUiFileList, EeUiFileListCall};
use ee_ui::formobj::EeUiFormCall;
use ee_ui::groupobj::EeUiEntityGroupCall;
use ee_ui::hotkeyobj::EeUiHotKeyCall;
use ee_ui::labelobj::EeUiLabelCall;
use ee_ui::listobj::EeUiListCall;
use ee_ui::managerobj::EeUiManagerCall;
use ee_ui::statusobj::EeUiStatusBarCall;

use crate::gamecpp::globals::get;
use crate::screens::game_cpp::{EeScreensShimOut, EeScreensShimText, EeScreensShimULongOut};
use crate::screens::hud_direct::{atoi, label_set_text, label_text, wide_bytes, CppWide};
use crate::screens::ui_ids::{EEChatControl, EEChatLogControl, EEFormID, EEMainGameControl};
use crate::screens::ui_objects;

fn ui(p: usize) -> UiCpp {
    p as UiCpp
}

/// The game's manager (`gUIManager`).
fn manager() -> UiCpp {
    direct::manager_of(core::ptr::null_mut())
}

/// `gUIManager->GetFormByID(id)`.
fn form_by_id(id: u32) -> UiCpp {
    direct::form_by_id(manager(), id as u32)
}

/// `form->GetControl(index)`.
fn ctl(form: UiCpp, index: u32) -> UiCpp {
    direct::control(form, index as u32)
}

/// A text handed in (the bytes of the call).
fn text(t: EeScreensShimText) -> &'static [u8] {
    if t.len == 0 || t.ptr.is_null() {
        return &[];
    }
    // SAFETY: a shim's text lives for the call it is handed to (and this one's use ends inside it)
    unsafe { core::slice::from_raw_parts(t.ptr, t.len) }
}

/// The out text's bytes appended (`EEShimOut`).
fn out(o: EeScreensShimOut, bytes: &[u8]) {
    // SAFETY: an out text is a live Vec<u8> for the call
    unsafe { crate::screens::game_cpp::ee_screens_shim_out(o.0, bytes.as_ptr(), bytes.len()) };
}

/// `dynamic_cast<K*>(control) != NULL` for a toolkit class `kind` (one base chain: the cast moves no pointer).
fn is(kind: Kind, control: UiCpp) -> bool {
    direct::is(kind, control as *const c_void)
}

/// `gUIManager->GetMainGameForm()` (the game manager's Rust record; NULL before the manager is made).
fn main_form() -> UiCpp {
    // SAFETY: the registered live manager's record
    ui_objects::manager().map_or(core::ptr::null_mut(), |m| unsafe { (*m).mMainGameForm })
}

/// A `GEText*` shell's Rust object (its only member, `mRust`), or NULL.
fn ge_text(text: isize) -> *mut EeGeText {
    if text == 0 {
        return core::ptr::null_mut();
    }
    // SAFETY: a live GEText shell: one pointer, the Rust object
    unsafe { *(text as *const *mut EeGeText) }
}

/// `text->SetFgColor(GEColor(red, green, blue))` on a `GEText*` shell.
fn text_set_fg(text: isize, red: f32, green: f32, blue: f32) {
    let t = ge_text(text);
    if t.is_null() {
        return;
    }
    // SAFETY: a live text; the colour is three floats (GEColor's layout)
    unsafe {
        let c = ee_ge_text_color(t, true);
        *c = red;
        *c.add(1) = green;
        *c.add(2) = blue;
    }
}

/// `list->GetCurrentSelection(*selection)` of a `UIListBox` (0 for another control).
fn list_selection(list: UiCpp, selection: EeScreensShimULongOut) -> i32 {
    let Some(l) = direct::list(list) else {
        return 0;
    };
    // SAFETY: a live list box; the out number of the call
    unsafe { ee_ui::listobj::ee_ui_list_current_selection(&l, selection.0) as i32 }
}

/// One of the file lists' methods on a `UIFileListBox` or `UIFileComboBox` (0 for another control).
fn file_list(control: UiCpp, call: EeUiFileListCall, a: isize) -> isize {
    let Some(l) = direct::get_ref::<EeUiFileList>(Kind::FileList, control as *const c_void) else {
        return 0;
    };
    // SAFETY: a live file list
    unsafe { ee_ui_file_list_call(&l, call, a) }
}

/// One of `UIHotKey`'s methods.
fn hot_key(key: usize, call: EeUiHotKeyCall, a: isize, b: isize) {
    direct::hotkey_call(key as *mut c_void, call, a, b);
}

/// One of `UIBackground`'s methods with the float buffer `f`.
fn background_f(background: usize, call: EeUiBgCall, a: isize, f: &mut [f32; 4]) {
    direct::background_call_f(background as *mut c_void, call, a, 0, f);
}

/// The background's rectangle (`GetRectangle()`), zero for an unknown one.
fn background_rect(background: usize) -> ee_ui::rect::UiRect {
    direct::with_background(background as *mut c_void, |r| r.mRectangle).unwrap_or_default()
}

// ---- forms and the manager

/// `form->GetControl(control)`.
pub(crate) fn sel_control(form: usize, control: u32) -> usize {
    ctl(ui(form), control) as usize
}

/// `form->GetControl(control)`.
pub(crate) fn form_control(form: usize, control: u32) -> usize {
    ctl(ui(form), control) as usize
}

/// `reinterpret_cast<EEUIFMainGame*>(form)->GetControl(control)`.
pub(crate) fn sci_main_control(form: usize, control: u32) -> usize {
    ctl(ui(form), control) as usize
}

/// `gUIManager->GetFormByID(form)->GetControl(control)`.
pub(crate) fn manager_form_control(form: u32, control: u32) -> usize {
    ctl(form_by_id(form), control) as usize
}

/// `gUIManager->GetFormByID(id)`.
pub(crate) fn uh_form(id: u32) -> usize {
    form_by_id(id) as usize
}

/// `gUIManager->GetFormByID(kFormScenarioIntro)`.
pub(crate) fn sci_form() -> usize {
    form_by_id(EEFormID::kFormScenarioIntro as u32) as usize
}

/// `gUIManager->GetFormByID(kFormCampaignScenarioSelect)` (the answer unused).
pub(crate) fn tp_csel_form() {
    form_by_id(EEFormID::kFormCampaignScenarioSelect as u32);
}

/// `form->GetBackgroundByID(id)`.
pub(crate) fn form_background(form: usize, id: u32) -> usize {
    direct::form_call(ui(form), EeUiFormCall::BackgroundById, id as u32 as isize, 0) as usize
}

/// `form->RemoveBackground(background)`.
pub(crate) fn form_remove_background(form: usize, background: usize) {
    direct::form_call(ui(form), EeUiFormCall::RemoveBackground, background as isize, 0);
}

/// `form->LockDrawBackground()`.
pub(crate) fn form_lock_background(form: usize) {
    direct::form_call(ui(form), EeUiFormCall::LockDraw, 1, 0);
}

/// `form->UnlockDrawBackground()`.
pub(crate) fn form_unlock_background(form: usize) {
    direct::form_call(ui(form), EeUiFormCall::LockDraw, 0, 0);
}

/// `gUIManager->GetFormByID(form)->GetMusicFileName()`.
pub(crate) fn form_music(form: u32, o: EeScreensShimOut) {
    let p = direct::form_call(form_by_id(form), EeUiFormCall::MusicFileName, 0, 0);
    // SAFETY: the form's NUL-terminated music file name (or NULL)
    out(o, &unsafe { direct::c_bytes(p as *const c_void) });
}

/// `gUIManager->GetFormByID(form)->SetMusicFileName(text)`.
pub(crate) fn form_set_music(form: u32, t: EeScreensShimText) {
    let name = direct::c_text(text(t));
    direct::form_call(form_by_id(form), EeUiFormCall::SetMusicFileName, name.as_ptr() as isize, 0);
}

/// `form->AddHotKey(*key, 0)`.
pub(crate) fn form_add_hot_key(form: usize, key: usize) {
    direct::form_call(ui(form), EeUiFormCall::AddHotKey, key as isize, 0);
}

/// `form->AddControl(control, group)`.
pub(crate) fn form_add_control(form: usize, control: usize, group: u32) {
    direct::form_call(ui(form), EeUiFormCall::AddControl, control as isize, group as u32 as isize);
}

/// `form->RemoveControl(control, flag)`.
pub(crate) fn form_remove_control(form: usize, control: usize, flag: u32) {
    direct::form_call(ui(form), EeUiFormCall::RemoveControl, control as isize, flag as u32 as isize);
}

/// `form->GetManager()->GetUITextureBitDepth()`.
pub(crate) fn form_ui_bit_depth(form: usize) -> u32 {
    direct::manager_call(direct::manager_of(ui(form)), EeUiManagerCall::TextureBitDepth, 0, 0, 0) as u32
}

/// `form->GetManager()->GetScreen()`.
pub(crate) fn form_screen(form: usize) -> u32 {
    direct::manager_call(direct::manager_of(ui(form)), EeUiManagerCall::Screen, 0, 0, 0) as u32
}

/// `form->GetRectangle().Contains(form->GetMouseLocation())` (edges included).
pub(crate) fn sc_ch_mouse_inside(form: usize) -> bool {
    let r = direct::form_call(ui(form), EeUiFormCall::Rectangle, 0, 0) as *const ee_ui::rect::UiRect;
    let m = direct::form_call(ui(form), EeUiFormCall::MouseLocation, 0, 0) as *const [f32; 2];
    if r.is_null() || m.is_null() {
        return false;
    }
    // SAFETY: the form's rectangle and mouse location (GERectangle's and GE2DPoint's layouts)
    let (r, [x, y]) = unsafe { (*r, *m) };
    x >= r.left && x <= r.right && y >= r.top && y <= r.bottom
}

/// `gUIManager->Pop()`.
pub(crate) fn manager_pop() {
    direct::manager_call(manager(), EeUiManagerCall::Pop, 0, 0, 0);
}

/// `gUIManager->SwapForm(gUIManager->GetFormByID(form))`.
pub(crate) fn manager_swap(form: u32) {
    let f = form_by_id(form);
    direct::manager_call(manager(), EeUiManagerCall::SwapForm, f as isize, 0, 0);
}

/// `gUIManager->SetMusicVolume(volume)`.
pub(crate) fn rc_ui_music_volume(volume: f32) {
    direct::manager_call_f(manager(), EeUiManagerCall::SetMusicVolume, 0, 0, 0, &mut [volume, 0.0, 0.0, 0.0]);
}

// ---- the game manager's record

/// `gUIManager->GetMainGameForm() != NULL`.
pub(crate) fn gv_main_form() -> bool {
    !main_form().is_null()
}

/// `gUIManager->GetMainGameForm()`.
pub(crate) fn sci_main_form() -> usize {
    main_form() as usize
}

/// `gUIManager->GetInScenarioEditor()`.
pub(crate) fn civf_in_scenario_editor() -> bool {
    // SAFETY: the registered live manager's record
    ui_objects::manager().is_some_and(|m| unsafe { (*m).mInScenarioEditor })
}

/// `gUIManager->GetMainGameForm()->GetEntityGroup(group)->Disable()`.
pub(crate) fn main_form_group_disable(group: u32) {
    let g = direct::form_call(main_form(), EeUiFormCall::EntityGroup, group as u32 as isize, 0);
    direct::group_call(g as UiCpp, EeUiEntityGroupCall::Disable, 0);
}

/// `gUIManager->GetMainGameForm()->GetBackgroundByID(id)->SetVisibility(visible)`.
pub(crate) fn main_form_background_visible(id: u32, visible: bool) {
    let b = direct::form_call(main_form(), EeUiFormCall::BackgroundById, id as u32 as isize, 0);
    direct::background_call(b as UiCpp, EeUiBgCall::SetVisibility, visible as isize, 0);
}

/// `gUIManager->GetMainGameForm()->GetControl(kMainGameLargeCivBuilderAlert)`.
pub(crate) fn cbh_main_alert_button() -> usize {
    ctl(main_form(), EEMainGameControl::kMainGameLargeCivBuilderAlert as u32) as usize
}

// ---- controls

/// `form->GetControl(control)->SetTriggerEvent(kControlTriggerRangeChanged, event)`.
pub(crate) fn control_set_range_trigger(form: usize, control: u32, event: usize) {
    let trigger = ee_ui::ids::UIControlTriggerID::kControlTriggerRangeChanged as isize;
    direct::control_call(ctl(ui(form), control), EeUiControlCall::SetTrigger, trigger, event as isize);
}

/// `form->GetControl(kChatTextEditBox)->SetTriggerEvent(kControlTriggerEnterPressed, event)`.
pub(crate) fn chat_set_enter_trigger(form: usize, event: usize) {
    let trigger = ee_ui::ids::UIControlTriggerID::kControlTriggerEnterPressed as isize;
    let c = ctl(ui(form), EEChatControl::kChatTextEditBox as u32);
    direct::control_call(c, EeUiControlCall::SetTrigger, trigger, event as isize);
}

/// `control->GetId()`.
pub(crate) fn control_id(control: usize) -> u32 {
    direct::with_fields(ui(control), |r| r.mId as u32).unwrap_or(0)
}

/// `control->GetIndex()`.
pub(crate) fn control_index(control: usize) -> u32 {
    direct::with_fields(ui(control), |r| r.mIndex as u32).unwrap_or(0)
}

/// `control->GetBorderThickness()`.
pub(crate) fn control_border(control: usize) -> u32 {
    direct::with_fields(ui(control), |r| r.mBorderThickness as u32).unwrap_or(0)
}

/// `form->GetControl(control)->GetStringTableID()`.
pub(crate) fn control_string_id(form: usize, control: u32) -> u32 {
    direct::with_fields(ctl(ui(form), control), |r| r.mStringTableID as u32).unwrap_or(0)
}

/// `form->GetControl(control)->SetStringTableID(id)`.
pub(crate) fn control_set_string_id(form: usize, control: u32, id: u32) {
    direct::with_fields(ctl(ui(form), control), |r| r.mStringTableID = id as u32);
}

/// `dynamic_cast<UIEditBox*>(form->GetControl(control)) != NULL`.
pub(crate) fn sc_ce_is_edit(form: usize, control: u32) -> bool {
    is(Kind::Edit, ctl(ui(form), control))
}

/// `dynamic_cast<UITextLabel*>(form->GetControl(control)) != NULL`.
pub(crate) fn sc_ce_is_label(form: usize, control: u32) -> bool {
    is(Kind::Label, ctl(ui(form), control))
}

// ---- labels

/// `label->GetText(0)`.
pub(crate) fn label_text_out(label: usize, o: EeScreensShimOut) {
    out(o, &label_text(ui(label)));
}

/// `label->SetText(text)`.
pub(crate) fn label_set_text_in(label: usize, t: EeScreensShimText) {
    label_set_text(ui(label), text(t));
}

/// `label->AppendText(text)` (no class overrides it: `SetText(text, false)`).
fn label_append(label: UiCpp, bytes: &[u8]) {
    let t = direct::c_text(bytes);
    direct::label_call(label, EeUiLabelCall::SetText, t.as_ptr() as isize, 0);
}

/// `label->AppendText(text)`.
pub(crate) fn label_append_text(label: usize, t: EeScreensShimText) {
    label_append(ui(label), text(t));
}

/// `label->DeleteArray()`.
pub(crate) fn label_delete_array(label: usize) {
    direct::label_call(ui(label), EeUiLabelCall::DeleteArray, 0, 0);
}

/// `form->GetControl(control)` as a label: `GetGEText()->SetFgColor(GEColor(red, green, blue))`.
pub(crate) fn label_text_colour(form: usize, control: u32, red: f32, green: f32, blue: f32) {
    let t = direct::label_call(ctl(ui(form), control), EeUiLabelCall::Text, 0, 0).unwrap_or(0);
    text_set_fg(t, red, green, blue);
}

/// `form->GetControl(control)` as a combo box: `GetTextLabel()->GetGEText()->SetFgColor(GEColor(red, green, blue))`.
pub(crate) fn combo_text_colour(form: usize, control: u32, red: f32, green: f32, blue: f32) {
    let label = direct::combo_call(ctl(ui(form), control), EeUiComboCall::Part, 4, 0).unwrap_or(0);
    let t = direct::label_call(label as UiCpp, EeUiLabelCall::Text, 0, 0).unwrap_or(0);
    text_set_fg(t, red, green, blue);
}

/// `static_cast<UITextLabel*>(form->GetControl(control))->GetTextAsInt(0)` (`atoi` of line 0).
pub(crate) fn sc_ds_label_number(form: usize, control: u32) -> u32 {
    atoi(&label_text(ctl(ui(form), control))) as u32
}

/// `dynamic_cast<UITextLabel*>(gUIManager->GetFormByID(kFormDebugSound)->GetControlById(id))`.
pub(crate) fn debug_sound_label(id: u32) -> usize {
    let form = form_by_id(EEFormID::kFormDebugSound as u32);
    let c = direct::form_call(form, EeUiFormCall::ControlById, id as u32 as isize, 0) as UiCpp;
    if is(Kind::Label, c) {
        c as usize
    } else {
        0
    }
}

/// `gUIManager->GetFormByID(kFormChatLog)->GetControl(kChatLogChatLogTextBox)->AppendText(text)`.
pub(crate) fn tp_cl_append(t: EeScreensShimText) {
    let form = form_by_id(EEFormID::kFormChatLog as u32);
    label_append(ctl(form, EEChatLogControl::kChatLogChatLogTextBox as u32), text(t));
}

/// The predefined civilization form's control `index` (`EEScreensPdcsControl`).
fn pdcs_control(index: u32) -> UiCpp {
    ctl(form_by_id(EEFormID::kFormPredefinedCiv as u32), index)
}

/// `EEScreensPdcsControl(5)->SetText(text)` (a label).
pub(crate) fn tp_pdcs_label(t: EeScreensShimText) {
    label_set_text(pdcs_control(5), text(t));
}

// ---- buttons

/// `static_cast<UICheckBox*>(check)->GetTextLabel()`.
pub(crate) fn check_box_label(check: usize) -> usize {
    direct::button_call(ui(check), EeUiButtonCall::TextLabel, 0, 0).unwrap_or(0) as usize
}

/// `static_cast<UIButton*>(form->GetControl(control))->GetGEText()->GetFont()`.
pub(crate) fn button_font(form: usize, control: u32) -> usize {
    let t = ge_text(direct::button_call(ctl(ui(form), control), EeUiButtonCall::Text, 0, 0).unwrap_or(0));
    if t.is_null() {
        return 0;
    }
    // SAFETY: a live text
    unsafe { ee_ge_text_font(t) as usize }
}

/// `atoi(static_cast<UIButton*>(form->GetControl(control))->GetGEText()->GetText())`.
pub(crate) fn sc_ds_button_number(form: usize, control: u32) -> u32 {
    let t = ge_text(direct::button_call(ctl(ui(form), control), EeUiButtonCall::Text, 0, 0).unwrap_or(0));
    if t.is_null() {
        return 0;
    }
    // SAFETY: a live text and its string (a UWideString it holds)
    let bytes = unsafe { wide_bytes(ee_ge_text_string(t) as *const CppWide) };
    atoi(&bytes) as u32
}

/// `static_cast<UIBlinkingButton*>(button)->SetIsBlinking(value)`.
pub(crate) fn cbh_button_blink(button: usize, value: bool) {
    direct::button_call(ui(button), EeUiButtonCall::BlinkSetIsBlinking, value as isize, 0);
}

// ---- lists and combo boxes

/// `static_cast<UILBString*>(control)->GetCurrentSelection(*selection)`.
pub(crate) fn sel_list(control: usize, selection: EeScreensShimULongOut) -> i32 {
    list_selection(ui(control), selection)
}

/// `static_cast<UIComboBox*>(control)->GetCurrentSelection(*selection)`.
pub(crate) fn sel_combo(control: usize, selection: EeScreensShimULongOut) -> i32 {
    if !direct::is(Kind::Combo, control as *const c_void) {
        return 0;
    }
    // SAFETY: a live combo box; the out number of the call
    unsafe { direct::combo_current_selection(control as *mut c_void, selection.0) as i32 }
}

/// `EEScreensPdcsControl(3)->GetCurrentSelection(*selection)`.
pub(crate) fn pdcs_selection(selection: EeScreensShimULongOut) -> i32 {
    list_selection(pdcs_control(3), selection)
}

/// `EEScreensPdcsControl(3)->GetData(selection)`.
pub(crate) fn pdcs_line(selection: u32, o: EeScreensShimOut) {
    out(o, &direct::list_line(pdcs_control(3), selection as u32 as isize).unwrap_or_default());
}

/// `static_cast<EECBUIListBox*>(list)->SetAutoSelect(value)` (UIListBox's).
pub(crate) fn cb_list_set_auto_select(list: usize, value: bool) {
    direct::list_call(ui(list), EeUiListCall::SetAutoSelect, value as isize, 0);
}

/// `CBB(list)->UILBString::CopyData()` (the base's).
pub(crate) fn cbb_base_copy_data(list: usize) -> i64 {
    direct::list_call(ui(list), EeUiListCall::CopyData, 0, 0).unwrap_or(0) as i32 as i64
}

/// `static_cast<UIFileComboBox*>(form->GetControl(control))->InsertLine(text, index)` (UIComboBox's).
pub(crate) fn combo_insert_line(form: usize, control: u32, t: EeScreensShimText, index: u32) {
    let line = direct::c_text(text(t));
    direct::combo_call(
        ctl(ui(form), control),
        EeUiComboCall::InsertLine,
        line.as_ptr() as isize,
        index as u32 as isize,
    );
}

/// `static_cast<UIFileComboBox*>(form->GetControl(control))->SetCurrentSelection(index)` (UIComboBox's).
pub(crate) fn combo_select(form: usize, control: u32, index: u32) {
    direct::combo_call(ctl(ui(form), control), EeUiComboCall::SetCurrentSelection, index as u32 as isize, 0);
}

// ---- file lists (UIFileListBox, UIFileComboBox: their own Rust file list)

/// `static_cast<UIFileComboBox*>(form->GetControl(control))->AddValidExtension(extension)`.
pub(crate) fn combo_add_extension(form: usize, control: u32, extension: EeScreensShimText) {
    let e = direct::c_text(text(extension));
    file_list(ctl(ui(form), control), EeUiFileListCall::AddExtension, e.as_ptr() as isize);
}

/// `static_cast<UIFileComboBox*>(form->GetControl(control))->SetSearchPaths(path)`.
pub(crate) fn combo_set_paths(form: usize, control: u32, path: usize) {
    file_list(ctl(ui(form), control), EeUiFileListCall::SetSearchPaths, path as isize);
}

/// `static_cast<UIFileComboBox*>(form->GetControl(control))->CreateEntries(1)`.
pub(crate) fn combo_create(form: usize, control: u32) {
    file_list(ctl(ui(form), control), EeUiFileListCall::CreateEntries, 1);
}

/// `static_cast<UIFileListBox*>(list)->AddValidExtension(extension)`.
pub(crate) fn file_list_add_extension(list: usize, extension: EeScreensShimText) {
    let e = direct::c_text(text(extension));
    file_list(ui(list), EeUiFileListCall::AddExtension, e.as_ptr() as isize);
}

/// `static_cast<UIFileListBox*>(list)->SetSearchPaths(path)`.
pub(crate) fn file_list_set_paths(list: usize, path: usize) {
    file_list(ui(list), EeUiFileListCall::SetSearchPaths, path as isize);
}

/// `static_cast<UIFileListBox*>(list)->CreateEntries(1)`.
pub(crate) fn file_list_create(list: usize) {
    file_list(ui(list), EeUiFileListCall::CreateEntries, 1);
}

/// `dynamic_cast<UIFileListBox*>(control)` (a file combo box is no list: its file list's C++ object is a combo).
pub(crate) fn cbh_as_file_list(control: usize) -> usize {
    if is(Kind::FileList, ui(control)) && is(Kind::List, ui(control)) {
        control
    } else {
        0
    }
}

/// `dynamic_cast<EECBUIListBox*>(control)`: a list box of the builder's kind.
pub(crate) fn cbh_as_list(control: usize) -> usize {
    if direct::list_kind(ui(control)) == Some(ee_ui::listobj::EeUiListKind::CivBuilder) {
        control
    } else {
        0
    }
}

/// `list->AddValidExtension(UString(".civ"))`.
pub(crate) fn cbh_fl_add_extension(list: usize) {
    file_list(ui(list), EeUiFileListCall::AddExtension, c".civ".as_ptr() as isize);
}

/// `list->CreateEntries(1)`.
pub(crate) fn cbh_fl_create_entries(list: usize) {
    file_list(ui(list), EeUiFileListCall::CreateEntries, 1);
}

/// `list->GetCurrentSelection(*index)`.
pub(crate) fn cbh_fl_selection(list: usize, index: EeScreensShimULongOut) -> i32 {
    list_selection(ui(list), index)
}

/// `list->GetData(line)`.
pub(crate) fn cbh_fl_line(list: usize, line: u32, o: EeScreensShimOut) {
    out(o, &direct::list_line(ui(list), line as u32 as isize).unwrap_or_default());
}

/// `list->DeleteSelectedFile()`.
pub(crate) fn cbh_fl_delete(list: usize) -> i32 {
    file_list(ui(list), EeUiFileListCall::DeleteSelected, 0) as i32
}

// ---- hot keys

/// `key->SetKey(code)`.
pub(crate) fn hot_key_set_key(key: usize, code: u32) {
    hot_key(key, EeUiHotKeyCall::SetKey, code as u32 as isize, 0);
}

/// `key->SetJustPressedEvent(event)`.
pub(crate) fn hot_key_set_just_pressed(key: usize, event: usize) {
    hot_key(key, EeUiHotKeyCall::SetEvent, 1, event as isize);
}

// ---- backgrounds

/// `background->GetRectangle().mLeft`.
pub(crate) fn background_left(background: usize) -> f32 {
    background_rect(background).left
}

/// `background->GetRectangle().mTop`.
pub(crate) fn background_top(background: usize) -> f32 {
    background_rect(background).top
}

/// `background->GetRectangle().mRight`.
pub(crate) fn background_right(background: usize) -> f32 {
    background_rect(background).right
}

/// `background->SetRectangle(GERectangle(left, top, right, bottom))` (the floats as UIF4 lays a rectangle out:
/// bottom, left, right, top).
pub(crate) fn background_set_rect(background: usize, left: f32, top: f32, right: f32, bottom: f32) {
    background_f(background, EeUiBgCall::SetRectangle, 0, &mut [bottom, left, right, top]);
}

/// `background->SetVisibility(visible)`.
pub(crate) fn background_set_visible(background: usize, visible: bool) {
    direct::background_call(ui(background), EeUiBgCall::SetVisibility, visible as isize, 0);
}

// ---- the predefined civilization form's controls

/// `EEScreensPdcsControl(index)`.
pub(crate) fn sc_pdcs_control(index: u32) -> usize {
    pdcs_control(index) as usize
}

/// `EEScreensPdcsControl(5)->SetDisplayMode(kDisplayModeHidden)` (UIControl's, not virtual).
pub(crate) fn sc_pdcs_hide_label() {
    let hidden = ee_ui::ids::UIDisplayMode::kDisplayModeHidden as isize;
    direct::control_call(pdcs_control(5), EeUiControlCall::SetDisplayMode, hidden, 0);
}

// ---- the screens' control calls (LLE/UI round 11: once EEScreens.cpp's one-statement shims; each the same inward
// call the C++ forwarder made, on the control's Rust object)

/// `GEColor` of player `player` (`gWorld.GetPlayer(player)->GetColor()`; white for a missing player).
fn player_colour(player: u32) -> [f32; 3] {
    let p = crate::gamecpp::state::player(player as usize);
    if p == 0 {
        return [1.0; 3];
    }
    // SAFETY: a live player's objects record
    let c = unsafe { &(*ee_sim::units::player_objects::objects_of(p as u64)).mColor };
    [c.red, c.green, c.blue]
}

/// `static_cast<UITextureBackground*>(background)->GetTextureFileName()`.
pub(crate) fn background_texture_file(background: usize, o: EeScreensShimOut) {
    if let Some(bytes) = direct::with_background(background as *mut c_void, |r| {
        // SAFETY: a live background record; its name NULL or NUL-terminated
        unsafe { direct::c_bytes(r.mName as *const c_void) }
    }) {
        out(o, &bytes);
    }
}

/// `static_cast<UIButton*>(form->GetControl(control))->SetText(text, font)`.
pub(crate) fn button_set_text(form: usize, control: u32, t: EeScreensShimText, font: usize) {
    let mut w = CppWide::from_bytes(text(t));
    let p = &w as *const CppWide as isize;
    direct::button_call(ctl(ui(form), control), EeUiButtonCall::SetText, p, font as isize);
    // SAFETY: made here; the button copied it
    unsafe { w.free() };
}

/// `static_cast<UIFileListBox*>(list)->FindString(name, *index)` (the first line equal to the name).
pub(crate) fn file_list_find(list: usize, name: EeScreensShimText, index: EeScreensShimULongOut) -> bool {
    let Some(l) = direct::list(ui(list)) else {
        return false;
    };
    let name = direct::c_text(text(name));
    for i in 0..l.line_count(0) {
        // SAFETY: the line's NUL-terminated text
        if unsafe { direct::c_bytes(l.line_text(i) as *const c_void) } == name[..name.len() - 1] {
            // SAFETY: the out number of the call
            unsafe { *index.0 = i as u32 };
            return true;
        }
    }
    false
}

/// `static_cast<UIFileListBox*>(list)->ChangeSelectionIndex(index, true, false)`.
pub(crate) fn list_select(list: usize, index: u32) {
    if let Some(l) = direct::list(ui(list)) {
        let slot = ee_ui::listobj::EeUiListSlot::ChangeSelectionIndex;
        // SAFETY: a live list box
        unsafe { ee_ui::listobj::ee_ui_list_virtual(&l, slot, index as u32 as isize, 1, 0, core::ptr::null_mut()) };
    }
}

/// `static_cast<UIFileListBox*>(list)->SetScrollBarCurrentRange(index)`.
pub(crate) fn list_scroll_to(list: usize, index: u32) {
    direct::list_call(ui(list), EeUiListCall::SetScrollValue, index as u32 as isize, 0);
}

/// `static_cast<UIButton*>(form->GetControl(control))->GetGEText()->SetFgColor(the player's colour)`.
pub(crate) fn button_text_player_colour(form: usize, control: u32, player: u32) {
    let [r, g, b] = player_colour(player);
    text_set_fg(direct::button_call(ctl(ui(form), control), EeUiButtonCall::Text, 0, 0).unwrap_or(0), r, g, b);
}

/// `static_cast<UITextLabel*>(form->GetControl(control))->GetGEText()->SetFgColor(the player's colour)`.
pub(crate) fn label_text_player_colour(form: usize, control: u32, player: u32) {
    let [r, g, b] = player_colour(player);
    text_set_fg(direct::label_call(ctl(ui(form), control), EeUiLabelCall::Text, 0, 0).unwrap_or(0), r, g, b);
}

/// `status->SetText(text, font)` of a `UIStatusBar`.
fn status_set_text(bar: UiCpp, bytes: &[u8], font: usize) {
    let mut w = CppWide::from_bytes(bytes);
    let mut f = [0.0f32; 4];
    direct::status_call(bar, EeUiStatusBarCall::SetText, &w as *const CppWide as isize, font as isize, &mut f);
    // SAFETY: made here; the bar copied it
    unsafe { w.free() };
}

/// `static_cast<UIStatusBar*>(bar)->SetText(UWideString(), gFontTahoma8)`.
pub(crate) fn status_bar_clear_text(bar: usize) {
    status_set_text(ui(bar), b"", get!(gFontTahoma8) as usize);
}

/// `static_cast<UIStatusBar*>(form->GetControl(control))->SetText(text, NULL)`.
pub(crate) fn tp_pgs_bar(form: usize, control: u32, t: EeScreensShimText) {
    status_set_text(ctl(ui(form), control), text(t), 0);
}

/// `*bar(to)->GetGEText() = *bar(from)->GetGEText()` (two status bars of the form).
pub(crate) fn bar_copy_text_style(form: usize, from: u32, to: u32) {
    let text_of = |c: u32| {
        let mut f = [0.0f32; 4];
        ge_text(direct::status_call(ctl(ui(form), c), EeUiStatusBarCall::Text, 0, 0, &mut f).unwrap_or(0))
    };
    let (src, dst) = (text_of(from), text_of(to));
    if !src.is_null() && !dst.is_null() {
        // SAFETY: two live texts
        unsafe { ee_render::ge::smallobj::ee_ge_text_assign(dst, src) };
    }
}

/// The post-game line graph's `AddGraphSeries(pairs, count, series, the record's colour)`.
pub(crate) fn pgs_graph_add_series(form: usize, pairs: usize, count: u32, series: u32, record: u32) {
    use crate::gamecpp::stats_history::{ee_screenscpp_pr_blue, ee_screenscpp_pr_green, ee_screenscpp_pr_red};
    let graph = ctl(ui(form), crate::screens::ui_ids::EEPostGameSummaryControl::kPostGameLineGraph as u32);
    let mut f = [ee_screenscpp_pr_red(record), ee_screenscpp_pr_green(record), ee_screenscpp_pr_blue(record), 0.0];
    let call = ee_ui::graphobj::EeUiGraphCall::AddGraphSeries;
    let (a, b, c) = (series as u32 as isize, pairs as isize, count as u32 as isize);
    // SAFETY: a live graph; the pairs live for the call
    direct::with_graph(graph, |g| unsafe { g.call(call, a, b, c, f.as_mut_ptr()) });
}

/// `EEUIShell::Op(form->GetControl(control), EE_SCREENS_SKOP_SG_SET_UNIT, the current player's first selected unit)`.
pub(crate) fn sc_hk_group_button(form: usize, control: u32) {
    let player = crate::screens::es_direct::current_player();
    if player == 0 {
        return;
    }
    // SAFETY: a live player's objects record and its selected group
    let unit = unsafe {
        let g = (*ee_sim::units::player_objects::objects_of(player as u64)).mSelectedGroup;
        ee_sim::units::group_host::ee_units_group_unit(g.cast(), 0)
    };
    let op = crate::screens::shells_saved::EE_SCREENS_SKOP_SG_SET_UNIT;
    crate::screens::shells_ffi::op_of(ctl(ui(form), control), op, unit as i64, 0);
}

/// `form->GetControl(control)->SetRectangle(the post-game summary's scratch rectangle)`.
pub(crate) fn sc_pgs_apply_r(form: usize, control: u32) {
    let c = ctl(ui(form), control);
    let r = direct::fields(c);
    if r.is_null() {
        return;
    }
    let slot = crate::screens::scratch::EeScreensScratch::kScratchPgsRectangle;
    // SAFETY: a plain scratch slot of four floats (its zeros until set)
    let [left, top, right, bottom] =
        unsafe { *(crate::screens::scratch::ee_screens_scratch(slot, 16, 4, None) as *const [f32; 4]) };
    // the C++ shim's `GERectangle(left, top, right, bottom)`: SetRectangle reads `UIF4`'s order (the members' order,
    // bottom, left, right, top), not the register's
    let mut v = [bottom, left, right, top];
    // SAFETY: the live control and its record; four floats in `UIF4`'s order
    unsafe { ee_ui::controlobj::ee_ui_control_set_rectangle(r, c, v.as_mut_ptr()) };
}

/// `ee_screens_civ_fill_list(form->GetControl(control))`.
pub(crate) fn sc_pdcs_fill(form: usize, control: u32) {
    crate::screens::civ_whole_ffi::ee_screens_civ_fill_list(ctl(ui(form), control));
}

/// `static_cast<UIFileComboBox*>(form->GetControl(kCampaignEditorBackgroundImageComboBox))->GetListBox()
/// ->GetData(index).EqualsIgnoreCase(text)` (`PlatMbsICmp`).
pub(crate) fn tp_ce_bg_equals(form: usize, index: u32, t: EeScreensShimText) -> bool {
    let id = crate::screens::ui_ids::EECampaignEditorControl::kCampaignEditorBackgroundImageComboBox as u32;
    let list = direct::combo_list(ctl(ui(form), id));
    let line = direct::list_line(list, index as u32 as isize).unwrap_or_default();
    let (a, b) = (direct::c_text(&line), direct::c_text(text(t)));
    // SAFETY: two NUL-terminated strings
    unsafe { ee_base::plat_core::string::PlatMbsICmp(a.as_ptr(), b.as_ptr()) == 0 }
}

// ---- the events' members (LLE/UI round 11: a UIEvent's class is its record's kind, ee_ui eventobj.rs)

/// `((UIEvent*)event)->ProcessEvent(NULL, entity)`.
pub(crate) fn event_process(event: usize, entity: usize) {
    let rec = crate::gamecpp::records::ui_event(event);
    // SAFETY: a live event (the caller's)
    unsafe { ee_ui::eventobj::ee_ui_event_process(rec, core::ptr::null_mut(), entity as *mut c_void) };
}

/// `((UIESliderChange*)event)->AddString(0.0f, text)`: the slider change's string for the value 0.
pub(crate) fn slider_event_add_string(event: usize, text: crate::screens::game_cpp::EeScreensShimText) {
    // SAFETY: a live slider change event (the caller's); the text's bytes
    unsafe {
        if let Some(sc) = ee_ui::slider_change::from_ui_event(event as *mut c_void) {
            let bytes = if text.ptr.is_null() { &[][..] } else { core::slice::from_raw_parts(text.ptr, text.len) };
            let end = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
            sc.add(0.0, &bytes[..end]);
        }
    }
}

/// A save header's `LoadFromFile(file)` (gamecpp persist_parts.rs; `file` an `FSFileSpec*` or `FSFile*`: the same
/// address) as an `int32_t`.
pub(crate) fn header_load(header: usize, file: usize) -> i32 {
    let (header, file) = (header as *mut std::ffi::c_void, file as *mut std::ffi::c_void);
    crate::gamecpp::persist_parts::ee_gamecpp_hdr_load_from_file(header, file) as i32
}

// ---- EEScreens.cpp's control and question shims (LLE/UI round 12): the bitmap's corners and checks, the ping
// meter, the delete question; each the toolkit's own call on the control's kind record

/// `static_cast<UIBitmap*>(form->GetControl(control))`'s record (its kind record); NULL for another control.
fn bitmap_record(form: usize, control: u32) -> *mut ee_ui::mediaobj::EeUiBitmapFields {
    let c = ctl(ui(form), control);
    if !direct::control_is(c, ee_ui::controlobj::EeUiControlKind::Bitmap) {
        return core::ptr::null_mut();
    }
    direct::with_fields(c, |r| r.mKindRecord).unwrap_or(core::ptr::null_mut()).cast()
}

/// `static_cast<UIBitmap*>(form->GetControl(control))->GetBitmap()->SetTextureCoordinates(tl, tr, br, bl)`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn bitmap_set_corners(
    form: usize,
    control: u32,
    tlu: f32,
    tlv: f32,
    tru: f32,
    trv: f32,
    bru: f32,
    brv: f32,
    blu: f32,
    blv: f32,
) {
    let r = bitmap_record(form, control);
    if r.is_null() {
        return;
    }
    // SAFETY: a live bitmap control's record; its bitmap is NULL or a live GEBitmap
    let bmp = unsafe { ee_render::ge::cppobj::counted::<ee_render::ge::bmpobj::EeGeBitmap>((*r).mBitmap as usize) };
    if bmp.is_null() {
        return;
    }
    let q = [[tlu, tlv], [tru, trv], [bru, brv], [blu, blv]];
    // SAFETY: a live bitmap; the four coordinates (two floats each, GETextureCoordinate's layout) live for the call
    unsafe {
        ee_render::ge::bmpobj::ee_ge_bmp_quad(
            bmp,
            ee_render::ge::bmpobj::EeGeBmpQuadCall::SetUvs,
            q[0].as_ptr().cast(),
            q[1].as_ptr().cast(),
            q[2].as_ptr().cast(),
            q[3].as_ptr().cast(),
        )
    }
}

/// `static_cast<UIBitmap*>(form->GetControl(control))->SetBitmap(gUIManager->GetCheckDownOn())` (`on`) or
/// `GetCheckDownOff()`.
fn le_bitmap(form: usize, control: u32, on: bool) {
    let r = bitmap_record(form, control);
    if r.is_null() {
        return;
    }
    let b = direct::manager_call(manager(), EeUiManagerCall::Bitmap, if on { 14 } else { 12 }, 0, 0);
    // SAFETY: a live bitmap control's record (its host stored by its Init)
    unsafe { ee_ui::mediaobj::bitmap_call(r, (*r).mBitmapHost, ee_ui::mediaobj::EeUiBitmapCall::SetBitmap, b) };
}

pub(crate) fn rc_le_bitmap_on(form: usize, control: u32) {
    le_bitmap(form, control, true)
}

pub(crate) fn rc_le_bitmap_off(form: usize, control: u32) {
    le_bitmap(form, control, false)
}

/// `static_cast<EEUICPing*>(form->GetControl(control))->SetPing(ping)`.
pub(crate) fn rc_le_ping(form: usize, control: u32, ping: f32) {
    let c = ctl(ui(form), control);
    if !direct::control_is(c, ee_ui::controlobj::EeUiControlKind::Ping) {
        return;
    }
    let r = direct::with_fields(c, |r| r.mKindRecord).unwrap_or(core::ptr::null_mut());
    // SAFETY: a live ping meter, its record (the kind record) and the control (its host)
    unsafe { crate::screens::hud_ctl_ffi::ee_screens_ping_set(r.cast(), c, ping) };
}

/// The delete question's Yes: `((UIFileListBox*)list)->DeleteSelectedFile()`.
unsafe extern "C" fn delete_selected_file(list: *mut c_void) {
    file_list(list as UiCpp, EeUiFileListCall::DeleteSelected, 0);
}

/// `gUIManager->DisplayQuestion(text, true, (UIForm*)form->GetControl(control), <delete the selected file>, 0)`.
pub(crate) fn tp_question_delete(form: usize, control: u32, t: EeScreensShimText) {
    let list = ctl(ui(form), control);
    question(manager(), text(t), list, Some(delete_selected_file), None);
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
fn question(manager: UiCpp, t: &[u8], data: *mut c_void, yes: Option<Callback>, no: Option<Callback>) {
    error_display(manager, EE_SCREENS_DIALOG_QUESTION, t, data, yes, no, false);
}

/// `gUIManager->DisplayMessage(text, true, NULL, callback, flag)`.
fn message(t: &[u8], callback: Option<Callback>, flag: bool) {
    error_display(manager(), EE_SCREENS_DIALOG_MESSAGE, t, core::ptr::null_mut(), callback, None, flag);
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
    question(manager(), text(t), ui(form), Some(restore_default_yes), None)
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
    question(manager(), text(t), save, answer(EE_SCREENS_QA_SAVE_YES, post), Some(drop_save))
}

/// The lobby's boot question on the slot copy.
pub(crate) fn tp_le_boot_question(t: EeScreensShimText) {
    let copy = scratch_ptr(S::kScratchLobbyBoot);
    question(manager(), text(t), copy, answer(EE_SCREENS_QA_BOOT, 0), answer(EE_SCREENS_QA_BOOT, 1))
}

/// The in-game options' questions (`manager->DisplayQuestion(text, true, NULL, <yes>, 0)`).
pub(crate) fn tp_go_question(m: usize, yes: u32, t: EeScreensShimText) {
    question(ui(m), text(t), core::ptr::null_mut(), answer(EE_SCREENS_QA_GO_YES, yes), None)
}

/// The campaign editor's questions on its form.
pub(crate) fn tp_ce_question(m: usize, form: usize, index: u32, t: EeScreensShimText) {
    question(ui(m), text(t), ui(form), answer(EE_SCREENS_QA_CE_YES, index), answer(EE_SCREENS_QA_CE_NO, index))
}

/// `static_cast<EEUISCIFormManager*>(form->GetFormManager())` (UIFormManager its first base).
pub(crate) fn sci_form_manager(form: usize) -> usize {
    direct::form_call(ui(form), EeUiFormCall::FormManager, 0, 0) as usize
}

/// `form->SetFormManager(new EEPGSFormManager)` (a Rust-made manager: ee_ui direct.rs).
pub(crate) fn pgs_new_manager(form: usize) {
    direct::form_call(ui(form), EeUiFormCall::SetFormManager, direct::post_game_manager_new() as isize, 0);
}
/// `delete control` (a `UIControl*` no form holds).
pub(crate) fn control_delete(control: usize) {
    direct::control_delete(ui(control));
}
/// `delete key` (a `UIHotKey*`).
pub(crate) fn hot_key_delete(key: usize) {
    direct::hot_key_delete(ui(key));
}

/// `form->SetFormManager(m)`.
pub(crate) fn sci_form_set_manager(form: usize, m: usize) {
    direct::form_call(ui(form), EeUiFormCall::SetFormManager, m as isize, 0);
}

/// `background->Open()` (UIBackground's record is its first base).
pub(crate) fn background_open(background: usize) {
    // SAFETY: a live background
    unsafe {
        ee_ui::bgobj::ee_ui_bg_virtual(
            background as *mut EeUiBackgroundFields,
            ee_ui::bgobj::EeUiBgSlot::Open,
            core::ptr::null(),
        )
    };
}

/// `background->LoadBackground()`.
pub(crate) fn background_load(background: usize) {
    // SAFETY: a live background
    unsafe {
        ee_ui::bgobj::ee_ui_bg_virtual(
            background as *mut EeUiBackgroundFields,
            ee_ui::bgobj::EeUiBgSlot::Load,
            core::ptr::null(),
        )
    };
}
