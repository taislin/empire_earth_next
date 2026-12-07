//! WONAPICore as a Rust object (R6 WONLobby round 12; WONAPI.cpp, 0x2f2750..0x2f2f3f, deleted): the start-up and
//! shutdown of the WON library's threads, its op queue and timer, the pump and the settings. The core holds the op
//! container and the timer thread (thread.rs) and runs its own pump thread; the socket thread stays a C++
//! `SocketThread*` the game may replace (`WONAPICoreEx::SetSocketThread`), reached through [`EeWonApiHooks`]
//! (its virtual calls, its deletion and the default `new SocketThreadSimple`). An op crosses as its `RefCount*`. The C++ class is a shim keeping the
//! vtable (`~WONAPICore`, `Startup`, `Shutdown`) and the static calls the ops make.

use std::ffi::c_void;
use std::ptr::null_mut;
use std::sync::atomic::{AtomicBool, AtomicPtr, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::Duration;

use tokio::sync::Notify;

use crate::asyncop::OpHandle;
use crate::rc::WonObj;
use crate::runtime;
use crate::thread::{EeWonOpContainer, EeWonTimerThread};

/// The core's socket thread host (`SocketThread*` operations).
pub trait ApiSocketHost: Send + Sync {
    /// `new SocketThreadSimple`
    fn new_socket(&self) -> usize;
    /// `delete thread` (virtual)
    fn delete(&self, thread: usize);
    /// `SetSingleThreaded(on)`
    fn set_single(&self, thread: usize, on: bool);
    /// `NeedThread()`
    fn need_thread(&self, thread: usize) -> bool;
    /// `Start()`
    fn start(&self, thread: usize);
    /// `Stop(wait)`
    fn stop(&self, thread: usize, wait: bool);
    /// `WaitForStop()`
    fn wait_for_stop(&self, thread: usize);
    /// `PurgeOps()`
    fn purge(&self, thread: usize);
    /// `Pump(wait)`
    fn pump(&self, thread: usize, wait: u32);
    /// `AddSocketOp(op)`
    fn add(&self, thread: usize, op: OpHandle);
    /// `RemoveSocketOp(op)`
    fn remove(&self, thread: usize, op: OpHandle);
}

/// The socket thread hooks of the core.
#[derive(Clone, Copy)]
pub struct EeWonApiHooks {
    pub host: &'static dyn ApiSocketHost,
}

/// The library's one core (`WONAPICore::mInstance`).
static INSTANCE: AtomicPtr<EeWonApiCore> = AtomicPtr::new(null_mut());
/// `mHaveWrittenVersion`: the version file is written once per run.
static WROTE_VERSION: AtomicBool = AtomicBool::new(false);

/// The core (`WONAPICore`'s members).
/// Drop order matches the original destructor: the pump task, the timer, the container.
pub struct EeWonApiCore {
    cpp: WonObj,
    hooks: &'static EeWonApiHooks,
    pump_stopped: AtomicBool,
    pump_running: AtomicBool,
    pump_notify: Arc<Notify>,
    pump_done: (Mutex<bool>, Condvar),
    timer: Box<EeWonTimerThread>,
    container: EeWonOpContainer,
    socket: AtomicUsize,
    started: AtomicBool,
    threads: AtomicBool,
    pump_thread_on: AtomicBool,
    version: Vec<u8>,
}

impl EeWonApiCore {
    fn socket(&self) -> usize {
        self.socket.load(Ordering::Acquire)
    }
    fn is_started(&self) -> bool {
        self.started.load(Ordering::Acquire)
    }

    /// `WriteVersion`: once per run, `_wonapiversion.txt` in the WON directory rewritten with the version, only
    /// when the file exists.
    fn write_version(&self) {
        if WROTE_VERSION.swap(true, Ordering::AcqRel) {
            return;
        }
        let mut path = crate::hostnative::file_directory();
        path.extend_from_slice(b"_wonapiversion.txt");
        let Some(file) = crate::cfile::CFile::open_bytes(&path, c"r") else {
            return;
        };
        drop(file);
        if let Some(mut file) = crate::cfile::CFile::open_bytes(&path, c"w") {
            // `fprintf(file, "%s\n", version)`
            file.write(&[&self.version[..], b"\n"].concat());
        }
    }

    /// `Startup`
    fn startup(&self) {
        if self.is_started() {
            return;
        }
        self.started.store(true, Ordering::Release);
        self.write_version();
        if self.socket() == 0 {
            let t = self.hooks.host.new_socket();
            self.socket.store(t, Ordering::Release);
        }
        let threads = self.threads.load(Ordering::Acquire);
        self.hooks.host.set_single(self.socket(), !threads);
        if threads {
            if self.hooks.host.need_thread(self.socket()) {
                self.hooks.host.start(self.socket());
            }
            self.timer.start();
        }
        if self.pump_thread_on.load(Ordering::Acquire) {
            self.start_pump_task();
        }
    }

    fn start_pump_task(&self) {
        if self.pump_running.swap(true, Ordering::SeqCst) {
            return;
        }
        self.pump_stopped.store(false, Ordering::SeqCst);
        {
            let mut done = self.pump_done.0.lock().unwrap_or_else(|e| e.into_inner());
            *done = false;
        }
        let ptr = self as *const EeWonApiCore as usize;
        let pump_notify = Arc::clone(&self.pump_notify);
        let container_notify = self.container.notifier();
        let with_core_ref = move |f: fn(&EeWonApiCore) -> u8| -> u8 {
            // SAFETY: `ee_won_api_free` calls `shutdown()` which waits for `pump_done` before freeing the core.
            // The borrow never crosses an `.await`.
            f(unsafe { &*(ptr as *const EeWonApiCore) })
        };
        runtime::spawn(async move {
            loop {
                let step = with_core_ref(|c| {
                    if c.pump_stopped.load(Ordering::SeqCst) {
                        2
                    } else if c.threads.load(Ordering::Acquire) {
                        u8::from(c.container.is_empty())
                    } else {
                        c.pump(20, 0);
                        0
                    }
                });
                if step == 2 {
                    break;
                }
                if step == 1 {
                    let _ = tokio::time::timeout(Duration::from_millis(20), async {
                        tokio::select! {
                            _ = pump_notify.notified() => {}
                            _ = container_notify.notified() => {}
                        }
                    })
                    .await;
                }
                let stop = with_core_ref(|c| {
                    if c.pump_stopped.load(Ordering::SeqCst) {
                        1
                    } else {
                        if c.threads.load(Ordering::Acquire) {
                            c.container.pump(0, 0);
                        }
                        0
                    }
                });
                if stop != 0 {
                    break;
                }
            }
            with_core_ref(|c| {
                c.pump_running.store(false, Ordering::SeqCst);
                let mut done = c.pump_done.0.lock().unwrap_or_else(|e| e.into_inner());
                *done = true;
                c.pump_done.1.notify_all();
                0
            });
        });
    }

    fn wait_pump_stop(&self) {
        let mut finished = self.pump_done.0.lock().unwrap_or_else(|e| e.into_inner());
        while !*finished {
            finished = self.pump_done.1.wait(finished).unwrap_or_else(|e| e.into_inner());
        }
    }

    /// `Shutdown`
    fn shutdown(&self) {
        if !self.is_started() {
            return;
        }
        self.started.store(false, Ordering::Release);
        if !self.pump_stopped.swap(true, Ordering::SeqCst) {
            self.pump_notify.notify_one();
        }
        self.timer.stop(false);
        self.hooks.host.stop(self.socket(), false);
        self.wait_pump_stop();
        self.timer.wait_for_stop();
        self.hooks.host.wait_for_stop(self.socket());
        self.timer.purge();
        self.hooks.host.purge(self.socket());
        self.container.purge();
    }

    /// `Pump(milliseconds, maxOps)`: queued ops started and completed for that long; without the core's own
    /// threads the socket and timer ops pumped here too.
    fn pump(&self, milliseconds: u32, max_ops: i32) {
        let start = crate::ffi_net::ee_won_tick();
        let mut elapsed: u32 = 0;
        loop {
            let mut wait = milliseconds.wrapping_sub(elapsed);
            if self.threads.load(Ordering::Acquire) {
                self.container.pump(wait, max_ops);
            } else {
                let timer_wait = self.timer.wait_time();
                if timer_wait < wait {
                    wait = timer_wait;
                }
                self.hooks.host.pump(self.socket(), wait);
                self.timer.pump();
                self.container.pump(0, max_ops);
            }
            elapsed = crate::ffi_net::ee_won_tick().wrapping_sub(start);
            if elapsed >= milliseconds {
                break;
            }
        }
    }
}

fn instance<'a>() -> Option<&'a EeWonApiCore> {
    // SAFETY: the instance lives until its core's destructor clears it
    unsafe { INSTANCE.load(Ordering::Acquire).as_ref() }
}

// ---- the C ABI

/// `WONAPICore(name)` (`Init`): the version "wonapi121401", socket and timer tasks on, no pump task, no socket
/// task yet; the WON directory cleared; Winsock started. It becomes the instance.
///
/// # Safety
/// `cpp` is the C++ core; `core` and `hooks` static tables.
pub unsafe fn ee_won_api_new(
    cpp: *mut c_void,
    core: *const crate::cppcore::EeWonCoreHooks,
    hooks: *const EeWonApiHooks,
) -> *mut EeWonApiCore {
    crate::cppcore::bind(core);
    let c = Box::new(EeWonApiCore {
        cpp: WonObj::of(cpp),
        // SAFETY: a static table
        hooks: unsafe { &*hooks },
        pump_stopped: AtomicBool::new(true),
        pump_running: AtomicBool::new(false),
        pump_notify: Arc::new(Notify::new()),
        pump_done: (Mutex::new(true), Condvar::new()),
        timer: EeWonTimerThread::new_native(core),
        container: EeWonOpContainer::new_native(core),
        socket: AtomicUsize::new(0),
        started: AtomicBool::new(false),
        threads: AtomicBool::new(true),
        pump_thread_on: AtomicBool::new(false),
        version: b"wonapi121401".to_vec(),
    });
    let raw = Box::into_raw(c);
    INSTANCE.store(raw, Ordering::Release);
    // SAFETY: NULL clears it
    unsafe { crate::hostnative::ee_won_api_set_file_directory(std::ptr::null(), 0) };
    crate::ffi_net::ee_won_socket_start();
    raw
}

/// `~WONAPICore`: shut down, the socket thread deleted, Winsock stopped, no instance, the WON directory cleared.
///
/// # Safety
/// `c` came from `ee_won_api_new`, freed once.
pub unsafe fn ee_won_api_free(c: *mut EeWonApiCore) {
    if c.is_null() {
        return;
    }
    // SAFETY: the caller's contract
    let core = unsafe { &*c };
    core.shutdown();
    let s = core.socket.swap(0, Ordering::AcqRel);
    if s != 0 {
        core.hooks.host.delete(s);
    }
    crate::ffi_net::ee_won_socket_stop();
    let _ = INSTANCE.compare_exchange(c, null_mut(), Ordering::AcqRel, Ordering::Acquire);
    // SAFETY: as above
    unsafe { crate::hostnative::ee_won_api_set_file_directory(std::ptr::null(), 0) };
    // SAFETY: the box; the threads stopped; drop order frees pump, timer, container
    drop(unsafe { Box::from_raw(c) });
}

fn with_core<R>(c: *const EeWonApiCore, f: impl FnOnce(&EeWonApiCore) -> R) -> Option<R> {
    // SAFETY: a live core from ee_won_api_new (the C++ shim's)
    unsafe { c.as_ref() }.map(f)
}

/// `Startup()`: once; the version file, the socket thread (a `SocketThreadSimple` unless one was set) single-threaded
/// or started with the timer thread, the pump thread when asked for.
///
/// # Safety
/// `c` is a live core.
pub unsafe fn ee_won_api_startup(c: *const EeWonApiCore) {
    with_core(c, EeWonApiCore::startup);
}

/// `Shutdown()`: the pump, timer and socket threads stopped and waited for, every op they or the queue hold killed.
///
/// # Safety
/// `c` is a live core.
pub unsafe fn ee_won_api_shutdown(c: *const EeWonApiCore) {
    with_core(c, EeWonApiCore::shutdown);
}

/// `Pump(milliseconds, maxOps)`.
pub fn ee_won_api_pump(c: &EeWonApiCore, milliseconds: u32, max_ops: i32) {
    c.pump(milliseconds, max_ops);
}

/// The setters of `WONAPICoreEx`, each only before start-up: 0 `SetDoPumpThread`, 1 `SetDoSocketAndTimerThreads`.
///
/// # Safety
/// `c` is a live core.
pub unsafe fn ee_won_api_set(c: *const EeWonApiCore, which: i32, on: bool) {
    with_core(c, |x| {
        if !x.is_started() {
            if which == 0 { &x.pump_thread_on } else { &x.threads }.store(on, Ordering::Release);
        }
    });
}

/// `SetSocketThread(thread)`: before start-up the old one deleted and this one kept; after, this one deleted.
pub fn ee_won_api_set_socket_thread(c: &EeWonApiCore, thread: usize) {
    let delete = |t: usize| {
        if t != 0 {
            c.hooks.host.delete(t);
        }
    };
    if c.is_started() {
        delete(thread);
    } else {
        delete(c.socket.swap(thread, Ordering::AcqRel));
    }
}

/// `IsStarted()`: a core exists and is started.
pub fn ee_won_api_is_started() -> bool {
    instance().is_some_and(EeWonApiCore::is_started)
}

/// `GetInstance()`: the C++ core (NULL for none).
pub fn ee_won_api_instance() -> *mut c_void {
    instance().map_or(null_mut(), |c| c.cpp.ptr())
}

/// `QueueOp(op)`: started, into the queue; not started, only a finished op; no core, nothing.
pub fn ee_won_api_queue_op(op: *mut c_void) {
    let Some(c) = instance() else { return };
    if c.is_started() || crate::cppcore::op(op).is_some_and(|o| o.status() != crate::status::WS_PENDING) {
        c.container.queue(op as OpHandle);
    }
}

/// `AddTimerOp(op, timeout)`: started, to the timer thread (a reference held while it waits); else killed.
pub fn ee_won_api_add_timer_op(op: *mut c_void, timeout: u32) {
    match instance().filter(|c| c.is_started()) {
        Some(c) => {
            crate::cppcore::ref_add(op);
            if c.timer.add(op as OpHandle, timeout) {
                crate::cppcore::ref_release(op);
            }
        }
        None => {
            if let Some(o) = crate::cppcore::op(op) {
                o.kill(true);
            }
        }
    }
}

/// `RemoveTimerOp(op)`: started, taken back from the timer thread (its reference given back).
pub fn ee_won_api_remove_timer_op(op: *mut c_void) {
    if let Some(c) = instance().filter(|c| c.is_started()) {
        if c.timer.remove(op as OpHandle) {
            crate::cppcore::ref_release(op);
        }
    }
}

/// `AddToSocketThread(op)` / `RemoveFromSocketThread(op)` (`add`): started, to (from) the socket thread; an op added
/// to no started core is killed. `op` is the `SocketOp*`.
pub fn ee_won_api_socket_op(op: *mut c_void, add: bool) {
    match instance().filter(|c| c.is_started()) {
        Some(c) => {
            if add {
                c.hooks.host.add(c.socket(), op as OpHandle);
            } else {
                c.hooks.host.remove(c.socket(), op as OpHandle);
            }
        }
        None if add => {
            if let Some(o) = crate::cppcore::op(op) {
                o.kill(true);
            }
        }
        None => {}
    }
}

#[cfg(test)]
#[path = "apicore_tests.rs"]
mod tests;
