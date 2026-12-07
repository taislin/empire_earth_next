//! The C ABI of WON's network layer for the C++ forwarders: WONStatusToString, NetStats, IPAddr, AsyncSocket's core
//! and the socket ops' algorithms. Addresses cross as (address, port), both in network byte order (a
//! `PlatSockAddrIn`'s `mAddress` and `mPort`). Statuses are `long` (the C++ `WONStatus`).

use crate::ipaddr;
use crate::ops;
use crate::socket;
use crate::status;
use std::ffi::{c_char, c_void};

// ---- WONStatus

thread_local! {
    /// The text of the last unnamed status this thread asked for (the C++ shared one 1024-byte buffer).
    static UNNAMED_STATUS: std::cell::RefCell<std::ffi::CString> = std::cell::RefCell::new(std::ffi::CString::default());
}

/// `WONStatusToString` (WONRouting.h's inline shim; WONStatus.cpp is deleted): the status's name. A `WS_` name is a
/// static string; another (a number, a DB proxy game-specific error) is valid until this thread's next unnamed one.
pub fn ee_won_status_text(s: i32) -> *const c_char {
    if let Some(n) = status::named(s as status::Status) {
        return n.as_ptr();
    }
    let text = std::ffi::CString::new(status::unnamed(s as status::Status)).expect("digits and letters");
    UNNAMED_STATUS.with(|t| {
        *t.borrow_mut() = text;
        t.borrow().as_ptr()
    })
}

// ---- NetStats

// ---- IPAddr

/// Receives one local address: its name (`length` bytes) and the host-order address.
pub type EeWonAddressSink = unsafe extern "C" fn(context: *mut c_void, name: *const u8, length: usize, host: u32);

/// `LobbyGetNetAddresses`: each of this machine's addresses to `sink`, in order.
///
/// # Safety
/// The sink is called during the call only.
pub unsafe fn ee_won_ipaddr_local_addresses(details: bool, sink: EeWonAddressSink, context: *mut c_void) {
    for (name, host) in ipaddr::local_addresses(details) {
        // SAFETY: the sink's contract
        unsafe { sink(context, name.as_ptr(), name.len(), host) };
    }
}

/// `AsyncSocket::HasInternetConnection`.
pub fn ee_won_has_internet_connection() -> bool {
    ipaddr::has_internet_connection()
}

// ---- AsyncSocket's socket system (the socket itself is sockobj.rs's object)

/// `StartWinsock`.
pub fn ee_won_socket_start() -> i32 {
    socket::start() as i32
}

/// `StopWinsock`.
pub fn ee_won_socket_stop() -> i32 {
    socket::stop() as i32
}

// ---- the ops

/// WON's millisecond tick (`WONTickCount`).
pub fn ee_won_tick() -> u32 {
    ops::tick()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn status_names_through_the_abi() {
        let text = |s| unsafe { std::ffi::CStr::from_ptr(ee_won_status_text(s)) }.to_str().unwrap().to_string();
        assert_eq!(text(100001), "WS_TimedOut");
        assert_eq!(text(-2950), "DBProxyServ_GameSpecificError-2950");
        assert_eq!(text(123456), "123456");
        // a named one does not disturb the last unnamed text
        let p = ee_won_status_text(99_999);
        let _ = text(0);
        assert_eq!(unsafe { std::ffi::CStr::from_ptr(p) }.to_str().unwrap(), "99999");
    }

    #[test]
    fn the_status_constants_are_the_rust_table() {
        let mut seen = 0;
        for &(name, value) in crate::status_codes::ALL {
            if !name.starts_with("WS_") {
                continue;
            }
            assert_eq!(status::named(value.into()).map(|n| n.to_str().unwrap()), Some(name), "{name}");
            seen += 1;
        }
        assert_eq!(seen, status::NAMES.len());
    }
}
