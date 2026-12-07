//! FFI shims for `FSMemoryFile`, `FSChunk` and `FSArchive`, plus `FSMemoryFile`'s disk-copy helpers.

#![deny(unsafe_op_in_unsafe_fn)]

use std::ffi::{c_char, c_void, CStr};
use std::slice;

use crate::fs::archive::Archive;
use crate::fs::chunk::EeFsChunk;
use crate::fs::cppfile::CppFile;
use crate::fs::memfile::EeFsMemFile;
use crate::fs::spec::EeFsString;
use crate::fs::status;

// ---- FSMemoryFile ----

/// Creates `FSMemoryFile(inBlockSize, inGrowByDoubling, inBlockCount)`.
pub fn ee_fs_mem_new(block_size: usize, grow_by_doubling: bool, block_count: usize) -> *mut EeFsMemFile {
    Box::into_raw(Box::new(EeFsMemFile::new(block_size, grow_by_doubling, block_count)))
}

/// Creates a memory file holding a copy of `data` (`FSMemoryFile(inData, inLength, ...)`; the caller frees its buffer).
///
/// # Safety
/// `data` is valid for `length` bytes.
pub unsafe fn ee_fs_mem_new_over(
    data: *const u8,
    length: usize,
    block_size: usize,
    grow_by_doubling: bool,
) -> *mut EeFsMemFile {
    // SAFETY: the function's contract
    let slice = if length == 0 { &[] } else { unsafe { slice::from_raw_parts(data, length) } };
    let buffer = slice.to_vec().into_boxed_slice();
    Box::into_raw(Box::new(EeFsMemFile::over(buffer, block_size, grow_by_doubling)))
}

/// `GetData`; null when the file has no buffer.
///
/// # Safety
/// `file` is live.
pub unsafe fn ee_fs_mem_data(file: *const EeFsMemFile) -> *const u8 {
    // SAFETY: the function's contract
    unsafe { (*file).data() }.unwrap_or(std::ptr::null())
}

/// `SetPosition`.
///
/// # Safety
/// `file` is live.
pub unsafe fn ee_fs_mem_set_position(file: *mut EeFsMemFile, offset: i64, origin: u32) -> i32 {
    // SAFETY: the function's contract
    unsafe { (*file).set_position(offset, origin) }
}

/// `Load(inFile)`.
///
/// # Safety
/// `file` is live, `file_obj` the live C++ `FSFile` (any subclass).
pub unsafe fn ee_fs_mem_load_prefixed(file: *mut EeFsMemFile, file_obj: *mut c_void) -> i32 {
    // SAFETY: the function's contract
    let (file, ops) = (unsafe { &mut *file }, &mut CppFile(file_obj));
    file.load_prefixed(ops)
}

/// `Save(outFile)`.
///
/// # Safety
/// As `ee_fs_mem_load_prefixed`.
pub unsafe fn ee_fs_mem_save_prefixed(file: *mut EeFsMemFile, file_obj: *mut c_void) -> i32 {
    // SAFETY: the function's contract
    let (file, ops) = (unsafe { &mut *file }, &mut CppFile(file_obj));
    file.save_prefixed(ops)
}

// ---- FSChunk ----

/// `FSChunk()`: fills the embedded state.
///
/// # Safety
/// `chunk` is valid for a write.
pub unsafe fn ee_fs_chunk_init(chunk: *mut EeFsChunk) {
    // SAFETY: the function's contract
    unsafe { chunk.write(EeFsChunk::new()) };
}

/// `~FSChunk`: frees the payload.
///
/// # Safety
/// `chunk` is valid; its `data` is null or live and not used again.
pub unsafe fn ee_fs_chunk_free(chunk: *mut EeFsChunk) {
    // SAFETY: the function's contract
    unsafe { (*chunk).free() };
}

/// `GetChunkSize`: the size into `out_size` (untouched when the header is not loaded).
///
/// # Safety
/// `chunk` and `out_size` are valid.
pub unsafe fn ee_fs_chunk_size(chunk: *const EeFsChunk, out_size: *mut u32) -> bool {
    // SAFETY: the function's contract
    unsafe {
        match (*chunk).size() {
            Some(size) => {
                *out_size = size;
                true
            }
            None => false,
        }
    }
}

/// `LoadChunkHeader`.
///
/// # Safety
/// `chunk` is valid; `file_obj` the live C++ `FSFile` (any subclass).
pub unsafe fn ee_fs_chunk_load_header(chunk: *mut EeFsChunk, file_obj: *mut c_void) -> i32 {
    // SAFETY: the function's contract
    let (chunk, ops) = (unsafe { &mut *chunk }, &mut CppFile(file_obj));
    chunk.load_header(ops)
}

/// `LoadChunkFromFile`.
///
/// # Safety
/// As `ee_fs_chunk_load_header`.
pub unsafe fn ee_fs_chunk_load_from_file(chunk: *mut EeFsChunk, file_obj: *mut c_void) -> i32 {
    // SAFETY: the function's contract
    let (chunk, ops) = (unsafe { &mut *chunk }, &mut CppFile(file_obj));
    chunk.load_from_file(ops)
}

/// `SaveChunkToFile`.
///
/// # Safety
/// As `ee_fs_chunk_load_header`.
pub unsafe fn ee_fs_chunk_save_to_file(chunk: *mut EeFsChunk, file_obj: *mut c_void) -> i32 {
    // SAFETY: the function's contract
    let (chunk, ops) = (unsafe { &mut *chunk }, &mut CppFile(file_obj));
    chunk.save_to_file(ops)
}

/// `SkipChunk`.
///
/// # Safety
/// As `ee_fs_chunk_load_header`.
pub unsafe fn ee_fs_chunk_skip(chunk: *mut EeFsChunk, file_obj: *mut c_void) -> i32 {
    // SAFETY: the function's contract
    let (chunk, ops) = (unsafe { &mut *chunk }, &mut CppFile(file_obj));
    chunk.skip(ops)
}

// ---- FSArchive ----

/// `SetTag`: always `kErrorOK`.
///
/// # Safety
/// `archive` is valid; `name` and `value` NUL-terminated.
pub unsafe fn ee_fs_archive_set_tag(archive: *mut Archive, name: *const c_char, value: *const c_char) -> i32 {
    // SAFETY: the function's contract
    unsafe { (*archive).set_tag(CStr::from_ptr(name).to_bytes(), CStr::from_ptr(value).to_bytes()) };
    status::OK
}

/// Receives a NUL-terminated byte string, valid during the call. `context` is the caller's.
pub type EeFsTextSink = unsafe extern "C" fn(context: *mut c_void, text: *const c_char);

/// `GetTag`: gives the value to `sink` and returns `kErrorOK`, or `kErrorNotFound`.
///
/// # Safety
/// `archive` is valid; `name` NUL-terminated; `sink` callable.
pub unsafe fn ee_fs_archive_get_tag(
    archive: *const Archive,
    name: *const c_char,
    sink: EeFsTextSink,
    context: *mut c_void,
) -> i32 {
    // SAFETY: the function's contract
    match unsafe { (*archive).get_tag(CStr::from_ptr(name).to_bytes()) } {
        Some(value) => {
            give_text(sink, context, value);
            status::OK
        }
        None => status::NOT_FOUND,
    }
}

fn give_text(sink: EeFsTextSink, context: *mut c_void, text: &[u8]) {
    let mut owned = Vec::with_capacity(text.len() + 1);
    owned.extend_from_slice(text);
    owned.push(0);
    // SAFETY: the sink's contract: `owned` is valid during the call
    unsafe { sink(context, owned.as_ptr().cast()) };
}

// ---- FSMemoryFile's disk copies (File System.cpp before LLE round 9)

/// cbindgen:ignore
mod disk {
    pub use crate::plat_sys::file::imp::{PlatCreateTempFile, PlatDeleteFile, PlatFOpen, PlatGetTempDirectory};
    pub use crate::plat_sys::thread::imp::PlatGetLastError;
}

/// The memory file's contents, compacted, written to a stdio stream (none when empty); the compaction's result.
unsafe fn write_contents(file: &mut EeFsMemFile, stream: *mut c_void) -> i32 {
    let result = file.compact();
    if result == status::OK {
        if let Some(data) = file.data() {
            let length = file.length();
            if length > 0 {
                // SAFETY: the caller's contract
                unsafe { libc::fwrite(data.cast(), 1, length, stream.cast()) };
            }
        }
    }
    result
}

/// `FSMemoryFile::Close`: the memory file closed; an `FOpen` stream closed and its temporary file deleted.
pub fn mem_close_disk(file: &mut EeFsMemFile, stream: &mut *mut c_void, temporary: &EeFsString) -> i32 {
    let result = file.close();
    if (*stream).is_null() {
        return result;
    }
    // SAFETY: `*stream` is an open `FILE*` from `mem_fopen_disk`; `temporary.string()` is a NUL-terminated path.
    unsafe {
        libc::fclose((*stream).cast());
        *stream = std::ptr::null_mut();
        if temporary.length() > 0 {
            disk::PlatDeleteFile(temporary.string());
        }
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
        // SAFETY: the caller's contract
        unsafe {
            mem_close_disk(&mut *file, &mut *stream, &*temporary);
            if !file.is_null() {
                drop(Box::from_raw(file));
            }
        }
    }
}

/// `FSMemoryFile::Copy(inDestination, inFailIfExists, ...)`: the contents written to a disk file; kErrorAlreadyExists
/// when asked to fail on an existing file, kErrorNativeError when it cannot be created. The position is reset.
pub fn mem_copy_disk(file: &mut EeFsMemFile, destination: &CStr, fail_if_exists: bool) -> i32 {
    // SAFETY: `destination` is NUL-terminated; streams opened by `PlatFOpen` are closed before returning.
    unsafe {
        let existing =
            if fail_if_exists { disk::PlatFOpen(destination.as_ptr(), c"r".as_ptr()) } else { std::ptr::null_mut() };
        let (result, stream) = if !existing.is_null() {
            (2, existing) // kErrorAlreadyExists
        } else {
            let stream = disk::PlatFOpen(destination.as_ptr(), c"wb".as_ptr());
            if stream.is_null() {
                (1, stream) // kErrorNativeError
            } else {
                (write_contents(file, stream), stream)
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
    let mut directory = [0 as c_char; PLAT_MAX_PATH];
    let mut name = [0 as c_char; PLAT_MAX_PATH];
    let mut opened = false;
    let mut result = status::OK;
    file.set_open(true);
    // SAFETY: buffers hold PLAT_MAX_PATH bytes; `mode` is NUL-terminated.
    unsafe {
        if disk::PlatGetTempDirectory(directory.as_mut_ptr(), 256) != 0
            && disk::PlatCreateTempFile(directory.as_ptr(), c"EE_".as_ptr(), name.as_mut_ptr()) != 0
        {
            temporary.assign_bytes(CStr::from_ptr(name.as_ptr()).to_bytes());
            *stream = disk::PlatFOpen(temporary.string(), c"w+b".as_ptr());
            if !(*stream).is_null() {
                result = write_contents(file, *stream);
                if result == status::OK {
                    // the C++ left the position at the end after writing the contents out
                    file.set_position(file.length() as i64, 0);
                }
                libc::fclose((*stream).cast());
                *stream = disk::PlatFOpen(temporary.string(), mode.as_ptr());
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
        if !opened {
            result = 1; // kErrorNativeError
            crate::error::ee_error_record_native(disk::PlatGetLastError());
        }
    }
    result
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::CString;

    #[test]
    fn mem_round_trip_through_the_c_abi() {
        let file = ee_fs_mem_new(8, true, 1);
        unsafe {
            let (status, count) = (*file).write(&[1u8, 2, 3]);
            assert_eq!(status, status::OK);
            assert_eq!(count, 3);
            assert_eq!((*file).length(), 3);
            assert_eq!(ee_fs_mem_set_position(file, 1, 0), status::OK);
            let mut out = [0u8; 2];
            assert_eq!((*file).read(&mut out), (status::OK, Some(2)));
            assert_eq!(out, [2, 3]);
            assert_eq!((*file).delete(), status::OK);
            assert!(ee_fs_mem_data(file).is_null());
            assert_eq!((*file).read(&mut out), (status::NOT_OPEN, None));
            assert_eq!(((*file).length(), (*file).position()), (0, -1));
            drop(Box::from_raw(file));
        }
    }

    #[test]
    fn archive_tags_through_the_c_abi() {
        let mut archive = Archive::new();
        let (k, v) = (CString::new("k").unwrap(), CString::new("v").unwrap());
        unsafe {
            ee_fs_archive_set_tag(&mut archive, k.as_ptr(), v.as_ptr());
            let clone = archive.clone();
            let mut got = String::new();
            unsafe extern "C" fn take(ctx: *mut c_void, text: *const c_char) {
                unsafe {
                    *(ctx as *mut String) = CStr::from_ptr(text).to_str().unwrap().to_string();
                }
            }
            assert_eq!(ee_fs_archive_get_tag(&clone, k.as_ptr(), take, (&mut got as *mut String).cast()), status::OK);
            assert_eq!(got, "v");
        }
    }

    #[test]
    fn chunk_state_lifecycle_through_the_c_abi() {
        let mut chunk = EeFsChunk::new();
        unsafe {
            ee_fs_chunk_init(&mut chunk);
            let mut size = 9;
            assert!(!ee_fs_chunk_size(&chunk, &mut size));
            assert_eq!(size, 9);
            assert!(chunk.begin_save().is_some());
            assert!(chunk.begin_save().is_none());
            chunk.finish_save(1, 2, 3);
            ee_fs_chunk_free(&mut chunk);
            assert!(chunk.data.is_null());
        }
    }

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
        let mut temporary = EeFsString::with_capacity(16);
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
        // SAFETY: `temporary` is local and not used again.
        unsafe { temporary.free() };
        crate::plat_core::test_remove_dir(&dir);
    }
}
