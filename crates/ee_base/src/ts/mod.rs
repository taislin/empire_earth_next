//! The Low-Level Engine's Thread System whole in Rust (`src/Low-Level Engine/Thread System` before; LLE lane round 3):
//! the recursive critical section, the event, the read/write lock, the thread object with its two message queues,
//! the scheduler's thread registry and window-event pump, and `TSInitialize`'s main-thread registration.
//!
//! The scheduler registers existing threads and starts Rust workers. The golden checks the order and arguments
//! of platform calls, including lock creation and thread publication.
//!
//! Every function takes a [`Host`]: the platform layer and the Error System in the game ([`PlatHost`]), a recorded
//! trace in the golden (`golden_ts.txt`, from `tests/thread/ts_golden.cpp`; `golden.rs` replays it).

#[cfg(test)]
#[path = "golden_tests.rs"]
mod golden;
pub mod held;

use std::collections::VecDeque;
use std::ffi::c_void;
use std::sync::atomic::{AtomicBool, AtomicI32, AtomicPtr, AtomicU32, Ordering::Relaxed};
use std::sync::{Arc, Mutex};

use crate::plat_sys::thread::imp as sys;

/// The Thread System's results (lle/LowLevelEngineCore.h).
pub const EE_TS_OK: i32 = 0;
pub const EE_TS_NATIVE_ERROR: i32 = 1;
pub const EE_TS_NOT_SUSPENDED: i32 = 2;
pub const EE_TS_NOT_FOUND: i32 = 3;
pub const EE_TS_TIMEOUT: i32 = 0x11;
/// `PLAT_WAIT_*` (platform/PlatThread.h).
pub const EE_TS_WAIT_INFINITE: u32 = 0xFFFF_FFFF;
pub const EE_TS_WAIT_TIMEOUT: i32 = -1;
pub const EE_TS_WAIT_FAILED: i32 = -2;
const WAIT_MAX: usize = 64;
const PRIORITY_ERROR: i32 = 0x7FFF_FFFF;

/// A window-event pump (`TSThread::SetEventPump`): true when it dispatched an event.
pub type EeTsPump = Option<fn() -> bool>;
/// Rust-ABI thread procedure for Rust-owned threads.
pub type EeTsRustThreadFn = unsafe fn(*mut c_void) -> u32;

/// What the Thread System calls: the platform layer (`platform/PlatThread.h`, `PlatSleep`), the Error System's
/// `ESRecordNativeError` and `ESVerify`, and a window-event pump. Handles are opaque pointers.
pub trait Host {
    fn current_thread_id(&self) -> u32;
    fn last_error(&self) -> u32;
    /// `ESRecordNativeError` (the original then called `ESGetNativeError` and dropped its result).
    fn record_native(&self, error: u32);
    /// `ESVerify` (`line` 0: the original's `ESVERIFY`, which reported `__LINE__`).
    fn verify(&self, line: u32, expression: &str);
    fn mutex_create(&self) -> *mut c_void;
    fn mutex_destroy(&self, mutex: *mut c_void);
    fn mutex_lock(&self, mutex: *mut c_void);
    fn mutex_unlock(&self, mutex: *mut c_void);
    fn mutex_try_lock(&self, mutex: *mut c_void) -> bool;
    fn event_create(&self, manual: bool, set: bool) -> *mut c_void;
    fn event_destroy(&self, event: *mut c_void);
    fn event_set(&self, event: *mut c_void) -> bool;
    fn event_reset(&self, event: *mut c_void) -> bool;
    fn event_wait(&self, event: *mut c_void, timeout: u32) -> i32;
    fn event_wait_any(&self, events: &[*mut c_void], timeout: u32) -> i32;
    /// `PlatThreadCreate` with the thread procedure [`ee_ts_thread_main`] and `thread` as its parameter.
    fn thread_create(&self, thread: *mut c_void, stack: u32, suspended: bool, id: &mut u32) -> *mut c_void;
    fn thread_open_current(&self) -> *mut c_void;
    fn thread_close(&self, thread: *mut c_void);
    fn thread_exit_code(&self, thread: *mut c_void, code: &mut u32) -> bool;
    fn thread_priority(&self, thread: *mut c_void) -> i32;
    fn thread_set_priority(&self, thread: *mut c_void, priority: i32) -> bool;
    fn thread_suspend(&self, thread: *mut c_void) -> u32;
    fn thread_resume(&self, thread: *mut c_void) -> u32;
    fn thread_terminate(&self, thread: *mut c_void) -> bool;
    fn sleep(&self, milliseconds: u32);
    /// Calls the window-event pump once.
    fn pump(&self, pump: fn() -> bool) -> bool;
}

/// The game's host: the platform layer and the Error System.
pub struct PlatHost;

// SAFETY (every call below): the platform layer's functions on the handles it created, as the C++ called them.
#[allow(clippy::not_unsafe_ptr_arg_deref)]
impl Host for PlatHost {
    fn current_thread_id(&self) -> u32 {
        sys::current_thread_id()
    }
    fn last_error(&self) -> u32 {
        crate::plat_sys::thread::last_error()
    }
    fn record_native(&self, error: u32) {
        crate::error::ee_error_record_native(error);
    }
    fn verify(&self, line: u32, expression: &str) {
        crate::error::verify("crates/ee_base/src/ts/mod.rs", line, expression);
    }
    fn mutex_create(&self) -> *mut c_void {
        sys::mutex_create().cast()
    }
    fn mutex_destroy(&self, mutex: *mut c_void) {
        unsafe { sys::PlatMutexDestroy(mutex.cast()) }
    }
    fn mutex_lock(&self, mutex: *mut c_void) {
        unsafe { sys::PlatMutexLock(mutex.cast()) }
    }
    fn mutex_unlock(&self, mutex: *mut c_void) {
        unsafe { sys::PlatMutexUnlock(mutex.cast()) }
    }
    #[allow(unused_unsafe)]
    fn mutex_try_lock(&self, mutex: *mut c_void) -> bool {
        unsafe { sys::mutex_try_lock(mutex.cast()) }
    }
    fn event_create(&self, manual: bool, set: bool) -> *mut c_void {
        sys::event_create(manual, set).cast()
    }
    fn event_destroy(&self, event: *mut c_void) {
        sys::event_destroy(event.cast())
    }
    fn event_set(&self, event: *mut c_void) -> bool {
        sys::event_set(event.cast())
    }
    fn event_reset(&self, event: *mut c_void) -> bool {
        sys::event_reset(event.cast())
    }
    fn event_wait(&self, event: *mut c_void, timeout: u32) -> i32 {
        sys::event_wait(event.cast(), timeout)
    }
    fn event_wait_any(&self, events: &[*mut c_void], timeout: u32) -> i32 {
        let mut typed: [*mut sys::PlatEvent; WAIT_MAX] = [std::ptr::null_mut(); WAIT_MAX];
        let n = events.len().min(WAIT_MAX);
        for (dst, &src) in typed[..n].iter_mut().zip(events[..n].iter()) {
            *dst = src.cast();
        }
        sys::event_wait_any(&typed[..n], timeout)
    }
    fn thread_create(&self, thread: *mut c_void, stack: u32, suspended: bool, id: &mut u32) -> *mut c_void {
        sys::thread_create(ee_ts_thread_main, thread, stack, suspended, id).cast()
    }
    fn thread_open_current(&self) -> *mut c_void {
        sys::thread_open_current().cast()
    }
    fn thread_close(&self, thread: *mut c_void) {
        sys::thread_close(thread.cast())
    }
    fn thread_exit_code(&self, thread: *mut c_void, code: &mut u32) -> bool {
        sys::thread_exit_code(thread.cast(), code)
    }
    fn thread_priority(&self, thread: *mut c_void) -> i32 {
        sys::thread_priority(thread.cast())
    }
    fn thread_set_priority(&self, thread: *mut c_void, priority: i32) -> bool {
        sys::thread_set_priority(thread.cast(), priority)
    }
    fn thread_suspend(&self, thread: *mut c_void) -> u32 {
        sys::thread_suspend(thread.cast())
    }
    fn thread_resume(&self, thread: *mut c_void) -> u32 {
        sys::thread_resume(thread.cast())
    }
    fn thread_terminate(&self, thread: *mut c_void) -> bool {
        sys::thread_terminate(thread.cast())
    }
    fn sleep(&self, milliseconds: u32) {
        crate::plat_core::time::PlatSleep(milliseconds)
    }
    fn pump(&self, pump: fn() -> bool) -> bool {
        pump()
    }
}

/// Records the platform's last error (`ESRecordNativeError(PlatGetLastError())`) -> `EE_TS_NATIVE_ERROR`.
fn native(host: &impl Host) -> i32 {
    host.record_native(host.last_error());
    EE_TS_NATIVE_ERROR
}

// ------------------------------------------------------------------------------------------- TSCriticalSection

/// `TSCriticalSection`: a recursive platform mutex with its owner and recursion count (written under the lock).
#[derive(Debug)]
pub struct EeTsSection {
    mutex: AtomicPtr<c_void>,
    owner: AtomicU32,
    count: AtomicU32,
}

impl EeTsSection {
    pub fn new(host: &impl Host) -> Self {
        let mutex = host.mutex_create();
        if mutex.is_null() {
            host.verify(0, "this->mSection != NULL");
        }
        EeTsSection { mutex: AtomicPtr::new(mutex), owner: AtomicU32::new(0), count: AtomicU32::new(0) }
    }
    pub fn destroy(self, host: &impl Host) {
        self.destroy_handle(host);
    }
    fn destroy_handle(&self, host: &impl Host) {
        host.mutex_destroy(self.mutex.load(Relaxed));
    }
    fn entered(&self, host: &impl Host) {
        if self.count.fetch_add(1, Relaxed).wrapping_add(1) == 1 {
            self.owner.store(host.current_thread_id(), Relaxed);
        }
    }
    pub fn enter(&self, host: &impl Host) {
        host.mutex_lock(self.mutex.load(Relaxed));
        self.entered(host);
    }
    pub fn leave(&self, host: &impl Host) {
        if self.count.fetch_sub(1, Relaxed).wrapping_sub(1) == 0 {
            self.owner.store(0, Relaxed);
        }
        host.mutex_unlock(self.mutex.load(Relaxed));
    }
    /// Enters only if no other thread holds the section (the harness's UI fixture).
    pub fn try_enter(&self, host: &impl Host) -> bool {
        if !host.mutex_try_lock(self.mutex.load(Relaxed)) {
            return false;
        }
        self.entered(host);
        true
    }
    /// (mutex, owner, count)
    pub fn state(&self) -> (*mut c_void, u32, u32) {
        (self.mutex.load(Relaxed), self.owner.load(Relaxed), self.count.load(Relaxed))
    }
}

// ------------------------------------------------------------------------------------------------- TSEvent

/// `TSEvent`: a platform event (manual or automatic reset).
pub struct EeTsEvent {
    handle: AtomicPtr<c_void>,
    manual: bool,
}

impl EeTsEvent {
    /// `TSScheduler::CreateEvent` -> the event, or the error (the native error recorded).
    pub fn create(host: &impl Host, manual: bool) -> Result<Box<Self>, i32> {
        let handle = host.event_create(manual, false);
        if handle.is_null() {
            return Err(native(host));
        }
        Ok(Box::new(EeTsEvent { handle: AtomicPtr::new(handle), manual }))
    }
    #[allow(clippy::boxed_local)]
    pub fn destroy(self: Box<Self>, host: &impl Host) {
        host.event_destroy(self.handle.load(Relaxed));
    }
    pub fn handle(&self) -> *mut c_void {
        self.handle.load(Relaxed)
    }
    pub fn is_manual(&self) -> bool {
        self.manual
    }
    pub fn set(&self, host: &impl Host) -> i32 {
        if host.event_set(self.handle.load(Relaxed)) {
            EE_TS_OK
        } else {
            native(host)
        }
    }
    pub fn clear(&self, host: &impl Host) -> i32 {
        if host.event_reset(self.handle.load(Relaxed)) {
            EE_TS_OK
        } else {
            native(host)
        }
    }
    /// `EE_TS_TIMEOUT` on time-out.
    pub fn wait(&self, host: &impl Host, timeout: u32) -> i32 {
        match host.event_wait(self.handle.load(Relaxed), timeout) {
            EE_TS_WAIT_TIMEOUT => EE_TS_TIMEOUT,
            EE_TS_WAIT_FAILED => native(host),
            _ => EE_TS_OK,
        }
    }
    /// `TSEvent::WaitAny` -> the index of the event that was set, `EE_TS_WAIT_TIMEOUT` or `EE_TS_WAIT_FAILED`.
    pub fn wait_any(host: &impl Host, events: &[&EeTsEvent], timeout: u32) -> i32 {
        if events.len() > WAIT_MAX {
            return EE_TS_WAIT_FAILED;
        }
        let handles: Vec<*mut c_void> = events.iter().map(|e| e.handle.load(Relaxed)).collect();
        host.event_wait_any(&handles, timeout)
    }
}

// ----------------------------------------------------------------------------------------- TSReadWriteLock

/// `TSReadWriteLock`: a writer section, an automatic-reset "no readers" event and a manual-reset "reading" event.
pub struct EeTsLock {
    write: EeTsSection,
    no_readers: Box<EeTsEvent>,
    reading: Box<EeTsEvent>,
    readers: AtomicI32,
}

impl EeTsLock {
    /// `TSScheduler::CreateReadWriteLock`: the parts made so far are destroyed when one fails.
    pub fn create(host: &impl Host) -> Result<Box<Self>, i32> {
        let write = EeTsSection::new(host);
        let no_readers = match EeTsEvent::create(host, false) {
            Ok(e) => e,
            Err(r) => {
                write.destroy(host);
                return Err(r);
            }
        };
        let reading = match EeTsEvent::create(host, true) {
            Ok(e) => e,
            Err(r) => {
                write.destroy(host);
                no_readers.destroy(host);
                return Err(r);
            }
        };
        no_readers.set(host);
        reading.clear(host);
        Ok(Box::new(EeTsLock { write, no_readers, reading, readers: AtomicI32::new(0) }))
    }
    #[allow(clippy::boxed_local)]
    pub fn destroy(self: Box<Self>, host: &impl Host) {
        let lock = *self;
        lock.write.destroy(host);
        lock.no_readers.destroy(host);
        lock.reading.destroy(host);
    }
    pub fn read_count(&self) -> i32 {
        self.readers.load(Relaxed)
    }
    /// The first reader waits until no writer holds the lock and opens reading; every reader waits for reading.
    pub fn read_lock(&self, host: &impl Host) {
        if self.readers.fetch_add(1, Relaxed).wrapping_add(1) == 1 {
            self.no_readers.wait(host, EE_TS_WAIT_INFINITE);
            self.reading.set(host);
        }
        self.reading.wait(host, EE_TS_WAIT_INFINITE);
        held::note(std::ptr::from_ref(self) as usize, 1, 0);
    }
    /// The last reader closes reading and lets writers in.
    pub fn read_unlock(&self, host: &impl Host) {
        held::note(std::ptr::from_ref(self) as usize, -1, 0);
        if self.readers.fetch_sub(1, Relaxed).wrapping_sub(1) == 0 {
            self.reading.clear(host);
            self.no_readers.set(host);
        }
    }
    pub fn write_lock(&self, host: &impl Host) {
        self.write.enter(host);
        self.no_readers.wait(host, EE_TS_WAIT_INFINITE);
        held::note(std::ptr::from_ref(self) as usize, 0, 1);
    }
    pub fn write_unlock(&self, host: &impl Host) {
        held::note(std::ptr::from_ref(self) as usize, 0, -1);
        self.no_readers.set(host);
        self.write.leave(host);
    }
    /// (the writer section's state, the two events' handles)
    pub fn state(&self) -> ((*mut c_void, u32, u32), *mut c_void, *mut c_void) {
        (self.write.state(), self.no_readers.handle(), self.reading.handle())
    }
}

// ------------------------------------------------------------------------------------------------ TSThread

/// A message posted to a thread (the original's Win32 thread message).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct EeTsPosted {
    pub message: u32,
    pub parameter1: *mut c_void,
    pub parameter2: *mut c_void,
}

enum ThreadBody {
    Registered,
    Rust { function: EeTsRustThreadFn, parameter: AtomicPtr<c_void> },
    Closure(Mutex<Option<Box<dyn FnOnce() + Send + 'static>>>),
}

struct PostedRaw {
    message: u32,
    parameter1: AtomicPtr<c_void>,
    parameter2: AtomicPtr<c_void>,
}

impl PostedRaw {
    fn to_posted(&self) -> EeTsPosted {
        EeTsPosted {
            message: self.message,
            parameter1: self.parameter1.load(Relaxed),
            parameter2: self.parameter2.load(Relaxed),
        }
    }
}

/// `TSThread`: a platform thread with its message-id queue (under the message lock, which callers may hold too) and
/// its posted-message queue (under the post lock).
pub struct EeTsThread {
    message_lock: EeTsSection,
    messages: Mutex<VecDeque<u32>>,
    name: Mutex<Vec<u8>>,
    body: ThreadBody,
    handle: AtomicPtr<c_void>,
    thread_id: AtomicU32,
    suspended: AtomicBool,
    post_lock: AtomicPtr<c_void>,
    posted: Mutex<VecDeque<PostedRaw>>,
}

impl EeTsThread {
    /// The members in the original's order: the post lock, then the message lock's section.
    fn new(host: &impl Host, body: ThreadBody, handle: *mut c_void, thread_id: u32, suspended: bool) -> Self {
        let post_lock = host.mutex_create();
        EeTsThread {
            message_lock: EeTsSection::new(host),
            messages: Mutex::default(),
            name: Mutex::default(),
            body,
            handle: AtomicPtr::new(handle),
            thread_id: AtomicU32::new(thread_id),
            suspended: AtomicBool::new(suspended),
            post_lock: AtomicPtr::new(post_lock),
            posted: Mutex::default(),
        }
    }

    /// The destructor: the handle closed (the thread runs on), the message and post locks destroyed.
    fn destroy_handles(&self, host: &impl Host) {
        host.thread_close(self.handle.load(Relaxed));
        self.message_lock.destroy_handle(host);
        host.mutex_destroy(self.post_lock.load(Relaxed));
    }
    #[cfg(test)]
    fn destroy(self, host: &impl Host) {
        self.destroy_handles(host);
    }
    fn handle(&self) -> *mut c_void {
        self.handle.load(Relaxed)
    }
    pub fn thread_id(&self) -> u32 {
        self.thread_id.load(Relaxed)
    }
    pub fn is_suspended(&self) -> bool {
        self.suspended.load(Relaxed)
    }
    pub fn message_lock(&self) -> &EeTsSection {
        &self.message_lock
    }

    /// The exit code (`PLAT_THREAD_STILL_ACTIVE` while running); 0 with the native error recorded on failure.
    pub fn exit_code(&self, host: &impl Host) -> u32 {
        let mut code = 0;
        if !host.thread_exit_code(self.handle(), &mut code) {
            native(host);
            code = 0;
        }
        code
    }
    pub fn priority(&self, host: &impl Host) -> i32 {
        let priority = host.thread_priority(self.handle());
        if priority == PRIORITY_ERROR {
            native(host);
        }
        priority
    }
    pub fn set_priority(&self, host: &impl Host, priority: i32) -> i32 {
        if host.thread_set_priority(self.handle(), priority) {
            EE_TS_OK
        } else {
            native(host)
        }
    }

    /// Posts a message; `queue` also queues its id (under the message lock).
    pub fn post(&self, host: &impl Host, message: u32, p1: *mut c_void, p2: *mut c_void, queue: bool) -> i32 {
        host.mutex_lock(self.post_lock.load(Relaxed));
        self.posted.lock().unwrap_or_else(|e| e.into_inner()).push_back(PostedRaw {
            message,
            parameter1: AtomicPtr::new(p1),
            parameter2: AtomicPtr::new(p2),
        });
        host.mutex_unlock(self.post_lock.load(Relaxed));
        if !queue {
            return EE_TS_OK;
        }
        self.message_lock.enter(host);
        self.messages.lock().unwrap_or_else(|e| e.into_inner()).push_back(message);
        self.message_lock.leave(host);
        EE_TS_OK
    }

    /// Takes one posted message, else (on the window thread) dispatches one window event -> (result, the message;
    /// None when nothing was taken and the outputs stay untouched). A posted message counts when it is WM_QUIT
    /// (0x12) or a WM_USER (0x400+) one; anything else counts only while queued ids are left (one is dropped).
    pub fn receive(&self, host: &impl Host, scheduler: &Scheduler) -> (i32, Option<EeTsPosted>) {
        let mut message = EeTsPosted { message: 0, parameter1: std::ptr::null_mut(), parameter2: std::ptr::null_mut() };
        host.mutex_lock(self.post_lock.load(Relaxed));
        let taken = self.posted.lock().unwrap_or_else(|e| e.into_inner()).pop_front().map(|p| p.to_posted());
        host.mutex_unlock(self.post_lock.load(Relaxed));
        let posted = taken.is_some();
        if let Some(m) = taken {
            message = m;
        }
        if !posted && !scheduler.pump_here(host) {
            return (EE_TS_NOT_FOUND, None);
        }
        self.message_lock.enter(host);
        let result = {
            let mut messages = self.messages.lock().unwrap_or_else(|e| e.into_inner());
            let r = if (posted && (message.message == 0x12 || message.message >= 0x400)) || !messages.is_empty() {
                EE_TS_OK
            } else {
                EE_TS_NOT_FOUND
            };
            messages.pop_front();
            r
        };
        self.message_lock.leave(host);
        (result, Some(message))
    }

    /// `EE_TS_NOT_SUSPENDED` when it was not suspended; the thread counts as running once its count reaches 0.
    pub fn resume(&self, host: &impl Host) -> i32 {
        match host.thread_resume(self.handle()) {
            0 => EE_TS_NOT_SUSPENDED,
            1 => {
                self.suspended.store(false, Relaxed);
                EE_TS_OK
            }
            0xFFFF_FFFF => native(host),
            _ => EE_TS_OK,
        }
    }
    pub fn suspend(&self, host: &impl Host) -> i32 {
        if host.thread_suspend(self.handle()) != 0xFFFF_FFFF {
            self.suspended.store(true, Relaxed);
            EE_TS_OK
        } else {
            native(host)
        }
    }
    pub fn terminate(&self, host: &impl Host) -> i32 {
        if host.thread_terminate(self.handle()) {
            EE_TS_OK
        } else {
            native(host)
        }
    }
    /// Stores the name (the debugger's thread name was a no-op in this build).
    pub fn set_name(&self, name: &[u8]) {
        *self.name.lock().unwrap_or_else(|e| e.into_inner()) = name.to_vec();
    }
    pub fn name(&self) -> Vec<u8> {
        self.name.lock().unwrap_or_else(|e| e.into_inner()).clone()
    }

    /// Starts the thread (suspended if asked), trying up to 100 times 1 ms apart.
    fn start(&self, host: &impl Host, stack: u32) -> i32 {
        let mut handle: *mut c_void = std::ptr::null_mut();
        let mut id: u32 = 0;
        for _ in 0..100 {
            if !handle.is_null() {
                break;
            }
            handle = host.thread_create(self as *const Self as *mut c_void, stack, self.is_suspended(), &mut id);
            if handle.is_null() {
                host.last_error();
                host.sleep(1);
            }
        }
        if handle.is_null() {
            host.verify(397, "\"Thread could not be created\" == NULL");
            return EE_TS_NATIVE_ERROR;
        }
        self.handle.store(handle, Relaxed);
        self.thread_id.store(id, Relaxed);
        EE_TS_OK
    }

    /// The thread's procedure: its function on its parameter.
    pub fn run(&self) -> u32 {
        match &self.body {
            ThreadBody::Registered => 0,
            // SAFETY: the function and parameter the creator gave
            ThreadBody::Rust { function, parameter } => unsafe { function(parameter.load(Relaxed)) },
            ThreadBody::Closure(slot) => {
                if let Some(f) = slot.lock().unwrap_or_else(|e| e.into_inner()).take() {
                    f();
                }
                0
            }
        }
    }

    /// (handle, id, suspended, post lock, message-lock state, queued ids, posted messages) for the golden.
    #[cfg(test)]
    #[allow(clippy::type_complexity)]
    fn state(&self) -> (*mut c_void, u32, bool, *mut c_void, (*mut c_void, u32, u32), Vec<u32>, Vec<EeTsPosted>) {
        let m = self.messages.lock().unwrap_or_else(|e| e.into_inner()).iter().copied().collect();
        let p = self.posted.lock().unwrap_or_else(|e| e.into_inner()).iter().map(PostedRaw::to_posted).collect();
        (
            self.handle(),
            self.thread_id(),
            self.is_suspended(),
            self.post_lock.load(Relaxed),
            self.message_lock.state(),
            m,
            p,
        )
    }
}

// ---------------------------------------------------------------------------------------------- TSScheduler

/// `TSScheduler`'s thread registry (in registration order) and `TSThread`'s window-event pump.
pub struct Scheduler {
    threads: Mutex<Vec<Arc<EeTsThread>>>,
    pump: Mutex<EeTsPump>,
    pump_thread: AtomicU32,
}

impl Scheduler {
    pub const fn new() -> Self {
        Scheduler { threads: Mutex::new(Vec::new()), pump: Mutex::new(None), pump_thread: AtomicU32::new(0) }
    }
    fn threads(&self) -> std::sync::MutexGuard<'_, Vec<Arc<EeTsThread>>> {
        self.threads.lock().unwrap_or_else(|e| e.into_inner())
    }
    /// The registered threads, in order.
    pub fn list(&self) -> Vec<*mut EeTsThread> {
        self.threads().iter().map(|t| Arc::as_ptr(t) as *mut EeTsThread).collect()
    }
    #[cfg(test)]
    pub(crate) fn list_arcs(&self) -> Vec<Arc<EeTsThread>> {
        self.threads().clone()
    }
    /// Clone the registered thread object without dereferencing the caller's
    /// pointer. Its platform handles still belong to the scheduler.
    pub fn lookup(&self, thread: *const EeTsThread) -> Option<Arc<EeTsThread>> {
        if thread.is_null() {
            return None;
        }
        self.threads().iter().find(|t| Arc::as_ptr(t) == thread).cloned()
    }

    /// `CreateThread(function, ...)`: registers and starts a thread object -> (it, the start's result).
    pub fn create_rust_thread(
        &self,
        host: &impl Host,
        function: EeTsRustThreadFn,
        parameter: *mut c_void,
        stack: u32,
        suspended: bool,
    ) -> (*mut EeTsThread, i32) {
        let mut thread = std::ptr::null_mut();
        let result = self.create_rust_thread_into(host, &mut thread, function, parameter, stack, suspended);
        (thread, result)
    }

    /// Publish the registered object in `out` before starting the OS thread. A worker such as
    /// RTSMousePointer::Main can read its own thread handle immediately on startup.
    pub fn create_rust_thread_into(
        &self,
        host: &impl Host,
        out: &mut *mut EeTsThread,
        function: EeTsRustThreadFn,
        parameter: *mut c_void,
        stack: u32,
        suspended: bool,
    ) -> i32 {
        self.create_rust_thread_with(
            host,
            |thread| *out = Arc::as_ptr(thread).cast_mut(),
            function,
            parameter,
            stack,
            suspended,
        )
    }

    /// Publish a registered thread handle before the worker can read its mailbox.
    pub fn create_owned_rust_thread_into(
        &self,
        host: &impl Host,
        out: &mut Option<Arc<EeTsThread>>,
        function: fn(*mut c_void) -> u32,
        parameter: *mut c_void,
        stack: u32,
        suspended: bool,
    ) -> i32 {
        self.create_rust_thread_with(
            host,
            |thread| *out = Some(Arc::clone(thread)),
            function,
            parameter,
            stack,
            suspended,
        )
    }

    fn create_rust_thread_with(
        &self,
        host: &impl Host,
        publish: impl FnOnce(&Arc<EeTsThread>),
        function: EeTsRustThreadFn,
        parameter: *mut c_void,
        stack: u32,
        suspended: bool,
    ) -> i32 {
        let body = ThreadBody::Rust { function, parameter: AtomicPtr::new(parameter) };
        let thread = Arc::new(EeTsThread::new(host, body, std::ptr::null_mut(), 0, suspended));
        self.threads().push(Arc::clone(&thread));
        publish(&thread);
        thread.start(host, stack)
    }

    /// Starts a registered closure and unregisters it immediately if startup fails.
    pub fn create_closure_thread(
        &self,
        host: &impl Host,
        f: Box<dyn FnOnce() + Send + 'static>,
        stack: u32,
        suspended: bool,
    ) -> (*mut EeTsThread, i32) {
        let body = ThreadBody::Closure(Mutex::new(Some(f)));
        let thread = Arc::new(EeTsThread::new(host, body, std::ptr::null_mut(), 0, suspended));
        let raw = Arc::as_ptr(&thread) as *mut EeTsThread;
        self.threads().push(Arc::clone(&thread));
        let result = thread.start(host, stack);
        if result != EE_TS_OK {
            self.destroy_thread(host, raw);
            return (std::ptr::null_mut(), result);
        }
        (raw, result)
    }

    /// The private `CreateThread(handle, id, suspended)`: registers an existing thread.
    pub fn register_thread(&self, host: &impl Host, handle: *mut c_void, thread_id: u32, suspended: bool) -> i32 {
        let thread = Arc::new(EeTsThread::new(host, ThreadBody::Registered, handle, thread_id, suspended));
        self.threads().push(thread);
        EE_TS_OK
    }

    /// Unregisters and destroys a thread object; `EE_TS_NOT_FOUND` when it is not registered (NULL is ignored).
    pub fn destroy_thread(&self, host: &impl Host, thread: *mut EeTsThread) -> i32 {
        if thread.is_null() {
            return EE_TS_OK;
        }
        let mut threads = self.threads();
        let Some(index) = threads.iter().position(|t| std::ptr::eq(Arc::as_ptr(t), thread)) else {
            return EE_TS_NOT_FOUND;
        };
        let removed = threads.remove(index);
        removed.destroy_handles(host);
        EE_TS_OK
    }

    /// The calling thread's registry index.
    pub fn current_index(&self, host: &impl Host) -> Option<usize> {
        let id = host.current_thread_id();
        self.threads().iter().position(|t| t.thread_id() == id)
    }
    /// The calling thread's object (NULL when it is not registered).
    pub fn current(&self, host: &impl Host) -> *mut EeTsThread {
        let id = host.current_thread_id();
        let threads = self.threads();
        threads.iter().find(|t| t.thread_id() == id).map_or(std::ptr::null_mut(), |t| Arc::as_ptr(t) as *mut EeTsThread)
    }
    /// Keep the calling thread alive across event dispatch and recursive message-lock restoration.
    pub fn current_arc(&self, host: &impl Host) -> Option<Arc<EeTsThread>> {
        let id = host.current_thread_id();
        self.threads().iter().find(|t| t.thread_id() == id).cloned()
    }

    pub fn set_pump(&self, pump: EeTsPump, thread_id: u32) {
        *self.pump.lock().unwrap_or_else(|e| e.into_inner()) = pump;
        self.pump_thread.store(thread_id, Relaxed);
    }
    /// Whether the calling thread is the pump's (the window events' thread; false before a pump is set).
    pub fn is_pump_thread(&self, host: &impl Host) -> bool {
        self.pump.lock().unwrap_or_else(|e| e.into_inner()).is_some()
            && host.current_thread_id() == self.pump_thread.load(Relaxed)
    }
    /// One pump call on the pump's thread -> it dispatched an event (false elsewhere or without a pump).
    fn pump_here(&self, host: &impl Host) -> bool {
        let Some(f) = *self.pump.lock().unwrap_or_else(|e| e.into_inner()) else {
            return false;
        };
        if host.current_thread_id() != self.pump_thread.load(Relaxed) {
            return false;
        }
        host.pump(f)
    }
    /// `DispatchWindowEvents`: the window events waiting now, on the pump's thread.
    pub fn dispatch(&self, host: &impl Host) {
        while self.pump_here(host) {}
    }

    /// `TSInitialize` after its shutdown registration: registers the calling (main) thread.
    pub fn initialize(&self, host: &impl Host) -> i32 {
        let handle = host.thread_open_current();
        if handle.is_null() {
            return native(host);
        }
        self.register_thread(host, handle, host.current_thread_id(), false)
    }
    /// `TSShutdown`: destroys the calling thread's object.
    pub fn shutdown(&self, host: &impl Host) {
        let thread = self.current(host);
        if !thread.is_null() {
            self.destroy_thread(host, thread);
        }
    }
}

impl Default for Scheduler {
    fn default() -> Self {
        Self::new()
    }
}

/// The game's scheduler.
pub static SCHEDULER: Scheduler = Scheduler::new();

/// Whether the calling thread is the game's window pump thread (the UI thread).
pub fn on_pump_thread() -> bool {
    SCHEDULER.is_pump_thread(&PlatHost)
}

// ------------------------------------------------------------------------------------------- platform entry points

/// The platform thread procedure of every created thread: `thread` is its [`EeTsThread`].
pub fn ee_ts_thread_main(thread: *mut c_void) -> u32 {
    match SCHEDULER.lookup(thread as *const EeTsThread) {
        Some(t) => t.run(),
        None => 0,
    }
}

/// `TSScheduler::CreateCriticalSection` (never fails: a NULL platform mutex fails its verification).
pub fn ee_ts_section_new() -> *mut EeTsSection {
    Box::into_raw(Box::new(EeTsSection::new(&PlatHost)))
}
/// # Safety
/// `section` is NULL or from [`ee_ts_section_new`], not used again.
pub unsafe fn ee_ts_section_free(section: *mut EeTsSection) {
    if !section.is_null() {
        Box::from_raw(section).destroy(&PlatHost);
    }
}
/// # Safety
/// `section` is live.
pub unsafe fn ee_ts_section_enter(section: *const EeTsSection) {
    (*section).enter(&PlatHost)
}
/// # Safety
/// `section` is live.
pub unsafe fn ee_ts_section_leave(section: *const EeTsSection) {
    (*section).leave(&PlatHost)
}

/// `TSThread::SetEventPump`.
pub fn ee_ts_set_event_pump(pump: EeTsPump, thread_id: u32) {
    SCHEDULER.set_pump(pump, thread_id)
}
/// `TSThread::DispatchWindowEvents`.
pub fn ee_ts_dispatch_window_events() {
    SCHEDULER.dispatch(&PlatHost)
}
/// `TSInitialize` after C++ registered [`ee_ts_shutdown`]: registers the calling (main) thread.
pub fn ee_ts_initialize() -> i32 {
    SCHEDULER.initialize(&PlatHost)
}
/// `TSInitialize`: registers [`ee_ts_shutdown`] with the engine's shutdown list (ee_util), then the calling (main)
/// thread (`kErrorFailed` when the registration fails, as the original; it never does).
pub fn ee_ts_system_initialize() -> i32 {
    if crate::util::system::register_shutdown_fn(ee_ts_shutdown) != 0 {
        return 9;
    }
    ee_ts_initialize()
}
/// The Thread System's shutdown (`URegisterShutdown`): destroys the calling thread's object.
pub fn ee_ts_shutdown(_forced: bool) {
    SCHEDULER.shutdown(&PlatHost)
}

/// A platform event destroyed with its last owner. A waiter or signaler can
/// hold an Arc to this event without borrowing a worker's mutable state.
pub struct ScopedEvent(Option<Box<EeTsEvent>>);

impl ScopedEvent {
    pub fn create(manual: bool) -> Result<Self, i32> {
        EeTsEvent::create(&PlatHost, manual).map(|event| Self(Some(event)))
    }
}

impl core::ops::Deref for ScopedEvent {
    type Target = EeTsEvent;

    fn deref(&self) -> &Self::Target {
        self.0.as_deref().expect("live event")
    }
}

impl Drop for ScopedEvent {
    fn drop(&mut self) {
        if let Some(event) = self.0.take() {
            event.destroy(&PlatHost);
        }
    }
}

/// Safe Rust wrappers over the Thread System's section, event, and thread handles for downstream crates.
pub mod safe {
    use super::*;

    /// A recursive platform section whose last owner releases the native mutex.
    #[derive(Debug)]
    pub struct OwnedSection(Option<EeTsSection>);

    impl Default for OwnedSection {
        fn default() -> Self {
            Self(Some(EeTsSection::new(&PlatHost)))
        }
    }

    /// Keeps a recursive section alive while a callback borrows its owning record again.
    /// The same thread must leave the platform mutex it entered.
    #[must_use = "the section is released when its guard is dropped"]
    pub struct SectionGuard {
        section: Arc<OwnedSection>,
        _thread: std::marker::PhantomData<std::rc::Rc<()>>,
    }

    impl Drop for SectionGuard {
        fn drop(&mut self) {
            self.section.leave();
        }
    }

    impl OwnedSection {
        pub fn lock(self: &Arc<Self>) -> SectionGuard {
            self.enter();
            SectionGuard { section: Arc::clone(self), _thread: std::marker::PhantomData }
        }

        pub fn enter(&self) {
            self.0.as_ref().unwrap().enter(&PlatHost);
        }
        pub fn leave(&self) {
            self.0.as_ref().unwrap().leave(&PlatHost);
        }
    }

    impl Drop for OwnedSection {
        fn drop(&mut self) {
            if let Some(s) = self.0.take() {
                s.destroy(&PlatHost);
            }
        }
    }

    static SAFE_SECTIONS: Mutex<Vec<Option<Arc<OwnedSection>>>> = Mutex::new(Vec::new());
    static SAFE_EVENTS: Mutex<Vec<Option<Arc<ScopedEvent>>>> = Mutex::new(Vec::new());

    fn insert_slot<T>(table: &Mutex<Vec<Option<Arc<T>>>>, value: T) -> usize {
        let mut slots = table.lock().unwrap_or_else(|e| e.into_inner());
        let arc = Arc::new(value);
        if let Some((i, slot)) = slots.iter_mut().enumerate().find(|(_, s)| s.is_none()) {
            *slot = Some(arc);
            i + 1
        } else {
            slots.push(Some(arc));
            slots.len()
        }
    }

    fn get_slot<T>(table: &Mutex<Vec<Option<Arc<T>>>>, id: usize) -> Option<Arc<T>> {
        if id == 0 {
            return None;
        }
        table.lock().unwrap_or_else(|e| e.into_inner()).get(id - 1).and_then(|s| s.clone())
    }

    fn remove_slot<T>(table: &Mutex<Vec<Option<Arc<T>>>>, id: usize) -> Option<Arc<T>> {
        if id == 0 {
            return None;
        }
        table.lock().unwrap_or_else(|e| e.into_inner()).get_mut(id - 1).and_then(Option::take)
    }

    /// Create a new recursive critical section.
    pub fn section_new() -> usize {
        insert_slot(&SAFE_SECTIONS, OwnedSection::default())
    }

    /// Destroy a critical section created by `section_new`.
    pub fn section_free(section: usize) {
        drop(remove_slot(&SAFE_SECTIONS, section));
    }

    /// Enter a critical section.
    pub fn section_enter(section: usize) {
        if let Some(s) = get_slot(&SAFE_SECTIONS, section) {
            s.enter();
        }
    }

    /// Leave a critical section.
    pub fn section_leave(section: usize) {
        if let Some(s) = get_slot(&SAFE_SECTIONS, section) {
            s.leave();
        }
    }

    /// Create a new event (manual reset when `manual` is true). Returns 0 on failure.
    pub fn event_new(manual: bool) -> usize {
        match ScopedEvent::create(manual) {
            Ok(e) => insert_slot(&SAFE_EVENTS, e),
            Err(_) => 0,
        }
    }

    /// Destroy an event previously created by `event_new`.
    pub fn event_free(event: usize) {
        drop(remove_slot(&SAFE_EVENTS, event));
    }

    /// Set (signal) an event.
    pub fn event_set(event: usize) -> i32 {
        match get_slot(&SAFE_EVENTS, event) {
            Some(e) => e.set(&PlatHost),
            None => EE_TS_OK,
        }
    }

    /// Clear (reset) an event.
    pub fn event_clear(event: usize) -> i32 {
        match get_slot(&SAFE_EVENTS, event) {
            Some(e) => e.clear(&PlatHost),
            None => EE_TS_OK,
        }
    }

    /// Wait on a single event up to `timeout` ms.
    pub fn event_wait(event: usize, timeout: u32) -> i32 {
        match get_slot(&SAFE_EVENTS, event) {
            Some(e) => e.wait(&PlatHost, timeout),
            None => EE_TS_WAIT_FAILED,
        }
    }

    /// Wait on any of `events` up to `timeout` ms.
    pub fn event_wait_any(events: &[usize], timeout: u32) -> i32 {
        let arcs: Vec<Arc<ScopedEvent>> = {
            let slots = SAFE_EVENTS.lock().unwrap_or_else(|e| e.into_inner());
            let mut out = Vec::with_capacity(events.len());
            for &id in events {
                let Some(arc) = id.checked_sub(1).and_then(|i| slots.get(i)).and_then(|s| s.clone()) else {
                    return EE_TS_WAIT_FAILED;
                };
                out.push(arc);
            }
            out
        };
        let refs: Vec<_> = arcs.iter().map(|a| -> &EeTsEvent { a }).collect();
        EeTsEvent::wait_any(&PlatHost, &refs, timeout)
    }

    /// Underlying platform handle (`TSEvent::GetHandle`), or 0 if `event == 0`.
    pub fn event_handle(event: usize) -> usize {
        match get_slot(&SAFE_EVENTS, event) {
            Some(e) => e.handle() as usize,
            None => 0,
        }
    }

    /// Spawn a scheduler-registered thread running `f`. Returns 0 on failure.
    pub fn thread_spawn(f: Box<dyn FnOnce() + Send + 'static>, stack: u32, suspended: bool) -> usize {
        let (raw, result) = SCHEDULER.create_closure_thread(&PlatHost, f, stack, suspended);
        if result != EE_TS_OK {
            return 0;
        }
        raw as usize
    }

    /// Destroy a thread created by [`thread_spawn`].
    pub fn thread_free(thread: usize) -> i32 {
        if thread == 0 {
            return EE_TS_OK;
        }
        SCHEDULER.destroy_thread(&PlatHost, thread as *mut EeTsThread)
    }

    /// Set a thread's priority.
    pub fn thread_set_priority(thread: usize, priority: i32) -> i32 {
        match SCHEDULER.lookup(thread as *const EeTsThread) {
            Some(t) => t.set_priority(&PlatHost, priority),
            None => EE_TS_OK,
        }
    }

    /// Set a thread's name.
    pub fn thread_set_name(thread: usize, name: &str) {
        if let Some(t) = SCHEDULER.lookup(thread as *const EeTsThread) {
            t.set_name(name.as_bytes());
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::cell::{Cell, RefCell};

    #[test]
    fn section_guard_keeps_recursive_lock_live_until_last_exit() {
        let section = Arc::new(safe::OwnedSection::default());
        let weak = Arc::downgrade(&section);
        let first = section.lock();
        {
            let _nested = section.lock();
        }
        drop(section);
        assert!(weak.upgrade().is_some());
        drop(first);
        assert!(weak.upgrade().is_none());
    }

    /// A platform that hands out handles and records the calls.
    #[derive(Default)]
    struct Fake {
        next: Cell<usize>,
        current: Cell<u32>,
        calls: RefCell<Vec<String>>,
    }
    impl Fake {
        fn handle(&self) -> *mut c_void {
            self.next.set(self.next.get() + 0x10);
            self.next.get() as *mut c_void
        }
        fn log(&self, s: String) {
            self.calls.borrow_mut().push(s);
        }
    }
    impl Host for Fake {
        fn current_thread_id(&self) -> u32 {
            self.current.get()
        }
        fn last_error(&self) -> u32 {
            5
        }
        fn record_native(&self, error: u32) {
            self.log(format!("native {error}"));
        }
        fn verify(&self, line: u32, expression: &str) {
            self.log(format!("verify {line} {expression}"));
        }
        fn mutex_create(&self) -> *mut c_void {
            self.handle()
        }
        fn mutex_destroy(&self, m: *mut c_void) {
            self.log(format!("mdestroy {}", m as usize));
        }
        fn mutex_lock(&self, _: *mut c_void) {}
        fn mutex_unlock(&self, _: *mut c_void) {}
        fn mutex_try_lock(&self, _: *mut c_void) -> bool {
            true
        }
        fn event_create(&self, _: bool, _: bool) -> *mut c_void {
            self.handle()
        }
        fn event_destroy(&self, _: *mut c_void) {}
        fn event_set(&self, _: *mut c_void) -> bool {
            true
        }
        fn event_reset(&self, _: *mut c_void) -> bool {
            false
        }
        fn event_wait(&self, _: *mut c_void, _: u32) -> i32 {
            EE_TS_WAIT_TIMEOUT
        }
        fn event_wait_any(&self, e: &[*mut c_void], _: u32) -> i32 {
            e.len() as i32 - 1
        }
        fn thread_create(&self, _: *mut c_void, _: u32, _: bool, id: &mut u32) -> *mut c_void {
            *id = 77;
            self.handle()
        }
        fn thread_open_current(&self) -> *mut c_void {
            self.handle()
        }
        fn thread_close(&self, t: *mut c_void) {
            self.log(format!("tclose {}", t as usize));
        }
        fn thread_exit_code(&self, _: *mut c_void, c: &mut u32) -> bool {
            *c = 259;
            true
        }
        fn thread_priority(&self, _: *mut c_void) -> i32 {
            PRIORITY_ERROR
        }
        fn thread_set_priority(&self, _: *mut c_void, _: i32) -> bool {
            true
        }
        fn thread_suspend(&self, _: *mut c_void) -> u32 {
            0
        }
        fn thread_resume(&self, _: *mut c_void) -> u32 {
            1
        }
        fn thread_terminate(&self, _: *mut c_void) -> bool {
            true
        }
        fn sleep(&self, _: u32) {}
        fn pump(&self, p: fn() -> bool) -> bool {
            p()
        }
    }

    #[test]
    fn a_section_counts_its_owner() {
        let h = Fake { current: Cell::new(9), ..Fake::default() };
        let s = EeTsSection::new(&h);
        s.enter(&h);
        s.enter(&h);
        assert_eq!(s.state().1, 9);
        s.leave(&h);
        assert_eq!(s.state().1, 9);
        s.leave(&h);
        assert_eq!(s.state().1..=s.state().2, 0..=0);
    }

    #[test]
    fn receive_counts_quit_and_user_messages_or_queued_ids() {
        let h = Fake::default();
        let sch = Scheduler::new();
        let t = EeTsThread::new(&h, ThreadBody::Registered, std::ptr::null_mut(), 1, false);
        assert_eq!(t.run(), 0);
        assert_eq!(t.receive(&h, &sch).0, EE_TS_NOT_FOUND);
        t.post(&h, 0x11, std::ptr::null_mut(), std::ptr::null_mut(), false);
        assert_eq!(t.receive(&h, &sch).0, EE_TS_NOT_FOUND);
        t.post(&h, 0x11, std::ptr::null_mut(), std::ptr::null_mut(), true);
        assert_eq!(
            t.receive(&h, &sch),
            (
                EE_TS_OK,
                Some(EeTsPosted { message: 0x11, parameter1: std::ptr::null_mut(), parameter2: std::ptr::null_mut() })
            )
        );
        t.post(&h, 0x401, 3 as *mut c_void, std::ptr::null_mut(), false);
        assert_eq!(t.receive(&h, &sch).0, EE_TS_OK);
        t.destroy(&h);
    }

    #[test]
    fn owned_worker_uses_the_registered_mailbox() {
        let host = Fake { current: Cell::new(77), ..Fake::default() };
        let scheduler = Scheduler::new();
        let mut slot = None;
        let result = scheduler.create_owned_rust_thread_into(&host, &mut slot, |_| 0, std::ptr::null_mut(), 0, false);
        assert_eq!(result, EE_TS_OK);
        let worker = slot.take().unwrap();
        let current = scheduler.current(&host);
        assert_eq!(current, Arc::as_ptr(&worker).cast_mut());
        assert_eq!(worker.post(&host, 0x502, std::ptr::null_mut(), std::ptr::null_mut(), true), EE_TS_OK);
        assert_eq!(scheduler.lookup(current).unwrap().receive(&host, &scheduler).1.unwrap().message, 0x502);
        let weak = Arc::downgrade(&worker);
        drop(worker);
        assert_eq!(scheduler.destroy_thread(&host, current), EE_TS_OK);
        assert!(weak.upgrade().is_none());
    }

    #[test]
    fn closure_workers_run_once_after_registration() {
        let host = Fake::default();
        let scheduler = Scheduler::new();
        let calls = Arc::new(AtomicU32::new(0));
        let counter = Arc::clone(&calls);
        let (raw, result) = scheduler.create_closure_thread(
            &host,
            Box::new(move || {
                counter.fetch_add(1, Relaxed);
            }),
            0,
            false,
        );
        assert_eq!(result, EE_TS_OK);
        let worker = scheduler.lookup(raw).unwrap();
        assert_eq!(calls.load(Relaxed), 0);
        assert_eq!(worker.run(), 0);
        assert_eq!(worker.run(), 0);
        assert_eq!(calls.load(Relaxed), 1);
        assert_eq!(scheduler.destroy_thread(&host, raw), EE_TS_OK);
    }

    #[test]
    fn the_registry_finds_and_destroys_threads() {
        let h = Fake { current: Cell::new(77), ..Fake::default() };
        let sch = Scheduler::new();
        let (t, r) = sch.create_rust_thread(&h, |_| 0, std::ptr::null_mut(), 0, true);
        assert_eq!(r, EE_TS_OK);
        assert_eq!(sch.current(&h), t);
        assert_eq!(sch.current_index(&h), Some(0));
        let arc = sch.lookup(t).unwrap();
        assert_eq!(arc.resume(&h), EE_TS_OK);
        assert!(!arc.is_suspended());
        drop(arc);
        assert_eq!(sch.destroy_thread(&h, t), EE_TS_OK);
        assert!(sch.current(&h).is_null());
        assert_eq!(sch.destroy_thread(&h, std::ptr::null_mut()), EE_TS_OK);
    }

    #[test]
    fn a_failed_reset_records_the_native_error() {
        let h = Fake::default();
        let e = EeTsEvent::create(&h, true).unwrap();
        assert_eq!(e.clear(&h), EE_TS_NATIVE_ERROR);
        assert_eq!(e.wait(&h, 5), EE_TS_TIMEOUT);
        assert_eq!(*h.calls.borrow(), ["native 5"]);
        let many: Vec<&EeTsEvent> = (0..65).map(|_| &*e).collect();
        assert_eq!(EeTsEvent::wait_any(&h, &many, 0), EE_TS_WAIT_FAILED);
        assert_eq!(EeTsEvent::wait_any(&h, &many[..3], 0), 2);
    }

    #[test]
    fn the_pump_thread_is_the_one_set_with_a_pump() {
        fn pump() -> bool {
            false
        }
        let (h, s) = (Fake::default(), Scheduler::new());
        h.current.set(7);
        assert!(!s.is_pump_thread(&h), "no pump set");
        s.set_pump(None, 7);
        assert!(!s.is_pump_thread(&h), "a thread without a pump");
        s.set_pump(Some(pump), 7);
        assert!(s.is_pump_thread(&h));
        h.current.set(8);
        assert!(!s.is_pump_thread(&h), "another thread (the UI fixture's)");
    }
}
