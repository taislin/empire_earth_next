//! The editor's controls made in Rust (scenario/RTS round 5): the shells (`EEUIShell*`, ee/EEUIShell.h) and the
//! toolkit's tri-state check box, combo box and string list through the one C++ maker `ee_screenscpp_shell_new`
//! (EEUIFScenarioEditor.cpp), the other toolkit controls through the controls table's makers (`direct::make`). The
//! shared maker's statements (`EE_SCREENS_SEPX_MAKE_*`) are answered here, with its kept text and lines (were the
//! C++'s `sSepxText`, `sSepxLines` and `sSeplLines`).
#![allow(clippy::unnecessary_cast)] // c_long and c_ulong are 32 bits on Windows, 64 on LP64

use core::cell::RefCell;
use core::ffi::{c_char, c_void};

use ee_base::math::types::GeRectangle;
use ee_base::ustring::EeUWideStringObj;
use ee_ui::direct::{self, Cpp};
use ee_ui::managerobj::EeUiManagerCall;
use ee_ui::rect::UiRect;
use ee_ui::tableobj::{EeUiTableKind as K, EeUiTableMake as Make};

use crate::screens::editor_players::*;
use crate::screens::editor_sepl::*;
use crate::screens::editor_seplx::{
    EE_SCREENS_SEPX_COMBO_APPEND_LINES, EE_SCREENS_SEPX_LINES_CLEAR, EE_SCREENS_SEPX_LINES_PUSH,
    EE_SCREENS_SEPX_LINES_TAKE_PENDING, EE_SCREENS_SEPX_PENDING_CLEAR, EE_SCREENS_SEPX_PENDING_PUSH,
    EE_SCREENS_SEPX_SET_TEXT,
};
use crate::screens::shells::*;
use crate::screens::shells_editor::*;
use crate::screens::shells_tech::EE_SCREENS_SK_TECH_LIST;

/// The toolkit controls `ee_screenscpp_shell_new` makes beside the shells (whose bases are `EEUIShell::Base`).
pub const EE_SCREENS_SHELL_TRISTATE: u32 = 16;
pub const EE_SCREENS_SHELL_COMBO: u32 = 17;
pub const EE_SCREENS_SHELL_LIST: u32 = 18;

/// `EEUIShell::Base`.
pub(crate) const BUTTON: u32 = 0;
pub(crate) const RADIO: u32 = 1;
pub(crate) const CHECK: u32 = 2;
pub(crate) const COMBO: u32 = 3;
pub(crate) const LIST: u32 = 4;
pub(crate) const EDIT: u32 = 5;
pub(crate) const SLIDER: u32 = 6;
pub(crate) const CONTROL: u32 = 7;

/// The arguments every control takes (`GERectangle(left, top, right, bottom)`), the rest zero.
pub(crate) fn args(id: u32, form: usize, index: u32, border: u32, r: [f32; 4]) -> Make {
    let rect = UiRect::new(r[0], r[1], r[2], r[3]);
    Make::of(K::Button, id as u32, form as *mut c_void, index as u32, border, rect)
}

/// `GERectangle(GE2DPoint(x, y), w, h)`: the right and bottom edges inside.
pub(crate) fn sized(x: f32, y: f32, w: f32, h: f32) -> [f32; 4] {
    [x, y, x + (w - 1.0), y + (h - 1.0)]
}

/// `new` of the shell over `base` of `kind` with `a` (or the toolkit control `base` names beyond the shells) over the
/// constructor's arguments `m`, its text `text` and the lines `lines` it starts with: the control (`UIControl*`).
pub(crate) fn shell(base: u32, kind: u32, a: &[i64], m: &Make, text: &[u8], lines: &[Vec<u8>]) -> usize {
    let mut m = *m;
    let t = direct::c_text(text);
    m.chars = t.as_ptr().cast::<c_char>();
    let mut v: Vec<EeUWideStringObj> = lines.iter().map(|l| EeUWideStringObj::from_bytes(l)).collect();
    // SAFETY: a record of live arguments, `a` and `v` live for the call (the constructor copies them)
    let c = unsafe { crate::screens::ui_make::make_shell(&m, base, kind, a, v.as_ptr().cast(), v.len() as u32) };
    for s in v.iter_mut() {
        // SAFETY: each temporary freed once (the control copied it)
        unsafe { s.free() };
    }
    c as usize
}

/// A toolkit control of the table's `kind` over `m` (`text` its `UWideString` text where it takes one).
pub(crate) fn toolkit(kind: K, m: &Make, text: Option<&[u8]>) -> usize {
    let mut m = *m;
    m.kind = kind;
    let mut s = text.map(EeUWideStringObj::from_bytes);
    if let Some(s) = &s {
        m.text = s as *const EeUWideStringObj as isize;
    }
    let c = direct::make(&m) as usize;
    if let Some(s) = &mut s {
        // SAFETY: the temporary, freed once (the control copied it)
        unsafe { s.free() };
    }
    c
}

/// A C++ font global.
macro_rules! font {
    ($g:ident) => {
        crate::gamecpp::globals::get!($g) as usize
    };
}

/// `SeplFont`: the record's font.
pub(crate) fn sepl_font(font: u32) -> usize {
    match font {
        EE_SCREENS_SEPL_FONT_530 => font!(gU531930),
        EE_SCREENS_SEPL_FONT_534 => font!(gU531934),
        EE_SCREENS_SEPL_FONT_538 => font!(gU531938),
        EE_SCREENS_SEPL_FONT_ARIAL18 => font!(gFontArial18),
        _ => font!(gSeplScreenFont),
    }
}

thread_local! {
    /// The maker's text (`EE_SCREENS_SEPX_SET_TEXT`), the lines of its next combo box (`_LINES_*`) and the pending
    /// lines (`_PENDING_*`, [`ee_screens_sepl_line_push`]).
    static TEXT: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
    static LINES: RefCell<Vec<Vec<u8>>> = const { RefCell::new(Vec::new()) };
    static PENDING: RefCell<Vec<Vec<u8>>> = const { RefCell::new(Vec::new()) };
}

/// A line for the next combo box made with the pending lines (the map tab's host; was `SeplLinePush`).
///
/// # Safety
/// `text` is NULL or a NUL-terminated text.
pub unsafe fn ee_screens_sepl_line_push(text: *const c_char) {
    // SAFETY: the contract
    let t = unsafe { direct::c_bytes(text as *const c_void) };
    PENDING.with(|l| l.borrow_mut().push(t));
}

/// The shared maker's statements answered in Rust (were `ee_screenscpp_sepx` cases): the controls it makes on the
/// record p0 in the form p1 (out in i0 and i1), the maker's text and lines; None for the C++'s.
pub(crate) fn sepx(op: u32, p: [usize; 3], i: &mut [i32; 4], f: &mut [f32; 4]) -> Option<i32> {
    // SAFETY: a text in: p1 holds i2 bytes (the statement's contract)
    let text_in = || unsafe { core::slice::from_raw_parts(p[1] as *const u8, i[2].max(0) as usize) }.to_vec();
    match op {
        EE_SCREENS_SEPX_SET_TEXT => TEXT.with(|t| *t.borrow_mut() = text_in()),
        EE_SCREENS_SEPX_LINES_CLEAR => LINES.with(|l| l.borrow_mut().clear()),
        EE_SCREENS_SEPX_LINES_PUSH => LINES.with(|l| l.borrow_mut().push(text_in())),
        EE_SCREENS_SEPX_LINES_TAKE_PENDING => {
            LINES.with(|l| PENDING.with(|q| core::mem::swap(&mut *l.borrow_mut(), &mut *q.borrow_mut())))
        }
        EE_SCREENS_SEPX_PENDING_CLEAR => PENDING.with(|l| l.borrow_mut().clear()),
        EE_SCREENS_SEPX_PENDING_PUSH => PENDING.with(|l| l.borrow_mut().push(text_in())),
        EE_SCREENS_SEPX_COMBO_APPEND_LINES => {
            let lines = LINES.with(|l| l.borrow().clone());
            crate::screens::editor_direct::combo_append_lines(p[0] as Cpp, &lines);
        }
        EE_SCREENS_SEPX_EDIT_TEXT => {
            let t = TEXT.with(|t| t.borrow().clone());
            crate::screens::editor_direct::edit_set_text(p[2] as Cpp, &t);
        }
        EE_SCREENS_SEPX_BUTTON_TEXT => {
            // SAFETY: the maker's live record p0
            let c = unsafe { *(p[0] as *const EeScreensSeplCtl) };
            let mut s = TEXT.with(|t| EeUWideStringObj::from_bytes(&t.borrow()));
            let (text, font) = (&s as *const EeUWideStringObj as isize, sepl_font(c.font) as isize);
            direct::button_call(p[2] as Cpp, ee_ui::buttonobj::EeUiButtonCall::SetText, text, font);
            // SAFETY: the temporary, freed once (the button copied it)
            unsafe { s.free() };
        }
        _ => {
            if let Some(r) = set(op, p, i, f).or_else(|| make(op, p, i, f).map(|c| out(i, c))) {
                return Some(r);
            }
            return crate::screens::editor_sefmx_direct::sepx(op, p, i)
                .or_else(|| crate::screens::editor_seunx_direct::sepx(op, p, i, f));
        }
    }
    Some(0)
}

/// `SeplColor(text, flags)`: the text (a `GEText*`) yellow, white or red by the record's flags.
fn sepl_color(text: isize, flags: i32) {
    // SAFETY: a live GEText (its Rust text)
    unsafe {
        let t = ee_render::ge::cppobj::plain::<ee_render::ge::smallobj::EeGeText>(text as usize);
        crate::screens::editor_seunx::ee_screens_sepl_color(t, flags as u32);
    }
}

/// The maker's settings on the made control p2 (were `ee_screenscpp_sepx` cases; the record p0, the form p1).
fn set(op: u32, p: [usize; 3], i: &[i32; 4], f: &[f32; 4]) -> Option<i32> {
    use ee_ui::buttonobj::EeUiButtonCall as B;
    use ee_ui::comboobj::EeUiComboCall as C;
    use ee_ui::labelobj::EeUiLabelCall as L;
    use ee_ui::sliderobj::EeUiSliderCall as S;
    let h = p[2] as Cpp;
    let bg = |c: Cpp| direct::control_set_bg(c, false, [f[0], 0.0, 0.0, 0.0]);
    // the label of a check box, radio button or tri-state check box (`GetTextLabel()`)
    let label = || direct::button_call(h, B::TextLabel, 0, 0).unwrap_or(0) as Cpp;
    let label_text = |c: Cpp| direct::label_call(c, L::Text, 0, 0).unwrap_or(0);
    match op {
        EE_SCREENS_SEPX_ALIGN => {
            direct::label_call(h, L::SetAlignment, i[0] as u32 as isize, 0);
        }
        EE_SCREENS_SEPX_BG => bg(h),
        EE_SCREENS_SEPX_RADIO_LABEL_BG => bg(label()),
        EE_SCREENS_SEPX_COLOR_LABEL => sepl_color(label_text(h), i[0]),
        EE_SCREENS_SEPX_COLOR_EDIT => {
            sepl_color(direct::edit_call(h, ee_ui::editobj::EeUiEditCall::Text, 0, 0).unwrap_or(0), i[0])
        }
        EE_SCREENS_SEPX_COLOR_COMBO => sepl_color(direct::combo_ge_text(h) as isize, i[0]),
        EE_SCREENS_SEPX_COLOR_BUTTON => sepl_color(direct::button_call(h, B::Text, 0, 0).unwrap_or(0), i[0]),
        EE_SCREENS_SEPX_COLOR_CHECK | EE_SCREENS_SEPX_COLOR_RADIO | EE_SCREENS_SEPX_COLOR_TRISTATE => {
            sepl_color(label_text(label()), i[0])
        }
        EE_SCREENS_SEPX_COMBO_TEXT_BG => bg(direct::combo_call(h, C::Part, 0, 0).unwrap_or(0) as Cpp),
        EE_SCREENS_SEPX_COMBO_SELECT => {
            direct::combo_call(h, C::SetCurrentSelection, i[0] as u32 as isize, 0);
        }
        EE_SCREENS_SEPX_COMBO_ALWAYS_DIRTY => {
            direct::combo_call(h, C::SetListBoxAlwaysDirty, 1, 0);
        }
        EE_SCREENS_SEPX_SLIDER_PAGE => {
            direct::slider_call(h, S::SetPageSize, i[0] as u32 as isize, 0);
        }
        EE_SCREENS_SEPX_SLIDER_RANGE => {
            direct::slider_call(h, S::SetRange, i[0] as u32 as isize, i[1] as u32 as isize);
        }
        EE_SCREENS_SEPX_SLIDER_VALUE => {
            direct::slider_call(h, S::SetCurrentRangeValue, i[0] as i32 as isize, 0);
        }
        EE_SCREENS_SEPX_LIST_SCROLL_BG => {
            if let Some(l) = direct::list(h) {
                let mut v = [f[0], 0.0, 0.0, 0.0];
                let call = ee_ui::listobj::EeUiListCall::SetScrollBarBgOpacity;
                // SAFETY: the live list box
                unsafe { ee_ui::listobj::ee_ui_list_call(&l, call, 0, 0, v.as_mut_ptr()) };
            }
        }
        EE_SCREENS_SEPX_HIDE => {
            let hidden = ee_ui::ids::UIDisplayMode::kDisplayModeHidden as isize;
            direct::control_call(h, ee_ui::controlobj::EeUiControlCall::SetDisplayMode, hidden, 0);
        }
        EE_SCREENS_SEPX_ADD_CONTROL => {
            let group = i[0] as u32 as isize;
            direct::form_call(p[1] as Cpp, ee_ui::formobj::EeUiFormCall::AddControl, h as isize, group);
        }
        _ => return None,
    }
    Some(0)
}

/// `EESEOut`: the made control into i0 (low 32 bits) and i1 (high).
fn out(i: &mut [i32; 4], c: usize) -> i32 {
    i[0] = c as u64 as u32 as i32;
    i[1] = (c as u64 >> 32) as u32 as i32;
    0
}

/// The maker's controls (`EE_SCREENS_SEPX_MAKE_*`): the record p0's in the form p1 over the rectangle f.
fn make(op: u32, p: [usize; 3], i: &[i32; 4], f: &[f32; 4]) -> Option<usize> {
    if !(EE_SCREENS_SEPX_MAKE_LABEL..=EE_SCREENS_SEPX_MAKE_LIST_UNIT).contains(&op)
        || op == EE_SCREENS_SEPX_MAKE_DIPLOMACY
    {
        return None;
    }
    // SAFETY: the maker's live record p0
    let c = unsafe { *(p[0] as *const EeScreensSeplCtl) };
    let form = p[1];
    let font = sepl_font(c.font);
    let text = TEXT.with(|t| t.borrow().clone());
    let lines = || LINES.with(|l| l.borrow().clone());
    let m = |border: u32| {
        let mut m = args(c.id, form, c.index, border, *f);
        m.font = font as isize;
        m
    };
    let combo = |border: u32, list_height: i32, max_chars: i32| {
        let mut m = m(border);
        (m.style, m.list_height, m.max_chars) = (1, list_height, max_chars);
        m
    };
    let table = |c: &EeScreensSeplCtl| combo(c.extra[2] as u32, c.list_height as i32, c.max_chars as i32);
    let manager = || direct::manager_of(form as Cpp);
    let sb = |k: isize| direct::manager_call(manager(), EeUiManagerCall::Bitmap, k, 0, 0);
    Some(match op {
        EE_SCREENS_SEPX_MAKE_LABEL => {
            let mut m = m(c.extra[0] as u32);
            m.style = 0;
            toolkit(K::TextLabel, &m, Some(&text))
        }
        EE_SCREENS_SEPX_MAKE_EDIT => {
            let mut m = m(2);
            (m.max_chars, m.flag_a, m.flag_b, m.flag_c) = (c.extra[0] as i32, c.extra[1] != 0, c.extra[2] != 0, false);
            toolkit(K::EditBox, &m, None)
        }
        EE_SCREENS_SEPX_MAKE_COMBO => shell(EE_SCREENS_SHELL_COMBO, 0, &[], &combo(2, 400, 0), b"", &[]),
        EE_SCREENS_SEPX_MAKE_COMBO_EPOCHS => shell(EE_SCREENS_SHELL_COMBO, 0, &[], &combo(2, 400, 0), b"", &lines()),
        EE_SCREENS_SEPX_MAKE_MAX_PLAYER => {
            let h = (crate::screens::editor_hosts::font_height(font as *mut c_void) as u32) << 4;
            shell(COMBO, EE_SCREENS_SK_MAX_PLAYER, &[], &combo(2, h as i32, 0), b"", &lines())
        }
        EE_SCREENS_SEPX_MAKE_CHECK => toolkit(K::CheckBox, &m(0), Some(&text)),
        EE_SCREENS_SEPX_MAKE_SLIDER => toolkit(K::Slider, &m(2), None),
        EE_SCREENS_SEPX_MAKE_UNIT_TYPE => {
            let mut m = m(0);
            m.flag_b = c.extra[0] != 0;
            shell(RADIO, EE_SCREENS_SK_UNIT_TYPES, &[], &m, &text, &[])
        }
        EE_SCREENS_SEPX_MAKE_TECH_LIST => shell(LIST, EE_SCREENS_SK_TECH_LIST, &[], &m(3), b"", &[]),
        EE_SCREENS_SEPX_MAKE_SELECT => shell(BUTTON, EE_SCREENS_SK_SELECT, &[font as i64], &m(3), b"", &[]),
        EE_SCREENS_SEPX_MAKE_TAB => {
            let mut m = m(3);
            (m.flag_a, m.flag_b) = (true, c.extra[0] != 0);
            shell(RADIO, EE_SCREENS_SK_TAB, &[font as i64], &m, b"", &[])
        }
        EE_SCREENS_SEPX_MAKE_SET_PLAYERS => {
            let mut m = m(3);
            m.id = 0x144;
            shell(BUTTON, EE_SCREENS_SK_SET_PLAYERS, &[font as i64], &m, b"", &[])
        }
        EE_SCREENS_SEPX_MAKE_COLOR => shell(BUTTON, EE_SCREENS_SK_COLOR, &[c.extra[0] as i64], &m(3), b"", &[]),
        EE_SCREENS_SEPX_MAKE_RADIO => {
            let mut m = m(0);
            m.flag_b = c.extra[0] != 0;
            toolkit(K::RadioButton, &m, Some(&text))
        }
        EE_SCREENS_SEPX_MAKE_TRISTATE => shell(EE_SCREENS_SHELL_TRISTATE, 0, &[], &m(0), &text, &[]),
        EE_SCREENS_SEPX_MAKE_OBJ_EDIT => {
            let mut m = m(2);
            (m.max_chars, m.flag_a) = (c.extra[0] as i32, c.extra[1] != 0);
            shell(EDIT, EE_SCREENS_SK_OBJECT_EDIT, &[], &m, b"", &[])
        }
        EE_SCREENS_SEPX_MAKE_SHELL_COMBO => shell(COMBO, i[0] as u32, &[], &table(&c), b"", &lines()),
        EE_SCREENS_SEPX_MAKE_TRIGGER_COMBO => {
            shell(COMBO, i[0] as u32, &[c.number as u32 as i64], &table(&c), b"", &lines())
        }
        EE_SCREENS_SEPX_MAKE_SCENARIO_COMBO => {
            let a = [c.number as i64, c.string as u32 as i64];
            shell(COMBO, i[0] as u32, &a, &table(&c), b"", &lines())
        }
        EE_SCREENS_SEPX_MAKE_PLAIN_COMBO => shell(EE_SCREENS_SHELL_COMBO, 0, &[], &table(&c), b"", &lines()),
        EE_SCREENS_SEPX_MAKE_BUTTON => toolkit(K::Button, &m(c.extra[0] as u32), None),
        EE_SCREENS_SEPX_MAKE_ARROW => {
            // the manager's scroll bar arrows (EeUiManagerCall::Bitmap: 6, 7 right; 4, 5 left)
            let right = c.extra[0] != 0;
            let mut m = m(0);
            m.normal = sb(if right { 6 } else { 4 });
            m.pressed = sb(if right { 7 } else { 5 });
            toolkit(K::Button, &m, None)
        }
        EE_SCREENS_SEPX_MAKE_LIST_PLAIN => shell(EE_SCREENS_SHELL_LIST, 0, &[], &m(3), b"", &[]),
        EE_SCREENS_SEPX_MAKE_LIST_EFFECT => {
            let mut m = m(2);
            m.flag_a = true;
            shell(EE_SCREENS_SHELL_LIST, 0, &[], &m, b"", &[])
        }
        EE_SCREENS_SEPX_MAKE_LIST_OBJECT => shell(LIST, EE_SCREENS_SK_UNIT_LIST, &[], &m(3), b"", &[]),
        EE_SCREENS_SEPX_MAKE_LIST_UNIT => shell(LIST, i[0] as u32, &[], &m(3), b"", &[]),
        _ => return None,
    })
}

/// A bitmap's `GetWidth()` and `GetHeight()`.
pub(crate) fn bitmap_size(b: usize) -> (f32, f32) {
    use ee_render::ge::bmpobj::{ee_ge_bmp_getf, EeGeBmpFloat as F};
    // SAFETY: a GEBitmap* or NULL (the C++ asserts the layout)
    let p = unsafe { ee_render::ge::cppobj::counted::<ee_render::ge::bmpobj::EeGeBitmap>(b) };
    // SAFETY: a live bitmap
    unsafe { (ee_ge_bmp_getf(p, F::Width), ee_ge_bmp_getf(p, F::Height)) }
}

/// `form->GetManager()`'s control bitmap `k` (`EeUiManagerCall::Bitmap`).
pub(crate) fn manager_bitmap(form: usize, k: isize) -> usize {
    direct::manager_call(direct::manager_of(form as Cpp), EeUiManagerCall::Bitmap, k, 0, 0) as usize
}

/// `font->GetHeight()` as the float a rectangle takes.
fn font_height(font: usize) -> f32 {
    crate::screens::editor_hosts::font_height(font as *mut c_void) as u32 as f32
}

/// The form's statements answered in Rust (were `ee_screenscpp_sefmx` cases): the controls it makes on the form p1
/// (out in i0 and i1).
pub(crate) fn sefmx(op: u32, p: [usize; 3], i: &mut [i32; 4], f: &mut [f32; 4]) -> Option<i32> {
    use crate::screens::editor_form::EeScreensSefmButton;
    use crate::screens::editor_ids::*;
    use crate::screens::editor_sefmx::*;
    use crate::screens::editor_tabsx::{
        EE_SCREENS_SEELX_NEW_ELEVATION_SLIDER, EE_SCREENS_SEELX_NEW_PAINT, EE_SCREENS_SEELX_NEW_STRENGTH_SLIDER,
    };
    use crate::screens::shells_paint::EE_SCREENS_SK_PAINT_ELEVATION;
    use crate::screens::shells_seditor::EE_SCREENS_SK_ACTION_BUTTON;
    let form = p[1];
    let id = |v: i32| v as u32;
    let seelx = |k: u32| EE_SCREENS_SEFMX_SEELX + k;
    let c = match op {
        EE_SCREENS_SEFMX_NEW_PLAYER_COMBO => {
            let mut m = args(0x149, form, i[0] as u32, 2, sized(0.0, 0.0, 140.0, 20.0));
            (m.font, m.style, m.list_height) = (font!(gU531938) as isize, 1, 400);
            shell(EE_SCREENS_SHELL_COMBO, 0, &[], &m, b"", &[])
        }
        EE_SCREENS_SEFMX_NEW_LOAD_LABEL => {
            let r = sized(500.0, 0.0, 300.0, font_height(font!(gU531930)));
            let mut m = args(9, form, i[0] as u32, 0, r);
            m.font = font!(gU531930) as isize;
            toolkit(K::TextLabel, &m, Some(b""))
        }
        EE_SCREENS_SEFMX_NEW_HELP_LABEL => {
            let mut m = args(0x10, form, i[0] as u32, 0, sized(0.0, 0.0, 400.0, 400.0));
            (m.font, m.style) = (font!(gU531934) as isize, 1);
            toolkit(K::TextLabel, &m, Some(b""))
        }
        EE_SCREENS_SEFMX_NEW_ACTION_BUTTON => {
            let m = args(id(i[0]), form, i[1] as u32, 0, sized(f[0], f[1], 65.0, 25.0));
            shell(BUTTON, EE_SCREENS_SK_ACTION_BUTTON, &[p[0] as i64], &m, b"", &[])
        }
        EE_SCREENS_SEFMX_NEW_MAIN_RADIO => {
            // SAFETY: the button's live record p2, its four cells' bits p0
            let (b, bits) = unsafe { (*(p[2] as *const EeScreensSefmButton), *(p[0] as *const [u32; 4])) };
            let mut t = [0i32; 4];
            cpp(EE_SCREENS_SEFMX_FORM_BUTTON_TEXTURE, [0, form, 0], &mut t, &mut [0.0; 4]); // (editor_sefmx.rs)
            let texture = (t[0] as u32 as u64 | (t[1] as u32 as u64) << 32) as i64;
            let [b0, b1, b2, b3] = bits.map(|v| v as i64);
            let a = [b.flag as u8 as i64, texture, b.tab as i64, b0, b1, b2, b3];
            let mut m = args(b.id as u32, form, b.index as u32, 0, sized(b.rect[0], b.rect[1], 32.0, 32.0));
            (m.font, m.flag_b) = (font!(gU531930) as isize, b.checked != 0);
            shell(RADIO, EE_SCREENS_SK_MAIN_BUTTON, &a, &m, b"", &[])
        }
        EE_SCREENS_SEFMX_NEW_BUTTON => {
            let mut m = args(id(i[0]), form, i[1] as u32, 0, *f);
            (m.normal, m.pressed) = (p[0] as isize, p[2] as isize);
            toolkit(K::Button, &m, None)
        }
        EE_SCREENS_SEFMX_NEW_HIDE_UI => {
            let r = sized(849.0, 718.0, 20.0, 20.0);
            let mut m = args(EE_SCREENS_SE_SCENARIO_EDITOR_HIDE_UI_CHECK_BOX as u32, form, i[0] as u32, 0, r);
            m.font = font!(gU531934) as isize;
            toolkit(K::CheckBox, &m, Some(b""))
        }
        _ if op == seelx(EE_SCREENS_SEELX_NEW_PAINT) => {
            // SAFETY: p2 the two words of the paint area's arguments
            let a = unsafe { *(p[2] as *const [usize; 2]) }.map(|v| v as i64);
            let w = crate::screens::editor_form::editor_width();
            let r = sized(0.0, 0.0, w, 606.0);
            let m = args(EE_SCREENS_SE_ELEVATION_PAINT as u32, form, i[0] as u32, 0, r);
            shell(CONTROL, EE_SCREENS_SK_PAINT_ELEVATION, &a, &m, b"", &[])
        }
        _ if op == seelx(EE_SCREENS_SEELX_NEW_ELEVATION_SLIDER) => {
            let r = sized(f[0], f[1], 20.0, f[2] as u32 as f32);
            let mut m = args(EE_SCREENS_SE_ELEVATION_ELEVATION_SLIDER as u32, form, i[0] as u32, 2, r);
            m.style = 1;
            shell(SLIDER, EE_SCREENS_SK_ELEVATION_SLIDER, &[], &m, b"", &[])
        }
        _ if op == seelx(EE_SCREENS_SEELX_NEW_STRENGTH_SLIDER) => {
            let r = sized(f[0], f[1], 20.0, f[2]);
            let mut m = args(EE_SCREENS_SE_ELEVATION_STRENGTH_SLIDER as u32, form, i[0] as u32, 2, r);
            m.style = 1;
            toolkit(K::Slider, &m, None)
        }
        _ => return None,
    };
    Some(out(i, c))
}

/// The unit tab's statements answered in Rust (were `ee_screenscpp_seunx` cases): its type radio buttons and its
/// buttons on the form p1, out in the slot p0.
pub(crate) fn seunx(op: u32, p: [usize; 3], i: &[i32; 4], f: &[f32; 4]) -> Option<i32> {
    use crate::screens::editor_seunx::{EE_SCREENS_SEUNX_NEW_BUTTON, EE_SCREENS_SEUNX_TYPE_RADIO};
    use crate::screens::shells_unit::EE_SCREENS_SK_UNIT_TYPE_BUTTON;
    let c = match op {
        EE_SCREENS_SEUNX_TYPE_RADIO => {
            let mut m = args(i[1] as u32, p[1], i[0] as u32, 0, *f);
            (m.font, m.flag_a, m.flag_b) = (font!(gU531930) as isize, true, i[2] != 0);
            shell(RADIO, EE_SCREENS_SK_UNIT_TYPE_BUTTON, &[], &m, b"", &[])
        }
        EE_SCREENS_SEUNX_NEW_BUTTON => {
            let m = args(i[2] as u32, p[1], i[0] as u32, i[3] as u32, *f);
            shell(BUTTON, i[1] as u32, &[], &m, b"", &[])
        }
        _ => return None,
    };
    // SAFETY: p0 the statement's out slot
    unsafe { *(p[0] as *mut usize) = c };
    Some(0)
}

/// The map tab's statements answered in Rust (were `ee_screenscpp_sempx` cases): its create button and elevation
/// file combo box on the form p1 (out in i0 and i1).
pub(crate) fn sempx(op: u32, p: [usize; 3], i: &mut [i32; 4], f: &[f32; 4]) -> Option<i32> {
    use crate::screens::editor_ids::EE_SCREENS_SE_MAP_ELEVATION_FILE;
    use crate::screens::editor_tabsx::{EE_SCREENS_SEMPX_NEW_BUTTON, EE_SCREENS_SEMPX_NEW_FILE_COMBO};
    if op == EE_SCREENS_SEMPX_NEW_FILE_COMBO {
        let c = crate::screens::ui_make::make_file_combo(
            p[0],
            c"*.dat",
            EE_SCREENS_SE_MAP_ELEVATION_FILE as u32,
            font!(gSeplScreenFont),
            f[0],
            f[1],
            200,
            p[1],
            i[2] as u32,
        );
        return Some(out(i, c));
    }
    if op != EE_SCREENS_SEMPX_NEW_BUTTON {
        return None;
    }
    let h = (font_height(font!(gSeplScreenFont)) + 10.0) as u32 as f32;
    let m = args(0x65, p[1], i[2] as u32, 2, sized(f[0], f[1], 260.0, h));
    let c = shell(BUTTON, EE_SCREENS_SK_MAP_BUTTON, &[p[2] as i64], &m, b"", &[]);
    Some(out(i, c))
}

/// The terrain tab's statements answered in Rust (were `ee_screenscpp_setnx` cases): its paint area on the form p1,
/// out in the slot p0.
pub(crate) fn setnx(op: u32, p: [usize; 3], i: &[i32; 4], f: &[f32; 4]) -> Option<i32> {
    use crate::screens::editor_setnx::EE_SCREENS_SETNX_PAINT_NEW;
    use crate::screens::shells_paint::EE_SCREENS_SK_TERRAIN_PAINT;
    if op != EE_SCREENS_SETNX_PAINT_NEW {
        return None;
    }
    // SAFETY: p2 the kind's arguments (`EESEArgs`: their count, then each)
    let a = unsafe {
        let n = *(p[2] as *const i64) as usize;
        core::slice::from_raw_parts((p[2] as *const i64).add(1), n).to_vec()
    };
    let m = args(205, p[1], i[0] as u32, 0, *f);
    let c = shell(CONTROL, EE_SCREENS_SK_TERRAIN_PAINT, &a, &m, b"", &[]);
    // SAFETY: p0 the statement's out slot
    unsafe { *(p[0] as *mut usize) = c };
    Some(0)
}

/// The trigger tab's statements answered in Rust (were `ee_screenscpp_setsx` cases): its tabs, image buttons and
/// show-ids check box on the form p0, out in the word p2.
pub(crate) fn setsx(op: u32, p: [usize; 3], i: &[i32; 4], f: &[f32; 4]) -> Option<i32> {
    use crate::screens::editor_trigx::{
        EE_SCREENS_SETSX_NEW_IMAGE_BUTTON, EE_SCREENS_SETSX_NEW_SHOW_IDS, EE_SCREENS_SETSX_NEW_TAB,
    };
    let form = p[0];
    let c = match op {
        EE_SCREENS_SETSX_NEW_TAB => {
            let mut m = args(2000 + i[0] as u32, form, i[1] as u32, 2, *f);
            (m.font, m.flag_a, m.flag_b) = (font!(gU531930) as isize, true, i[0] == 0);
            // SAFETY: p1 holds i2 bytes
            let t = unsafe { core::slice::from_raw_parts(p[1] as *const u8, i[2].max(0) as usize) };
            let t = &t[..t.iter().position(|&b| b == 0).unwrap_or(t.len())];
            toolkit(K::RadioButton, &m, Some(t))
        }
        EE_SCREENS_SETSX_NEW_IMAGE_BUTTON => {
            let (w, h) = bitmap_size(p[1]);
            let mut m = args(i[0] as u32, form, i[1] as u32, 0, sized(305.0, f[0], w, h));
            // SAFETY: p2 the statement's out word, holding the pressed bitmap
            (m.normal, m.pressed) = (p[1] as isize, unsafe { *(p[2] as *const usize) } as isize);
            toolkit(K::Button, &m, None)
        }
        EE_SCREENS_SETSX_NEW_SHOW_IDS => {
            let (w, h) = bitmap_size(manager_bitmap(form, 13));
            let r = sized(305.0, f[0], w as u32 as f32, h as u32 as f32);
            let mut m = args(0x7de, form, i[0] as u32, 0, r);
            m.font = font!(gU531930) as isize;
            shell(CHECK, EE_SCREENS_SK_SHOW_IDS, &[], &m, b"", &[])
        }
        _ => return setsx_set(op, p, i, f),
    };
    // SAFETY: p2 the statement's out word
    unsafe { *(p[2] as *mut usize) = c };
    Some(0)
}

thread_local! {
    /// The trigger tab's kept clip of its panel (`EE_SCREENS_SETSX_CLIP_PANEL`; was the C++'s `sSetsClip`).
    static SETS_CLIP: core::cell::Cell<GeRectangle> =
        const { core::cell::Cell::new(GeRectangle { bottom: 0.0, left: 0.0, right: 0.0, top: 0.0 }) };
}

/// The trigger tab's panel, (0, 448, 1023, 606) across the editor's width (issue #8).
fn sets_panel() -> GeRectangle {
    GeRectangle { bottom: 606.0, left: 0.0, right: crate::screens::editor_form::editor_width() - 1.0, top: 448.0 }
}

/// The trigger tab's statements on its radio buttons p0, the form's bitmaps and groups and its panel (were
/// `ee_screenscpp_setsx` cases).
fn setsx_set(op: u32, p: [usize; 3], i: &[i32; 4], f: &[f32; 4]) -> Option<i32> {
    use crate::screens::editor_trigx::*;
    use ee_ui::buttonobj::EeUiButtonCall as B;
    let t = p[0] as Cpp;
    let label = || direct::button_call(t, B::TextLabel, 0, 0).unwrap_or(0) as Cpp;
    // SAFETY: p2 the statement's out word where named
    let found = |v: usize| unsafe { *(p[2] as *mut usize) = v };
    let bitmap = |k: isize| found(manager_bitmap(p[0], k));
    match op {
        EE_SCREENS_SETSX_LABEL_RECT => {
            let l = label();
            let mut v = [f[3], f[0], f[2], f[1]];
            // SAFETY: the radio button's live label (its record and itself), four floats in `UIF4`'s order
            unsafe { ee_ui::controlobj::ee_ui_control_set_rectangle(direct::fields(l), l, v.as_mut_ptr()) };
        }
        EE_SCREENS_SETSX_BG_OPACITY => direct::control_set_bg(t, false, [f[0], 0.0, 0.0, 0.0]),
        EE_SCREENS_SETSX_RADIO_GETEXT => {
            found(direct::label_call(label(), ee_ui::labelobj::EeUiLabelCall::Text, 0, 0).unwrap_or(0) as usize)
        }
        // the manager's AlphaSortUp, AlphaSortDown, SBUpNormal, SBUpPressed, SBDownNormal, SBDownPressed
        _ if (EE_SCREENS_SETSX_BITMAP..EE_SCREENS_SETSX_BITMAP + 6).contains(&op) => {
            bitmap([0, 1, 8, 9, 2, 3][(op - EE_SCREENS_SETSX_BITMAP) as usize])
        }
        EE_SCREENS_SETSX_GROUP_ENABLE => {
            let by_id = ee_ui::formobj::EeUiFormCall::EntityGroupById;
            let g = direct::form_call(t, by_id, i[0] as u32 as isize, 0);
            direct::group_call(g as Cpp, ee_ui::groupobj::EeUiEntityGroupCall::Enable, 0);
        }
        EE_SCREENS_SETSX_CLIP_PANEL => {
            let (panel, mut clip) = (sets_panel(), SETS_CLIP.get());
            // SAFETY: p0 a live rectangle
            let r = unsafe { ee_base::math::ffi::ee_ge_rect_and(p[0] as *const GeRectangle, &panel, &mut clip) };
            SETS_CLIP.set(clip);
            return Some(r as i32);
        }
        EE_SCREENS_SETSX_DRAW_PANEL => {
            use crate::screens::editor_form::EE_SCREENS_SEFM_PANEL_BACKGROUND;
            let form = crate::screens::ui_objects::editor_form();
            if let Some(o) = direct::form(form) {
                let bg = crate::screens::editor_calls::sefm_get(
                    crate::screens::editor_form_ffi::editor_rust() as usize,
                    EE_SCREENS_SEFM_PANEL_BACKGROUND,
                );
                let ui = |r: GeRectangle| UiRect::new(r.left, r.top, r.right, r.bottom);
                let (clip, panel) = (ui(SETS_CLIP.get()), ui(sets_panel()));
                // SAFETY: the live editor form and its panel bitmap
                unsafe {
                    ee_ui::formobj::ee_ui_form_draw_tiles(
                        &o,
                        bg as *mut c_void,
                        clip,
                        UiRect::new(0.0, 0.0, 256.0, 256.0),
                        panel,
                    )
                };
            }
        }
        _ => return None,
    }
    Some(0)
}
