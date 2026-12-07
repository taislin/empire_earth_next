//! WONCommon's threads and async op containers on Tokio (`docs/progress/c2-tokio-plan.md` C2.3):
//! - [`EeWonThread`]: runs a synchronous [`EeWonThreadBody`] on Tokio's blocking pool with real-time
//!   `tokio::sync::Notify` + `tokio::time::timeout` signalling (zero `PlatThread*` / `PlatSignal`).
//! - [`EeWonTimerThread`]: deadline queue driven by a lightweight async `tokio::spawn` task and `tokio::time::timeout`.
//! - [`EeWonOpContainer`]: op queue and completion delivery pump with `tokio::sync::Notify` wakeups.

use std::collections::BTreeMap;
use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, AtomicI32, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::ThreadId;
use std::time::Duration;

use ee_base::plat_sys::constants::{
    PLAT_PRIORITY_ABOVE_NORMAL, PLAT_PRIORITY_BELOW_NORMAL, PLAT_PRIORITY_HIGHEST, PLAT_PRIORITY_LOWEST,
    PLAT_PRIORITY_NORMAL, PLAT_WAIT_INFINITE,
};
use tokio::sync::Notify;

use crate::asyncop::{OpHandle, OpQueue, PumpPlan, QueueResult, TimerQueue};
use crate::ops;
use crate::platlock::{Held, PlatLock};
use crate::rc::WonObj;
use crate::runtime;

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

/// What a thread runs: `run(context)` once, then, when the thread was set to auto-delete, `destroy(context)`.
#[derive(Clone, Copy)]
pub struct EeWonThreadBody {
    pub run: Option<unsafe fn(context: *mut c_void)>,
    pub destroy: Option<unsafe fn(context: *mut c_void)>,
    pub context: *mut c_void,
}

/// `ThreadBase` + `Thread`'s state, backed by a Tokio blocking task and `tokio::sync::Notify`.
pub struct EeWonThread {
    stopped: AtomicBool,
    running: AtomicBool,
    auto_delete: AtomicBool,
    priority: AtomicI32,
    notify: Notify,
    thread_id: Mutex<Option<ThreadId>>,
    done: Arc<(Mutex<bool>, Condvar)>,
    body: EeWonThreadBody,
}

// SAFETY: all fields are synchronized (atomics, Notify, Mutex/Condvar); `body` is invoked only on the task
// spawned by `start`.
unsafe impl Send for EeWonThread {}

impl EeWonThread {
    /// `ThreadBase()`: stopped, not running, normal priority, an auto-reset signal.
    pub fn new(body: EeWonThreadBody) -> EeWonThread {
        EeWonThread {
            stopped: AtomicBool::new(true),
            running: AtomicBool::new(false),
            auto_delete: AtomicBool::new(false),
            priority: AtomicI32::new(EE_WON_THREAD_PRIORITY_NORMAL),
            notify: Notify::new(),
            thread_id: Mutex::new(None),
            done: Arc::new((Mutex::new(true), Condvar::new())),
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

    /// `Start`: spawns a Tokio blocking task unless one is already running.
    ///
    /// # Safety
    /// `self` stays at its address while the task runs (unless `auto_delete` is set, in which case `destroy` frees it
    /// last).
    pub unsafe fn start(&self) {
        if self.running.swap(true, Ordering::SeqCst) {
            return;
        }
        self.stopped.store(false, Ordering::SeqCst);
        {
            let mut done = self.done.0.lock().unwrap_or_else(|e| e.into_inner());
            *done = false;
        }
        let ptr = self as *const EeWonThread as usize;
        let done = Arc::clone(&self.done);
        runtime::handle().spawn_blocking(move || {
            // SAFETY: caller guarantees `self` stays at its address while the task runs.
            let t = unsafe { &*(ptr as *const EeWonThread) };
            *t.thread_id.lock().unwrap_or_else(|e| e.into_inner()) = Some(std::thread::current().id());
            if let Some(run) = t.body.run {
                // SAFETY: the body's contract.
                unsafe { run(t.body.context) };
            }
            let auto_delete = t.auto_delete.load(Ordering::SeqCst);
            let (destroy, context) = (t.body.destroy, t.body.context);
            t.running.store(false, Ordering::SeqCst);
            *t.thread_id.lock().unwrap_or_else(|e| e.into_inner()) = None;
            {
                let mut finished = done.0.lock().unwrap_or_else(|e| e.into_inner());
                *finished = true;
                done.1.notify_all();
            }
            if auto_delete {
                if let Some(destroy) = destroy {
                    // SAFETY: the body's contract; `t` is not touched again.
                    unsafe { destroy(context) };
                }
            }
        });
    }

    /// `Stop`'s first half: marks the thread stopped; false when it already was.
    pub fn mark_stopped(&self) -> bool {
        !self.stopped.swap(true, Ordering::SeqCst)
    }

    /// `Signal`.
    pub fn signal(&self) {
        self.notify.notify_one();
    }

    /// `mSignalEvent.WaitFor`: true when signalled; runs on real wall-clock time (`tokio::time`).
    pub fn wait_signal(&self, milliseconds: u32) -> bool {
        if milliseconds == PLAT_WAIT_INFINITE {
            runtime::block_on(self.notify.notified());
            true
        } else {
            let dur = Duration::from_millis(u64::from(milliseconds));
            runtime::block_on(async { tokio::time::timeout(dur, self.notify.notified()).await }).is_ok()
        }
    }

    /// `InThisThread`.
    pub fn in_this_thread(&self) -> bool {
        self.running.load(Ordering::SeqCst)
            && *self.thread_id.lock().unwrap_or_else(|e| e.into_inner()) == Some(std::thread::current().id())
    }

    /// `WaitForStop`: waits for a running task to end, unless called from it.
    pub fn wait_for_stop(&self) {
        if self.in_this_thread() {
            return;
        }
        let mut finished = self.done.0.lock().unwrap_or_else(|e| e.into_inner());
        while !*finished {
            finished = self.done.1.wait(finished).unwrap_or_else(|e| e.into_inner());
        }
    }

    /// `SetPriority`: records the logical priority.
    pub fn set_priority(&self, priority: i32) {
        self.priority.store(priority, Ordering::SeqCst);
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

/// `TimerThread`: the deadline queue (holding a reference per op), its lock, and a Tokio async timer task.
pub struct EeWonTimerThread {
    lock: PlatLock,
    state: std::cell::UnsafeCell<TimerState>,
    host: Box<dyn TimerHost>,
    stopped: AtomicBool,
    running: AtomicBool,
    notify: Arc<Notify>,
    done: (Mutex<bool>, Condvar),
}

// SAFETY: `state` is touched only under `lock`; the rest are atomics, Notify, and Mutex/Condvar.
unsafe impl Send for EeWonTimerThread {}

impl EeWonTimerThread {
    /// `TimerThread()`: no timers; the task not started.
    pub fn new(host: Box<dyn TimerHost>) -> Box<EeWonTimerThread> {
        Box::new(EeWonTimerThread {
            lock: PlatLock::new(),
            state: std::cell::UnsafeCell::new(TimerState { queue: TimerQueue::new(), keys: BTreeMap::new() }),
            host,
            stopped: AtomicBool::new(true),
            running: AtomicBool::new(false),
            notify: Arc::new(Notify::new()),
            done: (Mutex::new(true), Condvar::new()),
        })
    }

    #[allow(clippy::mut_from_ref)]
    fn state(&self, _held: &Held) -> &mut TimerState {
        // SAFETY: the lock is held (the guard proves it), and the lock is recursive only for the callbacks, which
        // re-enter through `add`/`remove` after the caller's borrow ended
        unsafe { &mut *self.state.get() }
    }

    /// Starts the async `tokio::time` timer task (no-op if already running).
    pub fn start(&self) {
        if self.running.swap(true, Ordering::SeqCst) {
            return;
        }
        self.stopped.store(false, Ordering::SeqCst);
        {
            let mut done = self.done.0.lock().unwrap_or_else(|e| e.into_inner());
            *done = false;
        }
        {
            let held = self.lock.hold();
            self.state(&held).queue.set_last_tick(ops::tick());
        }
        let ptr = self as *const EeWonTimerThread as usize;
        let notify = Arc::clone(&self.notify);
        let with_timer = move |f: fn(&EeWonTimerThread) -> u32| -> u32 {
            // SAFETY: `EeWonTimerThread` is heap-allocated in `Box` and `Drop` calls `stop(true)` before freeing.
            // The borrow never crosses an `.await`.
            f(unsafe { &*(ptr as *const EeWonTimerThread) })
        };
        runtime::spawn(async move {
            loop {
                let wait_ms = with_timer(EeWonTimerThread::wait_time);
                if wait_ms == PLAT_WAIT_INFINITE {
                    notify.notified().await;
                } else {
                    let _ = tokio::time::timeout(Duration::from_millis(u64::from(wait_ms)), notify.notified()).await;
                }
                let stopped = with_timer(|t| {
                    if t.stopped.load(Ordering::SeqCst) {
                        1
                    } else {
                        t.pump();
                        0
                    }
                });
                if stopped != 0 {
                    break;
                }
            }
            with_timer(|t| {
                t.running.store(false, Ordering::SeqCst);
                let mut done = t.done.0.lock().unwrap_or_else(|e| e.into_inner());
                *done = true;
                t.done.1.notify_all();
                0
            });
        });
    }

    pub fn is_running(&self) -> bool {
        self.running.load(Ordering::SeqCst)
    }

    pub fn wait_for_stop(&self) {
        let mut finished = self.done.0.lock().unwrap_or_else(|e| e.into_inner());
        while !*finished {
            finished = self.done.1.wait(finished).unwrap_or_else(|e| e.into_inner());
        }
    }

    /// `AddTimerOp`: the op times out after `timeout` ms; true when it was queued already (its earlier entry is
    /// gone: the caller releases that entry's reference).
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
        self.notify.notify_one();
        replaced
    }

    /// `RemoveTimerOp`: true when the op was queued (the caller releases the entry's reference).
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

    /// `Stop`: marks the timer task stopped, wakes it and waits when asked.
    pub fn stop(&self, wait: bool) {
        if !self.stopped.swap(true, Ordering::SeqCst) {
            self.notify.notify_one();
        }
        if wait {
            self.wait_for_stop();
        }
    }

    pub fn new_native(core: *const crate::cppcore::EeWonCoreHooks) -> Box<EeWonTimerThread> {
        crate::cppcore::bind(core);
        EeWonTimerThread::new(crate::cppcore::native_timer())
    }
}

impl Drop for EeWonTimerThread {
    fn drop(&mut self) {
        self.stop(true);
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

/// `AsyncOpContainer`: the queue of ops (a reference each), the op being pumped, the lock and the wakeup notify.
pub struct EeWonOpContainer {
    lock: PlatLock,
    notify: Arc<Notify>,
    state: std::cell::UnsafeCell<ContainerState>,
    host: Box<dyn ContainerHost>,
}

// SAFETY: `state` is touched under `lock` (the purge as the original did: by the owner's thread).
unsafe impl Send for EeWonOpContainer {}

impl EeWonOpContainer {
    pub fn new(host: Box<dyn ContainerHost>) -> EeWonOpContainer {
        EeWonOpContainer {
            lock: PlatLock::new(),
            notify: Arc::new(Notify::new()),
            state: std::cell::UnsafeCell::new(ContainerState { queue: OpQueue::new(), current: 0, purging: false }),
            host,
        }
    }

    #[allow(clippy::mut_from_ref)]
    fn state(&self) -> &mut ContainerState {
        // SAFETY: the callers hold the lock, or are the purge; no borrow lives across a hook
        unsafe { &mut *self.state.get() }
    }

    /// Returns a cloneable wakeup notifier for `EeWonApiCore`'s async pump task.
    pub(crate) fn notifier(&self) -> Arc<Notify> {
        Arc::clone(&self.notify)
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
            self.notify.notify_one();
        }
    }

    /// `PurgeOps`: every queued op out, a running one killed, each completed (the last stays the current op, as
    /// the original left `mCurPumpOp`).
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
            if wait == PLAT_WAIT_INFINITE {
                runtime::block_on(self.notify.notified());
            } else {
                let dur = Duration::from_millis(u64::from(wait));
                let _ = runtime::block_on(async { tokio::time::timeout(dur, self.notify.notified()).await });
            }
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
