//! The scenario editor's sliders' input in iced (the Players tab's citizen percentages, the options page's unit limit
//! and wonders): a transparent layer over the drawn slider that handles the mouse as the toolkit's `UISlider` does.
//!
//! - A press on the thumb starts a drag, and the drag keeps the pixel offset of the press within the thumb
//!   (`slider::press`); each move reports the thumb's new leading point (`slider::mouse_move`, which the toolkit's
//!   slider clamps to its track and turns into a value: [`EditorSliderInput::on_drag`]).
//! - A press on the track outside the thumb, released over the control, pages toward the release
//!   (`slider::button_up`: [`EditorSliderInput::on_release`]); the release of a drag only ends it.
//!
//! Points are in the editor's design pixels (the toolkit's coordinates: the window's logical pixels over the
//! editor's scale, whole pixels as the toolkit floors the mouse), so the toolkit's slider does the arithmetic.

use ee_iced::probe::ProbeTag;
use ee_iced::UiRenderer;
use iced_core::layout::{self, Layout};
use iced_core::widget::tree::{self, Tree};
use iced_core::widget::{Operation, Widget};
use iced_core::{mouse, Element, Event, Length, Point, Rectangle, Shell, Size};

/// The drag in progress: the press's offset within the thumb (design pixels).
#[derive(Default)]
struct State {
    pressed: bool,
    drag_offset: Option<i32>,
}

/// The input layer of a toolkit slider whose control rectangle is this widget's bounds.
pub struct EditorSliderInput<'a, M> {
    key: &'static str,
    label: String,
    /// The thumb's leading and trailing edges along the track (design pixels, inclusive as the toolkit's rectangle).
    thumb: (f32, f32),
    /// A vertical slider (`UISlider`'s style 1): the track runs down, the points' y is along it.
    vertical: bool,
    /// The editor's scale (logical pixels per design pixel) along x and y.
    scale: (f32, f32),
    on_drag: Box<dyn Fn(Point) -> M + 'a>,
    on_release: Box<dyn Fn(Point) -> M + 'a>,
}

/// A design point of a logical one: the toolkit's whole mouse pixels.
pub fn design_point(p: Point, scale: (f32, f32)) -> Point {
    Point::new((p.x / scale.0).floor(), (p.y / scale.1).floor())
}

impl<'a, M> EditorSliderInput<'a, M> {
    /// The layer probed as `key` with `label` (the value); `thumb` is the toolkit's thumb's left and right edges.
    pub fn new(
        key: &'static str,
        label: impl Into<String>,
        thumb: (f32, f32),
        scale: (f32, f32),
        on_drag: impl Fn(Point) -> M + 'a,
        on_release: impl Fn(Point) -> M + 'a,
    ) -> Self {
        Self {
            key,
            label: label.into(),
            thumb,
            scale,
            on_drag: Box::new(on_drag),
            on_release: Box::new(on_release),
            vertical: false,
        }
    }

    /// The slider runs down (`UISlider`'s style 1); `thumb` is then its top and bottom edges.
    pub fn vertical(mut self) -> Self {
        self.vertical = true;
        self
    }

    /// The point's coordinate along the track.
    fn along(&self, p: Point) -> f32 {
        if self.vertical {
            p.y
        } else {
            p.x
        }
    }

    /// Whether the design point `p` is on the thumb (`UIRectangle::Contains`: inclusive edges).
    fn on_thumb(&self, p: Point) -> bool {
        let a = self.along(p);
        a >= self.thumb.0 && a <= self.thumb.1
    }
}

impl<M, R: UiRenderer> Widget<M, iced_core::Theme, R> for EditorSliderInput<'_, M> {
    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Fill)
    }

    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }

    fn state(&self) -> tree::State {
        tree::State::new(State::default())
    }

    fn layout(&mut self, _tree: &mut Tree, _renderer: &R, limits: &layout::Limits) -> layout::Node {
        layout::Node::new(limits.resolve(Length::Fill, Length::Fill, Size::ZERO))
    }

    fn operate(&mut self, _tree: &mut Tree, layout: Layout<'_>, _renderer: &R, operation: &mut dyn Operation) {
        let mut tag = ProbeTag { key: self.key, label: self.label.clone() };
        operation.custom(None, layout.bounds(), &mut tag);
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _renderer: &R,
        _clipboard: &mut dyn iced_core::Clipboard,
        shell: &mut Shell<'_, M>,
        _viewport: &Rectangle,
    ) {
        let state = tree.state.downcast_mut::<State>();
        let bounds = layout.bounds();
        match event {
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                let Some(at) = cursor.position_over(bounds) else {
                    return;
                };
                let p = design_point(at, self.scale);
                state.pressed = true;
                state.drag_offset = self.on_thumb(p).then(|| self.along(p) as i32 - self.thumb.0 as i32);
                shell.capture_event();
            }
            Event::Mouse(mouse::Event::CursorMoved { position }) => {
                if let Some(offset) = state.drag_offset {
                    let p = design_point(*position, self.scale);
                    let at = if self.vertical {
                        Point::new(p.x, p.y - offset as f32)
                    } else {
                        Point::new(p.x - offset as f32, p.y)
                    };
                    shell.publish((self.on_drag)(at));
                    shell.capture_event();
                }
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) => {
                if !state.pressed {
                    return;
                }
                state.pressed = false;
                if state.drag_offset.take().is_some() {
                    shell.capture_event();
                    return;
                }
                if let Some(at) = cursor.position_over(bounds) {
                    shell.publish((self.on_release)(design_point(at, self.scale)));
                    shell.capture_event();
                }
            }
            _ => {}
        }
    }

    fn mouse_interaction(
        &self,
        _tree: &Tree,
        _layout: Layout<'_>,
        _cursor: mouse::Cursor,
        _viewport: &Rectangle,
        _renderer: &R,
    ) -> mouse::Interaction {
        // the toolkit's pointer stays the game's
        mouse::Interaction::None
    }

    fn draw(
        &self,
        _tree: &Tree,
        _renderer: &mut R,
        _theme: &iced_core::Theme,
        _style: &iced_core::renderer::Style,
        _layout: Layout<'_>,
        _cursor: mouse::Cursor,
        _viewport: &Rectangle,
    ) {
    }
}

impl<'a, M: 'a, R: UiRenderer + 'a> From<EditorSliderInput<'a, M>> for Element<'a, M, iced_core::Theme, R> {
    fn from(input: EditorSliderInput<'a, M>) -> Self {
        Element::new(input)
    }
}

#[cfg(test)]
#[path = "slider_tests.rs"]
mod tests;
