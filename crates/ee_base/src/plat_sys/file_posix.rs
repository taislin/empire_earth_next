//! PlatFile on POSIX. Every path is a game path, resolved by PlatPath (`native_path`: volumes, separators,
//! case-insensitive lookup). A PlatFile is a file descriptor, a PlatFind a sorted snapshot of the directory's matching
//! entries (NTFS lists a directory in case-insensitive order; readdir has no order at all), a PlatFileMapping an
//! mmap'ed view.

#![allow(clippy::unnecessary_cast)]

use crate::plat_sys::constants::*;
use crate::plat_sys::last_error::{self, fail, fail_errno, set as set_last_error, *};
use crate::plat_sys::native_path::{to_game_form, to_native_bytes};
use crate::plat_sys::text_mode::{filter_crlf, translate_mode};
use crate::plat_sys::wildcard::{compare_no_case, wildcard_match};
use std::collections::BTreeMap;
use std::ffi::{c_int, c_void, CStr, CString, OsStr};
use std::io::{Read, Seek, SeekFrom, Write};
use std::os::fd::AsRawFd;
use std::os::unix::ffi::OsStrExt;
use std::os::unix::fs::{MetadataExt, PermissionsExt};
use std::path::Path;
use std::ptr::{null, null_mut, without_provenance_mut};
use std::sync::Mutex;

pub struct PlatFile {
    file: std::fs::File,
}

pub struct PlatFileMapping {
    address: usize,
    length: usize,
}

impl Drop for PlatFileMapping {
    fn drop(&mut self) {
        if self.address != 0 {
            // SAFETY: `address` and `length` came from a successful `libc::mmap`.
            unsafe {
                libc::munmap(std::ptr::with_exposed_provenance_mut(self.address), self.length);
            }
        }
    }
}

pub struct PlatFind {
    entries: Vec<PlatFindData>,
    next: usize,
}

struct HandleTable<T> {
    next_id: usize,
    slots: BTreeMap<usize, T>,
}

impl<T> HandleTable<T> {
    const fn new() -> Self {
        Self { next_id: 1, slots: BTreeMap::new() }
    }
    fn insert(&mut self, value: T) -> usize {
        let id = self.next_id;
        self.next_id = id.wrapping_add(1).max(1);
        self.slots.insert(id, value);
        id
    }
}

static FILES: Mutex<HandleTable<PlatFile>> = Mutex::new(HandleTable::new());
static MAPPINGS: Mutex<HandleTable<PlatFileMapping>> = Mutex::new(HandleTable::new());
static FINDS: Mutex<HandleTable<PlatFind>> = Mutex::new(HandleTable::new());

fn attributes_of(meta: &std::fs::Metadata, name: &[u8]) -> u32 {
    let mut attributes = if meta.is_dir() { PLAT_ATTR_DIRECTORY } else { PLAT_ATTR_ARCHIVE };
    if meta.mode() & 0o200 == 0 {
        attributes |= PLAT_ATTR_READONLY;
    }
    if name.first() == Some(&b'.') && name != b"." && name != b".." {
        attributes |= PLAT_ATTR_HIDDEN;
    }
    attributes
}

fn base_name(path: &[u8]) -> &[u8] {
    match path.iter().rposition(|&c| c == b'/') {
        Some(slash) => &path[slash + 1..],
        None => path,
    }
}

fn exists_as_dir(native: &[u8]) -> bool {
    Path::new(OsStr::from_bytes(native)).is_dir()
}

fn parent_exists(native: &[u8]) -> bool {
    match native.iter().rposition(|&c| c == b'/') {
        None | Some(0) => true,
        Some(slash) => exists_as_dir(&native[..slash]),
    }
}

/// The last error for a failed open/create of `native` with `errno`, ENOENT split into "file" and "path" as Win32
/// reports them -> 0.
fn fail_path(native: &[u8], errno: i32) -> c_int {
    if errno == libc::ENOENT && !parent_exists(native) {
        return fail(ERROR_PATH_NOT_FOUND);
    }
    set_last_error(last_error::from_errno(errno));
    0
}

/// FILETIME: 100 ns intervals since 1601-01-01 (11644473600 s before the Unix epoch).
pub fn file_time(seconds: i64, nanoseconds: i64) -> u64 {
    ((seconds + 11_644_473_600) as u64) * 10_000_000 + (nanoseconds / 100) as u64
}

pub fn path_get_attributes(path: &CStr) -> u32 {
    let Some(native) = to_native_bytes(path.to_bytes()) else { return PLAT_ATTR_INVALID };
    match std::fs::metadata(Path::new(OsStr::from_bytes(native.as_bytes()))) {
        Ok(meta) => attributes_of(&meta, base_name(native.as_bytes())),
        Err(e) => {
            fail_path(native.as_bytes(), e.raw_os_error().unwrap_or(libc::ENOENT));
            PLAT_ATTR_INVALID
        }
    }
}

pub fn path_set_attributes(path: &CStr, attributes: u32) -> bool {
    let Some(native) = to_native_bytes(path.to_bytes()) else { return false };
    let p = Path::new(OsStr::from_bytes(native.as_bytes()));
    let meta = match std::fs::metadata(p) {
        Ok(m) => m,
        Err(e) => {
            fail_path(native.as_bytes(), e.raw_os_error().unwrap_or(libc::ENOENT));
            return false;
        }
    };
    // only the read-only bit has a native meaning: it is the owner's write permission
    let mut mode = meta.mode() & 0o7777;
    if attributes & PLAT_ATTR_READONLY != 0 {
        mode &= !0o222;
    } else {
        mode |= 0o200;
    }
    if let Err(e) = std::fs::set_permissions(p, std::fs::Permissions::from_mode(mode)) {
        fail(last_error::from_errno(e.raw_os_error().unwrap_or(libc::EIO)));
        return false;
    }
    true
}

pub fn delete_file(path: &CStr) -> bool {
    let Some(native) = to_native_bytes(path.to_bytes()) else { return false };
    let p = Path::new(OsStr::from_bytes(native.as_bytes()));
    let meta = match std::fs::symlink_metadata(p) {
        Ok(m) => m,
        Err(e) => {
            fail_path(native.as_bytes(), e.raw_os_error().unwrap_or(libc::ENOENT));
            return false;
        }
    };
    if meta.is_dir() {
        fail(ERROR_ACCESS_DENIED); // DeleteFile on a directory
        return false;
    }
    if meta.mode() & 0o200 == 0 {
        fail(ERROR_ACCESS_DENIED); // Win32 refuses to delete a read-only file
        return false;
    }
    if let Err(e) = std::fs::remove_file(p) {
        fail(last_error::from_errno(e.raw_os_error().unwrap_or(libc::EIO)));
        return false;
    }
    true
}

pub fn copy_file(source: &CStr, destination: &CStr, fail_if_exists: bool) -> bool {
    let (Some(from), Some(to)) = (to_native_bytes(source.to_bytes()), to_native_bytes(destination.to_bytes())) else {
        return false;
    };
    let from_path = Path::new(OsStr::from_bytes(from.as_bytes()));
    let mut input = match std::fs::File::open(from_path) {
        Ok(f) => f,
        Err(e) => {
            fail_path(from.as_bytes(), e.raw_os_error().unwrap_or(libc::ENOENT));
            return false;
        }
    };
    let meta = match input.metadata() {
        Ok(m) => m,
        Err(e) => {
            fail(last_error::from_errno(e.raw_os_error().unwrap_or(libc::EIO)));
            return false;
        }
    };
    if meta.is_dir() {
        fail(ERROR_ACCESS_DENIED);
        return false;
    }
    let to_path = Path::new(OsStr::from_bytes(to.as_bytes()));
    let mut opts = std::fs::OpenOptions::new();
    opts.write(true);
    if fail_if_exists {
        opts.create_new(true);
    } else {
        opts.create(true).truncate(true);
    }
    let mut output = match opts.open(to_path) {
        Ok(f) => f,
        Err(e) => {
            let error = e.raw_os_error().unwrap_or(libc::EIO);
            if error == libc::EEXIST {
                fail(ERROR_FILE_EXISTS);
            } else {
                fail_path(to.as_bytes(), error);
            }
            return false;
        }
    };
    if let Err(e) = std::io::copy(&mut input, &mut output) {
        fail(last_error::from_errno(e.raw_os_error().unwrap_or(libc::EIO)));
        return false;
    }
    let _ = output.set_permissions(meta.permissions());
    if let Ok(mtime) = meta.modified() {
        let _ = output.set_modified(mtime);
    }
    true
}

pub fn create_directory(path: &CStr) -> PlatFileResult {
    let Some(native) = to_native_bytes(path.to_bytes()) else { return PlatFileResult::NativeError };
    match std::fs::create_dir(Path::new(OsStr::from_bytes(native.as_bytes()))) {
        Ok(()) => PlatFileResult::Ok,
        Err(e) => {
            let error = e.raw_os_error().unwrap_or(libc::EIO);
            if error == libc::EEXIST {
                set_last_error(ERROR_ALREADY_EXISTS);
                return PlatFileResult::Exists;
            }
            fail_path(native.as_bytes(), error);
            PlatFileResult::NativeError
        }
    }
}

pub fn remove_directory(path: &CStr) -> bool {
    let Some(native) = to_native_bytes(path.to_bytes()) else { return false };
    if let Err(e) = std::fs::remove_dir(Path::new(OsStr::from_bytes(native.as_bytes()))) {
        let error = e.raw_os_error().unwrap_or(libc::EIO);
        if error == libc::ENOTEMPTY || error == libc::EEXIST {
            fail(ERROR_DIR_NOT_EMPTY);
        } else {
            fail_path(native.as_bytes(), error);
        }
        return false;
    }
    true
}

/// Copies `text` and its terminator to `out` when it fits (GetCurrentDirectory's rule): -> the length without the
/// terminator; when the buffer is too small, the size it needs.
fn copy_or_needed(text: &[u8], out: &mut [u8]) -> u32 {
    if text.len() + 1 > out.len() {
        return text.len() as u32 + 1;
    }
    out[..text.len()].copy_from_slice(text);
    out[text.len()] = 0;
    text.len() as u32
}

pub fn get_current_directory(out: &mut [u8]) -> u32 {
    let Ok(dir) = std::env::current_dir() else {
        fail_errno();
        return 0;
    };
    let Ok(native) = CString::new(dir.as_os_str().as_bytes()) else { return 0 };
    let Some(game) = to_game_form(&native) else { return 0 };
    copy_or_needed(&game, out)
}

pub fn get_temp_directory(out: &mut [u8]) -> u32 {
    let mut native: Vec<u8> = match std::env::var_os("TMPDIR") {
        Some(value) if !value.is_empty() => value.into_encoded_bytes(),
        _ => b"/tmp".to_vec(),
    };
    while native.len() > 1 && native.last() == Some(&b'/') {
        native.pop();
    }
    let canonical_bytes = std::fs::canonicalize(Path::new(OsStr::from_bytes(&native)))
        .map(|p| p.into_os_string().into_encoded_bytes())
        .unwrap_or(native);
    let Ok(canonical) = CString::new(canonical_bytes) else { return 0 };
    let Some(mut game) = to_game_form(&canonical) else { return 0 };
    if game.last() != Some(&b'\\') {
        game.push(b'\\');
    }
    copy_or_needed(&game, out)
}

pub fn create_temp_file(directory: &CStr, prefix: &CStr, out: &mut [u8]) -> bool {
    use std::sync::atomic::{AtomicU32, Ordering};
    static COUNTER: AtomicU32 = AtomicU32::new(0);
    // GetTempFileName(dir, prefix, 0): "<dir>\<first 3 of prefix><4 hex digits>.TMP", created empty
    let mut base: Vec<u8> = directory.to_bytes().to_vec();
    if !base.is_empty() && base.last() != Some(&b'\\') && base.last() != Some(&b'/') {
        base.push(b'\\');
    }
    let prefix: Vec<u8> = prefix.to_bytes().iter().take(3).copied().collect();
    let start =
        (std::process::id().wrapping_mul(7919).wrapping_add(COUNTER.fetch_add(1, Ordering::Relaxed).wrapping_add(1)))
            & 0xFFFF;
    for i in 0..0x10000u32 {
        let unique = start.wrapping_add(i) & 0xFFFF;
        if unique == 0 {
            continue;
        }
        let mut candidate = base.clone();
        candidate.extend_from_slice(&prefix);
        candidate.extend_from_slice(format!("{unique:04X}.TMP").as_bytes());
        if candidate.len() >= PLAT_MAX_PATH || candidate.len() >= out.len() {
            fail(ERROR_FILENAME_EXCED_RANGE);
            return false;
        }
        let Some(native) = to_native_bytes(&candidate) else { return false };
        match std::fs::OpenOptions::new()
            .write(true)
            .create_new(true)
            .open(Path::new(OsStr::from_bytes(native.as_bytes())))
        {
            Ok(_) => {
                out[..candidate.len()].copy_from_slice(&candidate);
                out[candidate.len()] = 0;
                return true;
            }
            Err(e) => {
                let error = e.raw_os_error().unwrap_or(libc::EIO);
                if error != libc::EEXIST {
                    fail_path(native.as_bytes(), error);
                    return false;
                }
            }
        }
    }
    fail(ERROR_FILE_EXISTS);
    false
}

// ---- files

pub fn file_open(path: &CStr, access: u32) -> *mut PlatFile {
    let Some(native) = to_native_bytes(path.to_bytes()) else { return null_mut() };
    let mut opts = std::fs::OpenOptions::new();
    match (access & PLAT_FILE_WRITE != 0, access & PLAT_FILE_READ != 0) {
        (true, true) => {
            opts.read(true).write(true);
        }
        (true, false) => {
            opts.write(true);
        }
        _ => {
            opts.read(true);
        }
    }
    let file = match opts.open(Path::new(OsStr::from_bytes(native.as_bytes()))) {
        Ok(f) => f,
        Err(e) => {
            fail_path(native.as_bytes(), e.raw_os_error().unwrap_or(libc::ENOENT));
            return null_mut();
        }
    };
    if let Ok(meta) = file.metadata() {
        if meta.is_dir() {
            set_last_error(ERROR_ACCESS_DENIED); // CreateFile without FILE_FLAG_BACKUP_SEMANTICS does not open a directory
            return null_mut();
        }
    }
    let id = FILES.lock().unwrap_or_else(|e| e.into_inner()).insert(PlatFile { file });
    without_provenance_mut(id)
}

// ---- PlatFOpen's text mode: CR LF -> LF through an anonymous tmpfile FILE* (see text_mode.rs). Writing is unchanged
// (LF lines, which the game reads back alike).
//
// The whole file is filtered once into an unlinked tmpfile so stdio seeks it natively (rewind, ftell, SEEK_END,
// relative readahead backup) with zero custom cookie callbacks.

/// Reads a game path as raw bytes (resolving Windows-style paths on POSIX), returning `None` on failure.
pub fn read_bytes(path: &[u8]) -> Option<Vec<u8>> {
    let native = to_native_bytes(path)?;
    std::fs::read(Path::new(OsStr::from_bytes(native.as_bytes()))).ok()
}

/// Reads a game path in CRT text mode (CR LF collapsed to LF), returning `None` on failure.
pub fn read_text(path: &[u8]) -> Option<Vec<u8>> {
    read_bytes(path).map(|raw| filter_crlf(&raw))
}

/// Returns whether a game path can be opened for reading.
pub fn file_exists(path: &[u8]) -> bool {
    let Some(native) = to_native_bytes(path) else { return false };
    std::fs::File::open(Path::new(OsStr::from_bytes(native.as_bytes()))).is_ok()
}

pub fn fopen(path: &CStr, mode: &CStr) -> *mut c_void {
    let Some(native) = to_native_bytes(path.to_bytes()) else { return null_mut() };
    let (translated, text_read) = translate_mode(mode.to_bytes());
    if !text_read {
        let Ok(translated) = CString::new(translated) else { return null_mut() };
        // SAFETY: `native` and `translated` are NUL-terminated C strings.
        let stream = unsafe { libc::fopen(native.as_ptr(), translated.as_ptr()) };
        if stream.is_null() {
            fail_errno();
            return null_mut();
        }
        return stream.cast();
    }
    let raw = match std::fs::read(Path::new(OsStr::from_bytes(native.as_bytes()))) {
        Ok(bytes) => bytes,
        Err(error) => {
            if let Some(code) = error.raw_os_error() {
                set_last_error(last_error::from_errno(code));
            } else {
                set_last_error(ERROR_FILE_NOT_FOUND);
            }
            return null_mut();
        }
    };
    let data = filter_crlf(&raw);
    // SAFETY: `tmpfile`, `fwrite`, `fclose`, `rewind` on the freshly created temporary stdio stream.
    unsafe {
        let tmp = libc::tmpfile();
        if tmp.is_null() {
            fail_errno();
            return null_mut();
        }
        if !data.is_empty() && libc::fwrite(data.as_ptr().cast(), 1, data.len(), tmp) != data.len() {
            fail_errno();
            libc::fclose(tmp);
            return null_mut();
        }
        libc::rewind(tmp);
        tmp.cast()
    }
}

pub fn file_create_new(path: &CStr) -> PlatFileResult {
    let Some(native) = to_native_bytes(path.to_bytes()) else { return PlatFileResult::BadPath };
    match std::fs::OpenOptions::new().write(true).create_new(true).open(Path::new(OsStr::from_bytes(native.as_bytes())))
    {
        Ok(_) => PlatFileResult::Ok,
        Err(e) => {
            let error = e.raw_os_error().unwrap_or(libc::EIO);
            if error == libc::EEXIST {
                set_last_error(ERROR_FILE_EXISTS);
                return PlatFileResult::Exists;
            }
            if error == libc::ENOENT || error == libc::ENOTDIR || error == libc::ENAMETOOLONG {
                set_last_error(ERROR_PATH_NOT_FOUND);
                return PlatFileResult::BadPath;
            }
            set_last_error(last_error::from_errno(error));
            PlatFileResult::NativeError
        }
    }
}

pub fn file_close(file: *mut PlatFile) -> bool {
    let id = file as usize;
    if id == 0 {
        fail(ERROR_INVALID_HANDLE);
        return false;
    }
    let removed = FILES.lock().unwrap_or_else(|e| e.into_inner()).slots.remove(&id);
    if removed.is_none() {
        fail(ERROR_INVALID_HANDLE);
        return false;
    }
    true
}

pub fn file_read(file: *mut PlatFile, out: &mut [u8]) -> (bool, u32) {
    let mut table = FILES.lock().unwrap_or_else(|e| e.into_inner());
    let Some(f) = table.slots.get_mut(&(file as usize)) else {
        drop(table);
        fail(ERROR_INVALID_HANDLE);
        return (false, 0);
    };
    let mut done = 0usize;
    while done < out.len() {
        match f.file.read(&mut out[done..]) {
            Ok(0) => break,
            Ok(n) => done += n,
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(e) => {
                let code = e.raw_os_error().unwrap_or(libc::EIO);
                drop(table);
                fail(last_error::from_errno(code));
                return (false, done as u32);
            }
        }
    }
    (true, done as u32)
}

pub fn file_write(file: *mut PlatFile, data: &[u8]) -> (bool, u32) {
    let mut table = FILES.lock().unwrap_or_else(|e| e.into_inner());
    let Some(f) = table.slots.get_mut(&(file as usize)) else {
        drop(table);
        fail(ERROR_INVALID_HANDLE);
        return (false, 0);
    };
    let mut done = 0usize;
    while done < data.len() {
        match f.file.write(&data[done..]) {
            Ok(n) => done += n,
            Err(e) if e.kind() == std::io::ErrorKind::Interrupted => continue,
            Err(e) => {
                let code = e.raw_os_error().unwrap_or(libc::EIO);
                drop(table);
                fail(last_error::from_errno(code));
                return (false, done as u32);
            }
        }
    }
    (true, done as u32)
}

pub fn file_get_size(file: *mut PlatFile) -> u32 {
    let table = FILES.lock().unwrap_or_else(|e| e.into_inner());
    let Some(f) = table.slots.get(&(file as usize)) else {
        drop(table);
        fail(ERROR_INVALID_HANDLE);
        return 0xFFFF_FFFF;
    };
    match f.file.metadata() {
        Ok(meta) => meta.len() as u32,
        Err(e) => {
            let code = e.raw_os_error().unwrap_or(libc::EIO);
            drop(table);
            fail(last_error::from_errno(code));
            0xFFFF_FFFF
        }
    }
}

pub fn file_seek(file: *mut PlatFile, offset: i32, origin: i32) -> u32 {
    let mut table = FILES.lock().unwrap_or_else(|e| e.into_inner());
    let Some(f) = table.slots.get_mut(&(file as usize)) else {
        drop(table);
        fail(ERROR_INVALID_HANDLE);
        return 0xFFFF_FFFF;
    };
    let pos = match origin {
        PLAT_SEEK_BEGIN => {
            if offset < 0 {
                drop(table);
                set_last_error(ERROR_NEGATIVE_SEEK);
                return 0xFFFF_FFFF;
            }
            SeekFrom::Start(offset as u64)
        }
        PLAT_SEEK_CURRENT => SeekFrom::Current(i64::from(offset)),
        _ => SeekFrom::End(i64::from(offset)),
    };
    match f.file.seek(pos) {
        Ok(position) => position as u32,
        Err(e) => {
            let code = e.raw_os_error().unwrap_or(libc::EINVAL);
            drop(table);
            if code == libc::EINVAL {
                set_last_error(ERROR_NEGATIVE_SEEK);
            } else {
                set_last_error(last_error::from_errno(code));
            }
            0xFFFF_FFFF
        }
    }
}

pub fn file_truncate(file: *mut PlatFile) -> bool {
    let mut table = FILES.lock().unwrap_or_else(|e| e.into_inner());
    let Some(f) = table.slots.get_mut(&(file as usize)) else {
        drop(table);
        fail(ERROR_INVALID_HANDLE);
        return false;
    };
    let res = f.file.stream_position().and_then(|pos| f.file.set_len(pos));
    match res {
        Ok(()) => true,
        Err(e) => {
            let code = e.raw_os_error().unwrap_or(libc::EIO);
            drop(table);
            fail(last_error::from_errno(code));
            false
        }
    }
}

pub fn file_get_write_time(file: *mut PlatFile) -> Option<u64> {
    let table = FILES.lock().unwrap_or_else(|e| e.into_inner());
    let Some(f) = table.slots.get(&(file as usize)) else {
        drop(table);
        fail(ERROR_INVALID_HANDLE);
        return None;
    };
    match f.file.metadata() {
        Ok(meta) => Some(file_time(meta.mtime(), meta.mtime_nsec())),
        Err(e) => {
            let code = e.raw_os_error().unwrap_or(libc::EIO);
            drop(table);
            fail(last_error::from_errno(code));
            None
        }
    }
}

pub fn file_map(file: *mut PlatFile) -> (*mut PlatFileMapping, *const c_void) {
    let table = FILES.lock().unwrap_or_else(|e| e.into_inner());
    let Some(f) = table.slots.get(&(file as usize)) else {
        drop(table);
        fail(ERROR_INVALID_HANDLE);
        return (null_mut(), null());
    };
    let len = match f.file.metadata() {
        Ok(meta) => meta.len() as usize,
        Err(e) => {
            let code = e.raw_os_error().unwrap_or(libc::EIO);
            drop(table);
            fail(last_error::from_errno(code));
            return (null_mut(), null());
        }
    };
    if len == 0 {
        drop(table);
        set_last_error(ERROR_FILE_INVALID); // CreateFileMapping of an empty file: ERROR_FILE_INVALID
        return (null_mut(), null());
    }
    let fd = f.file.as_raw_fd();
    // SAFETY: `fd` is a valid open file descriptor and `len > 0`.
    let address = unsafe { libc::mmap(null_mut(), len, libc::PROT_READ, libc::MAP_PRIVATE, fd, 0) };
    drop(table);
    if address == libc::MAP_FAILED {
        fail_errno();
        return (null_mut(), null());
    }
    let id = MAPPINGS
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .insert(PlatFileMapping { address: address.expose_provenance(), length: len });
    (without_provenance_mut(id), address)
}

pub fn file_unmap(mapping: *mut PlatFileMapping, _view: *const c_void) {
    let id = mapping as usize;
    if id != 0 {
        MAPPINGS.lock().unwrap_or_else(|e| e.into_inner()).slots.remove(&id);
    }
}

// ---- directory search

pub fn find_first(pattern: &CStr, out: &mut PlatFindData) -> *mut PlatFind {
    let text = pattern.to_bytes();
    if text.is_empty() {
        set_last_error(ERROR_FILE_NOT_FOUND);
        return null_mut();
    }
    // split the pattern into its directory and its name pattern (the last component)
    let separator = text.iter().rposition(|&c| c == b'\\' || c == b'/');
    let (directory, name): (Vec<u8>, &[u8]) = match separator {
        Some(at) => (text[..=at].to_vec(), &text[at + 1..]),
        None if text.len() >= 2 && text[1] == b':' => {
            let mut volume = text[..2].to_vec();
            volume.push(b'\\');
            (volume, &text[2..])
        }
        None => (b".".to_vec(), text),
    };
    if name.is_empty() {
        set_last_error(ERROR_FILE_NOT_FOUND); // FindFirstFile("dir\") fails
        return null_mut();
    }
    let Some(native) = to_native_bytes(&directory) else { return null_mut() };
    let dir_path = Path::new(OsStr::from_bytes(native.as_bytes()));
    let read_dir = match std::fs::read_dir(dir_path) {
        Ok(rd) => rd,
        Err(e) => {
            let error = e.raw_os_error().unwrap_or(libc::ENOENT);
            if error == libc::ENOENT || error == libc::ENOTDIR {
                set_last_error(ERROR_PATH_NOT_FOUND);
            } else {
                set_last_error(last_error::from_errno(error));
            }
            return null_mut();
        }
    };
    let wild = name.iter().any(|&c| c == b'*' || c == b'?');
    let mut entries: Vec<PlatFindData> = Vec::new();
    let mut push_entry = |entry_name: &[u8], full_path: &Path| {
        let matched = if wild { wildcard_match(name, entry_name) } else { compare_no_case(name, entry_name) == 0 };
        if !matched || entry_name.len() >= PLAT_MAX_PATH {
            return;
        }
        let Ok(meta) = std::fs::metadata(full_path) else {
            return; // a dangling link
        };
        let mut data = PlatFindData { mName: [0; PLAT_MAX_PATH], mAttributes: attributes_of(&meta, entry_name) };
        data.mName[..entry_name.len()].copy_from_slice(entry_name);
        entries.push(data);
    };
    push_entry(b".", dir_path);
    push_entry(b"..", &dir_path.join(".."));
    for item in read_dir.flatten() {
        let fname = item.file_name();
        push_entry(fname.as_bytes(), &item.path());
    }
    entries.sort_by(|a, b| {
        let (left, right) = (name_of(a), name_of(b));
        let c = compare_no_case(left, right);
        if c != 0 {
            c.cmp(&0)
        } else {
            left.cmp(right)
        }
    });
    if entries.is_empty() {
        set_last_error(ERROR_FILE_NOT_FOUND);
        return null_mut();
    }
    *out = entries[0];
    let id = FINDS.lock().unwrap_or_else(|e| e.into_inner()).insert(PlatFind { entries, next: 1 });
    without_provenance_mut(id)
}

fn name_of(entry: &PlatFindData) -> &[u8] {
    let end = entry.mName.iter().position(|&c| c == 0).unwrap_or(PLAT_MAX_PATH);
    &entry.mName[..end]
}

pub fn find_next(find: *mut PlatFind, out: &mut PlatFindData) -> PlatFileResult {
    let mut table = FINDS.lock().unwrap_or_else(|e| e.into_inner());
    let Some(f) = table.slots.get_mut(&(find as usize)) else {
        drop(table);
        set_last_error(ERROR_INVALID_HANDLE);
        return PlatFileResult::NativeError;
    };
    if f.next >= f.entries.len() {
        drop(table);
        set_last_error(ERROR_NO_MORE_FILES);
        return PlatFileResult::NoMore;
    }
    let next = f.next;
    *out = f.entries[next];
    f.next += 1;
    PlatFileResult::Ok
}

pub fn find_close(find: *mut PlatFind) {
    // touches no error state: a failed find_next's error survives
    let id = find as usize;
    if id != 0 {
        FINDS.lock().unwrap_or_else(|e| e.into_inner()).slots.remove(&id);
    }
}
