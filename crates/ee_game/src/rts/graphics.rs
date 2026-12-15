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
use core::sync::atomic::{AtomicBool, AtomicI32, AtomicU8, Ordering};
use ee_base::ts::{PlatHost, ScopedEvent};
use std::sync::{Arc, Mutex};

use crate::rts::{EeCxxGeRasterizer, EeCxxGeSurface, EeCxxRtsMouse};

/// A new graphics worker starts paused. Post and acknowledge use the same
/// state, independent of the mutable render record and its lifetime.
struct PauseState {
    paused: AtomicBool,
    pause_pending: AtomicBool,
    resume_pending: AtomicBool,
}

impl Default for PauseState {
    fn default() -> Self {
        Self { paused: true.into(), pause_pending: false.into(), resume_pending: false.into() }
    }
}

impl PauseState {
    fn paused(&self) -> bool {
        self.paused.load(Ordering::Acquire)
    }

    /// Callers serialize requests on the queue. A conflicting request must
    /// wait until the graphics thread has handled the previous one.
    fn request(&self, pause: bool) -> bool {
        let (pending, opposite) = if pause {
            (&self.pause_pending, &self.resume_pending)
        } else {
            (&self.resume_pending, &self.pause_pending)
        };
        if opposite.load(Ordering::Acquire) {
            return false;
        }
        pending.store(true, Ordering::Release);
        true
    }

    fn acknowledge(&self, pause: bool) {
        self.paused.store(pause, Ordering::Release);
        let pending = if pause { &self.pause_pending } else { &self.resume_pending };
        pending.store(false, Ordering::Release);
    }
}

/// The physics, save and graphics threads may use these signals concurrently.
/// A waiter keeps its own reference and never holds the sender lock while waiting.
#[derive(Default)]
pub(crate) struct GraphicsSignals {
    pause: PauseState,
    render_now: Option<ScopedEvent>,
    created: Option<ScopedEvent>,
    done: Option<ScopedEvent>,
    pub(crate) queue_done: Option<ScopedEvent>,
    pub(crate) lock_mode: AtomicI32,
}

pub(crate) fn signals(graphics: usize) -> Option<Arc<GraphicsSignals>> {
    SENDER
        .lock()
        .unwrap_or_else(|e| e.into_inner())
        .as_ref()
        .filter(|sender| sender.address == graphics)
        .map(|sender| Arc::clone(&sender.state))
}

#[cfg(not(test))]
pub(crate) fn signal_render_now(graphics: usize) {
    if let Some(state) = signals(graphics) {
        if let Some(event) = &state.render_now {
            event.set(&PlatHost);
        }
    }
}

pub(crate) fn wait_render_now(graphics: usize) {
    if let Some(state) = signals(graphics) {
        if let Some(event) = &state.render_now {
            event.wait(&PlatHost, u32::MAX);
        }
    }
}

/// Hold the scheduler registration through a post. Removing this sender
/// before freeing the platform handles also excludes late posts.
struct GraphicsSender {
    address: usize,
    thread: Arc<ee_base::ts::EeTsThread>,
    state: Arc<GraphicsSignals>,
    stopping: bool,
}

static SENDER: Mutex<Option<GraphicsSender>> = Mutex::new(None);

pub(crate) fn is_paused() -> bool {
    SENDER.lock().unwrap_or_else(|e| e.into_inner()).as_ref().is_some_and(|s| s.state.pause.paused())
}

impl GraphicsSender {
    fn post(&self, message: u32, (first, second): (usize, usize)) -> i32 {
        if self.stopping {
            return ee_base::ts::EE_TS_NOT_FOUND;
        }
        self.thread.post(&ee_base::ts::PlatHost, message, first as *mut c_void, second as *mut c_void, true)
    }
}

pub(crate) fn request_pause(pause: bool) -> i32 {
    loop {
        {
            let slot = SENDER.lock().unwrap_or_else(|e| e.into_inner());
            let Some(sender) = slot.as_ref() else { return ee_base::ts::EE_TS_NOT_FOUND };
            if sender.stopping {
                return ee_base::ts::EE_TS_NOT_FOUND;
            }
            if sender.state.pause.request(pause) {
                return sender.post(if pause { 0x402 } else { 0x403 }, (0, 0));
            }
        }
        ee_base::plat_core::time::PlatSleep(1);
    }
}

/// Worker-owned graphics data. The queue shares only the synchronization state.
#[derive(Default)]
#[repr(C)]
#[allow(non_snake_case)]
pub struct EeRtsGraphicsFields {
    /// the rasterizer's screen
    pub mScreen: u32,
    /// message 0x40e: the overdraw display mode
    pub mShowOverdraw: bool,
    /// message 0x401: the thread ends
    pub mIsQuitting: bool,
    /// message 0x40a
    pub mIsSlowPlayback: bool,
    signals: Arc<GraphicsSignals>,
    session: Option<(&'static crate::sim_world::WorldCell, Arc<ee_sim::world::game_hooks::SharedWorld>)>,
    /// (named by the ctor's asserts)
    mThread: *mut ee_base::ts::EeTsThread,
    pub mRasterizer: *mut EeCxxGeRasterizer,
    pub mMouse: *mut EeCxxRtsMouse,
    /// the screen's secondary surface
    pub mSurface: *mut EeCxxGeSurface,
    /// the render objects' kinds in draw order ([`super::render_objects`]; were a `std::vector<RTSRenderObject*>`,
    /// changed by the messages 0x404..0x406)
    pub mRenderObjects: [u8; 16],
    pub mRenderObjectCount: usize,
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
    fn thread_new(&mut self, slot: &mut *mut ee_base::ts::EeTsThread, parameter: usize) -> i32;
    fn thread_set_priority(&mut self, thread: *mut c_void, priority: i32) -> i32;
    fn thread_set_name(&mut self, thread: *mut c_void, name: *const c_char);
    fn thread_receive(&mut self, thread: *mut c_void, message: &mut u32, first: &mut usize, second: &mut usize) -> i32;
    fn fp_precision24(&mut self);
    fn fp_check24(&mut self);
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
        let &(owner, ref shared) = gf(&mut Ffi, graphics).session.as_ref().expect("graphics session");
        let session = Arc::clone(shared);
        game::ee_gamecpp_gfx_handle_message(owner, &session, g, message as u32, a, b)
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
        objects_pass_direct(graphics, 1)
    }
    pub fn render_scene(graphics: usize) {
        objects_pass_direct(graphics, 2)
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

/// `RTSGraphics::RTSGraphics`: the events, the members, the thread (waited for).
#[allow(clippy::too_many_arguments)]
pub fn construct<C: GraphicsCpp, P: GraphicsPlat>(
    c: &mut C,
    p: &mut P,
    session: (&'static crate::sim_world::WorldCell, Arc<ee_sim::world::game_hooks::SharedWorld>),
    graphics: usize,
    rasterizer: usize,
    screen: u32,
    mouse: usize,
    priority: i32,
) {
    let render_now = ScopedEvent::create(false).ok();
    p.verify(render_now.is_some(), 72, b"TSScheduler::CreateEvent(this->mRenderNow, false) == keseOK");
    let created = ScopedEvent::create(true).ok();
    p.verify(created.is_some(), 73, b"TSScheduler::CreateEvent(this->mThreadCreated) == keseOK");
    let done = ScopedEvent::create(true).ok();
    p.verify(done.is_some(), 74, b"TSScheduler::CreateEvent(this->mThreadDone) == keseOK");
    let queue_done = ScopedEvent::create(true).ok();
    if queue_done.is_none() {
        crate::gamecpp::gameops_direct::verify(0, &[0, 78], &[]);
    }
    let state = Arc::new(GraphicsSignals { render_now, created, done, queue_done, ..Default::default() });
    c.set_rasterizer(graphics, rasterizer);
    let surface = c.raster_secondary(rasterizer, screen);
    set_surface(c, graphics, surface);
    c.set_mouse(graphics, mouse);
    let f = gf(c, graphics);
    f.session = Some(session);
    f.mScreen = screen;
    f.signals = Arc::clone(&state);
    f.mIsQuitting = false;
    f.mIsSlowPlayback = false;
    f.mShowOverdraw = false;
    f.mRenderObjectCount = 0;
    let r = p.thread_new(&mut f.mThread, graphics);
    let thread = f.mThread.cast();
    p.verify(r == OK, 111, b"TSScheduler::CreateThread(this->mThread, RTSGraphics::Main, (void*)this) == keseOK");
    let r = p.thread_set_priority(thread, priority);
    p.verify(r == OK, 112, b"this->mThread->SetPriority(inThreadPriority) == keseOK");
    if let Some(created) = &state.created {
        created.wait(&PlatHost, u32::MAX);
    }
    p.thread_set_name(thread, c.thread_name());
    #[cfg(not(test))]
    {
        let thread = ee_base::ts::SCHEDULER.lookup(thread.cast()).expect("registered graphics thread");
        *SENDER.lock().unwrap_or_else(|e| e.into_inner()) =
            Some(GraphicsSender { address: graphics, thread, state, stopping: false });
    }
}

/// `RTSGraphics::~RTSGraphics` destroys the events and the thread.
fn destruct<C: GraphicsCpp>(c: &mut C, graphics: usize, stop: impl FnOnce(*mut c_void)) {
    let f = gf(c, graphics);
    f.signals = Arc::default();
    stop(f.mThread.cast());
    gf(c, graphics).session = None;
}

/// `RTSGraphics::Main`'s start: the creation event set, single precision.
pub fn main_start<C: GraphicsCpp, P: GraphicsPlat>(c: &mut C, p: &mut P, graphics: usize) {
    let state = Arc::clone(&gf(c, graphics).signals);
    if let Some(created) = &state.created {
        created.set(&PlatHost);
    }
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
    if f.signals.pause.paused() || f.mIsQuitting || c.sim_mode() || !redraw.take() {
        return None;
    }
    Some(if c.lobby_shown() { Frame::Lobby } else { Frame::Game })
}

/// One pass of `RTSGraphics::Main`'s loop (its `Sleep(1)` is the C++'s): false when the thread is to end (the done
/// event set). Always service messages, including pause acknowledgments and offscreen captures while
/// minimized. Only normal game and lobby frames are paced by window redraws.
pub fn main_pass<C: GraphicsCpp, P: GraphicsPlat>(c: &mut C, p: &mut P, graphics: usize) -> bool {
    let f = gf(c, graphics);
    if f.mIsQuitting {
        crate::iced_ui::release_graphics_runtime();
        let state = Arc::clone(&f.signals);
        if let Some(done) = &state.done {
            done.set(&PlatHost);
        }
        return false;
    }
    let (mut message, mut first, mut second) = (0u32, 0usize, 0usize);
    let r = p.thread_receive(f.mThread.cast(), &mut message, &mut first, &mut second);
    p.fp_check24();
    if r == OK {
        c.handle_message(graphics, message, first, second);
    }
    // The message handler may have mutated the graphics record.
    let f = gf(c, graphics);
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
        0x402 => f.signals.pause.acknowledge(true),
        0x403 => f.signals.pause.acknowledge(false),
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
fn objects_pass<C: GraphicsCpp>(c: &mut C, graphics: usize, which: u32, mut visit: impl FnMut(u8, u32)) {
    if which == 2 {
        let screen = gf(c, graphics).mScreen;
        let r = c.rasterizer(graphics);
        c.raster_alpha_ref_zero(r, screen);
    }
    let mut i = 0;
    while i < c.objects_size(graphics) {
        let o = c.object_at(graphics, i);
        visit(o as u8, which);
        i += 1;
    }
}

/// `RTSGraphics::Shutdown`: the quit posted, then waited for.
#[cfg(not(test))]
fn shutdown(graphics: usize) {
    // Queue quit and close admissions atomically: a later capture or queue
    // barrier cannot be accepted behind the worker's last message.
    let state = {
        let mut slot = SENDER.lock().unwrap_or_else(|e| e.into_inner());
        let Some(sender) = slot.as_mut().filter(|s| s.address == graphics) else { return };
        if !sender.stopping {
            if sender.post(MESSAGE_QUIT, (0, 0)) != OK {
                return;
            }
            sender.stopping = true;
        }
        Arc::clone(&sender.state)
    };
    if let Some(done) = &state.done {
        done.wait(&PlatHost, u32::MAX);
    }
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
    fn thread(thread: *mut c_void) -> Arc<ee_base::ts::EeTsThread> {
        ee_base::ts::SCHEDULER.lookup(thread.cast()).expect("registered graphics thread")
    }
}

#[cfg(not(test))]
impl GraphicsPlat for Plat {
    fn thread_new(&mut self, slot: &mut *mut ee_base::ts::EeTsThread, parameter: usize) -> i32 {
        ee_base::ts::SCHEDULER.create_rust_thread_into(
            &ee_base::ts::PlatHost,
            slot,
            ee_rtsgcpp_main,
            parameter as *mut c_void,
            0,
            false,
        )
    }
    fn thread_set_priority(&mut self, thread: *mut c_void, priority: i32) -> i32 {
        Self::thread(thread).set_priority(&ee_base::ts::PlatHost, priority)
    }
    fn thread_set_name(&mut self, thread: *mut c_void, _name: *const c_char) {
        Self::thread(thread).set_name(crate::rts::ge_direct::graphics_thread_name_str().as_bytes());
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
pub fn construct_direct(
    owner: &'static crate::sim_world::WorldCell,
    shared: Arc<ee_sim::world::game_hooks::SharedWorld>,
    graphics: usize,
    rasterizer: usize,
    screen: u32,
    mouse: usize,
    priority: i32,
) {
    construct(&mut Ffi, &mut Plat, (owner, shared), graphics, rasterizer, screen, mouse, priority);
    crate::gamecpp::render_to::register_viewport(true);
}

/// `EEGraphics::~EEGraphics`: the game's teardown, then RTSGraphics'.
#[cfg(not(test))]
pub fn destruct_direct(graphics: usize) {
    SENDER.lock().unwrap_or_else(|e| e.into_inner()).take_if(|s| s.address == graphics);
    crate::gamecpp::render_to::register_viewport(false);
    crate::gamecpp::render_object::ee_gamecpp_ro_release_scene();
    destruct(&mut Ffi, graphics, |thread| {
        ee_base::ts::SCHEDULER.destroy_thread(&ee_base::ts::PlatHost, thread.cast());
    })
}

/// `RTSGraphics::RestoreSurfaces`: the screen's surfaces restored (the game's restore, gamecpp graphics.rs, calls it
/// first).
#[cfg(not(test))]
pub fn restore_surfaces_direct(graphics: usize) -> i32 {
    let f = gf(&mut Ffi, graphics);
    Ffi.raster_restore_all(f.mRasterizer as usize, f.mScreen)
}

/// A message posted to the graphics thread (`mThread->Post(message, first, second, true)`); the post's result.
pub(crate) fn post_direct(graphics: usize, message: u32, params: (usize, usize)) -> i32 {
    let slot = SENDER.lock().unwrap_or_else(|e| e.into_inner());
    slot.as_ref()
        .filter(|sender| sender.address == graphics)
        .map_or(ee_base::ts::EE_TS_NOT_FOUND, |sender| sender.post(message, params))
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
    let (owner, session) = gf(&mut Ffi, graphics).session.clone().expect("graphics session");
    objects_pass(&mut Ffi, graphics, which, |kind, pass| crate::rts::render_objects::pass(owner, &session, kind, pass))
}

/// `RTSGraphics::Shutdown`.
#[cfg(not(test))]
pub fn shutdown_direct(graphics: usize) {
    shutdown(graphics)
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
            signals: Arc::default(),
            session: None,
            mIsQuitting: false,
            mIsSlowPlayback: false,
            mThread: core::ptr::null_mut(),
            mRasterizer: core::ptr::null_mut(),
            mMouse: core::ptr::null_mut(),
            mSurface: core::ptr::null_mut(),
            mRenderObjects: [0; 16],
            mRenderObjectCount: 0,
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
    fn a_physics_signal_survives_worker_release_and_resets_after_one_wait() {
        let mut f = record();
        f.signals = Arc::new(GraphicsSignals {
            render_now: Some(ScopedEvent::create(false).unwrap()),
            queue_done: Some(ScopedEvent::create(true).unwrap()),
            ..Default::default()
        });
        let waiter = Arc::clone(&f.signals);
        let sender = Arc::clone(&f.signals);
        drop(f);
        let worker = std::thread::spawn(move || {
            sender.render_now.as_ref().unwrap().set(&PlatHost);
            sender.queue_done.as_ref().unwrap().set(&PlatHost);
        });
        worker.join().unwrap();
        let render = waiter.render_now.as_ref().unwrap();
        assert_eq!(render.wait(&PlatHost, 0), ee_base::ts::EE_TS_OK);
        assert_eq!(render.wait(&PlatHost, 0), ee_base::ts::EE_TS_TIMEOUT);
        let queue = waiter.queue_done.as_ref().unwrap();
        assert_eq!(queue.wait(&PlatHost, 0), ee_base::ts::EE_TS_OK);
        assert_eq!(queue.wait(&PlatHost, 0), ee_base::ts::EE_TS_OK);
    }

    #[test]
    fn unregistered_graphics_rejects_posts_without_touching_a_thread() {
        assert_eq!(post_direct(0, 0x407, (0, 0)), ee_base::ts::EE_TS_NOT_FOUND);
        assert_eq!(request_pause(true), ee_base::ts::EE_TS_NOT_FOUND);
        assert!(!is_paused());
    }

    #[test]
    fn opposite_requests_wait_for_the_graphics_thread_to_acknowledge() {
        let mut f = record();
        let mut c = fake(&mut f);
        let state = Arc::clone(&f.signals);
        let pause = &state.pause;
        assert!(pause.paused());
        assert!(pause.request(false));
        assert!(!pause.request(true));
        handle_message(&mut c, 1, 0x403, 0, 0);
        assert!(!pause.paused());
        assert!(pause.request(true));
        assert!(!pause.request(false));
        handle_message(&mut c, 1, 0x402, 0, 0);
        assert!(pause.paused());
        assert!(pause.request(false));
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
        assert!(!f.signals.pause.paused());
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
    fn graphics_releases_its_session_after_the_worker_stops() {
        let mut f = record();
        let session = Arc::default();
        let weak = Arc::downgrade(&session);
        f.session = Some((crate::sim_world::cell(), session));
        let waiter = Arc::clone(&f.signals);
        let mut c = fake(&mut f);
        destruct(&mut c, 1, |_| assert!(weak.upgrade().is_some()));
        assert!(weak.upgrade().is_none());
        drop(waiter);
    }

    #[test]
    fn the_object_passes_call_each_object_in_order() {
        let mut f = record();
        let mut c = fake(&mut f);
        c.answer("objects_size", &[2, 2, 2]);
        c.answer("object_at", &[5, 6]);
        let mut passes = Vec::new();
        objects_pass(&mut c, 1, 2, |kind, pass| passes.push((kind, pass)));
        let calls = c.calls();
        assert!(calls.starts_with("fields(1)\nrasterizer(1)\nraster_alpha_ref_zero(112, 2)"));
        assert_eq!(passes, [(5, 2), (6, 2)]);
    }
}
