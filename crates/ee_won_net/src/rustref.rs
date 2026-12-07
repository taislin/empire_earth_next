//! The Rust objects a reference holds (R6 WON round 34): `HTTPConnection` and `HTTPSession` (WONRouting.h) were
//! C++ classes whose whole state was a Rust object ([`EeWonHttpConn`], [`EeWonHttpSession`], httpengine.rs) and a
//! lock; they were one C++ `WonRustRef`, the `RefCount` the ops' completions and the session's map hold, its kind
//! saying which Rust object it owns. Since R6 WON lobby and network round 46 that RefCount is Rust-made ([`RcRef`]:
//! no vtable, the kind [`EeWonRcKind::RustRef`] after the count, freed by it): the C++ class is gone.

use std::ffi::c_void;
use std::ptr::null_mut;

use crate::platlock::PlatLock;

use crate::cppcore::{EeWonCoreHooks, EeWonCoreObject};
use crate::httpcpp;
use crate::httpengine::{EeWonHttpConn, EeWonHttpSession};
use crate::rckind::EeWonRcKind;

/// The kind's Rust object for the C++ reference `obj` (its calls over the core table): an `HTTPConnection`'s
/// connection (idle, pipelining on) or an `HTTPSession`'s map of connections; null for another kind.
///
/// # Safety
/// `core` is the library's static table; `obj` outlives the object.
pub unsafe fn ee_won_rustref_new(
    kind: EeWonCoreObject,
    obj: *mut c_void,
    lock: *mut c_void,
    core: *const EeWonCoreHooks,
) -> *mut c_void {
    let x: *mut c_void = match kind {
        EeWonCoreObject::HttpConn => Box::into_raw(httpcpp::new_conn(obj, core)).cast(),
        EeWonCoreObject::HttpSession => Box::into_raw(httpcpp::new_session(obj, core)).cast(),
        _ => null_mut(),
    };
    // the look-up's (objreg.rs): the kind's object and the reference's lock
    crate::objreg::enter(obj, kind, x);
    crate::objreg::enter(obj, EeWonCoreObject::Lock, lock);
    x
}

/// The reference's destructor: the connection's socket, queues and completions, or the session's map.
///
/// # Safety
/// `p` is null or the object `ee_won_rustref_new` made for `kind`, not used again.
pub unsafe fn ee_won_rustref_free(kind: EeWonCoreObject, p: *mut c_void) {
    if p.is_null() {
        return;
    }
    crate::objreg::leave_object(p);
    match kind {
        // SAFETY: the contract
        EeWonCoreObject::HttpConn => drop(unsafe { Box::from_raw(p.cast::<EeWonHttpConn>()) }),
        EeWonCoreObject::HttpSession => drop(unsafe { Box::from_raw(p.cast::<EeWonHttpSession>()) }),
        _ => {}
    }
}

/// A Rust-made reference (laid out as the C++ `WonRustRef` was, but for its vtable): the RefCount's head, which
/// object it owns, the object and its lock.
#[repr(C)]
struct RcRef {
    vtable: *const c_void,
    refs: i32,
    kind: u32,
    which: EeWonCoreObject,
    imp: *mut c_void,
    lock: PlatLock,
}

/// A new Rust-made reference owning a new object of the kind `which` (`HttpConn` or `HttpSession`), its calls over
/// the core table; no reference taken yet (a `new` one).
///
/// # Safety
/// `core` is the library's static table.
pub unsafe fn ee_won_rustref_make(which: EeWonCoreObject, core: *const EeWonCoreHooks) -> *mut c_void {
    let r = Box::into_raw(Box::new(RcRef {
        vtable: std::ptr::null(),
        refs: 0,
        kind: EeWonRcKind::RustRef.raw(),
        which,
        imp: null_mut(),
        // destroyed by free_rc, after the object
        lock: PlatLock::new(),
    }));
    // SAFETY: the new reference (the object may lock it: the lock is made first)
    unsafe {
        (*r).imp = ee_won_rustref_new(which, r.cast(), (*r).lock.raw().cast(), core);
    }
    r.cast()
}

/// The core table's `new_http_conn`: a new connection's reference (no reference taken yet).
///
/// # Safety
/// The core table is bound.
pub unsafe extern "C" fn ee_won_rustref_new_conn() -> *mut c_void {
    let core = crate::cppcore::core().map_or(std::ptr::null(), |c| c as *const EeWonCoreHooks);
    // SAFETY: the bound table
    unsafe { ee_won_rustref_make(EeWonCoreObject::HttpConn, core) }
}

/// A reference [`ee_won_rustref_make`] made, freed at its last reference: its object, then its lock.
///
/// # Safety
/// `p` came from [`ee_won_rustref_make`], not used after.
pub unsafe fn free_rc(p: *mut c_void) {
    // SAFETY: the contract: made by Box
    let r = unsafe { Box::from_raw(p as *mut RcRef) };
    // SAFETY: its object; then its lock, with the box
    unsafe { ee_won_rustref_free(r.which, r.imp) };
    drop(r);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn another_kind_has_no_object() {
        // SAFETY: no object is made or freed for these kinds
        unsafe {
            assert!(ee_won_rustref_new(EeWonCoreObject::Lock, null_mut(), null_mut(), std::ptr::null()).is_null());
            ee_won_rustref_free(EeWonCoreObject::Op, null_mut());
            ee_won_rustref_free(EeWonCoreObject::HttpConn, null_mut());
        }
    }
}
