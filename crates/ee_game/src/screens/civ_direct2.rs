//! More of the civilization builder's and the civilization manager's host calls Rust answers itself (player/tech
//! lane, round 8): the calls of [`Cpp`](crate::screens::game_cpp::Cpp) marked `= civ_direct2::x` in game_cpp.rs,
//! which were one-statement C++ shims of EECivilizationBuilder.cpp: the class upgrades' range and speed (ee_sim's
//! own exports on their records), the game variant's factor, a player's selection areas, a unit's sight, and the
//! civilization manager's reads of its db file (any C++ file through ee_base's cppfile.rs).

use core::ffi::c_void;
use std::ffi::CString;
use std::sync::{Mutex, OnceLock};

use ee_base::fs::cppfile::{self, CppFile};
use ee_base::fs::spec::{self, EeFsSpec};
use ee_base::ustring::{ee_ustring_assign, ee_ustring_assign_text, ee_ustring_startup_path};
use ee_sim::app::unit_sets::ee_unit_sets_contains;
use ee_sim::units::player_objects::objects_of;
use ee_sim::world::{WorldRead, WorldView};

use crate::screens::game_cpp::{
    Cpp as _, EeScreensShimOut, EeScreensShimPtrOut, EeScreensShimText, EeScreensShimULongOut, Ffi,
};

fn token() -> WorldRead {
    // SAFETY: these calls come from hosts that hold the world (the module's threads)
    crate::gamecpp::records::world_read()
}

/// `gWorld.mPlayers[index]` (0: none).
fn player_handle(index: i64) -> u64 {
    let t = token();
    usize::try_from(index).ok().and_then(|i| WorldView::global(&t).and_then(|w| w.player(i))).map_or(0, |p| p.handle())
}

/// An upgrade's record, its class's, and the class's projectile class's (0: none).
fn upgrade_records(up: usize) -> (usize, usize, usize) {
    // SAFETY: a live class upgrade
    let Some(upgrade) = (unsafe { crate::gamecpp::records::upgrade_ptr(up).as_ref() }) else {
        return (0, 0, 0);
    };
    let fields = std::ptr::addr_of!(upgrade.fields) as usize;
    // SAFETY: a live unit class owned by the world
    let Some(class) = (unsafe { crate::gamecpp::records::class_ptr(upgrade.class_handle() as usize).as_ref() }) else {
        return (fields, 0, 0);
    };
    let class_fields = std::ptr::addr_of!(class.fields) as usize;
    // SAFETY: a live projectile unit class (or 0)
    let projectile_fields =
        unsafe { crate::gamecpp::records::class_ptr(class.projectile_class_handle() as usize).as_ref() }
            .map_or(0, |p| std::ptr::addr_of!(p.fields) as usize);
    (fields, class_fields, projectile_fields)
}

// ---- the simulation's host (civ_manager_calls.rs)

/// `upgrade->SetRange(v)` (EEUnitClass.cpp's: ee_units_upgrade_set_range on its records).
pub(crate) fn civh_put_range(up: usize, v: f32) {
    let (fields, class, projectile) = upgrade_records(up);
    // SAFETY: the live upgrade's, its class's and its projectile class's records
    unsafe {
        ee_sim::units::improve::ee_units_upgrade_set_range(
            &mut *(fields as *mut _),
            &*(class as *const _),
            if projectile == 0 { None } else { Some(&*(projectile as *const _)) },
            v,
        )
    }
}

/// `upgrade->SetMaxVelocity(v)` (EEUnitClass.cpp's: ee_units_upgrade_set_max_velocity on its records).
pub(crate) fn civh_put_max_velocity(up: usize, v: f32) {
    let (fields, class, _) = upgrade_records(up);
    // SAFETY: the live upgrade's and its class's records
    unsafe {
        ee_sim::units::stats::ee_units_upgrade_set_max_velocity(&mut *(fields as *mut _), &*(class as *const _), v)
    }
}

/// `gWorld.GetGameVariant()->GetFactor(kind)`: the factor of the first (set, factor) pair whose unit set holds the
/// type, else 0.
pub(crate) fn civh_variant_factor(kind: i64) -> f32 {
    // SAFETY: the world's game variant record
    let v = unsafe { &*crate::tech_tree::host::world_variant() };
    for i in 0..10 {
        if v.mSets[i] > 0 && ee_unit_sets_contains(v.mSets[i] as usize, kind as i32 as u32) {
            return v.mFactors[i];
        }
    }
    0.0
}

/// `civh_variant_factor` for ee_sim's scenario events (event_native.rs: was EECivilizationBuilder.cpp's shim).
pub fn ee_screenscpp_civh_variant_factor(kind: i64) -> f32 {
    civh_variant_factor(kind)
}

/// `unit->SightOnHere()`.
pub(crate) fn civh_sight_on(unit: usize) {
    // (units round 19: the unit's call by kind, ee_sim units unit_calls.rs)
    ee_sim::units::unit_calls::shims::sight_on_here(unit)
}

/// `unit->SightOffHere()`.
pub(crate) fn civh_sight_off(unit: usize) {
    ee_sim::units::unit_calls::shims::sight_off_here(unit)
}

/// `gWorld.mPlayers[player]->mSelectedGroup->ShowSelectionAreas()` (the group's op 7).
pub(crate) fn civh_show_selection_areas(player: i32) {
    let p = player_handle(player as i64);
    if p == 0 {
        return;
    }
    // SAFETY: the live player's objects record and its selected group
    unsafe {
        let group = (*objects_of(p)).mSelectedGroup;
        ee_sim::units::group_host::ee_units_group_do(group.cast(), 7, core::ptr::null_mut());
    }
}

// ---- the civilization manager's db file (civ_manager_obj.rs)

struct Chunk {
    bytes: [u8; 0x1000],
    read: u32,
    byte: u8,
}

static CHUNK: Mutex<Chunk> = Mutex::new(Chunk { bytes: [0; 0x1000], read: 0, byte: 0 });

fn chunk<R>(f: impl FnOnce(&mut Chunk) -> R) -> R {
    f(&mut CHUNK.lock().unwrap_or_else(|e| e.into_inner()))
}

/// `file->Open(kFileAccessRead)`.
pub(crate) fn civm_file_open(file: usize) -> i32 {
    // SAFETY: a live C++ file
    unsafe { cppfile::file_open(file as *mut c_void, 1) as i32 }
}

/// `file->Read(chunk, 0x1000, read)`.
pub(crate) fn civm_read_chunk(file: usize) -> i32 {
    chunk(|c| {
        // SAFETY: a live C++ file; the chunk's bytes and count
        unsafe { cppfile::file_read(file as *mut c_void, c.bytes.as_mut_ptr(), 0x1000, &mut c.read) }
    })
}

/// The chunk's 0x1000 bytes.
pub(crate) fn civm_chunk_bytes(o: EeScreensShimOut) {
    chunk(|c| {
        // SAFETY: an out text is a live Vec<u8> for the call
        unsafe { crate::screens::game_cpp::ee_screens_shim_out(o.0, c.bytes.as_ptr(), c.bytes.len()) }
    })
}

/// `file->Read(byte)`.
pub(crate) fn civm_read_byte(file: usize) -> i32 {
    chunk(|c| CppFile(file as *mut c_void).read_u8(&mut c.byte))
}

/// The byte `civm_read_byte` read.
pub(crate) fn civm_byte() -> u8 {
    chunk(|c| c.byte)
}

/// `file->Close()`.
pub(crate) fn civm_file_close(file: usize) {
    // SAFETY: a live C++ file
    unsafe { cppfile::file_close(file as *mut c_void) };
}

// ---- the civilization file being saved or loaded (EECBCivilizationFiles.cpp's gU565518 0x565518): a C++
// `FSFileSpec` made at its first use and kept for the process, its members set and called through its record (the
// class's layout is ee_base fs spec.rs' `EeFsSpec`; `SetVolume`, `SetDirectory` and `SetFile` are plain member
// assignments)

static GLOBAL_SPEC: OnceLock<usize> = OnceLock::new();

fn global_spec() -> *mut EeFsSpec {
    *GLOBAL_SPEC.get_or_init(|| Ffi.spec_new()) as *mut EeFsSpec
}

/// A shim's text as a C string (up to a NUL: a file name or a directory).
fn c_text(t: EeScreensShimText) -> CString {
    let bytes = if t.len == 0 || t.ptr.is_null() {
        &[][..]
    } else {
        // SAFETY: a shim's text lives for the call it is handed to
        unsafe { core::slice::from_raw_parts(t.ptr, t.len) }
    };
    CString::new(bytes.iter().copied().take_while(|&b| b != 0).collect::<Vec<u8>>()).unwrap_or_default()
}

fn shim_out(o: EeScreensShimOut, bytes: &[u8]) {
    // SAFETY: an out text is a live Vec<u8> for the call
    unsafe { crate::screens::game_cpp::ee_screens_shim_out(o.0, bytes.as_ptr(), bytes.len()) }
}

/// `spec->SetVolume(gStartupVolume)`.
fn set_volume_startup(spec: *mut EeFsSpec) {
    // SAFETY: a live spec; the startup volume is Rust-owned for the process
    unsafe { ee_ustring_assign((*spec).volume.us(), (*ee_ustring_startup_path(false)).usc()) }
}

/// `spec->SetDirectory(text)`.
fn set_directory(spec: *mut EeFsSpec, t: EeScreensShimText) {
    let s = c_text(t);
    // SAFETY: a live spec
    unsafe { ee_ustring_assign_text((*spec).directory.us(), s.as_ptr()) }
}

/// `spec->SetFile(text)`.
fn set_file(spec: *mut EeFsSpec, t: EeScreensShimText) {
    let s = c_text(t);
    // SAFETY: a live spec
    unsafe { ee_ustring_assign_text((*spec).file.us(), s.as_ptr()) }
}

pub(crate) fn cbh_f_volume() {
    set_volume_startup(global_spec());
}

pub(crate) fn cbh_f_directory(t: EeScreensShimText) {
    set_directory(global_spec(), t);
}

pub(crate) fn cbh_f_name(t: EeScreensShimText) {
    set_file(global_spec(), t);
}

pub(crate) fn cbh_f_open_read() -> i32 {
    // SAFETY: the live global spec
    unsafe { spec::ee_fs_spec_open(global_spec(), 1) as i32 }
}

pub(crate) fn cbh_f_open_write() -> i32 {
    // SAFETY: the live global spec
    unsafe { spec::ee_fs_spec_open(global_spec(), 2) as i32 }
}

pub(crate) fn cbh_f_close() -> i32 {
    // SAFETY: the live global spec
    unsafe { spec::ee_fs_spec_close(global_spec()) as i32 }
}

pub(crate) fn cbh_f_delete() -> i32 {
    // SAFETY: the live global spec
    unsafe { spec::ee_fs_basic_delete(global_spec()) as i32 }
}

pub(crate) fn cbh_f_create() -> i32 {
    // SAFETY: the live global spec
    unsafe { spec::ee_fs_spec_create(global_spec()) as i32 }
}

/// `gU565518.Write(bytes, length, written)`.
pub(crate) fn cbh_f_write(t: EeScreensShimText) -> i32 {
    let mut written: u32 = 0;
    // SAFETY: the live global spec; the shim's bytes live for the call
    unsafe { spec::ee_fs_spec_write(global_spec(), t.ptr, t.len as u32, &mut written) as i32 }
}

/// `gU565518.GetFile()`.
pub(crate) fn cbh_f_file(o: EeScreensShimOut) {
    // SAFETY: the live global spec
    shim_out(o, unsafe { (*global_spec()).file.bytes() });
}

/// `gStartupDirectory`.
pub(crate) fn cbh_startup_directory(o: EeScreensShimOut) {
    // SAFETY: the startup directory is Rust-owned for the process
    shim_out(o, unsafe { (*ee_ustring_startup_path(true)).bytes() });
}

pub(crate) fn civl_global_close() {
    // SAFETY: the live global spec
    unsafe { spec::ee_fs_spec_close(global_spec()) };
}

pub(crate) fn civl_global_volume() {
    set_volume_startup(global_spec());
}

pub(crate) fn civl_global_directory(t: EeScreensShimText) {
    set_directory(global_spec(), t);
}

pub(crate) fn civl_global_file(t: EeScreensShimText) {
    set_file(global_spec(), t);
}

/// `*spec = gU565518`.
pub(crate) fn civl_spec_assign_global(s: usize) {
    // SAFETY: two live specs
    unsafe { spec::ee_fs_spec_assign(s as *mut EeFsSpec, global_spec()) }
}

// ---- EELoadCivilization's file (civ_load.rs): a C++ spec of the data path's or the global's copy

static BYTES: Mutex<Vec<u8>> = Mutex::new(Vec::new());

/// `gDataPath->FindFile(path, *out)` (EEScreens.cpp's data_find_file).
pub(crate) fn civl_find(t: EeScreensShimText, out: EeScreensShimPtrOut) -> i32 {
    Ffi.data_find_file(t, out)
}

/// `new FSFileSpec` (EEScreens.cpp's spec_new).
pub(crate) fn civl_spec_new() -> usize {
    Ffi.spec_new()
}

pub(crate) fn civl_open(s: usize) -> i32 {
    // SAFETY: a live C++ file
    unsafe { cppfile::file_open(s as *mut c_void, 1) as i32 }
}

/// `spec->GetLength(*out)`.
pub(crate) fn civl_length(s: usize, out: EeScreensShimULongOut) -> i32 {
    // SAFETY: a live C++ file; the out number is writable
    unsafe { cppfile::file_length(s as *mut c_void, out.0) as i32 }
}

pub(crate) fn civl_buffer_resize(size: u64) {
    BYTES.lock().unwrap_or_else(|e| e.into_inner()).resize(size as usize, 0);
}

/// `spec->Read(buffer, size, read)`.
pub(crate) fn civl_read(s: usize, size: u64) -> i32 {
    let mut b = BYTES.lock().unwrap_or_else(|e| e.into_inner());
    let mut got: u32 = 0;
    // SAFETY: a live C++ file; the buffer holds `size` bytes (civl_buffer_resize)
    unsafe { cppfile::file_read(s as *mut c_void, b.as_mut_ptr(), size as u32, &mut got) }
}

pub(crate) fn civl_buffer(o: EeScreensShimOut) {
    let b = BYTES.lock().unwrap_or_else(|e| e.into_inner());
    shim_out(o, &b);
}

/// `PlatMessageShow("Empire Earth: civilization", text, PLAT_MESSAGE_ERROR)`.
pub(crate) fn civl_message(t: EeScreensShimText) {
    let s = c_text(t);
    // SAFETY: two C strings for the call
    unsafe { ee_base::plat_core::message::PlatMessageShow(c"Empire Earth: civilization".as_ptr(), s.as_ptr(), 0x10) }
}

pub(crate) fn civl_close(s: usize) {
    // SAFETY: a live C++ file
    unsafe { cppfile::file_close(s as *mut c_void) };
}

/// `delete spec` (EEScreens.cpp's spec_delete).
pub(crate) fn civl_delete(s: usize) {
    Ffi.spec_delete(s);
}

/// `civl_open` for ee_sim's scenario events (event_native.rs: was EECivilizationBuilder.cpp's shim).
pub fn ee_screenscpp_civl_open(s: usize) -> i32 {
    civl_open(s)
}

/// `civl_length` for ee_sim's scenario events (event_native.rs: was EECivilizationBuilder.cpp's shim).
pub fn ee_screenscpp_civl_length(s: usize, out: *mut u32) -> i32 {
    // SAFETY: a live C++ file; the out number is writable
    unsafe { cppfile::file_length(s as *mut c_void, out) as i32 }
}

// ---- the builder's file list's search path (civ_host.rs): a C++ path and spec of the builder's

static LIST_SPEC: OnceLock<usize> = OnceLock::new();
static LIST_PATH: Mutex<usize> = Mutex::new(0);

fn list_spec() -> usize {
    *LIST_SPEC.get_or_init(|| Ffi.spec_new())
}

fn list_path() -> usize {
    *LIST_PATH.lock().unwrap_or_else(|e| e.into_inner())
}

/// `path = new FSPath` (EEScreens.cpp's path_new).
pub(crate) fn cbh_path_new() {
    *LIST_PATH.lock().unwrap_or_else(|e| e.into_inner()) = Ffi.path_new();
}

pub(crate) fn cbh_spec_volume() {
    set_volume_startup(list_spec() as *mut EeFsSpec);
}

/// `spec.SetDirectory(gStartupDirectory + "Users\\default\\Civilizations\\")`.
pub(crate) fn cbh_spec_directory() {
    Ffi.spec_set_directory_startup(list_spec(), EeScreensShimText::of(b"Users\\default\\Civilizations\\"));
}

/// `path->AddDirectory(spec, true)`.
pub(crate) fn cbh_path_add() {
    Ffi.path_add_directory(list_path(), list_spec());
}

/// `list->SetSearchPaths(path)`.
pub(crate) fn cbh_fl_set_paths(list: usize) {
    crate::screens::scr_direct::file_list_set_paths(list, list_path());
}

/// `path->Dereference()`.
pub(crate) fn cbh_path_release() {
    Ffi.path_dereference(list_path());
}

// ---- the builder's calls other hosts already make (EEScreens.cpp's shims)

pub(crate) fn cbh_screen_event(code: u32) -> usize {
    Ffi.screen_event_new(code)
}

pub(crate) fn cbh_event_release(event: usize) {
    Ffi.event_dereference(event);
}

pub(crate) fn cbh_send_server(message: usize) {
    Ffi.send_to_server(message);
}

pub(crate) fn cbh_message_execute(message: usize) {
    Ffi.message_execute(message);
}

pub(crate) fn cbh_message_release(message: usize) {
    Ffi.message_dereference(message);
}

/// `gUIManager->DisplayMessage(text, 1, NULL, NULL, true)`.
pub(crate) fn cbh_message(t: EeScreensShimText) {
    Ffi.display_message(t, true);
}

pub(crate) fn cbh_post_action(action: usize) {
    Ffi.post_action(action);
}

pub(crate) fn cbh_action_release(action: usize) {
    Ffi.action_dereference(action);
}

pub(crate) fn civf_execute(message: usize) {
    Ffi.message_execute(message);
}

pub(crate) fn civf_release(message: usize) {
    Ffi.message_dereference(message);
}

// ---- the civilizations' and the players' names (their Rust records)

/// A shim's text up to a NUL (as `strcmp` reads it).
fn text_bytes(t: EeScreensShimText) -> Vec<u8> {
    c_text(t).into_bytes()
}

/// The civilization record's name (`EECivilization::mName`, a UWideString handle).
fn civ_name(civ: usize) -> Vec<u8> {
    if civ == 0 {
        return Vec::new();
    }
    // SAFETY: a live civilization's record
    unsafe { (*(civ as *const ee_sim::units::player_civ::EeGameCivFields)).mName.bytes_vec() }
}

/// `EEShimOut(out, civ->mName)`.
pub(crate) fn cbh_civ_name(civ: usize, o: EeScreensShimOut) {
    shim_out(o, &civ_name(civ));
}

/// `EEShimOutC(out, (const char*)civ->mName)`.
pub(crate) fn civc_civ_name(civ: usize, o: EeScreensShimOut) {
    shim_out(o, &civ_name(civ));
}

/// `gWorld.mPlayers[player]->mCivilizationFile + ".civ" == file`.
pub(crate) fn cbh_player_civ_file_is(player: u32, file: EeScreensShimText) -> bool {
    let p = player_handle(player as i64);
    if p == 0 {
        return false;
    }
    // SAFETY: the live player's names record
    let mut name = unsafe { (*ee_sim::units::player_objects::names_of(p)).mCivilizationFile.bytes_vec() };
    name.extend_from_slice(b".civ");
    name == text_bytes(file)
}

// ---- the civilization files' loads and the upgrade lists (player/tech round 13: the lists were
// `std::vector<EECivUpgrade>` scratch slots and a C++ context's member behind EECivilizationBuilder.cpp's and
// EEScreens.cpp's shims; they are Rust lists, the messages made from them Rust's)

use crate::screens::civ_load::{load_civilization, upgrades_of};

/// `EEGetCivilizationDirectory(user)`: the user's full path (`gStartupDirectory + "Users\\default\\Civilizations\\"`)
/// or the relative one (`"Civilizations\\"`).
pub(crate) fn civl_directory(user: bool, o: EeScreensShimOut) {
    if user {
        cbh_startup_directory(o);
        shim_out(o, b"Users\\default\\");
    }
    shim_out(o, b"Civilizations\\");
}

/// CVLD (TEST ONLY: the capture's record of one load; `out_name` the `UWideString*` as a C string).
pub(crate) fn civl_capture(
    name: EeScreensShimText,
    user: bool,
    result: i64,
    out_name: usize,
    upgrades: EeScreensShimText,
) {
    // SAFETY: the load's live out name
    let civ_name =
        unsafe { ee_base::ustring::ee_uwstring_text(crate::screens::str_direct::wide_at(out_name as *const c_void)) };
    let civ_name = if civ_name.is_null() {
        &[][..]
    } else {
        // SAFETY: a NUL-terminated buffer
        unsafe { core::ffi::CStr::from_ptr(civ_name) }.to_bytes()
    };
    crate::screens::civ_capture::load(
        &mut Ffi,
        raw_bytes(name),
        user,
        result as i32,
        civ_name,
        &upgrades_of(raw_bytes(upgrades)),
        &mut ee_sim::app::capture::commit,
    )
}

/// A shim text's bytes.
fn raw_bytes<'a>(t: EeScreensShimText) -> &'a [u8] {
    if t.len == 0 {
        &[]
    } else {
        // SAFETY: a text lives for the call it is handed to
        unsafe { core::slice::from_raw_parts(t.ptr, t.len) }
    }
}

/// `new EEMRecord(kind, {player, points, upgrades, name})` (`name` a `UWideString*`): a civilization's upgrades
/// requested or purchased.
pub(crate) fn civ_upgrades_message(kind: u8, player: u8, points: i32, upgrades: &[u32], name: usize) -> usize {
    use crate::gamecpp::mrecord::{new_record, EeGamecppMrValue as V};
    let list = V {
        list: upgrades.as_ptr().cast::<u8>(),
        list_count: upgrades.len(),
        list_element: core::mem::size_of::<u32>(),
        ..V::integer(0)
    };
    new_record(kind, &[V::integer(i64::from(player)), V::integer(points as i64), list, V::string(name)])
}

/// `new EEMRecord(kMessageCivUpgradesRequested, {player, 0, the upgrades, UWideString(name)})`.
pub(crate) fn cbh_request_new(player: u8, name: EeScreensShimText, upgrades: EeScreensShimText) -> usize {
    use ee_base::ustring::{ee_uwstring_new, EeUWideStringObj};
    let mut text = EeUWideStringObj { rec: ee_uwstring_new() };
    crate::screens::str_direct::assign_shim_text(text.rec, name);
    let kind = ee_sim::message_ids::EEMessageID::kMessageCivUpgradesRequested as u8;
    let list = upgrades_of(raw_bytes(upgrades));
    let message = civ_upgrades_message(kind, player, 0, &list, &text as *const EeUWideStringObj as usize);
    // SAFETY: this call's own string, copied by the record
    unsafe { text.free() };
    message
}

/// The predefined civilizations' form's loaded upgrades (was EEScreens.cpp's sPdcsUpgrades).
static PDCS_UPGRADES: Mutex<Vec<u32>> = Mutex::new(Vec::new());

fn pdcs_upgrades() -> std::sync::MutexGuard<'static, Vec<u32>> {
    PDCS_UPGRADES.lock().unwrap_or_else(|e| e.into_inner())
}

pub(crate) fn pdcs_upgrades_clear() {
    pdcs_upgrades().clear();
}

/// `EELoadCivilization(file, EEGetCivilizationDirectory(false), the form's name, the form's upgrades)`.
pub(crate) fn pdcs_load(file: EeScreensShimText) -> u32 {
    let mut list = std::mem::take(&mut *pdcs_upgrades());
    let name = crate::screens::str_direct::pdcs_name_at();
    let result = load_civilization(&mut Ffi, raw_bytes(file), false, name, &mut list);
    *pdcs_upgrades() = list;
    result as u32
}

/// `new EEMRecord(kMessageCivUpgradesRequested, {gWorld.mCurrentPlayer, 0, the form's upgrades, the form's name})`.
pub(crate) fn civ_request_new() -> usize {
    let list = pdcs_upgrades().clone();
    let kind = ee_sim::message_ids::EEMessageID::kMessageCivUpgradesRequested as u8;
    let player = crate::screens::civ_direct::cbh_player_id();
    civ_upgrades_message(kind, player, 0, &list, crate::screens::str_direct::pdcs_name_at())
}

/// `EEScreensPdcsControl(4)->SetCivilizationUpgrades(the form's upgrades)` (the statistics list).
pub(crate) fn sc_pdcs_set_upgrades() {
    let list = pdcs_upgrades().clone();
    let control = Ffi.sc_pdcs_control(4);
    crate::screens::civ_list::set_civilization_upgrades(&mut crate::screens::civ_whole_ffi::Host, control, &list)
}

/// `EELoadCivilization(*ctx->mFile, EEGetCivilizationDirectory(user), ctx->mName, ctx->mUpgrades)`.
pub(crate) fn civf_load(ctx: usize, user: bool) -> i64 {
    // SAFETY: the civilization file host's live context
    let x = unsafe { crate::screens::civ_file_calls::context(ctx) };
    let name = &x.name as *const ee_base::ustring::EeUWideStringObj as usize;
    load_civilization(&mut Ffi, &x.file, user, name, &mut x.upgrades) as i64
}

// ---- the list's line rectangle (`EEScratch<GERectangle>(kScratchCBRect)`: the record is Rust's) and the campaign's
// map name (player/tech round 13: were EECivilizationBuilder.cpp's one-statement shims)

/// `EEScratch<GERectangle>(kScratchCBRect)` (its default is the zeros).
fn cb_rect<'a>() -> &'a mut ee_ui::rect::UiRect {
    use crate::screens::scratch::{ee_screens_scratch, EeScreensScratch as S};
    use ee_ui::rect::UiRect;
    // SAFETY: a plain rectangle slot
    unsafe {
        let (size, align) = (core::mem::size_of::<UiRect>(), core::mem::align_of::<UiRect>());
        &mut *(ee_screens_scratch(S::kScratchCBRect, size, align, None) as *mut UiRect)
    }
}

pub(crate) fn cbl_rect_left() -> f32 {
    cb_rect().left
}

pub(crate) fn cbl_rect_right() -> f32 {
    cb_rect().right
}

pub(crate) fn cbl_rect_set_left(value: f32) {
    cb_rect().left = value;
}

pub(crate) fn cbl_rect_set_right(value: f32) {
    cb_rect().right = value;
}

pub(crate) fn cbl_rect_set_top(value: f32) {
    cb_rect().top = value;
}

pub(crate) fn cbl_rect_set_bottom(value: f32) {
    cb_rect().bottom = value;
}

/// `ee_gamecpp_options_campaign_map_name(&gWorld.mGameOptions, &EEScratch<UWideString>(kScratchCBString))`.
pub(crate) fn cbh_campaign_name() -> bool {
    let name = crate::screens::str_direct::cbh_string_at() as *mut c_void;
    crate::gamecpp::options::ee_gamecpp_options_campaign_map_name(crate::screens::civ_direct::game_options(), name)
}

// ---- the remaining shims of EECivilizationBuilder.cpp (deleted in sim round 2)

/// cbindgen:ignore
mod cb_sys {

    pub(crate) use ee_sim::units::player_econ::game::ee_units_player_virtual;
    pub(crate) use ee_sim::units::player_lists::ee_units_lists_add;
    pub(crate) use ee_ui::lle_hosts::ee_ui_font_table_host;
    pub(crate) use ee_ui::lle_hosts::ee_ui_table_setup_text;
}

static CB_PLAYERS: Mutex<Vec<u32>> = Mutex::new(Vec::new());

fn shim_bytes(t: EeScreensShimText) -> &'static [u8] {
    if t.len == 0 || t.ptr.is_null() {
        b""
    } else {
        // SAFETY: a shim text lives for the call
        unsafe { core::slice::from_raw_parts(t.ptr, t.len) }
    }
}

fn shim_cstr(t: EeScreensShimText) -> CString {
    let b = shim_bytes(t);
    let end = b.iter().position(|&c| c == 0).unwrap_or(b.len());
    // SAFETY: `end` stops before any NUL byte
    unsafe { CString::from_vec_unchecked(b[..end].to_vec()) }
}

pub(crate) fn cbh_close_form() -> i32 {
    crate::gamecpp::msg_direct::ui_close_form();
    0
}

pub(crate) fn cbh_print_float(value: f32) {
    use crate::screens::scratch::EeScreensScratch as S;
    let fmt_rec = crate::screens::str_direct::scratch(S::kScratchCBFormat);
    let out_rec = crate::screens::str_direct::scratch(S::kScratchCBString);
    let mut buf = [0u8; 1024];
    // SAFETY: live scratch UWideStrings; snprintf NUL-terminates `buf`
    unsafe {
        let fmt = ee_base::ustring::ee_uwstring_text(fmt_rec);
        if !fmt.is_null() {
            libc::snprintf(buf.as_mut_ptr().cast(), buf.len(), fmt, value as f64);
        }
        ee_base::ustring::ee_uwstring_assign_text(out_rec, buf.as_ptr().cast());
    }
}

pub(crate) fn cbh_print_text(text: EeScreensShimText) {
    use crate::screens::scratch::EeScreensScratch as S;
    let fmt_rec = crate::screens::str_direct::scratch(S::kScratchCBFormat);
    let out_rec = crate::screens::str_direct::scratch(S::kScratchCBString);
    let c = shim_cstr(text);
    let mut buf = [0u8; 1024];
    // SAFETY: live scratch UWideStrings; snprintf NUL-terminates `buf`
    unsafe {
        let fmt = ee_base::ustring::ee_uwstring_text(fmt_rec);
        if !fmt.is_null() {
            libc::snprintf(buf.as_mut_ptr().cast(), buf.len(), fmt, c.as_ptr());
        }
        ee_base::ustring::ee_uwstring_assign_text(out_rec, buf.as_ptr().cast());
    }
}

pub(crate) fn cbh_quote(text: EeScreensShimText, out: EeScreensShimOut) {
    let b = shim_bytes(text);
    let q = ee_data::text::quote_text(b);
    // SAFETY: `q` is readable for `q.len()`
    unsafe {
        crate::screens::game_cpp::ee_screens_shim_out(out.0, q.as_ptr(), q.len());
    }
}

unsafe extern "C" fn cb_answer_write(form: *mut c_void) {
    crate::screens::civ_whole_ffi::ee_screens_cb_answer(crate::screens::civ_whole::EE_SCREENS_CBW_ANSWER_WRITE, form);
}
unsafe extern "C" fn cb_answer_delete(form: *mut c_void) {
    crate::screens::civ_whole_ffi::ee_screens_cb_answer(crate::screens::civ_whole::EE_SCREENS_CBW_ANSWER_DELETE, form);
}
unsafe extern "C" fn cb_answer_accept(form: *mut c_void) {
    crate::screens::civ_whole_ffi::ee_screens_cb_answer(crate::screens::civ_whole::EE_SCREENS_CBW_ANSWER_ACCEPT, form);
}

pub(crate) fn cbh_question(text: EeScreensShimText, form: usize, answer: u32) {
    const ANSWERS: [crate::gamecpp::server_direct::Callback; 3] = [cb_answer_write, cb_answer_delete, cb_answer_accept];
    let manager = crate::gamecpp::globals::get!(gUIManager).cast();
    let b = shim_bytes(text);
    let end = b.iter().position(|&c| c == 0).unwrap_or(b.len());
    crate::gamecpp::server_direct::error_display(
        manager,
        crate::screens::dialog::EE_SCREENS_DIALOG_QUESTION,
        &b[..end],
        form as *mut c_void,
        Some(ANSWERS[answer as usize]),
        None,
        false,
    );
}

pub(crate) fn cbh_set_blink_flag(value: bool) {
    if let Some(f) = crate::gamecpp::records::main_form() {
        f.mIsButtonBlinking = value;
    }
}

pub(crate) fn cbh_main_builder_button(form: usize) -> usize {
    let ctl = ee_ui::direct::control(form as *mut c_void, 5); // kMainGameCivSelectorBuilder
    if ctl.is_null() {
        return 0;
    }
    if ee_ui::direct::control_is(ctl, ee_ui::controlobj::EeUiControlKind::BlinkingButton) {
        ctl as usize
    } else {
        0
    }
}

pub(crate) fn cbh_players_clear() {
    CB_PLAYERS.lock().unwrap_or_else(|e| e.into_inner()).clear();
}

pub(crate) fn cbh_players_push(player: u32) {
    CB_PLAYERS.lock().unwrap_or_else(|e| e.into_inner()).push(player);
}

pub(crate) fn cbh_reset_players_new() -> usize {
    let players = CB_PLAYERS.lock().unwrap_or_else(|e| e.into_inner());
    // SAFETY: allocates Rust-owned `EEARust(EE_SCREENS_GA_RESET_PLAYERS)`
    unsafe { crate::gamecpp::game_actions_cpp_host::reset_players_new(&players) }
}

fn ge_text(text: usize) -> *mut ee_render::ge::smallobj::EeGeText {
    // SAFETY: live `GEText` (sole member `*mut EeGeText`)
    unsafe { *(text as *const *mut ee_render::ge::smallobj::EeGeText) }
}

pub(crate) fn cbl_set_line(list: usize, line: u32, text: EeScreensShimText) {
    let Some(l) = ee_ui::direct::list(list as *mut c_void) else {
        return;
    };
    let c = shim_cstr(text);
    // SAFETY: live list and `UWideString` line at `line`
    unsafe {
        let slot = ee_ui::listobj::ee_ui_list_line(&l, 0, line as usize);
        if !slot.is_null() {
            ee_base::ustring::ee_uwstring_assign_text(crate::gamecpp::wstr::state(slot as usize), c.as_ptr());
        }
    }
}

pub(crate) fn cbl_copy_line(list: usize, line: u32, out: EeScreensShimOut) {
    let Some(l) = ee_ui::direct::list(list as *mut c_void) else {
        return;
    };
    // `copy_line_at` returns a `UWideString*`
    let slot = l.copy_line_at(line as usize);
    if slot != 0 {
        crate::screens::str_direct::out_wide(out, crate::gamecpp::wstr::state(slot));
    }
}

pub(crate) fn cbl_rect_copy(list: usize) {
    let ptr = ee_ui::direct::list_call(list as *mut c_void, ee_ui::listobj::EeUiListCall::CopyTextRectangle, 0, 0)
        .unwrap_or(0) as *const ee_ui::rect::UiRect;
    if !ptr.is_null() {
        // SAFETY: live rectangle returned by `CopyTextRectangle`
        *cb_rect() = unsafe { *ptr };
    }
}

pub(crate) fn cbl_copy_top(list: usize) -> f32 {
    let ptr = ee_ui::direct::list_call(list as *mut c_void, ee_ui::listobj::EeUiListCall::CopyTextRectangle, 0, 0)
        .unwrap_or(0) as *const ee_ui::rect::UiRect;
    if ptr.is_null() {
        0.0
    } else {
        // SAFETY: live rectangle
        unsafe { (*ptr).top }
    }
}

pub(crate) fn cbl_text(list: usize) -> usize {
    ee_ui::direct::list(list as *mut c_void).map_or(0, |l| l.text(0))
}

fn cbl_font_style(text: usize, bold: bool) {
    use ee_render::ge::smallobj::{
        ee_ge_font_name, ee_ge_font_value, ee_ge_text_font, ee_ge_text_set_font, EeGeFont, EeGeFontValue as V,
    };
    let t = ge_text(text);
    // SAFETY: live `GEText` and its `GEFont`
    unsafe {
        let font_cpp = ee_ge_text_font(t) as usize;
        if font_cpp == 0 {
            return;
        }
        let f = ee_render::ge::cppobj::counted::<EeGeFont>(font_cpp);
        let name = ee_ge_font_name(f);
        let bit = ee_render::gestate::GEFontStyle::kFontStyleBold as u32;
        let cur = ee_ge_font_value(f, V::Style) as u32;
        let style = if bold { cur | bit } else { cur & !bit };
        let quality = ee_ge_font_value(f, V::Quality) as u32;
        let size = ee_ge_font_value(f, V::Size) as u32;
        let next = ee_ui::fonttableobj::ee_ui_font_tables(
            ee_ui::fonttableobj::EeUiFontsCall::FindOrCreateFont,
            name as isize,
            style as isize,
            quality as isize,
            size as isize,
            Some(cb_sys::ee_ui_font_table_host),
        ) as *mut c_void;
        ee_ge_text_set_font(t, next);
    }
}

pub(crate) fn cbl_font_bold(text: usize) {
    cbl_font_style(text, true);
}

pub(crate) fn cbl_font_plain(text: usize) {
    cbl_font_style(text, false);
}

pub(crate) fn cbl_align_right(text: usize) {
    // SAFETY: live `GEText`; `kTextAlignRight == 2`
    unsafe { ee_render::ge::smallobj::ee_ge_text_set_alignment(ge_text(text), 2) };
}

pub(crate) fn cbl_align_left(text: usize) {
    // SAFETY: live `GEText`; `kTextAlignLeft == 0`
    unsafe { ee_render::ge::smallobj::ee_ge_text_set_alignment(ge_text(text), 0) };
}

pub(crate) fn cbl_text_set(text: usize, value: EeScreensShimText) {
    let b = shim_bytes(value);
    let end = b.iter().position(|&c| c == 0).unwrap_or(b.len());
    let mut w = crate::screens::hud_direct::CppWide::from_bytes(&b[..end]);
    // SAFETY: live `GEText` and temporary `UWideString`
    unsafe {
        ee_render::ge::smallobj::ee_ge_text_set_text(ge_text(text), core::ptr::from_ref(&w).cast::<c_void>());
        w.free();
    }
}

pub(crate) fn cbl_colour(text: usize, red: f32, green: f32, blue: f32) {
    // SAFETY: live `GEText` foreground color (3 floats)
    unsafe {
        let c = ee_render::ge::smallobj::ee_ge_text_color(ge_text(text), true);
        *c = red;
        *c.add(1) = green;
        *c.add(2) = blue;
    }
}

pub(crate) fn cbl_location_top_right(text: usize) {
    let r = *cb_rect();
    // SAFETY: live `GEText`
    unsafe {
        *ee_render::ge::smallobj::ee_ge_text_location(ge_text(text)) =
            ee_base::records::Ge2DPoint { x: r.right, y: r.top };
    }
}

pub(crate) fn cbl_location_top_left(text: usize) {
    let r = *cb_rect();
    // SAFETY: live `GEText`
    unsafe {
        *ee_render::ge::smallobj::ee_ge_text_location(ge_text(text)) =
            ee_base::records::Ge2DPoint { x: r.left, y: r.top };
    }
}

pub(crate) fn cbl_draw_clipped(list: usize, text: usize) -> i32 {
    let Some(form) = ee_ui::direct::with_fields(list as *mut c_void, |f| f.mForm) else {
        return 0;
    };
    if form.is_null() {
        return 0;
    }
    let r = *cb_rect();
    let mut f = crate::screens::civ_host::cbl_clip_rect_buf(r);
    ee_ui::direct::form_call_f(
        form,
        ee_ui::formobj::EeUiFormCall::DrawClippedText,
        text as isize,
        list as isize,
        &mut f,
    ) as i32
}

pub(crate) fn cbb_setup_text(table: usize, list: usize) {
    let text = cbl_text(list);
    if text != 0 {
        // SAFETY: live `UIControlsTable` and `GEText`
        unsafe { cb_sys::ee_ui_table_setup_text(table as *mut c_void, text as *mut c_void) };
    }
}

pub(crate) fn cbb_lines_count(lines: usize) -> usize {
    let ptrs = lines as *const *const ee_base::ustring::EeUWideStringObj;
    // SAFETY: live `std::vector<UWideString>`
    let (begin, end) = unsafe { (*ptrs, *ptrs.add(1)) };
    if begin.is_null() || end <= begin {
        0
    } else {
        unsafe { end.offset_from(begin) as usize }
    }
}

pub(crate) fn cbb_line(lines: usize, index: usize, out: EeScreensShimOut) {
    let ptrs = lines as *const *const ee_base::ustring::EeUWideStringObj;
    // SAFETY: live `std::vector<UWideString>` and valid `index`
    unsafe {
        let begin = *ptrs;
        let item = &*begin.add(index);
        crate::screens::str_direct::out_wide(out, item.rec);
    }
}

pub(crate) fn civf_send(message: usize) {
    crate::screens::es_direct::send_local(message as *mut c_void);
}

pub(crate) fn civf_chat_type() {
    use crate::gamecpp::mrecord::{new_record, EeGamecppMrValue as V};
    use ee_sim::message_ids::EEMessageID as M;
    let m = new_record(M::kMessageSelectPlayerChatType as u8, &[V::integer(0)]);
    crate::screens::es_direct::send_local(m as *mut c_void);
}

pub(crate) fn civf_chat() {
    use crate::gamecpp::mrecord::{new_record, EeGamecppMrValue as V};
    use crate::screens::scratch::EeScreensScratch as S;
    use ee_sim::message_ids::EEMessageID as M;
    let rec = crate::screens::str_direct::scratch(S::kScratchCFText);
    // SAFETY: live scratch UWideString
    let text = unsafe { ee_base::ustring::ee_uwstring_text(rec) };
    let bytes = if text.is_null() {
        &[][..]
    } else {
        // SAFETY: NUL-terminated string
        unsafe { core::ffi::CStr::from_ptr(text) }.to_bytes()
    };
    let mut w = crate::screens::hud_direct::CppWide::from_bytes(bytes);
    let m = new_record(M::kMessageInGameChat as u8, &[V::string(&w as *const _ as crate::gamecpp::P)]);
    // SAFETY: temporary wide string freed after record copied it
    unsafe { w.free() };
    crate::screens::es_direct::send_local(m as *mut c_void);
}

pub(crate) fn civf_random() {
    let _ = crate::gamecpp::app_direct::random_long(0, 1);
}

pub(crate) fn civh_hit_points(player: i32, kind: i64, factor: f32) {
    let p = player_handle(player as i64) as usize;
    if p == 0 {
        return;
    }
    let up = crate::screens::civ_direct::civh_upgrade(player, kind);
    crate::gamecpp::app_direct::upgrade_hit_points(up, kind, factor, p);
}

pub(crate) fn civh_population_limit(player: i32) -> i64 {
    let p = player_handle(player as i64) as usize;
    if p == 0 {
        return 0;
    }
    let refs = ee_sim::units::player::ee_units_player_refs(p as *const c_void);
    cb_sys::ee_units_player_virtual(
        &refs,
        ee_sim::units::player::EE_UNITS_PLAYER_POPULATION_LIMIT,
        core::ptr::null_mut(),
        0,
        0,
        false,
    ) as i32 as i64
}

pub(crate) fn civh_sound(kind: i64) -> usize {
    crate::preload_media::sound_get(kind as i32 as u32)
}

pub(crate) fn civh_sound_load(sound: usize) {
    if sound != 0 {
        // SAFETY: live `EESoundObject*` (`EEMedia` is its first base)
        unsafe { crate::preload_media::ee_media_load(sound as *mut c_void, true) };
    }
}

pub(crate) fn civh_effect(kind: i64) -> usize {
    ee_render::gfx::geffect_table::ee_gfx_geffect_get(kind as i32 as u32) as usize
}

fn effect_to_media(effect: usize) -> usize {
    effect + core::mem::offset_of!(crate::preload_media::EeGameGraphicEffect, media_kind)
}

pub(crate) fn civh_effect_load(effect: usize) {
    if effect != 0 {
        // SAFETY: live `EEGraphicEffect*`
        unsafe { crate::preload_media::ee_media_load(effect_to_media(effect) as *mut c_void, true) };
    }
}

pub(crate) fn civh_add_effect(player: i32, effect: usize) {
    let p = player_handle(player as i64);
    if p == 0 || effect == 0 {
        return;
    }
    // SAFETY: live player's objects record and media list
    unsafe {
        let lists = (*objects_of(p)).mLists;
        cb_sys::ee_units_lists_add(
            &mut *lists.cast(),
            ee_sim::units::player_lists::EE_UNITS_LISTS_MEDIA,
            effect_to_media(effect) as u64,
        );
    }
}

pub(crate) fn civm_powers_cost() -> i64 {
    crate::gamecpp::options::rule_long(&ee_data::ffi::game_rules().civ_builder.powers_cost) as i32 as i64
}
