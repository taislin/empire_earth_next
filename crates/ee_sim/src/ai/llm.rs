//! The AI's language model prompt/request/response queue (`EECPNextLLM.cpp` before the port; Age of AI's `voice/llm.c`;
//! `docs/progress/c2-tokio-plan.md` C2.6): the optional model on the LAN speaks for the AI.
//!
//! This module is pure simulation state: it formats OpenAI-compatible JSON request bodies, tracks per-player answer
//! slots and sequence numbers, and queues completed answers to be drained cleanly at deterministic sim tick boundaries.
//! All network I/O (HTTP/HTTPS via `reqwest` + `rustls`/`ring` on the `ee_net` Tokio runtime) lives in `ee_net::llm`
//! and is plugged in from `ee_game` via [`register_transport`]. `ee_sim` never performs socket I/O or spawns threads.
//!
//! A request answers its own player's slot, so AIs never read each other's lines. The sequence a request returns is
//! the one before it was taken (it starts at 1), so `poll(before)` reads that request's answer or a later one and
//! nothing older; the answer's own sequence is greater, so the next poll skips it.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, OnceLock};

/// A serialized LLM request handed off from `ee_sim` to the registered network transport.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LlmRequest {
    pub player: i32,
    pub seq: u64,
    pub url: String,
    pub api_key: String,
    pub body: Vec<u8>,
    pub timeout_s: u64,
}

/// A completed LLM response delivered back from the network transport into `ee_sim`'s pending queue.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LlmResponse {
    pub player: i32,
    pub seq: u64,
    pub answer: Vec<u8>,
}

/// Completion callback invoked by an [`LlmTransport`] once a dispatched request finishes.
pub type CompleteFn = Box<dyn FnOnce(LlmResponse) + Send + 'static>;

/// Pluggable asynchronous transport hook registered by `ee_game` / `ee_net`.
///
/// Implementations must not block the simulation thread. Returning `true` commits the transport to
/// eventually invoking `on_complete` (on success, HTTP error, timeout, or transport failure). Returning
/// `false` indicates immediate rejection before dispatch (without calling `on_complete`).
pub trait LlmTransport: Send + Sync + 'static {
    fn dispatch(&self, req: LlmRequest, on_complete: CompleteFn) -> bool;
}

impl<F> LlmTransport for F
where
    F: Fn(LlmRequest, CompleteFn) -> bool + Send + Sync + 'static,
{
    fn dispatch(&self, req: LlmRequest, on_complete: CompleteFn) -> bool {
        (self)(req, on_complete)
    }
}

/// One answer slot a player (the player id's low four bits, as the old client's).
fn slot(player: i32) -> usize {
    (if player >= 0 { player as usize } else { 0 }) & 15
}

struct State {
    url: String,
    key: String,
    model: String,
    enabled: bool,
    timeout_s: i32,
    /// configured by the Lua side; controls whether `"reasoning_effort":"none"` is omitted
    think: bool,
    /// maximum tokens in the answer (settings.llm_max_tokens)
    max_tokens: i32,
    /// temperature as a percent (settings.llm_temperature)
    temperature: i32,
    /// extra JSON fields appended to the request (settings.llm_extra)
    extra: String,
    /// completed answers delivered by the transport, waiting to be drained at a sim tick boundary
    pending: Vec<LlmResponse>,
    /// the last finished answer of each player
    answers: [Vec<u8>; 16],
    /// the request it answers
    answer_seq: [u64; 16],
    /// starts at 1: a request's poll sequence is never 0 (0 is "could not start")
    request_seq: u64,
}

impl State {
    fn new() -> State {
        State {
            url: String::new(),
            key: String::new(),
            model: String::new(),
            enabled: false,
            timeout_s: 20,
            think: false,
            max_tokens: 300,
            temperature: 80,
            extra: String::new(),
            pending: Vec::new(),
            answers: std::array::from_fn(|_| Vec::new()),
            answer_seq: [0; 16],
            request_seq: 1,
        }
    }

    /// Drains all pending responses in deterministic `(seq, player)` order into per-player slots.
    fn drain_pending(&mut self) -> usize {
        if self.pending.is_empty() {
            return 0;
        }
        let mut drained = std::mem::take(&mut self.pending);
        drained.sort_by_key(|r| (r.seq, r.player));
        let count = drained.len();
        for resp in drained {
            let p = slot(resp.player);
            if resp.seq >= self.answer_seq[p] {
                self.answers[p] = resp.answer;
                self.answer_seq[p] = resp.seq;
            }
        }
        count
    }
}

fn state() -> &'static Mutex<State> {
    static STATE: OnceLock<Mutex<State>> = OnceLock::new();
    STATE.get_or_init(|| Mutex::new(State::new()))
}

fn transport_slot() -> &'static Mutex<Option<Arc<dyn LlmTransport>>> {
    static TRANSPORT: OnceLock<Mutex<Option<Arc<dyn LlmTransport>>>> = OnceLock::new();
    TRANSPORT.get_or_init(|| Mutex::new(None))
}

/// One request at a time in the process (the transport's flag; the state's lock is never held across dispatch).
static BUSY: AtomicBool = AtomicBool::new(false);

/// Registers the network transport hook that executes LLM HTTP requests off the simulation thread.
pub fn register_transport(transport: Arc<dyn LlmTransport>) {
    if let Ok(mut slot) = transport_slot().lock() {
        *slot = Some(transport);
    }
}

/// Unregisters the current network transport hook (used in tests or shutdown).
pub fn clear_transport() {
    if let Ok(mut slot) = transport_slot().lock() {
        *slot = None;
    }
}

/// Enqueues a completed response from the transport into the pending queue and releases the busy flag.
///
/// The response becomes visible to Lua once [`drain_responses`] runs (at the sim tick boundary or on [`poll`]/[`seq`]).
pub fn deliver_response(resp: LlmResponse) {
    if let Ok(mut s) = state().lock() {
        s.pending.push(resp);
    }
    BUSY.store(false, Ordering::SeqCst);
}

/// Drains all completed transport responses in deterministic `(seq, player)` order into the per-player answer slots.
///
/// Returns the number of responses applied.
pub fn drain_responses() -> usize {
    state().lock().map_or(0, |mut s| s.drain_pending())
}

/// `EECPNextLLMConfigure`: the transport's settings (the Lua side calls it from its settings).
// (the C++ call's argument list, one setting per argument)
#[allow(clippy::too_many_arguments)]
pub fn configure(
    url: &str,
    key: &str,
    model: &str,
    enabled: bool,
    timeout_s: i32,
    think: bool,
    max_tokens: i32,
    temperature: i32,
    extra: &str,
) {
    let Ok(mut s) = state().lock() else { return };
    s.url.clear();
    s.url.push_str(url);
    s.key.clear();
    s.key.push_str(key);
    s.model.clear();
    s.model.push_str(model);
    s.enabled = enabled;
    s.timeout_s = if timeout_s > 0 && timeout_s < 300 { timeout_s } else { 20 };
    s.think = think;
    s.max_tokens = if max_tokens > 0 && max_tokens <= 4096 { max_tokens } else { 300 };
    s.temperature = if (0..=200).contains(&temperature) { temperature } else { 80 };
    s.extra.clear();
    s.extra.push_str(extra);
}

/// `EECPNextLLMRequest`: start one request for `player` (0: disabled, no URL, no registered transport, or busy).
/// The result is the sequence to poll with; the answer's own sequence is greater.
pub fn request(player: i32, system: Option<&[u8]>, prompt: &[u8]) -> u64 {
    let transport = match transport_slot().lock().ok().and_then(|t| t.clone()) {
        Some(t) => t,
        None => return 0,
    };
    let (url, key, model, enabled, timeout_s, max_tokens, temperature, extra, think) = {
        let Ok(s) = state().lock() else { return 0 };
        (
            s.url.clone(),
            s.key.clone(),
            s.model.clone(),
            s.enabled,
            s.timeout_s,
            s.max_tokens,
            s.temperature,
            s.extra.clone(),
            s.think,
        )
    };
    if !enabled || url.is_empty() || BUSY.swap(true, Ordering::SeqCst) {
        return 0;
    }
    let body = build_body(system, prompt, &model, max_tokens, temperature, &extra, think);
    let before = {
        let Ok(mut s) = state().lock() else {
            BUSY.store(false, Ordering::SeqCst);
            return 0;
        };
        let before = s.request_seq;
        s.request_seq = s.request_seq.wrapping_add(1);
        before
    };
    let seq = before.wrapping_add(1);
    let req = LlmRequest { player, seq, url, api_key: key, body, timeout_s: timeout_s.clamp(1, 300) as u64 };
    if !transport.dispatch(req, Box::new(deliver_response)) {
        BUSY.store(false, Ordering::SeqCst);
        return 0;
    }
    before
}

/// `EECPNextLLMPoll`: the player's answer to a request after `since` (0: the latest): the answer and its sequence, or
/// `None`. Drains any pending transport responses before reading.
pub fn poll(player: i32, since: u64) -> Option<(Vec<u8>, u64)> {
    let mut s = state().lock().ok()?;
    s.drain_pending();
    let p = slot(player);
    let seq = s.answer_seq[p];
    if s.answers[p].is_empty() || seq <= since {
        return None;
    }
    Some((s.answers[p].clone(), seq))
}

/// `EECPNextLLMSeq`: the player's last answered request (0: none yet). Drains any pending transport responses first.
pub fn seq(player: i32) -> u64 {
    state().lock().map_or(0, |mut s| {
        s.drain_pending();
        s.answer_seq[slot(player)]
    })
}

/// The OpenAI chat request's body, as the old client built it.
fn build_body(
    system: Option<&[u8]>,
    prompt: &[u8],
    model: &str,
    max_tokens: i32,
    temperature: i32,
    extra: &str,
    think: bool,
) -> Vec<u8> {
    let mut body = Vec::with_capacity(prompt.len() + 128);
    body.extend_from_slice(b"{\"messages\":[");
    if let Some(system) = system.filter(|s| !s.is_empty()) {
        body.extend_from_slice(b"{\"role\":\"system\",\"content\":\"");
        json_escape(&mut body, system);
        body.extend_from_slice(b"\"},");
    }
    body.extend_from_slice(b"{\"role\":\"user\",\"content\":\"");
    json_escape(&mut body, prompt);
    body.extend_from_slice(b"\"}],\"max_tokens\":");
    body.extend_from_slice(max_tokens.to_string().as_bytes());
    body.extend_from_slice(b",\"temperature\":");
    body.extend_from_slice(format!("{:.2}", temperature as f64 / 100.0).as_bytes());
    if !model.is_empty() {
        body.extend_from_slice(b",\"model\":\"");
        json_escape(&mut body, model.as_bytes());
        body.push(b'"');
    }
    if !think {
        body.extend_from_slice(b",\"reasoning_effort\":\"none\"");
    }
    let extra = extra.trim();
    if !extra.is_empty() {
        if !extra.starts_with(',') {
            body.push(b',');
        }
        body.extend_from_slice(extra.as_bytes());
    }
    body.push(b'}');
    body
}

/// A JSON string's body (no surrounding quotes), escaped.
fn json_escape(out: &mut Vec<u8>, text: &[u8]) {
    for &c in text {
        match c {
            b'"' => out.extend_from_slice(b"\\\""),
            b'\\' => out.extend_from_slice(b"\\\\"),
            b'\n' => out.extend_from_slice(b"\\n"),
            b'\r' => out.extend_from_slice(b"\\r"),
            b'\t' => out.extend_from_slice(b"\\t"),
            c if c < 0x20 => out.extend_from_slice(format!("\\u{c:04x}").as_bytes()),
            c => out.push(c),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn test_lock() -> std::sync::MutexGuard<'static, ()> {
        static TEST_LOCK: OnceLock<Mutex<()>> = OnceLock::new();
        TEST_LOCK.get_or_init(|| Mutex::new(())).lock().unwrap_or_else(|e| e.into_inner())
    }

    fn reset_state() {
        clear_transport();
        BUSY.store(false, Ordering::SeqCst);
        if let Ok(mut s) = state().lock() {
            *s = State::new();
        }
    }

    #[test]
    fn build_body_uses_settings() {
        let body = build_body(None, b"hello", "m", 123, 75, "", false);
        let text = String::from_utf8_lossy(&body);
        assert!(text.contains("\"max_tokens\":123"));
        assert!(text.contains("\"temperature\":0.75"));
        assert!(text.contains("\"model\":\"m\""));
    }

    #[test]
    fn build_body_sends_no_think_only_when_asked() {
        let off = build_body(None, b"hello", "", 10, 80, "", false);
        assert!(String::from_utf8_lossy(&off).contains("\"reasoning_effort\":\"none\""));
        let on = build_body(None, b"hello", "", 10, 80, "", true);
        assert!(!String::from_utf8_lossy(&on).contains("reasoning_effort"));
    }

    #[test]
    fn build_body_appends_extra() {
        let body = build_body(None, b"hello", "", 10, 80, "\"stream\":true", false);
        let text = String::from_utf8_lossy(&body);
        assert!(text.contains(",\"stream\":true}"));
    }

    #[test]
    fn request_without_registered_transport_returns_zero() {
        let _guard = test_lock();
        reset_state();
        configure("http://localhost:1234/v1/chat/completions", "", "m", true, 10, false, 100, 80, "");
        assert_eq!(request(1, None, b"hello"), 0);
        assert!(!BUSY.load(Ordering::SeqCst));
    }

    #[test]
    fn pluggable_transport_dispatches_and_drains_deterministically() {
        let _guard = test_lock();
        reset_state();
        configure("http://localhost:1234/v1/chat/completions", "k", "m", true, 15, false, 100, 80, "");

        let captured: Arc<Mutex<Option<(LlmRequest, CompleteFn)>>> = Arc::new(Mutex::new(None));
        let cap_clone = Arc::clone(&captured);
        register_transport(Arc::new(move |req: LlmRequest, done: CompleteFn| {
            *cap_clone.lock().unwrap() = Some((req, done));
            true
        }));

        let before = request(2, Some(b"sys"), b"prompt");
        assert_eq!(before, 1);
        // Second request while busy must be rejected.
        assert_eq!(request(2, None, b"prompt2"), 0);
        assert_eq!(poll(2, before), None);

        let (req, done) = captured.lock().unwrap().take().expect("request dispatched");
        assert_eq!(req.player, 2);
        assert_eq!(req.seq, 2);
        assert_eq!(req.url, "http://localhost:1234/v1/chat/completions");
        assert_eq!(req.api_key, "k");
        assert_eq!(req.timeout_s, 15);

        done(LlmResponse { player: req.player, seq: req.seq, answer: b"March east!".to_vec() });
        assert!(!BUSY.load(Ordering::SeqCst));
        assert_eq!(drain_responses(), 1);
        assert_eq!(poll(2, before), Some((b"March east!".to_vec(), 2)));
        assert_eq!(poll(2, 2), None);
        assert_eq!(seq(2), 2);
        // Different player's slot is unaffected.
        assert_eq!(poll(3, 0), None);

        reset_state();
    }

    #[test]
    fn drain_responses_applies_highest_seq_deterministically() {
        let _guard = test_lock();
        reset_state();
        deliver_response(LlmResponse { player: 1, seq: 5, answer: b"newer".to_vec() });
        deliver_response(LlmResponse { player: 1, seq: 3, answer: b"older".to_vec() });
        assert_eq!(drain_responses(), 2);
        assert_eq!(poll(1, 0), Some((b"newer".to_vec(), 5)));
        reset_state();
    }
}
