//! The C++ network objects' calls for the lobby's Rust logics (R6 WONLobby round 28): what the logics' hosts did on
//! an `AsyncOp`, a socket op, a queue socket or a `ByteBuffer` (each a shim over its Rust object since the net
//! rounds) made on the Rust objects directly, the objects found through the library's core table
//! ([`crate::cppcore`]). Every pointer is the C++ object's `RefCount*`; a null object is a no-op (or 0 / false /
//! null), as are all calls before the table is bound ([`bound`]: the drivers without the C++ classes).

use std::ffi::c_void;
use std::ptr::null_mut;

use crate::buffer::EeWonByteBuffer;
use crate::cppcore::{self, EeWonCoreObject, EeWonCoreSocketOp};
use crate::ipobj::EeWonIpAddr;
use crate::sockop::EeWonSocketOp;

/// Whether the C++ classes' table is bound (the game, a driver over the classes).
pub fn bound() -> bool {
    cppcore::core().is_some()
}
/// `o->AddRef()`, `o->Release()`.
pub fn ref_add(o: *mut c_void) {
    cppcore::ref_add(o)
}
pub fn ref_release(o: *mut c_void) {
    cppcore::ref_release(o)
}

/// `op->GetStatus()` (0 for none).
pub fn op_status(o: *mut c_void) -> i32 {
    cppcore::op(o).map_or(0, |op| op.status() as i32)
}
/// `op->IsKilled()`.
pub fn op_killed(o: *mut c_void) -> bool {
    cppcore::op(o).is_some_and(|op| op.killed())
}
/// `op->Succeeded()`: finished without error and not killed.
pub fn op_succeeded(o: *mut c_void) -> bool {
    op_status(o) == 0 && !op_killed(o)
}
/// `op->Kill(finish)`.
pub fn op_kill(o: *mut c_void, finish: bool) {
    if let Some(op) = cppcore::op(o) {
        op.kill(finish)
    }
}
/// `op->ForceFinish(status)`: finished even when finished, unless its completion is pending.
pub fn op_force_finish(o: *mut c_void, status: i32) {
    if let Some(op) = cppcore::op(o) {
        op.force_finish(status as _)
    }
}
/// `op->Finish(status)`.
pub fn op_finish(o: *mut c_void, status: i32) {
    if let Some(op) = cppcore::op(o) {
        op.finish(status as _)
    }
}
/// `new AsyncOp` with one reference (null before the table is bound).
pub fn new_op() -> *mut c_void {
    let o = cppcore::new_plain_op();
    cppcore::ref_add(o);
    o
}
/// A `RoutingOp`'s numeric member, its first recipient (-1 for none) and whether its data type is `inType`.
pub fn route_num(o: *mut c_void, field: i32) -> i64 {
    cppcore::route_op_of(o).map_or(0, |r| r.num(field))
}
pub fn route_first_recipient(o: *mut c_void) -> isize {
    cppcore::route_op_of(o).and_then(|r| r.ids.first().copied()).map_or(-1, |id| id as isize)
}
pub fn route_data_type_is(o: *mut c_void, ty: &[u8]) -> bool {
    cppcore::route_op_of(o).is_some_and(|r| r.data_type == ty)
}
/// `op->RunAsTimer(timeout)`.
pub fn op_run_as_timer(o: *mut c_void, timeout: u32) {
    if let Some(op) = cppcore::op(o) {
        op.run_as_timer(timeout)
    }
}

fn socket_op<'a>(o: *mut c_void) -> Option<&'a EeWonSocketOp> {
    // SAFETY: a socket op's Rust object lives as long as the op, which the caller holds
    unsafe { (cppcore::object_of(o, EeWonCoreObject::SocketOp) as *const EeWonSocketOp).as_ref() }
}
/// `static_cast<SocketOp*>(op)->GetSocket()` (borrowed).
pub fn socketop_socket(o: *mut c_void) -> *mut c_void {
    socket_op(o).map_or(null_mut(), |s| s.socket())
}
/// A socket op's message (`GetMsg`), received bytes or datagram (`GetBytes`) and accepted socket
/// (`GetAcceptedSocket`): borrowed `RefCount*`s, null for none.
pub fn socketop_message(o: *mut c_void) -> *mut c_void {
    socket_op(o).map_or(0, |s| s.message()) as *mut c_void
}
pub fn socketop_received(o: *mut c_void) -> *mut c_void {
    socket_op(o).map_or(0, |s| s.received()) as *mut c_void
}
pub fn socketop_accepted(o: *mut c_void) -> *mut c_void {
    socket_op(o).map_or(0, |s| s.accepted()) as *mut c_void
}
/// `RecvChunkOf(op)->GetBytesRead()`: a progress chunk's receive op's bytes read so far (0 for none).
pub fn chunk_bytes_read(o: *mut c_void) -> u32 {
    cppcore::op(o).and_then(|op| socket_op(op.subject())).map_or(0, |s| s.bytes_read())
}
/// `GetAddr()`: a datagram's sender, a connect's address (a copy).
pub fn socketop_address(o: *mut c_void) -> EeWonIpAddr {
    socket_op(o).map_or_else(EeWonIpAddr::default, |s| s.address())
}
/// A `ByteBuffer`'s bytes (empty for none), borrowed while the caller holds the buffer.
#[allow(clippy::not_unsafe_ptr_arg_deref)] // the C++ object pointers pass through to the table
pub fn buffer_bytes<'a>(b: *mut c_void) -> Option<&'a [u8]> {
    if b.is_null() {
        return None;
    }
    let bb = cppcore::core().and_then(|c| c.bytes_of).map_or(std::ptr::null(), |h| {
        // SAFETY: the table's contract: a live buffer
        unsafe { h(b) }
    });
    // SAFETY: the buffer's bytes live as long as the buffer
    unsafe { bb.as_ref() }.map(EeWonByteBuffer::bytes)
}
/// `new ByteBuffer(bytes)` with one reference (the caller gives it back with [`ref_release`]).
pub fn new_bytes(bytes: &[u8]) -> *mut c_void {
    if !bound() {
        return null_mut();
    }
    // SAFETY: a new buffer the C++ takes
    unsafe { cppcore::bytes_adopt(Box::into_raw(Box::new(EeWonByteBuffer::copy(bytes)))) }
}
/// `new SocketOp(kind, socket, bytes, addr, size)` (no reference yet).
pub fn new_socket_op(
    kind: EeWonCoreSocketOp,
    socket: *mut c_void,
    bytes: *mut c_void,
    addr: Option<&EeWonIpAddr>,
    size: u32,
) -> *mut c_void {
    cppcore::new_socket_op(kind, socket, bytes, addr.map_or(std::ptr::null(), |a| a as *const EeWonIpAddr), size)
}
/// A socket op of a Rust body's class with no socket and its write wait set (the lobby's `new SendFileOp(path)`:
/// `SocketOp(NULL)`, `SetWaitForEvent(1, true)`); no reference yet (null before the table is bound: the body is
/// dropped).
pub fn new_body_socket_op(body: Box<dyn crate::sockops::SocketBody>) -> *mut c_void {
    let o = cppcore::new_socket_op(EeWonCoreSocketOp::Close, null_mut(), null_mut(), std::ptr::null(), 0);
    if let Some(s) = socket_op(o) {
        s.set_body(body);
        s.set_wait_for_event(1, true);
    }
    o
}
/// `socket->QueueOp(op, timeout)`, `socket->QueueClose(timeout)` on a queue socket.
pub fn queue_op(socket: *mut c_void, op: *mut c_void, timeout: i32) {
    if let Some(q) = cppcore::queue(socket) {
        q.queue_op(op, timeout)
    }
}
pub fn queue_close(socket: *mut c_void, timeout: i32) {
    if let Some(q) = cppcore::queue(socket) {
        q.queue_close(timeout)
    }
}
/// `socket->Listen(backlog)`: the status (`WS_AsyncSocket_InvalidSocket` for none).
pub fn socket_listen(socket: *mut c_void, backlog: i32) -> i32 {
    cppcore::socket(socket).map_or(crate::status::WS_ASYNC_SOCKET_INVALID_SOCKET, |s| s.listen(backlog)) as i32
}
/// `socket->IsConnected()` (false for none).
pub fn socket_connected(socket: *mut c_void) -> bool {
    cppcore::socket(socket).is_some_and(|s| s.is_connected())
}
/// `((RoutingOp*)o)->SetNum(field, value)`.
pub fn route_set_num(o: *mut c_void, field: i32, value: i64) {
    let r = cppcore::object_of(o, EeWonCoreObject::RouteOp) as *mut crate::routeop::EeWonRouteOp;
    if !r.is_null() {
        // SAFETY: the op's live Rust op
        unsafe { crate::routeop::ee_won_routeop_set_num(r, field, value) };
    }
}
/// `((RoutingOp*)o)->mConnection.get()`: the connection the op was made on (its Rust op keeps it).
pub fn route_connection(o: *mut c_void) -> *mut c_void {
    let r = cppcore::object_of(o, EeWonCoreObject::RouteOp) as *const crate::routeop::EeWonRouteOp;
    // SAFETY: the op's live Rust op
    unsafe { r.as_ref() }.map_or(null_mut(), |r| r.1 as *mut c_void)
}
/// `((ServerConnection*)conn)->SetAuth(context, type)`.
#[allow(clippy::not_unsafe_ptr_arg_deref)] // the pointers reach only the C++ table, as the host's case passed them
pub fn servconn_set_auth(conn: *mut c_void, context: *mut c_void, auth_type: i32) {
    let c = cppcore::object_of(conn, EeWonCoreObject::ServerConn) as *const crate::servconn::EeWonServerConn;
    if !c.is_null() {
        // SAFETY: the connection's live Rust object
        unsafe { (*c).set_auth(context, auth_type) };
    }
}
/// `((ServerConnection*)conn)->ConnectAsync(*address, timeout)` (`address` the C++ `IPAddr*`).
#[allow(clippy::not_unsafe_ptr_arg_deref)] // the address reaches only the peer authentication op's maker
pub fn servconn_connect_async(conn: *mut c_void, address: *const c_void, timeout: i32) {
    let c = cppcore::object_of(conn, EeWonCoreObject::ServerConn) as *const crate::servconn::EeWonServerConn;
    if !c.is_null() {
        // SAFETY: the connection's live Rust object
        unsafe { (*c).connect_async(address, timeout) };
    }
}
/// A `SmartRoutingConnection*`'s model and its lock (`mModel`, `GetDataLock()`; none for another object).
pub fn smart_route(conn: *mut c_void) -> Option<(*mut crate::smartroute::EeWonSmartRoute, *mut c_void)> {
    let m = cppcore::object_of(conn, EeWonCoreObject::Smart) as *mut crate::smartroute::EeWonSmartRoute;
    let s = cppcore::socket(conn)?;
    (!m.is_null()).then(|| (m, s.mutex().cast()))
}
/// `((UDPManagerSendRecvOp*)o)->GetDestAddr()` (none for another op).
pub fn udp_request_address(o: *mut c_void) -> Option<EeWonIpAddr> {
    let r = cppcore::object_of(o, EeWonCoreObject::UdpSendRecv) as *const crate::udpops::EeWonUdpSendRecvOp;
    // SAFETY: the op's live Rust object
    unsafe { r.as_ref() }.map(|r| r.address())
}
/// `new RoutingOp(conn, type)` (no reference yet; null without the table).
#[allow(clippy::not_unsafe_ptr_arg_deref)] // the pointers reach only the C++ table, as the host's case passed them
pub fn new_route_op(conn: *mut c_void, ty: i32) -> *mut c_void {
    // SAFETY: the table's contract
    cppcore::core().and_then(|c| c.new_route_op).map_or(null_mut(), |h| unsafe { h(conn, ty) })
}
/// `((ServerContext*)context)->NotifyFailed(((RustServerOp*)op)->GetCurAddr())`: the request's current server to
/// the end of the list.
pub fn context_notify_failed(context: *mut c_void, op: *mut c_void) {
    let list = cppcore::object_of(context, EeWonCoreObject::Context) as *const crate::servctx::ServerList;
    let Some(h) = cppcore::host_op_of(op) else { return };
    if list.is_null() {
        return;
    }
    // SAFETY: the op's live Rust op; the new address is freed below; the context's live list
    unsafe {
        let a = crate::hostop::ee_won_hostop_addr(h, crate::reqhost::EE_WON_REQHOST_CUR_ADDR);
        crate::ipobj::ee_won_ctx_ip(list, 1, a);
        crate::ipobj::ee_won_ipaddr_free(a);
    }
}

/// `socket->Kill()`.
pub fn socket_kill(socket: *mut c_void) {
    if let Some(s) = cppcore::socket(socket) {
        s.kill()
    }
}

// ---- the lobby logics' completions and runs (R6 WON lobby and network round 40: logicshell.rs)

/// `op->SetCompletion(completion)` (a reference taken on a new one, the old one's given back).
#[allow(clippy::not_unsafe_ptr_arg_deref)] // the completion reaches only the C++ table, as the host's case passed it
pub fn op_set_completion(o: *mut c_void, completion: *mut c_void) {
    if let Some(op) = cppcore::op(o) {
        // SAFETY: the caller's live completion or null
        unsafe { op.set_completion(completion) }
    }
}
/// `op->RunAsync(timeout)`.
pub fn op_run_async(o: *mut c_void, timeout: u32) {
    if let Some(op) = cppcore::op(o) {
        op.run(1, timeout);
    }
}
/// `RustServerOp::NewPeerAuthServer(context, socket)` (`new PeerAuthServerOp(context, socket)`): the Rust op
/// (peerop.rs), its C++ op, then its auth context and socket set as the constructor set them; no reference yet (null
/// without the C++ op's maker).
#[allow(clippy::not_unsafe_ptr_arg_deref)] // the context and socket reach only the op's members, as the case passed them
pub fn new_peer_auth_server(context: *mut c_void, socket: *mut c_void) -> *mut c_void {
    let op = crate::peerop::ee_won_hostop_peerauth_server();
    let cpp = cppcore::new_host_op(op);
    if !cpp.is_null() {
        // SAFETY: the new C++ op owns `op` (bound natively by its constructor); the caller's live context and socket
        unsafe { crate::hostbase::host_init(op, crate::hostbase::EeWonHostInit::PeerAuthServer, context, socket, 0) };
    }
    cpp
}
/// `new RustServerOp(op)` for a new Rust op, with one reference (null without the C++ op's maker).
fn held_host_op(op: *mut crate::hostop::EeWonHostOp) -> *mut c_void {
    let cpp = cppcore::new_host_op(op);
    cppcore::ref_add(cpp);
    cpp
}
/// `NewDnsTestOp(host)` (dnstest.rs), held.
pub fn new_dns_test(host: &[u8]) -> *mut c_void {
    // SAFETY: the bytes
    held_host_op(unsafe { crate::dnstest::ee_won_dnstest_new(host.as_ptr(), host.len()) })
}
/// `RustServerOp::NewHttpDocument(product, type)` (httpdoc.rs: the library's default file directory), held.
pub fn new_http_document(doc_type: i32, product: &[u8]) -> *mut c_void {
    // SAFETY: the bytes; no directory
    held_host_op(unsafe {
        crate::httpdoc::ee_won_httpdoc_new(doc_type, product.as_ptr(), product.len(), null_mut(), 0)
    })
}
/// `RustServerOp::NewHttpGet(url)` (httpget.rs: the web proxy file read), held.
pub fn new_http_get_url(url: &[u8]) -> *mut c_void {
    // SAFETY: the bytes
    held_host_op(unsafe { crate::httpget::ee_won_httpget_open_url(url.as_ptr(), url.len()) })
}
/// `RustServerOp::NewFirewall(context)` (fwhost.rs), held.
#[allow(clippy::not_unsafe_ptr_arg_deref)] // the context reaches only the op's members, as the case passed it
pub fn new_firewall(context: *mut c_void) -> *mut c_void {
    let op = crate::fwhost::ee_won_hostop_firewall();
    let cpp = held_host_op(op);
    if !cpp.is_null() {
        // SAFETY: the new C++ op owns `op`; the caller's live context
        unsafe { crate::hostbase::host_init(op, crate::hostbase::EeWonHostInit::Firewall, context, null_mut(), 0) };
    }
    cpp
}
/// `RustServerOp::NewRequest(op, (ServerContext*)context)` (reqhost.rs; it takes `op`), held.
#[allow(clippy::not_unsafe_ptr_arg_deref)] // the request op is taken and the context held, as the case passed them
pub fn new_request(op: *mut crate::reqop::EeWonReqOp, context: *mut c_void) -> *mut c_void {
    // SAFETY: the caller's new request op (taken) and live context
    let cpp = unsafe { crate::reqhost::ee_won_hostop_new_request(op, true, context, std::ptr::null(), -1, null_mut()) };
    cppcore::ref_add(cpp);
    cpp
}
/// `new RustServerOp(request, context, auth)`: an authenticated request (`AUTH_TYPE_SESSION`) on the context, held.
#[allow(clippy::not_unsafe_ptr_arg_deref)] // the objects reach only the new op's members, as the case passed them
pub fn new_auth_request(op: *mut crate::reqop::EeWonReqOp, context: *mut c_void, auth: *mut c_void) -> *mut c_void {
    // SAFETY: the caller's new request op (taken), live context and auth context
    let cpp = unsafe { crate::reqhost::ee_won_hostop_new_request(op, true, context, std::ptr::null(), 1, auth) };
    cppcore::ref_add(cpp);
    cpp
}
/// `GetCertOp(auth)` (certhost.rs): a server op with the auth context's server context and the context, held.
#[allow(clippy::not_unsafe_ptr_arg_deref)] // the objects reach only the new op's members, as the case passed them
pub fn new_get_cert(auth: *mut c_void) -> *mut c_void {
    let Some(c) = cppcore::auth_ctx_of(auth) else { return null_mut() };
    // SAFETY: the auth context's live Rust context; a new Rust op, taken; the table is bound (the caller's check)
    let o = unsafe {
        let servers = crate::authobj::ee_won_authctx_server_context_borrowed(c);
        crate::netmade::ee_won_netmade_host_op_init(
            crate::certhost::ee_won_hostop_getcert(),
            crate::hostbase::EeWonHostInit::GetCert,
            servers,
            auth,
            0,
        )
    };
    cppcore::ref_add(o);
    o
}
/// A Rust op's setter by number (`RustServerOp::Set`, `SetNum`, `SetBytes`): a number, bytes or an object (the op
/// takes its own reference).
#[allow(clippy::not_unsafe_ptr_arg_deref)] // the object reaches only the op's member, as the case passed it
pub fn hostop_set(o: *mut c_void, which: i32, num: i64, bytes: &[u8], obj: *mut c_void) {
    if let Some(h) = cppcore::host_op_of(o) {
        let data = if bytes.is_empty() { std::ptr::null() } else { bytes.as_ptr() };
        // SAFETY: the op's live Rust op; the bytes; the caller's object or null
        unsafe { crate::hostop::ee_won_hostop_set(h, which, num, data, bytes.len(), std::ptr::null(), obj) }
    }
}
/// A Rust op's number by number and element (`RustServerOp::GetNum`; 0 for none or another op).
pub fn hostop_num(o: *mut c_void, which: i32, index: i64) -> i64 {
    // SAFETY: the op's live Rust op
    cppcore::host_op_of(o).map_or(0, |h| unsafe { crate::hostop::ee_won_hostop_num(h, which, index) })
}
/// A Rust op's socket (`RustServerOp::GetSocket()`; null for none or another op).
pub fn hostop_socket(o: *mut c_void) -> *mut c_void {
    // SAFETY: the op's live Rust op
    cppcore::host_op_of(o)
        .map_or(0, |h| unsafe { crate::hostbase::ee_won_hostop_base_get(h, crate::hostbase::EE_WON_HOSTBASE_SOCKET) })
        as isize as *mut c_void
}
/// A Rust op's address by number (`RustServerOp::AddrOf`; an invalid address for none or another op).
pub fn hostop_addr(o: *mut c_void, which: i32) -> EeWonIpAddr {
    let Some(h) = cppcore::host_op_of(o) else { return EeWonIpAddr::default() };
    // SAFETY: the op's live Rust op; the new address is taken back
    unsafe { *Box::from_raw(crate::hostop::ee_won_hostop_addr(h, which)) }
}
/// `HttpSessionAddOp(session, op)`: an HTTP get op on its host's connection.
#[allow(clippy::not_unsafe_ptr_arg_deref)] // the op reaches only the session's list, as the case passed it
pub fn http_session_add_op(session: *mut c_void, op: *mut c_void) {
    let s = cppcore::object_of(session, EeWonCoreObject::HttpSession).cast::<crate::httpengine::EeWonHttpSession>();
    // SAFETY: the session's live Rust object; the caller's op
    if let Some(s) = unsafe { s.as_ref() } {
        s.add_op(crate::httpengine::HttpObj(op));
    }
}
/// `HttpSessionKillAll(session)`: every connection's requests killed.
pub fn http_session_kill_all(session: *mut c_void) {
    let s = cppcore::object_of(session, EeWonCoreObject::HttpSession).cast::<crate::httpengine::EeWonHttpSession>();
    // SAFETY: the session's live Rust object
    if let Some(s) = unsafe { s.as_ref() } {
        s.kill_all();
    }
}
/// `((ServerContext*)context)->Clear()`: the list emptied, its one-time shuffle re-enabled.
pub fn context_clear(context: *mut c_void) {
    let list = cppcore::object_of(context, EeWonCoreObject::Context) as *const crate::servctx::ServerList;
    if !list.is_null() {
        // SAFETY: the context's live list
        unsafe { crate::servctx::ee_won_ctx_clear(list) };
    }
}
/// `((ServerContext*)context)->GetNumAddresses()` (0 for none).
pub fn context_len(context: *mut c_void) -> usize {
    let list = cppcore::object_of(context, EeWonCoreObject::Context) as *const crate::servctx::ServerList;
    // SAFETY: the context's live list
    unsafe { list.as_ref() }.map_or(0, |l| l.len())
}
/// `((ServerContext*)context)->AddAddress(IPAddr(host_and_port))`: whether a new valid address was added.
pub fn context_add_host_port(context: *mut c_void, host_and_port: &[u8]) -> bool {
    let list = cppcore::object_of(context, EeWonCoreObject::Context) as *const crate::servctx::ServerList;
    if list.is_null() {
        return false;
    }
    let mut a = EeWonIpAddr::default();
    a.set_host_port(host_and_port);
    // SAFETY: the context's live list; the address, live over the call
    unsafe { crate::ipobj::ee_won_ctx_ip(list, 0, &a) }
}
/// `((ServerContext*)context)->AddAddressesFromDir(((RustServerOp*)op)->GetEntities(which, index), NULL)`.
pub fn context_add_from_op_dir(context: *mut c_void, op: *mut c_void, which: i32, index: i64) -> bool {
    let list = cppcore::object_of(context, EeWonCoreObject::Context) as *const crate::servctx::ServerList;
    // SAFETY: the context's live list
    let Some(list) = (unsafe { list.as_ref() }) else { return false };
    let entities = cppcore::host_op_of(op).map_or(Vec::new(), |h| h.entities(which, index));
    crate::dirlist::add_from_dir(list, &crate::dirlist::EeWonDirList { entities }, &[], 1)
}
/// A new C++ completion running `call` with the finished op (no reference yet; null before the table is bound).
pub fn new_completion(call: impl Fn(*mut c_void) + Send + Sync + 'static) -> *mut c_void {
    cppcore::completion(call)
}
/// `((ServerConnection*)conn)->SetConnectCompletion(completion)`.
#[allow(clippy::not_unsafe_ptr_arg_deref)] // the completion reaches only the connection's member, as the case passed it
pub fn servconn_set_connect_completion(conn: *mut c_void, completion: *mut c_void) {
    let c = cppcore::object_of(conn, EeWonCoreObject::ServerConn) as *const crate::servconn::EeWonServerConn;
    if !c.is_null() {
        // SAFETY: the connection's live Rust object
        unsafe { (*c).set_connect_completion(completion) };
    }
}
/// A `RoutingOp*`'s Rust object (its `mRust`; null for none or another op).
pub fn route_op_rust(o: *mut c_void) -> *mut c_void {
    cppcore::object_of(o, EeWonCoreObject::RouteOp)
}
/// `socket->Close()`.
pub fn socket_close(socket: *mut c_void) {
    if let Some(s) = cppcore::socket(socket) {
        s.close()
    }
}
/// `socket->GetDestAddr()` (the default address for none).
pub fn socket_dest_addr(socket: *mut c_void) -> EeWonIpAddr {
    cppcore::socket(socket).map_or_else(EeWonIpAddr::default, |s| s.dest_addr())
}
/// `socket->Fn2B0D90(port, false)`: bound to the local host; the status.
pub fn socket_bind_local(socket: *mut c_void, port: u16) -> i32 {
    cppcore::bind_local(socket, port)
}
/// `((RoutingConnection*)conn)->SetOpCompletion(type, completion)`.
pub fn routeconn_set_completion(conn: *mut c_void, ty: i32, completion: *mut c_void) {
    let r = cppcore::object_of(conn, EeWonCoreObject::RouteConn) as *const crate::routeconn::EeWonRouteConn;
    // SAFETY: the connection's live Rust object
    if let Some(r) = unsafe { r.as_ref() } {
        r.set_completion(ty, completion)
    }
}
/// `new QueueSocket(kind)` (no reference yet).
pub fn new_queue_socket(kind: i32) -> *mut c_void {
    cppcore::new_socket(kind, false)
}
/// `((SocketOp*)o)->SetFilePath(path)`.
pub fn socketop_set_path(o: *mut c_void, path: &[u8]) {
    if let Some(s) = socket_op(o) {
        s.set_path(path)
    }
}
/// `((SocketOp*)o)->SetProgressCompletion(completion, interval)`.
pub fn socketop_set_progress(o: *mut c_void, completion: *mut c_void, interval: i32) {
    if let Some(s) = socket_op(o) {
        s.set_progress(completion as usize, interval)
    }
}
/// `((QueueSocket*)socket)->SetCloseCompletion(completion)`.
pub fn queue_set_close_completion(socket: *mut c_void, completion: *mut c_void) {
    if let Some(q) = cppcore::queue(socket) {
        q.set_close_completion(completion)
    }
}
/// `((QueueSocket*)socket)->SetRepeatCompletion(completion)`.
pub fn queue_set_repeat_completion(socket: *mut c_void, completion: *mut c_void) {
    if let Some(q) = cppcore::queue(socket) {
        q.set_repeat_completion(completion)
    }
}
/// `((QueueSocket*)socket)->SetRepeatOp(new SocketOp(kind, NULL, NULL, NULL, size))`.
pub fn queue_set_repeat_op(socket: *mut c_void, kind: EeWonCoreSocketOp, size: u32) {
    if let Some(q) = cppcore::queue(socket) {
        q.set_repeat_op(new_socket_op(kind, null_mut(), null_mut(), None, size))
    }
}
/// A LAN socket's own state (`LobbyLanSocket`'s: its client and last message time; none for another object).
pub fn lan_socket<'a>(socket: *mut c_void) -> Option<&'a crate::qsock::EeWonLanSocket> {
    // SAFETY: a socket's Rust object lives as long as the socket, which the caller holds
    unsafe { (cppcore::object_of(socket, EeWonCoreObject::LanSocket) as *const crate::qsock::EeWonLanSocket).as_ref() }
}
/// `((UDPManager*)manager)->SetDefaultCompletion(completion)`.
pub fn udp_set_default_completion(manager: *mut c_void, completion: *mut c_void) {
    let m = cppcore::object_of(manager, EeWonCoreObject::UdpManager) as *const crate::udpmgr::EeWonUdpManager;
    // SAFETY: the manager's live Rust object
    if let Some(m) = unsafe { m.as_ref() } {
        m.set_default_completion(completion as usize)
    }
}
/// `((UDPManagerRecvOp*)o)->GetMsg()` (null for none or another op).
pub fn udp_recv_msg(o: *mut c_void) -> *mut c_void {
    let r = cppcore::object_of(o, EeWonCoreObject::UdpRecv) as *const crate::udpops::EeWonUdpRecvOp;
    // SAFETY: the op's live Rust object
    unsafe { r.as_ref() }.map_or(null_mut(), |r| r.msg().ptr())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A null object: every call a no-op, whether or not a table is bound (the hosts' NULL checks).
    #[test]
    fn null_objects_do_nothing() {
        let p = null_mut();
        assert_eq!(op_status(p), 0);
        assert!(!op_killed(p));
        assert!(op_succeeded(p));
        assert!(socketop_socket(p).is_null());
        assert!(socketop_message(p).is_null());
        assert!(socketop_received(p).is_null());
        assert!(socketop_accepted(p).is_null());
        assert_eq!(socketop_address(p), EeWonIpAddr::default());
        assert!(buffer_bytes(p).is_none());
        queue_op(p, p, -1);
        queue_close(p, 0);
        socket_kill(p);
        op_kill(p, true);
        op_run_as_timer(p, 1);
        ref_add(p);
        ref_release(p);
    }
}
