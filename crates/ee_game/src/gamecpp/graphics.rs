//! The graphics thread object's own bodies (was EEGraphics.cpp): the frame's start and end under the world lock of
//! the frame lock mode, the game's graphics messages, the surfaces' restore and the screenshot's file. The object's
//! members are its record (rts graphics.rs `EeRtsGraphicsFields`, the class folded in LLE/UI round 8); the engine's
//! bodies are called directly; each other C++ call is a case of EEGraphics.cpp's `EEGraphicsOp`
//! ([`super::EeGameCpp`]).
//!
//! Only a game with a window runs these (the tour, gates.sh): EE-SIM draws nothing.

#![allow(clippy::unnecessary_cast, clippy::if_same_then_else)]

use std::ffi::{c_void, CString};

use crate::rts::graphics::EeRtsGraphicsFields;

use super::rast::rast;
use super::P;

/// `kErrorAlreadyExists`.
const GFX_ALREADY_EXISTS: i64 = 2;

enum GfxThreadCmd {
    ReadLockMode(P),
    HandleFallback(P, u32, usize, usize),
    SurfSave(*mut c_void, *mut c_void, u8, *mut c_void),
}

fn exec_gfx_thread(cmd: GfxThreadCmd) -> i32 {
    // SAFETY: live graphics object, event, and DX7 surface handles
    unsafe {
        match cmd {
            GfxThreadCmd::ReadLockMode(g) => {
                core::ptr::read_volatile(core::ptr::addr_of!((*(g as *const EeRtsGraphicsFields)).mLockMode))
            }
            GfxThreadCmd::HandleFallback(g, message, p1, p2) => {
                match message {
                    0x502 => core::ptr::write_volatile(
                        core::ptr::addr_of_mut!((*(g as *mut EeRtsGraphicsFields)).mLockMode),
                        p1 as i32,
                    ),
                    0x50a => {
                        ee_base::ts::ee_ts_event_set((*(g as *const EeRtsGraphicsFields)).mMessageQueueDone.cast());
                    }
                    _ => {
                        #[cfg(not(test))]
                        crate::rts::graphics::handle_message_direct(g, message, p1, p2);
                        #[cfg(test)]
                        let _ = (p1, p2);
                    }
                }
                0
            }
            GfxThreadCmd::SurfSave(surface, file, fmt, done) => {
                ee_render::openformats::surface_file::surf_save(surface, file, fmt);
                ee_base::ts::ee_ts_event_set(done as *const ee_base::ts::EeTsEvent);
                0
            }
        }
    }
}

/// The frame lock mode (`mLockMode`).
fn lock_mode(g: P) -> i32 {
    exec_gfx_thread(GfxThreadCmd::ReadLockMode(g))
}

/// The engine's render objects' pass `which` (RTSGraphics::FrameStarting 0, FrameDone 3).
fn engine_pass(g: P, which: u32) {
    #[cfg(not(test))]
    crate::rts::graphics::objects_pass_direct(g, which);
    #[cfg(test)]
    let _ = (g, which);
}

/// A message posted to the graphics object's thread.
fn post(g: P, message: u32) -> i32 {
    #[cfg(not(test))]
    return crate::rts::graphics::post_direct(g, message, (0, 0));
    #[cfg(test)]
    {
        let _ = (g, message);
        0
    }
}

/// EEGraphics::FrameStarting: the whole UI redrawn when needed, then the frame's data copied under the world lock
/// (the read lock and the UI's for modes 0 and 1, the write lock for 2 and 3; 1 and 3 keep it until FrameDone).
pub fn ee_gamecpp_gfx_frame_starting(g: *mut c_void) {
    let g = g as P;
    if crate::gamecpp::globals::have!(gUIManager)
        && super::ui_manager_call(ee_ui::managerobj::EeUiManagerCall::CurrentForm, 0) != 0
    {
        if super::global_objects::with_pref(|p| p.mAntiAliasing) {
            super::ui_manager_call(ee_ui::managerobj::EeUiManagerCall::RedrawAll, 0);
        } else if !rast().dirty_rectangle_support() {
            super::ui_manager_call(ee_ui::managerobj::EeUiManagerCall::RedrawAll, 0);
        }
    }
    let mode = lock_mode(g);
    if mode == 0 || mode == 1 {
        super::ui_manager_call(ee_ui::managerobj::EeUiManagerCall::LockForCopy, 0);
        super::world_read_lock(true);
    } else {
        super::world_write_lock(true);
    }
    super::globals::set!(gB529066, false);
    super::globals::set!(gB529068, false);
    super::ro_views::ee_gamecpp_sn_take();
    engine_pass(g, 0);
    let mode = lock_mode(g);
    if mode == 0 {
        super::world_read_lock(false);
        super::ui_manager_call(ee_ui::managerobj::EeUiManagerCall::LockForCopy, 1);
    } else if mode == 2 {
        super::world_write_lock(false);
    }
}

/// EEGraphics::FrameDone: the frame finished and the lock kept since FrameStarting released (modes 1 and 3).
pub fn ee_gamecpp_gfx_frame_done(g: *mut c_void) {
    let g = g as P;
    engine_pass(g, 3);
    let mode = lock_mode(g);
    if mode == 1 {
        super::world_read_lock(false);
        super::ui_manager_call(ee_ui::managerobj::EeUiManagerCall::LockForCopy, 1);
    } else if mode == 3 {
        super::world_write_lock(false);
    }
}

/// EEGraphics::HandleMessage: the game's graphics messages (the fades, the letterbox, the scene's start and
/// release, the UI's redraw, a screenshot, the lock mode, the queue-done signal); the others RTSGraphics'.
pub fn ee_gamecpp_gfx_handle_message(g: *mut c_void, message: u32, p1: *mut c_void, p2: *mut c_void) {
    let (g, p1, p2) = (g as P, p1 as P, p2 as P);
    match message {
        0x506 => {
            super::render_object::ee_gamecpp_ro_light_fade(false, p1 as u32);
        }
        0x507 => {
            super::render_object::ee_gamecpp_ro_light_fade(true, p1 as u32);
        }
        0x508 => {
            super::render_object::ee_gamecpp_ro_letterbox(false, p1 as u32);
        }
        0x509 => {
            super::render_object::ee_gamecpp_ro_letterbox(true, p1 as u32);
        }
        0x503 => {
            super::render_object::ee_gamecpp_ro_initialise_scene();
        }
        0x504 => {
            super::render_object::ee_gamecpp_ro_release_scene();
        }
        0x50b => {
            if crate::gamecpp::globals::have!(gUIManager) {
                super::ui_manager_call(ee_ui::managerobj::EeUiManagerCall::LockForCopy, 0);
                super::ui_manager_call(ee_ui::managerobj::EeUiManagerCall::RedrawAll, 0);
                super::ui_manager_call(ee_ui::managerobj::EeUiManagerCall::LockForCopy, 1);
            }
        }
        0x505 => ee_gamecpp_gfx_screenshot(g as *mut c_void, p1 as *mut c_void),
        0x501 => {}
        _ => {
            exec_gfx_thread(GfxThreadCmd::HandleFallback(g, message, p1, p2));
        }
    }
}

/// `RTSMouse::BeginFrame` (`begin`) or `EndFrame` on gMouse (an EEMouse, its RTSMouse base first).
fn mouse_frame(begin: bool) {
    #[cfg(not(test))]
    {
        let mouse = super::globals::get!(gMouse) as usize;
        if begin {
            crate::rts::mouse::begin_frame_direct(mouse)
        } else {
            crate::rts::mouse::end_frame_direct(mouse)
        }
    }
    #[cfg(test)]
    let _ = begin;
}

/// EEGraphics::RestoreSurfaces: the lost surfaces restored, then the mouse pointer hidden, the UI redrawn (two more
/// redraws posted), the cursor reloaded and the pointer shown again if it was; the restore's result.
pub fn ee_gamecpp_gfx_restore_surfaces(g: *mut c_void) -> i32 {
    let g = g as P;
    let was_drawing = crate::rts::mouse_pointer::shown();
    #[cfg(not(test))]
    let result = crate::rts::graphics::restore_surfaces_direct(g);
    #[cfg(test)]
    let result: i32 = 0;
    if result == 0 {
        crate::rts::mouse_pointer::post(0x402, core::ptr::null_mut());
        while crate::rts::mouse_pointer::shown() {
            ee_base::plat_core::time::PlatSleep(1);
        }
        while crate::rts::mouse_pointer::shown() {
            ee_base::plat_core::time::PlatSleep(1);
        }
        super::world_write_lock(true);
        super::ui_manager_call(ee_ui::managerobj::EeUiManagerCall::RedrawAll, 0);
        post(g, 0x50b);
        post(g, 0x50b);
        mouse_frame(true);
        #[cfg(not(test))]
        super::ro_views::ee_gamecpp_mo_load(super::globals::get!(gMouse) as *mut c_void, rast().screen_object());
        mouse_frame(false);
        super::world_write_lock(false);
        if was_drawing {
            crate::rts::mouse_pointer::post(0x404, core::ptr::null_mut());
        }
    }
    result
}

/// EEGraphics::SaveScreenShot: the capture rendered into the first free file EE###.bmp (or .jpg), or
/// EEPostGame-M-D-Y-###.jpg for the post-game map, then the capture signalled done.
pub fn ee_gamecpp_gfx_screenshot(g: *mut c_void, capture: *mut c_void) {
    let (g, capture) = (g as P, capture as P);
    let file = super::OwnedPtr::new(super::file_spec_new(), super::file_spec_delete);
    let t = super::time_of_day();
    let now = [t.mMonth, t.mDay, t.mYear, t.mHour, t.mMinute, t.mSecond];
    let post_game = super::render_to::capture_of(capture).post_game;
    let jpg = super::global_objects::with_pref(|p| p.mTakeJPGScreenshots) || post_game;
    let extension = if jpg { "jpg" } else { "bmp" };
    let mut index: i32 = 0;
    loop {
        let name = if post_game {
            // TMTime: the month (0-based), the day, the year, ...
            format!("EEPostGame-{}-{}-{}-{:03}.{}", now[0] + 1, now[1], now[2], index, extension)
        } else {
            format!("EE{:03}.{}", index, extension)
        };
        let name = CString::new(name).unwrap_or_default();
        super::spec_set_file(file.0, name.as_ptr());
        index += 1;
        if super::cpp_file_create(file.0) != GFX_ALREADY_EXISTS {
            break;
        }
    }
    super::render_to::ee_gamecpp_gfx_render_to(g as *mut c_void, capture as *mut c_void);
    let capture = super::render_to::capture_of(capture);
    let jpg = super::global_objects::with_pref(|p| p.mTakeJPGScreenshots) || capture.post_game;
    // kImageFileJPG, kImageFileBMP; the event the requester waits on (a TSEvent* is its Rust event)
    exec_gfx_thread(GfxThreadCmd::SurfSave(
        capture.surface,
        file.0 as *mut c_void,
        if jpg { 2 } else { 1 },
        capture.done,
    ));
}
