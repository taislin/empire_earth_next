//! `EEScreens.cpp`'s and `EEUserInterface.cpp`'s one-statement shims answered in Rust (UI round 15, Fork A): the
//! calls of [`Cpp`](crate::screens::game_cpp::Cpp) marked `= ui15a_direct::name` in `game_cpp.rs`. Each was a C++
//! shim whose statement called a Rust export, read or wrote a Rust record or global, or manipulated a Rust-owned
//! toolkit/render/net/file/sim object. The logic over `Cpp` and its tests on the recording fake are unchanged.
//!
//! As the other direct modules do, a NULL object the C++ would have crashed on is the caller's contract.

// (the casts of `long`s are no-ops on Windows and conversions on LP64)
#![allow(clippy::unnecessary_cast)]

use core::ffi::{c_char, c_void};

use super::world_stack::Handle as Cpp;
use ee_base::fs::archive_obj::EeFsArchiveObj;
use ee_base::fs::cppfile::CppFile;
use ee_base::fs::cppobj::ee_fs_arch_find_file;
use ee_base::fs::path_obj::path_find_status;
use ee_base::fs::spec::{ee_fs_spec_assign, EeFsSpec};
use ee_base::input::bindings::CachedBinding;
use ee_base::input::hotkey::{HotKey, HotKeyEvent, ScanCode};
use ee_base::lle_enums::ISMouseEntity;
use ee_base::math::types::{Ge2DPoint, Ge3DPoint, GeTransformation};
use ee_base::ustring::{
    ee_ustring_text, ee_uwstring_assign, ee_uwstring_delete, ee_uwstring_new, ee_uwstring_text, EeUStringObj,
    EeUWideStringObj, OwnedUString,
};
use ee_net::net::ffi_protocol::{ee_net_pr_get, ee_net_pr_reset, ee_net_pr_send_single};
use ee_net::net::ffi_server::{ee_net_sv_protocol, ee_net_sv_server, ee_net_sv_xfer_file_to_client};
use ee_render::ge::rastobj::{ee_ge_rast_screen, EeGeRasterizer};
use ee_render::ge::texobj::EeGeTextureManager;
use ee_render::geval::viewport::GeViewport;
use ee_sim::units::group_obj::EeUnitsGroup;
use ee_sim::units::player_civ::{ee_civ_upgrades_clear, EeGameCivFields};

use crate::gamecpp::global_objects::{self as gobj, GameOptionsM};
use crate::gamecpp::globals::get;
use crate::gamecpp::map::tile_height;
use crate::gamecpp::{cheats, net, options, persist_parts, persist_save, records as r, server_direct, startup, wstr};
use crate::preload_media::{ee_preload_sound_load_media, EeGameSound};
use crate::screens::es_direct;
use crate::screens::form_managers::{EeScreensCampaignForm, EeScreensSciForm};
use crate::screens::fs_direct;
use crate::screens::game_actions::{EE_SCREENS_GA_PAUSE, EE_SCREENS_GA_PLAYER_EVENT};
use crate::screens::game_cpp::{EeScreensShimLongOut, EeScreensShimOut, EeScreensShimText, EeScreensShimULongOut};
use crate::screens::hud_direct::FormCallHead;
use crate::screens::hud_fields::EeScreensManagerCallObjects;
use crate::screens::main_form_ffi;
use crate::screens::main_form_fields::EeScreensMainFormObjects as MfO;
use crate::screens::main_group::EE_SCREENS_MGR_DO_SELECTED_UNIT;
use crate::screens::main_group_ffi::ee_screens_main_group_member;
use crate::screens::scratch::{ee_screens_scratch, EeScreensScratch as S};
use crate::screens::str_direct;
use crate::screens::uit_direct::{rec, with_rec, Rec};

/// cbindgen:ignore
mod sys {

    pub(crate) use crate::campaign_host::ee_campaign_vec_op;
    pub(crate) use crate::gamecpp::editor_actions_host::sea_new as ee_screenscpp_sea_new;
    pub(crate) use crate::rts::units::ffi::ee_rts_player_unit;
    pub(crate) use ee_render::gx::ffi::gx_game_size;
    pub(crate) use ee_sim::units::ghost_body::game::ee_units_ghost_body;
    pub(crate) use ee_sim::units::ghost_make::game::ee_units_ghost_build_walls;
    pub(crate) use ee_sim::units::ghost_make::game::ee_units_ghost_create;
    pub(crate) use ee_sim::units::player_econ::game::ee_units_player_virtual;
    pub(crate) use ee_sim::units::uc_rest::game::ee_units_uc_rest_f;
    pub(crate) use ee_sim::units::ucb_gate::game::ee_units_ucb_gate;
    pub(crate) use ee_sim::units::ucp_people::game::ee_units_ucp_can_convert;
    pub(crate) use ee_sim::units::uu_ffi::ee_units_uu_pick_wall_pieces;
    pub(crate) use ee_sim::units::uu_fill::game::ee_units_lf_can_heal;
}

/// `EEScratch<T>(slot)` of a plain type (zeros until written).
fn plain<T>(slot: S) -> *mut T {
    crate::screens::scratch::plain_slot(slot)
}

/// `EEScratch<T*>(slot)` read as an address.
fn ptr_slot(slot: S) -> usize {
    crate::screens::scratch::slot_get(slot)
}

#[inline]
fn ptr<T>(h: usize) -> *mut T {
    core::ptr::with_exposed_provenance_mut(h)
}

#[inline]
fn cptr<T>(h: usize) -> *const T {
    core::ptr::with_exposed_provenance(h)
}

/// `gUserInterface->Post(message, p1, p2)`.
fn ui_post(message: u32, p1: usize, p2: usize) {
    let ui = get!(gUserInterface) as *const _;
    // SAFETY: the live UI object
    unsafe {
        crate::screens::ui_objects_ffi::ee_screens_ui_post(
            ui,
            message,
            ptr::<c_void>(p1 as usize),
            ptr::<c_void>(p2 as usize),
        );
    }
}

/// A shim's text slice (empty for NULL/len 0).
fn shim_bytes(t: EeScreensShimText<'_>) -> &[u8] {
    t.bytes()
}

/// `gViewport` (`gU4E8F08`): the main 3D viewport's center.
fn viewport_center() -> Ge2DPoint {
    let vp = core::ptr::addr_of!(gobj::gViewport) as *const GeViewport;
    // SAFETY: `gViewport` is static process storage holding a `GeViewport`
    unsafe { Ge2DPoint { x: (*vp).x_center, y: (*vp).y_center } }
}

/// `gRasterizer->mRust` from a C++ `GERasterizer*`.
fn rast_rust(r: usize) -> *mut EeGeRasterizer {
    // SAFETY: `GERasterizer` begins with `mRust` (`GERasterizer.h` static_assert)
    unsafe { *(r as *const *mut EeGeRasterizer) }
}

use crate::campaign_host::editor_campaign;

// ---- hot keys (EEScreens.cpp)

/// `ee_gamecpp_mx_location_at(gWorld.mMap, (gU4E8F08.GetXCenter(), GetYCenter()), kScratchHotKeyTarget, true) != NULL`.
pub(crate) fn hk_location_at() -> bool {
    let center = viewport_center();
    let map = r::world_rts(r::g_world()).mMap.cast();
    let out = plain::<Ge3DPoint>(S::kScratchHotKeyTarget);
    !crate::gamecpp::map_more::ee_gamecpp_mx_location_at(map, &center, out, true).is_null()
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
    let [path, _] = super::scratch::slot_get::<[usize; 2]>(S::kScratchCampaignEditorPaths);
    let mut joined = Vec::new();
    es_direct::cem_name(EeScreensShimOut::of(&mut joined));
    str_direct::campaign_extension(EeScreensShimOut::of(&mut joined));
    let name = OwnedUString::from_bytes(&joined);
    let out = plain::<*mut EeFsSpec>(S::kScratchCampaignEditorSpec);
    // SAFETY: live path, temporary string, scratch spec pointer slot
    unsafe { path_find_status(path as *mut c_void, &name.0, out) as i64 }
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
    let out = plain::<*mut c_void>(S::kScratchCampaignEditorFile);
    // SAFETY: live archive (`FSArchive` is an `EeFsArchiveObj`), temporary string, scratch file pointer slot
    unsafe { ee_fs_arch_find_file(archive as *mut EeFsArchiveObj, &name.0, out) as i64 }
}

/// `delete EEScratch<FSMemoryFile*>(kScratchCampaignEditorFile)`.
pub(crate) fn cem_file_delete() {
    fs_direct::spec_delete(ptr_slot(S::kScratchCampaignEditorFile));
}

// ---- sounds (EEScreens.cpp)

/// `EESoundObject::Get(id)`.
pub(crate) fn sound_object(id: u32) -> usize {
    ee_data::db_tables::sounds().at(id as usize) as usize
}

/// `sound->LoadMedia()`.
pub(crate) fn sound_load_media(sound: usize) {
    // SAFETY: live `EESoundObject` (`EeGameSound`)
    unsafe { ee_preload_sound_load_media(ptr::<c_void>(sound as usize)) };
}

/// `gSoundManager->Play(sound->GetSampleID(), 1.0f, 0.0f, 1.0f, false, NULL)`.
pub(crate) fn sound_play(sound: usize) {
    let sm = get!(gSoundManager) as usize;
    // SAFETY: live `EESoundObject` (`EeGameSound`)
    let sample = unsafe { (*(sound as *const EeGameSound)).members.mSampleID as u32 };
    ee_audio::sound::managerobj::ee_sound_manager_play(sm, sample, 1.0, 0.0, 1.0, false);
}

/// `EESoundObject::Get(kSoundHotKeyAlarm)`.
pub(crate) fn sound_hot_key_alarm() -> usize {
    sound_object(ee_sim::game_ids::EESoundID::kSoundHotKeyAlarm as u32)
}

// ---- civilization builder scratch (`EEScratch<EECivilization>(kScratchCivilization)`)

unsafe fn make_civ(at: *mut c_void) {
    crate::civilization::ee_gamecpp_civ_init(at);
}

fn civ_slot() -> *mut EeGameCivFields {
    // SAFETY: `EECivilization` derives solely from `EeGameCivFields`
    unsafe {
        ee_screens_scratch(
            S::kScratchCivilization,
            core::mem::size_of::<EeGameCivFields>(),
            core::mem::align_of::<EeGameCivFields>(),
            Some(make_civ),
        ) as *mut EeGameCivFields
    }
}

pub(crate) fn civ_clear_upgrades() {
    // SAFETY: live scratch civilization
    unsafe { ee_civ_upgrades_clear(&mut (*civ_slot()).mPurchasedUpgrades) };
}

pub(crate) fn civ_reset_points() {
    // SAFETY: live scratch civilization
    unsafe {
        let c = &mut *civ_slot();
        c.mAvailablePoints = c.mMaxPoints;
    }
}

pub(crate) fn civ_set_points_and_max(points: i32) {
    // SAFETY: live scratch civilization
    unsafe {
        let c = &mut *civ_slot();
        c.mMaxPoints = points as u32;
        c.mAvailablePoints = points as u32;
    }
}

pub(crate) fn open_civ_builder() {
    ui_post(0x420, civ_slot() as usize, 0);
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
    let c = str_direct::shim_c_text(file);
    let mut s = OwnedUString::with_capacity(0);
    s.assign_bytes(&c);
    // SAFETY: the temporary UString lives through the call and the caller supplies writable outputs.
    unsafe {
        startup::ee_gamecpp_startup_load_sound(core::ptr::from_ref(&s.0).cast(), 0x31, sample.0, id.0, 0);
    }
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
    // SAFETY: `form` is a live Rust-allocated `UIForm*`
    unsafe {
        crate::screens::ui_make::drop_form(ptr::<c_void>(form as usize));
    }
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

#[repr(C)]
struct GaActionStrings {
    action: crate::screens::actions::RustAction,
    point: Ge2DPoint,
    edges: ee_base::math::types::GeRectangle,
    poll: ee_base::time::EeTimePoll,
    text: EeUWideStringObj,
    player_name: EeUWideStringObj,
    game_name: EeUWideStringObj,
    file_name: EeUStringObj,
    description: EeUStringObj,
}

/// `static_cast<EEAction*>(new EEABootClientFromCanceledGame(id, true))`.
pub(crate) fn boot_client_new(id: i32) -> usize {
    // SAFETY: plain C++ maker for `EEARust(EE_SCREENS_GA_BOOT)`
    unsafe {
        let act = crate::gamecpp::game_actions_cpp_host::ga_new(crate::screens::game_actions::EE_SCREENS_GA_BOOT)
            as *mut GaActionStrings;
        (*act).action.ga.mStringID = id;
        (*act).action.ga.mNoPop = true;
        act as usize
    }
}

/// `static_cast<EEAction*>(new EEABootClientFromCanceledGame(IDS_HOST_OF_THIS_GAME_HAS_GONE))`.
pub(crate) fn boot_client_host_gone_new() -> usize {
    // SAFETY: plain C++ maker for `EEARust(EE_SCREENS_GA_BOOT)`
    unsafe {
        let act = crate::gamecpp::game_actions_cpp_host::ga_new(crate::screens::game_actions::EE_SCREENS_GA_BOOT)
            as *mut GaActionStrings;
        (*act).action.ga.mStringID = ee_base::string_ids::IDS_HOST_OF_THIS_GAME_HAS_GONE as i32;
        (*act).action.ga.mNoPop = false;
        act as usize
    }
}

/// `EEScratch<UIForm*>(kScratchSaveObject) = new EEASaveGame(name, true, description)`.
pub(crate) fn tp_save_action(name: EeScreensShimText, description: EeScreensShimText) {
    // SAFETY: plain C++ maker for `EEARust(EE_SCREENS_GA_SAVE_GAME)` and live shim texts
    unsafe {
        let act = crate::gamecpp::game_actions_cpp_host::ga_new(crate::screens::game_actions::EE_SCREENS_GA_SAVE_GAME)
            as *mut GaActionStrings;
        (*act).action.ga.mFlag = true;
        ee_base::ustring::ee_ustring_copy_text(
            (*act).file_name.rec,
            name.bytes().as_ptr().cast(),
            0,
            name.bytes().len() as u32,
            0,
            true,
        );
        ee_base::ustring::ee_ustring_copy_text(
            (*act).description.rec,
            description.bytes().as_ptr().cast(),
            0,
            description.bytes().len() as u32,
            0,
            true,
        );
        *plain::<usize>(S::kScratchSaveObject) = act as usize;
    }
}

static MF_TILES: std::sync::Mutex<Vec<[i32; 2]>> = std::sync::Mutex::new(Vec::new());

pub(crate) fn mf_tiles_clear() {
    MF_TILES.lock().unwrap_or_else(|e| e.into_inner()).clear();
}

pub(crate) fn mf_tiles_add() {
    let tile = super::scratch::slot_get::<[i32; 2]>(S::kScratchMFTile);
    MF_TILES.lock().unwrap_or_else(|e| e.into_inner()).push(tile);
}

pub(crate) fn mf_preview_wall_call(rec: usize) {
    // SAFETY: `fc(rec).o.mWall` is a live `EeScreensBuildWallFields*`
    unsafe {
        let wall = &*(fc(rec).o.mWall as *const crate::screens::mouse_modes::EeScreensBuildWallFields);
        let tiles = MF_TILES.lock().unwrap_or_else(|e| e.into_inner());
        preview_wall_rust(&tiles, wall.technology as i32, wall.player as i32);
    }
}

pub(crate) fn mf_preview_wall_form(rec: usize) {
    let wall = &mf_objects(fc(rec).o.mForm).mBuildWall;
    let tiles = MF_TILES.lock().unwrap_or_else(|e| e.into_inner());
    preview_wall_rust(&tiles, wall.technology as i32, wall.player as i32);
}

/// Copies the seven `UWideString`s of `EESMMediaStrings` from `src` into the scenario intro manager's `mMediaStrings`.
pub(crate) fn copy_intro_media(src: *const [EeUWideStringObj; 7]) {
    let dst = crate::screens::sci_calls::ffi::ee_screens_sci_get() as *mut EeScreensSciForm;
    // SAFETY: live scenario intro manager and live source media strings
    unsafe {
        for i in 0..7 {
            ee_uwstring_assign((*dst).mMediaStrings[i].rec, (*src)[i].rec);
        }
    }
}

/// `sci->mMediaStrings = header->mMediaStrings`.
pub(crate) fn intro_media_from_header(header: usize) {
    copy_intro_media(persist_parts::hdr_media(header) as *const [EeUWideStringObj; 7]);
}

/// `gCheatCodes->ParseCheatCode(EEShimText(text), *code, *parameter)`.
pub(crate) fn parse_cheat(text: EeScreensShimText, code: EeScreensShimLongOut, parameter: EeScreensShimLongOut) {
    let c = str_direct::shim_c_text(text);
    // SAFETY: live cheats table, C string, caller's out longs
    unsafe { cheats::ee_gamecpp_cheats_parse(cheats::game_cheats(), c.as_ptr().cast::<c_char>(), code.0, parameter.0) };
}

/// `gUserInterface->PostLoadSavedGame(*spec)`.
pub(crate) fn post_load_saved_game(spec: usize) {
    let copy = ee_base::fs::path_obj::spec_object_new();
    // SAFETY: fresh C++ `FSFileSpec` and caller's live spec
    unsafe { ee_fs_spec_assign(copy, spec as *const EeFsSpec) };
    ui_post(0x408, copy as usize, 0);
}

/// `gUserInterface->PostLoadSavedGame(EEScreensScenario())`.
pub(crate) fn rc_si_post_load() {
    post_load_saved_game(fs_direct::spec_slot(S::kScratchScenario) as usize);
}

/// `EECampaignOf(EECampaignForm()).Load(EEShimText(file), kScratchCampaignError, false)`.
pub(crate) fn campaign_load(file: EeScreensShimText) -> bool {
    let m = crate::campaign::ee_campaign_form_manager() as *const EeScreensCampaignForm;
    let c = str_direct::shim_c_text(file);
    let err = str_direct::scratch_handle(S::kScratchCampaignError).cast();
    // SAFETY: live campaign manager, C string, live scratch error handle
    unsafe { crate::campaign::ee_campaign_load((*m).mCampaign, c.as_ptr().cast::<c_char>(), err, false) }
}

/// `gCommunications->ProcessLocalUserInput(EENewNEMRecord(kNetMessageClientConnectionRequest, {false, gBinaryChecksum}, {gGameVersion, EEShimText(name)}), kSlotNone)`.
pub(crate) fn send_connection_request(name: EeScreensShimText) {
    let values = [0u32, get!(gBinaryChecksum)];
    let m = crate::lle::nemsg::make_fixed(
        ee_net::msgid::NEMessageID::kNetMessageClientConnectionRequest as u8,
        values.as_ptr(),
        values.len(),
    );
    wstr::assign(server_direct::record_string(m, 1), &server_direct::game_version());
    let bytes = shim_bytes(name);
    let cut = &bytes[..bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len())];
    wstr::assign(server_direct::record_string(m, 2), cut);
    es_direct::send_local(ptr::<c_void>(m as usize));
}

/// `EEScratch<NEProtocol*>(kScratchPgsProtocol)->SendSingle(EEShimString(host), port, payload.ptr, payload.len)`.
pub(crate) fn pgs_send(host: EeScreensShimText, port: u32, payload: EeScreensShimText) {
    let proto = ptr_slot(S::kScratchPgsProtocol) as usize;
    let h = str_direct::shim_c_text(host);
    // SAFETY: payload bytes valid for payload.len
    let data = payload.bytes();
    ee_net_pr_send_single(proto, &h[..h.len().saturating_sub(1)], port as u16, data);
}

fn load_protocol(slot: S) {
    let mut proto = 0usize;
    if ee_net_pr_get(0, &mut proto) == 0 {
        // SAFETY: plain pointer scratch slot
        unsafe { *plain::<usize>(slot) = proto };
    }
}

pub(crate) fn protocol_load() {
    load_protocol(S::kScratchShimProtocol);
}

pub(crate) fn sc_pgs_protocol() {
    load_protocol(S::kScratchPgsProtocol);
}

pub(crate) fn tt_adapters_protocol() {
    load_protocol(S::kScratchAdaptersProtocol);
}

/// `ee_gamecpp_world_move_to_slot(0xfe, gWorld.GetCurrentPlayer()->GetSlot(), 1, &protocol->GetLocalAddress(gNetworkAdapter))`.
pub(crate) fn world_move_player_to_editor() {
    let p = es_direct::current_player() as u64;
    // SAFETY: live current player
    let slot = unsafe { (*ee_sim::world::player_fields::rts_of(p)).mSlot };
    let addr = server_direct::local_address(ptr_slot(S::kScratchShimProtocol));
    crate::gamecpp::world::ee_gamecpp_world_move_to_slot(0xfe, slot, 1, ptr::<c_void>(addr as usize));
}

/// `TMGetTimeOfDay(*inTime)`.
pub(crate) fn time_of_day(time: usize) {
    // SAFETY: caller's live `TMTime` (`EeTimeOfDay`)
    unsafe { ee_base::time::ee_time_of_day(time as *mut ee_base::time::EeTimeOfDay) };
}

/// `ee_screens_main_group_member(gUIManager->GetMainGameForm()->mMainGroup, EE_SCREENS_MGR_DO_SELECTED_UNIT, NULL, 0)`.
pub(crate) fn main_group_selected_unit() -> usize {
    let mg = with_rec!(r::ui_manager().mMainGameForm as usize, MainFormObjects, MfO, |o| o.mMainGroup);
    ee_screens_main_group_member(mg.cast(), EE_SCREENS_MGR_DO_SELECTED_UNIT, core::ptr::null_mut(), 0) as usize
}

/// `ee_units_group_set_formation(gWorld.mPlayers[gWorld.mCurrentPlayer]->mSelectedGroup, formation)`.
pub(crate) fn selected_group_set_formation(formation: usize) {
    let g = crate::gamecpp::message::selected_group(es_direct::current_player() as _) as usize;
    let group = rec::<EeUnitsGroup>(g, Rec::SelectedGroup);
    // SAFETY: live selected group and formation
    ee_sim::units::group_host::ee_units_group_set_formation(group, ptr::<c_void>(formation as usize));
}

// ---- lobby options scratch (`kScratchLobbyCopy`, `kScratchLLOptions`, `kScratchLLCurrent`)

unsafe fn make_options(at: *mut c_void) {
    options::construct_in_place(at as usize);
}

fn options_slot(slot: S) -> usize {
    // SAFETY: `GameOptionsM` matches `EEGameOptions` (verified by `global_objects.rs` / `persist_parts.rs`)
    unsafe {
        ee_screens_scratch(
            slot,
            core::mem::size_of::<GameOptionsM>(),
            core::mem::align_of::<GameOptionsM>(),
            Some(make_options),
        ) as usize
    }
}

/// `EEScratch<EEGameOptions*>(kScratchLobbyCopy) = new EEGameOptions`.
pub(crate) fn lobby_copy_new() {
    let p = Box::into_raw(Box::new(core::mem::MaybeUninit::<GameOptionsM>::zeroed())) as usize;
    options::construct_in_place(p);
    // SAFETY: plain pointer slot
    unsafe { *plain::<usize>(S::kScratchLobbyCopy) = p };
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

pub(crate) fn ll_open_lobby(file: EeScreensShimText, directory: EeScreensShimText) -> i64 {
    // SAFETY: texts live for the call; scratch slot receives the spec
    unsafe { ee_screenscpp_open_save_game_file(file, directory, plain::<usize>(S::kScratchLobbyFile)) as i64 }
}

pub(crate) fn ll_open_check(file: EeScreensShimText, directory: EeScreensShimText) -> i64 {
    // SAFETY: texts live for the call; scratch slot receives the spec
    unsafe { ee_screenscpp_open_save_game_file(file, directory, plain::<usize>(S::kScratchLLCheck)) as i64 }
}

pub(crate) fn ll_options_from_header(header: usize) {
    options::ee_gamecpp_options_assign(
        options_slot(S::kScratchLLOptions) as *mut c_void,
        persist_parts::hdr_options(header) as *const c_void,
    );
}

fn header_max_players(header: usize) -> i32 {
    persist_parts::hdr_mut(header).mNumPlayers.wrapping_sub(1) as i32
}

pub(crate) fn ll_check_start(header: usize) -> bool {
    persist_save::ee_gamecpp_ps_check_saved_options(
        options_slot(S::kScratchLLOptions) as *mut c_void,
        r::lobby_options_ptr() as *mut c_void,
        true,
        header_max_players(header),
    )
}

pub(crate) fn ll_current_from_game() {
    options::ee_gamecpp_options_assign(
        options_slot(S::kScratchLLCurrent) as *mut c_void,
        r::lobby_options_ptr() as *const c_void,
    );
}

pub(crate) fn ll_current_load_type(load_type: u32) {
    // SAFETY: live scratch options (`EeAppOptionsFields` is its base)
    unsafe {
        (*(options_slot(S::kScratchLLCurrent) as *mut crate::app::game_options::EeAppOptionsFields)).mLoadType =
            load_type as u32;
    }
}

pub(crate) fn ll_check_load(header: usize) -> bool {
    persist_save::ee_gamecpp_ps_check_saved_options(
        options_slot(S::kScratchLLOptions) as *mut c_void,
        options_slot(S::kScratchLLCurrent) as *mut c_void,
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
    // SAFETY: caller's out pointers
    unsafe { sys::gx_game_size(percent as u32, windowed, width.0, height.0) };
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
    let unit = ptr_slot(S::kScratchDsuUnit);
    let class = crate::gamecpp::records::unit_complex_class(unit);
    // SAFETY: live class links, graphic object model, and debug sound scratch slot
    unsafe {
        let model = (*(class as *const ee_sim::world::UnitClass))
            .links
            .mModel
            .as_ptr()
            .cast::<crate::preload_media::EeGameGraphicObject>();
        let sound = if second { (*model).mSounds2[index] } else { (*model).mSounds1[index] } as usize;
        *plain::<usize>(S::kScratchDebugSound) = sound;
    }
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
    let sound = ptr_slot(S::kScratchDebugSound) as *mut EeGameSound;
    // SAFETY: live `EESoundObject` (`EeGameSound`)
    unsafe { (*sound).fields.mVolume = volume };
}

/// `EECampaignOf(kScratchPgsCampaign).Load(kScratchPgsFileName, kScratchPgsError, false)`.
pub(crate) fn tp_pgs_campaign_load() -> u32 {
    let m = ptr_slot(S::kScratchPgsCampaign) as *const EeScreensCampaignForm;
    let file_w = str_direct::scratch(S::kScratchPgsFileName);
    let err = str_direct::scratch_handle(S::kScratchPgsError).cast();
    // SAFETY: live campaign manager, live filename string, live error handle
    unsafe { crate::campaign::ee_campaign_load((*m).mCampaign, ee_uwstring_text(file_w), err, false) as u32 }
}

/// `kScratchTextProgress->Load(UWideString("default"), EECampaignForm()->mCampaignName, EECampaignForm()->mChecksum, false)`.
pub(crate) fn tt_cs_progress_load() -> i64 {
    let prog_cxx = ptr_slot(S::kScratchTextProgress) as *const *mut crate::campaign::EeCampaignProgress;
    let cfm = crate::campaign::ee_campaign_form_manager() as *const EeScreensCampaignForm;
    // SAFETY: live `EECampaignProgress` (first member `mRust`) and live campaign form manager
    unsafe {
        let name = ee_uwstring_text((*cfm).mCampaignName.rec);
        crate::campaign::ee_campaign_progress_load(*prog_cxx, c"default".as_ptr(), name, (*cfm).mChecksum, false) as i64
    }
}

/// `EEShimOut(out, UWideString(EECPAIText(ai->name, ai->name_len).c_str()))`.
pub(crate) fn tt_engine_ai_name(ai: usize, out: EeScreensShimOut) {
    // SAFETY: caller's live `EeCpAiEntry`
    let e = unsafe { &*(ai as *const crate::cp_engine::EeCpAiEntry) };
    let bytes = if e.name.is_null() || e.name_len == 0 {
        &[][..]
    } else {
        // SAFETY: `name` holds `name_len` bytes
        unsafe { core::slice::from_raw_parts(e.name, e.name_len) }
    };
    let mut z: Vec<u8> = bytes.iter().copied().take_while(|&b| b != 0).collect();
    z.push(0);
    str_direct::out_wide_of_text(out, z.as_ptr().cast::<c_char>());
}

#[repr(C)]
struct ManagerCallHead {
    o: EeScreensManagerCallObjects,
    names: [EeUWideStringObj; 2],
}

/// `manager->StartScenarioEditor()`.
pub(crate) fn rc_start_editor(manager: usize) {
    let wide = || EeUWideStringObj { rec: ee_uwstring_new() };
    let mut call = ManagerCallHead {
        o: EeScreensManagerCallObjects { mManager: ptr::<c_void>(manager as usize) },
        names: [wide(), wide()],
    };
    crate::screens::ui_manager_ffi::ee_screens_ui_manager_start_editor(core::ptr::from_mut(&mut call).cast());
    // SAFETY: temporary strings made above
    unsafe {
        ee_uwstring_delete(call.names[0].rec);
        ee_uwstring_delete(call.names[1].rec);
    }
}

// ---- Batch 2: hud_ctl, shell host cases, icon bar, shell/bars/sf shims

/// `gUserInterface->CloseForm(form)` (`Post(0x419, form)`).
pub(crate) fn ui_close_form(form: Cpp) {
    ui_post(0x419, form as usize, 0);
}

/// `(new EESEARust(kind, NULL, args[0..4]))->Dereference()`.
fn sea_new_and_release(kind: u32, args: [i32; 4]) {
    // SAFETY: C++ action constructor and ref-release
    unsafe {
        let a = sys::ee_screenscpp_sea_new(kind, core::ptr::null_mut(), args.as_ptr());
        crate::screens::obj_direct::ref_release(a as usize);
    }
}

/// `EEARust`'s `mPoint` and `mEdges` immediately follow `EeScreensGaFields` (`EEUserInterface.cpp` static_assert).
#[repr(C)]
struct GaTail {
    point: Ge2DPoint,
    edges: ee_base::math::types::GeRectangle,
}

fn with_scroll_edges<R>(action: usize, read: impl FnOnce(&mut ee_base::math::types::GeRectangle) -> R) -> R {
    let base = rec::<crate::screens::game_actions::EeScreensGaFields>(action, Rec::Action) as usize;
    let tail = (base + core::mem::size_of::<crate::screens::game_actions::EeScreensGaFields>()) as *mut GaTail;
    // SAFETY: the UI step keeps the scroll action alive and serializes access to its bounds.
    unsafe { read(&mut (*tail).edges) }
}

/// Live camera bounds in editor coordinate order.
pub(crate) fn editor_scroll_edges() -> [f32; 4] {
    let scroll =
        crate::screens::editor_form_ffi::editor_handle(crate::screens::editor_form::EE_SCREENS_SEFM_EDGE_SCROLL);
    if scroll == 0 {
        return [0.; 4];
    }
    with_scroll_edges(scroll, |e| [e.left, e.top, e.right, e.bottom])
}

/// `EEARust::mEdges = GERectangle(left, top, right, bottom)`.
pub(crate) fn ga_set_edges(action: usize, left: f32, top: f32, right: f32, bottom: f32) {
    with_scroll_edges(action, |edges| *edges = ee_base::math::types::GeRectangle { bottom, left, right, top });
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

pub(crate) fn ib_select_these(ids: usize, count: u64) -> usize {
    use crate::gamecpp::mrecord::{new_record, EeGamecppMrValue as V};
    // SAFETY: caller passes `count` valid `i32` unit ids
    let src =
        if count == 0 { &[][..] } else { unsafe { core::slice::from_raw_parts(ids as *const i32, count as usize) } };
    let longs: Vec<i32> = src.iter().map(|&x| x as i32).collect();
    let v = V {
        list: longs.as_ptr().cast(),
        list_count: longs.len(),
        list_element: core::mem::size_of::<i32>(),
        ..V::integer(0)
    };
    new_record(ee_sim::message_ids::EEMessageID::kMessageSelectTheseUnits as u8, &[v])
}

// ---- shell / bars / sf shims

pub(crate) fn shim_tile_height() -> f32 {
    tile_height(ptr_slot(S::kScratchUIShellShimTile))
}

static SHIM_MAP_TILE: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);

pub(crate) fn map_tile_load(x: u32, y: u32) {
    let map = r::world_rts(r::g_world()).mMap as usize;
    let tile = crate::gamecpp::map::map_tile(map, x as i64, y as i64);
    SHIM_MAP_TILE.store(tile, std::sync::atomic::Ordering::Relaxed);
}

pub(crate) fn shim_map_tile_exists() -> bool {
    SHIM_MAP_TILE.load(std::sync::atomic::Ordering::Relaxed) != 0
}

pub(crate) fn shim_map_tile_height() -> f32 {
    tile_height(SHIM_MAP_TILE.load(std::sync::atomic::Ordering::Relaxed))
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
    let loc = r::with_units(|units| {
        let cid = units.get_by_handle(unit as u64).and_then(|u| u.unit.mComplexUnit).expect("live complex unit");
        units.get(cid).expect("live complex unit").physical_model.location
    });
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
    let line = plain::<ee_base::math::types::Ge3DLine>(S::kScratchShLine);
    crate::gamecpp::map::ee_gamecpp_map_screen_line(&p, line);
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
    // SAFETY: live unit class, upgrade table, stats and levels
    unsafe {
        let levels = (*(stats as *const ee_sim::world::UnitClassUpgrade)).levels();
        let gain = ee_sim::units::improve::ee_units_improve_gain_records(
            r::uc(uc),
            r::uc_links(uc).mImprovements.as_ptr().as_ref(),
            r::stats(stats),
            levels,
            level,
            attr,
        );
        format!(" + {gain}")
    }
}

pub(crate) fn begin_improvement(unit: i64, attribute: i32, buy: bool, game: bool) {
    // SAFETY: plain C++ maker for `EEARust(EE_SCREENS_GA_UPGRADE)` and live unit
    unsafe {
        let action =
            crate::gamecpp::game_actions_cpp_host::ga_new(crate::screens::game_actions::EE_SCREENS_GA_UPGRADE) as usize;
        let fields = rec::<crate::screens::game_actions::EeScreensGaFields>(action, Rec::Action);
        crate::screens::game_actions_ffi::ee_screens_ga_upgrade_begin(
            fields,
            core::ptr::with_exposed_provenance_mut::<c_void>(unit as usize),
            attribute,
            buy,
            game,
        );
        crate::screens::obj_direct::ref_release(action);
    }
}

pub(crate) fn rotate_units(act: usize, angle: f32) {
    let sew = with_rec!(act, Action, crate::screens::game_actions::EeScreensGaFields, |r| r.mAction.clone());
    if let Some(sew) = sew {
        crate::screens::editor_whole_ffi::ee_screens_sew_rotate(&sew, angle);
    }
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
    // SAFETY: live unit upgrade's 16 improvement levels
    unsafe { r::upgrade_ptr(stats).as_ref() }.map_or(0, |up| up.levels()[kind as i32 as usize] as i64)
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
    // SAFETY: live unit upgrade
    unsafe { r::upgrade_ptr(stats).as_ref() }.map_or(0, |up| up.total_cost as i64)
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
    // SAFETY: live unit, player, queued improvement table, and scratch string
    unsafe {
        let queued = &mut (*r::pl_fields(player)).mQueued;
        let unit_type = r::uc(uc).mUnitType as u32;
        let kind = ee_sim::units::player::ee_units_queued_op(queued, 2, unit_type, 0) as i32;
        if let Some(name) = ee_sim::units::improve::ee_units_improvement_name(r::uc(stats_uc), kind) {
            ee_base::ustring::ee_uwstring_assign_text(str_direct::scratch(S::kScratchPTName), name.as_ptr().cast());
        }
    }
}

pub(super) fn select_visible_type(lasso: usize, unit: usize, mode: i64) {
    let vp = core::ptr::addr_of!(gobj::gViewport) as *const GeViewport;
    let unit_type = r::uc(r::unit_class(unit)).mUnitType as u32;
    let unit_id = r::rts(unit).mUnitID as i32;
    // SAFETY: live lasso action, viewport rectangle, and unit
    unsafe {
        crate::screens::game_actions_ffi::ee_screens_ga_select_units(
            rec::<crate::screens::game_actions::EeScreensGaFields>(lasso, Rec::Action),
            core::ptr::addr_of!((*vp).view_rectangle).cast(),
            mode as i32 as i32,
            unit_type,
            unit_id,
        );
    }
}

pub(super) fn selection_point(p: Ge2DPoint) {
    crate::gamecpp::utilities::ee_gamecpp_point_unit_or_tile(
        core::ptr::from_ref(&p).cast(),
        plain::<*mut c_void>(S::kScratchShimTile),
        plain::<Ge3DPoint>(S::kScratchUHPoint).cast(),
        false,
    );
}

pub(crate) fn uh_class_name(index: i32, name: EeScreensShimOut) {
    let uc = r::uc_at(index as usize);
    let mname = rec::<EeUStringObj>(uc, Rec::ClassName);
    // SAFETY: live `EEUnitClass::mName` and out buffer
    unsafe {
        let s = ee_ustring_text((*mname).rec);
        if !s.is_null() {
            let bytes = core::ffi::CStr::from_ptr(s).to_bytes();
            name.0.extend_from_slice(bytes);
        }
    }
}

pub(crate) fn uh_point(x: f32, y: f32) -> bool {
    let p = Ge2DPoint { x, y };
    crate::gamecpp::utilities::ee_gamecpp_point_unit_or_tile(
        core::ptr::from_ref(&p).cast(),
        plain::<*mut c_void>(S::kScratchShimTile),
        plain::<Ge3DPoint>(S::kScratchUHPoint).cast(),
        true,
    )
}

fn cursor_read(ctx: usize) -> &'static crate::screens::hud_direct::EeScreensCursorRead {
    // SAFETY: live cursor read context
    unsafe { &*(ctx as *const crate::screens::hud_direct::EeScreensCursorRead) }
}

fn can_attack_class(cx: usize, target_class: usize) -> bool {
    let target = r::uc(target_class);
    let stats = r::stats(ee_sim::ids::StatsHandle::opt_raw(r::un(cx).mStats));
    let own_uc = r::uc(r::unit_class(cx));
    // SAFETY: reading C++ `bool` as raw byte
    let is_flare = unsafe { core::ptr::read_volatile(core::ptr::addr_of!(target.mIsFlare).cast::<u8>()) != 0 };
    stats.mAttack > 0.0
        && !is_flare
        && ee_sim::combat::damage_table::ee_combat_damage_factor(target.mFamily as i32, own_uc.mAmmoType as i32) > 0.0
}

pub(crate) fn cur_t_has_model(ctx: usize) -> bool {
    let gobj = crate::gamecpp::gameops_direct::un_get_model(cursor_read(ctx).target as usize, &[], &[]) as usize
        as *const crate::preload_media::EeGameGraphicObject;
    // SAFETY: live graphic object's `mModel`
    unsafe { (*gobj).mModel.is_some() }
}

pub(crate) fn cur_t_default_point(ctx: usize, point: crate::screens::game_cpp::EeScreensShimF32Out) {
    let gobj = crate::gamecpp::gameops_direct::un_get_model(cursor_read(ctx).target as usize, &[], &[]) as usize
        as *const crate::preload_media::EeGameGraphicObject;
    // SAFETY: the live target owns the graphic object.
    let p = unsafe { (*gobj).mDefaultPoint };
    *point.0 = [p.x, p.y, p.z];
}

pub(crate) fn cur_t_place(ctx: usize, x: f32, y: f32, z: f32, aim: crate::screens::game_cpp::EeScreensShimF32Out) {
    let target = cursor_read(ctx).target as u64;
    let loc = r::with_units(|units| {
        let cid = units.get_by_handle(target).and_then(|u| u.unit.mComplexUnit).expect("live complex unit");
        units.get(cid).expect("live complex unit").physical_model.location
    });
    let p = loc.apply_point(Ge3DPoint { x, y, z });
    *aim.0 = [p.x, p.y, p.z];
}

pub(crate) fn cur_can_gather(ctx: usize, flags: u32) -> bool {
    let cr = cursor_read(ctx);
    let grp = rec::<EeUnitsGroup>(cr.group as usize, Rec::SelectedGroup);
    let target = cr.target as usize;
    let rts = r::rts(target);
    // SAFETY: live selected group and target unit
    {
        let u = ee_sim::units::group_host::ee_units_group_get(grp, 4, flags as u32 as i64) as usize;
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

pub(crate) fn cur_convert(ctx: usize, index: u32) -> bool {
    let cr = cursor_read(ctx);
    let grp = rec::<EeUnitsGroup>(cr.group as usize, Rec::SelectedGroup);
    let target_cx = r::complex_ptr(cr.target as usize);
    let u = ee_sim::units::group_host::ee_units_group_unit(grp, index as i32);
    let mut shielded = super::obj_direct::cur_shielded();
    let result = sys::ee_units_ucp_can_convert(u, target_cx, &mut shielded);
    super::obj_direct::cur_set_shielded(shielded);
    result
}

pub(crate) fn cur_seen(ctx: usize) -> bool {
    let cr = cursor_read(ctx);
    // SAFETY: live target unit and player
    {
        ee_sim::combat::cg_query::ee_units_cgq_is_seen_by(cr.target as usize as u64, cr.player as usize as u64, true)
    }
}

pub(crate) fn cur_can_heal(ctx: usize) -> bool {
    let cr = cursor_read(ctx);
    let target_cx = r::complex_of(cr.target as usize) as u64;
    sys::ee_units_lf_can_heal(cr.first as usize as u64, target_cx) != 0
}

pub(crate) fn cur_sel_can_attack(ctx: usize, index: u32) -> bool {
    let cr = cursor_read(ctx);
    let grp = rec::<EeUnitsGroup>(cr.group as usize, Rec::SelectedGroup);
    // SAFETY: live selected group and target unit
    let u = { ee_sim::units::group_host::ee_units_group_unit(grp, index as i32) as usize };
    let cx = r::complex_of(u);
    let tc = r::unit_class(cr.target as usize);
    can_attack_class(cx, tc)
}

pub(crate) fn cur_cargo_can_attack(ctx: usize, index: u32, cargo: u32) -> bool {
    let cr = cursor_read(ctx);
    let grp = rec::<EeUnitsGroup>(cr.group as usize, Rec::SelectedGroup);
    let u = ee_sim::units::group_host::ee_units_group_unit(grp, index as i32) as usize;
    let cx = r::complex_of(u);
    let cargo_u = r::unit_handle_opt(r::cx(cx).mCargo[cargo as usize]);
    let tc = r::unit_class(cr.target as usize);
    can_attack_class(cargo_u, tc)
}

// ---- Batch 2: MainGame shims (mf_*, mff_*, md_*, mfb_*, gate/mouse/bitmap)

fn fc<'a>(call: usize) -> &'a mut FormCallHead {
    // SAFETY: live `EEUIFMGFormCall`
    unsafe { &mut *(call as *mut FormCallHead) }
}

fn mf_objects<'a>(form: *mut c_void) -> &'a mut MfO {
    // SAFETY: live `EEUIFMainGame`
    unsafe { &mut *rec::<MfO>(form as usize, Rec::MainFormObjects) }
}

pub(crate) fn picked_seen_by_current(call: usize) -> bool {
    let picked = fc(call).o.mPicked as usize as u64;
    let player = es_direct::current_player() as u64;
    // SAFETY: live picked unit and current player
    ee_sim::combat::cg_query::ee_units_cgq_is_seen_by(picked, player, true)
}

pub(crate) fn mf_first_selected(call: usize) -> bool {
    crate::gamecpp::utilities::ee_gamecpp_first_selected_unit(&mut fc(call).o.mFirst)
}

pub(crate) fn first_distance_squared(call: usize, x: f32, y: f32, z: f32) -> f32 {
    let cx = r::complex_ptr(fc(call).o.mFirst as usize);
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
    let events_off = core::mem::offset_of!(ee_sim::world::heads::PlayerHead, events);
    // SAFETY: live current player and its `mEvents`
    unsafe {
        crate::gamecpp::player_hosts::ee_gamecpp_player_add_event(
            (pl + events_off) as *mut c_void,
            ptr::<c_void>(pl as usize),
            x as i32,
            y as i32,
            -10000,
            -10000,
            2,
            kind as i32,
            false,
        );
    }
}

pub(crate) fn cinematic_ending() -> bool {
    ee_sim::ids::ScenarioManagerId::from_raw(r::g_fields().mScenarioManager as usize as u64)
        .and_then(|mid| ee_sim::scenario::store::with_manager(mid, |mgr| mgr.fields.mIsEndingCinematic))
        .unwrap_or(false)
}

pub(crate) fn mf_start_selection(call: usize) {
    crate::screens::ui14a_direct::update_selection(fc(call).o.mForm, true);
}

pub(crate) fn mf_start_command(call: usize) {
    crate::screens::ui14a_direct::update_command(fc(call).o.mForm, true);
}

pub(crate) fn gate_preview(x: f32, y: f32, direction: EeScreensShimLongOut) {
    let p = Ge2DPoint { x, y };
    let out = direction.0;
    sys::ee_units_ghost_body(
        ee_sim::units::ghost_body::EE_UNITS_GHOST_DO_PREVIEW_GATE,
        (0, core::ptr::from_ref(&p) as usize as u64),
        Some(out),
    );
}

pub(crate) fn mf_wall_update(call: usize) {
    let form = fc(call).o.mForm;
    let (x, y) = crate::screens::uit_direct::sh_form_mouse(form);
    let wall: *mut crate::screens::mouse_modes::EeScreensBuildWallFields = &mut mf_objects(form).mBuildWall;
    super::ui14a_direct::with_form_args(
        r::ui_manager().mMainGameForm,
        |o| o.mWall = wall.cast(),
        |c| {
            // SAFETY: live call record and wall placement
            unsafe { main_form_ffi::ee_screens_wall_update(c, wall, x, y) };
        },
    );
}

pub(crate) fn mf_gate_update(call: usize) {
    let form = fc(call).o.mForm;
    let (x, y) = crate::screens::uit_direct::sh_form_mouse(form);
    let gate: *mut crate::screens::mouse_modes::EeScreensBuildGateFields = &mut mf_objects(form).mBuildGate;
    super::ui14a_direct::with_form_args(
        r::ui_manager().mMainGameForm,
        |o| o.mGate = gate.cast(),
        |c| {
            // SAFETY: live call record and gate placement
            unsafe { main_form_ffi::ee_screens_gate_update(c, gate, x, y) };
        },
    );
}

pub(crate) fn mouse_tile(x: EeScreensShimLongOut, y: EeScreensShimLongOut) {
    let pos = r::g_mouse_rts().mPosition;
    crate::gamecpp::utilities::ee_gamecpp_point_tile_xy(
        core::ptr::from_ref(&pos).cast(),
        plain::<*mut c_void>(S::kScratchShimTile),
        x.0,
        y.0,
        true,
    );
}

pub(crate) fn gate_preview_at_mouse(direction: EeScreensShimLongOut) {
    let pos = r::g_mouse_rts().mPosition;
    let out = direction.0;
    sys::ee_units_ghost_body(
        ee_sim::units::ghost_body::EE_UNITS_GHOST_DO_PREVIEW_GATE,
        (0, core::ptr::from_ref(&pos) as usize as u64),
        Some(out),
    );
}

/// Use the player's current upgrade, just like the selection portrait.
pub(crate) fn mf_info_portrait_id(call: usize) -> i64 {
    let unit_type = crate::screens::uit_direct::mf_info_unit_type(call);
    let upgrade = r::player_upgrade(es_direct::current_player(), unit_type);
    let button = r::stats_links(upgrade).mButton;
    if button.is_null() {
        return -1;
    }
    crate::screens::uit_direct::mg_object_id(button.raw())
}

pub(crate) fn mf_info_load_sound(call: usize, sample: EeScreensShimULongOut, length: EeScreensShimULongOut) {
    let mut joined = Vec::from(&b"Sounds\\"[..]);
    if let Some(sound) = ee_sim::ids::ScenarioMessageId::from_raw(fc(call).o.mMessage as usize as u64)
        .and_then(|id| ee_sim::scenario::store::with_message(id, |m| m.mSound.bytes_vec()))
    {
        joined.extend_from_slice(&sound);
    }
    let name = OwnedUString::from_bytes(&joined);
    // SAFETY: temporary `UString` and caller's out pointers
    unsafe {
        startup::ee_gamecpp_startup_load_sound(core::ptr::from_ref(&name.0).cast(), 0x31, sample.0, length.0, 1);
    }
}

pub(crate) fn mf_scroll_set_edges(call: usize, left: f32, top: f32, right: f32, bottom: f32) {
    let scroll = mf_objects(fc(call).o.mForm).mScroll as usize;
    ga_set_edges(scroll, left, top, right, bottom);
}

pub(crate) fn mf_unit_load(call: usize, unit: u32) {
    let pl = es_direct::current_player() as *mut c_void;
    fc(call).o.mUnit = sys::ee_rts_player_unit(pl, unit as u32);
}

pub(crate) fn mf_ghost_of_node(call: usize) {
    let node = fc(call).o.mNode.expect("the form's tech node");
    let unit_class = crate::tech_tree::objects::nd(node).mUnitClass as i64;
    let pl = es_direct::current_player() as *mut c_void;
    // SAFETY: live tech node and current player
    sys::ee_units_ghost_create(unit_class, pl, 0.0, 0);
}

pub(crate) fn mf_ghost_of_calamity(call: usize) {
    let kl = fc(call).o.mCalamity as usize;
    let unit_class = r::kl_mut(kl).mUnitClassIndex as i64;
    let pl = es_direct::current_player() as *mut c_void;
    // SAFETY: live current player
    sys::ee_units_ghost_create(unit_class, pl, 0.0, 0);
}

pub(crate) fn mf_fps(_call: usize) -> f32 {
    let scr = super::obj_direct::screen_index();
    let rast = rast_rust(get!(gRasterizer) as usize);
    // SAFETY: live rasterizer and screen index
    unsafe { (*ee_ge_rast_screen(rast, scr)).frames_per_second }
}

pub(crate) fn mff_read_bool(file: usize, field: usize) -> i64 {
    // SAFETY: live `FSFile` (`EeFsSpec`) and writable bool field
    unsafe {
        ee_base::fs::cppfile::ee_fs_file_read(file as *mut EeFsSpec, field as *mut u8, 1, core::ptr::null_mut()) as i64
    }
}

pub(crate) fn mff_write_bool(file: usize, value: bool) -> i64 {
    CppFile(file as *mut c_void).write_bool(value) as i64
}

pub(crate) fn mf_find_gate_wall(direction: EeScreensShimLongOut) -> bool {
    let [x, y] = super::scratch::slot_get::<[i32; 2]>(S::kScratchMFTile);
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
    let pos = r::g_mouse_rts().mPosition;
    sys::ee_units_ghost_body(
        ee_sim::units::ghost_body::EE_UNITS_GHOST_DO_PREVIEW_PLACEMENT,
        (0, core::ptr::from_ref(&pos) as usize as u64),
        None,
    );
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

pub(crate) fn mf_label_player_color(_call: usize, control: i64, player: i64) {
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

pub(crate) fn mf_wonder_print(call: usize, player: i64, time: i64) {
    let fmt_rec = str_direct::scratch(S::kScratchMFFormat);
    let name = crate::gamecpp::player_name(player as usize);
    // SAFETY: live format string
    let fmt = unsafe {
        let f = ee_uwstring_text(fmt_rec);
        let fb = if f.is_null() { &[][..] } else { core::ffi::CStr::from_ptr(f).to_bytes() };
        fb.to_vec()
    };
    let text = format_str_ulong(&fmt, &name, time as u32);
    // SAFETY: live call text
    unsafe { crate::screens::hud_direct::wide_assign(&mut fc(call).text, &text) };
}

pub(crate) fn mf_text_time(call: usize) {
    let mut buf = [0u8; 64];
    let phys = get!(gPhysics) as *mut c_void;
    // SAFETY: live `gPhysics` and stack buffer
    unsafe {
        crate::physics::ee_physics_time_string(phys, buf.as_mut_ptr().cast::<c_char>(), buf.len());
        let len = buf.iter().position(|&b| b == 0).unwrap_or(buf.len());
        crate::screens::hud_direct::wide_assign(&mut fc(call).text, &buf[..len]);
    }
}

pub(crate) fn mf_lag_color(_call: usize, control: i64, player: i64) {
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

pub(crate) fn mf_calamity_load(call: usize, calamity: i64) {
    let mgr = crate::gamecpp::calamity_objects::calamity_manager() as *mut c_void;
    fc(call).o.mCalamity = crate::gamecpp::calamity_objects::ee_gamecpp_calamity_class_of(mgr, calamity as u32);
}

pub(crate) fn md_point(call: usize, x: f32, y: f32) -> bool {
    let p = Ge2DPoint { x, y };
    crate::gamecpp::utilities::ee_gamecpp_point_unit_or_tile(
        core::ptr::from_ref(&p).cast(),
        &mut fc(call).o.mTile,
        plain::<Ge3DPoint>(S::kScratchMFPoint).cast(),
        true,
    )
}

pub(crate) fn md_point_xy(
    call: usize,
    x: f32,
    y: f32,
    tile_x: EeScreensShimLongOut,
    tile_y: EeScreensShimLongOut,
) -> bool {
    let p = Ge2DPoint { x, y };
    crate::gamecpp::utilities::ee_gamecpp_point_tile_xy(
        core::ptr::from_ref(&p).cast(),
        &mut fc(call).o.mTile,
        tile_x.0,
        tile_y.0,
        true,
    )
}

pub(crate) fn md_tile_seen(call: usize) -> bool {
    let tile = fc(call).o.mTile as usize;
    let pl = es_direct::current_player();
    // SAFETY: live tile and current player
    unsafe {
        if (*r::pl_rts(pl)).mSeesAll {
            return true;
        }
        let pid = (*r::pl_rts(pl)).mPlayerID as usize;
        (*(tile as *const ee_sim::world::Tile)).visibility(pid) > 1
    }
}

pub(crate) fn md_can_convert(call: usize, unit: i64) -> bool {
    let pl = es_direct::current_player();
    let sg = crate::gamecpp::message::selected_group(pl);
    let grp = rec::<EeUnitsGroup>(sg, Rec::SelectedGroup);
    let u = ee_sim::units::group_host::ee_units_group_unit(grp, unit as u32 as i32);
    let picked_cx = r::complex_ptr(fc(call).o.mPicked as usize);
    let mut in_range = super::obj_direct::md_in_range();
    let result = sys::ee_units_ucp_can_convert(u, picked_cx, &mut in_range);
    super::obj_direct::md_in_range_set(in_range);
    result
}

pub(crate) fn md_order_at_picked(call: usize, x: f32, y: f32) {
    let p = Ge2DPoint { x, y };
    crate::gamecpp::utilities::ee_gamecpp_order_at_cursor(core::ptr::from_ref(&p).cast(), fc(call).o.mPicked);
}

pub(crate) fn md_order_at_complex(call: usize, x: f32, y: f32) {
    let p = Ge2DPoint { x, y };
    let cx = r::complex_ptr(fc(call).o.mPicked as usize);
    crate::gamecpp::utilities::ee_gamecpp_order_at_cursor(core::ptr::from_ref(&p).cast(), cx);
}

pub(crate) fn md_calamity_effect(call: usize, x: f32, y: f32, z: f32) {
    let p = Ge3DPoint { x, y, z };
    crate::gamecpp::utilities::ee_gamecpp_make_click_effect(core::ptr::from_ref(&p).cast(), fc(call).o.mPicked);
}

pub(crate) fn md_preview(call: usize) {
    let (x, y) = crate::screens::uit_direct::sh_form_mouse(fc(call).o.mForm);
    let p = Ge2DPoint { x, y };
    sys::ee_units_ghost_body(
        ee_sim::units::ghost_body::EE_UNITS_GHOST_DO_PREVIEW_PLACEMENT,
        (0, core::ptr::from_ref(&p) as usize as u64),
        None,
    );
}

// ---- Batch 3: PanelGroups, MainGroup and StatusBox

/// `ee_units_stats_value(gWorld.GetCurrentPlayer()->mSavedGroups.mStats, 5, 1)`.
pub(crate) fn group_conversions() -> i32 {
    let pl = es_direct::current_player() as u64;
    // SAFETY: live current player's statistics
    unsafe {
        let stats = &*(*ee_sim::units::player_objects::statistics_of(pl)).mStats.as_ptr();
        ee_sim::units::player_stats::ee_units_stats_value(stats, 5, 1) as i32
    }
}

/// `EEUIFMGMainGroup` (ee/EEUIFMGMainGroup.h): `EeScreensMainGroupFields`, then `mOwner`, `mStatusBox`.
#[repr(C)]
struct MainGroupHead {
    fields: crate::screens::main_form_fields::EeScreensMainGroupFields,
    m_owner: *mut c_void,
    m_status_box: *mut c_void,
}

fn mg_head<'a>(group: usize) -> &'a mut MainGroupHead {
    // SAFETY: live `EEUIFMGMainGroup`
    unsafe { &mut *(group as *mut MainGroupHead) }
}

pub(crate) fn mg_owner(group: usize) -> *mut c_void {
    mg_head(group).m_owner
}

pub(crate) fn mg_remove_hot_keys(group: usize) {
    super::ui14a_direct::Shortcuts(mg_head(group).m_owner.cast()).clear(2);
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
    super::ui14a_direct::Shortcuts(mg_head(group).m_owner.cast()).copy_command(HotKey(key));
}

pub(crate) fn mg_saved_groups_reset() {
    sc_hk_reset_saved();
}

fn with_box_call(box_: *mut c_void, unit: *mut c_void, complex: *mut c_void, f: impl FnOnce(*mut c_void)) {
    let mut call = crate::screens::hud_direct::BoxCallHead {
        o: crate::screens::hud_fields::EeScreensStatusBoxCallObjects { mBox: box_, mUnit: unit, mComplex: complex },
        text: EeUWideStringObj { rec: ee_uwstring_new() },
    };
    f(core::ptr::from_mut(&mut call).cast());
    // SAFETY: fresh string created above
    unsafe { ee_uwstring_delete(call.text.rec) };
}

pub(crate) fn mg_box_fill(group: usize, unit: usize) {
    let box_ = mg_head(group).m_status_box;
    with_box_call(box_, ptr::<c_void>(unit as usize), core::ptr::null_mut(), |c| {
        crate::screens::status_box_ffi::ee_screens_status_box_fill(c, unit != 0);
    });
}

/// `form->mMainGroup = new EEUIFMGMainGroup(form)`.
pub(crate) fn mfb_group_main(form: usize) {
    use crate::screens::main_form_fields::{
        ee_screens_main_group_fields, EeScreensMainGroupFields, EeScreensStatusBoxFields,
    };
    // SAFETY: `Box::into_raw` allocates status box and main group; freed in `mfb_group_delete`
    unsafe {
        let box_ = Box::into_raw(Box::<EeScreensStatusBoxFields>::default());
        let group = Box::into_raw(Box::new(MainGroupHead {
            fields: core::mem::zeroed::<EeScreensMainGroupFields>(),
            m_owner: ptr::<c_void>(form as usize),
            m_status_box: ptr::<c_void>(box_ as usize),
        }));
        ee_screens_main_group_fields(ptr::<c_void>(group as usize), core::ptr::addr_of_mut!((*group).fields));
        (*crate::screens::uit_direct::rec::<MfO>(form, Rec::MainFormObjects)).mMainGroup = group.cast();
    }
}

/// `delete form->mMainGroup`.
pub(crate) fn mfb_group_delete(form: usize) {
    use crate::screens::main_form_fields::EeScreensStatusBoxFields;
    // SAFETY: `mMainGroup` was allocated by `mfb_group_main`
    unsafe {
        let slot = &mut (*crate::screens::uit_direct::rec::<MfO>(form, Rec::MainFormObjects)).mMainGroup;
        if !slot.is_null() {
            let group = *slot as *mut MainGroupHead;
            *slot = core::ptr::null_mut();
            let box_ = (*group).m_status_box as *mut EeScreensStatusBoxFields;
            if !box_.is_null() {
                drop(Box::from_raw(box_));
            }
            drop(Box::from_raw(group));
        }
    }
}

pub(crate) fn mg_box_refresh(group: usize, unit: usize) {
    let box_ = mg_head(group).m_status_box;
    with_box_call(box_, ptr::<c_void>(unit as usize), core::ptr::null_mut(), |c| {
        crate::screens::status_box_ffi::ee_screens_status_box_refresh(c);
    });
}

pub(crate) fn mg_box_hide(group: usize) {
    let box_ = mg_head(group).m_status_box;
    with_box_call(box_, core::ptr::null_mut(), core::ptr::null_mut(), |c| {
        crate::screens::status_box_ffi::ee_screens_status_box_hide_backgrounds(c);
    });
}

pub(crate) fn mg_box_queued(group: usize, unit: usize) {
    let box_ = mg_head(group).m_status_box;
    let cx = r::complex_ptr(unit);
    with_box_call(box_, core::ptr::null_mut(), cx, |c| {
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

fn box_call<'a>(call: usize) -> &'a mut crate::screens::hud_direct::BoxCallHead {
    // SAFETY: live `EEUIFMGStatusBoxCall`
    unsafe { &mut *(call as *mut crate::screens::hud_direct::BoxCallHead) }
}

/// `EEUnitClassUpgrade::mName` (empty for an upgrade that is gone).
fn upgrade_name(upgrade: usize) -> Vec<u8> {
    ee_sim::world::unit_class_upgrade::with_upgrade(upgrade as u64, |u| u.name().bytes_vec()).unwrap_or_default()
}

pub(crate) fn sb_name_empty_fill(call: usize) -> bool {
    let stats = ee_sim::ids::StatsHandle::opt_raw(r::un(box_call(call).o.mUnit as usize).mStats);
    upgrade_name(stats).is_empty()
}

pub(crate) fn sb_name_empty(call: usize) -> bool {
    sb_name_empty_fill(call)
}

pub(crate) fn sb_text_stats_name(call: usize) {
    let b = box_call(call);
    let stats = ee_sim::ids::StatsHandle::opt_raw(r::un(b.o.mUnit as usize).mStats);
    b.text.assign_bytes(&upgrade_name(stats));
}

pub(crate) fn sb_text_civ(call: usize) {
    let b = box_call(call);
    let pl = r::unit_player(b.o.mUnit as usize);
    let civ_off = core::mem::offset_of!(ee_sim::world::heads::PlayerHead, civilization);
    // SAFETY: live `EEPlayer::mCivilization`
    let name = unsafe { (*((pl + civ_off) as *const EeGameCivFields)).mName.bytes_vec() };
    b.text.assign_bytes(&name);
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

pub(crate) fn sbt_text_upgrade_name(call: usize, class: i64) {
    let uc = r::uc_at(class as usize);
    let unit_type = r::uc(uc).mUnitType as u32;
    let upgrade = r::player_upgrade(es_direct::current_player(), unit_type);
    fc(call).text.assign_bytes(&upgrade_name(upgrade));
}

/// `GEScreen` (lle/GEScreen.h): no vtable; `mTextureManager`, `mRasterizerIndex`, `mDX7`.
#[repr(C)]
struct CppGeScreen {
    m_texture_manager: *mut *mut EeGeTextureManager,
    m_rasterizer_index: u32,
    m_dx7: *mut ee_render::dx7::scrobj::EeDx7Screen,
}

// ================================================================================================
// Batch 4: sbt_hot_key_name, UIManager (um_*, ct_*), MiniMap (mm_*), UI thread (ug_*, uim_*, ui_*,
// misc window/world/rasterizer/music/intro shims)
// ================================================================================================

/// `reinterpret_cast<UIHotKey*>(hk)->GetHotKeyName(reinterpret_cast<EEUIFMGFormCall*>(rec)->mText)`.
pub(crate) fn sbt_hot_key_name(rec: usize, hk: usize) {
    let name = crate::screens::hotkeyobj::display_name(HotKey(hk));
    // SAFETY: the form call owns the live destination text record.
    unsafe {
        let fc = rec as *mut crate::screens::hud_direct::FormCallHead;
        (*(*fc).text.rec).assign_bytes(&name);
    }
}

/// `EEUIManager::SetMusicVolume(!mMusicEnabled ? 0.0f : mMusicVolume)`.
pub(crate) fn um_music(_call: *mut c_void) {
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

/// `gResource->GetString(IDS_SE_HUMAN, UMCALL(call).mNames[0])`.
pub(crate) fn um_name_human(call: usize) {
    if let Some(s) = crate::screens::hud_direct::resource_string(20552) {
        // SAFETY: live ManagerCallHead
        unsafe { crate::screens::hud_direct::wide_assign(&mut (*(call as *mut ManagerCallHead)).names[0], s) };
    }
}

/// `gResource->GetString(IDS_COMPUTER, UMCALL(call).mNames[1])`.
pub(crate) fn um_name_computer(call: usize) {
    if let Some(s) = crate::screens::hud_direct::resource_string(30241) {
        // SAFETY: live ManagerCallHead
        unsafe { crate::screens::hud_direct::wide_assign(&mut (*(call as *mut ManagerCallHead)).names[1], s) };
    }
}

/// `gWorld.GetLobbyOptions().mPlayers[slot] = EEGameOptionsPlayer()`.
pub(crate) fn lobby_player_reset(slot: u32) {
    let o = r::lobby_options_ptr();
    // SAFETY: live lobby options slot
    unsafe {
        let p = crate::gamecpp::global_objects::opt_slot(o, slot)
            as *mut crate::app::game_options::EeAppOptionsPlayerFields;
        *p = crate::app::game_options::player_default();
        let name =
            *(crate::gamecpp::global_objects::opt_slot_name(o, slot) as *const *mut ee_base::ustring::EeUWideString);
        ee_base::ustring::ee_uwstring_assign_text(name, c"".as_ptr());
    }
}

/// `gWorld.GetLobbyOptions().mPlayers[slot].mName = UMCALL(call).mNames[name]`.
pub(crate) fn um_lobby_player_set_name(call: usize, slot: u32, name: u32) {
    let o = r::lobby_options_ptr();
    // SAFETY: live ManagerCallHead and lobby options slot
    unsafe {
        let src = (*(call as *const ManagerCallHead)).names[name as usize].rec;
        let dst =
            *(crate::gamecpp::global_objects::opt_slot_name(o, slot) as *const *mut ee_base::ustring::EeUWideString);
        ee_base::ustring::ee_uwstring_assign(dst, src);
    }
}

/// Only the HUD and editor have world records.
pub(crate) fn uh_in_game_form() -> bool {
    !super::world_stack::current_form_ptr().is_null()
}

// ---- EEUIMiniMap.cpp's 7 shims

/// `gMiniMapTransformation = reinterpret_cast<EEMiniMap*>(minimap)->mPixelToMap`.
pub(crate) fn mm_set_transformation(minimap: usize) {
    // SAFETY: live EEMiniMap (`EeRtsMiniMapFields` is its base)
    let t = unsafe { (*(minimap as *const crate::rts::minimap::EeRtsMiniMapFields)).mPixelToMap };
    crate::gamecpp::global_objects::set_minimap_transformation(t);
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
    let dir = OwnedUString::from_bytes(b"data\\Scenarios\\");
    persist_save::ee_gamecpp_ps_save_game(
        core::ptr::from_ref(&name.0).cast(),
        ee_base::time::ee_time_get() as u32,
        true,
        core::ptr::from_ref(&dir.0).cast(),
    ) as i64
}

/// `gUIManager->DisplayMessage(gLoadSaveErrorMessage, true, NULL, NULL, true)`.
pub(crate) fn ug_save_error() {
    crate::gamecpp::server_direct::display_message(crate::gamecpp::persist_save::error_message(), false, true);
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
    let pre = get!(gDataPreLoading) as *const crate::preload::EePreloadFields;
    // SAFETY: live EEDataPreLoading's thread
    unsafe {
        ee_base::ts::ee_ts_thread_post(
            (*pre).mThread.cast(),
            0x402,
            usize::from(a) as *mut c_void,
            usize::from(b) as *mut c_void,
            true,
        );
    }
}

/// `gPlatSimRun`.
pub(crate) fn ug_sim_run() -> bool {
    ee_base::plat_core::sim::gPlatSimRun.get() != 0
}

/// `EELoadSavedGameFile(UString("ScenDefault") + gScenarioExtension, true, true, UString("data\\Scenarios\\"), 0)`.
pub(crate) fn ug_load_scendefault() -> i64 {
    let name = scen_default_name();
    let dir = OwnedUString::from_bytes(b"data\\Scenarios\\");
    persist_save::ee_gamecpp_ps_load_from_directory(
        core::ptr::from_ref(&name.0).cast(),
        true,
        true,
        core::ptr::from_ref(&dir.0).cast(),
        false,
    ) as i64
}

// ---- EEUserInterface.cpp's UI thread message host (uim_*)

/// `gDataPreLoading->PostLoadGame(false, false)`.
pub(crate) fn uim_post_load_game() {
    ug_post_load(false, false);
}

/// `TSScheduler::CreateEvent(UIM_CAP(capture)->mCaptureComplete) == keseOK`.
pub(crate) fn uim_capture_event(capture: usize) -> bool {
    let cap = crate::gamecpp::render_to::capture_of(capture);
    // SAFETY: live EEScreenCapture::mCaptureComplete out-slot
    unsafe { ee_base::ts::ee_ts_event_new(core::ptr::from_mut(&mut cap.done).cast(), true) == 0 }
}

/// `UIM_CAP(capture)->mCaptureComplete->Wait(kTSWaitInfinite)`.
pub(crate) fn uim_capture_wait(capture: usize) {
    let cap = crate::gamecpp::render_to::capture_of(capture);
    // SAFETY: live capture event
    unsafe { ee_base::ts::ee_ts_event_wait(cap.done.cast(), 0xffff_ffff) };
}

/// `TSScheduler::DestroyEvent(UIM_CAP(capture)->mCaptureComplete)`.
pub(crate) fn uim_capture_event_free(capture: usize) {
    let cap = crate::gamecpp::render_to::capture_of(capture);
    // SAFETY: live capture event
    unsafe { ee_base::ts::ee_ts_event_free(cap.done.cast()) };
}

/// `UIM_CAP(capture)->mWidth`.
pub(crate) fn uim_capture_width(capture: usize) -> i64 {
    crate::gamecpp::render_to::capture_of(capture).width as i64
}

/// `UIM_CAP(capture)->mSurface->Dereference()`.
pub(crate) fn uim_capture_surface_release(capture: usize) {
    let surface = crate::gamecpp::render_to::capture_of(capture).surface as usize;
    crate::screens::obj_direct::ref_release(surface);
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
    // SAFETY: the posted entry owns both optional, NUL-terminated strings during dispatch.
    let (name, text, color, time) = unsafe {
        let e = &*(entry as *const crate::screens::chat_log_ffi::EeScreensChatEntry);
        let copy = |s: *const c_char| {
            if s.is_null() {
                String::new()
            } else {
                core::ffi::CStr::from_ptr(s).to_string_lossy().into_owned()
            }
        };
        (copy(e.name), copy(e.text), e.head.colour, e.head.time)
    };
    crate::iced_ui::hud_model::chat::post(name, text, color, time);
}

/// `((EEUIFMainGame*)main)->ShowInformation(info)`.
pub(crate) fn uim_show_information(main: usize, info: usize) {
    super::ui14a_direct::with_form_args(
        ptr::<c_void>(main as usize),
        |fc| fc.mMessage = cptr::<c_void>(info as usize),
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
    let scr = crate::gamecpp::rast::rast_on(index as u32).screen_object() as *const CppGeScreen;
    let win = get!(gGameWindow);
    // SAFETY: live GEScreen and gGameWindow
    unsafe { ee_render::dx7::scrobj::ee_dx7sc_release((*scr).m_dx7, win) };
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
    let c = str_direct::shim_c_text(name);
    let o = r::world_options_ptr(r::g_world());
    // SAFETY: live world options' mMapType and C string
    unsafe {
        let rec = *((o + crate::gamecpp::global_objects::OPT_MAP_TYPE) as *const *mut ee_base::ustring::EeUWideString);
        ee_base::ustring::ee_uwstring_assign_text(rec, c.as_ptr().cast());
    }
}

/// `gWorld.mLobbyOptions.mMapType = UWideString(reinterpret_cast<FSFile*>(file)->GetFile())`.
pub(crate) fn options_map_type_from_file(file: usize) {
    let o = r::lobby_options_ptr();
    // SAFETY: live FSFile and lobby options' mMapType
    unsafe {
        let s = (*(file as *const ee_base::fs::spec::EeFsSpec)).file.usc();
        let rec = *((o + crate::gamecpp::global_objects::OPT_MAP_TYPE) as *const *mut ee_base::ustring::EeUWideString);
        ee_base::ustring::ee_uwstring_assign_text(rec, (*s).string);
    }
}

/// `gMusicManager->Pause()`.
pub(crate) fn music_pause() {
    let m = get!(gMusicManager) as *const crate::gamecpp::music_io::EeGamecppMusicMembers;
    // SAFETY: live EEMusicManager's mPause event (`mEvents[3]`)
    unsafe { ee_base::ts::ee_ts_event_set((*m).mEvents[3].cast()) };
}

/// `sci->mMediaStrings = gWorld.mScenarioManager->mMediaStrings` (the 7 media strings).
pub(crate) fn uh_intro_media_copy() {
    let Some(mid) = ee_sim::ids::ScenarioManagerId::from_raw(r::g_fields().mScenarioManager as usize as u64) else {
        return;
    };
    let sci =
        crate::screens::sci_calls::ffi::ee_screens_sci_get() as *mut crate::screens::form_managers::EeScreensSciForm;
    ee_sim::scenario::store::with_manager(mid, |mgr| {
        // SAFETY: live scenario intro form manager (7 UWideStrings)
        unsafe {
            for (dst, src) in (*sci).mMediaStrings.iter_mut().zip(mgr.media_strings.as_array().iter()) {
                dst.assign_bytes(src.bytes());
            }
        }
    });
}

/// `new UIHotKey(group->mOwner, *key)` (Rust-allocated `UIHotKey`).
pub(crate) fn mg_hot_key_copy(group: usize, key: usize) -> usize {
    crate::screens::game_event::shortcuts::copy(mg_head(group).m_owner.expose_provenance(), HotKey(key)).0
}

// ---- UI round 20: shims moved out of EEGraphics.cpp --------------------------------------------------------

/// `EEOpenSaveGameFile(name, directory, *spec)` = `gDataPath->FindFile(directory + name, *spec)`.
///
/// # Safety
/// `name` and `directory` are valid byte slices; `spec` is a valid out-pointer.
/// cbindgen:ignore
pub unsafe fn ee_screenscpp_open_save_game_file(
    name: EeScreensShimText,
    directory: EeScreensShimText,
    spec: *mut usize,
) -> i32 {
    let data_path = get!(gDataPath) as *mut c_void;
    let buf = [directory.bytes(), name.bytes()].concat();
    let fs_name = OwnedUString::from_bytes(&buf);
    // SAFETY: gDataPath is live, the temporary name lasts through the call, and spec is writable.
    unsafe { path_find_status(data_path, &fs_name.0, spec.cast()) }
}

pub(crate) fn open_save_game_file(
    name: EeScreensShimText,
    directory: EeScreensShimText,
    spec: crate::screens::game_cpp::EeScreensShimPtrOut,
) -> i32 {
    // SAFETY: live out-pointer from shim
    unsafe { ee_screenscpp_open_save_game_file(name, directory, spec.0) }
}

/// MSVC `std::vector<UWideString>` in scratch memory (3 pointers, zero-initialized = empty).
#[repr(C)]
struct CppWideVec {
    first: *const EeUWideStringObj,
    last: *const EeUWideStringObj,
    end: *const EeUWideStringObj,
}

fn wide_vec_scratch(slot: S) -> usize {
    // SAFETY: zero-initialized 3-pointer struct is an empty MSVC std::vector<UWideString>
    unsafe { ee_screens_scratch(slot, core::mem::size_of::<CppWideVec>(), 8, None) as usize }
}

fn wide_vec_len(vec: usize) -> usize {
    // SAFETY: live CppWideVec
    unsafe {
        let v = &*(vec as *const CppWideVec);
        if v.first.is_null() || v.last <= v.first {
            0
        } else {
            v.last.offset_from(v.first) as usize
        }
    }
}

fn wide_vec_out(vec: usize, index: u32, out: EeScreensShimOut) {
    // SAFETY: live CppWideVec and valid index
    unsafe {
        let v = &*(vec as *const CppWideVec);
        let elem = v.first.add(index as usize);
        str_direct::out_wide(out, (*elem).rec);
    }
}

fn wide_vec_clear(vec: usize) {
    // SAFETY: live std::vector<UWideString>*
    unsafe { sys::ee_campaign_vec_op(2, vec, core::ptr::null()) };
}

fn wide_vec_push_bytes(vec: usize, bytes: &[u8]) {
    let mut c = Vec::with_capacity(bytes.len() + 1);
    c.extend_from_slice(bytes);
    c.push(0);
    // SAFETY: live std::vector<UWideString>* and NUL-terminated string
    unsafe { sys::ee_campaign_vec_op(3, vec, c.as_ptr().cast::<c_char>()) };
}

fn wide_vec_copy_from(dst: usize, src: usize) {
    wide_vec_clear(dst);
    // SAFETY: both are live std::vector<UWideString>*
    unsafe {
        let v = &*(src as *const CppWideVec);
        if !v.first.is_null() && v.last > v.first {
            let n = v.last.offset_from(v.first) as usize;
            for i in 0..n {
                let rec = (*v.first.add(i)).rec;
                sys::ee_campaign_vec_op(3, dst, ee_uwstring_text(rec));
            }
        }
    }
}

pub(crate) fn cem_scenarios_clear() {
    wide_vec_clear(wide_vec_scratch(S::kScratchCEMScenarios));
}
pub(crate) fn cem_scenarios_add(text: EeScreensShimText) {
    // SAFETY: valid slice for call
    let bytes = text.bytes();
    wide_vec_push_bytes(wide_vec_scratch(S::kScratchCEMScenarios), bytes);
}
pub(crate) fn cem_set_scenarios() {
    wide_vec_copy_from(editor_campaign(), wide_vec_scratch(S::kScratchCEMScenarios));
}
pub(crate) fn cem_lines_clear() {
    wide_vec_clear(wide_vec_scratch(S::kScratchCampaignEditorLines));
}
pub(crate) fn cem_list() -> u32 {
    let err = str_direct::scratch_handle(S::kScratchCampaignEditorKept);
    crate::campaign::list_scenario_files(
        editor_campaign(),
        wide_vec_scratch(S::kScratchCampaignEditorLines),
        err as usize,
        false,
        false,
    ) as u32
}
pub(crate) fn cem_scenario_count() -> u32 {
    wide_vec_len(editor_campaign()) as u32
}
pub(crate) fn cem_scenario(index: u32, out: EeScreensShimOut) {
    wide_vec_out(editor_campaign(), index, out);
}
pub(crate) fn cem_line_count() -> u32 {
    wide_vec_len(wide_vec_scratch(S::kScratchCampaignEditorLines)) as u32
}
pub(crate) fn cem_line(index: u32, out: EeScreensShimOut) {
    wide_vec_out(wide_vec_scratch(S::kScratchCampaignEditorLines), index, out);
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
    let ptr = list[index as usize].mFileName.as_ptr();
    // SAFETY: NUL-terminated fixed-size char array in EeTechCivEntry
    let bytes = unsafe { core::ffi::CStr::from_ptr(ptr) }.to_bytes();
    out.0.extend_from_slice(bytes);
}

fn scan_token(stream: *mut libc::FILE, dst: &mut [u8]) {
    if dst.is_empty() || stream.is_null() {
        return;
    }
    let mut ch;
    // SAFETY: valid FILE* from FSFileSpec
    unsafe {
        loop {
            ch = libc::fgetc(stream);
            if ch == libc::EOF || !(ch as u8).is_ascii_whitespace() {
                break;
            }
        }
        let mut i = 0;
        while ch != libc::EOF && !(ch as u8).is_ascii_whitespace() {
            if i + 1 < dst.len() {
                dst[i] = ch as u8;
                i += 1;
            }
            ch = libc::fgetc(stream);
        }
        if ch != libc::EOF {
            libc::ungetc(ch, stream);
        }
        dst[i] = 0;
    }
}

pub(crate) fn tt_spec_scan_server(spec: usize) {
    // SAFETY: live FSFileSpec* and scratch buffers
    unsafe {
        let stream = (*(spec as *const EeFsSpec)).stream as *mut libc::FILE;
        let host = plain::<[u8; 32]>(S::kScratchServerHost);
        let port = plain::<[u8; 20]>(S::kScratchServerPort);
        scan_token(stream, &mut *host);
        scan_token(stream, &mut *port);
    }
}

pub(crate) fn tt_list_clear() {
    wide_vec_clear(wide_vec_scratch(S::kScratchTextList));
}
pub(crate) fn tt_adapters_enumerate() {
    let vec = wide_vec_scratch(S::kScratchTextList);
    wide_vec_clear(vec);
    let proto = ptr_slot(S::kScratchAdaptersProtocol) as usize;
    for a in ee_net::net::ffi_protocol::ee_net_pr_enumerate_adapters(proto) {
        wide_vec_push_bytes(vec, &a);
    }
}
pub(crate) fn tt_list_count() -> u32 {
    wide_vec_len(wide_vec_scratch(S::kScratchTextList)) as u32
}
pub(crate) fn tt_list_item(index: u32, out: EeScreensShimOut) {
    wide_vec_out(wide_vec_scratch(S::kScratchTextList), index, out);
}
pub(crate) fn tt_cs_scenarios() {
    // SAFETY: live campaign form manager and its EECampaign
    let camp = unsafe { (*(crate::campaign::ee_campaign_form_manager() as *const EeScreensCampaignForm)).mCampaign };
    wide_vec_copy_from(wide_vec_scratch(S::kScratchTextList), camp as usize);
}
pub(crate) fn tt_cs_progress_completed() {
    let prog_cxx = ptr_slot(S::kScratchTextProgress) as *const *const crate::campaign::EeCampaignProgress;
    // SAFETY: live EECampaignProgress* (first field is mRust) and scratch vector
    unsafe {
        crate::campaign::ee_campaign_progress_completed(
            *prog_cxx,
            wide_vec_scratch(S::kScratchTextList) as *mut c_void,
        );
    }
}

fn uc_research_vec(unit: usize) -> *const *const i32 {
    let cls = r::unit_class(unit);
    // In EEUnitClass: mName (UString, 1 pointer) is immediately followed by std::vector<long> mResearchTechnologies.
    let name_addr = rec::<EeUStringObj>(cls, Rec::ClassName) as usize;
    (name_addr + core::mem::size_of::<usize>()) as *const *const i32
}

pub(crate) fn mg_research_count(unit: usize) -> i64 {
    // SAFETY: live EEUnit* and its EEUnitClass's std::vector<long> mResearchTechnologies
    unsafe {
        let v = uc_research_vec(unit);
        let (begin, end) = (*v, *v.add(1));
        if begin.is_null() || end <= begin {
            0
        } else {
            end.offset_from(begin) as i64
        }
    }
}

pub(crate) fn mg_research_tech(unit: usize, index: i64) -> i64 {
    // SAFETY: live EEUnit* and valid index into mResearchTechnologies
    unsafe { *(*uc_research_vec(unit)).add(index as usize) as i64 }
}
