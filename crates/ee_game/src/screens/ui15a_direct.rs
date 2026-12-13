//! `EEScreens.cpp`'s and `EEUserInterface.cpp`'s one-statement shims answered in Rust (UI round 15, Fork A): the
//! calls of [`Cpp`](crate::screens::game_cpp::Cpp) marked `= ui15a_direct::name` in `game_cpp.rs`. Each was a C++
//! shim whose statement called a Rust export, read or wrote a Rust record or global, or manipulated a Rust-owned
//! toolkit/render/net/file/sim object. The logic over `Cpp` and its tests on the recording fake are unchanged.
//!
//! As the other direct modules do, a NULL object the C++ would have crashed on is the caller's contract.

// (the casts of `long`s are no-ops on Windows and conversions on LP64)
#![allow(clippy::unnecessary_cast)]

use core::ffi::c_void;

use super::scratch::geometry;
use super::world_stack::Handle as Cpp;
use ee_base::fs::cppfile::CppFile;
use ee_base::fs::cppobj::archive_find_file;
use ee_base::fs::spec::TempSpec;
use ee_base::input::bindings::CachedBinding;
use ee_base::input::hotkey::{HotKey, HotKeyEvent, ScanCode};
use ee_base::lle_enums::ISMouseEntity;
use ee_base::math::types::{Ge2DPoint, Ge3DPoint, GeTransformation};
use ee_base::ustring::{EeUWideStringObj, OwnedUString};
use ee_net::net::ffi_protocol::{ee_net_pr_get, ee_net_pr_reset, ee_net_pr_send_single};
use ee_net::net::ffi_server::{ee_net_sv_protocol, ee_net_sv_server, ee_net_sv_xfer_file_to_client};
use ee_sim::units::player_civ::EeGameCivFields;

use crate::gamecpp::global_objects::{self as gobj, GameOptionsM};
use crate::gamecpp::globals::get;
use crate::gamecpp::map::tile_height;
use crate::gamecpp::{cheats, net, options, persist_parts, persist_save, records as r, server_direct, startup, wstr};
use crate::preload_media;
use crate::screens::es_direct;
use crate::screens::form_managers::with_sci;
use crate::screens::fs_direct;
use crate::screens::game_actions::{EE_SCREENS_GA_PAUSE, EE_SCREENS_GA_PLAYER_EVENT};
use crate::screens::game_cpp::{EeScreensShimLongOut, EeScreensShimOut, EeScreensShimText, EeScreensShimULongOut};
use crate::screens::main_form_ffi;
use crate::screens::main_form_fields::with_objects;
use crate::screens::main_group::EE_SCREENS_MGR_DO_SELECTED_UNIT;
use crate::screens::main_group_ffi::ee_screens_main_group_member;
use crate::screens::scratch::{Object, WideSlot as S};
use crate::screens::str_direct;

/// cbindgen:ignore
mod sys {

    pub(crate) use crate::gamecpp::editor_actions_host::sea_new as ee_screenscpp_sea_new;
    pub(crate) use crate::rts::units::ffi::ee_rts_player_unit;
    pub(crate) use ee_sim::units::ghost_body::game::{preview_at, preview_gate_at};
    pub(crate) use ee_sim::units::ghost_make::game::ee_units_ghost_build_walls;
    pub(crate) use ee_sim::units::ghost_make::game::ee_units_ghost_create;
    pub(crate) use ee_sim::units::player_econ::game::ee_units_player_virtual;
    pub(crate) use ee_sim::units::uc_rest::game::ee_units_uc_rest_f;
    pub(crate) use ee_sim::units::ucb_gate::game::ee_units_ucb_gate;
    pub(crate) use ee_sim::units::ucp_people::game::ee_units_ucp_can_convert;
    pub(crate) use ee_sim::units::uu_ffi::ee_units_uu_pick_wall_pieces;
    pub(crate) use ee_sim::units::uu_fill::game::ee_units_lf_can_heal;
}

use crate::screens::scratch::values as slots;

#[inline]
fn ptr<T>(h: usize) -> *mut T {
    core::ptr::with_exposed_provenance_mut(h)
}

/// `gUserInterface->Post(message, p1, p2)`.
fn ui_post(message: u32, p1: usize, p2: usize) {
    crate::screens::ui_objects::ui_post(message, ptr(p1), ptr(p2));
}

/// A shim's text slice (empty for NULL/len 0).
fn shim_bytes(t: EeScreensShimText<'_>) -> &[u8] {
    t.bytes()
}

/// `gViewport` (`gU4E8F08`): the main 3D viewport's center.
fn viewport_center() -> Ge2DPoint {
    let vp = crate::gamecpp::rast::game_viewport_ref();
    Ge2DPoint { x: vp.x_center, y: vp.y_center }
}

use crate::campaign_host::editor_campaign;

// ---- hot keys (EEScreens.cpp)

/// Resolve the aircraft target under the viewport centre.
pub(crate) fn hk_location_at() -> bool {
    let center = viewport_center();
    let map = r::world_rts(r::g_world()).mMap.cast();
    let mut point = geometry::HOT_KEY_TARGET.get();
    let tile = crate::gamecpp::map_more::ee_gamecpp_mx_location_at(map, &center, &mut point, true);
    geometry::HOT_KEY_TARGET.set(point);
    !tile.is_null()
}

/// `ee_gamecpp_map_tile_at(gWorld.mMap, (gU4E8F08.GetXCenter(), GetYCenter()), inX, inY)`.
pub(crate) fn hk_tile_at(x: EeScreensShimLongOut, y: EeScreensShimLongOut) {
    let center = viewport_center();
    let map = r::world_rts(r::g_world()).mMap.cast();
    crate::gamecpp::map::ee_gamecpp_map_tile_at(map, &center, x.0, y.0);
}

// ---- campaign editor (EEScreens.cpp)

/// `CEC.Load(EEShimText(file), kScratchCampaignEditorKept, true)`.
pub(crate) fn cem_load(file: EeScreensShimText) -> u32 {
    let err = str_direct::scratch_handle(S::kScratchCampaignEditorKept);
    crate::campaign::campaign_load(editor_campaign(), file.bytes(), err as usize, true) as u32
}

/// `CEC.Save(kScratchCampaignEditorKept)`.
pub(crate) fn cem_save() -> u32 {
    let err = str_direct::scratch_handle(S::kScratchCampaignEditorKept);
    crate::campaign::campaign_save(editor_campaign(), err as usize) as u32
}

/// `EEScratch<FSPath*[2]>(kScratchCampaignEditorPaths)[0]->FindFile(CEC.GetCampaignName() + gCampaignExtension, kScratchCampaignEditorSpec)`.
pub(crate) fn cem_find_campaign() -> i64 {
    let mut joined = Vec::new();
    es_direct::cem_name(EeScreensShimOut::of(&mut joined));
    str_direct::campaign_extension(EeScreensShimOut::of(&mut joined));
    let name = OwnedUString::from_bytes(&joined);
    let mut out = slots::CAMPAIGN_EDITOR_SPEC.get() as *mut ee_base::fs::spec::EeFsSpec;
    let mut directory = ee_base::fs::spec::TempSpec::startup();
    let status = slots::with_campaign_path(0, |path| path.find_file(&name, &mut out, &mut directory.0));
    slots::CAMPAIGN_EDITOR_SPEC.set(out as usize);
    i64::from(status)
}

/// `archive->FindFile("Scenarios\\" + gU52A280 + EEShimText(text) + gScenarioExtension, kScratchCampaignEditorFile)`.
pub(crate) fn cem_archive_find(archive: usize, text: EeScreensShimText) -> i64 {
    let mut joined = Vec::from(&b"Scenarios\\"[..]);
    str_direct::scenario_prefix(EeScreensShimOut::of(&mut joined));
    let t = shim_bytes(text);
    let t_cut = &t[..t.iter().position(|&b| b == 0).unwrap_or(t.len())];
    joined.extend_from_slice(t_cut);
    str_direct::scenario_extension(EeScreensShimOut::of(&mut joined));
    let name = OwnedUString::from_bytes(&joined);
    let mut out = slots::CAMPAIGN_EDITOR_FILE.get() as *mut c_void;
    let status = super::file_archive::with(archive, |a| i64::from(archive_find_file(a, &name.0, &mut out)));
    slots::CAMPAIGN_EDITOR_FILE.set(out as usize);
    status
}

/// `delete EEScratch<FSMemoryFile*>(kScratchCampaignEditorFile)`.
pub(crate) fn cem_file_delete() {
    fs_direct::spec_delete(slots::CAMPAIGN_EDITOR_FILE.take());
}

// ---- sounds (EEScreens.cpp)

/// `EESoundObject::Get(id)`.
pub(crate) fn sound_object(id: u32) -> usize {
    preload_media::sound_get(id)
}

/// `sound->LoadMedia()`.
pub(crate) fn sound_load_media(sound: usize) {
    preload_media::sound_load_media(sound);
}

/// `gSoundManager->Play(sound->GetSampleID(), 1.0f, 0.0f, 1.0f, false, NULL)`.
pub(crate) fn sound_play(sound: usize) {
    let sm = get!(gSoundManager) as usize;
    let sample = preload_media::sound_sample_id(sound);
    ee_audio::sound::managerobj::ee_sound_manager_play(sm, sample, 1.0, 0.0, 1.0, false);
}

/// `EESoundObject::Get(kSoundHotKeyAlarm)`.
pub(crate) fn sound_hot_key_alarm() -> usize {
    sound_object(ee_sim::game_ids::EESoundID::kSoundHotKeyAlarm as u32)
}

// A distinct menu source for an editable civilization. Player and editor
// identities refer to aligned allocations and cannot have this key.
pub(super) const MENU_CIV: usize = 1;
static BUILDER_CIV: std::sync::LazyLock<std::sync::Mutex<EeGameCivFields>> = std::sync::LazyLock::new(|| {
    std::sync::Mutex::new(EeGameCivFields {
        mName: ee_sim::wide_text::WideText::new(),
        mNoPointsAdded: true,
        mUnchanged: true,
        ..Default::default()
    })
});

pub(super) fn read_menu_civ<R>(read: impl FnOnce(&EeGameCivFields) -> R) -> R {
    read(&BUILDER_CIV.lock().unwrap())
}

pub(crate) fn civ_clear_upgrades() {
    BUILDER_CIV.lock().unwrap().mPurchasedUpgrades.clear();
}

pub(crate) fn civ_reset_points() {
    let mut civ = BUILDER_CIV.lock().unwrap();
    civ.mAvailablePoints = civ.mMaxPoints;
}

pub(crate) fn civ_set_points_and_max(points: i32) {
    let mut civ = BUILDER_CIV.lock().unwrap();
    civ.mMaxPoints = points as u32;
    civ.mAvailablePoints = points as u32;
}

pub(crate) fn open_civ_builder() {
    ui_post(0x420, MENU_CIV, 0);
}

// ---- options, sound load, communications, actions, media, cheats, campaign, network

/// `gWorld.mLobbyOptions = gGamePreferences.GetLastGameOptions()`.
pub(crate) fn options_from_last_game() {
    let dst = r::lobby_options_ptr() as *mut c_void;
    let src = (gobj::prefs() + gobj::PREFS_SETTINGS + gobj::SET_OPTIONS) as *const c_void;
    options::ee_gamecpp_options_assign(dst, src);
}

/// `EELoadSound(EEShimString(file), 0x31, *sample, *id, 0)`.
pub(crate) fn load_sound(file: EeScreensShimText, sample: EeScreensShimULongOut, id: EeScreensShimULongOut) {
    (*sample.0, *id.0) = startup::load_sound(&str_direct::shim_c_text(file), false);
}

/// `EEDeleteCommunications(gCommunications)`.
pub(crate) fn delete_communications() {
    crate::gamecpp::h(crate::gamecpp::O::CommDelete, 0, &[]);
}

/// `static_cast<EEServer*>(gCommunications)->ResetXfer()`.
pub(crate) fn server_reset_xfer() {
    let sv = net::global().server;
    ee_net_pr_reset(ee_net_sv_protocol(sv), ee_net_sv_server(sv), true, 0);
}

/// `static_cast<NESynchronousServer*>(gCommunications)->XferFileToClient(*lobby_file, lobby_header->mChecksum, send_to, *id, false)`.
pub(crate) fn server_xfer_lobby_file(slot: u8, id: EeScreensShimULongOut) {
    let sv = net::global().server;
    let file = es_direct::lobby_file();
    let header = es_direct::lobby_header();
    let checksum = persist_parts::hdr_mut(header).mChecksum as u32;
    let send_to = crate::gamecpp::session_objs::ee_gamecpp_server_send_to_slot(slot);
    let mut out_id = 0u32;
    if ee_net_sv_xfer_file_to_client(sv, file, checksum, send_to, &mut out_id) == 0 {
        *id.0 = out_id;
    }
}

/// `static_cast<EEAction*>(new EEAUserPauseGame)`.
pub(crate) fn user_pause_new() -> usize {
    crate::gamecpp::game_actions_cpp_host::ga_new(EE_SCREENS_GA_PAUSE) as usize
}

/// `static_cast<EEAction*>(new EEAPlayerEvent)`.
pub(crate) fn player_event_new() -> usize {
    crate::gamecpp::game_actions_cpp_host::ga_new(EE_SCREENS_GA_PLAYER_EVENT) as usize
}

pub(crate) fn new_local_server() {
    crate::gamecpp::h(crate::gamecpp::O::EntryNewServer, 0, &[]);
}

pub(crate) fn new_client() {
    crate::gamecpp::h(crate::gamecpp::O::EntryNewClient, 0, &[]);
}

pub(crate) fn uim_delete_form(form: usize) {
    crate::screens::ui_make::drop_form(ptr::<c_void>(form));
}

/// `EEPreviewWall(tiles, technology, player)` (was EEGraphics.cpp's `ee_screenscpp_preview_wall`).
pub(crate) fn preview_wall_rust(tiles: &[[i32; 2]], technology: i32, player: i32) {
    let mut t: Vec<[i32; 2]> = tiles.iter().map(|&[x, y]| [x as i32, y as i32]).collect();
    ee_sim::units::uu_tiles::drop_repeated_tiles(&mut t);
    ee_sim::units::uu_tiles::drop_diagonal_corners(&mut t);
    let long_tiles: Vec<[i32; 2]> = t.iter().map(|&[x, y]| [x as i32, y as i32]).collect();
    let mut corners = vec![0 as i32; long_tiles.len()];
    let world = r::g_rts();
    let world_player = world.mPlayers[player as usize];
    sys::ee_units_uu_pick_wall_pieces(world.mMap as usize as u64, &long_tiles, &mut corners);
    sys::ee_units_ghost_build_walls(&long_tiles, &corners, technology as i64, world_player.cast(), 0.0);
}

fn boot_action(id: i32, no_pop: bool) -> usize {
    crate::gamecpp::game_actions_cpp_host::ga_new_with(crate::screens::game_actions::EE_SCREENS_GA_BOOT, |act| {
        act.mStringID = id;
        act.mNoPop = no_pop;
    }) as usize
}

pub(crate) fn boot_client_new(id: i32) -> usize {
    boot_action(id, true)
}

pub(crate) fn boot_client_host_gone_new() -> usize {
    boot_action(ee_base::string_ids::IDS_HOST_OF_THIS_GAME_HAS_GONE as i32, false)
}

pub(crate) fn tp_save_action(name: EeScreensShimText, description: EeScreensShimText) {
    use crate::screens::dialog::request::PendingSave;
    let action = crate::gamecpp::game_actions_cpp_host::GameAction::new_with(
        crate::screens::game_actions::EE_SCREENS_GA_SAVE_GAME,
        |act| {
            act.mFlag = true;
            act.data.file_name = name.bytes().to_vec();
            act.data.description = description.bytes().to_vec();
        },
    );
    crate::screens::question_answers_ffi::SAVE.set(PendingSave::Action(action));
}

static MF_TILES: std::sync::Mutex<Vec<[i32; 2]>> = std::sync::Mutex::new(Vec::new());

pub(crate) fn mf_tiles_clear() {
    MF_TILES.lock().unwrap_or_else(|e| e.into_inner()).clear();
}

pub(crate) fn mf_tiles_add() {
    let tile = geometry::WALL_TILE.get();
    MF_TILES.lock().unwrap_or_else(|e| e.into_inner()).push(tile);
}

pub(crate) fn mf_preview_wall_call(rec: &FormCallHead) {
    let wall = rec.o.mWall.as_ref().expect("active wall placement").snapshot();
    let tiles = MF_TILES.lock().unwrap_or_else(|e| e.into_inner());
    preview_wall_rust(&tiles, wall.technology as i32, wall.player as i32);
}

pub(crate) fn mf_preview_wall_form(rec: &FormCallHead) {
    let form = rec.o.mForm;
    let Some(wall) = super::main_form_fields::wall(form as usize).map(|p| p.snapshot()) else { return };
    let tiles = MF_TILES.lock().unwrap_or_else(|e| e.into_inner());
    preview_wall_rust(&tiles, wall.technology as i32, wall.player as i32);
}

fn copy_intro_media(media: [Vec<u8>; 7]) {
    let intro = crate::screens::sci_calls::ffi::ee_screens_sci_get() as usize;
    with_sci(intro, |form| {
        for (dst, src) in form.mMediaStrings.iter_mut().zip(media) {
            *dst = crate::screens::form_managers::CampaignManager::text(&src);
        }
    });
}

/// `sci->mMediaStrings = header->mMediaStrings`.
pub(crate) fn intro_media_from_header(header: usize) {
    let strings = persist_parts::hdr_media(header, |media| media.each_ref().map(|s| s.bytes().to_vec()));
    copy_intro_media(strings);
}

/// `gCheatCodes->ParseCheatCode(EEShimText(text), *code, *parameter)`.
pub(crate) fn parse_cheat(text: EeScreensShimText, code: EeScreensShimLongOut, parameter: EeScreensShimLongOut) {
    cheats::parse(text.bytes(), code.0, parameter.0);
}

/// `gUserInterface->PostLoadSavedGame(*spec)`.
pub(crate) fn post_load_saved_game(spec: usize) {
    let source = CppFile(spec as *mut c_void);
    let copy = TempSpec::clone_from(source.as_file().as_spec());
    ui_post(0x408, Box::into_raw(Box::new(copy.into_inner())) as usize, 0);
}

/// `gUserInterface->PostLoadSavedGame(EEScreensScenario())`.
pub(crate) fn rc_si_post_load() {
    post_load_saved_game(fs_direct::spec_slot(crate::screens::scratch::SpecSlot::kScratchScenario) as usize);
}

/// `EECampaignOf(EECampaignForm()).Load(EEShimText(file), kScratchCampaignError, false)`.
pub(crate) fn campaign_load(file: EeScreensShimText) -> bool {
    let file = file.bytes().split(|&b| b == 0).next().unwrap_or_default();
    let err = str_direct::scratch_handle(S::kScratchCampaignError);
    crate::campaign::campaign_load(es_direct::active_campaign(), file, err as usize, false)
}

/// `gCommunications->ProcessLocalUserInput(EENewNEMRecord(kNetMessageClientConnectionRequest, {false, gBinaryChecksum}, {gGameVersion, EEShimText(name)}), kSlotNone)`.
pub(crate) fn send_connection_request(name: EeScreensShimText) {
    let m = server_direct::connection_request(false, shim_bytes(name));
    es_direct::send_local(m);
}

/// `EEScratch<NEProtocol*>(kScratchPgsProtocol)->SendSingle(EEShimString(host), port, payload.ptr, payload.len)`.
pub(crate) fn pgs_send(host: EeScreensShimText, port: u32, payload: EeScreensShimText) {
    let proto = slots::PGS_PROTOCOL.get();
    let h = str_direct::shim_c_text(host);
    // SAFETY: payload bytes valid for payload.len
    let data = payload.bytes();
    ee_net_pr_send_single(proto, &h[..h.len().saturating_sub(1)], port as u16, data);
}

fn load_protocol(slot: &slots::Handle) {
    let mut proto = 0usize;
    if ee_net_pr_get(0, &mut proto) == 0 {
        slot.set(proto);
    }
}

pub(crate) fn protocol_load() {
    load_protocol(&slots::SHIM_PROTOCOL);
}

pub(crate) fn sc_pgs_protocol() {
    load_protocol(&slots::PGS_PROTOCOL);
}

pub(crate) fn tt_adapters_protocol() {
    load_protocol(&slots::ADAPTERS_PROTOCOL);
}

/// `ee_gamecpp_world_move_to_slot(0xfe, gWorld.GetCurrentPlayer()->GetSlot(), 1, &protocol->GetLocalAddress(gNetworkAdapter))`.
pub(crate) fn world_move_player_to_editor() {
    let slot = r::pl_rts_mut(es_direct::current_player()).mSlot;
    let addr = server_direct::local_address(slots::SHIM_PROTOCOL.get());
    crate::gamecpp::world::ee_gamecpp_world_move_to_slot(0xfe, slot, 1, ptr::<c_void>(addr as usize));
}

/// `ee_screens_main_group_member(gUIManager->GetMainGameForm()->mMainGroup, EE_SCREENS_MGR_DO_SELECTED_UNIT, NULL, 0)`.
pub(crate) fn main_group_selected_unit() -> usize {
    let mg = super::main_form_fields::main_group_key(super::ui_objects::main_game_form() as usize);
    ee_screens_main_group_member(mg, EE_SCREENS_MGR_DO_SELECTED_UNIT, 0, 0) as usize
}

/// `ee_units_group_set_formation(gWorld.mPlayers[gWorld.mCurrentPlayer]->mSelectedGroup, formation)`.
pub(crate) fn selected_group_set_formation(formation: usize) {
    let g = crate::gamecpp::message::selected_group(es_direct::current_player() as _) as usize;
    // SAFETY: live selected group and formation
    ee_sim::units::group_host::ee_units_group_set_formation(g as *mut _, ptr::<c_void>(formation as usize));
}

// ---- lobby options scratch (`kScratchLobbyCopy`, `kScratchLLOptions`, `kScratchLLCurrent`)

type OptionsSlot = Object<core::mem::MaybeUninit<GameOptionsM>>;
static LOBBY_OPTIONS: OptionsSlot = Object::new();
static CURRENT_OPTIONS: OptionsSlot = Object::new();

fn options_slot(slot: &OptionsSlot) -> usize {
    slot.get(|| {
        let mut storage = Box::<GameOptionsM>::new_zeroed();
        options::construct_in_place(storage.as_mut_ptr() as usize);
        storage
    }) as usize
}

/// `EEScratch<EEGameOptions*>(kScratchLobbyCopy) = new EEGameOptions`.
pub(crate) fn lobby_copy_new() {
    let p = Box::into_raw(Box::new(core::mem::MaybeUninit::<GameOptionsM>::zeroed())) as usize;
    options::construct_in_place(p);
    slots::LOBBY_COPY.set(p);
}

pub(crate) fn lobby_copy_from_options() {
    options::ee_gamecpp_options_assign(es_direct::lobby_copy() as *mut c_void, r::lobby_options_ptr() as *const c_void);
}

pub(crate) fn lobby_copy_clear_load_type() {
    r::opt_mut(es_direct::lobby_copy()).mLoadType = 0;
}

pub(crate) fn options_from_lobby_copy() {
    options::ee_gamecpp_options_assign(r::lobby_options_ptr() as *mut c_void, es_direct::lobby_copy() as *const c_void);
}

pub(crate) fn lobby_header_options(header: usize) -> usize {
    persist_parts::hdr_options(header)
}

pub(crate) fn open_into(file: EeScreensShimText, directory: EeScreensShimText, slot: &slots::Handle) -> i64 {
    let mut spec = slot.get();
    let status = ee_screenscpp_open_save_game_file(file, directory, &mut spec);
    slot.set(spec);
    status as i64
}

pub(crate) fn ll_open_lobby(file: EeScreensShimText, directory: EeScreensShimText) -> i64 {
    open_into(file, directory, &slots::LOBBY_FILE)
}

pub(crate) fn ll_open_check(file: EeScreensShimText, directory: EeScreensShimText) -> i64 {
    open_into(file, directory, &slots::LL_CHECK)
}

pub(crate) fn ll_options_from_header(header: usize) {
    options::ee_gamecpp_options_assign(
        options_slot(&LOBBY_OPTIONS) as *mut c_void,
        persist_parts::hdr_options(header) as *const c_void,
    );
}

fn header_max_players(header: usize) -> i32 {
    persist_parts::hdr_mut(header).mNumPlayers.wrapping_sub(1) as i32
}

pub(crate) fn ll_check_start(header: usize) -> bool {
    persist_save::ee_gamecpp_ps_check_saved_options(
        options_slot(&LOBBY_OPTIONS) as *mut c_void,
        r::lobby_options_ptr() as *mut c_void,
        true,
        header_max_players(header),
    )
}

pub(crate) fn ll_current_from_game() {
    options::ee_gamecpp_options_assign(
        options_slot(&CURRENT_OPTIONS) as *mut c_void,
        r::lobby_options_ptr() as *const c_void,
    );
}

pub(crate) fn ll_current_load_type(load_type: u32) {
    r::opt_mut(options_slot(&CURRENT_OPTIONS) as usize).mLoadType = load_type;
}

pub(crate) fn ll_check_load(header: usize) -> bool {
    persist_save::ee_gamecpp_ps_check_saved_options(
        options_slot(&LOBBY_OPTIONS) as *mut c_void,
        options_slot(&CURRENT_OPTIONS) as *mut c_void,
        false,
        header_max_players(header),
    )
}

// ---- display, screens calls, mouse entities, PDCS, debug sound, texts, editor start

/// `GXGameSize(percent, windowed, width, height)`.
pub(crate) fn disp_game_size(
    percent: u32,
    windowed: bool,
    width: EeScreensShimULongOut,
    height: EeScreensShimULongOut,
) {
    use ee_render::gx::{gx::Platform, modes, plat::RealPlatform};
    (*width.0, *height.0) = modes::game_size(&RealPlatform.display_info(), percent, windowed);
}

/// `gWorld.GetCurrentPlayer()->mSavedGroups.Reset(0x14, true)`.
pub(crate) fn sc_hk_reset_saved() {
    // SAFETY: live current player
    ee_sim::units::player_stats::player_record(es_direct::current_player() as u64, 1, 0x14, 1);
}

/// `MGF(form)->SetUIState(state)`.
pub(crate) fn sc_mg_set_ui_state(form: usize, state: i32) {
    main_form_ffi::set_ui_state_of(ptr::<c_void>(form as usize), state as i32 as i64);
}

/// `MGF(form)->SetEntityGroup(group)`.
pub(crate) fn sc_mg_entity_group(form: usize, group: u32) {
    super::ui14a_direct::with_form_call(ptr(form), |call| {
        main_form_ffi::ee_screens_main_form_entity_group(call, group as i32 as i64);
    });
}

/// `static_cast<EEUnit*>(unit->mTileNode->mNext)`.
pub(crate) fn sc_unit_next(unit: usize) -> usize {
    r::unit_tile_next(unit)
}

const SCREENS_AXES: [u32; 4] = [
    ISMouseEntity::kMouseXAxis as u32,
    ISMouseEntity::kMouseYAxis as u32,
    ISMouseEntity::kMouseMiddleButton as u32,
    ISMouseEntity::kMouseZAxis as u32,
];

pub(super) static SCREEN_AXIS: CachedBinding = CachedBinding::empty();

pub(crate) fn sc_mouse_entity_load(axis: u32) {
    SCREEN_AXIS.bind_mouse(SCREENS_AXES[(axis & 3) as usize]);
}

pub(crate) fn sc_mouse_entity_value() -> i64 {
    i64::from(SCREEN_AXIS.value())
}

pub(crate) fn sc_mouse_entity_normalized() -> i64 {
    i64::from(SCREEN_AXIS.normalized_value())
}

fn dsu_model_sound(second: bool, index: usize) {
    let unit = slots::DSU_UNIT.get();
    let model = r::try_with_unit_class(r::complex_of(unit), |class| class.links.mModel.as_ptr() as usize).unwrap_or(0);
    slots::DEBUG_SOUND.set(preload_media::graphic_sound(model, second, index));
}

pub(crate) fn sc_dsu_sound7() {
    dsu_model_sound(false, 0);
}
pub(crate) fn sc_dsu_sound8() {
    dsu_model_sound(true, 0);
}
pub(crate) fn sc_dsu_sound9() {
    dsu_model_sound(false, 13);
}
pub(crate) fn sc_dsu_sound10() {
    dsu_model_sound(true, 13);
}

/// `EEScratch<EESoundObject*>(kScratchDebugSound)->SetVolume(volume)`.
pub(crate) fn sc_dsu_volume(volume: f32) {
    preload_media::sound_set_volume(slots::DEBUG_SOUND.get(), volume);
}

/// `EECampaignOf(kScratchPgsCampaign).Load(kScratchPgsFileName, kScratchPgsError, false)`.
pub(crate) fn tp_pgs_campaign_load() -> u32 {
    let file = EeUWideStringObj { rec: str_direct::scratch(S::kScratchPgsFileName) };
    let name = file.as_cstr().to_bytes().to_vec();
    let err = str_direct::scratch_handle(S::kScratchPgsError);
    crate::campaign::campaign_load(es_direct::active_campaign(), &name, err as usize, false) as u32
}

pub(crate) fn tt_cs_progress_load() -> i64 {
    let mut name = Vec::new();
    es_direct::gt_campaign_name(EeScreensShimOut::of(&mut name));
    let checksum = es_direct::gv_campaign_checksum();
    // The load can reenter the UI. Release the lock before invoking the archive host.
    let mut progress = fs_direct::TEXT_PROGRESS.lock().unwrap().take().expect("live campaign progress");
    let result = progress.load(b"default", &name, checksum, false);
    *fs_direct::TEXT_PROGRESS.lock().unwrap() = Some(progress);
    result as i64
}

pub(crate) fn tt_engine_ai(choice: u64) -> usize {
    super::ui15a_values::ai_handle(crate::cp_engine::by_choice(choice))
}

/// The lobby uses the manifest name through its first NUL.
pub(crate) fn tt_engine_ai_name(ai: usize, out: EeScreensShimOut) {
    if let Some(entry) = super::ui15a_values::ai_index(ai).and_then(crate::cp_engine::entry_at) {
        out.0.extend(entry.name.iter().copied().take_while(|&b| b != 0));
    }
}

// ---- Batch 2: hud_ctl, shell host cases, icon bar, shell/bars/sf shims

/// `gUserInterface->CloseForm(form)` (`Post(0x419, form)`).
pub(crate) fn ui_close_form(form: Cpp) {
    ui_post(0x419, form as usize, 0);
}

/// `(new EESEARust(kind, NULL, args[0..4]))->Dereference()`.
fn sea_new_and_release(kind: u32, args: [i32; 4]) {
    let action = sys::ee_screenscpp_sea_new(kind, 0, args);
    crate::gamecpp::game_actions_cpp_host::release(action);
}

/// Live camera bounds in editor coordinate order.
pub(crate) fn editor_scroll_edges() -> [f32; 4] {
    let scroll =
        crate::screens::editor_form_ffi::editor_handle(crate::screens::editor_form::EE_SCREENS_SEFM_EDGE_SCROLL);
    crate::gamecpp::game_actions_cpp_host::with_fields(scroll, |r| {
        let e = r.data.edges;
        [e.left, e.top, e.right, e.bottom]
    })
    .unwrap_or_default()
}

/// `EEARust::mEdges = GERectangle(left, top, right, bottom)`.
pub(crate) fn ga_set_edges(action: usize, left: f32, top: f32, right: f32, bottom: f32) {
    crate::gamecpp::game_actions_cpp_host::with_fields(action, |r| {
        r.data.edges = ee_base::math::types::GeRectangle { bottom, left, right, top };
    });
}

pub(crate) fn copy_first_player_to_all() {
    se_player_call(|tab, h| tab.copy_first_to_all(h));
}

pub(crate) fn select_player_page(page: crate::screens::editor_players::PlayerPage) {
    se_player_call(|tab, h| tab.select_page(h, page));
}

pub(crate) fn choose_player_count(line: usize) {
    if line < 15 {
        se_player_call(|tab, h| tab.choose_count(h, line as u32 + 2));
    }
}

fn se_player_call(
    run: impl FnOnce(&crate::screens::editor_players::Players, &mut dyn crate::screens::editor_players::SeplHost),
) {
    let group = crate::screens::editor_form_ffi::editor_handle(
        crate::screens::editor_form::EE_SCREENS_SEFM_GROUP + crate::screens::editor_groups::TAB_PLAYERS,
    );
    crate::screens::editor_calls::with_players(group, run);
}

// ---- icon bar shims

pub(crate) fn ib_queued_goal(unit: usize, goal: u64) -> bool {
    ee_sim::units::goals::ee_units_unit_queued_goal(unit as u64, goal as u32) != 0
}

pub(crate) fn ib_select_these(ids: &[i32]) -> usize {
    use crate::gamecpp::mrecord::{new_record, EeGamecppMrValue as V};
    let v = V::ids(crate::gamecpp::mrecord::Ids::Units(ids));
    new_record(ee_sim::message_ids::EEMessageID::kMessageSelectTheseUnits as u8, &[v])
}

// ---- shell / bars / sf shims

pub(crate) fn shim_tile_height() -> f32 {
    geometry::PICK_HEIGHT.get().unwrap_or_default()
}

pub(crate) fn map_tile_height(x: u32, y: u32, height: &mut f32) -> bool {
    let map = r::world_rts(r::g_world()).mMap as usize;
    let tile = crate::gamecpp::map::map_tile(map, x as i64, y as i64);
    if tile == 0 {
        return false;
    }
    *height = tile_height(tile);
    true
}

/// Resolve the live list on every repeat so the previous transfer can change its selection.
pub(crate) fn move_technology(form: usize, arrow: crate::screens::editor_players::TechArrow) {
    let from_enabled = arrow.moves_from_enabled();
    let Some((lists, owner, _, _)) = crate::screens::editor_form_ffi::technologies(form) else { return };
    let list = &lists[usize::from(!from_enabled)];
    let selected = list.selected.map_or(-1, |i| i as i32);
    let count = list.ids.len();
    let Some([first, last]) = arrow.range(count as i32, selected) else { return };
    let player = owner as i32;
    if (0..16).contains(&player) {
        sea_new_and_release(
            crate::screens::editor_whole::EE_SCREENS_SEW_TECH_TREE,
            [first, last, player + 1, i32::from(from_enabled)],
        );
    }
}

pub(crate) fn sh_tree_mark_player(tree: usize) {
    let player = crate::tech_tree::load::player_pointer(tree);
    let pid = ee_sim::world::PlayerView::of(&r::world_read(), player as u64).expect("live tech tree player").id();
    se_player_call(|tab, _| tab.mark_changed(pid, false));
}

pub(crate) fn remove_cargo(shell: usize) {
    let cargo = crate::screens::editor_form_ffi::cargo(shell);
    if let Some(id) = cargo.selected_id().filter(|_| cargo.shown) {
        sea_new_and_release(crate::screens::editor_whole::EE_SCREENS_SEW_DELETE_UNIT, [id as i32, 0, 0, 0]);
    }
}

pub(crate) fn sh_ghost_turns(index: u32) -> bool {
    let fields = ee_sim::app::ghosts::at(index as usize)
        .and_then(|g| r::ghost(g.to_raw()))
        .map(|o| o.fields)
        .unwrap_or_default();
    let uc_ptr = fields.class_handle() as usize;
    let unit_type = r::uc(uc_ptr).mUnitType as usize;
    r::uc(r::uc_at(unit_type)).mAngularAcceleration > 0.0
}

// A placement edit copies the transform in, changes its orientation, then writes it back.
// Keep the zero initial matrix and release the lock before calling into the simulation.
static PLACEMENT: std::sync::Mutex<GeTransformation> = std::sync::Mutex::new(GeTransformation { m: [[0.0; 4]; 4] });

pub(crate) fn sh_tr_from_ghost(index: u32) {
    let Some(g) = ee_sim::app::ghosts::at(index as usize) else { return };
    let Some(t) = r::ghost(g.to_raw()).map(|o| o.transformation) else { return };
    *PLACEMENT.lock().unwrap_or_else(|e| e.into_inner()) = t;
}

pub(crate) fn sh_tr_orient(angle: f32) {
    PLACEMENT.lock().unwrap_or_else(|e| e.into_inner()).set_orientation(
        ee_base::math::transform::RotationOrder::Ypr,
        angle,
        0.0,
        0.0,
    );
}

pub(crate) fn sh_tr_to_ghost(index: u32) {
    let Some(g) = ee_sim::app::ghosts::at(index as usize) else { return };
    let t = *PLACEMENT.lock().unwrap_or_else(|e| e.into_inner());
    ee_sim::units::obj_fields::with_ghost_mut(g.to_raw(), |o| o.transformation = t);
}

pub(crate) fn sh_editor_selected_count() -> u32 {
    super::editor_form_ffi::selected_unit_count()
}

pub(crate) fn sh_editor_selected(index: u32) -> usize {
    let id = super::editor_form_ffi::selected_unit_id(index);
    ee_sim::units::ffi::ee_units_resolve(id) as usize
}

pub(crate) fn sh_tr_from_unit(unit: usize) {
    let loc = r::complex_location(unit);
    *PLACEMENT.lock().unwrap_or_else(|e| e.into_inner()) = loc;
}

pub(crate) fn sh_tr_to_unit(unit: usize) {
    let cx = r::complex_ptr(unit);
    let m = PLACEMENT.lock().unwrap_or_else(|e| e.into_inner()).m;
    ee_sim::units::u12a_small::game::ee_units_cu_set_transformation(cx as usize as u64, &m, true);
}

const SH_KEYS: [u32; 3] = [
    ee_base::lle_enums::ISKeyCode::kKeyComma as u32,
    ee_base::lle_enums::ISKeyCode::kKeyPeriod as u32,
    ee_base::lle_enums::ISKeyCode::kKeySpace as u32,
];

static SH_KEY: CachedBinding = CachedBinding::empty();

pub(crate) fn sh_key_load(which: u32) -> i64 {
    i64::from(SH_KEY.bind_key(ScanCode(SH_KEYS[which as usize])))
}

pub(crate) fn sh_key_just_pressed() -> bool {
    SH_KEY.test(HotKeyEvent::JustPressed)
}

pub(crate) fn sh_key_just_unpressed() -> bool {
    SH_KEY.test(HotKeyEvent::JustUnpressed)
}

pub(crate) fn sh_key_value() -> i64 {
    i64::from(SH_KEY.value())
}

pub(crate) fn sh_screen_line(x: f32, y: f32) {
    let p = Ge2DPoint { x, y };
    let mut line = ee_base::math::types::Ge3DLine::default();
    crate::gamecpp::map::ee_gamecpp_map_screen_line(&p, &mut line);
    geometry::SCREEN_LINE.set(line);
}

pub(crate) fn improvement_stats(unit: i64) -> Option<ee_sim::ids::StatsHandle> {
    r::un(unit as usize).mStats
}

pub(crate) fn improvement_name(unit: i64, attr: i32) -> Option<Vec<u8>> {
    let stats = ee_sim::ids::StatsHandle::opt_raw(improvement_stats(unit));
    let uc = r::class_handle(r::stats_links(stats).mUnitClass);
    ee_sim::units::improve::ee_units_improvement_name(r::uc(uc), attr)
}

pub(crate) fn improvement_gain(stats: Option<ee_sim::ids::StatsHandle>, level: i32, attr: i32) -> String {
    let Some(stats) = stats else { return String::new() };
    let stats = ee_sim::ids::StatsHandle::opt_raw(Some(stats));
    let uc = r::class_handle(r::stats_links(stats).mUnitClass);
    let table = (!r::uc_links(uc).mImprovements.is_null()).then(|| r::improvements(uc));
    let class = r::uc(uc);
    ee_sim::world::unit_class_upgrade::with_upgrade(stats as u64, |up| {
        ee_sim::units::improve::ee_units_improve_gain_records(class, table, &up.fields, up.levels(), level, attr)
    })
    .map(|gain| format!(" + {gain}"))
    .unwrap_or_default()
}

pub(crate) fn begin_improvement(unit: i64, attribute: i32, buy: bool, game: bool) {
    let action =
        crate::gamecpp::game_actions_cpp_host::GameAction::new(crate::screens::game_actions::EE_SCREENS_GA_UPGRADE);
    crate::screens::game_actions_ffi::ee_screens_ga_upgrade_begin(
        &mut action.fields(),
        unit as usize,
        attribute,
        buy,
        game,
    );
}

pub(crate) fn delete_unit(unit: usize) {
    let id = r::rts(unit).mUnitID as i32;
    sea_new_and_release(crate::screens::editor_whole::EE_SCREENS_SEW_DELETE_UNIT, [id, 0, 0, 0]);
}

/// The arrow's model (`CreateModel(2, 4, 1, 0, 1, 0, "Unit Direction Model", 1)` and the constructor's quad), built
/// in Rust (R4.5b step 3): its mesh, material 0's ranges, its bounding volumes.
pub(crate) fn arrow_mesh_model() -> ee_render::gfx::raster::EeGfxModel {
    use ee_render::renderer::built_models::ModelCounts;
    let table = crate::gamecpp::ro_raster::ee_gamecpp_ro_raster();
    let mut x = table.list(false);
    let model = x.create_model(ModelCounts { polygons: 2, vertices: 4, sub_models: 0 }, "Unit Direction Model", 1);
    let (vertices, triangles) = crate::screens::command_units_calls::arrow_mesh();
    x.store_mesh(model, &vertices, &triangles);
    x.material_ranges(model, 2, 4);
    x.model_bounds(model);
    x.replay(table);
    model
}
pub(crate) fn pt_improvement_level(unit: usize, kind: i64) -> i64 {
    let stats = ee_sim::ids::StatsHandle::opt_raw(r::un(unit).mStats);
    ee_sim::world::unit_class_upgrade::with_upgrade(stats as u64, |up| {
        up.levels().get(kind as i32 as usize).copied().unwrap_or_default() as i64
    })
    .unwrap_or_default()
}

pub(crate) fn pt_improvement_time(kind: i64) -> i64 {
    let row =
        (ee_data::world_constants::EEWorldConstant::kWorldImprovementTimeAreaEffect as i64 + kind as i32 as i64) as u32;
    ee_data::tables::ee_data_world_entry(row).mLongValue as u32 as i64
}

pub(crate) fn pt_improvement_time2(kind: i64) -> i64 {
    let row =
        (ee_data::world_constants::EEWorldConstant::kWorldImprovementTimeAreaEffect as i64 + kind as i32 as i64) as u32;
    ee_data::tables::ee_data_world_entry(row).mLongValue2 as u32 as i64
}

pub(crate) fn pt_total_cost(unit: usize) -> i64 {
    let stats = ee_sim::ids::StatsHandle::opt_raw(r::un(unit).mStats);
    ee_sim::world::unit_class_upgrade::with_upgrade(stats as u64, |up| up.total_cost as i64).unwrap_or_default()
}

pub(crate) fn portrait_unit_building(unit: usize) -> bool {
    let uc = r::unit_class(unit);
    let cat = r::uc(uc).mCategory as usize;
    cat < 256
        && ee_sim::units::cls_dispatch::EE_UNIT_CLASS_BODIES[ee_sim::units::cls_dispatch::EE_UNITS_BODY_IS_BUILDING]
            [cat]
            == 1
}

pub(crate) fn portrait_improvement_name(u: usize) {
    let stats = ee_sim::ids::StatsHandle::opt_raw(r::un(u).mStats);
    let stats_uc = r::class_handle(r::stats_links(stats).mUnitClass);
    let uc = r::unit_class(u);
    let player = r::unit_player(u);
    let unit_type = r::uc(uc).mUnitType as u32;
    let kind = ee_sim::units::player::ee_units_queued_op(&mut r::pl_fields_mut(player).mQueued, 2, unit_type, 0) as i32;
    if let Some(name) = ee_sim::units::improve::ee_units_improvement_name(r::uc(stats_uc), kind) {
        str_direct::assign_shim_text(str_direct::scratch(S::kScratchPTName), EeScreensShimText::of(&name));
    }
}

pub(super) fn select_visible_type(lasso: &mut super::game_actions::EeScreensGaFields, unit: usize, mode: i64) {
    let rect = crate::gamecpp::rast::game_viewport_ref().view_rectangle;
    let unit_type = r::uc(r::unit_class(unit)).mUnitType as u32;
    let unit_id = r::rts(unit).mUnitID as i32;
    crate::screens::game_actions_ffi::ee_screens_ga_select_units(lasso, &rect, mode as i32, unit_type, unit_id);
}

pub(super) fn selection_point(p: Ge2DPoint) {
    let (_, _, point) = super::uit_pick::ground_point(p, false);
    geometry::UNIT_POINT.set(point);
}

pub(crate) fn uh_class_name(index: i32, name: EeScreensShimOut) {
    r::with_class_at(index as usize, |class| {
        str_direct::out_ustring(name, class.unit_class().name_ustring());
    });
}

pub(crate) fn uh_point(x: f32, y: f32) -> bool {
    let (found, _, point) = super::uit_pick::ground_point(Ge2DPoint { x, y }, true);
    geometry::UNIT_POINT.set(point);
    found
}

use super::hud_direct::{BoxCallHead, EeScreensCursorRead as CursorRead, FormCallHead};

fn can_attack_class(cx: usize, target_class: usize) -> bool {
    let target = r::uc(target_class);
    let stats = r::stats(ee_sim::ids::StatsHandle::opt_raw(r::un(cx).mStats));
    let own_uc = r::uc(r::unit_class(cx));
    stats.mAttack > 0.0
        && !target.mIsFlare
        && ee_sim::combat::damage_table::ee_combat_damage_factor(target.mFamily as i32, own_uc.mAmmoType as i32) > 0.0
}

/// Copy the two cursor properties while the target's graphic object is live.
/// A missing model has no aim point.
fn cursor_model(ctx: &CursorRead) -> Option<Ge3DPoint> {
    let target = ctx.target as usize;
    let object = crate::gamecpp::gameops_direct::un_get_model(target, &[], &[]) as usize;
    crate::preload_media::graphic_default_point(object)
}

pub(crate) fn cur_t_has_model(ctx: &CursorRead) -> bool {
    cursor_model(ctx).is_some()
}

pub(crate) fn cur_t_default_point(ctx: &CursorRead, point: crate::screens::game_cpp::EeScreensShimF32Out) {
    let p = cursor_model(ctx).unwrap_or_default();
    *point.0 = [p.x, p.y, p.z];
}

pub(crate) fn cur_t_place(
    ctx: &CursorRead,
    x: f32,
    y: f32,
    z: f32,
    aim: crate::screens::game_cpp::EeScreensShimF32Out,
) {
    let target = ctx.target as u64;
    let loc = r::complex_location(target as usize);
    let p = loc.apply_point(Ge3DPoint { x, y, z });
    *aim.0 = [p.x, p.y, p.z];
}

pub(crate) fn cur_can_gather(ctx: &CursorRead, flags: u32) -> bool {
    let cr = *ctx;
    let grp = cr.group as usize;
    let target = cr.target as usize;
    let rts = r::rts(target);
    // SAFETY: live selected group and target unit
    {
        let u = crate::gamecpp::message::group_get(grp, 4, flags as u32 as i64) as usize;
        ee_sim::units::eu_body::game::ee_units_eu_can_gather(
            ptr::<c_void>(u as usize),
            cr.target,
            rts.mTileX as i64,
            rts.mTileY as i64,
            0,
            0,
        ) != 0
    }
}

pub(crate) fn cur_convert(ctx: &CursorRead, index: u32) -> bool {
    let cr = *ctx;
    let grp = cr.group as usize;
    let target_cx = r::complex_ptr(cr.target as usize);
    let u = crate::gamecpp::message::group_unit(grp, index as i32) as *mut c_void;
    let mut shielded = super::obj_direct::cur_shielded();
    let result = sys::ee_units_ucp_can_convert(u, target_cx, &mut shielded);
    super::obj_direct::cur_set_shielded(shielded);
    result
}

pub(crate) fn cur_seen(ctx: &CursorRead) -> bool {
    let cr = *ctx;
    // SAFETY: live target unit and player
    {
        ee_sim::combat::cg_query::ee_units_cgq_is_seen_by(cr.target as usize as u64, cr.player as usize as u64, true)
    }
}

pub(crate) fn cur_can_heal(ctx: &CursorRead) -> bool {
    let cr = *ctx;
    let target_cx = r::complex_of(cr.target as usize) as u64;
    sys::ee_units_lf_can_heal(cr.first as usize as u64, target_cx) != 0
}

pub(crate) fn cur_sel_can_attack(ctx: &CursorRead, index: u32) -> bool {
    let cr = *ctx;
    let grp = cr.group as usize;
    // SAFETY: live selected group and target unit
    let u = { crate::gamecpp::message::group_unit(grp, index as i32) };
    let cx = r::complex_of(u);
    let tc = r::unit_class(cr.target as usize);
    can_attack_class(cx, tc)
}

pub(crate) fn cur_cargo_can_attack(ctx: &CursorRead, index: u32, cargo: u32) -> bool {
    let cr = *ctx;
    let grp = cr.group as usize;
    let u = crate::gamecpp::message::group_unit(grp, index as i32);
    let cx = r::complex_of(u);
    let cargo_u = r::unit_handle_opt(r::cx(cx).mCargo[cargo as usize]);
    let tc = r::unit_class(cr.target as usize);
    can_attack_class(cargo_u, tc)
}

// ---- Batch 2: MainGame shims (mf_*, mff_*, md_*, mfb_*, gate/mouse/bitmap)

pub(crate) fn picked_seen_by_current(call: &FormCallHead) -> bool {
    let picked = r::unit_handle_opt(call.o.mPicked) as u64;
    let player = es_direct::current_player() as u64;
    // SAFETY: live picked unit and current player
    ee_sim::combat::cg_query::ee_units_cgq_is_seen_by(picked, player, true)
}

pub(crate) fn mf_first_selected(call: &mut FormCallHead) -> bool {
    let mut first = core::ptr::null_mut();
    let found = crate::gamecpp::utilities::ee_gamecpp_first_selected_unit(&mut first);
    if found {
        call.o.mFirst = r::arena_unit_id(first as u64);
    }
    found
}

pub(crate) fn first_distance_squared(call: &FormCallHead, x: f32, y: f32, z: f32) -> f32 {
    let cx = r::complex_ptr(r::unit_handle_opt(call.o.mFirst));
    // SAFETY: live complex unit
    {
        sys::ee_units_uc_rest_f(
            ee_sim::units::uc_rest::EE_UNITS_UC_DO_R_DISTANCE_3D,
            core::ptr::null_mut(),
            cx,
            0,
            x,
            y,
            z,
        )
    }
}

pub(crate) fn player_add_event(x: i64, y: i64, kind: i32) {
    let pl = es_direct::current_player();
    ee_sim::units::player_events::player_add(pl as u64, (x as i32, y as i32), 2, pl as u64, kind, false);
}

pub(crate) fn cinematic_ending() -> bool {
    ee_sim::ids::ScenarioManagerId::from_raw(r::g_fields().mScenarioManager as usize as u64)
        .and_then(|mid| ee_sim::scenario::store::with_manager(mid, |mgr| mgr.fields.mIsEndingCinematic))
        .unwrap_or(false)
}

pub(crate) fn mf_start_selection(call: &FormCallHead) {
    crate::screens::ui14a_direct::update_selection(call.o.mForm, true);
}

pub(crate) fn mf_start_command(call: &FormCallHead) {
    crate::screens::ui14a_direct::update_command(call.o.mForm, true);
}

pub(crate) fn gate_preview(x: f32, y: f32, direction: EeScreensShimLongOut) {
    sys::preview_gate_at(Ge2DPoint { x, y }, direction.0);
}

pub(crate) fn mf_wall_update(call: &FormCallHead) {
    let form = call.o.mForm;
    let (x, y) = crate::screens::uit_direct::sh_form_mouse(form);
    let Some(wall) = super::main_form_fields::wall(form as usize) else { return };
    super::ui14a_direct::with_form_args(
        super::ui_objects::main_game_form(),
        |o| o.mWall = Some(wall),
        |c| main_form_ffi::ee_screens_wall_update(c, x, y),
    );
}

pub(crate) fn mf_gate_update(call: &FormCallHead) {
    let form = call.o.mForm;
    let (x, y) = crate::screens::uit_direct::sh_form_mouse(form);
    let Some(gate) = super::main_form_fields::gate(form as usize) else { return };
    super::ui14a_direct::with_form_args(
        super::ui_objects::main_game_form(),
        |o| o.mGate = Some(gate),
        |c| main_form_ffi::ee_screens_gate_update(c, x, y),
    );
}

pub(crate) fn mouse_tile(x: EeScreensShimLongOut, y: EeScreensShimLongOut) {
    super::uit_pick::ground_tile(ee_render::gfx::input_views::mouse_position().unwrap_or_default(), x, y, true);
}

pub(crate) fn gate_preview_at_mouse(direction: EeScreensShimLongOut) {
    sys::preview_gate_at(ee_render::gfx::input_views::mouse_position().unwrap_or_default(), direction.0);
}

/// Use the player's current upgrade, just like the selection portrait.
pub(crate) fn mf_info_portrait_id(call: &FormCallHead) -> i64 {
    let unit_type = crate::screens::uit_direct::mf_info_unit_type(call);
    let upgrade = r::player_upgrade(es_direct::current_player(), unit_type);
    let button = r::stats_links(upgrade).mButton;
    if button.is_null() {
        return -1;
    }
    crate::screens::uit_direct::mg_object_id(button.raw())
}

pub(crate) fn mf_info_load_sound(call: &FormCallHead, sample: EeScreensShimULongOut, length: EeScreensShimULongOut) {
    let mut joined = Vec::from(&b"Sounds\\"[..]);
    if let Some(sound) =
        call.o.mMessage.and_then(|id| ee_sim::scenario::store::with_message(id, |m| m.mSound.bytes_vec()))
    {
        joined.extend_from_slice(&sound);
    }
    (*sample.0, *length.0) = startup::load_sound(&joined, true);
}

pub(crate) fn mf_scroll_set_edges(call: &FormCallHead, left: f32, top: f32, right: f32, bottom: f32) {
    let form = call.o.mForm;
    let Some(scroll) = with_objects(form as usize, |o| o.mScroll.handle()) else { return };
    if scroll != 0 {
        ga_set_edges(scroll, left, top, right, bottom);
    }
}

pub(crate) fn mf_unit_load(call: &mut FormCallHead, unit: u32) {
    let pl = es_direct::current_player() as *mut c_void;
    let unit = sys::ee_rts_player_unit(pl, unit as u32);
    call.o.mUnit = r::arena_unit_id(unit as u64);
}

pub(crate) fn mf_ghost_of_node(call: &FormCallHead) {
    let node = call.o.mNode.expect("the form's tech node");
    let unit_class = crate::tech_tree::objects::nd(node).mUnitClass as i64;
    let pl = es_direct::current_player() as *mut c_void;
    // SAFETY: live tech node and current player
    sys::ee_units_ghost_create(unit_class, pl, 0.0, 0);
}

pub(crate) fn mf_ghost_of_calamity(call: &FormCallHead) {
    let kl = call.o.mCalamity as usize;
    let unit_class = r::kl_mut(kl).mUnitClassIndex as i64;
    let pl = es_direct::current_player() as *mut c_void;
    // SAFETY: live current player
    sys::ee_units_ghost_create(unit_class, pl, 0.0, 0);
}

pub(crate) fn mf_fps(_call: &FormCallHead) -> f32 {
    let scr = super::obj_direct::screen_index();
    crate::rts::ge_direct::rs(get!(gRasterizer) as usize, scr).frames_per_second()
}

pub(crate) fn mff_read_bool(file: usize, field: &mut bool) -> i64 {
    CppFile(file as *mut c_void).read_bool(field) as i64
}

pub(crate) fn mff_write_bool(file: usize, value: bool) -> i64 {
    CppFile(file as *mut c_void).write_bool(value) as i64
}

pub(crate) fn mf_find_gate_wall(direction: EeScreensShimLongOut) -> bool {
    let [x, y] = geometry::WALL_TILE.get();
    let packed = (x as u32 as i64) | ((y as u32 as u64) << 32) as i64;
    let out = direction.0;
    sys::ee_units_ucb_gate(
        ee_sim::units::ucb_gate::EE_UNITS_UCB_DO_FIND_GATE_WALL,
        (0, 0),
        (0, packed, 0),
        0.0,
        Some(out),
    ) != 0
}

pub(crate) fn mf_preview_placement_mouse() {
    sys::preview_at(ee_render::gfx::input_views::mouse_position().unwrap_or_default());
}

pub(crate) fn mf_population_limit() -> i64 {
    let pl = es_direct::current_player() as *const c_void;
    let refs = ee_sim::units::player::ee_units_player_refs(pl);
    sys::ee_units_player_virtual(
        &refs,
        ee_sim::units::player::EE_UNITS_PLAYER_POPULATION_LIMIT,
        core::ptr::null_mut(),
        0,
        0,
        false,
    ) as i32 as i64
}

pub(crate) fn mf_label_player_color(_call: &FormCallHead, control: i64, player: i64) {
    crate::iced_ui::hud_model::record_player_color(control as u32, crate::gamecpp::pcolor(player as usize));
}

/// Formats `sprintf(out, fmt, name, time)` for wonder victory countdown (`%s`, `%u`/`%lu`/`%d`/`%ld`, `%%`).
fn format_str_ulong(fmt: &[u8], name: &[u8], time: u32) -> Vec<u8> {
    let mut out = Vec::with_capacity(fmt.len() + name.len() + 16);
    let mut i = 0;
    while i < fmt.len() {
        if fmt[i] == b'%' && i + 1 < fmt.len() {
            i += 1;
            if fmt[i] == b'%' {
                out.push(b'%');
                i += 1;
                continue;
            }
            while i < fmt.len() && matches!(fmt[i], b'-' | b'+' | b' ' | b'#' | b'0'..=b'9' | b'.' | b'l' | b'h') {
                i += 1;
            }
            if i < fmt.len() {
                match fmt[i] {
                    b's' => out.extend_from_slice(name),
                    b'u' => out.extend_from_slice(time.to_string().as_bytes()),
                    b'd' | b'i' => out.extend_from_slice((time as i32).to_string().as_bytes()),
                    other => out.push(other),
                }
                i += 1;
            }
        } else {
            out.push(fmt[i]);
            i += 1;
        }
    }
    out
}

pub(crate) fn mf_wonder_print(call: &mut FormCallHead, player: i64, time: i64) {
    let name = crate::gamecpp::player_name(player as usize);
    let fmt = EeUWideStringObj { rec: str_direct::scratch(S::kScratchMFFormat) };
    let text = format_str_ulong(fmt.bytes(), &name, time as u32);
    call.text.assign_bytes(&text);
}

pub(crate) fn mf_text_time(call: &mut FormCallHead) {
    let time = crate::physics::physics_time_string(get!(gPhysics) as usize);
    call.text.assign_bytes(time.as_bytes());
}

pub(crate) fn mf_lag_color(_call: &FormCallHead, control: i64, player: i64) {
    let pl = r::world_player(r::g_world(), player as usize);
    let rgb = if pl == 0 { [1.0; 3] } else { crate::gamecpp::pcolor(pl) };
    crate::iced_ui::hud_model::record_player_color(control as u32, rgb);
}

pub(crate) fn mf_has_instructions() -> bool {
    ee_sim::ids::ScenarioManagerId::from_raw(r::g_fields().mScenarioManager as usize as u64)
        .and_then(|mid| {
            ee_sim::scenario::store::with_manager(mid, |mgr| !mgr.media_strings.mInstructions.bytes_vec().is_empty())
        })
        .unwrap_or(false)
}

pub(crate) fn mf_calamity_load(call: &mut FormCallHead, calamity: i64) {
    let mgr = crate::gamecpp::calamity_objects::calamity_manager() as *mut c_void;
    let class = crate::gamecpp::calamity_objects::ee_gamecpp_calamity_class_of(mgr, calamity as u32);
    call.o.mCalamity = class;
}

pub(crate) fn md_point(call: &mut FormCallHead, x: f32, y: f32) -> bool {
    let (found, tile, point) = super::uit_pick::ground_point(Ge2DPoint { x, y }, true);
    call.o.mTile = tile;
    geometry::MOUSE_POINT.set(point);
    found
}

pub(crate) fn md_point_xy(
    call: &mut FormCallHead,
    x: f32,
    y: f32,
    tile_x: EeScreensShimLongOut,
    tile_y: EeScreensShimLongOut,
) -> bool {
    let (found, tile) = super::uit_pick::ground_tile(Ge2DPoint { x, y }, tile_x, tile_y, true);
    call.o.mTile = tile;
    found
}

pub(crate) fn md_tile_seen(call: &FormCallHead) -> bool {
    let tile = call.o.mTile as usize;
    let pl = es_direct::current_player();
    let player = r::pl_rts_mut(pl);
    player.mSeesAll || crate::gamecpp::map::tile_visibility(tile, player.mPlayerID as usize) > 1
}

pub(crate) fn md_can_convert(call: &FormCallHead, unit: i64) -> bool {
    let pl = es_direct::current_player();
    let sg = crate::gamecpp::message::selected_group(pl);
    let grp = sg;
    let u = crate::gamecpp::message::group_unit(grp, unit as u32 as i32) as *mut c_void;
    let picked_cx = r::complex_ptr(r::unit_handle_opt(call.o.mPicked));
    let mut in_range = super::obj_direct::md_in_range();
    let result = sys::ee_units_ucp_can_convert(u, picked_cx, &mut in_range);
    super::obj_direct::md_in_range_set(in_range);
    result
}

pub(crate) fn md_order_at_picked(call: &FormCallHead, x: f32, y: f32) {
    let p = Ge2DPoint { x, y };
    crate::gamecpp::utilities::ee_gamecpp_order_at_cursor(
        core::ptr::from_ref(&p).cast(),
        ptr(r::unit_handle_opt(call.o.mPicked)),
    );
}

pub(crate) fn md_order_at_complex(call: &FormCallHead, x: f32, y: f32) {
    let p = Ge2DPoint { x, y };
    let cx = r::complex_ptr(r::unit_handle_opt(call.o.mPicked));
    crate::gamecpp::utilities::ee_gamecpp_order_at_cursor(core::ptr::from_ref(&p).cast(), cx);
}

pub(crate) fn md_calamity_effect(call: &FormCallHead, x: f32, y: f32, z: f32) {
    let p = Ge3DPoint { x, y, z };
    crate::gamecpp::utilities::ee_gamecpp_make_click_effect(
        core::ptr::from_ref(&p).cast(),
        ptr(r::unit_handle_opt(call.o.mPicked)),
    );
}

pub(crate) fn md_preview(call: &FormCallHead) {
    let (x, y) = crate::screens::uit_direct::sh_form_mouse(call.o.mForm);
    sys::preview_at(Ge2DPoint { x, y });
}

// ---- Batch 3: PanelGroups, MainGroup and StatusBox

/// `ee_units_stats_value(gWorld.GetCurrentPlayer()->mSavedGroups.mStats, 5, 1)`.
pub(crate) fn group_conversions() -> i32 {
    crate::gamecpp::world_stats::player_last(es_direct::current_player(), 5) as i32
}

use super::main_form_fields::{with_group, StatusFields};

pub(crate) fn mg_owner(group: usize) -> *mut c_void {
    with_group(group, |g| g.owner as *mut c_void).unwrap_or_default()
}

pub(crate) fn mg_mode(group: usize) -> i64 {
    with_group(group, |g| i64::from(g.fields.mMode)).unwrap_or_default()
}

pub(crate) fn mg_remove_hot_keys(group: usize) {
    if let Some(owner) = with_group(group, |g| g.owner) {
        super::ui14a_direct::Shortcuts(owner as *mut _).clear(2);
    }
}

pub(crate) fn mg_complex_rally(complex: usize) -> bool {
    use ee_sim::unit_ids::EEUnitCategory::{kUnitCategoryNavalBuilding, kUnitCategorySpaceBuilding};
    use ee_sim::unit_ids::EEUnitTypeID::kUnitTypeCpMissileBase;
    let uc = r::unit_class(complex);
    let f = r::uc(uc);
    let is_land = crate::gamecpp::gameops_direct::uc_is_land_building(uc, &[], &[]) != 0;
    (is_land && f.mCanSetRallyPoint)
        || ((f.mCategory == kUnitCategoryNavalBuilding as u32 || f.mCategory == kUnitCategorySpaceBuilding as u32)
            && f.mAirTrafficType != 0)
        || f.mUnitType == kUnitTypeCpMissileBase as u32
}

pub(crate) fn mg_research_queued(complex: usize, node: usize) -> bool {
    let id = crate::tech_tree::objects::nd(crate::tech_tree::objects::live(node)).mID;
    r::cx(complex).mBuildQueue.iter().any(|e| e.mTechnology == id)
}

pub(crate) fn mg_add_hot_key(group: usize, key: usize) {
    if let Some(owner) = with_group(group, |g| g.owner) {
        super::ui14a_direct::Shortcuts(owner as *mut _).copy_command(HotKey(key));
    }
}

pub(crate) fn mg_saved_groups_reset() {
    sc_hk_reset_saved();
}

fn with_box_call(box_: StatusFields, unit: usize, complex: usize, f: impl FnOnce(&mut BoxCallHead)) {
    f(&mut BoxCallHead {
        o: crate::screens::hud_fields::EeScreensStatusBoxCallObjects {
            mBox: box_,
            mUnit: r::arena_unit_id(unit as u64),
            mComplex: r::arena_unit_id(complex as u64),
        },
        text: Default::default(),
    });
}

pub(crate) fn mg_box_fill(group: usize, unit: usize) {
    let Some(box_) = with_group(group, |g| g.status.clone()) else { return };
    with_box_call(box_, unit, 0, |c| {
        crate::screens::status_box_ffi::ee_screens_status_box_fill(c, unit != 0);
    });
}

pub(crate) fn mfb_group_main(form: usize) {
    super::main_form_fields::replace_group(form, true);
}

pub(crate) fn mfb_group_delete(form: usize) {
    super::main_form_fields::replace_group(form, false);
}

pub(crate) fn mg_box_refresh(group: usize, unit: usize) {
    let Some(box_) = with_group(group, |g| g.status.clone()) else { return };
    with_box_call(box_, unit, 0, |c| {
        crate::screens::status_box_ffi::ee_screens_status_box_refresh(c);
    });
}

pub(crate) fn mg_box_hide(group: usize) {
    let Some(box_) = with_group(group, |g| g.status.clone()) else { return };
    with_box_call(box_, 0, 0, |c| {
        crate::screens::status_box_ffi::ee_screens_status_box_hide_backgrounds(c);
    });
}

pub(crate) fn mg_box_queued(group: usize, unit: usize) {
    let Some(box_) = with_group(group, |g| g.status.clone()) else { return };
    let cx = r::complex_of(unit);
    with_box_call(box_, 0, cx, |c| {
        crate::screens::status_box_ffi::ee_screens_status_box_update_queued(c);
    });
}

pub(crate) fn mg_unit_behavior_is(unit: usize, behavior: i64) -> bool {
    let cx = r::complex_of(unit);
    let cur = ee_sim::world::unit_fields::behavior_ptr(r::cx(cx).mBehavior).cast::<c_void>();
    cur == ee_data::tables::ee_data_list_get(ee_data::tables::EeDataList::UnitBehaviors, behavior as usize).cast_const()
}

pub(crate) fn mg_timer_text(_group: usize, control: u32, text: EeScreensShimText) {
    crate::iced_ui::hud_model::record_label(control, shim_bytes(text));
}

pub(crate) fn mg_player_unit(id: u32) -> usize {
    let pl = es_direct::current_player() as *mut c_void;
    sys::ee_rts_player_unit(pl, id as u32) as usize
}

pub(crate) fn mg_verify(line: i64) {
    ee_base::error::verify("EEUserInterface.cpp", line as i32 as u32, "false");
}

fn box_unit(call: &BoxCallHead) -> usize {
    r::unit_handle_opt(call.o.mUnit)
}

/// `EEUnitClassUpgrade::mName` (empty for an upgrade that is gone).
fn upgrade_name(upgrade: usize) -> Vec<u8> {
    ee_sim::world::unit_class_upgrade::with_upgrade(upgrade as u64, |u| u.name().bytes_vec()).unwrap_or_default()
}

pub(crate) fn sb_name_empty_fill(call: &BoxCallHead) -> bool {
    let stats = ee_sim::ids::StatsHandle::opt_raw(r::un(box_unit(call)).mStats);
    upgrade_name(stats).is_empty()
}

pub(crate) fn sb_name_empty(call: &BoxCallHead) -> bool {
    sb_name_empty_fill(call)
}

pub(crate) fn sb_text_stats_name(call: &mut BoxCallHead) {
    let stats = ee_sim::ids::StatsHandle::opt_raw(r::un(box_unit(call)).mStats);
    let name = upgrade_name(stats);
    call.text.assign_bytes(&name);
}

pub(crate) fn sb_text_civ(call: &mut BoxCallHead) {
    let pl = r::unit_player(box_unit(call));
    let mut name = Vec::new();
    es_direct::gt_player_civilization(pl, EeScreensShimOut(&mut name));
    call.text.assign_bytes(&name);
}

pub(crate) fn sb_verify_armor_count() {
    ee_base::error::verify("EEUserInterface.cpp", 367, "this->mArmorAttributeCount <= keeuifmgsbMaxAttributes");
}

pub(crate) fn sb_verify_count() {
    ee_base::error::verify("EEUserInterface.cpp", 708, "this->mAttributeCount <= keeuifmgsbMaxAttributes");
}

pub(crate) fn sbt_conversion_cost(unit: usize) -> i64 {
    let cx = r::complex_of(unit);
    let base = ee_data::tables::ee_data_world_entry(
        ee_data::world_constants::EEWorldConstant::kWorldConversionFaithCost as u32,
    )
    .mLongValue;
    let power = r::stats(ee_sim::ids::StatsHandle::opt_raw(r::un(cx).mStats)).mPower as i32;
    ee_sim::combat::conversion_cost(&ee_sim::combat::EeCombatConversionCostIn { cost: base, power }) as i32 as i64
}

pub(crate) fn sbt_node_calamity_class(node: usize) -> usize {
    let cal = crate::tech_tree::objects::nd(crate::tech_tree::objects::live(node)).mCalamity;
    let mgr = crate::gamecpp::calamity_objects::calamity_manager() as *mut c_void;
    crate::gamecpp::calamity_objects::ee_gamecpp_calamity_class_of(mgr, cal) as usize
}

pub(crate) fn sbt_calamity_class(calamity: i64) -> usize {
    let mgr = crate::gamecpp::calamity_objects::calamity_manager() as *mut c_void;
    crate::gamecpp::calamity_objects::ee_gamecpp_calamity_class_of(mgr, calamity as u32) as usize
}

pub(crate) fn sbt_class_upgrade_named(class: usize) -> bool {
    let unit_type = r::uc(class).mUnitType as u32;
    let upgrade = r::player_upgrade(es_direct::current_player(), unit_type);
    !upgrade_name(upgrade).is_empty()
}

pub(crate) fn sbt_text_upgrade_name(call: &mut FormCallHead, class: i64) {
    let uc = r::uc_at(class as usize);
    let unit_type = r::uc(uc).mUnitType as u32;
    let upgrade = r::player_upgrade(es_direct::current_player(), unit_type);
    let name = upgrade_name(upgrade);
    call.text.assign_bytes(&name);
}

// ================================================================================================
// Batch 4: sbt_hot_key_name, UIManager (um_*, ct_*), MiniMap (mm_*), UI thread (ug_*, uim_*, ui_*,
// misc window/world/rasterizer/music/intro shims)
// ================================================================================================

/// `reinterpret_cast<UIHotKey*>(hk)->GetHotKeyName(reinterpret_cast<EEUIFMGFormCall*>(rec)->mText)`.
pub(crate) fn sbt_hot_key_name(rec: &mut FormCallHead, hk: usize) {
    let name = crate::screens::hotkeyobj::display_name(HotKey(hk));
    rec.text.assign_bytes(&name);
}

/// `EEUIManager::SetMusicVolume(!mMusicEnabled ? 0.0f : mMusicVolume)`.
pub(crate) fn um_music() {
    let s = r::settings();
    super::scr_direct::rc_ui_music_volume(if s.mMusicEnabled { s.mMusicVolume } else { 0.0 });
}

/// Install the gameplay form before loading the hotkeys it receives.
pub(crate) fn um_load_database(_manager: usize) {
    use crate::gamecpp::db_text;
    use crate::screens::ui_manager_calls::{database, EE_SCREENS_UMC_FORM_MAIN_GAME};
    database::load(
        db_text::find_in_data_path,
        |table, handle| {
            let mut file = ee_base::fs::CppFile(ptr(handle));
            match table {
                database::Table::Hud => match database::hud_layout(&mut file, EE_SCREENS_UMC_FORM_MAIN_GAME) {
                    Ok(Some(layout)) => {
                        super::ui_make::new_hud(layout);
                        0
                    }
                    Ok(None) => 0,
                    Err(status) => status,
                },
                database::Table::Hotkeys => {
                    crate::screens::game_event::shortcuts::load(&mut file);
                    0
                }
            }
        },
        db_text::file_delete,
        |line, expression| ee_base::error::verify_bytes(b"User Interface.cpp", line, expression),
    );
}

pub(crate) fn um_player_name(id: u32, out: EeScreensShimOut) {
    if let Some(name) = crate::screens::hud_direct::resource_string(i64::from(id)) {
        out.0.extend_from_slice(name);
    }
}

/// `gWorld.GetLobbyOptions().mPlayers[slot] = EEGameOptionsPlayer()`.
pub(crate) fn lobby_player_reset(slot: u32) {
    let player = crate::gamecpp::global_objects::opt_slot(r::lobby_options_ptr(), slot);
    *r::opt_player_mut(player) = crate::app::game_options::player_default();
    es_direct::lp_set_name(player, EeScreensShimText::of(&[]));
}

/// Only the HUD and editor have world records.
pub(crate) fn uh_in_game_form() -> bool {
    !super::world_stack::current_form_ptr().is_null()
}

// ---- EEUserInterface.cpp's UI thread game host (ug_*)

/// `gPathManager.Reset()`.
pub(crate) fn ug_path_reset() {
    crate::gamecpp::app_direct::path_manager_call(2);
}

/// `gPhysics->mThread->Post(message, NULL, NULL, true)`.
pub(crate) fn ug_physics_post(message: u64) {
    es_direct::physics_post(message as u32);
}

fn scenario_extension() -> Vec<u8> {
    let mut extension = Vec::new();
    str_direct::scenario_extension(EeScreensShimOut::of(&mut extension));
    extension
}

fn scen_default_name() -> OwnedUString {
    // Preserve the original UString's fixed-capacity append semantics.
    let mut name = OwnedUString::from_bytes(b"ScenDefault");
    name.append_bytes(&scenario_extension());
    name
}

/// `SaveGame(UString("ScenDefault") + gScenarioExtension, TMGetTime(), true, UString("data\\Scenarios\\"))`.
pub(crate) fn ug_save_scenario() -> i64 {
    let name = scen_default_name();
    persist_save::ee_gamecpp_ps_save_game(name.bytes(), ee_base::time::ee_time_get() as u32, true, b"data\\Scenarios\\")
        as i64
}

/// `gUIManager->DisplayMessage(gLoadSaveErrorMessage, true, NULL, NULL, true)`.
pub(crate) fn ug_save_error() {
    let message = wstr::bytes(persist_save::error_message());
    crate::gamecpp::server_direct::display_message(&message, false, true);
}

/// `reinterpret_cast<FSFile*>(file)->GetFile().GetLength()`.
pub(crate) fn ug_file_name_length(file: usize) -> u64 {
    CppFile(file as *mut c_void).as_file().as_spec().file.length() as u64
}

/// `reinterpret_cast<FSFile*>(file)->GetFile().Find(gScenarioExtension, 0)`.
pub(crate) fn ug_file_scenario_at(file: usize) -> u64 {
    let file = CppFile(file as *mut c_void);
    let name = file.as_file().as_spec().file.as_record().expect("live file name");
    ee_base::ustring::find(name.text_bytes(), &scenario_extension(), 0) as u64
}

/// `gDataPreLoading->PostLoadGame(a, b)`.
pub(crate) fn ug_post_load(a: bool, b: bool) {
    crate::preload::post(0x402, usize::from(a), usize::from(b));
}

/// `gPlatSimRun`.
pub(crate) fn ug_sim_run() -> bool {
    ee_base::plat_core::sim::gPlatSimRun.get() != 0
}

/// `EELoadSavedGameFile(UString("ScenDefault") + gScenarioExtension, true, true, UString("data\\Scenarios\\"), 0)`.
pub(crate) fn ug_load_scendefault() -> i64 {
    let name = scen_default_name();
    persist_save::ee_gamecpp_ps_load_from_directory(name.bytes(), true, true, b"data\\Scenarios\\", false) as i64
}

// ---- EEUserInterface.cpp's UI thread message host (uim_*)

/// `gDataPreLoading->PostLoadGame(false, false)`.
pub(crate) fn uim_post_load_game() {
    ug_post_load(false, false);
}

use crate::gamecpp::render_to::ScreenCapture;

pub(crate) fn uim_capture_event(capture: usize) -> bool {
    ScreenCapture::prepare(capture)
}

pub(crate) fn uim_capture_wait(capture: usize) {
    ScreenCapture::wait(capture);
}

pub(crate) fn uim_capture_event_free(capture: usize) {
    ScreenCapture::release_event(capture);
}

pub(crate) fn uim_capture_width(capture: usize) -> i64 {
    ScreenCapture::get(capture).map_or(-1, |request| request.width as i64)
}

pub(crate) fn uim_capture_surface_release(capture: usize) {
    ScreenCapture::release_surface(capture);
}

/// `ESVerify(__FILE__, line, "TSScheduler::CreateEvent(theCapture->mCaptureComplete) == keseOK")`.
pub(crate) fn uim_verify(line: u32) {
    ee_base::error::verify(
        "C:\\EEX\\Empire Earth\\User Interface Thread\\EEUserInterface.cpp",
        line,
        "TSScheduler::CreateEvent(theCapture->mCaptureComplete) == keseOK",
    );
}

/// `((EEUIFMainGame*)main)->DisplayChat(colour, name, text, time, kind)`.
pub(crate) fn uim_chat_show(main: usize, entry: usize) {
    if main == 0 || entry == 0 {
        return;
    }
    let Some(line) = crate::screens::chat_log_ffi::entry(entry) else { return };
    let name = String::from_utf8_lossy(&line.name).into_owned();
    let text = String::from_utf8_lossy(&line.text).into_owned();
    crate::iced_ui::hud_model::chat::post(name, text, line.colour, line.time);
}

/// `((EEUIFMainGame*)main)->ShowInformation(info)`.
pub(crate) fn uim_show_information(main: usize, info: usize) {
    super::ui14a_direct::with_form_args(
        ptr::<c_void>(main as usize),
        |fc| fc.mMessage = ee_sim::ids::ScenarioMessageId::from_raw(info as u64),
        crate::screens::main_form_ffi::ee_screens_main_form_show_information,
    );
}

/// `gUIManager->GetScenarioEditorForm()->SelectTab(tab, b)`.
pub(crate) fn uim_select_tab(tab: u8, page: i64) {
    if let Ok(index) = usize::try_from(page) {
        crate::screens::editor_form_ffi::select_group(tab.into(), index);
    }
}

// ---- EEUserInterface.cpp's window events & misc shims

/// `gConductor->GetConductor().SetVolume(volume)`.
pub(crate) fn ui_set_music_volume(volume: f32) {
    crate::gamecpp::persist_save::set_volume(true, volume);
}

/// `gConductor->GetConductor().GetVolume()`.
pub(crate) fn conductor_volume() -> f32 {
    crate::gamecpp::persist_save::volume(true)
}

/// `ee_rts_mouse_pointer_post(message, gRasterizer->GetPrimarySurface(gScreenIndex))`.
pub(crate) fn pointer_post_surface(message: u32) {
    let surf = crate::gamecpp::rast::rast().primary_surface();
    crate::rts::mouse_pointer::ee_rts_mouse_pointer_post(message, surf);
}

/// `gRasterizer->GetScreen(index)->Release(gGameWindow)`.
pub(crate) fn rasterizer_release_screen(index: u32) {
    crate::gamecpp::app_direct_ops::release_window_on(index);
}

/// `ESVERIFY_AT(result == keseOK, 252)`.
pub(crate) fn verify_rasterizer_deactivated(result: i32) {
    if result != 0 {
        ee_base::error::verify(
            "C:\\EEX\\Empire Earth\\User Interface Thread\\EEUserInterface.cpp",
            252,
            "inResult == keseOK",
        );
    }
}

/// `gRasterizer = GERasterizer::GetRasterizer(index)`.
pub(crate) fn rasterizer_select(index: i32) {
    let r = ee_render::ge::rastobj::ee_ge_rast_list(3, core::ptr::null_mut(), index as usize);
    crate::gamecpp::globals::set!(gRasterizer, r);
}

/// `gContinentManager.Clear(gWorld.mMap)`.
pub(crate) fn continents_clear() {
    crate::gamecpp::app_direct::continents_clear(r::g_rts().mMap as usize);
}

/// `gContinentManager.BuildRegions(gWorld.mMap)`.
pub(crate) fn continents_build_regions() {
    crate::gamecpp::app_direct::continents_build_regions(r::g_rts().mMap as usize);
}

/// `gWorld.mGameOptions.mMapType = EEShimText(name)`.
pub(crate) fn world_options_set_map_type(name: EeScreensShimText) {
    let o = r::world_options_ptr(r::g_world());
    str_direct::assign_wide_text(o + crate::gamecpp::global_objects::OPT_MAP_TYPE, name);
}

/// `gWorld.mLobbyOptions.mMapType = UWideString(reinterpret_cast<FSFile*>(file)->GetFile())`.
pub(crate) fn options_map_type_from_file(file: usize) {
    es_direct::lobby_options_map_type_from_spec(file);
}

/// `gMusicManager->Pause()`.
pub(crate) fn music_pause() {
    crate::gamecpp::music_io::request_pause();
}

/// `sci->mMediaStrings = gWorld.mScenarioManager->mMediaStrings` (the 7 media strings).
pub(crate) fn uh_intro_media_copy() {
    let Some(mid) = ee_sim::ids::ScenarioManagerId::from_raw(r::g_fields().mScenarioManager as usize as u64) else {
        return;
    };
    let media =
        ee_sim::scenario::store::with_manager(mid, |mgr| mgr.media_strings.as_array().map(|s| s.bytes().to_vec()));
    if let Some(media) = media {
        copy_intro_media(media);
    }
}

/// `new UIHotKey(group->mOwner, *key)` (Rust-allocated `UIHotKey`).
pub(crate) fn mg_hot_key_copy(group: usize, key: usize) -> usize {
    crate::screens::game_event::shortcuts::copy(mg_owner(group).expose_provenance(), HotKey(key)).0
}

// ---- UI round 20: shims moved out of EEGraphics.cpp --------------------------------------------------------

/// `EEOpenSaveGameFile(name, directory, *spec)` = `gDataPath->FindFile(directory + name, *spec)`.
pub(crate) fn ee_screenscpp_open_save_game_file(
    name: EeScreensShimText,
    directory: EeScreensShimText,
    spec: &mut usize,
) -> i32 {
    let buf = [directory.bytes(), name.bytes()].concat();
    fs_direct::data_find_file(EeScreensShimText::of(&buf), crate::screens::game_cpp::EeScreensShimPtrOut::of(spec))
}

pub(crate) fn open_save_game_file(
    name: EeScreensShimText,
    directory: EeScreensShimText,
    spec: crate::screens::game_cpp::EeScreensShimPtrOut,
) -> i32 {
    ee_screenscpp_open_save_game_file(name, directory, spec.0)
}

// Staged names, the editor's media report and the text screen's list are distinct.
// No list lock may span file I/O or a callback to the simulation.
type NameList = std::sync::Mutex<Vec<Vec<u8>>>;
static EDITOR_SCENARIOS: NameList = NameList::new(Vec::new());
static EDITOR_LINES: NameList = NameList::new(Vec::new());
static TEXT_LIST: NameList = NameList::new(Vec::new());

pub(crate) fn cem_scenarios_clear() {
    EDITOR_SCENARIOS.lock().unwrap().clear();
}
pub(crate) fn cem_scenarios_add(text: EeScreensShimText) {
    crate::campaign::list_push(&mut EDITOR_SCENARIOS.lock().unwrap(), text.bytes());
}
pub(crate) fn cem_set_scenarios() {
    let names = EDITOR_SCENARIOS.lock().unwrap().clone();
    crate::campaign::replace_editor_scenarios(&names);
}
pub(crate) fn cem_lines_clear() {
    EDITOR_LINES.lock().unwrap().clear();
}
pub(crate) fn cem_list() -> u32 {
    let err = str_direct::scratch_handle(S::kScratchCampaignEditorKept);
    // ListScenarioFiles appends, deduplicating against previous entries even if a later file fails.
    let mut lines = std::mem::take(&mut *EDITOR_LINES.lock().unwrap());
    let result = crate::campaign::list_scenario_files(editor_campaign(), &mut lines, err as usize, false, false);
    *EDITOR_LINES.lock().unwrap() = lines;
    result as u32
}
pub(crate) fn cem_scenario_count() -> u32 {
    crate::campaign::scenario_count(editor_campaign()) as u32
}
pub(crate) fn cem_scenario(index: u32, out: EeScreensShimOut) {
    out.0.extend_from_slice(&crate::campaign::scenario_at(editor_campaign(), index as usize));
}
pub(crate) fn cem_line_count() -> u32 {
    EDITOR_LINES.lock().unwrap().len() as u32
}
pub(crate) fn cem_line(index: u32, out: EeScreensShimOut) {
    out.0.extend_from_slice(&EDITOR_LINES.lock().unwrap()[index as usize]);
}

static PDCS_CIVS: std::sync::Mutex<Vec<ee_sim::tech::civ::EeTechCivEntry>> = std::sync::Mutex::new(Vec::new());

pub(crate) fn pdcs_civs_clear() {
    PDCS_CIVS.lock().unwrap().clear();
}
pub(crate) fn pdcs_civs_get() {
    let mut list = PDCS_CIVS.lock().unwrap();
    list.clear();
    for i in 0..ee_sim::tech::civ::ee_tech_civ_civilization_count() {
        list.extend(ee_sim::tech::civ::ee_tech_civ_civilization(i));
    }
}
pub(crate) fn pdcs_civs_count() -> u32 {
    PDCS_CIVS.lock().unwrap().len() as u32
}
pub(crate) fn tt_pdcs_civ_name_id(index: u32) -> u32 {
    PDCS_CIVS.lock().unwrap()[index as usize].mNameID as u32
}
pub(crate) fn tt_pdcs_civ_file(index: u32, out: EeScreensShimOut) {
    let list = PDCS_CIVS.lock().unwrap();
    out.0.extend(list[index as usize].mFileName.iter().copied().take_while(|&c| c != 0).map(|c| c as u8));
}

pub(crate) fn tt_spec_scan_server(spec: usize) {
    let mut file = CppFile(spec as *mut c_void);
    let mut file = file.as_file_mut();
    let stream = file.as_spec_mut();
    if stream.stream.is_null() {
        return;
    }
    let bytes = core::iter::from_fn(|| {
        let mut byte = [0];
        (stream.read_stream_chunk(&mut byte) == 1).then_some(byte[0])
    });
    let fields = super::ui15a_values::server_fields(bytes);
    *slots::SERVER.lock().unwrap() = fields;
}

pub(crate) fn tt_list_clear() {
    TEXT_LIST.lock().unwrap().clear();
}
pub(crate) fn tt_adapters_enumerate() {
    let proto = slots::ADAPTERS_PROTOCOL.get();
    let mut names = Vec::new();
    for adapter in ee_net::net::ffi_protocol::ee_net_pr_enumerate_adapters(proto) {
        crate::campaign::list_push(&mut names, &adapter);
    }
    *TEXT_LIST.lock().unwrap() = names;
}
pub(crate) fn tt_list_count() -> u32 {
    TEXT_LIST.lock().unwrap().len() as u32
}
pub(crate) fn tt_list_item(index: u32, out: EeScreensShimOut) {
    out.0.extend_from_slice(&TEXT_LIST.lock().unwrap()[index as usize]);
}
pub(crate) fn tt_cs_scenarios() {
    let names = crate::campaign::scenarios(es_direct::active_campaign());
    *TEXT_LIST.lock().unwrap() = names;
}
pub(crate) fn tt_cs_progress_completed() {
    let names = {
        let slot = fs_direct::TEXT_PROGRESS.lock().unwrap();
        let progress = slot.as_ref().expect("live campaign progress");
        let mut names = Vec::with_capacity(progress.completed.len());
        for scenario in &progress.completed {
            crate::campaign::list_push(&mut names, scenario);
        }
        names
    };
    *TEXT_LIST.lock().unwrap() = names;
}

pub(crate) fn mg_research_count(unit: usize) -> i64 {
    r::try_with_unit_class(unit, |class| class.research_technologies().len() as i64).unwrap_or(0)
}

pub(crate) fn mg_research_tech(unit: usize, index: i64) -> i64 {
    r::try_with_unit_class(unit, |class| class.research_technologies()[index as usize] as i64)
        .expect("live research unit class")
}
