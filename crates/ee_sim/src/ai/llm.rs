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

use std::sync::{Arc, Mutex};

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
    generation: u64,
    busy: bool,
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
            generation: 0,
            busy: false,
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

pub(super) struct Client {
    state: Mutex<State>,
    transport: Mutex<Option<Arc<dyn LlmTransport>>>,
}

impl std::fmt::Debug for Client {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        // Do not expose credentials or prompts in World diagnostics.
        f.debug_struct("Client").finish_non_exhaustive()
    }
}

impl Default for Client {
    fn default() -> Self {
        Self { state: Mutex::new(State::new()), transport: Mutex::new(None) }
    }
}

impl Client {
    pub(super) fn clear(&self) {
        let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        let generation = state.generation.wrapping_add(1);
        *state = State { generation, ..State::new() };
    }

    fn complete(&self, generation: u64, response: Option<LlmResponse>) {
        let mut state = self.state.lock().unwrap_or_else(|e| e.into_inner());
        if state.generation == generation {
            if let Some(response) = response {
                state.pending.push(response);
            }
            state.busy = false;
        }
    }
}

/// Retain the transport across map changes. Drop replaced hooks after unlocking.
pub fn register_transport(session: &super::Session, transport: Arc<dyn LlmTransport>) {
    let old = session.llm.transport.lock().unwrap_or_else(|e| e.into_inner()).replace(transport);
    drop(old);
}

pub fn clear_transport(session: &super::Session) {
    let old = session.llm.transport.lock().unwrap_or_else(|e| e.into_inner()).take();
    drop(old);
}

pub fn drain_responses(session: &super::Session) -> usize {
    session.llm.state.lock().map_or(0, |mut s| s.drain_pending())
}

/// `EECPNextLLMConfigure`: the transport's settings (the Lua side calls it from its settings).
// (the C++ call's argument list, one setting per argument)
#[allow(clippy::too_many_arguments)]
pub fn configure(
    session: &super::Session,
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
    let Ok(mut s) = session.llm.state.lock() else { return };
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
pub fn request(session: &Arc<super::Session>, player: i32, system: Option<&[u8]>, prompt: &[u8]) -> u64 {
    let Some(transport) = session.llm.transport.lock().ok().and_then(|t| t.clone()) else { return 0 };
    let (generation, before, req) = {
        let Ok(mut state) = session.llm.state.lock() else { return 0 };
        if !state.enabled || state.url.is_empty() || state.busy {
            return 0;
        }
        let body =
            build_body(system, prompt, &state.model, state.max_tokens, state.temperature, &state.extra, state.think);
        let before = state.request_seq;
        state.request_seq = before.wrapping_add(1);
        state.busy = true;
        let req = LlmRequest {
            player,
            seq: state.request_seq,
            url: state.url.clone(),
            api_key: state.key.clone(),
            body,
            timeout_s: state.timeout_s as u64,
        };
        (state.generation, before, req)
    };
    // Dispatch may complete inline or from another thread. Never hold a world
    // or client lock across that call, or resolve a different session there.
    let origin = Arc::downgrade(session);
    let done = Box::new(move |reply| {
        if let Some(session) = origin.upgrade() {
            session.llm.complete(generation, Some(reply));
        }
    });
    if !transport.dispatch(req, done) {
        session.llm.complete(generation, None);
        return 0;
    }
    before
}

/// `EECPNextLLMPoll`: the player's answer to a request after `since` (0: the latest): the answer and its sequence, or
/// `None`. Drains any pending transport responses before reading.
pub fn poll(session: &super::Session, player: i32, since: u64) -> Option<(Vec<u8>, u64)> {
    let mut s = session.llm.state.lock().ok()?;
    s.drain_pending();
    let p = slot(player);
    let seq = s.answer_seq[p];
    if s.answers[p].is_empty() || seq <= since {
        return None;
    }
    Some((s.answers[p].clone(), seq))
}

/// `EECPNextLLMSeq`: the player's last answered request (0: none yet). Drains any pending transport responses first.
pub fn seq(session: &super::Session, player: i32) -> u64 {
    session.llm.state.lock().map_or(0, |mut s| {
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

    fn deliver_response(session: &crate::ai::Session, response: LlmResponse) {
        let generation = session.llm.state.lock().unwrap().generation;
        session.llm.complete(generation, Some(response));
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
        let session = Arc::new(crate::ai::Session::default());
        configure(&session, "http://localhost:1234/v1/chat/completions", "", "m", true, 10, false, 100, 80, "");
        assert_eq!(request(&session, 1, None, b"hello"), 0);
        assert!(!session.llm.state.lock().unwrap().busy);
    }

    #[test]
    fn pluggable_transport_dispatches_and_drains_deterministically() {
        let session = Arc::new(crate::ai::Session::default());
        configure(&session, "http://localhost:1234/v1/chat/completions", "k", "m", true, 15, false, 100, 80, "");

        let captured: Arc<Mutex<Option<(LlmRequest, CompleteFn)>>> = Arc::new(Mutex::new(None));
        let cap_clone = Arc::clone(&captured);
        register_transport(
            &session,
            Arc::new(move |req: LlmRequest, done: CompleteFn| {
                *cap_clone.lock().unwrap() = Some((req, done));
                true
            }),
        );

        let before = request(&session, 2, Some(b"sys"), b"prompt");
        assert_eq!(before, 1);
        // Second request while busy must be rejected.
        assert_eq!(request(&session, 2, None, b"prompt2"), 0);
        assert_eq!(poll(&session, 2, before), None);

        let (req, done) = captured.lock().unwrap().take().expect("request dispatched");
        assert_eq!(req.player, 2);
        assert_eq!(req.seq, 2);
        assert_eq!(req.url, "http://localhost:1234/v1/chat/completions");
        assert_eq!(req.api_key, "k");
        assert_eq!(req.timeout_s, 15);

        done(LlmResponse { player: req.player, seq: req.seq, answer: b"March east!".to_vec() });
        assert!(!session.llm.state.lock().unwrap().busy);
        assert_eq!(drain_responses(&session), 1);
        assert_eq!(poll(&session, 2, before), Some((b"March east!".to_vec(), 2)));
        assert_eq!(poll(&session, 2, 2), None);
        assert_eq!(seq(&session, 2), 2);
        // Different player's slot is unaffected.
        assert_eq!(poll(&session, 3, 0), None);
    }

    #[test]
    fn drain_responses_applies_highest_seq_deterministically() {
        let session = Arc::new(crate::ai::Session::default());
        deliver_response(&session, LlmResponse { player: 1, seq: 5, answer: b"newer".to_vec() });
        deliver_response(&session, LlmResponse { player: 1, seq: 3, answer: b"older".to_vec() });
        assert_eq!(drain_responses(&session), 2);
        assert_eq!(poll(&session, 1, 0), Some((b"newer".to_vec(), 5)));
    }

    #[test]
    fn a_pending_reply_does_not_own_or_retarget_a_session() {
        let session = Arc::new(crate::ai::Session::default());
        let (tx, rx) = std::sync::mpsc::channel::<CompleteFn>();
        register_transport(&session, Arc::new(move |_: LlmRequest, done: CompleteFn| tx.send(done).is_ok()));
        configure(&session, "http://localhost", "", "m", true, 10, false, 100, 80, "");
        assert_eq!(request(&session, 1, None, b"prompt"), 1);
        let done = rx.try_recv().unwrap();
        let origin = Arc::downgrade(&session);
        drop(session);
        assert!(origin.upgrade().is_none());
        let other = crate::ai::Session::default();
        done(LlmResponse { player: 1, seq: 2, answer: b"old".to_vec() });
        assert_eq!(poll(&other, 1, 0), None);
    }

    #[test]
    fn a_late_response_cannot_unblock_or_answer_a_new_game() {
        let session = Arc::new(crate::ai::Session::default());
        let (tx, rx) = std::sync::mpsc::channel::<CompleteFn>();
        register_transport(&session, Arc::new(move |_: LlmRequest, done: CompleteFn| tx.send(done).is_ok()));
        let enable = || configure(&session, "http://localhost", "", "m", true, 10, false, 100, 80, "");
        enable();
        assert_eq!(request(&session, 1, None, b"first"), 1);
        let old = rx.try_recv().unwrap();
        session.clear();
        enable();
        assert_eq!(request(&session, 1, None, b"second"), 1);
        let fresh = rx.try_recv().unwrap();
        std::thread::spawn(move || old(LlmResponse { player: 1, seq: 2, answer: b"old".to_vec() })).join().unwrap();
        assert_eq!(poll(&session, 1, 0), None);
        assert_eq!(request(&session, 1, None, b"third"), 0);
        std::thread::spawn(move || fresh(LlmResponse { player: 1, seq: 2, answer: b"fresh".to_vec() })).join().unwrap();
        assert_eq!(poll(&session, 1, 0), Some((b"fresh".to_vec(), 2)));
    }
}
