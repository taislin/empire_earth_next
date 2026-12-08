//! The waits under the harness clock (platform/PlatSim.h PlatSimSetTimeFactor). A test binary of its own: the factor
//! is process-wide, and the unit tests time real waits.

extern crate ee_base;

use std::time::{Duration, Instant};

const PLAT_WAIT_TIMEOUT: i32 = -1; // platform/PlatThread.h

use ee_base::plat_sys::thread::imp::{event_create, event_destroy, event_set, event_wait, event_wait_any};

#[test]
fn finite_timeouts_last_one_factor_th_and_events_still_end_them() {
    let (a, b) = (event_create(false, false), event_create(false, false));
    assert!(!a.is_null() && !b.is_null());
    assert_eq!(ee_base::plat_core::time::PlatSimSetTimeFactor(100, 1), 1);
    let start = Instant::now();
    assert_eq!(event_wait(a, 5_000), PLAT_WAIT_TIMEOUT); // 50 real ms
    let real = start.elapsed();
    assert!(real >= Duration::from_millis(40) && real < Duration::from_millis(2_000), "{real:?}");
    let start = Instant::now();
    assert_eq!(event_wait_any(&[a, b], 3_000), PLAT_WAIT_TIMEOUT); // 30 real ms
    assert!(start.elapsed() < Duration::from_millis(2_000));
    assert!(event_set(b));
    assert_eq!(event_wait_any(&[a, b], 100_000), 1, "the set event, not the timer");
    assert!(event_set(a));
    assert_eq!(event_wait(a, 0), 0, "a zero timeout polls as always");
    assert_eq!(event_wait(a, 0), PLAT_WAIT_TIMEOUT);
    // a factor below 1 makes timeouts longer
    assert_eq!(ee_base::plat_core::time::PlatSimSetTimeFactor(1, 2), 1);
    let start = Instant::now();
    assert_eq!(event_wait(a, 30), PLAT_WAIT_TIMEOUT);
    assert!(start.elapsed() >= Duration::from_millis(50), "{:?}", start.elapsed());
    assert_eq!(ee_base::plat_core::time::PlatSimSetTimeFactor(1, 1), 1);
    event_destroy(a);
    event_destroy(b);
}
