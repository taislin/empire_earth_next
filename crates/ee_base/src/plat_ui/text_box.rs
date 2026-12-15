//! Wrapped text and scrollbar geometry for multiline descriptions in screen models.
//! The first layout reserves space for the scrollbar and the border, even while all lines fit.

use crate::plat_core::utf8;
use crate::plat_ui::label_fit::SCROLL_BAR_WIDTH;
use crate::plat_ui::rect::{UiPoint, UiRect};
use crate::plat_ui::slider::{SliderFields, SliderHost};

/// The box as its form row made it: its rectangle (on the form, whole pixels), its border and its font's height
/// (`GEFont::GetHeight`).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct TextBoxGeometry {
    pub rect: UiRect,
    pub border: u32,
    pub font_height: i32,
}

/// What the box shows: its lines (line ends dropped, as it draws them), the first one shown (its bar's value), how
/// many it shows at once, and its bar while the lines overflow the box.
#[derive(Clone, Debug, PartialEq)]
pub struct TextBoxView {
    pub lines: Vec<Vec<u8>>,
    pub top: u32,
    pub visible: u32,
    pub bar: Option<BarView>,
}

/// The scroll bar: its rectangle, its slider's (the thumb's track) and the thumb.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BarView {
    pub rect: UiRect,
    pub track: UiRect,
    pub thumb: UiRect,
}

/// An input on the box's bar.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum BarInput {
    /// An arrow: a line up (-1) or down (1) (`UIScrollBar::IncrementBy`).
    Step(i32),
    /// The thumb dragged to a point (its leading edge's: `UISlider`'s press on the thumb and move).
    DragTo(UiPoint),
    /// A click on the track released at a point (`UISlider::ButtonUp`: a page toward it).
    ReleaseAt(UiPoint),
}

impl TextBoxGeometry {
    /// The text area the box wraps its lines in (its steady one: the border inside the box, the bar's width off its
    /// right).
    fn text_area(&self) -> UiRect {
        let (r, b) = (self.rect, self.border as f32);
        UiRect::new(r.left + b, r.top + b, r.right - SCROLL_BAR_WIDTH - b, r.bottom - b)
    }

    /// The lines the box shows at once (the constructor's: its text area's height in font heights, floored).
    pub fn visible(&self) -> u32 {
        let (r, b) = (self.rect, self.border as f32);
        let height = (r.bottom - b) - (r.top + b);
        if self.font_height <= 0 || height <= 0.0 {
            return 0;
        }
        crate::plat_ui::rect::um_floor(height / self.font_height as f32) as u32
    }

    /// The bar as the constructor laid it out (at the text area's top right as the constructor had it, the box's
    /// height long) and its slider, the range and value set as the box sets them.
    fn slider(&self, range: u32, value: u32) -> (UiRect, PureSlider) {
        let (r, b) = (self.rect, self.border as f32);
        let at = UiPoint { x: r.right - SCROLL_BAR_WIDTH, y: r.top + b };
        let layout = crate::plat_ui::scrollbar::layout(at, (r.bottom - b) - (r.top + b), 1);
        let mut slider = PureSlider { f: blank_slider(), rect: layout.slider };
        crate::plat_ui::slider::init(&mut slider.f, &layout.slider, 1);
        slider.f.page_size = self.visible().saturating_sub(1);
        crate::plat_ui::slider::set_range(&mut slider, 0, range);
        crate::plat_ui::slider::set_current_range_value(&mut slider, value as i32);
        (layout.rect, slider)
    }
}

/// Wrap at the last space that fit. A space that overflows starts the next line, and
/// an oversized first glyph owns a line so even a collapsed box always advances.
fn wrap(width: f32, text: &[u8], measure: &mut dyn FnMut(&[u8]) -> f32) -> Vec<Vec<u8>> {
    let text = text.split(|&b| b == 0).next().unwrap_or_default();
    let mut lines = Vec::new();
    for mut rest in text.split(|&b| b == b'\n') {
        loop {
            let mut used = 0.0;
            let mut last_space = 0;
            let mut end = rest.len();
            for (at, cp, len) in utf8::chars(rest) {
                let next = at + len;
                used += measure(&rest[at..next]);
                if used > width && at != 0 {
                    end = if last_space != 0 && !utf8::is_space(cp) { last_space } else { at };
                    break;
                }
                if utf8::is_space(cp) {
                    last_space = next;
                }
            }
            lines.push(rest[..end].to_vec());
            if end == rest.len() {
                break;
            }
            rest = &rest[end..];
        }
    }
    lines
}

/// The bar's rectangle (where it stands while the lines overflow).
pub fn bar_rect(geometry: &TextBoxGeometry) -> UiRect {
    geometry.slider(0, 0).0
}

/// What the box with text `text` and bar value `top` shows; `measure` is the box's font's width of a text.
pub fn view(geometry: &TextBoxGeometry, text: &[u8], top: u32, measure: &mut dyn FnMut(&[u8]) -> f32) -> TextBoxView {
    let lines = wrap(geometry.text_area().width(), text, measure);
    let visible = geometry.visible();
    let range = (lines.len() as u32).saturating_sub(visible);
    // Clamp before the slider converts the position to its signed coordinate.
    let top = top.min(range);
    let bar = (lines.len() > visible as usize).then(|| {
        let (rect, slider) = geometry.slider(range, top);
        BarView { rect, track: slider.rect, thumb: slider.f.thumb }
    });
    TextBoxView { lines, top, visible, bar }
}

/// The bar's value after `input`, for a box of `lines` lines whose bar's value is `top` (the value unchanged while the
/// lines fit: no bar).
pub fn scroll(geometry: &TextBoxGeometry, lines: usize, top: u32, input: BarInput) -> u32 {
    let range = (lines as u32).saturating_sub(geometry.visible());
    if range == 0 {
        return top;
    }
    let (_, mut slider) = geometry.slider(range, top.min(range));
    match input {
        BarInput::Step(by) => {
            let value = slider.f.current.wrapping_add(by);
            crate::plat_ui::slider::set_current_range_value(&mut slider, value);
        }
        BarInput::DragTo(at) => crate::plat_ui::slider::drag_to(&mut slider, at),
        BarInput::ReleaseAt(at) => crate::plat_ui::slider::button_up(&mut slider, at),
    }
    slider.f.current.max(0) as u32
}

fn blank_slider() -> SliderFields {
    SliderFields {
        thumb: UiRect::default(),
        style: 1,
        pixels_per_unit: 0.0,
        units_per_pixel: 0.0,
        current: 0,
        page_size: 0,
        range: 0,
        min_range: 0,
        max_range: 0,
        min_pixel: 0,
        max_pixel: 0,
        max_thumb_pixel: 0,
        drag_offset: 0,
        is_dragging: false,
    }
}

/// The bar's slider with no control around it.
struct PureSlider {
    f: SliderFields,
    rect: UiRect,
}

impl SliderHost for PureSlider {
    fn load(&self) -> SliderFields {
        self.f
    }
    fn store(&mut self, fields: &SliderFields) {
        self.f = *fields;
    }
    fn rectangle(&self) -> UiRect {
        self.rect
    }
    fn set_dirty(&mut self) {}
    fn change_range(&mut self, value: u32) {
        self.f.current = value as i32;
    }
    fn base_set_location(&mut self, at: UiPoint) {
        let (w, h) = (self.rect.width(), self.rect.height());
        self.rect = UiRect::new(at.x, at.y, at.x + w, at.y + h);
    }
}

#[cfg(test)]
#[path = "text_box_tests.rs"]
mod tests;
