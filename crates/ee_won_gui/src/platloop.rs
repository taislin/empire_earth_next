//! The platform manager's event pass and its out-parameter calls (R6 WON GUI round 35).
//!
//! `PlatWindowManager::GetNextEvent`, `HandlePlatEvent`, `LockFrame`, `GetScreenResolutionHook`, `GetScreenRect` and
//! `GetSystemColorScheme` were C++ statements over [`crate::platwm`]'s calls; with the class folded into
//! WindowManager they are composed here. The platform's wait, clock and sleep come as function pointers (the
//! platform layer's `PlatWindowWaitEvent`, `PlatTimeMilliseconds64`, `PlatSleep`), so the tests script them.
#[cfg(test)]
use crate::platwm::CLASSIC;
use crate::platwm::{EeWonPlatEvent, EeWonPlatWmCall as C, PlatWmRef};
use crate::wmobj::{EeWonWmCall, WmRef};
use std::ffi::c_void;

/// The platform's calls of one event pass.
#[derive(Clone, Copy)]
pub struct EeWonPlatLoopFns {
    /// `PlatWindowWaitEvent(out, timeout)`: nonzero with an event.
    pub wait: unsafe fn(out: *mut ee_base::plat_ui::event::PlatInputEvent, timeout_ms: u32) -> i32,
    /// `PlatTimeMilliseconds64()`.
    pub now: unsafe extern "C" fn() -> u64,
    /// `PlatSleep(ms)`.
    pub sleep: unsafe extern "C" fn(ms: u32),
}

/// The game's forward function (`SetEventForward`): the platform events the lobby does not consume.
pub type EeWonPlatForward = Option<unsafe extern "C" fn(event: *const c_void)>;

/// One pass, its steps given: the wait's timeout from `begin`; an event handled (`handle`: true when it goes on to
/// `forward`), or, with none (no window system, or a spurious return), the rest of the timeout slept so the loop
/// never spins; then `end`, the queued events (`process`) and the paint.
#[allow(clippy::too_many_arguments)]
pub fn pass(
    begin: impl FnOnce() -> u32,
    mut now: impl FnMut() -> u32,
    wait: impl FnOnce(&mut EeWonPlatEvent, u32) -> bool,
    handle: impl FnOnce(&EeWonPlatEvent) -> bool,
    forward: impl FnOnce(&EeWonPlatEvent),
    sleep: impl FnOnce(u32),
    end: impl FnOnce(),
    process: impl FnOnce(),
    paint: impl FnOnce(),
) {
    let timeout = begin();
    let start = now();
    let mut event = EeWonPlatEvent { kind: 0, time: 0, window: std::ptr::null_mut(), data: [0; 18] };
    if wait(&mut event, timeout) {
        if handle(&event) {
            forward(&event);
        }
    } else {
        let waited = now().wrapping_sub(start);
        if waited < timeout {
            sleep(timeout - waited);
        }
    }
    end();
    process();
    paint();
}

/// `GetNextEvent()`: waits for one platform event (GetMessage; at most until 50 ms after the last pass, the
/// original's window timer), handles it, runs the manager's ProcessEvents (the window procedure did after each
/// message), then paints and composites. `wm` is the manager's Rust object (wmobj.rs), `forward` the game's. The
/// wait is at most `max_wait` ms (0: the events waiting now only, the lobby driver's pass from the game's pump).
///
/// # Safety
/// `m` and `wm` are the live manager's two objects; `fns` is live; the calls out may re-enter both.
pub(crate) unsafe fn ee_won_plat_wm_next_event(
    m: &PlatWmRef,
    fns: *const EeWonPlatLoopFns,
    wm: &WmRef,
    forward: EeWonPlatForward,
    max_wait: u32,
) {
    // SAFETY: live (the contract); copied: no reference lives across a call out
    let f = unsafe { *fns };
    pass(
        || (m.call(C::BeginPass, 0, 0) as u32).min(max_wait),
        // SAFETY: the contract
        || unsafe { (f.now)() } as u32,
        // SAFETY: the contract
        |e, t| unsafe { (f.wait)(std::ptr::from_mut(e).cast(), t) } != 0,
        |e| m.handle_event(e),
        |e| {
            if let Some(g) = forward {
                // SAFETY: the contract
                unsafe { g(e as *const EeWonPlatEvent as *const c_void) }
            }
        },
        // SAFETY: the contract
        |ms| unsafe { (f.sleep)(ms) },
        || {
            m.call(C::EndWait, 0, 0);
        },
        || {
            wm.call(EeWonWmCall::ProcessEvents, 0, 0, 0, 0);
        },
        || {
            m.call(C::PaintAndComposite, 0, 0);
        },
    )
}

/// `LockFrame(outPixels, outWidth, outHeight, outPitch, outLogicalWidth, outLogicalHeight, outSerial)`: nothing
/// written without a frame.
///
/// # Safety
/// The seven outs are writable.
#[allow(clippy::too_many_arguments)]
pub unsafe fn ee_won_plat_wm_lock_frame_out(
    m: &PlatWmRef,
    pixels: *mut *const u32,
    width: *mut i32,
    height: *mut i32,
    pitch: *mut i32,
    logical_width: *mut i32,
    logical_height: *mut i32,
    serial: *mut u32,
) -> bool {
    let Some((px, v)) = m.lock_frame() else {
        return false;
    };
    // SAFETY: the contract
    unsafe {
        *pixels = px;
        *width = v[0] as i32;
        *height = v[1] as i32;
        *pitch = v[2] as i32;
        *logical_width = v[3] as i32;
        *logical_height = v[4] as i32;
        *serial = v[5];
    }
    true
}

/// `GetScreenResolutionHook(outWidth, outHeight)`: the surface's size.
///
/// # Safety
/// The outs are writable.
pub(crate) unsafe fn ee_won_plat_wm_surface_size(m: &PlatWmRef, width: *mut i32, height: *mut i32) {
    let w = m.call(C::SurfaceWidth, 0, 0) as i32;
    let h = m.call(C::SurfaceHeight, 0, 0) as i32;
    // SAFETY: the contract
    unsafe {
        *width = w;
        *height = h;
    }
}

/// `GetScreenRect(outRect)`: the lobby surface is the screen (x, y, width, height at `rect`).
///
/// # Safety
/// `rect` holds four ints.
pub(crate) unsafe fn ee_won_plat_wm_screen_rect(m: &PlatWmRef, rect: *mut i32) {
    let w = m.call(C::SurfaceWidth, 0, 0) as i32;
    let h = m.call(C::SurfaceHeight, 0, 0) as i32;
    // SAFETY: the contract
    unsafe {
        *rect = 0;
        *rect.add(1) = 0;
        *rect.add(2) = w;
        *rect.add(3) = h;
    }
}

/// `GetSystemColorScheme()`: fills the scheme's first 15 standard colours from the classic Windows scheme (`CLASSIC`).
#[cfg(test)]
pub(crate) fn classic_colors(colors: &mut [u32; 17]) {
    colors[..15].copy_from_slice(&CLASSIC);
}

#[cfg(test)]
#[path = "platloop_tests.rs"]
mod tests;
