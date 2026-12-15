//! Save sections use fixed-width fields and byte runs from the open FSFile.
//! Reads update seeded values directly, including partial reads.

/// A single field of the original stream. Reads borrow their destination so a
/// short read or failure preserves exactly the bytes left untouched by the file.
#[derive(Debug)]
pub enum Primitive<'a> {
    ReadU32(&'a mut u32),
    ReadI32(&'a mut i32),
    ReadF32(&'a mut f32),
    ReadBool(&'a mut bool),
    ReadU16(&'a mut u16),
    WriteU32(u32),
    WriteI32(i32),
    WriteF32(f32),
    WriteBool(bool),
    WriteU16(u16),
}
/// Save sections interleave these fields with their own domain-specific work.
pub trait SaveIo {
    fn transfer(&mut self, field: Primitive<'_>) -> i32;
    fn read_ulong(&mut self, v: &mut u32) -> i32 {
        self.transfer(Primitive::ReadU32(v))
    }
    fn read_long(&mut self, v: &mut i32) -> i32 {
        self.transfer(Primitive::ReadI32(v))
    }
    fn read_float(&mut self, v: &mut f32) -> i32 {
        self.transfer(Primitive::ReadF32(v))
    }
    fn read_bool(&mut self, v: &mut bool) -> i32 {
        self.transfer(Primitive::ReadBool(v))
    }
    fn read_ushort(&mut self, v: &mut u16) -> i32 {
        self.transfer(Primitive::ReadU16(v))
    }
    fn write_ulong(&mut self, v: u32) -> i32 {
        self.transfer(Primitive::WriteU32(v))
    }
    fn write_long(&mut self, v: i32) -> i32 {
        self.transfer(Primitive::WriteI32(v))
    }
    fn write_float(&mut self, v: f32) -> i32 {
        self.transfer(Primitive::WriteF32(v))
    }
    fn write_bool(&mut self, v: bool) -> i32 {
        self.transfer(Primitive::WriteBool(v))
    }
    fn write_ushort(&mut self, v: u16) -> i32 {
        self.transfer(Primitive::WriteU16(v))
    }
}
impl SaveIo for crate::units::player_save::SaveCtx {
    fn transfer(&mut self, field: Primitive<'_>) -> i32 {
        use ee_base::fs::{CppFile, FsFile, FsWrite};
        let mut f = CppFile(self.as_ptr());
        match field {
            Primitive::ReadU32(v) => f.read_u32(v),
            Primitive::ReadI32(v) => f.read_i32(v),
            Primitive::ReadF32(v) => f.read_f32(v),
            Primitive::ReadBool(v) => f.read_bool(v),
            Primitive::ReadU16(v) => f.read_u16(v),
            Primitive::WriteU32(v) => f.write_u32(v),
            Primitive::WriteI32(v) => f.write_i32(v),
            Primitive::WriteF32(v) => f.write_f32(v),
            Primitive::WriteBool(v) => f.write_bool(v),
            Primitive::WriteU16(v) => f.write_u16(v),
        }
    }
}

/// Byte runs used by improvement levels and town areas.
pub trait FilePrims {
    fn read_bytes(&mut self, data: &mut [u8], read: &mut u32) -> i32;
    fn write_bytes(&mut self, data: &[u8], written: &mut u32) -> i32;
}
impl FilePrims for crate::units::player_save::SaveCtx {
    fn read_bytes(&mut self, data: &mut [u8], read: &mut u32) -> i32 {
        use ee_base::fs::CppFile;
        let (r, n) = CppFile(self.as_ptr()).read_text(data);
        *read = n;
        r
    }
    fn write_bytes(&mut self, data: &[u8], written: &mut u32) -> i32 {
        use ee_base::fs::CppFile;
        let (r, n) = CppFile(self.as_ptr()).write_text(data);
        *written = n;
        r
    }
}
/// Reads 16 improvement levels as 0x40 raw native-endian bytes (`FSFile::Read(char*, 0x40, read)`).
pub fn read_levels<F: FilePrims + ?Sized>(f: &mut F, levels: &mut [i32; 16]) -> i32 {
    let mut buf = [0u8; 0x40];
    for (chunk, &v) in buf.as_chunks_mut::<4>().0.iter_mut().zip(levels.iter()) {
        *chunk = v.to_ne_bytes();
    }
    let mut read: u32 = 0;
    let r = f.read_bytes(&mut buf, &mut read);
    for (dst, &chunk) in levels.iter_mut().zip(buf.as_chunks::<4>().0.iter()) {
        *dst = i32::from_ne_bytes(chunk);
    }
    r
}

/// Writes 16 improvement levels as 0x40 raw native-endian bytes (`FSFile::Write(const char*, 0x40, written)`).
pub fn write_levels<F: FilePrims + ?Sized>(f: &mut F, levels: &[i32; 16]) -> i32 {
    let mut buf = [0u8; 0x40];
    for (chunk, &v) in buf.as_chunks_mut::<4>().0.iter_mut().zip(levels.iter()) {
        *chunk = v.to_ne_bytes();
    }
    let mut written: u32 = 0;
    f.write_bytes(&buf, &mut written)
}
#[cfg(test)]
#[path = "save_prim_tests.rs"]
mod tests;

/// Word-oriented fixtures retain signed values and exact float bits, with a short-read result of 5.
#[cfg(test)]
#[derive(Default)]
pub(crate) struct WordFile {
    pub words: Vec<i64>,
    pub at: usize,
}
#[cfg(test)]
impl SaveIo for WordFile {
    fn transfer(&mut self, field: Primitive<'_>) -> i32 {
        use Primitive::*;
        match field {
            WriteU32(v) => self.words.push(v.into()),
            WriteI32(v) => self.words.push(v.into()),
            WriteBool(v) => self.words.push(v.into()),
            WriteF32(v) => self.words.push(v.to_bits().into()),
            WriteU16(v) => self.words.push(v.into()),
            _ => {
                let Some(&word) = self.words.get(self.at) else { return 5 };
                self.at += 1;
                match field {
                    ReadU32(v) => *v = word as u32,
                    ReadI32(v) => *v = word as i32,
                    ReadF32(v) => *v = f32::from_bits(word as u32),
                    ReadBool(v) => *v = word as u8 != 0,
                    ReadU16(v) => *v = word as u16,
                    _ => unreachable!(),
                }
            }
        }
        0
    }
}
