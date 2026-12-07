//! WONAPI's reference count in Rust (R6 WON lobby and network round 44): `RefCount::AddRef` and `Release` on any
//! C++ `RefCount` (ee/EEWonNet.h: the vtable pointer, then the 32-bit count) or Rust-made one (a null vtable, the kind
//! after the count: ee_won_gui guistrobj.rs), made by the Rust callers themselves rather than through a host's
//! `AddRef` / `Release` op. The last reference's free is the C++ `RefCount::Release`'s tail (`delete this`, or the
//! Rust-made object's free by its kind), registered once by ee/EEWonNet.h ([`ee_won_rc_set_free`]).
//!
//! Every host op that only forwarded a reference (the lobby's model, game, controls and rows, dialogs, logics,
//! glue, the config objects, the library's core table) is answered here in the game, so the two halves of a pair can
//! no longer take different paths: in WON lobby/net 43 the rows' `AddRef` (rows.rs, over the controls' C++ host)
//! lost its C++ case when LobbyCtrlHost.cpp was merged, while its `Release` was still made, and the LAN host's
//! client was freed while it made its game.

use std::ffi::c_void;
use std::sync::atomic::{AtomicI32, AtomicUsize, Ordering};

/// An opaque handle to a WON RefCount object (preserving pointer provenance without exposing raw `*mut c_void`
/// in internal Rust APIs).
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash, Debug)]
pub struct WonObj(pub *mut c_void);

// SAFETY: WON RefCount objects use atomic refcounts and are shared across lobby/network threads.
unsafe impl Send for WonObj {}
// SAFETY: as Send.
unsafe impl Sync for WonObj {}

impl Default for WonObj {
    fn default() -> Self {
        Self::NULL
    }
}

impl WonObj {
    pub const NULL: Self = Self(std::ptr::null_mut());

    pub fn of(p: *mut c_void) -> Self {
        Self(p)
    }

    pub fn from_addr(a: usize) -> Self {
        Self(a as *mut c_void)
    }

    pub fn ptr(self) -> *mut c_void {
        self.0
    }

    pub fn addr(self) -> usize {
        self.0 as usize
    }

    pub fn is_null(self) -> bool {
        self.0.is_null()
    }
}

/// The C++ free of an object whose last reference went (`RefCount::Release`'s tail).
pub type EeWonRcFree = Option<unsafe extern "C" fn(object: *mut c_void)>;

static FREE: AtomicUsize = AtomicUsize::new(0);

/// Registers the C++ free (ee/EEWonNet.h, at static initialisation).
pub fn ee_won_rc_set_free(free: EeWonRcFree) {
    FREE.store(free.map_or(0, |f| f as usize), Ordering::Release);
}

/// Whether the C++ free is registered (the game and the drivers over the C++ classes; not the crates' own tests).
pub fn bound() -> bool {
    FREE.load(Ordering::Acquire) != 0
}

/// The count of the RefCount at `o` (after its vtable pointer).
///
/// # Safety
/// `o` is a live RefCount.
unsafe fn count<'a>(o: *mut c_void) -> &'a AtomicI32 {
    // SAFETY: the contract: a RefCount's count follows its vtable pointer, 4-byte aligned
    unsafe { &*((o as usize + std::mem::size_of::<usize>()) as *const AtomicI32) }
}

/// `o->AddRef()` (nothing for null).
///
/// # Safety
/// `o` is null or a live RefCount.
pub unsafe fn add(o: *mut c_void) {
    if !o.is_null() {
        // SAFETY: the contract
        unsafe { count(o) }.fetch_add(1, Ordering::AcqRel);
    }
}

/// `o->Release()` (nothing for null): the object freed at its last reference.
///
/// # Safety
/// `o` is null or a live RefCount on which the caller held a reference.
pub unsafe fn release(o: *mut c_void) {
    if o.is_null() {
        return;
    }
    // SAFETY: the contract
    let f = FREE.load(Ordering::Acquire);
    // SAFETY: the contract; a function ee_won_rc_set_free stored (or none)
    unsafe { release_with(o, (f != 0).then(|| std::mem::transmute::<usize, unsafe extern "C" fn(*mut c_void)>(f))) }
}

/// [`release`] with the free given (none: nothing freed).
///
/// # Safety
/// As [`release`]; `free` frees a RefCount.
unsafe fn release_with(o: *mut c_void, free: Option<unsafe extern "C" fn(*mut c_void)>) {
    // SAFETY: the contract
    if unsafe { count(o) }.fetch_sub(1, Ordering::AcqRel) <= 1 {
        if let Some(f) = free {
            // SAFETY: the last reference
            unsafe { f(o) };
        }
    }
}

/// `o->AddRef()` for the C++ tables (the library's core and op tables: AsyncOp.cpp's HookRefAdd until R6 WON
/// lobby and network round 44).
///
/// # Safety
/// As [`add`].
pub unsafe extern "C" fn ee_won_rc_add(o: *mut c_void) {
    // SAFETY: the contract
    unsafe { add(o) }
}

/// `o->Release()` for the C++ tables.
///
/// # Safety
/// As [`release`].
pub unsafe extern "C" fn ee_won_rc_release(o: *mut c_void) {
    // SAFETY: the contract
    unsafe { release(o) }
}

/// `o->AddRef()` (`hold`) or `o->Release()`, for the hosts' reference ops answered in Rust.
///
/// # Safety
/// As [`add`] and [`release`].
pub unsafe fn hold(o: *mut c_void, hold: bool) {
    if hold {
        // SAFETY: the contract
        unsafe { add(o) }
    } else {
        // SAFETY: the contract
        unsafe { release(o) }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[repr(C)]
    struct Fake {
        vtable: usize,
        refs: i32,
        freed: i32,
    }

    unsafe extern "C" fn fake_free(o: *mut c_void) {
        // SAFETY: a Fake
        unsafe { (*(o as *mut Fake)).freed += 1 };
    }

    #[test]
    fn counts_and_frees_at_the_last_reference() {
        let mut f = Fake { vtable: 1, refs: 0, freed: 0 };
        let p = &mut f as *mut Fake as *mut c_void;
        // SAFETY: a live fake
        unsafe {
            add(p);
            add(p);
            release(p);
        }
        assert_eq!((f.refs, f.freed), (1, 0));
        // SAFETY: as above
        unsafe { release_with(p, Some(fake_free)) };
        assert_eq!((f.refs, f.freed), (0, 1));
        // SAFETY: null is a no-op
        unsafe {
            add(std::ptr::null_mut());
            release(std::ptr::null_mut());
            hold(std::ptr::null_mut(), true);
        }
    }
}
