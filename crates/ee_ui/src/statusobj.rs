//! `UIStatusBar` as a whole Rust object (R6 ui round 10): the text area and its copy, the text colour, the two texts
//! (C++ `GEText`s held by address), the value and its range and whether a text was copied, with every method of
//! `UIStatusBar.cpp` and the header's.
//!
//! The C++ `UIStatusBar` stays the type the loading screen and the controls table hold: its methods are one-line
//! forwarders to [`ee_ui_status_bar_call`], its constructor and destructor make and free this object, and every call
//! out is an [`EeUiOp`] through its host. The bar's two rhombi (the bar and its copy for drawing) are this object's
//! (LLE/UI round 11: once C++ members): GE shells drawn and set directly (draw2d.rs); a replay's rhombus ops name
//! them 0 (the bar) and 1 (the copy).
//!
//! The arithmetic is round 7's (`status.rs`, pinned by its golden).

use core::ffi::c_void;
use std::sync::{Arc, Mutex};

use crate::draw2d;
use crate::obj::{read_buf, EeUiHostFn, EeUiOp as Op, Host};
use crate::rect::UiRect;
use crate::status;

/// The inward calls (the C++ shim's methods).
#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EeUiStatusBarCall {
    /// `ChangeFont(a)`.
    ChangeFont = 1,
    /// `CopyData()` -> the base's result.
    CopyData = 2,
    /// `DrawPolygons()`.
    DrawPolygons = 3,
    /// `DrawTextA()`.
    DrawText = 4,
    /// `GetCurrentRangeValue()`.
    CurrentRangeValue = 5,
    /// `GetGEText()`.
    Text = 6,
    /// `GetMaxRange()`.
    MaxRange = 7,
    /// `GetMinRange()`.
    MinRange = 8,
    /// `GetRange()`: max - min + 1.
    Range = 9,
    /// `SetCurrentRangeValue(a)`.
    SetCurrentRangeValue = 10,
    /// `SetFocusedTextColor(f[0..3])`.
    SetFocusedTextColor = 11,
    /// `SetLocation(f[0], f[1])`.
    SetLocation = 12,
    /// `SetRange(a, b)`.
    SetRange = 13,
    /// `SetStatusBarOpacity(f[0])`.
    SetStatusBarOpacity = 14,
    /// `SetStatusBarColor(f[0..3])`.
    SetStatusBarColor = 15,
    /// `SetText(*(const UWideString*)a, font b)`.
    SetText = 16,
}

#[derive(Clone, Copy, Debug)]
struct State {
    text_rect: UiRect,
    copied_text_rect: UiRect,
    text_color: [f32; 3],
    /// the bar's colour (`SetStatusBarColor`; black from the constructor)
    bar_color: [f32; 3],
    text: isize,
    copied_text: isize,
    current: i32,
    min: i32,
    max: i32,
    has_copied_text: bool,
}

/// The bar's two rhombi: GE shells in the game, the replays' 0 and 1.
#[derive(Clone, Copy, Debug)]
struct Rhombi {
    bar: isize,
    copy: isize,
}

impl Rhombi {
    #[cfg(not(test))]
    fn new() -> Self {
        let n = || crate::lle_hosts::ge::rhombus_new() as isize;
        Rhombi { bar: n(), copy: n() }
    }
    #[cfg(test)]
    fn new() -> Self {
        Rhombi { bar: BAR, copy: COPY }
    }
    #[cfg(not(test))]
    fn free(self) {
        // SAFETY: made by new, freed once (the object's release)
        unsafe {
            crate::lle_hosts::ge::prim_delete(self.bar as usize);
            crate::lle_hosts::ge::prim_delete(self.copy as usize);
        }
    }
    #[cfg(test)]
    fn free(self) {}
}

/// The Rust UIStatusBar.
pub struct EeUiStatusBar {
    host: Host,
    s: Mutex<State>,
    rh: Rhombi,
}

/// Typed shared reference to a [`EeUiStatusBar`].
pub type StatusBarRef = Arc<EeUiStatusBar>;

const BAR: isize = 0;
const COPY: isize = 1;

impl EeUiStatusBar {
    /// The constructor's part after `UIControl`'s: an empty range, no text, white text, the bar's rhombus half a pixel
    /// outside the control, opaque and black, and the text area inset by the border.
    pub fn new(host: Host, border: u32) -> Self {
        let rect = host.rect();
        let bar = UiRect::new(rect.left - 0.5, rect.top - 0.5, rect.right + 0.5, rect.bottom + 0.5);
        let rh = Rhombi::new();
        let o = EeUiStatusBar {
            host,
            rh,
            s: Mutex::new(State {
                text_rect: status::inset(rect, border),
                copied_text_rect: UiRect::default(),
                text_color: [1.0, 1.0, 1.0],
                bar_color: [0.0; 3],
                text: 0,
                copied_text: 0,
                current: 0,
                min: 0,
                max: 0,
                has_copied_text: false,
            }),
        };
        o.set_rect(BAR, bar);
        o.set_opacity(1.0);
        o.set_color([0.0; 3]);
        o
    }

    /// The rhombus `which` (BAR, COPY) as the GE shell (the replay's index).
    fn rh(&self, which: isize) -> isize {
        if which == BAR {
            self.rh.bar
        } else {
            self.rh.copy
        }
    }
    fn set_rect(&self, which: isize, r: UiRect) {
        let p = self.rh(which);
        draw2d::rhombus_set_rect(p, r, || self.host.op_rect(Op::RhombusSetRect, p, 0, r));
    }
    fn rect(&self, which: isize) -> UiRect {
        let p = self.rh(which);
        draw2d::rhombus_rect(p, || self.host.get_rect(Op::RhombusRect, p))
    }
    fn set_opacity(&self, o: f32) {
        let p = self.rh.bar;
        draw2d::rhombus_set_opacity(p, o, || {
            self.host.op_f(Op::RhombusSetOpacity, p, 0, 0, 0, &mut [o, 0.0, 0.0, 0.0])
        });
    }
    fn set_color(&self, c: [f32; 3]) {
        self.with_st(|s| s.bar_color = c);
        let p = self.rh.bar;
        draw2d::rhombus_set_color(p, c, || {
            self.host.op_f(Op::RhombusSetColor, p, 0, 0, 0, &mut [c[0], c[1], c[2], 0.0])
        });
    }

    fn st(&self) -> State {
        *self.s.lock().unwrap_or_else(|e| e.into_inner())
    }
    fn with_st<R>(&self, f: impl FnOnce(&mut State) -> R) -> R {
        f(&mut self.s.lock().unwrap_or_else(|e| e.into_inner()))
    }

    /// The bar's colour (the last `SetStatusBarColor`, black before one): read by the iced screens that stand in for
    /// the control.
    pub fn bar_color(&self) -> [f32; 3] {
        self.st().bar_color
    }

    /// The destructor: the two texts, when made, and the rhombi.
    pub fn release(&self) {
        self.rh.free();
        let s = self.st();
        if s.text != 0 {
            self.host.op(Op::TextDelete, s.text, 0, 0, 0);
            self.host.op(Op::TextDelete, s.copied_text, 0, 0, 0);
        }
    }

    pub fn copy_data(&self) -> isize {
        let h = &self.host;
        let border = h.op(Op::BorderThickness, 0, 0, 0, 0) as u32;
        let r = h.op(Op::BaseCopyData, 0, 0, 0, 0);
        draw2d::rhombus_assign(self.rh.copy, self.rh.bar, || h.op(Op::RhombusCopy, 0, 0, 0, 0));
        if let Some(fill) = status::copy_fill(self.rect(COPY), border) {
            self.set_rect(COPY, fill);
        }
        let s = self.st();
        if s.text != 0 && h.op(Op::TextLength, s.text, 0, 0, 0) > 0 {
            let e = h.get_point(Op::TextExtent, s.text);
            let t = status::copy_text(s.text_rect, (e.x, e.y));
            self.with_st(|s| s.copied_text_rect = t);
            h.op(Op::TextCopy, s.copied_text, s.text, 0, 0);
            self.with_st(|s| s.has_copied_text = true);
        } else {
            self.with_st(|s| s.has_copied_text = false);
        }
        r
    }

    pub fn draw_polygons(&self) -> isize {
        let mut r = self.host.op(Op::BaseDrawPolygons, 0, 0, 0, 0);
        if self.rect(COPY).width() > 0.0 {
            let p = self.rh.copy;
            r = draw2d::rhombus(p, || self.host.op(Op::RhombusDraw, p, 0, 0, 0));
        }
        r
    }

    pub fn draw_text(&self) -> isize {
        let mut r = self.host.op(Op::BaseDrawText, 0, 0, 0, 0);
        let s = self.st();
        if s.has_copied_text {
            self.host.op_point(Op::TextSetLocation, s.copied_text, s.copied_text_rect.top_left());
            r = self.host.op_rect(Op::DrawClippedText, s.copied_text, 0, s.copied_text_rect);
        }
        r
    }

    pub fn set_current_range_value(&self, value: i32) {
        let s = self.st();
        let width = self.host.op(Op::Width, 0, 0, 0, 0) as u32;
        let (value, fill) = status::fill(value, s.min, s.max, width, self.rect(BAR));
        self.set_rect(BAR, fill);
        if self.st().current != value {
            self.with_st(|s| s.current = value);
            self.host.op(Op::SetDirty, 1, 0, 0, 0);
        }
    }

    pub fn set_location(&self, x: f32, y: f32) {
        let h = &self.host;
        h.op_f(Op::BaseSetLocation, 0, 0, 0, 0, &mut [x, y, 0.0, 0.0]);
        let border = h.op(Op::BorderThickness, 0, 0, 0, 0) as u32;
        let (fill, text) = status::location(h.rect(), border);
        self.set_rect(BAR, fill);
        self.set_current_range_value(self.st().current);
        self.with_st(|s| s.text_rect = text);
    }

    /// One inward call; `buf` holds the four float arguments.
    pub fn call_f(&self, call: EeUiStatusBarCall, a: isize, b: isize, buf: &[f32; 4]) -> isize {
        type C = EeUiStatusBarCall;
        let h = &self.host;
        match call {
            C::ChangeFont => {
                let s = self.st();
                if s.text != 0 {
                    h.op(Op::TextSetFont, s.text, a, 0, 0);
                    h.op(Op::TextSetFont, s.copied_text, a, 0, 0);
                }
            }
            C::CopyData => return self.copy_data(),
            C::DrawPolygons => return self.draw_polygons(),
            C::DrawText => return self.draw_text(),
            C::CurrentRangeValue => return self.st().current as isize,
            C::Text => return self.st().text,
            C::MaxRange => return self.st().max as isize,
            C::MinRange => return self.st().min as isize,
            C::Range => {
                let s = self.st();
                return (s.max.wrapping_sub(s.min) as u32).wrapping_add(1) as isize;
            }
            C::SetCurrentRangeValue => self.set_current_range_value(a as i32),
            C::SetFocusedTextColor => self.with_st(|s| s.text_color = [buf[0], buf[1], buf[2]]),
            C::SetLocation => self.set_location(buf[0], buf[1]),
            C::SetRange => {
                self.with_st(|s| {
                    s.min = a as u32 as i32;
                    s.max = b as u32 as i32;
                });
                self.set_current_range_value(a as u32 as i32);
            }
            C::SetStatusBarOpacity => self.set_opacity(buf[0]),
            C::SetStatusBarColor => self.set_color([buf[0], buf[1], buf[2]]),
            C::SetText => {
                if self.st().text == 0 {
                    let t = h.op(Op::TextCreate, b, 0, 0, 0);
                    self.with_st(|s| s.text = t);
                    let c = h.op(Op::TextCreate, b, 0, 0, 0);
                    self.with_st(|s| s.copied_text = c);
                }
                h.op(Op::TextSetText, self.st().text, a, 0, 0);
                h.op(Op::SetDirty, 1, 0, 0, 0);
            }
        }
        0
    }

    /// One inward call; `f` points at four floats (or is NULL for the calls without).
    ///
    /// # Safety
    /// `f` is NULL or four live floats.
    pub unsafe fn call(&self, call: EeUiStatusBarCall, a: isize, b: isize, f: *mut f32) -> isize {
        // SAFETY: the contract
        let buf = unsafe { read_buf(f) };
        self.call_f(call, a, b, &buf)
    }
}

// ---- the C ABI

/// A new Rust status bar for the C++ `bar` (its `UIControl` part constructed with `border`).
pub fn ee_ui_status_bar_new(bar: *mut c_void, host: EeUiHostFn, border: u32) -> StatusBarRef {
    crate::direct::made_ref(
        crate::direct::Kind::StatusBar,
        bar,
        Arc::new(EeUiStatusBar::new(Host::new(bar, host), border)),
    )
}

/// The destructor: deletes the texts and unregisters the object.
pub fn ee_ui_status_bar_free(bar: &EeUiStatusBar) {
    crate::direct::forget_cpp(crate::direct::Kind::StatusBar, bar.host.obj_ptr());
    bar.release();
}

/// One of UIStatusBar's methods ([`EeUiStatusBarCall`]).
pub fn ee_ui_status_bar_call_f(
    bar: &EeUiStatusBar,
    call: EeUiStatusBarCall,
    a: isize,
    b: isize,
    f: &[f32; 4],
) -> isize {
    bar.call_f(call, a, b, f)
}

/// One of UIStatusBar's methods ([`EeUiStatusBarCall`]).
///
/// # Safety
/// `f` is NULL or four live floats.
pub unsafe fn ee_ui_status_bar_call(
    bar: &EeUiStatusBar,
    call: EeUiStatusBarCall,
    a: isize,
    b: isize,
    f: *mut f32,
) -> isize {
    // SAFETY: the contract
    unsafe { bar.call(call, a, b, f) }
}

#[cfg(test)]
#[path = "statusobj_tests.rs"]
mod tests;
