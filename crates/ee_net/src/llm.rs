//! Asynchronous HTTP/HTTPS transport for the AI's optional language model (`docs/progress/c2-tokio-plan.md` C2.6).
//!
//! Replaces the old synchronous `std::net::TcpStream` + `native-tls` + dedicated `"ee-ai-llm"` OS thread that used to
//! live in `ee_sim/src/ai/llm.rs`. All network I/O runs on the game's single Tokio networking runtime
//! ([`crate::runtime::NetHandle`]) using `reqwest` with `rustls` (`ring` backend) and real wall-clock timeouts.
//!
//! `ee_sim` never imports this module directly; `ee_game` registers a thin bridge into `ee_sim::ai::llm` at startup.

use std::sync::OnceLock;
use std::time::Duration;

use reqwest::header::{AUTHORIZATION, CONTENT_TYPE};

use crate::runtime::{NetHandle, NetRuntime};

/// Maximum response body size read from the LLM endpoint (256 KiB, matching the original client).
pub const MAX_RESPONSE_BYTES: usize = 262_144;

const REASONING_EFFORT_FIELD: &[u8] = b",\"reasoning_effort\":\"none\"";

/// A serialized HTTP/HTTPS POST request for the LLM transport.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct LlmPostRequest {
    pub url: String,
    pub api_key: String,
    pub body: Vec<u8>,
    pub timeout: Duration,
}

/// Async LLM HTTP/HTTPS client bound to a [`NetHandle`].
#[derive(Clone, Debug)]
pub struct LlmClient {
    handle: NetHandle,
    http: reqwest::Client,
}

impl LlmClient {
    /// Creates a new [`LlmClient`] that runs requests on `handle` using `reqwest` + `rustls` (`ring`).
    pub fn new(handle: NetHandle) -> Result<Self, String> {
        let http = build_http_client()?;
        Ok(Self { handle, http })
    }

    /// Executes one LLM POST request asynchronously, retrying once without `reasoning_effort` if the server
    /// rejects that field with HTTP 400 or 422.
    pub async fn post(&self, req: &LlmPostRequest) -> String {
        post_with_client(&self.http, req).await
    }

    /// Spawns `req` on the client's [`NetHandle`] and invokes `on_complete` with the extracted answer (or error
    /// line) once the request finishes.
    pub fn dispatch(&self, req: LlmPostRequest, on_complete: impl FnOnce(String) + Send + 'static) {
        let http = self.http.clone();
        self.handle.spawn(async move {
            let answer = post_with_client(&http, &req).await;
            on_complete(answer);
        });
    }
}

/// Dispatches `req` on the active `ee_net` Tokio runtime (`NetHandle` installed via
/// `ee_net::net::ffi_protocol::initialize_with_runtime`, falling back to a shared `NetRuntime` if no protocol
/// has been initialized with one).
///
/// Returns `true` if the task was spawned (in which case `on_complete` will be called when it finishes), or
/// `false` if the HTTP client could not be initialized.
pub fn dispatch_on_active_runtime(req: LlmPostRequest, on_complete: impl FnOnce(String) + Send + 'static) -> bool {
    let Ok(http) = shared_http_client() else {
        return false;
    };
    let handle = active_net_handle();
    handle.spawn(async move {
        let answer = post_with_client(&http, &req).await;
        on_complete(answer);
    });
    true
}

fn build_http_client() -> Result<reqwest::Client, String> {
    reqwest::Client::builder().use_rustls_tls().build().map_err(|e| format!("llm error: tls init failed ({e})"))
}

fn shared_http_client() -> Result<reqwest::Client, String> {
    static HTTP: OnceLock<Result<reqwest::Client, String>> = OnceLock::new();
    HTTP.get_or_init(build_http_client).clone()
}

fn active_net_handle() -> NetHandle {
    let mut proto = 0usize;
    if crate::net::ffi_protocol::ee_net_pr_get(0, &mut proto) == crate::net::qhost::ERROR_OK {
        if let Some(handle) = crate::net::ffi_protocol::protocol_runtime(proto) {
            return handle;
        }
    }
    static FALLBACK_RUNTIME: OnceLock<NetRuntime> = OnceLock::new();
    FALLBACK_RUNTIME.get_or_init(|| NetRuntime::new().expect("fallback NetRuntime::new")).net_handle()
}

/// Validates that `url` uses `http://` or `https://` and has a non-empty host.
fn validate_url(url: &str) -> Result<(), &'static str> {
    let rest = url
        .strip_prefix("https://")
        .or_else(|| url.strip_prefix("http://"))
        .ok_or("llm error: unsupported url (http or https only)")?;
    let authority = match rest.find('/') {
        Some(i) => &rest[..i],
        None => rest,
    };
    if authority.is_empty() {
        return Err("llm error: unsupported url (http or https only)");
    }
    Ok(())
}

async fn post_with_client(http: &reqwest::Client, req: &LlmPostRequest) -> String {
    if let Err(msg) = validate_url(&req.url) {
        return msg.to_string();
    }
    let timeout = if req.timeout.is_zero() { Duration::from_secs(20) } else { req.timeout };
    let mut body = req.body.clone();
    loop {
        let (status, response) = match post_once(http, &req.url, &req.api_key, &body, timeout).await {
            Ok(r) => r,
            Err(e) => return e,
        };
        // a server that does not know reasoning_effort: retry once without it
        if (status == 400 || status == 422) && find(&response, b"reasoning").is_some() {
            if let Some(at) = find(&body, REASONING_EFFORT_FIELD) {
                body.drain(at..at + REASONING_EFFORT_FIELD.len());
                continue;
            }
        }
        let answer = extract_answer(&response);
        return if (200..300).contains(&status) { answer } else { format!("llm error: {answer} (http {status})") };
    }
}

async fn post_once(
    http: &reqwest::Client,
    url: &str,
    api_key: &str,
    body: &[u8],
    timeout: Duration,
) -> Result<(u16, Vec<u8>), String> {
    let mut builder = http.post(url).header(CONTENT_TYPE, "application/json").body(body.to_vec());
    if !api_key.is_empty() {
        builder = builder.header(AUTHORIZATION, format!("Bearer {api_key}"));
    }

    let send_and_read = async {
        let mut resp = builder.send().await.map_err(classify_reqwest_error)?;
        let status = resp.status().as_u16();
        let mut raw = Vec::new();
        while let Some(chunk) = resp.chunk().await.map_err(classify_reqwest_error)? {
            let remaining = MAX_RESPONSE_BYTES.saturating_sub(raw.len());
            if remaining == 0 {
                break;
            }
            let take = chunk.len().min(remaining);
            raw.extend_from_slice(&chunk[..take]);
            if raw.len() >= MAX_RESPONSE_BYTES {
                break;
            }
        }
        Ok((status, raw))
    };

    match tokio::time::timeout(timeout, send_and_read).await {
        Ok(res) => res,
        Err(_) => Err("llm error: timeout".to_string()),
    }
}

fn classify_reqwest_error(err: reqwest::Error) -> String {
    if err.is_timeout() {
        "llm error: timeout".to_string()
    } else if err.is_connect() {
        "llm error: connect failed".to_string()
    } else {
        format!("llm error: {err}")
    }
}

fn find(hay: &[u8], needle: &[u8]) -> Option<usize> {
    if needle.is_empty() {
        return Some(0);
    }
    hay.windows(needle.len()).position(|w| w == needle)
}

fn find_from(hay: &[u8], needle: &[u8], from: usize) -> Option<usize> {
    if from > hay.len() {
        return None;
    }
    find(&hay[from..], needle).map(|i| i + from)
}

/// The first `"content"` string under `"choices"` (the chat API), else the server's `"error"`/`"message"` text, else
/// the body's first 400 bytes.
pub fn extract_answer(body: &[u8]) -> String {
    let content = find(body, b"\"choices\"")
        .and_then(|choices| {
            let message = find_from(body, b"\"message\"", choices).unwrap_or(choices);
            find_from(body, b"\"content\"", message)
        })
        .and_then(|content| find_from(body, b":", content))
        .and_then(|colon| find_from(body, b"\"", colon + 1));
    if let Some(q) = content {
        return string_at(body, q + 1);
    }
    let error = find(body, b"\"error\"").or_else(|| find(body, b"\"message\"")).and_then(|error| {
        let colon = find_from(body, b":", error)?;
        let q = find_from(body, b"\"", colon + 1)?;
        let z = find_from(body, b"\"", q + 1)?;
        Some((q, z))
    });
    if let Some((q, z)) = error {
        return String::from_utf8_lossy(&body[q + 1..z]).into_owned();
    }
    String::from_utf8_lossy(&body[..body.len().min(400)]).into_owned()
}

/// A JSON string's bytes from `at` (just past the opening quote) up to the closing quote, its escapes decoded as the
/// old client's (a `\u` above 0x7f became `?`).
fn string_at(body: &[u8], mut at: usize) -> String {
    let mut out = Vec::new();
    while at < body.len() {
        let c = body[at];
        if c == b'"' {
            break;
        }
        if c == b'\\' && at + 1 < body.len() {
            at += 1;
            match body[at] {
                b'n' => out.push(b'\n'),
                b't' => out.push(b'\t'),
                b'r' => out.push(b'\r'),
                b'u' if at + 4 < body.len() => {
                    let mut v = 0u32;
                    for _ in 0..4 {
                        at += 1;
                        v <<= 4;
                        v |= match body[at] {
                            c @ b'0'..=b'9' => u32::from(c - b'0'),
                            c @ b'a'..=b'f' => u32::from(c - b'a' + 10),
                            c @ b'A'..=b'F' => u32::from(c - b'A' + 10),
                            _ => 0,
                        };
                    }
                    out.push(if v < 0x80 { v as u8 } else { b'?' });
                }
                c => out.push(c),
            }
        } else {
            out.push(c);
        }
        at += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::sync::Arc;
    use std::time::Instant;

    use tokio::io::{AsyncReadExt, AsyncWriteExt};
    use tokio::net::TcpListener;
    use tokio::sync::oneshot;

    use super::*;

    /// Reads one HTTP/1.1 request (headers + Content-Length body) from a local test socket.
    async fn read_http_request(stream: &mut tokio::net::TcpStream) -> String {
        let mut buf = Vec::new();
        let mut tmp = [0u8; 4096];
        let header_end = loop {
            let n = stream.read(&mut tmp).await.expect("read request");
            assert!(n > 0, "unexpected EOF before headers");
            buf.extend_from_slice(&tmp[..n]);
            if let Some(pos) = find(&buf, b"\r\n\r\n") {
                break pos + 4;
            }
        };
        let header_str = String::from_utf8_lossy(&buf[..header_end]);
        let content_len: usize = header_str
            .lines()
            .find_map(|line| {
                let (name, val) = line.split_once(':')?;
                if name.eq_ignore_ascii_case("content-length") {
                    val.trim().parse().ok()
                } else {
                    None
                }
            })
            .unwrap_or(0);
        while buf.len() < header_end + content_len {
            let n = stream.read(&mut tmp).await.expect("read body");
            if n == 0 {
                break;
            }
            buf.extend_from_slice(&tmp[..n]);
        }
        String::from_utf8_lossy(&buf).into_owned()
    }

    #[test]
    fn extract_answer_parses_chat_choices_and_escapes() {
        let json =
            br#"{"choices":[{"message":{"role":"assistant","content":"Attack at dawn!\n\"Now\"\u0041\u00e9"}}]}"#;
        assert_eq!(extract_answer(json), "Attack at dawn!\n\"Now\"A?");
    }

    #[test]
    fn extract_answer_falls_back_to_error_and_raw_body() {
        let err_json = br#"{"error":{"message":"quota exceeded"}}"#;
        assert_eq!(extract_answer(err_json), "message");
        let flat_err = br#"{"error":"bad request"}"#;
        assert_eq!(extract_answer(flat_err), "bad request");
        let plain = b"plain error text";
        assert_eq!(extract_answer(plain), "plain error text");
    }

    #[test]
    fn post_succeeds_against_local_server_and_sends_headers() {
        let rt = NetRuntime::new().expect("NetRuntime::new");
        let client = LlmClient::new(rt.net_handle()).expect("LlmClient::new");

        let (answer, received) = rt.handle().block_on(async {
            let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
            let addr = listener.local_addr().expect("local_addr");

            let server = tokio::spawn(async move {
                let (mut sock, _) = listener.accept().await.expect("accept");
                let req = read_http_request(&mut sock).await;
                let body = r#"{"choices":[{"message":{"content":"For the empire!"}}]}"#;
                let resp = format!(
                    "HTTP/1.1 200 OK\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    body.len(),
                    body
                );
                sock.write_all(resp.as_bytes()).await.expect("write response");
                req
            });

            let req = LlmPostRequest {
                url: format!("http://{addr}/v1/chat/completions"),
                api_key: "secret-key".to_string(),
                body: br#"{"messages":[{"role":"user","content":"hi"}]}"#.to_vec(),
                timeout: Duration::from_secs(5),
            };
            let answer = client.post(&req).await;
            let received = server.await.expect("server task");
            (answer, received)
        });

        assert_eq!(answer, "For the empire!");
        assert!(received.starts_with("POST /v1/chat/completions HTTP/1.1\r\n"), "got: {received}");
        assert!(received.to_ascii_lowercase().contains("authorization: bearer secret-key\r\n"), "got: {received}");
        assert!(received.to_ascii_lowercase().contains("content-type: application/json\r\n"), "got: {received}");
        assert!(received.contains(r#"{"messages":[{"role":"user","content":"hi"}]}"#), "got: {received}");
    }

    #[test]
    fn post_retries_without_reasoning_effort_on_400() {
        let rt = NetRuntime::new().expect("NetRuntime::new");
        let client = LlmClient::new(rt.net_handle()).expect("LlmClient::new");
        let hits = Arc::new(AtomicUsize::new(0));
        let hits_server = Arc::clone(&hits);

        let answer = rt.handle().block_on(async {
            let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
            let addr = listener.local_addr().expect("local_addr");

            let server = tokio::spawn(async move {
                for expected in 0..2 {
                    let (mut sock, _) = listener.accept().await.expect("accept");
                    let req = read_http_request(&mut sock).await;
                    let attempt = hits_server.fetch_add(1, Ordering::SeqCst);
                    assert_eq!(attempt, expected);
                    let (status, body) = if attempt == 0 {
                        assert!(req.contains("\"reasoning_effort\":\"none\""), "first attempt must include field");
                        ("400 Bad Request", r#"{"error":"unknown parameter reasoning_effort"}"#)
                    } else {
                        assert!(!req.contains("reasoning_effort"), "retry must strip reasoning_effort");
                        ("200 OK", r#"{"choices":[{"message":{"content":"retried ok"}}]}"#)
                    };
                    let resp = format!(
                        "HTTP/1.1 {status}\r\nContent-Type: application/json\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                        body.len(),
                        body
                    );
                    sock.write_all(resp.as_bytes()).await.expect("write");
                }
            });

            let req = LlmPostRequest {
                url: format!("http://{addr}/v1/chat/completions"),
                api_key: String::new(),
                body: br#"{"messages":[{"role":"user","content":"hi"}],"reasoning_effort":"none"}"#.to_vec(),
                timeout: Duration::from_secs(5),
            };
            let ans = client.post(&req).await;
            server.await.expect("server");
            ans
        });

        assert_eq!(hits.load(Ordering::SeqCst), 2);
        assert_eq!(answer, "retried ok");
    }

    #[test]
    fn post_reports_http_error_status_and_message() {
        let rt = NetRuntime::new().expect("NetRuntime::new");
        let client = LlmClient::new(rt.net_handle()).expect("LlmClient::new");

        let answer = rt.handle().block_on(async {
            let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
            let addr = listener.local_addr().expect("local_addr");

            let server = tokio::spawn(async move {
                let (mut sock, _) = listener.accept().await.expect("accept");
                let _ = read_http_request(&mut sock).await;
                let body = r#"{"error":"model not loaded"}"#;
                let resp = format!(
                    "HTTP/1.1 503 Service Unavailable\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}",
                    body.len(),
                    body
                );
                sock.write_all(resp.as_bytes()).await.expect("write");
            });

            let req = LlmPostRequest {
                url: format!("http://{addr}/v1/chat/completions"),
                api_key: String::new(),
                body: b"{}".to_vec(),
                timeout: Duration::from_secs(5),
            };
            let ans = client.post(&req).await;
            server.await.expect("server");
            ans
        });

        assert_eq!(answer, "llm error: model not loaded (http 503)");
    }

    #[test]
    fn post_enforces_real_time_timeout() {
        let rt = NetRuntime::new().expect("NetRuntime::new");
        let client = LlmClient::new(rt.net_handle()).expect("LlmClient::new");

        let start = Instant::now();
        let answer = rt.handle().block_on(async {
            let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
            let addr = listener.local_addr().expect("local_addr");

            let _server = tokio::spawn(async move {
                let (mut sock, _) = listener.accept().await.expect("accept");
                let _ = read_http_request(&mut sock).await;
                // Hold the socket open without replying so the client times out.
                tokio::time::sleep(Duration::from_secs(5)).await;
            });

            let req = LlmPostRequest {
                url: format!("http://{addr}/slow"),
                api_key: String::new(),
                body: b"{}".to_vec(),
                timeout: Duration::from_millis(120),
            };
            client.post(&req).await
        });
        let elapsed = start.elapsed();

        assert_eq!(answer, "llm error: timeout");
        assert!(elapsed >= Duration::from_millis(100), "timed out too early: {elapsed:?}");
        assert!(elapsed < Duration::from_secs(2), "timeout took too long: {elapsed:?}");
    }

    #[test]
    fn post_rejects_unsupported_url_scheme() {
        let rt = NetRuntime::new().expect("NetRuntime::new");
        let client = LlmClient::new(rt.net_handle()).expect("LlmClient::new");
        let req = LlmPostRequest {
            url: "ftp://example.com/v1".to_string(),
            api_key: String::new(),
            body: b"{}".to_vec(),
            timeout: Duration::from_secs(2),
        };
        let answer = rt.handle().block_on(client.post(&req));
        assert_eq!(answer, "llm error: unsupported url (http or https only)");
    }

    #[test]
    fn post_reports_connect_error_on_closed_port() {
        let rt = NetRuntime::new().expect("NetRuntime::new");
        let client = LlmClient::new(rt.net_handle()).expect("LlmClient::new");

        let answer = rt.handle().block_on(async {
            // Bind and immediately drop a listener so the port is unused.
            let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
            let addr = listener.local_addr().expect("local_addr");
            drop(listener);

            let req = LlmPostRequest {
                url: format!("http://{addr}/v1/chat/completions"),
                api_key: String::new(),
                body: b"{}".to_vec(),
                timeout: Duration::from_secs(2),
            };
            client.post(&req).await
        });
        assert!(answer.starts_with("llm error:"), "unexpected answer: {answer}");
    }

    #[test]
    fn dispatch_delivers_response_asynchronously_on_net_handle() {
        let rt = NetRuntime::new().expect("NetRuntime::new");
        let client = LlmClient::new(rt.net_handle()).expect("LlmClient::new");

        let answer = rt.handle().block_on(async {
            let listener = TcpListener::bind("127.0.0.1:0").await.expect("bind");
            let addr = listener.local_addr().expect("local_addr");

            let server = tokio::spawn(async move {
                let (mut sock, _) = listener.accept().await.expect("accept");
                let _ = read_http_request(&mut sock).await;
                let body = r#"{"choices":[{"message":{"content":"async ok"}}]}"#;
                let resp =
                    format!("HTTP/1.1 200 OK\r\nContent-Length: {}\r\nConnection: close\r\n\r\n{}", body.len(), body);
                sock.write_all(resp.as_bytes()).await.expect("write");
            });

            let (tx, rx) = oneshot::channel();
            let req = LlmPostRequest {
                url: format!("http://{addr}/v1/chat/completions"),
                api_key: String::new(),
                body: b"{}".to_vec(),
                timeout: Duration::from_secs(5),
            };
            client.dispatch(req, move |ans| {
                let _ = tx.send(ans);
            });

            let ans = rx.await.expect("dispatch callback");
            server.await.expect("server");
            ans
        });

        assert_eq!(answer, "async ok");
    }
}
