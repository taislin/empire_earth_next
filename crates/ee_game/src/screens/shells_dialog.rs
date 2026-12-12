//! The original shell's button and layout contracts, kept only for the recorded tests.
//! Production dialogs live on the navigation stack in `dialog::model`.

use core::cell::Cell;
use core::ffi::CStr;

use crate::screens::dialog::{self, DialogHost, EE_SCREENS_DLG_MODE};
use crate::screens::shells::*;

/// `EEUIFEBOK`, `EEUIFEBCancel` (buttons; no args).
pub const EE_SCREENS_SK_DIALOG_OK: u32 = 0x69;
pub const EE_SCREENS_SK_DIALOG_CANCEL: u32 = 0x6a;

/// The slots: the message label, OK, No, Cancel, the edit box, the background.
const SLOTS: usize = 6;

/// The box's host, `ee_screenscpp_dialog(box, slots, op, a, b)`.
pub(crate) trait DialogCpp {
    fn dialog(&self, form: Cpp, slots: *mut usize, op: u32, a: u32, b: u32) -> u32;
}

/// `EEUIFError`: the slots and the mode (`mMode`, 0..4).
pub(crate) struct Dialog<D: DialogCpp> {
    slots: Cell<[usize; SLOTS]>,
    mode: Cell<u32>,
    cpp: D,
}

/// The plans' host on the box: the mode is the kind's, the rest the box's host's over the slots.
struct Plan<'a, D: DialogCpp> {
    form: Cpp,
    dialog: &'a Dialog<D>,
}

impl<D: DialogCpp> DialogHost for Plan<'_, D> {
    fn call(&mut self, op: u32, a: u32, b: u32) -> u32 {
        if op == EE_SCREENS_DLG_MODE {
            self.dialog.mode.set(a);
            return 0;
        }
        self.dialog.cpp.dialog(self.form, self.dialog.slots.as_ptr().cast(), op, a, b)
    }
}

/// The box's own ops of its host (past `dialog.rs`'): the controls deleted, the background scaled to the window, the
/// pressed button's callback posted (OK first, then No, then Cancel).
pub const EE_SCREENS_DLG_DELETE: u32 = 0x40;
pub const EE_SCREENS_DLG_SCALE_BACKGROUND: u32 = 0x41;
pub const EE_SCREENS_DLG_POST_CLOSED: u32 = 0x42;

impl<D: DialogCpp> Dialog<D> {
    pub(crate) fn new(cpp: D) -> Self {
        Dialog { slots: Cell::new([0; SLOTS]), mode: Cell::new(0), cpp }
    }
    fn plan(&self, c: &Ctx) -> Plan<'_, D> {
        Plan { form: c.ctl, dialog: self }
    }
    fn host(&self, c: &Ctx, op: u32) {
        self.cpp.dialog(c.ctl, self.slots.as_ptr().cast(), op, 0, 0);
    }
}

impl<D: DialogCpp> Kind for Dialog<D> {
    fn name(&self) -> &'static CStr {
        c"EEUIFError"
    }
    fn overrides(&self) -> u64 {
        (1 << EE_SCREENS_SV_OPEN) | (1 << EE_SCREENS_SV_CLOSE)
    }
    fn init(&self, c: &Ctx) {
        dialog::construct(&mut self.plan(c));
    }
    fn virt(&self, c: &Ctx, v: u32, a: i64, b: i64, f: &mut [f32; 4]) -> i64 {
        match v {
            EE_SCREENS_SV_OPEN => {
                c.form_base(EE_SCREENS_SV_OPEN, 0, 0, f);
                self.host(c, EE_SCREENS_DLG_SCALE_BACKGROUND);
                dialog::open(&mut self.plan(c), self.mode.get());
                0
            }
            EE_SCREENS_SV_CLOSE => {
                self.host(c, EE_SCREENS_DLG_POST_CLOSED);
                c.form_base(EE_SCREENS_SV_CLOSE, 0, 0, f);
                0
            }
            _ => c.form_base(v, a, b, f),
        }
    }
    fn display_dialog(&self, c: &Ctx, display: dialog::Display) {
        dialog::show(&mut self.plan(c), display.mode, 1, display.flag);
    }
    fn free(&self, c: &Ctx) {
        self.host(c, EE_SCREENS_DLG_DELETE);
    }
}

/// `EEUIFEBOK` / `EEUIFEBCancel`.
pub(crate) struct DialogButton {
    name: &'static CStr,
    pressed: Cell<bool>,
}

impl DialogButton {
    pub(crate) fn new(cancel: bool) -> Self {
        DialogButton { name: if cancel { c"EEUIFEBCancel" } else { c"EEUIFEBOK" }, pressed: Cell::new(false) }
    }
}

/// `kMessageFocusedColor`.
const FOCUSED: [f32; 4] = [0.61, 0.46, 0.0, 0.0];

impl Kind for DialogButton {
    fn name(&self) -> &'static CStr {
        self.name
    }
    fn overrides(&self) -> u64 {
        1 << EE_SCREENS_SV_BUTTON_UP
    }
    fn init(&self, c: &Ctx) {
        c.call_f(EE_SCREENS_SH_FOCUSED_TEXT_COLOR, 0, FOCUSED);
    }
    fn virt(&self, c: &Ctx, v: u32, a: i64, b: i64, f: &mut [f32; 4]) -> i64 {
        match v {
            EE_SCREENS_SV_BUTTON_UP => {
                self.pressed.set(true);
                c.base0(EE_SCREENS_SV_BUTTON_UP);
                // All Display callers close only this box (0x419 with a null target pops one form).
                c.call(EE_SCREENS_SH_CLOSE_FORM, 0, 0);
                0
            }
            _ => c.base(v, a, b, f),
        }
    }
    fn dialog_pressed(&self) -> bool {
        self.pressed.get()
    }
}

#[cfg(test)]
mod tests;
