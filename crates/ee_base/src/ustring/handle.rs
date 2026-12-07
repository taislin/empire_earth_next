//! The C++ `UString` and `UWideString` as handles (LLE/UI round 5): the class is one pointer to its record, which Rust allocates,
//! owns and frees ([`EeUString`] is opaque to C++), and every member is a call here or in `record.rs`. A C++
//! `UString` member, local or array element is therefore an [`EeUStringObj`] to Rust: Rust reads, builds, assigns
//! and frees one in place, with no C++ constructor, vtable or layout to mirror.
//!
//! The record keeps the original's buffer, length and capacity (its quirks are `record.rs`'s); only where it lives
//! changed. A handle that is NULL (zeroed memory no constructor ran over) reads as no text, length 0.

use std::borrow::Cow;
use std::ffi::{c_char, CStr};
use std::ptr;

use crate::ustring::record::{text, EeUString};
use crate::ustring::wide::EeUWideString;

fn blank() -> EeUString {
    EeUString { string: ptr::null_mut(), length: 0, capacity: 0 }
}

/// A C++ `UString` (lle/UString.h): its record's pointer.
#[repr(C)]
#[derive(Debug)]
pub struct EeUStringObj {
    pub rec: *mut EeUString,
}

impl EeUStringObj {
    /// A null (unallocated) handle.
    pub fn null() -> Self {
        EeUStringObj { rec: ptr::null_mut() }
    }
    /// `UString()` (default capacity; freed by [`EeUStringObj::free`]).
    pub fn new() -> Self {
        EeUStringObj { rec: ee_ustring_new() }
    }
    /// `UString(text)` from a byte slice (up to its first NUL).
    pub fn from_bytes(source: &[u8]) -> Self {
        EeUStringObj { rec: Box::into_raw(Box::new(EeUString::from_bytes(source))) }
    }
    /// `UString(text)` from a Rust `&str`.
    pub fn from_str_bytes(source: &str) -> Self {
        Self::from_bytes(source.as_bytes())
    }
    /// Deep copy of this handle (`UString(const UString&)`).
    pub fn clone_handle(&self) -> Self {
        match self.as_record() {
            Some(r) => EeUStringObj { rec: Box::into_raw(Box::new(r.clone_record())) },
            None => Self::null(),
        }
    }
    /// A handle to a fresh record no `ee_ustring_init*` has initialised yet (the target of one, or of a
    /// substring / concatenation); freed by [`EeUStringObj::free`].
    pub fn blank() -> Self {
        EeUStringObj { rec: Box::into_raw(Box::new(blank())) }
    }
    /// `UString(capacity)` (a local of the original's members; freed by [`EeUStringObj::free`]).
    pub fn with_capacity(capacity: u32) -> Self {
        EeUStringObj { rec: Box::into_raw(Box::new(EeUString::with_capacity(capacity))) }
    }
    /// The record (an `ee_ustring_*` call's argument).
    pub fn us(&mut self) -> *mut EeUString {
        self.rec
    }
    pub fn usc(&self) -> *const EeUString {
        self.rec
    }
    /// Shared reference to the underlying record, or `None` for a null handle.
    pub fn as_record(&self) -> Option<&EeUString> {
        // SAFETY: a handle is NULL or its live Rust-owned record.
        unsafe { self.rec.as_ref() }
    }
    /// Mutable reference to the underlying record, or `None` for a null handle.
    pub fn as_record_mut(&mut self) -> Option<&mut EeUString> {
        // SAFETY: a handle is NULL or its live Rust-owned record.
        unsafe { self.rec.as_mut() }
    }
    /// `operator const char*` (NULL for a NULL handle).
    pub fn string(&self) -> *mut c_char {
        self.as_record().map_or(ptr::null_mut(), |r| r.string)
    }
    /// `GetLength()`.
    pub fn length(&self) -> u32 {
        self.as_record().map_or(0, |r| r.length)
    }
    /// `GetAllocatedLength()`.
    pub fn capacity(&self) -> u32 {
        self.as_record().map_or(0, |r| r.capacity)
    }
    /// The text up to the terminator (none for a NULL handle or buffer).
    pub fn bytes(&self) -> &[u8] {
        self.as_record().map_or(&[], EeUString::as_bytes)
    }
    /// CStr view of the text up to the terminator (empty if null).
    pub fn as_cstr(&self) -> &CStr {
        self.as_record().map_or(c"", EeUString::as_cstr)
    }
    /// Lossy UTF-8 view of the text up to the terminator.
    pub fn as_str_lossy(&self) -> Cow<'_, str> {
        String::from_utf8_lossy(self.bytes())
    }
    /// `operator=(const UString&)`.
    pub fn assign(&mut self, src: &Self) {
        if ptr::eq(self.rec, src.rec) {
            return;
        }
        if let (Some(dst), Some(src)) = (self.as_record_mut(), src.as_record()) {
            dst.assign_from(src);
        }
    }
    /// Assigns `source` bytes (up to its first NUL) if the handle is non-null.
    pub fn assign_bytes(&mut self, source: &[u8]) {
        if let Some(r) = self.as_record_mut() {
            r.assign_bytes(source);
        }
    }
    /// Assigns a Rust `&str` if the handle is non-null.
    pub fn assign_str(&mut self, source: &str) {
        self.assign_bytes(source.as_bytes());
    }
    /// `operator+=(const char*)` from a byte slice if the handle is non-null.
    pub fn append_bytes(&mut self, source: &[u8]) {
        if let Some(r) = self.as_record_mut() {
            r.append_bytes(source);
        }
    }
    /// `operator+=(const char*)` from a Rust `&str` if the handle is non-null.
    pub fn append_str(&mut self, source: &str) {
        self.append_bytes(source.as_bytes());
    }
    /// `operator+=(const UString&)` if both handles are non-null.
    pub fn append(&mut self, src: &Self) {
        if ptr::eq(self.rec, src.rec) {
            let copy = self.bytes().to_vec();
            self.append_bytes(&copy);
            return;
        }
        if let (Some(dst), Some(src)) = (self.as_record_mut(), src.as_record()) {
            dst.append_from(src);
        }
    }
    /// `ToLower` / `ToUpper` if the handle is non-null.
    pub fn change_case(&mut self, upper: bool) {
        if let Some(r) = self.as_record_mut() {
            r.change_case(upper);
        }
    }
    /// Empties the string if the handle is non-null.
    pub fn clear(&mut self) {
        if let Some(r) = self.as_record_mut() {
            r.clear();
        }
    }
    /// `~UString()` of a handle Rust made (the record and its buffer freed; the handle NULL).
    ///
    /// # Safety
    /// The record is live and nothing uses it again.
    pub unsafe fn free(&mut self) {
        ee_ustring_delete(self.rec);
        self.rec = ptr::null_mut();
    }
}

impl Default for EeUStringObj {
    fn default() -> Self {
        Self::new()
    }
}

/// RAII owner of an [`EeUStringObj`]: frees the record on drop.
#[repr(transparent)]
#[derive(Debug)]
pub struct OwnedUString(pub EeUStringObj);

impl OwnedUString {
    pub fn from_bytes(source: &[u8]) -> Self {
        Self(EeUStringObj::from_bytes(source))
    }
    pub fn with_capacity(capacity: u32) -> Self {
        Self(EeUStringObj::with_capacity(capacity))
    }
}

impl std::ops::Deref for OwnedUString {
    type Target = EeUStringObj;
    fn deref(&self) -> &Self::Target {
        &self.0
    }
}

impl std::ops::DerefMut for OwnedUString {
    fn deref_mut(&mut self) -> &mut Self::Target {
        &mut self.0
    }
}

impl Drop for OwnedUString {
    fn drop(&mut self) {
        // SAFETY: `OwnedUString` owns its live `EeUStringObj` handle exclusively.
        unsafe { self.0.free() };
    }
}

/// `gStartupVolume` (`directory` false) and `gStartupDirectory` (true): Rust-owned since LLE/UI round 7 (they were
/// File System.cpp's `UString(256)` globals; lle/LowLevelEngineCore.h binds the C++ names to these), each made on
/// its first ask and kept for the process.
pub fn ee_ustring_startup_path(directory: bool) -> *mut EeUStringObj {
    static PATHS: [std::sync::OnceLock<usize>; 2] = [std::sync::OnceLock::new(), std::sync::OnceLock::new()];
    *PATHS[usize::from(directory)].get_or_init(|| Box::into_raw(Box::new(EeUStringObj::with_capacity(256))) as usize)
        as *mut EeUStringObj
}

/// Shared reference to the process-lifetime startup volume (`false`) or directory (`true`) string.
pub fn startup_path(directory: bool) -> &'static EeUStringObj {
    // SAFETY: `ee_ustring_startup_path` returns a process-lifetime `EeUStringObj` pointer.
    unsafe { &*ee_ustring_startup_path(directory) }
}

/// `UString()`.
pub fn ee_ustring_new() -> *mut EeUString {
    Box::into_raw(Box::new(EeUString::new()))
}

/// `UString(const UString&)`.
///
/// # Safety
/// `source` is a live record.
pub unsafe fn ee_ustring_new_copy(source: *const EeUString) -> *mut EeUString {
    Box::into_raw(Box::new((*source).clone_record()))
}

/// `UString(const char*)`.
///
/// # Safety
/// `source` is a C string.
pub unsafe fn ee_ustring_new_text(source: *const c_char) -> *mut EeUString {
    Box::into_raw(Box::new(EeUString::from_bytes(text(source))))
}

/// `~UString()`: the buffer and the record freed (NULL: nothing).
///
/// # Safety
/// `s` is NULL or a record from one of the makers above, initialised or blank, not used again.
pub unsafe fn ee_ustring_delete(s: *mut EeUString) {
    if s.is_null() {
        return;
    }
    (*s).free_buffer();
    drop(Box::from_raw(s));
}

/// `operator const char*` (NULL for a NULL handle).
///
/// # Safety
/// `s` is NULL or a live record.
pub unsafe fn ee_ustring_text(s: *const EeUString) -> *const c_char {
    if s.is_null() {
        ptr::null()
    } else {
        (*s).string
    }
}

/// `GetLength()`.
///
/// # Safety
/// As [`ee_ustring_text`].
pub unsafe fn ee_ustring_length(s: *const EeUString) -> u32 {
    if s.is_null() {
        0
    } else {
        (*s).length
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_handle_owns_its_record() {
        let mut s = EeUStringObj::from_str_bytes("abc");
        assert_eq!(s.bytes(), b"abc");
        assert_eq!((s.length(), s.capacity()), (3, 4));
        let mut c = s.clone_handle();
        unsafe {
            s.free();
            assert!(s.bytes().is_empty());
            assert_eq!(c.bytes(), b"abc");
            c.free();
            ee_ustring_delete(ptr::null_mut());
        }
        assert_eq!(std::mem::size_of::<EeUStringObj>(), std::mem::size_of::<usize>());
    }
}

// ------------------------------------------------------------------------------------------- UWideString

fn blank_wide() -> EeUWideString {
    EeUWideString { string: ptr::null_mut(), byte_length: 0, length: 0, capacity: 0 }
}

/// A C++ `UWideString` (lle/UWideString.h): its record's pointer.
#[repr(C)]
#[derive(Debug)]
pub struct EeUWideStringObj {
    pub rec: *mut EeUWideString,
}

impl EeUWideStringObj {
    /// A null (unallocated) handle.
    pub fn null() -> Self {
        EeUWideStringObj { rec: ptr::null_mut() }
    }
    /// `UWideString()` (default capacity; freed by [`EeUWideStringObj::free`]).
    pub fn new() -> Self {
        EeUWideStringObj { rec: ee_uwstring_new() }
    }
    /// `UWideString(characters)` (room for `characters` characters; freed by [`EeUWideStringObj::free`]).
    pub fn with_characters(characters: u32) -> Self {
        EeUWideStringObj { rec: Box::into_raw(Box::new(EeUWideString::with_characters(characters))) }
    }
    /// `UWideString(text)` (a Rust-made string; freed by [`EeUWideStringObj::free`] or handed to C++, whose
    /// destructor frees it).
    pub fn from_bytes(source: &[u8]) -> Self {
        EeUWideStringObj { rec: Box::into_raw(Box::new(EeUWideString::from_bytes(source))) }
    }
    /// `UWideString(text)` from a Rust `&str`.
    pub fn from_str_bytes(source: &str) -> Self {
        Self::from_bytes(source.as_bytes())
    }
    /// Deep copy of this handle (`UWideString(const UWideString&)`).
    pub fn clone_handle(&self) -> Self {
        match self.as_record() {
            Some(r) => EeUWideStringObj { rec: Box::into_raw(Box::new(r.clone_record())) },
            None => Self::null(),
        }
    }
    /// Shared reference to the underlying record, or `None` for a null handle.
    pub fn as_record(&self) -> Option<&EeUWideString> {
        // SAFETY: a handle is NULL or its live Rust-owned record.
        unsafe { self.rec.as_ref() }
    }
    /// Mutable reference to the underlying record, or `None` for a null handle.
    pub fn as_record_mut(&mut self) -> Option<&mut EeUWideString> {
        // SAFETY: a handle is NULL or its live Rust-owned record.
        unsafe { self.rec.as_mut() }
    }
    /// `operator const char*` (NULL for a NULL handle).
    pub fn string(&self) -> *mut c_char {
        self.as_record().map_or(ptr::null_mut(), |r| r.string)
    }
    /// `GetLength()` (characters).
    pub fn length(&self) -> u32 {
        self.as_record().map_or(0, |r| r.length)
    }
    /// `GetTCHARLength()` (bytes).
    pub fn byte_length(&self) -> u32 {
        self.as_record().map_or(0, |r| r.byte_length)
    }
    /// The text up to the terminator (none for a NULL handle or buffer).
    pub fn bytes(&self) -> &[u8] {
        self.as_record().map_or(&[], EeUWideString::as_bytes)
    }
    /// CStr view of the text up to the terminator (empty if null).
    pub fn as_cstr(&self) -> &CStr {
        self.as_record().map_or(c"", EeUWideString::as_cstr)
    }
    /// Lossy UTF-8 view of the text up to the terminator.
    pub fn as_str_lossy(&self) -> Cow<'_, str> {
        String::from_utf8_lossy(self.bytes())
    }
    /// `operator=(const UWideString&)`.
    pub fn assign(&mut self, src: &Self) {
        if ptr::eq(self.rec, src.rec) {
            return;
        }
        if let (Some(dst), Some(src)) = (self.as_record_mut(), src.as_record()) {
            dst.assign_from(src);
        }
    }
    /// `operator=(const char*)` from a byte slice (up to its first NUL).
    pub fn assign_bytes(&mut self, source: &[u8]) {
        if let Some(r) = self.as_record_mut() {
            r.assign_bytes(source);
        }
    }
    /// `operator=(const char*)` from a Rust `&str`.
    pub fn assign_str(&mut self, source: &str) {
        self.assign_bytes(source.as_bytes());
    }
    /// `operator+=` from a byte slice.
    pub fn append_bytes(&mut self, source: &[u8]) {
        if let Some(r) = self.as_record_mut() {
            r.append_bytes(source);
        }
    }
    /// `operator+=` from a Rust `&str`.
    pub fn append_str(&mut self, source: &str) {
        if let Some(r) = self.as_record_mut() {
            r.append_str(source);
        }
    }
    /// `Insert` from a byte slice.
    pub fn insert_bytes(&mut self, source: &[u8], position: u32, replace: bool) {
        if let Some(r) = self.as_record_mut() {
            r.insert_bytes(source, position, replace);
        }
    }
    /// `Insert` from a Rust `&str`.
    pub fn insert_str(&mut self, source: &str, position: u32, replace: bool) {
        self.insert_bytes(source.as_bytes(), position, replace);
    }
    /// `Checksum` of the string's bytes.
    pub fn checksum(&self) -> u32 {
        self.as_record().map_or(0, EeUWideString::checksum)
    }
    /// `Clear`: empty, buffer kept.
    pub fn clear(&mut self) {
        if let Some(r) = self.as_record_mut() {
            r.clear();
        }
    }
    /// The record (an `ee_uwstring_*` call's argument).
    pub fn ws(&mut self) -> *mut EeUWideString {
        self.rec
    }
    /// `~UWideString()` of a handle Rust made (the record and its buffer freed; the handle NULL).
    ///
    /// # Safety
    /// The record is live and nothing uses it again.
    pub unsafe fn free(&mut self) {
        ee_uwstring_delete(self.rec);
        self.rec = ptr::null_mut();
    }
}

impl Default for EeUWideStringObj {
    fn default() -> Self {
        Self::new()
    }
}

/// A record to initialise (zeroed, no buffer): `UWideString(kUnset, ...)`'s, filled by an `ee_uwstring_*` call.
pub fn ee_uwstring_blank() -> *mut EeUWideString {
    Box::into_raw(Box::new(blank_wide()))
}

/// `UWideString()`.
pub fn ee_uwstring_new() -> *mut EeUWideString {
    Box::into_raw(Box::new(EeUWideString::new()))
}

/// `UWideString(const UWideString&)`.
///
/// # Safety
/// `source` is a live record.
pub unsafe fn ee_uwstring_new_copy(source: *const EeUWideString) -> *mut EeUWideString {
    Box::into_raw(Box::new((*source).clone_record()))
}

/// `UWideString(const char*)`.
///
/// # Safety
/// `source` is a C string.
pub unsafe fn ee_uwstring_new_text(source: *const c_char) -> *mut EeUWideString {
    Box::into_raw(Box::new(EeUWideString::from_bytes(text(source))))
}

/// `~UWideString()`: the buffer and the record freed (NULL: nothing).
///
/// # Safety
/// `s` is NULL or a record from one of the makers above, not used again.
pub unsafe fn ee_uwstring_delete(s: *mut EeUWideString) {
    if s.is_null() {
        return;
    }
    (*s).free_buffer();
    drop(Box::from_raw(s));
}

/// `operator const char*` (NULL for a NULL handle).
///
/// # Safety
/// `s` is NULL or a live record.
pub unsafe fn ee_uwstring_text(s: *const EeUWideString) -> *const c_char {
    if s.is_null() {
        ptr::null()
    } else {
        (*s).string
    }
}

/// `GetLength()` (characters).
///
/// # Safety
/// As [`ee_uwstring_text`].
pub unsafe fn ee_uwstring_length(s: *const EeUWideString) -> u32 {
    if s.is_null() {
        0
    } else {
        (*s).length
    }
}

/// `GetTCHARLength()` (bytes).
///
/// # Safety
/// As [`ee_uwstring_text`].
pub unsafe fn ee_uwstring_byte_length(s: *const EeUWideString) -> u32 {
    if s.is_null() {
        0
    } else {
        (*s).byte_length
    }
}

#[cfg(test)]
mod wide_tests {
    use super::*;

    #[test]
    fn a_wide_handle_owns_its_record() {
        let mut s = EeUWideStringObj::from_bytes("a\u{e9}".as_bytes());
        assert_eq!(s.bytes(), "a\u{e9}".as_bytes());
        assert_eq!((s.length(), s.byte_length()), (2, 3));
        let mut c = s.clone_handle();
        unsafe {
            s.free();
            assert!(s.bytes().is_empty());
            assert_eq!(c.bytes(), "a\u{e9}".as_bytes());
            c.free();
            ee_uwstring_delete(ptr::null_mut());
        }
        assert_eq!(std::mem::size_of::<EeUWideStringObj>(), std::mem::size_of::<usize>());
    }
}
