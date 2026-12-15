//! Timed gameplay chat. The main form decides which rows scroll and whether another
//! line is needed. Each physical row owns its text, sender colour and expiry.
use crate::iced_ui::hud::{CTL_CHAT_LINE_COUNT, CTL_CHAT_LINE_FIRST};
use crate::screens::main_form::*;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Line {
    pub name: String,
    pub text: String,
    pub color: [f32; 3],
    pub expires: u64,
}

impl Line {
    fn rest(&mut self, cut: usize) {
        // Skip the line break immediately following a soft wrap, but preserve an
        // explicit blank line when the cut already consumed a newline.
        let skip = !self.text[..cut].ends_with('\n') && self.text[cut..].starts_with('\n');
        self.text.drain(..cut + usize::from(skip));
        self.name.clear();
    }
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Chat {
    pub(crate) lines: [Line; CTL_CHAT_LINE_COUNT],
    pub(crate) offset: i32,
}

pub(crate) fn slot(control: u32) -> Option<usize> {
    let index = control.checked_sub(CTL_CHAT_LINE_FIRST)? as usize;
    (index < CTL_CHAT_LINE_COUNT).then_some(index)
}

struct Display<'a> {
    chat: &'a mut Chat,
    line: Line,
    now: u64,
    width: f32,
    measure: &'a dyn Fn(&str, bool) -> f32,
}

impl Display<'_> {
    // UIGetStringCutOffIndex counts whole characters, respects a line break and
    // wraps back to the last space. Always consume at least one character.
    fn cut(&self) -> usize {
        let mut width = (self.width - (self.measure)(&self.line.name, true)).max(0.0);
        let mut space = None;
        for (index, ch) in self.line.text.char_indices() {
            if ch == '\n' {
                return index + 1;
            }
            if ch.is_whitespace() {
                space = Some(index + ch.len_utf8());
            }
            width -= match ch {
                '\r' => 0.0,
                '\t' => (self.measure)("    ", false),
                _ => (self.measure)(ch.encode_utf8(&mut [0; 4]), false),
            };
            if width < 0.0 {
                return space.unwrap_or(if index == 0 { ch.len_utf8() } else { index });
            }
        }
        self.line.text.len()
    }
}

impl FormHost for Display<'_> {
    fn op(&mut self, op: u32, a: i64, _: i64, _: &mut EeScreensMainFormIo) -> i64 {
        let index = || slot(a as u32).expect("a chat control");
        match op {
            EE_SCREENS_MF_OP_MODE => i64::from(self.chat.lines[index()].expires > self.now),
            EE_SCREENS_MF_OP_CHAT_COPY => {
                let i = index();
                self.chat.lines[i] = self.chat.lines[i + 1].clone();
                0
            }
            EE_SCREENS_MF_OP_CHAT_DISPLAY => {
                let cut = self.cut();
                self.chat.lines[index()] = Line {
                    name: self.line.name.clone(),
                    text: self.line.text[..cut].trim_end_matches(['\r', '\n']).into(),
                    color: self.line.color,
                    expires: self.line.expires,
                };
                cut as i64
            }
            // Cut, length and rest all use the same UTF-8 byte offsets.
            EE_SCREENS_MF_OP_CHAT_LENGTH => self.line.text.len() as i64,
            EE_SCREENS_MF_OP_CHAT_REST => {
                self.line.rest(a as usize);
                0
            }
            _ => unreachable!(),
        }
    }
    fn set_text(&mut self, _: &[u8]) {
        unreachable!()
    }
    fn text(&mut self) -> Vec<u8> {
        unreachable!()
    }
    fn preview_wall(&mut self, _: &[[i32; 2]]) {
        unreachable!()
    }
}

#[cfg(not(test))]
pub(crate) fn post(name: String, text: String, color: [f32; 3], duration_ms: u32) {
    use crate::iced_ui::{mailbox::mailbox, toolkit_text::FontCache};
    let now = ee_base::plat_core::time::PlatTimeMilliseconds64();
    let line = Line { name, text, color, expires: now.saturating_add(duration_ms.max(1) as u64) };
    let w = crate::screens::obj_direct::window_size(false) as f32;
    let h = crate::screens::obj_direct::window_size(true) as f32;
    let def = mailbox(|m| {
        m.hud_db.as_ref().and_then(|db| db.controls.iter().find(|d| d.index == CTL_CHAT_LINE_FIRST)).cloned()
    });
    let fonts = FontCache::default();
    let mut width = w * 0.925;
    let mut font = None;
    let mut bold = None;
    if let Some(def) = def {
        let [left, top, right, bottom] = def.layout_pixels((w - 1.0, h - 1.0));
        width = right - left;
        let rect = iced_core::Rectangle { x: left, y: top, width: width + 2.0, height: bottom - top + 2.0 };
        if let Some(spec) = def.font {
            font = fonts.control(spec, rect, def.border_width, h, 1200.0);
            bold = fonts.control(
                crate::iced_ui::toolkit_text::ControlFont { bold: true, ..spec },
                rect,
                def.border_width,
                h,
                1200.0,
            );
        }
    }
    let measure = |s: &str, sender: bool| {
        let face = if sender { &bold } else { &font };
        face.as_ref().map_or_else(|| s.chars().count() as f32 * h / 100.0, |font| font.measure(s) as f32)
    };
    mailbox(|m| display_chat_line(&mut Display { chat: &mut m.hud.chat, line, now, width, measure: &measure }));
}

#[cfg(test)]
mod tests {
    use super::*;
    fn post(chat: &mut Chat, text: &str, now: u64) {
        let line = Line { name: "A".into(), text: text.into(), color: [1.0, 0.0, 0.0], expires: now + 5 };
        display_chat_line(&mut Display { chat, line, now, width: 6.0, measure: &|s, _| s.chars().count() as f32 });
    }
    #[test]
    fn the_chat_rest_skips_one_line_break_and_empties_the_name() {
        let mut line = Line { name: "Somebody".into(), text: "abc\ndef".into(), ..Default::default() };
        line.rest(3);
        assert_eq!(line.text, "def");
        assert!(line.name.is_empty());
        line.rest(1);
        assert_eq!(line.text, "ef");
    }

    #[test]
    fn name_only_on_first_line_and_utf8_wraps_at_spaces_and_newlines() {
        let mut chat = Chat::default();
        post(&mut chat, "un élé\n猫", 1);
        assert_eq!(chat.lines[0].name, "A");
        assert_eq!(chat.lines[0].text, "un ");
        assert_eq!(chat.lines[1].text, "élé");
        assert_eq!(chat.lines[2].text, "猫");
        assert_eq!(chat.lines[2].name, "");
        assert_eq!(chat.lines[2].color, [1.0, 0.0, 0.0]);
    }
    #[test]
    fn seven_rows_scroll_and_expire_without_resetting_their_deadlines() {
        let mut chat = Chat::default();
        for i in 0..8 {
            post(&mut chat, &i.to_string(), 1);
        }
        assert_eq!(chat.lines[0].text, "1");
        assert_eq!(chat.lines[6].text, "7");
        post(&mut chat, "next", 6);
        assert_eq!(chat.lines[0].text, "next");
        assert_eq!(chat.lines[6].expires, 6);
    }
}
