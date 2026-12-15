//! Original HUD control vocabulary used by the recorded input traces.
use super::EeScreensPoint;

// ---- any control's ops (EEUIRustControl::HostOp)
/// (dirty) `SetDirty`.
pub const EE_SCREENS_HC_SET_DIRTY: u32 = 0;
/// (mode) `SetDisplayMode` (the virtual).
pub const EE_SCREENS_HC_SET_DISPLAY_MODE: u32 = 1;
/// `SetRectangle(f[0..4])` (the virtual).
pub const EE_SCREENS_HC_SET_RECTANGLE: u32 = 2;
/// `SetBgRectangle(f[0..4])`.
pub const EE_SCREENS_HC_SET_BG_RECTANGLE: u32 = 3;
/// `SetBgOpacity(f[0])`.
pub const EE_SCREENS_HC_SET_BG_OPACITY: u32 = 4;
/// -> `UIControl::CopyData()`.
pub const EE_SCREENS_HC_COPY_BASE: u32 = 5;
/// -> `UIControl::DrawPolygons()`.
pub const EE_SCREENS_HC_DRAW_BASE: u32 = 6;
/// -> `UIControl::DrawTextA()`.
pub const EE_SCREENS_HC_TEXT_BASE: u32 = 7;
/// -> `UIControl::MouseLButtonDoublePressed()`.
pub const EE_SCREENS_HC_DOUBLE_BASE: u32 = 8;
/// `CaptureMouse()`.
pub const EE_SCREENS_HC_CAPTURE_MOUSE: u32 = 9;
/// `CaptureKeyboard()`.
pub const EE_SCREENS_HC_CAPTURE_KEYBOARD: u32 = 10;
/// `ReleaseCapturedMouse()`.
pub const EE_SCREENS_HC_RELEASE_MOUSE: u32 = 11;
/// `ReleaseCapturedKeyboard()`.
pub const EE_SCREENS_HC_RELEASE_KEYBOARD: u32 = 12;
/// `UpdateMouse(f[0..2])` (calls the virtual `MouseMove` back).
pub const EE_SCREENS_HC_UPDATE_MOUSE: u32 = 13;
/// -> f[0..4] `GetRectangle()`.
pub const EE_SCREENS_HC_RECT: u32 = 14;
/// -> f[0..4] `GetCopiedDrawRectangle()`.
pub const EE_SCREENS_HC_COPIED_RECT: u32 = 15;
/// -> `GetDisplayMode()`.
pub const EE_SCREENS_HC_DISPLAY_MODE: u32 = 16;
/// -> the keyboard's modifier state.
pub const EE_SCREENS_HC_MODIFIERS: u32 = 17;
/// -> f[0..4] the game view's rectangle (`gViewport`).
pub const EE_SCREENS_HC_VIEW_RECT: u32 = 18;
/// The mouse's bounds set to f[0..4].
pub const EE_SCREENS_HC_MOUSE_BOUNDS: u32 = 19;
/// The mouse's bounds set to the game window.
pub const EE_SCREENS_HC_MOUSE_BOUNDS_WINDOW: u32 = 20;
/// The form's `RedrawIntersectControls(f[0..4])`.
pub const EE_SCREENS_HC_FORM_REDRAW: u32 = 21;
/// The manager's `AddDirtyRectangle(f[0..4], form)`.
pub const EE_SCREENS_HC_ADD_DIRTY: u32 = 22;
/// -> whether the game view's rectangle contains the control's mouse location.
pub const EE_SCREENS_HC_VIEW_HAS_MOUSE: u32 = 23;
/// -> the game window's width.
pub const EE_SCREENS_HC_WINDOW_WIDTH: u32 = 24;
/// A class's own ops start here.
pub const EE_SCREENS_HC_CLASS: u32 = 64;

/// `kDisplayModeHidden`, `kDisplayModeShown`.
pub const EE_SCREENS_HC_HIDDEN: i64 = 0;
pub const EE_SCREENS_HC_SHOWN: i64 = 1;

/// A control's calls out.
pub trait HudHost {
    /// An `EE_SCREENS_HC_*` op (or a class's own) with its arguments and floats; its answer.
    fn op(&mut self, op: u32, a: i64, b: i64, f: &mut [f32]) -> i64;
}

/// The ops' common shapes.
pub(crate) trait HudOps: HudHost {
    /// An op without floats.
    fn call(&mut self, op: u32, a: i64, b: i64) -> i64 {
        self.op(op, a, b, &mut [])
    }
    /// An op answering a rectangle.
    fn rect(&mut self, op: u32) -> EeScreensRect {
        let mut f = [0.0; 4];
        self.op(op, 0, 0, &mut f);
        EeScreensRect::from_ltrb(f)
    }
    /// An op taking a rectangle.
    fn with_rect(&mut self, op: u32, a: i64, r: EeScreensRect) -> i64 {
        self.op(op, a, 0, &mut r.ltrb())
    }
    /// An op answering a point.
    fn point(&mut self, op: u32) -> EeScreensPoint {
        let mut f = [0.0; 2];
        self.op(op, 0, 0, &mut f);
        EeScreensPoint { x: f[0], y: f[1] }
    }
}

impl<H: HudHost + ?Sized> HudOps for H {}

/// `GERectangle` in its member order (the records' rectangles are read as `GERectangle`s by the C++).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct EeScreensRect {
    pub bottom: f32,
    pub left: f32,
    pub right: f32,
    pub top: f32,
}

impl EeScreensRect {
    pub fn new(left: f32, top: f32, right: f32, bottom: f32) -> Self {
        EeScreensRect { bottom, left, right, top }
    }
    pub fn from_ltrb(f: [f32; 4]) -> Self {
        Self::new(f[0], f[1], f[2], f[3])
    }
    pub fn ltrb(&self) -> [f32; 4] {
        [self.left, self.top, self.right, self.bottom]
    }
    pub(crate) fn ge(&self) -> ee_base::math::types::GeRectangle {
        ee_base::math::types::GeRectangle { bottom: self.bottom, left: self.left, right: self.right, top: self.top }
    }
    pub(crate) fn of_ge(r: ee_base::math::types::GeRectangle) -> Self {
        EeScreensRect { bottom: r.bottom, left: r.left, right: r.right, top: r.top }
    }
}

impl EeScreensPoint {
    pub(crate) fn ge(&self) -> ee_base::math::types::Ge2DPoint {
        ee_base::math::types::Ge2DPoint { x: self.x, y: self.y }
    }
    pub(crate) fn of_ge(p: ee_base::math::types::Ge2DPoint) -> Self {
        EeScreensPoint { x: p.x, y: p.y }
    }
}

/// `GE3DPoint`.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct EeScreensPoint3 {
    pub x: f32,
    pub y: f32,
    pub z: f32,
}
