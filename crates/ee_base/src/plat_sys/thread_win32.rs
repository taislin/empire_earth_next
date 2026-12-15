//! PlatThread on Win32. A PlatMutex is a heap critical section (the harness casts a `PlatMutex*` to a
//! `CRITICAL_SECTION*`), a `PlatEvent*` is the event HANDLE itself (PlatTimerStartEvent relies on it), a `PlatThread*`
//! the thread HANDLE. The waits call WaitForSingleObject / WaitForMultipleObjects as the engine did: the harness's
//! time shim patches those imports (a PlatEventWait must stay WaitForSingleObject, not a multi-wait of one handle).
//! With the harness clock's factor set (platform/PlatSim.h PlatSimSetTimeFactor) a finite timeout is a multi-wait
//! with a high-resolution timer instead (ee_plat_core::time::sim_wait).

use crate::plat_sys::constants::*;
use crate::plat_sys::cstr::try_box;
use std::ffi::c_void;
use std::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::{
    CloseHandle, DuplicateHandle, GetLastError, SetLastError, DUPLICATE_SAME_ACCESS, ERROR_INVALID_PARAMETER,
    ERROR_NOT_ENOUGH_MEMORY, HANDLE, S_FALSE, S_OK, WAIT_ABANDONED_0, WAIT_FAILED, WAIT_OBJECT_0, WAIT_TIMEOUT,
};
use windows_sys::Win32::System::Com::{CoInitialize, CoUninitialize};
use windows_sys::Win32::System::Threading::{
    CreateEventA, CreateThread, DeleteCriticalSection, EnterCriticalSection, GetCurrentProcess, GetCurrentThread,
    GetCurrentThreadId, GetExitCodeThread, GetThreadPriority, InitializeCriticalSection, LeaveCriticalSection,
    ResetEvent, ResumeThread, SetEvent, SetThreadPriority, SuspendThread, TerminateThread, TryEnterCriticalSection,
    WaitForMultipleObjects, WaitForSingleObject, CREATE_SUSPENDED, CRITICAL_SECTION, THREAD_ALL_ACCESS,
};

#[repr(C)]
pub struct PlatMutex {
    section: CRITICAL_SECTION,
}

/// Opaque: the event HANDLE.
pub struct PlatEvent {
    _opaque: u8,
}

/// Opaque: the thread HANDLE.
pub struct PlatThread {
    _opaque: u8,
}

pub type PlatThreadMain = fn(parameter: *mut c_void) -> u32;

fn event_handle(event: *mut PlatEvent) -> HANDLE {
    event.cast()
}

fn thread_handle(thread: *mut PlatThread) -> HANDLE {
    thread.cast()
}

pub fn PlatGetLastError() -> u32 {
    // std reads it with GetLastError
    std::io::Error::last_os_error().raw_os_error().map_or(0, |code| code as u32)
}

pub fn current_thread_id() -> u32 {
    // SAFETY: reads calling thread id.
    unsafe { GetCurrentThreadId() }
}

pub fn mutex_create() -> *mut PlatMutex {
    // SAFETY: zeroed `CRITICAL_SECTION` initialized before use.
    unsafe {
        let mutex = try_box(std::mem::zeroed::<PlatMutex>());
        if !mutex.is_null() {
            InitializeCriticalSection(&raw mut (*mutex).section);
        }
        mutex
    }
}

pub unsafe fn PlatMutexDestroy(mutex: *mut PlatMutex) {
    if mutex.is_null() {
        return;
    }
    DeleteCriticalSection(&raw mut (*mutex).section);
    drop(Box::from_raw(mutex));
}

pub unsafe fn PlatMutexLock(mutex: *mut PlatMutex) {
    EnterCriticalSection(&raw mut (*mutex).section);
}

pub unsafe fn PlatMutexUnlock(mutex: *mut PlatMutex) {
    LeaveCriticalSection(&raw mut (*mutex).section);
}

pub unsafe fn mutex_try_lock(mutex: *mut PlatMutex) -> bool {
    TryEnterCriticalSection(&raw mut (*mutex).section) != 0
}

pub fn event_create(manual_reset: bool, initially_set: bool) -> *mut PlatEvent {
    // SAFETY: null security attributes and unnamed event.
    unsafe { CreateEventA(null(), i32::from(manual_reset), i32::from(initially_set), null()).cast() }
}

pub fn event_destroy(event: *mut PlatEvent) {
    // SAFETY: closes the Win32 event kernel handle.
    unsafe {
        CloseHandle(event_handle(event));
    }
}

pub fn event_set(event: *mut PlatEvent) -> bool {
    // SAFETY: signals the Win32 event kernel handle.
    unsafe { SetEvent(event_handle(event)) != 0 }
}

pub fn event_reset(event: *mut PlatEvent) -> bool {
    // SAFETY: resets the Win32 event kernel handle.
    unsafe { ResetEvent(event_handle(event)) != 0 }
}

/// A wait's result as the header's numbers.
pub fn wait_result(result: u32, count: u32) -> i32 {
    if result == WAIT_TIMEOUT {
        return PLAT_WAIT_TIMEOUT;
    }
    if result == WAIT_FAILED {
        return PLAT_WAIT_FAILED;
    }
    if result.wrapping_sub(WAIT_OBJECT_0) < count {
        return result.wrapping_sub(WAIT_OBJECT_0) as i32;
    }
    if result.wrapping_sub(WAIT_ABANDONED_0) < count {
        return result.wrapping_sub(WAIT_ABANDONED_0) as i32; // mutexes only: an event is never abandoned
    }
    PLAT_WAIT_FAILED
}

pub fn event_wait(event: *mut PlatEvent, timeout_ms: u32) -> i32 {
    if let Some(result) = crate::plat_core::time::sim_wait(&[event_handle(event)], timeout_ms) {
        return wait_result(result, 1);
    }
    // SAFETY: waits on the Win32 event kernel handle.
    wait_result(unsafe { WaitForSingleObject(event_handle(event), timeout_ms) }, 1)
}

pub fn event_wait_any(events: &[*mut PlatEvent], timeout_ms: u32) -> i32 {
    let count = events.len();
    if count == 0 || count > PLAT_WAIT_MAX as usize {
        // SAFETY: sets thread-local Win32 error code.
        unsafe { SetLastError(ERROR_INVALID_PARAMETER) };
        return PLAT_WAIT_FAILED;
    }
    let mut handles: [HANDLE; PLAT_WAIT_MAX as usize] = [null_mut(); PLAT_WAIT_MAX as usize];
    for (slot, &event) in handles.iter_mut().zip(events.iter()) {
        *slot = event_handle(event);
    }
    let count_u32 = count as u32;
    if let Some(result) = crate::plat_core::time::sim_wait(&handles[..count], timeout_ms) {
        return wait_result(result, count_u32);
    }
    // SAFETY: waits on `count` Win32 kernel handles in `handles`.
    wait_result(unsafe { WaitForMultipleObjects(count_u32, handles.as_ptr(), 0, timeout_ms) }, count_u32)
}

struct ThreadStart {
    main: PlatThreadMain,
    parameter: *mut c_void,
}

/// The thread procedure: COM around the thread function, as the engine's TSThread::WIN32ThreadMain did.
unsafe extern "system" fn thread_proc(start: *mut c_void) -> u32 {
    let start = Box::from_raw(start.cast::<ThreadStart>());
    let ThreadStart { main, parameter } = *start;
    let initialize = CoInitialize(null());
    if initialize == S_OK || initialize == S_FALSE {
        let result = main(parameter);
        CoUninitialize();
        result
    } else {
        0xFFFF_FFFF
    }
}

pub fn thread_create(
    main: PlatThreadMain,
    parameter: *mut c_void,
    stack_size: u32,
    suspended: bool,
    thread_id: &mut u32,
) -> *mut PlatThread {
    let start = try_box(ThreadStart { main, parameter });
    // SAFETY: `start` is a live boxed `ThreadStart` passed to `CreateThread` (freed on failure or by `thread_proc`).
    unsafe {
        if start.is_null() {
            SetLastError(ERROR_NOT_ENOUGH_MEMORY);
            return null_mut();
        }
        let mut id = 0u32;
        let flags = if suspended { CREATE_SUSPENDED } else { 0 };
        let handle = CreateThread(null(), stack_size as usize, Some(thread_proc), start.cast(), flags, &mut id);
        if handle.is_null() {
            let error = GetLastError();
            drop(Box::from_raw(start));
            SetLastError(error);
            return null_mut();
        }
        *thread_id = id;
        handle.cast()
    }
}

pub fn thread_open_current() -> *mut PlatThread {
    let mut thread: HANDLE = null_mut();
    // SAFETY: duplicates the current thread pseudo-handle into `thread`.
    unsafe {
        if DuplicateHandle(
            GetCurrentProcess(),
            GetCurrentThread(),
            GetCurrentProcess(),
            &mut thread,
            THREAD_ALL_ACCESS,
            0,
            DUPLICATE_SAME_ACCESS,
        ) == 0
        {
            return null_mut();
        }
    }
    thread.cast()
}

pub fn thread_close(thread: *mut PlatThread) {
    // SAFETY: closes the Win32 thread kernel handle.
    unsafe {
        CloseHandle(thread_handle(thread));
    }
}

pub fn thread_exit_code(thread: *mut PlatThread, exit_code: &mut u32) -> bool {
    let mut code = 0u32;
    // SAFETY: queries the Win32 thread kernel handle into local `code`.
    if unsafe { GetExitCodeThread(thread_handle(thread), &mut code) } == 0 {
        return false;
    }
    *exit_code = code;
    true
}

pub fn thread_wait(thread: *mut PlatThread, timeout_ms: u32) -> i32 {
    if let Some(result) = crate::plat_core::time::sim_wait(&[thread_handle(thread)], timeout_ms) {
        return wait_result(result, 1);
    }
    // SAFETY: waits on the Win32 thread kernel handle.
    wait_result(unsafe { WaitForSingleObject(thread_handle(thread), timeout_ms) }, 1)
}

pub fn thread_priority(thread: *mut PlatThread) -> i32 {
    // SAFETY: queries the Win32 thread kernel handle.
    unsafe { GetThreadPriority(thread_handle(thread)) }
}

pub fn thread_set_priority(thread: *mut PlatThread, priority: i32) -> bool {
    // SAFETY: sets priority on the Win32 thread kernel handle.
    unsafe { SetThreadPriority(thread_handle(thread), priority) != 0 }
}

pub fn thread_suspend(thread: *mut PlatThread) -> u32 {
    // SAFETY: suspends the Win32 thread kernel handle.
    unsafe { SuspendThread(thread_handle(thread)) }
}

pub fn thread_resume(thread: *mut PlatThread) -> u32 {
    // SAFETY: resumes the Win32 thread kernel handle.
    unsafe { ResumeThread(thread_handle(thread)) }
}

pub fn thread_terminate(thread: *mut PlatThread) -> bool {
    // SAFETY: terminates the Win32 thread kernel handle.
    unsafe { TerminateThread(thread_handle(thread), 0) != 0 }
}
