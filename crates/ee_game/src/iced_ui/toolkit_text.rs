//! Text laid out the toolkit's way for the iced screens: the toolkit's own font (the same face, pixel size and
//! style: its whole-pixel advances, ascent and line height) breaks the lines (`ee_ui::wrap`, the multi-line label's
//! word wrap) and places each glyph; iced ([`ee_iced::PlacedText`]) rasterizes them. Only the glyphs' antialiasing then
//! differs from the toolkit's screen.

use ee_base::plat_ui::font::{create_font, PlatFont};
use ee_iced::{LineMetrics, PlacedGlyph, PlacedText};
use iced_core::font::Weight;
use iced_core::{Color, Font, Rectangle};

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

/// One font record parsed from `data/db/dbuifonts.csv` (`mStringID`, `mSize`, `mBold`, `mStyle10`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct DbUiFontSpec {
    pub face: Face,
    pub px: u32,
    pub bold: bool,
    pub shadow: bool,
}

/// Looks up a font record by `id` in `data/db/dbuifonts.csv` (case-insensitive, trimmed).
pub fn dbuifont_spec(name: &str) -> Option<DbUiFontSpec> {
    use std::collections::HashMap;
    use std::sync::OnceLock;

    static TABLE: OnceLock<HashMap<String, DbUiFontSpec>> = OnceLock::new();
    let table = TABLE.get_or_init(|| {
        let csv = ee_data::text::parse_csv(include_bytes!("../../../../data/db/dbuifonts.csv"))
            .expect("data/db/dbuifonts.csv must parse");
        let col = |name: &str| {
            csv.header
                .iter()
                .position(|h| h.trim_ascii() == name.as_bytes())
                .unwrap_or_else(|| panic!("dbuifonts.csv missing column {name}"))
        };
        let i_id = col("id");
        let i_str = col("mStringID");
        let i_size = col("mSize");
        let i_bold = col("mBold");
        let i_shadow = col("mStyle10");
        let mut map = HashMap::with_capacity(csv.rows.len());
        for row in &csv.rows {
            let cell =
                |idx: usize| String::from_utf8_lossy(row.get(idx).map(|b| b.as_ref()).unwrap_or(&[])).trim().to_owned();
            let id = cell(i_id).to_ascii_lowercase();
            let px: u32 = cell(i_size).parse().unwrap_or(0);
            if id.is_empty() || px == 0 {
                continue;
            }
            let face = match cell(i_str).parse::<u32>().unwrap_or(4) {
                2 => Face::Serif,
                _ => Face::Sans,
            };
            let bold = cell(i_bold).parse::<u32>().unwrap_or(0) != 0;
            let shadow = cell(i_shadow).parse::<u32>().unwrap_or(0) != 0;
            map.insert(id, DbUiFontSpec { face, px, bold, shadow });
        }
        map
    });
    table.get(&name.trim().to_ascii_lowercase()).copied()
}

/// One toolkit font at a pixel size (`GEFont(name, size)`: the em `size` pixels tall).
pub struct ToolkitFont {
    plat: Box<PlatFont>,
    font: Font,
    size: f32,
    metrics: LineMetrics,
}

impl ToolkitFont {
    /// The font `face` at `px` pixels (bold or not); `None` when the built-in faces are not registered.
    pub fn new(face: Face, px: u32, bold: bool) -> Option<ToolkitFont> {
        let (name, faces, font): (&[u8], _, _) = match face {
            Face::Sans => (b"Arial", ee_base::plat_ui::font::builtin_sans(), theme::sans as fn(Weight) -> Font),
            Face::Serif => (b"Times New Roman", ee_base::plat_ui::font::builtin_serif(), theme::serif),
        };
        let plat = create_font(name, -(px as i32), bold, false, false, true)?;
        let metrics = LineMetrics::from_face(faces[usize::from(bold)])?;
        Some(ToolkitFont {
            plat,
            font: font(if bold { Weight::Bold } else { Weight::Normal }),
            size: px as f32,
            metrics,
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
        self.plat.measure(text.as_bytes())
    }

    /// `text` broken into the lines a multi-line label `width` pixels wide shows (`UITextLabel::SetText`).
    pub fn wrap(&self, text: &str, width: f32) -> Vec<String> {
        let mut source = text.as_bytes().to_vec();
        source.push(0);
        let mut lines = Vec::new();
        ee_ui::wrap::split_lines(
            &ee_ui::text::Platform,
            &mut |word: &[u8]| self.plat.measure(word) as f32,
            &source,
            width,
            &mut |line: &[u8]| lines.push(String::from_utf8_lossy(line).into_owned()),
        );
        lines
    }

    /// The glyphs of `line` with the pen starting at `x` on `baseline`.
    pub fn place(&self, line: &str, x: f32, baseline: f32, out: &mut Vec<PlacedGlyph>) {
        let mut pen = x;
        let mut buf = [0u8; 4];
        for ch in line.chars() {
            out.push(PlacedGlyph { ch, x: pen, baseline });
            pen += self.plat.measure(ch.encode_utf8(&mut buf).as_bytes()) as f32;
        }
    }

    /// The widget drawing `glyphs` in this font.
    pub fn text(&self, glyphs: Vec<PlacedGlyph>, color: Color) -> PlacedText {
        PlacedText::new(glyphs, self.font, self.size, self.metrics, color)
    }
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

/// A control's font: its `dbuifonts.csv` record (face, size, bold, `mStyle10` drop shadow) and how `SetupFont` sizes it.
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

    /// Builds a [`ControlFont`] directly from `data/db/dbuifonts.csv` (`mStringID`, `mSize`, `mBold`, `mStyle10`).
    /// Panics if `name` is not present in `dbuifonts.csv`.
    pub fn from_dbuifont(name: &str, scale: FontScale) -> ControlFont {
        let spec = dbuifont_spec(name).unwrap_or_else(|| panic!("unknown dbuifonts.csv entry: {name:?}"));
        ControlFont { face: spec.face, px: spec.px, bold: spec.bold, scale, shadow: spec.shadow }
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
#[derive(Default)]
pub struct FontCache(std::cell::RefCell<Vec<(FontKey, std::rc::Rc<ToolkitFont>)>>);

/// A [`FontCache`] entry's face, pixel size and boldness.
type FontKey = (Face, u32, bool);

impl FontCache {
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
        let px = match font.scale {
            FontScale::Table => font.px,
            FontScale::Control => closest_px((rect.height - 1.0 - 2.0 * border).floor() as i64),
            FontScale::Window => {
                let table = self.get(font.face, font.px, font.bold)?;
                window_scaled_px(&table, window_height, designed_height)
            }
        };
        self.get(font.face, px, font.bold)
    }

    /// The font `face` at `px` (bold or not), made on first use; `None` when the faces are not registered.
    pub fn get(&self, face: Face, px: u32, bold: bool) -> Option<std::rc::Rc<ToolkitFont>> {
        let key = (face, px, bold);
        if let Some((_, f)) = self.0.borrow().iter().find(|(k, _)| *k == key) {
            return Some(f.clone());
        }
        let font = std::rc::Rc::new(ToolkitFont::new(face, px, bold)?);
        self.0.borrow_mut().push((key, font.clone()));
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
    fn font(&self, font: ControlFont, rect: Rectangle, border: f32) -> Option<std::rc::Rc<ToolkitFont>> {
        self.fonts.control(font, rect, border, self.window_height, self.designed_height)
    }

    fn finish(&self, f: &ToolkitFont, font: ControlFont, glyphs: Vec<PlacedGlyph>, color: Color) -> PlacedText {
        let placed = f.text(glyphs, color);
        if font.shadow {
            placed.shadow(shadow_color(color), shadow_offset(ee_iced::render_scale()))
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
