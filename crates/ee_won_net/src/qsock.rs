//! WONSocket's `QueueSocket` as a Rust object (round 14): the queued ops (a reference each, in order), the op
//! running from the queue and its own completion, the repeating op, the close timer, the default, repeat and close
//! completions (a reference each), the queued-close flag, and every step of `QueueSocket.cpp`: the queue's runs, the
//! repeat op's reruns, `QueueOpFast`, `QueueClose`, the close timer, the finished op's callback (its decisions are
//! [`asyncop::queue_socket_callback`]'s since round 2) and the open, close and kill hooks. The C++ `QueueSocket` is
//! a shim holding an [`EeWonQueueSocket`]; what is C++'s (the ops' and completions' references, calls and classes:
//! `ParamCompletion`, `QueueOpFastCompletion`, `QueueCloseOp`, `CloseOp`, a timer `AsyncOp`) comes back through the
//! [`EeWonQueueSocketHooks`].
//!
//! The lock is the socket's (`mDataCrit`), held where the C++ held it; a reference is dropped under it where a C++
//! `SmartPtr` assignment dropped it. No borrow of the state lives across a hook. The behaviour is
//! `golden_sockobj.txt`'s QueueSocket lines, recorded over the C++ class.

use std::cell::UnsafeCell;
use std::collections::VecDeque;
use std::ffi::c_void;
use std::ptr::null_mut;

use ee_base::plat_sys::thread::imp as plat;

use crate::asyncop::{self, QueueCompletion, QueueNext, QueueOpKind};
use crate::platlock::Held;
use crate::rc::WonObj;
use crate::status::*;

/// A callback on one object (used by [`EeWonLanSocketHooks`]).
pub type EeWonQueueFn = Option<unsafe extern "C" fn(object: *mut c_void)>;

/// Host callbacks for [`EeWonQueueSocket`].
pub trait QueueSocketHost: Send + Sync {
    /// `completion->AddRef()`, `->Release()`, `->Complete(op)`
    fn completion_add_ref(&self, completion: WonObj);
    fn completion_release(&self, completion: WonObj);
    fn completion_call(&self, completion: WonObj, op: WonObj);
    /// `op->AddRef()`, `->Release()` (any `AsyncOp*`)
    fn op_add_ref(&self, op: WonObj);
    fn op_release(&self, op: WonObj);
    /// `op->GetStatus()`, `->IsKilled()`, `->GetTimeout()`, `->GetCompletion()`
    fn op_status(&self, op: WonObj) -> Status;
    fn op_killed(&self, op: WonObj) -> bool;
    fn op_timeout(&self, op: WonObj) -> u32;
    fn op_completion(&self, op: WonObj) -> WonObj;
    /// `op->SetCompletion(c)`, `->SetTimeout(t)`, `->RunAsync(t)`, `->Kill(true)`, `->ForceFinish(s)`
    fn op_set_completion(&self, op: WonObj, completion: WonObj);
    fn op_set_timeout(&self, op: WonObj, timeout: u32);
    fn op_run_async(&self, op: WonObj, timeout: i32);
    fn op_kill(&self, op: WonObj);
    fn op_force_finish(&self, op: WonObj, status: Status);
    /// a socket op's `SetSocket(socket)` and the virtual `Duplicate()` (a new op, or `WonObj::NULL`)
    fn op_set_socket(&self, op: WonObj, socket: WonObj);
    fn op_duplicate(&self, op: WonObj) -> WonObj;
    /// `dynamic_cast<QueueOpFastCompletion*>(completion)`'s original completion, or `WonObj::NULL`
    fn fast_original(&self, completion: WonObj) -> WonObj;
    /// new objects: `ParamCompletion(StaticOpCallback, socket)`, `QueueOpFastCompletion(StaticOpCallback,
    /// socket, original)`, a close timer, `QueueCloseOp`, `CloseOp(socket)`
    fn new_op_completion(&self, socket: WonObj) -> WonObj;
    fn new_fast_completion(&self, socket: WonObj, original: WonObj) -> WonObj;
    fn new_close_timer(&self, socket: WonObj) -> WonObj;
    fn new_queue_close_op(&self, socket: WonObj) -> WonObj;
    fn new_close_op(&self, socket: WonObj) -> WonObj;
    /// the socket's `Close()`, `IsValid()`, `GetType() == UDP`
    fn socket_close(&self, socket: WonObj);
    fn socket_valid(&self, socket: WonObj) -> bool;
    fn socket_datagram(&self, socket: WonObj) -> bool;
}

#[derive(Default)]
struct State {
    default_completion: WonObj,
    cur_completion: WonObj,
    repeat_completion: WonObj,
    close_completion: WonObj,
    repeat_op: WonObj,
    queue_op: WonObj,
    close_timer: WonObj,
    queue: VecDeque<WonObj>,
    close_queued: bool,
}

/// Which of the state's references a slot is.
#[derive(Clone, Copy)]
enum Slot {
    Default,
    Cur,
    Repeat,
    Close,
    RepeatOp,
    QueueOp,
    CloseTimer,
}

impl Slot {
    fn is_op(self) -> bool {
        matches!(self, Slot::RepeatOp | Slot::QueueOp | Slot::CloseTimer)
    }
}

/// `QueueSocket`'s state and steps.
pub struct EeWonQueueSocket {
    /// the socket passed to host callbacks
    socket: WonObj,
    host: &'static dyn QueueSocketHost,
    /// the socket's lock (`mDataCrit`'s mutex)
    lock: *mut plat::PlatMutex,
    state: UnsafeCell<State>,
}

// SAFETY: the state is touched under `lock` only; no borrow lives across a hook
unsafe impl Send for EeWonQueueSocket {}

/// A reference this code holds for a scope (a C++ local `SmartPtr`): released on drop.
struct Ref<'a> {
    q: &'a EeWonQueueSocket,
    ptr: WonObj,
    op: bool,
}

impl Ref<'_> {
    fn get(&self) -> *mut c_void {
        self.ptr.ptr()
    }
}

impl Drop for Ref<'_> {
    fn drop(&mut self) {
        self.q.release(self.ptr, self.op);
    }
}

impl EeWonQueueSocket {
    /// `QueueSocket(type)`: nothing queued, no close queued.
    pub fn new(socket: *mut c_void, host: &'static dyn QueueSocketHost, lock: *mut plat::PlatMutex) -> Self {
        EeWonQueueSocket { socket: WonObj::of(socket), host, lock, state: UnsafeCell::new(State::default()) }
    }

    #[allow(clippy::mut_from_ref)]
    fn st(&self) -> &mut State {
        // SAFETY: the callers hold the lock and drop the borrow before any hook
        unsafe { &mut *self.state.get() }
    }

    fn slot(&self, s: Slot) -> &mut WonObj {
        let st = self.st();
        match s {
            Slot::Default => &mut st.default_completion,
            Slot::Cur => &mut st.cur_completion,
            Slot::Repeat => &mut st.repeat_completion,
            Slot::Close => &mut st.close_completion,
            Slot::RepeatOp => &mut st.repeat_op,
            Slot::QueueOp => &mut st.queue_op,
            Slot::CloseTimer => &mut st.close_timer,
        }
    }

    fn add_ref(&self, object: WonObj, op: bool) {
        if !object.is_null() {
            if op {
                self.host.op_add_ref(object);
            } else {
                self.host.completion_add_ref(object);
            }
        }
    }

    fn release(&self, object: WonObj, op: bool) {
        if !object.is_null() {
            if op {
                self.host.op_release(object);
            } else {
                self.host.completion_release(object);
            }
        }
    }

    /// A `SmartPtr` assignment to a slot: the new reference first, then the old one goes.
    fn assign(&self, s: Slot, object: WonObj) {
        self.add_ref(object, s.is_op());
        let old = std::mem::replace(self.slot(s), object);
        self.release(old, s.is_op());
    }

    /// A local copy of a slot (`SmartPtr<...> a = mX;`).
    fn copy(&self, s: Slot) -> Ref<'_> {
        let ptr = *self.slot(s);
        self.add_ref(ptr, s.is_op());
        Ref { q: self, ptr, op: s.is_op() }
    }

    /// A new object held for the scope (`SmartPtr<...> a = new ...;`).
    fn hold(&self, object: WonObj, op: bool) -> Ref<'_> {
        self.add_ref(object, op);
        Ref { q: self, ptr: object, op }
    }

    fn op_status(&self, op: WonObj) -> Status {
        self.host.op_status(op)
    }

    fn op_set_completion(&self, op: WonObj, completion: WonObj) {
        self.host.op_set_completion(op, completion);
    }

    fn op_completion(&self, op: WonObj) -> WonObj {
        self.host.op_completion(op)
    }

    fn op_run_async(&self, op: WonObj, timeout: i32) {
        self.host.op_run_async(op, timeout);
    }

    fn op_set_socket(&self, op: WonObj) {
        self.host.op_set_socket(op, self.socket);
    }

    /// A new `ParamCompletion(StaticOpCallback, socket)` set on `op` (which takes its reference).
    fn route_to_socket(&self, op: WonObj) {
        let c = self.hold(self.host.new_op_completion(self.socket), false);
        self.op_set_completion(op, c.ptr);
    }

    /// `SetRepeatCompletion`, `SetCloseCompletion`, `SetQueueCompletion`.
    pub fn set_repeat_completion(&self, c: *mut c_void) {
        let _held = Held::new(self.lock);
        self.assign(Slot::Repeat, WonObj::of(c));
    }
    pub fn set_close_completion(&self, c: *mut c_void) {
        let _held = Held::new(self.lock);
        self.assign(Slot::Close, WonObj::of(c));
    }
    pub fn set_queue_completion(&self, c: *mut c_void) {
        let _held = Held::new(self.lock);
        self.assign(Slot::Default, WonObj::of(c));
    }

    /// `StartCloseTimer`: the timer restarted; after `timeout` the socket force-closes (0 just cancels it).
    pub fn start_close_timer(&self, timeout: i32) {
        let _held = Held::new(self.lock);
        self.cancel_close_timer();
        if timeout != 0 {
            let t = self.host.new_close_timer(self.socket);
            self.assign(Slot::CloseTimer, t);
            self.op_run_async(t, timeout);
        }
    }

    /// `CancelCloseTimer`: a running timer is killed (and forgotten first).
    pub fn cancel_close_timer(&self) {
        if !self.slot(Slot::CloseTimer).is_null() {
            let t = self.copy(Slot::CloseTimer);
            self.assign(Slot::CloseTimer, WonObj::NULL);
            if !t.ptr.is_null() {
                self.host.op_kill(t.ptr);
            }
        }
    }

    /// `CloseTimerCallback`: the current timer's expiry closes the socket and reports a killed close.
    pub fn close_timer_callback(&self, timer: *mut c_void) {
        let timer = WonObj::of(timer);
        let mut held = Some(Held::new(self.lock));
        if timer != *self.slot(Slot::CloseTimer) || self.op_status(timer) != WS_TIMED_OUT {
            return;
        }
        self.assign(Slot::CloseTimer, WonObj::NULL);
        let close = self.copy(Slot::Close);
        held.take();
        if !self.socket.is_null() {
            self.host.socket_close(self.socket);
        }
        self.report_close(&close, WS_KILLED);
    }

    /// A new `CloseOp(socket)` with the close completion, force-finished with `status`.
    fn report_close(&self, close: &Ref<'_>, status: Status) {
        if close.ptr.is_null() {
            return;
        }
        let op = self.hold(self.host.new_close_op(self.socket), true);
        self.op_set_completion(op.ptr, close.ptr);
        self.host.op_force_finish(op.ptr, status);
    }

    /// `OpCallback`: a finished op goes to its completion, the next queued op starts or the repeat op reruns, and
    /// the socket closes (reporting to the close completion) on a failure or a finished queued close.
    pub fn op_callback(&self, op: *mut c_void) {
        let op = WonObj::of(op);
        let mut held = Some(Held::new(self.lock));
        let kind = if op == *self.slot(Slot::QueueOp) {
            QueueOpKind::Queue
        } else if op == *self.slot(Slot::RepeatOp) {
            QueueOpKind::Repeat
        } else {
            QueueOpKind::Other
        };
        let killed = self.host.op_killed(op);
        let valid = self.host.socket_valid(self.socket);
        let datagram = self.host.socket_datagram(self.socket);
        let st = self.st();
        let d = asyncop::queue_socket_callback(
            kind,
            self.op_status(op),
            killed,
            st.close_queued,
            st.queue.is_empty(),
            valid,
            datagram,
        );
        let completion = match d.completion {
            QueueCompletion::None => Ref { q: self, ptr: WonObj::NULL, op: false },
            QueueCompletion::Current => self.copy(Slot::Cur),
            QueueCompletion::Repeat => self.copy(Slot::Repeat),
            QueueCompletion::Original => {
                let c = self.op_completion(op);
                let o = self.host.fast_original(c);
                self.hold(o, false)
            }
        };
        if d.clear_current {
            self.assign(Slot::Cur, WonObj::NULL);
            self.assign(Slot::QueueOp, WonObj::NULL);
        }
        match d.next {
            QueueNext::RunQueue => self.run_queue_op(),
            QueueNext::RerunRepeat => {
                let r = *self.slot(Slot::RepeatOp);
                let dup = self.host.op_duplicate(r);
                self.assign(Slot::RepeatOp, dup);
                self.run_repeat_op();
            }
            QueueNext::DropRepeat => self.assign(Slot::RepeatOp, WonObj::NULL),
            QueueNext::None => {}
        }
        let close = if d.close { self.copy(Slot::Close) } else { Ref { q: self, ptr: WonObj::NULL, op: false } };
        held.take();
        // (a Rust-made completion runs here: opobj.rs)
        // SAFETY: the local reference keeps the completion alive
        if !completion.ptr.is_null() && !unsafe { crate::opobj::run_rust_completion(completion.get(), op.ptr()) } {
            self.host.completion_call(completion.ptr, op);
        }
        if d.close {
            if !self.socket.is_null() {
                self.host.socket_close(self.socket);
            }
            let s = self.op_status(op);
            self.report_close(&close, s);
        }
    }

    /// `SetRepeatOp`: the op rerun after each finish, started now.
    pub fn set_repeat_op(&self, op: *mut c_void) {
        let _held = Held::new(self.lock);
        self.assign(Slot::RepeatOp, WonObj::of(op));
        self.run_repeat_op();
    }

    /// `RunRepeatOp`: unless missing or pending, the repeat op runs async with no timeout, its completion the socket.
    pub fn run_repeat_op(&self) {
        let _held = Held::new(self.lock);
        let r = *self.slot(Slot::RepeatOp);
        if r.is_null() || self.op_status(r) == WS_PENDING {
            return;
        }
        self.route_to_socket(r);
        self.op_set_socket(r);
        self.op_run_async(r, -1);
    }

    /// `QueueOp`: the op (with the default completion when it has none) joins the queue; the queue runs if idle.
    pub fn queue_op(&self, op: *mut c_void, timeout: i32) {
        let _held = Held::new(self.lock);
        let o = WonObj::of(op);
        self.op_set_socket(o);
        self.host.op_set_timeout(o, timeout as u32);
        if self.op_completion(o).is_null() {
            let d = *self.slot(Slot::Default);
            self.op_set_completion(o, d);
        }
        self.add_ref(o, true);
        self.st().queue.push_back(o);
        self.run_queue_op();
    }

    /// `RunQueueOp`: when no queued op runs, the next one starts async, its completion kept and the socket's set.
    pub fn run_queue_op(&self) {
        let _held = Held::new(self.lock);
        if !self.slot(Slot::QueueOp).is_null() {
            return;
        }
        let Some(next) = self.st().queue.pop_front() else {
            return;
        };
        // the queue's reference becomes mQueueOp's (assigned, then the popped list node's released)
        self.assign(Slot::QueueOp, next);
        self.release(next, true);
        let c = self.op_completion(next);
        self.assign(Slot::Cur, c);
        self.route_to_socket(next);
        self.op_set_socket(next);
        let t = self.host.op_timeout(next);
        self.op_run_async(next, t as i32);
    }

    /// `QueueClose`: a close after the queued ops; the repeat op is killed; a forced-close timer when asked.
    pub fn queue_close(&self, timeout: i32) {
        let _held = Held::new(self.lock);
        self.st().close_queued = true;
        let r = *self.slot(Slot::RepeatOp);
        if !r.is_null() {
            self.host.op_kill(r);
        }
        let op = self.hold(self.host.new_queue_close_op(self.socket), true);
        self.queue_op(op.get(), -1);
        if timeout != -1 {
            self.start_close_timer(timeout);
        }
    }

    /// `QueueOpFast`: with a queued op running it queues; else the op runs now through a fast completion and,
    /// when it is still pending, becomes the queued op.
    pub fn queue_op_fast(&self, op: *mut c_void, timeout: u32) {
        let _held = Held::new(self.lock);
        if !self.slot(Slot::QueueOp).is_null() {
            self.queue_op(op, timeout as i32);
            return;
        }
        let o = WonObj::of(op);
        self.op_set_socket(o);
        let mut original = self.hold(self.op_completion(o), false);
        if original.ptr.is_null() {
            original = self.copy(Slot::Default);
        }
        let fast = self.hold(self.host.new_fast_completion(self.socket, original.ptr), false);
        self.op_set_completion(o, fast.ptr);
        self.op_run_async(o, timeout as i32);
        if self.op_status(o) == WS_PENDING {
            self.assign(Slot::QueueOp, o);
            self.assign(Slot::Cur, original.ptr);
        }
    }

    /// `OpenHook`: no close queued.
    pub fn open_hook(&self) {
        self.st().close_queued = false;
    }

    /// `CloseHook`: the repeat op, the running and every queued op and the close timer are killed (the first two
    /// with their own completions back).
    pub fn close_hook(&self) {
        self.st().close_queued = false;
        let r = *self.slot(Slot::RepeatOp);
        if !r.is_null() {
            let c = *self.slot(Slot::Repeat);
            self.op_set_completion(r, c);
            self.host.op_kill(r);
            self.assign(Slot::RepeatOp, WonObj::NULL);
        }
        let q = *self.slot(Slot::QueueOp);
        if !q.is_null() {
            let c = *self.slot(Slot::Cur);
            self.op_set_completion(q, c);
            self.host.op_kill(q);
            self.assign(Slot::QueueOp, WonObj::NULL);
            self.assign(Slot::Cur, WonObj::NULL);
        }
        let queued: Vec<WonObj> = self.st().queue.iter().copied().collect();
        for o in queued {
            if !o.is_null() {
                self.host.op_kill(o);
            }
        }
        let t = *self.slot(Slot::CloseTimer);
        if !t.is_null() {
            self.host.op_kill(t);
            self.assign(Slot::CloseTimer, WonObj::NULL);
        }
        let all = std::mem::take(&mut self.st().queue);
        for o in all {
            self.release(o, true);
        }
    }

    /// `KillHook`: every completion dropped (default, current, repeat, close).
    pub fn kill_hook(&self) {
        self.assign(Slot::Default, WonObj::NULL);
        self.assign(Slot::Cur, WonObj::NULL);
        self.assign(Slot::Repeat, WonObj::NULL);
        self.assign(Slot::Close, WonObj::NULL);
    }
}

impl Drop for EeWonQueueSocket {
    fn drop(&mut self) {
        // the implicit destructor's members, in reverse declaration order: the queue, the close timer, the
        // queued and repeat ops, then the close, repeat, current and default completions
        let all = std::mem::take(&mut self.st().queue);
        for o in all {
            self.release(o, true);
        }
        for s in [Slot::CloseTimer, Slot::QueueOp, Slot::RepeatOp, Slot::Close, Slot::Repeat, Slot::Cur, Slot::Default]
        {
            self.assign(s, WonObj::NULL);
        }
    }
}

// ---- the C ABI

/// A new queue object for the C++ `socket`, on the socket's lock `lock`; its calls are answered in Rust over the
/// library's `core` table (cppcore.rs).
///
/// # Safety
/// `core` is the library's static table; `socket` and `lock` outlive the object.
pub unsafe fn ee_won_queuesocket_new(
    socket: *mut c_void,
    core: *const crate::cppcore::EeWonCoreHooks,
    lock: *mut c_void,
) -> *mut EeWonQueueSocket {
    crate::cppcore::bind(core);
    let q = Box::into_raw(Box::new(EeWonQueueSocket::new(socket, &crate::cppcore::NATIVE_QUEUE, lock.cast())));
    crate::objreg::enter(socket, crate::cppcore::EeWonCoreObject::Queue, q.cast());
    q
}

/// Frees the queue object (its references go).
///
/// # Safety
/// `q` came from `ee_won_queuesocket_new` and is freed once.
pub unsafe fn ee_won_queuesocket_free(q: *mut EeWonQueueSocket) {
    if !q.is_null() {
        crate::objreg::leave(q as *const std::ffi::c_void);
        // SAFETY: the caller's contract
        drop(unsafe { Box::from_raw(q) });
    }
}

macro_rules! q {
    ($q:expr) => {
        // SAFETY: the callers pass a live queue object
        unsafe { &*$q }
    };
}

/// `QueueOp`.
///
/// # Safety
/// As `ee_won_queuesocket_set_repeat_completion`.
pub unsafe fn ee_won_queuesocket_queue_op(q: *const EeWonQueueSocket, op: *mut c_void, timeout: i32) {
    q!(q).queue_op(op, timeout)
}

// ---- LobbyLanSocket

/// What a LAN socket object calls back: the client's references and its back link (`client->mSocket = socket`).
#[derive(Clone, Copy)]
pub struct EeWonLanSocketHooks {
    pub client_add_ref: EeWonQueueFn,
    pub client_release: EeWonQueueFn,
    pub client_set_socket: Option<unsafe extern "C" fn(client: *mut c_void, socket: *mut c_void)>,
}

/// `LobbyLanSocket`'s own state (round 14): its client (the C++ `LobbyLanClient`, a reference held) and the time
/// its last message came (`time(NULL)`; the original left it unset until then, here 0).
pub struct EeWonLanSocket {
    socket: *mut c_void,
    hooks: &'static EeWonLanSocketHooks,
    client: std::sync::atomic::AtomicPtr<c_void>,
    last_message_time: std::sync::atomic::AtomicI64,
}

// SAFETY: atomics; the hooks' contract makes the C++ calls thread-safe as the C++ was (the lobby's thread)
unsafe impl Send for EeWonLanSocket {}

impl EeWonLanSocket {
    pub fn new(socket: *mut c_void, hooks: &'static EeWonLanSocketHooks) -> EeWonLanSocket {
        EeWonLanSocket {
            socket,
            hooks,
            client: std::sync::atomic::AtomicPtr::new(null_mut()),
            last_message_time: std::sync::atomic::AtomicI64::new(0),
        }
    }

    pub fn client(&self) -> *mut c_void {
        self.client.load(std::sync::atomic::Ordering::Relaxed)
    }

    fn link(&self, client: *mut c_void, socket: *mut c_void) {
        if !client.is_null() {
            if let Some(h) = self.hooks.client_set_socket {
                // SAFETY: the hooks' contract: a live client
                unsafe { h(client, socket) };
            }
        }
    }

    fn call(&self, hook: EeWonQueueFn, client: *mut c_void) {
        if !client.is_null() {
            if let Some(h) = hook {
                // SAFETY: the hooks' contract: a live client
                unsafe { h(client) };
            }
        }
    }

    /// `SetClient`: the previous client unlinked, the new one held and linked back to this socket.
    pub fn set_client(&self, client: *mut c_void) {
        self.link(self.client(), null_mut());
        self.call(self.hooks.client_add_ref, client);
        let old = self.client.swap(client, std::sync::atomic::Ordering::Relaxed);
        self.call(self.hooks.client_release, old);
        self.link(client, self.socket);
    }

    pub fn last_message_time(&self) -> i64 {
        self.last_message_time.load(std::sync::atomic::Ordering::Relaxed)
    }
    pub fn set_last_message_time(&self, t: i64) {
        self.last_message_time.store(t, std::sync::atomic::Ordering::Relaxed);
    }
}

impl Drop for EeWonLanSocket {
    fn drop(&mut self) {
        // the client's reference goes (no unlink: the original's implicit destructor)
        let old = self.client.swap(null_mut(), std::sync::atomic::Ordering::Relaxed);
        self.call(self.hooks.client_release, old);
    }
}

/// A new LAN socket object for the C++ `socket`.
///
/// # Safety
/// `hooks` is a static table; `socket` outlives the object.
pub unsafe fn ee_won_lansocket_new(socket: *mut c_void, hooks: *const EeWonLanSocketHooks) -> *mut EeWonLanSocket {
    // SAFETY: the caller's static table
    Box::into_raw(Box::new(EeWonLanSocket::new(socket, unsafe { &*hooks })))
}
/// Frees the LAN socket object.
///
/// # Safety
/// `l` came from `ee_won_lansocket_new` and is freed once.
pub unsafe fn ee_won_lansocket_free(l: *mut EeWonLanSocket) {
    if !l.is_null() {
        // SAFETY: the caller's contract
        drop(unsafe { Box::from_raw(l) });
    }
}

#[cfg(test)]
#[path = "qsock_tests.rs"]
mod tests;
