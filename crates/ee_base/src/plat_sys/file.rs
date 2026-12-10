//! PlatFile (`include/platform/PlatFile.h`): files, directories, directory search. Paths are byte strings in the
//! game's form: Win32 hands them to the ANSI file functions unchanged, POSIX resolves them first (`native_path`).
//!
//! # FFI containment and invariants
//! - `imp` (`file_win32.rs` / `file_posix.rs`) isolates all OS file-system syscalls (`CreateFileA`, `FindFirstFileA`,
//!   `CreateFileMappingA` on Windows; `open`, `opendir`, `mmap` on POSIX).
//! - Handle encoding on Win32: `PlatFile*` is the Win32 file `HANDLE`, `PlatFind*` is the search `HANDLE`, and
//!   `PlatFileMapping*` is the mapping `HANDLE`. On POSIX, each is a heap-allocated record freed by its matching
//!   close/unmap call.
//! - `PlatFOpen` returns a CRT `FILE*` (used by callers needing C stdio text-mode semantics).

#[cfg(unix)]
#[path = "file_posix.rs"]
mod platform;
#[cfg(windows)]
#[path = "file_win32.rs"]
mod platform;

/// Platform file operations plus the C-API `Plat*` wrappers (defined once across POSIX and Win32).
pub mod imp {
    pub use super::platform::*;
    use crate::plat_sys::constants::{PlatFileResult, PlatFindData, PLAT_ATTR_INVALID};
    use std::ffi::{c_char, c_void, CStr};
    use std::ptr::null_mut;

    fn set_path_not_found() {
        #[cfg(unix)]
        crate::plat_sys::last_error::set(crate::plat_sys::last_error::ERROR_PATH_NOT_FOUND);
    }

    pub unsafe fn PlatPathGetAttributes(path: *const c_char) -> u32 {
        if path.is_null() {
            set_path_not_found();
            return PLAT_ATTR_INVALID;
        }
        path_get_attributes(CStr::from_ptr(path))
    }

    pub unsafe fn PlatPathSetAttributes(path: *const c_char, attributes: u32) -> i32 {
        if path.is_null() {
            set_path_not_found();
            return 0;
        }
        i32::from(path_set_attributes(CStr::from_ptr(path), attributes))
    }

    pub unsafe fn PlatDeleteFile(path: *const c_char) -> i32 {
        if path.is_null() {
            set_path_not_found();
            return 0;
        }
        i32::from(delete_file(CStr::from_ptr(path)))
    }

    pub unsafe fn PlatCreateDirectory(path: *const c_char) -> PlatFileResult {
        if path.is_null() {
            set_path_not_found();
            return PlatFileResult::NativeError;
        }
        create_directory(CStr::from_ptr(path))
    }

    pub unsafe fn PlatGetCurrentDirectory(path: *mut c_char, size: u32) -> u32 {
        let out = if size == 0 || path.is_null() {
            &mut []
        } else {
            std::slice::from_raw_parts_mut(path.cast::<u8>(), size as usize)
        };
        get_current_directory(out)
    }

    pub unsafe fn PlatFileOpen(path: *const c_char, access: u32) -> *mut PlatFile {
        if path.is_null() {
            set_path_not_found();
            return null_mut();
        }
        file_open(CStr::from_ptr(path), access)
    }

    pub unsafe fn PlatFOpen(path: *const c_char, mode: *const c_char) -> *mut c_void {
        if mode.is_null() {
            return null_mut();
        }
        if path.is_null() {
            set_path_not_found();
            return null_mut();
        }
        fopen(CStr::from_ptr(path), CStr::from_ptr(mode))
    }

    pub unsafe fn PlatFileClose(file: *mut PlatFile) -> i32 {
        i32::from(file_close(file))
    }

    pub unsafe fn PlatFileGetSize(file: *mut PlatFile) -> u32 {
        file_get_size(file)
    }

    pub unsafe fn PlatFileGetWriteTime(file: *mut PlatFile, time: *mut u64) -> i32 {
        match file_get_write_time(file) {
            Some(t) => {
                *time = t;
                1
            }
            None => 0,
        }
    }

    pub unsafe fn PlatFindFirst(pattern: *const c_char, out: *mut PlatFindData) -> *mut PlatFind {
        if pattern.is_null() {
            #[cfg(unix)]
            crate::plat_sys::last_error::set(crate::plat_sys::last_error::ERROR_FILE_NOT_FOUND);
            return null_mut();
        }
        find_first(CStr::from_ptr(pattern), &mut *out)
    }

    pub unsafe fn PlatFindNext(find: *mut PlatFind, out: *mut PlatFindData) -> PlatFileResult {
        find_next(find, &mut *out)
    }

    pub unsafe fn PlatFindClose(find: *mut PlatFind) {
        find_close(find);
    }
}

/// Safe Rust wrappers over `PlatFile` path operations (slice / `&CStr` inputs instead of raw pointers).
pub mod safe {
    pub use super::platform::{
        copy_file, create_directory, create_temp_file, delete_file, file_create_new, file_exists, file_open,
        find_first, fopen, get_current_directory, get_temp_directory, path_get_attributes, path_set_attributes,
        read_bytes, read_text, remove_directory,
    };
}

#[cfg(test)]
#[path = "file_tests.rs"]
mod tests;
