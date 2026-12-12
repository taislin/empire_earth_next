//! Over-the-spot IME composition for the focused iced widget. The widget owns
//! the pending text. Only its eventual commit may change the game's model.

use iced_core::input_method::{InputMethod, Purpose};
use iced_core::text::{self, Paragraph as _};
use iced_core::{alignment, renderer, Color, Point, Rectangle, Size};

pub(super) fn draw<R: crate::UiRenderer>(renderer: &mut R, viewport: Size, method: InputMethod) {
    let InputMethod::Enabled { cursor, purpose: Purpose::Normal, preedit: Some(preedit) } = method else {
        return;
    };
    if preedit.content.is_empty() {
        return;
    }
    let size = preedit.text_size.unwrap_or_else(|| renderer.default_size());
    let font = renderer.default_font();
    let text = text::Text {
        content: (),
        bounds: Size::INFINITE,
        size,
        line_height: text::LineHeight::Relative(1.2),
        font,
        align_x: text::Alignment::Left,
        align_y: alignment::Vertical::Top,
        shaping: text::Shaping::Advanced,
        wrapping: text::Wrapping::None,
    };
    let shape = |content: &str| R::Paragraph::with_text(text.with_content(content));
    let paragraph = shape(&preedit.content);
    let width = (paragraph.min_width().ceil() + 4.0).min(viewport.width);
    let height = (paragraph.min_height().ceil() + 2.0).min(viewport.height);
    let x = (cursor.x - 2.0).round().clamp(0.0, viewport.width - width);
    let y = (cursor.center_y() - height / 2.0).round().clamp(0.0, viewport.height - height);
    let bounds = Rectangle { x, y, width, height };
    renderer.with_layer(bounds, |renderer| {
        let mut fill = |bounds, color| renderer.fill_quad(renderer::Quad { bounds, ..Default::default() }, color);
        fill(bounds, Color::from_rgb8(19, 24, 35));
        fill(Rectangle { y: y + height - 1.0, height: 1.0, ..bounds }, Color::from_rgb8(255, 219, 113));
        if let Some(range) = preedit.selection {
            // IME offsets are UTF-8 bytes. Never split a character, even on a truncated event.
            let offset = |i| preedit.content.get(..i).map(|prefix| shape(prefix).min_width());
            if let (Some(start), Some(end)) = (offset(range.start), offset(range.end)) {
                let selection = Rectangle { x: x + 2.0 + start, width: (end - start).max(1.0), ..bounds };
                if let Some(selected) = selection.intersection(&bounds) {
                    fill(selected, Color::from_rgb8(67, 118, 177));
                }
            }
        }
        // Use finite bounds for the cached GPU text. Transforming an infinite size
        // can leave the glyph cache with a zero-width line after the first glyph.
        let mut run = text.with_content(preedit.content);
        run.bounds = Size::new(paragraph.min_width().ceil() + 1.0, height);
        renderer.fill_text(run, Point::new(x + 2.0, y), Color::WHITE, bounds);
    });
}
