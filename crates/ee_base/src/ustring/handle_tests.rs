use super::*;

#[test]
fn a_wide_handle_owns_its_record() {
    let mut s = EeUWideStringObj::from_bytes("a\u{e9}".as_bytes());
    assert_eq!(s.bytes(), "a\u{e9}".as_bytes());
    assert_eq!((s.length(), s.byte_length()), (2, 3));
    let mut c = s.clone_handle();
    unsafe {
        s.free();
        assert!(s.bytes().is_empty());
        assert_eq!(c.bytes(), "a\u{e9}".as_bytes());
        c.free();
        ee_uwstring_delete(ptr::null_mut());
    }
    assert_eq!(std::mem::size_of::<EeUWideStringObj>(), std::mem::size_of::<usize>());
}
