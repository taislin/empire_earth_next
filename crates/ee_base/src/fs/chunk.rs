//! `FSChunk`: one persistent in a file: a header of four dwords (major, minor, tag, size) and an `FSMemoryFile`
//! payload. The saved game's format contract; `FSChunk.cpp` keeps the persistent's virtual `Load`/`Save` around it.

use crate::fs::file::{FsFile, FsWrite};
use crate::fs::memfile::EeFsMemFile;
use crate::fs::status;

const SAVE_COMPRESS_LEVEL: u32 = 0x1000;
const MAX_CHUNK_SIZE: u32 = 0x8000_0000;

/// `FSChunk`'s state. `data` is the payload; dropped with the chunk.
pub struct EeFsChunk {
    pub data: Option<Box<EeFsMemFile>>,
    pub tag: i32,
    pub chunk_size: u32,
    pub major: u32,
    pub minor: u32,
    pub data_loaded: bool,
    pub header_loaded: bool,
    pub decompressed: bool,
}

impl EeFsChunk {
    /// `FSChunk()`: empty, no header or data loaded.
    pub fn new() -> Self {
        EeFsChunk {
            data: None,
            tag: 0,
            chunk_size: 0,
            major: 0,
            minor: 0,
            data_loaded: false,
            header_loaded: false,
            decompressed: false,
        }
    }

    fn data(&mut self) -> Option<&mut EeFsMemFile> {
        self.data.as_deref_mut()
    }

    /// Shared reference to the chunk's payload, if loaded or allocated.
    pub fn payload(&self) -> Option<&EeFsMemFile> {
        self.data.as_deref()
    }

    /// Mutable reference to the chunk's payload, if loaded or allocated.
    pub fn payload_mut(&mut self) -> Option<&mut EeFsMemFile> {
        self.data()
    }

    /// `GetChunkSize`.
    pub fn size(&self) -> Option<u32> {
        self.header_loaded.then_some(self.chunk_size)
    }

    /// `LoadChunkHeader`: major, minor, tag, size; a size of 2 GB or more fails.
    pub fn load_header(&mut self, file: &mut dyn FsFile) -> i32 {
        let mut result = file.read_u32(&mut self.major);
        if result != status::OK {
            return result;
        }
        result = file.read_u32(&mut self.minor);
        if result != status::OK {
            return result;
        }
        let mut tag = self.tag as u32;
        result = file.read_u32(&mut tag);
        self.tag = tag as i32;
        if result != status::OK {
            return result;
        }
        result = file.read_u32(&mut self.chunk_size);
        self.header_loaded = true;
        if result == status::OK && self.chunk_size >= MAX_CHUNK_SIZE {
            result = status::FAILED;
        }
        result
    }

    /// `LoadChunkFromFile`: reads the header if needed, then the payload, decompressed.
    pub fn load_from_file(&mut self, file: &mut dyn FsFile) -> i32 {
        let mut result = status::OK;
        if !self.header_loaded {
            result = self.load_header(file);
        }
        if result == status::OK && self.chunk_size >= MAX_CHUNK_SIZE {
            return status::FAILED;
        }
        if result != status::OK || self.data.is_some() {
            return result;
        }
        self.data = Some(Box::new(EeFsMemFile::new(self.chunk_size as usize, false, 0)));
        let chunk_size = self.chunk_size as usize;
        let data = self.data().expect("just allocated");
        result = data.load(file, chunk_size);
        if result != status::OK {
            return result;
        }
        let (result, length) = data.decompress();
        if result != status::OK {
            return result;
        }
        self.decompressed = true;
        self.data_loaded = true;
        self.chunk_size = length;
        result
    }

    /// `SaveChunkToFile`: the header and the payload's first `chunk_size` bytes. A chunk without data writes the
    /// header and fails with `NOT_OPEN` (the C++ crashed on the null `mData`).
    pub fn save_to_file(&mut self, file: &mut dyn FsWrite) -> i32 {
        let mut result = file.write_u32(self.major);
        if result != status::OK {
            return result;
        }
        result = file.write_u32(self.minor);
        if result != status::OK {
            return result;
        }
        result = file.write_u32(self.tag as u32);
        if result == status::OK {
            result = file.write_u32(self.chunk_size);
        }
        if result != status::OK {
            return result;
        }
        let chunk_size = self.chunk_size as usize;
        match self.data() {
            Some(data) => data.save(file, chunk_size),
            None => status::NOT_OPEN,
        }
    }

    /// `SavePersistentToChunk`, part one: a fresh payload for the persistent's `Save`; `None` when one exists
    /// already (the C++ returned `kErrorOK` without saving).
    pub fn begin_save_mut(&mut self) -> Option<&mut EeFsMemFile> {
        if self.data.is_some() {
            return None;
        }
        self.data = Some(Box::new(EeFsMemFile::new(1000, true, 1)));
        self.data()
    }

    /// `SavePersistentToChunk`, part two, after a successful `Save`: compresses the payload (its result is
    /// not checked, as in C++) and fills in the header.
    pub fn finish_save(&mut self, major: u32, minor: u32, tag: i32) {
        let data = self.data().expect("begin_save");
        let (_, length) = data.compress(SAVE_COMPRESS_LEVEL);
        self.major = major;
        self.minor = minor;
        self.tag = tag;
        self.chunk_size = length;
    }

    /// `SkipChunk`: reads the header if needed and reads past the payload; `data_loaded` even if the read fails.
    pub fn skip(&mut self, file: &mut dyn FsFile) -> i32 {
        let mut result = status::OK;
        if !self.header_loaded {
            result = self.load_header(file);
        }
        if result == status::OK && self.chunk_size >= MAX_CHUNK_SIZE {
            return status::FAILED;
        }
        if result == status::OK && !self.data_loaded {
            let mut left = self.chunk_size as usize;
            let mut buffer = vec![0; left.min(64 * 1024)];
            loop {
                let size = left.min(buffer.len());
                let (status_code, read) = file.read_bytes(&mut buffer[..size]);
                if status_code != status::OK || read as usize != size {
                    result = if status_code == status::OK { status::END_OF_FILE } else { status_code };
                    break;
                }
                left -= size;
                if left == 0 {
                    break;
                }
            }
            self.data_loaded = true;
        }
        result
    }
}

impl Default for EeFsChunk {
    fn default() -> Self {
        Self::new()
    }
}

#[cfg(test)]
#[path = "chunk_tests.rs"]
mod tests;
