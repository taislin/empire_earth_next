//! PlatSocket on BSD sockets. Errors are `io::Error`s, kept in Winsock's numbering per thread (`winsock_of`). Readiness
//! events emulate WSAEventSelect with one poll thread, started by the first PlatSocketSelectEvent: each registered
//! socket is "armed" until the poll finds it ready, then its event is set and it is disarmed until the next receive or
//! accept on it re-arms it (Winsock's re-enabling rule: a recv that leaves data behind signals again). A self-pipe
//! wakes the poll when the set changes. Sends never raise SIGPIPE (MSG_NOSIGNAL / SO_NOSIGPIPE). Stream sockets get
//! SO_REUSEADDR: a listening port whose last connection is in TIME_WAIT binds again at once, as on Windows (Linux
//! refuses it for a minute without; the headless simulation's benches bind one port pair per slot, game after game).
//! Two live listeners still cannot share a port.

#![allow(clippy::unnecessary_cast)]

pub use super::shared::*;

use crate::plat_sys::constants::*;
use crate::plat_sys::last_error::errno;
use crate::plat_sys::thread::imp::{PlatEvent, PlatEventSet};
use socket2::SockRef;
use std::cell::Cell;
use std::collections::BTreeMap;
use std::ffi::{c_int, c_void};
use std::io;
use std::mem::size_of;
use std::os::fd::BorrowedFd;
use std::sync::Mutex;
use std::time::Instant;

#[cfg(target_os = "linux")]
const SEND_FLAGS: c_int = libc::MSG_NOSIGNAL;
#[cfg(not(target_os = "linux"))]
const SEND_FLAGS: c_int = 0;

thread_local! {
    static SOCKET_ERROR: Cell<u32> = const { Cell::new(0) };
}

/// Makes `code` the thread's socket error (`PlatSocketLastError`).
pub fn set_last_error(code: u32) {
    SOCKET_ERROR.with(|e| e.set(code));
}

/// Winsock's number for an error: by its `io::ErrorKind`; the errno values std files under no kind of their own (or
/// under one shared with codes Winsock tells apart) by the table below.
pub fn winsock_of(error: &io::Error) -> u32 {
    use io::ErrorKind as K;
    let by_kind = match error.kind() {
        K::Interrupted => PLAT_SOCK_EINTR,
        K::PermissionDenied => PLAT_SOCK_EACCES,
        K::InvalidInput => PLAT_SOCK_EINVAL,
        K::WouldBlock => PLAT_SOCK_EWOULDBLOCK,
        K::AddrInUse => PLAT_SOCK_EADDRINUSE,
        K::AddrNotAvailable => PLAT_SOCK_EADDRNOTAVAIL,
        K::NetworkDown => PLAT_SOCK_ENETDOWN,
        K::NetworkUnreachable => PLAT_SOCK_ENETUNREACH,
        K::ConnectionAborted => PLAT_SOCK_ECONNABORTED,
        K::ConnectionReset | K::BrokenPipe => PLAT_SOCK_ECONNRESET,
        K::OutOfMemory => PLAT_SOCK_ENOBUFS,
        K::NotConnected => PLAT_SOCK_ENOTCONN,
        K::TimedOut => PLAT_SOCK_ETIMEDOUT,
        K::ConnectionRefused => PLAT_SOCK_ECONNREFUSED,
        K::HostUnreachable => PLAT_SOCK_EHOSTUNREACH,
        K::InvalidFilename => PLAT_SOCK_ENAMETOOLONG,
        K::DirectoryNotEmpty => PLAT_SOCK_ENOTEMPTY,
        K::QuotaExceeded => PLAT_SOCK_EDQUOT,
        K::StaleNetworkFileHandle => PLAT_SOCK_ESTALE,
        _ => 0,
    };
    if by_kind != 0 {
        return by_kind;
    }
    #[rustfmt::skip]
    const TABLE: &[(i32, u32)] = &[
        (libc::EINPROGRESS, PLAT_SOCK_EWOULDBLOCK), // a non-blocking connect: Winsock says WSAEWOULDBLOCK (its kind,
                                                    // InProgress, is not stable yet)
        (libc::EBADF, PLAT_SOCK_EBADF),
        (libc::EFAULT, PLAT_SOCK_EFAULT),
        (libc::EMFILE, PLAT_SOCK_EMFILE),
        (libc::ENFILE, PLAT_SOCK_EMFILE),
        (libc::EALREADY, PLAT_SOCK_EALREADY),
        (libc::ENOTSOCK, PLAT_SOCK_ENOTSOCK),
        (libc::EMSGSIZE, PLAT_SOCK_EMSGSIZE),
        (libc::EOPNOTSUPP, PLAT_SOCK_EOPNOTSUPP),
        (libc::ENOBUFS, PLAT_SOCK_ENOBUFS),
        (libc::EISCONN, PLAT_SOCK_EISCONN),
        (libc::EDESTADDRREQ, PLAT_SOCK_EDESTADDRREQ),
        (libc::EPROTOTYPE, PLAT_SOCK_EPROTOTYPE),
        (libc::ENOPROTOOPT, PLAT_SOCK_ENOPROTOOPT),
        (libc::EPROTONOSUPPORT, PLAT_SOCK_EPROTONOSUPPORT),
        (libc::ESOCKTNOSUPPORT, PLAT_SOCK_ESOCKTNOSUPPORT),
        (libc::EPFNOSUPPORT, PLAT_SOCK_EPFNOSUPPORT),
        (libc::EAFNOSUPPORT, PLAT_SOCK_EAFNOSUPPORT),
        (libc::ENETRESET, PLAT_SOCK_ENETRESET),
        (libc::ESHUTDOWN, PLAT_SOCK_ESHUTDOWN),
        (libc::ETOOMANYREFS, PLAT_SOCK_ETOOMANYREFS),
        (libc::ELOOP, PLAT_SOCK_ELOOP),
        (libc::EHOSTDOWN, PLAT_SOCK_EHOSTDOWN),
        (libc::EUSERS, PLAT_SOCK_EUSERS),
        (libc::EREMOTE, PLAT_SOCK_EREMOTE),
    ];
    let errno = error.raw_os_error().unwrap_or(0);
    TABLE.iter().find(|(e, _)| *e == errno).map_or(PLAT_SOCK_OTHER, |(_, w)| *w)
}

/// Winsock's number for an errno value ([`winsock_of`]).
pub fn winsock_error(errno: i32) -> u32 {
    winsock_of(&io::Error::from_raw_os_error(errno))
}

/// Records `error` as the thread's socket error -> 0 (a failed call's result).
pub fn fail(error: &io::Error) -> i32 {
    set_last_error(winsock_of(error));
    0
}

/// The name of a network-order address into `host` (`getnameinfo`, a name required) -> false when there is none.
pub fn name_of(address: u32, host: &mut [u8]) -> bool {
    let address = PlatSockAddrIn { mFamily: PLAT_AF_INET, mPort: 0, mAddress: address, mZero: [0; 8] };
    let native = to_native(&address);
    // SAFETY: a sockaddr_in of its size, the host buffer of its length, no service
    unsafe {
        libc::getnameinfo(
            (&raw const native).cast(),
            SOCKADDR_SIZE,
            host.as_mut_ptr().cast(),
            host.len() as _,
            std::ptr::null_mut(),
            0,
            libc::NI_NAMEREQD,
        ) == 0
    }
}

/// Records errno as the thread's socket error -> 0.
fn fail_errno() -> i32 {
    fail(&io::Error::from_raw_os_error(errno()))
}

fn fd(socket: PlatSocket) -> c_int {
    socket as c_int
}

fn sockaddr_in_zeroed() -> libc::sockaddr_in {
    // SAFETY: `libc::sockaddr_in` is a plain C struct where all-zeroes is valid.
    unsafe { std::mem::zeroed() }
}

fn to_native(address: &PlatSockAddrIn) -> libc::sockaddr_in {
    let mut out = sockaddr_in_zeroed();
    #[cfg(target_vendor = "apple")]
    {
        out.sin_len = size_of::<libc::sockaddr_in>() as u8;
    }
    out.sin_family = libc::AF_INET as libc::sa_family_t;
    out.sin_port = address.mPort;
    out.sin_addr.s_addr = address.mAddress;
    out
}

fn from_native(address: &libc::sockaddr_in) -> PlatSockAddrIn {
    PlatSockAddrIn { mFamily: PLAT_AF_INET, mPort: address.sin_port, mAddress: address.sin_addr.s_addr, mZero: [0; 8] }
}

const SOCKADDR_SIZE: libc::socklen_t = size_of::<libc::sockaddr_in>() as libc::socklen_t;

// ---- readiness events

#[derive(Clone, Copy)]
struct Registration {
    event: usize, // *mut PlatEvent, as an integer: the map is Send
    armed: bool,
}

struct PollState {
    registrations: BTreeMap<c_int, Registration>,
    wake_pipe: [c_int; 2],
    started: bool,
}

// never dropped: a detached poll thread keeps reading it while exit() runs
static POLL: Mutex<PollState> =
    Mutex::new(PollState { registrations: BTreeMap::new(), wake_pipe: [-1, -1], started: false });

fn wake(state: &PollState) {
    if state.wake_pipe[1] >= 0 {
        let c = 0u8;
        unsafe { libc::write(state.wake_pipe[1], (&raw const c).cast(), 1) };
    }
}

fn poll_thread() {
    let wake_read = POLL.lock().unwrap().wake_pipe[0];
    let mut fds: Vec<libc::pollfd> = Vec::new();
    loop {
        fds.clear();
        fds.push(libc::pollfd { fd: wake_read, events: libc::POLLIN, revents: 0 });
        {
            let state = POLL.lock().unwrap();
            for (&socket, registration) in &state.registrations {
                if registration.armed {
                    fds.push(libc::pollfd { fd: socket, events: libc::POLLIN, revents: 0 });
                }
            }
        }
        // SAFETY: `fds` is a valid slice of pollfds; `wake_read` is our open pipe fd.
        unsafe {
            if libc::poll(fds.as_mut_ptr(), fds.len() as libc::nfds_t, -1) < 0 {
                continue;
            }
            if fds[0].revents & libc::POLLIN != 0 {
                let mut buffer = [0u8; 64];
                while libc::read(wake_read, buffer.as_mut_ptr().cast(), buffer.len()) > 0 {}
            }
        }
        let mut state = POLL.lock().unwrap();
        for entry in &fds[1..] {
            if entry.revents & (libc::POLLIN | libc::POLLHUP | libc::POLLERR) == 0 {
                continue;
            }
            match state.registrations.get_mut(&entry.fd) {
                Some(registration) if registration.armed => {
                    registration.armed = false;
                    unsafe { PlatEventSet(registration.event as *mut PlatEvent) };
                }
                _ => {} // closed or re-registered meanwhile
            }
        }
    }
}

fn start_poll_thread(state: &mut PollState) -> bool {
    if state.started {
        return true;
    }
    let mut pipe = [-1 as c_int; 2];
    // SAFETY: `pipe` is a valid 2-element array; `fcntl` operates on the newly created pipe fds.
    unsafe {
        if libc::pipe(pipe.as_mut_ptr()) != 0 {
            return false;
        }
        for descriptor in pipe {
            libc::fcntl(descriptor, libc::F_SETFL, libc::fcntl(descriptor, libc::F_GETFL) | libc::O_NONBLOCK);
            libc::fcntl(descriptor, libc::F_SETFD, libc::FD_CLOEXEC);
        }
    }
    state.wake_pipe = pipe;
    state.started = std::thread::Builder::new().spawn(poll_thread).is_ok();
    state.started
}

/// A receive or accept on the socket: arm its event again.
fn rearm(socket: PlatSocket) {
    let mut state = POLL.lock().unwrap();
    let mut woken = false;
    if let Some(registration) = state.registrations.get_mut(&fd(socket)) {
        if !registration.armed {
            registration.armed = true;
            woken = true;
        }
    }
    if woken {
        wake(&state);
    }
}

/// A new or accepted socket: closed on exec, and (Apple) sends never raise SIGPIPE.
fn prepare(socket: c_int) {
    // SAFETY: a socket this layer just made, borrowed for the calls
    let borrowed = unsafe { BorrowedFd::borrow_raw(socket) };
    let s = SockRef::from(&borrowed);
    let _ = s.set_cloexec(true);
    #[cfg(target_vendor = "apple")]
    let _ = s.set_nosigpipe(true);
}

pub unsafe fn PlatSocketStartup() -> i32 {
    1
}

pub unsafe fn PlatSocketCleanup() -> i32 {
    1
}

pub unsafe fn PlatSocketLastError() -> u32 {
    SOCKET_ERROR.with(Cell::get)
}

pub unsafe fn PlatSocketOpen(kind: i32) -> PlatSocket {
    let socket =
        libc::socket(libc::AF_INET, if kind == PLAT_SOCKET_STREAM { libc::SOCK_STREAM } else { libc::SOCK_DGRAM }, 0);
    if socket < 0 {
        fail_errno();
        return PLAT_SOCKET_INVALID;
    }
    prepare(socket);
    if kind == PLAT_SOCKET_STREAM {
        let _ = SockRef::from(&BorrowedFd::borrow_raw(socket)).set_reuse_address(true);
    }
    socket as PlatSocket
}

pub unsafe fn PlatSocketClose(socket: PlatSocket) -> i32 {
    {
        let mut state = POLL.lock().unwrap();
        if state.registrations.remove(&fd(socket)).is_some() {
            wake(&state);
        }
    }
    if libc::close(fd(socket)) == 0 {
        1
    } else {
        fail_errno()
    }
}

pub unsafe fn PlatSocketBind(socket: PlatSocket, address: *const PlatSockAddrIn) -> i32 {
    let native = to_native(&*address);
    if libc::bind(fd(socket), (&raw const native).cast(), SOCKADDR_SIZE) == 0 {
        1
    } else {
        fail_errno()
    }
}

pub unsafe fn PlatSocketListen(socket: PlatSocket, backlog: i32) -> i32 {
    let backlog = if backlog == PLAT_SOCKET_MAX_BACKLOG { libc::SOMAXCONN } else { backlog };
    if libc::listen(fd(socket), backlog) == 0 {
        1
    } else {
        fail_errno()
    }
}

pub unsafe fn PlatSocketAccept(socket: PlatSocket, peer: *mut PlatSockAddrIn) -> PlatSocket {
    let mut native = sockaddr_in_zeroed();
    let mut length = SOCKADDR_SIZE;
    let accepted = libc::accept(fd(socket), (&raw mut native).cast(), &mut length);
    let error = errno();
    rearm(socket);
    if accepted < 0 {
        set_last_error(winsock_error(error));
        return PLAT_SOCKET_INVALID;
    }
    prepare(accepted);
    // Winsock: the accepted socket takes the listening socket's blocking mode (and its event selection, which the
    // game replaces right away; not carried over here)
    if SockRef::from(&BorrowedFd::borrow_raw(fd(socket))).nonblocking().unwrap_or(false) {
        let _ = SockRef::from(&BorrowedFd::borrow_raw(accepted)).set_nonblocking(true);
    }
    if !peer.is_null() {
        *peer = from_native(&native);
    }
    accepted as PlatSocket
}

pub unsafe fn PlatSocketConnect(socket: PlatSocket, address: *const PlatSockAddrIn) -> i32 {
    let native = to_native(&*address);
    loop {
        if libc::connect(fd(socket), (&raw const native).cast(), SOCKADDR_SIZE) == 0 {
            return 1;
        }
        if errno() != libc::EINTR {
            return fail_errno();
        }
    }
}

pub unsafe fn PlatSocketGetName(socket: PlatSocket, out: *mut PlatSockAddrIn) -> i32 {
    let mut native = sockaddr_in_zeroed();
    let mut length = SOCKADDR_SIZE;
    if libc::getsockname(fd(socket), (&raw mut native).cast(), &mut length) != 0 {
        return fail_errno();
    }
    if !out.is_null() {
        *out = from_native(&native);
    }
    1
}

pub unsafe fn PlatSocketShutdown(socket: PlatSocket, how: i32) -> i32 {
    let how = match how {
        PLAT_SOCKET_SHUT_RECEIVE => libc::SHUT_RD,
        PLAT_SOCKET_SHUT_SEND => libc::SHUT_WR,
        _ => libc::SHUT_RDWR,
    };
    if libc::shutdown(fd(socket), how) == 0 {
        1
    } else {
        fail_errno()
    }
}

/// The ready conditions for a `poll` result, restricted to `mask`. A reset or closed stream counts as readable (the
/// receive then tells which). A failed connect is except only on Winsock, while poll adds POLLOUT: when EXCEPT is
/// asked for it wins over WRITE; otherwise the socket counts as writable (the send then fails with the reason).
pub fn ready_of(revents: i16, mask: u32) -> u32 {
    let mut ready = 0u32;
    if revents & libc::POLLIN != 0 {
        ready |= PLAT_SOCKET_WAIT_READ;
    }
    if revents & libc::POLLOUT != 0 {
        ready |= PLAT_SOCKET_WAIT_WRITE;
    }
    if revents & (libc::POLLERR | libc::POLLHUP) != 0 {
        ready |= PLAT_SOCKET_WAIT_READ;
        if mask & PLAT_SOCKET_WAIT_EXCEPT != 0 {
            ready = (ready & !PLAT_SOCKET_WAIT_WRITE) | PLAT_SOCKET_WAIT_EXCEPT;
        } else {
            ready |= PLAT_SOCKET_WAIT_WRITE;
        }
    }
    ready & mask
}

pub unsafe fn PlatSocketWait(socket: PlatSocket, mask: u32, timeout_ms: u32) -> i32 {
    let mut pollfd = libc::pollfd { fd: fd(socket), events: 0, revents: 0 };
    if mask & PLAT_SOCKET_WAIT_READ != 0 {
        pollfd.events |= libc::POLLIN;
    }
    if mask & PLAT_SOCKET_WAIT_WRITE != 0 {
        pollfd.events |= libc::POLLOUT;
    }
    // POLLERR / POLLHUP are always reported; with no condition asked for poll still waits out the timeout (select
    // with an empty set does the same)
    let start = Instant::now();
    let result = loop {
        let mut timeout: c_int = -1;
        if timeout_ms != PLAT_WAIT_INFINITE {
            let elapsed = start.elapsed().as_millis() as i64;
            let left = timeout_ms as i64 - elapsed;
            timeout = if left <= 0 {
                0
            } else if left > 0x7fff_ffff {
                0x7fff_ffff
            } else {
                left as c_int
            };
        }
        let polled = libc::poll(&mut pollfd, 1, timeout);
        if polled >= 0 || errno() != libc::EINTR {
            break polled;
        }
    };
    if result < 0 {
        fail_errno();
        return -1;
    }
    if result == 0 {
        return 0;
    }
    if pollfd.revents & libc::POLLNVAL != 0 {
        set_last_error(PLAT_SOCK_ENOTSOCK);
        return -1;
    }
    ready_of(pollfd.revents, mask) as i32
}

pub unsafe fn PlatSocketSend(socket: PlatSocket, data: *const c_void, length: u32) -> i32 {
    loop {
        let sent = libc::send(fd(socket), data, length as usize, SEND_FLAGS);
        if sent >= 0 {
            return sent as i32;
        }
        if errno() != libc::EINTR {
            fail_errno();
            return -1;
        }
    }
}

/// recv / recvfrom retried across EINTR; re-arms the readiness event (Winsock re-enables FD_READ after a peek too:
/// the data is still there).
fn receive(socket: PlatSocket, mut call: impl FnMut() -> isize) -> i32 {
    let read = loop {
        let read = call();
        if read >= 0 || errno() != libc::EINTR {
            break read;
        }
    };
    let error = errno();
    rearm(socket);
    if read < 0 {
        set_last_error(winsock_error(error));
        return -1;
    }
    read as i32
}

pub unsafe fn PlatSocketRecv(socket: PlatSocket, data: *mut c_void, length: u32) -> i32 {
    receive(socket, || libc::recv(fd(socket), data, length as usize, 0))
}

pub(crate) fn peek(socket: PlatSocket, data: &mut [u8]) -> i32 {
    // SAFETY: `data` is writable for `data.len()` bytes.
    receive(socket, || unsafe { libc::recv(fd(socket), data.as_mut_ptr().cast(), data.len(), libc::MSG_PEEK) })
}

pub unsafe fn PlatSocketSendTo(socket: PlatSocket, data: *const c_void, length: u32, to: *const PlatSockAddrIn) -> i32 {
    let native = to_native(&*to);
    loop {
        let sent =
            libc::sendto(fd(socket), data, length as usize, SEND_FLAGS, (&raw const native).cast(), SOCKADDR_SIZE);
        if sent >= 0 {
            return sent as i32;
        }
        if errno() != libc::EINTR {
            fail_errno();
            return -1;
        }
    }
}

pub unsafe fn PlatSocketRecvFrom(socket: PlatSocket, data: *mut c_void, length: u32, from: *mut PlatSockAddrIn) -> i32 {
    let mut native = sockaddr_in_zeroed();
    let native_ptr: *mut libc::sockaddr_in = &mut native;
    let mut size = SOCKADDR_SIZE;
    let size_ptr: *mut libc::socklen_t = &mut size;
    let read = receive(socket, || libc::recvfrom(fd(socket), data, length as usize, 0, native_ptr.cast(), size_ptr));
    if read >= 0 && !from.is_null() {
        *from = from_native(&native);
    }
    read
}

pub unsafe fn PlatSocketSelectEvent(socket: PlatSocket, event: *mut PlatEvent, mask: u32) -> i32 {
    let mut state = POLL.lock().unwrap();
    if mask == 0 || event.is_null() {
        state.registrations.remove(&fd(socket));
        wake(&state);
        return 1;
    }
    if !start_poll_thread(&mut state) {
        set_last_error(PLAT_SOCK_ENOBUFS);
        return 0;
    }
    // WSAEventSelect makes the socket non-blocking
    if PlatSocketSetNonBlocking(socket, 1) == 0 {
        return 0;
    }
    state.registrations.insert(fd(socket), Registration { event: event as usize, armed: true });
    wake(&state);
    1
}
