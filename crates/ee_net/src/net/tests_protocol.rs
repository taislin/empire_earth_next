//! NEProtocol (`ffi_protocol.rs`) over a stand-in plug-in: each call is a line of the log with its
//! arguments, answered from a script.

use std::sync::Mutex;

use crate::net::ffi_protocol::*;

/// The stand-in plug-in (the names `ffi_protocol` calls under `cfg(test)`)
pub mod stub {
    use std::sync::Mutex;

    pub static LOG: Mutex<Vec<String>> = Mutex::new(Vec::new());
    /// the next answers (0 when none is left)
    pub static ANSWERS: Mutex<Vec<i32>> = Mutex::new(Vec::new());
    /// the handle a successful open writes
    pub const NEW: usize = 0x5000;

    fn log(s: String) {
        LOG.lock().unwrap().push(s);
    }
    fn answer() -> i32 {
        let mut a = ANSWERS.lock().unwrap();
        if a.is_empty() {
            0
        } else {
            a.remove(0)
        }
    }
    fn open() -> (i32, usize) {
        (answer(), NEW)
    }
    fn text(b: &[u8]) -> String {
        String::from_utf8_lossy(b).into_owned()
    }

    pub fn set_runtime(_: crate::runtime::NetHandle) {}
    pub fn activate() -> i32 {
        log("activate".into());
        answer()
    }
    pub fn deactivate() -> i32 {
        log("deactivate".into());
        answer()
    }
    pub fn is_valid() -> bool {
        log("is_valid".into());
        answer() == 0
    }
    pub fn get_status() -> i32 {
        log("status".into());
        answer()
    }
    pub fn accept(server: usize) -> (i32, usize) {
        log(format!("accept {server:x}"));
        open()
    }
    pub fn accept_for_xfer(server: usize) -> (i32, usize) {
        log(format!("accept_for_xfer {server:x}"));
        open()
    }
    pub fn allow_new_connections(server: usize, allow: bool) {
        log(format!("allow {server:x} {allow}"));
    }
    pub fn close_connection(connection: usize) -> i32 {
        log(format!("close_connection {connection:x}"));
        answer()
    }
    pub fn close_server(server: usize) -> i32 {
        log(format!("close_server {server:x}"));
        answer()
    }
    #[allow(clippy::too_many_arguments)]
    pub fn connect(name: &[u8], host: &[u8], address: &[u8], kind: i32, event: usize, adapter: u32) -> (i32, usize) {
        log(format!("connect {} {} {} {kind} {event:x} {adapter}", text(name), text(host), text(address)));
        open()
    }
    pub fn connect_for_xfer(host: usize, mode: i32, event: usize) -> (i32, usize) {
        log(format!("connect_for_xfer {host:x} {mode} {event:x}"));
        open()
    }
    pub fn get_client_address(server: usize, index: u32) -> (i32, Vec<u8>) {
        log(format!("client_address {server:x} {index}"));
        (answer(), b"addr".to_vec())
    }
    pub fn get_detected_game(index: u32) -> Option<ee_net_tcp::plugin::DetectedGame> {
        log(format!("detected_game {index}"));
        if answer() == 0 {
            Some(ee_net_tcp::plugin::DetectedGame {
                name: b"n".to_vec(),
                host: b"h".to_vec(),
                address: b"a".to_vec(),
                datagram_address: ee_net_tcp::host::SockAddr::default(),
                stream_address: ee_net_tcp::host::SockAddr::default(),
            })
        } else {
            None
        }
    }
    pub fn get_detected_game_count() -> u32 {
        log("detected_game_count".into());
        answer() as u32
    }
    pub fn get_local_address(adapter: u32) -> Vec<u8> {
        log(format!("local_address {adapter}"));
        b"local".to_vec()
    }
    pub fn enumerate_adapters() -> Vec<Vec<u8>> {
        log("adapters".into());
        vec![b"one".to_vec(), b"two".to_vec()]
    }
    pub fn is_alive(connection: usize) -> bool {
        log(format!("is_alive {connection:x}"));
        answer() != 0
    }
    #[allow(clippy::too_many_arguments)]
    pub fn publish(
        name: &[u8],
        address: &[u8],
        flags: u32,
        data_event: usize,
        listen_event: usize,
        accept_event: usize,
        flag55: bool,
        announce: bool,
        adapter: u32,
    ) -> (i32, usize) {
        log(format!(
            "publish {} {} {flags} {data_event:x} {listen_event:x} {accept_event:x} {flag55} {announce} {adapter}",
            text(name),
            text(address),
        ));
        open()
    }
    fn fill_receive(buffer: &mut [u8], received: &mut u32) -> i32 {
        let r = answer();
        let n = (answer() as usize).min(buffer.len());
        for (i, b) in buffer.iter_mut().take(n).enumerate() {
            *b = i as u8;
        }
        *received = n as u32;
        r
    }
    pub fn receive(connection: usize, buffer: &mut [u8], received: &mut u32) -> i32 {
        log(format!("receive {connection:x} {} {}", buffer.len(), *received));
        fill_receive(buffer, received)
    }
    pub fn receive_from(server: usize, buffer: &mut [u8], received: &mut u32, index: &mut u32) -> i32 {
        log(format!("receive_from {server:x} {} {} {}", buffer.len(), *received, *index));
        *index = 5;
        fill_receive(buffer, received)
    }
    pub fn reset_client_connection(server: usize, index: u32) {
        log(format!("reset_client {server:x} {index}"));
    }
    pub fn reset_xfer(server: usize) {
        log(format!("reset_xfer {server:x}"));
    }
    pub fn search_for_game(name: &[u8], start: bool) -> i32 {
        log(format!("search {} {start}", text(name)));
        answer()
    }
    pub fn send(connection: usize, data: &mut [u8]) -> i32 {
        log(format!("send {connection:x} {:?}", data));
        answer()
    }
    pub fn send_single(host: &[u8], port: u32, data: &[u8]) -> i32 {
        log(format!("send_single {} {port} {}", text(host), data.len()));
        answer()
    }
    pub fn send_to(server: usize, index: u32, data: &mut [u8]) -> i32 {
        log(format!("send_to {server:x} {index} {:?}", data));
        answer()
    }
    pub fn xfer_receive(buffer: &mut [u8], received: &mut u32) -> i32 {
        log(format!("xfer_receive {} {}", buffer.len(), *received));
        fill_receive(buffer, received)
    }
    pub fn xfer_send_to(server: usize, index: u32, data: &[u8]) -> i32 {
        log(format!("xfer_send_to {server:x} {index} {}", data.len()));
        answer()
    }
    /// an event is its own handle + 1 here
    pub fn event_handle(event: usize) -> usize {
        event + 1
    }
}

/// one test at a time: the stand-in's log and answers and the registry are global
static SERIAL: Mutex<()> = Mutex::new(());

fn script(answers: &[i32]) -> std::sync::MutexGuard<'static, ()> {
    let g = SERIAL.lock().unwrap_or_else(|e| e.into_inner());
    stub::LOG.lock().unwrap().clear();
    *stub::ANSWERS.lock().unwrap() = answers.to_vec();
    g
}

fn log() -> Vec<String> {
    std::mem::take(&mut *stub::LOG.lock().unwrap())
}

#[test]
fn the_registry_and_initialize() {
    let g = script(&[0, 0, 0, 0]);
    assert_eq!(ee_net_pr_count(), 0);
    // valid: kept
    assert_eq!(ee_net_pr_initialize(), 0);
    assert_eq!(ee_net_pr_count(), 1);
    let mut p = 0;
    assert_eq!(ee_net_pr_get(0, &mut p), 0);
    assert_ne!(p, 0);
    let mut q = 7usize;
    assert_eq!(ee_net_pr_get(1, &mut q), 0xa);
    assert_eq!(q, 7, "past the end leaves the out argument");
    ee_net_pr_shutdown();
    assert_eq!(ee_net_pr_count(), 0);
    assert_eq!(log(), ["activate", "is_valid", "is_valid", "deactivate"]);
    // NEInitialize: the same through the shutdown list's registration; the hook frees the protocol
    assert_eq!(ee_net_initialize(), 0);
    assert_eq!(ee_net_pr_count(), 1);
    ee_net_pr_shutdown();
    assert_eq!(ee_net_pr_count(), 0);
    assert_eq!(log(), ["activate", "is_valid", "is_valid", "deactivate"]);
    // not valid: freed again (deactivate skipped while not valid), no protocol
    drop(g);
    let _g = script(&[0, 1, 1]);
    assert_eq!(ee_net_pr_initialize(), 3);
    assert_eq!(ee_net_pr_count(), 0);
    assert_eq!(log(), ["activate", "is_valid", "is_valid"]);
    assert_eq!(ee_net_pr_name(), b"TCP/IP Protocol");
    assert_eq!(ee_net_pr_type(), 1);
}

#[test]
fn opens_hand_on_the_handle_only_on_success() {
    let _g = script(&[0]);
    let p = ee_net_pr_new();
    log();
    let ev = 0x40;
    let mut out = 7usize;
    assert_eq!(ee_net_pr_connect(p, b"n", b"h", b"a", 2, ev, &mut out, 900), 0);
    assert_eq!(out, stub::NEW);
    *stub::ANSWERS.lock().unwrap() = vec![6, 0, 7, 9];
    assert_eq!(ee_net_pr_connect(p, b"n", b"h", b"a", 2, ev, &mut out, 900), 6);
    assert_eq!(out, 0);
    let mut c = 0;
    assert_eq!(ee_net_pr_accept(p, 0x77, false, &mut c), 0);
    assert_eq!(c, stub::NEW);
    assert_eq!(ee_net_pr_accept(p, 0x77, true, &mut c), 7);
    assert_eq!(c, 0);
    assert_eq!(ee_net_pr_connect_for_xfer(p, 0x88, 1, ev, &mut c), 9);
    assert_eq!(c, 0);
    let events = [0x10, 0x20, 0x30];
    assert_eq!(ee_net_pr_publish(p, b"EEService", b"me", 2, events, &mut c, true, false, 3), 0);
    assert_eq!(c, stub::NEW);
    assert_eq!(
        log(),
        [
            "connect n h a 2 41 900",
            "connect n h a 2 41 900",
            "accept 77",
            "accept_for_xfer 77",
            "connect_for_xfer 88 1 41",
            "publish EEService me 2 11 21 31 true false 3"
        ]
    );
    ee_net_pr_free(p);
}

#[test]
fn the_counters_add_what_moved() {
    let _g = script(&[0]);
    let p = ee_net_pr_new();
    log();
    let mut data = [1u8, 2, 3];
    *stub::ANSWERS.lock().unwrap() = vec![4, 0, 0, 5, 3, 0, 9, 2];
    assert_eq!(ee_net_pr_send(p, 0x11, &mut data), 4, "counted even when it failed");
    assert_eq!(ee_net_pr_send_to(p, 0x2, false, 3, &mut data[..2]), 0);
    assert_eq!(ee_net_pr_send_to(p, 0x2, true, 3, &mut data[..1]), 0);
    assert_eq!(ee_net_pr_send_single(p, b"host", 0x1234, &data), 5);
    assert_eq!(ee_net_pr_bytes(p, true), 9);
    let mut buf = [0u8; 8];
    let mut got = 1u32;
    assert_eq!(ee_net_pr_receive(p, 0x3, &mut buf, &mut got), 3);
    assert_eq!(got, 0);
    let mut index = 0;
    assert_eq!(ee_net_pr_receive_from(p, 0x4, &mut buf, &mut got, &mut index), 9);
    assert_eq!((got, index), (2, 5));
    *stub::ANSWERS.lock().unwrap() = vec![0, 6];
    assert_eq!(ee_net_pr_xfer_receive(p, &mut buf[..4], &mut got), 0);
    assert_eq!(got, 4);
    assert_eq!(ee_net_pr_bytes(p, false), 6);
    assert_eq!(
        log(),
        [
            "send 11 [1, 2, 3]",
            "send_to 2 3 [1, 2]",
            "xfer_send_to 2 3 1",
            "send_single host 4660 3",
            "receive 3 8 1",
            "receive_from 4 8 0 0",
            "xfer_receive 4 2"
        ]
    );
    ee_net_pr_free(p);
}

#[test]
fn the_rest_forward() {
    let _g = script(&[0]);
    let p = ee_net_pr_new();
    log();
    *stub::ANSWERS.lock().unwrap() = vec![2, 0, 3, 4, 1, 5, 6];
    let (r, addr) = ee_net_pr_client_address(p, 0x9, 2);
    assert_eq!(r, 2);
    let (r, g) = ee_net_pr_detected_game(p, 1);
    assert_eq!(r, 0);
    let (gn, gh, ga) = g.unwrap();
    assert_eq!(ee_net_pr_detected_game_count(p), 3);
    let local = ee_net_pr_local_address(p, 1);
    let adapters = ee_net_pr_enumerate_adapters(p);
    assert_eq!(adapters.len(), 2);
    assert_eq!(ee_net_pr_status(p), 4);
    assert!(ee_net_pr_is_alive(p, 0xa));
    assert_eq!(ee_net_pr_search_for_game(p, b"EEService", true), 5);
    ee_net_pr_allow_new_connections(p, 0xb, false);
    ee_net_pr_reset(p, 0xb, false, 4);
    ee_net_pr_reset(p, 0xb, true, 0);
    assert_eq!(ee_net_pr_close(p, 0xc, false), 6);
    assert_eq!(ee_net_pr_close(p, 0xd, true), 0);
    assert_eq!(addr, b"addr");
    assert_eq!((gn, gh, ga), (b"n".to_vec(), b"h".to_vec(), b"a".to_vec()));
    assert_eq!(local, b"local");
    assert_eq!(adapters, vec![b"one".to_vec(), b"two".to_vec()]);
    assert_eq!(
        log(),
        [
            "client_address 9 2",
            "detected_game 1",
            "detected_game_count",
            "local_address 1",
            "adapters",
            "status",
            "is_alive a",
            "search EEService true",
            "allow b false",
            "reset_client b 4",
            "reset_xfer b",
            "close_connection c",
            "close_server d"
        ]
    );
    assert_eq!(ee_net_pr_bytes(p, true) + ee_net_pr_bytes(p, false), 0);
    ee_net_pr_free(p);
}
