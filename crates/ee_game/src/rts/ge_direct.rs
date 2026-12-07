//! The graphics thread's and the mouse's calls on the GE objects, answered in Rust (LLE/UI round 12; were
//! EEGraphics.cpp's `ee_rtsgcpp_*`, `ee_rtsmcpp_*` and `ee_rtsmpcpp_*` shims, one statement each). Every one of those
//! objects forwards to its Rust object: a `GESurface` is `cppobj::CppSurface` (its `EeDx7Surface` and logical
//! members), a `GERasterizer` its `EeGeRasterizer` and `EeDx7Rasterizer` (`mRust`, `mDX7`: User Interface.cpp
//! asserts them), a `GEScreen` `cppobj::CppScreen`; the C++ inline member each shim called is the statement here.

use core::ffi::{c_char, c_void};

use ee_render::dx7::api::SurfaceDescription;
use ee_render::dx7::rastobj::{ee_dx7r_clear, ee_dx7r_set_float, ee_dx7r_show_scene, EeDx7Rasterizer};
use ee_render::dx7::scrobj::{
    ee_dx7sc_create_surface, ee_dx7sc_current_mode, ee_dx7sc_flag, ee_dx7sc_restore_all, EeDx7Screen,
};
use ee_render::dx7::surfobj::{
    ee_dx7sf_attached, ee_dx7sf_attached_count, ee_dx7sf_bytes_per_row, ee_dx7sf_copy_to, ee_dx7sf_description,
    ee_dx7sf_lock, ee_dx7sf_memory, ee_dx7sf_parent, ee_dx7sf_render_scale, ee_dx7sf_set_transparency_color,
    ee_dx7sf_text_lock, ee_dx7sf_unlock, EeDx7Surface,
};
use ee_render::ge::cppobj::{self, CppScreen, CppSurface};
use ee_render::ge::rastobj::{
    ee_ge_rast_screen, ee_ge_rast_screen_set, EeGeRastColor, EeGeRastScreen, EeGeRastState, EeGeRasterizer,
};

use ee_base::math::types::Ge2DPoint;
use ee_render::gfx::mouse_frame::{ee_gfx_mouse_frame_call, EeGfxMouseSurfaces};

use super::mouse::EeRtsVideoMode;

/// A `GESurface*`'s object.
fn cs<'a>(surface: usize) -> &'a mut CppSurface {
    // SAFETY: a live GESurface (the callers' contract)
    unsafe { &mut *(surface as *mut CppSurface) }
}

/// A `GESurface*`'s Rust surface (`mDX7`).
pub(crate) fn sf(surface: usize) -> *mut EeDx7Surface {
    cs(surface).counted.rust.cast()
}

/// A surface's description (`GetSurfaceDescription()`).
pub(crate) fn desc<'a>(surface: usize) -> &'a SurfaceDescription {
    // SAFETY: a live surface's description
    unsafe { &*ee_dx7sf_description(sf(surface)) }
}

/// A `GEScreen*`'s Rust screen (`mDX7`).
pub(crate) fn screen_dx7(screen: usize) -> *mut EeDx7Screen {
    // SAFETY: a live GEScreen
    unsafe { (*(screen as *const CppScreen)).dx7.cast() }
}

/// A `GERasterizer*`'s Rust rasterizer (`mRust`, its first member).
pub(crate) fn rast(rasterizer: usize) -> *mut EeGeRasterizer {
    // SAFETY: a live GERasterizer
    unsafe { cppobj::plain(rasterizer) }
}

/// A `GERasterizer*`'s DX7 rasterizer (`mDX7`, after `mRust`).
pub(crate) fn dx7r(rasterizer: usize) -> *mut EeDx7Rasterizer {
    // SAFETY: a live GERasterizer
    unsafe { *((rasterizer + core::mem::size_of::<usize>()) as *const *mut EeDx7Rasterizer) }
}

/// The rasterizer's screen `screen`'s state (`GetScreen`, `GetViewport`, the surfaces).
pub(crate) fn rs<'a>(rasterizer: usize, screen: u32) -> &'a mut EeGeRastScreen {
    // SAFETY: a live rasterizer and one of its screens
    unsafe { &mut *ee_ge_rast_screen(rast(rasterizer), screen) }
}

const BLACK: EeGeRastColor = EeGeRastColor { red: 0.0, green: 0.0, blue: 0.0 };

// ---- the graphics thread's (rts graphics.rs GraphicsCpp)

/// `inRasterizer->GetScreen(inScreen)` restored (`ee_dx7sc_restore_all`).
pub fn raster_restore_all(rasterizer: usize, screen: u32) -> i32 {
    // SAFETY: the screen's live Rust screen
    unsafe { ee_dx7sc_restore_all(screen_dx7(rs(rasterizer, screen).screen as usize)) as i32 }
}
/// `GetSecondarySurface(inScreen)`.
pub fn raster_secondary(rasterizer: usize, screen: u32) -> usize {
    rs(rasterizer, screen).secondary_surface as usize
}
/// `SetWaitForVSync(inOn, inScreen)`.
pub fn raster_vsync(rasterizer: usize, on: bool, screen: u32) {
    // SAFETY: a live rasterizer
    unsafe { ee_ge_rast_screen_set(rast(rasterizer), screen, EeGeRastState::WaitForVSync, on as isize) }
}
/// `SetDisplayOverdrawMode` and `SetDisplayNoTextureMode`: empty in the renderer.
pub fn raster_debug_mode(_rasterizer: usize, _on: bool, _screen: u32) {}
/// `Clear(black, GetViewport(inScreen).GetViewRectangle(), inScreen)`.
pub fn raster_clear_view(rasterizer: usize, screen: u32) {
    let rect = rs(rasterizer, screen).viewport.view_rectangle;
    // SAFETY: a GERectangle's four floats; the live DX7 rasterizer
    unsafe { ee_dx7r_clear(dx7r(rasterizer), core::ptr::from_ref(&rect).cast(), &BLACK, 0.0, screen) };
}
/// `Clear(black, GERectangle(0, 0, inRight, inBottom), inScreen)` (bottom, left, right, top).
pub fn raster_clear_rect(rasterizer: usize, right: f32, bottom: f32, screen: u32) {
    let rect = [bottom, 0.0f32, right, 0.0];
    // SAFETY: the live DX7 rasterizer
    unsafe { ee_dx7r_clear(dx7r(rasterizer), &rect, &BLACK, 0.0, screen) };
}
/// `ee_render::dx7::rastobj::EeDx7Rasterizer::begin_scene(mDX7, inSurface, inScreen)`.
pub fn raster_begin(rasterizer: usize, surface: usize, screen: u32) -> i32 {
    // SAFETY: the live DX7 rasterizer and target
    unsafe {
        ee_render::dx7::rastobj::EeDx7Rasterizer::begin_scene(dx7r(rasterizer), surface as *mut c_void, screen) as i32
    }
}
/// `ee_render::dx7::rastobj::EeDx7Rasterizer::end_scene(mDX7, inScreen)`.
pub fn raster_end(rasterizer: usize, screen: u32) -> i32 {
    // SAFETY: the live DX7 rasterizer
    unsafe { ee_render::dx7::rastobj::EeDx7Rasterizer::end_scene(dx7r(rasterizer), screen) as i32 }
}
/// `ShowScene(inScreen)`.
pub fn raster_show(rasterizer: usize, screen: u32) -> i32 {
    // SAFETY: the live DX7 rasterizer
    unsafe { ee_dx7r_show_scene(dx7r(rasterizer), screen) as i32 }
}
/// The alpha reference 0 (`ee_dx7r_set_float(mDX7, false, 0, inScreen)`).
pub fn raster_alpha_ref_zero(rasterizer: usize, screen: u32) {
    // SAFETY: the live DX7 rasterizer
    unsafe { ee_dx7r_set_float(dx7r(rasterizer), false, 0.0, screen) }
}
/// `GetScreen(inScreen)->CreateSurface(*inDescription, outSurface)`.
pub fn raster_create_surface(
    rasterizer: usize,
    screen: u32,
    description: *const c_void,
    slot: *mut *mut c_void,
) -> i32 {
    screen_create_surface(rs(rasterizer, screen).screen as usize, description, slot)
}
/// `GetAttachedSurface(inIndex)`.
pub fn surf_attached(surface: usize, index: u32) -> usize {
    // SAFETY: a live surface
    unsafe { ee_dx7sf_attached(sf(surface), index) as usize }
}
/// `GetAttachedSurfaceCount()`.
pub fn surf_attached_count(surface: usize) -> u32 {
    // SAFETY: a live surface
    unsafe { ee_dx7sf_attached_count(sf(surface)) }
}
/// `GetType()`.
pub fn surf_type(surface: usize) -> u32 {
    desc(surface).mType
}
/// The text lock released (`ee_dx7sf_text_lock(mDX7, false)`).
pub fn surf_text_unlock(surface: usize) {
    // SAFETY: a live surface
    unsafe { ee_dx7sf_text_lock(sf(surface), false) };
}
/// `GetWidth()` (logical).
pub fn surf_width(surface: usize) -> u32 {
    // SAFETY: a live surface
    unsafe { cppobj::surface_logical_size(surface, false) }
}
/// `GetHeight()` (logical).
pub fn surf_height(surface: usize) -> u32 {
    // SAFETY: a live surface
    unsafe { cppobj::surface_logical_size(surface, true) }
}
/// `GetPixelWidth()`.
pub fn surf_pixel_width(surface: usize) -> u32 {
    desc(surface).mWidth
}
/// `GetPixelHeight()`.
pub fn surf_pixel_height(surface: usize) -> u32 {
    desc(surface).mHeight
}
/// `ee_dx7sf_render_scale(mDX7)`.
pub fn surf_render_scale(surface: usize) -> f32 {
    // SAFETY: a live surface
    unsafe { ee_dx7sf_render_scale(sf(surface)) }
}
/// `GetPixelFormat()`.
pub fn surf_pixel_format(surface: usize) -> u32 {
    desc(surface).mPixelFormat
}
/// `GetPixelDepth()`.
pub fn surf_pixel_depth(surface: usize) -> u32 {
    desc(surface).mPixelDepth
}
/// `SetLogicalSize(inWidth, inHeight)`.
pub fn surf_set_logical_size(surface: usize, width: u32, height: u32) {
    let s = cs(surface);
    s.logical_width = width;
    s.logical_height = height;
}
/// `ee_dx7sf_lock(mDX7)`.
pub fn surf_lock(surface: usize) -> i32 {
    // SAFETY: a live surface
    unsafe { ee_dx7sf_lock(sf(surface)) as i32 }
}
/// `ee_dx7sf_unlock(mDX7)`.
pub fn surf_unlock(surface: usize) {
    // SAFETY: a live surface
    unsafe { ee_dx7sf_unlock(sf(surface)) };
}
/// `GetMemoryAddress()`.
pub fn surf_memory(surface: usize) -> *mut u8 {
    // SAFETY: a live surface
    unsafe { ee_dx7sf_memory(sf(surface)) }
}
/// `GetBytesPerRow()`.
pub fn surf_bytes_per_row(surface: usize) -> u32 {
    // SAFETY: a live surface
    unsafe { ee_dx7sf_bytes_per_row(sf(surface)) }
}
/// `ee_dx7sf_copy_to(inFrom->mDX7, inTo, source, destination, false)` (two GERectangles).
pub fn surf_copy(from: usize, to: usize, source: *mut f32, destination: *mut f32) -> i32 {
    // SAFETY: live surfaces, the rectangles the caller holds
    unsafe { ee_dx7sf_copy_to(sf(from), to as *mut c_void, source, destination, false) as i32 }
}

// ---- the mouse's (rts mouse.rs MouseCpp, mouse_pointer.rs PointerCpp)

/// `*outMode = inScreen->GetCurrentMode()`.
pub fn screen_mode(screen: usize, out: *mut EeRtsVideoMode) {
    // SAFETY: a live screen's mode (the same five unsigned longs); the caller's out
    unsafe {
        let m = &*ee_dx7sc_current_mode(screen_dx7(screen));
        *out = EeRtsVideoMode {
            width: m.mWidth,
            height: m.mHeight,
            refresh_rate: m.mRefreshRate,
            bit_count: m.mBitCount,
            pixel_format: m.mPixelFormat,
        };
    }
}
/// `inScreen->CreateSurface(*inDescription, ioSurface)`.
pub fn screen_create_surface(screen: usize, description: *const c_void, slot: *mut *mut c_void) -> i32 {
    // SAFETY: a live screen; the description the caller holds (its updates kept, as the C++ reference had them)
    unsafe { ee_dx7sc_create_surface(screen_dx7(screen), description as *mut SurfaceDescription, slot) as i32 }
}
/// `GetLogicalShift()`.
pub fn surf_logical_shift(surface: usize) -> u32 {
    cs(surface).logical_shift
}
/// `SetLogicalShift(inShift)`.
pub fn surf_set_logical_shift(surface: usize, shift: u32) {
    cs(surface).logical_shift = shift;
}
/// The pointer textures' transparent colour, blue (0x5297a8).
const TRANSPARENCY: [f32; 3] = [0.0, 0.0, 1.0];
/// `ee_dx7sf_set_transparency_color(mDX7, blue)`.
pub fn surf_set_transparency(surface: usize) {
    // SAFETY: a live surface
    unsafe { ee_dx7sf_set_transparency_color(sf(surface), TRANSPARENCY.as_ptr()) }
}
/// `new UString`.
pub fn text_new() -> usize {
    cppobj::owned::str_new()
}
/// `delete inText`.
pub fn text_delete(text: usize) {
    // SAFETY: a UString text_new made
    unsafe { cppobj::owned::str_delete(text) }
}
/// `(const char*)*inText`.
pub fn text_chars(text: usize) -> *const c_char {
    // SAFETY: a live UString
    unsafe { cppobj::str_text(text) }
}
/// The parent screen of `inSurface` is full screen (`ee_dx7sc_flag(..., 1)`).
pub fn full_screen(surface: usize) -> bool {
    // SAFETY: a live surface and its parent screen
    unsafe { ee_dx7sc_flag(screen_dx7(ee_dx7sf_parent(sf(surface)) as usize), 1) }
}

// ---- the mouse (were EEMouse::SaveUnder, Draw and RestoreUnder and the shims over them; EEMouse is its record,
// EeRtsMouseFields, alone: EEGraphics.cpp asserts it)

/// `static_cast<EeRtsMouseFields*>(mouse)`.
pub fn mouse_fields(mouse: usize) -> *mut super::mouse::EeRtsMouseFields {
    mouse as *mut super::mouse::EeRtsMouseFields
}

fn mouse<'a>(m: usize) -> &'a mut super::mouse::EeRtsMouseFields {
    // SAFETY: a live mouse (the callers' contract)
    unsafe { &mut *mouse_fields(m) }
}

/// `gMouse`.
fn g_mouse() -> usize {
    crate::gamecpp::globals::get!(gMouse) as usize
}

/// The frame's one surface call: a surface's `Dereference()` (UReferenceCounter's).
fn surface_release(surface: *mut c_void) {
    // SAFETY: a counted surface the frame held a reference to
    unsafe { ee_base::util::refcount::release(surface) }
}
static MOUSE_SURFACES: EeGfxMouseSurfaces = EeGfxMouseSurfaces { dereference: surface_release };

/// The mouse frame's call `op` (1 SaveUnder, 2 Draw, 3 RestoreUnder) on `surface` at `origin`, with the mouse's
/// pointer and overlay.
pub fn frame_call(m: usize, op: u32, surface: usize, origin: *const Ge2DPoint, flag: bool) -> i32 {
    let r = mouse(m);
    // SAFETY: the mouse's live frame; the surface and origin the caller holds
    unsafe {
        ee_gfx_mouse_frame_call(
            r.mFrame.cast(),
            &MOUSE_SURFACES,
            op,
            surface as *mut c_void,
            origin,
            r.mPointer as u32,
            r.mOverlay as u32,
            flag,
        ) as i32
    }
}

const ORIGIN: Ge2DPoint = Ge2DPoint { x: 0.0, y: 0.0 };

/// `inMouse->SaveUnder(inSurface, GE2DPoint(0, 0))`.
pub fn mouse_save_under(m: usize, surface: usize) {
    frame_call(m, 1, surface, &ORIGIN, false);
}
/// `inMouse->Draw(inSurface, GE2DPoint(0, 0))`.
pub fn mouse_draw(m: usize, surface: usize) {
    frame_call(m, 2, surface, &ORIGIN, false);
}
/// `inMouse->RestoreUnder(inSurface, GE2DPoint(0, 0), true)`.
pub fn mouse_restore_under(m: usize, surface: usize) {
    frame_call(m, 3, surface, &ORIGIN, true);
}
/// `inMouse->SaveUnder(inSurface, *inOrigin)`.
pub fn mouse_save_at(m: usize, surface: usize, origin: *const Ge2DPoint) {
    frame_call(m, 1, surface, origin, false);
}
/// `inMouse->Draw(inSurface, *inOrigin)`.
pub fn mouse_draw_at(m: usize, surface: usize, origin: *const Ge2DPoint) {
    frame_call(m, 2, surface, origin, false);
}
/// `inMouse->RestoreUnder(inSurface, *inOrigin, false)`.
pub fn mouse_restore_at(m: usize, surface: usize, origin: *const Ge2DPoint) {
    frame_call(m, 3, surface, origin, false);
}
/// `*outPosition = inMouse->mPosition`.
pub fn mouse_position(m: usize, out: *mut Ge2DPoint) {
    // SAFETY: the caller's out
    unsafe { *out = mouse(m).mPosition }
}
/// `ee_rts_mouse_begin_frame(inMouse)`.
pub fn mouse_begin_frame(m: usize) {
    // SAFETY: a live mouse
    unsafe { super::mouse::ffi::ee_rts_mouse_begin_frame(m as *mut c_void) }
}
/// `ee_rts_mouse_end_frame(inMouse)`.
pub fn mouse_end_frame(m: usize) {
    // SAFETY: a live mouse
    unsafe { super::mouse::ffi::ee_rts_mouse_end_frame(m as *mut c_void) }
}
/// `gMouse->Update()`.
pub fn mouse_update() {
    // SAFETY: the game's mouse
    unsafe { super::mouse::ffi::ee_rts_mouse_update(g_mouse() as *mut c_void) }
}
/// `gMouse->mInputLock->Enter()`.
pub fn mouse_input_enter() {
    // SAFETY: the game's mouse's lock
    unsafe { ee_base::ts::ee_ts_section_enter(mouse(g_mouse()).mInputLock.cast()) }
}
/// `gMouse->mInputLock->Leave()`.
pub fn mouse_input_leave() {
    // SAFETY: as `mouse_input_enter`
    unsafe { ee_base::ts::ee_ts_section_leave(mouse(g_mouse()).mInputLock.cast()) }
}

// ---- the mouse's pointer files (FSFileSpec's members: its record, ee_base fs cppfile.rs)

/// `inFile->Open(kFileAccessRead)`.
pub fn file_open_read(file: usize) -> i32 {
    ee_base::fs::CppFile(file as *mut _).open(1)
}
/// `inFile->SetPosition(0, kFileOriginBegin, true)`.
pub fn file_rewind(file: usize) -> i32 {
    ee_base::fs::CppFile(file as *mut _).set_position(0, 0, true)
}
/// `inFile->Close()`.
pub fn file_close(file: usize) -> i32 {
    ee_base::fs::CppFile(file as *mut _).close()
}

/// `inManager`'s path's `FindFile(*inName, *outFile)` (a `GETextureManager` is its Rust object).
fn manager_find(manager: usize, name: *const ee_base::fs::spec::EeFsString, out: *mut usize) -> i32 {
    // SAFETY: a live texture manager and its path; the caller's name and out
    unsafe {
        let manager = *(manager as *const *mut ee_render::ge::texobj::EeGeTextureManager);
        ee_base::fs::path_obj::path_find_status(ee_render::ge::texobj::ee_ge_texman_path(manager), name, out.cast())
    }
}
/// `inScreen->GetTextureManager()`.
fn screen_manager(screen: usize) -> usize {
    // SAFETY: a live screen
    unsafe { (*(screen as *const CppScreen)).texture_manager as usize }
}
/// `((FSPath*)ee_ge_texman_path(inManager->mRust))->FindFile(UString(inName), *outFile)`.
pub fn find_in_manager(manager: usize, name: *const c_char, out: *mut usize) -> i32 {
    // SAFETY: a C string into a temporary string, freed after the search
    unsafe {
        let bytes = if name.is_null() { &[][..] } else { std::ffi::CStr::from_ptr(name).to_bytes() };
        let mut text = ee_base::fs::spec::EeFsString::from_bytes(bytes);
        let result = manager_find(manager, &text, out);
        text.free();
        result
    }
}
/// `ESDebugOut(inFormat, inValue)` (the format's one `%ld`).
pub fn debug_out_long(format: *const c_char, value: i32) {
    // SAFETY: a NUL-terminated format
    let text = unsafe { std::ffi::CStr::from_ptr(format) }.to_string_lossy().replace("%ld", &value.to_string());
    ee_base::error::debug_out_str(&text);
}
/// `inScreen->GetTextureManager()->GetPath()->FindFile(*inName, *outFile)` (`inName` a `UString`).
pub fn find_text(screen: usize, name: usize, out: ee_base::shim::ShimOut<usize>) -> i32 {
    manager_find(screen_manager(screen), name as *const ee_base::fs::spec::EeFsString, out.0)
}
/// The same with `UString(inName)`.
pub fn find_file(screen: usize, name: *const c_char, out: ee_base::shim::ShimOut<usize>) -> i32 {
    find_in_manager(screen_manager(screen), name, out.0)
}
/// `GESurface::GetImageFileAttributes(*inFile, kImageFilePNG, ...)`.
pub fn file_png_attributes(
    file: usize,
    width: ee_base::shim::ShimOut<u32>,
    height: ee_base::shim::ShimOut<u32>,
    depth: ee_base::shim::ShimOut<u32>,
) -> i32 {
    // SAFETY: a live file spec; the caller's outs
    unsafe { ee_render::openformats::surface_file::surf_attributes(file as *mut c_void, 4, width.0, height.0, depth.0) }
}
/// `FSDeleteFile(inFile)`.
pub fn file_delete(file: usize) {
    if file != 0 {
        // SAFETY: a file spec a path found
        unsafe { ee_base::fs::path_obj::delete_found_file(file as *mut c_void) }
    }
}
/// `inSurface->Load(*inFile, kImageFilePNG)`.
pub fn surf_load_png(surface: usize, file: usize) -> i32 {
    // SAFETY: a live surface and file spec
    unsafe { ee_render::openformats::surface_file::surf_load(surface as *mut c_void, file as *mut c_void, 4) }
}
/// `gMousePointerThreadName` (a UString global: its text).
pub fn pointer_thread_name() -> *const c_char {
    // SAFETY: the global's storage holds the constructed UString's handle
    unsafe {
        (*(core::ptr::addr_of!(crate::gamecpp::global_objects::gMousePointerThreadName)
            as *const ee_base::ustring::EeUStringObj))
            .string()
    }
}
/// `gGraphicsThreadName`.
pub fn graphics_thread_name() -> *const c_char {
    // SAFETY: as `pointer_thread_name`
    unsafe {
        (*(core::ptr::addr_of!(crate::gamecpp::global_objects::gGraphicsThreadName)
            as *const ee_base::ustring::EeUStringObj))
            .string()
    }
}
/// `gPlatSimMode != 0`.
pub fn sim_mode() -> bool {
    ee_base::plat_core::sim::gPlatSimMode.get() != 0
}

// ---- the input system, the display and the window (their Rust objects)

/// `PlatWindowGetDisplaySize(NULL, outWidth, outHeight)`.
pub fn display_size(width: ee_base::shim::ShimOut<i32>, height: ee_base::shim::ShimOut<i32>) {
    use ee_base::plat_sdl::exports::PlatWindowGetDisplaySize;
    // SAFETY: the caller's outs (ee_base plat_sdl's export)
    unsafe { PlatWindowGetDisplaySize(core::ptr::null_mut(), width.0, height.0) };
}
/// `gISMouse->RefreshXY()`.
pub fn mouse_refresh_xy() {
    ee_base::input::ffi::ee_input_mouse_refresh_xy(ee_base::input::system::system_mouse());
}
/// `GETextureManager::GetTexturePackName(UString(inFile), *outName)`.
pub fn pack_name(file: *const c_char, out: usize) -> bool {
    // SAFETY: a NUL-terminated name and a live UString
    unsafe { ee_render::ge::manager_ffi::ee_ge_texpack_name(file, out as *mut c_void) }
}
/// `*outOrigin = inWindow->GetClientOrigin()`.
pub fn client_origin(window: usize, out: *mut Ge2DPoint) {
    // SAFETY: a live window (its Rust object alone); the caller's out
    unsafe { *out = *(ee_render::ge::smallobj::ee_ge_win_origin(cppobj::plain(window)) as *const Ge2DPoint) }
}

// ---- the game's mouse, Rust-made (EEMouse is its record alone; was its C++ constructor and destructor)

/// `gMouse = new EEMouse`: the frame, the engine's part (rts mouse.rs: the locks, the desktop's size, the defaults),
/// then the members registered for the Rust readers (ee_gfx input_views.rs).
pub(crate) fn mouse_new() {
    use ee_render::gfx::input_views::{ee_gfx_input_mouse_set, EeGfxMouseView};
    // SAFETY: a record of plain members, zero before the construction fills it
    let m = Box::into_raw(Box::new(unsafe { core::mem::zeroed::<super::mouse::EeRtsMouseFields>() }));
    // SAFETY: the new mouse, alive until mouse_delete
    unsafe {
        (*m).mFrame = ee_render::gfx::mouse_frame::ee_gfx_mouse_frame_new().cast();
        super::mouse::ffi::ee_rts_mouse_construct(m.cast());
        let view = EeGfxMouseView {
            position: core::ptr::addr_of_mut!((*m).mPosition),
            bounds: core::ptr::addr_of_mut!((*m).mBounds),
            wheel: core::ptr::addr_of_mut!((*m).mWheel),
            pointer: core::ptr::addr_of_mut!((*m).mPointer),
            overlay: core::ptr::addr_of_mut!((*m).mOverlay),
            frozen: core::ptr::addr_of_mut!((*m).mIsFrozen),
            shift_mode: core::ptr::addr_of_mut!((*m).mShiftMode),
            sensitivity: core::ptr::addr_of_mut!((*m).mSensitivity),
        };
        ee_gfx_input_mouse_set(&view);
    }
    crate::gamecpp::globals::set!(gMouse, m.cast());
}

/// `delete std::exchange(gMouse, nullptr)`: the registration dropped, then the engine's part (the locks), the frame.
pub(crate) fn mouse_delete() {
    let m = g_mouse() as *mut super::mouse::EeRtsMouseFields;
    crate::gamecpp::globals::set!(gMouse, core::ptr::null_mut());
    if m.is_null() {
        return;
    }
    // SAFETY: the mouse mouse_new made, no longer the game's
    unsafe {
        ee_render::gfx::input_views::ee_gfx_input_mouse_set(core::ptr::null());
        super::mouse::ffi::ee_rts_mouse_destruct(m.cast());
        ee_render::gfx::mouse_frame::ee_gfx_mouse_frame_free((*m).mFrame.cast());
        drop(Box::from_raw(m));
    }
}
