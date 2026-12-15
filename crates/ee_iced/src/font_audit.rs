//! Render-time font-family auditor: wraps any [`crate::UiRenderer`] to capture every [`iced_core::Font`] actually
//! requested while laying out and drawing an iced widget tree (including `text`, `text_input`, `text_editor`, and
//! `PlacedText`), and verifies each requested font resolves to a compiled-in face via [`crate::check_builtin_font`].

use iced_core::text::Paragraph as _;
use iced_core::{
    image, mouse, renderer, text, Background, Color, Element, Font, Pixels, Point, Rectangle, Size, Theme,
    Transformation,
};

use crate::UiRenderer;

/// Transparent [`text::Editor`] wrapper that tracks every [`Font`] passed to `update` or `highlight` so
/// [`FontAuditRenderer::fill_editor`] can audit multi-line text editors as well as paragraphs and `text_input`s.
#[derive(Default)]
pub struct AuditEditor<E> {
    inner: E,
    fonts: Vec<Font>,
}

impl<E: text::Editor<Font = Font>> AuditEditor<E> {
    fn record_font(&mut self, font: Font) {
        if !self.fonts.contains(&font) {
            self.fonts.push(font);
        }
    }
}

impl<E: text::Editor<Font = Font>> text::Editor for AuditEditor<E> {
    type Font = Font;

    fn with_text(text: &str) -> Self {
        Self { inner: E::with_text(text), fonts: Vec::new() }
    }

    fn is_empty(&self) -> bool {
        self.inner.is_empty()
    }

    fn cursor(&self) -> text::editor::Cursor {
        self.inner.cursor()
    }

    fn selection(&self) -> text::editor::Selection {
        self.inner.selection()
    }

    fn copy(&self) -> Option<String> {
        self.inner.copy()
    }

    fn line(&self, index: usize) -> Option<text::editor::Line<'_>> {
        self.inner.line(index)
    }

    fn line_count(&self) -> usize {
        self.inner.line_count()
    }

    fn perform(&mut self, action: text::editor::Action) {
        self.inner.perform(action);
    }

    fn move_to(&mut self, cursor: text::editor::Cursor) {
        self.inner.move_to(cursor);
    }

    fn bounds(&self) -> Size {
        self.inner.bounds()
    }

    fn min_bounds(&self) -> Size {
        self.inner.min_bounds()
    }

    fn update(
        &mut self,
        new_bounds: Size,
        new_font: Self::Font,
        new_size: Pixels,
        new_line_height: text::LineHeight,
        new_wrapping: text::Wrapping,
        new_highlighter: &mut impl text::Highlighter,
    ) {
        self.record_font(new_font);
        self.inner.update(new_bounds, new_font, new_size, new_line_height, new_wrapping, new_highlighter);
    }

    fn highlight<H: text::Highlighter>(
        &mut self,
        font: Self::Font,
        highlighter: &mut H,
        format_highlight: impl Fn(&H::Highlight) -> text::highlighter::Format<Self::Font>,
    ) {
        self.record_font(font);
        self.inner.highlight(font, highlighter, format_highlight);
    }
}

/// Transparent [`UiRenderer`] wrapper that records every [`Font`] passed to `fill_paragraph`, `fill_editor`, or
/// `fill_text`.
pub struct FontAuditRenderer<R> {
    /// The texts drawn with `fill_text` (the placed glyphs), in draw order.
    drawn: Vec<String>,
    inner: R,
    requested: Vec<Font>,
    draw_calls: usize,
}

impl<R> FontAuditRenderer<R> {
    pub fn new(inner: R) -> Self {
        Self { inner, requested: Vec::new(), draw_calls: 0, drawn: Vec::new() }
    }

    /// The texts drawn with `fill_text` (the placed glyphs), in draw order.
    pub fn drawn_texts(&self) -> &[String] {
        &self.drawn
    }

    pub fn requested_fonts(&self) -> &[Font] {
        &self.requested
    }

    pub fn text_draw_calls(&self) -> usize {
        self.draw_calls
    }

    fn record(&mut self, font: Font) {
        self.draw_calls += 1;
        if !self.requested.contains(&font) {
            self.requested.push(font);
        }
    }
}

impl<R: iced_core::Renderer> iced_core::Renderer for FontAuditRenderer<R> {
    fn start_layer(&mut self, bounds: Rectangle) {
        self.inner.start_layer(bounds);
    }

    fn end_layer(&mut self) {
        self.inner.end_layer();
    }

    fn start_transformation(&mut self, transformation: Transformation) {
        self.inner.start_transformation(transformation);
    }

    fn end_transformation(&mut self) {
        self.inner.end_transformation();
    }

    fn fill_quad(&mut self, quad: renderer::Quad, background: impl Into<Background>) {
        self.inner.fill_quad(quad, background);
    }

    fn reset(&mut self, new_bounds: Rectangle) {
        self.inner.reset(new_bounds);
    }

    fn allocate_image(
        &mut self,
        handle: &image::Handle,
        callback: impl FnOnce(Result<image::Allocation, image::Error>) + Send + 'static,
    ) {
        self.inner.allocate_image(handle, callback);
    }
}

impl<R: image::Renderer<Handle = image::Handle>> image::Renderer for FontAuditRenderer<R> {
    type Handle = image::Handle;

    fn load_image(&self, handle: &Self::Handle) -> Result<image::Allocation, image::Error> {
        self.inner.load_image(handle)
    }

    fn measure_image(&self, handle: &Self::Handle) -> Option<Size<u32>> {
        self.inner.measure_image(handle)
    }

    fn draw_image(&mut self, img: image::Image<Self::Handle>, bounds: Rectangle, clip_bounds: Rectangle) {
        self.inner.draw_image(img, bounds, clip_bounds);
    }
}

impl<R: text::Renderer<Font = Font>> text::Renderer for FontAuditRenderer<R> {
    type Font = Font;
    type Paragraph = R::Paragraph;
    type Editor = AuditEditor<R::Editor>;

    const ICON_FONT: Self::Font = R::ICON_FONT;
    const CHECKMARK_ICON: char = R::CHECKMARK_ICON;
    const ARROW_DOWN_ICON: char = R::ARROW_DOWN_ICON;
    const SCROLL_UP_ICON: char = R::SCROLL_UP_ICON;
    const SCROLL_DOWN_ICON: char = R::SCROLL_DOWN_ICON;
    const SCROLL_LEFT_ICON: char = R::SCROLL_LEFT_ICON;
    const SCROLL_RIGHT_ICON: char = R::SCROLL_RIGHT_ICON;
    const ICED_LOGO: char = R::ICED_LOGO;

    fn default_font(&self) -> Self::Font {
        self.inner.default_font()
    }

    fn default_size(&self) -> Pixels {
        self.inner.default_size()
    }

    fn fill_paragraph(&mut self, paragraph: &Self::Paragraph, position: Point, color: Color, clip_bounds: Rectangle) {
        self.record(paragraph.font());
        self.inner.fill_paragraph(paragraph, position, color, clip_bounds);
    }

    fn fill_editor(&mut self, editor: &Self::Editor, position: Point, color: Color, clip_bounds: Rectangle) {
        for &font in &editor.fonts {
            self.record(font);
        }
        self.inner.fill_editor(&editor.inner, position, color, clip_bounds);
    }

    fn fill_text(&mut self, t: text::Text<String, Self::Font>, position: Point, color: Color, clip_bounds: Rectangle) {
        self.record(t.font);
        self.drawn.push(t.content.clone());
        self.inner.fill_text(t, position, color, clip_bounds);
    }
}

/// Lays out and draws `element` at `size` using `FontAuditRenderer<R>`, then validates every [`Font`] actually
/// requested during rendering against [`crate::check_builtin_font`].
///
/// Returns `Ok((requested_fonts, text_draw_calls))` when every rendered text item resolved to a compiled-in face
/// (with no host/system fonts loaded), or `Err(errors)` listing every unknown/unregistered family or host-font
/// violation.
pub fn audit_rendered_fonts_with_count<M, R: UiRenderer>(
    element: Element<'_, M, Theme, FontAuditRenderer<R>>,
    size: Size,
    inner: R,
) -> Result<(Vec<Font>, usize), Vec<String>> {
    audit_rendered_fonts_with_host_fonts(element, size, inner, &[]).map(|(fonts, calls, _)| (fonts, calls))
}

/// [`audit_rendered_fonts_with_count`] with the caller's host fallback faces loaded (a translation's CJK font,
/// [`crate::HostFallbackFont`]): those are allowed beside the compiled-in faces. Returns the requested fonts, the
/// text draw calls and the texts drawn with `fill_text`.
pub fn audit_rendered_fonts_with_host_fonts<M, R: UiRenderer>(
    element: Element<'_, M, Theme, FontAuditRenderer<R>>,
    size: Size,
    inner: R,
    host_fonts: &[crate::HostFallbackFont],
) -> Result<(Vec<Font>, usize, Vec<String>), Vec<String>> {
    let mut renderer = FontAuditRenderer::new(inner);
    let cache = iced_runtime::user_interface::Cache::default();
    let mut ui = iced_runtime::UserInterface::build(element, size, cache, &mut renderer);
    ui.draw(&mut renderer, &Theme::Dark, &renderer::Style::default(), mouse::Cursor::Unavailable);

    let requested = renderer.requested_fonts().to_vec();
    let draw_calls = renderer.text_draw_calls();
    let mut errors = Vec::new();
    for &font in &requested {
        if let Err(err) = crate::check_font_with_host_fonts(font, host_fonts) {
            errors.push(err);
        }
    }
    if errors.is_empty() {
        Ok((requested, draw_calls, renderer.drawn))
    } else {
        Err(errors)
    }
}

/// Lays out and draws `element` at `size` using `FontAuditRenderer<R>`, then validates every [`Font`] actually
/// requested during rendering against [`crate::check_builtin_font`].
///
/// Returns `Ok(requested_fonts)` when every rendered text item resolved to a compiled-in face (with no host/system
/// fonts loaded), or `Err(errors)` listing every unknown/unregistered family or host-font violation.
pub fn audit_rendered_fonts<M, R: UiRenderer>(
    element: Element<'_, M, Theme, FontAuditRenderer<R>>,
    size: Size,
    inner: R,
) -> Result<Vec<Font>, Vec<String>> {
    audit_rendered_fonts_with_count(element, size, inner).map(|(fonts, _)| fonts)
}

#[cfg(test)]
mod tests {
    use super::*;
    use iced_core::font::Weight;

    fn tiny_skia() -> iced_tiny_skia::Renderer {
        iced_tiny_skia::Renderer::new(Font::with_name("Liberation Sans"), Pixels(14.0))
    }

    #[test]
    fn unknown_font_family_fails_render_time_audit() {
        let _guard = crate::font_tests::font_test_lock();
        crate::load_test_fonts();
        let size = Size::new(200.0, 40.0);

        for bad in ["NoSuchFontFamily", "Arial", "Segoe UI"] {
            let el: Element<'_, (), Theme, FontAuditRenderer<iced_tiny_skia::Renderer>> =
                iced_widget::text("Hello").font(Font::with_name(bad)).size(14.0).into();
            let err = audit_rendered_fonts(el, size, tiny_skia())
                .expect_err(&format!("rendering with unknown family {bad:?} must fail"));
            assert!(err.iter().any(|e| e.contains(bad)), "expected error mentioning {bad:?}, got {err:?}");
        }

        // PlacedText with an unknown family must also fail the render-time audit.
        let metrics = crate::LineMetrics { ascent_em: 0.9, descent_em: 0.2 };
        let placed = crate::PlacedText::new(
            vec![crate::PlacedGlyph { ch: 'A', x: 0.0, baseline: 12.0 }],
            Font::with_name("Arial"),
            14.0,
            metrics,
            Color::WHITE,
        );
        let el: Element<'_, (), Theme, FontAuditRenderer<iced_tiny_skia::Renderer>> = placed.into();
        let err = audit_rendered_fonts(el, size, tiny_skia()).expect_err("PlacedText with Arial must fail");
        assert!(err.iter().any(|e| e.contains("Arial")), "unexpected errors: {err:?}");
    }

    #[test]
    fn builtin_font_families_pass_render_time_audit() {
        let _guard = crate::font_tests::font_test_lock();
        crate::load_test_fonts();
        let size = Size::new(200.0, 60.0);

        let sans_bold =
            Font { family: iced_core::font::Family::Name("Liberation Sans"), weight: Weight::Bold, ..Font::DEFAULT };
        let serif = Font::with_name("Liberation Serif");
        let el: Element<'_, (), Theme, FontAuditRenderer<iced_tiny_skia::Renderer>> = iced_widget::column![
            iced_widget::text("Title").font(serif).size(16.0),
            iced_widget::text("Body").font(sans_bold).size(12.0),
        ]
        .into();

        let requested = audit_rendered_fonts(el, size, tiny_skia()).expect("built-in families must pass");
        assert!(requested.contains(&serif));
        assert!(requested.contains(&sans_bold));
    }

    #[test]
    fn text_input_and_text_editor_fonts_are_audited() {
        let _guard = crate::font_tests::font_test_lock();
        crate::load_test_fonts();
        let size = Size::new(240.0, 80.0);

        // 1. text_input with non-empty value and unknown family must fail.
        let bad_input: Element<'_, String, Theme, FontAuditRenderer<iced_tiny_skia::Renderer>> =
            iced_widget::text_input("Placeholder", "Typed value")
                .font(Font::with_name("Arial"))
                .size(14.0)
                .on_input(std::convert::identity)
                .into();
        let err = audit_rendered_fonts(bad_input, size, tiny_skia()).expect_err("text_input with Arial must fail");
        assert!(err.iter().any(|e| e.contains("Arial")), "unexpected errors: {err:?}");

        // 2. text_input with empty value (placeholder only) and unknown family must also fail.
        let bad_placeholder: Element<'_, String, Theme, FontAuditRenderer<iced_tiny_skia::Renderer>> =
            iced_widget::text_input("Enter name...", "")
                .font(Font::with_name("Segoe UI"))
                .size(14.0)
                .on_input(std::convert::identity)
                .into();
        let err = audit_rendered_fonts(bad_placeholder, size, tiny_skia())
            .expect_err("placeholder-only text_input with Segoe UI must fail");
        assert!(err.iter().any(|e| e.contains("Segoe UI")), "unexpected errors: {err:?}");

        // 3. text_input with built-in Liberation Sans passes and records the font.
        let good_font = Font::with_name("Liberation Sans");
        let good_input: Element<'_, String, Theme, FontAuditRenderer<iced_tiny_skia::Renderer>> =
            iced_widget::text_input("Placeholder", "Typed value")
                .font(good_font)
                .size(14.0)
                .on_input(std::convert::identity)
                .into();
        let requested = audit_rendered_fonts(good_input, size, tiny_skia()).expect("built-in text_input must pass");
        assert!(requested.contains(&good_font));

        // 4. text_editor (fill_editor) with unknown family must fail, and with built-in family must pass.
        let content_bad = iced_widget::text_editor::Content::with_text("Line 1\nLine 2");
        let bad_editor: Element<
            '_,
            iced_widget::text_editor::Action,
            Theme,
            FontAuditRenderer<iced_tiny_skia::Renderer>,
        > = iced_widget::text_editor(&content_bad)
            .font(Font::with_name("Tahoma"))
            .size(14.0)
            .on_action(std::convert::identity)
            .into();
        let err = audit_rendered_fonts(bad_editor, size, tiny_skia()).expect_err("text_editor with Tahoma must fail");
        assert!(err.iter().any(|e| e.contains("Tahoma")), "unexpected errors: {err:?}");

        let content_good = iced_widget::text_editor::Content::with_text("Line 1\nLine 2");
        let good_editor: Element<
            '_,
            iced_widget::text_editor::Action,
            Theme,
            FontAuditRenderer<iced_tiny_skia::Renderer>,
        > = iced_widget::text_editor(&content_good).font(good_font).size(14.0).on_action(std::convert::identity).into();
        let requested = audit_rendered_fonts(good_editor, size, tiny_skia()).expect("built-in text_editor must pass");
        assert!(requested.contains(&good_font));
    }
}
