//! The engine's clock, events and threads, called directly by the game's server and client.

use crate::net::qhost::{Ev, Thr};
use std::sync::OnceLock;
use std::time::{Duration, Instant};

/// Monotonic real-time epoch for unscaled transport timeouts and RTT measurement.
static REAL_EPOCH: OnceLock<Instant> = OnceLock::new();

/// `PLAT_WAIT_TIMEOUT` (`TSEvent::WaitAny` timeout return value).
const WAIT_ANY_TIMEOUT: i32 = -1;

/// The engine's safe APIs, imported.
#[cfg(not(test))]
mod sys {
    pub fn ee_time_get() -> u32 {
        ee_base::time::ee_time_get()
    }
    pub fn event_new(manual: bool) -> usize {
        ee_base::ts::safe::event_new(manual)
    }
    pub fn event_free(event: usize) {
        ee_base::ts::safe::event_free(event)
    }
    pub fn event_set(event: usize) -> i32 {
        ee_base::ts::safe::event_set(event)
    }
    pub fn event_clear(event: usize) -> i32 {
        ee_base::ts::safe::event_clear(event)
    }
    pub fn event_wait(event: usize, timeout: u32) -> i32 {
        ee_base::ts::safe::event_wait(event, timeout)
    }
    pub fn event_wait_any(events: &[usize], timeout: u32) -> i32 {
        ee_base::ts::safe::event_wait_any(events, timeout)
    }
    pub fn thread_spawn(f: Box<dyn FnOnce() + Send + 'static>, stack: u32, suspended: bool) -> usize {
        ee_base::ts::safe::thread_spawn(f, stack, suspended)
    }
    pub fn thread_free(thread: usize) -> i32 {
        ee_base::ts::safe::thread_free(thread)
    }
    pub fn thread_set_priority(thread: usize, priority: i32) -> i32 {
        ee_base::ts::safe::thread_set_priority(thread, priority)
    }
    pub fn thread_set_name(thread: usize, name: &str) {
        ee_base::ts::safe::thread_set_name(thread, name)
    }
    pub fn sleep_ms(milliseconds: u32) {
        ee_base::plat_core::time::PlatSleep(milliseconds)
    }
    pub fn sim_clock_scale() -> Option<(u32, u32)> {
        ee_base::plat_core::sim_clock::scale().map(|s| (s.num, s.den))
    }
    pub fn error_verify(file: &str, line: u32, expression: &str) {
        ee_base::error::verify(file, line, expression)
    }
    pub fn fp_set_precision(precision: u32) {
        ee_base::util::ee_util_fp_set_precision(precision)
    }
    pub fn fp_check() {
        ee_base::util::ee_util_fp_check()
    }
}

/// Under `cargo test` the hosts are the goldens' worlds (never native): nothing calls these.
#[cfg(test)]
mod sys {
    pub fn ee_time_get() -> u32 {
        unreachable!()
    }
    pub fn event_new(_: bool) -> usize {
        unreachable!()
    }
    pub fn event_free(_: usize) {
        unreachable!()
    }
    pub fn event_set(_: usize) -> i32 {
        unreachable!()
    }
    pub fn event_clear(_: usize) -> i32 {
        unreachable!()
    }
    pub fn event_wait(_: usize, _: u32) -> i32 {
        unreachable!()
    }
    pub fn event_wait_any(_: &[usize], _: u32) -> i32 {
        unreachable!()
    }
    pub fn thread_spawn(_: Box<dyn FnOnce() + Send + 'static>, _: u32, _: bool) -> usize {
        unreachable!()
    }
    pub fn thread_free(_: usize) -> i32 {
        unreachable!()
    }
    pub fn thread_set_priority(_: usize, _: i32) -> i32 {
        unreachable!()
    }
    pub fn thread_set_name(_: usize, _: &str) {
        unreachable!()
    }
    pub fn sleep_ms(_: u32) {
        unreachable!()
    }
    pub fn sim_clock_scale() -> Option<(u32, u32)> {
        unreachable!()
    }
    pub fn error_verify(_: &str, _: u32, _: &str) {
        unreachable!()
    }
    pub fn fp_set_precision(_: u32) {
        unreachable!()
    }
    pub fn fp_check() {
        unreachable!()
    }
}

/// `PLAT_PRIORITY_TIME_CRITICAL` (platform/PlatThread.h)
const PRIORITY_TIME_CRITICAL: i32 = 15;

/// `TMGetTime()` (scaled sim clock — game pacing only).
pub fn time() -> u32 {
    sys::ee_time_get()
}

/// Real-time monotonic milliseconds (wrapping at 32 bits), never scaled by the harness time factor.
pub fn real_time() -> u32 {
    let epoch = *REAL_EPOCH.get_or_init(Instant::now);
    epoch.elapsed().as_millis() as u32
}

/// `TSScheduler::CreateEvent(out)` (manually reset): 0 when it failed
pub fn event_new() -> Ev {
    sys::event_new(true)
}

/// `TSScheduler::DestroyEvent`
pub fn event_free(e: Ev) {
    sys::event_free(e)
}

/// `Set()`
pub fn event_set(e: Ev) {
    sys::event_set(e);
}

/// `Clear()`
pub fn event_clear(e: Ev) {
    sys::event_clear(e);
}

/// `Wait(timeout)`
pub fn event_wait(e: Ev, timeout: u32) -> i32 {
    sys::event_wait(e, timeout)
}

/// `TSEvent::WaitAny(events, count, timeout)` (scaled sim clock — game pacing only).
pub fn wait_any(events: &[Ev], timeout: u32) -> i32 {
    sys::event_wait_any(events, timeout)
}

/// Unscaled `TSEvent::WaitAny`: waits up to `timeout` real milliseconds, ignoring the harness time factor.
pub fn wait_any_real(events: &[Ev], timeout: u32) -> i32 {
    if timeout == 0 || timeout == u32::MAX {
        return sys::event_wait_any(events, timeout);
    }
    let deadline = Instant::now() + Duration::from_millis(u64::from(timeout));
    loop {
        let now = Instant::now();
        let Some(rem) = deadline.checked_duration_since(now) else {
            return WAIT_ANY_TIMEOUT;
        };
        if rem.is_zero() {
            return WAIT_ANY_TIMEOUT;
        }
        let rem_ms = rem.as_nanos().div_ceil(1_000_000).max(1);
        let virtual_ms = match sys::sim_clock_scale() {
            Some((num, den)) => {
                let scaled = (rem_ms * u128::from(num)).div_ceil(u128::from(den));
                scaled.clamp(1, u128::from(u32::MAX - 1)) as u32
            }
            None => rem_ms.min(u128::from(u32::MAX - 1)) as u32,
        };
        let r = sys::event_wait_any(events, virtual_ms);
        if r != WAIT_ANY_TIMEOUT {
            return r;
        }
    }
}

/// `SetPriority(PLAT_PRIORITY_TIME_CRITICAL)`
pub fn thread_priority(t: Thr) {
    sys::thread_set_priority(t, PRIORITY_TIME_CRITICAL);
}

/// `PlatSleep(ms)` (scaled sim clock).
pub fn sleep(ms: u32) {
    sys::sleep_ms(ms)
}

/// Real-time sleep (`std::thread::sleep`), never scaled by the harness time factor.
pub fn sleep_real(ms: u32) {
    std::thread::sleep(Duration::from_millis(u64::from(ms)));
}

/// `SetName(name)`
pub fn thread_name(t: Thr, name: &str) {
    sys::thread_set_name(t, name)
}

/// `TSScheduler::DestroyThread`
pub fn thread_free(t: Thr) {
    sys::thread_free(t);
}

/// The original units a queue's verification names (`QHost::verify`'s unit), the first out of range
const UNITS: [&str; 5] = [
    "NELagLossSimulator.cpp",
    "NERecordPlayback.cpp",
    "NETimestampedMessage.cpp",
    "NESynchronousClient.cpp",
    "NESynchronousServer.cpp",
];

/// `ESVerify(unit, line, "(ee_net)")`: a failed verification of a queue
pub fn verify(unit: u32, line: u32) {
    let file = UNITS[if (unit as usize) < UNITS.len() { unit as usize } else { 0 }];
    sys::error_verify(file, line, "(ee_net)")
}

/// `UMSetFloatingPointPrecision(kFPPrecision53)`: a queue thread's start
pub fn fpu_start() {
    sys::fp_set_precision(0x10000)
}

/// `ee_util_fp_check()`
pub fn fpu_check() {
    sys::fp_check()
}

fn run_thread(kind: u32, obj: usize) {
    match kind {
        2 => {
            crate::net::ffi_client::cl_lag_thread(obj);
        }
        3 => {
            crate::net::ffi_client::cl_playback_thread(obj);
        }
        4 => {
            crate::net::ffi_client::cl_main_thread(obj);
        }
        5 => {
            crate::net::ffi_client::cl_receive_thread(obj);
        }
        6 => {
            crate::net::ffi_server::sv_playback_thread(obj);
        }
        7 => {
            crate::net::ffi_server::sv_main_thread(obj);
        }
        8 => {
            crate::net::ffi_server::sv_send_thread(obj);
        }
        9 => {
            crate::net::ffi_server::sv_xfer_thread(obj);
        }
        _ => {}
    }
}

/// `TSScheduler::CreateThread(out, the kind's entry, obj, 0, false)`
pub fn thread_new(kind: u32, obj: usize, out: &mut Thr) -> i32 {
    let t = sys::thread_spawn(Box::new(move || run_thread(kind, obj)), 0, false);
    *out = t;
    if t != 0 {
        0
    } else {
        9
    }
}

#[cfg(test)]
mod tests {
    #[test]
    fn every_thread_kind_has_its_entry() {
        assert_eq!(crate::net::server::THREAD_SV_XFER, 9);
        assert_eq!(crate::net::server::THREAD_SV_PLAYBACK, 6);
    }
}
