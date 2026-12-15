//! Archive members and persistent chunk I/O.

use std::ffi::c_void;

use crate::fs::archive_obj::EeFsArchiveObj;
use crate::fs::chunk::EeFsChunk;
use crate::fs::memfile::EeFsMemFile;
use crate::fs::persistent_list::PersistentList;
use crate::fs::spec::EeFsString;
use crate::fs::status;

impl EeFsChunk {
    /// Missing data leaves the output untouched. Once created, the object
    /// belongs to the caller even when its load reports an error.
    pub fn load_persistent<T>(
        &mut self,
        list: &PersistentList<T>,
        out: &mut Option<T>,
        load: impl FnOnce(&mut T, u32, u32, &mut EeFsMemFile) -> i32,
    ) -> i32 {
        let (major, minor, tag) = (self.major, self.minor, self.tag);
        let Some(data) = self.payload_mut() else { return status::NOT_SUSPENDED };
        *out = list.create(tag);
        let Some(item) = out.as_mut() else { return status::NOT_FOUND };
        load(item, major, minor, data)
    }

    /// A successful save supplies its tag after writing the payload. A
    /// repeated save is a no-op, including after a failed first attempt.
    pub fn save_persistent(
        &mut self,
        major: u32,
        minor: u32,
        save: impl FnOnce(&mut EeFsMemFile) -> Result<i32, i32>,
    ) -> i32 {
        let Some(data) = self.begin_save_mut() else { return status::OK };
        let tag = match save(data) {
            Ok(tag) => tag,
            Err(status) => return status,
        };
        self.finish_save(major, minor, tag);
        status::OK
    }
}

/// `FSArchive::FindFile`: the member of the lower-cased name, decompressed into a new `FSMemoryFile` named after
/// the archive (always made on a hit, even when the decompression failed); a miss returns kErrorNotFound.
pub fn archive_find_file(a: &EeFsArchiveObj, name: &EeFsString, out: &mut *mut c_void) -> i32 {
    let mut lower = crate::ustring::OwnedUString::from_bytes(name.bytes());
    lower.change_case(false);
    let (result, member) = a.find_member(lower.bytes());
    if let Some(member) = member {
        *out = crate::fs::path_obj::new_archive_member(a, &lower, member).into_raw().cast();
    }
    result
}

#[cfg(test)]
#[path = "cppobj_tests.rs"]
mod tests;
