//! The screens' calls answered in Rust that were one-statement `ee_screenscpp_*` shims of EEScreens.cpp (LLE/UI
//! round 10): the calls of [`Cpp`](crate::screens::game_cpp::Cpp) marked `= es_direct::name` in game_cpp.rs. Each
//! C++ statement only called what is already Rust (a lock's, the WON object's, the user interface thread's posts, the
//! physics' post, the clock, the window's platform calls, the texture manager's), read or wrote a global Rust stores,
//! or kept a plain value in a scratch slot; Rust now makes that call itself.
// (`c_ulong` is `u32` on Windows and `u64` on LP64: the casts between it and the calls' numbers stay)
#![allow(clippy::unnecessary_cast)]

use core::ffi::c_void;
use core::sync::atomic::{AtomicUsize, Ordering};

use ee_base::ts::{
    ee_ts_lock_read, ee_ts_lock_read_unlock, ee_ts_lock_write, ee_ts_lock_write_unlock, ee_ts_section_enter,
    ee_ts_section_leave, EeTsLock, EeTsSection,
};
use ee_won_lobby::wonnet::{ee_won_wonnet_call, EeWonNet, EeWonNetCall};

use crate::gamecpp::global_objects as gobj;
use crate::gamecpp::globals::{get, set};
use crate::gamecpp::records;
use crate::screens::scratch::{ee_screens_scratch, EeScreensScratch as S};

// ---- the helpers

/// `gWorld.mLobbyOptions.mLock` (`GetLock()`).
fn options_lock() -> *const EeTsLock {
    // SAFETY: the world's options live for the process; their lock member holds the Rust lock
    unsafe { *((records::lobby_options_ptr() + gobj::OPT_LOCK) as *const *const EeTsLock) }
}

/// `gWonNet` (a WON object Rust made).
fn won() -> *const EeWonNet {
    get!(gWonNet) as *const EeWonNet
}

/// `EEScratch<T>(slot)` of a plain type (its zeros are its value: no constructor runs).
fn plain<T>(slot: S) -> *mut T {
    // SAFETY: a plain slot, sized and aligned for T
    unsafe { ee_screens_scratch(slot, core::mem::size_of::<T>(), core::mem::align_of::<T>(), None) as *mut T }
}

/// `gUserInterface->Post(message, p1, p2)`.
fn ui_post(message: u32, p1: usize, p2: usize) -> i32 {
    let ui = get!(gUserInterface) as *const _;
    // SAFETY: the live UI object (its record heads it)
    unsafe { crate::screens::ui_objects_ffi::ee_screens_ui_post(ui, message, p1 as *mut c_void, p2 as *mut c_void) }
}

/// A global reference's storage (`gobj::gX.0`: the member it names).
fn long_at(r: &gobj::EeRef) -> *mut i32 {
    r.0 as *mut i32
}

// ---- the lobby options' lock (`gWorld.mLobbyOptions.mLock` / `gWorld.GetLobbyOptions().mLock`)

/// `->WriteLock()`.
pub fn options_write_lock() {
    // SAFETY: the options' live lock
    unsafe { ee_ts_lock_write(options_lock()) }
}

/// `->WriteUnlock()`.
pub fn options_write_unlock() {
    // SAFETY: as options_write_lock
    unsafe { ee_ts_lock_write_unlock(options_lock()) }
}

/// `->ReadLock()`.
pub fn options_read_lock() {
    // SAFETY: as options_write_lock
    unsafe { ee_ts_lock_read(options_lock()) }
}

/// `->ReadUnlock()`.
pub fn options_read_unlock() {
    // SAFETY: as options_write_lock
    unsafe { ee_ts_lock_read_unlock(options_lock()) }
}

pub fn lobby_options_write_lock() {
    options_write_lock()
}

pub fn lobby_options_write_unlock() {
    options_write_unlock()
}

pub fn lobby_options_read_lock() {
    options_read_lock()
}

pub fn lobby_options_read_unlock() {
    options_read_unlock()
}

/// `ee_gamecpp_options_set_defaults(&gWorld.mLobbyOptions)`.
pub fn options_set_defaults() {
    crate::gamecpp::options::ee_gamecpp_options_set_defaults(records::lobby_options_ptr() as *mut c_void)
}

pub fn lobby_options_set_defaults() {
    options_set_defaults()
}

/// `gWorld.GetLobbyOptions().SetLoadType(type)`.
pub fn lobby_options_set_load_type(load_type: i32) {
    records::lobby_options().mLoadType = load_type as u32 as u32;
}

/// `&gWorld.mLobbyOptions`.
pub fn game_options_ptr() -> usize {
    records::lobby_options_ptr()
}

/// `gWorld.mGhostUnitsLock->Enter()`.
pub fn ghosts_lock_enter() {
    // SAFETY: the world's live section
    unsafe { ee_ts_section_enter(records::g_fields().mGhostUnitsLock as *const EeTsSection) }
}

/// `gWorld.mGhostUnitsLock->Leave()`.
pub fn ghosts_lock_leave() {
    // SAFETY: as ghosts_lock_enter
    unsafe { ee_ts_section_leave(records::g_fields().mGhostUnitsLock as *const EeTsSection) }
}

// ---- plain globals

/// `gLocalPlayerOut = value`.
pub fn set_local_player_out(value: bool) {
    set!(gLocalPlayerOut, value);
}

/// `gCameraFollowing = following`.
pub fn set_camera_following(following: bool) {
    set!(gCameraFollowing, following);
}

/// `gFreeCamera`.
pub fn gv_free_camera() -> bool {
    get!(gFreeCamera)
}

/// `gCameraMaxZoom`.
pub fn gv_max_zoom() -> f32 {
    get!(gCameraMaxZoom)
}

/// `gDifficultyLevel = level` (the settings' computer player difficulty).
pub fn set_difficulty_level(level: i32) {
    // SAFETY: the reference's member of gGamePreferences
    unsafe { *long_at(&gobj::gDifficultyLevel) = level as i32 }
}

/// `gDifficultyLevel2 = level` (the last game options' difficulty).
pub fn set_difficulty_level2(level: i32) {
    // SAFETY: as set_difficulty_level
    unsafe { *long_at(&gobj::gDifficultyLevel2) = level as i32 }
}

/// `gDifficultyLevel`.
pub fn gv_difficulty() -> i32 {
    // SAFETY: as set_difficulty_level
    unsafe { *long_at(&gobj::gDifficultyLevel) as i32 }
}

/// `gHiddenUnitsMode = mode`.
pub fn sc_mg_set_hidden_mode(mode: u32) {
    // SAFETY: as set_difficulty_level
    unsafe { *long_at(&gobj::gHiddenUnitsMode) = mode as i32 }
}

/// `gHiddenUnitsMode`.
pub fn gv_hidden_mode() -> i32 {
    // SAFETY: as set_difficulty_level
    unsafe { *long_at(&gobj::gHiddenUnitsMode) as i32 }
}

/// `gZoomEnabled`.
pub fn gv_zoom_enabled() -> bool {
    // SAFETY: the reference's member of gGamePreferences (a bool)
    unsafe { *(gobj::gZoomEnabled.0 as *const bool) }
}

/// `gGameStateLoadType = type`.
pub fn set_game_state_load_type(load_type: i32) {
    // SAFETY: the reference's member of gGameState
    unsafe { *long_at(&gobj::gGameStateLoadType) = load_type as i32 }
}

/// `gGameState.mGameOptions.SetIsMultiplayer(false)`.
pub fn game_state_single() {
    // SAFETY: the reference's member of gGameState (a bool)
    unsafe { *(gobj::gGameStateIsMultiplayer.0 as *mut bool) = false }
}

/// `gSoundManager`.
pub fn gv_sound_manager() -> usize {
    get!(gSoundManager) as usize
}

/// `gConductor != NULL`.
pub fn gv_has_conductor() -> bool {
    !get!(gConductor).is_null()
}

/// `gCommunications != NULL`.
pub fn gv_comms() -> bool {
    !get!(gCommunications).is_null()
}

/// `EEScratch<unsigned long>(kScratchLobbyStartTime) = TMGetTime()`.
pub fn lobby_start_time_now() {
    // SAFETY: the plain slot
    unsafe { *plain::<u32>(S::kScratchLobbyStartTime) = ee_base::time::ee_time_get() as u32 }
}

// ---- the saved main game form (0x563144, gSavedMainGameForm: only the screens read it)

static SAVED_MAIN_FORM: AtomicUsize = AtomicUsize::new(0);

/// `gSavedMainGameForm = gUIManager->GetMainGameForm()`.
pub fn save_main_game_form() {
    SAVED_MAIN_FORM.store(records::ui_manager().mMainGameForm as usize, Ordering::Relaxed);
}

/// `gSavedMainGameForm = NULL`.
pub fn rc_forget_main_form() {
    SAVED_MAIN_FORM.store(0, Ordering::Relaxed);
}

/// `gSavedMainGameForm != NULL`.
pub fn gv_saved_main_form() -> bool {
    SAVED_MAIN_FORM.load(Ordering::Relaxed) != 0
}

/// `gUserInterface->OpenForm(gSavedMainGameForm)`.
pub fn rc_open_saved_main_form() {
    ui_post(0x40d, SAVED_MAIN_FORM.load(Ordering::Relaxed), 0);
}

// ---- the WON object (`gWonNet`)

/// `gWonNet`.
pub fn won_net() -> usize {
    won() as usize
}

/// `gWonNet = NULL`.
pub fn sc_won_net_clear() {
    set!(gWonNet, core::ptr::null_mut());
}

/// `gWonNet->ClearGameList()`.
pub fn won_clear_game_list() {
    // SAFETY: the live WON object
    unsafe { ee_won_wonnet_call(won(), EeWonNetCall::ClearGameList, 0, 0, 0) };
}

/// `gWonNet->RejoinRoom(flag)`.
pub fn won_rejoin_room(flag: bool) -> bool {
    // SAFETY: as won_clear_game_list
    unsafe { ee_won_wonnet_call(won(), EeWonNetCall::RejoinRoom, flag as isize, 0, 0) != 0 }
}

/// `gWonNet->LeaveRoom()`.
pub fn won_leave_room() {
    // SAFETY: as won_clear_game_list
    unsafe { ee_won_wonnet_call(won(), EeWonNetCall::LeaveRoom, 0, 0, 0) };
}

// ---- the window's platform calls (platform/PlatWindow.h: ee_base's)

/// cbindgen:ignore
mod plat {
    pub(crate) use ee_base::plat_sdl::exports::PlatWindowGetDisplayLogicalSize;
    pub(crate) use ee_base::plat_sdl::exports::PlatWindowSetFixedSize;
    pub(crate) use ee_base::plat_sdl::exports::PlatWindowSetFullscreen;
    pub(crate) use ee_base::plat_sdl::exports::PlatWindowSetSize;
    extern "C" {
        pub fn srand(seed: core::ffi::c_uint);
        pub fn rand() -> core::ffi::c_int;
    }
}

/// `PlatWindowSetFixedSize(window, fixed)`.
pub fn window_set_fixed_size(window: usize, fixed: i32) {
    // SAFETY: the game's live window
    unsafe { plat::PlatWindowSetFixedSize(window as *mut _, fixed) }
}

/// `PlatWindowSetFullscreen(window, full)`.
pub fn window_set_fullscreen(window: usize, full: i32) {
    // SAFETY: as window_set_fixed_size
    unsafe { plat::PlatWindowSetFullscreen(window as *mut _, full) };
}

/// `PlatWindowSetSize(window, width, height)`.
pub fn window_set_size(window: usize, width: i32, height: i32) {
    // SAFETY: as window_set_fixed_size
    unsafe { plat::PlatWindowSetSize(window as *mut _, width, height) }
}

/// `PlatWindowGetDisplayLogicalSize(NULL, width, height)`.
pub fn display_logical_size(
    width: crate::screens::game_cpp::EeScreensShimI32Out,
    height: crate::screens::game_cpp::EeScreensShimI32Out,
) -> i32 {
    // SAFETY: the out arguments are the caller's live numbers
    unsafe { plat::PlatWindowGetDisplayLogicalSize(core::ptr::null_mut(), width.0, height.0) }
}

// ---- the user interface thread's posts (ee/EEUserInterface.h: Rust's)

/// `gUserInterface->PostEvent(event, NULL)`.
pub fn post_event(event: usize) {
    let ui = get!(gUserInterface) as *const _;
    // SAFETY: the live UI object; the event a live C++ event
    unsafe {
        crate::screens::ui_objects_ffi::ee_screens_ui_post_event(ui, event as *mut c_void, core::ptr::null_mut())
    };
}

/// `gUserInterface->PostPauseInformation(paused)`.
pub fn post_pause_information(paused: bool) {
    ui_post(0x427, paused as usize, 0);
}

/// `gUserInterface->SwitchToForm(form)`.
pub fn uh_switch_to_form(form: usize) {
    ui_post(0x414, form, 0);
}

/// `gUserInterface->PostAction(action)`.
pub fn post_action(action: usize) {
    crate::screens::actions_ffi::ee_screens_actions_post(action as *mut c_void)
}

/// `gUserInterface->ResizeGameScreen(EEMenuWidth(), EEMenuHeight(), true, false)`.
pub fn rc_resize_menu() {
    let s = records::settings();
    let width = crate::gamecpp::posix_main::ee_gamecpp_menu_width(s.mGameWindowWidth, s.mGameWindowHeight);
    crate::screens::ui_calls_ffi::ee_screens_ui_resize_game_screen(
        width as u32,
        crate::gamecpp::posix_main::menu_height() as u32,
        true,
        false,
    );
}

// ---- other Rust calls

/// `gPhysics->mThread->Post(message, NULL, NULL, true)`.
pub fn physics_post(message: u32) {
    crate::physics::ee_physics_post(get!(gPhysics), message);
}

/// `ee_ge_texman_update_mip_filter(gTextureManager->mRust, mode)`.
pub fn rc_mip_filter(mode: u32) {
    let texture_manager = get!(gTextureManager) as *const *mut ee_render::ge::texobj::EeGeTextureManager;
    // SAFETY: the live texture manager (its one member is its Rust object)
    unsafe {
        let manager = *texture_manager;
        ee_render::ge::texobj::ee_ge_texman_update_mip_filter(manager, mode as u32)
    }
}

/// `srand(TMGetTime())`.
pub fn rc_srand_time() {
    // SAFETY: the C library's generator
    unsafe { plat::srand(ee_base::time::ee_time_get()) }
}

/// `rand()`.
pub fn rc_rand() -> u32 {
    // SAFETY: as rc_srand_time
    unsafe { plat::rand() as u32 }
}

// ---- the communications (`gCommunications`: its members are ee_net's, NESynchronousCommunications.h)

use crate::gamecpp::net;
use ee_net::net::ffi_comms::EeNetCommsField;

/// `kSlotNone`, `kSlotServer` (rust/net/msgid.h).
const SLOT_NONE: u8 = 255;
const SLOT_SERVER: u8 = 254;

/// `gCommunications->IsServer()`.
pub fn gv_is_server() -> bool {
    net::global().server != 0
}

/// `gCommunications->IsClient()`.
pub fn gv_is_client() -> bool {
    net::global().is_client()
}

/// `gCommunications->GetIsMultiplayerSession()`.
pub fn gv_multiplayer_session() -> bool {
    net::global().get(EeNetCommsField::IsMultiplayerSession) != 0
}

pub fn comms_multiplayer() -> bool {
    gv_multiplayer_session()
}

pub fn uh_comms_multiplayer() -> bool {
    gv_multiplayer_session()
}

/// `gCommunications->GetNumberOfCTsProcessedInPhysics()`.
pub fn gv_cts_processed() -> u32 {
    net::global().get(EeNetCommsField::CtsProcessed)
}

/// `gCommunications->GetNumberOfCTsProcessedInPhysics() > 0`.
pub fn uh_comms_started() -> bool {
    gv_cts_processed() > 0
}

/// `gCommunications->GetNumHumanPlayers()`.
pub fn gv_humans() -> u32 {
    net::global().get(EeNetCommsField::NumHumanPlayers) as u8 as u32
}

/// `gCommunications->ProcessLocalUserInput(message, kSlotServer)`.
pub fn send_to_server(message: usize) {
    net::global().local_input(message as *mut c_void, SLOT_SERVER);
}

/// `gCommunications->ProcessGuaranteedLocalUserInput(message, kSlotNone)`.
pub(crate) fn guaranteed_local(message: *mut c_void) {
    let n = net::global();
    if n.server == 0 {
        ee_net::net::ffi_client::ee_net_cl_process_user_input(n.client, message as usize, SLOT_NONE, true);
    } else {
        ee_net::net::ffi_server::ee_net_sv_process_local_user_input(n.server, message as usize, SLOT_NONE);
    }
}

/// `ProcessGuaranteedLocalUserInput(ee_gamecpp_new_full_player(&slot, &slot.mName), kSlotNone)` of the lobby
/// options' slot `index`.
pub fn send_full_player(index: u32) {
    let slot = gobj::opt_slot(records::lobby_options_ptr(), index);
    // SAFETY: the lobby options' live slot and its name
    let message = unsafe {
        crate::gamecpp::mrecord::ee_gamecpp_new_full_player(
            slot as *const _,
            gobj::opt_slot_name(records::lobby_options_ptr(), index) as *const c_void,
        )
    };
    guaranteed_local(message);
}

/// `ProcessGuaranteedLocalUserInput(ee_gamecpp_new_full_options(&gWorld.mLobbyOptions, &...mMapType), kSlotNone)`.
pub fn send_full_options() {
    let o = records::lobby_options_ptr();
    // SAFETY: the lobby options and their map type
    let message = unsafe {
        crate::gamecpp::mrecord::ee_gamecpp_new_full_options(o as *const _, (o + gobj::OPT_MAP_TYPE) as *const c_void)
    };
    guaranteed_local(message);
}

/// The server of `gCommunications` (the game's only server class is EEServer).
fn server() -> ee_net::net::ffi_server::EeNetServer {
    net::global().server
}

/// `dynamic_cast<EEServer*>(gCommunications)`: the object when it is a server, else NULL.
pub fn server_dynamic() -> usize {
    if server() == 0 {
        0
    } else {
        get!(gCommunications) as usize
    }
}

/// `server->GetIsGamePaused()`.
pub fn server_paused(server: usize) -> bool {
    net::net(server as *const c_void).get(EeNetCommsField::IsGamePaused) != 0
}

/// `server->PauseGame()`.
pub fn server_pause(server: usize) {
    ee_net::net::ffi_server::ee_net_sv_pause_game(net::net(server as *const c_void).server, true)
}

/// `static_cast<EEServer*>(gCommunications)->StartThreads()`.
pub fn server_start_threads() {
    ee_net::net::ffi_server::ee_net_sv_start_threads(server())
}

/// `->StopPing()`.
pub fn server_stop_ping() {
    net::global().sv_set(ee_net::net::ffi_server::EeNetSvSet::Ping, 0)
}

/// `->StartPing()`.
pub fn rc_le_start_ping() {
    net::global().sv_set(ee_net::net::ffi_server::EeNetSvSet::Ping, 1)
}

/// `->AllowNewPlayers(allow)`.
pub fn server_allow_new_players(allow: bool) {
    ee_net::net::ffi_server::ee_net_sv_allow_new_players(server(), allow)
}

/// `->SetGameState(state)` (an unsigned char).
pub fn server_set_game_state(state: u32) {
    net::global().sv_set(ee_net::net::ffi_server::EeNetSvSet::GameState, state as u8 as u32)
}

/// `->AbortXfer(id)`.
pub fn server_abort_xfer(id: u32) {
    ee_net::net::ffi_server::ee_net_sv_abort_xfer(server(), id)
}

// ---- the scenario intro's manager (`EEUISCIFormManager::Get()`: its record's flags and Rust members)

use crate::screens::form_managers::sci_fields;
use crate::screens::hud_fields::EeScreensSciFormFields as SciF;
use crate::screens::sci_calls::ffi as sci;

/// `EEUISCIFormManager::Get()`'s record over `f`.
fn with_intro<R>(f: impl FnOnce(&mut SciF) -> R) -> R {
    let m = sci::ee_screens_sci_get();
    f(sci_fields(m))
}

/// `->mIsInGame`.
pub fn gv_intro_in_game() -> bool {
    with_intro(|r| r.mIsInGame)
}

/// `->mIsLoadingFromGame`.
pub fn gv_intro_loading() -> bool {
    with_intro(|r| r.mIsLoadingFromGame)
}

/// `->mIsCampaign`.
pub fn gv_intro_campaign() -> bool {
    with_intro(|r| r.mIsCampaign)
}

/// `->mScrollBriefingToEnd`.
pub fn gv_intro_scroll() -> bool {
    with_intro(|r| r.mScrollBriefingToEnd)
}

/// `->mIsLoadingFromGame = value`.
pub fn uh_intro_set_loading_from_game(value: bool) {
    with_intro(|r| r.mIsLoadingFromGame = value)
}

/// `->mIsInGame = value`.
pub fn uh_intro_set_in_game(value: bool) {
    with_intro(|r| r.mIsInGame = value)
}

/// `(&->mIsInGame)[which] = value`: mIsInGame, mIsLoadingFromGame, mIsCampaign, mScrollBriefingToEnd.
pub fn intro_set_flag(which: u32, value: bool) {
    with_intro(|r| match which {
        0 => r.mIsInGame = value,
        1 => r.mIsLoadingFromGame = value,
        2 => r.mIsCampaign = value,
        3 => r.mScrollBriefingToEnd = value,
        _ => {}
    })
}

/// `ee_screens_sci_get_map(Get(), spec)`.
pub fn intro_get_map(spec: usize) {
    sci::ee_screens_sci_get_map(sci::ee_screens_sci_get(), spec);
}

/// `ee_screens_sci_get_sound(Get(), spec)`.
pub fn intro_get_sound(spec: usize) {
    sci::ee_screens_sci_get_sound(sci::ee_screens_sci_get(), spec);
}

/// `ee_screens_sci_open_map(Get())`.
pub fn intro_open_map() -> bool {
    sci::ee_screens_sci_open_map(sci::ee_screens_sci_get())
}

/// `ee_screens_sci_has_media(Get())`.
pub fn uh_intro_has_media() -> bool {
    sci::ee_screens_sci_has_media(sci::ee_screens_sci_get())
}

// ---- the chat log's system lines (`gUserInterface->AddChatLogEntry(text, y)`: EEUserInterface.h, Rust's)

/// `AddChatLogEntry(GEColor(1, 1, 1), " > ", text, kWorldChatLogDisplayTime * 3, 2)`: posted as message 0x418.
fn chat_log_line(t: crate::screens::game_cpp::EeScreensShimText) {
    let text = str_direct::shim_c_text(t);
    let time = ee_data::tables::ee_data_world_entry(
        ee_data::world_constants::EEWorldConstant::kWorldChatLogDisplayTime as u32,
    )
    .mLongValue
    .wrapping_mul(3);
    let head =
        crate::screens::chat_log_ffi::EeScreensChatLogHead { colour: [1.0, 1.0, 1.0], kind: 2, time: time as u32 };
    let entry = crate::screens::chat_log_ffi::ee_screens_chat_entry_new(
        head,
        c" > ".as_ptr(),
        text.as_ptr().cast::<core::ffi::c_char>(),
    );
    ui_post(0x418, entry as usize, 0);
}

/// `gUserInterface->AddChatLogEntry(EEShimText(text), value)`.
pub fn add_chat_log(text: crate::screens::game_cpp::EeScreensShimText, _value: i32) {
    chat_log_line(text)
}

/// `gUserInterface->AddChatLogEntry(EEShimText(text), 0)`.
pub fn tp_mg_chat_log(text: crate::screens::game_cpp::EeScreensShimText) {
    chat_log_line(text)
}

/// `gUserInterface->PostEnterScenarioEditor(gUIManager->GetInScenarioEditor())`.
pub fn post_enter_scenario_editor() -> i32 {
    ui_post(0x411, records::ui_manager().mInScenarioEditor as usize, 0) as i32
}

// ---- the lobby options' strings (UWideString handles: str_direct's record calls)

use crate::screens::game_cpp::{EeScreensShimOut, EeScreensShimText};
use crate::screens::str_direct;

/// `gWorld.mLobbyOptions.mMapType = EEShimText(text)`.
pub fn tp_le_map_type(text: EeScreensShimText) {
    let w = str_direct::wide_at((records::lobby_options_ptr() + gobj::OPT_MAP_TYPE) as *const c_void);
    str_direct::assign_shim_text(w, text);
}

/// A slot's name (`GOP(p)->mName`).
fn slot_name(p: usize) -> *mut ee_base::ustring::EeUWideString {
    let o = records::lobby_options_ptr();
    str_direct::wide_at((p + gobj::opt_slot_name(o, 0) - gobj::opt_slot(o, 0)) as *const c_void)
}

/// `GOP(p)->mName = EEShimText(name)`.
pub fn lp_set_name(p: usize, name: EeScreensShimText) {
    str_direct::assign_shim_text(slot_name(p), name);
}

/// `EEShimOut(out, GOP(p)->mName)`.
pub fn lp_name(p: usize, out: EeScreensShimOut) {
    str_direct::out_wide(out, slot_name(p));
}

/// `gWorld.GetLobbyOptions().mPlayers[slot].mName = EEShimText(name)`.
pub fn lobby_player_set_name(slot: u32, name: EeScreensShimText) {
    lp_set_name(gobj::opt_slot(records::lobby_options_ptr(), slot), name);
}

/// `&GOPT(options)->mPlayers[index]`.
pub fn options_player(options: usize, index: u32) -> usize {
    gobj::opt_slot(options, index)
}

/// `gGamePreferences.mSettings.mLastQuickSave = EEShimText(name)`.
pub fn settings_set_last_quick_save(name: EeScreensShimText) {
    let w = str_direct::wide_at((gobj::prefs() + gobj::PREFS_SETTINGS + gobj::SET_LAST_QUICK_SAVE) as *const c_void);
    str_direct::assign_shim_text(w, name);
}

// ---- the scratch slots of plain values (pointers and numbers: their zeros are their value)

/// `EEScratch<T*>(slot)`'s pointer.
fn ptr_slot(slot: S) -> usize {
    // SAFETY: the plain slot
    unsafe { *plain::<usize>(slot) }
}

/// `EEScratch<T*>(slot) = NULL`.
fn clear_slot(slot: S) {
    // SAFETY: the plain slot
    unsafe { *plain::<usize>(slot) = 0 }
}

/// `EEScratch<EEGameOptionsPlayer*>(kScratchLobbyBoot)`.
pub fn lobby_boot() -> usize {
    ptr_slot(S::kScratchLobbyBoot)
}

/// `EEScratch<EEGameOptionsPlayer*>(kScratchLobbyBoot) = copy` (the boot question's answers).
pub fn lobby_boot_set(copy: usize) {
    // SAFETY: the plain slot
    unsafe { *plain::<usize>(S::kScratchLobbyBoot) = copy }
}

pub fn lobby_boot_clear() {
    clear_slot(S::kScratchLobbyBoot)
}

pub fn lobby_file_clear() {
    clear_slot(S::kScratchLobbyFile)
}

pub fn lobby_file() -> usize {
    ptr_slot(S::kScratchLobbyFile)
}

pub fn lobby_header() -> usize {
    ptr_slot(S::kScratchLobbyHeader)
}

/// `EEScratch<EEPSaveGameHeader*>(kScratchLobbyHeader) != NULL`.
pub fn gv_has_header() -> bool {
    lobby_header() != 0
}

/// `EEScratch<EEPSaveGameHeader*>(kScratchLobbyHeader) && EEScratch<FSFileSpec*>(kScratchLobbyFile)`.
pub fn lobby_has_file() -> bool {
    lobby_header() != 0 && lobby_file() != 0
}

pub fn lobby_copy() -> usize {
    ptr_slot(S::kScratchLobbyCopy)
}

pub fn lobby_copy_exists() -> bool {
    lobby_copy() != 0
}

pub fn cem_spec_clear() {
    clear_slot(S::kScratchCampaignEditorSpec)
}

pub fn cem_file_clear() {
    clear_slot(S::kScratchCampaignEditorFile)
}

pub fn protocol_clear() {
    clear_slot(S::kScratchShimProtocol)
}

pub fn ll_check_clear() {
    clear_slot(S::kScratchLLCheck)
}

pub fn ll_check_file() -> usize {
    ptr_slot(S::kScratchLLCheck)
}

pub fn tt_adapters_protocol_clear() {
    clear_slot(S::kScratchAdaptersProtocol)
}

pub fn tt_adapters_has_protocol() -> bool {
    ptr_slot(S::kScratchAdaptersProtocol) != 0
}

pub fn sc_mouse_entity_clear() {
    clear_slot(S::kScratchScreensMouse)
}

pub fn sc_mouse_entity_present() -> bool {
    ptr_slot(S::kScratchScreensMouse) != 0
}

pub fn sc_dsu_clear() {
    clear_slot(S::kScratchDebugSound)
}

pub fn sc_dsu_unit_clear() {
    clear_slot(S::kScratchDsuUnit)
}

pub fn sc_dsu_has_sound() -> bool {
    ptr_slot(S::kScratchDebugSound) != 0
}

/// `EEScratch<EECampaignFormManager*>(kScratchPgsCampaign) = EECampaignFormManager::Get()`.
pub fn tp_pgs_campaign_get() {
    // SAFETY: the plain slot
    unsafe { *plain::<usize>(S::kScratchPgsCampaign) = crate::campaign::ee_campaign_form_manager() as usize }
}

/// `EEScratch<unsigned char>(kScratchCEMByte)`.
pub fn cem_file_byte() -> u32 {
    // SAFETY: the plain slot
    unsafe { *plain::<u8>(S::kScratchCEMByte) as u32 }
}

// ---- the chat log's colour (`EEScratch<GEColor>(kScratchChatLogColour)`, made white as GEColor() makes it)

/// `EEScratchMake<GEColor>`: `GEColor()`, white.
unsafe fn make_colour(at: *mut c_void) {
    // SAFETY: the slot's fresh memory, sized and aligned for three floats
    unsafe { *(at as *mut [f32; 3]) = [1.0; 3] };
}

/// The colour's red, green and blue.
fn colour() -> *mut [f32; 3] {
    // SAFETY: the colour's slot (three floats), made white
    unsafe { ee_screens_scratch(S::kScratchChatLogColour, 12, 4, Some(make_colour)) as *mut [f32; 3] }
}

pub fn cl_red() -> f32 {
    // SAFETY: the live slot
    unsafe { (*colour())[0] }
}

pub fn cl_green() -> f32 {
    // SAFETY: the live slot
    unsafe { (*colour())[1] }
}

pub fn cl_blue() -> f32 {
    // SAFETY: the live slot
    unsafe { (*colour())[2] }
}

pub fn cl_set_red(v: f32) {
    // SAFETY: the live slot
    unsafe { (*colour())[0] = v }
}

pub fn cl_set_green(v: f32) {
    // SAFETY: the live slot
    unsafe { (*colour())[1] = v }
}

pub fn cl_set_blue(v: f32) {
    // SAFETY: the live slot
    unsafe { (*colour())[2] = v }
}

// ---- the world, the settings, the tables, the campaign manager, the rasterizers, the sound manager

/// `gWorld.GetCurrentPlayer()`.
pub fn current_player() -> usize {
    records::world_current_player(records::g_world())
}

/// `EEFormation::Create(kind)` (ee_sim formations units.rs).
pub fn formation_new(kind: i32) -> usize {
    ee_sim::formations::units::formation_new(kind as i32) as usize
}

/// `formation->mB5C = true`.
pub fn formation_set_b5c(formation: usize) {
    crate::gamecpp::msg_direct::formation_set_b5c(formation, true);
}

/// `formation->Dereference()`.
pub fn formation_dereference(formation: usize) {
    ee_sim::formations::units::formation_dereference(formation as u64);
}

/// `gWorld.GetCurrentPlayer()->GetSelectedGroup()->GetFormation()->GetType()`.
pub fn mg_formation_type() -> i64 {
    let group = crate::gamecpp::message::selected_group(current_player());
    crate::gamecpp::msg_direct::group_formation_type(group) as i64
}

/// `gWorld.GetUnit(id)`.
pub fn world_unit(id: u64) -> usize {
    crate::rts::world::g_world_unit(id as u32)
}

/// `gGamePreferences.GetSettings().mWindowMode`.
pub fn settings_window_mode() -> u32 {
    records::settings().mWindowMode as u32
}

/// `gWorldTable.GetLongValue(kWorldCivilizationBuilderPoints)`.
pub fn civ_builder_points() -> i32 {
    ee_data::tables::ee_data_world_entry(
        ee_data::world_constants::EEWorldConstant::kWorldCivilizationBuilderPoints as u32,
    )
    .mLongValue
}

/// `ee_campaign_update_checksum(EECampaignFormManager::Get())`.
pub fn campaign_update_checksum() {
    // SAFETY: the live manager
    unsafe { crate::campaign::ee_campaign_update_checksum(crate::campaign::ee_campaign_form_manager()) }
}

pub fn rc_campaign_update_checksum() {
    campaign_update_checksum()
}

/// `EECampaignFormManager::GetBuiltInCampaign(EEShimText(text))`.
pub fn cem_built_in(text: EeScreensShimText) -> u32 {
    let name = str_direct::shim_c_text(text);
    crate::campaign::built_in_campaign(name.split(|&b| b == 0).next().unwrap_or(&[])) as u32
}

pub fn tp_campaign_built_in(text: EeScreensShimText) -> u32 {
    cem_built_in(text)
}

/// `GERasterizer::GetRasterizerCount()`.
pub fn rasterizer_count() -> u32 {
    ee_render::ge::rastobj::ee_ge_rast_list(2, core::ptr::null_mut(), 0) as usize as u32
}

pub fn gv_rasterizer_count() -> u32 {
    rasterizer_count()
}

/// `gSoundManager->SetLatency(milliseconds)`.
pub fn sound_set_latency(milliseconds: u32) {
    let manager = get!(gSoundManager) as usize;
    ee_audio::sound::managerobj::ee_sound_manager_set_latency(manager, milliseconds);
}

/// `gSoundManager->RegisterOneShotSound(sample, id)`.
pub fn sound_register_one_shot(sample: u32, id: u32) {
    let manager = get!(gSoundManager) as usize;
    ee_audio::sound::managerobj::ee_sound_manager_register_one_shot(manager, sample, id);
}

// ---- the settings' and the world table's values, the world's game options and lists

/// `gGamePreferences.GetSettings().mLastOpenPostGameStatsPage`.
pub fn gv_pgs_page() -> i32 {
    records::settings().mLastOpenPostGameStatsPage as i32
}

/// `gGamePreferences.GetSettings().mTakeEndGameScreenshots`.
pub fn gv_pgs_screenshots() -> bool {
    records::settings().mTakeEndGameScreenshots
}

/// `gGamePreferences.mSettings.GetGrabScrollSpeed()`.
pub fn gv_grab_scroll_speed() -> f32 {
    records::settings().mGrabScrollSpeed
}

/// `EEShimOut(out, gGamePreferences.GetSettings().mRasterizerName)` (a UString).
pub fn gt_rasterizer_name(out: EeScreensShimOut) {
    let s = str_direct::ustring_at((gobj::prefs() + gobj::PREFS_SETTINGS + gobj::SET_RASTERIZER_NAME) as *const c_void);
    str_direct::out_ustring(out, s);
}

/// `EEShimOut(out, UWideString(gGamePreferences.GetSettings().mAudioDevice))`.
pub fn gt_audio_device(out: EeScreensShimOut) {
    str_direct::out_wide_of_text(out, records::settings().mAudioDevice.as_ptr());
}

/// `gWorldTable`'s value of `id` (`GetFloatValue`, `GetFloatValue2`).
fn world_entry(id: ee_data::world_constants::EEWorldConstant) -> ee_data::tables::EeDataWorldEntry {
    ee_data::tables::ee_data_world_entry(id as u32)
}

/// `gWorldTable.GetFloatValue(kWorldGameSpeedStep)`.
pub fn gv_speed_step() -> f32 {
    world_entry(ee_data::world_constants::EEWorldConstant::kWorldGameSpeedStep).mFloatValue
}

/// `gWorldTable.GetFloatValue(kWorldGameSpeedRange)`.
pub fn gv_speed_low() -> f32 {
    world_entry(ee_data::world_constants::EEWorldConstant::kWorldGameSpeedRange).mFloatValue
}

/// The in-game speed's highest: the rules' last speed (the lobby's list's last entry), else the world table's
/// `GetFloatValue2(kWorldGameSpeedRange)`. The rules extend past the retail 2.5 once a faster speed is added.
pub fn gv_speed_high() -> f32 {
    let speeds = &ee_data::ffi::game_rules().game_options.speeds;
    speeds.last().map_or_else(
        || world_entry(ee_data::world_constants::EEWorldConstant::kWorldGameSpeedRange).mFloatValue2,
        |s| s.factor.as_float(),
    )
}

/// `gWorld.mGameOptions`' plain members.
fn world_options<'a>() -> &'a mut crate::app::game_options::EeAppOptionsFields {
    // SAFETY: the world's game options live for the process; their plain members head them
    unsafe {
        &mut *(records::world_options_ptr(records::g_world()) as *mut crate::app::game_options::EeAppOptionsFields)
    }
}

/// `gWorld.mGameOptions.GetLockSpeed()`.
pub fn gv_lock_speed() -> bool {
    world_options().mLockSpeed
}

/// `gWorld.GetGameOptions().GetIsScenarioGame()`.
pub fn gv_scenario_game() -> bool {
    world_options().mIsScenarioGame
}

/// `gWorld.mGameOptions.mCampaignName.GetLength() > 0 && gWorld.mGameOptions.mCampaignChecksum > 0`.
pub fn uh_is_campaign() -> bool {
    let name = str_direct::wide_at(
        (records::world_options_ptr(records::g_world()) + gobj::OPT_CAMPAIGN_NAME) as *const c_void,
    );
    // SAFETY: the options' live name
    unsafe { ee_base::ustring::ee_uwstring_length(name) > 0 && world_options().mCampaignChecksum > 0 }
}

/// `gWorld.mScenarioManager != NULL`.
pub fn uh_has_scenario() -> bool {
    !records::g_fields().mScenarioManager.is_null()
}

/// `(EEUnit*)gWorld.mUnits.mFirst`.
pub fn sc_units_first() -> usize {
    // SAFETY: the world's live unit list head
    unsafe { *((records::g_world() + core::mem::offset_of!(gobj::WorldM, mUnits)) as *const usize) }
}

// ---- the mixer's conductor, the rasterizers, the output devices

/// `&gConductor->GetConductor()`.
pub fn gv_conductor() -> usize {
    let mixer = get!(gConductor) as usize;
    ee_audio::sound::mixerobj::ee_sound_mixer_conductor(mixer)
}

/// `GERasterizer::GetRasterizer(index) == gRasterizer`.
pub fn gv_rasterizer_is_current(index: u32) -> bool {
    ee_render::ge::rastobj::ee_ge_rast_list(3, core::ptr::null_mut(), index as usize) == get!(gRasterizer)
}

/// `EEScratch<char[16][128]>(kScratchOutputNames)`.
fn output_names() -> *mut [core::ffi::c_char; 128] {
    plain::<[[core::ffi::c_char; 128]; 16]>(S::kScratchOutputNames) as *mut [core::ffi::c_char; 128]
}

/// `SPIMGetOutputDevices(names, 16)`.
pub fn tt_output_devices() -> u32 {
    let devices = ee_audio::mixer::ffi::SPIMGetOutputDevices();
    let out = output_names();
    let mut n = 0u32;
    for name in devices.into_iter().take(16) {
        let bytes = name.as_bytes();
        let len = bytes.len().min(127);
        // SAFETY: the slot holds 16 names of 128 bytes
        unsafe {
            let slot = &mut *out.add(n as usize);
            core::ptr::copy_nonoverlapping(bytes.as_ptr().cast::<core::ffi::c_char>(), slot.as_mut_ptr(), len);
            slot[len] = 0;
        }
        n += 1;
    }
    n
}

/// `EEShimOutC(out, names[index])`.
pub fn tt_output_device(index: u32, out: EeScreensShimOut) {
    // SAFETY: the slot's name `index` (NUL-terminated)
    out_c_string(out, unsafe { (*output_names().add(index as usize)).as_ptr() });
}

/// `EEShimOutC(out, text)`: up to its NUL.
fn out_c_string(out: EeScreensShimOut, text: *const core::ffi::c_char) {
    // SAFETY: a NUL-terminated text
    let length = unsafe { core::ffi::CStr::from_ptr(text) }.to_bytes().len();
    str_direct::out_bytes(out, text, length);
}

/// `EEShimOutC(out, EEScratch<char[32]>(kScratchServerHost))`.
pub fn tt_server_host(out: EeScreensShimOut) {
    out_c_string(out, plain::<[core::ffi::c_char; 32]>(S::kScratchServerHost) as *const core::ffi::c_char);
}

/// `EEShimOutC(out, EEScratch<char[20]>(kScratchServerPort))`.
pub fn tt_server_port(out: EeScreensShimOut) {
    out_c_string(out, plain::<[core::ffi::c_char; 20]>(S::kScratchServerPort) as *const core::ffi::c_char);
}

/// `EEScratch<float[4]>(kScratchPgsRectangle)[index & 3] = value`.
pub fn sc_pgs_set_r(index: u32, value: f32) {
    // SAFETY: the plain slot of four floats
    unsafe { (*plain::<[f32; 4]>(S::kScratchPgsRectangle))[(index & 3) as usize] = value }
}

/// `ee_gamecpp_first_selected_unit(&EEScratch<EEComplexUnit*>(kScratchDsuUnit))`.
pub fn sc_dsu_first_selected() -> bool {
    crate::gamecpp::utilities::ee_gamecpp_first_selected_unit(plain::<*mut c_void>(S::kScratchDsuUnit))
}

// ---- the settings' and the globals' strings set from a text

/// `ustring = UString(text)` (the temporary made, assigned, freed).
fn assign_ustring_from_shim(s: *mut ee_base::ustring::EeUString, text: EeScreensShimText) {
    let text = str_direct::shim_c_text(text);
    // SAFETY: a live record; the temporary is this call's own
    unsafe {
        let temp = ee_base::ustring::ee_ustring_new_text(text.as_ptr().cast::<core::ffi::c_char>());
        ee_base::ustring::ee_ustring_assign(s, temp);
        ee_base::ustring::ee_ustring_delete(temp);
    }
}

/// A settings member's UString record.
fn settings_ustring(offset: usize) -> *mut ee_base::ustring::EeUString {
    str_direct::ustring_at((gobj::prefs() + gobj::PREFS_SETTINGS + offset) as *const c_void)
}

/// `gPlayerName = EEShimText(text)`.
pub fn tp_player(text: EeScreensShimText) {
    str_direct::assign_shim_text(str_direct::wide_at(gobj::gPlayerName.0 as *const c_void), text);
}

/// `gGamePreferences.GetSettings().mRasterizerName = std::string(text).c_str()`.
pub fn tp_rasterizer_setting(text: EeScreensShimText) {
    let text = str_direct::shim_c_text(text);
    // SAFETY: the settings' live string; a C string
    unsafe {
        ee_base::ustring::ee_ustring_assign_text(
            settings_ustring(gobj::SET_RASTERIZER_NAME),
            text.as_ptr().cast::<core::ffi::c_char>(),
        )
    }
}

/// `snprintf(settings.mAudioDevice, sizeof, "%s", text)`: the text cut to 127 bytes and terminated.
pub fn tp_audio_device(text: EeScreensShimText) {
    let text = str_direct::shim_c_text(text);
    let bytes = &text[..text.len().saturating_sub(1)];
    let device = &mut records::settings().mAudioDevice;
    let n = bytes.len().min(device.len() - 1);
    for (d, b) in device.iter_mut().zip(&bytes[..n]) {
        *d = *b as core::ffi::c_char;
    }
    device[n] = 0;
}

/// `gGamePreferences.mSettings.SetLoadSavedGameName(EEShimString(text))`: `mLastGameFile = UString(text)`.
pub fn tp_load_saved_name(text: EeScreensShimText) {
    assign_ustring_from_shim(settings_ustring(gobj::SET_LAST_GAME_FILE), text);
}

/// `SetLoadScenarioName(EEShimString(text))`: `mLastScenarioFile = UString(text)`.
pub fn tp_load_scenario_name(text: EeScreensShimText) {
    assign_ustring_from_shim(settings_ustring(gobj::SET_LAST_SCENARIO_FILE), text);
}

/// `ee_screens_save_send(EEScratch<UIForm*>(kScratchSaveObject))`.
pub fn rc_save_send() {
    // SAFETY: the pending save's message
    unsafe {
        crate::screens::question_answers_ffi::ee_screens_save_send(ptr_slot(S::kScratchSaveObject) as *mut c_void)
    }
}

/// `ee_screens_save_post(EEScratch<UIForm*>(kScratchSaveObject))`.
pub fn rc_save_post() {
    // SAFETY: the pending save's action
    unsafe {
        crate::screens::question_answers_ffi::ee_screens_save_post(ptr_slot(S::kScratchSaveObject) as *mut c_void)
    }
}

// ---- the selection

/// `ee_units_selection(gWorld.GetCurrentPlayer(), 0, NULL, 0, NULL, 0, true, false)` (UpdateSelection).
pub fn sc_hk_update_selection() {
    ee_sim::units::group_host::ee_units_selection(
        current_player() as *mut c_void,
        0,
        core::ptr::null_mut(),
        0,
        &[],
        true,
        false,
    );
}

/// `EEShimOut(out, UWideString(GOPT(options)->mMapType))` (the copy's text is the string's).
pub fn gt_map_type(options: usize, out: EeScreensShimOut) {
    str_direct::out_wide(out, str_direct::wide_at((options + gobj::OPT_MAP_TYPE) as *const c_void));
}

/// `bg->UIBackground::Open()` (the framed background's base `Open`: its record is at its address).
pub fn gb_base_open(bg: usize) {
    // SAFETY: the live background's record (UIBackground's first base; the family has no vtable)
    unsafe {
        ee_ui::bgobj::ee_ui_bg_call(
            bg as *mut ee_ui::bgobj::EeUiBackgroundFields,
            ee_ui::bgobj::EeUiBgCall::Open,
            0,
            0,
            core::ptr::null_mut(),
        );
    }
}

// ---- the display devices (LLE/UI round 11: the list is Rust's, gamecpp utilities.rs `display_list`; the C++
// vector `gDisplayRasterizers` and its shims are gone)

use crate::gamecpp::utilities::{display_list, DisplayMode};

/// `EEShimOut(out, text)` of bytes.
fn shim_out(o: EeScreensShimOut, text: &[u8]) {
    str_direct::out_bytes(o, text.as_ptr().cast::<core::ffi::c_char>(), text.len());
}

/// The display list's rasterizer count (`gDisplayRasterizers.size()`).
fn rasterizers() -> usize {
    display_list(|d| d.len())
}

/// Screen `s` of rasterizer `r`'s screen count (0 past the end).
fn screens_of(r: usize) -> usize {
    display_list(|d| d.get(r).map_or(0, |z| z.screens.len()))
}

/// A listed mode's value (0 past the end).
fn mode_of(r: usize, s: usize, m: usize, f: impl FnOnce(&DisplayMode) -> u64) -> u64 {
    display_list(|d| d.get(r).and_then(|z| z.screens.get(s)).and_then(|c| c.modes.get(m)).map_or(0, f))
}

/// `gDisplayRasterizers.size()`.
pub fn display_rasterizer_count() -> u32 {
    rasterizers() as u32
}

/// `gDisplayRasterizers[index].mName`.
pub fn display_rasterizer_name(index: u32, o: EeScreensShimOut) {
    let name = display_list(|d| d.get(index as usize).map(|z| z.name.clone()).unwrap_or_default());
    shim_out(o, &name);
}

/// `gDisplayRasterizers[rasterizer].mScreens.size()`.
pub fn display_screen_count(rasterizer: u32) -> u32 {
    screens_of(rasterizer as usize) as u32
}

/// `gDisplayRasterizers[rasterizer].mScreens[screen].mName`.
pub fn display_screen_name(rasterizer: u32, screen: u32, o: EeScreensShimOut) {
    let name = display_list(|d| {
        d.get(rasterizer as usize)
            .and_then(|z| z.screens.get(screen as usize))
            .map(|c| c.name.clone())
            .unwrap_or_default()
    });
    shim_out(o, &name);
}

/// `GERasterizer::GetRasterizer(index)->GetName()`.
pub fn rasterizer_name(index: u32, o: EeScreensShimOut) {
    let r = ee_render::ge::rastobj::ee_ge_rast_list(3, core::ptr::null_mut(), index as usize);
    shim_out(o, &crate::gamecpp::rast::rast_of(r, 0).name());
}

pub fn gv_display_rasterizers() -> u32 {
    display_rasterizer_count()
}

pub fn rc_display_rasterizers() -> u32 {
    display_rasterizer_count()
}

pub fn rc_display_screens(rasterizer: u32) -> u32 {
    display_screen_count(rasterizer)
}

pub fn disp_rasterizer_count() -> usize {
    rasterizers()
}

/// `gDisplayRasterizers[r].mIndex`.
pub fn disp_rasterizer_index(r: usize) -> u64 {
    display_list(|d| d.get(r).map_or(0, |z| z.index as u64))
}

pub fn disp_screen_count(r: usize) -> usize {
    screens_of(r)
}

/// `gDisplayRasterizers[r].mScreens[s].mIndex`.
pub fn disp_screen_index(r: usize, s: usize) -> u64 {
    display_list(|d| d.get(r).and_then(|z| z.screens.get(s)).map_or(0, |c| c.index as u64))
}

/// `gDisplayRasterizers[r].mScreens[s].mModes.size()`.
pub fn disp_mode_count(r: usize, s: usize) -> usize {
    display_list(|d| d.get(r).and_then(|z| z.screens.get(s)).map_or(0, |c| c.modes.len()))
}

pub fn disp_mode_width(r: usize, s: usize, m: usize) -> u64 {
    mode_of(r, s, m, |x| x.mode.width as u64)
}

pub fn disp_mode_height(r: usize, s: usize, m: usize) -> u64 {
    mode_of(r, s, m, |x| x.mode.height as u64)
}

pub fn disp_mode_refresh(r: usize, s: usize, m: usize) -> u64 {
    mode_of(r, s, m, |x| x.mode.refresh_rate as u64)
}

pub fn disp_mode_bits(r: usize, s: usize, m: usize) -> u64 {
    mode_of(r, s, m, |x| x.mode.bit_count as u64)
}

/// `gRasterizer->GetScreen(screen)->GetCurrentMode()`.
fn current_mode(screen: u32) -> crate::gamecpp::utilities::EeGamecppVideoMode {
    let dx7 = crate::gamecpp::rast::screen_dx7(crate::gamecpp::rast::rast_on(screen as u32).screen_object());
    if dx7.is_null() {
        return Default::default();
    }
    // SAFETY: the live screen's current mode (a GEVideoMode)
    unsafe {
        *(ee_render::dx7::scrobj::ee_dx7sc_current_mode(dx7) as *const crate::gamecpp::utilities::EeGamecppVideoMode)
    }
}

pub fn disp_current_width(screen: u32) -> u64 {
    current_mode(screen).width as u64
}

pub fn disp_current_height(screen: u32) -> u64 {
    current_mode(screen).height as u64
}

pub fn disp_current_refresh(screen: u32) -> u64 {
    current_mode(screen).refresh_rate as u64
}

pub fn disp_current_bits(screen: u32) -> u64 {
    current_mode(screen).bit_count as u64
}

// ---- the hot keys' scratch (LLE/UI round 11: the target point a plain slot, the snapshot's units a Rust list)

/// `EEScratch<GE3DPoint>(kScratchHotKeyTarget)` (the map's location under the view's centre; its zeros are
/// `GE3DPoint()`).
fn hk_target() -> *mut [f32; 3] {
    plain::<[f32; 3]>(S::kScratchHotKeyTarget)
}

/// `= GE3DPoint()`.
pub fn hk_target_reset() {
    // SAFETY: the plain slot
    unsafe { *hk_target() = [0.0; 3] };
}

pub fn hk_target_x() -> f32 {
    // SAFETY: the plain slot
    unsafe { (*hk_target())[0] }
}

pub fn hk_target_y() -> f32 {
    // SAFETY: the plain slot
    unsafe { (*hk_target())[1] }
}

/// The last snapshot's complex units (the original's `std::vector<EEComplexUnit*>` scratch).
static HK_UNITS: std::sync::Mutex<Vec<Option<ee_sim::ids::UnitId>>> = std::sync::Mutex::new(Vec::new());

fn hk_units<R>(f: impl FnOnce(&mut Vec<Option<ee_sim::ids::UnitId>>) -> R) -> R {
    f(&mut HK_UNITS.lock().unwrap_or_else(|e| e.into_inner()))
}

pub fn hk_units_clear() {
    hk_units(|u| u.clear());
}

pub fn hk_units_push(unit: u64) {
    let id = crate::gamecpp::records::arena_unit_id(unit);
    hk_units(|u| u.push(id));
}

/// Unit `index`'s `mPhysicalModel.GetLocation()` (zeros past the end).
fn hot_key_unit(index: u32) -> [f32; 3] {
    let Some(id) = hk_units(|u| u.get(index as usize).copied().flatten()) else {
        return [0.0; 3];
    };
    crate::gamecpp::records::with_units(|units| {
        units.get(id).map_or([0.0; 3], |u| {
            let m = u.physical_model.location.m;
            [m[0][3], m[1][3], m[2][3]]
        })
    })
}

pub fn hot_key_unit_x(index: u32) -> f32 {
    hot_key_unit(index)[0]
}

pub fn hot_key_unit_y(index: u32) -> f32 {
    hot_key_unit(index)[1]
}

pub fn hot_key_unit_z(index: u32) -> f32 {
    hot_key_unit(index)[2]
}

// ---- the WON game room's info (LLE/UI round 11: the scratch `EEWonNetGameInfo` laid out here)

/// `EEWonNetGameInfo` (ee/EEWonNet.h): its record base, then its three texts (`UWideString` handles).
#[repr(C)]
struct WonInfo {
    fields: ee_won_lobby::records::EeWonNetInfoFields,
    texts: [*mut ee_base::ustring::EeUWideString; 3],
}

/// `EEWonNetGameInfo()`: zero numbers, three empty texts.
unsafe fn make_won_info(at: *mut c_void) {
    let texts =
        [ee_base::ustring::ee_uwstring_new(), ee_base::ustring::ee_uwstring_new(), ee_base::ustring::ee_uwstring_new()];
    // SAFETY: the slot's fresh memory, sized and aligned for the info
    unsafe { (at as *mut WonInfo).write(WonInfo { fields: Default::default(), texts }) };
}

/// `EEScratch<EEWonNetGameInfo>(kScratchWonInfo)`.
fn won_info() -> *mut WonInfo {
    let (size, align) = (core::mem::size_of::<WonInfo>(), core::mem::align_of::<WonInfo>());
    // SAFETY: the slot's one maker, size and alignment
    unsafe { ee_screens_scratch(S::kScratchWonInfo, size, align, Some(make_won_info)) as *mut WonInfo }
}

/// `= EEWonNetGameInfo()`: the numbers zeroed, the texts emptied.
pub fn won_info_reset() {
    let i = won_info();
    // SAFETY: the slot's live info
    unsafe {
        (*i).fields = Default::default();
        for t in (*i).texts {
            str_direct::clear(t);
        }
    }
}

pub fn won_info_load() {
    // SAFETY: the WON object; the slot's live info
    unsafe { ee_won_wonnet_call(won(), EeWonNetCall::GetGameInfo, won_info() as isize, 0, 0) };
}

pub fn won_info_store() {
    // SAFETY: as won_info_load
    unsafe { ee_won_wonnet_call(won(), EeWonNetCall::SetGameInfo, won_info() as isize, 0, 0) };
}

pub fn won_info_flags() -> u32 {
    // SAFETY: the slot's live info
    unsafe { (*won_info()).fields.mFlags }
}

pub fn won_info_set_flags(flags: u32) {
    // SAFETY: the slot's live info
    unsafe { (*won_info()).fields.mFlags = flags };
}

pub fn won_info_set_players(players: u8) {
    // SAFETY: the slot's live info
    unsafe { (*won_info()).fields.mPlayers = players as u32 };
}

pub fn won_info_set_humans(humans: u8) {
    // SAFETY: the slot's live info
    unsafe { (*won_info()).fields.mHumans = humans as u32 };
}

pub fn won_info_players() -> u8 {
    // SAFETY: the slot's live info
    unsafe { (*won_info()).fields.mPlayers as u8 }
}

pub fn won_info_humans() -> u8 {
    // SAFETY: the slot's live info
    unsafe { (*won_info()).fields.mHumans as u8 }
}

// ---- the campaign form manager (LLE/UI round 11: its members read and written here, in place)

/// `EECampaign` (ee/EECampaignFormManager.h): the scenario list (a `std::vector<UWideString>`, three pointers),
/// then its eight texts (`UWideString` handles).
#[repr(C)]
struct CampaignCxx {
    scenarios: [*mut c_void; 3],
    author_email: *mut EeUWideString,
    author_name: *mut EeUWideString,
    background_image: *mut EeUWideString,
    description: *mut EeUWideString,
    campaign_name: *mut EeUWideString,
    directory: *mut EeUWideString,
    password: *mut EeUWideString,
    required_civ: *mut EeUWideString,
}

/// `EECampaignFormManager` (Rust-made: form_managers.rs).
use crate::screens::form_managers::EeScreensCampaignForm as CampaignManagerCxx;

use ee_base::ustring::{ee_uwstring_assign, EeUWideString};

/// `EECampaignFormManager::Get()`.
fn with_cfm<R>(f: impl FnOnce(&mut CampaignManagerCxx) -> R) -> R {
    // SAFETY: the live manager (made and attached on first use; the form owns it)
    f(unsafe { &mut *(crate::campaign::ee_campaign_form_manager() as *mut CampaignManagerCxx) })
}

/// The manager's campaign (`->mCampaign`).
fn campaign_of(m: &CampaignManagerCxx) -> &CampaignCxx {
    // SAFETY: the manager's live campaign (made with it)
    unsafe { &*(m.mCampaign as *const CampaignCxx) }
}

/// The post-game summary's campaign manager (`EEScratch<EECampaignFormManager*>(kScratchPgsCampaign)`).
fn with_pgs_cfm<R>(f: impl FnOnce(&mut CampaignManagerCxx) -> R) -> R {
    // SAFETY: the slot holds the live manager (tp_pgs_campaign_get set it)
    f(unsafe { &mut *(*plain::<usize>(S::kScratchPgsCampaign) as *mut CampaignManagerCxx) })
}

/// `*to = *from` (two live `UWideString`s).
fn wide_copy(to: *mut EeUWideString, from: *const EeUWideString) {
    // SAFETY: two live records
    unsafe { ee_uwstring_assign(to, from) };
}

/// The lobby options' `UWideString` member at `offset`.
fn lobby_wide(offset: usize) -> *mut EeUWideString {
    str_direct::wide_at((records::lobby_options_ptr() + offset) as *const c_void)
}

pub fn options_campaign_difficulty() {
    records::lobby_options().mDifficulty = with_cfm(|m| m.mDifficultyLevel as u32);
}

pub fn options_campaign_name() {
    with_cfm(|m| wide_copy(lobby_wide(gobj::OPT_CAMPAIGN_NAME), m.mCampaignName.rec));
}

pub fn options_campaign_checksum() {
    records::lobby_options().mCampaignChecksum = with_cfm(|m| m.mChecksum);
}

pub fn options_campaign_scenario() {
    with_cfm(|m| wide_copy(lobby_wide(gobj::OPT_SCENARIO_NAME), m.mScenarioName.rec));
}

pub fn options_campaign_first_map() {
    with_cfm(|m| wide_copy(lobby_wide(gobj::OPT_MAP_NAME), m.mFirstScenario.rec));
}

pub fn campaign_background_image(out: EeScreensShimOut) {
    with_cfm(|m| str_direct::out_wide(out, campaign_of(m).background_image));
}

pub fn campaign_set_difficulty(level: i32) {
    with_cfm(|m| m.mDifficultyLevel = level);
}

pub fn gv_campaign_checksum() -> u32 {
    with_cfm(|m| m.mChecksum)
}

pub fn gv_all_scenarios_open() -> bool {
    with_cfm(|m| m.mAllScenariosOpen)
}

pub fn rc_campaign_all_open(open: bool) {
    with_cfm(|m| m.mAllScenariosOpen = open);
}

pub fn gt_campaign_description(out: EeScreensShimOut) {
    with_cfm(|m| str_direct::out_wide(out, campaign_of(m).description));
}

pub fn gt_campaign_civilization(out: EeScreensShimOut) {
    with_cfm(|m| str_direct::out_wide(out, campaign_of(m).required_civ));
}

pub fn gt_campaign_name(out: EeScreensShimOut) {
    with_cfm(|m| str_direct::out_wide(out, m.mCampaignName.rec));
}

pub fn gt_campaign_form_description(out: EeScreensShimOut) {
    with_cfm(|m| str_direct::out_wide(out, m.mDescription.rec));
}

pub fn tp_cs_scenario_name(text: EeScreensShimText) {
    with_cfm(|m| str_direct::assign_shim_text(m.mScenarioName.rec, text));
}

pub fn tp_campaign_name(text: EeScreensShimText) {
    with_cfm(|m| str_direct::assign_shim_text(m.mCampaignName.rec, text));
}

pub fn tp_campaign_description(text: EeScreensShimText) {
    with_cfm(|m| str_direct::assign_shim_text(m.mDescription.rec, text));
}

pub fn tp_campaign_first(text: EeScreensShimText) {
    with_cfm(|m| str_direct::assign_shim_text(m.mFirstScenario.rec, text));
}

pub fn pgs_campaign_first_from_civ() {
    with_pgs_cfm(|m| wide_copy(m.mFirstScenario.rec, campaign_of(m).required_civ));
}

pub fn pgs_campaign_description() {
    with_pgs_cfm(|m| wide_copy(m.mDescription.rec, campaign_of(m).description));
}

pub fn pgs_campaign_set_all_open(open: bool) {
    with_pgs_cfm(|m| m.mAllScenariosOpen = open);
}

pub fn pgs_campaign_set_name(name: EeScreensShimText) {
    with_pgs_cfm(|m| str_direct::assign_shim_text(m.mCampaignName.rec, name));
}

pub fn tp_pgs_campaign_name(name: EeScreensShimText) {
    with_pgs_cfm(|m| str_direct::assign_shim_text(m.mCampaignName.rec, name));
}

pub fn pgs_campaign_set_first(name: EeScreensShimText) {
    with_pgs_cfm(|m| str_direct::assign_shim_text(m.mFirstScenario.rec, name));
}

pub fn pgs_campaign_set_description(text: EeScreensShimText) {
    with_pgs_cfm(|m| str_direct::assign_shim_text(m.mDescription.rec, text));
}

// ---- the read views' players, colours and default settings (LLE/UI round 11: the records read in place)

/// The player of a view's argument (`EEScreensViewPlayer`: an index, or the current player); 0 for none.
pub fn gt_player(index: u32) -> usize {
    if index == crate::screens::game_view::EE_SCREENS_VIEW_CURRENT {
        current_player()
    } else if index < 17 {
        // the world's players, not the game state's list: a loaded scenario's state entries can be absent while the
        // world's players (whose names, civilizations and colours the view wants) are installed
        records::world_player(records::g_world(), index as usize)
    } else {
        0
    }
}

/// `EEShimOut(out, UWideString(player->GetName()))`.
pub fn gt_player_name_of(player: usize, out: EeScreensShimOut) {
    // SAFETY: a live player's names record
    let mut name = unsafe { (*ee_sim::units::player_objects::names_of(player as u64)).mName.to_obj() };
    str_direct::out_wide(out, name.rec);
    // SAFETY: the copy made here, not used after
    unsafe { name.free() };
}

/// `EEShimOut(out, UWideString(player->mCivilization.mName))`.
pub fn gt_player_civilization(player: usize, out: EeScreensShimOut) {
    // SAFETY: a live player's civilization record
    let mut name = unsafe { (*ee_sim::units::player_objects::civilization_of(player as u64)).mName.to_obj() };
    str_direct::out_wide(out, name.rec);
    // SAFETY: the copy made here, not used after
    unsafe { name.free() };
}

/// `gWorld.GetPlayer(index)->IsHuman()`.
pub fn player_is_human(index: u32) -> bool {
    let p = crate::gamecpp::records::world_player(crate::gamecpp::records::g_world(), index as usize) as u64;
    p != 0 && ee_sim::units::player_kind::kind_of(p) == ee_sim::units::player_kind::EeUnitsPlayerKindTag::Human
}

/// `EEGetPlayerColor(player)`'s channel `k`.
fn player_colour_channel(player: u32, k: usize) -> f32 {
    let mut rgb = [1.0f32; 3];
    ee_data::tables::ee_data_player_color(player as u32 as usize, 0, &mut rgb);
    rgb[k]
}

pub fn gv_red(player: u32) -> f32 {
    player_colour_channel(player, 0)
}

pub fn gv_green(player: u32) -> f32 {
    player_colour_channel(player, 1)
}

pub fn gv_blue(player: u32) -> f32 {
    player_colour_channel(player, 2)
}

/// `EEGamePreferences::sDefaultSettings`.
fn default_settings() -> *mut crate::app::settings::EeAppSettingsFields {
    crate::gamecpp::records::default_settings()
}

/// `EEShimOut(out, EEGamePreferences::sDefaultSettings.mRasterizerName)` (a UString).
pub fn gt_default_rasterizer_name(out: EeScreensShimOut) {
    let s = str_direct::ustring_at((default_settings() as usize + gobj::SET_RASTERIZER_NAME) as *const c_void);
    str_direct::out_ustring(out, s);
}

/// `EEShimOut(out, UWideString(EEGamePreferences::sDefaultSettings.mAudioDevice))`.
pub fn gt_default_audio_device(out: EeScreensShimOut) {
    // SAFETY: the defaults' live record
    str_direct::out_wide_of_text(out, unsafe { (*default_settings()).mAudioDevice.as_ptr() });
}

// ---- the chat log's saved game reads and writes (LLE/UI round 11: on the C++ file by its kind, ee_base cppfile.rs)

/// `file.Read(*value)` (an `unsigned long`).
pub fn cl_read_ulong(file: usize, value: crate::screens::game_cpp::EeScreensShimULongOut) -> i32 {
    // SAFETY: the saved game's live file; the out number of the call
    unsafe { ee_base::fs::cppfile::ee_fs_read_ulong(file as *mut c_void, value.0) as i32 }
}

/// `EEScratch<UWideString>(kScratchChatLogString).Load(file)`.
pub fn cl_read_string(file: usize) -> i32 {
    // SAFETY: the slot's live string; the live file
    unsafe {
        ee_base::ustring::ee_uwstring_load_file(str_direct::scratch(S::kScratchChatLogString), file as *mut c_void)
            as i32
    }
}

/// `EEScratch<GEColor>(kScratchChatLogColour).Load(file)`.
pub fn cl_read_colour(file: usize) -> i32 {
    // SAFETY: the slot's three floats
    ee_render::geval::values::ee_ge_color_load(unsafe { &mut *colour() }, file as *mut c_void)
}

/// `file.Write(value)` (an `unsigned long`, written as its 32 bits).
pub fn cl_write_ulong(file: usize, value: u32) -> i32 {
    // SAFETY: the live file; four bytes
    unsafe {
        ee_base::fs::cppfile::file_write(
            file as *mut c_void,
            core::ptr::from_ref(&value) as *const u8,
            4,
            core::ptr::null_mut(),
        )
    }
}

/// `EEShimText(text).Save(file)`.
pub fn cl_write_string(file: usize, text: EeScreensShimText) -> i32 {
    let t = str_direct::shim_c_text(text);
    // SAFETY: a NUL-terminated text; the temporary is this call's own; the live file
    unsafe {
        let w = ee_base::ustring::ee_uwstring_new_text(t.as_ptr().cast::<core::ffi::c_char>());
        let r = ee_base::ustring::ee_uwstring_save_file(w, file as *mut c_void);
        ee_base::ustring::ee_uwstring_delete(w);
        r as i32
    }
}

/// `EEScratch<GEColor>(kScratchChatLogColour).Save(file)`.
pub fn cl_write_colour(file: usize) -> i32 {
    // SAFETY: the slot's three floats
    ee_render::geval::values::ee_ge_color_save(unsafe { &*colour() }, file as *mut c_void)
}

// ---- the screens' game messages (LLE/UI round 11: `new EEMRecord(kind, {values})` made in Rust, gamecpp
// mrecord.rs, and handed to the communications' input directly)

use crate::gamecpp::mrecord::{new_record, EeGamecppMrValue as V};
use ee_sim::message_ids::EEMessageID as M;

/// `gCommunications->ProcessLocalUserInput(message, kSlotNone)`: the input's result.
pub fn send_local(message: *mut c_void) -> i64 {
    i64::from(net::global().local_input(message, SLOT_NONE))
}

/// `ProcessLocalUserInput(new EEMRecord(kind, {values}), kSlotNone)`.
fn send_record(kind: M, values: &[V]) {
    send_local(new_record(kind as u8, values) as *mut c_void);
}

/// `ProcessGuaranteedLocalUserInput(new EEMRecord(kind, {values}), kSlotNone)`.
fn send_guaranteed(kind: M, values: &[V]) {
    guaranteed_local(new_record(kind as u8, values) as *mut c_void);
}

/// `values` with the text `text` (a `UWideString` temporary alive for the record's making) at the end.
fn with_text<R>(bytes: &[u8], f: impl FnOnce(V) -> R) -> R {
    let mut w = crate::screens::hud_direct::CppWide::from_bytes(bytes);
    let r = f(V::string(core::ptr::from_ref(&w) as crate::gamecpp::P));
    // SAFETY: made here; the record copied it
    unsafe { w.free() };
    r
}

/// `TMGetTime()`.
fn now() -> V {
    V::integer(i64::from(ee_base::time::ee_time_get()))
}

/// `gPhysics->mGameTime`.
fn game_time_value() -> V {
    V::integer(records::g_physics_saved().mGameTime as i64)
}

/// A `(long)` of a 64-bit argument (32 bits on Windows).
fn long(v: i64) -> V {
    V::integer(v as i32 as i64)
}

pub fn send_scenario_start_loading() {
    send_record(M::kMessageStartLoading, &[V::integer(1), now()]);
}

pub fn send_cheat(code: i64, parameter: i64) {
    send_record(M::kMessageCheatCode, &[long(code), long(parameter)]);
}

pub fn send_enter_shift() {
    send_record(M::kMessageEnterShiftMode, &[game_time_value()]);
}

pub fn send_exit_shift() {
    send_record(M::kMessageExitShiftMode, &[game_time_value()]);
}

pub fn send_change_formation(kind: i32) {
    send_record(M::kMessageChangeFormation, &[long(i64::from(kind)), V::integer(1)]);
}

/// The save message `{0, post, cts processed, TMGetTime(), 0, 0, name}`.
fn save_record(post: i64, name: EeScreensShimText) -> *mut c_void {
    let cts = net::global().get(EeNetCommsField::CtsProcessed) as i64;
    with_text(&str_direct::shim_c_text(name), |t| {
        let values = [V::integer(0), V::integer(post), V::integer(cts), now(), V::integer(0), V::integer(0), t];
        new_record(M::kMessageLoadOrSaveGame as u8, &values) as *mut c_void
    })
}

/// `EEServerCast(gCommunications)->SendToAllAndWait(message, 15000, 12)`.
pub fn save_send_wait(message: *mut c_void) {
    ee_net::net::ffi_server::ee_net_sv_send_to_all_and_wait(net::global().server, message as usize, 15000, 12);
}

pub fn send_save_to_all(name: EeScreensShimText) {
    save_send_wait(save_record(1, name));
}

/// The pending save object (`EEScratch<UIForm*>(kScratchSaveObject)`) = the save message.
pub fn tp_save_message(text: EeScreensShimText) {
    let m = save_record(0, text);
    // SAFETY: the plain pointer slot
    unsafe { *plain::<usize>(S::kScratchSaveObject) = m as usize };
}

pub fn sc_send_player_information(a: u32, b: u32, value: i32) {
    let values = [long(i64::from(value)), long(i64::from(a)), V::float(0.0), long(i64::from(b))];
    send_guaranteed(M::kMessagePlayerInformation, &values);
}

pub fn sc_send_game_option(option: i32, value: i32) {
    with_text(b"", |t| send_guaranteed(M::kMessageGameOptions, &[long(i64::from(option)), long(i64::from(value)), t]));
}

pub fn sc_send_start_loading(flag: u8, time: i32) {
    send_guaranteed(M::kMessageStartLoading, &[V::integer(i64::from(flag)), V::integer(i64::from(time))]);
}

pub fn tp_ch_chat(text: EeScreensShimText) {
    with_text(&str_direct::shim_c_text(text), |t| send_record(M::kMessageInGameChat, &[t]));
}

pub fn tp_le_send_map_type(value: u32, text: EeScreensShimText) {
    let v = long(i64::from(value));
    with_text(&str_direct::shim_c_text(text), |t| send_guaranteed(M::kMessageGameOptions, &[V::integer(2), v, t]));
}

pub fn tp_le_chat(text: EeScreensShimText) {
    with_text(&str_direct::shim_c_text(text), |t| send_guaranteed(M::kMessageChat, &[V::integer(0), t]));
}

/// `(UIManager*)gUIManager`.
pub fn tp_ui_manager() -> usize {
    ee_ui::direct::manager_of(core::ptr::null_mut()) as usize
}

/// The post-game summary's campaign name `EqualsIgnoreCase(name)` (`PlatMbsICmp`).
fn pgs_campaign_is(name: *mut c_void) -> bool {
    // SAFETY: the manager's live name and the global's live record
    unsafe {
        let a = ee_base::ustring::ee_uwstring_text(with_pgs_cfm(|m| m.mCampaignName.rec));
        let b = ee_base::ustring::ee_uwstring_text(str_direct::g_wide(name));
        ee_base::plat_core::string::PlatMbsICmp(a as *const u8, b as *const u8) == 0
    }
}

/// `->mCampaignName.EqualsIgnoreCase(gCampaignEEDemo)`.
pub fn pgs_campaign_is_demo() -> bool {
    pgs_campaign_is(gobj::gCampaignEEDemo.as_mut_ptr().cast())
}

/// `->mCampaignName.EqualsIgnoreCase(gCampaignEELearning)`.
pub fn pgs_campaign_is_learning() -> bool {
    pgs_campaign_is(gobj::gCampaignEELearning.as_mut_ptr().cast())
}

// ---- the session's server and client members and requests (LLE/UI round 12: were EEScreens.cpp's shims)

fn comms() -> crate::gamecpp::P {
    get!(gCommunications) as crate::gamecpp::P
}

/// `static_cast<EEServer*>(gCommunications)->mNumLoadResponses = value`.
pub fn server_set_load_responses(value: bool) {
    crate::gamecpp::session_objs::with_server_tail(comms(), |t| t.mNumLoadResponses = value as u8);
}

/// `static_cast<EEServer*>(gCommunications)->mLoadState = value`.
pub fn server_set_load_state(value: bool) {
    crate::gamecpp::session_objs::with_server_tail(comms(), |t| t.mLoadState = value as u8);
}

/// `static_cast<EEServer*>(gCommunications)->mIsMigrating`.
pub fn gv_server_migrating() -> bool {
    crate::gamecpp::session_objs::with_server_tail(comms(), |t| t.mIsMigrating)
}

/// `static_cast<EEClient*>(gCommunications)->mIsMigrating`.
pub fn gv_client_playback() -> bool {
    crate::gamecpp::session_objs::with_client_tail(comms(), |t| t.mIsMigrating)
}

/// `gCommunications->ProcessLocalUserInput(new NEMRecord(kNetMessageClientRequestPause), kSlotNone)`.
pub fn rc_go_request_pause() {
    let message = crate::lle::nemsg::make_fixed(
        ee_net::msgid::NEMessageID::kNetMessageClientRequestPause as u8,
        core::ptr::null(),
        0,
    );
    net::global().local_input(message as *mut c_void, SLOT_NONE);
}

/// `gCommunications->ProcessGuaranteedLocalUserInput(new NEMRecord(kNetMessageClientDisconnectionNotification, {false}), kSlotNone)`.
pub fn rc_le_disconnect() {
    let values = [0u32];
    let message = crate::lle::nemsg::make_fixed(
        ee_net::msgid::NEMessageID::kNetMessageClientDisconnectionNotification as u8,
        values.as_ptr(),
        values.len(),
    );
    guaranteed_local(message as *mut c_void);
}

/// The game settings' member at `offset` (`gGamePreferences.mSettings`).
fn settings_member(offset: usize) -> *const c_void {
    (gobj::prefs() + gobj::PREFS_SETTINGS + offset) as *const c_void
}

/// `EEShimOut(out, gGamePreferences.mSettings.mLastAutoSave)`.
pub fn last_auto_save(o: EeScreensShimOut) {
    str_direct::out_wide(o, str_direct::wide_at(settings_member(gobj::SET_LAST_AUTO_SAVE)));
}

/// `EEShimOut(out, gGamePreferences.mSettings.mLastQuickSave)`.
pub fn last_quick_save(o: EeScreensShimOut) {
    str_direct::out_wide(o, str_direct::wide_at(settings_member(gobj::SET_LAST_QUICK_SAVE)));
}

/// `spec->SetDirectory(gGamePreferences.GetSettings().mInstalledFromDirectory)`.
pub fn tt_spec_installed_directory(spec: usize) {
    let d = str_direct::ustring_at(settings_member(gobj::SET_INSTALLED_DIRECTORY));
    let s = spec as *mut ee_base::fs::spec::EeFsSpec;
    // SAFETY: a live spec and the settings' live string
    unsafe { ee_base::ustring::ee_ustring_assign((*s).directory.us(), d) };
}

/// `EEScreensMedia::Prefix(EEUISCIFormManager::Get()->mMediaStrings)` (the same shim as the UI helpers').
pub fn intro_prefix_media() {
    #[cfg(not(test))]
    crate::screens::game_cpp::Cpp::uh_intro_media_prefix(&mut crate::screens::game_cpp::Ffi);
}

// ---- the random map generators, the save checks and the world's media dump (LLE/UI round 12: were EEScreens.cpp's
// shims): ee_sim rmap's and gamecpp's own exports

/// The text of the options' map type (`GOPT(options)->GetMapType()`).
fn map_type_text(options: usize) -> *const core::ffi::c_char {
    let w = str_direct::wide_at((options + gobj::OPT_MAP_TYPE) as *const c_void);
    // SAFETY: the options' live string
    let t = unsafe { ee_base::ustring::ee_uwstring_text(w) };
    if t.is_null() {
        c"".as_ptr()
    } else {
        t
    }
}

/// `EERMFindGenerator(GOPT(options)->GetMapType(), *line)`.
pub fn find_generator(options: usize, line: crate::screens::game_cpp::EeScreensShimULongOut) -> i32 {
    // SAFETY: a C string; the out number of the call
    let name = unsafe { std::ffi::CStr::from_ptr(map_type_text(options)) }.to_bytes();
    match crate::gamecpp::with_world_read_lock(|| ee_sim::rmap::object::find_generator_index(name)) {
        Some(index) => {
            // SAFETY: the out number of the call
            unsafe { *line.0 = index };
            0
        }
        None => 3,
    }
}

/// `EEShimOut(out, UWideString(EERMGetGeneratorDisplayName(GOPT(options)->GetMapType())))`.
pub fn le_map_display(options: usize, o: EeScreensShimOut) {
    let raw = map_type_text(options);
    // SAFETY: a C string
    let name = unsafe { std::ffi::CStr::from_ptr(raw) }.to_bytes();
    match crate::gamecpp::with_world_read_lock(|| ee_sim::rmap::object::generator_display_by_name(name)) {
        Some(display) => str_direct::out_wide_of_text(o, display.as_ptr()),
        None => str_direct::out_wide_of_text(o, raw),
    }
}

/// `EEShimOut(out, UWideString(EERMGetGeneratorDisplayName(index)))`.
pub fn tt_generator_display(index: u32, o: EeScreensShimOut) {
    let text = crate::gamecpp::with_world_read_lock(|| ee_sim::rmap::object::generator_text(index, true));
    str_direct::out_wide_of_text(o, text.as_ptr());
}

/// `EEShimOut(out, UWideString(EERMGetGeneratorName(index)))`.
pub fn tt_generator_name(index: u32, o: EeScreensShimOut) {
    let text = crate::gamecpp::with_world_read_lock(|| ee_sim::rmap::object::generator_text(index, false));
    str_direct::out_wide_of_text(o, text.as_ptr());
}

/// `ee_gamecpp_server_refuse(server, EEScratch<EEGameOptionsPlayer*>(kScratchLobbyBoot))`.
pub fn server_refuse_boot(server: usize) {
    let boot = lobby_boot();
    // SAFETY: the live server and the boot question's slot copy
    unsafe { crate::gamecpp::session_objs::ee_gamecpp_server_refuse(server as *mut c_void, boot as *mut c_void) };
}

/// `ee_gamecpp_ps_validate(spec, &EEScratch<UWideString>(kScratchShimMessage))`.
pub fn validate_save_game(spec: usize) -> bool {
    let message = str_direct::scratch_handle(S::kScratchShimMessage);
    crate::gamecpp::persist_save::ee_gamecpp_ps_validate(spec as *mut c_void, message as *mut c_void)
}

/// `ee_gamecpp_world_dump_media(&gWorld, spec, leaks)`.
pub fn world_dump_media(spec: usize, leaks: bool) {
    let world = crate::gamecpp::global_objects::gWorld.as_mut_ptr().cast();
    crate::gamecpp::world::ee_gamecpp_world_dump_media(world, spec as *mut c_void, leaks);
}

// ---- the names and map types taken from a file spec (LLE/UI round 12: were EEScreens.cpp's shims)

/// `*target = file.GetIndexedSubstring(0, file.GetLength() - 5)` (the file name without its extension).
fn name_from_file(target: &gobj::EeRef, file: *const ee_base::ustring::EeUString) {
    use ee_base::ustring::{ee_ustring_assign, ee_ustring_indexed_substring, ee_ustring_length, EeUStringObj};
    let t = str_direct::ustring_at(target.0 as *const c_void);
    let mut sub = EeUStringObj::blank();
    // SAFETY: two live strings; the temporary is this call's own
    unsafe {
        let n = ee_ustring_length(file);
        ee_ustring_indexed_substring(sub.us(), file, 0, n.wrapping_sub(5));
        ee_ustring_assign(t, sub.usc());
        sub.free();
    }
}

/// A spec's file name (`spec->GetFile()`).
fn spec_file(spec: usize) -> *const ee_base::ustring::EeUString {
    // SAFETY: a live spec
    unsafe { (*(spec as *const ee_base::fs::spec::EeFsSpec)).file.usc() }
}

/// `gLoadSavedGameName = spec->GetFile().GetIndexedSubstring(0, length - 5)`.
pub fn load_saved_game_name_from_spec(spec: usize) {
    name_from_file(&gobj::gLoadSavedGameName, spec_file(spec))
}

/// `gLoadScenarioName = spec->GetFile().GetIndexedSubstring(0, length - 5)`.
pub fn load_scenario_name_from_spec(spec: usize) {
    name_from_file(&gobj::gLoadScenarioName, spec_file(spec))
}

/// The same of the scenario intro's file (`EEScratch<FSFileSpec>(kScratchScenario)`).
pub fn load_scenario_name_from_intro() {
    load_scenario_name_from_spec(crate::screens::fs_direct::spec_slot(S::kScratchScenario) as usize)
}

/// `gWorld.mLobbyOptions.SetMapType((const char*)spec->GetFile())`.
pub fn lobby_options_map_type_from_spec(spec: usize) {
    let w = str_direct::wide_at((records::lobby_options_ptr() + gobj::OPT_MAP_TYPE) as *const c_void);
    // SAFETY: the options' live string and the spec's; the temporary is this call's own
    unsafe {
        let temp = ee_base::ustring::ee_uwstring_new_text(ee_base::ustring::ee_ustring_text(spec_file(spec)));
        ee_base::ustring::ee_uwstring_assign(w, temp);
        ee_base::ustring::ee_uwstring_delete(temp);
    }
}

/// The same of the scenario intro's file.
pub fn options_map_type_from_intro() {
    lobby_options_map_type_from_spec(crate::screens::fs_direct::spec_slot(S::kScratchScenario) as usize)
}

/// `ee_screens_sci_get_scenario(EEUISCIFormManager::Get(), &EEScratch<FSFileSpec>(kScratchScenario))`.
pub fn rc_si_get_scenario() -> u32 {
    let spec = crate::screens::fs_direct::spec_slot(S::kScratchScenario) as usize;
    sci::ee_screens_sci_get_scenario(sci::ee_screens_sci_get(), spec) as u32
}

// ---- the campaign editor's campaign (`EEScratch<EECampaign>(kScratchCampaignEditorCampaign)`, ee/EECampaignFormManager.h):
// its strings read and written in place (LLE/UI round 12: were EEScreens.cpp's shims)

/// `EECampaign`'s size and its strings' offsets: `mScenarios` (a `std::vector`, three pointers), then the eight
/// `UWideString`s (handles) in member order (EEScreens.cpp asserts the size).
const CAMPAIGN_SIZE: usize = 3 * 8 + 8 * 8;
const CAMPAIGN_AUTHOR_EMAIL: usize = 24;
const CAMPAIGN_AUTHOR_NAME: usize = 32;
const CAMPAIGN_BACKGROUND: usize = 40;
const CAMPAIGN_DESCRIPTION: usize = 48;
const CAMPAIGN_NAME: usize = 56;
const CAMPAIGN_DIRECTORY: usize = 64;
const CAMPAIGN_PASSWORD: usize = 72;
const CAMPAIGN_REQUIRED_CIV: usize = 80;

/// cbindgen:ignore
mod campaign_sys {
    pub(crate) use crate::screens::ui15a_direct::ee_screenscpp_cem_make;
}

/// The campaign's string at `offset`.
fn campaign_string(offset: usize) -> *mut ee_base::ustring::EeUWideString {
    // SAFETY: the slot holds the campaign, made by its C++ constructor at the slot's first use
    let c = unsafe {
        ee_screens_scratch(
            S::kScratchCampaignEditorCampaign,
            CAMPAIGN_SIZE,
            8,
            Some(campaign_sys::ee_screenscpp_cem_make),
        )
    };
    str_direct::wide_at((c as usize + offset) as *const c_void)
}

pub fn cem_set_name(t: EeScreensShimText) {
    str_direct::assign_shim_text(campaign_string(CAMPAIGN_NAME), t)
}
pub fn cem_set_author(t: EeScreensShimText) {
    str_direct::assign_shim_text(campaign_string(CAMPAIGN_AUTHOR_NAME), t)
}
pub fn cem_set_email(t: EeScreensShimText) {
    str_direct::assign_shim_text(campaign_string(CAMPAIGN_AUTHOR_EMAIL), t)
}
pub fn cem_set_background(t: EeScreensShimText) {
    str_direct::assign_shim_text(campaign_string(CAMPAIGN_BACKGROUND), t)
}
pub fn cem_set_civilization(t: EeScreensShimText) {
    str_direct::assign_shim_text(campaign_string(CAMPAIGN_REQUIRED_CIV), t)
}
pub fn cem_set_description(t: EeScreensShimText) {
    str_direct::assign_shim_text(campaign_string(CAMPAIGN_DESCRIPTION), t)
}
pub fn cem_set_password(t: EeScreensShimText) {
    str_direct::assign_shim_text(campaign_string(CAMPAIGN_PASSWORD), t)
}

/// `CEC.SetDirectory(gStartupDirectory + "data\\")`.
pub fn cem_set_directory() {
    // SAFETY: the startup directory is Rust-owned for the process
    let mut d = unsafe { (*ee_base::ustring::ee_ustring_startup_path(true)).bytes() }.to_vec();
    d.extend_from_slice(b"data\\");
    str_direct::assign_shim_text(campaign_string(CAMPAIGN_DIRECTORY), EeScreensShimText::of(&d));
}

pub fn cem_name(o: EeScreensShimOut) {
    str_direct::out_wide(o, campaign_string(CAMPAIGN_NAME))
}
pub fn cem_author(o: EeScreensShimOut) {
    str_direct::out_wide(o, campaign_string(CAMPAIGN_AUTHOR_NAME))
}
pub fn cem_email(o: EeScreensShimOut) {
    str_direct::out_wide(o, campaign_string(CAMPAIGN_AUTHOR_EMAIL))
}
pub fn cem_background(o: EeScreensShimOut) {
    str_direct::out_wide(o, campaign_string(CAMPAIGN_BACKGROUND))
}
pub fn cem_civilization(o: EeScreensShimOut) {
    str_direct::out_wide(o, campaign_string(CAMPAIGN_REQUIRED_CIV))
}
pub fn cem_description(o: EeScreensShimOut) {
    str_direct::out_wide(o, campaign_string(CAMPAIGN_DESCRIPTION))
}
pub fn cem_password(o: EeScreensShimOut) {
    str_direct::out_wide(o, campaign_string(CAMPAIGN_PASSWORD))
}

// ---- the debug sound panel's unit (`EEScratch<EEComplexUnit*>(kScratchDsuUnit)`): its records read in place (LLE/UI
// round 12: were EEScreens.cpp's shims)

/// `dsu->mComplexUnit != NULL`.
pub fn sc_dsu_has_complex() -> bool {
    let unit = ptr_slot(S::kScratchDsuUnit);
    crate::gamecpp::records::with_unit(unit, |u| u.unit.mComplexUnit.is_some())
}

/// `dsu->mComplexUnit->mUnitClass`'s links record.
fn dsu_class() -> &'static ee_sim::world::unit_class_fields::EeUnitsUnitClassLinks {
    let unit = ptr_slot(S::kScratchDsuUnit);
    crate::gamecpp::records::uc_links(crate::gamecpp::records::unit_complex_class(unit))
}

/// `EEScratch<EESoundObject*>(kScratchDebugSound) = sound`.
fn set_debug_sound(sound: *mut c_void) {
    // SAFETY: the plain slot
    unsafe { *plain::<usize>(S::kScratchDebugSound) = sound as usize }
}

pub fn sc_dsu_sound1() {
    set_debug_sound(dsu_class().mAcknowledgeSounds[0].as_ptr().cast())
}
pub fn sc_dsu_sound2() {
    set_debug_sound(dsu_class().mAcknowledgeSounds[1].as_ptr().cast())
}
pub fn sc_dsu_sound3() {
    set_debug_sound(dsu_class().mCreationSound.as_ptr().cast())
}
pub fn sc_dsu_sound4() {
    set_debug_sound(dsu_class().mDeathSound.as_ptr().cast())
}
pub fn sc_dsu_sound5() {
    set_debug_sound(dsu_class().mSelectionSounds[0].as_ptr().cast())
}
pub fn sc_dsu_sound6() {
    set_debug_sound(dsu_class().mSelectionSounds[1].as_ptr().cast())
}
