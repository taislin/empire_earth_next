//! The headless simulation's switches (`platform/PlatSim.h`): plain C variables the game reads and writes, and
//! `PlatDebugOutput`'s handler. TEST ONLY; all off in EE-AOC.exe.

#![deny(unsafe_op_in_unsafe_fn)]

use std::ffi::{c_char, c_int};
use std::sync::atomic::{AtomicI32, AtomicU32, Ordering};
use std::sync::{Mutex, PoisonError};

/// `PlatDebugHandler`: NULL is the default.
pub type PlatDebugHandler = Option<unsafe extern "C" fn(*const c_char)>;

/// An atomic integer simulation switch (`get` / `set`).
#[repr(transparent)]
pub struct CVar(AtomicI32);

impl CVar {
    pub(crate) const fn new(value: c_int) -> Self {
        Self(AtomicI32::new(value))
    }

    pub fn get(&self) -> c_int {
        self.0.load(Ordering::Relaxed)
    }

    pub fn set(&self, value: c_int) {
        self.0.store(value, Ordering::Relaxed);
    }
}

/// An atomic u32 simulation switch (`get` / `set`).
#[repr(transparent)]
pub struct CVarU32(AtomicU32);

impl CVarU32 {
    pub(crate) const fn new(value: u32) -> Self {
        Self(AtomicU32::new(value))
    }

    pub fn get(&self) -> u32 {
        self.0.load(Ordering::Relaxed)
    }

    pub fn set(&self, value: u32) {
        self.0.store(value, Ordering::Relaxed);
    }
}

/// `gPlatSimAfterTick` callback type.
pub type PlatSimAfterTick = Option<unsafe extern "C" fn()>;

/// A simulation callback hook (`get` / `set`).
pub struct CVarHook(Mutex<PlatSimAfterTick>);

impl CVarHook {
    pub(crate) const fn new() -> Self {
        Self(Mutex::new(None))
    }

    pub fn get(&self) -> PlatSimAfterTick {
        *self.0.lock().unwrap_or_else(PoisonError::into_inner)
    }

    pub fn set(&self, value: PlatSimAfterTick) {
        *self.0.lock().unwrap_or_else(PoisonError::into_inner) = value;
    }
}

pub static gPlatSimMode: CVar = CVar::new(0);
pub static gPlatSimRun: CVar = CVar::new(0);
pub static gPlatSimAfterTick: CVarHook = CVarHook::new();
pub static gPlatSimSeedSet: CVar = CVar::new(0);
pub static gPlatSimSeed: CVarU32 = CVarU32::new(0);
pub static gPlatSimNoHumanDefeat: CVar = CVar::new(0);
pub static gPlatSimPortOffset: CVar = CVar::new(0);
pub static gPlatSimNoHumanDefeatHits: CVar = CVar::new(0);

/// The display EE-SIM's game sees (logical size and pixels): the one the simulation goldens were made with (the
/// harness machine's desktop until 2026-11-27, 1728x1084 at 96 DPI: a windowed game of 1382x866 in a 1382x867
/// window). The game's sizes all follow the display (`GXGameSize`, the window, the menus' width, the editor's view
/// and edge scroll, the camera's viewport), so a headless run never asks the real one: its output is the same on any
/// desktop, a remote session's or none.
pub const SIM_DISPLAY_SIZE: (c_int, c_int) = (1728, 1084);

/// `SIM_DISPLAY_SIZE` in EE-SIM (`gPlatSimMode`); None in the game, which asks the real display.
pub fn sim_display_size() -> Option<(c_int, c_int)> {
    (gPlatSimMode.get() != 0).then_some(SIM_DISPLAY_SIZE)
}

static DEBUG_HANDLER: Mutex<PlatDebugHandler> = Mutex::new(None);

pub fn PlatDebugSetHandler(handler: PlatDebugHandler) {
    *DEBUG_HANDLER.lock().unwrap_or_else(PoisonError::into_inner) = handler;
}

pub fn PlatDebugGetHandler() -> PlatDebugHandler {
    *DEBUG_HANDLER.lock().unwrap_or_else(PoisonError::into_inner)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plat_core::test_globals;
    use std::mem::{align_of, size_of};
    use std::sync::atomic::AtomicU32;

    #[test]
    fn switches_start_off_and_have_c_layouts() {
        // under the lock: message.rs's simulation_mode_writes_no_message_box sets gPlatSimMode for a moment
        let _guard = test_globals();
        assert_eq!(gPlatSimMode.get(), 0);
        assert_eq!(gPlatSimRun.get(), 0);
        assert!(gPlatSimAfterTick.get().is_none());
        assert_eq!(gPlatSimSeed.get(), 0);
        assert_eq!(gPlatSimNoHumanDefeatHits.get(), 0);
        assert_eq!(size_of::<CVar>(), size_of::<i32>());
        assert_eq!(align_of::<CVar>(), align_of::<c_int>());
        assert_eq!(size_of::<CVarU32>(), size_of::<u32>());
    }

    #[test]
    fn the_simulation_has_a_fixed_display() {
        let _guard = test_globals();
        assert_eq!(sim_display_size(), None);
        gPlatSimMode.set(1);
        assert_eq!(sim_display_size(), Some((1728, 1084)));
        gPlatSimMode.set(0);
    }

    #[test]
    fn set_is_seen_by_get() {
        let _guard = test_globals();
        gPlatSimSeedSet.set(1);
        assert_eq!(gPlatSimSeedSet.get(), 1);
        gPlatSimSeedSet.set(0);
    }

    #[test]
    fn debug_handler_set_get_and_clear() {
        static CALLS: AtomicU32 = AtomicU32::new(0);
        unsafe extern "C" fn handler(_text: *const c_char) {
            CALLS.fetch_add(1, Ordering::SeqCst);
        }
        let _guard = test_globals();
        assert!(PlatDebugGetHandler().is_none());
        PlatDebugSetHandler(Some(handler));
        unsafe { PlatDebugGetHandler().unwrap()(c"x".as_ptr()) };
        assert_eq!(CALLS.load(Ordering::SeqCst), 1);
        PlatDebugSetHandler(None);
        assert!(PlatDebugGetHandler().is_none());
    }
}
