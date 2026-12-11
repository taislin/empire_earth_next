//! Saving and loading a game (was EESaveLoad.cpp, 0x14c6b1..0x14e839, and EEGameStateLoader.cpp, 0x14a009..0x14ac35):
//! the save's chunk list and header, the chunks' write, the auto-saves' trim, the sound muted around a save or a
//! load, the save file's open, the file's validation and header check, the lobby's check of a save's players, and
//! the loader (the chunks restored into the game state in tag order, the players moved into it, one chunk read out of
//! a file). Each C++ call or member is a case of EESaveLoad.cpp's `EECore9OpC` or EEGameStateLoader.cpp's
//! `EEPLoaderOp` ([`super::EeGameCpp`]'s lane C section); the C++ functions forward here.

#![allow(non_snake_case)]
#![allow(clippy::unnecessary_cast, clippy::bool_comparison)]

use std::ffi::c_void;
use std::sync::atomic::{AtomicU32, Ordering};

use ee_base::math::types::Ge3DPoint;
use ee_sim::world::player_fields::EeUnitsRtsPlayerFields;

use super::persistent::{Pf, PF_FAILED, PF_OK};
use super::state::EeGameStateTail;
use super::P;
use crate::app::game_options::EeAppOptionsPlayerFields;

/// The string ids (ee/EEStringIDs.h, ee/EESaveLoad.h; cpp_consts_tests.rs checks them).
pub(super) const PS_IDS_FILE_COULDNT_BE_OPENED: i64 = 7152;
pub(super) const PS_IDS_SAVE_GAME_INCOMPATIBLE: i64 = 7154;
pub(super) const PS_IDS_SAVE_GAME_INVALID_DATA: i64 = 7156;
pub(super) const PS_IDS_SAVE_GAME_MISSING_DATA: i64 = 7157;
pub(super) const PS_IDS_TOO_MANY_PLAYERS_IN_LOBBY: i64 = 10034;
pub(super) const PS_IDS_PLAYER_NOT_IN_SAVED: i64 = 10037;
pub(super) const PS_IDS_SAVED_GAME_REQUIRES_PLAYERS: i64 = 10038;
pub(super) const PS_IDS_TOO_MANY_PLAYERS_TO_PLAY: i64 = 10039;
pub(super) const PS_IDS_NOT_VALID_MULTIPLAYER_SCENARIO: i64 = 10040;
pub(super) const PS_IDS_ERROR_CREATING_FILE: i64 = 10049;
pub(super) const PS_IDS_ERROR_SAVING_FILE: i64 = 10050;
pub(super) const PS_IDS_INVALID_FILE_NAME: i64 = 10068;
pub(super) const PS_KEESL_SAVE_GAME_INVALID: i64 = 0x1bf1;

/// The chunk tags (ee/EEPersistentTag.h): `kPersistentChecksum` .. `kPersistentCalamities`.
pub(super) const PS_TAG_CHECKSUM: i64 = 1;
pub(super) const PS_TAG_SEED: i64 = 2;
pub(super) const PS_TAG_CAMERA: i64 = 3;
pub(super) const PS_TAG_MAP: i64 = 4;
pub(super) const PS_TAG_PLAYERS: i64 = 5;
pub(super) const PS_TAG_SCENARIO: i64 = 6;
pub(super) const PS_TAG_WORLD: i64 = 7;
pub(super) const PS_TAG_EFFECTS: i64 = 10;
pub(super) const PS_TAG_MULTIPLAYER: i64 = 8;
pub(super) const PS_TAG_ENVIRONMENT: i64 = 12;
pub(super) const PS_TAG_CALAMITIES: i64 = 11;

/// `kFileAccessRead`, `kFileAccessWrite`.
const PS_READ: i64 = 1;
const PS_WRITE: i64 = 2;
/// `kSlotNone`, `kSlotServer`.
const PS_SLOT_NONE: u8 = 0xff;
const PS_SLOT_SERVER: u8 = 0xfe;
/// The load result for a file that is not a valid save, or a load that failed.
const PS_NOT_LOADED: i64 = 9;

/// The volumes MuteForSaveLoad mutes and UnmuteAfterSaveLoad restores (0x531cac, 0x531ca8).
static MASTER_VOLUME: AtomicU32 = AtomicU32::new(0);
static MUSIC_VOLUME: AtomicU32 = AtomicU32::new(0);

fn tail<'a>(st: P) -> &'a mut EeGameStateTail {
    // SAFETY: the state's members from mMap on, used before the next C++ call that changes them
    crate::gamecpp::records::state_mut(st)
}

fn major() -> i64 {
    super::global_objects::kSaveGameMajorVersion as i64
}

fn minor() -> i64 {
    super::global_objects::kSaveGameMinorVersion as i64
}

/// EEPSaveGameHeader::Load: the header read from a file (the versions are the header's own).
fn header_load(header: P, file: P) -> i64 {
    super::persist_parts::ee_gamecpp_hdr_load(header as *mut c_void, file as *mut c_void) as i64
}

/// BuildSaveGameChunks: the chunks a save writes, in chunk order (each new; the game objects only borrowed).
pub fn build_chunks() -> Vec<P> {
    let mut list = Vec::new();
    let checksum = super::persistent::new_checksum(false);
    super::utilities::world_checksum(super::persistent::checksum_object(checksum));
    list.push(checksum);
    list.push(super::persistent::new_seed(super::records::user_interface().mRandomSeed as u32));
    let map = super::persistent::new_object_chunk(PS_TAG_MAP, super::map::world_map());
    super::persistent::chunk_unown(map);
    list.push(map);
    list.push(super::persistent::new_camera(super::camera_io::location()));
    let scenario =
        super::persistent::new_object_chunk(PS_TAG_SCENARIO, super::records::g_fields().mScenarioManager as P);
    super::persistent::chunk_unown(scenario);
    list.push(scenario);
    let effects = super::persistent::new_object_chunk(PS_TAG_EFFECTS, super::records::g_fields().mEffectManager as P);
    super::persistent::chunk_unown(effects);
    list.push(effects);
    let environment =
        super::persistent::new_object_chunk(PS_TAG_ENVIRONMENT, super::records::g_fields().mEnvironmentManager as P);
    super::persistent::chunk_unown(environment);
    list.push(environment);
    list.push(super::persist_parts::new_players(true));
    list.push(super::persistent::new_world(true));
    list.push(super::persistent::new_multiplayer());
    list.push(super::persist_parts::new_calamities());
    list
}

/// FillSaveGameHeader: name, versions, player names, date, chunk tags, scenario media strings and game options.
fn fill_header(name: P, header: P, list: &[P]) {
    use ee_base::ustring as us;
    let f = super::records::ref_mut(super::persist_parts::hdr(header));
    let players = super::message::num_players();
    #[cfg(not(test))]
    let scenario = super::records::g_fields().mScenarioManager as P;
    f.mName.assign(super::records::at_head_mut::<us::EeUStringObj>(name, 0));
    f.mDescription.assign_str("No game description provided.");
    f.mMajorVersion = major() as u32;
    f.mMinorVersion = minor() as u32;
    let mut empty = us::EeUString::new();
    if let Some(r) = f.mPlayerNames.as_record_mut() {
        r.assign_from(&empty);
    }
    empty.free_buffer();
    for i in 1..players {
        f.mPlayerNames.append_bytes(&super::player_name(super::records::g_player(i as usize)));
        if i + 1 < players {
            f.mPlayerNames.append_str(" ");
        }
    }
    let date = super::persist_text::ee_gamecpp_date_text();
    f.mDate.assign_bytes(super::cstr_bytes(date));
    let tags = super::persist_parts::hdr_tags(header);
    tags.clear();
    tags.extend(list.iter().map(|&item| super::persistent::tag_of(item)));
    #[cfg(not(test))]
    if let Some(mid) = ee_sim::ids::ScenarioManagerId::from_raw(scenario as u64) {
        // `header->mMediaStrings = gWorld.mScenarioManager->mMediaStrings` (the seven strings)
        let to = super::slice_from_raw_mut(super::persist_parts::hdr_media(header) as *mut us::EeUWideStringObj, 7);
        ee_sim::scenario::store::with_manager(mid, |mgr| {
            for (dst, src) in to.iter_mut().zip(mgr.media_strings.as_array().iter()) {
                dst.assign_bytes(src.bytes());
            }
        });
    }
    super::options::ee_gamecpp_options_assign(
        super::persist_parts::hdr_options(header) as *mut c_void,
        super::records::world_options_ptr(super::records::g_world()) as *const c_void,
    );
    f.mNumPlayers = super::records::g_fields().mMaxPlayers as u32;
}

/// `&gGameState`.
fn game_state() -> P {
    super::global_objects::gGameState.as_mut_ptr() as P
}

/// `GetIsLoadingScenario()`: set while Load reads a scenario file (was EESaveLoad.cpp's byte 0x531a40; the scenario
/// manager's loader asks).
pub fn ee_gamecpp_loading_scenario() -> bool {
    ee_sim::world::game_hooks::loading_scenario()
}

/// `TrimAutoSaves("AutoSave*" + gSavedGameExtension, "data\\Saved Games\\", gAutoSaveCount)`: the autosaves past
/// the preferences' count deleted.
pub fn trim_auto_saves_now() {
    use ee_base::ustring::EeUStringObj;
    let extension = {
        let g = std::ptr::addr_of!(super::global_objects::gSavedGameExtension).cast::<EeUStringObj>();
        // SAFETY: the constructed UString global
        super::records::at_head_mut::<ee_base::ustring::EeUStringObj>(g as P, 0).bytes().to_vec()
    };
    let mut pattern = b"AutoSave*".to_vec();
    pattern.extend_from_slice(&extension);
    // SAFETY: the preferences' settings record
    let max = super::records::settings().mNumberOfAutoSaves as u32;
    let (mut p, mut d) = (EeUStringObj::from_bytes(&pattern), EeUStringObj::from_str_bytes("data\\Saved Games\\"));
    ee_gamecpp_ps_trim_auto_saves(core::ptr::from_ref(&p).cast(), core::ptr::from_ref(&d).cast(), max);
    super::wstr::free_narrow(&mut p);
    super::wstr::free_narrow(&mut d);
}

/// `TrimAutoSaves`: the files matching a pattern in a directory deleted, lowest (FSFileSpec order) first, until at
/// most `max` remain.
pub fn ee_gamecpp_ps_trim_auto_saves(pattern: *const c_void, directory: *const c_void, max: u32) -> i32 {
    use ee_base::fs::spec::TempSpec;
    use ee_base::ustring::{ee_ustring_startup_path, EeUStringObj};
    let (mut dir, mut file) = (new_spec(), new_spec());
    // the list (player/tech round 12: was a C++ std::vector<FSFileSpec>): each found file's copy. Its sorted insert
    // compared two FSFileSpecs with `<`, which since LLE round 13 (FSFileSpec::operator< gone) was the specs' FILE*
    // streams (both null: never less), so every file goes last, in the directory's order
    let mut files: Vec<TempSpec> = Vec::new();
    let dir_str = super::records::ref_of(directory as *const EeUStringObj);
    let pattern_obj = super::records::ref_of(pattern as *const EeUStringObj);
    let pattern_c = std::ffi::CString::new(pattern_obj.bytes()).unwrap_or_default();
    let volume = super::records::ref_of(ee_ustring_startup_path(false));
    let start = super::records::ref_of(ee_ustring_startup_path(true));
    dir.0.directory.assign(dir_str);
    let mut r = dir.0.first_file(pattern_c.as_c_str(), &mut file.0, volume, start) as i64;
    while r == PF_OK {
        files.push(TempSpec::clone_from(&file.0));
        if files.len() as u32 > max {
            files[0].0.basic_delete();
            files.remove(0);
        }
        r = dir.0.next_file(&mut file.0) as i64;
    }
    0
}

/// `FSFileSpec()` as a Rust temporary (freed on drop): the startup volume and directory, no file, closed.
fn new_spec() -> ee_base::fs::spec::TempSpec {
    ee_base::fs::spec::TempSpec::startup()
}

/// `EEGameState::SetScenarioManager`: the old manager deleted, the new one stored.
pub(super) fn set_scenario(st: P, manager: P) {
    super::app_direct_ops::st_delete_scenario(tail(st).mScenarioManager as P);
    tail(st).mScenarioManager = manager as *mut _;
}

/// An `FSChunk` the save or the load uses (player/tech round 11: its Rust state alone, was a C++ `new FSChunk` and a
/// `std::vector<FSChunk>`), its data freed when it goes.
struct Chunk(ee_base::fs::EeFsChunk);

impl Chunk {
    fn new() -> Chunk {
        Chunk(ee_base::fs::EeFsChunk::new())
    }
    /// `LoadChunkFromFile(file)`.
    fn load_from_file(&mut self, file: P) -> i64 {
        self.0.load_from_file(&mut ee_base::fs::CppFile(file as *mut c_void)) as i64
    }
}

enum PsCmd<'a> {
    ChunkFree(&'a mut ee_base::fs::EeFsChunk),
    ChunkSave(&'a mut ee_base::fs::EeFsChunk, u32, u32, P),
    ChunkLoad(&'a ee_base::fs::EeFsChunk, *mut *mut c_void),
    FileName(P, &'a mut *const std::ffi::c_char),
    FindFile(*mut c_void, *const std::ffi::c_char, &'a mut *mut c_void),
    SaveTextName(*const std::ffi::c_char, u32, &'a mut *const std::ffi::c_char),
    #[cfg(not(test))]
    DeleteFile(&'a [u8]),
}

fn exec_ps(cmd: PsCmd<'_>) -> i64 {
    // SAFETY: live FSChunk, FSFileSpec, FSPath, and platform file handles
    unsafe {
        match cmd {
            PsCmd::ChunkFree(c) => {
                c.free();
                0
            }
            PsCmd::ChunkSave(c, maj, min, item) => {
                ee_base::fs::cppobj::ee_fs_chunk_save_persistent(c, maj, min, item as *mut c_void) as i64
            }
            PsCmd::ChunkLoad(c, out) => ee_base::fs::cppobj::ee_fs_chunk_load_persistent(c, out) as i64,
            PsCmd::FileName(file, out) => {
                *out = ee_base::fs::cppfile::file_name(file as *mut c_void);
                0
            }
            PsCmd::FindFile(path, text, spec) => ee_base::fs::path_obj::path_find_file_status(path, text, spec) as i64,
            PsCmd::SaveTextName(s, len, out) => {
                *out = super::persist_text::ee_gamecpp_save_text_name(s, len, true);
                0
            }
            #[cfg(not(test))]
            PsCmd::DeleteFile(path) => {
                if plat::PlatDeleteFile(path.as_ptr().cast()) == 0 {
                    ee_base::error::ee_error_record_native(plat::PlatGetLastError() as u32);
                }
                0
            }
        }
    }
}

impl Drop for Chunk {
    fn drop(&mut self) {
        exec_ps(PsCmd::ChunkFree(&mut self.0));
    }
}

/// A saved-game persistent deleted by kind (none for 0).
fn delete_persistent(item: P) {
    // SAFETY: a persistent of the save's list or the load's, deleted once
    super::persistent::delete_handle(item)
}

/// WriteSaveGameChunks: each listed chunk written to a file; on success the chunks deleted and the list emptied; the
/// first error.
fn write_chunks(list: &mut Vec<P>, file: P) -> i64 {
    let mut chunks: Vec<Chunk> = list.iter().map(|_| Chunk::new()).collect();
    let mut r = PF_OK;
    for (chunk, &item) in chunks.iter_mut().zip(list.iter()) {
        // SAFETY: the chunk's own state, a live persistent of the list (the prototypes registered kFSCppCalls)
        r = exec_ps(PsCmd::ChunkSave(&mut chunk.0, major() as u32, minor() as u32, item));
        if r != PF_OK {
            break;
        }
        r = chunk.0.save_to_file(&mut ee_base::fs::CppFile(file as *mut c_void)) as i64;
        if r != PF_OK {
            break;
        }
    }
    if r == PF_OK {
        for item in list.drain(..) {
            delete_persistent(item);
        }
    }
    drop(chunks);
    r
}

/// A live header's versions (major, minor).
fn hdr_versions(header: P) -> (u32, u32) {
    let f = super::persist_parts::hdr_mut(header);
    (f.mMajorVersion, f.mMinorVersion)
}

/// WriteSaveGame: a whole saved game (the header, then every chunk); the first error.
fn write_save(name: P, time: u32, file: P, other: P) -> i64 {
    let header = super::persist_parts::Header::new();
    let mut list = build_chunks();
    fill_header(name, header.0, &list);
    super::persist_parts::hdr_mut(header.0).mChecksum = time;
    let mut r = super::persist_parts::ee_gamecpp_hdr_save(header.0 as *mut c_void, file as *mut c_void) as i64;
    if r == PF_OK {
        r = write_chunks(&mut list, other);
    }
    r
}

/// `LoadSavedGameFile`: a saved game validated and loaded with the sound muted (a multiplayer reload or into the game
/// state), the graphics resumed after when asked; 9 when the file is not a valid save.
pub fn ee_gamecpp_ps_load_saved_game_file(file: *mut c_void, reload: bool, quiet: bool, resume: bool) -> i32 {
    let file = file as P;
    let r = if mute(true, quiet) == 0 && ee_gamecpp_ps_validate(file as *mut c_void, error_message() as *mut c_void) {
        let r = load_into_game(file, reload, game_state());
        if r == 0 {
            unmute(true, quiet)
        } else {
            r
        }
    } else {
        PS_NOT_LOADED
    };
    if resume {
        super::globals::graphics_post_resume();
    }
    r as i32
}

/// `EELoadSavedGameFile`: a saved game opened from a directory, validated and loaded into the game state with the sound
/// muted, the graphics resumed after when asked; the first error.
pub fn ee_gamecpp_ps_load_from_directory(
    name: *const c_void,
    reload: bool,
    quiet: bool,
    directory: *const c_void,
    resume: bool,
) -> i32 {
    let file = super::OwnedPtr::new(super::file_spec_new(), super::file_spec_delete);
    let mut r = open_save_file(file.0, true, name as P, directory as P);
    if r != PF_OK {
        return r as i32;
    }
    if mute(false, quiet) == 0 && ee_gamecpp_ps_validate(file.0 as *mut c_void, error_message() as *mut c_void) {
        r = load_into_game(file.0, reload, game_state());
        if r == PF_OK {
            r = unmute(true, quiet);
        }
    } else {
        r = PF_FAILED;
    }
    if resume {
        crate::screens::ui_objects::ui_resume_graphics();
    }
    r as i32
}

/// `SaveGame`: the game saved to a file in a directory with the sound muted; the first error.
pub fn ee_gamecpp_ps_save_game(name: *const c_void, time: u32, quiet: bool, directory: *const c_void) -> i32 {
    let file = super::OwnedPtr::new(super::file_spec_new(), super::file_spec_delete);
    // the original reads the physics CT count into a local it never uses (0x14d080)
    let mut r = open_save_file(file.0, false, name as P, directory as P);
    if r != PF_OK {
        return r as i32;
    }
    mute(false, quiet);
    r = save_to_file(file.0, time);
    unmute(false, quiet);
    r as i32
}

/// OpenSaveFile: a file spec pointed at the startup directory plus a subdirectory and name and opened (recreated
/// first for a save); the load/save error message set on failure.
fn open_save_file(file: P, loading: bool, name: P, directory: P) -> i64 {
    let mut r = PF_OK;
    super::set_volume_startup(file);
    // the directory the startup directory and `directory`, the file `name` (SetDirectory, SetFile)
    use ee_base::ustring::{ee_ustring_startup_path, EeUStringObj};
    let s = super::records::at_head_mut::<ee_base::fs::spec::EeFsSpec>(file, 0);
    s.directory.assign(super::records::ref_of(ee_ustring_startup_path(true)));
    s.directory.append(super::records::at_head_mut::<EeUStringObj>(directory, 0));
    s.file.assign(super::records::at_head_mut::<EeUStringObj>(name, 0));
    let access = if loading { PS_READ } else { PS_WRITE };
    if access == PS_WRITE {
        super::spec_delete(file);
        r = super::cpp_file_create(file);
        if r != PF_OK {
            if r == PF_FAILED {
                super::wstr::resource(error_message(), PS_IDS_INVALID_FILE_NAME);
            } else {
                super::wstr::resource(error_message(), PS_IDS_ERROR_CREATING_FILE);
            }
        }
    }
    if r == PF_OK {
        r = Pf(file).open(access);
        if r != PF_OK {
            super::wstr::resource(error_message(), PS_IDS_FILE_COULDNT_BE_OPENED);
        }
    }
    r
}

/// `&gLoadSaveErrorMessage` (Rust-owned `UWideString`: the last save/load error message).
#[cfg(not(test))]
pub(crate) fn error_message() -> P {
    static LOAD_SAVE_ERROR_MSG: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
    *LOAD_SAVE_ERROR_MSG
        .get_or_init(|| Box::into_raw(Box::new(ee_base::ustring::EeUWideStringObj::from_bytes(b""))) as usize)
}

/// The tests have no C++ objects: a call is a bug of the test.
#[cfg(test)]
pub(crate) fn error_message() -> P {
    unreachable!("gLoadSaveErrorMessage in a test")
}

/// `ESVERIFY_AT` of EESaveLoad.cpp's cases (their file and line).
fn verify(ok: bool, line: u32, expression: &std::ffi::CStr) {
    if !ok {
        ee_base::error::verify_bytes(b"C:\\EEX\\Empire Earth\\Persistent\\EESaveLoad.cpp", line, expression.to_bytes());
    }
}

/// `gSoundManager->GetMasterVolume()`, or (`music`) `gConductor->GetConductor().GetVolume()`.
pub(crate) fn volume(music: bool) -> f32 {
    if music {
        ee_audio::sound::conductorobj::ee_sound_conductor_fields(conductor()).volume
    } else {
        ee_audio::sound::managerobj::ee_sound_manager_master_volume(sound_manager())
    }
}

/// `gSoundManager->SetMasterVolume(v)`, or (`music`) `gConductor->GetConductor().SetVolume(v)`.
pub(crate) fn set_volume(music: bool, v: f32) -> i64 {
    if music {
        ee_audio::sound::conductorobj::ee_sound_conductor_set_volume(conductor(), v);
    } else {
        ee_audio::sound::managerobj::ee_sound_manager_set_master_volume(sound_manager(), v);
    }
    0
}

fn sound_manager() -> usize {
    super::globals::get!(gSoundManager) as usize
}

/// `&gConductor->GetConductor()`.
fn conductor() -> usize {
    let mixer = super::globals::get!(gConductor) as usize;
    ee_audio::sound::mixerobj::ee_sound_mixer_conductor(mixer)
}

/// MuteForSaveLoad: the sound and music muted (their volumes kept) and 642 ms waited before a save or a load; before a
/// host's non-quiet load the splash form shown. (Before a save the original applied the map's queued vertex colours,
/// which nothing queued: the queue is gone.)
fn mute(loading: bool, quiet: bool) -> i64 {
    MASTER_VOLUME.store(volume(false).to_bits(), Ordering::Relaxed);
    MUSIC_VOLUME.store(volume(true).to_bits(), Ordering::Relaxed);
    set_volume(false, 0.0);
    set_volume(true, 0.0);
    ee_base::plat_core::time::PlatSleep(0x282);
    if quiet || !super::net::present() || !crate::gamecpp::net::global().is_server() || loading != true {
        return 0;
    }
    super::ui_manager_call(ee_ui::managerobj::EeUiManagerCall::LockForCopy, 0);
    super::msg_direct::ui_swap_to_splash();
    super::ui_manager_call(ee_ui::managerobj::EeUiManagerCall::LockForCopy, 1);
    0
}

/// UnmuteAfterSaveLoad: the volumes restored after a save or a load; after a save the selection areas shown again,
/// after a host's non-quiet load the main game form opened and the next render waited for.
fn unmute(loading: bool, quiet: bool) -> i64 {
    if !loading {
        super::message::group_do(
            crate::gamecpp::pobj(crate::gamecpp::gameops_direct::world_current_player(0, &[], &[]) as usize)
                .mActiveGroup
                .raw(),
            7,
            0,
        );
    }
    set_volume(false, f32::from_bits(MASTER_VOLUME.load(Ordering::Relaxed)));
    set_volume(true, f32::from_bits(MUSIC_VOLUME.load(Ordering::Relaxed)));
    if !quiet && crate::gamecpp::net::global().is_server() && loading == true {
        // `gUserInterface->OpenForm(gUIManager->GetMainGameForm())`, then `gGraphics->mRenderNow->Wait(kTSWaitInfinite)`
        super::server_direct::ui_open_main_game_form();
        super::ts_event(super::records::g_graphics_rts().mRenderNow as P)
            .wait(&ee_base::ts::PlatHost, ee_base::ts::EE_TS_WAIT_INFINITE);
    }
    0
}

/// LoadIntoGame: a saved game file loaded into a game state, or for a reload into the world, while the saved-game flag
/// is set; the "save game invalid" message set on failure.
fn load_into_game(file: P, reload: bool, state: P) -> i64 {
    super::records::g_fields().mLoadingSavedGame = true;
    let r = if !reload { load_game_state(state, file) } else { reload_saved_game(file) };
    if r != PF_OK {
        verify(
            super::wstr::resource(error_message(), PS_KEESL_SAVE_GAME_INVALID) == PF_OK,
            669,
            c"::gResource->GetString((long)a[0], ::gLoadSaveErrorMessage) == keseOK",
        );
    }
    super::records::g_fields().mLoadingSavedGame = false;
    r
}

/// SaveGameToFile: the game written into memory, then to the file (the old text twin deleted first), and "Game saved."
/// or an error reported; the first error.
fn save_to_file(file: P, time: u32) -> i64 {
    let memory = super::persistent::MemFile::new(0x400, 1000);
    let text_name = super::OwnedPtr::new(super::ustr_new(), super::ustr_free);
    // GetSaveTextName(file's name, true)
    let name = &super::records::at_head_mut::<ee_base::fs::spec::EeFsSpec>(file, 0).file;
    let mut text = core::ptr::null();
    exec_ps(PsCmd::SaveTextName(name.string(), name.length(), &mut text));
    let bytes = super::cstr_bytes(text);
    super::records::at_head_mut::<ee_base::ustring::EeUStringObj>(text_name.0, 0).assign_bytes(bytes);
    delete_text_twin(file);
    let mut r = write_save(text_name.0, time, memory.0, memory.0);
    if r == PF_OK {
        r = memory.save(file);
        if r == PF_OK {
            r = Pf(file).close();
        }
    } else {
        super::wstr::resource(error_message(), PS_IDS_ERROR_SAVING_FILE);
    }
    let report: &std::ffi::CStr =
        if r == PF_OK { c"Game saved.  " } else { c"Error saving game.  Please report this bug." };
    super::utilities::ee_gamecpp_report_load_failure(report.as_ptr(), false, std::ptr::null_mut());
    r
}

/// LoadGameState: a saved game file loaded into a game state; 9 when it failed.
fn load_game_state(state: P, file: P) -> i64 {
    if loader_load(state, file) {
        PF_OK
    } else {
        PS_NOT_LOADED
    }
}

/// ReloadSavedGame: a saved game file loaded into the global game state and, when it worked, the world restarted from
/// it (the scenario editor and the multiplayer reload).
fn reload_saved_game(file: P) -> i64 {
    let st = game_state();
    super::state::ee_gamecpp_state_clear(st as *mut c_void);
    let r = load_game_state(st, file);
    if tail(st).mIsLoadedGame && r == PF_OK {
        if !super::records::ui_manager().mScenarioEditorForm.is_null() {
            super::ui_editor_clear_selection();
        }
        crate::preload::ee_preload_wait_for_queue(super::globals::get!(gDataPreLoading));
        super::world::clear_g_world();
        super::world::ee_gamecpp_world_start_game(
            crate::gamecpp::gameops_direct::world_addr(0, &[], &[]) as usize as *mut c_void,
            st as *mut c_void,
            true,
        );
        super::state::ee_gamecpp_state_reset(st as *mut c_void);
    }
    r
}

/// The problems the lobby's last saved-game check found (the screens' `kScratchLLMissing`, a C++
/// `std::vector<UWideString>` until player/tech round 12): their texts, in order.
static MISSING: std::sync::Mutex<Vec<Vec<u8>>> = std::sync::Mutex::new(Vec::new());

fn missing() -> std::sync::MutexGuard<'static, Vec<Vec<u8>>> {
    MISSING.lock().unwrap_or_else(|e| e.into_inner())
}

/// `EEScratch<std::vector<UWideString>>(kScratchLLMissing).clear()`.
#[cfg_attr(test, allow(dead_code))] // (the screens' tests answer them on their fake)
pub(crate) fn ll_missing_clear() {
    missing().clear();
}

/// `EEScratch<std::vector<UWideString>>(kScratchLLMissing).size()`.
#[cfg_attr(test, allow(dead_code))] // (the screens' tests answer them on their fake)
pub(crate) fn ll_missing_count() -> u32 {
    missing().len() as u32
}

/// `EEScratch<UWideString>(kScratchLobbyMissing) += missing[index] + "\n"`.
#[cfg_attr(test, allow(dead_code))] // (the screens' tests answer them on their fake)
pub(crate) fn lobby_missing_add(index: u32) {
    let mut line = missing()[index as usize].clone();
    line.push(b'\n');
    let target = crate::screens::str_direct::scratch(crate::screens::scratch::EeScreensScratch::kScratchLobbyMissing);
    // SAFETY: the slot's live record
    super::records::at_head_mut::<ee_base::ustring::EeUWideStringObj>(target as P, 0).append_bytes(&line);
}

/// A slot's `mName` (`EEGameOptionsPlayer : EeAppOptionsPlayerFields { UWideString mName; }`: the member after the
/// record, EESaveLoad.cpp's static_assert) as text.
fn slot_name(options: P, i: i64) -> Vec<u8> {
    let at = core::mem::size_of::<EeAppOptionsPlayerFields>().next_multiple_of(core::mem::align_of::<usize>());
    super::wstr::bytes(super::global_objects::opt_slot(options, i as u32) + at)
}

/// `EECheckSavedGameOptions`: a save's players against the lobby (the scenario slots for a multiplayer scenario, else
/// every lobby player a saved one and all saved humans present); the problems listed (the lobby's missing list);
/// whether there are none.
pub fn ee_gamecpp_ps_check_saved_options(
    saved: *mut c_void,
    current: *mut c_void,
    mut all_found: bool,
    count: i32,
) -> bool {
    use crate::screens::editor_selt::{c_format, EeScreensSeltArg as Arg};
    let string = |id: i64| crate::screens::game_calls::string(id as u32);
    let (saved, current) = (saved as P, current as P);
    let (mut humans, mut computers, mut lobby) = (Vec::new(), Vec::new(), Vec::new());
    let mut out: Vec<Vec<u8>> = Vec::new();
    let mut open: u32 = 0;
    let mut needed: u32 = 1;
    for i in 0..16i64 {
        let s = slot(saved, i);
        if s.mType == 1 {
            humans.push(slot_name(saved, i));
        } else if s.mType == 2 {
            computers.push(slot_name(saved, i));
        } else if s.mType == 0 {
            open += 1;
            if !s.mB36 && i < count as i64 {
                needed += 1;
            }
        }
        let c = slot(current, i);
        if c.mType == 1 || c.mType == 2 {
            lobby.push(slot_name(current, i));
        }
    }
    let n_humans = humans.len() as u32;
    let n_computers = computers.len() as u32;
    let n_lobby = lobby.len() as u32;
    // SAFETY: the current options' plain members
    let load_type = crate::gamecpp::records::opt_mut(current).mLoadType;
    if load_type == 1 {
        if n_humans != 1 || open != 15 {
            out.push(string(PS_IDS_NOT_VALID_MULTIPLAYER_SCENARIO));
        }
        if n_lobby > needed {
            out.push(c_format(&string(PS_IDS_TOO_MANY_PLAYERS_TO_PLAY), &[Arg::Number(needed as i64)]));
        }
    } else if n_lobby <= n_humans + n_computers {
        let mut found: u32 = 0;
        for name in &lobby {
            if humans.contains(name) {
                found += 1;
            } else if !computers.contains(name) {
                out.push(c_format(&string(PS_IDS_PLAYER_NOT_IN_SAVED), &[Arg::Text(name)]));
                all_found = false;
            }
        }
        if all_found == true && found != n_humans {
            let numbers = [Arg::Number(n_humans as i64), Arg::Number(found as i64)];
            out.push(c_format(&string(PS_IDS_SAVED_GAME_REQUIRES_PLAYERS), &numbers));
        }
    } else {
        out.push(string(PS_IDS_TOO_MANY_PLAYERS_IN_LOBBY));
    }
    let none = out.is_empty();
    *missing() = out;
    none
}

fn slot<'a>(options: P, i: i64) -> &'a EeAppOptionsPlayerFields {
    // SAFETY: an options' player slot's plain members
    &*crate::gamecpp::records::opt_player_mut(super::global_objects::opt_slot(options, i as u32))
}

/// `EEValidateSaveGameFile`: whether a file holds a save this build can load; on failure the error message set (the
/// header check's specific text, else the generic "save game invalid").
pub fn ee_gamecpp_ps_validate(file: *mut c_void, message: *mut c_void) -> bool {
    let (file, message) = (file as P, message as P);
    let header = super::persist_parts::Header::new();
    let memory = super::persistent::MemFile::new(1000, 1);
    let mut result = false;
    super::wstr::assign(message, b"");
    Pf(file).close();
    if Pf(file).open(PS_READ) == PF_OK {
        if memory.load(file) == PF_OK
            && header_load(header.0, memory.0) == PF_OK
            && check_header(header.0, message, memory.0)
        {
            result = true;
            Pf(file).close();
            Pf(file).open(PS_READ);
        } else if super::wstr::len(message) == 0 {
            // the generic text only when the header check left no specific one
            verify(
                super::wstr::resource(message, PS_KEESL_SAVE_GAME_INVALID) == PF_OK,
                967,
                c"::gResource->GetString((long)a[0], WSTR) == keseOK",
            );
        }
    } else {
        super::wstr::resource(message, PS_IDS_FILE_COULDNT_BE_OPENED);
    }
    result
}

/// CheckSaveGameHeader: a save header's version and chunk tags (each of 1..7, 10 and 11 once, no 0) and every chunk's
/// size readable and sane; the message set on failure.
fn check_header(header: P, message: P, file: P) -> bool {
    let mut result = false;
    let mut err = PF_OK;
    // SAFETY: the header's versions
    let (hmaj, hmin) = hdr_versions(header);
    if hmaj <= major() as u32 && hmin <= minor() as u32 {
        let tags = header_tags(header);
        let count = |t: i32| tags.iter().filter(|&&x| x == t).count();
        if count(0) == 0 {
            if [1, 2, 3, 4, 5, 6, 7, 10, 11].iter().all(|&t| count(t) == 1) {
                let mut i = 0;
                while i < tags.len() && err == PF_OK {
                    let mut chunk = Chunk::new();
                    err = chunk.0.load_header(&mut ee_base::fs::CppFile(file as *mut c_void)) as i64;
                    if err == PF_OK {
                        if let Some(size) = chunk.0.size() {
                            if size as u64 <= 0x8000_0000 {
                                err = chunk.0.skip(&mut ee_base::fs::CppFile(file as *mut c_void)) as i64;
                            } else {
                                err = 0xe;
                            }
                        } else {
                            err = 3;
                        }
                    }
                    i += 1;
                }
                if err == PF_OK {
                    result = true;
                }
            } else {
                super::wstr::resource(message, PS_IDS_SAVE_GAME_MISSING_DATA);
            }
        } else {
            super::wstr::resource(message, PS_IDS_SAVE_GAME_INVALID_DATA);
        }
    } else {
        super::wstr::resource(message, PS_IDS_SAVE_GAME_INCOMPATIBLE);
    }
    result
}

fn header_tags(header: P) -> Vec<i32> {
    super::persist_parts::hdr_tags(header).clone()
}

/// `WriteSaveGame`'s C++ entry.
pub fn ee_gamecpp_ps_write_save(name: *const c_void, time: u32, file: *mut c_void, other: *mut c_void) -> i32 {
    write_save(name as P, time, file as P, other as P) as i32
}

// ---------------------------------------------------------------------------------------------- the loader

/// `EEGameStateLoader::Load`: a saved game or scenario file loaded into memory and the game state restored from it.
fn loader_load(state: P, file: P) -> bool {
    let memory = super::persistent::MemFile::new(1000, 1);
    let mut result = false;
    // SAFETY: `file` is a live `FSFile*`
    let mut name = core::ptr::null();
    exec_ps(PsCmd::FileName(file, &mut name));
    ee_sim::world::game_hooks::set_loading_scenario(super::persist_text::ee_gamecpp_is_scenario_file(name));
    if (Pf(file).is_open() || Pf(file).open(PS_READ) == PF_OK) && memory.load(file) == PF_OK {
        Pf(file).close();
        result = load_game(state, memory.0, memory.0);
        Pf(memory.0).close();
    }
    ee_sim::world::game_hooks::set_loading_scenario(false);
    result
}

/// `EEGameStateLoader::Load`'s C++ entry.
pub fn ee_gamecpp_loader_load(state: *mut c_void, file: *mut c_void) -> bool {
    loader_load(state as P, file as P)
}

fn load_game(st: P, header_file: P, file: P) -> bool {
    let header = super::persist_parts::Header::new();
    let mut result = false;
    super::ts_lock(tail(st).mLock as P).write_lock(&ee_base::ts::PlatHost);
    super::state::ee_gamecpp_state_init(st as *mut c_void);
    if (crate::gamecpp::records::ui_manager().mInScenarioEditor as i64) != 0 {
        tail(st).mInScenarioEditor = true;
    }
    if header_load(header.0, header_file) == PF_OK {
        // SAFETY: the header's versions
        let (hmaj, hmin) = hdr_versions(header.0);
        tail(st).mMajorVersion = hmaj as i32;
        tail(st).mMinorVersion = hmin;
        super::options::ee_gamecpp_options_assign(
            super::records::state_options_ptr(st) as *mut c_void,
            super::persist_parts::hdr_options(header.0) as *const c_void,
        );
        let tags = header_tags(header.0);
        // port (decision D6): the chunks of a save older than 0.255 hold Windows-1252 text, converted as it loads
        ee_base::ustring::ee_ustring_set_legacy_text_load(!ee_sim::save_versions::EESaveTextIsUtf8(hmaj, hmin));
        if restore_persistents(st, &tags, file) == PF_OK {
            result = true;
        }
        // (EEGameState::FinishLoad(hmaj, hmin): empty)
        ee_base::ustring::ee_ustring_set_legacy_text_load(false);
    }
    if !result {
        super::utilities::ee_gamecpp_report_load_failure(
            c"Load game file is corrupt.".as_ptr(),
            false,
            std::ptr::null_mut(),
        );
        super::state::ee_gamecpp_state_clear(st as *mut c_void);
        // port: the failed load's teardown done (EE-SIM ends its wait for the game with it: a clean failure)
        super::debug_out_cstr(
            c"EE load failure: Load game file is corrupt.
"
            .as_ptr() as i64,
        );
    }
    tail(st).mIsLoadedGame = result;
    super::ts_lock(tail(st).mLock as P).write_unlock(&ee_base::ts::PlatHost);
    result
}

fn chunk_load_persistent(chunk: &Chunk, out: *mut *mut c_void) -> i64 {
    // SAFETY: the chunk's live state, a writable out value
    exec_ps(PsCmd::ChunkLoad(&chunk.0, out))
}

/// ReadPersistent: the next chunk of a saved game and its persistent object made; the read error.
fn read_persistent(file: P, out: &mut P) -> i64 {
    let mut chunk = Chunk::new();
    *out = 0;
    let mut r = chunk.load_from_file(file);
    if r == PF_OK {
        r = chunk_load_persistent(&chunk, out as *mut P as *mut *mut c_void);
    }
    r
}

/// `EEGameStateLoader::RestorePersistents`: every saved chunk in tag order into the game state while the load
/// progress bar advances; 3 for an unknown tag or a chunk of the wrong type.
fn restore_persistents(st: P, tags: &[i32], file: P) -> i64 {
    let mut r = PF_OK;
    let n = tags.len();
    let mut i = 0;
    while i < n && r == PF_OK {
        crate::screens::ui_objects::ui_set_load_progress(i as f32 / n as f32 * 0.4 + 0.1);
        let mut item: P = 0;
        r = read_persistent(file, &mut item);
        if r != PF_OK {
            i += 1;
            continue;
        }
        // (a chunk of each tag is of its kind: the helpers' tag is their kind)
        let c = item;
        match super::persistent::tag_of(item) as i64 {
            PS_TAG_CHECKSUM => {
                // `st->mChecksum = *chunk` (ESChecksum's operator=)
                let dst = *super::records::at_head_mut::<*mut ee_base::error::checksum::EeErrorChecksum>(
                    st,
                    super::global_objects::STATE_CHECKSUM,
                );
                let src = super::persistent::checksum_rust(c);
                if !std::ptr::eq(dst, src) {
                    super::records::at_head_mut::<ee_base::error::checksum::EeErrorChecksum>(dst as P, 0)
                        .clone_from(super::records::at_head_mut(src as P, 0));
                }
            }
            PS_TAG_SEED => tail(st).mRandomSeed = super::persistent::seed_value(c) as i32,
            PS_TAG_EFFECTS => {
                let manager = super::persistent::chunk_object(c);
                super::app_direct_ops::st_delete_effects(tail(st).mEffectManager as P);
                tail(st).mEffectManager = manager as *mut _;
                super::state::restorable_push_effects(manager);
                super::persistent::chunk_unown(c);
            }
            PS_TAG_CAMERA => {
                if tail(st).mMinorVersion > 0x42 {
                    tail(st).mMapCenter = super::persistent::camera_value(c);
                } else {
                    ee_gamecpp_st_default_map_center(st as *mut c_void);
                }
            }
            PS_TAG_MAP => {
                super::app_direct_ops::st_delete_map(tail(st).mMap as P);
                tail(st).mMap = super::persistent::chunk_object(c) as *mut _;
                super::persistent::chunk_unown(c);
            }
            PS_TAG_PLAYERS => {
                restore_players(st, c);
            }
            PS_TAG_WORLD => super::persist_world::ee_gamecpp_pwh_restore(c as *mut c_void, st as *mut c_void),
            PS_TAG_SCENARIO => {
                set_scenario(st, super::persistent::chunk_object(c));
                super::persistent::chunk_unown(c);
            }
            PS_TAG_CALAMITIES => {
                super::state::ee_gamecpp_state_set_calamity_helper(st as *mut c_void, c as *mut c_void);
                super::state::restorable_push_calamities(c);
                item = 0;
            }
            PS_TAG_ENVIRONMENT => {
                let manager = super::persistent::chunk_object(c);
                super::state::ee_gamecpp_state_set_environment(st as *mut c_void, manager as *mut c_void);
                super::state::restorable_push_environment(manager);
                super::persistent::chunk_unown(c);
            }
            PS_TAG_MULTIPLAYER => {}
            _ => r = 3,
        }
        delete_persistent(item);
        i += 1;
    }
    r
}

/// `EEGameState::SetDefaultMapCenter`: the camera centred on the middle of the map, if there is one.
pub fn ee_gamecpp_st_default_map_center(state: *mut c_void) {
    let st = state as P;
    let map = tail(st).mMap as P;
    if map == 0 {
        return;
    }
    let mut center = {
        // SAFETY: the live map's record
        let r = super::map::rts(map);
        r.mL195610 + r.mL195614
    } as f32
        * 0.5;
    center += 0.5;
    tail(st).mMapCenter = Ge3DPoint::new(center, center, 0.0);
}

/// `EEGameStateLoader::RestorePlayers`: the loaded players moved into the game state (players past the slot count
/// become closed loaded players) and, when hosting, the server slot given to the local player; the helper's error.
fn restore_players(st: P, helper: P) -> i64 {
    let mut local: i32 = 0;
    let max = super::persist_parts::fields(helper).mMaxPlayers;
    let mut players: Vec<P> = Vec::new();
    let r = super::persist_parts::pph_local_index(helper, &mut local) as i64;
    if r == PF_OK {
        tail(st).mLocalPlayer = local;
        // GetPlayers: the same test GetLocalPlayerIndex passed, so its players
        players = super::persist_parts::players(helper).clone();
        if tail(st).mInScenarioEditor == true {
            super::state::players_resize(players.len());
            tail(st).mNumPlayersMade = max as i32;
        } else {
            super::state::players_resize(max as usize);
            tail(st).mNumPlayersMade = max as i32;
        }
        if r == PF_OK {
            for (i, &pl) in players.iter().enumerate() {
                if tail(st).mInScenarioEditor == false && i as u32 >= max {
                    super::state::loaded_push(pl);
                    for j in 0..super::state::players_len() {
                        // SAFETY: two live players (EEPlayer::RemoveAlly)
                        ee_sim::units::player_rest::game::ee_units_player_rest(
                            super::state::player(j) as *mut c_void,
                            ee_sim::units::player_rest::EE_UNITS_PLAYER_REST_REMOVE_ALLY,
                            pl as u64,
                            0,
                            0,
                        );
                    }
                    let options = crate::gamecpp::records::state_options_ptr(st);
                    crate::gamecpp::records::opt_player_mut(super::global_objects::opt_slot(options, i as u32 - 1))
                        .mType = 4;
                } else {
                    super::state::player_set(i, pl);
                }
            }
        }
    }
    // only with the players read: a failed read left the list empty and the local index unset
    if r == PF_OK && super::net::present() && crate::gamecpp::net::global().is_server() {
        if players.len() > 1 {
            prts(players[1]).mSlot = PS_SLOT_NONE;
        }
        if (local as u32 as usize) < players.len() {
            prts(players[local as usize]).mSlot = PS_SLOT_SERVER;
        }
    }
    r
}

fn prts<'a>(pl: P) -> &'a mut EeUnitsRtsPlayerFields {
    // SAFETY: a live player's record
    crate::gamecpp::records::pl_rts_mut(pl)
}

/// Reads `(mType, mMediaAction, mFileName)` tuples for all effects in a saved scenario file's `PS_TAG_SCENARIO`
/// chunk without allocating a persistent object or touching `World`.
pub fn load_scenario_effects(name: &[u8]) -> Result<Vec<(i32, i32, Vec<u8>)>, i32> {
    let header = super::persist_parts::Header::new();
    let memory = super::persistent::MemFile::new(1000, 1);
    let text = std::ffi::CString::new(name).unwrap_or_default();
    let path = crate::gamecpp::globals::get!(gDataPath) as *mut c_void;
    let mut spec: *mut c_void = std::ptr::null_mut();
    let mut r = exec_ps(PsCmd::FindFile(path, text.as_ptr(), &mut spec));
    let found = spec as P;
    let mut effects = None;
    if r == PF_OK {
        r = Pf(found).open(PS_READ);
        if r == PF_OK {
            memory.load(found);
            r = header_load(header.0, memory.0);
            let tags = header_tags(header.0);
            let (hmaj, hmin) = hdr_versions(header.0);
            // port (decision D6): a chunk of a save older than 0.255 holds Windows-1252 text
            let legacy = r == PF_OK && !ee_sim::save_versions::EESaveTextIsUtf8(hmaj, hmin);
            ee_base::ustring::ee_ustring_set_legacy_text_load(legacy);
            for &t in &tags {
                let mut chunk = Chunk::new();
                if i64::from(t) == PS_TAG_SCENARIO {
                    r = chunk.load_from_file(memory.0);
                    if r == PF_OK {
                        let (cmaj, cmin) = (chunk.0.major, chunk.0.minor);
                        if let Some(payload) = chunk.0.payload_mut() {
                            match ee_sim::scenario::save::scan_manager_effects(payload, cmaj, cmin) {
                                Ok(list) => effects = Some(list),
                                Err(err) => r = i64::from(err),
                            }
                        } else {
                            r = i64::from(ee_base::fs::status::NOT_SUSPENDED);
                        }
                    }
                    break;
                }
                chunk.0.skip(&mut ee_base::fs::CppFile(memory.0 as *mut c_void));
            }
            ee_base::ustring::ee_ustring_set_legacy_text_load(false);
        }
        super::file_spec_delete(found);
    }
    match (r, effects) {
        (r, Some(list)) if r == PF_OK => Ok(list),
        (r, None) if r == PF_OK => Ok(Vec::new()),
        (r, _) => Err(r as i32),
    }
}

/// The platform layer's file calls (src/Platform).
/// cbindgen:ignore
#[cfg(not(test))]
mod plat {

    pub(crate) use ee_base::plat_sys::file::imp::PlatDeleteFile;
    pub(crate) use ee_base::plat_sys::thread::imp::PlatGetLastError;
}

/// `PLAT_MAX_PATH`.
const PS_MAX_PATH: usize = 260;

/// The text twin's path of a save (its volume, directory and `GetSaveTextName(file, false)`), or None when it is
/// longer than `PLAT_MAX_PATH`.
fn text_twin_path(volume: &[u8], directory: &[u8], file: &[u8]) -> Option<Vec<u8>> {
    let name = super::persist_text::save_text_name(file, file.len() as u32, false);
    let name = name.split(|&c| c == 0).next().unwrap_or(&[]);
    if volume.len() + directory.len() + name.len() > PS_MAX_PATH {
        return None;
    }
    Some([volume, directory, name, &[0]].concat())
}

/// DeleteSaveTextTwin: the old text twin (".txt") of a save deleted, as the original's unused debug file's Delete did
/// (FSBasicFile::Delete: a path longer than PLAT_MAX_PATH is left alone, a failure records the native error).
fn delete_text_twin(file: P) {
    let s = super::records::at_head_mut::<ee_base::fs::spec::EeFsSpec>(file, 0);
    let text = |t: &ee_base::fs::spec::EeFsString| super::slice_from_raw(t.string() as *const u8, t.length() as usize);
    let path = text_twin_path(text(&s.volume), text(&s.directory), text(&s.file));
    #[cfg(not(test))]
    if let Some(path) = path {
        exec_ps(PsCmd::DeleteFile(&path));
    }
    #[cfg(test)]
    let _ = path;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_text_twin_is_the_save_with_a_txt_extension() {
        assert_eq!(text_twin_path(b"C:", b"\\Saved\\", b"game.ees").unwrap(), b"C:\\Saved\\game.txt\0");
        // 200 + 52 + 8 = PLAT_MAX_PATH: still deleted; one more is left alone
        assert!(text_twin_path(&[b'x'; 200], &[b'y'; 52], b"long.ees").is_some());
        assert!(text_twin_path(&[b'x'; 200], &[b'y'; 53], b"long.ees").is_none());
    }

    #[test]
    fn the_tags_a_save_needs_once() {
        let need =
            [PS_TAG_CHECKSUM, PS_TAG_SEED, PS_TAG_CAMERA, PS_TAG_MAP, PS_TAG_PLAYERS, PS_TAG_SCENARIO, PS_TAG_WORLD];
        assert_eq!(need, [1, 2, 3, 4, 5, 6, 7]);
        assert_eq!((PS_TAG_MULTIPLAYER, PS_TAG_EFFECTS, PS_TAG_CALAMITIES), (8, 10, 11));
    }

    #[test]
    fn the_volumes_keep_their_bits() {
        MASTER_VOLUME.store((-0.0f32).to_bits(), Ordering::Relaxed);
        assert_eq!(f32::from_bits(MASTER_VOLUME.load(Ordering::Relaxed)).to_bits(), (-0.0f32).to_bits());
    }
}
