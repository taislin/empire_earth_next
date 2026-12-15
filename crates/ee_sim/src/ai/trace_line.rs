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
use crate::world::view::PlayerView;

/// The owning world shares the trace session with registered players and Lua hosts.
/// A new game clears statistics while keeping the binding logger and switches.
#[derive(Debug, Default)]
pub(crate) struct Traces {
    manager: Mutex<Option<&'static str>>,
    pub(super) bindings: super::binding_trace::Bindings,
    pub(super) flags: super::personality::TraceFlags,
    #[cfg(not(test))]
    pub(super) stats: Mutex<super::next_game::trace::Stats>,
}

impl Traces {
    fn enter(&self, name: &'static str) -> &'static str {
        self.manager.lock().unwrap_or_else(|e| e.into_inner()).replace(name).unwrap_or("-")
    }

    fn manager(&self) -> &'static str {
        self.manager.lock().unwrap_or_else(|e| e.into_inner()).unwrap_or("-")
    }
}

/// Set the current manager for a nested call. Restore the returned value
/// when the call finishes.
#[cfg(not(test))]
pub(crate) fn scope(session: &super::Session, name: &'static str) -> &'static str {
    session.traces.enter(name)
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

/// Error diagnostics also need the player and timestamp when tracing is off.
/// Sample them alongside the trace resources, then release the token before I/O.
#[cfg(not(test))]
pub(super) struct TraceSample {
    pub time: u32,
    pub id: u32,
    output: Option<TraceOutput>,
}

#[cfg(not(test))]
struct TraceOutput {
    caps: [i32; 5],
    current: &'static str,
    log: std::sync::Arc<crate::world::game_log::GameLog>,
}

#[cfg(not(test))]
impl TraceSample {
    pub(super) fn capture(player: CpHandle) -> Self {
        player.read_world(|t| {
            let input = super::units_bind::BindingWorld::new(t, player);
            Self::from_player(input.time() as u32, input.player_view())
        })
    }

    pub(super) fn from_player(time: u32, player: Option<PlayerView<'_>>) -> Self {
        let id = player.map_or(0, |p| p.id());
        let output = player.and_then(|p| {
            let session = p.player().ai_session();
            if !super::personality::trace_on(session) {
                return None;
            }
            let all = p.player().saved.mResourceCaps;
            let caps = [all[2], all[3], all[4], all[5], all[6]];
            Some(TraceOutput { caps, current: session.traces.manager(), log: session.shared.log.clone() })
        });
        Self { time, id, output }
    }

    pub(super) fn write(self, manager: Option<&str>, event: &[u8], text: &[u8]) -> bool {
        let Some(TraceOutput { caps, current, log }) = self.output else { return false };
        let mut l = line(self.time, self.id, manager.unwrap_or(current).as_bytes(), event, text, caps);
        // the C++'s "%s" of the line stops at a NUL (the callers' texts have none)
        if let Some(end) = l.iter().position(|&c| c == 0) {
            l.truncate(end);
        }
        let c = std::ffi::CString::new(l).unwrap_or_default();
        super::next_game::debug_out(&c);
        log.line(c.to_bytes());
        true
    }
}

/// `EECPTraceOut(player, event, "%s", text)`: the line of the computer player `player` (its `EEPlayer*`).
#[cfg(not(test))]
pub(crate) fn trace_out(player: CpHandle, manager: Option<&str>, event: &[u8], text: &[u8]) -> bool {
    TraceSample::capture(player).write(manager, event, text)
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
    fn sessions_do_not_share_nested_manager_scopes() {
        let a = Traces::default();
        let b = Traces::default();
        assert_eq!(a.enter("next"), "-");
        let outer = a.enter("army");
        assert_eq!(a.manager(), "army");
        assert_eq!(b.manager(), "-");
        assert_eq!(a.enter(outer), "army");
        assert_eq!(a.manager(), "next");
    }

    #[test]
    fn a_scope_puts_the_manager_back() {
        let traces = Traces::default();
        let saved = traces.enter("econ");
        assert_eq!(traces.manager(), "econ");
        traces.enter(saved);
        assert_eq!(traces.manager(), "-");
    }
}
