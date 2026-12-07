//! WONCommon's threads as Rust objects (round 12): `Thread` (ThreadBase + Thread: the run flags, priority, signal
//! event and platform thread; the C++ class is a shim whose virtual `ThreadFunc` this object's thread calls back),
//! `TimerThread` (wholly here: the deadline queue, its lock, the thread's loop and signal; the ops' `Finish` and
//! `Kill` come back to the C++ as callbacks) and `AsyncOpContainer` (wholly here: the queue, the lock, the signal,
//! the pump and the purge; each op's steps come back as callbacks).
//!
//! The waits and locks are the platform layer's (`ee_plat_sys`: a recursive mutex as the C++ CriticalSection was,
//! auto-reset events whose waits follow the harness clock), so the callbacks run under the same locks, on the same
//! threads and in the same order as the C++ statements they replace (WONCommon's Thread.cpp, TimerThread.cpp and
//! AsyncOpContainer.cpp, deleted; their behaviour is `golden_asyncop.txt`, recorded over them).

use std::collections::BTreeMap;
use std::ffi::c_void;
use std::ptr::null_mut;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicPtr, AtomicU32, Ordering};

use ee_base::plat_sys::constants::{
    PLAT_PRIORITY_ABOVE_NORMAL, PLAT_PRIORITY_BELOW_NORMAL, PLAT_PRIORITY_HIGHEST, PLAT_PRIORITY_LOWEST,
    PLAT_PRIORITY_NORMAL, PLAT_WAIT_INFINITE,
};
use ee_base::plat_sys::thread::imp as plat;

use crate::asyncop::{OpHandle, OpQueue, PumpPlan, QueueResult, TimerQueue};
use crate::ops;
use crate::platlock::{Held, PlatLock, PlatSignal};
use crate::rc::WonObj;

/// `ThreadPriority_Normal` (the enum: Highest, High, Normal, Low, Lowest).
pub const EE_WON_THREAD_PRIORITY_NORMAL: i32 = 2;

/// The platform priority of a `ThreadPriority` (`SetPriorityHook`'s switch; another value is normal).
pub fn platform_priority(priority: i32) -> i32 {
    match priority {
        0 => PLAT_PRIORITY_HIGHEST,
        1 => PLAT_PRIORITY_ABOVE_NORMAL,
        3 => PLAT_PRIORITY_BELOW_NORMAL,
        4 => PLAT_PRIORITY_LOWEST,
        _ => PLAT_PRIORITY_NORMAL,
    }
}

// ---- Thread

/// What a thread runs: `run(context)` once (the C++ calls its virtual `ThreadFunc`), then, when the thread was set
/// to auto-delete, `destroy(context)` (the C++ deletes the object, and with it this one).
#[derive(Clone, Copy)]
pub struct EeWonThreadBody {
    pub run: Option<unsafe fn(context: *mut c_void)>,
    pub destroy: Option<unsafe fn(context: *mut c_void)>,
    pub context: *mut c_void,
}

/// `ThreadBase` + `Thread`'s state.
pub struct EeWonThread {
    stopped: AtomicBool,
    running: AtomicBool,
    auto_delete: AtomicBool,
    priority: AtomicI32,
    signal: PlatSignal,
    handle: AtomicPtr<plat::PlatThread>,
    thread_id: AtomicU32,
    body: EeWonThreadBody,
}

// SAFETY: the fields are atomics or platform handles made for use across threads; `body` is the C++ object's
// entry, called only on the thread this object starts
unsafe impl Send for EeWonThread {}

unsafe extern "C" fn thread_main(parameter: *mut c_void) -> u32 {
    // SAFETY: `start` passes the live object; the C++ owner outlives the thread unless it auto-deletes, which
    // happens last
    let t = unsafe { &*(parameter as *const EeWonThread) };
    // SAFETY: plain platform call
    t.thread_id.store(unsafe { plat::PlatCurrentThreadId() }, Ordering::SeqCst);
    if let Some(run) = t.body.run {
        // SAFETY: the body's contract
        unsafe { run(t.body.context) };
    }
    t.running.store(false, Ordering::SeqCst);
    if t.auto_delete.load(Ordering::SeqCst) {
        let (destroy, context) = (t.body.destroy, t.body.context);
        if let Some(destroy) = destroy {
            // SAFETY: the body's contract; `t` is not touched again
            unsafe { destroy(context) };
        }
    }
    0
}

impl EeWonThread {
    /// `ThreadBase()`: stopped, not running, normal priority, an auto-reset signal.
    pub fn new(body: EeWonThreadBody) -> EeWonThread {
        EeWonThread {
            stopped: AtomicBool::new(true),
            running: AtomicBool::new(false),
            auto_delete: AtomicBool::new(false),
            priority: AtomicI32::new(EE_WON_THREAD_PRIORITY_NORMAL),
            signal: PlatSignal::new(),
            handle: AtomicPtr::new(null_mut()),
            thread_id: AtomicU32::new(0),
            body,
        }
    }

    pub fn is_stopped(&self) -> bool {
        self.stopped.load(Ordering::SeqCst)
    }

    pub fn is_running(&self) -> bool {
        self.running.load(Ordering::SeqCst)
    }

    pub fn set_auto_delete(&self, on: bool) {
        self.auto_delete.store(on, Ordering::SeqCst)
    }

    /// `Start`: a thread unless one runs (created suspended to apply a priority other than normal).
    ///
    /// # Safety
    /// `self` stays at its address while the thread runs.
    pub unsafe fn start(&self) {
        if self.running.load(Ordering::SeqCst) {
            return;
        }
        self.stopped.store(false, Ordering::SeqCst);
        self.running.store(true, Ordering::SeqCst);
        let priority = self.priority.load(Ordering::SeqCst);
        let suspended = i32::from(priority != EE_WON_THREAD_PRIORITY_NORMAL);
        let mut id = 0u32;
        // SAFETY: `thread_main` gets this object, alive per the contract
        let handle = unsafe {
            plat::PlatThreadCreate(thread_main, self as *const EeWonThread as *mut c_void, 0, suspended, &mut id)
        };
        self.handle.store(handle, Ordering::SeqCst);
        if suspended != 0 {
            // SAFETY: the new thread's handle
            unsafe {
                plat::PlatThreadSetPriority(handle, platform_priority(priority));
                plat::PlatThreadResume(handle);
            }
        }
    }

    /// `Stop`'s first half: marks the thread stopped; false when it already was (nothing more to do). The C++
    /// then signals it (a virtual call) and waits when asked.
    pub fn mark_stopped(&self) -> bool {
        !self.stopped.swap(true, Ordering::SeqCst)
    }

    /// `Signal`.
    pub fn signal(&self) {
        self.signal.set();
    }

    /// `mSignalEvent.WaitFor`: true when signalled.
    pub fn wait_signal(&self, milliseconds: u32) -> bool {
        self.signal.wait(milliseconds)
    }

    /// `InThisThread`.
    pub fn in_this_thread(&self) -> bool {
        // SAFETY: plain platform call
        self.running.load(Ordering::SeqCst)
            && unsafe { plat::PlatCurrentThreadId() } == self.thread_id.load(Ordering::SeqCst)
    }

    /// `WaitForStop`: waits for a running thread to end, unless called from it.
    pub fn wait_for_stop(&self) {
        if self.running.load(Ordering::SeqCst) && !self.in_this_thread() {
            // SAFETY: the thread's handle
            unsafe { plat::PlatThreadWait(self.handle.load(Ordering::SeqCst), PLAT_WAIT_INFINITE) };
        }
    }

    /// `SetPriority`: applied at once to a running thread.
    pub fn set_priority(&self, priority: i32) {
        if self.priority.swap(priority, Ordering::SeqCst) == priority {
            return;
        }
        if self.running.load(Ordering::SeqCst) {
            // SAFETY: the thread's handle
            unsafe { plat::PlatThreadSetPriority(self.handle.load(Ordering::SeqCst), platform_priority(priority)) };
        }
    }

    /// `ThreadBase::Stop`: marks the thread stopped, signals it and, when asked, waits for it.
    pub fn stop(&self, wait_for_stop: bool) {
        if !self.mark_stopped() {
            return;
        }
        self.signal();
        if wait_for_stop {
            self.wait_for_stop();
        }
    }
}

impl Drop for EeWonThread {
    fn drop(&mut self) {
        // the thread's handle (the C++ never closed it); the event is the signal's own
        let h = self.handle.load(Ordering::SeqCst);
        if !h.is_null() {
            // SAFETY: the object's thread handle, closed once
            unsafe { plat::PlatThreadClose(h) };
        }
    }
}

// ---- TimerThread

/// Host callbacks for [`EeWonTimerThread`]: `due` (timed out: `Finish(WS_TimedOut)`, then reference released)
/// and `purged` (queue let it go: `Kill(true)`, then reference released).
pub trait TimerHost: Send + Sync {
    fn due(&self, op: WonObj);
    fn purged(&self, op: WonObj);
}

struct TimerState {
    queue: TimerQueue,
    /// each queued op's key in `queue` (the original kept the multimap iterator in the op)
    keys: BTreeMap<OpHandle, u64>,
}

/// `TimerThread`: the deadline queue (holding a reference per op), its lock, the signal and the thread that pumps it.
pub struct EeWonTimerThread {
    lock: PlatLock,
    state: std::cell::UnsafeCell<TimerState>,
    host: Box<dyn TimerHost>,
    thread: EeWonThread,
}

// SAFETY: `state` is touched only under `lock`; the rest are platform handles and atomics
unsafe impl Send for EeWonTimerThread {}

unsafe fn timer_thread_run(context: *mut c_void) {
    // SAFETY: the timer thread passes itself
    let t = unsafe { &*(context as *const EeWonTimerThread) };
    t.thread_func();
}

impl EeWonTimerThread {
    /// `TimerThread()`: no timers; the thread not started.
    pub fn new(host: Box<dyn TimerHost>) -> Box<EeWonTimerThread> {
        let mut t = Box::new(EeWonTimerThread {
            lock: PlatLock::new(),
            state: std::cell::UnsafeCell::new(TimerState { queue: TimerQueue::new(), keys: BTreeMap::new() }),
            host,
            thread: EeWonThread::new(EeWonThreadBody { run: None, destroy: None, context: null_mut() }),
        });
        let me = &*t as *const EeWonTimerThread as *mut c_void;
        t.thread.body = EeWonThreadBody { run: Some(timer_thread_run), destroy: None, context: me };
        t
    }

    #[allow(clippy::mut_from_ref)]
    fn state(&self, _held: &Held) -> &mut TimerState {
        // SAFETY: the lock is held (the guard proves it), and the lock is recursive only for the callbacks, which
        // re-enter through `add`/`remove` after the caller's borrow ended
        unsafe { &mut *self.state.get() }
    }

    /// `AddTimerOp`: the op times out after `timeout` ms; true when it was queued already (its earlier entry is
    /// gone: the C++ releases that entry's reference).
    pub fn add(&self, op: OpHandle, timeout: u32) -> bool {
        let held = self.lock.hold();
        let s = self.state(&held);
        let replaced = match s.keys.remove(&op) {
            Some(k) => s.queue.remove(k).is_some(),
            None => false,
        };
        let key = s.queue.add(ops::tick(), timeout, op);
        s.keys.insert(op, key);
        drop(held);
        self.thread.signal();
        replaced
    }

    /// `RemoveTimerOp`: true when the op was queued (the C++ releases the entry's reference).
    pub fn remove(&self, op: OpHandle) -> bool {
        let held = self.lock.hold();
        let s = self.state(&held);
        match s.keys.remove(&op) {
            Some(k) => s.queue.remove(k).is_some(),
            None => false,
        }
    }

    /// `Pump`: every due op's `due` hook, under the lock, in deadline order.
    pub fn pump(&self) {
        let held = self.lock.hold();
        let due = {
            let s = self.state(&held);
            let due = s.queue.pump(ops::tick());
            for op in &due {
                s.keys.remove(op);
            }
            due
        };
        for op in due {
            self.host.due(WonObj::from_addr(op));
        }
    }

    /// `PurgeOps`: every queued op's `purged` hook, under the lock.
    pub fn purge(&self) {
        let held = self.lock.hold();
        let gone = {
            let s = self.state(&held);
            s.keys.clear();
            s.queue.purge()
        };
        for op in gone {
            self.host.purged(WonObj::from_addr(op));
        }
    }

    /// `GetWaitTime`.
    pub fn wait_time(&self) -> u32 {
        let held = self.lock.hold();
        self.state(&held).queue.wait_time()
    }

    /// The number of ops queued.
    pub fn len(&self) -> usize {
        let held = self.lock.hold();
        self.state(&held).queue.len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// `ThreadFunc`: waits for the next deadline or a signal and pumps, until stopped.
    fn thread_func(&self) {
        {
            let held = self.lock.hold();
            self.state(&held).queue.set_last_tick(ops::tick());
        }
        loop {
            self.thread.wait_signal(self.wait_time());
            if self.thread.is_stopped() {
                break;
            }
            self.pump();
        }
    }

    pub fn thread(&self) -> &EeWonThread {
        &self.thread
    }

    /// `Stop`: marks the thread stopped, signals it and waits when asked.
    pub fn stop(&self, wait: bool) {
        if !self.thread.mark_stopped() {
            return;
        }
        self.thread.signal();
        if wait {
            self.thread.wait_for_stop();
        }
    }

    pub fn new_native(core: *const crate::cppcore::EeWonCoreHooks) -> Box<EeWonTimerThread> {
        crate::cppcore::bind(core);
        EeWonTimerThread::new(crate::cppcore::native_timer())
    }
}

impl Drop for EeWonTimerThread {
    fn drop(&mut self) {
        // `~TimerThread`: every pending op killed first
        self.purge();
    }
}

// ---- AsyncOpContainer

/// Host callbacks for [`EeWonOpContainer`]: references, status, run and completion.
pub trait ContainerHost: Send + Sync {
    fn add_ref(&self, op: WonObj);
    fn release(&self, op: WonObj);
    /// `mStatus==WS_Pending`
    fn is_pending(&self, op: WonObj) -> bool;
    fn completion_pending(&self, op: WonObj) -> bool;
    fn start_run_async(&self, op: WonObj);
    fn complete(&self, op: WonObj);
    /// `Kill(true)`
    fn kill(&self, op: WonObj);
}

struct ContainerState {
    queue: OpQueue,
    /// `mCurPumpOp` (0: none), holding a reference
    current: OpHandle,
    purging: bool,
}

/// `AsyncOpContainer`: the queue of ops (a reference each), the op being pumped, the lock and the signal.
pub struct EeWonOpContainer {
    lock: PlatLock,
    signal: PlatSignal,
    state: std::cell::UnsafeCell<ContainerState>,
    host: Box<dyn ContainerHost>,
}

// SAFETY: `state` is touched under `lock` (the purge as the C++ did: by the owner's thread); handles are the
// platform's
unsafe impl Send for EeWonOpContainer {}

impl EeWonOpContainer {
    pub fn new(host: Box<dyn ContainerHost>) -> EeWonOpContainer {
        EeWonOpContainer {
            lock: PlatLock::new(),
            signal: PlatSignal::new(),
            state: std::cell::UnsafeCell::new(ContainerState { queue: OpQueue::new(), current: 0, purging: false }),
            host,
        }
    }

    #[allow(clippy::mut_from_ref)]
    fn state(&self) -> &mut ContainerState {
        // SAFETY: the callers hold the lock, or are the purge (the C++ purged without it); no borrow lives across
        // a hook
        unsafe { &mut *self.state.get() }
    }

    /// `mCurPumpOp = op` (taking over the queue's reference) after releasing the one it held.
    fn set_current(&self, op: OpHandle) {
        let old = std::mem::replace(&mut self.state().current, op);
        if old != 0 {
            self.host.release(WonObj::from_addr(old));
        }
    }

    /// `QueueOp`: queues the op (not the one being pumped unless it still runs) with a reference; the first entry
    /// signals.
    pub fn queue(&self, op: OpHandle) {
        let _held = self.lock.hold();
        let current = self.state().current;
        let current_pending = current != 0 && self.host.is_pending(WonObj::from_addr(current));
        let purging = self.state().purging;
        let result = self.state().queue.queue(op, current, current_pending, purging);
        if result == QueueResult::Refused {
            return;
        }
        self.host.add_ref(WonObj::from_addr(op));
        if result == QueueResult::QueuedSignal {
            self.signal.set();
        }
    }

    /// `PurgeOps`: every queued op out, a running one killed, each completed (the last stays the current op, as
    /// the C++ left `mCurPumpOp`).
    pub fn purge(&self) {
        self.state().purging = true;
        while let Some(op) = self.state().queue.pop() {
            self.set_current(op);
            let obj = WonObj::from_addr(op);
            if self.host.is_pending(obj) {
                self.host.kill(obj);
            }
            self.host.complete(obj);
        }
        self.state().purging = false;
    }

    /// `Pump`: waits up to `wait` ms for work when the plan says so, then runs and completes queued ops until
    /// `max_ops` ran or the time is up.
    pub fn pump(&self, wait: u32, max_ops: i32) {
        // the lock is held once by this call (the pump is not re-entered from an op)
        let mut held = self.lock.hold();
        let queued = self.state().queue.len();
        let mut plan = PumpPlan::new(ops::tick(), wait, max_ops, queued);
        if plan.should_wait(queued) {
            held.leave();
            self.signal.wait(wait);
            held.enter();
        }
        while let Some(op) = self.state().queue.pop() {
            self.set_current(op);
            held.leave();
            let obj = WonObj::from_addr(op);
            if self.host.is_pending(obj) {
                self.host.start_run_async(obj);
            }
            if self.host.completion_pending(obj) {
                self.host.complete(obj);
            }
            self.set_current(0);
            held.enter();
            if !plan.go_on(ops::tick()) {
                break;
            }
        }
        self.set_current(0);
        drop(held);
    }

    /// The number of ops queued.
    pub fn len(&self) -> usize {
        let _held = self.lock.hold();
        self.state().queue.len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }

    /// `mCurPumpOp` (null: none).
    pub fn current(&self) -> OpHandle {
        self.state().current
    }
    pub fn new_native(core: *const crate::cppcore::EeWonCoreHooks) -> EeWonOpContainer {
        crate::cppcore::bind(core);
        EeWonOpContainer::new(crate::cppcore::native_container())
    }
}

impl Drop for EeWonOpContainer {
    fn drop(&mut self) {
        // `~AsyncOpContainer`: every queued op killed and completed, then the current op's reference
        self.purge();
        self.set_current(0);
    }
}

#[cfg(test)]
#[path = "thread_tests.rs"]
mod tests;
