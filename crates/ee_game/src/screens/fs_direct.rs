//! The screens' file calls Rust answers itself (LLE/UI round 12): the calls of
//! [`Cpp`](crate::screens::game_cpp::Cpp) marked `= fs_direct::name` in game_cpp.rs, each a one-statement shim of
//! `UI Events/EEScreens.cpp` on a C++ `FSFileSpec`, `FSPath` or `FSArchive`: the classes are their Rust records
//! (ee_base fs spec.rs `EeFsSpec`, path_obj.rs `EeFsPath` behind the path's reference count, archive_obj.rs
//! `EeFsArchiveObj`), so the member calls are ee_base's own functions on them. The archives the screens make and
//! delete are Rust-made (their file spec made and finished as `FSFileSpec`'s constructor and destructor do); the
//! file specs the shims kept in scratch slots are made in place by [`make_spec`], as `FSFileSpec()`.

use core::ffi::c_void;

use super::file_archive;
use ee_base::fs::cppfile::CppFile;
use ee_base::fs::path_obj::{self, EeFsPath};
use ee_base::fs::spec::{EeFsSpec, TempSpec};
use ee_base::ustring::{startup_path, OwnedUString};

use crate::screens::game_cpp::{EeScreensShimOut, EeScreensShimPtrOut, EeScreensShimText};
use crate::screens::scratch::{values as slots, Object, SpecSlot as S};

/// A shim's text cut at its first NUL, NUL-terminated (`UString(std::string(bytes).c_str())`'s).
fn c_text(t: EeScreensShimText) -> Vec<u8> {
    let bytes = t.bytes();
    bytes.iter().copied().take_while(|&b| b != 0).chain([0]).collect()
}

fn spec_of(s: usize) -> *mut EeFsSpec {
    s as *mut EeFsSpec
}

// ---- the file specs

/// Construct each file spec once with its startup volume and directory.
pub(crate) fn spec_slot(slot: S) -> *mut EeFsSpec {
    static SPECS: [Object<EeFsSpec>; S::COUNT] = [const { Object::new() }; S::COUNT];
    SPECS[slot as usize].get(|| Box::new(TempSpec::startup().into_inner()))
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

pub(crate) fn cem_path_new(index: u32) {
    slots::with_campaign_path(index, |path| *path = EeFsPath::default());
}

pub(crate) fn tt_cf_path_new() {
    slots::with_picker_path(|path| *path = EeFsPath::default());
}

pub(crate) fn cem_path_dereference(index: u32) {
    cem_path_new(index);
}

pub(crate) fn tt_cf_path_dereference() {
    tt_cf_path_new();
}

pub(crate) fn cem_path_add(index: u32) {
    let file = CppFile(spec_slot(S::kScratchCampaignEditorDirectory).cast());
    slots::with_campaign_path(index, |path| path.add_directory(file.as_file().as_spec(), true));
}

pub(crate) fn tt_cf_path_add() {
    let file = CppFile(spec_slot(S::kScratchTextDirectory).cast());
    slots::with_picker_path(|path| path.add_directory(file.as_file().as_spec(), true));
}

/// `new FSFileSpec` (made by the C++ calls table every path has: ee_base path_obj.rs `spec_object_new`).
pub(crate) fn spec_new() -> usize {
    path_obj::spec_object_new() as usize
}
/// `FSDeleteFile(spec)` (a memory file too; NULL: nothing).
pub(crate) fn spec_delete(s: usize) {
    path_obj::delete_found_file_handle(s);
}
/// `FSDeleteFile(EEScratch<FSFileSpec*>(kScratchCampaignEditorSpec))`.
pub(crate) fn cem_spec_delete() {
    spec_delete(slots::CAMPAIGN_EDITOR_SPEC.take());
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
    slots::LOBBY_HEADER.set(header_new());
}
/// `delete EEScratch<EEPSaveGameHeader*>(kScratchLobbyHeader)`.
pub(crate) fn lobby_header_delete() {
    header_delete(slots::LOBBY_HEADER.take());
}

// ---- the game's other objects the screens make and delete (the game host's makers, gamecpp)

/// `static_cast<EEAction*>(new EEARemovePlayer(slot))`.
pub(crate) fn remove_player_new(slot: u8) -> usize {
    crate::gamecpp::app_direct::remove_player_action(slot, false)
}
pub(super) static TEXT_PROGRESS: std::sync::Mutex<Option<crate::campaign::EeCampaignProgress>> =
    std::sync::Mutex::new(None);

pub(crate) fn tt_cs_progress_new() {
    *TEXT_PROGRESS.lock().unwrap() = Some(crate::campaign::EeCampaignProgress::default());
}

pub(crate) fn tt_cs_progress_delete() {
    *TEXT_PROGRESS.lock().unwrap() = None;
}

/// `gDataPath->FindFile(UString(file), *spec)`.
pub(crate) fn data_find_file(file: EeScreensShimText, out: EeScreensShimPtrOut) -> i32 {
    let name = OwnedUString::from_bytes(file.bytes().split(|&b| b == 0).next().unwrap_or_default());
    let mut directory = TempSpec::startup();
    let mut found = spec_of(*out.0);
    let status = crate::gamecpp::startup::with_data_path(|path| path.find_file(&name, &mut found, &mut directory.0))
        .unwrap_or(ee_base::fs::status::NOT_FOUND);
    *out.0 = found as usize;
    status
}

/// `gDataPath->AddArchive(*archive, true)`.
pub(crate) fn data_add_archive(archive: usize) {
    crate::gamecpp::app_direct_ops::data_add_archive(archive);
}

// ---- the archives (Rust-made: `new FSArchive`, `new FSArchive(spec)`, `delete archive`)

pub(crate) fn archive_new() -> usize {
    file_archive::create(None)
}

pub(crate) fn archive_delete(archive: usize) {
    file_archive::delete(archive);
}

pub(crate) fn archive_set(archive: usize, s: usize) {
    let file = CppFile(s as *mut c_void);
    file_archive::with(archive, |a| a.set_archive(file.as_file().as_spec()));
}

pub(crate) fn cem_archive_new() -> usize {
    let spec = slots::CAMPAIGN_EDITOR_SPEC.get();
    if spec == 0 {
        return archive_new();
    }
    let file = CppFile(spec as *mut c_void);
    file_archive::create(Some(file.as_file().as_spec()))
}

pub(crate) fn cem_archive_open(archive: usize) -> i64 {
    file_archive::with(archive, |a| i64::from(a.open()))
}

pub(crate) fn cem_archive_close(archive: usize) {
    file_archive::with(archive, |a| a.close());
}

pub(crate) use archive_delete as cem_archive_delete;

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
    CppFile(slots::CAMPAIGN_EDITOR_FILE.get() as *mut c_void)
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
    use std::sync::atomic::Ordering;
    let mut byte = slots::CEM_BYTE.load(Ordering::Relaxed);
    cem_file().read_u8(&mut byte);
    slots::CEM_BYTE.store(byte, Ordering::Relaxed);
}

/// `file->Close()`.
pub(crate) fn cem_file_close() {
    cem_file().close();
}

/// Checksum of the editor's selected scenario file.
pub(crate) fn cem_file_checksum(t: EeScreensShimText) -> u64 {
    let mut pattern: Vec<u8> = c_text(t);
    pattern.pop();
    crate::screens::str_direct::scenario_extension(EeScreensShimOut::of(&mut pattern));
    let pattern = OwnedUString::from_bytes(&pattern);
    let mut directory = CppFile(spec_slot(S::kScratchCampaignEditorDirectory).cast());
    u64::from(crate::gamecpp::entry::directory_checksum(directory.as_file_mut(), pattern.as_cstr()))
}
