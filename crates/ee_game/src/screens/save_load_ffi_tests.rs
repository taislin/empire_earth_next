use super::*;

#[test]
fn a_file_lists_lines_are_its_folders_files_with_the_extension() {
    let names = ["b.ees", "A.ees", "c.txt", "ees", ".ees", "Zed.EES", "a.ees", "x.eesx"].map(|n| n.as_bytes().to_vec());
    // the last four bytes are the extension (exactly: not ".EES"), cut off; sorted case-folded, equal ones in the
    // folder's order
    let lines = lines_of(names.to_vec(), b".ees");
    assert_eq!(lines, [&b""[..], b"A", b"a", b"b"].map(<[u8]>::to_vec));
    assert!(lines_of(Vec::new(), b".ees").is_empty());
}
