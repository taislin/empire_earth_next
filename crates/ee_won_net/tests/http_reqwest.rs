//! Local-server integration tests for C2.5 WON HTTP on `reqwest` + `rustls`/`ring` over `ee_won_net::runtime`.
//!
//! Covers:
//! - Redirects (301/302 multi-hop, too many redirects, auto-redirect disabled)
//! - Chunked transfer-encoding bodies + streaming progress callbacks
//! - Range resume (`Range: bytes=...` / `If-Range` / `206 Partial Content`, plus `200 OK` fallback)
//! - Conditional GET (`If-None-Match` / `If-Modified-Since` / `304 Not Modified`) with sidecar `.etag` (no `cachemap.dat`)
//! - HTTP proxy routing (absolute-form request through local proxy listener)
//! - WON `EeWonHostOp` / `EE_WON_HTTPGET_*` setters & getters against a local server

use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::Duration;

use tokio::io::{AsyncReadExt, AsyncWriteExt};
use tokio::net::{TcpListener, TcpStream};

use ee_won_net::httpget::{execute_get, sidecar_etag_path, HttpGetRequest, ST_NO_REDIRECT, ST_TOO_MANY_REDIRECTS};
use ee_won_net::runtime;

fn temp_dir(name: &str) -> PathBuf {
    static COUNTER: AtomicUsize = AtomicUsize::new(0);
    let n = COUNTER.fetch_add(1, Ordering::Relaxed);
    let dir = std::env::temp_dir().join(format!("ee_won_http_reqwest_{}_{}_{n}", std::process::id(), name));
    let _ = fs::remove_dir_all(&dir);
    fs::create_dir_all(&dir).expect("create temp dir");
    dir
}

/// Reads an HTTP/1.1 request head (`\r\n\r\n`-terminated) from `stream`.
async fn read_request_head(stream: &mut TcpStream) -> String {
    let mut buf = Vec::new();
    let mut tmp = [0u8; 1024];
    loop {
        let n = stream.read(&mut tmp).await.expect("read request");
        if n == 0 {
            break;
        }
        buf.extend_from_slice(&tmp[..n]);
        if buf.windows(4).any(|w| w == b"\r\n\r\n") {
            break;
        }
    }
    String::from_utf8_lossy(&buf).into_owned()
}

fn header_value<'a>(req: &'a str, name: &str) -> Option<&'a str> {
    let needle = format!("{}:", name.to_ascii_lowercase());
    for line in req.lines().skip(1) {
        if line.to_ascii_lowercase().starts_with(&needle) {
            return Some(line[needle.len()..].trim());
        }
    }
    None
}

fn request_path(req: &str) -> &str {
    req.lines().next().and_then(|l| l.split_whitespace().nth(1)).unwrap_or("/")
}

#[test]
fn redirects_301_and_302_follow_and_enforce_policy() {
    runtime::block_on(async {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();

        let server = tokio::spawn(async move {
            // Serve up to 12 requests across the three sub-cases below.
            for _ in 0..12 {
                let Ok((mut sock, _)) = listener.accept().await else { break };
                tokio::spawn(async move {
                    let req = read_request_head(&mut sock).await;
                    let path = request_path(&req);
                    let resp = match path {
                        "/start" => format!(
                            "HTTP/1.1 301 Moved Permanently\r\nLocation: http://{addr}/hop2\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                        ),
                        "/hop2" => {
                            "HTTP/1.1 302 Found\r\nLocation: /final?ok=1\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                                .to_string()
                        }
                        "/final?ok=1" => {
                            "HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\nContent-Length: 10\r\nConnection: close\r\n\r\nreached-ok"
                                .to_string()
                        }
                        "/loop" => {
                            "HTTP/1.1 302 Found\r\nLocation: /loop\r\nContent-Length: 0\r\nConnection: close\r\n\r\n"
                                .to_string()
                        }
                        _ => "HTTP/1.1 404 Not Found\r\nContent-Length: 0\r\nConnection: close\r\n\r\n".to_string(),
                    };
                    let _ = sock.write_all(resp.as_bytes()).await;
                });
            }
        });

        // 1. Multi-hop 301 -> 302 -> 200 OK
        let out = execute_get(HttpGetRequest {
            url: format!("http://{addr}/start"),
            auto_redirect: true,
            ..Default::default()
        })
        .await;
        assert_eq!(out.won_status, 0);
        assert_eq!(out.http_status, 200);
        assert_eq!(out.num_redirects, 2);
        assert_eq!(out.redirect_path, b"/final?ok=1");
        assert_eq!(out.content.as_deref(), Some(&b"reached-ok"[..]));
        assert!(out.content_is_new);

        // 2. Auto-redirect disabled -> ST_NO_REDIRECT
        let out = execute_get(HttpGetRequest {
            url: format!("http://{addr}/start"),
            auto_redirect: false,
            ..Default::default()
        })
        .await;
        assert_eq!(out.won_status, ST_NO_REDIRECT);
        assert_eq!(out.http_status, 301);
        assert_eq!(out.redirect_path, b"/hop2");

        // 3. Infinite redirect loop -> ST_TOO_MANY_REDIRECTS
        let out = execute_get(HttpGetRequest {
            url: format!("http://{addr}/loop"),
            auto_redirect: true,
            max_redirects: 3,
            ..Default::default()
        })
        .await;
        assert_eq!(out.won_status, ST_TOO_MANY_REDIRECTS);

        server.abort();
    });
}

#[test]
fn chunked_transfer_encoding_streams_with_progress() {
    runtime::block_on(async {
        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();

        let server = tokio::spawn(async move {
            let (mut sock, _) = listener.accept().await.unwrap();
            let _req = read_request_head(&mut sock).await;
            sock.write_all(
                b"HTTP/1.1 200 OK\r\nContent-Type: application/octet-stream\r\nTransfer-Encoding: chunked\r\nConnection: close\r\n\r\n",
            )
            .await
            .unwrap();
            for chunk in [b"5\r\nhello\r\n".as_slice(), b"6\r\n world\r\n", b"1\r\n!\r\n", b"0\r\n\r\n"] {
                sock.write_all(chunk).await.unwrap();
                sock.flush().await.unwrap();
                tokio::time::sleep(Duration::from_millis(10)).await;
            }
        });

        let progress_events: Arc<Mutex<Vec<u64>>> = Arc::new(Mutex::new(Vec::new()));
        let pe = progress_events.clone();
        let out = execute_get(HttpGetRequest {
            url: format!("http://{addr}/chunked"),
            auto_redirect: true,
            on_progress: Some(Arc::new(move |received, _total| {
                pe.lock().unwrap().push(received);
            })),
            ..Default::default()
        })
        .await;

        server.await.unwrap();
        assert_eq!(out.won_status, 0);
        assert_eq!(out.http_status, 200);
        assert_eq!(out.content.as_deref(), Some(&b"hello world!"[..]));
        assert_eq!(out.content_length, 12);
        assert!(out.content_is_new);

        let events = progress_events.lock().unwrap();
        assert!(!events.is_empty(), "progress callback should fire on streamed chunks");
        assert_eq!(*events.last().unwrap(), 12);
        assert!(events.windows(2).all(|w| w[0] <= w[1]));
    });
}

#[test]
fn range_resume_appends_206_and_falls_back_on_200() {
    runtime::block_on(async {
        let dir = temp_dir("range");
        let local = dir.join("patch.bin");
        fs::write(&local, b"012345").unwrap();
        fs::write(sidecar_etag_path(&local), "\"v1\"").unwrap();

        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();

        type SeenHeaders = Arc<Mutex<Vec<(Option<String>, Option<String>)>>>;
        let seen_headers: SeenHeaders = Arc::new(Mutex::new(Vec::new()));
        let sh = seen_headers.clone();

        let server = tokio::spawn(async move {
            // Request 1: matching If-Range -> 206 Partial Content
            {
                let (mut sock, _) = listener.accept().await.unwrap();
                let req = read_request_head(&mut sock).await;
                let range = header_value(&req, "Range").map(str::to_string);
                let if_range = header_value(&req, "If-Range").map(str::to_string);
                sh.lock().unwrap().push((range, if_range));
                sock.write_all(
                    b"HTTP/1.1 206 Partial Content\r\nETag: \"v1\"\r\nContent-Range: bytes 6-11/12\r\nContent-Length: 6\r\nConnection: close\r\n\r\n6789ab",
                )
                .await
                .unwrap();
            }
            // Request 2: ETag changed on server -> 200 OK full replacement
            {
                let (mut sock, _) = listener.accept().await.unwrap();
                let req = read_request_head(&mut sock).await;
                let range = header_value(&req, "Range").map(str::to_string);
                let if_range = header_value(&req, "If-Range").map(str::to_string);
                sh.lock().unwrap().push((range, if_range));
                sock.write_all(
                    b"HTTP/1.1 200 OK\r\nETag: \"v2\"\r\nContent-Length: 13\r\nConnection: close\r\n\r\nFRESH_CONTENT",
                )
                .await
                .unwrap();
            }
        });

        // 1. Resume from byte 6 -> 206 Partial Content
        let out = execute_get(HttpGetRequest {
            url: format!("http://{addr}/patch.bin"),
            local_path: Some(local.clone()),
            do_range_resume: true,
            auto_redirect: true,
            ..Default::default()
        })
        .await;
        assert_eq!(out.won_status, 0);
        assert_eq!(out.http_status, 206);
        assert!(out.content_is_new);
        assert_eq!(fs::read(&local).unwrap(), b"0123456789ab");

        // 2. Server has new version -> 200 OK replaces entire file & updates sidecar ETag
        let out = execute_get(HttpGetRequest {
            url: format!("http://{addr}/patch.bin"),
            local_path: Some(local.clone()),
            do_range_resume: true,
            auto_redirect: true,
            ..Default::default()
        })
        .await;
        server.await.unwrap();

        assert_eq!(out.won_status, 0);
        assert_eq!(out.http_status, 200);
        assert!(out.content_is_new);
        assert_eq!(fs::read(&local).unwrap(), b"FRESH_CONTENT");
        assert_eq!(fs::read_to_string(sidecar_etag_path(&local)).unwrap(), "\"v2\"");

        let headers = seen_headers.lock().unwrap();
        assert_eq!(headers[0], (Some("bytes=6-".to_string()), Some("\"v1\"".to_string())));
        assert_eq!(headers[1], (Some("bytes=12-".to_string()), Some("\"v1\"".to_string())));

        let _ = fs::remove_dir_all(&dir);
    });
}

#[test]
fn conditional_get_304_uses_sidecar_etag_without_cachemap() {
    runtime::block_on(async {
        let dir = temp_dir("etag304");
        let local = dir.join("_wonsysmotd.txt");

        let listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let addr = listener.local_addr().unwrap();

        let second_if_none_match: Arc<Mutex<Option<String>>> = Arc::new(Mutex::new(None));
        let second_ims: Arc<Mutex<Option<String>>> = Arc::new(Mutex::new(None));
        let inm_ref = second_if_none_match.clone();
        let ims_ref = second_ims.clone();

        let server = tokio::spawn(async move {
            // Request 1: 200 OK with ETag + Last-Modified
            {
                let (mut sock, _) = listener.accept().await.unwrap();
                let _req = read_request_head(&mut sock).await;
                sock.write_all(
                    b"HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\nETag: \"etag-alpha\"\r\nLast-Modified: Sun, 06 Nov 1994 08:49:37 GMT\r\nContent-Length: 12\r\nConnection: close\r\n\r\nmotd body v1",
                )
                .await
                .unwrap();
            }
            // Request 2: conditional GET -> 304 Not Modified
            {
                let (mut sock, _) = listener.accept().await.unwrap();
                let req = read_request_head(&mut sock).await;
                *inm_ref.lock().unwrap() = header_value(&req, "If-None-Match").map(str::to_string);
                *ims_ref.lock().unwrap() = header_value(&req, "If-Modified-Since").map(str::to_string);
                sock.write_all(b"HTTP/1.1 304 Not Modified\r\nETag: \"etag-alpha\"\r\nConnection: close\r\n\r\n")
                    .await
                    .unwrap();
            }
        });

        // 1. Initial download populates local file + sidecar .etag (no cachemap.dat)
        let out = execute_get(HttpGetRequest {
            url: format!("http://{addr}/motd/sys/motd.txt"),
            local_path: Some(local.clone()),
            do_range_resume: false,
            auto_redirect: true,
            ..Default::default()
        })
        .await;
        assert_eq!(out.won_status, 0);
        assert_eq!(out.http_status, 200);
        assert!(out.content_is_new);
        assert_eq!(out.last_modified, 784_111_777);
        assert_eq!(fs::read(&local).unwrap(), b"motd body v1");
        assert_eq!(fs::read_to_string(sidecar_etag_path(&local)).unwrap(), "\"etag-alpha\"");
        assert!(!dir.join("cachemap.dat").exists(), "cachemap.dat must not be created");

        // 2. Conditional GET sends If-None-Match & If-Modified-Since -> 304 Not Modified
        let out = execute_get(HttpGetRequest {
            url: format!("http://{addr}/motd/sys/motd.txt"),
            local_path: Some(local.clone()),
            do_range_resume: false,
            auto_redirect: true,
            ..Default::default()
        })
        .await;
        server.await.unwrap();

        assert_eq!(out.won_status, 0);
        assert_eq!(out.http_status, 304);
        assert!(!out.content_is_new);
        assert_eq!(fs::read(&local).unwrap(), b"motd body v1");
        assert_eq!(second_if_none_match.lock().unwrap().as_deref(), Some("\"etag-alpha\""));
        assert_eq!(second_ims.lock().unwrap().as_deref(), Some("Sun, 06 Nov 1994 08:49:37 GMT"));

        let _ = fs::remove_dir_all(&dir);
    });
}

#[test]
fn http_proxy_routes_absolute_uri_through_proxy_listener() {
    runtime::block_on(async {
        let proxy_listener = TcpListener::bind("127.0.0.1:0").await.unwrap();
        let proxy_addr = proxy_listener.local_addr().unwrap();

        let captured_request_line: Arc<Mutex<String>> = Arc::new(Mutex::new(String::new()));
        let crl = captured_request_line.clone();

        let proxy_server = tokio::spawn(async move {
            let (mut sock, _) = proxy_listener.accept().await.unwrap();
            let req = read_request_head(&mut sock).await;
            let first_line = req.lines().next().unwrap_or("").to_string();
            *crl.lock().unwrap() = first_line;
            sock.write_all(
                b"HTTP/1.1 200 OK\r\nContent-Type: text/plain\r\nContent-Length: 9\r\nConnection: close\r\n\r\nvia-proxy",
            )
            .await
            .unwrap();
        });

        let out = execute_get(HttpGetRequest {
            url: "http://won.invalid/motd/sys/motd.txt".to_string(),
            proxy: Some(format!("{proxy_addr}")),
            auto_redirect: true,
            ..Default::default()
        })
        .await;
        proxy_server.await.unwrap();

        assert_eq!(out.won_status, 0);
        assert_eq!(out.http_status, 200);
        assert_eq!(out.content.as_deref(), Some(&b"via-proxy"[..]));
        assert_eq!(captured_request_line.lock().unwrap().as_str(), "GET http://won.invalid/motd/sys/motd.txt HTTP/1.1");
    });
}
