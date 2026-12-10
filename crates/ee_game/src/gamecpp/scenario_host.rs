//! `EEScenarioManager.cpp` host functions answered directly in Rust (sim round 2).
#![allow(clippy::unnecessary_cast, clippy::not_unsafe_ptr_arg_deref, clippy::missing_safety_doc)]

use core::cell::RefCell;
use core::ffi::{c_char, c_void, CStr};
use core::ptr::{addr_of, null_mut};

use ee_audio::sound::managerobj::{ee_sound_manager_set_latency, ee_sound_manager_stop_all_one_shots};
use ee_base::fs::path_obj::EeFsPath;
use ee_base::fs::spec::{EeFsSpec, EeFsString};
use ee_base::math::types::Ge3DPoint;
use ee_base::ustring::EeUWideStringObj;
use ee_render::ge::smallobj::ee_ge_win_size;
use ee_sim::scenario::cinematic::*;
use ee_sim::scenario::elements::ee_scenario_message_clone;
use ee_sim::scenario::entry::{
    EE_SCENARIO_EN_CAMPAIGN_PREFIX, EE_SCENARIO_EN_CAPTURE_SEED, EE_SCENARIO_EN_DATA_FIND, EE_SCENARIO_EN_MANAGER,
    EE_SCENARIO_EN_SAVE_VERSION, EE_SCENARIO_EN_STRING_APPEND_TEXT, EE_SCENARIO_EN_STRING_ASSIGN,
    EE_SCENARIO_EN_STRING_SET_TEXT, EE_SCENARIO_EN_STRING_TEXT, EE_SCENARIO_EN_UNIT_BY_ID, EE_SCENARIO_EN_VERIFY,
};
use ee_sim::scenario::manager_compose::*;
use ee_sim::scenario::round::*;
use ee_sim::scenario::sm_capture::*;
use ee_sim::scenario::text::*;
use ee_sim::scenario::world_route::ee_scenario_f32_bits;

use crate::app::camera::{EeAppCameraMove, EE_APP_CAMERA_NO_UNIT};
use crate::gamecpp::app_direct;
use crate::gamecpp::camera_io;
use crate::gamecpp::global_objects as gobj;
use crate::gamecpp::globals as g;
use crate::gamecpp::persistent::Pf;
use crate::gamecpp::records::{g_fields, g_physics_saved, g_player, g_rts, g_world, rts};
use crate::gamecpp::{wstr, P};
use crate::physics::{ee_physics_out_of_synch_checksum, EePhysicsObject};
use crate::rts::mouse::EeRtsMouseFields;

/// cbindgen:ignore
#[cfg(not(test))]
mod sys {

    pub(crate) use crate::gamecpp::app_direct_ops::ee_units_uu_host_tiles_set;
    pub(crate) use crate::screens::ui_objects_ffi::ee_screens_ui_post;
    pub(crate) use ee_sim::astar::area_ops::area_get_tiles;
    pub(crate) use ee_sim::scenario::entry::game::ee_scenario_en_area_tiles;
    pub(crate) use ee_sim::scenario::entry::game::ee_scenario_en_effect_expand_tokens;
    pub(crate) use ee_sim::scenario::entry::game::ee_scenario_en_manager_save;
    pub(crate) use ee_sim::scenario::sm_capture_game::ee_scenario_cap_players;
    pub(crate) use ee_sim::units::goal_calls::new_load as goal_new_load;
    pub(crate) use ee_sim::units::goals::ee_units_unit_queue_goal;
    pub(crate) use ee_sim::units::group_host::ee_units_group_contains;
    pub(crate) use ee_sim::units::player_rest::game::ee_units_player_rest;
    pub(crate) use ee_sim::units::player_save_members::ee_units_statistics_file;
    pub(crate) use ee_sim::units::upgrade_media::acknowledge_sound as ee_units_upgrade_acknowledge_sound;
    pub(crate) use ee_sim::units::uu_body::game::ee_units_ub_body;
}

#[inline]
fn ptr<T>(h: usize) -> *mut T {
    core::ptr::with_exposed_provenance_mut(h)
}

pub(crate) fn camera_move_to(
    unit_a: usize,
    loc_a: Ge3DPoint,
    flag_a: bool,
    duration: f32,
    unit_b: usize,
    loc_b: Ge3DPoint,
    flag_b: bool,
    zoom: f32,
    yaw: f32,
    pitch: f32,
) {
    #[cfg(not(test))]
    {
        let id = |u: usize| -> u32 {
            if u == 0 {
                EE_APP_CAMERA_NO_UNIT
            } else {
                exec_sc(ScCmd::UnitHandleId(u)) as u32
            }
        };
        let m = EeAppCameraMove {
            unit_a: id(unit_a),
            location_a: loc_a,
            flag_a,
            duration,
            unit_b: id(unit_b),
            location_b: loc_b,
            flag_b,
            zoom,
            turn_yaw: yaw,
            turn_pitch: pitch,
        };
        camera_io::move_to(&m);
    }
    #[cfg(test)]
    let _ = (unit_a, loc_a, flag_a, duration, unit_b, loc_b, flag_b, zoom, yaw, pitch);
}

pub(crate) fn graphics_post(msg: u32, value: usize) {
    let gfx = g::get!(gGraphics) as usize;
    if gfx != 0 {
        crate::rts::graphics::post_direct(gfx, msg, (value, 0));
    }
}

fn round_start_ptr() -> *mut Ge3DPoint {
    static ROUND_START: std::sync::OnceLock<usize> = std::sync::OnceLock::new();
    let addr = *ROUND_START.get_or_init(|| Box::into_raw(Box::new(Ge3DPoint { x: 0.0, y: 0.0, z: 0.0 })) as usize);
    core::ptr::with_exposed_provenance_mut(addr)
}

enum ScCmd<'a> {
    #[cfg(not(test))]
    UnitHandleId(usize),
    WinSize(usize, bool),
    FreeUWide(&'a mut EeUWideStringObj),
    MouseClamp(&'a mut ee_base::records::Ge2DPoint, &'a ee_base::records::GeRectangle),
    #[cfg(not(test))]
    PostDialog(&'a ee_sim::scenario::elements::EESMDialogMessage),
    #[cfg(not(test))]
    CampaignVecPush(usize, *const c_void),
    #[cfg(not(test))]
    CapPlayers(i32, bool, i32, Option<&'a [i32]>, u32),
    FileWrite(*mut c_void, *const c_char),
    FileEof(*mut c_void),
    FileGets(*mut c_void, &'a mut Vec<u8>),
    SnprintfId(&'a [u8], i32, *const c_char, &'a mut Vec<u8>),
    SnprintfTexts(&'a [u8], *const c_char, *const c_char, &'a mut Vec<u8>),
    CStrExtend(*const c_char, &'a mut Vec<u8>),
}

fn exec_sc(cmd: ScCmd<'_>) -> i64 {
    // SAFETY: live mouse/dialog/campaign/FILE/C-string buffers passed by scenario host callbacks
    unsafe {
        match cmd {
            #[cfg(not(test))]
            ScCmd::UnitHandleId(u) => {
                crate::rts::units::ee_rts_unit_handle_id(ee_sim::units::rec::rts(u as u64)) as i64
            }
            ScCmd::WinSize(win, height) => ee_ge_win_size(super::cppobj_plain(win), height) as i64,
            ScCmd::FreeUWide(s) => {
                s.free();
                0
            }
            ScCmd::MouseClamp(pos, bounds) => {
                ee_render::gfx::ffi::ee_gfx_mouse_clamp(pos, bounds);
                0
            }
            #[cfg(not(test))]
            ScCmd::PostDialog(msg) => {
                let cloned = ee_scenario_message_clone(msg) as usize;
                sys::ee_screens_ui_post(
                    g::get!(gUserInterface).cast(),
                    0x422,
                    core::ptr::without_provenance_mut(cloned),
                    null_mut(),
                );
                0
            }
            #[cfg(not(test))]
            ScCmd::CampaignVecPush(p, text) => {
                crate::campaign_host::ee_campaign_vec_op(3, p, text.cast());
                0
            }
            #[cfg(not(test))]
            ScCmd::CapPlayers(kind, single, result, players, seed) => {
                let listed = players.is_some();
                let v: Vec<i32> = players.map(|s| s.to_vec()).unwrap_or_default();
                let hdr: [*const i32; 3] = [v.as_ptr(), v.as_ptr().add(v.len()), v.as_ptr().add(v.capacity())];
                sys::ee_scenario_cap_players(
                    kind,
                    single,
                    result,
                    if listed { hdr.as_ptr().cast() } else { core::ptr::null() },
                    seed,
                );
                0
            }
            ScCmd::FileWrite(file, text) => i64::from(libc::fprintf(file.cast(), c"%s".as_ptr(), text) >= 0),
            ScCmd::FileEof(file) => i64::from(libc::feof(file.cast()) != 0),
            ScCmd::FileGets(file, out) => TEXT_BUF.with(|b| {
                let mut buf = b.borrow_mut();
                let p = libc::fgets(buf.as_mut_ptr(), 0x200, file.cast());
                if p.is_null() {
                    0
                } else {
                    out.extend_from_slice(CStr::from_ptr(p).to_bytes());
                    1
                }
            }),
            ScCmd::SnprintfId(fmt, value, text, out) => {
                let mut buf = vec![0u8; 2048];
                libc::snprintf(buf.as_mut_ptr().cast(), buf.len(), fmt.as_ptr().cast(), value, text);
                *out = buf;
                0
            }
            ScCmd::SnprintfTexts(fmt, t1, t2, out) => {
                let mut buf = vec![0u8; 2048];
                libc::snprintf(buf.as_mut_ptr().cast(), buf.len(), fmt.as_ptr().cast(), t1, t2);
                *out = buf;
                0
            }
            ScCmd::CStrExtend(p, out) => {
                out.extend_from_slice(CStr::from_ptr(p).to_bytes());
                0
            }
        }
    }
}

/// cbindgen:ignore
pub(crate) fn round_op(
    op: u32,
    a: i64,
    b: i64,
    _time: f32,
    msg: Option<&ee_sim::scenario::elements::EESMDialogMessage>,
) -> i64 {
    match op {
        EE_SCENARIO_ROUND_TICK_SECONDS => ee_scenario_f32_bits(g_physics_saved().mTickSeconds),
        EE_SCENARIO_ROUND_DIALOG_PAUSED => {
            (!g::have!(gCommunications)
                || crate::gamecpp::net::global().get(ee_net::net::ffi_comms::EeNetCommsField::IsGamePaused) != 0)
                as i64
        }
        EE_SCENARIO_ROUND_LINE_START => {
            let s = g_rts().mLine.start;
            ((s.x.to_bits() as u64) | ((s.y.to_bits() as u64) << 32)) as i64
        }
        EE_SCENARIO_ROUND_SIDE_SCROLL_SPEED => ee_scenario_f32_bits(gobj::with_pref(|p| p.mSideScrollSpeed)),
        EE_SCENARIO_ROUND_CAMERA_SET_START => {
            let p = round_start_ptr();
            let mut s = g_rts().mLine.start;
            s.x = f32::from_bits(a as u32);
            s.y = f32::from_bits(b as u32);
            *crate::gamecpp::records::at_head_mut::<Ge3DPoint>(p as P, 0) = s;
            #[cfg(not(test))]
            camera_io::set_location(p, false, true);
            0
        }
        EE_SCENARIO_ROUND_LETTERBOX => ee_scenario_f32_bits(g::get!(gF4BE374)),
        EE_SCENARIO_ROUND_LATENCY => {
            let sm = g::get!(gSoundManager) as usize;
            ee_sound_manager_set_latency(sm, a as i32 as u32);
            0
        }
        EE_SCENARIO_ROUND_POST_HIDE => {
            super::ui_post(0x432, 0);
            0
        }
        EE_SCENARIO_ROUND_STOP_SOUNDS => {
            let sm = g::get!(gSoundManager) as usize;
            ee_sound_manager_stop_all_one_shots(sm);
            0
        }
        EE_SCENARIO_ROUND_LETTERBOX_OUT => {
            graphics_post(0x509, 3000);
            0
        }
        EE_SCENARIO_ROUND_LETTERBOX_IN => {
            graphics_post(0x508, 3000);
            0
        }
        EE_SCENARIO_ROUND_FADE_IN => {
            graphics_post(0x506, 0);
            0
        }
        EE_SCENARIO_ROUND_SAVE_GAME_SPEED => {
            let s = g_rts().mGameSpeed;
            g_fields().mSavedGameSpeed = s;
            ee_scenario_f32_bits(s)
        }
        EE_SCENARIO_ROUND_RESTORE_GAME_SPEED => {
            app_direct::set_game_speed(g_world(), g_fields().mSavedGameSpeed);
            0
        }
        EE_SCENARIO_ROUND_CLOSE_MAIN_FORM => {
            #[cfg(not(test))]
            super::ui_post(0x419, crate::screens::ui_objects::main_game_form() as usize);
            0
        }
        EE_SCENARIO_ROUND_FORM_UI_STATE => {
            #[cfg(not(test))]
            crate::screens::main_form_ffi::set_ui_state_of(
                crate::screens::ui_objects::main_game_form(),
                a as u32 as i64,
            );
            0
        }
        EE_SCENARIO_ROUND_FORM_CURSOR_LOCK => {
            let locked = a != 0;
            if let Some(rec) = crate::screens::main_form_fields::record(crate::screens::ui_objects::main_game_form()) {
                crate::gamecpp::records::at_head_mut::<crate::screens::main_form_fields::EeScreensMainFormFields>(
                    rec as P, 0,
                )
                .mIsCursorLocked = locked;
            }
            locked as i64
        }
        EE_SCENARIO_ROUND_MOUSE_POINTER => {
            let mouse = crate::gamecpp::records::at_head_mut::<EeRtsMouseFields>(g::get!(gMouse) as P, 0);
            mouse.mPointer = a as i32;
            mouse.mPointer as i64
        }
        EE_SCENARIO_ROUND_MOUSE_CENTER => {
            let win = g::get!(gGameWindow) as usize;
            let x = (exec_sc(ScCmd::WinSize(win, false)) / 2) as f32;
            let y = (exec_sc(ScCmd::WinSize(win, true)) / 2) as f32;
            let mouse = crate::gamecpp::records::at_head_mut::<EeRtsMouseFields>(g::get!(gMouse) as P, 0);
            mouse.mPosition = ee_base::records::Ge2DPoint { x, y };
            let bounds = mouse.mBounds;
            exec_sc(ScCmd::MouseClamp(&mut mouse.mPosition, &bounds));
            0
        }
        EE_SCENARIO_ROUND_POST_DIALOG => {
            #[cfg(not(test))]
            if let Some(msg) = msg {
                exec_sc(ScCmd::PostDialog(msg));
            }
            0
        }
        EE_SCENARIO_ROUND_MESSAGE_MOVE_TO | EE_SCENARIO_ROUND_MESSAGE_MOVE_TO_FACING => {
            if let Some(msg) = msg {
                #[allow(clippy::unnecessary_cast)]
                let u = ee_sim::world::game_hooks::world_unit(msg.mFields.mUnitID as u32) as usize;
                let off = Ge3DPoint { x: -10000.0, y: 0.0, z: 0.0 };
                let (ub, yaw) =
                    if op == EE_SCENARIO_ROUND_MESSAGE_MOVE_TO_FACING { (u, 3.1415927f32) } else { (0, 0.0f32) };
                camera_move_to(u, off, true, msg.mFields.mScrollSpeed as f32, ub, off, false, 0.1, yaw, 0.0);
            }
            0
        }
        EE_SCENARIO_ROUND_MEDIA_UNLOAD => {
            #[cfg(not(test))]
            {
                let pl = g_player(a as u32 as usize);
                ee_sim::units::host_fwd::player_class_media(
                    pl as u64,
                    b as i32,
                    ee_sim::units::upgrade_media::EE_UNITS_UPGRADE_MEDIA_UNLOAD,
                );
            }
            0
        }
        EE_SCENARIO_ROUND_MEDIA_TRACE => 0,
        _ => 0,
    }
}

thread_local! {
    static TEXT_BUF: RefCell<[c_char; 0x200]> = const { RefCell::new([0; 0x200]) };
    static TEXT_FMT: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
    static TEXT_MSG: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
}

/// cbindgen:ignore
pub(crate) fn text_op(file_handle: u64, op: u32, value: i32, text: &CStr, text2: &CStr, out: &mut Vec<u8>) -> bool {
    let file = if file_handle == 0 {
        null_mut()
    } else {
        crate::gamecpp::records::at_head_mut::<EeFsSpec>(file_handle as P, 0).stream
    };
    match op {
        EE_SCENARIO_TEXT_OP_PLAYER_NAME => {
            let pl = g_player(value as u32 as usize);
            if pl == 0 {
                false
            } else {
                out.extend_from_slice(
                    crate::gamecpp::records::at_head_mut::<ee_sim::units::player_objects::EeUnitsPlayerNames>(
                        ee_sim::units::player_objects::names_of(pl as u64) as P,
                        0,
                    )
                    .mName
                    .bytes(),
                );
                true
            }
        }
        EE_SCENARIO_TEXT_OP_SET_PLAYER_NAME => {
            let pl = g_player(value as u32 as usize);
            crate::gamecpp::records::at_head_mut::<ee_sim::units::player_objects::EeUnitsPlayerNames>(
                ee_sim::units::player_objects::names_of(pl as u64) as P,
                0,
            )
            .mName
            .assign_bytes(text.to_bytes());
            false
        }
        EE_SCENARIO_TEXT_OP_WRITE => exec_sc(ScCmd::FileWrite(file, text.as_ptr())) != 0,
        EE_SCENARIO_TEXT_OP_EOF => exec_sc(ScCmd::FileEof(file)) != 0,
        EE_SCENARIO_TEXT_OP_READ => exec_sc(ScCmd::FileGets(file, out)) != 0,
        EE_SCENARIO_TEXT_OP_ERROR_FORMAT => {
            let mut s = EeUWideStringObj::new();
            wstr::resource(core::ptr::from_mut(&mut s) as P, value as u32 as i64);
            let mut v = s.bytes().to_vec();
            v.push(0);
            exec_sc(ScCmd::FreeUWide(&mut s));
            TEXT_FMT.with(|f| *f.borrow_mut() = v);
            false
        }
        EE_SCENARIO_TEXT_OP_ERROR_PRINT_ID => {
            TEXT_FMT.with(|f| {
                let fmt = f.borrow();
                if fmt.is_empty() {
                    return;
                }
                let mut buf = Vec::new();
                exec_sc(ScCmd::SnprintfId(&fmt, value, text.as_ptr(), &mut buf));
                TEXT_MSG.with(|m| *m.borrow_mut() = buf);
            });
            false
        }
        EE_SCENARIO_TEXT_OP_ERROR_PRINT_TEXTS => {
            TEXT_FMT.with(|f| {
                let fmt = f.borrow();
                if fmt.is_empty() {
                    return;
                }
                let mut buf = Vec::new();
                exec_sc(ScCmd::SnprintfTexts(&fmt, text.as_ptr(), text2.as_ptr(), &mut buf));
                TEXT_MSG.with(|m| *m.borrow_mut() = buf);
            });
            false
        }
        EE_SCENARIO_TEXT_OP_ERROR_PUSH => {
            TEXT_MSG.with(|msg| {
                let b = msg.borrow();
                let p = if b.is_empty() { c"".as_ptr() } else { b.as_ptr().cast() };
                exec_sc(ScCmd::CStrExtend(p, out));
            });
            false
        }
        _ => false,
    }
}

/// cbindgen:ignore
pub(crate) fn host_tiles(_: u32, _: i32, _: i32, _: i32, _: &mut ee_sim::scenario::host::EeScenarioTiles) {}

/// cbindgen:ignore
pub(crate) fn stream_io(file: u64, io: ee_sim::scenario::entry::EeScenarioStreamIo<'_>) -> i32 {
    use ee_sim::scenario::entry::EeScenarioStreamIo as Io;
    let pf = Pf(file as usize);
    match io {
        Io::ReadU32(v) => pf.read_ulong(v) as i32,
        Io::ReadI32(v) => pf.read_long(v) as i32,
        Io::ReadF32(v) => pf.read_f32(v) as i32,
        Io::ReadBool(v) => pf.read_bool(v) as i32,
        Io::WriteU32(v) => pf.write_ulong(v) as i32,
        Io::WriteI32(v) => pf.write_long(v) as i32,
        Io::WriteF32(v) => pf.write_f32(v) as i32,
        Io::WriteBool(v) => pf.write_bool(v) as i32,
        Io::LoadString(s) => {
            #[cfg(not(test))]
            {
                super::uwide_file_io(s.rec.cast(), file as usize, false)
            }
            #[cfg(test)]
            {
                let _ = s;
                0
            }
        }
        Io::SaveString(s) => {
            #[cfg(not(test))]
            {
                super::uwide_file_io(s.rec.cast(), file as usize, true)
            }
            #[cfg(test)]
            {
                let _ = s;
                0
            }
        }
        Io::LoadingScenario => crate::gamecpp::persist_save::ee_gamecpp_loading_scenario() as i32,
    }
}

/// cbindgen:ignore
pub(crate) fn entry(op: u32, p: u64, a: i64, io: ee_sim::scenario::entry::EeScenarioEntryIo<'_>) -> i64 {
    use ee_sim::scenario::entry::EeScenarioEntryIo as Io;
    let p = p as usize;
    match op {
        EE_SCENARIO_EN_MANAGER => g_fields().mScenarioManager as usize as i64,
        EE_SCENARIO_EN_SAVE_VERSION => {
            ((gobj::kSaveGameMajorVersion as i64) << 32) | (gobj::kSaveGameMinorVersion as i64)
        }
        EE_SCENARIO_EN_UNIT_BY_ID => ee_sim::world::game_hooks::world_unit(a as u32) as usize as i64,
        EE_SCENARIO_EN_STRING_TEXT => {
            if let Io::OutBytes(out) = io {
                out.extend_from_slice(wstr::obj(p).bytes());
            }
            0
        }
        EE_SCENARIO_EN_STRING_SET_TEXT => {
            if let Io::Bytes(bytes) = io {
                wstr::assign(p, bytes);
            }
            0
        }
        EE_SCENARIO_EN_STRING_ASSIGN => {
            wstr::assign_from(p, a as usize);
            0
        }
        EE_SCENARIO_EN_CAPTURE_SEED => capture(EE_SCENARIO_CAP_SEED, 0, 0, 0),
        EE_SCENARIO_EN_DATA_FIND => {
            let bytes = match io {
                Io::Bytes(b) => b,
                _ => &[],
            };
            let mut s = EeFsString::from_bytes(bytes);
            let path = crate::gamecpp::records::at_head_mut::<EeFsPath>(
                super::cppobj_counted::<EeFsPath>(g::get!(gDataPath) as usize) as usize,
                0,
            );
            let r = path.has_file(&s) as i64;
            wstr::free_fs_str(&mut s);
            r
        }
        EE_SCENARIO_EN_CAMPAIGN_PREFIX => {
            if let Io::OutBytes(out) = io {
                out.extend_from_slice(&wstr::narrow::bytes(addr_of!(gobj::gU52A280) as usize));
            }
            0
        }
        EE_SCENARIO_EN_STRING_APPEND_TEXT => {
            if let Io::Bytes(bytes) = io {
                wstr::append(p, bytes);
            }
            0
        }
        EE_SCENARIO_EN_VERIFY => {
            #[cfg(not(test))]
            if let Io::Verify { file, line, expr } = io {
                ee_base::error::verify_bytes(file, line, expr);
            }
            0
        }
        ee_sim::scenario::entry::EE_SCENARIO_EN_TILES_ASSIGN => {
            #[cfg(not(test))]
            if let Io::Tiles(slice) = io {
                sys::ee_units_uu_host_tiles_set(p as u64, slice);
            }
            0
        }
        ee_sim::scenario::entry::EE_SCENARIO_EN_STRINGS_PUSH_TEXT => {
            #[cfg(not(test))]
            if let Io::Bytes(bytes) = io {
                let c = std::ffi::CStr::from_bytes_until_nul(bytes)
                    .map(|s| s.to_bytes_with_nul().to_vec())
                    .unwrap_or_else(|_| {
                        let mut v = bytes.to_vec();
                        v.push(0);
                        v
                    });
                exec_sc(ScCmd::CampaignVecPush(p, c.as_ptr().cast()));
            }
            0
        }
        _ => 0,
    }
}

/// cbindgen:ignore
pub(crate) fn capture(op: u32, p: u64, a: i64, b: i64) -> i64 {
    let p = p as usize;
    unsafe {
        match op {
            EE_SCENARIO_CAP_SEED => {
                let ph = g::get!(gPhysics) as *const EePhysicsObject;
                if ph.is_null() {
                    0
                } else {
                    (*ph).random[0] as i64
                }
            }
            EE_SCENARIO_CAP_LAST_SUM => {
                let ph = g::get!(gPhysics) as *const EePhysicsObject;
                (*ph).members.mLastOutOfSynchChecksum as i64
            }
            EE_SCENARIO_CAP_SUM => ee_physics_out_of_synch_checksum(g::get!(gPhysics), false, a as u32) as i64,
            EE_SCENARIO_CAP_SET_LAST_SUM => {
                let ph = g::get!(gPhysics) as *mut EePhysicsObject;
                (*ph).members.mLastOutOfSynchChecksum = a as u32;
                (*ph).members.mLastOutOfSynchChecksum as i64
            }
            EE_SCENARIO_CAP_FIRST_UNIT => {
                let list = (g_world() + core::mem::offset_of!(gobj::WorldM, mUnits)) as *const usize;
                *list as i64
            }
            EE_SCENARIO_CAP_NEXT_UNIT => crate::gamecpp::records::unit_tile_next(p) as i64,
            EE_SCENARIO_CAP_PLAYER_CIV_AVAILABLE => {
                let civ = crate::civilization::fields(ee_sim::units::player_objects::civilization_of(p as u64) as P);
                civ.mAvailablePoints as i64
            }
            EE_SCENARIO_CAP_PLAYER_CIV_MAX => {
                let civ = crate::civilization::fields(ee_sim::units::player_objects::civilization_of(p as u64) as P);
                civ.mMaxPoints as i64
            }
            EE_SCENARIO_CAP_QUEUE_LEN => {
                #[cfg(not(test))]
                {
                    let t = ee_sim::world::view::WorldRead::begin();
                    let q = ee_sim::world::view::UnitView::of(&t, p as u64)
                        .and_then(|u| u.goal_queues().get(a as usize).copied())
                        .unwrap_or(0);
                    (*(core::ptr::with_exposed_provenance::<ee_sim::units::goals::EeUnitsGoalQueue>(q as usize))).len()
                        as i64
                }
                #[cfg(test)]
                0
            }
            EE_SCENARIO_CAP_QUEUE_GOAL => {
                #[cfg(not(test))]
                {
                    let t = ee_sim::world::view::WorldRead::begin();
                    let q = ee_sim::world::view::UnitView::of(&t, p as u64)
                        .and_then(|u| u.goal_queues().get(a as usize).copied())
                        .unwrap_or(0);
                    (*(core::ptr::with_exposed_provenance::<ee_sim::units::goals::EeUnitsGoalQueue>(q as usize)))
                        .goal(b as usize)
                        .unwrap_or(0) as i64
                }
                #[cfg(test)]
                0
            }
            EE_SCENARIO_CAP_SAVE_MANAGER => {
                #[cfg(not(test))]
                {
                    sys::ee_scenario_en_manager_save(
                        ptr::<c_void>(p),
                        core::ptr::with_exposed_provenance_mut::<c_void>(a as usize),
                        (b >> 32) as u32,
                        b as u32,
                    ) as i64
                }
                #[cfg(test)]
                0
            }
            EE_SCENARIO_CAP_SAVE_GROUPS => {
                #[cfg(not(test))]
                {
                    crate::sim_world::with_world_mut(|w| {
                        w.player_by_handle_mut(p as u64).map_or(0, |pl| {
                            sys::ee_units_statistics_file(
                                &mut pl.statistics,
                                &mut pl.stats_store,
                                ee_sim::units::player_save::SaveCtx(a as usize),
                                true,
                            )
                        })
                    }) as i64
                }
                #[cfg(test)]
                0
            }
            EE_SCENARIO_CAP_FILE_NEW => {
                crate::gamecpp::persistent::MemFile::from_state(ptr::<c_void>(p), false).into_raw() as i64
            }
            EE_SCENARIO_CAP_FILE_FREE => {
                crate::gamecpp::persistent::MemFile::free(p as P);
                0
            }
            EE_SCENARIO_CAP_BEHAVIORS => {
                ee_data::tables::ee_data_list_count(ee_data::tables::EeDataList::UnitBehaviors) as i64
            }
            EE_SCENARIO_CAP_BEHAVIOR_AT => {
                ee_data::tables::ee_data_list_get(ee_data::tables::EeDataList::UnitBehaviors, a as usize) as usize
                    as i64
            }
            EE_SCENARIO_CAP_LONGS => {
                let ptrs = core::ptr::with_exposed_provenance::<*const i32>(p);
                let (begin, end) = (*ptrs, *ptrs.add(1));
                if begin.is_null() || end <= begin {
                    0
                } else {
                    end.offset_from(begin) as i64
                }
            }
            EE_SCENARIO_CAP_LONGS_AT => {
                let begin = *core::ptr::with_exposed_provenance::<*const i32>(p);
                *begin.add(a as usize) as i64
            }
            _ => 0,
        }
    }
}

/// cbindgen:ignore
pub(crate) fn capture_f(op: u32) -> f64 {
    match op {
        EE_SCENARIO_CAP_TIME_OF_DAY => g_fields().mTimeOfDay as f64,
        _ => 0.0,
    }
}

/// Reads a unit's display name bytes for scenario capture (`EE_SCENARIO_CAP_UNIT_NAME`).
pub(crate) fn cap_unit_name(p: u64) -> Vec<u8> {
    let stats = ee_sim::ids::StatsHandle::opt_u64(crate::gamecpp::records::un(p as P).mStats);
    ee_sim::world::unit_class_upgrade::with_upgrade(stats, |u| u.name().bytes_vec()).unwrap_or_default()
}

thread_local! {
    static LIST_TEXT: RefCell<Option<EeUWideStringObj>> = const { RefCell::new(None) };
}

/// cbindgen:ignore
pub(crate) fn list_op(op: u32, list: u32, index: usize) -> *mut c_void {
    use ee_sim::scenario::lists::{EE_SCENARIO_LIST_OP_MEDIA, EE_SCENARIO_LIST_OP_RESOURCE, EE_SCENARIO_LIST_OP_TEXT};
    match op {
        EE_SCENARIO_LIST_OP_RESOURCE => {
            LIST_TEXT.with(|cell| {
                let mut opt = cell.borrow_mut();
                let s = opt.get_or_insert_with(EeUWideStringObj::new);
                wstr::resource(s as *mut EeUWideStringObj as P, index as u32 as i64);
            });
            null_mut()
        }
        EE_SCENARIO_LIST_OP_TEXT => LIST_TEXT.with(|cell| {
            let opt = cell.borrow();
            match opt.as_ref() {
                Some(s) => s.string() as *mut c_void,
                None => c"".as_ptr().cast_mut().cast::<c_void>(),
            }
        }),
        EE_SCENARIO_LIST_OP_MEDIA => {
            #[cfg(not(test))]
            {
                let pl = g_player(list as usize);
                ee_sim::units::host_fwd::player_class_media(
                    pl as u64,
                    index as i32,
                    ee_sim::units::upgrade_media::EE_UNITS_UPGRADE_MEDIA_LOAD,
                );
            }
            null_mut()
        }
        _ => null_mut(),
    }
}

/// cbindgen:ignore
pub(crate) fn world_cu(unit: u64, op: u32, a: &[i64; 6]) -> i64 {
    use ee_sim::scenario::unit_change::{
        EE_SCENARIO_CU_HIT_POINTS, EE_SCENARIO_CU_PAUSED, EE_SCENARIO_CU_SCALE, EE_SCENARIO_WORLD_CU_RANDOM,
    };
    if op == EE_SCENARIO_WORLD_CU_RANDOM {
        return crate::rts::physics::physics_random_range(g::get!(gPhysics) as usize, (a[0] as i32, a[1] as i32))
            as i64;
    }
    let unit = unit as usize;
    let complex = crate::gamecpp::records::complex_of(unit);
    #[cfg(not(test))]
    match a[0] {
        EE_SCENARIO_CU_HIT_POINTS => {
            ee_sim::units::eu_body::game::ee_units_eu_body(
                ee_sim::units::eu_body::EE_UNITS_EU_DO_SET_HIT_POINTS,
                unit as *mut c_void,
                a[1] as i32 as i64,
                0,
                0,
            );
        }
        EE_SCENARIO_CU_SCALE => {
            let scale = ee_sim::scenario::world_route::ee_scenario_bits_f32(a[1]);
            crate::gamecpp::records::at_head_mut::<ee_sim::world::unit::Unit>(complex, 0).physical_model.scale = scale;
        }
        EE_SCENARIO_CU_PAUSED => {
            let anim = crate::gamecpp::records::cx(complex).mAnimation as i64;
            let frame = crate::gamecpp::records::at_head_mut::<ee_sim::world::unit::Unit>(complex, 0)
                .physical_model
                .frame as i64;
            ee_sim::units::cu_body::game::ee_units_cu_body(
                ee_sim::units::cu_body::EE_UNITS_CU_DO_SET_ANIMATION,
                complex as *mut c_void,
                anim,
                frame,
                i64::from(a[1] != 0),
            );
        }
        _ => {}
    }
    #[cfg(test)]
    let _ = complex;
    0
}

/// cbindgen:ignore
pub(crate) fn world_read(op: u32, a: &[i64; 6]) -> i64 {
    use ee_sim::scenario::read_compose::{EE_SCENARIO_RX_SET_CONTAINS, EE_SCENARIO_RX_UNIT_SET};
    match op {
        EE_SCENARIO_RX_UNIT_SET => ee_sim::app::unit_sets::set_handle(a[0] as u32 as usize) as i64,
        EE_SCENARIO_RX_SET_CONTAINS => ee_sim::app::unit_sets::contains_handle(a[0] as u64, a[1] as u32) as i64,
        _ => 0,
    }
}

/// cbindgen:ignore
pub(crate) fn host_read(op: u32, a: i32, b: i32, c: i32, d: i32) -> i64 {
    use ee_sim::scenario::host::*;
    let player_or_null = |idx: i32| -> usize {
        if (0..17).contains(&idx) {
            g_player(idx as usize)
        } else {
            0
        }
    };
    unsafe {
        match op {
            EE_SCENARIO_READ_RANDOM => {
                crate::rts::physics::physics_random_range(g::get!(gPhysics) as usize, (a as i32, b as i32)) as i64
            }
            EE_SCENARIO_READ_POPULATION => {
                let pl = player_or_null(a);
                crate::gamecpp::msg_direct::player_econ(
                    pl,
                    ee_sim::units::player_econ::EE_UNITS_ECON_TOTAL_POPULATION,
                    0,
                    0,
                    0,
                    0,
                    0.0,
                    0,
                ) as i32 as i64
            }
            EE_SCENARIO_READ_POPULATION_LIMIT => {
                #[cfg(not(test))]
                {
                    let pl = player_or_null(a);
                    let Some(refs) = ee_sim::units::player::refs_of(pl as u64) else { return 0 };
                    ee_sim::units::player_econ::ee_units_player_virtual(
                        &refs,
                        ee_sim::units::player::EE_UNITS_PLAYER_POPULATION_LIMIT,
                        null_mut(),
                        0,
                        0,
                        false,
                    ) as i32 as i64
                }
                #[cfg(test)]
                0
            }
            EE_SCENARIO_READ_STATISTIC => {
                let pl = player_or_null(a);
                let stats = &*(*ee_sim::units::player_objects::statistics_of(pl as u64)).mStats.as_ptr();
                ee_sim::units::player_stats::ee_units_stats_value(stats, b as u32, 1) as i64
            }
            EE_SCENARIO_READ_TIME_OF_DAY => ee_scenario_f32_bits(g_fields().mTimeOfDay),
            EE_SCENARIO_READ_DIFFICULTY => gobj::with_pref(|p| p.mComputerPlayerDifficultyLevel) as i64,
            EE_SCENARIO_READ_CONTINENT => {
                let cm = addr_of!(gobj::gContinentManager).cast::<ee_sim::astar::cm::EeAStarCmRecord>();
                (*cm).continent_id_at(a as i32, b as i32) as i64
            }
            EE_SCENARIO_READ_TOWN_CONTAINS => {
                let pl = g_player(a as usize);
                let area = ee_sim::units::player_lists::with_player_lists(pl as u64, |l| {
                    ee_sim::units::player_lists::ee_units_lists_at(
                        l,
                        ee_sim::units::player_lists::EE_UNITS_LISTS_TOWNS,
                        b as u32 as usize,
                    )
                })
                .unwrap_or(0) as usize;
                let pt = ee_sim::astar::hull::EeHullPoint { x: c as i32, y: d as i32 };
                ee_sim::astar::area_ops::ee_astar_area_hull_contains(
                    &*(area as *const ee_sim::astar::area::EeAStarAreaRecord),
                    pt,
                ) as i64
            }
            EE_SCENARIO_READ_CATEGORY_IN_SET => {
                ee_sim::app::unit_sets::ee_unit_sets_contains(b as u32 as usize, a as i32 as u32) as i64
            }
            EE_SCENARIO_READ_UNIT_SET_COUNT => ee_sim::app::unit_sets::ee_unit_sets_count() as i64,
            ee_sim::scenario::objeval::EE_SCENARIO_READ_UNIT_SEEN_BY => {
                let u = ee_sim::world::game_hooks::world_unit(a as u32) as usize;
                let pl = g_player(b as usize);
                ee_sim::combat::cg_query::ee_units_cgq_is_seen_by(u as u64, pl as u64, false) as i64
            }
            _ => 0,
        }
    }
}

/// cbindgen:ignore
pub(crate) fn host_write(op: u32, player: i32, b: i64, c: i64, d: i64) {
    use ee_sim::scenario::player::{
        EE_SCENARIO_WRITE_ADD_TRIBUTE, EE_SCENARIO_WRITE_STATISTIC_ADD, EE_SCENARIO_WRITE_STATISTIC_SET,
    };
    if !(0..17).contains(&player) {
        return;
    }
    let pl = g_player(player as usize);
    match op {
        EE_SCENARIO_WRITE_ADD_TRIBUTE => {
            crate::gamecpp::msg_direct::add_tribute(pl, b as i32, c as i32, d as i32);
        }
        EE_SCENARIO_WRITE_STATISTIC_ADD => {
            crate::gamecpp::msg_direct::statistics_record(pl, 1, b as i32, c as i32);
        }
        EE_SCENARIO_WRITE_STATISTIC_SET => {
            crate::gamecpp::msg_direct::statistics_record(pl, 0, b as i32, c as i32);
        }
        _ => {}
    }
}

use ee_sim::scenario::run_state::EeScenarioRun;

/// The campaign's sound folder ("" outside a campaign).
fn sme_sound_path() -> Vec<u8> {
    let opts = crate::gamecpp::records::world_options_ptr(g_world());
    let fields = crate::gamecpp::records::world_options_mut(g_world());
    if !wstr::bytes(opts + gobj::OPT_CAMPAIGN_NAME).is_empty() && fields.mCampaignChecksum > 0 {
        wstr::narrow::bytes(addr_of!(gobj::gU52A280) as usize)
    } else {
        Vec::new()
    }
}

/// The running effect's `mTechnology` (None for a dead or missing effect): the host context's `effect` is the
/// effect's [`ScenarioElementId`](ee_sim::ids::ScenarioElementId) (raw), not its record's address.
fn effect_technology(effect: Option<ee_sim::ids::ScenarioElementId>) -> Option<i32> {
    ee_sim::scenario::store::with_effect(effect?, |e| e.mFields.mTechnology)
}

/// `ee_scenariocpp_world_atom` (was `EEScenarioManager.cpp`).
/// cbindgen:ignore
pub(crate) fn world_atom(head: &mut EeScenarioRun, op: u32, a: &[i64; 6]) -> i64 {
    use ee_sim::scenario::world_compose::*;
    unsafe {
        let unit = |id: i64| ee_sim::world::game_hooks::world_unit(id as u32) as usize;
        let unit_or_null = |id: i64| if id < 0 { 0 } else { unit(id) };
        let cx_of = |id: i64| crate::gamecpp::records::complex_of(unit(id));
        let player = |idx: i64| g_player(idx as usize);
        let tech_of = |idx: i64| (*ee_sim::units::player_objects::objects_of(player(idx) as u64)).mTechnologies;
        let effect_tech = || {
            effect_technology(ee_sim::ids::ScenarioElementId::from_raw(head.ctx.effect as usize as u64))
                .expect("the running effect")
        };
        match op {
            EE_SCENARIO_WX_FOUND_CAN_GATHER => {
                #[cfg(not(test))]
                {
                    let u = unit(a[1]);
                    let r = rts(u);
                    ee_sim::units::eu_body::game::ee_units_eu_can_gather(
                        head.state.mFound[a[0] as usize],
                        u as *mut c_void,
                        r.mTileX as i64,
                        r.mTileY as i64,
                        1,
                        0,
                    ) as i64
                }
                #[cfg(test)]
                0
            }
            EE_SCENARIO_WX_UGOAL_CAST => {
                let cal = head.state.lists().calamities[a[4] as usize];
                let g = ee_sim::units::goal_calls::ee_units_goal_new_call(
                    11,
                    true,
                    ee_sim::units::rust_goal::EE_UNITS_GOAL_NEW_CALAMITY,
                    cx_of(a[0]) as u64,
                    unit_or_null(a[1]) as u64,
                    a[2] as i32 as i64,
                    a[3] as i32 as i64,
                    cal as i64,
                );
                head.state.mUnitGoal = g as *mut _;
                g as i64
            }
            EE_SCENARIO_WX_UGOAL_FACE => {
                let loc = (*(cx_of(a[0]) as *const ee_sim::world::unit::Unit)).physical_model.location;
                let g = ee_sim::units::goal_calls::ee_units_goal_new_location(
                    true,
                    loc.m[0][3],
                    loc.m[1][3],
                    loc.m[2][3],
                    true,
                    true,
                    ee_sim::scenario::world_route::ee_scenario_bits_f32(a[1]),
                    false,
                    0,
                );
                head.state.mUnitGoal = g as *mut _;
                g as i64
            }
            EE_SCENARIO_WX_ACKNOWLEDGE => {
                #[cfg(not(test))]
                {
                    let u = ee_sim::units::group_host::ee_units_group_unit(head.state.mGroup, 0) as usize;
                    let st = ee_sim::ids::StatsHandle::opt_raw(crate::gamecpp::records::un(u).mStats)
                        as *mut ee_sim::world::stats_fields::EeUnitsUnitClassUpgradeLinks;
                    let snd = sys::ee_units_upgrade_acknowledge_sound(&*st, -1) as usize as *mut c_void;
                    crate::gamecpp::utilities::ee_gamecpp_play_for_local(player(a[0]) as *mut c_void, snd);
                }
                0
            }
            EE_SCENARIO_WX_QUEUE_ADD_TIME => {
                let cx = cx_of(a[0]);
                let begin = (*(cx as *const ee_sim::world::unit::Unit)).goal_queues().as_ptr();
                let q = *begin.add(a[1] as usize) as *mut ee_sim::units::goals::EeUnitsGoalQueue;
                (*q).add_time_now(a[2] as i32);
                0
            }
            EE_SCENARIO_WX_CAL_CLEAR => {
                head.state.lists().calamities.clear();
                0
            }
            EE_SCENARIO_WX_NODE_IDS => {
                let tree = ee_sim::tech::tree_objects::tree_raw(tech_of(a[0]));
                let add = crate::tech_tree::host::ee_gamecpp_tech_node_ids(tree, true, 0);
                head.state.lists().node_ids.extend(add);
                0
            }
            EE_SCENARIO_WX_NODE_COUNT => head.state.lists().node_ids.len() as i64,
            EE_SCENARIO_WX_NODE_CALAMITY => {
                let id = head.state.lists().node_ids[a[1] as usize];
                let node = crate::tech_tree::objects::get(ee_sim::tech::tree_objects::tree_raw(tech_of(a[0])), id)
                    .expect("the tree's tech node");
                crate::tech_tree::objects::nd(node).mCalamity as i64
            }
            EE_SCENARIO_WX_NODE_AVAILABLE => {
                let id = head.state.lists().node_ids[a[1] as usize];
                let node = crate::tech_tree::objects::get(ee_sim::tech::tree_objects::tree_raw(tech_of(a[0])), id)
                    .expect("the tree's tech node");
                i64::from(crate::tech_tree::objects::is_available(node))
            }
            EE_SCENARIO_WX_CAL_PUSH => {
                let lists = head.state.lists();
                let id = lists.node_ids[a[0] as usize];
                lists.calamities.push(id);
                0
            }
            EE_SCENARIO_WX_CAL_COUNT => head.state.lists().calamities.len() as i64,
            EE_SCENARIO_WX_CAL_CONTAINS => {
                let id = head.state.lists().calamities[a[2] as usize];
                let node = crate::tech_tree::objects::get(ee_sim::tech::tree_objects::tree_raw(tech_of(a[1])), id)
                    .expect("the tree's tech node");
                let ut = (*ee_sim::units::rec::class(cx_of(a[0]) as u64)).mUnitType as i32;
                let contains = ee_sim::tech::tree_objects::with_node_data(node, |d| d.contains_class(ut));
                i64::from(contains.expect("a loaded tech node's data"))
            }
            EE_SCENARIO_WX_BEHAVIOR_IS => {
                let b = ee_data::tables::ee_data_list_get(ee_data::tables::EeDataList::UnitBehaviors, a[1] as usize);
                i64::from(
                    ee_sim::world::unit_fields::behavior_ptr(crate::gamecpp::records::cx(cx_of(a[0])).mBehavior)
                        .cast::<c_void>()
                        == b.cast_const(),
                )
            }
            EE_SCENARIO_WX_SET_BEHAVIOR => {
                let b = ee_data::tables::ee_data_list_get(ee_data::tables::EeDataList::UnitBehaviors, a[1] as usize);
                crate::gamecpp::records::cx(cx_of(a[0])).mBehavior =
                    ee_sim::world::unit_fields::behavior_id_from_index(a[1] as usize);
                b as usize as i64
            }
            EE_SCENARIO_WX_SET_GAME_RESULT => {
                #[cfg(not(test))]
                sys::ee_units_player_rest(
                    player(a[0]) as *mut c_void,
                    ee_sim::units::player_rest::EE_UNITS_PLAYER_REST_SET_GAME_RESULT,
                    0,
                    a[1],
                    0,
                );
                0
            }
            EE_SCENARIO_WX_TECH_REPLACE_QUEUED => {
                #[cfg(not(test))]
                {
                    let node = crate::tech_tree::objects::get(
                        ee_sim::tech::tree_objects::tree_raw(tech_of(a[0])),
                        effect_tech(),
                    )
                    .expect("the tree's tech node");
                    let cls = crate::gamecpp::records::uc_at(crate::tech_tree::objects::nd(node).mUnitClass as usize);
                    sys::ee_units_ub_body(
                        ee_sim::units::uu_body::EE_UNITS_UB_DO_REPLACE_QUEUED_TECHNOLOGY,
                        player(a[0]) as u64,
                        cls as u64,
                        100000,
                        0,
                        0,
                    );
                }
                0
            }
            EE_SCENARIO_WX_GFX_GET => {
                let eff = ee_render::gfx::geffect_table::ee_gfx_geffect_get(a[0] as u32) as usize;
                head.state.lists().graphic = eff;
                eff as i64
            }
            EE_SCENARIO_WX_GFX_LOAD => {
                crate::preload_media::effect_load(head.state.lists().graphic, false);
                0
            }
            EE_SCENARIO_WX_TILES_CLEAR => {
                head.state.lists().tiles.clear();
                0
            }
            EE_SCENARIO_WX_TILES_PUSH => {
                head.state.lists().tiles.push([a[0] as i32, a[1] as i32]);
                0
            }
            EE_SCENARIO_WX_WEATHER_CREATE => {
                let lists = head.state.lists();
                let ptr = if lists.tiles.is_empty() { null_mut() } else { lists.tiles.as_ptr().cast::<i32>() };
                crate::gamecpp::fx_world::ee_gamecpp_fw_weather(
                    crate::gamecpp::fx_world::current(),
                    ptr,
                    lists.tiles.len(),
                    lists.graphic as *mut c_void,
                    null_mut(),
                );
                0
            }
            EE_SCENARIO_WX_PLACED_CREATE => {
                let gfx = head.state.lists().graphic;
                crate::gamecpp::fx_world::ee_gamecpp_fw_placed(
                    crate::gamecpp::fx_world::current(),
                    &head.state.mPoint,
                    gfx as *mut c_void,
                    null_mut(),
                );
                0
            }
            EE_SCENARIO_WX_SET_2D_FROM_T => {
                let cx = crate::gamecpp::records::cx(cx_of(a[0]));
                let nx = head.state.mTransformation.m[0][3];
                let ny = head.state.mTransformation.m[1][3];
                if cx.mU0DC.x != nx || cx.mU0DC.y != ny {
                    cx.mU0DC.x = nx;
                    cx.mU0DC.y = ny;
                }
                0
            }
            EE_SCENARIO_WX_SELECTED_LOCALLY => {
                let cx = cx_of(a[0]);
                let pl = crate::gamecpp::records::unit_player(cx);
                let cur = g_player(g_fields().mCurrentPlayer as usize);
                if pl != cur {
                    0
                } else {
                    let grp = (*ee_sim::units::player_objects::objects_of(pl as u64)).mActiveGroup;
                    i64::from(ee_sim::units::group_host::ee_units_group_contains(grp.cast(), cx as *mut c_void))
                }
            }
            EE_SCENARIO_WX_T_ORIENT_HEADING => {
                let loc = (*(cx_of(a[0]) as *const ee_sim::world::unit::Unit)).physical_model.location;
                let yaw = ee_base::math::ffi::ee_ge_um_arctan2(loc.m[1][0], loc.m[0][0]);
                ee_base::math::ffi::ee_ge_t_set_orientation(
                    &mut head.state.mTransformation,
                    4,
                    yaw,
                    head.state.mPitch,
                    head.state.mRoll,
                );
                0
            }
            EE_SCENARIO_WX_T_SET_LOCATION => {
                let dst = &mut (*(cx_of(a[0]) as *mut ee_sim::world::unit::Unit)).physical_model.location;
                *dst = head.state.mTransformation;
                0
            }
            EE_SCENARIO_WX_TECH_NEEDS_MEDIA => {
                let node =
                    crate::tech_tree::objects::get(ee_sim::tech::tree_objects::tree_raw(tech_of(a[0])), effect_tech())
                        .expect("the tree's tech node");
                i64::from(
                    crate::tech_tree::load::ee_gamecpp_tech_needs_unit_media(node, true)
                        && !crate::tech_tree::objects::nf(node).mIsUnitMediaLoaded,
                )
            }
            EE_SCENARIO_WX_TECH_LOAD_MEDIA => {
                #[cfg(not(test))]
                {
                    let pl = player(a[0]);
                    let node = crate::tech_tree::objects::get(
                        ee_sim::tech::tree_objects::tree_raw(tech_of(a[0])),
                        effect_tech(),
                    )
                    .expect("the tree's tech node");
                    let cls_id = crate::tech_tree::objects::nd(node).mUnitClass;
                    ee_sim::units::host_fwd::player_class_media(
                        pl as u64,
                        cls_id,
                        ee_sim::units::upgrade_media::EE_UNITS_UPGRADE_MEDIA_LOAD,
                    );
                }
                0
            }
            _ => 0,
        }
    }
}

/// `ee_scenariocpp_host_world` (was `EEScenarioManager.cpp`).
/// cbindgen:ignore
pub(crate) fn host_world(head: &mut EeScenarioRun, op: u32, args: &[i64; 6]) -> i64 {
    use ee_sim::scenario::effect::*;
    unsafe {
        let unit = |id: i64| ee_sim::world::game_hooks::world_unit(id as u32) as usize;
        match op {
            EE_SCENARIO_WORLD_CONVERT => {
                #[cfg(not(test))]
                sys::ee_units_ub_body(
                    ee_sim::units::uu_body::EE_UNITS_UB_DO_CONVERT_UNIT,
                    unit(args[0]) as u64,
                    0,
                    args[1],
                    0,
                    0,
                );
                0
            }
            EE_SCENARIO_WORLD_GFX_BETWEEN => {
                let gfx = head.state.lists().graphic;
                crate::gamecpp::fx_world::ee_gamecpp_fw_between_units(
                    crate::gamecpp::fx_world::current(),
                    unit(args[0]) as *mut c_void,
                    unit(args[1]) as *mut c_void,
                    gfx as *mut c_void,
                    null_mut(),
                );
                0
            }
            EE_SCENARIO_WORLD_GFX_UNIT => {
                let gfx = head.state.lists().graphic;
                crate::gamecpp::fx_world::ee_gamecpp_fw_unit_effect(
                    crate::gamecpp::fx_world::current(),
                    unit(args[0]) as *mut c_void,
                    gfx as *mut c_void,
                    null_mut(),
                    false,
                    0,
                    0,
                );
                0
            }
            EE_SCENARIO_WORLD_GFX_END => {
                crate::preload_media::effect_unload(head.state.lists().graphic);
                0
            }
            EE_SCENARIO_WORLD_RENAME_UNIT => {
                if let Some(eid) = ee_sim::ids::ScenarioElementId::from_raw(head.ctx.effect as usize as u64) {
                    let stats = ee_sim::ids::StatsHandle::opt_u64(crate::gamecpp::records::un(unit(args[0])).mStats);
                    if let Some(name) = ee_sim::scenario::store::with_effect(eid, |eff| eff.mNewName.clone()) {
                        ee_sim::world::unit_class_upgrade::with_upgrade_mut(stats, |u| u.name_mut().assign(&name));
                    }
                }
                0
            }
            EE_SCENARIO_WORLD_RENAME_CLASS => {
                if let Some(eid) = ee_sim::ids::ScenarioElementId::from_raw(head.ctx.effect as usize as u64) {
                    let cls = crate::gamecpp::records::uc_at(args[1] as usize);
                    let ut = (*crate::gamecpp::records::uc_fields(cls)).mUnitType as usize;
                    let upg = ee_sim::units::player_upgrades::at(g_player(args[0] as usize) as u64, ut);
                    if let Some(name) = ee_sim::scenario::store::with_effect(eid, |eff| eff.mNewName.clone()) {
                        ee_sim::world::unit_class_upgrade::with_upgrade_mut(upg, |u| u.name_mut().assign(&name));
                    }
                }
                0
            }
            EE_SCENARIO_WORLD_EXPAND_MESSAGE => {
                #[cfg(not(test))]
                {
                    if let Some(eid) = ee_sim::ids::ScenarioElementId::from_raw(head.ctx.effect as usize as u64) {
                        if let Some(msg) = ee_sim::scenario::store::with_effect(eid, |e| e.mMessage.clone()) {
                            let mut msg = msg.to_obj();
                            // the run's text through a UWideString record (the expansion writes one), then back
                            let mut out = head.text.to_obj();
                            sys::ee_scenario_en_effect_expand_tokens(
                                head.ctx.effect,
                                core::ptr::from_mut(&mut msg).cast(),
                                core::ptr::from_mut(&mut out).cast(),
                            );
                            head.text.assign_bytes(out.bytes());
                            msg.free();
                            out.free();
                        }
                    }
                }
                0
            }
            EE_SCENARIO_WORLD_DISPLAY_EMPTY => {
                #[cfg(not(test))]
                {
                    let empty = wstr::WStr::new();
                    crate::gamecpp::server_direct::display_message(empty.0, false, true);
                }
                0
            }
            _ => 0,
        }
    }
}

thread_local! {
    static WK_HERDS: RefCell<Vec<usize>> = const { RefCell::new(Vec::new()) };
    static SME_CHAT: RefCell<Vec<u8>> = const { RefCell::new(Vec::new()) };
    static WZ_TEXT: RefCell<[Vec<u8>; 2]> = const { RefCell::new([Vec::new(), Vec::new()]) };
    static WZ_POINT: RefCell<[i32; 2]> = const { RefCell::new([0, 0]) };
    static WZ_TILES: RefCell<Vec<[i32; 2]>> = const { RefCell::new(Vec::new()) };
}

/// `ee_scenariocpp_world_class` (was `EEScenarioManager.cpp`).
/// cbindgen:ignore
pub(crate) fn world_class(op: u32, a: &[i64; 6]) -> i64 {
    use ee_sim::scenario::ca_compose::*;
    match op {
        EE_SCENARIO_WK_HERDS_CLEAR => {
            WK_HERDS.with(|h| h.borrow_mut().clear());
            0
        }
        EE_SCENARIO_WK_HERDS => {
            let pl = a[0] as usize;
            let found = ee_data::ffi::ee_data_animal_find(a[1] as i32);
            if !found.is_null() {
                let animal =
                    crate::gamecpp::records::at_head_mut::<ee_data::tables::EeDataAnimalFields>(found as usize, 0)
                        .mAnimalID;
                let herd_handles = ee_sim::units::player_lists::with_player_lists(pl as u64, |lists| {
                    lists.lists[ee_sim::units::player_lists::EE_UNITS_LISTS_HERDS as usize].clone()
                })
                .unwrap_or_default();
                WK_HERDS.with(|h| {
                    let mut herds = h.borrow_mut();
                    for &herd_raw in herd_handles.iter().rev() {
                        let herd = herd_raw as usize;
                        if crate::gamecpp::records::at_head_mut::<ee_sim::cp::herd::EeHerdFields>(herd, 0).mAnimalID
                            == animal as u32
                        {
                            herds.push(herd);
                        }
                    }
                });
            }
            0
        }
        EE_SCENARIO_WK_HERD_COUNT => WK_HERDS.with(|h| h.borrow().len() as i64),
        EE_SCENARIO_WK_HERD_AT => WK_HERDS.with(|h| h.borrow()[a[0] as usize] as i64),
        _ => 0,
    }
}

/// `ee_scenariocpp_world_create` (was `EEScenarioManager.cpp`).
/// cbindgen:ignore
pub(crate) fn world_create(head: &mut EeScenarioRun, op: u32, a: &[i64; 6]) -> i64 {
    use ee_sim::scenario::world_compose::*;
    match op {
        EE_SCENARIO_WC_PLAN_WALL => {
            #[cfg(not(test))]
            {
                let loc = head.state.mCreateLocation;
                ee_sim::units::uu_ffi::plan_wall(
                    loc.x,
                    loc.y,
                    loc.x,
                    loc.y,
                    a[0] as u64,
                    g_player(a[1] as usize) as u64,
                    false,
                    true,
                    &mut head.wall_pieces,
                );
            }
            0
        }
        EE_SCENARIO_WC_PIECES_FIRST => head.wall_pieces[0] as i64,
        EE_SCENARIO_WC_PIECES_CLEAR => {
            head.wall_pieces.clear();
            0
        }
        EE_SCENARIO_WC_PENDING => {
            crate::gamecpp::app_direct_ops::pl_add_pending_units(g_player(a[0] as usize), false, true);
            0
        }
        EE_SCENARIO_WC_SOUND => {
            let stats = ee_sim::ids::StatsHandle::opt_raw(crate::gamecpp::records::un(a[0] as usize).mStats);
            i64::from(!crate::gamecpp::records::stats_links(stats).mCreationSound.is_null())
        }
        EE_SCENARIO_WC_SOUND_PLAY => {
            let stats = ee_sim::ids::StatsHandle::opt_raw(crate::gamecpp::records::un(a[0] as usize).mStats);
            let snd = crate::gamecpp::records::stats_links(stats).mCreationSound.as_ptr().cast::<c_void>();
            if !snd.is_null() {
                crate::gamecpp::unit_media::ee_units_snd_play_sample(snd as usize as u64, 0.0, 0.0, 1.0, true, false);
            }
            0
        }
        _ => 0,
    }
}

/// `ee_scenariocpp_world_y` (was `EEScenarioManager.cpp`).
/// cbindgen:ignore
pub(crate) fn world_y(ctx: ee_sim::scenario::entry::EeScenarioYCtx<'_>, op: u32, a: &[i64; 6]) -> i64 {
    use ee_sim::ids::{ScenarioElementId, ScenarioMessageId};
    use ee_sim::scenario::effect_text::*;
    use ee_sim::scenario::entry::EeScenarioYCtx;
    use ee_sim::scenario::store;
    let args = |n: usize| &a[..n];
    unsafe {
        let eff_id = |h: &EeScenarioRun| ScenarioElementId::from_raw(h.ctx.effect as usize as u64);
        match op {
            EE_SCENARIO_WY_FLARE => {
                let a = args(3);
                let pl = a[0] as usize;
                let ev = (pl + core::mem::offset_of!(ee_sim::world::heads::PlayerHead, events)) as *mut c_void;
                crate::gamecpp::player_hosts::ee_gamecpp_player_add_event(
                    ev,
                    pl as *mut c_void,
                    a[1] as i32,
                    a[2] as i32,
                    -10000,
                    -10000,
                    3,
                    -1,
                    true,
                );
                0
            }
            EE_SCENARIO_WY_SOUND_LOAD => {
                let EeScenarioYCtx::Run(head) = ctx else { return 0 };
                let file_name =
                    eff_id(head).and_then(|id| store::with_effect(id, |e| e.mFileName.bytes_vec())).unwrap_or_default();
                let mut path = b"Sounds\\".to_vec();
                path.extend_from_slice(&sme_sound_path());
                path.extend_from_slice(&file_name);
                let s = wstr::narrow::NStr::new();
                wstr::narrow::assign(s.0, &path);
                let (mut sample, mut instance): (u32, u32) = (0, 0);
                crate::gamecpp::startup::ee_gamecpp_startup_load_sound(
                    s.0 as *const c_void,
                    0x31,
                    &mut sample,
                    &mut instance,
                    0,
                );
                ((sample as u64) | ((instance as u64) << 32)) as i64
            }
            EE_SCENARIO_WY_SECTION_APPEND => {
                let EeScenarioYCtx::Run(head) = ctx else { return 0 };
                let a = args(1);
                let desc = eff_id(head)
                    .and_then(|id| store::with_effect(id, |e| e.mDescription.bytes_vec()))
                    .unwrap_or_default();
                if let Some(mid) = ee_sim::ids::ScenarioManagerId::from_raw(g_fields().mScenarioManager as usize as u64)
                {
                    store::with_manager_mut(mid, |mgr| {
                        let sec = mgr.media_strings.section(a[0] as usize);
                        let mut text = sec.bytes_vec();
                        text.push(b'\n');
                        text.extend_from_slice(&desc);
                        sec.assign_bytes(&text);
                    });
                }
                0
            }
            EE_SCENARIO_WY_MSG_TEXT => {
                let EeScenarioYCtx::Run(head) = ctx else { return 0 };
                if let Some(mid) = ScenarioMessageId::from_raw(a[0] as u64) {
                    let head_text = head.text.bytes_vec();
                    store::with_message_mut(mid, |msg| {
                        let mut text = msg.mText.bytes_vec();
                        text.extend_from_slice(&head_text);
                        msg.mText.assign_bytes(&text);
                    });
                }
                0
            }
            EE_SCENARIO_WY_MSG_SOUND => {
                let EeScenarioYCtx::Run(head) = ctx else { return 0 };
                if let Some(mid) = ScenarioMessageId::from_raw(a[0] as u64) {
                    let file_name = eff_id(head)
                        .and_then(|id| store::with_effect(id, |e| e.mFileName.bytes_vec()))
                        .unwrap_or_default();
                    let mut text = sme_sound_path();
                    text.extend_from_slice(&file_name);
                    store::with_message_mut(mid, |msg| {
                        msg.mSound.assign_bytes(&text);
                    });
                }
                0
            }
            EE_SCENARIO_WY_CHAT_LOG => {
                let EeScenarioYCtx::Run(head) = ctx else { return 0 };
                let a = args(1);
                let text = head.text.bytes_vec();
                wstr::add_chat_line([0.0, 0.0, 0.0], b"", &text, a[0] as u32, 1);
                0
            }
            EE_SCENARIO_WY_CHAT_TEXT => {
                let EeScenarioYCtx::Run(head) = ctx else { return 0 };
                let text = head.text.bytes_vec();
                SME_CHAT.with(|c| *c.borrow_mut() = text);
                0
            }
            EE_SCENARIO_WY_CHAT_BOX => {
                #[cfg(not(test))]
                {
                    let text = SME_CHAT.with(|c| c.borrow().clone());
                    let w = wstr::WStr::from_text(&text);
                    crate::gamecpp::server_direct::display_message(w.0, false, true);
                }
                0
            }
            EE_SCENARIO_WY_CU_UNITS_CLEAR => 0,
            EE_SCENARIO_WY_CU_QUEUE_GARRISON => {
                #[cfg(not(test))]
                if let EeScenarioYCtx::Unit(unit) = ctx {
                    let cx = crate::gamecpp::records::complex_of(unit as usize) as u64;
                    let goal =
                        sys::goal_new_load(ee_sim::unit_ids::EEUnitGoalKind::kGoalLoadGarrison as u8, false, cx, &[]);
                    sys::ee_units_unit_queue_goal(cx, goal as u64, 0);
                }
                0
            }
            _ => 0,
        }
    }
}

/// `ee_scenariocpp_world_object` (was `EEScenarioManager.cpp`).
/// cbindgen:ignore
pub(crate) fn world_object(cond: Option<&ee_sim::scenario::elements::EESMCondition>, op: u32, a: &[i64; 6]) -> i64 {
    use ee_sim::scenario::object_reads::*;
    unsafe {
        match op {
            EE_SCENARIO_WZ_GROUP_CONTAINS => {
                #[cfg(not(test))]
                {
                    let grp = (*ee_sim::units::player_objects::objects_of(a[0] as usize as u64)).mActiveGroup;
                    let cx = crate::gamecpp::records::complex_ptr(a[1] as usize);
                    i64::from(sys::ee_units_group_contains(grp.cast(), cx))
                }
                #[cfg(test)]
                0
            }
            EE_SCENARIO_WZ_FOOTPRINT_DISTANCE => {
                let (mut tx, mut ty) = (0i32, 0i32);
                let d = ee_sim::units::uu_adapt::ee_units_uu_footprint_distance(
                    a[0] as u64,
                    a[1] as i32,
                    a[2] as i32,
                    &mut tx,
                    &mut ty,
                );
                ee_scenario_f32_bits(d)
            }
            EE_SCENARIO_WZ_CHAT_TEXT => {
                if let Some(cond) = cond {
                    let bytes = cond.mChatText.bytes_vec();
                    WZ_TEXT.with(|t| t.borrow_mut()[0] = bytes);
                }
                0
            }
            EE_SCENARIO_WZ_CHAT_LAST => {
                let bytes = ee_sim::ids::ScenarioManagerId::from_raw(g_fields().mScenarioManager as usize as u64)
                    .and_then(|mid| {
                        ee_sim::scenario::store::with_manager(mid, |mgr| mgr.data.mLastChatText.bytes_vec())
                    })
                    .unwrap_or_default();
                WZ_TEXT.with(|t| t.borrow_mut()[1] = bytes);
                0
            }
            EE_SCENARIO_WZ_TEXT_LOWER => {
                WZ_TEXT.with(|t| {
                    let mut arr = t.borrow_mut();
                    let s = &mut arr[a[0] as usize];
                    s.push(0);
                    ee_base::plat_core::string::PlatMbsLwr(s.as_mut_ptr());
                    s.pop();
                });
                0
            }
            EE_SCENARIO_WZ_TEXT_FOUND => WZ_TEXT.with(|t| {
                let arr = t.borrow();
                let needle = &arr[0];
                let hay = &arr[1];
                let found = if needle.is_empty() {
                    !hay.is_empty()
                } else {
                    hay.windows(needle.len()).any(|w| w == needle.as_slice())
                };
                i64::from(found)
            }),
            EE_SCENARIO_WZ_POINT_X => WZ_POINT.with(|p| p.borrow()[0] as i64),
            EE_SCENARIO_WZ_POINT_Y => WZ_POINT.with(|p| p.borrow()[1] as i64),
            EE_SCENARIO_WZ_TILES_CLEAR => {
                WZ_TILES.with(|t| t.borrow_mut().clear());
                0
            }
            EE_SCENARIO_WZ_TILES_AREA => {
                #[cfg(not(test))]
                {
                    let area = ee_sim::ids::ScenarioManagerId::from_raw(g_fields().mScenarioManager as usize as u64)
                        .and_then(|mid| {
                            ee_sim::scenario::store::with_manager(mid, |mgr| {
                                mgr.lists
                                    .list(ee_sim::scenario::lists::EE_SCENARIO_LIST_AREAS)
                                    .get(a[0] as u32 as usize)
                                    .map_or(0, |id| id.to_raw() as usize)
                            })
                        })
                        .unwrap_or(0) as *mut c_void;
                    let mut tiles_vec = crate::gamecpp::PtrVec::<[i32; 2]>::new();
                    sys::ee_scenario_en_area_tiles(area, core::ptr::from_mut(&mut tiles_vec).cast());
                    let slice = tiles_vec.as_slice();
                    WZ_TILES.with(|t| {
                        let mut v = t.borrow_mut();
                        v.clear();
                        v.extend_from_slice(slice);
                    });
                }
                0
            }
            EE_SCENARIO_WZ_TILES_NEAR_POINT => {
                #[cfg(not(test))]
                {
                    let pt = [a[0] as f32, a[1] as f32, 0.0f32];
                    let dist = ee_sim::scenario::world_route::ee_scenario_bits_f32(a[2]);
                    let mut tiles: Vec<[i32; 2]> = WZ_TILES.with(|t| t.borrow().iter().map(|p| [p[0], p[1]]).collect());
                    ee_sim::units::uu_ffi::tiles_near_point(pt, dist, &mut tiles);
                    WZ_TILES.with(|t| {
                        let mut v = t.borrow_mut();
                        v.clear();
                        v.extend(tiles);
                    });
                }
                0
            }
            EE_SCENARIO_WZ_TILES_COUNT => WZ_TILES.with(|t| t.borrow().len() as i64),
            EE_SCENARIO_WZ_TILE_X => WZ_TILES.with(|t| t.borrow()[a[0] as usize][0] as i64),
            EE_SCENARIO_WZ_TILE_Y => WZ_TILES.with(|t| t.borrow()[a[0] as usize][1] as i64),
            EE_SCENARIO_WZ_CONTINENT_CENTER => {
                let cm = addr_of!(gobj::gContinentManager) as *const ee_sim::astar::cm::EeAStarCmRecord;
                let pt = (*cm).continent_center(a[0] as u16);
                WZ_POINT.with(|p| *p.borrow_mut() = [pt.x, pt.y]);
                0
            }
            EE_SCENARIO_WZ_TOWN_CENTER => {
                let pl = g_player(a[0] as usize);
                let town = ee_sim::units::player_lists::with_player_lists(pl as u64, |l| {
                    ee_sim::units::player_lists::ee_units_lists_at(
                        l,
                        ee_sim::units::player_lists::EE_UNITS_LISTS_TOWNS,
                        a[1] as u32 as usize,
                    )
                })
                .unwrap_or(0) as *const ee_sim::astar::area::EeAStarAreaRecord;
                let pt = (*town).hull_center;
                WZ_POINT.with(|p| *p.borrow_mut() = [pt.x, pt.y]);
                0
            }
            EE_SCENARIO_WZ_TILES_CONTINENT => {
                let cm = addr_of!(gobj::gContinentManager) as *const ee_sim::astar::cm::EeAStarCmRecord;
                let mut tiles = WZ_TILES.with(|t| core::mem::take(&mut *t.borrow_mut()));
                let before: Vec<ee_sim::astar::hull::EeHullPoint> =
                    tiles.iter().map(|p| ee_sim::astar::hull::EeHullPoint { x: p[0], y: p[1] }).collect();
                if let Some(points) = (*cm).continent_tiles(a[0] as u16, &before) {
                    tiles = points.iter().map(|p| [p.x, p.y]).collect();
                }
                WZ_TILES.with(|t| *t.borrow_mut() = tiles);
                0
            }
            EE_SCENARIO_WZ_TILES_TOWN => {
                #[cfg(not(test))]
                {
                    let pl = g_player(a[0] as usize);
                    let town = ee_sim::units::player_lists::with_player_lists(pl as u64, |l| {
                        ee_sim::units::player_lists::ee_units_lists_at(
                            l,
                            ee_sim::units::player_lists::EE_UNITS_LISTS_TOWNS,
                            a[1] as u32 as usize,
                        )
                    })
                    .unwrap_or(0) as *const ee_sim::astar::area::EeAStarAreaRecord;
                    let mut tiles = WZ_TILES.with(|t| core::mem::take(&mut *t.borrow_mut()));
                    let n = tiles.len();
                    for t in sys::area_get_tiles(&*town, n) {
                        tiles.push([t.x, t.y]);
                    }
                    WZ_TILES.with(|t| *t.borrow_mut() = tiles);
                }
                0
            }
            _ => 0,
        }
    }
}

/// `ee_scenariocpp_host_players` (TEST ONLY, was `EEScenarioManager.cpp`).
/// cbindgen:ignore
pub(crate) fn host_players(kind: i32, single: bool, result: i32, players: Option<&[i32]>, seed: u32) {
    #[cfg(not(test))]
    exec_sc(ScCmd::CapPlayers(kind, single, result, players, seed));
    #[cfg(test)]
    let _ = (kind, single, result, players, seed);
}

#[cfg(test)]
mod effect_tech_tests {
    use super::*;

    /// WX_TECH_NEEDS_MEDIA / WX_TECH_LOAD_MEDIA / WX_TECH_REPLACE_QUEUED read the running effect's technology from
    /// the scenario store by its element id (the context's `effect`), as the game's runs set it.
    #[test]
    fn the_running_effect_s_technology_is_read_by_its_id() {
        use ee_sim::scenario::{lists::EE_SCENARIO_LIST_EFFECTS, store};
        let id = store::new_element(EE_SCENARIO_LIST_EFFECTS).expect("an effect");
        store::with_effect_mut(id, |e| e.mFields.mTechnology = 37).expect("live effect");
        assert_eq!(effect_technology(Some(id)), Some(37));
        store::remove_element(id);
        assert_eq!(effect_technology(Some(id)), None);
        assert_eq!(effect_technology(None), None);
    }
}
