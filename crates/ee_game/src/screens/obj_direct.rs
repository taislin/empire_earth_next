//! The UI thread's host calls on objects Rust already owns (LLE/UI lane, round 4 fork E): the calls of
//! [`Cpp`](crate::screens::game_cpp::Cpp) marked `= obj_direct::name` in game_cpp.rs. Each was a one-statement C++
//! shim of `EEUserInterface.cpp` or `EEScreens.cpp` whose statement landed on a Rust object:
//!
//! - a toolkit control's record (`GetRectangle()`, `GetWidth()`, `GetBorderThickness()`, `GetMouseLocation()` through
//!   its form, the base classes' qualified `UIControl::` / `UIButton::` members) or one of its non-virtual forwarders,
//!   reached through [`ee_ui::direct`] from the C++ pointer;
//! - a virtual whose only overrides are the toolkit's (`SetBgOpacity`, `SetBgColor`: `direct::control_set_bg`) or a
//!   game class's Rust body (`EEUIBUpgrade::SetDirty`, `CopyData`, `DrawTextA`: hud_bodies.rs);
//! - a Graphics Engine object whose state is its Rust object (`GEText`, `GEBitmap`, `GETexture`, `GEWindow`: the
//!   C++ object holds it, read in place by ee_render's `cppobj`), its member pointer read from the game class's
//!   Rust record (uit_direct.rs `with_rec!`).
//!
//! The logic over `Cpp` and its tests on the recording fake are unchanged; only the FFI implementation of these
//! calls is. As the toolkit's direct calls do, an unknown or NULL object answers 0 (or does nothing) where the C++
//! would have crashed.

// (`c_ulong` is `u32` on Windows and `u64` on LP64: the casts between it and the calls' numbers stay)
#![allow(clippy::unnecessary_cast)]
#![cfg_attr(test, allow(dead_code))]

use ee_base::math::types::{Ge2DPoint, GeRectangle};
use ee_render::ge::bmpobj::{ee_ge_bmp_set_location, EeGeBitmap};
use ee_render::ge::cppobj;
use ee_render::ge::smallobj::{
    ee_ge_text_color, ee_ge_text_location, ee_ge_text_set_alignment, ee_ge_text_set_transparent, ee_ge_win_os,
    ee_ge_win_size, text_set_c_string, EeGeText, EeGeWin,
};
use ee_ui::buttonobj::EeUiButtonCall as B;
use ee_ui::controlobj::{EeUiControlCall as C, EeUiControlFields};
use ee_ui::direct::{self, Cpp};
use ee_ui::formobj::EeUiFormCall as F;
use ee_ui::labelobj::EeUiLabelCall as L;
use ee_ui::rect::{um_floor, UiRect};
use ee_ui::statusobj::EeUiStatusBarCall as S;
use ee_ui::tableobj::{EeUiTableKind as K, EeUiTableMake as Make};

use crate::screens::game_cpp::EeScreensShimText;
use crate::screens::hud_direct::CppWide;
use crate::screens::hud_fields::{
    EeScreensAttributeFields as AttF, EeScreensPortraitFields as PtF, EeScreensStatusBarFields as SbaF,
};
use crate::screens::scratch::{ee_screens_scratch, EeScreensScratch};
use crate::screens::uit_direct::with_rec;

/// `kTextAlignRight` (gestate.h).
const TEXT_ALIGN_RIGHT: u32 = 2;

fn ui(p: usize) -> Cpp {
    p as Cpp
}

// ---- a control's record (`UIControl`'s inline members)

/// A field of the control's record, `default` for an unknown control.
fn ctl<R>(c: usize, default: R, read: impl FnOnce(&mut EeUiControlFields) -> R) -> R {
    direct::with_fields(ui(c), read).unwrap_or(default)
}

/// `GetRectangle()` (zeros for an unknown control).
fn rect(c: usize) -> UiRect {
    ctl(c, UiRect::default(), |r| r.mRectangle)
}

/// `GetWidth()`: `UMFloor(GetRectangle().GetWidth() + 1.0f)` as an unsigned long.
fn width(c: usize) -> u32 {
    let r = rect(c);
    um_floor(r.right - r.left + 1.0) as u32
}

/// `GetHeight()`: `UMFloor(bottom - top + 1.0f)` as an unsigned long.
fn height(c: usize) -> u32 {
    let r = rect(c);
    um_floor(r.bottom - r.top + 1.0) as u32
}

/// `GetForm()`.
fn form(c: usize) -> Cpp {
    ctl(c, core::ptr::null_mut(), |r| r.mForm)
}

/// The form's `GetMouseLocation()` (the Rust form's point), (0, 0) for none.
fn form_mouse(form: Cpp) -> (f32, f32) {
    let p = direct::form_call(form, F::MouseLocation, 0, 0) as *const f32;
    if p.is_null() {
        return (0.0, 0.0);
    }
    // SAFETY: the Rust form's GE2DPoint (two floats), live with the form
    unsafe { (*p, *p.add(1)) }
}

/// The control's `GetMouseLocation()` (its form's).
fn mouse(c: usize) -> (f32, f32) {
    form_mouse(form(c))
}

/// `GERectangle::Contains(point)` (edges included).
fn contains(r: &UiRect, (x, y): (f32, f32)) -> bool {
    x >= r.left && x <= r.right && y >= r.top && y <= r.bottom
}

/// `GetBorderThickness()`.
fn border(c: usize) -> u32 {
    ctl(c, 0, |r| r.mBorderThickness)
}

/// `UIControl::DrawTextA()`: the draw count less one, `kErrorOK`.
fn control_draw_text(c: usize) -> i64 {
    ctl(c, (), |r| r.mDrawCount = r.mDrawCount.wrapping_sub(1));
    0
}

/// The form's `DrawClippedText(rectangle, text, control)` (`(left, top, right, bottom)`), its `long`.
fn draw_clipped(form: Cpp, (left, top, right, bottom): (f32, f32, f32, f32), text: usize, control: usize) -> i32 {
    let mut f = [bottom, left, right, top];
    direct::form_call_f(form, F::DrawClippedText, text as isize, control as isize, &mut f) as i32
}

/// A `long` answer of a toolkit call (`(long)Call(...)`) widened as the shim's `int64_t`.
fn long(v: Option<isize>) -> i64 {
    v.unwrap_or(0) as i32 as i64
}

// ---- GEText (its only member is its Rust object)

fn text(t: usize) -> *mut EeGeText {
    // SAFETY: a GEText* or NULL (the C++ asserts the layout)
    unsafe { cppobj::plain::<EeGeText>(t) }
}

/// `text->SetLocation(x, y)`.
fn text_at(t: usize, x: f32, y: f32) {
    let p = text(t);
    if !p.is_null() {
        // SAFETY: a live text's location
        unsafe { *ee_ge_text_location(p) = Ge2DPoint { x, y } };
    }
}

/// `text->GetLocation()`, (0, 0) for none.
fn text_location(t: usize) -> (f32, f32) {
    let p = text(t);
    if p.is_null() {
        return (0.0, 0.0);
    }
    // SAFETY: a live text's location
    let l = unsafe { *ee_ge_text_location(p) };
    (l.x, l.y)
}

/// `text->SetFgColor(GEColor(red, green, blue))`.
fn text_fg(t: usize, rgb: [f32; 3]) {
    let p = text(t);
    if !p.is_null() {
        // SAFETY: a live text's three colour floats
        unsafe { *(ee_ge_text_color(p, true) as *mut [f32; 3]) = rgb };
    }
}

/// `text->SetIsTransparent(true)`.
fn text_transparent(t: usize) {
    let p = text(t);
    if !p.is_null() {
        // SAFETY: a live text
        unsafe { ee_ge_text_set_transparent(p, true) };
    }
}

/// `text->SetText(EEShimText(text))`: a `UWideString` of the bytes cut at their first NUL.
fn text_set(t: usize, s: EeScreensShimText) {
    let p = text(t);
    if p.is_null() {
        return;
    }
    let bytes: &[u8] = if s.len == 0 || s.ptr.is_null() {
        &[]
    } else {
        // SAFETY: the call's text, live for the call
        unsafe { core::slice::from_raw_parts(s.ptr, s.len) }
    };
    let c = direct::c_text(bytes);
    // SAFETY: a live text; `c` NUL-terminated
    unsafe { text_set_c_string(p, c.as_ptr().cast::<core::ffi::c_char>()) };
}

// ---- GEBitmap (reference-counted: the vtable, the count, then its Rust object)

fn bitmap(b: usize) -> *mut EeGeBitmap {
    // SAFETY: a GEBitmap* or NULL (the C++ asserts the layout)
    unsafe { cppobj::counted::<EeGeBitmap>(b) }
}

/// `bitmap->SetLocation(GE2DPoint(x, y))`.
fn bitmap_at(b: usize, x: f32, y: f32) {
    let p = bitmap(b);
    if !p.is_null() {
        // SAFETY: a live bitmap
        unsafe { ee_ge_bmp_set_location(p, &Ge2DPoint { x, y }) };
    }
}

// ---- the game window (`gGameWindow`, a GEWindow: its only member is its Rust object)

fn window() -> *mut EeGeWin {
    // SAFETY: the global is the game window or NULL
    unsafe { cppobj::plain::<EeGeWin>(crate::gamecpp::globals::get!(gGameWindow) as usize) }
}

/// `gGameWindow->GetWidth()` (`height` false) / `GetHeight()`, 0 before the window.
pub(crate) fn window_size(height: bool) -> u32 {
    let w = window();
    if w.is_null() {
        return 0;
    }
    // SAFETY: the live window
    unsafe { ee_ge_win_size(w, height) }
}

pub(crate) fn gb_window_width() -> f32 {
    window_size(false) as f32
}
pub(crate) fn gb_window_height() -> f32 {
    window_size(true) as f32
}
pub(crate) fn dlg_window_width() -> f32 {
    window_size(false) as f32
}
pub(crate) fn dlg_window_height() -> f32 {
    window_size(true) as f32
}
pub(crate) fn mm_window_width() -> u32 {
    window_size(false) as u32
}
pub(crate) fn mm_window_height() -> u32 {
    window_size(true) as u32
}
pub(crate) fn game_window_width() -> u32 {
    window_size(false) as u32
}
pub(crate) fn game_window_height() -> u32 {
    window_size(true) as u32
}
/// `gGameWindow`.
pub(crate) fn game_window() -> usize {
    crate::gamecpp::globals::get!(gGameWindow) as usize
}
/// `gGameWindow != NULL`.
pub(crate) fn ui_has_window() -> bool {
    game_window() != 0
}
/// `window->GetOSRepresentation()`.
pub(crate) fn game_window_os(w: usize) -> usize {
    // SAFETY: a GEWindow* or NULL
    let p = unsafe { cppobj::plain::<EeGeWin>(w) };
    if p.is_null() {
        return 0;
    }
    // SAFETY: a live window
    unsafe { ee_ge_win_os(p) as usize }
}

// ---- the status bar's (`SBA(bar)`, an EEUIFMGStatusBar: an improvement button with its record)

/// `SBAR(rect)`: a GERectangle the caller holds.
fn ge_rect(r: usize) -> GeRectangle {
    if r == 0 {
        return GeRectangle { bottom: 0.0, left: 0.0, right: 0.0, top: 0.0 };
    }
    // SAFETY: the shim's contract: a live GERectangle (bottom, left, right, top)
    unsafe { *(r as *const GeRectangle) }
}

macro_rules! sba {
    ($bar:expr, |$r:ident| $e:expr) => {
        with_rec!($bar, StatusBar, SbaF, |$r| $e)
    };
}

/// `SBA(bar)->*kSBAValues[which]`: `mValue`, `mValue2`.
fn sba_value(bar: usize, which: u32) -> usize {
    sba!(bar, |r| if which == 0 { r.mValue } else { r.mValue2 }) as usize
}
fn sba_bar(bar: usize) -> usize {
    sba!(bar, |r| r.mBar) as usize
}
fn sba_count(bar: usize) -> usize {
    sba!(bar, |r| r.mCount) as usize
}

pub(crate) fn sba_border(bar: usize) -> f32 {
    border(bar) as f32
}
pub(crate) fn sba_rect_left(r: usize) -> f32 {
    ge_rect(r).left
}
pub(crate) fn sba_rect_top(r: usize) -> f32 {
    ge_rect(r).top
}
pub(crate) fn sba_rect_right(r: usize) -> f32 {
    ge_rect(r).right
}
pub(crate) fn sba_rect_bottom(r: usize) -> f32 {
    ge_rect(r).bottom
}
pub(crate) fn sba_rect_width(r: usize) -> f32 {
    let r = ge_rect(r);
    r.right - r.left
}
pub(crate) fn sba_rect_height(r: usize) -> f32 {
    let r = ge_rect(r);
    r.bottom - r.top
}
/// `mBar->SetStatusBarColor(GEColor(0, 1, 0))`.
pub(crate) fn sba_bar_green(bar: usize) {
    let mut f = [0.0, 1.0, 0.0, 0.0];
    direct::status_call(ui(sba_bar(bar)), S::SetStatusBarColor, 0, 0, &mut f);
}
/// `mBar->SetBgColor(GEColor(0.5, 0.5, 0.5))`.
pub(crate) fn sba_bar_grey(bar: usize) {
    direct::control_set_bg(ui(sba_bar(bar)), true, [0.5, 0.5, 0.5, 0.0]);
}
/// `mBar->SetBgOpacity(1.0f)`.
pub(crate) fn sba_bar_opaque(bar: usize) {
    direct::control_set_bg(ui(sba_bar(bar)), false, [1.0, 0.0, 0.0, 0.0]);
}
pub(crate) fn sba_bar_top(bar: usize) -> f32 {
    rect(sba_bar(bar)).top
}
pub(crate) fn sba_bar_bottom(bar: usize) -> f32 {
    rect(sba_bar(bar)).bottom
}
/// `SBAF(form)->GetUseGDIForText()`.
pub(crate) fn sba_form_gdi(form: usize) -> bool {
    direct::form_call(ui(form), F::UseGdiForText, 0, 0) != 0
}
/// The value label's `SetAlignment(kTextAlignRight)`.
pub(crate) fn sba_value_right(bar: usize, which: u32) {
    direct::label_call(ui(sba_value(bar, which)), L::SetAlignment, TEXT_ALIGN_RIGHT as isize, 0);
}
/// The value label's `GetGEText()`.
fn sba_value_text(bar: usize, which: u32) -> usize {
    direct::label_call(ui(sba_value(bar, which)), L::Text, 0, 0).unwrap_or(0) as usize
}
pub(crate) fn sba_value_white(bar: usize, which: u32) {
    text_fg(sba_value_text(bar, which), [1.0, 1.0, 1.0]);
}
pub(crate) fn sba_value_transparent(bar: usize, which: u32) {
    text_transparent(sba_value_text(bar, which));
}
pub(crate) fn sba_left(bar: usize) -> f32 {
    rect(bar).left
}
pub(crate) fn sba_top(bar: usize) -> f32 {
    rect(bar).top
}
pub(crate) fn sba_count_at(bar: usize, x: f32, y: f32) {
    text_at(sba_count(bar), x, y);
}
pub(crate) fn sba_count_white(bar: usize) {
    text_fg(sba_count(bar), [1.0, 1.0, 1.0]);
}
pub(crate) fn sba_count_transparent(bar: usize) {
    text_transparent(sba_count(bar));
}
/// `SetBgColor(GEColor(0, 0, 0))`.
pub(crate) fn sba_black(bar: usize) {
    direct::control_set_bg(ui(bar), true, [0.0; 4]);
}
/// `SetBgOpacity(1.0f)`.
pub(crate) fn sba_bg_opaque(bar: usize) {
    direct::control_set_bg(ui(bar), false, [1.0, 0.0, 0.0, 0.0]);
}
/// `EEUIBUpgrade::CopyData()` (its Rust body).
#[cfg(not(test))]
pub(crate) fn sba_base_copy_data(bar: usize) -> i64 {
    crate::screens::hud_bodies_ffi::ee_screens_upb_copy_data(bar) as i32 as i64
}
pub(crate) fn sba_bar_copy_data(bar: usize) -> i64 {
    long(direct::status_call(ui(sba_bar(bar)), S::CopyData, 0, 0, &mut [0.0; 4]))
}
pub(crate) fn sba_value_copy_data(bar: usize, which: u32) -> i64 {
    long(direct::label_call(ui(sba_value(bar, which)), L::CopyData, 0, 0))
}
pub(crate) fn sba_count_text(bar: usize, t: EeScreensShimText) {
    text_set(sba_count(bar), t);
}
/// `UIButton::DrawPolygons()`.
pub(crate) fn sba_button_draw_polygons(bar: usize) -> i64 {
    long(direct::button_call(ui(bar), B::VirtDrawPolygons, 0, 0))
}
pub(crate) fn sba_bar_draw_polygons(bar: usize) -> i64 {
    long(direct::status_call(ui(sba_bar(bar)), S::DrawPolygons, 0, 0, &mut [0.0; 4]))
}
/// `mIcon->DrawPolygons()` (the bitmap's slot by its kind).
pub(crate) fn sba_icon_draw_polygons(bar: usize) -> i64 {
    let icon = ui(sba!(bar, |r| r.mIcon) as usize);
    ee_ui::ctlslots::slot_long(icon, ee_ui::controlobj::EeUiControlSlot::DrawPolygons) as i32 as i64
}
pub(crate) fn sba_value_draw_polygons(bar: usize, which: u32) -> i64 {
    long(direct::label_call(ui(sba_value(bar, which)), L::DrawPolygons, 0, 0))
}
pub(crate) fn sba_count_x(bar: usize) -> f32 {
    text_location(sba_count(bar)).0
}
pub(crate) fn sba_count_y(bar: usize) -> f32 {
    text_location(sba_count(bar)).1
}
pub(crate) fn sba_width(bar: usize) -> f32 {
    width(bar) as f32
}
pub(crate) fn sba_height(bar: usize) -> f32 {
    height(bar) as f32
}
/// `UIControl::DrawTextA()`.
pub(crate) fn sba_control_draw_text(bar: usize) -> i64 {
    control_draw_text(bar)
}
pub(crate) fn sba_bar_draw_text(bar: usize) -> i64 {
    long(direct::status_call(ui(sba_bar(bar)), S::DrawText, 0, 0, &mut [0.0; 4]))
}
pub(crate) fn sba_value_draw_text(bar: usize, which: u32) -> i64 {
    long(direct::label_call(ui(sba_value(bar, which)), L::DrawText, 0, 0))
}
/// `mValue2->GetText(0).GetLength() > 0`.
pub(crate) fn sba_value2_has_text(bar: usize) -> bool {
    let line = direct::label_call(ui(sba_value(bar, 1)), L::Line, 0, 0).unwrap_or(0) as *const CppWide;
    // SAFETY: the label's line (a UWideString it holds), or NULL
    !line.is_null() && unsafe { (*(*line).rec).length } > 0
}
/// `GetForm()->DrawClippedText(GERectangle(left, top, right, bottom), mCount, this)`.
pub(crate) fn sba_draw_count(bar: usize, left: f32, top: f32, right: f32, bottom: f32) -> i64 {
    draw_clipped(form(bar), (left, top, right, bottom), sba_count(bar), bar) as i64
}

// ---- the attribute's (`ATT(attr)`, an EEUIFMGAttribute: an improvement button with its record)

fn att_text(attr: usize) -> usize {
    with_rec!(attr, Attribute, AttF, |r| r.mLevelText) as usize
}

pub(crate) fn att_text_transparent(attr: usize) {
    text_transparent(att_text(attr));
}
/// `mLevelText->SetFgColor(*color)`.
pub(crate) fn att_text_fg(attr: usize, color: usize) {
    if color != 0 {
        // SAFETY: the shim's contract: a live GEColor (three floats)
        text_fg(att_text(attr), unsafe { *(color as *const [f32; 3]) });
    }
}
pub(crate) fn att_left(attr: usize) -> f32 {
    rect(attr).left
}
pub(crate) fn att_top(attr: usize) -> f32 {
    rect(attr).top
}
pub(crate) fn att_border(attr: usize) -> u32 {
    border(attr) as u32
}
pub(crate) fn att_text_set_location(attr: usize, x: f32, y: f32) {
    text_at(att_text(attr), x, y);
}
/// `EEUIBUpgrade::CopyData()` (its Rust body).
#[cfg(not(test))]
pub(crate) fn att_base_copy_data(attr: usize) -> i64 {
    crate::screens::hud_bodies_ffi::ee_screens_upb_copy_data(attr) as i32 as i64
}
pub(crate) fn att_level_text(attr: usize, t: EeScreensShimText) {
    text_set(att_text(attr), t);
}
pub(crate) fn att_text_x(attr: usize) -> f32 {
    text_location(att_text(attr)).0
}
pub(crate) fn att_text_y(attr: usize) -> f32 {
    text_location(att_text(attr)).1
}
pub(crate) fn att_height(attr: usize) -> u32 {
    height(attr) as u32
}
pub(crate) fn att_width(attr: usize) -> u32 {
    width(attr) as u32
}
/// `EEUIBUpgrade::DrawTextA()` (its Rust body).
#[cfg(not(test))]
pub(crate) fn att_base_draw_text(attr: usize) -> i64 {
    crate::screens::hud_bodies_ffi::ee_screens_upb_draw_text(attr) as i32 as i64
}
/// `GetForm()->DrawClippedText(GERectangle(GE2DPoint(left, top), GE2DPoint(right, bottom)), mLevelText, this)`.
pub(crate) fn att_draw_level(attr: usize, left: f32, top: f32, right: f32, bottom: f32) -> i64 {
    draw_clipped(form(attr), (left, top, right, bottom), att_text(attr), attr) as i64
}

// ---- the portrait's (`PT(p)`, an EEUICPortrait: a Rust control with its record)

fn pt_text_of(p: usize) -> usize {
    with_rec!(p, Portrait, PtF, |r| r.mText) as usize
}

pub(crate) fn pt_text(p: usize, t: EeScreensShimText) {
    text_set(pt_text_of(p), t);
}
/// `GERectangle(left, top, right, bottom).Contains(GetMouseLocation())`.
pub(crate) fn pt_contains(p: usize, left: f32, top: f32, right: f32, bottom: f32) -> bool {
    contains(&UiRect { bottom, left, right, top }, mouse(p))
}
pub(crate) fn pt_bitmap_location(p: usize, x: f32, y: f32) {
    bitmap_at(with_rec!(p, Portrait, PtF, |r| r.mPortrait) as usize, x, y);
}
/// `mText->SetAlignment(kTextAlignRight)`.
pub(crate) fn pt_text_align_right(p: usize) {
    let t = text(pt_text_of(p));
    if !t.is_null() {
        // SAFETY: a live text
        unsafe { ee_ge_text_set_alignment(t, TEXT_ALIGN_RIGHT) };
    }
}
pub(crate) fn pt_text_transparent(p: usize) {
    text_transparent(pt_text_of(p));
}
/// `mText->SetFgColor(GEColor())` (white).
pub(crate) fn pt_text_color(p: usize) {
    text_fg(pt_text_of(p), [1.0, 1.0, 1.0]);
}
pub(crate) fn pt_text_location(p: usize, x: f32, y: f32) {
    text_at(pt_text_of(p), x, y);
}
/// `UIControl::DrawTextA()`.
pub(crate) fn pt_draw_text_base(p: usize) {
    control_draw_text(p);
}
/// `GetForm()->DrawClippedText(GetCopiedDrawRectangle(), mText, this)`.
pub(crate) fn pt_draw_level(p: usize) -> i32 {
    let r = ctl(p, UiRect::default(), |r| r.mCopiedDrawRectangle);
    draw_clipped(form(p), (r.left, r.top, r.right, r.bottom), pt_text_of(p), p) as i32
}

// ---- more of a control's record and forwarders

/// `UIControl::SetDirty(dirty)`, the base's (a qualified call).
fn control_set_dirty(c: usize, dirty: bool) {
    direct::control_call(ui(c), C::SetDirty, dirty as isize, 0);
}

/// The virtual `SetDirty(true)` through the control's host (an override runs).
fn virtual_dirty(c: usize) {
    direct::control_virtual(ui(c), ee_ui::obj::EeUiOp::SetDirty, 1, 0, &mut [0.0; 4]);
}

/// `GetRectangle()`'s (or `GetCopiedDrawRectangle()`'s) address: the record's member.
fn rect_address(c: usize, copied: bool) -> usize {
    let r = direct::fields(ui(c));
    if r.is_null() {
        return 0;
    }
    // SAFETY: a live control record
    unsafe {
        if copied {
            core::ptr::addr_of!((*r).mCopiedDrawRectangle) as usize
        } else {
            core::ptr::addr_of!((*r).mRectangle) as usize
        }
    }
}

/// `UIControl::SetLocation(GE2DPoint(x, y))` (a qualified call).
fn control_set_location(c: usize, x: f32, y: f32) {
    direct::control_call_f(ui(c), C::SetLocation, 0, 0, &mut [x, y, 0.0, 0.0]);
}

/// `SetDisplayMode(mode)` (UIControl's non-virtual forwarder).
fn display_mode(c: usize, mode: u32) {
    direct::control_call(ui(c), C::SetDisplayMode, mode as isize, 0);
}

/// `kDisplayModeHidden`, `kDisplayModeShown` (ui ids.h).
const DISPLAY_HIDDEN: u32 = 0;
const DISPLAY_SHOWN: u32 = 1;

/// `kButtonStatePressed` (ui ids.h).
const BUTTON_PRESSED: u32 = 2;

pub(crate) fn control_width(c: usize) -> f32 {
    let r = rect(c);
    r.right - r.left
}
pub(crate) fn control_height(c: usize) -> f32 {
    let r = rect(c);
    r.bottom - r.top
}
pub(crate) fn control_set_display_mode(c: usize, mode: u32) {
    display_mode(c, mode as u32);
}
pub(crate) fn dlg_show_button(button: usize) {
    display_mode(button, DISPLAY_SHOWN);
}
pub(crate) fn sci_button_shown(button: usize) {
    display_mode(button, DISPLAY_SHOWN);
}
pub(crate) fn sci_button_hidden(button: usize) {
    display_mode(button, DISPLAY_HIDDEN);
}
/// `SetBgOpacity(GetBgOpacity())`.
pub(crate) fn control_refresh_opacity(c: usize) {
    let mut f = [0.0; 4];
    direct::control_call_f(ui(c), C::BgOpacity, 0, 0, &mut f);
    direct::control_set_bg(ui(c), false, [f[0], 0.0, 0.0, 0.0]);
}
pub(crate) fn sf_bg_opacity(c: usize, opacity: f32) {
    direct::control_set_bg(ui(c), false, [opacity, 0.0, 0.0, 0.0]);
}
/// `((UIForm*)form)->GetControl(control)` as a status bar: `SetCurrentRangeValue(value)` (a `long`).
pub(crate) fn uim_status_value(form: usize, control: u64, value: i64) {
    let c = direct::control(ui(form), control as u32);
    direct::status_call(c, S::SetCurrentRangeValue, value as i32 as isize, 0, &mut [0.0; 4]);
}

// ---- the mini map's (`MM(map)`, an EEUIMiniMap: a Rust control)

pub(crate) fn mm_map_rect(map: usize) -> usize {
    rect_address(map, false)
}
pub(crate) fn mm_drawn_rect(map: usize) -> usize {
    rect_address(map, true)
}
pub(crate) fn mm_mouse_x(map: usize) -> f32 {
    mouse(map).0
}
pub(crate) fn mm_mouse_y(map: usize) -> f32 {
    mouse(map).1
}
pub(crate) fn mm_border(map: usize) -> u32 {
    border(map) as u32
}
pub(crate) fn mm_has_capture(map: usize) -> bool {
    direct::control_call(ui(map), C::HasMouseCapture, 0, 0) != 0
}
pub(crate) fn mm_left_down(map: usize) -> bool {
    direct::control_call(ui(map), C::LeftButtonDown, 0, 0) != 0
}
pub(crate) fn mm_capture(map: usize) {
    direct::control_call(ui(map), C::CaptureMouse, 0, 0);
}
/// `UIControl::CopyData()`.
pub(crate) fn mm_base_copy_data(map: usize) -> i64 {
    direct::control_call(ui(map), C::CopyData, 0, 0) as i32 as i64
}
/// `UIControl::DrawPolygons()`.
pub(crate) fn mm_base_draw(map: usize) -> i64 {
    direct::control_call(ui(map), C::DrawPolygons, 0, 0) as i32 as i64
}
pub(crate) fn mm_base_set_location(map: usize, x: f32, y: f32) {
    control_set_location(map, x, y);
}

// ---- the icon bar's (`IB(p)`, an EEUIShellControl with its slots record)

pub(crate) fn ib_mouse_x(p: usize) -> f32 {
    mouse(p).0
}
pub(crate) fn ib_contains(p: usize) -> bool {
    contains(&rect(p), mouse(p))
}
/// `mSlots[slot]` (a GEBitmap) `->SetLocation(GE2DPoint(x, y))`.
pub(crate) fn ib_slot_location(p: usize, slot: u32, x: f32, y: f32) {
    let b = with_rec!(p, ShellSlots, EeScreensShellSlots, |r| r.mSlots.get(slot as usize).copied())
        .unwrap_or(core::ptr::null_mut());
    bitmap_at(b as usize, x, y);
}

// ---- the status button's (`SBB(button)`, an EEUIFMGStatusButton: a button with its records)

fn sbb_objects<R>(button: usize, read: impl FnOnce(&mut SboF) -> R) -> R {
    with_rec!(button, StatusButtonObjects, SboF, |r| read(r))
}

pub(crate) fn sbt_icon_at(button: usize, x: f32, y: f32) {
    bitmap_at(sbb_objects(button, |r| r.mIcon) as usize, x, y);
}
pub(crate) fn sbt_queue_at(button: usize, x: f32, y: f32) {
    text_at(sbb_objects(button, |r| r.mBuildQueue) as usize, x, y);
}
pub(crate) fn sbt_left(button: usize) -> f32 {
    rect(button).left
}
pub(crate) fn sbt_top(button: usize) -> f32 {
    rect(button).top
}
/// `UIButton::DrawPolygons()`.
pub(crate) fn sbt_base_draw_polygons(button: usize) -> i64 {
    long(direct::button_call(ui(button), B::VirtDrawPolygons, 0, 0))
}
/// `UIButton::DrawTextA()`.
pub(crate) fn sbt_base_draw_text(button: usize) -> i64 {
    long(direct::button_call(ui(button), B::DrawText, 0, 0))
}
/// `GetState() == kButtonStatePressed`.
pub(crate) fn sbt_pressed(button: usize) -> bool {
    direct::button_call(ui(button), B::State, 0, 0).unwrap_or(0) as u32 == BUTTON_PRESSED
}
/// `UIButton::SetLocation(GE2DPoint(x, y))`.
pub(crate) fn sbt_base_set_location(button: usize, x: f32, y: f32) {
    direct::button_call_f(ui(button), B::SetLocation, 0, 0, &mut [x, y, 0.0, 0.0]);
}
pub(crate) fn sbt_set_pressed_bitmap(button: usize, b: usize) {
    direct::button_call(ui(button), B::SetPressedBitmap, b as isize, 0);
}
pub(crate) fn sbt_set_normal_bitmap(button: usize, b: usize) {
    direct::button_call(ui(button), B::SetNormalBitmap, b as isize, 0);
}
/// `mIcon->SetColor(GEColor(1, 1, 1))`.
pub(crate) fn sbt_icon_white(button: usize) {
    bitmap_color(sbb_objects(button, |r| r.mIcon) as usize, [1.0, 1.0, 1.0]);
}
/// `mDither->SetLocation(GetCopiedDrawRectangle().GetTopLeft())`.
pub(crate) fn sbt_dither_at_drawn(button: usize) {
    let r = ctl(button, UiRect::default(), |r| r.mCopiedDrawRectangle);
    bitmap_at(sbb_objects(button, |r| r.mDither) as usize, r.left, r.top);
}
/// `SBRB(rec)->mBuildQueue->SetText(EEShimText(text))`.
pub(crate) fn sbt_count_text(rec: usize, t: EeScreensShimText) {
    let button = crate::screens::uit_direct::call_button(rec);
    text_set(sbb_objects(button, |r| r.mBuildQueue) as usize, t);
}
/// `mDither->SetTexture(texture, manager->GetScreen())`.
pub(crate) fn sbt_dither_texture(button: usize, texture: usize, manager: usize) {
    let screen = manager_screen(manager);
    bitmap_texture(sbb_objects(button, |r| r.mDither) as usize, texture, screen);
}
/// `mDither->ComputeStretchedCoordsAndScale(*rect, *rect, GERectangle(0, 0, width, height), manager->GetScreen())`.
pub(crate) fn sbt_dither_stretch(button: usize, rectangle: usize, width: f32, height: f32, manager: usize) {
    let screen = manager_screen(manager);
    let r = ge_rect(rectangle);
    let d = GeRectangle { bottom: height, left: 0.0, right: width, top: 0.0 };
    bitmap_stretch(sbb_objects(button, |r| r.mDither) as usize, &r, &r, &d, screen);
}

/// The manager's `GetScreen()`.
fn manager_screen(manager: usize) -> u32 {
    direct::manager_call(ui(manager), ee_ui::managerobj::EeUiManagerCall::Screen, 0, 0, 0) as u32
}

// ---- the improvement button's (`UPB(call)` / `UPX_BUTTON`: the call record's button; `UPBB(button)`)

use crate::screens::uit_direct::up_button;

/// `GetRectangle().Contains(GetMouseLocation())`.
pub(crate) fn upx_contains(call: usize, _a: i64, _b: i64) -> i64 {
    let b = up_button(call);
    contains(&rect(b), mouse(b)) as i64
}
/// `GetRectangle().Contains(GetForm()->GetMouseLocation())`.
pub(crate) fn up_inside_form_mouse(call: usize) -> bool {
    let b = up_button(call);
    contains(&rect(b), mouse(b))
}
/// `GetRectangle().Contains(*UPC(call).mLocation)`.
pub(crate) fn up_inside_location(call: usize) -> bool {
    // SAFETY: the shim's contract: a live EEUIBUpgradeCall whose location is a live GE2DPoint
    let p = unsafe { *((*(call as *const UpCall)).mLocation as *const Ge2DPoint) };
    contains(&rect(up_button(call)), (p.x, p.y))
}
/// `UPX_BUTTON->SetDirty(true)`: EEUIBUpgrade's override (its Rust body).
#[cfg(not(test))]
pub(crate) fn upx_dirty(call: usize, _a: i64, _b: i64) {
    crate::screens::hud_bodies_ffi::ee_screens_upb_set_dirty(up_button(call), true);
}
/// `reinterpret_cast<EEUIFMGStatusBar*>(bar)->SetDirty(true)`: EEUIBUpgrade's override.
#[cfg(not(test))]
pub(crate) fn sb_bar_dirty(bar: usize) {
    crate::screens::hud_bodies_ffi::ee_screens_upb_set_dirty(bar, true);
}
/// `UIControl::SetDirty(dirty)`.
pub(crate) fn upb_base_set_dirty(button: usize, dirty: bool) {
    control_set_dirty(button, dirty);
}
pub(crate) fn up_bg_opacity(call: usize, opacity: f32) {
    direct::control_set_bg(ui(up_button(call)), false, [opacity, 0.0, 0.0, 0.0]);
}
pub(crate) fn upb_bg_opacity(button: usize, opacity: f32) {
    direct::control_set_bg(ui(button), false, [opacity, 0.0, 0.0, 0.0]);
}
/// `UIButton::CopyData()`.
pub(crate) fn upb_base_copy_data(button: usize) -> i64 {
    long(direct::button_call(ui(button), B::VirtCopyData, 0, 0))
}
/// `UIButton::DrawTextA()`.
pub(crate) fn upb_base_draw_text(button: usize) -> i64 {
    long(direct::button_call(ui(button), B::DrawText, 0, 0))
}
/// The cost label's virtual `SetDirty(true)`.
pub(crate) fn upb_label_set_dirty(label: usize) {
    virtual_dirty(label);
}
/// The status box control's virtual `SetDirty(true)`.
pub(crate) fn sb_control_set_dirty(call: usize, c: i64) {
    virtual_dirty(crate::screens::uit_direct::box_control(call, c));
}
/// The status bar's icon (a UIBitmap).
fn up_icon(call: usize) -> usize {
    sba!(up_button(call), |r| r.mIcon) as usize
}
pub(crate) fn up_icon_left(call: usize) -> f32 {
    rect(up_icon(call)).left
}
pub(crate) fn up_icon_top(call: usize) -> f32 {
    rect(up_icon(call)).top
}
/// `SBBAR(call, ctl)->mBar->SetCurrentRangeValue((long)value)`.
pub(crate) fn sb_bar_value(call: usize, c: i64, value: i64) {
    let bar = sba_bar(crate::screens::uit_direct::box_control(call, c));
    direct::status_call(ui(bar), S::SetCurrentRangeValue, value as i32 as isize, 0, &mut [0.0; 4]);
}

// ---- the main game form's (`R(rec)->mForm`)

pub(crate) fn mf_mouse_x(rec: usize) -> f32 {
    form_mouse(ui(crate::screens::uit_direct::call_form(rec))).0
}
pub(crate) fn mf_mouse_y(rec: usize) -> f32 {
    form_mouse(ui(crate::screens::uit_direct::call_form(rec))).1
}

// ---- more of GEBitmap and GETexture

/// `bitmap->SetColor(GEColor(rgb))` (the four corners).
fn bitmap_color(b: usize, rgb: [f32; 3]) {
    let p = bitmap(b);
    if !p.is_null() {
        let c = &rgb as *const [f32; 3] as *const c_void;
        // SAFETY: a live bitmap; the colour lives for the call
        unsafe { ee_ge_bmp_quad(p, Quad::SetColors, c, c, c, c) };
    }
}

/// `bitmap->SetTexture(texture, screen)`.
fn bitmap_texture(b: usize, texture: usize, screen: u32) {
    let p = bitmap(b);
    if !p.is_null() {
        // SAFETY: a live bitmap; a GETexture* or NULL
        unsafe { ee_ge_bmp_set_texture(p, texture as *mut c_void, screen) };
    }
}

/// `bitmap->SetTextureCoordinates(top left, top right, bottom right, bottom left)` (u, v each).
fn bitmap_uvs(b: usize, uv: [[f32; 2]; 4]) {
    let p = bitmap(b);
    if !p.is_null() {
        let c = |i: usize| &uv[i] as *const [f32; 2] as *const c_void;
        // SAFETY: a live bitmap; the coordinates live for the call
        unsafe { ee_ge_bmp_quad(p, Quad::SetUvs, c(0), c(1), c(2), c(3)) };
    }
}

/// `bitmap->ComputeStretchedCoordsAndScale(texture, source, destination, screen)`.
fn bitmap_stretch(b: usize, t: &GeRectangle, s: &GeRectangle, d: &GeRectangle, screen: u32) {
    let p = bitmap(b);
    if !p.is_null() {
        // SAFETY: a live bitmap; the rectangles live for the call
        unsafe { ee_ge_bmp_stretch(p, t, s, d, screen) };
    }
}

/// `gScreenIndex`.
fn screen_index() -> u32 {
    // SAFETY: the reference global's settings member
    unsafe { *(crate::gamecpp::global_objects::gScreenIndex.0 as *const u32) }
}

/// `ee_screens_icon_bitmap(icon)->mBitmap`.
fn icon_bitmap(icon: i64) -> usize {
    let i = crate::screens::hud_fields::ee_screens_icon_bitmap(icon);
    if i.is_null() {
        return 0;
    }
    // SAFETY: the icon's live record
    unsafe { (*i).mBitmap as usize }
}

pub(crate) fn gb_bitmap_at(b: usize, x: f32, y: f32) {
    bitmap_at(b, x, y);
}
/// `SetXYScale(GetYScale(), GetXScale())`.
pub(crate) fn gb_swap_scale(b: usize) {
    let p = bitmap(b);
    if !p.is_null() {
        // SAFETY: a live bitmap
        unsafe {
            let (x, y) = (ee_ge_bmp_getf(p, BmpF::XScale), ee_ge_bmp_getf(p, BmpF::YScale));
            ee_ge_bmp_set_xy_scale(p, y, x);
        }
    }
}
pub(crate) fn bitmap_set_texture(b: usize, texture: usize, screen: u32) {
    bitmap_texture(b, texture, screen as u32);
}
pub(crate) fn sh_bitmap_texture_global(b: usize, texture: usize) {
    bitmap_texture(b, texture, screen_index());
}
/// `SetTexture(texture, control->GetForm()->GetManager()->GetScreen())`.
pub(crate) fn sh_bitmap_texture_form(b: usize, texture: usize, c: usize) {
    let manager = direct::form_call(form(c), F::Manager, 0, 0) as usize;
    bitmap_texture(b, texture, manager_screen(manager));
}
pub(crate) fn sh_bitmap_coords(b: usize, left: f32, top: f32, right: f32, bottom: f32) {
    bitmap_uvs(b, [[left, top], [right, top], [left, bottom], [right, bottom]]);
}
pub(crate) fn sb_bitmap_set_coordinates(icon: i64, u0: f32, v0: f32, u1: f32, v1: f32) {
    bitmap_uvs(icon_bitmap(icon), [[u0, v0], [u1, v0], [u1, v1], [u0, v1]]);
}
pub(crate) fn sb_bitmap_scale(icon: i64, x: f32, y: f32) {
    let p = bitmap(icon_bitmap(icon));
    if !p.is_null() {
        // SAFETY: a live bitmap
        unsafe { ee_ge_bmp_set_xy_scale(p, x, y) };
    }
}
/// `SetTexture(SBC(call).mTextures[index], gScreenIndex)`.
pub(crate) fn sb_bitmap_set_texture(icon: i64, call: usize, index: i64) {
    // SAFETY: the shim's contract: a live EEUIFMGStatusBoxCall (its pointers first)
    let texture = unsafe { (*(call as *const BoxCall)).mTextures.get(index as usize).copied() };
    bitmap_texture(icon_bitmap(icon), texture.unwrap_or(core::ptr::null_mut()) as usize, screen_index());
}
pub(crate) fn sb_button_set_normal(call: usize, c: i64, icon: i64) {
    let b = crate::screens::uit_direct::box_control(call, c);
    direct::button_call(ui(b), B::SetNormalBitmap, icon_bitmap(icon) as isize, 0);
}
pub(crate) fn sb_button_set_pressed(call: usize, c: i64, icon: i64) {
    let b = crate::screens::uit_direct::box_control(call, c);
    direct::button_call(ui(b), B::SetPressedBitmap, icon_bitmap(icon) as isize, 0);
}
pub(crate) fn sb_button_normal_is(call: usize, c: i64, icon: i64) -> bool {
    let b = crate::screens::uit_direct::box_control(call, c);
    direct::button_call(ui(b), B::NormalBitmap, 0, 0).unwrap_or(0) as usize == icon_bitmap(icon)
}
pub(crate) fn sb_button_pressed_is(call: usize, c: i64, icon: i64) -> bool {
    let b = crate::screens::uit_direct::box_control(call, c);
    direct::button_call(ui(b), B::PressedBitmap, 0, 0).unwrap_or(0) as usize == icon_bitmap(icon)
}
pub(crate) fn um_button_set_normal(button: usize, b: usize) {
    direct::button_call(ui(button), B::SetNormalBitmap, b as isize, 0);
}
pub(crate) fn um_button_set_pressed(button: usize, b: usize) {
    direct::button_call(ui(button), B::SetPressedBitmap, b as isize, 0);
}
/// `bitmap->SetLocation(button->GetBitmapLocation())`.
pub(crate) fn bitmap_at_button(b: usize, c: usize) {
    let mut f = [0.0; 4];
    direct::button_call_f(ui(c), B::BitmapLocation, 0, 0, &mut f);
    bitmap_at(b, f[0], f[1]);
}
/// `texture->Reference()` (the count, in place).
pub(crate) fn texture_reference(texture: usize) {
    if texture != 0 {
        // SAFETY: a live GETexture
        unsafe { cppobj::reference(texture) };
    }
}
/// `texture->Dereference()` (its Rust object's).
pub(crate) fn texture_dereference(texture: usize) {
    // SAFETY: a GETexture* or NULL
    let t = unsafe { cppobj::counted::<EeGeTexture>(texture) };
    if !t.is_null() {
        // SAFETY: a live texture
        unsafe { ee_ge_tex_dereference(t) };
    }
}
/// The right-drag command's `mTexture->Dereference()`: its use of the renderer's texture given back.
pub(crate) fn cu_texture_dereference(cu: usize) {
    let texture = with_rec!(cu, CommandUnits, CuO, |r| std::mem::take(&mut r.mTexture));
    if let Some(texture) = ee_render::renderer::textures::AnimatedTextureId::from_raw(texture) {
        crate::gamecpp::ro_models::release_loaded(texture);
    }
}
/// The facing arrow's texture (the constructor's `LoadTexture("textures\\Unit Facing Arrow", sCUDescription)`:
/// 16 or 32 bits with alpha and MIP maps, no texture pack; then its stage: the texture's colour and alpha, bilinear
/// with point MIP filtering biased by -1, clamped): the renderer's texture's raw id (`AnimatedTextureId::to_raw`; 0
/// when its file is not found).
pub(crate) fn cu_load_texture() -> u64 {
    let pixel_depth = crate::gamecpp::global_objects::with_pref(|p| p.mTextureBitDepth as u32);
    let load = ee_render::gfx::raster::EeGfxTextureLoad {
        pixel_depth,
        mip_levels_to_drop: 0,
        frame_format: 0,
        volatility: 1,
        use_pack: false,
        has_alpha: true,
        mip_maps: true,
        alpha_mode: STAGE_OP_TEXTURE,
        color_mode: STAGE_OP_TEXTURE,
        min_filter: 1,
        mag_filter: 1,
        mip_filter: MIP_FILTER_POINT,
        mip_bias: -1.0,
        addressing: ADDRESSING_CLAMP,
    };
    crate::gamecpp::ro_models::load_animated("textures\\Unit Facing Arrow", &load).map_or(0, |t| t.to_raw())
}

use core::ffi::c_void;
use ee_render::ge::bmpobj::{
    ee_ge_bmp_getf, ee_ge_bmp_quad, ee_ge_bmp_set_texture, ee_ge_bmp_set_xy_scale, ee_ge_bmp_stretch,
    EeGeBmpFloat as BmpF, EeGeBmpQuadCall as Quad,
};
use ee_render::ge::texobj_tex::{ee_ge_tex_dereference, EeGeTexture};

use crate::screens::hud_fields::{
    EeScreensCommandUnitsObjects as CuO, EeScreensShellSlots, EeScreensStatusBoxCallObjects as BoxCall,
    EeScreensStatusButtonObjects as SboF, EeScreensUpgradeCallObjects as UpCall,
};

// ---- gViewport (a Rust record in Rust's storage: global_objects.rs)

/// `gViewport.GetViewRectangle()`.
pub(crate) fn view_rect() -> GeRectangle {
    // SAFETY: the global's storage holds the live GEViewport (its record is `GeViewport`)
    unsafe {
        let v = core::ptr::addr_of!(crate::gamecpp::global_objects::gViewport)
            as *const ee_render::geval::viewport::GeViewport;
        (*v).view_rectangle
    }
}

/// `gViewport.GetViewRectangle().Contains(GE2DPoint(x, y))`.
fn view_has(x: f32, y: f32) -> bool {
    let r = view_rect();
    x >= r.left && x <= r.right && y >= r.top && y <= r.bottom
}

pub(crate) fn view_contains(x: f32, y: f32) -> bool {
    view_has(x, y)
}
pub(crate) fn uh_in_view(x: f32, y: f32) -> bool {
    view_has(x, y)
}
pub(crate) fn mfb_view_contains(x: f32, y: f32) -> bool {
    view_has(x, y)
}
pub(crate) fn view_left() -> f32 {
    view_rect().left
}
pub(crate) fn view_top() -> f32 {
    view_rect().top
}
pub(crate) fn view_right() -> f32 {
    view_rect().right
}
pub(crate) fn view_bottom() -> f32 {
    view_rect().bottom
}

// ---- the game UI manager's forms (`EEUIManager`'s record: ui_objects.rs)

use crate::screens::main_form_fields::{EeScreensMainFormFields as MfF, EeScreensMainFormObjects as MfO};
use crate::screens::ui_objects::EeScreensUiManagerFields as UmF;

/// `gUIManager->GetMainGameForm()` (NULL before the manager).
fn main_form() -> usize {
    // SAFETY: the registered live manager's record
    crate::screens::ui_objects::manager().map_or(0, |m| unsafe { (*m).mMainGameForm as usize })
}

pub(crate) fn mg_main_form() -> usize {
    main_form()
}
pub(crate) fn uim_main_form() -> usize {
    main_form()
}
/// `UMG(manager)->GetMainGameForm()`.
pub(crate) fn um_main_game_form(manager: usize) -> usize {
    with_rec!(manager, UiManager, UmF, |r| r.mMainGameForm) as usize
}
/// `UMG(manager)->GetScenarioEditorForm()`.
pub(crate) fn um_editor_form(manager: usize) -> usize {
    with_rec!(manager, UiManager, UmF, |r| r.mScenarioEditorForm) as usize
}
/// `gUIManager->GetMainGameForm()->mHotKeyMode`.
pub(crate) fn gv_hot_key_mode() -> u32 {
    let f = main_form();
    if f == 0 {
        return 0;
    }
    with_rec!(f, MainForm, MfF, |r| r.mHotKeyMode) as u32
}
/// `gUIManager->GetMainGameForm()->GetBackgroundByID(id)`.
pub(crate) fn sb_main_background(id: u32) -> usize {
    direct::form_call(ui(main_form()), F::BackgroundById, id as u32 as isize, 0) as usize
}

// ---- the main game form's error lock (`mErrorCriticalSection`, a TSCriticalSection: the Rust section itself)

/// The form's error lock entered (`enter`) or left.
fn error_lock(form: usize, enter: bool) {
    let s = with_rec!(form, MainFormObjects, MfO, |r| r.mErrorCriticalSection) as *const EeTsSection;
    if s.is_null() {
        return;
    }
    // SAFETY: the form's live section
    unsafe {
        if enter {
            ee_ts_section_enter(s)
        } else {
            ee_ts_section_leave(s)
        }
    }
}
pub(crate) fn mf_error_lock_enter(rec: usize) {
    error_lock(crate::screens::uit_direct::call_form(rec), true);
}
pub(crate) fn mf_error_lock_leave(rec: usize) {
    error_lock(crate::screens::uit_direct::call_form(rec), false);
}
pub(crate) fn mff_error_enter(form: usize) {
    error_lock(form, true);
}
pub(crate) fn mff_error_leave(form: usize) {
    error_lock(form, false);
}

use ee_base::ts::{ee_ts_section_enter, ee_ts_section_leave, EeTsSection};

// ---- the shells' and the dialogs' controls (`C(control)`, `DLG_BUTTON(button)`, `SF(control)`)

/// The control's manager (`GetForm()->GetManager()`).
fn ctl_manager(c: usize) -> usize {
    direct::form_call(form(c), F::Manager, 0, 0) as usize
}

pub(crate) fn sh_right_down(c: usize) -> bool {
    direct::control_call(ui(c), C::RightButtonDown, 0, 0) != 0
}
pub(crate) fn sh_left_down(c: usize) -> bool {
    direct::control_call(ui(c), C::LeftButtonDown, 0, 0) != 0
}
pub(crate) fn sh_has_capture(c: usize) -> bool {
    direct::control_call(ui(c), C::HasMouseCapture, 0, 0) != 0
}
/// `GetRasterizer()`: `GetForm()->GetManager()->GetRasterizer()`.
pub(crate) fn sh_rasterizer(c: usize) -> usize {
    direct::manager_call(ui(ctl_manager(c)), ee_ui::managerobj::EeUiManagerCall::Rasterizer, 0, 0, 0) as usize
}
/// `GetScreenIndex()`: `GetForm()->GetManager()->GetScreen()`.
pub(crate) fn sh_screen_index(c: usize) -> u32 {
    manager_screen(ctl_manager(c)) as u32
}
/// `SetAlwaysDirty(on)` (the record's member).
pub(crate) fn sf_set_always_dirty(c: usize, on: bool) {
    ctl(c, (), |r| r.mAlwaysDirty = on);
}
/// `UMF(form)->GetUseExclusiveCoords()`.
pub(crate) fn form_exclusive_coords(form: usize) -> bool {
    direct::form_call(ui(form), F::UseExclusiveCoords, 0, 0) != 0
}
/// The button's `GetGEText()`.
fn button_text(button: usize) -> usize {
    direct::button_call(ui(button), B::Text, 0, 0).unwrap_or(0) as usize
}
/// `GetGEText()->SetFgColor(kMessageTextColor)` (black).
pub(crate) fn dlg_button_text_color(button: usize) {
    text_fg(button_text(button), [0.0, 0.0, 0.0]);
}
pub(crate) fn dlg_button_text_transparent(button: usize) {
    text_transparent(button_text(button));
}

// ---- the combo boxes' drop-down lists (`GetListBox()`: the combo box's UILBString)

/// `list->GetCurrentSelection(*selection)` of the combo box `combo`'s list.
fn combo_selection(combo: Cpp, selection: crate::screens::game_cpp::EeScreensShimULongOut) -> i32 {
    let Some(l) = direct::list(direct::combo_list(combo)) else {
        return 0;
    };
    // SAFETY: a live list box; the out number of the call
    unsafe { ee_ui::listobj::ee_ui_list_current_selection(&l, selection.0) as i32 }
}
/// The main game form's control `index` (`static_cast<EEUIFMainGame*>(form)->GetControl(index)`).
fn main_control(form: usize, index: u32) -> Cpp {
    direct::control(ui(form), index)
}
/// `UH_OBJECTS(form)->GetListBox()->GetCurrentSelection(*selection)`.
pub(crate) fn uh_object_list_selection(form: usize, selection: crate::screens::game_cpp::EeScreensShimULongOut) -> i32 {
    combo_selection(main_control(form, MAIN_GAME_TEMP_OBJECT_LIST), selection)
}
/// `GetControl(kMainGameTempPlayerList)` as a combo box: its list's selection.
pub(crate) fn uh_player_list_selection(form: usize, selection: crate::screens::game_cpp::EeScreensShimULongOut) -> i32 {
    combo_selection(main_control(form, MAIN_GAME_TEMP_PLAYER_LIST), selection)
}
/// `static_cast<UIComboBox*>(control)->GetListBox()->GetCurrentSelection(*selection)`.
pub(crate) fn sh_combo_list_selection(c: usize, selection: crate::screens::game_cpp::EeScreensShimULongOut) {
    combo_selection(ui(c), selection);
}
/// The combo box's `GetListBox()->GetLineCount()`.
pub(crate) fn shell_combo_line_count(c: usize) -> u32 {
    let list = direct::combo_list(ui(c));
    direct::list_op(list, ee_ui::obj::EeUiOp::ListLineCount, 0, 0, 0).map_or(0, |(n, _)| n) as u32 as u32
}

/// `kMainGameTempObjectList`, `kMainGameTempPlayerList` (ui_ids.rs).
const MAIN_GAME_TEMP_OBJECT_LIST: u32 = crate::screens::ui_ids::EEMainGameControl::kMainGameTempObjectList as u32;
const MAIN_GAME_TEMP_PLAYER_LIST: u32 = crate::screens::ui_ids::EEMainGameControl::kMainGameTempPlayerList as u32;

// ---- more toolkit forwarders (labels, status bars, check boxes, radio buttons, lists, sliders, edit boxes)

/// The list `list`'s `GetCurrentSelection(*selection)` (a `long`; 0 for another control).
fn list_current(list: Cpp, selection: crate::screens::game_cpp::EeScreensShimULongOut) -> i32 {
    if list.is_null() {
        return 0;
    }
    let Some(l) = direct::list(list) else {
        return 0;
    };
    // SAFETY: a live list box; the out number of the call
    unsafe { ee_ui::listobj::ee_ui_list_current_selection(&l, selection.0) as i32 }
}

/// `GetForm()->GetManager()->AddDirtyRectangle(label->GetRectangle(), GetForm())`.
pub(crate) fn upb_label_dirty_rect(button: usize, label: usize) {
    let f = form(button);
    let manager = direct::form_call(f, F::Manager, 0, 0) as usize;
    let r = rect(label);
    let mut v = [r.bottom, r.left, r.right, r.top];
    direct::manager_call_f(
        ui(manager),
        ee_ui::managerobj::EeUiManagerCall::AddDirtyRectangle,
        f as isize,
        0,
        0,
        &mut v,
    );
}
/// The label's `SetAlignment(alignment)`.
pub(crate) fn dlg_message_align(label: usize, alignment: u32) {
    direct::label_call(ui(label), L::SetAlignment, alignment as u32 as isize, 0);
}
/// `SBBAR(call, ctl)->mBar->SetRange(0, (unsigned long)(long)value)`.
pub(crate) fn sb_bar_range(call: usize, c: i64, value: i64) {
    let bar = sba_bar(crate::screens::uit_direct::box_control(call, c));
    direct::status_call(ui(bar), S::SetRange, 0, value as i32 as u32 as isize, &mut [0.0; 4]);
}
/// `UICheckBox::GetIsChecked()`.
fn check_checked(c: usize) -> bool {
    direct::button_call(ui(c), B::CheckIsChecked, 0, 0).unwrap_or(0) != 0
}
pub(crate) fn check_box_checked(c: usize) -> bool {
    check_checked(c)
}
pub(crate) fn sh_check_checked(c: usize) -> bool {
    check_checked(c)
}
pub(crate) fn sh_radio_clear_down_checked(c: usize) {
    direct::button_call(ui(c), B::RadioSetDownChecked, 0, 0);
}
pub(crate) fn sh_radio_clear_up_checked(c: usize) {
    direct::button_call(ui(c), B::RadioSetUpChecked, 0, 0);
}
pub(crate) fn sh_radio_clear_down_unchecked(c: usize) {
    direct::button_call(ui(c), B::RadioSetDownUnchecked, 0, 0);
}
pub(crate) fn sh_radio_clear_up_unchecked(c: usize) {
    direct::button_call(ui(c), B::RadioSetUpUnchecked, 0, 0);
}
/// `static_cast<UILBString*>(control)->GetCurrentSelection(*selection)`.
pub(crate) fn sh_list_current(c: usize, selection: crate::screens::game_cpp::EeScreensShimULongOut) -> i64 {
    list_current(ui(c), selection) as i64
}
/// `GetForm()->GetControlById(id)` as a list: its `GetCurrentSelection(*selection)`.
pub(crate) fn sh_form_list_selection(
    c: usize,
    id: i64,
    selection: crate::screens::game_cpp::EeScreensShimULongOut,
) -> i64 {
    let list = direct::form_call(form(c), F::ControlById, id as u32 as isize, 0) as Cpp;
    list_current(list, selection) as i64
}
/// `GetForm()->GetControlById(id)` as a slider.
fn form_slider(c: usize, id: i64, call: ee_ui::sliderobj::EeUiSliderCall) -> i32 {
    let s = direct::form_call(form(c), F::ControlById, id as u32 as isize, 0) as Cpp;
    direct::slider_call(s, call, 0, 0).unwrap_or(0) as i32
}
pub(crate) fn sh_slider_max(c: usize, id: i64) -> i64 {
    form_slider(c, id, ee_ui::sliderobj::EeUiSliderCall::MaxRange) as i64
}
pub(crate) fn sh_slider_current(c: usize, id: i64) -> u32 {
    form_slider(c, id, ee_ui::sliderobj::EeUiSliderCall::CurrentRangeValue) as u32
}
/// `UIBlinkingButton::SetIsBlinking(blinking)`.
pub(crate) fn sci_button_blinking(button: usize, blinking: bool) {
    direct::button_call(ui(button), B::BlinkSetIsBlinking, blinking as isize, 0);
}
/// `static_cast<UIControl*>(button)` (UIControl is UIButton's only base: the same pointer).
pub(crate) fn um_button_control(button: usize) -> usize {
    button
}
/// The edit box's `GetText(0)` (its line's characters).
pub(crate) fn dlg_edit_text(edit: usize) -> usize {
    direct::edit_call(ui(edit), ee_ui::editobj::EeUiEditCall::Line, 0, 0).unwrap_or(0) as usize
}
/// `EEShimOutC(out, (const char*)static_cast<UILBString*>(control)->GetData(index))`.
pub(crate) fn sh_list_data(c: usize, index: i64, o: crate::screens::game_cpp::EeScreensShimOut) {
    let line = direct::list_line(ui(c), index as u32 as isize).unwrap_or_default();
    // SAFETY: an out text is a live Vec<u8> for the call
    unsafe { crate::screens::game_cpp::ee_screens_shim_out(o.0, line.as_ptr(), line.len()) };
}
/// The combo box's `GetListBox()->GetData(line) == *text` (`UWCompare`).
pub(crate) fn shell_combo_line_is(c: usize, line: u32, text: usize) -> bool {
    let l = direct::list_line(direct::combo_list(ui(c)), line as u32 as isize).unwrap_or_default();
    // SAFETY: the shim's contract: a live UWideString
    let t = unsafe { crate::screens::hud_direct::wide_bytes(text as *const CppWide) };
    !crate::screens::hud_direct::differs(&l, &t)
}

// ---- the main game form's controls (`R(rec)->mForm->GetControl(...)`, the cursor read's form)

use crate::screens::ui_ids::EEMainGameControl as Mg;

pub(crate) fn mf_control(rec: usize, control: u32) -> usize {
    direct::control(ui(crate::screens::uit_direct::call_form(rec)), control as u32) as usize
}
/// The cancel control's `SetTriggerEvent(trigger, event)` (UIControl's non-virtual forwarder).
fn cancel_trigger(rec: usize, trigger: u32, event: usize) {
    let c = direct::control(ui(crate::screens::uit_direct::call_form(rec)), Mg::kMainGameCancelUIMode as u32);
    direct::control_call(c, C::SetTrigger, trigger as isize, event as isize);
}
/// `kControlTriggerButtonUp`, `kControlTriggerRightButtonUp` (ui ids.h).
const TRIGGER_BUTTON_UP: u32 = 1008;
const TRIGGER_RIGHT_BUTTON_UP: u32 = 1014;
pub(crate) fn mf_cancel_button_up(rec: usize, event: usize) {
    cancel_trigger(rec, TRIGGER_BUTTON_UP, event);
}
pub(crate) fn mf_cancel_right_button_up(rec: usize, event: usize) {
    cancel_trigger(rec, TRIGGER_RIGHT_BUTTON_UP, event);
}
/// `CR(ctx)->mForm->GetControl(kMainGameCommandUnits)`.
pub(crate) fn cur_command_units(ctx: usize) -> usize {
    // SAFETY: the shim's contract: a live cursor read
    let f = unsafe { (*(ctx as *const crate::screens::hud_direct::EeScreensCursorRead)).form };
    direct::control(f, Mg::kMainGameCommandUnits as u32) as usize
}

// ---- a texture's stage setters (GETexture's inline members over its Rust object; the stage argument unused)

use ee_render::ge::texobj_tex::{
    ee_ge_tex_get, ee_ge_tex_set_stage, ee_ge_tex_set_stage_bias, EeGeTexStageField as Stage, EeGeTexVal,
};

/// `kStageOpTexture`, `kStageOpModulate`, `kMipFilterPoint`, `kAddressingClamp`, `kAddressingWrap` (gestate.h).
const STAGE_OP_TEXTURE: u32 = 1;
const STAGE_OP_MODULATE: u32 = 2;
const MIP_FILTER_POINT: u32 = 1;
const ADDRESSING_CLAMP: u32 = 0;
const ADDRESSING_WRAP: u32 = 2;

fn texture(t: usize) -> *mut EeGeTexture {
    // SAFETY: a GETexture* or NULL (the C++ asserts the layout)
    unsafe { cppobj::counted::<EeGeTexture>(t) }
}

/// `texture->SetStage<field>(mode, -1)`.
fn stage(t: usize, field: Stage, mode: u32) {
    let p = texture(t);
    if !p.is_null() {
        // SAFETY: a live texture
        unsafe { ee_ge_tex_set_stage(p, field, mode) };
    }
}

pub(crate) fn texture_alpha_modulate(t: usize) {
    stage(t, Stage::AlphaMode, STAGE_OP_MODULATE);
}
pub(crate) fn texture_color_modulate(t: usize) {
    stage(t, Stage::ColorMode, STAGE_OP_MODULATE);
}
pub(crate) fn texture_min_filter(t: usize, mode: u32) {
    stage(t, Stage::MinFilterMode, mode as u32);
}
pub(crate) fn texture_mag_filter(t: usize, mode: u32) {
    stage(t, Stage::MagFilterMode, mode as u32);
}
pub(crate) fn texture_mip_point(t: usize) {
    stage(t, Stage::MipFilterMode, MIP_FILTER_POINT);
}
pub(crate) fn texture_wrap(t: usize) {
    stage(t, Stage::TextureAddressingMode, ADDRESSING_WRAP);
}
pub(crate) fn texture_clamp(t: usize) {
    stage(t, Stage::TextureAddressingMode, ADDRESSING_CLAMP);
}
/// `texture->SetStageMipMapBias(bias, -1)`.
pub(crate) fn texture_mip_bias(t: usize, bias: f32) {
    let p = texture(t);
    if !p.is_null() {
        // SAFETY: a live texture
        unsafe { ee_ge_tex_set_stage_bias(p, bias) };
    }
}

/// `texture->GetWidth()` (`height` false) / `GetHeight()`: its surface's logical size (`GESurface::GetWidth`).
pub(crate) fn texture_size(t: usize, height: bool) -> u32 {
    let p = texture(t);
    if p.is_null() {
        return 0;
    }
    // SAFETY: a live texture and its live surface
    unsafe {
        let surface = ee_ge_tex_get(p, EeGeTexVal::Surface) as usize;
        if surface == 0 {
            return 0;
        }
        cppobj::surface_logical_size(surface, height)
    }
}
pub(crate) fn sh_texture_width(t: usize) -> f32 {
    texture_size(t, false) as f32
}
pub(crate) fn sh_texture_height(t: usize) -> f32 {
    texture_size(t, true) as f32
}
pub(crate) fn mm_texture_width(t: usize) -> u32 {
    texture_size(t, false) as u32
}
pub(crate) fn mm_texture_height(t: usize) -> u32 {
    texture_size(t, true) as u32
}
pub(crate) fn sbt_texture_width(t: usize) -> f32 {
    texture_size(t, false) as f32
}
pub(crate) fn sbt_texture_height(t: usize) -> f32 {
    texture_size(t, true) as f32
}
/// `SBC(call).mTextures[index]`.
fn box_texture(call: usize, index: i64) -> usize {
    // SAFETY: the shim's contract: a live EEUIFMGStatusBoxCall (its pointers first)
    unsafe { (*(call as *const BoxCall)).mTextures.get(index as usize).copied() }.map_or(0, |t| t as usize)
}
pub(crate) fn sb_texture_width(call: usize, index: i64) -> u32 {
    texture_size(box_texture(call, index), false) as u32
}
pub(crate) fn sb_texture_height(call: usize, index: i64) -> u32 {
    texture_size(box_texture(call, index), true) as u32
}

// ---- more GEText and GEBitmap statements over controls' rectangles

/// `text->SetLocation(SF(control)->GetRectangle().GetTopLeft())`.
pub(crate) fn sf_text_at_top_left(t: usize, c: usize) {
    let r = rect(c);
    text_at(t, r.left, r.top);
}
/// `bitmap->ComputeStretchedCoordsAndScale(icon rect, icon rect, *rectangle, bar->GetScreenIndex())`.
pub(crate) fn sb_bar_stretch(bar: usize, b: usize, rectangle: usize) {
    let icon = rect(sba!(bar, |r| r.mIcon) as usize);
    let i = GeRectangle { bottom: icon.bottom, left: icon.left, right: icon.right, top: icon.top };
    let d = ge_rect(rectangle);
    let screen = manager_screen(ctl_manager(bar));
    bitmap_stretch(b, &i, &i, &d, screen);
}
/// `bitmap->ComputeStretchedCoordsAndScale(control rect, control rect, GERectangle(0, 0, width, height), screen)`.
pub(crate) fn bitmap_stretch_to_control(b: usize, form: usize, control: u32, width: f32, height: f32, screen: u32) {
    let c = direct::control(ui(form), control as u32) as usize;
    let r = rect(c);
    let s = GeRectangle { bottom: r.bottom, left: r.left, right: r.right, top: r.top };
    let d = GeRectangle { bottom: height, left: 0.0, right: width, top: 0.0 };
    bitmap_stretch(b, &s, &s, &d, screen as u32);
}

// ---- the kind tests (the shims' `dynamic_cast`s, LLE/UI round 5): the control's Rust record answers

/// `dynamic_cast<UIBitmap*>(F(form)->GetControl(control)) != NULL`.
pub(crate) fn sc_pgs_is_bitmap(form: usize, control: u32) -> bool {
    direct::is_bitmap(direct::control(ui(form), control as u32))
}
/// `dynamic_cast<UIListBox<UWideString>*>(F(form)->GetControl(control)) != NULL`.
pub(crate) fn sc_ce_is_list(form: usize, control: u32) -> bool {
    direct::is_string_list(direct::control(ui(form), control as u32))
}
/// `dynamic_cast<UIFileComboBox*>(F(form)->GetControl(control)) != NULL`.
pub(crate) fn sc_ce_is_combo(form: usize, control: u32) -> bool {
    direct::is_file_combo(direct::control(ui(form), control as u32))
}
/// `dynamic_cast<UIRadioButton*>(control) != NULL`.
pub(crate) fn sh_is_radio(control: usize) -> bool {
    direct::is_radio(ui(control))
}
/// `dynamic_cast<UIRadioButton*>(control)->GetIsChecked()`.
pub(crate) fn sh_radio_checked(control: usize) -> bool {
    direct::button_call(ui(control), B::RadioIsChecked, 0, 0).unwrap_or(0) != 0
}

// ---- the toolkit controls the shims made (LLE/UI round 5): the controls table's makers (`direct::make`) over the
// same constructor arguments

/// `new UIHotKey`.
pub(crate) fn hot_key_new() -> usize {
    direct::hot_key_new() as usize
}

/// A plain scratch value `EEScratch<T>(slot)` (zeros until a shim writes it).
fn scratch<T: Copy>(slot: EeScreensScratch) -> T {
    // SAFETY: the slot's storage, sized and aligned for `T`, a plain type (no constructor: zeros are its value)
    unsafe { *(ee_screens_scratch(slot, core::mem::size_of::<T>(), core::mem::align_of::<T>(), None) as *const T) }
}

/// `GERectangle(GE2DPoint(0, 0), width, height)` of the dialog's scratch floats 0 and 1.
fn dialog_rect() -> UiRect {
    let f = scratch::<[f32; 9]>(EeScreensScratch::kScratchDialogFloats);
    UiRect::new(0.0, 0.0, 0.0 + (f[0] - 1.0), 0.0 + (f[1] - 1.0))
}

/// `new UITextLabel(UWideString(""), dialog font, 0, dialog rect, dialog, 1, 0, 0)`.
pub(crate) fn dlg_new_label(dialog: usize) -> usize {
    let mut m = Make::of(K::TextLabel, 0, ui(dialog), 0, 0, dialog_rect());
    m.font = scratch::<usize>(EeScreensScratch::kScratchDialogFont) as isize;
    (m.style, m.chars) = (1, c"".as_ptr());
    direct::make(&m) as usize
}
/// `new UIEditBox(4, dialog font, 0x32, false, dialog rect, dialog, 4, 2, false, false)`.
pub(crate) fn dlg_new_edit(dialog: usize) -> usize {
    let mut m = Make::of(K::EditBox, 4, ui(dialog), 4, 2, dialog_rect());
    m.font = scratch::<usize>(EeScreensScratch::kScratchDialogFont) as isize;
    m.max_chars = 0x32;
    direct::make(&m) as usize
}

/// A part of the status bar `bar` (its id and index; border 0) in `form`.
fn sba_part(bar: usize, kind: K, form: usize, rect: UiRect) -> Make {
    let (id, index) = ctl(bar, (0, 0), |r| (r.mId, r.mIndex));
    Make::of(kind, id, ui(form), index, 0, rect)
}
/// `mIcon = new UIBitmap(id, NULL, rect, form, index)`.
pub(crate) fn sba_icon_new(bar: usize, form: usize, left: f32, top: f32, right: f32, bottom: f32) {
    let icon = direct::make(&sba_part(bar, K::Bitmap, form, UiRect::new(left, top, right, bottom)));
    sba!(bar, |r| r.mIcon = icon)
}
/// `mBar = new UIStatusBar(id, rect, form, index, 0)`.
pub(crate) fn sba_bar_new(bar: usize, form: usize, left: f32, top: f32, right: f32, bottom: f32) {
    let status = direct::make(&sba_part(bar, K::StatusBar, form, UiRect::new(left, top, right, bottom)));
    sba!(bar, |r| r.mBar = status)
}
/// `mValue` (`which` 0) or `mValue2` `= new UITextLabel(UWideString("888"), font, id, rect, form, 0, index, 0)`.
#[allow(clippy::too_many_arguments)]
pub(crate) fn sba_value_new(
    bar: usize,
    which: u32,
    font: usize,
    form: usize,
    left: f32,
    top: f32,
    right: f32,
    bottom: f32,
) {
    let mut m = sba_part(bar, K::TextLabel, form, UiRect::new(left, top, right, bottom));
    (m.font, m.chars) = (font as isize, c"888".as_ptr());
    let label = direct::make(&m);
    sba!(bar, |r| if which == 0 { r.mValue = label } else { r.mValue2 = label })
}

/// `new UIStatusBar(id, GERectangle(the post-game rectangle's four floats), form, index, border)`.
pub(crate) fn pgs_status_bar_new(id: u32, form: usize, index: u32, border: u32) -> usize {
    let [left, top, right, bottom] = scratch::<[f32; 4]>(EeScreensScratch::kScratchPgsRectangle);
    let r = UiRect::new(left, top, right, bottom);
    direct::make(&Make::of(K::StatusBar, id as u32, ui(form), index as u32, border as u32, r)) as usize
}
/// `new UIBitmap(id, bitmap, F(form)->GetControl(rectangle)->GetRectangle(), form, index)`.
pub(crate) fn ui_bitmap_new(id: u32, bitmap: usize, form: usize, rectangle: u32, index: u32) -> usize {
    let r = rect(direct::control(ui(form), rectangle as u32) as usize);
    let mut m = Make::of(K::Bitmap, id as u32, ui(form), index as u32, 0, r);
    m.normal = bitmap as isize;
    direct::make(&m) as usize
}

// ---- the counted objects (LLE/UI round 12): `UReferenceCounter`'s `Reference()` and `Dereference()` are Rust's
// (ee_base util refcount.rs: the count, then the delete by the object's kind), so the shims that called them on a
// bitmap, font, surface, path, event or action are these, over the object or the record field that holds it

/// `object->Reference()` of a counted object.
pub(crate) fn ref_reference(object: usize) {
    // SAFETY: a live counted object (the shim's contract)
    unsafe { cppobj::reference(object) }
}
/// `object->Dereference()` of a counted object (`UReferenceCounter`'s: not a texture's or a model's own).
pub(crate) fn ref_release(object: usize) {
    // SAFETY: a live counted object the caller holds a reference to
    unsafe { cppobj::release(object) }
}
/// `EEScratch<T*>(slot)->Dereference()` (the message box's cell and image surfaces, the dialog's font).
fn scratch_release(slot: EeScreensScratch) {
    ref_release(scratch::<usize>(slot))
}
pub(crate) fn mb_cell_dereference() {
    scratch_release(EeScreensScratch::kScratchMBCell)
}
pub(crate) fn mb_image_dereference() {
    scratch_release(EeScreensScratch::kScratchMBImage)
}
pub(crate) fn dlg_font_release() {
    scratch_release(EeScreensScratch::kScratchDialogFont)
}
/// The mini map's bitmap `i` (map, world, flare) released.
pub(crate) fn mm_bitmap_dereference(i: u32) {
    const SLOTS: [EeScreensScratch; 3] = [
        EeScreensScratch::kScratchMapBitmap,
        EeScreensScratch::kScratchWorldBitmap,
        EeScreensScratch::kScratchFlareBitmap,
    ];
    scratch_release(SLOTS[i as usize])
}
/// The status box icon's bitmap released.
pub(crate) fn sb_bitmap_dereference(icon: i64) {
    // SAFETY: the icon's live record (hud_fields.rs)
    ref_release(unsafe { (*crate::screens::hud_fields::ee_screens_icon_bitmap(icon)).mBitmap } as usize)
}
/// The command units' listener (an `EEAMouseClick`) and model.
pub(crate) fn cu_listener_reference(cu: usize) {
    ref_reference(with_rec!(cu, CommandUnits, CuO, |r| r.mListener) as usize)
}
pub(crate) fn cu_listener_dereference(cu: usize) {
    ref_release(with_rec!(cu, CommandUnits, CuO, |r| r.mListener) as usize)
}
/// The control's arrow model (`CU(ctl)->mModel`: a model built in Rust, kept as its id; none before it is made).
pub(crate) fn arrow_model(ctl: usize) -> ee_render::gfx::raster::EeGfxModel {
    use ee_render::gfx::raster::EeGfxModel;
    let raw = with_rec!(ctl, CommandUnits, CuO, |r| r.mModel);
    ee_render::renderer::built_models::BuiltModelId::from_raw(raw).map_or(EeGfxModel::NULL, EeGfxModel::Built)
}
pub(crate) fn cu_model_reference(cu: usize) {
    use ee_render::gfx::raster::Raster;
    let model = arrow_model(cu);
    if !model.is_null() {
        crate::gamecpp::ro_raster::ee_gamecpp_ro_raster().model_reference(model);
    }
}
pub(crate) fn cu_model_dereference(cu: usize) {
    use ee_render::gfx::raster::Raster;
    let model = arrow_model(cu);
    if !model.is_null() {
        crate::gamecpp::ro_raster::ee_gamecpp_ro_raster().model_dereference(model);
    }
}
/// The portrait's bitmap.
pub(crate) fn pt_bitmap_release(p: usize) {
    ref_release(with_rec!(p, Portrait, crate::screens::hud_fields::EeScreensPortraitFields, |r| r.mPortrait) as usize)
}
/// The status bar's two bitmaps.
pub(crate) fn sba_bitmap140_dereference(bar: usize) {
    ref_release(
        with_rec!(bar, StatusBar, crate::screens::hud_fields::EeScreensStatusBarFields, |r| r.mBitmap140) as usize
    )
}
pub(crate) fn sba_bitmap144_dereference(bar: usize) {
    ref_release(
        with_rec!(bar, StatusBar, crate::screens::hud_fields::EeScreensStatusBarFields, |r| r.mBitmap144) as usize
    )
}
/// The status button's icon and dither bitmaps.
pub(crate) fn sbt_icon_dereference(button: usize) {
    ref_release(with_rec!(button, StatusButtonObjects, SboF, |r| r.mIcon) as usize)
}
pub(crate) fn sbt_dither_dereference(button: usize) {
    ref_release(with_rec!(button, StatusButtonObjects, SboF, |r| r.mDither) as usize)
}
/// The mini map's action (an `EEAMiniMap`).
pub(crate) fn mm_action_dereference(map: usize) {
    ref_release(with_rec!(map, MiniMap, crate::screens::hud_fields::EeScreensMiniMapFields, |r| r.mAction) as usize)
}
/// The main game form's events and actions released (its destructor's).
macro_rules! mfb_release {
    ($($name:ident: $field:ident),*) => {$(
        pub(crate) fn $name(form: usize) {
            ref_release(with_rec!(form, MainFormObjects, crate::screens::main_form_fields::EeScreensMainFormObjects, |r| r.$field) as usize)
        }
    )*};
}
mfb_release!(
    mfb_grab_scroll_dereference: mGrabScroll,
    mfb_wheel_zoom_dereference: mWheelZoom,
    mfb_scroll_dereference: mScroll,
    mfb_mouse_click_dereference: mMouseClick,
    mfb_lasso_dereference: mLasso,
    mfb_build_dereference: mBuild,
    mfb_calamity_dereference: mCalamity
);

// ---- LLE/UI round 13's calls (the game's only: the FFI implementation of `Cpp`)

#[cfg(not(test))]
pub(crate) use round13::*;

#[cfg(not(test))]
mod round13 {
    use super::*;

    // ---- the GEBitmaps and GETexts the UI thread makes, frees and draws (LLE/UI round 13: both classes are Rust-made,
    // cppobj.rs `made`; were EEUserInterface.cpp's `new GEBitmap`, `new GEText(font)`, `delete text` and rasterizer
    // `Draw(bitmap, screen)` shims)

    use ee_render::ge::cppobj::made::{ee_ge_bitmap_make, ee_ge_text_free, ee_ge_text_make};

    /// `new GEBitmap`.
    pub(crate) fn bitmap_new() -> usize {
        ee_ge_bitmap_make() as usize
    }
    /// `new GEText(font)`.
    pub(crate) fn text_new(font: usize) -> usize {
        // SAFETY: a GEFont* (or NULL) the caller hands over
        unsafe { ee_ge_text_make(font as *mut c_void) as usize }
    }
    /// `delete text`.
    pub(crate) fn text_delete(t: usize) {
        // SAFETY: a text of `text_new`, not used again
        unsafe { ee_ge_text_free(t as *mut c_void) }
    }
    /// `UIFontTable::CreateClosestFont(index, height)`.
    fn closest_font(index: u32, height: u32) -> usize {
        use ee_ui::fonttableobj::{ee_ui_font_tables, EeUiFontsCall};
        use ee_ui::lle_hosts::ee_ui_font_table_host;
        ee_ui_font_tables(
            EeUiFontsCall::CreateClosestFont,
            index as isize,
            height as isize,
            0,
            0,
            Some(ee_ui_font_table_host),
        ) as usize
    }
    /// A `UIControlsTable*`'s data (its Rust table's).
    fn table_data(table: usize) -> ee_ui::tableobj::EeUiControlsTableData {
        let rust = ee_ui::direct::table(table as *mut c_void).expect("live UIControlsTable");
        ee_ui::tableobj::ee_ui_controls_table_data(&rust)
    }
    /// `table->GetFont()`.
    pub(crate) fn sf_table_font(table: usize) -> usize {
        table_data(table).font as usize
    }
    /// `table->GetBackgroundOpacity()`.
    pub(crate) fn sf_table_bg_opacity(table: usize) -> f32 {
        table_data(table).fields.background_opacity
    }
    /// `table->GetAlwaysDirty()`.
    pub(crate) fn sf_table_always_dirty(table: usize) -> bool {
        table_data(table).fields.always_dirty
    }
    /// `UIFontTable::CreateClosestFont(1, height)`.
    pub(crate) fn sba_closest_font(height: u32) -> usize {
        closest_font(1, height as u32)
    }
    /// `rasterizer->Draw(bitmap, screen)` on a rasterizer.
    fn draw_bitmap_on(rasterizer: usize, b: usize, screen: u32) -> i64 {
        crate::gamecpp::rast::rast_of(rasterizer as *mut c_void, screen).draw_bitmap(b) as i64
    }
    /// `GetRasterizer()->Draw(bitmap, GetScreenIndex())` of a control.
    fn control_draw_bitmap(c: usize, b: usize) -> i64 {
        draw_bitmap_on(sh_rasterizer(c), b, sh_screen_index(c) as u32)
    }

    pub(crate) fn pt_new_bitmap(p: usize) {
        let b = bitmap_new();
        with_rec!(p, Portrait, PtF, |r| r.mPortrait = b as *mut c_void);
    }
    /// The level text in the 0x36 font closest to `height`.
    pub(crate) fn pt_new_text(p: usize, height: f32) {
        let t = text_new(closest_font(0x36, height as u32));
        with_rec!(p, Portrait, PtF, |r| r.mText = t as *mut c_void);
    }
    pub(crate) fn pt_delete_text(p: usize) {
        text_delete(pt_text_of(p));
    }
    pub(crate) fn sba_bitmap140_new(bar: usize) {
        let b = bitmap_new();
        with_rec!(bar, StatusBar, SbaF, |r| r.mBitmap140 = b as *mut c_void);
    }
    pub(crate) fn sba_bitmap144_new(bar: usize) {
        let b = bitmap_new();
        with_rec!(bar, StatusBar, SbaF, |r| r.mBitmap144 = b as *mut c_void);
    }
    pub(crate) fn sba_count_new(bar: usize, font: usize) {
        let t = text_new(font);
        with_rec!(bar, StatusBar, SbaF, |r| r.mCount = t as *mut c_void);
    }
    pub(crate) fn sba_count_delete(bar: usize) {
        text_delete(sba_count(bar));
    }
    pub(crate) fn att_new_text(attr: usize, font: usize) -> usize {
        let t = text_new(font);
        with_rec!(attr, Attribute, AttF, |r| r.mLevelText = t as *mut c_void);
        t
    }
    pub(crate) fn sbt_icon_new(button: usize) {
        let b = bitmap_new();
        sbb_objects(button, |r| r.mIcon = b as *mut c_void);
    }
    pub(crate) fn sbt_dither_new(button: usize) {
        let b = bitmap_new();
        sbb_objects(button, |r| r.mDither = b as *mut c_void);
    }
    /// The build queue's count in the table's font.
    pub(crate) fn sbt_queue_new(button: usize, table: usize) {
        let t = text_new(sf_table_font(table));
        sbb_objects(button, |r| r.mBuildQueue = t as *mut c_void);
    }
    pub(crate) fn sbt_queue_delete(button: usize) {
        text_delete(sbb_objects(button, |r| r.mBuildQueue) as usize);
    }
    pub(crate) fn sbt_draw_icon_bitmap(button: usize) {
        control_draw_bitmap(button, sbb_objects(button, |r| r.mIcon) as usize);
    }
    pub(crate) fn sbt_draw_dither(button: usize) {
        control_draw_bitmap(button, sbb_objects(button, |r| r.mDither) as usize);
    }
    /// A shell control's `GetRasterizer()->Draw(bitmap, GetScreenIndex())`.
    pub(crate) fn shell_draw_bitmap(c: usize, b: usize) {
        control_draw_bitmap(c, b);
    }
    /// The icon bar's slot `slot` (a GEBitmap) drawn.
    pub(crate) fn ib_slot_draw(p: usize, slot: u32) -> i64 {
        let b = with_rec!(p, ShellSlots, crate::screens::hud_fields::EeScreensShellSlots, |r| r.mSlots[slot as usize]);
        control_draw_bitmap(p, b as usize)
    }
    /// The generic background's bitmap drawn (`GetForm()->GetManager()->GetRasterizer()`: the game's one manager's).
    pub(crate) fn gb_draw(_bg: usize, b: usize, screen: u32) -> i64 {
        let manager = direct::manager_of(core::ptr::null_mut());
        let rasterizer = direct::manager_call(manager, ee_ui::managerobj::EeUiManagerCall::Rasterizer, 0, 0, 0);
        draw_bitmap_on(rasterizer as usize, b, screen as u32)
    }
    /// The frame's cells in its 64x64 texture (`kGBCells`): the edges, the large corners, the small corners, the side
    /// ornaments.
    const GB_CELLS: [GeRectangle; 4] = [
        GeRectangle { left: 57.0, top: 0.0, right: 64.0, bottom: 64.0 },
        GeRectangle { left: 0.0, top: 0.0, right: 28.0, bottom: 38.0 },
        GeRectangle { left: 49.0, top: 0.0, right: 56.0, bottom: 7.0 },
        GeRectangle { left: 30.0, top: 0.0, right: 48.0, bottom: 20.0 },
    ];
    /// `ComputeStretchedCoordsAndScale(texture, source, the cell, screen)`.
    #[allow(clippy::too_many_arguments)]
    pub(crate) fn gb_stretch(
        b: usize,
        t0: f32,
        t1: f32,
        t2: f32,
        t3: f32,
        d0: f32,
        d1: f32,
        d2: f32,
        d3: f32,
        cell: u32,
        screen: u32,
    ) {
        let r = |left, top, right, bottom| GeRectangle { left, top, right, bottom };
        bitmap_stretch(b, &r(t0, t1, t2, t3), &r(d0, d1, d2, d3), &GB_CELLS[cell as usize], screen as u32);
    }
    /// The frame piece's texture coordinates between `gb_coordinates_load` and `gb_coordinates_set` (the UI thread's;
    /// were a scratch slot).
    static GB_UVS: std::sync::Mutex<[[f32; 2]; 4]> = std::sync::Mutex::new([[0.0; 2]; 4]);
    /// `GetTextureCoordinatesPerVertex` into the four kept coordinates.
    pub(crate) fn gb_coordinates_load(b: usize) {
        let p = bitmap(b);
        if !p.is_null() {
            let mut uv = GB_UVS.lock().unwrap_or_else(|e| e.into_inner());
            let base = uv.as_mut_ptr();
            // SAFETY: a live bitmap; the four coordinates live for the call
            unsafe {
                ee_ge_bmp_quad(p, Quad::Uvs, base.cast(), base.add(1).cast(), base.add(2).cast(), base.add(3).cast())
            };
        }
    }
    /// `SetTextureCoordinates` from the kept coordinates in the order `i0, i1, i2, i3`.
    pub(crate) fn gb_coordinates_set(b: usize, i0: u32, i1: u32, i2: u32, i3: u32) {
        let uv = *GB_UVS.lock().unwrap_or_else(|e| e.into_inner());
        bitmap_uvs(b, [uv[i0 as usize], uv[i1 as usize], uv[i2 as usize], uv[i3 as usize]]);
    }

    /// `ee_screenscpp_shell`'s cases on a toolkit control, a GE bitmap or the game window, answered here (LLE/UI round
    /// 13); `None` for the C++ host's other cases.
    pub(crate) fn shell_op(c: usize, op: u32, a: i64, b: i64, f: &[f32; 4]) -> Option<i64> {
        // ReleaseCapturedKeyboard's virtual (ee_ui lle_hosts.rs)
        use crate::screens::shells::{
            EE_SCREENS_SH_BG_COLOR, EE_SCREENS_SH_BG_OPACITY, EE_SCREENS_SH_FIRE, EE_SCREENS_SH_RELEASE_MOUSE,
        };
        use crate::screens::shells_dialog::EE_SCREENS_SH_FOCUSED_TEXT_COLOR;
        use crate::screens::shells_editor::{
            EE_SCREENS_SH_BITMAP_OFFSET, EE_SCREENS_SH_BITMAP_SCALE, EE_SCREENS_SH_SET_NORMAL,
            EE_SCREENS_SH_SET_PRESSED,
        };
        use crate::screens::shells_paint::EE_SCREENS_SH_WINDOW_SIZE;
        use crate::screens::shells_saved::{
            EE_SCREENS_SH_SG_INDEX, EE_SCREENS_SH_SG_NEW_PORTRAIT, EE_SCREENS_SH_SG_SET_TEXTURE, EE_SCREENS_SH_SG_SHIFT,
        };
        use crate::screens::shells_unit::{
            EE_SCREENS_SH_ALWAYS_DIRTY, EE_SCREENS_SH_BITMAP_ROTATION, EE_SCREENS_SH_KEYBOARD,
        };
        use ee_render::ge::bmpobj::ee_ge_bmp_set_rotation;
        use ee_ui::lle_hosts::ee_ui_control_virt;
        match op {
            EE_SCREENS_SH_BG_OPACITY => direct::control_set_bg(ui(c), false, [f[0], 0.0, 0.0, 0.0]),
            EE_SCREENS_SH_BG_COLOR => direct::control_set_bg(ui(c), true, [f[0], f[1], f[2], 0.0]),
            EE_SCREENS_SH_RELEASE_MOUSE => {
                direct::control_call(ui(c), C::ReleaseMouse, 0, 0);
            }
            EE_SCREENS_SH_FIRE => {
                direct::control_call(ui(c), C::FireTrigger, a as u32 as isize, 0);
            }
            EE_SCREENS_SH_KEYBOARD if a != 0 => {
                direct::control_call(ui(c), C::CaptureKeyboard, 0, 0);
            }
            // SAFETY: the shell's live control (ReleaseCapturedKeyboard: the toolkit's virtual)
            EE_SCREENS_SH_KEYBOARD => unsafe { ee_ui_control_virt(ui(c), 2, f.as_ptr()) },
            EE_SCREENS_SH_ALWAYS_DIRTY => sf_set_always_dirty(c, a != 0),
            EE_SCREENS_SH_SG_INDEX => return Some(ctl(c, 0, |r| r.mIndex) as i64),
            EE_SCREENS_SH_SG_SHIFT => return Some(key_pressed(ee_ui::lle_control::EeUiKeyPress::Shift) as i64),
            EE_SCREENS_SH_SET_NORMAL => um_button_set_normal(c, a as usize),
            EE_SCREENS_SH_SET_PRESSED => um_button_set_pressed(c, a as usize),
            EE_SCREENS_SH_BITMAP_OFFSET => {
                direct::button_call_f(ui(c), B::SetBitmapDrawOffset, 0, 0, &mut [f[0], f[1], 0.0, 0.0]);
            }
            EE_SCREENS_SH_FOCUSED_TEXT_COLOR => {
                direct::button_call_f(ui(c), B::SetFocusedTextColor, 0, 0, &mut [f[0], f[1], f[2], 0.0]);
            }
            EE_SCREENS_SH_BITMAP_SCALE => {
                let p = bitmap(a as usize);
                // SAFETY: a live bitmap
                unsafe { ee_ge_bmp_set_xy_scale(p, f[0], f[1]) }
            }
            EE_SCREENS_SH_BITMAP_ROTATION => {
                let p = bitmap(a as usize);
                // SAFETY: a live bitmap
                unsafe { ee_ge_bmp_set_rotation(p, f[0]) }
            }
            EE_SCREENS_SH_SG_NEW_PORTRAIT => return Some(bitmap_new() as i64),
            EE_SCREENS_SH_SG_SET_TEXTURE => bitmap_texture(a as usize, b as usize, sh_screen_index(c) as u32),
            EE_SCREENS_SH_WINDOW_SIZE => return Some(window_size(false) as i64 | (window_size(true) as i64) << 32),
            _ => return None,
        }
        Some(0)
    }

    // ---- the scratch values the C++ shims kept between calls, read and written here (LLE/UI round 13)

    /// A plain scratch slot's storage (`&EEScratch<T>(slot)`; zeros until written).
    fn scratch_mut<'a, T: Copy>(slot: EeScreensScratch) -> &'a mut T {
        // SAFETY: the slot's storage, sized and aligned for `T`, a plain type; the UI thread's
        unsafe {
            &mut *(ee_screens_scratch(slot, core::mem::size_of::<T>(), core::mem::align_of::<T>(), None) as *mut T)
        }
    }
    /// The dialog's font: `UIFontTable::CreateClosestFont(0x1c, height)`.
    pub(crate) fn dlg_font_create(height: i32) {
        *scratch_mut::<usize>(EeScreensScratch::kScratchDialogFont) = closest_font(0x1c, height as i32 as u32);
    }
    /// The button's text in the dialog's font.
    pub(crate) fn dlg_button_font(button: usize) {
        let t = text(button_text(button));
        if !t.is_null() {
            // SAFETY: the button's live text; the scratch font
            unsafe {
                ee_render::ge::smallobj::ee_ge_text_set_font(
                    t,
                    scratch::<usize>(EeScreensScratch::kScratchDialogFont) as *mut c_void,
                )
            }
        }
    }
    pub(crate) fn dlg_float(index: u32) -> f32 {
        scratch::<[f32; 9]>(EeScreensScratch::kScratchDialogFloats)[index as usize]
    }
    /// The unit hack's point (a `GE3DPoint`).
    pub(crate) fn uh_point_x() -> f32 {
        scratch::<[f32; 3]>(EeScreensScratch::kScratchUHPoint)[0]
    }
    pub(crate) fn uh_point_y() -> f32 {
        scratch::<[f32; 3]>(EeScreensScratch::kScratchUHPoint)[1]
    }
    pub(crate) fn uh_point_reset() {
        *scratch_mut::<[f32; 3]>(EeScreensScratch::kScratchUHPoint) = [0.0; 3];
    }
    /// The shells' screen line (a `GE3DLine`: the start, the direction).
    fn sh_line() -> [f32; 6] {
        scratch::<[f32; 6]>(EeScreensScratch::kScratchShLine)
    }
    pub(crate) fn sh_line_start_x() -> f32 {
        sh_line()[0]
    }
    pub(crate) fn sh_line_start_y() -> f32 {
        sh_line()[1]
    }
    pub(crate) fn sh_line_start_z() -> f32 {
        sh_line()[2]
    }
    pub(crate) fn sh_line_direction_x() -> f32 {
        sh_line()[3]
    }
    pub(crate) fn sh_line_direction_y() -> f32 {
        sh_line()[4]
    }
    pub(crate) fn sh_line_direction_z() -> f32 {
        sh_line()[5]
    }
    pub(crate) fn cur_set_shielded(shielded: bool) {
        *scratch_mut::<bool>(EeScreensScratch::kScratchCurShielded) = shielded;
    }
    pub(crate) fn cur_shielded() -> bool {
        scratch::<bool>(EeScreensScratch::kScratchCurShielded)
    }
    /// `gRasterizer->GetViewport(gScreenIndex).GetViewRectangle().Contains(GE2DPoint(x, y))`.
    pub(crate) fn rasterizer_view_contains(x: f32, y: f32) -> bool {
        let v = crate::gamecpp::rast::rast_on(screen_index()).viewport();
        // SAFETY: the live rasterizer's screen viewport
        let r = unsafe { (*v).view_rectangle };
        x >= r.left && x <= r.right && y >= r.top && y <= r.bottom
    }
    /// The same for `gMouse->mPosition`.
    pub(crate) fn cur_in_view() -> bool {
        let mut p = Ge2DPoint { x: 0.0, y: 0.0 };
        crate::rts::ge_direct::mouse_position(crate::gamecpp::globals::get!(gMouse) as usize, &mut p);
        rasterizer_view_contains(p.x, p.y)
    }
    /// `gGameWindowWidth` / `gGameWindowHeight` (the preferences' members).
    pub(crate) fn game_size_width() -> u32 {
        // SAFETY: the reference global's settings member
        unsafe { *(crate::gamecpp::global_objects::gGameWindowWidth.0 as *const u32) as u32 }
    }
    pub(crate) fn game_size_height() -> u32 {
        // SAFETY: as game_size_width
        unsafe { *(crate::gamecpp::global_objects::gGameWindowHeight.0 as *const u32) as u32 }
    }

    // ---- the map background's load: its scratch descriptions, rectangles and slots (LLE/UI round 13; the file, path
    // and surface calls stay the C++ shims')

    use ee_render::ge::texobj::EeGeSurfaceDescription as SurfDesc;

    /// `kSurfaceSystemMemory`, `kSurfaceTexture` (gestate.h).
    const SURFACE_SYSTEM_MEMORY: u32 = 4;
    const SURFACE_TEXTURE: u32 = 5;

    fn mb_desc<'a>() -> &'a mut SurfDesc {
        scratch_mut::<SurfDesc>(EeScreensScratch::kScratchMBDescription)
    }
    fn mb_cell<'a>() -> &'a mut SurfDesc {
        scratch_mut::<SurfDesc>(EeScreensScratch::kScratchMBCellDescription)
    }
    pub(crate) fn mb_file_clear() {
        *scratch_mut::<usize>(EeScreensScratch::kScratchMBFile) = 0;
    }
    pub(crate) fn mb_image_clear() {
        *scratch_mut::<usize>(EeScreensScratch::kScratchMBImage) = 0;
    }
    pub(crate) fn mb_file() -> bool {
        scratch::<usize>(EeScreensScratch::kScratchMBFile) != 0
    }
    pub(crate) fn mb_image() -> bool {
        scratch::<usize>(EeScreensScratch::kScratchMBImage) != 0
    }
    /// `GESurfaceDescription()`: zeros (its constructor's one store is `mNoAlpha = false`).
    pub(crate) fn mb_desc_reset() {
        *mb_desc() = SurfDesc::default();
    }
    pub(crate) fn mb_desc_pixel_format(surface: usize) {
        mb_desc().pixel_format = crate::rts::ge_direct::desc(surface).mPixelFormat;
    }
    pub(crate) fn mb_desc_pixel_depth(surface: usize) {
        mb_desc().pixel_depth = crate::rts::ge_direct::desc(surface).mPixelDepth;
    }
    pub(crate) fn mb_desc_system_memory() {
        mb_desc().kind = SURFACE_SYSTEM_MEMORY;
    }
    pub(crate) fn mb_desc_volatility(value: u32) {
        mb_desc().surface_volatility = value as u32;
    }
    pub(crate) fn mb_desc_m14(value: u32) {
        mb_desc().m14 = value as u32;
    }
    pub(crate) fn mb_desc_mip_levels(value: u32) {
        mb_desc().mip_level_count = value as i32;
    }
    pub(crate) fn mb_desc_3d(value: bool) {
        mb_desc().is_3d_renderable = value;
    }
    pub(crate) fn mb_desc_transparency(value: bool) {
        mb_desc().is_transparency_enabled = value;
    }
    pub(crate) fn mb_width() -> u32 {
        mb_desc().width as u32
    }
    pub(crate) fn mb_height() -> u32 {
        mb_desc().height as u32
    }
    pub(crate) fn mb_cell_desc() {
        *mb_cell() = *mb_desc();
    }
    pub(crate) fn mb_cell_texture() {
        mb_cell().kind = SURFACE_TEXTURE;
    }
    pub(crate) fn mb_cell_width(width: u32) {
        mb_cell().width = width as u32;
    }
    pub(crate) fn mb_cell_height(height: u32) {
        mb_cell().height = height as u32;
    }
    pub(crate) fn mb_source(left: f32, top: f32, right: f32, bottom: f32) {
        *scratch_mut::<GeRectangle>(EeScreensScratch::kScratchMBSource) = GeRectangle { left, top, right, bottom };
    }
    pub(crate) fn mb_destination(width: f32, height: f32) {
        *scratch_mut::<GeRectangle>(EeScreensScratch::kScratchMBDestination) =
            GeRectangle { left: 0.0, top: 0.0, right: width, bottom: height };
    }
    /// The image's source rectangle copied onto the cell's destination.
    pub(crate) fn mb_copy() -> i64 {
        let image = scratch::<usize>(EeScreensScratch::kScratchMBImage);
        let cell = scratch::<usize>(EeScreensScratch::kScratchMBCell);
        let source = scratch::<GeRectangle>(EeScreensScratch::kScratchMBSource);
        let destination = scratch::<GeRectangle>(EeScreensScratch::kScratchMBDestination);
        let (mut source, mut destination) = (source, destination);
        let r = |g: &mut GeRectangle| g as *mut GeRectangle as *mut f32;
        crate::rts::ge_direct::surf_copy(image, cell, r(&mut source), r(&mut destination)) as i64
    }

    // ---- more scratch values: the mouse modes' point, tile and range flag, the layout's parent rectangle, the texture
    // descriptions the command units' arrow and the mini map load with (LLE/UI round 13)

    /// The mouse modes' point (a `GE3DPoint`).
    fn with_md_point<R>(f: impl FnOnce(&mut [f32; 3]) -> R) -> R {
        f(scratch_mut::<[f32; 3]>(EeScreensScratch::kScratchMFPoint))
    }
    pub(crate) fn md_point_reset() {
        with_md_point(|p| *p = [0.0; 3]);
    }
    pub(crate) fn md_point_x() -> f32 {
        with_md_point(|p| p[0])
    }
    pub(crate) fn md_point_y() -> f32 {
        with_md_point(|p| p[1])
    }
    pub(crate) fn md_point_z() -> f32 {
        with_md_point(|p| p[2])
    }
    pub(crate) fn md_in_range_set(value: bool) {
        *scratch_mut::<bool>(EeScreensScratch::kScratchMFInRange) = value;
    }
    pub(crate) fn md_in_range() -> bool {
        scratch::<bool>(EeScreensScratch::kScratchMFInRange)
    }
    /// The wall placement's tile (an `EETileCoordinate`, two `long`s).
    pub(crate) fn mf_tile_x(x: i64) {
        scratch_mut::<[i32; 2]>(EeScreensScratch::kScratchMFTile)[0] = x as i32;
    }
    pub(crate) fn mf_tile_y(y: i64) {
        scratch_mut::<[i32; 2]>(EeScreensScratch::kScratchMFTile)[1] = y as i32;
    }
    pub(crate) fn um_parent_set(left: f32, top: f32, right: f32, bottom: f32) {
        *scratch_mut::<GeRectangle>(EeScreensScratch::kScratchUMParent) = GeRectangle { left, top, right, bottom };
    }
    /// `GETextureDescription{1, 0, gTexturePixelDepth, 0, false, false, true, true}`.
    fn plain_texture_description() -> ee_render::ge::texobj::EeGeTextureDescription {
        // SAFETY: the reference global's settings member
        let depth = unsafe { *(crate::gamecpp::global_objects::gTexturePixelDepth.0 as *const u32) };
        ee_render::ge::texobj::EeGeTextureDescription {
            surface_volatility: 1,
            pixel_depth: depth,
            has_alpha: true,
            create_mipmaps: true,
            ..Default::default()
        }
    }
    fn with_texture_description_slot<R>(
        slot: EeScreensScratch,
        f: impl FnOnce(&mut ee_render::ge::texobj::EeGeTextureDescription) -> R,
    ) -> R {
        f(scratch_mut(slot))
    }
    pub(crate) fn mm_set_description() {
        with_texture_description_slot(EeScreensScratch::kScratchMMDescription, |d| *d = plain_texture_description());
    }
    pub(crate) fn mm_description() -> usize {
        with_texture_description_slot(EeScreensScratch::kScratchMMDescription, |d| d as *mut _ as usize)
    }

    // ---- the keys, the settings, the window and the tables' plain reads (LLE/UI round 13)

    fn key_pressed(which: ee_ui::lle_control::EeUiKeyPress) -> bool {
        // `UIControl::<which>KeyPressed()` (ee_ui lle_control.rs)
        use ee_ui::lle_control::ee_ui_key_pressed;
        ee_ui_key_pressed(which)
    }
    /// `UIControl::ControlKeyPressed()`.
    pub(crate) fn ib_ctrl() -> bool {
        key_pressed(ee_ui::lle_control::EeUiKeyPress::Control)
    }
    /// `UIControl::ShiftKeyPressed()`.
    pub(crate) fn ib_shift() -> bool {
        key_pressed(ee_ui::lle_control::EeUiKeyPress::Shift)
    }
    pub(crate) fn sbt_shift() -> bool {
        ib_shift()
    }
    pub(crate) fn sleep(milliseconds: u32) {
        ee_base::plat_core::time::PlatSleep(milliseconds)
    }
    /// `ee_gamecpp_menu_width(gGameWindowWidth, gGameWindowHeight)`.
    pub(crate) fn menu_width() -> u32 {
        crate::gamecpp::posix_main::ee_gamecpp_menu_width(game_size_width() as u32, game_size_height() as u32) as u32
    }
    /// `gGamePreferences.mSettings.GetFullScreen()`.
    pub(crate) fn ui_full_screen() -> bool {
        crate::gamecpp::records::settings().mFullScreen
    }
    pub(crate) fn ct_form_id(table: usize) -> u32 {
        table_data(table).fields.form_id as u32
    }
    /// `SetBgColor(table->GetBackground())`.
    pub(crate) fn sf_bg_color_of_table(c: usize, table: usize) {
        let b = table_data(table).background;
        direct::control_set_bg(ui(c), true, [b.red, b.green, b.blue, 0.0]);
    }
    /// `&GetCopiedDrawRectangle()`.
    pub(crate) fn sh_copied_draw_rectangle(c: usize) -> usize {
        rect_address(c, true)
    }
    /// The status box's icon `icon`'s new bitmap.
    pub(crate) fn sb_new_bitmap(icon: i64) {
        let i = crate::screens::hud_fields::ee_screens_icon_bitmap(icon);
        if !i.is_null() {
            // SAFETY: the icon's live record
            unsafe { (*i).mBitmap = bitmap_new() as *mut c_void }
        }
    }

    // ---- the units' releases (`EEUnit::Dereference()`: ee_sim's unit view; LLE/UI round 13)

    pub(crate) fn su_unit_release(unit: usize) {
        crate::gamecpp::unit_dereference(unit as _);
    }
    /// The cursor's target.
    pub(crate) fn cur_release(ctx: usize) {
        // SAFETY: the cursor's live read record
        let target = unsafe { (*(ctx as *const crate::screens::hud_direct::EeScreensCursorRead)).target };
        crate::gamecpp::unit_dereference(target as _);
    }
    /// The form call's picked unit (`EEUIFMGFormCall`'s first base is its record).
    pub(crate) fn mf_picked_dereference(rec: usize) {
        // SAFETY: the live form call
        let picked = unsafe { (*(rec as *const crate::screens::hud_direct::EeScreensFormCallObjects)).mPicked };
        crate::gamecpp::unit_dereference(picked as _);
    }

    /// The dialog's float register `index` (`EE_SCREENS_DLG_FLOAT`: the value's bits).
    pub(crate) fn dlg_float_set(index: u32, bits: u32) {
        if let Some(v) = scratch_mut::<[f32; 9]>(EeScreensScratch::kScratchDialogFloats).get_mut(index as usize) {
            *v = f32::from_bits(bits);
        }
    }
    /// The dialog's layout rectangle's side `side` (left, top, right, bottom; `EE_SCREENS_DLG_SET_RECT`).
    pub(crate) fn dlg_rect_side(side: u32, bits: u32) {
        let r = scratch_mut::<GeRectangle>(EeScreensScratch::kScratchDialogRectangle);
        let v = f32::from_bits(bits);
        match side {
            0 => r.left = v,
            1 => r.top = v,
            2 => r.right = v,
            _ => r.bottom = v,
        }
    }
}
