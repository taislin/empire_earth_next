//! Trigger editor operations over the shared form, scenario name lists and world.
#![allow(clippy::unnecessary_cast)] // c_long and c_ulong are 32 bits on Windows, 64 on LP64

use core::cell::RefCell;
use core::ffi::c_void;

use ee_base::math::types::{Ge2DPoint, Ge3DLine, Ge3DPoint};
use ee_sim::scenario::entry::{ee_scenario_en_list_names, EeScenarioNames};

use crate::screens::editor_area::*;
use crate::screens::editor_calls as calls;
use crate::screens::editor_effects::*;
use crate::screens::editor_form::*;
use crate::screens::editor_ids::*;
use crate::screens::editor_object::*;
use crate::screens::editor_trigx::*;
use crate::screens::game_cpp::{Cpp as _, Ffi};

/// cbindgen:ignore
mod sys {}

thread_local! {
    /// Names read by the active effect selector.
    static NAMES: RefCell<EeScenarioNames> = const { RefCell::new(Vec::new()) };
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

/// Keep the selected type's names for the following text reads.
fn names_get(which: u32) -> i32 {
    let mut names = Vec::new();
    let m = crate::screens::editor_trigx_ffi::scenario_manager();
    ee_scenario_en_list_names(m, which, &mut names);
    let count = names.len() as i32;
    NAMES.set(names);
    count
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

/// The editor's tab group `group`'s tab (`GetTab`).
fn tab(group: i32) -> usize {
    calls::segr_tab(super::editor_form_ffi::active_handle(EE_SCREENS_SEFM_GROUP + group as u32))
}

/// The editor's trigger tab (`GetTriggerTab`).
fn trigger_tab() -> usize {
    tab(EE_SCREENS_SE_EDITOR_TAB_TRIGGERS)
}

// ---------------------------------------------------------------------------------------- the trigger screen

/// Resolve the tab when jumping to a condition or effect from a row.
pub(crate) fn setrx(op: u32, p: [usize; 3], _i: &mut [i32; 4], _f: &mut [f32; 4]) -> i32 {
    if op == EE_SCREENS_SETRX_TRIGGER_TAB {
        // SAFETY: The jump statement supplies a live result word.
        unsafe { found(p[2], trigger_tab()) };
    }
    0
}

// ---------------------------------------------------------------------------------------- the area screen

/// The area screen's statements (`EE_SCREENS_SEAR_OP_*` from 600, `EE_SCREENS_SEARX_*` from 500).
pub(crate) fn searx(op: u32, p: [usize; 3], i: &mut [i32; 4], f: &mut [f32; 4]) -> i32 {
    // SAFETY: tile queries and edge scrolling use the live editor and world.
    unsafe {
        match op {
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
            EE_SCREENS_SEARX_SET_EDGES => {
                let scroll = super::editor_form_ffi::active_handle(EE_SCREENS_SEFM_EDGE_SCROLL);
                crate::screens::ui15a_direct::ga_set_edges(scroll, f[0], f[1], f[2], f[3]);
            }
            _ => {}
        }
    }
    0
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
    match op {
        EE_SCREENS_SEOB_OP_CLEAR_SELECTION => {
            calls::sefm_call(EE_SCREENS_SEFM_CLEAR_SELECTION, 0, 0, None);
        }
        EE_SCREENS_SEOB_OP_PLAYER_COUNT => {
            let players = tab(EE_SCREENS_SE_EDITOR_TAB_PLAYERS);
            return calls::with_players(players, |tab, _| tab.player_count()) as i32;
        }
        EE_SCREENS_SEOB_OP_SELECTED_UNIT_ID => return super::editor_form_ffi::selected_unit_id(i[0] as u32) as i32,
        EE_SCREENS_SEOB_OP_SELECTED_COUNT => return calls::sefm_selected_count() as i32,
        _ => return crate::screens::editor_seunx_direct::seobx(op, p, i, f).unwrap_or(0),
    }
    0
}

// ---------------------------------------------------------------------------------------- the trigger tab

/// `gUIManager->RedrawAll()`.
pub(crate) fn redraw_all() {
    crate::frame::request_redraw();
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
pub(crate) fn setsx(op: u32, f: &[f32; 4]) -> i32 {
    match op {
        EE_SCREENS_SETSX_SET_GAME_VIEW => {
            calls::sefm_call(EE_SCREENS_SEFM_SET_GAME_VIEW, 0, 0, Some(f));
        }
        EE_SCREENS_SETSX_GAME_VIEW_RECT => Ffi.set_game_view(f[0], f[1], f[2], f[3]),
        EE_SCREENS_SETSX_CLEAR_529066 => crate::gamecpp::globals::set!(gB529066, false),
        EE_SCREENS_SETSX_CLEAR_FOLLOWING => crate::gamecpp::globals::set!(gCameraFollowing, false),
        EE_SCREENS_SETSX_CLEAR_529068 => crate::gamecpp::globals::set!(gB529068, false),
        EE_SCREENS_SETSX_MINIMAP => return !minimap().is_null() as i32,
        EE_SCREENS_SETSX_MINIMAP_REFRESH => crate::gamecpp::minimap::refresh_view(minimap()),
        EE_SCREENS_SETSX_REDRAW_ALL => redraw_all(),
        _ => {}
    }
    0
}

/// `gMiniMap`.
fn minimap() -> *mut c_void {
    crate::gamecpp::globals::get!(gMiniMap)
}

// ---------------------------------------------------------------------------------------- the effect screens

/// The trigger tab family's statements (`EE_SCREENS_SEETX_*`, 0..199).
pub(crate) fn seetx(op: u32, p: [usize; 3], i: &mut [i32; 4], f: &mut [f32; 4]) -> i32 {
    // SAFETY: (every arm) the statement's contract: live controls and objects, p2 an out word or a buffer of i3
    // bytes where named
    unsafe {
        match op {
            EE_SCREENS_SEETX_NAMES_GET => return names_get(i[0] as u32),
            EE_SCREENS_SEETX_TRIGGER_CALL => {
                calls::sets_call(trigger_tab(), i[0] as u32, 0);
            }
            EE_SCREENS_SEETX_CALAMITY => {
                let mgr = crate::gamecpp::calamity_objects::calamity_manager() as *mut c_void;
                found(p[2], crate::gamecpp::calamity_objects::ee_gamecpp_calamity_class_of(mgr, i[0] as u32) as usize);
            }
            _ => return seetx_set(op, p, i, f).unwrap_or(0),
        }
    }
    0
}

/// Object type counts and shared effect resources.
fn seetx_set(op: u32, p: [usize; 3], i: &mut [i32; 4], f: &mut [f32; 4]) -> Option<i32> {
    if op == EE_SCREENS_SEETX_CLASS_COUNT {
        let t = ee_sim::world::view::WorldRead::begin();
        return Some(ee_sim::world::view::ClassView::count(&t) as u32 as i32);
    }
    crate::screens::editor_sorted::seetx(op, i).or_else(|| crate::screens::editor_more_direct::seetx(op, p, i, f))
}

/// Remaining shared effect and condition operations.
pub(crate) fn seet(op: u32, p: [usize; 3], i: &mut [i32; 4]) -> i32 {
    // SAFETY: (every arm) the op's contract: p2 a buffer of i1 bytes where named
    unsafe {
        match op {
            EE_SCREENS_SEET_OP_NAME => {
                let t = NAMES.with_borrow(|n| n[i[2] as usize].clone());
                write(p[2], i[1], &t)
            }
            EE_SCREENS_SEET_OP_SET_NAME_BOX | EE_SCREENS_SEET_OP_SET_TEXT_BOX => {
                crate::screens::editor_form_ffi::set_trigger_text(
                    op == EE_SCREENS_SEET_OP_SET_TEXT_BOX,
                    &bytes(p[2], i[2]),
                );
                0
            }
            EE_SCREENS_SEET_OP_NAME_BOX => {
                write(p[2], i[1], &crate::screens::editor_form_ffi::editor_snapshot().trigger_draft.name)
            }
            EE_SCREENS_SEET_OP_PLAYER_COUNT => {
                let players = tab(EE_SCREENS_SE_EDITOR_TAB_PLAYERS);
                calls::with_players(players, |tab, _| tab.player_count()) as i32
            }
            EE_SCREENS_SEET_OP_CALAMITY_COUNT => {
                crate::gamecpp::calamity_objects::mgr(crate::gamecpp::calamity_objects::calamity_manager())
                    .mCalamityClasses
                    .len() as i32
            }
            _ => crate::screens::editor_more_direct::seet(op, i).unwrap_or(0),
        }
    }
}
