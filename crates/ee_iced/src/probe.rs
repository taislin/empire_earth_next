//! What the test fixture lists of an iced screen: every widget that reports a [`ProbeTag`] (the skinned button
//! does) with its key, label and bounds, gathered by an iced operation after each frame's layout.

use iced_core::widget::Operation;
use iced_core::{Rectangle, Vector};

/// A probed widget's report, handed to the probe through `Operation::custom`.
pub struct ProbeTag {
    pub key: &'static str,
    pub label: String,
}

/// One probed widget: its key (stable, what the fixture's `iclick` names), label and bounds (logical pixels).
#[derive(Clone, Debug, PartialEq)]
pub struct Probed {
    pub key: &'static str,
    pub label: String,
    pub bounds: Rectangle,
}

/// The operation that gathers [`Probed`]s.
#[derive(Default)]
pub struct Probe {
    pub found: Vec<Probed>,
    scroll: Option<(Rectangle, Vector)>,
    pending_scroll: Option<(Rectangle, Vector)>,
}

impl Operation for Probe {
    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation)) {
        let previous = self.scroll;
        if let Some(child) = self.pending_scroll.take() {
            self.scroll = Some(child);
        }
        operate(self);
        self.scroll = previous;
    }

    // Iced reports a scrollable immediately before traversing its contents. Keep its translation
    // and clip local to those descendants so neighboring controls retain screen coordinates.
    fn scrollable(
        &mut self,
        _id: Option<&iced_core::widget::Id>,
        bounds: Rectangle,
        _content_bounds: Rectangle,
        translation: Vector,
        _state: &mut dyn iced_core::widget::operation::Scrollable,
    ) {
        let (viewport, offset) = self.scroll.unwrap_or((Rectangle::INFINITE, Vector::ZERO));
        let visible = viewport.intersection(&(bounds + offset)).unwrap_or_default();
        self.pending_scroll = Some((visible, offset - translation));
    }

    fn custom(&mut self, _id: Option<&iced_core::widget::Id>, bounds: Rectangle, state: &mut dyn std::any::Any) {
        if let Some(tag) = state.downcast_ref::<ProbeTag>() {
            let bounds = match self.scroll {
                Some((viewport, offset)) => {
                    let Some(visible) = viewport.intersection(&(bounds + offset)) else { return };
                    visible
                }
                None => bounds,
            };
            self.found.push(Probed { key: tag.key, label: tag.label.clone(), bounds });
        }
    }
}

/// The operation that finds whether a widget holds the keyboard focus (a text input being typed into)
/// and collects the screen-space bounds of all focusable widgets so mouse clicks can update focus synchronously.
#[derive(Default)]
pub struct FocusProbe {
    pub focused: bool,
    pub focusable_bounds: Vec<Rectangle>,
}

impl Operation for FocusProbe {
    fn traverse(&mut self, operate: &mut dyn FnMut(&mut dyn Operation)) {
        operate(self);
    }

    fn focusable(
        &mut self,
        _id: Option<&iced_core::widget::Id>,
        bounds: Rectangle,
        state: &mut dyn iced_core::widget::operation::Focusable,
    ) {
        self.focused |= state.is_focused();
        if bounds.width > 0.0 && bounds.height > 0.0 {
            self.focusable_bounds.push(bounds);
        }
    }
}

use iced_core::layout::{self, Layout};
use iced_core::widget::tree::{self, Tree};
use iced_core::widget::Widget;
use iced_core::{mouse, overlay, renderer, Clipboard, Element, Event, Length, Shell, Size, Theme};

/// Wraps any widget so the fixture's [`Probe`] reports its `key`, `label`, and layout bounds.
pub struct ProbeWrap<'a, M, R> {
    key: &'static str,
    label: String,
    content: Element<'a, M, Theme, R>,
}

impl<'a, M, R> ProbeWrap<'a, M, R> {
    pub fn new(key: &'static str, label: impl Into<String>, content: impl Into<Element<'a, M, Theme, R>>) -> Self {
        Self { key, label: label.into(), content: content.into() }
    }
}

impl<M, R: crate::UiRenderer> Widget<M, Theme, R> for ProbeWrap<'_, M, R> {
    fn tag(&self) -> tree::Tag {
        self.content.as_widget().tag()
    }

    fn state(&self) -> tree::State {
        self.content.as_widget().state()
    }

    fn children(&self) -> Vec<Tree> {
        vec![Tree::new(&self.content)]
    }

    fn diff(&self, tree: &mut Tree) {
        tree.diff_children(std::slice::from_ref(&self.content));
    }

    fn size(&self) -> Size<Length> {
        self.content.as_widget().size()
    }

    fn layout(&mut self, tree: &mut Tree, renderer: &R, limits: &layout::Limits) -> layout::Node {
        self.content.as_widget_mut().layout(&mut tree.children[0], renderer, limits)
    }

    fn operate(&mut self, tree: &mut Tree, layout: Layout<'_>, renderer: &R, operation: &mut dyn Operation) {
        let mut tag = ProbeTag { key: self.key, label: self.label.clone() };
        operation.custom(None, layout.bounds(), &mut tag);
        self.content.as_widget_mut().operate(&mut tree.children[0], layout, renderer, operation);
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
        self.content.as_widget_mut().update(
            &mut tree.children[0],
            event,
            layout,
            cursor,
            renderer,
            clipboard,
            shell,
            viewport,
        );
    }

    fn mouse_interaction(
        &self,
        tree: &Tree,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        viewport: &Rectangle,
        renderer: &R,
    ) -> mouse::Interaction {
        self.content.as_widget().mouse_interaction(&tree.children[0], layout, cursor, viewport, renderer)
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
        self.content.as_widget().draw(&tree.children[0], renderer, theme, style, layout, cursor, viewport);
    }

    fn overlay<'b>(
        &'b mut self,
        tree: &'b mut Tree,
        layout: Layout<'b>,
        renderer: &R,
        viewport: &Rectangle,
        translation: iced_core::Vector,
    ) -> Option<overlay::Element<'b, M, Theme, R>> {
        self.content.as_widget_mut().overlay(&mut tree.children[0], layout, renderer, viewport, translation)
    }
}

impl<'a, M: 'a, R: crate::UiRenderer + 'a> From<ProbeWrap<'a, M, R>> for Element<'a, M, Theme, R> {
    fn from(wrap: ProbeWrap<'a, M, R>) -> Self {
        Element::new(wrap)
    }
}

/// The probed widgets of `element` laid out at `size`: what the fixture would list of it (for tests of screens and
/// widgets).
pub fn probe<M, R: crate::UiRenderer>(
    element: iced_core::Element<'_, M, iced_core::Theme, R>,
    size: iced_core::Size,
    renderer: &mut R,
) -> Vec<Probed> {
    let cache = iced_runtime::user_interface::Cache::default();
    let mut ui = iced_runtime::UserInterface::build(element, size, cache, renderer);
    let mut probe = Probe::default();
    ui.operate(renderer, &mut probe);
    probe.found
}

#[cfg(test)]
#[path = "probe_tests.rs"]
mod tests;
