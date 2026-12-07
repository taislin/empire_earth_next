//! C2.0 clock split for `ee_won_net`: WON's tick clock, GameSpy clock, and thread signal waits
//! run on real time and ignore `PlatSimSetTimeFactor`.
//! Own test binary because `PlatSimSetTimeFactor` is process-wide.

#![forbid(unsafe_code)]

use std::ptr::null_mut;
use std::time::{Duration, Instant};

use ee_won_net::ffi_net::ee_won_tick;
use ee_won_net::gamespy;
use ee_won_net::ops;
use ee_won_net::thread::{EeWonThread, EeWonThreadBody};

#[test]
fn won_clocks_and_signal_waits_ignore_time_factor() {
    assert_eq!(ee_base::plat_core::time::PlatSimSetTimeFactor(100, 1), 1);

    // 1. WON tick and GameSpy clock stay on real time while PlatTimeMilliseconds64 runs at 100x.
    let sim0 = ee_base::plat_core::time::PlatTimeMilliseconds64();
    let won0 = ops::tick();
    let ffi0 = ee_won_tick();
    let gs0 = gamespy::current_time();
    std::thread::sleep(Duration::from_millis(50));
    let sim_dt = ee_base::plat_core::time::PlatTimeMilliseconds64().wrapping_sub(sim0);
    let won_dt = ops::tick().wrapping_sub(won0);
    let ffi_dt = ee_won_tick().wrapping_sub(ffi0);
    let gs_dt = gamespy::current_time().wrapping_sub(gs0);
    assert!(sim_dt >= 2_000, "scaled PlatTimeMilliseconds64 should advance ~5000 ms, got {sim_dt}");
    assert!((30..1_000).contains(&won_dt), "ops::tick() should advance ~50 ms, got {won_dt}");
    assert!((30..1_000).contains(&ffi_dt), "ee_won_tick() should advance ~50 ms, got {ffi_dt}");
    assert!((30..1_000).contains(&gs_dt), "gamespy::current_time() should advance ~50 ms, got {gs_dt}");

    // 2. WON thread signal wait ignores 100x factor: 100 real ms stays ~100 real ms (not 1 ms).
    let thread = EeWonThread::new(EeWonThreadBody { run: None, destroy: None, context: null_mut() });
    let t = Instant::now();
    assert!(!thread.wait_signal(100));
    let elapsed = t.elapsed();
    assert!(
        elapsed >= Duration::from_millis(80) && elapsed < Duration::from_millis(1_500),
        "EeWonThread::wait_signal(100) at 100x took {elapsed:?}"
    );

    // 3. Signalled event still wakes immediately.
    thread.signal();
    let t = Instant::now();
    assert!(thread.wait_signal(10_000));
    assert!(t.elapsed() < Duration::from_millis(500));

    assert_eq!(ee_base::plat_core::time::PlatSimSetTimeFactor(1, 1), 1);
}
