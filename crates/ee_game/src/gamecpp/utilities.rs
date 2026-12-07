//! The game's helpers (game core lane, round 10, lane D; was EEGameUtilities.cpp's bodies): the local player's
//! sound, the load or sync failure's report (with the game state's checksum), the display devices' list, a graphic
//! object's frame sound, the camera-space point, the click confirmation effect, the ground or tile under a screen
//! point, the first selected unit and leaving the game. Each C++ call or member is a one-statement case of
//! EEGameUtilities.cpp's `EECore10OpD` ([`super::EeGameCpp`]'s `Du` ops).
//!
//! None of it is simulation code: the sounds, the report, the devices, the camera point and the effects run on the
//! UI and graphics threads (only a live game reaches them: the tour).
#![allow(clippy::not_unsafe_ptr_arg_deref, clippy::missing_safety_doc)]

use std::ffi::{c_char, c_void, CStr};

use ee_base::math::types::Ge3DPoint;

use super::{h, hf, hp, pa, ptr, O, P};

/// `kGraphicEffectCommandConfirmationMouseClickNoUnit`, `...Unit`.
const EFFECT_CLICK_NO_UNIT: i64 = 0xd1;
const EFFECT_CLICK_UNIT: i64 = 0xd3;
/// `kServerStateOpen`, `kServerStateRunning`, `kServerStatePaused`.
const SERVER_OPEN: i64 = 0;
const SERVER_RUNNING: i64 = 3;
const SERVER_PAUSED: i64 = 4;
/// The video memory assumed at least (three buffers of 640 x 480 x 16 bits, about).
const VIDEO_MEMORY_MINIMUM: u32 = 0x3e8000;

/// `GEVideoMode`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct EeGamecppVideoMode {
    pub width: u32,
    pub height: u32,
    pub refresh_rate: u32,
    pub bit_count: u32,
    pub pixel_format: u32,
}

fn c_text(t: P) -> Vec<u8> {
    if t == 0 {
        return Vec::new();
    }
    // SAFETY: a C string the C++ answered, read before its next call
    unsafe { CStr::from_ptr(t as *const c_char) }.to_bytes().to_vec()
}

#[cfg(test)]
fn c_string(bytes: &[u8]) -> std::ffi::CString {
    let end = bytes.iter().position(|&b| b == 0).unwrap_or(bytes.len());
    std::ffi::CString::new(&bytes[..end]).unwrap_or_default()
}

/// `EEPlayForLocalPlayer`: the sound played when the player is the local one; the instance, or -1.
pub fn ee_gamecpp_play_for_local(player: *mut c_void, sound: *mut c_void) -> u32 {
    if player as P == super::records::world_current_player(super::records::g_world()) && !sound.is_null() {
        // SAFETY: live `EESound*`
        let s = unsafe { &*(sound as *const crate::preload_media::EeGameSound) };
        let sm = super::globals::get!(gSoundManager) as usize;
        return ee_audio::sound::managerobj::ee_sound_manager_play(
            sm,
            s.members.mSampleID as u32,
            s.fields.mVolume,
            0.0,
            1.0,
            false,
        );
    }
    u32::MAX
}

/// Populates `checksum_handle` (a `*mut *mut EeErrorChecksum`) with `gWorld.Checksum` + UI random seed.
pub(crate) fn world_checksum(checksum_handle: P) {
    #[cfg(not(test))]
    // SAFETY: live `gWorld` and checksum handle
    unsafe {
        crate::rts::world::ffi::ee_rts_world_checksum(
            super::global_objects::gWorld.as_mut_ptr().cast(),
            checksum_handle as *mut c_void,
        );
        let seed = super::records::user_interface().mRandomSeed;
        let c = *(checksum_handle as *const *mut ee_base::error::checksum::EeErrorChecksum);
        (*c).add(b"EEWorld", seed);
    }
    #[cfg(test)]
    let _ = checksum_handle;
}

/// The text a report appends after the checksum: `ok`, else whether the errors are listed (verbose) or not.
pub fn checksum_verdict(ok: bool, verbose: bool) -> &'static [u8] {
    if ok {
        b" (checksum OK)"
    } else if verbose {
        b" (wrong checksum, see error log)"
    } else {
        b" (wrong checksum, game saved in release so extended info not available)"
    }
}

/// `EEReportLoadFailure`: the message in the main game form; with a checksum, the game state's checksum (under the
/// world's read lock when asked) and whether it matches, its differences logged in verbose mode.
pub fn ee_gamecpp_report_load_failure(message: *const c_char, lock: bool, checksum: *mut c_void) {
    let mut text = c_text(message as P);
    let expected = checksum as P;
    if expected != 0 {
        // SAFETY: live expected checksum (`*mut *mut EeErrorChecksum`)
        let expected_ref = unsafe { &**(expected as *const *mut ee_base::error::checksum::EeErrorChecksum) };
        let verbose = expected_ref.verbose;
        let mut state = ee_base::error::checksum::EeErrorChecksum::new(verbose);
        let mut state_ptr: *mut ee_base::error::checksum::EeErrorChecksum = &mut state;
        if lock {
            h(O::WorldReadLock, 0, &[]);
        }
        world_checksum(&mut state_ptr as *mut *mut ee_base::error::checksum::EeErrorChecksum as P);
        if lock {
            h(O::WorldReadUnlock, 0, &[]);
        }
        let total = state.total();
        text.extend_from_slice(format!(" Game state checksum: {total} ").as_bytes());
        let (ok, errors) = expected_ref.compare(&state);
        text.extend_from_slice(checksum_verdict(ok, verbose));
        if !ok {
            let mut debug = text.clone();
            if verbose {
                debug.extend_from_slice(b" (wrong checksum, see following errors)\r\n");
            }
            debug_out(&debug);
            if verbose {
                for err in &errors {
                    debug_out(err);
                }
                debug_out(b"End checksum errors");
            }
        }
    }
    if crate::gamecpp::globals::have!(gUIManager) {
        #[cfg(not(test))]
        {
            let end = text.iter().position(|&b| b == 0).unwrap_or(text.len());
            let ws = ee_base::ustring::EeUWideStringObj::from_bytes(&text[..end]);
            crate::screens::hud_more_ffi::ee_screens_mff_set_error(
                crate::screens::ui_objects::main_game_form() as usize,
                0x1c,
                core::ptr::addr_of!(ws) as usize,
            );
        }
    }
}

fn debug_out(text: &[u8]) {
    let end = text.iter().position(|&b| b == 0).unwrap_or(text.len());
    ee_base::error::debug_out(&text[..end]);
}

/// Whether a video mode is listed: 16 bits (32 when the screen supports it), at least 640 x 480, not the last
/// mode's size and depth again.
pub fn mode_listed(mode: &EeGamecppVideoMode, last: &EeGamecppVideoMode, supports_32: bool) -> bool {
    (mode.bit_count == 16 || (mode.bit_count == 32 && supports_32))
        && mode.width >= 640
        && mode.height >= 480
        && (mode.bit_count != last.bit_count || mode.height != last.height || mode.width != last.width)
}

/// Whether three buffers of the mode fit the video memory (when it is known).
pub fn mode_fits(mode: &EeGamecppVideoMode, memory: Option<u32>) -> bool {
    match memory {
        Some(m) => m >= (mode.bit_count / 8).wrapping_mul(mode.height).wrapping_mul(mode.width).wrapping_mul(3),
        None => true,
    }
}

/// A mode's name ("640 x 480 x 16 Bit").
pub fn mode_name(mode: &EeGamecppVideoMode) -> String {
    format!("{} x {} x {} Bit", mode.width, mode.height, mode.bit_count)
}

/// A listed mode of a display screen (the original's `EEDisplayMode`: the settings' line, the mode, its index).
pub struct DisplayMode {
    pub name: Vec<u8>,
    pub mode: EeGamecppVideoMode,
    pub index: u32,
}

/// A screen of a display rasterizer (`EEDisplayScreen`): its name, listed modes and `GERasterizer` screen index.
pub struct DisplayScreen {
    pub name: Vec<u8>,
    pub modes: Vec<DisplayMode>,
    pub index: u32,
}

/// A rasterizer that activates (`EEDisplayRasterizer`): its name, screens and `GERasterizer` index.
pub struct DisplayRasterizer {
    pub name: Vec<u8>,
    pub screens: Vec<DisplayScreen>,
    pub index: u32,
}

/// The display devices (the original's `gDisplayRasterizers`, LLE/UI round 11: Rust's whole).
static DISPLAY: std::sync::Mutex<Vec<DisplayRasterizer>> = std::sync::Mutex::new(Vec::new());

/// The display devices handed to `f`.
pub fn display_list<R>(f: impl FnOnce(&mut Vec<DisplayRasterizer>) -> R) -> R {
    f(&mut DISPLAY.lock().unwrap_or_else(|e| e.into_inner()))
}

/// `gDisplayRasterizers.clear()`.
pub fn display_clear() {
    display_list(|d| d.clear());
}

/// `EEEnumerateDisplayDevices`: every rasterizer that activates, its screens, and their 16-bit (and supported
/// 32-bit) modes of at least 640 x 480 whose three buffers fit the video memory; nothing while one is active.
pub fn ee_gamecpp_enumerate_display_devices() {
    let mut last = EeGamecppVideoMode {
        pixel_format: ee_render::gestate::GEPixelFormatID::kPixelFormatA8R8G8B8 as u32,
        ..EeGamecppVideoMode::default()
    };
    use ee_render::dx7::scrobj::{ee_dx7sc_flag, ee_dx7sc_mode, ee_dx7sc_mode_count, ee_dx7sc_name};
    use ee_render::ge::rastobj::{ee_ge_rast_active, ee_ge_rast_list};
    if !ee_ge_rast_active().is_null() {
        return;
    }
    display_clear();
    for i in 0..ee_ge_rast_list(2, std::ptr::null_mut(), 0) as usize as i64 {
        let rasterizer = ee_ge_rast_list(3, std::ptr::null_mut(), i as usize);
        if super::rast::rast_of(rasterizer, 0).activate() != 0 {
            continue;
        }
        let name = super::rast::rast_of(rasterizer, 0).name();
        let mut screens = Vec::new();
        for j in 0..super::rast::rast_of(rasterizer, 0).screen_count() as i64 {
            let on_screen = super::rast::rast_of(rasterizer, j as u32);
            let dx7 = super::rast::screen_dx7(on_screen.screen_object());
            // SAFETY: the rasterizer's live screen
            let name = super::rast::ustring_bytes(unsafe { ee_dx7sc_name(dx7) });
            let mut screen = DisplayScreen { name, modes: Vec::new(), index: j as u32 };
            let (r, mut memory) = on_screen.total_video_memory();
            let known = r == 0;
            if memory < VIDEO_MEMORY_MINIMUM {
                memory = VIDEO_MEMORY_MINIMUM;
            }
            // SAFETY: the live screen
            let supports_32 = unsafe { ee_dx7sc_flag(dx7, 5) };
            // SAFETY: the live screen
            for k in 0..unsafe { ee_dx7sc_mode_count(dx7) } {
                // SAFETY: one of its modes (a GEVideoMode)
                let mode = unsafe { *(ee_dx7sc_mode(dx7, k) as *const EeGamecppVideoMode) };
                if mode_listed(&mode, &last, mode.bit_count == 32 && supports_32)
                    && mode_fits(&mode, known.then_some(memory))
                {
                    screen.modes.push(DisplayMode { name: mode_name(&mode).into_bytes(), mode, index: k });
                }
                last = mode;
            }
            screens.push(screen);
        }
        display_list(|d| d.push(DisplayRasterizer { name, screens, index: i as u32 }));
        super::rast::rast_of(rasterizer, 0).deactivate();
    }
}

/// The volume, pan and pitch of a sound at a location (falloff 4).
fn parameters(sound: P, location: P) -> [f32; 3] {
    let mut out = [0f32; 3];
    let volume = crate::gamecpp::gameops_direct::so_volume_f(sound, &[], &[]) as f32;
    // the falloff: the graphic sounds' 4 (was EEGameUtilities.cpp's kGraphicSoundFalloff)
    hf(O::FxComputeSound, 0, &[pa(location), ptr(&mut out[0]), ptr(&mut out[1]), ptr(&mut out[2])], &[volume, 4.0]);
    out
}

/// `PlayAnimationSound`: an animation frame's sound at a location started, restarted or updated; the referenced
/// instance now playing (the given one when nothing changes).
pub fn ee_gamecpp_play_animation_sound(
    location: *const c_void,
    graphic: *mut c_void,
    animation: i32,
    node: *mut c_void,
    frame: u32,
    start: bool,
) -> *mut c_void {
    let (loc, go, node) = (location as P, graphic as P, node as P);
    let mut result = node;
    if node != 0 {
        crate::gamecpp::gameops_direct::node_reference(node, &[], &[]);
    }
    let anim = animation as usize;
    let sm = super::globals::get!(gSoundManager) as usize;
    // SAFETY: live `EEGraphicObject*`
    let go_ref = unsafe { &*(go as *const crate::preload_media::EeGameGraphicObject) };
    if start {
        let sound = if frame == go_ref.fields.mSound1Frames[anim] {
            go_ref.mSounds1[anim] as P
        } else if frame != go_ref.fields.mSound2Frames[anim] {
            return result as *mut c_void;
        } else {
            go_ref.mSounds2[anim] as P
        };
        if sound == 0 {
            return result as *mut c_void;
        }
        if super::app_direct::sound_sample(sound)
            == ee_audio::sound::managerobj::ee_sound_manager_node_sample_id(sm, node) as i64
        {
            let [v, pan, pitch] = parameters(sound, loc);
            if ee_audio::sound::managerobj::ee_sound_manager_node_is_looping(sm, node) {
                ee_audio::sound::managerobj::ee_sound_manager_node_set_parameters(sm, node, v, pan, pitch);
                return result as *mut c_void;
            }
            if node != 0 {
                crate::gamecpp::gameops_direct::node_dereference(node, &[], &[]);
            }
            result = crate::gamecpp::gameops_direct::so_play_node(sound, &[], &[v, pan, pitch]) as P;
        } else {
            let finish = !ee_audio::sound::managerobj::ee_sound_manager_node_is_looping(sm, node);
            ee_audio::sound::managerobj::ee_sound_manager_stop_node(sm, node, finish);
            // the reference taken above dropped, as the same-sample branch does
            if node != 0 {
                crate::gamecpp::gameops_direct::node_dereference(node, &[], &[]);
            }
            let [v, pan, pitch] = parameters(sound, loc);
            result = crate::gamecpp::gameops_direct::so_play_node(sound, &[], &[v, pan, pitch]) as P;
        }
    } else if node != 0 {
        let sample = ee_audio::sound::managerobj::ee_sound_manager_node_sample_id(sm, node) as i64;
        let mut sound = go_ref.mSounds1[anim] as P;
        if sound == 0 || sample != super::app_direct::sound_sample(sound) {
            sound = go_ref.mSounds2[anim] as P;
            if sound == 0 || sample != super::app_direct::sound_sample(sound) {
                sound = 0;
            }
        }
        if sound != 0 {
            let [v, pan, pitch] = parameters(sound, loc);
            ee_audio::sound::managerobj::ee_sound_manager_node_set_parameters(sm, node, v, pan, pitch);
        }
    }
    result as *mut c_void
}

/// The camera-space point divided by its depth (1 at depth 0).
pub fn by_depth(p: Ge3DPoint, depth: f32) -> Ge3DPoint {
    let scale = if depth != 0.0 { 1.0 / depth } else { 1.0 };
    Ge3DPoint::new(p.x * scale, p.y * scale, p.z * scale)
}

/// `EEGetCameraPoint`: a world point in camera space, divided by its depth, and the depth.
pub fn ee_gamecpp_camera_point(point: *const c_void, out: *mut c_void, depth: *mut f32) {
    // SAFETY: live frame viewport and caller's GE3DPoint / float pointers
    unsafe {
        let vp = &*super::rast::frame_viewport();
        let camera = vp.camera_inverse.apply_point(*(point as *const Ge3DPoint));
        let (normalized, d) = vp.normalize_camera_point(camera, !super::global_objects::with_pref(|p| p.mB5D6));
        *(out as *mut Ge3DPoint) = by_depth(normalized, d);
        *depth = d;
    }
}

/// `EEOrderAtCursor`: the click confirmation at the ground point under the cursor.
pub fn ee_gamecpp_order_at_cursor(screen: *const c_void, unit: *mut c_void) {
    let mut point = Ge3DPoint::new(0.0, 0.0, 0.0);
    let mut tile: P = 0;
    ee_gamecpp_point_unit_or_tile(
        screen,
        &mut tile as *mut P as *mut *mut c_void,
        core::ptr::from_mut(&mut point).cast::<c_void>(),
        true,
    );
    ee_gamecpp_make_click_effect(core::ptr::from_ref(&point).cast::<c_void>(), unit);
}

/// `EEMakeCalamityEffect`: the local-only click confirmation on a unit or on the ground.
pub fn ee_gamecpp_make_click_effect(location: *const c_void, unit: *mut c_void) {
    // SAFETY: the caller's GE3DPoint
    let mut at = unsafe { *(location as *const Ge3DPoint) };
    let u = unit as P;
    let graphic = if u == 0 {
        let graphic = crate::gamecpp::gameops_direct::gfx_effect_get(0, &[EFFECT_CLICK_NO_UNIT], &[]) as usize;
        at.z = crate::gamecpp::gameops_direct::mesh_z_f(0, &[], &[at.x, at.y]) as f32;
        graphic
    } else {
        let graphic = crate::gamecpp::gameops_direct::gfx_effect_get(0, &[EFFECT_CLICK_UNIT], &[]) as usize;
        if crate::gamecpp::gameops_direct::un_tile_node(u, &[], &[]) as usize != 0 {
            crate::gamecpp::gameops_direct::un_position(crate::gamecpp::records::complex_of(u), &[ptr(&mut at)], &[]);
        } else {
            crate::gamecpp::gameops_direct::un_position(u, &[ptr(&mut at)], &[]);
        }
        graphic
    };
    let mut handle: u32 = 0;
    crate::gamecpp::gameops_direct::eff_at(u, &[ptr(&mut at), pa(graphic), ptr(&mut handle), 0], &[]);
    let flare = crate::gamecpp::gameops_direct::eff_get(0, &[handle as i64], &[]) as usize;
    // SAFETY: the live effect's record (`EEEffect::mRecord`, its first member)
    let record = unsafe { *(flare as *const *mut _) };
    let local = crate::gamecpp::records::world_current_player(crate::gamecpp::records::g_world());
    // SAFETY: the world's live current player
    let id = crate::gamecpp::records::pl_rts_mut(local).mPlayerID;
    super::fx_world::ee_gamecpp_fw_set_local(record, id as i32);
}

/// `gWorld.mMap`.
fn world_map() -> *mut c_void {
    crate::gamecpp::records::g_rts().mMap.cast()
}

/// `EEGetFirstSelectedUnit`: the local player's first selected unit; false when nothing is selected.
pub fn ee_gamecpp_first_selected_unit(out: *mut *mut c_void) -> bool {
    let group = crate::gamecpp::pobj(crate::gamecpp::records::world_current_player(crate::gamecpp::records::g_world()))
        .mSelectedGroup
        .raw();
    if crate::gamecpp::sim_calls::group_len(group) == 0 {
        return false;
    }
    // SAFETY: the caller's out pointer
    unsafe { *out = hp(O::FxGroupUnit, group, &[0]) as *mut c_void };
    true
}

/// `EEPointUnitOrTileXY`: the tile under a screen point (the visible tile picked first); false when only the plain
/// map lookup hit.
pub fn ee_gamecpp_point_tile_xy(
    screen: *const c_void,
    tile: *mut *mut c_void,
    x: *mut i32,
    y: *mut i32,
    flag: bool,
) -> bool {
    let picked = super::map_more::ee_gamecpp_mx_pick_tile(world_map(), screen.cast(), x, y, flag) as P;
    // SAFETY: the caller's out pointer
    unsafe { *tile = picked as *mut c_void };
    if picked != 0 {
        return true;
    }
    // SAFETY: as above
    unsafe { *tile = super::map::ee_gamecpp_map_tile_at(world_map(), screen.cast(), x, y) };
    false
}

/// `EEPointUnitOrTile`: the ground point under a screen point; without a pick the tile centre at terrain height,
/// and false.
pub fn ee_gamecpp_point_unit_or_tile(
    screen: *const c_void,
    tile: *mut *mut c_void,
    out: *mut c_void,
    flag: bool,
) -> bool {
    let at = super::map_more::ee_gamecpp_mx_location_at(world_map(), screen.cast(), out.cast(), flag) as P;
    // SAFETY: the caller's out pointers
    unsafe { *tile = at as *mut c_void };
    if at != 0 {
        return true;
    }
    let (mut x, mut y): (i32, i32) = (0, 0);
    let t = super::map::ee_gamecpp_map_tile_at(world_map(), screen.cast(), &mut x, &mut y) as P;
    // SAFETY: as above
    unsafe {
        *tile = t as *mut c_void;
        let p = &mut *(out as *mut Ge3DPoint);
        p.x = x as f32 + 0.5;
        p.y = y as f32 + 0.5;
        p.z = crate::gamecpp::gameops_direct::mesh_z_f(0, &[], &[p.x, p.y]) as f32;
    }
    false
}

/// `EEExitGame`: a client removes itself (the server lost) or tells the server; the server posts the removal of
/// every player when the game is open, running or paused.
pub fn ee_gamecpp_exit_game() {
    if super::net::global().is_client() {
        if ee_net::net::ffi_client::ee_net_cl_connection(super::net::global().client) != 0 {
            if super::session_objs::with_client_tail(super::globals::get!(gCommunications) as P, |t| t.mIsServerLost) {
                let me = crate::gamecpp::records::world(crate::gamecpp::records::g_world()).mCurrentPlayer;
                super::session_objs::remove_player(me as u8, false, false, true);
            } else {
                let val: u32 = 1;
                let msg = crate::lle::nemsg::make_fixed(36, &val, 1) as *mut c_void;
                super::net::global().local_input(msg, 0xff);
            }
        }
    } else {
        let state = super::net::global().sv_get(ee_net::net::ffi_server::EeNetSvGet::GameState) as i64;
        if state == SERVER_OPEN || state == SERVER_RUNNING || state == SERVER_PAUSED {
            let action = super::app_direct::remove_player_action(0xfe, true);
            h(O::EntryPostAction, action, &[]);
            h(O::EntryDereferenceAction, action, &[]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn mode(width: u32, height: u32, bit_count: u32) -> EeGamecppVideoMode {
        EeGamecppVideoMode { width, height, bit_count, ..EeGamecppVideoMode::default() }
    }

    #[test]
    fn the_listed_modes_are_the_cpps() {
        let none = EeGamecppVideoMode::default();
        assert!(mode_listed(&mode(640, 480, 16), &none, false));
        assert!(!mode_listed(&mode(640, 480, 32), &none, false));
        assert!(mode_listed(&mode(640, 480, 32), &none, true));
        assert!(!mode_listed(&mode(320, 240, 16), &none, false));
        assert!(!mode_listed(&mode(800, 600, 16), &mode(800, 600, 16), false));
        assert!(mode_fits(&mode(800, 600, 16), Some(VIDEO_MEMORY_MINIMUM)));
        assert!(!mode_fits(&mode(1600, 1200, 32), Some(VIDEO_MEMORY_MINIMUM)));
        assert!(mode_fits(&mode(1600, 1200, 32), None));
        assert_eq!(mode_name(&mode(1024, 768, 32)), "1024 x 768 x 32 Bit");
        assert_eq!(std::mem::size_of::<EeGamecppVideoMode>(), 5 * std::mem::size_of::<u32>());
    }

    #[test]
    fn the_report_and_the_depth_scale() {
        assert_eq!(checksum_verdict(true, true), b" (checksum OK)");
        assert_eq!(checksum_verdict(false, true), b" (wrong checksum, see error log)");
        assert_eq!(by_depth(Ge3DPoint::new(2.0, 4.0, 8.0), 2.0), Ge3DPoint::new(1.0, 2.0, 4.0));
        assert_eq!(by_depth(Ge3DPoint::new(2.0, 4.0, 8.0), 0.0), Ge3DPoint::new(2.0, 4.0, 8.0));
        assert_eq!(c_string(b"a\0b").as_bytes(), b"a");
    }
}
