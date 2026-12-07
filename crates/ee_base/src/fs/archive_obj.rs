//! `FSArchive` whole in Rust (LLE lane round 5): an archive file (`.ssa`: a header, a file table, a tag table and the
//! files, `archive.rs`) opened and mapped, its members found and decompressed, built from a directory walk or a
//! list of files, extracted.

use std::ffi::{c_void, CStr};
use std::io::Write as _;
use std::ptr;

use crate::ustring::find;

use crate::fs::archive::{Archive, FatEntry};
use crate::fs::file::{FsFile, FsWrite};
use crate::fs::memfile::EeFsMemFile;
use crate::fs::spec::*;
use crate::fs::status;

/// cbindgen:ignore
mod code {
    pub const NATIVE_ERROR: i32 = 1;
    pub const ALREADY_EXISTS: i32 = 2;
}

/// cbindgen:ignore
mod sys {
    pub use crate::plat_sys::file::imp::{PlatFileMap, PlatFileUnmap};
}

const FILE: &CStr = c"C:\\EEX\\Low-Level Engine\\File System\\FSArchive.cpp";

/// `ESVERIFY_AT(condition, line)`
fn verify(condition: bool, line: u32, expression: &CStr) {
    if !condition {
        crate::error::verify_bytes(FILE.to_bytes(), line, expression.to_bytes());
    }
}

/// `FSArchive` record.
pub struct EeFsArchiveObj {
    /// `mArchiveFile` (an `FSFileSpec` by value)
    pub archive_file: EeFsSpec,
    /// `mTable`: the file and tag tables
    pub table: *mut Archive,
    /// `mMapping`: `PlatFileMap`'s mapping
    pub mapping: *mut c_void,
    /// `mView`
    pub view: *const u8,
    /// `mViewLength`
    pub view_length: u32,
}

/// The archive file as an `FSFile` for the tables' readers and writers.
struct SpecFile<'a>(&'a mut EeFsSpec);

impl FsFile for SpecFile<'_> {
    fn read_u32(&mut self, value: &mut u32) -> i32 {
        let mut bytes = value.to_le_bytes();
        let r = self.0.read_value_bytes(&mut bytes);
        *value = u32::from_le_bytes(bytes);
        r
    }
    fn read_bytes(&mut self, out: &mut [u8]) -> (i32, u32) {
        self.0.read_bytes(out)
    }
}

impl FsWrite for SpecFile<'_> {
    fn write_u32(&mut self, value: u32) -> i32 {
        self.0.write_value_bytes(&value.to_le_bytes())
    }
    fn write_bytes(&mut self, data: &[u8]) -> (i32, u32) {
        self.0.write_bytes(data)
    }
}

/// A local `EeFsString`, freed on drop.
struct Local(EeFsString);

impl Local {
    fn capacity(capacity: u32) -> Local {
        Local(EeFsString::with_capacity(capacity))
    }
    fn concat(a: &EeFsString, b: &EeFsString) -> Local {
        let mut buf = Vec::with_capacity(a.bytes().len() + b.bytes().len());
        buf.extend_from_slice(a.bytes());
        buf.extend_from_slice(b.bytes());
        Local(EeFsString::from_bytes(&buf))
    }
    fn concat_bytes(a: &EeFsString, b: &[u8]) -> Local {
        let mut buf = Vec::with_capacity(a.bytes().len() + b.len());
        buf.extend_from_slice(a.bytes());
        buf.extend_from_slice(b);
        Local(EeFsString::from_bytes(&buf))
    }
    fn copy_of(a: &EeFsString) -> Local {
        Local(EeFsString::from_bytes(a.bytes()))
    }
    fn text(text: &[u8]) -> Local {
        Local(EeFsString::from_bytes(text))
    }
}

impl Drop for Local {
    fn drop(&mut self) {
        // SAFETY: `self.0` is a live local handle owned by this `Local`.
        unsafe { self.0.free() };
    }
}

/// The startup strings `FSFileSpec`'s constructors read.
#[derive(Clone, Copy)]
struct Startup<'a>(&'a EeFsString, &'a EeFsString);

impl Startup<'_> {
    /// `FSFileSpec()`
    fn spec(self) -> TempSpec {
        let mut s = TempSpec::new();
        s.0.basic_init();
        s.0.init(self.0, self.1);
        s
    }
    /// `FSFileSpec(const UString&)`
    fn spec_of(self, path: &Local) -> TempSpec {
        let mut s = TempSpec::new();
        s.0.basic_init();
        s.0.init_path(&path.0, self.0, self.1);
        s
    }
}

/// `ReadIntoMemoryFile`: the whole open file into the memory file.
fn read_into(file: &mut EeFsSpec, memory: &mut EeFsMemFile) -> i32 {
    let mut length: u32 = 0;
    file.get_length(&mut length);
    let mut buffer = vec![0u8; length as usize];
    let (_, read) = file.read_bytes(&mut buffer);
    memory.write(&buffer[..(read as usize).min(buffer.len())]).0
}

/// `FSMemoryFile::Compress` with its assertion.
fn compress(memory: &mut EeFsMemFile, level: u32) -> (i32, u32) {
    let (result, length) = memory.compress(level);
    if result == 0x15 {
        verify(false, 140, c"NULL == \"PKWARE implode() error!\"");
    }
    (result, length)
}

/// `ComputeCompressedFileLength`: the file's compressed length (0 when it cannot be read).
fn compressed_length(file: &EeFsSpec, level: u32) -> u32 {
    let mut copy = TempSpec::clone_from(file);
    let mut memory = EeFsMemFile::new(1000, true, 1);
    let mut length: u32 = 0;
    let result = memory.open();
    if result != status::OK && result != code::ALREADY_EXISTS {
        memory.close();
        return 0;
    }
    if copy.0.open(FS_ACCESS_READ) != status::OK {
        memory.close();
        return 0;
    }
    if read_into(&mut copy.0, &mut memory) == status::OK {
        let (r, l) = compress(&mut memory, level);
        length = l;
        verify(r == status::OK, 268, c"theResult == keseOK");
    }
    copy.0.close();
    memory.close();
    length
}

/// `ComputeFATFilename`: the file's path relative to the root, into `out` (`Copy` without a resize).
fn fat_name(root: &EeFsSpec, file: &EeFsSpec, out: &mut EeFsString) {
    let root_path = Local::concat(&root.volume, &root.directory);
    let name = Local::concat(&file.volume, &file.directory);
    let name = Local::concat(&name.0, &file.file);
    let mut offset = find(name.0.bytes(), root_path.0.bytes(), 0);
    verify(offset == 0, 296, c"theOffset == 0");
    offset = offset.wrapping_add(root_path.0.length());
    verify(offset < name.0.length(), 298, c"theOffset < theFilename.GetLength()");
    let start = (offset as usize).min(name.0.bytes().len());
    out.assign_bytes(&name.0.bytes()[start..]);
}

/// The C runtime's text-mode stdout the original printed to: on Windows a line ends in CR LF.
struct TextMode<W: std::io::Write>(W);

impl<W: std::io::Write> std::io::Write for TextMode<W> {
    fn write(&mut self, data: &[u8]) -> std::io::Result<usize> {
        if cfg!(windows) {
            for part in data.split_inclusive(|&b| b == b'\n') {
                if let Some(text) = part.strip_suffix(b"\n") {
                    self.0.write_all(text)?;
                    self.0.write_all(b"\r\n")?;
                } else {
                    self.0.write_all(part)?;
                }
            }
        } else {
            self.0.write_all(data)?;
        }
        Ok(data.len())
    }
    fn flush(&mut self) -> std::io::Result<()> {
        self.0.flush()
    }
}

impl EeFsArchiveObj {
    fn table_ref(&self) -> &Archive {
        // SAFETY: `self.table` is initialized by `init` and live until `finish`.
        unsafe { &*self.table }
    }

    fn table_mut(&mut self) -> &mut Archive {
        // SAFETY: `self.table` is initialized by `init` and live until `finish`.
        unsafe { &mut *self.table }
    }

    fn fat(&self) -> Vec<(Vec<u8>, FatEntry)> {
        let mut out = Vec::new();
        self.table_ref().for_each_fat(|name, entry| out.push((name.to_vec(), entry)));
        out
    }

    fn view_bytes(&self) -> &[u8] {
        if self.view.is_null() {
            &[]
        } else {
            // SAFETY: `self.view` is a live mapping of `self.view_length` bytes until `reset`.
            unsafe { std::slice::from_raw_parts(self.view, self.view_length as usize) }
        }
    }

    /// `FSArchive()`'s body: empty tables, nothing mapped.
    pub fn init(&mut self) {
        self.table = Box::into_raw(Box::new(Archive::new()));
        self.mapping = ptr::null_mut();
        self.view = ptr::null();
        self.view_length = 0;
    }

    /// `FSArchive(const FSFileSpec&)`'s body: as [`Self::init`], then the archive file assigned.
    pub fn init_file(&mut self, file: &EeFsSpec) {
        self.init();
        self.archive_file.assign(file);
    }

    /// `~FSArchive()`'s body: closed, the tables freed.
    pub fn finish(&mut self) {
        self.close();
        if !self.table.is_null() {
            // SAFETY: `self.table` was allocated by `Box::into_raw` in `init`.
            drop(unsafe { Box::from_raw(self.table) });
            self.table = ptr::null_mut();
        }
    }

    /// `operator=`: closed, then the other archive's file name (not its contents).
    pub fn assign(&mut self, from: &EeFsArchiveObj) {
        self.close();
        self.archive_file.assign(&from.archive_file);
    }

    /// `SetArchive`: closed, then pointed at another archive file.
    pub fn set_archive(&mut self, file: &EeFsSpec) -> i32 {
        self.close();
        self.archive_file.assign(file);
        status::OK
    }

    /// `Reset`: the view unmapped, the archive file closed, the file table emptied.
    fn reset(&mut self) {
        if !self.mapping.is_null() {
            // SAFETY: `self.mapping` and `self.view` came from `PlatFileMap`.
            unsafe { sys::PlatFileUnmap(self.mapping.cast(), self.view.cast()) };
            self.mapping = ptr::null_mut();
        }
        self.view = ptr::null();
        self.view_length = 0;
        self.archive_file.close();
        self.table_mut().clear_fat();
    }

    /// `Close`: reset and the tags dropped.
    pub fn close(&mut self) -> i32 {
        self.reset();
        self.table_mut().clear_tags();
        status::OK
    }

    /// `Open`: the archive file opened for reading, its header, file table and tags read, the file mapped; the file
    /// closed again on any failure. kErrorAlreadyExists when open.
    pub fn open(&mut self) -> i32 {
        if self.archive_file.is_open {
            return code::ALREADY_EXISTS;
        }
        let mut result = self.archive_file.open(FS_ACCESS_READ);
        if result != status::OK {
            return result;
        }
        // SAFETY: `self.table` is disjoint from `self.archive_file` and live until `finish`.
        let table = unsafe { &mut *self.table };
        result = table.read_header(&mut SpecFile(&mut self.archive_file));
        if result == status::OK {
            result = table.read_fat(&mut SpecFile(&mut self.archive_file));
        }
        if result == status::OK {
            result = table.read_tags(&mut SpecFile(&mut self.archive_file));
        }
        if result == status::OK {
            let mut view: *const c_void = ptr::null();
            let mut length: u32 = 0;
            self.archive_file.get_length(&mut length);
            // SAFETY: `self.archive_file.handle` is an open `PlatFile*`.
            self.mapping = unsafe { sys::PlatFileMap(self.archive_file.handle.cast(), &mut view) }.cast();
            if !self.mapping.is_null() {
                self.view = view.cast();
                self.view_length = length;
            } else {
                record_native();
                result = code::NATIVE_ERROR;
            }
        }
        if result != status::OK {
            self.archive_file.close();
        }
        result
    }

    /// `FindFile`'s search on a lower-cased name: on a hit returns `(status, Some(member))` (always `Some` on a hit,
    /// even when decompression failed); on a miss returns `(status::NOT_FOUND, None)`.
    pub fn find_member(&self, name: &[u8]) -> (i32, Option<EeFsMemFile>) {
        let Some(entry) = self.table_ref().fat_find(name) else {
            return (status::NOT_FOUND, None);
        };
        let (result, file) = Archive::read_member(self.view_bytes(), entry);
        (result, Some(file))
    }

    /// `FindFile`'s names for the member found (`SetVolume`, `SetDirectory`, `SetFile`): the archive's volume, its
    /// directory and file name as a directory, the lower-cased name.
    pub fn name_member(&self, member: &mut EeFsSpec, name: &EeFsString) {
        let file = &self.archive_file;
        member.volume.assign_bytes(file.volume.bytes());
        let directory = Local::concat(&file.directory, &file.file);
        let directory = Local::concat_bytes(&directory.0, b"\\");
        member.directory.assign_bytes(directory.0.bytes());
        member.file.assign_bytes(name.bytes());
    }

    /// Lists all archive member names matching `pattern`.
    pub fn list_matching(&self, pattern: &[u8]) -> Vec<Vec<u8>> {
        self.table_ref().list_matching(pattern).into_iter().map(|s| s.to_vec()).collect()
    }

    /// Sets an archive tag.
    pub fn set_tag(&mut self, name: &[u8], value: &[u8]) {
        self.table_mut().set_tag(name, value);
    }

    /// Reads an archive tag.
    pub fn get_tag(&self, name: &[u8]) -> Option<&[u8]> {
        self.table_ref().get_tag(name)
    }

    /// The table entry for one file: its compressed length under its lower-cased relative name.
    fn add_to_fat(&mut self, root: &EeFsSpec, file: &EeFsSpec, level: u32, name: &mut Local, line: u32) {
        let length = compressed_length(file, level);
        fat_name(root, file, &mut name.0);
        let mut key = Local::copy_of(&name.0);
        if let Some(r) = key.0.as_record_mut() {
            r.change_case(false);
        }
        verify(key.0.length() == name.0.length(), line, c"theKey.GetLength() == theFilename.GetLength()");
        self.table_mut().fat_insert(key.0.bytes(), FatEntry { start: 0, end: 0, length: length as i32 });
    }

    /// `BuildFAT(root, directory, pattern, level, recursive)`: every file under the directory matching the pattern
    /// (recursing when asked) added with its compressed length.
    fn build_fat_walk(
        &mut self,
        root: &EeFsSpec,
        directory: &EeFsSpec,
        pattern: &CStr,
        level: u32,
        recursive: bool,
        startup: Startup<'_>,
    ) -> i32 {
        let mut name = Local::capacity(260);
        let mut dir = TempSpec::clone_from(directory);
        let mut file = startup.spec();
        if !dir.0.is_directory() {
            return status::FAILED;
        }
        let mut r = dir.0.first_file(pattern, &mut file.0, startup.0, startup.1);
        while r == status::OK {
            if !file.0.is_directory() {
                self.add_to_fat(root, &file.0, level, &mut name, 137);
            }
            r = dir.0.next_file(&mut file.0);
        }
        if recursive {
            let mut r = dir.0.first_file(c"*.*", &mut file.0, startup.0, startup.1);
            while r == status::OK {
                if file.0.is_directory() {
                    self.build_fat_walk(root, &file.0, pattern, level, recursive, startup);
                }
                r = dir.0.next_file(&mut file.0);
            }
        }
        status::OK
    }

    /// `WriteFATFiles`: every listed file read, compressed and written at its planned offset.
    fn write_fat_files(&mut self, root: &EeFsSpec, level: u32) -> i32 {
        let entries = self.fat();
        let mut file = TempSpec::clone_from(root);
        let archive_file = &mut self.archive_file;
        let mut result = status::OK;
        for (name, entry) in &entries {
            if result != status::OK {
                break;
            }
            let mut position: i32 = 0;
            archive_file.get_position(&mut position);
            verify(position == entry.start, 1435, c"theFilePosition == theEntry.mStart");
            file.0.file.assign_bytes(name);
            let mut memory = EeFsMemFile::new(1000, true, 1);
            result = memory.open();
            if result == status::OK || result == code::ALREADY_EXISTS {
                result = file.0.open(FS_ACCESS_READ);
                if result == status::OK {
                    result = read_into(&mut file.0, &mut memory);
                    if result == status::OK {
                        let (r, size) = compress(&mut memory, level);
                        result = r;
                        if result == status::OK {
                            verify(size as i32 == entry.length, 1459, c"(int32)theCompressedSize == theEntry.mLength");
                            let (r, wrote) = archive_file.write_bytes(&memory.contents()[..size as usize]);
                            result = r;
                            verify(wrote == size, 1463, c"theAmountWrote == theCompressedSize");
                            archive_file.get_position(&mut position);
                            if entry.length > 0 {
                                verify(position == entry.end + 1, 1468, c"theFilePosition == theEntry.mEnd + 1");
                            } else {
                                verify(position == entry.end, 1472, c"theFilePosition == theEntry.mEnd");
                            }
                        }
                    }
                    file.0.close();
                }
            }
            memory.close();
        }
        result
    }

    /// `CheckFATAfterCreate`: the reopened archive's offsets are consistent and every member reads back.
    fn check_fat(&self) {
        let entries = self.fat();
        let view = self.view_bytes();
        for (i, (_, file)) in entries.iter().enumerate() {
            if file.length == 0 {
                verify(file.end - file.start == file.length, 452, c"theFile.mEnd - theFile.mStart == theFile.mLength");
            } else {
                verify(
                    file.end - file.start + 1 == file.length,
                    456,
                    c"theFile.mEnd - theFile.mStart + 1 == theFile.mLength",
                );
            }
            if let Some((_, next)) = entries.get(i + 1) {
                verify(
                    file.start + file.length == next.start,
                    462,
                    c"theFile.mStart + theFile.mLength == theFAT[i + 1].mFile.mStart",
                );
                if file.length == 0 {
                    verify(file.end == next.start, 465, c"theFile.mEnd == theFAT[i + 1].mFile.mStart");
                } else {
                    verify(file.end + 1 == next.start, 469, c"theFile.mEnd + 1 == theFAT[i + 1].mFile.mStart");
                }
            }
            let _member = Archive::read_member(view, FatEntry { start: file.start, end: 0, length: file.length });
        }
    }

    /// The common end of both `Create`s: offsets planned, the archive file recreated and written, reopened and checked.
    fn finish_create(&mut self, root: &EeFsSpec, level: u32) -> i32 {
        let header_end = {
            let t = self.table_mut();
            let offset = t.tags_size().wrapping_add(t.fat_size()).wrapping_add(12);
            t.set_file_offsets(offset);
            offset
        };
        let _ = header_end;
        self.archive_file.basic_delete();
        self.archive_file.create();
        let result = self.archive_file.open(FS_ACCESS_WRITE);
        if result != status::OK {
            return result;
        }
        // SAFETY: `self.table` is disjoint from `self.archive_file` and live until `finish`.
        let table = unsafe { &*self.table };
        let header_ok = table.write_header(&mut SpecFile(&mut self.archive_file)) == status::OK
            && table.write_fat(&mut SpecFile(&mut self.archive_file)) == status::OK
            && table.write_tags(&mut SpecFile(&mut self.archive_file)) == status::OK;
        if header_ok {
            self.write_fat_files(root, level);
        }
        self.close();
        self.open();
        self.check_fat();
        self.close()
    }

    /// `Create(root, pattern, level, recursive)`: the archive built from the files under the root matching the pattern.
    pub fn create_walk(
        &mut self,
        root: &EeFsSpec,
        pattern: &CStr,
        level: u32,
        recursive: bool,
        startup_volume: &EeFsString,
        startup_directory: &EeFsString,
    ) -> i32 {
        self.reset();
        let startup = Startup(startup_volume, startup_directory);
        let result = self.build_fat_walk(root, root, pattern, level, recursive, startup);
        if result != status::OK {
            return result;
        }
        self.finish_create(root, level)
    }

    /// `Create(root, files, level)`: the archive built from the listed files under the root.
    pub fn create_list(&mut self, root: &EeFsSpec, files: &[EeFsString], level: u32) -> i32 {
        self.reset();
        let mut name = Local::capacity(260);
        let mut file = TempSpec::clone_from(root);
        for f in files {
            file.0.file.assign_bytes(f.bytes());
            self.add_to_fat(root, &file.0, level, &mut name, 213);
        }
        self.finish_create(root, level)
    }

    /// `ExtractAll`: every member written below the destination (its directory made first), with progress lines on
    /// stdout; stops at the first failure.
    pub fn extract_all(
        &self,
        destination: &EeFsSpec,
        startup_volume: &EeFsString,
        startup_directory: &EeFsString,
    ) -> i32 {
        // SAFETY: flushing stdout with NULL is always defined in libc.
        unsafe { libc::fflush(ptr::null_mut()) };
        let mut out = TextMode(std::io::stdout().lock());
        let result = self.extract_all_to(destination, startup_volume, startup_directory, &mut out);
        let _ = out.flush();
        result
    }

    /// [`Self::extract_all`] with its progress lines to `out`.
    pub fn extract_all_to(
        &self,
        destination: &EeFsSpec,
        startup_volume: &EeFsString,
        startup_directory: &EeFsString,
        out: &mut dyn std::io::Write,
    ) -> i32 {
        let startup = Startup(startup_volume, startup_directory);
        let mut result = status::OK;
        let (volume, directory) = (&destination.volume, &destination.directory);
        let view = self.view_bytes();
        for (name, entry) in self.fat() {
            if result != status::OK {
                break;
            }
            let shown = |s: &[u8]| String::from_utf8_lossy(s).into_owned();
            let _ =
                write!(out, "Extracting file {}{}{}...", shown(volume.bytes()), shown(directory.bytes()), shown(&name));
            let name = Local::text(&name);
            let path = Local::concat(volume, directory);
            let path = Local::concat(&path.0, &name.0);
            let mut dir = startup.spec_of(&path);
            dir.0.file.assign_bytes(b"");
            result = dir.0.create_directory();
            if result == code::ALREADY_EXISTS {
                result = status::OK;
            }
            if result != status::OK {
                let _ = writeln!(
                    out,
                    "extraction faild: unable to create directory {}{}",
                    shown(dir.0.volume.bytes()),
                    shown(dir.0.directory.bytes())
                );
                continue;
            }
            let (r, member) = Archive::read_member(view, FatEntry { start: entry.start, end: 0, length: entry.length });
            result = r;
            if result != status::OK {
                let _ = writeln!(out, "extraction failed: unable to read from archive");
                continue;
            }
            let mut output = startup.spec_of(&path);
            result = output.0.create();
            if result == code::ALREADY_EXISTS {
                result = status::OK;
            }
            if result != status::OK {
                let _ = writeln!(out, "extraction failed: unable to create file");
                continue;
            }
            result = output.0.open(FS_ACCESS_WRITE);
            if result != status::OK {
                let _ = writeln!(out, "extraction failed: unable to open file");
                continue;
            }
            let length = member.length() as u32;
            let (r, written) = output.0.write_bytes(member.contents());
            result = r;
            if result == status::OK {
                if written == length {
                    let _ = writeln!(out, "success!");
                } else {
                    let _ = writeln!(out, "extraction failed: unable to write all data to file");
                    result = status::FAILED;
                }
            } else {
                let _ = writeln!(out, "extraction failed: unable to write to file");
            }
            output.0.close();
        }
        result
    }
}

// ------------------------------------------------------------------------------------------- FFI shims (kept intact for Stage 2 callers)

/// `FSArchive()`'s body: empty tables, nothing mapped.
///
/// # Safety
/// `a` is a live record (its archive file constructed).
pub unsafe fn ee_fs_arch_init(a: *mut EeFsArchiveObj) {
    (*a).init();
}

/// `FSArchive(const FSFileSpec&)`'s body: as [`ee_fs_arch_init`], then the archive file assigned.
///
/// # Safety
/// As [`ee_fs_arch_init`]; `file` is a live spec.
pub unsafe fn ee_fs_arch_init_file(a: *mut EeFsArchiveObj, file: *const EeFsSpec) {
    (*a).init_file(&*file);
}

/// `~FSArchive()`'s body: closed, the tables freed.
///
/// # Safety
/// `a` is a live record; its tables are dead afterwards.
pub unsafe fn ee_fs_arch_finish(a: *mut EeFsArchiveObj) {
    (*a).finish();
}

/// `SetArchive`: closed, then pointed at another archive file.
///
/// # Safety
/// `a` is a live record, `file` a live spec.
pub unsafe fn ee_fs_arch_set_archive(a: *mut EeFsArchiveObj, file: *const EeFsSpec) -> i32 {
    (*a).set_archive(&*file)
}

/// `Close`: reset and the tags dropped.
///
/// # Safety
/// `a` is a live record.
pub unsafe fn ee_fs_arch_close(a: *mut EeFsArchiveObj) -> i32 {
    (*a).close()
}

/// `Open`: the archive file opened for reading, its header, file table and tags read, the file mapped.
///
/// # Safety
/// `a` is a live record.
pub unsafe fn ee_fs_arch_open(a: *mut EeFsArchiveObj) -> i32 {
    (*a).open()
}

/// `Create(root, files, level)`: the archive built from the listed files under the root.
///
/// # Safety
/// `a` is a live record, `root` a live spec, `files` an array of `count` live `UString`s.
pub unsafe fn ee_fs_arch_create_list(
    a: *mut EeFsArchiveObj,
    root: *const EeFsSpec,
    files: *const EeFsString,
    count: usize,
    level: u32,
) -> i32 {
    let slice = if count == 0 { &[] } else { std::slice::from_raw_parts(files, count) };
    (*a).create_list(&*root, slice, level)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::fs::spec::tests::text;

    fn archive(file: &EeFsSpec) -> Box<EeFsArchiveObj> {
        let mut a = Box::new(EeFsArchiveObj {
            archive_file: TempSpec::new().into_inner(),
            table: ptr::null_mut(),
            mapping: ptr::null_mut(),
            view: ptr::null(),
            view_length: 0,
        });
        a.init_file(file);
        a
    }

    #[test]
    fn an_archive_round_trips_through_a_real_directory() {
        let dir = std::env::temp_dir().join(format!("ee_fs_arch_unit_{}", std::process::id()));
        let _ = std::fs::remove_dir_all(&dir);
        let (sub_dir, sub_file) = if cfg!(windows) { ("Sub", "B.dat") } else { ("sub", "b.dat") };
        std::fs::create_dir_all(dir.join("in").join(sub_dir)).unwrap();
        std::fs::write(dir.join("in").join("a.txt"), b"hello hello hello hello hello").unwrap();
        std::fs::write(dir.join("in").join(sub_dir).join(sub_file), vec![7u8; 5000]).unwrap();
        std::fs::write(dir.join("in").join("empty.txt"), b"").unwrap();
        let native = format!("{}{}", dir.display(), std::path::MAIN_SEPARATOR);
        let game = if cfg!(windows) { native.clone() } else { format!("C:{}", native.replace('/', "\\")) };
        let (v, d) = (text(&game[..2]), text(&game[2..]));
        let (vin, din) = (text(&game[..2]), text(&format!("{}in\\", &game[2..])));
        let startup = Startup(&v, &d);
        let mut file = startup.spec();
        file.0.file.assign_bytes(b"t.ssa");
        let mut root = startup.spec();
        root.0.init(&vin, &din);
        let mut a = archive(&file.0);
        a.set_tag(b"Name", b"value");
        assert_eq!(a.create_walk(&root.0, c"*.*", 0x1000, true, &v, &d), 0);
        assert_eq!(a.open(), 0);
        assert_eq!(a.open(), code::ALREADY_EXISTS);
        assert_eq!(a.get_tag(b"Name"), Some(&b"value"[..]));
        let names: Vec<Vec<u8>> = a.fat().into_iter().map(|(n, _)| n).collect();
        assert_eq!(names, vec![b"a.txt".to_vec(), b"empty.txt".to_vec(), b"sub\\b.dat".to_vec()]);
        let (r, member) = a.find_member(b"sub\\b.dat");
        assert_eq!(r, 0);
        assert_eq!(member.unwrap().contents(), &vec![7u8; 5000][..]);
        let (r, member) = a.find_member(b"none");
        assert_eq!(r, status::NOT_FOUND);
        assert!(member.is_none());
        let mut out = startup.spec();
        out.0.init(&v, &text(&format!("{}out\\", &game[2..])));
        out.0.create_directory();
        let mut sub_out = startup.spec();
        sub_out.0.init(&v, &text(&format!("{}out\\sub\\", &game[2..])));
        sub_out.0.create_directory();
        assert_eq!(a.extract_all(&out.0, &v, &d), 0);
        assert_eq!(std::fs::read(dir.join("out").join("sub").join("b.dat")).unwrap(), vec![7u8; 5000]);
        a.finish();
        drop(TempSpec(a.archive_file));
        crate::plat_core::test_remove_dir(&dir);
    }
}
