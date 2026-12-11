//! A screen's hot keys: [`KeyShortcuts`] wraps a screen's content and publishes a message for each of its keys
//! pressed, as the toolkit form's `AddHotKey` table did (a model-backed screen has no toolkit form, so its keys are
//! its own). A key a widget inside took first (a focused text input's Enter) is not the screen's.

use iced_core::keyboard::{self, key};
use iced_core::layout::{self, Layout};
use iced_core::widget::tree::{self, Tree};
use iced_core::widget::{Operation, Widget};
use iced_core::{mouse, overlay, renderer, Clipboard, Element, Event, Length, Rectangle, Shell, Size, Theme};

/// `content` with the hot keys `keys`: each a named key and the message its press publishes.
pub struct KeyShortcuts<'a, M, R> {
    keys: Vec<(key::Named, M)>,
    content: Element<'a, M, Theme, R>,
}

impl<'a, M, R> KeyShortcuts<'a, M, R> {
    pub fn new(content: impl Into<Element<'a, M, Theme, R>>) -> Self {
        Self { keys: Vec::new(), content: content.into() }
    }

    /// The key `named` publishes `message` (the first of a key's entries wins).
    pub fn on_key(mut self, named: key::Named, message: M) -> Self {
        self.keys.push((named, message));
        self
    }
}

impl<M: Clone, R: crate::UiRenderer> Widget<M, Theme, R> for KeyShortcuts<'_, M, R> {
    fn tag(&self) -> tree::Tag {
        self.content.as_widget().tag()
    }

    fn state(&self) -> tree::State {
        self.content.as_widget().state()
    }

    fn children(&self) -> Vec<Tree> {
        self.content.as_widget().children()
    }

    fn diff(&self, tree: &mut Tree) {
        self.content.as_widget().diff(tree);
    }

    fn size(&self) -> Size<Length> {
        self.content.as_widget().size()
    }

    fn layout(&mut self, tree: &mut Tree, renderer: &R, limits: &layout::Limits) -> layout::Node {
        self.content.as_widget_mut().layout(tree, renderer, limits)
    }

    fn operate(&mut self, tree: &mut Tree, layout: Layout<'_>, renderer: &R, operation: &mut dyn Operation) {
        self.content.as_widget_mut().operate(tree, layout, renderer, operation);
    }

    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        renderer: &R,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, M>,
        viewport: &Rectangle,
    ) {
        self.content.as_widget_mut().update(tree, event, layout, cursor, renderer, clipboard, shell, viewport);
        if shell.is_event_captured() {
            return;
        }
        if let Event::Keyboard(keyboard::Event::KeyPressed { key: keyboard::Key::Named(named), .. }) = event {
            if let Some((_, message)) = self.keys.iter().find(|(k, _)| k == named) {
                shell.publish(message.clone());
                shell.capture_event();
            }
        }
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &R,
    ) -> mouse::Interaction {
        self.content.as_widget().mouse_interaction(tree, layout, cursor, viewport, renderer)
    }

    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut R,
        theme: &Theme,
        style: &renderer::Style,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
    ) {
        self.content.as_widget().draw(tree, renderer, theme, style, layout, cursor, viewport);
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        renderer: &R,
        viewport: &Rectangle,
        translation: iced_core::Vector,
    ) -> Option<overlay::Element<'b, M, Theme, R>> {
        self.content.as_widget_mut().overlay(tree, layout, renderer, viewport, translation)
    }
}

impl<'a, M: Clone + 'a, R: crate::UiRenderer + 'a> From<KeyShortcuts<'a, M, R>> for Element<'a, M, Theme, R> {
    fn from(keys: KeyShortcuts<'a, M, R>) -> Self {
        Element::new(keys)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use iced_core::{Point, Settings};
    use iced_test::simulator::Simulator;
    use iced_widget::{button, text};

    type Cpu = iced_tiny_skia::Renderer;

    #[derive(Clone, Debug, PartialEq)]
    enum Msg {
        Ok,
        Cancel,
        Clicked,
    }

    fn press(named: key::Named) -> Event {
        Event::Keyboard(keyboard::Event::KeyPressed {
            key: keyboard::Key::Named(named),
            modified_key: keyboard::Key::Named(named),
            physical_key: key::Physical::Unidentified(key::NativeCode::Unidentified),
            location: keyboard::Location::Standard,
            modifiers: keyboard::Modifiers::empty(),
            text: None,
            repeat: false,
        })
    }

    fn screen<'a>() -> Element<'a, Msg, Theme, Cpu> {
        KeyShortcuts::new(button(text("x")).on_press(Msg::Clicked).width(100).height(30))
            .on_key(key::Named::Enter, Msg::Ok)
            .on_key(key::Named::Escape, Msg::Cancel)
            .on_key(key::Named::Enter, Msg::Cancel)
            .into()
    }

    #[test]
    fn its_keys_publish_their_messages_and_others_nothing() {
        let size = Size::new(200.0, 100.0);
        let mut ui: Simulator<'_, Msg, Theme, Cpu> = Simulator::with_size(Settings::default(), size, screen());
        ui.simulate([press(key::Named::Enter), press(key::Named::Tab), press(key::Named::Escape)]);
        assert_eq!(ui.into_messages().collect::<Vec<_>>(), vec![Msg::Ok, Msg::Cancel]);
    }

    #[test]
    fn the_content_still_takes_the_mouse() {
        let size = Size::new(200.0, 100.0);
        let mut ui: Simulator<'_, Msg, Theme, Cpu> = Simulator::with_size(Settings::default(), size, screen());
        let at = Point::new(10.0, 10.0);
        ui.point_at(at);
        ui.simulate([
            Event::Mouse(mouse::Event::CursorMoved { position: at }),
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)),
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)),
        ]);
        assert_eq!(ui.into_messages().collect::<Vec<_>>(), vec![Msg::Clicked]);
    }
}
