//! `FSBasicFile` and `FSFileSpec` whole in Rust (LLE lane round 5): a file named by volume, directory and file name,
//! opened through the platform layer's files (`include/platform/PlatFile.h`), searched with its directory search.
//!
//! Each function follows the original member's steps: the same platform calls in the same order with the same
//! arguments, and the same native errors recorded.

use std::ffi::{c_char, c_int, c_void, CStr};
use std::ptr;

use crate::ustring::{ee_ustring_assign, find_backwards};

use crate::fs::memfile::EeFsMemFile;
use crate::fs::status;

/// The engine's `kError*` codes used here past `crate::status`.
/// cbindgen:ignore
mod code {
    pub const NATIVE_ERROR: i32 = 1;
    pub const ALREADY_EXISTS: i32 = 2;
    pub const ALREADY_OPEN: i32 = 5;
    pub const NO_MORE_FILES: i32 = 7;
    pub const BAD_PATH: i32 = 0xe;
    pub const NOT_WRITABLE: i32 = 0xf;
    pub const NOT_READABLE: i32 = 0x10;
}

/// `FSFileAccess`
pub(crate) const FS_ACCESS_READ: u32 = 1;
pub(crate) const FS_ACCESS_WRITE: u32 = 2;
const FS_ACCESS_APPEND: u32 = 4;

/// `PLAT_MAX_PATH`
const MAX_PATH: u32 = 260;

// ------------------------------------------------------------------------------------------- the platform layer

const PLAT_FILE_OK: PlatFileResult = PlatFileResult::Ok;
const PLAT_FILE_EXISTS: PlatFileResult = PlatFileResult::Exists;
const PLAT_FILE_BAD_PATH: PlatFileResult = PlatFileResult::BadPath;
const PLAT_FILE_NO_MORE: PlatFileResult = PlatFileResult::NoMore;
const PLAT_ATTR_READONLY: u32 = 0x01;
const PLAT_ATTR_DIRECTORY: u32 = 0x10;
const PLAT_ATTR_NORMAL: u32 = 0x80;
const PLAT_ATTR_INVALID: u32 = 0xFFFF_FFFF;
const PLAT_FILE_READ: u32 = 1;
const PLAT_FILE_WRITE: u32 = 2;
const PLAT_SEEK_BEGIN: c_int = 0;
const PLAT_SEEK_CURRENT: c_int = 1;
const PLAT_SEEK_END: c_int = 2;

use crate::plat_sys::constants::{PlatFileResult, PlatFindData};
use crate::plat_sys::file::imp::{
    PlatCopyFile, PlatCreateDirectory, PlatDeleteFile, PlatFOpen, PlatFileClose, PlatFileCreateNew, PlatFileGetSize,
    PlatFileOpen, PlatFileRead, PlatFileSeek, PlatFileTruncate, PlatFileWrite, PlatFindClose, PlatFindFirst,
    PlatFindNext, PlatGetCurrentDirectory, PlatPathGetAttributes, PlatPathSetAttributes, PlatRemoveDirectory,
};

fn zeroed_find_data() -> PlatFindData {
    PlatFindData { mName: [0; 260], mAttributes: 0 }
}

#[cfg(test)]
thread_local! {
    /// The replays' view of the last native error recorded on this thread (`ee_error`'s value is process-wide).
    pub(crate) static LAST_NATIVE: std::cell::Cell<u32> = const { std::cell::Cell::new(0) };
}

/// `ESRecordNativeError(PlatGetLastError())`
pub(crate) fn record_native() {
    let error = crate::plat_sys::thread::last_error();
    crate::error::ee_error_record_native(error);
    #[cfg(test)]
    if error != 0 {
        LAST_NATIVE.with(|l| l.set(error));
    }
}

/// Process-lifetime startup volume string (`gStartupVolume`).
pub(crate) fn startup_volume() -> &'static EeFsString {
    // SAFETY: `ee_ustring_startup_path(false)` returns a pointer to a process-lifetime static `EeUStringObj`.
    unsafe { &*crate::ustring::ee_ustring_startup_path(false) }
}

/// Process-lifetime startup directory string (`gStartupDirectory`).
pub(crate) fn startup_directory() -> &'static EeFsString {
    // SAFETY: `ee_ustring_startup_path(true)` returns a pointer to a process-lifetime static `EeUStringObj`.
    unsafe { &*crate::ustring::ee_ustring_startup_path(true) }
}

// ------------------------------------------------------------------------------------------- the records

/// A `UString` member as the C++ object lays it out: its Rust record's pointer (`EeUStringObj`, LLE/UI round 5).
pub type EeFsString = crate::ustring::EeUStringObj;

/// [`EeFsSpec::kind`]: an `FSFileSpec` (or a plain `FSFile`).
pub const EE_FS_KIND_SPEC: u8 = 0;
/// [`EeFsSpec::kind`]: an `FSMemoryFile` ([`EeFsMemFileObj`]).
pub const EE_FS_KIND_MEMORY: u8 = 1;

/// An `FSMemoryFile` (lle/FSMemoryFile.h) from its first word on: the spec, the temporary file's name, the
/// contents (memfile.rs) and whether the object owns them.
#[repr(C)]
pub struct EeFsMemFileObj {
    pub spec: EeFsSpec,
    pub temporary_file_name: EeFsString,
    pub state: *mut EeFsMemFile,
    pub owns_state: bool,
}

impl EeFsMemFileObj {
    /// Shared reference to the backing memory file, if present.
    pub fn state(&self) -> Option<&EeFsMemFile> {
        // SAFETY: `state` is null or a live `EeFsMemFile`.
        unsafe { self.state.as_ref() }
    }

    /// Mutable reference to the backing memory file, if present.
    pub fn state_mut(&mut self) -> Option<&mut EeFsMemFile> {
        // SAFETY: `state` is null or a live `EeFsMemFile`.
        unsafe { self.state.as_mut() }
    }
}

/// `FSFileSpec` (and its base `FSBasicFile`) from its first word on, as the C++ object lays it out.
#[repr(C)]
pub struct EeFsSpec {
    /// `mReserved`: the original's vtable pointer's word (the classes have none since game core round 24), kept so
    /// that this record and every record embedding it keep their offsets; null
    pub reserved: *const c_void,
    pub volume: EeFsString,
    pub directory: EeFsString,
    pub file: EeFsString,
    /// `mFileAccess`: Open's access, 1 = read
    pub file_access: u32,
    pub version: u32,
    pub is_open: bool,
    /// `mKind` (new, LLE/UI round 7: in the padding after `mIsOpen`): which class the object is,
    /// [`EE_FS_KIND_SPEC`] or [`EE_FS_KIND_MEMORY`] (`FSMemoryFile`'s constructors set it), so Rust reads and writes
    /// any C++ file by it (cppfile.rs; the classes have no vtable)
    pub kind: u8,
    /// `mHandle`: the open `PlatFile*`, or a search's `PlatFind*`
    pub handle: *mut c_void,
    /// `mStream`: FOpen's stream
    pub stream: *mut c_void,
}

/// Borrowed view of an `FSFile` (`FSFileSpec` or `FSMemoryFile`) dispatched by `EeFsSpec::kind`.
#[derive(Clone, Copy)]
pub enum FsFileRef<'a> {
    Spec(&'a EeFsSpec),
    Mem(&'a EeFsMemFileObj),
}

/// Mutable view of an `FSFile` (`FSFileSpec` or `FSMemoryFile`) dispatched by `EeFsSpec::kind`.
pub enum FsFileMut<'a> {
    Spec(&'a mut EeFsSpec),
    Mem(&'a mut EeFsMemFileObj),
}

impl<'a> FsFileRef<'a> {
    /// Creates a shared view of a live `FSFile` pointer without narrowing its provenance before checking `kind`.
    ///
    /// # Safety
    /// `p` points to a live `EeFsSpec`, or a live `EeFsMemFileObj` when `(*p).kind == EE_FS_KIND_MEMORY`.
    pub unsafe fn from_raw(p: *const EeFsSpec) -> Self {
        if (*p).kind == EE_FS_KIND_MEMORY {
            FsFileRef::Mem(&*(p as *const EeFsMemFileObj))
        } else {
            FsFileRef::Spec(&*p)
        }
    }

    /// The underlying `EeFsSpec` base record.
    pub fn as_spec(self) -> &'a EeFsSpec {
        match self {
            FsFileRef::Spec(s) => s,
            FsFileRef::Mem(m) => &m.spec,
        }
    }
}

impl<'a> FsFileMut<'a> {
    /// Creates a mutable view of a live `FSFile` pointer without narrowing its provenance before checking `kind`.
    ///
    /// # Safety
    /// `p` points to a live `EeFsSpec`, or a live `EeFsMemFileObj` when `(*p).kind == EE_FS_KIND_MEMORY`.
    pub unsafe fn from_raw(p: *mut EeFsSpec) -> Self {
        if (*p).kind == EE_FS_KIND_MEMORY {
            FsFileMut::Mem(&mut *(p as *mut EeFsMemFileObj))
        } else {
            FsFileMut::Spec(&mut *p)
        }
    }

    /// The underlying `EeFsSpec` base record.
    pub fn as_spec(&self) -> &EeFsSpec {
        match self {
            FsFileMut::Spec(s) => s,
            FsFileMut::Mem(m) => &m.spec,
        }
    }

    /// Mutable reference to the underlying `EeFsSpec` base record.
    pub fn as_spec_mut(&mut self) -> &mut EeFsSpec {
        match self {
            FsFileMut::Spec(s) => s,
            FsFileMut::Mem(m) => &mut m.spec,
        }
    }
}

impl EeFsSpec {
    /// The file name bytes (`GetFile()`).
    pub fn file_name_bytes(&self) -> &[u8] {
        self.file.bytes()
    }

    /// `GetVolume() + GetDirectory() + GetFile()` as a byte vector.
    pub fn full_path_bytes(&self) -> Vec<u8> {
        let mut out =
            Vec::with_capacity(self.volume.bytes().len() + self.directory.bytes().len() + self.file.bytes().len());
        out.extend_from_slice(self.volume.bytes());
        out.extend_from_slice(self.directory.bytes());
        out.extend_from_slice(self.file.bytes());
        out
    }

    /// `FSBasicFile()`'s body: read access, version 0, closed.
    pub fn basic_init(&mut self) {
        self.version = 0;
        self.is_open = false;
        self.kind = EE_FS_KIND_SPEC;
        self.file_access = FS_ACCESS_READ;
    }

    /// `FSBasicFile(const FSBasicFile&)`'s body: the names assigned, version 0, closed, read access.
    pub fn basic_init_copy(&mut self, from: &EeFsSpec) {
        self.volume.assign_bytes(from.volume.bytes());
        self.directory.assign_bytes(from.directory.bytes());
        self.file.assign_bytes(from.file.bytes());
        self.version = 0;
        self.is_open = false;
        self.kind = EE_FS_KIND_SPEC;
        self.file_access = FS_ACCESS_READ;
    }

    /// `FSBasicFile::Delete`: deletes the file; kErrorAlreadyOpen when open, kErrorBadPath past `PLAT_MAX_PATH`.
    pub fn basic_delete(&self) -> i32 {
        if self.is_open {
            return code::ALREADY_OPEN;
        }
        if !fits(&[&self.volume, &self.directory, &self.file]) {
            return code::BAD_PATH;
        }
        let p = path(&[&self.volume, &self.directory, &self.file]);
        // SAFETY: `p` is NUL-terminated.
        if unsafe { PlatDeleteFile(cp(&p)) } == 0 {
            record_native();
            return code::NATIVE_ERROR;
        }
        status::OK
    }

    /// `FSFileSpec()`'s body: the startup volume and directory, no file name, closed, read access.
    pub fn init(&mut self, startup_volume: &EeFsString, startup_directory: &EeFsString) {
        self.volume.assign_bytes(startup_volume.bytes());
        self.directory.assign_bytes(startup_directory.bytes());
        reset(self);
    }

    /// `FSFileSpec(const FSFileSpec&)`: the base's copy, then no handle or stream.
    pub fn init_copy(&mut self, from: &EeFsSpec) {
        self.basic_init_copy(from);
        self.handle = ptr::null_mut();
        self.stream = ptr::null_mut();
    }

    /// `FSFileSpec(const UString&)`'s body: a full path split into volume (2 bytes), directory (through the last
    /// backslash) and file name; the startup directory when the path has 2 bytes or less or no backslash.
    pub fn init_path(&mut self, in_path: &EeFsString, startup_volume: &EeFsString, startup_directory: &EeFsString) {
        if in_path.length() > 2 {
            assign_substring(&mut self.volume, in_path, 0, 2);
            let last_char = in_path.as_record().map_or(0, |r| r.at((in_path.length() as i32).wrapping_sub(1)));
            if last_char == b'\\' as i8 {
                assign_substring(&mut self.directory, in_path, 2, in_path.length().wrapping_sub(2));
                self.file.assign_bytes(b"");
            } else {
                let index = find_backwards(in_path.bytes(), b"\\", u32::MAX);
                if index != in_path.length() {
                    assign_substring(&mut self.directory, in_path, 2, index.wrapping_sub(1));
                    assign_substring(
                        &mut self.file,
                        in_path,
                        index.wrapping_add(1),
                        in_path.length().wrapping_sub(index).wrapping_sub(1),
                    );
                } else {
                    self.volume.assign_bytes(startup_volume.bytes());
                    self.directory.assign_bytes(startup_directory.bytes());
                }
            }
        } else {
            self.volume.assign_bytes(startup_volume.bytes());
            self.directory.assign_bytes(startup_directory.bytes());
        }
        reset(self);
    }

    /// `~FSFileSpec()`'s body: an open file closed, else a search handle closed.
    pub fn finish(&mut self) {
        if self.is_open {
            self.close();
        } else if !self.handle.is_null() {
            self.close_search();
        }
    }

    /// `operator=`: the names copied, closed, no handle or stream, read access.
    pub fn assign(&mut self, from: &EeFsSpec) {
        self.volume.assign_bytes(from.volume.bytes());
        self.directory.assign_bytes(from.directory.bytes());
        self.file.assign_bytes(from.file.bytes());
        reset(self);
    }

    /// `CloseSearchHandle`.
    pub fn close_search(&mut self) {
        // SAFETY: `handle` is null or a live `PlatFind*`.
        unsafe { PlatFindClose(self.handle.cast()) };
        self.handle = ptr::null_mut();
    }

    /// `Create`: an empty new file; kErrorFailed for a name with `:*?"<>|` or only spaces, kErrorAlreadyExists when it
    /// exists, kErrorBadPath past `PLAT_MAX_PATH`. The handle is dropped (set NULL) first, as the original did.
    pub fn create(&mut self) -> i32 {
        let name = self.file.bytes();
        let invalid = name.iter().position(|c| b":*?\"<>|".contains(c)).unwrap_or(name.len()) as u32;
        let spaces = name.iter().position(|&c| c != b' ').unwrap_or(name.len()) as u32;
        if invalid != self.file.length() || spaces == self.file.length() {
            return status::FAILED;
        }
        if !fits(&[&self.file, &self.volume, &self.directory]) {
            return code::BAD_PATH;
        }
        let p = path(&[&self.volume, &self.directory, &self.file]);
        self.handle = ptr::null_mut();
        // SAFETY: `p` is NUL-terminated.
        match unsafe { PlatFileCreateNew(cp(&p)) } {
            PLAT_FILE_OK => status::OK,
            PLAT_FILE_BAD_PATH => status::FAILED,
            PLAT_FILE_EXISTS => code::ALREADY_EXISTS,
            _ => {
                record_native();
                code::NATIVE_ERROR
            }
        }
    }

    /// `CreateDirectory`: the spec's directory; kErrorAlreadyExists when present.
    pub fn create_directory(&self) -> i32 {
        if !fits(&[&self.volume, &self.directory]) {
            return code::BAD_PATH;
        }
        let p = path(&[&self.volume, &self.directory]);
        // SAFETY: `p` is NUL-terminated.
        match unsafe { PlatCreateDirectory(cp(&p)) } {
            PLAT_FILE_OK => status::OK,
            PLAT_FILE_EXISTS => code::ALREADY_EXISTS,
            _ => {
                record_native();
                code::NATIVE_ERROR
            }
        }
    }

    /// `Close`: the file handle, else the stdio stream; a native error (still open) when that fails, OK when closed.
    pub fn close(&mut self) -> i32 {
        if !self.is_open {
            return status::OK;
        }
        if !self.handle.is_null() {
            // SAFETY: `handle` is a live `PlatFile*`.
            if unsafe { PlatFileClose(self.handle.cast()) } != 0 {
                self.handle = ptr::null_mut();
                self.is_open = false;
                return status::OK;
            }
        } else {
            // SAFETY: when open without a handle, `stream` is a live `FILE*`.
            if unsafe { libc::fclose(self.stream.cast()) } == 0 {
                self.stream = ptr::null_mut();
                self.is_open = false;
                return status::OK;
            }
        }
        record_native();
        code::NATIVE_ERROR
    }

    /// `Copy`: the file copied to `destination`; unless `keep_attributes`, the copy gets the source's attributes less
    /// read-only.
    pub fn copy_to(&self, destination: &CStr, fail_if_exists: bool, keep_attributes: bool) -> i32 {
        let p = path(&[&self.volume, &self.directory, &self.file]);
        // SAFETY: `p` and `destination` are NUL-terminated.
        unsafe {
            if PlatCopyFile(cp(&p), destination.as_ptr(), fail_if_exists as c_int) != 0 {
                if !keep_attributes {
                    let attributes = PlatPathGetAttributes(cp(&p));
                    if attributes != PLAT_ATTR_INVALID {
                        PlatPathSetAttributes(destination.as_ptr(), attributes & !PLAT_ATTR_READONLY);
                    }
                }
                return status::OK;
            }
        }
        record_native();
        code::NATIVE_ERROR
    }

    /// `DeleteDirectory`: the (empty) directory removed; kErrorFailed for the root `\`.
    pub fn delete_directory(&self) -> i32 {
        if !fits(&[&self.volume, &self.directory]) {
            return code::BAD_PATH;
        }
        if equals(&self.directory, b"\\") {
            return status::FAILED;
        }
        let p = path(&[&self.volume, &self.directory]);
        // SAFETY: `p` is NUL-terminated.
        if unsafe { PlatRemoveDirectory(cp(&p)) } == 0 {
            record_native();
            return code::NATIVE_ERROR;
        }
        status::OK
    }

    /// `FOpen`: the file as a stdio stream (`PlatFOpen` with `mode`); open meanwhile, closed again on failure.
    pub fn fopen(&mut self, mode: &CStr) -> i32 {
        self.is_open = true;
        if !fits(&[&self.volume, &self.directory, &self.file]) {
            self.is_open = false;
            return code::BAD_PATH;
        }
        let p = path(&[&self.volume, &self.directory, &self.file]);
        // SAFETY: `p` and `mode` are NUL-terminated.
        self.stream = unsafe { PlatFOpen(cp(&p), mode.as_ptr()) };
        if self.stream.is_null() {
            self.is_open = false;
            record_native();
            return code::NATIVE_ERROR;
        }
        status::OK
    }

    /// The rest of an `FOpen`ed file's stream, as `fread` reads it (text mode: CR LF comes back as LF).
    pub fn read_stream(&mut self) -> Vec<u8> {
        let mut out = Vec::new();
        let mut buffer = [0u8; 4096];
        loop {
            // SAFETY: `self.stream` is an open `FILE*` and `buffer` is valid for writes.
            let n = unsafe { libc::fread(buffer.as_mut_ptr().cast(), 1, buffer.len(), self.stream.cast()) };
            if n == 0 {
                break;
            }
            out.extend_from_slice(&buffer[..n]);
        }
        out
    }

    /// `GetFirstFile(pattern, outFile)`: a search of the spec's directory for `pattern`; the first entry that is not
    /// `.` or `..` into `out`. kErrorNotFound when nothing matches, kErrorFailed when the spec is not a directory.
    pub fn first_file(
        &mut self,
        pattern: &CStr,
        out: &mut EeFsSpec,
        startup_volume: &EeFsString,
        startup_directory: &EeFsString,
    ) -> i32 {
        if !self.is_directory() {
            return status::FAILED;
        }
        let mut p = path(&[&self.volume, &self.directory]);
        p.pop();
        p.extend_from_slice(pattern.to_bytes());
        p.push(0);
        // FSFileSpec theSpec(thePath): only its volume and directory are read
        let mut whole = EeFsString::from_bytes(&p[..p.len() - 1]);
        let mut spec = TempSpec::new();
        spec.0.init_path(&whole, startup_volume, startup_directory);
        // SAFETY: `whole` is freshly created above and not used again.
        unsafe { whole.free() };
        let mut data = zeroed_find_data();
        // SAFETY: `p` is NUL-terminated and `data` is writable.
        self.handle = unsafe { PlatFindFirst(cp(&p), &mut data) }.cast();
        if self.handle.is_null() {
            return status::NOT_FOUND;
        }
        if dots(&data) {
            return self.next_file(out);
        }
        found(out, &spec.0.volume, &spec.0.directory, &data);
        reset(out);
        status::OK
    }

    /// `GetNextFile`: the search's next entry that is not `.` or `..` into `out`; at the end the search is closed and
    /// kErrorNoMoreFiles returned. kErrorFailed without a search or when the spec is not a directory.
    pub fn next_file(&mut self, out: &mut EeFsSpec) -> i32 {
        if !(self.is_directory() && !self.handle.is_null()) {
            return status::FAILED;
        }
        loop {
            let mut data = zeroed_find_data();
            // SAFETY: `self.handle` is a live `PlatFind*`.
            let next = unsafe { PlatFindNext(self.handle.cast(), &mut data) };
            if next != PLAT_FILE_OK {
                self.close_search();
                if next == PLAT_FILE_NO_MORE {
                    return code::NO_MORE_FILES;
                }
                record_native();
                return code::NATIVE_ERROR;
            }
            if dots(&data) {
                if !(self.is_directory() && !self.handle.is_null()) {
                    return status::FAILED;
                }
                continue;
            }
            found(out, &self.volume, &self.directory, &data);
            reset(out);
            return status::OK;
        }
    }

    /// `GetLength` of the open file; kErrorFailed for a stream, kErrorNotOpen when closed.
    pub fn get_length(&self, out: &mut u32) -> i32 {
        if !self.is_open {
            return status::NOT_OPEN;
        }
        if self.handle.is_null() {
            return status::FAILED;
        }
        // SAFETY: `self.handle` is a live `PlatFile*`.
        let length = unsafe { PlatFileGetSize(self.handle.cast()) };
        if length == 0xFFFF_FFFF {
            record_native();
            return code::NATIVE_ERROR;
        }
        *out = length;
        status::OK
    }

    /// `GetParentDirectory`: the directory above the spec's (the root stays the root), no file name, closed.
    pub fn parent(&self, out: &mut EeFsSpec) {
        if equals(&self.directory, b"\\") {
            out.volume.assign_bytes(self.volume.bytes());
            out.directory.assign_bytes(self.directory.bytes());
        } else {
            let index = find_backwards(self.directory.bytes(), b"\\", self.directory.length().wrapping_sub(2));
            out.volume.assign_bytes(self.volume.bytes());
            assign_substring(&mut out.directory, &self.directory, 0, index.wrapping_add(1));
        }
        out.file.assign_bytes(b"");
        reset(out);
    }

    /// `GetPosition` in the open file; kErrorFailed for a stream, kErrorNotOpen when closed.
    pub fn get_position(&self, out: &mut i32) -> i32 {
        if !self.is_open {
            return status::NOT_OPEN;
        }
        if self.handle.is_null() {
            return status::FAILED;
        }
        // SAFETY: `self.handle` is a live `PlatFile*`.
        let position = unsafe { PlatFileSeek(self.handle.cast(), 0, PLAT_SEEK_CURRENT) };
        if position == 0xFFFF_FFFF {
            record_native();
            return code::NATIVE_ERROR;
        }
        *out = position as i32;
        status::OK
    }

    /// `IsDirectory`: the spec names an existing directory and no file.
    pub fn is_directory(&self) -> bool {
        if self.file.length() != 0 || !fits(&[&self.volume, &self.directory]) {
            return false;
        }
        let p = path(&[&self.volume, &self.directory]);
        // SAFETY: `p` is NUL-terminated.
        let attributes = unsafe { PlatPathGetAttributes(cp(&p)) };
        attributes != PLAT_ATTR_INVALID && attributes & PLAT_ATTR_DIRECTORY != 0
    }

    /// `Lock` (read-only on; kErrorAlreadyExists when it was).
    pub fn lock(&self) -> i32 {
        lock_file(self, true)
    }

    /// `Unlock` (`PLAT_ATTR_NORMAL`; kErrorAlreadyExists when it was not read-only).
    pub fn unlock(&self) -> i32 {
        lock_file(self, false)
    }

    /// `Open`: the existing file for reading (1), writing (2), appending (4, at its end) or both (anything else).
    pub fn open(&mut self, access: u32) -> i32 {
        self.is_open = true;
        self.file_access = access;
        if !fits(&[&self.volume, &self.directory, &self.file]) {
            self.is_open = false;
            return code::BAD_PATH;
        }
        let platform = if access == FS_ACCESS_READ {
            PLAT_FILE_READ
        } else if access == FS_ACCESS_WRITE || access == FS_ACCESS_APPEND {
            PLAT_FILE_WRITE
        } else {
            PLAT_FILE_READ | PLAT_FILE_WRITE
        };
        let p = path(&[&self.volume, &self.directory, &self.file]);
        // SAFETY: `p` is NUL-terminated; any returned handle is live.
        unsafe {
            let file = PlatFileOpen(cp(&p), platform);
            self.handle = file.cast();
            if file.is_null() {
                self.is_open = false;
                record_native();
                return code::NATIVE_ERROR;
            }
            if access & FS_ACCESS_APPEND != 0 && PlatFileSeek(file, 0, PLAT_SEEK_END) == 0xFFFF_FFFF {
                PlatFileClose(file);
                self.handle = ptr::null_mut();
                self.is_open = false;
                record_native();
                return code::NATIVE_ERROR;
            }
        }
        status::OK
    }

    /// `Read(unsigned char*, length, outRead)`: up to `out.len()` bytes; kErrorEndOfFile when none are left.
    pub fn read_bytes(&self, out: &mut [u8]) -> (i32, u32) {
        if !self.is_open {
            return (status::NOT_OPEN, 0);
        }
        if self.handle.is_null() {
            return (status::FAILED, 0);
        }
        if self.file_access & FS_ACCESS_READ == 0 {
            return (code::NOT_READABLE, 0);
        }
        let mut count = 0u32;
        // SAFETY: `self.handle` is a live `PlatFile*` and `out` is valid for its length.
        let ok = unsafe { PlatFileRead(self.handle.cast(), out.as_mut_ptr().cast(), out.len() as u32, &mut count) };
        if count == 0 {
            if ok != 0 {
                return (status::END_OF_FILE, 0);
            }
            record_native();
            return (code::NATIVE_ERROR, 0);
        }
        (status::OK, count)
    }

    /// The scalar `Read`s: `out.len()` bytes into `out`; kErrorFailed on a short read that reported OK.
    pub fn read_value_bytes(&self, out: &mut [u8]) -> i32 {
        let (result, read) = self.read_bytes(out);
        if read != out.len() as u32 && result == status::OK {
            return status::FAILED;
        }
        result
    }

    /// `SetLength`: the open file ends at `length`.
    pub fn set_length(&self, length: u32) -> i32 {
        if !self.is_open {
            return status::NOT_OPEN;
        }
        if self.handle.is_null() {
            return status::FAILED;
        }
        if self.file_access & 6 == 0 {
            return code::NOT_WRITABLE;
        }
        // SAFETY: `self.handle` is a live `PlatFile*`.
        if unsafe {
            PlatFileSeek(self.handle.cast(), length as i32, PLAT_SEEK_BEGIN) == 0xFFFF_FFFF
                || PlatFileTruncate(self.handle.cast()) == 0
        } {
            record_native();
            return code::NATIVE_ERROR;
        }
        status::OK
    }

    /// `SetPosition`: `offset` from the start (0), the current position (2) or the end (anything else); past the end
    /// only when `extend` on a file opened for writing (else kErrorBeyondEnd).
    pub fn set_position(&self, offset: i32, origin: u32, extend: bool) -> i32 {
        if !self.is_open {
            return status::NOT_OPEN;
        }
        if self.handle.is_null() {
            return status::FAILED;
        }
        // SAFETY: `self.handle` is a live `PlatFile*`.
        unsafe {
            let length = PlatFileGetSize(self.handle.cast());
            if length == 0xFFFF_FFFF {
                record_native();
                return code::NATIVE_ERROR;
            }
            let method = match origin {
                0 => PLAT_SEEK_BEGIN,
                2 => PLAT_SEEK_CURRENT,
                _ => PLAT_SEEK_END,
            };
            let position = PlatFileSeek(self.handle.cast(), 0, method);
            if position == 0xFFFF_FFFF {
                record_native();
                return code::NATIVE_ERROR;
            }
            if position.wrapping_add(offset as u32) > length
                && !(extend && self.file_access & (FS_ACCESS_WRITE | FS_ACCESS_APPEND) != 0)
            {
                return status::BEYOND_END;
            }
            if PlatFileSeek(self.handle.cast(), offset, method) == 0xFFFF_FFFF {
                record_native();
                return code::NATIVE_ERROR;
            }
        }
        status::OK
    }

    /// `Write(const unsigned char*, length, outWritten)`: a native error on a short write.
    pub fn write_bytes(&self, data: &[u8]) -> (i32, u32) {
        if !self.is_open {
            return (status::NOT_OPEN, 0);
        }
        if self.handle.is_null() {
            return (status::FAILED, 0);
        }
        if self.file_access & 6 == 0 {
            return (code::NOT_WRITABLE, 0);
        }
        let mut count = 0u32;
        // SAFETY: `self.handle` is a live `PlatFile*` and `data` is valid for its length.
        let ok = unsafe { PlatFileWrite(self.handle.cast(), data.as_ptr().cast(), data.len() as u32, &mut count) };
        if ok == 0 || count != data.len() as u32 {
            record_native();
            return (code::NATIVE_ERROR, count);
        }
        (status::OK, count)
    }

    /// The scalar `Write`s: `data.len()` bytes of `data`.
    pub fn write_value_bytes(&self, data: &[u8]) -> i32 {
        self.write_bytes(data).0
    }
}

// ---- the mixer's calls on a sound's C++ file (LLE/UI round 7: were File System.cpp's ee_mixercpp_* shims)

/// `spec->GetVolume() + spec->GetDirectory() + spec->GetFile()` into `out` (cut to `capacity` with its NUL, as
/// `snprintf`'s `%s`).
///
/// # Safety
/// `spec` is a live `FSFileSpec`, `out` writable for `capacity` bytes.
pub unsafe fn full_path(spec: *const c_void, out: *mut c_char, capacity: usize) {
    if capacity == 0 {
        return;
    }
    let s = &*(spec as *const EeFsSpec);
    let mut at = 0;
    for part in [s.volume.bytes(), s.directory.bytes(), s.file.bytes()] {
        for &c in part {
            if at + 1 >= capacity {
                break;
            }
            *out.add(at) = c as c_char;
            at += 1;
        }
    }
    *out.add(at) = 0;
}

/// `spec->GetFile()`'s text.
///
/// # Safety
/// `spec` is a live `FSFileSpec`.
pub unsafe fn file_name(spec: *const c_void) -> *const c_char {
    (*(spec as *const EeFsSpec)).file.string()
}

/// Safe helper for downstream crates (e.g. `ee_audio`): reads a live `FSFileSpec` (disk or memory file)
/// and returns `(file_name_bytes, file_contents)`.
pub fn read_spec_bytes(spec: usize) -> Option<(Vec<u8>, Vec<u8>)> {
    if spec == 0 {
        return None;
    }
    // SAFETY: `spec` is a live `FSFileSpec*` (or `FSMemoryFile*`).
    match unsafe { FsFileRef::from_raw(spec as *const EeFsSpec) } {
        FsFileRef::Mem(mem_obj) => {
            let name = mem_obj.spec.file.bytes().to_vec();
            let bytes = mem_obj.state().map_or_else(Vec::new, |m| m.contents().to_vec());
            Some((name, bytes))
        }
        FsFileRef::Spec(s) => {
            let name = s.file.bytes().to_vec();
            let full = s.full_path_bytes();
            let file = read_plat_file(&full)?;
            Some((name, file))
        }
    }
}

/// Safe helper: reads a file at `path` through `PlatFOpen` (preserving platform path forms).
pub fn read_plat_file(path: &[u8]) -> Option<Vec<u8>> {
    let mut z = path.to_vec();
    if z.last() != Some(&0) {
        z.push(0);
    }
    // SAFETY: `z` is NUL-terminated.
    unsafe {
        let stream = PlatFOpen(z.as_ptr().cast(), c"rb".as_ptr());
        if stream.is_null() {
            return None;
        }
        libc::fseek(stream.cast(), 0, libc::SEEK_END);
        let length = libc::ftell(stream.cast());
        libc::fseek(stream.cast(), 0, libc::SEEK_SET);
        let mut file = Vec::new();
        let mut size = 0usize;
        if length > 0 {
            file.resize(length as usize, 0);
            size = libc::fread(file.as_mut_ptr().cast(), 1, length as usize, stream.cast());
        }
        libc::fclose(stream.cast());
        file.truncate(size);
        (size != 0).then_some(file)
    }
}

/// A temporary `FSFileSpec` of the original's (`FSFileSpec theSpec(thePath)`): its strings are freed on drop, it is
/// never opened.
pub struct TempSpec(pub EeFsSpec);

impl TempSpec {
    /// `FSBasicFile()`: three `UString(256)`, read access, version 0, closed (no handle or stream yet).
    pub fn new() -> Self {
        TempSpec(EeFsSpec {
            reserved: ptr::null(),
            volume: EeFsString::with_capacity(256),
            directory: EeFsString::with_capacity(256),
            file: EeFsString::with_capacity(256),
            file_access: FS_ACCESS_READ,
            version: 0,
            is_open: false,
            kind: EE_FS_KIND_SPEC,
            handle: ptr::null_mut(),
            stream: ptr::null_mut(),
        })
    }

    /// `FSFileSpec()` initialised with the process startup volume and directory.
    pub fn startup() -> Self {
        let mut s = Self::new();
        s.0.init(startup_volume(), startup_directory());
        s
    }

    /// `FSFileSpec(const FSFileSpec&)`: `UString()` members (the default capacity) assigned from `from`'s, closed.
    pub fn clone_from(from: &EeFsSpec) -> Self {
        let mut t = TempSpec(EeFsSpec {
            reserved: ptr::null(),
            volume: EeFsString::new(),
            directory: EeFsString::new(),
            file: EeFsString::new(),
            file_access: FS_ACCESS_READ,
            version: 0,
            is_open: false,
            kind: EE_FS_KIND_SPEC,
            handle: ptr::null_mut(),
            stream: ptr::null_mut(),
        });
        t.0.init_copy(from);
        t
    }

    /// `FSFileSpec(const FSFileSpec&)`: `UString()` members (the default capacity) assigned from `from`'s, closed.
    ///
    /// # Safety
    /// `from` is a live record.
    pub unsafe fn copy_of(from: *const EeFsSpec) -> Self {
        Self::clone_from(&*from)
    }

    /// The record, its strings no longer freed here (it becomes part of another record).
    pub fn into_inner(self) -> EeFsSpec {
        let s = std::mem::ManuallyDrop::new(self);
        // SAFETY: read once; `s` is never dropped
        unsafe { ptr::read(&s.0) }
    }
}

impl Default for TempSpec {
    fn default() -> Self {
        Self::new()
    }
}

impl Drop for TempSpec {
    fn drop(&mut self) {
        // ~FSFileSpec(): an open file or a search closed, then the strings freed
        self.0.finish();
        // SAFETY: the three records are live and owned by this `TempSpec`.
        unsafe {
            self.0.volume.free();
            self.0.directory.free();
            self.0.file.free();
        }
    }
}

/// A path built as the original's local `thePath = a + b (+ c)`: only its text is used (a platform call's argument).
fn path(parts: &[&EeFsString]) -> Vec<u8> {
    let mut p = Vec::with_capacity(MAX_PATH as usize + 1);
    for s in parts {
        p.extend_from_slice(s.bytes());
    }
    p.push(0);
    p
}

fn cp(p: &[u8]) -> *const c_char {
    p.as_ptr().cast()
}

/// `a.GetLength() + b.GetLength() (+ c.GetLength()) <= PLAT_MAX_PATH`, in `unsigned long`.
fn fits(parts: &[&EeFsString]) -> bool {
    parts.iter().fold(0u32, |n, s| n.wrapping_add(s.length())) <= MAX_PATH
}

/// `out = s.GetSubstring(start, length)`
fn assign_substring(out: &mut EeFsString, s: &EeFsString, start: u32, length: u32) {
    let bytes = s.bytes();
    let start = (start as usize).min(bytes.len());
    let end = start.saturating_add(length as usize).min(bytes.len());
    let sub = bytes[start..end].to_vec();
    out.assign_bytes(&sub);
}

/// `a == "text"` (strcmp)
fn equals(a: &EeFsString, text: &[u8]) -> bool {
    a.bytes() == text
}

/// The fields every output spec of the original reset: closed, no handle or stream, read access.
fn reset(s: &mut EeFsSpec) {
    s.handle = ptr::null_mut();
    s.stream = ptr::null_mut();
    s.is_open = false;
    s.file_access = FS_ACCESS_READ;
}

/// The search's entry into `out` (the original's two branches: a directory gets the name and a backslash on its
/// directory, a file its name), then closed, no handle or stream, read access.
fn found(out: &mut EeFsSpec, volume: &EeFsString, directory: &EeFsString, data: &PlatFindData) {
    out.volume.assign_bytes(volume.bytes());
    let end = data.mName.iter().position(|&b| b == 0).unwrap_or(data.mName.len());
    let name_bytes = &data.mName[..end];
    if data.mAttributes & PLAT_ATTR_DIRECTORY > 0 {
        let mut dir = directory.bytes().to_vec();
        dir.extend_from_slice(name_bytes);
        out.directory.assign_bytes(&dir);
        if let Some(r) = out.directory.as_record_mut() {
            r.append_bytes(b"\\");
        }
        out.file.assign_bytes(b"");
    } else {
        out.directory.assign_bytes(directory.bytes());
        out.file.assign_bytes(name_bytes);
    }
}

fn dots(data: &PlatFindData) -> bool {
    let end = data.mName.iter().position(|&b| b == 0).unwrap_or(data.mName.len());
    matches!(&data.mName[..end], b"." | b"..")
}

/// `Lock` (read-only on; kErrorAlreadyExists when it was) and `Unlock` (`PLAT_ATTR_NORMAL`; kErrorAlreadyExists
/// when it was not read-only).
fn lock_file(s: &EeFsSpec, on: bool) -> i32 {
    if !fits(&[&s.volume, &s.directory, &s.file]) {
        return code::BAD_PATH;
    }
    let p = path(&[&s.volume, &s.directory, &s.file]);
    // SAFETY: `p` is NUL-terminated.
    let attributes = unsafe { PlatPathGetAttributes(cp(&p)) };
    if attributes == PLAT_ATTR_INVALID {
        record_native();
        return code::NATIVE_ERROR;
    }
    if (attributes & PLAT_ATTR_READONLY != 0) == on {
        return code::ALREADY_EXISTS;
    }
    // SAFETY: `p` is NUL-terminated.
    if unsafe { PlatPathSetAttributes(cp(&p), if on { PLAT_ATTR_READONLY } else { PLAT_ATTR_NORMAL }) } == 0 {
        record_native();
        return code::NATIVE_ERROR;
    }
    status::OK
}

// ------------------------------------------------------------------------------------------- FSBasicFile / FSFileSpec FFI shims (kept for Stage 2 callers)

/// `FSBasicFile()`'s body: read access, version 0, closed.
///
/// # Safety
/// `s` is a live record (its strings constructed).
pub unsafe fn ee_fs_basic_init(s: *mut EeFsSpec) {
    (*s).basic_init();
}

/// `FSBasicFile::Delete`: deletes the file; kErrorAlreadyOpen when open, kErrorBadPath past `PLAT_MAX_PATH`.
///
/// # Safety
/// `s` is a live record.
pub unsafe fn ee_fs_basic_delete(s: *const EeFsSpec) -> i32 {
    (*s).basic_delete()
}

/// `FSFileSpec()`'s body: the startup volume and directory, no file name, closed, read access.
///
/// # Safety
/// `s` is a live record; `startup_volume`/`startup_directory` the live `gStartupVolume`/`gStartupDirectory`.
pub unsafe fn ee_fs_spec_init(
    s: *mut EeFsSpec,
    startup_volume: *const EeFsString,
    startup_directory: *const EeFsString,
) {
    (*s).init(&*startup_volume, &*startup_directory);
}

/// `FSFileSpec(const FSFileSpec&)`: the base's copy, then no handle or stream.
///
/// # Safety
/// Both are live records.
pub unsafe fn ee_fs_spec_init_copy(s: *mut EeFsSpec, from: *const EeFsSpec) {
    (*s).init_copy(&*from);
}

/// `~FSFileSpec()`'s body: an open file closed, else a search handle closed.
///
/// # Safety
/// `s` is a live record.
pub unsafe fn ee_fs_spec_finish(s: *mut EeFsSpec) {
    (*s).finish();
}

/// `operator=`: the names copied, closed, no handle or stream, read access.
///
/// # Safety
/// Both are live records (the same one allowed).
pub unsafe fn ee_fs_spec_assign(s: *mut EeFsSpec, from: *const EeFsSpec) {
    ee_ustring_assign((*s).volume.us(), (*from).volume.usc());
    ee_ustring_assign((*s).directory.us(), (*from).directory.usc());
    ee_ustring_assign((*s).file.us(), (*from).file.usc());
    reset(&mut *s);
}

/// `Create`: an empty new file.
///
/// # Safety
/// `s` is a live record.
pub unsafe fn ee_fs_spec_create(s: *mut EeFsSpec) -> i32 {
    (*s).create()
}

/// `CreateDirectory`: the spec's directory; kErrorAlreadyExists when present.
///
/// # Safety
/// `s` is a live record.
pub unsafe fn ee_fs_spec_create_directory(s: *const EeFsSpec) -> i32 {
    (*s).create_directory()
}

/// `Close`: the file handle, else the stdio stream.
///
/// # Safety
/// `s` is a live record (when open without a handle its stream is a live `FILE*`).
pub unsafe fn ee_fs_spec_close(s: *mut EeFsSpec) -> i32 {
    (*s).close()
}

/// A file of a directory read whole as `FOpen("r")` and `fread` read it (text mode: CR LF comes back as LF), or
/// `None` when it does not open (the Error System's `Filter.txt`; its native error is not recorded, as before).
///
/// # Safety
/// `volume` and `directory` are live strings.
pub(crate) unsafe fn read_text_file(volume: &EeFsString, directory: &EeFsString, file: &[u8]) -> Option<Vec<u8>> {
    let mut name = EeFsString::with_capacity(0);
    name.assign_bytes(file);
    let opened = fits(&[volume, directory, &name]);
    let p = path(&[volume, directory, &name]);
    name.free();
    let stream = if opened { PlatFOpen(cp(&p), c"r".as_ptr()) } else { ptr::null_mut() };
    if stream.is_null() {
        return None;
    }
    let mut out = Vec::new();
    let mut buffer = [0u8; 4096];
    loop {
        let n = libc::fread(buffer.as_mut_ptr().cast(), 1, buffer.len(), stream.cast());
        if n == 0 {
            break;
        }
        out.extend_from_slice(&buffer[..n]);
    }
    libc::fclose(stream.cast());
    Some(out)
}

/// `FOpen`: the file as a stdio stream (`PlatFOpen` with `mode`); open meanwhile, closed again on failure.
///
/// # Safety
/// `s` is a live record, `mode` a C string.
pub unsafe fn ee_fs_spec_fopen(s: *mut EeFsSpec, mode: *const c_char) -> i32 {
    (*s).fopen(CStr::from_ptr(mode))
}

/// The rest of an `FOpen`ed file's stream, as `fread` reads it (text mode: CR LF comes back as LF).
///
/// # Safety
/// `s` is a live record whose stream is open.
pub unsafe fn ee_fs_spec_read_stream(s: *mut EeFsSpec) -> Vec<u8> {
    (*s).read_stream()
}

/// `GetFirstFile(pattern, outFile)`.
///
/// # Safety
/// `s` and `out` are live records (different ones), `pattern` a C string, the startup strings as
/// [`ee_fs_spec_init`].
pub unsafe fn ee_fs_spec_first_file(
    s: *mut EeFsSpec,
    pattern: *const c_char,
    out: *mut EeFsSpec,
    startup_volume: *const EeFsString,
    startup_directory: *const EeFsString,
) -> i32 {
    (*s).first_file(CStr::from_ptr(pattern), &mut *out, &*startup_volume, &*startup_directory)
}

/// `GetNextFile`.
///
/// # Safety
/// `s` and `out` are live records (different ones); `s`'s handle is a search's or NULL.
pub unsafe fn ee_fs_spec_next_file(s: *mut EeFsSpec, out: *mut EeFsSpec) -> i32 {
    (*s).next_file(&mut *out)
}

/// `IsDirectory`: the spec names an existing directory and no file.
///
/// # Safety
/// `s` is a live record.
pub unsafe fn ee_fs_spec_is_directory(s: *const EeFsSpec) -> bool {
    (*s).is_directory()
}

/// `Open`: the existing file for reading (1), writing (2), appending (4, at its end) or both (anything else).
///
/// # Safety
/// `s` is a live record.
pub unsafe fn ee_fs_spec_open(s: *mut EeFsSpec, access: u32) -> i32 {
    (*s).open(access)
}

/// `Write(const unsigned char*, length, outWritten)`: a native error on a short write.
///
/// # Safety
/// `s` is a live record, `data` readable for `length` bytes, `written` writable.
pub unsafe fn ee_fs_spec_write(s: *const EeFsSpec, data: *const u8, length: u32, written: *mut u32) -> i32 {
    let s = &*s;
    let slice = if length == 0 { &[] } else { std::slice::from_raw_parts(data, length as usize) };
    let (res, count) = s.write_bytes(slice);
    if s.is_open && !s.handle.is_null() && s.file_access & 6 != 0 {
        *written = count;
    }
    res
}

// ------------------------------------------------------------------------------------------- File System.cpp

/// `FSGetVolumeAndDirectory`: the path's volume (its first two bytes, or a UNC `\\server` up to the next
/// backslash) and directory (the rest, with a backslash added) into `out`'s volume and directory.
pub fn volume_and_directory(in_path: &EeFsString, out: &mut EeFsSpec) {
    let mut volume = EeFsString::with_capacity(256);
    let mut directory = EeFsString::with_capacity(256);
    assign_substring(&mut volume, in_path, 0, 2);
    if !equals(&volume, b"\\\\") {
        assign_substring(&mut directory, in_path, 2, in_path.length().wrapping_sub(2));
    } else {
        let offset = crate::ustring::find(in_path.bytes(), b"\\", 2);
        assign_substring(&mut volume, in_path, 0, offset);
        assign_substring(&mut directory, in_path, offset, in_path.length().wrapping_sub(offset));
    }
    if let Some(r) = directory.as_record_mut() {
        r.append_bytes(b"\\");
    }
    out.volume.assign_bytes(volume.bytes());
    out.directory.assign_bytes(directory.bytes());
    // SAFETY: `volume` and `directory` are local handles owned by this function.
    unsafe {
        volume.free();
        directory.free();
    }
}

/// `FSInitialize`: the startup volume and directory (upper case) from the path, or from the current directory when
/// the path is empty or not a directory.
///
/// # Safety
/// `in_path` is a live `UString` record; `startup_volume`/`startup_directory` the live `gStartupVolume` and
/// `gStartupDirectory`.
pub unsafe fn ee_fs_initialize(
    in_path: *const EeFsString,
    startup_volume: *mut EeFsString,
    startup_directory: *mut EeFsString,
) {
    let mut current = [0u8; MAX_PATH as usize];
    let mut spec = TempSpec::new();
    spec.0.init(&*startup_volume, &*startup_directory);
    let mut found = false;
    if (*in_path).length() > 0 {
        volume_and_directory(&*in_path, &mut spec.0);
        found = spec.0.is_directory();
    }
    if !found {
        PlatGetCurrentDirectory(current.as_mut_ptr().cast(), MAX_PATH);
        let end = current.iter().position(|&b| b == 0).unwrap_or(current.len());
        let mut p = EeFsString::with_capacity(MAX_PATH);
        p.assign_bytes(&current[..end]);
        volume_and_directory(&p, &mut spec.0);
        p.free();
    }
    (*startup_volume).assign_bytes(spec.0.volume.bytes());
    (*startup_directory).assign_bytes(spec.0.directory.bytes());
    if let Some(r) = (*startup_volume).as_record_mut() {
        r.change_case(true);
    }
    if let Some(r) = (*startup_directory).as_record_mut() {
        r.change_case(true);
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A spec as `FSFileSpec()` makes one over the given startup strings (the C++ members' `UString(256)`).
    pub(crate) fn spec(volume: &EeFsString, directory: &EeFsString) -> TempSpec {
        let mut s = TempSpec::new();
        s.0.basic_init();
        s.0.init(volume, directory);
        s
    }

    pub(crate) fn text(s: &str) -> EeFsString {
        let mut r = EeFsString::with_capacity(256);
        r.assign_bytes(s.as_bytes());
        r
    }

    #[test]
    fn the_record_has_the_cpp_layout() {
        use std::mem::{offset_of, size_of};
        let word = size_of::<usize>();
        let string = word; // a UString is its record's pointer
        assert_eq!(size_of::<EeFsString>(), string);
        assert_eq!(offset_of!(EeFsSpec, volume), word);
        assert_eq!(offset_of!(EeFsSpec, file_access), word + 3 * string);
        assert_eq!(offset_of!(EeFsSpec, handle) % word, 0);
        assert_eq!(size_of::<EeFsSpec>(), offset_of!(EeFsSpec, stream) + word);
    }

    #[test]
    fn a_path_splits_into_volume_directory_and_file() {
        let (v, d) = (text("C:"), text("\\start\\"));
        for (input, volume, directory, file) in [
            ("C:\\a\\b.txt", "C:", "\\a\\", "b.txt"),
            ("C:\\a\\", "C:", "\\a\\", ""),
            ("D:\\x", "D:", "\\", "x"),
            ("ab", "C:", "\\start\\", ""),
            ("abc.txt", "C:", "\\start\\", ""),
        ] {
            let mut s = spec(&v, &d);
            let p = text(input);
            s.0.init_path(&p, &v, &d);
            assert_eq!(s.0.volume.bytes(), volume.as_bytes(), "{input}");
            assert_eq!(s.0.directory.bytes(), directory.as_bytes(), "{input}");
            assert_eq!(s.0.file.bytes(), file.as_bytes(), "{input}");
            assert!(!s.0.is_open && s.0.handle.is_null() && s.0.file_access == FS_ACCESS_READ);
        }
    }

    #[test]
    fn the_parent_of_the_root_is_the_root() {
        let (v, d) = (text("C:"), text("\\a\\b\\"));
        let s = spec(&v, &d);
        let mut out = spec(&v, &d);
        s.0.parent(&mut out.0);
        assert_eq!(out.0.directory.bytes(), b"\\a\\");
        let root = spec(&v, &text("\\"));
        root.0.parent(&mut out.0);
        assert_eq!(out.0.directory.bytes(), b"\\");
    }

    #[test]
    fn a_closed_spec_refuses_io_and_create_checks_the_name() {
        let (v, d) = (text("C:"), text("\\"));
        let mut s = spec(&v, &d);
        let mut n: u32 = 0;
        let mut p: i32 = 0;
        let mut b = [0u8; 4];
        assert_eq!(s.0.read_bytes(&mut b).0, status::NOT_OPEN);
        assert_eq!(s.0.write_bytes(&b).0, status::NOT_OPEN);
        assert_eq!(s.0.get_length(&mut n), status::NOT_OPEN);
        assert_eq!(s.0.get_position(&mut p), status::NOT_OPEN);
        assert_eq!(s.0.close(), status::OK);
        for bad in ["", "  ", "a?b", "c:d", "e|f"] {
            s.0.file.assign_bytes(bad.as_bytes());
            assert_eq!(s.0.create(), status::FAILED, "{bad:?}");
        }
        s.0.file.assign_bytes(&[b'x'; 300]);
        assert_eq!(s.0.create(), code::BAD_PATH);
        assert_eq!(s.0.open(1), code::BAD_PATH);
        assert!(!s.0.is_open);
    }

    #[test]
    fn a_file_round_trips_through_a_real_directory() {
        let dir = std::env::temp_dir().join(format!("ee_fs_spec_unit_{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let native = format!("{}{}", dir.display(), std::path::MAIN_SEPARATOR);
        // the game's form (the POSIX layer maps it back): a 2-byte volume, then the directory
        let game = if cfg!(windows) { native.clone() } else { format!("C:{}", native.replace('/', "\\")) };
        let (v, d) = (text(&game[..2]), text(&game[2..]));
        let mut s = spec(&v, &d);
        s.0.file.assign_bytes(b"f.bin");
        assert_eq!(s.0.create(), status::OK);
        assert_eq!(s.0.create(), code::ALREADY_EXISTS);
        assert_eq!(s.0.open(3), status::OK);
        let v32 = 0x1234_5678u32.to_le_bytes();
        assert_eq!(s.0.write_value_bytes(&v32), status::OK);
        let mut n: u32 = 0;
        assert_eq!(s.0.get_length(&mut n), status::OK);
        assert_eq!(n, 4);
        assert_eq!(s.0.set_position(5, 0, false), status::BEYOND_END);
        assert_eq!(s.0.set_position(0, 0, false), status::OK);
        let mut b = [0u8; 4];
        assert_eq!(s.0.read_value_bytes(&mut b), status::OK);
        assert_eq!(b, v32);
        assert_eq!(s.0.read_value_bytes(&mut b), status::END_OF_FILE);
        assert_eq!(s.0.close(), status::OK);
        // the directory search finds it
        let mut out = spec(&v, &d);
        let mut dirspec = spec(&v, &d);
        assert!(dirspec.0.is_directory());
        assert_eq!(dirspec.0.first_file(c"*.bin", &mut out.0, &v, &d), status::OK);
        assert_eq!(out.0.file.bytes(), b"f.bin");
        assert_eq!(dirspec.0.next_file(&mut out.0), code::NO_MORE_FILES);
        assert!(dirspec.0.handle.is_null());
        assert_eq!(s.0.lock(), status::OK);
        assert_eq!(s.0.lock(), code::ALREADY_EXISTS);
        assert_eq!(s.0.unlock(), status::OK);
        assert_eq!(s.0.basic_delete(), status::OK);
        crate::plat_core::test_remove_dir(&dir);
    }
}
