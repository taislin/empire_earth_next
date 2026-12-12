//! Text label geometry shared by iced screens and the original label and tooltip replays.
//! Rectangles use inclusive edges, and each fitted edge rounds independently to the nearest pixel.

use crate::plat_ui::rect::{UiPoint, UiRect};

/// `kTextLabelMargin` (0x10099b54): the width a fitted label adds to its text's.
pub const TEXT_LABEL_MARGIN: f32 = 6.0;
/// `kScrollBarWidth`.
pub const SCROLL_BAR_WIDTH: f32 = 20.0;

/// Horizontal alignment of a fitted label within its original rectangle.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Align {
    Left,
    Center,
    Right,
}

/// Fit one measured line to its row. Preserve the original order of the half-width and
/// half-height calculations because a fractional pixel can change the rounded edge.
pub fn fit_line(mut row: UiRect, align: Align, width: f32, height: f32) -> UiRect {
    row.left = match align {
        Align::Left => row.left,
        Align::Center => row.width() * 0.5 + row.left - width * 0.5,
        Align::Right => row.right - width,
    };
    row.top = row.height() * 0.5 + row.top - height * 0.5;
    fit_block(row.top_left(), width, height)
}

/// A multiline label starts at the original top left. Its margin extends to the right.
pub fn fit_block(at: UiPoint, width: f32, height: f32) -> UiRect {
    let mut rect = UiRect::new(at.x, at.y, at.x + TEXT_LABEL_MARGIN + width, at.y + height);
    rect.round_to_nearest();
    rect
}

/// `kHelpTextOffset`: the tool tip's gap below the mouse.
pub const HELP_TEXT_OFFSET: f32 = 32.0;

/// `SetHelpTextPopupLocation`: the tool tip `label` (its rectangle) at the mouse, moved left to end a pixel inside the
/// form's right edge when it would pass it, above the mouse when it would pass the bottom (else
/// [`HELP_TEXT_OFFSET`] below), on whole pixels (each coordinate floored, then rounded).
pub fn help_popup_location(mouse: UiPoint, label: UiRect, form: UiRect) -> UiPoint {
    use super::rect::um_floor;
    let mut at = mouse;
    let width = label.width();
    if mouse.x + width > form.right {
        at.x = um_floor(at.x) as f32 - (um_floor(mouse.x) as f32 + width - form.right + 1.0);
    }
    if label.height() + HELP_TEXT_OFFSET > form.bottom - mouse.y {
        at.y = um_floor(at.y) as f32 - label.height();
    } else {
        at.y = um_floor(at.y) as f32 + HELP_TEXT_OFFSET;
    }
    at.x = um_floor(at.x + 0.5) as f32;
    at.y = um_floor(at.y + 0.5) as f32;
    at
}

/// `SetLocation`'s rectangles after `UIControl::SetLocation`: the scroll bar's strip at the right and the text
/// rectangle inset by the border and a pixel, less the strip when there is a scroll bar -> (scroll bar rectangle,
/// text rectangle).
pub fn location_rects(rect: UiRect, border: u32, scroll_bar: bool) -> (UiRect, UiRect) {
    let s = UiRect::new(rect.right - SCROLL_BAR_WIDTH + 1.0, rect.top, rect.right, rect.bottom);
    let b = border as f32;
    let mut t = UiRect::new(rect.left + b + 1.0, rect.top + b + 1.0, rect.right - b - 1.0, rect.bottom - b - 1.0);
    if scroll_bar {
        t.right = t.right - s.width() - 1.0;
    }
    (s, t)
}

#[cfg(test)]
mod tests;

#[cfg(test)]
mod help_tests;
