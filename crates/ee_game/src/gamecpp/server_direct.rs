//! The server's, the client's and the session host's calls on the C++ world, the lobby, the UI, the sounds and the
//! network engine, made directly on their Rust records and exports (were EEServer.cpp's EECore11OpC2 cases, each one
//! C++ statement; game core round 24). Network code: only a LAN game runs most of it.
#![cfg_attr(test, allow(dead_code))]

use std::collections::BTreeMap;
use std::ffi::c_void;
use std::sync::atomic::{AtomicU32, Ordering};
use std::sync::{Mutex, MutexGuard};

use ee_base::fs::spec::EeFsSpec;
use ee_base::ustring::{ee_ustring_startup_path, EeUStringObj, EeUWideStringObj};

use super::globals::get;
use super::wstr;
use super::{records, P};
use crate::screens::editor_selt::{c_format, EeScreensSeltArg as Arg};

/// `gGameVersion`'s text.
pub(crate) fn game_version() -> Vec<u8> {
    let mut out = Vec::new();
    crate::screens::str_direct::gt_game_version(crate::screens::game_cpp::EeScreensShimOut::of(&mut out));
    out
}

enum SdCmd<'a> {
    MbsCmp(&'a [u8], &'a [u8], bool),
    EeGlue(ee_won_lobby::eeglue::EeWonEeGlueCall, isize, isize),
    #[cfg(not(test))]
    DialogShow(*mut c_void, u32, *const c_void, *mut c_void, Option<Callback>, Option<Callback>, bool),
    LoadSound(&'a mut EeUStringObj),
    #[cfg(not(test))]
    OpenSaveGame(crate::screens::game_cpp::EeScreensShimText, crate::screens::game_cpp::EeScreensShimText, *mut P),
}

fn exec_sd(cmd: SdCmd<'_>) -> isize {
    // SAFETY: live platform string, WON glue, UI dialog, sound, and save-file handles
    unsafe {
        match cmd {
            SdCmd::MbsCmp(a, b, ignore_case) => {
                let eq = if ignore_case {
                    ee_base::plat_core::string::PlatMbsICmp(a.as_ptr(), b.as_ptr()) == 0
                } else {
                    ee_base::plat_core::string::PlatMbsCmp(a.as_ptr(), b.as_ptr()) == 0
                };
                eq as isize
            }
            SdCmd::EeGlue(call, a, b) => ee_won_lobby::eeglue::ee_won_eeglue_call(call, a, b, 0),
            #[cfg(not(test))]
            SdCmd::DialogShow(manager, kind, text, data, first, second, flag) => {
                crate::screens::dialog_inputs_ffi::ee_screens_dialog_show(
                    manager,
                    kind,
                    text,
                    1,
                    data,
                    first.map_or(core::ptr::null(), |f| f as *const c_void),
                    second.map_or(core::ptr::null(), |f| f as *const c_void),
                    core::ptr::null_mut(),
                    flag,
                );
                0
            }
            SdCmd::LoadSound(s) => {
                let (mut sample, mut instance): (u32, u32) = (0, 0);
                super::startup::ee_gamecpp_startup_load_sound(
                    core::ptr::from_ref(s).cast(),
                    0x31,
                    &mut sample,
                    &mut instance,
                    1,
                );
                s.free();
                0
            }
            #[cfg(not(test))]
            SdCmd::OpenSaveGame(name, dir, out) => {
                (crate::screens::ui15a_direct::ee_screenscpp_open_save_game_file(name, dir, out) == 0) as isize
            }
        }
    }
}

fn cmp_mbs(a: &[u8], b: &[u8], ignore_case: bool) -> bool {
    let (a, b) = (z(a), z(b));
    exec_sd(SdCmd::MbsCmp(&a, &b, ignore_case)) != 0
}

/// `PlatMbsICmp(a, b) == 0` (two texts, NUL-terminated here).
fn mbs_iequal(a: &[u8], b: &[u8]) -> bool {
    cmp_mbs(a, b, true)
}

/// `PlatMbsCmp(a, b) == 0` (UWideString's `==`).
fn mbs_equal(a: &[u8], b: &[u8]) -> bool {
    cmp_mbs(a, b, false)
}

fn z(text: &[u8]) -> Vec<u8> {
    let mut v: Vec<u8> = text.iter().copied().take_while(|&b| b != 0).collect();
    v.push(0);
    v
}

// ---- the lobby slot players (EEGameOptionsPlayer: the plain members, then the name)

/// `&player->mName` (a lobby slot player's UWideString).
pub(crate) fn player_name_of(player: P) -> P {
    super::global_objects::opt_player_name(player)
}

/// `to = from` (EEGameOptionsPlayer's operator=: every member, the name too).
pub(crate) fn player_copy(to: P, from: P) {
    // SAFETY: two live players' plain members
    *records::opt_player_mut(to) = *records::opt_player_mut(from);
    player_name_copy(to, from);
}

/// `to.mName = from.mName`.
pub(crate) fn player_name_copy(to: P, from: P) {
    wstr::assign_from(player_name_of(to), player_name_of(from));
}

/// `&gWorld.mLobbyOptions.mPlayers[i]` (GetLobbyOptions() is the same object).
pub(crate) fn lobby_player(i: i64) -> P {
    super::msg_direct::lobby_slot(i)
}

/// `PlatMbsICmp(a.mName, b.mName) == 0`.
pub(crate) fn name_iequal(a: P, b: P) -> bool {
    mbs_iequal(&wstr::bytes(a), &wstr::bytes(b))
}

/// `_mbsicmp(a, b) == 0` of a UWideString and a text.
pub(crate) fn name_iequal_bytes(a: P, b: &[u8]) -> bool {
    mbs_iequal(&wstr::bytes(a), b)
}

/// `a == b` of two UWideStrings.
pub(crate) fn wide_equal(a: P, b: P) -> bool {
    mbs_equal(&wstr::bytes(a), &wstr::bytes(b))
}

/// `version == gGameVersion` (a join request's version).
pub(crate) fn version_matches(version: P) -> bool {
    mbs_equal(&wstr::bytes(version), &game_version())
}

// ---- the messages (NEMRecord, EEMRecord)

/// `&request->GetString(index)` (an engine record's string member).
pub(crate) fn record_string(record: P, index: u32) -> P {
    crate::lle::netrecord::string(&mut crate::lle::netrecord::Native, record, index)
}

/// `new NEMRecord(kNetMessageClientConnectionRequestResponse, {error, second, first, the current CT},
/// {gGameVersion})` (the members' order the C++ case had: its a2 before its a1).
pub(crate) fn new_connection_response(server: P, error: i64, first: i64, second: i64) -> P {
    let ct = super::net::net(server as *const c_void).current_ct();
    let values = [error as i32 as u32, second as u8 as u32, first as u8 as u32, ct];
    let m = crate::lle::nemsg::make_fixed(
        ee_net::msgid::NEMessageID::kNetMessageClientConnectionRequestResponse as u8,
        values.as_ptr(),
        values.len(),
    );
    wstr::assign(record_string(m, 4), &game_version());
    m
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
    let values =
        [V::integer(player as i64), V::integer(slot as i64), V::integer(firewall_of(slot) as i64), V::string(address)];
    new_record(ee_sim::message_ids::EEMessageID::kMessagePlayerSlotInfo as u8, &values)
}

/// `server->GetClientAddress(slot, out)`.
pub(crate) fn client_address(server: P, slot: u8, out: P) {
    let engine = super::net::net(server as *const c_void).server;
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

fn eeglue_call(call: ee_won_lobby::eeglue::EeWonEeGlueCall, a: isize, b: isize) -> isize {
    exec_sd(SdCmd::EeGlue(call, a, b))
}

/// `EEGetLocalAddress(protocol, the network adapter)`: the lobby game's host address, else the protocol's.
pub(crate) fn local_address(protocol: P) -> P {
    let adapter = *super::records::at_head_mut::<u32>(super::global_objects::gNetworkAdapter.0 as P, 0);
    eeglue_call(ee_won_lobby::eeglue::EeWonEeGlueCall::LocalAddress, protocol as isize, adapter as isize) as P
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

/// The DisplayMessage callback after the host left (was EEClient.cpp's EECancelGameCallback; the form not read).
extern "C" fn cancel_game_callback(_form: *mut c_void) {
    ui_cancel_game();
}

/// `gUIManager->DisplayMessage(text, true, NULL, cancel ? the cancel-game callback : NULL, flag)`.
pub(crate) fn display_message(text: P, cancel: bool, flag: bool) {
    let callback: Option<Callback> = if cancel { Some(cancel_game_callback) } else { None };
    let manager = get!(gUIManager);
    error_display_at(
        manager,
        crate::screens::dialog::EE_SCREENS_DIALOG_MESSAGE,
        text as *const c_void,
        core::ptr::null_mut(),
        callback,
        None,
        flag,
    );
}

/// A message box's callback (handed its data).
pub(crate) type Callback = unsafe extern "C" fn(*mut c_void);

/// A game message box of `kind` (`EE_SCREENS_DIALOG_*`; ee/EEUIManager.h's `EEUIFErrorDisplay` on gUIManager,
/// centred, no close form) over the text's bytes: `gUIManager->DisplayMessage(text, true, data, first, flag)`,
/// `DisplayQuestion(text, true, data, first, second)`.
pub(crate) fn error_display(
    manager: *mut c_void,
    kind: u32,
    text: &[u8],
    data: *mut c_void,
    first: Option<Callback>,
    second: Option<Callback>,
    flag: bool,
) {
    let mut w = ee_base::ustring::EeUWideStringObj::from_bytes(text);
    error_display_at(manager, kind, core::ptr::from_ref(&w).cast::<c_void>(), data, first, second, flag);
    super::wstr::free_wide(&mut w);
}

/// As [`error_display`], over a `UWideString*`.
pub(crate) fn error_display_at(
    manager: *mut c_void,
    kind: u32,
    text: *const c_void,
    data: *mut c_void,
    first: Option<Callback>,
    second: Option<Callback>,
    flag: bool,
) {
    #[cfg(not(test))]
    exec_sd(SdCmd::DialogShow(manager, kind, text, data, first, second, flag));
    #[cfg(test)]
    let _ = (manager, kind, text, data, first, second, flag);
}

fn manager(call: ee_ui::managerobj::EeUiManagerCall, a: isize) -> isize {
    ee_ui::direct::manager_call(get!(gUIManager), call, a, 0, 0)
}

/// `gUIManager->GetFormByID(id)`.
pub(crate) fn form_by_id(id: i64) -> P {
    manager(ee_ui::managerobj::EeUiManagerCall::FormById, id as isize) as P
}

/// `gUIManager->GetCurrentForm()`.
pub fn current_form() -> P {
    manager(ee_ui::managerobj::EeUiManagerCall::CurrentForm, 0) as P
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
    manager(ee_ui::managerobj::EeUiManagerCall::IsFormVisible, form_by_id(id) as isize) != 0
}

/// `gUIManager->Push(gUIManager->GetFormByID(id))`.
pub(crate) fn push_form(id: i64) {
    // the lobby's form is model-backed: it has no form object; its screen is pushed at once
    #[cfg(not(test))]
    if id == i64::from(crate::screens::lobby_form::LE_FORM_LOBBY) {
        crate::screens::lobby_form_ffi::push();
        return;
    }
    manager(ee_ui::managerobj::EeUiManagerCall::Push, form_by_id(id) as isize);
}

/// `EELobbyPostConnectStatus(connected)`.
pub(crate) fn lobby_connect_status(connected: bool) {
    eeglue_call(ee_won_lobby::eeglue::EeWonEeGlueCall::PostConnectStatus, connected as isize, 0);
}

/// `sprintf(out, format, arguments)` (c_format's conversions).
pub(crate) fn sprintf(out: P, format: &[u8], args: &[Arg]) {
    wstr::assign(out, &c_format(format, args));
}

// ---- the C++ objects the UI thread takes (EEARust actions and EEHumanPlayer's name stay Empire Earth.cpp's cases)

/// `EECreateScreenEvent(code)`.
pub(crate) fn new_screen_event(code: u32) -> P {
    #[cfg(not(test))]
    return crate::screens::ui_make::ee_screenscpp_event_new(code) as P;
    #[cfg(test)]
    {
        let _ = code;
        0
    }
}

// ---- the lobby service (EEWonNet; never made in AoC)

/// `EEWonNetGameInfo`: its numbers' record, then the three texts.
#[repr(C)]
pub(crate) struct WonInfo {
    pub fields: ee_won_lobby::records::EeWonNetInfoFields,
    name: EeUWideStringObj,
    address: EeUWideStringObj,
    password: EeUWideStringObj,
}

impl WonInfo {
    pub(crate) fn new() -> Box<WonInfo> {
        let s = EeUWideStringObj::new;
        Box::new(WonInfo { fields: Default::default(), name: s(), address: s(), password: s() })
    }
}

impl Drop for WonInfo {
    fn drop(&mut self) {
        super::wstr::free_wide(&mut self.name);
        super::wstr::free_wide(&mut self.address);
        super::wstr::free_wide(&mut self.password);
    }
}

/// `gWonNet->call(info)` (GetGameInfo, SetGameInfo, RejoinRoom).
pub(crate) fn won_call(call: ee_won_lobby::wonnet::EeWonNetCall, a: isize) {
    let won = get!(gWonNet) as *const ee_won_lobby::wonnet::EeWonNet;
    // SAFETY: the live front end (the session asks only when there is one)
    super::won_call(won.cast(), call, a);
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
    let mut s = EeUStringObj::from_bytes(name);
    exec_sd(SdCmd::LoadSound(&mut s));
}

/// The session's `EELoadSound` (1 out of synch, else booted).
pub(crate) fn load_session_sound(out_of_synch: bool) {
    let name = sound_name(out_of_synch);
    load_sound(&name[..name.len() - 1]);
}

// ---- the files (FSFileSpec: its Rust record EeFsSpec at the object's address)

fn spec<'a>(file: P) -> &'a mut EeFsSpec {
    super::records::at_head_mut(file, 0)
}

/// `name.GetIndexedSubstring(length - 4, length)`'s text: the last four characters.
pub(crate) fn last_characters(name: P, length: i64) -> Vec<u8> {
    let mut sub = wstr::obj_mut(name).as_record_mut().map_or_else(ee_base::ustring::EeUWideString::default, |r| {
        r.indexed_substring((length - 4) as u32, length as u32)
    });
    let bytes = sub.as_bytes().to_vec();
    sub.free_buffer();
    bytes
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

fn startup_path(directory: bool) -> &'static ee_base::fs::spec::EeFsString {
    super::records::at_head_mut(ee_ustring_startup_path(directory) as P, 0)
}

/// `file->SetVolume(gStartupVolume)`.
pub(crate) fn file_set_volume_startup(file: P) {
    spec(file).volume.assign(startup_path(false));
}

/// `file->SetDirectory(gStartupDirectory + "data\\" + folder)`.
pub(crate) fn file_set_data_directory(file: P, folder: &[u8]) {
    let mut d = b"data\\".to_vec();
    d.extend_from_slice(folder);
    let dir = &mut spec(file).directory;
    dir.assign(startup_path(true));
    dir.append_bytes(&d);
}

/// `file->SetFile(name)`.
pub(crate) fn file_set_file(file: P, name: &[u8]) {
    spec(file).file.assign_bytes(name);
}

/// `file->Open(access) == kErrorOK` (1 read, 2 write).
pub(crate) fn file_open(file: P, access: u32) -> bool {
    spec(file).open(access) == 0
}

/// `file->Close()`.
pub(crate) fn file_close(file: P) {
    spec(file).close();
}

/// `file->Delete()`.
pub(crate) fn file_delete_on_disk(file: P) {
    spec(file).basic_delete();
}

/// `file->Create() == kErrorOK && file->Open(kFileAccessWrite) == kErrorOK`.
pub(crate) fn file_create_write(file: P) -> bool {
    spec(file).create() == 0 && file_open(file, 2)
}

/// `new FSFileSpec(*file)`: a new spec, then the path copied (closed, no handle).
pub(crate) fn file_clone(file: P) -> P {
    let copy = super::file_spec_new();
    spec(copy).assign(spec(file));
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
        let name = wstr::bytes(records::lobby_options_ptr() + super::global_objects::OPT_MAP_TYPE);
        let directory: &[u8] = if saved { b"Saved Games\\" } else { b"Scenarios\\" };
        let text = |t: &[u8]| EeScreensShimText { ptr: t.as_ptr(), len: t.len() };
        // SAFETY: the texts for the call; `out` the caller's
        exec_sd(SdCmd::OpenSaveGame(text(&name), text(directory), out as *mut P)) != 0
    }
    #[cfg(test)]
    {
        let _ = (saved, out);
        false
    }
}
