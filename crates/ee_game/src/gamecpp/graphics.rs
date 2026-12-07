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
use super::{h, Owned, O, P};

/// `kErrorAlreadyExists`.
const GFX_ALREADY_EXISTS: i64 = 2;

/// The frame lock mode (`mLockMode`).
fn lock_mode(g: P) -> i32 {
    // SAFETY: the live graphics object's record (volatile: message 0x502 stores it)
    unsafe { core::ptr::read_volatile(core::ptr::addr_of!((*(g as *const EeRtsGraphicsFields)).mLockMode)) }
}

/// The engine's render objects' pass `which` (RTSGraphics::FrameStarting 0, FrameDone 3).
fn engine_pass(g: P, which: u32) {
    #[cfg(not(test))]
    // SAFETY: the live graphics object
    unsafe {
        crate::rts::graphics::ee_rts_graphics_objects_pass(g as *mut c_void, which)
    };
    #[cfg(test)]
    let _ = (g, which);
}

/// A message posted to the graphics object's thread.
fn post(g: P, message: u32) -> i32 {
    #[cfg(not(test))]
    // SAFETY: the live graphics object
    return unsafe { crate::rts::graphics::post(g as *mut c_void, message, 0, 0) };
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
    if crate::gamecpp::globals::have!(gUIManager) && h(O::UiCurrentFormPresent, 0, &[]) != 0 {
        if super::global_objects::with_pref(|p| p.mAntiAliasing) {
            h(O::UiRedrawAll, 0, &[]);
        } else if !rast().dirty_rectangle_support() {
            h(O::UiRedrawAll, 0, &[]);
        }
    }
    let mode = lock_mode(g);
    if mode == 0 || mode == 1 {
        h(O::UiLockForCopy, 0, &[]);
        h(O::WorldReadLock, 0, &[]);
    } else {
        h(O::WorldWriteLock, 0, &[]);
    }
    super::globals::set!(gB529066, false);
    super::globals::set!(gB529068, false);
    super::ro_views::ee_gamecpp_sn_take();
    engine_pass(g, 0);
    let mode = lock_mode(g);
    if mode == 0 {
        h(O::WorldReadUnlock, 0, &[]);
        h(O::UiUnlockForCopy, 0, &[]);
    } else if mode == 2 {
        h(O::WorldWriteUnlock, 0, &[]);
    }
}

/// EEGraphics::FrameDone: the frame finished and the lock kept since FrameStarting released (modes 1 and 3).
pub fn ee_gamecpp_gfx_frame_done(g: *mut c_void) {
    let g = g as P;
    engine_pass(g, 3);
    let mode = lock_mode(g);
    if mode == 1 {
        h(O::WorldReadUnlock, 0, &[]);
        h(O::UiUnlockForCopy, 0, &[]);
    } else if mode == 3 {
        h(O::WorldWriteUnlock, 0, &[]);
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
                h(O::UiLockForCopy, 0, &[]);
                h(O::UiRedrawAll, 0, &[]);
                h(O::UiUnlockForCopy, 0, &[]);
            }
        }
        0x505 => ee_gamecpp_gfx_screenshot(g as *mut c_void, p1 as *mut c_void),
        0x502 => {
            // SAFETY: the live graphics object's record (volatile: FrameStarting and FrameDone read it)
            unsafe {
                core::ptr::write_volatile(
                    core::ptr::addr_of_mut!((*(g as *mut EeRtsGraphicsFields)).mLockMode),
                    p1 as i32,
                )
            };
        }
        0x50a => {
            // SAFETY: the live graphics object's event (its ctor made it)
            unsafe { ee_base::ts::ee_ts_event_set((*(g as *const EeRtsGraphicsFields)).mMessageQueueDone.cast()) };
        }
        0x501 => {}
        _ => {
            #[cfg(not(test))]
            // SAFETY: the live graphics object
            unsafe {
                crate::rts::graphics::ee_rts_graphics_handle_message(
                    g as *mut c_void,
                    message as u32,
                    p1 as *mut c_void,
                    p2 as *mut c_void,
                )
            };
            #[cfg(test)]
            let _ = (p1, p2);
        }
    }
}

/// `RTSMouse::BeginFrame` (`begin`) or `EndFrame` on gMouse (an EEMouse, its RTSMouse base first).
fn mouse_frame(begin: bool) {
    #[cfg(not(test))]
    {
        let mouse = super::globals::get!(gMouse);
        // SAFETY: gMouse is set before the graphics thread runs
        unsafe {
            if begin {
                crate::rts::mouse::ffi::ee_rts_mouse_begin_frame(mouse)
            } else {
                crate::rts::mouse::ffi::ee_rts_mouse_end_frame(mouse)
            }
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
    // SAFETY: the live graphics object
    let result = unsafe { crate::rts::graphics::engine_restore_surfaces(g as *mut c_void) };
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
        h(O::WorldWriteLock, 0, &[]);
        h(O::UiRedrawAll, 0, &[]);
        post(g, 0x50b);
        post(g, 0x50b);
        mouse_frame(true);
        #[cfg(not(test))]
        super::ro_views::ee_gamecpp_mo_load(super::globals::get!(gMouse) as *mut c_void, rast().screen_object());
        mouse_frame(false);
        h(O::WorldWriteUnlock, 0, &[]);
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
    let file = Owned::new(O::FileSpecNew, O::FxFileSpecDelete);
    let mut now = [0 as u32; 6];
    // SAFETY: a TMTime is six unsigned longs
    unsafe { ee_base::time::ee_time_of_day(now.as_mut_ptr().cast()) };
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
        if h(O::FileSpecCreate, file.0, &[]) != GFX_ALREADY_EXISTS {
            break;
        }
    }
    super::render_to::ee_gamecpp_gfx_render_to(g as *mut c_void, capture as *mut c_void);
    let capture = super::render_to::capture_of(capture);
    let jpg = super::global_objects::with_pref(|p| p.mTakeJPGScreenshots) || capture.post_game;
    // kImageFileJPG, kImageFileBMP; the event the requester waits on (a TSEvent* is its Rust event)
    // SAFETY: the capture's surface and event, the live spec
    unsafe {
        ee_render::openformats::surface_file::surf_save(
            capture.surface,
            file.0 as *mut c_void,
            if jpg { 2 } else { 1 },
        );
        ee_base::ts::ee_ts_event_set(capture.done as *const ee_base::ts::EeTsEvent);
    }
}
