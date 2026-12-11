//! Text laid out the toolkit's way for the iced screens: the toolkit's own font (the same face, pixel size and
//! style: its whole-pixel advances, ascent and line height) breaks the lines (`ee_ui::wrap`, the multi-line label's
//! word wrap) and places each glyph; iced ([`ee_iced::PlacedText`]) rasterizes them. Only the glyphs' antialiasing then
//! differs from the toolkit's screen.

use std::cell::RefCell;

use ee_base::plat_ui::font::{create_font, draw_into, PlatFont, TARGET_PREMULTIPLIED};
use ee_iced::{LineMetrics, MonoBitmap, PlacedGlyph, PlacedText};
use iced_core::font::Weight;
use iced_core::{Color, Font, Rectangle, Size, Vector};

use super::theme;

/// `kScrollBarWidth` (20, `ee_ui` label_fit.rs) plus the pixel between it and the text: what a multi-line label's
/// text loses to its scroll bar.
const SCROLL_BAR_SPAN: f32 = 20.0 + 1.0;

/// A face of the toolkit's ("Tahoma", the built-in Liberation Sans, or "Times New Roman", Liberation Serif).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Face {
    Sans,
    Serif,
}

/// The mono pictures a font keeps (the texts drawn last, see [`ToolkitFont::mono_text`]).
const MONO_CACHE: usize = 256;

/// A mono picture's key: each glyph's character and whole-pixel pen and baseline, and the colour.
type MonoKey = (Vec<(char, i32, i32)>, [u8; 4]);

/// One toolkit font at a pixel size (`GEFont(name, size)`: the em `size` pixels tall).
pub struct ToolkitFont {
    plat: Box<PlatFont>,
    /// the same font without smoothing (whole pixels on or off: the WON lobby's text)
    mono: Box<PlatFont>,
    font: Font,
    size: f32,
    metrics: LineMetrics,
    /// the mono pictures made last, oldest first (the same picture each frame: uploaded once)
    bitmaps: RefCell<Vec<(MonoKey, MonoBitmap)>>,
}

impl ToolkitFont {
    /// The font `face` at `px` pixels (bold or not); `None` when the built-in faces are not registered.
    pub fn new(face: Face, px: u32, bold: bool) -> Option<ToolkitFont> {
        let (name, faces, font): (&[u8], _, _) = match face {
            Face::Sans => (b"Arial", ee_base::plat_ui::font::builtin_sans(), theme::sans as fn(Weight) -> Font),
            Face::Serif => (b"Times New Roman", ee_base::plat_ui::font::builtin_serif(), theme::serif),
        };
        let plat = create_font(name, -(px as i32), bold, false, false, true)?;
        let mono = create_font(name, -(px as i32), bold, false, false, false)?;
        let metrics = LineMetrics::from_face(faces[usize::from(bold)])?;
        Some(ToolkitFont {
            plat,
            mono,
            font: font(if bold { Weight::Bold } else { Weight::Normal }),
            size: px as f32,
            metrics,
            bitmaps: RefCell::new(Vec::new()),
        })
    }

    /// The ascent in whole pixels (the baseline's distance below a line's top).
    pub fn ascent(&self) -> i32 {
        self.plat.metrics().ascent
    }

    /// A line's height (`ascent + descent`, the toolkit's line pitch).
    pub fn line_height(&self) -> i32 {
        self.plat.metrics().height
    }

    /// The width of `text` (the sum of its whole-pixel advances).
    pub fn measure(&self, text: &str) -> i32 {
        text.chars().map(|ch| self.advance(ch)).sum()
    }

    /// A character's whole-pixel advance: the toolkit font's, or a full em for the CJK text the built-in faces lack
    /// (the CJK fallback font draws it a full em wide; the built-in face would answer its `?`).
    pub fn advance(&self, ch: char) -> i32 {
        if is_cjk_wide(ch) {
            self.size as i32
        } else {
            let mut buf = [0u8; 4];
            self.plat.measure(ch.encode_utf8(&mut buf).as_bytes())
        }
    }

    /// `text` broken into the lines a multi-line label `width` pixels wide shows (`UITextLabel::SetText`).
    pub fn wrap(&self, text: &str, width: f32) -> Vec<String> {
        let mut source = text.as_bytes().to_vec();
        source.push(0);
        let mut lines = Vec::new();
        ee_ui::wrap::split_lines(
            &ee_ui::text::Platform,
            &mut |word: &[u8]| self.measure(&String::from_utf8_lossy(word)) as f32,
            &source,
            width,
            &mut |line: &[u8]| lines.push(String::from_utf8_lossy(line).into_owned()),
        );
        lines
    }

    /// The glyphs of `line` with the pen starting at `x` on `baseline`.
    pub fn place(&self, line: &str, x: f32, baseline: f32, out: &mut Vec<PlacedGlyph>) {
        let mut pen = x;
        for ch in line.chars() {
            out.push(PlacedGlyph { ch, x: pen, baseline });
            pen += self.advance(ch) as f32;
        }
    }

    /// The widget drawing `glyphs` in this font.
    pub fn text(&self, glyphs: Vec<PlacedGlyph>, color: Color) -> PlacedText {
        PlacedText::new(glyphs, self.font, self.size, self.metrics, color)
    }

    /// The widget drawing `glyphs` in this font without smoothing, whole pixels on or off, as the WON lobby's
    /// platform font draws at its own size (`ee_won_gui::platfont`: GDI's `DEFAULT_QUALITY`): the glyphs drawn once
    /// into a picture by the platform font itself. Text with a CJK character draws glyph by glyph (the built-in
    /// faces have none; iced's CJK fallback draws it).
    pub fn mono_text(&self, glyphs: Vec<PlacedGlyph>, color: Color) -> PlacedText {
        let bitmap = self.mono_bitmap(&glyphs, color);
        let text = self.text(glyphs, color);
        match bitmap {
            Some(b) => text.mono(b),
            None => text,
        }
    }

    /// The picture of `glyphs` in `color` drawn by the mono font (None: nothing to draw, or a CJK character).
    pub fn mono_bitmap(&self, glyphs: &[PlacedGlyph], color: Color) -> Option<MonoBitmap> {
        let drawn: Vec<&PlacedGlyph> = glyphs.iter().filter(|g| !g.ch.is_whitespace()).collect();
        if drawn.is_empty() || drawn.iter().any(|g| is_cjk_wide(g.ch)) {
            return None;
        }
        let rgba = color.into_rgba8();
        let key: MonoKey =
            (drawn.iter().map(|g| (g.ch, g.x.round() as i32, g.baseline.round() as i32)).collect(), rgba);
        if let Some((_, b)) = self.bitmaps.borrow().iter().find(|(k, _)| *k == key) {
            return Some(b.clone());
        }
        let m = self.mono.metrics();
        // room for the glyphs' bearings past their cells
        let pad = (self.size / 4.0).ceil() as i32 + 2;
        let left = key.0.iter().map(|&(_, x, _)| x).min()? - pad;
        let right = key.0.iter().map(|&(ch, x, _)| x + self.advance(ch)).max()? + pad;
        let top = key.0.iter().map(|&(_, _, b)| b).min()? - m.ascent - pad;
        let bottom = key.0.iter().map(|&(_, _, b)| b).max()? + (m.height - m.ascent) + pad;
        let (w, h) = (right - left, bottom - top);
        if w <= 0 || h <= 0 {
            return None;
        }
        let pitch = w as usize * 4;
        let mut pixels = vec![0u8; pitch * h as usize];
        let argb = u32::from_be_bytes([0xFF, rgba[0], rgba[1], rgba[2]]);
        let mut buf = [0u8; 4];
        for &(ch, x, baseline) in &key.0 {
            let text = ch.encode_utf8(&mut buf).as_bytes();
            let (gx, gy) = (x - left, baseline - m.ascent - top);
            draw_into(&self.mono, text, gx, gy, argb, false, 0, None, &mut pixels, pitch, w, h, TARGET_PREMULTIPLIED);
        }
        // the platform font's BGRA (alpha: on or off) as RGBA in the text's alpha
        for px in pixels.as_chunks_mut::<4>().0 {
            px.swap(0, 2);
            px[3] = if px[3] != 0 { rgba[3] } else { 0 };
        }
        let bitmap = MonoBitmap {
            handle: iced_core::image::Handle::from_rgba(w as u32, h as u32, pixels),
            offset: Vector::new(left as f32, top as f32),
            size: Size::new(w as f32, h as f32),
        };
        let mut cache = self.bitmaps.borrow_mut();
        if cache.len() >= MONO_CACHE {
            cache.remove(0);
        }
        cache.push((key, bitmap.clone()));
        Some(bitmap)
    }
}

/// A character of the Korean and Chinese text (Hangul, the CJK ideographs, kana, CJK punctuation and the full-width
/// forms): the built-in Liberation faces have none of them; the CJK fallback font draws them a full em wide.
pub fn is_cjk_wide(ch: char) -> bool {
    matches!(
        ch as u32,
        0x1100..=0x11FF
            | 0x2E80..=0x303F
            | 0x3040..=0x9FFF
            | 0xA960..=0xA97F
            | 0xAC00..=0xD7AF
            | 0xF900..=0xFAFF
            | 0xFE30..=0xFE4F
            | 0xFF00..=0xFF60
            | 0xFFE0..=0xFFE6
            | 0x20000..=0x3FFFF
    )
}

/// A multi-line text label's glyphs (`UITextLabel` with lines: word-wrapped to its text rectangle, each line a line
/// height below the last, left aligned), relative to the label's control rectangle `rect` (inclusive pixels, as
/// `theme::scale_frac_rect` gives it). The text rectangle is the control's inset by the border and a pixel
/// (`label_fit::location_rects`); the scroll bar's strip comes off its right when the lines overflow it, or always
/// when `scroll_strip` (a label whose lines were split while its scroll bar was up keeps them) -> the glyphs and
/// the lines' total height.
pub fn multi_line_label(
    font: &ToolkitFont,
    text: &str,
    rect: Rectangle,
    border: f32,
    scroll_strip: bool,
) -> (Vec<PlacedGlyph>, f32) {
    let inset = 1.0 + border;
    let width = rect.width - 1.0 - 2.0 * inset;
    let height = font.line_height() as f32;
    let mut lines = font.wrap(text, if scroll_strip { width - SCROLL_BAR_SPAN } else { width });
    if !scroll_strip && lines.len() as f32 * height > rect.height - 1.0 - 2.0 * inset {
        lines = font.wrap(text, width - SCROLL_BAR_SPAN);
    }
    let mut glyphs = Vec::new();
    for (i, line) in lines.iter().enumerate() {
        let baseline = inset + i as f32 * height + font.ascent() as f32;
        font.place(line, inset, baseline, &mut glyphs);
    }
    (glyphs, lines.len() as f32 * height)
}

/// A one-line label's glyphs centred in its control rectangle `rect` (inclusive pixels), relative to the rectangle:
/// [`label_line`] centred, no border. Measured on the briefing's title at 1024 x 768 (Tahoma 24 in a 946 x 39
/// control): its ink starts at x 453, rows 18 to 40, as the toolkit's.
pub fn centered_label(font: &ToolkitFont, text: &str, rect: Rectangle) -> Vec<PlacedGlyph> {
    label_line(font, text, rect, 0.0, Align::Center, false)
}

/// A label's text alignment (`mTextAlignment`: 0 left, 1 centred, any other right).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Align {
    Left,
    Center,
    Right,
}

/// `UITextLabel`'s margin (`kTextLabelMargin`, `ee_ui::draw::TEXT_LABEL_MARGIN`).
const LABEL_MARGIN: f32 = 6.0;

/// The toolkit's inclusive rectangle of an iced one (`UiRect`: `right - left` is a pixel less than the count).
fn ui_rect(rect: Rectangle) -> (f32, f32, f32, f32) {
    (0.0, 0.0, rect.width - 1.0, rect.height - 1.0)
}

/// The glyphs of the one line `text` with its top left at (`x`, `y`), taken to whole pixels as the toolkit's text
/// draw does.
fn line_at(font: &ToolkitFont, text: &str, x: f32, y: f32) -> Vec<PlacedGlyph> {
    let mut glyphs = Vec::new();
    font.place(text, x.floor(), y.floor() + font.ascent() as f32, &mut glyphs);
    glyphs
}

/// A one-line text label's glyphs (`UITextLabel::CopyData`, `ee_ui::draw::label_one_line_location`), relative to
/// its control rectangle `rect` (inclusive pixels): the text rectangle is the control's inset by the border and a
/// pixel (`label_fit::location_rects`); the line is placed by `align` and centred vertically. A label fitted to its
/// text (`mFitRectToText`) first takes its text's width plus the margin, placed by the alignment and rounded
/// (`label_fit::compute_rect`), and keeps half the margin from its left or right edge.
pub fn label_line(
    font: &ToolkitFont,
    text: &str,
    rect: Rectangle,
    border: f32,
    align: Align,
    fit: bool,
) -> Vec<PlacedGlyph> {
    let (w, h) = (font.measure(text) as f32, font.line_height() as f32);
    let (mut left, mut top, mut right, mut bottom) = ui_rect(rect);
    if fit {
        match align {
            Align::Center => left = (right - left) * 0.5 + left - w * 0.5,
            Align::Right => left = right - w,
            Align::Left => {}
        }
        top = (bottom - top) * 0.5 + top - h * 0.5;
        right = left + LABEL_MARGIN + w;
        bottom = top + h;
        (left, top, right, bottom) = (left.round(), top.round(), right.round(), bottom.round());
    }
    let inset = border + 1.0;
    let (tl, tt, tr, tb) = (left + inset, top + inset, right - inset, bottom - inset);
    let half_margin = if fit { LABEL_MARGIN * 0.5 } else { 0.0 };
    let x = match align {
        Align::Left => tl + half_margin,
        Align::Center => (tr - tl) * 0.5 + tl - w * 0.5,
        Align::Right => tr - w - half_margin,
    };
    line_at(font, text, x, (tb - tt) * 0.5 + tt - h * 0.5)
}

/// A button's text (`UIButton::CopyData`), relative to its control rectangle `rect`: the text rectangle is the
/// control's inset by the border; the text is centred in it when it is narrower (lower) than it, else it starts at
/// its left (top). The toolkit moves it a pixel down and right while the button is pressed (the widget's part).
pub fn button_line(font: &ToolkitFont, text: &str, rect: Rectangle, border: f32) -> Vec<PlacedGlyph> {
    let (w, h) = (font.measure(text) as f32, font.line_height() as f32);
    let (left, top, right, bottom) = ui_rect(rect);
    let (tl, tt, tr, tb) = (left + border, top + border, right - border, bottom - border);
    let x = if w < tr - tl { (tr - tl) * 0.5 + tl - w * 0.5 } else { tl };
    let y = if h < tb - tt { (tb - tt) * 0.5 + tt - h * 0.5 } else { tt };
    line_at(font, text, x, y)
}

/// The label of a check box or radio button (`UICheckBox::SetText`, `UIRadioButton::SetText`: a left-aligned
/// one-line label beside the box), relative to the control's rectangle `rect`. The label starts the box's width
/// right of the control's left edge: its height when the bitmap scales to it (`mScaleBitmap`: the radio tabs), else
/// the 20 px bitmap column (`kScrollBarWidth`); it keeps the border from the other edges. Beside the column the text
/// stands a pixel further left than the label's text rectangle (measured).
pub fn toggle_line(
    font: &ToolkitFont,
    text: &str,
    rect: Rectangle,
    border: f32,
    scale_bitmap: bool,
) -> Vec<PlacedGlyph> {
    let (_, _, right, bottom) = ui_rect(rect);
    // measured at 1024 x 768 (the settings screen): beside the 20 px column the text starts at the label's own left
    // edge, a pixel left of where its text rectangle's inset puts it; beside a scaled bitmap (a radio tab) it starts
    // at the inset
    let left = if scale_bitmap { bottom + border } else { border + SCROLL_BAR_WIDTH - 1.0 };
    let label =
        Rectangle { x: left, y: border, width: right - border - left + 1.0, height: bottom - 3.0 * border + 1.0 };
    let mut glyphs = label_line(font, text, label, 0.0, Align::Left, false);
    for g in &mut glyphs {
        (g.x, g.baseline) = (g.x + left, g.baseline + border);
    }
    glyphs
}

/// A list box's row `i` (`UILBString::DrawTextA`): the line at the text rectangle's left (the control's inset by
/// the border and a pixel), `i` line heights below its top, relative to the control's rectangle.
pub fn list_row(font: &ToolkitFont, text: &str, border: f32, i: usize) -> Vec<PlacedGlyph> {
    let inset = border + 1.0;
    line_at(font, text, inset, inset + (i as i32 * font.line_height()) as f32)
}

/// `kScrollBarWidth`: the check box's and radio button's bitmap column.
const SCROLL_BAR_WIDTH: f32 = 20.0;

/// How a control's font is sized (`UITableControl::SetupFont`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FontScale {
    /// The font table's size (`mScaleToControl` off).
    Table,
    /// The closest size to the control's height less twice its border (`mScaleToControl` on).
    Control,
    /// The closest size to the table font's line height scaled by the window's height over the form's designed
    /// height (`mScaleToControl` on, a control with lines of text: combo, list and multi-line boxes and labels).
    Window,
}

/// A control's font: its `dbuifonts` record (face, size, bold, `mStyle10` drop shadow) and how `SetupFont` sizes it
/// ([`super::ui_db::UiDb::control_font`] reads it from the control's `dbuicontrols` record).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ControlFont {
    pub face: Face,
    pub px: u32,
    pub bold: bool,
    pub scale: FontScale,
    pub shadow: bool,
}

impl ControlFont {
    /// A Tahoma record (`tahoma_<px>[_bold]`).
    pub const fn tahoma(px: u32, bold: bool, scale: FontScale) -> ControlFont {
        ControlFont { face: Face::Sans, px, bold, scale, shadow: false }
    }

    /// A Times New Roman record (`times_new_roman<px>[_bold]`).
    pub const fn times(px: u32, bold: bool, scale: FontScale) -> ControlFont {
        ControlFont { face: Face::Serif, px, bold, scale, shadow: false }
    }

    /// One of the game's global fonts (`gamecpp::startup::FONTS`: Empire Earth.cpp's `kFonts`), the fonts the
    /// scenario editor's screens draw with (they have no `dbuicontrols` records), at its own size.
    pub fn global(k: usize) -> ControlFont {
        let (family, bold, size) = crate::gamecpp::startup::global_font(k);
        // Times New Roman is the built-in serif; Arial, Courier New and Tahoma the built-in sans
        let face = if family == 1 { Face::Serif } else { Face::Sans };
        ControlFont { face, px: size as u32, bold, scale: FontScale::Table, shadow: false }
    }

    /// Marks the font as shadowed (`dbuifonts.csv` `mStyle10 = 1`, `GEFontStyle::kFontStyleShadow = 0x10`).
    pub const fn with_shadow(mut self) -> ControlFont {
        self.shadow = true;
        self
    }
}

/// The toolkit's drop-shadow offset in logical pixels at 1x scale (`ee_render::dx7::draw2d::text_draw`: 1 px down-right).
pub const SHADOW_OFFSET: iced_core::Vector = iced_core::Vector::new(1.0, 1.0);

/// The toolkit's drop-shadow offset in logical pixels at DPI `scale` (`ee_render::dx7::draw2d::text_draw`:
/// `round(scale).max(1)` physical pixels down-right, converted to logical pixels by dividing by `scale`).
pub fn shadow_offset(scale: f32) -> iced_core::Vector {
    let s = if scale > 1.0 { scale } else { 1.0 };
    let logical = s.round().max(1.0) / s;
    iced_core::Vector::new(logical, logical)
}

/// The toolkit's drop-shadow colour for foreground `color` (`ee_render::dx7::draw2d::text_draw`: solid black
/// when `r + g + b > 0.1`, solid white otherwise).
pub fn shadow_color(color: Color) -> Color {
    if color.r + color.g + color.b > 0.1 {
        Color::BLACK
    } else {
        Color::WHITE
    }
}

/// `CreateClosestFont`'s size for a pixel height (`ee_ui::font::closest_size`: `height * 72 / 96 + 1`).
pub fn closest_px(pixel_height: i64) -> u32 {
    (pixel_height.max(0) * 72 / 96 + 1) as u32
}

#[cfg(test)]
#[path = "toolkit_text_tests.rs"]
mod tests;

/// `SetupFont`'s pixel size for a font that scales to the window (multi-line labels, list and combo boxes): the
/// table font's line height by the window's height over the form's designed height, floored, as
/// `CreateClosestFont` sizes it (`height * 72 / 96 + 1`).
pub fn window_scaled_px(table_font: &ToolkitFont, window_height: f32, designed_height: f32) -> u32 {
    closest_px((table_font.line_height() as f32 * window_height / designed_height).floor() as i64)
}

/// A screen's toolkit fonts, made once per face, size and style (a font renders its glyph table when made).
pub struct FontCache {
    fonts: std::cell::RefCell<Vec<(FontKey, std::rc::Rc<ToolkitFont>)>>,
    /// The physical pixels per logical one the screen is drawn at (the frame's target, [`ee_iced::Target::scale`]):
    /// the drop shadow's offset depends on it.
    render_scale: f32,
}

impl Default for FontCache {
    fn default() -> FontCache {
        FontCache { fonts: Default::default(), render_scale: 1.0 }
    }
}

/// A [`FontCache`] entry's face, pixel size and boldness.
type FontKey = (Face, u32, bool);

impl FontCache {
    /// The scale the screen is drawn at (set by the runtime before each frame).
    pub fn set_render_scale(&mut self, scale: f32) {
        self.render_scale = scale;
    }

    /// The scale the screen is drawn at.
    pub fn render_scale(&self) -> f32 {
        self.render_scale
    }

    /// The font of a control `rect` (inclusive pixels) with `border` on a form designed `designed_height` high in a
    /// window `window_height` high, sized as `SetupFont` sizes it.
    pub fn control(
        &self,
        font: ControlFont,
        rect: Rectangle,
        border: f32,
        window_height: f32,
        designed_height: f32,
    ) -> Option<std::rc::Rc<ToolkitFont>> {
        let px = self.control_px(font, rect, border, window_height, designed_height)?;
        self.get(font.face, px, font.bold)
    }

    /// The pixel size `SetupFont` gives `font` for a control `rect` (inclusive pixels) with `border` on a form
    /// designed `designed_height` high in a window `window_height` high; `None` when the faces are not registered
    /// (a window-scaled size needs the table font's line height).
    pub fn control_px(
        &self,
        font: ControlFont,
        rect: Rectangle,
        border: f32,
        window_height: f32,
        designed_height: f32,
    ) -> Option<u32> {
        Some(match font.scale {
            FontScale::Table => font.px,
            FontScale::Control => closest_px((rect.height - 1.0 - 2.0 * border).floor() as i64),
            FontScale::Window => {
                let table = self.get(font.face, font.px, font.bold)?;
                window_scaled_px(&table, window_height, designed_height)
            }
        })
    }

    /// The font `face` at `px` (bold or not), made on first use; `None` when the faces are not registered.
    pub fn get(&self, face: Face, px: u32, bold: bool) -> Option<std::rc::Rc<ToolkitFont>> {
        let key = (face, px, bold);
        if let Some((_, f)) = self.fonts.borrow().iter().find(|(k, _)| *k == key) {
            return Some(f.clone());
        }
        let font = std::rc::Rc::new(ToolkitFont::new(face, px, bold)?);
        self.fonts.borrow_mut().push((key, font.clone()));
        Some(font)
    }
}

/// A screen's text laid out the toolkit's way: its font cache and the window's and form's heights the fonts scale
/// by. Each method gives the control's text as a [`PlacedText`] relative to the control's rectangle (inclusive
/// pixels), or `None` when the text is empty or the faces are not registered.
pub struct TextLayout<'a> {
    pub fonts: &'a FontCache,
    pub window_height: f32,
    pub designed_height: f32,
}

impl TextLayout<'_> {
    pub(crate) fn font(&self, font: ControlFont, rect: Rectangle, border: f32) -> Option<std::rc::Rc<ToolkitFont>> {
        self.fonts.control(font, rect, border, self.window_height, self.designed_height)
    }

    fn finish(&self, f: &ToolkitFont, font: ControlFont, glyphs: Vec<PlacedGlyph>, color: Color) -> PlacedText {
        let placed = f.text(glyphs, color);
        if font.shadow {
            placed.shadow(shadow_color(color), shadow_offset(self.fonts.render_scale()))
        } else {
            placed
        }
    }

    /// A one-line text label ([`label_line`]).
    #[allow(clippy::too_many_arguments)]
    pub fn label(
        &self,
        text: &str,
        rect: Rectangle,
        font: ControlFont,
        border: f32,
        align: Align,
        fit: bool,
        color: Color,
    ) -> Option<PlacedText> {
        let f = self.font(font, rect, border).filter(|_| !text.is_empty())?;
        Some(self.finish(&f, font, label_line(&f, text, rect, border, align, fit), color))
    }

    /// A multi-line text label's lines ([`multi_line_label`], no scroll strip unless the lines overflow it).
    pub fn multi_line(
        &self,
        text: &str,
        rect: Rectangle,
        font: ControlFont,
        border: f32,
        color: Color,
    ) -> Option<PlacedText> {
        let f = self.font(font, rect, border).filter(|_| !text.is_empty())?;
        let (glyphs, _) = multi_line_label(&f, text, rect, border, false);
        Some(self.finish(&f, font, glyphs, color))
    }

    /// A button's text ([`button_line`]).
    pub fn button(
        &self,
        text: &str,
        rect: Rectangle,
        font: ControlFont,
        border: f32,
        color: Color,
    ) -> Option<PlacedText> {
        let f = self.font(font, rect, border).filter(|_| !text.is_empty())?;
        Some(self.finish(&f, font, button_line(&f, text, rect, border), color))
    }

    /// A check box's or radio button's label ([`toggle_line`]).
    pub fn toggle(
        &self,
        text: &str,
        rect: Rectangle,
        font: ControlFont,
        border: f32,
        scale_bitmap: bool,
        color: Color,
    ) -> Option<PlacedText> {
        let f = self.font(font, rect, border).filter(|_| !text.is_empty())?;
        Some(self.finish(&f, font, toggle_line(&f, text, rect, border, scale_bitmap), color))
    }

    /// A combo box's selected line: its text box is a left-aligned one-line label with the combo box's border, as
    /// high as the closed box `rect`.
    pub fn combo(
        &self,
        text: &str,
        rect: Rectangle,
        font: ControlFont,
        border: f32,
        color: Color,
    ) -> Option<PlacedText> {
        self.label(text, rect, font, border, Align::Left, false, color)
    }
}
