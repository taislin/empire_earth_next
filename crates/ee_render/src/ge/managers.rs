//! The management logic of `GETextureManager` and the model cache (`GETextureManager.cpp`, `GEModelManager.cpp`):
//! the surface description a texture description asks for, the reference-count decision of a removal, and the names
//! of made textures and created models. A texture's cache name and the texture pack (its settings, a texture's name
//! in it, a load's MIP decisions) are the renderer's (`renderer::texture_files`, R4.5b step 5). The managers themselves (their caches, locks and
//! methods) are whole Rust objects: `texobj.rs` since R4.3's seventh part, the models' `model_cache.rs` since R4.5b step 6.
//!
//! Not simulation code: the graphics thread and the UI load media.

#![allow(clippy::unnecessary_cast)] // c_long and c_ulong differ per target

use std::collections::BTreeMap;
use std::ffi::{c_char, CStr};
use std::ops::Bound::{Excluded, Unbounded};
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

/// The dump's line of a cached model or texture (`kind`) named `name` with reference count `count`, NUL-terminated
/// (the original's `"The %s %s file is loaded in memory with a reference count of %ld.\n"`).
pub(crate) fn dump_line(kind: &str, name: &[u8], count: i32) -> Vec<u8> {
    let mut line = b"The ".to_vec();
    line.extend(name.iter().copied().take_while(|&b| b != 0));
    line.extend(format!(" {kind} file is loaded in memory with a reference count of {count}.\n").into_bytes());
    line.push(0);
    line
}

/// The C string at `s` as bytes (empty for NULL).
///
/// # Safety
/// `s` is NULL or NUL-terminated.
pub(crate) unsafe fn c_bytes<'a>(s: *const c_char) -> &'a [u8] {
    if s.is_null() {
        &[]
    } else {
        CStr::from_ptr(s).to_bytes()
    }
}

/// `bytes` NUL-terminated (a name from a C string or the counters' format: no NUL inside).
pub(crate) fn c_string(bytes: &[u8]) -> Vec<u8> {
    let mut v = Vec::with_capacity(bytes.len() + 1);
    v.extend(bytes.iter().copied().take_while(|&b| b != 0));
    v.push(0);
    v
}

/// The entry after `key` in `map` (the first for `None`): the walk of a `std::map` that its callees may change.
pub(crate) fn next_after(map: &BTreeMap<Vec<u8>, usize>, key: Option<&[u8]>) -> Option<(Vec<u8>, usize)> {
    match key {
        None => map.iter().next(),
        Some(k) => map.range::<[u8], _>((Excluded(k), Unbounded)).next(),
    }
    .map(|(k, v)| (k.clone(), *v))
}

/// A managers' dump's text written to its file (`fprintf(*(FSFileSpec*)file, "%s", text)`; nothing without a
/// stream).
///
/// # Safety
/// `file` is a live `FSFileSpec`.
pub unsafe fn write_dump(file: usize, text: &[u8]) {
    extern "C" {
        fn fputs(s: *const c_char, stream: *mut std::ffi::c_void) -> std::ffi::c_int;
    }
    let stream = ee_base::fs::CppFile(file as *mut std::ffi::c_void).as_file().as_spec().stream;
    if !stream.is_null() {
        let text = c_string(text);
        fputs(text.as_ptr().cast(), stream);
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
