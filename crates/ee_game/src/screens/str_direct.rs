//! The screens' string shims Rust answers itself (LLE/UI lane, round 5 fork D): the calls of
//! [`Cpp`](crate::screens::game_cpp::Cpp) marked `= str_direct::name` in game_cpp.rs. Each was a one-statement C++
//! shim of `UI Events/EEScreens.cpp`, `User Interface Thread/EEUserInterface.cpp` or
//! `Civilization Builder/EECivilizationBuilder.cpp` whose statement only made, read, assigned, appended or freed a
//! `UString` / `UWideString` (a scratch slot's, a global's, a call record's), read a language string into one
//! (`gResource->GetString`) or handed one's text out (`EEShimOut`). Since the strings are handles to Rust-owned
//! records (ee_base ustring handle.rs), the Rust makes the same record calls the C++ members made, in place.
//!
//! - `EEShimOut(out, wide)` hands out the string's first `GetTCHARLength()` bytes; `EEShimOut(out, ustring)` its
//!   text up to the terminator. A wide copy of a narrow string preserves those same UTF-8 bytes.
//! - `x = UWideString()` is `operator=` from an empty string, which only empties `x` (`ee_uwstring_assign` of a
//!   length-0 source: the buffer and capacity kept); the temporary itself is not made.
//! - `gResource->GetString(id, x)` assigns the resource bytes and returns kErrorOK. A missing id records
//!   native error 1814 and leaves the destination untouched.
//! - An `EEScratch<UWideString>` slot Rust reaches first is made as `EEScratchMake<UWideString>` makes it: the
//!   handle holding `ee_uwstring_new()`.
//!
//! The logic over `Cpp` and its tests on the recording fake are unchanged.

// (`c_ulong` is `u32` on Windows and `u64` on LP64: the casts between it and the calls' numbers stay)
#![allow(clippy::unnecessary_cast)]
#![cfg_attr(test, allow(dead_code))]

use core::ffi::{c_char, c_void};

use ee_base::string_ids::{
    IDS_CAMPAIGN_HAS_SCENARIO_WHICH_DIFFERS, IDS_CAMPAIGN_IN_PROGRESS_OF_COMPLETED,
    IDS_FILE_NAME_YOU_SPECIFIED_IS_RESERVED, IDS_FORMAT_PERCENT_6_2G, IDS_LEFT_RIGHT_CLICK_TO_CANCEL_IMPROVEMENT,
    IDS_LEFT_RIGHT_CLICK_TO_CANCEL_RESEARCH, IDS_MSG_LOCKED, IDS_MSG_UNLOCKED, IDS_PLAYER_HAS_CIVILIZATION_NAMED_WHICH,
    IDS_TIME_LEFT_UNTIL_WINS_WONDER_VICTORY,
};
use ee_base::ustring::{EeUString, EeUStringObj, EeUWideString};
use ee_base::util::strings::resource_string_for_get;

use crate::gamecpp::global_objects as gobj;
use crate::screens::game_cpp::{EeScreensShimOut, EeScreensShimText};
use crate::screens::hud_direct::CppWide;
use crate::screens::scratch::{ee_screens_scratch, plain_slot, slot_get, EeScreensScratch as S};

// ---- the helpers

/// `EEScratchMake<UWideString>`: a default string's handle in the slot's fresh memory.
unsafe fn make_wide(at: *mut c_void) {
    // SAFETY: the slot's memory, sized and aligned for a handle
    unsafe { at.cast::<CppWide>().write(CppWide::new()) };
}

/// `EEScratch<UWideString>(slot)`'s record.
pub(crate) fn scratch(slot: S) -> *mut EeUWideString {
    // SAFETY: the slot's live handle
    unsafe { (*scratch_handle(slot)).rec }
}

/// `&EEScratch<UWideString>(slot)`: the slot's handle (a `UWideString*` for a C++ or Rust callee).
pub(crate) fn scratch_handle(slot: S) -> *mut CppWide {
    // SAFETY: the slot holds a UWideString (a handle), made by `make_wide` or C++'s EEScratchMake<UWideString>
    unsafe {
        ee_screens_scratch(slot, core::mem::size_of::<CppWide>(), core::mem::align_of::<CppWide>(), Some(make_wide))
            as *mut CppWide
    }
}

/// The record of the C++ `UWideString` at `p` (NULL for NULL).
pub(crate) fn wide_at(p: *const c_void) -> *mut EeUWideString {
    if p.is_null() {
        core::ptr::null_mut()
    } else {
        // SAFETY: a live UWideString (a handle)
        unsafe { (*(p as *const CppWide)).rec }
    }
}

/// The record of the C++ `UString` at `p` (NULL for NULL).
pub(crate) fn ustring_at(p: *const c_void) -> *mut EeUString {
    if p.is_null() {
        core::ptr::null_mut()
    } else {
        // SAFETY: a live UString (a handle)
        unsafe { (*(p as *const EeUStringObj)).rec }
    }
}

/// `EEShimOut(out, wide)`: its first `GetTCHARLength()` bytes.
pub(crate) fn out_wide(o: EeScreensShimOut, w: *const EeUWideString) {
    let value = CppWide { rec: w.cast_mut() };
    o.0.extend_from_slice(value.bytes());
}

/// Constructing a wide string from a C string preserves all bytes through the first terminator.
pub(crate) fn out_wide_of_text(o: EeScreensShimOut, text: *const c_char) {
    if !text.is_null() {
        // SAFETY: the caller's C string lives for this call.
        let bytes = unsafe { core::ffi::CStr::from_ptr(text) }.to_bytes();
        o.0.extend_from_slice(bytes);
    }
}

/// `EEShimOut(out, ustring)` reads only as far as the first terminator.
pub(crate) fn out_ustring(o: EeScreensShimOut, s: *const EeUString) {
    let value = EeUStringObj { rec: s.cast_mut() };
    let text = value.as_cstr();
    o.0.extend_from_slice(text.to_bytes());
}

/// `x = UWideString()` empties the string while keeping its buffer.
pub(crate) fn clear(w: *mut EeUWideString) {
    CppWide { rec: w }.clear();
}

/// A missing resource leaves the destination unchanged and sets ERROR_RESOURCE_NAME_NOT_FOUND.
fn get_string(id: i32, w: *mut EeUWideString) -> i32 {
    use ee_base::lle_enums::ESError;
    if w.is_null() {
        return ESError::kErrorNativeError as i32;
    }
    let Some(text) = resource_string_for_get(id as u16) else {
        ee_base::error::ee_error_record_native(1814);
        return ESError::kErrorNativeError as i32;
    };
    CppWide { rec: w }.assign_bytes(&text);
    ESError::kErrorOK as i32
}

/// A text handed in, NUL-terminated (`std::string(ptr, len).c_str()`: cut at its first NUL).
pub(crate) fn shim_c_text(t: EeScreensShimText) -> Vec<u8> {
    let bytes = t.bytes();
    ee_base::plat_ui::font::c_terminated(bytes)
}

/// `x = EEShimText(text)`: the temporary `UWideString` made from the text, assigned (`operator=(const
/// UWideString&)`), freed.
pub(crate) fn assign_shim_text(w: *mut EeUWideString, t: EeScreensShimText) {
    let mut temp = EeUWideString::from_bytes(&shim_c_text(t));
    if let Some(dst) = (CppWide { rec: w }).as_record_mut() {
        dst.assign_from(&temp);
    }
    temp.free_buffer();
}

// ---- the globals (gamecpp global_objects.rs: storage C++ constructs the strings in; NULL handles before)

pub(crate) fn g_wide(storage: *mut c_void) -> *mut EeUWideString {
    wide_at(storage)
}

pub(crate) fn g_ustring(storage: *mut c_void) -> *mut EeUString {
    ustring_at(storage)
}

// ---- EEScreens.cpp's

/// `EEShimOut(text, EEScratch<UWideString>(kScratchChatLogString))`.
pub(crate) fn cl_string(o: EeScreensShimOut) {
    out_wide(o, scratch(S::kScratchChatLogString));
}
/// `EEScratch<UWideString>(kScratchCampaignEditorKept) = UWideString()`.
pub(crate) fn cem_kept_clear() {
    clear(scratch(S::kScratchCampaignEditorKept));
}
/// `gResource->GetString(id, EEScratch<UWideString>(kScratchCampaignEditorKept))`.
pub(crate) fn cem_string(id: u32) -> u32 {
    get_string(id as i32, scratch(S::kScratchCampaignEditorKept)) as u32
}
/// `gResource->GetString(IDS_CAMPAIGN_HAS_SCENARIO_WHICH_DIFFERS, EEScratch<UWideString>(kScratchCEMFormat))`.
pub(crate) fn cem_differs_format() {
    get_string(IDS_CAMPAIGN_HAS_SCENARIO_WHICH_DIFFERS as i32, scratch(S::kScratchCEMFormat));
}
/// `EEShimOut(out, EEScratch<UWideString>(kScratchCampaignEditorKept))`.
pub(crate) fn cem_kept(o: EeScreensShimOut) {
    out_wide(o, scratch(S::kScratchCampaignEditorKept));
}
/// `EEShimOut(out, gScenarioExtension)`.
pub(crate) fn cem_scenario_extension(o: EeScreensShimOut) {
    out_ustring(o, g_ustring(gobj::gScenarioExtension.as_mut_ptr().cast()));
}
/// `EEShimOut(out, gCampaignExtension)`.
pub(crate) fn cem_campaign_extension(o: EeScreensShimOut) {
    out_ustring(o, g_ustring(gobj::gCampaignExtension.as_mut_ptr().cast()));
}
/// `EEShimOut(out, gU52A280)`.
pub(crate) fn scenario_prefix(o: EeScreensShimOut) {
    out_wide(o, g_wide(gobj::gU52A280.as_mut_ptr().cast()));
}
/// `EEShimOut(out, gScenarioExtension)`.
pub(crate) fn scenario_extension(o: EeScreensShimOut) {
    cem_scenario_extension(o);
}
/// `EEShimOut(out, gCampaignExtension)`.
pub(crate) fn campaign_extension(o: EeScreensShimOut) {
    cem_campaign_extension(o);
}
/// `EEShimOut(out, gSavedGameExtension)`.
pub(crate) fn saved_game_extension(o: EeScreensShimOut) {
    out_ustring(o, g_ustring(gobj::gSavedGameExtension.as_mut_ptr().cast()));
}
/// `EEScratch<UWideString>(kScratchCampaignError) = UWideString()`.
pub(crate) fn campaign_error_reset() {
    clear(scratch(S::kScratchCampaignError));
}
/// `EEScratch<UWideString>(kScratchShimMessage) = UWideString()`.
pub(crate) fn shim_message_reset() {
    clear(scratch(S::kScratchShimMessage));
}
/// `EEScratch<UWideString>(kScratchPdcsName) = UWideString()`.
pub(crate) fn pdcs_name_reset() {
    clear(scratch(S::kScratchPdcsName));
}
/// `EEScratch<UWideString>(kScratchLobbyMissing) = ""`.
pub(crate) fn lobby_missing_clear() {
    CppWide { rec: scratch(S::kScratchLobbyMissing) }.assign_str("");
}
/// `EEShimOut(out, UWideString(gPlayerName))` (the copy's bytes are the string's).
pub(crate) fn gt_player_name(o: EeScreensShimOut) {
    out_wide(o, wide_at(gobj::gPlayerName.0 as *const c_void));
}
/// `EEShimOut(out, UWideString(gCampaignAOCRoman))`.
pub(crate) fn gt_campaign_roman(o: EeScreensShimOut) {
    out_wide(o, g_wide(gobj::gCampaignAOCRoman.as_mut_ptr().cast()));
}
/// `EEShimOut(out, UWideString(gCampaignAOCPacific))`.
pub(crate) fn gt_campaign_pacific(o: EeScreensShimOut) {
    out_wide(o, g_wide(gobj::gCampaignAOCPacific.as_mut_ptr().cast()));
}
/// `EEShimOut(out, UWideString(gCampaignAOCAsian))`.
pub(crate) fn gt_campaign_asian(o: EeScreensShimOut) {
    out_wide(o, g_wide(gobj::gCampaignAOCAsian.as_mut_ptr().cast()));
}
/// `EEShimOut(out, UWideString(gCampaignEELearning))`.
pub(crate) fn gt_campaign_learning(o: EeScreensShimOut) {
    out_wide(o, g_wide(gobj::gCampaignEELearning.as_mut_ptr().cast()));
}
/// `EEShimOut(out, UWideString(gSavedGameExtension))`.
pub(crate) fn gt_saved_game_extension(o: EeScreensShimOut) {
    saved_game_extension(o);
}
/// `EEShimOut(out, UWideString(gScenarioExtension))`.
pub(crate) fn gt_scenario_extension(o: EeScreensShimOut) {
    scenario_extension(o);
}
/// `EEShimOut(out, UWideString(gCampaignExtension))`.
pub(crate) fn gt_campaign_extension(o: EeScreensShimOut) {
    campaign_extension(o);
}
/// `EEShimOut(out, UWideString(gU530BC8))`.
pub(crate) fn gt_u530bc8(o: EeScreensShimOut) {
    out_wide(o, g_wide(gobj::gU530BC8.as_mut_ptr().cast()));
}
/// `EEShimOut(out, EEScratch<UWideString>(kScratchCampaignError))`.
pub(crate) fn gt_campaign_error(o: EeScreensShimOut) {
    out_wide(o, scratch(S::kScratchCampaignError));
}
/// `EEShimOut(out, UWideString(gLoadSavedGameName))`.
pub(crate) fn gt_load_saved_game_name(o: EeScreensShimOut) {
    out_ustring(o, ustring_at(gobj::gLoadSavedGameName.0.cast()));
}
/// `EEShimOut(out, UWideString(gLoadScenarioName))`.
pub(crate) fn gt_load_scenario_name(o: EeScreensShimOut) {
    out_ustring(o, ustring_at(gobj::gLoadScenarioName.0.cast()));
}
/// `EEShimOut(out, UWideString(EEScratch<UWideString>(kScratchLobbyMissing)))`.
pub(crate) fn gt_lobby_missing(o: EeScreensShimOut) {
    out_wide(o, scratch(S::kScratchLobbyMissing));
}
/// `EEShimOut(out, UWideString(EEScratch<UWideString>(kScratchCampaignEditorTranslated)))`.
pub(crate) fn gt_campaign_editor_translated(o: EeScreensShimOut) {
    out_wide(o, scratch(S::kScratchCampaignEditorTranslated));
}
/// `EEScratch<UWideString>(kScratchPgsFileName) = "Campaigns\\" + EEShimText(text) + gCampaignExtension`: the
/// temporaries made, concatenated and assigned as the C++ expression did.
pub(crate) fn tp_pgs_file_name(t: EeScreensShimText) {
    let text = shim_c_text(t);
    let ext = EeUStringObj { rec: g_ustring(gobj::gCampaignExtension.as_mut_ptr().cast()) };
    let mut prefix = EeUWideString::from_str_bytes("Campaigns\\");
    let mut name = EeUWideString::from_bytes(&text);
    let mut first = EeUWideString::with_characters(prefix.length + name.length + 1);
    first.assign_from(&prefix);
    first.append_bytes(name.as_bytes());
    let mut whole = EeUWideString::with_characters(first.length + ext.bytes().len() as u32 + 1);
    whole.assign_from(&first);
    whole.append_bytes(ext.bytes());
    if let Some(dst) = (CppWide { rec: scratch(S::kScratchPgsFileName) }).as_record_mut() {
        dst.assign_from(&whole);
    }
    whole.free_buffer();
    first.free_buffer();
    name.free_buffer();
    prefix.free_buffer();
}
/// `EEScratch<UWideString>(kScratchPgsError) = UWideString()`.
pub(crate) fn tp_pgs_error_clear() {
    clear(scratch(S::kScratchPgsError));
}
/// `if (!reference || gResource->GetString(id, translated) != kErrorOK) translated = EEShimText(text)`.
pub(crate) fn uh_translate(t: EeScreensShimText, id: u32, reference: bool) {
    let w = scratch(S::kScratchCampaignEditorTranslated);
    if !reference || get_string(id as i32, w) != ee_base::lle_enums::ESError::kErrorOK as i32 {
        assign_shim_text(w, t);
    }
}
/// `gResource->GetString(IDS_CAMPAIGN_IN_PROGRESS_OF_COMPLETED, EEScratch<UWideString>(kScratchTextFormat))`.
pub(crate) fn tt_cs_progress_format() {
    get_string(IDS_CAMPAIGN_IN_PROGRESS_OF_COMPLETED as i32, scratch(S::kScratchTextFormat));
}
/// `EEShimOut(out, EEScratch<UWideString>(kScratchTextOut))`.
pub(crate) fn tt_text_out(o: EeScreensShimOut) {
    out_wide(o, scratch(S::kScratchTextOut));
}

// ---- EEUserInterface.cpp's

/// `EEScratch<UWideString>(kScratchPTFormat) = UWideString()`.
pub(crate) fn pt_strings_clear() {
    clear(scratch(S::kScratchPTFormat));
}
/// `EEScratch<UWideString>(kScratchPTName) = UWideString()`.
pub(crate) fn pt_name_clear() {
    clear(scratch(S::kScratchPTName));
}
/// `gResource->GetString(IDS_LEFT_RIGHT_CLICK_TO_CANCEL_RESEARCH, EEScratch<UWideString>(kScratchPTFormat))`.
pub(crate) fn pt_format_research() {
    get_string(IDS_LEFT_RIGHT_CLICK_TO_CANCEL_RESEARCH as i32, scratch(S::kScratchPTFormat));
}
/// `gResource->GetString(IDS_LEFT_RIGHT_CLICK_TO_CANCEL_IMPROVEMENT, EEScratch<UWideString>(kScratchPTFormat))`.
pub(crate) fn pt_format_improvement() {
    get_string(IDS_LEFT_RIGHT_CLICK_TO_CANCEL_IMPROVEMENT as i32, scratch(S::kScratchPTFormat));
}
/// `gResource->GetString(IDS_TIME_LEFT_UNTIL_WINS_WONDER_VICTORY, EEScratch<UWideString>(kScratchMFFormat))`.
pub(crate) fn mf_wonder_format() {
    get_string(IDS_TIME_LEFT_UNTIL_WINS_WONDER_VICTORY as i32, scratch(S::kScratchMFFormat));
}
/// `EEScratch<UWideString>(kScratchSBSuffix) = UWideString()`.
pub(crate) fn sb_suffix_clear() {
    clear(scratch(S::kScratchSBSuffix));
}
/// `gResource->GetString(IDS_MSG_LOCKED, EEScratch<UWideString>(kScratchSBSuffix))`.
pub(crate) fn sb_suffix_locked() {
    get_string(IDS_MSG_LOCKED as i32, scratch(S::kScratchSBSuffix));
}
/// `gResource->GetString(IDS_MSG_UNLOCKED, EEScratch<UWideString>(kScratchSBSuffix))`.
pub(crate) fn sb_suffix_unlocked() {
    get_string(IDS_MSG_UNLOCKED as i32, scratch(S::kScratchSBSuffix));
}
/// `EEScratch<UWideString>(kScratchSBTString) = UWideString()`.
pub(crate) fn sbt_string_clear() {
    clear(scratch(S::kScratchSBTString));
}
/// `gResource->GetString(id, EEScratch<UWideString>(kScratchSBTString))` (the id a `long`).
pub(crate) fn sbt_string_load(id: i64) {
    get_string(id as i32, scratch(S::kScratchSBTString));
}

// ---- EECivilizationBuilder.cpp's

/// `gResource->GetString(id, EEScratch<UWideString>(kScratchCBString))`.
pub(crate) fn cbh_string_load(id: u32) -> i32 {
    get_string(id as i32, scratch(S::kScratchCBString)) as i32
}
/// `EEShimOut(out, EEScratch<UWideString>(kScratchCBString))`.
pub(crate) fn cbh_string_out(o: EeScreensShimOut) {
    out_wide(o, scratch(S::kScratchCBString));
}
/// `gResource->GetString(IDS_FORMAT_PERCENT_6_2G, EEScratch<UWideString>(kScratchCBFormat))`.
pub(crate) fn cbh_format_percent() {
    get_string(IDS_FORMAT_PERCENT_6_2G as i32, scratch(S::kScratchCBFormat));
}
/// `gResource->GetString(IDS_FILE_NAME_YOU_SPECIFIED_IS_RESERVED, EEScratch<UWideString>(kScratchCBFormat))`.
pub(crate) fn cbh_format_reserved() {
    get_string(IDS_FILE_NAME_YOU_SPECIFIED_IS_RESERVED as i32, scratch(S::kScratchCBFormat));
}
/// `EEScratch<UWideString>(kScratchCBString) = UWideString()`.
pub(crate) fn cbh_string_clear() {
    clear(scratch(S::kScratchCBString));
}
/// `EEScratch<UWideString>(kScratchCivcName) = UWideString()`.
pub(crate) fn civc_name_clear() {
    clear(scratch(S::kScratchCivcName));
}
/// `EEShimOut(out, EEScratch<UWideString>(kScratchCivcName))`.
pub(crate) fn civc_name(o: EeScreensShimOut) {
    out_wide(o, scratch(S::kScratchCivcName));
}
/// `EEScratch<UWideString>(kScratchCivcName).GetLength()`.
pub(crate) fn civc_name_length() -> u32 {
    CppWide { rec: scratch(S::kScratchCivcName) }.length()
}
/// `gResource->GetString(IDS_PLAYER_HAS_CIVILIZATION_NAMED_WHICH, EEScratch<UWideString>(kScratchCFFormat))`.
pub(crate) fn civf_refuse_format() {
    get_string(IDS_PLAYER_HAS_CIVILIZATION_NAMED_WHICH as i32, scratch(S::kScratchCFFormat));
}
/// `EEScratch<UWideString>(kScratchCFFormat) = UWideString()`.
pub(crate) fn civf_strings_clear() {
    clear(scratch(S::kScratchCFFormat));
}
/// `EEScratch<UWideString>(kScratchCFText) = UWideString()`.
pub(crate) fn civf_text_clear() {
    clear(scratch(S::kScratchCFText));
}
/// `&EEScratch<UWideString>(kScratchCBString)` (a load's out name).
pub(crate) fn cbh_string_at() -> usize {
    scratch_handle(S::kScratchCBString) as usize
}
/// `&EEScratch<UWideString>(kScratchCivcName)` (a load's out name).
pub(crate) fn civc_name_at() -> usize {
    scratch_handle(S::kScratchCivcName) as usize
}
/// `&EEScratch<UWideString>(kScratchPdcsName)` (a load's out name, a request's name).
pub(crate) fn pdcs_name_at() -> usize {
    scratch_handle(S::kScratchPdcsName) as usize
}

// The civilization file host's context's name and upgrades (player/tech round 13: were EECivilizationBuilder.cpp's
// shims over the C++ EECivFileContext; the context is civ_file_calls.rs')
use crate::screens::civ_file_calls::context as civf_context;

/// `gResource->GetString((long)id, ctx->mName)`.
pub(crate) fn civf_name_string(ctx: usize, id: i64) {
    // SAFETY: the host's live context
    get_string(id as i32, unsafe { civf_context(ctx) }.name.rec);
}
/// `*(UWideString*)name = EEShimText(text)`.
pub(crate) fn civl_set_name(name: usize, t: EeScreensShimText) {
    assign_shim_text(wide_at(name as *const c_void), t);
}

// ---- the file lists (LLE/UI round 7): `FSPath::ListFiles` into a `std::set<UString>` scratch slot, copied to a
// `std::vector<UString>` and read by index, was fifteen C++ shims; the slot is a Rust name list (ee_base fs
// path_obj.rs `EeFsNameList`, in the set's order) the path lists into, read in place

use ee_base::fs::path_obj::{list_names_of, EeFsNameList};

/// `EEScratch<...>(slot)` as a name list (the zeros: empty).
fn with_names<R>(slot: S, f: impl FnOnce(&mut EeFsNameList) -> R) -> R {
    // SAFETY: the slot holds a name list (zeroed until listed into); the screens' thread owns it
    let list = unsafe { &mut *plain_slot::<EeFsNameList>(slot) };
    f(list)
}

/// `path->ListFiles(UString("*") + extension, list)`.
fn list_with_extension(path: *const c_void, extension: *mut c_void, list: S) {
    let ext = EeUStringObj { rec: g_ustring(extension) };
    let mut pattern = b"*".to_vec();
    pattern.extend_from_slice(ext.bytes());
    pattern.push(0);
    // SAFETY: the slot's live C++ path, a C string
    with_names(list, |n| unsafe { list_names_of(path, pattern.as_ptr().cast::<c_char>(), n) });
}

/// `EEShimOut(out, list[index])`: the name up to its terminator.
fn out_name(o: EeScreensShimOut, list: S, index: u32) {
    with_names(list, |n| {
        let s = &n.names()[index as usize];
        o.0.extend_from_slice(s.as_bytes());
    });
}

/// `EEScratch<std::set<UString>>(kScratchCampaignEditorFiles).clear()`.
pub(crate) fn cem_files_clear() {
    with_names(S::kScratchCampaignEditorFiles, |n| n.clear());
}
/// `EEScratch<FSPath*[2]>(kScratchCampaignEditorPaths)[1]->ListFiles(UString("*") + gScenarioExtension, files)`.
pub(crate) fn cem_list_scenario_files() {
    let path = slot_get::<[*const c_void; 2]>(S::kScratchCampaignEditorPaths)[1];
    list_with_extension(path, gobj::gScenarioExtension.as_mut_ptr().cast(), S::kScratchCampaignEditorFiles);
}
/// `EEScratch<FSPath*[2]>(kScratchCampaignEditorPaths)[0]->ListFiles(UString("*") + gCampaignExtension, files)`.
pub(crate) fn cem_list_campaign_files() {
    let path = slot_get::<[*const c_void; 2]>(S::kScratchCampaignEditorPaths)[0];
    list_with_extension(path, gobj::gCampaignExtension.as_mut_ptr().cast(), S::kScratchCampaignEditorFiles);
}
/// The files listed: their count.
pub(crate) fn cem_file_count() -> u32 {
    with_names(S::kScratchCampaignEditorFiles, |n| n.names().len() as u32)
}
/// `EEShimOut(out, files[index])`.
pub(crate) fn cem_file_name(index: u32, o: EeScreensShimOut) {
    out_name(o, S::kScratchCampaignEditorFiles, index);
}

/// `EEScratch<std::set<UString>>(kScratchTextFiles).clear()`.
pub(crate) fn tt_cf_files_clear() {
    with_names(S::kScratchTextFiles, |n| n.clear());
}
/// `EEScratch<FSPath*>(kScratchTextPath)->ListFiles(UString("*") + gCampaignExtension, files)`.
pub(crate) fn tt_cf_list_campaigns() {
    let path = slot_get::<*const c_void>(S::kScratchTextPath);
    list_with_extension(path, gobj::gCampaignExtension.as_mut_ptr().cast(), S::kScratchTextFiles);
}
/// The files listed: their count.
pub(crate) fn tt_lines_count() -> u32 {
    with_names(S::kScratchTextFiles, |n| n.names().len() as u32)
}
/// `EEShimOut(out, files[index])`.
pub(crate) fn tt_line(index: u32, o: EeScreensShimOut) {
    out_name(o, S::kScratchTextFiles, index);
}

// ---- the prints (LLE/UI round 7): `sprintf(wide, format, ...)` of a language string, formatted here as the CRT
// formats it (`UFormat`'s vsprintf), the result assigned

/// One argument of [`c_print`].
#[derive(Clone, Copy)]
pub(crate) enum PrintArg<'a> {
    /// a `const char*`
    Text(&'a [u8]),
    /// an integer (`int`, `long`, `size_t`: the conversion's length decides how much of it is read)
    Number(u64),
}

/// The CRT's `sprintf` over the conversions the language strings use: flags `-+ 0#`, a width, a precision, the
/// lengths `h`, `l`, `ll`, `I64`, `z`, and `d i u x X o c s %`; another conversion is copied as written. An integer
/// conversion without `ll`/`I64`/`z` reads the argument's low 32 bits (an `int` or a Windows `long`).
pub(crate) fn c_print(format: &[u8], args: &[PrintArg]) -> Vec<u8> {
    let mut out = Vec::new();
    let mut next = args.iter().copied();
    let mut i = 0;
    while i < format.len() {
        if format[i] != b'%' {
            out.push(format[i]);
            i += 1;
            continue;
        }
        let start = i;
        i += 1;
        let (mut left, mut plus, mut space, mut zero, mut alt) = (false, false, false, false, false);
        while let Some(&f) = format.get(i) {
            match f {
                b'-' => left = true,
                b'+' => plus = true,
                b' ' => space = true,
                b'0' => zero = true,
                b'#' => alt = true,
                _ => break,
            }
            i += 1;
        }
        let mut width = 0usize;
        while let Some(d) = format.get(i).filter(|d| d.is_ascii_digit()) {
            width = width * 10 + (d - b'0') as usize;
            i += 1;
        }
        let mut precision = None;
        if format.get(i) == Some(&b'.') {
            i += 1;
            let mut p = 0usize;
            while let Some(d) = format.get(i).filter(|d| d.is_ascii_digit()) {
                p = p * 10 + (d - b'0') as usize;
                i += 1;
            }
            precision = Some(p);
        }
        let mut wide = false;
        loop {
            match format.get(i) {
                Some(b'h') | Some(b'l') => {
                    if format.get(i) == Some(&b'l') && format.get(i + 1) == Some(&b'l') {
                        wide = true;
                        i += 1;
                    }
                    i += 1;
                }
                Some(b'z') => {
                    wide = true;
                    i += 1;
                }
                Some(b'I') if format.get(i + 1..i + 3) == Some(b"64") => {
                    wide = true;
                    i += 3;
                }
                _ => break,
            }
        }
        let Some(&conv) = format.get(i) else {
            out.extend_from_slice(&format[start..]);
            break;
        };
        i += 1;
        let number = |a: Option<PrintArg>| match a {
            Some(PrintArg::Number(n)) => n,
            _ => 0,
        };
        let mut body: Vec<u8>;
        let mut sign: &[u8] = b"";
        let numeric = matches!(conv, b'd' | b'i' | b'u' | b'x' | b'X' | b'o');
        match conv {
            b'%' => {
                out.push(b'%');
                continue;
            }
            b'd' | b'i' => {
                let n = number(next.next());
                let v = if wide { n as i64 } else { n as u32 as i32 as i64 };
                if v < 0 {
                    sign = b"-";
                } else if plus {
                    sign = b"+";
                } else if space {
                    sign = b" ";
                }
                body = v.unsigned_abs().to_string().into_bytes();
            }
            b'u' | b'x' | b'X' | b'o' => {
                let n = number(next.next());
                let v = if wide { n } else { n as u32 as u64 };
                body = match conv {
                    b'u' => v.to_string(),
                    b'x' => format!("{v:x}"),
                    b'X' => format!("{v:X}"),
                    _ => format!("{v:o}"),
                }
                .into_bytes();
                if alt && v != 0 {
                    sign = match conv {
                        b'x' => b"0x",
                        b'X' => b"0X",
                        b'o' => b"0",
                        _ => b"",
                    };
                }
            }
            b'c' => body = vec![number(next.next()) as u8],
            b's' => {
                let t = match next.next() {
                    Some(PrintArg::Text(t)) => t,
                    _ => b"(null)",
                };
                body = t[..precision.map_or(t.len(), |p| p.min(t.len()))].to_vec();
            }
            _ => {
                out.extend_from_slice(&format[start..i]);
                continue;
            }
        }
        if numeric {
            if let Some(p) = precision {
                if p == 0 && body == b"0" {
                    body.clear();
                }
                while body.len() < p {
                    body.insert(0, b'0');
                }
            }
        }
        let len = sign.len() + body.len();
        let pad = width.saturating_sub(len);
        if left {
            out.extend_from_slice(sign);
            out.extend_from_slice(&body);
            out.extend(std::iter::repeat_n(b' ', pad));
        } else if zero && numeric && precision.is_none() {
            out.extend_from_slice(sign);
            out.extend(std::iter::repeat_n(b'0', pad));
            out.extend_from_slice(&body);
        } else {
            out.extend(std::iter::repeat_n(b' ', pad));
            out.extend_from_slice(sign);
            out.extend_from_slice(&body);
        }
    }
    out
}

/// Publish both lobby messages while borrowing their wide-string records.
pub(crate) fn uim_motd(_ui: usize, game: usize, system: usize) {
    let game = CppWide { rec: wide_at(game as *const c_void) };
    let system = CppWide { rec: wide_at(system as *const c_void) };
    ee_won_lobby::gameprv::set_message_of_the_day(&game.as_str_lossy(), &system.as_str_lossy());
}

/// `sprintf(*out, format, ...)`: the formatted text assigned to `out`.
fn print_into(out: *mut EeUWideString, format: *const EeUWideString, args: &[PrintArg]) {
    let format = CppWide { rec: format.cast_mut() };
    let text = c_print(format.bytes(), args);
    CppWide { rec: out }.assign_bytes(&text);
}

/// The HUD owns its help text, so formatting does not need a toolkit output string.
pub(crate) fn portrait_help() -> String {
    let name = CppWide { rec: scratch(S::kScratchPTName) };
    let format = CppWide { rec: scratch(S::kScratchPTFormat) };
    let text = c_print(format.bytes(), &[PrintArg::Text(name.bytes())]);
    String::from_utf8_lossy(&text).into_owned()
}

/// `sprintf(EEScratch<UWideString>(kScratchTextOut), EEScratch<UWideString>(kScratchTextFormat), (size_t)a, (size_t)b)`.
pub(crate) fn tt_cs_progress_print(a: u32, b: u32) {
    print_into(
        scratch(S::kScratchTextOut),
        scratch(S::kScratchTextFormat),
        &[PrintArg::Number(a as u64), PrintArg::Number(b as u64)],
    );
}

/// `sprintf(EEScratch<UWideString>(kScratchCEMMessage), (const char*)EEScratch<UWideString>(kScratchCEMFormat),
/// (const char*)CEC.GetCampaignName(), (const char*)EEShimText(text))` (the name handed in: `cem_name`'s).
pub(crate) fn cem_differs_print(t: EeScreensShimText, name: EeScreensShimText) {
    let mut name = shim_c_text(name);
    let mut text = shim_c_text(t);
    // c_print takes slices without the shim terminators.
    name.pop();
    text.pop();
    print_into(
        scratch(S::kScratchCEMMessage),
        scratch(S::kScratchCEMFormat),
        &[PrintArg::Text(&name), PrintArg::Text(&text)],
    );
}

/// `EEShimOutC(out, gGameVersion)` (Empire Earth.cpp's C++ string; LLE/UI round 12: was EEScreens.cpp's shim).
pub(crate) fn gt_game_version(o: EeScreensShimOut) {
    #[cfg(not(test))]
    {
        out_wide(o, g_wide(gobj::gGameVersion.as_mut_ptr().cast()));
    }
    #[cfg(test)]
    let _ = o;
}

#[cfg(test)]
mod print_tests {
    use super::{c_print, PrintArg as A};

    #[test]
    fn shim_assignment_and_output_keep_whole_utf8_text_before_nul() {
        use super::{assign_shim_text, out_wide, EeScreensShimOut, EeScreensShimText, EeUWideString};
        let mut string = EeUWideString::new();
        let mut bytes = b"prefix ".to_vec();
        assign_shim_text(&mut string, EeScreensShimText::of("é가\0ignored".as_bytes()));
        assert_eq!(string.length, 2);
        out_wide(EeScreensShimOut::of(&mut bytes), &string);
        assert_eq!(bytes, "prefix é가".as_bytes());
        let capacity = string.capacity;
        assign_shim_text(&mut string, EeScreensShimText::of(&[]));
        assert!(string.as_bytes().is_empty());
        assert_eq!(string.capacity, capacity);
        string.free_buffer();
    }

    #[test]
    fn a_missing_resource_keeps_the_existing_text() {
        use super::{get_string, EeUWideString};
        use ee_base::lle_enums::ESError;
        let mut string = EeUWideString::from_str_bytes("existing");
        assert_eq!(get_string(-1, &mut string), ESError::kErrorNativeError as i32);
        assert_eq!(string.as_bytes(), b"existing");
        string.free_buffer();
    }

    #[test]
    fn prints_as_the_crt() {
        assert_eq!(
            c_print(b"(Campaign in progress; %d of %d completed.)", &[A::Number(2), A::Number(5)]),
            b"(Campaign in progress; 2 of 5 completed.)"
        );
        assert_eq!(
            c_print(b"Left/Right Click to cancel %s research", &[A::Text(b"Fire")]),
            b"Left/Right Click to cancel Fire research"
        );
        assert_eq!(
            c_print(
                b"%3d|%-3d|%03d|%+d|%x|%#X|%lu|%%|%.2s|%5s",
                &[
                    A::Number(7),
                    A::Number(7),
                    A::Number(7),
                    A::Number(7),
                    A::Number(255),
                    A::Number(255),
                    A::Number(9),
                    A::Text(b"abc"),
                    A::Text(b"ab")
                ]
            ),
            b"  7|7  |007|+7|ff|0XFF|9|%|ab|   ab"
        );
        assert_eq!(c_print(b"%d %u", &[A::Number(0xffff_ffff), A::Number(0xffff_ffff)]), b"-1 4294967295");
        assert_eq!(c_print(b"%q %", &[]), b"%q %");
    }
}
