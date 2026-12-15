//! MainInternetTab's visible up/down bar and invisible separator between
//! ChatCtrl and UserList. Coordinates are relative to the 1024x768 design.
use super::{LobbyPane, Message};
use ee_iced::UiRenderer;
use iced_core::widget::{tree, Tree, Widget};
use iced_core::{layout, mouse, renderer, window, Event, Layout, Length, Point, Rectangle, Shell, Size, Theme};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Split {
    pub(super) x: i16,
    pub(super) y: i16,
    pub(super) maximized: Option<LobbyPane>,
}

impl Split {
    pub(super) fn dy(self) -> f32 {
        match self.maximized {
            Some(LobbyPane::Chat) => 104.0 - 384.0,
            Some(LobbyPane::Games) => 687.0 - 405.0,
            None => f32::from(self.y),
        }
    }

    fn hit(self, point: Point) -> Option<Handle> {
        let x = point.x - f32::from(self.x);
        let y = point.y - self.dy();
        if self.maximized.is_none() && (140.0..979.0).contains(&point.x) && (384.0..405.0).contains(&y) {
            Some(Handle::Row(point.y - f32::from(self.y)))
        } else if self.maximized != Some(LobbyPane::Games) && (758.0..768.0).contains(&x) && y >= 410.0 {
            Some(Handle::Column(x))
        } else {
            None
        }
    }
}

#[derive(Clone, Copy)]
enum Handle {
    Row(f32),
    Column(f32),
}

fn design(bounds: Rectangle, p: Point) -> Point {
    Point::new(
        9.0 + (p.x - bounds.x) * 1006.0 / bounds.width.max(1.0),
        104.0 + (p.y - bounds.y) * 583.0 / bounds.height.max(1.0),
    )
}

impl<R: UiRenderer> Widget<Message, Theme, R> for Split {
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<Option<Handle>>()
    }
    fn state(&self) -> tree::State {
        tree::State::new(None::<Handle>)
    }
    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Fill)
    }
    fn layout(&mut self, _tree: &mut Tree, _renderer: &R, limits: &layout::Limits) -> layout::Node {
        layout::Node::new(limits.resolve(Length::Fill, Length::Fill, Size::ZERO))
    }
    fn draw(
        &self,
        _tree: &Tree,
        _renderer: &mut R,
        _theme: &Theme,
        _style: &renderer::Style,
        _layout: Layout<'_>,
        _cursor: mouse::Cursor,
        _viewport: &Rectangle,
    ) {
    }
    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _renderer: &R,
        _clipboard: &mut dyn iced_core::Clipboard,
        shell: &mut Shell<'_, Message>,
        _viewport: &Rectangle,
    ) {
        let drag = tree.state.downcast_mut::<Option<Handle>>();
        let bounds = layout.bounds();
        match event {
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                *drag = cursor.position_over(bounds).and_then(|p| self.hit(design(bounds, p)));
                if drag.is_some() {
                    shell.capture_event();
                }
            }
            Event::Mouse(mouse::Event::CursorMoved { position }) => {
                let Some(handle) = *drag else { return };
                let p = design(bounds, *position);
                let mut next = *self;
                // Keep the chat at least 200px wide and leave space for the
                // two tab buttons and actions on the right. The header, filter
                // and game actions need 110px even when all rows are hidden.
                match handle {
                    Handle::Column(x) => next.x = ((p.x - x).round() as i16).clamp(-549, 47),
                    Handle::Row(y) => next.y = ((p.y - y).round() as i16).clamp(-170, 177),
                }
                if next != *self {
                    shell.publish(Message::ResizePanes(next));
                }
                shell.capture_event();
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) if drag.take().is_some() => {
                shell.capture_event()
            }
            Event::Window(window::Event::Unfocused) | Event::Mouse(mouse::Event::CursorLeft) => *drag = None,
            _ => {}
        }
    }
    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _viewport: &Rectangle,
        _renderer: &R,
    ) -> mouse::Interaction {
        let drag = *tree.state.downcast_ref::<Option<Handle>>();
        let bounds = layout.bounds();
        match drag.or_else(|| cursor.position_over(bounds).and_then(|p| self.hit(design(bounds, p)))) {
            Some(Handle::Column(_)) => mouse::Interaction::ResizingHorizontally,
            Some(Handle::Row(_)) => mouse::Interaction::ResizingVertically,
            None => mouse::Interaction::None,
        }
    }
}
