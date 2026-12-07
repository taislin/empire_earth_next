//! AsyncSocket's core (`src/Empire Earth/WONAPI/WONSocket/AsyncSocket.cpp`): WON's non-blocking TCP / UDP socket on
//! Tokio (`tokio::net::{TcpListener, TcpStream, UdpSocket}` + `socket2`), with WON's statuses: a would-block is
//! `WS_TimedOut`, a short stream read or write is `WS_TimedOut`, a short datagram write
//! `WS_AsyncSocket_PartialSendTo`, a closed peer `WS_AsyncSocket_Shutdown`, any other failure the socket error in
//! Winsock's numbering (kept as the socket's status).
//!
//! `AsyncSocket` embeds a [`Socket`] (its handle, type, flags, status and times) and keeps the lock (`mDataCrit`:
//! callers of the `&mut self` functions hold it), the virtual open / close / kill hooks, the destination `IPAddr` and
//! the message transforms.

use std::collections::VecDeque;
use std::ffi::c_void;
use std::io;
use std::net::{Ipv4Addr, Shutdown, SocketAddr, SocketAddrV4};
use std::sync::{Arc, Mutex};
use std::task::{Context, Poll, Waker};
use std::time::Duration;

use ee_base::plat_sys::constants::{
    PLAT_SOCKET_WAIT_READ, PLAT_SOCKET_WAIT_WRITE, PLAT_SOCK_EINPROGRESS, PLAT_SOCK_EWOULDBLOCK,
};
use ee_base::plat_sys::socket::imp::winsock_of;
use socket2::{Domain, Protocol, SockAddr, SockRef, Socket as RawSocket, Type};
use tokio::io::Interest;
use tokio::net::{TcpListener, TcpStream, UdpSocket};
use tokio::sync::Notify;

use crate::ipaddr::Addr;
use crate::netstats;
use crate::runtime;
use crate::status::*;

/// `AsyncSocket::TCP`.
/// cbindgen:ignore
pub const KIND_STREAM: i32 = 0;
/// `AsyncSocket::UDP`.
/// cbindgen:ignore
pub const KIND_DATAGRAM: i32 = 1;

/// The read mask for [`wait`].
/// cbindgen:ignore
pub const WAIT_READ: u32 = PLAT_SOCKET_WAIT_READ;
/// The write mask for [`wait`].
/// cbindgen:ignore
pub const WAIT_WRITE: u32 = PLAT_SOCKET_WAIT_WRITE;

fn now_seconds() -> i64 {
    std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).map(|d| d.as_secs() as i64).unwrap_or(0)
}

fn to_v4(addr: Addr) -> SocketAddrV4 {
    SocketAddrV4::new(Ipv4Addr::from(addr.host()), addr.host_port())
}

fn from_v4(addr: SocketAddrV4) -> Addr {
    Addr::from_host(u32::from(*addr.ip()), addr.port())
}

fn is_in_progress(err: &io::Error) -> bool {
    if err.kind() == io::ErrorKind::WouldBlock {
        return true;
    }
    let code = winsock_of(err);
    code == PLAT_SOCK_EWOULDBLOCK || code == PLAT_SOCK_EINPROGRESS
}

fn io_error_status(err: &io::Error) -> Status {
    let code = winsock_of(err);
    if code == PLAT_SOCK_EWOULDBLOCK || code == PLAT_SOCK_EINPROGRESS {
        return WS_TIMED_OUT;
    }
    code as Status
}

fn record_status(status: &mut i32, err: &io::Error) -> Status {
    let code = winsock_of(err);
    if code == PLAT_SOCK_EWOULDBLOCK || code == PLAT_SOCK_EINPROGRESS {
        return WS_TIMED_OUT;
    }
    *status = code as i32;
    code as Status
}

enum SocketKindState {
    StreamUnbound(Option<RawSocket>),
    StreamListening { listener: Arc<TcpListener>, pending: Mutex<VecDeque<(TcpStream, SocketAddrV4)>> },
    StreamConnecting(Arc<TcpStream>),
    StreamConnected(Arc<TcpStream>),
    UdpUnbound(Option<RawSocket>),
    UdpBound(Arc<UdpSocket>),
    Closed,
}

impl std::fmt::Debug for SocketKindState {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::StreamUnbound(_) => f.write_str("StreamUnbound"),
            Self::StreamListening { .. } => f.write_str("StreamListening"),
            Self::StreamConnecting(_) => f.write_str("StreamConnecting"),
            Self::StreamConnected(_) => f.write_str("StreamConnected"),
            Self::UdpUnbound(_) => f.write_str("UdpUnbound"),
            Self::UdpBound(_) => f.write_str("UdpBound"),
            Self::Closed => f.write_str("Closed"),
        }
    }
}

struct SocketHandleInner {
    state: Mutex<SocketKindState>,
    closed: Notify,
}

/// Cloneable handle to an open Tokio socket, allowing [`wait`] and [`wait_for_connect`] to await readiness without
/// holding the socket's `mDataCrit` lock.
#[derive(Clone)]
pub struct SocketHandle(Arc<SocketHandleInner>);

impl std::fmt::Debug for SocketHandle {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let st = self.0.state.lock().unwrap_or_else(|e| e.into_inner());
        f.debug_tuple("SocketHandle").field(&*st).finish()
    }
}

impl SocketHandle {
    fn new(state: SocketKindState) -> Self {
        Self(Arc::new(SocketHandleInner { state: Mutex::new(state), closed: Notify::new() }))
    }

    fn from_stream(stream: TcpStream) -> Self {
        Self::new(SocketKindState::StreamConnected(Arc::new(stream)))
    }

    fn close(&self) {
        let prev = {
            let mut st = self.0.state.lock().unwrap_or_else(|e| e.into_inner());
            std::mem::replace(&mut *st, SocketKindState::Closed)
        };
        if let SocketKindState::StreamConnected(s) | SocketKindState::StreamConnecting(s) = prev {
            let _ = SockRef::from(&*s).shutdown(Shutdown::Write);
        }
        self.0.closed.notify_waiters();
    }
}

static START_COUNT: Mutex<i32> = Mutex::new(0);

/// `AsyncSocket::StartWinsock`: counts active users (Rust's std/tokio initializes Winsock automatically).
pub fn start() -> Status {
    let mut n = START_COUNT.lock().unwrap_or_else(|e| e.into_inner());
    *n += 1;
    WS_SUCCESS
}

/// `AsyncSocket::StopWinsock`: releases one user.
pub fn stop() -> Status {
    let mut n = START_COUNT.lock().unwrap_or_else(|e| e.into_inner());
    if *n > 0 {
        *n -= 1;
    }
    WS_SUCCESS
}

/// `WaitForRead` / `WaitForWrite`'s wait on a handle (the lock is not held): up to `timeout_ms` for `mask`; nothing
/// for a zero time or a closed socket.
pub fn wait(handle: Option<&SocketHandle>, mask: u32, timeout_ms: u32) {
    if timeout_ms == 0 {
        return;
    }
    let Some(handle) = handle else {
        return;
    };
    let dur = Duration::from_millis(u64::from(timeout_ms));
    enum WaitTarget {
        Stream(Arc<TcpStream>),
        Listener(Arc<TcpListener>),
        Udp(Arc<UdpSocket>),
        Ready,
        None,
    }
    let target = {
        let st = handle.0.state.lock().unwrap_or_else(|e| e.into_inner());
        match &*st {
            SocketKindState::StreamConnected(s) | SocketKindState::StreamConnecting(s) => {
                WaitTarget::Stream(Arc::clone(s))
            }
            SocketKindState::StreamListening { listener, pending } => {
                if !pending.lock().unwrap_or_else(|e| e.into_inner()).is_empty() {
                    WaitTarget::Ready
                } else if (mask & WAIT_READ) != 0 {
                    WaitTarget::Listener(Arc::clone(listener))
                } else {
                    WaitTarget::None
                }
            }
            SocketKindState::UdpBound(u) => WaitTarget::Udp(Arc::clone(u)),
            _ => WaitTarget::None,
        }
    };
    let interest = match (mask & WAIT_READ != 0, mask & WAIT_WRITE != 0) {
        (true, true) => Interest::READABLE | Interest::WRITABLE,
        (true, false) => Interest::READABLE,
        (false, true) => Interest::WRITABLE,
        (false, false) => return,
    };
    match target {
        WaitTarget::Ready | WaitTarget::None => {}
        WaitTarget::Stream(stream) => {
            let inner = Arc::clone(&handle.0);
            runtime::block_on(async move {
                let _ = tokio::time::timeout(dur, async {
                    tokio::select! {
                        _ = inner.closed.notified() => {}
                        _ = stream.ready(interest) => {}
                    }
                })
                .await;
            });
        }
        WaitTarget::Listener(listener) => {
            let inner = Arc::clone(&handle.0);
            let accepted = runtime::block_on(async move {
                tokio::time::timeout(dur, async {
                    tokio::select! {
                        _ = inner.closed.notified() => None,
                        res = listener.accept() => res.ok(),
                    }
                })
                .await
                .ok()
                .flatten()
            });
            if let Some((stream, SocketAddr::V4(v4))) = accepted {
                let st = handle.0.state.lock().unwrap_or_else(|e| e.into_inner());
                if let SocketKindState::StreamListening { pending, .. } = &*st {
                    pending.lock().unwrap_or_else(|e| e.into_inner()).push_back((stream, v4));
                }
            }
        }
        WaitTarget::Udp(udp) => {
            let inner = Arc::clone(&handle.0);
            runtime::block_on(async move {
                let _ = tokio::time::timeout(dur, async {
                    tokio::select! {
                        _ = inner.closed.notified() => {}
                        _ = udp.ready(interest) => {}
                    }
                })
                .await;
            });
        }
    }
}

/// `WaitForConnect`'s wait on a handle (the lock is not held): `WS_Success` when the connect finished, the connect's
/// error (or `WS_AsyncSocket_ConnectFailed` when the system gives none) when it failed, else `WS_TimedOut`.
pub fn wait_for_connect(handle: Option<&SocketHandle>, timeout_ms: u32) -> Status {
    let Some(handle) = handle else {
        return WS_ASYNC_SOCKET_INVALID_SOCKET;
    };
    let stream = {
        let st = handle.0.state.lock().unwrap_or_else(|e| e.into_inner());
        match &*st {
            SocketKindState::StreamConnected(_) => return WS_SUCCESS,
            SocketKindState::StreamConnecting(s) => Arc::clone(s),
            SocketKindState::Closed => return WS_ASYNC_SOCKET_INVALID_SOCKET,
            _ => return WS_TIMED_OUT,
        }
    };
    let dur = Duration::from_millis(u64::from(timeout_ms));
    let inner = Arc::clone(&handle.0);
    let ready = runtime::block_on(async move {
        tokio::time::timeout(dur, async {
            tokio::select! {
                _ = inner.closed.notified() => Err(WS_ASYNC_SOCKET_INVALID_SOCKET),
                res = stream.writable() => match res {
                    Ok(()) => match stream.take_error() {
                        Ok(Some(err)) => Err(io_error_status(&err)),
                        Ok(None) => match stream.peer_addr() {
                            Ok(_) => Ok(stream),
                            Err(err) => Err(io_error_status(&err)),
                        },
                        Err(err) => Err(io_error_status(&err)),
                    },
                    Err(err) => Err(io_error_status(&err)),
                }
            }
        })
        .await
    });
    match ready {
        Ok(Ok(stream)) => {
            let mut st = handle.0.state.lock().unwrap_or_else(|e| e.into_inner());
            if matches!(*st, SocketKindState::StreamConnecting(_)) {
                *st = SocketKindState::StreamConnected(stream);
            }
            WS_SUCCESS
        }
        Ok(Err(s)) => {
            if s == 0 {
                WS_ASYNC_SOCKET_CONNECT_FAILED
            } else {
                s
            }
        }
        Err(_elapsed) => WS_TIMED_OUT,
    }
}

/// WON's socket state, embedded in `AsyncSocket` (`mCore`).
#[derive(Debug)]
pub struct Socket {
    /// The active Tokio socket handle (`None` when closed).
    pub handle: Option<SocketHandle>,
    /// [`KIND_STREAM`] or [`KIND_DATAGRAM`].
    pub kind: i32,
    /// Connected (a stream connect was started or accepted; a datagram socket's peer was set).
    pub connected: bool,
    /// Opened since the last close.
    pub open: bool,
    /// The last socket error recorded (`WS_None` after an open).
    pub status: i32,
    /// When data last arrived (seconds since 1970; the original's 32-bit `time(NULL)`).
    pub last_recv_time: i64,
    /// When the first of the current run of blocked sends failed (0: the last send went out).
    pub first_blocked_send_time: i64,
}

impl Socket {
    /// A closed socket of `kind` (the constructor); counts it.
    pub fn new(kind: i32) -> Socket {
        netstats::add_constructed_sockets(1);
        Socket {
            handle: None,
            kind,
            connected: false,
            open: false,
            status: WS_NONE as i32,
            last_recv_time: now_seconds(),
            first_blocked_send_time: 0,
        }
    }

    /// The destructor's count.
    pub fn destroyed(&mut self) {
        netstats::add_constructed_sockets(-1);
    }

    pub fn is_valid(&self) -> bool {
        self.handle.is_some()
    }

    /// `GetLastSocketError`: the last recorded socket error.
    pub fn last_error(&mut self) -> Status {
        self.status as Status
    }

    fn record_error(&mut self, err: &io::Error) -> Status {
        record_status(&mut self.status, err)
    }

    /// Ensures a `UdpUnbound` socket is bound to `0.0.0.0:0` and registered on Tokio.
    fn ensure_udp_bound(&mut self) -> Result<Arc<UdpSocket>, Status> {
        let Some(handle) = self.handle.as_ref() else {
            return Err(WS_ASYNC_SOCKET_INVALID_SOCKET);
        };
        let mut st = handle.0.state.lock().unwrap_or_else(|e| e.into_inner());
        match &mut *st {
            SocketKindState::UdpBound(u) => Ok(Arc::clone(u)),
            SocketKindState::UdpUnbound(opt) => {
                let raw = opt.take().ok_or(WS_ASYNC_SOCKET_INVALID_SOCKET)?;
                let any = SockAddr::from(SocketAddrV4::new(Ipv4Addr::UNSPECIFIED, 0));
                if let Err(e) = raw.bind(&any) {
                    *opt = Some(raw);
                    return Err(record_status(&mut self.status, &e));
                }
                let std_udp: std::net::UdpSocket = raw.into();
                let _g = runtime::handle().enter();
                match UdpSocket::from_std(std_udp) {
                    Ok(udp) => {
                        let arc = Arc::new(udp);
                        *st = SocketKindState::UdpBound(Arc::clone(&arc));
                        Ok(arc)
                    }
                    Err(e) => Err(record_status(&mut self.status, &e)),
                }
            }
            _ => Err(WS_ASYNC_SOCKET_INVALID_SOCKET),
        }
    }

    /// `Open` after its close of a valid socket and before its open hook: a fresh non-blocking handle of the
    /// socket's kind (no linger for a stream, broadcast for a datagram). 0 or the error.
    pub fn open_handle(&mut self) -> Status {
        self.open = true;
        let state = match self.kind {
            KIND_STREAM => {
                let raw = match RawSocket::new(Domain::IPV4, Type::STREAM, Some(Protocol::TCP)) {
                    Ok(s) => s,
                    Err(e) => return self.record_error(&e),
                };
                if let Err(e) = raw.set_linger(None) {
                    return self.record_error(&e);
                }
                if let Err(e) = raw.set_nonblocking(true) {
                    return self.record_error(&e);
                }
                SocketKindState::StreamUnbound(Some(raw))
            }
            KIND_DATAGRAM => {
                let raw = match RawSocket::new(Domain::IPV4, Type::DGRAM, Some(Protocol::UDP)) {
                    Ok(s) => s,
                    Err(e) => return self.record_error(&e),
                };
                if let Err(e) = raw.set_broadcast(true) {
                    return self.record_error(&e);
                }
                if let Err(e) = raw.set_nonblocking(true) {
                    return self.record_error(&e);
                }
                SocketKindState::UdpUnbound(Some(raw))
            }
            _ => {
                self.status = WS_ASYNC_SOCKET_INVALID_SOCKET as i32;
                return WS_ASYNC_SOCKET_INVALID_SOCKET;
            }
        };
        self.handle = Some(SocketHandle::new(state));
        self.status = WS_NONE as i32;
        netstats::add_open_sockets(1);
        WS_SUCCESS
    }

    /// `Bind` on an open socket: address reuse when asked, then the bind. 0 or the error.
    pub fn bind(&mut self, addr: Addr, reuse: bool) -> Status {
        let Some(handle) = self.handle.as_ref() else {
            return WS_ASYNC_SOCKET_INVALID_SOCKET;
        };
        let target = SockAddr::from(to_v4(addr));
        let mut st = handle.0.state.lock().unwrap_or_else(|e| e.into_inner());
        match &mut *st {
            SocketKindState::StreamUnbound(Some(raw)) => {
                if reuse {
                    if let Err(e) = raw.set_reuse_address(true) {
                        return record_status(&mut self.status, &e);
                    }
                }
                if let Err(e) = raw.bind(&target) {
                    return record_status(&mut self.status, &e);
                }
                WS_SUCCESS
            }
            SocketKindState::UdpUnbound(opt) => {
                let Some(raw) = opt.take() else {
                    return WS_ASYNC_SOCKET_INVALID_SOCKET;
                };
                if reuse {
                    if let Err(e) = raw.set_reuse_address(true) {
                        *opt = Some(raw);
                        return record_status(&mut self.status, &e);
                    }
                }
                if let Err(e) = raw.bind(&target) {
                    *opt = Some(raw);
                    return record_status(&mut self.status, &e);
                }
                let std_udp: std::net::UdpSocket = raw.into();
                let _g = runtime::handle().enter();
                match UdpSocket::from_std(std_udp) {
                    Ok(udp) => {
                        *st = SocketKindState::UdpBound(Arc::new(udp));
                        WS_SUCCESS
                    }
                    Err(e) => record_status(&mut self.status, &e),
                }
            }
            _ => WS_ASYNC_SOCKET_INVALID_SOCKET,
        }
    }

    /// `Fn2B0E60` (connect) on an open socket: marks it connected and starts the connect. `WS_Success`,
    /// `WS_TimedOut` while a non-blocking connect is in progress, or the error.
    pub fn connect(&mut self, addr: Addr) -> Status {
        self.connected = true;
        if self.kind == KIND_DATAGRAM {
            let udp = match self.ensure_udp_bound() {
                Ok(u) => u,
                Err(s) => return s,
            };
            return match runtime::block_on(udp.connect(SocketAddr::V4(to_v4(addr)))) {
                Ok(()) => WS_SUCCESS,
                Err(e) => self.record_error(&e),
            };
        }
        let Some(handle) = self.handle.as_ref() else {
            return WS_ASYNC_SOCKET_INVALID_SOCKET;
        };
        let target = SockAddr::from(to_v4(addr));
        let mut st = handle.0.state.lock().unwrap_or_else(|e| e.into_inner());
        let SocketKindState::StreamUnbound(opt) = &mut *st else {
            return WS_ASYNC_SOCKET_INVALID_SOCKET;
        };
        let Some(raw) = opt.take() else {
            return WS_ASYNC_SOCKET_INVALID_SOCKET;
        };
        let in_progress = match raw.connect(&target) {
            Ok(()) => false,
            Err(e) if is_in_progress(&e) => true,
            Err(e) => {
                *opt = Some(raw);
                return record_status(&mut self.status, &e);
            }
        };
        let std_stream: std::net::TcpStream = raw.into();
        let _g = runtime::handle().enter();
        match TcpStream::from_std(std_stream) {
            Ok(stream) => {
                let arc = Arc::new(stream);
                *st = if in_progress {
                    SocketKindState::StreamConnecting(arc)
                } else {
                    SocketKindState::StreamConnected(arc)
                };
                if in_progress {
                    WS_TIMED_OUT
                } else {
                    WS_SUCCESS
                }
            }
            Err(e) => record_status(&mut self.status, &e),
        }
    }

    /// `Listen`.
    pub fn listen(&mut self, backlog: i32) -> Status {
        if !self.is_valid() {
            return WS_ASYNC_SOCKET_INVALID_SOCKET;
        }
        if self.kind == KIND_DATAGRAM {
            return WS_ASYNC_SOCKET_DATAGRAM_NOT_ALLOWED;
        }
        let Some(handle) = self.handle.as_ref() else {
            return WS_ASYNC_SOCKET_INVALID_SOCKET;
        };
        let mut st = handle.0.state.lock().unwrap_or_else(|e| e.into_inner());
        let SocketKindState::StreamUnbound(opt) = &mut *st else {
            return WS_ASYNC_SOCKET_INVALID_SOCKET;
        };
        let Some(raw) = opt.take() else {
            return WS_ASYNC_SOCKET_INVALID_SOCKET;
        };
        if let Err(e) = raw.listen(backlog.max(1)) {
            *opt = Some(raw);
            return record_status(&mut self.status, &e);
        }
        let std_listener: std::net::TcpListener = raw.into();
        let _g = runtime::handle().enter();
        match TcpListener::from_std(std_listener) {
            Ok(listener) => {
                *st = SocketKindState::StreamListening {
                    listener: Arc::new(listener),
                    pending: Mutex::new(VecDeque::new()),
                };
                WS_SUCCESS
            }
            Err(e) => record_status(&mut self.status, &e),
        }
    }

    /// `Accept`'s system part: a pending connection's handle (no linger, non-blocking) and the peer.
    pub fn accept(&mut self) -> Result<(SocketHandle, Addr), Status> {
        let Some(handle) = self.handle.as_ref() else {
            return Err(WS_ASYNC_SOCKET_INVALID_SOCKET);
        };
        let accepted = {
            let st = handle.0.state.lock().unwrap_or_else(|e| e.into_inner());
            let SocketKindState::StreamListening { listener, pending } = &*st else {
                return Err(WS_ASYNC_SOCKET_INVALID_SOCKET);
            };
            let popped = pending.lock().unwrap_or_else(|e| e.into_inner()).pop_front();
            if let Some(pair) = popped {
                Ok(pair)
            } else {
                let _g = runtime::handle().enter();
                let mut cx = Context::from_waker(Waker::noop());
                match listener.poll_accept(&mut cx) {
                    Poll::Ready(Ok((stream, SocketAddr::V4(v4)))) => Ok((stream, v4)),
                    Poll::Ready(Ok(_)) => Err(WS_ASYNC_SOCKET_INVALID_SOCKET),
                    Poll::Ready(Err(e)) => Err(record_status(&mut self.status, &e)),
                    Poll::Pending => Err(WS_TIMED_OUT),
                }
            }
        }?;
        let (stream, peer) = accepted;
        let _ = SockRef::from(&stream).set_linger(None);
        Ok((SocketHandle::from_stream(stream), from_v4(peer)))
    }

    /// The new socket of an accept takes the accepted handle: open and connected; counts it.
    pub fn adopt(&mut self, handle: SocketHandle) {
        self.handle = Some(handle);
        self.open = true;
        self.connected = true;
        netstats::add_open_sockets(1);
    }

    /// `Send`: the bytes the system takes (`*sent`); `WS_TimedOut` on a short stream send or a would-block (the
    /// first blocked send's time is kept), `WS_AsyncSocket_PartialSendTo` on a short datagram.
    pub fn send(&mut self, data: &[u8], sent: &mut i32) -> Status {
        if !self.is_valid() {
            return WS_ASYNC_SOCKET_INVALID_SOCKET;
        }
        enum SendTarget {
            Stream(Arc<TcpStream>),
            Udp(Arc<UdpSocket>),
        }
        let target = {
            let handle = self.handle.as_ref().expect("valid");
            let st = handle.0.state.lock().unwrap_or_else(|e| e.into_inner());
            match &*st {
                SocketKindState::StreamConnected(s) | SocketKindState::StreamConnecting(s) => {
                    SendTarget::Stream(Arc::clone(s))
                }
                SocketKindState::UdpBound(u) => SendTarget::Udp(Arc::clone(u)),
                _ => return WS_ASYNC_SOCKET_INVALID_SOCKET,
            }
        };
        let res = match target {
            SendTarget::Stream(s) => s.try_write(data),
            SendTarget::Udp(u) => match u.try_send(data) {
                Err(e) if e.kind() == io::ErrorKind::WouldBlock => SockRef::from(&*u).send(data),
                other => other,
            },
        };
        match res {
            Ok(n) => {
                self.first_blocked_send_time = 0;
                netstats::add_bytes_sent(n as i64);
                *sent = n as i32;
                if n < data.len() {
                    if self.kind == KIND_DATAGRAM {
                        return WS_ASYNC_SOCKET_PARTIAL_SEND_TO;
                    }
                    return WS_TIMED_OUT;
                }
                WS_SUCCESS
            }
            Err(e) => {
                if self.first_blocked_send_time == 0 {
                    self.first_blocked_send_time = now_seconds();
                }
                self.record_error(&e)
            }
        }
    }

    /// `Recv`: the bytes received (`*received`); `WS_AsyncSocket_Shutdown` when the peer closed, `WS_TimedOut` on a
    /// short stream read or a would-block.
    pub fn recv(&mut self, buffer: &mut [u8], received: &mut i32) -> Status {
        if !self.is_valid() {
            return WS_ASYNC_SOCKET_INVALID_SOCKET;
        }
        enum RecvTarget {
            Stream(Arc<TcpStream>),
            Udp(Arc<UdpSocket>),
        }
        let target = {
            let handle = self.handle.as_ref().expect("valid");
            let st = handle.0.state.lock().unwrap_or_else(|e| e.into_inner());
            match &*st {
                SocketKindState::StreamConnected(s) | SocketKindState::StreamConnecting(s) => {
                    RecvTarget::Stream(Arc::clone(s))
                }
                SocketKindState::UdpBound(u) => RecvTarget::Udp(Arc::clone(u)),
                _ => return WS_ASYNC_SOCKET_INVALID_SOCKET,
            }
        };
        let res = match target {
            RecvTarget::Stream(s) => s.try_read(buffer),
            RecvTarget::Udp(u) => u.try_recv(buffer),
        };
        match res {
            Ok(0) => WS_ASYNC_SOCKET_SHUTDOWN,
            Ok(n) => {
                netstats::add_bytes_received(n as i64);
                self.last_recv_time = now_seconds();
                *received = n as i32;
                if n != buffer.len() && self.kind == KIND_STREAM {
                    return WS_TIMED_OUT;
                }
                WS_SUCCESS
            }
            Err(e) => self.record_error(&e),
        }
    }

    /// `SendTo`'s and `RecvFrom`'s first test: a stream socket may not.
    pub fn datagram_only(&self) -> Status {
        if self.kind == KIND_STREAM {
            WS_ASYNC_SOCKET_STREAM_NOT_ALLOWED
        } else {
            WS_SUCCESS
        }
    }

    /// `SendTo` on an open datagram socket: `WS_AsyncSocket_PartialSendTo` when not all went.
    pub fn send_to(&mut self, data: &[u8], to: Addr) -> Status {
        let udp = match self.ensure_udp_bound() {
            Ok(u) => u,
            Err(s) => return s,
        };
        let target = to_v4(to);
        let res = match udp.try_send_to(data, SocketAddr::V4(target)) {
            Err(e) if e.kind() == io::ErrorKind::WouldBlock => {
                SockRef::from(&*udp).send_to(data, &SockAddr::from(target))
            }
            other => other,
        };
        match res {
            Ok(n) => {
                netstats::add_bytes_sent(n as i64);
                if n == data.len() {
                    WS_SUCCESS
                } else {
                    WS_ASYNC_SOCKET_PARTIAL_SEND_TO
                }
            }
            Err(e) => self.record_error(&e),
        }
    }

    /// `RecvFrom`: one datagram and its sender (`*from` set on success).
    pub fn recv_from(&mut self, buffer: &mut [u8], from: &mut Option<Addr>, received: &mut i32) -> Status {
        let s = self.datagram_only();
        if s != WS_SUCCESS {
            return s;
        }
        if !self.is_valid() {
            return WS_ASYNC_SOCKET_INVALID_SOCKET;
        }
        let udp = match self.ensure_udp_bound() {
            Ok(u) => u,
            Err(s) => return s,
        };
        match udp.try_recv_from(buffer) {
            Ok((n, SocketAddr::V4(peer))) => {
                netstats::add_bytes_received(n as i64);
                *from = Some(from_v4(peer));
                *received = n as i32;
                WS_SUCCESS
            }
            Ok((n, _)) => {
                netstats::add_bytes_received(n as i64);
                *from = Some(Addr::default());
                *received = n as i32;
                WS_SUCCESS
            }
            Err(e) => self.record_error(&e),
        }
    }

    /// `ClosePrv`: shuts the sending side down and closes the handle; the socket is closed and not connected.
    pub fn close_handle(&mut self) {
        if let Some(handle) = self.handle.take() {
            handle.close();
            netstats::add_open_sockets(-1);
        }
        self.connected = false;
        self.open = false;
    }

    /// `Disconnect` of a datagram socket: dissolves its peer; false when closed or unsupported.
    pub fn dissolve_peer(&mut self) -> bool {
        let Some(handle) = self.handle.as_ref() else {
            return false;
        };
        let udp = {
            let st = handle.0.state.lock().unwrap_or_else(|e| e.into_inner());
            match &*st {
                SocketKindState::UdpBound(u) => Arc::clone(u),
                _ => return false,
            }
        };
        runtime::block_on(udp.connect(SocketAddr::V4(SocketAddrV4::new(Ipv4Addr::UNSPECIFIED, 0)))).is_ok()
    }

    /// `GetLocalPort`: the bound port in host order, 0 for a closed or unbound socket.
    pub fn local_port(&self) -> u16 {
        let Some(handle) = self.handle.as_ref() else {
            return 0;
        };
        let st = handle.0.state.lock().unwrap_or_else(|e| e.into_inner());
        match &*st {
            SocketKindState::StreamUnbound(Some(raw)) | SocketKindState::UdpUnbound(Some(raw)) => {
                raw.local_addr().ok().and_then(|a| a.as_socket_ipv4()).map_or(0, |a| a.port())
            }
            SocketKindState::StreamListening { listener, .. } => listener.local_addr().map_or(0, |a| a.port()),
            SocketKindState::StreamConnecting(s) | SocketKindState::StreamConnected(s) => {
                s.local_addr().map_or(0, |a| a.port())
            }
            SocketKindState::UdpBound(u) => u.local_addr().map_or(0, |a| a.port()),
            _ => 0,
        }
    }

    /// `SetBroadcast`.
    pub fn set_broadcast(&mut self, on: bool) -> Status {
        let Some(handle) = self.handle.as_ref() else {
            return WS_ASYNC_SOCKET_INVALID_SOCKET;
        };
        let st = handle.0.state.lock().unwrap_or_else(|e| e.into_inner());
        let res = match &*st {
            SocketKindState::UdpUnbound(Some(raw)) => raw.set_broadcast(on),
            SocketKindState::UdpBound(u) => u.set_broadcast(on),
            _ => return WS_ASYNC_SOCKET_INVALID_SOCKET,
        };
        match res {
            Ok(()) => WS_SUCCESS,
            Err(e) => record_status(&mut self.status, &e),
        }
    }

    /// `SetNagling`: Nagle's algorithm on or off (TCP_NODELAY off or on).
    pub fn set_nagling(&mut self, on: bool) -> Status {
        let Some(handle) = self.handle.as_ref() else {
            return WS_ASYNC_SOCKET_INVALID_SOCKET;
        };
        let st = handle.0.state.lock().unwrap_or_else(|e| e.into_inner());
        let res = match &*st {
            SocketKindState::StreamUnbound(Some(raw)) => raw.set_tcp_nodelay(!on),
            SocketKindState::StreamConnecting(s) | SocketKindState::StreamConnected(s) => s.set_nodelay(!on),
            _ => return WS_ASYNC_SOCKET_INVALID_SOCKET,
        };
        match res {
            Ok(()) => WS_SUCCESS,
            Err(e) => record_status(&mut self.status, &e),
        }
    }
}

/// The bytes of a raw (pointer, length) pair; empty for a null pointer or a length of 0 or less.
///
/// # Safety
/// `data` holds `length` bytes when `length > 0`.
pub unsafe fn raw<'a>(data: *const c_void, length: i32) -> &'a [u8] {
    if data.is_null() || length <= 0 {
        &[]
    } else {
        // SAFETY: the caller's contract
        unsafe { std::slice::from_raw_parts(data.cast(), length as usize) }
    }
}

/// As [`raw`], writable.
///
/// # Safety
/// `data` has room for `length` bytes when `length > 0`.
pub unsafe fn raw_mut<'a>(data: *mut c_void, length: i32) -> &'a mut [u8] {
    if data.is_null() || length <= 0 {
        &mut []
    } else {
        // SAFETY: the caller's contract
        unsafe { std::slice::from_raw_parts_mut(data.cast(), length as usize) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{Duration, Instant};

    fn loopback(port: u16) -> Addr {
        Addr::from_host(0x7f00_0001, port)
    }

    fn retry(mut f: impl FnMut() -> Status, handle: Option<&SocketHandle>, mask: u32) -> Status {
        let end = Instant::now() + Duration::from_secs(2);
        loop {
            let s = f();
            if s != WS_TIMED_OUT || Instant::now() > end {
                return s;
            }
            wait(handle, mask, 50);
        }
    }

    fn stream_pair() -> (Socket, Socket, Socket) {
        let mut listener = Socket::new(KIND_STREAM);
        assert_eq!(listener.open_handle(), WS_SUCCESS);
        assert_eq!(listener.bind(loopback(0), true), WS_SUCCESS);
        let port = listener.local_port();
        assert_ne!(port, 0);
        assert_eq!(listener.listen(5), WS_SUCCESS);
        let mut client = Socket::new(KIND_STREAM);
        assert_eq!(client.open_handle(), WS_SUCCESS);
        let s = client.connect(loopback(port));
        assert!(s == WS_SUCCESS || s == WS_TIMED_OUT, "{s}");
        assert!(client.connected);
        assert_eq!(wait_for_connect(client.handle.as_ref(), 2000), WS_SUCCESS);
        assert_eq!(client.set_nagling(false), WS_SUCCESS);
        wait(listener.handle.as_ref(), WAIT_READ, 2000);
        let (handle, peer) = listener.accept().unwrap();
        assert_eq!(peer.host(), 0x7f00_0001);
        assert_eq!(peer.host_port(), client.local_port());
        let mut server = Socket::new(KIND_STREAM);
        server.adopt(handle);
        assert!(server.open && server.connected);
        (listener, client, server)
    }

    #[test]
    fn start_and_stop_count_users() {
        assert_eq!(start(), WS_SUCCESS);
        let users = *START_COUNT.lock().unwrap();
        assert_eq!(start(), WS_SUCCESS);
        assert_eq!(start(), WS_SUCCESS);
        assert!(*START_COUNT.lock().unwrap() >= users + 2);
        assert_eq!(stop(), WS_SUCCESS);
        assert_eq!(stop(), WS_SUCCESS);
        assert!(*START_COUNT.lock().unwrap() >= 1);
    }

    #[test]
    fn stream_exchange_shutdown_and_refusal() {
        start();
        let (mut listener, mut client, mut server) = stream_pair();
        let mut buffer = [0u8; 64];
        let mut n = -1;
        // nothing queued: would block
        assert_eq!(server.recv(&mut buffer, &mut n), WS_TIMED_OUT);
        assert_eq!(n, -1);
        let message = b"hello, WON\0";
        let mut sent = 0;
        let ch = client.handle.clone();
        assert_eq!(retry(|| client.send(message, &mut sent), ch.as_ref(), WAIT_WRITE), WS_SUCCESS);
        assert_eq!(sent, message.len() as i32);
        assert_eq!(client.first_blocked_send_time, 0);
        let h = server.handle.clone();
        let mut got = 0;
        assert_eq!(retry(|| server.recv(&mut buffer[..message.len()], &mut got), h.as_ref(), WAIT_READ), WS_SUCCESS);
        assert_eq!(&buffer[..message.len()], message);
        // a read asking for more than is there is short: WS_TimedOut with the count
        assert_eq!(retry(|| client.send(b"ab", &mut sent), ch.as_ref(), WAIT_WRITE), WS_SUCCESS);
        wait(h.as_ref(), WAIT_READ, 1000);
        std::thread::sleep(Duration::from_millis(20));
        assert_eq!(server.recv(&mut buffer, &mut got), WS_TIMED_OUT);
        assert_eq!(got, 2);
        // datagram calls on a stream socket
        let mut from = None;
        assert_eq!(server.datagram_only(), WS_ASYNC_SOCKET_STREAM_NOT_ALLOWED);
        assert_eq!(server.recv_from(&mut buffer, &mut from, &mut got), WS_ASYNC_SOCKET_STREAM_NOT_ALLOWED);
        // the peer closes
        client.close_handle();
        assert!(!client.is_valid() && !client.connected && !client.open);
        assert_eq!(client.send(b"x", &mut sent), WS_ASYNC_SOCKET_INVALID_SOCKET);
        assert_eq!(client.local_port(), 0);
        assert_eq!(retry(|| server.recv(&mut buffer, &mut got), h.as_ref(), WAIT_READ), WS_ASYNC_SOCKET_SHUTDOWN);
        // a port nobody listens on
        let port = listener.local_port();
        listener.close_handle();
        assert_eq!(listener.listen(1), WS_ASYNC_SOCKET_INVALID_SOCKET);
        let mut refused = Socket::new(KIND_STREAM);
        assert_eq!(refused.open_handle(), WS_SUCCESS);
        let mut s = refused.connect(loopback(port));
        if s == WS_TIMED_OUT || s == WS_SUCCESS {
            s = wait_for_connect(refused.handle.as_ref(), 3000);
        }
        assert_eq!(s, 10061);
        assert_eq!(wait_for_connect(None, 10), WS_ASYNC_SOCKET_INVALID_SOCKET);
        for x in [&mut refused, &mut server] {
            x.close_handle();
            x.destroyed();
        }
        client.destroyed();
        listener.destroyed();
    }

    #[test]
    fn datagrams() {
        start();
        let mut receiver = Socket::new(KIND_DATAGRAM);
        assert_eq!(receiver.open_handle(), WS_SUCCESS);
        assert_eq!(receiver.bind(loopback(0), false), WS_SUCCESS);
        let port = receiver.local_port();
        let mut sender = Socket::new(KIND_DATAGRAM);
        assert_eq!(sender.open_handle(), WS_SUCCESS);
        assert_eq!(sender.bind(loopback(0), false), WS_SUCCESS);
        assert_eq!(sender.datagram_only(), WS_SUCCESS);
        assert_eq!(sender.send_to(b"datagram\0", loopback(port)), WS_SUCCESS);
        let mut buffer = [0u8; 64];
        let mut from = None;
        let mut n = 0;
        let h = receiver.handle.clone();
        assert_eq!(retry(|| receiver.recv_from(&mut buffer, &mut from, &mut n), h.as_ref(), WAIT_READ), WS_SUCCESS);
        assert_eq!(&buffer[..n as usize], b"datagram\0");
        assert_eq!(from.unwrap(), loopback(sender.local_port()));
        // a datagram socket with no peer cannot send
        let mut sent = 0;
        assert_ne!(receiver.send(b"d", &mut sent), WS_SUCCESS);
        assert_eq!(receiver.listen(1), WS_ASYNC_SOCKET_DATAGRAM_NOT_ALLOWED);
        assert_eq!(receiver.set_broadcast(false), WS_SUCCESS);
        // a peer set and dissolved
        assert_eq!(sender.connect(loopback(port)), WS_SUCCESS);
        assert_eq!(sender.send(b"peer", &mut sent), WS_SUCCESS);
        assert!(sender.dissolve_peer() || cfg!(not(windows)));
        sender.close_handle();
        assert!(!sender.dissolve_peer());
        receiver.close_handle();
        let mut closed = Socket::new(KIND_DATAGRAM);
        assert_eq!(closed.recv_from(&mut buffer, &mut from, &mut n), WS_ASYNC_SOCKET_INVALID_SOCKET);
    }

    #[test]
    fn a_kind_without_a_socket_fails_to_open() {
        start();
        let mut odd = Socket::new(7);
        let s = odd.open_handle();
        assert!(odd.open && !odd.is_valid());
        let _ = s;
    }
}
