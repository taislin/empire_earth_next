//! Lobby network core, timer and pump lifecycle. The owner stops the workers
//! and releases the socket thread. A weak registration lets operation callbacks
//! acquire the core without holding the registration lock during delivery.

use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};
use std::sync::{Arc, Condvar, Mutex, Weak};
use std::time::Duration;

use tokio::sync::Notify;

use crate::asyncop::OpHandle;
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
static INSTANCE: Mutex<Weak<EeWonApiCore>> = Mutex::new(Weak::new());
/// `mHaveWrittenVersion`: the version file is written once per run.
static WROTE_VERSION: AtomicBool = AtomicBool::new(false);

/// The core (`WONAPICore`'s members).
/// Drop order matches the original destructor: the pump task, the timer, the container.
pub struct EeWonApiCore {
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
    fn startup(self: &Arc<Self>) {
        if self.started.swap(true, Ordering::AcqRel) {
            return;
        }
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

    fn start_pump_task(self: &Arc<Self>) {
        if self.pump_running.swap(true, Ordering::SeqCst) {
            return;
        }
        self.pump_stopped.store(false, Ordering::SeqCst);
        {
            let mut done = self.pump_done.0.lock().unwrap_or_else(|e| e.into_inner());
            *done = false;
        }
        let c = Arc::clone(self);
        let container_notify = self.container.notifier();
        runtime::spawn(async move {
            loop {
                let step = {
                    if c.pump_stopped.load(Ordering::SeqCst) {
                        2
                    } else if c.threads.load(Ordering::Acquire) {
                        u8::from(c.container.is_empty())
                    } else {
                        c.pump(20, 0);
                        0
                    }
                };
                if step == 2 {
                    break;
                }
                if step == 1 {
                    let _ = tokio::time::timeout(Duration::from_millis(20), async {
                        tokio::select! {
                            _ = c.pump_notify.notified() => {}
                            _ = container_notify.notified() => {}
                        }
                    })
                    .await;
                }
                if c.pump_stopped.load(Ordering::SeqCst) {
                    break;
                }
                if c.threads.load(Ordering::Acquire) {
                    c.container.pump(0, 0);
                }
            }
            let mut done = c.pump_done.0.lock().unwrap_or_else(|e| e.into_inner());
            c.pump_running.store(false, Ordering::SeqCst);
            *done = true;
            c.pump_done.1.notify_all();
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
        if !self.started.swap(false, Ordering::AcqRel) {
            return;
        }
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

fn instance() -> Option<Arc<EeWonApiCore>> {
    INSTANCE.lock().unwrap_or_else(|e| e.into_inner()).upgrade()
}

/// The lobby owns shutdown. The pump and global operations hold short-lived
/// shares of the core, never the owner, so teardown can always stop the pump.
pub struct ApiOwner(Arc<EeWonApiCore>);

impl ApiOwner {
    pub fn new(hooks: &'static EeWonApiHooks) -> Self {
        let core = crate::cppcore::bound_core();
        let c = Arc::new(EeWonApiCore {
            hooks,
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
        *INSTANCE.lock().unwrap_or_else(|e| e.into_inner()) = Arc::downgrade(&c);
        crate::hostnative::ee_won_api_set_file_directory(&[]);
        crate::ffi_net::ee_won_socket_start();
        Self(c)
    }

    pub fn startup(&self) {
        self.0.startup();
    }
    pub fn shutdown(&self) {
        self.0.shutdown();
    }

    pub fn set_pump_thread(&self, on: bool) {
        if !self.0.is_started() {
            self.0.pump_thread_on.store(on, Ordering::Release);
        }
    }

    pub fn set_socket_and_timer_threads(&self, on: bool) {
        if !self.0.is_started() {
            self.0.threads.store(on, Ordering::Release);
        }
    }

    pub fn pump(&self, milliseconds: u32, max_ops: i32) {
        self.0.pump(milliseconds, max_ops);
    }
}

impl Drop for ApiOwner {
    fn drop(&mut self) {
        self.shutdown();
        let core = &self.0;
        let socket = core.socket.swap(0, Ordering::AcqRel);
        if socket != 0 {
            core.hooks.host.delete(socket);
        }
        crate::ffi_net::ee_won_socket_stop();
        let mut current = INSTANCE.lock().unwrap_or_else(|e| e.into_inner());
        if current.ptr_eq(&Arc::downgrade(core)) {
            *current = Weak::new();
            drop(current);
            crate::hostnative::ee_won_api_set_file_directory(&[]);
        }
    }
}

/// `SetSocketThread(thread)`: before start-up the old one deleted and this one kept; after, this one deleted.
pub fn ee_won_api_set_socket_thread(owner: &ApiOwner, thread: usize) {
    let c = &owner.0;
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
    instance().is_some_and(|c| c.is_started())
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
