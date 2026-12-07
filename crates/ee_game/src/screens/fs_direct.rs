//! The screens' file calls Rust answers itself (LLE/UI round 12): the calls of
//! [`Cpp`](crate::screens::game_cpp::Cpp) marked `= fs_direct::name` in game_cpp.rs, each a one-statement shim of
//! `UI Events/EEScreens.cpp` on a C++ `FSFileSpec`, `FSPath` or `FSArchive`: the classes are their Rust records
//! (ee_base fs spec.rs `EeFsSpec`, path_obj.rs `EeFsPath` behind the path's reference count, archive_obj.rs
//! `EeFsArchiveObj`), so the member calls are ee_base's own functions on them. The archives the screens make and
//! delete are Rust-made (their file spec made and finished as `FSFileSpec`'s constructor and destructor do); the
//! file specs the shims kept in scratch slots are made in place by [`make_spec`], as `FSFileSpec()`.

use core::ffi::{c_char, c_void};

use ee_base::fs::archive_obj::{self, EeFsArchiveObj};
use ee_base::fs::cppfile;
use ee_base::fs::path_obj::{self, EeFsPath};
use ee_base::fs::spec::{self, EeFsSpec, EeFsString, TempSpec};
use ee_base::ustring::{ee_ustring_assign, ee_ustring_assign_text, ee_ustring_init_text, ee_ustring_startup_path};

use crate::gamecpp::globals::get;
use crate::screens::game_cpp::{EeScreensShimOut, EeScreensShimPtrOut, EeScreensShimText};
use crate::screens::scratch::{ee_screens_scratch, EeScreensScratch as S};

/// `gStartupVolume` (`directory` false) or `gStartupDirectory`.
fn startup(directory: bool) -> *const EeFsString {
    ee_ustring_startup_path(directory) as *const EeFsString
}

/// A shim's text cut at its first NUL, NUL-terminated (`UString(std::string(bytes).c_str())`'s).
fn c_text(t: EeScreensShimText) -> Vec<u8> {
    let bytes = if t.len == 0 || t.ptr.is_null() {
        &[][..]
    } else {
        // SAFETY: a shim's text lives for the call it is handed to
        unsafe { core::slice::from_raw_parts(t.ptr, t.len) }
    };
    bytes.iter().copied().take_while(|&b| b != 0).chain([0]).collect()
}

fn spec_of(s: usize) -> *mut EeFsSpec {
    s as *mut EeFsSpec
}

/// A temporary `UString` of the text (freed on drop).
struct Str(EeFsString);

impl Str {
    fn of(text: &[u8]) -> Str {
        let z: Vec<u8> = text.iter().copied().take_while(|&b| b != 0).chain([0]).collect();
        let mut s = EeFsString::blank();
        // SAFETY: a record to initialise, a C string
        unsafe { ee_ustring_init_text(s.us(), z.as_ptr().cast::<c_char>()) };
        Str(s)
    }
}

impl Drop for Str {
    fn drop(&mut self) {
        // SAFETY: this temporary's own record
        unsafe { self.0.free() };
    }
}

// ---- the file specs

/// `FSFileSpec()` in place (the scratch slots' maker): three `UString(256)`, the startup volume and directory, no
/// file, closed.
///
/// # Safety
/// `at` is writable for an `EeFsSpec`.
unsafe fn make_spec(at: *mut c_void) {
    let s = at as *mut EeFsSpec;
    // SAFETY: the contract; a fresh record (the slot's zeroed memory) written whole, then initialised
    unsafe {
        let fresh = core::mem::ManuallyDrop::new(TempSpec::new());
        core::ptr::copy_nonoverlapping(&fresh.0, s, 1);
        spec::ee_fs_basic_init(s);
        spec::ee_fs_spec_init(s, startup(false), startup(true));
    }
}

/// The `FSFileSpec` scratch slot (made at its first use, as `EEScratch<FSFileSpec>`).
pub(crate) fn spec_slot(slot: S) -> *mut EeFsSpec {
    // SAFETY: the slot holds an FSFileSpec, made by make_spec or C++'s EEScratchMake<FSFileSpec> (the same object)
    unsafe {
        ee_screens_scratch(slot, core::mem::size_of::<EeFsSpec>(), core::mem::align_of::<EeFsSpec>(), Some(make_spec))
            as *mut EeFsSpec
    }
}

/// `*spec = FSFileSpec()`: closed, the startup volume and directory, no file.
pub(crate) fn spec_reset(s: *mut EeFsSpec) {
    let mut fresh = TempSpec::new();
    // SAFETY: a live spec; the temporary made and assigned from as FSFileSpec()'s (TempSpec's drop is ~FSFileSpec())
    unsafe {
        spec::ee_fs_basic_init(&mut fresh.0);
        spec::ee_fs_spec_init(&mut fresh.0, startup(false), startup(true));
        spec::ee_fs_spec_assign(s, &fresh.0);
    }
}

/// `spec->SetVolume(gStartupVolume)`.
pub(crate) fn set_volume_startup(s: *mut EeFsSpec) {
    // SAFETY: a live spec; the startup volume is Rust-owned for the process
    unsafe { ee_ustring_assign((*s).volume.us(), (*startup(false)).usc()) }
}

/// `spec->SetDirectory(gStartupDirectory + tail)`.
pub(crate) fn set_directory_startup(s: *mut EeFsSpec, tail: &[u8]) {
    // SAFETY: the startup directory is Rust-owned for the process
    let mut d = unsafe { (*startup(true)).bytes() }.to_vec();
    d.extend(tail.iter().copied().take_while(|&b| b != 0));
    d.push(0);
    // SAFETY: a live spec; a C string
    unsafe { ee_ustring_assign_text((*s).directory.us(), d.as_ptr().cast::<c_char>()) }
}

/// `spec->SetFile(text)`.
fn set_file(s: *mut EeFsSpec, t: EeScreensShimText) {
    let z = c_text(t);
    // SAFETY: a live spec; a C string
    unsafe { ee_ustring_assign_text((*s).file.us(), z.as_ptr().cast::<c_char>()) }
}

/// `EEShimOut(out, spec->GetFile())`.
pub(crate) fn spec_file(s: usize, o: EeScreensShimOut) {
    // SAFETY: a live spec
    let b = unsafe { (*spec_of(s)).file.bytes() };
    // SAFETY: an out text is a live Vec<u8> for the call
    unsafe { crate::screens::game_cpp::ee_screens_shim_out(o.0, b.as_ptr(), b.len()) }
}

pub(crate) fn spec_set_file(s: usize, t: EeScreensShimText) {
    set_file(spec_of(s), t)
}

pub(crate) fn spec_set_volume_startup(s: usize) {
    set_volume_startup(spec_of(s))
}

pub(crate) fn spec_set_directory_startup(s: usize, t: EeScreensShimText) {
    set_directory_startup(spec_of(s), &c_text(t))
}

/// `spec->Open(kFileAccessRead)`.
pub(crate) fn spec_open_read(s: usize) -> i32 {
    // SAFETY: a live C++ file
    unsafe { cppfile::file_open(s as *mut c_void, 1) as i32 }
}

/// `spec->Close()`.
pub(crate) fn spec_close(s: usize) {
    // SAFETY: a live C++ file
    unsafe { cppfile::file_close(s as *mut c_void) };
}

/// `spec->Delete()`.
pub(crate) fn spec_delete_file(s: usize) -> i32 {
    // SAFETY: a live C++ file
    unsafe { cppfile::file_delete(s as *mut c_void) as i32 }
}

/// `spec->Create()`.
pub(crate) fn spec_create(s: usize) {
    // SAFETY: a live C++ file
    unsafe { cppfile::file_create(s as *mut c_void) };
}

fn fopen(s: usize, mode: &core::ffi::CStr) -> i32 {
    // SAFETY: a live C++ file; a C string
    unsafe { cppfile::ee_fs_file_fopen(spec_of(s), mode.as_ptr()) as i32 }
}

/// `spec->FOpen("a+")`.
pub(crate) fn spec_fopen_append(s: usize) -> i32 {
    fopen(s, c"a+")
}

/// `spec->FOpen("r")`.
pub(crate) fn tt_spec_fopen_read(s: usize) -> i32 {
    fopen(s, c"r")
}

/// `search->GetFirstFile(UString(pattern), *found)`.
pub(crate) fn spec_first_file(search: usize, pattern: EeScreensShimText, found: usize) -> i32 {
    let p = c_text(pattern);
    // SAFETY: two live C++ files (different ones), a C string, the startup strings
    unsafe {
        cppfile::ee_fs_file_first_file(
            spec_of(search),
            p.as_ptr().cast::<c_char>(),
            spec_of(found),
            startup(false),
            startup(true),
        ) as i32
    }
}

/// `search->GetNextFile(*found)`.
pub(crate) fn spec_next_file(search: usize, found: usize) -> i32 {
    // SAFETY: two live C++ files
    unsafe { cppfile::ee_fs_file_next_file(spec_of(search), spec_of(found)) as i32 }
}

// ---- the search paths (an `FSPath`: the reference-counted object over its Rust path)

/// The Rust path of a C++ `FSPath*`.
fn path_of(path: usize) -> *mut EeFsPath {
    // SAFETY: a live FSPath: the reference count's head, then its Rust path (the layout the GE objects share)
    unsafe { ee_render::ge::cppobj::counted::<EeFsPath>(path) }
}

/// `path->AddDirectory(*spec, true)`.
pub(crate) fn path_add_directory(path: usize, s: usize) {
    // SAFETY: a live path and spec
    unsafe { path_obj::ee_fs_path_add_directory(path_of(path), spec_of(s), true) }
}

/// The `FSPath*` of the scratch slot `slot` (an array of `count` paths), entry `index`.
fn path_slot(slot: S, count: usize, index: usize) -> usize {
    // SAFETY: the slot holds `count` plain pointers (zeros until set)
    unsafe {
        let p = ee_screens_scratch(slot, count * core::mem::size_of::<usize>(), core::mem::align_of::<usize>(), None)
            as *const usize;
        *p.add(index.min(count - 1))
    }
}

/// The scratch slot `slot` (an array of `count` plain pointers), entry `index`, set to `value`.
fn slot_set(slot: S, count: usize, index: usize, value: usize) {
    // SAFETY: the slot holds `count` plain pointers
    unsafe {
        let p = ee_screens_scratch(slot, count * core::mem::size_of::<usize>(), core::mem::align_of::<usize>(), None)
            as *mut usize;
        *p.add(index.min(count - 1)) = value;
    }
}

/// `new FSPath` (Rust-made since LLE/UI round 13: ee_base path_obj.rs `path_object_new`; freed by its kind).
pub(crate) fn path_new() -> usize {
    path_obj::path_object_new() as usize
}
/// `EEScratch<FSPath*[2]>(kScratchCampaignEditorPaths)[index] = new FSPath`.
pub(crate) fn cem_path_new(index: u32) {
    slot_set(S::kScratchCampaignEditorPaths, 2, index as usize, path_new());
}
/// `EEScratch<FSPath*>(kScratchTextPath) = new FSPath`.
pub(crate) fn tt_cf_path_new() {
    slot_set(S::kScratchTextPath, 1, 0, path_new());
}

/// `new FSFileSpec` (made by the C++ calls table every path has: ee_base path_obj.rs `spec_object_new`).
pub(crate) fn spec_new() -> usize {
    path_obj::spec_object_new() as usize
}
/// `FSDeleteFile(spec)` (a memory file too; NULL: nothing).
pub(crate) fn spec_delete(s: usize) {
    if s != 0 {
        // SAFETY: a live C++ file the caller owns, not used again
        unsafe { path_obj::delete_found_file(s as *mut c_void) }
    }
}
/// `FSDeleteFile(EEScratch<FSFileSpec*>(kScratchCampaignEditorSpec))`.
pub(crate) fn cem_spec_delete() {
    spec_delete(path_slot(S::kScratchCampaignEditorSpec, 1, 0));
}

// ---- the saved game headers (`new EEPSaveGameHeader`, `delete header`: the save/load host's, gamecpp persist)

/// `new EEPSaveGameHeader`.
pub(crate) fn header_new() -> usize {
    crate::gamecpp::persist_parts::hdr_new_usize()
}
/// `delete header`.
pub(crate) fn header_delete(header: usize) {
    crate::gamecpp::persist_parts::hdr_delete_usize(header);
}
/// `EEScratch<EEPSaveGameHeader*>(kScratchLobbyHeader) = new EEPSaveGameHeader`.
pub(crate) fn lobby_header_new() {
    slot_set(S::kScratchLobbyHeader, 1, 0, header_new());
}
/// `delete EEScratch<EEPSaveGameHeader*>(kScratchLobbyHeader)`.
pub(crate) fn lobby_header_delete() {
    header_delete(path_slot(S::kScratchLobbyHeader, 1, 0));
}

// ---- the game's other objects the screens make and delete (the game host's makers, gamecpp)

/// `static_cast<EEAction*>(new EEARemovePlayer(slot))`.
pub(crate) fn remove_player_new(slot: u8) -> usize {
    crate::gamecpp::app_direct::remove_player_action(slot, false)
}
/// `EEScratch<EEGameOptionsPlayer*>(kScratchLobbyBoot) = new EEGameOptionsPlayer`.
pub(crate) fn lobby_boot_new() {
    slot_set(S::kScratchLobbyBoot, 1, 0, crate::gamecpp::h(crate::gamecpp::O::OptionsPlayerNew, 0, &[]) as usize);
}
/// `delete EEScratch<EEGameOptionsPlayer*>(kScratchLobbyBoot)`.
pub(crate) fn lobby_boot_delete() {
    crate::gamecpp::h(crate::gamecpp::O::OptionsPlayerDelete, path_slot(S::kScratchLobbyBoot, 1, 0), &[]);
}
/// `EEScratch<EECampaignProgress*>(kScratchTextProgress) = new EECampaignProgress`.
pub(crate) fn tt_cs_progress_new() {
    slot_set(S::kScratchTextProgress, 1, 0, crate::gamecpp::h(crate::gamecpp::O::CampaignProgressNew, 0, &[]) as usize);
}
/// `delete EEScratch<EECampaignProgress*>(kScratchTextProgress)`.
pub(crate) fn tt_cs_progress_delete() {
    crate::gamecpp::h(crate::gamecpp::O::CampaignProgressDelete, path_slot(S::kScratchTextProgress, 1, 0), &[]);
}

/// `EEScratch<FSPath*[2]>(kScratchCampaignEditorPaths)[index]->Dereference()`.
pub(crate) fn cem_path_dereference(index: u32) {
    crate::screens::obj_direct::ref_release(path_slot(S::kScratchCampaignEditorPaths, 2, index as usize));
}
/// `EEScratch<FSPath*>(kScratchTextPath)->Dereference()`.
pub(crate) fn tt_cf_path_dereference() {
    crate::screens::obj_direct::ref_release(path_slot(S::kScratchTextPath, 1, 0));
}
/// `EEScratch<FSPath*[2]>(kScratchCampaignEditorPaths)[index]->AddDirectory(EEScratch<FSFileSpec>(kScratchCampaignEditorDirectory), true)`.
pub(crate) fn cem_path_add(index: u32) {
    let path = path_slot(S::kScratchCampaignEditorPaths, 2, index as usize);
    path_add_directory(path, spec_slot(S::kScratchCampaignEditorDirectory) as usize);
}

/// `EEScratch<FSPath*>(kScratchTextPath)->AddDirectory(EEScratch<FSFileSpec>(kScratchTextDirectory), true)`.
pub(crate) fn tt_cf_path_add() {
    let path = path_slot(S::kScratchTextPath, 1, 0);
    path_add_directory(path, spec_slot(S::kScratchTextDirectory) as usize);
}

/// `gDataPath->FindFile(UString(file), *spec)`.
pub(crate) fn data_find_file(file: EeScreensShimText, out: EeScreensShimPtrOut) -> i32 {
    let name = Str::of(&c_text(file));
    let path = path_of(get!(gDataPath) as usize);
    // SAFETY: the game's data path (set before the screens run); the out pointer of the call
    unsafe { path_obj::ee_fs_path_find_file(path, &name.0, out.0 as *mut *mut EeFsSpec, core::ptr::null_mut()) as i32 }
}

/// `gDataPath->AddArchive(*archive, true)`.
pub(crate) fn data_add_archive(archive: usize) {
    let path = path_of(get!(gDataPath) as usize);
    // SAFETY: the game's data path and a live archive (copied into the path)
    unsafe { path_obj::ee_fs_path_add_archive(path, archive as *const EeFsArchiveObj, true) }
}

// ---- the archives (Rust-made: `new FSArchive`, `new FSArchive(spec)`, `delete archive`)

/// `new FSArchive` (`spec` NULL) or `new FSArchive(*spec)`.
fn archive_make(s: *const EeFsSpec) -> usize {
    // SAFETY: the record written whole: its file spec as FSFileSpec(), then the archive's members
    unsafe {
        let a: *mut EeFsArchiveObj = Box::into_raw(Box::new(core::mem::MaybeUninit::<EeFsArchiveObj>::uninit())).cast();
        make_spec(core::ptr::addr_of_mut!((*a).archive_file).cast());
        if s.is_null() {
            archive_obj::ee_fs_arch_init(a);
        } else {
            archive_obj::ee_fs_arch_init_file(a, s);
        }
        a as usize
    }
}

/// `delete archive` of one [`archive_make`] made: closed, its tables and its file spec freed.
fn archive_free(archive: usize) {
    if archive == 0 {
        return;
    }
    let a = archive as *mut EeFsArchiveObj;
    // SAFETY: a Rust-made archive, dead afterwards
    unsafe {
        archive_obj::ee_fs_arch_finish(a);
        let f = core::ptr::addr_of_mut!((*a).archive_file);
        spec::ee_fs_spec_finish(f);
        (*f).volume.free();
        (*f).directory.free();
        (*f).file.free();
        drop(Box::from_raw(a as *mut core::mem::MaybeUninit<EeFsArchiveObj>));
    }
}

pub(crate) fn archive_new() -> usize {
    archive_make(core::ptr::null())
}

pub(crate) fn archive_delete(archive: usize) {
    archive_free(archive)
}

/// `archive->SetArchive(*spec)`.
pub(crate) fn archive_set(archive: usize, s: usize) {
    // SAFETY: a live archive and spec
    unsafe { archive_obj::ee_fs_arch_set_archive(archive as *mut EeFsArchiveObj, spec_of(s)) };
}

/// `new FSArchive(*EEScratch<FSFileSpec*>(kScratchCampaignEditorSpec))`.
pub(crate) fn cem_archive_new() -> usize {
    let s = path_slot(S::kScratchCampaignEditorSpec, 1, 0);
    archive_make(s as *const EeFsSpec)
}

pub(crate) fn cem_archive_open(archive: usize) -> i64 {
    // SAFETY: a live archive
    unsafe { archive_obj::ee_fs_arch_open(archive as *mut EeFsArchiveObj) as i64 }
}

pub(crate) fn cem_archive_close(archive: usize) {
    // SAFETY: a live archive
    unsafe { archive_obj::ee_fs_arch_close(archive as *mut EeFsArchiveObj) };
}

pub(crate) fn cem_archive_delete(archive: usize) {
    archive_free(archive)
}

// ---- the campaign editor's and the custom campaigns' directories (scratch specs)

pub(crate) fn cem_delete_reset() {
    spec_reset(spec_slot(S::kScratchCEMDelete))
}

pub(crate) fn cem_delete_volume() {
    set_volume_startup(spec_slot(S::kScratchCEMDelete))
}

pub(crate) fn cem_delete_directory() {
    set_directory_startup(spec_slot(S::kScratchCEMDelete), b"data\\Campaigns\\")
}

pub(crate) fn cem_delete_file(t: EeScreensShimText) {
    set_file(spec_slot(S::kScratchCEMDelete), t)
}

/// `EEScratch<FSFileSpec>(kScratchCEMDelete).Delete() == kErrorOK`.
pub(crate) fn cem_delete() -> bool {
    // SAFETY: the live scratch spec
    unsafe { cppfile::file_delete(spec_slot(S::kScratchCEMDelete).cast()) == 0_i32 }
}

pub(crate) fn cem_directory_volume() {
    set_volume_startup(spec_slot(S::kScratchCampaignEditorDirectory))
}

pub(crate) fn cem_directory_scenarios() {
    set_directory_startup(spec_slot(S::kScratchCampaignEditorDirectory), b"data\\Scenarios\\")
}

pub(crate) fn cem_directory_campaigns() {
    set_directory_startup(spec_slot(S::kScratchCampaignEditorDirectory), b"data\\Campaigns\\")
}

pub(crate) fn tt_cf_directory_reset() {
    spec_reset(spec_slot(S::kScratchTextDirectory))
}

pub(crate) fn tt_cf_directory_volume() {
    set_volume_startup(spec_slot(S::kScratchTextDirectory))
}

pub(crate) fn tt_cf_directory_campaigns() {
    set_directory_startup(spec_slot(S::kScratchTextDirectory), b"data\\Campaigns\\")
}

// ---- the campaign editor's scenario file (`EEScratch<FSMemoryFile*>(kScratchCampaignEditorFile)`: any C++ file)

fn cem_file() -> usize {
    path_slot(S::kScratchCampaignEditorFile, 1, 0)
}

/// `file->Open(kFileAccessRead)`.
pub(crate) fn cem_file_open() -> i64 {
    // SAFETY: the editor's live file
    unsafe { cppfile::file_open(cem_file() as *mut c_void, 1) as i64 }
}

/// `file->GetLength(*length)`.
pub(crate) fn cem_file_length(length: crate::screens::game_cpp::EeScreensShimULongOut) -> i64 {
    // SAFETY: the editor's live file; the out number of the call
    unsafe { cppfile::file_length(cem_file() as *mut c_void, length.0) as i64 }
}

/// `file->Read(EEScratch<unsigned char>(kScratchCEMByte))`.
pub(crate) fn cem_file_read() {
    // SAFETY: the plain one-byte slot
    let byte = unsafe { &mut *(ee_screens_scratch(S::kScratchCEMByte, 1, 1, None) as *mut u8) };
    cppfile::CppFile(cem_file() as *mut c_void).read_u8(byte);
}

/// `file->Close()`.
pub(crate) fn cem_file_close() {
    // SAFETY: the editor's live file
    unsafe { cppfile::file_close(cem_file() as *mut c_void) };
}

/// `ee_gamecpp_entry_file_checksum(&EEScratch<FSFileSpec>(kScratchCampaignEditorDirectory), &UString(text +
/// gScenarioExtension), 0)`: the campaign editor's scenario files' checksum.
pub(crate) fn cem_file_checksum(t: EeScreensShimText) -> u64 {
    let mut pattern: Vec<u8> = c_text(t);
    pattern.pop();
    crate::screens::str_direct::scenario_extension(EeScreensShimOut::of(&mut pattern));
    let pattern = Str::of(&pattern);
    let directory = spec_slot(S::kScratchCampaignEditorDirectory);
    // SAFETY: the live scratch spec and this call's string
    unsafe {
        crate::gamecpp::entry::ee_gamecpp_entry_file_checksum(
            directory.cast(),
            core::ptr::from_ref(&pattern.0).cast(),
            0,
        ) as u64
    }
}
