//! WONSocket's `UDPManagerRecvOp` and `UDPManagerSendRecvOp` as Rust objects (round 16). The receive op waits for one
//! datagram (from an address, or from anyone) that its message check accepts, through a `UDPManager` or on a socket
//! of its own or given to it; the request op sends a datagram and waits for a reply in a receive op of its own,
//! retransmitting on a time-out up to its retry limit. Each object holds what the C++ class's members held (the
//! socket, the manager, the own-socket flag, the address, the received datagram, the check and its context; the
//! manager, the own socket, the request, the address, the reply wait, the retry limit, the attempts and the reply
//! time-out) and runs every step of UDPManager.cpp's two classes: `RunHook`, `CleanupHook`, `QueueRecv`,
//! `RecvCallback` and `SendRequest`. The C++ classes are shims (the lobby subclasses them: PingGameOp,
//! RoutingGetUserStatusOp); the `AsyncOp` they are, the virtual message check, the sockets and the ops queued on them
//! come back through the [`EeWonUdpOpHooks`]. Every object held is a `RefCount*` with a reference.
//!
//! No borrow of the state lives across a hook (a finish runs the op's completion, which may run it again). Like the
//! original, the objects take no lock. The behaviour is `golden_sockobj.txt`'s UDPManager and UDP ops lines,
//! recorded over the C++ classes.

use std::cell::UnsafeCell;
use std::cmp::Ordering;
use std::ffi::c_void;

use crate::buffer::EeWonReadBuffer;
use crate::ipobj::EeWonIpAddr;
use crate::rc::WonObj;
use crate::status::*;

/// `WS_BlockMode_NotSupported`
const WS_BLOCK_MODE_NOT_SUPPORTED: Status = 100009;
/// `WS_NoReply`
const WS_NO_REPLY: Status = 100015;
/// `OP_MODE_BLOCK`
const OP_MODE_BLOCK: i32 = 2;

/// Host callbacks for [`EeWonUdpRecvOp`] and [`EeWonUdpSendRecvOp`].
pub trait UdpOpHost: Send + Sync {
    /// any object's `AddRef()` / `Release()` (`RefCount*`)
    fn ref_add(&self, object: WonObj);
    fn ref_release(&self, object: WonObj);
    /// an op's `GetMode()`, `GetTimeout()`, `GetStatus()`, `Finish(s)`, `RunAsync(t)`, `Kill(true)`
    fn op_mode(&self, op: WonObj) -> i32;
    fn op_timeout(&self, op: WonObj) -> i32;
    fn op_status(&self, op: WonObj) -> Status;
    fn op_finish(&self, op: WonObj, status: Status);
    fn op_run_async(&self, op: WonObj, timeout: i32);
    fn op_kill(&self, op: WonObj);
    /// a receive op's virtual `CheckMessage` over the datagram (`None` for a `ReadBufferException`)
    fn recv_check(&self, op: WonObj, data: &[u8]) -> Option<Status>;
    /// `new QueueSocket(UDP)` bound to any port (`Fn2B0D90(0, false)`), a reference taken; a socket's `Kill()`
    fn socket_new_bound(&self) -> WonObj;
    fn socket_kill(&self, socket: WonObj);
    /// `QueueRecv`'s op: `QueueOp(new RecvBytesFromOp(1024)` completing to the receive op's `StaticRecvCallback`, `-1)`
    fn socket_queue_recv(&self, socket: WonObj, op: WonObj);
    /// `QueueOp(new SendBytesToOp(bytes, addr), -1)`
    fn socket_send(&self, socket: WonObj, bytes: WonObj, addr: &EeWonIpAddr);
    /// a manager's `QueueOp(op, timeout)` and `Send(bytes, addr)`
    fn manager_queue(&self, manager: WonObj, op: WonObj, timeout: u32);
    fn manager_send(&self, manager: WonObj, bytes: WonObj, addr: &EeWonIpAddr);
    /// the reply wait: `new UDPManagerRecvOp(addr)` completing to the request op's `StaticRecvCallback`, its check the
    /// request's `StaticCheckResponse`; a reference taken
    fn new_wait(&self, request: WonObj, addr: &EeWonIpAddr) -> WonObj;
    /// a receive op's Rust object
    fn recv_object(&self, op: WonObj) -> *const EeWonUdpRecvOp;
}

struct Calls {
    host: &'static dyn UdpOpHost,
}

impl Calls {
    fn hold(&self, p: WonObj) -> WonObj {
        if !p.is_null() {
            self.host.ref_add(p);
        }
        p
    }
    fn release(&self, p: WonObj) {
        if !p.is_null() {
            self.host.ref_release(p);
        }
    }
    fn mode(&self, op: WonObj) -> i32 {
        self.host.op_mode(op)
    }
    fn status(&self, op: WonObj) -> Status {
        self.host.op_status(op)
    }
    fn finish(&self, op: WonObj, status: Status) {
        self.host.op_finish(op, status);
    }
    fn socket_new_bound(&self) -> WonObj {
        self.host.socket_new_bound()
    }
}

#[derive(Default)]
struct RecvState {
    socket: WonObj,
    manager: WonObj,
    own_socket: bool,
    address: EeWonIpAddr,
    msg: WonObj,
    verifier: usize,
    verifier_context: usize,
    /// the request (its Rust object) whose Rust body checks this reply wait; 0 for none
    request: usize,
}

/// `UDPManagerRecvOp`'s state and steps.
pub struct EeWonUdpRecvOp {
    /// the C++ `UDPManagerRecvOp*` as `RefCount*`
    op: WonObj,
    calls: Calls,
    state: UnsafeCell<RecvState>,
}

// SAFETY: the state is touched by the thread running the op's calls (the C++ contract); no borrow lives across a hook
unsafe impl Send for EeWonUdpRecvOp {}

impl EeWonUdpRecvOp {
    /// `UDPManagerRecvOp()` / `UDPManagerRecvOp(addr)`: no socket, manager, message or check.
    pub fn new(op: *mut c_void, host: &'static dyn UdpOpHost, address: Option<&EeWonIpAddr>) -> EeWonUdpRecvOp {
        let state = RecvState { address: address.cloned().unwrap_or_default(), ..RecvState::default() };
        EeWonUdpRecvOp { op: WonObj::of(op), calls: Calls { host }, state: UnsafeCell::new(state) }
    }

    #[allow(clippy::mut_from_ref)]
    fn st(&self) -> &mut RecvState {
        // SAFETY: the one caller at a time; no borrow lives across a hook
        unsafe { &mut *self.state.get() }
    }
    fn replace(&self, slot: fn(&mut RecvState) -> &mut WonObj, p: WonObj) {
        let new = self.calls.hold(p);
        let old = std::mem::replace(slot(self.st()), new);
        self.calls.release(old);
    }

    pub fn set_manager(&self, manager: WonObj) {
        self.replace(|s| &mut s.manager, manager);
    }
    pub fn manager(&self) -> WonObj {
        self.st().manager
    }
    /// `SetSocket`: a socket the op does not own.
    pub fn set_socket(&self, socket: WonObj) {
        self.replace(|s| &mut s.socket, socket);
        self.st().own_socket = false;
    }
    pub fn socket(&self) -> WonObj {
        self.st().socket
    }
    pub fn address(&self) -> EeWonIpAddr {
        self.st().address.clone()
    }
    pub fn set_address(&self, a: &EeWonIpAddr) {
        self.st().address = a.clone();
    }
    pub fn msg(&self) -> WonObj {
        self.st().msg
    }
    pub fn set_msg(&self, bytes: WonObj) {
        self.replace(|s| &mut s.msg, bytes);
    }
    pub fn set_verifier(&self, verifier: usize, context: usize) {
        let st = self.st();
        st.verifier = verifier;
        st.verifier_context = context;
    }
    pub fn set_request(&self, request: usize) {
        self.st().request = request;
    }
    pub fn request(&self) -> usize {
        self.st().request
    }
    pub fn verifier(&self) -> (usize, usize) {
        let st = self.st();
        (st.verifier, st.verifier_context)
    }

    /// `QueueRecv`: one datagram receive on the op's socket.
    pub fn queue_recv(&self) {
        let s = self.st().socket;
        if s.is_null() {
            return;
        }
        self.calls.host.socket_queue_recv(s, self.op);
    }

    /// `RecvCallback`: a datagram (`data`) from `from` arrived on the op's socket.
    pub fn recv(&self, data: &[u8], from: &EeWonIpAddr) {
        let c = &self.calls;
        if c.status(self.op) != WS_PENDING {
            return;
        }
        let st = self.st();
        if st.address.valid && from.compare(&st.address) != Ordering::Equal {
            self.queue_recv();
            return;
        }
        if let Some(status) = c.host.recv_check(self.op, data) {
            if status != WS_NONE {
                c.finish(self.op, status);
                return;
            }
        }
        self.queue_recv();
    }

    /// `CleanupHook`: an own socket is killed and let go.
    pub fn cleanup(&self) {
        let st = self.st();
        let s = st.socket;
        if !s.is_null() && st.own_socket {
            self.calls.host.socket_kill(s);
            self.st().socket = WonObj::NULL;
            self.calls.release(s);
        }
    }

    /// `RunHook`: refused blocking; through the manager, or on a socket (bound here when it has none).
    pub fn run(&self) {
        let c = &self.calls;
        if c.mode(self.op) == OP_MODE_BLOCK {
            c.finish(self.op, WS_BLOCK_MODE_NOT_SUPPORTED);
            return;
        }
        let m = self.st().manager;
        if !m.is_null() {
            let timeout = c.host.op_timeout(self.op);
            c.host.manager_queue(m, self.op, timeout as u32);
            return;
        }
        if self.st().socket.is_null() {
            let s = c.socket_new_bound();
            let old = std::mem::replace(&mut self.st().socket, s);
            c.release(old);
            self.st().own_socket = true;
        }
        self.queue_recv();
    }
}

impl Drop for EeWonUdpRecvOp {
    fn drop(&mut self) {
        // the original's member order backwards: the message, the manager, the socket
        let st = std::mem::take(self.st());
        for p in [st.msg, st.manager, st.socket] {
            self.calls.release(p);
        }
    }
}

struct SendRecvState {
    manager: WonObj,
    socket: WonObj,
    outgoing: WonObj,
    address: EeWonIpAddr,
    recv_op: WonObj,
    retry_limit: i32,
    attempts: i32,
    timeout: u32,
}

/// What a C++ subclass of `UDPManagerSendRecvOp` added, in Rust (R6 WON lobby and network round 36: PingGameOp and
/// RoutingGetUserStatusOp, both deleted): its members (`ctx`), the start of its `RunHook` (the request datagram set
/// before the base's run), its `CheckResponse` and its destructor, and the constructor's settings. `op` is the C++
/// op (`RefCount*`).
#[derive(Clone, Copy)]
pub struct EeWonUdpBody {
    /// which body (`EE_WON_UDP_BODY_*`; 0: none)
    pub kind: i32,
    pub ctx: *mut c_void,
    pub run: Option<unsafe extern "C" fn(ctx: *mut c_void, op: *mut c_void, r: *const EeWonUdpSendRecvOp)>,
    /// the status, or [`EE_WON_UDP_BODY_THREW`] for a read past the reply's end (the C++ threw a
    /// `ReadBufferException`, which the reply wait's check caught)
    pub check: Option<unsafe extern "C" fn(ctx: *mut c_void, op: *mut c_void, reader: *mut EeWonReadBuffer) -> i64>,
    pub free: Option<unsafe extern "C" fn(ctx: *mut c_void)>,
    /// `SetNumRetransmits`, `SetMsgTimeout`
    pub retry_limit: i32,
    pub timeout: u32,
}
/// `RoutingGetUserStatusOp` (userstatus.rs): `ctx` an `EeWonUserStatus*`.
pub const EE_WON_UDP_BODY_USER_STATUS: i32 = 1;
/// `PingGameOp` (ee_won_lobby logics.rs): `ctx` an `EeWonPingOp*`.
pub const EE_WON_UDP_BODY_PING: i32 = 2;
/// A body's check read past the reply's end.
pub const EE_WON_UDP_BODY_THREW: i64 = i64::MIN;

const NO_BODY: EeWonUdpBody = EeWonUdpBody {
    kind: 0,
    ctx: std::ptr::null_mut(),
    run: None,
    check: None,
    free: None,
    retry_limit: 0,
    timeout: 10000,
};

/// `UDPManagerSendRecvOp`'s state and steps.
pub struct EeWonUdpSendRecvOp {
    /// the C++ `UDPManagerSendRecvOp*` as `RefCount*`
    op: WonObj,
    calls: Calls,
    state: UnsafeCell<SendRecvState>,
    body: EeWonUdpBody,
}

// SAFETY: as EeWonUdpRecvOp
unsafe impl Send for EeWonUdpSendRecvOp {}

impl EeWonUdpSendRecvOp {
    /// `UDPManagerSendRecvOp()`: no retries, a 10-second reply wait (the attempts 0: the original left them unset).
    pub fn new(op: *mut c_void, host: &'static dyn UdpOpHost) -> EeWonUdpSendRecvOp {
        let state = SendRecvState {
            manager: WonObj::NULL,
            socket: WonObj::NULL,
            outgoing: WonObj::NULL,
            address: EeWonIpAddr::default(),
            recv_op: WonObj::NULL,
            retry_limit: 0,
            attempts: 0,
            timeout: 10000,
        };
        EeWonUdpSendRecvOp { op: WonObj::of(op), calls: Calls { host }, state: UnsafeCell::new(state), body: NO_BODY }
    }

    /// A request with a Rust body: the body's retransmits and reply wait.
    pub fn with_body(op: *mut c_void, host: &'static dyn UdpOpHost, body: EeWonUdpBody) -> EeWonUdpSendRecvOp {
        let mut r = EeWonUdpSendRecvOp::new(op, host);
        r.body = body;
        r.st().retry_limit = body.retry_limit;
        r.st().timeout = body.timeout;
        r
    }

    pub fn has_body(&self) -> bool {
        self.body.kind != 0
    }

    /// The body's members when it is of `kind` (null otherwise).
    pub fn body(&self, kind: i32) -> *mut c_void {
        if kind != 0 && self.body.kind == kind {
            self.body.ctx
        } else {
            std::ptr::null_mut()
        }
    }

    /// The body's `CheckResponse` over a reply: the status and whether the read went past the end.
    pub fn check_body(&self, data: &[u8]) -> (Status, bool) {
        let Some(f) = self.body.check else { return (WS_SUCCESS, false) };
        let mut reader = EeWonReadBuffer::new(data.as_ptr(), data.len() as _);
        // SAFETY: the body's contract: its live members, the C++ op, a reader over the live bytes
        let status = unsafe { f(self.body.ctx, self.op.ptr(), &mut reader) };
        if status == EE_WON_UDP_BODY_THREW {
            (WS_SUCCESS, true)
        } else {
            (status as Status, false)
        }
    }

    /// `SetOutgoing(new ByteBuffer(bytes))`.
    pub fn set_outgoing_bytes(&self, bytes: &[u8]) {
        let b = WonObj::of(crate::cppnet::new_bytes(bytes));
        self.set_outgoing(b);
        self.calls.release(b);
    }

    #[allow(clippy::mut_from_ref)]
    fn st(&self) -> &mut SendRecvState {
        // SAFETY: the one caller at a time; no borrow lives across a hook
        unsafe { &mut *self.state.get() }
    }
    fn replace(&self, slot: fn(&mut SendRecvState) -> &mut WonObj, p: WonObj) {
        let new = self.calls.hold(p);
        let old = std::mem::replace(slot(self.st()), new);
        self.calls.release(old);
    }

    pub fn set_manager(&self, manager: WonObj) {
        self.replace(|s| &mut s.manager, manager);
    }
    pub fn manager(&self) -> WonObj {
        self.st().manager
    }
    pub fn socket(&self) -> WonObj {
        self.st().socket
    }
    pub fn set_outgoing(&self, bytes: WonObj) {
        self.replace(|s| &mut s.outgoing, bytes);
    }
    pub fn outgoing(&self) -> WonObj {
        self.st().outgoing
    }
    pub fn address(&self) -> EeWonIpAddr {
        self.st().address.clone()
    }
    pub fn set_address(&self, a: &EeWonIpAddr) {
        self.st().address = a.clone();
    }
    pub fn recv_op(&self) -> WonObj {
        self.st().recv_op
    }
    pub fn set_retry_limit(&self, n: i32) {
        self.st().retry_limit = n;
    }
    pub fn retry_limit(&self) -> i32 {
        self.st().retry_limit
    }
    pub fn attempts(&self) -> i32 {
        self.st().attempts
    }
    pub fn set_timeout(&self, t: u32) {
        self.st().timeout = t;
    }
    pub fn timeout(&self) -> u32 {
        self.st().timeout
    }

    /// `SendRequest`: a new reply wait, the request sent through the manager or on the op's socket, the wait run.
    pub fn send_request(&self) {
        let c = &self.calls;
        let h = c.host;
        let addr = self.address();
        let wait = h.new_wait(self.op, &addr);
        let old = std::mem::replace(&mut self.st().recv_op, wait);
        c.release(old);
        let object = h.recv_object(wait);
        let (m, s, bytes) = (self.st().manager, self.st().socket, self.st().outgoing);
        if !m.is_null() {
            h.manager_send(m, bytes, &addr);
            if !object.is_null() {
                // SAFETY: the wait's live object (the wait is held)
                unsafe { &*object }.set_manager(m);
            }
        } else {
            if !s.is_null() {
                h.socket_send(s, bytes, &addr);
            }
            if !object.is_null() {
                // SAFETY: as above
                unsafe { &*object }.set_socket(s);
            }
        }
        if !wait.is_null() {
            h.op_run_async(wait, self.st().timeout as i32);
        }
    }

    /// `RunHook`: refused blocking; the attempts start over, a socket of its own without a manager, the request sent.
    pub fn run(&self) {
        if let Some(f) = self.body.run {
            // SAFETY: the body's contract: its live members, the C++ op and this object
            unsafe { f(self.body.ctx, self.op.ptr(), self) };
        }
        let c = &self.calls;
        if c.mode(self.op) == OP_MODE_BLOCK {
            c.finish(self.op, WS_BLOCK_MODE_NOT_SUPPORTED);
            return;
        }
        self.st().attempts = 0;
        if self.st().manager.is_null() {
            let s = c.socket_new_bound();
            let old = std::mem::replace(&mut self.st().socket, s);
            c.release(old);
        }
        self.send_request();
    }

    /// `RecvCallback`: the reply wait `wait` ended: its status, or a retransmit on a time-out, or `WS_NoReply`.
    pub fn recv_done(&self, wait: WonObj) {
        let c = &self.calls;
        if c.status(self.op) != WS_PENDING || wait != self.st().recv_op {
            return;
        }
        let status = c.status(wait);
        if status != WS_TIMED_OUT {
            c.finish(self.op, status);
            return;
        }
        let st = self.st();
        if st.attempts >= st.retry_limit {
            c.finish(self.op, WS_NO_REPLY);
            return;
        }
        st.attempts = st.attempts.wrapping_add(1);
        self.send_request();
    }

    /// `CleanupHook`: the reply wait killed and let go, the socket killed and let go.
    pub fn cleanup(&self) {
        let c = &self.calls;
        let w = self.st().recv_op;
        if !w.is_null() {
            c.host.op_kill(w);
            let w = std::mem::replace(&mut self.st().recv_op, WonObj::NULL);
            c.release(w);
        }
        let s = self.st().socket;
        if !s.is_null() {
            c.host.socket_kill(s);
            let s = std::mem::replace(&mut self.st().socket, WonObj::NULL);
            c.release(s);
        }
    }
}

impl Drop for EeWonUdpSendRecvOp {
    fn drop(&mut self) {
        // the subclass's members first
        if let Some(f) = self.body.free {
            // SAFETY: the body's contract: its members, freed once
            unsafe { f(self.body.ctx) };
        }
        // the original's member order backwards: the reply wait, the request, the socket, the manager
        let st = self.st();
        let all = [st.recv_op, st.outgoing, st.socket, st.manager];
        st.recv_op = WonObj::NULL;
        st.outgoing = WonObj::NULL;
        st.socket = WonObj::NULL;
        st.manager = WonObj::NULL;
        for p in all {
            self.calls.release(p);
        }
    }
}

// ---- the C ABI

macro_rules! obj {
    ($p:expr) => {
        // SAFETY: the caller's live object
        unsafe { &*$p }
    };
}

fn addr_of(a: *const EeWonIpAddr) -> Option<&'static EeWonIpAddr> {
    // SAFETY: the callers' contract: null or a live value for the call
    unsafe { a.as_ref() }
}
fn boxed(a: EeWonIpAddr) -> *mut EeWonIpAddr {
    Box::into_raw(Box::new(a))
}

/// A receive op's object (`addr` null for any sender).
///
/// # Safety
/// `op` is the C++ op as `RefCount*`, `core` the library's static table (the op's calls are answered in Rust over it:
/// cppcore.rs), `addr` null or a live value.
pub unsafe fn ee_won_udprecvop_new(
    op: *mut c_void,
    core: *const crate::cppcore::EeWonCoreHooks,
    addr: *const EeWonIpAddr,
) -> *mut EeWonUdpRecvOp {
    crate::cppcore::bind(core);
    let r = Box::into_raw(Box::new(EeWonUdpRecvOp::new(op, &crate::cppcore::NATIVE_UDP_OP, addr_of(addr))));
    crate::objreg::enter(op, crate::cppcore::EeWonCoreObject::UdpRecv, r.cast());
    r
}
/// Frees the object, its references given back.
///
/// # Safety
/// `r` from `ee_won_udprecvop_new` (or null), not used after.
pub unsafe fn ee_won_udprecvop_free(r: *mut EeWonUdpRecvOp) {
    if !r.is_null() {
        crate::objreg::leave(r as *const std::ffi::c_void);
        // SAFETY: the caller's object
        drop(unsafe { Box::from_raw(r) });
    }
}
/// The from address, a new value.
///
/// # Safety
/// `r` is live.
pub unsafe fn ee_won_udprecvop_address(r: *const EeWonUdpRecvOp) -> *mut EeWonIpAddr {
    boxed(obj!(r).address())
}

/// A request op's object with a Rust body, its address and manager set (the deleted subclasses' constructors).
///
/// # Safety
/// As [`ee_won_udpsendrecvop_new`]; `body` is a new body this object takes; `addr` a live address; `manager` a
/// live `UDPManager*` (`RefCount*`) or null.
pub unsafe fn ee_won_udpsendrecvop_new_body(
    op: *mut c_void,
    core: *const crate::cppcore::EeWonCoreHooks,
    body: EeWonUdpBody,
    addr: *const EeWonIpAddr,
    manager: *mut c_void,
) -> *mut EeWonUdpSendRecvOp {
    crate::cppcore::bind(core);
    let r = EeWonUdpSendRecvOp::with_body(op, &crate::cppcore::NATIVE_UDP_OP, body);
    // SAFETY: the caller's value
    r.set_address(unsafe { &*addr });
    r.set_manager(WonObj::of(manager));
    let r = Box::into_raw(Box::new(r));
    crate::objreg::enter(op, crate::cppcore::EeWonCoreObject::UdpSendRecv, r.cast());
    r
}
/// The body's members of a C++ op (`RefCount*`) when it is a request with a body of `kind`; null for a null op,
/// another class (the core table's `dynamic_cast`) or another body.
///
/// # Safety
/// `op` is null or a live `RefCount*`.
pub unsafe fn ee_won_udp_body_of(op: *mut c_void, kind: i32) -> *mut c_void {
    let r = crate::cppcore::object_of(op, crate::cppcore::EeWonCoreObject::UdpSendRecv) as *const EeWonUdpSendRecvOp;
    // SAFETY: the op's live Rust object
    unsafe { r.as_ref() }.map_or(std::ptr::null_mut(), |r| r.body(kind))
}
/// `SetOutgoing` of a new buffer of the bytes.
///
/// # Safety
/// `r` is live; `data` holds `length` bytes.
pub unsafe fn ee_won_udpsendrecvop_set_outgoing_bytes(r: *const EeWonUdpSendRecvOp, data: *const u8, length: usize) {
    // SAFETY: the caller's bytes
    obj!(r).set_outgoing_bytes(unsafe { crate::ffi::bytes(data, length) })
}
/// Frees the object, its references given back.
///
/// # Safety
/// `r` from `ee_won_udpsendrecvop_new` (or null), not used after.
pub unsafe fn ee_won_udpsendrecvop_free(r: *mut EeWonUdpSendRecvOp) {
    if !r.is_null() {
        crate::objreg::leave(r as *const std::ffi::c_void);
        // SAFETY: the caller's object
        drop(unsafe { Box::from_raw(r) });
    }
}

#[cfg(test)]
#[path = "udpops_tests.rs"]
mod tests;
