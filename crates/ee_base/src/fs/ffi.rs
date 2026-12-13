//! FFI shims for `FSMemoryFile`, `FSChunk` and `FSArchive`, plus `FSMemoryFile`'s disk-copy helpers.

use std::ffi::CStr;

use crate::fs::memfile::EeFsMemFile;
use crate::fs::spec::{EeFsSpec, EeFsString, TempSpec};
use crate::fs::status;

// ---- FSMemoryFile ----

/// Creates `FSMemoryFile(inBlockSize, inGrowByDoubling, inBlockCount)`.
pub fn ee_fs_mem_new(block_size: usize, grow_by_doubling: bool, block_count: usize) -> *mut EeFsMemFile {
    Box::into_raw(Box::new(EeFsMemFile::new(block_size, grow_by_doubling, block_count)))
}

// ---- FSMemoryFile's disk copies (File System.cpp before LLE round 9)

/// cbindgen:ignore
mod disk {
    pub use crate::plat_sys::file::safe::{create_temp_file, delete_file, get_temp_directory};
    pub use crate::plat_sys::thread::last_error;
}

/// `FSMemoryFile::Close`: the memory file closed; an `FOpen` stream closed and its temporary file deleted.
pub(super) fn mem_close_disk(file: &mut EeFsMemFile, spec: &mut EeFsSpec, temporary: &EeFsString) -> i32 {
    let result = file.close();
    if spec.stream.is_null() {
        return result;
    }
    spec.close();
    if temporary.length() > 0 {
        disk::delete_file(temporary.as_cstr());
    }
    result
}

/// `FSMemoryFile::Copy(inDestination, inFailIfExists, ...)`: the contents written to a disk file; kErrorAlreadyExists
/// when asked to fail on an existing file, kErrorNativeError when it cannot be created. The position is reset.
pub fn mem_copy_disk(file: &mut EeFsMemFile, destination: &CStr, fail_if_exists: bool) -> i32 {
    let result = if fail_if_exists && TempSpec::stream(destination, c"r").is_some() {
        2 // kErrorAlreadyExists
    } else if let Some(mut output) = TempSpec::stream(destination, c"wb") {
        write_contents(file, &mut output.0)
    } else {
        1 // kErrorNativeError
    };
    file.set_position(0, 0);
    result
}

/// Both disk copies return the legacy Compact status and rewind on success.
fn write_contents(file: &mut EeFsMemFile, output: &mut EeFsSpec) -> i32 {
    let result = file.compact();
    if result == status::OK {
        output.write_stream(file.contents());
    }
    result
}

/// `FSMemoryFile::FOpen(inMode)`: the contents copied to a new temporary file (`EE_` in the temporary directory),
/// reopened with `mode` into `spec` (its name in `temporary`); kErrorNativeError (the platform's error recorded)
/// when that fails. The memory file is open while the stream is.
pub(super) fn mem_fopen_disk(
    file: &mut EeFsMemFile,
    mode: &CStr,
    spec: &mut EeFsSpec,
    temporary: &mut EeFsString,
) -> i32 {
    const PLAT_MAX_PATH: usize = 260;
    let mut directory = [0u8; PLAT_MAX_PATH];
    let mut name = [0u8; PLAT_MAX_PATH];
    // Reopening replaces both the stream and its backing file. Release
    // the previous pair while the old file name is still available.
    if !spec.stream.is_null() {
        mem_close_disk(file, spec, temporary);
    }
    file.set_open(true);
    if disk::get_temp_directory(&mut directory[..256]) == 0
        || !disk::create_temp_file(CStr::from_bytes_until_nul(&directory).unwrap_or(c""), c"EE_", &mut name)
    {
        file.set_open(false);
        crate::error::ee_error_record_native(disk::last_error());
        return 1;
    }
    let name = CStr::from_bytes_until_nul(&name).unwrap_or(c"");
    temporary.assign_bytes(name.to_bytes());
    if let Some(mut output) = TempSpec::stream(name, c"w+b") {
        let result = write_contents(file, &mut output.0);
        if result == status::OK {
            // The original left the position at the end after copying.
            file.set_position(file.length() as i64, 0);
        }
        drop(output);
        if spec.open_stream(name, mode) {
            return result;
        }
    }
    // Removing the temporary must not overwrite the open error we report.
    let error = disk::last_error();
    disk::delete_file(name);
    temporary.clear();
    file.set_open(false);
    crate::error::ee_error_record_native(error);
    1 // kErrorNativeError
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::ffi::CString;

    #[test]
    fn reopening_removes_the_previous_temporary_file() {
        let mut file = EeFsMemFile::new(8, true, 1);
        let mut temporary = crate::ustring::OwnedUString::with_capacity(16);
        let mut spec = TempSpec::new();
        assert_eq!(file.write(b"first"), (status::OK, 5));
        assert_eq!(mem_fopen_disk(&mut file, c"rb", &mut spec.0, &mut temporary), status::OK);
        let previous = temporary.bytes().to_vec();
        assert_eq!(file.write(b" copy"), (status::OK, 5));
        assert_eq!(mem_fopen_disk(&mut file, c"rb", &mut spec.0, &mut temporary), status::OK);
        if previous != temporary.bytes() {
            assert!(!crate::plat_sys::file::safe::file_exists(&previous));
        }
        assert_eq!(spec.0.read_stream(), b"first copy");
        assert_eq!(mem_close_disk(&mut file, &mut spec.0, &temporary), status::OK);
        assert_eq!(mem_close_disk(&mut file, &mut spec.0, &temporary), status::NOT_OPEN);
        assert!(!crate::plat_sys::file::safe::file_exists(temporary.bytes()));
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
        assert_eq!(file.position(), 0);
        let empty = EeFsString::null();
        assert_eq!(
            crate::fs::spec::read_text_file(&empty, &empty, path.as_bytes()).as_deref(),
            Some(b"hello".as_slice())
        );
        // a temporary copy reopened for reading, then closed and deleted
        let mut temporary = crate::ustring::OwnedUString::with_capacity(16);
        let mut spec = TempSpec::new();
        assert_eq!(mem_fopen_disk(&mut file, c"rb", &mut spec.0, &mut temporary), status::OK);
        assert!(spec.0.is_open);
        assert_eq!(spec.0.read_stream(), b"hello");
        assert_eq!(file.position(), 5);
        let raw = String::from_utf8_lossy(temporary.bytes()).into_owned();
        let name = std::path::PathBuf::from(if cfg!(windows) {
            raw
        } else {
            raw.strip_prefix("C:").unwrap_or(&raw).replace('\\', "/")
        });
        assert_eq!(std::fs::read(&name).unwrap(), b"hello");
        assert_eq!(mem_close_disk(&mut file, &mut spec.0, &temporary), status::OK);
        assert!(!spec.0.is_open);
        assert!(spec.0.stream.is_null());
        assert!(!name.exists());
        crate::plat_core::test_remove_dir(&dir);
    }
}
