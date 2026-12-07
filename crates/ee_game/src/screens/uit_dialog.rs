//! The message box's layout calls answered in Rust (LLE/UI round 12): `EEUserInterface.cpp`'s one-statement shims
//! over the dialog's scratch layout (`UILayoutUtility`: its record is Rust's, ee_ui layout.rs) and its computed
//! rectangle. The logic over [`Cpp`](crate::screens::game_cpp::Cpp) is unchanged.

use core::ffi::c_void;

use ee_ui::layout::Layout;
use ee_ui::rect::UiRect;

use crate::screens::scratch::{ee_screens_scratch, EeScreensScratch as S};

/// The layout's constructor (`UILayoutUtility()`), as the C++ slot makes it.
unsafe fn make_layout(at: *mut c_void) {
    // SAFETY: the slot's fresh memory
    unsafe { at.cast::<Layout>().write(Layout::default()) }
}

/// `EEScratch<UILayoutUtility>(kScratchDialogLayout)`.
fn layout<'a>() -> &'a mut Layout {
    // SAFETY: the slot, made by the layout's constructor
    unsafe {
        &mut *(ee_screens_scratch(
            S::kScratchDialogLayout,
            core::mem::size_of::<Layout>(),
            core::mem::align_of::<Layout>(),
            Some(make_layout),
        ) as *mut Layout)
    }
}
/// `EEScratch<GERectangle>(kScratchDialogRectangle)` (its default is the zeros).
fn rect<'a>() -> &'a mut UiRect {
    // SAFETY: a plain rectangle slot
    unsafe {
        &mut *(ee_screens_scratch(
            S::kScratchDialogRectangle,
            core::mem::size_of::<UiRect>(),
            core::mem::align_of::<UiRect>(),
            None,
        ) as *mut UiRect)
    }
}

/// `UIOffsetFractionOfWindow` (the edges' type 4).
const FRACTION: u32 = 4;

pub(crate) fn dlg_layout_reset() {
    *layout() = Layout::default();
}
pub(crate) fn dlg_layout_left(v: f32) {
    let l = layout();
    l.left_type = FRACTION;
    l.left_offset = v;
}
pub(crate) fn dlg_layout_right(v: f32) {
    let l = layout();
    l.right_type = FRACTION;
    l.right_offset = v;
}
pub(crate) fn dlg_layout_top(v: f32) {
    let l = layout();
    l.top_type = FRACTION;
    l.top_offset = v;
}
pub(crate) fn dlg_layout_bottom(v: f32) {
    let l = layout();
    l.bottom_type = FRACTION;
    l.bottom_offset = v;
}
/// `CalculateRectangle(GERectangle(0, 0, width, height), rectangle, true)`.
pub(crate) fn dlg_layout_calculate(width: f32, height: f32) {
    let parent = UiRect { bottom: height, left: 0.0, right: width, top: 0.0 };
    *rect() = layout().calculate(&parent, true);
}
/// The rectangle's side `side` (0 left, 1 top, 2 right, 3 bottom).
pub(crate) fn dlg_rect_side(side: u32) -> f32 {
    let r = rect();
    [r.left, r.top, r.right, r.bottom][side as usize]
}
