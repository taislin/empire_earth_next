//! Host name, IPv4 parsing/formatting, DNS resolution, reverse lookup, and local network adapter enumeration.
//!
//! Replaces the host/address helpers formerly in `plat_sys/socket*.rs` without any legacy `PlatSocket` or
//! Winsock error-numbering machinery.

use std::ffi::CStr;
use std::io;
use std::net::{Ipv4Addr, SocketAddr, ToSocketAddrs};

/// Sentinel returned by [`parse_ipv4`] for invalid addresses (`INADDR_NONE`).
pub const INADDR_NONE: u32 = 0xFFFF_FFFF;

/// Copies `text` and its NUL terminator into `out`; returns `false` if it does not fit.
fn write_cstr_slice(text: &[u8], out: &mut [u8]) -> bool {
    if text.len() >= out.len() {
        return false;
    }
    out[..text.len()].copy_from_slice(text);
    out[text.len()] = 0;
    true
}

/// This machine's host name (`gethostname`).
pub fn host_name_bytes() -> Vec<u8> {
    gethostname::gethostname().to_string_lossy().into_owned().into_bytes()
}

/// Copies this machine's host name as a NUL-terminated string into `out`; returns `false` if it does not fit.
pub fn get_host_name(out: &mut [u8]) -> bool {
    let host = host_name_bytes();
    write_cstr_slice(&host, out)
}

/// Resolves a host name to up to `addresses.len()` unique IPv4 addresses in network byte order.
/// Returns the number of addresses written.
pub fn resolve_ipv4(name: &[u8], addresses: &mut [u32]) -> u32 {
    let end = name.iter().position(|&b| b == 0).unwrap_or(name.len());
    // An empty name is no host (Windows' getaddrinfo would return local addresses for it).
    let found = std::str::from_utf8(&name[..end])
        .ok()
        .filter(|host| !host.is_empty())
        .and_then(|host| (host, 0u16).to_socket_addrs().ok());
    let mut n = 0usize;
    for address in found.into_iter().flatten() {
        let SocketAddr::V4(v4) = address else { continue };
        let addr = u32::from_ne_bytes(v4.ip().octets());
        if n == addresses.len() {
            break;
        }
        if !addresses[..n].contains(&addr) {
            addresses[n] = addr;
            n += 1;
        }
    }
    n as u32
}

/// Reverse-resolves a network-order IPv4 address (`getnameinfo` with `NI_NAMEREQD`) into `out` (NUL-terminated).
pub fn reverse_lookup(address: u32, out: &mut [u8]) -> bool {
    let mut host = [0u8; 1025]; // NI_MAXHOST
    if out.is_empty() || !name_of_ipv4(address, &mut host) {
        return false;
    }
    let found = CStr::from_bytes_until_nul(&host).map_or(&[][..], CStr::to_bytes);
    write_cstr_slice(&found[..found.len().min(out.len() - 1)], out);
    true
}

#[cfg(unix)]
fn name_of_ipv4(address: u32, host: &mut [u8]) -> bool {
    // SAFETY: `libc::sockaddr_in` is a plain C struct; `getnameinfo` writes at most `host.len()` bytes.
    unsafe {
        let mut native: libc::sockaddr_in = std::mem::zeroed();
        #[cfg(target_vendor = "apple")]
        {
            native.sin_len = std::mem::size_of::<libc::sockaddr_in>() as u8;
        }
        native.sin_family = libc::AF_INET as libc::sa_family_t;
        native.sin_port = 0;
        native.sin_addr.s_addr = address;
        libc::getnameinfo(
            (&raw const native).cast(),
            std::mem::size_of::<libc::sockaddr_in>() as libc::socklen_t,
            host.as_mut_ptr().cast(),
            host.len() as _,
            std::ptr::null_mut(),
            0,
            libc::NI_NAMEREQD,
        ) == 0
    }
}

#[cfg(windows)]
fn name_of_ipv4(address: u32, host: &mut [u8]) -> bool {
    use windows_sys::Win32::Networking::WinSock::{getnameinfo, AF_INET, IN_ADDR, IN_ADDR_0, NI_NAMEREQD, SOCKADDR_IN};
    let native = SOCKADDR_IN {
        sin_family: AF_INET,
        sin_port: 0,
        sin_addr: IN_ADDR { S_un: IN_ADDR_0 { S_addr: address } },
        sin_zero: [0; 8],
    };
    let at: *const SOCKADDR_IN = &native;
    // SAFETY: valid `SOCKADDR_IN` and `host` buffer of their respective lengths; no service requested.
    unsafe {
        getnameinfo(
            at.cast(),
            std::mem::size_of::<SOCKADDR_IN>() as i32,
            host.as_mut_ptr(),
            host.len() as u32,
            std::ptr::null_mut(),
            0,
            NI_NAMEREQD as i32,
        ) == 0
    }
}

/// Parses a dotted IPv4 address ("a.b.c.d", surrounding ASCII whitespace allowed) into network byte order;
/// returns [`INADDR_NONE`] on failure.
pub fn parse_ipv4(text: &[u8]) -> u32 {
    let end = text.iter().position(|&b| b == 0).unwrap_or(text.len());
    std::str::from_utf8(&text[..end])
        .ok()
        .and_then(|t| t.trim_matches(|c: char| c.is_ascii_whitespace()).parse::<Ipv4Addr>().ok())
        .map_or(INADDR_NONE, |a| u32::from_ne_bytes(a.octets()))
}

/// Formats a network-order IPv4 address as `"a.b.c.d"`.
pub fn format_ipv4(address: u32) -> Vec<u8> {
    Ipv4Addr::from(address.to_ne_bytes()).to_string().into_bytes()
}

/// Enumerates up, non-loopback IPv4 network adapters as `(description, address, netmask)`.
#[cfg(windows)]
pub fn adapters_ipv4() -> io::Result<Vec<(String, Ipv4Addr, Ipv4Addr)>> {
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

/// Enumerates up, non-loopback IPv4 network adapters as `(interface_name, address, netmask)`.
#[cfg(unix)]
pub fn adapters_ipv4() -> io::Result<Vec<(String, Ipv4Addr, Ipv4Addr)>> {
    Ok(if_addrs::get_if_addrs()?
        .into_iter()
        .filter(|i| !i.is_loopback() && i.is_oper_up())
        .filter_map(|i| match i.addr {
            if_addrs::IfAddr::V4(v4) => Some((i.name, v4.ip, v4.netmask)),
            if_addrs::IfAddr::V6(_) => None,
        })
        .collect())
}

/// Up to `max` up, non-loopback IPv4 adapters as `(description_bytes, network_order_addr, network_order_mask)`.
pub fn adapters(max: u32) -> Vec<(Vec<u8>, u32, u32)> {
    let Ok(list) = adapters_ipv4() else {
        return Vec::new();
    };
    list.into_iter()
        .take(max as usize)
        .map(|(description, address, netmask)| {
            (description.into_bytes(), u32::from_ne_bytes(address.octets()), u32::from_ne_bytes(netmask.octets()))
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_and_format_ipv4() {
        let lo = 0x7F00_0001u32.to_be();
        assert_eq!(parse_ipv4(b"127.0.0.1"), lo);
        assert_eq!(parse_ipv4(b"  127.0.0.1\t"), lo);
        assert_eq!(parse_ipv4(b"127.0.0.1\0junk"), lo);
        assert_eq!(format_ipv4(lo), b"127.0.0.1");
        for bad in [&b""[..], b"127.1", b"256.0.0.1", b"not-an-ip"] {
            assert_eq!(parse_ipv4(bad), INADDR_NONE);
        }
    }

    #[test]
    fn host_name_and_resolve_loopback() {
        let mut buf = [0u8; 256];
        assert!(get_host_name(&mut buf));
        assert!(!get_host_name(&mut [0u8; 1]));
        let mut addrs = [0u32; 4];
        assert_eq!(resolve_ipv4(b"127.0.0.1", &mut addrs), 1);
        assert_eq!(addrs[0], 0x7F00_0001u32.to_be());
        assert_eq!(resolve_ipv4(b"", &mut addrs), 0);
        assert_eq!(resolve_ipv4(b"no-such-host.invalid", &mut addrs), 0);
    }

    #[test]
    fn reverse_lookup_truncates_safely() {
        let mut short = [0u8; 4];
        // On some minimal containers 127.0.0.1 may or may not have a reverse entry; empty slice always fails.
        assert!(!reverse_lookup(0x7F00_0001u32.to_be(), &mut []));
        if reverse_lookup(0x7F00_0001u32.to_be(), &mut short) {
            assert_eq!(short[3], 0);
        }
    }
}
