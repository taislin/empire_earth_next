//! `FSPath` whole in Rust (LLE round 9): the search path's archives and directories in order, their adding and
//! removing, and every search ([`path_find`], [`path_list_directories`]).

#![deny(unsafe_op_in_unsafe_fn)]

use std::ffi::{c_char, c_void, CStr, CString};

use crate::fs::archive_obj::EeFsArchiveObj;
use crate::fs::ffi::ee_fs_mem_finish;
use crate::fs::memfile::EeFsMemFile;
use crate::fs::path::{path_find, path_list_directories};
use crate::fs::spec::{
    ee_fs_spec_assign, startup_directory, startup_volume, EeFsMemFileObj, EeFsSpec, EeFsString, TempSpec,
    EE_FS_KIND_MEMORY,
};
use crate::fs::status;
use crate::ustring::compare as ustring_compare;

fn owned_archive_copy(archive: &EeFsArchiveObj) -> Box<EeFsArchiveObj> {
    let mut obj = Box::new(EeFsArchiveObj {
        archive_file: TempSpec::startup().into_inner(),
        table: std::ptr::null_mut(),
        mapping: std::ptr::null_mut(),
        view: std::ptr::null(),
        view_length: 0,
    });
    obj.init();
    obj.assign(archive);
    obj
}

fn rust_spec_new(spec: &EeFsSpec) -> *mut EeFsSpec {
    Box::into_raw(Box::new(TempSpec::clone_from(spec).into_inner()))
}

unsafe fn rust_spec_delete(spec: *mut EeFsSpec) {
    if spec.is_null() {
        return;
    }
    // SAFETY: allocated by rust_spec_new or rust_memory_file_new
    unsafe {
        if (*spec).kind == EE_FS_KIND_MEMORY {
            let EeFsMemFileObj { mut spec, mut temporary_file_name, state, owns_state } =
                *Box::from_raw(spec.cast::<EeFsMemFileObj>());
            ee_fs_mem_finish(state, owns_state, &mut spec.stream, &temporary_file_name);
            temporary_file_name.free();
            drop(TempSpec(spec));
        } else {
            drop(TempSpec(*Box::from_raw(spec)));
        }
    }
}

fn rust_memory_file_new(member: *mut EeFsMemFile) -> *mut EeFsSpec {
    let mut spec = TempSpec::startup().into_inner();
    spec.kind = EE_FS_KIND_MEMORY;
    let temporary_file_name = EeFsString::new();
    Box::into_raw(Box::new(EeFsMemFileObj { spec, temporary_file_name, state: member, owns_state: true })).cast()
}

/// An `FSPath` object (lle/FSPath.h): `UReferenceCounter`'s vtable pointer and count, then its Rust path.
#[repr(C)]
struct PathObj {
    vtable: *const c_void,
    count: u32,
    rust: *mut EeFsPath,
}

// ---- the sound manager's calls on its C++ path (LLE/UI round 7: were File System.cpp's ee_soundcpp_* shims)

/// `path->Reference()`.
///
/// # Safety
/// `path` is a live `FSPath`.
pub unsafe fn path_reference(path: *mut c_void) {
    // SAFETY: the function's contract
    unsafe { (*path.cast::<PathObj>()).count += 1 };
}

/// `path->Dereference()`: the last reference deletes the path by its kind.
///
/// # Safety
/// `path` is a live `FSPath`, not used again if this was its last reference.
pub unsafe fn path_dereference(path: *mut c_void) {
    // SAFETY: the function's contract
    unsafe { crate::util::refcount::release(path) }
}

/// `new FSPath` made in Rust: reference-counted object (`UReferenceCounter`'s kind word and count, then its Rust
/// path); one reference. Its last `Dereference` frees it by its kind.
pub fn path_object_new() -> *mut c_void {
    unsafe extern "C" fn delete(object: *mut c_void) {
        // SAFETY: a Rust-made path object whose last reference went
        unsafe {
            let o = Box::from_raw(object.cast::<PathObj>());
            drop(Box::from_raw(o.rust));
        }
    }
    // SAFETY: the deletion frees exactly this kind's objects
    let kind = unsafe { crate::util::refcount::ee_ref_kind(crate::util::refcount::EeRefKind::FsPathRust, delete) };
    let rust = Box::into_raw(Box::<EeFsPath>::default());
    Box::into_raw(Box::new(PathObj { vtable: kind as *const c_void, count: 1, rust })).cast()
}

/// `new FSFileSpec` (a copy of a fresh spec: the startup volume and directory, no file, closed).
pub fn spec_object_new() -> *mut EeFsSpec {
    let mut fresh = TempSpec::new();
    fresh.0.basic_init();
    fresh.0.init(startup_volume(), startup_directory());
    rust_spec_new(&fresh.0)
}

/// `path->FindFile(UString(name), outFile)`: the search's status, the spec (or what the search left) in `out`.
///
/// # Safety
/// `path` is a live `FSPath`, `name` a C string.
pub unsafe fn path_find_file_status(path: *mut c_void, name: *const c_char, out: &mut *mut c_void) -> i32 {
    // SAFETY: the function's contract
    unsafe {
        let mut n = EeFsString::from_bytes(CStr::from_ptr(name).to_bytes());
        let mut found = (*out).cast::<EeFsSpec>();
        let r = ee_fs_path_find_file((*path.cast::<PathObj>()).rust, &n, &mut found, std::ptr::null_mut());
        n.free();
        *out = found.cast();
        r
    }
}

/// `new FSMemoryFile(member, true)` as its `FSFileSpec`.
///
/// # Safety
/// `member` is a live memory file nothing else owns.
pub unsafe fn new_memory_file(member: *mut EeFsMemFile) -> *mut c_void {
    rust_memory_file_new(member).cast()
}

/// `path->FindFile(*name, *out)`: the search's status, `out` as the search left it.
///
/// # Safety
/// `path` is a live `FSPath`, `name` a live `UString`, `out` writable.
pub unsafe fn path_find_status(path: *mut c_void, name: *const EeFsString, out: *mut *mut EeFsSpec) -> i32 {
    // SAFETY: the function's contract
    unsafe { ee_fs_path_find_file((*path.cast::<PathObj>()).rust, name, out, std::ptr::null_mut()) }
}

/// `delete static_cast<FSFileSpec*>(file)` of a file found by `FSPath` (a memory file too).
///
/// # Safety
/// `file` is a live `FSFileSpec` the caller owns.
pub unsafe fn delete_found_file(file: *mut c_void) {
    // SAFETY: the function's contract
    unsafe { rust_spec_delete(file.cast()) };
}

/// Safe handle wrapper for `path_reference` (`path == 0` is a no-op).
pub fn path_reference_handle(path: usize) {
    if path != 0 {
        // SAFETY: `path` is a live `FSPath` handle.
        unsafe { path_reference(path as *mut c_void) };
    }
}

/// Safe handle wrapper for `path_dereference` (`path == 0` is a no-op).
pub fn path_dereference_handle(path: usize) {
    if path != 0 {
        // SAFETY: `path` is a live `FSPath` handle.
        unsafe { path_dereference(path as *mut c_void) };
    }
}

/// Safe handle wrapper for finding a file in an `FSPath` handle. Returns 0 when not found or `path == 0`.
pub fn path_find_file_handle(path: usize, name: &str) -> usize {
    if path == 0 {
        return 0;
    }
    let Ok(c) = CString::new(name) else {
        return 0;
    };
    let mut found: *mut c_void = std::ptr::null_mut();
    // SAFETY: `path` is a live `FSPath` handle and `c` is NUL-terminated.
    let r = unsafe { path_find_file_status(path as *mut c_void, c.as_ptr(), &mut found) };
    if r != status::OK {
        return 0;
    }
    found as usize
}

/// Safe handle wrapper for `delete_found_file` (`file == 0` is a no-op).
pub fn delete_found_file_handle(file: usize) {
    if file != 0 {
        // SAFETY: `file` is a live `FSFileSpec` handle from `path_find_file_handle`.
        unsafe { delete_found_file(file as *mut c_void) };
    }
}

/// The search path.
#[derive(Default)]
pub struct EeFsPath {
    #[allow(clippy::vec_box)] // boxed so archive addresses remain stable across Vec reallocations
    archives: Vec<Box<EeFsArchiveObj>>,
    directories: Vec<TempSpec>,
}

impl Drop for EeFsPath {
    fn drop(&mut self) {
        self.clear();
    }
}

impl EeFsPath {
    /// `AddArchive(inArchive, inAppend)`: every archive closed, a copy added last (`append`) or first, every archive
    /// opened again.
    pub fn add_archive(&mut self, archive: &EeFsArchiveObj, append: bool) {
        let copy = owned_archive_copy(archive);
        for a in &mut self.archives {
            a.close();
        }
        if append {
            self.archives.push(copy);
        } else {
            self.archives.insert(0, copy);
        }
        for a in &mut self.archives {
            a.open();
        }
    }

    /// `AddDirectory(inDirectory, inAppend)`: a copy added last or first.
    pub fn add_directory(&mut self, directory: &EeFsSpec, append: bool) {
        let copy = TempSpec::clone_from(directory);
        if append {
            self.directories.push(copy);
        } else {
            self.directories.insert(0, copy);
        }
    }

    /// The archives and directories deleted.
    fn clear(&mut self) {
        for mut a in self.archives.drain(..) {
            a.finish();
            drop(TempSpec(a.archive_file));
        }
        self.directories.clear();
    }

    /// Number of archives in the path (`GetArchiveCount()`).
    pub fn archive_count(&self) -> usize {
        self.archives.len()
    }

    /// Number of directories in the path (`GetDirectoryCount()`).
    pub fn directory_count(&self) -> usize {
        self.directories.len()
    }

    /// Shared reference to the archive at `index`, if in bounds.
    pub fn archive(&self, index: usize) -> Option<&EeFsArchiveObj> {
        self.archives.get(index).map(|a| &**a)
    }

    /// Shared reference to the directory spec at `index`, if in bounds.
    pub fn directory(&self, index: usize) -> Option<&EeFsSpec> {
        self.directories.get(index).map(|d| &d.0)
    }

    /// `FindFile(inName, outFile, outDirectory)`: the directories first, then the archives; a new `FSFileSpec` (or a
    /// memory file named after its archive) in `*out_file`; kErrorNotFound when neither has it.
    pub fn find_file(&self, name: &EeFsString, out_file: &mut *mut EeFsSpec, out_directory: &mut EeFsSpec) -> i32 {
        let mut file = TempSpec::startup();
        let mut member: Option<EeFsMemFile> = None;
        let mut archive = 0usize;
        let result = path_find(
            &self.directories,
            &self.archives,
            name,
            &mut file.0,
            out_directory,
            &mut member,
            &mut archive,
            startup_volume(),
            startup_directory(),
        );
        if result == status::OK {
            if let Some(member) = member {
                let memory_file = rust_memory_file_new(Box::into_raw(Box::new(member)));
                let mut lowered = EeFsString::from_bytes(name.bytes());
                if let Some(r) = lowered.as_record_mut() {
                    r.change_case(false);
                }
                // SAFETY: `memory_file` was just allocated by `rust_memory_file_new` and `lowered` is local.
                unsafe {
                    self.archives[archive].name_member(&mut *memory_file, &lowered);
                    lowered.free();
                }
                *out_file = memory_file;
            } else {
                *out_file = rust_spec_new(&file.0);
            }
        }
        result
    }

    /// `FindFile(inName)`: whether the path has the file (the found file deleted).
    pub fn has_file(&self, name: &EeFsString) -> i32 {
        let mut directory = TempSpec::startup();
        let mut found = std::ptr::null_mut();
        let result = self.find_file(name, &mut found, &mut directory.0);
        if result == status::OK {
            // SAFETY: `found` was allocated by `find_file`
            unsafe { rust_spec_delete(found) };
        }
        result
    }

    /// `FindFile(inName)` taking a Rust byte slice.
    pub fn has_file_bytes(&self, name: &[u8]) -> i32 {
        let mut text = EeFsString::from_bytes(name);
        let result = self.has_file(&text);
        // SAFETY: `text` is a local handle owned by this function.
        unsafe { text.free() };
        result
    }

    /// `GetFileArchiveStatus(inName, outArchived)`: false when the path lacks the file; else whether it was found in
    /// an archive (its volume, directory and file differ from the directory's it was found in).
    pub fn archive_status(&self, name: &EeFsString, archived: &mut bool) -> bool {
        let mut directory = TempSpec::startup();
        let mut found = std::ptr::null_mut();
        if self.find_file(name, &mut found, &mut directory.0) != status::OK {
            return false;
        }
        let d = &directory.0;
        // SAFETY: `found` was allocated by `find_file`
        unsafe {
            let f = &*found;
            *archived = !(ustring_compare(f.volume.bytes(), d.volume.bytes()) == 0
                && ustring_compare(f.directory.bytes(), d.directory.bytes()) == 0
                && ustring_compare(f.file.bytes(), d.file.bytes()) == 0);
            rust_spec_delete(found);
        }
        true
    }

    /// `ListFiles`' searches into `out` (the list already cleared): every archive's matching members, then the
    /// files of each directory; the directories' last search result (the archives' when there is no directory).
    pub fn list_into(&self, pattern: &CStr, out: &mut EeFsNameList) -> i32 {
        let mut result = status::OK;
        let pat_bytes = pattern.to_bytes();
        for a in &self.archives {
            for name in a.list_matching(pat_bytes) {
                if let Ok(c) = CString::new(name) {
                    out.insert(&c);
                }
            }
            result = status::OK;
        }
        path_list_directories(
            &self.directories,
            pattern,
            result,
            &mut |name| out.insert(name),
            startup_volume(),
            startup_directory(),
        )
    }
}

/// `AddArchive(inArchive, inAppend)`.
///
/// # Safety
/// `p` is live, `archive` a live `FSArchive`.
pub unsafe fn ee_fs_path_add_archive(p: *mut EeFsPath, archive: *const EeFsArchiveObj, append: bool) {
    // SAFETY: the caller's contract
    unsafe { (*p).add_archive(&*archive, append) };
}

/// `AddDirectory(inDirectory, inAppend)`.
///
/// # Safety
/// `p` is live, `directory` a live `FSFileSpec`.
pub unsafe fn ee_fs_path_add_directory(p: *mut EeFsPath, directory: *const EeFsSpec, append: bool) {
    // SAFETY: the caller's contract
    unsafe { (*p).add_directory(&*directory, append) };
}

/// `FindFile(inName, outFile, outDirectory)` (`out_directory` null: a local one, `FindFile(inName, outFile)`).
///
/// # Safety
/// `p` is live, `name` a live `UString`, `out_file` writable, `out_directory` null or a live `FSFileSpec`.
pub unsafe fn ee_fs_path_find_file(
    p: *const EeFsPath,
    name: *const EeFsString,
    out_file: *mut *mut EeFsSpec,
    out_directory: *mut EeFsSpec,
) -> i32 {
    // SAFETY: the caller's contract
    unsafe {
        if out_directory.is_null() {
            let mut directory = TempSpec::startup();
            return (*p).find_file(&*name, &mut *out_file, &mut directory.0);
        }
        (*p).find_file(&*name, &mut *out_file, &mut *out_directory)
    }
}

/// `FindFile(inName)` (`name` is a C string).
///
/// # Safety
/// `p` is live, `name` a C string.
pub unsafe fn ee_fs_path_has_file(p: *const EeFsPath, name: *const c_char) -> i32 {
    // SAFETY: the caller's contract
    unsafe { (*p).has_file_bytes(CStr::from_ptr(name).to_bytes()) }
}

/// `GetFileArchiveStatus(inName, outArchived)`.
///
/// # Safety
/// `p` is live, `name` a C string, `archived` writable.
pub unsafe fn ee_fs_path_archive_status(p: *const EeFsPath, name: *const c_char, archived: *mut bool) -> bool {
    // SAFETY: the caller's contract
    unsafe {
        let mut text = EeFsString::from_bytes(CStr::from_ptr(name).to_bytes());
        let result = (*p).archive_status(&text, &mut *archived);
        text.free();
        result
    }
}

/// A list of file names in `std::set<UString>` order, each once. Zeroed, it is the empty list;
/// [`EeFsNameList::clear`] frees it.
#[derive(Debug)]
pub struct EeFsNameList {
    /// a `Box<Vec<CString>>`, or NULL while empty
    pub names: *mut c_void,
}

impl EeFsNameList {
    /// The names.
    pub fn names(&self) -> &[CString] {
        if self.names.is_null() {
            &[]
        } else {
            // SAFETY: the list's own box
            unsafe { &*self.names.cast::<Vec<CString>>() }
        }
    }
    /// `clear()` (the list freed).
    pub fn clear(&mut self) {
        if !self.names.is_null() {
            // SAFETY: the list's own box, freed once
            drop(unsafe { Box::from_raw(self.names.cast::<Vec<CString>>()) });
            self.names = std::ptr::null_mut();
        }
    }
    /// `insert(UString(name))`: in order, unless it is there.
    pub fn insert(&mut self, name: &CStr) {
        if self.names.is_null() {
            self.names = Box::into_raw(Box::<Vec<CString>>::default()).cast();
        }
        // SAFETY: the list's own box
        let v = unsafe { &mut *self.names.cast::<Vec<CString>>() };
        let at = v.binary_search_by(|n| ustring_compare(n.as_bytes(), name.to_bytes()).cmp(&0));
        if let Err(i) = at {
            v.insert(i, name.to_owned());
        }
    }
}

/// `path->ListFiles(pattern, out)` on an `FSPath*` into a Rust list (cleared first).
///
/// # Safety
/// `path` is a live `FSPath`, `pattern` a C string.
pub unsafe fn list_names_of(path: *const c_void, pattern: *const c_char, out: &mut EeFsNameList) -> i32 {
    out.clear();
    // SAFETY: the caller's contract: the object's Rust path and valid C string pattern
    let (rust_path, pat) = unsafe { (&*(*path.cast::<PathObj>()).rust, CStr::from_ptr(pattern)) };
    rust_path.list_into(pat, out)
}

/// `GetArchive(inIndex)`: the archive (null past the end).
///
/// # Safety
/// `p` is live.
pub unsafe fn ee_fs_path_archive(p: *const EeFsPath, index: u32) -> *mut EeFsArchiveObj {
    // SAFETY: the caller's contract
    let p = unsafe { &*p };
    p.archives.get(index as usize).map_or(std::ptr::null_mut(), |a| (&**a as *const EeFsArchiveObj).cast_mut())
}

/// `GetArchive(inIndex, outArchive)` / `GetDirectory(inIndex, outDirectory)` (`directory`): the item assigned to
/// `out`; kErrorBeyondEnd past the end.
///
/// # Safety
/// `p` is live; `out` a live `FSArchive` (or `FSFileSpec` for a directory).
pub unsafe fn ee_fs_path_get(p: *const EeFsPath, directory: bool, index: u32, out: *mut c_void) -> i32 {
    // SAFETY: the caller's contract
    unsafe {
        let p = &*p;
        if directory {
            match p.directories.get(index as usize) {
                Some(d) => ee_fs_spec_assign(out.cast(), &d.0),
                None => return status::BEYOND_END,
            }
        } else {
            match p.archives.get(index as usize) {
                Some(a) => (*out.cast::<EeFsArchiveObj>()).assign(a),
                None => return status::BEYOND_END,
            }
        }
        status::OK
    }
}

/// `GetArchiveCount()` / `GetDirectoryCount()` (`directory`).
///
/// # Safety
/// `p` is live.
pub unsafe fn ee_fs_path_count(p: *const EeFsPath, directory: bool) -> u32 {
    // SAFETY: the caller's contract
    let p = unsafe { &*p };
    (if directory { p.directories.len() } else { p.archives.len() }) as u32
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An `FSArchive()` record: its file spec, then the archive's own fields.
    fn new_archive() -> EeFsArchiveObj {
        let mut a = EeFsArchiveObj {
            archive_file: TempSpec::new().into_inner(),
            table: std::ptr::null_mut(),
            mapping: std::ptr::null_mut(),
            view: std::ptr::null(),
            view_length: 0,
        };
        a.init();
        a
    }

    fn free_archive(mut a: EeFsArchiveObj) {
        a.finish();
        drop(TempSpec(a.archive_file));
    }

    fn spec(file: &str) -> TempSpec {
        let mut s = TempSpec::new();
        s.0.file.assign_str(file);
        s
    }

    #[test]
    fn directories_and_archives_keep_their_order_and_owners() {
        let mut p = EeFsPath::default();
        let (a, b, c) = (spec("a"), spec("b"), spec("c"));
        p.add_directory(&a.0, true);
        p.add_directory(&b.0, true);
        p.add_directory(&c.0, false);
        assert_eq!(p.directory_count(), 3);
        let mut out = spec("");
        // SAFETY: `p` and `out` are live local records.
        unsafe {
            assert_eq!(ee_fs_path_get(&p, true, 0, &mut out.0 as *mut EeFsSpec as *mut c_void), 0);
            assert_eq!(out.0.file.bytes(), b"c");
            assert_eq!(ee_fs_path_get(&p, true, 3, &mut out.0 as *mut EeFsSpec as *mut c_void), status::BEYOND_END);
        }
        // an archive (never opened: no file) is copied in and deleted with the path
        let archive = new_archive();
        p.add_archive(&archive, true);
        assert_eq!(p.archive_count(), 1);
        assert!(p.archive(0).is_some());
        assert!(p.archive(1).is_none());
        free_archive(archive);
    }

    #[test]
    fn a_name_list_keeps_the_sets_order_once_each() {
        let mut l = EeFsNameList { names: std::ptr::null_mut() };
        assert!(l.names().is_empty());
        for n in [c"b.cpn", c"A.cpn", c"a.cpn", c"b.cpn"] {
            l.insert(n);
        }
        let got: Vec<&[u8]> = l.names().iter().map(|n| n.as_bytes()).collect();
        assert_eq!(got, [&b"A.cpn"[..], b"a.cpn", b"b.cpn"]);
        l.clear();
        assert!(l.names.is_null());
    }
}
