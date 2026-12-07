//! The AI's chat inbox (`EECPNextLLM.cpp`'s chat lines before the port): every in-game chat line, for the Lua side
//! to read (`ai.chat`), and the engine's own lines (`ai.say`) in it too. The inbox is process-wide (one game at a
//! time) and keeps the last 32 lines; a line is the sender's player id and its text as the game's codepage handed it
//! over. Portable: no Windows calls, so a simulation records the lines too.

use std::collections::VecDeque;
use std::sync::{Mutex, OnceLock};

/// The lines the inbox keeps: the oldest falls out first.
const CAP: usize = 32;

/// A chat line: the sender's player id, the text (the game's codepage).
type Line = (i32, Vec<u8>);

fn inbox() -> &'static Mutex<VecDeque<Line>> {
    static INBOX: OnceLock<Mutex<VecDeque<Line>>> = OnceLock::new();
    INBOX.get_or_init(|| Mutex::new(VecDeque::new()))
}

/// `EECPNextChatPush`: a chat line into the inbox; an empty text is dropped, and the oldest line when full.
pub fn push(player: i32, text: &[u8]) {
    if text.is_empty() {
        return;
    }
    let Ok(mut lines) = inbox().lock() else { return };
    while lines.len() >= CAP {
        lines.pop_front();
    }
    lines.push_back((player, text.to_vec()));
}

/// `EECPNextChatPoll`: the oldest line, removed (`None`: none).
pub fn poll() -> Option<Line> {
    inbox().lock().ok()?.pop_front()
}
