//! The lobby dialog stack paints this layer just below its controls. Only events
//! the dialog leaves unhandled reach it, including typing meant for a focused
//! chat field behind the dialog.
use super::{Message, MODAL_BACKDROP};
use ee_iced::UiRenderer;
use iced_core::widget::{Tree, Widget};
use iced_core::{keyboard, layout, mouse, renderer, Event, Layout, Length, Rectangle, Shell, Size, Theme};

pub(super) struct Backdrop;

impl<R: UiRenderer> Widget<Message, Theme, R> for Backdrop {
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
        _theme: &Theme,
        _style: &renderer::Style,
        layout: Layout<'_>,
        _cursor: mouse::Cursor,
        _viewport: &Rectangle,
    ) {
        renderer.fill_quad(renderer::Quad { bounds: layout.bounds(), ..Default::default() }, MODAL_BACKDROP);
    }

    fn update(
        &mut self,
        _tree: &mut Tree,
        event: &Event,
        _layout: Layout<'_>,
        _cursor: mouse::Cursor,
        _renderer: &R,
        _clipboard: &mut dyn iced_core::Clipboard,
        shell: &mut Shell<'_, Message>,
        _viewport: &Rectangle,
    ) {
        if matches!(
            event,
            Event::Keyboard(keyboard::Event::KeyPressed {
                key: keyboard::Key::Named(keyboard::key::Named::Escape),
                ..
            })
        ) {
            shell.publish(Message::CancelLobbyModal);
        }
        if matches!(event, Event::Keyboard(_) | Event::Mouse(_) | Event::Touch(_)) {
            shell.capture_event();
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
        mouse::Interaction::Idle
    }
}
