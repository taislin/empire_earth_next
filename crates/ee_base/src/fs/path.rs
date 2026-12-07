//! `FSPath`'s searches in Rust (LLE lane round 5): a search path of directories and archives. `FindFile` looks in
//! the directories first, in order, then in the archives; `ListFiles` lists the archives' members and the files
//! under each directory (relative to it).

use std::ffi::{CStr, CString};

use crate::fs::archive_obj::EeFsArchiveObj;
use crate::fs::memfile::EeFsMemFile;
use crate::fs::spec::{EeFsSpec, EeFsString, TempSpec};
use crate::fs::status;

/// `FindFile(name, outFile, outDirectory)`'s search: the directories in order (each searched by a copy of its spec,
/// so no search handle is shared between threads), then the archives (the name lower-cased). A file found in a
/// directory is left in `found` and in `out_directory`; a member found in archive `*out_archive` is handed back in
/// `*out_member` and `out_directory` becomes that archive's file. kErrorNotFound when neither has it.
#[allow(clippy::too_many_arguments)]
pub fn path_find(
    directories: &[TempSpec],
    archives: &[Box<EeFsArchiveObj>],
    name: &EeFsString,
    found: &mut EeFsSpec,
    out_directory: &mut EeFsSpec,
    out_member: &mut Option<EeFsMemFile>,
    out_archive: &mut usize,
    startup_volume: &EeFsString,
    startup_directory: &EeFsString,
) -> i32 {
    let Ok(pattern) = CString::new(name.bytes()) else {
        return status::NOT_FOUND;
    };
    for d in directories {
        let mut directory = TempSpec::clone_from(&d.0);
        if directory.0.first_file(&pattern, found, startup_volume, startup_directory) == status::OK {
            out_directory.assign(found);
            directory.0.close_search();
            return status::OK;
        }
    }
    let mut lowered = EeFsString::from_bytes(name.bytes());
    if let Some(r) = lowered.as_record_mut() {
        r.change_case(false);
    }
    for (i, archive) in archives.iter().enumerate() {
        let (result, member) = archive.find_member(lowered.bytes());
        if result == status::OK {
            out_directory.assign(&archive.archive_file);
            *out_member = member;
            *out_archive = i;
            // SAFETY: `lowered` is a local handle owned by this function.
            unsafe { lowered.free() };
            return status::OK;
        }
    }
    // SAFETY: `lowered` is a local handle owned by this function.
    unsafe { lowered.free() };
    status::NOT_FOUND
}

/// `ListFiles`' walk of the directories: every match of `pattern` in each directory, named relative to it, handed
/// to `sink`. Returns the last search's result (the end-of-search code when there is a directory), or `previous`
/// (the archives' result) when there is none.
pub fn path_list_directories(
    directories: &[TempSpec],
    pattern: &CStr,
    previous: i32,
    sink: &mut impl FnMut(&CStr),
    startup_volume: &EeFsString,
    startup_directory: &EeFsString,
) -> i32 {
    let mut result = previous;
    let mut file = TempSpec::new();
    file.0.basic_init();
    file.0.init(startup_volume, startup_directory);
    for root in directories {
        let root_length = (root.0.volume.length().wrapping_add(root.0.directory.length())) as usize;
        let mut directory = TempSpec::clone_from(&root.0);
        result = directory.0.first_file(pattern, &mut file.0, startup_volume, startup_directory);
        while result == status::OK {
            let whole = file.0.full_path_bytes();
            let rel = whole.get(root_length..).unwrap_or(&[]);
            let capped = &rel[..rel.len().min(259)];
            if let Ok(c) = CString::new(capped) {
                sink(&c);
            }
            result = directory.0.next_file(&mut file.0);
        }
    }
    result
}
