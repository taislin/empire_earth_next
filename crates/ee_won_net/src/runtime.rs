//! Shared Tokio runtime handle for `ee_won_net` (docs/progress/c2-tokio-plan.md C2.3 & C2.4).
//!
//! At game startup, `ee_game` registers the game's single `ee-net-tokio` runtime handle via [`set_runtime`] so WON
//! sockets, tasks, timers, and GameSpy share the same worker pool as `ee_net`. Isolated unit tests that never start
//! `ee_game` lazily initialize a fallback runtime once.

use std::future::Future;
use std::sync::OnceLock;

use tokio::runtime::{Builder, Handle, Runtime};
use tokio::task::JoinHandle;

static RUNTIME_HANDLE: OnceLock<Handle> = OnceLock::new();
static FALLBACK_RUNTIME: OnceLock<Runtime> = OnceLock::new();

/// Registers the game's shared [`tokio::runtime::Handle`] for WON networking.
///
/// Safe to call multiple times; the first handle registered wins.
pub fn set_runtime(handle: Handle) {
    let _ = RUNTIME_HANDLE.set(handle);
}

/// Returns the registered [`tokio::runtime::Handle`], or lazily starts a fallback runtime for isolated tests.
pub fn handle() -> Handle {
    if let Some(h) = RUNTIME_HANDLE.get() {
        return h.clone();
    }
    let rt = FALLBACK_RUNTIME.get_or_init(|| {
        Builder::new_multi_thread()
            .worker_threads(2)
            .thread_name("ee-won-tokio")
            .enable_all()
            .build()
            .expect("ee_won_net fallback tokio runtime")
    });
    rt.handle().clone()
}

/// Spawns a future onto the WON networking runtime.
pub fn spawn<F>(future: F) -> JoinHandle<F::Output>
where
    F: Future + Send + 'static,
    F::Output: Send + 'static,
{
    handle().spawn(future)
}

/// Runs a future to completion on the WON networking runtime from synchronous code.
///
/// Safe to call from both non-tokio threads and inside a multi-threaded tokio worker (uses `block_in_place`).
pub fn block_on<F: Future>(future: F) -> F::Output {
    let h = handle();
    if Handle::try_current().is_ok() {
        tokio::task::block_in_place(|| h.block_on(future))
    } else {
        h.block_on(future)
    }
}
