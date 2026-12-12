//! ChatCtrl.cfg gives each input its own 100 sent lines and a 256-character limit.
use ee_won_lobby::lanview::WhisperTarget;
use std::collections::VecDeque;

/// Result of parsing a chat input line (a whisper: `/<whisper command> <user> <msg>`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ParsedChat {
    Room(String),
    Whisper { target: String, text: String },
    Reply(String),
    Clear,
}

/// The whisper commands of a `ChatCommandLogic.Whisper` text ("w, whisper, t, tell"): the names, without the `/`.
pub fn whisper_commands(list: &str) -> impl Iterator<Item = &str> {
    // ChatCommandParser uses its built-in short name when no aliases are configured.
    let list = if list.trim_matches(|c: char| c == ',' || c.is_whitespace()).is_empty() { "w" } else { list };
    list.split(',').map(str::trim).filter(|c| !c.is_empty())
}

/// Parse chat using the installed whisper commands and built-in reply aliases.
pub fn parse_chat_input(raw: &str, whisper: &str) -> Option<ParsedChat> {
    parse_chat_commands(raw, whisper, "", "")
}

pub fn whisper_prefix(aliases: &str, name: &str) -> String {
    let command = whisper_commands(aliases).next().unwrap_or_default();
    if name.contains(char::is_whitespace) || name.contains('"') {
        format!("/{command} \"{}\" ", name.replace('"', "\"\""))
    } else {
        format!("/{command} {name} ")
    }
}

pub fn parse_chat_commands(raw: &str, whisper: &str, reply: &str, clear: &str) -> Option<ParsedChat> {
    match parse_draft(raw, whisper, reply, clear)? {
        ParsedChat::Whisper { text, .. } if text.is_empty() => None,
        message => Some(message),
    }
}

// A trailing space completes a recipient even before a message is present.
// That lets the draft retain its identity when the user erases the body.
fn parse_draft(raw: &str, whisper: &str, reply: &str, clear: &str) -> Option<ParsedChat> {
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        return None;
    }
    let Some(command) = raw.trim_start().strip_prefix('/') else { return Some(ParsedChat::Room(trimmed.to_owned())) };
    let (name, rest) = command.split_once(char::is_whitespace).unwrap_or((command, ""));
    if ["r", "reply"]
        .into_iter()
        .chain(reply.split(',').map(str::trim))
        .any(|alias| !alias.is_empty() && alias.eq_ignore_ascii_case(name))
    {
        return Some(ParsedChat::Reply(rest.trim().to_owned()));
    }
    if !whisper_commands(whisper).chain(["w", "whisper", "t", "tell"]).any(|c| c.eq_ignore_ascii_case(name)) {
        if ["clr", "cls", "clear"]
            .into_iter()
            .chain(clear.split(',').map(str::trim))
            .any(|alias| !alias.is_empty() && alias.eq_ignore_ascii_case(name))
        {
            return Some(ParsedChat::Clear);
        }
        return Some(ParsedChat::Room(trimmed.to_owned()));
    }
    // GetToken accepts a quoted player name. Never reinterpret an incomplete
    // whisper as a broadcast or silently shorten its recipient to one word.
    let rest = rest.trim_start();
    let (target, msg) = if let Some(mut rest) = rest.strip_prefix('"') {
        let mut target = String::new();
        loop {
            let (part, tail) = rest.split_once('"')?;
            target.push_str(part);
            if let Some(after_quote) = tail.strip_prefix('"') {
                target.push('"');
                rest = after_quote;
            } else {
                break (target, tail.strip_prefix(char::is_whitespace)?);
            }
        }
    } else {
        let (target, msg) = rest.split_once(char::is_whitespace)?;
        (target.to_owned(), msg)
    };
    let msg = msg.trim();
    if target.trim().is_empty() {
        return None;
    }
    Some(ParsedChat::Whisper { target, text: msg.to_owned() })
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Recall {
    Older,
    Newer,
}

#[derive(Clone, Default)]
struct Line {
    text: String,
    target: Option<WhisperTarget>,
}

#[derive(Default)]
pub struct ChatInput {
    pub value: String,
    target: Option<WhisperTarget>,
    sent: VecDeque<Line>,
    browsing: Option<(usize, Line)>,
}

impl ChatInput {
    pub fn edit(&mut self, value: String) {
        self.value = value.chars().take(256).collect();
        self.browsing = None;
    }

    pub fn prepare_whisper(&mut self, aliases: &str, target: WhisperTarget) {
        self.edit(whisper_prefix(aliases, &target.name));
        self.target = Some(target);
    }

    pub fn submit_whisper(&mut self, peer: &WhisperTarget) -> bool {
        if self.target.as_ref().is_some_and(|prior| prior != peer) {
            return false;
        }
        self.target = Some(peer.clone());
        self.submit();
        true
    }

    /// Bind a draft once the recipient is known. Later roster and chat
    /// updates cannot redirect the draft or a recalled command.
    pub fn edit_message(
        &mut self,
        value: String,
        whisper: &str,
        reply: &str,
        peer: Option<&WhisperTarget>,
        lookup: impl FnOnce(&str) -> Option<WhisperTarget>,
    ) {
        let parse = |line: &str| parse_draft(line, whisper, reply, "");
        match parse(&value) {
            Some(ParsedChat::Reply(_)) => {
                if !matches!(parse(&self.value), Some(ParsedChat::Reply(_))) {
                    self.target = peer.cloned();
                }
            }
            Some(ParsedChat::Whisper { target, .. }) => {
                if self.target.as_ref().is_none_or(|prior| !prior.name.eq_ignore_ascii_case(&target)) {
                    self.target = lookup(&target);
                }
            }
            _ => self.target = None,
        }
        self.edit(value);
    }

    pub fn reply(&mut self, aliases: &str, peer: Option<&WhisperTarget>, text: &str) -> Option<WhisperTarget> {
        let target = self.target.clone().filter(|t| peer == Some(t))?;
        let prefix = whisper_prefix(aliases, &target.name);
        if text.is_empty() {
            self.edit(prefix);
            return None;
        }
        // Recall the explicit recipient, so history cannot follow a different whisper.
        self.edit(format!("{prefix}{text}"));
        self.submit();
        Some(target)
    }

    pub fn submit(&mut self) {
        self.browsing = None;
        if self.sent.len() == 100 {
            self.sent.pop_front();
        }
        let line = self.take_line();
        self.sent.push_back(line);
    }

    fn take_line(&mut self) -> Line {
        Line { text: std::mem::take(&mut self.value), target: self.target.take() }
    }

    pub fn recall(&mut self, direction: Recall) {
        if self.sent.is_empty() {
            return;
        }
        let (index, draft) = match self.browsing.take() {
            Some(state) => state,
            None if direction == Recall::Newer => return,
            None => (self.sent.len(), self.take_line()),
        };
        let next = match direction {
            Recall::Older => index.saturating_sub(1),
            Recall::Newer => index + 1,
        };
        if let Some(line) = self.sent.get(next) {
            self.value.clone_from(&line.text);
            self.target.clone_from(&line.target);
            self.browsing = Some((next, draft));
        } else {
            self.value = draft.text;
            self.target = draft.target;
        }
    }
}

pub fn with_history<'a, M: Clone + 'a, R: ee_iced::UiRenderer + 'a>(
    input: iced_widget::TextInput<'a, M, iced_core::Theme, R>,
    recall: fn(Recall) -> M,
) -> ee_iced::KeyShortcuts<'a, M, R> {
    use iced_core::keyboard::key::Named;
    ee_iced::KeyShortcuts::for_text_input(input)
        .on_key(Named::ArrowUp, recall(Recall::Older))
        .on_key(Named::ArrowDown, recall(Recall::Newer))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn typed_whisper_binds_at_the_delimiter_even_after_erasing_the_body() {
        let mut field = ChatInput::default();
        let original = WhisperTarget { id: ee_won_lobby::lanview::ClientId(7), user_id: 22, name: "Mara".into() };
        let replacement = WhisperTarget { user_id: 33, ..original.clone() };
        field.edit_message("/tell Mara ".into(), "w", "", None, |_| Some(original.clone()));
        assert!(parse_chat_input(&field.value, "w").is_none());
        for value in ["/tell Mara text", "/tell Mara ", "/tell Mara new text"] {
            field.edit_message(value.into(), "w", "", None, |_| Some(replacement.clone()));
        }
        assert!(!field.submit_whisper(&replacement));
        assert!(field.submit_whisper(&original));
    }

    #[test]
    fn recall_stops_at_one_hundred_lines_and_restores_the_unsent_draft() {
        let mut field = ChatInput::default();
        for n in 0..103 {
            field.edit(n.to_string());
            field.submit();
        }
        field.edit("draft".into());
        for _ in 0..110 {
            field.recall(Recall::Older);
        }
        assert_eq!(field.value, "3");
        for _ in 0..99 {
            field.recall(Recall::Newer);
        }
        assert_eq!(field.value, "102");
        field.recall(Recall::Newer);
        assert_eq!(field.value, "draft");
        field.recall(Recall::Older);
        field.edit("edited".into());
        field.recall(Recall::Newer);
        assert_eq!(field.value, "edited");
    }
}
