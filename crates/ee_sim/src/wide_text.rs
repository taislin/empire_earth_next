//! An owned `UWideString` value ([`WideText`]): the text a sim record keeps (a player's, civilization's and
//! statistics' names, an upgrade's name, the scenario elements' and manager's texts). It replaces the handle to a
//! heap `EeUWideString` the records held as an integer: the text is the record's own, `Send`, cloned and dropped with
//! it, and read or written only through the record.
//!
//! A text is unallocated (the C++'s NULL `UWideString` record: writes do nothing, reads are empty) or holds the
//! bytes up to their first NUL. The file form and the loaded text's conversion are `UWideString::Load` / `Save`'s
//! (ee_base ustring fileio.rs), through a temporary record.

use ee_base::fs::{FsFile, FsWrite};
use ee_base::plat_core::utf8;
use ee_base::ustring::{uwstring_load, uwstring_save, EeUWideString, EeUWideStringObj};

/// An owned `UWideString` value (None: unallocated).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct WideText(Option<Vec<u8>>);

/// `bytes` up to their first NUL.
fn until_nul(bytes: &[u8]) -> &[u8] {
    bytes.iter().position(|&b| b == 0).map_or(bytes, |n| &bytes[..n])
}

impl WideText {
    /// An unallocated text (writes do nothing).
    pub const fn null() -> Self {
        Self(None)
    }

    /// `UWideString()`: allocated and empty.
    pub fn new() -> Self {
        Self(Some(Vec::new()))
    }

    /// `UWideString(text)`: `bytes` up to their first NUL.
    pub fn from_bytes(bytes: &[u8]) -> Self {
        Self(Some(until_nul(bytes).to_vec()))
    }

    /// Whether the text is unallocated.
    pub fn is_null(&self) -> bool {
        self.0.is_none()
    }

    /// The text's bytes (none for an unallocated one).
    pub fn bytes(&self) -> &[u8] {
        self.0.as_deref().unwrap_or(&[])
    }

    /// The text's bytes, copied.
    pub fn bytes_vec(&self) -> Vec<u8> {
        self.bytes().to_vec()
    }

    /// `GetLength()`: the characters.
    pub fn length(&self) -> u32 {
        utf8::char_len(self.bytes()) as u32
    }

    /// `GetChecksum()`: the first `length` bytes (one per character) weighted by their place, times the length.
    pub fn checksum(&self) -> u32 {
        let length = self.length();
        let sum = self.bytes()[..length as usize]
            .iter()
            .zip(2u32..)
            .fold(0u32, |sum, (&byte, weight)| sum.wrapping_add((byte as i8 as i32 as u32).wrapping_mul(weight)));
        length.wrapping_mul(sum)
    }

    /// `operator=(const char*)`: `bytes` up to their first NUL (nothing for an unallocated text).
    pub fn assign_bytes(&mut self, bytes: &[u8]) {
        if let Some(text) = &mut self.0 {
            text.clear();
            text.extend_from_slice(until_nul(bytes));
        }
    }

    /// `operator=(const char*)` from a Rust `&str`.
    pub fn assign_str(&mut self, text: &str) {
        self.assign_bytes(text.as_bytes());
    }

    /// `operator=(const UWideString&)` (nothing when either is unallocated).
    pub fn assign(&mut self, src: &WideText) {
        if let Some(from) = &src.0 {
            self.assign_bytes(from);
        }
    }

    /// `Clear()`: empty, still allocated.
    pub fn clear(&mut self) {
        if let Some(text) = &mut self.0 {
            text.clear();
        }
    }

    /// A new `UWideString` record holding a copy of the text (an unallocated text gives a NULL one), for the
    /// interfaces that still take one; the caller owns it and frees it.
    pub fn to_obj(&self) -> EeUWideStringObj {
        match &self.0 {
            Some(text) => EeUWideStringObj::from_bytes(text),
            None => EeUWideStringObj::null(),
        }
    }

    /// `UWideString::Load(file)`: the byte size, then the bytes (converted as a loaded string is); on a failure the
    /// text is emptied. Nothing is read into an unallocated text (0).
    pub fn load(&mut self, file: &mut dyn FsFile) -> i32 {
        let Some(text) = &mut self.0 else { return 0 };
        let mut record = EeUWideString::new();
        let result = uwstring_load(&mut record, file);
        text.clear();
        text.extend_from_slice(record.as_bytes());
        record.free_buffer();
        result
    }

    /// `UWideString::Save(file)`: the byte size, then the bytes. Nothing is written for an unallocated text (0).
    pub fn save(&self, file: &mut dyn FsWrite) -> i32 {
        let Some(text) = &self.0 else { return 0 };
        let mut record = EeUWideString::from_bytes(text);
        let result = uwstring_save(&record, file);
        record.free_buffer();
        result
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_unallocated_text_ignores_writes() {
        let mut t = WideText::null();
        t.assign_bytes(b"abc");
        assert!(t.is_null() && t.bytes().is_empty() && t.length() == 0);
        let mut u = WideText::new();
        u.assign(&t);
        assert!(!u.is_null() && u.bytes().is_empty());
    }

    #[test]
    fn writes_stop_at_the_first_nul_and_count_characters() {
        let mut t = WideText::from_bytes(b"ab\0cd");
        assert_eq!(t.bytes(), b"ab");
        t.assign_str("h\u{e9}llo");
        assert_eq!((t.bytes().len(), t.length()), (6, 5));
        let copy = t.clone();
        t.clear();
        assert!(t.bytes().is_empty() && !t.is_null());
        assert_eq!(copy.bytes(), "h\u{e9}llo".as_bytes());
    }

    #[test]
    fn the_checksum_is_the_records() {
        for text in [&b""[..], b"Player 1", "h\u{e9}llo".as_bytes(), b"\xff\x80"] {
            let mut record = EeUWideString::from_bytes(text);
            assert_eq!(WideText::from_bytes(text).checksum(), record.checksum(), "{text:?}");
            record.free_buffer();
        }
    }

    #[test]
    fn a_saved_text_loads_back() {
        let mut file = ee_base::fs::EeFsMemFile::new(64, true, 1);
        assert_eq!(WideText::from_bytes(b"Start").save(&mut file), 0);
        file.set_position(0, 0);
        let mut back = WideText::new();
        assert_eq!(back.load(&mut file), 0);
        assert_eq!(back.bytes(), b"Start");
    }
}
