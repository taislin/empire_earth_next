//! The C++ core every WON object's native calls go through (net round 25). The Rust objects of the queue socket, the
//! UDP manager and its receive and request ops (and, from the socket and op classes' rounds, more) were made with a
//! table of C++ calls per class, each answering on the C++ object: an op's status, kill or completion, a socket's
//! close, the classes' `new`s. Those calls are now Rust's ([`NATIVE_QUEUE`], [`NATIVE_UDP`], [`NATIVE_UDP_OP`]): an
//! op's call is answered on its [`EeWonAsyncOp`], a socket's on its [`EeWonAsyncSocket`], a queue's on its
//! [`EeWonQueueSocket`], and the completions the C++ classes made (`ParamCompletion` over the static callbacks,
//! `QueueOpFastCompletion`, the close timer's) are [`EeWonCompletion`]s. What is left C++'s is one table for the
//! whole library, [`EeWonCoreHooks`] (AsyncOp.cpp): references (`RefCount`'s count and virtual destructor), a C++
//! completion's virtual `Complete`, a C++ object's Rust object, the virtual `Duplicate` of a socket op and the
//! `new`s of the C++ classes (an op, a completion, a socket op, a queue socket, a UDP receive op), the receive op's
//! virtual message check (with the `ReadBuffer` exception), a socket's bind to the local host and a byte buffer's
//! bytes.
//!
//! The table is the same for every object; the first object made with it binds it ([`bind`]) for the adapters,
//! which are plain C functions. The completion bodies hold what the deleted classes' by-value `AsyncOpPtr` and
//! `SmartPtr<RefCount>` parameters held for the call, so the reference counts inside a callback are the original's
//! (`golden_core.txt`).

use std::ffi::c_void;
use std::ptr::null_mut;
use std::sync::atomic::{AtomicPtr, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};

use crate::buffer::ee_won_bytes_copy;
use crate::buffer::{ee_won_bytes_data, ee_won_bytes_length, EeWonByteBuffer};
use crate::ipobj::{ee_won_ipaddr_free, EeWonIpAddr};
use crate::opobj::{EeWonAsyncOp, EeWonCompletion};
use crate::qsock::{EeWonQueueSocket, QueueSocketHost};
use crate::rc::WonObj;
use crate::servconn::{EeWonServerConn, ServerConnHost};
use crate::sockobj::{EeWonAsyncSocket, EeWonAsyncSocketHooks};
use crate::sockop::{EeWonSocketOp, EeWonSocketOpBaseHooks};
use crate::sockops::{ee_won_socketop_address, ee_won_socketop_received};
use crate::sockthread::SocketOpHost;
use crate::status::*;
use crate::thread::{ContainerHost, TimerHost};
use crate::udpmgr::{EeWonUdpManager, UdpHost};
use crate::udpops::{EeWonUdpRecvOp, EeWonUdpSendRecvOp, UdpOpHost};

/// A C++ call on one object.
pub type EeWonCoreFn = Option<unsafe extern "C" fn(object: *mut c_void)>;

/// Which Rust object of a C++ object [`EeWonCoreHooks::object_of`] returns.
#[repr(u32)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum EeWonCoreObject {
    /// an `AsyncOp*`'s [`EeWonAsyncOp`]
    Op = 0,
    /// a `SocketOp*`'s [`EeWonSocketOp`]
    SocketOp = 1,
    /// an `AsyncSocket*`'s [`EeWonAsyncSocket`]
    Socket = 2,
    /// a `QueueSocket*`'s [`EeWonQueueSocket`]
    Queue = 3,
    /// a `UDPManager*`'s [`EeWonUdpManager`]
    UdpManager = 4,
    /// a `UDPManagerRecvOp*`'s [`EeWonUdpRecvOp`]
    UdpRecv = 5,
    /// a `UDPManagerSendRecvOp*`'s [`EeWonUdpSendRecvOp`]
    UdpSendRecv = 6,
    /// a `ServerConnection*`'s [`EeWonServerConn`]
    ServerConn = 7,
    /// a `RoutingOp*`'s [`EeWonRouteOp`](crate::routeop::EeWonRouteOp)
    RouteOp = 8,
    /// a `RoutingConnection*`'s [`EeWonRouteConn`](crate::routeconn::EeWonRouteConn)
    RouteConn = 9,
    /// an `AuthContext*`'s [`EeWonAuthCtx`](crate::authobj::EeWonAuthCtx)
    AuthCtx = 10,
    /// a `RustServerOp*`'s [`EeWonHostOp`](crate::hostop::EeWonHostOp)
    HostOp = 11,
    /// an `HTTPConnection*`'s [`EeWonHttpConn`](crate::httpengine::EeWonHttpConn)
    HttpConn = 12,
    /// an `HTTPConnection*`'s or `HTTPSession*`'s lock (its `CriticalSection`'s platform mutex)
    Lock = 13,
    /// an `HTTPSession*`'s [`EeWonHttpSession`](crate::httpengine::EeWonHttpSession)
    HttpSession = 14,
    /// a `ServerContext*`'s [`ServerList`](crate::servctx::ServerList)
    Context = 15,
    /// a `SmartRoutingConnection*`'s [`EeWonSmartRoute`](crate::smartroute::EeWonSmartRoute)
    Smart = 16,
    /// a `LobbyLanSocket`'s [`EeWonLanSocket`](crate::qsock::EeWonLanSocket) (a Rust-made one's: netmade.rs)
    LanSocket = 17,
}

/// The socket op classes [`EeWonCoreHooks::new_socket_op`] makes.
#[repr(u32)]
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum EeWonCoreSocketOp {
    /// `new CloseOp(socket)`
    Close = 0,
    /// the queue socket's queued close: a socket op without a socket whose `Continue` succeeds, not run at once
    QueueClose = 1,
    /// `new RecvBytesFromOp(size, socket)`
    RecvFrom = 2,
    /// `new SendBytesToOp(bytes, addr, socket)`
    SendTo = 3,
    /// `new RecvMsgOp(socket)`
    RecvMsg = 4,
    /// `new SendMsgOp(bytes, socket)`
    SendMsg = 5,
    /// `new ConnectOp(addr, socket)`
    Connect = 6,
    /// `new SendBytesOp(bytes, socket)`
    SendBytes = 7,
    /// `new RecvBytesOp(size, socket)`
    RecvBytes = 8,
    /// `new RecvCRMsgOp(socket)`
    RecvCrMsg = 9,
    /// `new AcceptOp(socket)`
    Accept = 10,
}

/// The C++ calls of the whole library (AsyncOp.cpp's one table). Every object crosses as its `RefCount*`; a `new`
/// object holds no reference yet.
#[derive(Clone, Copy)]
pub struct EeWonCoreHooks {
    /// `object->AddRef()`, `object->Release()` (any `RefCount*`)
    pub ref_add: EeWonCoreFn,
    pub ref_release: EeWonCoreFn,
    /// `completion->Complete(op)` (the C++ makes the `AsyncOpPtr`)
    pub completion_call: Option<unsafe extern "C" fn(completion: *mut c_void, op: *mut c_void)>,
    /// the object's Rust object of that kind (null for a null object or one not of the kind's class)
    pub object_of: Option<unsafe extern "C" fn(object: *mut c_void, kind: EeWonCoreObject) -> *mut c_void>,
    /// a socket op's virtual `Duplicate()` (a new op, or null)
    pub socketop_duplicate: Option<unsafe extern "C" fn(op: *mut c_void) -> *mut c_void>,
    /// `new AsyncOp`
    pub new_op: Option<unsafe extern "C" fn() -> *mut c_void>,
    /// `new RustCompletion(body)`: its `Complete` runs the body, its deletion frees it
    pub new_completion: Option<unsafe extern "C" fn(body: *mut EeWonCompletion) -> *mut c_void>,
    /// a new socket op of the class (`socket`, `bytes` and `addr` may be null where the class takes none)
    pub new_socket_op: Option<
        unsafe extern "C" fn(
            kind: EeWonCoreSocketOp,
            socket: *mut c_void,
            bytes: *mut c_void,
            addr: *const EeWonIpAddr,
            size: u32,
        ) -> *mut c_void,
    >,
    /// `new QueueSocket(type)`, or `new BlockingSocket(type)` (the ops' own sockets)
    pub new_queue_socket: Option<unsafe extern "C" fn(kind: i32, blocking: bool) -> *mut c_void>,
    /// `new UDPManagerRecvOp` (from `addr`; any sender for null)
    pub new_udp_recv_op: Option<unsafe extern "C" fn(addr: *const EeWonIpAddr) -> *mut c_void>,
    /// a receive op's virtual `CheckMessage` over the datagram (`*threw` for a `ReadBufferException`)
    pub udp_check:
        Option<unsafe extern "C" fn(op: *mut c_void, data: *const u8, length: usize, threw: *mut bool) -> i32>,
    /// `UDPManagerSendRecvOp::StaticCheckResponse`, a reply wait's message check (kept as the C++ function's address)
    pub udp_response_check: *mut c_void,
    /// a socket's `Fn2B0D90(port, reuse)`: bound to the local host
    pub socket_bind_local: Option<unsafe extern "C" fn(socket: *mut c_void, port: u16, reuse: bool) -> i32>,
    /// a `ByteBuffer`'s bytes (its `mBytes`)
    pub bytes_of: Option<unsafe extern "C" fn(buffer: *mut c_void) -> *const EeWonByteBuffer>,
    /// a socket op's virtual `Continue()`
    pub socketop_continue: Option<unsafe extern "C" fn(op: *mut c_void) -> i32>,
    /// a socket op's virtual `Start()`
    pub socketop_start: Option<unsafe extern "C" fn(op: *mut c_void) -> i32>,
    /// `WONAPICore::AddToSocketThread(op)`
    pub socket_thread_add: EeWonCoreFn,
    /// a new `ByteBuffer` adopting Rust's bytes, a reference taken
    pub bytes_adopt: Option<unsafe extern "C" fn(bytes: *mut EeWonByteBuffer) -> *mut c_void>,
    /// `socket->TransformSendMsg(*message)` / `TransformRecvMsg`: `*message` holds a reference, replaced by the
    /// result's
    pub transform: Option<unsafe extern "C" fn(socket: *mut c_void, message: *mut *mut c_void, send: bool) -> i32>,
    /// the socket's virtual `Duplicate()`: a new, unopened socket of its class (no reference yet)
    pub socket_duplicate: Option<unsafe extern "C" fn(socket: *mut c_void) -> *mut c_void>,
    /// the socket's virtual `OpenHook` (0), `CloseHook` (1) or `KillHook` (2)
    pub socket_hook: Option<unsafe extern "C" fn(socket: *mut c_void, which: i32)>,
    /// `new RoutingOp(conn, type)` (a `RoutingDetectFirewallOp` for `RoutingOp_DetectFirewall`)
    pub new_route_op: Option<unsafe extern "C" fn(conn: *mut c_void, ty: i32) -> *mut c_void>,
    /// a routing connection's virtual `RoutingOpCompleteHook(op)` (`which` 0: null returned) or
    /// `GetUnsolicitedDerivedOp(type)` (1: the new op with one reference for the caller, or null)
    pub route_virtual:
        Option<unsafe extern "C" fn(conn: *mut c_void, which: i32, op: *mut c_void, message_type: u8) -> *mut c_void>,
    /// `new HTTPConnection(NULL)`
    pub new_http_conn: Option<unsafe extern "C" fn() -> *mut c_void>,
}

/// `new RustServerOp(op)`: the C++ op of a Rust op on the op base (it takes `op`; no reference yet). ServerOp.cpp
/// sets it at start-up ([`ee_won_core_set_new_host_op`]): a program without the class has none.
pub type EeWonNewHostOp = Option<unsafe fn(op: *mut crate::hostop::EeWonHostOp) -> *mut c_void>;
static NEW_HOST_OP: Mutex<EeWonNewHostOp> = Mutex::new(None);

/// Sets the maker of a Rust op's C++ op.
pub fn ee_won_core_set_new_host_op(maker: EeWonNewHostOp) {
    *NEW_HOST_OP.lock().unwrap_or_else(|e| e.into_inner()) = maker;
}

/// A new C++ op for the Rust op, which it takes (null without a maker: the Rust op is freed).
pub(crate) fn new_host_op(op: *mut crate::hostop::EeWonHostOp) -> *mut c_void {
    let maker = *NEW_HOST_OP.lock().unwrap_or_else(|e| e.into_inner());
    match maker {
        // SAFETY: the maker's contract: it takes the op
        Some(h) => unsafe { h(op) },
        None => {
            // SAFETY: the op's box, not taken
            unsafe { crate::hostop::ee_won_hostop_free(op) };
            null_mut()
        }
    }
}

// SAFETY: a static table of functions and one function address
unsafe impl Sync for EeWonCoreHooks {}
// SAFETY: as Sync
unsafe impl Send for EeWonCoreHooks {}

static CORE: AtomicPtr<EeWonCoreHooks> = AtomicPtr::new(null_mut());

/// Binds the library's table (the same one every time; a null leaves the binding as it is).
pub fn bind(core: *const EeWonCoreHooks) {
    if !core.is_null() {
        CORE.store(core.cast_mut(), Ordering::Release);
    }
}

pub fn core() -> Option<&'static EeWonCoreHooks> {
    // SAFETY: a bound table lives for the program
    unsafe { CORE.load(Ordering::Acquire).as_ref() }
}

/// The bound core table pointer (null if unbound).
pub fn bound_core() -> *const EeWonCoreHooks {
    CORE.load(Ordering::Acquire)
}

/// The Rust object of a C++ object (null for none).
#[allow(clippy::not_unsafe_ptr_arg_deref)]
pub fn object_of(object: *mut c_void, kind: EeWonCoreObject) -> *mut c_void {
    if object.is_null() {
        return null_mut();
    }
    // a Rust-made RefCount (no vtable: an HTTP reference, rustref.rs) entered its objects there, in the drivers too
    // SAFETY: once the C++ free is bound, `object` is a live RefCount (its first word the vtable pointer)
    if crate::rc::bound() && unsafe { *(object as *const usize) } == 0 {
        return crate::objreg::object_of(object, kind);
    }
    match core().and_then(|c| c.object_of) {
        // SAFETY: the table's contract: a live C++ object of the kind (the drivers' C++ look-up)
        Some(h) => unsafe { h(object, kind) },
        // the game's: the Rust objects entered under their C++ objects (objreg.rs), no RTTI
        None if crate::rc::bound() => crate::objreg::object_of(object, kind),
        None => null_mut(),
    }
}

/// The Rust op of a C++ `RoutingOp` (its `RefCount*`; none for NULL or another class), for the lobby's readers
/// (ee_won_lobby modelobj.rs): borrowed while the caller holds the C++ op.
pub fn route_op_of<'a>(o: *mut c_void) -> Option<&'a crate::routeop::RouteOp> {
    // SAFETY: a Rust op lives as long as its C++ op, which the caller holds
    unsafe { (object_of(o, EeWonCoreObject::RouteOp) as *const crate::routeop::EeWonRouteOp).as_ref() }.map(|r| &r.0)
}

/// The Rust op of a C++ `RustServerOp` (its `RefCount*`; none for NULL or another class), as above.
pub fn host_op_of<'a>(o: *mut c_void) -> Option<&'a crate::hostop::EeWonHostOp> {
    // SAFETY: as above
    unsafe { (object_of(o, EeWonCoreObject::HostOp) as *const crate::hostop::EeWonHostOp).as_ref() }
}

/// The Rust context of a C++ `AuthContext` (its `RefCount*`; none for NULL or another class).
pub fn auth_ctx_of(o: *mut c_void) -> Option<*const crate::authobj::EeWonAuthCtx> {
    let c = object_of(o, EeWonCoreObject::AuthCtx) as *const crate::authobj::EeWonAuthCtx;
    (!c.is_null()).then_some(c)
}

/// A C++ op's start time (`AsyncOp::GetStartTime()`; none for NULL or another class).
pub fn op_start_time(o: *mut c_void) -> Option<u32> {
    op(o).map(EeWonAsyncOp::start_time)
}

pub(crate) fn op<'a>(o: *mut c_void) -> Option<&'a EeWonAsyncOp> {
    // SAFETY: an op's Rust object lives as long as the op, which the caller holds
    unsafe { (object_of(o, EeWonCoreObject::Op) as *const EeWonAsyncOp).as_ref() }
}
pub(crate) fn socket<'a>(s: *mut c_void) -> Option<&'a EeWonAsyncSocket> {
    // SAFETY: as `op`
    unsafe { (object_of(s, EeWonCoreObject::Socket) as *const EeWonAsyncSocket).as_ref() }
}
pub(crate) fn queue<'a>(s: *mut c_void) -> Option<&'a EeWonQueueSocket> {
    // SAFETY: as `op`
    unsafe { (object_of(s, EeWonCoreObject::Queue) as *const EeWonQueueSocket).as_ref() }
}
fn socket_op(o: *mut c_void) -> *const EeWonSocketOp {
    object_of(o, EeWonCoreObject::SocketOp) as *const EeWonSocketOp
}

pub(crate) fn ref_add(o: *mut c_void) {
    if !o.is_null() {
        if let Some(h) = core().and_then(|c| c.ref_add) {
            // SAFETY: the table's contract: a live object
            unsafe { h(o) };
        } else if crate::rc::bound() {
            // before the table is bound: the RefCount's own count (R6 WON lobby and network round 44)
            // SAFETY: a live C++ RefCount (the C++ free is registered)
            unsafe { crate::rc::add(o) };
        }
    }
}
pub(crate) fn ref_release(o: *mut c_void) {
    if !o.is_null() {
        if let Some(h) = core().and_then(|c| c.ref_release) {
            // SAFETY: the table's contract: a reference the caller held
            unsafe { h(o) };
        } else if crate::rc::bound() {
            // SAFETY: as ref_add's
            unsafe { crate::rc::release(o) };
        }
    }
}

/// A reference held for a scope (a by-value `SmartPtr`); none for null.
pub(crate) struct Hold(WonObj);
pub(crate) fn hold(o: *mut c_void) -> Hold {
    ref_add(o);
    Hold(WonObj::of(o))
}
impl Hold {
    pub(crate) fn get(&self) -> *mut c_void {
        self.0.ptr()
    }
}
impl Drop for Hold {
    fn drop(&mut self) {
        ref_release(self.0.ptr());
    }
}

/// A C++ completion running `call` (null without a table).
pub(crate) fn completion(call: impl Fn(*mut c_void) + Send + Sync + 'static) -> *mut c_void {
    EeWonCompletion::make_with(core().and_then(|c| c.new_completion), call)
}

pub(crate) fn new_socket_op(
    kind: EeWonCoreSocketOp,
    socket: *mut c_void,
    bytes: *mut c_void,
    addr: *const EeWonIpAddr,
    size: u32,
) -> *mut c_void {
    // SAFETY: the table's contract
    core().and_then(|c| c.new_socket_op).map_or(null_mut(), |h| unsafe { h(kind, socket, bytes, addr, size) })
}
fn new_queue_socket() -> *mut c_void {
    new_socket(1, false)
}
/// `new QueueSocket(kind)` or `new BlockingSocket(kind)` (no reference yet)
pub(crate) fn new_socket(kind: i32, blocking: bool) -> *mut c_void {
    // SAFETY: the table's contract
    core().and_then(|c| c.new_queue_socket).map_or(null_mut(), |h| unsafe { h(kind, blocking) })
}
/// `new AsyncOp` (no reference yet)
pub(crate) fn new_plain_op() -> *mut c_void {
    // SAFETY: the table's contract
    core().and_then(|c| c.new_op).map_or(null_mut(), |h| unsafe { h() })
}
/// A new `ByteBuffer` adopting the bytes, with one reference.
///
/// # Safety
/// `b` is a new buffer the C++ takes.
pub(crate) unsafe fn bytes_adopt(b: *mut EeWonByteBuffer) -> *mut c_void {
    // SAFETY: the caller's contract
    unsafe { n_bytes_adopt(b) }
}
fn new_udp_recv_op(addr: *const EeWonIpAddr) -> *mut c_void {
    // SAFETY: the table's contract
    core().and_then(|c| c.new_udp_recv_op).map_or(null_mut(), |h| unsafe { h(addr) })
}
pub(crate) fn bind_local(s: *mut c_void, port: u16) -> i32 {
    // SAFETY: the table's contract
    core().and_then(|c| c.socket_bind_local).map_or(WS_NONE as i32, |h| unsafe { h(s, port, false) })
}

// ---- an op's, a completion's and a socket's calls

/// `op->Kill(true)` for the op table (AsyncOp.cpp's HookOpKill until R6 WON lobby and network round 44).
pub fn ee_won_cpp_op_kill(o: *mut c_void) {
    crate::cppnet::op_kill(o, true)
}

/// `WONAPICore::AddToSocketThread(op)` for the core table (AsyncOp.cpp's CoreAddToSocketThread until R6 WON lobby
/// and network round 44).
///
/// # Safety
/// `o` is a live C++ socket op.
pub unsafe extern "C" fn ee_won_cpp_socket_thread_add(o: *mut c_void) {
    crate::apicore::ee_won_api_socket_op(o, true)
}

pub(crate) fn n_ref_add(o: *mut c_void) {
    ref_add(o)
}
pub(crate) fn n_ref_release(o: *mut c_void) {
    ref_release(o)
}
pub(crate) unsafe fn n_completion_call(c: *mut c_void, o: *mut c_void) {
    // SAFETY: the caller's live completion and op
    if unsafe { crate::opobj::run_rust_completion(c, o) } {
        return;
    }
    if let Some(h) = core().and_then(|c| c.completion_call) {
        // SAFETY: the table's contract: a live completion and op
        unsafe { h(c, o) };
    }
}
pub(crate) fn n_op_status(o: *mut c_void) -> i32 {
    op(o).map_or(WS_NONE, EeWonAsyncOp::status) as i32
}
pub(crate) fn n_op_killed(o: *mut c_void) -> bool {
    op(o).is_some_and(EeWonAsyncOp::killed)
}
pub(crate) fn n_op_mode(o: *mut c_void) -> i32 {
    op(o).map_or(0, EeWonAsyncOp::run_mode)
}
pub(crate) fn n_op_completion(o: *mut c_void) -> *mut c_void {
    op(o).map_or(null_mut(), EeWonAsyncOp::completion)
}
pub(crate) unsafe fn n_op_set_completion(o: *mut c_void, c: *mut c_void) {
    if let Some(x) = op(o) {
        // SAFETY: a live completion or null; the op takes its own reference
        unsafe { x.set_completion(c) };
    }
}
/// `RunAsync(t)`: `Run(OP_MODE_ASYNC, t)` with the `long` taken as the unsigned timeout
pub(crate) fn n_op_run_async(o: *mut c_void, t: i32) {
    if let Some(x) = op(o) {
        x.run(1, t as u32);
    }
}
pub(crate) fn n_op_kill(o: *mut c_void) {
    if let Some(x) = op(o) {
        x.kill(true);
    }
}
pub(crate) fn n_op_finish(o: *mut c_void, s: i32) {
    if let Some(x) = op(o) {
        x.finish(s as Status);
    }
}
pub(crate) fn n_op_force_finish(o: *mut c_void, s: i32) {
    if let Some(x) = op(o) {
        x.force_finish(s as Status);
    }
}
// ---- the queue socket's completions and objects

/// `QueueOpFastCompletion`s alive: (the C++ completion, its original completion)
static FAST: Mutex<Vec<(usize, usize)>> = Mutex::new(Vec::new());

struct FastEntry {
    key: AtomicUsize,
    _original: Hold,
}
impl Drop for FastEntry {
    fn drop(&mut self) {
        let key = self.key.load(Ordering::Relaxed);
        if let Ok(mut f) = FAST.lock() {
            f.retain(|e| e.0 != key);
        }
    }
}

/// `StaticOpCallback` (`fast`: through the fast completion) or `StaticCloseTimerCallback`, holding the socket
fn queue_completion(s: *mut c_void, timer: bool, original: *mut c_void) -> *mut c_void {
    let socket = Arc::new(hold(s));
    let call = {
        let socket = socket.clone();
        move |o: *mut c_void| {
            // the callback's by-value parameters
            let _param = hold(socket.get());
            let _op = hold(o);
            if let Some(q) = queue(socket.get()) {
                if timer {
                    q.close_timer_callback(o);
                } else {
                    q.op_callback(o);
                }
            }
        }
    };
    if original.is_null() {
        return completion(call);
    }
    let entry = Arc::new(FastEntry { key: AtomicUsize::new(0), _original: hold(original) });
    let kept = entry.clone();
    let c = completion(move |o| {
        let _entry = &kept;
        call(o)
    });
    entry.key.store(c as usize, Ordering::Relaxed);
    if let Ok(mut f) = FAST.lock() {
        f.push((c as usize, original as usize));
    }
    c
}

pub struct NativeQueueHost;

impl QueueSocketHost for NativeQueueHost {
    fn completion_add_ref(&self, c: WonObj) {
        ref_add(c.ptr());
    }
    fn completion_release(&self, c: WonObj) {
        ref_release(c.ptr());
    }
    fn completion_call(&self, c: WonObj, o: WonObj) {
        // SAFETY: the live completion and op
        unsafe { n_completion_call(c.ptr(), o.ptr()) };
    }
    fn op_add_ref(&self, o: WonObj) {
        ref_add(o.ptr());
    }
    fn op_release(&self, o: WonObj) {
        ref_release(o.ptr());
    }
    fn op_status(&self, o: WonObj) -> Status {
        op(o.ptr()).map_or(WS_NONE, EeWonAsyncOp::status)
    }
    fn op_killed(&self, o: WonObj) -> bool {
        op(o.ptr()).is_some_and(EeWonAsyncOp::killed)
    }
    fn op_timeout(&self, o: WonObj) -> u32 {
        op(o.ptr()).map_or(0, EeWonAsyncOp::timeout)
    }
    fn op_completion(&self, o: WonObj) -> WonObj {
        op(o.ptr()).map_or(WonObj::NULL, |x| WonObj::of(x.completion()))
    }
    fn op_set_completion(&self, o: WonObj, c: WonObj) {
        if let Some(x) = op(o.ptr()) {
            // SAFETY: a live completion or null; the op takes its own reference
            unsafe { x.set_completion(c.ptr()) };
        }
    }
    fn op_set_timeout(&self, o: WonObj, t: u32) {
        if let Some(x) = op(o.ptr()) {
            x.set_timeout(t);
        }
    }
    fn op_run_async(&self, o: WonObj, t: i32) {
        if let Some(x) = op(o.ptr()) {
            x.run(1, t as u32);
        }
    }
    fn op_kill(&self, o: WonObj) {
        if let Some(x) = op(o.ptr()) {
            x.kill(true);
        }
    }
    fn op_force_finish(&self, o: WonObj, s: Status) {
        if let Some(x) = op(o.ptr()) {
            x.force_finish(s);
        }
    }
    fn op_set_socket(&self, o: WonObj, s: WonObj) {
        let so = socket_op(o.ptr());
        if !so.is_null() {
            // SAFETY: the op's live Rust object; the socket is live or null
            unsafe { (*so).set_socket(s.ptr()) };
        }
    }
    fn op_duplicate(&self, o: WonObj) -> WonObj {
        // SAFETY: the table's contract
        WonObj::of(core().and_then(|c| c.socketop_duplicate).map_or(null_mut(), |h| unsafe { h(o.ptr()) }))
    }
    fn fast_original(&self, c: WonObj) -> WonObj {
        let addr = FAST.lock().ok().and_then(|f| f.iter().find(|e| e.0 == c.addr()).map(|e| e.1)).unwrap_or(0);
        WonObj::from_addr(addr)
    }
    fn new_op_completion(&self, s: WonObj) -> WonObj {
        WonObj::of(queue_completion(s.ptr(), false, null_mut()))
    }
    fn new_fast_completion(&self, s: WonObj, original: WonObj) -> WonObj {
        if original.is_null() {
            // a fast completion without an original (no completion and no default): found, with none to call
            let c = queue_completion(s.ptr(), false, null_mut());
            if let Ok(mut f) = FAST.lock() {
                f.push((c as usize, 0));
            }
            return WonObj::of(c);
        }
        WonObj::of(queue_completion(s.ptr(), false, original.ptr()))
    }
    fn new_close_timer(&self, s: WonObj) -> WonObj {
        // SAFETY: the table's contract
        let t = core().and_then(|c| c.new_op).map_or(null_mut(), |h| unsafe { h() });
        let c = queue_completion(s.ptr(), true, null_mut());
        // SAFETY: the new op and completion (the op takes its reference)
        unsafe { n_op_set_completion(t, c) };
        WonObj::of(t)
    }
    fn new_queue_close_op(&self, _s: WonObj) -> WonObj {
        WonObj::of(new_socket_op(EeWonCoreSocketOp::QueueClose, null_mut(), null_mut(), std::ptr::null(), 0))
    }
    fn new_close_op(&self, s: WonObj) -> WonObj {
        WonObj::of(new_socket_op(EeWonCoreSocketOp::Close, s.ptr(), null_mut(), std::ptr::null(), 0))
    }
    fn socket_close(&self, s: WonObj) {
        if let Some(x) = socket(s.ptr()) {
            x.close();
        }
    }
    fn socket_valid(&self, s: WonObj) -> bool {
        socket(s.ptr()).is_some_and(EeWonAsyncSocket::is_valid)
    }
    fn socket_datagram(&self, s: WonObj) -> bool {
        socket(s.ptr()).is_some_and(|x| x.kind() == 1)
    }
}

/// The queue socket's calls, answered in Rust.
pub static NATIVE_QUEUE: NativeQueueHost = NativeQueueHost;

// ---- the UDP manager and its ops

/// A received datagram's bytes (a reference held, as `ByteBufferPtr aBuffer = inOp->GetBytes()`) and sender (an owned
/// value), from a `RecvBytesFromOp`.
struct Datagram {
    bytes: Hold,
    from: *mut EeWonIpAddr,
}
impl Datagram {
    fn of(o: *mut c_void) -> Datagram {
        let so = socket_op(o);
        if so.is_null() {
            return Datagram { bytes: Hold(WonObj::NULL), from: null_mut() };
        }
        // SAFETY: the op's live Rust object
        let bytes = hold(unsafe { ee_won_socketop_received(so) });
        // SAFETY: as above; the value is ours
        let from = unsafe { ee_won_socketop_address(so) };
        Datagram { bytes, from }
    }
    /// the bytes' data and length (null and 0 without a buffer)
    fn data(&self) -> (*const u8, usize) {
        let b = self.bytes.get();
        let bb = core().and_then(|c| c.bytes_of).map_or(std::ptr::null(), |h| {
            if b.is_null() {
                std::ptr::null()
            } else {
                // SAFETY: the table's contract: a live buffer
                unsafe { h(b) }
            }
        });
        if bb.is_null() {
            return (std::ptr::null(), 0);
        }
        // SAFETY: the buffer's live bytes
        unsafe { (ee_won_bytes_data(bb), ee_won_bytes_length(bb) as usize) }
    }
}
impl Drop for Datagram {
    fn drop(&mut self) {
        if !self.from.is_null() {
            // SAFETY: our value
            unsafe { ee_won_ipaddr_free(self.from) };
        }
    }
}

fn succeeded(o: *mut c_void) -> bool {
    op(o).is_some_and(|x| x.status() == WS_SUCCESS && !x.killed())
}

/// `UDPManager::StaticRecvCallback` (the manager's repeat receive): a successful datagram to the manager
fn manager_completion(m: *mut c_void) -> *mut c_void {
    let manager = hold(m);
    completion(move |o| {
        let _param = hold(manager.get());
        let _op = hold(o);
        if !succeeded(o) {
            return;
        }
        let d = Datagram::of(o);
        let (data, length) = d.data();
        let mo = object_of(manager.get(), EeWonCoreObject::UdpManager) as *const EeWonUdpManager;
        if !mo.is_null() {
            // SAFETY: the manager's live Rust object; the datagram's bytes and sender live for the call
            let slice = unsafe { crate::ffi::bytes(data, length) };
            unsafe { (*mo).recv(d.bytes.get() as usize, slice, &*d.from) };
        }
    })
}
/// `UDPManagerRecvOp::StaticRecvCallback` (a receive op's own receive): a successful datagram to the op
fn recv_op_completion(r: *mut c_void) -> *mut c_void {
    let recv = hold(r);
    completion(move |o| {
        let _param = hold(recv.get());
        let _op = hold(o);
        if !succeeded(o) {
            return;
        }
        let d = Datagram::of(o);
        let (data, length) = d.data();
        let ro = object_of(recv.get(), EeWonCoreObject::UdpRecv) as *const EeWonUdpRecvOp;
        if !ro.is_null() {
            // SAFETY: the op's live Rust object; the datagram lives for the call
            let slice = unsafe { crate::ffi::bytes(data, length) };
            unsafe { (*ro).recv(slice, &*d.from) };
        }
    })
}
/// `UDPManagerSendRecvOp::StaticRecvCallback` (a request's reply wait): the wait's end to the request
fn wait_completion(r: *mut c_void) -> *mut c_void {
    let request = hold(r);
    completion(move |o| {
        let _param = hold(request.get());
        let _op = hold(o);
        let so = object_of(request.get(), EeWonCoreObject::UdpSendRecv) as *const EeWonUdpSendRecvOp;
        if !so.is_null() {
            // SAFETY: the request's live Rust object
            unsafe { (*so).recv_done(WonObj::of(o)) };
        }
    })
}

fn udp_recv(o: *mut c_void) -> *const EeWonUdpRecvOp {
    object_of(o, EeWonCoreObject::UdpRecv) as *const EeWonUdpRecvOp
}

pub struct NativeUdpHost;

impl UdpHost for NativeUdpHost {
    fn ref_add(&self, o: WonObj) {
        ref_add(o.ptr());
    }
    fn ref_release(&self, o: WonObj) {
        ref_release(o.ptr());
    }
    fn op_status(&self, o: WonObj) -> Status {
        op(o.ptr()).map_or(WS_NONE, EeWonAsyncOp::status)
    }
    fn op_completion(&self, o: WonObj) -> WonObj {
        op(o.ptr()).map_or(WonObj::NULL, |x| WonObj::of(x.completion()))
    }
    fn op_set_completion(&self, o: WonObj, c: WonObj) {
        if let Some(x) = op(o.ptr()) {
            // SAFETY: a live completion or null; the op takes its own reference
            unsafe { x.set_completion(c.ptr()) };
        }
    }
    fn op_run_async(&self, o: WonObj, t: i32) {
        if let Some(x) = op(o.ptr()) {
            x.run(1, t as u32);
        }
    }
    fn op_kill(&self, o: WonObj) {
        if let Some(x) = op(o.ptr()) {
            x.kill(true);
        }
    }
    fn op_finish(&self, o: WonObj, s: Status) {
        if let Some(x) = op(o.ptr()) {
            x.finish(s);
        }
    }
    fn op_force_finish(&self, o: WonObj, s: Status) {
        if let Some(x) = op(o.ptr()) {
            x.force_finish(s);
        }
    }
    fn op_time_left(&self, o: WonObj) -> u32 {
        op(o.ptr()).map_or(0, EeWonAsyncOp::time_left)
    }
    fn recv_address(&self, o: WonObj) -> EeWonIpAddr {
        let r = udp_recv(o.ptr());
        if r.is_null() {
            EeWonIpAddr::default()
        } else {
            // SAFETY: the op's live Rust object
            unsafe { (*r).address() }
        }
    }
    fn recv_set_address(&self, o: WonObj, a: &EeWonIpAddr) {
        let r = udp_recv(o.ptr());
        if !r.is_null() {
            // SAFETY: the op's live Rust object; the value is copied
            unsafe { (*r).set_address(a) };
        }
    }
    fn recv_set_msg(&self, o: WonObj, b: WonObj) {
        let r = udp_recv(o.ptr());
        if !r.is_null() {
            // SAFETY: the op's live Rust object; the buffer live or null
            unsafe { (*r).set_msg(b) };
        }
    }
    fn recv_check(&self, o: WonObj, data: &[u8]) -> Option<Status> {
        let r = udp_recv(o.ptr());
        // SAFETY: the wait's live Rust object; its request lives while the wait is checked
        let request = if r.is_null() { 0 } else { unsafe { (*r).request() } } as *const EeWonUdpSendRecvOp;
        if !request.is_null() {
            // SAFETY: as above
            let (status, threw) = unsafe { (*request).check_body(data) };
            return (!threw).then_some(status);
        }
        let mut threw = false;
        // SAFETY: the table's contract
        let status = core()
            .and_then(|c| c.udp_check)
            .map_or(0, |h| unsafe { h(o.ptr(), data.as_ptr(), data.len(), &mut threw) });
        (!threw).then_some(status as Status)
    }
    fn new_recv_op(&self, a: Option<&EeWonIpAddr>) -> WonObj {
        let o = new_udp_recv_op(a.map_or(std::ptr::null(), |x| x as *const EeWonIpAddr));
        ref_add(o);
        WonObj::of(o)
    }
    fn socket_new(&self) -> WonObj {
        let s = new_queue_socket();
        ref_add(s);
        WonObj::of(s)
    }
    fn socket_kill(&self, s: WonObj) {
        if let Some(x) = socket(s.ptr()) {
            x.kill();
        }
    }
    fn socket_set_broadcast(&self, s: WonObj, on: bool) {
        if let Some(x) = socket(s.ptr()) {
            x.set_broadcast(on);
        }
    }
    fn socket_bind(&self, s: WonObj, port: i32) -> Status {
        bind_local(s.ptr(), port as u16) as Status
    }
    fn socket_repeat(&self, s: WonObj, m: WonObj, size: i32) {
        let Some(q) = queue(s.ptr()) else { return };
        q.set_repeat_completion(manager_completion(m.ptr()));
        q.set_repeat_op(new_socket_op(
            EeWonCoreSocketOp::RecvFrom,
            null_mut(),
            null_mut(),
            std::ptr::null(),
            u32::from(size as u16),
        ));
    }
    fn socket_send(&self, s: WonObj, b: WonObj, a: &EeWonIpAddr) {
        let Some(q) = queue(s.ptr()) else { return };
        q.queue_op(new_socket_op(EeWonCoreSocketOp::SendTo, null_mut(), b.ptr(), a, 0), -1);
    }
}

/// The UDP manager's calls, answered in Rust.
pub static NATIVE_UDP: NativeUdpHost = NativeUdpHost;

pub struct NativeUdpOpHost;

impl UdpOpHost for NativeUdpOpHost {
    fn ref_add(&self, o: WonObj) {
        ref_add(o.ptr());
    }
    fn ref_release(&self, o: WonObj) {
        ref_release(o.ptr());
    }
    fn op_mode(&self, o: WonObj) -> i32 {
        op(o.ptr()).map_or(0, EeWonAsyncOp::run_mode)
    }
    fn op_timeout(&self, o: WonObj) -> i32 {
        op(o.ptr()).map_or(0, EeWonAsyncOp::timeout) as i32
    }
    fn op_status(&self, o: WonObj) -> Status {
        op(o.ptr()).map_or(WS_NONE, EeWonAsyncOp::status)
    }
    fn op_finish(&self, o: WonObj, s: Status) {
        if let Some(x) = op(o.ptr()) {
            x.finish(s);
        }
    }
    fn op_run_async(&self, o: WonObj, t: i32) {
        if let Some(x) = op(o.ptr()) {
            x.run(1, t as u32);
        }
    }
    fn op_kill(&self, o: WonObj) {
        if let Some(x) = op(o.ptr()) {
            x.kill(true);
        }
    }
    fn recv_check(&self, o: WonObj, data: &[u8]) -> Option<Status> {
        NATIVE_UDP.recv_check(o, data)
    }
    fn socket_new_bound(&self) -> WonObj {
        let s = new_queue_socket();
        ref_add(s);
        bind_local(s, 0);
        WonObj::of(s)
    }
    fn socket_kill(&self, s: WonObj) {
        if let Some(x) = socket(s.ptr()) {
            x.kill();
        }
    }
    fn socket_queue_recv(&self, s: WonObj, r: WonObj) {
        let recv = hold(new_socket_op(EeWonCoreSocketOp::RecvFrom, null_mut(), null_mut(), std::ptr::null(), 1024));
        // SAFETY: the new op and completion
        unsafe { n_op_set_completion(recv.get(), recv_op_completion(r.ptr())) };
        if let Some(q) = queue(s.ptr()) {
            q.queue_op(recv.get(), -1);
        }
    }
    fn socket_send(&self, s: WonObj, b: WonObj, a: &EeWonIpAddr) {
        NATIVE_UDP.socket_send(s, b, a);
    }
    fn manager_queue(&self, m: WonObj, o: WonObj, t: u32) {
        let mo = object_of(m.ptr(), EeWonCoreObject::UdpManager) as *const EeWonUdpManager;
        if !mo.is_null() {
            // SAFETY: the manager's live Rust object
            unsafe { (*mo).queue_op(o.addr(), t) };
        }
    }
    fn manager_send(&self, m: WonObj, b: WonObj, a: &EeWonIpAddr) {
        let mo = object_of(m.ptr(), EeWonCoreObject::UdpManager) as *const EeWonUdpManager;
        if !mo.is_null() {
            // SAFETY: the manager's live Rust object; the value is copied
            unsafe { (*mo).send(b.addr(), a) };
        }
    }
    fn new_wait(&self, r: WonObj, a: &EeWonIpAddr) -> WonObj {
        let r = r.ptr();
        let w = new_udp_recv_op(a);
        ref_add(w);
        // SAFETY: the new op and completion
        unsafe { n_op_set_completion(w, wait_completion(r)) };
        let wo = udp_recv(w);
        if !wo.is_null() {
            let check = core().map_or(null_mut(), |c| c.udp_response_check);
            // SAFETY: the new op's Rust object
            unsafe { (*wo).set_verifier(check as usize, r as usize) };
            // a request with a Rust body: its reply check is called here, not through the C++ virtuals
            let so = object_of(r, EeWonCoreObject::UdpSendRecv) as *const EeWonUdpSendRecvOp;
            // SAFETY: the request's live Rust object; the new op's
            if !so.is_null() && unsafe { (*so).has_body() } {
                unsafe { (*wo).set_request(so as usize) };
            }
        }
        WonObj::of(w)
    }
    fn recv_object(&self, o: WonObj) -> *const EeWonUdpRecvOp {
        udp_recv(o.ptr())
    }
}

/// The UDP receive and request ops' calls, answered in Rust.
pub static NATIVE_UDP_OP: NativeUdpOpHost = NativeUdpOpHost;

// ---- the timer thread, the op container and the socket thread

struct NativeTimerHost;

impl TimerHost for NativeTimerHost {
    fn due(&self, o: WonObj) {
        if let Some(x) = op(o.ptr()) {
            x.finish(WS_TIMED_OUT);
        }
        ref_release(o.ptr());
    }
    fn purged(&self, o: WonObj) {
        if let Some(x) = op(o.ptr()) {
            x.kill(true);
        }
        ref_release(o.ptr());
    }
}

/// The timer thread's calls, answered in Rust: a due op times out, a purged one is killed, then the timer's reference
/// goes.
pub fn native_timer() -> Box<dyn TimerHost> {
    Box::new(NativeTimerHost)
}

struct NativeContainerHost;

impl ContainerHost for NativeContainerHost {
    fn add_ref(&self, o: WonObj) {
        ref_add(o.ptr());
    }
    fn release(&self, o: WonObj) {
        ref_release(o.ptr());
    }
    fn is_pending(&self, o: WonObj) -> bool {
        op(o.ptr()).is_some_and(|x| x.status() == WS_PENDING)
    }
    fn completion_pending(&self, o: WonObj) -> bool {
        op(o.ptr()).is_some_and(EeWonAsyncOp::completion_pending)
    }
    fn start_run_async(&self, o: WonObj) {
        if let Some(x) = op(o.ptr()) {
            x.start_run_async();
        }
    }
    fn complete(&self, o: WonObj) {
        if let Some(x) = op(o.ptr()) {
            x.complete();
        }
    }
    fn kill(&self, o: WonObj) {
        if let Some(x) = op(o.ptr()) {
            x.kill(true);
        }
    }
}

/// The op container's calls, answered in Rust.
pub fn native_container() -> Box<dyn ContainerHost> {
    Box::new(NativeContainerHost)
}

unsafe fn n_t_continue(o: *mut c_void) -> i32 {
    // SAFETY: the table's contract: a live socket op
    core().and_then(|c| c.socketop_continue).map_or(WS_NONE as i32, |h| unsafe { h(o) })
}

pub struct NativeSocketThreadHost;

impl SocketOpHost for NativeSocketThreadHost {
    fn status(&self, o: WonObj) -> Status {
        op(o.ptr()).map_or(WS_NONE, EeWonAsyncOp::status)
    }
    fn continue_op(&self, o: WonObj) -> Status {
        // SAFETY: the table's contract: a live socket op
        core().and_then(|c| c.socketop_continue).map_or(WS_NONE, |h| unsafe { h(o.ptr()) } as Status)
    }
    fn finish(&self, o: WonObj, s: Status) {
        if let Some(x) = op(o.ptr()) {
            x.finish(s);
        }
    }
    fn set_in_thread(&self, o: WonObj, on: bool) {
        let so = socket_op(o.ptr());
        if !so.is_null() {
            // SAFETY: the op's live Rust object
            unsafe { (*so).set_in_socket_thread(on) };
        }
    }
    fn add_ref(&self, o: WonObj) {
        ref_add(o.ptr());
    }
    fn release(&self, o: WonObj) {
        ref_release(o.ptr());
    }
    fn kill(&self, o: WonObj) {
        if let Some(x) = op(o.ptr()) {
            x.kill(true);
        }
    }
}

/// The socket thread's calls, answered in Rust but the virtual `Continue`.
pub static NATIVE_SOCKET_THREAD: NativeSocketThreadHost = NativeSocketThreadHost;

// ---- the socket op base and the socket

/// A call passed to the core table (the default without one).
macro_rules! pass {
    ($name:ident, $field:ident, ($($a:ident: $t:ty),*) -> $r:ty, $default:expr) => {
        pub(crate) unsafe fn $name($($a: $t),*) -> $r {
            // SAFETY: the table's contract
            core().and_then(|c| c.$field).map_or($default, |h| unsafe { h($($a),*) })
        }
    };
    ($name:ident, $field:ident, ($($a:ident: $t:ty),*)) => {
        pub(crate) unsafe fn $name($($a: $t),*) {
            if let Some(h) = core().and_then(|c| c.$field) {
                // SAFETY: the table's contract
                unsafe { h($($a),*) };
            }
        }
    };
}
pass!(n_so_start, socketop_start, (o: *mut c_void) -> i32, WS_NONE as i32);
pass!(n_so_thread_add, socket_thread_add, (o: *mut c_void));
pass!(n_bytes_of, bytes_of, (b: *mut c_void) -> *const EeWonByteBuffer, std::ptr::null());
/// A new `ByteBuffer` adopting the bytes, with one reference (the C++ makes it, the reference is taken here).
pub(crate) unsafe fn n_bytes_adopt(b: *mut EeWonByteBuffer) -> *mut c_void {
    // SAFETY: the table's contract: a new buffer the C++ takes
    let o = core().and_then(|c| c.bytes_adopt).map_or(null_mut(), |h| unsafe { h(b) });
    ref_add(o);
    o
}
/// The socket's transform chain on the message in `*m` (a reference held; the result's replaces it). `m` is the
/// chain's `ByteBufferPtr*` as it is: one pointer holding one reference (AsyncOp.cpp's CoreTransform made a second
/// smart pointer of it and gave its reference back, until R6 WON lobby and network round 37). A table that still
/// has the C++ call (the drivers') is asked instead.
pub(crate) unsafe fn n_transform(s: *mut c_void, m: *mut *mut c_void, send: bool) -> i32 {
    if let Some(h) = core().and_then(|c| c.transform) {
        // SAFETY: the table's contract
        return unsafe { h(s, m, send) };
    }
    match socket(s) {
        // SAFETY: the live socket; the caller's message slot
        Some(k) if send => unsafe { k.transform_send(m as *mut c_void) as i32 },
        // SAFETY: as above
        Some(k) => unsafe { k.transform_recv(m as *mut c_void) as i32 },
        None => WS_NONE as i32,
    }
}
// a receive op's target file (the deleted CoreFileOpen / Write / Close / SetTime of AsyncOp.cpp)
unsafe fn n_file_open(p: *const u8, n: usize, binary: bool, append: bool) -> *mut c_void {
    let mode = match (binary, append) {
        (true, true) => c"a+b",
        (true, false) => c"wb",
        (false, true) => c"a+",
        (false, false) => c"w",
    };
    // SAFETY: the caller's bytes
    let path = unsafe { crate::ffi::bytes(p, n) };
    crate::cfile::CFile::open_bytes(path, mode).map_or(null_mut(), crate::cfile::CFile::into_raw)
}
unsafe fn n_file_write(f: *mut c_void, d: *const u8, n: usize) -> usize {
    // SAFETY: the caller's open file (n_file_open's) and bytes; the file stays the caller's
    let (file, data) = unsafe { (crate::cfile::CFile::from_raw(f), crate::ffi::bytes(d, n)) };
    file.map_or(0, |mut file| {
        let wrote = file.write(data);
        file.into_raw();
        wrote
    })
}
unsafe fn n_file_close(f: *mut c_void) -> i32 {
    // SAFETY: the caller's open file (n_file_open's), closed once
    unsafe { crate::cfile::CFile::from_raw(f) }.map_or(-1, crate::cfile::CFile::close)
}
unsafe fn n_file_set_time(p: *const u8, n: usize, t: i64) {
    // SAFETY: the caller's bytes
    crate::hostnative::set_file_time(unsafe { crate::ffi::bytes(p, n) }, t);
}
/// A progress chunk (the deleted `CoreProgress` and `RecvChunkOp`, R6 WON lobby and network round 36): a new plain
/// op whose subject is the receiving op `o`, with the completion `c`, run in the receiving op's mode with no
/// timeout; it finishes at once.
unsafe fn n_progress(o: *mut c_void, c: *mut c_void) {
    let chunk = hold(new_plain_op());
    let Some(x) = op(chunk.get()) else { return };
    // SAFETY: the live receiving op and its completion
    unsafe {
        x.set_subject(o);
        x.set_completion(c);
    }
    x.run(n_op_mode(o), 0);
}
/// `AsyncSocket::Accept` (R6 WON lobby and network round 36: the C++ body and AsyncOp.cpp's CoreAccept are gone):
/// under the socket's lock the system accept, then a new socket of the same class (the virtual `Duplicate`) that
/// adopts the handle and takes the peer as its destination. On success `*out` is the new socket with one
/// reference; a failure leaves `*out`.
pub(crate) unsafe fn n_accept(s: *mut c_void, out: *mut *mut c_void) -> i32 {
    let Some(x) = socket(s) else { return WS_NONE as i32 };
    x.with_lock(|| match x.accept() {
        Err(e) => e as i32,
        Ok((handle, peer)) => {
            // SAFETY: the table's contract: the live socket
            let n = core().and_then(|c| c.socket_duplicate).map_or(null_mut(), |h| unsafe { h(s) });
            ref_add(n);
            if let Some(y) = socket(n) {
                y.adopt(handle, peer);
            }
            // SAFETY: the caller's out value
            unsafe { *out = n };
            0
        }
    })
}
/// `delete transform`: a crypt transform's session reference given back (`~CryptTransform`), a C++ one deleted
unsafe fn n_transform_free(t: *mut c_void) {
    if t.is_null() {
        return;
    }
    // SAFETY: a transform `add_crypt` made, freed once
    let CoreTransform(session) = *unsafe { Box::from_raw(t as *mut CoreTransform) };
    crate::hostauth::ee_won_session_release(session);
}
fn n_socket_object(s: *mut c_void) -> *mut EeWonAsyncSocket {
    object_of(s, EeWonCoreObject::Socket).cast()
}
fn socket_hook(s: *mut c_void, which: i32) {
    if let Some(h) = core().and_then(|c| c.socket_hook) {
        // SAFETY: the table's contract: a live socket
        unsafe { h(s, which) };
    }
}
fn n_open_hook(s: *mut c_void) {
    socket_hook(s, 0)
}
fn n_close_hook(s: *mut c_void) {
    socket_hook(s, 1)
}
fn n_kill_hook(s: *mut c_void) {
    socket_hook(s, 2)
}
/// A socket's message transform: `CryptTransform` (a session handle it holds a reference to; its `Send` encrypts,
/// its `Recv` decrypts).
struct CoreTransform(*mut c_void);

/// `socket->AddMsgTransform(new CryptTransform(session))`: the socket owns the transform.
pub(crate) fn add_crypt(socket_obj: *mut c_void, session: *mut c_void) {
    let Some(s) = socket(socket_obj) else { return };
    crate::hostauth::ee_won_session_hold(session);
    s.add_transform(Box::into_raw(Box::new(CoreTransform(session))) as *mut c_void);
}

/// The session's `Encrypt` (send) or `Decrypt` (receive) on the message in `*m` (a `ByteBufferPtr`: its one
/// pointer, a reference held), replaced when the session made a new one.
fn transform_call(t: *mut c_void, m: *mut c_void, send: bool) -> i32 {
    // SAFETY: a transform `add_crypt` made
    let session = unsafe { (*(t as *const CoreTransform)).0 };
    // SAFETY: `m` the socket's `ByteBufferPtr*`, alive during the call
    let slot = unsafe { &mut *(m as *mut *mut c_void) };
    // SAFETY: the message's live buffer
    let b = unsafe { n_bytes_of(*slot) };
    let msg = if b.is_null() {
        &[][..]
    } else {
        // SAFETY: the buffer's bytes, alive while the message is held
        unsafe { crate::ffi::bytes(ee_won_bytes_data(b), ee_won_bytes_length(b) as usize) }
    };
    let (st, out) = crate::hostauth::session_crypt(session, !send, msg);
    if let Some(o) = out {
        // SAFETY: a new buffer with one reference replaces the old one, whose reference goes back
        let new = unsafe { n_bytes_adopt(ee_won_bytes_copy(o.as_ptr(), o.len() as _)) };
        ref_release(std::mem::replace(slot, new));
    }
    st
}
unsafe fn n_transform_send(t: *mut c_void, m: *mut c_void) -> i32 {
    transform_call(t, m, true)
}
unsafe fn n_transform_recv(t: *mut c_void, m: *mut c_void) -> i32 {
    transform_call(t, m, false)
}

/// The socket op base's calls: the op's own answered in Rust, the rest the core table's.
pub static NATIVE_SOCKOP: EeWonSocketOpBaseHooks = EeWonSocketOpBaseHooks {
    start: Some(n_so_start),
    continue_op: Some(n_t_continue),
    finish: Some(n_op_finish),
    mode: Some(n_op_mode),
    add_to_socket_thread: Some(n_so_thread_add),
    socket_add_ref: Some(n_ref_add),
    socket_release: Some(n_ref_release),
    socket_object: Some(n_socket_object),
    ref_add: Some(n_ref_add),
    ref_release: Some(n_ref_release),
    bytes_of: Some(n_bytes_of),
    bytes_adopt: Some(n_bytes_adopt),
    transform: Some(n_transform),
    file_open: Some(n_file_open),
    file_write: Some(n_file_write),
    file_close: Some(n_file_close),
    file_set_time: Some(n_file_set_time),
    progress: Some(n_progress),
    accept: Some(n_accept),
};

/// The socket's calls: its virtual hooks and its transforms', through the core table.
pub static NATIVE_SOCKET: EeWonAsyncSocketHooks = EeWonAsyncSocketHooks {
    open_hook: Some(n_open_hook),
    close_hook: Some(n_close_hook),
    kill_hook: Some(n_kill_hook),
    transform_send: Some(n_transform_send),
    transform_recv: Some(n_transform_recv),
    transform_free: Some(n_transform_free),
};

// ---- the server connection

/// What only the C++ `ServerConnection` answers: the peer authentication op's maker and its virtual `MsgCallback`.
#[derive(Clone, Copy)]
pub struct EeWonServerConnCpp {
    /// `new PeerAuthOp(*address, context, type, conn, true)` (the op's reference not yet taken)
    pub new_peer_auth: Option<
        unsafe extern "C" fn(conn: *mut c_void, address: *const c_void, context: *mut c_void, auth: i32) -> *mut c_void,
    >,
    /// `conn->MsgCallback(message)` (a `ByteBuffer*`)
    pub msg_callback: Option<unsafe extern "C" fn(conn: *mut c_void, message: *mut c_void)>,
}

static SERVCONN: AtomicPtr<EeWonServerConnCpp> = AtomicPtr::new(null_mut());

/// Binds the server connection's C++ table (the same one every time).
pub fn bind_servconn(cpp: *const EeWonServerConnCpp) {
    if !cpp.is_null() {
        SERVCONN.store(cpp.cast_mut(), Ordering::Release);
    }
}
fn servconn_cpp() -> Option<&'static EeWonServerConnCpp> {
    // SAFETY: a bound table lives for the program
    unsafe { SERVCONN.load(Ordering::Acquire).as_ref() }
}
fn servconn(conn: *mut c_void) -> *const EeWonServerConn {
    object_of(conn, EeWonCoreObject::ServerConn).cast()
}

fn n_op_run_block(o: *mut c_void, t: u32) {
    if let Some(x) = op(o) {
        x.run(2, t);
    }
}
/// `new PeerAuthOp(*address, context, type, conn, true)` (ServerConnection.cpp's maker until R6 WONLobby round 12):
/// the Rust peer op and its C++ op (hostcore.rs), or a bound C++ table's (the drivers' stand-ins).
unsafe fn n_new_peer_auth(conn: *mut c_void, a: *const c_void, ctx: *mut c_void, auth: i32) -> *mut c_void {
    if let Some(h) = servconn_cpp().and_then(|c| c.new_peer_auth) {
        // SAFETY: the table's contract
        return unsafe { h(conn, a, ctx, auth) };
    }
    // SAFETY: `a` is a live `IPAddr*`, whose one member is its Rust value (`GetSixByte()`: six bytes)
    let six = unsafe {
        let value = *(a as *const *const crate::ipobj::EeWonIpAddr);
        std::slice::from_raw_parts(crate::ipobj::ee_won_ipaddr_six(value).cast::<u8>(), 6)
    };
    let mut addr = [0u8; 6];
    addr.copy_from_slice(six);
    let obj = |p: *mut c_void| crate::hostop::HostObj(p as usize);
    crate::hostcore::new_peer_auth(addr, obj(ctx), auth, obj(conn), true)
}
/// `StaticConnectCallback` / `StaticKeepAliveCallback`, holding the connection
fn conn_completion(conn: *mut c_void, keep_alive: bool) -> *mut c_void {
    let held = hold(conn);
    completion(move |o| {
        let _param = hold(held.get());
        let _op = hold(o);
        let c = servconn(held.get());
        if !c.is_null() {
            // SAFETY: the connection's live Rust object
            let c = unsafe { &*c };
            if keep_alive {
                c.keep_alive_callback(WonObj::of(o));
            } else {
                c.connect_callback(WonObj::of(o));
            }
        }
    })
}
/// `ServerConnectionConnectOp::RunHook` (2ac2f0; [`ServConnConnect`]'s run): the connection's connect completion finishes the op with the
/// connect's status while it is pending (`StaticConnectCompletion` 2ac240 / `ConnectCompletion` 2ac2d0, a
/// `ParamCompletion` holding the op), then `ConnectAsync(*address, timeout)`.
///
/// # Safety
/// `conn` is a live `ServerConnection*`, `op` the live op (its `RefCount*`), `address` its `IPAddr*`.
pub unsafe fn ee_won_servconn_connect_op_run(conn: *mut c_void, op: *mut c_void, address: *const c_void, timeout: u32) {
    let c = servconn(conn);
    if c.is_null() {
        return;
    }
    let held = hold(op);
    let done = completion(move |o| {
        let _param = hold(held.get());
        let _op = hold(o);
        if let Some(me) = self::op(held.get()) {
            if me.status() == WS_PENDING {
                me.finish(self::op(o).map_or(WS_NONE, EeWonAsyncOp::status));
            }
        }
    });
    // SAFETY: the connection's live Rust object; it takes the completion's reference
    unsafe {
        (*c).set_connect_completion(done);
        (*c).connect_async(address, timeout as i32);
    }
}

/// `ServerConnectionConnectOp` (2abfc0) on the Rust op base (R6 WON lobby and network round 40; the C++ class is
/// gone): the connection (a reference, the original's `SmartPtr<ServerConnection>` +0x44) and the address (+0x48).
/// Its run is [`ee_won_servconn_connect_op_run`] with the op's time-out; its cleanup drops the connection's connect
/// completion (2ac380).
pub(crate) struct ServConnConnect {
    conn: crate::hostop::HostObj,
    addr: Box<EeWonIpAddr>,
}

impl crate::hostop::Plan for ServConnConnect {
    fn run(h: &crate::hostop::Host<ServConnConnect>) {
        let (conn, addr) = {
            let st = h.st();
            (st.conn, &*st.addr as *const EeWonIpAddr)
        };
        // the address as an `IPAddr*` (its one member is its Rust value), alive with the op
        let ip: *const EeWonIpAddr = addr;
        let op = h.own().op as *mut c_void;
        // SAFETY: the op's live connection and itself; the address lives in the op's members
        unsafe {
            ee_won_servconn_connect_op_run(conn.ptr(), op, (&ip as *const *const EeWonIpAddr).cast(), h.timeout())
        };
    }

    fn callback(_h: &crate::hostop::Host<ServConnConnect>, _id: i32, _op: crate::hostop::HostObj) -> bool {
        false
    }

    fn cleanup(h: &crate::hostop::Host<ServConnConnect>) {
        let conn = h.st().conn;
        let c = servconn(conn.ptr());
        if !c.is_null() {
            // SAFETY: the connection's live Rust object
            unsafe { (*c).set_connect_completion(null_mut()) };
        }
    }

    fn describe(&self) -> String {
        format!("servconn connect {}", crate::hostop::hex(&self.addr.six()))
    }

    fn take_objects(&mut self) -> Vec<crate::hostop::HostObj> {
        vec![std::mem::take(&mut self.conn)]
    }
}

/// `new ServerConnectionConnectOp(conn, address)`: the C++ op of the Rust op (no reference yet), holding a reference
/// to the connection and a copy of the address.
///
/// # Safety
/// `conn` is a live `ServerConnection*` (its `RefCount*`), `address` a live value.
pub unsafe fn ee_won_servconn_connect_op_new(conn: *mut c_void, address: *const EeWonIpAddr) -> *mut c_void {
    ref_add(conn);
    // SAFETY: the contract
    let addr = Box::new(unsafe { (*address).clone() });
    new_host_op(crate::hostop::EeWonHostOp::boxed(ServConnConnect { conn: crate::hostop::HostObj::of(conn), addr }))
}
pub struct NativeServerConnHost;

impl ServerConnHost for NativeServerConnHost {
    fn add_ref(&self, o: WonObj) {
        ref_add(o.ptr());
    }
    fn release(&self, o: WonObj) {
        ref_release(o.ptr());
    }
    fn op_status(&self, o: WonObj) -> Status {
        op(o.ptr()).map_or(WS_NONE, EeWonAsyncOp::status)
    }
    fn op_killed(&self, o: WonObj) -> bool {
        op(o.ptr()).is_some_and(EeWonAsyncOp::killed)
    }
    fn op_kill(&self, o: WonObj) {
        if let Some(x) = op(o.ptr()) {
            x.kill(true);
        }
    }
    fn op_set_completion(&self, o: WonObj, c: WonObj) {
        if let Some(x) = op(o.ptr()) {
            // SAFETY: a live completion or null; the op takes its own reference
            unsafe { x.set_completion(c.ptr()) };
        }
    }
    fn op_run_async(&self, o: WonObj, t: i32) {
        if let Some(x) = op(o.ptr()) {
            x.run(1, t as u32);
        }
    }
    fn op_run_block(&self, o: WonObj, timeout: u32) {
        n_op_run_block(o.ptr(), timeout);
    }
    fn complete(&self, c: WonObj, o: WonObj) {
        // SAFETY: the completion and op
        unsafe { n_completion_call(c.ptr(), o.ptr()) };
    }
    fn new_peer_auth(&self, conn: WonObj, address: WonObj, context: WonObj, auth: i32) -> WonObj {
        // SAFETY: the connection and address
        WonObj::of(unsafe { n_new_peer_auth(conn.ptr(), address.ptr(), context.ptr(), auth) })
    }
    fn route_connect(&self, conn: WonObj, o: WonObj) {
        // SAFETY: a live op; it takes the completion's reference
        unsafe { n_op_set_completion(o.ptr(), conn_completion(conn.ptr(), false)) };
    }
    fn new_keep_alive(&self, conn: WonObj) -> WonObj {
        // SAFETY: the table's contract
        let t = core().and_then(|c| c.new_op).map_or(null_mut(), |h| unsafe { h() });
        // SAFETY: the new op takes the completion's reference
        unsafe { n_op_set_completion(t, conn_completion(conn.ptr(), true)) };
        WonObj::of(t)
    }
    fn start_messages(&self, conn: WonObj) {
        let conn = conn.ptr();
        let Some(q) = queue(conn) else { return };
        let held = hold(conn);
        // `StaticMsgCallback`: a received message to the virtual MsgCallback
        q.set_repeat_completion(completion(move |o| {
            let _param = hold(held.get());
            let _op = hold(o);
            if op(o).map_or(WS_NONE, EeWonAsyncOp::status) != WS_SUCCESS {
                return;
            }
            let so = socket_op(o);
            // SAFETY: the op's live Rust object; the message is held for the call (`GetMsg()`'s temporary)
            let message =
                hold(if so.is_null() { null_mut() } else { unsafe { crate::sockops::ee_won_socketop_message(so) } });
            if let Some(h) = servconn_cpp().and_then(|c| c.msg_callback) {
                // SAFETY: the table's contract
                unsafe { h(held.get(), message.get()) };
            } else if let Some(r) = crate::routecpp::route_conn_of(held.get()) {
                // the virtual MsgCallback: RoutingConnection's, the game's one override (the base's is empty)
                // SAFETY: the held message's buffer
                let b = unsafe { n_bytes_of(message.get()) };
                if !b.is_null() {
                    // SAFETY: the buffer's bytes, alive while the message is held
                    let (data, len) = unsafe { (ee_won_bytes_data(b), ee_won_bytes_length(b) as usize) };
                    // SAFETY: as above
                    r.msg_callback(if data.is_null() || len == 0 {
                        &[]
                    } else {
                        unsafe { std::slice::from_raw_parts(data, len) }
                    });
                }
            }
        }));
        q.set_repeat_op(new_socket_op(EeWonCoreSocketOp::RecvMsg, null_mut(), null_mut(), std::ptr::null(), 0));
    }
    fn stop_messages(&self, conn: WonObj) {
        if let Some(q) = queue(conn.ptr()) {
            q.set_repeat_completion(null_mut());
        }
    }
    fn queue_message(&self, conn: WonObj, bytes: &[u8]) {
        // SAFETY: the caller's bytes; a new buffer with one reference (`ByteBufferPtr aMsg`)
        let b = unsafe { n_bytes_adopt(ee_won_bytes_copy(bytes.as_ptr(), bytes.len() as _)) };
        if let Some(q) = queue(conn.ptr()) {
            q.queue_op(new_socket_op(EeWonCoreSocketOp::SendMsg, null_mut(), b, std::ptr::null(), 0), -1);
        }
        ref_release(b);
    }
    fn close(&self, conn: WonObj) {
        if let Some(x) = socket(conn.ptr()) {
            x.close();
        }
    }
    fn length_field_size(&self, conn: WonObj) -> u8 {
        socket(conn.ptr()).map_or(0, EeWonAsyncSocket::length_field_size)
    }
    fn queue_close_hook(&self, conn: WonObj) {
        if let Some(q) = queue(conn.ptr()) {
            q.close_hook();
        }
    }
    fn queue_kill_hook(&self, conn: WonObj) {
        if let Some(q) = queue(conn.ptr()) {
            q.kill_hook();
        }
    }
}

/// The server connection's calls: in Rust but the peer authentication op's maker and `MsgCallback`.
pub static NATIVE_SERVCONN: NativeServerConnHost = NativeServerConnHost;

#[cfg(test)]
#[path = "cppcore_tests.rs"]
pub(crate) mod tests;
