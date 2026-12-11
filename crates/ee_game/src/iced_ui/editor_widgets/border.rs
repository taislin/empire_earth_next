//! The toolkit's control border as it draws it (`UIControl::DrawBorder`: `ee_ui::draw::border_line`, the lines of
//! `draw2d`'s border): for each side in turn (top, bottom, left, right) and each of its `thickness` lines, a line of
//! the side's colour. The sides overlap at the corners, so the later sides win there: a sunken box's top-right and
//! bottom-left corners are cut on the diagonal (measured on the editor's closed combo box at 1024 x 768: the top
//! rows dark to x 773 and 772 of a box ending at 774, the bottom-left column dark at y 148 for one pixel), which a
//! frame of four bars does not draw.

use ee_iced::UiRenderer;
use iced_core::layout::{self, Layout};
use iced_core::widget::tree::Tree;
use iced_core::widget::Widget;
use iced_core::{mouse, renderer, Background, Border, Color, Element, Length, Rectangle, Size};

/// The toolkit's border colours (`theme::BEVEL_LIGHT`, `theme::BEVEL_DARK`: the manager's light and dark).
const LIGHT: Color = Color::from_rgb8(176, 194, 193);
const DARK: Color = Color::from_rgb8(89, 101, 100);

/// One line of a border: its pixels (whole design pixels, `[x0, y0, x1, y1)`) and whether it is light.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BorderLine {
    pub rect: [i32; 4],
    pub light: bool,
}

/// The border's lines of a control `(w, h)` design pixels, in the toolkit's drawing order: the inclusive
/// rectangle (0, 0, w - 1, h - 1); a raised border is light top and left, a sunken one dark.
pub fn border_lines((w, h): (i32, i32), thickness: i32, sunken: bool) -> Vec<BorderLine> {
    let (r, b) = (w - 1, h - 1);
    let top_left_light = !sunken;
    let mut out = Vec::with_capacity(4 * thickness.max(0) as usize);
    for side in 0..4 {
        for i in 0..thickness {
            let (rect, light) = match side {
                // top: (0, i) to (r + 1 - i, i)
                0 => ([0, i, r + 1 - i, i + 1], top_left_light),
                // bottom: (i, b - i) to (r + 1, b - i)
                1 => ([i, b - i, r + 1, b - i + 1], !top_left_light),
                // left: (i, 0) to (i, b + 1 - i)
                2 => ([i, 0, i + 1, b + 1 - i], top_left_light),
                // right: (r - i, i) to (r - i, b + 1)
                _ => ([r - i, i, r - i + 1, b + 1], !top_left_light),
            };
            if rect[2] > rect[0] && rect[3] > rect[1] {
                out.push(BorderLine { rect, light });
            }
        }
    }
    out
}

/// A box filled with `background` and framed by the toolkit's border of `thickness` design pixels, at the editor's
/// scale (`scale`: logical pixels per design pixel along x and y).
#[derive(Clone, Copy, Debug)]
pub struct ToolkitBorder {
    background: Color,
    thickness: i32,
    sunken: bool,
    scale: (f32, f32),
}

impl ToolkitBorder {
    pub fn new(background: Color, thickness: i32, sunken: bool, scale: (f32, f32)) -> Self {
        Self { background, thickness, sunken, scale }
    }
}

impl<M, R: UiRenderer> Widget<M, iced_core::Theme, R> for ToolkitBorder {
    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Fill)
    }

    fn layout(&mut self, _tree: &mut Tree, _renderer: &R, limits: &layout::Limits) -> layout::Node {
        layout::Node::new(limits.resolve(Length::Fill, Length::Fill, Size::ZERO))
    }

    fn draw(
        &self,
        _tree: &Tree,
        renderer: &mut R,
        _theme: &iced_core::Theme,
        _style: &renderer::Style,
        layout: Layout<'_>,
        _cursor: mouse::Cursor,
        _viewport: &Rectangle,
    ) {
        let b = layout.bounds();
        let (sx, sy) = self.scale;
        let mut quad = |r: Rectangle, color: Color| {
            renderer.fill_quad(
                renderer::Quad { bounds: r, border: Border::default(), ..renderer::Quad::default() },
                Background::Color(color),
            );
        };
        if self.background.a > 0.0 {
            quad(b, self.background);
        }
        let (w, h) = ((b.width / sx).round() as i32, (b.height / sy).round() as i32);
        for line in border_lines((w, h), self.thickness, self.sunken) {
            let [x0, y0, x1, y1] = line.rect;
            let r = Rectangle {
                x: b.x + x0 as f32 * sx,
                y: b.y + y0 as f32 * sy,
                width: (x1 - x0) as f32 * sx,
                height: (y1 - y0) as f32 * sy,
            };
            quad(r, if line.light { LIGHT } else { DARK });
        }
    }
}

impl<'a, M: 'a, R: UiRenderer + 'a> From<ToolkitBorder> for Element<'a, M, iced_core::Theme, R> {
    fn from(border: ToolkitBorder) -> Self {
        Element::new(border)
    }
}

#[cfg(test)]
#[path = "border_tests.rs"]
mod tests;
