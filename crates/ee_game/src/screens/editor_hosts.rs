//! The trigger tab family's statement hosts in Rust (were `EEUIFScenarioEditor.cpp`'s `ee_screenscpp_setrx`,
//! `_searx`, `_seobx`, `_sets`, `_setsx`, `_seetx`, `_seet` and `_sect` cases; scenario/RTS round 5): the toolkit's
//! calls through `ee_ui::direct`, the editor form's slots through its Rust object, the name lists Rust-owned
//! ([`EeScenarioNames`]), the world through the gamecpp shims. Each host answers its ops here; `None` is the C++
//! host's (the cases still there: the C++ classes' constructors, the sorted vectors, the kept texts' formats).
#![allow(clippy::unnecessary_cast)] // c_long and c_ulong are 32 bits on Windows, 64 on LP64

use core::cell::RefCell;
use core::ffi::c_void;

use ee_base::math::types::{Ge2DPoint, Ge3DLine, Ge3DPoint, GeRectangle};
use ee_base::ustring::EeUWideStringObj;
use ee_sim::scenario::entry::{ee_scenario_en_list_names, EeScenarioNames};
use ee_sim::scenario::lists::*;
use ee_ui::buttonobj::EeUiButtonCall;
use ee_ui::comboobj::EeUiComboCall;
use ee_ui::controlobj::EeUiControlCall;
use ee_ui::direct::{self, Cpp};
use ee_ui::formobj::EeUiFormCall;
use ee_ui::obj::EeUiOp;

use crate::screens::editor_area::*;
use crate::screens::editor_calls as calls;
use crate::screens::editor_effects::*;
use crate::screens::editor_form::*;
use crate::screens::editor_ids::*;
use crate::screens::editor_object::*;
use crate::screens::editor_trigger::*;
use crate::screens::editor_trigx::*;
use crate::screens::editor_tscreen::*;
use crate::screens::game_cpp::{Cpp as _, Ffi};
use crate::screens::hud_direct::{label_set_text, label_text};

/// cbindgen:ignore
mod sys {

    pub(crate) use crate::gamecpp::editor_actions_host::sea_new as ee_screenscpp_sea_new;
    pub(crate) use crate::gamecpp::editor_actions_host::see_wrap as ee_screenscpp_see_wrap;
}

/// Text-alignment notes for EE-SIM editor labels (was EEGraphics.cpp's `gSeetAlignments`, read by `sed_host.rs`).
static SEET_ALIGNMENTS: std::sync::Mutex<Option<std::collections::HashMap<usize, u32>>> = std::sync::Mutex::new(None);

pub(crate) fn seet_alignment_note(obj: usize, align: u32) {
    let mut guard = SEET_ALIGNMENTS.lock().unwrap_or_else(|e| e.into_inner());
    guard.get_or_insert_with(std::collections::HashMap::new).insert(obj, align);
}

pub(crate) fn seet_alignment_has(obj: usize) -> bool {
    let guard = SEET_ALIGNMENTS.lock().unwrap_or_else(|e| e.into_inner());
    guard.as_ref().is_some_and(|m| m.contains_key(&obj))
}

pub(crate) fn seet_alignment_get(obj: usize) -> u32 {
    let guard = SEET_ALIGNMENTS.lock().unwrap_or_else(|e| e.into_inner());
    guard.as_ref().and_then(|m| m.get(&obj).copied()).unwrap_or(0)
}

/// An `EESEERust`'s typed event payload extracted from a `UIEvent*`.
fn see_of(event: *mut c_void) -> Option<crate::screens::editor_whole_ffi::SeeEventRef> {
    crate::screens::editor_whole_ffi::see_from_ui_event(event)
}

thread_local! {
    /// The kept name lists: the seet NAMES op's (0) and the sequences' own (1) (were `sSeetNames`), the trigger
    /// tab's (were `sSetsNames`).
    static NAMES: RefCell<[EeScenarioNames; 3]> = const { RefCell::new([Vec::new(), Vec::new(), Vec::new()]) };
    /// The remove button's kept text (was `sSetrText`).
    static SETR_TEXT: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
}

/// The area screen's kept point, its tile's coordinates, the screen line and its ground location (were the C++'s
/// `sSearPoint`, `sSearX`, `sSearY`, `sSearLine`, `sSearLocation`).
#[derive(Default)]
struct Sear {
    point: Ge2DPoint,
    x: i32,
    y: i32,
    line: Ge3DLine,
    location: Ge3DPoint,
}

thread_local! {
    static SEAR: RefCell<Sear> = RefCell::new(Sear::default());
}

/// The trigger tab's list in [`NAMES`].
const SETS_NAMES: usize = 2;

/// The scenario manager's name list `which` (`GetNames`) appended to the list at `out`.
fn names_into(which: u32, out: usize) {
    let m = crate::screens::editor_trigx_ffi::scenario_manager();
    ee_scenario_en_list_names(m, which, crate::gamecpp::records::at_head_mut::<EeScenarioNames>(out, 0));
}

/// The kept list `k`, borrowed for `f`.
fn with_names<R>(k: usize, f: impl FnOnce(&mut EeScenarioNames) -> R) -> R {
    NAMES.with(|n| f(&mut n.borrow_mut()[k]))
}

/// The kept list `k` filled from the scenario manager's names `which`.
fn names_get(k: usize, which: u32) {
    let mut v = with_names(k, core::mem::take);
    let m = crate::screens::editor_trigx_ffi::scenario_manager();
    ee_scenario_en_list_names(m, which, &mut v);
    with_names(k, |n| *n = v);
}

/// The `n` bytes at `p` up to a NUL (`UWideString(std::string(p, n).c_str())`).
///
/// # Safety
/// `p` holds `n` bytes (or `n` is not positive).
unsafe fn bytes(p: usize, n: i32) -> Vec<u8> {
    if n <= 0 || p == 0 {
        return Vec::new();
    }
    // SAFETY: the contract
    let b = unsafe { core::slice::from_raw_parts(p as *const u8, n as usize) };
    b[..b.iter().position(|&c| c == 0).unwrap_or(b.len())].to_vec()
}

/// A text into the buffer `p` of `capacity` bytes (`EESEWrite`): its whole length.
///
/// # Safety
/// `p` holds `capacity` bytes.
unsafe fn write(p: usize, capacity: i32, t: &[u8]) -> i32 {
    let n = t.len().min(capacity.max(0) as usize);
    if n > 0 {
        // SAFETY: the contract
        unsafe { core::ptr::copy_nonoverlapping(t.as_ptr(), p as *mut u8, n) };
    }
    t.len() as i32
}

/// `*out = v` (a statement's out word p2).
///
/// # Safety
/// `out` is an out word.
unsafe fn found(out: usize, v: usize) -> i32 {
    // SAFETY: the contract
    unsafe { *(out as *mut usize) = v };
    0
}

/// The live editor form's Rust object (`EEUIFScenarioEditor::mRust`).
fn editor() -> usize {
    crate::screens::editor_form_ffi::editor_rust() as usize
}

/// The editor's tab group `group`'s tab (`GetTab`).
fn tab(group: i32) -> usize {
    calls::segr_tab(calls::sefm_get(editor(), EE_SCREENS_SEFM_GROUP + group as u32))
}

/// The editor's trigger tab (`GetTriggerTab`).
fn trigger_tab() -> usize {
    tab(EE_SCREENS_SE_EDITOR_TAB_TRIGGERS)
}

/// `UIComboBox::GetTextLabel()` (the combo box's part 4).
fn combo_label(c: Cpp) -> Cpp {
    direct::combo_call(c, EeUiComboCall::Part, 4, 0).unwrap_or(0) as Cpp
}

/// The radio button's virtual `Check()`.
fn radio_check(c: Cpp) {
    direct::control_virtual(c, EeUiOp::RadioCheck, 0, 0, &mut [0.0; 4]);
}

/// A button's `SetText(text, font)` (`kind` the button's, check box's or radio button's call).
fn button_text(c: Cpp, kind: EeUiButtonCall, text: &[u8], font: *mut c_void) {
    let mut s = EeUWideStringObj::from_bytes(text);
    direct::button_call(c, kind, &s as *const EeUWideStringObj as isize, font as isize);
    // SAFETY: the temporary, freed once (the button copied it)
    unsafe { s.free() };
}

/// `new EESEERust(event)` of a Rust event.
fn see_wrap(event: Option<crate::screens::editor_whole_ffi::SeeEventRef>) -> usize {
    sys::ee_screenscpp_see_wrap(event) as usize
}

// ---------------------------------------------------------------------------------------- the trigger screen

/// The trigger screen's statements (`EE_SCREENS_SETRX_*`, its ops from 200).
pub(crate) fn setrx(op: u32, p: [usize; 3], i: &mut [i32; 4], _f: &mut [f32; 4]) -> i32 {
    let c = p[0] as Cpp;
    // SAFETY: (every arm) the statement's contract: live controls, p0 an out word or a name list where named
    unsafe {
        match op {
            EE_SCREENS_SETR_OP_GET_NAMES => names_into(EE_SCENARIO_NAMES_TRIGGERS, p[0]),
            EE_SCREENS_SETR_OP_NEW_EVENT => {
                found(p[0], Ffi.screen_event_new(crate::screens::scenario_editor::EE_SCREENS_SE_TRIGGER_OPERATOR));
            }
            EE_SCREENS_SETR_OP_RELEASE_EVENT => Ffi.event_dereference(p[0]),
            EE_SCREENS_SETRX_FORMAT_REMOVE => {
                let mut t = bytes(p[1], i[0]);
                t.push(b' ');
                t.extend_from_slice(&label_text(c));
                SETR_TEXT.with(|s| *s.borrow_mut() = t);
            }
            EE_SCREENS_SETRX_BUTTON_KEPT_TEXT => {
                let t = SETR_TEXT.with(|s| s.borrow().clone());
                button_text(c, EeUiButtonCall::SetText, &t, crate::gamecpp::globals::get!(gU531934));
            }
            EE_SCREENS_SETRX_TRIGGER_TAB => {
                found(p[2], trigger_tab());
            }
            EE_SCREENS_SETRX_RADIO_CHECK => radio_check(c),
            EE_SCREENS_SETRX_COMBO_LABEL_TEXT => label_set_text(combo_label(c), &bytes(p[1], i[0])),
            _ => {}
        }
    }
    0
}

// ---------------------------------------------------------------------------------------- the area screen

/// The area screen's statements (`EE_SCREENS_SEAR_OP_*` from 600, `EE_SCREENS_SEARX_*` from 500).
pub(crate) fn searx(op: u32, p: [usize; 3], i: &mut [i32; 4], f: &mut [f32; 4]) -> i32 {
    use crate::screens::editor_seplx::EeScreensSeBrushGroup;
    let brush = || calls::sefm_get(editor(), EE_SCREENS_SEFM_BRUSH_GROUP) as *mut EeScreensSeBrushGroup;
    // SAFETY: (every arm) the statement's contract: a live name list, area, combo box or brush group
    unsafe {
        match op {
            EE_SCREENS_SEAR_OP_NAMES => names_into(EE_SCENARIO_NAMES_USER_AREAS, p[0]),
            EE_SCREENS_SEAR_OP_HIGHLIGHT => (*brush()).highlight_shown = i[0] != 0,
            EE_SCREENS_SEAR_OP_PAINT_AREA => {
                // (`GERectangle(left, top, right, bottom)`)
                let b = &mut *brush();
                (b.left, b.top, b.right, b.bottom) = (f[0], f[1], f[2], f[3]);
            }
            EE_SCREENS_SEAR_OP_UI_HIDDEN => {
                return (calls::sefm_get(editor(), EE_SCREENS_SEFM_UI_HIDDEN) != 0) as i32;
            }
            EE_SCREENS_SEARX_GET_SELECTION => {
                if let Some(id) = ee_sim::ids::ScenarioElementId::from_raw(p[0] as u64) {
                    let mut s: u32 =
                        ee_sim::scenario::store::with_area(id, |a| a.mFields.mSelectMode as u32).unwrap_or(0);
                    direct::combo_current_selection(p[1] as Cpp, &mut s);
                    ee_sim::scenario::store::with_area_mut(id, |a| a.mFields.mSelectMode = s as _);
                }
            }
            EE_SCREENS_SEAR_OP_IN_VIEW => {
                let (x, y) = if i[0] != 0 { (Ffi.mouse_x(), Ffi.mouse_y()) } else { (f[0], f[1]) };
                return Ffi.view_contains(x, y) as i32;
            }
            EE_SCREENS_SEARX_POINT => SEAR.with(|s| {
                let mut s = s.borrow_mut();
                s.point = if i[0] != 0 {
                    Ge2DPoint { x: Ffi.mouse_x(), y: Ffi.mouse_y() }
                } else {
                    Ge2DPoint { x: f[0], y: f[1] }
                };
            }),
            EE_SCREENS_SEARX_XY_RESET => SEAR.with(|s| (s.borrow_mut().x, s.borrow_mut().y) = (0, 0)),
            EE_SCREENS_SEARX_LOCATION_RESET => SEAR.with(|s| s.borrow_mut().location = Ge3DPoint::default()),
            EE_SCREENS_SEARX_PICK => {
                return SEAR.with(|s| {
                    let s = &mut *s.borrow_mut();
                    let map = crate::gamecpp::map::world_map() as *mut c_void;
                    !crate::gamecpp::map_more::ee_gamecpp_mx_pick_tile(map, &s.point, &mut s.x, &mut s.y, true)
                        .is_null() as i32
                });
            }
            EE_SCREENS_SEARX_TILE_AT => {
                let t = SEAR.with(|s| {
                    let s = &mut *s.borrow_mut();
                    let map = crate::gamecpp::map::world_map() as *mut c_void;
                    crate::gamecpp::map::ee_gamecpp_map_tile_at(map, &s.point, &mut s.x, &mut s.y) as usize
                });
                found(p[2], t);
            }
            EE_SCREENS_SEARX_SCREEN_LINE => SEAR.with(|s| {
                let s = &mut *s.borrow_mut();
                crate::gamecpp::map::ee_gamecpp_map_screen_line(&s.point, &mut s.line);
            }),
            EE_SCREENS_SEARX_SOLVE => {
                let z = crate::gamecpp::map::tile_height(p[0] as _);
                SEAR.with(|s| {
                    let s = &mut *s.borrow_mut();
                    if let Some((_, at)) = s.line.solve_for_z_point(z) {
                        s.location = at;
                    }
                });
            }
            EE_SCREENS_SEARX_GROUND_X => SEAR.with(|s| {
                let s = &mut *s.borrow_mut();
                s.x = s.location.x as i32;
            }),
            EE_SCREENS_SEARX_GROUND_Y => SEAR.with(|s| {
                let s = &mut *s.borrow_mut();
                s.y = s.location.y as i32;
            }),
            EE_SCREENS_SEARX_X => return SEAR.with(|s| s.borrow().x as i32),
            EE_SCREENS_SEARX_Y => return SEAR.with(|s| s.borrow().y as i32),
            EE_SCREENS_SEARX_LBUTTON_DOWN => return Ffi.mouse_left_down() as i32,
            EE_SCREENS_SEARX_LBUTTON_PRESSED => return Ffi.mouse_left_just_pressed() as i32,
            EE_SCREENS_SEARX_LBUTTON_UNPRESSED => return Ffi.mouse_left_just_unpressed() as i32,
            EE_SCREENS_SEARX_NEW_PAINT => {
                use crate::screens::editor_whole::EE_SCREENS_SEW_PAINT_AREA;
                let args = [i[0], i[1], 0, 0];
                let a = sys::ee_screenscpp_sea_new(EE_SCREENS_SEW_PAINT_AREA, core::ptr::null_mut(), args.as_ptr());
                found(p[2], a as usize);
            }
            EE_SCREENS_SEARX_BOUNDS_VIEW => {
                Ffi.mouse_set_bounds(Ffi.view_left(), Ffi.view_top(), Ffi.view_right(), Ffi.view_bottom());
            }
            EE_SCREENS_SEARX_VIEW_LEFT => f[0] = Ffi.view_left(),
            EE_SCREENS_SEARX_VIEW_TOP => f[0] = Ffi.view_top(),
            EE_SCREENS_SEARX_VIEW_RIGHT => f[0] = Ffi.view_right(),
            EE_SCREENS_SEARX_VIEW_BOTTOM => f[0] = Ffi.view_bottom(),
            EE_SCREENS_SEARX_BOUNDS_WINDOW => {
                let (w, h) = (window_size(false), window_size(true));
                Ffi.mouse_set_bounds(0.0, 0.0, w, h);
            }
            EE_SCREENS_SEARX_WINDOW_WIDTH => f[0] = window_size(false),
            EE_SCREENS_SEARX_WINDOW_HEIGHT => f[0] = window_size(true),
            EE_SCREENS_SEAR_OP_PAINT_CORNER => {
                if let Some(a) = (*crate::screens::actions::ga_fields(p[0])).mAction.clone() {
                    crate::screens::editor_whole_ffi::ee_screens_sew_area_corner(&a, i[0], i[1]);
                }
            }
            EE_SCREENS_SEARX_PAINT_AREA => {
                // (left, top, right, bottom)
                if let Some(a) = (*crate::screens::actions::ga_fields(p[0])).mAction.clone() {
                    crate::screens::editor_whole_ffi::ee_screens_sew_area(&a, i.as_mut_ptr());
                }
            }
            EE_SCREENS_SEAR_OP_PAINT_RELEASE | EE_SCREENS_SEARX_PAINT_RELEASE => Ffi.action_dereference(p[0]),
            EE_SCREENS_SEARX_SET_EDGES => {
                let scroll = calls::sefm_get(editor(), EE_SCREENS_SEFM_EDGE_SCROLL) as *mut ScrollAction;
                (*scroll).edges = GeRectangle { left: f[0], top: f[1], right: f[2], bottom: f[3] };
            }
            _ => {}
        }
    }
    0
}

/// The edge scroll (`EEAScroll`, an `EEARust`, ee/EEARust.h): the action's record, then `mPoint` and `mEdges`.
#[repr(C)]
struct ScrollAction {
    action: crate::screens::actions::RustAction,
    point: Ge2DPoint,
    edges: GeRectangle,
}

/// The game window's width (`height` false) or height as a float (`ee_ge_win_size`).
fn window_size(height: bool) -> f32 {
    if height {
        crate::screens::obj_direct::gb_window_height()
    } else {
        crate::screens::obj_direct::gb_window_width()
    }
}

// ---------------------------------------------------------------------------------------- the object screen

/// The object screen's statements (`EE_SCREENS_SEOB_OP_*` from 100, `EE_SCREENS_SEOBX_*` from 200).
pub(crate) fn seobx(op: u32, p: [usize; 3], i: &mut [i32; 4], f: &mut [f32; 4]) -> i32 {
    let selected = |k: isize| calls::sefm_selected(editor(), k);
    // SAFETY: (every arm) the statement's contract: a live name list or unit where named
    unsafe {
        match op {
            EE_SCREENS_SEOB_OP_CLEAR_SELECTION => {
                calls::sefm_call(editor(), EE_SCREENS_SEFM_CLEAR_SELECTION, 0, 0, core::ptr::null());
            }
            EE_SCREENS_SEOB_OP_PLAYER_COUNT => {
                let players = tab(EE_SCREENS_SE_EDITOR_TAB_PLAYERS);
                return calls::sepl_call(players, crate::screens::editor_players_ffi::EE_SCREENS_SEPL_PLAYER_COUNT)
                    as i32;
            }
            EE_SCREENS_SEOB_OP_GET_NAMES => names_into(EE_SCENARIO_NAMES_USER_OBJECTS, p[0]),
            EE_SCREENS_SEOB_OP_SELECTED_UNIT_ID => return selected(i[0] as u32 as isize) as i32,
            EE_SCREENS_SEOB_OP_SELECTED_COUNT | EE_SCREENS_SEOBX_SELECTED_COUNT => return selected(-1) as i32,
            EE_SCREENS_SEOBX_WORLD_UNIT => {
                found(p[2], Ffi.world_unit(i[0] as u32 as u64));
            }
            EE_SCREENS_SEOBX_SELECT_UNIT => {
                calls::sefm_call(editor(), EE_SCREENS_SEFM_SELECT_UNIT, 0, p[1], core::ptr::null());
            }
            EE_SCREENS_SEOBX_IN_VIEW => return Ffi.view_contains(f[0], f[1]) as i32,
            EE_SCREENS_SEOBX_ADD_CONTROL => {
                direct::form_call(p[0] as Cpp, EeUiFormCall::AddControl, p[1] as isize, 0);
            }
            EE_SCREENS_SEOBX_LBUTTON_JUST => return Ffi.mouse_left_just_pressed() as i32,
            EE_SCREENS_SEOBX_RBUTTON_JUST => return Ffi.mouse_right_just_pressed() as i32,
            _ => return crate::screens::editor_seunx_direct::seobx(op, p, i, f).unwrap_or(0),
        }
    }
    0
}

// ---------------------------------------------------------------------------------------- the trigger tab

/// The trigger tab's ops (`EE_SCREENS_SETS_OP_*` from 400; editor_tscreen_ffi.rs).
pub(crate) fn sets(op: u32, _p: [usize; 3], i: &mut [i32; 4], _f: &mut [f32; 4]) -> i32 {
    match op {
        EE_SCREENS_SETS_OP_FONT_HEIGHT => font_height(crate::gamecpp::globals::get!(gU531930)) as i32,
        EE_SCREENS_SETS_OP_REDRAW => {
            redraw_all();
            0
        }
        EE_SCREENS_SETS_OP_STORING => {
            crate::gamecpp::globals::set!(gB4C3220, i[0] != 0);
            0
        }
        _ => 0,
    }
}

/// `gUIManager->RedrawAll()`.
fn redraw_all() {
    let m = ui_manager();
    direct::manager_call(m, ee_ui::managerobj::EeUiManagerCall::RedrawAll, 0, 0, 0);
}

/// A `GEFont`'s head (lle/GEFont.h): `UReferenceCounter`, then its Rust font.
#[repr(C)]
struct GeFontHead {
    counter: ee_base::record_head::UReferenceCounterHead,
    rust: *const ee_render::ge::smallobj::EeGeFont,
}

/// `font->GetHeight()`.
pub(crate) fn font_height(font: *mut c_void) -> i32 {
    if font.is_null() {
        return 0;
    }
    // SAFETY: a live GEFont (its head)
    unsafe {
        let r = (*(font as *const GeFontHead)).rust;
        ee_render::ge::smallobj::ee_ge_font_value(r, ee_render::ge::smallobj::EeGeFontValue::Height)
    }
}

/// The trigger tab's statements (`EE_SCREENS_SETSX_*`, 400..).
pub(crate) fn setsx(op: u32, p: [usize; 3], i: &mut [i32; 4], f: &mut [f32; 4]) -> i32 {
    let (c, form) = (p[0] as Cpp, p[0] as Cpp);
    let sub = EE_SCREENS_SETSX_SUB_NAMES;
    // SAFETY: (every arm) the statement's contract: live controls and objects, p2 an out word where named
    unsafe {
        match op {
            EE_SCREENS_SETSX_UP_CHECKED_NULL => {
                direct::button_call(c, EeUiButtonCall::RadioSetUpChecked, 0, 0);
            }
            EE_SCREENS_SETSX_DOWN_CHECKED_NULL => {
                direct::button_call(c, EeUiButtonCall::RadioSetDownChecked, 0, 0);
            }
            EE_SCREENS_SETSX_DOWN_UNCHECKED_NULL => {
                direct::button_call(c, EeUiButtonCall::RadioSetDownUnchecked, 0, 0);
            }
            EE_SCREENS_SETSX_UP_UNCHECKED_NULL => {
                direct::button_call(c, EeUiButtonCall::RadioSetUpUnchecked, 0, 0);
            }
            EE_SCREENS_SETSX_SCREEN_EVENT => {
                found(p[2], Ffi.screen_event_new(i[0] as u32));
            }
            EE_SCREENS_SETSX_SET_TRIGGER => {
                direct::control_call(c, EeUiControlCall::SetTrigger, i[0] as u32 as isize, p[1] as isize);
            }
            EE_SCREENS_SETSX_EVENT_RELEASE => Ffi.event_dereference(p[0]),
            EE_SCREENS_SETSX_ADD_CONTROL => {
                direct::form_call(form, EeUiFormCall::AddControl, p[1] as isize, 14);
            }
            EE_SCREENS_SETSX_NAMES_CLEAR => with_names(SETS_NAMES, |n| n.clear()),
            _ if (sub..sub + 5).contains(&op) => {
                let mut v = with_names(SETS_NAMES, core::mem::take);
                let out = core::ptr::from_mut(&mut v).cast();
                match (op - sub) as i32 {
                    EE_SCREENS_SE_TRIGGER_SCREEN_TRIGGER => {
                        crate::screens::editor_trigger_ffi::ee_screens_setr_get_names(p[1] as *const _, out)
                    }
                    EE_SCREENS_SE_TRIGGER_SCREEN_CONDITION => {
                        crate::screens::editor_subscreens_ffi::ee_screens_secd_names(p[1] as *const _, out)
                    }
                    EE_SCREENS_SE_TRIGGER_SCREEN_EFFECT => {
                        crate::screens::editor_subscreens_ffi::ee_screens_sefx_names(p[1] as *const _, out)
                    }
                    EE_SCREENS_SE_TRIGGER_SCREEN_OBJECT => {
                        crate::screens::editor_object_ffi::ee_screens_seob_get_names(p[1] as *const _, out)
                    }
                    _ => crate::screens::editor_area_ffi::ee_screens_sear_names(p[1] as *const _, out),
                }
                with_names(SETS_NAMES, |n| *n = v);
            }
            EE_SCREENS_SETSX_LIST_APPEND_NAMES => {
                let names = with_names(SETS_NAMES, |n| n.clone());
                list_append_lines(c, &names);
            }
            EE_SCREENS_SETSX_EDITOR => {
                found(p[2], direct::with_fields(c, |r| r.mForm as usize).unwrap_or(0));
            }
            EE_SCREENS_SETSX_CONTROL_BY_ID => {
                found(p[2], direct::form_call(form, EeUiFormCall::ControlById, i[0] as u32 as isize, 0) as usize);
            }
            EE_SCREENS_SETSX_SET_DISPLAY => {
                direct::control_virtual(c, EeUiOp::SetDisplayMode, i[0] as u32 as isize, 0, &mut [0.0; 4]);
            }
            EE_SCREENS_SETSX_SET_GAME_VIEW => {
                calls::sefm_call(editor(), EE_SCREENS_SEFM_SET_GAME_VIEW, 0, 0, f.as_ptr());
            }
            EE_SCREENS_SETSX_GAME_VIEW_RECT => Ffi.set_game_view(f[0], f[1], f[2], f[3]),
            EE_SCREENS_SETSX_CHECKED_EVENT => {
                // (kControlTriggerChecked)
                let e = direct::control_call(c, EeUiControlCall::TriggerEvent, 1001, 0);
                found(p[2], e as usize);
            }
            EE_SCREENS_SETSX_SET_CHECKED => {
                direct::button_call(c, EeUiButtonCall::CheckSetChecked, 1, 0);
            }
            EE_SCREENS_SETSX_CLEAR_529066 => crate::gamecpp::globals::set!(gB529066, false),
            EE_SCREENS_SETSX_CLEAR_FOLLOWING => crate::gamecpp::globals::set!(gCameraFollowing, false),
            EE_SCREENS_SETSX_CLEAR_529068 => crate::gamecpp::globals::set!(gB529068, false),
            EE_SCREENS_SETSX_MINIMAP => return !minimap().is_null() as i32,
            EE_SCREENS_SETSX_MINIMAP_REFRESH => crate::gamecpp::minimap::refresh_view(minimap()),
            EE_SCREENS_SETSX_REDRAW_ALL => redraw_all(),
            EE_SCREENS_SETSX_ALL_DIRTY => {
                let m = ui_manager();
                let current = direct::manager_call(m, ee_ui::managerobj::EeUiManagerCall::CurrentForm, 0, 0, 0);
                direct::form_call(current as Cpp, EeUiFormCall::SetAllControlsDirty, 0, 0);
            }
            EE_SCREENS_SETSX_WAS_UI_HIDDEN => {
                return (calls::sefm_get(editor(), EE_SCREENS_SEFM_WAS_UI_HIDDEN) != 0) as i32;
            }
            _ => return crate::screens::editor_shells::setsx(op, p, i, f).unwrap_or(0),
        }
    }
    0
}

/// `gUIManager`.
fn ui_manager() -> Cpp {
    crate::gamecpp::globals::get!(gUIManager)
}

/// `gMiniMap`.
fn minimap() -> *mut c_void {
    crate::gamecpp::globals::get!(gMiniMap)
}

/// A string list box's `AppendStringArray(lines)` (its kind's slot, the lines as `UWideString`s).
fn list_append_lines(c: Cpp, lines: &[Vec<u8>]) {
    let Some(list) = direct::list(c) else {
        return;
    };
    let mut v: Vec<EeUWideStringObj> = lines.iter().map(|l| EeUWideStringObj::from_bytes(l)).collect();
    // `v` holds live strings one handle apart (the list copies them)
    list.virt(ee_ui::listobj::EeUiListSlot::AppendStringArray, v.as_ptr() as isize, v.len() as isize, 0, &mut [0.0; 4]);
    for s in v.iter_mut() {
        // SAFETY: each temporary freed once (the list copied them)
        unsafe { s.free() };
    }
}

// ---------------------------------------------------------------------------------------- the effect screens

/// The trigger tab family's statements (`EE_SCREENS_SEETX_*`, 0..199).
pub(crate) fn seetx(op: u32, p: [usize; 3], i: &mut [i32; 4], f: &mut [f32; 4]) -> i32 {
    let k = i[0] as usize;
    // SAFETY: (every arm) the statement's contract: live controls and objects, p2 an out word or a buffer of i3
    // bytes where named
    unsafe {
        match op {
            EE_SCREENS_SEETX_NAMES_CLEAR => with_names(k, |n| n.clear()),
            EE_SCREENS_SEETX_NAMES_GET => names_get(k, i[1] as u32),
            EE_SCREENS_SEETX_NAMES_COUNT => return with_names(k, |n| n.len() as i32),
            EE_SCREENS_SEETX_NAMES_AT => {
                let t = with_names(k, |n| n[i[1] as usize].clone());
                return write(p[2], i[3], &t);
            }
            EE_SCREENS_SEETX_COMBO_APPEND_NAMES => {
                let names = with_names(k, |n| n.clone());
                crate::screens::editor_direct::combo_append_lines(p[0] as Cpp, &names);
            }
            EE_SCREENS_SEETX_EV_SCREEN => {
                found(p[2], Ffi.screen_event_new(i[0] as u32));
            }
            EE_SCREENS_SEETX_EV_SEE => {
                let e = crate::screens::editor_whole_ffi::ee_screens_see_new(i[0] as u32, core::ptr::null_mut());
                found(p[2], see_wrap(e));
            }
            EE_SCREENS_SEETX_EV_SLIDER_FORMAT => {
                use crate::screens::editor_events::EE_SCREENS_SEE_SLIDER_CHANGE;
                let e = crate::screens::editor_whole_ffi::ee_screens_see_new_slider(
                    EE_SCREENS_SEE_SLIDER_CHANGE,
                    p[0] as *mut c_void,
                    p[1] as *const core::ffi::c_char,
                    f[0],
                    f[1],
                );
                found(p[2], see_wrap(e));
            }
            EE_SCREENS_SEETX_EV_USE_OBJECT_AREA => {
                let area = (i[0] as u32 as u64 | (i[1] as u32 as u64) << 32) as usize;
                let e = crate::screens::editor_whole_ffi::ee_screens_see_new_object_area(
                    p[0] as *mut c_void,
                    p[1] as *mut c_void,
                    area as *mut c_void,
                );
                found(p[2], see_wrap(e));
            }
            EE_SCREENS_SEETX_EV_OBJECTS => {
                let e = crate::screens::editor_whole_ffi::ee_screens_see_new_objects(
                    i[0] as u32,
                    p[1] as *mut c_void,
                    p[0] as *mut c_void,
                    core::ptr::null_mut(),
                );
                found(p[2], see_wrap(e));
            }
            EE_SCREENS_SEETX_TRIGGER_CALL => {
                calls::sets_call(trigger_tab(), i[0] as u32, 0);
            }
            EE_SCREENS_SEETX_TRIGGER_BOX => {
                found(p[2], trigger_box(i[0] != 0));
            }
            EE_SCREENS_SEETX_SHELL_OP => {
                return crate::screens::shells_ffi::ee_screens_shell_op_at(
                    p[0] as *mut c_void,
                    i[0] as u32,
                    i[1] as u32 as i64,
                    0,
                    core::ptr::null_mut(),
                ) as i32;
            }
            EE_SCREENS_SEETX_ALIGN_NOTE => seet_alignment_note(p[0], i[0] as u32),
            EE_SCREENS_SEETX_CALAMITY => {
                let mgr = crate::gamecpp::calamity_objects::calamity_manager() as *mut c_void;
                found(p[2], crate::gamecpp::calamity_objects::ee_gamecpp_calamity_class_of(mgr, i[0] as u32) as usize);
            }
            _ => return seetx_set(op, p, i, f).unwrap_or(0),
        }
    }
    0
}

/// `SeetFont`: gU531938 for the record's 538 font, else gU531934.
fn seet_font(font: i32) -> *mut c_void {
    use crate::screens::editor_players::EE_SCREENS_SEPL_FONT_538;
    if font as u32 == EE_SCREENS_SEPL_FONT_538 {
        crate::gamecpp::globals::get!(gU531938)
    } else {
        crate::gamecpp::globals::get!(gU531934)
    }
}

/// The trigger tab family's statements on a label, a check box, a radio button, a text or a list p0 (were
/// `ee_screenscpp_seetx` cases): None for the C++ host's.
fn seetx_set(op: u32, p: [usize; 3], i: &mut [i32; 4], f: &mut [f32; 4]) -> Option<i32> {
    use crate::screens::editor_sefmx_direct::{ge_text, text_fg};
    let c = p[0] as Cpp;
    // the label of the check box or radio button p0 (`GetTextLabel()`), its text
    let label_text = || {
        let l = direct::button_call(c, EeUiButtonCall::TextLabel, 0, 0).unwrap_or(0) as Cpp;
        direct::label_call(l, ee_ui::labelobj::EeUiLabelCall::Text, 0, 0).unwrap_or(0) as usize
    };
    // SAFETY: (every arm) the statement's contract: live controls and texts, p2 an out word, p1 a text of i0 bytes
    unsafe {
        match op {
            EE_SCREENS_SEETX_ALIGN => {
                direct::label_call(c, ee_ui::labelobj::EeUiLabelCall::SetAlignment, i[0] as u32 as isize, 0);
            }
            EE_SCREENS_SEETX_RADIO_TEXT => {
                button_text(c, EeUiButtonCall::RadioSetText, &bytes(p[1], i[0]), seet_font(i[1]));
            }
            EE_SCREENS_SEETX_CHECK_TEXT => {
                button_text(c, EeUiButtonCall::CheckSetText, &bytes(p[1], i[0]), seet_font(i[1]));
            }
            EE_SCREENS_SEETX_CHECK_GETEXT | EE_SCREENS_SEETX_RADIO_GETEXT => {
                found(p[2], label_text());
            }
            EE_SCREENS_SEETX_CLASS_COUNT => {
                let t = ee_sim::world::view::WorldRead::begin();
                return Some(ee_sim::world::view::ClassView::count(&t) as u32 as i32);
            }
            EE_SCREENS_SEETX_YELLOW => text_fg(p[0], [254.0 / 255.0, 247.0 / 255.0, 32.0 / 255.0]),
            EE_SCREENS_SEETX_TRANSPARENT => ee_render::ge::smallobj::ee_ge_text_set_transparent(ge_text(p[0]), true),
            EE_SCREENS_SEETX_LIST_BG_OPACITY => direct::control_set_bg(c, false, [f[0], 0.0, 0.0, 0.0]),
            EE_SCREENS_SEETX_LIST_SCROLL_OPACITY => {
                if let Some(l) = direct::list(c) {
                    let mut v = [f[0], 0.0, 0.0, 0.0];
                    let call = ee_ui::listobj::EeUiListCall::SetScrollBarBgOpacity;
                    ee_ui::listobj::ee_ui_list_call(&l, call, 0, 0, v.as_mut_ptr());
                }
            }
            _ => {
                return crate::screens::editor_sorted::seetx(op, i)
                    .or_else(|| crate::screens::editor_more_direct::seetx(op, p, i, f))
            }
        }
    }
    Some(0)
}

/// The editor's trigger name (false) or description (true) box (`GetTriggerBox`).
fn trigger_box(text: bool) -> usize {
    use crate::screens::editor_tscreen_ffi::*;
    let which = if text { EE_SCREENS_SETS_TEXT_EDIT } else { EE_SCREENS_SETS_NAME_EDIT };
    // SAFETY: the live trigger tab (or NULL)
    unsafe { ee_screens_sets_control(trigger_tab() as *const EeScreensSeTriggerTab, which, 0) as usize }
}

/// The effect (`condition` false) or condition screen's ops left to the host (`EE_SCREENS_SEET_OP_*`).
pub(crate) fn seet(condition: bool, op: u32, p: [usize; 3], i: &mut [i32; 4], f: &mut [f32; 4]) -> i32 {
    // SAFETY: (every arm) the op's contract: p1 a live name list, p2 a buffer of i1 bytes where named
    unsafe {
        match op {
            EE_SCREENS_SEET_OP_GET_NAMES => {
                let which = if condition { EE_SCENARIO_NAMES_USER_CONDITIONS } else { EE_SCENARIO_NAMES_USER_EFFECTS };
                names_into(which, p[1]);
                0
            }
            EE_SCREENS_SEET_OP_NAME => {
                let t = with_names(0, |n| n[i[2] as usize].clone());
                write(p[2], i[1], &t)
            }
            EE_SCREENS_SEET_OP_SET_NAME_BOX => {
                crate::screens::editor_direct::edit_set_text(trigger_box(false) as Cpp, &bytes(p[2], i[2]));
                0
            }
            EE_SCREENS_SEET_OP_SET_TEXT_BOX => {
                crate::screens::editor_direct::edit_set_text(trigger_box(true) as Cpp, &bytes(p[2], i[2]));
                0
            }
            EE_SCREENS_SEET_OP_NAME_BOX => {
                write(p[2], i[1], &crate::screens::editor_direct::edit_line(trigger_box(false) as Cpp))
            }
            EE_SCREENS_SEET_OP_EVENT_RELEASE => {
                Ffi.event_dereference(p[1]);
                0
            }
            EE_SCREENS_SEET_OP_PLAYER_COUNT => {
                let players = tab(EE_SCREENS_SE_EDITOR_TAB_PLAYERS);
                calls::sepl_call(players, crate::screens::editor_players_ffi::EE_SCREENS_SEPL_PLAYER_COUNT) as i32
            }
            EE_SCREENS_SEET_OP_CALAMITY_COUNT => {
                crate::gamecpp::calamity_objects::mgr(crate::gamecpp::calamity_objects::calamity_manager())
                    .mCalamityClasses
                    .len() as i32
            }
            _ => seet_op(condition, op, p, i)
                .or_else(|| crate::screens::editor_more_direct::seet(condition, op, p, i, f))
                .unwrap_or(0),
        }
    }
}

/// `EEUIShell::Op(control, op, a)`.
fn shell_op(control: Cpp, op: u32, a: i64) -> i64 {
    // SAFETY: no floats
    unsafe { crate::screens::shells_ffi::ee_screens_shell_op_at(control, op, a, 0, core::ptr::null_mut()) }
}

/// The effect (`condition` false) or condition screen's shared ops on its controls p0 by array i0 and index i1 (were
/// `SeetOp` cases): None for the C++ host's.
fn seet_op(condition: bool, op: u32, p: [usize; 3], i: &[i32; 4]) -> Option<i32> {
    use crate::screens::shells::*;
    // SAFETY: the screen's live record p0 (or NULL)
    let at = |a: u32, k: i32| unsafe {
        crate::screens::editor_direct::ee_screens_seet_slot(p[0] as *mut c_void, condition, a, k as u32) as Cpp
    };
    let k = i[1];
    match op {
        EE_SCREENS_SEET_OP_EVENT_PUSH => {
            if let Some(e) = see_of(p[1] as *mut c_void) {
                crate::screens::editor_whole_ffi::ee_screens_see_push_control(&e, at(i[0] as u32, k));
            }
        }
        EE_SCREENS_SEET_OP_CHECK => crate::screens::editor_sefmx_direct::radio_check(at(EE_SCREENS_SEET_A_RADIO, k)),
        EE_SCREENS_SEET_OP_PLAYER => {
            return Some(shell_op(at(EE_SCREENS_SEET_A_PLAYER, k), EE_SCREENS_SKOP_SELECTED_PLAYER, 0) as i32);
        }
        EE_SCREENS_SEET_OP_SET_PLAYER => {
            shell_op(at(EE_SCREENS_SEET_A_PLAYER, k), EE_SCREENS_SKOP_SET_SELECTED_PLAYER, i[2] as u32 as i64);
        }
        EE_SCREENS_SEET_OP_PLAYER_FLAGS => {
            shell_op(at(EE_SCREENS_SEET_A_PLAYER, k), EE_SCREENS_SKOP_SET_FLAGS, i[2] as i64);
        }
        EE_SCREENS_SEET_OP_SCEN_MODE => {
            shell_op(at(EE_SCREENS_SEET_A_SCEN, k), EE_SCREENS_SKOP_SET_MODE, i[2] as i64);
        }
        EE_SCREENS_SEET_OP_SET_PLAYER_COUNT => {
            shell_op(at(EE_SCREENS_SEET_A_PLAYER, k), EE_SCREENS_SKOP_SET_PLAYER_COUNT, i[2] as u32 as i64);
        }
        EE_SCREENS_SEET_OP_FORM_DISPLAY => {
            // the text control's form's control i2 shown as i3 (`SetDisplayMode`)
            let form = direct::with_fields(at(EE_SCREENS_SEET_A_TEXT, 0), |r| r.mForm as usize).unwrap_or(0) as Cpp;
            let c = direct::form_call(form, EeUiFormCall::ControlById, i[2] as u32 as isize, 0) as Cpp;
            direct::control_call(c, EeUiControlCall::SetDisplayMode, i[3] as u32 as isize, 0);
        }
        _ => return None,
    }
    Some(0)
}
