//! A field stream over a C++ `FSFile`: the Graphics Engine's loaders and savers in Rust decide the order, the
//! checks and the error handling, and each field still goes through the file's own typed `Read`/`Write` (so the
//! per-class end-of-file and short-read rules, and the position a failed load leaves, stay exactly the C++'s).
//! `GERustIO.h` fills the table from an `FSFile&`. Results are the engine's `long` codes, 0 for `kErrorOK`.

use std::ffi::c_void;

use ee_base::fs::{CppFile, FsFile, FsWrite};

/// `kErrorOK`.
pub(crate) const OK: i32 = 0;
/// `kErrorFailed` (`LowLevelEngineCore.h`).
#[cfg(test)]
pub(crate) const FAILED: i32 = 9;

/// The Rust side of a field stream: what the codecs are written against, so that they test over a byte buffer.
pub trait FieldIo {
    fn read_u8(&mut self, out: &mut u8) -> i32;
    fn read_u16(&mut self, out: &mut u16) -> i32;
    fn read_u32(&mut self, out: &mut u32) -> i32;
    fn read_f32(&mut self, out: &mut f32) -> i32;
    fn write_u8(&mut self, value: u8) -> i32;
    fn write_u16(&mut self, value: u16) -> i32;
    fn write_u32(&mut self, value: u32) -> i32;
    fn write_f32(&mut self, value: f32) -> i32;
    /// `Read(char*, length, read)`: the result and the count the file reports.
    fn read_bytes(&mut self, out: &mut [u8], read: &mut u32) -> i32;
    /// `Write(const char*, length, written)`.
    fn write_bytes(&mut self, data: &[u8], written: &mut u32) -> i32;
    fn get_position(&mut self, out: &mut i32) -> i32;
    fn set_position(&mut self, offset: i32) -> i32;

    /// `Read(long&)`: a 4-byte read through a 32-bit copy of the old value, stored back even when the read fails
    /// (`FSFile.h`).
    fn read_i32(&mut self, out: &mut i32) -> i32 {
        let mut v = *out as u32;
        let r = self.read_u32(&mut v);
        *out = v as i32;
        r
    }

    fn write_i32(&mut self, value: i32) -> i32 {
        self.write_u32(value as u32)
    }
}

/// A field stream over an `FSFile*` (`ee_base::fs::CppFile`). A plain `FSFile` has no position: both position calls
/// fail (`kErrorFailed`).
pub struct CppFileIo(pub CppFile);

impl CppFileIo {
    pub fn from_raw(file: *mut c_void) -> Self {
        Self(CppFile(file))
    }
}

impl FieldIo for CppFileIo {
    fn read_u8(&mut self, out: &mut u8) -> i32 {
        self.0.read_u8(out)
    }
    fn read_u16(&mut self, out: &mut u16) -> i32 {
        self.0.read_u16(out)
    }
    fn read_u32(&mut self, out: &mut u32) -> i32 {
        FsFile::read_u32(&mut self.0, out)
    }
    fn read_f32(&mut self, out: &mut f32) -> i32 {
        self.0.read_f32(out)
    }
    fn write_u8(&mut self, value: u8) -> i32 {
        self.0.write_u8(value)
    }
    fn write_u16(&mut self, value: u16) -> i32 {
        self.0.write_u16(value)
    }
    fn write_u32(&mut self, value: u32) -> i32 {
        FsWrite::write_u32(&mut self.0, value)
    }
    fn write_f32(&mut self, value: f32) -> i32 {
        self.0.write_f32(value)
    }
    #[allow(clippy::unnecessary_cast)]
    fn read_bytes(&mut self, out: &mut [u8], read: &mut u32) -> i32 {
        let (status, n) = self.0.read_text(out);
        *read = n as u32;
        status
    }
    #[allow(clippy::unnecessary_cast)]
    fn write_bytes(&mut self, data: &[u8], written: &mut u32) -> i32 {
        let (status, n) = self.0.write_text(data);
        *written = n as u32;
        status
    }
    fn get_position(&mut self, _out: &mut i32) -> i32 {
        9
    }
    fn set_position(&mut self, _offset: i32) -> i32 {
        9
    }
}

/// A little-endian byte buffer as a field stream, with `FSMemoryFile`'s rule: a read with fewer bytes left than it
/// wants reads nothing and fails with `END_OF_FILE`; a write goes at the position and fails when it would end past
/// `write_limit`.
#[cfg(test)]
pub struct BufferIo {
    pub bytes: Vec<u8>,
    pub position: usize,
    pub write_limit: usize,
}

#[cfg(test)]
/// `kErrorEndOfFile`.
pub(crate) const END_OF_FILE: i32 = 0x12;

#[cfg(test)]
impl BufferIo {
    pub fn reader(bytes: Vec<u8>) -> BufferIo {
        BufferIo { bytes, position: 0, write_limit: usize::MAX }
    }

    pub fn writer() -> BufferIo {
        BufferIo { bytes: Vec::new(), position: 0, write_limit: usize::MAX }
    }

    fn take<const N: usize>(&mut self) -> Option<[u8; N]> {
        let end = self.position + N;
        let slice = self.bytes.get(self.position..end)?;
        self.position = end;
        Some(slice.try_into().unwrap())
    }

    /// A write at the position (over what is there, then past the end), refused once it would end beyond
    /// `write_limit`.
    fn put(&mut self, data: &[u8]) -> i32 {
        let end = self.position + data.len();
        if end > self.write_limit {
            return FAILED;
        }
        if end > self.bytes.len() {
            self.bytes.resize(end, 0);
        }
        self.bytes[self.position..end].copy_from_slice(data);
        self.position = end;
        OK
    }
}

#[cfg(test)]
impl FieldIo for BufferIo {
    fn read_u8(&mut self, out: &mut u8) -> i32 {
        self.take::<1>().map_or(END_OF_FILE, |b| {
            *out = b[0];
            OK
        })
    }
    fn read_u16(&mut self, out: &mut u16) -> i32 {
        self.take::<2>().map_or(END_OF_FILE, |b| {
            *out = u16::from_le_bytes(b);
            OK
        })
    }
    fn read_u32(&mut self, out: &mut u32) -> i32 {
        self.take::<4>().map_or(END_OF_FILE, |b| {
            *out = u32::from_le_bytes(b);
            OK
        })
    }
    fn read_f32(&mut self, out: &mut f32) -> i32 {
        self.take::<4>().map_or(END_OF_FILE, |b| {
            *out = f32::from_le_bytes(b);
            OK
        })
    }
    fn write_u8(&mut self, value: u8) -> i32 {
        self.put(&[value])
    }
    fn write_u16(&mut self, value: u16) -> i32 {
        self.put(&value.to_le_bytes())
    }
    fn write_u32(&mut self, value: u32) -> i32 {
        self.put(&value.to_le_bytes())
    }
    fn write_f32(&mut self, value: f32) -> i32 {
        self.put(&value.to_le_bytes())
    }
    fn read_bytes(&mut self, out: &mut [u8], read: &mut u32) -> i32 {
        // FSMemoryFile: a read past the end reads nothing and reports 0
        let end = self.position + out.len();
        match self.bytes.get(self.position..end) {
            Some(slice) => {
                out.copy_from_slice(slice);
                self.position = end;
                *read = out.len() as u32;
                OK
            }
            None => {
                *read = 0;
                END_OF_FILE
            }
        }
    }
    fn write_bytes(&mut self, data: &[u8], written: &mut u32) -> i32 {
        let r = self.put(data);
        *written = if r == OK { data.len() as u32 } else { 0 };
        r
    }
    fn get_position(&mut self, out: &mut i32) -> i32 {
        *out = self.position as i32;
        OK
    }
    fn set_position(&mut self, offset: i32) -> i32 {
        if offset < 0 || offset as usize > self.bytes.len() {
            return FAILED;
        }
        self.position = offset as usize;
        OK
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn buffer_reads_little_endian_and_stops_at_the_end() {
        let mut io = BufferIo::reader(vec![1, 2, 0, 0, 0xff, 0xff, 0xff, 0xff, 7]);
        let mut v = 0u32;
        assert_eq!(io.read_u32(&mut v), OK);
        assert_eq!(v, 0x201);
        let mut s = 0i32;
        assert_eq!(io.read_i32(&mut s), OK);
        assert_eq!(s, -1);
        let mut w = 0u16;
        // one byte left: nothing read, the position stays
        assert_eq!(io.read_u16(&mut w), END_OF_FILE);
        let mut b = 0u8;
        assert_eq!(io.read_u8(&mut b), OK);
        assert_eq!(b, 7);
    }

    #[test]
    fn a_failed_signed_read_leaves_the_value() {
        let mut io = BufferIo::reader(vec![1]);
        let mut s = 5i32;
        assert_eq!(io.read_i32(&mut s), END_OF_FILE);
        assert_eq!(s, 5);
    }

    #[test]
    fn buffer_writes_until_the_limit() {
        let mut io = BufferIo { write_limit: 5, ..BufferIo::writer() };
        assert_eq!(io.write_f32(1.0), OK);
        assert_eq!(io.write_u16(3), FAILED);
        assert_eq!(io.write_u8(9), OK);
        assert_eq!(io.bytes, vec![0, 0, 0x80, 0x3f, 9]);
    }
}
