//! The platform layer's mutex for WON's objects (WONCommon's `CriticalSection` and `AutoCrit`): a recursive
//! `PlatMutex` (a `CRITICAL_SECTION` on Windows), the one place ee_won_net creates, locks, unlocks and destroys one.
//! An object owns its mutex as a [`PlatLock`]; a scope holds it as a [`Held`] (released when dropped, or early with
//! [`Held::leave`] as `AutoCrit::Leave` did).

use ee_base::plat_sys::thread::imp::{self as plat, PlatMutex};

/// An owned platform mutex: created with its object, destroyed when dropped.
pub(crate) struct PlatLock(*mut PlatMutex);

impl PlatLock {
    /// `PlatMutexCreate`.
    pub(crate) fn new() -> PlatLock {
        // SAFETY: a new mutex, destroyed in Drop
        PlatLock(unsafe { plat::PlatMutexCreate() })
    }

    /// The mutex (lent to the objects that lock it while this one lives).
    pub(crate) fn raw(&self) -> *mut PlatMutex {
        self.0
    }

    /// The mutex held for a scope.
    pub(crate) fn hold(&self) -> Held {
        Held::new(self.0)
    }
}

impl Drop for PlatLock {
    fn drop(&mut self) {
        // SAFETY: created in `new`, destroyed once
        unsafe { plat::PlatMutexDestroy(self.0) };
    }
}

/// A platform mutex held for a scope (`AutoCrit`); a null mutex holds nothing.
pub(crate) struct Held(*mut PlatMutex, bool);

impl Held {
    /// Locks `m`: null, or the live mutex of an object the caller holds (a [`PlatLock`]'s, lent with
    /// [`PlatLock::raw`]).
    pub(crate) fn new(m: *mut PlatMutex) -> Held {
        if m.is_null() {
            return Held(m, false);
        }
        // SAFETY: a live mutex (the lender outlives the scope)
        unsafe { plat::PlatMutexLock(m) };
        Held(m, true)
    }

    /// `AutoCrit::Leave`: released now rather than at the scope's end.
    pub(crate) fn leave(&mut self) {
        if self.1 {
            self.1 = false;
            // SAFETY: locked in `new`
            unsafe { plat::PlatMutexUnlock(self.0) };
        }
    }

    /// `AutoCrit::Enter` after a `leave`: held again.
    pub(crate) fn enter(&mut self) {
        if !self.1 && !self.0.is_null() {
            // SAFETY: as `new`
            unsafe { plat::PlatMutexLock(self.0) };
            self.1 = true;
        }
    }
}

impl Drop for Held {
    fn drop(&mut self) {
        self.leave();
    }
}
