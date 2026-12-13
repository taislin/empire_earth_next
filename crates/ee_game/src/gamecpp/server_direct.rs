//! The server's, the client's and the session host's calls on the C++ world, the lobby, the UI, the sounds and the
//! network engine, made directly on their Rust records and exports (were EEServer.cpp's EECore11OpC2 cases, each one
//! C++ statement; game core round 24). Network code: only a LAN game runs most of it.
#![cfg_attr(test, allow(dead_code))]

use std::collections::BTreeMap;
use std::ffi::c_void;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Mutex, MutexGuard};

use ee_base::fs::CppFile;
use ee_base::ustring::startup_path;

use super::globals::get;
use super::wstr;
use super::P;
use crate::screens::editor_selt::{c_format, EeScreensSeltArg as Arg};
use crate::screens::world_stack;

/// `gGameVersion`'s text.
pub(crate) fn game_version() -> Vec<u8> {
    let mut out = Vec::new();
    crate::screens::str_direct::gt_game_version(crate::screens::game_cpp::EeScreensShimOut::of(&mut out));
    out
}

// PlatMbsCmp and PlatMbsICmp operate on the text up to the first NUL.
// Use the same platform comparisons on bounded slices.
fn text(bytes: &[u8]) -> &[u8] {
    bytes.split(|&byte| byte == 0).next().unwrap_or_default()
}

pub(super) fn mbs_iequal(a: &[u8], b: &[u8]) -> bool {
    ee_base::plat_core::utf8::compare_folded(text(a), text(b)) == 0
}

pub(super) fn mbs_equal(a: &[u8], b: &[u8]) -> bool {
    text(a) == text(b)
}

// ---- the lobby slot players (EEGameOptionsPlayer: the plain members, then the name)

/// `&player->mName` (a lobby slot player's UWideString).
pub(crate) fn player_name_of(player: P) -> P {
    super::global_objects::opt_player_name(player)
}

/// `to.mName = from.mName`.
pub(crate) fn player_name_copy(to: P, from: P) {
    wstr::assign_from(player_name_of(to), player_name_of(from));
}

/// `&gWorld.mLobbyOptions.mPlayers[i]` (GetLobbyOptions() is the same object).
pub(crate) fn lobby_player(i: i64) -> P {
    super::msg_direct::lobby_slot(i)
}

// ---- the messages (NEMRecord, EEMRecord)

/// The firewall flag, version, player name and checksum travel in wire order.
#[cfg(not(test))]
pub(crate) fn connection_request(behind_firewall: bool, name: &[u8]) -> P {
    crate::lle::netrecord::new_filled(
        ee_net::msgid::NEMessageID::kNetMessageClientConnectionRequest as u8,
        &[i64::from(behind_firewall), i64::from(get!(gBinaryChecksum))],
        &[&game_version(), name],
    )
}

/// `new NEMRecord(kNetMessageClientConnectionRequestResponse, {error, second, first, the current CT},
/// {gGameVersion})` (the members' order the C++ case had: its a2 before its a1).
pub(crate) fn new_connection_response(server: P, error: i64, first: i64, second: i64) -> P {
    let ct = super::session_objs::handles(server).current_ct();
    crate::lle::netrecord::new_filled(
        ee_net::msgid::NEMessageID::kNetMessageClientConnectionRequestResponse as u8,
        &[i64::from(error as u32), i64::from(second as u8), i64::from(first as u8), i64::from(ct)],
        &[&game_version()],
    )
}

/// The firewall flags of the clients' slots (were EEServer's `mBehindFirewall`, a `std::map<unsigned char, bool>`:
/// an insert keeps a key's first value, a read of a missing key adds it as false). One server at a time: its
/// constructor and destructor clear it.
static BEHIND_FIREWALL: Mutex<BTreeMap<u8, bool>> = Mutex::new(BTreeMap::new());

fn firewall() -> MutexGuard<'static, BTreeMap<u8, bool>> {
    BEHIND_FIREWALL.lock().unwrap_or_else(|e| e.into_inner())
}

/// The firewall flags forgotten (the server made or deleted).
pub(crate) fn firewall_clear() {
    firewall().clear();
}

/// `mBehindFirewall.insert(slot, flag)`.
pub(crate) fn firewall_insert(slot: u8, flag: bool) {
    firewall().entry(slot).or_insert(flag);
}

/// `mBehindFirewall[slot]`.
pub(crate) fn firewall_of(slot: u8) -> bool {
    *firewall().entry(slot).or_insert(false)
}

/// `new EEMRecord(kMessagePlayerSlotInfo, {player, slot, the slot's firewall flag, address})`.
pub(crate) fn new_slot_info(player: u8, slot: u8, address: P) -> P {
    use super::mrecord::{new_record, EeGamecppMrValue as V};
    let address = wstr::bytes(address);
    let values =
        [V::integer(player as i64), V::integer(slot as i64), V::integer(firewall_of(slot) as i64), V::string(&address)];
    new_record(ee_sim::message_ids::EEMessageID::kMessagePlayerSlotInfo as u8, &values)
}

/// `server->GetClientAddress(slot, out)`.
pub(crate) fn client_address(server: P, slot: u8, out: P) {
    let engine = super::session_objs::handles(server).server;
    let protocol = ee_net::net::ffi_server::ee_net_sv_protocol(engine);
    let (r, addr) = ee_net::net::ffi_protocol::ee_net_pr_client_address(
        protocol,
        ee_net::net::ffi_server::ee_net_sv_server(engine),
        slot as u32,
    );
    if r == 0 {
        wstr::assign(out, &addr);
    }
}

/// `EEGetLocalAddress(protocol, the network adapter)`: the lobby game's host address, else the protocol's.
pub(crate) fn local_address(protocol: P) -> P {
    let adapter = super::global_objects::with_pref(|p| p.mNetworkAdapter as u32);
    ee_won_lobby::eeglue::local_address(protocol, adapter)
}

// ---- the user interface

fn post(message: u32, p1: usize, p2: usize) {
    crate::screens::ui_objects::ui_post(message, p1 as *mut c_void, p2 as *mut c_void);
}

/// `gUserInterface->PostCancelGame()` (0x412).
pub(crate) fn ui_cancel_game() {
    post(0x412, 0, 0);
}

/// `gUserInterface->PostHostMigrated()` (0x426).
pub(crate) fn ui_host_migrated() {
    post(0x426, 0, 0);
}

/// `gUserInterface->PostLobbyUpdateForm()` (0x438).
pub(crate) fn ui_lobby_form() {
    post(0x438, 0, 0);
}

/// `gUserInterface->PostLobbyShowTransferProgress(x, y)` (0x439).
pub(crate) fn ui_transfer(x: i64, y: i64) {
    post(0x439, x as i32 as isize as usize, y as i32 as isize as usize);
}

/// `gUserInterface->OpenForm(gUIManager->GetFormByID(id))` (0x40d).
pub(crate) fn ui_open_form(id: i64) {
    // the lobby's form is model-backed: it has no form object; its own posted event opens it
    #[cfg(not(test))]
    if id == i64::from(crate::screens::lobby_form::LE_FORM_LOBBY) {
        crate::screens::lobby_form_ffi::post_open();
        return;
    }
    post(0x40d, form_by_id(id) as usize, 0);
}

/// `gUserInterface->OpenForm(gUIManager->GetMainGameForm())` (0x40d).
pub(crate) fn ui_open_main_game_form() {
    post(0x40d, crate::screens::ui_objects::main_game_form() as usize, 0);
}

pub(crate) fn display_message(text: &[u8], cancel: bool, flag: bool) {
    let text = text.split(|&b| b == 0).next().unwrap_or_default();
    let handler: Option<fn(&[u8])> = if cancel { Some(|_| ui_cancel_game()) } else { None };
    error_display(text, handler, flag);
}

pub(crate) fn error_display(text: &[u8], handler: Option<fn(&[u8])>, flag: bool) {
    #[cfg(not(test))]
    {
        use crate::screens::dialog::{
            request::{Answer, Request},
            EE_SCREENS_DIALOG_MESSAGE,
        };
        let req = Request::new(text.to_vec(), [handler.map(|f| Answer::Handler(f, Vec::new())), None]);
        crate::screens::dialog_inputs_ffi::show(EE_SCREENS_DIALOG_MESSAGE, req, flag);
    }
    #[cfg(test)]
    let _ = (text, handler, flag);
}

/// `gUIManager->GetFormByID(id)`.
pub(crate) fn form_by_id(id: i64) -> P {
    world_stack::form_by_id(id as u32) as P
}

/// `gUIManager->GetCurrentForm()`.
pub fn current_form() -> P {
    world_stack::current_form_ptr() as P
}

/// Whether form `id` is the current form; a model-backed form (`iced_ui::nav`) is current when its screen tops
/// the screen stack.
pub(crate) fn form_is_current(id: i64) -> bool {
    match u32::try_from(id) {
        Ok(form) if !crate::iced_ui::creates_toolkit_form(form) => crate::iced_ui::nav_top_form() == Some(form),
        _ => current_form() == form_by_id(id),
    }
}

/// `gUIManager->IsFormVisible(gUIManager->GetFormByID(id))`.
pub(crate) fn form_visible(id: i64) -> bool {
    world_stack::is_visible(world_stack::form_by_id(id as u32))
}

/// `gUIManager->Push(gUIManager->GetFormByID(id))`.
pub(crate) fn push_form(id: i64) {
    // the lobby's form is model-backed: it has no form object; its screen is pushed at once
    #[cfg(not(test))]
    if id == i64::from(crate::screens::lobby_form::LE_FORM_LOBBY) {
        crate::screens::lobby_form_ffi::push();
        return;
    }
    let form = world_stack::form_by_id(id as u32);
    if !form.is_null() {
        world_stack::push(form);
    }
}

/// `EELobbyPostConnectStatus(connected)`.
pub(crate) fn lobby_connect_status(connected: bool) {
    ee_won_lobby::eeglue::post_connect_status(connected);
}

/// `sprintf(out, format, arguments)` (c_format's conversions).
pub(crate) fn sprintf(out: P, format: &[u8], args: &[Arg]) {
    wstr::assign(out, &c_format(format, args));
}

// ---- the C++ objects the UI thread takes (EEARust actions and EEHumanPlayer's name stay Empire Earth.cpp's cases)

/// `EECreateScreenEvent(code)`.
pub(crate) fn new_screen_event(code: u32) -> P {
    #[cfg(not(test))]
    return crate::screens::ui_make::ee_screenscpp_event_new(code);
    #[cfg(test)]
    {
        let _ = code;
        0
    }
}

// ---- the sounds

/// The server's last booted/out-of-synch sound (was EEServer.cpp's `sSample`).
static SAMPLE: AtomicU32 = AtomicU32::new(u32::MAX);

fn sound_name(out_of_synch: bool) -> &'static [u8] {
    if out_of_synch {
        b"sounds\\OutOfSynch.wav\0"
    } else {
        b"sounds\\Booted.wav\0"
    }
}

/// `sSample = gSoundManager->Load(the sound, 0x31, 1)`.
pub(crate) fn server_sound_load(out_of_synch: bool) -> u32 {
    let sm = get!(gSoundManager) as usize;
    let raw = sound_name(out_of_synch);
    let name = raw.strip_suffix(b"\0").unwrap_or(raw);
    let s = ee_audio::sound::managerobj::ee_sound_manager_load(sm, name, 0x31, 1);
    SAMPLE.store(s, Ordering::Relaxed);
    s
}

/// `gSoundManager->Play(sSample, 1, 0, 1, false, NULL)`.
pub(crate) fn server_sound_play() {
    let sm = get!(gSoundManager) as usize;
    ee_audio::sound::managerobj::ee_sound_manager_play(sm, SAMPLE.load(Ordering::Relaxed), 1.0, 0.0, 1.0, false);
}

/// `EELoadSound(UString(name), 0x31, sample, instance, 1)`.
pub(crate) fn load_sound(name: &[u8]) {
    super::startup::load_sound(name, true);
}

/// The session's `EELoadSound` (1 out of synch, else booted).
pub(crate) fn load_session_sound(out_of_synch: bool) {
    let name = sound_name(out_of_synch);
    load_sound(&name[..name.len() - 1]);
}

// ---- the files (FSFileSpec: its Rust record EeFsSpec at the object's address)

/// `name.GetIndexedSubstring(length - 4, length)`'s text: the last four characters.
pub(crate) fn last_characters(name: P, length: i64) -> Vec<u8> {
    wstr::indexed_bytes(name, (length - 4) as u32, length as u32)
}

/// A UString global's text (its storage holds the C++ object: the record's pointer).
fn ustring_global(storage: *const c_void) -> Vec<u8> {
    wstr::narrow::bytes(storage as P)
}

/// The data folder of a transfer's file by its extension (gSavedGameExtension, gScenarioExtension,
/// gCampaignExtension, compared ignoring case); None for another.
pub(crate) fn extension_kind(extension: &[u8]) -> Option<&'static [u8]> {
    use super::global_objects as g;
    // (the globals' storage: addresses only)
    let (saved, scenario, campaign) = (
        ustring_global(core::ptr::addr_of!(g::gSavedGameExtension).cast()),
        ustring_global(core::ptr::addr_of!(g::gScenarioExtension).cast()),
        ustring_global(core::ptr::addr_of!(g::gCampaignExtension).cast()),
    );
    if mbs_iequal(extension, &saved) {
        Some(b"Saved Games\\")
    } else if mbs_iequal(extension, &scenario) {
        Some(b"Scenarios\\")
    } else if mbs_iequal(extension, &campaign) {
        Some(b"Campaigns\\")
    } else {
        None
    }
}

/// `file->SetVolume(gStartupVolume)`.
pub(crate) fn file_set_volume_startup(file: P) {
    CppFile(file as *mut c_void).as_file_mut().as_spec_mut().volume.assign(startup_path(false));
}

/// `file->SetDirectory(gStartupDirectory + "data\\" + folder)`.
pub(crate) fn file_set_data_directory(file: P, folder: &[u8]) {
    let mut d = b"data\\".to_vec();
    d.extend_from_slice(folder);
    let mut handle = CppFile(file as *mut c_void);
    let mut view = handle.as_file_mut();
    let dir = &mut view.as_spec_mut().directory;
    dir.assign(startup_path(true));
    dir.append_bytes(&d);
}

/// `file->SetFile(name)`.
pub(crate) fn file_set_file(file: P, name: &[u8]) {
    CppFile(file as *mut c_void).as_file_mut().as_spec_mut().file.assign_bytes(name);
}

/// `file->Open(access) == kErrorOK` (1 read, 2 write).
pub(crate) fn file_open(file: P, access: u32) -> bool {
    CppFile(file as *mut c_void).as_file_mut().as_spec_mut().open(access) == 0
}

/// `file->Close()`.
pub(crate) fn file_close(file: P) {
    CppFile(file as *mut c_void).as_file_mut().as_spec_mut().close();
}

/// `file->Delete()`.
pub(crate) fn file_delete_on_disk(file: P) {
    CppFile(file as *mut c_void).as_file_mut().as_spec_mut().basic_delete();
}

/// `file->Create() == kErrorOK && file->Open(kFileAccessWrite) == kErrorOK`.
pub(crate) fn file_create_write(file: P) -> bool {
    CppFile(file as *mut c_void).as_file_mut().as_spec_mut().create() == 0 && file_open(file, 2)
}

/// `new FSFileSpec(*file)`: a new spec, then the path copied (closed, no handle).
pub(crate) fn file_clone(file: P) -> P {
    let copy = super::file_spec_new();
    let source = CppFile(file as *mut c_void);
    CppFile(copy as *mut c_void).as_file_mut().as_spec_mut().assign(source.as_file().as_spec());
    copy
}

/// `delete file`.
pub(crate) fn file_free(file: P) {
    super::file_spec_delete(file);
}

/// `EEOpenSaveGameFile(gWorld.mLobbyOptions.mMapType, saved ? "Saved Games\\" : "Scenarios\\", *out) == kErrorOK`.
pub(crate) fn open_lobby_game_file(saved: bool, out: &mut P) -> bool {
    #[cfg(not(test))]
    {
        use crate::screens::game_cpp::EeScreensShimText;
        let name = wstr::bytes(super::records::lobby_options_ptr() + super::global_objects::OPT_MAP_TYPE);
        let directory: &[u8] = if saved { b"Saved Games\\" } else { b"Scenarios\\" };
        let text = EeScreensShimText::of;
        crate::screens::ui15a_direct::ee_screenscpp_open_save_game_file(text(&name), text(directory), out) == 0
    }
    #[cfg(test)]
    {
        let _ = (saved, out);
        false
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lobby_names_use_the_platform_fold_and_stop_at_nul() {
        assert!(mbs_iequal("Éva".as_bytes(), "éVA\0suffix".as_bytes()));
        assert!(!mbs_equal(b"Name", b"name"));
        assert!(mbs_equal(b"name\0tail", b"name"));
        assert!(!mbs_iequal(b"\xff", b"\xfe"));
    }
}
