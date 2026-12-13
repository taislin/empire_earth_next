use super::*;

#[repr(C)]
struct TestObject {
    kind: usize,
    count: u32,
    deleted: bool,
}

unsafe fn mark_deleted(object: *mut c_void) {
    // SAFETY: this test alone uses this reserved kind, with TestObject storage.
    unsafe { (*object.cast::<TestObject>()).deleted = true };
}

#[test]
fn repeated_construction_preserves_outstanding_references() {
    fn new_object() -> TestObject {
        // SAFETY: all instances of this reserved kind use the same layout.
        let kind = unsafe { ee_ref_kind_rust(EeRefKind::GeFontBitmapRust, mark_deleted) };
        TestObject { kind, count: 1, deleted: false }
    }

    let mut first = new_object();
    let ptr = (&raw mut first).cast();
    // SAFETY: both objects stay live through their final release. The test
    // destructor only marks the object so the result can be inspected.
    unsafe {
        reference(ptr);
        let mut second = new_object();
        release(ptr);
        assert!(!first.deleted);
        release((&raw mut second).cast());
        assert!(second.deleted);
        release(ptr);
    }
    assert!(first.deleted);
    assert_eq!(first.count, 0);
}
