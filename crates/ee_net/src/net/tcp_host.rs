//! Safe `ee_net_tcp::host::Host` implementation over `ee_base::plat_sys::socket::safe` and
//! safe handle tables for `Connection` and `Server` (replaces the old `tcp_ffi.rs` C ABI).

use std::sync::{Arc, Mutex, OnceLock};

use ee_base::plat_sys::constants::PlatSockAddrIn;
use ee_base::plat_sys::socket::safe as sock;
use ee_net_tcp::host::{Adapter, Host, Sock, SockAddr};
use ee_net_tcp::plugin::{Connection, Server, Tcp, WOULD_BLOCK};

fn to_plat(a: &SockAddr) -> PlatSockAddrIn {
    PlatSockAddrIn { mFamily: a.family, mPort: a.port, mAddress: a.address, mZero: a.zero }
}

fn from_plat(a: PlatSockAddrIn) -> SockAddr {
    SockAddr { family: a.mFamily, port: a.mPort, address: a.mAddress, zero: a.mZero }
}

pub struct PlatHost;

impl Host for PlatHost {
    fn startup(&self) -> bool {
        sock::startup()
    }
    fn cleanup(&self) -> bool {
        sock::cleanup()
    }
    fn last_error(&self) -> u32 {
        sock::last_error()
    }
    fn open(&self, kind: i32) -> Sock {
        sock::open(kind)
    }
    fn close(&self, socket: Sock) -> bool {
        sock::close(socket)
    }
    fn bind(&self, socket: Sock, address: &SockAddr) -> bool {
        sock::bind(socket, &to_plat(address))
    }
    fn listen(&self, socket: Sock, backlog: i32) -> bool {
        sock::listen(socket, backlog)
    }
    fn accept(&self, socket: Sock, peer: Option<&mut SockAddr>) -> Sock {
        match peer {
            Some(p) => {
                let mut raw = to_plat(p);
                let s = sock::accept(socket, Some(&mut raw));
                *p = from_plat(raw);
                s
            }
            None => sock::accept(socket, None),
        }
    }
    fn connect(&self, socket: Sock, address: &SockAddr) -> bool {
        sock::connect(socket, &to_plat(address))
    }
    fn get_name(&self, socket: Sock, address: &mut SockAddr) -> bool {
        let mut raw = to_plat(address);
        let ok = sock::get_name(socket, &mut raw);
        *address = from_plat(raw);
        ok
    }
    fn set_non_blocking(&self, socket: Sock, non_blocking: bool) -> bool {
        sock::set_non_blocking(socket, non_blocking)
    }
    fn set_broadcast(&self, socket: Sock, broadcast: bool) -> bool {
        sock::set_broadcast(socket, broadcast)
    }
    fn send(&self, socket: Sock, data: &[u8]) -> i32 {
        sock::send(socket, data)
    }
    fn recv(&self, socket: Sock, data: &mut [u8]) -> i32 {
        sock::recv(socket, data)
    }
    fn peek(&self, socket: Sock, data: &mut [u8]) -> i32 {
        sock::peek(socket, data)
    }
    fn send_to(&self, socket: Sock, data: &[u8], to: &SockAddr) -> i32 {
        sock::send_to(socket, data, &to_plat(to))
    }
    fn recv_from(&self, socket: Sock, data: &mut [u8], from: &mut SockAddr) -> i32 {
        let mut raw = to_plat(from);
        let n = sock::recv_from(socket, data, &mut raw);
        *from = from_plat(raw);
        n
    }
    fn select_event(&self, socket: Sock, event: usize, mask: u32) -> bool {
        sock::select_event(socket, event, mask)
    }
    fn get_host_name(&self, name: &mut [u8]) -> bool {
        sock::get_host_name(name)
    }
    fn resolve_ipv4(&self, name: &[u8], addresses: &mut [u32]) -> u32 {
        sock::resolve_ipv4(name, addresses)
    }
    fn reverse_lookup(&self, address: u32, name: &mut [u8]) -> bool {
        sock::reverse_lookup(address, name)
    }
    fn parse_ipv4(&self, text: &[u8]) -> u32 {
        sock::parse_ipv4(text)
    }
    fn format_ipv4(&self, address: u32) -> Vec<u8> {
        sock::format_ipv4(address)
    }
    fn adapters(&self, max: u32) -> Vec<Adapter> {
        sock::adapters(max)
            .into_iter()
            .map(|(description, address, netmask)| Adapter { description, address, netmask })
            .collect()
    }
    fn sleep_ms(&self, milliseconds: u32) {
        ee_base::plat_core::time::PlatSleep(milliseconds);
    }
    fn time_ms(&self) -> u32 {
        ee_base::time::ee_time_get()
    }
    fn record_native_error(&self, error: u32) {
        ee_base::error::ee_error_record_native(error);
    }
    fn native_error(&self) -> u32 {
        ee_base::error::ee_error_native() as u32
    }
    fn port_offset(&self) -> i32 {
        ee_base::plat_core::sim::gPlatSimPortOffset.get()
    }
}

static TCP: OnceLock<Arc<Tcp<PlatHost>>> = OnceLock::new();
static CONNS: Mutex<Vec<Option<Box<Connection>>>> = Mutex::new(Vec::new());
static SERVERS: Mutex<Vec<Option<Box<Server>>>> = Mutex::new(Vec::new());

fn tcp() -> &'static Arc<Tcp<PlatHost>> {
    TCP.get_or_init(|| Arc::new(Tcp::new(PlatHost)))
}

fn alloc_handle<T>(table: &Mutex<Vec<Option<Box<T>>>>, item: Box<T>) -> usize {
    let mut v = table.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(i) = v.iter().position(Option::is_none) {
        v[i] = Some(item);
        i + 1
    } else {
        v.push(Some(item));
        v.len()
    }
}

fn with_handle<T, R>(table: &Mutex<Vec<Option<Box<T>>>>, handle: usize, f: impl FnOnce(&T) -> R) -> Option<R> {
    let idx = handle.checked_sub(1)?;
    let v = table.lock().unwrap_or_else(|e| e.into_inner());
    v.get(idx).and_then(|s| s.as_deref()).map(f)
}

fn with_handle_mut<T, R>(table: &Mutex<Vec<Option<Box<T>>>>, handle: usize, f: impl FnOnce(&mut T) -> R) -> Option<R> {
    let idx = handle.checked_sub(1)?;
    let mut v = table.lock().unwrap_or_else(|e| e.into_inner());
    v.get_mut(idx).and_then(|s| s.as_deref_mut()).map(f)
}

pub fn activate() -> i32 {
    tcp().activate()
}
pub fn deactivate() -> i32 {
    tcp().deactivate()
}
pub fn is_valid() -> bool {
    tcp().is_valid()
}
pub fn get_status() -> i32 {
    tcp().get_status()
}

pub fn accept(server: usize) -> (i32, usize) {
    let Some(res) = with_handle(&SERVERS, server, |s| {
        let mut out = None;
        let r = tcp().accept(s, &mut out);
        (r, out)
    }) else {
        return (ee_net_tcp::plugin::UNAVAILABLE, 0);
    };
    let h = res.1.map_or(0, |c| alloc_handle(&CONNS, c));
    (res.0, h)
}

pub fn accept_for_xfer(server: usize) -> (i32, usize) {
    let Some(res) = with_handle_mut(&SERVERS, server, |s| {
        let mut out = None;
        let r = tcp().accept_for_xfer(s, &mut out);
        (r, out)
    }) else {
        return (ee_net_tcp::plugin::UNAVAILABLE, 0);
    };
    let h = res.1.map_or(0, |c| alloc_handle(&CONNS, c));
    (res.0, h)
}

pub fn allow_new_connections(server: usize, allow: bool) {
    let _ = with_handle_mut(&SERVERS, server, |s| tcp().allow_new_connections(s, allow));
}

pub fn close_connection(handle: usize) -> i32 {
    let mut slot = handle
        .checked_sub(1)
        .and_then(|idx| CONNS.lock().unwrap_or_else(|e| e.into_inner()).get_mut(idx).and_then(Option::take));
    let r = tcp().close_connection(&mut slot);
    if let Some(remaining) = slot {
        if let Some(idx) = handle.checked_sub(1) {
            if let Some(entry) = CONNS.lock().unwrap_or_else(|e| e.into_inner()).get_mut(idx) {
                *entry = Some(remaining);
            }
        }
    }
    r
}

pub fn close_server(handle: usize) -> i32 {
    let mut slot = handle
        .checked_sub(1)
        .and_then(|idx| SERVERS.lock().unwrap_or_else(|e| e.into_inner()).get_mut(idx).and_then(Option::take));
    let r = tcp().close_server(&mut slot);
    if let Some(remaining) = slot {
        if let Some(idx) = handle.checked_sub(1) {
            if let Some(entry) = SERVERS.lock().unwrap_or_else(|e| e.into_inner()).get_mut(idx) {
                *entry = Some(remaining);
            }
        }
    }
    r
}

#[allow(clippy::too_many_arguments)]
pub fn connect(name: &[u8], host: &[u8], address: &[u8], kind: i32, event: usize, adapter: u32) -> (i32, usize) {
    let mut out = None;
    let r = tcp().connect(name, host, address, kind, event, adapter, &mut out);
    let h = out.map_or(0, |c| alloc_handle(&CONNS, c));
    (r, h)
}

pub fn connect_for_xfer(host: usize, mode: i32, event: usize) -> (i32, usize) {
    let host_copy = with_handle(&CONNS, host, |c| *c);
    let mut out = None;
    let r = tcp().connect_for_xfer(host_copy.as_ref(), mode, event, &mut out);
    let h = out.map_or(0, |c| alloc_handle(&CONNS, c));
    (r, h)
}

pub fn get_client_address(server: usize, index: u32) -> (i32, Vec<u8>) {
    with_handle(&SERVERS, server, |s| tcp().get_client_address(s, index))
        .unwrap_or((ee_net_tcp::plugin::UNAVAILABLE, Vec::new()))
}

pub fn get_detected_game(index: u32) -> Option<ee_net_tcp::plugin::DetectedGame> {
    tcp().detected_game(index)
}

pub fn get_detected_game_count() -> u32 {
    tcp().detected_game_count()
}

pub fn get_local_address(adapter: u32) -> Vec<u8> {
    tcp().get_local_address(adapter)
}

pub fn enumerate_adapters() -> Vec<Vec<u8>> {
    tcp().enumerate_network_adapters()
}

pub fn is_alive(connection: usize) -> bool {
    with_handle(&CONNS, connection, |c| tcp().is_alive(c)).unwrap_or(false)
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
    let mut out = None;
    let r = tcp().publish(
        name,
        address,
        flags & 1 != 0,
        flags & 2 != 0,
        data_event,
        listen_event,
        accept_event,
        &mut out,
        flag55,
        announce,
        adapter,
    );
    let h = out.map_or(0, |s| alloc_handle(&SERVERS, s));
    (r, h)
}

pub fn receive(connection: usize, buffer: &mut [u8], received: &mut u32) -> i32 {
    with_handle(&CONNS, connection, |c| tcp().receive(c, buffer, received)).unwrap_or(WOULD_BLOCK)
}

pub fn receive_from(server: usize, buffer: &mut [u8], received: &mut u32, index: &mut u32) -> i32 {
    with_handle_mut(&SERVERS, server, |s| tcp().receive_from(s, buffer, received, index)).unwrap_or(WOULD_BLOCK)
}

pub fn reset_client_connection(server: usize, index: u32) {
    let _ = with_handle_mut(&SERVERS, server, |s| tcp().reset_client_connection(s, index));
}

pub fn reset_xfer(server: usize) {
    let _ = with_handle_mut(&SERVERS, server, |s| tcp().reset_xfer(s));
}

pub fn search_for_game(name: &[u8], start: bool) -> i32 {
    tcp().search_for_game(name, start)
}

pub fn send(connection: usize, data: &mut [u8]) -> i32 {
    with_handle(&CONNS, connection, |c| tcp().send(c, data)).unwrap_or(ee_net_tcp::plugin::UNAVAILABLE)
}

pub fn send_single(host: &[u8], port: u32, data: &[u8]) -> i32 {
    tcp().send_single(host, port as u16, data)
}

pub fn send_to(server: usize, index: u32, data: &mut [u8]) -> i32 {
    with_handle(&SERVERS, server, |s| tcp().send_to(s, index, data)).unwrap_or(ee_net_tcp::plugin::UNAVAILABLE)
}

pub fn xfer_receive(buffer: &mut [u8], received: &mut u32) -> i32 {
    tcp().xfer_receive(buffer, received)
}

pub fn xfer_send_to(server: usize, index: u32, data: &[u8]) -> i32 {
    with_handle(&SERVERS, server, |s| tcp().xfer_send_to(s, index, data)).unwrap_or(ee_net_tcp::plugin::UNAVAILABLE)
}
