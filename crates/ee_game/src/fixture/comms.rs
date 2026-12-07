//! TEST ONLY: the legacy debugger harness's communications mirror (was EETestFixture.cpp's `gEETestComms` and
//! `EETestCommsRefresh`). tools/harness/game_state_probe.py reads the numbers from the mirror by its map name: their
//! state is Rust's (ee_net comms.rs), at no offset of the C++ object. The presentation bridge
//! (tools/harness/presentation_bridge.c) refreshes it before each present through [`EETestCommsRefresh`].
#![allow(non_snake_case, non_upper_case_globals)]

use core::sync::atomic::{AtomicI32, AtomicU32, AtomicU8, Ordering};

/// Snapshot of the communications mirror (for unit tests).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct EETestComms {
    pub mLastTickReceived: i32,
    pub mCTsProcessed: u32,
    pub mPaused: u8,
    pub mMultiplayer: u8,
    /// 0: no communications object
    pub mValid: u8,
}

/// Atomic-backed mirror with the exact ABI layout of [`EETestComms`] so `game_state_probe.py` reads the same bytes.
#[repr(C)]
pub struct EETestCommsMirror {
    pub mLastTickReceived: AtomicI32,
    pub mCTsProcessed: AtomicU32,
    pub mPaused: AtomicU8,
    pub mMultiplayer: AtomicU8,
    pub mValid: AtomicU8,
}

impl EETestCommsMirror {
    pub const fn new() -> Self {
        Self {
            mLastTickReceived: AtomicI32::new(0),
            mCTsProcessed: AtomicU32::new(0),
            mPaused: AtomicU8::new(0),
            mMultiplayer: AtomicU8::new(0),
            mValid: AtomicU8::new(0),
        }
    }

    pub fn store(&self, fields: Option<[u32; 4]>) {
        match fields {
            None => self.mValid.store(0, Ordering::Relaxed),
            Some([last_tick, cts, paused, multiplayer]) => {
                self.mLastTickReceived.store(last_tick as i32, Ordering::Relaxed);
                self.mCTsProcessed.store(cts, Ordering::Relaxed);
                self.mPaused.store(u8::from(paused != 0), Ordering::Relaxed);
                self.mMultiplayer.store(u8::from(multiplayer != 0), Ordering::Relaxed);
                self.mValid.store(1, Ordering::Relaxed);
            }
        }
    }
}

impl Default for EETestCommsMirror {
    fn default() -> Self {
        Self::new()
    }
}

/// The mirror the probe reads (exported unmangled only under `test_profile`).
#[cfg_attr(feature = "test_profile", no_mangle)]
pub static gEETestComms: EETestCommsMirror = EETestCommsMirror::new();

/// The communications' numbers into the mirror: `None` (no communications object) leaves only `mValid` 0.
pub fn fill(m: &mut EETestComms, fields: Option<[u32; 4]>) {
    match fields {
        None => m.mValid = 0,
        Some([last_tick, cts, paused, multiplayer]) => {
            m.mLastTickReceived = last_tick as i32;
            m.mCTsProcessed = cts;
            m.mPaused = u8::from(paused != 0);
            m.mMultiplayer = u8::from(multiplayer != 0);
            m.mValid = 1;
        }
    }
}

/// The render thread calls it, so it reads `gCommunications` only under the UI copy lock, taken without waiting (as
/// the bridge's ui_test takes it: a UI event can hold the lock while it waits for the render thread): the UI thread's
/// actions and events replace the communications object under that lock (EEAJoinOrHostAGame's delete and new when a
/// game is set up), and a read between the delete and the new (the legacy tour's crash here) used a freed object.
/// When the lock is busy the mirror keeps its last values until the next present.
#[cfg_attr(feature = "test_profile", no_mangle)]
pub extern "C" fn EETestCommsRefresh() {
    #[cfg(not(test))]
    {
        use crate::gamecpp::globals::get;
        use ee_base::ts::{EeTsSection, PlatHost};
        use ee_net::net::ffi_comms::{ee_net_comms_get, EeNetComms, EeNetCommsField as F};
        let manager = get!(gUIManager);
        if manager.is_null() {
            return;
        }
        let lock = ee_ui::direct::manager_call(manager.cast(), ee_ui::managerobj::EeUiManagerCall::UiLock, 0, 0, 0)
            as *const EeTsSection;
        // SAFETY: the UI manager's live section (or null)
        let Some(lock) = (unsafe { lock.as_ref() }) else {
            return;
        };
        if !lock.try_enter(&PlatHost) {
            return;
        }
        let communications = get!(gCommunications) as *const u8;
        let fields = (!communications.is_null()).then(|| {
            // SAFETY: NESynchronousCommunications's first member (no vtable), mComms (the Rust fields), read under
            // the lock that guards the object's replacement
            let comms = unsafe { *(communications as *const EeNetComms) };
            let get = |f| ee_net_comms_get(comms, f);
            [get(F::LastTickReceived), get(F::CtsProcessed), get(F::IsGamePaused), get(F::IsMultiplayerSession)]
        });
        gEETestComms.store(fields);
        lock.leave(&PlatHost);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_mirror_takes_the_fields_or_only_drops_its_valid_flag() {
        let mut m = EETestComms::default();
        fill(&mut m, Some([0xffff_fffe, 7, 1, 0]));
        assert_eq!(m, EETestComms { mLastTickReceived: -2, mCTsProcessed: 7, mPaused: 1, mMultiplayer: 0, mValid: 1 });
        fill(&mut m, None);
        assert_eq!((m.mValid, m.mCTsProcessed), (0, 7));
    }

    #[test]
    fn mirror_matches_c_layout() {
        assert_eq!(core::mem::size_of::<EETestCommsMirror>(), 12);
        assert_eq!(core::mem::align_of::<EETestCommsMirror>(), 4);
        assert_eq!(core::mem::offset_of!(EETestCommsMirror, mLastTickReceived), 0);
        assert_eq!(core::mem::offset_of!(EETestCommsMirror, mCTsProcessed), 4);
        assert_eq!(core::mem::offset_of!(EETestCommsMirror, mPaused), 8);
        assert_eq!(core::mem::offset_of!(EETestCommsMirror, mMultiplayer), 9);
        assert_eq!(core::mem::offset_of!(EETestCommsMirror, mValid), 10);
    }
}
