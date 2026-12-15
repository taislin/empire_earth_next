//! The computer player's stream. Each read
//! passes the old value through even when the stream reports a short read.

use crate::units::save_prim::SaveIo;

pub const OK: i32 = 0;
pub const FAILED: i32 = 9;
pub struct SaveFile<'a> {
    stream: &'a mut dyn SaveIo,
}
impl<'a> SaveFile<'a> {
    pub fn new(stream: &'a mut dyn SaveIo) -> Self {
        Self { stream }
    }
    pub fn read_ulong(&mut self, mut old: u32) -> (i32, u32) {
        (self.stream.read_ulong(&mut old), old)
    }
    pub fn write_ulong(&mut self, v: u32) -> i32 {
        self.stream.write_ulong(v)
    }
    pub fn read_long(&mut self, mut old: i32) -> (i32, i32) {
        (self.stream.read_long(&mut old), old)
    }
    pub fn write_long(&mut self, v: i32) -> i32 {
        self.stream.write_long(v)
    }
    pub fn read_float(&mut self, mut old: f32) -> (i32, f32) {
        (self.stream.read_float(&mut old), old)
    }
    pub fn write_float(&mut self, v: f32) -> i32 {
        self.stream.write_float(v)
    }
    pub fn read_bool(&mut self, mut old: bool) -> (i32, bool) {
        (self.stream.read_bool(&mut old), old)
    }
    pub fn write_bool(&mut self, v: bool) -> i32 {
        self.stream.write_bool(v)
    }
    pub fn read_ushort(&mut self, mut old: u16) -> (i32, u16) {
        (self.stream.read_ushort(&mut old), old)
    }
    pub fn write_ushort(&mut self, v: u16) -> i32 {
        self.stream.write_ushort(v)
    }
}
/// A file of bytes for the tests: the primitives' widths (4-byte words, 1-byte bools, 2-byte shorts), little-endian,
/// `kErrorBeyondEnd` (0xa) past the end.
#[cfg(test)]
pub mod test_file {
    use super::*;

    #[derive(Default)]
    pub struct Bytes {
        pub data: Vec<u8>,
        pub at: usize,
    }

    impl Bytes {
        pub fn take(&mut self, n: usize) -> Option<&[u8]> {
            if self.at + n > self.data.len() {
                self.at = self.data.len();
                return None;
            }
            let s = &self.data[self.at..self.at + n];
            self.at += n;
            Some(s)
        }
        pub fn u32(&mut self, v: u32) -> &mut Self {
            self.data.extend_from_slice(&v.to_le_bytes());
            self
        }
        pub fn f32(&mut self, v: f32) -> &mut Self {
            self.data.extend_from_slice(&v.to_le_bytes());
            self
        }
        pub fn b(&mut self, v: bool) -> &mut Self {
            self.data.push(u8::from(v));
            self
        }
        pub fn u16(&mut self, v: u16) -> &mut Self {
            self.data.extend_from_slice(&v.to_le_bytes());
            self
        }
    }

    impl SaveIo for Bytes {
        fn transfer(&mut self, field: crate::units::save_prim::Primitive<'_>) -> i32 {
            use crate::units::save_prim::Primitive::*;
            match field {
                ReadU32(v) => {
                    let Some(bytes) = self.take(4) else { return 0xa };
                    *v = u32::from_le_bytes(bytes.try_into().unwrap());
                }
                WriteU32(v) => self.data.extend_from_slice(&v.to_le_bytes()),
                ReadI32(v) => {
                    let Some(bytes) = self.take(4) else { return 0xa };
                    *v = i32::from_le_bytes(bytes.try_into().unwrap());
                }
                WriteI32(v) => self.data.extend_from_slice(&v.to_le_bytes()),
                ReadF32(v) => {
                    let Some(bytes) = self.take(4) else { return 0xa };
                    *v = f32::from_le_bytes(bytes.try_into().unwrap());
                }
                WriteF32(v) => self.data.extend_from_slice(&v.to_le_bytes()),
                ReadU16(v) => {
                    let Some(bytes) = self.take(2) else { return 0xa };
                    *v = u16::from_le_bytes(bytes.try_into().unwrap());
                }
                WriteU16(v) => self.data.extend_from_slice(&v.to_le_bytes()),
                ReadBool(v) => {
                    let Some(bytes) = self.take(1) else { return 0xa };
                    *v = bytes[0] != 0;
                }
                WriteBool(v) => self.data.push(u8::from(v)),
            }
            OK
        }
    }
    pub fn file(b: &mut Bytes) -> SaveFile<'_> {
        SaveFile::new(b)
    }
}
