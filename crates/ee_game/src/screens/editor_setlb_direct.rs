//! The terrain tab's list boxes' statements answered in Rust (were `ee_screenscpp_setnx` cases; UI round 14): the
//! lists' own calls on their Rust list (`ee_ui::listobj`), the lines' members in place (a type line's texture, a
//! colour line's colours), the type list's two texts, bitmap and frame flag (once `EESEUITerrainTypeLB`'s members:
//! Rust-owned, by the list), the rhombus and the line drawn over them.
#![allow(clippy::unnecessary_cast)] // c_long and c_ulong are 32 bits on Windows, 64 on LP64

use core::ffi::c_void;
use std::collections::HashMap;
use std::sync::Mutex;

use ee_base::math::types::{Ge2DPoint, GeRectangle};
use ee_base::ustring::EeUWideStringObj;
use ee_render::ge::cppobj;
use ee_render::ge::prim::{EeGePrim, EeGePrimKind};
use ee_ui::direct::{self, Cpp};
use ee_ui::listobj::{EeUiListCall as L, EeUiListSlot};

use crate::gamecpp::globals::get;
use crate::screens::editor_setnx::*;
use crate::screens::editor_terrain::*;
use crate::screens::obj_direct;

/// One line of the terrain type list (`EESEUITTData`, ee/EEUIFSETerrain.h: the layout asserted there).
#[repr(C)]
pub struct EeScreensSeTerrainLine {
    /// The terrain's name (a `UWideString`).
    pub name: EeUWideStringObj,
    /// Its preview texture (a counted `GETexture*`, or NULL).
    pub texture: usize,
    /// The colour list's line for this terrain.
    pub color_set: i32,
}

/// A colour list's line: a `std::vector<GEColor>` (three pointers on both standard libraries; asserted in
/// ee/EEUIFSETerrain.h).
#[repr(C)]
struct ColorLine {
    first: *const [f32; 3],
    last: *const [f32; 3],
    end: *const [f32; 3],
}

/// The type list's own parts (once `EESEUITerrainTypeLB::mText`, `mCopyText`, `mBitmap`, `mIsSelectionFramed`)
/// plus the live `(name, category)` metadata populated for this list instance.
struct TypeParts {
    text: usize,
    copy_text: usize,
    bitmap: usize,
    framed: bool,
    entries: Vec<(String, String)>,
}

static TYPE_PARTS: Mutex<Option<HashMap<usize, TypeParts>>> = Mutex::new(None);

fn read_parts<R>(list: usize, get: impl FnOnce(&TypeParts) -> R) -> R {
    let g = TYPE_PARTS.lock().unwrap_or_else(|e| e.into_inner());
    get(g.as_ref().and_then(|m| m.get(&list)).expect("a terrain type list"))
}

fn with_parts(list: usize, set: impl FnOnce(&mut TypeParts)) {
    let mut g = TYPE_PARTS.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(p) = g.as_mut().and_then(|m| m.get_mut(&list)) {
        set(p);
    }
}

/// The type list `list` made (`EESEUITerrainTypeLB`'s constructor's own members): two texts in the font 0x531934, a
/// bitmap, no frame, and its live `(name, category)` entries.
pub(crate) fn type_list_made(list: usize, entries: Vec<(String, String)>) {
    let font = get!(gU531934);
    // SAFETY: the game's font (or NULL)
    let (text, copy_text) =
        unsafe { (cppobj::made::ee_ge_text_make(font) as usize, cppobj::made::ee_ge_text_make(font) as usize) };
    let p = TypeParts { text, copy_text, bitmap: cppobj::made::ee_ge_bitmap_make() as usize, framed: false, entries };
    TYPE_PARTS.lock().unwrap_or_else(|e| e.into_inner()).get_or_insert_with(HashMap::new).insert(list, p);
}

fn list(control: usize) -> Option<ee_ui::listobj::ListRef> {
    direct::list(control as Cpp)
}

fn call(control: usize, call: L, a: isize, f: &mut [f32; 4]) -> isize {
    let Some(o) = list(control) else {
        return 0;
    };
    // SAFETY: a live list box
    unsafe { ee_ui::listobj::ee_ui_list_call(&o, call, a, 0, f.as_mut_ptr()) }
}

/// Which backing buffer of a list box to read: live data (`0`) or draw-thread copy (`1`).
#[derive(Clone, Copy)]
enum ListBuf {
    Data = 0,
    Copy = 1,
}

/// Line `index` of the list's data or copy buffer.
fn line<T>(control: usize, buf: ListBuf, index: i32) -> *mut T {
    list(control).map_or(core::ptr::null_mut(), |l| {
        ee_ui::listobj::ee_ui_list_line(&l, buf as u32, index as u32 as usize) as *mut T
    })
}

fn lines(control: usize, buf: ListBuf) -> i32 {
    list(control).map_or(0, |l| ee_ui::listobj::ee_ui_list_lines(&l, buf as u32) as i32)
}

fn colors<'a>(control: usize, buf: ListBuf, index: i32) -> &'a [[f32; 3]] {
    // SAFETY: a live line of the colour list (a vector of colours)
    unsafe {
        let v = &*line::<ColorLine>(control, buf, index);
        if v.first.is_null() {
            &[]
        } else {
            core::slice::from_raw_parts(v.first, v.last.offset_from(v.first) as usize)
        }
    }
}

/// `ChangeSelectionIndex(index, false, true)`: the kind's override, else the base's.
fn select(control: usize, index: i32) {
    if let Some(l) = list(control) {
        // SAFETY: a live list box
        unsafe {
            ee_ui::listobj::ee_ui_list_virtual(
                &l,
                EeUiListSlot::ChangeSelectionIndex,
                index as u32 as u32 as isize,
                2,
                0,
                core::ptr::null_mut(),
            );
        }
    }
}

/// `GetCurrentSelection(*out)`.
fn selection(control: usize, out: usize) -> i32 {
    let Some(l) = list(control) else {
        // SAFETY: `out` the statement's `unsigned long`
        unsafe { *(out as *mut u32) = 0 };
        return 0xd;
    };
    // SAFETY: a live list box; `out` the statement's `unsigned long`
    unsafe { ee_ui::listobj::ee_ui_list_current_selection(&l, out as *mut u32) as i32 }
}

/// A `GERhombus*`'s or `GELine*`'s primitive (its one word).
fn prim(object: usize) -> *mut EeGePrim {
    // SAFETY: a live rhombus or line
    unsafe { *(object as *const *mut EeGePrim) }
}

fn prim_free(object: usize) {
    // SAFETY: a rhombus or line made here, not used again
    unsafe { ee_render::ge::prim::ee_ge_prim_destroy(*Box::from_raw(object as *mut *mut EeGePrim)) };
}

fn text(t: usize) -> *mut ee_render::ge::smallobj::EeGeText {
    crate::screens::editor_sefmx_direct::ge_text(t)
}

fn dx7(control: usize) -> *mut ee_render::dx7::rastobj::EeDx7Rasterizer {
    crate::rts::ge_direct::dx7r(obj_direct::sh_rasterizer(control))
}

fn screen(control: usize) -> u32 {
    obj_direct::sh_screen_index(control) as u32
}

/// The statements answered here (p0 the control or the made object's out slot, p1 the list, the object or a control,
/// p2 a second one); None for the C++ host's.
pub(crate) fn answer(op: u32, p: [usize; 3], i: &mut [i32; 4], f: &mut [f32; 4]) -> Option<i32> {
    use ee_render::ge::prim::{ee_ge_prim_place, ee_ge_prim_rectangle, ee_ge_prim_set_opacities, ee_ge_prim_set_xy};
    use ee_render::ge::smallobj as t;
    // SAFETY: p0 the statement's out slot where named
    let slot = |v: usize| unsafe { *(p[0] as *mut usize) = v };
    // SAFETY: p2 the statement's rectangle where named
    let rect_out = |r: *const GeRectangle| unsafe { *(p[2] as *mut GeRectangle) = *r };
    let o = p[1];
    let z = &mut [0.0f32; 4];
    let clear = |rhombus: isize| {
        // SAFETY: the list's live selection rhombus
        unsafe { ee_ge_prim_set_opacities(prim(rhombus as usize), 4, 0.0, 0.0, 0.0, 0.0) }
    };
    match op {
        // ---- the host's ops (p0 the list)
        EE_SCREENS_SETN_OP_LINE_TEXTURE => {
            // SAFETY: the type list's line
            return Some(unsafe { (*line::<EeScreensSeTerrainLine>(p[0], ListBuf::Data, i[0])).texture != 0 } as i32);
        }
        EE_SCREENS_SETN_OP_COLOR_SELECT => select(p[0], i[0]),
        EE_SCREENS_SETN_OP_COLOR_COUNT => return Some(colors(p[0], ListBuf::Data, i[0]).len() as i32),
        // ---- the lists
        EE_SCREENS_SETNX_TYPE_TEXT_TRANSPARENT => {
            // SAFETY: the list's live text
            unsafe { t::ee_ge_text_set_transparent(text(read_parts(o, |p| p.text)), true) }
        }
        EE_SCREENS_SETNX_TYPE_TEXT_YELLOW => {
            crate::screens::editor_sefmx_direct::text_fg(read_parts(o, |p| p.text), [f[0], f[1], f[2]])
        }
        EE_SCREENS_SETNX_TYPE_SELECTED_CLEAR | EE_SCREENS_SETNX_COLOR_SELECTED_CLEAR => {
            clear(call(o, L::SelectedBackground, 0, z))
        }
        EE_SCREENS_SETNX_COLOR_SELECT => select(o, i[0]),
        EE_SCREENS_SETNX_COLORS_SELECTION | EE_SCREENS_SETNX_TYPES_SELECTION => return Some(selection(o, p[2])),
        EE_SCREENS_SETNX_LINE_TEXTURE => {
            // SAFETY: the type list's line
            slot(unsafe { (*line::<EeScreensSeTerrainLine>(o, ListBuf::Data, i[0])).texture })
        }
        EE_SCREENS_SETNX_PREVIEW_RECT => {
            direct::with_fields(o as Cpp, |r| rect_out(&r.mRectangle as *const _ as *const GeRectangle));
        }
        EE_SCREENS_SETNX_SCREEN => return Some(screen(o) as i32),
        EE_SCREENS_SETNX_LINE_COLORS => slot(colors(o, ListBuf::Data, i[0]).as_ptr() as usize),
        // ---- the colour list's draw (p1 the list)
        EE_SCREENS_SETNX_C_FOCUS_ON => {
            call(o, L::SetCopiedHasFocus, 1, z);
        }
        EE_SCREENS_SETNX_C_COPY_COUNT | EE_SCREENS_SETNX_T_COPY_COUNT => return Some(lines(o, ListBuf::Copy)),
        EE_SCREENS_SETNX_C_LINE_SIZE => return Some(colors(o, ListBuf::Copy, i[0]).len() as i32),
        EE_SCREENS_SETNX_C_COPY_RECT | EE_SCREENS_SETNX_T_COPY_RECT => {
            rect_out(call(o, L::CopyTextRectangle, 0, z) as *const GeRectangle)
        }
        EE_SCREENS_SETNX_C_LINE_HEIGHT | EE_SCREENS_SETNX_T_LINE_HEIGHT => {
            return Some(call(o, L::LineHeight, 0, z) as u32 as i32)
        }
        EE_SCREENS_SETNX_RHOMBUS_NEW => {
            // SAFETY: the game's vertex host; the box is the rhombus until RHOMBUS_DELETE
            let r =
                unsafe { ee_render::ge::game_hosts::ee_ge_game_prim_new(core::ptr::null_mut(), EeGePrimKind::Rhombus) };
            slot(Box::into_raw(Box::new(r)) as usize)
        }
        EE_SCREENS_SETNX_RHOMBUS_RECT => {
            // SAFETY: a live rhombus; p2 the rectangle
            unsafe { ee_ge_prim_place(prim(o), p[2] as *const GeRectangle, 0.0) }
        }
        EE_SCREENS_SETNX_C_RHOMBUS_COLOR => {
            let c = &colors(o, ListBuf::Copy, i[0])[i[1] as u32 as usize] as *const [f32; 3] as *const c_void;
            // SAFETY: a live rhombus; four colours
            unsafe {
                ee_render::ge::prim::ee_ge_prim_vertices4(
                    prim(p[2]),
                    ee_render::ge::bmpobj::EeGeBmpOp::VertexSetColor,
                    c,
                    c,
                    c,
                    c,
                )
            }
        }
        EE_SCREENS_SETNX_C_DRAW_RHOMBUS => {
            // SAFETY: the list's live rasterizer; a live rhombus (its C++ object's layout)
            unsafe { ee_render::dx7::draw_ffi::ee_dx7r_draw_rhombus(dx7(o), screen(o), p[2] as *mut c_void) };
        }
        EE_SCREENS_SETNX_RHOMBUS_DELETE | EE_SCREENS_SETNX_LINE_DELETE => prim_free(o),
        // ---- the type list's copy and draw (p1 the list)
        EE_SCREENS_SETNX_T_COPY_HAS_TEXTURE | EE_SCREENS_SETNX_T_DATA_HAS_TEXTURE => {
            let buf = if op == EE_SCREENS_SETNX_T_COPY_HAS_TEXTURE { ListBuf::Copy } else { ListBuf::Data };
            // SAFETY: the type list's line
            return Some(unsafe { (*line::<EeScreensSeTerrainLine>(o, buf, i[0])).texture != 0 } as i32);
        }
        EE_SCREENS_SETNX_T_COPY_RELEASE | EE_SCREENS_SETNX_T_DATA_RELEASE => {
            let buf = if op == EE_SCREENS_SETNX_T_COPY_RELEASE { ListBuf::Copy } else { ListBuf::Data };
            // SAFETY: the type list's line
            obj_direct::texture_dereference(unsafe { (*line::<EeScreensSeTerrainLine>(o, buf, i[0])).texture })
        }
        EE_SCREENS_SETNX_T_COPY_REFERENCE | EE_SCREENS_SETNX_T_DATA_REFERENCE => {
            let buf = if op == EE_SCREENS_SETNX_T_COPY_REFERENCE { ListBuf::Copy } else { ListBuf::Data };
            // SAFETY: the type list's line
            obj_direct::texture_reference(unsafe { (*line::<EeScreensSeTerrainLine>(o, buf, i[0])).texture })
        }
        EE_SCREENS_SETNX_T_COPY_CLEAR => {
            // SAFETY: the type list's copied line
            unsafe { (*line::<EeScreensSeTerrainLine>(o, ListBuf::Copy, i[0])).texture = 0 }
        }
        EE_SCREENS_SETNX_T_DATA_SET => {
            // SAFETY: the type list's line
            unsafe { (*line::<EeScreensSeTerrainLine>(o, ListBuf::Data, i[0])).texture = p[2] }
        }
        EE_SCREENS_SETNX_T_COPY_TEXTURE => {
            // SAFETY: the type list's copied line
            slot(unsafe { (*line::<EeScreensSeTerrainLine>(o, ListBuf::Copy, i[0])).texture })
        }
        EE_SCREENS_SETNX_T_BITMAP_RELEASE => obj_direct::ref_release(read_parts(o, |p| p.bitmap)),
        EE_SCREENS_SETNX_T_TEXT_DELETE => {
            // SAFETY: the list's text, not used again
            unsafe { cppobj::made::ee_ge_text_free(read_parts(o, |p| p.text) as *mut c_void) }
        }
        EE_SCREENS_SETNX_T_COPY_TEXT_DELETE => {
            // the last of the list's parts (editor_setnx.rs type_free): the list forgotten
            let copy = read_parts(o, |p| p.copy_text);
            // SAFETY: the list's copied text, not used again
            unsafe { cppobj::made::ee_ge_text_free(copy as *mut c_void) };
            if let Some(m) = TYPE_PARTS.lock().unwrap_or_else(|e| e.into_inner()).as_mut() {
                m.remove(&o);
            }
        }
        EE_SCREENS_SETNX_T_COPY_TEXT => {
            let (copy_text, txt) = read_parts(o, |p| (p.copy_text, p.text));
            // SAFETY: the list's two live texts
            unsafe { t::ee_ge_text_assign(text(copy_text), text(txt)) }
        }
        EE_SCREENS_SETNX_T_HAS_SELECTION => return Some((call(o, L::CopiedHasSelection, 0, z) != 0) as i32),
        EE_SCREENS_SETNX_T_FOCUS_OFF => {
            call(o, L::SetCopiedHasFocus, 0, z);
        }
        EE_SCREENS_SETNX_T_SET_FRAMED => with_parts(o, |q| q.framed = i[0] != 0),
        EE_SCREENS_SETNX_T_FRAMED => return Some(read_parts(o, |p| p.framed) as i32),
        EE_SCREENS_SETNX_T_FOCUS_COLOR => {
            let mut c = [0.0f32; 4];
            call(o, L::FocusedRectColor, 0, &mut c);
            c[3] = 0.0;
            call(o, L::SetCopiedFocusedRectColor, 0, &mut c);
        }
        EE_SCREENS_SETNX_LINE_NEW => {
            let mut c = [0.0f32; 4];
            call(o, L::CopiedFocusedRectColor, 0, &mut c);
            let (zero, color) = (Ge2DPoint { x: 0.0, y: 0.0 }, c.as_ptr().cast::<c_void>());
            // SAFETY: the game's vertex host; the box is the line until LINE_DELETE
            let l = unsafe {
                ee_render::ge::game_hosts::ee_ge_game_prim_new_line(
                    core::ptr::null_mut(),
                    &zero,
                    &zero,
                    color,
                    color,
                    1.0,
                )
            };
            slot(Box::into_raw(Box::new(l)) as usize)
        }
        EE_SCREENS_SETNX_T_BITMAP_TEXTURE => {
            obj_direct::bitmap_set_texture(read_parts(o, |p| p.bitmap), p[2], screen(o) as u32)
        }
        EE_SCREENS_SETNX_T_BITMAP => {
            // SAFETY: the list's live bitmap
            slot(unsafe { cppobj::counted::<ee_render::ge::bmpobj::EeGeBitmap>(read_parts(o, |p| p.bitmap)) } as usize)
        }
        EE_SCREENS_SETNX_T_BITMAP_AT => {
            // SAFETY: p2 the rectangle
            let r = unsafe { *(p[2] as *const GeRectangle) };
            obj_direct::gb_bitmap_at(read_parts(o, |p| p.bitmap), r.left, r.top)
        }
        EE_SCREENS_SETNX_T_DRAW_BITMAP => {
            // SAFETY: the list's live rasterizer and bitmap
            return Some(unsafe {
                let b = cppobj::counted::<ee_render::ge::bmpobj::EeGeBitmap>(read_parts(o, |p| p.bitmap));
                ee_render::dx7::draw_ffi::ee_dx7r_draw_bitmap(dx7(o), screen(o), b as *mut c_void) as i32
            });
        }
        EE_SCREENS_SETNX_T_SELECTED_RECT => {
            let r = call(o, L::CopiedSelectedBackground, 0, z) as usize;
            // SAFETY: the list's live copied selection rhombus
            rect_out(unsafe { ee_ge_prim_rectangle(prim(r)) } as *const GeRectangle)
        }
        EE_SCREENS_SETNX_LINE_START | EE_SCREENS_SETNX_LINE_END => {
            let which = (op == EE_SCREENS_SETNX_LINE_END) as _;
            // SAFETY: a live line
            unsafe { ee_ge_prim_set_xy(prim(o), which, &Ge2DPoint { x: f[0], y: f[1] }) }
        }
        EE_SCREENS_SETNX_T_DRAW_LINE => {
            // SAFETY: the list's live rasterizer; a live line (its C++ object's layout)
            return Some(unsafe {
                ee_render::dx7::draw_ffi::ee_dx7r_draw_lines(dx7(o), screen(o), p[2] as *mut c_void, 1) as i32
            });
        }
        EE_SCREENS_SETNX_T_SCROLL_TEXT => {
            call(o, L::DrawScrollBarText, 0, z);
        }
        EE_SCREENS_SETNX_T_CONTROL_TEXT => {
            use ee_ui::controlobj::{EeUiControlKind, EeUiControlSlot};
            // SAFETY: the live list's record; UIControl's own DrawText
            unsafe {
                ee_ui::ctlslots::ee_ui_control_base_slot(
                    direct::fields(o as Cpp),
                    EeUiControlKind::Plain,
                    EeUiControlSlot::DrawText,
                    0,
                    0,
                    core::ptr::null(),
                )
            };
        }
        EE_SCREENS_SETNX_T_DRAW_COUNT => return Some(call(o, L::DrawCount, 0, z) as u32 as i32),
        EE_SCREENS_SETNX_T_TEXT_AT => {
            // SAFETY: the list's live copied text
            unsafe { *t::ee_ge_text_location(text(read_parts(o, |p| p.copy_text))) = Ge2DPoint { x: f[0], y: f[1] } }
        }
        EE_SCREENS_SETNX_T_TEXT_NAME => {
            // SAFETY: the list's live copied text; the copied line's name (a UWideString)
            unsafe {
                let name = &(*line::<EeScreensSeTerrainLine>(o, ListBuf::Copy, i[0])).name as *const EeUWideStringObj;
                t::ee_ge_text_set_text(text(read_parts(o, |p| p.copy_text)), name as *const c_void)
            }
        }
        EE_SCREENS_SETNX_T_DRAW_TEXT => {
            // `GetForm()->DrawClippedText(EESERect(f), mCopyText, this)`: the rectangle as UIF4 passes it
            let form = direct::with_fields(o as Cpp, |r| r.mForm).unwrap_or(core::ptr::null_mut());
            let mut r = [f[3], f[0], f[2], f[1]];
            let copy = read_parts(o, |p| p.copy_text) as isize;
            let call = ee_ui::formobj::EeUiFormCall::DrawClippedText;
            return Some(direct::form_call_f(form, call, copy, o as isize, &mut r) as i32 as i32);
        }
        EE_SCREENS_SETNX_LINES_NEW => {
            let n = i[0] as usize;
            let mut g = STAGED_LINES.lock().unwrap_or_else(|e| e.into_inner());
            g.lines.clear();
            g.lines.reserve(n);
            for _ in 0..n {
                g.lines.push(StagedTerrainLine(EeScreensSeTerrainLine {
                    name: EeUWideStringObj { rec: ee_base::ustring::ee_uwstring_new() },
                    texture: 0,
                    color_set: 0,
                }));
            }
            g.entries.clear();
            g.entries.resize(n, (String::new(), String::new()));
        }
        EE_SCREENS_SETNX_LINE_NAME => {
            let idx = i[0] as usize;
            // SAFETY: `p[1]` is an array of `EETerrainTable*` pointers
            let (name_id, cat_name_id) = unsafe {
                let rec = crate::gamecpp::records::terrain(*(p[1] as *const usize).add(idx));
                let cat_id = (rec.mTerrainType >= 0
                    && (rec.mTerrainType as usize)
                        < ee_data::tables::ee_data_list_count(ee_data::tables::EeDataList::TerrainTypes))
                .then(|| {
                    let tt = ee_data::tables::ee_data_list_get(
                        ee_data::tables::EeDataList::TerrainTypes,
                        rec.mTerrainType as usize,
                    ) as usize;
                    (tt != 0).then(|| crate::gamecpp::records::terrain_type(tt).mNameID)
                })
                .flatten();
                (rec.mNameID, cat_id)
            };
            let cat_name = cat_name_id
                .and_then(|id| ee_base::util::strings::resource_string_for_get(id as u16))
                .map(|b| String::from_utf8_lossy(&b).trim_end_matches('\0').to_owned())
                .unwrap_or_default();
            let mut g = STAGED_LINES.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(mut bytes) = ee_base::util::strings::resource_string_for_get(name_id as u16) {
                if let Some(slot) = g.entries.get_mut(idx) {
                    *slot = (String::from_utf8_lossy(&bytes).trim_end_matches('\0').to_owned(), cat_name);
                }
                bytes.push(0);
                // SAFETY: live `UWideString` record and NUL-terminated text
                unsafe {
                    ee_base::ustring::ee_uwstring_assign_text(g.lines[idx].0.name.rec, bytes.as_ptr().cast());
                }
            }
        }
        EE_SCREENS_SETNX_LINE_COLOR_SET => {
            let mut g = STAGED_LINES.lock().unwrap_or_else(|e| e.into_inner());
            g.lines[i[0] as usize].0.color_set = i[1] as i32;
        }
        EE_SCREENS_SETNX_TYPE_LIST_NEW => {
            let mut g = STAGED_LINES.lock().unwrap_or_else(|e| e.into_inner());
            let rect = ee_ui::rect::UiRect { left: f[0], top: f[1], right: f[2], bottom: f[3] };
            // SAFETY: `p[1]` is a live `UIForm*`; `p[0]` is the out slot; `g.lines` holds contiguous `EeScreensSeTerrainLine`s
            let ctl = unsafe {
                ee_ui_make_list_box_raw(
                    crate::screens::editor_ids::EE_SCREENS_SE_TERRAIN_TERRAIN_TYPE as u32,
                    &TERRAIN_LINE_OPS,
                    g.lines.as_ptr().cast(),
                    g.lines.len(),
                    core::mem::size_of::<EeScreensSeTerrainLine>(),
                    0x10,
                    false,
                    rect,
                    p[1] as *mut c_void,
                    i[0] as u32,
                    2,
                    ee_ui::listobj::EeUiListKind::TerrainType,
                )
            };
            let entries = core::mem::take(&mut g.entries);
            drop(g);
            slot(ctl as usize);
            type_list_made(ctl as usize, entries);
        }
        EE_SCREENS_SETNX_LINES_CLEAR => {
            let mut g = STAGED_LINES.lock().unwrap_or_else(|e| e.into_inner());
            g.lines.clear();
            g.entries.clear();
        }
        EE_SCREENS_SETNX_COLORS_NEW => {
            let n = i[0] as usize;
            let mut g = STAGED_COLORS.lock().unwrap_or_else(|e| e.into_inner());
            g.clear();
            g.resize_with(n, Vec::new);
        }
        EE_SCREENS_SETNX_COLORS_PUSH => {
            let ptr = ee_data::db_tables::terrain_colors().at(i[1] as usize);
            // SAFETY: `EETerrainColorTable` has `GEColor mColor` (`[f32; 3]`) at offset 0
            let color = unsafe { *(ptr as *const [f32; 3]) };
            STAGED_COLORS.lock().unwrap_or_else(|e| e.into_inner())[i[0] as usize].push(color);
        }
        EE_SCREENS_SETNX_COLOR_LIST_NEW => {
            let g = STAGED_COLORS.lock().unwrap_or_else(|e| e.into_inner());
            let views: Vec<ColorLine> = g
                .iter()
                .map(|v| {
                    if v.is_empty() {
                        ColorLine { first: core::ptr::null(), last: core::ptr::null(), end: core::ptr::null() }
                    } else {
                        let first = v.as_ptr();
                        // SAFETY: `v.len()` is within the slice
                        let last = unsafe { first.add(v.len()) };
                        ColorLine { first, last, end: last }
                    }
                })
                .collect();
            let rect = ee_ui::rect::UiRect { left: f[0], top: f[1], right: f[2], bottom: f[3] };
            // SAFETY: `p[1]` is a live `UIForm*`; `p[0]` is the out slot; `views` holds contiguous `ColorLine`s
            let ctl = unsafe {
                ee_ui_make_list_box_raw(
                    crate::screens::editor_ids::EE_SCREENS_SE_TERRAIN_TERRAIN_COLOR_TYPE as u32,
                    &COLOR_LINE_OPS,
                    views.as_ptr().cast(),
                    views.len(),
                    core::mem::size_of::<ColorLine>(),
                    16,
                    false,
                    rect,
                    p[1] as *mut c_void,
                    i[0] as u32,
                    2,
                    ee_ui::listobj::EeUiListKind::TerrainColor,
                )
            };
            slot(ctl as usize);
        }
        EE_SCREENS_SETNX_COLORS_CLEAR => {
            STAGED_COLORS.lock().unwrap_or_else(|e| e.into_inner()).clear();
        }
        _ => return crate::screens::editor_sorted::setnx(op, p, i, f),
    }
    Some(0)
}

#[repr(transparent)]
struct StagedTerrainLine(EeScreensSeTerrainLine);

use ee_ui::lle_make::ee_ui_make_list_box_raw;

// SAFETY: only accessed under `STAGED_LINES` mutex on the UI thread
unsafe impl Send for StagedTerrainLine {}

impl Drop for StagedTerrainLine {
    fn drop(&mut self) {
        if !self.0.name.rec.is_null() {
            // SAFETY: owned `UWideString` record created in `LINES_NEW`
            unsafe { ee_base::ustring::ee_uwstring_delete(self.0.name.rec) };
        }
    }
}

struct StagedTerrainLines {
    lines: Vec<StagedTerrainLine>,
    entries: Vec<(String, String)>,
}

static STAGED_LINES: Mutex<StagedTerrainLines> =
    Mutex::new(StagedTerrainLines { lines: Vec::new(), entries: Vec::new() });

/// Live terrain type names read from the `EESEUITerrainTypeLB` (`0xcc`) instance `ctl`.
#[cfg(not(test))]
pub(crate) fn terrain_type_names(ctl: Cpp) -> Vec<String> {
    if ctl.is_null() {
        return Vec::new();
    }
    let g = TYPE_PARTS.lock().unwrap_or_else(|e| e.into_inner());
    g.as_ref()
        .and_then(|m| m.get(&(ctl as usize)))
        .map(|p| p.entries.iter().map(|(n, _)| n.clone()).collect())
        .unwrap_or_default()
}

/// Live `(name, category)` pairs read from the `EESEUITerrainTypeLB` (`0xcc`) instance `ctl`.
#[cfg(not(test))]
pub(crate) fn terrain_type_entries(ctl: Cpp) -> Vec<(String, String)> {
    if ctl.is_null() {
        return Vec::new();
    }
    let g = TYPE_PARTS.lock().unwrap_or_else(|e| e.into_inner());
    g.as_ref().and_then(|m| m.get(&(ctl as usize))).map(|p| p.entries.clone()).unwrap_or_default()
}

/// Live terrain color ramps read directly from the `EESEUITerrainColorLB` (`0xcf`) instance `ctl`.
#[cfg(not(test))]
pub(crate) fn terrain_color_ramps(ctl: Cpp) -> Vec<Vec<[f32; 3]>> {
    if ctl.is_null() {
        return Vec::new();
    }
    let n = lines(ctl as usize, ListBuf::Data).max(0);
    (0..n).map(|i| colors(ctl as usize, ListBuf::Data, i).to_vec()).collect()
}
static STAGED_COLORS: Mutex<Vec<Vec<[f32; 3]>>> = Mutex::new(Vec::new());

extern "C" fn terrain_line_make() -> *mut c_void {
    Box::into_raw(Box::new(EeScreensSeTerrainLine {
        name: EeUWideStringObj { rec: ee_base::ustring::ee_uwstring_new() },
        texture: 0,
        color_set: 0,
    }))
    .cast()
}

unsafe extern "C" fn terrain_line_clone(src: *const c_void) -> *mut c_void {
    // SAFETY: `src` is a live `EeScreensSeTerrainLine`
    unsafe {
        let s = &*(src as *const EeScreensSeTerrainLine);
        Box::into_raw(Box::new(EeScreensSeTerrainLine {
            name: EeUWideStringObj { rec: ee_base::ustring::ee_uwstring_new_copy(s.name.rec) },
            texture: s.texture,
            color_set: s.color_set,
        }))
        .cast()
    }
}

unsafe extern "C" fn terrain_line_free(ptr: *mut c_void) {
    if !ptr.is_null() {
        // SAFETY: `ptr` was created by `terrain_line_make` or `terrain_line_clone`
        unsafe {
            let b = Box::from_raw(ptr as *mut EeScreensSeTerrainLine);
            if !b.name.rec.is_null() {
                ee_base::ustring::ee_uwstring_delete(b.name.rec);
            }
        }
    }
}

unsafe extern "C" fn terrain_line_assign(to: *mut c_void, from: *const c_void) {
    // SAFETY: both are live `EeScreensSeTerrainLine`s
    unsafe {
        let d = &mut *(to as *mut EeScreensSeTerrainLine);
        let s = &*(from as *const EeScreensSeTerrainLine);
        ee_base::ustring::ee_uwstring_assign(d.name.rec, s.name.rec);
        d.texture = s.texture;
        d.color_set = s.color_set;
    }
}

extern "C" fn null_line_text(_: *const c_void) -> *const core::ffi::c_char {
    core::ptr::null()
}

extern "C" fn null_line_from_text(_: *const core::ffi::c_char) -> *mut c_void {
    core::ptr::null_mut()
}

static TERRAIN_LINE_OPS: ee_ui::listobj::EeUiLineOps = ee_ui::listobj::EeUiLineOps {
    make: terrain_line_make,
    clone: terrain_line_clone,
    free: terrain_line_free,
    assign: terrain_line_assign,
    text: null_line_text,
    from_text: null_line_from_text,
    wide: false,
};

fn color_line_from_vec(v: Vec<[f32; 3]>) -> ColorLine {
    if v.capacity() == 0 {
        return ColorLine { first: core::ptr::null(), last: core::ptr::null(), end: core::ptr::null() };
    }
    let mut v = core::mem::ManuallyDrop::new(v);
    let first = v.as_mut_ptr();
    let len = v.len();
    let cap = v.capacity();
    // SAFETY: `len <= cap` within `v`'s allocation
    unsafe { ColorLine { first, last: first.add(len), end: first.add(cap) } }
}

unsafe fn color_line_drop_buf(c: &mut ColorLine) {
    if !c.first.is_null() {
        // SAFETY: `c` was created by `color_line_from_vec`
        unsafe {
            let len = c.last.offset_from(c.first) as usize;
            let cap = c.end.offset_from(c.first) as usize;
            drop(Vec::from_raw_parts(c.first as *mut [f32; 3], len, cap));
        }
        c.first = core::ptr::null();
        c.last = core::ptr::null();
        c.end = core::ptr::null();
    }
}

extern "C" fn color_line_make() -> *mut c_void {
    Box::into_raw(Box::new(ColorLine { first: core::ptr::null(), last: core::ptr::null(), end: core::ptr::null() }))
        .cast()
}

unsafe extern "C" fn color_line_clone(src: *const c_void) -> *mut c_void {
    // SAFETY: `src` is a live `ColorLine`
    unsafe {
        let s = &*(src as *const ColorLine);
        let slice = if s.first.is_null() {
            &[]
        } else {
            core::slice::from_raw_parts(s.first, s.last.offset_from(s.first) as usize)
        };
        Box::into_raw(Box::new(color_line_from_vec(slice.to_vec()))).cast()
    }
}

unsafe extern "C" fn color_line_free(ptr: *mut c_void) {
    if !ptr.is_null() {
        // SAFETY: `ptr` was created by `color_line_make` or `color_line_clone`
        unsafe {
            let mut b = Box::from_raw(ptr as *mut ColorLine);
            color_line_drop_buf(&mut b);
        }
    }
}

unsafe extern "C" fn color_line_assign(to: *mut c_void, from: *const c_void) {
    // SAFETY: both are live `ColorLine`s
    unsafe {
        let d = &mut *(to as *mut ColorLine);
        let s = &*(from as *const ColorLine);
        let slice = if s.first.is_null() {
            &[]
        } else {
            core::slice::from_raw_parts(s.first, s.last.offset_from(s.first) as usize)
        };
        let next = color_line_from_vec(slice.to_vec());
        color_line_drop_buf(d);
        *d = next;
    }
}

static COLOR_LINE_OPS: ee_ui::listobj::EeUiLineOps = ee_ui::listobj::EeUiLineOps {
    make: color_line_make,
    clone: color_line_clone,
    free: color_line_free,
    assign: color_line_assign,
    text: null_line_text,
    from_text: null_line_from_text,
    wide: false,
};
