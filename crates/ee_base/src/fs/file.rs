//! The `FSFile` seam: `FSMemoryFile`, `FSChunk`, and `FSArchive` read and write files through these traits
//! ([`crate::fs::CppFile`] at runtime, or a test double in unit tests).

#![deny(unsafe_op_in_unsafe_fn)]

/// What `FSMemoryFile`/`FSChunk`/`FSArchive` do with a file. The values are little-endian dwords and raw bytes; a
/// `read_*` that fails leaves the output as `FSFile` left it (a short read may have overwritten part of the value).
pub trait FsFile {
    /// Reads 4 bytes. `FSFile::Read(uint32_t&)` semantics.
    fn read_u32(&mut self, value: &mut u32) -> i32;
    /// Reads up to `out.len()` bytes; returns the status and how many were read.
    fn read_bytes(&mut self, out: &mut [u8]) -> (i32, u32);
    /// Reads up to `out.len()` bytes as text (`Read(char*, ...)`; the byte read unless the file tells them apart).
    fn read_text(&mut self, out: &mut [u8]) -> (i32, u32) {
        self.read_bytes(out)
    }
}

/// The writing half of `FsFile`.
pub trait FsWrite {
    fn write_u32(&mut self, value: u32) -> i32;
    /// Returns the status and how many were written.
    fn write_bytes(&mut self, data: &[u8]) -> (i32, u32);
    /// Writes the bytes as text (`Write(const char*, ...)`; the byte write unless the file tells them apart).
    fn write_text(&mut self, data: &[u8]) -> (i32, u32) {
        self.write_bytes(data)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;
    use crate::fs::status;

    /// A file over a byte vector with scripted failures, for the error paths.
    #[derive(Default)]
    pub(crate) struct ScriptFile {
        pub(crate) data: Vec<u8>,
        pub(crate) pos: usize,
        pub(crate) fail_at_op: Option<usize>,
        pub(crate) ops: usize,
        pub(crate) short_reads: bool,
    }
    impl ScriptFile {
        pub(crate) fn with(data: Vec<u8>) -> Self {
            ScriptFile { data, ..Default::default() }
        }
        pub(crate) fn failing_at(op: usize) -> Self {
            ScriptFile { fail_at_op: Some(op), ..Default::default() }
        }
        fn fail(&mut self) -> bool {
            let n = self.ops;
            self.ops += 1;
            Some(n) == self.fail_at_op
        }
    }
    impl FsFile for ScriptFile {
        fn read_u32(&mut self, value: &mut u32) -> i32 {
            if self.fail() {
                return status::FAILED;
            }
            if self.pos + 4 > self.data.len() {
                return status::END_OF_FILE;
            }
            *value = u32::from_le_bytes(self.data[self.pos..self.pos + 4].try_into().unwrap());
            self.pos += 4;
            status::OK
        }
        fn read_bytes(&mut self, out: &mut [u8]) -> (i32, u32) {
            if self.fail() {
                return (status::FAILED, 0);
            }
            let n = (self.data.len() - self.pos).min(out.len());
            if n < out.len() && !self.short_reads {
                return (status::END_OF_FILE, 0);
            }
            out[..n].copy_from_slice(&self.data[self.pos..self.pos + n]);
            self.pos += n;
            (status::OK, n as u32)
        }
    }
    impl FsWrite for ScriptFile {
        fn write_u32(&mut self, value: u32) -> i32 {
            if self.fail() {
                return status::FAILED;
            }
            self.data.extend_from_slice(&value.to_le_bytes());
            status::OK
        }
        fn write_bytes(&mut self, data: &[u8]) -> (i32, u32) {
            if self.fail() {
                return (status::FAILED, 0);
            }
            self.data.extend_from_slice(data);
            (status::OK, data.len() as u32)
        }
    }

    #[test]
    fn script_file_reads_writes_and_fails() {
        let mut f = ScriptFile::default();
        assert_eq!(f.write_u32(5), status::OK);
        assert_eq!(f.write_bytes(b"ab"), (status::OK, 2));
        f.pos = 0;
        let mut v = 0;
        assert_eq!(f.read_u32(&mut v), status::OK);
        assert_eq!(v, 5);
        let mut buf = [0u8; 2];
        assert_eq!(f.read_bytes(&mut buf), (status::OK, 2));
        assert_eq!(&buf, b"ab");
        assert_eq!(f.read_u32(&mut v), status::END_OF_FILE);
        let mut f = ScriptFile::failing_at(0);
        assert_eq!(f.write_u32(5), status::FAILED);
    }
}
