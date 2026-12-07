//! Rust-allocated toolkit `UIControl` subclasses (UI round 16): replaces `User Interface.cpp`'s
//! `ee_uicpp_tbl_make_*` C++ `new` shims with direct `Box::into_raw` allocations matching each
//! C++ control class's exact memory layout and base-constructor sequence.
//!
//! Every control created here stores its matching `free_box::<T>` deallocator in
//! `EeUiControlFields::mRustFree`, so both Rust-initiated deletion (`delete_part`) and C++
//! `delete` (`UIControl::operator delete` -> `ee_ui_control_free_mem`) free it with the exact
//! matching Rust allocator.

#![cfg(not(test))]

use core::ffi::{c_char, c_void};
use core::mem::{offset_of, size_of};
use core::ptr::{self, addr_of_mut};

use ee_base::ustring::{
    ee_uwstring_assign, ee_uwstring_delete, ee_uwstring_new, ee_uwstring_new_copy, ee_uwstring_new_text,
    ee_uwstring_text,
};
use ee_render::ge::cppobj::{counted, owned, wstr_text, CppUWideString};
use ee_render::ge::smallobj::{ee_ge_font_value, EeGeFontValue};

use crate::buttonobj::{ee_ui_button_call, ee_ui_button_new, EeUiButton, EeUiButtonCall};
use crate::checkobj::ee_ui_button_box_rect;
use crate::comboobj::EeUiCombo;
use crate::controlobj::EeUiControlKind;
use crate::direct::{self, Cpp};
use crate::editobj::{ee_ui_edit_flags, ee_ui_edit_new, EeUiEdit};
use crate::filelistobj::{ee_ui_file_list_call, ee_ui_file_list_new, EeUiFileList, EeUiFileListCall, FileListRef};
use crate::formobj::EeUiFormCall;
use crate::graphobj::{ee_ui_graph_new, EeUiGraph, EeUiGraphFormatFn, EeUiGraphKind};
use crate::hotkeyobj::EeUiHotKey;
use crate::ids::UIControlType;
use crate::labelobj::{ee_ui_label_call, ee_ui_label_new, EeUiLabel, EeUiLabelCall};
use crate::listobj::{
    ee_ui_list_call, ee_ui_list_control_kind, ee_ui_list_new, ee_ui_list_new_text, ee_ui_list_set_kind, EeUiLineOps,
    EeUiListCall, EeUiListKind, ListRef,
};
use crate::lle_bg_edit::ee_ui_edit_host;
use crate::lle_combo::ee_ui_combo_construct;
use crate::lle_control::{delete_control_rust, ee_ui_control_construct, free_box, RustControlHead};
use crate::lle_hosts::{
    ee_ui_bitmap_host, ee_ui_button_host, ee_ui_file_combo_host, ee_ui_file_list_host, ee_ui_graph_host,
    ee_ui_hotkey_host, ee_ui_label_host, ee_ui_list_host, ee_ui_scroll_bar_host, ee_ui_slider_host,
    ee_ui_status_bar_host,
};
use crate::managerobj::EeUiManagerCall;
use crate::mediaobj::{ee_ui_bitmap_call, EeUiBitmapCall, EeUiBitmapFields};
use crate::obj::EeUiOp;
use crate::rect::{UiPoint, UiRect};
use crate::scrollbarobj::{ee_ui_scroll_bar_layout, ee_ui_scroll_bar_new, EeUiScrollBar};
use crate::sliderobj::{ee_ui_slider_new, EeUiSlider};
use crate::statusobj::{ee_ui_status_bar_new, EeUiStatusBar};
use crate::tableobj::{EeUiTableKind as K, EeUiTableMake};

/// `UIControl` + typed shared `Arc<T>` (`UIButton`, `UISlider`, `UIScrollBar`, `UITextLabel`,
/// `UIStatusBar`, `UIEditBox`, `UIGraph`, `UIComboBox`, and their zero-member subclasses).
#[repr(C)]
struct RustControlObj<T> {
    head: RustControlHead,
    rust: Option<std::sync::Arc<T>>,
}

/// `UIBitmap`: `UIControl` + `EeUiBitmapFields`.
#[repr(C)]
struct RustControlBitmap {
    head: RustControlHead,
    bitmap: EeUiBitmapFields,
}

/// `UIFileComboBox`: `UIComboBox` (`head` + `combo`) + `FileListRef`.
#[repr(C)]
struct RustFileComboBox {
    head: RustControlHead,
    combo: Option<crate::comboobj::ComboRef>,
    file_list: Option<FileListRef>,
}

/// `UILines<UWideString>` view embedded in `UIListBox<UWideString>`.
#[repr(C)]
pub struct RustLinesView {
    pub list: Option<ListRef>,
    pub which: u32,
}

/// `UIListBox<T>`: `UIControl` + `mRust` + `mData` + `mCopyLineArray`.
#[repr(C)]
pub struct RustListBox {
    pub head: RustControlHead,
    pub rust: Option<ListRef>,
    pub data: RustLinesView,
    pub copy: RustLinesView,
}

/// `UILBString`: `UIListBox<UWideString>` + `mText` + `mCopiedText`.
#[repr(C)]
pub struct RustLBString {
    pub head: RustControlHead,
    pub rust: Option<ListRef>,
    pub data: RustLinesView,
    pub copy: RustLinesView,
    pub text: *mut c_void,
    pub copied_text: *mut c_void,
}

/// `UIFileListBox`: `UILBString` + `FileListRef`.
#[repr(C)]
struct RustFileListBox {
    base: RustLBString,
    file_list: Option<FileListRef>,
}

/// MSVC `std::vector<UWideString>` 3-pointer layout (verified by `static_assert`).
#[repr(C)]
pub struct CppWideVec {
    pub begin: *const CppUWideString,
    pub end: *const CppUWideString,
    pub cap: *const CppUWideString,
}

impl CppWideVec {
    pub const EMPTY: Self = Self { begin: ptr::null(), end: ptr::null(), cap: ptr::null() };

    /// Constructs a non-owning `CppWideVec` view over a contiguous slice of `CppUWideString`.
    ///
    /// # Safety
    /// `ptr` must point to `len` valid `CppUWideString` elements (or be null when `len == 0`).
    pub unsafe fn from_raw(ptr: *const c_void, len: usize) -> Self {
        if len == 0 || ptr.is_null() {
            Self::EMPTY
        } else {
            let begin = ptr as *const CppUWideString;
            // SAFETY: the contract
            let end = unsafe { begin.add(len) };
            Self { begin, end, cap: end }
        }
    }

    unsafe fn slice_parts(p: *const c_void) -> (*const c_void, usize) {
        if p.is_null() {
            return (ptr::null(), 0);
        }
        // SAFETY: `p` is a live `std::vector<UWideString>` (3 pointers)
        let v = unsafe { &*(p as *const Self) };
        if v.begin.is_null() {
            (ptr::null(), 0)
        } else {
            let count = (v.end as usize - v.begin as usize) / size_of::<CppUWideString>();
            (v.begin.cast(), count)
        }
    }
}

// ---- UWideString line ops (mirrors C++ UILineOps<UWideString>) ----

extern "C" fn wline_make() -> *mut c_void {
    Box::into_raw(Box::new(CppUWideString { rec: ee_uwstring_new() })).cast()
}

unsafe extern "C" fn wline_clone(line: *const c_void) -> *mut c_void {
    // SAFETY: `line` is a live `UWideString`
    let rec = unsafe { ee_uwstring_new_copy((*(line as *const CppUWideString)).rec) };
    Box::into_raw(Box::new(CppUWideString { rec })).cast()
}

unsafe extern "C" fn wline_free(line: *mut c_void) {
    if !line.is_null() {
        // SAFETY: `line` was allocated by `wline_make`/`wline_clone`/`wline_from_text`
        unsafe { owned::wstr_delete(line as usize) };
    }
}

unsafe extern "C" fn wline_assign(to: *mut c_void, from: *const c_void) {
    // SAFETY: both are live `UWideString`s
    unsafe {
        let dst = (*(to as *const CppUWideString)).rec;
        let src = (*(from as *const CppUWideString)).rec;
        ee_uwstring_assign(dst, src);
    }
}

unsafe extern "C" fn wline_text(line: *const c_void) -> *const c_char {
    // SAFETY: `line` is a live `UWideString`
    unsafe { ee_uwstring_text((*(line as *const CppUWideString)).rec) }
}

unsafe extern "C" fn wline_from_text(text: *const c_char) -> *mut c_void {
    // SAFETY: `text` is a NUL-terminated C string
    let rec = unsafe { ee_uwstring_new_text(text) };
    Box::into_raw(Box::new(CppUWideString { rec })).cast()
}

/// `EeUiLineOps` for `UWideString` lines (identical semantics to `UILineOps<UWideString>::kOps`).
pub static WSTRING_LINE_OPS: EeUiLineOps = EeUiLineOps {
    make: wline_make,
    clone: wline_clone,
    free: wline_free,
    assign: wline_assign,
    text: wline_text,
    from_text: wline_from_text,
    wide: true,
};

// ---- Helpers ----

fn rect_floats(r: UiRect) -> [f32; 4] {
    [r.bottom, r.left, r.right, r.top]
}

/// The control head's fields set in place.
///
/// # Safety
/// `head` is the live head of the control `ctl`; `form` is its live form.
#[allow(clippy::too_many_arguments)]
pub unsafe fn init_head<T>(
    ctl: *mut c_void,
    head: *mut RustControlHead,
    control_type: UIControlType,
    id: u32,
    rect: UiRect,
    form: *mut c_void,
    index: u32,
    border: u32,
    border_type: u32,
) {
    let rf = rect_floats(rect);
    // SAFETY: `head` is the live `RustControlHead` at the start of `ctl`
    unsafe {
        (*head).entity_type = 1;
        ee_ui_control_construct(
            &mut *addr_of_mut!((*head).fields),
            ctl,
            control_type as u32,
            id,
            rf.as_ptr(),
            form,
            index,
            border,
            border_type,
        );
        (*head).fields.mRustFree = Some(free_box::<T>);
    }
}

/// The bitmap `idx` of `form`'s manager.
///
/// # Safety
/// `form` is a live form.
pub unsafe fn manager_bitmap(form: *mut c_void, idx: isize) -> *mut c_void {
    let mgr = direct::form_call(form as Cpp, EeUiFormCall::Manager, 0, 0) as Cpp;
    direct::manager_call(mgr, EeUiManagerCall::Bitmap, idx, 0, 0) as *mut c_void
}

unsafe fn rust_bitmap_op(obj: *mut c_void, op: EeUiOp, a: isize, b: isize, c: isize, d: isize, f: *mut f32) -> isize {
    let ctl = (obj as usize - offset_of!(RustControlBitmap, bitmap)) as *mut c_void;
    // SAFETY: `obj` is `&mut (*ctl).bitmap`
    unsafe { ee_ui_bitmap_host(ctl, op, a, b, c, d, f) }
}

#[allow(clippy::too_many_arguments)]
unsafe fn init_button_in_place<T>(
    ctl: *mut RustControlObj<EeUiButton>,
    id: u32,
    normal: *mut c_void,
    focused: *mut c_void,
    pressed: *mut c_void,
    rect: UiRect,
    form: *mut c_void,
    index: u32,
    border: u32,
) {
    // SAFETY: `ctl` is freshly allocated
    unsafe {
        init_head::<T>(
            ctl.cast(),
            addr_of_mut!((*ctl).head),
            UIControlType::kControlTypeButton,
            id,
            rect,
            form,
            index,
            border,
            1,
        );
        (*ctl).rust = Some(ee_ui_button_new(ctl.cast(), Some(ee_ui_button_host), normal, focused, pressed));
        (*ctl).head.fields.mControlKind = EeUiControlKind::Button;
    }
}

#[allow(clippy::too_many_arguments)]
unsafe fn init_label_in_place<T>(
    ctl: *mut RustControlObj<EeUiLabel>,
    text_cstr: *const c_char,
    font: *mut c_void,
    id: u32,
    rect: UiRect,
    form: *mut c_void,
    label_type: u32,
    index: u32,
    border: u32,
) {
    let mut rf = rect_floats(rect);
    let mut zero = [0.0f32; 4];
    // SAFETY: `ctl` is freshly allocated
    unsafe {
        init_head::<T>(
            ctl.cast(),
            addr_of_mut!((*ctl).head),
            UIControlType::kControlTypeTextLabel,
            id,
            rect,
            form,
            index,
            border,
            0,
        );
        let label = ee_ui_label_new(ctl.cast(), Some(ee_ui_label_host), rf.as_mut_ptr(), font, label_type, border);
        (*ctl).head.fields.mControlKind = EeUiControlKind::TextLabel;
        ee_ui_label_call(&label, EeUiLabelCall::Init, text_cstr as isize, 0, zero.as_mut_ptr());
        (*ctl).rust = Some(label);
    }
}

/// A string list box control set up in place.
///
/// # Safety
/// `ctl` is freshly allocated; `form` and `font` are live.
#[allow(clippy::too_many_arguments)]
pub unsafe fn init_lbstring_in_place<T>(
    ctl: *mut RustLBString,
    id: u32,
    strings_vec: *const c_void,
    font: *mut c_void,
    auto_select: bool,
    rect: UiRect,
    form: *mut c_void,
    index: u32,
    border: u32,
    kind: EeUiListKind,
) {
    // SAFETY: `ctl` is freshly allocated; `font` is a live `GEFont*`
    unsafe {
        init_head::<T>(
            ctl.cast(),
            addr_of_mut!((*ctl).head),
            UIControlType::kControlTypeListBox,
            id,
            rect,
            form,
            index,
            border,
            0,
        );
        let (data_ptr, count) = CppWideVec::slice_parts(strings_vec);
        let line_height = (ee_ge_font_value(counted(font as usize), EeGeFontValue::Height) + 1) as u32;
        let rust = ee_ui_list_new(
            ctl.cast(),
            Some(ee_ui_list_host),
            &WSTRING_LINE_OPS,
            data_ptr,
            count,
            size_of::<CppUWideString>(),
            line_height,
            auto_select,
            border,
        );
        ptr::write(addr_of_mut!((*ctl).rust), Some(rust.clone()));
        ptr::write(addr_of_mut!((*ctl).data), RustLinesView { list: Some(rust.clone()), which: 0 });
        ptr::write(addr_of_mut!((*ctl).copy), RustLinesView { list: Some(rust.clone()), which: 1 });
        (*ctl).head.fields.mControlKind = ee_ui_list_control_kind(kind);
        ee_ui_list_call(&rust, EeUiListCall::CheckScrollBar, 0, 0, ptr::null_mut());
        ee_ui_list_set_kind(&rust, kind);
        (*ctl).text = ee_ui_list_new_text(&rust, font);
        (*ctl).copied_text = ee_ui_list_new_text(&rust, font);
    }
}

// ---- Public makers ----

/// Constructs a Rust-allocated `UIListBox<T>` (any custom line type `T` with `ops` and `line_size`).
///
/// # Safety
/// `form` is a live `UIForm*`; `ops` is `'static` or outlives the list; `data` points to `count` contiguous `T`s
/// (or is null when `count == 0`).
/// cbindgen:ignore
#[allow(clippy::too_many_arguments)]
pub unsafe fn ee_ui_make_list_box_raw(
    id: u32,
    ops: *const EeUiLineOps,
    data: *const c_void,
    count: usize,
    line_size: usize,
    line_height: u32,
    auto_select: bool,
    rect: UiRect,
    form: *mut c_void,
    index: u32,
    border: u32,
    kind: EeUiListKind,
) -> *mut c_void {
    // SAFETY: zero-init before in-place construction; `form` is live
    unsafe {
        let ctl = Box::into_raw(Box::new(RustListBox {
            head: core::mem::zeroed(),
            rust: None,
            data: RustLinesView { list: None, which: 0 },
            copy: RustLinesView { list: None, which: 1 },
        }));
        init_head::<RustListBox>(
            ctl.cast(),
            addr_of_mut!((*ctl).head),
            UIControlType::kControlTypeListBox,
            id,
            rect,
            form,
            index,
            border,
            0,
        );
        let rust = ee_ui_list_new(
            ctl.cast(),
            Some(ee_ui_list_host),
            ops,
            data,
            count,
            line_size,
            line_height,
            auto_select,
            border,
        );
        (*ctl).rust = Some(rust.clone());
        (*ctl).data = RustLinesView { list: Some(rust.clone()), which: 0 };
        (*ctl).copy = RustLinesView { list: Some(rust.clone()), which: 1 };
        (*ctl).head.fields.mControlKind = ee_ui_list_control_kind(kind);
        ee_ui_list_call(&rust, EeUiListCall::CheckScrollBar, 0, 0, ptr::null_mut());
        ee_ui_list_set_kind(&rust, kind);
        ctl.cast()
    }
}

/// Constructs a Rust-allocated `UIGraph` (line graph or post-game summary graph).
///
/// # Safety
/// `form` is a live `UIForm*`.
#[allow(clippy::too_many_arguments)]
pub unsafe fn make_graph(
    id: u32,
    rect: UiRect,
    form: *mut c_void,
    index: u32,
    border: u32,
    kind: EeUiGraphKind,
    format: EeUiGraphFormatFn,
) -> *mut c_void {
    // SAFETY: `ctl` is freshly allocated and its zeroed head initialized immediately below
    unsafe {
        let ctl = Box::into_raw(Box::new(RustControlObj::<EeUiGraph> { head: core::mem::zeroed(), rust: None }));
        init_head::<RustControlObj<EeUiGraph>>(
            ctl.cast(),
            addr_of_mut!((*ctl).head),
            UIControlType::kControlTypeGraph,
            id,
            rect,
            form,
            index,
            border,
            0,
        );
        (*ctl).head.fields.mControlKind = EeUiControlKind::Graph;
        (*ctl).rust = Some(ee_ui_graph_new(ctl.cast(), Some(ee_ui_graph_host), kind, format));
        ctl.cast()
    }
}

/// Constructs a Rust-allocated `UITriStateCheckBox`.
///
/// # Safety
/// `text` is a live `UWideString*`, `font` is a live `GEFont*`, `form` is a live `UIForm*`.
#[allow(clippy::too_many_arguments)]
pub unsafe fn make_tristate(
    id: u32,
    text: *const c_void,
    font: *mut c_void,
    rect: UiRect,
    form: *mut c_void,
    index: u32,
    border: u32,
) -> *mut c_void {
    // SAFETY: `ctl` is freshly allocated and its zeroed head initialized immediately below
    unsafe {
        let ctl = Box::into_raw(Box::new(RustControlObj::<EeUiButton> { head: core::mem::zeroed(), rust: None }));
        let normal = manager_bitmap(form, 11);
        let pressed = manager_bitmap(form, 12);
        let box_rect = ee_ui_button_box_rect(rect, false);
        init_button_in_place::<RustControlObj<EeUiButton>>(
            ctl,
            id,
            normal,
            ptr::null_mut(),
            pressed,
            box_rect,
            form,
            index,
            border,
        );
        (*ctl).head.fields.mControlKind = EeUiControlKind::TriStateCheckBox;
        let mut f = [rect.height(), 0.0, 0.0, 0.0];
        if let Some(ref b) = (*ctl).rust {
            ee_ui_button_call(b, EeUiButtonCall::TriInit, text as isize, font as isize, f.as_mut_ptr());
        }
        ctl.cast()
    }
}

/// Constructs any of the 18 toolkit `UIControl` kinds described by `m` (`TblMake`).
///
/// # Safety
/// `m` holds valid pointers (`form`, `font`, `text`, `strings`, bitmaps) for `m.kind`.
pub unsafe fn make_control(m: &EeUiTableMake) -> *mut c_void {
    let form = m.form as *mut c_void;
    let font = m.font as *mut c_void;
    let normal = m.normal as *mut c_void;
    let focused = m.focused as *mut c_void;
    let pressed = m.pressed as *mut c_void;
    let rect = m.rect;
    // SAFETY: every arm mirrors its C++ constructor's exact base-init chain
    unsafe {
        match m.kind {
            K::Bitmap => {
                let ctl = Box::into_raw(Box::new(core::mem::zeroed::<RustControlBitmap>()));
                init_head::<RustControlBitmap>(
                    ctl.cast(),
                    addr_of_mut!((*ctl).head),
                    UIControlType::kControlTypeBitmap,
                    m.id,
                    rect,
                    form,
                    m.index,
                    0,
                    0,
                );
                (*ctl).head.fields.mControlKind = EeUiControlKind::Bitmap;
                (*ctl).head.fields.mKindRecord = addr_of_mut!((*ctl).bitmap).cast();
                ee_ui_bitmap_call(
                    &mut *addr_of_mut!((*ctl).bitmap),
                    Some(rust_bitmap_op),
                    EeUiBitmapCall::Init,
                    m.normal,
                );
                ctl.cast()
            }
            K::Button | K::DualButton => {
                let ctl =
                    Box::into_raw(Box::new(RustControlObj::<EeUiButton> { head: core::mem::zeroed(), rust: None }));
                init_button_in_place::<RustControlObj<EeUiButton>>(
                    ctl, m.id, normal, focused, pressed, rect, form, m.index, m.border,
                );
                ctl.cast()
            }
            K::ScalableButton => {
                let ctl =
                    Box::into_raw(Box::new(RustControlObj::<EeUiButton> { head: core::mem::zeroed(), rust: None }));
                init_button_in_place::<RustControlObj<EeUiButton>>(
                    ctl, m.id, normal, focused, pressed, rect, form, m.index, 0,
                );
                ctl.cast()
            }
            K::BlinkingButton => {
                let ctl =
                    Box::into_raw(Box::new(RustControlObj::<EeUiButton> { head: core::mem::zeroed(), rust: None }));
                init_button_in_place::<RustControlObj<EeUiButton>>(
                    ctl, m.id, normal, focused, pressed, rect, form, m.index, m.border,
                );
                (*ctl).head.fields.mControlKind = EeUiControlKind::BlinkingButton;
                let mut f = [0.0f32; 4];
                if let Some(ref b) = (*ctl).rust {
                    ee_ui_button_call(b, EeUiButtonCall::BlinkInit, m.blink_rate as isize, 0, f.as_mut_ptr());
                }
                ctl.cast()
            }
            K::CheckBox => {
                let ctl =
                    Box::into_raw(Box::new(RustControlObj::<EeUiButton> { head: core::mem::zeroed(), rust: None }));
                let chk_off = manager_bitmap(form, 11);
                let chk_down = manager_bitmap(form, 12);
                let box_rect = ee_ui_button_box_rect(rect, m.flag_a);
                init_button_in_place::<RustControlObj<EeUiButton>>(
                    ctl,
                    m.id,
                    chk_off,
                    ptr::null_mut(),
                    chk_down,
                    box_rect,
                    form,
                    m.index,
                    m.border,
                );
                (*ctl).head.fields.mControlKind = EeUiControlKind::CheckBox;
                let mut f = [rect.height(), if m.flag_a { 1.0 } else { 0.0 }, 0.0, 0.0];
                if let Some(ref b) = (*ctl).rust {
                    ee_ui_button_call(b, EeUiButtonCall::CheckInit, m.text, m.font, f.as_mut_ptr());
                }
                ctl.cast()
            }
            K::RadioButton => {
                let ctl =
                    Box::into_raw(Box::new(RustControlObj::<EeUiButton> { head: core::mem::zeroed(), rust: None }));
                let rad_off = manager_bitmap(form, 17);
                let rad_down = manager_bitmap(form, 18);
                let box_rect = ee_ui_button_box_rect(rect, m.flag_c);
                init_button_in_place::<RustControlObj<EeUiButton>>(
                    ctl,
                    m.id,
                    rad_off,
                    ptr::null_mut(),
                    rad_down,
                    box_rect,
                    form,
                    m.index,
                    m.border,
                );
                (*ctl).head.fields.mControlKind = EeUiControlKind::RadioButton;
                let mut f = [
                    rect.height(),
                    if m.flag_a { 1.0 } else { 0.0 },
                    if m.flag_b { 1.0 } else { 0.0 },
                    if m.flag_c { 1.0 } else { 0.0 },
                ];
                if let Some(ref b) = (*ctl).rust {
                    ee_ui_button_call(b, EeUiButtonCall::RadioInit, m.text, m.font, f.as_mut_ptr());
                }
                ctl.cast()
            }
            K::ComboBox => {
                let ctl =
                    Box::into_raw(Box::new(RustControlObj::<EeUiCombo> { head: core::mem::zeroed(), rust: None }));
                init_head::<RustControlObj<EeUiCombo>>(
                    ctl.cast(),
                    addr_of_mut!((*ctl).head),
                    UIControlType::kControlTypeComboBox,
                    m.id,
                    rect,
                    form,
                    m.index,
                    0,
                    0,
                );
                (*ctl).head.fields.mControlKind = EeUiControlKind::ComboBox;
                (*ctl).rust = ee_ui_combo_construct(
                    ctl.cast(),
                    m.style as u32,
                    m.strings as *const c_void,
                    font,
                    &rect,
                    m.list_height as u32,
                    form,
                    m.max_chars as u32,
                    m.border,
                );
                ctl.cast()
            }
            K::FileComboBox => {
                let ctl = Box::into_raw(Box::new(RustFileComboBox {
                    head: core::mem::zeroed(),
                    combo: None,
                    file_list: None,
                }));
                let tl = rect.top_left();
                let combo_rect = UiRect::new(tl.x, tl.y, tl.x + m.length, tl.y + 20.0);
                init_head::<RustFileComboBox>(
                    ctl.cast(),
                    addr_of_mut!((*ctl).head),
                    UIControlType::kControlTypeComboBox,
                    m.id,
                    combo_rect,
                    form,
                    m.index,
                    0,
                    0,
                );
                (*ctl).head.fields.mControlKind = EeUiControlKind::ComboBox;
                let empty = CppWideVec::EMPTY;
                (*ctl).combo = ee_ui_combo_construct(
                    ctl.cast(),
                    1,
                    (&empty as *const CppWideVec).cast(),
                    font,
                    &combo_rect,
                    m.list_height as u32,
                    form,
                    m.max_chars as u32,
                    m.border,
                );
                (*ctl).head.fields.mControlKind = EeUiControlKind::FileComboBox;
                (*ctl).file_list = Some(ee_ui_file_list_new(ctl.cast(), Some(ee_ui_file_combo_host), true));
                ctl.cast()
            }
            K::EditBox => {
                let ctl = Box::into_raw(Box::new(RustControlObj::<EeUiEdit> { head: core::mem::zeroed(), rust: None }));
                init_head::<RustControlObj<EeUiEdit>>(
                    ctl.cast(),
                    addr_of_mut!((*ctl).head),
                    UIControlType::kControlTypeEditBox,
                    m.id,
                    rect,
                    form,
                    m.index,
                    m.border,
                    0,
                );
                (*ctl).rust = Some(ee_ui_edit_new(
                    ctl.cast(),
                    Some(ee_ui_edit_host),
                    font,
                    m.max_chars as u32,
                    ee_ui_edit_flags(m.flag_a, m.flag_b, m.flag_c),
                    m.border,
                ));
                (*ctl).head.fields.mControlKind = EeUiControlKind::EditBox;
                ctl.cast()
            }
            K::FileListBox => {
                let ctl = Box::into_raw(Box::new(RustFileListBox { base: core::mem::zeroed(), file_list: None }));
                let empty = CppWideVec::EMPTY;
                init_lbstring_in_place::<RustFileListBox>(
                    addr_of_mut!((*ctl).base),
                    m.id,
                    (&empty as *const CppWideVec).cast(),
                    font,
                    false,
                    rect,
                    form,
                    m.index,
                    m.border,
                    EeUiListKind::String,
                );
                (*ctl).base.head.fields.mControlKind = EeUiControlKind::FileListBox;
                (*ctl).file_list = Some(ee_ui_file_list_new(ctl.cast(), Some(ee_ui_file_list_host), false));
                ctl.cast()
            }
            K::LineGraph => make_graph(m.id, rect, form, m.index, m.border, EeUiGraphKind::Line, None),
            K::ListBox => {
                let ctl = Box::into_raw(Box::new(core::mem::zeroed::<RustLBString>()));
                init_lbstring_in_place::<RustLBString>(
                    ctl,
                    m.id,
                    m.strings as *const c_void,
                    font,
                    m.flag_a,
                    rect,
                    form,
                    m.index,
                    m.border,
                    EeUiListKind::String,
                );
                ctl.cast()
            }
            K::ScrollBar => {
                let ctl =
                    Box::into_raw(Box::new(RustControlObj::<EeUiScrollBar> { head: core::mem::zeroed(), rust: None }));
                let tl = rect.top_left();
                let layout = ee_ui_scroll_bar_layout(UiPoint { x: tl.x, y: tl.y }, m.length, m.style as u32);
                init_head::<RustControlObj<EeUiScrollBar>>(
                    ctl.cast(),
                    addr_of_mut!((*ctl).head),
                    UIControlType::kControlTypeScrollBar,
                    m.id,
                    layout.rect,
                    form,
                    m.index,
                    0,
                    0,
                );
                let mut f = [tl.x, tl.y, m.length, 0.0];
                (*ctl).rust = Some(ee_ui_scroll_bar_new(
                    ctl.cast(),
                    Some(ee_ui_scroll_bar_host),
                    f.as_mut_ptr(),
                    m.style as u32,
                    m.border,
                ));
                (*ctl).head.fields.mControlKind = EeUiControlKind::ScrollBar;
                ctl.cast()
            }
            K::ScrollingLabel => {
                let ctl =
                    Box::into_raw(Box::new(RustControlObj::<EeUiLabel> { head: core::mem::zeroed(), rust: None }));
                let cstr = wstr_text(m.text as usize);
                init_label_in_place::<RustControlObj<EeUiLabel>>(
                    ctl, cstr, font, m.id, rect, form, 1, m.index, m.border,
                );
                (*ctl).head.fields.mControlKind = EeUiControlKind::TLScrolling;
                let mut zero = [0.0f32; 4];
                if let Some(ref l) = (*ctl).rust {
                    ee_ui_label_call(l, EeUiLabelCall::ScrollInit, m.font, 0, zero.as_mut_ptr());
                }
                ctl.cast()
            }
            K::Slider => {
                let ctl =
                    Box::into_raw(Box::new(RustControlObj::<EeUiSlider> { head: core::mem::zeroed(), rust: None }));
                init_head::<RustControlObj<EeUiSlider>>(
                    ctl.cast(),
                    addr_of_mut!((*ctl).head),
                    UIControlType::kControlTypeSlider,
                    m.id,
                    rect,
                    form,
                    m.index,
                    m.border,
                    0,
                );
                (*ctl).head.fields.mControlKind = EeUiControlKind::Slider;
                (*ctl).rust = Some(ee_ui_slider_new(ctl.cast(), Some(ee_ui_slider_host), m.style as u32));
                ctl.cast()
            }
            K::StatusBar => {
                let ctl =
                    Box::into_raw(Box::new(RustControlObj::<EeUiStatusBar> { head: core::mem::zeroed(), rust: None }));
                init_head::<RustControlObj<EeUiStatusBar>>(
                    ctl.cast(),
                    addr_of_mut!((*ctl).head),
                    UIControlType::kControlTypeStatusBar,
                    m.id,
                    rect,
                    form,
                    m.index,
                    m.border,
                    0,
                );
                (*ctl).head.fields.mControlKind = EeUiControlKind::StatusBar;
                (*ctl).rust = Some(ee_ui_status_bar_new(ctl.cast(), Some(ee_ui_status_bar_host), m.border));
                ctl.cast()
            }
            K::TextLabel => {
                let ctl =
                    Box::into_raw(Box::new(RustControlObj::<EeUiLabel> { head: core::mem::zeroed(), rust: None }));
                let cstr = if m.text != 0 { wstr_text(m.text as usize) } else { m.chars };
                init_label_in_place::<RustControlObj<EeUiLabel>>(
                    ctl,
                    cstr,
                    font,
                    m.id,
                    rect,
                    form,
                    m.style as u32,
                    m.index,
                    m.border,
                );
                ctl.cast()
            }
        }
    }
}

/// Host op `DeletePart` (shared by `form` and `part` tables): frees Rust-allocated controls directly in Rust.
///
/// # Safety
/// `a` is NULL or a live `UIControl*` not used again.
pub(crate) fn delete_part(_o: *mut c_void, a: isize, _b: isize, _c: isize, _d: isize, _f: &mut [f32]) -> isize {
    // SAFETY: every `UIControl` in the game is Rust-allocated (`mRustFree` is set)
    let _ = unsafe { delete_control_rust(a as *mut c_void) };
    0
}

// ---- Rust-allocated UIHotKey ----

/// `new UIHotKey`.
pub fn hot_key_new() -> *mut c_void {
    EeUiHotKey::create(Some(ee_ui_hotkey_host))
}

/// `new UIHotKey(form, *other)`.
pub fn hot_key_copy(form: *mut c_void, other: *const c_void) -> *mut c_void {
    match crate::direct::hotkey(other as *mut c_void) {
        Some(src) => EeUiHotKey::create_copy(Some(ee_ui_hotkey_host), &src, form),
        None => EeUiHotKey::create(Some(ee_ui_hotkey_host)),
    }
}

/// `delete (UIHotKey*)key`.
pub fn hot_key_delete(key: *mut c_void) {
    EeUiHotKey::destroy(key);
}

pub(crate) fn form_hot_key_copy(o: *mut c_void, a: isize, _b: isize, _c: isize, _d: isize, _f: &mut [f32]) -> isize {
    hot_key_copy(o, a as *const c_void) as isize
}

pub(crate) fn form_hot_key_delete(_o: *mut c_void, a: isize, _b: isize, _c: isize, _d: isize, _f: &mut [f32]) -> isize {
    hot_key_delete(a as *mut c_void);
    0
}

// ---- Rust-allocated std::vector<UWideString> layout (UIControlsTable strings) ----

#[repr(C)]
struct RustWideVec {
    begin: *mut CppUWideString,
    end: *mut CppUWideString,
    cap: *mut CppUWideString,
}

impl RustWideVec {
    unsafe fn with_vec<R>(&mut self, f: impl FnOnce(&mut Vec<CppUWideString>) -> R) -> R {
        let (len, cap) = if self.begin.is_null() {
            (0, 0)
        } else {
            let elem = size_of::<CppUWideString>();
            ((self.end as usize - self.begin as usize) / elem, (self.cap as usize - self.begin as usize) / elem)
        };
        let mut v = if cap == 0 {
            Vec::new()
        } else {
            // SAFETY: `begin/len/cap` came from a Rust `Vec<CppUWideString>`
            unsafe { Vec::from_raw_parts(self.begin, len, cap) }
        };
        let out = f(&mut v);
        let mut v = core::mem::ManuallyDrop::new(v);
        if v.capacity() == 0 {
            self.begin = ptr::null_mut();
            self.end = ptr::null_mut();
            self.cap = ptr::null_mut();
        } else {
            let p = v.as_mut_ptr();
            // SAFETY: `len <= cap` within allocation
            unsafe {
                self.begin = p;
                self.end = p.add(v.len());
                self.cap = p.add(v.capacity());
            }
        }
        out
    }

    unsafe fn clear_elems(&mut self) {
        // SAFETY: `self` owns its elements
        unsafe {
            self.with_vec(|v| {
                for s in v.drain(..) {
                    ee_uwstring_delete(s.rec);
                }
            });
        }
    }
}

/// Allocates an empty `RustWideVec` (binary-compatible with `const std::vector<UWideString>&`).
pub fn strings_new() -> usize {
    Box::into_raw(Box::new(RustWideVec { begin: ptr::null_mut(), end: ptr::null_mut(), cap: ptr::null_mut() })) as usize
}

/// Clears all strings in a `RustWideVec`.
pub fn strings_clear(strings: usize) {
    if strings != 0 {
        // SAFETY: live `RustWideVec`
        unsafe { (*(strings as *mut RustWideVec)).clear_elems() };
    }
}

/// Resizes a `RustWideVec` to `count` elements.
pub(crate) fn strings_resize(strings: usize, count: u32) {
    let target = count as usize;
    // SAFETY: live `RustWideVec`
    unsafe {
        (*(strings as *mut RustWideVec)).with_vec(|v| {
            while v.len() > target {
                if let Some(s) = v.pop() {
                    ee_uwstring_delete(s.rec);
                }
            }
            while v.len() < target {
                v.push(CppUWideString { rec: ee_uwstring_new() });
            }
        });
    }
}

/// Returns the number of strings in a `RustWideVec`.
pub(crate) fn strings_count(strings: usize) -> u32 {
    if strings == 0 {
        return 0;
    }
    // SAFETY: live `RustWideVec`
    unsafe {
        let v = &*(strings as *const RustWideVec);
        if v.begin.is_null() {
            0
        } else {
            ((v.end as usize - v.begin as usize) / size_of::<CppUWideString>()) as u32
        }
    }
}

/// Loads string `id` from manager `m`'s string table into `strings[index]`.
pub(crate) fn mgr_string_at(m: usize, id: i32, strings: usize, index: u32) {
    // SAFETY: live `RustWideVec` with `index < len`
    unsafe {
        let v = &*(strings as *const RustWideVec);
        let elem = v.begin.add(index as usize);
        crate::lle_cpp::own::mgr_string(m, id as u32, elem as usize);
    }
}

/// `static_cast<UIFileListBox*>(control)->AddValidExtension(strings[index])`.
pub fn file_list_add_extension(control: usize, strings: usize, index: u32) {
    // SAFETY: live `RustWideVec` with `index < len`, live `UIFileListBox`
    unsafe {
        let v = &*(strings as *const RustWideVec);
        let elem = v.begin.add(index as usize);
        let text = ee_uwstring_text((*elem).rec);
        if let Some(fl) = direct::get_ref::<EeUiFileList>(direct::Kind::FileList, control as Cpp) {
            ee_ui_file_list_call(&fl, EeUiFileListCall::AddExtension, text as isize);
        }
    }
}

/// Deletes a `RustWideVec` allocated by [`strings_new`].
pub(crate) fn tbl_strings_delete(_o: *mut c_void, a: isize, _b: isize, _c: isize, _d: isize, _f: &mut [f32]) -> isize {
    if a != 0 {
        // SAFETY: `a` was allocated by `strings_new`
        unsafe {
            let mut boxed = Box::from_raw(a as *mut RustWideVec);
            boxed.clear_elems();
            boxed.with_vec(|v| {
                v.shrink_to_fit();
            });
        }
    }
    0
}
