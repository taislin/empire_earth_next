//! PlatSocket on Winsock 2. A PlatSocket is the SOCKET, a PlatSockAddrIn has sockaddr_in's layout, and the readiness
//! event is WSAEventSelect on the PlatEvent's handle (a `PlatEvent*` is the event HANDLE). The calls are the Winsock
//! functions the TCP protocol made itself, so the test harness's socket guards see the same imports. The options,
//! names and adapters are `socket_shared.rs`'s, on crates.

use crate::plat_sys::constants::*;
use crate::plat_sys::thread::imp::PlatEvent;
use std::ffi::c_void;
use std::io;
use std::mem::size_of;
use std::ptr::{null, null_mut};
use windows_sys::Win32::Networking::WinSock::{
    __WSAFDIsSet, accept, bind, closesocket, connect, getnameinfo, getsockname, listen, recv, recvfrom, select, send,
    sendto, shutdown, socket, WSACleanup, WSAEventSelect, WSAGetLastError, WSASetLastError, WSAStartup, AF_INET,
    FD_ACCEPT, FD_READ, FD_SET, INVALID_SOCKET, IN_ADDR, IN_ADDR_0, MSG_PEEK, NI_NAMEREQD, SD_BOTH, SD_RECEIVE,
    SD_SEND, SOCKADDR, SOCKADDR_IN, SOCKET, SOCKET_ERROR, SOCK_DGRAM, SOCK_STREAM, TIMEVAL, WSADATA, WSAEWOULDBLOCK,
    WSAHOST_NOT_FOUND,
};

pub use super::shared::*;

const _: () = assert!(size_of::<PlatSockAddrIn>() == size_of::<SOCKADDR_IN>());
const _: () = assert!(PLAT_SOCKET_EVENT_READ == FD_READ && PLAT_SOCKET_EVENT_ACCEPT == FD_ACCEPT);
const _: () = assert!(PLAT_SOCK_EWOULDBLOCK == WSAEWOULDBLOCK as u32);
const _: () = assert!(PLAT_SOCK_HOST_NOT_FOUND == WSAHOST_NOT_FOUND as u32);
const _: () = assert!(
    PLAT_SOCKET_SHUT_RECEIVE == SD_RECEIVE && PLAT_SOCKET_SHUT_SEND == SD_SEND && PLAT_SOCKET_SHUT_BOTH == SD_BOTH
);

fn native(socket: PlatSocket) -> SOCKET {
    socket as SOCKET
}

fn address(addr: *const PlatSockAddrIn) -> *const SOCKADDR {
    addr.cast()
}

fn status(result: i32) -> i32 {
    (result == 0) as i32
}

/// Winsock's number for an error: on Windows the system's own code (a socket call's error is a WSA code already).
pub fn winsock_of(error: &io::Error) -> u32 {
    error.raw_os_error().map_or(PLAT_SOCK_OTHER, |code| code as u32)
}

/// Makes `code` the thread's socket error (`PlatSocketLastError`).
pub fn set_last_error(code: u32) {
    unsafe { WSASetLastError(code as i32) };
}

/// The name of a network-order address into `host` (`getnameinfo`, a name required) -> false when there is none.
pub fn name_of(address: u32, host: &mut [u8]) -> bool {
    let native = SOCKADDR_IN {
        sin_family: AF_INET,
        sin_port: 0,
        sin_addr: IN_ADDR { S_un: IN_ADDR_0 { S_addr: address } },
        sin_zero: [0; 8],
    };
    let at: *const SOCKADDR_IN = &native;
    // SAFETY: a sockaddr_in of its size, the host buffer of its length, no service
    unsafe {
        getnameinfo(at.cast(), SOCKADDR_SIZE, host.as_mut_ptr(), host.len() as u32, null_mut(), 0, NI_NAMEREQD as i32)
            == 0
    }
}

/// Records `error` as the thread's socket error -> 0 (a failed call's result).
pub fn fail(error: &io::Error) -> i32 {
    set_last_error(winsock_of(error));
    0
}

const SOCKADDR_SIZE: i32 = size_of::<SOCKADDR_IN>() as i32;

pub unsafe fn PlatSocketStartup() -> i32 {
    let mut data: WSADATA = std::mem::zeroed();
    status(WSAStartup(0x0002, &mut data))
}

pub unsafe fn PlatSocketCleanup() -> i32 {
    status(WSACleanup())
}

pub unsafe fn PlatSocketLastError() -> u32 {
    WSAGetLastError() as u32
}

pub unsafe fn PlatSocketOpen(kind: i32) -> PlatSocket {
    let kind = if kind == PLAT_SOCKET_STREAM { SOCK_STREAM } else { SOCK_DGRAM };
    let s = socket(AF_INET as i32, kind, 0);
    if s == INVALID_SOCKET {
        PLAT_SOCKET_INVALID
    } else {
        s as PlatSocket
    }
}

pub unsafe fn PlatSocketClose(s: PlatSocket) -> i32 {
    status(closesocket(native(s)))
}

pub unsafe fn PlatSocketBind(s: PlatSocket, addr: *const PlatSockAddrIn) -> i32 {
    status(bind(native(s), address(addr), SOCKADDR_SIZE))
}

pub unsafe fn PlatSocketListen(s: PlatSocket, backlog: i32) -> i32 {
    status(listen(native(s), backlog))
}

pub unsafe fn PlatSocketAccept(s: PlatSocket, peer: *mut PlatSockAddrIn) -> PlatSocket {
    let mut length = SOCKADDR_SIZE;
    let length_ptr: *mut i32 = if peer.is_null() { null_mut() } else { &mut length };
    let accepted = accept(native(s), peer.cast(), length_ptr);
    if accepted == INVALID_SOCKET {
        PLAT_SOCKET_INVALID
    } else {
        accepted as PlatSocket
    }
}

pub unsafe fn PlatSocketConnect(s: PlatSocket, addr: *const PlatSockAddrIn) -> i32 {
    status(connect(native(s), address(addr), SOCKADDR_SIZE))
}

pub unsafe fn PlatSocketGetName(s: PlatSocket, out: *mut PlatSockAddrIn) -> i32 {
    let mut length = SOCKADDR_SIZE;
    status(getsockname(native(s), out.cast(), &mut length))
}

pub unsafe fn PlatSocketShutdown(s: PlatSocket, how: i32) -> i32 {
    status(shutdown(native(s), how))
}

fn set_of(s: SOCKET, member: bool) -> FD_SET {
    let mut fd_array = [0; 64];
    if member {
        fd_array[0] = s;
    }
    FD_SET { fd_count: u32::from(member), fd_array }
}

pub unsafe fn PlatSocketWait(s: PlatSocket, mask: u32, timeout_ms: u32) -> i32 {
    let handle = native(s);
    let mut read = set_of(handle, mask & PLAT_SOCKET_WAIT_READ != 0);
    let mut write = set_of(handle, mask & PLAT_SOCKET_WAIT_WRITE != 0);
    let mut except = set_of(handle, mask & PLAT_SOCKET_WAIT_EXCEPT != 0);
    let time = TIMEVAL { tv_sec: (timeout_ms / 1000) as i32, tv_usec: ((timeout_ms % 1000) * 1000) as i32 };
    let time_ptr: *const TIMEVAL = if timeout_ms == PLAT_WAIT_INFINITE { null() } else { &time };
    if select(0, &mut read, &mut write, &mut except, time_ptr) == SOCKET_ERROR {
        return -1;
    }
    let mut ready = 0u32;
    if __WSAFDIsSet(handle, &mut read) != 0 {
        ready |= PLAT_SOCKET_WAIT_READ;
    }
    if __WSAFDIsSet(handle, &mut write) != 0 {
        ready |= PLAT_SOCKET_WAIT_WRITE;
    }
    if __WSAFDIsSet(handle, &mut except) != 0 {
        ready |= PLAT_SOCKET_WAIT_EXCEPT;
    }
    ready as i32
}

pub unsafe fn PlatSocketSend(s: PlatSocket, data: *const c_void, length: u32) -> i32 {
    send(native(s), data.cast(), length as i32, 0)
}

pub unsafe fn PlatSocketRecv(s: PlatSocket, data: *mut c_void, length: u32) -> i32 {
    recv(native(s), data.cast(), length as i32, 0)
}

pub(crate) fn peek(s: PlatSocket, data: &mut [u8]) -> i32 {
    // SAFETY: `data` is writable for `data.len()` bytes.
    unsafe { recv(native(s), data.as_mut_ptr(), data.len() as i32, MSG_PEEK) }
}

pub unsafe fn PlatSocketSendTo(s: PlatSocket, data: *const c_void, length: u32, to: *const PlatSockAddrIn) -> i32 {
    sendto(native(s), data.cast(), length as i32, 0, address(to), SOCKADDR_SIZE)
}

pub unsafe fn PlatSocketRecvFrom(s: PlatSocket, data: *mut c_void, length: u32, from: *mut PlatSockAddrIn) -> i32 {
    let mut size = SOCKADDR_SIZE;
    let size_ptr: *mut i32 = if from.is_null() { null_mut() } else { &mut size };
    recvfrom(native(s), data.cast(), length as i32, 0, from.cast(), size_ptr)
}

pub unsafe fn PlatSocketSelectEvent(s: PlatSocket, event: *mut PlatEvent, mask: u32) -> i32 {
    status(WSAEventSelect(native(s), event as isize, mask as i32))
}
