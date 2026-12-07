//! POSIX: the game's paths on the native file system, through PlatPath (`plat_core::path`). Isolated here so that
//! the unit tests can substitute a stand-in for it.

use std::ffi::{c_char, CStr, CString};

// PlatPath's native paths are bounded by the game's PLAT_MAX_PATH plus a native root; this is far above both.
#[cfg(not(test))]
const NATIVE_CAPACITY: usize = 16 * 1024;

#[cfg(not(test))]
use crate::plat_core::path::{PlatPathFromNative, PlatPathToNative};

/// `PlatPosix::ResolvePath`: the native path of a game path -> `None` (with the last error set) when the path is
/// empty, NULL or too long.
///
/// # Safety
/// `path` must be NULL or a valid NUL-terminated string.
pub unsafe fn to_native(path: *const c_char) -> Option<CString> {
    #[cfg(not(test))]
    {
        let mut buffer = vec![0u8; NATIVE_CAPACITY];
        let n = PlatPathToNative(path, buffer.as_mut_ptr().cast(), NATIVE_CAPACITY as u32);
        if n == 0 {
            return None;
        }
        buffer.truncate(n as usize);
        CString::new(buffer).ok()
    }
    #[cfg(test)]
    {
        if path.is_null() {
            crate::plat_sys::last_error::set(crate::plat_sys::last_error::ERROR_PATH_NOT_FOUND);
            return None;
        }
        stand_in::to_native_bytes(CStr::from_ptr(path).to_bytes())
    }
}

/// `PlatPosix::GameForm`: the game form of a native absolute path -> `None` (with the last error set) when no volume
/// contains it.
pub fn to_game_form(native: &CStr) -> Option<Vec<u8>> {
    #[cfg(not(test))]
    {
        let mut buffer = vec![0u8; NATIVE_CAPACITY];
        // SAFETY: `native` is NUL-terminated, the buffer holds NATIVE_CAPACITY bytes.
        let n = unsafe { PlatPathFromNative(native.as_ptr(), buffer.as_mut_ptr().cast(), NATIVE_CAPACITY as u32) };
        if n == 0 {
            return None;
        }
        buffer.truncate(n as usize);
        Some(buffer)
    }
    #[cfg(test)]
    {
        Some(stand_in::to_game_form_bytes(native.to_bytes()))
    }
}

/// A stand-in for PlatPath in `cargo test`: volumes map to the root, separators become '/', no case lookup (that is
/// PlatPath's job and its own tests'), the tail as written.
#[cfg(test)]
mod stand_in {
    use std::ffi::CString;

    pub fn to_native_bytes(path: &[u8]) -> Option<CString> {
        if path.is_empty() {
            crate::plat_sys::last_error::set(crate::plat_sys::last_error::ERROR_PATH_NOT_FOUND);
            return None;
        }
        let mut text = path.to_vec();
        if text.len() >= 2 && text[0].is_ascii_alphabetic() && text[1] == b':' {
            text.drain(..2);
        }
        let mut out: Vec<u8> = text.iter().map(|&c| if c == b'\\' { b'/' } else { c }).collect();
        while out.len() > 1 && out.last() == Some(&b'/') {
            out.pop();
        }
        if out.first() != Some(&b'/') {
            let mut full = std::env::current_dir().expect("cwd").into_os_string().into_encoded_bytes();
            full.push(b'/');
            full.extend_from_slice(&out);
            out = full;
        }
        CString::new(out).ok()
    }

    pub fn to_game_form_bytes(bytes: &[u8]) -> Vec<u8> {
        let mut out = b"C:".to_vec();
        out.extend(bytes.iter().map(|&c| if c == b'/' { b'\\' } else { c }));
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn stubs_map_a_game_path_both_ways() {
        let native = stand_in::to_native_bytes(b"C:\\tmp\\x\\").unwrap();
        assert_eq!(native.as_bytes(), b"/tmp/x");
        let game = to_game_form(&native).unwrap();
        assert_eq!(game, b"C:\\tmp\\x");
    }

    #[test]
    fn empty_path_fails_with_the_error_set() {
        assert!(stand_in::to_native_bytes(b"").is_none());
        assert_eq!(crate::plat_sys::last_error::get(), crate::plat_sys::last_error::ERROR_PATH_NOT_FOUND);
    }
}
