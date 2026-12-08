//! PlatThread (`include/platform/PlatThread.h`): the last error, mutexes, events, waits, threads and atomics.
//!
//! # FFI containment and invariants
//! - `imp` (`thread_win32.rs` / `thread_posix.rs`) isolates all OS threading and synchronization syscalls.
//! - Handle encoding on Win32: `PlatMutex*` is a heap-allocated `CRITICAL_SECTION` (the harness casts `PlatMutex*`
//!   to `CRITICAL_SECTION*`), `PlatEvent*` is a Win32 event `HANDLE` (shared with `PlatTimerStartEvent` and
//!   `WSAEventSelect`), and `PlatThread*` is a Win32 thread `HANDLE`.
//! - `PlatEventWait` / `PlatEventWaitAny` call `WaitForSingleObject` / `WaitForMultipleObjects` directly on Windows
//!   so time-shim import hooks see the same calls; scaled timeouts delegate to `plat_core::time::sim_wait`.
//! - `PlatGetLastError` returns the thread's last OS error code.

#[cfg(unix)]
#[path = "thread_posix.rs"]
mod platform;
#[cfg(windows)]
#[path = "thread_win32.rs"]
mod platform;

/// Platform threading and synchronization plus the shared C-API wrappers.
pub mod imp {
    pub use super::platform::*;

    pub unsafe fn PlatMutexCreate() -> *mut PlatMutex {
        mutex_create()
    }
}

/// Safe wrapper for `PlatGetLastError`.
pub fn last_error() -> u32 {
    imp::PlatGetLastError()
}

#[cfg(test)]
#[path = "thread_tests.rs"]
mod tests;
