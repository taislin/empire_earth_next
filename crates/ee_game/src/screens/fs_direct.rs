//! The screens' file calls Rust answers itself (LLE/UI round 12): the calls of
//! [`Cpp`](crate::screens::game_cpp::Cpp) marked `= fs_direct::name` in game_cpp.rs, each a one-statement shim of
//! `UI Events/EEScreens.cpp` on a C++ `FSFileSpec`, `FSPath` or `FSArchive`: the classes are their Rust records
//! (ee_base fs spec.rs `EeFsSpec`, path_obj.rs `EeFsPath` behind the path's reference count, archive_obj.rs
//! `EeFsArchiveObj`), so the member calls are ee_base's own functions on them. The archives the screens make and
//! delete are Rust-made (their file spec made and finished as `FSFileSpec`'s constructor and destructor do); the
//! file specs the shims kept in scratch slots are made in place by [`make_spec`], as `FSFileSpec()`.

use core::ffi::c_void;

use ee_base::fs::archive_obj::{self, EeFsArchiveObj};
use ee_base::fs::cppfile::CppFile;
use ee_base::fs::path_obj::{self, EeFsPath};
use ee_base::fs::spec::{EeFsSpec, TempSpec};
use ee_base::ustring::{startup_path, OwnedUString};

use crate::gamecpp::globals::get;
use crate::screens::game_cpp::{EeScreensShimOut, EeScreensShimPtrOut, EeScreensShimText};
use crate::screens::scratch::{ee_screens_scratch, plain_slot, slot_get, EeScreensScratch as S};

/// A shim's text cut at its first NUL, NUL-terminated (`UString(std::string(bytes).c_str())`'s).
fn c_text(t: EeScreensShimText) -> Vec<u8> {
    let bytes = t.bytes();
    bytes.iter().copied().take_while(|&b| b != 0).chain([0]).collect()
}

fn spec_of(s: usize) -> *mut EeFsSpec {
    s as *mut EeFsSpec
}

// ---- the file specs

/// `FSFileSpec()` in place (the scratch slots' maker): three `UString(256)`, the startup volume and directory, no
/// file, closed.
///
/// # Safety
/// `at` is writable for an `EeFsSpec`.
unsafe fn make_spec(at: *mut c_void) {
    // SAFETY: the scratch constructor receives storage for one fresh spec.
    unsafe { at.cast::<EeFsSpec>().write(TempSpec::startup().into_inner()) };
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
    CppFile(s.cast()).as_file_mut().as_spec_mut().assign(&TempSpec::startup().0);
}

/// `spec->SetVolume(gStartupVolume)`.
pub(crate) fn set_volume_startup(s: *mut EeFsSpec) {
    CppFile(s.cast()).as_file_mut().as_spec_mut().volume.assign(startup_path(false));
}

/// `spec->SetDirectory(gStartupDirectory + tail)`.
pub(crate) fn set_directory_startup(s: *mut EeFsSpec, tail: &[u8]) {
    let mut d = startup_path(true).bytes().to_vec();
    d.extend_from_slice(tail);
    CppFile(s.cast()).as_file_mut().as_spec_mut().directory.assign_bytes(&d);
}

/// `spec->SetFile(text)`.
fn set_file(s: *mut EeFsSpec, t: EeScreensShimText) {
    CppFile(s.cast()).as_file_mut().as_spec_mut().file.assign_bytes(&c_text(t));
}

/// `EEShimOut(out, spec->GetFile())`.
pub(crate) fn spec_file(s: usize, o: EeScreensShimOut) {
    let file = CppFile(s as *mut c_void);
    let b = file.file_name_bytes();
    o.0.extend_from_slice(b);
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
    CppFile(s as *mut c_void).open(1)
}

/// `spec->Close()`.
pub(crate) fn spec_close(s: usize) {
    CppFile(s as *mut c_void).close();
}

/// `spec->Delete()`.
pub(crate) fn spec_delete_file(s: usize) -> i32 {
    CppFile(s as *mut c_void).delete()
}

/// `spec->Create()`.
pub(crate) fn spec_create(s: usize) {
    CppFile(s as *mut c_void).create();
}

fn fopen(s: usize, mode: &core::ffi::CStr) -> i32 {
    CppFile(s as *mut c_void).as_file_mut().fopen(mode)
}

/// `spec->FOpen("a+")`.
pub(crate) fn spec_fopen_append(s: usize) -> i32 {
    fopen(s, c"a+")
}

/// `spec->FOpen("r")`.
pub(crate) fn tt_spec_fopen_read(s: usize) -> i32 {
    fopen(s, c"r")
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

/// Only the campaign editor stores two paths. Larger indices select the last entry.
fn campaign_path(index: u32) -> usize {
    slot_get::<[usize; 2]>(S::kScratchCampaignEditorPaths)[index.min(1) as usize]
}

fn slot_set(slot: S, value: usize) {
    // SAFETY: each single-handle slot stores one pointer-sized value.
    unsafe { plain_slot::<usize>(slot).write(value) };
}

/// `new FSPath` (Rust-made since LLE/UI round 13: ee_base path_obj.rs `path_object_new`; freed by its kind).
pub(crate) fn path_new() -> usize {
    path_obj::path_object_new() as usize
}
/// `EEScratch<FSPath*[2]>(kScratchCampaignEditorPaths)[index] = new FSPath`.
pub(crate) fn cem_path_new(index: u32) {
    let path = path_new();
    // SAFETY: the campaign editor owns both pointer-sized entries in this slot.
    let paths = unsafe { &mut *plain_slot::<[usize; 2]>(S::kScratchCampaignEditorPaths) };
    paths[index.min(1) as usize] = path;
}
/// `EEScratch<FSPath*>(kScratchTextPath) = new FSPath`.
pub(crate) fn tt_cf_path_new() {
    slot_set(S::kScratchTextPath, path_new());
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
    spec_delete(slot_get(S::kScratchCampaignEditorSpec));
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
    slot_set(S::kScratchLobbyHeader, header_new());
}
/// `delete EEScratch<EEPSaveGameHeader*>(kScratchLobbyHeader)`.
pub(crate) fn lobby_header_delete() {
    header_delete(slot_get(S::kScratchLobbyHeader));
}

// ---- the game's other objects the screens make and delete (the game host's makers, gamecpp)

/// `static_cast<EEAction*>(new EEARemovePlayer(slot))`.
pub(crate) fn remove_player_new(slot: u8) -> usize {
    crate::gamecpp::app_direct::remove_player_action(slot, false)
}
/// `EEScratch<EEGameOptionsPlayer*>(kScratchLobbyBoot) = new EEGameOptionsPlayer`.
pub(crate) fn lobby_boot_new() {
    slot_set(S::kScratchLobbyBoot, crate::gamecpp::h(crate::gamecpp::O::OptionsPlayerNew, 0, &[]) as usize);
}
/// `delete EEScratch<EEGameOptionsPlayer*>(kScratchLobbyBoot)`.
pub(crate) fn lobby_boot_delete() {
    crate::gamecpp::h(crate::gamecpp::O::OptionsPlayerDelete, slot_get(S::kScratchLobbyBoot), &[]);
}
/// `EEScratch<EECampaignProgress*>(kScratchTextProgress) = new EECampaignProgress`.
pub(crate) fn tt_cs_progress_new() {
    slot_set(S::kScratchTextProgress, crate::gamecpp::h(crate::gamecpp::O::CampaignProgressNew, 0, &[]) as usize);
}
/// `delete EEScratch<EECampaignProgress*>(kScratchTextProgress)`.
pub(crate) fn tt_cs_progress_delete() {
    crate::gamecpp::h(crate::gamecpp::O::CampaignProgressDelete, slot_get(S::kScratchTextProgress), &[]);
}

/// `EEScratch<FSPath*[2]>(kScratchCampaignEditorPaths)[index]->Dereference()`.
pub(crate) fn cem_path_dereference(index: u32) {
    crate::screens::obj_direct::ref_release(campaign_path(index));
}
/// `EEScratch<FSPath*>(kScratchTextPath)->Dereference()`.
pub(crate) fn tt_cf_path_dereference() {
    crate::screens::obj_direct::ref_release(slot_get(S::kScratchTextPath));
}
/// `EEScratch<FSPath*[2]>(kScratchCampaignEditorPaths)[index]->AddDirectory(EEScratch<FSFileSpec>(kScratchCampaignEditorDirectory), true)`.
pub(crate) fn cem_path_add(index: u32) {
    let path = campaign_path(index);
    path_add_directory(path, spec_slot(S::kScratchCampaignEditorDirectory) as usize);
}

/// `EEScratch<FSPath*>(kScratchTextPath)->AddDirectory(EEScratch<FSFileSpec>(kScratchTextDirectory), true)`.
pub(crate) fn tt_cf_path_add() {
    let path = slot_get(S::kScratchTextPath);
    path_add_directory(path, spec_slot(S::kScratchTextDirectory) as usize);
}

/// `gDataPath->FindFile(UString(file), *spec)`.
pub(crate) fn data_find_file(file: EeScreensShimText, out: EeScreensShimPtrOut) -> i32 {
    let name = OwnedUString::from_bytes(&c_text(file));
    let path = path_of(get!(gDataPath) as usize);
    // SAFETY: the game's data path (set before the screens run); the out pointer of the call
    unsafe {
        path_obj::ee_fs_path_find_file(
            path,
            &name.0,
            core::ptr::from_mut(out.0).cast::<*mut EeFsSpec>(),
            core::ptr::null_mut(),
        ) as i32
    }
}

/// `gDataPath->AddArchive(*archive, true)`.
pub(crate) fn data_add_archive(archive: usize) {
    let path = path_of(get!(gDataPath) as usize);
    // SAFETY: the game's data path and a live archive (copied into the path)
    unsafe { path_obj::ee_fs_path_add_archive(path, archive as *const EeFsArchiveObj, true) }
}

// ---- the archives (Rust-made: `new FSArchive`, `new FSArchive(spec)`, `delete archive`)

/// `new FSArchive` (`spec` NULL) or `new FSArchive(*spec)`.
fn archive_make(spec: Option<&EeFsSpec>) -> usize {
    let mut a = Box::new(EeFsArchiveObj {
        archive_file: TempSpec::startup().into_inner(),
        table: core::ptr::null_mut(),
        mapping: core::ptr::null_mut(),
        view: core::ptr::null(),
        view_length: 0,
    });
    if let Some(spec) = spec {
        a.init_file(spec);
    } else {
        a.init();
    }
    Box::into_raw(a) as usize
}

/// `delete archive` of one [`archive_make`] made: closed, its tables and its file spec freed.
fn archive_free(archive: usize) {
    if archive == 0 {
        return;
    }
    // SAFETY: archive_make transferred ownership of this Box to the caller.
    let mut a = unsafe { Box::from_raw(archive as *mut EeFsArchiveObj) };
    a.finish();
    drop(TempSpec(a.archive_file));
}

pub(crate) fn archive_new() -> usize {
    archive_make(None)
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
    let spec = slot_get::<usize>(S::kScratchCampaignEditorSpec);
    if spec == 0 {
        return archive_make(None);
    }
    let file = CppFile(spec as *mut c_void);
    archive_make(Some(file.as_file().as_spec()))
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
    CppFile(spec_slot(S::kScratchCEMDelete).cast()).delete() == 0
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

fn cem_file() -> CppFile {
    CppFile(slot_get::<usize>(S::kScratchCampaignEditorFile) as *mut c_void)
}

/// `file->Open(kFileAccessRead)`.
pub(crate) fn cem_file_open() -> i64 {
    i64::from(cem_file().open(1))
}

/// `file->GetLength(*length)`.
pub(crate) fn cem_file_length(length: crate::screens::game_cpp::EeScreensShimULongOut) -> i64 {
    i64::from(cem_file().length(length.0))
}

/// `file->Read(EEScratch<unsigned char>(kScratchCEMByte))`.
pub(crate) fn cem_file_read() {
    // SAFETY: the plain one-byte slot
    let byte = unsafe { &mut *plain_slot::<u8>(S::kScratchCEMByte) };
    cem_file().read_u8(byte);
}

/// `file->Close()`.
pub(crate) fn cem_file_close() {
    cem_file().close();
}

/// `ee_gamecpp_entry_file_checksum(&EEScratch<FSFileSpec>(kScratchCampaignEditorDirectory), &UString(text +
/// gScenarioExtension), 0)`: the campaign editor's scenario files' checksum.
pub(crate) fn cem_file_checksum(t: EeScreensShimText) -> u64 {
    let mut pattern: Vec<u8> = c_text(t);
    pattern.pop();
    crate::screens::str_direct::scenario_extension(EeScreensShimOut::of(&mut pattern));
    let pattern = OwnedUString::from_bytes(&pattern);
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
