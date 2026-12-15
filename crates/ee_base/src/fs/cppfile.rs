//! `FSFile` dispatch by object kind ([`EeFsSpec::kind`]) and [`CppFile`], implementing [`FsFile`] and [`FsWrite`].
//!
//! Each `FSFile` is either an `FSFileSpec` (disk file, [`crate::fs::spec`]) or an `FSMemoryFile`
//! ([`crate::fs::memfile`]), distinguished by `EeFsSpec::kind`.

use std::ffi::{c_void, CStr};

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
                *out = o.state().length() as u32;
                status::OK
            }
            FsFileRef::Spec(s) => s.get_length(out),
        }
    }

    /// `FSFile::GetPosition(out)` by kind (a memory file: -1 closed or empty).
    pub fn position(&self, out: &mut i32) -> i32 {
        match self {
            FsFileRef::Mem(o) => {
                *out = o.state().position() as i32;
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
                let (result, got) = o.state_mut().read(out);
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
            FsFileMut::Mem(o) => o.state_mut().read(out).0,
            FsFileMut::Spec(s) => s.read_value_bytes(out),
        }
    }

    /// `FSFile::Write(const unsigned char*, length, outWritten)` by kind.
    pub fn write_bytes(&mut self, data: &[u8]) -> (i32, u32) {
        match self {
            FsFileMut::Mem(o) => {
                let (result, wrote) = o.state_mut().write(data);
                #[allow(clippy::unnecessary_cast)]
                (result, wrote as u32)
            }
            FsFileMut::Spec(s) => s.write_bytes(data),
        }
    }

    /// Scalar `FSFile::WriteBytes` by kind.
    pub fn write_value(&mut self, data: &[u8]) -> i32 {
        match self {
            FsFileMut::Mem(o) => o.state_mut().write(data).0,
            FsFileMut::Spec(s) => s.write_value_bytes(data),
        }
    }

    /// `FSFile::Create()` by kind.
    pub fn create(&mut self) -> i32 {
        match self {
            FsFileMut::Mem(o) => {
                if o.state().data().is_none() {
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
            FsFileMut::Mem(o) => o.state_mut().open(),
            FsFileMut::Spec(s) => s.open(access),
        }
    }

    /// `FSFile::Close()` by kind (a memory file's temporary disk copy closed too).
    pub fn close(&mut self) -> i32 {
        match self {
            FsFileMut::Mem(o) => mem_close_disk(&mut o.state, &mut o.spec.0, &o.temporary_file_name),
            FsFileMut::Spec(s) => s.close(),
        }
    }

    /// `FSFile::Delete()` by kind (a memory file: emptied and closed).
    pub fn delete(&mut self) -> i32 {
        match self {
            FsFileMut::Mem(o) => o.state_mut().delete(),
            FsFileMut::Spec(s) => s.basic_delete(),
        }
    }

    /// `FSFile::SetPosition(offset, origin, extend)` by kind (a memory file: within the written data).
    pub fn set_position(&mut self, offset: i32, origin: u32, extend: bool) -> i32 {
        match self {
            FsFileMut::Mem(o) => o.state_mut().set_position(offset as i64, origin),
            FsFileMut::Spec(s) => s.set_position(offset, origin, extend),
        }
    }

    /// `FSFile::Copy(destination, overwrite, keepTimes)` by kind.
    pub fn copy(&mut self, destination: &CStr, overwrite: bool, keep_times: bool) -> i32 {
        match self {
            FsFileMut::Mem(o) => mem_copy_disk(o.state_mut(), destination, overwrite),
            FsFileMut::Spec(s) => s.copy_to(destination, overwrite, keep_times),
        }
    }

    /// `FSFile::FOpen(mode)` by kind (a memory file: a temporary disk copy).
    pub fn fopen(&mut self, mode: &CStr) -> i32 {
        match self {
            FsFileMut::Mem(o) => mem_fopen_disk(&mut o.state, mode, &mut o.spec.0, &mut o.temporary_file_name),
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
#[path = "cppfile_tests.rs"]
pub(crate) mod tests;
