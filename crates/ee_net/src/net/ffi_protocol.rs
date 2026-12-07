//! `NEProtocol` whole (the original NEProtocol.cpp, LLE 0x1004440f..0x10044c71):
//! the game's one network protocol, TCP/IP, over its plug-in (`ee_net_tcp` via `tcp_host`),
//! with the registry of protocols and the traffic counters.

use std::sync::atomic::{AtomicU32, Ordering::SeqCst};
use std::sync::{Arc, Mutex};

#[cfg(not(test))]
mod sys {
    pub use crate::net::tokio_host::{
        accept, accept_for_xfer, activate, allow_new_connections, close_connection, close_server, connect,
        connect_for_xfer, deactivate, enumerate_adapters, get_client_address, get_detected_game,
        get_detected_game_count, get_local_address, get_status, is_alive, is_valid, publish, receive, receive_from,
        reset_client_connection, reset_xfer, search_for_game, send, send_single, send_to, set_runtime, xfer_receive,
        xfer_send_to,
    };
    /// Passes the safe `ee_base::ts::safe` event slot ID directly to `tokio_host` (no raw `PlatEvent` pointer).
    pub fn event_handle(event: usize) -> usize {
        event
    }
}

#[cfg(test)]
use crate::net::tests_protocol::stub as sys;

/// `kErrorOK`, `kErrorNotFound`, `kErrorBeyondEnd`
const ERROR_OK: i32 = 0;
const ERROR_NOT_FOUND: i32 = 3;
const ERROR_BEYOND_END: i32 = 0xa;

/// The protocol's name (`GetName`) and type (`GetProtocolType`)
const NAME: &[u8] = b"TCP/IP Protocol";
const PROTOCOL_TYPE: u32 = 1;

/// A protocol: the traffic counters (`mBytesSent`, `mBytesReceived`) and optional tokio runtime handle.
pub struct EeNetProtocol {
    sent: AtomicU32,
    received: AtomicU32,
    runtime: Option<crate::runtime::NetHandle>,
}

/// Safe handle table for live `EeNetProtocol` instances (1-based `usize` handles).
static PROTOCOL_TABLE: Mutex<Vec<Option<Arc<EeNetProtocol>>>> = Mutex::new(Vec::new());

/// The registered protocols (`NEProtocol::sProtocols`), as handles.
static PROTOCOLS: Mutex<Vec<usize>> = Mutex::new(Vec::new());

fn registry() -> std::sync::MutexGuard<'static, Vec<usize>> {
    PROTOCOLS.lock().unwrap_or_else(|e| e.into_inner())
}

fn alloc_protocol(p: Arc<EeNetProtocol>) -> usize {
    let mut t = PROTOCOL_TABLE.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(i) = t.iter().position(Option::is_none) {
        t[i] = Some(p);
        i + 1
    } else {
        t.push(Some(p));
        t.len()
    }
}

fn get_protocol(h: usize) -> Option<Arc<EeNetProtocol>> {
    let idx = h.checked_sub(1)?;
    PROTOCOL_TABLE.lock().unwrap_or_else(|e| e.into_inner()).get(idx).and_then(|s| s.clone())
}

fn free_protocol(h: usize) {
    if let Some(idx) = h.checked_sub(1) {
        if let Some(slot) = PROTOCOL_TABLE.lock().unwrap_or_else(|e| e.into_inner()).get_mut(idx) {
            *slot = None;
        }
    }
}

fn opened(result: i32, handle: usize) -> (i32, usize) {
    (result, if result == ERROR_OK { handle } else { 0 })
}

fn add(p: usize, sent: bool, n: u32) {
    if let Some(proto) = get_protocol(p) {
        let c = if sent { &proto.sent } else { &proto.received };
        c.fetch_add(n, SeqCst);
    }
}

/// The constructor: registers the protocol and activates its plug-in.
pub fn ee_net_pr_new() -> usize {
    pr_new_inner(None)
}

fn pr_new_inner(runtime: Option<crate::runtime::NetHandle>) -> usize {
    if let Some(ref handle) = runtime {
        sys::set_runtime(handle.clone());
    }
    let h = alloc_protocol(Arc::new(EeNetProtocol { sent: AtomicU32::new(0), received: AtomicU32::new(0), runtime }));
    registry().push(h);
    sys::activate();
    h
}

/// Returns the [`crate::runtime::NetHandle`] attached to protocol `p`, if initialized with one.
pub fn protocol_runtime(p: usize) -> Option<crate::runtime::NetHandle> {
    get_protocol(p).and_then(|proto| proto.runtime.clone())
}

/// The destructor: deactivates the plug-in while it is valid and unregisters the protocol.
pub fn ee_net_pr_free(p: usize) {
    if sys::is_valid() {
        sys::deactivate();
    }
    registry().retain(|&q| q != p);
    free_protocol(p);
}

/// `NEInitialize`'s protocols (after its shutdown hook): TCP/IP, freed again when its plug-in is not usable ->
/// kErrorOK, or kErrorNotFound for no protocol.
pub fn ee_net_pr_initialize() -> i32 {
    pr_initialize_inner(None)
}

fn pr_initialize_inner(runtime: Option<crate::runtime::NetHandle>) -> i32 {
    let p = pr_new_inner(runtime);
    if !sys::is_valid() {
        ee_net_pr_free(p);
    }
    if ee_net_pr_count() > 0 {
        ERROR_OK
    } else {
        ERROR_NOT_FOUND
    }
}

extern "C" fn protocol_shutdown_hook(_forced: bool) {
    ee_net_pr_shutdown();
}

/// `NEInitialize`: the shutdown hook (`NEShutdown`) on the engine's shutdown list, then the protocols; the list's
/// error if it refuses.
pub fn ee_net_initialize() -> i32 {
    match ee_base::util::ee_util_register_shutdown(protocol_shutdown_hook) {
        0 => pr_initialize_inner(None),
        e => e as _,
    }
}

/// Like [`ee_net_initialize`], passing `runtime` into the protocol created during network startup (C2.1).
pub fn initialize_with_runtime(runtime: crate::runtime::NetHandle) -> i32 {
    match ee_base::util::ee_util_register_shutdown(protocol_shutdown_hook) {
        0 => pr_initialize_inner(Some(runtime)),
        e => e as _,
    }
}

/// `NEShutdown`: every registered protocol freed.
pub fn ee_net_pr_shutdown() {
    loop {
        let first = registry().first().copied();
        match first {
            Some(p) => ee_net_pr_free(p),
            None => break,
        }
    }
}

/// `NEProtocol::GetCount()`
pub fn ee_net_pr_count() -> u32 {
    registry().len() as u32
}

/// `NEProtocol::GetProtocol(index, out)`: kErrorBeyondEnd (out unchanged) past the last.
pub fn ee_net_pr_get(index: u32, out: &mut usize) -> i32 {
    match registry().get(index as usize) {
        Some(&p) => {
            *out = p;
            ERROR_OK
        }
        None => ERROR_BEYOND_END,
    }
}

/// `GetName()`
pub fn ee_net_pr_name() -> &'static [u8] {
    NAME
}

/// `GetProtocolType()`
pub fn ee_net_pr_type() -> u32 {
    PROTOCOL_TYPE
}

/// `GetBytesSent()` (`sent`) or `GetBytesReceived()`
pub fn ee_net_pr_bytes(p: usize, sent: bool) -> u32 {
    get_protocol(p).map_or(0, |proto| if sent { proto.sent.load(SeqCst) } else { proto.received.load(SeqCst) })
}

/// `Accept(server, out)` / `AcceptForXfer(server, out)` (`xfer`): the new connection's handle, 0 on failure.
pub fn ee_net_pr_accept(_p: usize, server: usize, xfer: bool, out: &mut usize) -> i32 {
    let (r, new) = if xfer { sys::accept_for_xfer(server) } else { sys::accept(server) };
    let (r, h) = opened(r, new);
    *out = h;
    r
}

/// `AllowNewConnections(server, allow)`
pub fn ee_net_pr_allow_new_connections(_p: usize, server: usize, allow: bool) {
    sys::allow_new_connections(server, allow);
}

/// `Close(connection)` (`server` false) or `Close(server)`: the plug-in frees it when the close succeeds.
pub fn ee_net_pr_close(_p: usize, handle: usize, server: bool) -> i32 {
    if server {
        sys::close_server(handle)
    } else {
        sys::close_connection(handle)
    }
}

/// `Connect(name, host, address, port, event, out, timeout)`: the plug-in takes the timeout in its adapter argument.
#[allow(clippy::too_many_arguments)]
pub fn ee_net_pr_connect(
    _p: usize,
    name: &[u8],
    host: &[u8],
    address: &[u8],
    port: u32,
    event: usize,
    out: &mut usize,
    timeout: u32,
) -> i32 {
    let (r, new) = sys::connect(name, host, address, port as i32, sys::event_handle(event), timeout);
    let (r, h) = opened(r, new);
    *out = h;
    r
}

/// `ConnectForXfer(connection, port, event, out)`
pub fn ee_net_pr_connect_for_xfer(_p: usize, connection: usize, port: u32, event: usize, out: &mut usize) -> i32 {
    let (r, new) = sys::connect_for_xfer(connection, port as i32, sys::event_handle(event));
    let (r, h) = opened(r, new);
    *out = h;
    r
}

/// `EnumerateNetworkAdapters(out)`
pub fn ee_net_pr_enumerate_adapters(_p: usize) -> Vec<Vec<u8>> {
    sys::enumerate_adapters()
}

/// `GetClientAddress(server, index)`
pub fn ee_net_pr_client_address(_p: usize, server: usize, index: u32) -> (i32, Vec<u8>) {
    sys::get_client_address(server, index)
}

/// `(name, host, address)` bytes for a detected LAN game.
pub type DetectedGameInfo = (Vec<u8>, Vec<u8>, Vec<u8>);

/// `GetDetectedGame(index)` -> `(result, Option<(name, host, address)>)`
pub fn ee_net_pr_detected_game(_p: usize, index: u32) -> (i32, Option<DetectedGameInfo>) {
    match sys::get_detected_game(index) {
        Some(g) => (ERROR_OK, Some((g.name, g.host, g.address))),
        None => (ee_net_tcp::plugin::BAD_INDEX, None),
    }
}

/// `GetDetectedGameCount()`
pub fn ee_net_pr_detected_game_count(_p: usize) -> u32 {
    sys::get_detected_game_count()
}

/// `GetLocalAddress(adapter)`
pub fn ee_net_pr_local_address(_p: usize, adapter: u32) -> Vec<u8> {
    sys::get_local_address(adapter)
}

/// `GetStatus(name, port)`
pub fn ee_net_pr_status(_p: usize) -> i32 {
    sys::get_status()
}

/// `IsAlive(connection)`
pub fn ee_net_pr_is_alive(_p: usize, connection: usize) -> bool {
    sys::is_alive(connection)
}

/// `Publish(name, address, port, [accept, receive, xfer], out, allow, announce, max connections)`
#[allow(clippy::too_many_arguments)]
pub fn ee_net_pr_publish(
    _p: usize,
    name: &[u8],
    address: &[u8],
    port: u32,
    events: [usize; 3],
    out: &mut usize,
    allow: bool,
    announce: bool,
    max_connections: u32,
) -> i32 {
    let (r, new) = sys::publish(
        name,
        address,
        port,
        sys::event_handle(events[0]),
        sys::event_handle(events[1]),
        sys::event_handle(events[2]),
        allow,
        announce,
        max_connections,
    );
    let (r, h) = opened(r, new);
    *out = h;
    r
}

/// `Receive(connection, buffer, received)`: the received count added to the total
pub fn ee_net_pr_receive(p: usize, connection: usize, buffer: &mut [u8], received: &mut u32) -> i32 {
    let r = sys::receive(connection, buffer, received);
    add(p, false, *received);
    r
}

/// `ReceiveFrom(server, buffer, received, index)`: the received count added to the total
pub fn ee_net_pr_receive_from(p: usize, server: usize, buffer: &mut [u8], received: &mut u32, index: &mut u32) -> i32 {
    let r = sys::receive_from(server, buffer, received, index);
    add(p, false, *received);
    r
}

/// `ResetClientConnection(server, index)` (`xfer` false) or `ResetXfer(server)` (`xfer` true)
pub fn ee_net_pr_reset(_p: usize, server: usize, xfer: bool, index: u32) {
    if xfer {
        sys::reset_xfer(server);
    } else {
        sys::reset_client_connection(server, index);
    }
}

/// `SearchForGame(host, name, start)`
pub fn ee_net_pr_search_for_game(_p: usize, name: &[u8], start: bool) -> i32 {
    sys::search_for_game(name, start)
}

/// `Send(connection, data)`: the plug-in enciphers the bytes in place; the length added to the sent total
pub fn ee_net_pr_send(p: usize, connection: usize, data: &mut [u8]) -> i32 {
    let len = data.len() as u32;
    let r = sys::send(connection, data);
    add(p, true, len);
    r
}

/// `SendSingle(host, port, data)`: one datagram; the length added to the sent total
pub fn ee_net_pr_send_single(p: usize, host: &[u8], port: u16, data: &[u8]) -> i32 {
    let len = data.len() as u32;
    let r = sys::send_single(host, port as u32, data);
    add(p, true, len);
    r
}

/// `SendTo(server, index, data)` (`xfer` false, enciphered in place) or `XferSendTo`: the length added to the sent total
pub fn ee_net_pr_send_to(p: usize, server: usize, xfer: bool, index: u32, data: &mut [u8]) -> i32 {
    let len = data.len() as u32;
    let r = if xfer { sys::xfer_send_to(server, index, data) } else { sys::send_to(server, index, data) };
    add(p, true, len);
    r
}

/// `XferReceive(buffer, received)`: the received count added to the total
pub fn ee_net_pr_xfer_receive(p: usize, buffer: &mut [u8], received: &mut u32) -> i32 {
    let r = sys::xfer_receive(buffer, received);
    add(p, false, *received);
    r
}
