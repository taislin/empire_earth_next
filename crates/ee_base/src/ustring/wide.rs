//! `UWideString`'s storage and members (LLE lane round 4): the record the class holds by value (`EeUWideString`:
//! the buffer, its byte length, its character length and its capacity, the original's four members in their
//! order) and every member's work on it, on UTF-8 multibyte operations (`plat_core::utf8`, decision D6).
//!
//! The buffer is zero-filled and sized by the capacity, and a replaced buffer is freed after any copy that may
//! read it. The original's quirks stay: `operator=` and `CopyString` shrink a much larger buffer to whole
//! default-sized blocks, `operator+=` tests against the free space plus 2, `GetIndexedSubstring` truncates its
//! result without measuring it again (its lengths are the whole tail's), `Import` measures the input's characters.

use std::borrow::Cow;
use std::ffi::{c_char, CStr};
use std::ptr;
use std::sync::atomic::{AtomicUsize, Ordering};

use crate::plat_core::utf8;
use crate::ustring::record::{allocate, allocate_bytes, c_len, convert_loaded, release, text};

/// A `UWideString`'s state, Rust-owned behind the C++ class's pointer ([`crate::ustring::EeUWideStringObj`]);
/// opaque to C++.
#[derive(Debug)]
pub struct EeUWideString {
    /// The buffer (`mString`): `capacity` bytes, at least 1.
    pub string: *mut c_char,
    /// The bytes of the characters (`mByteLength`, `GetTCHARLength`).
    pub byte_length: u32,
    /// The characters (`mLength`, `GetLength`).
    pub length: u32,
    /// The bytes allocated (`mCapacity`).
    pub capacity: u32,
}

/// `UWideString::sDefaultAllocationLength` (256): the default capacity and the block a shrink rounds to.
static DEFAULT_ALLOCATION: AtomicUsize = AtomicUsize::new(256);

fn default_allocation() -> u32 {
    DEFAULT_ALLOCATION.load(Ordering::Relaxed) as u32
}

fn mbslen(bytes: &[u8]) -> u32 {
    utf8::char_len(bytes) as u32
}

fn nbcnt(bytes: &[u8], characters: u32) -> u32 {
    utf8::bytes_of_chars(bytes, characters as usize) as u32
}

/// `_mbsncpy`: copies the first `characters` characters of `src` into `dst`, padding with NULs up to `characters` bytes.
fn mbsncpy(dst: &mut [u8], src: &[u8], characters: usize) {
    let n = utf8::bytes_of_chars(src, characters);
    dst[..n].copy_from_slice(&src[..n]);
    if n < characters {
        dst[n..characters].fill(0);
    }
}

impl Default for EeUWideString {
    fn default() -> Self {
        Self::new()
    }
}

impl EeUWideString {
    /// `UWideString()`: empty, the default capacity.
    pub fn new() -> Self {
        let capacity = default_allocation();
        Self { string: allocate(capacity), byte_length: 0, length: 0, capacity }
    }

    /// `UWideString(unsigned long)`: empty, room for `characters` characters of two bytes and the terminator.
    pub fn with_characters(characters: u32) -> Self {
        let capacity = characters.wrapping_mul(2).wrapping_add(2);
        Self { string: allocate(capacity), byte_length: 0, length: 0, capacity }
    }

    /// `UWideString(const char*)`: room for two bytes a character and the terminator, or the bytes and the terminator
    /// when they need more (port, decision D6).
    pub fn from_bytes(source: &[u8]) -> Self {
        let src = &source[..c_len(source)];
        let length = mbslen(src);
        let byte_length = nbcnt(src, length);
        let mut capacity = length.wrapping_mul(2).wrapping_add(2);
        if capacity < byte_length + 1 {
            capacity = byte_length + 1;
        }
        let mut s = Self { string: allocate(capacity), byte_length, length, capacity };
        let buf = s.buf_mut();
        buf[..src.len()].copy_from_slice(src);
        buf[src.len()] = 0;
        s
    }

    /// `UWideString` from a Rust `&str`.
    pub fn from_str_bytes(source: &str) -> Self {
        Self::from_bytes(source.as_bytes())
    }

    /// `UWideString(const UWideString&)`: the source's lengths and capacity, its text.
    pub fn clone_record(&self) -> Self {
        let mut s = Self {
            string: allocate(self.capacity),
            byte_length: self.byte_length,
            length: self.length,
            capacity: self.capacity,
        };
        let src = self.as_bytes();
        let n = (src.len() + 1).min((self.capacity as usize).max(1));
        s.buf_mut()[..n].copy_from_slice(&self.buf()[..n]);
        s
    }

    /// The full allocated buffer (`capacity.max(1)` bytes, or empty if null).
    pub(crate) fn buf(&self) -> &[u8] {
        if self.string.is_null() {
            &[]
        } else {
            // SAFETY: a live EeUWideString's buffer has `capacity.max(1)` bytes.
            unsafe { std::slice::from_raw_parts(self.string.cast::<u8>(), (self.capacity as usize).max(1)) }
        }
    }

    /// Mutable view of the full allocated buffer (`capacity.max(1)` bytes, or empty if null).
    pub(crate) fn buf_mut(&mut self) -> &mut [u8] {
        if self.string.is_null() {
            &mut []
        } else {
            // SAFETY: a live EeUWideString's buffer has `capacity.max(1)` exclusively owned bytes.
            unsafe { std::slice::from_raw_parts_mut(self.string.cast::<u8>(), (self.capacity as usize).max(1)) }
        }
    }

    /// Replaces the buffer with `(fresh, new_capacity)` and frees the previous buffer.
    fn replace_buf(&mut self, fresh: *mut c_char, new_capacity: u32) {
        let (old_ptr, old_cap) = (self.string, self.capacity);
        self.string = fresh;
        self.capacity = new_capacity;
        // SAFETY: `old_ptr` was allocated by `allocate`/`allocate_bytes` with `old_cap`.
        unsafe { release(old_ptr, old_cap) };
    }

    /// Frees the buffer and nulls `self.string`.
    pub fn free_buffer(&mut self) {
        self.replace_buf(ptr::null_mut(), self.capacity);
    }

    /// The bytes up to the first NUL terminator.
    pub fn as_bytes(&self) -> &[u8] {
        let b = self.buf();
        &b[..c_len(b)]
    }

    /// CStr view of the text up to the first NUL terminator (empty if null).
    pub fn as_cstr(&self) -> &CStr {
        CStr::from_bytes_until_nul(self.buf()).unwrap_or(c"")
    }

    /// Lossy UTF-8 view of the text up to the first NUL terminator.
    pub fn as_str_lossy(&self) -> Cow<'_, str> {
        String::from_utf8_lossy(self.as_bytes())
    }

    /// The lengths of what the buffer holds now.
    fn measure(&mut self) {
        let b = self.as_bytes();
        let len = mbslen(b);
        let byte_len = nbcnt(b, len);
        self.length = len;
        self.byte_length = byte_len;
    }

    /// `Clear`: empty, the buffer kept.
    pub fn clear(&mut self) {
        if !self.string.is_null() {
            self.buf_mut()[0] = 0;
        }
        self.length = 0;
        self.byte_length = 0;
    }

    /// `Reallocate`: an empty buffer of `size + 1` bytes.
    pub fn reallocate(&mut self, size: u32) {
        let new_cap = size.wrapping_add(1);
        self.replace_buf(allocate(new_cap), new_cap);
        self.length = 0;
        self.byte_length = 0;
    }

    /// Fits the buffer for `size` bytes, as `operator=` and `CopyString` size it.
    fn fit(&mut self, size: u32) {
        if size == self.capacity {
            return;
        }
        let new_cap = if size > self.capacity {
            size
        } else {
            let d = default_allocation();
            let blocks = (size.wrapping_sub(1)) / d + 1;
            if (((self.capacity.wrapping_sub(1) / d).wrapping_sub(blocks).wrapping_add(1)) as i32) <= 0 {
                return;
            }
            d.wrapping_mul(blocks)
        };
        self.replace_buf(allocate(new_cap), new_cap);
    }

    /// `operator=(const UWideString&)`.
    pub fn assign_from(&mut self, source: &EeUWideString) {
        if source.length == 0 {
            self.clear();
            return;
        }
        self.fit(source.capacity);
        if !source.string.is_null() {
            let src = source.as_bytes();
            let buf = self.buf_mut();
            buf[..src.len()].copy_from_slice(src);
            buf[src.len()] = 0;
        }
        self.measure();
    }

    /// `operator=(const char*)` from a byte slice (up to its first NUL).
    pub fn assign_bytes(&mut self, source: &[u8]) {
        let src = &source[..c_len(source)];
        self.fit(nbcnt(src, mbslen(src)) + 2);
        let buf = self.buf_mut();
        buf[..src.len()].copy_from_slice(src);
        buf[src.len()] = 0;
        self.measure();
    }

    /// `operator=(const char*)` from a Rust `&str`.
    pub fn assign_str(&mut self, source: &str) {
        self.assign_bytes(source.as_bytes());
    }

    fn copy_characters(&mut self, src: &[u8], count: u32) {
        let buf = self.buf_mut();
        mbsncpy(buf, src, count as usize);
        let cut = utf8::bytes_of_chars(&buf[..c_len(buf)], count as usize);
        buf[cut] = 0;
        self.measure();
    }

    /// `CopyString(const UWideString&, count)`.
    pub fn copy_from(&mut self, source: &EeUWideString, count: u32) {
        if source.length == 0 {
            self.clear();
            return;
        }
        self.fit(source.capacity);
        self.copy_characters(source.as_bytes(), count);
    }

    /// `CopyString(const char*, count)`.
    pub fn copy_bytes(&mut self, source: &[u8], count: u32) {
        let src = &source[..c_len(source)];
        self.fit(nbcnt(src, count) + 1);
        self.copy_characters(src, count);
    }

    /// `operator+=`: appends `source` bytes.
    pub fn append_bytes(&mut self, source: &[u8]) {
        let src = &source[..c_len(source)];
        let cur_bytes = self.as_bytes();
        let cur_len = cur_bytes.len();
        let cur_nb = nbcnt(cur_bytes, mbslen(cur_bytes));
        let added = nbcnt(src, mbslen(src));
        let size = cur_nb + added + 2;
        if size < self.capacity.wrapping_sub(cur_nb).wrapping_add(2) {
            let buf = self.buf_mut();
            buf[cur_len..cur_len + src.len()].copy_from_slice(src);
            buf[cur_len + src.len()] = 0;
        } else {
            let mut v = vec![0u8; (size as usize).max(1)];
            v[..cur_len].copy_from_slice(cur_bytes);
            v[cur_len..cur_len + src.len()].copy_from_slice(src);
            v[cur_len + src.len()] = 0;
            let fresh = Box::into_raw(v.into_boxed_slice()).cast();
            self.replace_buf(fresh, size);
        }
        self.measure();
    }

    /// `operator+=` from a Rust `&str`.
    pub fn append_str(&mut self, source: &str) {
        self.append_bytes(source.as_bytes());
    }

    /// `InsertString`: inserts `source` at character `position`, keeping the old tail unless `replace`.
    pub fn insert_bytes(&mut self, source: &[u8], position: u32, replace: bool) {
        let src = &source[..c_len(source)];
        let this = self.as_bytes();
        let added = nbcnt(src, mbslen(src));
        let cur_nb = nbcnt(this, mbslen(this));
        let size = if replace { nbcnt(this, position) + added + 2 } else { cur_nb + added + 2 };
        let available = self.capacity.wrapping_sub(cur_nb).wrapping_add(2);
        let new_cap = if size > available || size > self.capacity { size } else { self.capacity };
        let mut fresh = vec![0u8; (new_cap as usize).max(1)];
        mbsncpy(&mut fresh, this, position as usize);
        let insert_at = utf8::bytes_of_chars(&fresh[..c_len(&fresh)], position as usize);
        fresh[insert_at..insert_at + src.len()].copy_from_slice(src);
        let after_src = insert_at + src.len();
        fresh[after_src] = 0;
        if !replace {
            let tail_off = utf8::bytes_of_chars(this, position as usize);
            let tail = &this[tail_off..];
            fresh[after_src..after_src + tail.len()].copy_from_slice(tail);
            fresh[after_src + tail.len()] = 0;
        }
        let fresh_ptr = Box::into_raw(fresh.into_boxed_slice()).cast();
        self.replace_buf(fresh_ptr, new_cap);
        self.measure();
    }

    /// `operator[]`: the first byte of character `index`, 0 outside the length.
    pub fn at(&self, index: i32) -> i8 {
        if index >= 0 && index < self.length as i32 {
            let b = self.as_bytes();
            let off = utf8::bytes_of_chars(b, index as usize);
            b.get(off).copied().unwrap_or(0) as i8
        } else {
            0
        }
    }

    fn find_impl(&self, needle: &[u8], needle_length: Option<u32>, start: u32) -> u32 {
        let needle = &needle[..c_len(needle)];
        let characters = mbslen(needle);
        let compared = needle_length.unwrap_or(characters);
        let mut index = start;
        let last = self.length.wrapping_sub(compared) as i32;
        let last = if last > 0 { last } else { 0 } as u32;
        let mut result = self.length;
        if self.length >= characters {
            let hay = self.as_bytes();
            let mut off = utf8::bytes_of_chars(hay, start as usize);
            while index <= last {
                let tail = if off <= hay.len() { &hay[off..] } else { &[] };
                if utf8::compare_chars(tail, needle, compared as usize) == 0 {
                    result = index;
                    break;
                }
                index += 1;
                off = if off < hay.len() { utf8::next(hay, off) } else { off + 1 };
            }
        }
        result
    }

    /// `Find(const UWideString&, start)`.
    pub fn find_wide(&self, needle: &EeUWideString, start: u32) -> u32 {
        self.find_impl(needle.as_bytes(), Some(needle.length), start)
    }

    /// `Find(const char*, start)`.
    pub fn find_bytes(&self, needle: &[u8], start: u32) -> u32 {
        self.find_impl(needle, None, start)
    }

    /// `GetBytesUsedToSave`: a 4-byte size, the bytes of the characters and the terminator.
    pub fn bytes_to_save(&self) -> u32 {
        nbcnt(self.as_bytes(), self.length) + 5
    }

    /// `GetExportSize`: a 4-byte size, the bytes and a 2-byte terminator.
    pub fn export_size(&self) -> u32 {
        self.as_bytes().len() as u32 + 6
    }

    /// `Export`: writes the size (bytes + 2, 4 bytes little-endian), the bytes, and a 2-byte zero into `out`.
    pub fn export(&self, out: &mut [u8]) {
        let bytes = self.as_bytes();
        let size = (bytes.len() as u32).wrapping_add(2);
        out[..4].copy_from_slice(&size.to_le_bytes());
        out[4..4 + bytes.len()].copy_from_slice(bytes);
        out[4 + bytes.len()..6 + bytes.len()].fill(0);
    }

    /// `Import`: reads a size and that many bytes (`Export`'s form). Returns bytes consumed.
    pub fn import_bytes(&mut self, data: &[u8]) -> u32 {
        let size = u32::from_le_bytes([data[0], data[1], data[2], data[3]]);
        let payload = &data[4..4 + size as usize];
        let text_bytes = &payload[..c_len(payload)];
        let length = mbslen(text_bytes);
        if self.capacity < size {
            self.reallocate(size);
        }
        self.buf_mut()[..size as usize].copy_from_slice(payload);
        self.length = length;
        self.byte_length = nbcnt(self.as_bytes(), length);
        size + 4
    }

    /// `GetChecksum`'s value: the bytes (signed) weighted by position plus 2 over the character length, times it.
    pub fn checksum(&self) -> u32 {
        let buf = self.buf();
        let mut sum: u32 = 0;
        for i in 0..self.length {
            let byte = buf[i as usize] as i8 as i64 as u32;
            sum = sum.wrapping_add(byte.wrapping_mul(i.wrapping_add(2)));
        }
        self.length.wrapping_mul(sum)
    }

    /// `GetIndexedSubstring(first, last)`: characters `first` through `last`, keeping the tail's lengths.
    pub fn indexed_substring(&self, first: u32, last: u32) -> Self {
        let mut out = Self::new();
        let src = self.as_bytes();
        let start = utf8::bytes_of_chars(src, first as usize);
        out.assign_bytes(&src[start..]);
        let cut = utf8::bytes_of_chars(out.as_bytes(), last.wrapping_sub(first).wrapping_add(1) as usize);
        out.buf_mut()[cut] = 0;
        out
    }

    /// `Tokenize`: the tokens between separator characters as `(first, last)` character pairs (empty ones skipped).
    pub fn tokenize(&self, separators: &EeUWideString) -> Vec<(u32, u32)> {
        let not_found = separators.length;
        let hay = self.as_bytes();
        let (mut start, mut between) = (0u32, true);
        let mut pairs = Vec::new();
        let mut character = [0u8; 5];
        let mut off = 0usize;
        for i in 0..=self.length {
            let tail = if off < hay.len() { &hay[off..] } else { &[] };
            mbsncpy(&mut character, tail, 1);
            let cut = utf8::bytes_of_chars(&character[..c_len(&character)], 1);
            character[cut] = 0;
            let found = separators.find_bytes(&character, 0) != not_found;
            if between {
                if !found {
                    between = false;
                    start = i;
                }
            } else if found || i == self.length {
                pairs.push((start, i.wrapping_sub(1)));
                between = true;
            }
            if off < hay.len() {
                off = utf8::next(hay, off);
            }
        }
        pairs
    }

    /// `Load`'s buffer for a stored size: grown to `size + 1` when smaller, `size + 1` bytes zeroed.
    pub fn load_buffer(&mut self, size: u32) -> &mut [u8] {
        let needed = size.wrapping_add(1);
        if self.capacity < needed {
            self.replace_buf(allocate(needed), needed);
        }
        let buf = self.buf_mut();
        buf[..size as usize + 1].fill(0);
        &mut buf[..size as usize]
    }

    /// `Load`'s end after the bytes were read: terminated at `size`, converted from Windows-1252 when needed, measured.
    pub fn load_end(&mut self, size: u32) {
        self.buf_mut()[size as usize] = 0;
        if let Some((fresh, new_cap)) = convert_loaded(self.as_bytes()) {
            self.replace_buf(fresh, new_cap);
        }
        self.measure();
    }

    /// `sprintf(UWideString&, ...)` equivalent: adopts `formatted` bytes, growing the buffer if needed.
    pub fn format_bytes(&mut self, formatted: &[u8]) {
        let size = formatted.len() as u32 + 1;
        if size <= self.capacity {
            let buf = self.buf_mut();
            buf[..formatted.len()].copy_from_slice(formatted);
            buf[formatted.len()] = 0;
        } else {
            self.replace_buf(allocate_bytes(formatted), size);
        }
        self.measure();
    }
}

/// `UWideString::SetDefaultAllocationLength`.
#[cfg(test)]
pub(crate) fn set_wide_default_allocation(length: u32) {
    DEFAULT_ALLOCATION.store(length as usize, Ordering::Relaxed);
}

// ------------------------------------------------------------------------------------------- the C interface

/// `Clear`: empty, the buffer kept.
///
/// # Safety
/// `s` is a live record.
pub unsafe fn ee_uwstring_clear(s: *mut EeUWideString) {
    (*s).clear();
}

// ------------------------------------------------------------------------------------------- assignment

/// `operator=(const UWideString&)`: an empty source empties the string (the buffer kept); otherwise the buffer is
/// fitted to the source's capacity and the text copied. Assigning a string to itself does nothing (port: the
/// original's strcpy onto itself).
///
/// # Safety
/// Both are live records.
pub unsafe fn ee_uwstring_assign(s: *mut EeUWideString, source: *const EeUWideString) {
    if ptr::eq(s, source) {
        return;
    }
    (*s).assign_from(&*source);
}

/// `operator=(const char*)`: the buffer fitted to the text's bytes plus 2, the text copied.
///
/// # Safety
/// `s` is a live record, `source` a C string.
pub unsafe fn ee_uwstring_assign_text(s: *mut EeUWideString, source: *const c_char) {
    let src = text(source).to_vec();
    (*s).assign_bytes(&src);
}

/// `CopyString(const UWideString&, count)`: the first `count` characters of the source (an empty source empties
/// the string), the buffer fitted as `operator=` fits it.
///
/// # Safety
/// Both are live records; `count` is at most the source's characters.
pub unsafe fn ee_uwstring_copy(s: *mut EeUWideString, source: *const EeUWideString, count: u32) {
    if (*source).length == 0 {
        (*s).clear();
        return;
    }
    let cap = (*source).capacity;
    let src = (*source).as_bytes().to_vec();
    (*s).fit(cap);
    (*s).copy_characters(&src, count);
}

/// `CopyString(const char*, count)`: the first `count` characters of the text, the buffer fitted to their bytes
/// plus 1.
///
/// # Safety
/// `s` is a live record, `source` a C string of at least `count` characters.
pub unsafe fn ee_uwstring_copy_text(s: *mut EeUWideString, source: *const c_char, count: u32) {
    let src = text(source).to_vec();
    (*s).copy_bytes(&src, count);
}

/// The two `operator+=`s: appends the text when it fits the free space plus 2 (the original's test), else moves to
/// a buffer of exactly the bytes, the text's and 2.
///
/// # Safety
/// `s` is a live record, `source` a C string.
pub unsafe fn ee_uwstring_append(s: *mut EeUWideString, source: *const c_char) {
    let src = text(source).to_vec();
    (*s).append_bytes(&src);
}

/// `InsertString`: the text at character `position`, the old tail after it unless `replace`; always into a new
/// buffer, of the needed size when that is more than the capacity or the free space plus 2.
///
/// # Safety
/// `s` is a live record, `source` a C string (it may lie in the string's own buffer).
pub unsafe fn ee_uwstring_insert(s: *mut EeUWideString, source: *const c_char, position: u32, replace: bool) {
    let src = text(source).to_vec();
    (*s).insert_bytes(&src, position, replace);
}

// ------------------------------------------------------------------------------------------- reads

/// `operator[]`: the first byte of character `index`, 0 outside the length.
///
/// # Safety
/// `s` is a live record.
pub unsafe fn ee_uwstring_at(s: *const EeUWideString, index: i32) -> c_char {
    (*s).at(index) as c_char
}

/// `Import`: a size and that many bytes (`Export`'s form); the buffer grows (emptied) when the size is more than
/// the capacity; the lengths are the input text's. Returns the bytes consumed.
///
/// # Safety
/// `s` is a live record; `data` holds a size and that many bytes, with a terminator among them.
pub unsafe fn ee_uwstring_import(s: *mut EeUWideString, data: *const u8) -> u32 {
    let mut size_bytes = [0u8; 4];
    ptr::copy_nonoverlapping(data, size_bytes.as_mut_ptr(), 4);
    let size = u32::from_le_bytes(size_bytes) as usize;
    let slice = std::slice::from_raw_parts(data, 4 + size);
    (*s).import_bytes(slice)
}

/// `operator+`: `out` (uninitialised) is made with room for `characters` characters (the left's length plus the
/// right's length or bytes, plus 1), then becomes `left` and has `right` appended.
///
/// # Safety
/// `out` is a record to initialise, `left` a live record, `right` a C string.
pub unsafe fn ee_uwstring_concat(
    out: *mut EeUWideString,
    characters: u32,
    left: *const EeUWideString,
    right: *const c_char,
) {
    let mut res = EeUWideString::with_characters(characters);
    res.assign_from(&*left);
    res.append_bytes(text(right));
    out.write(res);
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn layout_is_the_originals() {
        // the original's four members: 8 + 3 x 4 bytes, padded to 24 on Windows (the C++ class is its pointer)
        assert_eq!(std::mem::size_of::<EeUWideString>(), (8 + 3 * std::mem::size_of::<u32>()).next_multiple_of(8));
        assert_eq!(std::mem::align_of::<EeUWideString>(), 8);
    }

    #[test]
    fn lengths_are_characters_and_bytes() {
        let mut s = EeUWideString::from_bytes("a\u{e9}\u{20ac}".as_bytes());
        assert_eq!((s.length, s.byte_length, s.capacity), (3, 6, 8));
        s.append_bytes(b"xy");
        assert_eq!((s.length, s.byte_length), (5, 8));
        assert_eq!(s.find_bytes(b"x", 0), 3);
        assert_eq!(s.at(2), 0xe2u8 as i8);
        s.free_buffer();
    }

    #[test]
    fn tokenize_takes_four_byte_characters() {
        // U+1F600 is 4 bytes: the original's 3-byte character buffer overflowed on it
        let mut s = EeUWideString::from_bytes("a\u{1F600}b c".as_bytes());
        let mut sep = EeUWideString::from_bytes(b" ");
        assert_eq!(s.tokenize(&sep), [(0, 2), (4, 4)]);
        let mut sep4 = EeUWideString::from_bytes("\u{1F600}".as_bytes());
        assert_eq!(s.tokenize(&sep4), [(0, 0), (2, 4)]);
        sep4.free_buffer();
        s.free_buffer();
        sep.free_buffer();
    }

    #[test]
    fn indexed_substring_keeps_the_tails_lengths() {
        let mut s = EeUWideString::from_bytes(b"abcdef");
        let mut out = s.indexed_substring(1, 2);
        assert_eq!((out.as_bytes(), out.length), (&b"bc"[..], 5));
        out.free_buffer();
        s.free_buffer();
    }

    #[test]
    fn export_import_round_trip() {
        let mut s = EeUWideString::from_bytes("x\u{e9}".as_bytes());
        let mut data = vec![0u8; s.export_size() as usize];
        s.export(&mut data);
        assert_eq!(data, [5, 0, 0, 0, b'x', 0xc3, 0xa9, 0, 0]);
        let mut t = EeUWideString::from_bytes(b"");
        assert_eq!(t.import_bytes(&data), 9);
        assert_eq!((t.as_bytes(), t.length, t.capacity), ("x\u{e9}".as_bytes(), 2, 6));
        t.free_buffer();
        s.free_buffer();
    }
}
