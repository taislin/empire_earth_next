//! WON's `FileReader` and `FileWriter` (WONCommon/FileReader.cpp, FileWriter.cpp): binary reads from a file or a
//! memory buffer and binary writes to a file, over the C runtime's stdio as the original (a `FILE*` from
//! `PlatFOpen`, so a text-mode open turns CR LF into LF on every system, and `ftell` / `fseek` are the CRT's).
//!
//! The file is a [`CFile`] (cfile.rs) and a memory read is over owned bytes; every function returns a status the C++ turns into its exception (`FileReaderException` /
//! `FileWriterException` with [`status_text`]'s message). The string reads and writes stay the C++ glue's loops over
//! these primitives (a failed read leaves the partly read string, as before).

use std::ffi::{c_char, c_int, CStr};

/// No error.
pub const WON_FILE_OK: i32 = 0;
/// "NULL File.": a read with nothing open, or a write with no file.
pub const WON_FILE_NULL: i32 = 1;
/// "Attempt to read past end of mem buffer."
pub const WON_FILE_PAST_END_MEM: i32 = 2;
/// "Attempt to read past end of file."
pub const WON_FILE_PAST_END_FILE: i32 = 3;
/// "Attempt to setpos past end of mem buffer."
pub const WON_FILE_SETPOS_MEM: i32 = 4;
/// "Attempt to setpos past end of file."
pub const WON_FILE_SETPOS_FILE: i32 = 5;
/// "fwrite failed (disk full)"
pub const WON_FILE_WRITE_FAILED: i32 = 6;

/// The exception text of a status (the original's literals), as a C string.
pub fn status_text(status: i32) -> &'static CStr {
    match status {
        WON_FILE_NULL => c"NULL File.",
        WON_FILE_PAST_END_MEM => c"Attempt to read past end of mem buffer.",
        WON_FILE_PAST_END_FILE => c"Attempt to read past end of file.",
        WON_FILE_SETPOS_MEM => c"Attempt to setpos past end of mem buffer.",
        WON_FILE_SETPOS_FILE => c"Attempt to setpos past end of file.",
        WON_FILE_WRITE_FAILED => c"fwrite failed (disk full)",
        _ => c"",
    }
}

use crate::cfile::{CFile, SEEK_CUR, SEEK_END, SEEK_SET};

/// `FileReader`'s state: the file, or the memory buffer (a copy of the bytes a memory open was given, or the file's
/// bytes read into memory), its length and position. `memory_mode` is the original's flag: set by a memory open and
/// by `length()` once it measured the file.
#[derive(Default)]
pub struct EeWonFileReader {
    file: Option<CFile>,
    buffer: Option<Vec<u8>>,
    pub length: u32,
    pub position: u32,
    pub memory_mode: bool,
}

/// `FileWriter`'s state.
#[derive(Default)]
pub struct EeWonFileWriter {
    file: Option<CFile>,
}

impl EeWonFileReader {
    pub const fn new() -> Self {
        EeWonFileReader { file: None, buffer: None, length: 0, position: 0, memory_mode: false }
    }

    pub fn is_open(&self) -> bool {
        self.file.is_some() || self.buffer.is_some()
    }

    fn open_mode(&mut self, path: &CStr, mode: &CStr) -> bool {
        self.close();
        if path.is_empty() {
            return false;
        }
        self.file = CFile::open(path, mode);
        self.memory_mode = false;
        self.file.is_some()
    }

    /// Opens a file for binary reading; false for an empty path or a failed open.
    pub fn open_path(&mut self, path: &CStr) -> bool {
        self.open_mode(path, c"rb")
    }

    /// Opens a file for text reading.
    pub fn open_text_path(&mut self, path: &CStr) -> bool {
        self.open_mode(path, c"r")
    }

    /// [`EeWonFileReader::open_path`] of a C string pointer.
    ///
    /// # Safety
    /// `path` is a C string.
    pub unsafe fn open(&mut self, path: *const c_char) -> bool {
        // SAFETY: the caller's C string
        self.open_path(unsafe { CStr::from_ptr(path) })
    }

    /// Reads from a memory buffer (the bytes copied: the original read the caller's buffer in place, which had to
    /// outlive the reading).
    pub fn open_memory(&mut self, data: &[u8]) {
        self.close();
        self.buffer = Some(data.to_vec());
        self.length = data.len() as u32;
        self.memory_mode = true;
    }

    /// Releases the buffer and closes the file.
    pub fn close(&mut self) {
        if self.buffer.take().is_some() {
            self.length = 0;
            self.position = 0;
        }
        self.file = None;
        self.memory_mode = false;
    }

    pub fn pos(&self) -> u32 {
        if self.buffer.is_some() {
            self.position
        } else if let Some(f) = &self.file {
            f.tell() as u32
        } else {
            0
        }
    }

    /// The data's length; a file is measured once (seeking to its end), which sets `memory_mode`.
    pub fn length(&mut self) -> (u32, i32) {
        if self.memory_mode {
            return (self.length, WON_FILE_OK);
        }
        let old = self.pos();
        let Some(f) = &mut self.file else {
            return (self.length, WON_FILE_OK);
        };
        f.seek(0, SEEK_END);
        self.length = self.pos();
        self.memory_mode = true;
        let status = self.set_pos(old);
        (self.length, status)
    }

    pub fn set_pos(&mut self, pos: u32) -> i32 {
        if self.buffer.is_some() {
            if pos >= self.length {
                return WON_FILE_SETPOS_MEM;
            }
            self.position = pos;
        } else if let Some(f) = &mut self.file {
            if f.seek(pos as i32, SEEK_SET) != 0 {
                return WON_FILE_SETPOS_FILE;
            }
        }
        WON_FILE_OK
    }

    /// Reads up to `out.len()` bytes; the count read.
    pub fn read_some(&mut self, out: &mut [u8]) -> (c_int, i32) {
        let max = c_int::try_from(out.len()).unwrap_or(c_int::MAX);
        if let Some(b) = &self.buffer {
            let count = (self.length.wrapping_sub(self.position) as c_int).min(max);
            if count > 0 {
                let at = self.position as usize;
                out[..count as usize].copy_from_slice(&b[at..at + count as usize]);
            }
            self.position = self.position.wrapping_add(count as u32);
            return (count, WON_FILE_OK);
        }
        match &mut self.file {
            Some(f) => (f.read(&mut out[..max as usize]) as c_int, WON_FILE_OK),
            None => (0, WON_FILE_NULL),
        }
    }

    /// [`EeWonFileReader::read_some`] of up to `max` bytes at a pointer.
    ///
    /// # Safety
    /// `out` holds `max` bytes.
    pub unsafe fn read_max(&mut self, out: *mut u8, max: c_int) -> (c_int, i32) {
        let n = max.max(0) as usize;
        if n == 0 {
            return self.read_some(&mut []);
        }
        // SAFETY: the caller's `max` bytes
        self.read_some(unsafe { std::slice::from_raw_parts_mut(out, n) })
    }

    /// Reads exactly `out.len()` bytes.
    pub fn read_bytes(&mut self, out: &mut [u8]) -> i32 {
        let length = out.len() as u32;
        if let Some(b) = &self.buffer {
            if self.position.wrapping_add(length) > self.length {
                return WON_FILE_PAST_END_MEM;
            }
            let at = self.position as usize;
            out.copy_from_slice(&b[at..at + out.len()]);
            self.position += length;
            WON_FILE_OK
        } else if let Some(f) = &mut self.file {
            if f.read(out) != out.len() {
                WON_FILE_PAST_END_FILE
            } else {
                WON_FILE_OK
            }
        } else {
            WON_FILE_NULL
        }
    }

    /// One byte, -1 at the end of the data or with nothing open.
    pub fn try_read_byte(&mut self) -> c_int {
        if let Some(b) = &self.buffer {
            if self.position < self.length {
                let v = b[self.position as usize];
                self.position += 1;
                return v as c_int;
            }
        } else if let Some(f) = &mut self.file {
            return f.getc();
        }
        -1
    }

    pub fn skip(&mut self, length: u32) -> i32 {
        if self.buffer.is_some() {
            if self.position.wrapping_add(length) > self.length {
                return WON_FILE_PAST_END_MEM;
            }
            self.position += length;
            WON_FILE_OK
        } else if let Some(f) = &mut self.file {
            if f.seek(length as i32, SEEK_CUR) != 0 {
                WON_FILE_PAST_END_FILE
            } else {
                WON_FILE_OK
            }
        } else {
            WON_FILE_NULL
        }
    }

    /// Loads the open file into an owned buffer and returns to the read position (which fails, as before, when the
    /// position was at or past the end: the buffer is open then, at 0).
    pub fn read_into_memory(&mut self) -> i32 {
        if self.buffer.is_some() || self.file.is_none() {
            return WON_FILE_OK;
        }
        let (size, status) = self.length();
        if status != WON_FILE_OK {
            return status;
        }
        if size == 0 {
            return WON_FILE_OK;
        }
        let old = self.pos();
        let status = self.set_pos(0);
        if status != WON_FILE_OK {
            return status;
        }
        let mut data = vec![0u8; size as usize];
        let (count, _) = self.read_some(&mut data);
        data.truncate(count.max(0) as usize);
        self.open_memory(&data);
        self.set_pos(old)
    }

    pub fn read_u8(&mut self) -> (u8, i32) {
        let mut b = [0u8; 1];
        let status = self.read_bytes(&mut b);
        (b[0], status)
    }

    pub fn read_u16(&mut self) -> (u16, i32) {
        let mut b = [0u8; 2];
        let status = self.read_bytes(&mut b);
        (u16::from_ne_bytes(b), status)
    }

    pub fn read_i32(&mut self) -> (i32, i32) {
        let mut b = [0u8; 4];
        let status = self.read_bytes(&mut b);
        (i32::from_ne_bytes(b), status)
    }

    /// A length field of 1, 2 or 4 bytes; 0 (nothing read) for any other size.
    pub fn read_length(&mut self, field_size: c_int) -> (c_int, i32) {
        match field_size {
            1 => {
                let (v, s) = self.read_u8();
                (v as c_int, s)
            }
            2 => {
                let (v, s) = self.read_u16();
                (v as c_int, s)
            }
            4 => self.read_i32(),
            _ => (0, WON_FILE_OK),
        }
    }

    pub fn rewind(&mut self) {
        if self.buffer.is_some() {
            self.position = 0;
        } else if let Some(f) = &mut self.file {
            f.rewind();
        }
    }

    pub fn end_of_file(&self) -> bool {
        if self.buffer.is_some() {
            self.position >= self.length
        } else if let Some(f) = &self.file {
            f.eof()
        } else {
            true
        }
    }
}

impl EeWonFileWriter {
    pub const fn new() -> Self {
        EeWonFileWriter { file: None }
    }

    /// Opens a file for binary writing; false for an empty path or a failed open. (The C++ retried once after
    /// clearing the file's read-only flag when asked.)
    pub fn open_path(&mut self, path: &CStr) -> bool {
        self.close();
        if path.is_empty() {
            return false;
        }
        self.file = CFile::open(path, c"wb");
        self.file.is_some()
    }

    /// [`EeWonFileWriter::open_path`] of a C string pointer.
    ///
    /// # Safety
    /// `path` is a C string.
    pub unsafe fn open(&mut self, path: *const c_char) -> bool {
        // SAFETY: the caller's C string
        self.open_path(unsafe { CStr::from_ptr(path) })
    }

    pub fn close(&mut self) {
        self.file = None;
    }

    pub fn pos(&self) -> u32 {
        self.file.as_ref().map_or(0, |f| f.tell() as u32)
    }

    pub fn set_pos(&mut self, pos: u32) -> i32 {
        if let Some(f) = &mut self.file {
            if f.seek(pos as i32, SEEK_SET) != 0 {
                return WON_FILE_SETPOS_FILE;
            }
        }
        WON_FILE_OK
    }

    pub fn write(&mut self, data: &[u8]) -> i32 {
        let Some(f) = &mut self.file else {
            return WON_FILE_NULL;
        };
        if f.write(data) != data.len() {
            return WON_FILE_WRITE_FAILED;
        }
        WON_FILE_OK
    }

    /// A length as a 1, 2 or 4 byte field (native order, as the original's raw writes); nothing for any other size.
    pub fn write_length(&mut self, length: u32, field_size: u8) -> i32 {
        match field_size {
            1 => self.write(&[length as u8]),
            2 => self.write(&(length as u16).to_ne_bytes()),
            4 => self.write(&(length as i32).to_ne_bytes()),
            _ => WON_FILE_OK,
        }
    }
}

// ---- the C ABI (WONCommon/FileReader.cpp, FileWriter.cpp)

/// The exception text of a status.
pub fn ee_won_file_status_text(status: i32) -> *const c_char {
    status_text(status).as_ptr()
}

#[cfg(test)]
#[path = "file_golden.rs"]
mod file_golden;
