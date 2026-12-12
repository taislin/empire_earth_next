//! The graphics thread object's engine bodies (LLE round 8, from `src/RTS Engine/Graphics/RTSGraphics.cpp`): the
//! graphics thread's construction and teardown, one pass of its loop, its messages, the frame (`Render`), the WON
//! lobby's iced frame, the render objects' passes, the pause and resume handshakes and the render target.
//!
//! LLE/UI round 8 folded the original's pair (RTSGraphics, the engine's abstract base, and EEGraphics, the game's one
//! concrete class) into one class with no virtuals, `EEGraphics` (`ee/EEGraphics.h`); its members are the record
//! [`EeRtsGraphicsFields`], its only base. The six slots EEGraphics overrode (HandleMessage, RestoreSurfaces,
//! FrameStarting, SceneStarting, RenderScene, FrameDone) are direct calls into the game's bodies (gamecpp
//! graphics.rs), which call the engine's here; the render objects are kinds ([`super::render_objects`]). The thread
//! and the events are Rust objects (ee_base ts) reached through their slots; the rasterizer, surfaces and mouse
//! are one-statement shims of `EEGraphics.cpp` ([`GraphicsCpp`]).
//!
//! The loop's pass is Rust but its `Sleep(1)` stays in the C++ `EEGraphics::Main`: the legacy harness's time shim
//! caps the frame rate at that call by its return address (tools/harness/timeshim.py `RENDER_MAIN`).

use core::ffi::{c_char, c_void};
use core::ptr::{addr_of, addr_of_mut, read_volatile, write_volatile};
use core::sync::atomic::{AtomicU8, Ordering};

use crate::rts::{EeCxxGeRasterizer, EeCxxGeSurface, EeCxxRtsMouse, EeCxxTsEvent, EeCxxTsThread};

/// The graphics thread object's members (`ee/EEGraphics.h`: RTSGraphics' then EEGraphics' own), in the class's order:
/// the class's only base.
#[repr(C)]
#[allow(non_snake_case)]
pub struct EeRtsGraphicsFields {
    /// the rasterizer's screen
    pub mScreen: u32,
    /// message 0x40e: the overdraw display mode
    pub mShowOverdraw: bool,
    /// (= true; volatile)
    pub mIsPaused: bool,
    /// PostResume waits for it to clear (volatile)
    pub mIsPausePending: bool,
    /// PostPause waits for it to clear (volatile)
    pub mIsResumePending: bool,
    /// message 0x401: the thread ends
    pub mIsQuitting: bool,
    /// message 0x40a
    pub mIsSlowPlayback: bool,
    /// (named by the ctor's asserts)
    pub mThread: *mut EeCxxTsThread,
    pub mRasterizer: *mut EeCxxGeRasterizer,
    /// (named by the ctor's asserts)
    pub mRenderNow: *mut EeCxxTsEvent,
    pub mThreadCreated: *mut EeCxxTsEvent,
    pub mThreadDone: *mut EeCxxTsEvent,
    pub mMouse: *mut EeCxxRtsMouse,
    /// the screen's secondary surface
    pub mSurface: *mut EeCxxGeSurface,
    /// the render objects' kinds in draw order ([`super::render_objects`]; were a `std::vector<RTSRenderObject*>`,
    /// changed by the messages 0x404..0x406)
    pub mRenderObjects: [u8; 16],
    pub mRenderObjectCount: usize,
    /// (EEGraphics' own, named by its ctor's assert) PostMessage50AAndWait waits on it
    pub mMessageQueueDone: *mut EeCxxTsEvent,
    /// message 0x502: FrameStarting and FrameDone lock the world by it (volatile)
    pub mLockMode: i32,
}

ee_base::cpp_shims! {
    trait GraphicsCpp;
    fn fields(graphics: usize) -> *mut EeRtsGraphicsFields = rust::fields;
    fn rasterizer(graphics: usize) -> usize = rust::rasterizer;
    fn set_rasterizer(graphics: usize, rasterizer: usize) = rust::set_rasterizer;
    fn surface(graphics: usize) -> usize = rust::surface;
    fn set_surface_field(graphics: usize, surface: usize) = rust::set_surface_field;
    fn mouse(graphics: usize) -> usize = rust::mouse;
    fn set_mouse(graphics: usize, mouse: usize) = rust::set_mouse;
    fn thread_name() -> *const c_char = crate::rts::ge_direct::graphics_thread_name;
    fn handle_message(graphics: usize, message: u32, first: usize, second: usize) = rust::game_handle_message;
    fn render(graphics: usize, draw_mouse: bool, show_scene: bool) = rust::render;
    fn restore_surfaces(graphics: usize) -> i32 = rust::game_restore_surfaces;
    fn frame_starting(graphics: usize) = rust::game_frame_starting;
    fn scene_starting(graphics: usize) = rust::scene_starting;
    fn render_scene(graphics: usize) = rust::render_scene;
    fn frame_done(graphics: usize) = rust::game_frame_done;
    fn objects_size(graphics: usize) -> usize = rust::objects_size;
    fn object_at(graphics: usize, index: usize) -> usize = rust::object_at;
    fn objects_push(graphics: usize, object: usize) = rust::objects_push;
    fn objects_pop(graphics: usize) = rust::objects_pop;
    fn objects_clear(graphics: usize) = rust::objects_clear;
    fn object_pass(object: usize, which: u32) = rust::object_pass;
    fn raster_restore_all(rasterizer: usize, screen: u32) -> i32 = crate::rts::ge_direct::raster_restore_all;
    fn sim_mode() -> bool = crate::rts::ge_direct::sim_mode;
    fn mouse_input_enter() = crate::rts::ge_direct::mouse_input_enter;
    fn mouse_input_leave() = crate::rts::ge_direct::mouse_input_leave;
    fn mouse_refresh_xy() = crate::rts::ge_direct::mouse_refresh_xy;
    fn mouse_update() = crate::rts::ge_direct::mouse_update;
    fn lobby_shown() -> bool = crate::won_glue::entry::lobby_shown;
    fn lobby_lock() = crate::won_glue::entry::lobby_lock;
    fn lobby_unlock() = crate::won_glue::entry::lobby_unlock;
    fn raster_secondary(rasterizer: usize, screen: u32) -> usize = crate::rts::ge_direct::raster_secondary;
    fn raster_vsync(rasterizer: usize, on: bool, screen: u32) = crate::rts::ge_direct::raster_vsync;
    fn raster_overdraw(rasterizer: usize, on: bool, screen: u32) = crate::rts::ge_direct::raster_debug_mode;
    fn raster_no_texture(rasterizer: usize, on: bool, screen: u32) = crate::rts::ge_direct::raster_debug_mode;
    fn raster_clear_view(rasterizer: usize, screen: u32) = crate::rts::ge_direct::raster_clear_view;
    fn raster_clear_rect(rasterizer: usize, right: f32, bottom: f32, screen: u32) = crate::rts::ge_direct::raster_clear_rect;
    fn raster_begin(rasterizer: usize, surface: usize, screen: u32) -> i32 = crate::rts::ge_direct::raster_begin;
    fn raster_end(rasterizer: usize, screen: u32) -> i32 = crate::rts::ge_direct::raster_end;
    fn raster_show(rasterizer: usize, screen: u32) -> i32 = crate::rts::ge_direct::raster_show;
    fn raster_alpha_ref_zero(rasterizer: usize, screen: u32) = crate::rts::ge_direct::raster_alpha_ref_zero;
    fn surf_text_unlock(surface: usize) = crate::rts::ge_direct::surf_text_unlock;
    fn surf_width(surface: usize) -> u32 = crate::rts::ge_direct::surf_width;
    fn surf_height(surface: usize) -> u32 = crate::rts::ge_direct::surf_height;
}

/// The Rust objects' calls (the Thread System, the time, the floating-point control), a trait for the tests.
pub trait GraphicsPlat {
    fn event_new(&mut self, manual: bool) -> (i32, *mut c_void);
    fn event_free(&mut self, event: *mut c_void);
    fn event_set(&mut self, event: *mut c_void);
    fn event_wait(&mut self, event: *mut c_void);
    fn thread_new(&mut self, slot: &mut *mut super::EeCxxTsThread, parameter: usize) -> i32;
    fn thread_free(&mut self, thread: *mut c_void);
    fn thread_set_priority(&mut self, thread: *mut c_void, priority: i32) -> i32;
    fn thread_set_name(&mut self, thread: *mut c_void, name: *const c_char);
    fn thread_post(&mut self, thread: *mut c_void, message: u32, first: usize, second: usize) -> i32;
    fn thread_receive(&mut self, thread: *mut c_void, message: &mut u32, first: &mut usize, second: &mut usize) -> i32;
    fn fp_precision24(&mut self);
    fn fp_check24(&mut self);
    fn sleep(&mut self, milliseconds: u32);
    fn verify(&mut self, ok: bool, line: u32, expression: &'static [u8]);
}

/// The calls [`GraphicsCpp`] answers in Rust: the record's members (the record is the object), the game's bodies
/// (gamecpp graphics.rs: were EEGraphics' overrides), the render objects' list and kinds and the UI manager.
#[cfg(not(test))]
mod rust {
    use super::*;
    use crate::gamecpp::graphics as game;

    pub fn fields(graphics: usize) -> *mut EeRtsGraphicsFields {
        core::ptr::with_exposed_provenance_mut(graphics)
    }
    fn g<'a>(graphics: usize) -> &'a mut EeRtsGraphicsFields {
        gf(&mut Ffi, graphics)
    }
    pub fn game_handle_message(graphics: usize, message: u32, first: usize, second: usize) {
        let (g, a, b) = (graphics as *mut c_void, first as *mut c_void, second as *mut c_void);
        game::ee_gamecpp_gfx_handle_message(g, message as u32, a, b)
    }
    pub fn render(graphics: usize, draw_mouse: bool, show_scene: bool) {
        super::render(&mut Ffi, graphics, draw_mouse, show_scene)
    }
    pub fn game_restore_surfaces(graphics: usize) -> i32 {
        game::ee_gamecpp_gfx_restore_surfaces(graphics as *mut c_void)
    }
    pub fn game_frame_starting(graphics: usize) {
        game::ee_gamecpp_gfx_frame_starting(graphics as *mut c_void)
    }
    pub fn scene_starting(graphics: usize) {
        objects_pass(&mut Ffi, graphics, 1)
    }
    pub fn render_scene(graphics: usize) {
        objects_pass(&mut Ffi, graphics, 2)
    }
    pub fn game_frame_done(graphics: usize) {
        game::ee_gamecpp_gfx_frame_done(graphics as *mut c_void)
    }
    pub fn objects_size(graphics: usize) -> usize {
        g(graphics).mRenderObjectCount
    }
    pub fn object_at(graphics: usize, index: usize) -> usize {
        g(graphics).mRenderObjects[index] as usize
    }
    pub fn objects_push(graphics: usize, object: usize) {
        let r = g(graphics);
        if r.mRenderObjectCount < r.mRenderObjects.len() {
            r.mRenderObjects[r.mRenderObjectCount] = object as u8;
            r.mRenderObjectCount += 1;
        }
    }
    pub fn objects_pop(graphics: usize) {
        let r = g(graphics);
        r.mRenderObjectCount = r.mRenderObjectCount.saturating_sub(1);
    }
    pub fn objects_clear(graphics: usize) {
        g(graphics).mRenderObjectCount = 0;
    }
    pub fn object_pass(object: usize, which: u32) {
        crate::rts::render_objects::pass(object as u8, which)
    }
    pub fn rasterizer(graphics: usize) -> usize {
        g(graphics).mRasterizer as usize
    }
    pub fn set_rasterizer(graphics: usize, rasterizer: usize) {
        g(graphics).mRasterizer = core::ptr::with_exposed_provenance_mut(rasterizer);
    }
    pub fn surface(graphics: usize) -> usize {
        g(graphics).mSurface as usize
    }
    pub fn set_surface_field(graphics: usize, surface: usize) {
        g(graphics).mSurface = core::ptr::with_exposed_provenance_mut(surface);
    }
    pub fn mouse(graphics: usize) -> usize {
        g(graphics).mMouse as usize
    }
    pub fn set_mouse(graphics: usize, mouse: usize) {
        g(graphics).mMouse = core::ptr::with_exposed_provenance_mut(mouse);
    }
}

const OK: i32 = 0;
/// `kErrorFailed`: the surfaces were lost.
const FAILED: i32 = 9;
const MESSAGE_QUIT: u32 = 0x401;

fn gf<'a, C: GraphicsCpp>(c: &mut C, graphics: usize) -> &'a mut EeRtsGraphicsFields {
    crate::gamecpp::records::at_head_mut(c.fields(graphics) as usize, 0)
}
fn vol_read<T: Copy>(r: &T) -> T {
    // SAFETY: live volatile graphics record field
    unsafe { read_volatile(addr_of!(*r)) }
}
fn vol_write<T>(r: &mut T, v: T) {
    // SAFETY: live volatile graphics record field
    unsafe { write_volatile(addr_of_mut!(*r), v) }
}

/// `RTSGraphics::RTSGraphics`: the events, the members, the thread (waited for).
#[allow(clippy::too_many_arguments)]
pub fn construct<C: GraphicsCpp, P: GraphicsPlat>(
    c: &mut C,
    p: &mut P,
    graphics: usize,
    rasterizer: usize,
    screen: u32,
    mouse: usize,
    priority: i32,
) {
    let f = gf(c, graphics);
    let (r, ev) = p.event_new(false);
    f.mRenderNow = ev.cast();
    p.verify(r == OK, 72, b"TSScheduler::CreateEvent(this->mRenderNow, false) == keseOK");
    let (r, ev) = p.event_new(true);
    f.mThreadCreated = ev.cast();
    p.verify(r == OK, 73, b"TSScheduler::CreateEvent(this->mThreadCreated) == keseOK");
    let (r, ev) = p.event_new(true);
    f.mThreadDone = ev.cast();
    p.verify(r == OK, 74, b"TSScheduler::CreateEvent(this->mThreadDone) == keseOK");
    c.set_rasterizer(graphics, rasterizer);
    let surface = c.raster_secondary(rasterizer, screen);
    set_surface(c, graphics, surface);
    c.set_mouse(graphics, mouse);
    f.mScreen = screen;
    f.mIsPaused = true;
    f.mIsQuitting = false;
    f.mIsPausePending = false;
    f.mIsResumePending = false;
    f.mIsSlowPlayback = false;
    f.mShowOverdraw = false;
    // the render objects' list empty and EEGraphics' own members cleared before the thread starts (the C++
    // object's record is not zeroed; EEGraphics' constructor body, gamecpp render_to.rs, makes the event)
    f.mRenderObjectCount = 0;
    f.mMessageQueueDone = core::ptr::null_mut();
    vol_write(&mut f.mLockMode, 0);
    let r = p.thread_new(&mut f.mThread, graphics);
    let thread = f.mThread.cast();
    p.verify(r == OK, 111, b"TSScheduler::CreateThread(this->mThread, RTSGraphics::Main, (void*)this) == keseOK");
    let r = p.thread_set_priority(thread, priority);
    p.verify(r == OK, 112, b"this->mThread->SetPriority(inThreadPriority) == keseOK");
    p.event_wait(f.mThreadCreated.cast());
    p.thread_set_name(thread, c.thread_name());
}

/// `RTSGraphics::~RTSGraphics` destroys the events and the thread.
pub fn destruct<C: GraphicsCpp, P: GraphicsPlat>(c: &mut C, p: &mut P, graphics: usize) {
    let f = gf(c, graphics);
    p.event_free(f.mRenderNow.cast());
    p.event_free(f.mThreadCreated.cast());
    p.event_free(f.mThreadDone.cast());
    p.thread_free(f.mThread.cast());
}

/// `RTSGraphics::Main`'s start: the creation event set, single precision.
pub fn main_start<C: GraphicsCpp, P: GraphicsPlat>(c: &mut C, p: &mut P, graphics: usize) {
    p.event_set(gf(c, graphics).mThreadCreated.cast());
    p.fp_precision24();
}

#[derive(Debug, PartialEq, Eq)]
enum Frame {
    Game,
    Lobby,
}

/// Winit can deliver a redraw while the graphics thread is still copying the
/// preceding frame. Keep one outstanding request and consume it *before* the
/// copy so a request during that work survives until the next pass.
struct Redraw(AtomicU8);

impl Redraw {
    const STARTUP: u8 = 0;
    const REQUESTED: u8 = 1;
    const WAITING: u8 = 2;

    const fn new() -> Self {
        Self(AtomicU8::new(Self::STARTUP))
    }

    fn request(&self) {
        self.0.store(Self::REQUESTED, Ordering::Release);
    }

    fn take(&self) -> bool {
        // Allow loading frames until the first window redraw. Only a pending
        // request switches us to waiting, including when startup races a redraw.
        matches!(
            self.0.compare_exchange(Self::REQUESTED, Self::WAITING, Ordering::Acquire, Ordering::Relaxed),
            Ok(_) | Err(Self::STARTUP)
        )
    }
}

static REDRAW: Redraw = Redraw::new();

/// Winit's RedrawRequested callback. Never wait here for the frame, world,
/// lobby or GPU locks. The graphics thread takes the latest snapshot under
/// the usual FrameStarting locks and owns the swap chain through presentation.
pub(crate) fn redraw_requested() {
    REDRAW.request();
}

fn next_frame(c: &mut impl GraphicsCpp, f: &EeRtsGraphicsFields, redraw: &Redraw) -> Option<Frame> {
    // StartLoading can arrive while the joining player still has the connect dialog open.
    // Once we acknowledge Pause, the UI thread can deactivate the rasterizer and replace
    // its screens. The lobby renderer must leave them alone until Resume.
    if vol_read(&f.mIsPaused) || vol_read(&f.mIsQuitting) || c.sim_mode() || !redraw.take() {
        return None;
    }
    Some(if c.lobby_shown() { Frame::Lobby } else { Frame::Game })
}

/// One pass of `RTSGraphics::Main`'s loop (its `Sleep(1)` is the C++'s): false when the thread is to end (the done
/// event set). Always service messages, including pause acknowledgments and offscreen captures while
/// minimized. Only normal game and lobby frames are paced by window redraws.
pub fn main_pass<C: GraphicsCpp, P: GraphicsPlat>(c: &mut C, p: &mut P, graphics: usize) -> bool {
    let f = gf(c, graphics);
    if vol_read(&f.mIsQuitting) {
        crate::iced_ui::release_graphics_runtime();
        p.event_set(f.mThreadDone.cast());
        return false;
    }
    let (mut message, mut first, mut second) = (0u32, 0usize, 0usize);
    let r = p.thread_receive(f.mThread.cast(), &mut message, &mut first, &mut second);
    p.fp_check24();
    if r == OK {
        c.handle_message(graphics, message, first, second);
    }
    match next_frame(c, f, &REDRAW) {
        None => {}
        Some(Frame::Game) => {
            c.mouse_input_enter();
            c.mouse_refresh_xy();
            c.mouse_update();
            c.mouse_input_leave();
            c.render(graphics, true, true);
        }
        #[cfg(not(test))]
        Some(Frame::Lobby) if crate::iced_ui::lobby_covered() => render_iced_lobby(c, graphics),
        // Keep the last presented frame while the UI thread installs a lobby screen.
        Some(Frame::Lobby) => {}
    }
    true
}

/// Draw the lobby on the same back buffer as the game's screens, with the game pointer on top.
#[cfg(not(test))]
fn render_iced_lobby<C: GraphicsCpp>(c: &mut C, graphics: usize) {
    let f = gf(c, graphics);
    let screen = f.mScreen;
    let rasterizer = c.rasterizer(graphics);
    let target = c.raster_secondary(rasterizer, screen);
    if target == 0 {
        return;
    }
    super::frame::begin();
    c.mouse_input_enter();
    c.mouse_refresh_xy();
    c.mouse_update();
    c.mouse_input_leave();
    let (width, height) = (c.surf_width(target) as f32, c.surf_height(target) as f32);
    c.raster_clear_rect(rasterizer, width, height, screen);
    crate::iced_ui::draw_frame();
    let mouse = c.mouse(graphics);
    super::frame::draw_pointer(mouse);
    if c.raster_show(rasterizer, screen) == FAILED {
        c.restore_surfaces(graphics);
    }
    super::frame::end();
}

/// `RTSGraphics::HandleMessage`: quit, vsync, pause and resume, the render objects, the rasterizer and the UI
/// manager, the flags, the debug display modes (the original's 0x40c and 0x40d started and stopped a movie). The bool
/// messages take the parameter's low bit pattern as the C++'s `(bool)` cast did (any non-zero is true).
pub fn handle_message<C: GraphicsCpp>(c: &mut C, graphics: usize, message: u32, first: usize, second: usize) {
    let f = gf(c, graphics);
    let on = first != 0;
    match message {
        MESSAGE_QUIT => f.mIsQuitting = true,
        0x40b => {
            let r = c.rasterizer(graphics);
            c.raster_vsync(r, on, f.mScreen)
        }
        0x402 => {
            vol_write(&mut f.mIsPausePending, false);
            vol_write(&mut f.mIsPaused, true);
        }
        0x403 => {
            vol_write(&mut f.mIsResumePending, false);
            vol_write(&mut f.mIsPaused, false);
        }
        0x404 => c.objects_push(graphics, first),
        0x405 => c.objects_pop(graphics),
        0x406 => c.objects_clear(graphics),
        0x407 => {
            c.set_rasterizer(graphics, first);
            f.mScreen = second as u32;
        }
        0x40a => f.mIsSlowPlayback = on,
        0x40e => {
            let r = c.rasterizer(graphics);
            c.raster_overdraw(r, on, f.mScreen);
            f.mShowOverdraw = on;
        }
        0x40f => {
            let r = c.rasterizer(graphics);
            c.raster_no_texture(r, on, f.mScreen)
        }
        _ => {}
    }
}

/// `RTSGraphics::Render`: every render object's scene, then the mouse pointer and the flip as asked; lost surfaces
/// restored on failure.
pub fn render<C: GraphicsCpp>(c: &mut C, graphics: usize, draw_mouse: bool, show_scene: bool) {
    // TEST ONLY: the reference scenes' frozen clock (fixture `freeze`; it pins nothing unless asked)
    crate::fixture::scene::pin_render_clock();
    // begin the frame on the wgpu renderer (docs/progress/renderer-simplification-plan.md)
    #[cfg(not(test))]
    super::frame::begin();
    let f = gf(c, graphics);
    let screen = f.mScreen;
    let rasterizer = c.rasterizer(graphics);
    c.frame_starting(graphics);
    let mut result = 5;
    {
        let _draw_pass = crate::sim_world::enter_render_draw_pass();
        c.scene_starting(graphics);
        if f.mShowOverdraw {
            c.raster_clear_view(rasterizer, screen);
        }
        c.lobby_lock();
        if !c.lobby_shown() {
            let surface = c.surface(graphics);
            result = c.raster_begin(rasterizer, surface, screen);
            if result == OK {
                c.render_scene(graphics);
                result = c.raster_end(rasterizer, screen);
            }
        }
        c.lobby_unlock();
        c.frame_done(graphics);
    }
    let surface = c.surface(graphics);
    c.surf_text_unlock(surface);
    if result == OK {
        // an iced screen into the frame, under the pointer (docs/progress/iced-migration-plan.md)
        #[cfg(not(test))]
        crate::iced_ui::draw_frame();
        // the pointer as a sprite over the frame (renderer::pointer: R3.9)
        let mouse = c.mouse(graphics);
        #[cfg(not(test))]
        if draw_mouse {
            super::frame::draw_pointer(mouse);
        }
        #[cfg(test)]
        let _ = (mouse, draw_mouse);
        if show_scene {
            c.lobby_lock();
            if !c.lobby_shown() {
                c.raster_show(rasterizer, screen);
            }
            c.lobby_unlock();
        }
    } else if result == FAILED {
        c.restore_surfaces(graphics);
    }
    #[cfg(not(test))]
    super::frame::end();
}

/// The render objects' pass `which` (0 FrameStarting, 1 SceneStarting, 2 RenderScene, 3 FrameDone), each object's
/// slot in order; RenderScene first resets the alpha test reference.
pub fn objects_pass<C: GraphicsCpp>(c: &mut C, graphics: usize, which: u32) {
    if which == 2 {
        let screen = gf(c, graphics).mScreen;
        let r = c.rasterizer(graphics);
        c.raster_alpha_ref_zero(r, screen);
    }
    let mut i = 0;
    while i < c.objects_size(graphics) {
        let o = c.object_at(graphics, i);
        c.object_pass(o, which);
        i += 1;
    }
}

/// `RTSGraphics::PostPause`: once a pending resume is handled, the pause pending and posted (0x402).
pub fn post_pause<C: GraphicsCpp, P: GraphicsPlat>(c: &mut C, p: &mut P, graphics: usize) -> i32 {
    let f = gf(c, graphics);
    while vol_read(&f.mIsResumePending) {
        p.sleep(1);
    }
    vol_write(&mut f.mIsPausePending, true);
    p.thread_post(f.mThread.cast(), 0x402, 0, 0)
}

/// `RTSGraphics::Shutdown`: the quit posted, then waited for.
pub fn shutdown<C: GraphicsCpp, P: GraphicsPlat>(c: &mut C, p: &mut P, graphics: usize) {
    let f = gf(c, graphics);
    p.thread_post(f.mThread.cast(), MESSAGE_QUIT, 0, 0);
    p.event_wait(f.mThreadDone.cast());
}

/// `RTSGraphics::PostResume`: once a pending pause is handled, the resume pending and posted (0x403).
pub fn post_resume<C: GraphicsCpp, P: GraphicsPlat>(c: &mut C, p: &mut P, graphics: usize) {
    let f = gf(c, graphics);
    while vol_read(&f.mIsPausePending) {
        p.sleep(1);
    }
    vol_write(&mut f.mIsResumePending, true);
    p.thread_post(f.mThread.cast(), 0x403, 0, 0);
}

/// Select the render target. The pointer is composited by the renderer, so no secondary
/// restore target is needed from the attached surfaces.
pub fn set_surface<C: GraphicsCpp>(c: &mut C, graphics: usize, surface: usize) {
    c.set_surface_field(graphics, surface);
}

/// The Rust objects' calls.
#[cfg(not(test))]
pub struct Plat;

#[cfg(not(test))]
impl Plat {
    fn event(event: *mut c_void) -> &'static ee_base::ts::EeTsEvent {
        crate::gamecpp::records::at_head_mut(event as usize, 0)
    }
    fn thread(thread: *mut c_void) -> &'static ee_base::ts::EeTsThread {
        crate::gamecpp::records::at_head_mut(thread as usize, 0)
    }
}

#[cfg(not(test))]
impl GraphicsPlat for Plat {
    fn event_new(&mut self, manual: bool) -> (i32, *mut c_void) {
        match ee_base::ts::EeTsEvent::create(&ee_base::ts::PlatHost, manual) {
            Ok(ev) => (OK, Box::into_raw(ev).cast()),
            Err(code) => (code, core::ptr::null_mut()),
        }
    }
    fn event_free(&mut self, event: *mut c_void) {
        // SAFETY: an event the constructor made
        crate::gamecpp::ts_event_free(event as usize)
    }
    fn event_set(&mut self, event: *mut c_void) {
        Self::event(event).set(&ee_base::ts::PlatHost);
    }
    fn event_wait(&mut self, event: *mut c_void) {
        Self::event(event).wait(&ee_base::ts::PlatHost, u32::MAX);
    }
    fn thread_new(&mut self, slot: &mut *mut super::EeCxxTsThread, parameter: usize) -> i32 {
        let out = crate::gamecpp::records::at_head_mut(core::ptr::from_mut(slot) as usize, 0);
        ee_base::ts::SCHEDULER.create_rust_thread_into(
            &ee_base::ts::PlatHost,
            out,
            ee_rtsgcpp_main,
            parameter as *mut c_void,
            0,
            false,
        )
    }
    fn thread_free(&mut self, thread: *mut c_void) {
        ee_base::ts::SCHEDULER.destroy_thread(&ee_base::ts::PlatHost, thread.cast());
    }
    fn thread_set_priority(&mut self, thread: *mut c_void, priority: i32) -> i32 {
        Self::thread(thread).set_priority(&ee_base::ts::PlatHost, priority)
    }
    fn thread_set_name(&mut self, thread: *mut c_void, _name: *const c_char) {
        Self::thread(thread).set_name(crate::rts::ge_direct::graphics_thread_name_str().as_bytes());
    }
    fn thread_post(&mut self, thread: *mut c_void, message: u32, first: usize, second: usize) -> i32 {
        Self::thread(thread).post(&ee_base::ts::PlatHost, message, first as *mut c_void, second as *mut c_void, true)
    }
    fn thread_receive(&mut self, thread: *mut c_void, message: &mut u32, first: &mut usize, second: &mut usize) -> i32 {
        let (r, taken) = Self::thread(thread).receive(&ee_base::ts::PlatHost, &ee_base::ts::SCHEDULER);
        if let Some(m) = taken {
            *message = m.message;
            *first = m.parameter1 as usize;
            *second = m.parameter2 as usize;
        }
        r
    }
    fn fp_precision24(&mut self) {
        ee_base::util::ee_util_fp_set_precision(FP_PRECISION_24);
    }
    fn fp_check24(&mut self) {
        if ee_base::util::ee_util_fp_precision() != FP_PRECISION_24 {
            ee_base::util::ee_util_fp_set_precision(FP_PRECISION_24);
        }
        if ee_base::util::ee_util_fp_rounding() != 0 {
            ee_base::util::ee_util_fp_set_rounding(0);
        }
    }
    fn sleep(&mut self, milliseconds: u32) {
        ee_base::plat_core::time::PlatSleep(milliseconds);
    }
    fn verify(&mut self, ok: bool, line: u32, expression: &'static [u8]) {
        if !ok {
            ee_base::error::verify_bytes(b"C:\\EEX\\RTS Engine\\Graphics\\RTSGraphics.cpp", line, expression);
        }
    }
}

/// `kFPPrecision24`'s `_PC_24`.
#[cfg(not(test))]
const FP_PRECISION_24: u32 = 0x20000;

#[cfg(all(not(test), windows))]
#[link(name = "kernel32")]
extern "system" {
    fn Sleep(milliseconds: u32);
}

/// `EEGraphics::Main` (exported under its MSVC name on Windows x64 so `tools/harness/timeshim.c` caps frame rate by
/// `Sleep`'s caller return address inside `EEGraphics::Main`).
///
/// # Safety
/// `graphics` must be a live `EEGraphics` pointer.
///
/// cbindgen:ignore
#[cfg(not(test))]
#[cfg_attr(all(windows, target_arch = "x86_64"), export_name = "?Main@EEGraphics@@SAKPEAX@Z")]
#[inline(never)]
pub unsafe fn ee_rtsgcpp_main(graphics: *mut c_void) -> u32 {
    main_start(&mut Ffi, &mut Plat, graphics as usize);
    while main_pass(&mut Ffi, &mut Plat, graphics as usize) {
        #[cfg(windows)]
        Sleep(1);
        #[cfg(not(windows))]
        ee_base::plat_core::time::PlatSleep(1);
    }
    0
}

#[cfg(not(test))]
use ee_base::shim::ShimFfi as Ffi;

/// `EEGraphics::EEGraphics`: RTSGraphics' construction, then the game's (gamecpp render_to.rs).
#[cfg(not(test))]
pub fn construct_direct(graphics: usize, rasterizer: usize, screen: u32, mouse: usize, priority: i32) {
    construct(&mut Ffi, &mut Plat, graphics, rasterizer, screen, mouse, priority);
    crate::gamecpp::render_to::ee_gamecpp_gfx_construct(graphics as *mut c_void);
}

/// `EEGraphics::~EEGraphics`: the game's teardown, then RTSGraphics'.
#[cfg(not(test))]
pub fn destruct_direct(graphics: usize) {
    crate::gamecpp::render_to::ee_gamecpp_gfx_destruct(graphics as *mut c_void);
    destruct(&mut Ffi, &mut Plat, graphics)
}

/// `RTSGraphics::RestoreSurfaces`: the screen's surfaces restored (the game's restore, gamecpp graphics.rs, calls it
/// first).
#[cfg(not(test))]
pub fn restore_surfaces_direct(graphics: usize) -> i32 {
    let f = gf(&mut Ffi, graphics);
    Ffi.raster_restore_all(f.mRasterizer as usize, f.mScreen)
}

/// A message posted to the graphics thread (`mThread->Post(message, first, second, true)`); the post's result.
#[cfg(not(test))]
pub(crate) fn post_direct(graphics: usize, message: u32, params: (usize, usize)) -> i32 {
    let f = gf(&mut Ffi, graphics);
    Plat.thread_post(f.mThread.cast(), message, params.0, params.1)
}

/// A message posted to the graphics thread (`mThread->Post(message, first, second, true)`); the post's result.
///
/// # Safety
/// `graphics` is the live object.
#[cfg(not(test))]
pub unsafe fn post(graphics: *mut c_void, message: u32, first: usize, second: usize) -> i32 {
    post_direct(graphics as usize, message, (first, second))
}

/// `RTSGraphics::HandleMessage` (the game's, gamecpp graphics.rs, passes it the engine's messages).
#[cfg(not(test))]
pub fn handle_message_direct(graphics: usize, message: u32, first: usize, second: usize) {
    handle_message(&mut Ffi, graphics, message, first, second)
}

/// `RTSGraphics::Render`.
#[cfg(not(test))]
pub fn render_direct(graphics: usize, draw_mouse: bool, show_scene: bool) {
    render(&mut Ffi, graphics, draw_mouse, show_scene)
}

/// The render objects' passes (`FrameStarting` 0, `SceneStarting` 1, `RenderScene` 2, `FrameDone` 3).
#[cfg(not(test))]
pub fn objects_pass_direct(graphics: usize, which: u32) {
    objects_pass(&mut Ffi, graphics, which)
}

/// `RTSGraphics::PostPause`.
///
/// # Safety
/// `graphics` is the live object.
#[cfg(not(test))]
pub unsafe fn ee_rts_graphics_post_pause(graphics: *mut c_void) -> i32 {
    post_pause(&mut Ffi, &mut Plat, graphics as usize)
}

/// `RTSGraphics::Shutdown`.
#[cfg(not(test))]
pub fn shutdown_direct(graphics: usize) {
    shutdown(&mut Ffi, &mut Plat, graphics)
}

/// `RTSGraphics::PostResume`.
///
/// # Safety
/// `graphics` is the live object.
#[cfg(not(test))]
pub unsafe fn ee_rts_graphics_post_resume(graphics: *mut c_void) {
    post_resume(&mut Ffi, &mut Plat, graphics as usize)
}

/// `RTSGraphics::SetSurface`.
#[cfg(not(test))]
pub fn set_surface_direct(graphics: usize, surface: usize) {
    set_surface(&mut Ffi, graphics, surface)
}

#[cfg(test)]
mod tests {
    use super::*;
    use ee_base::shim::ShimFake;

    fn record() -> Box<EeRtsGraphicsFields> {
        Box::new(EeRtsGraphicsFields {
            mScreen: 2,
            mShowOverdraw: false,
            mIsPaused: true,
            mIsPausePending: false,
            mIsResumePending: false,
            mIsQuitting: false,
            mIsSlowPlayback: false,
            mThread: core::ptr::null_mut(),
            mRasterizer: core::ptr::null_mut(),
            mRenderNow: core::ptr::null_mut(),
            mThreadCreated: core::ptr::null_mut(),
            mThreadDone: core::ptr::null_mut(),
            mMouse: core::ptr::null_mut(),
            mSurface: core::ptr::null_mut(),
            mRenderObjects: [0; 16],
            mRenderObjectCount: 0,
            mMessageQueueDone: core::ptr::null_mut(),
            mLockMode: 0,
        })
    }

    fn fake(f: &mut EeRtsGraphicsFields) -> ShimFake {
        let mut c = ShimFake::default();
        c.answer("fields", &[f as *mut _ as i64; 64]);
        c.answer("rasterizer", &[0x70; 64]);
        c.answer("surface", &[0x80; 64]);
        c.answer("mouse", &[0x90; 64]);
        c
    }

    #[test]
    fn changing_render_targets_only_updates_the_draw_surface() {
        let mut f = record();
        let mut c = fake(&mut f);
        set_surface(&mut c, 1, 0x10);
        set_surface(&mut c, 1, 0);
        assert_eq!(c.calls(), "set_surface_field(1, 16)\nset_surface_field(1, 0)");
    }

    #[test]
    fn a_lobby_frame_waits_for_resume_while_loading_replaces_the_rasterizer() {
        let mut f = record();
        let mut c = fake(&mut f);
        let redraw = Redraw::new();
        c.answer("lobby_shown", &[1, 1, 0]);
        handle_message(&mut c, 1, 0x403, 0, 0);
        assert_eq!(next_frame(&mut c, &f, &redraw), Some(Frame::Lobby));
        handle_message(&mut c, 1, 0x402, 0, 0);
        assert_eq!(next_frame(&mut c, &f, &redraw), None);
        handle_message(&mut c, 1, 0x403, 0, 0);
        assert_eq!(next_frame(&mut c, &f, &redraw), Some(Frame::Lobby));
        assert_eq!(next_frame(&mut c, &f, &redraw), Some(Frame::Game));
    }

    #[test]
    fn headless_passes_leave_the_window_redraw_pending() {
        let mut f = record();
        let mut c = fake(&mut f);
        handle_message(&mut c, 1, 0x403, 0, 0);
        let redraw = Redraw::new();
        redraw.request();
        c.answer("sim_mode", &[1, 0]);
        assert_eq!(next_frame(&mut c, &f, &redraw), None);
        assert_eq!(next_frame(&mut c, &f, &redraw), Some(Frame::Game));
    }

    #[test]
    fn window_redraws_coalesce_and_survive_a_graphics_pause() {
        let mut f = record();
        let mut c = fake(&mut f);
        c.answer("lobby_shown", &[0, 1, 0]);
        redraw_requested();
        redraw_requested();
        assert_eq!(next_frame(&mut c, &f, &REDRAW), None);
        handle_message(&mut c, 1, 0x403, 0, 0);
        assert_eq!(next_frame(&mut c, &f, &REDRAW), Some(Frame::Game));
        assert_eq!(next_frame(&mut c, &f, &REDRAW), None);
        redraw_requested();
        assert_eq!(next_frame(&mut c, &f, &REDRAW), Some(Frame::Lobby));
        redraw_requested();
        assert_eq!(next_frame(&mut c, &f, &REDRAW), Some(Frame::Game));
        assert_eq!(next_frame(&mut c, &f, &REDRAW), None);
    }

    #[test]
    fn messages_set_the_flags_and_call_the_rasterizer() {
        let mut f = record();
        let mut c = fake(&mut f);
        handle_message(&mut c, 1, 0x403, 0, 0);
        handle_message(&mut c, 1, 0x40e, 7, 0);
        handle_message(&mut c, 1, 0x407, 0x71, 5);
        handle_message(&mut c, 1, 0x401, 0, 0);
        assert!(!f.mIsPaused);
        assert!(f.mShowOverdraw);
        assert_eq!(f.mScreen, 5);
        assert!(f.mIsQuitting);
        let calls = c.calls();
        assert!(calls.contains("raster_overdraw(112, true, 2)"));
        assert!(calls.contains("set_rasterizer(1, 113)"));
    }

    #[test]
    fn a_frame_draws_the_scene_and_shows() {
        let mut f = record();
        let mut c = fake(&mut f);
        render(&mut c, 1, true, true);
        let order: Vec<&str> = c
            .log
            .iter()
            .map(|l| l.split('(').next().unwrap())
            .filter(|n| *n != "fields" && *n != "rasterizer" && *n != "surface" && *n != "mouse")
            .collect();
        assert_eq!(
            order,
            [
                "frame_starting",
                "scene_starting",
                "lobby_lock",
                "lobby_shown",
                "raster_begin",
                "render_scene",
                "raster_end",
                "lobby_unlock",
                "frame_done",
                "surf_text_unlock",
                "lobby_lock",
                "lobby_shown",
                "raster_show",
                "lobby_unlock"
            ]
        );
        // a lost surface: restored, nothing drawn
        let mut c = fake(&mut f);
        c.answer("raster_begin", &[9]);
        render(&mut c, 1, true, true);
        assert_eq!(c.count("restore_surfaces"), 1);
        assert_eq!(c.count("raster_show"), 0);
    }

    #[test]
    fn the_object_passes_call_each_object_in_order() {
        let mut f = record();
        let mut c = fake(&mut f);
        c.answer("objects_size", &[2, 2, 2]);
        c.answer("object_at", &[5, 6]);
        objects_pass(&mut c, 1, 2);
        let calls = c.calls();
        assert!(calls.starts_with("fields(1)\nrasterizer(1)\nraster_alpha_ref_zero(112, 2)"));
        assert!(calls.contains("object_pass(5, 2)") && calls.contains("object_pass(6, 2)"));
    }
}
