//! Tokio-based `ee_net_tcp::host::Host` implementation (docs/progress/c2-tokio-plan.md C2.2).
//!
//! Replaces `tcp_host.rs`'s `PlatSocketSelectEvent` + POSIX poll-thread + Winsock re-arm machinery with
//! `tokio::net::{TcpListener, TcpSocket, TcpStream, UdpSocket}` tasks running on the game's single
//! [`crate::runtime::NetHandle`], signalling `ee_base::ts::safe` events directly in safe Rust.

use std::cell::Cell;
use std::collections::{HashMap, VecDeque};
use std::io;
use std::net::{Ipv4Addr, SocketAddr, SocketAddrV4};
use std::sync::atomic::{AtomicBool, AtomicIsize, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock};
use std::time::Duration;

use ee_base::net_info;
use ee_net_tcp::host::{
    Adapter, Host, Sock, SockAddr, E_WOULD_BLOCK, MAX_BACKLOG, SOCK_DGRAM, SOCK_INVALID, SOCK_STREAM,
};
use ee_net_tcp::plugin::{Connection, Server, Tcp, WOULD_BLOCK};
use tokio::net::{TcpSocket, TcpStream, UdpSocket};
use tokio::sync::Notify;
use tokio::task::JoinHandle;

use crate::runtime::{NetHandle, NetRuntime};

/// Winsock error constants for `Host::last_error`.
const WSAEINTR: u32 = 10004;
const WSAEACCES: u32 = 10013;
const WSAEFAULT: u32 = 10014;
const WSAEINVAL: u32 = 10022;
const WSAENOTSOCK: u32 = 10038;
const WSAEOPNOTSUPP: u32 = 10045;
const WSAEADDRINUSE: u32 = 10048;
const WSAEADDRNOTAVAIL: u32 = 10049;
const WSAECONNABORTED: u32 = 10053;
const WSAECONNRESET: u32 = 10054;
const WSAENOTCONN: u32 = 10057;
const WSAETIMEDOUT: u32 = 10060;
const WSAECONNREFUSED: u32 = 10061;
const WSAHOST_NOT_FOUND: u32 = 11001;

thread_local! {
    static LAST_ERROR: Cell<u32> = const { Cell::new(0) };
}

fn set_last_error(err: u32) {
    LAST_ERROR.with(|c| c.set(err));
}

fn get_last_error() -> u32 {
    LAST_ERROR.with(Cell::get)
}

fn io_error_to_winsock(err: &io::Error) -> u32 {
    match err.kind() {
        io::ErrorKind::WouldBlock => E_WOULD_BLOCK,
        io::ErrorKind::Interrupted => WSAEINTR,
        io::ErrorKind::PermissionDenied => WSAEACCES,
        io::ErrorKind::InvalidInput => WSAEINVAL,
        io::ErrorKind::Unsupported => WSAEOPNOTSUPP,
        io::ErrorKind::AddrInUse => WSAEADDRINUSE,
        io::ErrorKind::AddrNotAvailable => WSAEADDRNOTAVAIL,
        io::ErrorKind::ConnectionAborted => WSAECONNABORTED,
        io::ErrorKind::ConnectionReset | io::ErrorKind::BrokenPipe => WSAECONNRESET,
        io::ErrorKind::NotConnected => WSAENOTCONN,
        io::ErrorKind::TimedOut => WSAETIMEDOUT,
        io::ErrorKind::ConnectionRefused => WSAECONNREFUSED,
        _ => WSAEINVAL,
    }
}

fn fail_io(err: &io::Error) -> bool {
    set_last_error(io_error_to_winsock(err));
    false
}

fn to_v4(addr: &SockAddr) -> SocketAddrV4 {
    let ip = Ipv4Addr::from(addr.address.to_ne_bytes());
    let port = u16::from_be(addr.port);
    SocketAddrV4::new(ip, port)
}

fn from_v4(addr: SocketAddrV4) -> SockAddr {
    SockAddr::new(addr.port().to_be(), u32::from_ne_bytes(addr.ip().octets()))
}

fn signal_event(event: usize) {
    if event != 0 {
        let _ = ee_base::ts::safe::event_set(event);
    }
}

type AcceptedQueue = Arc<Mutex<VecDeque<(Arc<TcpStream>, SocketAddrV4)>>>;
type BoundUdp = (Arc<UdpSocket>, bool, Option<Arc<Notify>>);

struct ListenerEntry {
    local_addr: SocketAddrV4,
    non_blocking: bool,
    event: Arc<AtomicUsize>,
    incoming: AcceptedQueue,
    notify: Arc<Notify>,
    closed: Arc<AtomicBool>,
    accept_task: JoinHandle<()>,
}

struct StreamEntry {
    stream: Arc<TcpStream>,
    non_blocking: bool,
    watcher: Option<JoinHandle<()>>,
    rearm: Option<Arc<Notify>>,
}

struct UdpEntry {
    socket: Arc<UdpSocket>,
    non_blocking: bool,
    watcher: Option<JoinHandle<()>>,
    rearm: Option<Arc<Notify>>,
}

enum SocketEntry {
    StreamUnbound { socket: Option<TcpSocket>, non_blocking: bool },
    StreamListening(ListenerEntry),
    StreamConnected(StreamEntry),
    UdpUnbound { non_blocking: bool, broadcast: bool },
    UdpBound(UdpEntry),
}

impl SocketEntry {
    fn shutdown_tasks(&mut self) {
        match self {
            SocketEntry::StreamListening(l) => {
                l.closed.store(true, Ordering::SeqCst);
                l.accept_task.abort();
                l.notify.notify_waiters();
            }
            SocketEntry::StreamConnected(c) => {
                if let Some(t) = c.watcher.take() {
                    t.abort();
                }
                c.rearm = None;
            }
            SocketEntry::UdpBound(u) => {
                if let Some(t) = u.watcher.take() {
                    t.abort();
                }
                u.rearm = None;
            }
            SocketEntry::StreamUnbound { .. } | SocketEntry::UdpUnbound { .. } => {}
        }
    }
}

/// Async `ee_net_tcp::host::Host` backed by `tokio::net` tasks on a [`NetHandle`].
pub struct TokioHost {
    handle: NetHandle,
    next_sock: AtomicIsize,
    sockets: Mutex<HashMap<Sock, SocketEntry>>,
    port_offset_override: Option<i32>,
}

impl TokioHost {
    /// Creates a new `TokioHost` running all socket tasks on `handle`.
    pub fn new(handle: NetHandle) -> Self {
        Self { handle, next_sock: AtomicIsize::new(1), sockets: Mutex::new(HashMap::new()), port_offset_override: None }
    }

    /// Creates a `TokioHost` with a fixed port offset (for isolated loopback tests without touching global state).
    pub fn with_port_offset(handle: NetHandle, port_offset: i32) -> Self {
        Self {
            handle,
            next_sock: AtomicIsize::new(1),
            sockets: Mutex::new(HashMap::new()),
            port_offset_override: Some(port_offset),
        }
    }

    fn alloc_sock(&self, entry: SocketEntry) -> Sock {
        let id = self.next_sock.fetch_add(1, Ordering::Relaxed);
        let mut table = self.sockets.lock().unwrap_or_else(|e| e.into_inner());
        table.insert(id, entry);
        id
    }

    /// Ensures a UDP socket is bound (auto-binding `UdpUnbound` to `0.0.0.0:0` as POSIX/Winsock do on `send_to`/`connect`).
    fn ensure_udp_bound(&self, socket: Sock) -> Result<BoundUdp, u32> {
        let (non_blocking, broadcast) = {
            let table = self.sockets.lock().unwrap_or_else(|e| e.into_inner());
            match table.get(&socket) {
                Some(SocketEntry::UdpBound(u)) => {
                    return Ok((Arc::clone(&u.socket), u.non_blocking, u.rearm.clone()));
                }
                Some(SocketEntry::UdpUnbound { non_blocking, broadcast }) => (*non_blocking, *broadcast),
                Some(_) => return Err(WSAEINVAL),
                None => return Err(WSAENOTSOCK),
            }
        };

        let bind_addr = SocketAddr::V4(SocketAddrV4::new(Ipv4Addr::UNSPECIFIED, 0));
        let udp = self.handle.block_on(UdpSocket::bind(bind_addr)).map_err(|e| io_error_to_winsock(&e))?;
        ee_base::plat_sys::udp::ignore_port_unreachable(&udp).map_err(|e| io_error_to_winsock(&e))?;
        if broadcast {
            udp.set_broadcast(true).map_err(|e| io_error_to_winsock(&e))?;
        }
        let arc = Arc::new(udp);

        let mut table = self.sockets.lock().unwrap_or_else(|e| e.into_inner());
        match table.get_mut(&socket) {
            Some(entry @ SocketEntry::UdpUnbound { .. }) => {
                *entry = SocketEntry::UdpBound(UdpEntry {
                    socket: Arc::clone(&arc),
                    non_blocking,
                    watcher: None,
                    rearm: None,
                });
                Ok((arc, non_blocking, None))
            }
            Some(SocketEntry::UdpBound(u)) => Ok((Arc::clone(&u.socket), u.non_blocking, u.rearm.clone())),
            Some(_) => Err(WSAEINVAL),
            None => Err(WSAENOTSOCK),
        }
    }

    fn get_udp(&self, socket: Sock) -> Option<Arc<UdpSocket>> {
        let table = self.sockets.lock().unwrap_or_else(|e| e.into_inner());
        match table.get(&socket) {
            Some(SocketEntry::UdpBound(u)) => Some(Arc::clone(&u.socket)),
            _ => None,
        }
    }
}

impl Drop for TokioHost {
    fn drop(&mut self) {
        let mut table = self.sockets.lock().unwrap_or_else(|e| e.into_inner());
        for entry in table.values_mut() {
            entry.shutdown_tasks();
        }
        table.clear();
    }
}

impl Host for TokioHost {
    fn startup(&self) -> bool {
        true
    }

    fn cleanup(&self) -> bool {
        true
    }

    fn last_error(&self) -> u32 {
        get_last_error()
    }

    fn open(&self, kind: i32) -> Sock {
        let entry = match kind {
            SOCK_STREAM => SocketEntry::StreamUnbound { socket: None, non_blocking: false },
            SOCK_DGRAM => SocketEntry::UdpUnbound { non_blocking: false, broadcast: false },
            _ => {
                set_last_error(WSAEINVAL);
                return SOCK_INVALID;
            }
        };
        self.alloc_sock(entry)
    }

    fn close(&self, socket: Sock) -> bool {
        let removed = {
            let mut table = self.sockets.lock().unwrap_or_else(|e| e.into_inner());
            table.remove(&socket)
        };
        match removed {
            Some(mut entry) => {
                entry.shutdown_tasks();
                true
            }
            None => {
                set_last_error(WSAENOTSOCK);
                false
            }
        }
    }

    fn bind(&self, socket: Sock, address: &SockAddr) -> bool {
        let v4 = to_v4(address);
        let target = SocketAddr::V4(v4);

        let kind = {
            let mut table = self.sockets.lock().unwrap_or_else(|e| e.into_inner());
            match table.get_mut(&socket) {
                Some(SocketEntry::StreamUnbound { socket: slot, .. }) => {
                    let tcp_sock = match slot.take() {
                        Some(s) => s,
                        None => match TcpSocket::new_v4() {
                            Ok(s) => s,
                            Err(e) => return fail_io(&e),
                        },
                    };
                    let _ = tcp_sock.set_reuseaddr(true);
                    if let Err(e) = tcp_sock.bind(target) {
                        return fail_io(&e);
                    }
                    *slot = Some(tcp_sock);
                    return true;
                }
                Some(SocketEntry::StreamConnected(_)) => {
                    // `Tcp::connect(..., kind=1)` calls `bind(0.0.0.0:0)` after `connect()`; the connected stream
                    // already has an ephemeral local address.
                    if v4.ip().is_unspecified() && v4.port() == 0 {
                        return true;
                    }
                    set_last_error(WSAEINVAL);
                    return false;
                }
                Some(SocketEntry::UdpUnbound { non_blocking, broadcast }) => Some((*non_blocking, *broadcast)),
                Some(_) => {
                    set_last_error(WSAEINVAL);
                    return false;
                }
                None => {
                    set_last_error(WSAENOTSOCK);
                    return false;
                }
            }
        };

        let Some((non_blocking, broadcast)) = kind else {
            return false;
        };

        let udp = match self.handle.block_on(UdpSocket::bind(target)) {
            Ok(u) => u,
            Err(e) => return fail_io(&e),
        };
        if let Err(e) = ee_base::plat_sys::udp::ignore_port_unreachable(&udp) {
            return fail_io(&e);
        }
        if broadcast {
            if let Err(e) = udp.set_broadcast(true) {
                return fail_io(&e);
            }
        }

        let mut table = self.sockets.lock().unwrap_or_else(|e| e.into_inner());
        match table.get_mut(&socket) {
            Some(entry @ SocketEntry::UdpUnbound { .. }) => {
                *entry =
                    SocketEntry::UdpBound(UdpEntry { socket: Arc::new(udp), non_blocking, watcher: None, rearm: None });
                true
            }
            Some(_) => {
                set_last_error(WSAEINVAL);
                false
            }
            None => {
                set_last_error(WSAENOTSOCK);
                false
            }
        }
    }

    fn listen(&self, socket: Sock, backlog: i32) -> bool {
        let backlog = if backlog <= 0 || backlog == MAX_BACKLOG { 1024 } else { backlog as u32 };
        let (tcp_sock, non_blocking) = {
            let mut table = self.sockets.lock().unwrap_or_else(|e| e.into_inner());
            match table.get_mut(&socket) {
                Some(SocketEntry::StreamUnbound { socket: slot, non_blocking }) => {
                    let Some(s) = slot.take() else {
                        set_last_error(WSAEINVAL);
                        return false;
                    };
                    (s, *non_blocking)
                }
                Some(_) => {
                    set_last_error(WSAEINVAL);
                    return false;
                }
                None => {
                    set_last_error(WSAENOTSOCK);
                    return false;
                }
            }
        };

        let listener = {
            let _guard = self.handle.inner().enter();
            match tcp_sock.listen(backlog) {
                Ok(l) => l,
                Err(e) => return fail_io(&e),
            }
        };
        let local_addr = match listener.local_addr() {
            Ok(SocketAddr::V4(v4)) => v4,
            Ok(_) => {
                set_last_error(WSAEINVAL);
                return false;
            }
            Err(e) => return fail_io(&e),
        };

        let event = Arc::new(AtomicUsize::new(0));
        let incoming = Arc::new(Mutex::new(VecDeque::new()));
        let notify = Arc::new(Notify::new());
        let closed = Arc::new(AtomicBool::new(false));

        let ev_task = Arc::clone(&event);
        let inc_task = Arc::clone(&incoming);
        let not_task = Arc::clone(&notify);
        let closed_task = Arc::clone(&closed);

        let accept_task = self.handle.spawn(async move {
            loop {
                match listener.accept().await {
                    Ok((stream, SocketAddr::V4(peer))) => {
                        {
                            let mut q = inc_task.lock().unwrap_or_else(|e| e.into_inner());
                            q.push_back((Arc::new(stream), peer));
                        }
                        not_task.notify_one();
                        let ev = ev_task.load(Ordering::SeqCst);
                        signal_event(ev);
                    }
                    Ok(_) => continue,
                    Err(_) => {
                        if closed_task.load(Ordering::SeqCst) {
                            break;
                        }
                        // Back off briefly on transient accept errors (e.g. EMFILE).
                        tokio::time::sleep(Duration::from_millis(5)).await;
                    }
                }
            }
        });

        let mut table = self.sockets.lock().unwrap_or_else(|e| e.into_inner());
        match table.get_mut(&socket) {
            Some(entry @ SocketEntry::StreamUnbound { .. }) => {
                *entry = SocketEntry::StreamListening(ListenerEntry {
                    local_addr,
                    non_blocking,
                    event,
                    incoming,
                    notify,
                    closed,
                    accept_task,
                });
                true
            }
            _ => {
                closed.store(true, Ordering::SeqCst);
                accept_task.abort();
                set_last_error(WSAENOTSOCK);
                false
            }
        }
    }

    fn accept(&self, socket: Sock, peer: Option<&mut SockAddr>) -> Sock {
        let (non_blocking, event, incoming, notify, closed) = {
            let table = self.sockets.lock().unwrap_or_else(|e| e.into_inner());
            match table.get(&socket) {
                Some(SocketEntry::StreamListening(l)) => (
                    l.non_blocking,
                    Arc::clone(&l.event),
                    Arc::clone(&l.incoming),
                    Arc::clone(&l.notify),
                    Arc::clone(&l.closed),
                ),
                Some(_) => {
                    set_last_error(WSAEINVAL);
                    return SOCK_INVALID;
                }
                None => {
                    set_last_error(WSAENOTSOCK);
                    return SOCK_INVALID;
                }
            }
        };

        let accepted = loop {
            let popped = {
                let mut q = incoming.lock().unwrap_or_else(|e| e.into_inner());
                let item = q.pop_front();
                let more = !q.is_empty();
                (item, more)
            };
            if let (Some(conn), more) = popped {
                if more {
                    signal_event(event.load(Ordering::SeqCst));
                }
                break conn;
            }
            if closed.load(Ordering::SeqCst) {
                set_last_error(WSAENOTSOCK);
                return SOCK_INVALID;
            }
            if non_blocking {
                set_last_error(E_WOULD_BLOCK);
                return SOCK_INVALID;
            }
            self.handle.block_on(notify.notified());
        };

        let (stream, peer_v4) = accepted;
        if let Some(out) = peer {
            *out = from_v4(peer_v4);
        }
        self.alloc_sock(SocketEntry::StreamConnected(StreamEntry { stream, non_blocking, watcher: None, rearm: None }))
    }

    fn connect(&self, socket: Sock, address: &SockAddr) -> bool {
        let target = SocketAddr::V4(to_v4(address));

        enum ConnectKind {
            Stream { socket: Option<TcpSocket>, non_blocking: bool },
            Udp,
        }

        let kind = {
            let mut table = self.sockets.lock().unwrap_or_else(|e| e.into_inner());
            match table.get_mut(&socket) {
                Some(SocketEntry::StreamUnbound { socket: slot, non_blocking }) => {
                    ConnectKind::Stream { socket: slot.take(), non_blocking: *non_blocking }
                }
                Some(SocketEntry::UdpUnbound { .. } | SocketEntry::UdpBound(_)) => ConnectKind::Udp,
                Some(_) => {
                    set_last_error(WSAEINVAL);
                    return false;
                }
                None => {
                    set_last_error(WSAENOTSOCK);
                    return false;
                }
            }
        };

        match kind {
            ConnectKind::Stream { socket: bound, non_blocking } => {
                let stream = match self.handle.block_on(async {
                    match bound {
                        Some(s) => s.connect(target).await,
                        None => TcpStream::connect(target).await,
                    }
                }) {
                    Ok(s) => s,
                    Err(e) => return fail_io(&e),
                };
                let mut table = self.sockets.lock().unwrap_or_else(|e| e.into_inner());
                match table.get_mut(&socket) {
                    Some(entry @ SocketEntry::StreamUnbound { .. }) => {
                        *entry = SocketEntry::StreamConnected(StreamEntry {
                            stream: Arc::new(stream),
                            non_blocking,
                            watcher: None,
                            rearm: None,
                        });
                        true
                    }
                    _ => {
                        set_last_error(WSAENOTSOCK);
                        false
                    }
                }
            }
            ConnectKind::Udp => {
                let (udp, _, _) = match self.ensure_udp_bound(socket) {
                    Ok(v) => v,
                    Err(code) => {
                        set_last_error(code);
                        return false;
                    }
                };
                match self.handle.block_on(udp.connect(target)) {
                    Ok(()) => true,
                    Err(e) => fail_io(&e),
                }
            }
        }
    }

    fn get_name(&self, socket: Sock, address: &mut SockAddr) -> bool {
        let local = {
            let table = self.sockets.lock().unwrap_or_else(|e| e.into_inner());
            match table.get(&socket) {
                Some(SocketEntry::StreamUnbound { socket: Some(s), .. }) => s.local_addr(),
                Some(SocketEntry::StreamListening(l)) => Ok(SocketAddr::V4(l.local_addr)),
                Some(SocketEntry::StreamConnected(c)) => c.stream.local_addr(),
                Some(SocketEntry::UdpBound(u)) => u.socket.local_addr(),
                Some(_) => {
                    set_last_error(WSAEINVAL);
                    return false;
                }
                None => {
                    set_last_error(WSAENOTSOCK);
                    return false;
                }
            }
        };
        match local {
            Ok(SocketAddr::V4(v4)) => {
                *address = from_v4(v4);
                true
            }
            Ok(_) => {
                set_last_error(WSAEINVAL);
                false
            }
            Err(e) => fail_io(&e),
        }
    }

    fn set_non_blocking(&self, socket: Sock, non_blocking: bool) -> bool {
        let mut table = self.sockets.lock().unwrap_or_else(|e| e.into_inner());
        match table.get_mut(&socket) {
            Some(SocketEntry::StreamUnbound { non_blocking: nb, .. }) => *nb = non_blocking,
            Some(SocketEntry::StreamListening(l)) => l.non_blocking = non_blocking,
            Some(SocketEntry::StreamConnected(c)) => c.non_blocking = non_blocking,
            Some(SocketEntry::UdpUnbound { non_blocking: nb, .. }) => *nb = non_blocking,
            Some(SocketEntry::UdpBound(u)) => u.non_blocking = non_blocking,
            None => {
                set_last_error(WSAENOTSOCK);
                return false;
            }
        }
        true
    }

    fn set_broadcast(&self, socket: Sock, broadcast: bool) -> bool {
        let udp = {
            let mut table = self.sockets.lock().unwrap_or_else(|e| e.into_inner());
            match table.get_mut(&socket) {
                Some(SocketEntry::UdpUnbound { broadcast: b, .. }) => {
                    *b = broadcast;
                    return true;
                }
                Some(SocketEntry::UdpBound(u)) => Arc::clone(&u.socket),
                Some(_) => {
                    set_last_error(WSAEINVAL);
                    return false;
                }
                None => {
                    set_last_error(WSAENOTSOCK);
                    return false;
                }
            }
        };
        match udp.set_broadcast(broadcast) {
            Ok(()) => true,
            Err(e) => fail_io(&e),
        }
    }

    fn send(&self, socket: Sock, data: &[u8]) -> i32 {
        enum Target {
            Stream(Arc<TcpStream>, bool),
            Udp(Arc<UdpSocket>),
        }
        let target = {
            let table = self.sockets.lock().unwrap_or_else(|e| e.into_inner());
            match table.get(&socket) {
                Some(SocketEntry::StreamConnected(c)) => Target::Stream(Arc::clone(&c.stream), c.non_blocking),
                Some(SocketEntry::UdpBound(u)) => Target::Udp(Arc::clone(&u.socket)),
                Some(_) => {
                    set_last_error(WSAENOTCONN);
                    return -1;
                }
                None => {
                    set_last_error(WSAENOTSOCK);
                    return -1;
                }
            }
        };

        let res = match target {
            Target::Stream(stream, true) => stream.try_write(data),
            Target::Stream(stream, false) => self.handle.block_on(async {
                loop {
                    stream.writable().await?;
                    match stream.try_write(data) {
                        Err(e) if e.kind() == io::ErrorKind::WouldBlock => continue,
                        other => return other,
                    }
                }
            }),
            Target::Udp(udp) => self.handle.block_on(udp.send(data)),
        };

        match res {
            Ok(n) => n as i32,
            Err(e) => {
                set_last_error(io_error_to_winsock(&e));
                -1
            }
        }
    }

    fn recv(&self, socket: Sock, data: &mut [u8]) -> i32 {
        enum Target {
            Stream(Arc<TcpStream>, bool, Option<Arc<Notify>>),
            Udp(Arc<UdpSocket>, bool, Option<Arc<Notify>>),
        }
        let target = {
            let table = self.sockets.lock().unwrap_or_else(|e| e.into_inner());
            match table.get(&socket) {
                Some(SocketEntry::StreamConnected(c)) => {
                    Target::Stream(Arc::clone(&c.stream), c.non_blocking, c.rearm.clone())
                }
                Some(SocketEntry::UdpBound(u)) => Target::Udp(Arc::clone(&u.socket), u.non_blocking, u.rearm.clone()),
                Some(_) => {
                    set_last_error(WSAENOTCONN);
                    return -1;
                }
                None => {
                    set_last_error(WSAENOTSOCK);
                    return -1;
                }
            }
        };

        let (res, rearm) = match target {
            Target::Stream(stream, true, rearm) => (stream.try_read(data), rearm),
            Target::Stream(stream, false, rearm) => (
                self.handle.block_on(async {
                    loop {
                        stream.readable().await?;
                        match stream.try_read(data) {
                            Err(e) if e.kind() == io::ErrorKind::WouldBlock => continue,
                            other => return other,
                        }
                    }
                }),
                rearm,
            ),
            Target::Udp(udp, true, rearm) => (udp.try_recv(data), rearm),
            Target::Udp(udp, false, rearm) => (self.handle.block_on(udp.recv(data)), rearm),
        };

        if let Some(r) = rearm {
            r.notify_one();
        }
        match res {
            Ok(n) => n as i32,
            Err(e) => {
                set_last_error(io_error_to_winsock(&e));
                -1
            }
        }
    }

    fn peek(&self, socket: Sock, data: &mut [u8]) -> i32 {
        let (stream, rearm) = {
            let table = self.sockets.lock().unwrap_or_else(|e| e.into_inner());
            match table.get(&socket) {
                Some(SocketEntry::StreamConnected(c)) => (Arc::clone(&c.stream), c.rearm.clone()),
                Some(_) => {
                    set_last_error(WSAENOTCONN);
                    return -1;
                }
                None => {
                    set_last_error(WSAENOTSOCK);
                    return -1;
                }
            }
        };

        let res = self.handle.block_on(async {
            tokio::select! {
                biased;
                r = stream.peek(data) => Some(r),
                _ = std::future::ready(()) => None,
            }
        });

        if let Some(r) = rearm {
            r.notify_one();
        }
        match res {
            Some(Ok(n)) => n as i32,
            Some(Err(e)) => {
                set_last_error(io_error_to_winsock(&e));
                -1
            }
            None => {
                set_last_error(E_WOULD_BLOCK);
                -1
            }
        }
    }

    fn send_to(&self, socket: Sock, data: &[u8], to: &SockAddr) -> i32 {
        let (udp, _, _) = match self.ensure_udp_bound(socket) {
            Ok(v) => v,
            Err(code) => {
                set_last_error(code);
                return -1;
            }
        };
        let target = SocketAddr::V4(to_v4(to));
        let res = self.handle.block_on(udp.send_to(data, target));
        match res {
            Ok(n) => n as i32,
            Err(e) => {
                set_last_error(io_error_to_winsock(&e));
                -1
            }
        }
    }

    fn recv_from(&self, socket: Sock, data: &mut [u8], from: &mut SockAddr) -> i32 {
        let (udp, non_blocking, rearm) = {
            let table = self.sockets.lock().unwrap_or_else(|e| e.into_inner());
            match table.get(&socket) {
                Some(SocketEntry::UdpBound(u)) => (Arc::clone(&u.socket), u.non_blocking, u.rearm.clone()),
                Some(_) => {
                    set_last_error(WSAEINVAL);
                    return -1;
                }
                None => {
                    set_last_error(WSAENOTSOCK);
                    return -1;
                }
            }
        };

        let res = if non_blocking { udp.try_recv_from(data) } else { self.handle.block_on(udp.recv_from(data)) };
        if let Some(r) = rearm {
            r.notify_one();
        }
        match res {
            Ok((n, SocketAddr::V4(peer))) => {
                *from = from_v4(peer);
                n as i32
            }
            Ok((n, _)) => n as i32,
            Err(e) => {
                set_last_error(io_error_to_winsock(&e));
                -1
            }
        }
    }

    fn select_event(&self, socket: Sock, event: usize, mask: u32) -> bool {
        let mut table = self.sockets.lock().unwrap_or_else(|e| e.into_inner());
        match table.get_mut(&socket) {
            Some(SocketEntry::StreamListening(l)) => {
                if event == 0 || mask == 0 {
                    l.event.store(0, Ordering::SeqCst);
                    return true;
                }
                // WSAEventSelect makes the socket non-blocking.
                l.non_blocking = true;
                l.event.store(event, Ordering::SeqCst);
                let has_pending = !l.incoming.lock().unwrap_or_else(|e| e.into_inner()).is_empty();
                if has_pending {
                    signal_event(event);
                }
                true
            }
            Some(SocketEntry::StreamConnected(c)) => {
                if let Some(t) = c.watcher.take() {
                    t.abort();
                }
                c.rearm = None;
                if event == 0 || mask == 0 {
                    return true;
                }
                c.non_blocking = true;
                let stream = Arc::clone(&c.stream);
                let rearm = Arc::new(Notify::new());
                let rearm_task = Arc::clone(&rearm);
                let task = self.handle.spawn(async move {
                    loop {
                        if stream.readable().await.is_err() {
                            break;
                        }
                        signal_event(event);
                        rearm_task.notified().await;
                    }
                });
                c.rearm = Some(rearm);
                c.watcher = Some(task);
                true
            }
            Some(SocketEntry::UdpBound(u)) => {
                if let Some(t) = u.watcher.take() {
                    t.abort();
                }
                u.rearm = None;
                if event == 0 || mask == 0 {
                    return true;
                }
                u.non_blocking = true;
                let udp = Arc::clone(&u.socket);
                let rearm = Arc::new(Notify::new());
                let rearm_task = Arc::clone(&rearm);
                let task = self.handle.spawn(async move {
                    loop {
                        if udp.readable().await.is_err() {
                            break;
                        }
                        signal_event(event);
                        rearm_task.notified().await;
                    }
                });
                u.rearm = Some(rearm);
                u.watcher = Some(task);
                true
            }
            Some(_) => {
                set_last_error(WSAEINVAL);
                false
            }
            None => {
                set_last_error(WSAENOTSOCK);
                false
            }
        }
    }

    fn collect_datagrams(&self, socket: Sock, window_ms: u32, on_datagram: &mut dyn FnMut(&mut [u8], SockAddr)) {
        let Some(udp) = self.get_udp(socket) else {
            return;
        };
        self.handle.block_on(async {
            let deadline = tokio::time::Instant::now() + Duration::from_millis(u64::from(window_ms));
            let mut buffer = [0u8; 0x200];
            loop {
                match tokio::time::timeout_at(deadline, udp.recv_from(&mut buffer)).await {
                    Ok(Ok((count, SocketAddr::V4(peer)))) if count > 0 => {
                        on_datagram(&mut buffer[..count], from_v4(peer));
                    }
                    Ok(Ok(_)) => continue,
                    // (no ConnectionReset from an ICMP port-unreachable: the socket was made with
                    // `ee_base::plat_sys::udp::ignore_port_unreachable`)
                    Ok(Err(_)) | Err(_) => break,
                }
            }
        });
    }

    fn get_host_name(&self, name: &mut [u8]) -> bool {
        let ok = net_info::get_host_name(name);
        if !ok {
            set_last_error(WSAEFAULT);
        }
        ok
    }

    fn resolve_ipv4(&self, name: &[u8], addresses: &mut [u32]) -> u32 {
        let n = net_info::resolve_ipv4(name, addresses);
        if n == 0 {
            set_last_error(WSAHOST_NOT_FOUND);
        }
        n
    }

    fn reverse_lookup(&self, address: u32, name: &mut [u8]) -> bool {
        let ok = net_info::reverse_lookup(address, name);
        if !ok {
            set_last_error(WSAHOST_NOT_FOUND);
        }
        ok
    }

    fn parse_ipv4(&self, text: &[u8]) -> u32 {
        net_info::parse_ipv4(text)
    }

    fn format_ipv4(&self, address: u32) -> Vec<u8> {
        net_info::format_ipv4(address)
    }

    fn adapters(&self, max: u32) -> Vec<Adapter> {
        net_info::adapters(max)
            .into_iter()
            .map(|(description, address, netmask)| Adapter { description, address, netmask })
            .collect()
    }

    fn sleep_ms(&self, milliseconds: u32) {
        crate::net::native::sleep_real(milliseconds);
    }

    fn time_ms(&self) -> u32 {
        crate::net::native::real_time()
    }

    fn record_native_error(&self, error: u32) {
        ee_base::error::ee_error_record_native(error);
    }

    fn native_error(&self) -> u32 {
        ee_base::error::ee_error_native() as u32
    }

    fn port_offset(&self) -> i32 {
        self.port_offset_override.unwrap_or_else(|| ee_base::plat_core::sim::gPlatSimPortOffset.get())
    }
}

// ---- Process-level handle tables & entry points (matching tcp_host.rs) ----

static TCP: Mutex<Option<Arc<Tcp<TokioHost>>>> = Mutex::new(None);
static REGISTERED_HANDLE: OnceLock<NetHandle> = OnceLock::new();
static FALLBACK_RUNTIME: OnceLock<NetRuntime> = OnceLock::new();
static CONNS: Mutex<Vec<Option<Box<Connection>>>> = Mutex::new(Vec::new());
static SERVERS: Mutex<Vec<Option<Box<Server>>>> = Mutex::new(Vec::new());

/// Installs the game's [`NetHandle`] for the default `ee_net_tcp` plug-in instance.
///
/// Called by `ffi_protocol::initialize_with_runtime` before `activate()`. If never called (e.g. legacy fallback
/// path or isolated tests), [`tcp()`] lazily creates a fallback [`NetRuntime`].
pub fn set_runtime(handle: NetHandle) {
    let _ = REGISTERED_HANDLE.set(handle.clone());
    let mut slot = TCP.lock().unwrap_or_else(|e| e.into_inner());
    *slot = Some(Arc::new(Tcp::new(TokioHost::new(handle))));
}

/// Returns the game's registered [`NetHandle`] if `set_runtime` has been called.
pub fn runtime_handle() -> Option<NetHandle> {
    REGISTERED_HANDLE.get().cloned()
}

fn tcp() -> Arc<Tcp<TokioHost>> {
    let mut slot = TCP.lock().unwrap_or_else(|e| e.into_inner());
    if let Some(existing) = slot.as_ref() {
        return Arc::clone(existing);
    }
    let rt = FALLBACK_RUNTIME.get_or_init(|| NetRuntime::new().expect("fallback NetRuntime::new"));
    let instance = Arc::new(Tcp::new(TokioHost::new(rt.net_handle())));
    *slot = Some(Arc::clone(&instance));
    instance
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
