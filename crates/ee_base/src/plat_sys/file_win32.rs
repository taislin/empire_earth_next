//! PlatFile on Win32: the ANSI file functions the engine called itself before, with the same arguments. A `PlatFile*`
//! is the file HANDLE, a `PlatFind*` the search HANDLE, a `PlatFileMapping*` the mapping HANDLE.

use crate::plat_sys::constants::*;
use std::ffi::{c_void, CStr};
use std::ptr::{null, null_mut};
use windows_sys::Win32::Foundation::{
    CloseHandle, GetLastError, SetLastError, ERROR_ALREADY_EXISTS, ERROR_FILE_EXISTS, ERROR_INVALID_NAME,
    ERROR_NO_MORE_FILES, ERROR_PATH_NOT_FOUND, FILETIME, GENERIC_READ, GENERIC_WRITE, HANDLE, INVALID_HANDLE_VALUE,
};
use windows_sys::Win32::Storage::FileSystem::{
    CopyFileA, CreateDirectoryA, CreateFileA, DeleteFileA, FindClose, FindFirstFileA, FindNextFileA,
    GetFileAttributesA, GetFileSize, GetFileTime, GetTempFileNameA, GetTempPathA, ReadFile, RemoveDirectoryA,
    SetEndOfFile, SetFileAttributesA, SetFilePointer, WriteFile, CREATE_NEW, FILE_ATTRIBUTE_NORMAL, FILE_BEGIN,
    FILE_CURRENT, FILE_END, FILE_FLAG_SEQUENTIAL_SCAN, FILE_SHARE_READ, OPEN_EXISTING, WIN32_FIND_DATAA,
};
use windows_sys::Win32::System::Environment::GetCurrentDirectoryA;
use windows_sys::Win32::System::Memory::{
    CreateFileMappingA, MapViewOfFile, UnmapViewOfFile, FILE_MAP_READ, MEMORY_MAPPED_VIEW_ADDRESS, PAGE_READONLY,
    SEC_COMMIT,
};

/// Opaque: the file HANDLE.
pub struct PlatFile {
    _opaque: u8,
}
/// Opaque: the mapping HANDLE.
pub struct PlatFileMapping {
    _opaque: u8,
}
/// Opaque: the search HANDLE.
pub struct PlatFind {
    _opaque: u8,
}

fn handle(file: *mut PlatFile) -> HANDLE {
    file.cast()
}

fn copy_find_data(data: &WIN32_FIND_DATAA, out: &mut PlatFindData) {
    let end = data.cFileName.iter().position(|&b| b == 0).unwrap_or(data.cFileName.len());
    let len = end.min(PLAT_MAX_PATH - 1);
    for (dst, &src) in out.mName[..len].iter_mut().zip(&data.cFileName[..len]) {
        *dst = src as u8;
    }
    out.mName[len..].fill(0);
    out.mAttributes = data.dwFileAttributes;
}

/// Reads a game path as raw bytes, returning `None` on failure.
pub fn read_bytes(path: &[u8]) -> Option<Vec<u8>> {
    let s = std::str::from_utf8(path).ok()?;
    std::fs::read(s).ok()
}

/// Reads a game path in CRT text mode (CR LF collapsed to LF), returning `None` on failure.
pub fn read_text(path: &[u8]) -> Option<Vec<u8>> {
    read_bytes(path).map(|raw| crate::plat_sys::text_mode::filter_crlf(&raw))
}

/// Returns whether a game path can be opened for reading.
pub fn file_exists(path: &[u8]) -> bool {
    let Ok(s) = std::str::from_utf8(path) else { return false };
    std::fs::File::open(s).is_ok()
}

pub fn path_get_attributes(path: &CStr) -> u32 {
    // SAFETY: `path` is NUL-terminated.
    unsafe { GetFileAttributesA(path.as_ptr().cast()) }
}

pub fn path_set_attributes(path: &CStr, attributes: u32) -> bool {
    // SAFETY: `path` is NUL-terminated.
    unsafe { SetFileAttributesA(path.as_ptr().cast(), attributes) != 0 }
}

pub fn delete_file(path: &CStr) -> bool {
    // SAFETY: `path` is NUL-terminated.
    unsafe { DeleteFileA(path.as_ptr().cast()) != 0 }
}

pub fn copy_file(source: &CStr, destination: &CStr, fail_if_exists: bool) -> bool {
    // SAFETY: `source` and `destination` are NUL-terminated.
    unsafe { CopyFileA(source.as_ptr().cast(), destination.as_ptr().cast(), i32::from(fail_if_exists)) != 0 }
}

pub fn create_directory(path: &CStr) -> PlatFileResult {
    // SAFETY: `path` is NUL-terminated.
    unsafe {
        if CreateDirectoryA(path.as_ptr().cast(), null()) != 0 {
            return PlatFileResult::Ok;
        }
        if GetLastError() == ERROR_ALREADY_EXISTS {
            PlatFileResult::Exists
        } else {
            PlatFileResult::NativeError
        }
    }
}

pub fn remove_directory(path: &CStr) -> bool {
    // SAFETY: `path` is NUL-terminated.
    unsafe { RemoveDirectoryA(path.as_ptr().cast()) != 0 }
}

pub fn get_current_directory(out: &mut [u8]) -> u32 {
    // SAFETY: `out` is writable for `out.len()` bytes (or null when empty).
    let ptr = if out.is_empty() { null_mut() } else { out.as_mut_ptr() };
    unsafe { GetCurrentDirectoryA(out.len() as u32, ptr) }
}

pub fn get_temp_directory(out: &mut [u8]) -> u32 {
    // SAFETY: `out` is writable for `out.len()` bytes.
    unsafe { GetTempPathA(out.len() as u32, out.as_mut_ptr()) }
}

pub fn create_temp_file(directory: &CStr, prefix: &CStr, out: &mut [u8]) -> bool {
    if out.len() < PLAT_MAX_PATH {
        return false;
    }
    // SAFETY: `directory` and `prefix` are NUL-terminated; `out` holds at least `MAX_PATH` bytes.
    unsafe { GetTempFileNameA(directory.as_ptr().cast(), prefix.as_ptr().cast(), 0, out.as_mut_ptr()) != 0 }
}

pub fn file_open(path: &CStr, access: u32) -> *mut PlatFile {
    let mut desired = 0u32;
    if access & PLAT_FILE_READ != 0 {
        desired |= GENERIC_READ;
    }
    if access & PLAT_FILE_WRITE != 0 {
        desired |= GENERIC_WRITE;
    }
    // SAFETY: `path` is NUL-terminated.
    let file = unsafe {
        CreateFileA(
            path.as_ptr().cast(),
            desired,
            FILE_SHARE_READ,
            null(),
            OPEN_EXISTING,
            FILE_FLAG_SEQUENTIAL_SCAN,
            null_mut(),
        )
    };
    if file == INVALID_HANDLE_VALUE {
        null_mut()
    } else {
        file.cast()
    }
}

/// fopen unchanged: a text mode's CR LF is the CRT's.
pub fn fopen(path: &CStr, mode: &CStr) -> *mut c_void {
    // SAFETY: `path` and `mode` are NUL-terminated.
    unsafe { libc::fopen(path.as_ptr(), mode.as_ptr()).cast() }
}

pub fn file_create_new(path: &CStr) -> PlatFileResult {
    // SAFETY: `path` is NUL-terminated.
    unsafe {
        let file = CreateFileA(path.as_ptr().cast(), 0, 0, null(), CREATE_NEW, FILE_ATTRIBUTE_NORMAL, null_mut());
        if file != INVALID_HANDLE_VALUE {
            CloseHandle(file);
            return PlatFileResult::Ok;
        }
        match GetLastError() {
            ERROR_PATH_NOT_FOUND | ERROR_INVALID_NAME => PlatFileResult::BadPath,
            ERROR_FILE_EXISTS => PlatFileResult::Exists,
            _ => PlatFileResult::NativeError,
        }
    }
}

pub fn file_close(file: *mut PlatFile) -> bool {
    // SAFETY: closes the Win32 file kernel handle.
    unsafe { CloseHandle(handle(file)) != 0 }
}

pub fn file_read(file: *mut PlatFile, out: &mut [u8]) -> (bool, u32) {
    let mut done = 0u32;
    // SAFETY: `out` is writable for `out.len()` bytes; `file` is a Win32 file handle.
    let succeeded = unsafe { ReadFile(handle(file), out.as_mut_ptr(), out.len() as u32, &mut done, null_mut()) };
    (succeeded == 1, done)
}

pub fn file_write(file: *mut PlatFile, data: &[u8]) -> (bool, u32) {
    let mut done = 0u32;
    // SAFETY: `data` is readable for `data.len()` bytes; `file` is a Win32 file handle.
    let succeeded = unsafe { WriteFile(handle(file), data.as_ptr(), data.len() as u32, &mut done, null_mut()) };
    (succeeded != 0, done)
}

pub fn file_get_size(file: *mut PlatFile) -> u32 {
    // SAFETY: queries the Win32 file kernel handle.
    unsafe { GetFileSize(handle(file), null_mut()) }
}

pub fn file_seek(file: *mut PlatFile, offset: i32, origin: i32) -> u32 {
    let method = match origin {
        PLAT_SEEK_BEGIN => FILE_BEGIN,
        PLAT_SEEK_CURRENT => FILE_CURRENT,
        _ => FILE_END,
    };
    // SAFETY: seeks the Win32 file kernel handle.
    unsafe { SetFilePointer(handle(file), offset, null_mut(), method) }
}

pub fn file_truncate(file: *mut PlatFile) -> bool {
    // SAFETY: truncates the Win32 file kernel handle at current position.
    unsafe { SetEndOfFile(handle(file)) != 0 }
}

pub fn file_get_write_time(file: *mut PlatFile) -> Option<u64> {
    let mut written = FILETIME { dwLowDateTime: 0, dwHighDateTime: 0 };
    // SAFETY: queries the Win32 file kernel handle into local `written`.
    if unsafe { GetFileTime(handle(file), null_mut(), null_mut(), &mut written) } == 0 {
        return None;
    }
    Some(((written.dwHighDateTime as u64) << 32) | written.dwLowDateTime as u64)
}

pub fn file_map(file: *mut PlatFile) -> (*mut PlatFileMapping, *const c_void) {
    // SAFETY: maps the Win32 file kernel handle read-only.
    unsafe {
        let mapping = CreateFileMappingA(handle(file), null(), PAGE_READONLY | SEC_COMMIT, 0, 0, null());
        if mapping.is_null() {
            return (null_mut(), null());
        }
        let address = MapViewOfFile(mapping, FILE_MAP_READ, 0, 0, 0);
        if address.Value.is_null() {
            let error = GetLastError();
            CloseHandle(mapping);
            SetLastError(error);
            return (null_mut(), null());
        }
        (mapping.cast(), address.Value)
    }
}

pub fn file_unmap(mapping: *mut PlatFileMapping, view: *const c_void) {
    // SAFETY: unmaps the view and closes the Win32 mapping handle.
    unsafe {
        UnmapViewOfFile(MEMORY_MAPPED_VIEW_ADDRESS { Value: view.cast_mut() });
        CloseHandle(mapping.cast());
    }
}

pub fn find_first(pattern: &CStr, out: &mut PlatFindData) -> *mut PlatFind {
    // SAFETY: `pattern` is NUL-terminated; `data` is a local `WIN32_FIND_DATAA`.
    unsafe {
        let mut data: WIN32_FIND_DATAA = std::mem::zeroed();
        let find = FindFirstFileA(pattern.as_ptr().cast(), &mut data);
        if find == INVALID_HANDLE_VALUE {
            return null_mut();
        }
        copy_find_data(&data, out);
        find.cast()
    }
}

pub fn find_next(find: *mut PlatFind, out: &mut PlatFindData) -> PlatFileResult {
    // SAFETY: queries the Win32 find handle into local `data`.
    unsafe {
        let mut data: WIN32_FIND_DATAA = std::mem::zeroed();
        if FindNextFileA(find.cast(), &mut data) != 0 {
            copy_find_data(&data, out);
            return PlatFileResult::Ok;
        }
        if GetLastError() == ERROR_NO_MORE_FILES {
            PlatFileResult::NoMore
        } else {
            PlatFileResult::NativeError
        }
    }
}

pub fn find_close(find: *mut PlatFind) {
    // SAFETY: closes the Win32 find handle while preserving thread-local last error.
    unsafe {
        let error = GetLastError(); // a failed find_next's error survives the close
        FindClose(find.cast());
        SetLastError(error);
    }
}
