//! WON's files over the C runtime's stdio, as the original read and wrote them: a `FILE*` from the platform layer's
//! `PlatFOpen` (Windows-form paths and the CRT's text mode on every system), closed when its [`CFile`] drops. This is
//! the one place ee_won_net calls stdio: FileReader / FileWriter (file.rs), the op base's file (hostnative.rs), the
//! auth files (authctx.rs, authlogin.rs), the CD key file and the version file use [`CFile`]'s safe methods.

use std::ffi::{c_int, c_void, CStr, CString};
use std::ptr::NonNull;

/// cbindgen:ignore
mod sys {
    use std::ffi::{c_int, c_void};
    // the platform layer's fopen (ee_base plat_sys): Windows-form paths and the CRT's text mode on every system
    pub use ee_base::plat_sys::file::imp::PlatFOpen;
    extern "C" {
        pub fn fclose(file: *mut c_void) -> c_int;
        pub fn fread(data: *mut c_void, size: usize, count: usize, file: *mut c_void) -> usize;
        pub fn fwrite(data: *const c_void, size: usize, count: usize, file: *mut c_void) -> usize;
        pub fn fseek(file: *mut c_void, offset: i32, origin: c_int) -> c_int;
        pub fn ftell(file: *mut c_void) -> i32;
        pub fn fgetc(file: *mut c_void) -> c_int;
        pub fn feof(file: *mut c_void) -> c_int;
        pub fn rewind(file: *mut c_void);
    }
}

/// `fseek`'s origins.
pub const SEEK_SET: c_int = 0;
pub const SEEK_CUR: c_int = 1;
pub const SEEK_END: c_int = 2;

/// An open `FILE*`, owned: every method is the stdio call on it; dropping it is `fclose`.
#[derive(Debug)]
pub struct CFile(NonNull<c_void>);

// SAFETY: a FILE* is not tied to the thread that opened it (the CRT locks each stream); the CFile owns it
unsafe impl Send for CFile {}

/// A C string of the bytes up to the first NUL (`std::string(data, len).c_str()`).
pub(crate) fn c_path(data: &[u8]) -> CString {
    let end = data.iter().position(|&b| b == 0).unwrap_or(data.len());
    // no NUL left in the slice
    CString::new(&data[..end]).unwrap_or_default()
}

impl CFile {
    /// `PlatFOpen(path, mode)`; None when it does not open.
    pub fn open(path: &CStr, mode: &CStr) -> Option<CFile> {
        // SAFETY: two C strings
        NonNull::new(unsafe { sys::PlatFOpen(path.as_ptr(), mode.as_ptr()) }).map(CFile)
    }

    /// [`CFile::open`] of the path's bytes up to its first NUL.
    pub fn open_bytes(path: &[u8], mode: &CStr) -> Option<CFile> {
        CFile::open(&c_path(path), mode)
    }

    fn raw(&self) -> *mut c_void {
        self.0.as_ptr()
    }

    /// `fread(out, 1, out.len(), file)`: the count read.
    pub fn read(&mut self, out: &mut [u8]) -> usize {
        if out.is_empty() {
            return 0;
        }
        // SAFETY: the open FILE*, the buffer's bytes
        unsafe { sys::fread(out.as_mut_ptr().cast(), 1, out.len(), self.raw()) }
    }

    /// `fwrite(data, 1, data.len(), file)`: the count written.
    pub fn write(&mut self, data: &[u8]) -> usize {
        if data.is_empty() {
            return 0;
        }
        // SAFETY: the open FILE*, the data's bytes
        unsafe { sys::fwrite(data.as_ptr().cast(), 1, data.len(), self.raw()) }
    }

    /// `fgetc`: a byte, or -1 (EOF).
    pub fn getc(&mut self) -> c_int {
        // SAFETY: the open FILE*
        unsafe { sys::fgetc(self.raw()) }
    }

    /// `feof`.
    pub fn eof(&self) -> bool {
        // SAFETY: the open FILE*
        unsafe { sys::feof(self.raw()) != 0 }
    }

    /// `ftell`.
    pub fn tell(&self) -> i32 {
        // SAFETY: the open FILE*
        unsafe { sys::ftell(self.raw()) }
    }

    /// `fseek(file, offset, origin)`: 0 on success.
    pub fn seek(&mut self, offset: i32, origin: c_int) -> c_int {
        // SAFETY: the open FILE*
        unsafe { sys::fseek(self.raw(), offset, origin) }
    }

    /// `rewind`.
    pub fn rewind(&mut self) {
        // SAFETY: the open FILE*
        unsafe { sys::rewind(self.raw()) }
    }

    /// `fclose`'s result (the file closed once).
    pub fn close(self) -> c_int {
        let f = std::mem::ManuallyDrop::new(self);
        // SAFETY: the open FILE*, closed here only (no Drop runs)
        unsafe { sys::fclose(f.raw()) }
    }

    /// The `FILE*`, now the caller's (a receive op's target file crosses its hook table as one).
    pub(crate) fn into_raw(self) -> *mut c_void {
        std::mem::ManuallyDrop::new(self).raw()
    }

    /// The file a [`CFile::into_raw`] gave (none for null).
    ///
    /// # Safety
    /// `f` is null or came from [`CFile::into_raw`] and is not owned elsewhere any more.
    pub(crate) unsafe fn from_raw(f: *mut c_void) -> Option<CFile> {
        NonNull::new(f).map(CFile)
    }
}

impl Drop for CFile {
    fn drop(&mut self) {
        // SAFETY: the open FILE*, closed once
        unsafe { sys::fclose(self.raw()) };
    }
}
