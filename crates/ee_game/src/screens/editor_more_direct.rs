//! More of the scenario editor's single statements answered in Rust (UI round 14; were cases of
//! `ee_screenscpp_seet`/`_sect`, `_seetx`, `_sepl`, `_sepx`, `_sefmx`, `_seltx` and `_setnx` in Scenario
//! Editor/EEUIFScenarioEditor.cpp): the toolkit's calls on its Rust objects, the tables' reads, the file specs.
#![allow(clippy::unnecessary_cast)] // c_long and c_ulong are 32 bits on Windows, 64 on LP64

use core::ffi::{c_char, c_int, c_void};
use std::sync::Mutex;

use ee_base::math::types::{Ge2DPoint, GeRectangle};
use ee_base::time::EeTimePoll;
use ee_base::ustring::EeUWideStringObj;
use ee_render::ge::bmpobj::{ee_ge_bmp_set_texture, EeGeBitmap};
use ee_render::ge::cppobj::counted;
use ee_render::ge::prim::{ee_ge_prim_destroy, ee_ge_prim_vertices4, EeGePrim, EeGePrimKind};
use ee_render::ge::texobj::EeGeTextureDescription;
use ee_ui::controlobj::EeUiControlCall;
use ee_ui::direct::{self, Cpp};
use ee_ui::eventobj::ee_ui_event_process;
use ee_ui::listobj::{EeUiListCall, EeUiListSlot};
use ee_ui::rect::UiRect;
use ee_ui::slider_change::slider_change_event_new;

use crate::gamecpp::db_media::EeGameButton;
use crate::screens::mouse_modes::{EeScreensBuildGateFields, EeScreensBuildWallFields};

/// cbindgen:ignore
mod sys {

    pub(crate) use ee_sim::units::ghost_make::game::ee_units_ghost_create;
    pub(crate) use ee_sim::units::uck_dispatch::game::ee_units_uck_dispatch;
}

#[inline]
fn ptr<T>(h: usize) -> *mut T {
    core::ptr::with_exposed_provenance_mut(h)
}

#[inline]
fn cptr<T>(h: usize) -> *const T {
    core::ptr::with_exposed_provenance(h)
}

/// `EEUnitClass::IsLandBuilding()` (its class body).
fn is_land_building(class: usize) -> bool {
    use ee_sim::units::cls_dispatch::EE_UNITS_BODY_IS_LAND_BUILDING;
    let n = core::ptr::null_mut();
    // SAFETY: a live unit class
    unsafe {
        sys::ee_units_uck_dispatch(EE_UNITS_BODY_IS_LAND_BUILDING, class as *mut c_void, n, 0, 0, 0, n.cast()) != 0
    }
}

/// Unit set `index` is one the editor shows (`GetSet(index) != NULL && GetSet(index)->ShowInEditor() == true`).
fn set_shown(index: i32) -> bool {
    let set = ee_sim::app::unit_sets::ee_unit_sets_get(index as u32 as usize);
    // SAFETY: a unit set of the manager's (or null)
    unsafe { set.as_ref() }.is_some_and(|s| s.show_in_editor)
}

/// The object screen's unit sets (were `ee_screenscpp_seobx` cases); None for another statement.
pub(crate) fn seobx(op: u32, i: &[i32; 4]) -> Option<i32> {
    use crate::screens::editor_object::{EE_SCREENS_SEOB_OP_UNIT_SET_COUNT, EE_SCREENS_SEOB_OP_UNIT_SET_SHOWN};
    match op {
        EE_SCREENS_SEOB_OP_UNIT_SET_COUNT => Some(ee_sim::app::unit_sets::ee_unit_sets_count() as u32 as i32),
        EE_SCREENS_SEOB_OP_UNIT_SET_SHOWN => Some(set_shown(i[0]) as i32),
        _ => None,
    }
}

use crate::gamecpp::db_media::EeGameTerrain;
use crate::gamecpp::globals::get;

/// The text of `length` bytes at `bytes` as the C++ made a `UWideString` of it (up to its first NUL).
///
/// # Safety
/// `bytes` holds `length` bytes.
unsafe fn wide(bytes: usize, length: i32) -> EeUWideStringObj {
    // SAFETY: the contract
    EeUWideStringObj::from_bytes(unsafe { core::slice::from_raw_parts(bytes as *const u8, length.max(0) as usize) })
}

fn list(control: Cpp) -> Option<ee_ui::listobj::ListRef> {
    direct::list(control)
}

/// A list's `GetSelectedBackground()->SetColor(GEColor(rgb))`.
fn list_selected_bg(l: Cpp, rgb: [f32; 3]) {
    let r = direct::list_call(l, EeUiListCall::SelectedBackground, 0, 0).unwrap_or(0) as usize;
    if r != 0 {
        let c = &rgb as *const [f32; 3] as *const c_void;
        // SAFETY: the list's live rhombus (its one word, the primitive); four colours
        unsafe {
            ee_render::ge::prim::ee_ge_prim_vertices4(
                *(r as *const *mut ee_render::ge::prim::EeGePrim),
                ee_render::ge::bmpobj::EeGeBmpOp::VertexSetColor,
                c,
                c,
                c,
                c,
            )
        };
    }
}

/// `UIComboBox::SetListBoxSelectedBgColor(GEColor(rgb))`: the list's selection rhombus, then the combo box's own.
pub(crate) fn combo_selected_bg(combo: usize, rgb: [f32; 3]) {
    list_selected_bg(direct::combo_list(combo as Cpp), rgb);
    let mut f = [rgb[0], rgb[1], rgb[2], 0.0];
    direct::combo_call_f(combo as Cpp, ee_ui::comboobj::EeUiComboCall::SetSelectedColor, 0, 0, &mut f);
}

/// The effect and condition screens' shared ops (were `SeetOp` cases: p0 the controls, p1 the entry or a handle, p2 a
/// buffer; i0 the control array, i1 its index, i2 and i3 the arguments); None for the C++ host's.
pub(crate) fn seet(condition: bool, op: u32, p: [usize; 3], i: &mut [i32; 4], f: &mut [f32; 4]) -> Option<i32> {
    use crate::screens::editor_direct::*;
    use crate::screens::editor_effects::*;
    // SAFETY: the screen's live record p0
    let at =
        |a: u32, k: i32| unsafe { ee_screens_seet_slot(ptr::<c_void>(p[0] as usize), condition, a, k as u32) as Cpp };
    let (a, k) = (i[0] as u32, i[1]);
    match op {
        EE_SCREENS_SEET_OP_SET_RECT => {
            // `SetRectangle(GERectangle(GE2DPoint(f0, f1), GE2DPoint(f2, f3)))`: the rectangle as UIF4 passes it
            let c = at(a, k);
            let mut r = [f[3], f[0], f[2], f[1]];
            // SAFETY: the live control (its record first)
            unsafe { ee_ui::controlobj::ee_ui_control_set_rectangle(direct::fields(c), c, r.as_mut_ptr()) };
        }
        EE_SCREENS_SEET_OP_EVENT_PROCESS => {
            // SAFETY: p1 the live event; the editor's form and the control
            unsafe {
                ee_ui::eventobj::ee_ui_event_process(
                    crate::gamecpp::records::ui_event(p[1]),
                    crate::screens::ui_objects::editor_form(),
                    at(a, k),
                )
            };
        }
        EE_SCREENS_SEET_OP_LIST_INSERT => {
            if let Some(l) = list(at(EE_SCREENS_SEET_A_LIST, k)) {
                // SAFETY: p2 the line's i2 bytes; the live list
                unsafe {
                    let mut line = wide(p[2], i[2]);
                    ee_ui::listobj::ee_ui_list_insert(
                        &l,
                        core::ptr::from_ref(&line).cast(),
                        i[3] as u32 as u32,
                        core::ptr::null_mut(),
                        None,
                    );
                    line.free();
                }
            }
        }
        EE_SCREENS_SEET_OP_LIST_DELETE => {
            if let Some(l) = list(at(EE_SCREENS_SEET_A_LIST, k)) {
                // SAFETY: the live list
                unsafe {
                    ee_ui::listobj::ee_ui_list_virtual(
                        &l,
                        EeUiListSlot::DeleteLine,
                        i[2] as u32 as u32 as isize,
                        0,
                        0,
                        core::ptr::null_mut(),
                    )
                };
            }
        }
        EE_SCREENS_SEET_OP_SLIDER_MODIFIER => {
            // the slider's range event's change (`GetTriggerEvent(kControlTriggerRangeChanged)->SliderChange()`)
            let e = direct::control_call(at(EE_SCREENS_SEET_A_SLIDER, k), EeUiControlCall::TriggerEvent, 0x3e8, 0);
            // SAFETY: the live event
            if let Some(sc) = unsafe { ee_ui::slider_change::from_ui_event(e as *mut c_void) } {
                sc.set_modifier(f[0]);
            }
        }
        EE_SCREENS_SEET_OP_GRAPHIC_COUNT => {
            return Some(ee_render::gfx::geffect_table::ee_gfx_geffect_count() as i32);
        }
        EE_SCREENS_SEET_OP_BEHAVIOR_COUNT => return Some(129),
        EE_SCREENS_SEET_OP_UNIT_TYPE_COUNT => return Some(ee_sim::units::uc_rest::ee_units_unit_type_count() as i32),
        EE_SCREENS_SEET_OP_TECH => return Some(crate::screens::editor_sorted::tech_at(i[2])),
        _ => return None,
    }
    Some(0)
}

/// Kept formatted text of `EE_SCREENS_SEETX_FORMAT_*` (was `sSeetText`).
static SEET_TEXT: Mutex<Vec<u8>> = Mutex::new(Vec::new());

/// `EESEWrite`: copies `bytes` into `buf` (cap `cap`) and answers the whole length.
///
/// # Safety
/// `buf` holds `cap.max(0)` writable bytes.
unsafe fn write_bytes(buf: usize, cap: i32, bytes: &[u8]) -> i32 {
    let n = bytes.len().min(cap.max(0) as usize);
    // SAFETY: the caller's contract
    unsafe { core::ptr::copy_nonoverlapping(bytes.as_ptr(), buf as *mut u8, n) };
    bytes.len() as i32
}

/// `EESEOut`: stores a handle in `i[0]` (low 32 bits) and `i[1]` (high 32 bits).
fn out_i(i: &mut [i32; 4], v: usize) -> i32 {
    let v = v as u64;
    i[0] = v as u32 as i32;
    i[1] = (v >> 32) as u32 as i32;
    0
}

/// The unit tab's Rust-owned parts (exact layout match for `struct EESEUnit`, ee/EESEUnit.h): `EETestFixture.cpp`
/// reads `mBuildWall` and `mBuildGate` directly from its pointer.
#[repr(C)]
#[allow(non_snake_case)]
pub(crate) struct EeScreensSeUnitParts {
    pub mRhombus: *mut EeGePrim,
    pub mBuildWall: EeScreensBuildWallFields,
    pub mBuildGate: EeScreensBuildGateFields,
    pub mPanelRectangle: GeRectangle,
    pub mForm: *mut c_void,
}

impl Drop for EeScreensSeUnitParts {
    fn drop(&mut self) {
        if !self.mRhombus.is_null() {
            // SAFETY: made by `ee_ge_game_prim_new` in `unit_parts_new`
            unsafe { ee_ge_prim_destroy(self.mRhombus) };
        }
    }
}

/// `new EESEUnit(form)`: rhombus coloured black, editor wall and gate placements, empty panel rectangle, form.
fn unit_parts_new(form: usize) -> usize {
    // SAFETY: `ee_ge_game_prim_new` allocates a rhombus; black colour is three f32s
    unsafe {
        let rhombus = ee_render::ge::game_hosts::ee_ge_game_prim_new(core::ptr::null_mut(), EeGePrimKind::Rhombus);
        let black = [0.0f32; 3];
        let c = black.as_ptr().cast::<c_void>();
        ee_ge_prim_vertices4(rhombus, ee_render::ge::bmpobj::EeGeBmpOp::VertexSetColor, c, c, c, c);
        Box::into_raw(Box::new(EeScreensSeUnitParts {
            mRhombus: rhombus,
            mBuildWall: crate::screens::placement_ffi::ee_screens_wall_new(true),
            mBuildGate: crate::screens::placement_ffi::ee_screens_gate_new(true),
            mPanelRectangle: GeRectangle::default(),
            mForm: form as *mut c_void,
        })) as usize
    }
}

/// The unit tab's gate placement (`&SeunTab(tab)->mBuildGate`).
///
/// # Safety
/// `tab` is a live `EeScreensSeUnitParts`.
pub(crate) unsafe fn unit_gate<'a>(tab: usize) -> &'a mut EeScreensBuildGateFields {
    // SAFETY: the caller's contract
    unsafe { &mut (*(tab as *mut EeScreensSeUnitParts)).mBuildGate }
}

/// The unit tab's wall placement (`&SeunTab(tab)->mBuildWall`).
///
/// # Safety
/// `tab` is a live `EeScreensSeUnitParts`.
pub(crate) unsafe fn unit_wall<'a>(tab: usize) -> &'a mut EeScreensBuildWallFields {
    // SAFETY: the caller's contract
    unsafe { &mut (*(tab as *mut EeScreensSeUnitParts)).mBuildWall }
}

/// An `EEARust` prefix up to `mName` (ee/EEARust.h: `RustAction`, `mPoint`, `mEdges`, `mPoll`, strings).
#[repr(C)]
struct ActionWithText {
    action: crate::screens::actions::RustAction,
    point: Ge2DPoint,
    edges: GeRectangle,
    poll: EeTimePoll,
    text: EeUWideStringObj,
    player_name: EeUWideStringObj,
    game_name: EeUWideStringObj,
    file_name: ee_base::ustring::EeUStringObj,
    description: ee_base::ustring::EeUStringObj,
    name: ee_base::ustring::EeUStringObj,
}

/// `EEUIFMGStatusBoxCall` (ee/EEUIFMGStatusBox.h: pointers record, `UWideString mText`, `GETextureDescription`).
#[repr(C)]
struct StatusBoxCall {
    obj: crate::screens::hud_fields::EeScreensStatusBoxCallObjects,
    text: EeUWideStringObj,
    desc: EeGeTextureDescription,
}

/// The question answer callback `ee_screens_question_answer(group, which)` as a dialog callback.
fn qa_callback(group: u32, which: u32) -> Option<crate::gamecpp::server_direct::Callback> {
    let f = crate::screens::question_answers_ffi::ee_screens_question_answer(group, which);
    if f.is_null() {
        None
    } else {
        // SAFETY: `ee_screens_question_answer` returns a `void (*)(UIForm*)` callback
        Some(unsafe { core::mem::transmute::<*const c_void, crate::gamecpp::server_direct::Callback>(f) })
    }
}

/// `UIForm::GetManager()`.
fn form_manager(form: usize) -> *mut c_void {
    direct::form_call(form as Cpp, ee_ui::formobj::EeUiFormCall::Manager, 0, 0) as *mut c_void
}

/// `gUIManager`.
fn ui_manager() -> *mut c_void {
    get!(gUIManager)
}

/// `gUserInterface`.
fn user_interface() -> *mut c_void {
    get!(gUserInterface)
}

/// `gUIManager->GetMainGameForm()`.
fn main_game_form() -> *mut c_void {
    let m = get!(gUIManager);
    direct::manager_call(m, ee_ui::managerobj::EeUiManagerCall::FormById, 0x64, 0, 0) as *mut c_void
}

/// The trigger tab family's statements (were `ee_screenscpp_seetx` cases: p0 and p1 the objects, p2 the out word);
/// None for the C++ host's.
pub(crate) fn seetx(op: u32, p: [usize; 3], i: &mut [i32; 4], f: &mut [f32; 4]) -> Option<i32> {
    use crate::screens::editor_effects::*;
    use crate::screens::editor_trigx::*;
    // SAFETY: p2 the statement's out word where named
    let out = |v: usize| unsafe { *(ptr::<usize>(p[2] as usize)) = v };
    let font = |text: usize| {
        let font = get!(gU531930);
        // SAFETY: the control's live text; the game's font
        unsafe {
            ee_render::ge::smallobj::ee_ge_text_set_font(crate::screens::editor_sefmx_direct::ge_text(text), font)
        }
    };
    let behavior = |k: i32| ee_data::tables::cp_behavior(k as usize);
    match op {
        EE_SCREENS_SEETX_LIST_GETEXT => out(direct::list_text(p[0] as Cpp, 0)),
        EE_SCREENS_SEETX_COMBO_LIST_FONT_530 => font(direct::list_text(direct::combo_list(p[0] as Cpp), 0)),
        EE_SCREENS_SEETX_EV_SLIDER => {
            out(slider_change_event_new(ptr::<c_void>(p[0] as usize), f[0], i[0] as i32) as usize);
        }
        EE_SCREENS_SEETX_FORMAT_NUMBER => {
            // SAFETY: p1 holds i0 bytes of format string
            let mut fmt = unsafe { wide(p[1], i[0]) };
            let mut buf = [0u8; 512];
            // SAFETY: NUL-terminated format string and stack buffer
            let n = unsafe {
                libc::snprintf(
                    buf.as_mut_ptr().cast::<c_char>(),
                    buf.len(),
                    fmt.bytes().as_ptr().cast::<c_char>(),
                    i[1] as u32 as u32,
                )
            };
            // SAFETY: temporary wide string
            unsafe { fmt.free() };
            let len = if n < 0 { 0 } else { (n as usize).min(buf.len() - 1) };
            *SEET_TEXT.lock().unwrap_or_else(|e| e.into_inner()) = buf[..len].to_vec();
        }
        EE_SCREENS_SEETX_FORMAT_FLOAT => {
            let mut buf = [0u8; 512];
            // SAFETY: p0 is a NUL-terminated C format string
            let n = unsafe {
                libc::snprintf(buf.as_mut_ptr().cast::<c_char>(), buf.len(), cptr::<c_char>(p[0] as usize), f[0] as f64)
            };
            let len = if n < 0 { 0 } else { (n as usize).min(buf.len() - 1) };
            *SEET_TEXT.lock().unwrap_or_else(|e| e.into_inner()) = buf[..len].to_vec();
        }
        EE_SCREENS_SEETX_KEPT_TEXT => {
            let text = SEET_TEXT.lock().unwrap_or_else(|e| e.into_inner());
            // SAFETY: p2 holds i3 bytes
            return Some(unsafe { write_bytes(p[2], i[3], &text) });
        }
        EE_SCREENS_SEETX_EDIT_FONT_530 => {
            font(direct::edit_call(p[0] as Cpp, ee_ui::editobj::EeUiEditCall::Text, 0, 0).unwrap_or(0) as usize)
        }
        EE_SCREENS_SEETX_COMBO_FONT_530 => font(direct::combo_ge_text(p[0] as Cpp) as usize),
        EE_SCREENS_SEETX_EVENT_ADD_STRING => {
            // SAFETY: p1 the live slider change event; p0 the text's i0 bytes
            unsafe {
                if let Some(sc) = ee_ui::slider_change::from_ui_event(ptr::<c_void>(p[1] as usize)) {
                    let mut text = wide(p[0], i[0]);
                    let bytes = core::ffi::CStr::from_ptr(text.bytes().as_ptr().cast::<c_char>()).to_bytes();
                    sc.add(f[0], bytes);
                    text.free();
                }
            }
        }
        EE_SCREENS_SEETX_GRAPHIC => out(ee_render::gfx::geffect_table::ee_gfx_geffect_get(i[0] as u32 as u32) as usize),
        EE_SCREENS_SEETX_UNIT_TYPE_CLASS => {
            out(crate::gamecpp::records::uc_at(ee_sim::units::uc_rest::ee_units_unit_type_at(i[0] as u32) as usize)
                as usize)
        }
        _ if (EE_SCREENS_SEETX_BEHAVIOR..EE_SCREENS_SEETX_BEHAVIOR + 16).contains(&op) => {
            let b = behavior(i[0]);
            return Some(match (op - EE_SCREENS_SEETX_BEHAVIOR) as i32 {
                EE_SCREENS_SEET_B_SETTABLE => b.mIsSettable as i32,
                EE_SCREENS_SEET_B_INT1_MIN => b.mIntValue1Min,
                EE_SCREENS_SEET_B_INT1_MAX => b.mIntValue1Max,
                EE_SCREENS_SEET_B_INT2_MIN => b.mIntValue2Min,
                EE_SCREENS_SEET_B_INT2_MAX => b.mIntValue2Max,
                EE_SCREENS_SEET_B_FLOAT_MIN => b.mFloatSliderMin,
                EE_SCREENS_SEET_B_FLOAT_MAX => b.mFloatSliderMax,
                EE_SCREENS_SEET_B_FLOAT_SCALE => b.mFloatSliderScale,
                _ => return None,
            });
        }
        _ => return None,
    }
    Some(0)
}

/// The player tab's host ops on a control p0 (were `ee_screenscpp_sepl` cases); None for the C++ host's.
pub(crate) fn sepl(op: u32, p: [usize; 3], i: &mut [i32; 4]) -> Option<i32> {
    use crate::screens::editor_players::*;
    use crate::screens::shells::{EE_SCREENS_SKOP_COLOR, EE_SCREENS_SKOP_SET_COLOR};
    use crate::screens::shells_seditor::{EE_SCREENS_SKOP_DIPLOMACY_SET, EE_SCREENS_SKOP_DIPLOMACY_STATE};
    let c = p[0] as Cpp;
    // SAFETY: no floats
    let shell = |op: u32, a: i64| unsafe {
        crate::screens::shells_ffi::ee_screens_shell_op_at(c, op, a, 0, core::ptr::null_mut())
    };
    match op {
        EE_SCREENS_SEPL_OP_DELETE => direct::control_delete(c),
        EE_SCREENS_SEPL_OP_COLOR => return Some(shell(EE_SCREENS_SKOP_COLOR, 0) as i32),
        EE_SCREENS_SEPL_OP_SET_COLOR => {
            shell(EE_SCREENS_SKOP_SET_COLOR, i[0] as i64);
        }
        EE_SCREENS_SEPL_OP_RADIO_CHECK => crate::screens::editor_sefmx_direct::radio_check(c),
        EE_SCREENS_SEPL_OP_DIPLOMACY => return Some(shell(EE_SCREENS_SKOP_DIPLOMACY_STATE, 0) as i32),
        EE_SCREENS_SEPL_OP_SET_DIPLOMACY => {
            shell(EE_SCREENS_SKOP_DIPLOMACY_SET, i[0] as i64);
        }
        EE_SCREENS_SEPL_OP_SET_STANCE => crate::gamecpp::world::ee_gamecpp_world_set_stance(
            crate::gamecpp::records::g_world() as *mut c_void,
            i[0] as u32,
            i[1] as i32,
            i[2] as i32,
        ),
        EE_SCREENS_SEPL_OP_MINIMAP_RECOLOR => crate::gamecpp::minimap::ee_gamecpp_minimap_recolor(get!(gMiniMap)),
        EE_SCREENS_SEPL_OP_NAME_TO_EDIT | EE_SCREENS_SEPL_OP_NAME_FROM_EDIT | EE_SCREENS_SEPL_OP_NAME_TO_LABEL => {
            // `gWorld.mPlayers[i0]->mName` to the edit box p0, from its line 0, or to the label p0
            let player = crate::gamecpp::records::g_player(i[0] as usize);
            // SAFETY: the live player's names record; its name a live string
            let name = unsafe { &mut (*ee_sim::units::player_objects::names_of(player as u64)).mName };
            match op {
                EE_SCREENS_SEPL_OP_NAME_TO_EDIT => crate::screens::editor_direct::edit_set_text(c, &name.bytes_vec()),
                EE_SCREENS_SEPL_OP_NAME_FROM_EDIT => {
                    let line = crate::screens::editor_direct::edit_line(c);
                    let mut obj = name.as_obj();
                    // SAFETY: the player's live name
                    unsafe { crate::screens::editor_trigx_ffi::wide_set(&mut obj, &line) };
                    *name = ee_sim::units::player_objects::UWideStringHandle::from_ptr(obj.rec);
                }
                _ => {
                    let text = direct::c_text(&name.bytes_vec());
                    direct::label_call_f(
                        c,
                        ee_ui::labelobj::EeUiLabelCall::SetText,
                        text.as_ptr() as isize,
                        1,
                        &mut [0.0; 4],
                    );
                }
            }
        }
        _ => return None,
    }
    Some(0)
}

/// The shared maker's statements (were `ee_screenscpp_sepx` cases: p2 the made control); None for the C++ host's.
pub(crate) fn sepx(op: u32, p: [usize; 3], i: &mut [i32; 4]) -> Option<i32> {
    use crate::screens::editor_sepl::*;
    use crate::screens::editor_seplx::*;
    use crate::screens::shells::EE_SCREENS_SKOP_COLOR;
    // SAFETY: (every arm) live controls, players, and buffers per the statement contract
    unsafe {
        match op {
            EE_SCREENS_SEPX_EVENT_SLIDER => {
                return Some(out_i(i, slider_change_event_new(ptr::<c_void>(p[1] as usize), 1.0, 0) as usize));
            }
            EE_SCREENS_SEPX_EVENT_UNIT_LIMIT => {
                let ev = crate::screens::editor_whole_ffi::ee_screens_see_new_slider(
                    crate::screens::editor_events::EE_SCREENS_SEE_UNIT_LIMIT,
                    ptr::<c_void>(p[1] as usize),
                    c"%g".as_ptr(),
                    1.0,
                    0.0,
                );
                return Some(out_i(i, crate::gamecpp::editor_actions_host::see_wrap(ev) as usize));
            }
            EE_SCREENS_SEPX_COLOR_DIFFERS | EE_SCREENS_SEPX_SET_PLAYER_COLOR => {
                let idx = crate::screens::shells_ffi::ee_screens_shell_op_at(
                    p[0] as Cpp,
                    EE_SCREENS_SKOP_COLOR,
                    0,
                    0,
                    core::ptr::null_mut(),
                ) as u32 as usize;
                let mut rgb = [0.0f32; 3];
                ee_data::tables::ee_data_player_color(idx, 0, &mut rgb);
                let pl =
                    ee_sim::units::player_objects::objects_of(crate::gamecpp::records::g_player(i[0] as usize) as u64);
                if op == EE_SCREENS_SEPX_COLOR_DIFFERS {
                    return Some(
                        ((*pl).mColor.red != rgb[0] || (*pl).mColor.green != rgb[1] || (*pl).mColor.blue != rgb[2])
                            as i32,
                    );
                }
                let pl = &mut *pl;
                ee_sim::units::player_rest::set_player_color(&mut pl.mColor, &mut pl.mShadeColor, rgb);
            }
            EE_SCREENS_SEPX_POST_406 | EE_SCREENS_SEPX_POST_407 => {
                let pl = crate::gamecpp::records::g_player(i[0] as usize);
                let epoch = crate::tech_tree::objects::with_tree(crate::tech_tree::objects::player_tree(pl), |t| {
                    t.mStartEpoch as isize as usize
                });
                let msg = if op == EE_SCREENS_SEPX_POST_406 { 0x406 } else { 0x407 };
                crate::screens::editor_selt_direct::post_editor(msg, i[0] as isize as usize, epoch);
            }
            EE_SCREENS_SEPX_COLOR_LIST => {
                let text = direct::list_text(p[2] as Cpp, 0);
                crate::screens::editor_seunx::ee_screens_sepl_color(
                    crate::screens::editor_sefmx_direct::ge_text(text),
                    i[0] as u32,
                );
            }
            EE_SCREENS_SEPX_CIV_NAME_ID => {
                let c = ee_sim::tech::civ::ee_tech_civ_civilization(i[0] as u32);
                return Some((*c).mNameID as i32);
            }
            EE_SCREENS_SEPX_CIV_FILE => {
                let c = ee_sim::tech::civ::ee_tech_civ_civilization(i[0] as u32);
                let bytes = core::ffi::CStr::from_ptr((*c).mFileName.as_ptr()).to_bytes();
                return Some(write_bytes(p[1], i[3], bytes));
            }
            EE_SCREENS_SEPX_PLAYER_APPLY_CIV => {
                let pl = crate::gamecpp::records::g_player(i[0] as usize);
                let file = (*ee_sim::units::player_objects::names_of(pl as u64)).mCivilizationFile.as_obj().string();
                crate::screens::civ_whole_ffi::ee_screens_civ_apply_file(file, pl as *mut c_void);
            }
            EE_SCREENS_SEPX_COMBO_SELECT_BLUE => combo_selected_bg(p[2], [0.0, 0.0, 1.0]),
            EE_SCREENS_SEPX_LIST_SELECT_BLUE => list_selected_bg(p[2] as Cpp, [0.0, 0.0, 1.0]),
            // `GetLoadThread()->Post403((void*)(uintptr_t)i0, i1 != 0)`: a player's tech tree to reload
            EE_SCREENS_SEPX_POST_403 => {
                crate::screens::editor_selt_direct::post_editor(0x403, i[0] as isize as usize, (i[1] != 0) as usize)
            }
            EE_SCREENS_SEPX_TT_LAND_BUILDING => {
                return Some(is_land_building(crate::gamecpp::records::uc_at(i[0] as usize) as usize) as i32)
            }
            EE_SCREENS_SEPX_SET_SHOWN => return Some(set_shown(i[0]) as i32),
            EE_SCREENS_SEPX_SET_NAME => {
                // the set's name into the caller's buffer (p1, i3 bytes): its whole length (`EESEWrite`)
                let set = ee_sim::app::unit_sets::ee_unit_sets_get(i[0] as u32 as usize);
                let name = &(*set).name;
                let name = name.strip_suffix(&[0]).unwrap_or(name);
                return Some(write_bytes(p[1], i[3], name));
            }
            EE_SCREENS_SEPX_SETS_COUNT => return Some(ee_sim::app::unit_sets::ee_unit_sets_count() as u32 as i32),
            _ => return None,
        }
    }
    Some(0)
}

/// The form's statements (were `ee_screenscpp_sefmx` cases: p0 the statement's object); None for the C++ host's.
pub(crate) fn sefmx(op: u32, p: [usize; 3], i: &mut [i32; 4], f: &[f32; 4]) -> Option<i32> {
    use crate::screens::editor_sefmx::*;
    use crate::screens::editor_selt_direct::{new, post};
    use crate::screens::editor_tabsx::{EE_SCREENS_SEELX_NEW_SLIDER_CHANGE, EE_SCREENS_SEX_ASK_EXIT};
    // SAFETY: (every arm) live handles per the statement contract
    unsafe {
        match op {
            EE_SCREENS_SEFMX_NEW_QUICK_ACTION => {
                let act = crate::screens::editor_seunx_direct::ga_new(
                    crate::screens::game_actions::EE_SCREENS_GA_EDITOR_QUICK,
                );
                let ext = crate::screens::str_direct::g_ustring(
                    crate::gamecpp::global_objects::gScenarioExtension.as_mut_ptr().cast(),
                );
                ee_base::ustring::ee_ustring_assign((*(act as *mut ActionWithText)).name.rec, ext);
                return Some(out_i(i, act));
            }
            EE_SCREENS_SEFMX_NEW_FULL_BACKGROUND => {
                let bg = ee_ui::bgobj::full_background_new(
                    c"textures\\Scenfull".as_ptr(),
                    4,
                    3,
                    ptr::<c_void>(p[1] as usize),
                    1024,
                    768,
                );
                return Some(out_i(i, bg as usize));
            }
            EE_SCREENS_SEFMX_DELETE_FULL_BACKGROUND => {
                ee_ui::bgobj::full_background_free(ptr::<_>(p[0] as usize));
            }
            EE_SCREENS_SEFMX_LOAD_BACKGROUND => {
                let depth = *(crate::gamecpp::global_objects::gTexturePixelDepth.0 as *const u32);
                let desc = EeGeTextureDescription {
                    surface_volatility: 1,
                    frame_format: 0,
                    pixel_depth: depth,
                    num_mip_levels_to_drop: 0,
                    is_3d_renderable: false,
                    is_transparency_enabled: false,
                    has_alpha: true,
                    create_mipmaps: true,
                    use_texture_pack: true,
                };
                ee_ui::bgobj::ee_ui_bg_call(
                    ptr::<_>(p[0] as usize),
                    ee_ui::bgobj::EeUiBgCall::FullLoad,
                    core::ptr::from_ref(&desc) as isize,
                    0,
                    core::ptr::null_mut(),
                );
            }
            EE_SCREENS_SEFMX_DRAW_FULL => {
                let mut r = [f[3], f[0], f[2], f[1]];
                return Some(ee_ui::bgobj::ee_ui_bg_call(
                    ptr::<_>(p[0] as usize),
                    ee_ui::bgobj::EeUiBgCall::FullDraw,
                    0,
                    0,
                    r.as_mut_ptr(),
                ) as i32 as i32);
            }
            EE_SCREENS_SEFMX_UNLOAD_BACKGROUND => {
                let editor = crate::screens::editor_form_ffi::editor_rust() as usize;
                let bg = crate::screens::editor_calls::sefm_get(
                    editor,
                    crate::screens::editor_form::EE_SCREENS_SEFM_FULL_BACKGROUND,
                );
                ee_ui::bgobj::ee_ui_bg_call(
                    bg as *mut _,
                    ee_ui::bgobj::EeUiBgCall::FullUnload,
                    0,
                    0,
                    core::ptr::null_mut(),
                );
            }
            EE_SCREENS_SEFMX_CIVILIZATION_POINTS => {
                let civ = &mut *((p[1] + core::mem::size_of::<usize>()) as *mut crate::civilization::EeGameCivFields);
                let pts = crate::screens::es_direct::civ_builder_points() as i32 as u32;
                civ.mMaxPoints = pts;
                civ.mAvailablePoints = pts;
            }
            EE_SCREENS_SEFMX_NEW_UNIT_PARTS => return Some(out_i(i, unit_parts_new(p[1]))),
            EE_SCREENS_SEFMX_DELETE_TAB_GROUP => {
                let parts = crate::screens::editor_groups_ffi::ee_screens_segr_free(ptr::<_>(p[0] as usize));
                if !parts.is_null() {
                    drop(Box::from_raw(parts as *mut EeScreensSeUnitParts));
                }
            }
            EE_SCREENS_SEFMX_SCROLL_EDGES => {
                let w = crate::screens::obj_direct::gb_window_width();
                let h = crate::screens::obj_direct::gb_window_height();
                (*(ptr::<ActionWithText>(p[0] as usize))).edges =
                    GeRectangle { bottom: h - 1.0, left: 0.0, right: w - 1.0, top: 0.0 };
            }
            x if x == EE_SCREENS_SEFMX_SEX + EE_SCREENS_SEX_ASK_EXIT => {
                let text =
                    core::ffi::CStr::from_ptr(crate::screens::editor_sefmx_direct::ee_screens_sefx_text()).to_bytes();
                crate::gamecpp::server_direct::error_display(
                    ui_manager(),
                    crate::screens::dialog::EE_SCREENS_DIALOG_YES_NO_CANCEL,
                    text,
                    core::ptr::null_mut(),
                    qa_callback(crate::screens::question_answers_ffi::EE_SCREENS_QA_SE_EXIT, 0),
                    qa_callback(crate::screens::question_answers_ffi::EE_SCREENS_QA_SE_EXIT, 1),
                    false,
                );
            }
            x if x == EE_SCREENS_SEFMX_SEELX + EE_SCREENS_SEELX_NEW_SLIDER_CHANGE => {
                return Some(out_i(i, slider_change_event_new(ptr::<c_void>(p[2] as usize), -4.0, 0x28) as usize));
            }
            EE_SCREENS_SEFMX_OPEN_CIV_BUILDER => {
                let civ = (p[1] + core::mem::size_of::<usize>()) as *mut c_void;
                return Some(crate::screens::ui_objects_ffi::ee_screens_ui_post(
                    user_interface().cast(),
                    0x420,
                    civ,
                    core::ptr::dangling_mut::<c_void>(),
                ) as i32);
            }
            EE_SCREENS_SEFMX_NEW_LOAD_THREAD => {
                // `new EESELoadThread(p2, 0)`: the handle into i0 (low 32 bits) and i1 (high)
                return Some(out_i(i, new(p[2])));
            }
            // `Post401()` (leave the editor and quit), `Post404()`, `Post405()` (start the scenario test)
            EE_SCREENS_SEFMX_POST_401 => post(p[0], 0x401, 0, 0),
            EE_SCREENS_SEFMX_POST_404 => post(p[0], 0x404, 0, 0),
            EE_SCREENS_SEFMX_POST_405 => post(p[0], 0x405, 0, 0),
            EE_SCREENS_SEFMX_THREAD_POST => post(p[0], i[0] as u32 as u32, p[2], 0),
            EE_SCREENS_SEFMX_COMBO_SELECTED_BG => combo_selected_bg(p[0], [f[0], f[1], f[2]]),
            _ => return None,
        }
    }
    Some(0)
}

/// The load thread's and the text actions' statements (were `ee_screenscpp_seltx` cases: p1 the terrain or the file
/// spec, p2 a text of a2 bytes); None for the C++ host's.
pub(crate) fn seltx(op: u32, p: [usize; 3], a: [i64; 4]) -> Option<i64> {
    use crate::screens::editor_selt::*;
    use ee_base::fs::spec::EeFsSpec;
    // `EETerrainTable::Get(a0)`: the loaded entry, 0 past the table's end or for a negative id
    let terrain = |index: i64| {
        let t = ee_data::db_tables::terrains().at(index as u32 as usize) as *const EeGameTerrain;
        // SAFETY: a loaded terrain
        if t.is_null() || unsafe { (*t).fields.mID } < 0 {
            core::ptr::null()
        } else {
            t
        }
    };
    let spec = ptr::<EeFsSpec>(p[1] as usize);
    // SAFETY: (every arm) the statement's contract: p1 a live terrain or file spec
    unsafe {
        Some(match op {
            EE_SCREENS_SELTX_POST_TEXT => {
                let lt = &*(cptr::<crate::screens::editor_selt_direct::EeScreensSeLoadThread>(p[0] as usize));
                let act = lt.mChangeLoadText as *mut ActionWithText;
                let mut text = wide(p[2], a[2] as i32);
                ee_base::ustring::ee_uwstring_assign((*act).text.rec, text.rec);
                text.free();
                crate::screens::es_direct::post_action(lt.mChangeLoadText);
                0
            }
            EE_SCREENS_SELTX_SET_CLASS_MEDIA => {
                crate::preload::set_unit_class_media(p[1], a[0]);
                0
            }
            EE_SCREENS_SELTX_GHOST => {
                let rot = if a[1] != 0 {
                    let editor = crate::screens::editor_form_ffi::editor_rust() as usize;
                    let group = crate::screens::editor_calls::sefm_get(
                        editor,
                        crate::screens::editor_form::EE_SCREENS_SEFM_GROUP
                            + crate::screens::editor_ids::EE_SCREENS_SE_EDITOR_TAB_UNITS as u32,
                    );
                    let tab = crate::screens::editor_groups_ffi::ee_screens_segr_tab(group as *const _);
                    crate::screens::editor_unit_ffi::ee_screens_seun_angle(tab.cast())
                } else {
                    0.0
                };
                sys::ee_units_ghost_create(a[0], ptr::<c_void>(p[1] as usize), rot, 0);
                0
            }
            EE_SCREENS_SELTX_FEOF => (libc::feof((*spec).stream as *mut libc::FILE) != 0) as i64,
            EE_SCREENS_SELTX_FGETS => {
                (!libc::fgets(ptr::<c_char>(p[2] as usize), a[3] as c_int, (*spec).stream as *mut libc::FILE).is_null())
                    as i64
            }
            EE_SCREENS_SELTX_WRITE_HEADER => {
                libc::fprintf((*spec).stream as *mut libc::FILE, c"{Version_%d}\n\n".as_ptr(), a[0] as i32) as u32
                    as i64
            }
            EE_SCREENS_SELTX_MESSAGE | EE_SCREENS_SELTX_FORM_MESSAGE => {
                let mgr = if op == EE_SCREENS_SELTX_MESSAGE { ui_manager() } else { form_manager(p[0]) };
                let bytes = core::slice::from_raw_parts(cptr::<u8>(p[2] as usize), a[2].max(0) as usize);
                crate::gamecpp::server_direct::error_display(
                    mgr,
                    crate::screens::dialog::EE_SCREENS_DIALOG_MESSAGE,
                    bytes,
                    core::ptr::null_mut(),
                    None,
                    None,
                    true,
                );
                0
            }
            EE_SCREENS_SELTX_QUESTION | EE_SCREENS_SELTX_FORM_QUESTION => {
                let mgr = if op == EE_SCREENS_SELTX_QUESTION { ui_manager() } else { form_manager(p[0]) };
                let bytes = core::slice::from_raw_parts(cptr::<u8>(p[2] as usize), a[2].max(0) as usize);
                let cb = qa_callback(crate::screens::question_answers_ffi::EE_SCREENS_QA_SEIA, u32::from(a[0] != 0));
                crate::gamecpp::server_direct::error_display(
                    mgr,
                    crate::screens::dialog::EE_SCREENS_DIALOG_QUESTION,
                    bytes,
                    ptr::<c_void>(p[1] as usize),
                    cb,
                    None,
                    false,
                );
                0
            }
            EE_SCREENS_SELTX_SPEC_COPY => {
                let dst = crate::screens::fs_direct::spec_new();
                ee_base::fs::spec::ee_fs_spec_assign(dst as *mut EeFsSpec, spec);
                dst as i64
            }
            EE_SCREENS_SELTX_TERRAIN => terrain(a[0]) as usize as i64,
            EE_SCREENS_SELTX_TERRAIN_NAME_ID => (*terrain(a[0])).fields.mNameID as i64,
            EE_SCREENS_SELTX_TERRAIN_CLASSES => {
                (*(cptr::<EeGameTerrain>(p[1] as usize))).members.mUnitClassCount as i64
            }
            EE_SCREENS_SELTX_TERRAIN_CLASS => {
                *(*(cptr::<EeGameTerrain>(p[1] as usize))).members.mUnitClasses.add(a[0] as u32 as usize) as i64
            }
            EE_SCREENS_SELTX_FOPEN_W => ee_base::fs::cppfile::ee_fs_file_fopen(spec, c"w".as_ptr()) as i64,
            EE_SCREENS_SELTX_FOPEN_R => ee_base::fs::cppfile::ee_fs_file_fopen(spec, c"r".as_ptr()) as i64,
            EE_SCREENS_SELTX_CLOSE => {
                ee_base::fs::cppfile::ee_fs_file_close(spec);
                0
            }
            EE_SCREENS_SELTX_CLASS_LAND_BUILDING => is_land_building(p[1]) as i64,
            EE_SCREENS_SELTX_SPEC_FILE => {
                // `SetFile(text)`: the text p2's a2 bytes
                let t =
                    crate::screens::game_cpp::EeScreensShimText { ptr: cptr::<u8>(p[2] as usize), len: a[2] as usize };
                crate::screens::fs_direct::spec_set_file(p[1], t);
                0
            }
            EE_SCREENS_SELTX_SPEC_DELETE => {
                crate::screens::fs_direct::spec_delete(p[1]);
                0
            }
            _ => return None,
        })
    }
}

/// The unit tab's statements answered in Rust (were `ee_screenscpp_seunx` cases).
pub(crate) fn seunx(op: u32, p: [usize; 3], i: &[i32; 4], f: &[f32; 4]) -> Option<i32> {
    use crate::screens::editor_seunx::*;
    // SAFETY: (every arm) live tab, control, unit, and out pointers per the statement contract
    unsafe {
        match op {
            EE_SCREENS_SEUNX_POST_402 => {
                crate::screens::editor_selt_direct::post_editor(0x402, i[0] as isize as usize, i[1] as isize as usize);
            }
            EE_SCREENS_SEUNX_MOUSE_TILE => {
                let pos = crate::gamecpp::msg_direct::mouse_position();
                let mut pt = [0 as i32; 2];
                crate::gamecpp::utilities::ee_gamecpp_point_unit_or_tile(
                    core::ptr::from_ref(&pos).cast(),
                    p[0] as *mut *mut c_void,
                    pt.as_mut_ptr().cast(),
                    true,
                );
                *(ptr::<i32>(p[1] as usize)) = pt[0];
                *(ptr::<i32>(p[2] as usize)) = pt[1];
            }
            EE_SCREENS_SEUNX_PANEL_AND => {
                let tab = &*(cptr::<EeScreensSeUnitParts>(p[1] as usize));
                let other = &*(cptr::<GeRectangle>(p[2] as usize));
                if let Some(hit) = tab.mPanelRectangle.and(other) {
                    *(ptr::<GeRectangle>(p[0] as usize)) = hit;
                    return Some(1);
                }
                return Some(0);
            }
            EE_SCREENS_SEUNX_DRAW_PANEL => {
                let tab = &*(cptr::<EeScreensSeUnitParts>(p[1] as usize));
                if let Some(form_rust) = direct::form(tab.mForm) {
                    let clip = *(cptr::<GeRectangle>(p[0] as usize));
                    let to_ui = |r: GeRectangle| UiRect { bottom: r.bottom, left: r.left, right: r.right, top: r.top };
                    ee_ui::formobj::ee_ui_form_draw_tiles(
                        &form_rust,
                        ptr::<c_void>(p[2] as usize),
                        to_ui(clip),
                        UiRect { bottom: 255.0, left: 0.0, right: 255.0, top: 0.0 },
                        to_ui(tab.mPanelRectangle),
                    );
                }
            }
            EE_SCREENS_SEUNX_PANEL_LEFT => (*(ptr::<EeScreensSeUnitParts>(p[1] as usize))).mPanelRectangle.left = f[0],
            EE_SCREENS_SEUNX_PANEL_TOP => (*(ptr::<EeScreensSeUnitParts>(p[1] as usize))).mPanelRectangle.top = f[0],
            EE_SCREENS_SEUNX_PANEL_RIGHT => {
                (*(ptr::<EeScreensSeUnitParts>(p[1] as usize))).mPanelRectangle.right = f[0]
            }
            EE_SCREENS_SEUNX_PANEL_BOTTOM => {
                (*(ptr::<EeScreensSeUnitParts>(p[1] as usize))).mPanelRectangle.bottom = f[0]
            }
            EE_SCREENS_SEUNX_PANEL_DIRTY => {
                let tab = &*(cptr::<EeScreensSeUnitParts>(p[1] as usize));
                let form = direct::with_fields(p[2] as Cpp, |r| r.mForm).unwrap_or(core::ptr::null_mut());
                let mgr = form_manager(form as usize);
                let r = tab.mPanelRectangle;
                let mut buf = [r.bottom, r.left, r.right, r.top];
                direct::manager_call_f(
                    mgr,
                    ee_ui::managerobj::EeUiManagerCall::AddDirtyRectangle,
                    form as isize,
                    0,
                    0,
                    &mut buf,
                );
            }
            EE_SCREENS_SEUNX_GATE_FIELDS => {
                *(ptr::<usize>(p[0] as usize)) =
                    core::ptr::addr_of_mut!((*(ptr::<EeScreensSeUnitParts>(p[1] as usize))).mBuildGate) as usize;
            }
            EE_SCREENS_SEUNX_WALL_FIELDS => {
                *(ptr::<usize>(p[0] as usize)) =
                    core::ptr::addr_of_mut!((*(ptr::<EeScreensSeUnitParts>(p[1] as usize))).mBuildWall) as usize;
            }
            EE_SCREENS_SEUNX_GATE_WALL_OF_UNIT => {
                let (pl, cls) = (crate::gamecpp::records::unit_player(p[2]), crate::gamecpp::records::unit_class(p[2]));
                let tech = (*crate::gamecpp::records::uc_fields(cls)).mTechnology;
                let node = crate::tech_tree::objects::get(crate::tech_tree::objects::player_tree(pl), tech);
                let wt = crate::tech_tree::objects::unit_class(node.expect("the tree's tech node"), 0);
                (*(ptr::<EeScreensSeUnitParts>(p[1] as usize))).mBuildGate.wall_type = wt as i32;
            }
            EE_SCREENS_SEUNX_GATE_UPDATE | EE_SCREENS_SEUNX_WALL_UPDATE => {
                let tab = &mut *(ptr::<EeScreensSeUnitParts>(p[1] as usize));
                let mut call: crate::screens::hud_direct::FormCallHead = core::mem::zeroed();
                call.o.mForm = main_game_form();
                if op == EE_SCREENS_SEUNX_GATE_UPDATE {
                    call.o.mGate = core::ptr::from_mut(&mut tab.mBuildGate).cast();
                    crate::screens::main_form_ffi::ee_screens_gate_update(
                        core::ptr::from_mut(&mut call).cast(),
                        &mut tab.mBuildGate,
                        f[0],
                        f[1],
                    );
                } else {
                    call.o.mWall = core::ptr::from_mut(&mut tab.mBuildWall).cast();
                    crate::screens::main_form_ffi::ee_screens_wall_update(
                        core::ptr::from_mut(&mut call).cast(),
                        &mut tab.mBuildWall,
                        f[0],
                        f[1],
                    );
                }
            }
            _ => return None,
        }
    }
    Some(0)
}

/// The map tab's statements answered in Rust (were `ee_screenscpp_sempx` cases).
pub(crate) fn sempx(op: u32, p: [usize; 3]) -> Option<i32> {
    if op != crate::screens::editor_tabsx::EE_SCREENS_SEMPX_PROCESS_SELECTION {
        return None;
    }
    let trigger = ee_ui::ids::UIControlTriggerID::kControlTriggerSelectionChanged as isize;
    let ev = direct::control_call(p[0] as Cpp, EeUiControlCall::TriggerEvent, trigger, 0) as *mut c_void;
    // SAFETY: the control's live selection-changed event
    unsafe {
        ee_ui_event_process(
            crate::gamecpp::records::ui_event(ev as usize),
            core::ptr::null_mut(),
            ptr::<c_void>(p[0] as usize),
        )
    };
    Some(0)
}

/// The upgrade panel's statements answered in Rust (were `ee_screenscpp_seupx` cases).
pub(crate) fn seupx(op: u32, p: [usize; 3]) -> Option<i32> {
    if op != crate::screens::editor_tabsx::EE_SCREENS_SEUPX_FILL {
        return None;
    }
    // SAFETY: p0 is a live `EEUIFMGStatusBox*`, p1 a live `EEUnit*` or NULL
    unsafe {
        let mut call = StatusBoxCall {
            obj: crate::screens::hud_fields::EeScreensStatusBoxCallObjects {
                mBox: ptr::<c_void>(p[0] as usize),
                mUnit: ptr::<c_void>(p[1] as usize),
                mComplex: core::ptr::null_mut(),
                mTextures: [core::ptr::null_mut(); 4],
            },
            text: EeUWideStringObj::from_bytes(b""),
            desc: core::mem::zeroed(),
        };
        crate::screens::status_box_ffi::ee_screens_status_box_fill(core::ptr::from_mut(&mut call).cast(), p[1] != 0);
        call.text.free();
    }
    Some(0)
}

/// The terrain tab's statements answered in Rust (were `ee_screenscpp_setnx` cases); None for the C++ host's.
pub(crate) fn setnx(op: u32, p: [usize; 3], i: &[i32; 4], f: &[f32; 4]) -> Option<i32> {
    use crate::screens::editor_setnx::*;
    // `GetLoadThread()->Post408(i0)`, `Post409(i0)`: a terrain type's media to load, to unload
    if op == EE_SCREENS_SETNX_POST_408 || op == EE_SCREENS_SETNX_POST_409 {
        let message = if op == EE_SCREENS_SETNX_POST_408 { 0x408 } else { 0x409 };
        crate::screens::editor_selt_direct::post_editor(message, i[0] as isize as usize, 0);
        return Some(0);
    }
    // SAFETY: (every arm) live controls, terrains, classes, and out slots per the statement contract
    unsafe {
        let bitmap_of = |c: usize| -> *mut c_void {
            let off = core::mem::size_of::<usize>() + core::mem::size_of::<ee_ui::controlobj::EeUiControlFields>();
            let rec = (c + off) as *const ee_ui::mediaobj::EeUiBitmapFields;
            (*rec).mBitmap
        };
        Some(match op {
            EE_SCREENS_SETNX_UIBITMAP_NEW => {
                let mut m = ee_ui::tableobj::EeUiTableMake::of(
                    ee_ui::tableobj::EeUiTableKind::Bitmap,
                    crate::screens::editor_ids::EE_SCREENS_SE_TERRAIN_BITMAP as u32,
                    p[1] as Cpp,
                    i[0] as u32,
                    0,
                    UiRect::new(f[0], f[1], f[2], f[3]),
                );
                m.normal = p[2] as isize;
                *(ptr::<usize>(p[0] as usize)) = direct::make(&m) as usize;
                0
            }
            EE_SCREENS_SETNX_CLASS_BUTTON_TEXTURE => {
                let btn = crate::gamecpp::records::uc_links(crate::gamecpp::records::uc_at(i[0] as usize) as usize)
                    .mButton
                    .raw();
                *(ptr::<usize>(p[0] as usize)) = (*(btn as *const EeGameButton)).members.mTexture as usize;
                0
            }
            EE_SCREENS_SETNX_PREVIEW_TEXTURE => {
                let bmp = bitmap_of(p[1]);
                let form = direct::with_fields(p[0] as Cpp, |r| r.mForm).unwrap_or(core::ptr::null_mut());
                let screen = direct::manager_call(
                    form_manager(form as usize),
                    ee_ui::managerobj::EeUiManagerCall::Screen,
                    0,
                    0,
                    0,
                ) as u32;
                ee_ge_bmp_set_texture(counted(bmp as usize), ptr::<c_void>(p[2] as usize), screen);
                0
            }
            EE_SCREENS_SETNX_PREVIEW_BITMAP => {
                let bmp = bitmap_of(p[1]);
                *(ptr::<usize>(p[0] as usize)) = counted::<EeGeBitmap>(bmp as usize) as usize;
                0
            }
            EE_SCREENS_SETNX_PAINT_TERRAIN | EE_SCREENS_SETNX_PAINT_BULLDOZER => {
                let a = crate::screens::editor_seunx_direct::ga_new(
                    crate::screens::game_actions::EE_SCREENS_GA_EDITOR_PAINT,
                );
                let (kind, a0, a1) = if op == EE_SCREENS_SETNX_PAINT_TERRAIN {
                    (crate::screens::editor_actions::EE_SCREENS_SEA_PAINT_TERRAIN, i[0], i[1])
                } else {
                    (crate::screens::editor_actions::EE_SCREENS_SEA_PAINT_BULLDOZER, 0, 0)
                };
                (*crate::screens::actions::ga_fields(a)).mPaint =
                    Some(crate::screens::editor_actions_ffi::ee_screens_sea_paint_new(kind, a0, a1));
                *(ptr::<usize>(p[0] as usize)) = a;
                0
            }
            EE_SCREENS_SETNX_T_CLASS_COUNT => (*(cptr::<EeGameTerrain>(p[1] as usize))).members.mUnitClassCount as i32,
            EE_SCREENS_SETNX_T_PREVIEW => {
                *(ptr::<usize>(p[2] as usize)) =
                    (*(cptr::<EeGameTerrain>(p[1] as usize))).members.mPreviewTexture as usize;
                0
            }
            EE_SCREENS_SETNX_T_CLASS => *(*(cptr::<EeGameTerrain>(p[1] as usize))).members.mUnitClasses as i32,
            _ => return None,
        })
    }
}
