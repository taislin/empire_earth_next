//! The single async networking runtime (docs/progress/c2-tokio-plan.md C2.1).
//!
//! Architecture rules:
//! - One multi-threaded `tokio` runtime (`WORKER_THREADS` = 2, thread name `"ee-net-tokio"`), owned by the game's
//!   entry point (`ee_game`, both `ee-aoc` and `ee-sim`) and cleanly shut down on drop.
//! - **No global mutable runtime static**: callers pass cloned [`NetHandle`]s (or [`tokio::runtime::Handle`]s)
//!   explicitly to network objects (`ee_net`, `ee_net_tcp`, `ee_won_net`).
//! - `ee_sim` never depends on `tokio` and never sees this module.
//! - Network transport timers on this runtime use real wall-clock time (`tokio::time`), never the scaled sim clock.

use std::future::Future;
use std::io;
use std::time::Duration;

use tokio::runtime::{Builder, Handle, Runtime};
use tokio::task::JoinHandle;

/// Number of worker threads in the networking runtime.
pub const WORKER_THREADS: usize = 2;

/// OS thread name for the networking runtime's worker threads.
pub const THREAD_NAME: &str = "ee-net-tokio";

/// Owns the game's single `tokio` runtime for async networking.
///
/// Dropping `NetRuntime` cleanly shuts down its worker threads.
#[derive(Debug)]
pub struct NetRuntime {
    rt: Runtime,
}

impl NetRuntime {
    /// Starts a new multi-threaded `tokio` runtime with [`WORKER_THREADS`] workers named [`THREAD_NAME`].
    pub fn new() -> io::Result<Self> {
        let rt =
            Builder::new_multi_thread().worker_threads(WORKER_THREADS).thread_name(THREAD_NAME).enable_all().build()?;
        Ok(Self { rt })
    }

    /// Returns a reference to the underlying [`tokio::runtime::Handle`].
    pub fn handle(&self) -> &Handle {
        self.rt.handle()
    }

    /// Returns a lightweight, cloneable [`NetHandle`] for passing to network objects.
    pub fn net_handle(&self) -> NetHandle {
        NetHandle(self.rt.handle().clone())
    }

    /// Shuts down the runtime, waiting at most `duration` for spawned blocking tasks to finish.
    pub fn shutdown_timeout(self, duration: Duration) {
        self.rt.shutdown_timeout(duration);
    }

    /// Shuts down the runtime without waiting for spawned blocking tasks to finish.
    pub fn shutdown_background(self) {
        self.rt.shutdown_background();
    }
}

/// Lightweight, cloneable handle to [`NetRuntime`] that can be passed to network objects (`ee_net`, `ee_net_tcp`,
/// `ee_won_net`) without requiring a global runtime static.
#[derive(Clone, Debug)]
pub struct NetHandle(Handle);

impl NetHandle {
    /// Returns a reference to the underlying [`tokio::runtime::Handle`].
    pub fn inner(&self) -> &Handle {
        &self.0
    }

    /// Spawns a future onto the networking runtime.
    pub fn spawn<F>(&self, future: F) -> JoinHandle<F::Output>
    where
        F: Future + Send + 'static,
        F::Output: Send + 'static,
    {
        self.0.spawn(future)
    }

    /// Runs a future to completion on the networking runtime from a synchronous thread.
    pub fn block_on<F: Future>(&self, future: F) -> F::Output {
        self.0.block_on(future)
    }
}

impl From<Handle> for NetHandle {
    fn from(handle: Handle) -> Self {
        Self(handle)
    }
}

impl From<&NetRuntime> for NetHandle {
    fn from(rt: &NetRuntime) -> Self {
        rt.net_handle()
    }
}

#[cfg(test)]
mod tests {
    use std::time::{Duration, Instant};

    use tokio::sync::{mpsc, oneshot};

    use super::*;

    #[test]
    fn runtime_starts_and_names_worker_threads() {
        let rt = NetRuntime::new().expect("NetRuntime::new");
        let handle = rt.net_handle();
        let thread_name = handle.block_on(async {
            handle
                .spawn(async { std::thread::current().name().map(str::to_owned) })
                .await
                .expect("spawned task panicked")
        });
        assert_eq!(thread_name.as_deref(), Some(THREAD_NAME));
        drop(handle);
        drop(rt);
    }

    #[test]
    fn runtime_spawns_async_task_and_real_time_timer() {
        let rt = NetRuntime::new().expect("NetRuntime::new");
        let start = Instant::now();
        let result = rt.handle().block_on(async {
            let task = rt.handle().spawn(async {
                tokio::time::sleep(Duration::from_millis(25)).await;
                42u32
            });
            task.await.expect("timer task panicked")
        });
        assert_eq!(result, 42);
        assert!(start.elapsed() >= Duration::from_millis(20), "elapsed was {:?}", start.elapsed());
    }

    #[test]
    fn net_handle_clones_and_shares_runtime() {
        let rt = NetRuntime::new().expect("NetRuntime::new");
        let h1 = rt.net_handle();
        let h2 = h1.clone();
        let (tx, mut rx) = mpsc::channel::<u32>(4);
        let (done_tx, done_rx) = oneshot::channel::<u32>();

        let tx1 = tx.clone();
        let t1 = h1.spawn(async move {
            tx1.send(10).await.expect("send 10");
        });
        let t2 = h2.spawn(async move {
            tx.send(32).await.expect("send 32");
        });
        let collector = h1.spawn(async move {
            let a = rx.recv().await.expect("recv a");
            let b = rx.recv().await.expect("recv b");
            done_tx.send(a + b).expect("send sum");
        });

        let sum = h2.block_on(async {
            t1.await.expect("t1");
            t2.await.expect("t2");
            collector.await.expect("collector");
            done_rx.await.expect("done_rx")
        });
        assert_eq!(sum, 42);
    }

    #[test]
    fn shutdown_timeout_is_clean() {
        let rt = NetRuntime::new().expect("NetRuntime::new");
        let handle = NetHandle::from(&rt);
        let val = handle.block_on(async { handle.spawn(async { "ok" }).await.expect("task") });
        assert_eq!(val, "ok");
        drop(handle);
        rt.shutdown_timeout(Duration::from_secs(1));
    }
}
