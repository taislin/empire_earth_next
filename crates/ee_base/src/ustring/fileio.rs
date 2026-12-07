//! `UString::Load`/`Save` and `UWideString::Load`/`Save` (the inline bodies of `include/lle/FSFile.h`): a 32-bit
//! length and the text, through the C++ `FSFile`'s calls ([`CppFile`]; any [`FsFile`] in the tests).

use std::ffi::c_void;

use super::{EeUString, EeUWideString};
use crate::fs::status::{FAILED, OK};
use crate::fs::{CppFile, FsFile, FsWrite};

/// `UString::Load(inFile)`: the stored length, then the text; on a failure the string is emptied.
pub fn ustring_load(s: &mut EeUString, file: &mut dyn FsFile) -> i32 {
    let mut stored: u32 = 0;
    let mut result = file.read_u32(&mut stored);
    let length = stored;
    if result == OK && length != 0 {
        let buffer = s.load_buffer(length);
        let (status, read) = file.read_text(buffer);
        result = status;
        if result == OK && read as u32 != length {
            result = FAILED;
        }
    }
    s.load_end(result == OK && length != 0, length);
    result
}

/// `UString::Save(inFile)`: the length with the terminator, then the text and its terminator.
pub fn ustring_save(s: &EeUString, file: &mut dyn FsWrite) -> i32 {
    let length = s.length.wrapping_add(1);
    let result = file.write_u32(length);
    if result != OK {
        return result;
    }
    let bytes = if s.string.is_null() { &[0u8][..] } else { &s.buf()[..length as usize] };
    let (result, written) = file.write_text(bytes);
    if result == OK && (written as u32) < length {
        return FAILED;
    }
    result
}

/// `UWideString::Load(inFile)`: the byte size, then the bytes; on a failure the string is cleared.
pub fn uwstring_load(s: &mut EeUWideString, file: &mut dyn FsFile) -> i32 {
    let mut stored: u32 = 0;
    let mut result = file.read_u32(&mut stored);
    let size = stored;
    if result == OK {
        let buffer = s.load_buffer(size);
        let (status, read) = file.read_text(buffer);
        result = status;
        if result == OK {
            s.load_end(size);
            if read as u32 != size {
                result = FAILED;
            }
        }
    }
    if result != OK {
        s.clear();
    }
    result
}

/// `UWideString::Save(inFile)`: the byte size (without the terminator's), then the bytes.
pub fn uwstring_save(s: &EeUWideString, file: &mut dyn FsWrite) -> i32 {
    let size = s.bytes_to_save().wrapping_sub(4);
    let result = file.write_u32(size);
    if result != OK {
        return result;
    }
    let bytes = if s.string.is_null() { &[0u8][..] } else { &s.buf()[..size as usize] };
    let (result, written) = file.write_text(bytes);
    if result == OK && (written as u32) < size {
        return FAILED;
    }
    result
}

/// `UString::Load(FSFile&)` on the C++ file `file`.
///
/// # Safety
/// `s` is a live record; `file` a live C++ `FSFile`.
pub unsafe fn ee_ustring_load_file(s: *mut EeUString, file: *mut c_void) -> i32 {
    ustring_load(&mut *s, &mut CppFile(file))
}

/// `UString::Save(FSFile&)` on the C++ file `file`.
///
/// # Safety
/// As [`ee_ustring_load_file`].
pub unsafe fn ee_ustring_save_file(s: *const EeUString, file: *mut c_void) -> i32 {
    ustring_save(&*s, &mut CppFile(file))
}

/// `UWideString::Load(FSFile&)` on the C++ file `file`.
///
/// # Safety
/// `s` is a live record; `file` a live C++ `FSFile`.
pub unsafe fn ee_uwstring_load_file(s: *mut EeUWideString, file: *mut c_void) -> i32 {
    uwstring_load(&mut *s, &mut CppFile(file))
}

/// `UWideString::Save(FSFile&)` on the C++ file `file`.
///
/// # Safety
/// As [`ee_uwstring_load_file`].
pub unsafe fn ee_uwstring_save_file(s: *const EeUWideString, file: *mut c_void) -> i32 {
    uwstring_save(&*s, &mut CppFile(file))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fs::cppfile::tests::with_file;

    #[test]
    fn a_ustring_saves_and_loads_its_length_and_text() {
        let _g = crate::ustring::GOLDEN_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let mut s = EeUString::from_str_bytes("abc");
        let (r, m) = with_file(&[], |mut f| ustring_save(&s, &mut f));
        assert_eq!(r, 0);
        assert_eq!(m.data, [4, 0, 0, 0, b'a', b'b', b'c', 0]);
        assert_eq!(m.log, ["write_u32 4", "write_text 4"]);
        let mut t = EeUString::from_str_bytes("");
        let (r, m) = with_file(&m.data, |mut f| ustring_load(&mut t, &mut f));
        assert_eq!((r, t.length), (0, 3));
        assert_eq!(m.log, ["read_u32", "read_text 4"]);
        // a short text fails and empties the string
        let (r, _) = with_file(&[9, 0, 0, 0, b'x'], |mut f| ustring_load(&mut t, &mut f));
        assert_eq!((r, t.length), (FAILED, 0));
        // an empty file: the length's read fails
        let (r, m) = with_file(&[], |mut f| ustring_load(&mut t, &mut f));
        assert_eq!((r, t.length, m.log.len()), (0x12, 0, 1));
        s.free_buffer();
        t.free_buffer();
    }

    #[test]
    fn a_wide_string_saves_and_loads_its_bytes() {
        let _g = crate::ustring::GOLDEN_LOCK.lock().unwrap_or_else(|e| e.into_inner());
        let mut s = EeUWideString::from_str_bytes("hello");
        let (r, m) = with_file(&[], |mut f| uwstring_save(&s, &mut f));
        assert_eq!(r, 0);
        assert_eq!(&m.data[..4], &(m.data.len() as u32 - 4).to_le_bytes());
        assert_eq!(m.log.len(), 2);
        let mut t = EeUWideString::from_str_bytes("");
        let (r, _) = with_file(&m.data, |mut f| uwstring_load(&mut t, &mut f));
        assert_eq!((r, t.length), (0, 5));
        let (r, _) = with_file(&[9, 0, 0, 0, b'x'], |mut f| uwstring_load(&mut t, &mut f));
        assert_eq!((r, t.length), (FAILED, 0));
        s.free_buffer();
        t.free_buffer();
    }
}
