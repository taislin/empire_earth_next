//! The File System's object callbacks (`FSChunk`, `FSPersistentList`, and `FSArchive::FindFile`).

#![deny(unsafe_op_in_unsafe_fn)]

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
    pub new_mem_file: unsafe extern "C" fn(state: *mut EeFsMemFile) -> *mut c_void,
    /// `p->CreateDefault()`.
    pub create_default: unsafe extern "C" fn(p: *mut c_void) -> *mut c_void,
    /// `p->Load(major, minor, file)` on an `FSMemoryFile` over `data` (not owned).
    pub load: unsafe extern "C" fn(p: *mut c_void, major: u32, minor: u32, data: *mut EeFsMemFile) -> i32,
    /// `p->Save(major, minor, file)` on an `FSMemoryFile` over `data` (not owned).
    pub save: unsafe extern "C" fn(p: *mut c_void, major: u32, minor: u32, data: *mut EeFsMemFile) -> i32,
    /// `p->GetTagID()`.
    pub tag: unsafe extern "C" fn(p: *mut c_void) -> i32,
    /// `delete p`.
    pub delete: unsafe extern "C" fn(p: *mut c_void),
}

static CALLS: AtomicPtr<EeFsCppCalls> = AtomicPtr::new(ptr::null_mut());

/// Registers the object callbacks; returns true.
///
/// # Safety
/// `calls` lives for the rest of the process.
pub unsafe fn ee_fs_cpp_register(calls: *const EeFsCppCalls) -> bool {
    CALLS.store(calls as *mut EeFsCppCalls, Ordering::Release);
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
    // SAFETY: the function's contract
    unsafe {
        if ee_fs_persistent_register((c.tag)(p), p) {
            return status::OK;
        }
        (c.delete)(p);
    }
    status::NOT_SUSPENDED // kErrorAlreadyExists
}

/// `FSChunk::LoadPersistentFromChunk`: the object registered for the chunk's tag, created and loaded from the chunk
/// data; kErrorNotSuspended without data, kErrorNotFound for an unregistered tag (`*out` NULL then).
///
/// # Safety
/// `chunk` is a live record; `out` is writable.
pub unsafe fn ee_fs_chunk_load_persistent(chunk: *const EeFsChunk, out: *mut *mut c_void) -> i32 {
    // SAFETY: the function's contract
    unsafe {
        let chunk = &*chunk;
        if chunk.data.is_null() {
            return status::NOT_SUSPENDED;
        }
        *out = ee_fs_persistent_create_default(chunk.tag);
        if (*out).is_null() {
            return status::NOT_FOUND;
        }
        (calls().load)(*out, chunk.major, chunk.minor, chunk.data)
    }
}

/// `FSChunk::SavePersistentToChunk`: the object saved into new chunk data (kErrorOK without a save when the chunk
/// has data already); the save's error when it fails.
///
/// # Safety
/// `chunk` is a live record; `p` a live `FSPersistent`.
pub unsafe fn ee_fs_chunk_save_persistent(chunk: *mut EeFsChunk, major: u32, minor: u32, p: *mut c_void) -> i32 {
    // SAFETY: the function's contract
    unsafe {
        let Some(data) = (*chunk).begin_save() else {
            return status::OK;
        };
        let c = calls();
        let result = (c.save)(p, major, minor, data);
        if result != status::OK {
            return result;
        }
        (*chunk).finish_save(major, minor, (c.tag)(p));
    }
    status::OK
}

/// `FSArchive::FindFile`: the member of the lower-cased name, decompressed into a new `FSMemoryFile` named after
/// the archive (always made on a hit, even when the decompression failed); a miss returns kErrorNotFound.
///
/// # Safety
/// `a` is a live record, `name` a live `UString`, `out` writable.
pub unsafe fn ee_fs_arch_find_file(a: *const EeFsArchiveObj, name: *const EeFsString, out: *mut *mut c_void) -> i32 {
    // SAFETY: the function's contract
    unsafe {
        let a = &*a;
        let mut lower = EeFsString::from_bytes((*name).bytes());
        if let Some(r) = lower.as_record_mut() {
            r.change_case(false);
        }
        let (result, member) = a.find_member(lower.bytes());
        if let Some(member) = member {
            let data = Box::into_raw(Box::new(member));
            *out = (calls().new_mem_file)(data);
            a.name_member(&mut *(*out).cast::<EeFsSpec>(), &lower);
        }
        lower.free();
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fs::persistent_list::ee_fs_persistent_take;
    use std::sync::Mutex;

    static LOG: Mutex<Vec<String>> = Mutex::new(Vec::new());

    fn log(s: String) {
        LOG.lock().unwrap().push(s);
    }
    unsafe extern "C" fn new_mem_file(state: *mut EeFsMemFile) -> *mut c_void {
        log(format!("new_mem_file {}", !state.is_null()));
        ptr::null_mut()
    }
    unsafe extern "C" fn create_default(p: *mut c_void) -> *mut c_void {
        log(format!("create_default {}", p as usize));
        (p as usize + 1) as *mut c_void
    }
    unsafe extern "C" fn load(p: *mut c_void, major: u32, minor: u32, data: *mut EeFsMemFile) -> i32 {
        log(format!("load {} {major} {minor} {}", p as usize, !data.is_null()));
        7
    }
    unsafe extern "C" fn save(p: *mut c_void, major: u32, minor: u32, data: *mut EeFsMemFile) -> i32 {
        log(format!("save {} {major} {minor} {}", p as usize, !data.is_null()));
        if p as usize == 99 {
            5
        } else {
            0
        }
    }
    unsafe extern "C" fn tag(p: *mut c_void) -> i32 {
        log(format!("tag {}", p as usize));
        (p as usize / 100) as i32
    }
    unsafe extern "C" fn delete(p: *mut c_void) {
        log(format!("delete {}", p as usize));
    }
    static TABLE: EeFsCppCalls = EeFsCppCalls { new_mem_file, create_default, load, save, tag, delete };

    fn run(f: impl FnOnce()) -> Vec<String> {
        let _guard = crate::fs::persistent_list::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        // SAFETY: a static table
        unsafe { ee_fs_cpp_register(&TABLE) };
        LOG.lock().unwrap().clear();
        f();
        std::mem::take(&mut *LOG.lock().unwrap())
    }

    #[test]
    fn registration_takes_a_free_tag_and_deletes_a_duplicate() {
        let calls = run(|| unsafe {
            let (a, b) = (77_700usize as *mut c_void, 77_701usize as *mut c_void);
            assert_eq!(ee_fs_persistent_register_object(a), 0);
            assert_eq!(ee_fs_persistent_register_object(b), 2);
            assert_eq!(ee_fs_persistent_create_default(777), (a as usize + 1) as *mut c_void);
            assert!(ee_fs_persistent_create_default(778).is_null());
            assert_eq!(ee_fs_persistent_take(), a);
        });
        assert_eq!(calls, ["tag 77700", "tag 77701", "delete 77701", "create_default 77700"]);
    }

    #[test]
    fn a_chunk_loads_and_saves_its_persistent() {
        let calls = run(|| unsafe {
            let mut chunk = EeFsChunk::new();
            let mut out = std::ptr::dangling_mut::<c_void>();
            assert_eq!(ee_fs_chunk_load_persistent(&chunk, &mut out), 2);
            assert_eq!(out, std::ptr::dangling_mut::<c_void>());
            // a failed save leaves the chunk without a finished payload
            assert_eq!(ee_fs_chunk_save_persistent(&mut chunk, 3, 4, 99usize as *mut c_void), 5);
            let mut chunk = EeFsChunk::new();
            assert_eq!(ee_fs_chunk_save_persistent(&mut chunk, 3, 4, 88_800usize as *mut c_void), 0);
            assert_eq!((chunk.major, chunk.minor, chunk.tag), (3, 4, 888));
            // the chunk has its data: a second save does nothing
            assert_eq!(ee_fs_chunk_save_persistent(&mut chunk, 5, 6, 88_800usize as *mut c_void), 0);
            // the tag 888 is not registered
            assert_eq!(ee_fs_chunk_load_persistent(&chunk, &mut out), 3);
            assert!(out.is_null());
            assert!(ee_fs_persistent_register(888, 55usize as *mut c_void));
            assert_eq!(ee_fs_chunk_load_persistent(&chunk, &mut out), 7);
            assert_eq!(out as usize, 56);
            assert_eq!(ee_fs_persistent_take(), 55usize as *mut c_void);
            chunk.free();
        });
        assert_eq!(
            calls,
            ["save 99 3 4 true", "save 88800 3 4 true", "tag 88800", "create_default 55", "load 56 3 4 true"]
        );
    }
}
