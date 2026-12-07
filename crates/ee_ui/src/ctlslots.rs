//! `UIControl`'s once-virtual members by the control's kind (LLE/UI round 11): the mouse, button, tab, keyboard,
//! location, help, copy and draw slots that every toolkit class and the game's classes overrode. A control's kind
//! ([`EeUiControlKind`], set by each constructor) picks the body: the walk goes from the most derived kind up its
//! base chain; a game kind's override is ee_game's (registered at start, [`register`]), a toolkit kind's is the
//! class's Rust body (its Rust object, found through [`crate::direct`]). The C++ members are plain calls of
//! [`run`]; the C++ hosts that only made the virtual call are gone (their Rust callers call [`slot_of`]).

use std::sync::OnceLock;

use crate::buttonobj::{ee_ui_button_call, EeUiButton, EeUiButtonCall as B};
use crate::comboobj::{ee_ui_combo_call, EeUiCombo, EeUiComboCall as Cb};
use crate::controlobj::{
    ee_ui_control_call, ee_ui_control_kind_virt, EeUiControlCall as C, EeUiControlFields, EeUiControlKind,
    EeUiControlKind as K, EeUiControlSlot, EeUiControlSlot as S,
};
use crate::direct::{self, Cpp, Kind};
use crate::editobj::{ee_ui_edit_call, EeUiEdit, EeUiEditCall as E};
use crate::graphobj::{ee_ui_graph_call, EeUiGraph, EeUiGraphCall as G};
use crate::labelobj::{ee_ui_label_call, EeUiLabel, EeUiLabelCall as L};
use crate::listobj::{ee_ui_list_call, ee_ui_list_virtual, EeUiListCall as Li, EeUiListSlot as Lv};
use crate::mediaobj::{bitmap_call, EeUiBitmapCall as Bm, EeUiBitmapFields};
use crate::scrollbarobj::{ee_ui_scroll_bar_call, EeUiScrollBar, EeUiScrollBarCall as Sb};
use crate::sliderobj::{ee_ui_slider_call, EeUiSlider, EeUiSliderCall as Sl};
use crate::statusobj::{ee_ui_status_bar_call, EeUiStatusBar, EeUiStatusBarCall as St};

/// A game kind's override of a slot (exactly that kind's: its base kinds are asked after it): `(kind, the control's
/// record, slot, a, b, the four floats)` -> its result, `None` when the kind does not override the slot.
pub type ControlSlotFn = fn(K, *mut EeUiControlFields, S, isize, isize, *mut f32) -> Option<isize>;

static GAME: OnceLock<ControlSlotFn> = OnceLock::new();

/// Registers the game's kinds' overrides (ee_game's `ee_rust_init`).
pub fn register(f: ControlSlotFn) {
    let _ = GAME.set(f);
}

/// `kErrorFailed` (a text label's `UpdateKeyboard`).
const FAILED: isize = 9;

/// The slot `slot` on the control (its record `r`), from the kind `from` up its base chain: the first kind that
/// overrides it answers (`UIControl`'s, the plain kind, answers every slot).
///
/// # Safety
/// `r` a live control's record; `f` NULL or four floats (a point's x and y for the mouse move and the location).
pub unsafe fn run_from(r: *mut EeUiControlFields, from: K, slot: S, a: isize, b: isize, f: *const f32) -> isize {
    let mut v = [0.0f32; 4];
    if !f.is_null() {
        // SAFETY: the contract
        v = unsafe { [*f, *f.add(1), *f.add(2), *f.add(3)] };
    }
    let mut k = Some(from);
    while let Some(c) = k {
        let got = if c.is_game() {
            GAME.get().and_then(|g| g(c, r, slot, a, b, v.as_mut_ptr()))
        } else {
            // SAFETY: the contract
            unsafe { toolkit(c, r, slot, a, b, &mut v) }
        };
        if let Some(x) = got {
            return x;
        }
        k = c.base();
    }
    0
}

/// The slot on the control (its record), by its own kind.
///
/// # Safety
/// As [`run_from`].
pub unsafe fn run(r: *mut EeUiControlFields, slot: S, a: isize, b: isize, f: *const f32) -> isize {
    // SAFETY: the contract
    unsafe { run_from(r, (*r).mControlKind, slot, a, b, f) }
}

/// No floats (a slot that takes none).
pub const NO_F: [f32; 4] = [0.0; 4];

/// The slot on the C++ control `c` (0 for an unknown control): a Rust caller's virtual call; `f` the point's x and y
/// for the mouse move and the location.
pub fn slot_of(c: Cpp, slot: S, a: isize, b: isize, f: &[f32; 4]) -> isize {
    let r = direct::fields(c);
    if r.is_null() {
        return 0;
    }
    // SAFETY: a live control's record; four floats
    unsafe { run(r, slot, a, b, f.as_ptr()) }
}

/// `control->GetHelpString(out)`, the virtual call (`out` a live `UWideString`): the control's own kind answers
/// first (the command buttons' costs, the upgrades' names), `UIControl`'s string table text last.
pub fn help_string(c: Cpp, out: isize) -> bool {
    slot_of(c, S::GetHelpString, out, 0, &NO_F) != 0
}

/// [`slot_of`] with no arguments, as the C++ member's `long`.
pub fn slot_long(c: Cpp, slot: S) -> isize {
    slot_of(c, slot, 0, 0, &NO_F) as i32 as isize
}

/// [`slot_of`] with a point (the mouse move, the location), as the C++ member's `long`.
pub fn slot_point(c: Cpp, slot: S, x: f32, y: f32) -> isize {
    slot_of(c, slot, 0, 0, &[x, y, 0.0, 0.0]) as i32 as isize
}

/// The base class `base`'s body of the slot on the C++ control `c` (a qualified call: `UIButton::ButtonUp()`).
pub fn base_of(c: Cpp, base: K, slot: S, a: isize, b: isize, f: &[f32; 4]) -> isize {
    let r = direct::fields(c);
    if r.is_null() {
        return 0;
    }
    // SAFETY: a live control's record; four floats
    unsafe { run_from(r, base, slot, a, b, f.as_ptr()) }
}

/// A toolkit kind's own body of the slot (`None`: the kind does not override it, its base's runs).
///
/// # Safety
/// `r` a live control's record of kind `k` (or a subclass's).
unsafe fn toolkit(k: K, r: *mut EeUiControlFields, slot: S, a: isize, b: isize, v: &mut [f32; 4]) -> Option<isize> {
    // SAFETY: the contract
    let cpp = unsafe { (*r).mCpp };
    let f = v.as_mut_ptr();
    let zero = || Some(0);
    // SAFETY (every arm): the kind's Rust object of this live control
    unsafe {
        match k {
            K::Plain => Some(match slot {
                S::MouseLButtonDoublePressed => ee_ui_control_call(r, C::MouseDoublePressed, 0, 0, f),
                S::GetTabable => 1,
                S::SetLocation => ee_ui_control_call(r, C::SetLocation, 0, 0, f),
                S::GetHelpString => ee_ui_control_call(r, C::HelpString, a, 0, f),
                S::CopyData => ee_ui_control_call(r, C::CopyData, 0, 0, f),
                S::DrawPolygons => ee_ui_control_call(r, C::DrawPolygons, 0, 0, f),
                S::DrawText => {
                    (*r).mDrawCount = (*r).mDrawCount.wrapping_sub(1);
                    0
                }
                _ => 0,
            }),
            K::Button | K::BlinkingButton | K::CheckBox | K::RadioButton | K::TriStateCheckBox => {
                let o = direct::get_ref::<EeUiButton>(Kind::Button, cpp)?;
                let call = match (k, slot) {
                    (K::Button, S::CopyData) => B::VirtCopyData,
                    (K::Button, S::DrawPolygons) => B::VirtDrawPolygons,
                    (K::Button, S::DrawText) => B::DrawText,
                    (K::Button, S::SetLocation) => B::SetLocation,
                    (K::Button, S::UpdateKeyboard) => B::VirtUpdateKeyboard,
                    (K::Button, S::ButtonDown) => B::VirtButtonDown,
                    (K::Button, S::ButtonUp) => B::VirtButtonUp,
                    (K::Button, S::MouseLButtonDown) => B::MouseLButtonDown,
                    (K::Button, S::MouseLButtonUp) => B::MouseLButtonUp,
                    (K::Button, S::MouseMove) => B::MouseMove,
                    (K::Button, S::MouseOver) => B::MouseOver,
                    (K::Button, S::MouseRButtonDown) => B::MouseRButtonDown,
                    (K::Button, S::MouseRButtonUp) => B::MouseRButtonUp,
                    (K::Button, S::GetTabable) => B::Tabable,
                    (K::Button, S::TabbedTo) => B::TabbedTo,
                    (K::Button, S::TabbedFrom) => B::TabbedFrom,
                    (K::BlinkingButton, S::CopyData) => B::BlinkCopyData,
                    (K::CheckBox, S::CopyData) => B::CheckCopyData,
                    (K::CheckBox, S::DrawPolygons) => B::CheckDrawPolygons,
                    (K::CheckBox, S::DrawText) => B::CheckDrawText,
                    (K::CheckBox, S::SetLocation) => B::CheckSetLocation,
                    (K::CheckBox, S::ButtonUp) => B::CheckButtonUp,
                    (K::CheckBox, S::ButtonDown) => B::CheckButtonDown,
                    (K::CheckBox, S::MouseLButtonDown) => B::CheckMouseLButtonDown,
                    (K::CheckBox, S::MouseLButtonUp) => B::CheckMouseLButtonUp,
                    (K::CheckBox, S::MouseMove) => B::CheckMouseMove,
                    (K::CheckBox, S::MouseRButtonDown | S::MouseRButtonUp) => return zero(),
                    (K::RadioButton, S::CopyData) => B::RadioCopyData,
                    (K::RadioButton, S::DrawPolygons) => B::RadioDrawPolygons,
                    (K::RadioButton, S::DrawText) => B::RadioDrawText,
                    (K::RadioButton, S::GetTabable) => B::RadioTabable,
                    (K::RadioButton, S::SetLocation) => B::RadioSetLocation,
                    (K::RadioButton, S::ButtonUp) => B::RadioButtonUp,
                    (K::RadioButton, S::MouseLButtonDown) => B::RadioMouseLButtonDown,
                    (K::TriStateCheckBox, S::CopyData) => B::TriCopyData,
                    (K::TriStateCheckBox, S::DrawPolygons) => B::TriDrawPolygons,
                    (K::TriStateCheckBox, S::DrawText) => B::TriDrawText,
                    (K::TriStateCheckBox, S::SetLocation) => B::TriSetLocation,
                    (K::TriStateCheckBox, S::ButtonUp) => B::TriButtonUp,
                    _ => return None,
                };
                Some(ee_ui_button_call(&o, call, 0, 0, f))
            }
            K::ComboBox => {
                let o = direct::get_ref::<EeUiCombo>(Kind::Combo, cpp)?;
                let (call, a, b) = match slot {
                    S::CopyData => (Cb::CopyData, 0, 0),
                    S::DrawPolygons => (Cb::DrawPolygons, 0, 0),
                    S::DrawText => (Cb::DrawText, 0, 0),
                    S::SetLocation => (Cb::SetLocation, 0, 0),
                    S::UpdateKeyboard => (Cb::UpdateKeyboard, 0, 0),
                    S::UpdateTranslatedKey => (Cb::UpdateTranslatedKey, a, b),
                    S::MouseLButtonDown => (Cb::MouseLButtonDown, 0, 0),
                    S::MouseLButtonUp => (Cb::MouseLButtonUp, 0, 0),
                    S::MouseMove => (Cb::MouseMove, 0, 0),
                    S::TabbedTo => (Cb::Tabbed, 1, 0),
                    S::TabbedFrom => (Cb::Tabbed, 0, 0),
                    S::MouseRButtonDown | S::MouseRButtonUp => return zero(),
                    _ => return None,
                };
                Some(ee_ui_combo_call(&o, call, a, b, f))
            }
            K::EditBox => {
                let o = direct::get_ref::<EeUiEdit>(Kind::Edit, cpp)?;
                let (call, a, b) = match slot {
                    S::CopyData => (E::CopyData, 0, 0),
                    S::DrawPolygons => (E::DrawPolygons, 0, 0),
                    S::DrawText => (E::DrawText, 0, 0),
                    S::SetLocation => (E::SetLocation, 0, 0),
                    S::UpdateKeyboard => (E::UpdateKeyboard, 0, 0),
                    S::UpdateTranslatedKey => (E::UpdateTranslatedKey, a, b),
                    S::MouseLButtonDoublePressed => (E::MouseDoublePressed, 0, 0),
                    S::MouseLButtonDown => (E::MouseLButtonDown, 0, 0),
                    S::MouseLButtonUp => (E::MouseLButtonUp, 0, 0),
                    S::MouseMove => (E::MouseMove, 0, 0),
                    S::TabbedTo => (E::TabbedTo, 0, 0),
                    S::TabbedFrom => (E::TabbedFrom, 0, 0),
                    S::MouseRButtonDown | S::MouseRButtonUp => return zero(),
                    // SetDirty(true): the kind's, else UIControl's
                    S::ButtonDown => {
                        if !ee_ui_control_kind_virt(r, cpp, S::SetDirty, 1) {
                            ee_ui_control_call(r, C::SetDirty, 1, 0, f);
                        }
                        return zero();
                    }
                    _ => return None,
                };
                Some(ee_ui_edit_call(&o, call, a, b, 0, 0, f))
            }
            K::TextLabel => {
                let o = direct::get_ref::<EeUiLabel>(Kind::Label, cpp)?;
                let call = match slot {
                    S::CopyData => L::CopyData,
                    S::DrawPolygons => L::DrawPolygons,
                    S::DrawText => L::DrawText,
                    S::SetLocation => L::SetLocation,
                    S::MouseLButtonDown => L::MouseLButtonDown,
                    S::MouseLButtonUp => L::MouseLButtonUp,
                    S::MouseMove => L::MouseMove,
                    S::UpdateKeyboard => return Some(FAILED),
                    S::GetTabable | S::MouseRButtonDown | S::MouseRButtonUp | S::TabbedTo | S::TabbedFrom => {
                        return zero()
                    }
                    _ => return None,
                };
                Some(ee_ui_label_call(&o, call, 0, 0, f))
            }
            K::Slider => {
                let o = direct::get_ref::<EeUiSlider>(Kind::Slider, cpp)?;
                let call = match slot {
                    S::CopyData => Sl::CopyData,
                    S::DrawPolygons => Sl::DrawPolygons,
                    S::SetLocation => Sl::SetLocation,
                    S::ButtonUp => Sl::ButtonUp,
                    S::MouseLButtonDown => Sl::MouseLButtonDown,
                    S::MouseLButtonUp => Sl::MouseLButtonUp,
                    S::MouseMove => Sl::MouseMove,
                    S::GetTabable
                    | S::UpdateKeyboard
                    | S::ButtonDown
                    | S::MouseRButtonDown
                    | S::MouseRButtonUp
                    | S::TabbedTo
                    | S::TabbedFrom => return zero(),
                    _ => return None,
                };
                Some(ee_ui_slider_call(&o, call, 0, 0, f))
            }
            K::Graph => {
                let o = direct::get_ref::<EeUiGraph>(Kind::Graph, cpp)?;
                let call = match slot {
                    S::CopyData => G::CopyData,
                    S::DrawPolygons => G::DrawPolygons,
                    S::DrawText => G::DrawText,
                    S::TabbedTo => G::TabbedTo,
                    S::TabbedFrom => G::TabbedFrom,
                    S::UpdateKeyboard
                    | S::MouseLButtonDown
                    | S::MouseLButtonUp
                    | S::MouseMove
                    | S::MouseRButtonDown
                    | S::MouseRButtonUp => return zero(),
                    _ => return None,
                };
                Some(ee_ui_graph_call(&o, call, 0, 0, 0, f))
            }
            K::StatusBar => {
                let o = direct::get_ref::<EeUiStatusBar>(Kind::StatusBar, cpp)?;
                let call = match slot {
                    S::CopyData => St::CopyData,
                    S::DrawPolygons => St::DrawPolygons,
                    S::DrawText => St::DrawText,
                    S::SetLocation => St::SetLocation,
                    S::GetTabable
                    | S::UpdateKeyboard
                    | S::MouseLButtonDown
                    | S::MouseLButtonUp
                    | S::MouseMove
                    | S::MouseRButtonDown
                    | S::MouseRButtonUp
                    | S::TabbedTo
                    | S::TabbedFrom => return zero(),
                    _ => return None,
                };
                Some(ee_ui_status_bar_call(&o, call, 0, 0, f))
            }
            K::ScrollBar => {
                let o = direct::get_ref::<EeUiScrollBar>(Kind::ScrollBar, cpp)?;
                let call = match slot {
                    S::CopyData => Sb::CopyData,
                    S::DrawPolygons => Sb::DrawPolygons,
                    S::DrawText => Sb::DrawText,
                    S::SetLocation => Sb::SetLocation,
                    S::MouseLButtonDown => Sb::MouseLButtonDown,
                    S::MouseLButtonUp => Sb::MouseLButtonUp,
                    S::MouseMove => Sb::MouseMove,
                    S::GetTabable
                    | S::UpdateKeyboard
                    | S::MouseRButtonDown
                    | S::MouseRButtonUp
                    | S::TabbedTo
                    | S::TabbedFrom => return zero(),
                    _ => return None,
                };
                Some(ee_ui_scroll_bar_call(&o, call, 0, 0, f))
            }
            K::Bitmap => {
                let o = (*r).mKindRecord as *mut EeUiBitmapFields;
                if o.is_null() {
                    return None;
                }
                let call = match slot {
                    S::CopyData => Bm::CopyData,
                    S::DrawPolygons => Bm::DrawPolygons,
                    S::DrawText => Bm::DrawText,
                    S::UpdateKeyboard
                    | S::MouseLButtonDown
                    | S::MouseLButtonUp
                    | S::MouseMove
                    | S::MouseRButtonDown
                    | S::MouseRButtonUp
                    | S::TabbedTo
                    | S::TabbedFrom => return zero(),
                    _ => return None,
                };
                Some(bitmap_call(o, (*o).mBitmapHost, call, 0))
            }
            K::ListBox => {
                let o = direct::list(cpp)?;
                let virt = |s: Lv, a: isize, b: isize| Some(ee_ui_list_virtual(&o, s, a, b, 0, f));
                let call = match slot {
                    S::CopyData => return virt(Lv::CopyData, 0, 0),
                    S::DrawPolygons => return virt(Lv::DrawPolygons, 0, 0),
                    S::DrawText => return virt(Lv::DrawText, 0, 0),
                    S::GetTabable => return virt(Lv::Tabable, 0, 0),
                    S::UpdateTranslatedKey => return virt(Lv::TranslatedKey, a, b),
                    S::ButtonUp => return virt(Lv::ButtonUp, 0, 0),
                    S::TabbedTo => return virt(Lv::TabbedTo, 0, 0),
                    S::SetLocation => Li::SetLocation,
                    S::UpdateKeyboard => Li::UpdateKeyboard,
                    S::ButtonDown => Li::ButtonDown,
                    S::MouseLButtonDown => Li::MouseLButtonDown,
                    S::MouseLButtonUp => Li::MouseLButtonUp,
                    S::MouseLButtonDoublePressed => Li::MouseDoublePressed,
                    S::MouseMove => Li::MouseMove,
                    S::TabbedFrom => Li::TabbedFrom,
                    S::MouseRButtonDown | S::MouseRButtonUp => return zero(),
                    _ => return None,
                };
                Some(ee_ui_list_call(&o, call, 0, 0, f))
            }
            // FileComboBox, TLScrolling, LBString, FileListBox: their bases'
            _ => None,
        }
    }
}

// ---- the destructor by the kind (LLE/UI round 11: UIEntity's family has no vtable; `~UIControl` runs every class's
// part from the most derived kind up, as the virtual destructors' chain did)

/// A game kind's part of the destructor (exactly that kind's: its base kinds' parts follow).
pub type ControlDropFn = fn(K, *mut EeUiControlFields);

static GAME_DROP: OnceLock<ControlDropFn> = OnceLock::new();

/// Registers the game's kinds' destructor parts (ee_game's `ee_rust_init`).
pub fn register_drop(f: ControlDropFn) {
    let _ = GAME_DROP.set(f);
}

/// The destructor's parts of every class of the control (its record `r`) but `UIControl`'s, the most derived first.
pub fn drop_kinds(r: &mut EeUiControlFields) {
    let (mut k, cpp) = (Some(r.mControlKind), r.mCpp);
    while let Some(c) = k {
        if c.is_game() {
            if let Some(g) = GAME_DROP.get() {
                g(c, r);
            }
        } else {
            // SAFETY: the contract
            toolkit_drop(c, r, cpp);
        }
        k = c.base();
    }
}

/// A toolkit class's part of the destructor: its Rust object freed.
///
/// # Safety
/// As [`drop_kinds`].
#[cfg(not(test))]
fn toolkit_drop(k: K, r: *mut EeUiControlFields, cpp: Cpp) {
    use crate::{buttonobj as bo, comboobj as co, editobj as eo, filelistobj as fo, graphobj as go, labelobj as lo};
    use crate::{listobj as li, scrollbarobj as so, sliderobj as sl, statusobj as st};
    match k {
        K::Button => {
            if let Some(b) = direct::get_ref::<bo::EeUiButton>(Kind::Button, cpp) {
                bo::ee_ui_button_free(&b);
            }
        }
        K::ComboBox => {
            if let Some(c) = direct::get_ref::<co::EeUiCombo>(Kind::Combo, cpp) {
                co::ee_ui_combo_free(&c);
            }
        }
        K::FileComboBox | K::FileListBox => {
            if let Some(fl) = direct::get_ref::<fo::EeUiFileList>(Kind::FileList, cpp) {
                fo::ee_ui_file_list_free(&fl);
            }
        }
        K::EditBox => {
            if let Some(e) = direct::get_ref::<eo::EeUiEdit>(Kind::Edit, cpp) {
                eo::ee_ui_edit_free(&e);
            }
        }
        K::TextLabel => {
            if let Some(l) = direct::get_ref::<lo::EeUiLabel>(Kind::Label, cpp) {
                lo::ee_ui_label_free(&l);
            }
        }
        K::Slider => {
            if let Some(s) = direct::get_ref::<sl::EeUiSlider>(Kind::Slider, cpp) {
                sl::ee_ui_slider_free(&s);
            }
        }
        K::Graph => {
            if let Some(g) = direct::get_ref::<go::EeUiGraph>(Kind::Graph, cpp) {
                go::ee_ui_graph_free(&g);
            }
        }
        K::StatusBar => {
            if let Some(s) = direct::get_ref::<st::EeUiStatusBar>(Kind::StatusBar, cpp) {
                st::ee_ui_status_bar_free(&s);
            }
        }
        K::ScrollBar => {
            if let Some(s) = direct::get_ref::<so::EeUiScrollBar>(Kind::ScrollBar, cpp) {
                so::ee_ui_scroll_bar_free(&s);
            }
        }
        K::ListBox => {
            if let Some(l) = direct::list(cpp) {
                li::ee_ui_list_free(&l);
            }
        }
        K::Bitmap => {
            // SAFETY: live control record
            unsafe {
                let b = (*r).mKindRecord as *mut EeUiBitmapFields;
                if !b.is_null() {
                    bitmap_call(b, (*b).mBitmapHost, Bm::Release, 0);
                }
            }
        }
        _ => {}
    }
}
#[cfg(test)]
fn toolkit_drop(_k: K, _r: *mut EeUiControlFields, _cpp: Cpp) {}

/// A control's slot (`UIControl`'s once-virtual member) for the C++ members (`UIControl::Slot`).
///
/// # Safety
/// `r` a live control's record; `f` NULL or four floats.
pub unsafe fn ee_ui_control_slot(
    r: *mut EeUiControlFields,
    slot: EeUiControlSlot,
    a: isize,
    b: isize,
    f: *const f32,
) -> isize {
    // SAFETY: the contract
    unsafe { run(r, slot, a, b, f) }
}

/// A base class's body of a slot (a qualified call in the C++: `UIButton::MouseMove(p)`), from the kind `base`.
///
/// # Safety
/// As [`ee_ui_control_slot`].
pub unsafe fn ee_ui_control_base_slot(
    r: *mut EeUiControlFields,
    base: EeUiControlKind,
    slot: EeUiControlSlot,
    a: isize,
    b: isize,
    f: *const f32,
) -> isize {
    // SAFETY: the contract
    unsafe { run_from(r, base, slot, a, b, f) }
}

// ---- the toolkit's own callers (lle_cpp.rs; once UIControl.cpp's and UIComboBox.cpp's one-statement shims)
#[cfg_attr(test, allow(dead_code))]
pub(crate) mod cpp {
    use super::*;

    fn c(control: usize) -> Cpp {
        control as Cpp
    }
    /// `CTL(control)->MouseLButtonDoublePressed()`.
    pub(crate) fn mouse_left_double(control: usize) -> i32 {
        slot_long(c(control), S::MouseLButtonDoublePressed) as i32
    }
    /// `CTL(control)->MouseLButtonUp()`.
    pub(crate) fn mouse_left_up(control: usize) -> i32 {
        slot_long(c(control), S::MouseLButtonUp) as i32
    }
    /// `CTL(control)->MouseLButtonDown()`.
    pub(crate) fn mouse_left_down(control: usize) -> i32 {
        slot_long(c(control), S::MouseLButtonDown) as i32
    }
    /// `CTL(control)->MouseRButtonUp()`.
    pub(crate) fn mouse_right_up(control: usize) -> i32 {
        slot_long(c(control), S::MouseRButtonUp) as i32
    }
    /// `CTL(control)->MouseRButtonDown()`.
    pub(crate) fn mouse_right_down(control: usize) -> i32 {
        slot_long(c(control), S::MouseRButtonDown) as i32
    }
    /// `CTL(control)->MouseMove(*(GE2DPoint*)location)`.
    pub(crate) fn mouse_move(control: usize, location: usize) -> i32 {
        let p = location as *const f32;
        // SAFETY: the caller's live point (two floats)
        let (x, y) = unsafe { (*p, *p.add(1)) };
        slot_point(c(control), S::MouseMove, x, y) as i32
    }
    /// `CTL(control)->TabbedTo()`.
    pub(crate) fn tabbed_to(control: usize) {
        slot_long(c(control), S::TabbedTo);
    }
    /// `CTL(control)->TabbedFrom()`.
    pub(crate) fn tabbed_from(control: usize) {
        slot_long(c(control), S::TabbedFrom);
    }
    /// `CTL(control)->UpdateTranslatedKey(key, repeat)`.
    pub(crate) fn translated_key(control: usize, key: usize, repeat: i32) -> i32 {
        slot_of(c(control), S::UpdateTranslatedKey, key as isize, repeat as i16 as isize, &NO_F) as i32
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The game's overrides in this test: a command button (`EEUIFMGStatusButton`) answers its help string by
    /// writing a marker into the out text (the cost tooltip), every other slot falls to its base.
    fn game(k: K, _: *mut EeUiControlFields, slot: S, a: isize, _: isize, _: *mut f32) -> Option<isize> {
        if k == K::StatusButton && slot == S::GetHelpString {
            // SAFETY: the test's out word
            unsafe { *(a as *mut isize) = 0x16 };
            return Some(1);
        }
        None
    }

    /// Issue #16: the form's help (`FormHelpGet`) asked `UIControl`'s base body, not the control's virtual
    /// `GetHelpString`, so the command buttons' tooltips (a citizen's "Food: 50") were empty.
    #[test]
    fn help_string_reaches_the_kinds_override() {
        register(game);
        // SAFETY: an all-zero record is a plain control with no string table text
        let rec: *mut EeUiControlFields = Box::into_raw(Box::new(unsafe { core::mem::zeroed::<EeUiControlFields>() }));
        let cpp = 0x16_0000 as *const core::ffi::c_void;
        direct::put_control(cpp, rec);
        // SAFETY: the live record
        unsafe { (*rec).mControlKind = K::StatusButton };
        let mut out: isize = 0;
        assert!(help_string(cpp as Cpp, &mut out as *mut isize as isize));
        assert_eq!(out, 0x16);
        // the base body alone (no string table id) has none: what the tooltip showed before the fix
        out = 0;
        assert_eq!(direct::control_call(cpp as Cpp, C::HelpString, &mut out as *mut isize as isize, 0), 0);
        assert_eq!(out, 0);
        // a plain control with no string table text has no help
        // SAFETY: the live record
        unsafe { (*rec).mControlKind = K::Plain };
        assert!(!help_string(cpp as Cpp, &mut out as *mut isize as isize));
        assert_eq!(out, 0);
        direct::forget_control(cpp);
        // SAFETY: made above, no longer registered
        drop(unsafe { Box::from_raw(rec) });
    }
}
