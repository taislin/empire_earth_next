//! WONGUI's cursors as one Rust object (R6 WON GUI round 35).
//!
//! The original had `Cursor` (no native cursor, no component) and three subclasses: the platform's (MSCursor; the
//! port's PlatCursor over [`crate::platcursor`]), `CursorRef` (holds another cursor and answers with it: what the
//! standard cursors' table holds, so setting a standard cursor changes it for everyone who took the table's) and
//! `ComponentCursor` (a component drawn at the mouse, with its hot spot). Here a cursor is its kind; the C++ class is
//! one handle (the reference count, this object). The table of standard cursors is here too.
//!
//! The cursors and components a cursor holds are C++ reference-counted objects: the host adds and drops the
//! references, makes the handle of a new `CursorRef` and asks another cursor's handle (`GetNative`,
//! `GetComponent`). No reference to a cursor lives across a call out.
use crate::platcursor::{new_pixels, new_system, EeWonPlatCursor, EeWonPlatCursorFns};
use std::collections::BTreeMap;
use std::sync::atomic::{AtomicIsize, AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, OnceLock, Weak};

/// What a cursor asks of the C++ (`a` a `Cursor*` unless said).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EeWonCursorOp {
    /// `((Cursor*)a)->AddRef()`.
    Hold = 1,
    /// `((Cursor*)a)->Release()`.
    Release,
    /// `((Component*)a)->AddRef()`.
    CompHold,
    /// `((Component*)a)->Release()`.
    CompRelease,
    /// `((Cursor*)a)->GetNative()`.
    Native,
    /// `((Cursor*)a)->GetComponent(*(int*)b, *(int*)c)`.
    Component,
    /// `new Cursor((EeWonCursor*)a)`: the handle of a new cursor (no reference yet).
    Wrap,
    /// `((Cursor*)a)->mRust`.
    RustOf,
}

/// The host of [`EeWonCursorOp`].
pub type EeWonCursorHost = Option<fn(op: EeWonCursorOp, a: isize, b: isize, c: isize) -> isize>;

#[allow(dead_code)]
enum Kind {
    /// `Cursor` itself.
    Plain,
    /// The platform's cursor (owned; its address is the platform module's "applied" mark).
    Plat(Mutex<Box<EeWonPlatCursor>>),
    /// `CursorRef`: `mCursor`, held (0: none).
    Ref(AtomicIsize),
    /// `ComponentCursor`: `mComponent` (held; 0: none), `mMouseX`, `mMouseY`.
    Component(isize, i32, i32),
}

/// One cursor.
pub struct EeWonCursor {
    id: usize,
    host: EeWonCursorHost,
    kind: Kind,
}

impl Drop for EeWonCursor {
    fn drop(&mut self) {
        if let Ok(mut g) = by_id().lock() {
            g.remove(&self.id);
        }
        match &self.kind {
            Kind::Plain | Kind::Plat(_) => {}
            Kind::Ref(inner) => {
                let v = inner.swap(0, Ordering::Relaxed);
                if v != 0 {
                    self.host(EeWonCursorOp::Release, v, 0, 0);
                }
            }
            Kind::Component(comp, _, _) => {
                if *comp != 0 {
                    self.host(EeWonCursorOp::CompRelease, *comp, 0, 0);
                }
            }
        }
    }
}

/// Shared reference to a cursor (`Arc<EeWonCursor>`).
#[derive(Clone)]
pub struct CursorRef(Arc<EeWonCursor>);

impl std::ops::Deref for CursorRef {
    type Target = EeWonCursor;
    fn deref(&self) -> &EeWonCursor {
        &self.0
    }
}

impl CursorRef {
    /// Stable non-zero identifier for this cursor.
    pub fn id(&self) -> usize {
        self.0.id
    }

    /// Parks this owned reference so a `Wrap` host call can take ownership by id.
    pub(crate) fn park_for_wrap(self) -> usize {
        let id = self.0.id;
        if let Ok(mut g) = pending().lock() {
            g.insert(id, self);
        }
        id
    }

    /// Applies this cursor if it is a platform cursor.
    pub fn apply(&self, show: unsafe extern "C" fn(show: i32)) {
        if let Kind::Plat(p) = &self.0.kind {
            // SAFETY: the platform's call
            unsafe { show(1) };
            p.lock().unwrap_or_else(|e| e.into_inner()).apply();
        }
    }
}

static NEXT_ID: AtomicUsize = AtomicUsize::new(1);

fn by_id() -> &'static Mutex<BTreeMap<usize, Weak<EeWonCursor>>> {
    static MAP: OnceLock<Mutex<BTreeMap<usize, Weak<EeWonCursor>>>> = OnceLock::new();
    MAP.get_or_init(|| Mutex::new(BTreeMap::new()))
}

fn pending() -> &'static Mutex<BTreeMap<usize, CursorRef>> {
    static MAP: OnceLock<Mutex<BTreeMap<usize, CursorRef>>> = OnceLock::new();
    MAP.get_or_init(|| Mutex::new(BTreeMap::new()))
}

/// Looks up a live cursor by its id (`CursorRef::id`).
pub fn from_id(id: usize) -> Option<CursorRef> {
    by_id().lock().ok()?.get(&id)?.upgrade().map(CursorRef)
}

/// Takes a parked cursor created for `EeWonCursorOp::Wrap`.
pub(crate) fn take_pending(id: usize) -> Option<CursorRef> {
    pending().lock().ok()?.remove(&id)
}

impl EeWonCursor {
    fn host(&self, op: EeWonCursorOp, a: isize, b: isize, c: isize) -> isize {
        use EeWonCursorOp as O;
        if let O::Hold | O::Release | O::CompHold | O::CompRelease = op {
            if let Some(r) = crate::gamewin::rf(a, matches!(op, O::Hold | O::CompHold)) {
                return r;
            }
        }
        match self.host {
            Some(h) => h(op, a, b, c),
            None => 0,
        }
    }

    /// `GetNative()`: the platform cursor is itself (`me`, its handle); a reference answers with its cursor's;
    /// the others have none.
    pub fn native(&self, me: isize) -> isize {
        match &self.kind {
            Kind::Plat(_) => me,
            Kind::Ref(c) => {
                let inner = c.load(Ordering::Relaxed);
                if inner != 0 {
                    self.host(EeWonCursorOp::Native, inner, 0, 0)
                } else {
                    0
                }
            }
            _ => 0,
        }
    }

    /// `GetComponent(x, y)`: a component cursor's component and hot spot; a reference answers with its cursor's;
    /// the others have none (the outs untouched).
    ///
    /// # Safety
    /// `x` and `y` are writable.
    pub unsafe fn component(&self, x: *mut i32, y: *mut i32) -> isize {
        match &self.kind {
            Kind::Component(comp, mx, my) => {
                // SAFETY: the contract
                unsafe {
                    *x = *mx;
                    *y = *my;
                }
                *comp
            }
            Kind::Ref(c) => {
                let inner = c.load(Ordering::Relaxed);
                if inner != 0 {
                    self.host(EeWonCursorOp::Component, inner, x as isize, y as isize)
                } else {
                    0
                }
            }
            _ => 0,
        }
    }

    /// `CursorRef::SetCursor(cursor)`: the SmartPtr's assignment (nothing for the same cursor; the old one
    /// released, then the new one held).
    pub fn set_inner(&self, cursor: isize) {
        let Kind::Ref(c) = &self.kind else { return };
        let old = c.load(Ordering::Relaxed);
        if old == cursor {
            return;
        }
        if old != 0 {
            self.host(EeWonCursorOp::Release, old, 0, 0);
        }
        if cursor != 0 {
            self.host(EeWonCursorOp::Hold, cursor, 0, 0);
        }
        c.store(cursor, Ordering::Relaxed);
    }
}

fn boxed(host: EeWonCursorHost, kind: Kind) -> CursorRef {
    let id = NEXT_ID.fetch_add(1, Ordering::Relaxed);
    let arc = Arc::new(EeWonCursor { id, host, kind });
    if let Ok(mut g) = by_id().lock() {
        g.insert(id, Arc::downgrade(&arc));
    }
    CursorRef(arc)
}

/// `Cursor()`: no native cursor, no component.
#[cfg(test)]
pub(crate) fn new_plain() -> CursorRef {
    boxed(None, Kind::Plain)
}

/// `PlatCursor(inSystem)`: a system cursor (`PlatSystemCursor`).
pub(crate) fn new_system_cursor(fns: &EeWonPlatCursorFns, cursor: u32) -> CursorRef {
    boxed(None, Kind::Plat(Mutex::new(new_system(fns, cursor))))
}

/// `PlatCursor(inPixels, inWidth, inHeight, inHotX, inHotY)` from a slice.
pub(crate) fn new_pixels_cursor(
    fns: &EeWonPlatCursorFns,
    px: &[u32],
    width: i32,
    height: i32,
    hot_x: i32,
    hot_y: i32,
) -> CursorRef {
    boxed(None, Kind::Plat(Mutex::new(new_pixels(fns, px, width, height, hot_x, hot_y))))
}

/// `CursorRef(cursor)`: holds the cursor (NULL: none).
pub fn new_ref(host: EeWonCursorHost, cursor: isize) -> CursorRef {
    let c = boxed(host, Kind::Ref(AtomicIsize::new(cursor)));
    if cursor != 0 {
        c.host(EeWonCursorOp::Hold, cursor, 0, 0);
    }
    c
}

/// `ComponentCursor(component, mouseX, mouseY)`: holds the component (NULL: none).
pub(crate) fn new_component(host: EeWonCursorHost, component: isize, x: i32, y: i32) -> CursorRef {
    let c = boxed(host, Kind::Component(component, x, y));
    if component != 0 {
        c.host(EeWonCursorOp::CompHold, component, 0, 0);
    }
    c
}

/// `Cursor::GetStandardCursor(type)`: the table's cursor (a reference to the one last set), NULL when none was set.
static STANDARD: Mutex<[isize; 7]> = Mutex::new([0; 7]);

fn slot(kind: i32) -> Option<usize> {
    usize::try_from(kind).ok().filter(|&i| i < 7)
}

/// `Cursor::GetStandardCursor(type)`: the table's cursor (a reference to the one last set), NULL when none was set.
pub(crate) fn ee_won_cursor_standard(kind: i32) -> isize {
    slot(kind).map_or(0, |i| STANDARD.lock().unwrap_or_else(|e| e.into_inner())[i])
}

/// `Cursor::SetStandardCursor(type, cursor)`: the first time the table gets a new reference to the cursor (held);
/// afterwards that reference is pointed at the new cursor, so everyone who took the table's cursor follows.
pub(crate) fn ee_won_cursor_set_standard(host: EeWonCursorHost, kind: i32, cursor: isize) {
    let (Some(i), Some(h)) = (slot(kind), host) else { return };
    let have = STANDARD.lock().unwrap_or_else(|e| e.into_inner())[i];
    if have == 0 {
        let r = new_ref(host, cursor).park_for_wrap() as isize;
        let made = {
            let made = h(EeWonCursorOp::Wrap, r, 0, 0);
            h(EeWonCursorOp::Hold, made, 0, 0);
            made
        };
        STANDARD.lock().unwrap_or_else(|e| e.into_inner())[i] = made;
    } else {
        let r = h(EeWonCursorOp::RustOf, have, 0, 0) as usize;
        if let Some(cur) = from_id(r) {
            cur.set_inner(cursor);
        }
    }
}

/// PlatWindowManager's constructor: the standard cursors, the WON hand from its bits (32 x 32, hot spot 12, 4;
/// platimg.rs), the others the system's (`PLAT_CURSOR_ARROW`, `_IBEAM`, `_SIZE_WE`, `_SIZE_NS`, `_SIZE_ALL`), set in
/// the original's order.
pub(crate) fn ee_won_cursor_install_standard(host: EeWonCursorHost, fns: &EeWonPlatCursorFns) {
    let Some(h) = host else { return };
    let hand = crate::platimg::hand_cursor();
    // (StandardCursor, the cursor): Hand, Arrow, IBeam, EastWest, NorthSouth, NorthSouthEastWest
    let first = new_pixels_cursor(fns, &hand, 32, 32, 12, 4).park_for_wrap() as isize;
    let rest = [(0, 0u32), (2, 2), (3, 3), (4, 4), (5, 5)];
    let wrapped_first = h(EeWonCursorOp::Wrap, first, 0, 0);
    ee_won_cursor_set_standard(host, 1, wrapped_first);
    for (kind, system) in rest {
        let c = new_system_cursor(fns, system).park_for_wrap() as isize;
        let w = h(EeWonCursorOp::Wrap, c, 0, 0);
        ee_won_cursor_set_standard(host, kind, w);
    }
}

/// The kind of a Rust-made cursor handle (R6 WON GUI round 49: the game's `new Cursor((EeWonCursor*)a)`).
pub const EE_WON_RC_CURSOR: u32 = ee_won_net::rckind::EeWonRcKind::Cursor.raw();

/// A Rust-made `Cursor` handle: RefCount's head, then its owned [`CursorRef`].
#[repr(C)]
struct MadeCursor {
    vtable: *const std::ffi::c_void,
    refs: i32,
    kind: u32,
    rust: CursorRef,
}

/// Wraps a [`CursorRef`] in a new `MadeCursor` handle (0 refs).
pub(crate) fn wrap_made(rust: CursorRef) -> isize {
    Box::into_raw(Box::new(MadeCursor { vtable: std::ptr::null(), refs: 0, kind: EE_WON_RC_CURSOR, rust })) as isize
}

/// A live `MadeCursor` handle's [`CursorRef`].
fn handle_cursor(handle: isize) -> Option<CursorRef> {
    if handle == 0 {
        return None;
    }
    // SAFETY: a live MadeCursor handle
    Some(unsafe { &*(handle as *const MadeCursor) }.rust.clone())
}

/// `GetNative()` on a live `MadeCursor` handle.
pub(crate) fn handle_native(handle: isize) -> isize {
    handle_cursor(handle).map_or(0, |cur| cur.native(handle))
}

/// `GetComponent(x, y)` on a live `MadeCursor` handle.
///
/// # Safety
/// `x` and `y` are writable.
pub(crate) unsafe fn handle_component(handle: isize, x: *mut i32, y: *mut i32) -> isize {
    // SAFETY: the contract
    handle_cursor(handle).map_or(0, |cur| unsafe { cur.component(x, y) })
}

/// Applies a live `MadeCursor` handle if it is a platform cursor.
pub(crate) fn handle_apply(handle: isize, show: unsafe extern "C" fn(show: i32)) {
    if let Some(cur) = handle_cursor(handle) {
        cur.apply(show);
    }
}

/// The game's cursor host (WindowManager.cpp's WONCursorHost until R6 WON GUI round 49): the references through the
/// game's RefCount, another handle's answers from its Rust cursor, a new handle Rust-made.
pub(crate) fn ee_won_cursor_game_host(op: EeWonCursorOp, a: isize, b: isize, c: isize) -> isize {
    use EeWonCursorOp as O;
    match op {
        O::Hold | O::CompHold => crate::gamewin::rf(a, true).unwrap_or(0),
        O::Release | O::CompRelease => crate::gamewin::rf(a, false).unwrap_or(0),
        O::Native => handle_native(a),
        // SAFETY: `b` and `c` the writable hot spot (the op's contract)
        O::Component => unsafe { handle_component(a, b as *mut i32, c as *mut i32) },
        O::Wrap => take_pending(a as usize).map_or(0, wrap_made),
        O::RustOf => handle_cursor(a).map_or(0, |cur| cur.id() as isize),
    }
}

/// A Rust-made handle freed at its last reference: its Rust cursor goes (Cursor's destructor).
///
/// # Safety
/// `p` came from [`wrap_made`] and is not used again.
pub(crate) unsafe fn free_made(p: *mut std::ffi::c_void) {
    // SAFETY: the contract: made by Box
    let _m = unsafe { Box::from_raw(p as *mut MadeCursor) };
}

#[cfg(test)]
#[path = "cursorobj_tests.rs"]
mod tests;
