//! The graphics thread object's engine bodies (LLE round 8, from `src/RTS Engine/Graphics/RTSGraphics.cpp`): the
//! graphics thread's construction and teardown, one pass of its loop, its messages, the frame (`Render`), the WON
//! lobby's frame (`RenderLobby`), the render objects' passes, the pause and resume handshakes and the surface chain.
//!
//! LLE/UI round 8 folded the original's pair (RTSGraphics, the engine's abstract base, and EEGraphics, the game's one
//! concrete class) into one class with no virtuals, `EEGraphics` (`ee/EEGraphics.h`); its members are the record
//! [`EeRtsGraphicsFields`], its only base. The six slots EEGraphics overrode (HandleMessage, RestoreSurfaces,
//! FrameStarting, SceneStarting, RenderScene, FrameDone) are direct calls into the game's bodies (gamecpp
//! graphics.rs), which call the engine's here; the render objects are kinds ([`super::render_objects`]). The thread
//! and the events are Rust objects (ee_base ts) reached through their slots; the rasterizer, the surfaces, the mouse
//! and the lobby's frame are one-statement shims of `EEGraphics.cpp` ([`GraphicsCpp`]).
//!
//! The loop's pass is Rust but its `Sleep(1)` stays in the C++ `EEGraphics::Main`: the legacy harness's time shim
//! caps the frame rate at that call by its return address (tools/harness/timeshim.py `RENDER_MAIN`).

use core::ffi::{c_char, c_int, c_void};
use core::ptr::{addr_of, addr_of_mut, read_volatile, write_volatile};

use ee_base::shim::ShimOut;

use crate::rts::{EeCxxGeRasterizer, EeCxxGeSurface, EeCxxRtsMouse, EeCxxTsEvent, EeCxxTsThread, EeCxxUiManager};

/// The graphics thread object's members (`ee/EEGraphics.h`: RTSGraphics' then EEGraphics' own), in the class's order:
/// the class's only base.
#[repr(C)]
#[allow(non_snake_case)]
pub struct EeRtsGraphicsFields {
    /// the rasterizer's screen
    pub mScreen: u32,
    /// message 0x40e: the overdraw display mode
    pub mShowOverdraw: bool,
    pub mL50: i32,
    /// message 0x408 (clearing it redraws the UI)
    pub mB54: bool,
    /// (= true; volatile)
    pub mIsPaused: bool,
    /// PostResume waits for it to clear (volatile)
    pub mIsPausePending: bool,
    /// PostPause waits for it to clear (volatile)
    pub mIsResumePending: bool,
    /// message 0x401: the thread ends
    pub mIsQuitting: bool,
    pub mIsWindowed: bool,
    /// message 0x40a
    pub mIsSlowPlayback: bool,
    /// RenderLobby: the lobby frame packed into the frame surface
    pub mLobbySerial: u32,
    /// RenderLobby: the back buffer's size last given to the lobby
    pub mLobbySecondaryWidth: u32,
    pub mLobbySecondaryHeight: u32,
    /// RenderLobby: `TMGetTime` of the last ShowScene
    pub mLobbyShownTime: u32,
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
    pub mU38: *mut EeCxxGeSurface,
    pub mUIManager: *mut EeCxxUiManager,
    /// RenderLobby: system memory, the lobby frame's size in the back buffer's format
    pub mLobbyFrame: *mut EeCxxGeSurface,
    /// the render objects' kinds in draw order ([`super::render_objects`]; were a `std::vector<RTSRenderObject*>`,
    /// changed by the messages 0x404..0x406)
    pub mRenderObjects: [u8; 16],
    pub mRenderObjectCount: usize,
    /// (EEGraphics' own, named by its ctor's assert) PostMessage50AAndWait waits on it
    pub mMessageQueueDone: *mut EeCxxTsEvent,
    /// message 0x502: FrameStarting and FrameDone lock the world by it (volatile)
    pub mLockMode: i32,
}

/// `pack_row`'s shim: the Graphics Engine's BGRX row packer (the shim's contract: `source` and `row` hold `width`
/// pixels, as the C++ host's call had them).
#[cfg(not(test))]
fn pack_bgrx_row(source: *const u8, row: *mut u8, width: u32, format: u32) {
    if width == 0 {
        return;
    }
    let wide = format <= ee_render::gestate::GEPixelFormatID::kPixelFormatX8R8G8B8 as u32;
    let dst_bytes = width as usize * if wide { 4 } else { 2 };
    // SAFETY: the shim's contract above
    let (src, dst) = unsafe {
        (std::slice::from_raw_parts(source, width as usize * 4), std::slice::from_raw_parts_mut(row, dst_bytes))
    };
    ee_render::ge::pixel::ee_ge_pack_bgrx_row(src, dst, width, format);
}

ee_base::cpp_shims! {
    trait GraphicsCpp;
    fn fields(graphics: usize) -> *mut EeRtsGraphicsFields = rust::fields;
    fn rasterizer(graphics: usize) -> usize = rust::rasterizer;
    fn set_rasterizer(graphics: usize, rasterizer: usize) = rust::set_rasterizer;
    fn surface(graphics: usize) -> usize = rust::surface;
    fn set_surface_field(graphics: usize, surface: usize) = rust::set_surface_field;
    fn u38(graphics: usize) -> usize = rust::u38;
    fn set_u38(graphics: usize, surface: usize) = rust::set_u38;
    fn mouse(graphics: usize) -> usize = rust::mouse;
    fn set_mouse(graphics: usize, mouse: usize) = rust::set_mouse;
    fn ui_manager(graphics: usize) -> usize = rust::ui_manager;
    fn set_ui_manager(graphics: usize, manager: usize) = rust::set_ui_manager;
    fn lobby_frame(graphics: usize) -> usize = rust::lobby_frame;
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
    fn ui_current_form(manager: usize) -> usize = rust::ui_current_form;
    fn ui_redraw_all(manager: usize) = rust::ui_redraw_all;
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
    fn raster_create_surface(rasterizer: usize, screen: u32, description: *const c_void, slot: *mut *mut c_void) -> i32 = crate::rts::ge_direct::raster_create_surface;
    fn surf_attached(surface: usize, index: u32) -> usize = crate::rts::ge_direct::surf_attached;
    fn surf_attached_count(surface: usize) -> u32 = crate::rts::ge_direct::surf_attached_count;
    fn surf_type(surface: usize) -> u32 = crate::rts::ge_direct::surf_type;
    fn surf_text_unlock(surface: usize) = crate::rts::ge_direct::surf_text_unlock;
    fn surf_width(surface: usize) -> u32 = crate::rts::ge_direct::surf_width;
    fn surf_height(surface: usize) -> u32 = crate::rts::ge_direct::surf_height;
    fn surf_pixel_width(surface: usize) -> u32 = crate::rts::ge_direct::surf_pixel_width;
    fn surf_pixel_height(surface: usize) -> u32 = crate::rts::ge_direct::surf_pixel_height;
    fn surf_render_scale(surface: usize) -> f32 = crate::rts::ge_direct::surf_render_scale;
    fn surf_pixel_format(surface: usize) -> u32 = crate::rts::ge_direct::surf_pixel_format;
    fn surf_pixel_depth(surface: usize) -> u32 = crate::rts::ge_direct::surf_pixel_depth;
    fn surf_set_logical_size(surface: usize, width: u32, height: u32) = crate::rts::ge_direct::surf_set_logical_size;
    fn surf_lock(surface: usize) -> i32 = crate::rts::ge_direct::surf_lock;
    fn surf_unlock(surface: usize) = crate::rts::ge_direct::surf_unlock;
    fn surf_memory(surface: usize) -> *mut u8 = crate::rts::ge_direct::surf_memory;
    fn surf_bytes_per_row(surface: usize) -> u32 = crate::rts::ge_direct::surf_bytes_per_row;
    fn surf_dereference(surface: usize) = crate::screens::obj_direct::ref_release;
    fn surf_copy(from: usize, to: usize, source: *mut f32, destination: *mut f32) -> i32 = crate::rts::ge_direct::surf_copy;
    fn pack_row(source: *const u8, row: *mut u8, width: u32, format: u32) = self::pack_bgrx_row;
    fn mouse_begin_frame(mouse: usize) = crate::rts::ge_direct::mouse_begin_frame;
    fn mouse_save_under(mouse: usize, surface: usize) = crate::rts::ge_direct::mouse_save_under;
    fn mouse_draw(mouse: usize, surface: usize) = crate::rts::ge_direct::mouse_draw;
    fn mouse_restore_under(mouse: usize, surface: usize) = crate::rts::ge_direct::mouse_restore_under;
    fn mouse_end_frame(mouse: usize) = crate::rts::ge_direct::mouse_end_frame;
    fn lobby_surface_size(width: ShimOut<c_int>, height: ShimOut<c_int>) = crate::won_glue::entry::lobby_surface_size;
    fn lobby_set_presentation(scale: f32, left: f32, top: f32, width: f32, height: f32) = crate::won_glue::entry::lobby_set_presentation;
    fn lobby_lock_frame(frame: *mut EeRtsLobbyFrame) -> bool = crate::won_glue::entry::lobby_lock_frame;
    fn lobby_unlock_frame() = crate::won_glue::entry::lobby_unlock_frame;
}

/// `EELobbyLockFrame`'s outputs.
#[repr(C)]
#[derive(Clone, Copy, Debug)]
pub struct EeRtsLobbyFrame {
    pub pixels: *const u32,
    pub width: c_int,
    pub height: c_int,
    pub pitch: c_int,
    pub logical_width: c_int,
    pub logical_height: c_int,
    pub serial: u32,
}

impl Default for EeRtsLobbyFrame {
    fn default() -> Self {
        EeRtsLobbyFrame {
            pixels: core::ptr::null(),
            width: 0,
            height: 0,
            pitch: 0,
            logical_width: 0,
            logical_height: 0,
            serial: 0,
        }
    }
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
    fn time(&mut self) -> u32;
    fn sleep(&mut self, milliseconds: u32);
    fn verify(&mut self, ok: bool, line: u32, expression: &'static [u8]);
}

/// The calls [`GraphicsCpp`] answers in Rust: the record's members (the record is the object), the game's bodies
/// (gamecpp graphics.rs: were EEGraphics' overrides), the render objects' list and kinds and the UI manager.
#[cfg(not(test))]
mod rust {
    use super::*;
    use crate::gamecpp::graphics as game;
    use ee_ui::managerobj::EeUiManagerCall;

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
    pub fn ui_current_form(manager: usize) -> usize {
        ee_ui::direct::manager_call(manager as _, EeUiManagerCall::CurrentForm, 0, 0, 0) as usize
    }
    pub fn ui_redraw_all(manager: usize) {
        ee_ui::direct::manager_call(manager as _, EeUiManagerCall::RedrawAll, 0, 0, 0);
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
    pub fn u38(graphics: usize) -> usize {
        g(graphics).mU38 as usize
    }
    pub fn set_u38(graphics: usize, surface: usize) {
        g(graphics).mU38 = core::ptr::with_exposed_provenance_mut(surface);
    }
    pub fn mouse(graphics: usize) -> usize {
        g(graphics).mMouse as usize
    }
    pub fn set_mouse(graphics: usize, mouse: usize) {
        g(graphics).mMouse = core::ptr::with_exposed_provenance_mut(mouse);
    }
    pub fn ui_manager(graphics: usize) -> usize {
        g(graphics).mUIManager as usize
    }
    pub fn set_ui_manager(graphics: usize, manager: usize) {
        g(graphics).mUIManager = core::ptr::with_exposed_provenance_mut(manager);
    }
    pub fn lobby_frame(graphics: usize) -> usize {
        g(graphics).mLobbyFrame as usize
    }
}

const OK: i32 = 0;
/// `kErrorFailed`: the surfaces were lost.
const FAILED: i32 = 9;
/// `kSurfaceZBuffer`.
const SURFACE_Z_BUFFER: u32 = 3;
/// `kSurfaceSystemMemory`.
const SURFACE_SYSTEM_MEMORY: u32 = 4;
const MESSAGE_QUIT: u32 = 0x401;

/// The surface the mouse restores (`mU38`): the last of the chain before a z-buffer.
fn surface_chain<C: GraphicsCpp>(c: &mut C, graphics: usize, first: usize) {
    let mut s = first;
    while s != 0 {
        c.set_u38(graphics, s);
        if c.surf_attached_count(s) == 0 {
            break;
        }
        let next = c.surf_attached(s, 0);
        if c.surf_type(next) == SURFACE_Z_BUFFER {
            break;
        }
        s = c.surf_attached(s, 0);
    }
}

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

/// `RTSGraphics::RTSGraphics`: the events, the members, the surface chain, the thread (waited for).
#[allow(clippy::too_many_arguments)]
pub fn construct<C: GraphicsCpp, P: GraphicsPlat>(
    c: &mut C,
    p: &mut P,
    graphics: usize,
    rasterizer: usize,
    screen: u32,
    mouse: usize,
    ui_manager: usize,
    full_screen: bool,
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
    c.set_surface_field(graphics, surface);
    c.set_mouse(graphics, mouse);
    c.set_ui_manager(graphics, ui_manager);
    f.mScreen = screen;
    f.mL50 = 0;
    f.mB54 = false;
    f.mIsPaused = true;
    f.mIsQuitting = false;
    f.mIsPausePending = false;
    f.mIsResumePending = false;
    f.mIsWindowed = !full_screen;
    f.mIsSlowPlayback = false;
    f.mShowOverdraw = false;
    f.mLobbySerial = 0;
    f.mLobbySecondaryWidth = 0;
    f.mLobbySecondaryHeight = 0;
    f.mLobbyShownTime = 0;
    f.mLobbyFrame = core::ptr::null_mut();
    // the render objects' list empty and EEGraphics' own members cleared before the thread starts (the C++
    // object's record is not zeroed; EEGraphics' constructor body, gamecpp render_to.rs, makes the event)
    f.mRenderObjectCount = 0;
    f.mMessageQueueDone = core::ptr::null_mut();
    vol_write(&mut f.mLockMode, 0);
    surface_chain(c, graphics, surface);
    let r = p.thread_new(&mut f.mThread, graphics);
    let thread = f.mThread.cast();
    p.verify(r == OK, 111, b"TSScheduler::CreateThread(this->mThread, RTSGraphics::Main, (void*)this) == keseOK");
    let r = p.thread_set_priority(thread, priority);
    p.verify(r == OK, 112, b"this->mThread->SetPriority(inThreadPriority) == keseOK");
    p.event_wait(f.mThreadCreated.cast());
    p.thread_set_name(thread, c.thread_name());
}

/// `RTSGraphics::~RTSGraphics`: the lobby frame dereferenced, the events and the thread destroyed.
pub fn destruct<C: GraphicsCpp, P: GraphicsPlat>(c: &mut C, p: &mut P, graphics: usize) {
    let f = gf(c, graphics);
    let frame = c.lobby_frame(graphics);
    if frame != 0 {
        c.surf_dereference(frame);
        f.mLobbyFrame = core::ptr::null_mut();
    }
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

/// One pass of `RTSGraphics::Main`'s loop (its `Sleep(1)` is the C++'s): false when the thread is to end (the done
/// event set). A message is handled; then, unless paused, quitting or the headless simulation, the mouse is updated
/// and a frame rendered, or the lobby's frame while the lobby is shown.
pub fn main_pass<C: GraphicsCpp, P: GraphicsPlat>(c: &mut C, p: &mut P, graphics: usize) -> bool {
    let f = gf(c, graphics);
    if vol_read(&f.mIsQuitting) {
        p.event_set(f.mThreadDone.cast());
        return false;
    }
    let (mut message, mut first, mut second) = (0u32, 0usize, 0usize);
    let r = p.thread_receive(f.mThread.cast(), &mut message, &mut first, &mut second);
    p.fp_check24();
    if r == OK {
        c.handle_message(graphics, message, first, second);
    }
    let paused = vol_read(&f.mIsPaused);
    if !c.sim_mode() && !c.lobby_shown() && !paused && !vol_read(&f.mIsQuitting) {
        c.mouse_input_enter();
        c.mouse_refresh_xy();
        c.mouse_update();
        c.mouse_input_leave();
        c.render(graphics, true, true);
    } else if !c.sim_mode() && c.lobby_shown() && !vol_read(&f.mIsQuitting) {
        #[cfg(not(test))]
        if crate::iced_ui::lobby_covered() {
            render_iced_lobby(c, graphics);
            return true;
        }
        render_lobby(c, p, graphics);
    }
    true
}

/// The WON lobby while an iced screen stands in for its windows (docs/progress/iced-migration-plan.md phase 2
/// item 4): the lobby's own frame is not shown; the back buffer is cleared, the iced screen drawn and the game's
/// pointer on top, each pass, as `render` does for the game's screens.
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
        0x409 => c.set_ui_manager(graphics, first),
        0x408 => {
            f.mB54 = on;
            let m = c.ui_manager(graphics);
            if !f.mB54 && m != 0 && c.ui_current_form(m) != 0 {
                c.ui_redraw_all(m);
            }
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
    // the frame through the new renderer (render.engine; docs/progress/renderer-simplification-plan.md)
    #[cfg(not(test))]
    super::frame::begin();
    let f = gf(c, graphics);
    let screen = f.mScreen;
    let rasterizer = c.rasterizer(graphics);
    c.frame_starting(graphics);
    c.scene_starting(graphics);
    if f.mShowOverdraw {
        c.raster_clear_view(rasterizer, screen);
    }
    c.lobby_lock();
    let mut result = 5;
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
    let surface = c.surface(graphics);
    c.surf_text_unlock(surface);
    if result == OK {
        // an iced screen into the frame, under the pointer (docs/progress/iced-migration-plan.md)
        #[cfg(not(test))]
        crate::iced_ui::draw_frame();
        let mouse = c.mouse(graphics);
        #[cfg(not(test))]
        if draw_mouse {
            super::frame::draw_pointer(mouse);
        }
        #[cfg(test)]
        if draw_mouse {
            c.mouse_begin_frame(mouse);
            let surface = c.surface(graphics);
            c.mouse_save_under(mouse, surface);
            let surface = c.surface(graphics);
            c.mouse_draw(mouse, surface);
        }
        if show_scene {
            c.lobby_lock();
            if !c.lobby_shown() {
                c.raster_show(rasterizer, screen);
            }
            c.lobby_unlock();
        }
        #[cfg(test)]
        if draw_mouse {
            let u38 = c.u38(graphics);
            c.mouse_restore_under(mouse, u38);
            c.mouse_end_frame(mouse);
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

/// `RTSGraphics::RenderLobby` (port): the WON lobby's frame packed into a system-memory surface in the back buffer's
/// format, copied letterboxed (the largest 4:3 rectangle of whole back-buffer pixels, centred) to the back buffer and
/// shown; an unchanged frame is shown again every 100 ms. The lobby's pixel scale is the letterbox's height in
/// pixels over the lobby's logical height, from 1 to 4. Lock order: the lobby lock, then the lobby's frame lock.
pub fn render_lobby<C: GraphicsCpp, P: GraphicsPlat>(c: &mut C, p: &mut P, graphics: usize) {
    let f = gf(c, graphics);
    let screen = f.mScreen;
    let rasterizer = c.rasterizer(graphics);
    let target = c.raster_secondary(rasterizer, screen);
    if target == 0 {
        return;
    }
    let mut changed = false;
    c.lobby_lock();
    if c.surf_width(target) != f.mLobbySecondaryWidth || c.surf_height(target) != f.mLobbySecondaryHeight {
        f.mLobbySecondaryWidth = c.surf_width(target);
        f.mLobbySecondaryHeight = c.surf_height(target);
        changed = true;
    }
    let scale = if c.surf_render_scale(target) > 0.0 { c.surf_render_scale(target) } else { 1.0 };
    let target_width = c.surf_width(target) as i32;
    let target_height = c.surf_height(target) as i32;
    let (mut lobby_width, mut lobby_height) = (0 as c_int, 0 as c_int);
    c.lobby_surface_size(ShimOut::of(&mut lobby_width), ShimOut::of(&mut lobby_height));
    let units = (target_width / 4).min(target_height / 3).max(1);
    let (box_width, box_height) = (units * 4, units * 3);
    let (box_left, box_top) = ((target_width - box_width) / 2, (target_height - box_height) / 2);
    // the original's std::max(1, std::min(x, 4)), min then max (clamp panics on no input here, but keep the shape)
    #[allow(clippy::manual_clamp)]
    let pixel_scale = (box_height as f32 * scale / lobby_height as f32).min(4.0).max(1.0);
    c.lobby_set_presentation(
        pixel_scale,
        box_left as f32 / target_width as f32,
        box_top as f32 / target_height as f32,
        box_width as f32 / target_width as f32,
        box_height as f32 / target_height as f32,
    );
    let mut frame = EeRtsLobbyFrame::default();
    if c.lobby_lock_frame(&mut frame) {
        let mut lobby = c.lobby_frame(graphics);
        if lobby != 0
            && (c.surf_pixel_width(lobby) != frame.width as u32
                || c.surf_pixel_height(lobby) != frame.height as u32
                || c.surf_width(lobby) != frame.logical_width as u32
                || c.surf_height(lobby) != frame.logical_height as u32
                || c.surf_pixel_format(lobby) != c.surf_pixel_format(target))
        {
            c.surf_dereference(lobby);
            f.mLobbyFrame = core::ptr::null_mut();
            lobby = 0;
        }
        if lobby == 0 && frame.width > 0 && frame.height > 0 && frame.logical_width > 0 && frame.logical_height > 0 {
            let description = ee_render::ge::texobj::EeGeSurfaceDescription {
                kind: SURFACE_SYSTEM_MEMORY,
                pixel_format: c.surf_pixel_format(target),
                surface_volatility: 0,
                width: frame.width as u32,
                height: frame.height as u32,
                m14: 0,
                mip_level_count: 0,
                pixel_depth: c.surf_pixel_depth(target),
                is_3d_renderable: false,
                is_transparency_enabled: false,
                no_alpha: false,
            };
            let slot = core::ptr::from_mut(&mut f.mLobbyFrame).cast();
            let d = core::ptr::from_ref(&description).cast::<c_void>();
            if c.raster_create_surface(rasterizer, screen, d, slot) != OK {
                f.mLobbyFrame = core::ptr::null_mut();
            } else {
                let made = c.lobby_frame(graphics);
                c.surf_set_logical_size(made, frame.logical_width as u32, frame.logical_height as u32);
            }
            lobby = c.lobby_frame(graphics);
            changed = true;
        }
        if lobby != 0 && (changed || frame.serial != f.mLobbySerial) && c.surf_lock(lobby) == OK {
            let mut row = c.surf_memory(lobby);
            let format = c.surf_pixel_format(lobby);
            let source = frame.pixels as *const u8;
            for y in 0..frame.height {
                c.pack_row(source.wrapping_add(y as usize * frame.pitch as usize), row, frame.width as u32, format);
                row = row.wrapping_add(c.surf_bytes_per_row(lobby) as usize);
            }
            c.surf_unlock(lobby);
            f.mLobbySerial = frame.serial;
            changed = true;
        }
        c.lobby_unlock_frame();
    }
    let time = p.time();
    let lobby = c.lobby_frame(graphics);
    if lobby != 0 && (changed || time.wrapping_sub(f.mLobbyShownTime) >= 100) {
        // GERectangle's storage order: bottom, left, right, top
        let mut source = [c.surf_height(lobby) as f32, 0.0, c.surf_width(lobby) as f32, 0.0];
        let mut destination =
            [(box_top + box_height) as f32, box_left as f32, (box_left + box_width) as f32, box_top as f32];
        if box_left > 0 || box_top > 0 {
            c.raster_clear_rect(rasterizer, target_width as f32, target_height as f32, screen);
        }
        let mut r = c.surf_copy(lobby, target, source.as_mut_ptr(), destination.as_mut_ptr());
        if r == OK {
            r = c.raster_show(rasterizer, screen);
        }
        if r == FAILED {
            c.restore_surfaces(graphics);
        }
        f.mLobbyShownTime = time;
    }
    c.lobby_unlock();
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

/// `RTSGraphics::SetSurface`: the surface drawn on and the mouse's restore surface (the chain's last before the
/// z-buffer).
pub fn set_surface<C: GraphicsCpp>(c: &mut C, graphics: usize, surface: usize) {
    c.set_surface_field(graphics, surface);
    surface_chain(c, graphics, surface);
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
    fn time(&mut self) -> u32 {
        ee_base::time::ee_time_get() as u32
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
pub fn construct_direct(
    graphics: usize,
    rasterizer: usize,
    screen: u32,
    mouse: usize,
    ui_manager: usize,
    full_screen: bool,
    priority: i32,
) {
    construct(&mut Ffi, &mut Plat, graphics, rasterizer, screen, mouse, ui_manager, full_screen, priority);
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
            mL50: 0,
            mB54: false,
            mIsPaused: true,
            mIsPausePending: false,
            mIsResumePending: false,
            mIsQuitting: false,
            mIsWindowed: false,
            mIsSlowPlayback: false,
            mLobbySerial: 0,
            mLobbySecondaryWidth: 0,
            mLobbySecondaryHeight: 0,
            mLobbyShownTime: 0,
            mThread: core::ptr::null_mut(),
            mRasterizer: core::ptr::null_mut(),
            mRenderNow: core::ptr::null_mut(),
            mThreadCreated: core::ptr::null_mut(),
            mThreadDone: core::ptr::null_mut(),
            mMouse: core::ptr::null_mut(),
            mSurface: core::ptr::null_mut(),
            mU38: core::ptr::null_mut(),
            mUIManager: core::ptr::null_mut(),
            mLobbyFrame: core::ptr::null_mut(),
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
    fn the_surface_chain_stops_before_the_z_buffer() {
        let mut f = record();
        let mut c = fake(&mut f);
        // 0x10 -> 0x11 (attached: 0x12, a z-buffer)
        c.answer("surf_attached_count", &[1, 1]);
        c.answer("surf_attached", &[0x11, 0x11, 0x12]);
        c.answer("surf_type", &[0, 3]);
        set_surface(&mut c, 1, 0x10);
        let sets: Vec<_> = c.log.iter().filter(|l| l.starts_with("set_u38")).cloned().collect();
        assert_eq!(sets, ["set_u38(1, 16)", "set_u38(1, 17)"]);
    }

    #[test]
    fn messages_set_the_flags_and_call_the_rasterizer() {
        let mut f = record();
        let mut c = fake(&mut f);
        c.answer("ui_manager", &[0x60]);
        c.answer("ui_current_form", &[0x61]);
        handle_message(&mut c, 1, 0x403, 0, 0);
        handle_message(&mut c, 1, 0x40e, 7, 0);
        handle_message(&mut c, 1, 0x407, 0x71, 5);
        handle_message(&mut c, 1, 0x408, 0, 0);
        handle_message(&mut c, 1, 0x401, 0, 0);
        assert!(!f.mIsPaused);
        assert!(f.mShowOverdraw);
        assert_eq!(f.mScreen, 5);
        assert!(f.mIsQuitting);
        let calls = c.calls();
        assert!(calls.contains("raster_overdraw(112, true, 2)"));
        assert!(calls.contains("set_rasterizer(1, 113)"));
        assert!(calls.contains("ui_redraw_all(96)"));
    }

    #[test]
    fn a_frame_draws_the_scene_the_mouse_and_shows() {
        let mut f = record();
        let mut c = fake(&mut f);
        c.answer("u38", &[0x81]);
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
                "mouse_begin_frame",
                "mouse_save_under",
                "mouse_draw",
                "lobby_lock",
                "lobby_shown",
                "raster_show",
                "lobby_unlock",
                "u38",
                "mouse_restore_under",
                "mouse_end_frame"
            ]
        );
        // a lost surface: restored, nothing drawn
        let mut c = fake(&mut f);
        c.answer("raster_begin", &[9]);
        render(&mut c, 1, true, true);
        assert_eq!(c.count("restore_surfaces"), 1);
        assert_eq!(c.count("mouse_draw"), 0);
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
