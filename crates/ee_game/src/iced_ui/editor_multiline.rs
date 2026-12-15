//! Selection and caret over the editor's measured lines. State lives in the iced widget tree so a burst of
//! keyboard events in one frame sees the preceding edits before the host has published its next snapshot.

use crate::iced_ui::toolkit_text::ToolkitFont;
use ee_base::plat_ui::text_box::{self, TextBoxGeometry};
use ee_iced::UiRenderer;
use iced_core::{
    clipboard::Kind,
    input_method,
    keyboard::{self, key::Named, Key},
    layout::{self, Layout},
    mouse, renderer,
    widget::{operation::Focusable, tree, Operation, Tree, Widget},
    Clipboard, Color, Event, Length, Rectangle, Shell, Size, Theme,
};
use std::{ops::Range, rc::Rc};

pub(super) struct Input<'a, Message> {
    pub size: Size,
    pub edit: fn(u32, String) -> Message,
    pub reveal: fn(u32, usize, usize) -> Message,
    pub lookup: Option<fn(u32) -> Message>,
    pub control: u32,
    pub value: &'a str,
    pub geometry: TextBoxGeometry,
    pub font: Rc<ToolkitFont>,
    pub top: usize,
}

#[derive(Default)]
struct State {
    id: u32,
    focused: bool,
    dragging: bool,
    edited: bool,
    preedit: Option<input_method::Preedit>,
    text: String,
    rows: Vec<Range<usize>>,
    anchor: usize,
    caret: usize,
    // A soft break has a single byte offset but two visual positions.
    at_line_end: bool,
    preferred_x: Option<f32>,
}

impl Focusable for State {
    fn is_focused(&self) -> bool {
        self.focused
    }
    fn focus(&mut self) {
        self.focused = true;
    }
    fn unfocus(&mut self) {
        self.focused = false;
        self.preedit = None;
        self.dragging = false;
    }
}

impl State {
    fn selection(&self) -> Range<usize> {
        self.anchor.min(self.caret)..self.anchor.max(self.caret)
    }

    fn row(&self) -> usize {
        let row = self.rows.partition_point(|r| r.start <= self.caret).saturating_sub(1);
        if self.at_line_end && row > 0 && self.rows[row - 1].end == self.caret {
            row - 1
        } else {
            row
        }
    }

    fn move_to(&mut self, position: usize, extend: bool) {
        self.at_line_end = false;
        self.caret = position;
        if !extend {
            self.anchor = position;
        }
        self.preferred_x = None;
    }

    fn place(&mut self, (row, position): (usize, usize), extend: bool) {
        self.move_to(position, extend);
        self.at_line_end = self.rows.get(row).is_some_and(|r| r.end == position);
    }

    fn previous(&self) -> usize {
        self.text[..self.caret].char_indices().next_back().map_or(0, |(i, _)| i)
    }

    fn next(&self) -> usize {
        self.caret + self.text[self.caret..].chars().next().map_or(0, char::len_utf8)
    }

    fn replace(&mut self, text: &str) {
        let range = self.selection();
        let at = range.start + text.len();
        if &self.text[range.clone()] != text {
            self.text.replace_range(range, text);
            self.edited = true;
        }
        self.move_to(at, false);
    }
}

impl<Message> Input<'_, Message> {
    fn reflow(&self, state: &mut State) {
        let view = text_box::view(&self.geometry, state.text.as_bytes(), 0, &mut |s| {
            self.font.measure(&String::from_utf8_lossy(s)) as f32
        });
        state.rows.clear();
        let mut start = 0;
        for line in view.lines {
            // A soft break consumes no character. An explicit newline belongs to neither adjacent line.
            let end = state.text.floor_char_boundary((start + line.len()).min(state.text.len()));
            state.rows.push(start..end);
            start = end + usize::from(state.text.as_bytes().get(end) == Some(&b'\n'));
        }
        if state.rows.is_empty() || start < state.text.len() || state.rows.last().is_some_and(|r| r.end < start) {
            state.rows.push(start..state.text.len());
        }
    }

    fn caret_rect(&self, state: &State, bounds: Rectangle, row: usize, at: usize) -> Rectangle {
        let (sx, sy) = (bounds.width / self.size.width, bounds.height / self.size.height);
        let height = self.geometry.font_height as f32 * sy;
        let advance = self.font.measure(&state.text[state.rows[row].start..at]) as f32;
        Rectangle {
            x: bounds.x + ((self.geometry.border + 1) as f32 + advance) * sx,
            y: bounds.y + 3.0 * sy + (row - self.top) as f32 * height,
            width: sx.max(1.0),
            height,
        }
    }

    fn hit(&self, state: &State, row: usize, x: f32) -> usize {
        let Some(line) = state.rows.get(row) else { return state.text.len() };
        let mut pen = 0.0;
        for (offset, ch) in state.text[line.clone()].char_indices() {
            let width = self.font.advance(ch) as f32;
            if x < pen + width * 0.5 {
                return line.start + offset;
            }
            pen += width;
        }
        line.end
    }

    fn press(
        &self,
        state: &mut State,
        key: Key<&str>,
        modifiers: keyboard::Modifiers,
        text: Option<&str>,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
    ) -> bool {
        let extend = modifiers.shift();
        let command = modifiers.command();
        let line = state.rows[state.row()].clone();
        let selection = state.selection();
        match key {
            Key::Named(Named::ArrowLeft | Named::ArrowRight) => {
                let left = key == Key::Named(Named::ArrowLeft);
                let at = if !extend && !selection.is_empty() {
                    if left {
                        selection.start
                    } else {
                        selection.end
                    }
                } else if left {
                    state.previous()
                } else {
                    state.next()
                };
                state.move_to(at, extend);
            }
            Key::Named(Named::Home) => state.move_to(if command { 0 } else { line.start }, extend),
            Key::Named(Named::End) if command => state.move_to(state.text.len(), extend),
            Key::Named(Named::End) => state.place((state.row(), line.end), extend),
            Key::Named(Named::ArrowUp | Named::ArrowDown | Named::PageUp | Named::PageDown) => {
                let x =
                    state.preferred_x.unwrap_or_else(|| self.font.measure(&state.text[line.start..state.caret]) as f32);
                let step = if matches!(key, Key::Named(Named::PageUp | Named::PageDown)) {
                    self.geometry.visible().saturating_sub(1).max(1) as usize
                } else {
                    1
                };
                let row = if matches!(key, Key::Named(Named::PageUp | Named::ArrowUp)) {
                    state.row().saturating_sub(step)
                } else {
                    (state.row() + step).min(state.rows.len() - 1)
                };
                state.place((row, self.hit(state, row, x)), extend);
                state.preferred_x = Some(x);
            }
            Key::Character("a" | "A") if command => {
                state.anchor = 0;
                state.move_to(state.text.len(), true);
            }
            Key::Character("c" | "C" | "x" | "X") if command => {
                if !selection.is_empty() {
                    clipboard.write(Kind::Standard, state.text[selection].to_owned());
                    if matches!(key, Key::Character("x" | "X")) {
                        state.replace("");
                    }
                }
            }
            Key::Character("v" | "V") if command => {
                if let Some(s) = clipboard.read(Kind::Standard) {
                    state.replace(&s.replace("\r\n", "\n").replace('\r', "\n").replace('\0', ""));
                }
            }
            Key::Named(Named::Enter) => match self.lookup {
                Some(submit) if !extend && state.text.starts_with("///") => shell.publish(submit(self.control)),
                _ => state.replace("\n"),
            },
            Key::Named(Named::Backspace | Named::Delete) => {
                if selection.is_empty() {
                    state.anchor = if key == Key::Named(Named::Backspace) { state.previous() } else { state.next() };
                }
                state.replace("");
            }
            _ if !command && text.is_some_and(|s| !s.chars().any(char::is_control)) => state.replace(text.unwrap()),
            _ => return false,
        }
        true
    }
}

impl<Message, R: UiRenderer> Widget<Message, Theme, R> for Input<'_, Message> {
    fn size(&self) -> Size<Length> {
        Size::new(Length::Fill, Length::Fill)
    }
    fn tag(&self) -> tree::Tag {
        tree::Tag::of::<State>()
    }
    fn state(&self) -> tree::State {
        let mut state = State { id: self.control, text: self.value.to_owned(), ..State::default() };
        self.reflow(&mut state);
        tree::State::new(state)
    }
    fn diff(&self, tree: &mut Tree) {
        let state = tree.state.downcast_mut::<State>();
        if state.id != self.control {
            *state = State { id: self.control, text: self.value.to_owned(), ..State::default() };
            self.reflow(state);
        } else if state.text != self.value {
            state.text = self.value.to_owned();
            state.move_to(0, false);
            self.reflow(state);
        }
    }
    fn layout(&mut self, _tree: &mut Tree, _renderer: &R, limits: &layout::Limits) -> layout::Node {
        layout::Node::new(limits.resolve(Length::Fill, Length::Fill, Size::ZERO))
    }
    fn operate(&mut self, tree: &mut Tree, layout: Layout<'_>, _renderer: &R, operation: &mut dyn Operation) {
        operation.focusable(None, layout.bounds(), tree.state.downcast_mut::<State>());
    }
    fn update(
        &mut self,
        tree: &mut Tree,
        event: &Event,
        layout: Layout<'_>,
        cursor: mouse::Cursor,
        _renderer: &R,
        clipboard: &mut dyn Clipboard,
        shell: &mut Shell<'_, Message>,
        _viewport: &Rectangle,
    ) {
        let state = tree.state.downcast_mut::<State>();
        let bounds = layout.bounds();
        let line_height = self.geometry.font_height as f32;
        let hit = |state: &State, p: iced_core::Point| {
            let row = ((p.y * self.size.height / bounds.height - 3.0) / line_height).floor() as isize;
            let row = self.top.saturating_add_signed(row);
            (row, self.hit(state, row, p.x * self.size.width / bounds.width - (self.geometry.border + 1) as f32))
        };

        match event {
            Event::Mouse(mouse::Event::ButtonPressed(mouse::Button::Left)) => {
                if let Some(at) = cursor.position_in(bounds) {
                    state.focus();
                    state.dragging = true;
                    state.place(hit(state, at), false);
                } else {
                    state.unfocus();
                }
                // Let the other inputs see this press too so they can release focus.
                shell.request_redraw();
                return;
            }
            Event::Mouse(mouse::Event::ButtonReleased(mouse::Button::Left)) => {
                state.dragging = false;
                return;
            }
            Event::Mouse(mouse::Event::CursorMoved { position }) if state.dragging => {
                state.place(hit(state, iced_core::Point::new(position.x - bounds.x, position.y - bounds.y)), true);
            }
            Event::Keyboard(keyboard::Event::KeyPressed { key, modifiers, text, .. }) if state.focused => {
                if !self.press(state, key.as_ref(), *modifiers, text.as_deref(), clipboard, shell) {
                    return;
                }
            }
            Event::InputMethod(input_method::Event::Preedit(content, selection)) if state.focused => {
                state.preedit = (!content.is_empty()).then(|| input_method::Preedit {
                    content: content.clone(),
                    selection: selection.clone(),
                    text_size: Some(iced_core::Pixels(line_height * bounds.height / self.size.height)),
                });
                shell.request_redraw();
                return;
            }
            Event::InputMethod(input_method::Event::Commit(text)) if state.focused => {
                state.preedit = None;
                state.replace(text);
            }
            Event::Window(iced_core::window::Event::Unfocused) => {
                state.unfocus();
                return;
            }
            Event::Window(iced_core::window::Event::RedrawRequested(_)) if state.focused => {
                let row = state.row();
                if row < self.top || row - self.top >= self.geometry.visible() as usize {
                    return;
                }
                shell.request_input_method(&input_method::InputMethod::Enabled {
                    cursor: self.caret_rect(state, bounds, row, state.caret),
                    purpose: input_method::Purpose::Normal,
                    preedit: state.preedit.as_ref().map(input_method::Preedit::as_ref),
                });
                return;
            }
            _ => return,
        }
        if std::mem::take(&mut state.edited) {
            self.reflow(state);
            shell.publish((self.edit)(self.control, state.text.clone()));
        }
        shell.publish((self.reveal)(self.control, state.row(), self.geometry.visible() as usize));
        shell.capture_event();
        shell.request_redraw();
    }
    fn draw(
        &self,
        tree: &Tree,
        renderer: &mut R,
        _theme: &Theme,
        _style: &renderer::Style,
        layout: Layout<'_>,
        _cursor: mouse::Cursor,
        _viewport: &Rectangle,
    ) {
        let s = tree.state.downcast_ref::<State>();
        if !s.focused {
            return;
        }
        let b = layout.bounds();
        let selected = s.selection();
        for (i, row) in s.rows.iter().enumerate().skip(self.top).take(self.geometry.visible() as usize) {
            let caret = |at| self.caret_rect(s, b, i, at);
            let mut quad = |rect: Rectangle, color: Color| {
                if let Some(bounds) = b.intersection(&rect) {
                    renderer.fill_quad(renderer::Quad { bounds, ..Default::default() }, color);
                }
            };
            let (start, end) = (selected.start.max(row.start), selected.end.min(row.end));
            if start < end {
                let left = caret(start);
                quad(Rectangle { width: caret(end).x - left.x, ..left }, Color::from_rgba(0.2, 0.5, 1.0, 0.4));
            }
            if i == s.row() {
                quad(caret(s.caret), Color::from_rgb8(255, 248, 32));
            }
        }
    }
}
