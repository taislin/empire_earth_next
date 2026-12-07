//! WONRouting's `RoutingConnection` as a Rust object (net round 16): the ops waiting for replies (a reference each,
//! in order), the completions by op type (61, a reference each) and the default completion, and the connection's own
//! steps: `AddOp` and `CalcCompletion`, `MsgCallback`'s dispatch of a message to the first op that takes it (a new
//! notification op first, for an unsolicited message), and the close and kill hooks. The request helpers
//! (`LeaveGroup`, `CreateGroup`, ...) stay C++: each one makes a C++ op class. What is C++'s (the ops' references
//! and calls, `HandleReply` with its `ReadBufferException`, the notification ops' constructors, the virtual
//! `GetUnsolicitedDerivedOp` and `RoutingOpCompleteHook`, `ServerConnection`'s hooks) comes back through the
//! [`EeWonRouteConnHooks`].
//!
//! The lock is the socket's (`GetDataLock()`), held where the C++ held it; no borrow of the state lives across a
//! hook. The behaviour is `golden_servconn.txt`'s RoutingConnection part, recorded over the C++ class.

use std::cell::UnsafeCell;
use std::collections::VecDeque;
use std::ffi::c_void;

use ee_base::plat_sys::thread::imp as plat;

use crate::platlock::Held;
use crate::rc::WonObj;
use crate::routemsg::{dispatch, header, unsolicited, EE_WON_RT_UNPACK_FAILURE};

/// How many op types have a completion slot (`mCompletions[61]`).
pub const EE_WON_ROUTE_COMPLETIONS: usize = 61;

/// Host callbacks for [`EeWonRouteConn`].
pub trait RouteConnHost: Send + Sync {
    /// `object->AddRef()`, `->Release()` (an op or a completion)
    fn add_ref(&self, object: WonObj);
    fn release(&self, object: WonObj);
    /// an op's `Kill(true)`, `GetCompletion()` (borrowed), `SetCompletion(c)`, `GetType()`, `mIsDerivedServerOp`
    fn op_kill(&self, op: WonObj);
    fn op_completion(&self, op: WonObj) -> WonObj;
    fn op_set_completion(&self, op: WonObj, completion: WonObj);
    fn op_type(&self, op: WonObj) -> i32;
    fn op_derived(&self, op: WonObj) -> bool;
    /// `op->HandleReply(type, msg)` over the message bytes at `pos`; `None` for a read past the end
    /// (`ReadBufferException`).
    fn handle_reply(&self, op: WonObj, message_type: u8, data: &[u8], pos: usize) -> Option<i32>;
    /// the end of a dispatched op: `SetMode(OP_MODE_BLOCK)`, then `ForceFinish(status)` (unsolicited) or
    /// `Finish(status)`
    fn op_end(&self, op: WonObj, unsolicited: bool, status: i32);
    /// `op->Complete()`
    fn op_complete(&self, op: WonObj);
    /// the virtual `RoutingOpCompleteHook(op)`
    fn complete_hook(&self, conn: WonObj, op: WonObj);
    /// a new notification op of the kind (`EE_WON_RT_N_*`) on the connection, or for a derived server's message the
    /// virtual `GetUnsolicitedDerivedOp(type)` (`kind` -1): one reference held for the caller, or `WonObj::NULL`
    fn new_unsolicited(&self, conn: WonObj, kind: i32, message_type: u8) -> WonObj;
    /// `ServerConnection::CloseHook()`, `ServerConnection::KillHook()`
    fn server_close_hook(&self, conn: WonObj);
    fn server_kill_hook(&self, conn: WonObj);
}

struct State {
    ops: VecDeque<WonObj>,
    completions: [WonObj; EE_WON_ROUTE_COMPLETIONS],
    default_completion: WonObj,
}

/// `RoutingConnection`'s op list, completions and steps.
pub struct EeWonRouteConn {
    /// the connection passed to host callbacks
    conn: WonObj,
    host: &'static dyn RouteConnHost,
    /// the socket's lock
    lock: *mut plat::PlatMutex,
    state: UnsafeCell<State>,
}

// SAFETY: the state is touched under `lock` only (or by the owner); no borrow lives across a hook
unsafe impl Send for EeWonRouteConn {}

/// A local `SmartPtr<RoutingOp>`: assignments take the new reference before dropping the old; released on drop.
struct Local<'a> {
    c: &'a EeWonRouteConn,
    ptr: WonObj,
}

impl Local<'_> {
    fn set(&mut self, object: WonObj) {
        self.c.add_ref(object);
        let old = std::mem::replace(&mut self.ptr, object);
        self.c.release(old);
    }
}

impl Drop for Local<'_> {
    fn drop(&mut self) {
        self.c.release(self.ptr);
    }
}

impl EeWonRouteConn {
    /// `RoutingConnection()`: no op waiting, no completion.
    pub fn new(conn: *mut c_void, host: &'static dyn RouteConnHost, lock: *mut plat::PlatMutex) -> Self {
        EeWonRouteConn {
            conn: WonObj::of(conn),
            host,
            lock,
            state: UnsafeCell::new(State {
                ops: VecDeque::new(),
                completions: [WonObj::NULL; EE_WON_ROUTE_COMPLETIONS],
                default_completion: WonObj::NULL,
            }),
        }
    }

    #[allow(clippy::mut_from_ref)]
    fn st(&self) -> &mut State {
        // SAFETY: the callers hold the lock (or own the object) and drop the borrow before any hook
        unsafe { &mut *self.state.get() }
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

    /// A completion slot assignment (`mCompletions[type] = c`, `mDefaultCompletion = c` with `type` -1): the new
    /// reference first, then the old one goes. A type past the slots is ignored.
    pub fn set_completion(&self, op_type: i32, completion: *mut c_void) {
        let c = WonObj::of(completion);
        let slot = match op_type {
            -1 => &mut self.st().default_completion as *mut WonObj,
            t if (0..EE_WON_ROUTE_COMPLETIONS as i32).contains(&t) => {
                &mut self.st().completions[t as usize] as *mut WonObj
            }
            _ => return,
        };
        self.add_ref(c);
        // SAFETY: a slot of the state, no hook between the borrow and the write
        let old = unsafe { std::mem::replace(&mut *slot, c) };
        self.release(old);
    }

    /// `CalcCompletion(op)`: an op without a completion gets its type's, else the default one. (A type past the
    /// slots, which the original read past its array, has none.)
    pub fn calc_completion(&self, op: WonObj) {
        let mut c = self.host.op_completion(op);
        if c.is_null() {
            let t = self.host.op_type(op);
            c = usize::try_from(t).ok().and_then(|t| self.st().completions.get(t).copied()).unwrap_or(WonObj::NULL);
            if c.is_null() {
                c = self.st().default_completion;
            }
        }
        // the C++ held the completion in a local SmartPtr for the call
        self.add_ref(c);
        self.host.op_set_completion(op, c);
        self.release(c);
    }

    /// `AddOp(op)`: its completion resolved, the op waits at the end of the list.
    pub fn add_op(&self, op: *mut c_void) {
        let _held = Held::new(self.lock);
        let op = WonObj::of(op);
        self.calc_completion(op);
        self.add_ref(op);
        self.st().ops.push_back(op);
    }

    /// `GetUnsolicitedOp(type, derived)`: a notification op for the message type (a derived server's message: the
    /// virtual's op), its completion resolved; one reference held for the caller, or `WonObj::NULL`.
    fn unsolicited_op(&self, message_type: u8, derived: bool) -> WonObj {
        let kind = if derived { Some(-1) } else { unsolicited(message_type) };
        let Some(kind) = kind else {
            return WonObj::NULL;
        };
        let op = self.host.new_unsolicited(self.conn, kind, message_type);
        if !op.is_null() {
            self.calc_completion(op);
        }
        op
    }

    /// The end of a dispatched op: out of the list (index `i`), the lock left, the op finished (forced for an
    /// unsolicited one), the complete hook when `hook`, then its completion.
    fn end_op(&self, held: &mut Held, i: usize, op: WonObj, unsolicited: bool, status: i32, hook: bool) {
        if let Some(gone) = self.st().ops.remove(i) {
            self.release(gone);
        }
        held.leave();
        self.host.op_end(op, unsolicited, status);
        if hook {
            self.host.complete_hook(self.conn, op);
        }
        self.host.op_complete(op);
    }

    /// `MsgCallback(message)`: the header read; an unsolicited message's new op first in the list; the message
    /// offered to each op of its kind (derived or not) in order until one takes it (`dispatch`): an op waiting for
    /// more stops the walk, a finished op leaves the list and completes. A read past the message's end (a
    /// `ReadBufferException`) finishes the op reading it with the last status an op returned (none yet: an unpack
    /// failure, where the original read an unset variable), without the complete hook.
    pub fn msg_callback(&self, data: &[u8]) {
        let mut held = Held::new(self.lock);
        let mut op = Local { c: self, ptr: WonObj::NULL };
        let Some((message_type, derived, pos)) = header(data) else {
            return;
        };
        let new_op = self.unsolicited_op(message_type, derived);
        // the reference the caller got becomes the local's
        op.ptr = new_op;
        let mut unsolicited = false;
        if !new_op.is_null() {
            self.add_ref(new_op);
            self.st().ops.push_front(new_op);
            unsolicited = true;
        }
        let mut status: Option<i32> = None;
        let mut i = 0;
        while i < self.st().ops.len() {
            op.set(self.st().ops[i]);
            let op_derived = self.host.op_derived(op.ptr);
            if derived == op_derived {
                let Some(st) = self.host.handle_reply(op.ptr, message_type, data, pos) else {
                    let s = status.unwrap_or(EE_WON_RT_UNPACK_FAILURE);
                    self.end_op(&mut held, i, op.ptr, unsolicited, s, false);
                    return;
                };
                status = Some(st);
                match dispatch(st) {
                    1 => break,
                    2 => {
                        self.end_op(&mut held, i, op.ptr, unsolicited, st, true);
                        break;
                    }
                    _ => {}
                }
            }
            i += 1;
        }
    }

    /// `CloseHook`: every waiting op killed (an op a kill adds is killed too), the list emptied, then the server
    /// connection's hook.
    pub fn close_hook(&self) {
        let mut i = 0;
        while i < self.st().ops.len() {
            let op = self.st().ops[i];
            self.host.op_kill(op);
            i += 1;
        }
        while let Some(op) = self.st().ops.pop_front() {
            self.release(op);
        }
        self.host.server_close_hook(self.conn);
    }

    /// `KillHook`: the default and the per-type completions dropped, then the server connection's hook.
    pub fn kill_hook(&self) {
        self.set_completion(-1, std::ptr::null_mut());
        for t in 0..EE_WON_ROUTE_COMPLETIONS as i32 {
            self.set_completion(t, std::ptr::null_mut());
        }
        self.host.server_kill_hook(self.conn);
    }
}

impl Drop for EeWonRouteConn {
    /// The implicit destructor's member order: the default completion, the per-type ones from the last, the list.
    fn drop(&mut self) {
        let d = std::mem::replace(&mut self.st().default_completion, WonObj::NULL);
        self.release(d);
        for t in (0..EE_WON_ROUTE_COMPLETIONS).rev() {
            let c = std::mem::replace(&mut self.st().completions[t], WonObj::NULL);
            self.release(c);
        }
        while let Some(op) = self.st().ops.pop_front() {
            self.release(op);
        }
    }
}

// ---- the C ABI

/// Frees the routing connection object (its references go).
///
/// # Safety
/// `r` is a live routing connection object, freed once.
pub unsafe fn ee_won_routeconn_free(r: *mut EeWonRouteConn) {
    if !r.is_null() {
        crate::objreg::leave(r as *const std::ffi::c_void);
        // SAFETY: the caller's contract
        drop(unsafe { Box::from_raw(r) });
    }
}

macro_rules! r {
    ($r:expr) => {
        // SAFETY: the callers pass a live routing connection object
        unsafe { &*$r }
    };
}

/// `CloseHook`.
///
/// # Safety
/// As `ee_won_routeconn_set_completion`.
pub unsafe fn ee_won_routeconn_close_hook(r: *const EeWonRouteConn) {
    r!(r).close_hook()
}
/// `KillHook`.
///
/// # Safety
/// As `ee_won_routeconn_set_completion`.
pub unsafe fn ee_won_routeconn_kill_hook(r: *const EeWonRouteConn) {
    r!(r).kill_hook()
}

#[cfg(test)]
#[path = "routeconn_tests.rs"]
mod tests;
