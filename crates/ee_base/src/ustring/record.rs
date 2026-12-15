//! `UString`'s storage (LLE lane round 4): the record (`EeUString`: the buffer, its length and its capacity, the
//! original's three members) and every member's work on it. Since LLE/UI round 5 the C++ class holds only the
//! record's pointer (`handle.rs`) and the record is opaque to C++.
//!
//! Each function preserves the original member's steps in its order: a source record is read through its
//! pointer at the point the original read it, so a string copied from itself sees what the original saw (`Copy`
//! from itself with a resize reads the fresh, empty buffer). The buffer is allocated here, zero-filled (the
//! original's bytes past the terminator were the heap's; a `Copy` reads them, so they are now always 0), and its
//! size is always the record's capacity (1 byte for a capacity of 0, which the original allocated as `new
//! char[0]` and then wrote).
//!
//! Fixed where the original wrote outside its buffer (each unreachable from a well-formed string):
//! - `sprintf` that does not fit grows the buffer (the original formatted past it);
//! - a C string assigned to, or appended to, a string of capacity 0 (only a `Copy` resized to `0xFFFFFFFF`
//!   characters makes one) reallocates or appends nothing instead of writing past the 1-byte buffer;
//! - a C string copied (`Copy`) from inside the string's own buffer while it is replaced is read before the old
//!   buffer is freed.

use std::borrow::Cow;
use std::ffi::{c_char, c_int, CStr};
use std::ptr;
use std::sync::atomic::{AtomicBool, AtomicUsize, Ordering};

use crate::plat_core::utf8;

/// A `UString`'s state, Rust-owned behind the C++ class's pointer ([`crate::ustring::EeUStringObj`]); opaque to
/// C++.
#[derive(Debug)]
pub struct EeUString {
    /// The buffer (`mString`): `capacity` bytes, at least 1.
    pub(super) string: Box<[u8]>,
    /// The bytes before the terminator (`mLength`).
    pub length: u32,
    /// The bytes allocated, the terminator included (`mCapacity`).
    pub capacity: u32,
}

/// `UString::sDefaultAllocationLength` (256).
static DEFAULT_ALLOCATION: AtomicUsize = AtomicUsize::new(256);
/// The legacy text load flag (`USetLegacyTextLoad`, decision D6).
static LEGACY_TEXT_LOAD: AtomicBool = AtomicBool::new(false);

/// Length up to the first NUL byte.
pub(crate) fn c_len(bytes: &[u8]) -> usize {
    bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len())
}

/// `new char[capacity]`, zero-filled.
pub(crate) fn allocate(capacity: u32) -> Box<[u8]> {
    vec![0u8; (capacity as usize).max(1)].into_boxed_slice()
}

/// Allocates a NUL-terminated buffer holding `bytes` (`bytes.len() + 1` bytes).
pub(crate) fn allocate_bytes(bytes: &[u8]) -> Box<[u8]> {
    let mut v = Vec::with_capacity(bytes.len() + 1);
    v.extend_from_slice(bytes);
    v.push(0);
    v.into_boxed_slice()
}

/// `strcmp`'s sign.
pub fn compare(a: &[u8], b: &[u8]) -> c_int {
    compare_count(a, b, usize::MAX)
}

/// `strncmp`'s sign over C strings' bytes (the terminator compares as 0).
pub fn compare_count(a: &[u8], b: &[u8], n: usize) -> c_int {
    for k in 0..n {
        let (x, y) = (a.get(k).copied().unwrap_or(0), b.get(k).copied().unwrap_or(0));
        if x != y {
            return if x < y { -1 } else { 1 };
        }
        if x == 0 {
            break;
        }
    }
    0
}

/// Source slice and destination offset for `UString::Copy`.
#[derive(Clone, Copy, Debug)]
pub struct CopySpan {
    pub start: u32,
    pub count: u32,
    pub destination: u32,
}

impl Default for EeUString {
    fn default() -> Self {
        Self::new()
    }
}

impl EeUString {
    /// `UString()`: empty, the default capacity.
    pub fn new() -> Self {
        Self::with_capacity(DEFAULT_ALLOCATION.load(Ordering::Relaxed) as u32)
    }

    /// `UString(unsigned long)`: empty, `capacity` bytes.
    pub fn with_capacity(capacity: u32) -> Self {
        Self { string: allocate(capacity), length: 0, capacity }
    }

    /// `UString(const char*)`: sized to fit `source` (up to its first NUL).
    pub fn from_bytes(source: &[u8]) -> Self {
        let len = c_len(source);
        Self { string: allocate_bytes(&source[..len]), length: len as u32, capacity: len as u32 + 1 }
    }

    /// `UString` from a Rust `&str`.
    pub fn from_str_bytes(source: &str) -> Self {
        Self::from_bytes(source.as_bytes())
    }

    /// `UString(const UString&)`: the source's length and capacity, its text up to the terminator.
    pub fn clone_record(&self) -> Self {
        let cap = self.capacity;
        let mut s = Self { string: allocate(cap), length: self.length, capacity: cap };
        if !self.string.is_empty() {
            let n = (self.as_bytes().len() + 1).min((cap as usize).max(1));
            s.buf_mut()[..n].copy_from_slice(&self.buf()[..n]);
        }
        s
    }

    /// Borrow the NUL-terminated text until the next mutation. Blank records have no buffer.
    pub fn as_ptr(&self) -> *const c_char {
        if self.string.is_empty() {
            ptr::null()
        } else {
            self.string.as_ptr().cast()
        }
    }

    pub(crate) fn buf(&self) -> &[u8] {
        &self.string
    }

    pub(crate) fn buf_mut(&mut self) -> &mut [u8] {
        &mut self.string
    }

    fn replace_buf(&mut self, fresh: Box<[u8]>, new_capacity: u32) {
        self.string = fresh;
        self.capacity = new_capacity;
    }

    /// Release the buffer early, retaining the legacy length and capacity.
    pub fn free_buffer(&mut self) {
        self.string = Box::default();
    }

    /// The bytes up to the first NUL terminator.
    pub fn as_bytes(&self) -> &[u8] {
        let b = self.buf();
        &b[..c_len(b)]
    }

    /// The bytes up to `self.length` (clamped to the buffer).
    pub fn text_bytes(&self) -> &[u8] {
        let b = self.buf();
        &b[..(self.length as usize).min(b.len())]
    }

    /// CStr view of the text up to the first NUL terminator (empty if null).
    pub fn as_cstr(&self) -> &CStr {
        CStr::from_bytes_until_nul(self.buf()).unwrap_or(c"")
    }

    /// Lossy UTF-8 view of the text up to the NUL terminator.
    pub fn as_str_lossy(&self) -> Cow<'_, str> {
        String::from_utf8_lossy(self.as_bytes())
    }

    /// `mLength = strlen(mString)`.
    pub(crate) fn measure(&mut self) {
        self.length = self.as_bytes().len() as u32;
    }

    /// Empties the string in place.
    pub fn clear(&mut self) {
        if !self.string.is_empty() {
            self.buf_mut()[0] = 0;
        }
        self.length = 0;
    }

    /// `operator=(const UString&)`: grows to the source's capacity if that is larger, then copies the source's
    /// whole buffer and measures.
    pub fn assign_from(&mut self, source: &EeUString) {
        let size = source.capacity;
        if size > self.capacity {
            self.replace_buf(allocate(size), size);
        }
        if !source.string.is_empty() && size > 0 {
            self.buf_mut()[..size as usize].copy_from_slice(&source.buf()[..size as usize]);
        }
        self.finish_assignment(size);
    }

    /// Self-assignment remeasures the buffer after restoring the trailing NUL.
    pub fn assign_self(&mut self) {
        self.finish_assignment(self.capacity);
    }

    fn finish_assignment(&mut self, size: u32) {
        if size > 0 {
            self.buf_mut()[(size - 1) as usize] = 0;
            self.measure();
        }
    }

    /// `operator=(const char*)` from a byte slice (up to its first NUL).
    pub fn assign_bytes(&mut self, source: &[u8]) {
        let n = c_len(source);
        let n32 = n as u32;
        if !(n32 < self.capacity.wrapping_sub(1) && self.capacity != 0) {
            self.replace_buf(allocate_bytes(&source[..n]), n32 + 1);
            self.length = n32;
        } else {
            let buf = self.buf_mut();
            buf[..n].copy_from_slice(&source[..n]);
            buf[n] = 0;
            self.measure();
        }
    }

    /// `operator=(const char*)` from a Rust `&str`.
    pub fn assign_str(&mut self, source: &str) {
        self.assign_bytes(source.as_bytes());
    }

    /// `operator+=(const char*)` from a byte slice (truncates to remaining capacity).
    pub fn append_bytes(&mut self, source: &[u8]) {
        let space = if self.capacity == 0 { 0 } else { self.capacity.wrapping_sub(self.length).wrapping_sub(1) };
        if space != 0 {
            let n = (c_len(source) as u32).min(space) as usize;
            let start = self.length as usize;
            let buf = self.buf_mut();
            buf[start..start + n].copy_from_slice(&source[..n]);
            buf[start + n] = 0;
            self.measure();
        }
    }

    /// `operator+=(const char*)` from a Rust `&str` (truncates to remaining capacity).
    pub fn append_str(&mut self, source: &str) {
        self.append_bytes(source.as_bytes());
    }

    /// `operator+=(const UString&)` (truncates to remaining capacity).
    pub fn append_from(&mut self, source: &EeUString) {
        let space = if self.capacity == 0 { 0 } else { self.capacity.wrapping_sub(self.length).wrapping_sub(1) };
        if space != 0 && !source.string.is_empty() {
            let n = source.length.min(space) as usize;
            let start = self.length as usize;
            let src = &source.buf()[..n.min(source.buf().len())];
            let buf = self.buf_mut();
            buf[start..start + src.len()].copy_from_slice(src);
            buf[start + src.len()] = 0;
            self.measure();
        }
    }

    /// `operator[]`: the byte at `index`, 0 outside the length.
    pub fn at(&self, index: i32) -> i8 {
        if index >= 0 && index < self.length as i32 {
            self.buf()[index as usize] as i8
        } else {
            0
        }
    }

    /// `SizeOf`: the capacity plus the three members.
    pub fn size_of_record(&self) -> u32 {
        self.capacity.wrapping_add(3 * std::mem::size_of::<u32>() as u32)
    }

    /// `GetBytesUsedToSave`: a 4-byte length, the text and its terminator.
    pub fn bytes_to_save(&self) -> u32 {
        self.length.wrapping_add(5)
    }

    /// `ToLower` / `ToUpper` (in-place case change of UTF-8; the length is not re-measured).
    pub fn change_case(&mut self, upper: bool) {
        let len = self.as_bytes().len();
        let slice = &mut self.buf_mut()[..len];
        if upper {
            utf8::map_in_place(slice, utf8::upper);
        } else {
            utf8::map_in_place(slice, utf8::fold);
        }
    }

    /// `Compact`: a buffer of exactly the length plus the terminator.
    pub fn compact(&mut self) {
        let len = self.length as usize;
        let fresh = allocate_bytes(&self.buf()[..len]);
        self.replace_buf(fresh, self.length + 1);
    }

    /// `Load`'s buffer for a stored length `length`: a fresh buffer of `length + 1`, returning the `length` bytes to fill.
    pub fn load_buffer(&mut self, length: u32) -> &mut [u8] {
        let cap = length.wrapping_add(1);
        self.replace_buf(allocate(cap), cap);
        &mut self.buf_mut()[..length as usize]
    }

    /// `Load`'s end: with `read`, terminates at `length`, converts from CP1252 when needed, and measures.
    pub fn load_end(&mut self, read: bool, length: u32) {
        if !read {
            self.clear();
            return;
        }
        self.buf_mut()[length as usize] = 0;
        if let Some((fresh, new_cap)) = convert_loaded(self.as_bytes()) {
            self.replace_buf(fresh, new_cap);
        }
        self.measure();
    }

    /// `Copy`'s resize: an empty buffer of `count + 1` bytes when `resize` and the capacity is not `count`.
    fn resize_for_copy(&mut self, count: u32, resize: bool) {
        if resize && self.capacity != count {
            let cap = count.wrapping_add(1);
            self.replace_buf(allocate(cap), cap);
            self.length = 0;
        }
    }

    /// `Copy(const UString&, start, count, destination, resize)` from another record.
    pub fn copy_from(&mut self, source: &EeUString, span: CopySpan, resize: bool) {
        let CopySpan { start, mut count, destination } = span;
        if start < source.capacity {
            self.resize_for_copy(count, resize);
            if start.wrapping_add(count) >= source.capacity {
                count = source.capacity - start;
            }
            if destination < self.capacity {
                let n = (self.capacity - destination - 1).min(count) as usize;
                let (s, d) = (start as usize, destination as usize);
                self.buf_mut()[d..d + n].copy_from_slice(&source.buf()[s..s + n]);
                self.buf_mut()[d + n] = 0;
                self.measure();
            }
        }
    }

    /// `Copy(*this, start, count, destination, resize)`: self-copy (matches original's post-resize read of self).
    #[cfg(test)]
    pub(crate) fn copy_within(&mut self, span: CopySpan, resize: bool) {
        let CopySpan { start, mut count, destination } = span;
        if start < self.capacity {
            self.resize_for_copy(count, resize);
            if start.wrapping_add(count) >= self.capacity {
                count = self.capacity - start;
            }
            if destination < self.capacity {
                let n = (self.capacity - destination - 1).min(count) as usize;
                let (s, d) = (start as usize, destination as usize);
                let buf = self.buf_mut();
                buf.copy_within(s..s + n, d);
                buf[d + n] = 0;
                self.measure();
            }
        }
    }

    /// `Copy(const char*, start, count, destination, resize)` from a byte slice.
    pub fn copy_bytes(&mut self, source: &[u8], span: CopySpan, resize: bool) {
        let CopySpan { start, mut count, destination } = span;
        let src = &source[..c_len(source)];
        let length = src.len() as u32;
        if start < length {
            self.resize_for_copy(count, resize);
            if start.wrapping_add(count) > length {
                count = length - start;
            }
            if destination < self.capacity {
                let n = (self.capacity - destination).min(count);
                if destination + n >= self.capacity {
                    let new_cap = destination + n + 1;
                    let mut v = vec![0u8; (new_cap as usize).max(1)];
                    let old_cap = self.capacity as usize;
                    v[..old_cap].copy_from_slice(&self.buf()[..old_cap]);
                    self.replace_buf(v.into_boxed_slice(), new_cap);
                }
                let (s, d, n) = (start as usize, destination as usize, n as usize);
                let buf = self.buf_mut();
                buf[d..d + n].copy_from_slice(&src[s..s + n]);
                buf[d + n] = 0;
                self.measure();
            }
        }
    }

    /// `GetSubstring(start, length)`: `length` bytes from `start`.
    pub fn substring(&self, start: u32, length: u32) -> Self {
        let mut out = Self::with_capacity(length.wrapping_add(1));
        out.copy_from(self, CopySpan { start, count: length, destination: 0 }, false);
        out
    }

    /// `GetIndexedSubstring(first, last)`: the bytes from `first` through `last`.
    pub fn indexed_substring(&self, first: u32, last: u32) -> Self {
        let length = last.wrapping_sub(first);
        let mut out = Self::with_capacity(length.wrapping_add(2));
        out.copy_from(self, CopySpan { start: first, count: length.wrapping_add(1), destination: 0 }, false);
        out
    }

    /// `operator+(const UString&, const UString&)`.
    pub fn concat(&self, right: &EeUString) -> Self {
        let mut out = Self::with_capacity(self.length + right.length + 1);
        out.assign_from(self);
        out.append_from(right);
        out
    }

    /// `operator+(const UString&, const char*)`.
    pub fn concat_bytes(&self, right: &[u8]) -> Self {
        let mut out = Self::with_capacity(self.length + c_len(right) as u32 + 1);
        out.assign_from(self);
        out.append_bytes(right);
        out
    }

    /// `sprintf(UString&, ...)` equivalent: adopts `formatted` bytes, growing the buffer if needed.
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

/// `UConvertLoadedText`: a loaded text (up to its terminator) that is not well-formed UTF-8, or any while a legacy
/// load runs, is converted from Windows-1252 into a fresh buffer of exactly its size.
pub(crate) fn convert_loaded(bytes: &[u8]) -> Option<(Box<[u8]>, u32)> {
    if is_legacy_text_load() || !utf8::is_valid(bytes) {
        let converted = utf8::from_cp1252(bytes);
        let new_cap = converted.len() as u32 + 1;
        Some((allocate_bytes(&converted), new_cap))
    } else {
        None
    }
}

/// `UString::SetDefaultAllocationLength`.
#[cfg(test)]
pub(crate) fn set_default_allocation(length: u32) {
    DEFAULT_ALLOCATION.store(length as usize, Ordering::Relaxed);
}

// ------------------------------------------------------------------------------------------- Load

/// `USetLegacyTextLoad` (decision D6).
pub fn ee_ustring_set_legacy_text_load(legacy: bool) {
    LEGACY_TEXT_LOAD.store(legacy, Ordering::Relaxed);
}

/// `UIsLegacyTextLoad`.
pub(crate) fn is_legacy_text_load() -> bool {
    LEGACY_TEXT_LOAD.load(Ordering::Relaxed)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn self_assignment_restores_the_terminator_and_length() {
        let mut s = EeUString::from_bytes(b"abc");
        s.buf_mut().copy_from_slice(b"a\0cx");
        s.assign_self();
        assert_eq!(s.buf(), b"a\0c\0");
        assert_eq!(s.length, 1);
        s.free_buffer();
    }

    #[test]
    fn zero_capacity_has_a_terminator_until_released() {
        let mut s = EeUString::with_capacity(0);
        assert_eq!(s.buf(), &[0]);
        assert_eq!(s.size_of_record(), 12);
        assert_eq!(s.bytes_to_save(), 5);
        assert!(!s.as_ptr().is_null());
        s.free_buffer();
        s.free_buffer();
        assert!(s.as_ptr().is_null());
        assert!(s.as_bytes().is_empty());
    }

    #[test]
    fn append_never_grows_and_copy_reads_stale_bytes() {
        let mut s = EeUString::from_bytes(b"hello");
        s.append_bytes(b"xyz");
        assert_eq!((s.length, s.capacity), (5, 6));
        s.assign_bytes(b"hi");
        assert_eq!(s.buf(), b"hi\0lo\0");
        let mut t = EeUString::from_bytes(b"");
        t.copy_from(&s, CopySpan { start: 3, count: 2, destination: 0 }, true);
        assert_eq!((t.length, t.capacity, t.buf()), (2, 3, &b"lo\0"[..]));
        s.free_buffer();
        t.free_buffer();
    }

    #[test]
    fn format_grows_and_keeps_the_arguments() {
        let mut s = EeUString::from_bytes(b"ab");
        let old_ptr = s.as_ptr();
        s.format_bytes(b"ab-ab");
        assert_ne!(s.as_ptr(), old_ptr);
        assert_eq!((s.length, s.capacity, s.as_bytes()), (5, 6, &b"ab-ab"[..]));
        s.free_buffer();
    }

    #[test]
    fn load_converts_old_text() {
        let mut s = EeUString::from_bytes(b"");
        s.load_buffer(3).copy_from_slice(&b"caf\xe9"[..3]);
        s.load_end(true, 3);
        assert_eq!(s.as_bytes(), b"caf");
        s.load_buffer(4).copy_from_slice(b"caf\xe9");
        s.load_end(true, 4);
        assert_eq!((s.as_bytes(), s.capacity), (&b"caf\xc3\xa9"[..], 6));
        s.load_end(false, 0);
        assert_eq!((s.length, s.buf()[0]), (0, 0));
        s.free_buffer();
    }

    #[test]
    fn case_and_comparisons() {
        let mut s = EeUString::from_bytes("Ab\u{e9}".as_bytes());
        s.change_case(true);
        assert_eq!(s.as_bytes(), "AB\u{c9}".as_bytes());
        assert_eq!(compare(b"a", b"b"), -1);
        assert_eq!(compare(b"\xe9", b"a"), 1);
        assert_eq!(compare_count(b"abc", b"abd", 2), 0);
        s.free_buffer();
    }
}
