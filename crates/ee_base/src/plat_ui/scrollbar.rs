//! Scroll bar geometry shared by model-backed text boxes.
//! The decrement button sits at the top or left, and the increment button at the opposite end.

use crate::plat_ui::rect::{UiPoint, UiRect};

/// The arrow buttons' size (`kScrollButtonSize`).
const BUTTON: f32 = 20.0;

/// The constructor's geometry for a bar at `at`, `length` long: the control's rectangle, the slider's and the
/// increment button's location (the decrement button sits at `at`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ScrollBarLayout {
    pub rect: UiRect,
    pub slider: UiRect,
    pub increment: UiPoint,
}

/// `GERectangle(topLeft, width, height)`: the right and bottom edges are inclusive.
fn sized(at: UiPoint, width: f32, height: f32) -> UiRect {
    let left = at.x;
    let top = at.y;
    UiRect::new(left, top, left + (width - 1.0), top + (height - 1.0))
}

/// The constructor's layout. The original's precedence slip made both styles 19 x (length - 1); the horizontal bar is
/// (length - 1) x 19 since the C++ fix, kept here.
pub fn layout(at: UiPoint, length: f32, style: u32) -> ScrollBarLayout {
    let vertical = style == 1;
    let rect = sized(at, if vertical { 19.0 } else { length - 1.0 }, if vertical { length - 1.0 } else { 19.0 });
    let (mut slider_at, mut increment) = (at, at);
    if vertical {
        slider_at.y = at.y + BUTTON;
        increment.y = at.y + length - BUTTON;
    } else {
        slider_at.x = at.x + BUTTON;
        increment.x = at.x + length - BUTTON;
    }
    let slider = UiRect {
        top: slider_at.y,
        left: slider_at.x,
        right: slider_at.x + if vertical { BUTTON } else { length - 40.0 },
        bottom: slider_at.y + if vertical { length - 40.0 } else { BUTTON },
    };
    ScrollBarLayout { rect, slider, increment }
}

#[cfg(test)]
mod tests;
