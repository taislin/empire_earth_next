//! The Windows skin's button base, MSButtonBase, as a whole Rust object (R6 WON round 35): every push button, tab,
//! list header, check box, radio button and MS label of the lobby's Windows look. The original's MSButtonBase.cpp
//! with its state: the standard and own text colours, the two alignments, the focus style, the four text pads, the
//! transparent and fit-to-text flags.
//!
//! The C++ `MSButtonBase` stays the type the lobby and its subclasses hold (a `Button` in the tree, its vtable); its
//! virtuals and methods are one-line forwarders to `ee_won_msbtn_call`, and every call out is an op of the
//! component op table (`guihost`). The C++ keeps the wrapped text `mText` (the fixture, the lobby, `GetText` and the
//! header button's paint read it): `SetTextHook` sets it in C++ before the Rust steps, and the text's own calls are
//! the `Wrap*` ops and the `Draw` op's text slot. The button's and component's methods are `SkinBtn` ops
//! (`EeWonSkinBtn`).

use ee_won_core::handles::StateCell as RefCell;
use std::ffi::c_void;
use std::ops::Deref;
use std::sync::Arc;

use crate::guidraw::{
    EeWonDrawOp, EE_WON_DRAW_DOTTED_RECT, EE_WON_DRAW_FILL_RECT, EE_WON_DRAW_SET_COLOR, EE_WON_DRAW_SET_SYS_COLOR,
    EE_WON_DRAW_TEXT, EE_WON_DRAW_TRANSLATE,
};
use crate::guihost::{EeWonGuiField as F, EeWonGuiHostFn, EeWonGuiOp as Op, EeWonSkinBtn as Sb};

/// `HorzAlign_Center`, `HorzAlign_Right`; `VertAlign_Center`, `VertAlign_Bottom`.
const ALIGN_CENTER: u8 = 1;
const ALIGN_FAR: u8 = 2;
/// `FocusStyle_AroundWindow`, `FocusStyle_AroundText`.
const FOCUS_AROUND_WINDOW: u8 = 1;
const FOCUS_AROUND_TEXT: u8 = 2;
/// `StandardColor_3DFace`, `_3DHilight`, `_ButtonText`, `_GrayText`, `_Text` (the C++ host asserts `_Text`).
const SYS_3D_FACE: i32 = 1;
const SYS_3D_HILIGHT: i32 = 2;
const SYS_BUTTON_TEXT: i32 = 5;
const SYS_GRAY_TEXT: i32 = 6;
const SYS_TEXT: i32 = 14;

/// The subclass whose box a `BoxInit` / `BoxPaint` call makes (`MSCheckbox`, `MSRadioButton`); the painter op's
/// `b`.
#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EeWonMsBox {
    /// `MSCheckbox`: its `CheckboxPainter`.
    Checkbox = 0,
    /// `MSRadioButton`: its `RadioPainter`.
    Radio = 1,
}

/// A field of the button base (`Get` / `Set` calls). A set stores what the original's member held: the
/// alignments, focus style and pads as `unsigned char`.
#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EeWonMsBtnField {
    /// `mStandardTextColor`.
    StandardTextColor = 1,
    /// `mTextColor` (-1: the standard colour).
    TextColor,
    /// `mHAlign` (the field alone; `SetHorzAlign` also centres the text).
    HAlign,
    /// `mVAlign`.
    VAlign,
    /// `mFocusStyle`.
    FocusStyle,
    /// `mTopTextPad`.
    TopTextPad,
    /// `mBottomTextPad`.
    BottomTextPad,
    /// `mLeftTextPad`.
    LeftTextPad,
    /// `mRightTextPad`.
    RightTextPad,
    /// `mIsTransparent` (the flag alone; `SetTransparent` also grabs the background).
    Transparent,
    /// `mAdjustHeightToFitText` (the flag alone).
    AdjustHeight,
}

/// The inward calls (the C++ shell's virtuals and methods).
#[repr(u32)]
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EeWonMsBtnCall {
    /// `Virtual08` (SizeChanged).
    SizeChanged = 1,
    /// `GetDesiredSize(*a, *b)` (`a`, `b` point at i32s).
    DesiredSize,
    /// `SetTextHook`'s step after the C++ set the text: `AdjustHeightToFitText`.
    TextSet,
    /// `SetTransparent(a != 0)`.
    SetTransparent,
    /// `SetAdjustHeightToFitText(a != 0)`.
    SetAdjustHeightToFitText,
    /// `AdjustHeightToFitText()`.
    AdjustHeightToFitText,
    /// `DrawButtonText(*a, b, c)` (`a` the Graphics).
    DrawButtonText,
    /// the field `a` (`EeWonMsBtnField`).
    Get,
    /// the field `a` = `b`.
    Set,
    /// `SetHorzAlign(a)`: the field, then the text centred when it is `HorzAlign_Center`.
    SetHorzAlign,
    /// `SetStandardTextColor(a)`: the standard colour, the own colour -1.
    SetStandardTextColor,
    /// `IncrementHorzTextPad(a, b)` (each pad plus the low byte, as `unsigned char`).
    IncrementHorzTextPad,
    /// `IncrementVertTextPad(a, b)`.
    IncrementVertTextPad,
    /// the subclass `a`'s (`EeWonMsBox`) `Init()`, its box `b` pixels wide.
    BoxInit,
    /// the subclass `a`'s `Paint(*b)`, its box `c` pixels high.
    BoxPaint,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
struct State {
    standard_text_color: i32,
    text_color: i32,
    h_align: u8,
    v_align: u8,
    focus_style: u8,
    top_pad: u8,
    bottom_pad: u8,
    left_pad: u8,
    right_pad: u8,
    transparent: bool,
    adjust_height: bool,
}

/// The Rust MSButtonBase.
pub struct EeWonMsButton {
    comp: usize,
    host: EeWonGuiHostFn,
    st: RefCell<State>,
}

/// Typed `Arc` handle to a live `EeWonMsButton`.
#[derive(Clone)]
pub struct MsBtnRef(Arc<EeWonMsButton>);

impl Deref for MsBtnRef {
    type Target = EeWonMsButton;
    fn deref(&self) -> &EeWonMsButton {
        &self.0
    }
}

impl MsBtnRef {
    /// A new Rust MSButtonBase for `component`, registered for `component`.
    pub fn new(component: *mut c_void, host: EeWonGuiHostFn) -> Self {
        let arc = Arc::new(EeWonMsButton::new(component, host));
        crate::registry::register_widget(component as usize, &arc, Some(crate::compkind::msbtn_layer));
        Self(arc)
    }

    pub(crate) fn into_arc(self) -> Arc<EeWonMsButton> {
        self.0
    }
}

impl Drop for EeWonMsButton {
    fn drop(&mut self) {
        crate::registry::cleanup_dead::<EeWonMsButton>(self.comp);
    }
}

fn draw_op(kind: i32, args: &[i32]) -> EeWonDrawOp {
    let mut o = EeWonDrawOp { kind, ..Default::default() };
    let slots = [&mut o.a, &mut o.b, &mut o.c, &mut o.d, &mut o.e, &mut o.f, &mut o.g, &mut o.h];
    for (s, v) in slots.into_iter().zip(args) {
        *s = *v;
    }
    o
}

impl EeWonMsButton {
    /// The constructor's state (the C++ constructor makes the wrapped text first, unwrapped, in the MSButton font):
    /// the button text colour, centred both ways, the focus around the window, 2-pixel pads.
    pub fn new(comp: *mut c_void, host: EeWonGuiHostFn) -> Self {
        EeWonMsButton {
            comp: comp as usize,
            host,
            st: RefCell::new(State {
                standard_text_color: SYS_BUTTON_TEXT,
                text_color: -1,
                h_align: ALIGN_CENTER,
                v_align: ALIGN_CENTER,
                focus_style: FOCUS_AROUND_WINDOW,
                top_pad: 2,
                bottom_pad: 2,
                left_pad: 2,
                right_pad: 2,
                transparent: false,
                adjust_height: false,
            }),
        }
    }

    fn st(&self) -> State {
        *self.st.borrow()
    }
    fn op(&self, op: Op, a: isize, b: isize, c: isize) -> isize {
        if let Some(r) =
            crate::registry::base_op(self.comp as isize, crate::registry::EeWonGuiBase::Component, op, a, b, c)
        {
            return r;
        }
        if let Some(r) = crate::gamewin::common_op(self.comp as isize, op, a, b, c) {
            return r;
        }
        if let Some(r) = crate::wrapobj::wrap_host_op(crate::wrapobj::msbtn_text(self.comp as isize), op, a) {
            return r;
        }
        if let Some(r) = self.game_paint(op, a, b) {
            return r;
        }
        match self.host {
            Some(h) => h(self.comp as *mut c_void, op, a, b, c, 0),
            None => 0,
        }
    }
    fn sb(&self, which: Sb, b: isize, c: isize) -> isize {
        self.op(Op::SkinBtn, which as isize, b, c)
    }
    /// The game's draws (R6 WON GUI round 44: MSButtonBase's host went): the check box's or radio button's default
    /// painter (13 x 13, pressed and checked as the button is) and a draw with the wrapped text as its slot.
    fn game_paint(&self, op: Op, a: isize, b: isize) -> Option<isize> {
        if !crate::compobj::is_real_game() {
            return None;
        }
        match op {
            Op::SkinBoxPainter => {
                use crate::mspaint::{
                    EeWonMsPaint, EeWonMsPaintKind as P, EE_WON_MSPAINT_CHECKED, EE_WON_MSPAINT_PRESSED,
                };
                let mut flags = 0;
                if self.sb(Sb::IsPressed, 0, 0) != 0 {
                    flags |= EE_WON_MSPAINT_PRESSED;
                }
                if self.sb(Sb::IsChecked, 0, 0) != 0 {
                    flags |= EE_WON_MSPAINT_CHECKED;
                }
                let kind = if b == EeWonMsBox::Checkbox as isize { P::Check } else { P::Radio };
                let p = EeWonMsPaint { kind, flags, width: 13, height: 13, a: 0, b: 0, c: 0, d: 0, e: 0 };
                // SAFETY: the live Graphics `a` (the op's contract)
                unsafe { crate::gfxrun::ee_won_graphics_paint(a as *mut crate::gfxrun::EeWonGraphics, &p) };
                Some(0)
            }
            Op::Draw => {
                let slots = crate::gfxrun::EeWonDrawSlots {
                    text: crate::wrapobj::msbtn_text(self.comp as isize)? as *mut std::ffi::c_void,
                    ..Default::default()
                };
                // SAFETY: the live Graphics `a` and operation `b` (Draw's contract); the button's live wrapped text
                unsafe { crate::leafpaint::draw_one(a, b, &slots) };
                Some(0)
            }
            _ => None,
        }
    }
    fn width(&self) -> i32 {
        self.op(Op::Get, F::Width as isize, 0, 0) as i32
    }
    fn height(&self) -> i32 {
        self.op(Op::Get, F::Height as isize, 0, 0) as i32
    }
    fn text_width(&self) -> i32 {
        self.op(Op::WrapWidth, 0, 0, 0) as i32
    }
    fn text_height(&self) -> i32 {
        self.op(Op::WrapHeight, 0, 0, 0) as i32
    }
    fn draw(&self, g: isize, kind: i32, args: &[i32]) {
        let o = draw_op(kind, args);
        self.op(Op::Draw, g, &o as *const EeWonDrawOp as isize, 0);
    }

    /// `GetDesiredSize`: the text's size plus the pads.
    pub fn desired_size(&self) -> (i32, i32) {
        let s = self.st();
        let w = self.text_width().wrapping_add(s.left_pad as i32).wrapping_add(s.right_pad as i32);
        let h = self.text_height().wrapping_add(s.top_pad as i32).wrapping_add(s.bottom_pad as i32);
        (w, h)
    }

    /// `SetTransparent`: the flag; a transparent button grabs the background behind it.
    pub fn set_transparent(&self, transparent: bool) {
        self.st.borrow_mut().transparent = transparent;
        if transparent {
            self.sb(Sb::SetGrabBG, 0, 0);
        }
    }

    /// `AdjustHeightToFitText`: the height set to the text's plus the vertical pads, when fitting is on.
    pub fn adjust_height_to_fit_text(&self) {
        let s = self.st();
        if !s.adjust_height {
            return;
        }
        let (t, b) = (s.top_pad as i32, s.bottom_pad as i32);
        if self.height().wrapping_sub(t).wrapping_sub(b) != self.text_height() {
            let w = self.width();
            let h = self.text_height().wrapping_add(t).wrapping_add(b);
            self.op(Op::SetSize, w as isize, h as isize, 0);
        }
    }

    /// `SetAdjustHeightToFitText`: refits at once when the flag changes.
    pub fn set_adjust_height_to_fit_text(&self, adjust: bool) {
        if adjust == self.st().adjust_height {
            return;
        }
        self.st.borrow_mut().adjust_height = adjust;
        self.adjust_height_to_fit_text();
    }

    /// `Virtual08`: the base's, the text wrapped to the width inside the pads, then the height refitted.
    pub fn size_changed(&self) {
        self.op(Op::BaseSizeChanged, 0, 0, 0);
        let s = self.st();
        let w = self.width().wrapping_sub(s.left_pad as i32).wrapping_sub(s.right_pad as i32);
        self.op(Op::WrapSetMaxWidth, w as isize, 0, 0);
        self.adjust_height_to_fit_text();
    }

    /// The text colour: the standard one when the own colour is negative.
    fn text_color(&self, g: isize, s: &State) {
        if s.text_color < 0 {
            self.draw(g, EE_WON_DRAW_SET_SYS_COLOR, &[s.standard_text_color]);
        } else {
            self.draw(g, EE_WON_DRAW_SET_COLOR, &[s.text_color]);
        }
    }

    /// `DrawButtonText`: the text by the alignments inside the pads (embossed grey when disabled), and the focus
    /// rectangle around the window or the text once the parent has used the dialog keys.
    pub fn draw_button_text(&self, g: isize, xoff: i32, yoff: i32) {
        let text_width = self.text_width();
        let text_height = self.text_height();
        let s = self.st();
        let (l, t, r, b) = (s.left_pad as i32, s.top_pad as i32, s.right_pad as i32, s.bottom_pad as i32);
        let width = self.width().wrapping_sub(l).wrapping_sub(r);
        let height = self.height().wrapping_sub(t).wrapping_sub(b);
        let mut x = match s.h_align {
            ALIGN_CENTER => width.wrapping_sub(text_width) / 2,
            ALIGN_FAR => width.wrapping_sub(text_width),
            _ => 0,
        };
        let mut y = match s.v_align {
            ALIGN_CENTER => height.wrapping_sub(text_height) / 2,
            ALIGN_FAR => height.wrapping_sub(text_height),
            _ => 0,
        };
        x = x.wrapping_add(xoff.wrapping_add(l));
        y = y.wrapping_add(yoff.wrapping_add(t));
        if self.sb(Sb::IsDisabled, 0, 0) != 0 {
            self.draw(g, EE_WON_DRAW_SET_SYS_COLOR, &[SYS_3D_HILIGHT]);
            self.draw(g, EE_WON_DRAW_TEXT, &[0, x.wrapping_add(1), y.wrapping_add(1)]);
            self.draw(g, EE_WON_DRAW_SET_SYS_COLOR, &[SYS_GRAY_TEXT]);
        } else {
            self.text_color(g, &s);
        }
        self.draw(g, EE_WON_DRAW_TEXT, &[0, x, y]);
        if self.sb(Sb::HasFocus, 0, 0) == 0 {
            return;
        }
        let parent = self.sb(Sb::Parent, 0, 0);
        if parent == 0 || self.sb(Sb::UsedDialogKeys, parent, 0) == 0 {
            return;
        }
        // the state again: the parent's calls cannot reach this button's setters, but the original read its members
        // here
        let s = self.st();
        self.text_color(g, &s);
        match s.focus_style {
            FOCUS_AROUND_WINDOW => {
                let (w, h) = (self.width(), self.height());
                self.draw(g, EE_WON_DRAW_DOTTED_RECT, &[4, 3, w.wrapping_sub(8), h.wrapping_sub(7)]);
            }
            FOCUS_AROUND_TEXT => self.draw(
                g,
                EE_WON_DRAW_DOTTED_RECT,
                &[x.wrapping_sub(1), y.wrapping_sub(1), text_width.wrapping_add(2), text_height.wrapping_add(2)],
            ),
            _ => {}
        }
    }

    fn get(&self, f: EeWonMsBtnField) -> i32 {
        let s = self.st();
        type B = EeWonMsBtnField;
        match f {
            B::StandardTextColor => s.standard_text_color,
            B::TextColor => s.text_color,
            B::HAlign => s.h_align as i32,
            B::VAlign => s.v_align as i32,
            B::FocusStyle => s.focus_style as i32,
            B::TopTextPad => s.top_pad as i32,
            B::BottomTextPad => s.bottom_pad as i32,
            B::LeftTextPad => s.left_pad as i32,
            B::RightTextPad => s.right_pad as i32,
            B::Transparent => s.transparent as i32,
            B::AdjustHeight => s.adjust_height as i32,
        }
    }

    fn set(&self, f: EeWonMsBtnField, v: i32) {
        let mut s = self.st.borrow_mut();
        type B = EeWonMsBtnField;
        match f {
            B::StandardTextColor => s.standard_text_color = v,
            B::TextColor => s.text_color = v,
            B::HAlign => s.h_align = v as u8,
            B::VAlign => s.v_align = v as u8,
            B::FocusStyle => s.focus_style = v as u8,
            B::TopTextPad => s.top_pad = v as u8,
            B::BottomTextPad => s.bottom_pad = v as u8,
            B::LeftTextPad => s.left_pad = v as u8,
            B::RightTextPad => s.right_pad = v as u8,
            B::Transparent => s.transparent = v != 0,
            B::AdjustHeight => s.adjust_height = v != 0,
        }
    }

    /// `SetHorzAlign`: the field, then the text centred or not.
    pub fn set_horz_align(&self, align: i32) {
        self.st.borrow_mut().h_align = align as u8;
        let centered = self.st().h_align == ALIGN_CENTER;
        self.op(Op::WrapSetCentered, centered as isize, 0, 0);
    }

    /// `MSCheckbox::Init`: left-aligned text after the box in the text colour, the focus around the text, and
    /// focus wanted.
    pub fn box_init(&self, kind: EeWonMsBox, box_width: i32) {
        match kind {
            EeWonMsBox::Checkbox => {
                {
                    let mut s = self.st.borrow_mut();
                    s.standard_text_color = SYS_TEXT;
                    s.text_color = -1;
                    s.h_align = 0;
                    s.focus_style = FOCUS_AROUND_TEXT;
                    s.left_pad = box_width.wrapping_add(4) as u8;
                }
                self.sb(Sb::SetWantFocus, 1, 0);
            }
            EeWonMsBox::Radio => {
                self.sb(Sb::SetButtonFlags, 8, 1);
                let mut s = self.st.borrow_mut();
                s.h_align = 0;
                s.focus_style = FOCUS_AROUND_TEXT;
                s.left_pad = box_width.wrapping_add(4) as u8;
            }
        }
    }

    /// `MSCheckbox::Paint`: the base's, the face unless transparent, the box placed by the vertical alignment
    /// between the vertical pads and drawn by the subclass's painter function, then the text.
    pub fn box_paint(&self, kind: EeWonMsBox, g: isize, box_height: i32) {
        self.op(Op::BasePaint, g, 0, 0);
        self.draw(g, EE_WON_DRAW_SET_SYS_COLOR, &[SYS_3D_FACE]);
        if !self.st().transparent {
            let (w, h) = (self.width(), self.height());
            self.draw(g, EE_WON_DRAW_FILL_RECT, &[0, 0, w, h]);
        }
        let s = self.st();
        let (t, b) = (s.top_pad as i32, s.bottom_pad as i32);
        let rest = self.height().wrapping_sub(box_height).wrapping_sub(t).wrapping_sub(b);
        let y = match s.v_align {
            ALIGN_CENTER => rest / 2,
            ALIGN_FAR => rest,
            _ => 0,
        };
        self.draw(g, EE_WON_DRAW_TRANSLATE, &[0, t.wrapping_add(y)]);
        self.op(Op::SkinBoxPainter, g, kind as isize, 0);
        let t = self.st().top_pad as i32;
        self.draw(g, EE_WON_DRAW_TRANSLATE, &[0, y.wrapping_neg().wrapping_sub(t)]);
        self.draw_button_text(g, 0, 0);
    }

    /// One inward call.
    pub fn call(&self, call: EeWonMsBtnCall, a: isize, b: isize, c: isize) -> isize {
        type C = EeWonMsBtnCall;
        let (ai, bi) = (a as i32, b as i32);
        match call {
            C::SizeChanged => self.size_changed(),
            C::DesiredSize => {
                let (w, h) = self.desired_size();
                // SAFETY: the C++ passes two live ints
                unsafe {
                    *(a as *mut i32) = w;
                    *(b as *mut i32) = h;
                }
            }
            C::TextSet | C::AdjustHeightToFitText => self.adjust_height_to_fit_text(),
            C::SetTransparent => self.set_transparent(a != 0),
            C::SetAdjustHeightToFitText => self.set_adjust_height_to_fit_text(a != 0),
            C::DrawButtonText => self.draw_button_text(a, bi, c as i32),
            C::Get => match field_of(ai) {
                Some(f) => return self.get(f) as isize,
                None => return 0,
            },
            C::Set => {
                if let Some(f) = field_of(ai) {
                    self.set(f, bi);
                }
            }
            C::SetHorzAlign => self.set_horz_align(ai),
            C::SetStandardTextColor => {
                let mut s = self.st.borrow_mut();
                s.standard_text_color = ai;
                s.text_color = -1;
            }
            C::IncrementHorzTextPad => {
                let mut s = self.st.borrow_mut();
                s.left_pad = s.left_pad.wrapping_add(ai as u8);
                s.right_pad = s.right_pad.wrapping_add(bi as u8);
            }
            C::IncrementVertTextPad => {
                let mut s = self.st.borrow_mut();
                s.top_pad = s.top_pad.wrapping_add(ai as u8);
                s.bottom_pad = s.bottom_pad.wrapping_add(bi as u8);
            }
            C::BoxInit => {
                if let Some(k) = box_of(ai) {
                    self.box_init(k, bi);
                }
            }
            C::BoxPaint => {
                if let Some(k) = box_of(ai) {
                    self.box_paint(k, b, c as i32);
                }
            }
        }
        0
    }
}

fn box_of(v: i32) -> Option<EeWonMsBox> {
    match v {
        0 => Some(EeWonMsBox::Checkbox),
        1 => Some(EeWonMsBox::Radio),
        _ => None,
    }
}

fn field_of(v: i32) -> Option<EeWonMsBtnField> {
    type B = EeWonMsBtnField;
    Some(match v {
        1 => B::StandardTextColor,
        2 => B::TextColor,
        3 => B::HAlign,
        4 => B::VAlign,
        5 => B::FocusStyle,
        6 => B::TopTextPad,
        7 => B::BottomTextPad,
        8 => B::LeftTextPad,
        9 => B::RightTextPad,
        10 => B::Transparent,
        11 => B::AdjustHeight,
        _ => return None,
    })
}

#[cfg(test)]
#[path = "msbtnobj_tests.rs"]
mod tests;
