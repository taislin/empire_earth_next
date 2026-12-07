use super::*;

unsafe extern "C" fn sink_vec(context: *mut c_void, bytes: *const u8, length: usize) {
    let out = unsafe { &mut *(context as *mut Vec<u8>) };
    if !bytes.is_null() && length > 0 {
        out.extend_from_slice(unsafe { std::slice::from_raw_parts(bytes, length) });
    }
}

fn ctx<T>(v: &mut T) -> isize {
    v as *mut T as isize
}

fn parser(text: &[u8]) -> (Vec<u8>, EeWonCfgStringParser) {
    let mut t = text.to_vec();
    t.push(0);
    let sp = EeWonCfgStringParser { text: std::ptr::null(), pos: 0, wide: false };
    (t, sp)
}

fn read(v: *mut EeWonCfgVal, text: &[u8]) -> (bool, i32) {
    let (t, mut sp) = parser(text);
    sp.text = t.as_ptr() as *const c_void;
    let r = unsafe { ee_won_cfgval_call(v, EeWonCfgValCall::Read, &mut sp as *mut _ as isize, 0) } != 0;
    (r, sp.pos)
}

fn write(v: *mut EeWonCfgVal) -> String {
    let mut out: Vec<u8> = Vec::new();
    unsafe {
        ee_won_cfgval_call(v, EeWonCfgValCall::Write, sink_vec as EeWonByteSink as usize as isize, ctx(&mut out))
    };
    String::from_utf8(out).unwrap()
}

fn call(v: *mut EeWonCfgVal, c: EeWonCfgValCall, a: isize) -> isize {
    unsafe { ee_won_cfgval_call(v, c, a, 0) }
}

fn wide(s: &str) -> Vec<WChar> {
    s.chars().map(|c| c as WChar).collect()
}

#[test]
fn scalars_init_read_and_write() {
    let mut b = false;
    let v = unsafe { ee_won_cfgval_bool(&mut b, true) };
    call(v, EeWonCfgValCall::Init, 0);
    assert!(b);
    assert_eq!(read(v, b"off"), (true, 3));
    assert!(!b);
    assert_eq!(write(v), "False");
    assert!(!read(v, b"maybe").0);
    assert!(!b);
    call(v, EeWonCfgValCall::Release, 0);

    let mut u = 0u16;
    let v = unsafe { ee_won_cfgval_u16(&mut u, 7) };
    call(v, EeWonCfgValCall::Init, 0);
    assert_eq!(u, 7);
    assert_eq!(read(v, b"42"), (true, 2));
    assert_eq!(u, 42);
    assert_eq!(write(v), "42");
    call(v, EeWonCfgValCall::Release, 0);
}

#[test]
fn rust_strings_and_lists_roundtrip() {
    let mut s = Vec::new();
    let v = unsafe { rust_string(&mut s, c"def".as_ptr().cast()) };
    call(v, EeWonCfgValCall::Init, 0);
    assert_eq!(s, b"def");
    assert_eq!(read(v, b"hello"), (true, 5));
    assert_eq!(s, b"hello");
    assert_eq!(write(v), "hello");
    call(v, EeWonCfgValCall::Release, 0);

    let mut w = Vec::new();
    let def_w = wide("hi\0");
    let v = unsafe { rust_wstring(&mut w, def_w.as_ptr()) };
    call(v, EeWonCfgValCall::Init, 0);
    assert_eq!(w, wide("hi"));
    assert_eq!(read(v, b"world"), (true, 5));
    assert_eq!(w, wide("world"));
    assert_eq!(write(v), "world");
    call(v, EeWonCfgValCall::Release, 0);

    let mut list = Vec::new();
    let v = unsafe { rust_string_list(&mut list, c"a, b".as_ptr().cast(), true) };
    call(v, EeWonCfgValCall::Init, 0);
    assert_eq!(list, vec![b"a".to_vec(), b"b".to_vec()]);
    assert_eq!(read(v, b"c, d"), (true, 4));
    assert_eq!(list, vec![b"a".to_vec(), b"b".to_vec(), b"c".to_vec(), b"d".to_vec()]);
    assert_eq!(write(v), "a, b, c, d");
    call(v, EeWonCfgValCall::Release, 0);

    assert_eq!(read_string_list(c"x, y, z".as_ptr().cast()), vec![b"x".to_vec(), b"y".to_vec(), b"z".to_vec()]);
}

#[test]
fn copy_and_default_flag() {
    let mut a = false;
    let mut b = true;
    let va = unsafe { ee_won_cfgval_bool(&mut a, false) };
    let vb = unsafe { ee_won_cfgval_bool(&mut b, true) };
    call(va, EeWonCfgValCall::SetDefault, 1);
    assert_eq!(call(va, EeWonCfgValCall::IsDefault, 0), 1);
    call(va, EeWonCfgValCall::Copy, vb as isize);
    assert!(a);
    assert_eq!(call(va, EeWonCfgValCall::IsDefault, 0), 0);
    call(va, EeWonCfgValCall::Release, 0);
    call(vb, EeWonCfgValCall::Release, 0);
}
