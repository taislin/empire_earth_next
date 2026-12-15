//! C2.0 clock split: transport timeouts ignore the harness time factor (`PlatSimSetTimeFactor`),
//! while game pacing (`native::time`, `native::wait_any`) stays on the scaled sim clock.
//! Own test binary because `PlatSimSetTimeFactor` is process-wide.

#![forbid(unsafe_code)]

use std::time::{Duration, Instant};

use ee_net::net::client::WAIT_ANY_TIMEOUT;
use ee_net::net::native;

#[test]
fn transport_timeouts_ignore_time_factor_while_pacing_scales() {
    let ev = native::event_new();
    assert_ne!(ev, 0);

    // 100x accelerated harness clock.
    assert_eq!(ee_base::plat_core::time::PlatSimSetTimeFactor(100, 1), 1);

    // 1. Clocks: scaled pacing clock advances ~100x; real-time transport clock stays at 1x.
    let sim0 = native::time();
    let real0 = native::real_time();
    std::thread::sleep(Duration::from_millis(50));
    let sim_dt = native::time().wrapping_sub(sim0);
    let real_dt = native::real_time().wrapping_sub(real0);
    assert!(sim_dt >= 2_000, "scaled pacing clock should advance ~5000 ms, got {sim_dt}");
    assert!((30..1_000).contains(&real_dt), "real-time clock should advance ~50 ms, got {real_dt}");

    // 2. Pacing wait (`wait_any`) scales: 5,000 virtual ms -> ~50 real ms.
    let t = Instant::now();
    assert_eq!(native::wait_any(&[ev], 5_000), WAIT_ANY_TIMEOUT);
    let elapsed = t.elapsed();
    assert!(
        elapsed >= Duration::from_millis(30) && elapsed < Duration::from_millis(1_500),
        "scaled wait_any(5000) at 100x took {elapsed:?}"
    );

    // 3. Transport wait (`wait_any_real`) ignores 100x factor: 100 real ms stays ~100 real ms (not 1 ms).
    let t = Instant::now();
    assert_eq!(native::wait_any_real(&[ev], 100), WAIT_ANY_TIMEOUT);
    let elapsed = t.elapsed();
    assert!(
        elapsed >= Duration::from_millis(80) && elapsed < Duration::from_millis(1_500),
        "real wait_any_real(100) at 100x took {elapsed:?}"
    );

    // 4. Signalled event still wakes `wait_any_real` immediately.
    native::event_set(ev);
    let t = Instant::now();
    assert_eq!(native::wait_any_real(&[ev], 10_000), 0);
    assert!(t.elapsed() < Duration::from_millis(500));
    native::event_clear(ev);

    // 5. Transport sleep (`sleep_real`) ignores 100x factor.
    let t = Instant::now();
    native::sleep_real(80);
    let elapsed = t.elapsed();
    assert!(
        elapsed >= Duration::from_millis(65) && elapsed < Duration::from_millis(1_500),
        "sleep_real(80) at 100x took {elapsed:?}"
    );

    // 6. Slow-motion factor (1/2x): `wait_any_real` still takes ~50 real ms (not 100 ms).
    assert_eq!(ee_base::plat_core::time::PlatSimSetTimeFactor(1, 2), 1);
    let t = Instant::now();
    assert_eq!(native::wait_any_real(&[ev], 50), WAIT_ANY_TIMEOUT);
    let elapsed = t.elapsed();
    assert!(
        elapsed >= Duration::from_millis(35) && elapsed < Duration::from_millis(1_500),
        "real wait_any_real(50) at 0.5x took {elapsed:?}"
    );

    assert_eq!(ee_base::plat_core::time::PlatSimSetTimeFactor(1, 1), 1);
    native::event_free(ev);
}
