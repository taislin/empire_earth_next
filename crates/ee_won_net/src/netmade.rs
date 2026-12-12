//! The op, socket and routing classes the game makes, as Rust-made RefCounts (R6 WON round 53).
//!
//! WONRouting.h's AsyncOp, SocketOp, UDPManagerRecvOp, UDPManagerSendRecvOp, RoutingOp, RustServerOp, AsyncSocket,
//! QueueSocket, BlockingSocket, ServerConnection, RoutingConnection, UDPManager and the lobby's LobbyLanSocket were
//! C++ shells whose state was each class's Rust object (opobj.rs, sockop.rs, udpops.rs, routeop.rs, hostop.rs,
//! sockobj.rs, qsock.rs, servconn.rs, routeconn.rs, udpmgr.rs) and whose virtuals the game answered in Rust already
//! (virt.rs). In the game they are now one RefCount without a vtable ([`NetRc`]): its kind (rckind.rs, 35-46) says
//! which class it is, it owns the class chain's Rust objects (base first, each entered under it in objreg.rs, so the
//! look-ups find them as they found them under the C++ object), and it is freed by its kind at its last reference
//! (the C++ destructors' order: the most derived object first). The drivers (tests/won) keep the C++ classes as
//! they were (tests/won/drv/won_routing_frozen.h).

use std::ffi::c_void;
use std::ptr::{null, null_mut};

use crate::cppcore::{EeWonCoreHooks, EeWonCoreObject as K, EeWonCoreSocketOp};
use crate::hostbase::EeWonHostInit;
use crate::hostop::EeWonHostOp;
use crate::ipobj::EeWonIpAddr;
use crate::opobj::{EeWonAsyncOpHooks, EeWonOpTracker};
use crate::qsock::EeWonLanSocketHooks;
use crate::rckind::EeWonRcKind;
use crate::udpops::EeWonUdpBody;

/// A Rust-made op, socket or manager: the RefCount's head (no vtable, the count, the kind), the class chain's Rust
/// objects (base first; null past the class's depth), a routing op's connection (a reference held) or a LAN
/// socket's client table, a server op's tracker and a socket's type.
#[repr(C)]
struct NetRc {
    vtable: *const c_void,
    refs: i32,
    kind: u32,
    parts: [*mut c_void; 4],
    extra: *mut c_void,
    tracker: *mut EeWonOpTracker,
    ty: i32,
}

/// The game's op table (WONRouting.h's `WonHooks::Ops` until R6 WON round 53): the classes' virtual hooks a Rust
/// match (virt.rs), the core's queue and timer, the references and completions Rust's.
pub static GAME_OPS: EeWonAsyncOpHooks = EeWonAsyncOpHooks {
    run_hook: Some(crate::virt::ee_won_virt_op_run),
    cleanup_hook: Some(crate::virt::ee_won_virt_op_cleanup),
    core_queue: Some(crate::apicore::ee_won_api_queue_op),
    timer_add: Some(crate::apicore::ee_won_api_add_timer_op),
    timer_remove: Some(crate::apicore::ee_won_api_remove_timer_op),
    completion_add_ref: Some(crate::rc::add),
    completion_release: Some(crate::rc::release),
    completion_call: Some(crate::cppcore::n_completion_call),
    op_add_ref: Some(crate::rc::add),
    op_release: Some(crate::rc::release),
    op_kill: Some(crate::cppcore::ee_won_cpp_op_kill),
    ref_add: Some(crate::rc::add),
    ref_release: Some(crate::rc::release),
    new_completion: Some(crate::opobj::ee_won_completion_new_rc),
    callback_hook: Some(crate::virt::ee_won_virt_op_callback),
};

/// The game's op table (the op objects', the trackers', the core's and the auth context's).
pub fn ee_won_netmade_ops() -> *const EeWonAsyncOpHooks {
    &GAME_OPS
}

/// Binds the game's core table (the C++ calls the objects still make: a `ByteBuffer`'s bytes) and makes this
/// module the maker of a Rust op's C++ op.
///
/// # Safety
/// `core` is the game's static table.
pub unsafe fn ee_won_netmade_bind(core: *const EeWonCoreHooks) {
    crate::cppcore::bind(core);
    crate::cppcore::ee_won_core_set_new_host_op(Some(ee_won_netmade_host_op));
}

fn core() -> *const EeWonCoreHooks {
    crate::cppcore::core().map_or(null(), |c| c as *const EeWonCoreHooks)
}

fn make(kind: EeWonRcKind, ty: i32) -> *mut NetRc {
    Box::into_raw(Box::new(NetRc {
        vtable: null(),
        refs: 0,
        kind: kind.raw(),
        parts: [null_mut(); 4],
        extra: null_mut(),
        tracker: null_mut(),
        ty,
    }))
}

/// A new op of the kind: its op object made first (the `AsyncOp` base).
fn make_op(kind: EeWonRcKind) -> *mut NetRc {
    let r = make(kind, 0);
    // SAFETY: the new RefCount; the static table
    unsafe { (*r).parts[0] = crate::opobj::ee_won_asyncop_new(r.cast(), &GAME_OPS).cast() };
    r
}

/// `new AsyncOp`: an idle op (no reference taken yet, as every maker here).
pub extern "C" fn ee_won_netmade_op() -> *mut c_void {
    make_op(EeWonRcKind::NetOp).cast()
}

/// `new SocketOp(kind, socket, bytes, addr, size)`: an op of the socket op class on the socket (null: none), the
/// bytes (a reference taken), the address (copied; null: an empty one) and the length or size.
///
/// # Safety
/// `socket` and `bytes` are null or live RefCounts; `addr` null or a live value; the core table is bound.
pub unsafe extern "C" fn ee_won_netmade_socketop(
    kind: EeWonCoreSocketOp,
    socket: *mut c_void,
    bytes: *mut c_void,
    addr: *const EeWonIpAddr,
    size: u32,
) -> *mut c_void {
    let r = make_op(EeWonRcKind::NetSocketOp);
    // SAFETY: the new op; the caller's contract
    unsafe {
        (*r).parts[1] =
            crate::sockops::ee_won_socketop_new_kind(r.cast(), core(), kind, socket, bytes, addr, size).cast();
    }
    r.cast()
}

/// `new UDPManagerRecvOp(addr)`: a receive from the address (copied; null: any sender).
///
/// # Safety
/// `addr` is null or a live value; the core table is bound.
pub unsafe extern "C" fn ee_won_netmade_udp_recvop(addr: *const EeWonIpAddr) -> *mut c_void {
    let r = make_op(EeWonRcKind::NetUdpRecvOp);
    // SAFETY: the new op; the caller's contract
    unsafe { (*r).parts[1] = crate::udpops::ee_won_udprecvop_new(r.cast(), core(), addr).cast() };
    r.cast()
}

/// `new UDPManagerSendRecvOp(body, addr, manager)`: a request with a Rust body to the address over the manager.
///
/// # Safety
/// `addr` is a live value; `manager` null or a live manager; the core table is bound.
pub unsafe fn ee_won_netmade_udp_sendrecvop(
    body: EeWonUdpBody,
    addr: *const EeWonIpAddr,
    manager: *mut c_void,
) -> *mut c_void {
    let r = make_op(EeWonRcKind::NetUdpSendRecvOp);
    // SAFETY: the new op; the caller's contract
    unsafe {
        (*r).parts[1] = crate::udpops::ee_won_udpsendrecvop_new_body(r.cast(), core(), body, addr, manager).cast();
    }
    r.cast()
}

/// `new RoutingOp(conn, type)`: a routing op of the type on the connection (null: none; a reference held).
///
/// # Safety
/// `conn` is null or a live routing connection.
pub unsafe extern "C" fn ee_won_netmade_route_op(conn: *mut c_void, ty: i32) -> *mut c_void {
    let r = make_op(EeWonRcKind::NetRouteOp);
    crate::cppcore::ref_add(conn);
    // SAFETY: the new op
    unsafe {
        (*r).extra = conn;
        (*r).parts[1] = crate::routecpp::ee_won_routeop_new_for(ty, conn, r.cast()).cast();
    }
    r.cast()
}

/// A server op on the Rust op base (`RustServerOp`), its tracker made.
fn make_host(op: *mut EeWonHostOp) -> *mut NetRc {
    let r = make_op(EeWonRcKind::NetHostOp);
    // SAFETY: the new op; the static table
    unsafe {
        (*r).tracker = crate::opobj::ee_won_op_tracker_new(&GAME_OPS);
        (*r).parts[1] = op.cast();
    }
    r
}

/// `new RustServerOp(op)`: the op's C++ op (it takes `op`), its length field and time limits, no auth; the maker
/// the Rust ops' requests call (cppcore.rs `new_host_op`).
///
/// # Safety
/// `op` is a new Rust op, taken.
pub unsafe fn ee_won_netmade_host_op(op: *mut EeWonHostOp) -> *mut c_void {
    let r = make_host(op);
    // SAFETY: the new op's objects
    unsafe {
        crate::hostop::ee_won_hostop_bind_native(op, None, r.cast(), r.cast(), (*r).parts[0].cast(), (*r).tracker)
    };
    r.cast()
}

/// `new RustServerOp(op, init, obj, obj2, num)`: as [`ee_won_netmade_host_op`], then the init's members.
///
/// # Safety
/// As [`ee_won_netmade_host_op`]; `obj` and `obj2` are what the init takes.
pub unsafe fn ee_won_netmade_host_op_init(
    op: *mut EeWonHostOp,
    init: EeWonHostInit,
    obj: *mut c_void,
    obj2: *mut c_void,
    num: i32,
) -> *mut c_void {
    let r = make_host(op);
    // SAFETY: the new op's objects; the caller's contract
    unsafe {
        crate::hostbase::ee_won_hostop_bind_init(op, r.cast(), (*r).parts[0].cast(), (*r).tracker, init, obj, obj2, num)
    };
    r.cast()
}

/// A new socket of the kind and type: its socket object first (the `AsyncSocket` base).
fn make_socket(kind: EeWonRcKind, ty: i32) -> *mut NetRc {
    let r = make(kind, ty);
    // SAFETY: the new RefCount; the bound table
    unsafe { (*r).parts[0] = crate::sockobj::ee_won_asyncsocket_new(r.cast(), core(), ty).cast() };
    r
}

/// A new queue socket of the kind and type (`QueueSocket` and the classes over it).
fn make_queue(kind: EeWonRcKind, ty: i32) -> *mut NetRc {
    let r = make_socket(kind, ty);
    // SAFETY: the new socket and its lock
    unsafe {
        let lock = crate::sockobj::ee_won_asyncsocket_mutex((*r).parts[0].cast());
        (*r).parts[1] = crate::qsock::ee_won_queuesocket_new(r.cast(), core(), lock).cast();
    }
    r
}

/// `new AsyncSocket(type)`: a closed socket (0 stream, 1 datagram) with a 4-byte length field.
///
/// # Safety
/// The core table is bound.
pub unsafe fn ee_won_netmade_socket(ty: i32) -> *mut c_void {
    make_socket(EeWonRcKind::NetSocket, ty).cast()
}

/// `new QueueSocket(type)`, or `new BlockingSocket(type)` (the core table's `new_queue_socket`).
///
/// # Safety
/// The core table is bound.
pub unsafe extern "C" fn ee_won_netmade_queue_socket(ty: i32, blocking: bool) -> *mut c_void {
    make_queue(if blocking { EeWonRcKind::NetBlockingSocket } else { EeWonRcKind::NetQueueSocket }, ty).cast()
}

/// `new LobbyLanSocket`: a blocking stream socket with a 2-byte length field and no client, its client's calls the
/// table's.
///
/// # Safety
/// `hooks` is a static table; the core table is bound.
pub unsafe fn ee_won_netmade_lan_socket(hooks: *const EeWonLanSocketHooks) -> *mut c_void {
    let r = make_queue(EeWonRcKind::NetLanSocket, 0);
    // SAFETY: the new socket; the caller's table
    unsafe {
        let lan = crate::qsock::ee_won_lansocket_new(r.cast(), hooks);
        crate::objreg::enter(r.cast(), K::LanSocket, lan.cast());
        (*r).parts[2] = lan.cast();
        (*r).extra = hooks as *mut c_void;
        crate::sockobj::ee_won_asyncsocket_set_length_field_size((*r).parts[0].cast(), 2);
    }
    r.cast()
}

/// `new RoutingConnection`: an unauthenticated server connection with a 300-second keep-alive, 2-byte length
/// fields, every derived-server message unsolicited.
///
/// # Safety
/// The core table is bound.
pub unsafe fn ee_won_netmade_route_conn() -> *mut c_void {
    let r = make_queue(EeWonRcKind::NetRouteConn, 0);
    // SAFETY: the new socket and its lock
    unsafe {
        let lock = crate::sockobj::ee_won_asyncsocket_mutex((*r).parts[0].cast());
        (*r).parts[2] = crate::servconn::ee_won_servconn_new(r.cast(), core(), null(), lock).cast();
        (*r).parts[3] = crate::routecpp::ee_won_routeconn_new_core(r.cast(), core(), lock).cast();
        crate::sockobj::ee_won_asyncsocket_set_length_field_size((*r).parts[0].cast(), 2);
    }
    r.cast()
}

/// `new UDPManager`: unbound.
///
/// # Safety
/// The core table is bound.
pub unsafe fn ee_won_netmade_udp_manager() -> *mut c_void {
    let r = make(EeWonRcKind::NetUdpManager, 0);
    // SAFETY: the new RefCount
    unsafe { (*r).parts[0] = crate::udpmgr::ee_won_udpmanager_new(r.cast(), core()).cast() };
    r.cast()
}

fn kind_of(s: *mut c_void) -> Option<(EeWonRcKind, &'static NetRc)> {
    if s.is_null() || !crate::rc::bound() {
        return None;
    }
    // SAFETY: a live RefCount once the C++ free is bound: its first word is the vtable pointer
    let r = unsafe { &*(s as *const NetRc) };
    if !r.vtable.is_null() {
        return None;
    }
    let k = [
        EeWonRcKind::NetSocket,
        EeWonRcKind::NetQueueSocket,
        EeWonRcKind::NetBlockingSocket,
        EeWonRcKind::NetLanSocket,
        EeWonRcKind::NetRouteConn,
    ]
    .into_iter()
    .find(|k| k.raw() == r.kind)?;
    Some((k, r))
}

/// A socket's `Duplicate()`: a new, unopened socket of its class (a connection's is a blocking socket, as the
/// original's BlockingSocket::Duplicate; a LAN socket's a LAN socket); null for another object.
///
/// # Safety
/// `s` is a live socket; the core table is bound.
pub unsafe extern "C" fn ee_won_netmade_duplicate(s: *mut c_void) -> *mut c_void {
    let Some((k, r)) = kind_of(s) else { return null_mut() };
    // SAFETY: the bound table; a LAN socket's static client table
    unsafe {
        match k {
            EeWonRcKind::NetSocket => ee_won_netmade_socket(r.ty),
            EeWonRcKind::NetQueueSocket => ee_won_netmade_queue_socket(r.ty, false),
            EeWonRcKind::NetLanSocket => ee_won_netmade_lan_socket(r.extra as *const EeWonLanSocketHooks),
            _ => ee_won_netmade_queue_socket(r.ty, true),
        }
    }
}

/// A socket's `Fn2B0D90(port, reuse)`: bound to the local host's address on the port.
///
/// # Safety
/// `s` is a live socket.
pub unsafe extern "C" fn ee_won_netmade_bind_local(s: *mut c_void, port: u16, reuse: bool) -> i32 {
    let sock = crate::cppcore::object_of(s, K::Socket);
    if sock.is_null() {
        return crate::status::WS_NONE as i32;
    }
    let a = crate::ipaddr::Addr::from_host(crate::ipobj::local_host() as u32, port);
    // SAFETY: the socket's live object
    unsafe { crate::sockobj::ee_won_asyncsocket_bind(sock.cast(), a.address, a.port, reuse) }
}

/// Whether `kind` is one of this module's.
pub const fn is_made(kind: u32) -> bool {
    kind >= EeWonRcKind::NetOp as u32 && kind <= EeWonRcKind::NetUdpManager as u32
}

/// An object this module made, freed at its last reference: the class chain's objects, the most derived first.
///
/// # Safety
/// `p` came from a maker here, not used after.
pub unsafe fn free_rc(p: *mut c_void) {
    // SAFETY: the contract: made by Box
    let r = unsafe { Box::from_raw(p as *mut NetRc) };
    let [a, b, c, d] = r.parts;
    let k = r.kind;
    let is = |x: EeWonRcKind| k == x.raw();
    // SAFETY: each the object its maker made for the kind, freed once
    unsafe {
        if is(EeWonRcKind::NetUdpManager) {
            return crate::udpmgr::ee_won_udpmanager_free(a.cast());
        }
        if k <= EeWonRcKind::NetHostOp as u32 {
            // an op: its class's object, a routing op's connection, a server op's tracker, then the op base
            if is(EeWonRcKind::NetSocketOp) {
                crate::sockop::ee_won_socketop_free(b.cast());
            } else if is(EeWonRcKind::NetUdpRecvOp) {
                crate::udpops::ee_won_udprecvop_free(b.cast());
            } else if is(EeWonRcKind::NetUdpSendRecvOp) {
                crate::udpops::ee_won_udpsendrecvop_free(b.cast());
            } else if is(EeWonRcKind::NetRouteOp) {
                crate::routeop::ee_won_routeop_free(b.cast());
                crate::cppcore::ref_release(r.extra);
            } else if is(EeWonRcKind::NetHostOp) {
                crate::hostop::ee_won_hostop_free(b.cast());
                crate::opobj::ee_won_op_tracker_free(r.tracker);
            }
            return crate::opobj::ee_won_asyncop_free(a.cast());
        }
        // a socket: a connection's routing and server objects or a LAN socket's, the queue, then the socket base
        if is(EeWonRcKind::NetRouteConn) {
            crate::routeconn::ee_won_routeconn_free(d.cast());
            crate::servconn::ee_won_servconn_free(c.cast());
        } else if is(EeWonRcKind::NetLanSocket) {
            crate::objreg::leave(c);
            crate::qsock::ee_won_lansocket_free(c.cast());
        }
        if !b.is_null() {
            crate::qsock::ee_won_queuesocket_free(b.cast());
        }
        crate::sockobj::ee_won_asyncsocket_free(a.cast());
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn kinds_are_contiguous() {
        assert!(is_made(EeWonRcKind::NetOp.raw()));
        assert!(is_made(EeWonRcKind::NetHostOp.raw()));
        assert!(is_made(EeWonRcKind::NetUdpManager.raw()));
        assert!(!is_made(EeWonRcKind::ServerContext.raw()));
        assert!(!is_made(EeWonRcKind::Boxed.raw()));
        assert!(!EeWonRcKind::is_net(EeWonRcKind::Text.raw()));
        assert!(!EeWonRcKind::is_net(48));
        assert!((EeWonRcKind::NetHostOp as u32) < EeWonRcKind::NetSocket as u32);
    }
}
