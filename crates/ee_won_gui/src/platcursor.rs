//! PlatCursor (WONLobbyPlatform.h) as a whole Rust object (R6 WON round 41): a pointer shape, one of the
//! system's or pixels (0xAARRGGBB) made into a platform cursor on first use, and the cursor last made the
//! pointer's shape (a destroyed cursor that is still the shape restores the default first).
//!
//! The C++ class keeps the type (a Cursor: the standard cursors and the components hold it by reference count)
//! and forwards here. The platform calls are platform/PlatWindow.h's, handed in by the shell (`EeWonPlatCursorFns`)
//! and made on the window system's thread as PlatGUIWindow::PlatformSetCursor makes them.

use std::ffi::c_void;
use std::sync::atomic::{AtomicPtr, Ordering};

/// `PLAT_CURSOR_HAND` (platform/PlatWindow.h): what a cursor whose pixels could not be made shows.
const PLAT_CURSOR_HAND: u32 = 1;

/// The platform's cursor calls (platform/PlatWindow.h), as the C++ shell hands them: PlatCursorSetSystem,
/// PlatCursorCreate, PlatCursorSet, PlatCursorDestroy.
#[derive(Clone, Copy)]
pub struct EeWonPlatCursorFns {
    pub set_system: fn(cursor: u32),
    pub create: fn(bgra: *const u32, width: i32, height: i32, hot_x: i32, hot_y: i32) -> *mut c_void,
    pub set: fn(cursor: *mut c_void),
    pub destroy: fn(cursor: *mut c_void),
}

/// One pointer shape.
pub struct EeWonPlatCursor {
    fns: EeWonPlatCursorFns,
    system: Option<u32>,
    pixels: Vec<u32>,
    size: [i32; 4],
    handle: usize,
    failed: bool,
}

/// The cursor last made the pointer's shape.
static APPLIED: AtomicPtr<EeWonPlatCursor> = AtomicPtr::new(std::ptr::null_mut());

impl EeWonPlatCursor {
    /// `PlatCursor::Apply`: makes it the pointer's shape (its platform cursor made on first use; a system cursor,
    /// or the hand when the pixels could not be made, otherwise).
    pub fn apply(&mut self) {
        if self.system.is_none() && self.handle == 0 && !self.failed {
            let [w, h, x, y] = self.size;
            self.handle = (self.fns.create)(self.pixels.as_ptr(), w, h, x, y) as usize;
            self.failed = self.handle == 0;
        }
        if self.handle != 0 {
            (self.fns.set)(self.handle as *mut c_void);
        } else {
            (self.fns.set_system)(self.system.unwrap_or(PLAT_CURSOR_HAND));
        }
        APPLIED.store(self, Ordering::Relaxed);
    }
}

impl Drop for EeWonPlatCursor {
    fn drop(&mut self) {
        let me: *mut EeWonPlatCursor = self;
        if APPLIED.compare_exchange(me, std::ptr::null_mut(), Ordering::Relaxed, Ordering::Relaxed).is_ok() {
            (self.fns.set)(std::ptr::null_mut());
        }
        if self.handle != 0 {
            (self.fns.destroy)(self.handle as *mut c_void);
        }
    }
}

/// A system cursor (`PlatSystemCursor`).
pub(crate) fn new_system(fns: &EeWonPlatCursorFns, cursor: u32) -> Box<EeWonPlatCursor> {
    Box::new(EeWonPlatCursor {
        fns: *fns,
        system: Some(cursor),
        pixels: Vec::new(),
        size: [0; 4],
        handle: 0,
        failed: false,
    })
}

/// A cursor of `width` x `height` pixels (copied) with its hot spot.
pub(crate) fn new_pixels(
    fns: &EeWonPlatCursorFns,
    pixels: &[u32],
    width: i32,
    height: i32,
    hot_x: i32,
    hot_y: i32,
) -> Box<EeWonPlatCursor> {
    Box::new(EeWonPlatCursor {
        fns: *fns,
        system: None,
        pixels: pixels.to_vec(),
        size: [width, height, hot_x, hot_y],
        handle: 0,
        failed: false,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    mod plat {
        use std::cell::RefCell;
        use std::ffi::c_void;
        thread_local! {
            pub static LOG: RefCell<Vec<String>> = const { RefCell::new(Vec::new()) };
            /// When set, PlatCursorCreate fails.
            pub static FAIL: RefCell<bool> = const { RefCell::new(false) };
        }
        fn log(s: String) {
            LOG.with(|l| l.borrow_mut().push(s));
        }
        pub fn set_system(c: u32) {
            log(format!("system {c}"));
        }
        pub fn create(_px: *const u32, w: i32, h: i32, x: i32, y: i32) -> *mut c_void {
            log(format!("create {w}x{h} at {x},{y}"));
            if FAIL.with(|f| *f.borrow()) {
                std::ptr::null_mut()
            } else {
                0x1000 as *mut c_void
            }
        }
        pub fn set(c: *mut c_void) {
            log(format!("set {:x}", c as usize));
        }
        pub fn destroy(c: *mut c_void) {
            log(format!("destroy {:x}", c as usize));
        }
    }
    const FNS: EeWonPlatCursorFns = EeWonPlatCursorFns {
        set_system: plat::set_system,
        create: plat::create,
        set: plat::set,
        destroy: plat::destroy,
    };

    fn take() -> Vec<String> {
        plat::LOG.with(|l| std::mem::take(&mut *l.borrow_mut()))
    }

    // one test: the applied cursor is a process-wide static
    #[test]
    fn cursors_make_apply_and_go() {
        a_pixel_cursor_is_made_once_and_destroyed();
        system_cursors_and_failed_pixels();
    }

    fn a_pixel_cursor_is_made_once_and_destroyed() {
        take();
        let px = [0xff00_00ffu32; 6];
        let mut c = new_pixels(&FNS, &px, 3, 2, 1, 0);
        c.apply();
        c.apply();
        assert_eq!(take(), ["create 3x2 at 1,0", "set 1000", "set 1000"]);
        // the shape it still is goes back to the default before the cursor goes
        drop(c);
        assert_eq!(take(), ["set 0", "destroy 1000"]);
    }

    fn system_cursors_and_failed_pixels() {
        take();
        let mut a = new_system(&FNS, 2);
        a.apply();
        assert_eq!(take(), ["system 2"]);
        plat::FAIL.with(|f| *f.borrow_mut() = true);
        let px = [1u32; 4];
        let mut b = new_pixels(&FNS, &px, 2, 2, 0, 0);
        b.apply();
        // a failed create is not tried again: the hand shows
        b.apply();
        plat::FAIL.with(|f| *f.borrow_mut() = false);
        assert_eq!(take(), ["create 2x2 at 0,0", "system 1", "system 1"]);
        // a cursor that is not the shape any more leaves the shape alone when it goes
        drop(a);
        assert_eq!(take(), Vec::<String>::new());
        drop(b);
        assert_eq!(take(), ["set 0"]);
    }
}
