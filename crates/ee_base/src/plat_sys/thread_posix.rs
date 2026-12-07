//! PlatThread on POSIX.
//!
//! Events: every event shares one process-wide mutex and condition variable. A wait checks its events under the
//! mutex and sleeps on the condition; PlatEventSet broadcasts it. That makes PlatEventWaitAny exact (the lowest set
//! event wins, an automatic-reset event is cleared by the one wait it releases) at the cost of waking every waiter
//! on every set, which is cheap for the game's dozen threads. Timed waits run on the monotonic clock.
//!
//! Threads: a PlatThread is an `Arc`-counted record (the thread holds one reference, each handle one), so a handle
//! stays valid after the thread ends and PlatThreadClose never touches a running thread. A thread created suspended
//! waits at a start gate until PlatThreadResume; suspending a running thread is not possible with pthreads, so
//! PlatThreadSuspend fails there (ERROR_NOT_SUPPORTED), and so does PlatThreadTerminate. PlatThreadWait waits on a
//! done event the thread sets as it ends. Priorities are kept and applied as a nice value where the system allows it.

use crate::plat_sys::constants::*;
use crate::plat_sys::cstr::try_box;
use crate::plat_sys::last_error::{
    self, set as set_last_error, ERROR_INVALID_HANDLE, ERROR_INVALID_PARAMETER, ERROR_NOT_ENOUGH_MEMORY,
    ERROR_NOT_SUPPORTED,
};
use std::cell::Cell;
use std::ffi::c_void;
use std::ptr::{addr_of_mut, null_mut, with_exposed_provenance_mut};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

pub struct PlatMutex {
    mutex: libc::pthread_mutex_t,
}

pub type PlatThreadMain = unsafe fn(parameter: *mut c_void) -> u32;

pub fn PlatGetLastError() -> u32 {
    last_error::get()
}

pub fn current_thread_id() -> u32 {
    #[cfg(target_os = "linux")]
    {
        // SAFETY: `SYS_gettid` takes no pointers.
        unsafe { libc::syscall(libc::SYS_gettid) as u32 }
    }
    #[cfg(target_vendor = "apple")]
    {
        let mut id = 0u64;
        // SAFETY: `id` is a valid local `u64`.
        unsafe { libc::pthread_threadid_np(libc::pthread_self(), &mut id) };
        id as u32
    }
    #[cfg(not(any(target_os = "linux", target_vendor = "apple")))]
    {
        // SAFETY: `pthread_self` takes no pointers.
        unsafe { libc::pthread_self() as usize as u32 }
    }
}

pub unsafe fn PlatCurrentThreadId() -> u32 {
    current_thread_id()
}

pub unsafe fn PlatMutexCreate() -> *mut PlatMutex {
    let mutex = try_box(std::mem::zeroed::<PlatMutex>());
    if mutex.is_null() {
        set_last_error(ERROR_NOT_ENOUGH_MEMORY);
        return null_mut();
    }
    let mut attributes: libc::pthread_mutexattr_t = std::mem::zeroed();
    libc::pthread_mutexattr_init(&mut attributes);
    libc::pthread_mutexattr_settype(&mut attributes, libc::PTHREAD_MUTEX_RECURSIVE);
    let error = libc::pthread_mutex_init(addr_of_mut!((*mutex).mutex), &attributes);
    libc::pthread_mutexattr_destroy(&mut attributes);
    if error != 0 {
        drop(Box::from_raw(mutex));
        set_last_error(last_error::from_errno(error));
        return null_mut();
    }
    mutex
}

pub unsafe fn PlatMutexDestroy(mutex: *mut PlatMutex) {
    if mutex.is_null() {
        return;
    }
    libc::pthread_mutex_destroy(addr_of_mut!((*mutex).mutex));
    drop(Box::from_raw(mutex));
}

pub unsafe fn PlatMutexLock(mutex: *mut PlatMutex) {
    libc::pthread_mutex_lock(addr_of_mut!((*mutex).mutex));
}

pub unsafe fn PlatMutexUnlock(mutex: *mut PlatMutex) {
    libc::pthread_mutex_unlock(addr_of_mut!((*mutex).mutex));
}

pub unsafe fn PlatMutexTryLock(mutex: *mut PlatMutex) -> i32 {
    (libc::pthread_mutex_trylock(addr_of_mut!((*mutex).mutex)) == 0) as i32
}

// ---- events

pub struct PlatEvent {
    manual_reset: bool,
    set: bool,
}

static EVENTS: (Mutex<()>, Condvar) = (Mutex::new(()), Condvar::new());

pub fn event_create(manual_reset: bool, initially_set: bool) -> *mut PlatEvent {
    try_box(PlatEvent { manual_reset, set: initially_set })
}

pub unsafe fn PlatEventCreate(manual_reset: i32, initially_set: i32) -> *mut PlatEvent {
    event_create(manual_reset != 0, initially_set != 0)
}

pub unsafe fn PlatEventDestroy(event: *mut PlatEvent) {
    if !event.is_null() {
        drop(Box::from_raw(event));
    }
}

pub unsafe fn PlatEventSet(event: *mut PlatEvent) -> i32 {
    if event.is_null() {
        return last_error::fail(ERROR_INVALID_HANDLE);
    }
    let _guard = EVENTS.0.lock().unwrap_or_else(|e| e.into_inner());
    (*event).set = true;
    EVENTS.1.notify_all();
    1
}

pub unsafe fn PlatEventReset(event: *mut PlatEvent) -> i32 {
    if event.is_null() {
        return last_error::fail(ERROR_INVALID_HANDLE);
    }
    let _guard = EVENTS.0.lock().unwrap_or_else(|e| e.into_inner());
    (*event).set = false;
    1
}

pub unsafe fn PlatEventWaitAny(events: *const *mut PlatEvent, count: u32, timeout_ms: u32) -> i32 {
    if count == 0 || count > PLAT_WAIT_MAX || events.is_null() {
        set_last_error(ERROR_INVALID_PARAMETER);
        return PLAT_WAIT_FAILED;
    }
    let slice = std::slice::from_raw_parts(events, count as usize);
    if slice.iter().any(|e| e.is_null()) {
        set_last_error(ERROR_INVALID_HANDLE);
        return PLAT_WAIT_FAILED;
    }
    let deadline = if timeout_ms != 0 && timeout_ms != PLAT_WAIT_INFINITE {
        let ns = crate::plat_core::sim_clock::real_timeout_nanoseconds(timeout_ms)
            .unwrap_or(u64::from(timeout_ms) * 1_000_000);
        Some(Instant::now() + Duration::from_nanos(ns))
    } else {
        None
    };
    let take_first_set = || -> Option<i32> {
        for (i, &event) in slice.iter().enumerate() {
            if (*event).set {
                if !(*event).manual_reset {
                    (*event).set = false;
                }
                return Some(i as i32);
            }
        }
        None
    };
    let mut guard = EVENTS.0.lock().unwrap_or_else(|e| e.into_inner());
    loop {
        if let Some(index) = take_first_set() {
            return index;
        }
        if timeout_ms == 0 {
            return PLAT_WAIT_TIMEOUT;
        }
        if let Some(deadline) = deadline {
            let Some(left) = deadline.checked_duration_since(Instant::now()) else {
                return take_first_set().unwrap_or(PLAT_WAIT_TIMEOUT);
            };
            let (g, wait_res) = EVENTS.1.wait_timeout(guard, left).unwrap_or_else(|e| e.into_inner());
            guard = g;
            if wait_res.timed_out() {
                // one last look: a set that raced with the deadline still counts
                return take_first_set().unwrap_or(PLAT_WAIT_TIMEOUT);
            }
        } else {
            guard = EVENTS.1.wait(guard).unwrap_or_else(|e| e.into_inner());
        }
    }
}

pub unsafe fn PlatEventWait(event: *mut PlatEvent, timeout_ms: u32) -> i32 {
    let events = [event];
    PlatEventWaitAny(events.as_ptr(), 1, timeout_ms)
}

// ---- threads

struct ThreadState {
    start_gate: u32, // suspend count before the thread's first instruction
    running: bool,
    exit_code: u32,
    priority: i32,
    thread_id: u32,
}

pub struct PlatThread {
    state: Mutex<ThreadState>,
    start_cond: Condvar,
    done: usize, // *mut PlatEvent, manual reset, set when inMain has returned (PlatThreadWait)
}

impl Drop for PlatThread {
    fn drop(&mut self) {
        // SAFETY: `done` is exclusively owned by this PlatThread record.
        unsafe { PlatEventDestroy(with_exposed_provenance_mut(self.done)) };
    }
}

thread_local! {
    static CURRENT_THREAD: Cell<*mut PlatThread> = const { Cell::new(null_mut()) };
}

/// The nice value for a PLAT_PRIORITY_* value (Linux).
#[cfg(target_os = "linux")]
pub fn nice_of(priority: i32) -> i32 {
    if priority <= PLAT_PRIORITY_IDLE {
        19
    } else if priority >= PLAT_PRIORITY_TIME_CRITICAL {
        -10
    } else {
        -priority * 2
    }
}

/// Applies a PLAT_PRIORITY_* value to the calling thread, as far as the system lets an unprivileged process.
fn apply_priority(priority: i32) {
    #[cfg(target_vendor = "apple")]
    {
        use libc::qos_class_t::*;
        let class = if priority >= PLAT_PRIORITY_HIGHEST {
            QOS_CLASS_USER_INTERACTIVE
        } else if priority >= PLAT_PRIORITY_NORMAL {
            QOS_CLASS_USER_INITIATED
        } else if priority >= PLAT_PRIORITY_LOWEST {
            QOS_CLASS_UTILITY
        } else {
            QOS_CLASS_BACKGROUND
        };
        // SAFETY: setting the calling thread's QoS class has no pointer invariants.
        unsafe { libc::pthread_set_qos_class_self_np(class, 0) };
    }
    #[cfg(target_os = "linux")]
    {
        // a per-thread nice value: lowering always works, raising above the start value needs privileges (ignored)
        // SAFETY: `SYS_gettid` and `setpriority` on the calling thread's tid have no pointer invariants.
        unsafe {
            libc::setpriority(libc::PRIO_PROCESS, libc::syscall(libc::SYS_gettid) as libc::id_t, nice_of(priority));
        }
    }
    #[cfg(not(any(target_vendor = "apple", target_os = "linux")))]
    let _ = priority;
}

pub unsafe fn PlatThreadCreate(
    main: PlatThreadMain,
    parameter: *mut c_void,
    stack_size: u32,
    suspended: i32,
    thread_id: *mut u32,
) -> *mut PlatThread {
    let done = PlatEventCreate(1, 0);
    let thread = Arc::new(PlatThread {
        state: Mutex::new(ThreadState {
            start_gate: u32::from(suspended != 0),
            running: true,
            exit_code: PLAT_THREAD_STILL_ACTIVE,
            priority: PLAT_PRIORITY_NORMAL,
            thread_id: 0,
        }),
        start_cond: Condvar::new(),
        done: done as usize,
    });
    let child = Arc::clone(&thread);
    let param_addr = parameter as usize;
    let mut builder = std::thread::Builder::new();
    if stack_size != 0 {
        // Win32 rounds a stack size up to its granularity; pthreads refuses one below PTHREAD_STACK_MIN
        let size = (stack_size.max(65536) as usize + 65535) & !65535usize;
        builder = builder.stack_size(size);
    }
    let spawned = builder.spawn(move || unsafe {
        CURRENT_THREAD.with(|c| c.set(Arc::as_ptr(&child).cast_mut()));
        let priority = {
            let mut st = child.state.lock().unwrap_or_else(|e| e.into_inner());
            st.thread_id = PlatCurrentThreadId();
            child.start_cond.notify_all();
            while st.start_gate > 0 {
                st = child.start_cond.wait(st).unwrap_or_else(|e| e.into_inner());
            }
            st.priority
        };
        if priority != PLAT_PRIORITY_NORMAL {
            apply_priority(priority);
        }
        let exit_code = main(with_exposed_provenance_mut(param_addr));
        {
            let mut st = child.state.lock().unwrap_or_else(|e| e.into_inner());
            st.exit_code = exit_code;
            st.running = false;
        }
        PlatEventSet(with_exposed_provenance_mut(child.done));
        CURRENT_THREAD.with(|c| c.set(null_mut()));
    });
    if let Err(error) = spawned {
        let code = error.raw_os_error().unwrap_or(libc::EAGAIN);
        set_last_error(last_error::from_errno(code));
        return null_mut();
    }
    // the id is the system's thread id, known once the thread runs: wait for it (the start gate holds it after)
    let mut st = thread.state.lock().unwrap_or_else(|e| e.into_inner());
    while st.thread_id == 0 {
        st = thread.start_cond.wait(st).unwrap_or_else(|e| e.into_inner());
    }
    *thread_id = st.thread_id;
    drop(st);
    Arc::into_raw(thread).cast_mut()
}

pub fn thread_open_current() -> *mut PlatThread {
    let mut current = CURRENT_THREAD.with(Cell::get);
    if current.is_null() {
        // a thread not started here (the main thread): a record that lives as long as the thread
        let done = event_create(true, false);
        let thread = Arc::new(PlatThread {
            state: Mutex::new(ThreadState {
                start_gate: 0,
                running: true,
                exit_code: PLAT_THREAD_STILL_ACTIVE,
                priority: PLAT_PRIORITY_NORMAL,
                thread_id: current_thread_id(),
            }),
            start_cond: Condvar::new(),
            done: done as usize,
        });
        let raw = Arc::into_raw(thread).cast_mut();
        CURRENT_THREAD.with(|c| c.set(raw)); // the thread's own reference (never released: such threads do not end here)
        current = raw;
    }
    // SAFETY: `current` is a live `Arc<PlatThread>` pointer owned by `CURRENT_THREAD`.
    unsafe { Arc::increment_strong_count(current) };
    current
}

pub unsafe fn PlatThreadClose(thread: *mut PlatThread) {
    if !thread.is_null() {
        drop(Arc::from_raw(thread));
    }
}

pub unsafe fn PlatThreadGetExitCode(thread: *mut PlatThread, exit_code: *mut u32) -> i32 {
    if thread.is_null() {
        return last_error::fail(ERROR_INVALID_HANDLE);
    }
    let st = (*thread).state.lock().unwrap_or_else(|e| e.into_inner());
    *exit_code = if st.running { PLAT_THREAD_STILL_ACTIVE } else { st.exit_code };
    1
}

pub unsafe fn PlatThreadWait(thread: *mut PlatThread, timeout_ms: u32) -> i32 {
    if thread.is_null() {
        set_last_error(ERROR_INVALID_HANDLE);
        return PLAT_WAIT_FAILED;
    }
    // a thread not started here (PlatThreadOpenCurrent) never sets it: as Win32, a thread waiting on itself waits
    PlatEventWait(with_exposed_provenance_mut((*thread).done), timeout_ms)
}

pub unsafe fn PlatThreadGetPriority(thread: *mut PlatThread) -> i32 {
    if thread.is_null() {
        set_last_error(ERROR_INVALID_HANDLE);
        return PLAT_PRIORITY_ERROR;
    }
    (*thread).state.lock().unwrap_or_else(|e| e.into_inner()).priority
}

pub unsafe fn PlatThreadSetPriority(thread: *mut PlatThread, priority: i32) -> i32 {
    if thread.is_null() {
        return last_error::fail(ERROR_INVALID_HANDLE);
    }
    if !(PLAT_PRIORITY_IDLE..=PLAT_PRIORITY_TIME_CRITICAL).contains(&priority) {
        return last_error::fail(ERROR_INVALID_PARAMETER);
    }
    let (started, running, thread_id) = {
        let mut st = (*thread).state.lock().unwrap_or_else(|e| e.into_inner());
        st.priority = priority;
        (st.start_gate == 0, st.running, st.thread_id)
    };
    // the calling thread applies its own priority now; another thread's goes through the start gate (not yet
    // running) or, on Linux, through its thread id
    if thread == CURRENT_THREAD.with(Cell::get) {
        apply_priority(priority);
    } else {
        #[cfg(target_os = "linux")]
        if started && running {
            libc::setpriority(libc::PRIO_PROCESS, thread_id as libc::id_t, nice_of(priority));
        }
        #[cfg(not(target_os = "linux"))]
        let _ = (started, running, thread_id);
    }
    1
}

pub unsafe fn PlatThreadSuspend(thread: *mut PlatThread) -> u32 {
    if thread.is_null() {
        set_last_error(ERROR_INVALID_HANDLE);
        return 0xFFFF_FFFF;
    }
    let mut st = (*thread).state.lock().unwrap_or_else(|e| e.into_inner());
    if st.start_gate > 0 {
        let result = st.start_gate; // not started yet: one more resume needed
        st.start_gate += 1;
        return result;
    }
    drop(st);
    set_last_error(ERROR_NOT_SUPPORTED);
    0xFFFF_FFFF
}

pub unsafe fn PlatThreadResume(thread: *mut PlatThread) -> u32 {
    if thread.is_null() {
        set_last_error(ERROR_INVALID_HANDLE);
        return 0xFFFF_FFFF;
    }
    let mut st = (*thread).state.lock().unwrap_or_else(|e| e.into_inner());
    let count = st.start_gate;
    if count > 0 {
        st.start_gate -= 1;
        if st.start_gate == 0 {
            (*thread).start_cond.notify_all();
        }
    }
    count
}

pub unsafe fn PlatThreadTerminate(_thread: *mut PlatThread) -> i32 {
    last_error::fail(ERROR_NOT_SUPPORTED)
}
