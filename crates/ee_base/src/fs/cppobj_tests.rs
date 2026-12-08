use super::*;
use crate::fs::persistent_list::ee_fs_persistent_take;
use std::sync::Mutex;

static LOG: Mutex<Vec<String>> = Mutex::new(Vec::new());

fn log(s: String) {
    LOG.lock().unwrap().push(s);
}
fn new_mem_file(state: *mut EeFsMemFile) -> *mut c_void {
    log(format!("new_mem_file {}", !state.is_null()));
    ptr::null_mut()
}
unsafe fn create_default(p: *mut c_void) -> *mut c_void {
    log(format!("create_default {}", p as usize));
    (p as usize + 1) as *mut c_void
}
unsafe fn load(p: *mut c_void, major: u32, minor: u32, data: *mut EeFsMemFile) -> i32 {
    log(format!("load {} {major} {minor} {}", p as usize, !data.is_null()));
    7
}
unsafe fn save(p: *mut c_void, major: u32, minor: u32, data: *mut EeFsMemFile) -> i32 {
    log(format!("save {} {major} {minor} {}", p as usize, !data.is_null()));
    if p as usize == 99 {
        5
    } else {
        0
    }
}
unsafe fn tag(p: *mut c_void) -> i32 {
    log(format!("tag {}", p as usize));
    (p as usize / 100) as i32
}
unsafe fn delete(p: *mut c_void) {
    log(format!("delete {}", p as usize));
}
static TABLE: EeFsCppCalls = EeFsCppCalls { new_mem_file, create_default, load, save, tag, delete };

fn run(f: impl FnOnce()) -> Vec<String> {
    let _guard = crate::fs::persistent_list::TEST_LOCK.lock().unwrap_or_else(|e| e.into_inner());
    ee_fs_cpp_register(&TABLE);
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
