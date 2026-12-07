//! PlatSocket (`include/platform/PlatSocket.h`): IPv4 sockets, the subset of Winsock the TCP protocol plug-in and the
//! WON library use, with errors in Winsock's numbering on every system.
//!
//! # FFI containment and invariants
//! - `imp` (`socket_win32.rs` / `socket_posix.rs`) isolates raw WinSock 2 / POSIX BSD socket syscalls.
//! - `shared` (`socket_shared.rs`) implements cross-platform socket options, host names, DNS lookups, and adapter
//!   enumeration through `socket2`, `gethostname`, `netdev`/`if-addrs`, and `std::net`.
//! - `safe` provides the safe Rust facade over `imp` for upper crates (`ee_net`, `ee_won_net`): byte slices replace
//!   `(ptr, len)` pairs, `Option<&mut PlatSockAddrIn>` replaces nullable out-pointers, and NUL-terminated copies are
//!   managed internally.
//! - `PlatSocket` is an OS socket handle/descriptor (`PLAT_SOCKET_INVALID` when closed); `PlatSockAddrIn` matches
//!   `sockaddr_in`'s layout (checked by compile-time assertions in `imp`).

#[path = "socket_shared.rs"]
mod shared;

#[cfg(unix)]
#[path = "socket_posix.rs"]
pub mod imp;
#[cfg(windows)]
#[path = "socket_win32.rs"]
pub mod imp;

/// Safe Rust wrappers over `PlatSocket*` so upper crates (`ee_net`, `ee_won_net`) can use slices and references.
#[deny(unsafe_op_in_unsafe_fn)]
pub mod safe {
    use super::imp::*;
    use crate::plat_sys::constants::{PlatSockAddrIn, PlatSocket};
    use std::ffi::{c_int, c_void};

    pub fn startup() -> bool {
        // SAFETY: no pointer arguments; initializes Winsock (no-op on POSIX).
        unsafe { PlatSocketStartup() != 0 }
    }
    pub fn cleanup() -> bool {
        // SAFETY: no pointer arguments; pairs with `startup()`.
        unsafe { PlatSocketCleanup() != 0 }
    }
    pub fn last_error() -> u32 {
        // SAFETY: reads thread-local OS socket error state.
        unsafe { PlatSocketLastError() }
    }
    pub fn open(kind: i32) -> PlatSocket {
        // SAFETY: no pointer arguments; returns `PLAT_SOCKET_INVALID` on failure.
        unsafe { PlatSocketOpen(kind as c_int) }
    }
    pub fn close(socket: PlatSocket) -> bool {
        // SAFETY: OS validates the descriptor/handle and reports an error if invalid.
        unsafe { PlatSocketClose(socket) != 0 }
    }
    pub fn bind(socket: PlatSocket, address: &PlatSockAddrIn) -> bool {
        // SAFETY: `address` is a valid aligned `PlatSockAddrIn` for the duration of the call.
        unsafe { PlatSocketBind(socket, address) != 0 }
    }
    pub fn listen(socket: PlatSocket, backlog: i32) -> bool {
        // SAFETY: no pointer arguments; OS validates `socket`.
        unsafe { PlatSocketListen(socket, backlog as c_int) != 0 }
    }
    pub fn accept(socket: PlatSocket, peer: Option<&mut PlatSockAddrIn>) -> PlatSocket {
        let peer = peer.map_or(std::ptr::null_mut(), std::ptr::from_mut);
        // SAFETY: `peer` is either null or points to a live mutable `PlatSockAddrIn`.
        unsafe { PlatSocketAccept(socket, peer) }
    }
    pub fn connect(socket: PlatSocket, address: &PlatSockAddrIn) -> bool {
        // SAFETY: `address` is a valid aligned `PlatSockAddrIn` for the duration of the call.
        unsafe { PlatSocketConnect(socket, address) != 0 }
    }
    pub fn get_name(socket: PlatSocket, address: &mut PlatSockAddrIn) -> bool {
        // SAFETY: `address` is a valid mutable `PlatSockAddrIn` for the duration of the call.
        unsafe { PlatSocketGetName(socket, address) != 0 }
    }
    pub fn set_non_blocking(socket: PlatSocket, non_blocking: bool) -> bool {
        super::shared::set_non_blocking(socket, non_blocking)
    }
    pub fn set_broadcast(socket: PlatSocket, broadcast: bool) -> bool {
        super::shared::set_broadcast(socket, broadcast)
    }
    pub fn set_linger(socket: PlatSocket, on: bool, seconds: i32) -> bool {
        super::shared::set_linger(socket, on, seconds)
    }
    pub fn set_reuse_address(socket: PlatSocket, reuse: bool) -> bool {
        super::shared::set_reuse_address(socket, reuse)
    }
    pub fn set_no_delay(socket: PlatSocket, no_delay: bool) -> bool {
        super::shared::set_no_delay(socket, no_delay)
    }
    pub fn get_error(socket: PlatSocket) -> u32 {
        super::shared::get_error(socket)
    }
    pub fn shutdown(socket: PlatSocket, how: i32) -> bool {
        // SAFETY: OS validates the descriptor/handle.
        unsafe { PlatSocketShutdown(socket, how as c_int) != 0 }
    }
    pub fn wait(socket: PlatSocket, mask: u32, timeout_ms: u32) -> i32 {
        // SAFETY: OS validates the descriptor/handle.
        unsafe { PlatSocketWait(socket, mask, timeout_ms) }
    }
    pub fn send(socket: PlatSocket, data: &[u8]) -> i32 {
        // SAFETY: `data` is readable for `data.len()` bytes.
        unsafe { PlatSocketSend(socket, data.as_ptr().cast::<c_void>(), data.len() as u32) }
    }
    pub fn recv(socket: PlatSocket, data: &mut [u8]) -> i32 {
        // SAFETY: `data` is writable for `data.len()` bytes.
        unsafe { PlatSocketRecv(socket, data.as_mut_ptr().cast::<c_void>(), data.len() as u32) }
    }
    pub fn peek(socket: PlatSocket, data: &mut [u8]) -> i32 {
        super::imp::peek(socket, data)
    }
    pub fn send_to(socket: PlatSocket, data: &[u8], to: &PlatSockAddrIn) -> i32 {
        // SAFETY: `data` is readable for `data.len()` bytes and `to` is a valid `PlatSockAddrIn`.
        unsafe { PlatSocketSendTo(socket, data.as_ptr().cast::<c_void>(), data.len() as u32, to) }
    }
    pub fn recv_from(socket: PlatSocket, data: &mut [u8], from: &mut PlatSockAddrIn) -> i32 {
        // SAFETY: `data` is writable for `data.len()` bytes and `from` is a valid mutable `PlatSockAddrIn`.
        unsafe { PlatSocketRecvFrom(socket, data.as_mut_ptr().cast::<c_void>(), data.len() as u32, from) }
    }
    pub fn select_event(socket: PlatSocket, event: usize, mask: u32) -> bool {
        // SAFETY: `event` is a live `PlatEvent` handle (or 0 to disassociate) owned by the caller.
        unsafe { PlatSocketSelectEvent(socket, std::ptr::with_exposed_provenance_mut(event), mask) != 0 }
    }
    pub fn get_host_name(name: &mut [u8]) -> bool {
        super::shared::get_host_name(name)
    }
    pub fn resolve_ipv4(name: &[u8], addresses: &mut [u32]) -> u32 {
        super::shared::resolve_ipv4(name, addresses)
    }
    pub fn reverse_lookup(address: u32, name: &mut [u8]) -> bool {
        super::shared::reverse_lookup(address, name)
    }
    pub fn parse_ipv4(text: &[u8]) -> u32 {
        super::shared::parse_ipv4(text)
    }
    pub fn format_ipv4(address: u32) -> Vec<u8> {
        super::shared::format_ipv4(address)
    }
    pub fn adapters(max: u32) -> Vec<(Vec<u8>, u32, u32)> {
        let Ok(list) = super::shared::adapters() else {
            return Vec::new();
        };
        list.into_iter()
            .take(max as usize)
            .map(|(description, address, netmask)| {
                let bytes = description.into_bytes();
                let description = bytes[..bytes.len().min(131)].to_vec();
                (description, u32::from_ne_bytes(address.octets()), u32::from_ne_bytes(netmask.octets()))
            })
            .collect()
    }
}

#[cfg(test)]
mod tests {
    use super::imp::*;
    use super::safe;
    use crate::plat_sys::constants::*;
    use crate::plat_sys::thread::imp::{PlatEventCreate, PlatEventDestroy, PlatEventReset, PlatEventWait};
    use std::ptr::null_mut;
    use std::sync::Once;
    use std::time::{Duration, Instant};

    static STARTUP: Once = Once::new();

    /// Started once; the guard keeps the socket tests one at a time (startup_is_counted_with_cleanup's
    /// cleanup must not run under another socket test).
    fn startup() -> std::sync::MutexGuard<'static, ()> {
        static SERIAL: std::sync::Mutex<()> = std::sync::Mutex::new(());
        let guard = SERIAL.lock().unwrap_or_else(|poisoned| poisoned.into_inner());
        STARTUP.call_once(|| {
            assert!(safe::startup());
        });
        guard
    }

    fn loopback() -> PlatSockAddrIn {
        PlatSockAddrIn { mFamily: PLAT_AF_INET, mPort: 0, mAddress: 0x7F00_0001u32.to_be(), mZero: [0; 8] }
    }

    fn bound_listener() -> (PlatSocket, PlatSockAddrIn) {
        let listener = safe::open(PLAT_SOCKET_STREAM);
        assert_ne!(listener, PLAT_SOCKET_INVALID);
        let any = loopback();
        assert!(safe::bind(listener, &any));
        assert!(safe::listen(listener, 4));
        let mut bound = PlatSockAddrIn::default();
        assert!(safe::get_name(listener, &mut bound));
        assert_ne!(bound.mPort, 0);
        assert_eq!(bound.mFamily, PLAT_AF_INET);
        (listener, bound)
    }

    /// Stream sockets are opened with SO_REUSEADDR on POSIX (a listening port in TIME_WAIT binds again at once, as
    /// on Windows); datagram sockets are not.
    #[cfg(unix)]
    #[test]
    fn posix_stream_sockets_reuse_their_address() {
        let _serial = startup();
        let stream = safe::open(PLAT_SOCKET_STREAM);
        let datagram = safe::open(PLAT_SOCKET_DGRAM);
        let reuse = |socket: PlatSocket| -> libc::c_int {
            let mut value: libc::c_int = 0;
            let mut length = size_of::<libc::c_int>() as libc::socklen_t;
            // SAFETY: `socket` is a valid open descriptor; `value` and `length` are valid out-params.
            let result = unsafe {
                libc::getsockopt(
                    socket as libc::c_int,
                    libc::SOL_SOCKET,
                    libc::SO_REUSEADDR,
                    (&raw mut value).cast(),
                    &mut length,
                )
            };
            assert_eq!(result, 0);
            value
        };
        assert_ne!(reuse(stream), 0);
        assert_eq!(reuse(datagram), 0);
        safe::close(stream);
        safe::close(datagram);
    }

    #[test]
    fn parse_and_format_ipv4() {
        let _serial = startup();
        assert_eq!(safe::parse_ipv4(b"127.0.0.1"), 0x7F00_0001u32.to_be());
        assert_eq!(safe::parse_ipv4(b"not an address"), PLAT_INADDR_NONE);
        assert_eq!(safe::format_ipv4(0xC0A8_0102u32.to_be()), b"192.168.1.2");
        assert_eq!(safe::format_ipv4(0xFFFF_FFFFu32), b"255.255.255.255");
    }

    #[test]
    fn host_name_and_resolve() {
        let _serial = startup();
        let mut name = [0u8; 256];
        assert!(safe::get_host_name(&mut name));
        assert_ne!(name[0], 0);
        let mut addresses = [0u32; 8];
        assert!(safe::resolve_ipv4(b"127.0.0.1", &mut addresses) >= 1);
        assert_eq!(addresses[0], 0x7F00_0001u32.to_be());
        let list = safe::adapters(4);
        assert!(list.len() <= 4);
    }

    #[test]
    fn stream_exchange_with_readiness_events() {
        let _serial = startup();
        // the event waits below must succeed: not under a plat_core test's harness clock (thread.rs)
        let _clock = crate::plat_core::test_globals();
        unsafe {
            let (listen, bound) = bound_listener();
            let accept_event = PlatEventCreate(1, 0);
            assert_eq!(PlatSocketSelectEvent(listen, accept_event.cast(), PLAT_SOCKET_EVENT_ACCEPT), 1);
            let client = PlatSocketOpen(PLAT_SOCKET_STREAM);
            assert_eq!(PlatSocketConnect(client, &bound), 1);
            assert_eq!(PlatEventWait(accept_event, 5000), 0);
            let mut peer = PlatSockAddrIn::default();
            let server = PlatSocketAccept(listen, &mut peer);
            assert_ne!(server, PLAT_SOCKET_INVALID);
            assert_eq!(peer.mAddress, bound.mAddress);
            let data_event = PlatEventCreate(1, 0);
            assert_eq!(PlatSocketSelectEvent(server, data_event.cast(), PLAT_SOCKET_EVENT_READ), 1);
            let mut buffer = [0u8; 64];
            assert_eq!(PlatSocketRecv(server, buffer.as_mut_ptr().cast(), 64), -1);
            assert_eq!(PlatSocketLastError(), PLAT_SOCK_EWOULDBLOCK); // non-blocking now
            assert_eq!(PlatEventWait(data_event, 0), PLAT_WAIT_TIMEOUT);
            assert_eq!(PlatSocketSend(client, b"ping!".as_ptr().cast(), 5), 5);
            assert_eq!(PlatEventWait(data_event, 5000), 0);
            PlatEventReset(data_event);
            assert_eq!(PlatSocketRecv(server, buffer.as_mut_ptr().cast(), 2), 2);
            assert_eq!(&buffer[..2], b"pi");
            assert_eq!(PlatEventWait(data_event, 5000), 0); // signalled again: data is left
            PlatEventReset(data_event);
            assert_eq!(PlatSocketRecv(server, buffer.as_mut_ptr().cast(), 64), 3);
            assert_eq!(&buffer[..3], b"ng!");
            assert_eq!(PlatEventWait(data_event, 100), PLAT_WAIT_TIMEOUT); // drained
            assert_eq!(PlatSocketSend(server, b"pong".as_ptr().cast(), 4), 4);
            assert_eq!(PlatSocketRecv(client, buffer.as_mut_ptr().cast(), 64), 4);
            assert_eq!(&buffer[..4], b"pong");
            assert_eq!(PlatSocketClose(client), 1);
            let mut end = -1;
            for _ in 0..400 {
                end = PlatSocketRecv(server, buffer.as_mut_ptr().cast(), 64);
                if end >= 0 {
                    break;
                }
                std::thread::sleep(Duration::from_millis(5));
            }
            assert_eq!(end, 0, "the peer's close reads as 0 bytes");
            assert_eq!(PlatSocketSelectEvent(server, null_mut(), 0), 1);
            assert_eq!(PlatSocketClose(server), 1);
            assert_eq!(PlatSocketClose(listen), 1);
            PlatEventDestroy(accept_event);
            PlatEventDestroy(data_event);
        }
    }

    #[test]
    fn datagrams_and_blocking_mode() {
        let _serial = startup();
        let receiver = safe::open(PLAT_SOCKET_DGRAM);
        let sender = safe::open(PLAT_SOCKET_DGRAM);
        assert_ne!(receiver, PLAT_SOCKET_INVALID);
        let any = loopback();
        assert!(safe::bind(receiver, &any));
        let mut bound = PlatSockAddrIn::default();
        assert!(safe::get_name(receiver, &mut bound));
        assert!(safe::set_non_blocking(receiver, true));
        let mut buffer = [0u8; 64];
        let mut from = PlatSockAddrIn::default();
        assert_eq!(safe::recv_from(receiver, &mut buffer, &mut from), -1);
        assert_eq!(safe::last_error(), PLAT_SOCK_EWOULDBLOCK);
        assert!(safe::set_broadcast(sender, true));
        assert_eq!(safe::send_to(sender, b"datagram", &bound), 8);
        let mut got = -1;
        for _ in 0..400 {
            got = safe::recv_from(receiver, &mut buffer, &mut from);
            if got >= 0 {
                break;
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        assert_eq!(got, 8);
        assert_eq!(&buffer[..8], b"datagram");
        assert_eq!(from.mAddress, bound.mAddress);
        assert_eq!(from.mFamily, PLAT_AF_INET);
        safe::close(receiver);
        safe::close(sender);
    }

    #[test]
    fn refused_connection_reports_econnrefused() {
        let _serial = startup();
        let (listen, bound) = bound_listener();
        safe::close(listen);
        let refused = safe::open(PLAT_SOCKET_STREAM);
        assert!(!safe::connect(refused, &bound));
        assert_eq!(safe::last_error(), PLAT_SOCK_ECONNREFUSED);
        safe::close(refused);
    }

    #[test]
    fn wait_timeout_shutdown_and_options() {
        let _serial = startup();
        let listen = safe::open(PLAT_SOCKET_STREAM);
        assert!(safe::set_reuse_address(listen, true));
        let any = loopback();
        assert!(safe::bind(listen, &any));
        assert!(safe::listen(listen, 4));
        let mut bound = PlatSockAddrIn::default();
        assert!(safe::get_name(listen, &mut bound));
        assert_eq!(safe::wait(listen, PLAT_SOCKET_WAIT_READ, 0), 0);
        let client = safe::open(PLAT_SOCKET_STREAM);
        assert!(safe::set_no_delay(client, true));
        assert!(safe::set_linger(client, true, 2));
        assert!(safe::set_non_blocking(client, true));
        let connected = safe::connect(client, &bound);
        assert!(connected || safe::last_error() == PLAT_SOCK_EWOULDBLOCK);
        let mask = PLAT_SOCKET_WAIT_WRITE | PLAT_SOCKET_WAIT_EXCEPT;
        assert_eq!(safe::wait(client, mask, 5000), PLAT_SOCKET_WAIT_WRITE as i32);
        assert_eq!(safe::get_error(client), 0);
        assert_eq!(safe::wait(listen, PLAT_SOCKET_WAIT_READ, 5000), PLAT_SOCKET_WAIT_READ as i32);
        let server = safe::accept(listen, None);
        assert_ne!(server, PLAT_SOCKET_INVALID);
        let t0 = Instant::now();
        assert_eq!(safe::wait(server, PLAT_SOCKET_WAIT_READ, 60), 0);
        assert!(t0.elapsed() >= Duration::from_millis(40));
        assert_eq!(safe::send(client, b"abc"), 3);
        let both = PLAT_SOCKET_WAIT_READ | PLAT_SOCKET_WAIT_WRITE;
        assert_eq!(safe::wait(server, both, 5000), both as i32);
        let mut buffer = [0u8; 16];
        assert_eq!(safe::peek(server, &mut buffer), 3);
        assert_eq!(safe::recv(server, &mut buffer), 3); // the peek left it queued
        assert!(safe::shutdown(client, PLAT_SOCKET_SHUT_SEND));
        assert_ne!(safe::wait(server, PLAT_SOCKET_WAIT_READ, 5000) & PLAT_SOCKET_WAIT_READ as i32, 0);
        assert_eq!(safe::recv(server, &mut buffer), 0);
        assert_eq!(safe::send(server, b"back"), 4); // the other direction still open
        assert_ne!(safe::wait(client, PLAT_SOCKET_WAIT_READ, 5000) & PLAT_SOCKET_WAIT_READ as i32, 0);
        assert_eq!(safe::recv(client, &mut buffer), 4);
        assert!(safe::shutdown(server, PLAT_SOCKET_SHUT_BOTH));
        safe::close(client);
        safe::close(server);
        assert!(safe::close(listen));
    }

    #[test]
    fn refused_nonblocking_connect_is_except_with_the_reason_pending() {
        let _serial = startup();
        let (listen, bound) = bound_listener();
        safe::close(listen);
        let refused = safe::open(PLAT_SOCKET_STREAM);
        assert!(safe::set_non_blocking(refused, true));
        assert!(!safe::connect(refused, &bound));
        if safe::last_error() == PLAT_SOCK_EWOULDBLOCK {
            let ready = safe::wait(refused, PLAT_SOCKET_WAIT_WRITE | PLAT_SOCKET_WAIT_EXCEPT, 10_000);
            assert_eq!(ready, PLAT_SOCKET_WAIT_EXCEPT as i32);
            assert_eq!(safe::get_error(refused), PLAT_SOCK_ECONNREFUSED);
        } else {
            assert_eq!(safe::last_error(), PLAT_SOCK_ECONNREFUSED);
        }
        safe::close(refused);
    }

    #[test]
    fn a_blocking_wait_returns_when_data_arrives() {
        let _serial = startup();
        let (listen, bound) = bound_listener();
        let client = safe::open(PLAT_SOCKET_STREAM);
        assert!(safe::connect(client, &bound));
        let server = safe::accept(listen, None);
        let sender = std::thread::spawn(move || {
            std::thread::sleep(Duration::from_millis(40));
            safe::send(client, b"x")
        });
        assert_eq!(safe::wait(server, PLAT_SOCKET_WAIT_READ, PLAT_WAIT_INFINITE), PLAT_SOCKET_WAIT_READ as i32);
        assert_eq!(sender.join().unwrap(), 1);
        safe::close(client);
        safe::close(server);
        safe::close(listen);
    }

    #[test]
    fn startup_is_counted_with_cleanup() {
        let _serial = startup();
        assert!(safe::startup());
        assert!(safe::cleanup());
        // a descriptor that is no socket fails cleanly with a Winsock code. Not a second close of `s`: POSIX hands
        // the lowest free number to the next open, and SERIAL does not cover the file and thread tests, so a
        // file test's descriptor opened in between would be closed under it
        let s = safe::open(PLAT_SOCKET_STREAM);
        assert!(safe::close(s));
        assert!(!safe::close(-1));
        let e = safe::last_error();
        assert!(e == PLAT_SOCK_ENOTSOCK || e == PLAT_SOCK_EBADF, "{e}");
    }

    // Golden results of the C++ PlatSocketWait's mapping of poll flags (src/Platform/Posix/PlatSocket.cpp).
    #[cfg(unix)]
    #[test]
    fn poll_flags_map_to_wait_conditions() {
        use super::imp::ready_of;
        let (read, write, except) = (PLAT_SOCKET_WAIT_READ, PLAT_SOCKET_WAIT_WRITE, PLAT_SOCKET_WAIT_EXCEPT);
        let all = read | write | except;
        assert_eq!(ready_of(libc::POLLIN, all), read);
        assert_eq!(ready_of(libc::POLLOUT, all), write);
        assert_eq!(ready_of(libc::POLLIN | libc::POLLOUT, read), read); // restricted to the mask
                                                                        // a failed connect: poll adds POLLOUT, EXCEPT wins when asked for
        assert_eq!(ready_of(libc::POLLOUT | libc::POLLERR, write | except), except);
        // without EXCEPT the socket counts as writable (the send then fails with the reason)
        assert_eq!(ready_of(libc::POLLERR, write), write);
        // a reset or closed stream counts as readable
        assert_eq!(ready_of(libc::POLLHUP, read), read);
        assert_eq!(ready_of(libc::POLLERR, read | write), read | write);
    }

    #[cfg(unix)]
    #[test]
    fn errno_maps_to_winsock_numbers() {
        use super::imp::winsock_error;
        for (errno, wsa) in [
            (libc::EWOULDBLOCK, PLAT_SOCK_EWOULDBLOCK),
            (libc::EINPROGRESS, PLAT_SOCK_EWOULDBLOCK), // a non-blocking connect: Winsock says WSAEWOULDBLOCK
            (libc::ECONNREFUSED, PLAT_SOCK_ECONNREFUSED),
            (libc::EPIPE, PLAT_SOCK_ECONNRESET),
            (libc::ENOMEM, PLAT_SOCK_ENOBUFS),
            (libc::EPERM, PLAT_SOCK_EACCES),
            (libc::ENFILE, PLAT_SOCK_EMFILE),
            (libc::ENOTSOCK, PLAT_SOCK_ENOTSOCK),
            (libc::ETIMEDOUT, PLAT_SOCK_ETIMEDOUT),
            (libc::EAFNOSUPPORT, PLAT_SOCK_EAFNOSUPPORT),
            (9999, PLAT_SOCK_OTHER),
        ] {
            assert_eq!(winsock_error(errno), wsa, "errno {errno}");
        }
    }

    /// The ErrorKind mapping (`winsock_of`) gives the old errno table's number for every errno (the table as it was
    /// before the platform layer moved to `io::ErrorKind`, plan item C1).
    #[cfg(unix)]
    #[test]
    fn error_kinds_give_the_old_errno_tables_numbers() {
        use super::imp::winsock_error;
        #[rustfmt::skip]
        const ERRNO_TABLE: &[(i32, u32)] = &[
            (libc::EINTR, PLAT_SOCK_EINTR),
            (libc::EBADF, PLAT_SOCK_EBADF),
            (libc::EACCES, PLAT_SOCK_EACCES),
            (libc::EPERM, PLAT_SOCK_EACCES),
            (libc::EFAULT, PLAT_SOCK_EFAULT),
            (libc::EINVAL, PLAT_SOCK_EINVAL),
            (libc::EMFILE, PLAT_SOCK_EMFILE),
            (libc::ENFILE, PLAT_SOCK_EMFILE),
            (libc::EWOULDBLOCK, PLAT_SOCK_EWOULDBLOCK),
            (libc::EINPROGRESS, PLAT_SOCK_EWOULDBLOCK), // a non-blocking connect: Winsock says WSAEWOULDBLOCK
            (libc::EALREADY, PLAT_SOCK_EALREADY),
            (libc::ENOTSOCK, PLAT_SOCK_ENOTSOCK),
            (libc::EMSGSIZE, PLAT_SOCK_EMSGSIZE),
            (libc::EOPNOTSUPP, PLAT_SOCK_EOPNOTSUPP),
            (libc::EADDRINUSE, PLAT_SOCK_EADDRINUSE),
            (libc::EADDRNOTAVAIL, PLAT_SOCK_EADDRNOTAVAIL),
            (libc::ENETDOWN, PLAT_SOCK_ENETDOWN),
            (libc::ENETUNREACH, PLAT_SOCK_ENETUNREACH),
            (libc::ECONNABORTED, PLAT_SOCK_ECONNABORTED),
            (libc::ECONNRESET, PLAT_SOCK_ECONNRESET),
            (libc::EPIPE, PLAT_SOCK_ECONNRESET),
            (libc::ENOBUFS, PLAT_SOCK_ENOBUFS),
            (libc::ENOMEM, PLAT_SOCK_ENOBUFS),
            (libc::EISCONN, PLAT_SOCK_EISCONN),
            (libc::ENOTCONN, PLAT_SOCK_ENOTCONN),
            (libc::ETIMEDOUT, PLAT_SOCK_ETIMEDOUT),
            (libc::ECONNREFUSED, PLAT_SOCK_ECONNREFUSED),
            (libc::EHOSTUNREACH, PLAT_SOCK_EHOSTUNREACH),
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
            (libc::ENAMETOOLONG, PLAT_SOCK_ENAMETOOLONG),
            (libc::EHOSTDOWN, PLAT_SOCK_EHOSTDOWN),
            (libc::ENOTEMPTY, PLAT_SOCK_ENOTEMPTY),
            (libc::EUSERS, PLAT_SOCK_EUSERS),
            (libc::EDQUOT, PLAT_SOCK_EDQUOT),
            (libc::ESTALE, PLAT_SOCK_ESTALE),
            (libc::EREMOTE, PLAT_SOCK_EREMOTE),
        ];
        for errno in 0..256 {
            let old = ERRNO_TABLE.iter().find(|(e, _)| *e == errno).map_or(PLAT_SOCK_OTHER, |(_, w)| *w);
            assert_eq!(winsock_error(errno), old, "errno {errno}");
        }
    }

    #[test]
    fn ipv4_text_is_std_s_dotted_form() {
        assert_eq!(parse_ipv4(b" 10.0.0.1	"), 0x0A00_0001u32.to_be()); // surrounding blanks
        assert_eq!(parse_ipv4(b"0.0.0.0"), 0);
        for bad in [&b"127.1"[..], b"0x7f.0.0.1", b"256.1.1.1", b"1.2.3.4.5", b"1.2.3", b"", b"1.2.3.4:80"] {
            assert_eq!(parse_ipv4(bad), PLAT_INADDR_NONE, "{}", String::from_utf8_lossy(bad));
        }
    }

    #[test]
    fn options_on_no_socket_fail_as_enotsock() {
        let _serial = startup();
        assert!(!safe::set_broadcast(PLAT_SOCKET_INVALID, true));
        assert_eq!(safe::last_error(), PLAT_SOCK_ENOTSOCK);
        assert!(!safe::set_linger(PLAT_SOCKET_INVALID, true, 2));
        assert_eq!(safe::get_error(PLAT_SOCKET_INVALID), PLAT_SOCK_ENOTSOCK);
    }

    #[test]
    fn host_name_must_fit_and_lookups_give_names() {
        let _serial = startup();
        let mut name = [0xAAu8; 256];
        assert!(safe::get_host_name(&mut name));
        let length = name.iter().position(|&b| b == 0).unwrap();
        assert!(length > 0);
        assert!(!safe::get_host_name(&mut name[..length])); // no room for the NUL
        assert_eq!(safe::last_error(), PLAT_SOCK_EFAULT);
        // the loopback address has a name everywhere (localhost, or the machine's own on Windows), cut to the
        // buffer
        let mut short = [0xAAu8; 4];
        assert!(safe::reverse_lookup(0x7F00_0001u32.to_be(), &mut short));
        assert_eq!(short[3], 0);
        assert!(!safe::reverse_lookup(0x7F00_0001u32.to_be(), &mut []));
        let mut addrs = [0u32; 4];
        assert_eq!(safe::resolve_ipv4(b"no-such-host.invalid", &mut addrs), 0);
        assert_eq!(safe::last_error(), PLAT_SOCK_HOST_NOT_FOUND);
        assert_eq!(safe::resolve_ipv4(b"", &mut addrs), 0);
        // not this machine
    }

    /// The adapters with an IPv4 address: no loopback, each with an address.
    #[test]
    fn adapters_are_not_loopback() {
        for (description, address, _) in adapters().unwrap() {
            assert!(!description.is_empty());
            assert!(!address.is_loopback(), "{description}");
        }
    }

    #[cfg(windows)]
    #[test]
    fn winsock_numbers_are_the_headers() {
        use windows_sys::Win32::Networking::WinSock::{
            WSAECONNREFUSED, WSAEDISCON, WSAENOTEMPTY, WSAESTALE, WSAEWOULDBLOCK, WSAHOST_NOT_FOUND,
        };
        assert_eq!(WSAEWOULDBLOCK as u32, PLAT_SOCK_EWOULDBLOCK);
        assert_eq!(WSAECONNREFUSED as u32, PLAT_SOCK_ECONNREFUSED);
        assert_eq!(WSAENOTEMPTY as u32, PLAT_SOCK_ENOTEMPTY);
        assert_eq!(WSAESTALE as u32, PLAT_SOCK_ESTALE);
        assert_eq!(WSAEDISCON as u32, 10101);
        assert_eq!(WSAHOST_NOT_FOUND as u32, PLAT_SOCK_HOST_NOT_FOUND);
    }
}
