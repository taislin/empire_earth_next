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
use crate::plat_sys::last_error::{
    self, set as set_last_error, ERROR_INVALID_HANDLE, ERROR_INVALID_PARAMETER, ERROR_NOT_SUPPORTED,
};
use std::cell::Cell;
use std::collections::BTreeMap;
use std::ffi::c_void;
use std::ptr::{null_mut, with_exposed_provenance_mut, without_provenance_mut};
use std::sync::{Arc, Condvar, Mutex};
use std::thread::ThreadId;
use std::time::{Duration, Instant};

/// Opaque recursive mutex handle (backed by `MUTEXES`).
pub struct PlatMutex {
    _opaque: u8,
}

struct RecMutex {
    state: Mutex<(Option<ThreadId>, u32)>,
    cv: Condvar,
}

struct MutexTable {
    next_id: usize,
    slots: BTreeMap<usize, Arc<RecMutex>>,
}

static MUTEXES: Mutex<MutexTable> = Mutex::new(MutexTable { next_id: 1, slots: BTreeMap::new() });

pub type PlatThreadMain = fn(parameter: *mut c_void) -> u32;

pub fn PlatGetLastError() -> u32 {
    last_error::get()
}

pub fn current_thread_id() -> u32 {
    // SAFETY: thread-id syscalls take no shared pointers (local `id` on Apple).
    unsafe {
        #[cfg(target_os = "linux")]
        {
            libc::syscall(libc::SYS_gettid) as u32
        }
        #[cfg(target_vendor = "apple")]
        {
            let mut id = 0u64;
            libc::pthread_threadid_np(libc::pthread_self(), &mut id);
            id as u32
        }
        #[cfg(not(any(target_os = "linux", target_vendor = "apple")))]
        {
            libc::pthread_self() as usize as u32
        }
    }
}

pub fn mutex_create() -> *mut PlatMutex {
    let mut table = MUTEXES.lock().unwrap_or_else(|e| e.into_inner());
    let id = table.next_id;
    table.next_id = id.wrapping_add(1).max(1);
    table.slots.insert(id, Arc::new(RecMutex { state: Mutex::new((None, 0)), cv: Condvar::new() }));
    without_provenance_mut(id)
}

pub fn mutex_destroy(mutex: *mut PlatMutex) {
    let id = mutex as usize;
    if id != 0 {
        MUTEXES.lock().unwrap_or_else(|e| e.into_inner()).slots.remove(&id);
    }
}

pub unsafe fn PlatMutexDestroy(mutex: *mut PlatMutex) {
    mutex_destroy(mutex);
}

fn mutex_get(mutex: *mut PlatMutex) -> Option<Arc<RecMutex>> {
    let id = mutex as usize;
    (id != 0).then(|| MUTEXES.lock().unwrap_or_else(|e| e.into_inner()).slots.get(&id).cloned()).flatten()
}

pub fn mutex_lock(mutex: *mut PlatMutex) {
    let Some(m) = mutex_get(mutex) else { return };
    let me = std::thread::current().id();
    let mut s = m.state.lock().unwrap_or_else(|e| e.into_inner());
    while s.0.is_some() && s.0 != Some(me) {
        s = m.cv.wait(s).unwrap_or_else(|e| e.into_inner());
    }
    s.0 = Some(me);
    s.1 += 1;
}

pub unsafe fn PlatMutexLock(mutex: *mut PlatMutex) {
    mutex_lock(mutex);
}

pub fn mutex_unlock(mutex: *mut PlatMutex) {
    let Some(m) = mutex_get(mutex) else { return };
    let me = std::thread::current().id();
    let mut s = m.state.lock().unwrap_or_else(|e| e.into_inner());
    if s.0 == Some(me) && s.1 > 0 {
        s.1 -= 1;
        if s.1 == 0 {
            s.0 = None;
            m.cv.notify_one();
        }
    }
}

pub unsafe fn PlatMutexUnlock(mutex: *mut PlatMutex) {
    mutex_unlock(mutex);
}

pub fn mutex_try_lock(mutex: *mut PlatMutex) -> bool {
    let Some(m) = mutex_get(mutex) else { return false };
    let me = std::thread::current().id();
    let mut s = m.state.lock().unwrap_or_else(|e| e.into_inner());
    if s.0.is_none() || s.0 == Some(me) {
        s.0 = Some(me);
        s.1 += 1;
        true
    } else {
        false
    }
}

// ---- events

pub struct PlatEvent {
    manual_reset: bool,
    set: bool,
}

struct EventTable {
    next_id: usize,
    slots: BTreeMap<usize, PlatEvent>,
}

static EVENTS: (Mutex<EventTable>, Condvar) =
    (Mutex::new(EventTable { next_id: 1, slots: BTreeMap::new() }), Condvar::new());

pub fn event_create(manual_reset: bool, initially_set: bool) -> *mut PlatEvent {
    let mut table = EVENTS.0.lock().unwrap_or_else(|e| e.into_inner());
    let id = table.next_id;
    table.next_id = id.wrapping_add(1).max(1);
    table.slots.insert(id, PlatEvent { manual_reset, set: initially_set });
    without_provenance_mut(id)
}

pub fn event_destroy(event: *mut PlatEvent) {
    let id = event as usize;
    if id != 0 {
        let mut table = EVENTS.0.lock().unwrap_or_else(|e| e.into_inner());
        table.slots.remove(&id);
    }
}

pub fn event_set(event: *mut PlatEvent) -> bool {
    let id = event as usize;
    if id == 0 {
        last_error::fail(ERROR_INVALID_HANDLE);
        return false;
    }
    let mut table = EVENTS.0.lock().unwrap_or_else(|e| e.into_inner());
    let Some(ev) = table.slots.get_mut(&id) else {
        drop(table);
        last_error::fail(ERROR_INVALID_HANDLE);
        return false;
    };
    ev.set = true;
    EVENTS.1.notify_all();
    true
}

pub fn event_reset(event: *mut PlatEvent) -> bool {
    let id = event as usize;
    if id == 0 {
        last_error::fail(ERROR_INVALID_HANDLE);
        return false;
    }
    let mut table = EVENTS.0.lock().unwrap_or_else(|e| e.into_inner());
    let Some(ev) = table.slots.get_mut(&id) else {
        drop(table);
        last_error::fail(ERROR_INVALID_HANDLE);
        return false;
    };
    ev.set = false;
    true
}

pub fn event_wait_any(events: &[*mut PlatEvent], timeout_ms: u32) -> i32 {
    if events.is_empty() || events.len() > PLAT_WAIT_MAX as usize {
        set_last_error(ERROR_INVALID_PARAMETER);
        return PLAT_WAIT_FAILED;
    }
    if events.iter().any(|e| e.is_null()) {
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
    let take_first_set = |table: &mut EventTable| -> Result<Option<i32>, ()> {
        for (i, &event) in events.iter().enumerate() {
            let Some(ev) = table.slots.get_mut(&(event as usize)) else {
                return Err(());
            };
            if ev.set {
                if !ev.manual_reset {
                    ev.set = false;
                }
                return Ok(Some(i as i32));
            }
        }
        Ok(None)
    };
    let mut table = EVENTS.0.lock().unwrap_or_else(|e| e.into_inner());
    loop {
        match take_first_set(&mut table) {
            Ok(Some(index)) => return index,
            Err(()) => {
                drop(table);
                set_last_error(ERROR_INVALID_HANDLE);
                return PLAT_WAIT_FAILED;
            }
            Ok(None) => {}
        }
        if timeout_ms == 0 {
            return PLAT_WAIT_TIMEOUT;
        }
        if let Some(deadline) = deadline {
            let Some(left) = deadline.checked_duration_since(Instant::now()) else {
                return match take_first_set(&mut table) {
                    Ok(Some(index)) => index,
                    Ok(None) => PLAT_WAIT_TIMEOUT,
                    Err(()) => {
                        drop(table);
                        set_last_error(ERROR_INVALID_HANDLE);
                        PLAT_WAIT_FAILED
                    }
                };
            };
            let (g, wait_res) = EVENTS.1.wait_timeout(table, left).unwrap_or_else(|e| e.into_inner());
            table = g;
            if wait_res.timed_out() {
                // one last look: a set that raced with the deadline still counts
                return match take_first_set(&mut table) {
                    Ok(Some(index)) => index,
                    Ok(None) => PLAT_WAIT_TIMEOUT,
                    Err(()) => {
                        drop(table);
                        set_last_error(ERROR_INVALID_HANDLE);
                        PLAT_WAIT_FAILED
                    }
                };
            }
        } else {
            table = EVENTS.1.wait(table).unwrap_or_else(|e| e.into_inner());
        }
    }
}

pub fn event_wait(event: *mut PlatEvent, timeout_ms: u32) -> i32 {
    event_wait_any(&[event], timeout_ms)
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
    done: usize, // PlatEvent handle id, manual reset, set when inMain has returned (thread_wait)
}

impl Drop for PlatThread {
    fn drop(&mut self) {
        event_destroy(without_provenance_mut(self.done));
    }
}

struct ThreadTable {
    next_id: usize,
    handles: BTreeMap<usize, Arc<PlatThread>>,
}

static THREADS: Mutex<ThreadTable> = Mutex::new(ThreadTable { next_id: 1, handles: BTreeMap::new() });

fn insert_thread_handle(thread: Arc<PlatThread>) -> *mut PlatThread {
    let mut table = THREADS.lock().unwrap_or_else(|e| e.into_inner());
    let id = table.next_id;
    table.next_id = id.wrapping_add(1).max(1);
    table.handles.insert(id, thread);
    without_provenance_mut(id)
}

fn lookup_thread(thread: *mut PlatThread) -> Option<Arc<PlatThread>> {
    let id = thread as usize;
    if id == 0 {
        return None;
    }
    THREADS.lock().unwrap_or_else(|e| e.into_inner()).handles.get(&id).cloned()
}

thread_local! {
    static CURRENT_THREAD: Cell<usize> = const { Cell::new(0) };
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
    #[cfg(any(target_vendor = "apple", target_os = "linux"))]
    // SAFETY: setting the calling thread's QoS/nice has no pointer invariants.
    unsafe {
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
            libc::pthread_set_qos_class_self_np(class, 0);
        }
        #[cfg(target_os = "linux")]
        {
            // a per-thread nice value: lowering always works, raising above the start value needs privileges (ignored)
            libc::setpriority(libc::PRIO_PROCESS, libc::syscall(libc::SYS_gettid) as libc::id_t, nice_of(priority));
        }
    }
    #[cfg(not(any(target_vendor = "apple", target_os = "linux")))]
    let _ = priority;
}

pub fn thread_create(
    main: PlatThreadMain,
    parameter: *mut c_void,
    stack_size: u32,
    suspended: bool,
    thread_id: &mut u32,
) -> *mut PlatThread {
    let done = event_create(true, false);
    let thread = Arc::new(PlatThread {
        state: Mutex::new(ThreadState {
            start_gate: u32::from(suspended),
            running: true,
            exit_code: PLAT_THREAD_STILL_ACTIVE,
            priority: PLAT_PRIORITY_NORMAL,
            thread_id: 0,
        }),
        start_cond: Condvar::new(),
        done: done as usize,
    });
    let self_handle = insert_thread_handle(Arc::clone(&thread));
    let child = Arc::clone(&thread);
    let param_addr = parameter as usize;
    let self_id = self_handle as usize;
    let mut builder = std::thread::Builder::new();
    if stack_size != 0 {
        // Win32 rounds a stack size up to its granularity; pthreads refuses one below PTHREAD_STACK_MIN
        let size = (stack_size.max(65536) as usize + 65535) & !65535usize;
        builder = builder.stack_size(size);
    }
    let spawned = builder.spawn(move || {
        CURRENT_THREAD.with(|c| c.set(self_id));
        let priority = {
            let mut st = child.state.lock().unwrap_or_else(|e| e.into_inner());
            st.thread_id = current_thread_id();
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
        event_set(without_provenance_mut(child.done));
        CURRENT_THREAD.with(|c| c.set(0));
        thread_close(without_provenance_mut(self_id));
    });
    if let Err(error) = spawned {
        thread_close(self_handle);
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
    insert_thread_handle(thread)
}

pub fn thread_open_current() -> *mut PlatThread {
    let current_id = CURRENT_THREAD.with(Cell::get);
    let arc = if let Some(existing) = lookup_thread(without_provenance_mut(current_id)) {
        existing
    } else {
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
        let self_handle = insert_thread_handle(Arc::clone(&thread));
        CURRENT_THREAD.with(|c| c.set(self_handle as usize));
        thread
    };
    insert_thread_handle(arc)
}

pub fn thread_close(thread: *mut PlatThread) {
    let id = thread as usize;
    if id != 0 {
        THREADS.lock().unwrap_or_else(|e| e.into_inner()).handles.remove(&id);
    }
}

pub fn thread_exit_code(thread: *mut PlatThread, exit_code: &mut u32) -> bool {
    let Some(t) = lookup_thread(thread) else {
        last_error::fail(ERROR_INVALID_HANDLE);
        return false;
    };
    let st = t.state.lock().unwrap_or_else(|e| e.into_inner());
    *exit_code = if st.running { PLAT_THREAD_STILL_ACTIVE } else { st.exit_code };
    true
}

pub fn thread_wait(thread: *mut PlatThread, timeout_ms: u32) -> i32 {
    let Some(t) = lookup_thread(thread) else {
        set_last_error(ERROR_INVALID_HANDLE);
        return PLAT_WAIT_FAILED;
    };
    // a thread not started here (thread_open_current) never sets it: as Win32, a thread waiting on itself waits
    event_wait(without_provenance_mut(t.done), timeout_ms)
}

pub fn thread_priority(thread: *mut PlatThread) -> i32 {
    let Some(t) = lookup_thread(thread) else {
        set_last_error(ERROR_INVALID_HANDLE);
        return PLAT_PRIORITY_ERROR;
    };
    let priority = t.state.lock().unwrap_or_else(|e| e.into_inner()).priority;
    priority
}

pub fn thread_set_priority(thread: *mut PlatThread, priority: i32) -> bool {
    let Some(t) = lookup_thread(thread) else {
        last_error::fail(ERROR_INVALID_HANDLE);
        return false;
    };
    if !(PLAT_PRIORITY_IDLE..=PLAT_PRIORITY_TIME_CRITICAL).contains(&priority) {
        last_error::fail(ERROR_INVALID_PARAMETER);
        return false;
    }
    let (started, running, thread_id) = {
        let mut st = t.state.lock().unwrap_or_else(|e| e.into_inner());
        st.priority = priority;
        (st.start_gate == 0, st.running, st.thread_id)
    };
    // the calling thread applies its own priority now; another thread's goes through the start gate (not yet
    // running) or, on Linux, through its thread id
    let is_current =
        lookup_thread(without_provenance_mut(CURRENT_THREAD.with(Cell::get))).is_some_and(|cur| Arc::ptr_eq(&cur, &t));
    if is_current {
        apply_priority(priority);
    } else {
        #[cfg(target_os = "linux")]
        if started && running {
            // SAFETY: setting nice priority on a live thread id has no pointer invariants.
            unsafe {
                libc::setpriority(libc::PRIO_PROCESS, thread_id as libc::id_t, nice_of(priority));
            }
        }
        #[cfg(not(target_os = "linux"))]
        let _ = (started, running, thread_id);
    }
    true
}

pub fn thread_suspend(thread: *mut PlatThread) -> u32 {
    let Some(t) = lookup_thread(thread) else {
        set_last_error(ERROR_INVALID_HANDLE);
        return 0xFFFF_FFFF;
    };
    let mut st = t.state.lock().unwrap_or_else(|e| e.into_inner());
    if st.start_gate > 0 {
        let result = st.start_gate; // not started yet: one more resume needed
        st.start_gate += 1;
        return result;
    }
    drop(st);
    set_last_error(ERROR_NOT_SUPPORTED);
    0xFFFF_FFFF
}

pub fn thread_resume(thread: *mut PlatThread) -> u32 {
    let Some(t) = lookup_thread(thread) else {
        set_last_error(ERROR_INVALID_HANDLE);
        return 0xFFFF_FFFF;
    };
    let mut st = t.state.lock().unwrap_or_else(|e| e.into_inner());
    let count = st.start_gate;
    if count > 0 {
        st.start_gate -= 1;
        if st.start_gate == 0 {
            t.start_cond.notify_all();
        }
    }
    count
}

pub fn thread_terminate(_thread: *mut PlatThread) -> bool {
    last_error::fail(ERROR_NOT_SUPPORTED);
    false
}
