//! The media use count of the database objects that load their media on first use and release it with the last
//! user: `EEButtonObject`, `EESoundObject`, `EEGraphicObject`, `EETerrainTable` (its mesh textures), `EEMusicObject`
//! (its score) and `EEUnitClassUpgrade` (its media and its buttons). Each class repeated the same pattern around its
//! unit's database lock; here it is once.
//!
//! - **acquire**: under the lock, the first user sets the count to 1 and the loading flag, leaves the lock and loads;
//!   a failed load may reset the count (the buttons, the scores); back under the lock the `after` step runs (the
//!   terrain attaches its textures to the mesh) and the flag clears. A later user counts itself and waits (polling the
//!   flag, a 1 ms sleep each time) until the first load is done, then passes through the lock once.
//! - **release**: waits for a load to end, then under the lock the last user's `unload` step runs (it may keep the
//!   use: a score the conductor cannot unload yet) and the count goes to 0; an earlier user counts down.
//! - **locked**: waits for a load to end and runs a step under the lock (the setters that swap a loaded medium).
#![allow(non_snake_case)]

use std::ffi::c_void;
use std::sync::atomic::{AtomicU32, AtomicU8, Ordering};

/// A use count and its loading flag (the classes' `mMediaCount` and `mIsLoading`: the classes' base).
#[repr(C)]
#[derive(Debug, Default)]
pub struct EeDataMediaUse {
    pub mMediaCount: AtomicU32,
    /// Nonzero while the first user loads (other threads poll it).
    pub mIsLoading: AtomicU8,
}

impl EeDataMediaUse {
    pub const fn new(count: u32, loading: u8) -> Self {
        Self { mMediaCount: AtomicU32::new(count), mIsLoading: AtomicU8::new(loading) }
    }

    pub fn count(&self) -> u32 {
        self.mMediaCount.load(Ordering::Relaxed)
    }

    pub fn set_count(&self, count: u32) {
        self.mMediaCount.store(count, Ordering::Relaxed);
    }

    pub fn is_loading(&self) -> u8 {
        self.mIsLoading.load(Ordering::Acquire)
    }

    pub fn set_loading(&self, loading: u8) {
        self.mIsLoading.store(loading, Ordering::Release);
    }

    fn wait(&self, lock: &EeDataMediaLock) {
        while self.is_loading() != 0 {
            (lock.sleep)();
        }
    }
}

/// The unit's lock and the platform's sleep.
#[repr(C)]
#[derive(Clone, Copy)]
pub struct EeDataMediaLock {
    pub lock: *mut c_void,
    pub enter: extern "C" fn(lock: *mut c_void),
    pub leave: extern "C" fn(lock: *mut c_void),
    /// `PlatSleep(1)`.
    pub sleep: extern "C" fn(),
}

/// A callback step: `call(context)` (a load's status; an unload's "released", nonzero).
#[repr(C)]
#[derive(Clone, Copy)]
pub struct EeDataMediaStep {
    pub context: *mut c_void,
    pub call: Option<extern "C" fn(context: *mut c_void) -> i32>,
}

impl EeDataMediaStep {
    fn run(&self) -> i32 {
        self.call.map_or(0, |f| f(self.context))
    }
}

/// The first use loads: see the module. Returns the load's status (0 for a later user).
pub fn acquire(
    usage: &EeDataMediaUse,
    lock: &EeDataMediaLock,
    load: &EeDataMediaStep,
    after: &EeDataMediaStep,
    reset_on_failure: bool,
) -> i32 {
    let mut result = 0;
    (lock.enter)(lock.lock);
    if usage.count() == 0 {
        usage.set_count(1);
        usage.set_loading(1);
        (lock.leave)(lock.lock);
        result = load.run();
        if result != 0 && reset_on_failure {
            (lock.enter)(lock.lock);
            usage.set_count(0);
            (lock.leave)(lock.lock);
        }
        (lock.enter)(lock.lock);
        after.run();
        usage.set_loading(0);
    } else {
        usage.set_count(usage.count().wrapping_add(1));
        (lock.leave)(lock.lock);
        usage.wait(lock);
        (lock.enter)(lock.lock);
    }
    (lock.leave)(lock.lock);
    result
}

/// The last use unloads: see the module.
pub fn release(usage: &EeDataMediaUse, lock: &EeDataMediaLock, unload: &EeDataMediaStep) {
    usage.wait(lock);
    (lock.enter)(lock.lock);
    match usage.count() {
        0 => {}
        1 => {
            if unload.run() != 0 {
                usage.set_count(0);
            }
        }
        n => usage.set_count(n - 1),
    }
    (lock.leave)(lock.lock);
}

/// Waits for a load to end and runs `step` under the lock.
pub fn locked(usage: &EeDataMediaUse, lock: &EeDataMediaLock, step: &EeDataMediaStep) {
    usage.wait(lock);
    (lock.enter)(lock.lock);
    step.run();
    (lock.leave)(lock.lock);
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::{Arc, Mutex};

    /// A recording lock: a reentrant one would be the C++'s; the tests' steps never nest.
    static LOG: Mutex<Vec<String>> = Mutex::new(Vec::new());
    static GUARD: Mutex<()> = Mutex::new(());

    extern "C" fn enter(_: *mut c_void) {
        LOG.lock().unwrap().push("enter".into());
    }
    extern "C" fn leave(_: *mut c_void) {
        LOG.lock().unwrap().push("leave".into());
    }
    extern "C" fn sleep() {
        LOG.lock().unwrap().push("sleep".into());
    }
    extern "C" fn ok(_: *mut c_void) -> i32 {
        LOG.lock().unwrap().push("load".into());
        0
    }
    extern "C" fn fail(_: *mut c_void) -> i32 {
        LOG.lock().unwrap().push("load".into());
        9
    }
    extern "C" fn after(_: *mut c_void) -> i32 {
        LOG.lock().unwrap().push("after".into());
        0
    }
    extern "C" fn unload(_: *mut c_void) -> i32 {
        LOG.lock().unwrap().push("unload".into());
        1
    }
    extern "C" fn keep(_: *mut c_void) -> i32 {
        LOG.lock().unwrap().push("keep".into());
        0
    }

    fn lock() -> EeDataMediaLock {
        EeDataMediaLock { lock: std::ptr::null_mut(), enter, leave, sleep }
    }
    fn step(f: extern "C" fn(*mut c_void) -> i32) -> EeDataMediaStep {
        EeDataMediaStep { context: std::ptr::null_mut(), call: Some(f) }
    }
    const NONE: EeDataMediaStep = EeDataMediaStep { context: std::ptr::null_mut(), call: None };

    fn take() -> String {
        std::mem::take(&mut *LOG.lock().unwrap()).join(" ")
    }

    #[test]
    fn the_first_use_loads_outside_the_lock_and_the_last_unloads_inside() {
        let _g = GUARD.lock().unwrap();
        take();
        let u = EeDataMediaUse::default();
        let l = lock();
        assert_eq!(acquire(&u, &l, &step(ok), &step(after), false), 0);
        assert_eq!(take(), "enter leave load enter after leave");
        assert_eq!((u.count(), u.is_loading()), (1, 0));
        assert_eq!(acquire(&u, &l, &step(ok), &NONE, false), 0);
        assert_eq!(take(), "enter leave enter leave");
        assert_eq!(u.count(), 2);
        release(&u, &l, &step(unload));
        assert_eq!((take().as_str(), u.count()), ("enter leave", 1));
        release(&u, &l, &step(unload));
        assert_eq!((take().as_str(), u.count()), ("enter unload leave", 0));
        release(&u, &l, &step(unload));
        assert_eq!((take().as_str(), u.count()), ("enter leave", 0));
    }

    #[test]
    fn a_failed_load_resets_the_count_when_asked_and_a_kept_unload_keeps_it() {
        let _g = GUARD.lock().unwrap();
        take();
        let u = EeDataMediaUse::default();
        let l = lock();
        assert_eq!(acquire(&u, &l, &step(fail), &NONE, true), 9);
        assert_eq!(take(), "enter leave load enter leave enter leave");
        assert_eq!(u.count(), 0);
        assert_eq!(acquire(&u, &l, &step(fail), &NONE, false), 9);
        assert_eq!(u.count(), 1);
        take();
        release(&u, &l, &step(keep));
        assert_eq!((take().as_str(), u.count()), ("enter keep leave", 1));
    }

    #[test]
    fn a_later_user_waits_while_the_first_loads() {
        let _g = GUARD.lock().unwrap();
        take();
        let u = Arc::new(EeDataMediaUse::new(1, 1));
        let u2 = Arc::clone(&u);
        let t = std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(20));
            u2.set_loading(0);
        });
        acquire(&u, &lock(), &step(ok), &NONE, false);
        t.join().unwrap();
        let log = take();
        assert!(log.starts_with("enter leave sleep") && log.ends_with("enter leave") && !log.contains("load"), "{log}");
        assert_eq!(u.count(), 2);
        locked(&u, &lock(), &step(after));
        assert_eq!(take(), "enter after leave");
    }
}
