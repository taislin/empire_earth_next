//! `HTTPGetOp` (WONMisc/HTTPGetOp.cpp) on `reqwest` + `rustls`/`ring` over `ee_won_net::runtime`
//! (docs/progress/c2-tokio-plan.md C2.5).
//!
//! Replaces the custom socket-level HTTP/1.1 parser, `HTTPEngine`/`HTTPConnection`, and `HTTPCache`/`cachemap.dat`
//! with a thin async op that runs on `ee_won_net::runtime`, streams response bodies with progress callbacks, supports
//! redirects, chunked transfer encoding, range resume (`Range` / `If-Range` / `206 Partial Content`), HTTP proxy
//! routing, and lightweight sidecar ETag (`.etag`) / `Last-Modified` conditional GET (`If-None-Match` / `304`).

use std::ffi::c_void;
use std::fs::{self, File, FileTimes, OpenOptions};
use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use reqwest::header::{self, HeaderValue};
use reqwest::redirect::{Attempt, Policy};
use reqwest::{Client, Proxy, StatusCode};

use crate::cppcore::{self, Hold};
use crate::hostop::{self, EeWonHostOp, Host, Obj, Plan, SetValue, FOREVER, ST_SUCCESS};

/// `WS_TimedOut`
const ST_TIMED_OUT: i32 = 100001;
/// `WS_HTTP_InvalidHeader`
pub const ST_INVALID_HEADER: i32 = 100092;
/// `WS_HTTP_StatusError`
pub const ST_STATUS_ERROR: i32 = 100093;
/// `WS_HTTP_InvalidRedirect`
pub const ST_INVALID_REDIRECT: i32 = 100094;
/// `WS_HTTP_TooManyRedirects`
pub const ST_TOO_MANY_REDIRECTS: i32 = 100095;
/// `WS_HTTP_RedirectNotAllowed`
pub const ST_NO_REDIRECT: i32 = 100096;

/// Default maximum redirect hops (matches WON `HTTPGetOp`'s 5-redirect cap).
const MAX_REDIRECTS: usize = 5;

// Setters (`ee_won_hostop_set`) and results (`ee_won_hostop_num`, `ee_won_hostop_bytes`):
/// `SetLocalPath` / `GetLocalPath()` (bytes)
pub const EE_WON_HTTPGET_LOCAL_PATH: i32 = 1;
/// Cache directory override (bytes; when `local_path` is empty, derives a file under `<dir>/_wonHTTPCache/`)
pub const EE_WON_HTTPGET_CACHE: i32 = 2;
/// `SetBinaryFile` (number)
pub const EE_WON_HTTPGET_BINARY: i32 = 3;
/// `SetOnlySend()` (0), `SetSendAndRecv()` (1), `SetOnlyRecv()` (2) (number)
pub const EE_WON_HTTPGET_MODE: i32 = 4;
/// `SetDoRangeResume` (number)
pub const EE_WON_HTTPGET_RANGE_RESUME: i32 = 5;
/// `SetCloseConnection` (number)
pub const EE_WON_HTTPGET_CLOSE: i32 = 6;
/// `SetSocket(socket)` (retained for ABI compatibility; unused by reqwest)
pub const EE_WON_HTTPGET_SOCKET: i32 = 7;
/// `SetRecvChunkCompletion(completion, size)` (the completion object, byte threshold)
pub const EE_WON_HTTPGET_CHUNK: i32 = 8;
/// `mNumRedirects` (number)
pub const EE_WON_HTTPGET_REDIRECTS: i32 = 9;
/// `mLastModified` (number: Unix epoch seconds)
pub const EE_WON_HTTPGET_LAST_MODIFIED: i32 = 10;
/// `GetHost()` (bytes)
pub const EE_WON_HTTPGET_HOST: i32 = 11;
/// `GetHTTPStatus()` (number)
pub const EE_WON_HTTPGET_STATUS: i32 = 12;
/// `ContentIsNew()` (number)
pub const EE_WON_HTTPGET_IS_NEW: i32 = 13;
/// `mContentType` (bytes)
pub const EE_WON_HTTPGET_CONTENT_TYPE: i32 = 14;
/// `mContentLength` (number)
pub const EE_WON_HTTPGET_CONTENT_LENGTH: i32 = 15;
/// `mContent` (bytes; none: NULL)
pub const EE_WON_HTTPGET_CONTENT: i32 = 16;
/// `mRedirectHost`, `mRedirectPath` (bytes)
pub const EE_WON_HTTPGET_REDIRECT_HOST: i32 = 17;
pub const EE_WON_HTTPGET_REDIRECT_PATH: i32 = 18;
/// `GetRemotePath()` (bytes)
pub const EE_WON_HTTPGET_REMOTE_PATH: i32 = 19;
/// `GetOnlySend()`, `GetOnlyRecv()` (number)
pub const EE_WON_HTTPGET_ONLY_SEND: i32 = 20;
pub const EE_WON_HTTPGET_ONLY_RECV: i32 = 21;
/// Per-op HTTP proxy URL/host override (bytes)
pub const EE_WON_HTTPGET_PROXY: i32 = 22;
/// Toggle automatic redirect following (number; default 1)
pub const EE_WON_HTTPGET_AUTO_REDIRECT: i32 = 23;

/// `URL`'s types (`URLType`), retained for `ee_won_lobby` / `ee_won_gui` URL classification.
pub const EE_WON_URL_NONE: i32 = 0;
pub const EE_WON_URL_FILE: i32 = 1;
pub const EE_WON_URL_HTTP: i32 = 2;
pub const EE_WON_URL_FTP: i32 = 3;

/// Minimal parsed URL (`URL::URL`), retained for `ee_won_gui::browserobj`.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Url {
    pub kind: i32,
    pub absolute: bool,
    pub address: Vec<u8>,
    pub path: Vec<u8>,
}

impl Url {
    /// Parses `s` into a [`Url`] using caller-provided `[none, http, ftp, file]` kind tags.
    pub fn parse(s: &[u8], kinds: [i32; 4]) -> Self {
        let mut u = Self { kind: kinds[0], ..Default::default() };
        if let Some(end) = s.windows(3).position(|w| w == b"://") {
            let raw = &s[..end];
            let protocol = match raw.iter().position(|&c| c == 0) {
                Some(n) => &raw[..n],
                None => raw,
            };
            u.kind = if protocol.eq_ignore_ascii_case(b"http") || protocol.eq_ignore_ascii_case(b"https") {
                kinds[1]
            } else if protocol.eq_ignore_ascii_case(b"ftp") {
                kinds[2]
            } else if protocol.eq_ignore_ascii_case(b"file") {
                kinds[3]
            } else {
                return Self { kind: kinds[0], ..Default::default() };
            };
            u.absolute = true;
            let a = end + 3;
            match s[a..].iter().position(|&c| c == b'/') {
                None => {
                    u.address = s[a..].to_vec();
                    u.path = b"/".to_vec();
                }
                Some(n) => {
                    u.address = s[a..a + n].to_vec();
                    u.path = s[a + n..].to_vec();
                }
            }
        } else {
            u.kind = kinds[3];
            u.path = s.to_vec();
        }
        if u.kind == kinds[3] {
            for c in &mut u.path {
                if *c == b'\\' {
                    *c = b'/';
                }
            }
        }
        u
    }
}

/// Classifies a URL string by scheme (`EE_WON_URL_FILE` when no scheme is present).
pub fn url_kind(text: &[u8]) -> i32 {
    Url::parse(text, [EE_WON_URL_NONE, EE_WON_URL_HTTP, EE_WON_URL_FTP, EE_WON_URL_FILE]).kind
}

/// Returns the sidecar ETag file path beside `local_path` (e.g. `foo.txt` -> `foo.txt.etag`).
pub fn sidecar_etag_path(local_path: &Path) -> PathBuf {
    let mut os = local_path.as_os_str().to_os_string();
    os.push(".etag");
    PathBuf::from(os)
}

/// Lightweight HTTP session tracking active `HTTPGetOp`s so `KillAll` can abort them together.
///
/// Connection pooling and keep-alive are handled by `reqwest`.
#[derive(Default)]
pub struct HttpSession {
    ops: Mutex<Vec<usize>>,
}

impl HttpSession {
    pub fn new() -> Self {
        Self::default()
    }

    /// Starts an HTTP op asynchronously and tracks it until `kill_all` or drop.
    pub fn add_op(&self, op: *mut c_void) {
        if op.is_null() {
            return;
        }
        cppcore::ref_add(op);
        {
            let mut list = self.ops.lock().unwrap_or_else(|e| e.into_inner());
            list.retain(|&p| {
                let ptr = p as *mut c_void;
                let keep = cppcore::n_op_status(ptr) == hostop::ST_PENDING;
                if !keep {
                    cppcore::ref_release(ptr);
                }
                keep
            });
            list.push(op as usize);
        }
        if let Some(x) = cppcore::op(op) {
            x.run(1, x.timeout());
        }
    }

    /// Kills every tracked op and releases the session's references.
    pub fn kill_all(&self) {
        let ops: Vec<usize> = {
            let mut list = self.ops.lock().unwrap_or_else(|e| e.into_inner());
            std::mem::take(&mut *list)
        };
        for p in ops {
            let ptr = p as *mut c_void;
            cppcore::n_op_kill(ptr);
            cppcore::ref_release(ptr);
        }
    }
}

impl Drop for HttpSession {
    fn drop(&mut self) {
        self.kill_all();
    }
}

/// Progress callback invoked as body chunks arrive: `(bytes_received_this_request, total_content_length)`.
pub type ProgressCallback = Arc<dyn Fn(u64, Option<u64>) + Send + Sync>;

/// Parameters for a standalone async HTTP GET execution.
#[derive(Clone, Default)]
pub struct HttpGetRequest {
    pub url: String,
    pub local_path: Option<PathBuf>,
    pub proxy: Option<String>,
    pub do_range_resume: bool,
    pub auto_redirect: bool,
    pub max_redirects: usize,
    pub timeout: Option<Duration>,
    pub on_progress: Option<ProgressCallback>,
}

/// Result of a completed HTTP GET execution.
#[derive(Debug, Default)]
pub struct HttpGetOutcome {
    pub won_status: i32,
    pub http_status: i32,
    pub content_type: Vec<u8>,
    pub content_length: u32,
    pub last_modified: i64,
    pub content_is_new: bool,
    pub content: Option<Vec<u8>>,
    pub num_redirects: i32,
    pub redirect_host: Vec<u8>,
    pub redirect_path: Vec<u8>,
    pub entity_tag: Vec<u8>,
}

#[derive(Debug)]
struct TooManyRedirects;
impl std::fmt::Display for TooManyRedirects {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str("too many redirects")
    }
}
impl std::error::Error for TooManyRedirects {}

#[derive(Default)]
struct RedirectRecord {
    count: i32,
    host: Vec<u8>,
    path: Vec<u8>,
    blocked: bool,
}

fn format_host_port(url: &reqwest::Url) -> Vec<u8> {
    let host = url.host_str().unwrap_or("");
    match url.port() {
        Some(p) => format!("{host}:{p}").into_bytes(),
        None => host.as_bytes().to_vec(),
    }
}

fn format_path_query(url: &reqwest::Url) -> Vec<u8> {
    let mut s = url.path().to_string();
    if let Some(q) = url.query() {
        s.push('?');
        s.push_str(q);
    }
    s.into_bytes()
}

fn system_time_to_unix(t: SystemTime) -> i64 {
    match t.duration_since(UNIX_EPOCH) {
        Ok(d) => d.as_secs() as i64,
        Err(e) => -(e.duration().as_secs() as i64),
    }
}

fn read_sidecar_etag(local_path: &Path) -> Option<String> {
    let s = fs::read_to_string(sidecar_etag_path(local_path)).ok()?;
    let trimmed = s.trim();
    if trimmed.is_empty() {
        None
    } else {
        Some(trimmed.to_string())
    }
}

fn write_sidecar_etag(local_path: &Path, etag: &str) {
    let trimmed = etag.trim();
    if !trimmed.is_empty() {
        let _ = fs::write(sidecar_etag_path(local_path), trimmed);
    }
}

/// Executes an HTTP GET on `reqwest` with streaming, redirects, range resume, proxy, and sidecar ETag / `304`.
pub async fn execute_get(req: HttpGetRequest) -> HttpGetOutcome {
    let mut out = HttpGetOutcome::default();
    let max_redirects = if req.max_redirects == 0 { MAX_REDIRECTS } else { req.max_redirects };
    let auto_redirect = req.auto_redirect;
    let redir = Arc::new(Mutex::new(RedirectRecord::default()));
    let redir_hook = redir.clone();

    let policy = Policy::custom(move |attempt: Attempt| {
        let mut r = redir_hook.lock().unwrap_or_else(|e| e.into_inner());
        r.host = format_host_port(attempt.url());
        r.path = format_path_query(attempt.url());
        if !auto_redirect {
            r.blocked = true;
            return attempt.stop();
        }
        if attempt.previous().len() > max_redirects {
            return attempt.error(TooManyRedirects);
        }
        r.count = attempt.previous().len() as i32;
        attempt.follow()
    });

    let mut builder = Client::builder().redirect(policy);
    if let Some(t) = req.timeout {
        builder = builder.timeout(t);
    }
    match req.proxy.as_deref().map(str::trim).filter(|s| !s.is_empty()) {
        Some(proxy_str) => {
            let normalized =
                if proxy_str.contains("://") { proxy_str.to_string() } else { format!("http://{proxy_str}") };
            match Proxy::all(&normalized) {
                Ok(p) => builder = builder.proxy(p),
                Err(_) => {
                    out.won_status = ST_STATUS_ERROR;
                    return out;
                }
            }
        }
        None => {
            builder = builder.no_proxy();
        }
    }

    let client = match builder.build() {
        Ok(c) => c,
        Err(_) => {
            out.won_status = ST_STATUS_ERROR;
            return out;
        }
    };

    let mut request = client.get(&req.url);

    // Conditional / Range-resume headers when a local file already exists.
    if let Some(ref local_path) = req.local_path {
        if let Ok(meta) = fs::metadata(local_path) {
            let local_size = meta.len();
            if local_size > 0 {
                let etag = read_sidecar_etag(local_path);
                let mtime = meta.modified().ok();
                if req.do_range_resume {
                    if let Ok(v) = HeaderValue::from_str(&format!("bytes={local_size}-")) {
                        request = request.header(header::RANGE, v);
                    }
                    if let Some(ref tag) = etag {
                        if let Ok(v) = HeaderValue::from_str(tag) {
                            request = request.header(header::IF_RANGE, v);
                        }
                    } else if let Some(mt) = mtime {
                        if let Ok(v) = HeaderValue::from_str(&httpdate::fmt_http_date(mt)) {
                            request = request.header(header::IF_RANGE, v);
                        }
                    }
                } else {
                    if let Some(ref tag) = etag {
                        if let Ok(v) = HeaderValue::from_str(tag) {
                            request = request.header(header::IF_NONE_MATCH, v);
                        }
                    }
                    if let Some(mt) = mtime {
                        if let Ok(v) = HeaderValue::from_str(&httpdate::fmt_http_date(mt)) {
                            request = request.header(header::IF_MODIFIED_SINCE, v);
                        }
                    }
                }
            }
        }
    }

    let mut resp = match request.send().await {
        Ok(r) => r,
        Err(err) => {
            let r = redir.lock().unwrap_or_else(|e| e.into_inner());
            out.num_redirects = r.count;
            out.redirect_host = r.host.clone();
            out.redirect_path = r.path.clone();
            drop(r);

            if err.is_timeout() {
                out.won_status = ST_TIMED_OUT;
            } else if err.is_redirect() {
                let mut cur: Option<&(dyn std::error::Error + 'static)> = Some(&err);
                let mut too_many = false;
                while let Some(e) = cur {
                    if e.is::<TooManyRedirects>() {
                        too_many = true;
                        break;
                    }
                    cur = e.source();
                }
                out.won_status = if too_many { ST_TOO_MANY_REDIRECTS } else { ST_INVALID_REDIRECT };
            } else {
                out.won_status = ST_STATUS_ERROR;
            }
            return out;
        }
    };

    {
        let r = redir.lock().unwrap_or_else(|e| e.into_inner());
        out.num_redirects = r.count;
        out.redirect_host = r.host.clone();
        out.redirect_path = r.path.clone();
        if r.blocked {
            out.http_status = i32::from(resp.status().as_u16());
            out.won_status = ST_NO_REDIRECT;
            return out;
        }
    }

    let status = resp.status();
    out.http_status = i32::from(status.as_u16());

    if let Some(ct) = resp.headers().get(header::CONTENT_TYPE) {
        out.content_type = ct.as_bytes().to_vec();
    }
    let total_len = resp.content_length();
    if let Some(len) = total_len {
        out.content_length = len.min(u64::from(u32::MAX)) as u32;
    }
    let etag_header = resp.headers().get(header::ETAG).and_then(|v| v.to_str().ok()).map(|s| s.trim().to_string());
    if let Some(ref tag) = etag_header {
        out.entity_tag = tag.as_bytes().to_vec();
    }
    let last_mod_time = resp
        .headers()
        .get(header::LAST_MODIFIED)
        .and_then(|v| v.to_str().ok())
        .and_then(|s| httpdate::parse_http_date(s).ok());
    if let Some(mt) = last_mod_time {
        out.last_modified = system_time_to_unix(mt);
    }

    if status == StatusCode::NOT_MODIFIED {
        out.content_is_new = false;
        out.won_status = ST_SUCCESS;
        return out;
    }

    if status.as_u16() > 304 {
        out.won_status = ST_STATUS_ERROR;
        return out;
    }

    let append = status == StatusCode::PARTIAL_CONTENT;
    let mut file: Option<File> = if let Some(ref local_path) = req.local_path {
        if let Some(parent) = local_path.parent() {
            if !parent.as_os_str().is_empty() {
                let _ = fs::create_dir_all(parent);
            }
        }
        let opened = if append {
            OpenOptions::new().create(true).append(true).open(local_path)
        } else {
            OpenOptions::new().create(true).write(true).truncate(true).open(local_path)
        };
        match opened {
            Ok(f) => Some(f),
            Err(_) => {
                out.won_status = ST_STATUS_ERROR;
                return out;
            }
        }
    } else {
        None
    };

    let mut buf: Vec<u8> = Vec::new();
    let mut received: u64 = 0;

    loop {
        match resp.chunk().await {
            Ok(Some(chunk)) => {
                if let Some(ref mut f) = file {
                    if f.write_all(&chunk).is_err() {
                        out.won_status = ST_STATUS_ERROR;
                        return out;
                    }
                } else {
                    buf.extend_from_slice(&chunk);
                }
                received += chunk.len() as u64;
                if let Some(ref cb) = req.on_progress {
                    cb(received, total_len);
                }
            }
            Ok(None) => break,
            Err(err) => {
                out.won_status = if err.is_timeout() { ST_TIMED_OUT } else { ST_STATUS_ERROR };
                return out;
            }
        }
    }

    if let Some(f) = file {
        let _ = f.sync_data();
        if let Some(mt) = last_mod_time {
            let _ = f.set_times(FileTimes::new().set_accessed(mt).set_modified(mt));
        }
        drop(f);
        if let (Some(ref local_path), Some(ref tag)) = (&req.local_path, &etag_header) {
            write_sidecar_etag(local_path, tag);
        }
    } else {
        if out.content_length == 0 {
            out.content_length = buf.len().min(u32::MAX as usize) as u32;
        }
        out.content = Some(buf);
    }

    out.content_is_new = true;
    out.won_status = ST_SUCCESS;
    out
}

/// Splits a URL into `(scheme, host, path)`.
fn split_url(url: &[u8]) -> (Vec<u8>, Vec<u8>, Vec<u8>) {
    let (scheme, start) = match url.windows(3).position(|w| w == b"://") {
        Some(n) => (url[..n].to_ascii_lowercase(), n + 3),
        None => (b"http".to_vec(), 0),
    };
    let rest = &url[start..];
    match rest.iter().position(|&c| c == b'/') {
        None => (scheme, rest.to_vec(), b"/".to_vec()),
        Some(n) => (scheme, rest[..n].to_vec(), rest[n..].to_vec()),
    }
}

fn build_url(scheme: &[u8], host: &[u8], remote_path: &[u8]) -> String {
    let scheme_s = std::str::from_utf8(scheme).unwrap_or("http");
    let host_s = std::str::from_utf8(host).unwrap_or("");
    let path_s = std::str::from_utf8(remote_path).unwrap_or("/");
    let norm_path = if path_s.is_empty() {
        "/"
    } else if path_s.starts_with('/') {
        path_s
    } else {
        return if host_s.contains("://") {
            format!("{host_s}/{path_s}")
        } else {
            format!("{scheme_s}://{host_s}/{path_s}")
        };
    };
    if host_s.contains("://") {
        format!("{host_s}{norm_path}")
    } else {
        format!("{scheme_s}://{host_s}{norm_path}")
    }
}

/// Derives a deterministic cache file path under `<cache_dir>/_wonHTTPCache/` for a URL (no `cachemap.dat`).
fn derive_cache_path(cache_dir: &[u8], url: &str) -> PathBuf {
    // FNV-1a 64-bit hash of the URL for a stable, filesystem-safe filename.
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for &b in url.as_bytes() {
        h ^= u64::from(b);
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    let ext = url
        .split('?')
        .next()
        .and_then(|p| p.rsplit('/').next())
        .and_then(|f| f.rsplit_once('.'))
        .map(|(_, e)| e)
        .filter(|e| !e.is_empty() && e.len() <= 8 && e.bytes().all(|b| b.is_ascii_alphanumeric()))
        .unwrap_or("dat");
    let base = PathBuf::from(String::from_utf8_lossy(cache_dir).into_owned());
    base.join("_wonHTTPCache").join(format!("{h:016x}.{ext}"))
}

#[derive(Default)]
struct SharedState {
    scheme: Vec<u8>,
    host: Vec<u8>,
    remote_path: Vec<u8>,
    local_path: Vec<u8>,
    cache_dir: Vec<u8>,
    proxy_override: Vec<u8>,
    binary_file: bool,
    close_connection: bool,
    do_range_resume: bool,
    auto_redirect: bool,
    only_send: bool,
    only_recv: bool,
    redirect_host: Vec<u8>,
    redirect_path: Vec<u8>,
    last_modified: i64,
    entity_tag: Vec<u8>,
    content_type: Vec<u8>,
    content_length: u32,
    content: Option<Vec<u8>>,
    http_status: i32,
    content_is_new: bool,
    num_redirects: i32,
    chunk_size: u32,
}

impl SharedState {
    fn init() -> Self {
        Self {
            scheme: b"http".to_vec(),
            binary_file: true,
            close_connection: true,
            do_range_resume: true,
            auto_redirect: true,
            ..Default::default()
        }
    }

    fn apply_outcome(&mut self, out: HttpGetOutcome) {
        self.http_status = out.http_status;
        self.content_type = out.content_type;
        self.content_length = out.content_length;
        self.last_modified = out.last_modified;
        self.content_is_new = out.content_is_new;
        self.content = out.content;
        self.num_redirects = out.num_redirects;
        self.redirect_host = out.redirect_host;
        self.redirect_path = out.redirect_path;
        self.entity_tag = out.entity_tag;
    }

    fn build_request(&mut self, timeout_ms: u32, on_progress: Option<ProgressCallback>) -> HttpGetRequest {
        let url = build_url(&self.scheme, &self.host, &self.remote_path);
        if self.local_path.is_empty() && !self.cache_dir.is_empty() {
            let derived = derive_cache_path(&self.cache_dir, &url);
            self.local_path = derived.to_string_lossy().as_bytes().to_vec();
        }
        let local_path = if self.local_path.is_empty() {
            None
        } else {
            Some(PathBuf::from(String::from_utf8_lossy(&self.local_path).into_owned()))
        };
        let proxy_bytes =
            if !self.proxy_override.is_empty() { self.proxy_override.clone() } else { crate::hostnative::proxy_host() };
        let proxy =
            if proxy_bytes.is_empty() { None } else { Some(String::from_utf8_lossy(&proxy_bytes).into_owned()) };
        let timeout = if timeout_ms == FOREVER || timeout_ms == 0 {
            None
        } else {
            Some(Duration::from_millis(u64::from(timeout_ms)))
        };
        HttpGetRequest {
            url,
            local_path,
            proxy,
            do_range_resume: self.do_range_resume,
            auto_redirect: self.auto_redirect,
            max_redirects: MAX_REDIRECTS,
            timeout,
            on_progress,
        }
    }
}

/// The `HTTPGetOp` plan on `Host<HttpGet>`.
pub(crate) struct HttpGet {
    shared: Arc<Mutex<SharedState>>,
    socket: Obj,
    chunk_completion: Obj,
    task: Option<tokio::task::AbortHandle>,
}

impl HttpGet {
    pub(crate) fn new(host: &[u8], path: &[u8]) -> Self {
        let mut s = SharedState::init();
        s.host = host.to_vec();
        s.remote_path = path.to_vec();
        Self { shared: Arc::new(Mutex::new(s)), socket: Obj::none(), chunk_completion: Obj::none(), task: None }
    }

    pub(crate) fn from_url(url: &[u8]) -> Self {
        let (scheme, host, path) = split_url(url);
        let mut s = SharedState::init();
        s.scheme = scheme;
        s.host = host;
        s.remote_path = path;
        Self { shared: Arc::new(Mutex::new(s)), socket: Obj::none(), chunk_completion: Obj::none(), task: None }
    }

    fn lock_shared(&self) -> std::sync::MutexGuard<'_, SharedState> {
        self.shared.lock().unwrap_or_else(|e| e.into_inner())
    }
}

type H = Host<HttpGet>;

fn make_chunk_progress(comp: Obj, op_ptr: *mut c_void, chunk_size: u32) -> Option<ProgressCallback> {
    if comp.is_none() || op_ptr.is_null() {
        return None;
    }
    let comp_hold = Arc::new(cppcore::hold(comp.ptr()));
    let op_hold = Arc::new(cppcore::hold(op_ptr));
    let last_notified = Arc::new(Mutex::new(0u64));
    let step = u64::from(chunk_size);
    Some(Arc::new(move |received: u64, _total: Option<u64>| {
        let mut last = last_notified.lock().unwrap_or_else(|e| e.into_inner());
        if step == 0 || received.saturating_sub(*last) >= step {
            *last = received;
            drop(last);
            // SAFETY: comp_hold and op_hold hold valid references for the callback duration
            unsafe { cppcore::n_completion_call(comp_hold.get(), op_hold.get()) };
        }
    }))
}

impl Plan for HttpGet {
    fn run(h: &H) {
        let timeout_ms = h.time_left();
        let own = h.own();
        let op_ptr = own.op as *mut c_void;
        let (shared, chunk_comp, chunk_size) = {
            let s = h.st();
            let cs = s.lock_shared().chunk_size;
            (s.shared.clone(), s.chunk_completion, cs)
        };
        let on_progress = make_chunk_progress(chunk_comp, op_ptr, chunk_size);
        let req = shared.lock().unwrap_or_else(|e| e.into_inner()).build_request(timeout_ms, on_progress);

        if h.is_async() && !op_ptr.is_null() {
            let held: Hold = cppcore::hold(op_ptr);
            let handle = crate::runtime::spawn(async move {
                let out = execute_get(req).await;
                let status = out.won_status;
                shared.lock().unwrap_or_else(|e| e.into_inner()).apply_outcome(out);
                if let Some(op) = cppcore::op(held.get()) {
                    op.finish(i64::from(status));
                }
            });
            h.st().task = Some(handle.abort_handle());
            return;
        }

        // Blocking mode (or unbound test host): run synchronously on the WON Tokio runtime.
        let out = crate::runtime::block_on(execute_get(req));
        let status = out.won_status;
        shared.lock().unwrap_or_else(|e| e.into_inner()).apply_outcome(out);
        h.finish(status);
    }

    fn callback(_h: &H, _id: i32, _op: Obj) -> bool {
        false
    }

    fn cleanup(h: &H) {
        if let Some(task) = h.st().task.take() {
            task.abort();
        }
        h.base_cleanup();
    }

    fn num(&self, which: i32, _index: i64) -> i64 {
        if which == EE_WON_HTTPGET_SOCKET {
            return self.socket.0 as i64;
        }
        let s = self.lock_shared();
        match which {
            EE_WON_HTTPGET_REDIRECTS => i64::from(s.num_redirects),
            EE_WON_HTTPGET_LAST_MODIFIED => s.last_modified,
            EE_WON_HTTPGET_STATUS => i64::from(s.http_status),
            EE_WON_HTTPGET_IS_NEW => i64::from(s.content_is_new),
            EE_WON_HTTPGET_CONTENT_LENGTH => i64::from(s.content_length),
            EE_WON_HTTPGET_ONLY_SEND => i64::from(s.only_send),
            EE_WON_HTTPGET_ONLY_RECV => i64::from(s.only_recv),
            _ => 0,
        }
    }

    fn bytes(&self, which: i32, _index: i64) -> Option<Vec<u8>> {
        let s = self.lock_shared();
        match which {
            EE_WON_HTTPGET_LOCAL_PATH => Some(s.local_path.clone()),
            EE_WON_HTTPGET_HOST => Some(s.host.clone()),
            EE_WON_HTTPGET_REMOTE_PATH => Some(s.remote_path.clone()),
            EE_WON_HTTPGET_CONTENT_TYPE => Some(s.content_type.clone()),
            EE_WON_HTTPGET_CONTENT => s.content.clone(),
            EE_WON_HTTPGET_REDIRECT_HOST => Some(s.redirect_host.clone()),
            EE_WON_HTTPGET_REDIRECT_PATH => Some(s.redirect_path.clone()),
            EE_WON_HTTPGET_PROXY => Some(s.proxy_override.clone()),
            _ => None,
        }
    }

    fn set(h: &H, which: i32, v: &SetValue) {
        match which {
            EE_WON_HTTPGET_LOCAL_PATH => h.st().lock_shared().local_path = v.data.to_vec(),
            EE_WON_HTTPGET_CACHE => {
                if !v.data.is_empty() {
                    h.st().lock_shared().cache_dir = v.data.to_vec();
                }
            }
            EE_WON_HTTPGET_BINARY => h.st().lock_shared().binary_file = v.num != 0,
            EE_WON_HTTPGET_MODE => {
                let st = h.st();
                let mut s = st.lock_shared();
                s.only_send = v.num == 0;
                s.only_recv = v.num == 2;
            }
            EE_WON_HTTPGET_RANGE_RESUME => h.st().lock_shared().do_range_resume = v.num != 0,
            EE_WON_HTTPGET_CLOSE => h.st().lock_shared().close_connection = v.num != 0,
            EE_WON_HTTPGET_SOCKET => {
                h.add_ref(v.obj);
                h.replace(|s| &mut s.socket, v.obj);
            }
            EE_WON_HTTPGET_CHUNK => {
                h.add_ref(v.obj);
                h.replace(|s| &mut s.chunk_completion, v.obj);
                h.st().lock_shared().chunk_size = v.num as u32;
            }
            EE_WON_HTTPGET_REDIRECTS => h.st().lock_shared().num_redirects = v.num as i32,
            EE_WON_HTTPGET_LAST_MODIFIED => h.st().lock_shared().last_modified = v.num,
            EE_WON_HTTPGET_PROXY => h.st().lock_shared().proxy_override = v.data.to_vec(),
            EE_WON_HTTPGET_AUTO_REDIRECT => h.st().lock_shared().auto_redirect = v.num != 0,
            _ => {}
        }
    }

    fn describe(&self) -> String {
        let s = self.lock_shared();
        let x = hostop::hex;
        format!(
            "host {} path {} local {} proxy {} redir {}{} tag {} type {} st {} redirects {}",
            x(&s.host),
            x(&s.remote_path),
            x(&s.local_path),
            x(&s.proxy_override),
            x(&s.redirect_host),
            x(&s.redirect_path),
            x(&s.entity_tag),
            x(&s.content_type),
            s.http_status,
            s.num_redirects
        )
    }

    fn take_objects(&mut self) -> Vec<Obj> {
        if let Some(task) = self.task.take() {
            task.abort();
        }
        [std::mem::take(&mut self.socket), std::mem::take(&mut self.chunk_completion)]
            .into_iter()
            .filter(|o| !o.is_none())
            .collect()
    }
}

/// `new HTTPGetOp(host, path)`: the Rust op a `RustServerOp` runs.
///
/// # Safety
/// The texts hold their lengths' bytes.
pub unsafe fn ee_won_httpget_new(
    host: *const u8,
    host_len: usize,
    path: *const u8,
    path_len: usize,
) -> *mut EeWonHostOp {
    // SAFETY: the contract
    let (h, p) = unsafe { (crate::ffi::bytes(host, host_len), crate::ffi::bytes(path, path_len)) };
    EeWonHostOp::boxed(HttpGet::new(h, p))
}

/// `new HTTPGetOp(url)`: the Rust op a `RustServerOp` runs.
///
/// # Safety
/// `url` holds `len` bytes.
pub unsafe fn ee_won_httpget_new_url(url: *const u8, len: usize) -> *mut EeWonHostOp {
    // SAFETY: the contract
    EeWonHostOp::boxed(HttpGet::from_url(unsafe { crate::ffi::bytes(url, len) }))
}

/// `RustServerOp::NewHttpGet(host, path)`: [`ee_won_httpget_new`] + reads `_wonwebproxy.txt` once per process.
///
/// # Safety
/// As [`ee_won_httpget_new`].
pub unsafe fn ee_won_httpget_open(
    host: *const u8,
    host_len: usize,
    path: *const u8,
    path_len: usize,
) -> *mut EeWonHostOp {
    // SAFETY: the contract
    let op = unsafe { ee_won_httpget_new(host, host_len, path, path_len) };
    crate::hostnative::read_proxy_file(&crate::hostnative::file_directory());
    op
}

/// `RustServerOp::NewHttpGet(url)`, as [`ee_won_httpget_open`].
///
/// # Safety
/// `url` holds `len` bytes.
pub unsafe fn ee_won_httpget_open_url(url: *const u8, len: usize) -> *mut EeWonHostOp {
    // SAFETY: the contract
    let op = unsafe { ee_won_httpget_new_url(url, len) };
    crate::hostnative::read_proxy_file(&crate::hostnative::file_directory());
    op
}

/// Keeps `unix_to_system_time` tested and available for callers.
#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn constructors_split_url_and_set_defaults() {
        let g = HttpGet::from_url(b"http://www.sierra.com/motd/sys/motd.txt");
        {
            let s = g.lock_shared();
            assert_eq!(s.scheme, b"http");
            assert_eq!(s.host, b"www.sierra.com");
            assert_eq!(s.remote_path, b"/motd/sys/motd.txt");
            assert!(s.binary_file && s.close_connection && s.do_range_resume && s.auto_redirect);
            assert!(!s.only_send && !s.only_recv && !s.content_is_new);
        }
        let g = HttpGet::from_url(b"https://example.com/a");
        {
            let s = g.lock_shared();
            assert_eq!(s.scheme, b"https");
            assert_eq!(s.host, b"example.com");
            assert_eq!(s.remote_path, b"/a");
        }
        let g = HttpGet::from_url(b"onlyhost");
        {
            let s = g.lock_shared();
            assert_eq!(s.host, b"onlyhost");
            assert_eq!(s.remote_path, b"/");
        }
    }

    #[test]
    fn url_kind_classifies_schemes() {
        assert_eq!(url_kind(b"http://example.com/a"), EE_WON_URL_HTTP);
        assert_eq!(url_kind(b"HTTPS://example.com/a"), EE_WON_URL_HTTP);
        assert_eq!(url_kind(b"ftp://host/file"), EE_WON_URL_FTP);
        assert_eq!(url_kind(b"file:///tmp/a.html"), EE_WON_URL_FILE);
        assert_eq!(url_kind(b"local/path.html"), EE_WON_URL_FILE);
        assert_eq!(url_kind(b"gopher://old/"), EE_WON_URL_NONE);
    }

    #[test]
    fn setters_and_results_by_number() {
        let h = Host::new(HttpGet::new(b"h", b"/p"));
        let v = |num: i64, data: &'static [u8]| SetValue { num, data, addr: [0; 6], obj: Obj::none() };
        HttpGet::set(&h, EE_WON_HTTPGET_MODE, &v(0, b""));
        assert_eq!(h.st().num(EE_WON_HTTPGET_ONLY_SEND, 0), 1);
        HttpGet::set(&h, EE_WON_HTTPGET_MODE, &v(2, b""));
        let send = h.st().num(EE_WON_HTTPGET_ONLY_SEND, 0);
        let recv = h.st().num(EE_WON_HTTPGET_ONLY_RECV, 0);
        assert_eq!((send, recv), (0, 1));
        HttpGet::set(&h, EE_WON_HTTPGET_LOCAL_PATH, &v(0, b"x.txt"));
        assert_eq!(h.st().bytes(EE_WON_HTTPGET_LOCAL_PATH, 0).unwrap(), b"x.txt");
        assert_eq!(h.st().bytes(EE_WON_HTTPGET_CONTENT, 0), None);
        assert_eq!(h.st().bytes(EE_WON_HTTPGET_REMOTE_PATH, 0).unwrap(), b"/p");
        assert_eq!(sidecar_etag_path(Path::new("/tmp/motd.txt")), PathBuf::from("/tmp/motd.txt.etag"));
        assert_eq!(system_time_to_unix(UNIX_EPOCH + Duration::from_secs(1_700_000_000)), 1_700_000_000);
    }
}
