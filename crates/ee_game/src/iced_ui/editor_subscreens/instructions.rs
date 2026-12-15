//! Local viewports for the three scenario text fields. The host always stores the complete text.
use super::*;
use crate::iced_ui::editor_multiline::Input;
use ee_base::plat_ui::{
    rect::{UiPoint, UiRect},
    text_box::{self, BarInput, TextBoxGeometry},
};

pub(super) const TOPS: [f32; 3] = [80.0, 220.0, 360.0];

impl InstructionsFullSnapshot {
    pub(super) fn fields(&self) -> [&str; 3] {
        [&self.instructions_text, &self.hints_text, &self.history_text]
    }
}

/// Only overflowing fields need a window and scroll bar.
pub(super) struct Window {
    geometry: TextBoxGeometry,
    lines: usize,
    pub(super) text: String,
    pub(super) scroll: scroll::ListScroll,
    pub(super) bar: UiRect,
}

impl EditorSubscreensScreen {
    fn instruction_geometry(
        &self,
        index: usize,
    ) -> Option<(TextBoxGeometry, std::rc::Rc<crate::iced_ui::toolkit_text::ToolkitFont>)> {
        let y = TOPS[index];
        let bounds = Rectangle { x: 20.0, y, width: 965.0, height: 120.0 };
        let design = theme::DESIGN.height;
        let font = self.fonts.control(ControlFont::global(FONT_U531938), bounds, 2.0, design, design)?;
        let geometry = TextBoxGeometry {
            rect: UiRect::new(20.0, y, 1004.0, y + 120.0),
            border: 2,
            font_height: font.line_height(),
        };
        Some((geometry, font))
    }

    pub(super) fn instruction_input<'a, R: UiRenderer + 'static>(
        &self,
        index: usize,
        value: &'a str,
        shown: Element<'a, Message, R>,
    ) -> Element<'a, Message, R> {
        let control = INSTR_TEXT_BOXES[index];
        let Some((geometry, font)) = self.instruction_geometry(index) else {
            return edit_box(shown, control, value, 11.5, 120.0, true);
        };
        let top = self.instruction_windows[index].as_ref().map_or(0, |window| window.scroll.top);
        let input = Element::new(Input {
            control,
            value,
            geometry,
            font,
            top,
            size: Size::new(965.0, 120.0),
            edit: |control, text| Message::EditCell { control, text },
            reveal: |control, row, _| Message::RevealInstruction { control, row },
            lookup: Some(Message::SubmitText),
        });
        Stack::with_children(vec![shown, input]).width(Length::Fill).height(Length::Fill).into()
    }

    pub(super) fn reveal_instruction(&mut self, control: u32, row: usize) {
        let Some(index) = INSTR_TEXT_BOXES.iter().position(|&id| id == control) else { return };
        let Some(window) = &self.instruction_windows[index] else { return };
        let scroll = window.scroll;
        if !scroll.window(window.lines).contains(&row) {
            let top = if row < scroll.top { row } else { (row + 1).saturating_sub(scroll.shown) };
            self.instruction_windows[index] = self.instruction_window(index, top as u32);
        }
    }

    pub(super) fn instruction_window(&self, index: usize, top: u32) -> Option<Window> {
        let value = self.snapshot.instr_full.fields()[index];
        if value.is_empty() {
            return None;
        }
        let (geometry, font) = self.instruction_geometry(index)?;
        let view =
            text_box::view(&geometry, value.as_bytes(), top, &mut |s| font.measure(&String::from_utf8_lossy(s)) as f32);
        let bar = view.bar?;
        let thumb = bar.thumb;
        let scroll = scroll::ListScroll {
            top: view.top as usize,
            shown: view.visible as usize,
            thumb: Some([thumb.left, thumb.top, thumb.right, thumb.bottom].map(|v| v.round() as i32)),
            track_top: Some(bar.track.top.round() as i32),
        };
        let visible = &view.lines[scroll.window(view.lines.len())];
        let text = String::from_utf8_lossy(&visible.join(&b'\n')).into_owned();
        Some(Window { geometry, lines: view.lines.len(), text, scroll, bar: bar.rect })
    }

    pub(super) fn scroll_instruction(&mut self, call: scroll::ListScrollCall) {
        use scroll::ListScrollCall::*;
        let (control, input) = match call {
            Step { control, by } | Wheel { control, by } => (control, BarInput::Step(by)),
            Drag { control, x, y } => (control, BarInput::DragTo(UiPoint { x: x as f32, y: y as f32 })),
            Release { control, x, y } => (control, BarInput::ReleaseAt(UiPoint { x: x as f32, y: y as f32 })),
        };
        let Some(index) = INSTR_TEXT_BOXES.iter().position(|&id| id == control) else { return };
        let Some(window) = &self.instruction_windows[index] else { return };
        let top = text_box::scroll(&window.geometry, window.lines, window.scroll.top as u32, input);
        self.instruction_windows[index] = self.instruction_window(index, top);
    }
}
