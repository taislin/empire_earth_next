use super::imp::*;
use crate::plat_sys::constants::*;
use std::ffi::c_void;
#[allow(unused_imports)]
use std::ptr::{null, null_mut};
use std::sync::atomic::{AtomicU32, Ordering};
use std::time::{Duration, Instant};

#[test]
fn current_thread_id_is_nonzero_and_differs_per_thread() {
    let mine = current_thread_id();
    assert_ne!(mine, 0);
    let other = std::thread::spawn(current_thread_id).join().unwrap();
    assert_ne!(other, 0);
    assert_ne!(mine, other);
}

#[test]
#[allow(unused_unsafe)]
fn mutex_is_recursive_and_excludes_other_threads() {
    unsafe {
        let m = PlatMutexCreate();
        assert!(!m.is_null());
        PlatMutexLock(m);
        PlatMutexLock(m);
        assert!(mutex_try_lock(m)); // recursive
        let addr = m as usize;
        let held = std::thread::spawn(move || unsafe { mutex_try_lock(std::ptr::with_exposed_provenance_mut(addr)) })
            .join()
            .unwrap();
        assert!(!held);
        PlatMutexUnlock(m);
        PlatMutexUnlock(m);
        // one lock still held
        assert!(!std::thread::spawn(move || unsafe { mutex_try_lock(std::ptr::with_exposed_provenance_mut(addr)) })
            .join()
            .unwrap());
        PlatMutexUnlock(m);
        let free = std::thread::spawn(move || unsafe {
            let ptr = std::ptr::with_exposed_provenance_mut(addr);
            let r = mutex_try_lock(ptr);
            if r {
                PlatMutexUnlock(ptr);
            }
            r
        })
        .join()
        .unwrap();
        assert!(free);
        PlatMutexDestroy(m);
        PlatMutexDestroy(null_mut()); // NULL is ignored
    }
}

#[cfg(windows)]
#[test]
fn mutex_is_a_critical_section() {
    // the harness casts a PlatMutex* to a CRITICAL_SECTION* (tools/harness/human/human_input.c)
    use windows_sys::Win32::System::Threading::{EnterCriticalSection, LeaveCriticalSection, CRITICAL_SECTION};
    unsafe {
        let m = PlatMutexCreate();
        assert_eq!(std::mem::size_of::<PlatMutex>(), std::mem::size_of::<CRITICAL_SECTION>());
        EnterCriticalSection(m.cast());
        PlatMutexUnlock(m);
        PlatMutexLock(m);
        LeaveCriticalSection(m.cast());
        PlatMutexDestroy(m);
    }
}

#[test]
fn auto_reset_event_releases_one_wait_and_clears() {
    // a timed wait: not while a plat_core test sets the harness clock (one test binary since the restructure)
    let _guard = crate::plat_core::test_globals();
    let e = event_create(false, true);
    assert!(!e.is_null());
    assert_eq!(event_wait(e, 0), 0);
    assert_eq!(event_wait(e, 0), PLAT_WAIT_TIMEOUT); // cleared by the wait it released
    let t0 = Instant::now();
    assert_eq!(event_wait(e, 60), PLAT_WAIT_TIMEOUT);
    assert!(
        t0.elapsed() >= Duration::from_millis(40),
        "the timeout was waited out (Windows may return a timer tick early)"
    );
    assert!(event_set(e));
    assert!(event_reset(e));
    assert_eq!(event_wait(e, 0), PLAT_WAIT_TIMEOUT);
    event_destroy(e);
}

#[test]
fn manual_reset_event_stays_set() {
    let e = event_create(true, false);
    assert_eq!(event_wait(e, 0), PLAT_WAIT_TIMEOUT);
    assert!(event_set(e));
    assert_eq!(event_wait(e, 0), 0);
    assert_eq!(event_wait(e, 0), 0);
    assert!(event_reset(e));
    assert_eq!(event_wait(e, 0), PLAT_WAIT_TIMEOUT);
    event_destroy(e);
}

#[test]
fn wait_any_returns_the_lowest_set_event() {
    let auto = event_create(false, true);
    let manual = event_create(true, true);
    let third = event_create(false, true);
    let events = [auto, manual, third];
    assert_eq!(event_wait_any(&events, 0), 0);
    assert_eq!(event_wait_any(&events, 0), 1); // manual stays set, lowest of the rest
    assert!(event_reset(manual));
    assert_eq!(event_wait_any(&events, 0), 2);
    assert_eq!(event_wait_any(&events, 0), PLAT_WAIT_TIMEOUT);
    for e in events {
        event_destroy(e);
    }
}

#[test]
fn wait_any_rejects_bad_counts() {
    let e = event_create(false, true);
    assert_eq!(event_wait_any(&[], 0), PLAT_WAIT_FAILED);
    assert_eq!(PlatGetLastError(), 87); // ERROR_INVALID_PARAMETER
    let too_many = [e; PLAT_WAIT_MAX as usize + 1];
    assert_eq!(event_wait_any(&too_many, 0), PLAT_WAIT_FAILED);
    assert_eq!(PlatGetLastError(), 87);
    event_destroy(e);
}

#[test]
fn set_from_another_thread_wakes_a_waiter() {
    // A wait that must succeed: not while a plat_core test runs the harness clock fast. Under its factor 1000 this
    // wait's 10 s are 10 real ms, less than the setter's sleep: the "timeouts under load" of this file's tests
    // (PORT_LEARNINGS "The ee_base heap corruption").
    let _guard = crate::plat_core::test_globals();
    let e = event_create(false, false);
    let addr = e as usize;
    let setter = std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(30));
        event_set(std::ptr::with_exposed_provenance_mut(addr))
    });
    assert_eq!(event_wait(e, 10_000), 0);
    assert!(setter.join().unwrap());
    event_destroy(e);
}

static STARTED: AtomicU32 = AtomicU32::new(0);

fn mark_started(_: *mut c_void) -> u32 {
    STARTED.store(1, Ordering::SeqCst);
    42
}

#[test]
fn suspended_thread_runs_only_after_resume() {
    // a timed wait that must succeed: see set_from_another_thread_wakes_a_waiter
    let _guard = crate::plat_core::test_globals();
    STARTED.store(0, Ordering::SeqCst);
    let mut id = 0u32;
    let t = thread_create(mark_started, null_mut(), 0, true, &mut id);
    assert!(!t.is_null());
    assert_ne!(id, 0);
    std::thread::sleep(Duration::from_millis(30));
    assert_eq!(STARTED.load(Ordering::SeqCst), 0); // held
    let mut code = 0u32;
    assert!(thread_exit_code(t, &mut code));
    assert_eq!(code, PLAT_THREAD_STILL_ACTIVE);
    assert!(thread_set_priority(t, PLAT_PRIORITY_BELOW_NORMAL));
    assert_eq!(thread_priority(t), PLAT_PRIORITY_BELOW_NORMAL);
    assert_eq!(thread_wait(t, 0), PLAT_WAIT_TIMEOUT);
    assert_eq!(thread_wait(t, 30), PLAT_WAIT_TIMEOUT);
    // back to normal before it runs: a below-normal thread can starve for seconds on a loaded machine
    assert!(thread_set_priority(t, PLAT_PRIORITY_NORMAL));
    assert_eq!(thread_resume(t), 1);
    assert_eq!(thread_wait(t, 60_000), 0);
    assert_eq!(thread_wait(t, 0), 0); // stays ended
    assert!(thread_exit_code(t, &mut code));
    assert_eq!(code, 42);
    assert_eq!(STARTED.load(Ordering::SeqCst), 1);
    thread_close(t);
}

fn return_argument(p: *mut c_void) -> u32 {
    p as usize as u32
}

#[test]
fn thread_exit_code_is_the_return_value_and_a_stack_size_is_accepted() {
    // a timed wait that must succeed: see set_from_another_thread_wakes_a_waiter
    let _guard = crate::plat_core::test_globals();
    let mut id = 0u32;
    let t = thread_create(return_argument, 7usize as *mut c_void, 64 * 1024, false, &mut id);
    assert!(!t.is_null());
    assert_ne!(id, current_thread_id());
    assert_eq!(thread_wait(t, 10_000), 0);
    let mut code = 0u32;
    assert!(thread_exit_code(t, &mut code));
    assert_eq!(code, 7);
    thread_close(t);
}

#[test]
fn open_current_is_a_live_handle() {
    let t = thread_open_current();
    assert!(!t.is_null());
    assert_ne!(thread_priority(t), PLAT_PRIORITY_ERROR);
    let mut code = 0u32;
    assert!(thread_exit_code(t, &mut code));
    assert_eq!(code, PLAT_THREAD_STILL_ACTIVE);
    assert_eq!(thread_wait(t, 0), PLAT_WAIT_TIMEOUT); // this thread has not ended
    thread_close(t);
}

#[cfg(unix)]
#[test]
fn invalid_handles_fail_with_error_invalid_handle() {
    assert!(!event_set(null_mut()));
    assert_eq!(PlatGetLastError(), 6);
    assert!(!event_reset(null_mut()));
    let events: [*mut PlatEvent; 1] = [null_mut()];
    assert_eq!(event_wait_any(&events, 0), PLAT_WAIT_FAILED);
    assert_eq!(PlatGetLastError(), 6);
    assert_eq!(thread_wait(null_mut(), 0), PLAT_WAIT_FAILED);
    assert_eq!(thread_priority(null_mut()), PLAT_PRIORITY_ERROR);
    assert_eq!(thread_suspend(null_mut()), 0xFFFF_FFFF);
    assert_eq!(thread_resume(null_mut()), 0xFFFF_FFFF);
    let mut code = 0u32;
    assert!(!thread_exit_code(null_mut(), &mut code));
    assert!(!thread_set_priority(null_mut(), 0));
    thread_close(null_mut());
    let _: *const c_void = null();
}

#[cfg(unix)]
#[test]
fn set_priority_rejects_out_of_range_values() {
    let t = thread_open_current();
    assert!(!thread_set_priority(t, 16));
    assert_eq!(PlatGetLastError(), 87);
    assert!(!thread_set_priority(t, -16));
    thread_close(t);
}

#[cfg(unix)]
#[test]
fn suspending_a_running_thread_fails_and_terminate_is_unsupported() {
    let t = thread_open_current();
    assert_eq!(thread_suspend(t), 0xFFFF_FFFF);
    assert_eq!(PlatGetLastError(), 50); // ERROR_NOT_SUPPORTED
    assert!(!thread_terminate(t));
    assert_eq!(PlatGetLastError(), 50);
    thread_close(t);
}

#[cfg(unix)]
#[test]
fn extra_suspends_of_a_held_thread_need_as_many_resumes() {
    // a timed wait that must succeed: see set_from_another_thread_wakes_a_waiter
    let _guard = crate::plat_core::test_globals();
    let mut id = 0u32;
    let t = thread_create(return_argument, 9usize as *mut c_void, 0, true, &mut id);
    assert_eq!(thread_suspend(t), 1); // the count before the call
    assert_eq!(thread_resume(t), 2);
    assert_eq!(thread_wait(t, 30), PLAT_WAIT_TIMEOUT);
    assert_eq!(thread_resume(t), 1);
    assert_eq!(thread_wait(t, 5000), 0);
    thread_close(t);
}

#[cfg(windows)]
#[test]
fn com_is_initialised_on_platform_threads() {
    // a timed wait that must succeed: see set_from_another_thread_wakes_a_waiter
    let _guard = crate::plat_core::test_globals();
    // thread_create promises COM around inMain; a second CoInitialize on the thread then says S_FALSE (1)
    use windows_sys::Win32::System::Com::{CoInitialize, CoUninitialize};
    fn second_init(_: *mut c_void) -> u32 {
        // SAFETY: probes COM initialization on this thread.
        let r = unsafe {
            let r = CoInitialize(null());
            if r >= 0 {
                CoUninitialize();
            }
            r
        };
        r as u32
    }
    let mut id = 0u32;
    let t = thread_create(second_init, null_mut(), 0, false, &mut id);
    assert_eq!(thread_wait(t, 10_000), 0);
    let mut code = 2u32;
    assert!(thread_exit_code(t, &mut code));
    assert_eq!(code, 1, "S_FALSE: already initialised");
    thread_close(t);
}

#[cfg(windows)]
#[test]
fn wait_result_maps_win32_codes() {
    use super::imp::wait_result;
    assert_eq!(wait_result(258, 1), PLAT_WAIT_TIMEOUT); // WAIT_TIMEOUT
    assert_eq!(wait_result(0xFFFF_FFFF, 1), PLAT_WAIT_FAILED);
    assert_eq!(wait_result(0, 1), 0);
    assert_eq!(wait_result(2, 3), 2);
    assert_eq!(wait_result(3, 3), PLAT_WAIT_FAILED); // out of range
    assert_eq!(wait_result(0x80, 1), 0); // WAIT_ABANDONED_0
    assert_eq!(wait_result(0x82, 3), 2);
}

#[cfg(windows)]
#[test]
fn thread_operations_on_windows_keep_win32_semantics() {
    let t = thread_open_current();
    // a resume of a thread that is not suspended returns the previous count 0
    assert_eq!(thread_resume(t), 0);
    thread_close(t);
    assert_eq!(thread_wait(null_mut(), 0), PLAT_WAIT_FAILED);
    assert_ne!(PlatGetLastError(), 0);
    let bogus: [*mut PlatEvent; 1] = [null_mut()];
    assert_eq!(event_wait_any(&bogus, 0), PLAT_WAIT_FAILED);
    let _: *const c_void = null();
}
