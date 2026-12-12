use super::*;

#[test]
fn the_texts_are_written_as_the_host_did() {
    let mut buf = [0u8; 4];
    // SAFETY: the buffer holds 4 bytes
    unsafe {
        assert_eq!(write(buf.as_mut_ptr() as usize, 4, b"abcdef"), 6);
        assert_eq!(&buf, b"abcd");
        assert_eq!(write(buf.as_mut_ptr() as usize, -1, b"xy"), 2);
        assert_eq!(&buf, b"abcd");
    }
}

#[test]
fn scenario_names_are_delegated_to_the_host() {
    let mut i = [0; 4];
    let mut f = [0.0; 4];
    // SAFETY: no record is read by these ops
    unsafe {
        assert_eq!(seet(false, EE_SCREENS_SEET_OP_NAMES, [0; 3], &mut i, &mut f), None);
    }
}
