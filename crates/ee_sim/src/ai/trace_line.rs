//! The computer players' decision trace line (was EECPTrace.cpp's EECPTraceOut and its `gCPTraceManager`, the AI
//! Thread cluster's round 8):
//!
//! `EE-AI <game ms> p<player> <manager> <event> <text> | f=<food> w=<wood> s=<stone> g=<gold> i=<iron>`
//!
//! to the debug output and, when a game log is open, the log. The manager is the one running now (a scope sets it
//! for one manager's call and puts the previous one back); the resources are the player's `mResourceCaps`. The
//! C++'s buffers are kept: the text is cut at 639 bytes, the line at 799.

#![allow(clippy::unnecessary_cast)] // c_long is i32 on Windows, i64 on LP64

use std::sync::Mutex;

#[cfg(not(test))]
use crate::ai::CpHandle;
#[cfg(not(test))]
use crate::world::view::WorldView;

/// The manager running now (`gCPTraceManager`; "-" outside every scope).
static MANAGER: Mutex<&'static str> = Mutex::new("-");

/// Sets the manager running now -> the previous one (for [`scope_end`]).
pub fn scope(name: &'static str) -> &'static str {
    let mut g = MANAGER.lock().unwrap_or_else(|e| e.into_inner());
    std::mem::replace(&mut *g, name)
}

/// Puts back the manager [`scope`] returned.
pub fn scope_end(saved: &'static str) {
    *MANAGER.lock().unwrap_or_else(|e| e.into_inner()) = saved;
}

fn manager() -> &'static str {
    *MANAGER.lock().unwrap_or_else(|e| e.into_inner())
}

/// The line (the C++'s `vsnprintf` into 640 bytes, then `snprintf` into 800).
pub fn line(time: u32, player: u32, manager: &[u8], event: &[u8], text: &[u8], caps: [i32; 5]) -> Vec<u8> {
    let text = &text[..text.len().min(639)];
    let mut l = format!("EE-AI {time} p{player} ").into_bytes();
    for part in [manager, b" ", event, b" ", text] {
        l.extend_from_slice(part);
    }
    l.extend_from_slice(
        format!(" | f={} w={} s={} g={} i={}\n", caps[0], caps[1], caps[2], caps[3], caps[4]).as_bytes(),
    );
    l.truncate(799);
    l
}

/// `EECPTraceOut(player, event, "%s", text)`: the line of the computer player `player` (its `EEPlayer*`).
#[cfg(not(test))]
pub(crate) fn trace_out(player: CpHandle, event: &[u8], text: &[u8]) {
    let Some((time, id, caps)) = crate::ai::ai_world_read(|t| {
        let time = WorldView::global(t).map_or(0, |w| w.game_time()) as u32;
        crate::ai::player_view(t, player).map(|p| {
            let all: [i32; 7] = p.player().saved.mResourceCaps;
            let caps = [all[2] as i32, all[3] as i32, all[4] as i32, all[5] as i32, all[6] as i32];
            (time, p.id(), caps)
        })
    }) else {
        return;
    };
    let mut l = line(time, id, manager().as_bytes(), event, text, caps);
    // the C++'s "%s" of the line stops at a NUL (the callers' texts have none)
    if let Some(end) = l.iter().position(|&c| c == 0) {
        l.truncate(end);
    }
    let c = std::ffi::CString::new(l).unwrap_or_default();
    #[cfg(not(test))]
    super::next_game::debug_and_log(player, &c);
    #[cfg(test)]
    let _ = c;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_line_is_the_cpp_format() {
        let l = line(4000, 2, b"next", b"start", b"a=1", [10, 20, 0, -5, 7]);
        assert_eq!(l, b"EE-AI 4000 p2 next start a=1 | f=10 w=20 s=0 g=-5 i=7\n".to_vec());
    }

    #[test]
    fn the_text_and_the_line_keep_the_cpp_buffers() {
        let text = vec![b'x'; 700];
        let l = line(1, 1, b"-", b"e", &text, [0; 5]);
        assert_eq!(l, line(1, 1, b"-", b"e", &text[..639], [0; 5]));
        assert_eq!(l.len(), 15 + 639 + 23);
        let long = line(1, 1, &[b'm'; 300], b"e", &text, [0; 5]);
        assert_eq!(long.len(), 799);
    }

    #[test]
    fn a_scope_puts_the_manager_back() {
        let saved = scope("econ");
        assert_eq!(manager(), "econ");
        scope_end(saved);
        assert_eq!(manager(), "-");
    }
}
