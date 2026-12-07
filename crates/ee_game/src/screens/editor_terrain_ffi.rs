//! `extern "C"` for the scenario editor's terrain tab whole in Rust (`editor_terrain.rs`): the object `EEUIFSETerrain`
//! holds, made, called and freed by it, the paint radios' `Check` and the paint area's `CreatePaintAction`. The
//! shared control ops (below 100) are `ee_screenscpp_sepl` (`Scenario Editor/EESERBUnitTypes.cpp`), a control by id
//! the map tab's `ee_screenscpp_semp` (500..), the mouse and the highlight the elevation tab's `ee_screenscpp_seel`
//! (900..), the tab's own ops (1000..) and its statements `ee_screenscpp_setnx` (`Scenario Editor/EEUIFSETerrain.cpp`).
#![allow(clippy::unnecessary_cast)] // c_long is 32 bits on Windows, 64 on LP64

use core::ffi::c_void;

use crate::screens::editor_players::SeplHost;
use crate::screens::editor_terrain::{
    paint_type_check, TerrainTab, EE_SCREENS_SETN_COLOR_CHANGE, EE_SCREENS_SETN_ENTER, EE_SCREENS_SETN_LEAVE,
    EE_SCREENS_SETN_MOUSE_MOVE, EE_SCREENS_SETN_TYPE_CHANGE, EE_SCREENS_SETN_UPDATE,
};

struct Host;

impl SeplHost for Host {
    fn op(&mut self, op: u32, p: [usize; 3], i: &mut [i32; 4], f: &mut [f32; 4]) -> i32 {
        let p = p.map(|x| x as *mut c_void);
        let (p, i, f) = (p.as_ptr(), i.as_mut_ptr(), f.as_mut_ptr());
        unsafe {
            match op {
                // a terrain type's `mID` (its record at its address)
                crate::screens::editor_terrain::EE_SCREENS_SETN_OP_COLOR_TYPE => {
                    crate::gamecpp::records::terrain_type(*p as usize).mID as i32
                }
                1000.. => {
                    // the statement sequences composed in Rust (editor_setnx.rs) over the C++'s single statements
                    let mut x = statement;
                    let q = [*p as usize, *p.add(1) as usize, *p.add(2) as usize];
                    crate::screens::editor_setnx::compose(
                        &mut x,
                        op,
                        q,
                        &mut *(i as *mut [i32; 4]),
                        &mut *(f as *mut [f32; 4]),
                    )
                    .unwrap_or_else(|| {
                        let (i, f) = (&mut *(i as *mut [i32; 4]), &mut *(f as *mut [f32; 4]));
                        crate::screens::editor_sefmx_direct::setnx(op, q, i, f).unwrap_or(0)
                    })
                }
                900.. => crate::screens::editor_tabsx::seel_host(op, p, i, f),
                500.. => crate::screens::editor_direct::semp(op, p, i, f),
                _ => crate::screens::editor_world::host(
                    op,
                    &mut *(i as *mut [i32; 4]),
                    &mut *(f as *mut [f32; 4]),
                    |i, f| crate::screens::editor_direct::sepl(op, p, i, f),
                ),
            }
        }
    }
}

/// The terrain list boxes' members (`EE_SCREENS_SETLB_*`: the colour list's `CopyData`, `DrawPolygons`; the type
/// list's `CopyData`, `DrawPolygons`, `DrawTextA`) composed in Rust (editor_setnx.rs) over `ee_screenscpp_setnx`.
///
/// # Safety
/// `list` is the live list box of the member's class (its `this`).
pub unsafe fn ee_screens_setlb_call(which: u32, list: *mut c_void) -> i32 {
    crate::screens::editor_setnx::compose_list(&mut statement, which, list as usize)
}

/// One statement of `editor_setnx.rs`: Rust's own (the bitmaps') or the C++'s (`ee_screenscpp_setnx`).
fn statement(op: u32, q: [usize; 3], i: &mut [i32; 4], f: &mut [f32; 4]) -> i32 {
    // SAFETY: the statements take the objects and the handles the composition passes
    unsafe {
        if let Some(r) = crate::screens::editor_setnx::ge_op(op, q, i) {
            return r;
        }
        if let Some(r) = crate::screens::editor_shells::setnx(op, q, i, f) {
            return r;
        }
        if let Some(r) = crate::screens::editor_sefmx_direct::setnx(op, q, i, f) {
            return r;
        }
        // a terrain's record (p1 the terrain)
        use crate::screens::editor_setnx::{
            EE_SCREENS_SETNX_C_BASE_COPY, EE_SCREENS_SETNX_C_BASE_DRAW, EE_SCREENS_SETNX_T_AMBIENTS,
            EE_SCREENS_SETNX_T_BASE_COPY, EE_SCREENS_SETNX_T_BASE_DRAW, EE_SCREENS_SETNX_T_COLOR_TYPE,
            EE_SCREENS_SETNX_T_ID,
        };
        use ee_ui::listobj::EeUiListCall as L;
        // the list boxes' base members (p1 the list): the Rust list's
        let base = |call: L| ee_ui::direct::list_call(q[1] as *mut c_void, call, 0, 0).unwrap_or(0) as i32;
        match op {
            EE_SCREENS_SETNX_C_BASE_COPY | EE_SCREENS_SETNX_T_BASE_COPY => return base(L::CopyData),
            EE_SCREENS_SETNX_C_BASE_DRAW | EE_SCREENS_SETNX_T_BASE_DRAW => return base(L::DrawPolygons),
            EE_SCREENS_SETNX_T_ID => return crate::gamecpp::records::terrain(q[1]).mID as i32,
            crate::screens::editor_setnx::EE_SCREENS_SETNX_CLASS_EXISTS => {
                return (crate::gamecpp::records::uc_at(i[0] as usize) != 0) as i32
            }
            EE_SCREENS_SETNX_T_COLOR_TYPE => return crate::gamecpp::records::terrain(q[1]).mColorType as i32,
            EE_SCREENS_SETNX_T_AMBIENTS => return crate::gamecpp::records::terrain(q[1]).mIsAmbientsOnly as i32,
            _ => {}
        }
        0
    }
}

/// `EESETerrainNameLess` (std::sort's order of the editor's terrains): string `first` before string `second`.
pub fn ee_screens_setnx_terrain_less(first: i32, second: i32) -> bool {
    crate::screens::editor_setnx::terrain_less(&mut statement, first, second)
}

use std::sync::Arc;

/// `EEUIFSETerrain`'s constructor: every control made on `form` from the control index `*index` (advanced), the
/// lists' events over the C++ `tab`, the paint area over the form's edge `scroll` and `brushes`. Freed by
/// `ee_screens_setn_free`.
///
/// # Safety
/// `index` points at the form's next control index.
pub unsafe fn ee_screens_setn_new(
    tab: *mut c_void,
    form: *mut c_void,
    scroll: *mut c_void,
    brushes: *mut c_void,
    index: *mut u32,
) -> Arc<TerrainTab> {
    let mut next = unsafe { *index };
    let t = TerrainTab::new(&mut Host, tab as usize, form as usize, scroll as usize, brushes as usize, &mut next);
    unsafe { *index = next };
    Arc::new(t)
}

/// The destructor: every control deleted (the original's order), the previews released, the object freed.
pub fn ee_screens_setn_free(tab: &TerrainTab) {
    tab.destroy(&mut Host);
}

/// A member (`EE_SCREENS_SETN_UPDATE`, `_MOUSE_MOVE` at (`x`, `y`), `_ENTER`, `_LEAVE`) or a list's event
/// (`_TYPE_CHANGE`, `_COLOR_CHANGE` of the list `list`).
pub fn ee_screens_setn_call(tab: &TerrainTab, what: u32, list: *mut c_void, x: f32, y: f32) {
    match what {
        EE_SCREENS_SETN_UPDATE => tab.update(&mut Host),
        EE_SCREENS_SETN_MOUSE_MOVE => tab.mouse_move(&mut Host, [x, y]),
        EE_SCREENS_SETN_ENTER => tab.enter(&mut Host),
        EE_SCREENS_SETN_LEAVE => tab.leave(&mut Host),
        EE_SCREENS_SETN_TYPE_CHANGE => tab.type_change(&mut Host, list as usize),
        EE_SCREENS_SETN_COLOR_CHANGE => tab.colour_change(&mut Host, list as usize),
        _ => {}
    }
}

/// The paint area `paint`'s `CreatePaintAction` -> the new `EESEAPaint` (NULL: none).
pub fn ee_screens_setn_paint(tab: &TerrainTab, paint: *mut c_void) -> *mut c_void {
    tab.create_paint_action(&mut Host, paint as usize) as *mut c_void
}

/// A paint type radio's `Check` on `form` (after the base's): its id's controls shown or hidden.
pub fn ee_screens_setn_check(form: *mut c_void, id: u32) {
    paint_type_check(&mut Host, form as usize, id);
}

/// The gate's reads (`EE_SCREENS_SETN_GET_*`, `k` an index).
pub fn ee_screens_setn_get(tab: &TerrainTab, what: u32, k: u32) -> i32 {
    tab.get(what, k)
}

/// `EEUIFSEBrushGroup`'s constructor's controls on `form` at (`x`, `y`) from the control index `*index` (advanced),
/// the radios over the C++ `group`: the title into `out[0]`, the tiny .. huge radios into `out[1..6]`.
///
/// # Safety
/// `index` points at the form's next control index, `out` at six handles.
pub unsafe fn ee_screens_sebr_build(
    group: *mut c_void,
    form: *mut c_void,
    x: f32,
    y: f32,
    index: *mut u32,
    out: *mut usize,
) {
    let mut next = unsafe { *index };
    let c = crate::screens::editor_brush::build(&mut Host, group as usize, form as usize, [x, y], &mut next);
    unsafe {
        *index = next;
        core::ptr::copy_nonoverlapping(c.as_ptr(), out, c.len());
    }
}
