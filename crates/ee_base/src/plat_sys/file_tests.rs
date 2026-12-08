use super::imp::*;
use super::safe;
use crate::plat_sys::constants::*;
use crate::plat_sys::test_util::{c, c_text, scratch};
use crate::plat_sys::thread::last_error;
use std::ffi::CStr;
#[allow(unused_imports)]
use std::ptr::{null, null_mut};

fn write_file(path: &str, content: &[u8]) {
    let p = c(path);
    let created = safe::file_create_new(&p);
    assert!(created == PlatFileResult::Ok || created == PlatFileResult::Exists, "{created:?}");
    let f = safe::file_open(&p, PLAT_FILE_WRITE);
    assert!(!f.is_null());
    let (ok, written) = file_write(f, content);
    assert!(ok);
    assert_eq!(written as usize, content.len());
    assert!(file_truncate(f));
    assert!(file_close(f));
}

fn read_all(f: *mut PlatFile) -> Vec<u8> {
    let mut out = Vec::new();
    let mut buffer = [0u8; 64];
    loop {
        let (ok, n) = file_read(f, &mut buffer);
        assert!(ok);
        if n == 0 {
            return out;
        }
        out.extend_from_slice(&buffer[..n as usize]);
    }
}

fn find_names(pattern: &str) -> Vec<String> {
    let mut entry = PlatFindData { mName: [0; PLAT_MAX_PATH], mAttributes: 0 };
    let find = safe::find_first(&c(pattern), &mut entry);
    let mut names = Vec::new();
    if find.is_null() {
        return names;
    }
    loop {
        names.push(c_text(&entry.mName));
        if find_next(find, &mut entry) != PlatFileResult::Ok {
            break;
        }
    }
    find_close(find);
    names.retain(|n| n != "." && n != "..");
    names
}

#[test]
fn create_directory_results() {
    let dir = scratch("dirs");
    assert_eq!(safe::create_directory(&c(&dir)), PlatFileResult::Exists);
    assert_eq!(last_error(), 183); // ERROR_ALREADY_EXISTS
    assert_eq!(safe::create_directory(&c(&format!("{dir}Sub"))), PlatFileResult::Ok);
    assert_eq!(safe::create_directory(&c(&format!("{dir}No\\Sub"))), PlatFileResult::NativeError);
    assert_eq!(last_error(), 3); // ERROR_PATH_NOT_FOUND
    let attributes = safe::path_get_attributes(&c(&format!("{dir}Sub")));
    assert_ne!(attributes, PLAT_ATTR_INVALID);
    assert_ne!(attributes & PLAT_ATTR_DIRECTORY, 0);
    assert!(safe::remove_directory(&c(&format!("{dir}Sub"))));
    assert!(safe::remove_directory(&c(&dir)));
}

#[test]
fn missing_paths_report_their_codes() {
    let dir = scratch("missing");
    assert_eq!(safe::path_get_attributes(&c(&format!("{dir}nothing.txt"))), PLAT_ATTR_INVALID);
    assert_eq!(last_error(), 2); // ERROR_FILE_NOT_FOUND
    assert_eq!(safe::path_get_attributes(&c(&format!("{dir}no\\nothing.txt"))), PLAT_ATTR_INVALID);
    assert_eq!(last_error(), 3); // ERROR_PATH_NOT_FOUND
    assert_eq!(safe::file_create_new(&c(&format!("{dir}no\\file.txt"))), PlatFileResult::BadPath);
    assert!(safe::file_open(&c(&format!("{dir}absent.txt")), PLAT_FILE_READ).is_null());
    assert_eq!(last_error(), 2);
    assert!(safe::file_open(&c(&format!("{dir}no\\absent.txt")), PLAT_FILE_READ).is_null());
    assert_eq!(last_error(), 3);
    assert!(safe::remove_directory(&c(&dir)));
}

#[test]
fn create_new_fails_when_the_file_exists() {
    let dir = scratch("createnew");
    let file = c(&format!("{dir}file.txt"));
    assert_eq!(safe::file_create_new(&file), PlatFileResult::Ok);
    assert_eq!(safe::file_create_new(&file), PlatFileResult::Exists);
    assert!(safe::delete_file(&file));
    assert!(!safe::delete_file(&file));
    assert_eq!(last_error(), 2);
    assert!(safe::remove_directory(&c(&dir)));
}

#[test]
fn a_directory_is_not_opened_as_a_file() {
    let dir = scratch("opendir");
    assert!(safe::file_open(&c(dir.trim_end_matches('\\')), PLAT_FILE_READ).is_null());
    assert_eq!(last_error(), 5); // ERROR_ACCESS_DENIED
    assert!(safe::remove_directory(&c(&dir)));
}

#[test]
fn read_write_seek_truncate() {
    let dir = scratch("rw");
    let file = format!("{dir}data.bin");
    write_file(&file, b"Hello, Empire Earth");
    let f = safe::file_open(&c(&file), PLAT_FILE_READ | PLAT_FILE_WRITE);
    assert!(!f.is_null());
    assert_eq!(file_get_size(f), 19);
    let mut buffer = [0u8; 64];
    assert_eq!(file_read(f, &mut buffer[..5]), (true, 5));
    assert_eq!(&buffer[..5], b"Hello");
    assert_eq!(file_seek(f, 7, PLAT_SEEK_BEGIN), 7);
    let (ok, n) = file_read(f, &mut buffer);
    assert!(ok);
    assert_eq!(&buffer[..n as usize], b"Empire Earth");
    assert_eq!(file_read(f, &mut buffer), (true, 0)); // the end of the file
    assert_eq!(file_seek(f, -5, PLAT_SEEK_END), 14);
    assert_eq!(file_seek(f, 2, PLAT_SEEK_CURRENT), 16);
    assert_eq!(file_seek(f, -100, PLAT_SEEK_CURRENT), 0xFFFF_FFFF);
    assert_eq!(last_error(), 131); // ERROR_NEGATIVE_SEEK
    assert_eq!(file_seek(f, 5, PLAT_SEEK_BEGIN), 5);
    assert!(file_truncate(f));
    assert_eq!(file_get_size(f), 5);
    let time = file_get_write_time(f).unwrap();
    assert!(time > 116_444_736_000_000_000); // FILETIME after 1970
    assert!(file_close(f));
    assert!(safe::delete_file(&c(&file)));
    assert!(safe::remove_directory(&c(&dir)));
}

#[test]
fn other_openers_may_read_while_a_file_is_open_for_reading() {
    let dir = scratch("share");
    let file = format!("{dir}shared.txt");
    write_file(&file, b"abc");
    let reader = safe::file_open(&c(&file), PLAT_FILE_READ);
    assert!(!reader.is_null());
    let second = safe::file_open(&c(&file), PLAT_FILE_READ);
    assert!(!second.is_null(), "FILE_SHARE_READ");
    assert_eq!(read_all(second), b"abc");
    file_close(second);
    file_close(reader);
    safe::delete_file(&c(&file));
    safe::remove_directory(&c(&dir));
}

#[cfg(windows)]
#[test]
fn a_write_open_excludes_other_writers() {
    // FILE_SHARE_READ only: a second opener for writing is refused (POSIX has no such lock)
    let dir = scratch("sharew");
    let file = format!("{dir}shared.txt");
    write_file(&file, b"abc");
    let writer = safe::file_open(&c(&file), PLAT_FILE_WRITE);
    assert!(!writer.is_null());
    assert!(safe::file_open(&c(&file), PLAT_FILE_WRITE).is_null());
    assert_eq!(last_error(), 32); // ERROR_SHARING_VIOLATION
    file_close(writer);
    safe::delete_file(&c(&file));
    safe::remove_directory(&c(&dir));
}

#[test]
fn map_view_shows_the_file() {
    let dir = scratch("map");
    let file = format!("{dir}mapped.txt");
    write_file(&file, b"Hello");
    let f = safe::file_open(&c(&file), PLAT_FILE_READ);
    let (mapping, view) = file_map(f);
    assert!(!mapping.is_null());
    assert!(!view.is_null());
    assert_eq!(unsafe { std::slice::from_raw_parts(view.cast::<u8>(), 5) }, b"Hello");
    file_unmap(mapping, view);
    file_close(f);
    safe::delete_file(&c(&file));
    safe::remove_directory(&c(&dir));
}

#[test]
fn map_of_an_empty_file_fails() {
    let dir = scratch("mapempty");
    let file = c(&format!("{dir}empty.txt"));
    assert_eq!(safe::file_create_new(&file), PlatFileResult::Ok);
    let f = safe::file_open(&file, PLAT_FILE_READ);
    assert!(file_map(f).0.is_null());
    assert_eq!(last_error(), 1006); // ERROR_FILE_INVALID
    file_close(f);
    safe::delete_file(&file);
    safe::remove_directory(&c(&dir));
}

#[test]
fn copy_file_and_read_only_rules() {
    let dir = scratch("copy");
    let source = format!("{dir}a.txt");
    let copy = format!("{dir}b.txt");
    let (src_c, copy_c) = (c(&source), c(&copy));
    write_file(&source, b"content");
    assert!(safe::copy_file(&src_c, &copy_c, true));
    assert!(!safe::copy_file(&src_c, &copy_c, true));
    assert_eq!(last_error(), 80); // ERROR_FILE_EXISTS
    assert!(safe::copy_file(&src_c, &copy_c, false));
    let f = safe::file_open(&copy_c, PLAT_FILE_READ);
    assert_eq!(read_all(f), b"content");
    file_close(f);
    assert!(safe::path_set_attributes(&copy_c, PLAT_ATTR_READONLY));
    assert_ne!(safe::path_get_attributes(&copy_c) & PLAT_ATTR_READONLY, 0);
    assert!(!safe::delete_file(&copy_c)); // read-only
    assert_eq!(last_error(), 5);
    assert!(safe::path_set_attributes(&copy_c, PLAT_ATTR_NORMAL));
    assert_eq!(safe::path_get_attributes(&copy_c) & PLAT_ATTR_READONLY, 0);
    assert!(!safe::copy_file(&c(&format!("{dir}none.txt")), &copy_c, false));
    assert_eq!(last_error(), 2);
    safe::delete_file(&src_c);
    safe::delete_file(&copy_c);
    assert!(safe::remove_directory(&c(&dir)));
}

#[test]
fn directory_search() {
    let dir = scratch("find");
    for name in ["b.dat", "A.dat", "copy.txt"] {
        assert_eq!(safe::file_create_new(&c(&format!("{dir}{name}"))), PlatFileResult::Ok);
    }
    assert_eq!(safe::create_directory(&c(&format!("{dir}Sub"))), PlatFileResult::Ok);
    // NTFS's order: case-insensitive
    assert_eq!(find_names(&format!("{dir}*.*")), ["A.dat", "b.dat", "copy.txt", "Sub"]);
    assert_eq!(find_names(&format!("{dir}*.dat")), ["A.dat", "b.dat"]);
    // a plain name finds the entry itself
    let mut entry = PlatFindData { mName: [0; PLAT_MAX_PATH], mAttributes: 0 };
    let find = safe::find_first(&c(&format!("{dir}Sub")), &mut entry);
    assert!(!find.is_null());
    assert_eq!(c_text(&entry.mName), "Sub");
    assert_ne!(entry.mAttributes & PLAT_ATTR_DIRECTORY, 0);
    find_close(find);
    assert!(safe::find_first(&c(&format!("{dir}*.none")), &mut entry).is_null());
    for name in ["b.dat", "A.dat", "copy.txt"] {
        assert!(safe::delete_file(&c(&format!("{dir}{name}"))));
    }
    assert!(safe::remove_directory(&c(&format!("{dir}Sub"))));
    assert!(safe::remove_directory(&c(&dir)));
}

#[test]
fn find_next_reports_no_more_and_close_keeps_the_error() {
    let dir = scratch("findend");
    let only = c(&format!("{dir}only.txt"));
    assert_eq!(safe::file_create_new(&only), PlatFileResult::Ok);
    let mut entry = PlatFindData { mName: [0; PLAT_MAX_PATH], mAttributes: 0 };
    let find = safe::find_first(&only, &mut entry);
    assert!(!find.is_null());
    let result = find_next(find, &mut entry);
    assert_eq!(result, PlatFileResult::NoMore);
    assert_eq!(last_error(), 18); // ERROR_NO_MORE_FILES
    find_close(find);
    assert_eq!(last_error(), 18, "the failed find_next's error survives the close");
    safe::delete_file(&only);
    safe::remove_directory(&c(&dir));
}

#[test]
fn directory_not_empty() {
    let dir = scratch("notempty");
    let x = c(&format!("{dir}x"));
    assert_eq!(safe::file_create_new(&x), PlatFileResult::Ok);
    assert!(!safe::remove_directory(&c(&dir)));
    assert_eq!(last_error(), 145); // ERROR_DIR_NOT_EMPTY
    safe::delete_file(&x);
    assert!(safe::remove_directory(&c(&dir)));
}

#[test]
fn current_and_temp_directories_are_in_game_form() {
    let mut path = [0u8; PLAT_MAX_PATH];
    let n = safe::get_temp_directory(&mut path) as usize;
    assert!(n > 3);
    assert_eq!(path[1], b':');
    assert_eq!(path[n - 1], b'\\');
    let n = safe::get_current_directory(&mut path);
    assert!(n > 2);
    assert_eq!(path[1], b':');
    // too small: the size it needs
    let mut small = [0u8; 2];
    let needed = safe::get_current_directory(&mut small);
    assert_eq!(needed, n + 1);
}

#[test]
fn temp_file_has_the_prefix_and_exists() {
    let dir = scratch("tempfile");
    let mut path = [0u8; PLAT_MAX_PATH];
    assert!(safe::create_temp_file(&c(&dir), c"eeTest", &mut path));
    let name = c_text(&path);
    assert!(name.contains("eeT"), "{name}");
    assert!(name.ends_with(".TMP") || name.ends_with(".tmp"), "{name}");
    let path_c = CStr::from_bytes_until_nul(&path).unwrap();
    let attributes = safe::path_get_attributes(path_c);
    assert_ne!(attributes, PLAT_ATTR_INVALID);
    assert!(safe::delete_file(path_c));
    assert!(safe::remove_directory(&c(&dir)));
}

#[test]
fn fopen_text_mode_reads_crlf_as_lf() {
    // The contract on every system: Win32 through the CRT, POSIX through the filter.
    let dir = scratch("fopen");
    let file = format!("{dir}text.txt");
    write_file(&file, b"one\r\ntwo\r\n");
    let file_c = c(&file);
    unsafe {
        let stream: *mut libc::FILE = safe::fopen(&file_c, c"r").cast();
        assert!(!stream.is_null());
        let mut buffer = [0u8; 32];
        let n = libc::fread(buffer.as_mut_ptr().cast(), 1, 32, stream);
        assert_eq!(&buffer[..n], b"one\ntwo\n");
        assert_eq!(libc::fseek(stream, 0, libc::SEEK_SET), 0); // rewind
        let n = libc::fread(buffer.as_mut_ptr().cast(), 1, 4, stream);
        assert_eq!(&buffer[..n], b"one\n");
        // a partial read leaves stdio readahead; rewind and SEEK_END must still land
        assert_eq!(libc::fseek(stream, 0, libc::SEEK_SET), 0);
        let n = libc::fread(buffer.as_mut_ptr().cast(), 1, 2, stream);
        assert_eq!(&buffer[..n], b"on");
        // SEEK_END: POSIX's filtered buffer is the LF text (8 bytes); the Windows CRT's text mode reports the
        // file's own length, CR LF and all (10)
        assert_eq!(libc::fseek(stream, 0, libc::SEEK_END), 0);
        assert_eq!(libc::ftell(stream), if cfg!(windows) { 10 } else { 8 });
        assert_eq!(libc::fseek(stream, 0, libc::SEEK_SET), 0);
        let n = libc::fread(buffer.as_mut_ptr().cast(), 1, 32, stream);
        assert_eq!(&buffer[..n], b"one\ntwo\n");
        assert_eq!(libc::fclose(stream), 0);

        let stream: *mut libc::FILE = safe::fopen(&file_c, c"rb").cast();
        let n = libc::fread(buffer.as_mut_ptr().cast(), 1, 32, stream);
        assert_eq!(&buffer[..n], b"one\r\ntwo\r\n");
        libc::fclose(stream);
    }
    safe::delete_file(&file_c);
    safe::remove_directory(&c(&dir));
}

#[test]
fn fopen_of_a_missing_file_fails() {
    let dir = scratch("fopen2");
    assert!(safe::fopen(&c(&format!("{dir}absent")), c"r").is_null());
    safe::remove_directory(&c(&dir));
}

#[cfg(unix)]
#[test]
fn hidden_attribute_for_dot_files() {
    let dir = scratch("hidden");
    let file = c(&format!("{dir}.dotfile"));
    assert_eq!(safe::file_create_new(&file), PlatFileResult::Ok);
    assert_ne!(safe::path_get_attributes(&file) & PLAT_ATTR_HIDDEN, 0);
    safe::delete_file(&file);
    safe::remove_directory(&c(&dir));
}

#[cfg(unix)]
#[test]
fn file_times_are_filetime_units() {
    assert_eq!(super::imp::file_time(0, 0), 116_444_736_000_000_000);
    assert_eq!(super::imp::file_time(1, 500), 116_444_736_010_000_005);
}

#[cfg(unix)]
#[test]
fn null_handles_are_invalid() {
    let mut entry = PlatFindData { mName: [0; PLAT_MAX_PATH], mAttributes: 0 };
    assert!(!file_close(null_mut()));
    assert_eq!(last_error(), 6);
    assert_eq!(find_next(null_mut(), &mut entry), PlatFileResult::NativeError);
    assert_eq!(last_error(), 6);
    assert!(safe::find_first(c"", &mut entry).is_null());
    assert_eq!(last_error(), 2);
    find_close(null_mut());
}
