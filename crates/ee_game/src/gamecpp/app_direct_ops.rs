//! `EEMap.cpp` (`EECore9OpB2`) and `Empire Earth.cpp` (`EECommandLineOp`, `EEGameStateOp`, `ee_gamecpp`,
//! `EEStartupOp`, `EECore10OpD`) host cases answered directly in Rust (sim round 2).
#![allow(clippy::unnecessary_cast)] // c_long and c_ulong are 32 bits on Windows, 64 on LP64
#![allow(clippy::too_many_lines)]

use core::ffi::{c_char, c_void, CStr};
use core::ptr::addr_of;

use ee_base::fs::archive_obj::EeFsArchiveObj;
use ee_base::fs::cppfile;
use ee_base::fs::path_obj::{self, EeFsPath};
use ee_base::fs::spec::{EeFsSpec, EeFsString, TempSpec};
use ee_base::fs::CppFile;
use ee_base::math::types::{Ge3DLine, GeVector};
use ee_base::records::{Ge3DPoint, GeColor};
use ee_base::ustring::{ee_ustring_startup_path, EeUStringObj, EeUWideStringObj};
use ee_render::dx7::scrobj::{ee_dx7sc_current_mode_index, ee_dx7sc_flag, ee_dx7sc_mode_count, ee_dx7sc_set_mode};
use ee_render::dx7::surfobj::{
    ee_dx7sf_bytes_per_row, ee_dx7sf_clear, ee_dx7sf_copy_to, ee_dx7sf_lock, ee_dx7sf_memory, ee_dx7sf_unlock,
};
use ee_render::ge::cppobj;
use ee_render::ge::smallobj::{ee_ge_win_os, ee_ge_win_resize, ee_ge_win_size};
use ee_render::ge::texobj_tex::{ee_ge_tex_get, EeGeTexVal};
use ee_render::ge::texture_ffi::ee_ge_pack_color_float;

use super::db_media::{self, EeGameTerrain};
use super::global_objects as gobj;
use super::globals as g;
use super::records as rec;
use super::{wstr, EeGameCpp as O, P};
use crate::rts::ge_direct as ge;
use crate::rts::minimap::EeRtsMiniMapFields;
use crate::screens::fs_direct;

/// cbindgen:ignore
mod sys {
    pub(crate) use crate::campaign::ee_campaign_load;
    pub(crate) use crate::gamecpp::persist_save::ee_gamecpp_ps_validate;
    pub(crate) use crate::gamecpp::utilities::ee_gamecpp_report_load_failure;
    pub(crate) use crate::rts::graphics::ee_rts_graphics_set_surface;
    pub(crate) use crate::rts::graphics::ee_rts_graphics_shutdown;
    pub(crate) use crate::rts::minimap::ffi::ee_rts_minimap_construct;
    pub(crate) use crate::rts::minimap::ffi::ee_rts_minimap_destruct;
    pub(crate) use crate::rts::mouse_pointer::ee_rts_mouse_pointer_post;
    pub(crate) use crate::screens::civ_manager_ffi::ee_screens_civm_load;
    pub(crate) use crate::screens::civ_whole_ffi::ee_screens_aes_load_templates;
    pub(crate) use crate::screens::ui_game_ffi::ee_screens_ui_run;
    pub(crate) use crate::screens::ui_objects_ffi::ee_screens_ui_construct;
    pub(crate) use crate::screens::ui_objects_ffi::ee_screens_ui_destroy;
    pub(crate) use crate::screens::ui_objects_ffi::ee_screens_ui_post;
    pub(crate) use crate::tech_tree::host::ee_gamecpp_tech_load_file;

    pub(crate) use ee_base::plat_core::message::PlatMessageShow;
    pub(crate) use ee_base::plat_sdl::exports::PlatTextInputStart;
    pub(crate) use ee_base::plat_sdl::exports::PlatWindowGetDisplayLogicalSize;
    pub(crate) use ee_base::plat_sdl::exports::PlatWindowRaise;
    pub(crate) use ee_base::plat_sdl::exports::PlatWindowSetFixedSize;
    pub(crate) use ee_base::plat_sdl::exports::PlatWindowShow;
    pub(crate) use ee_base::plat_sys::file::imp::PlatPathGetAttributes;
    pub(crate) use ee_render::gfx::geffect_table::ee_gfx_geffect_sort_media;
    pub(crate) use ee_render::gx::ffi::gx_game_size;
    pub(crate) use ee_sim::netmsg::ne_records::ee_netmsg_register_builder;
    pub(crate) use ee_sim::scenario::entry::game::ee_scenario_en_manager;
    pub(crate) use ee_sim::scenario::entry::game::ee_scenario_en_round;
    pub(crate) use ee_sim::units::dm_body::game::ee_units_dm_body;
    pub(crate) use ee_sim::units::player_econ::game::ee_units_player_virtual;
    pub(crate) use ee_sim::units::player_rest::game::ee_units_player_rest;
    pub(crate) use ee_ui::lle_hosts::ee_ui_font_table_host;
}

#[inline]
fn ptr<T>(h: usize) -> *mut T {
    core::ptr::with_exposed_provenance_mut(h)
}

#[inline]
fn cptr<T>(h: usize) -> *const T {
    core::ptr::with_exposed_provenance(h)
}

fn startup(directory: bool) -> *const EeFsString {
    ee_ustring_startup_path(directory) as *const EeFsString
}

struct TempUStr(EeFsString);
impl TempUStr {
    fn from_bytes(b: &[u8]) -> Self {
        Self(EeFsString::from_bytes(b))
    }
}
impl Drop for TempUStr {
    fn drop(&mut self) {
        // SAFETY: owned record
        unsafe { self.0.free() };
    }
}

fn path_of(path: usize) -> *mut EeFsPath {
    // SAFETY: live `FSPath*`
    unsafe { cppobj::counted::<EeFsPath>(path) }
}

fn cbytes(addr: i64) -> &'static [u8] {
    let p = core::ptr::with_exposed_provenance::<c_char>(addr as usize);
    if p.is_null() {
        b""
    } else {
        // SAFETY: live NUL-terminated string
        unsafe { CStr::from_ptr(p) }.to_bytes()
    }
}

fn ustring_global_bytes(g: *const c_void) -> &'static [u8] {
    wstr::narrow::obj(g as usize).bytes()
}

fn fwrite_bytes(file: P, bytes: &[u8]) {
    if file != 0 && !bytes.is_empty() {
        // SAFETY: live `FILE*`
        unsafe { libc::fwrite(bytes.as_ptr().cast(), 1, bytes.len(), file as *mut libc::FILE) };
    }
}

fn tex_surface(tex: *mut c_void) -> P {
    // SAFETY: live `GETexture*`
    unsafe { ee_ge_tex_get(cppobj::counted(tex as usize), EeGeTexVal::Surface) as P }
}

fn mm_fields<'a>(mm: P) -> &'a EeRtsMiniMapFields {
    // SAFETY: live `EEMiniMap*`
    unsafe { &*(mm as *const EeRtsMiniMapFields) }
}

fn pack_a4r4g4b4(c: GeColor) -> i64 {
    ee_ge_pack_color_float(2, c.red, c.green, c.blue, 1.0) as i64
}

fn game_window_rust() -> *mut ee_render::ge::smallobj::EeGeWin {
    // SAFETY: live `gGameWindow`
    unsafe { cppobj::plain(g::get!(gGameWindow) as usize) }
}

fn screen_dx7_at(id: u32) -> *mut ee_render::dx7::scrobj::EeDx7Screen {
    // SAFETY: live `gRasterizer`
    let rast = g::get!(gRasterizer) as usize;
    ge::screen_dx7(ge::rs(rast, id).screen as usize)
}

fn debug_out_bytes(bytes: &[u8]) {
    ee_base::error::debug_out(bytes);
}

/// Answers an `EeGameCpp` op from `EEMap.cpp` or `Empire Earth.cpp` in Rust; `None` falls through to C++.
pub(crate) fn int(op: O, p: P, a: &[i64; 8], f: &[f32; 8]) -> Option<i64> {
    // SAFETY: each arm mirrors the original C++ statement on live game objects
    unsafe {
        Some(match op {
            // ---- EEMap.cpp (EECore9OpB2)
            O::MpFileReadUlong => {
                let mut v: u32 = 0;
                let mut read: u32 = 0;
                let r = cppfile::file_read(
                    core::ptr::with_exposed_provenance_mut(p),
                    core::ptr::from_mut(&mut v).cast(),
                    4,
                    &mut read,
                ) as i64;
                if r == 0 {
                    *(core::ptr::with_exposed_provenance_mut::<u32>(a[0] as usize)) = v as u32;
                }
                r
            }
            O::MpDumpTitle => {
                fwrite_bytes(
                    p,
                    b"OUT OF SYNCH DUMP: ************************************************* MAP *********************************\n\n",
                );
                0
            }
            O::MpDumpTileTitle => {
                let s = format!("Tile X({}), Y({})\n", a[0] as i32, a[1] as i32);
                fwrite_bytes(p, s.as_bytes());
                0
            }
            O::MpDumpNewLine => {
                fwrite_bytes(p, b"\n");
                0
            }
            O::MpTerrainTextureSet => {
                let t = db_media::terrain_get(a[0] as i32);
                (*(t as *const EeGameTerrain)).members.mTextureSetID as u32 as i64
            }
            O::MpTerrainTextureSetOf => (*(cptr::<EeGameTerrain>(p as usize))).members.mTextureSetID as u32 as i64,
            O::MpTerrainAttach => {
                db_media::ee_gamecpp_db_terrain_attach(
                    core::ptr::with_exposed_provenance_mut(p),
                    core::ptr::with_exposed_provenance_mut::<c_void>(a[0] as usize),
                );
                0
            }
            O::MpTerrainSetTextureSet => {
                (*(ptr::<EeGameTerrain>(p as usize))).members.mTextureSetID = a[0] as u32 as i32;
                0
            }
            O::MpTileVecData => {
                let ptrs = p as *const *const i32;
                let (begin, end) = (*ptrs, *ptrs.add(1));
                if begin.is_null() || end <= begin {
                    0
                } else {
                    begin as usize as i64
                }
            }
            O::MpTileVecSize => {
                let ptrs = p as *const *const [i32; 2];
                let (begin, end) = (*ptrs, *ptrs.add(1));
                if begin.is_null() || end <= begin {
                    0
                } else {
                    end.offset_from(begin) as i64
                }
            }
            O::MpOrthographic => gobj::with_pref(|p| p.mB5D6) as i64,
            O::MpDenormalizePerspective => {
                let vp = &*super::rast::game_viewport();
                let pt = *(core::ptr::with_exposed_provenance::<Ge3DPoint>(a[0] as usize));
                *(core::ptr::with_exposed_provenance_mut::<Ge3DPoint>(a[1] as usize)) =
                    vp.denormalize_perspective_point(pt, f[0]);
                0
            }
            O::MpDenormalizeOrthographic => {
                let vp = &*super::rast::game_viewport();
                let pt = *(core::ptr::with_exposed_provenance::<Ge3DPoint>(a[0] as usize));
                *(core::ptr::with_exposed_provenance_mut::<Ge3DPoint>(a[1] as usize)) =
                    vp.denormalize_orthographic_point(pt);
                0
            }
            O::MpLineDefine => {
                let line = &mut *(core::ptr::with_exposed_provenance_mut::<Ge3DLine>(a[0] as usize));
                let p0 = *(core::ptr::with_exposed_provenance::<Ge3DPoint>(a[1] as usize));
                let p1 = *(core::ptr::with_exposed_provenance::<Ge3DPoint>(a[2] as usize));
                *line = Ge3DLine { start: p0, direction: GeVector::new(p1.x - p0.x, p1.y - p0.y, p1.z - p0.z) };
                0
            }
            O::MpLineSolveForZ => {
                let line = &*(core::ptr::with_exposed_provenance::<Ge3DLine>(a[0] as usize));
                match line.solve_for_z_point(f[0]) {
                    Some((t, pt)) => {
                        *(core::ptr::with_exposed_provenance_mut::<f32>(a[1] as usize)) = t;
                        *(core::ptr::with_exposed_provenance_mut::<Ge3DPoint>(a[2] as usize)) = pt;
                        1
                    }
                    None => 0,
                }
            }
            O::MmUnitLock => {
                ee_dx7sf_lock(ge::sf(mm_fields(p).mUnitSurface as usize));
                0
            }
            O::MmUnitUnlock => {
                ee_dx7sf_unlock(ge::sf(mm_fields(p).mUnitSurface as usize));
                0
            }
            O::MmUnitMemory => ee_dx7sf_memory(ge::sf(mm_fields(p).mUnitSurface as usize)) as usize as i64,
            O::MmUnitBytesPerRow => ee_dx7sf_bytes_per_row(ge::sf(mm_fields(p).mUnitSurface as usize)) as i64,
            O::MmUnitCopyToWorld => {
                let rect = core::ptr::with_exposed_provenance::<f32>(a[0] as usize);
                let dst = tex_surface(mm_fields(p).mWorldTexture.cast());
                ee_dx7sf_copy_to(ge::sf(mm_fields(p).mUnitSurface as usize), dst as *mut c_void, rect, rect, false);
                0
            }
            O::MmUnitClear => {
                ee_dx7sf_clear(
                    ge::sf(mm_fields(p).mUnitSurface as usize),
                    core::ptr::null(),
                    core::ptr::with_exposed_provenance::<f32>(a[0] as usize),
                    1.0,
                );
                0
            }
            O::MmTerrainLock => {
                let sf = tex_surface(mm_fields(p).mTerrainTexture.cast());
                ee_dx7sf_lock(ge::sf(sf));
                0
            }
            O::MmTerrainUnlock => {
                let sf = tex_surface(mm_fields(p).mTerrainTexture.cast());
                ee_dx7sf_unlock(ge::sf(sf));
                0
            }
            O::MmTerrainMemory => {
                let sf = tex_surface(mm_fields(p).mTerrainTexture.cast());
                ee_dx7sf_memory(ge::sf(sf)) as usize as i64
            }
            O::MmTerrainBytesPerRow => {
                let sf = tex_surface(mm_fields(p).mTerrainTexture.cast());
                ee_dx7sf_bytes_per_row(ge::sf(sf)) as i64
            }
            O::MmPackShade => pack_a4r4g4b4((*ee_sim::units::player_objects::objects_of(p as u64)).mShadeColor),
            O::MmPackPlayerColor => pack_a4r4g4b4((*ee_sim::units::player_objects::objects_of(p as u64)).mColor),
            O::MmTileDoppCount => super::map::tile_doppelgangers(p).len() as i64,
            O::MmTileDopp => super::map::tile_doppelgangers(p)[a[0] as usize] as i64,
            O::MmTerrainColor => {
                *(core::ptr::with_exposed_provenance_mut::<GeColor>(a[1] as usize)) =
                    db_media::terrain_color(a[0] as i32);
                0
            }
            O::TlImageSetTile => {
                (*(ptr::<ee_sim::units::obj_fields::EeUnitsDopFields>(p as usize))).mTile =
                    core::ptr::with_exposed_provenance_mut(a[0] as usize);
                0
            }
            O::TlDumpImage => {
                let s = format!("Doppelganger {} has unit id of {}\n", a[0] as u32, a[1] as u32);
                fwrite_bytes(p, s.as_bytes());
                0
            }
            O::TlWriteUlong => {
                let v = a[0] as u32;
                let mut written: u32 = 0;
                cppfile::file_write(
                    core::ptr::with_exposed_provenance_mut(p),
                    core::ptr::from_ref(&v).cast(),
                    4,
                    &mut written,
                ) as i64
            }

            // ---- Empire Earth.cpp (EECommandLineOp)
            O::EntrySetPlayerName => {
                wstr::assign(gobj::gPlayerName.0 as usize, cbytes(a[0]));
                0
            }
            O::EntrySetHostGameName => {
                let host = (addr_of!(gobj::gGamePreferences) as usize + gobj::SET_HOST_GAME_NAME) as P;
                wstr::assign(host, cbytes(a[0]));
                0
            }
            O::EntryPushMainMenu => {
                let mgr = g::get!(gUIManager).cast();
                let form = ee_ui::direct::form_by_id(mgr, crate::screens::ui_ids::EEFormID::kFormMainMenu as u32);
                ee_ui::direct::manager_call(mgr, ee_ui::managerobj::EeUiManagerCall::Push, form as isize, 0, 0);
                0
            }
            O::EntryPostAction => {
                crate::screens::es_direct::post_action(p);
                0
            }
            O::EntryOpenSavedGame => {
                let mut full = b"Saved Games\\".to_vec();
                full.extend_from_slice(cbytes(a[0]));
                let name = TempUStr::from_bytes(&full);
                let path = path_of(g::get!(gDataPath) as usize);
                let mut dir = TempSpec::startup();
                (*path).find_file(&name.0, &mut *(a[1] as usize as *mut *mut EeFsSpec), &mut dir.0) as i64
            }
            O::EntryOptionsWriteLock => {
                let lock = rec::g_world() + core::mem::offset_of!(gobj::WorldM, mLobbyOptions) + gobj::OPT_LOCK;
                ee_base::ts::ee_ts_lock_write((*(lock as *const *const c_void)).cast());
                0
            }
            O::EntryOptionsWriteUnlock => {
                let lock = rec::g_world() + core::mem::offset_of!(gobj::WorldM, mLobbyOptions) + gobj::OPT_LOCK;
                ee_base::ts::ee_ts_lock_write_unlock((*(lock as *const *const c_void)).cast());
                0
            }
            O::EntryOptionsMapTypeOf => {
                let spec = &*(cptr::<EeFsSpec>(p as usize));
                let map_type = rec::g_world() + core::mem::offset_of!(gobj::WorldM, mLobbyOptions) + gobj::OPT_MAP_TYPE;
                wstr::assign(map_type, spec.file.bytes());
                0
            }
            O::UsgSetDirectory => {
                let spec = ptr::<EeFsSpec>(p as usize);
                let mut dir = (*startup(true)).bytes().to_vec();
                dir.extend_from_slice(cbytes(a[0]));
                (*spec).directory.assign_bytes(&dir);
                0
            }
            O::UsgDelete => {
                CppFile(core::ptr::with_exposed_provenance_mut(p)).delete();
                0
            }
            O::UsgCreate => {
                CppFile(core::ptr::with_exposed_provenance_mut(p)).create();
                0
            }
            O::UsgFOpenWrite => CppFile(core::ptr::with_exposed_provenance_mut(p)).as_file_mut().fopen(c"w") as i64,
            O::UsgPuts => {
                let fp = (*(cptr::<EeFsSpec>(p as usize))).stream;
                if !fp.is_null() {
                    libc::fputs(core::ptr::with_exposed_provenance::<c_char>(a[0] as usize), fp.cast());
                }
                0
            }
            O::UsgFlush => {
                let fp = (*(cptr::<EeFsSpec>(p as usize))).stream;
                if !fp.is_null() {
                    libc::fflush(fp.cast());
                }
                0
            }
            O::UsgFirstFile => CppFile(core::ptr::with_exposed_provenance_mut(p)).as_file_mut().first_file(
                CStr::from_ptr(core::ptr::with_exposed_provenance::<c_char>(a[0] as usize)),
                &mut *core::ptr::with_exposed_provenance_mut::<EeFsSpec>(a[1] as usize),
                &*startup(false),
                &*startup(true),
            ) as i64,
            O::UsgFileName => (*(cptr::<EeFsSpec>(p as usize))).file.string() as usize as i64,

            // ---- Empire Earth.cpp (EEGameStateOp)
            O::OptPlayer => gobj::opt_slot(p, a[0] as u32) as i64,
            O::OptMapType => (p + gobj::OPT_MAP_TYPE) as i64,
            O::OptCampaignNameLength => wstr::len(p + gobj::OPT_CAMPAIGN_NAME),
            O::OptCopyCampaignName => {
                wstr::assign_from(p + gobj::OPT_CAMPAIGN_NAME, a[0] as usize + gobj::OPT_CAMPAIGN_NAME);
                0
            }
            O::OptCopyScenarioName => {
                wstr::assign_from(p + gobj::OPT_SCENARIO_NAME, a[0] as usize + gobj::OPT_SCENARIO_NAME);
                0
            }
            O::OptSetMapName => {
                wstr::assign_from(p + gobj::OPT_MAP_NAME, a[0] as usize);
                0
            }
            O::ResString => wstr::resource(p, a[0] as i32 as i64),
            O::ResStringVerify => {
                let r = wstr::resource(p, a[0] as i32 as i64);
                if r != 0 {
                    ee_base::error::verify("Empire Earth.cpp", a[1] as i32 as u32, "GetString == keseOK");
                }
                0
            }
            O::StrFormatFileError => {
                let head = wstr::bytes(p);
                let tail = wstr::bytes(a[0] as usize);
                let mut out = head;
                out.extend_from_slice(b"\n\"");
                out.extend_from_slice(&tail);
                out.push(b'"');
                wstr::assign(p, &out);
                0
            }
            O::StrAssignEmpty => {
                wstr::assign(p, b"");
                0
            }
            O::ArchiveNew => fs_direct::archive_new() as i64,
            O::ArchiveDelete => {
                fs_direct::archive_delete(p);
                0
            }
            O::ArchiveSet => {
                fs_direct::archive_set(p, a[0] as usize);
                0
            }
            O::DataPathAddArchive => {
                fs_direct::data_add_archive(p);
                0
            }
            O::DataPathFindFile => {
                let name = TempUStr::from_bytes((*(cptr::<EeUWideStringObj>(a[0] as usize))).bytes());
                let path = path_of(g::get!(gDataPath) as usize);
                let mut dir = TempSpec::startup();
                (*path).find_file(&name.0, &mut *(a[1] as usize as *mut *mut EeFsSpec), &mut dir.0) as i64
            }
            O::FileSpecSetVolumeStartup => {
                fs_direct::set_volume_startup(ptr::<EeFsSpec>(p as usize));
                0
            }
            O::FileSpecSetStartupData => {
                let tail: &[u8] = if a[0] != 0 { b"data\\Saved Games\\" } else { b"data\\Scenarios\\" };
                fs_direct::set_directory_startup(ptr::<EeFsSpec>(p as usize), tail);
                0
            }
            O::FileSpecSetFileW => {
                (*(ptr::<EeFsSpec>(p as usize)))
                    .file
                    .assign_bytes((*(cptr::<EeUWideStringObj>(a[0] as usize))).bytes());
                0
            }
            O::CampaignFileName => {
                let mut full = b"Campaigns\\".to_vec();
                full.extend_from_slice(&wstr::bytes(a[0] as usize + gobj::OPT_CAMPAIGN_NAME));
                full.extend_from_slice(ustring_global_bytes(addr_of!(gobj::gCampaignExtension).cast()));
                wstr::assign(p, &full);
                0
            }
            O::CampaignLoad => {
                let file = (*(cptr::<EeUWideStringObj>(a[0] as usize))).string();
                sys::ee_campaign_load(
                    core::ptr::with_exposed_provenance_mut(p),
                    file,
                    core::ptr::with_exposed_provenance_mut::<c_void>(a[1] as usize),
                    false,
                ) as i64
            }
            O::ValidateSaveGameFile => sys::ee_gamecpp_ps_validate(
                core::ptr::with_exposed_provenance_mut(p),
                core::ptr::with_exposed_provenance_mut::<c_void>(a[0] as usize),
            ) as i64,
            O::PlSetNameFromSlot => {
                let dst = &mut (*ee_sim::units::player_objects::names_of(p as u64)).mName;
                let name_off = gobj::opt_slot_name(0, 0) - gobj::opt_slot(0, 0);
                dst.as_obj().assign(&*(cptr::<EeUWideStringObj>(a[0] as usize + name_off)));
                0
            }
            O::PlSetCivilizationPoints => {
                let civ = crate::civilization::fields(ee_sim::units::player_objects::civilization_of(p as u64) as P);
                civ.mMaxPoints = a[0] as u32;
                civ.mAvailablePoints = a[0] as u32;
                0
            }
            O::LobbyMapTypeScenDefault => {
                let mut full = b"ScenDefault".to_vec();
                full.extend_from_slice(ustring_global_bytes(addr_of!(gobj::gScenarioExtension).cast()));
                let map_type = rec::g_world() + core::mem::offset_of!(gobj::WorldM, mLobbyOptions) + gobj::OPT_MAP_TYPE;
                wstr::assign(map_type, &full);
                0
            }

            // ---- Empire Earth.cpp (ee_gamecpp)
            O::WCampaignNameLength => {
                wstr::len(p + core::mem::offset_of!(gobj::WorldM, mGameOptions) + gobj::OPT_CAMPAIGN_NAME)
            }
            O::LobbyCampaignNameLength => {
                wstr::len(rec::g_world() + core::mem::offset_of!(gobj::WorldM, mLobbyOptions) + gobj::OPT_CAMPAIGN_NAME)
            }
            O::StPlayerIsLocalName => {
                let pl_name = (*ee_sim::units::player_objects::names_of(p as u64)).mName.as_obj().string();
                let other = if a[0] != 0 {
                    wstr::obj(gobj::gWonPlayerName.0 as usize).string()
                } else {
                    wstr::obj(gobj::gPlayerName.0 as usize).string()
                };
                (ee_base::plat_core::string::PlatMbsICmp(pl_name.cast(), other.cast()) == 0) as i64
            }
            O::ReportGameLoaded => {
                let checksum = p + gobj::STATE_CHECKSUM;
                sys::ee_gamecpp_report_load_failure(c"Game loaded.".as_ptr(), false, checksum as *mut c_void);
                0
            }
            O::PlEffectMedia => {
                let eff = ee_render::gfx::geffect_table::ee_gfx_geffect_get(a[0] as u32) as usize;
                if eff == 0 {
                    0
                } else {
                    (eff + core::mem::offset_of!(crate::preload_media::EeGameGraphicEffect, media_kind)) as i64
                }
            }
            O::PlClassName => {
                let cls = rec::uc_at(a[0] as usize);
                (*rec::class_ptr(cls)).name_ustring().as_ref().map_or(core::ptr::null(), |r| r.string) as usize as i64
            }
            O::PlCivSetName => {
                let civ = crate::civilization::fields(ee_sim::units::player_objects::civilization_of(p as u64) as P);
                civ.mName.as_obj().assign(&*(cptr::<EeUWideStringObj>(a[0] as usize)));
                civ.mUnchanged = false;
                0
            }
            O::HumanGetName => {
                let src = (*ee_sim::units::player_objects::names_of(p as u64)).mHumanName.as_obj();
                (*(ptr::<EeUWideStringObj>(a[0] as usize))).assign(&src);
                0
            }
            O::HumanSetName => {
                let mut dst = (*ee_sim::units::player_objects::names_of(p as u64)).mHumanName.as_obj();
                dst.assign(&*(cptr::<EeUWideStringObj>(a[0] as usize)));
                0
            }
            O::UiEditorForm => crate::screens::ui_objects::editor_form() as usize as i64,
            O::StrNew => Box::into_raw(Box::new(EeUWideStringObj::new())) as usize as i64,
            O::StrFree => {
                let mut obj = Box::from_raw(ptr::<EeUWideStringObj>(p as usize));
                obj.free();
                0
            }
            O::StrComputerName => {
                wstr::resource(p, ee_base::string_ids::IDS_COMPUTER as i64);
                0
            }
            O::GfxEffectLoad => {
                let eff = ee_render::gfx::geffect_table::ee_gfx_geffect_get(a[0] as i32 as u32) as usize;
                if eff != 0 {
                    crate::preload_media::effect_load(eff, a[1] != 0);
                }
                0
            }
            O::GfxEffectUnload => {
                let eff = ee_render::gfx::geffect_table::ee_gfx_geffect_get(a[0] as i32 as u32) as usize;
                if eff != 0 {
                    crate::preload_media::effect_unload(eff);
                }
                0
            }
            O::SoundObjectLoad => {
                let s = crate::preload_media::sound_get(a[0] as i32 as u32);
                if s != 0 {
                    crate::preload_media::ee_media_load(s as *mut c_void, true);
                }
                0
            }
            O::SoundObjectUnload => {
                let s = crate::preload_media::sound_get(a[0] as i32 as u32);
                if s != 0 {
                    crate::preload_media::ee_media_load(s as *mut c_void, false);
                }
                0
            }
            O::DumpBlankLines => {
                let fp = (*(cptr::<EeFsSpec>(p as usize))).stream;
                if !fp.is_null() {
                    fwrite_bytes(fp as usize, b"\n\n");
                }
                0
            }
            O::DumpLeakTitle => {
                let fp = (*(cptr::<EeFsSpec>(p as usize))).stream;
                if !fp.is_null() {
                    fwrite_bytes(fp as usize, b"REFERENCE COUNTED MEMORY LEAKS\n\n");
                }
                0
            }

            // ---- Empire Earth.cpp (EEStartupOp)
            O::WindowHide => {
                sys::PlatWindowShow(ee_ge_win_os(game_window_rust()).cast(), 0);
                0
            }
            O::MessageShowError => {
                let text = (*(cptr::<EeUWideStringObj>(p))).string();
                let title = (*(cptr::<EeUWideStringObj>(a[0] as usize))).string();
                // PLAT_MESSAGE_ERROR (1) | PLAT_MESSAGE_SYSTEM_MODAL (4) | PLAT_MESSAGE_FOREGROUND (8)
                sys::PlatMessageShow(text, title, 1 | 4 | 8);
                0
            }
            O::PrefFullScreen => gobj::with_pref(|p| p.mFullScreen) as i64,
            O::WindowResize => {
                ee_ge_win_resize(game_window_rust(), a[0] as u32, a[1] as u32);
                0
            }
            O::WindowHeight => ee_ge_win_size(game_window_rust(), true) as i64,
            O::WindowRaise => {
                sys::PlatWindowRaise(ee_ge_win_os(game_window_rust()).cast());
                0
            }
            O::WindowSetFixedSize => {
                sys::PlatWindowSetFixedSize(ee_ge_win_os(game_window_rust()).cast(), 1);
                0
            }
            O::WindowTextInputStart => {
                sys::PlatTextInputStart(ee_ge_win_os(game_window_rust()).cast(), 0, 0, 0, 0);
                0
            }
            O::DisplayLogicalSize => sys::PlatWindowGetDisplayLogicalSize(
                core::ptr::null_mut(),
                core::ptr::with_exposed_provenance_mut::<i32>(a[0] as usize),
                core::ptr::with_exposed_provenance_mut::<i32>(a[1] as usize),
            ) as i64,
            O::GameSizeFromPreferences => {
                let pr = gobj::settings();
                sys::gx_game_size(
                    (*pr).mUIScale as u32,
                    !(*pr).mFullScreen,
                    core::ptr::addr_of_mut!((*pr).mGameWindowWidth),
                    core::ptr::addr_of_mut!((*pr).mGameWindowHeight),
                );
                0
            }
            O::RectRoundToNearest => {
                let r =
                    &mut *(core::ptr::with_exposed_provenance_mut::<ee_base::math::types::GeRectangle>(a[0] as usize));
                r.left = r.left.round_ties_even();
                r.top = r.top.round_ties_even();
                r.right = r.right.round_ties_even();
                r.bottom = r.bottom.round_ties_even();
                0
            }
            O::ScreenModeCount => ee_dx7sc_mode_count(screen_dx7_at(a[0] as u32)) as i64,
            O::ScreenSetMode => {
                ee_dx7sc_set_mode(screen_dx7_at(a[0] as u32), a[1] as u32);
                0
            }
            O::ScreenCurrentModeIndex => {
                ee_dx7sc_current_mode_index(screen_dx7_at(gobj::with_pref(|p| p.mScreenID as u32))) as i64
            }
            O::Screen32BitDevice => ee_dx7sc_flag(screen_dx7_at(gobj::with_pref(|p| p.mScreenID as u32)), 5) as i64,
            O::Screen32BitTexture => ee_dx7sc_flag(screen_dx7_at(gobj::with_pref(|p| p.mScreenID as u32)), 6) as i64,
            O::DebugVideoModeActive => {
                debug_out_bytes(b"!::EESetVideoMode: Requested video mode is already active.\n");
                0
            }
            O::DebugVideoModeChanged => {
                let m = &*(core::ptr::with_exposed_provenance::<super::utilities::EeGamecppVideoMode>(a[0] as usize));
                let s = format!(
                    "!::EESetVideoMode: Video mode changed to {}x{}x{} at {}Hz.\n",
                    m.width, m.height, m.bit_count, m.refresh_rate
                );
                debug_out_bytes(s.as_bytes());
                0
            }
            O::UStrNew => Box::into_raw(Box::new(EeUStringObj::new())) as usize as i64,
            O::UStrFree => {
                let mut obj = Box::from_raw(ptr::<EeUStringObj>(p as usize));
                obj.free();
                0
            }
            O::UStrFromW => {
                (*(ptr::<EeUStringObj>(p))).assign_bytes((*(cptr::<EeUWideStringObj>(a[0] as usize))).bytes());
                0
            }
            O::FsPathAddArchive => {
                (*path_of(p)).add_archive(&*core::ptr::with_exposed_provenance::<EeFsArchiveObj>(a[0] as usize), true);
                0
            }
            O::FsPathAddDirectory => {
                fs_direct::path_add_directory(p, a[0] as usize);
                0
            }
            O::FileSpecSetArchiveName => {
                let mut name = b"data".to_vec();
                name.extend_from_slice(ustring_global_bytes(addr_of!(gobj::gU530B88).cast()));
                (*(ptr::<EeFsSpec>(p as usize))).file.assign_bytes(&name);
                0
            }
            O::FileSpecSetCivilizationDir => {
                fs_direct::set_directory_startup(ptr::<EeFsSpec>(p as usize), b"Users\\default\\Civilizations\\");
                0
            }
            O::FileSpecSetUserCivilizationsDir => {
                let mut tail = b"Users\\default\\".to_vec();
                tail.extend_from_slice(&wstr::bytes(a[0] as usize));
                tail.push(b'\\');
                fs_direct::set_directory_startup(ptr::<EeFsSpec>(p as usize), &tail);
                0
            }
            O::FileSpecIsDirectory => (*ptr::<EeFsSpec>(p as usize)).is_directory() as i64,
            O::FileSpecCreateDirectory => {
                (*ptr::<EeFsSpec>(p as usize)).create_directory();
                0
            }
            O::DataArchivePresent => {
                let mut path = (*startup(false)).bytes().to_vec();
                path.extend_from_slice((*startup(true)).bytes());
                path.extend_from_slice(b"data\\data");
                path.extend_from_slice(ustring_global_bytes(addr_of!(gobj::gU530B88).cast()));
                path.push(0);
                (sys::PlatPathGetAttributes(path.as_ptr().cast()) != u32::MAX) as i64
            }
            O::SetDataPath => {
                g::set!(gDataPath, core::ptr::with_exposed_provenance_mut(p));
                0
            }
            O::SetCivPath => {
                g::set!(gCivilizationDataPath, core::ptr::with_exposed_provenance_mut(p));
                0
            }
            O::StrFormatMusicFolder => {
                let mut path = (*startup(false)).bytes().to_vec();
                path.extend_from_slice((*startup(true)).bytes());
                path.extend_from_slice(b"Data\\Music\\");
                wstr::assign(p, &path);
                0
            }
            O::UStrHasSoundExtension => {
                let b = wstr::narrow::bytes(p);
                let ok = b.len() > 4
                    && (b[b.len() - 4..].eq_ignore_ascii_case(b".wav")
                        || b[b.len() - 4..].eq_ignore_ascii_case(b".mp3"));
                ok as i64
            }
            O::UStrWithExtension => {
                let mut b = wstr::narrow::bytes(a[0] as usize);
                b.extend_from_slice(if a[1] != 0 { b".mp3" } else { b".wav" });
                wstr::narrow::assign(p, &b);
                0
            }
            O::DbLoadGfxEffects => {
                crate::preload_media::ee_preload_load_effects(core::ptr::with_exposed_provenance_mut(p)) as i64
            }
            O::DbLoadTechTree => sys::ee_gamecpp_tech_load_file(
                addr_of!(gobj::gTechTree) as *mut c_void,
                core::ptr::with_exposed_provenance_mut(p),
            ) as i64,
            O::DbLoadPremadeCivs => sys::ee_screens_civm_load(p, 1) as i64,
            O::EntrySpecFirstFile => {
                let pat = CStr::from_ptr((*(cptr::<EeUStringObj>(a[0] as usize))).string());
                CppFile(core::ptr::with_exposed_provenance_mut(p)).as_file_mut().first_file(
                    pat,
                    &mut *core::ptr::with_exposed_provenance_mut::<EeFsSpec>(a[1] as usize),
                    &*startup(false),
                    &*startup(true),
                ) as i64
            }
            O::EntrySpecNextFile => CppFile(core::ptr::with_exposed_provenance_mut(p))
                .as_file_mut()
                .next_file(&mut *core::ptr::with_exposed_provenance_mut::<EeFsSpec>(a[0] as usize))
                as i64,
            O::EntrySpecFileIsNot => {
                let f = (*(cptr::<EeFsSpec>(p as usize))).file.string();
                (ee_base::plat_core::string::PlatStrICmp(
                    f,
                    core::ptr::with_exposed_provenance::<c_char>(a[0] as usize),
                ) != 0) as i64
            }
            O::EntrySpecFullPath => {
                let s = &*(cptr::<EeFsSpec>(p as usize));
                let mut full = s.volume.bytes().to_vec();
                full.extend_from_slice(s.directory.bytes());
                full.extend_from_slice(s.file.bytes());
                wstr::narrow::assign(a[0] as usize, &full);
                0
            }
            O::EntryUStrData => (*(cptr::<EeUStringObj>(p))).string() as usize as i64,
            O::EntryUStrSet => {
                wstr::narrow::assign(p, cbytes(a[0]));
                0
            }
            O::EntryStrData => (*(cptr::<EeUWideStringObj>(p))).string() as usize as i64,
            O::EntryVersionTrim => {
                let w = wstr::obj_mut(addr_of!(gobj::gGameVersion) as usize);
                if !w.string().is_null() {
                    let b = w.bytes();
                    let pos = b.iter().position(|&c| c == b'v').unwrap_or(b.len());
                    let trimmed = if pos < b.len() { b[pos..].to_vec() } else { Vec::new() };
                    w.assign_bytes(&trimmed);
                }
                0
            }
            O::EntryVersionAppend => {
                wstr::append(addr_of!(gobj::gGameVersion) as usize, cbytes(a[0]));
                0
            }
            O::C12GameWindowSize => {
                let w = g::get!(gGameWindow);
                if w.is_null() {
                    0
                } else {
                    ee_ge_win_size(cppobj::plain(w as usize), a[0] != 0) as i64
                }
            }
            O::RunUserInterface => sys::ee_screens_ui_run(g::get!(gUserInterface)) as i64,

            // ---- Empire Earth.cpp (EECore10OpD)
            // the frame's copy of the viewport (gU4E8F08), not gViewport
            O::DuCameraInverseApply => {
                let inv = (*super::rast::frame_viewport()).camera_inverse;
                let pt = *(cptr::<Ge3DPoint>(p as usize));
                *(core::ptr::with_exposed_provenance_mut::<Ge3DPoint>(a[0] as usize)) = inv.apply_point(pt);
                0
            }
            O::DuCameraNormalize => {
                let vp = &*super::rast::frame_viewport();
                let pt = *(core::ptr::with_exposed_provenance::<Ge3DPoint>(a[0] as usize));
                let (out, depth) = vp.normalize_camera_point(pt, !gobj::with_pref(|p| p.mB5D6));
                *(core::ptr::with_exposed_provenance_mut::<Ge3DPoint>(a[1] as usize)) = out;
                *(core::ptr::with_exposed_provenance_mut::<f32>(a[2] as usize)) = depth;
                0
            }
            O::DuIsClient => (crate::gamecpp::net::global().is_client()) as i64,
            O::DuServerState => {
                crate::gamecpp::net::global().sv_get(ee_net::net::ffi_server::EeNetSvGet::GameState) as i64
            }

            O::MusicObjectsClear => {
                crate::preload_media::clear_songs();
                0
            }
            O::TileSetUnitListPool => {
                crate::rts::tile::set_unit_list_pool_size(a[0] as u32, a[1] as u32);
                0
            }
            O::TileReleaseUnitListPool => {
                crate::rts::tile::release_unit_list_pool();
                0
            }
            O::TerrainTypesUnload => {
                ee_data::tables::ee_data_list_clear(ee_data::tables::EeDataList::TerrainTypes);
                0
            }
            O::WorldTableClear => {
                ee_data::tables::ee_data_world_clear();
                0
            }
            O::MmUiUpdate => {
                #[cfg(not(test))]
                crate::screens::mini_map_calls::ffi::ee_screens_mm_update(p);
                0
            }
            O::MmPackDark => {
                let mut c = [0.0f32; 3];
                ee_data::tables::ee_data_player_color(a[0] as u32 as usize, 2, &mut c);
                ee_ge_pack_color_float(2, c[0], c[1], c[2], 1.0) as i64
            }
            O::MmPackColor2 => {
                let mut c = [0.0f32; 3];
                ee_data::tables::ee_data_player_color(a[0] as u32 as usize, 1, &mut c);
                ee_ge_pack_color_float(2, c[0], c[1], c[2], 1.0) as i64
            }
            O::MpTypeCount => ee_data::tables::ee_data_list_count(ee_data::tables::EeDataList::TerrainTypes) as i64,
            O::MpTypeGet => {
                ee_data::tables::ee_data_list_get(ee_data::tables::EeDataList::TerrainTypes, a[0] as u32 as usize)
                    as usize as i64
            }
            O::MpTypeColorSet => {
                let t = ee_data::tables::ee_data_list_get(
                    ee_data::tables::EeDataList::TerrainTypes,
                    a[0] as i32 as u32 as usize,
                ) as *const ee_data::tables::EeDataTerrainTypeFields;
                (*t).mColorSetID as i64
            }
            O::MpColorAt => {
                let colors = ee_data::db_tables::terrain_colors();
                let entry = colors.at(a[0] as u32 as usize) as *const db_media::EeGameTerrainColor;
                *(core::ptr::with_exposed_provenance_mut::<ee_base::records::GeColor>(a[1] as usize)) = (*entry).mColor;
                0
            }
            O::DkModelCenter => {
                let model = (*(cptr::<ee_sim::world::unit::Unit>(p as usize))).physical_model.model as usize;
                let m = ee_render::ge::cppobj::counted::<ee_render::ge::modobj::EeGeModel>(model);
                let center = ee_render::ge::modobj::ee_ge_mod_ptr(m, ee_render::ge::modobj::EeGeModPtr::Center)
                    as *const ee_base::math::types::Ge3DPoint;
                *(core::ptr::with_exposed_provenance_mut::<ee_base::math::types::Ge3DPoint>(a[0] as usize)) = *center;
                0
            }
            O::OptAssign => {
                super::options::ee_gamecpp_options_assign(
                    core::ptr::with_exposed_provenance_mut(p),
                    core::ptr::with_exposed_provenance::<c_void>(a[0] as usize),
                );
                0
            }
            O::UiSetLoadingText => {
                crate::screens::ui_objects::ui_set_loading_text(a[0] as i32);
                0
            }
            O::WOptionsPlayerColorFix => {
                let pl = rec::g_player(a[0] as usize);
                let color = (*ee_sim::units::player_objects::objects_of(pl as u64)).mColor;
                let idx = ee_data::tables::ee_data_player_color_find(color.red, color.green, color.blue) as u32;
                let opts = p + core::mem::offset_of!(gobj::WorldM, mGameOptions);
                let slot =
                    gobj::opt_slot(opts, (a[0] - 1) as u32) as *mut crate::app::game_options::EeAppOptionsPlayerFields;
                (*slot).mColor = idx;
                0
            }
            O::PlAddPendingUnits => {
                let lists = &mut *(*ee_sim::units::player_objects::objects_of(p as u64)).mGroupLists.as_ptr();
                crate::rts::units::ffi::ee_rts_eeplayer_add_pending_units(
                    core::ptr::with_exposed_provenance_mut(p),
                    lists,
                    a[0] != 0,
                    a[1] != 0,
                );
                0
            }
            O::PlLoadButtons => {
                ee_sim::units::host_fwd::player_class_media(
                    p as u64,
                    a[0] as i32,
                    ee_sim::units::upgrade_media::EE_UNITS_UPGRADE_MEDIA_LOAD_BUTTONS,
                );
                0
            }
            O::PlUnloadClassMedia => {
                ee_sim::units::host_fwd::player_class_media(
                    p as u64,
                    a[0] as i32,
                    ee_sim::units::upgrade_media::EE_UNITS_UPGRADE_MEDIA_UNLOAD,
                );
                0
            }
            O::PlUnloadClassButtons => {
                ee_sim::units::host_fwd::player_class_media(
                    p as u64,
                    a[0] as i32,
                    ee_sim::units::upgrade_media::EE_UNITS_UPGRADE_MEDIA_UNLOAD_BUTTONS,
                );
                0
            }
            O::PlColorIsPlayerColor => {
                let mut c = [0.0f32; 3];
                ee_data::tables::ee_data_player_color(a[0] as u32 as usize, 0, &mut c);
                let pl_c = (*ee_sim::units::player_objects::objects_of(p as u64)).mColor;
                i64::from(c[0] == pl_c.red && c[1] == pl_c.green && c[2] == pl_c.blue)
            }
            O::PlSetPlayerColor => {
                let mut c = [0.0f32; 3];
                ee_data::tables::ee_data_player_color(a[0] as u32 as usize, 0, &mut c);
                let po = &mut *ee_sim::units::player_objects::objects_of(p as u64);
                ee_sim::units::player_rest::set_player_color(&mut po.mColor, &mut po.mShadeColor, c);
                0
            }
            O::WsStatsSet => {
                super::msg_direct::statistics_record(rec::g_player(a[0] as usize), 0, a[1] as i32, a[2] as i32);
                0
            }
            O::ModelsRemoveAll => {
                let mm = *(g::get!(gModelManager) as *const *mut ee_render::ge::manobj::EeGeModelManager);
                ee_render::ge::manobj::ee_ge_modman_remove_all(mm);
                0
            }
            O::TexturesRemoveAll => {
                let tm = *(g::get!(gTextureManager) as *const *mut ee_render::ge::texobj::EeGeTextureManager);
                ee_render::ge::texobj::ee_ge_texman_remove_all(tm);
                0
            }
            O::TexturesRefreshAll => {
                let tm = *(g::get!(gTextureManager) as *const *mut ee_render::ge::texobj::EeGeTextureManager);
                ee_render::ge::texobj::ee_ge_texman_refresh_all(tm) as i64
            }
            O::ConductorSetChannelGroups => {
                let mixer = g::get!(gConductor) as usize;
                let c = ee_audio::sound::mixerobj::ee_sound_mixer_conductor(mixer);
                ee_audio::sound::conductorobj::ee_sound_conductor_set_channel_group_count(c, a[0] as u32 as u32) as i64
            }
            O::ConductorSetState => {
                let mixer = g::get!(gConductor) as usize;
                let c = ee_audio::sound::mixerobj::ee_sound_mixer_conductor(mixer);
                ee_audio::sound::conductorobj::ee_sound_conductor_set_state(c, a[0] as i32 as u32) as i64
            }
            O::ConductorSetReverb => {
                let mixer = g::get!(gConductor) as usize;
                let c = ee_audio::sound::mixerobj::ee_sound_mixer_conductor(mixer);
                ee_audio::sound::conductorobj::ee_sound_conductor_set_reverb(c, a[0] as i32 as u32);
                0
            }
            O::ConductorSetVolumePref => {
                let mixer = g::get!(gConductor) as usize;
                let c = ee_audio::sound::mixerobj::ee_sound_mixer_conductor(mixer);
                ee_audio::sound::conductorobj::ee_sound_conductor_set_volume(c, gobj::with_pref(|p| p.mMusicVolume));
                0
            }
            O::ConductorSetIntensity0 => {
                let mixer = g::get!(gConductor) as usize;
                let c = ee_audio::sound::mixerobj::ee_sound_mixer_conductor(mixer);
                ee_audio::sound::conductorobj::ee_sound_conductor_set_intensity(c, 0, false);
                0
            }
            O::ConductorSetMusicFolder => {
                let mixer = g::get!(gConductor) as usize;
                let c = ee_audio::sound::mixerobj::ee_sound_mixer_conductor(mixer);
                let text = (*(cptr::<EeUWideStringObj>(p))).bytes();
                ee_audio::sound::conductorobj::ee_sound_conductor_set_music_folder(c, text) as i64
            }
            O::RunFsInitialize => {
                let mut empty = ee_base::fs::spec::EeFsString::blank();
                ee_base::fs::spec::ee_fs_initialize(
                    &empty,
                    ee_base::ustring::ee_ustring_startup_path(false).cast(),
                    ee_base::ustring::ee_ustring_startup_path(true).cast(),
                );
                empty.free();
                0
            }
            O::DuPlaySound => {
                let s = &*(cptr::<crate::preload_media::EeGameSound>(p as usize));
                let sm = g::get!(gSoundManager) as usize;
                ee_audio::sound::managerobj::ee_sound_manager_play(
                    sm,
                    s.members.mSampleID as u32,
                    s.fields.mVolume,
                    0.0,
                    1.0,
                    false,
                ) as i64
            }
            O::DuSound1Frame => {
                let go = &*(cptr::<crate::preload_media::EeGameGraphicObject>(p as usize));
                go.fields.mSound1Frames[a[0] as usize] as i64
            }
            O::DuSound2Frame => {
                let go = &*(cptr::<crate::preload_media::EeGameGraphicObject>(p as usize));
                go.fields.mSound2Frames[a[0] as usize] as i64
            }
            O::DuSound1 => {
                let go = &*(cptr::<crate::preload_media::EeGameGraphicObject>(p as usize));
                go.mSounds1[a[0] as usize] as usize as i64
            }
            O::DuSound2 => {
                let go = &*(cptr::<crate::preload_media::EeGameGraphicObject>(p as usize));
                go.mSounds2[a[0] as usize] as usize as i64
            }
            O::DuNodeSample => {
                let sm = g::get!(gSoundManager) as usize;
                ee_audio::sound::managerobj::ee_sound_manager_node_sample_id(sm, p) as i64
            }
            O::DuNodeLooping => {
                let sm = g::get!(gSoundManager) as usize;
                ee_audio::sound::managerobj::ee_sound_manager_node_is_looping(sm, p) as i64
            }
            O::DuNodeSetParameters => {
                let sm = g::get!(gSoundManager) as usize;
                ee_audio::sound::managerobj::ee_sound_manager_node_set_parameters(sm, p, f[0], f[1], f[2]);
                0
            }
            O::DuNodeStop => {
                let sm = g::get!(gSoundManager) as usize;
                ee_audio::sound::managerobj::ee_sound_manager_stop_node(sm, p, a[0] != 0);
                0
            }
            // ---- Empire Earth.cpp (sound, graphics, mouse, db, archives)
            O::SoundSetPath => {
                ee_audio::sound::managerobj::ee_sound_manager_set_path(
                    g::get!(gSoundManager) as usize,
                    g::get!(gDataPath) as usize,
                );
                0
            }
            O::SoundSetMuted => {
                ee_audio::sound::managerobj::ee_sound_manager_set_muted(g::get!(gSoundManager) as usize, a[0] != 0);
                0
            }
            O::NewSoundManager => {
                g::set!(
                    gSoundManager,
                    ee_audio::sound::managerobj::ee_sound_manager_new(
                        g::get!(gDataPath) as usize,
                        g::get!(gConductor) as usize,
                        50,
                        0,
                    ) as *mut c_void
                );
                0
            }
            O::SoundSetMaxChannels => {
                ee_audio::sound::managerobj::ee_sound_manager_set_max_channels(
                    g::get!(gSoundManager) as usize,
                    a[0] as u32 as u32,
                );
                0
            }
            O::SoundSetMasterVolumePref => {
                ee_audio::sound::managerobj::ee_sound_manager_set_master_volume(
                    g::get!(gSoundManager) as usize,
                    gobj::with_pref(|p| p.mSoundVolume),
                );
                0
            }
            O::SoundSetCategoryPriority => {
                ee_audio::sound::managerobj::ee_sound_manager_set_category_priority(
                    g::get!(gSoundManager) as usize,
                    a[0] as u32 as u32,
                    a[1] as i32 as u32,
                );
                0
            }
            O::SoundSetCategoryPercentage => {
                ee_audio::sound::managerobj::ee_sound_manager_set_category_percentage(
                    g::get!(gSoundManager) as usize,
                    a[0] as u32 as u32,
                    f[0],
                );
                0
            }
            O::SoundSetLatency => {
                ee_audio::sound::managerobj::ee_sound_manager_set_latency(
                    g::get!(gSoundManager) as usize,
                    a[0] as u32 as u32,
                );
                0
            }
            O::SoundStopOneShots => {
                ee_audio::sound::managerobj::ee_sound_manager_stop_all_one_shots(g::get!(gSoundManager) as usize);
                0
            }
            O::SoundManagerDestroy => {
                let sm = g::swap!(gSoundManager, core::ptr::null_mut());
                ee_audio::sound::managerobj::ee_sound_manager_free(sm as usize);
                0
            }
            O::SoundPoolDump => 0,
            O::SoundLoad => {
                let text = (*(cptr::<EeUStringObj>(p))).bytes();
                let r = ee_audio::sound::managerobj::ee_sound_manager_load(
                    g::get!(gSoundManager) as usize,
                    text,
                    a[0] as u32 as u32,
                    1,
                );
                if r >= 0xffff_fffeu32 {
                    r as i32 as i32 as u32 as i64
                } else {
                    r as i64
                }
            }
            O::SoundPlaySample => {
                let r = ee_audio::sound::managerobj::ee_sound_manager_play(
                    g::get!(gSoundManager) as usize,
                    a[0] as u32 as u32,
                    1.0,
                    0.0,
                    1.0,
                    false,
                );
                if r >= 0xffff_fffeu32 {
                    r as i32 as i32 as u32 as i64
                } else {
                    r as i64
                }
            }
            O::SoundRegisterOneShot => {
                ee_audio::sound::managerobj::ee_sound_manager_register_one_shot(
                    g::get!(gSoundManager) as usize,
                    a[0] as u32 as u32,
                    a[1] as u32 as u32,
                );
                0
            }
            O::UiPostUpdateBackground => {
                sys::ee_screens_ui_post(
                    g::get!(gUserInterface).cast(),
                    0x403,
                    core::ptr::null_mut(),
                    core::ptr::null_mut(),
                );
                0
            }
            O::UiPostPauseInformation => {
                sys::ee_screens_ui_post(
                    g::get!(gUserInterface).cast(),
                    0x427,
                    (a[0] != 0) as usize as *mut c_void,
                    core::ptr::null_mut(),
                );
                0
            }
            O::GraphicsReleaseScene => {
                super::scenario_host::graphics_post(0x504, 0);
                0
            }
            O::GraphicsInitialiseScene => {
                super::scenario_host::graphics_post(0x503, 0);
                0
            }
            O::GfxShutdown => {
                sys::ee_rts_graphics_shutdown(g::get!(gGraphics));
                0
            }
            O::MousePointerPostSurface => {
                let sid = gobj::with_pref(|p| p.mScreenID as u32);
                let surf = super::rast::rast_on(sid).primary_surface();
                sys::ee_rts_mouse_pointer_post(0x405, surf);
                0
            }
            O::GfxSetSecondarySurface => {
                let sid = gobj::with_pref(|p| p.mScreenID as u32);
                let surf = super::rast::rast_on(sid).secondary_surface();
                sys::ee_rts_graphics_set_surface(g::get!(gGraphics), surf);
                0
            }
            O::RastPrimaryPresent => (!super::rast::rast_on(a[0] as u32).primary_surface().is_null()) as i64,
            O::RastSecondaryPresent => (!super::rast::rast_on(a[0] as u32).secondary_surface().is_null()) as i64,
            O::MouseSetWindowBounds => {
                let win = g::get!(gGameWindow) as usize;
                let w = ee_ge_win_size(cppobj::plain(win), false) as f32;
                let h = ee_ge_win_size(cppobj::plain(win), true) as f32;
                let mouse = g::get!(gMouse) as *mut crate::rts::mouse::EeRtsMouseFields;
                (*mouse).mBounds = ee_base::records::GeRectangle { left: 0.0, top: 0.0, right: w, bottom: h };
                0
            }
            O::MouseSetPositionXY => {
                let mouse = g::get!(gMouse) as *mut crate::rts::mouse::EeRtsMouseFields;
                (*mouse).mPosition = ee_base::records::Ge2DPoint { x: f[0], y: f[1] };
                ee_render::gfx::ffi::ee_gfx_mouse_clamp(&mut (*mouse).mPosition, &(*mouse).mBounds);
                0
            }
            O::MouseSetSensitivityPref => {
                let mouse = g::get!(gMouse) as *mut crate::rts::mouse::EeRtsMouseFields;
                (*mouse).mSensitivity = gobj::with_pref(|p| p.mMouseSensitivity);
                0
            }
            O::GfxEffectsSortMedia => {
                let media = ee_data::db_tables::media().snapshot();
                sys::ee_gfx_geffect_sort_media(&media);
                0
            }
            O::EntryArchiveCount => (*path_of(g::get!(gDataPath) as usize)).archive_count() as i64,
            O::MemFileRewind => {
                if let Some(st) = (*(ptr::<ee_base::fs::spec::EeFsMemFileObj>(p as usize))).state_mut() {
                    st.set_position(0, 0);
                }
                0
            }
            O::RastPrimaryClear => {
                let surf = super::rast::rast_on(a[0] as u32).primary_surface() as usize;
                let rect = *(a[1] as usize as *const [f32; 4]);
                let black = [0.0f32; 4];
                ee_dx7sf_clear(
                    cppobj::counted::<ee_render::dx7::surfobj::EeDx7Surface>(surf),
                    rect.as_ptr(),
                    black.as_ptr(),
                    1.0,
                );
                0
            }
            O::RastSecondaryClear => {
                let surf = super::rast::rast_on(a[0] as u32).secondary_surface() as usize;
                let rect = *(a[1] as usize as *const [f32; 4]);
                let black = [0.0f32; 4];
                ee_dx7sf_clear(
                    cppobj::counted::<ee_render::dx7::surfobj::EeDx7Surface>(surf),
                    rect.as_ptr(),
                    black.as_ptr(),
                    1.0,
                );
                0
            }
            O::ScreenCurrentMode => {
                let scr = super::rast::screen_dx7(super::rast::rast_on(a[0] as u32).screen_object());
                let mode = ee_render::dx7::scrobj::ee_dx7sc_current_mode(scr);
                *(core::ptr::with_exposed_provenance_mut::<ee_render::dx7::screen::VideoMode>(a[1] as usize)) = *mode;
                0
            }
            O::ScreenMode => {
                let scr = super::rast::screen_dx7(super::rast::rast_on(a[0] as u32).screen_object());
                let mode = ee_render::dx7::scrobj::ee_dx7sc_mode(scr, a[1] as u32);
                *(core::ptr::with_exposed_provenance_mut::<ee_render::dx7::screen::VideoMode>(a[2] as usize)) = *mode;
                0
            }
            O::ScreenDesktopRect => {
                let sid = gobj::with_pref(|p| p.mScreenID as u32);
                let scr = super::rast::screen_dx7(super::rast::rast_on(sid).screen_object());
                let rect = ee_render::dx7::scrobj::ee_dx7sc_desktop_rectangle(scr);
                core::ptr::copy_nonoverlapping(rect, core::ptr::with_exposed_provenance_mut::<f32>(a[0] as usize), 4);
                0
            }
            O::UiSetLeftHandedPref => {
                ee_ui::lle_manager::ee_ui_mouse_set_left_handed(!gobj::with_pref(|p| p.mRightHandMouseOrientation));
                0
            }
            O::UiSetBorderColors => {
                let dark = [f[0], f[1], f[2], 1.0f32];
                let light = [f[3], f[4], f[5], 1.0f32];
                ee_ui::lle_control::ee_ui_set_border_colors(dark.as_ptr(), light.as_ptr());
                0
            }
            O::PreloadShutdown => {
                let pre = g::get!(gDataPreLoading) as *const crate::preload::EePreloadFields;
                super::startup::ee_gamecpp_startup_quit_thread((*pre).mThread.cast(), (*pre).mThreadDone.cast());
                0
            }
            O::SoundMaxChannels => {
                ee_audio::sound::managerobj::ee_sound_manager_mixer_value(g::get!(gSoundManager) as usize, 0) as i64
            }
            O::LogAfterGone => {
                let id = rec::rts(p).mUnitID;
                eprintln!("EE-UNITLIST: placement after a unit no longer in the list (id {id:08x}), from the head");
                0
            }
            O::LogSkipRemoved => {
                let id = rec::rts(p).mUnitID;
                let cls = rec::unit_class(p);
                let name = rec::class_ptr(cls).as_ref().map_or("", |c| c.name_str());
                let x = rec::rts(p).mTileX;
                let y = rec::rts(p).mTileY;
                eprintln!("EE-UNITLIST: placement skips a removed unit (id {id:08x}, {name}, tile {x},{y})");
                0
            }
            O::UnIsFoundation => {
                let cx = rec::complex_of(p);
                i64::from(cx != 0 && rec::cx(cx).mIsFoundation)
            }
            O::MusicStart => {
                #[cfg(not(test))]
                super::music_io::request_start(g::get!(gMusicManager));
                0
            }
            O::MusicStop => {
                super::music_io::ee_musiccpp_request_stop(g::get!(gMusicManager));
                0
            }
            O::MusicSetIntensity => {
                let m = g::get!(gMusicManager);
                super::music_io::request_intensity(m, a[0] as u32);
                let mem = m as *const super::music_io::EeGamecppMusicMembers;
                ee_base::ts::ee_ts_event_set((*mem).mEvents[4]);
                0
            }
            O::WindowClientOrigin => {
                let origin = *ee_render::ge::smallobj::ee_ge_win_origin(game_window_rust());
                *(core::ptr::with_exposed_provenance_mut::<ee_base::math::types::Ge2DPoint>(a[0] as usize)) = origin;
                0
            }
            O::ViewportSetViewRectangle => {
                ee_render::geval::viewport_ffi::ee_ge_viewport_set_view_rectangle(
                    &mut *(gobj::gViewport.as_mut_ptr().cast::<ee_render::geval::viewport::GeViewport>()),
                    &*core::ptr::with_exposed_provenance::<ee_base::math::types::GeRectangle>(a[0] as usize),
                );
                0
            }
            O::IsMouseResume => {
                ee_base::input::system::ee_input_mouse_resume_window(ee_base::input::system::system_mouse());
                0
            }
            O::IsMouseSuspend => {
                ee_base::input::system::ee_input_mouse_suspend_window(ee_base::input::system::system_mouse());
                0
            }
            O::IsKeyboardResume => {
                ee_base::input::system::ee_input_keyboard_resume_now(ee_base::input::system::system_keyboard());
                0
            }
            O::IsKeyboardSuspend => {
                ee_base::input::ffi::ee_input_keyboard_suspend(ee_base::input::system::system_keyboard());
                0
            }
            O::DsEffectReference => {
                ee_render::gfx::effect_obj::ee_gfx_effect_reference(
                    ptr::<ee_render::gfx::effect_obj::EeGfxEffectHead>(p as usize),
                );
                0
            }
            O::DsEffectRelease => {
                ee_render::gfx::effect_obj::ee_gfx_effect_release(ptr::<ee_render::gfx::effect_obj::EeGfxEffectHead>(
                    p as usize,
                ));
                0
            }
            O::DsEffectHandle => {
                let head = cptr::<ee_render::gfx::effect_obj::EeGfxEffectHead>(p as usize);
                (*(*head).record).handle as i64
            }
            O::DsTileCount => {
                let head = core::ptr::with_exposed_provenance::<ee_render::gfx::effect_obj::EeGfxEffectHead>(p);
                ee_render::gfx::ffi_effect::ee_gfx_storm_tile_count(&*(*head).record) as i64
            }
            O::DsRectLoad => {
                let file = core::ptr::with_exposed_provenance_mut::<c_void>(a[0] as usize);
                ee_base::math::u2d::ee_u2d_rect_io(
                    file,
                    cppfile::file_is_open(file),
                    core::ptr::with_exposed_provenance_mut(p),
                    false,
                    false,
                ) as i64
            }
            O::DsRectSave => {
                let file = core::ptr::with_exposed_provenance_mut::<c_void>(a[0] as usize);
                ee_base::math::u2d::ee_u2d_rect_io(
                    file,
                    cppfile::file_is_open(file),
                    core::ptr::with_exposed_provenance_mut(p),
                    false,
                    true,
                ) as i64
            }
            O::DsPointLoad => ee_base::math::u2d::ee_u2d_point_io(
                core::ptr::with_exposed_provenance_mut::<c_void>(a[0] as usize),
                core::ptr::with_exposed_provenance_mut(p),
                false,
                false,
            ) as i64,
            O::DsPointSave => ee_base::math::u2d::ee_u2d_point_io(
                core::ptr::with_exposed_provenance_mut::<c_void>(a[0] as usize),
                core::ptr::with_exposed_provenance_mut(p),
                false,
                true,
            ) as i64,
            O::DuDebugOut => {
                debug_out_bytes(cbytes(a[0]));
                0
            }
            O::DuClientConnected => {
                i64::from(ee_net::net::ffi_client::ee_net_cl_connection(super::net::global().client) != 0)
            }
            // ---- startup database loads & managers (sim round 5, were Empire Earth.cpp EEStartupOp)
            O::DbLoadStartingResources => db_load_list(p, ee_data::tables::EeDataList::StartingResources),
            O::DbLoadUnitBehavior => db_load_list(p, ee_data::tables::EeDataList::UnitBehaviors),
            O::DbLoadColorTable => db_load_list(p, ee_data::tables::EeDataList::Colors),
            O::DbLoadTerrainType => db_load_list(p, ee_data::tables::EeDataList::TerrainTypes),
            O::DbLoadUpgrade => db_load_list(p, ee_data::tables::EeDataList::Upgrades),
            O::DbLoadGameVariant => db_load_list(p, ee_data::tables::EeDataList::GameVariants),
            O::DbLoadWorld => {
                ee_data::tables::ee_data_world_clear();
                let res = db_media::read_records(
                    p,
                    ee_data::tables::ee_data_world_record_size(),
                    &mut |count| {
                        ee_data::tables::ee_data_world_begin(count as usize);
                        true
                    },
                    &mut |_| {},
                    &mut |i, rec| ee_data::tables::ee_data_world_load(i as usize, rec),
                    true,
                );
                let speed = ee_data::tables::ee_data_world_entry(
                    ee_data::world_constants::EEWorldConstant::kWorldGameSpeedDefault as u32,
                )
                .mFloatValue;
                (*rec::state_fields(gobj::gGameState.as_mut_ptr() as P)).mGameSpeed = speed;
                res
            }
            O::DbLoadFamily => {
                let percents = core::cell::RefCell::new(Vec::<i32>::new());
                let mut total_count: u32 = 0;
                let mut counted = false;
                const COLS: usize = ee_sim::combat::DAMAGE_COLUMNS;
                ee_sim::combat::damage_table::ee_combat_damage_table_clear();
                let res = db_media::read_records(
                    p,
                    ee_data::tables::ee_data_damage_table_record_size(),
                    &mut |count| {
                        total_count = count as u32;
                        counted = true;
                        percents.borrow_mut().resize(count as usize * COLS, 0);
                        true
                    },
                    &mut |_| {},
                    &mut |i, rec| {
                        let mut v = percents.borrow_mut();
                        ee_data::tables::ee_data_damage_table_from_record(rec, &mut v[i as usize * COLS..]);
                    },
                    false,
                );
                if counted {
                    let v = percents.into_inner();
                    let dmg_scale = ee_data::tables::ee_data_world_entry(
                        ee_data::world_constants::EEWorldConstant::kWorldDifficultyDamageScale as u32,
                    );
                    let (rows, _) = v.as_chunks::<COLS>();
                    let rows = &rows[..rows.len().min(total_count as usize)];
                    ee_sim::combat::damage_table::load_damage_table(
                        rows,
                        0.01f32,
                        dmg_scale.mFloatValue,
                        dmg_scale.mFloatValue2,
                    );
                }
                res
            }
            O::DbLoadAIUnitTargeting => db_media::read_records(
                p,
                ee_data::tables::ee_data_ai_targeting_record_size(),
                &mut |count| ee_data::tables::ee_data_ai_targeting_begin(count as usize),
                &mut |_| {},
                &mut |i, rec| ee_data::tables::ee_data_ai_targeting_load(i as usize, rec),
                false,
            ),
            O::DbLoadWeaponToHit => db_media::read_records(
                p,
                ee_data::tables::ee_data_to_hit_record_size(),
                &mut |count| count == 6,
                &mut |_| {},
                &mut |i, rec| ee_data::tables::ee_data_to_hit_load(i as usize, rec),
                false,
            ),
            O::DbLoadCalamity => {
                let mgr = super::calamity_objects::calamity_manager_get_or_init() as *mut c_void;
                super::calamity_objects::ee_gamecpp_calamity_load_classes(
                    mgr,
                    core::ptr::with_exposed_provenance_mut(p),
                ) as i64
            }
            O::DbLoadUnitSet => {
                ee_sim::app::unit_sets::ee_unit_sets_clear();
                let res = db_media::read_records(
                    p,
                    ee_sim::app::unit_sets::ee_unit_sets_record_size(),
                    &mut |_| true,
                    &mut |_| {},
                    &mut |_, rec| ee_sim::app::unit_sets::load_record(rec),
                    false,
                );
                ee_sim::app::unit_sets::ee_unit_sets_link();
                res
            }
            O::DbLoadAreaEffect => sys::ee_screens_aes_load_templates(
                gobj::gAEManager.as_mut_ptr().cast(),
                core::ptr::with_exposed_provenance_mut(p),
            ) as i64,
            O::DbLoadCPBehavior => db_media::read_records(
                p,
                ee_data::tables::ee_data_cp_behavior_record_size(),
                &mut |_| true,
                &mut |_| {},
                &mut |_, rec| ee_data::tables::ee_data_cp_behavior_load(rec),
                false,
            ),
            O::CalamityManagerDestroy => {
                super::calamity_objects::calamity_manager_destroy();
                0
            }
            O::SeInitialize => ee_audio::sound::mixerobj::ee_sound_initialize(0, g::get!(gGameWindow) as usize) as i64,
            O::SoundsPoolInit => 0,
            O::NewMusicManager => {
                let mut m = Box::new(core::mem::zeroed::<super::music_io::EeGamecppMusicMembers>());
                m.mConductor =
                    ee_audio::sound::mixerobj::ee_sound_mixer_conductor(g::get!(gConductor) as usize) as *mut c_void;
                let ptr = Box::into_raw(m) as *mut c_void;
                super::music_io::ee_gamecpp_music_init(ptr, 0);
                g::set!(gMusicManager, ptr);
                0
            }
            O::MusicManagerDelete => {
                let ptr = g::swap!(gMusicManager, core::ptr::null_mut());
                if !ptr.is_null() {
                    super::music_io::ee_gamecpp_music_destroy(ptr);
                    drop(Box::from_raw(ptr as *mut super::music_io::EeGamecppMusicMembers));
                }
                0
            }
            O::NewDataPreLoading => {
                let ptr =
                    Box::into_raw(Box::new(core::mem::zeroed::<crate::preload::EePreloadFields>())) as *mut c_void;
                crate::preload::ee_preload_construct(ptr, 0);
                g::set!(gDataPreLoading, ptr);
                0
            }
            O::PreloadDelete => {
                let ptr = g::swap!(gDataPreLoading, core::ptr::null_mut());
                if !ptr.is_null() {
                    crate::preload::ee_preload_destruct(ptr);
                    drop(Box::from_raw(ptr as *mut crate::preload::EePreloadFields));
                }
                0
            }
            O::NewArtificialIntelligence => {
                g::set!(gArtificialIntelligence, Box::into_raw(Box::new(0u8)).cast());
                0
            }
            O::DeleteArtificialIntelligence => {
                let ptr = g::swap!(gArtificialIntelligence, core::ptr::null_mut());
                if !ptr.is_null() {
                    drop(Box::from_raw(ptr as *mut u8));
                }
                0
            }
            O::NewCheatCodes => {
                let ptr = Box::into_raw(Box::new(super::cheats::ee_gamecpp_cheats_new())).cast();
                g::set!(gCheatCodes, ptr);
                0
            }
            O::DeleteCheatCodes => {
                let ptr = g::swap!(gCheatCodes, core::ptr::null_mut());
                if !ptr.is_null() {
                    let inner = *(ptr as *mut *mut ee_sim::app::cheats::EeAppCheats);
                    if !inner.is_null() {
                        drop(Box::from_raw(inner));
                    }
                    drop(Box::from_raw(ptr as *mut *mut ee_sim::app::cheats::EeAppCheats));
                }
                0
            }
            O::NewUserInterface => {
                let ptr = Box::into_raw(Box::new(core::mem::zeroed::<
                    crate::screens::ui_objects::EeScreensUserInterfaceFields,
                >()))
                .cast();
                sys::ee_screens_ui_construct(ptr);
                g::set!(gUserInterface, ptr.cast());
                0
            }
            O::UserInterfaceDelete => {
                let ptr = g::swap!(gUserInterface, core::ptr::null_mut());
                if !ptr.is_null() {
                    sys::ee_screens_ui_destroy(ptr.cast());
                    drop(Box::from_raw(ptr as *mut crate::screens::ui_objects::EeScreensUserInterfaceFields));
                }
                0
            }
            // ---- storm / path / continent ops (sim round 5, were Empire Earth.cpp EECore10OpD2)
            O::DsLargestLand => largest_continent(1),
            O::DsLargestAny => largest_continent(0),
            O::DsLargestWater => largest_continent(2),
            O::DsRandomCliff => {
                let cm = gobj::gContinentManager.as_mut_ptr() as *mut ee_sim::astar::cm::EeAStarCmRecord;
                let phys = g::get!(gPhysics) as *mut crate::physics::EePhysicsObject;
                let rnd = core::ptr::addr_of_mut!((*phys).random) as usize as u64;
                (*cm).random_continent(3, rnd) as i64
            }
            O::DsRandomHill => {
                let cm = gobj::gContinentManager.as_mut_ptr() as *mut ee_sim::astar::cm::EeAStarCmRecord;
                let phys = g::get!(gPhysics) as *mut crate::physics::EePhysicsObject;
                let rnd = core::ptr::addr_of_mut!((*phys).random) as usize as u64;
                (*cm).random_area(7, rnd, 0) as i64
            }
            O::DsPointsNew => Box::into_raw(Box::new(Vec::<[i32; 2]>::new())) as usize as i64,
            O::DsPointsDelete => {
                if p != 0 {
                    drop(Box::from_raw(ptr::<Vec<[i32; 2]>>(p as usize)));
                }
                0
            }
            O::DsFindPath => {
                let map = rec::g_rts().mMap as usize as u64;
                let from = *cptr::<ee_sim::astar::hull::EeHullPoint>(p as usize);
                let to = *core::ptr::with_exposed_provenance::<ee_sim::astar::hull::EeHullPoint>(a[4] as usize);
                let b = *core::ptr::with_exposed_provenance::<ee_sim::astar::area_geom::EeHullRect>(a[0] as usize);
                let window = ee_sim::astar::pm_entry::EePathWindow {
                    top: b.top,
                    left: b.left,
                    bottom: b.bottom,
                    right: b.right,
                };
                let visited_ptr = core::ptr::with_exposed_provenance_mut::<Vec<[i32; 2]>>(a[3] as usize);
                let (tiles, seen) = ee_sim::astar::pm_entry::find_path_visited(
                    0,
                    map,
                    (from.x, from.y),
                    (to.x, to.y),
                    window,
                    4,
                    0x6e,
                    a[2] as u64,
                    !visited_ptr.is_null(),
                );
                let path_vec = &mut *core::ptr::with_exposed_provenance_mut::<Vec<[i32; 2]>>(a[1] as usize);
                path_vec.clear();
                for t in &tiles {
                    path_vec.push([t.x, t.y]);
                }
                if !visited_ptr.is_null() {
                    let visited_vec = &mut *visited_ptr;
                    for t in &seen {
                        visited_vec.push([t.x, t.y]);
                    }
                }
                0
            }
            O::DsCreateWeather => {
                let tiles = &*(cptr::<Vec<[i32; 2]>>(p as usize));
                let eff_mgr =
                    *(rec::g_fields().mEffectManager as *const *mut ee_render::gfx::ffi_manager::EeGfxEffectManager);
                let ptr = if tiles.is_empty() { core::ptr::null() } else { tiles.as_ptr() as *const i32 };
                super::fx_world::ee_gamecpp_fw_weather(
                    eff_mgr,
                    ptr,
                    tiles.len(),
                    core::ptr::with_exposed_provenance_mut::<c_void>(a[0] as usize),
                    core::ptr::with_exposed_provenance_mut::<u32>(a[1] as usize),
                );
                0
            }
            O::DsCancelRequest => {
                ee_sim::astar::pm::call(ee_sim::astar::pm::PathCall::CancelAutoPathRequest { request: p as u64 });
                0
            }
            O::DsRequestPath => {
                let from = *(p as *const [i32; 2]);
                let to = *(a[2] as usize as *const [i32; 2]);
                ee_sim::astar::pm::call(ee_sim::astar::pm::PathCall::RequestPath {
                    player: 0,
                    from: (from[0] as i32, from[1] as i32),
                    to: (to[0] as i32, to[1] as i32),
                    flags: a[1] as u64,
                    kind: 1,
                    revs: 500,
                    modifier: a[0] as u64,
                    unlimited: false,
                })
                .request() as i64
            }
            // ---- utilities / checksum ops (sim round 5, were Empire Earth.cpp EECore10OpD)
            O::DuNewChecksum => {
                let c = *(p as *const *mut ee_base::error::checksum::EeErrorChecksum);
                let verbose = (*c).verbose;
                let fresh = Box::into_raw(Box::new(ee_base::error::checksum::EeErrorChecksum::new(verbose)));
                Box::into_raw(Box::new(fresh)) as usize as i64
            }
            O::DuWorldChecksum => {
                crate::rts::world::ffi::ee_rts_world_checksum(
                    gobj::gWorld.as_mut_ptr().cast(),
                    core::ptr::with_exposed_provenance_mut(p),
                );
                let seed = rec::user_interface().mRandomSeed;
                let c = *(p as *const *mut ee_base::error::checksum::EeErrorChecksum);
                (*c).add(b"EEWorld", seed);
                0
            }
            O::DuChecksumTotal => {
                let c = *(p as *const *mut ee_base::error::checksum::EeErrorChecksum);
                (*c).total() as i64
            }
            O::DuChecksumCompare => {
                let c1 = *(p as *const *mut ee_base::error::checksum::EeErrorChecksum);
                let c2 = *(a[0] as usize as *const *mut ee_base::error::checksum::EeErrorChecksum);
                let (same, errors) = (*c1).compare(&*c2);
                let out = &mut *(a[1] as usize as *mut Vec<std::ffi::CString>);
                for mut text in errors {
                    text.retain(|&b| b != 0);
                    out.push(std::ffi::CString::new(text).unwrap_or_default());
                }
                i64::from(same)
            }
            O::DuChecksumVerbose => {
                let c = *(p as *const *mut ee_base::error::checksum::EeErrorChecksum);
                i64::from((*c).verbose)
            }
            O::DuChecksumDelete => {
                if p != 0 {
                    let b = Box::from_raw(p as *mut *mut ee_base::error::checksum::EeErrorChecksum);
                    if !(*b).is_null() {
                        drop(Box::from_raw(*b));
                    }
                }
                0
            }
            O::DuErrorsNew => Box::into_raw(Box::new(Vec::<std::ffi::CString>::new())) as usize as i64,
            O::DuErrorsDelete => {
                if p != 0 {
                    drop(Box::from_raw(ptr::<Vec<std::ffi::CString>>(p as usize)));
                }
                0
            }
            O::DuErrorCount => (*(cptr::<Vec<std::ffi::CString>>(p as usize))).len() as i64,
            O::DuErrorAt => (&*(cptr::<Vec<std::ffi::CString>>(p as usize)))[a[0] as usize].as_ptr() as usize as i64,
            O::DuSetErrorString => {
                let ws = EeUWideStringObj::from_bytes(
                    CStr::from_ptr(core::ptr::with_exposed_provenance::<c_char>(a[0] as usize)).to_bytes(),
                );
                crate::screens::hud_more_ffi::ee_screens_mff_set_error(
                    crate::screens::ui_objects::main_game_form() as usize,
                    0x1c,
                    core::ptr::addr_of!(ws) as usize,
                );
                0
            }
            O::DuNotifyDisconnect => {
                let val: u32 = 1;
                let msg = crate::lle::nemsg::make_fixed(36, &val, 1) as *mut c_void;
                super::net::global().local_input(msg, 0xff);
                0
            }
            // ---- world / state / options / campaign progress ops (sim round 5, were Empire Earth.cpp ee_gamecpp / EEGameStateOp)
            O::WDeleteInfluence => {
                let tbl = rec::world(p).mInfluenceTable as *mut InfluenceTableObj;
                if !tbl.is_null() {
                    let b = Box::from_raw(tbl);
                    ee_sim::cp::ffi::ee_cp_influence_free(b.table);
                }
                0
            }
            O::WCreateInfluenceTable => {
                let old = rec::world(p).mInfluenceTable as *mut InfluenceTableObj;
                if !old.is_null() {
                    let b = Box::from_raw(old);
                    ee_sim::cp::ffi::ee_cp_influence_free(b.table);
                }
                let map_size = crate::rts::map::map_ref(a[0] as usize).rts.mSize;
                let num_players = rec::world_rts(p).mNumPlayers;
                let new_tbl = Box::into_raw(Box::new(InfluenceTableObj {
                    table: ee_sim::cp::ffi::ee_cp_influence_new(map_size as u32, 9, num_players as u32),
                    region_size: 9,
                    num_players,
                }));
                rec::world(p).mInfluenceTable = new_tbl.cast();
                0
            }
            O::StNewEffectManager => {
                Box::into_raw(Box::new(ee_render::gfx::ffi_manager::ee_gfx_manager_new())) as usize as i64
            }
            O::StDeleteEffects => {
                if p != 0 {
                    let b = Box::from_raw(p as *mut *mut ee_render::gfx::ffi_manager::EeGfxEffectManager);
                    ee_render::gfx::ffi_manager::ee_gfx_manager_free(*b);
                }
                0
            }
            O::WSetEffectManager => {
                let old = rec::world(p).mEffectManager as *mut *mut ee_render::gfx::ffi_manager::EeGfxEffectManager;
                if !old.is_null() {
                    let b = Box::from_raw(old);
                    ee_render::gfx::ffi_manager::ee_gfx_manager_free(*b);
                }
                rec::world(p).mEffectManager = core::ptr::with_exposed_provenance_mut(a[0] as usize);
                0
            }
            O::CampaignProgressNew => {
                Box::into_raw(Box::new(crate::campaign::ee_campaign_progress_new())) as usize as i64
            }
            O::CampaignProgressDelete => {
                if p != 0 {
                    let b = Box::from_raw(p as *mut *mut crate::campaign::EeCampaignProgress);
                    crate::campaign::ee_campaign_progress_free(*b);
                }
                0
            }
            O::CampaignRestoreCivilization => {
                let prog = *(p as *const *mut crate::campaign::EeCampaignProgress);
                let opts = rec::state_options_ptr(a[0] as P);
                let camp = wstr::obj(opts.wrapping_add(gobj::OPT_CAMPAIGN_NAME)).string();
                let scen = wstr::obj(opts.wrapping_add(gobj::OPT_SCENARIO_NAME)).string();
                let csum = rec::state_options(a[0] as P).mCampaignChecksum;
                crate::campaign::ee_campaign_progress_restore(prog, c"default".as_ptr(), camp, scen, csum);
                0
            }
            O::WCopyGameOptions => {
                super::options::ee_gamecpp_options_assign(
                    rec::world_options_ptr(p) as *mut c_void,
                    rec::state_options_ptr(core::ptr::addr_of!(gobj::gGameState) as P) as *const c_void,
                );
                0
            }
            O::OptPlayerAssign => {
                opt_player_assign(p, a[0] as P);
                0
            }
            O::WOptionsPlayerGet => {
                let src = gobj::opt_slot(rec::world_options_ptr(p), a[0] as u32);
                opt_player_assign(a[1] as P, src);
                0
            }
            O::WOptionsPlayerSet => {
                let dst = gobj::opt_slot(rec::world_options_ptr(p), a[0] as u32);
                opt_player_assign(dst, a[1] as P);
                0
            }
            O::OptionsPlayerNew => {
                let mut slot =
                    Box::new(OptPlayerObj { fields: core::mem::zeroed(), name: EeUWideStringObj::from_bytes(b"") });
                slot.fields = crate::app::game_options::player_default();
                Box::into_raw(slot) as usize as i64
            }
            O::OptionsPlayerDelete => {
                if p != 0 {
                    drop(Box::from_raw(ptr::<OptPlayerObj>(p as usize)));
                }
                0
            }
            // ---- entry / net / sight / tech / picker / minimap / tile ops (sim round 5)
            O::EntrySpecVecNew => Box::into_raw(Box::new(Vec::<*mut EeFsSpec>::new())) as usize as i64,
            O::EntrySpecVecDelete => {
                if p != 0 {
                    let v = Box::from_raw(ptr::<Vec<*mut EeFsSpec>>(p as usize));
                    for s in *v {
                        ee_base::fs::path_obj::delete_found_file(s.cast());
                    }
                }
                0
            }
            O::EntrySpecVecPush => {
                let s = ee_base::fs::path_obj::spec_object_new();
                (*s).init_copy(&*core::ptr::with_exposed_provenance::<EeFsSpec>(a[0] as usize));
                (&mut *(ptr::<Vec<*mut EeFsSpec>>(p as usize))).push(s);
                0
            }
            O::EntrySpecVecSort => {
                (&mut *(ptr::<Vec<*mut EeFsSpec>>(p as usize)))
                    .sort_by(|x, y| (**x).file.bytes().cmp((**y).file.bytes()));
                0
            }
            O::EntrySpecVecSize => (&*(cptr::<Vec<*mut EeFsSpec>>(p as usize))).len() as i64,
            O::EntrySpecVecGet => {
                let src = (&*(cptr::<Vec<*mut EeFsSpec>>(p as usize)))[a[0] as usize];
                (*core::ptr::with_exposed_provenance_mut::<EeFsSpec>(a[1] as usize)).assign(&*src);
                0
            }
            O::EntryArchiveTimestamp => {
                let path = &*path_of(g::get!(gDataPath) as usize);
                let found = match path.archive(a[0] as u32 as usize).and_then(|arch| arch.get_tag(b"Timestamp")) {
                    Some(value) => {
                        wstr::assign(p, value);
                        true
                    }
                    None => false,
                };
                i64::from(found)
            }
            O::RunNewResource => {
                let lang = ee_base::util::strings::ee_util_resource_strings_language();
                let lang = if lang != 0 { lang } else { ee_base::util::system::ee_util_os_language() };
                let ptr = Box::into_raw(Box::new(ResourceFileObj {
                    module: core::ptr::with_exposed_provenance_mut::<c_void>(a[0] as usize),
                    language: lang,
                    owns_module: false,
                }))
                .cast();
                g::set!(gResource, ptr);
                i64::from(!ptr.is_null())
            }
            O::DeleteResource => {
                let ptr = g::get!(gResource);
                if !ptr.is_null() {
                    drop(Box::from_raw(ptr as *mut ResourceFileObj));
                }
                0
            }
            O::EntryClientSetTries => {
                ee_net::net::ffi_client::ee_net_cl_set_max_num_connection_trys(
                    super::net::global().client,
                    a[0] as u32,
                );
                0
            }
            O::EntryClientStartThreads => {
                ee_net::net::ffi_client::ee_net_cl_start_threads(super::net::global().client);
                0
            }
            O::EntryServerStartThreads => {
                ee_net::net::ffi_server::ee_net_sv_start_threads(super::net::global().server);
                0
            }
            O::EntryServerStopPing => {
                super::net::global().sv_set(ee_net::net::ffi_server::EeNetSvSet::Ping, 0);
                0
            }
            O::SightRevealScopeNew => {
                crate::sight_capture::ee_app_sight_open_whole(18, core::ptr::null());
                1
            }
            O::SightScopeDelete => {
                if p != 0 {
                    crate::sight_capture::ee_app_sight_close();
                }
                0
            }
            O::PlNewPatrolGoal => ee_sim::units::goal_calls::ee_units_goal_new_io(
                9,
                true,
                ee_sim::units::rust_goal::EE_UNITS_GOAL_NEW_PATROL,
                a[0] as u64,
                p as u64,
                None,
            ) as usize as i64,
            O::TechApplySaved => {
                ee_sim::tech::nodes::ee_tech_walk_tree(
                    ptr::<_>(p as usize),
                    crate::tech_tree::host::ee_gamecpp_tech_host,
                    ee_sim::tech::nodes::EeTechTreeOp::ApplySavedState,
                    ptr::<_>(p as usize),
                    i32::from(rec::g_fields().mLoadingSavedGame),
                    1,
                    core::ptr::null_mut(),
                );
                0
            }
            O::PickerLock => {
                super::h(O::PkLock, super::picker::unit_picker(), &[]);
                0
            }
            O::PickerUnlock => {
                super::h(O::PkUnlock, super::picker::unit_picker(), &[]);
                0
            }
            O::MiniMapDelete => {
                let ptr = g::get!(gMiniMap) as *mut EeRtsMiniMapFields;
                if !ptr.is_null() {
                    super::minimap::free_rust((*ptr).mRust);
                    sys::ee_rts_minimap_destruct(ptr.cast());
                    drop(Box::from_raw(ptr));
                }
                0
            }
            O::TlLoadImage => sys::ee_units_dm_body(
                ee_sim::units::dm_body::EE_UNITS_DM_DO_LOAD,
                core::ptr::with_exposed_provenance_mut::<c_void>(a[2] as usize),
                a[0],
                a[1],
                0,
            ),
            // ---- Sim Round 6: remaining EeGameCpp ops from Empire Earth.cpp
            O::StChecksumReset => {
                let c = *((p + gobj::STATE_CHECKSUM) as *const *mut ee_base::error::checksum::EeErrorChecksum);
                (*c).clear();
                (*c).verbose = false;
                0
            }
            O::WSetMap => {
                let rts = ptr::<ee_sim::records::EeRtsWorldFields>(p as usize);
                let old = (*rts).mMap as P;
                if old != 0 {
                    super::h(O::StDeleteMap, old, &[]);
                }
                (*rts).mMap = (core::ptr::with_exposed_provenance_mut::<c_void>(a[0] as usize)).cast();
                0
            }
            O::PlUpgradeLoadMedia => {
                let upg =
                    ee_sim::units::player_upgrades::at(p as u64, a[0] as usize) as *mut ee_sim::world::UnitClassUpgrade;
                if !upg.is_null() {
                    super::unit_class_host::upgrade_media(
                        upg,
                        ee_sim::units::upgrade_media::EE_UNITS_UPGRADE_MEDIA_LOAD,
                        a[1] as i32,
                        core::ptr::with_exposed_provenance_mut(p),
                        core::ptr::null_mut(),
                    );
                }
                0
            }
            O::PlUpgradeUnloadMedia => {
                let upg =
                    ee_sim::units::player_upgrades::at(p as u64, a[0] as usize) as *mut ee_sim::world::UnitClassUpgrade;
                if !upg.is_null() {
                    super::unit_class_host::upgrade_media(
                        upg,
                        ee_sim::units::upgrade_media::EE_UNITS_UPGRADE_MEDIA_UNLOAD,
                        0,
                        core::ptr::with_exposed_provenance_mut(p),
                        core::ptr::null_mut(),
                    );
                }
                0
            }
            O::PlDumpCount => {
                let upg = cptr::<ee_sim::world::UnitClassUpgrade>(p as usize);
                let count = (*upg).fields.mMediaCount;
                if count > 0 {
                    let cls = rec::class_handle((*upg).links.mUnitClass) as *const ee_sim::world::UnitClass;
                    let name = (*cls).name_str().as_bytes();
                    let file = (*(core::ptr::with_exposed_provenance::<EeFsSpec>(a[0] as usize))).stream as P;
                    let mut out = Vec::with_capacity(name.len() + 40);
                    out.push(b'\t');
                    out.extend_from_slice(name);
                    out.extend_from_slice(format!(" has a media count of {count}\n").as_bytes());
                    fwrite_bytes(file, &out);
                }
                0
            }
            O::WsPlayer => {
                let pl = rec::g_player(a[0] as usize);
                let pl_name_obj =
                    (pl + core::mem::offset_of!(ee_sim::world::heads::PlayerHead, names)) as *const EeUWideStringObj;
                let cmp_name_obj = core::ptr::with_exposed_provenance::<EeUWideStringObj>(a[1] as usize);
                let pl_text = (*pl_name_obj).string();
                let cmp_text = (*cmp_name_obj).string();
                let same_name = if pl_text.is_null() || cmp_text.is_null() {
                    pl_text.is_null() && cmp_text.is_null()
                } else {
                    (*pl_name_obj).bytes() == (*cmp_name_obj).bytes()
                };
                let stats_ptr = *((pl + core::mem::offset_of!(ee_sim::world::heads::PlayerHead, statistics))
                    as *const *mut ee_sim::units::player_stats::EeUnitsPlayerStats);
                let out = core::ptr::with_exposed_provenance_mut::<ee_sim::app::statistics_ffi::EeAppStatsPlayer>(
                    a[2] as usize,
                );
                *out = ee_sim::app::statistics_ffi::EeAppStatsPlayer {
                    id: (*rec::pl_rts(pl)).mPlayerID,
                    human: ee_sim::units::player_kind::kind_of(pl as u64)
                        == ee_sim::units::player_kind::EeUnitsPlayerKindTag::Human,
                    default_name: same_name,
                    observer: (*rec::pl_rts(pl)).mObserverMode,
                    disconnected: (*rec::pl_saved(pl)).mDisconnected,
                    result: (*rec::pl_saved(pl)).mGameResult,
                    stats: stats_ptr,
                };
                0
            }
            O::PrefSetRasterizerName => {
                let rast = g::get!(gRasterizer) as *const *mut ee_render::ge::rastobj::EeGeRasterizer;
                let rname = ee_render::ge::rastobj::ee_ge_rast_get(*rast, ee_render::ge::rastobj::EeGeRastVal::Name)
                    as *const EeUStringObj;
                let dst = (addr_of!(gobj::gGamePreferences) as usize + gobj::SET_RASTERIZER_NAME) as *mut EeUStringObj;
                (*dst).assign_bytes((*rname).bytes());
                0
            }
            O::RasterizerIsPreferred => {
                let rast = g::get!(gRasterizer) as *const *mut ee_render::ge::rastobj::EeGeRasterizer;
                let rname = ee_render::ge::rastobj::ee_ge_rast_get(*rast, ee_render::ge::rastobj::EeGeRastVal::Name)
                    as *const EeUStringObj;
                let pref =
                    (addr_of!(gobj::gGamePreferences) as usize + gobj::SET_RASTERIZER_NAME) as *const EeUStringObj;
                let a_ptr = (*rname).string();
                let b_ptr = (*pref).string();
                let eq = if a_ptr.is_null() || b_ptr.is_null() {
                    a_ptr.is_null() && b_ptr.is_null()
                } else {
                    (*rname).bytes() == (*pref).bytes()
                };
                i64::from(eq)
            }
            O::RastActivateScreen => {
                let rast = g::get!(gRasterizer) as *const [*mut c_void; 2];
                let dx7 = (*rast)[1] as *mut ee_render::dx7::rastobj::EeDx7Rasterizer;
                let win = g::get!(gGameWindow);
                let win_rust = game_window_rust();
                let (sid, mode) = gobj::with_pref(|p| (p.mScreenID as u32, p.mScreenMode as u32));
                ee_render::dx7::rastobj::ee_dx7r_activate_screen(
                    dx7,
                    sid,
                    g::get!(gTextureManager),
                    win,
                    ee_ge_win_size(win_rust, false) as u32,
                    ee_ge_win_size(win_rust, true) as u32,
                    mode,
                    a[0] != 0,
                    a[1] as u32,
                ) as i64
            }
            O::ScreenCapture => {
                let (sid, full) = gobj::with_pref(|p| (p.mScreenID as u32, p.mFullScreen));
                ee_render::dx7::scrobj::ee_dx7sc_capture(screen_dx7_at(sid), g::get!(gGameWindow), full) as i64
            }
            O::ScreenReleaseWindow => {
                let sid = gobj::with_pref(|p| p.mScreenID as u32);
                ee_render::dx7::scrobj::ee_dx7sc_release(screen_dx7_at(sid), g::get!(gGameWindow));
                0
            }
            O::RegisterShutdownPersistents => {
                ee_base::util::system::ee_util_register_shutdown(shutdown_persistents) as i64
            }
            // ---- Sim Round 7: remaining EeGameCpp ops from Empire Earth.cpp
            O::StNewEnvironmentManager => {
                let obj = Box::into_raw(Box::new(core::mem::zeroed::<ee_sim::records::EeEnvironmentFields>()));
                super::weather::ee_gamecpp_env_init(obj.cast());
                obj as usize as i64
            }
            O::StDeleteEnvironment => {
                if p != 0 {
                    super::weather::ee_gamecpp_env_delete_storms(core::ptr::with_exposed_provenance_mut(p));
                    drop(Box::from_raw(ptr::<ee_sim::records::EeEnvironmentFields>(p as usize)));
                }
                0
            }
            O::WDeleteEnvironment => {
                let env = rec::world(p).mEnvironmentManager;
                if !env.is_null() {
                    super::weather::ee_gamecpp_env_delete_storms(env.cast());
                    drop(Box::from_raw(env as *mut ee_sim::records::EeEnvironmentFields));
                }
                0
            }
            O::StNewScenarioManager => scenario_manager_new() as usize as i64,
            O::StDeleteScenario => {
                scenario_manager_delete(ptr::<ScenarioManagerObj>(p as usize));
                0
            }
            O::WDeleteScenario => {
                scenario_manager_delete(rec::world(p).mScenarioManager as *mut ScenarioManagerObj);
                0
            }
            O::GhostDelete => {
                #[cfg(not(test))]
                if p != 0 {
                    let obj = ptr::<super::unit_ai_host::EeGhostUnitObj>(p as usize);
                    ee_sim::units::ghost_more::ee_units_ghost_more(
                        ee_sim::units::ghost_more::EE_UNITS_GHOST_M_DO_DESTROY,
                        obj.cast(),
                        core::ptr::null_mut(),
                        0,
                        0,
                    );
                    drop(Box::from_raw(obj));
                }
                0
            }
            O::WCreateMiniMap => {
                let old = g::get!(gMiniMap) as *mut EeRtsMiniMapFields;
                if !old.is_null() {
                    super::minimap::free_rust((*old).mRust);
                    sys::ee_rts_minimap_destruct(old.cast());
                    drop(Box::from_raw(old));
                }
                let mm = Box::into_raw(Box::new(core::mem::zeroed::<EeRtsMiniMapFields>()));
                let rast = ee_render::ge::rastobj::ee_ge_rast_active() as usize;
                let screen_idx = *(gobj::gScreenIndex.0 as *const u32);
                let screen = ge::rs(rast, screen_idx).screen;
                let state = core::ptr::with_exposed_provenance::<ee_sim::records::EeGameStateFields>(a[0] as usize);
                let player = super::state::ee_gamecpp_state_player((*state).mLocalPlayer);
                sys::ee_rts_minimap_construct(mm.cast(), player, screen);
                super::minimap::ee_gamecpp_minimap_construct(mm.cast(), core::ptr::null_mut());
                g::set!(gMiniMap, mm.cast());
                let map = (*(cptr::<ee_sim::records::EeRtsWorldFields>(p as usize))).mMap;
                super::minimap::ee_gamecpp_minimap_set_map(mm.cast(), map.cast());
                #[cfg(not(test))]
                crate::screens::mini_map_calls::ffi::ee_screens_mm_update(mm as usize);
                0
            }
            O::GeInitialize => ee_render::ge::startup::ee_ge_initialize(g::get!(gInstance)) as i64,
            O::NewTextureManager => {
                let slot = Box::into_raw(Box::new(core::ptr::null_mut::<ee_render::ge::texobj::EeGeTextureManager>()));
                *slot = ee_render::ge::game_hosts::ee_ge_game_texman_new(slot.cast(), g::get!(gDataPath));
                g::set!(gTextureManager, slot.cast());
                0
            }
            O::DeleteTextureManager => {
                let old = g::swap!(gTextureManager, core::ptr::null_mut());
                if !old.is_null() {
                    let slot = old as *mut *mut ee_render::ge::texobj::EeGeTextureManager;
                    ee_render::ge::texobj::ee_ge_texman_free(*slot);
                    drop(Box::from_raw(slot));
                }
                0
            }
            O::NewModelManager => {
                let slot = Box::into_raw(Box::new(core::ptr::null_mut::<ee_render::ge::manobj::EeGeModelManager>()));
                *slot = ee_render::ge::game_hosts::ee_ge_game_modman_new(slot.cast(), g::get!(gDataPath));
                g::set!(gModelManager, slot.cast());
                0
            }
            O::DeleteModelManager => {
                let old = g::swap!(gModelManager, core::ptr::null_mut());
                if !old.is_null() {
                    let slot = old as *mut *mut ee_render::ge::manobj::EeGeModelManager;
                    ee_render::ge::manobj::ee_ge_modman_free(*slot);
                    drop(Box::from_raw(slot));
                }
                0
            }
            O::MouseLoad => {
                let sid = gobj::with_pref(|p| p.mScreenID as u32);
                let rast = g::get!(gRasterizer) as usize;
                let screen = ge::rs(rast, sid).screen;
                super::ro_views::ee_gamecpp_mo_load(g::get!(gMouse), screen) as i64
            }
            O::MouseRelease => {
                super::ro_views::ee_gamecpp_mo_release(g::get!(gMouse));
                0
            }
            O::NewUIManager => {
                let (mode, sid) = gobj::with_pref(|p| ((p.mScreenMode + 1) as u32, p.mScreenID as u32));
                g::set!(gUIManager, crate::screens::ui_make::ui_manager_new(g::get!(gRasterizer), mode, sid));
                0
            }
            O::DeleteUIManager => {
                let mgr = g::gUIManager.swap(core::ptr::null_mut(), core::sync::atomic::Ordering::Relaxed);
                crate::screens::ui_make::ui_manager_delete(mgr);
                0
            }
            O::CreateGameWindow => {
                let mut win = g::get!(gGameWindow);
                let r = ee_render::ge::game_hosts::ee_dx7sc_game_create_window(
                    f[0],
                    f[1],
                    a[0] as u32,
                    a[1] as u32,
                    c"Empire Earth: The Art of Conquest".as_ptr(),
                    a[2] as u32,
                    &mut win,
                ) as i64;
                g::set!(gGameWindow, win);
                r
            }
            O::DeleteGameWindow => {
                let win = g::swap!(gGameWindow, core::ptr::null_mut());
                ee_render::ge::game_hosts::ge_win_delete(win);
                0
            }
            O::MpNewTextureSet => {
                let t = &*(cptr::<ee_data::tables::EeDataTerrainFields>(p as usize));
                ee_render::ge::game_hosts::tset_make(t.mColumns as u32, t.mRows as u32, t.mTextureTileCoverage as u32)
                    as usize as i64
            }
            O::FontCreate => ee_ui::fonttableobj::ee_ui_font_tables(
                ee_ui::fonttableobj::EeUiFontsCall::FindOrCreateFont,
                p as isize,
                a[0] as isize,
                2,
                a[1] as isize,
                Some(sys::ee_ui_font_table_host),
            ) as i64,
            O::EntryNeInitialize => ee_net::net::ffi_protocol::ee_net_initialize() as i64,
            O::EntryRegisterEeMessages => {
                sys::ee_netmsg_register_builder(0x41, 0xfd, Some(build_ee_msg));
                0
            }
            O::MpTileVecNew => Box::into_raw(Box::new(PtrVec::<[i32; 2]>::new())) as usize as i64,
            O::MpTileVecDelete => {
                if p != 0 {
                    drop(Box::from_raw(ptr::<PtrVec<[i32; 2]>>(p as usize)));
                }
                0
            }
            O::MpTileVecClear => {
                if p != 0 {
                    (*(ptr::<PtrVec<[i32; 2]>>(p as usize))).clear();
                }
                0
            }
            O::PlHotKeyRemove => {
                let form = rec::ui_manager().mMainGameForm;
                let keys = ee_ui::lle_form::ee_ui_form_pack_keys(
                    ee_base::lle_enums::ISKeyCode::kKeyD as u32,
                    ee_base::lle_enums::ISKeyCode::kKeyControl as u32,
                    ee_base::lle_enums::ISKeyCode::kKeyNone as u32,
                    ee_base::lle_enums::ISKeyCode::kKeyNone as u32,
                );
                ee_ui::direct::form_call(form, ee_ui::formobj::EeUiFormCall::RemoveHotKeyKeys, keys, 0);
                0
            }
            O::UiEditorClearSelection => {
                #[cfg(not(test))]
                {
                    let se = crate::screens::editor_form_ffi::editor_rust();
                    crate::screens::editor_form_ffi::ee_screens_sefm_call(
                        se,
                        crate::screens::editor_form::EE_SCREENS_SEFM_CLEAR_SELECTION,
                        0,
                        core::ptr::null_mut(),
                        core::ptr::null(),
                    );
                }
                0
            }
            O::EntryProcessOnMainMenu => {
                let main_menu = ee_ui::direct::form_by_id(ee_ui::direct::manager_of(core::ptr::null_mut()), 12); // kFormMainMenu
                ee_ui::eventobj::ee_ui_event_process(
                    (p + 16) as *mut ee_ui::eventobj::EeUiEventFields,
                    main_menu,
                    core::ptr::null_mut(),
                );
                0
            }
            O::TlEraseImage => {
                (*(ptr::<ee_sim::world::Tile>(p as usize))).remove_doppelganger_at(a[0] as usize);
                0
            }
            O::PlHotKeyAdd => {
                let form = rec::ui_manager().mMainGameForm;
                let ev_id =
                    crate::screens::hot_keys::ee_screens_hot_key_unit_selection(a[0] as i32, false, false, false);
                let ev = if ev_id == 0 {
                    core::ptr::null_mut()
                } else {
                    ee_ui::eventobj::event_new(ee_ui::eventobj::EeUiEventKind::Screen, ev_id as usize, 0, 0)
                };
                if let Some(form_obj) = ee_ui::direct::form(form) {
                    ee_ui::formobj::ee_ui_form_add_hot_key(
                        &form_obj,
                        ee_base::lle_enums::ISKeyCode::kKeyD as u32,
                        ee_base::lle_enums::ISKeyCode::kKeyControl as u32,
                        ee_base::lle_enums::ISKeyCode::kKeyNone as u32,
                        ee_base::lle_enums::ISKeyCode::kKeyNone as u32,
                        ev,
                        core::ptr::null_mut(),
                        core::ptr::null_mut(),
                        core::ptr::null_mut(),
                        0,
                        false,
                    );
                }
                0
            }
            O::EntryRegisterNeMessages => {
                #[cfg(not(test))]
                sys::ee_netmsg_register_builder(0x20, 0x3c, Some(crate::lle::netrecord::ee_ne_record_build));
                0
            }
            O::NewChatAction => {
                #[cfg(not(test))]
                {
                    let act = super::game_actions_cpp_host::ga_new(crate::screens::game_actions::EE_SCREENS_GA_CHAT)
                        as *mut super::game_actions_cpp_host::EeARustObj;
                    let rec_msg = &*(cptr::<super::mrecord::EeGamecppMRecord>(p as usize));
                    (*act).text.assign(&rec_msg.string);
                    (*act).fields.mFromLocalPlayer = a[0] != 0;
                    act as usize as i64
                }
                #[cfg(test)]
                0
            }
            O::EntryNewJoinOrHost => {
                #[cfg(not(test))]
                {
                    let act = super::game_actions_cpp_host::ga_new(crate::screens::game_actions::EE_SCREENS_GA_JOIN)
                        as *mut super::game_actions_cpp_host::EeARustObj;
                    (*act).fields.mJoinMode = a[0] as i32;
                    (*act).player_name.assign_bytes(cbytes(a[1]));
                    (*act).game_name.assign_bytes(cbytes(a[2]));
                    act as usize as i64
                }
                #[cfg(test)]
                0
            }
            O::EntryNewClient => {
                g::set!(gCommunications, super::session_objs::client_new());
                0
            }
            O::EntryNewServer => {
                let adapter = gobj::with_pref(|p| p.mNetworkAdapter as u32);
                g::set!(
                    gCommunications,
                    super::session_objs::server_new(c"EEName".as_ptr(), adapter, 0, 0, true, true)
                );
                0
            }
            O::CommDelete | O::EntryDeleteCommunicationsKeep => {
                super::session_objs::comms_delete(g::get!(gCommunications));
                0
            }
            O::CommDeleteDetached => {
                let c = g::swap!(gCommunications, core::ptr::null_mut());
                super::session_objs::comms_delete(c);
                0
            }
            O::StDeleteMap => {
                super::map_more::map_delete(core::ptr::with_exposed_provenance_mut(p));
                0
            }
            O::StNewMap => {
                let terrain = g::get!(gDefaultTerrain);
                super::map_more::map_new(a[0] as i32, a[1] as i32, a[2] as u32, terrain) as usize as i64
            }
            O::StNewEmptyMap => super::map_more::map_new_empty() as usize as i64,
            // ---- Sim Round 10: last EeGameCpp ops from Empire Earth.cpp
            O::PlHerdsPush => {
                (*(ptr::<Vec<usize>>(p as usize))).push(a[0] as usize);
                0
            }
            O::MemFileNew => {
                super::persistent::MemFile::new_with(a[0] as usize, a[1] != 0, a[2] as usize).into_raw() as i64
            }
            O::MemFileDelete => {
                super::persistent::MemFile::free(p);
                0
            }
            O::PwUnitCreate => super::unit_objs::unit_new() as i64,
            O::FileSpecNew => path_obj::spec_object_new() as usize as i64,
            O::CampaignNew => crate::campaign_host::campaign_new() as i64,
            O::CampaignDelete => {
                crate::campaign_host::campaign_delete(p);
                0
            }
            O::PersistRegister => {
                super::persistent::register_persistent(core::ptr::with_exposed_provenance_mut(p));
                0
            }
            O::NewFsPath => path_obj::path_object_new() as usize as i64,
            O::NewGraphics => {
                let sid = gobj::with_pref(|p| p.mScreenID as u32);
                let obj = Box::into_raw(Box::new(core::mem::zeroed::<crate::rts::graphics::EeRtsGraphicsFields>()));
                crate::rts::graphics::ee_rts_graphics_construct(
                    obj.cast(),
                    g::get!(gRasterizer),
                    sid,
                    g::get!(gMouse),
                    g::get!(gUIManager),
                    ee_dx7sc_flag(screen_dx7_at(sid), 1),
                    0,
                );
                g::set!(gGraphics, obj.cast());
                0
            }
            O::GfxDelete => {
                let ptr = g::swap!(gGraphics, core::ptr::null_mut());
                if !ptr.is_null() {
                    crate::rts::graphics::ee_rts_graphics_destruct(ptr);
                    drop(Box::from_raw(ptr as *mut crate::rts::graphics::EeRtsGraphicsFields));
                }
                0
            }
            O::DoppelgangerSetPool | O::DoppelgangerSetComplexPool => 0,
            O::NodePoolDumpStats => super::unit_objs::complex_pool_op(
                ee_sim::units::u12a_small::EE_UNITS_CU_T_NODE_POOL_DUMP_STATS,
                core::ptr::null_mut(),
                0,
                0,
                0,
            ),
            O::MpDeleteTiles => {
                super::map::map_delete_tiles(p);
                0
            }
            O::MpNewTiles => {
                super::map::map_new_tiles(p, a[0] as usize);
                0
            }
            _ => return None,
        })
    }
}

#[repr(C)]
struct ResourceFileObj {
    module: *mut c_void,
    language: u16,
    owns_module: bool,
}

#[repr(C)]
struct ScenarioManagerObj {
    fields: ee_sim::scenario::manager::EeScenarioManagerFields,
    k008: crate::app::camera::EeAppCameraKey,
    data: ee_sim::scenario::elements::EeScenarioManagerData,
    messages: ee_sim::scenario::elements::EeScenarioMessages,
    media_strings: [EeUWideStringObj; 7],
}

fn scenario_manager_new() -> *mut ScenarioManagerObj {
    // SAFETY: the manager's C record is valid all zero (its C++ constructor's state before its members' own)
    let mut obj: ScenarioManagerObj = unsafe { core::mem::zeroed() };
    obj.k008.mT00 = ee_base::math::types::GeTransformation::IDENTITY;
    obj.k008.mT40 = ee_base::math::types::GeTransformation::IDENTITY;
    obj.data.mExportFileName = EeUWideStringObj::new();
    obj.data.mLastChatText = EeUWideStringObj::new();
    for s in &mut obj.media_strings {
        *s = EeUWideStringObj::new();
    }
    obj.fields.mTimedEffects = ee_sim::scenario::ffi::ee_scenario_timed_new().cast();
    obj.fields.mLists = ee_sim::scenario::manager::ee_scenario_lists_new().cast();
    let ptr = Box::into_raw(Box::new(obj));
    sys::ee_scenario_en_manager(ptr.cast(), ee_sim::scenario::entry::EE_SCENARIO_MN_RESET);
    ptr
}

unsafe fn scenario_manager_delete(ptr: *mut ScenarioManagerObj) {
    if ptr.is_null() {
        return;
    }
    sys::ee_scenario_en_round(ptr.cast(), ee_sim::scenario::entry::EE_SCENARIO_MN_DESTROY, core::ptr::null(), 0, 0);
    ee_sim::scenario::manager::ee_scenario_lists_free((*ptr).fields.mLists.cast());
    (*ptr).messages.free();
    (*ptr).data.free();
    (*ptr).data.mExportFileName.free();
    (*ptr).data.mLastChatText.free();
    for s in &mut (*ptr).media_strings {
        s.free();
    }
    drop(Box::from_raw(ptr));
}

unsafe extern "C" fn build_ee_msg(memory: *mut u8) -> *mut c_void {
    super::msg_objs::ee_gamecpp_msg_build(memory.cast())
}

/// Rust-owned `std::vector<T>`-layout buffer (`{ begin, end, cap_end }`), compatible with `{ begin, end }` readers.
#[repr(C)]
struct PtrVec<T> {
    begin: *mut T,
    end: *mut T,
    cap_end: *mut T,
}

impl<T: Copy> PtrVec<T> {
    fn new() -> Self {
        Self { begin: core::ptr::null_mut(), end: core::ptr::null_mut(), cap_end: core::ptr::null_mut() }
    }

    unsafe fn with_vec<R>(&mut self, f: impl FnOnce(&mut Vec<T>) -> R) -> R {
        let mut v = if self.begin.is_null() {
            Vec::new()
        } else {
            let len = self.end.offset_from(self.begin) as usize;
            let cap = self.cap_end.offset_from(self.begin) as usize;
            Vec::from_raw_parts(self.begin, len, cap)
        };
        let r = f(&mut v);
        let mut v = core::mem::ManuallyDrop::new(v);
        if v.capacity() == 0 {
            self.begin = core::ptr::null_mut();
            self.end = core::ptr::null_mut();
            self.cap_end = core::ptr::null_mut();
        } else {
            self.begin = v.as_mut_ptr();
            self.end = self.begin.add(v.len());
            self.cap_end = self.begin.add(v.capacity());
        }
        r
    }

    unsafe fn clear(&mut self) {
        self.with_vec(|v| v.clear());
    }

    unsafe fn assign(&mut self, src: &[T]) {
        self.with_vec(|v| {
            v.clear();
            v.extend_from_slice(src);
        });
    }
}

impl<T> Drop for PtrVec<T> {
    fn drop(&mut self) {
        if !self.begin.is_null() {
            // SAFETY: owned by `with_vec`
            unsafe {
                let len = self.end.offset_from(self.begin) as usize;
                let cap = self.cap_end.offset_from(self.begin) as usize;
                drop(Vec::from_raw_parts(self.begin, len, cap));
            }
        }
    }
}

/// cbindgen:ignore
#[cfg(not(test))]
pub fn ee_units_uu_host_tiles_new() -> *mut c_void {
    Box::into_raw(Box::new(PtrVec::<[i32; 2]>::new())).cast()
}

/// cbindgen:ignore
#[cfg(not(test))]
pub unsafe fn ee_units_uu_host_tiles_delete(tiles: *mut c_void) {
    if !tiles.is_null() {
        drop(Box::from_raw(tiles as *mut PtrVec<[i32; 2]>));
    }
}

/// cbindgen:ignore
#[cfg(not(test))]
pub unsafe fn ee_units_uu_host_tiles_set(out: *mut c_void, slice: &[[i32; 2]]) {
    (*(out as *mut PtrVec<[i32; 2]>)).assign(slice);
}

/// cbindgen:ignore
#[cfg(not(test))]
pub fn ee_units_uu_host_units_new() -> *mut c_void {
    Box::into_raw(Box::new(PtrVec::<usize>::new())).cast()
}

/// cbindgen:ignore
#[cfg(not(test))]
pub unsafe fn ee_units_uu_host_units_delete(units: *mut c_void) {
    if !units.is_null() {
        drop(Box::from_raw(units as *mut PtrVec<usize>));
    }
}

/// cbindgen:ignore
#[cfg(not(test))]
pub unsafe fn ee_units_uu_host_units_set(out: *mut c_void, units: &[u64]) {
    let v = &mut *(out as *mut PtrVec<usize>);
    v.with_vec(|buf| {
        buf.clear();
        buf.reserve(units.len());
        for &u in units {
            buf.push(u as usize);
        }
    });
}

/// `EEComplexUnit::mPhysicalModel.Intersects(...)` for `ee_sim::combat::cg_context` (was `Empire Earth.cpp`).
/// cbindgen:ignore
#[cfg(not(test))]
pub fn ee_units_cgq_intersects(
    a_unit: &ee_sim::world::unit::Unit,
    b_unit: &ee_sim::world::unit::Unit,
    line: Option<&[f32; 6]>,
    lod: u32,
    scale: f32,
) -> i32 {
    let a = &a_unit.physical_model;
    let b = &b_unit.physical_model;
    let l = line.map_or(
        Ge3DLine { start: Ge3DPoint { x: 0.0, y: 0.0, z: 0.0 }, direction: GeVector { x: 0.0, y: 0.0, z: 0.0 } },
        |f| Ge3DLine {
            start: Ge3DPoint { x: f[0], y: f[1], z: f[2] },
            direction: GeVector { x: f[3], y: f[4], z: f[5] },
        },
    );
    // SAFETY: live physical models from `Unit`
    unsafe {
        i32::from(ee_render::ge::physical_walk::ee_ge_physical_scaled_walk(
            ee_render::ge::physical_walk::ee_ge_physical_table(),
            &a.location,
            a.model as *const _,
            a.scale,
            a.frame,
            &b.location,
            b.model as *const _,
            b.frame,
            &l,
            line.is_some(),
            lod as u32,
            b.scale,
            b.scale,
            b.scale * scale,
        ))
    }
}

#[repr(C)]
struct InfluenceTableObj {
    table: *mut ee_sim::cp::influence::EeCpInfluence,
    region_size: i32,
    num_players: u32,
}

#[repr(C)]
struct OptPlayerObj {
    fields: ee_sim::app::options_fields::EeAppOptionsPlayerFields,
    name: EeUWideStringObj,
}

unsafe fn opt_player_assign(dst: P, src: P) {
    *rec::opt_player_fields(dst) = *rec::opt_player_fields(src);
    wstr::assign_from(gobj::opt_player_name(dst), gobj::opt_player_name(src));
}

fn largest_continent(kind: i32) -> i64 {
    // SAFETY: the continent manager's record heads the global's storage, live for the program
    let cm = unsafe { &*(core::ptr::addr_of!(gobj::gContinentManager) as *const ee_sim::astar::cm::EeAStarCmRecord) };
    let idx = cm.largest_continent(kind) as u16 as usize;
    cm.table(ee_sim::astar::cm::EeAStarCmTable::Continents)[idx] as i64
}

extern "C" fn shutdown_persistents(_: bool) {
    loop {
        let p = ee_base::fs::persistent_list::ee_fs_persistent_take();
        if p.is_null() {
            break;
        }
        // SAFETY: live persistent object registered via FSPersistentList
        unsafe { super::persistent::ee_gamecpp_persistent_delete(p) };
    }
}

/// `EEDbLoadList(inFile, inList)`: loads a fixed-record database list into `ee_data`.
fn db_load_list(file: P, list: ee_data::tables::EeDataList) -> i64 {
    db_media::read_records(
        file,
        ee_data::tables::ee_data_list_record_size(list),
        &mut |count| {
            ee_data::tables::ee_data_list_begin(list, count as usize);
            true
        },
        &mut |_| {},
        &mut |i, rec| ee_data::tables::ee_data_list_load(list, i as usize, rec),
        false,
    )
}

/// `EEWorld::CheckGameOver`'s host (was `ee_units_game_over_host` in `Empire Earth.cpp`).
/// cbindgen:ignore
#[cfg(not(test))]
pub fn ee_units_game_over_host(op: i32, a: i64, b: i64) -> i64 {
    use ee_sim::units::game_over_host::*;
    unsafe {
        match op {
            EE_UNITS_GAME_OVER_DEFEAT_RULE => {
                i64::from(ee_data::ffi::game_rules().game_options.defeat_without_recovery)
            }
            EE_UNITS_GAME_OVER_TEAM_STATE => crate::civilization::ee_gamecpp_wonder_state(a as usize) as i64,
            EE_UNITS_GAME_OVER_IS_HUMAN => {
                let pl = rec::g_player(a as usize);
                i64::from(
                    ee_sim::units::player_kind::kind_of(pl as u64)
                        == ee_sim::units::player_kind::EeUnitsPlayerKindTag::Human,
                )
            }
            EE_UNITS_GAME_OVER_REMOVE => {
                crate::gamecpp::world::ee_gamecpp_world_remove_player(rec::g_world() as *mut c_void, b != 0, a as u32);
                0
            }
            EE_UNITS_GAME_OVER_SET_RESULT => {
                let pl = rec::g_player(a as usize);
                sys::ee_units_player_rest(
                    pl as *mut c_void,
                    ee_sim::units::player_rest::EE_UNITS_PLAYER_REST_SET_GAME_RESULT,
                    0,
                    b as i32 as i64,
                    0,
                );
                0
            }
            EE_UNITS_GAME_OVER_CAN_TRAIN => {
                let pl = rec::g_player(a as usize);
                let tech = (*ee_sim::units::player_objects::objects_of(pl as u64)).mTechnologies;
                let citizen = if tech.is_null() {
                    core::ptr::null_mut()
                } else {
                    crate::tech_tree::objects::ee_gamecpp_tech_obj_get(
                        tech.cast(),
                        ee_sim::tech_tree_ids::EETechTreeTechID::kTechCitizen as i32,
                    )
                };
                if citizen.is_null() {
                    1
                } else if let Some(refs) = ee_sim::units::player::refs_of(pl as u64) {
                    i64::from(
                        sys::ee_units_player_virtual(
                            &refs,
                            ee_sim::units::player::EE_UNITS_PLAYER_CAN_AFFORD,
                            citizen,
                            ee_sim::unit_ids::EEUnitTypeID::kUnitTypeCitizen as i64,
                            1,
                            true,
                        ) != 0,
                    )
                } else {
                    0
                }
            }
            _ => 0,
        }
    }
}
