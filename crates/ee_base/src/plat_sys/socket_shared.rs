//! The PlatSocket functions that are the same on every system, on crates: the socket options through `socket2`, the
//! host name through `gethostname`, name lookups through std (`ToSocketAddrs`) and `getnameinfo`, the adapter list
//! through `netdev` (Windows) and `if-addrs` (POSIX), and IPv4 text through `std::net::Ipv4Addr`. Errors arrive as
//! `io::Error`; the system's half (`imp`) turns them into Winsock's numbering for `PlatSocketLastError`
//! (`imp::fail`), so the C++ and WON see the numbers they always did.

use super::imp::{fail, set_last_error, winsock_of, PlatSocketLastError};
use crate::plat_sys::constants::*;
use socket2::SockRef;
use std::ffi::{c_char, CStr};
use std::io;
use std::net::{Ipv4Addr, SocketAddr, ToSocketAddrs};
use std::time::Duration;

/// Runs `call` on the socket, borrowed for the call (`socket2::SockRef`); an error is recorded -> 0, else 1. A
/// descriptor that cannot be one (`PLAT_SOCKET_INVALID`) fails as `ENOTSOCK` without a call.
fn with_socket(socket: PlatSocket, call: impl FnOnce(SockRef<'_>) -> io::Result<()>) -> i32 {
    #[cfg(unix)]
    let result = if socket < 0 || socket > i32::MAX as PlatSocket {
        Err(io::Error::from_raw_os_error(libc::ENOTSOCK))
    } else {
        // SAFETY: a valid descriptor number (not -1), borrowed for this call only
        let borrowed = unsafe { std::os::fd::BorrowedFd::borrow_raw(socket as i32) };
        call(SockRef::from(&borrowed))
    };
    #[cfg(windows)]
    let result = if socket == PLAT_SOCKET_INVALID {
        Err(io::Error::from_raw_os_error(PLAT_SOCK_ENOTSOCK as i32))
    } else {
        // SAFETY: not INVALID_SOCKET, borrowed for this call only
        let borrowed = unsafe { std::os::windows::io::BorrowedSocket::borrow_raw(socket as u64) };
        call(SockRef::from(&borrowed))
    };
    match result {
        Ok(()) => 1,
        Err(error) => fail(&error),
    }
}

pub(crate) fn set_non_blocking(socket: PlatSocket, non_blocking: bool) -> bool {
    with_socket(socket, |s| s.set_nonblocking(non_blocking)) != 0
}

pub(crate) fn set_broadcast(socket: PlatSocket, broadcast: bool) -> bool {
    with_socket(socket, |s| s.set_broadcast(broadcast)) != 0
}

pub(crate) fn set_linger(socket: PlatSocket, on: bool, seconds: i32) -> bool {
    let linger = on.then(|| Duration::from_secs(seconds.max(0) as u64));
    with_socket(socket, |s| s.set_linger(linger)) != 0
}

pub(crate) fn set_reuse_address(socket: PlatSocket, reuse: bool) -> bool {
    with_socket(socket, |s| s.set_reuse_address(reuse)) != 0
}

pub(crate) fn set_no_delay(socket: PlatSocket, no_delay: bool) -> bool {
    with_socket(socket, |s| s.set_tcp_nodelay(no_delay)) != 0
}

pub(crate) fn get_error(socket: PlatSocket) -> u32 {
    let mut pending = None;
    let ok = with_socket(socket, |s| {
        pending = s.take_error()?;
        Ok(())
    });
    if ok == 0 {
        // SAFETY: reads thread-local socket error state.
        return unsafe { PlatSocketLastError() };
    }
    pending.map_or(0, |error| winsock_of(&error))
}

pub unsafe fn PlatSocketSetNonBlocking(socket: PlatSocket, non_blocking: i32) -> i32 {
    i32::from(set_non_blocking(socket, non_blocking != 0))
}

pub unsafe fn PlatSocketSetBroadcast(socket: PlatSocket, broadcast: i32) -> i32 {
    i32::from(set_broadcast(socket, broadcast != 0))
}

pub unsafe fn PlatSocketSetLinger(socket: PlatSocket, on: i32, seconds: i32) -> i32 {
    i32::from(set_linger(socket, on != 0, seconds))
}

pub unsafe fn PlatSocketSetReuseAddress(socket: PlatSocket, reuse: i32) -> i32 {
    i32::from(set_reuse_address(socket, reuse != 0))
}

pub unsafe fn PlatSocketSetNoDelay(socket: PlatSocket, no_delay: i32) -> i32 {
    i32::from(set_no_delay(socket, no_delay != 0))
}

/// `SO_ERROR`, in Winsock's numbering (0: none). A failed query gives the query's error.
pub unsafe fn PlatSocketGetError(socket: PlatSocket) -> u32 {
    get_error(socket)
}

/// Copies `text` and its terminator into `out` -> false when it does not fit.
fn give_text_slice(text: &[u8], out: &mut [u8]) -> bool {
    if text.len() >= out.len() {
        return false;
    }
    out[..text.len()].copy_from_slice(text);
    out[text.len()] = 0;
    true
}

/// This machine's name (`gethostname`). A name that does not fit fails with `EFAULT`, as Winsock's.
pub(crate) fn get_host_name(out: &mut [u8]) -> bool {
    let host = gethostname::gethostname();
    if give_text_slice(host.to_string_lossy().as_bytes(), out) {
        true
    } else {
        fail(&io::Error::from_raw_os_error(efault()));
        false
    }
}

/// This machine's name (`gethostname`). A name that does not fit fails with `EFAULT`, as Winsock's.
pub unsafe fn PlatSocketGetHostName(name: *mut c_char, size: u32) -> i32 {
    let out = if name.is_null() || size == 0 {
        &mut []
    } else {
        std::slice::from_raw_parts_mut(name.cast::<u8>(), size as usize)
    };
    i32::from(get_host_name(out))
}

#[cfg(unix)]
fn efault() -> i32 {
    libc::EFAULT
}
#[cfg(windows)]
fn efault() -> i32 {
    PLAT_SOCK_EFAULT as i32
}

/// The host name's IPv4 addresses, network order, each once, at most `addresses.len()` -> how many. None: `HOST_NOT_FOUND`.
pub(crate) fn resolve_ipv4(name: &[u8], addresses: &mut [u32]) -> u32 {
    let end = name.iter().position(|&b| b == 0).unwrap_or(name.len());
    // an empty name is no host (Windows' getaddrinfo would give this machine's addresses for it; gethostbyname and
    // POSIX's getaddrinfo found none)
    let found = std::str::from_utf8(&name[..end])
        .ok()
        .filter(|host| !host.is_empty())
        .and_then(|host| (host, 0u16).to_socket_addrs().ok());
    let mut n = 0usize;
    for address in found.into_iter().flatten() {
        let SocketAddr::V4(v4) = address else { continue };
        let address = u32::from_ne_bytes(v4.ip().octets());
        if n == addresses.len() {
            break;
        }
        if !addresses[..n].contains(&address) {
            addresses[n] = address;
            n += 1;
        }
    }
    if n == 0 {
        set_last_error(PLAT_SOCK_HOST_NOT_FOUND);
    }
    n as u32
}

/// The host name's IPv4 addresses, network order, each once, at most `max` -> how many. None: `HOST_NOT_FOUND`.
pub unsafe fn PlatSocketResolveIPv4(name: *const c_char, addresses: *mut u32, max: u32) -> u32 {
    let out =
        if addresses.is_null() || max == 0 { &mut [] } else { std::slice::from_raw_parts_mut(addresses, max as usize) };
    resolve_ipv4(CStr::from_ptr(name).to_bytes(), out)
}

/// The name of a network-order address (`getnameinfo` with a name required), cut to `out`.
pub(crate) fn reverse_lookup(address: u32, out: &mut [u8]) -> bool {
    let mut host = [0u8; 1025]; // NI_MAXHOST
    if out.is_empty() || !super::imp::name_of(address, &mut host) {
        set_last_error(PLAT_SOCK_HOST_NOT_FOUND);
        return false;
    }
    let found = CStr::from_bytes_until_nul(&host).map_or(&[][..], CStr::to_bytes);
    give_text_slice(&found[..found.len().min(out.len() - 1)], out);
    true
}

/// A dotted IPv4 address ("a.b.c.d", surrounding blanks allowed) -> network order; anything else
/// `PLAT_INADDR_NONE`. `std::net::Ipv4Addr`'s form only: not `inet_addr`'s short forms ("127.1") or octal and hex
/// parts.
pub unsafe fn PlatSocketParseIPv4(text: *const c_char) -> u32 {
    parse_ipv4(CStr::from_ptr(text).to_bytes())
}

/// [`PlatSocketParseIPv4`] of a text.
pub fn parse_ipv4(text: &[u8]) -> u32 {
    std::str::from_utf8(text)
        .ok()
        .and_then(|t| t.trim_matches(|c: char| c.is_ascii_whitespace()).parse::<Ipv4Addr>().ok())
        .map_or(PLAT_INADDR_NONE, |a| u32::from_ne_bytes(a.octets()))
}

/// "a.b.c.d" of a network-order address.
pub(crate) fn format_ipv4(address: u32) -> Vec<u8> {
    Ipv4Addr::from(address.to_ne_bytes()).to_string().into_bytes()
}

/// The adapters with an IPv4 address, network order: (description, address, netmask). Windows (`netdev`): one per
/// adapter, its description ("Intel(R) Ethernet ...") and first address, as GetAdaptersInfo gave them; loopback and
/// adapters not up are left out.
#[cfg(windows)]
pub fn adapters() -> io::Result<Vec<(String, Ipv4Addr, Ipv4Addr)>> {
    let mut list = Vec::new();
    for interface in netdev::get_interfaces() {
        if interface.is_loopback() || !interface.is_up() {
            continue;
        }
        if let Some(net) = interface.ipv4.first() {
            let description = interface.description.clone().unwrap_or_else(|| interface.name.clone());
            list.push((description, net.addr(), net.netmask()));
        }
    }
    Ok(list)
}

/// POSIX (`if-addrs`, getifaddrs): one per IPv4 address, named by its interface ("en0"); loopback and interfaces not
/// running are left out.
#[cfg(unix)]
pub fn adapters() -> io::Result<Vec<(String, Ipv4Addr, Ipv4Addr)>> {
    Ok(if_addrs::get_if_addrs()?
        .into_iter()
        .filter(|i| !i.is_loopback() && i.is_oper_up())
        .filter_map(|i| match i.addr {
            if_addrs::IfAddr::V4(v4) => Some((i.name, v4.ip, v4.netmask)),
            if_addrs::IfAddr::V6(_) => None,
        })
        .collect())
}

/// The network adapters with an IPv4 address (no loopback, up), at most `max` -> how many.
pub unsafe fn PlatSocketGetAdapters(out: *mut PlatNetAdapter, max: u32) -> u32 {
    let list = match adapters() {
        Ok(list) => list,
        Err(error) => return fail(&error) as u32,
    };
    let mut n = 0u32;
    for (description, address, netmask) in list.into_iter().take(max as usize) {
        let adapter = &mut *out.add(n as usize);
        *adapter = PlatNetAdapter { mDescription: [0; 132], mAddress: 0, mNetmask: 0 };
        let bytes = description.as_bytes();
        let length = bytes.len().min(131);
        adapter.mDescription[..length].copy_from_slice(&bytes[..length]);
        adapter.mAddress = u32::from_ne_bytes(address.octets());
        adapter.mNetmask = u32::from_ne_bytes(netmask.octets());
        n += 1;
    }
    n
}
