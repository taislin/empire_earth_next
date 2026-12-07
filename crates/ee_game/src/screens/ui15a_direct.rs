//! `EEScreens.cpp`'s and `EEUserInterface.cpp`'s one-statement shims answered in Rust (UI round 15, Fork A): the
//! calls of [`Cpp`](crate::screens::game_cpp::Cpp) marked `= ui15a_direct::name` in `game_cpp.rs`. Each was a C++
//! shim whose statement called a Rust export, read or wrote a Rust record or global, or manipulated a Rust-owned
//! toolkit/render/net/file/sim object. The logic over `Cpp` and its tests on the recording fake are unchanged.
//!
//! As the other direct modules do, a NULL object the C++ would have crashed on is the caller's contract.

// (the casts of `long`s are no-ops on Windows and conversions on LP64)
#![allow(clippy::unnecessary_cast)]

use core::ffi::{c_char, c_void};

use ee_base::fs::archive_obj::EeFsArchiveObj;
use ee_base::fs::cppobj::ee_fs_arch_find_file;
use ee_base::fs::path_obj::{ee_fs_path_find_file, EeFsPath};
use ee_base::fs::spec::{ee_fs_spec_assign, EeFsSpec, EeFsString};
use ee_base::input::ffi::{
    ee_input_entity_normalized_value, ee_input_entity_value, ee_input_mouse_entity, EeInputEntity,
};
use ee_base::input::system::system_mouse;
use ee_base::lle_enums::ISMouseEntity;
use ee_base::math::types::{Ge2DPoint, Ge3DPoint};
use ee_base::ustring::{
    ee_ustring_assign_text, ee_ustring_init_text, ee_ustring_text, ee_uwstring_assign, ee_uwstring_delete,
    ee_uwstring_new, ee_uwstring_text, EeUStringObj, EeUWideStringObj,
};
use ee_net::net::ffi_protocol::{ee_net_pr_get, ee_net_pr_reset, ee_net_pr_send_single};
use ee_net::net::ffi_server::{ee_net_sv_protocol, ee_net_sv_server, ee_net_sv_xfer_file_to_client};
use ee_render::ge::cppobj;
use ee_render::ge::rastobj::{ee_ge_rast_screen, EeGeRasterizer};
use ee_render::ge::smallobj::{ee_ge_win_size, EeGeWin};
use ee_render::ge::texobj::{ee_ge_texman_load, EeGeTextureDescription, EeGeTextureManager};
use ee_render::geval::viewport::GeViewport;
use ee_sim::units::group_obj::EeUnitsGroup;
use ee_sim::units::player_civ::{ee_civ_upgrades_clear, EeGameCivFields};
use ee_ui::direct::{self, Cpp};
use ee_ui::listobj::EeUiListCall;
use ee_ui::managerobj::EeUiManagerCall as M;
use ee_ui::obj::EeUiOp;

use crate::gamecpp::global_objects::{self as gobj, GameOptionsM};
use crate::gamecpp::globals::get;
use crate::gamecpp::{cheats, net, options, persist_parts, persist_save, records as r, server_direct, startup, wstr};
use crate::preload_media::{ee_preload_sound_load_media, EeGameSound};
use crate::screens::es_direct;
use crate::screens::form_managers::{EeScreensCampaignForm, EeScreensSciForm};
use crate::screens::fs_direct;
use crate::screens::game_actions::{EE_SCREENS_GA_PAUSE, EE_SCREENS_GA_PLAYER_EVENT};
use crate::screens::game_cpp::{EeScreensShimLongOut, EeScreensShimOut, EeScreensShimText, EeScreensShimULongOut};
use crate::screens::hud_direct::{EeScreensFormCallObjects, FormCallHead};
use crate::screens::hud_fields::EeScreensManagerCallObjects;
use crate::screens::main_form_ffi;
use crate::screens::main_form_fields::EeScreensMainFormObjects as MfO;
use crate::screens::main_group::EE_SCREENS_MGR_DO_SELECTED_UNIT;
use crate::screens::main_group_ffi::ee_screens_main_group_member;
use crate::screens::scratch::{ee_screens_scratch, EeScreensScratch as S};
use crate::screens::str_direct;
use crate::screens::ui_ids::EEFormID;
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
    pub(crate) use ee_ui::hotkey_ffi::ee_ui_hotkey_display_name;
    pub(crate) use ee_ui::lle_hosts::ee_ui_font_table_host;
    pub(crate) use ee_ui::lle_hosts::ee_ui_table_setup_text;
    pub(crate) use ee_ui::lle_manager::ee_ui_manager_load_database;
    pub(crate) use ee_ui::lle_table::ee_ui_table_create_bitmap;
    pub(crate) use ee_ui::lle_table::ee_ui_table_setup_strings;
    pub(crate) use ee_ui::mouse_ffi::ee_ui_control_update_mouse;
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
fn shim_bytes(t: EeScreensShimText) -> &'static [u8] {
    if t.ptr.is_null() || t.len == 0 {
        &[]
    } else {
        // SAFETY: a shim's text lives for the call
        unsafe { core::slice::from_raw_parts(t.ptr, t.len) }
    }
}

/// A temporary `UString` (EeFsString) of bytes cut at the first NUL; freed on drop.
struct TempStr(EeFsString);

impl TempStr {
    fn of(bytes: &[u8]) -> Self {
        let mut z: Vec<u8> = bytes.iter().copied().take_while(|&b| b != 0).collect();
        z.push(0);
        let mut s = EeFsString::blank();
        // SAFETY: a blank string record and a NUL-terminated C string
        unsafe { ee_ustring_init_text(s.us(), z.as_ptr().cast::<c_char>()) };
        TempStr(s)
    }
}

impl Drop for TempStr {
    fn drop(&mut self) {
        // SAFETY: this temporary's own record
        unsafe { self.0.free() };
    }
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

/// `EECampaign` in `kScratchCampaignEditorCampaign` (matching `es_direct.rs`).
const CAMPAIGN_SIZE: usize = 3 * 8 + 8 * 8;
const CAMPAIGN_NAME: usize = 56;

fn cem_campaign() -> *mut c_void {
    // SAFETY: the slot holds `EECampaign`, constructed in place at first use
    unsafe { ee_screens_scratch(S::kScratchCampaignEditorCampaign, CAMPAIGN_SIZE, 8, Some(ee_screenscpp_cem_make)) }
}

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
    let c = str_direct::shim_c_text(file);
    let err = str_direct::scratch_handle(S::kScratchCampaignEditorKept).cast();
    // SAFETY: live campaign, NUL-terminated path, live UWideString error handle
    unsafe { crate::campaign::ee_campaign_load(cem_campaign(), c.as_ptr().cast::<c_char>(), err, true) as u32 }
}

/// `CEC.Save(kScratchCampaignEditorKept)`.
pub(crate) fn cem_save() -> u32 {
    let err = str_direct::scratch_handle(S::kScratchCampaignEditorKept).cast();
    // SAFETY: live campaign and live UWideString error handle
    unsafe { crate::campaign::ee_campaign_save(cem_campaign(), err) as u32 }
}

/// `EEScratch<FSPath*[2]>(kScratchCampaignEditorPaths)[0]->FindFile(CEC.GetCampaignName() + gCampaignExtension, kScratchCampaignEditorSpec)`.
pub(crate) fn cem_find_campaign() -> i64 {
    let paths = plain::<[usize; 2]>(S::kScratchCampaignEditorPaths);
    // SAFETY: live scratch paths slot; `FSPath` holds `mRust: *mut EeFsPath` past `UReferenceCounter` (16 bytes)
    let path0 = unsafe { ee_render::ge::cppobj::counted((*paths)[0]) as *mut EeFsPath };
    let name_w = str_direct::wide_at((cem_campaign() as usize + CAMPAIGN_NAME) as *const c_void);
    let ext_s = str_direct::g_ustring(gobj::gCampaignExtension.as_mut_ptr().cast());
    let mut joined = Vec::new();
    // SAFETY: live string handles
    unsafe {
        let nt = ee_uwstring_text(name_w);
        if !nt.is_null() {
            joined.extend_from_slice(core::ffi::CStr::from_ptr(nt).to_bytes());
        }
        let et = ee_ustring_text(ext_s);
        if !et.is_null() {
            joined.extend_from_slice(core::ffi::CStr::from_ptr(et).to_bytes());
        }
    }
    let name = TempStr::of(&joined);
    let out = plain::<*mut EeFsSpec>(S::kScratchCampaignEditorSpec);
    // SAFETY: live path, temporary string, scratch spec pointer slot
    unsafe { ee_fs_path_find_file(path0, &name.0, out, core::ptr::null_mut()) as i64 }
}

/// `archive->FindFile("Scenarios\\" + gU52A280 + EEShimText(text) + gScenarioExtension, kScratchCampaignEditorFile)`.
pub(crate) fn cem_archive_find(archive: usize, text: EeScreensShimText) -> i64 {
    let prefix_w = str_direct::g_wide(gobj::gU52A280.as_mut_ptr().cast());
    let ext_s = str_direct::g_ustring(gobj::gScenarioExtension.as_mut_ptr().cast());
    let mut joined = Vec::from(&b"Scenarios\\"[..]);
    // SAFETY: live global strings
    unsafe {
        let pt = ee_uwstring_text(prefix_w);
        if !pt.is_null() {
            joined.extend_from_slice(core::ffi::CStr::from_ptr(pt).to_bytes());
        }
    }
    let t = shim_bytes(text);
    let t_cut = &t[..t.iter().position(|&b| b == 0).unwrap_or(t.len())];
    joined.extend_from_slice(t_cut);
    // SAFETY: live global extension string
    unsafe {
        let et = ee_ustring_text(ext_s);
        if !et.is_null() {
            joined.extend_from_slice(core::ffi::CStr::from_ptr(et).to_bytes());
        }
    }
    let name = TempStr::of(&joined);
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
    let mut s = EeUStringObj::with_capacity(0);
    // SAFETY: temporary UString, C string, caller's out pointers
    unsafe {
        ee_ustring_assign_text(s.us(), c.as_ptr().cast::<c_char>());
        startup::ee_gamecpp_startup_load_sound(core::ptr::from_ref(&s).cast(), 0x31, sample.0, id.0, 0);
        s.free();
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
    // SAFETY: live server, file spec, save header, and caller's out id
    let checksum = unsafe { (*(header as *const persist_parts::EeGameSaveHeaderFields)).mChecksum } as u32;
    let send_to = crate::gamecpp::session_objs::ee_gamecpp_server_send_to_slot(slot);
    let mut out_id = 0u32;
    if ee_net_sv_xfer_file_to_client(sv, file, checksum, send_to, &mut out_id) == 0 && !id.0.is_null() {
        // SAFETY: caller's out id pointer is writable
        unsafe { *id.0 = out_id as u32 };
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
    // SAFETY: valid slice pointers for a C++ `std::vector<EETileCoordinate>` header
    let tiles_hdr: [*const [i32; 2]; 3] = unsafe {
        [long_tiles.as_ptr(), long_tiles.as_ptr().add(long_tiles.len()), long_tiles.as_ptr().add(long_tiles.capacity())]
    };
    let mut corners = vec![0 as i32; long_tiles.len()];
    // SAFETY: valid slice pointers for a C++ `std::vector<long>` header
    let corners_hdr: [*const i32; 3] =
        unsafe { [corners.as_ptr(), corners.as_ptr().add(corners.len()), corners.as_ptr().add(corners.capacity())] };
    let world = r::g_rts();
    let world_player = world.mPlayers[player as usize];
    sys::ee_units_uu_pick_wall_pieces(world.mMap as usize as u64, tiles_hdr.as_ptr() as usize as u64, &mut corners);
    let args = ee_sim::units::ghost_make::EeUnitsGhostWalls {
        tiles: tiles_hdr.as_ptr().cast(),
        corners: corners_hdr.as_ptr().cast(),
        technology: technology as i64,
        player: world_player.cast(),
        rotation: 0.0,
    };
    sys::ee_units_ghost_build_walls(&args);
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
        ee_base::ustring::ee_ustring_copy_text((*act).file_name.rec, name.ptr.cast(), 0, name.len as u32, 0, true);
        ee_base::ustring::ee_ustring_copy_text(
            (*act).description.rec,
            description.ptr.cast(),
            0,
            description.len as u32,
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
    // SAFETY: `kScratchMFTile` is an `EETileCoordinate` (`[c_long; 2]`)
    let tile = unsafe { *plain::<[i32; 2]>(S::kScratchMFTile) };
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
    let data = if payload.len == 0 || payload.ptr.is_null() {
        &[][..]
    } else {
        unsafe { core::slice::from_raw_parts(payload.ptr, payload.len) }
    };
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

/// `gTextureManager->LoadTexture(EEShimString(name), *description)`.
pub(crate) fn texture_load(name: EeScreensShimText, description: usize) -> usize {
    let c = str_direct::shim_c_text(name);
    let tm_ptr = get!(gTextureManager) as *const *mut EeGeTextureManager;
    // SAFETY: live `gTextureManager` (its first member is `mRust`), C string, live description
    unsafe {
        ee_ge_texman_load(*tm_ptr, c.as_ptr().cast::<c_char>(), description as *const EeGeTextureDescription) as usize
    }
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
    // SAFETY: live copied options (`EeAppOptionsFields` is its base)
    unsafe { (*(es_direct::lobby_copy() as *mut crate::app::game_options::EeAppOptionsFields)).mLoadType = 0 };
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
    // SAFETY: live save game header
    unsafe { (*(header as *const persist_parts::EeGameSaveHeaderFields)).mNumPlayers.wrapping_sub(1) as i32 }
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

// ---- display, post-game window, screens calls, mouse entities, PDCS, debug sound, texts, editor start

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

fn form_window_size(form: usize, height: bool) -> u32 {
    let mgr = direct::manager_of(form as Cpp);
    let rast = direct::manager_call(mgr, M::Rasterizer, 0, 0, 0) as usize;
    let screen = direct::manager_call(mgr, M::Screen, 0, 0, 0) as u32;
    // SAFETY: live rasterizer and screen's window (`GEWindow` holds `mRust` at offset 0)
    unsafe {
        let win = (*ee_ge_rast_screen(rast_rust(rast), screen)).window as usize;
        let rust_win = cppobj::plain::<EeGeWin>(win);
        if rust_win.is_null() {
            0
        } else {
            ee_ge_win_size(rust_win, height) as u32
        }
    }
}

pub(crate) fn pgs_window_width(form: usize) -> u32 {
    form_window_size(form, false)
}

pub(crate) fn pgs_window_height(form: usize) -> u32 {
    form_window_size(form, true)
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
    let wide = || EeUWideStringObj { rec: ee_uwstring_new() };
    // SAFETY: all zero pointers/numbers except `mForm`
    let mut o: EeScreensFormCallObjects = unsafe { core::mem::zeroed() };
    o.mForm = ptr::<c_void>(form as usize);
    let mut call = FormCallHead { o, text: wide(), name: wide(), chat: wide() };
    main_form_ffi::ee_screens_main_form_entity_group(core::ptr::from_mut(&mut call).cast(), group as i32 as i64);
    // SAFETY: temporary strings made above
    unsafe {
        ee_uwstring_delete(call.text.rec);
        ee_uwstring_delete(call.name.rec);
        ee_uwstring_delete(call.chat.rec);
    }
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

/// `gISMouse->GetEntity(kScreensAxes[axis & 3], kScratchScreensMouse)`.
pub(crate) fn sc_mouse_entity_load(axis: u32) {
    // SAFETY: system mouse and plain pointer scratch slot
    unsafe {
        ee_input_mouse_entity(
            system_mouse(),
            SCREENS_AXES[(axis & 3) as usize],
            plain::<*const EeInputEntity>(S::kScratchScreensMouse),
        )
    };
}

pub(crate) fn sc_mouse_entity_value() -> i64 {
    ee_input_entity_value(ptr_slot(S::kScratchScreensMouse) as *const EeInputEntity) as i64
}

pub(crate) fn sc_mouse_entity_normalized() -> i64 {
    ee_input_entity_normalized_value(ptr_slot(S::kScratchScreensMouse) as *const EeInputEntity) as i64
}

fn pdcs_control(index: u32) -> Cpp {
    let mgr = direct::manager_of(core::ptr::null_mut());
    let form = direct::form_by_id(mgr, EEFormID::kFormPredefinedCiv as u32);
    direct::control(form, index)
}

/// `EEScreensPdcsControl(4)->DeleteAllEntries()`.
pub(crate) fn sc_pdcs_clear_stats() {
    direct::list_op(pdcs_control(4), EeUiOp::ListDeleteAll, 0, 0, 0);
}

/// `EEScreensPdcsControl(3)->ResetSelection()`.
pub(crate) fn sc_pdcs_reset() {
    direct::list_call(pdcs_control(3), EeUiListCall::ChangeSelectionIndex, 0, 0);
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
        o: EeScreensManagerCallObjects { mManager: ptr::<c_void>(manager as usize), mMouse: core::ptr::null() },
        names: [wide(), wide()],
    };
    crate::screens::ui_manager_ffi::ee_screens_ui_manager_start_editor(core::ptr::from_mut(&mut call).cast());
    // SAFETY: temporary strings made above
    unsafe {
        ee_uwstring_delete(call.names[0].rec);
        ee_uwstring_delete(call.names[1].rec);
    }
}

// ---- Batch 2: dialog, hud_ctl, shell host cases, icon bar, shell/bars/sf shims

/// `gScreenIndex`.
pub(crate) fn screen_index() -> u32 {
    // SAFETY: live C++ global `unsigned long gScreenIndex`
    unsafe { *(gobj::gScreenIndex.0 as *const u32) }
}

/// `UIControl::SetRectangle(GERectangle(left, top, right, bottom))`.
pub(crate) fn control_set_rect(ctl: Cpp, left: f32, top: f32, right: f32, bottom: f32) {
    let fields = direct::fields(ctl);
    if fields.is_null() {
        return;
    }
    let mut f = [bottom, left, right, top];
    // SAFETY: live control and its record
    unsafe { ee_ui::controlobj::ee_ui_control_set_rectangle(fields, ctl, f.as_mut_ptr()) };
}

/// `UIControl::SetRectangle(r)`.
pub(crate) fn control_set_rect_ge(ctl: Cpp, r: ee_base::math::types::GeRectangle) {
    control_set_rect(ctl, r.left, r.top, r.right, r.bottom);
}

/// `gUserInterface->SwitchToForm(form)` (`Post(0x414, form)`).
pub(crate) fn ui_switch_to_form(form: Cpp) {
    ui_post(0x414, form as usize, 0);
}

/// `gUserInterface->CloseForm(form)` (`Post(0x419, form)`).
pub(crate) fn ui_close_form(form: Cpp) {
    ui_post(0x419, form as usize, 0);
}

/// `font->GetHeight()` (`ee_ge_font_value(font->mRust, Height)`).
pub(crate) fn font_height(font: usize) -> i32 {
    use ee_render::ge::smallobj::{ee_ge_font_value, EeGeFont, EeGeFontValue};
    if font == 0 {
        return 0;
    }
    // SAFETY: live `GEFont` (`UReferenceCounter` subclass; `mRust` via `cppobj::counted`)
    unsafe {
        let f = cppobj::counted::<EeGeFont>(font);
        ee_ge_font_value(f, EeGeFontValue::Height)
    }
}

/// `EE_SCREENS_DLG_LINE_HEIGHT`: `gFontTahoma12->GetHeight()`.
pub(crate) fn dlg_line_height() -> u32 {
    font_height(get!(gFontTahoma12) as usize) as u32
}

/// `EE_SCREENS_DLG_PLACE`: `slot->SetRectangle(EEScratch<GERectangle>(kScratchDialogRectangle))`.
pub(crate) fn dlg_place(ctl: Cpp) {
    // SAFETY: plain scratch rectangle slot
    let r = unsafe { *plain::<ee_base::math::types::GeRectangle>(S::kScratchDialogRectangle) };
    control_set_rect_ge(ctl, r);
}

/// `dialog->SetLayout(EEScratch<UILayoutUtility>(kScratchDialogLayout))`.
pub(crate) fn dlg_box_set_layout(dialog: usize) {
    // SAFETY: plain scratch layout slot (`UILayoutUtility` derives solely from `ee_ui::Layout`)
    let l = unsafe { *plain::<ee_ui::Layout>(S::kScratchDialogLayout) };
    let packed = ee_ui::lle_form::ee_ui_form_pack_types(l.left_type, l.right_type, l.top_type, l.bottom_type);
    let mut f = [l.left_offset, l.right_offset, l.top_offset, l.bottom_offset];
    direct::form_call_f(dialog as Cpp, ee_ui::formobj::EeUiFormCall::SetLayout, packed, 0, &mut f);
}

/// `bg->SetScale(win_w / 1024.0, win_h / 768.0)`.
pub(crate) fn dlg_scale_background(background: usize) {
    let sx = crate::screens::obj_direct::window_size(false) as f32 * (1.0 / 1024.0);
    let sy = crate::screens::obj_direct::window_size(true) as f32 * (1.0 / 768.0);
    with_rec!(background, Background, crate::screens::hud_fields::EeScreensBackgroundFields, |r| {
        r.mScaleX = sx;
        r.mScaleY = sy;
    });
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

fn ga_tail(action: usize) -> *mut GaTail {
    let base = rec::<crate::screens::game_actions::EeScreensGaFields>(action, Rec::Action) as usize;
    (base + core::mem::size_of::<crate::screens::game_actions::EeScreensGaFields>()) as *mut GaTail
}

/// `EEARust::mEdges = GERectangle(left, top, right, bottom)`.
pub(crate) fn ga_set_edges(action: usize, left: f32, top: f32, right: f32, bottom: f32) {
    // SAFETY: live `EEARust`
    unsafe { (*ga_tail(action)).edges = ee_base::math::types::GeRectangle { bottom, left, right, top } };
}

/// `ee_screenscpp_hud_ctl`'s remaining 5 cases (`EEUIRustControl::HostOp`).
pub(crate) fn hud_op(ctl: Cpp, op: u32, a: i64, f: &[f32]) -> Option<i64> {
    use crate::screens::command_units::{EE_SCREENS_CU_DELETE, EE_SCREENS_CU_ROTATE};
    use crate::screens::hud_ctl::{
        EE_SCREENS_HC_SET_BG_RECTANGLE, EE_SCREENS_HC_SET_RECTANGLE, EE_SCREENS_HC_UPDATE_MOUSE,
    };
    Some(match op {
        EE_SCREENS_HC_SET_RECTANGLE => {
            control_set_rect(ctl, f[0], f[1], f[2], f[3]);
            0
        }
        EE_SCREENS_HC_SET_BG_RECTANGLE => {
            let mut r = [f[3], f[0], f[2], f[1]];
            direct::control_call_f(ctl, ee_ui::controlobj::EeUiControlCall::SetBgRectangle, 0, 0, &mut r);
            0
        }
        EE_SCREENS_HC_UPDATE_MOUSE => {
            let p = Ge2DPoint { x: f[0], y: f[1] };
            // SAFETY: live control and point
            unsafe { sys::ee_ui_control_update_mouse(ctl, core::ptr::from_ref(&p).cast()) as i64 }
        }
        EE_SCREENS_CU_ROTATE => {
            let act =
                with_rec!(ctl as usize, CommandUnits, crate::screens::hud_fields::EeScreensCommandUnitsObjects, |r| r
                    .mRotateAction
                    as usize);
            let sew = with_rec!(act, Action, crate::screens::game_actions::EeScreensGaFields, |r| r.mAction.clone());
            if let Some(sew) = sew {
                crate::screens::editor_whole_ffi::ee_screens_sew_rotate(&sew, f[0]);
            }
            0
        }
        EE_SCREENS_CU_DELETE => {
            let id = r::rts(a as usize).mUnitID as i32;
            sea_new_and_release(crate::screens::editor_whole::EE_SCREENS_SEW_DELETE_UNIT, [id, 0, 0, 0]);
            0
        }
        _ => return None,
    })
}

/// The live scenario editor form's Rust object (`EEUIFScenarioEditor::mRust`).
fn se_rust() -> *const crate::screens::editor_form_ffi::EeScreensSeForm {
    crate::screens::editor_form_ffi::editor_rust()
}

/// `editor->GetTab(tab_index)` (`ee_screens_segr_tab(GetSlot(GROUP + tab))`).
fn se_tab(tab_index: i32) -> *mut c_void {
    use crate::screens::editor_form::EE_SCREENS_SEFM_GROUP;
    // SAFETY: live editor form's tab group slot
    unsafe {
        let group = crate::screens::editor_form_ffi::ee_screens_sefm_get(
            se_rust(),
            EE_SCREENS_SEFM_GROUP.wrapping_add(tab_index as u32),
        );
        crate::screens::editor_groups_ffi::ee_screens_segr_tab(group as *const _)
    }
}

fn se_player_call(what: u32, a: u32, b: u32) {
    let tab = se_tab(crate::screens::editor_ids::EE_SCREENS_SE_EDITOR_TAB_PLAYERS);
    // SAFETY: live player tab
    unsafe {
        crate::screens::editor_players_ffi::ee_screens_sepl_call(tab.cast(), what, a, b);
    }
}

fn se_unit_call(what: u32, a: i32, p: *mut c_void) {
    let tab = se_tab(crate::screens::editor_ids::EE_SCREENS_SE_EDITOR_TAB_UNITS);
    // SAFETY: live unit tab
    unsafe {
        crate::screens::editor_unit_ffi::ee_screens_seun_call(tab.cast(), what, a, 0.0, 0.0, p);
    }
}

fn se_trigger_tab() -> *const crate::screens::editor_tscreen_ffi::EeScreensSeTriggerTab {
    se_tab(crate::screens::editor_ids::EE_SCREENS_SE_EDITOR_TAB_TRIGGERS).cast()
}

/// `ee_screenscpp_shell`'s Rust-answerable cases (25 of 27; only `PAINT_NEW` and `SE_DIPLOMACY` stay C++).
pub(crate) fn shell_case(c: usize, op: u32, a: i64, b: i64, f: &mut [f32; 4]) -> Option<i64> {
    unsafe {
        use crate::screens::editor_ids::EE_SCREENS_SE_TRIGGER_SCREEN_OBJECT;
        use crate::screens::editor_object::EE_SCREENS_SEOB_UPDATE_SELECTION;
        use crate::screens::editor_players_ffi::{
            EE_SCREENS_SEPL_COPY_FIRST_TO_ALL, EE_SCREENS_SEPL_FILL_TECH_LISTS, EE_SCREENS_SEPL_SELECT_PAGE,
            EE_SCREENS_SEPL_SET_PLAYER_COUNT,
        };
        use crate::screens::editor_seplx::EeScreensSeBrushGroup;
        use crate::screens::editor_tscreen::{EE_SCREENS_SETS_SCREEN_REFRESH, EE_SCREENS_SETS_SCREEN_STORE};
        use crate::screens::editor_tscreen_ffi::EE_SCREENS_SETS_REFRESH_SCREEN;
        use crate::screens::editor_unit_ffi::EE_SCREENS_SEUN_SELECT;
        use crate::screens::shells::{
            EE_SCREENS_SH_BG_PLAYER_COLOR, EE_SCREENS_SH_BRUSH_SIZE, EE_SCREENS_SH_COPY_FIRST_TO_ALL,
            EE_SCREENS_SH_OBJECT_STORE, EE_SCREENS_SH_OBJECT_UPDATE_SELECTION, EE_SCREENS_SH_SELECTION_INDEX,
            EE_SCREENS_SH_TRIGGER_JUMP, EE_SCREENS_SH_TRIGGER_REFRESH, EE_SCREENS_SH_TRIGGER_REFRESH_SCREEN,
        };
        use crate::screens::shells_dialog::EE_SCREENS_SH_CLOSE_FORM;
        use crate::screens::shells_editor::{
            EE_SCREENS_SH_FILL_TECH_LISTS, EE_SCREENS_SH_PLAYER_PAGE, EE_SCREENS_SH_SET_PLAYER_COUNT,
        };
        use crate::screens::shells_paint::{
            EE_SCREENS_SH_ACTION_POST, EE_SCREENS_SH_BRUSH_GROUP_SIZE, EE_SCREENS_SH_BRUSH_HIGHLIGHT,
            EE_SCREENS_SH_CAPTURE_MOUSE, EE_SCREENS_SH_MAP_HALF, EE_SCREENS_SH_PAINT_NEW, EE_SCREENS_SH_SCROLL_EDGES,
            EE_SCREENS_SH_TERRAIN_RUST,
        };
        use crate::screens::shells_seditor::{EE_SCREENS_SH_SE_ACTION_POST, EE_SCREENS_SH_SE_DIPLOMACY};
        use crate::screens::shells_unit::{
            EE_SCREENS_SH_DELETE_UNIT, EE_SCREENS_SH_EDITOR_TEXTURE, EE_SCREENS_SH_ENTER_KEY,
            EE_SCREENS_SH_UNIT_SELECT_TYPE,
        };
        let ctl = c as Cpp;
        Some(match op {
            EE_SCREENS_SH_BG_PLAYER_COLOR => {
                let mut rgb = [0.0f32; 3];
                ee_data::tables::ee_data_player_color(a as u32 as usize, 0, &mut rgb);
                direct::control_set_bg(ctl, true, [rgb[0], rgb[1], rgb[2], 0.0]);
                0
            }
            EE_SCREENS_SH_SELECTION_INDEX => {
                direct::combo_call(ctl, ee_ui::comboobj::EeUiComboCall::Selection, 0, 0).unwrap_or(0) as u32 as i64
            }
            EE_SCREENS_SH_PLAYER_PAGE => {
                se_player_call(EE_SCREENS_SEPL_SELECT_PAGE, a as u32, 0);
                0
            }
            EE_SCREENS_SH_FILL_TECH_LISTS => {
                se_player_call(EE_SCREENS_SEPL_FILL_TECH_LISTS, 0, 0);
                0
            }
            EE_SCREENS_SH_SET_PLAYER_COUNT => {
                se_player_call(EE_SCREENS_SEPL_SET_PLAYER_COUNT, a as u32, 0);
                0
            }
            EE_SCREENS_SH_UNIT_SELECT_TYPE => {
                se_unit_call(EE_SCREENS_SEUN_SELECT, 0, core::ptr::null_mut());
                0
            }
            EE_SCREENS_SH_ENTER_KEY => {
                // SAFETY: UIControl::Key(EeUiKey::Enter) is a live ISEntity*
                let key = { *ee_ui::lle_control::ee_ui_key_slot(ee_ui::lle_control::EeUiKey::Enter) };
                (ee_input_entity_value(key.cast()) != 0) as i64
            }
            EE_SCREENS_SH_DELETE_UNIT => {
                sea_new_and_release(crate::screens::editor_whole::EE_SCREENS_SEW_DELETE_UNIT, [a as i32, 0, 0, 0]);
                0
            }
            EE_SCREENS_SH_EDITOR_TEXTURE => {
                // SAFETY: live editor form's button texture slot
                {
                    crate::screens::editor_form_ffi::ee_screens_sefm_get(
                        se_rust(),
                        crate::screens::editor_form::EE_SCREENS_SEFM_BUTTON_TEXTURE,
                    ) as i64
                }
            }
            EE_SCREENS_SH_CLOSE_FORM => {
                ui_close_form(a as Cpp);
                0
            }
            EE_SCREENS_SH_MAP_HALF => {
                f[0] = r::world_map_rts().mF1955F4;
                0
            }
            EE_SCREENS_SH_SCROLL_EDGES => {
                ga_set_edges(a as usize, f[0], f[1], f[2], f[3]);
                0
            }
            EE_SCREENS_SH_CAPTURE_MOUSE => {
                direct::control_call(ctl, ee_ui::controlobj::EeUiControlCall::CaptureMouse, 0, 0);
                0
            }
            EE_SCREENS_SH_SE_DIPLOMACY => {
                crate::screens::editor_seplx::ee_screens_sepl_diplomacy_show(ctl, a as u32, b != 0);
                0
            }
            EE_SCREENS_SH_ACTION_POST | EE_SCREENS_SH_SE_ACTION_POST => {
                crate::screens::actions_ffi::ee_screens_actions_post(ptr::<c_void>(a as usize));
                0
            }
            EE_SCREENS_SH_BRUSH_HIGHLIGHT => {
                let bg = crate::screens::editor_form_ffi::manager_editor_brush_group() as *mut EeScreensSeBrushGroup;
                // SAFETY: live brush group
                crate::screens::editor_seplx::ee_screens_sebr_group_highlight(bg, f[0], f[1], a != 0);
                0
            }
            EE_SCREENS_SH_BRUSH_GROUP_SIZE => {
                // SAFETY: live brush group
                (*(a as *const EeScreensSeBrushGroup)).brush_size as i64
            }
            EE_SCREENS_SH_TERRAIN_RUST => {
                // SAFETY: live editor tab group
                crate::screens::editor_groups_ffi::ee_screens_segr_tab(a as *const _) as i64
            }
            EE_SCREENS_SH_PAINT_NEW => {
                // SAFETY: allocates `EEARust(EDITOR_PAINT)` and sets its `mPaint` record
                {
                    let p = crate::gamecpp::game_actions_cpp_host::ga_new(
                        crate::screens::game_actions::EE_SCREENS_GA_EDITOR_PAINT,
                    );
                    let fields = rec::<crate::screens::game_actions::EeScreensGaFields>(p as usize, Rec::Action);
                    (*fields).mPaint =
                        Some(crate::screens::editor_actions_ffi::ee_screens_sea_paint_new(a as u32, b as i8 as i32, 0));
                    p as i64
                }
            }
            EE_SCREENS_SH_TRIGGER_REFRESH => {
                // SAFETY: live trigger tab
                {
                    crate::screens::editor_tscreen_ffi::ee_screens_sets_sub_call(
                        se_trigger_tab(),
                        a as i32 as u32,
                        EE_SCREENS_SETS_SCREEN_REFRESH,
                        0.0,
                        0.0,
                    );
                }
                0
            }
            EE_SCREENS_SH_TRIGGER_REFRESH_SCREEN => {
                // SAFETY: live trigger tab
                {
                    crate::screens::editor_tscreen_ffi::ee_screens_sets_call(
                        se_trigger_tab(),
                        EE_SCREENS_SETS_REFRESH_SCREEN,
                        0,
                        0.0,
                        0.0,
                        core::ptr::null_mut(),
                    );
                }
                0
            }
            EE_SCREENS_SH_TRIGGER_JUMP => {
                crate::screens::editor_trigx_ffi::ee_screens_trgx_trigger_jump(a as u32, b as u32);
                0
            }
            EE_SCREENS_SH_OBJECT_UPDATE_SELECTION => {
                // SAFETY: live trigger tab
                {
                    crate::screens::editor_tscreen_ffi::ee_screens_sets_sub_op(
                        se_trigger_tab(),
                        EE_SCREENS_SE_TRIGGER_SCREEN_OBJECT as u32,
                        EE_SCREENS_SEOB_UPDATE_SELECTION,
                        0,
                        0,
                    );
                }
                0
            }
            EE_SCREENS_SH_OBJECT_STORE => {
                // SAFETY: live trigger tab
                {
                    crate::screens::editor_tscreen_ffi::ee_screens_sets_sub_call(
                        se_trigger_tab(),
                        EE_SCREENS_SE_TRIGGER_SCREEN_OBJECT as u32,
                        EE_SCREENS_SETS_SCREEN_STORE,
                        0.0,
                        0.0,
                    );
                }
                0
            }
            EE_SCREENS_SH_COPY_FIRST_TO_ALL => {
                se_player_call(EE_SCREENS_SEPL_COPY_FIRST_TO_ALL, 0, 0);
                0
            }
            EE_SCREENS_SH_BRUSH_SIZE => {
                // SAFETY: live brush group
                (*(a as *mut EeScreensSeBrushGroup)).brush_size = b as i32 as u32;
                0
            }
            _ => return None,
        })
    }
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

/// `button->GetTexture()` (`EeGameButton.members.mTexture`).
pub(crate) fn button_texture(button: usize) -> usize {
    // SAFETY: live `EEButtonObject` (`EeGameButton`)
    unsafe { (*(button as *const crate::gamecpp::db_media::EeGameButton)).members.mTexture as usize }
}

pub(crate) fn ib_icon_texture(p: usize, button: usize) {
    let bmp = crate::screens::uit_direct::shell_slot(p, 0);
    let scr = crate::screens::obj_direct::sh_screen_index(p);
    crate::screens::obj_direct::bitmap_set_texture(bmp, button_texture(button), scr);
}

pub(crate) fn ib_icon_face(p: usize, button: usize, left: f32, top: f32, right: f32, bottom: f32) {
    let bmp = crate::screens::uit_direct::shell_slot(p, 0);
    let rect = ee_base::math::types::GeRectangle { bottom, left, right, top };
    crate::gamecpp::db_media::ee_gamecpp_db_button_bitmap(
        ptr::<c_void>(button as usize),
        true,
        ptr::<c_void>(bmp as usize),
        core::ptr::from_ref(&rect).cast(),
        screen_index(),
    );
}

// ---- shell / bars / sf shims

/// `EEShellText(control, which)`: the shell control's `GEText*` by its `EeUiControlKind`.
fn shell_text(control: usize, which: u32) -> *mut ee_render::ge::smallobj::EeGeText {
    use ee_ui::buttonobj::EeUiButtonCall as B;
    use ee_ui::controlobj::EeUiControlKind as K;
    let c = control as Cpp;
    let kind = direct::with_fields(c, |r| r.mControlKind).unwrap_or(K::Plain);
    let ge_text_cpp: usize = match kind {
        K::ShellButton => direct::button_call(c, B::Text, 0, 0).unwrap_or(0) as usize,
        K::ShellRadio | K::ShellCheck => {
            if which != 0 {
                let lbl = direct::button_call(c, B::TextLabel, 0, 0).unwrap_or(0) as Cpp;
                direct::label_call(lbl, ee_ui::labelobj::EeUiLabelCall::Text, 0, 0).unwrap_or(0) as usize
            } else {
                direct::button_call(c, B::Text, 0, 0).unwrap_or(0) as usize
            }
        }
        K::ShellCombo => direct::combo_ge_text(c) as usize,
        K::ShellList => direct::list(c).map_or(0, |list| list.text(0)),
        K::ShellEdit => direct::edit_call(c, ee_ui::editobj::EeUiEditCall::Text, 0, 0).unwrap_or(0) as usize,
        _ => 0,
    };
    if ge_text_cpp == 0 {
        return core::ptr::null_mut();
    }
    // SAFETY: live `GEText` (its one member: its Rust `*mut EeGeText`)
    unsafe { *(ge_text_cpp as *const *mut ee_render::ge::smallobj::EeGeText) }
}

pub(crate) fn shell_text_fg(control: usize, which: u32, red: f32, green: f32, blue: f32) {
    let t = shell_text(control, which);
    if t.is_null() {
        return;
    }
    // SAFETY: live `EeGeText`
    unsafe {
        let c = ee_render::ge::smallobj::ee_ge_text_color(t, true);
        *c = red;
        *c.add(1) = green;
        *c.add(2) = blue;
    }
}

pub(crate) fn shell_text_transparent(control: usize, which: u32) {
    let t = shell_text(control, which);
    if !t.is_null() {
        // SAFETY: live `EeGeText`
        unsafe { ee_render::ge::smallobj::ee_ge_text_set_transparent(t, true) };
    }
}

pub(crate) fn button_set_face(button: usize, bitmap: usize, control: usize) {
    let rect = direct::with_fields(control as Cpp, |r| r.mRectangle).unwrap_or_default();
    crate::gamecpp::db_media::ee_gamecpp_db_button_bitmap(
        ptr::<c_void>(button as usize),
        true,
        ptr::<c_void>(bitmap as usize),
        core::ptr::from_ref(&rect).cast(),
        screen_index(),
    );
}

fn tile_height(tile: usize) -> f32 {
    // SAFETY: live `Tile`
    unsafe { (*(tile as *const ee_sim::world::Tile)).height() }
}

pub(crate) fn shim_tile_height() -> f32 {
    tile_height(ptr_slot(S::kScratchUIShellShimTile))
}

pub(crate) fn map_tile_load(x: u32, y: u32) {
    let map = r::world_rts(r::g_world()).mMap as usize;
    let tile = crate::gamecpp::map::map_tile(map, x as i64, y as i64);
    // SAFETY: plain pointer scratch slot
    unsafe { *plain::<usize>(S::kScratchShimMapTile) = tile };
}

pub(crate) fn shim_map_tile_exists() -> bool {
    ptr_slot(S::kScratchShimMapTile) != 0
}

pub(crate) fn shim_map_tile_height() -> f32 {
    tile_height(ptr_slot(S::kScratchShimMapTile))
}

pub(crate) fn sh_editor_player(selection: EeScreensShimULongOut) {
    // SAFETY: live editor form's player combo box
    unsafe {
        let combo_cpp = crate::screens::editor_form_ffi::ee_screens_sefm_get(
            se_rust(),
            crate::screens::editor_form::EE_SCREENS_SEFM_PLAYER_COMBO,
        ) as Cpp;
        if direct::is(direct::Kind::Combo, combo_cpp) {
            direct::combo_current_selection(combo_cpp, selection.0);
        }
    }
}

pub(crate) fn sh_tech_tree_move(a: i32, b: i32, c: i32, flag: bool) {
    sea_new_and_release(crate::screens::editor_whole::EE_SCREENS_SEW_TECH_TREE, [a, b, c, i32::from(flag)]);
}

pub(crate) fn sh_select_tab(_control: usize, tab: u8, page: i32) {
    // SAFETY: live editor form
    unsafe {
        crate::screens::editor_form_ffi::ee_screens_sefm_call(
            se_rust(),
            crate::screens::editor_form::EE_SCREENS_SEFM_SELECT_TAB,
            (tab as i32) | (page << 8),
            core::ptr::null_mut(),
            core::ptr::null(),
        );
    }
}

pub(crate) fn sh_tree_mark_player(tree: usize) {
    // SAFETY: live tech tree's player record
    let player = unsafe { (*crate::tech_tree::objects::tree_fields(tree)).mPlayer as u64 };
    // SAFETY: live player's RTS record
    let pid = unsafe { (*ee_sim::world::player_fields::rts_of(player)).mPlayerID as u32 };
    se_player_call(crate::screens::editor_players_ffi::EE_SCREENS_SEPL_MARK_CHANGED, pid, 0);
}

pub(crate) fn sh_list_insert(control: usize, text: usize, index: i64) {
    if let Some(list) = direct::list(control as Cpp) {
        // SAFETY: a NUL-terminated C string `text`
        unsafe { list.insert_text(text as *const c_char, index as u32 as usize, false) };
    }
}

pub(crate) fn sh_ghost_turns(index: u32) -> bool {
    let g = ee_sim::app::ghosts::ee_app_ghost_at(index as usize) as usize;
    let uc_ptr = r::ghost(g).mUnitClass as usize;
    let unit_type = r::uc(uc_ptr).mUnitType as usize;
    r::uc(r::uc_at(unit_type)).mAngularAcceleration > 0.0
}

fn ghost_transform(index: u32) -> *mut ee_base::math::types::GeTransformation {
    let g = ee_sim::app::ghosts::ee_app_ghost_at(index as usize) as usize;
    (g + core::mem::size_of::<ee_sim::units::obj_fields::EeUnitsGhostFields>())
        as *mut ee_base::math::types::GeTransformation
}

pub(crate) fn sh_tr_from_ghost(index: u32) {
    // SAFETY: live ghost transformation and plain scratch slot
    unsafe { *plain::<ee_base::math::types::GeTransformation>(S::kScratchShTransformation) = *ghost_transform(index) };
}

pub(crate) fn sh_tr_orient(angle: f32) {
    // SAFETY: plain scratch transformation slot
    unsafe {
        (*plain::<ee_base::math::types::GeTransformation>(S::kScratchShTransformation)).set_orientation(
            ee_base::math::transform::RotationOrder::Ypr,
            angle,
            0.0,
            0.0,
        );
    }
}

pub(crate) fn sh_tr_to_ghost(index: u32) {
    // SAFETY: live ghost transformation and plain scratch slot
    unsafe { *ghost_transform(index) = *plain::<ee_base::math::types::GeTransformation>(S::kScratchShTransformation) };
}

pub(crate) fn sh_editor_selected_count(_control: usize) -> u32 {
    // SAFETY: live editor form
    unsafe { crate::screens::editor_form_ffi::ee_screens_sefm_selected(se_rust(), -1) }
}

pub(crate) fn sh_editor_selected(_control: usize, index: u32) -> usize {
    // SAFETY: live editor form
    let id = unsafe { crate::screens::editor_form_ffi::ee_screens_sefm_selected(se_rust(), index as isize) };
    ee_sim::units::ffi::ee_units_resolve(id) as usize
}

pub(crate) fn sh_tr_from_unit(unit: usize) {
    let loc = r::with_units(|units| {
        let cid = units.get_by_handle(unit as u64).and_then(|u| u.unit.mComplexUnit).expect("live complex unit");
        units.get(cid).expect("live complex unit").physical_model.location
    });
    // SAFETY: plain scratch slot
    unsafe {
        *plain::<ee_base::math::types::GeTransformation>(S::kScratchShTransformation) = loc;
    }
}

pub(crate) fn sh_tr_to_unit(unit: usize) {
    let cx = r::complex_ptr(unit);
    let tr = plain::<ee_base::math::types::GeTransformation>(S::kScratchShTransformation);
    // SAFETY: live transformation scratch
    let m = unsafe { (*tr).m };
    ee_sim::units::u12a_small::game::ee_units_cu_set_transformation(cx as usize as u64, &m, true);
}

const SH_KEYS: [u32; 3] = [
    ee_base::lle_enums::ISKeyCode::kKeyComma as u32,
    ee_base::lle_enums::ISKeyCode::kKeyPeriod as u32,
    ee_base::lle_enums::ISKeyCode::kKeySpace as u32,
];

pub(crate) fn sh_key_load(which: u32) -> i64 {
    let slot = plain::<*const EeInputEntity>(S::kScratchShKey);
    // SAFETY: live system keyboard and scratch slot
    unsafe {
        ee_base::input::ffi::ee_input_keyboard_entity(
            ee_base::input::system::system_keyboard(),
            SH_KEYS[which as usize],
            slot,
        ) as i64
    }
}

pub(crate) fn sh_key_just_pressed() -> bool {
    let e = ptr_slot(S::kScratchShKey) as *const EeInputEntity;
    ee_base::input::ffi::ee_input_entity_just_pressed(e)
}

pub(crate) fn sh_key_just_unpressed() -> bool {
    let e = ptr_slot(S::kScratchShKey) as *const EeInputEntity;
    ee_base::input::ffi::ee_input_entity_just_unpressed(e)
}

pub(crate) fn sh_key_value() -> i64 {
    let e = ptr_slot(S::kScratchShKey) as *const EeInputEntity;
    ee_input_entity_value(e) as i64
}

pub(crate) fn sh_screen_line(x: f32, y: f32) {
    let p = Ge2DPoint { x, y };
    let line = plain::<ee_base::math::types::Ge3DLine>(S::kScratchShLine);
    crate::gamecpp::map::ee_gamecpp_map_screen_line(&p, line);
}

/// `UIControlsTable::CreateBitmap(manager, rect, name_cstr, alpha, tex_rect)`.
pub(crate) fn table_create_bitmap(
    table: usize,
    manager: usize,
    rect: &ee_base::math::types::GeRectangle,
    pressed: bool,
) -> usize {
    let Some(rust) = direct::table(table as Cpp) else {
        return 0;
    };
    let d = ee_ui::tableobj::ee_ui_controls_table_data(&rust);
    // SAFETY: `rust` is a live `TableRef`, so `d.names` pointers remain valid for this call
    unsafe {
        let (name_cstr, alpha, tex_rect) = if pressed {
            (d.names[1], d.fields.pressed_has_alpha, &d.pressed_rect)
        } else {
            (d.names[0], d.fields.normal_has_alpha, &d.normal_rect)
        };
        let mut s = EeUStringObj::blank();
        ee_ustring_init_text(s.rec, name_cstr);
        let bmp = sys::ee_ui_table_create_bitmap(
            ptr::<c_void>(manager as usize),
            (rect as *const ee_base::math::types::GeRectangle).cast(),
            core::ptr::from_ref(&s).cast(),
            alpha,
            (tex_rect as *const ee_ui::rect::UiRect).cast(),
        ) as usize;
        s.free();
        bmp
    }
}

pub(crate) fn sf_normal_bitmap(table: usize, form: usize, left: f32, top: f32, right: f32, bottom: f32) -> usize {
    let mgr = direct::manager_of(form as Cpp) as usize;
    let rect = ee_base::math::types::GeRectangle { bottom, left, right, top };
    table_create_bitmap(table, mgr, &rect, false)
}

pub(crate) fn sf_bold_font(font: usize) -> usize {
    use ee_render::ge::smallobj::{ee_ge_font_name, ee_ge_font_value, EeGeFont, EeGeFontValue as V};
    // SAFETY: live `GEFont` (`UReferenceCounter` subclass; `mRust` via `cppobj::counted`)
    unsafe {
        let f = cppobj::counted::<EeGeFont>(font);
        let name = ee_ge_font_name(f);
        let style = (ee_ge_font_value(f, V::Style) as u32) | (ee_render::gestate::GEFontStyle::kFontStyleBold as u32);
        let quality = ee_ge_font_value(f, V::Quality) as u32;
        let size = ee_ge_font_value(f, V::Size) as u32;
        ee_ui::fonttableobj::ee_ui_font_tables(
            ee_ui::fonttableobj::EeUiFontsCall::FindOrCreateFont,
            name as isize,
            style as isize,
            quality as isize,
            size as isize,
            Some(sys::ee_ui_font_table_host),
        ) as usize
    }
}

pub(crate) fn sf_table_setup_text(table: usize, text: usize) {
    // SAFETY: live `UIControlsTable` and `GEText`
    unsafe { sys::ee_ui_table_setup_text(ptr::<c_void>(table as usize), ptr::<c_void>(text as usize)) };
}

pub(crate) fn bars_copy_text_rect(control: usize, out: crate::screens::game_cpp::EeScreensShimF32Out) {
    let ptr = direct::list_call(control as Cpp, EeUiListCall::CopyTextRectangle, 0, 0).unwrap_or(0)
        as *const ee_base::math::types::GeRectangle;
    if !ptr.is_null() {
        // SAFETY: live rectangle and caller's 4-float out buffer (`PutRect` writes `[left, top, right, bottom]`)
        unsafe {
            let r = *ptr;
            *out.0 = r.left;
            *out.0.add(1) = r.top;
            *out.0.add(2) = r.right;
            *out.0.add(3) = r.bottom;
        }
    }
}

pub(crate) fn bars_line_height(control: usize) -> u64 {
    direct::list_call(control as Cpp, EeUiListCall::LineHeight, 0, 0).unwrap_or(0) as u32 as u64
}

// ---- Batch 1: map background image, upgrade, command units, portrait, select units, unit hack, cursor

fn mb_image_attrs(kind: ee_render::gestate::GEImageFileType) -> i64 {
    use ee_render::ge::texobj::EeGeSurfaceDescription as SurfDesc;
    let file = ptr_slot(S::kScratchMBFile) as *mut c_void;
    let desc = plain::<SurfDesc>(S::kScratchMBDescription);
    let bits = plain::<u32>(S::kScratchMBBits);
    // SAFETY: live scratch file spec, surface description, and bit-depth out slot
    unsafe {
        ee_render::openformats::surface_file::surf_attributes(
            file,
            kind as u8,
            &mut (*desc).width,
            &mut (*desc).height,
            bits,
        ) as i64
    }
}

fn mb_image_load(kind: ee_render::gestate::GEImageFileType) -> i64 {
    let image = ptr_slot(S::kScratchMBImage) as *mut c_void;
    let file = ptr_slot(S::kScratchMBFile) as *mut c_void;
    // SAFETY: live scratch GESurface* and FSFileSpec*
    unsafe { ee_render::openformats::surface_file::surf_load(image, file, kind as u8) as i64 }
}

pub(crate) fn mb_attributes_png() -> i64 {
    mb_image_attrs(ee_render::gestate::GEImageFileType::kImageFilePNG)
}

pub(crate) fn mb_attributes_jpg() -> i64 {
    mb_image_attrs(ee_render::gestate::GEImageFileType::kImageFileJPG)
}

pub(crate) fn mb_load_png() -> i64 {
    mb_image_load(ee_render::gestate::GEImageFileType::kImageFilePNG)
}

pub(crate) fn mb_load_jpg() -> i64 {
    mb_image_load(ee_render::gestate::GEImageFileType::kImageFileJPG)
}

/// `EEUIBUpgradeCall` (ee/EEUIBUpgrade.h): pointers, then `mText`, then `mReason`.
#[repr(C)]
struct UpgradeCallHead {
    o: crate::screens::hud_fields::EeScreensUpgradeCallObjects,
    text: crate::screens::hud_direct::CppWide,
    reason: crate::screens::hud_direct::CppWide,
}

fn editor_first_selected_unit() -> usize {
    // SAFETY: live scenario editor form
    unsafe {
        if crate::screens::editor_form_ffi::ee_screens_sefm_selected(se_rust(), -1) == 0 {
            0
        } else {
            let id = crate::screens::editor_form_ffi::ee_screens_sefm_selected(se_rust(), 0);
            ee_sim::units::ffi::ee_units_resolve(id) as usize
        }
    }
}

pub(crate) fn upx_editor_unit(_call: usize, _a: i64, _b: i64) -> i64 {
    editor_first_selected_unit() as i64
}

pub(crate) fn up_editor_complex(_call: usize) -> usize {
    let u = editor_first_selected_unit();
    r::complex_of(u)
}

pub(crate) fn upx_text_name(call: usize, a: i64, _b: i64) {
    let c = call as *mut UpgradeCallHead;
    // SAFETY: live `EEUIBUpgradeCall`, live `EEUnit*` and `EEUIBUpgrade*`
    let btn = unsafe { (*c).o.mButton as usize };
    let attr = with_rec!(btn, Upgrade, crate::screens::hud_fields::EeScreensUpgradeFields, |f| f.mAttribute);
    let stats = ee_sim::ids::StatsHandle::opt_raw(r::un(a as usize).mStats);
    let uc = r::class_handle(r::stats_links(stats).mUnitClass);
    // SAFETY: live class fields and upgrade call string handle
    unsafe {
        if let Some(name) = ee_sim::units::improve::ee_units_improvement_name(r::uc(uc), attr) {
            ee_base::ustring::ee_uwstring_assign_text((*c).text.rec, name.as_ptr().cast());
        }
    }
}

pub(crate) fn upx_text_gain(call: usize, a: i64, b: i64) {
    let c = call as *mut UpgradeCallHead;
    // SAFETY: live `EEUIBUpgradeCall`
    let btn = unsafe { (*c).o.mButton as usize };
    let attr = with_rec!(btn, Upgrade, crate::screens::hud_fields::EeScreensUpgradeFields, |f| f.mAttribute);
    let stats = ee_sim::ids::StatsHandle::opt_raw(r::un(a as usize).mStats);
    let uc = r::class_handle(r::stats_links(stats).mUnitClass);
    // SAFETY: live unit class, upgrade table, stats, levels, and call text
    unsafe {
        let levels = (*(stats as *const ee_sim::world::UnitClassUpgrade)).levels();
        let gain = ee_sim::units::improve::ee_units_improve_gain_records(
            r::uc(uc),
            r::uc_links(uc).mImprovements.as_ptr().as_ref(),
            r::stats(stats),
            levels,
            b as i32,
            attr,
        );
        let text = format!(" + {gain}");
        crate::screens::hud_direct::wide_assign(&mut (*c).text, text.as_bytes());
    }
}

pub(crate) fn upx_upgrade(call: usize, a: i64, b: i64) {
    let c = call as *const UpgradeCallHead;
    // SAFETY: live `EEUIBUpgradeCall`
    let btn = unsafe { (*c).o.mButton as usize };
    let (attr, se) = with_rec!(btn, Upgrade, crate::screens::hud_fields::EeScreensUpgradeFields, |f| {
        (f.mAttribute, f.mScenarioEditor)
    });
    // SAFETY: plain C++ maker for `EEARust(EE_SCREENS_GA_UPGRADE)` and live unit
    unsafe {
        let action =
            crate::gamecpp::game_actions_cpp_host::ga_new(crate::screens::game_actions::EE_SCREENS_GA_UPGRADE) as usize;
        let fields = rec::<crate::screens::game_actions::EeScreensGaFields>(action, Rec::Action);
        crate::screens::game_actions_ffi::ee_screens_ga_upgrade_begin(
            fields,
            core::ptr::with_exposed_provenance_mut::<c_void>(a as usize),
            attr as i32,
            b != 0,
            !se,
        );
        crate::screens::obj_direct::ref_release(action);
    }
}

pub(crate) fn cu_model_new(cu: usize) {
    let mm_ptr = get!(gModelManager) as *const *mut ee_render::ge::manobj::EeGeModelManager;
    // SAFETY: live `gModelManager` (sole member `mRust`)
    let model = unsafe {
        ee_render::ge::manobj::ee_ge_modman_create(*mm_ptr, 2, 4, 1, 0, 1, 0, c"Unit Direction Model".as_ptr(), 1)
    };
    with_rec!(cu, CommandUnits, crate::screens::hud_fields::EeScreensCommandUnitsObjects, |f| f.mModel = model);
}

fn pt_unit(p: usize) -> usize {
    let id = with_rec!(p, Portrait, crate::screens::hud_fields::EeScreensPortraitFields, |f| f.mUnitID);
    ee_sim::units::ffi::ee_units_resolve(id) as usize
}

pub(crate) fn pt_unit_release(p: usize) {
    // SAFETY: live portrait unit
    ee_sim::units::cu_fwd_view::unit_dereference(pt_unit(p) as u64);
}

pub(crate) fn pt_unit_acquire(p: usize) {
    // SAFETY: live portrait unit
    ee_sim::units::cu_fwd_view::unit_reference(pt_unit(p) as u64);
}

pub(crate) fn pt_face_texture(p: usize) {
    let (bmp, btn) = with_rec!(p, Portrait, crate::screens::hud_fields::EeScreensPortraitFields, |f| {
        (f.mPortrait as usize, f.mButton as usize)
    });
    crate::screens::obj_direct::bitmap_set_texture(bmp, button_texture(btn), screen_index() as u32);
}

pub(crate) fn pt_face_bitmap(p: usize) {
    let (bmp, btn) = with_rec!(p, Portrait, crate::screens::hud_fields::EeScreensPortraitFields, |f| {
        (f.mPortrait as usize, f.mButton as usize)
    });
    button_set_face(btn, bmp, p);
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

pub(crate) fn pt_unit_building(p: usize) -> bool {
    let uc = r::unit_class(pt_unit(p));
    let cat = r::uc(uc).mCategory as usize;
    cat < 256
        && ee_sim::units::cls_dispatch::EE_UNIT_CLASS_BODIES[ee_sim::units::cls_dispatch::EE_UNITS_BODY_IS_BUILDING]
            [cat]
            == 1
}

pub(crate) fn pt_name_improvement(p: usize) {
    let u = pt_unit(p);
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

pub(crate) fn su_lasso_type(ctl: usize, unit: usize, mode: i64) {
    let lasso =
        with_rec!(ctl, SelectUnits, crate::screens::hud_fields::EeScreensSelectUnitsObjects, |f| f.mLasso as usize);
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

pub(crate) fn su_point_at(ctl: usize) {
    let (x, y) = crate::screens::uit_direct::sh_form_mouse(crate::screens::uit_direct::sh_control_form(ctl));
    let p = Ge2DPoint { x, y };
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
            crate::screens::game_cpp::ee_screens_shim_out(name.0, bytes.as_ptr(), bytes.len());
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

pub(crate) fn cur_mouse_over(ctx: usize) -> usize {
    direct::form_call(cursor_read(ctx).form, ee_ui::formobj::EeUiFormCall::MouseOverControl, 0, 0) as usize
}

pub(crate) fn cur_t_has_model(ctx: usize) -> bool {
    let gobj = crate::gamecpp::gameops_direct::un_get_model(cursor_read(ctx).target as usize, &[], &[]) as usize
        as *const crate::preload_media::EeGameGraphicObject;
    // SAFETY: live graphic object's `mModel`
    unsafe { !(*gobj).mModel.is_null() }
}

pub(crate) fn cur_t_default_point(ctx: usize, point: crate::screens::game_cpp::EeScreensShimF32Out) {
    let gobj = crate::gamecpp::gameops_direct::un_get_model(cursor_read(ctx).target as usize, &[], &[]) as usize
        as *const crate::preload_media::EeGameGraphicObject;
    // SAFETY: live graphic object's `mDefaultPoint` and caller's 3-float out buffer
    unsafe {
        let p = (*gobj).mDefaultPoint;
        *point.0 = p.x;
        *point.0.add(1) = p.y;
        *point.0.add(2) = p.z;
    }
}

pub(crate) fn cur_t_place(ctx: usize, x: f32, y: f32, z: f32, aim: crate::screens::game_cpp::EeScreensShimF32Out) {
    let target = cursor_read(ctx).target as u64;
    let loc = r::with_units(|units| {
        let cid = units.get_by_handle(target).and_then(|u| u.unit.mComplexUnit).expect("live complex unit");
        units.get(cid).expect("live complex unit").physical_model.location
    });
    let p = loc.apply_point(Ge3DPoint { x, y, z });
    // SAFETY: caller's 3-float out buffer
    unsafe {
        *aim.0 = p.x;
        *aim.0.add(1) = p.y;
        *aim.0.add(2) = p.z;
    }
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
    // SAFETY: live selected group, target complex unit, and scratch bool slot
    unsafe {
        let u = ee_sim::units::group_host::ee_units_group_unit(grp, index as i32);
        sys::ee_units_ucp_can_convert(u, target_cx, &mut *plain::<bool>(S::kScratchCurShielded))
    }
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

fn with_form_call(form: *mut c_void, init: impl FnOnce(&mut EeScreensFormCallObjects), f: impl FnOnce(*mut c_void)) {
    // SAFETY: zeroed pointer record + three fresh UWideString handles freed before return
    unsafe {
        let mut o: EeScreensFormCallObjects = core::mem::zeroed();
        o.mForm = form;
        init(&mut o);
        let mut head = FormCallHead {
            o,
            text: EeUWideStringObj { rec: ee_uwstring_new() },
            name: EeUWideStringObj { rec: ee_uwstring_new() },
            chat: EeUWideStringObj { rec: ee_uwstring_new() },
        };
        f(core::ptr::from_mut(&mut head).cast());
        ee_uwstring_delete(head.chat.rec);
        ee_uwstring_delete(head.name.rec);
        ee_uwstring_delete(head.text.rec);
    }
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
    // SAFETY: live scenario manager
    unsafe { (*ee_sim::scenario::entry::manager_fields()).mIsEndingCinematic }
}

pub(crate) fn mf_start_selection(call: usize) {
    let form = fc(call).o.mForm;
    let (x, y) = crate::screens::uit_direct::sh_form_mouse(form as usize);
    let ctl = direct::control(form, crate::screens::ui_ids::EEMainGameControl::kMainGameSelectUnits as u32);
    let fields = direct::with_fields(ctl, |f| f.mKindRecord).unwrap_or(core::ptr::null_mut());
    // SAFETY: live `EEUICSelectUnits` control and its record
    unsafe {
        crate::screens::hud_ctl_ffi::ee_screens_select_units(
            fields.cast(),
            ctl,
            crate::screens::select_units::EE_SCREENS_SU_DO_START,
            x,
            y,
        );
    }
}

pub(crate) fn mf_start_command(call: usize) {
    let form = fc(call).o.mForm;
    let (x, y) = crate::screens::uit_direct::sh_form_mouse(form as usize);
    let ctl = direct::control(form, crate::screens::ui_ids::EEMainGameControl::kMainGameCommandUnits as u32);
    let fields = direct::with_fields(ctl, |f| f.mKindRecord).unwrap_or(core::ptr::null_mut());
    // SAFETY: live `EEUICCommandUnits` control and its record
    unsafe {
        crate::screens::hud_ctl_ffi::ee_screens_command_units(
            fields.cast(),
            ctl,
            crate::screens::command_units::EE_SCREENS_CU_DO_START,
            x,
            y,
        );
    }
}

pub(crate) fn gate_preview(x: f32, y: f32, direction: EeScreensShimLongOut) {
    let p = Ge2DPoint { x, y };
    // SAFETY: live out direction
    let out = unsafe { &mut *direction.0 };
    sys::ee_units_ghost_body(
        ee_sim::units::ghost_body::EE_UNITS_GHOST_DO_PREVIEW_GATE,
        (0, core::ptr::from_ref(&p) as usize as u64),
        Some(out),
    );
}

pub(crate) fn mf_wall_update(call: usize) {
    let form = fc(call).o.mForm;
    let (x, y) = crate::screens::uit_direct::sh_form_mouse(form as usize);
    let wall: *mut crate::screens::mouse_modes::EeScreensBuildWallFields = &mut mf_objects(form).mBuildWall;
    with_form_call(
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
    let (x, y) = crate::screens::uit_direct::sh_form_mouse(form as usize);
    let gate: *mut crate::screens::mouse_modes::EeScreensBuildGateFields = &mut mf_objects(form).mBuildGate;
    with_form_call(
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
    // SAFETY: live out direction
    let out = unsafe { &mut *direction.0 };
    sys::ee_units_ghost_body(
        ee_sim::units::ghost_body::EE_UNITS_GHOST_DO_PREVIEW_GATE,
        (0, core::ptr::from_ref(&pos) as usize as u64),
        Some(out),
    );
}

pub(crate) fn mf_info_set_face(call: usize, bitmap: usize, portrait: usize) {
    let msg = fc(call).o.mMessage as *const ee_sim::scenario::elements::EESMDialogMessage;
    // SAFETY: live `EESMDialogMessage`
    let unit_type = unsafe { (*msg).mFields.mUnitType as u32 };
    let upgrade = r::player_upgrade(es_direct::current_player(), unit_type);
    let button = r::stats_links(upgrade).mButton;
    let rect = direct::with_fields(portrait as Cpp, |f| f.mRectangle).unwrap_or_default();
    let scr = crate::screens::obj_direct::sh_screen_index(portrait);
    crate::gamecpp::db_media::ee_gamecpp_db_button_bitmap(
        button.as_ptr().cast(),
        true,
        ptr::<c_void>(bitmap as usize),
        core::ptr::from_ref(&rect).cast(),
        scr as u32,
    );
}

pub(crate) fn ui_bitmap_set_bitmap(control: usize, bitmap: usize) {
    let fields = direct::with_fields(control as Cpp, |f| f.mKindRecord).unwrap_or(core::ptr::null_mut())
        as *mut ee_ui::mediaobj::EeUiBitmapFields;
    if !fields.is_null() {
        // SAFETY: live `UIBitmap` record
        unsafe {
            ee_ui::mediaobj::bitmap_call(
                fields,
                (*fields).mBitmapHost,
                ee_ui::mediaobj::EeUiBitmapCall::SetBitmap,
                bitmap as isize,
            );
        }
    }
}

pub(crate) fn mf_info_load_sound(call: usize, sample: EeScreensShimULongOut, length: EeScreensShimULongOut) {
    let msg = fc(call).o.mMessage as *const ee_sim::scenario::elements::EESMDialogMessage;
    let mut joined = Vec::from(&b"Sounds\\"[..]);
    // SAFETY: live `EESMDialogMessage::mSound`
    unsafe {
        let s = ee_uwstring_text((*msg).mSound.rec);
        if !s.is_null() {
            joined.extend_from_slice(core::ffi::CStr::from_ptr(s).to_bytes());
        }
    }
    let name = TempStr::of(&joined);
    // SAFETY: temporary `UString` and caller's out pointers
    unsafe {
        startup::ee_gamecpp_startup_load_sound(core::ptr::from_ref(&name.0).cast(), 0x31, sample.0, length.0, 1);
    }
}

pub(crate) fn mf_scroll_set_edges(call: usize, left: f32, top: f32, right: f32, bottom: f32) {
    let scroll = mf_objects(fc(call).o.mForm).mScroll as usize;
    ga_set_edges(scroll, left, top, right, bottom);
}

pub(crate) fn mf_wheel_zoom_new(call: usize, code: u32) {
    let ev = crate::screens::cpp_direct::screen_event_new(code);
    mf_objects(fc(call).o.mForm).mWheelZoom = ptr::<c_void>(ev as usize);
}

pub(crate) fn mf_grab_scroll_new(call: usize, code: u32) {
    crate::screens::camera_ffi::ee_screens_camera_grab_reset(code);
    let ev_code = if code != 0 {
        crate::screens::camera::EE_SCREENS_CAM_GRAB_EDITOR
    } else {
        crate::screens::camera::EE_SCREENS_CAM_GRAB_MAIN
    };
    let ev = crate::screens::cpp_direct::screen_event_new(ev_code);
    mf_objects(fc(call).o.mForm).mGrabScroll = ptr::<c_void>(ev as usize);
}

pub(crate) fn mf_unit_load(call: usize, unit: u32) {
    let pl = es_direct::current_player() as *mut c_void;
    fc(call).o.mUnit = sys::ee_rts_player_unit(pl, unit as u32);
}

pub(crate) fn mf_ghost_of_node(call: usize) {
    let node = fc(call).o.mNode as usize;
    // SAFETY: live tech node
    let unit_class = unsafe { (*crate::tech_tree::objects::node_data(node)).mUnitClass as i64 };
    let pl = es_direct::current_player() as *mut c_void;
    // SAFETY: live tech node and current player
    sys::ee_units_ghost_create(unit_class, pl, 0.0, 0);
}

pub(crate) fn mf_ghost_of_calamity(call: usize) {
    let kl = fc(call).o.mCalamity as usize;
    // SAFETY: live calamity class
    let unit_class = unsafe { (*r::kl_fields(kl)).mUnitClassIndex as i64 };
    let pl = es_direct::current_player() as *mut c_void;
    // SAFETY: live current player
    sys::ee_units_ghost_create(unit_class, pl, 0.0, 0);
}

pub(crate) fn mf_fps(call: usize) -> f32 {
    let mgr = direct::manager_of(fc(call).o.mForm);
    let scr = direct::manager_call(mgr, M::Screen, 0, 0, 0) as u32;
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
    let b = u8::from(value);
    // SAFETY: live `FSFile` (`EeFsSpec`)
    unsafe { ee_base::fs::cppfile::ee_fs_file_write(file as *mut EeFsSpec, &b, 1, core::ptr::null_mut()) as i64 }
}

pub(crate) fn mff_error_set(form: usize, index: u32, text: usize) {
    let strings = rec::<EeUWideStringObj>(form, Rec::MainFormStrings);
    // SAFETY: live `EEUIFMainGame::mStrings[index]` and `const UWideString*`
    unsafe {
        ee_uwstring_assign((*strings.add(index as usize)).rec, (*(text as *const EeUWideStringObj)).rec);
    }
}

pub(crate) fn mf_log_line(call: usize, index: i64) {
    let form = fc(call).o.mForm;
    let ctl = direct::control(form, crate::screens::main_form::EE_SCREENS_MF_CTL_ERROR_LOG as u32);
    if let Some(list) = direct::list(ctl) {
        let strings = rec::<EeUWideStringObj>(form as usize, Rec::MainFormStrings);
        // SAFETY: live error log list box and form error strings
        unsafe {
            let dst = ee_ui::listobj::ee_ui_list_line(&list, 0, index as u32 as usize) as *mut EeUWideStringObj;
            if !dst.is_null() {
                ee_uwstring_assign((*dst).rec, (*strings.add(index as usize)).rec);
            }
        }
        direct::control_call(ctl, ee_ui::controlobj::EeUiControlCall::SetDirty, 1, 0);
    }
}

pub(crate) fn mf_find_gate_wall(direction: EeScreensShimLongOut) -> bool {
    let tile = plain::<[i32; 2]>(S::kScratchMFTile);
    // SAFETY: live scratch tile coordinate and out direction
    let (packed, out) =
        unsafe { (((*tile)[0] as u32 as i64) | (((*tile)[1] as u32 as u64) << 32) as i64, &mut *direction.0) };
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

pub(crate) fn mf_label_player_color(call: usize, control: i64, player: i64) {
    let ctl = direct::control(fc(call).o.mForm, control as u32);
    let txt_cpp = direct::label_call(ctl, ee_ui::labelobj::EeUiLabelCall::Text, 0, 0).unwrap_or(0) as usize;
    if txt_cpp == 0 {
        return;
    }
    let col = crate::gamecpp::pcolor(player as usize);
    // SAFETY: live `GEText` (sole member `*mut EeGeText`)
    unsafe {
        let t = *(txt_cpp as *const *mut ee_render::ge::smallobj::EeGeText);
        let c = ee_render::ge::smallobj::ee_ge_text_color(t, true);
        *c = col[0];
        *c.add(1) = col[1];
        *c.add(2) = col[2];
    }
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
    let name_ptr = crate::gamecpp::player_name(player as usize);
    // SAFETY: live format string and player name
    let (fmt, name) = unsafe {
        let f = ee_uwstring_text(fmt_rec);
        let fb = if f.is_null() { &[][..] } else { core::ffi::CStr::from_ptr(f).to_bytes() };
        let nb = wstr::bytes(name_ptr);
        (fb.to_vec(), nb)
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

pub(crate) fn mf_lag_color(call: usize, control: i64, player: i64) {
    let ctl = direct::control(fc(call).o.mForm, control as u32);
    let fields = direct::with_fields(ctl, |f| f.mKindRecord).unwrap_or(core::ptr::null_mut())
        as *const ee_ui::mediaobj::EeUiBitmapFields;
    if fields.is_null() {
        return;
    }
    let pl = r::world_player(r::g_world(), player as usize);
    let col = crate::gamecpp::pcolor(pl);
    // SAFETY: live `UIBitmap` and `GEBitmap` (`mRust` at offset 0)
    unsafe {
        let bmp = (*fields).mBitmap;
        if !bmp.is_null() {
            let bmp_rust = cppobj::counted::<ee_render::ge::bmpobj::EeGeBitmap>(bmp as usize);
            let cp = col.as_ptr().cast::<c_void>();
            ee_render::ge::bmpobj::ee_ge_bmp_quad(
                bmp_rust,
                ee_render::ge::bmpobj::EeGeBmpQuadCall::SetColors,
                cp,
                cp,
                cp,
                cp,
            );
        }
    }
}

pub(crate) fn mf_has_instructions() -> bool {
    let scenario = r::g_fields().mScenarioManager.cast();
    let media = ee_sim::scenario::entry::manager_media(scenario) as *const EeUWideStringObj;
    // SAFETY: live `EEScenarioManager::mMediaStrings` (`mInstructions` is field 5)
    unsafe {
        let s = ee_uwstring_text((*media.add(5)).rec);
        !s.is_null() && *s != 0
    }
}

pub(crate) fn mf_create_error_lock(call: usize) {
    mf_objects(fc(call).o.mForm).mErrorCriticalSection = ee_base::ts::ee_ts_section_new().cast();
}

pub(crate) fn mf_calamity_load(call: usize, calamity: i64) {
    let mgr = crate::gamecpp::calamity_objects::calamity_manager() as *mut c_void;
    fc(call).o.mCalamity = crate::gamecpp::calamity_objects::ee_gamecpp_calamity_class_of(mgr, calamity as u32);
}

pub(crate) fn mf_bg_texture(call: usize, background: i64, texture: i64) {
    let bg = direct::form_call(
        fc(call).o.mForm,
        ee_ui::formobj::EeUiFormCall::BackgroundById,
        background as u32 as isize,
        0,
    ) as Cpp;
    let media = fc(call).o.mMedia as *const crate::preload_media::EeGameGraphicObject;
    // SAFETY: live `EEGraphicObject::mTextures[texture]`
    let tex = unsafe { (*media).mTextures[texture as usize] as usize };
    direct::background_call(bg, ee_ui::bgobj::EeUiBgCall::BitmapSetTexture, tex as isize, 0);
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
    // SAFETY: live current player's selected group and picked unit
    unsafe {
        let sg = (*ee_sim::units::player_objects::objects_of(pl as u64)).mSelectedGroup.raw();
        let grp = rec::<EeUnitsGroup>(sg, Rec::SelectedGroup);
        let u = ee_sim::units::group_host::ee_units_group_unit(grp, unit as u32 as i32);
        let picked_cx = r::complex_ptr(fc(call).o.mPicked as usize);
        sys::ee_units_ucp_can_convert(u, picked_cx, &mut *plain::<bool>(S::kScratchMFInRange))
    }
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
    let (x, y) = crate::screens::uit_direct::sh_form_mouse(fc(call).o.mForm as usize);
    let p = Ge2DPoint { x, y };
    sys::ee_units_ghost_body(
        ee_sim::units::ghost_body::EE_UNITS_GHOST_DO_PREVIEW_PLACEMENT,
        (0, core::ptr::from_ref(&p) as usize as u64),
        None,
    );
}

pub(crate) fn mfb_destroy_error_section(form: usize) {
    let sec = mf_objects(ptr::<c_void>(form as usize)).mErrorCriticalSection as *mut ee_base::ts::EeTsSection;
    // SAFETY: live critical section from `mf_create_error_lock`
    unsafe { ee_base::ts::ee_ts_section_free(sec) };
}

// ---- Batch 3: PanelGroups, MainGroup, StatusBar, StatusBox, StatusButton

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

pub(crate) fn mg_owner(group: usize) -> usize {
    mg_head(group).m_owner as usize
}

pub(crate) fn mg_remove_hot_keys(group: usize) {
    direct::form_call(mg_head(group).m_owner, ee_ui::formobj::EeUiFormCall::RemoveAllHotKeysForAGroup, 2, 0);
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
    // SAFETY: live tech node
    let id = unsafe { (*crate::tech_tree::objects::node_data(node)).mID };
    r::cx(complex).mBuildQueue.iter().any(|e| e.mTechnology == id)
}

pub(crate) fn mg_add_hot_key(group: usize, key: usize) {
    direct::form_call(mg_head(group).m_owner, ee_ui::formobj::EeUiFormCall::AddHotKey, key as isize, 2);
}

pub(crate) fn mg_button_hot_key_down(button: usize) {
    ee_ui::ctlslots::slot_long(button as Cpp, ee_ui::controlobj::EeUiControlSlot::ButtonDown);
}

pub(crate) fn mg_saved_groups_reset() {
    sc_hk_reset_saved();
}

/// `EEUIFMGStatusBoxCall` (ee/EEUIFMGStatusBox.h): pointers, then `mText`, then `mDescription`.
#[repr(C)]
struct BoxCallFull {
    head: crate::screens::hud_direct::BoxCallHead,
    description: EeGeTextureDescription,
}

fn with_box_call(box_: *mut c_void, unit: *mut c_void, complex: *mut c_void, f: impl FnOnce(*mut c_void)) {
    let mut call = BoxCallFull {
        head: crate::screens::hud_direct::BoxCallHead {
            o: crate::screens::hud_fields::EeScreensStatusBoxCallObjects {
                mBox: box_,
                mUnit: unit,
                mComplex: complex,
                mTextures: [core::ptr::null_mut(); 4],
            },
            text: EeUWideStringObj { rec: ee_uwstring_new() },
        },
        // SAFETY: zeroed texture description
        description: unsafe { core::mem::zeroed() },
    };
    f(core::ptr::from_mut(&mut call).cast());
    // SAFETY: fresh string created above
    unsafe { ee_uwstring_delete(call.head.text.rec) };
}

pub(crate) fn mg_box_fill(group: usize, unit: usize) {
    let box_ = mg_head(group).m_status_box;
    with_box_call(box_, ptr::<c_void>(unit as usize), core::ptr::null_mut(), |c| {
        crate::screens::status_box_ffi::ee_screens_status_box_fill(c, unit != 0);
    });
}

/// `EEUIFMGStatusBox::LoadIcons()`.
pub(crate) fn sb_load_icons() {
    with_box_call(core::ptr::null_mut(), core::ptr::null_mut(), core::ptr::null_mut(), |c| {
        crate::screens::status_box_ffi::ee_screens_status_box_load_icons(c);
    });
}

/// `form->mMainGroup = new EEUIFMGMainGroup(form)`.
pub(crate) fn mfb_group_main(form: usize) {
    use crate::screens::main_form_fields::{
        ee_screens_main_group_fields, ee_screens_status_box_init, EeScreensMainGroupFields, EeScreensStatusBoxFields,
    };
    // SAFETY: `Box::into_raw` allocates status box and main group; freed in `mfb_group_delete`
    unsafe {
        let box_ = Box::into_raw(Box::new(core::mem::zeroed::<EeScreensStatusBoxFields>()));
        ee_screens_status_box_init(box_, ptr::<c_void>(form as usize));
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

pub(crate) fn mg_box_bind(group: usize, slot: u32, control: u32) {
    let h = mg_head(group);
    let ctl = direct::control(h.m_owner, control as u32);
    // SAFETY: `EEUIFMGStatusBox` derives solely from `EeScreensStatusBoxFields`
    let b = unsafe { &mut *(h.m_status_box as *mut crate::screens::main_form_fields::EeScreensStatusBoxFields) };
    match slot {
        0 => b.mC8C = ctl,
        1 => b.mC94 = ctl,
        2 => b.mC90 = ctl,
        3 => b.mC84 = ctl,
        4 => b.mC88 = ctl,
        5 => b.mC98 = ctl,
        6 => b.mCAC = ctl,
        7 => b.mCA8 = ctl,
        _ => {}
    }
}

pub(crate) fn mg_box_pair(group: usize, index: u32) {
    let h = mg_head(group);
    let icon = direct::control(h.m_owner, (index + 0x45) as u32);
    let label = direct::control(h.m_owner, (index + 0x20) as u32);
    // SAFETY: live status box record
    unsafe {
        crate::screens::main_form_fields::ee_screens_status_box_set_controls(
            h.m_status_box.cast(),
            index as i32 as i64,
            icon,
            label,
        );
    }
}

pub(crate) fn mg_unit_behavior_is(unit: usize, behavior: i64) -> bool {
    let cx = r::complex_of(unit);
    let cur = ee_sim::world::unit_fields::behavior_ptr(r::cx(cx).mBehavior).cast::<c_void>();
    cur == ee_data::tables::ee_data_list_get(ee_data::tables::EeDataList::UnitBehaviors, behavior as usize).cast_const()
}

pub(crate) fn mg_timer_text(group: usize, control: u32, text: EeScreensShimText) {
    let ctl = direct::control(mg_head(group).m_owner, control as u32);
    let font = get!(gU531930) as isize;
    let mut w = crate::screens::hud_direct::CppWide::from_bytes(shim_bytes(text));
    direct::button_call(ctl, ee_ui::buttonobj::EeUiButtonCall::SetText, core::ptr::from_ref(&w) as isize, font);
    // SAFETY: temporary wide string made above
    unsafe { w.free() };
}

pub(crate) fn mg_player_unit(id: u32) -> usize {
    let pl = es_direct::current_player() as *mut c_void;
    sys::ee_rts_player_unit(pl, id as u32) as usize
}

pub(crate) fn mg_verify(line: i64) {
    ee_base::error::verify("EEUserInterface.cpp", line as i32 as u32, "false");
}

pub(crate) fn sba_bar_verify(bar: usize) {
    let p = with_rec!(bar, StatusBar, crate::screens::hud_fields::EeScreensStatusBarFields, |f| f.mBar);
    if p.is_null() {
        ee_base::error::verify("EEUserInterface.cpp", 125, "mBar");
    }
}

pub(crate) fn sba_value_verify(bar: usize) {
    let p = with_rec!(bar, StatusBar, crate::screens::hud_fields::EeScreensStatusBarFields, |f| f.mValue);
    if p.is_null() {
        ee_base::error::verify("EEUserInterface.cpp", 148, "mValue");
    }
}

pub(crate) fn sba_bar_delete(bar: usize) {
    let p = with_rec!(bar, StatusBar, crate::screens::hud_fields::EeScreensStatusBarFields, |f| f.mBar);
    direct::control_delete(p);
}

pub(crate) fn sba_icon_delete(bar: usize) {
    let p = with_rec!(bar, StatusBar, crate::screens::hud_fields::EeScreensStatusBarFields, |f| f.mIcon);
    direct::control_delete(p);
}

pub(crate) fn sba_value_delete(bar: usize, which: u32) {
    let p = with_rec!(bar, StatusBar, crate::screens::hud_fields::EeScreensStatusBarFields, |f| {
        if which == 0 {
            f.mValue
        } else {
            f.mValue2
        }
    });
    direct::control_delete(p);
}

fn box_full<'a>(call: usize) -> &'a mut BoxCallFull {
    // SAFETY: live `EEUIFMGStatusBoxCall`
    unsafe { &mut *(call as *mut BoxCallFull) }
}

fn sb_control(call: usize, ctl: i64) -> Cpp {
    let box_ = box_full(call).head.o.mBox.cast();
    // SAFETY: live `EEUIFMGStatusBox`
    unsafe { crate::screens::main_form_fields::ee_screens_status_box_control(box_, ctl) }
}

fn upgrade_name_rec(upgrade: usize) -> *mut ee_base::ustring::EeUWideString {
    // SAFETY: live `EEUnitClassUpgrade::mName`
    unsafe { (*rec::<EeUWideStringObj>(upgrade, Rec::UpgradeName)).rec }
}

pub(crate) fn sb_name_empty_fill(call: usize) -> bool {
    let stats = ee_sim::ids::StatsHandle::opt_raw(r::un(box_full(call).head.o.mUnit as usize).mStats);
    // SAFETY: live stats name
    unsafe {
        let s = ee_uwstring_text(upgrade_name_rec(stats));
        s.is_null() || *s == 0
    }
}

pub(crate) fn sb_name_empty(call: usize) -> bool {
    sb_name_empty_fill(call)
}

pub(crate) fn sb_text_stats_name(call: usize) {
    let b = box_full(call);
    let stats = ee_sim::ids::StatsHandle::opt_raw(r::un(b.head.o.mUnit as usize).mStats);
    // SAFETY: live call text and stats name
    unsafe { ee_uwstring_assign(b.head.text.rec, upgrade_name_rec(stats)) };
}

pub(crate) fn sb_text_civ(call: usize) {
    let b = box_full(call);
    let pl = r::unit_player(b.head.o.mUnit as usize);
    let civ_off = core::mem::offset_of!(ee_sim::world::heads::PlayerHead, civilization);
    // SAFETY: live `EEPlayer::mCivilization.mName`
    unsafe {
        let civ = (pl + civ_off) as *const EeGameCivFields;
        ee_uwstring_assign(b.head.text.rec, (*civ).mName.as_ptr());
    }
}

pub(crate) fn sb_bar_control(call: usize, ctl: i64) -> usize {
    sb_control(call, ctl) as usize
}

pub(crate) fn sb_bar_color(call: usize, ctl: i64, color: u32) {
    const COLORS: [[f32; 4]; 3] = [
        [0.0, 1.0, 0.5, 0.0], // kStatusColor3
        [0.0, 0.0, 1.0, 0.0], // kStatusColor1
        [1.0, 1.0, 0.0, 0.0], // kStatusColor2
    ];
    let bar = sb_control(call, ctl) as usize;
    let status = with_rec!(bar, StatusBar, crate::screens::hud_fields::EeScreensStatusBarFields, |f| f.mBar);
    let mut f = COLORS[color as usize];
    direct::status_call(status, ee_ui::statusobj::EeUiStatusBarCall::SetStatusBarColor, 0, 0, &mut f);
}

pub(crate) fn sb_stretch(call: usize, icon: i64, rectangle: i64, ctl: i64) {
    let attr = sb_control(call, rectangle);
    let r = direct::with_fields(attr, |f| f.mRectangle).unwrap_or_default();
    let icon_rect = if !get!(gFreeCamera) {
        ee_base::math::types::GeRectangle { bottom: r.bottom, left: r.left, right: r.right, top: r.top }
    } else {
        ee_base::math::types::GeRectangle { bottom: r.bottom, left: r.left, right: r.left + 17.0, top: r.top }
    };
    let scr = crate::screens::obj_direct::sh_screen_index(sb_control(call, ctl) as usize);
    let ib = crate::screens::hud_fields::ee_screens_icon_bitmap(icon);
    // SAFETY: live icon bitmap (`GEBitmap` derives from `UReferenceCounter`; `mRust` via `cppobj::counted`)
    unsafe {
        let bmp_rust = cppobj::counted::<ee_render::ge::bmpobj::EeGeBitmap>((*ib).mBitmap as usize);
        ee_render::ge::bmpobj::ee_ge_bmp_stretch(bmp_rust, &icon_rect, &icon_rect, &(*ib).mRectangle, scr as u32);
    }
}

pub(crate) fn sb_verify_armor_count() {
    ee_base::error::verify("EEUserInterface.cpp", 367, "this->mArmorAttributeCount <= keeuifmgsbMaxAttributes");
}

pub(crate) fn sb_verify_count() {
    ee_base::error::verify("EEUserInterface.cpp", 708, "this->mAttributeCount <= keeuifmgsbMaxAttributes");
}

pub(crate) fn sb_primary_width() -> u32 {
    let rast = rast_rust(get!(gRasterizer) as usize);
    // SAFETY: live rasterizer's primary surface
    unsafe {
        let surf = (*ee_ge_rast_screen(rast, screen_index())).primary_surface as usize;
        cppobj::surface_logical_size(surf, false) as u32
    }
}

fn sb_tex_desc(drop: i32) -> EeGeTextureDescription {
    // SAFETY: live global pixel depth
    let depth = unsafe { *(gobj::gTexturePixelDepth.0 as *const u32) };
    EeGeTextureDescription {
        surface_volatility: 1,
        frame_format: 0,
        pixel_depth: depth,
        num_mip_levels_to_drop: drop as i32,
        is_3d_renderable: false,
        is_transparency_enabled: false,
        has_alpha: true,
        create_mipmaps: false,
        use_texture_pack: false,
    }
}

pub(crate) fn sb_set_description(call: usize, drop: i32) {
    box_full(call).description = sb_tex_desc(drop);
}

pub(crate) fn sb_description(call: usize) -> usize {
    core::ptr::addr_of!(box_full(call).description) as usize
}

pub(crate) fn sb_set_reload_description(drop: i32) {
    // SAFETY: plain scratch texture description
    unsafe { *plain::<EeGeTextureDescription>(S::kScratchSBReload) = sb_tex_desc(drop) };
}

pub(crate) fn sb_reload(index: i64) -> i64 {
    const NAMES: [&core::ffi::CStr; 4] =
        [c"", c"textures\\unit improvements_01", c"textures\\unit improvements_02", c"textures\\unit upgrades_03"];
    let tm = get!(gTextureManager) as *const *mut EeGeTextureManager;
    let desc = plain::<EeGeTextureDescription>(S::kScratchSBReload);
    // SAFETY: live `gTextureManager` and scratch description
    unsafe { ee_render::ge::texobj::ee_ge_texman_reload(*tm, NAMES[index as usize].as_ptr(), desc) as i64 }
}

pub(crate) fn sb_bar_bitmap(bar: usize, bitmap: usize) {
    let icon = with_rec!(bar, StatusBar, crate::screens::hud_fields::EeScreensStatusBarFields, |f| f.mIcon as usize);
    ui_bitmap_set_bitmap(icon, bitmap);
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
    // SAFETY: live tech node
    let cal = unsafe { (*crate::tech_tree::objects::node_data(node)).mCalamity as u32 };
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
    // SAFETY: live upgrade name
    unsafe {
        let s = ee_uwstring_text(upgrade_name_rec(upgrade));
        !s.is_null() && *s != 0
    }
}

pub(crate) fn sbt_text_upgrade_name(call: usize, class: i64) {
    let uc = r::uc_at(class as usize);
    let unit_type = r::uc(uc).mUnitType as u32;
    let upgrade = r::player_upgrade(es_direct::current_player(), unit_type);
    // SAFETY: live call text and upgrade name
    unsafe { ee_uwstring_assign(fc(call).text.rec, upgrade_name_rec(upgrade)) };
}

fn sbt_object_icon(call: usize, face: bool) {
    let btn = fc(call).o.mButton as usize;
    let (obj, icon) =
        with_rec!(btn, StatusButtonObjects, crate::screens::hud_fields::EeScreensStatusButtonObjects, |f| {
            (f.mButtonObject, f.mIcon)
        });
    let rect = direct::with_fields(btn as Cpp, |f| f.mRectangle).unwrap_or_default();
    let scr = crate::screens::obj_direct::sh_screen_index(btn);
    crate::gamecpp::db_media::ee_gamecpp_db_button_bitmap(
        obj,
        face,
        icon,
        core::ptr::from_ref(&rect).cast(),
        scr as u32,
    );
}

pub(crate) fn sbt_object_pressed_icon(call: usize) {
    sbt_object_icon(call, false);
}

pub(crate) fn sbt_object_face_icon(call: usize) {
    sbt_object_icon(call, true);
}

pub(crate) fn sbt_draw_count(button: usize) {
    let form = crate::screens::uit_direct::sh_control_form(button) as Cpp;
    let r = direct::with_fields(button as Cpp, |f| f.mRectangle).unwrap_or_default();
    let queue = with_rec!(button, StatusButtonObjects, crate::screens::hud_fields::EeScreensStatusButtonObjects, |f| f
        .mBuildQueue);
    let mut f = [r.bottom, r.left, r.right, r.top];
    direct::form_call_f(form, ee_ui::formobj::EeUiFormCall::DrawClippedText, queue as isize, button as isize, &mut f);
}

pub(crate) fn sbt_normal_bitmap(button: usize, manager: usize, table: usize) -> usize {
    let r = direct::with_fields(button as Cpp, |f| f.mRectangle).unwrap_or_default();
    let gr = ee_base::math::types::GeRectangle { bottom: r.bottom, left: r.left, right: r.right, top: r.top };
    table_create_bitmap(table, manager, &gr, false)
}

pub(crate) fn sbt_pressed_bitmap(button: usize, manager: usize, table: usize) -> usize {
    let r = direct::with_fields(button as Cpp, |f| f.mRectangle).unwrap_or_default();
    let gr = ee_base::math::types::GeRectangle { bottom: r.bottom, left: r.left, right: r.right, top: r.top };
    table_create_bitmap(table, manager, &gr, true)
}

pub(crate) fn sbt_queue_verify(button: usize) {
    let q = with_rec!(button, StatusButtonObjects, crate::screens::hud_fields::EeScreensStatusButtonObjects, |f| f
        .mBuildQueue);
    if q.is_null() {
        ee_base::error::verify("EEUserInterface.cpp", 195, "mBuildQueue");
    }
}

pub(crate) fn sbt_queue_setup(button: usize, table: usize) {
    let q = with_rec!(button, StatusButtonObjects, crate::screens::hud_fields::EeScreensStatusButtonObjects, |f| f
        .mBuildQueue
        as usize);
    sf_table_setup_text(table, q);
}

/// `GEScreen` (lle/GEScreen.h): no vtable; `mTextureManager`, `mRasterizerIndex`, `mDX7`.
#[repr(C)]
struct CppGeScreen {
    m_texture_manager: *mut *mut EeGeTextureManager,
    m_rasterizer_index: u32,
    m_dx7: *mut ee_render::dx7::scrobj::EeDx7Screen,
}

pub(crate) fn sbt_load_dither(manager: usize) -> usize {
    let mgr = manager as Cpp;
    let rast = direct::manager_call(mgr, M::Rasterizer, 0, 0, 0) as usize;
    let scr = direct::manager_call(mgr, M::Screen, 0, 0, 0) as u32;
    let depth = direct::manager_call(mgr, M::TextureBitDepth, 0, 0, 0) as u32;
    let desc = EeGeTextureDescription {
        surface_volatility: 1,
        frame_format: 0,
        pixel_depth: depth,
        num_mip_levels_to_drop: 0,
        is_3d_renderable: false,
        is_transparency_enabled: false,
        has_alpha: true,
        create_mipmaps: true,
        use_texture_pack: false,
    };
    // SAFETY: live rasterizer screen and its texture manager
    unsafe {
        let ge_scr = (*ee_ge_rast_screen(rast_rust(rast), scr)).screen as *const CppGeScreen;
        ee_ge_texman_load(*(*ge_scr).m_texture_manager, c"textures\\Dither".as_ptr(), &desc) as usize
    }
}

// ================================================================================================
// Batch 4: sbt_hot_key_name, UIManager (um_*, ct_*), MiniMap (mm_*), UI thread (ug_*, uim_*, ui_*,
// misc window/world/rasterizer/music/intro shims)
// ================================================================================================

/// `reinterpret_cast<UIHotKey*>(hk)->GetHotKeyName(reinterpret_cast<EEUIFMGFormCall*>(rec)->mText)`.
pub(crate) fn sbt_hot_key_name(rec: usize, hk: usize) {
    // SAFETY: live FormCallHead and UIHotKey
    unsafe {
        let fc = rec as *mut crate::screens::hud_direct::FormCallHead;
        let name = sys::ee_ui_hotkey_display_name(cptr::<c_void>(hk as usize));
        ee_base::ustring::ee_uwstring_assign_text((*fc).text.rec, name);
    }
}

/// `EEUIManager::SetMusicVolume(!mMusicEnabled ? 0.0f : mMusicVolume)`.
pub(crate) fn um_music(call: *mut c_void) {
    // SAFETY: live EEUIManagerCall
    let mgr = unsafe { (*(call as *const ManagerCallHead)).o.mManager };
    let s = r::settings();
    let vol = if !s.mMusicEnabled { 0.0 } else { s.mMusicVolume };
    let mut f = [vol, 0.0, 0.0, 0.0];
    direct::manager_call_f(mgr, M::SetMusicVolume, 0, 0, 0, &mut f);
}

/// `UIManager::Call(EeUiManagerCall::UpdateKeyboard)`.
pub(crate) fn um_base_keyboard(call: *mut c_void) -> i64 {
    // SAFETY: live EEUIManagerCall
    let mgr = unsafe { (*(call as *const ManagerCallHead)).o.mManager };
    direct::manager_call(mgr, M::UpdateKeyboard, 0, 0, 0) as i64
}

/// `UIManager::CallPoint(EeUiManagerCall::UpdateMouse, m.x, m.y)`.
pub(crate) fn um_base_mouse(call: *mut c_void) -> i64 {
    // SAFETY: live EEUIManagerCall with live mouse point
    let (mgr, pt) = unsafe {
        let c = &*(call as *const ManagerCallHead);
        (c.o.mManager, *(c.o.mMouse as *const ee_base::math::types::Ge2DPoint))
    };
    let mut f = [pt.x, pt.y, 0.0, 0.0];
    direct::manager_call_f(mgr, M::UpdateMouse, 0, 0, 0, &mut f) as i64
}

/// `UMG(manager)->RegisterControlEventCallback(EECreateGameEvent)`.
pub(crate) fn um_register_game_event(manager: usize) {
    extern "C" fn cb(form: usize, id: u32) -> usize {
        crate::screens::ui_manager_calls::game_event(&mut crate::screens::game_cpp::Ffi, form, id as u32)
    }
    direct::manager_call(
        ptr::<c_void>(manager as usize),
        M::RegisterControlCallback,
        cb as *const () as usize as isize,
        0,
        0,
    );
}

/// `UMG(manager)->RegisterControlEventCallback(EECreateWonNetServerSelectEvent)`.
pub(crate) fn um_register_wns_event(manager: usize) {
    extern "C" fn cb(_form: usize, id: u32) -> usize {
        crate::screens::ui_manager_calls::wns_event(&mut crate::screens::game_cpp::Ffi, id as u32)
    }
    direct::manager_call(
        ptr::<c_void>(manager as usize),
        M::RegisterControlCallback,
        cb as *const () as usize as isize,
        0,
        0,
    );
}

/// `UMG(manager)->RegisterFormEventCallback(EECreateFormEvent)`.
pub(crate) fn um_register_form_event(manager: usize) {
    extern "C" fn cb(_manager: usize, id: u32) -> usize {
        crate::screens::ui_manager_calls::form_event(&mut crate::screens::game_cpp::Ffi, id as u32)
    }
    direct::manager_call(
        ptr::<c_void>(manager as usize),
        M::RegisterFormCallback,
        cb as *const () as usize as isize,
        0,
        0,
    );
}

/// `UMG(manager)->LoadDatabase(gDataPath, UString())`.
pub(crate) fn um_load_database(manager: usize) {
    let mut empty = EeUStringObj::blank();
    let path = get!(gDataPath);
    // SAFETY: live UIManager, gDataPath, and temporary UString
    unsafe {
        ee_ustring_init_text(empty.rec, c"".as_ptr());
        sys::ee_ui_manager_load_database(ptr::<c_void>(manager as usize), path, core::ptr::from_ref(&empty).cast());
        empty.free();
    }
}

/// `UIControlsTable::AddControlLike(...)`.
pub(crate) fn um_add_like(manager: usize, control: usize) -> i64 {
    // SAFETY: live EeScreensManagerControl
    let c = unsafe { &*(control as *const crate::screens::ui_manager::EeScreensManagerControl) };
    let like = ee_ui::tableobj::EeUiTableLike {
        template_id: c.template_id as i32,
        id: c.id as i32,
        form_index: c.form_index as i32,
        group: c.group as u32,
        left: c.left,
        right: c.right,
        top: c.top,
        bottom: c.bottom,
        string_table_begin: c.string_begin as i32,
        string_table_end: c.string_end as i32,
        help_string_id: c.help as u32,
    };
    // SAFETY: static UIControlsTable dispatcher
    unsafe {
        ee_ui::tableobj::ee_ui_controls_tables(
            ee_ui::tableobj::EeUiTablesCall::AddControlLike,
            manager as isize,
            (core::ptr::from_ref(&like)) as isize,
            None,
            core::ptr::null_mut(),
        ) as i32 as i64
    }
}

/// `UIControlsTable::MoveControlsHorizontally(...)`.
pub(crate) fn um_move(moves: usize) -> i64 {
    // SAFETY: live EeScreensManagerMove
    let m = unsafe { &*(moves as *const crate::screens::ui_manager::EeScreensManagerMove) };
    let packed = (m.first as u32 as u64) | ((m.last as u32 as u64) << 32);
    let mut f = [m.left_delta, m.right_delta, 0.0, 0.0];
    // SAFETY: static UIControlsTable dispatcher
    unsafe {
        ee_ui::tableobj::ee_ui_controls_tables(
            ee_ui::tableobj::EeUiTablesCall::MoveControlsHorizontally,
            m.form as i32 as isize,
            packed as isize,
            None,
            f.as_mut_ptr(),
        ) as i32 as i64
    }
}

/// `UMG(manager)->GetFormByID(kFormSaveGame)->SetFormActivateEvent(event)`.
pub(crate) fn um_save_form_set_activate(manager: usize, event: usize) {
    let form = direct::form_by_id(manager as Cpp, crate::screens::ui_ids::EEFormID::kFormSaveGame as u32);
    direct::form_call(form, ee_ui::formobj::EeUiFormCall::SetEvent, 14, event as isize);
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

/// `gISKeyboard->GetEntity(kUMKeys[key], EEScratch<ISEntity*>(kScratchUMKey))`.
pub(crate) fn um_key_load(key: u32) {
    use ee_base::lle_enums::ISKeyCode;
    const KEYS: [u32; 4] = [
        ISKeyCode::kKeyEscape as u32,
        ISKeyCode::kKeyReturn as u32,
        ISKeyCode::kKeySpace as u32,
        ISKeyCode::kKeyF9 as u32,
    ];
    let slot = plain::<*const ee_base::input::ffi::EeInputEntity>(S::kScratchUMKey);
    // SAFETY: live system keyboard and scratch slot
    unsafe {
        ee_base::input::ffi::ee_input_keyboard_entity(
            ee_base::input::system::system_keyboard(),
            KEYS[key as usize],
            slot,
        );
    }
}

/// `EEScratch<ISEntity*>(kScratchUMKey)->JustPressed()`.
pub(crate) fn um_key_just_pressed() -> bool {
    let slot = plain::<*const ee_base::input::ffi::EeInputEntity>(S::kScratchUMKey);
    // SAFETY: entity loaded by um_key_load
    unsafe { ee_base::input::ffi::ee_input_entity_just_pressed(*slot) }
}

/// `gUIManager->GetCurrentForm() != NULL && (GetKind() == MainGame || GetKind() == ScenarioEditor)`.
pub(crate) fn uh_in_game_form() -> bool {
    let mgr = get!(gUIManager);
    let form = direct::manager_call(mgr, M::CurrentForm, 0, 0, 0) as Cpp;
    if form.is_null() {
        return false;
    }
    let Some(rust) = direct::form(form) else {
        return false;
    };
    let kind = ee_ui::formobj::ee_ui_form_kind(&rust);
    matches!(kind, ee_ui::formobj::EeUiFormKind::MainGame | ee_ui::formobj::EeUiFormKind::ScenarioEditor)
}

/// `UMCT(table).GetLayout().CalculateRectangle(kScratchUMParent, kScratchUMRect, form->GetUseExclusiveCoords())`.
pub(crate) fn ct_layout_rectangle(table: usize, form: usize) {
    let exclusive = direct::form_call(form as Cpp, ee_ui::formobj::EeUiFormCall::UseExclusiveCoords, 0, 0) != 0;
    let parent = plain::<ee_ui::rect::UiRect>(S::kScratchUMParent);
    let out = plain::<ee_ui::rect::UiRect>(S::kScratchUMRect);
    if let Some(rust) = direct::table(table as Cpp) {
        let d = ee_ui::tableobj::ee_ui_controls_table_data(&rust);
        // SAFETY: scratch rectangles
        unsafe {
            let rect = d.layout.calculate(&parent.read(), exclusive);
            out.write(rect);
        }
    }
}

/// `UMCT(table).SetupFont(manager, kScratchUMRect, true)`.
pub(crate) fn ct_setup_font(manager: usize, table: usize) {
    let rect = plain::<f32>(S::kScratchUMRect);
    if let Some(rust) = direct::table(table as Cpp) {
        // SAFETY: live UIControlsTable and scratch rectangle (`mBottom` is at offset 0)
        unsafe {
            ee_ui::tableobj::ee_ui_controls_table_call(
                &rust,
                ee_ui::tableobj::EeUiTableCall::SetupFont,
                manager as isize,
                1,
                rect,
            );
        }
    }
}

/// `UMCT(table).CreateNormalBitmap(form->GetManager(), kScratchUMRect)`.
pub(crate) fn ct_normal_bitmap(table: usize, form: usize) -> usize {
    let mgr = direct::manager_of(form as Cpp) as usize;
    // SAFETY: scratch rectangle
    let rect = unsafe { &*plain::<ee_base::math::types::GeRectangle>(S::kScratchUMRect) };
    table_create_bitmap(table, mgr, rect, false)
}

/// `UMCT(table).CreatePressedBitmap(form->GetManager(), kScratchUMRect)`.
pub(crate) fn ct_pressed_bitmap(table: usize, form: usize) -> usize {
    let mgr = direct::manager_of(form as Cpp) as usize;
    // SAFETY: scratch rectangle
    let rect = unsafe { &*plain::<ee_base::math::types::GeRectangle>(S::kScratchUMRect) };
    table_create_bitmap(table, mgr, rect, true)
}

/// `reinterpret_cast<UIGraph*>(graph)->SetFont(UMCT(table).GetFont())`.
pub(crate) fn ct_graph_font(graph: usize, table: usize) {
    let Some(t_rust) = direct::table(table as Cpp) else {
        return;
    };
    let font = ee_ui::tableobj::ee_ui_controls_table_data(&t_rust).font;
    if let Some(g_rust) = direct::get_ref::<ee_ui::graphobj::EeUiGraph>(direct::Kind::Graph, graph as Cpp) {
        // SAFETY: live UIGraph
        unsafe {
            ee_ui::graphobj::ee_ui_graph_call(
                &g_rust,
                ee_ui::graphobj::EeUiGraphCall::SetFont,
                font as isize,
                0,
                0,
                core::ptr::null_mut(),
            );
        }
    }
}

/// `reinterpret_cast<UIGraph*>(graph)->SetFontColor(UMCT(table).GetTextForeground())`.
pub(crate) fn ct_graph_font_color(graph: usize, table: usize) {
    let Some(t_rust) = direct::table(table as Cpp) else {
        return;
    };
    let c = ee_ui::tableobj::ee_ui_controls_table_data(&t_rust).text_foreground;
    let mut f = [c.red, c.green, c.blue, 0.0];
    if let Some(g_rust) = direct::get_ref::<ee_ui::graphobj::EeUiGraph>(direct::Kind::Graph, graph as Cpp) {
        // SAFETY: live UIGraph
        unsafe {
            ee_ui::graphobj::ee_ui_graph_call(
                &g_rust,
                ee_ui::graphobj::EeUiGraphCall::SetFontColor,
                0,
                0,
                0,
                f.as_mut_ptr(),
            );
        }
    }
}

// ---- EEUIMiniMap.cpp's 7 shims

fn ctl_rasterizer(ctl: usize) -> *mut c_void {
    let form = direct::with_fields(ctl as Cpp, |f| f.mForm).unwrap_or(core::ptr::null_mut());
    let mgr = direct::manager_of(form);
    direct::manager_call(mgr, M::Rasterizer, 0, 0, 0) as *mut c_void
}

/// `kScratchMMViewRect = MM(map)->GetRasterizer()->GetViewport(gScreenIndex).GetViewRectangle()`.
pub(crate) fn mm_save_view_rect(map: usize) {
    let rast = ctl_rasterizer(map) as usize;
    let screen = crate::gamecpp::rast::screen_index();
    let dst = plain::<ee_base::math::types::GeRectangle>(S::kScratchMMViewRect);
    // SAFETY: live rasterizer screen and scratch rectangle
    unsafe { *dst = (*ee_ge_rast_screen(rast_rust(rast), screen)).viewport.view_rectangle };
}

/// `kScratchMMViewport = MM(map)->GetRasterizer()->GetViewport(gScreenIndex)`.
pub(crate) fn mm_viewport_load(map: usize) {
    let rast = ctl_rasterizer(map) as usize;
    let screen = crate::gamecpp::rast::screen_index();
    let dst = plain::<ee_render::geval::viewport::GeViewport>(S::kScratchMMViewport);
    // SAFETY: live rasterizer screen and scratch viewport
    unsafe { *dst = (*ee_ge_rast_screen(rast_rust(rast), screen)).viewport };
}

/// `kScratchMMViewport.SetViewRectangle(GERectangle(left, top, right, bottom))`.
pub(crate) fn mm_viewport_clip(left: f32, top: f32, right: f32, bottom: f32) {
    let vp = plain::<ee_render::geval::viewport::GeViewport>(S::kScratchMMViewport);
    // SAFETY: scratch viewport
    unsafe { (*vp).view_rectangle = ee_base::math::types::GeRectangle { bottom, left, right, top } };
}

/// `kScratchMMViewport.SetViewRectangle(kScratchMMViewRect)`.
pub(crate) fn mm_viewport_saved() {
    let vp = plain::<ee_render::geval::viewport::GeViewport>(S::kScratchMMViewport);
    let saved = plain::<ee_base::math::types::GeRectangle>(S::kScratchMMViewRect);
    // SAFETY: scratch viewport and saved rectangle
    unsafe { (*vp).view_rectangle = *saved };
}

/// `MM(map)->GetRasterizer()->SetViewport(kScratchMMViewport, gScreenIndex)`.
pub(crate) fn mm_viewport_apply(map: usize) {
    let rast = ctl_rasterizer(map);
    let screen = crate::gamecpp::rast::screen_index();
    let vp = plain::<ee_render::geval::viewport::GeViewport>(S::kScratchMMViewport);
    crate::gamecpp::rast::rast_of(rast, screen).set_viewport(vp);
}

/// `static_cast<EEAMiniMap*>(MM(map)->mAction)->mPoint = GE2DPoint(x, y)`.
pub(crate) fn mm_action_point(map: usize, x: f32, y: f32) {
    let action = with_rec!(map, MiniMap, crate::screens::hud_fields::EeScreensMiniMapFields, |f| f.mAction as usize);
    // SAFETY: live EEARust action
    unsafe { (*ga_tail(action)).point = ee_base::math::types::Ge2DPoint { x, y } };
}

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

fn scenario_extension_rec() -> *const ee_base::ustring::EeUString {
    // SAFETY: `gScenarioExtension` is a live UString (first word is its record pointer)
    unsafe { *(core::ptr::addr_of!(crate::gamecpp::global_objects::gScenarioExtension) as *const *const _) }
}

fn scen_default_name() -> EeUStringObj {
    let name = EeUStringObj::blank();
    // SAFETY: live `gScenarioExtension` and fresh UString
    unsafe {
        ee_ustring_init_text(name.rec, c"ScenDefault".as_ptr());
        let ext = scenario_extension_rec();
        ee_base::ustring::ee_ustring_append_text(name.rec, (*ext).string);
    }
    name
}

/// `SaveGame(UString("ScenDefault") + gScenarioExtension, TMGetTime(), true, UString("data\\Scenarios\\"))`.
pub(crate) fn ug_save_scenario() -> i64 {
    let mut name = scen_default_name();
    let mut dir = EeUStringObj::blank();
    // SAFETY: temporary UStrings and live save helper
    unsafe {
        ee_ustring_init_text(dir.rec, c"data\\Scenarios\\".as_ptr());
        let r = crate::gamecpp::persist_save::ee_gamecpp_ps_save_game(
            core::ptr::from_ref(&name).cast(),
            ee_base::time::ee_time_get() as u32,
            true,
            core::ptr::from_ref(&dir).cast(),
        ) as i64;
        dir.free();
        name.free();
        r
    }
}

/// `gUIManager->DisplayMessage(gLoadSaveErrorMessage, true, NULL, NULL, true)`.
pub(crate) fn ug_save_error() {
    crate::gamecpp::server_direct::display_message(crate::gamecpp::persist_save::error_message(), false, true);
}

/// `reinterpret_cast<FSFile*>(file)->GetFile().GetLength()`.
pub(crate) fn ug_file_name_length(file: usize) -> u64 {
    // SAFETY: live FSFile (its spec's `file` UString)
    unsafe { (*(*(file as *const ee_base::fs::spec::EeFsSpec)).file.usc()).length as u64 }
}

/// `reinterpret_cast<FSFile*>(file)->GetFile().Find(gScenarioExtension, 0)`.
pub(crate) fn ug_file_scenario_at(file: usize) -> u64 {
    // SAFETY: live FSFile and `gScenarioExtension`
    unsafe {
        let s = (*(file as *const ee_base::fs::spec::EeFsSpec)).file.usc();
        let ext = scenario_extension_rec();
        ee_base::ustring::ee_ustring_find(s, (*ext).string, (*ext).length, 0, false) as u64
    }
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
    let mut name = scen_default_name();
    let mut dir = EeUStringObj::blank();
    // SAFETY: temporary UStrings and live loader
    unsafe {
        ee_ustring_init_text(dir.rec, c"data\\Scenarios\\".as_ptr());
        let r = crate::gamecpp::persist_save::ee_gamecpp_ps_load_from_directory(
            core::ptr::from_ref(&name).cast(),
            true,
            true,
            core::ptr::from_ref(&dir).cast(),
            false,
        ) as i64;
        dir.free();
        name.free();
        r
    }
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
    if direct::control(main as Cpp, crate::screens::ui_ids::EEMainGameControl::kMainGameChatLine7 as u32).is_null() {
        return;
    }
    // SAFETY: live EeScreensChatEntry and EEUIFMainGame
    unsafe {
        let e = &*(entry as *const crate::screens::chat_log_ffi::EeScreensChatEntry);
        let color = e.head.colour;
        let mut fc: crate::screens::hud_direct::FormCallHead = core::mem::zeroed();
        fc.o.mForm = ptr::<c_void>(main as usize);
        fc.o.mColor = color.as_ptr().cast();
        fc.o.mFlags = e.head.time as u32;
        fc.text = EeUWideStringObj { rec: ee_uwstring_new() };
        fc.name = EeUWideStringObj { rec: ee_uwstring_new() };
        fc.chat = EeUWideStringObj { rec: ee_uwstring_new() };
        if !e.name.is_null() {
            ee_base::ustring::ee_uwstring_assign_text(fc.name.rec, e.name);
        }
        if !e.text.is_null() {
            ee_base::ustring::ee_uwstring_assign_text(fc.chat.rec, e.text);
        }
        crate::screens::main_form_ffi::ee_screens_main_form_chat_line(core::ptr::from_mut(&mut fc).cast());
        ee_uwstring_delete(fc.chat.rec);
        ee_uwstring_delete(fc.name.rec);
        ee_uwstring_delete(fc.text.rec);
    }
}

/// `((EEUIFMainGame*)main)->ShowInformation(info)`.
pub(crate) fn uim_show_information(main: usize, info: usize) {
    with_form_call(
        ptr::<c_void>(main as usize),
        |fc| fc.mMessage = cptr::<c_void>(info as usize),
        crate::screens::main_form_ffi::ee_screens_main_form_show_information,
    );
}

/// `gUIManager->GetScenarioEditorForm()->SelectTab(tab, b)`.
pub(crate) fn uim_select_tab(tab: u8, b: i64) {
    sh_select_tab(0, tab, b as i32);
}

/// `EEUIShell::Op(((EEUIFMainGame*)main)->GetControl(control), EE_SCREENS_SKOP_SG_REFRESH)`.
pub(crate) fn uim_saved_group(main: usize, control: u64) {
    let ctl = direct::control(main as Cpp, control as u32);
    // SAFETY: live control (or NULL, which returns 0)
    unsafe {
        crate::screens::shells_ffi::ee_screens_shell_op_at(
            ctl,
            crate::screens::shells_saved::EE_SCREENS_SKOP_SG_REFRESH,
            0,
            0,
            core::ptr::null_mut(),
        );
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

fn edit_text_0(edit: usize) -> *const c_char {
    direct::edit_call(edit as Cpp, ee_ui::editobj::EeUiEditCall::Line, 0, 0).unwrap_or(0) as *const c_char
}

/// `gGamePreferences.mSettings.mWonNetPassword = UString(edit->GetText(0))`.
pub(crate) fn won_password_from_edit(edit: usize) {
    let text = edit_text_0(edit);
    // SAFETY: live gGamePreferences.mSettings.mWonNetPassword and edit text
    unsafe {
        let base = core::ptr::addr_of!(crate::gamecpp::global_objects::gGamePreferences) as usize;
        let rec =
            *((base + crate::gamecpp::global_objects::SET_WON_NET_PASSWORD) as *const *mut ee_base::ustring::EeUString);
        ee_base::ustring::ee_ustring_assign_text(rec, text);
    }
}

/// `gMultiplayerString = UString(edit->GetText(0))`.
pub(crate) fn multiplayer_string_from_edit(edit: usize) {
    let text = edit_text_0(edit);
    // SAFETY: live gMultiplayerString (lazily initialized on first write) and edit text
    unsafe {
        let slot = core::ptr::addr_of!(crate::gamecpp::global_objects::gMultiplayerString)
            as *mut *mut ee_base::ustring::EeUString;
        if (*slot).is_null() {
            *slot = ee_base::ustring::ee_ustring_new_text(c"".as_ptr());
        }
        ee_base::ustring::ee_ustring_assign_text(*slot, text);
    }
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
    let scenario = r::g_fields().mScenarioManager;
    let from = ee_sim::scenario::entry::manager_media(scenario.cast()) as *const *mut ee_base::ustring::EeUWideString;
    let sci =
        crate::screens::sci_calls::ffi::ee_screens_sci_get() as *mut crate::screens::form_managers::EeScreensSciForm;
    // SAFETY: live scenario manager and scenario intro form manager (7 UWideStrings each)
    unsafe {
        for i in 0..7 {
            ee_base::ustring::ee_uwstring_assign((*sci).mMediaStrings[i].rec, *from.add(i));
        }
    }
}

/// `new UIHotKey(group->mOwner, *key)` (Rust-allocated `UIHotKey`).
pub(crate) fn mg_hot_key_copy(group: usize, key: usize) -> usize {
    ee_ui::lle_make::hot_key_copy(mg_head(group).m_owner, cptr::<c_void>(key as usize)) as usize
}

/// `new UIGraph(table.id, kScratchUMRect, form, table.index, table.border, PostGame, ee_screens_pgs_format)`.
pub(crate) fn ct_new_pgs_graph(table: usize, form: usize) -> usize {
    let Some(rust) = direct::table(table as Cpp) else {
        return 0;
    };
    let d = ee_ui::tableobj::ee_ui_controls_table_data(&rust);
    // SAFETY: live kScratchUMRect
    unsafe {
        let rect = *plain::<ee_ui::rect::UiRect>(S::kScratchUMRect);
        ee_ui::lle_make::make_graph(
            d.fields.id as u32,
            rect,
            ptr::<c_void>(form as usize),
            d.fields.form_index as u32,
            d.fields.border_thickness as u32,
            ee_ui::graphobj::EeUiGraphKind::PostGame,
            Some(crate::screens::post_game_ffi::ee_screens_pgs_format),
        ) as usize
    }
}

pub(crate) fn um_strings_slot() -> usize {
    use core::sync::atomic::{AtomicUsize, Ordering};
    static SLOT: AtomicUsize = AtomicUsize::new(0);
    let p = SLOT.load(Ordering::Acquire);
    if p != 0 {
        return p;
    }
    let fresh = ee_ui::lle_make::strings_new();
    match SLOT.compare_exchange(0, fresh, Ordering::AcqRel, Ordering::Acquire) {
        Ok(_) => fresh,
        Err(existing) => existing,
    }
}

/// `ee_ui_table_setup_strings(&table, manager, &um_strings)`.
pub(crate) fn ct_strings(manager: usize, table: usize) {
    // SAFETY: live UIControlsTable, UIManager, and RustWideVec
    unsafe {
        sys::ee_ui_table_setup_strings(
            cptr::<c_void>(table as usize),
            ptr::<c_void>(manager as usize),
            um_strings_slot() as *mut c_void,
        );
    }
}

/// Clears `um_strings`.
pub(crate) fn um_strings_clear() {
    ee_ui::lle_make::strings_clear(um_strings_slot());
}

// ---- UI round 20: shims moved out of EEGraphics.cpp --------------------------------------------------------

/// `EECampaign` in-place constructor for `ee_screens_scratch` (was `ee_screenscpp_cem_make` in EEGraphics.cpp).
///
/// # Safety
/// `at` points to uninitialized 88-byte, 8-byte-aligned storage for `EECampaign`.
/// cbindgen:ignore
pub unsafe fn ee_screenscpp_cem_make(at: *mut c_void) {
    // Layout verified by static_assert in EEGraphics.cpp:
    // +0: std::vector<UWideString> mScenarios (3 pointers, zero-initialized)
    // +24..88: 8 UWideString handles (mAuthorEmail, mAuthorName, mBackgroundImage, mDescription,
    //          mCampaignName, mDirectory, mPassword, mRequiredCiv).
    // SAFETY: caller provides 88 bytes at 8-byte alignment.
    unsafe {
        let words = at as *mut usize;
        for i in 0..3 {
            *words.add(i) = 0;
        }
        let strings = words.add(3) as *mut *mut ee_base::ustring::EeUWideString;
        let mut dir = (*ee_base::ustring::ee_ustring_startup_path(true)).bytes().to_vec();
        dir.extend_from_slice(b"data\\\0");
        *strings.add(0) = ee_uwstring_new();
        *strings.add(1) = ee_uwstring_new();
        *strings.add(2) = ee_base::ustring::ee_uwstring_new_text(c"".as_ptr());
        *strings.add(3) = ee_uwstring_new();
        *strings.add(4) = ee_uwstring_new();
        *strings.add(5) = ee_base::ustring::ee_uwstring_new_text(dir.as_ptr().cast::<c_char>());
        *strings.add(6) = ee_uwstring_new();
        *strings.add(7) = ee_base::ustring::ee_uwstring_new_text(c"".as_ptr());
    }
}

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
    let data_path = get!(gDataPath) as usize;
    // SAFETY: slices are valid for the duration of the call; gDataPath is live.
    unsafe {
        let dir_b = if directory.len == 0 { &[] } else { core::slice::from_raw_parts(directory.ptr, directory.len) };
        let name_b = if name.len == 0 { &[] } else { core::slice::from_raw_parts(name.ptr, name.len) };
        let mut buf = Vec::with_capacity(dir_b.len() + name_b.len() + 1);
        buf.extend_from_slice(dir_b);
        buf.extend_from_slice(name_b);
        buf.push(0);
        let path = ee_render::ge::cppobj::counted(data_path) as *mut EeFsPath;
        let rec = ee_base::ustring::ee_ustring_new_text(buf.as_ptr().cast::<c_char>());
        let fs_name = EeFsString { rec };
        let res = ee_fs_path_find_file(path, &fs_name, spec as *mut *mut EeFsSpec, core::ptr::null_mut()) as i32;
        ee_base::ustring::ee_ustring_delete(rec);
        res
    }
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
    let bytes = if text.len == 0 { &[] } else { unsafe { core::slice::from_raw_parts(text.ptr, text.len) } };
    wide_vec_push_bytes(wide_vec_scratch(S::kScratchCEMScenarios), bytes);
}
pub(crate) fn cem_set_scenarios() {
    wide_vec_copy_from(cem_campaign() as usize, wide_vec_scratch(S::kScratchCEMScenarios));
}
pub(crate) fn cem_lines_clear() {
    wide_vec_clear(wide_vec_scratch(S::kScratchCampaignEditorLines));
}
pub(crate) fn cem_list() -> u32 {
    let err = str_direct::scratch_handle(S::kScratchCampaignEditorKept).cast();
    // SAFETY: live campaign, lines vector, and error UWideString
    unsafe {
        crate::campaign::ee_campaign_list_scenario_files(
            cem_campaign(),
            wide_vec_scratch(S::kScratchCampaignEditorLines) as *mut c_void,
            err,
            false,
            false,
        ) as u32
    }
}
pub(crate) fn cem_scenario_count() -> u32 {
    wide_vec_len(cem_campaign() as usize) as u32
}
pub(crate) fn cem_scenario(index: u32, out: EeScreensShimOut) {
    wide_vec_out(cem_campaign() as usize, index, out);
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
        let entry = ee_sim::tech::civ::ee_tech_civ_civilization(i);
        // SAFETY: valid premade civilization entry
        unsafe { list.push(*entry) };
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
    unsafe { crate::screens::game_cpp::ee_screens_shim_out(out.0, bytes.as_ptr(), bytes.len()) };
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
