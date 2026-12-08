//! The File System's object callbacks (`FSChunk`, `FSPersistentList`, and `FSArchive::FindFile`).

use std::ffi::c_void;
use std::ptr;
use std::sync::atomic::{AtomicPtr, Ordering};

use crate::fs::archive_obj::EeFsArchiveObj;
use crate::fs::chunk::EeFsChunk;
use crate::fs::memfile::EeFsMemFile;
use crate::fs::persistent_list::{ee_fs_persistent_find, ee_fs_persistent_register};
use crate::fs::spec::{EeFsSpec, EeFsString};
use crate::fs::status;

/// The persistent object callback table. `p` is an `FSPersistent*`.
pub struct EeFsCppCalls {
    /// `new FSMemoryFile(state, true)` (the memory file owns the state).
    pub new_mem_file: fn(state: *mut EeFsMemFile) -> *mut c_void,
    /// `p->CreateDefault()`.
    pub create_default: unsafe fn(p: *mut c_void) -> *mut c_void,
    /// `p->Load(major, minor, file)` on an `FSMemoryFile` over `data` (not owned).
    pub load: unsafe fn(p: *mut c_void, major: u32, minor: u32, data: *mut EeFsMemFile) -> i32,
    /// `p->Save(major, minor, file)` on an `FSMemoryFile` over `data` (not owned).
    pub save: unsafe fn(p: *mut c_void, major: u32, minor: u32, data: *mut EeFsMemFile) -> i32,
    /// `p->GetTagID()`.
    pub tag: unsafe fn(p: *mut c_void) -> i32,
    /// `delete p`.
    pub delete: unsafe fn(p: *mut c_void),
}

static CALLS: AtomicPtr<EeFsCppCalls> = AtomicPtr::new(ptr::null_mut());

/// Registers the object callbacks; returns true.
pub fn ee_fs_cpp_register(calls: &'static EeFsCppCalls) -> bool {
    CALLS.store(calls as *const EeFsCppCalls as *mut EeFsCppCalls, Ordering::Release);
    true
}

fn calls() -> &'static EeFsCppCalls {
    let calls = CALLS.load(Ordering::Acquire);
    assert!(!calls.is_null(), "the C++ File System calls are not registered (ee_fs_cpp_register)");
    // SAFETY: registered once for the process (ee_fs_cpp_register's contract)
    unsafe { &*calls }
}

/// `FSPersistentList::CreateDefaultPersistent`: a new default object of the type registered under the tag, or NULL.
pub fn ee_fs_persistent_create_default(tag: i32) -> *mut c_void {
    let prototype = ee_fs_persistent_find(tag);
    if prototype.is_null() {
        return ptr::null_mut();
    }
    // SAFETY: a registered prototype is a live FSPersistent
    unsafe { (calls().create_default)(prototype) }
}

/// `FSPersistentList::RegisterPersistent`: the prototype registered under its tag (kErrorOK); for a tag already
/// taken the prototype is deleted (kErrorAlreadyExists).
///
/// # Safety
/// `p` is a live `FSPersistent` the registry takes over.
pub unsafe fn ee_fs_persistent_register_object(p: *mut c_void) -> i32 {
    let c = calls();
    if ee_fs_persistent_register((c.tag)(p), p) {
        return status::OK;
    }
    (c.delete)(p);
    status::NOT_SUSPENDED // kErrorAlreadyExists
}

/// `FSChunk::LoadPersistentFromChunk`: the object registered for the chunk's tag, created and loaded from the chunk
/// data; kErrorNotSuspended without data, kErrorNotFound for an unregistered tag (`*out` NULL then).
///
/// # Safety
/// `chunk` is a live record; `out` is writable.
pub unsafe fn ee_fs_chunk_load_persistent(chunk: *const EeFsChunk, out: *mut *mut c_void) -> i32 {
    let chunk = &*chunk;
    let Some(data) = chunk.payload() else {
        return status::NOT_SUSPENDED;
    };
    *out = ee_fs_persistent_create_default(chunk.tag);
    if (*out).is_null() {
        return status::NOT_FOUND;
    }
    (calls().load)(*out, chunk.major, chunk.minor, (data as *const crate::fs::memfile::EeFsMemFile).cast_mut())
}

/// `FSChunk::SavePersistentToChunk`: the object saved into new chunk data (kErrorOK without a save when the chunk
/// has data already); the save's error when it fails.
///
/// # Safety
/// `chunk` is a live record; `p` a live `FSPersistent`.
pub unsafe fn ee_fs_chunk_save_persistent(chunk: *mut EeFsChunk, major: u32, minor: u32, p: *mut c_void) -> i32 {
    let Some(data) = (*chunk).begin_save() else {
        return status::OK;
    };
    let c = calls();
    let result = (c.save)(p, major, minor, data);
    if result != status::OK {
        return result;
    }
    (*chunk).finish_save(major, minor, (c.tag)(p));
    status::OK
}

/// `FSArchive::FindFile`: the member of the lower-cased name, decompressed into a new `FSMemoryFile` named after
/// the archive (always made on a hit, even when the decompression failed); a miss returns kErrorNotFound.
///
/// # Safety
/// `a` is a live record, `name` a live `UString`, `out` writable.
pub unsafe fn ee_fs_arch_find_file(a: *const EeFsArchiveObj, name: *const EeFsString, out: *mut *mut c_void) -> i32 {
    let a = &*a;
    let mut lower = crate::ustring::OwnedUString::from_bytes((*name).bytes());
    lower.change_case(false);
    let (result, member) = a.find_member(lower.bytes());
    if let Some(member) = member {
        let data = Box::into_raw(Box::new(member));
        *out = (calls().new_mem_file)(data);
        a.name_member(&mut *(*out).cast::<EeFsSpec>(), &lower);
    }
    result
}

#[cfg(test)]
#[path = "cppobj_tests.rs"]
mod tests;
