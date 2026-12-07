//! The op and socket classes' virtuals as a Rust match over the classes (R6 WON lobby and network round 45).
//!
//! The game's C++ op and socket classes (WONRouting.h: AsyncOp, SocketOp, UDPManagerRecvOp, UDPManagerSendRecvOp,
//! RoutingOp, RustServerOp; AsyncSocket, QueueSocket, ServerConnection, RoutingConnection) were shims whose virtual
//! hooks each forwarded to their Rust object, and the Rust objects called those virtuals back through the op and
//! core tables. The game overrides none of them (its one socket subclass, LobbyLanSocket, overrides only
//! `Duplicate`), so its tables give these functions instead: each finds the object's most derived class among the
//! Rust objects the C++ object carries ([`object_of`]) and runs that class's hook. The drivers (tests/won) subclass
//! the classes and override the virtuals: their tables keep the C++ virtual calls
//! (tests/won/drv/won_drv_Routing_hooks.inl).

use std::ffi::c_void;
use std::ptr::null_mut;

use crate::cppcore::{object_of, ref_add, EeWonCoreObject as K};
use crate::status::WS_NONE;

/// The object's Rust object of the class `kind`, if the object is of that class.
fn of(o: *mut c_void, kind: K) -> Option<*mut c_void> {
    let x = object_of(o, kind);
    (!x.is_null()).then_some(x)
}

/// An op's `RunHook()`: the socket op's, the receive or request op's, the routing op's or the op base's (a plain
/// `AsyncOp`'s is empty).
///
/// # Safety
/// `o` is a live C++ op (its `RefCount*`).
pub unsafe fn ee_won_virt_op_run(o: *mut c_void) {
    // SAFETY (each arm): the op's live Rust object of the class; the op is live
    unsafe {
        if let Some(x) = of(o, K::SocketOp) {
            crate::sockop::ee_won_socketop_run_hook(x.cast());
        } else if let Some(x) = of(o, K::UdpRecv) {
            (*x.cast::<crate::udpops::EeWonUdpRecvOp>()).run();
        } else if let Some(x) = of(o, K::UdpSendRecv) {
            (*x.cast::<crate::udpops::EeWonUdpSendRecvOp>()).run();
        } else if let Some(x) = of(o, K::RouteOp) {
            crate::routecpp::ee_won_routeop_run(x.cast(), o);
        } else if let Some(x) = of(o, K::HostOp) {
            crate::hostop::ee_won_hostop_run(x.cast());
        }
    }
}

/// An op's `CleanupHook()`, by the classes as [`ee_won_virt_op_run`]; a socket op's gets the op's status.
///
/// # Safety
/// As [`ee_won_virt_op_run`].
pub unsafe fn ee_won_virt_op_cleanup(o: *mut c_void) {
    // SAFETY (each arm): as above
    unsafe {
        if let Some(x) = of(o, K::SocketOp) {
            let status = crate::cppcore::op(o).map_or(WS_NONE, |a| a.status());
            crate::sockops::ee_won_socketop_cleanup(x.cast(), o, status as i32);
        } else if let Some(x) = of(o, K::UdpRecv) {
            (*x.cast::<crate::udpops::EeWonUdpRecvOp>()).cleanup();
        } else if let Some(x) = of(o, K::UdpSendRecv) {
            (*x.cast::<crate::udpops::EeWonUdpSendRecvOp>()).cleanup();
        } else if let Some(x) = of(o, K::RouteOp) {
            crate::routecpp::ee_won_routeop_cleanup(x.cast());
        } else if let Some(x) = of(o, K::HostOp) {
            crate::hostop::ee_won_hostop_cleanup(x.cast());
        }
    }
}

/// An op's `CallbackHook(child, param)`: a tracked sub-op completed; the op base's answer (false: ignored for the
/// others).
///
/// # Safety
/// As [`ee_won_virt_op_run`]; `child` is the live sub-op.
pub unsafe fn ee_won_virt_op_callback(o: *mut c_void, child: *mut c_void, param: i32) -> bool {
    // SAFETY: as above
    of(o, K::HostOp).is_some_and(|x| unsafe { crate::hostop::ee_won_hostop_callback(x.cast(), param, child) })
}

/// A socket op's `Start()` (0) or `Continue()` (1): its kind's (sockops.rs) at the op's run mode, start and
/// timeout.
///
/// # Safety
/// `o` is a live C++ socket op.
unsafe fn socketop_step(o: *mut c_void, cont: bool) -> i32 {
    let (Some(x), Some(a)) = (of(o, K::SocketOp), crate::cppcore::op(o)) else { return WS_NONE as i32 };
    // SAFETY: the op's live Rust object
    unsafe {
        if cont {
            crate::sockops::ee_won_socketop_continue(x.cast(), a.timing())
        } else {
            crate::sockops::ee_won_socketop_start(x.cast(), a.timing())
        }
    }
}

/// A socket op's `Start()`.
///
/// # Safety
/// As [`socketop_step`].
pub unsafe extern "C" fn ee_won_virt_socketop_start(o: *mut c_void) -> i32 {
    // SAFETY: the contract
    unsafe { socketop_step(o, false) }
}

/// A socket op's `Continue()`.
///
/// # Safety
/// As [`socketop_step`].
pub unsafe extern "C" fn ee_won_virt_socketop_continue(o: *mut c_void) -> i32 {
    // SAFETY: the contract
    unsafe { socketop_step(o, true) }
}

/// A socket op's `Duplicate()`: a fresh op of its kind on the same socket (null for the others).
///
/// # Safety
/// As [`socketop_step`].
pub unsafe extern "C" fn ee_won_virt_socketop_duplicate(o: *mut c_void) -> *mut c_void {
    // SAFETY: the op's live Rust object
    of(o, K::SocketOp).map_or(null_mut(), |x| unsafe { crate::sockops::ee_won_socketop_duplicate(x.cast()) })
}

/// A socket's `OpenHook()` (0), `CloseHook()` (1) or `KillHook()` (2): a routing connection's close and kill, a
/// server connection's, else the queue socket's (whose open hook the connections inherit); a plain
/// `AsyncSocket`'s are empty.
///
/// # Safety
/// `s` is a live C++ socket (its `RefCount*`).
pub unsafe extern "C" fn ee_won_virt_socket_hook(s: *mut c_void, which: i32) {
    // SAFETY (each arm): the socket's live Rust object of the class
    unsafe {
        if which != 0 {
            if let Some(x) = of(s, K::RouteConn) {
                return if which == 1 {
                    crate::routeconn::ee_won_routeconn_close_hook(x.cast())
                } else {
                    crate::routeconn::ee_won_routeconn_kill_hook(x.cast())
                };
            }
            if let Some(x) = of(s, K::ServerConn) {
                return if which == 1 {
                    (*x.cast::<crate::servconn::EeWonServerConn>()).close_hook()
                } else {
                    (*x.cast::<crate::servconn::EeWonServerConn>()).kill_hook()
                };
            }
        }
        if let Some(x) = of(s, K::Queue) {
            let q = &*x.cast::<crate::qsock::EeWonQueueSocket>();
            match which {
                0 => q.open_hook(),
                1 => q.close_hook(),
                _ => q.kill_hook(),
            }
        }
    }
}

/// A routing connection's `RoutingOpCompleteHook(op)` (`which` 0: empty, null) or `GetUnsolicitedDerivedOp(type)`
/// (1): a new derived-server op (`RoutingOp_DerivedServerOp`, 60) on the connection with one reference for the
/// caller.
///
/// # Safety
/// `conn` is a live C++ routing connection.
pub unsafe extern "C" fn ee_won_virt_route(conn: *mut c_void, which: i32, _op: *mut c_void, _ty: u8) -> *mut c_void {
    if which == 0 {
        return null_mut();
    }
    let o = crate::cppnet::new_route_op(conn, 60);
    ref_add(o);
    o
}
