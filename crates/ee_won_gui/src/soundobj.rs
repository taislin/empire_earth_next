//! The window manager's sounds (R6 WON GUI round 41): a sound (ee_won_core's `sound`) held as a RefCount
//! (`SmartPtr<Sound>`, `Sound` an empty class): no vtable, its count at +8, the kind `EE_WON_RC_SOUND` at +12
//! (`RefCount::Release` gives the last reference to `ee_won_gstr_free`, which frees it by its kind).

use std::ffi::c_void;
use std::ops::Deref;

use ee_won_core::sound::{Sound, SoundCall, SoundHook};

/// The kind of a Rust-made RefCount (the 32 bits after its count) that is a sound.
pub const EE_WON_RC_SOUND: u32 = ee_won_net::rckind::EeWonRcKind::Sound.raw();

/// One sound as a RefCount.
#[repr(C)]
pub struct EeWonSound {
    vtable: *const c_void,
    refs: i32,
    kind: u32,
    sound: Sound,
}

impl Deref for EeWonSound {
    type Target = Sound;
    fn deref(&self) -> &Sound {
        &self.sound
    }
}

fn boxed(sound: Sound) -> *mut EeWonSound {
    Box::into_raw(Box::new(EeWonSound { vtable: std::ptr::null(), refs: 0, kind: EE_WON_RC_SOUND, sound }))
}

/// A sound of the flags `flags` and the path `path`, playing through `hook`, with no reference yet (`new Sound`).
pub fn new_sound(flags: i32, path: &[u8], hook: Option<Box<dyn SoundHook>>) -> *mut EeWonSound {
    boxed(Sound::new(flags, path, hook))
}

/// `WindowManager::DecodeSound(desc)`: ee_won_core's decode, null when the decoder has no sound.
pub fn decode(flags: i32, path: &[u8]) -> *mut EeWonSound {
    ee_won_core::sound::decode(flags, path).map_or(std::ptr::null_mut(), boxed)
}

/// One of the sound's methods (nothing on a null sound).
///
/// # Safety
/// `s` is null or a live sound.
pub unsafe fn ee_won_sound_call(s: *const EeWonSound, call: SoundCall, a: isize) -> isize {
    // SAFETY: the contract; a hook does not come back into its sound
    match unsafe { s.as_ref() } {
        Some(s) => s.call(call, a),
        None => 0,
    }
}

/// Whether the RefCount `p` (live) is a Rust-made sound.
///
/// # Safety
/// `p` is a live RefCount object.
#[cfg(test)]
pub(crate) unsafe fn is_sound(p: *const c_void) -> bool {
    // SAFETY: the contract: its vtable slot, then (for one without a vtable) its kind
    !p.is_null() && unsafe { *(p as *const usize) == 0 && (*(p as *const EeWonSound)).kind == EE_WON_RC_SOUND }
}

/// A sound freed at its last reference (its hook dropped).
///
/// # Safety
/// `p` came from `new_sound` and is not used again.
pub(crate) unsafe fn free_sound(p: *mut c_void) {
    // SAFETY: the contract: made by Box
    drop(unsafe { Box::from_raw(p as *mut EeWonSound) });
}

#[cfg(test)]
#[path = "soundobj_tests.rs"]
mod tests;
