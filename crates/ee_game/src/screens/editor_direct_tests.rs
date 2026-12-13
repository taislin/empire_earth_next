use super::*;

#[test]
fn the_texts_are_written_as_the_host_did() {
    let mut buf = [0u8; 4];
    let mut call = Statement { output: &mut buf, ..Default::default() };
    assert_eq!(call.write(b"abcdef"), 6);
    assert_eq!(call.output, b"abcd");
    assert_eq!(Statement::default().write(b"xy"), 2);
    assert_eq!(&buf, b"abcd");
}

#[test]
fn scenario_names_are_delegated_to_the_host() {
    assert_eq!(seet(false, EE_SCREENS_SEET_OP_NAMES, &mut Statement::default(), &[0; 4]), None);
}
