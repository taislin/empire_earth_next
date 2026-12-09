//! The GX facade: safe internal Rust entry points for `dx7::gx` plus the C ABI symbols still imported by `ee_game`.
//! Compiled out of `cargo test` (it imports the platform layer, absent from a test binary).
#![allow(clippy::missing_safety_doc)] // the C-ABI shims follow GX.h's contract

use std::cell::RefCell;
use std::ffi::{c_char, c_void};
use std::sync::{Arc, OnceLock};

use parking_lot::{ReentrantMutex, ReentrantMutexGuard};

use crate::gx::abi::*;
use crate::gx::device::{self, Device, VertexBuffer};
use crate::gx::directdraw::{self, DirectDraw};
use crate::gx::gpu::WgpuBackend;
use crate::gx::gx::*;
use crate::gx::modes;
use crate::gx::plat::RealPlatform;
use crate::gx::surface::SurfaceId;

type GxCore = Gx<WgpuBackend, RealPlatform>;

struct Shared {
    gx: RefCell<GxCore>,
    dds: RefCell<Vec<Option<DirectDraw>>>,
    devices: RefCell<Vec<Option<Device>>>,
    vbs: RefCell<Vec<Option<VertexBuffer>>>,
    /// the new renderer, beside GX's device until it takes the device over (R4)
    renderer: RefCell<crate::renderer::Renderer>,
}
// SAFETY: every access holds GX's lock (below); the wgpu objects themselves are Send, and the opaque handles inside
// are only accessed under the lock.
unsafe impl Send for Shared {}

static GX: OnceLock<ReentrantMutex<Shared>> = OnceLock::new();
static SETTINGS: OnceLock<Arc<DisplaySettings>> = OnceLock::new();

fn settings() -> &'static Arc<DisplaySettings> {
    SETTINGS.get_or_init(Arc::default)
}

fn lock() -> ReentrantMutexGuard<'static, Shared> {
    GX.get_or_init(|| {
        ReentrantMutex::new(Shared {
            gx: RefCell::new(Gx::with_settings(WgpuBackend::default(), RealPlatform, settings().clone())),
            dds: RefCell::new(Vec::new()),
            devices: RefCell::new(Vec::new()),
            vbs: RefCell::new(Vec::new()),
            renderer: RefCell::new(crate::renderer::Renderer::default()),
        })
    })
    .lock()
}

fn with<R>(f: impl FnOnce(&mut GxCore) -> R) -> R {
    let guard = lock();
    let mut gx = guard.gx.borrow_mut();
    f(&mut gx)
}

/// The UI overlay (iced, docs/progress/iced-migration-plan.md): `draw` gets the back buffer of the frame being built
/// ([`Gx::draw_overlay`](crate::gx::gx::Gx::draw_overlay)); false when there is none yet. `draw` must not call GX.
pub fn draw_overlay(draw: &mut dyn FnMut(&crate::gx::gx::OverlayTarget<'_>)) -> bool {
    with(|gx| gx.draw_overlay(draw))
}

/// The new renderer (docs/progress/renderer-simplification-plan.md R2), on the graphics thread. `f` must not call
/// GX's other entry points except through [`draw_into_frame`].
pub fn with_renderer<R>(f: impl FnOnce(&mut crate::renderer::Renderer) -> R) -> R {
    let guard = lock();
    let mut renderer = guard.renderer.borrow_mut();
    f(&mut renderer)
}

/// Runs `f` on the renderer only when GX has an active graphics device (skips headless `ee-sim`,
/// which never initializes DirectDraw / GX).
pub fn with_active_renderer<R>(f: impl FnOnce(&mut crate::renderer::Renderer) -> R) -> Option<R> {
    let shared = GX.get()?;
    let guard = shared.lock();
    if !guard.dds.borrow().iter().any(Option::is_some) {
        return None;
    }
    let mut renderer = guard.renderer.borrow_mut();
    Some(f(&mut renderer))
}

/// Runs `f` on the renderer whenever GX has been initialized — even if DirectDraw is currently torn down
/// (e.g. during a mode switch or shutdown). Returns `None` in headless `ee-sim`, which never initializes GX.
pub fn with_initialized_renderer<R>(f: impl FnOnce(&mut crate::renderer::Renderer) -> R) -> Option<R> {
    let shared = GX.get()?;
    let guard = shared.lock();
    let mut renderer = guard.renderer.borrow_mut();
    Some(f(&mut renderer))
}

/// One of the new renderer's passes at its place in the frame: GX's work so far submitted, then `draw` gets the
/// renderer and the scene's targets (GX's back buffer and z buffer). False when there is no scene yet.
pub fn draw_into_frame(
    draw: &mut dyn FnMut(&mut crate::renderer::Renderer, &crate::renderer::FrameTargets<'_>),
) -> bool {
    let guard = lock();
    let mut renderer = guard.renderer.borrow_mut();
    let mut gx = guard.gx.borrow_mut();
    gx.draw_into_frame(&mut |targets| draw(&mut renderer, targets))
}

/// A line in GX's log (the debugger's output): the renderer's stats.
pub fn log_line(line: &str) {
    with(|gx| gx.log(line));
}

fn alloc_slot<T>(slots: &mut Vec<Option<T>>, value: T) -> *mut c_void {
    if let Some((i, slot)) = slots.iter_mut().enumerate().find(|(_, s)| s.is_none()) {
        *slot = Some(value);
        (i + 1) as *mut c_void
    } else {
        slots.push(Some(value));
        slots.len() as *mut c_void
    }
}

fn slot_idx(handle: *mut c_void) -> usize {
    (handle as usize).checked_sub(1).expect("a live GX handle")
}

fn id(surface: *mut c_void) -> SurfaceId {
    surface_of_handle(surface)
}

/// Runs a present left for this layer: the hook first, outside the state borrow (it may call `test_read_frame`).
fn run_present(guard: &ReentrantMutexGuard<'static, Shared>, outcome: Outcome) -> GxResult {
    if let Some(request) = outcome.present {
        let arguments = guard.gx.borrow().hook_arguments(&request);
        if let Some((hook, window, frame)) = arguments {
            hook(window, frame);
        }
        guard.gx.borrow_mut().present(&request);
    }
    outcome.result
}

// ---- Safe internal Rust API for dx7::gx ----

pub(crate) fn dd_create() -> (GxResult, *mut c_void) {
    let guard = lock();
    let mut gx = guard.gx.borrow_mut();
    if !gx.start() {
        return (GXERR_GENERIC, std::ptr::null_mut());
    }
    let info = gx.plat.display_info();
    let h = alloc_slot(&mut guard.dds.borrow_mut(), DirectDraw::new(&info));
    (GX_OK, h)
}

pub(crate) fn dd_add_ref(dd: *mut c_void) -> u32 {
    let guard = lock();
    let mut dds = guard.dds.borrow_mut();
    let object = dds[slot_idx(dd)].as_mut().expect("live DirectDraw");
    object.references += 1;
    object.references as u32
}

pub(crate) fn dd_release(dd: *mut c_void) -> u32 {
    let guard = lock();
    let mut dds = guard.dds.borrow_mut();
    let idx = slot_idx(dd);
    let object = dds[idx].as_mut().expect("live DirectDraw");
    object.references -= 1;
    let count = object.references;
    if count == 0 {
        dds[idx] = None;
    }
    count as u32
}

pub(crate) fn dd_query_interface(dd: *mut c_void, iid: u32) -> (GxResult, *mut c_void) {
    if iid != GXIID_DIRECT3D7 {
        return (GXERR_UNSUPPORTED, std::ptr::null_mut());
    }
    dd_add_ref(dd);
    (GX_OK, dd)
}

pub(crate) fn dd_get_caps() -> GxCaps {
    GxCaps {
        dwSize: std::mem::size_of::<GxCaps>() as u32,
        dwCaps: GXCAPS_3D as u32,
        dwFXCaps: (GXFXCAPS_BLTARITHSTRETCHY
            | GXFXCAPS_BLTSHRINKX
            | GXFXCAPS_BLTSHRINKY
            | GXFXCAPS_BLTSTRETCHX
            | GXFXCAPS_BLTSTRETCHY) as u32,
    }
}

pub(crate) fn dd_enum_display_modes(mut f: impl FnMut(&GxSurfaceDesc)) -> GxResult {
    let info = RealPlatform.display_info(); // no lock: as the C++
    let sizes = modes::display_mode_sizes(&info);
    for bits in [16, 32] {
        for &(w, h) in &sizes {
            let mode = directdraw::mode_description(w, h, bits);
            f(&mode);
        }
    }
    GX_OK
}

pub(crate) fn dd_get_display_mode(dd: *mut c_void) -> GxSurfaceDesc {
    let guard = lock();
    let dds = guard.dds.borrow();
    dds[slot_idx(dd)].as_ref().expect("live DirectDraw").display_mode()
}

pub(crate) fn dd_set_display_mode(dd: *mut c_void, width: u32, height: u32, bits: u32) -> GxResult {
    let guard = lock();
    let mut dds = guard.dds.borrow_mut();
    let object = dds[slot_idx(dd)].as_mut().expect("live DirectDraw");
    // no mode switch: the game renders at this size and the frame is scaled to the window
    object.mode_width = width as u32;
    object.mode_height = height as u32;
    object.mode_bits = bits as u32;
    GX_OK
}

pub(crate) fn dd_set_cooperative_level(dd: *mut c_void, window: *mut c_void, flags: u32) -> GxResult {
    let guard = lock();
    let mut dds = guard.dds.borrow_mut();
    let object = dds[slot_idx(dd)].as_mut().expect("live DirectDraw");
    object.window = window;
    object.cooperative_flags = flags as u32;
    GX_OK
}

pub(crate) fn dd_create_surface(dd: *mut c_void, desc: &GxSurfaceDesc) -> (GxResult, *mut c_void) {
    let guard = lock();
    let mut gx = guard.gx.borrow_mut();
    let dds = guard.dds.borrow();
    let dd_obj = dds[slot_idx(dd)].as_ref().expect("live DirectDraw");
    match directdraw::create_surface(&mut gx, dd_obj, desc) {
        Ok(sid) => (GX_OK, gx.s(sid).handle),
        Err(error) => (error, std::ptr::null_mut()),
    }
}

pub(crate) fn dd_get_available_vid_mem() -> (u32, u32) {
    (512 << 20, 448 << 20)
}

pub(crate) fn dd_get_device_identifier() -> (String, u32, u32) {
    with(|gx| (format!("wgpu {}", gx.adapter.name), gx.adapter.vendor_id, gx.adapter.device_id))
}

pub(crate) fn dd_enum_devices(mut f: impl FnMut(GxDeviceDesc) -> bool) -> GxResult {
    let caps = GxDeviceDesc {
        dwDevCaps: (GXDEVCAPS_HWRASTERIZATION | GXDEVCAPS_HWTRANSFORMANDLIGHT | GXDEVCAPS_FLOATTLVERTEX) as u32,
        dwDeviceRenderBitDepth: (GXBD_16 | GXBD_32) as u32,
    };
    let _ = f(caps);
    GX_OK
}

pub(crate) fn dd_create_vertex_buffer(fvf: u32, count: u32) -> (GxResult, *mut c_void) {
    let guard = lock();
    let h = alloc_slot(&mut guard.vbs.borrow_mut(), VertexBuffer::new(fvf as u32, count as u32));
    (GX_OK, h)
}

pub(crate) fn dd_create_device(target: *mut c_void) -> (GxResult, *mut c_void) {
    if target.is_null() {
        return (GXERR_INVALIDPARAMS, std::ptr::null_mut());
    }
    let guard = lock();
    let mut gx = guard.gx.borrow_mut();
    let device = directdraw::create_device(&mut gx, id(target));
    let h = alloc_slot(&mut guard.devices.borrow_mut(), device);
    (GX_OK, h)
}

pub(crate) fn surface_release(surface: *mut c_void) -> u32 {
    with(|gx| gx.release(id(surface)) as u32)
}

pub(crate) fn surface_add_attached(surface: *mut c_void, other: *mut c_void) -> GxResult {
    if other.is_null() {
        return GXERR_INVALIDPARAMS;
    }
    with(|gx| gx.add_attached(id(surface), id(other)))
}

pub(crate) fn surface_delete_attached(surface: *mut c_void, other: *mut c_void) -> GxResult {
    if other.is_null() {
        return GXERR_NOTFOUND;
    }
    with(|gx| gx.delete_attached(id(surface), id(other)))
}

pub(crate) fn surface_get_attached(surface: *mut c_void, caps: u32) -> (GxResult, *mut c_void) {
    with(|gx| match gx.get_attached(id(surface), caps) {
        Some(found) => (GX_OK, gx.s(found).handle),
        None => (GXERR_NOTFOUND, std::ptr::null_mut()),
    })
}

pub(crate) fn surface_blt(
    surface: *mut c_void,
    destination: Option<Rect>,
    source: *mut c_void,
    source_rect: Option<Rect>,
    flags: u32,
    fill: u32,
) -> GxResult {
    let guard = lock();
    let source = if source.is_null() { None } else { Some(id(source)) };
    let outcome = guard.gx.borrow_mut().blt(id(surface), destination, source, source_rect, flags, fill);
    run_present(&guard, outcome)
}

pub(crate) fn surface_flip(surface: *mut c_void, flags: u32) -> GxResult {
    let guard = lock();
    let outcome = guard.gx.borrow_mut().flip(id(surface), flags);
    run_present(&guard, outcome)
}

pub(crate) fn surface_lock(surface: *mut c_void, rect: Option<Rect>, flags: u32) -> Result<GxSurfaceDesc, GxResult> {
    with(|gx| {
        let identifier = id(surface);
        match gx.lock(identifier, rect, flags) {
            Ok(memory) => {
                let mut description = gx.surface_desc(identifier);
                description.lpSurface = memory as *mut c_void;
                Ok(description)
            }
            Err(error) => Err(error),
        }
    })
}

pub(crate) fn surface_unlock(surface: *mut c_void) -> GxResult {
    with(|gx| gx.unlock(id(surface)))
}

pub(crate) fn surface_set_color_key(surface: *mut c_void, color: Option<u32>) -> GxResult {
    with(|gx| gx.set_color_key(id(surface), color))
}

pub(crate) fn surface_render_scale(surface: *mut c_void) -> f32 {
    with(|gx| gx.s(id(surface)).scale)
}

pub(crate) unsafe fn gx_surface_draw_text(
    surface: *mut c_void,
    bounds: *const RECT,
    draw: TextCallback,
    context: *mut c_void,
) -> GxResult {
    let guard = lock();
    let job = guard.gx.borrow_mut().draw_text_begin(id(surface), *bounds);
    let mut pending = match job {
        TextJob::Done(result) => return result,
        TextJob::Pending(pending) => pending,
    };
    let (left, top) = (pending.bounds.left, pending.bounds.top);
    let target = pending.font_target();
    // the state borrow is released: the callback may call other GX functions
    let drawn = draw(&target, left as i32, top as i32, context);
    let result = guard.gx.borrow_mut().draw_text_finish(pending, drawn);
    result
}

pub(crate) fn vb_release(buffer: *mut c_void) -> u32 {
    let guard = lock();
    let mut vbs = guard.vbs.borrow_mut();
    let idx = slot_idx(buffer);
    let object = vbs[idx].as_mut().expect("live VertexBuffer");
    object.references -= 1;
    let count = object.references;
    if count == 0 {
        vbs[idx] = None;
    }
    count as u32
}

pub(crate) fn vb_lock(buffer: *mut c_void) -> (*mut c_void, u32) {
    let guard = lock();
    let mut vbs = guard.vbs.borrow_mut();
    let vb = vbs[slot_idx(buffer)].as_mut().expect("live VertexBuffer");
    (vb.vertices.as_mut_ptr() as *mut c_void, (vb.stride * vb.count) as u32)
}

pub(crate) fn device_get_caps() -> GxDeviceDesc {
    GxDeviceDesc {
        dwDevCaps: (GXDEVCAPS_HWRASTERIZATION | GXDEVCAPS_HWTRANSFORMANDLIGHT | GXDEVCAPS_FLOATTLVERTEX) as u32,
        dwDeviceRenderBitDepth: (GXBD_16 | GXBD_32) as u32,
    }
}

pub(crate) fn device_enum_texture_formats(mut f: impl FnMut(&GxPixelFormat) -> bool) -> GxResult {
    for format in directdraw::texture_formats() {
        if f(&format) {
            break;
        }
    }
    GX_OK
}

pub(crate) fn device_release(device: *mut c_void) -> u32 {
    let guard = lock();
    let mut gx = guard.gx.borrow_mut();
    let mut devices = guard.devices.borrow_mut();
    let idx = slot_idx(device);
    let object = devices[idx].as_mut().expect("live Device");
    object.references -= 1;
    let count = object.references;
    if count == 0 {
        device::destroy_device(&mut gx, object);
        devices[idx] = None;
    }
    count as u32
}

pub(crate) fn device_begin_scene() -> GxResult {
    with(device::begin_scene)
}

pub(crate) fn device_set_render_target(device: *mut c_void, target: *mut c_void) -> GxResult {
    if target.is_null() {
        return GXERR_INVALIDPARAMS;
    }
    let guard = lock();
    let mut gx = guard.gx.borrow_mut();
    let mut devices = guard.devices.borrow_mut();
    let dev = devices[slot_idx(device)].as_mut().expect("live Device");
    device::set_render_target(&mut gx, dev, id(target))
}

pub(crate) fn device_set_viewport(device: *mut c_void, viewport: GxViewport) -> GxResult {
    let guard = lock();
    let mut devices = guard.devices.borrow_mut();
    let object = devices[slot_idx(device)].as_mut().expect("live Device");
    object.viewport = viewport;
    object.uniform_dirty = true;
    GX_OK
}

pub(crate) fn device_clear(device: *mut c_void, rects: Option<&[GxRect]>, flags: u32, color: u32, z: f32) -> GxResult {
    let guard = lock();
    let mut gx = guard.gx.borrow_mut();
    let mut devices = guard.devices.borrow_mut();
    let dev = devices[slot_idx(device)].as_mut().expect("live Device");
    device::clear(&mut gx, dev, rects, flags, color, z)
}

pub(crate) fn device_set_transform(device: *mut c_void, state: u32, matrix: &GxMatrix) -> GxResult {
    let guard = lock();
    let mut devices = guard.devices.borrow_mut();
    devices[slot_idx(device)].as_mut().expect("live Device").set_transform(state, matrix)
}

pub(crate) fn device_set_render_state(device: *mut c_void, state: u32, value: u64) -> GxResult {
    let guard = lock();
    let mut devices = guard.devices.borrow_mut();
    devices[slot_idx(device)].as_mut().expect("live Device").set_render_state(state, value)
}

pub(crate) fn device_set_stage_state(device: *mut c_void, stage: u32, state: u32, value: u64) -> GxResult {
    let guard = lock();
    let mut devices = guard.devices.borrow_mut();
    devices[slot_idx(device)].as_mut().expect("live Device").set_stage_state(stage, state, value)
}

pub(crate) fn device_set_texture(device: *mut c_void, stage: u32, texture: *mut c_void) -> GxResult {
    let guard = lock();
    let mut gx = guard.gx.borrow_mut();
    let mut devices = guard.devices.borrow_mut();
    let dev = devices[slot_idx(device)].as_mut().expect("live Device");
    let texture = if texture.is_null() { None } else { Some(id(texture)) };
    device::set_texture(&mut gx, dev, stage, texture)
}

pub(crate) fn device_set_material(device: *mut c_void, material: GxMaterial) -> GxResult {
    let guard = lock();
    let mut devices = guard.devices.borrow_mut();
    let object = devices[slot_idx(device)].as_mut().expect("live Device");
    object.material = material;
    object.uniform_dirty = true;
    GX_OK
}

pub(crate) fn device_set_light(device: *mut c_void, index: u32, light: GxLight) -> GxResult {
    let guard = lock();
    if index >= 8 {
        return GXERR_INVALIDPARAMS;
    }
    let mut devices = guard.devices.borrow_mut();
    let object = devices[slot_idx(device)].as_mut().expect("live Device");
    object.lights[index as usize] = light;
    object.uniform_dirty = true;
    GX_OK
}

pub(crate) fn device_get_light(device: *mut c_void, index: u32) -> Option<GxLight> {
    let guard = lock();
    if index >= 8 {
        return None;
    }
    let devices = guard.devices.borrow();
    Some(devices[slot_idx(device)].as_ref().expect("live Device").lights[index as usize])
}

pub(crate) fn device_light_enable(device: *mut c_void, index: u32, enable: bool) -> GxResult {
    let guard = lock();
    if index >= 8 {
        return GXERR_INVALIDPARAMS;
    }
    let mut devices = guard.devices.borrow_mut();
    let object = devices[slot_idx(device)].as_mut().expect("live Device");
    object.light_on[index as usize] = enable;
    object.uniform_dirty = true;
    GX_OK
}

pub(crate) fn device_draw(
    device: *mut c_void,
    primitive: u32,
    buffer: *mut c_void,
    start: u32,
    count: u32,
    indices: Option<&[u16]>,
) -> GxResult {
    let guard = lock();
    let mut gx = guard.gx.borrow_mut();
    let mut devices = guard.devices.borrow_mut();
    let vbs = guard.vbs.borrow();
    let dev = devices[slot_idx(device)].as_mut().expect("live Device");
    let vb = (!buffer.is_null()).then(|| vbs[slot_idx(buffer)].as_ref().expect("live VertexBuffer"));
    device::draw(&mut gx, dev, primitive, vb, start, count, indices)
}

pub(crate) unsafe fn dd_enumerate(
    callback: unsafe extern "C" fn(*mut c_void, *mut c_char, *mut c_char, *mut c_void, *mut c_void) -> i32,
    context: *mut c_void,
) -> GxResult {
    static PRIMARY_DISPLAY: u8 = 0;
    let mut description = *b"wgpu display\0";
    let mut name = *b"display\0";
    callback(
        std::ptr::null_mut(),
        description.as_mut_ptr() as *mut c_char,
        name.as_mut_ptr() as *mut c_char,
        context,
        &PRIMARY_DISPLAY as *const u8 as *mut c_void,
    );
    GX_OK
}

// ---- C ABI exports still imported by ee_game ----

pub unsafe fn gx_direct_draw_create(out: *mut *mut c_void) -> GxResult {
    let (res, h) = dd_create();
    *out = h;
    res
}

pub unsafe fn gx_direct_draw_release(dd: *mut c_void) -> u32 {
    dd_release(dd)
}

pub unsafe fn gx_direct_draw_set_cooperative_level(dd: *mut c_void, window: *mut c_void, flags: u32) -> GxResult {
    dd_set_cooperative_level(dd, window, flags)
}

pub unsafe fn gx_direct_draw_create_surface(
    dd: *mut c_void,
    desc: *mut GxSurfaceDesc,
    out: *mut *mut c_void,
) -> GxResult {
    let (res, h) = dd_create_surface(dd, &*desc);
    *out = h;
    res
}

pub unsafe fn gx_surface_release(surface: *mut c_void) -> u32 {
    surface_release(surface)
}

pub unsafe fn gx_surface_blt(
    surface: *mut c_void,
    destination: *const RECT,
    source: *mut c_void,
    source_rect: *const RECT,
    flags: u32,
    fx: *const GxBltFx,
) -> GxResult {
    let fill = fx.as_ref().map_or(0, |fx| fx.dwFillColor) as u32;
    surface_blt(surface, destination.as_ref().copied(), source, source_rect.as_ref().copied(), flags as u32, fill)
}

pub unsafe fn gx_surface_lock(
    surface: *mut c_void,
    rect_pointer: *const RECT,
    out: *mut GxSurfaceDesc,
    flags: u32,
) -> GxResult {
    match surface_lock(surface, rect_pointer.as_ref().copied(), flags as u32) {
        Ok(description) => {
            *out = description;
            GX_OK
        }
        Err(error) => error,
    }
}

pub unsafe fn gx_surface_unlock(surface: *mut c_void) -> GxResult {
    surface_unlock(surface)
}

pub fn gx_set_render_percent(percent: u32) {
    settings().set_render_percent(percent as u32);
}

pub fn gx_set_frame_limit(frames_per_second: i32) {
    settings().set_frame_limit(frames_per_second as i64);
}

pub fn gx_set_texture_filtering(mode: u32) {
    settings().set_texture_filtering(mode as u32);
}

pub fn gx_set_brightness(gamma: f32) {
    settings().set_brightness(gamma);
}

pub unsafe fn gx_game_size(percent: u32, windowed: bool, out_width: *mut u32, out_height: *mut u32) {
    let info = RealPlatform.display_info(); // no lock: as the C++
    let (width, height) = modes::game_size(&info, percent as u32, windowed);
    *out_width = width as u32;
    *out_height = height as u32;
}

/// TEST ONLY: a callback before every presented frame.
pub fn test_set_present_hook(hook: Option<extern "C" fn(*mut c_void, *mut c_void)>) {
    with(|gx| gx.set_test_present_hook(hook));
}

/// TEST ONLY: a read-back of a frame as 32-bit BGRA rows.
pub unsafe fn test_read_frame(
    frame: *mut c_void,
    out_pixels: *mut c_void,
    capacity: u32,
    out_width: *mut u32,
    out_height: *mut u32,
) -> i32 {
    let guard = lock();
    let mut gx = guard.gx.borrow_mut();
    let identifier = id(frame);
    let (width, height) = (gx.s(identifier).width, gx.s(identifier).height);
    *out_width = width as u32;
    *out_height = height as u32;
    let out = if out_pixels.is_null() {
        None
    } else {
        Some(std::slice::from_raw_parts_mut(out_pixels as *mut u8, width as usize * height as usize * 4))
    };
    let (result, _, _) = gx.test_read_frame(identifier, out, capacity as u32);
    result as i32
}
