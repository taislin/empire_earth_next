//! Text placed glyph by glyph: each character drawn at a pen position the caller worked out (the toolkit's: whole-pixel
//! advances, no kerning, the baseline on a whole pixel), so lines break and glyphs stand where the toolkit put them and
//! only the glyphs' rasterization is iced's.
//!
//! cosmic-text puts a line's baseline at `top + (line_height - (ascent + descent)) / 2 + ascent` (its face's ascent
//! and descent per em times the size); with the line box exactly `ascent + descent` tall the baseline is
//! `top + ascent`, which is how [`PlacedText`] lands each glyph on its baseline ([`PlacedText::line_top`]).

use iced_core::layout::{self, Layout};
use iced_core::text::{Alignment, LineHeight, Shaping, Wrapping};
use iced_core::widget::tree::Tree;
use iced_core::widget::Widget;
use iced_core::{alignment, mouse, renderer, Color, Element, Font, Length, Pixels, Point, Rectangle, Size, Vector};

/// A face's vertical metrics per em as cosmic-text lays a line out (ttf-parser's ascender and descender: OS/2's
/// typographic values when the face asks for them, else hhea's).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct LineMetrics {
    pub ascent_em: f32,
    pub descent_em: f32,
}

impl LineMetrics {
    /// The metrics of the TrueType face `bytes`; `None` when it does not parse.
    pub fn from_face(bytes: &[u8]) -> Option<LineMetrics> {
        let face = ttf_parser::Face::parse(bytes, 0).ok()?;
        let upem = f32::from(face.units_per_em());
        Some(LineMetrics {
            ascent_em: f32::from(face.ascender()) / upem,
            descent_em: -f32::from(face.descender()) / upem,
        })
    }
}

/// One glyph: its character and pen position (`x` the pen, `baseline` the baseline's row), relative to the widget.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PlacedGlyph {
    pub ch: char,
    pub x: f32,
    pub baseline: f32,
}

/// The glyphs drawn once as a picture, whole pixels on or off (the WON lobby's text: its platform font draws without
/// smoothing at its own size, as GDI drew small sizes at `DEFAULT_QUALITY`): the picture's top-left `offset` from
/// the text's origin, its `size` in pixels. The picture holds the text in its colour; another colour (a hover) draws
/// the glyphs instead.
#[derive(Clone, Debug)]
pub struct MonoBitmap {
    pub handle: iced_core::image::Handle,
    pub offset: Vector,
    pub size: Size,
}

/// A run of [`PlacedGlyph`]s in one font, size and colour, with an optional drop shadow (the toolkit's shadowed
/// fonts: the text again in the shadow colour, offset).
pub struct PlacedText {
    glyphs: Vec<PlacedGlyph>,
    font: Font,
    size: f32,
    metrics: LineMetrics,
    color: Color,
    shadow: Option<(Color, Vector)>,
    mono: Option<MonoBitmap>,
    width: Length,
    height: Length,
}

impl PlacedText {
    pub fn new(glyphs: Vec<PlacedGlyph>, font: Font, size: f32, metrics: LineMetrics, color: Color) -> Self {
        PlacedText {
            glyphs,
            font,
            size,
            metrics,
            color,
            shadow: None,
            mono: None,
            width: Length::Fill,
            height: Length::Fill,
        }
    }

    /// Draws the text (in its own colour, without a shadow) as `bitmap` instead of glyph by glyph.
    pub fn mono(mut self, bitmap: MonoBitmap) -> Self {
        self.mono = Some(bitmap);
        self
    }

    /// The picture the text draws as, if any ([`PlacedText::mono`]).
    pub fn mono_bitmap(&self) -> Option<&MonoBitmap> {
        self.mono.as_ref()
    }

    /// Draws the glyphs first in `color`, offset by `offset`.
    pub fn shadow(mut self, color: Color, offset: Vector) -> Self {
        self.shadow = Some((color, offset));
        self
    }

    pub fn width(mut self, width: impl Into<Length>) -> Self {
        self.width = width.into();
        self
    }

    pub fn height(mut self, height: impl Into<Length>) -> Self {
        self.height = height.into();
        self
    }

    /// The glyphs (for tests).
    pub fn glyphs(&self) -> &[PlacedGlyph] {
        &self.glyphs
    }

    /// The text of each line in order (glyphs sharing a baseline, trailing spaces dropped).
    pub fn lines(&self) -> Vec<String> {
        let mut lines: Vec<(f32, String)> = Vec::new();
        for g in &self.glyphs {
            match lines.last_mut() {
                Some((baseline, line)) if *baseline == g.baseline => line.push(g.ch),
                _ => lines.push((g.baseline, g.ch.to_string())),
            }
        }
        lines.into_iter().map(|(_, l)| l.trim_end().to_owned()).collect()
    }

    /// Where the line box of a glyph on `baseline` starts (see the module note). The text's position is taken to
    /// a whole pixel and the baseline (that plus the ascent) rounded, so a whole-pixel top a rounded ascent above a
    /// whole-pixel baseline lands the glyph exactly on it at every size.
    pub fn line_top(&self, baseline: f32) -> f32 {
        baseline - (self.metrics.ascent_em * self.size).round()
    }

    fn line_height(&self) -> f32 {
        (self.metrics.ascent_em + self.metrics.descent_em) * self.size
    }

    /// The colour the text draws in unless a widget gives another ([`PlacedText::draw_at`]).
    pub fn color(&self) -> Color {
        self.color
    }

    /// The drop shadow `(color, offset)`, if any.
    pub fn shadow_spec(&self) -> Option<(Color, Vector)> {
        self.shadow
    }

    /// Draws the text (and its shadow) with its glyph positions taken from `origin`, in `color`: how a widget draws
    /// the label it was given laid out (its hover or focus colour instead of the text's own).
    pub fn draw_at<R: crate::UiRenderer>(&self, renderer: &mut R, origin: Point, color: Color, clip: Rectangle) {
        if let Some(mono) = self.mono.as_ref().filter(|_| color == self.color && self.shadow.is_none()) {
            let bounds = Rectangle {
                x: (origin.x + mono.offset.x).round(),
                y: (origin.y + mono.offset.y).round(),
                width: mono.size.width,
                height: mono.size.height,
            };
            let picture = iced_core::image::Image::new(mono.handle.clone())
                .filter_method(iced_core::image::FilterMethod::Nearest)
                .snap(true);
            renderer.draw_image(picture, bounds, clip);
            return;
        }
        if let Some((shadow, offset)) = self.shadow {
            self.draw_glyphs(renderer, origin + offset, shadow, clip);
        }
        self.draw_glyphs(renderer, origin, color, clip);
    }

    fn draw_glyphs<R: iced_core::text::Renderer<Font = Font>>(
        &self,
        renderer: &mut R,
        origin: Point,
        color: Color,
        clip: Rectangle,
    ) {
        let line_height = self.line_height();
        let mut buf = [0u8; 4];
        for g in &self.glyphs {
            if g.ch.is_whitespace() {
                continue;
            }
            let text = iced_core::Text {
                content: g.ch.encode_utf8(&mut buf).to_owned(),
                bounds: Size::new(f32::INFINITY, line_height),
                size: Pixels(self.size),
                line_height: LineHeight::Absolute(Pixels(line_height)),
                font: self.font,
                align_x: Alignment::Left,
                align_y: alignment::Vertical::Top,
                shaping: Shaping::Basic,
                wrapping: Wrapping::None,
            };
            let at = Point::new(origin.x + g.x, origin.y + self.line_top(g.baseline));
            renderer.fill_text(text, at, color, clip);
        }
    }
}

impl<M, R: crate::UiRenderer> Widget<M, iced_core::Theme, R> for PlacedText {
    fn size(&self) -> Size<Length> {
        Size::new(self.width, self.height)
    }

    fn layout(&mut self, _tree: &mut Tree, _renderer: &R, limits: &layout::Limits) -> layout::Node {
        layout::Node::new(limits.resolve(self.width, self.height, Size::ZERO))
    }

    /// Reports each line (the glyphs of one baseline, trailing spaces dropped) as a text, as iced's text widget does.
    fn operate(
        &mut self,
        _tree: &mut Tree,
        layout: Layout<'_>,
        _renderer: &R,
        operation: &mut dyn iced_core::widget::Operation,
    ) {
        for line in self.lines() {
            operation.text(None, layout.bounds(), &line);
        }
    }

    fn draw(
        &self,
        _tree: &Tree,
        renderer: &mut R,
        _theme: &iced_core::Theme,
        _style: &renderer::Style,
        layout: Layout<'_>,
        _cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        self.draw_at(renderer, layout.bounds().position(), self.color, *viewport);
    }
}

impl<'a, M: 'a, R: crate::UiRenderer + 'a> From<PlacedText> for Element<'a, M, iced_core::Theme, R> {
    fn from(text: PlacedText) -> Self {
        Element::new(text)
    }
}

#[cfg(test)]
#[path = "placed_text_tests.rs"]
mod tests;
