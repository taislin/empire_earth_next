//! FFI shims for `FSMemoryFile`, `FSChunk` and `FSArchive`, plus `FSMemoryFile`'s disk-copy helpers.

use std::ffi::{c_void, CStr};

use crate::fs::memfile::EeFsMemFile;
use crate::fs::spec::EeFsString;
use crate::fs::status;

// ---- FSMemoryFile ----

/// Creates `FSMemoryFile(inBlockSize, inGrowByDoubling, inBlockCount)`.
pub fn ee_fs_mem_new(block_size: usize, grow_by_doubling: bool, block_count: usize) -> *mut EeFsMemFile {
    Box::into_raw(Box::new(EeFsMemFile::new(block_size, grow_by_doubling, block_count)))
}

// ---- FSMemoryFile's disk copies (File System.cpp before LLE round 9)

/// cbindgen:ignore
mod disk {
    pub use crate::plat_sys::file::safe::{create_temp_file, delete_file, fopen, get_temp_directory};
    pub use crate::plat_sys::thread::last_error;
}

/// `FSMemoryFile::Close`: the memory file closed; an `FOpen` stream closed and its temporary file deleted.
pub fn mem_close_disk(file: &mut EeFsMemFile, stream: &mut *mut c_void, temporary: &EeFsString) -> i32 {
    let result = file.close();
    if (*stream).is_null() {
        return result;
    }
    // SAFETY: `*stream` is an open `FILE*` from `mem_fopen_disk`.
    unsafe {
        libc::fclose((*stream).cast());
    }
    *stream = std::ptr::null_mut();
    if temporary.length() > 0 {
        disk::delete_file(temporary.as_cstr());
    }
    result
}

/// `~FSMemoryFile`: an owned state closed as `Close` closes it and freed; a borrowed one (a chunk's payload) left.
///
/// # Safety
/// `file` is live (if `owns` is true) and not used again; `stream` is the object's `mStream`, `temporary` its
/// `mTemporaryFileName`.
pub unsafe fn ee_fs_mem_finish(
    file: *mut EeFsMemFile,
    owns: bool,
    stream: *mut *mut c_void,
    temporary: *const EeFsString,
) {
    if owns {
        mem_close_disk(&mut *file, &mut *stream, &*temporary);
        if !file.is_null() {
            drop(Box::from_raw(file));
        }
    }
}

/// `FSMemoryFile::Copy(inDestination, inFailIfExists, ...)`: the contents written to a disk file; kErrorAlreadyExists
/// when asked to fail on an existing file, kErrorNativeError when it cannot be created. The position is reset.
pub fn mem_copy_disk(file: &mut EeFsMemFile, destination: &CStr, fail_if_exists: bool) -> i32 {
    let existing = if fail_if_exists { disk::fopen(destination, c"r") } else { std::ptr::null_mut() };
    // SAFETY: streams opened by `disk::fopen` are closed before returning.
    unsafe {
        let (result, stream) = if !existing.is_null() {
            (2, existing) // kErrorAlreadyExists
        } else {
            let stream = disk::fopen(destination, c"wb");
            if stream.is_null() {
                (1, stream) // kErrorNativeError
            } else {
                let r = file.compact();
                if r == status::OK {
                    if let Some(data) = file.data() {
                        let length = file.length();
                        if length > 0 {
                            libc::fwrite(data.cast(), 1, length, stream.cast());
                        }
                    }
                }
                (r, stream)
            }
        };
        file.set_position(0, 0);
        if !stream.is_null() {
            libc::fclose(stream.cast());
        }
        result
    }
}

/// `FSMemoryFile::FOpen(inMode)`: the contents copied to a new temporary file (`EE_` in the temporary directory),
/// reopened with `mode` into `*stream` (its name in `temporary`); kErrorNativeError (the platform's error recorded)
/// when that fails. The memory file is open while the stream is.
pub fn mem_fopen_disk(
    file: &mut EeFsMemFile,
    mode: &CStr,
    stream: &mut *mut c_void,
    temporary: &mut EeFsString,
) -> i32 {
    const PLAT_MAX_PATH: usize = 260;
    let mut directory = [0u8; PLAT_MAX_PATH];
    let mut name = [0u8; PLAT_MAX_PATH];
    let mut opened = false;
    let mut result = status::OK;
    file.set_open(true);
    if disk::get_temp_directory(&mut directory[..256]) != 0 {
        let dir_c = CStr::from_bytes_until_nul(&directory).unwrap_or(c"");
        if disk::create_temp_file(dir_c, c"EE_", &mut name) {
            let name_c = CStr::from_bytes_until_nul(&name).unwrap_or(c"");
            temporary.assign_bytes(name_c.to_bytes());
            *stream = disk::fopen(temporary.as_cstr(), c"w+b");
            if !(*stream).is_null() {
                // SAFETY: `*stream` was just opened by `disk::fopen`.
                unsafe {
                    result = file.compact();
                    if result == status::OK {
                        if let Some(data) = file.data() {
                            let length = file.length();
                            if length > 0 {
                                libc::fwrite(data.cast(), 1, length, (*stream).cast());
                            }
                        }
                    }
                    if result == status::OK {
                        // the C++ left the position at the end after writing the contents out
                        file.set_position(file.length() as i64, 0);
                    }
                    libc::fclose((*stream).cast());
                }
                *stream = disk::fopen(temporary.as_cstr(), mode);
                if (*stream).is_null() {
                    file.set_open(false);
                } else {
                    opened = true;
                }
            } else {
                temporary.assign_bytes(b"");
                file.set_open(false);
            }
        }
    }
    if !opened {
        result = 1; // kErrorNativeError
        crate::error::ee_error_record_native(disk::last_error());
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::CString;

    #[test]
    fn a_memory_file_is_copied_to_disk_and_opened_as_a_stream() {
        let mut file = EeFsMemFile::new(8, true, 1);
        let dir = std::env::temp_dir().join(format!("ee_fs_mem_disk_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = CString::new(dir.join("copy.bin").to_str().unwrap()).unwrap();
        let _ = file.write(b"hello");
        assert_eq!(mem_copy_disk(&mut file, &path, false), status::OK);
        assert_eq!(std::fs::read(dir.join("copy.bin")).unwrap(), b"hello");
        assert_eq!(mem_copy_disk(&mut file, &path, true), 2);
        // a temporary copy reopened for reading, then closed and deleted
        let mut temporary = crate::ustring::OwnedUString::with_capacity(16);
        let mut stream: *mut c_void = std::ptr::null_mut();
        assert_eq!(mem_fopen_disk(&mut file, c"rb", &mut stream, &mut temporary), status::OK);
        assert!(!stream.is_null());
        let raw = String::from_utf8_lossy(temporary.bytes()).into_owned();
        let name = std::path::PathBuf::from(if cfg!(windows) {
            raw
        } else {
            raw.strip_prefix("C:").unwrap_or(&raw).replace('\\', "/")
        });
        assert_eq!(std::fs::read(&name).unwrap(), b"hello");
        assert_eq!(mem_close_disk(&mut file, &mut stream, &temporary), status::OK);
        assert!(stream.is_null());
        assert!(!name.exists());
        crate::plat_core::test_remove_dir(&dir);
    }
}
