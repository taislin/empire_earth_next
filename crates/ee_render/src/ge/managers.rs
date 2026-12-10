//! The management logic of `GETextureManager` and `GEModelManager` (`GETextureManager.cpp`, `GEModelManager.cpp`):
//! the surface description a texture description asks for, the reference-count decision of a removal, and the names
//! of made textures and created models. A texture's cache name and the texture pack (its settings, a texture's name
//! in it, a load's MIP decisions) are the renderer's (`renderer::texture_files`, R4.5b step 5). The managers themselves (their caches, locks and
//! methods) are whole Rust objects since R4.3's seventh part: `manobj.rs` and `texobj.rs`.
//!
//! Not simulation code: the graphics thread and the UI load media.

#![allow(clippy::unnecessary_cast)] // c_long and c_ulong differ per target

use std::sync::atomic::{AtomicU32, Ordering};

/// `kErrorOK`.
pub const OK: i32 = 0;
/// The managers' "not managed here" result.
pub const NOT_FOUND: i32 = 3;
/// The managers' "still in use" result.
pub const IN_USE: i32 = 5;

/// `GESurface`'s A8R8G8B8, A4R4G4B4 and R5G6B5 format numbers.
pub const FORMAT_A8R8G8B8: u32 = 0;
pub const FORMAT_A4R4G4B4: u32 = 2;
pub const FORMAT_R5G6B5: u32 = 7;

/// The surface description a texture description's depth and alpha ask for (`LoadTexture`, `ReloadTexture`):
/// (pixel depth, pixel format, no alpha). 16 bits: A4R4G4B4 with alpha, else R5G6B5; otherwise 32-bit A8R8G8B8 whose
/// `mNoAlpha` is the description's lack of alpha.
pub fn surface_format(pixel_depth: u32, has_alpha: bool) -> (u32, u32, bool) {
    if pixel_depth == 16 {
        (16, if has_alpha { FORMAT_A4R4G4B4 } else { FORMAT_R5G6B5 }, false)
    } else {
        (32, FORMAT_A8R8G8B8, !has_alpha)
    }
}

/// A manager's removal of a cached object at reference count `count` (`RemoveTexture`, `RemoveModel`,
/// `RemoveAll*`): removed and released when the manager's reference is the last, else left with "in use".
pub fn remove_decision(count: u32) -> (bool, i32) {
    if count == 1 {
        (true, OK)
    } else {
        (false, IN_USE)
    }
}

static TEXTURE_NUMBER: AtomicU32 = AtomicU32::new(1);

/// `MakeTexture`'s name of the next made texture ("GETextureManager::MakeTexture(N)", `sTextureNumber` from 1).
pub fn next_made_texture_name() -> Vec<u8> {
    let n = TEXTURE_NUMBER.fetch_add(1, Ordering::Relaxed);
    format!("GETextureManager::MakeTexture({n})").into_bytes()
}

/// The tests that read or set the process-wide counters and texture pack hold this (cargo runs tests at once).
#[cfg(test)]
pub(crate) fn test_globals() -> std::sync::MutexGuard<'static, ()> {
    static GLOBALS: std::sync::Mutex<()> = std::sync::Mutex::new(());
    GLOBALS.lock().unwrap_or_else(|e| e.into_inner())
}

/// A golden replay's made-texture counter at its sequence's start.
#[cfg(test)]
pub(crate) fn set_texture_number_for_test(n: u32) {
    TEXTURE_NUMBER.store(n, Ordering::Relaxed);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn surface_formats_follow_the_depth_and_alpha() {
        assert_eq!(surface_format(16, true), (16, FORMAT_A4R4G4B4, false));
        assert_eq!(surface_format(16, false), (16, FORMAT_R5G6B5, false));
        assert_eq!(surface_format(32, true), (32, FORMAT_A8R8G8B8, false));
        assert_eq!(surface_format(32, false), (32, FORMAT_A8R8G8B8, true));
        assert_eq!(surface_format(24, false), (32, FORMAT_A8R8G8B8, true)); // anything but 16 is 32
    }

    #[test]
    fn removal_needs_the_managers_reference_to_be_the_last() {
        assert_eq!(remove_decision(1), (true, OK));
        assert_eq!(remove_decision(2), (false, IN_USE));
        assert_eq!(remove_decision(0), (false, IN_USE));
    }

    #[test]
    fn the_names_count_up() {
        let _globals = test_globals();
        let a = next_made_texture_name();
        let b = next_made_texture_name();
        assert!(a.starts_with(b"GETextureManager::MakeTexture(") && a.ends_with(b")"));
        assert_ne!(a, b);
    }
}
