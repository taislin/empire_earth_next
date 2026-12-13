//! The C++ `UWideString`s the messages' bodies build and read (lle/UWideString.h: one pointer to the Rust record,
//! ee_base ustring): what were EEMessage.cpp's string cases (StrNew1K, StrLength, the formats and appends, the chat
//! texts) and the chat log's lines (`gUserInterface->AddChatLogEntry`, ee/EEUserInterface.h: a 0x418 post of a Rust
//! chat entry). Game core round 24.

use std::cell::Cell;
use std::ffi::CString;

use ee_base::ustring::{EeUWideString, EeUWideStringObj};

use super::P;

/// Only the legacy string operations below resolve game record addresses.
/// Their results are copies. Never lend a reference past a string operation.
fn with_handle<R>(s: P, edit: impl FnOnce(&mut EeUWideStringObj) -> R) -> R {
    edit(super::records::at_head_mut(s, 0))
}

/// The record of a live C++ `UWideString` at `s` (its one member).
fn state(s: P) -> *mut EeUWideString {
    with_handle(s, |value| value.rec)
}

/// `s.GetLength()` (characters).
pub(crate) fn len(s: P) -> i64 {
    with_handle(s, |value| i64::from(value.length()))
}

/// `(const char*)s`'s bytes up to the terminator.
pub(crate) fn bytes(s: P) -> Vec<u8> {
    with_handle(s, |value| value.bytes().to_vec())
}

/// File operations borrow only the string being serialized. A missing
/// string cannot supply a writable record for a saved game.
pub(super) fn load(s: P, file: &mut ee_base::fs::CppFile) -> i32 {
    with_handle(s, |value| match value.as_record_mut() {
        Some(record) => ee_base::ustring::uwstring_load(record, file),
        None => ee_base::fs::status::FAILED,
    })
}

pub(super) fn save(s: P, file: &mut ee_base::fs::CppFile) -> i32 {
    with_handle(s, |value| match value.as_record() {
        Some(record) => ee_base::ustring::uwstring_save(record, file),
        None => ee_base::fs::status::FAILED,
    })
}

/// Preserve the null/empty distinction and retain the text over game callbacks.
pub(crate) fn c_string(s: P) -> Option<CString> {
    if s == 0 {
        return None;
    }
    with_handle(s, |value| (!value.string().is_null()).then(|| value.as_cstr().to_owned()))
}

pub(crate) fn indexed_bytes(s: P, first: u32, last: u32) -> Vec<u8> {
    with_handle(s, |value| {
        let Some(record) = value.as_record() else { return Vec::new() };
        let mut sub = record.indexed_substring(first, last);
        let bytes = sub.as_bytes().to_vec();
        sub.free_buffer();
        bytes
    })
}

pub(crate) fn ensure(s: P) {
    with_handle(s, |value| {
        if value.rec.is_null() {
            *value = EeUWideStringObj::new();
        }
    });
}

/// `s = text` (the text cut at its first NUL).
pub(crate) fn assign(s: P, text: &[u8]) {
    with_handle(s, |value| value.assign_bytes(text))
}

/// `s = other` (two live strings).
pub(crate) fn assign_from(s: P, other: P) {
    if s != other {
        let source = EeUWideStringObj { rec: state(other) };
        with_handle(s, |value| value.assign(&source));
    }
}

/// `s += text`.
pub(crate) fn append(s: P, text: &[u8]) {
    with_handle(s, |value| value.append_bytes(text))
}

/// `gResource->GetString(id, s)` (lle/UResourceFile.h): the string, or `s` left as it was and a native error.
pub(crate) fn resource(s: P, id: i64) -> i64 {
    match ee_base::util::strings::resource_string_for_get(id as u16) {
        Some(text) => {
            let bytes = text.strip_suffix(b"\0").unwrap_or(&text);
            assign(s, bytes);
            ee_base::lle_enums::ESError::kErrorOK as i64
        }
        None => {
            ee_base::error::ee_error_record_native(1814);
            ee_base::lle_enums::ESError::kErrorNativeError as i64
        }
    }
}

/// A `UWideString` Rust made (`new UWideString` / `UWideString(characters)`), deleted when it goes; `.0` is the C++
/// object's address (a `UWideString*`, a boxed handle, so it stays put).
pub(crate) struct WStr(pub P, Box<Cell<EeUWideStringObj>>);

impl WStr {
    fn of(obj: EeUWideStringObj) -> WStr {
        let owner = Box::new(Cell::new(obj));
        WStr(owner.as_ptr() as P, owner)
    }
    /// `UWideString()`.
    pub(crate) fn new() -> WStr {
        WStr::of(EeUWideStringObj::new())
    }
    /// `UWideString(text)` (the text cut at its first NUL).
    pub(crate) fn from_text(text: &[u8]) -> WStr {
        WStr::of(EeUWideStringObj::from_bytes(text))
    }
    /// `UWideString(characters)` (capacity for that many characters).
    pub(crate) fn with_characters(characters: u32) -> WStr {
        WStr::of(EeUWideStringObj::with_characters(characters))
    }
}

impl Drop for WStr {
    fn drop(&mut self) {
        free_wide(self.1.get_mut());
    }
}

/// The narrow C++ `UString`s (lle/UString.h: one pointer to the Rust record, ee_base ustring), as the wide ones
/// above (game core 24, fork E: were EEGameLog.cpp's `EpNarrow*` cases).
pub(crate) mod narrow {
    use ee_base::ustring::{EeUString, EeUStringObj};

    use super::P;

    fn with_handle<R>(s: P, edit: impl FnOnce(&mut EeUStringObj) -> R) -> R {
        edit(super::super::records::at_head_mut(s, 0))
    }

    pub(crate) fn assign_record(s: P, source: &EeUString) {
        with_handle(s, |value| {
            if let Some(dest) = value.as_record_mut() {
                dest.assign_from(source);
            }
        });
    }

    pub(crate) fn copy_to(s: P, destination: &mut EeUStringObj) {
        with_handle(s, |value| destination.assign(value));
    }

    pub(crate) fn ensure(s: P) {
        with_handle(s, |value| {
            if value.rec.is_null() {
                *value = EeUStringObj::new();
            }
        });
    }

    /// The record of a live C++ `UString` at `s` (its one member).
    fn state(s: P) -> *mut EeUString {
        with_handle(s, |value| value.rec)
    }

    /// `(const char*)s`'s bytes up to the terminator.
    pub(crate) fn bytes(s: P) -> Vec<u8> {
        with_handle(s, |value| value.bytes().to_vec())
    }

    /// `s = text` (the text cut at its first NUL).
    pub(crate) fn assign(s: P, text: &[u8]) {
        with_handle(s, |value| value.assign_bytes(text))
    }

    /// `s = other` (two live strings: the other's capacity too).
    pub(crate) fn assign_from(s: P, other: P) {
        if s != other {
            let source = EeUStringObj { rec: state(other) };
            with_handle(s, |value| value.assign(&source));
        }
    }

    /// A `UString` Rust made (`UString()`: empty, the default capacity), deleted when it goes; `.0` is the C++
    /// object's address (a boxed handle).
    pub(crate) struct NStr(pub P, Box<super::Cell<EeUStringObj>>);

    impl NStr {
        pub(crate) fn new() -> NStr {
            let owner = Box::new(super::Cell::new(EeUStringObj::new()));
            NStr(owner.as_ptr() as P, owner)
        }
    }

    impl Drop for NStr {
        fn drop(&mut self) {
            super::free_narrow(self.1.get_mut());
        }
    }

    /// `ToUpper`: the string in upper case.
    pub(crate) fn upper(s: P) {
        with_handle(s, |value| value.change_case(true))
    }
}

/// The chat log's display time (`gWorldTable.GetLongValue(kWorldChatLogDisplayTime)`).
pub(crate) fn chat_time() -> u32 {
    ee_data::tables::ee_data_world_entry(ee_data::world_constants::EEWorldConstant::kWorldChatLogDisplayTime as u32)
        .mLongValue as u32
}

/// `gUserInterface->AddChatLogEntry(colour, name, text, time, kind)` (a 0x418 post of a new chat entry; nothing
/// without the UI object).
pub(crate) fn add_chat_line(colour: [f32; 3], name: &[u8], text: &[u8], time: u32, kind: u32) {
    #[cfg(test)]
    let _ = (colour, name, text, time, kind);
    #[cfg(not(test))]
    crate::screens::chat_log_ffi::post(colour, name, text, time, kind);
}

/// `gUserInterface->AddChatLogEntry(text, kind)`: a white " > " line shown three times the usual time (the kind is
/// not used: always 2).
pub(crate) fn add_chat(text: P) {
    add_chat_line([1.0, 1.0, 1.0], b" > ", &bytes(text), chat_time().wrapping_mul(3), 2);
}

/// `gUserInterface->AddChatLogEntry(UWideString(text), kind)` (as [`add_chat`]).
pub(crate) fn add_chat_text(text: &[u8]) {
    add_chat_line([1.0, 1.0, 1.0], b" > ", text, chat_time().wrapping_mul(3), 2);
}

/// `AddChatLogEntry(GEColor(1, 1, 1), name, text, the display time * 2, 0)`: a game line in white.
pub(crate) fn add_chat_game_line(text: P, name: P) {
    add_chat_line([1.0, 1.0, 1.0], &bytes(name), &bytes(text), chat_time().wrapping_mul(2), 0);
}

/// `AddChatLogEntry(pl->mColor, pl->mName, text, the display time, 0)`: a player's line.
pub(crate) fn add_chat_player_line(pl: P, text: &[u8]) {
    add_chat_line(super::pcolor(pl), &super::player_name(pl), text, chat_time(), 0);
}

enum FreeStr<'a> {
    Wide(&'a mut EeUWideStringObj),
    Narrow(&'a mut ee_base::ustring::EeUStringObj),
}

fn free_str(s: FreeStr<'_>) {
    // SAFETY: caller owns the string and drops it once
    unsafe {
        match s {
            FreeStr::Wide(w) => w.free(),
            FreeStr::Narrow(n) => n.free(),
        }
    }
}

/// Frees an owned `EeUWideStringObj`.
pub(crate) fn free_wide(s: &mut EeUWideStringObj) {
    free_str(FreeStr::Wide(s));
}

/// Frees an owned `EeUStringObj`.
pub(crate) fn free_narrow(s: &mut ee_base::ustring::EeUStringObj) {
    free_str(FreeStr::Narrow(s));
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn unallocated_records_fail_before_file_access() {
        assert_eq!(c_string(0), None);
        let mut empty = EeUWideStringObj::null();
        let address = std::ptr::from_mut(&mut empty) as P;
        let mut file = ee_base::fs::CppFile(std::ptr::null_mut());
        assert_eq!(load(address, &mut file), ee_base::fs::status::FAILED);
        assert_eq!(save(address, &mut file), ee_base::fs::status::FAILED);
    }

    #[test]
    fn self_assignment_preserves_handles_and_snapshots_outlive_the_owner() {
        let copy = {
            let s = WStr::from_text(b"Wide");
            let address = s.0;
            let record = state(address);
            let moved = s;
            assert_eq!(moved.0, address);
            assign_from(moved.0, moved.0);
            let saved = c_string(moved.0).unwrap();
            assign(moved.0, b"new");
            assert_eq!(state(moved.0), record);
            saved
        };
        assert_eq!(copy.as_bytes(), b"Wide");
        let narrow = narrow::NStr::new();
        narrow::assign(narrow.0, b"retained");
        narrow::assign_from(narrow.0, narrow.0);
        assert_eq!(narrow::bytes(narrow.0), b"retained");
    }

    #[test]
    fn copying_a_narrow_record_preserves_the_source_capacity() {
        let destination = narrow::NStr::new();
        let mut source = ee_base::ustring::OwnedUString::with_capacity(1024);
        source.assign_bytes(b"test");
        narrow::assign_record(destination.0, source.as_record().unwrap());
        let mut copy = ee_base::ustring::OwnedUString::from_bytes(b"");
        narrow::copy_to(destination.0, &mut copy);
        assert_eq!(copy.bytes(), b"test");
        assert!(copy.capacity() >= source.capacity());
    }

    #[test]
    fn a_rust_made_string_is_a_cpp_handle() {
        let s = WStr::new();
        assign(s.0, b"Loading");
        append(s.0, b" x");
        assert_eq!(bytes(s.0), b"Loading x");
        assert_eq!(len(s.0), 9);
        let t = WStr::with_characters(0x400);
        assign_from(t.0, s.0);
        assert_eq!(bytes(t.0), b"Loading x");
    }
}
