//! WONSocket's `SocketThreadSimple` as a Rust object (round 13): the ops it continues (a reference each, in the
//! ops' address order as the original's `std::set` of `SmartPtr`s), its lock, `DoOp`, the pump, the purge, and the
//! adds and removes. The C++ class is a shim: a `Thread` whose `ThreadFunc` pumps this object and then waits on the
//! thread's signal for the time [`EeWonSocketThread::pump`] returns. The ops' steps come back to the C++ as the
//! [`EeWonSocketOpHooks`] (their status, the virtual `Continue`, `Finish`, `Kill(true)`, the references and the op's
//! `mInSocketThread`). The behaviour is `golden_asyncop.txt`'s socket thread lines, recorded over the C++ class.

use std::cell::UnsafeCell;
use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

use tokio::sync::Notify;

use crate::asyncop::{socket_op_finishes, socket_pump_wait, OpHandle, OpSet};
use crate::platlock::PlatLock;
use crate::rc::WonObj;
use crate::runtime;
use crate::status::*;

/// Host callbacks for [`EeWonSocketThread`].
pub trait SocketOpHost: Send + Sync {
    /// `op->GetStatus()`
    fn status(&self, op: WonObj) -> Status;
    /// the virtual `op->Continue()`
    fn continue_op(&self, op: WonObj) -> Status;
    /// `op->Finish(status)`
    fn finish(&self, op: WonObj, status: Status);
    /// `op->mInSocketThread = on`
    fn set_in_thread(&self, op: WonObj, on: bool);
    /// `op->AddRef()`, `op->Release()`, `op->Kill(true)`
    fn add_ref(&self, op: WonObj);
    fn release(&self, op: WonObj);
    fn kill(&self, op: WonObj);
}

/// `SocketThread::DoOp`: a pending op is continued and finished unless it still waits; true once it is done.
fn do_op(host: &dyn SocketOpHost, op: WonObj) -> bool {
    if host.status(op) == WS_PENDING {
        let s = host.continue_op(op);
        if socket_op_finishes(s) {
            host.set_in_thread(op, false);
            host.finish(op, s);
        }
    }
    if host.status(op) != WS_PENDING {
        host.set_in_thread(op, false);
        return true;
    }
    false
}

/// `SocketThreadSimple`'s op set and lock (the base's `mDataCrit`).
pub struct EeWonSocketThread {
    host: &'static dyn SocketOpHost,
    lock: PlatLock,
    ops: UnsafeCell<OpSet>,
}

// SAFETY: `ops` is touched under `lock`; no borrow lives across a hook
unsafe impl Send for EeWonSocketThread {}

impl EeWonSocketThread {
    pub fn new(host: &'static dyn SocketOpHost) -> EeWonSocketThread {
        EeWonSocketThread { host, lock: PlatLock::new(), ops: UnsafeCell::new(OpSet::new()) }
    }

    #[allow(clippy::mut_from_ref)]
    fn ops(&self) -> &mut OpSet {
        // SAFETY: the callers hold the lock and drop the borrow before any hook
        unsafe { &mut *self.ops.get() }
    }

    /// `AddSocketOp`: held with a reference (once), marked in the thread.
    pub fn add(&self, op: OpHandle) {
        let _held = self.lock.hold();
        let obj = WonObj::from_addr(op);
        if self.ops().insert(op) {
            self.host.add_ref(obj);
        }
        self.host.set_in_thread(obj, true);
    }

    /// `RemoveSocketOp`: no longer held nor marked.
    pub fn remove(&self, op: OpHandle) {
        let _held = self.lock.hold();
        let obj = WonObj::from_addr(op);
        let held = self.ops().remove(op);
        self.host.set_in_thread(obj, false);
        if held {
            self.host.release(obj);
        }
    }

    /// `Pump`'s work: every held op continued once in order, the finished ones dropped; the time to wait on the
    /// thread's signal after it (at most 20 ms; 0: none).
    pub fn pump(&self, wait: u32) -> u32 {
        {
            let _held = self.lock.hold();
            let snapshot = self.ops().snapshot();
            for op in snapshot {
                let obj = WonObj::from_addr(op);
                if do_op(self.host, obj) && self.ops().remove(op) {
                    self.host.release(obj);
                }
            }
        }
        socket_pump_wait(wait)
    }

    /// `PurgeOps`: every op out of the set, then killed with its completion and released.
    pub fn purge(&self) {
        let ops = {
            let _held = self.lock.hold();
            self.ops().take_all()
        };
        for op in ops {
            let obj = WonObj::from_addr(op);
            self.host.kill(obj);
            self.host.release(obj);
        }
    }

    /// The number of ops held.
    pub fn len(&self) -> usize {
        let _held = self.lock.hold();
        self.ops().len()
    }

    pub fn is_empty(&self) -> bool {
        self.len() == 0
    }
}

impl Drop for EeWonSocketThread {
    fn drop(&mut self) {
        // `~SocketThreadSimple`: the purge, then the lock
        self.purge();
    }
}

/// A socket thread whose calls on its ops are answered in Rust over the library's `core` table (cppcore.rs, bound).
pub fn ee_won_socket_thread_new(core: *const crate::cppcore::EeWonCoreHooks) -> Box<EeWonSocketThread> {
    crate::cppcore::bind(core);
    Box::new(EeWonSocketThread::new(&crate::cppcore::NATIVE_SOCKET_THREAD))
}

/// `op` is a live op.
pub fn ee_won_socket_thread_add(t: &EeWonSocketThread, op: *mut c_void) {
    t.add(op as OpHandle)
}

/// `op` is a live op.
pub fn ee_won_socket_thread_remove(t: &EeWonSocketThread, op: *mut c_void) {
    t.remove(op as OpHandle)
}

/// `SocketThreadSimple::Pump` (R6 WON round 33): the pump's work, then a wait of the time it gives on the thread's
/// signal (none for 0).
pub fn ee_won_socket_thread_pump_wait(t: &EeWonSocketThread, thread: &crate::thread::EeWonThread, wait: u32) {
    let w = t.pump(wait);
    if w > 0 {
        thread.wait_signal(w);
    }
}

pub fn ee_won_socket_thread_purge(t: &EeWonSocketThread) {
    t.purge()
}

/// The library's socket task: the ops ([`EeWonSocketThread`]), its Tokio pump task state, and the single-threaded
/// flag.
pub struct EeWonApiSocketThread {
    ops: EeWonSocketThread,
    single: AtomicBool,
    stopped: AtomicBool,
    running: AtomicBool,
    notify: Notify,
    /// Set by the pump task once it has let go of its reference: after `stop(true)`, dropping the last caller's
    /// reference purges the ops there and then (`~SocketThreadSimple`), not later on a runtime thread.
    done: Arc<(Mutex<bool>, Condvar)>,
}

// SAFETY: `ops` is synchronized by its `PlatLock`; the rest are atomics, Notify, and Mutex/Condvar.
unsafe impl Sync for EeWonApiSocketThread {}

impl EeWonApiSocketThread {
    /// `new SocketThreadSimple`: on its own Tokio task (not single-threaded), no ops; not started.
    pub fn new() -> Arc<EeWonApiSocketThread> {
        Arc::new(EeWonApiSocketThread {
            ops: EeWonSocketThread::new(&crate::cppcore::NATIVE_SOCKET_THREAD),
            single: AtomicBool::new(false),
            stopped: AtomicBool::new(true),
            running: AtomicBool::new(false),
            notify: Notify::new(),
            done: Arc::new((Mutex::new(true), Condvar::new())),
        })
    }

    /// Starts the async socket pump task on the WON Tokio runtime (no-op if already running).
    pub fn start(self: &Arc<Self>) {
        if self.running.swap(true, Ordering::SeqCst) {
            return;
        }
        self.stopped.store(false, Ordering::SeqCst);
        {
            let mut done = self.done.0.lock().unwrap_or_else(|e| e.into_inner());
            *done = false;
        }
        let t = Arc::clone(self);
        runtime::spawn(async move {
            while !t.stopped.load(Ordering::SeqCst) {
                let w = t.ops.pump(20);
                if w > 0 {
                    let _ = tokio::time::timeout(Duration::from_millis(u64::from(w)), t.notify.notified()).await;
                } else {
                    tokio::task::yield_now().await;
                }
            }
            t.running.store(false, Ordering::SeqCst);
            let done = Arc::clone(&t.done);
            drop(t);
            *done.0.lock().unwrap_or_else(|e| e.into_inner()) = true;
            done.1.notify_all();
        });
    }

    pub fn stop(&self, wait: bool) {
        if !self.stopped.swap(true, Ordering::SeqCst) {
            self.notify.notify_one();
        }
        if wait {
            self.wait_for_stop();
        }
    }

    pub fn wait_for_stop(&self) {
        let mut finished = self.done.0.lock().unwrap_or_else(|e| e.into_inner());
        while !*finished {
            finished = self.done.1.wait(finished).unwrap_or_else(|e| e.into_inner());
        }
    }

    pub fn is_running(&self) -> bool {
        self.running.load(Ordering::SeqCst)
    }

    pub fn is_stopped(&self) -> bool {
        self.stopped.load(Ordering::SeqCst)
    }

    /// `SocketThreadSimple::Pump(wait)`: every op continued once, the finished dropped, then a wait on the notify
    /// for the time the pump gives (none for 0).
    pub fn pump(&self, wait: u32) {
        let w = self.ops.pump(wait);
        if w > 0 {
            let dur = Duration::from_millis(u64::from(w));
            let _ = runtime::block_on(async { tokio::time::timeout(dur, self.notify.notified()).await });
        }
    }

    pub fn single_threaded(&self) -> bool {
        self.single.load(Ordering::SeqCst)
    }
}

static API_SOCKETS: Mutex<Vec<(usize, Arc<EeWonApiSocketThread>)>> = Mutex::new(Vec::new());

fn api_sock(id: usize) -> Option<Arc<EeWonApiSocketThread>> {
    let list = API_SOCKETS.lock().unwrap_or_else(|e| e.into_inner());
    list.iter().find(|(k, _)| *k == id).map(|(_, v)| Arc::clone(v))
}

struct NativeApiSocketHost;

impl crate::apicore::ApiSocketHost for NativeApiSocketHost {
    fn new_socket(&self) -> usize {
        let t = EeWonApiSocketThread::new();
        let id = Arc::as_ptr(&t) as usize;
        API_SOCKETS.lock().unwrap_or_else(|e| e.into_inner()).push((id, t));
        id
    }
    fn delete(&self, id: usize) {
        if id != 0 {
            let mut list = API_SOCKETS.lock().unwrap_or_else(|e| e.into_inner());
            if let Some(pos) = list.iter().position(|(k, _)| *k == id) {
                let (_, t) = list.swap_remove(pos);
                drop(list);
                t.stop(true);
                drop(t);
            }
        }
    }
    fn set_single(&self, id: usize, on: bool) {
        if let Some(t) = api_sock(id) {
            t.single.store(on, Ordering::SeqCst);
        }
    }
    fn need_thread(&self, _id: usize) -> bool {
        true
    }
    fn start(&self, id: usize) {
        if let Some(t) = api_sock(id) {
            t.start();
        }
    }
    fn stop(&self, id: usize, wait: bool) {
        if let Some(t) = api_sock(id) {
            t.stop(wait);
        }
    }
    fn wait_for_stop(&self, id: usize) {
        if let Some(t) = api_sock(id) {
            t.wait_for_stop();
        }
    }
    fn purge(&self, id: usize) {
        if let Some(t) = api_sock(id) {
            t.ops.purge();
        }
    }
    fn pump(&self, id: usize, wait: u32) {
        if let Some(t) = api_sock(id) {
            t.pump(wait);
        }
    }
    fn add(&self, id: usize, op: OpHandle) {
        if let Some(t) = api_sock(id) {
            t.ops.add(op);
        }
    }
    fn remove(&self, id: usize, op: OpHandle) {
        if let Some(t) = api_sock(id) {
            t.ops.remove(op);
        }
    }
}

static API_SOCKET_HOST: NativeApiSocketHost = NativeApiSocketHost;

static API_SOCKET_HOOKS: crate::apicore::EeWonApiHooks = crate::apicore::EeWonApiHooks { host: &API_SOCKET_HOST };

/// The core's socket thread table (`WONAPICore`'s): the library's own socket thread, [`EeWonApiSocketThread`].
/// A socket thread set on a core with this table (`ee_won_api_set_socket_thread`) must be one it made.
pub fn ee_won_api_socket_hooks() -> &'static crate::apicore::EeWonApiHooks {
    &API_SOCKET_HOOKS
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::RefCell;
    use std::collections::BTreeMap;

    thread_local! {
        static LOG: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
        /// each op's status and the statuses its Continue returns
        static OPS: RefCell<BTreeMap<usize, (Status, Vec<Status>)>> = const { RefCell::new(BTreeMap::new()) };
    }

    fn log(s: String) {
        LOG.with(|l| l.borrow_mut().push(s));
    }
    fn take() -> Vec<String> {
        LOG.with(|l| std::mem::take(&mut *l.borrow_mut()))
    }
    fn op(id: usize, status: Status, script: &[Status]) {
        OPS.with(|o| o.borrow_mut().insert(id, (status, script.to_vec())));
    }

    struct FakeSocketOpHost;

    impl SocketOpHost for FakeSocketOpHost {
        fn status(&self, op: WonObj) -> Status {
            OPS.with(|o| o.borrow()[&op.addr()].0)
        }
        fn continue_op(&self, op: WonObj) -> Status {
            let id = op.addr();
            let s = OPS.with(|o| {
                let mut o = o.borrow_mut();
                let e = o.get_mut(&id).unwrap();
                if e.1.is_empty() {
                    WS_SUCCESS
                } else {
                    e.1.remove(0)
                }
            });
            log(format!("continue {id} {s}"));
            s
        }
        fn finish(&self, op: WonObj, s: Status) {
            let id = op.addr();
            OPS.with(|o| o.borrow_mut().get_mut(&id).unwrap().0 = s);
            log(format!("finish {id} {s}"));
        }
        fn set_in_thread(&self, op: WonObj, on: bool) {
            log(format!("in {} {}", op.addr(), on as u8));
        }
        fn add_ref(&self, op: WonObj) {
            log(format!("ref+ {}", op.addr()));
        }
        fn release(&self, op: WonObj) {
            log(format!("ref- {}", op.addr()));
        }
        fn kill(&self, op: WonObj) {
            log(format!("kill {}", op.addr()));
        }
    }

    static HOOKS: FakeSocketOpHost = FakeSocketOpHost;

    #[test]
    fn pump_continues_in_address_order_and_drops_the_finished() {
        let t = EeWonSocketThread::new(&HOOKS);
        op(20, WS_PENDING, &[WS_TIMED_OUT, WS_SUCCESS]);
        op(10, WS_PENDING, &[WS_TIMED_OUT]);
        op(30, WS_SUCCESS, &[]);
        t.add(20);
        t.add(20);
        t.add(10);
        t.add(30);
        assert_eq!(take(), ["ref+ 20", "in 20 1", "in 20 1", "ref+ 10", "in 10 1", "ref+ 30", "in 30 1"]);
        assert_eq!(t.pump(1000), 20);
        assert_eq!(take(), ["continue 10 100001", "continue 20 100001", "in 30 0", "ref- 30"]);
        assert_eq!(t.pump(5), 5);
        assert_eq!(
            take(),
            [
                "continue 10 0",
                "in 10 0",
                "finish 10 0",
                "in 10 0",
                "ref- 10",
                "continue 20 0",
                "in 20 0",
                "finish 20 0",
                "in 20 0",
                "ref- 20"
            ]
        );
        assert!(t.is_empty());
    }

    #[test]
    fn remove_purge_and_drop() {
        let t = EeWonSocketThread::new(&HOOKS);
        op(1, WS_PENDING, &[]);
        op(2, WS_PENDING, &[]);
        t.add(1);
        t.add(2);
        take();
        t.remove(1);
        t.remove(1);
        assert_eq!(take(), ["in 1 0", "ref- 1", "in 1 0"]);
        t.purge();
        assert_eq!(take(), ["kill 2", "ref- 2"]);
        t.add(1);
        take();
        drop(t);
        assert_eq!(take(), ["kill 1", "ref- 1"]);
    }

    #[test]
    fn the_api_socket_thread_starts_pumps_stops_and_is_deleted() {
        let h = API_SOCKET_HOOKS.host;
        let t = h.new_socket();
        assert!(!api_sock(t).unwrap().single_threaded());
        h.set_single(t, true);
        assert!(api_sock(t).unwrap().single_threaded());
        assert!(h.need_thread(t));
        assert!(!api_sock(t).unwrap().is_running());
        h.start(t);
        assert!(api_sock(t).unwrap().is_running());
        h.pump(t, 0);
        h.purge(t);
        h.stop(t, true);
        assert!(!api_sock(t).unwrap().is_running());
        assert!(api_sock(t).unwrap().is_stopped());
        h.wait_for_stop(t);
        assert_eq!(api_sock(t).unwrap().ops.len(), 0);
        h.delete(t);
        h.delete(0);
    }
}
