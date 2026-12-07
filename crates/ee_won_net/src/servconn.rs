//! WONServer's `ServerConnection` as a Rust object (net round 16): the auth context and auth type a connect
//! authenticates with, the peer authentication op running a connect, the connect completion, the keep-alive timer and
//! its period (a reference each where the C++ held a `SmartPtr`), and every step of `ServerConnection.cpp`: the
//! blocking and asynchronous connects, the connect callback (the repeat receive and the keep-alive start on success),
//! the keep-alive's timer and no-op message, and the close and kill hooks. The C++ `ServerConnection` is a shim (its
//! subclasses, `RoutingConnection` and the lobby's, keep their virtual `MsgCallback`); what is C++'s (the objects'
//! references and calls, `PeerAuthOp`, the timer `AsyncOp`, the `ParamCompletion`s, the queue socket's own hooks and
//! queue) comes back through the [`EeWonServerConnHooks`].
//!
//! The lock is the socket's (`GetDataLock()`), held where the C++ held it; a reference is dropped under it where a
//! C++ `SmartPtr` assignment dropped it. No borrow of the state lives across a hook: a hook may call back into this
//! object (a kill completes an op whose completion reaches `connect_callback`, `keep_alive_callback` or
//! `set_connect_completion`). The behaviour is `golden_servconn.txt`, recorded over the C++ class.

use std::cell::UnsafeCell;
use std::ffi::c_void;

use ee_base::plat_sys::thread::imp as plat;

use crate::platlock::Held;
use crate::rc::WonObj;
use crate::server::{keep_alive_ms, no_op};
use crate::status::*;

/// Host callbacks for [`EeWonServerConn`].
pub trait ServerConnHost: Send + Sync {
    /// `object->AddRef()`, `->Release()` (an auth context, an op or a completion)
    fn add_ref(&self, object: WonObj);
    fn release(&self, object: WonObj);
    /// an op's `GetStatus()`, `IsKilled()`, `Kill(true)`, `SetCompletion(c)`, `RunAsync(t)`, `RunBlock(t)`
    fn op_status(&self, op: WonObj) -> Status;
    fn op_killed(&self, op: WonObj) -> bool;
    fn op_kill(&self, op: WonObj);
    fn op_set_completion(&self, op: WonObj, completion: WonObj);
    fn op_run_async(&self, op: WonObj, timeout: i32);
    fn op_run_block(&self, op: WonObj, timeout: u32);
    /// `completion->Complete(AsyncOpPtr(op))`
    fn complete(&self, completion: WonObj, op: WonObj);
    /// `new PeerAuthOp(*address, context, type, conn, true)` (the op's reference not yet taken)
    fn new_peer_auth(&self, conn: WonObj, address: WonObj, context: WonObj, auth: i32) -> WonObj;
    /// `op->SetCompletion(new ParamCompletion(StaticConnectCallback, conn))`
    fn route_connect(&self, conn: WonObj, op: WonObj);
    /// `new AsyncOp` with its completion `ParamCompletion(StaticKeepAliveCallback, conn)` (reference not taken)
    fn new_keep_alive(&self, conn: WonObj) -> WonObj;
    /// `SetRepeatCompletion(new ParamCompletion(StaticMsgCallback, conn))`, then `SetRepeatOp(new RecvMsgOp)`
    fn start_messages(&self, conn: WonObj);
    /// `SetRepeatCompletion(NULL)`
    fn stop_messages(&self, conn: WonObj);
    /// `QueueOp(new SendMsgOp(new ByteBuffer(bytes)), -1)`
    fn queue_message(&self, conn: WonObj, bytes: &[u8]);
    /// the socket's `Close()`, `GetLengthFieldSize()`, and `QueueSocket::CloseHook()`, `QueueSocket::KillHook()`
    fn close(&self, conn: WonObj);
    fn length_field_size(&self, conn: WonObj) -> u8;
    fn queue_close_hook(&self, conn: WonObj);
    fn queue_kill_hook(&self, conn: WonObj);
}

/// `AuthType`'s `AUTH_TYPE_NONE`, the constructor's.
const AUTH_NONE: i32 = 0;
/// The constructor's keep-alive period, in seconds.
const DEFAULT_KEEP_ALIVE: u32 = 300;

struct State {
    auth_context: WonObj,
    auth_type: i32,
    peer_op: WonObj,
    connect_completion: WonObj,
    keep_alive_op: WonObj,
    keep_alive_period: u32,
}

#[derive(Clone, Copy)]
enum Slot {
    AuthContext,
    PeerOp,
    ConnectCompletion,
    KeepAliveOp,
}

/// `ServerConnection`'s state and steps.
pub struct EeWonServerConn {
    /// the connection's `RefCount*` handle passed to host callbacks
    conn: WonObj,
    host: &'static dyn ServerConnHost,
    /// the socket's lock
    lock: *mut plat::PlatMutex,
    state: UnsafeCell<State>,
}

// SAFETY: the state is touched under `lock` only; no borrow lives across a hook
unsafe impl Send for EeWonServerConn {}

/// A reference held for a scope (a C++ local `SmartPtr`): released on drop.
struct Ref<'a> {
    c: &'a EeWonServerConn,
    ptr: WonObj,
}

impl Drop for Ref<'_> {
    fn drop(&mut self) {
        self.c.release(self.ptr);
    }
}

impl EeWonServerConn {
    /// `ServerConnection()`: no auth (`AUTH_TYPE_NONE`), a 300-second keep-alive.
    pub fn new(conn: *mut c_void, host: &'static dyn ServerConnHost, lock: *mut plat::PlatMutex) -> Self {
        EeWonServerConn {
            conn: WonObj::of(conn),
            host,
            lock,
            state: UnsafeCell::new(State {
                auth_context: WonObj::NULL,
                auth_type: AUTH_NONE,
                peer_op: WonObj::NULL,
                connect_completion: WonObj::NULL,
                keep_alive_op: WonObj::NULL,
                keep_alive_period: DEFAULT_KEEP_ALIVE,
            }),
        }
    }

    #[allow(clippy::mut_from_ref)]
    fn st(&self) -> &mut State {
        // SAFETY: the callers hold the lock (or own the object) and drop the borrow before any hook
        unsafe { &mut *self.state.get() }
    }

    fn slot(&self, s: Slot) -> &mut WonObj {
        let st = self.st();
        match s {
            Slot::AuthContext => &mut st.auth_context,
            Slot::PeerOp => &mut st.peer_op,
            Slot::ConnectCompletion => &mut st.connect_completion,
            Slot::KeepAliveOp => &mut st.keep_alive_op,
        }
    }

    fn add_ref(&self, object: WonObj) {
        if !object.is_null() {
            self.host.add_ref(object);
        }
    }

    fn release(&self, object: WonObj) {
        if !object.is_null() {
            self.host.release(object);
        }
    }

    /// A `SmartPtr` assignment to a slot: the new reference first, then the old one goes.
    fn assign(&self, s: Slot, object: WonObj) {
        self.add_ref(object);
        let old = std::mem::replace(self.slot(s), object);
        self.release(old);
    }

    /// A local copy of a slot (`SmartPtr<...> a = mX;`).
    fn copy(&self, s: Slot) -> Ref<'_> {
        let ptr = *self.slot(s);
        self.add_ref(ptr);
        Ref { c: self, ptr }
    }

    fn op_status(&self, op: WonObj) -> Status {
        self.host.op_status(op)
    }

    fn op_set_completion(&self, op: WonObj, completion: WonObj) {
        self.host.op_set_completion(op, completion);
    }

    fn op_run_async(&self, op: WonObj, timeout: i32) {
        self.host.op_run_async(op, timeout);
    }

    /// `StartKeepAlive`: the running timer killed and dropped, a new one for the period (none at 0).
    pub fn start_keep_alive(&self) {
        let _held = Held::new(self.lock);
        let timer = *self.slot(Slot::KeepAliveOp);
        if !timer.is_null() {
            // the kill may complete the timer (keep_alive_callback drops it from the slot): read the slot again
            self.host.op_kill(timer);
            self.assign(Slot::KeepAliveOp, WonObj::NULL);
        }
        if let Some(ms) = keep_alive_ms(self.st().keep_alive_period) {
            let timer = self.host.new_keep_alive(self.conn);
            self.assign(Slot::KeepAliveOp, timer);
            self.op_run_async(timer, ms as i32);
        }
    }

    /// `SetAuth(context, type)`.
    pub fn set_auth(&self, context: *mut c_void, auth_type: i32) {
        let _held = Held::new(self.lock);
        self.assign(Slot::AuthContext, WonObj::of(context));
        self.st().auth_type = auth_type;
    }

    /// `ConnectCallback(op)`: a connect that is not the current one is ignored; the connect completion gets it, and
    /// on success the messages are received (the repeat op) and the keep-alive starts.
    pub fn connect_callback(&self, op: WonObj) {
        let mut held = Held::new(self.lock);
        if op != *self.slot(Slot::PeerOp) {
            return;
        }
        let completion = self.copy(Slot::ConnectCompletion);
        self.assign(Slot::PeerOp, WonObj::NULL);
        held.leave();
        // (a Rust-made completion runs here: opobj.rs)
        // SAFETY: the local reference keeps the completion alive
        if !completion.ptr.is_null() && !unsafe { crate::opobj::run_rust_completion(completion.ptr.ptr(), op.ptr()) } {
            self.host.complete(completion.ptr, op);
        }
        if self.op_status(op) == WS_SUCCESS {
            self.host.start_messages(self.conn);
            self.start_keep_alive();
        }
    }

    /// `KeepAliveCallback(op)`: the current timer, not killed, sends a no-op and starts the next one.
    pub fn keep_alive_callback(&self, op: WonObj) {
        let _held = Held::new(self.lock);
        if op != *self.slot(Slot::KeepAliveOp) {
            return;
        }
        self.assign(Slot::KeepAliveOp, WonObj::NULL);
        if self.host.op_killed(op) {
            return;
        }
        self.send_no_op();
        self.start_keep_alive();
    }

    /// `SendNoOp`: the no-op message in the socket's length field size, queued.
    pub fn send_no_op(&self) {
        let size = self.host.length_field_size(self.conn);
        let bytes = no_op(size);
        self.host.queue_message(self.conn, &bytes);
    }

    /// `SetConnectCompletion(c)`.
    pub fn set_connect_completion(&self, completion: *mut c_void) {
        let _held = Held::new(self.lock);
        self.assign(Slot::ConnectCompletion, WonObj::of(completion));
    }

    /// `SetKeepAlivePeriod(seconds)`.
    pub fn set_keep_alive_period(&self, seconds: u32) {
        let _held = Held::new(self.lock);
        self.st().keep_alive_period = seconds;
    }

    /// `CloseHook`: the timer killed, a pending connect handed the connect completion and killed, the message
    /// receive's completion dropped, then the queue socket's hook.
    pub fn close_hook(&self) {
        let timer = *self.slot(Slot::KeepAliveOp);
        if !timer.is_null() {
            self.host.op_kill(timer);
            self.assign(Slot::KeepAliveOp, WonObj::NULL);
        }
        let peer = *self.slot(Slot::PeerOp);
        if !peer.is_null() {
            self.op_set_completion(peer, *self.slot(Slot::ConnectCompletion));
            if self.op_status(peer) == WS_PENDING {
                self.host.op_kill(peer);
            }
            self.assign(Slot::PeerOp, WonObj::NULL);
        }
        self.host.stop_messages(self.conn);
        self.host.queue_close_hook(self.conn);
    }

    /// `KillHook`: the queue socket's hook, then the connect completion and the auth context dropped.
    pub fn kill_hook(&self) {
        self.host.queue_kill_hook(self.conn);
        self.assign(Slot::ConnectCompletion, WonObj::NULL);
        self.assign(Slot::AuthContext, WonObj::NULL);
    }

    /// A new peer authentication op for `address` with the connection's auth, held in the slot.
    fn new_peer_op(&self, address: *const c_void) -> WonObj {
        let st = self.st();
        let (context, auth) = (st.auth_context, st.auth_type);
        let op = self.host.new_peer_auth(self.conn, WonObj::of(address.cast_mut()), context, auth);
        self.assign(Slot::PeerOp, op);
        op
    }

    /// `ConnectAsync(address, timeout)`: the socket closed, a new peer authentication run asynchronously; returns it
    /// (borrowed: the connection's reference).
    pub fn connect_async(&self, address: *const c_void, timeout: i32) -> *mut c_void {
        let _held = Held::new(self.lock);
        self.host.close(self.conn);
        let op = self.new_peer_op(address);
        self.host.route_connect(self.conn, op);
        self.op_run_async(op, timeout);
        self.slot(Slot::PeerOp).ptr()
    }

    /// `ConnectBlock(address, timeout)`: the socket closed, a new peer authentication run blocking, then the connect
    /// callback; returns its status.
    pub fn connect_block(&self, address: *const c_void, timeout: u32) -> Status {
        let mut held = Held::new(self.lock);
        self.host.close(self.conn);
        self.new_peer_op(address);
        let op = self.copy(Slot::PeerOp);
        held.leave();
        self.host.op_run_block(op.ptr, timeout);
        self.connect_callback(op.ptr);
        self.op_status(op.ptr)
    }
}

impl Drop for EeWonServerConn {
    /// The implicit destructor's member order: the timer, the connect completion, the peer op, the auth context.
    fn drop(&mut self) {
        for s in [Slot::KeepAliveOp, Slot::ConnectCompletion, Slot::PeerOp, Slot::AuthContext] {
            let old = std::mem::replace(self.slot(s), WonObj::NULL);
            self.release(old);
        }
    }
}

// ---- the C ABI

/// A new connection object for the C++ `conn`, on the socket's lock `lock`; its calls are answered in Rust over the
/// library's `core` table but the two of `cpp` (cppcore.rs).
///
/// # Safety
/// `core` and `cpp` are static tables; `conn` and `lock` outlive the object.
pub unsafe fn ee_won_servconn_new(
    conn: *mut c_void,
    core: *const crate::cppcore::EeWonCoreHooks,
    cpp: *const crate::cppcore::EeWonServerConnCpp,
    lock: *mut c_void,
) -> *mut EeWonServerConn {
    crate::cppcore::bind(core);
    crate::cppcore::bind_servconn(cpp);
    let c = Box::into_raw(Box::new(EeWonServerConn::new(conn, &crate::cppcore::NATIVE_SERVCONN, lock.cast())));
    crate::objreg::enter(conn, crate::cppcore::EeWonCoreObject::ServerConn, c.cast());
    c
}

/// Frees the connection object (its references go).
///
/// # Safety
/// `c` came from `ee_won_servconn_new` and is freed once.
pub unsafe fn ee_won_servconn_free(c: *mut EeWonServerConn) {
    if !c.is_null() {
        crate::objreg::leave(c as *const std::ffi::c_void);
        // SAFETY: the caller's contract
        drop(unsafe { Box::from_raw(c) });
    }
}

#[cfg(test)]
#[path = "servconn_tests.rs"]
mod tests;
