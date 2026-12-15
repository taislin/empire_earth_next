//! Historical test host for the recorded dialog behavior.
use core::ffi::{c_void, CStr};

/// A C++ control (`UIControl*`).
pub type Cpp = *mut c_void;

// ---- the shells' virtuals (the bit numbers of a kind's override mask)

/// `CopyData()`.
pub const EE_SCREENS_SV_COPY_DATA: u32 = 0;
/// `DrawPolygons()`.
#[cfg(test)]
pub const EE_SCREENS_SV_DRAW_POLYGONS: u32 = 1;
/// `DrawTextA()`.
#[cfg(test)]
pub const EE_SCREENS_SV_DRAW_TEXT: u32 = 2;
/// `MouseLButtonDown()`.
pub const EE_SCREENS_SV_MOUSE_L_DOWN: u32 = 3;
/// `MouseLButtonUp()`.
pub const EE_SCREENS_SV_MOUSE_L_UP: u32 = 4;
/// `MouseLButtonDoublePressed()`.
pub const EE_SCREENS_SV_MOUSE_L_DOUBLE: u32 = 5;
/// `MouseRButtonDown()`.
pub const EE_SCREENS_SV_MOUSE_R_DOWN: u32 = 6;
/// `MouseRButtonUp()`.
pub const EE_SCREENS_SV_MOUSE_R_UP: u32 = 7;
/// `UpdateKeyboard()`.
pub const EE_SCREENS_SV_UPDATE_KEYBOARD: u32 = 8;
/// `TabbedTo()`.
pub const EE_SCREENS_SV_TABBED_TO: u32 = 9;
/// `TabbedFrom()`.
pub const EE_SCREENS_SV_TABBED_FROM: u32 = 10;
/// `MouseMove(f[0], f[1])`.
pub const EE_SCREENS_SV_MOUSE_MOVE: u32 = 11;
/// `SetDirty(a)`.
pub const EE_SCREENS_SV_SET_DIRTY: u32 = 12;
/// `GetTabable()`.
pub const EE_SCREENS_SV_GET_TABABLE: u32 = 13;
/// A button's `ButtonUp()`.
pub const EE_SCREENS_SV_BUTTON_UP: u32 = 16;
/// A form's (`EEUIShellForm`): `Activate()`, `Deactivate()`, `RelayoutForm(f[0..4])`,
/// `UpdateMouse()`, `Close()`, `Open()`,
/// `SetRectangle(f[0..4])` (and the common `CopyData` and `UpdateKeyboard`); rectangles as
/// left, top, right, bottom.
pub const EE_SCREENS_SV_ACTIVATE: u32 = 24;
pub const EE_SCREENS_SV_DEACTIVATE: u32 = 25;
pub const EE_SCREENS_SV_RELAYOUT: u32 = 27;
pub const EE_SCREENS_SV_UPDATE_MOUSE: u32 = 29;
pub const EE_SCREENS_SV_CLOSE: u32 = 31;
pub const EE_SCREENS_SV_OPEN: u32 = 32;
pub const EE_SCREENS_SV_SET_RECTANGLE: u32 = 33;

// ---- the host's ops (`ee_screenscpp_shell(control, op, a, b, f)`)

/// `EE_SCREENS_SH_BASE + v`: the base class's virtual `v` (`EE_SCREENS_SV_*`) on the shell.
pub const EE_SCREENS_SH_BASE: u32 = 0x100;
/// `EE_SCREENS_SH_FORM_BASE + v`: a form shell's `UIForm` virtual `v` (the host's object is the `UIForm*`).
pub const EE_SCREENS_SH_FORM_BASE: u32 = 0x200;
/// A form shell's own virtual `a` (through its vtable).
pub const EE_SCREENS_SH_FORM_SELF: u32 = 0xff;
/// `SetBgColor(GEColor(f[0], f[1], f[2]))`.
pub const EE_SCREENS_SH_BG_COLOR: u32 = 2;
/// A button's text focused colour `f[0..3]` (`SetFocusedTextColor`).
pub const EE_SCREENS_SH_FOCUSED_TEXT_COLOR: u32 = 0x94;
/// `gUserInterface->CloseForm(a)`.
pub const EE_SCREENS_SH_CLOSE_FORM: u32 = 0x96;

/// `FireTriggerEvent(a)`.
pub const EE_SCREENS_SH_FIRE: u32 = 15;
/// `GetId()`.
pub const EE_SCREENS_SH_ID: u32 = 19;
/// The shells' calls out: one op of `ee_screenscpp_shell` on the control `ctl`.
pub trait ShellHost {
    fn call(&self, ctl: Cpp, op: u32, a: i64, b: i64, f: &mut [f32; 4]) -> i64;
}

/// What a kind's method sees: its control and the host.
pub struct Ctx<'h> {
    pub ctl: Cpp,
    pub host: &'h dyn ShellHost,
}

impl Ctx<'_> {
    pub fn call(&self, op: u32, a: i64, b: i64) -> i64 {
        let mut f = [0.0f32; 4];
        self.host.call(self.ctl, op, a, b, &mut f)
    }
    pub fn call_f(&self, op: u32, a: i64, f: [f32; 4]) -> i64 {
        let mut f = f;
        self.host.call(self.ctl, op, a, 0, &mut f)
    }
    /// The base class's virtual `v`.
    pub fn base(&self, v: u32, a: i64, b: i64, f: &mut [f32; 4]) -> i64 {
        self.host.call(self.ctl, EE_SCREENS_SH_BASE + v, a, b, f)
    }
    pub fn base0(&self, v: u32) -> i64 {
        self.base(v, 0, 0, &mut [0.0; 4])
    }
    /// A form shell's `UIForm` virtual `v`.
    pub fn form_base(&self, v: u32, a: i64, b: i64, f: &mut [f32; 4]) -> i64 {
        self.host.call(self.ctl, EE_SCREENS_SH_FORM_BASE + v, a, b, f)
    }
    /// A form shell's own virtual `v` (a kind's override runs).
    pub fn form_self(&self, v: u32) -> i64 {
        self.call(EE_SCREENS_SH_FORM_SELF, i64::from(v), 0)
    }
}

/// One deleted class: its name, the virtuals it overrides, its constructor's body, its overrides and its methods.
pub trait Kind {
    /// The class's name, as the gates print it.
    fn name(&self) -> &'static CStr;
    #[cfg(test)]
    fn display_dialog(&self, _c: &Ctx, _display: crate::screens::dialog::Display) {}
    #[cfg(test)]
    fn dialog_pressed(&self) -> bool {
        false
    }
    /// The overridden virtuals (bits of `EE_SCREENS_SV_*`).
    fn overrides(&self) -> u64 {
        0
    }
    /// The constructor's body (after the base's constructor).
    fn init(&self, _c: &Ctx) {}
    /// An overridden virtual `v`.
    fn virt(&self, c: &Ctx, v: u32, a: i64, b: i64, f: &mut [f32; 4]) -> i64 {
        c.base(v, a, b, f)
    }
    /// The destructor's body (before the base's destructor).
    fn free(&self, _c: &Ctx) {}
    /// One of the class's own methods (`EE_SCREENS_SKOP_*`).
    fn op(&self, _c: &Ctx, _op: u32, _a: i64, _b: i64, _f: &mut [f32; 4]) -> i64 {
        0
    }
}

#[cfg(test)]
#[path = "shells_tests.rs"]
mod tests;
