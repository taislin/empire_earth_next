//! The game's start-up and shutdown wiring (was Empire Earth.cpp): the engine's initialisations in order (the display,
//! the graphics and their fonts, the sound, the network and its checksum, the database tables, the game objects, the
//! threads), the screen changes (the video mode, the menus' screen, a new screen size), the game's end and the
//! shutdown routines. Each C++ call or member is a case of Empire Earth.cpp's `EEStartupOp` ([`super::EeGameCpp`]);
//! the C++ functions forward here.
//!
//! Only the game's start (the tour, gates.sh) runs most of this; EE-SIM runs the same start-up without a window.

#![allow(non_snake_case)]
// the C++'s own casts and tests, kept as written
#![allow(clippy::unnecessary_cast, clippy::bool_comparison, clippy::nonminimal_bool)]

use crate::gamecpp::pobj;
use std::ffi::{c_void, CStr};
use std::sync::atomic::{AtomicI64, AtomicUsize, Ordering};

use ee_base::math::types::GeRectangle;
use ee_base::util::fp;

use super::P;

/// `keseOK`.
const KESE_OK: i64 = 0;
/// float.h `_PC_53`: the FPU's 53-bit precision.
const PRECISION_53: u32 = ee_base::lle_enums::UMFloatingPointPrecision::kFPPrecision53 as u32;
/// `kPixelFormatZPrefer16` (Empire Earth.cpp static_asserts it).
const PIXEL_FORMAT_Z_PREFER_16: i64 = 12;
/// The start-up's game view (in 1600 x 1200 layout units; .rdata 0x442090..0x4420a8) and the water ripple.
const START_VIEW: GeRectangle = GeRectangle { bottom: 1085.0, left: 0.0, right: 1600.0, top: 35.0 };
const START_WATER_RIPPLE: [f32; 3] = [3.1415927, 0.025, 0.05];
/// The game view's layout units -> the window (0x44217c, 0x4413bc).
const GAME_VIEW_SCALE_X: f32 = 0.000625;
const GAME_VIEW_SCALE_Y: f32 = 0.00083333335;
/// The font families' resource names (`IDS_ARIAL`, `IDS_TIMES_NEW_ROMAN`, `IDS_COURIER_NEW`, `IDS_TAHOMA`): the
/// index is the family in [`FONTS`]. Empire Earth.cpp static_asserts them.
const FONT_FAMILY_NAMES: [i64; 4] = [IDS_ARIAL, IDS_TIMES_NEW_ROMAN, IDS_COURIER_NEW, IDS_TAHOMA];
const IDS_ARIAL: i64 = 1;
const IDS_TIMES_NEW_ROMAN: i64 = 2;
const IDS_COURIER_NEW: i64 = 3;
const IDS_TAHOMA: i64 = 4;
/// `IDS_EMPIRE_EARTH_ART_OF_CONQUEST_REQUIRES_SOUND`, `IDS_ERROR_CANT_RUN_16EA`.
const IDS_REQUIRES_SOUND: i64 = 5865;
const IDS_CANT_RUN: i64 = 5866;

/// The game's fonts in creation order (Empire Earth.cpp's `kFonts`, index for index): the family, bold, the size
/// and the original's assert line.
const FONTS: [(u8, bool, i64, i64); 38] = [
    (0, false, 8, 1399),
    (0, false, 9, 1402),
    (0, false, 10, 1405),
    (0, false, 12, 1408),
    (0, false, 14, 1411),
    (0, false, 16, 1414),
    (0, false, 18, 1417),
    (0, false, 20, 1420),
    (0, false, 24, 1423),
    (0, false, 36, 1426),
    (0, false, 48, 1429),
    (0, false, 72, 1432),
    (0, true, 8, 1435),
    (0, true, 9, 1438),
    (0, true, 10, 1441),
    (0, true, 12, 1444),
    (0, true, 14, 1447),
    (0, true, 16, 1450),
    (1, false, 9, 1457),
    (1, false, 10, 1460),
    (1, false, 12, 1463),
    (1, false, 14, 1466),
    (2, false, 8, 1473),
    (2, false, 10, 1476),
    (2, false, 12, 1479),
    (2, false, 14, 1482),
    (3, false, 8, 1489),
    (3, false, 9, 1492),
    (3, false, 10, 1495),
    (3, false, 12, 1498),
    (3, false, 14, 1501),
    (3, false, 16, 1504),
    (3, false, 18, 1507),
    (3, false, 20, 1510),
    (3, false, 24, 1513),
    (3, false, 36, 1516),
    (3, false, 48, 1519),
    (3, false, 72, 1522),
];

/// The global fonts the scenario editor's screens draw with, by their place in [`FONTS`]: `gU531930` (Arial 10:
/// `gSeplScreenFont`'s small font, `EE_SCREENS_SEPL_FONT_530`) and `gU531938` (Arial 14: the large font,
/// `EE_SCREENS_SEPL_FONT_538`).
pub(crate) const FONT_U531930: usize = 2;
pub(crate) const FONT_U531934: usize = 3;
pub(crate) const FONT_U531938: usize = 4;
/// `gFontArial18` (the editor's `EE_SCREENS_SEPL_FONT_ARIAL18`).
pub(crate) const FONT_ARIAL18: usize = 6;

/// The global font `k`'s family (0 Arial, 1 Times New Roman, 2 Courier New, 3 Tahoma), boldness and size ([`FONTS`]).
pub(crate) fn global_font(k: usize) -> (u8, bool, i64) {
    let (family, bold, size, _) = FONTS[k];
    (family, bold, size)
}

/// The font globals in [`FONTS`] order (were Empire Earth.cpp's `kFonts`).
fn font_slot(k: usize) -> &'static core::sync::atomic::AtomicPtr<c_void> {
    use super::globals as g;
    [
        &g::gFontArial8,
        &g::gFontArial9,
        &g::gU531930,
        &g::gU531934,
        &g::gU531938,
        &g::gFontArial16,
        &g::gFontArial18,
        &g::gFontArial20,
        &g::gFontArial24,
        &g::gFontArial36,
        &g::gFontArial48,
        &g::gFontArial72,
        &g::gFontArialBold8,
        &g::gFontArialBold9,
        &g::gFontArialBold10,
        &g::gFontArialBold12,
        &g::gFontArialBold14,
        &g::gFontArialBold16,
        &g::gFontTimesNewRoman9,
        &g::gFontTimesNewRoman10,
        &g::gFontTimesNewRoman12,
        &g::gFontTimesNewRoman14,
        &g::gFontCourier8,
        &g::gFontCourier10,
        &g::gFontCourier12,
        &g::gFontCourier14,
        &g::gFontTahoma8,
        &g::gU531994,
        &g::gFontTahoma10,
        &g::gFontTahoma12,
        &g::gFontTahoma14,
        &g::gFontTahoma16,
        &g::gFontTahoma18,
        &g::gFontTahoma20,
        &g::gFontTahoma24,
        &g::gFontTahoma36,
        &g::gFontTahoma48,
        &g::gFontTahoma72,
    ][k]
}

/// The game's timer (was Empire Earth.cpp's `sTimer`, 0x5319ec): a `TMTimer*`, made with the game objects and
/// handed to the physics.
static GAME_TIMER: AtomicUsize = AtomicUsize::new(0);
/// The video mode index found at start-up, restored at shutdown (was Empire Earth.cpp's `sOriginalVideoMode`,
/// 0x52a1a8).
static ORIGINAL_VIDEO_MODE: AtomicI64 = AtomicI64::new(0);
/// The start-up's user folders under the start-up directory (were Empire Earth.cpp's `kStartupFolders`): data, its
/// campaigns, saved games and scenarios, Users and its default.
const STARTUP_FOLDERS: [&CStr; 6] =
    [c"data\\", c"data\\Campaigns\\", c"data\\Saved Games\\", c"data\\Scenarios\\", c"Users\\", c"Users\\default\\"];

/// `spec->SetDirectory(gStartupDirectory + STARTUP_FOLDERS[k])`.
fn set_startup_folder(spec: P, k: usize) {
    super::spec_set_startup_dir(spec, STARTUP_FOLDERS[k].to_bytes());
}

/// `strtoul(text, NULL, 10)` (the C library's: white space, a sign, the digits; ULONG_MAX past its range).
pub fn startup_strtoul(text: &[u8]) -> u32 {
    let mut i = 0;
    while i < text.len() && (text[i] == b' ' || (b'\t'..=b'\r').contains(&text[i])) {
        i += 1;
    }
    let negative = i < text.len() && text[i] == b'-';
    if i < text.len() && (text[i] == b'-' || text[i] == b'+') {
        i += 1;
    }
    let mut value: u32 = 0;
    let mut overflow = false;
    while i < text.len() && text[i].is_ascii_digit() {
        match value.checked_mul(10).and_then(|v| v.checked_add((text[i] - b'0') as u32)) {
            Some(v) => value = v,
            None => overflow = true,
        }
        i += 1;
    }
    if overflow {
        u32::MAX
    } else if negative {
        value.wrapping_neg()
    } else {
        value
    }
}

/// The fonts' release order (EEGraphicsShutdown): the Times New Roman fonts first, then the others in creation
/// order.
fn font_release_order() -> impl Iterator<Item = usize> {
    (18..22).chain(0..18).chain(22..38)
}

/// `GERectangle(origin, end)`: the top left and the bottom right corners.
fn window_rect(origin: &[f32; 2], end: &[f32; 2]) -> GeRectangle {
    GeRectangle { bottom: end[1], left: origin[0], right: end[0], top: origin[1] }
}

/// `URegisterShutdown`: a routine run at the game's shutdown, last registered first.
fn register_shutdown(routine: fn(bool)) -> i64 {
    i64::from(ee_base::util::system::register_shutdown_fn(routine))
}

// the shutdown routines whose argument is not read (EEGraphicsShutdown, EEShutdownThreads, EEDeleteSoundManager,
// EEDeleteGameObjects)
fn graphics_shutdown(_shutdown: bool) {
    ee_gamecpp_startup_graphics_shutdown();
}
fn shutdown_threads(_shutdown: bool) {
    ee_gamecpp_startup_shutdown_threads();
}
fn delete_sound_manager(_shutdown: bool) {
    ee_gamecpp_startup_delete_sound_manager();
}
fn delete_game_objects(_shutdown: bool) {
    ee_gamecpp_startup_delete_game_objects();
}

/// The slots of `gEEGameUI` (ee/EEGameUI.h: function pointers the UI's units fill at static initialization) the
/// start-up calls: mLoadIcons, mUnloadIcons, mReloadIcons (its `long` result unused), mMiniMapLoadMedia,
/// mMiniMapUnloadMedia.
const UI_LOAD_ICONS: usize = 2;
const UI_UNLOAD_ICONS: usize = 3;
const UI_RELOAD_ICONS: usize = 4;
const UI_MINIMAP_LOAD_MEDIA: usize = 5;
const UI_MINIMAP_UNLOAD_MEDIA: usize = 6;

/// Direct Rust dispatch for the icon/minimap hooks formerly stored in `gEEGameUI`.
fn game_ui(slot: usize) {
    #[cfg(not(test))]
    match slot {
        UI_LOAD_ICONS => crate::screens::status_box_calls::ffi::ee_screens_sb_load_icons(),
        UI_UNLOAD_ICONS => crate::screens::status_box_calls::ffi::ee_screens_sb_unload_icons(),
        UI_RELOAD_ICONS => {
            let _ = crate::screens::status_box_calls::ffi::ee_screens_sb_reload_icons();
        }
        UI_MINIMAP_LOAD_MEDIA => crate::screens::mini_map_calls::ffi::ee_screens_mm_load_media(),
        UI_MINIMAP_UNLOAD_MEDIA => crate::screens::mini_map_calls::ffi::ee_screens_mm_unload_media(),
        _ => unreachable!("unexpected game_ui slot {slot}"),
    }
    #[cfg(test)]
    let _ = slot;
}

fn verify(ok: bool, line: i64) {
    crate::gamecpp::gameops_direct::verify(0, &[ok as i64, line], &[]);
}

fn screen() -> i64 {
    super::rast::screen_index() as i64
}

/// The rasterizer's render states (EEInitializeGraphics, EEChangeGameScreen): fog off and black, white ambient
/// light at 0, colour keying, clockwise culling, lighting, (the start-up only: the projection mode), shading, no
/// specular, no z-buffer, less-equal z, dithering, the anti-aliasing and the vsync of the preferences, alpha testing
/// above 0, the water ripple: on the rasterizer (the old UI's 2D) and in the 3D scene's draw state.
fn render_states(screen: i64, projection: bool) {
    use ee_render::gestate::{GECompareFunction, GECullMode, GEZBufferMode};
    let r = super::rast::rast_on(screen as u32);
    let settings = super::records::settings();
    r.set_fog(0);
    r.set_fog_color(&[0.0, 0.0, 0.0]);
    r.set_fog_type(0);
    r.set_ambient_color(&[1.0, 1.0, 1.0]);
    r.set_ambient_intensity(0.0);
    r.set_color_keying(1);
    r.set_culling(GECullMode::kCullCW as u32);
    r.set_lighting(1);
    if projection {
        r.set_projection_mode(1);
    }
    r.set_shading(1);
    r.set_specular(0);
    r.set_z_buffer(GEZBufferMode::kZBufferDisabled as u32);
    r.set_z_compare(GECompareFunction::kCompareLessEqual as u32);
    r.set_dithering(1);
    r.set_anti_aliasing(settings.mAntiAliasing as u32);
    r.set_alpha_testing(1);
    r.set_alpha_compare(GECompareFunction::kCompareGreater as u32);
    r.set_alpha_ref(0.0);
    r.set_wait_for_vsync(settings.mWaitForVSync);
    // the 3D scene's draw state likewise (the renderer's: the 3D draws' setters and recorders)
    super::rast::scene(|s| {
        s.fog_state = 0;
        s.set_fog_color([0.0; 3]);
        s.fog.kind = 0;
        s.set_ambient_color([1.0; 3]);
        s.set_ambient_intensity(0.0);
        s.color_keying = 1;
        s.culling = GECullMode::kCullCW as u32;
        s.lighting = 1;
        s.specular = 0;
        s.z_buffer = GEZBufferMode::kZBufferDisabled as u32;
        s.z_compare = GECompareFunction::kCompareLessEqual as u32;
        s.alpha_testing = 1;
        s.alpha_compare = GECompareFunction::kCompareGreater as u32;
        s.alpha_ref = 0.0;
        let [time_rate, water_height, terrain_height] = START_WATER_RIPPLE;
        s.ripple = ee_render::renderer::terrain::Ripple { time_rate, water_height, terrain_height };
    });
}

/// Waits for the graphics thread to pause after asking it to.
fn pause_graphics() {
    super::globals::graphics_post_pause();
    let mut started = (crate::gamecpp::records::g_graphics_rts().mIsPaused as i64) != 0;
    while !started {
        ee_base::plat_core::time::PlatSleep(1);
        started = (crate::gamecpp::records::g_graphics_rts().mIsPaused as i64) != 0;
    }
}

/// Stops the physics' timer (message 0x402) and waits for it.
fn stop_physics_timer() {
    super::msg_direct::physics_post(0x402);
    while (crate::gamecpp::records::g_physics_rts().mTimerRunning as i64) != 0 {
        ee_base::plat_core::time::PlatSleep(1);
    }
}

/// EESetThreadFloatingPoint: the calling thread's FPU at 53-bit precision and round to nearest.
pub fn ee_gamecpp_startup_thread_fp() {
    if fp::ee_util_fp_precision() != PRECISION_53 {
        fp::ee_util_fp_set_precision(PRECISION_53);
    }
    if fp::ee_util_fp_rounding() != 0 {
        fp::ee_util_fp_set_rounding(0);
    }
}

/// EEAttackPlayers: every computer player at war with the player attacks it; with the flag, the others (its allies
/// and its own computer player) defend it.
pub fn ee_gamecpp_startup_attack_players(player: i32, flag: u8) {
    let pl = crate::gamecpp::records::g_player(player as usize);
    if pl == 0 {
        return;
    }
    let mut allies = Vec::new();
    let mut enemies = Vec::new();
    // SAFETY: the world's member
    let players = crate::gamecpp::records::world_rts(crate::gamecpp::gameops_direct::world_addr(0, &[], &[]) as usize)
        .mNumPlayers;
    let pid = |p: P| -> u32 {
        // SAFETY: a live player's record
        crate::gamecpp::records::pl_rts_mut(p).mPlayerID
    };
    for i in 1..players {
        let other = crate::gamecpp::records::g_player(i as usize);
        if other == 0 {
            continue;
        }
        let computer = pobj(other).mComputerPlayer.raw();
        // SAFETY: as pid
        let observer = crate::gamecpp::records::pl_rts_mut(other).mObserverMode;
        if computer != 0 && !observer {
            // SAFETY: the player's saved numbers
            let enemy = crate::gamecpp::records::saved(pl).mEnemies[pid(computer) as usize];
            let is_enemy = computer != pl && enemy != 0;
            if !is_enemy {
                allies.push(computer);
            } else {
                enemies.push(computer);
            }
        }
    }
    // every computer player's Lua AI gets the order as an event (the original's combat managers took it)
    for &cp in enemies.iter().rev() {
        crate::ai_host::units_on_attack_player(cp as *mut std::ffi::c_void, pid(pl) as i32, false);
    }
    if flag != 0 {
        for &cp in allies.iter().rev() {
            crate::ai_host::units_on_attack_player(cp as *mut std::ffi::c_void, pid(pl) as i32, true);
        }
    }
}

/// EELoadNetworkSettings: the five campaign checksums from string resources 0x32..0x34, 0x37, 0x36 (a missing
/// string keeps the value).
pub fn ee_gamecpp_startup_network_settings() {
    let s = super::OwnedPtr::new(super::str_new(), super::str_free);
    for (k, id) in [0x32i64, 0x33, 0x34, 0x37, 0x36].into_iter().enumerate() {
        if super::wstr::resource(s.0, id as i32 as i64) == KESE_OK {
            let text = super::wstr::obj(s.0).bytes();
            let value = startup_strtoul(text) as i32;
            use super::globals as g;
            match k {
                0 => g::set!(gAOCRomanChecksum, value),
                1 => g::set!(gAOCPacificChecksum, value),
                2 => g::set!(gAOCAsianChecksum, value),
                3 => g::set!(gEEDemoChecksum, value),
                _ => g::set!(gEELearningChecksum, value),
            }
        }
    }
}

/// EEInitializePart1: the engine (input, threads, timers) started, the display opened and the graphics, sound,
/// network, database, game objects and user interface initialised; false (after a message box) when the sound fails.
pub fn ee_gamecpp_startup_part1(net_handle: ee_net::runtime::NetHandle) -> bool {
    let r = register_shutdown(super::entry::release_instance_mutex);
    verify(r == KESE_OK, 796);
    let r = i64::from(ee_base::ts::ee_ts_system_initialize());
    verify(r == KESE_OK, 805);
    ee_gamecpp_startup_thread_fp();
    let r = i64::from(ee_base::time::ee_time_system_initialize());
    verify(r == KESE_OK, 810);
    ee_gamecpp_startup_thread_fp();
    let initialized = ee_gamecpp_startup_display();
    if initialized {
        ee_gamecpp_startup_graphics();
        ee_gamecpp_startup_thread_fp();
        // ISInitialize(gInstance, gGameWindow, gResource, 100, 250): the keys named by the resource strings from 100
        let window = crate::screens::obj_direct::game_window_os(crate::screens::obj_direct::game_window());
        let r = exec_startup(StartupCmd::InitInput(window as P, super::globals::have!(gResource)));
        verify(r == KESE_OK, 823);
        ee_gamecpp_startup_thread_fp();
        if !ee_gamecpp_startup_sounds() {
            super::window_os_op(0);
            let message = super::OwnedPtr::new(super::str_new(), super::str_free);
            let title = super::OwnedPtr::new(super::str_new(), super::str_free);
            super::wstr::resource(message.0, IDS_REQUIRES_SOUND as i32 as i64);
            super::wstr::resource(title.0, IDS_CANT_RUN as i32 as i64);
            super::app_direct_ops::message_show_error(title.0, message.0);
            return false;
        }
        ee_gamecpp_startup_thread_fp();
        super::entry::ee_gamecpp_entry_initialize_network(net_handle);
        ee_gamecpp_startup_thread_fp();
        ee_gamecpp_startup_database();
        ee_gamecpp_startup_thread_fp();
        ee_gamecpp_startup_game_objects();
        ee_gamecpp_startup_thread_fp();
        super::app_direct_ops::new_user_interface();
        verify(crate::gamecpp::globals::have!(gUserInterface), 853);
    }
    initialized
}

/// EEInitializeGraphics: the texture and model managers, the screen at 640x480, the render states, the render
/// objects and every UI font; the graphics shutdown registered.
pub fn ee_gamecpp_startup_graphics() {
    let resource_name = super::OwnedPtr::new(super::str_new(), super::str_free);
    let font_name = super::OwnedPtr::new(super::ustr_new(), super::ustr_free);
    super::app_direct_ops::new_texture_manager();
    verify(crate::gamecpp::globals::have!(gTextureManager), 1332);
    ee_gamecpp_startup_video_mode(640, 480, (crate::gamecpp::records::settings().mGameBitDepth as i64) as u32, true);
    super::app_direct_ops::window_resize(640, 480);
    // kPixelFormatZPrefer16
    let r = super::app_direct_ops::rast_activate_screen(false, PIXEL_FORMAT_Z_PREFER_16 as u32);
    verify(r == KESE_OK, 1346);
    set_game_view(START_VIEW);
    render_states(screen(), true);
    // the game's render objects (rts render_objects.rs: only the terrain's has state)
    crate::rts::render_objects::new_terrain();
    let mut family = usize::MAX;
    for (k, &(f, bold, size, line)) in FONTS.iter().enumerate() {
        if f as usize != family {
            family = f as usize;
            super::wstr::resource(resource_name.0, FONT_FAMILY_NAMES[family] as i32 as i64);
            super::records::at_head_mut::<ee_base::ustring::EeUStringObj>(font_name.0, 0)
                .assign_bytes(super::wstr::obj(resource_name.0).bytes());
        }
        let font = super::app_direct_ops::font_create(font_name.0, bold, size) as *mut c_void;
        // SAFETY: the font global's storage, written on the start-up thread as the C++ did
        font_slot(k).store(font, core::sync::atomic::Ordering::Relaxed);
        verify(!font.is_null(), line);
    }
    let r = register_shutdown(graphics_shutdown);
    verify(r == KESE_OK, 1526);
}

/// EERegisterPersistents: the saved game's persistent sections (checksum, map, scenario, players, world, effects,
/// ...) in their order, and the list's shutdown.
pub fn ee_gamecpp_startup_persistents() {
    use super::persist_save::{
        PS_TAG_CALAMITIES, PS_TAG_CAMERA, PS_TAG_CHECKSUM, PS_TAG_EFFECTS, PS_TAG_ENVIRONMENT, PS_TAG_MAP,
        PS_TAG_MULTIPLAYER, PS_TAG_PLAYERS, PS_TAG_SCENARIO, PS_TAG_SEED, PS_TAG_WORLD,
    };
    // (every prototype is Rust's: player/tech rounds 11, 12, 13)
    for tag in [
        PS_TAG_CHECKSUM,
        PS_TAG_SEED,
        PS_TAG_MAP,
        PS_TAG_CAMERA,
        PS_TAG_PLAYERS,
        PS_TAG_SCENARIO,
        PS_TAG_WORLD,
        PS_TAG_MULTIPLAYER,
        PS_TAG_EFFECTS,
        PS_TAG_CALAMITIES,
        PS_TAG_ENVIRONMENT,
    ] {
        super::persistent::register_prototype(tag);
    }
    let r = ee_base::util::system::register_shutdown_fn(shutdown_persistents) as i64;
    verify(r == KESE_OK, 1863);
}

fn shutdown_persistents(_: bool) {
    loop {
        let p = ee_base::fs::persistent_list::ee_fs_persistent_take();
        if p.is_null() {
            break;
        }
        // SAFETY: live persistent object registered via FSPersistentList
        super::persistent::delete_handle(p as P);
    }
}

/// CreatePlaneModels: the effects' plane models, made with the render objects' rasterizer.
pub(super) fn create_plane_models() {
    // SAFETY: the render objects' rasterizer
    ee_render::gfx::ffi::ee_gfx_effect_planes_create(super::ro_raster::ee_gamecpp_ro_raster());
}

/// EELoadGameMedia: the status box's icons, the mini map's, the effects', the units', the sky's and the ground
/// shadows' media.
pub fn ee_gamecpp_startup_load_media() {
    game_ui(UI_LOAD_ICONS);
    game_ui(UI_MINIMAP_LOAD_MEDIA);
    create_plane_models();
    super::ro_units::ee_gamecpp_ru_load_media();
    super::ro_views::ee_gamecpp_te_create_sky_model();
    // SAFETY: the render objects' rasterizer
    ee_render::gfx::shadows::ee_gfx_ground_shadows_create(super::ro_raster::ee_gamecpp_ro_raster());
}

/// EEUnloadGameMedia: the same released.
pub fn ee_gamecpp_startup_unload_media() {
    game_ui(UI_UNLOAD_ICONS);
    game_ui(UI_MINIMAP_UNLOAD_MEDIA);
    // SAFETY: the render objects' rasterizer
    ee_render::gfx::ffi::ee_gfx_effect_planes_release(super::ro_raster::ee_gamecpp_ro_raster());
    super::ro_units::ee_gamecpp_ru_release_media();
    super::ro_views::ee_gamecpp_te_release_sky_models();
    // SAFETY: the same
    ee_render::gfx::shadows::ee_gfx_ground_shadows_release(super::ro_raster::ee_gamecpp_ro_raster());
}

/// EESetDataPaths: the texture, model and sound managers pointed at the data search path.
pub fn ee_gamecpp_startup_set_data_paths() {
    super::app_direct::managers_set_path();
    ee_audio::sound::managerobj::ee_sound_manager_set_path(
        super::globals::get!(gSoundManager) as usize,
        super::globals::get!(gDataPath) as usize,
    );
}

/// EEShowSinglePlayerScreen: the data search path (the game's Data folder, behind a Data\data.ssa when one is
/// present) and the civilization path made, replacing the previous ones.
pub fn ee_gamecpp_startup_data_paths() {
    let archive = super::OwnedPtr::new(super::archive_new(), super::archive_delete);
    let archive_file = super::OwnedPtr::new(super::file_spec_new(), super::file_spec_delete);
    let directory = super::OwnedPtr::new(super::file_spec_new(), super::file_spec_delete);
    let data = ee_base::fs::path_obj::path_object_new() as P;
    let civilizations = ee_base::fs::path_obj::path_object_new() as P;
    super::set_volume_startup(archive_file.0);
    set_startup_folder(archive_file.0, 0);
    {
        let mut name = b"data".to_vec();
        let ext = super::wstr::narrow::obj(core::ptr::addr_of!(super::global_objects::gU530B88) as P).bytes();
        name.extend_from_slice(ext);
        super::records::at_head_mut::<ee_base::fs::spec::EeFsSpec>(archive_file.0, 0).file.assign_bytes(&name);
    }
    if super::app_direct_ops::data_archive_present() {
        super::archive_set(archive.0, archive_file.0);
        super::app_direct_ops::fs_path_add_archive(data, archive.0);
    }
    super::set_volume_startup(directory.0);
    set_startup_folder(directory.0, 0);
    super::path_add_directory(data, directory.0);
    super::set_volume_startup(directory.0);
    super::set_directory_startup(directory.0, b"Users\\default\\Civilizations\\");
    super::path_add_directory(civilizations, directory.0);
    if crate::gamecpp::globals::have!(gDataPath) {
        release_data_path(false);
    }
    if crate::gamecpp::globals::have!(gCivilizationDataPath) {
        release_data_path(true);
    }
    super::globals::set!(gCivilizationDataPath, core::ptr::with_exposed_provenance_mut(civilizations));
    super::globals::set!(gDataPath, core::ptr::with_exposed_provenance_mut(data));
}

/// Releases `gDataPath` (`civ == false`) or `gCivilizationDataPath` (`civ == true`).
pub(crate) fn release_data_path(civ: bool) {
    let p = if civ { super::globals::get!(gCivilizationDataPath) } else { super::globals::get!(gDataPath) } as usize;
    super::release_counted(p);
}

/// EESetGameViewRectangle: the viewport set to the rectangle (in 1600x1200 layout units, scaled to the window and
/// rounded unless the camera is free); the camera stops following.
///
/// # Safety
/// `rectangle` is the caller's rectangle.
pub unsafe fn ee_gamecpp_startup_game_view(rectangle: *const GeRectangle) {
    set_game_view(*rectangle);
}

fn set_game_view(input: GeRectangle) {
    let mut r = GeRectangle::default();
    if !crate::gamecpp::globals::get!(gFreeCamera) {
        let width = (super::records::settings().mGameWindowWidth as i64) as u32 as f32;
        r.left = input.left * GAME_VIEW_SCALE_X * width;
        r.right = input.right * GAME_VIEW_SCALE_X * width;
        let height = (super::records::settings().mGameWindowHeight as i64) as u32 as f32;
        r.top = input.top * GAME_VIEW_SCALE_Y * height;
        r.bottom = input.bottom * GAME_VIEW_SCALE_Y * height;
        r.left = r.left.round_ties_even();
        r.top = r.top.round_ties_even();
        r.right = r.right.round_ties_even();
        r.bottom = r.bottom.round_ties_even();
    } else {
        r = input;
    }
    super::viewport_set_view_rect(&r);
    // gB529066 = false, gCameraFollowing = false, gB529068 = false
    crate::gamecpp::globals::set!(gB529066, false);
    crate::gamecpp::globals::set!(gCameraFollowing, false);
    crate::gamecpp::globals::set!(gB529068, false);
}

/// EEInitializeThreads: the music manager, the mouse pointer, graphics, data preloading and physics threads; their
/// shutdown registered.
pub fn ee_gamecpp_startup_threads() {
    super::app_direct_ops::new_music_manager();
    verify(crate::gamecpp::globals::have!(gMusicManager), 2006);
    crate::rts::mouse_pointer::create();
    verify(crate::gamecpp::globals::have!(gMousePointer), 2010);
    super::app_direct_ops::new_graphics();
    verify(crate::gamecpp::globals::have!(gGraphics), 2018);
    super::app_direct_ops::new_data_preloading();
    verify(crate::gamecpp::globals::have!(gDataPreLoading), 2022);
    let physics = crate::physics::ee_physics_new(
        crate::gamecpp::globals::get!(gGraphics),
        GAME_TIMER.load(Ordering::Relaxed) as P as *mut c_void,
    );
    crate::gamecpp::globals::set!(gPhysics, physics);
    verify(crate::gamecpp::globals::have!(gPhysics), 2026);
    let r = register_shutdown(shutdown_threads);
    verify(r == KESE_OK, 2030);
    crate::sim_world::set_enforce_guard(true);
}

/// EESetVideoMode: the screen switched to the mode of that size and depth (optionally the lowest refresh above
/// 60 Hz), the window resized and both surfaces cleared; nothing when the mode is already active.
pub fn ee_gamecpp_startup_video_mode(width: u32, height: u32, bits: u32, prefer_refresh: bool) {
    let screen = screen();
    let count = super::app_direct_ops::screen_mode_count(screen as u32);
    let mut refresh: u32 = 0;
    let mut mode = [0 as u32; 5];
    super::app_direct_ops::screen_current_mode(screen as u32, core::ptr::from_mut(&mut mode).cast());
    let changed = mode[0] != width || mode[1] != height || mode[3] != bits;
    if !changed {
        ee_base::error::debug_out(b"!::EESetVideoMode: Requested video mode is already active.\n");
        return;
    }
    let mut index: u32;
    if prefer_refresh {
        index = count;
        for i in 0..count {
            super::app_direct_ops::screen_mode(screen as u32, i as u32, core::ptr::from_mut(&mut mode).cast());
            if mode[0] == width
                && mode[1] == height
                && mode[3] == bits
                && (index == count || (refresh == 60 && mode[2] > 60) || (mode[2] > 60 && mode[2] < refresh))
            {
                refresh = mode[2];
                index = i;
            }
        }
    } else {
        index = 0;
        while index < count {
            super::app_direct_ops::screen_mode(screen as u32, index as u32, core::ptr::from_mut(&mut mode).cast());
            if mode[0] == width && mode[1] == height && mode[3] == bits {
                break;
            }
            index += 1;
        }
    }
    verify(index < count, 2477);
    super::app_direct_ops::screen_set_mode(screen as u32, index as u32);
    super::app_direct_ops::window_resize(width as u32, height as u32);
    let mut origin = [0f32; 2];
    super::app_direct_ops::window_client_origin(core::ptr::from_mut(&mut origin).cast());
    let end = [
        origin[0] + super::gfxops_direct::window_size(false) as f32,
        origin[1] + super::gfxops_direct::window_size(true) as f32,
    ];
    if !super::rast::rast_on(screen as u32).primary_surface().is_null() {
        super::rast_clear(false, screen as u32, &window_rect(&origin, &end));
    }
    if !super::rast::rast_on(screen as u32).secondary_surface().is_null() {
        super::rast_clear(true, screen as u32, &window_rect(&origin, &end));
    }
    super::app_direct_ops::screen_mode(screen as u32, index as u32, core::ptr::from_mut(&mut mode).cast());
    ee_base::error::debug_out(video_mode_changed_text(&mode).as_bytes());
}

/// The log line for a mode `[width, height, refresh rate, bits, pixel format]`: width x height x bits at refresh.
fn video_mode_changed_text(mode: &[u32; 5]) -> String {
    let [width, height, refresh, bits, _] = *mode;
    format!("!::EESetVideoMode: Video mode changed to {width}x{height}x{bits} at {refresh}Hz.\n")
}

/// EEStopAllSounds: the music, the ambient sounds (disabled) and every one-shot sound stopped.
pub fn ee_gamecpp_startup_stop_sounds() {
    if crate::gamecpp::globals::have!(gMusicManager) {
        // SAFETY: live music manager global
        super::music_io::request_stop(super::globals::get!(gMusicManager));
    }
    super::ambient_io::game_stop_sounds();
    super::ambient_io::game_set_enabled(false);
    ee_audio::sound::managerobj::ee_sound_manager_stop_all_one_shots(super::globals::get!(gSoundManager) as usize);
}

/// EEClearGame: graphics and physics paused, the scene released, the communications deleted, the world and the
/// game state cleared under the world lock.
pub fn ee_gamecpp_startup_clear_game() {
    pause_graphics();
    stop_physics_timer();
    super::graphics_release_scene();
    super::render_to::ee_gamecpp_gfx_post_50a_and_wait(crate::gamecpp::globals::get!(gGraphics));
    crate::preload::ee_preload_wait_for_queue(crate::gamecpp::globals::get!(gDataPreLoading));
    if super::net::present() {
        super::comm_delete(true);
    }
    let w = crate::gamecpp::gameops_direct::world_addr(0, &[], &[]) as usize;
    crate::gamecpp::app_direct::world_write_lock(w, true);
    super::world::clear_g_world();
    crate::gamecpp::sim_calls::game_state_clear();
    crate::physics::ee_physics_post(crate::gamecpp::globals::get!(gPhysics), 0x509);
    crate::gamecpp::records::g_fields().mGameScreenActive = false;
    crate::gamecpp::app_direct::world_write_lock(w, false);
}

/// EEInitializePart2: the game threads and the saved game's persistent sections.
pub fn ee_gamecpp_startup_part2() {
    ee_gamecpp_startup_threads();
    ee_gamecpp_startup_thread_fp();
    ee_gamecpp_startup_persistents();
    ee_gamecpp_startup_thread_fp();
}

/// EEStartMenuScreen: the menus' screen after start-up (the port plays no intro movies).
pub fn ee_gamecpp_startup_menu_screen() {
    let screen = screen();
    super::window_os_op(1);
    ee_base::input::system::ee_input_mouse_resume_window(ee_base::input::system::system_mouse());
    ee_base::input::system::ee_input_keyboard_resume_now(ee_base::input::system::system_keyboard());
    let r = super::rast::rast_on(screen as u32);
    r.clear_black(&window_rect(&[0.0, 0.0], &[640.0, 480.0]));
    r.show_scene();
    // the menus run at EEMenuWidth x EEMenuHeight (the original's 1024x768)
    let (w, hgt) = (super::posix_main::menu_width() as i64, super::posix_main::menu_height() as i64);
    ee_gamecpp_startup_change_screen(w as u32, hgt as u32, false);
    ee_base::input::system::ee_input_mouse_suspend_window(ee_base::input::system::system_mouse());
    ee_base::input::ffi::ee_input_keyboard_suspend(ee_base::input::system::system_keyboard());
    r.set_wait_for_vsync(super::records::settings().mWaitForVSync);
}

/// EEGraphicsShutdown: the models, textures and fonts released, the start-up video mode restored, the game window
/// destroyed, the render objects and the texture and model managers deleted.
enum StartupCmd {
    InitInput(P, bool),
    GraphicsShutdown,
    WonFree(*mut c_void),
    TexmanRefreshAll,
}

fn exec_startup(cmd: StartupCmd) -> i64 {
    // SAFETY: live startup/shutdown manager, input, WON, and physics globals
    unsafe {
        match cmd {
            StartupCmd::InitInput(window, has_resource) => {
                i64::from(ee_base::input::system::initialize_globals(window as *mut c_void, has_resource, 100, 250))
            }
            StartupCmd::GraphicsShutdown => {
                ee_render::model_cache::cache().remove_all();
                let tm =
                    *(super::globals::get!(gTextureManager) as *const *mut ee_render::ge::texobj::EeGeTextureManager);
                ee_render::ge::texobj::ee_ge_texman_remove_all(tm);
                0
            }
            StartupCmd::WonFree(won) => {
                ee_won_lobby::wonnet::ee_won_wonnet_free(won.cast());
                0
            }
            StartupCmd::TexmanRefreshAll => {
                let tm =
                    *(super::globals::get!(gTextureManager) as *const *mut ee_render::ge::texobj::EeGeTextureManager);
                ee_render::ge::texobj::ee_ge_texman_refresh_all(tm) as i64
            }
        }
    }
}

pub fn ee_gamecpp_startup_graphics_shutdown() {
    exec_startup(StartupCmd::GraphicsShutdown);
    super::app_direct_ops::screen_set_mode(screen() as u32, ORIGINAL_VIDEO_MODE.load(Ordering::Relaxed) as u32);
    super::app_direct_ops::screen_release_window();
    for k in font_release_order() {
        // SAFETY: the font global's storage
        super::release_counted(font_slot(k).load(core::sync::atomic::Ordering::Relaxed) as P);
    }
    super::utilities::display_clear();
    super::app_direct_ops::delete_game_window();
    ee_render::gfx::effect_batch::release_vertices();
    super::rast::rast().deactivate();
    crate::rts::render_objects::new_user_interface(core::ptr::null_mut());
    super::app_direct_ops::delete_texture_manager();
    // (was `delete gModelManager`: its destructor's `RemoveAllModels`; the model cache is the renderer's)
    ee_render::model_cache::cache().remove_all();
}

/// `kThreadMessageQuit`: every thread's message loop stops on it.
const THREAD_MESSAGE_QUIT: u32 = 0x401;

/// A thread's Shutdown (were RTSMousePointer's, RTSPhysics' and EEDataPreLoading's inlines): the quit message posted
/// and queued, then the thread's done event awaited.
///
/// # Safety
/// `thread` is the object's live TSThread, `done` its TSEvent (the Thread System's records).
pub unsafe fn ee_gamecpp_startup_quit_thread(thread: *mut c_void, done: *mut c_void) {
    ee_base::ts::ee_ts_thread_post(
        thread.cast(),
        THREAD_MESSAGE_QUIT,
        core::ptr::null_mut(),
        core::ptr::null_mut(),
        true,
    );
    ee_base::ts::ee_ts_event_wait(done.cast(), ee_base::plat_sys::constants::PLAT_WAIT_INFINITE);
}

/// The physics' shutdown: its thread quits first (it drains its queue, which reads `gPhysics`), then `gPhysics` is
/// set NULL, then the object is freed.
fn shut_down_physics(quit_thread: impl FnOnce(), clear_global: impl FnOnce(), delete: impl FnOnce()) {
    quit_thread();
    clear_global();
    delete();
}

/// EEShutdownThreads: the physics stopped, the communications and the WON connection deleted, then the physics,
/// data preloading, graphics and mouse pointer threads shut down and deleted, the music manager and the user
/// interface deleted.
pub fn ee_gamecpp_startup_shutdown_threads() {
    stop_physics_timer();
    super::comm_delete(false);
    let won = crate::gamecpp::globals::get!(gWonNet);
    crate::gamecpp::globals::set!(gWonNet, core::ptr::null_mut());
    exec_startup(StartupCmd::WonFree(won));
    crate::rts::mouse_pointer::post(0x402, core::ptr::null_mut());
    while crate::rts::mouse_pointer::shown() {
        ee_base::plat_core::time::PlatSleep(1);
    }
    pause_graphics();
    let physics = crate::gamecpp::globals::get!(gPhysics);
    let rts = crate::gamecpp::records::physics_rts(physics as P);
    shut_down_physics(
        // SAFETY: the live physics' thread and event
        || unsafe { ee_gamecpp_startup_quit_thread(rts.mThread.cast(), rts.mThreadDone.cast()) },
        || crate::gamecpp::globals::set!(gPhysics, core::ptr::null_mut()),
        // SAFETY: gPhysics' object, no longer reachable
        || unsafe { crate::physics::ee_physics_delete(physics) },
    );
    super::preload_shutdown();
    super::app_direct_ops::preload_delete();
    #[cfg(not(test))]
    crate::rts::graphics::shutdown_direct(super::globals::get!(gGraphics) as usize);
    super::gfx_delete();
    crate::rts::mouse_pointer::shutdown();
    crate::rts::mouse_pointer::delete();
    super::app_direct_ops::music_manager_delete();
    super::app_direct_ops::user_interface_delete();
    crate::gamecpp::sim_calls::picker_reset();
    crate::sim_world::set_enforce_guard(false);
}

/// EEChangeGameScreen: the display made again at the new size (full screen or not): the rasterizer reactivated,
/// the render states and the camera reset, the mouse, textures, buttons and icons reloaded and the mouse pointer
/// thread restarted.
pub fn ee_gamecpp_startup_change_screen(width: u32, height: u32, full_screen: bool) {
    let mut origin = [0f32; 2];
    super::app_direct_ops::window_client_origin(core::ptr::from_mut(&mut origin).cast());
    let screen = screen();
    let window_end = |o: &[f32; 2]| {
        [o[0] + super::gfxops_direct::window_size(false) as f32, o[1] + super::gfxops_direct::window_size(true) as f32]
    };
    let old_end = window_end(&origin);
    let precision = fp::ee_util_fp_precision();
    let mut had_pointer = false;
    if crate::gamecpp::globals::have!(gMousePointer) {
        had_pointer = true;
        crate::rts::mouse_pointer::shutdown();
        crate::rts::mouse_pointer::delete();
    }
    mouse_release_current();
    if super::rast::rast().is_activated() {
        super::rast_clear(false, screen as u32, &window_rect(&origin, &old_end));
        super::rast_clear(true, screen as u32, &window_rect(&origin, &old_end));
        super::app_direct_ops::screen_release_window();
        ee_render::gfx::effect_batch::release_vertices();
        super::rast::rast().deactivate();
    }
    let r = super::rast::rast().activate();
    verify(r == KESE_OK, 2978);
    let r = super::app_direct_ops::screen_capture();
    verify(r == KESE_OK, 2987);
    ee_gamecpp_startup_video_mode(
        width,
        height,
        (crate::gamecpp::records::settings().mGameBitDepth as i64) as u32,
        true,
    );
    super::app_direct_ops::window_resize(width as u32, height as u32);
    let format = if (crate::gamecpp::records::settings().mGameBitDepth as i64) == 16 { 12 } else { 13 };
    let r = super::app_direct_ops::rast_activate_screen(full_screen, format as u32);
    verify(r == KESE_OK, 3004);
    if crate::gamecpp::globals::have!(gGraphics) {
        #[cfg(not(test))]
        {
            let sid = super::global_objects::with_pref(|p| p.mScreenID as u32);
            let surf = super::rast::rast_on(sid).secondary_surface();
            crate::rts::graphics::set_surface_direct(super::globals::get!(gGraphics) as usize, surf as usize);
        }
    }
    super::camera_io::set_zoom(1.0);
    super::camera_io::set_changed();
    set_game_view(START_VIEW);
    render_states(screen, false);
    let end = window_end(&origin);
    super::rast_clear(false, screen as u32, &window_rect(&origin, &end));
    let end = window_end(&origin);
    super::rast_clear(true, screen as u32, &window_rect(&origin, &end));
    super::app_direct_ops::mouse_set_window_bounds();
    mouse_load_current_screen();
    let r = exec_startup(StartupCmd::TexmanRefreshAll);
    verify(r == KESE_OK, 3070);
    super::db_media::ee_gamecpp_db_button_reload();
    if crate::gamecpp::globals::get!(sIconsLoaded) {
        game_ui(UI_RELOAD_ICONS);
        game_ui(UI_UNLOAD_ICONS);
        game_ui(UI_LOAD_ICONS);
    }
    if had_pointer {
        crate::rts::mouse_pointer::create();
        verify(crate::gamecpp::globals::have!(gMousePointer), 3094);
    }
    if crate::gamecpp::globals::have!(gMousePointer) {
        super::app_direct_ops::mouse_pointer_post_surface();
    }
    fp::ee_util_fp_set_precision(precision);
    if fp::ee_util_fp_rounding() != 0 {
        fp::ee_util_fp_set_rounding(0);
    }
}

/// The settings' `mGameBitDepth`, `mTextureBitDepth`.
/// `gRasterizer = GERasterizer::GetRasterizer(index)`.
fn select_rasterizer(index: usize) {
    let rasterizer = ee_render::ge::rastobj::ee_ge_rast_list(3, std::ptr::null_mut(), index);
    crate::gamecpp::globals::set!(gRasterizer, rasterizer);
}

/// `GERasterizer::GetRasterizerCount()`.
fn rasterizer_count() -> i64 {
    ee_render::ge::rastobj::ee_ge_rast_list(2, std::ptr::null_mut(), 0) as usize as i64
}

/// EEInitializeDisplay: the graphics engine started, the preferred rasterizer picked, the screen, depths and
/// resolution validated (800x600x16 as the fallback), the game window made and captured.
#[inline(never)]
pub fn ee_gamecpp_startup_display() -> bool {
    let r = super::app_direct_ops::ge_initialize();
    verify(r == KESE_OK, 3369);
    super::utilities::ee_gamecpp_enumerate_display_devices();
    let count = rasterizer_count() as u32;
    let mut k: u32 = 0;
    while k < count {
        select_rasterizer(k as usize);
        if super::app_direct_ops::rasterizer_is_preferred() {
            break;
        }
        k += 1;
    }
    if k < rasterizer_count() as u32 {
        select_rasterizer(k as usize);
    } else {
        select_rasterizer(0);
        super::app_direct_ops::pref_set_rasterizer_name();
    }
    let r = super::rast::rast().activate();
    verify(r == KESE_OK, 3402);
    let settings = crate::gamecpp::records::settings();
    if super::rast::rast().screen_count() as i64 <= settings.mScreenID as i64 {
        settings.mScreenID = 0; // gScreenIndex = 0
    }
    super::rast::rast().set_screen_id(settings.mScreenID as u32);
    // a depth is 32 or 16 (TEST ONLY: the test profile's build, the `test_profile` feature, accepts and stores 32
    // where 16 is)
    const OTHER_DEPTH: i32 = if cfg!(feature = "test_profile") { 32 } else { 16 };
    let valid = |bits: i32| bits == 32 || bits == OTHER_DEPTH;
    let s = crate::gamecpp::records::settings();
    if !valid(s.mGameBitDepth) || (s.mGameBitDepth == 32 && !super::screen_flag(5, true)) {
        s.mGameBitDepth = OTHER_DEPTH;
    }
    let s = crate::gamecpp::records::settings();
    if !valid(s.mTextureBitDepth) || (s.mTextureBitDepth == 32 && !super::screen_flag(6, true)) {
        s.mTextureBitDepth = OTHER_DEPTH;
    }
    // the game's resolution follows the UI scale (the display's logical size divided by it; windowed: of a window of
    // 80% of the display): the render scale fills the display's pixels. An explicit windowed size override
    // (display.window_width / display.window_height > 0) pins both the game mode and the window's client area.
    let pinned_window = super::global_objects::with_pref(|p| crate::app::settings::pinned_window_size(p));
    if let Some((pw, ph)) = pinned_window {
        let s = super::records::settings();
        s.mGameWindowWidth = pw;
        s.mGameWindowHeight = ph;
    } else {
        super::app_direct_ops::game_size_from_preferences();
    }
    let modes = super::app_direct_ops::screen_mode_count(screen() as u32);
    let mut mode = [0 as u32; 5];
    let (w, hgt, bits) = (
        (super::records::settings().mGameWindowWidth as i64) as u32,
        (super::records::settings().mGameWindowHeight as i64) as u32,
        (crate::gamecpp::records::settings().mGameBitDepth as i64) as u32,
    );
    let mut index: u32 = 0;
    while index < modes {
        super::app_direct_ops::screen_mode(screen() as u32, index as u32, core::ptr::from_mut(&mut mode).cast());
        if mode[0] == w && mode[1] == hgt && mode[3] == bits {
            break;
        }
        index += 1;
    }
    if modes <= index {
        let s = super::records::settings(); // gGameWindowWidth = 800, gGameWindowHeight = 600
        s.mGameWindowWidth = 800;
        s.mGameWindowHeight = 600;
        // TEST ONLY: the test profile's fallback is 32-bit (the renderer runs on wgpu: tools/build.py RUST_FEATURES)
        s.mGameBitDepth = if cfg!(feature = "test_profile") { 32 } else { 16 };
    }
    super::preferences::save_g_prefs();
    let mut desktop = GeRectangle::default();
    super::app_direct_ops::screen_desktop_rect(core::ptr::from_mut(&mut desktop).cast());
    let origin = [desktop.left, desktop.top];
    let r = if !super::global_objects::with_pref(|p| p.mFullScreen) {
        // windowed: either the pinned client size (display.window_width/height) or 80% of the display
        let (ww, wh) = if let Some((pw, ph)) = pinned_window {
            (pw, ph)
        } else {
            let (mut w, mut h) = (0i32, 0i32);
            if super::app_direct_ops::display_logical_size(&mut w, &mut h) == 0 || w <= 0 {
                (800u32, 600u32)
            } else {
                ((w * 4 / 5) as u32, (h * 4 / 5) as u32)
            }
        };
        let r = super::app_direct_ops::create_game_window(origin[0], origin[1], ww, wh, 1);
        if r == KESE_OK {
            super::window_os_op(2);
        }
        r
    } else {
        let (dw, dh) = ((desktop.right - desktop.left) as u32, (desktop.bottom - desktop.top) as u32);
        super::app_direct_ops::create_game_window(origin[0], origin[1], dw, dh, 0)
    };
    verify(r == KESE_OK, 3523);
    // typed text always arrives (WM_CHAR did): the window's text input is on from the start
    super::window_os_op(3);
    let r = super::app_direct_ops::screen_capture();
    verify(r == KESE_OK, 3527);
    ORIGINAL_VIDEO_MODE.store(super::app_direct_ops::screen_current_mode_index(), Ordering::Relaxed);
    true
}

/// EEInitializeSounds: the sound engine and the music conductor from the preferences and the sound manager; false
/// if the sound engine fails. Out of line: the legacy harness's audio guard and result observer name it
/// (tools/harness/game_session.py, exe_boot.c --audio-entry).
#[inline(never)]
pub fn ee_gamecpp_startup_sounds() -> bool {
    if ee_audio::sound::mixerobj::ee_sound_initialize(0, super::globals::get!(gGameWindow) as usize) as i64 != KESE_OK {
        return false;
    }
    let mut conductor = 0usize;
    let r = i64::from(ee_audio::sound::mixerobj::ee_sound_mixer_get(0, &mut conductor));
    super::globals::set!(gConductor, conductor as *mut c_void);
    verify(r == KESE_OK, 0x770);
    let r = i64::from(ee_audio::sound::mixerobj::ee_sound_mixer_use(conductor));
    verify(r == KESE_OK, 0x772);
    let c = ee_audio::sound::mixerobj::ee_sound_mixer_conductor(conductor);
    let r = ee_audio::sound::conductorobj::ee_sound_conductor_set_channel_group_count(c, 8) as i64;
    verify(r == KESE_OK, 0x775);
    if (crate::gamecpp::records::settings().mMusicEnabled as i64) != 0 {
        let r = ee_audio::sound::conductorobj::ee_sound_conductor_set_state(c, 1) as i64;
        verify(r == KESE_OK || r == 2, 0x77a);
    } else {
        let r = ee_audio::sound::conductorobj::ee_sound_conductor_set_state(c, 0) as i64;
        verify(r == KESE_OK, 0x77f);
    }
    ee_audio::sound::conductorobj::ee_sound_conductor_set_reverb(
        c,
        ((crate::gamecpp::records::settings().mReverbEnabled as i64) != 0) as u32,
    );
    ee_audio::sound::conductorobj::ee_sound_conductor_set_volume(
        c,
        super::global_objects::with_pref(|p| p.mMusicVolume),
    );
    ee_audio::sound::conductorobj::ee_sound_conductor_set_intensity(c, 0, false);
    // the music is the game's own Data\Music (the original read the original Empire Earth's)
    let mut path = super::records::at_head_mut::<ee_base::fs::spec::EeFsString>(
        ee_base::ustring::ee_ustring_startup_path(false) as P,
        0,
    )
    .bytes()
    .to_vec();
    path.extend_from_slice(
        super::records::at_head_mut::<ee_base::fs::spec::EeFsString>(
            ee_base::ustring::ee_ustring_startup_path(true) as P,
            0,
        )
        .bytes(),
    );
    path.extend_from_slice(b"Data\\Music\\");
    let r = ee_audio::sound::conductorobj::ee_sound_conductor_set_music_folder(c, &path) as i64;
    verify(r == KESE_OK, 0x7a4);
    let sm = ee_audio::sound::managerobj::ee_sound_manager_new(
        super::globals::get!(gDataPath) as usize,
        super::globals::get!(gConductor) as usize,
        50,
        0,
    );
    super::globals::set!(gSoundManager, sm as *mut c_void);
    verify(crate::gamecpp::globals::have!(gSoundManager), 0x7a8);
    let channels = ee_audio::sound::managerobj::ee_sound_manager_mixer_value(sm, 0) as f32
        * crate::gamecpp::records::settings().mMaxNumberOfSounds;
    let maximum = ee_base::math::um::lrintf(channels) as u32;
    ee_audio::sound::managerobj::ee_sound_manager_set_max_channels(sm, maximum.max(8));
    ee_audio::sound::managerobj::ee_sound_manager_set_master_volume(
        sm,
        super::global_objects::with_pref(|p| p.mSoundVolume),
    );
    ee_audio::sound::managerobj::ee_sound_manager_set_category_priority(sm, 0x31, 0);
    ee_audio::sound::managerobj::ee_sound_manager_set_category_percentage(sm, 0x31, 1.0);
    ee_audio::sound::managerobj::ee_sound_manager_set_latency(sm, 200);
    let r = register_shutdown(delete_sound_manager);
    verify(r == KESE_OK, 0x7c4);
    true
}

/// EEDeleteSoundManager: the sound manager destroyed, its memory pool logged and freed with its locks.
pub fn ee_gamecpp_startup_delete_sound_manager() {
    let sm = super::globals::swap!(gSoundManager, core::ptr::null_mut());
    ee_audio::sound::managerobj::ee_sound_manager_free(sm as usize);
    ee_audio::sound::objects::ee_sound_pool_cleanup();
}

fn mouse_load_current_screen() -> i64 {
    #[cfg(not(test))]
    {
        let sid = super::global_objects::with_pref(|p| p.mScreenID as u32);
        let screen = crate::rts::ge_direct::rs(super::globals::get!(gRasterizer) as usize, sid).screen;
        super::ro_views::ee_gamecpp_mo_load(super::globals::get!(gMouse), screen) as i64
    }
    #[cfg(test)]
    {
        0
    }
}

fn mouse_release_current() {
    #[cfg(not(test))]
    {
        super::ro_views::ee_gamecpp_mo_release(super::globals::get!(gMouse));
    }
}

/// A db table found (its text form: EEDbFindFile, the name `k` of db_text.rs's `DB_TABLE_FILES`) and loaded
/// by its case; a failure stops the game (ESVerify at the original's lines: `line` the find, + 1 the file, + 3 the
/// load).
fn load_table(k: usize, load: fn(*mut c_void) -> i32, line: i64) {
    let mut file: P = 0;
    let r = super::db_text::find_in_data_path(super::db_text::DB_TABLE_FILES[k], &mut file);
    verify(r == KESE_OK, line);
    verify(file != 0, line + 1);
    let r = i64::from(load(file as *mut c_void));
    verify(r == KESE_OK, line + 3);
    super::file_spec_delete(file);
}

/// `EEDbLoadList(inFile, inList)`: loads a fixed-record database list into `ee_data`.
fn db_load_list(file: *mut c_void, list: ee_data::tables::EeDataList) -> i32 {
    super::db_media::read_records(
        file as P,
        ee_data::tables::ee_data_list_record_size(list),
        &mut |count| {
            ee_data::tables::ee_data_list_begin(list, count as usize);
            true
        },
        &mut |_| {},
        &mut |i, rec| ee_data::tables::ee_data_list_load(list, i as usize, rec),
        false,
    ) as i32
}

fn load_starting_resources(f: *mut c_void) -> i32 {
    db_load_list(f, ee_data::tables::EeDataList::StartingResources)
}
fn load_unit_behavior(f: *mut c_void) -> i32 {
    db_load_list(f, ee_data::tables::EeDataList::UnitBehaviors)
}
fn load_color_table(f: *mut c_void) -> i32 {
    db_load_list(f, ee_data::tables::EeDataList::Colors)
}
fn load_terrain_type(f: *mut c_void) -> i32 {
    db_load_list(f, ee_data::tables::EeDataList::TerrainTypes)
}
fn load_upgrade(f: *mut c_void) -> i32 {
    db_load_list(f, ee_data::tables::EeDataList::Upgrades)
}
fn load_game_variant(f: *mut c_void) -> i32 {
    db_load_list(f, ee_data::tables::EeDataList::GameVariants)
}
fn load_world(f: *mut c_void) -> i32 {
    ee_data::tables::ee_data_world_clear();
    let res = super::db_media::read_records(
        f as P,
        ee_data::tables::ee_data_world_record_size(),
        &mut |count| {
            ee_data::tables::ee_data_world_begin(count as usize);
            true
        },
        &mut |_| {},
        &mut |i, rec| ee_data::tables::ee_data_world_load(i as usize, rec),
        true,
    );
    let speed =
        ee_data::tables::ee_data_world_entry(ee_data::world_constants::EEWorldConstant::kWorldGameSpeedDefault as u32)
            .mFloatValue;
    super::records::state_mut(super::global_objects::gGameState.as_mut_ptr() as P).mGameSpeed = speed;
    res as i32
}
fn load_family(f: *mut c_void) -> i32 {
    let percents = core::cell::RefCell::new(Vec::<i32>::new());
    let mut total_count: u32 = 0;
    let mut counted = false;
    const COLS: usize = ee_sim::combat::DAMAGE_COLUMNS;
    ee_sim::combat::damage_table::ee_combat_damage_table_clear();
    let res = super::db_media::read_records(
        f as P,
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
        ee_sim::combat::damage_table::load_damage_table(rows, 0.01f32, dmg_scale.mFloatValue, dmg_scale.mFloatValue2);
    }
    res as i32
}
fn load_tech_tree(f: *mut c_void) -> i32 {
    crate::tech_tree::host::ee_gamecpp_tech_load_file(crate::tech_tree::objects::global_tree() as *mut c_void, f)
}
fn load_ai_targeting(f: *mut c_void) -> i32 {
    super::db_media::read_records(
        f as P,
        ee_data::tables::ee_data_ai_targeting_record_size(),
        &mut |count| ee_data::tables::ee_data_ai_targeting_begin(count as usize),
        &mut |_| {},
        &mut |i, rec| ee_data::tables::ee_data_ai_targeting_load(i as usize, rec),
        false,
    ) as i32
}
fn load_weapon_to_hit(f: *mut c_void) -> i32 {
    super::db_media::read_records(
        f as P,
        ee_data::tables::ee_data_to_hit_record_size(),
        &mut |count| count == 6,
        &mut |_| {},
        &mut |i, rec| ee_data::tables::ee_data_to_hit_load(i as usize, rec),
        false,
    ) as i32
}
fn load_calamity(f: *mut c_void) -> i32 {
    let mgr = super::calamity_objects::calamity_manager_get_or_init();
    super::calamity_objects::calamity_load_classes(mgr, f as P)
}
fn load_unit_set(f: *mut c_void) -> i32 {
    ee_sim::app::unit_sets::ee_unit_sets_clear();
    let res = super::db_media::read_records(
        f as P,
        ee_sim::app::unit_sets::ee_unit_sets_record_size(),
        &mut |_| true,
        &mut |_| {},
        &mut |_, rec| ee_sim::app::unit_sets::load_record(rec),
        false,
    );
    ee_sim::app::unit_sets::ee_unit_sets_link();
    res as i32
}
fn load_area_effect(f: *mut c_void) -> i32 {
    #[cfg(not(test))]
    return crate::screens::civ_whole_ffi::ee_screens_aes_load_templates(
        super::global_objects::gAEManager.as_mut_ptr().cast(),
        f,
    );
    #[cfg(test)]
    {
        let _ = f;
        0
    }
}
fn load_cp_behavior(f: *mut c_void) -> i32 {
    super::db_media::read_records(
        f as P,
        ee_data::tables::ee_data_cp_behavior_record_size(),
        &mut |_| true,
        &mut |_| {},
        &mut |_, rec| ee_data::tables::ee_data_cp_behavior_load(rec),
        false,
    ) as i32
}
fn load_premade_civs(f: *mut c_void) -> i32 {
    #[cfg(not(test))]
    return crate::screens::civ_manager_ffi::ee_screens_civm_load(f as usize, 1);
    #[cfg(test)]
    {
        let _ = f;
        0
    }
}

/// `gCivPowersManager.Load` (the powers' records).
fn load_civ_powers(file: *mut c_void) -> i32 {
    // (the screens' civilization FFI is out of the test build)
    #[cfg(not(test))]
    return crate::screens::civ_manager_ffi::ee_screens_civm_load(file as usize, 2);
    #[cfg(test)]
    {
        let _ = file;
        0
    }
}

/// `gCivilizationManager.Load` (the categories, then the powers' category).
fn load_civilizations(file: *mut c_void) -> i32 {
    // (the screens' civilization FFI is out of the test build)
    #[cfg(not(test))]
    return crate::screens::civ_manager_ffi::ee_screens_civm_load(file as usize, 0);
    #[cfg(test)]
    {
        let _ = file;
        0
    }
}

type TableLoad = (fn(*mut c_void) -> i32, i64);

/// The db tables in start-up order with the original's lines: the first group, then (after the events) the second,
/// (after the terrain colours) the third.
const TABLES_1: [TableLoad; 10] = [
    (load_starting_resources, 909),
    (load_unit_behavior, 917),
    (crate::preload_media::load_sounds_file, 925),
    (crate::preload_media::load_graphic_objects_file, 933),
    (crate::preload_media::load_effects_file, 941),
    (crate::preload_media::load_music_file, 949),
    (load_world, 962),
    (load_family, 970),
    (super::db_media::ee_gamecpp_db_button_load, 978),
    (load_tech_tree, 986),
];
const TABLES_2: [TableLoad; 4] = [
    (super::db_media::ee_gamecpp_db_animal_load, 1006),
    (load_color_table, 1014),
    (load_ai_targeting, 1022),
    (super::db_media::ee_gamecpp_db_terrain_load, 1030),
];
const TABLES_3: [TableLoad; 12] = [
    (load_terrain_type, 1042),
    (super::db_media::ee_gamecpp_db_cliff_load, 1050),
    (load_civ_powers, 1058),
    (load_civilizations, 1066),
    (load_weapon_to_hit, 1082),
    (load_calamity, 1090),
    (load_unit_set, 1098),
    (load_area_effect, 1106),
    (load_upgrade, 1114),
    (load_cp_behavior, 1122),
    (load_game_variant, 1130),
    (load_premade_civs, 1138),
];

/// EEInitializeDatabase: the rules and every db table in start-up order, the user folders (campaigns, saved games,
/// scenarios, users) made, the ambient sounds loaded, the game pools sized and the database shutdown registered.
pub fn ee_gamecpp_startup_database() {
    super::db_text::ee_gamecpp_db_load_rules(crate::gamecpp::globals::get!(gDataPath));
    let mut k = 0usize;
    for (load, line) in TABLES_1 {
        load_table(k, load, line);
        k += 1;
    }
    let (mut events, mut effects): (P, P) = (0, 0);
    let r = super::db_text::find_in_data_path(super::db_text::DB_EVENTS_FILE, &mut events);
    verify(r == KESE_OK, 0x3e2);
    verify(events != 0, 0x3e3);
    let r = super::db_text::find_in_data_path(super::db_text::DB_EFFECTS_FILE, &mut effects);
    verify(r == KESE_OK, 0x3e5);
    verify(effects != 0, 0x3e6);
    let r = i64::from(ee_sim::scenario::event::ee_scenario_ev_load(events as *mut c_void, effects as *mut c_void));
    verify(r == KESE_OK, 0x3e8);
    super::file_spec_delete(events);
    super::file_spec_delete(effects);
    for (load, line) in TABLES_2 {
        load_table(k, load, line);
        k += 1;
    }
    let r = i64::from(super::db_media::ee_gamecpp_db_colors_load());
    verify(r == KESE_OK, 0x40e);
    for (load, line) in TABLES_3 {
        load_table(k, load, line);
        k += 1;
    }
    let r = crate::gamecpp::sim_calls::ui_initialize();
    verify(r == KESE_OK, 0x47a);
    let directory = super::OwnedPtr::new(super::file_spec_new(), super::file_spec_delete);
    // the user folders: data\Campaigns, data\Saved Games, data\Scenarios, Users, Users\default, its civilizations
    for (k, volume) in [(1usize, true), (2, true), (3, false), (4, false), (5, false)] {
        if volume {
            super::set_volume_startup(directory.0);
        }
        set_startup_folder(directory.0, k);
        let spec = super::records::at_head_mut::<ee_base::fs::spec::EeFsSpec>(directory.0, 0);
        if !spec.is_directory() {
            spec.create_directory();
        }
    }
    let user = super::OwnedPtr::new(super::str_new(), super::str_free);
    let r = super::wstr::resource(user.0, IDS_CIVILIZATIONS as i32 as i64);
    verify(r == KESE_OK, 0x4a8);
    {
        let mut tail = b"Users\\default\\".to_vec();
        tail.extend_from_slice(&super::wstr::bytes(user.0));
        tail.push(b'\\');
        super::set_directory_startup(directory.0, &tail);
    }
    let spec = super::records::at_head_mut::<ee_base::fs::spec::EeFsSpec>(directory.0, 0);
    if !spec.is_directory() {
        spec.create_directory();
    }
    let mut file: P = 0;
    let r = super::db_text::find_in_data_path(super::db_text::DB_AMBIENT_SOUNDS_FILE, &mut file);
    verify(r == KESE_OK, 0x4b3);
    verify(file != 0, 0x4b4);
    super::ambient_io::game_load(file as P);
    super::file_spec_delete(file);
    let alarm = crate::gamecpp::gameops_direct::sound_object_get(0, &[SOUND_HOT_KEY_ALARM], &[]) as usize;
    if alarm != 0 {
        super::media_load(
            crate::gamecpp::gameops_direct::sound_object_get(0, &[SOUND_HOT_KEY_ALARM], &[]) as usize,
            true,
        );
    }
    super::app_direct_ops::gfx_effects_sort_media();
    // (EEFn0FCA98, which returns 0, is checked here: 0x4c1)
    create_plane_models();
    ee_gamecpp_startup_game_pools();
    super::db_text::ee_gamecpp_db_dump_rules();
    let r = register_shutdown(ee_gamecpp_startup_delete_database);
    verify(r == KESE_OK, 0x4cb);
}

/// `IDS_CIVILIZATIONS`, `kSoundHotKeyAlarm` (Empire Earth.cpp static_asserts them).
const IDS_CIVILIZATIONS: i64 = 29783;
const SOUND_HOT_KEY_ALARM: i64 = 0x3c2;

/// EEInitGamePools: the memory pools of the tile unit lists, sounds, doppelgangers and particles.
pub fn ee_gamecpp_startup_game_pools() {
    crate::rts::tile::set_unit_list_pool_size(500, 100);
}

/// EEInitializeGameObjects: the random maps, the game options, the physics models and sight rings, the mouse, the
/// unit classes, the UI manager, the AI, the cheat codes and the game timer; their shutdown registered.
pub fn ee_gamecpp_startup_game_objects() {
    ee_sim::rmap::object::ee_rmap_initialize_generators();
    super::options::ee_gamecpp_options_set_defaults(super::records::lobby_options_ptr() as *mut c_void);
    let world = super::records::world_options_ptr(super::records::g_world());
    super::options::ee_gamecpp_options_set_defaults(world as *mut c_void);
    // EEInitPhysicsModels: the world table's trample minimum (the models are ee_sim's)
    let trample = ee_data::tables::ee_data_world_entry(
        ee_data::world_constants::EEWorldConstant::kWorldTrampleMinDistanceSquared as u32,
    );
    ee_sim::units::pm_flight::ee_units_pm_set_trample_min(trample.mFloatValue);
    super::mouse_new();
    verify(crate::gamecpp::globals::have!(gMouse), 0x4ee);
    let r = mouse_load_current_screen();
    verify(r == KESE_OK, 0x4f2);
    super::app_direct_ops::mouse_set_window_bounds();
    super::mouse_set_position_xy(512.0, 384.0);
    super::records::at_head_mut::<crate::rts::mouse::EeRtsMouseFields>(super::globals::get!(gMouse) as P, 0)
        .mSensitivity = super::global_objects::with_pref(|p| p.mMouseSensitivity);
    super::records::g_mouse_rts().mPointer = 0;
    crate::gamecpp::sim_calls::create_unit_classes();
    crate::tech_tree::objects::tree_walk(
        crate::tech_tree::objects::global_tree(),
        ee_sim::tech::nodes::EeTechTreeOp::BuildUnitClassInfo,
        0,
        0,
    );
    super::new_ui_manager();
    verify(crate::gamecpp::globals::have!(gUIManager), 0x50a);
    ee_ui::lle_manager::ee_ui_mouse_set_left_handed(!super::global_objects::with_pref(|p| {
        p.mRightHandMouseOrientation
    }));
    super::app_direct_ops::ui_set_border_colors(
        [0.34765625, 0.39453125, 0.390625],
        [0.69140625, 0.76171875, 0.7578125],
    );
    super::globals::set!(gArtificialIntelligence, Box::into_raw(Box::new(0u8)).cast());
    verify(crate::gamecpp::globals::have!(gArtificialIntelligence), 0x514);
    super::globals::set!(gCheatCodes, Box::into_raw(Box::new(super::cheats::ee_gamecpp_cheats_new())).cast());
    verify(crate::gamecpp::globals::have!(gCheatCodes), 0x518);
    let timer = ee_base::time::timer_new(0, 0, true);
    GAME_TIMER.store(timer, Ordering::Relaxed);
    verify(timer != 0, 1876);
    let r = register_shutdown(delete_game_objects);
    verify(r == KESE_OK, 0x51f);
}

/// EEDeleteGameObjects: the game timer, the AI, the cheat codes, the UI manager, the mouse and the mini map deleted
/// and the world and the game state cleared.
pub fn ee_gamecpp_startup_delete_game_objects() {
    ee_base::time::timer_free(GAME_TIMER.swap(0, Ordering::Relaxed));
    super::app_direct::continents_shutdown();
    super::delete_cheat_codes();
    super::delete_artificial_intelligence();
    super::delete_ui_manager();
    mouse_release_current();
    super::mouse_delete();
    super::world::clear_g_world();
    if crate::gamecpp::globals::have!(gMiniMap) {
        super::app_direct_ops::minimap_delete();
        super::globals::set!(gMiniMap, core::ptr::null_mut());
    }
    crate::gamecpp::sim_calls::ae_clear(false);
    crate::gamecpp::sim_calls::game_state_clear();
    ee_sim::rmap::object::ee_rmap_generators_clear();
}

/// EEDeleteDatabase: every db table and its media unloaded, the calamity manager and the language resources
/// deleted, the pools freed.
pub fn ee_gamecpp_startup_delete_database(_shutdown: bool) {
    super::app_direct::path_manager_call(3);
    crate::rts::tile::release_unit_list_pool();
    super::app_direct::doppelgangers_release();
    // EEReportLeakingUnits() (ee_sim u12a_small.rs; units round 21: was EEComplexUnit.cpp's)
    // SAFETY: no unit (the pool's own walk)
    ee_sim::units::u12a_small::game::ee_units_cu_tiny(
        ee_sim::units::u12a_small::EE_UNITS_CU_T_DO_REPORT_LEAKING,
        std::ptr::null_mut(),
        std::ptr::null(),
        0,
        0,
        0.0,
        0.0,
        0.0,
    );
    ee_sim::units::script::ee_units_script_delete_all();
    crate::gamecpp::sim_calls::release_unit_classes();
    let alarm = crate::gamecpp::gameops_direct::sound_object_get(0, &[962], &[]) as usize;
    if alarm != 0 {
        super::media_load(crate::gamecpp::gameops_direct::sound_object_get(0, &[962], &[]) as usize, false);
    }
    super::db_media::ee_gamecpp_db_animal_unload();
    super::ambient_io::game_clear_sounds();
    ee_sim::combat::damage_table::ee_combat_damage_table_clear();
    let calamities = crate::gamecpp::calamity_objects::calamity_manager();
    if calamities != 0 {
        crate::gamecpp::calamity_objects::calamity_destroy_classes(calamities);
    }
    ee_data::tables::ee_data_objects_clear();
    super::db_media::ee_gamecpp_db_button_unload();
    crate::preload_media::ee_preload_unload_effects();
    crate::preload_media::ee_preload_delete_media_table();
    crate::preload_media::clear_songs();
    crate::preload_media::ee_preload_unload_sounds();
    use ee_data::tables::{ee_data_list_clear, EeDataList};
    ee_data_list_clear(EeDataList::Colors);
    ee_data::tables::ee_data_ai_targeting_unload();
    super::db_media::ee_gamecpp_db_terrain_unload();
    super::db_media::ee_gamecpp_db_colors_unload();
    ee_data_list_clear(EeDataList::TerrainTypes);
    super::db_media::ee_gamecpp_db_cliff_unload();
    ee_data_list_clear(EeDataList::Upgrades);
    ee_data_list_clear(EeDataList::UnitBehaviors);
    ee_data_list_clear(EeDataList::StartingResources);
    ee_data_list_clear(EeDataList::GameVariants);
    ee_data::tables::ee_data_world_clear();
    crate::tech_tree::host::ee_gamecpp_tech_unload_all(
        crate::tech_tree::objects::global_tree() as *mut std::ffi::c_void
    );
    super::calamity_objects::calamity_manager_destroy();
    super::entry::delete_resource();
    crate::gamecpp::sim_calls::cu_release_pool();
    crate::gamecpp::calamity_objects::calamity_manager_forget();
}

/// EELoadSound (was Empire Earth.cpp's; ee/EmpireEarth.h declares it): a .wav or .mp3 sound loaded and started (a
/// bare name tries .wav, then .mp3), registered as a one-shot when asked; the sample and the instance, -1 on
/// failure. Exported under the C++ function's symbol (MSVC's on Windows, Itanium's elsewhere: `const UString&`,
/// `unsigned long`, `unsigned long&` x 2, `unsigned long`), so the C++ callers call it as before.
///
/// # Safety
/// `name` is a UString, `sample` and `instance` the caller's.
/// cbindgen:ignore
#[cfg_attr(windows, export_name = "?EELoadSound@@YAXAEBVUString@@KAEAK1K@Z")]
#[cfg_attr(not(windows), export_name = "_Z11EELoadSoundRK7UStringmRmS2_m")]
pub unsafe fn ee_gamecpp_startup_load_sound(
    name: *const c_void,
    kind: u32,
    sample: *mut u32,
    instance: *mut u32,
    flag: u32,
) {
    let name = name as P;
    let mut s: u32 = u32::MAX;
    let mut i: u32 = u32::MAX;
    let none = |v: u32| v as u32 == u32::MAX;
    let name_bytes = super::wstr::narrow::bytes(name);
    let has_sound_ext = name_bytes.len() > 4
        && (name_bytes[name_bytes.len() - 4..].eq_ignore_ascii_case(b".wav")
            || name_bytes[name_bytes.len() - 4..].eq_ignore_ascii_case(b".mp3"));
    if has_sound_ext {
        let sm = super::globals::get!(gSoundManager) as usize;
        s = ee_audio::sound::managerobj::ee_sound_manager_load(sm, &name_bytes, kind, 1);
        if !none(s) {
            i = ee_audio::sound::managerobj::ee_sound_manager_play(sm, s, 1.0, 0.0, 1.0, false);
            if none(i) {
                crate::gamecpp::gameops_direct::sound_unload_sample(0, &[s as i64], &[]);
                s = u32::MAX;
            } else if flag as u8 == 1 {
                ee_audio::sound::managerobj::ee_sound_manager_register_one_shot(sm, s, i);
            }
        }
    } else {
        let other = super::OwnedPtr::new(super::ustr_new(), super::ustr_free);
        for ext in [b".wav" as &[u8], b".mp3"] {
            if ext == b".mp3" && !none(s) {
                break;
            }
            let mut b = super::wstr::narrow::bytes(name);
            b.extend_from_slice(ext);
            super::wstr::narrow::assign(other.0, &b);
            ee_gamecpp_startup_load_sound(other.0 as *const c_void, kind, &mut s, &mut i, flag);
        }
    }
    *sample = s;
    *instance = i;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_video_mode_line_is_size_by_bits_at_refresh() {
        // wave 6 (4c8b3a8d4) printed mode[2] (the refresh rate) as the depth and mode[3] (the bits) as the Hz
        let line = video_mode_changed_text(&[1024, 768, 60, 32, 0]);
        assert_eq!(line, "!::EESetVideoMode: Video mode changed to 1024x768x32 at 60Hz.\n");
    }

    #[test]
    fn the_physics_thread_quits_before_gphysics_goes() {
        // wave 4 (b1b1c4d04) set gPhysics NULL before the thread quit; the thread's last queued messages read it
        let order = std::cell::RefCell::new(Vec::new());
        shut_down_physics(
            || order.borrow_mut().push("quit"),
            || order.borrow_mut().push("null"),
            || order.borrow_mut().push("delete"),
        );
        assert_eq!(order.into_inner(), ["quit", "null", "delete"]);
    }

    #[test]
    fn strtoul_is_the_c_librarys() {
        assert_eq!(startup_strtoul(b"12345"), 12345);
        assert_eq!(startup_strtoul(b"  	+77xyz"), 77);
        assert_eq!(startup_strtoul(b"-1"), u32::MAX);
        assert_eq!(startup_strtoul(b"abc"), 0);
        assert_eq!(startup_strtoul(b""), 0);
        assert_eq!(startup_strtoul(b"99999999999999999999999"), u32::MAX);
    }

    #[test]
    fn font_slots_and_folders() {
        let mut slots: Vec<usize> = (0..FONTS.len()).map(|k| font_slot(k) as *const _ as usize).collect();
        slots.sort_unstable();
        slots.dedup();
        assert_eq!(slots.len(), 38);
        assert!(core::ptr::eq(font_slot(0), &super::super::globals::gFontArial8));
        assert!(core::ptr::eq(font_slot(37), &super::super::globals::gFontTahoma72));
        assert_eq!(STARTUP_FOLDERS[0].to_bytes(), b"data\\");
        assert_eq!(STARTUP_FOLDERS[5].to_bytes(), b"Users\\default\\");
    }

    #[test]
    fn the_fonts_are_the_globals_order_and_lines() {
        assert_eq!(FONTS.len(), 38);
        for w in FONTS.windows(2) {
            assert!(w[1].3 > w[0].3);
        }
        let order: Vec<usize> = font_release_order().collect();
        assert_eq!(order.len(), 38);
        assert_eq!(&order[..5], &[18, 19, 20, 21, 0]);
        let mut sorted = order.clone();
        sorted.sort();
        assert_eq!(sorted, (0..38).collect::<Vec<_>>());
    }

    #[test]
    fn the_tables_are_twenty_six() {
        assert_eq!(TABLES_1.len() + TABLES_2.len() + TABLES_3.len(), 26);
    }
}
