//! `FSFile` dispatch by object kind ([`EeFsSpec::kind`]) and [`CppFile`], implementing [`FsFile`] and [`FsWrite`].
//!
//! Each `FSFile` is either an `FSFileSpec` (disk file, [`crate::fs::spec`]) or an `FSMemoryFile`
//! ([`crate::fs::memfile`]), distinguished by `EeFsSpec::kind`.

#![deny(unsafe_op_in_unsafe_fn)]

use std::ffi::{c_char, c_void, CStr};

use crate::fs::ffi::{mem_close_disk, mem_copy_disk, mem_fopen_disk};
use crate::fs::file::{FsFile, FsWrite};
use crate::fs::spec::{EeFsSpec, EeFsString, FsFileMut, FsFileRef};
use crate::fs::status;

/// kErrorFailed, the memory file's answer to the disk-only members.
const FAILED: i32 = crate::lle_enums::ESError::kErrorFailed as i32;

// ---- Safe by-kind methods on FsFileRef / FsFileMut (FSFile virtual dispatch) ----

impl<'a> FsFileRef<'a> {
    /// `FSFile::GetIsOpen()` by kind (a memory file is always open).
    pub fn is_open(&self) -> bool {
        match self {
            FsFileRef::Mem(_) => true,
            FsFileRef::Spec(s) => s.is_open,
        }
    }

    /// `FSFile::GetLength(out)` by kind (a memory file: the written length).
    pub fn length(&self, out: &mut u32) -> i32 {
        match self {
            FsFileRef::Mem(o) => {
                *out = o.state().expect("live memory file state").length() as u32;
                status::OK
            }
            FsFileRef::Spec(s) => s.get_length(out),
        }
    }

    /// `FSFile::GetPosition(out)` by kind (a memory file: -1 closed or empty).
    pub fn position(&self, out: &mut i32) -> i32 {
        match self {
            FsFileRef::Mem(o) => {
                *out = o.state().expect("live memory file state").position() as i32;
                status::OK
            }
            FsFileRef::Spec(s) => s.get_position(out),
        }
    }

    /// `FSFile::GetFile()`'s bytes.
    pub fn file_name_bytes(self) -> &'a [u8] {
        self.as_spec().file_name_bytes()
    }
}

impl FsFileMut<'_> {
    /// `FSFile::Read(unsigned char*, length, outRead)` by kind.
    pub fn read_bytes(&mut self, out: &mut [u8]) -> (i32, Option<u32>) {
        match self {
            FsFileMut::Mem(o) => {
                let (result, got) = o.state_mut().expect("live memory file state").read(out);
                #[allow(clippy::unnecessary_cast)]
                (result, got.map(|n| n as u32))
            }
            FsFileMut::Spec(s) => {
                let (result, got) = s.read_bytes(out);
                (result, Some(got))
            }
        }
    }

    /// Scalar `FSFile::ReadBytes` by kind (a short read is a failure).
    pub fn read_value(&mut self, out: &mut [u8]) -> i32 {
        match self {
            FsFileMut::Mem(o) => o.state_mut().expect("live memory file state").read(out).0,
            FsFileMut::Spec(s) => s.read_value_bytes(out),
        }
    }

    /// `FSFile::Write(const unsigned char*, length, outWritten)` by kind.
    pub fn write_bytes(&mut self, data: &[u8]) -> (i32, u32) {
        match self {
            FsFileMut::Mem(o) => {
                let (result, wrote) = o.state_mut().expect("live memory file state").write(data);
                #[allow(clippy::unnecessary_cast)]
                (result, wrote as u32)
            }
            FsFileMut::Spec(s) => s.write_bytes(data),
        }
    }

    /// Scalar `FSFile::WriteBytes` by kind.
    pub fn write_value(&mut self, data: &[u8]) -> i32 {
        match self {
            FsFileMut::Mem(o) => o.state_mut().expect("live memory file state").write(data).0,
            FsFileMut::Spec(s) => s.write_value_bytes(data),
        }
    }

    /// `FSFile::Create()` by kind.
    pub fn create(&mut self) -> i32 {
        match self {
            FsFileMut::Mem(o) => {
                if o.state().expect("live memory file state").data().is_none() {
                    FAILED
                } else {
                    status::OK
                }
            }
            FsFileMut::Spec(s) => s.create(),
        }
    }

    /// `FSFile::Open(access)` by kind.
    pub fn open(&mut self, access: u32) -> i32 {
        match self {
            FsFileMut::Mem(o) => o.state_mut().expect("live memory file state").open(),
            FsFileMut::Spec(s) => s.open(access),
        }
    }

    /// `FSFile::Close()` by kind (a memory file's temporary disk copy closed too).
    pub fn close(&mut self) -> i32 {
        match self {
            FsFileMut::Mem(o) => {
                let state = o.state;
                // SAFETY: `o.state` is a live `EeFsMemFile` disjoint from `o.spec` and `o.temporary_file_name`.
                let m = unsafe { &mut *state };
                mem_close_disk(m, &mut o.spec.stream, &o.temporary_file_name)
            }
            FsFileMut::Spec(s) => s.close(),
        }
    }

    /// `FSFile::Delete()` by kind (a memory file: emptied and closed).
    pub fn delete(&mut self) -> i32 {
        match self {
            FsFileMut::Mem(o) => o.state_mut().expect("live memory file state").delete(),
            FsFileMut::Spec(s) => s.basic_delete(),
        }
    }

    /// `FSFile::SetPosition(offset, origin, extend)` by kind (a memory file: within the written data).
    pub fn set_position(&mut self, offset: i32, origin: u32, extend: bool) -> i32 {
        match self {
            FsFileMut::Mem(o) => o.state_mut().expect("live memory file state").set_position(offset as i64, origin),
            FsFileMut::Spec(s) => s.set_position(offset, origin, extend),
        }
    }

    /// `FSFile::Copy(destination, overwrite, keepTimes)` by kind.
    pub fn copy(&mut self, destination: &CStr, overwrite: bool, keep_times: bool) -> i32 {
        match self {
            FsFileMut::Mem(o) => mem_copy_disk(o.state_mut().expect("live memory file state"), destination, overwrite),
            FsFileMut::Spec(s) => s.copy_to(destination, overwrite, keep_times),
        }
    }

    /// `FSFile::FOpen(mode)` by kind (a memory file: a temporary disk copy).
    pub fn fopen(&mut self, mode: &CStr) -> i32 {
        match self {
            FsFileMut::Mem(o) => {
                let state = o.state;
                // SAFETY: `o.state` is a live `EeFsMemFile` disjoint from `o.spec` and `o.temporary_file_name`.
                let m = unsafe { &mut *state };
                mem_fopen_disk(m, mode, &mut o.spec.stream, &mut o.temporary_file_name)
            }
            FsFileMut::Spec(s) => s.fopen(mode),
        }
    }

    /// `FSFile::GetFirstFile(pattern, out)` by kind (a memory file: kErrorFailed).
    pub fn first_file(
        &mut self,
        pattern: &CStr,
        out: &mut EeFsSpec,
        startup_volume: &EeFsString,
        startup_directory: &EeFsString,
    ) -> i32 {
        match self {
            FsFileMut::Mem(_) => FAILED,
            FsFileMut::Spec(s) => s.first_file(pattern, out, startup_volume, startup_directory),
        }
    }

    /// `FSFile::GetNextFile(out)` by kind (a memory file: kErrorFailed).
    pub fn next_file(&mut self, out: &mut EeFsSpec) -> i32 {
        match self {
            FsFileMut::Mem(_) => FAILED,
            FsFileMut::Spec(s) => s.next_file(out),
        }
    }
}

// ---- FFI shims over raw pointers (kept intact for Stage 2 callers) ----

/// `Read(unsigned char*, length, read)` on a C++ file; `r` NULL: the scalars' `ReadBytes`, whose short read is a
/// failure.
///
/// # Safety
/// `file` is a live `FSFile`, `out` valid for `length` bytes, `r` null or writable.
pub unsafe fn file_read(file: *mut c_void, out: *mut u8, length: u32, r: *mut u32) -> i32 {
    // SAFETY: the function's contract
    unsafe {
        let mut f = FsFileMut::from_raw(file as *mut EeFsSpec);
        let slice = if length == 0 { &mut [] } else { std::slice::from_raw_parts_mut(out, length as usize) };
        if r.is_null() {
            f.read_value(slice)
        } else {
            let (result, got) = f.read_bytes(slice);
            if let Some(got) = got {
                *r = got;
            }
            result
        }
    }
}

/// `Write(const unsigned char*, length, written)` on a C++ file; `w` NULL: the scalars'.
///
/// # Safety
/// `file` is a live `FSFile`, `data` valid for `length` bytes, `w` null or writable.
pub unsafe fn file_write(file: *mut c_void, data: *const u8, length: u32, w: *mut u32) -> i32 {
    // SAFETY: the function's contract
    unsafe {
        let mut f = FsFileMut::from_raw(file as *mut EeFsSpec);
        let slice = if length == 0 { &[] } else { std::slice::from_raw_parts(data, length as usize) };
        if w.is_null() {
            f.write_value(slice)
        } else {
            let (result, wrote) = f.write_bytes(slice);
            *w = wrote;
            result
        }
    }
}

/// `Create()`.
///
/// # Safety
/// `file` is a live `FSFile`.
pub unsafe fn file_create(file: *mut c_void) -> i32 {
    // SAFETY: the function's contract
    unsafe { FsFileMut::from_raw(file as *mut EeFsSpec).create() }
}

/// `Open(access)`.
///
/// # Safety
/// `file` is a live `FSFile`.
pub unsafe fn file_open(file: *mut c_void, access: u32) -> i32 {
    // SAFETY: the function's contract
    unsafe { FsFileMut::from_raw(file as *mut EeFsSpec).open(access) }
}

/// `Close()` (a memory file's temporary disk copy closed too).
///
/// # Safety
/// `file` is a live `FSFile`.
pub unsafe fn file_close(file: *mut c_void) -> i32 {
    // SAFETY: the function's contract
    unsafe { FsFileMut::from_raw(file as *mut EeFsSpec).close() }
}

/// `Delete()`.
///
/// # Safety
/// `file` is a live `FSFile`.
pub unsafe fn file_delete(file: *mut c_void) -> i32 {
    // SAFETY: the function's contract
    unsafe { FsFileMut::from_raw(file as *mut EeFsSpec).delete() }
}

/// `GetIsOpen()`.
///
/// # Safety
/// `file` is a live `FSFile`.
pub unsafe fn file_is_open(file: *mut c_void) -> bool {
    // SAFETY: the function's contract
    unsafe { FsFileRef::from_raw(file as *const EeFsSpec).is_open() }
}

/// `GetLength(outLength)`.
///
/// # Safety
/// `file` is a live `FSFile`, `out` writable.
pub unsafe fn file_length(file: *mut c_void, out: *mut u32) -> i32 {
    // SAFETY: the function's contract
    unsafe { FsFileRef::from_raw(file as *const EeFsSpec).length(&mut *out) }
}

/// `GetFile()`'s text (the file name).
///
/// # Safety
/// `file` is a live `FSFile`.
pub unsafe fn file_name(file: *mut c_void) -> *const c_char {
    // SAFETY: the function's contract: the record's name string
    unsafe { (*(file as *const EeFsSpec)).file.string() }
}

/// `FSFile::Delete()` by kind.
///
/// # Safety
/// `s` is a live `FSFile`.
pub unsafe fn ee_fs_file_delete(s: *mut EeFsSpec) -> i32 {
    // SAFETY: the function's contract
    unsafe { FsFileMut::from_raw(s).delete() }
}

/// `FSFile::Close()` by kind.
///
/// # Safety
/// `s` is a live `FSFile`.
pub unsafe fn ee_fs_file_close(s: *mut EeFsSpec) -> i32 {
    // SAFETY: the function's contract
    unsafe { FsFileMut::from_raw(s).close() }
}

/// `FSFile::Copy(destination, overwrite, keepTimes)` by kind.
///
/// # Safety
/// `s` is a live `FSFile`, `destination` a C string.
pub unsafe fn ee_fs_file_copy(s: *mut EeFsSpec, destination: *const c_char, overwrite: bool, keep_times: bool) -> i32 {
    // SAFETY: the function's contract
    unsafe { FsFileMut::from_raw(s).copy(CStr::from_ptr(destination), overwrite, keep_times) }
}

/// `FSFile::Create()` by kind.
///
/// # Safety
/// `s` is a live `FSFile`.
pub unsafe fn ee_fs_file_create(s: *mut EeFsSpec) -> i32 {
    // SAFETY: the function's contract
    unsafe { FsFileMut::from_raw(s).create() }
}

/// `FSFile::FOpen(mode)` by kind.
///
/// # Safety
/// `s` is a live `FSFile`, `mode` a C string.
pub unsafe fn ee_fs_file_fopen(s: *mut EeFsSpec, mode: *const c_char) -> i32 {
    // SAFETY: the function's contract
    unsafe { FsFileMut::from_raw(s).fopen(CStr::from_ptr(mode)) }
}

/// `FSFile::GetFirstFile(pattern, out)` by kind.
///
/// # Safety
/// `s` and `out` are live files (different ones), `pattern` a C string, startup strings live.
pub unsafe fn ee_fs_file_first_file(
    s: *mut EeFsSpec,
    pattern: *const c_char,
    out: *mut EeFsSpec,
    startup_volume: *const EeFsString,
    startup_directory: *const EeFsString,
) -> i32 {
    // SAFETY: the function's contract
    unsafe {
        FsFileMut::from_raw(s).first_file(CStr::from_ptr(pattern), &mut *out, &*startup_volume, &*startup_directory)
    }
}

/// `FSFile::GetIsOpen()` by kind.
///
/// # Safety
/// `s` is a live `FSFile`.
pub unsafe fn ee_fs_file_is_open(s: *const EeFsSpec) -> bool {
    // SAFETY: the function's contract
    unsafe { FsFileRef::from_raw(s).is_open() }
}

/// `FSFile::GetLength(out)` by kind.
///
/// # Safety
/// `s` is a live `FSFile`, `out` writable.
pub unsafe fn ee_fs_file_get_length(s: *const EeFsSpec, out: *mut u32) -> i32 {
    // SAFETY: the function's contract
    unsafe { FsFileRef::from_raw(s).length(&mut *out) }
}

/// `FSFile::GetNextFile(out)` by kind.
///
/// # Safety
/// `s` and `out` are live files.
pub unsafe fn ee_fs_file_next_file(s: *mut EeFsSpec, out: *mut EeFsSpec) -> i32 {
    // SAFETY: the function's contract
    unsafe { FsFileMut::from_raw(s).next_file(&mut *out) }
}

/// `FSFile::GetPosition(out)` by kind.
///
/// # Safety
/// `s` is a live `FSFile`, `out` writable.
pub unsafe fn ee_fs_file_get_position(s: *const EeFsSpec, out: *mut i32) -> i32 {
    // SAFETY: the function's contract
    unsafe { FsFileRef::from_raw(s).position(&mut *out) }
}

/// `FSFile::Open(access)` by kind.
///
/// # Safety
/// `s` is a live `FSFile`.
pub unsafe fn ee_fs_file_open(s: *mut EeFsSpec, access: u32) -> i32 {
    // SAFETY: the function's contract
    unsafe { FsFileMut::from_raw(s).open(access) }
}

/// `FSFile::Read(unsigned char*, length, read)` by kind.
///
/// # Safety
/// `s` is a live `FSFile`, `out` valid for `length` bytes, `read` null or writable.
pub unsafe fn ee_fs_file_read(s: *mut EeFsSpec, out: *mut u8, length: u32, read: *mut u32) -> i32 {
    // SAFETY: the function's contract
    unsafe { file_read(s.cast(), out, length, read) }
}

/// `FSFile::SetPosition(offset, origin, extend)` by kind.
///
/// # Safety
/// `s` is a live `FSFile`.
pub unsafe fn ee_fs_file_set_position(s: *mut EeFsSpec, offset: i32, origin: u32, extend: bool) -> i32 {
    // SAFETY: the function's contract
    unsafe { FsFileMut::from_raw(s).set_position(offset, origin, extend) }
}

/// `FSFile::Write(const unsigned char*, length, written)` by kind.
///
/// # Safety
/// `s` is a live `FSFile`, `data` valid for `length` bytes, `written` null or writable.
pub unsafe fn ee_fs_file_write(s: *mut EeFsSpec, data: *const u8, length: u32, written: *mut u32) -> i32 {
    // SAFETY: the function's contract
    unsafe { file_write(s.cast(), data, length, written) }
}

// ---- CppFile ----

/// An `FSFile*` (any subclass), read and written by its kind.
#[derive(Clone, Copy, Debug)]
pub struct CppFile(pub *mut c_void);

impl CppFile {
    /// Shared view of the underlying `FSFile` (`FSFileSpec` or `FSMemoryFile`).
    pub fn as_file(&self) -> FsFileRef<'_> {
        // SAFETY: `self.0` is a live `FSFile` (`EeFsSpec` or `EeFsMemFileObj`).
        unsafe { FsFileRef::from_raw(self.0 as *const EeFsSpec) }
    }

    /// Mutable view of the underlying `FSFile` (`FSFileSpec` or `FSMemoryFile`).
    pub fn as_file_mut(&mut self) -> FsFileMut<'_> {
        // SAFETY: `self.0` is a live `FSFile` (`EeFsSpec` or `EeFsMemFileObj`).
        unsafe { FsFileMut::from_raw(self.0 as *mut EeFsSpec) }
    }

    /// `Read(char*, length, read)`: the status and the count.
    pub fn read_text(&mut self, out: &mut [u8]) -> (i32, u32) {
        #[cfg(test)]
        if let Some(res) = tests::with_mem(self.0, |m| m.read_any(out, "read_text")) {
            return res;
        }
        let (status, got) = self.as_file_mut().read_bytes(out);
        (status, got.unwrap_or(0))
    }

    /// `Read(int32_t&)`.
    pub fn read_i32(&mut self, value: &mut i32) -> i32 {
        #[cfg(test)]
        if let Some(res) = tests::with_mem(self.0, |m| m.read_i32(value)) {
            return res;
        }
        let mut bytes = value.to_le_bytes();
        let status = self.as_file_mut().read_value(&mut bytes);
        *value = i32::from_le_bytes(bytes);
        status
    }

    /// `Read(float&)`.
    pub fn read_f32(&mut self, value: &mut f32) -> i32 {
        #[cfg(test)]
        if let Some(res) = tests::with_mem(self.0, |m| m.read_f32(value)) {
            return res;
        }
        let mut bytes = value.to_le_bytes();
        let status = self.as_file_mut().read_value(&mut bytes);
        *value = f32::from_le_bytes(bytes);
        status
    }

    /// `Write(const int32_t&)`.
    pub fn write_i32(&mut self, value: i32) -> i32 {
        #[cfg(test)]
        if let Some(res) = tests::with_mem(self.0, |m| m.write_i32(value)) {
            return res;
        }
        self.as_file_mut().write_value(&value.to_le_bytes())
    }

    /// `Write(const float&)`.
    pub fn write_f32(&mut self, value: f32) -> i32 {
        #[cfg(test)]
        if let Some(res) = tests::with_mem(self.0, |m| m.write_f32(value)) {
            return res;
        }
        self.as_file_mut().write_value(&value.to_le_bytes())
    }

    /// `Read(unsigned char&)`.
    pub fn read_u8(&mut self, value: &mut u8) -> i32 {
        #[cfg(test)]
        if let Some(res) = tests::with_mem(self.0, |m| m.read_u8(value)) {
            return res;
        }
        let mut bytes = [*value];
        let status = self.as_file_mut().read_value(&mut bytes);
        *value = bytes[0];
        status
    }

    /// `Read(unsigned short&)`.
    pub fn read_u16(&mut self, value: &mut u16) -> i32 {
        #[cfg(test)]
        if let Some(res) = tests::with_mem(self.0, |m| m.read_u16(value)) {
            return res;
        }
        let mut bytes = value.to_le_bytes();
        let status = self.as_file_mut().read_value(&mut bytes);
        *value = u16::from_le_bytes(bytes);
        status
    }

    /// `Write(const unsigned char&)`.
    pub fn write_u8(&mut self, value: u8) -> i32 {
        #[cfg(test)]
        if let Some(res) = tests::with_mem(self.0, |m| m.write_u8(value)) {
            return res;
        }
        self.as_file_mut().write_value(&[value])
    }

    /// `Write(const unsigned short&)`.
    pub fn write_u16(&mut self, value: u16) -> i32 {
        #[cfg(test)]
        if let Some(res) = tests::with_mem(self.0, |m| m.write_u16(value)) {
            return res;
        }
        self.as_file_mut().write_value(&value.to_le_bytes())
    }

    /// `GetIsOpen()`.
    pub fn is_open(&self) -> bool {
        #[cfg(test)]
        if let Some(res) = tests::with_mem(self.0, |m| {
            m.log.push("is_open".into());
            true
        }) {
            return res;
        }
        self.as_file().is_open()
    }

    /// `Read(bool&)`: the status (`value` is the C++ bool after the read, whatever the file's byte).
    pub fn read_bool(&mut self, value: &mut bool) -> i32 {
        #[cfg(test)]
        if let Some(res) = tests::with_mem(self.0, |m| m.read_bool(value)) {
            return res;
        }
        let mut byte = [u8::from(*value)];
        let status = self.as_file_mut().read_value(&mut byte);
        *value = byte[0] != 0;
        status
    }

    /// `Write(const bool&)`.
    pub fn write_bool(&mut self, value: bool) -> i32 {
        #[cfg(test)]
        if let Some(res) = tests::with_mem(self.0, |m| m.write_bool(value)) {
            return res;
        }
        self.as_file_mut().write_value(&[u8::from(value)])
    }

    /// `Write(const char*, length, written)`: the status and the count.
    pub fn write_text(&mut self, data: &[u8]) -> (i32, u32) {
        #[cfg(test)]
        if let Some(res) = tests::with_mem(self.0, |m| m.write_any(data, "write_text")) {
            return res;
        }
        self.as_file_mut().write_bytes(data)
    }

    /// `Open(access)`.
    pub fn open(&mut self, access: u32) -> i32 {
        self.as_file_mut().open(access)
    }

    /// `Close()`.
    pub fn close(&mut self) -> i32 {
        self.as_file_mut().close()
    }

    /// `Create()`.
    pub fn create(&mut self) -> i32 {
        self.as_file_mut().create()
    }

    /// `Delete()`.
    pub fn delete(&mut self) -> i32 {
        self.as_file_mut().delete()
    }

    /// `GetLength(out)`.
    pub fn length(&self, out: &mut u32) -> i32 {
        self.as_file().length(out)
    }

    /// `GetPosition(out)`.
    pub fn position(&self, out: &mut i32) -> i32 {
        self.as_file().position(out)
    }

    /// `SetPosition(offset, origin, extend)`.
    pub fn set_position(&mut self, offset: i32, origin: u32, extend: bool) -> i32 {
        self.as_file_mut().set_position(offset, origin, extend)
    }

    /// `GetFile()`'s bytes.
    pub fn file_name_bytes(&self) -> &[u8] {
        self.as_file().file_name_bytes()
    }
}

/// `FSFile::Read(long&)`: through a 32-bit copy that starts as the old value and is stored back even when the read
/// fails (`Read(int32_t&)`; 4 bytes on every data model).
///
/// # Safety
/// `file` is a live `FSFile*`; `value` is valid.
pub unsafe fn ee_fs_read_long(file: *mut c_void, value: *mut i32) -> i32 {
    // SAFETY: the function's contract
    unsafe {
        let mut v = *value;
        let status = CppFile(file).read_i32(&mut v);
        *value = v;
        status
    }
}

/// `FSFile::Read(unsigned long&)`: as [`ee_fs_read_long`] through `Read(uint32_t&)`.
///
/// # Safety
/// As [`ee_fs_read_long`].
pub unsafe fn ee_fs_read_ulong(file: *mut c_void, value: *mut u32) -> i32 {
    // SAFETY: the function's contract
    unsafe {
        let mut v = *value;
        let status = CppFile(file).read_u32(&mut v);
        *value = v;
        status
    }
}

impl FsFile for CppFile {
    fn read_u32(&mut self, value: &mut u32) -> i32 {
        #[cfg(test)]
        if let Some(res) = tests::with_mem(self.0, |m| m.read_u32(value)) {
            return res;
        }
        let mut bytes = value.to_le_bytes();
        let status = self.as_file_mut().read_value(&mut bytes);
        *value = u32::from_le_bytes(bytes);
        status
    }
    fn read_bytes(&mut self, out: &mut [u8]) -> (i32, u32) {
        #[cfg(test)]
        if let Some(res) = tests::with_mem(self.0, |m| m.read_any(out, "read_bytes")) {
            return res;
        }
        let (status, got) = self.as_file_mut().read_bytes(out);
        (status, got.unwrap_or(0))
    }
    fn read_text(&mut self, out: &mut [u8]) -> (i32, u32) {
        CppFile::read_text(self, out)
    }
}

impl FsWrite for CppFile {
    fn write_u32(&mut self, value: u32) -> i32 {
        #[cfg(test)]
        if let Some(res) = tests::with_mem(self.0, |m| m.write_u32(value)) {
            return res;
        }
        self.as_file_mut().write_value(&value.to_le_bytes())
    }
    fn write_bytes(&mut self, data: &[u8]) -> (i32, u32) {
        #[cfg(test)]
        if let Some(res) = tests::with_mem(self.0, |m| m.write_any(data, "write_bytes")) {
            return res;
        }
        self.as_file_mut().write_bytes(data)
    }
    fn write_text(&mut self, data: &[u8]) -> (i32, u32) {
        CppFile::write_text(self, data)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use std::sync::Mutex;

    /// The test double's file: a byte vector with a read position, every call logged.
    pub(crate) struct MemFile {
        pub(crate) data: Vec<u8>,
        pub(crate) pos: usize,
        pub(crate) log: Vec<String>,
    }

    impl MemFile {
        pub(super) fn read_u32(&mut self, v: &mut u32) -> i32 {
            self.log.push("read_u32".into());
            if self.pos + 4 > self.data.len() {
                return 0x12;
            }
            *v = u32::from_le_bytes(self.data[self.pos..self.pos + 4].try_into().unwrap());
            self.pos += 4;
            0
        }
        pub(super) fn read_any(&mut self, out: &mut [u8], what: &str) -> (i32, u32) {
            self.log.push(format!("{what} {}", out.len()));
            let k = (self.data.len() - self.pos).min(out.len());
            out[..k].copy_from_slice(&self.data[self.pos..self.pos + k]);
            self.pos += k;
            (0, k as u32)
        }
        pub(super) fn write_u32(&mut self, v: u32) -> i32 {
            self.log.push(format!("write_u32 {v}"));
            self.data.extend_from_slice(&v.to_le_bytes());
            0
        }
        pub(super) fn write_any(&mut self, data: &[u8], what: &str) -> (i32, u32) {
            self.log.push(format!("{what} {}", data.len()));
            self.data.extend_from_slice(data);
            (0, data.len() as u32)
        }
        pub(super) fn read_i32(&mut self, v: &mut i32) -> i32 {
            let mut u = 0u32;
            let r = self.read_u32(&mut u);
            self.log.last_mut().unwrap().replace_range(.., "read_i32");
            if r == 0 {
                *v = u as i32;
            }
            r
        }
        pub(super) fn read_f32(&mut self, v: &mut f32) -> i32 {
            let mut u = 0u32;
            let r = self.read_u32(&mut u);
            self.log.last_mut().unwrap().replace_range(.., "read_f32");
            if r == 0 {
                *v = f32::from_bits(u);
            }
            r
        }
        pub(super) fn write_i32(&mut self, v: i32) -> i32 {
            let r = self.write_u32(v as u32);
            self.log.last_mut().unwrap().replace_range(.., &format!("write_i32 {v}"));
            r
        }
        pub(super) fn write_f32(&mut self, v: f32) -> i32 {
            let r = self.write_u32(v.to_bits());
            self.log.last_mut().unwrap().replace_range(.., &format!("write_f32 {v}"));
            r
        }
        pub(super) fn read_u8(&mut self, v: &mut u8) -> i32 {
            self.log.push("read_u8".into());
            let Some(&b) = self.data.get(self.pos) else { return 0x12 };
            *v = b;
            self.pos += 1;
            0
        }
        pub(super) fn read_u16(&mut self, v: &mut u16) -> i32 {
            self.log.push("read_u16".into());
            if self.pos + 2 > self.data.len() {
                return 0x12;
            }
            *v = u16::from_le_bytes([self.data[self.pos], self.data[self.pos + 1]]);
            self.pos += 2;
            0
        }
        pub(super) fn write_u8(&mut self, v: u8) -> i32 {
            self.log.push(format!("write_u8 {v}"));
            self.data.push(v);
            0
        }
        pub(super) fn write_u16(&mut self, v: u16) -> i32 {
            self.log.push(format!("write_u16 {v}"));
            self.data.extend_from_slice(&v.to_le_bytes());
            0
        }
        pub(super) fn read_bool(&mut self, v: &mut bool) -> i32 {
            self.log.push("read_bool".into());
            if self.pos >= self.data.len() {
                return 0x12;
            }
            *v = self.data[self.pos] != 0;
            self.pos += 1;
            0
        }
        pub(super) fn write_bool(&mut self, v: bool) -> i32 {
            self.log.push(format!("write_bool {v}"));
            self.data.push(u8::from(v));
            0
        }
    }

    static LOCK: Mutex<()> = Mutex::new(());
    thread_local! {
        /// Whether this test thread's `CppFile` calls target a [`MemFile`].
        static USE_MEM: std::cell::Cell<bool> = const { std::cell::Cell::new(false) };
    }

    pub(super) fn with_mem<R>(f: *mut c_void, op: impl FnOnce(&mut MemFile) -> R) -> Option<R> {
        USE_MEM.with(|u| u.get()).then(|| {
            // SAFETY: while `USE_MEM` is true on this thread, `CppFile.0` is the `&mut MemFile` from `with_file`.
            op(unsafe { &mut *(f as *mut MemFile) })
        })
    }

    struct ResetMem;
    impl Drop for ResetMem {
        fn drop(&mut self) {
            USE_MEM.with(|u| u.set(false));
        }
    }

    /// Runs `f` on a logging test file holding `data` (one test at a time).
    pub(crate) fn with_file<R>(data: &[u8], f: impl FnOnce(CppFile) -> R) -> (R, MemFile) {
        let _guard = LOCK.lock().unwrap_or_else(|e| e.into_inner());
        USE_MEM.with(|u| u.set(true));
        let _reset = ResetMem;
        let mut m = MemFile { data: data.to_vec(), pos: 0, log: Vec::new() };
        let r = f(CppFile(&mut m as *mut MemFile as *mut c_void));
        (r, m)
    }

    #[test]
    fn a_long_is_read_through_a_32_bit_copy_kept_on_a_short_read() {
        let ((), m) = with_file(&[0xfe, 0xff, 0xff, 0xff, 1, 2], |f| {
            let mut v: i32 = 5;
            // SAFETY: a registered file and a valid value
            assert_eq!(unsafe { ee_fs_read_long(f.0, &mut v) }, 0);
            assert_eq!(v, -2);
            let mut u: u32 = 9;
            // SAFETY: as above
            assert_eq!(unsafe { ee_fs_read_ulong(f.0, &mut u) }, 0x12);
            assert_eq!(u, 9);
        });
        assert_eq!(m.log, ["read_i32", "read_u32"]);
    }

    #[test]
    fn the_calls_reach_the_registered_table() {
        let ((), m) = with_file(&[7, 0, 0, 0, b'a', b'b', b'c'], |mut f| {
            let mut v = 0;
            assert_eq!(f.read_u32(&mut v), 0);
            assert_eq!(v, 7);
            let mut two = [0u8; 2];
            assert_eq!(FsFile::read_bytes(&mut f, &mut two), (0, 2));
            assert_eq!(&two, b"ab");
            let mut rest = [0u8; 4];
            assert_eq!(CppFile::read_text(&mut f, &mut rest), (0, 1));
            assert_eq!(f.write_u32(9), 0);
            assert_eq!(FsWrite::write_bytes(&mut f, b"xy"), (0, 2));
            assert_eq!(CppFile::write_text(&mut f, b"z"), (0, 1));
        });
        assert_eq!(m.log, ["read_u32", "read_bytes 2", "read_text 4", "write_u32 9", "write_bytes 2", "write_text 1"]);
        assert_eq!(&m.data[7..], &[9, 0, 0, 0, b'x', b'y', b'z']);
    }

    #[test]
    fn the_small_values_and_the_open_state_reach_the_table() {
        let ((), m) = with_file(&[7, 1, 2], |mut f| {
            assert!(f.is_open());
            let (mut b, mut s) = (0u8, 0u16);
            assert_eq!(f.read_u8(&mut b), 0);
            assert_eq!(f.read_u16(&mut s), 0);
            assert_eq!((b, s), (7, 0x201));
            assert_eq!(f.read_u8(&mut b), 0x12);
            assert_eq!(f.write_u8(5), 0);
            assert_eq!(f.write_u16(0x302), 0);
        });
        assert_eq!(m.log, ["is_open", "read_u8", "read_u16", "read_u8", "write_u8 5", "write_u16 770"]);
        assert_eq!(&m.data[3..], &[5, 2, 3]);
    }

    #[test]
    fn a_bool_is_read_as_any_non_zero_byte_and_kept_on_a_short_read() {
        let ((), m) = with_file(&[3, 0], |mut f| {
            let mut v = false;
            assert_eq!(f.read_bool(&mut v), 0);
            assert!(v);
            assert_eq!(f.read_bool(&mut v), 0);
            assert!(!v);
            v = true;
            assert_eq!(f.read_bool(&mut v), 0x12);
            assert!(v);
            assert_eq!(f.write_bool(true), 0);
        });
        assert_eq!(m.log, ["read_bool", "read_bool", "read_bool", "write_bool true"]);
        assert_eq!(&m.data[2..], &[1]);
    }

    #[test]
    fn a_memory_file_is_read_and_written_by_its_kind() {
        use crate::fs::ffi::ee_fs_mem_new;
        use crate::fs::spec::{EeFsMemFileObj, EeFsString, TempSpec, EE_FS_KIND_MEMORY};
        let mut spec = TempSpec::new().into_inner();
        spec.kind = EE_FS_KIND_MEMORY;
        let state = ee_fs_mem_new(16, true, 1);
        let mut o = EeFsMemFileObj { spec, temporary_file_name: EeFsString::with_capacity(4), state, owns_state: true };
        let mut f = CppFile(&mut o as *mut EeFsMemFileObj as *mut c_void);
        assert!(f.is_open());
        assert_eq!(f.write_u32(0x0403_0201), 0);
        assert_eq!(f.write_bool(true), 0);
        assert_eq!(CppFile::write_text(&mut f, b"ab"), (0, 2));
        // SAFETY: the live contents
        unsafe { (*state).set_position(0, 0) };
        let (mut v, mut b, mut t) = (0u32, false, [0u8; 2]);
        assert_eq!(f.read_u32(&mut v), 0);
        assert_eq!(f.read_bool(&mut b), 0);
        assert_eq!(CppFile::read_text(&mut f, &mut t), (0, 2));
        assert_eq!((v, b, &t), (0x0403_0201, true, b"ab"));
        assert_ne!(f.read_u8(&mut 0), 0);
        // SAFETY: made above
        unsafe { drop(Box::from_raw(state)) };
    }
}
