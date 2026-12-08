//! `RTSMouse`' bodies (LLE round 8, from `src/RTS Engine/Graphics/RTSMouse.cpp`): its construction and teardown,
//! the pointer pictures' loads (the texture pack's first), the save-under surfaces, the frame's start and end, and
//! `Update`'s axes.
//!
//! The class is `EEMouse` (`ee/EEMouse.h`: the original's pair EEMouse > RTSMouse folded into one class with no
//! virtuals, scenario/RTS lane round 3); RTSMouse's plain members are the record [`EeRtsMouseFields`], its base;
//! the position and the bounds stay C++ value classes (their storage is `ee_base::math`'s mirrors). The frame (the
//! drawn position, the save-under records, the pointer slots) was Rust already (ee_render gfx mouse_frame.rs); the
//! move's arithmetic too (gfx mouse.rs). Every other C++ call (the screen, the surfaces, the file system, the input
//! devices) is a one-statement shim of `EEGraphics.cpp` ([`MouseCpp`]); the surface reads are `EEGraphics.cpp`'s
//! (graphics.rs).

use core::ffi::{c_char, c_void};
use core::ptr::{addr_of, read_volatile};
use core::sync::atomic::{AtomicI32, Ordering};

use ee_base::math::types::{Ge2DPoint, GeRectangle};
use ee_base::shim::ShimOut;

use crate::rts::{EeCxxGfxMouseFrame, EeCxxTsSection};

/// `RTSMouse`' plain members (`ee/EEMouse.h`), in the class's order: the base of `EEMouse`.
#[repr(C)]
#[allow(non_snake_case)]
pub struct EeRtsMouseFields {
    pub mSensitivity: f32,
    /// the desktop's height (unsigned: Update divides by it)
    pub mDesktopHeight: u32,
    pub mDesktopWidth: u32,
    pub mWheel: i32,
    /// the pointer picture (volatile)
    pub mPointer: i32,
    /// the overlay picture (= 8; volatile)
    pub mOverlay: i32,
    /// the local player's shift mode (volatile)
    pub mShiftMode: bool,
    pub mBA2: bool,
    pub mIsFrozen: bool,
    /// the unit calamities pick the unit under it
    pub mPosition: Ge2DPoint,
    /// the bounds the position is clamped to (SetBounds)
    pub mBounds: GeRectangle,
    /// the frame's state (ee_render gfx mouse_frame.rs: the drawn position, the save-under records, the pointer
    /// pictures, the in-frame and just-loaded flags)
    pub mFrame: *mut EeCxxGfxMouseFrame,
    /// (named by the ctor's asserts)
    pub mRenderLock: *mut EeCxxTsSection,
    pub mInputLock: *mut EeCxxTsSection,
}

impl Default for EeRtsMouseFields {
    fn default() -> Self {
        Self {
            mSensitivity: 0.0,
            mDesktopHeight: 0,
            mDesktopWidth: 0,
            mWheel: 0,
            mPointer: 0,
            mOverlay: 0,
            mShiftMode: false,
            mBA2: false,
            mIsFrozen: false,
            mPosition: Ge2DPoint::default(),
            mBounds: GeRectangle::default(),
            mFrame: core::ptr::null_mut(),
            mRenderLock: core::ptr::null_mut(),
            mInputLock: core::ptr::null_mut(),
        }
    }
}

/// `GEVideoMode`.
#[repr(C)]
#[derive(Clone, Copy, Debug, Default)]
pub struct EeRtsVideoMode {
    pub width: u32,
    pub height: u32,
    pub refresh_rate: u32,
    pub bit_count: u32,
    pub pixel_format: u32,
}

ee_base::cpp_shims! {
    trait MouseCpp;
    fn fields(mouse: usize) -> *mut EeRtsMouseFields = crate::rts::ge_direct::mouse_fields;
    fn position(mouse: usize) -> *mut Ge2DPoint = rust::position;
    fn bounds(mouse: usize) -> *mut GeRectangle = rust::bounds;
    fn frame_call(mouse: usize, op: u32, surface: usize, origin: *const Ge2DPoint, flag: bool) -> i32 = crate::rts::ge_direct::frame_call;
    fn slot(mouse: usize, index: u32) -> *mut *mut c_void = rust::slot;
    fn display_size(width: ShimOut<i32>, height: ShimOut<i32>) = crate::rts::ge_direct::display_size;
    fn debug_out_long(format: *const c_char, value: i32) = crate::rts::ge_direct::debug_out_long;
    fn screen_mode(screen: usize, out: *mut EeRtsVideoMode) = crate::rts::ge_direct::screen_mode;
    fn screen_create_surface(screen: usize, description: *const c_void, slot: *mut *mut c_void) -> i32 = crate::rts::ge_direct::screen_create_surface;
    fn pack_shift() -> i32 = ee_render::ge::manager_ffi::ee_ge_texpack_logical_shift;
    fn pack_drop() -> i32 = ee_render::ge::manager_ffi::ee_ge_texpack_mip_levels_to_drop;
    fn text_new() -> usize = crate::rts::ge_direct::text_new;
    fn text_delete(text: usize) = crate::rts::ge_direct::text_delete;
    fn text_chars(text: usize) -> *const c_char = crate::rts::ge_direct::text_chars;
    fn pack_name(file: *const c_char, out: usize) -> bool = crate::rts::ge_direct::pack_name;
    fn find_text(screen: usize, name: usize, out: ShimOut<usize>) -> i32 = crate::rts::ge_direct::find_text;
    fn find_file(screen: usize, name: *const c_char, out: ShimOut<usize>) -> i32 = crate::rts::ge_direct::find_file;
    fn file_open_read(file: usize) -> i32 = crate::rts::ge_direct::file_open_read;
    fn file_png_attributes(file: usize, width: ShimOut<u32>, height: ShimOut<u32>, depth: ShimOut<u32>) -> i32 = crate::rts::ge_direct::file_png_attributes;
    fn file_rewind(file: usize) -> i32 = crate::rts::ge_direct::file_rewind;
    fn file_close(file: usize) -> i32 = crate::rts::ge_direct::file_close;
    fn file_delete(file: usize) = crate::rts::ge_direct::file_delete;
    fn surf_load_png(surface: usize, file: usize) -> i32 = crate::rts::ge_direct::surf_load_png;
    fn surf_logical_shift(surface: usize) -> u32 = crate::rts::ge_direct::surf_logical_shift;
    fn surf_set_logical_shift(surface: usize, shift: u32) = crate::rts::ge_direct::surf_set_logical_shift;
    fn surf_set_transparency(surface: usize) = crate::rts::ge_direct::surf_set_transparency;
    fn surf_width(surface: usize) -> u32 = crate::rts::ge_direct::surf_width;
    fn surf_height(surface: usize) -> u32 = crate::rts::ge_direct::surf_height;
    fn surf_pixel_width(surface: usize) -> u32 = crate::rts::ge_direct::surf_pixel_width;
    fn surf_pixel_height(surface: usize) -> u32 = crate::rts::ge_direct::surf_pixel_height;
    fn surf_dereference(surface: usize) = crate::screens::obj_direct::ref_release;
    fn surf_copy(from: usize, to: usize, source: *mut f32, destination: *mut f32) -> i32 = crate::rts::ge_direct::surf_copy;
}

/// The calls [`MouseCpp`] answers in Rust: the record's members (through the one C++ call, `fields`, that finds the
/// record in the class) and the frame's pointer slots (gfx mouse_frame.rs).
#[cfg(not(test))]
mod rust {
    use super::*;

    pub fn position(mouse: usize) -> *mut Ge2DPoint {
        core::ptr::from_mut(&mut mf(&mut ee_base::shim::ShimFfi, mouse).mPosition)
    }
    pub fn bounds(mouse: usize) -> *mut GeRectangle {
        core::ptr::from_mut(&mut mf(&mut ee_base::shim::ShimFfi, mouse).mBounds)
    }
    pub fn slot(mouse: usize, index: u32) -> *mut *mut c_void {
        let frame = mf(&mut ee_base::shim::ShimFfi, mouse).mFrame;
        // SAFETY: the live object's frame
        unsafe { ee_render::gfx::mouse_frame::ee_gfx_mouse_frame_slot(frame.cast(), index) }
    }
}

const OK: i32 = 0;
const NOT_FOUND: i32 = 3;
const FAILED: i32 = 9;
/// `kSurfaceOffscreen`.
const SURFACE_OFFSCREEN: u32 = 1;
/// The mouse axes (`kMouseXAxis`, `kMouseYAxis`, `kMouseZAxis`).
const AXIS_X: u32 = 0;
const AXIS_Y: u32 = 1;
const AXIS_Z: u32 = 2;

/// The ten pointer pictures (`sPointerFiles`).
const POINTER_FILES: [&core::ffi::CStr; 10] = [
    c"Textures\\Normal Pointer.png",
    c"Textures\\Attack Pointer.png",
    c"Textures\\Invalid Target Pointer.png",
    c"Textures\\Target Too Close Pointer.png",
    c"Textures\\Gather Pointer.png",
    c"Textures\\Build Pointer.png",
    c"Textures\\Blank Pointer.png",
    c"Textures\\No LOS.png",
    c"Textures\\Plus Pointer.png",
    c"Textures\\Blank Pointer.png",
];

/// The fourteen game-specific pointer pictures (slots 10..24, matching `gamecpp/ro_views.rs::MO_POINTER_FILES`).
const EXTRA_POINTER_FILES: [&str; 14] = [
    "Textures\\Convert Pointer.png",
    "Textures\\Board Transport Pointer.png",
    "Textures\\Leave Transport Pointer.png",
    "Textures\\Calamity Pointer.png",
    "Textures\\Invalid Calamity Pointer.png",
    "Textures\\Rally Point Pointer.png",
    "Textures\\Protected Conversion Pointer.png",
    "Textures\\Protected Calamity Pointer.png",
    "Textures\\Heal.png",
    "Textures\\Invalid Heal.png",
    "Textures\\Patrol Pointer.png",
    "Textures\\Garrison Pointer.png",
    "Textures\\Flare Pointer.png",
    "Textures\\Attack Ground Pointer.png",
];

/// Pointer PNG path for slot `index` (0..24), used by the wgpu pointer sprite pass (R3.9).
pub fn pointer_file(index: u32) -> Option<&'static str> {
    let idx = index as usize;
    if idx < POINTER_FILES.len() {
        POINTER_FILES[idx].to_str().ok()
    } else {
        EXTRA_POINTER_FILES.get(idx - POINTER_FILES.len()).copied()
    }
}

/// Live pointer state `(position, pointer_index, overlay_index, shift_mode)` for `mouse` (R3.9).
#[cfg(not(test))]
pub fn pointer_state(mouse: usize) -> Option<([f32; 2], u32, u32, bool)> {
    if mouse == 0 {
        return None;
    }
    let f = mf(&mut ee_base::shim::ShimFfi, mouse);
    // Slot 6 is Blank Pointer; still valid (draws transparent).
    let pointer = f.mPointer.max(0) as u32;
    let overlay = f.mOverlay.max(0) as u32;
    Some(([f.mPosition.x, f.mPosition.y], pointer, overlay, f.mShiftMode))
}

/// The smallest moves seen (`sMinXValue`, `sMinYValue`: 100 at the start).
static MIN_X: AtomicI32 = AtomicI32::new(100);
static MIN_Y: AtomicI32 = AtomicI32::new(100);

/// The pointer's description: `kind`, the screen mode's format and depth, 32x32.
fn description(
    mode: &EeRtsVideoMode,
    volatility: u32,
    transparent: bool,
) -> ee_render::ge::texobj::EeGeSurfaceDescription {
    ee_render::ge::texobj::EeGeSurfaceDescription {
        kind: SURFACE_OFFSCREEN,
        pixel_format: mode.pixel_format,
        surface_volatility: volatility,
        width: 0x20,
        height: 0x20,
        m14: 0,
        mip_level_count: 0,
        pixel_depth: mode.bit_count,
        is_3d_renderable: false,
        is_transparency_enabled: transparent,
        no_alpha: false,
    }
}

fn texture_pack_log() -> bool {
    std::env::var_os("EE_TEXTURE_PACK_LOG").is_some_and(|v| !v.is_empty())
}

fn mf<'a, C: MouseCpp>(c: &mut C, mouse: usize) -> &'a mut EeRtsMouseFields {
    crate::gamecpp::records::at_head_mut(c.fields(mouse) as usize, 0)
}
fn slot_mut<'a>(slot: *mut *mut c_void) -> &'a mut *mut c_void {
    crate::gamecpp::records::at_head_mut(slot as usize, 0)
}

/// `RTSMouse::RTSMouse` (after its frame): the locks, the desktop's size, the defaults.
pub fn construct<C: MouseCpp>(c: &mut C, mouse: usize, verify: &mut dyn FnMut(bool, u32, &'static [u8])) {
    let f = mf(c, mouse);
    f.mRenderLock = new_section().cast();
    verify(true, 68, b"TSScheduler::CreateCriticalSection(this->mRenderLock) == keseOK");
    f.mInputLock = new_section().cast();
    verify(true, 69, b"TSScheduler::CreateCriticalSection(this->mInputLock) == keseOK");
    let (mut width, mut height) = (0i32, 0i32);
    c.display_size(ShimOut::of(&mut width), ShimOut::of(&mut height));
    f.mSensitivity = 1.0;
    f.mDesktopHeight = height as u32;
    f.mDesktopWidth = width as u32;
    f.mWheel = 0;
    f.mPointer = 0;
    f.mOverlay = 8;
    f.mIsFrozen = false;
    f.mBA2 = false;
    f.mShiftMode = false;
}

#[cfg(not(test))]
fn new_section() -> *mut c_void {
    ee_base::ts::ee_ts_section_new().cast()
}
#[cfg(test)]
fn new_section() -> *mut c_void {
    0x10 as *mut c_void
}

/// `LoadPackPointer` (port): the texture pack's picture for `file` when the pack has one (its file is 32x32 << the
/// pack's scale; held at its pixel size, halved for the pack's extra MIP drop, with 32x32 as its logical size), in
/// `*slot` (the old one dereferenced); an error, and the slot untouched, otherwise.
pub fn load_pack_pointer<C: MouseCpp>(
    c: &mut C,
    file: &core::ffi::CStr,
    screen: usize,
    base: &ee_render::ge::texobj::EeGeSurfaceDescription,
    slot: &mut *mut c_void,
) -> i32 {
    let pack = c.text_new();
    let result = load_pack_pointer_named(c, file, screen, base, slot, pack);
    c.text_delete(pack);
    result
}

fn load_pack_pointer_named<C: MouseCpp>(
    c: &mut C,
    file: &core::ffi::CStr,
    screen: usize,
    base: &ee_render::ge::texobj::EeGeSurfaceDescription,
    slot: &mut *mut c_void,
    pack: usize,
) -> i32 {
    let shift = c.pack_shift();
    let drop = c.pack_drop();
    let mut found = 0usize;
    if shift <= 0
        || !c.pack_name(file.as_ptr(), pack)
        || c.find_text(screen, pack, ShimOut::of(&mut found)) != OK
        || found == 0
    {
        return NOT_FOUND;
    }
    let (mut width, mut height, mut depth) = (0 as u32, 0 as u32, 0 as u32);
    let mut result = c.file_open_read(found);
    if result == OK {
        result =
            c.file_png_attributes(found, ShimOut::of(&mut width), ShimOut::of(&mut height), ShimOut::of(&mut depth));
    }
    if result == OK {
        result = c.file_rewind(found);
    }
    let size = base.width << (shift + drop);
    if result == OK && (width != size || height != size) {
        result = FAILED; // not a 32x32 pointer at the pack's scale
    }
    let mut d = *base;
    d.width = width;
    d.height = height;
    let mut full: *mut c_void = core::ptr::null_mut();
    if result == OK {
        result = c.screen_create_surface(screen, core::ptr::from_ref(&d).cast::<c_void>(), &mut full);
    }
    if result == OK {
        result = c.surf_load_png(full as usize, found);
    }
    c.file_close(found);
    c.file_delete(found);
    let mut surface = full;
    if result == OK && drop > 0 {
        d.width = width >> drop;
        d.height = height >> drop;
        surface = core::ptr::null_mut();
        result = c.screen_create_surface(screen, core::ptr::from_ref(&d).cast::<c_void>(), &mut surface);
        if result == OK {
            // GERectangle's storage order: bottom, left, right, top
            let mut source = [height as f32, 0.0, width as f32, 0.0];
            let mut destination = [d.height as f32, 0.0, d.width as f32, 0.0];
            result = c.surf_copy(full as usize, surface as usize, source.as_mut_ptr(), destination.as_mut_ptr());
        }
        c.surf_dereference(full as usize);
    }
    if result != OK {
        if texture_pack_log() {
            let name = pack_text(c, pack);
            eprintln!("texture pack: {name} not used ({width}x{height}, error {result})");
        }
        if !surface.is_null() {
            c.surf_dereference(surface as usize);
        }
        return result;
    }
    c.surf_set_logical_shift(surface as usize, shift as u32);
    c.surf_set_transparency(surface as usize);
    if !slot.is_null() {
        c.surf_dereference(*slot as usize);
    }
    *slot = surface;
    if texture_pack_log() {
        let s = surface as usize;
        let name = pack_text(c, pack);
        eprintln!(
            "texture pack: {} logical {}x{} pixels {}x{} (pointer)",
            name,
            c.surf_width(s),
            c.surf_height(s),
            c.surf_pixel_width(s),
            c.surf_pixel_height(s)
        );
    }
    OK
}

/// The C++ string's text.
fn pack_text<C: MouseCpp>(c: &mut C, text: usize) -> String {
    let p = c.text_chars(text);
    if p.is_null() {
        return String::new();
    }
    // SAFETY: the live UString's characters
    String::from_utf8_lossy(crate::gamecpp::cstr_bytes(p)).into_owned()
}

/// `RTSMouse::LoadPointer`: a 32x32 pointer picture (PNG, the texture pack's first) from the texture path into
/// `*slot` (created if needed), blue transparent; the first error of finding, loading and closing the file.
pub fn load_pointer<C: MouseCpp>(c: &mut C, file: &core::ffi::CStr, screen: usize, slot: &mut *mut c_void) -> i32 {
    let mut mode = EeRtsVideoMode::default();
    c.screen_mode(screen, &mut mode);
    let d = description(&mode, 1, true);
    if load_pack_pointer(c, file, screen, &d, slot) == OK {
        return OK;
    }
    if !slot.is_null() && c.surf_logical_shift(*slot as usize) != 0 {
        // was a pack pointer: back to 32x32 pixels
        c.surf_dereference(*slot as usize);
        *slot = core::ptr::null_mut();
    }
    if slot.is_null() {
        c.screen_create_surface(screen, core::ptr::from_ref(&d).cast::<c_void>(), slot);
    }
    let mut found = 0usize;
    let result = c.find_file(screen, file.as_ptr(), ShimOut::of(&mut found));
    if found == 0 {
        // a missing pointer texture fails instead of being loaded through NULL
        return if result != OK { result } else { NOT_FOUND };
    }
    let surface = *slot as usize;
    let mut result = c.surf_load_png(surface, found);
    let close = c.file_close(found);
    if result == OK {
        result = close;
    }
    c.file_delete(found);
    c.surf_set_transparency(surface);
    result
}

/// `RTSMouse::Load`: the ten pointer pictures and the two 32x32 save-under surfaces on a screen; the first error.
pub fn load<C: MouseCpp>(
    c: &mut C,
    mouse: usize,
    screen: usize,
    load_one: &mut dyn FnMut(&mut C, &core::ffi::CStr, &mut *mut c_void) -> i32,
    verify: &mut dyn FnMut(bool, u32, &'static [u8]),
) -> i32 {
    let mut mode = EeRtsVideoMode::default();
    c.screen_mode(screen, &mut mode);
    let mut result = OK;
    let mut i = 0;
    while i < 10 && result == OK {
        let slot = slot_mut(c.slot(mouse, i as u32));
        result = load_one(c, POINTER_FILES[i], slot);
        i += 1;
    }
    if result == OK {
        let d = description(&mode, 0, false);
        for (index, line) in [(24, 349), (25, 356)] {
            let slot = slot_mut(c.slot(mouse, index));
            if slot.is_null() {
                result = c.screen_create_surface(screen, core::ptr::from_ref(&d).cast::<c_void>(), slot);
                verify(result == OK, line, b"theResult == keseOK");
            }
        }
    }
    c.frame_call(mouse, 7, 0, core::ptr::null(), false); // the next restore only clears the flag
    result
}

/// The mouse device's entities (the Input System is Rust: ee_base input).
pub trait MouseInput {
    /// `gISMouse->GetEntity(index, entity)`'s entity (0 for none).
    fn entity(&mut self, index: u32) -> usize;
    fn normalized(&mut self, entity: usize) -> i32;
    fn value(&mut self, entity: usize) -> i32;
}

/// `RTSMouse::Update`: the pointer moved by the raw axes (scaled by bounds over desktop, sensitivity and the
/// smallest move seen: gfx mouse.rs) unless frozen; the wheel read (0 without one).
pub fn update<C: MouseCpp, I: MouseInput>(c: &mut C, i: &mut I, mouse: usize) {
    let f = mf(c, mouse);
    let x = i.entity(AXIS_X);
    let y = i.entity(AXIS_Y);
    let wheel = i.entity(AXIS_Z);
    if !f.mIsFrozen {
        let input = ee_render::gfx::mouse::EeGfxMouseInput {
            position: f.mPosition,
            bounds: f.mBounds,
            desktop_width: f.mDesktopWidth,
            desktop_height: f.mDesktopHeight,
            sensitivity: f.mSensitivity,
            move_x: i.normalized(x),
            move_y: i.normalized(y),
        };
        let (mut min_x, mut min_y) = (MIN_X.load(Ordering::Relaxed), MIN_Y.load(Ordering::Relaxed));
        let m = ee_render::gfx::mouse::update_move(&input, &mut min_x, &mut min_y);
        MIN_X.store(min_x, Ordering::Relaxed);
        MIN_Y.store(min_y, Ordering::Relaxed);
        if m.min_x_changed {
            c.debug_out_long(c"!MinXValue now %ld\n".as_ptr(), min_x);
        }
        if m.min_y_changed {
            c.debug_out_long(c"!MinYValue now %ld\n".as_ptr(), min_y);
        }
        if m.moved {
            f.mPosition = m.position;
        }
    }
    f.mWheel = if wheel != 0 { i.value(wheel) } else { 0 };
}

/// `RTSMouse::BeginFrame`: the render lock entered (EndFrame leaves it), then the frame started at the position
/// (in shift mode the pointer with the overlay over it).
pub fn begin_frame<C: MouseCpp>(c: &mut C, mouse: usize, enter: &mut dyn FnMut(*mut c_void)) {
    let f = mf(c, mouse);
    enter(f.mRenderLock.cast());
    // SAFETY: volatile shift mode
    let (position, shift) = (f.mPosition, unsafe { read_volatile(addr_of!(f.mShiftMode)) });
    c.frame_call(mouse, 0, 0, &position, shift);
}

/// `RTSMouse::EndFrame`: the frame's pointer released, the render lock left.
pub fn end_frame<C: MouseCpp>(c: &mut C, mouse: usize, leave: &mut dyn FnMut(*mut c_void)) {
    c.frame_call(mouse, 4, 0, core::ptr::null(), false);
    leave(mf(c, mouse).mRenderLock.cast());
}

#[cfg(not(test))]
pub(crate) fn construct_direct(mouse: usize) {
    construct(&mut ee_base::shim::ShimFfi, mouse, &mut ffi::verify)
}

#[cfg(not(test))]
pub(crate) fn destruct_direct(mouse: usize) {
    let f = mf(&mut ee_base::shim::ShimFfi, mouse);
    // SAFETY: locks created in `construct`
    unsafe {
        ee_base::ts::ee_ts_section_free(f.mInputLock.cast());
        ee_base::ts::ee_ts_section_free(f.mRenderLock.cast());
    }
}

#[cfg(not(test))]
pub(crate) fn update_direct(mouse: usize) {
    update(&mut ee_base::shim::ShimFfi, &mut ffi::Input, mouse)
}

#[cfg(not(test))]
fn section_ref(s: *mut c_void) -> &'static ee_base::ts::EeTsSection {
    crate::gamecpp::records::at_head_mut(s as usize, 0)
}

#[cfg(not(test))]
pub(crate) fn begin_frame_direct(mouse: usize) {
    let mut enter = |s: *mut c_void| section_ref(s).enter(&ee_base::ts::PlatHost);
    begin_frame(&mut ee_base::shim::ShimFfi, mouse, &mut enter)
}

#[cfg(not(test))]
pub(crate) fn end_frame_direct(mouse: usize) {
    let mut leave = |s: *mut c_void| section_ref(s).leave(&ee_base::ts::PlatHost);
    end_frame(&mut ee_base::shim::ShimFfi, mouse, &mut leave)
}

#[cfg(not(test))]
pub(crate) mod ffi {
    use super::*;
    use ee_base::shim::ShimFfi as Ffi;

    pub(super) fn verify(ok: bool, line: u32, expression: &'static [u8]) {
        if !ok {
            ee_base::error::verify_bytes(b"C:\\EEX\\RTS Engine\\Graphics\\RTSMouse.cpp", line, expression);
        }
    }

    /// `RTSMouse::Load`.
    pub fn load_direct(mouse: usize, screen: usize) -> i32 {
        let mut one = |c: &mut Ffi, file: &core::ffi::CStr, slot: &mut *mut c_void| load_pointer(c, file, screen, slot);
        load(&mut Ffi, mouse, screen, &mut one, &mut verify)
    }

    /// The Rust mouse device.
    pub(super) struct Input;
    impl MouseInput for Input {
        fn entity(&mut self, index: u32) -> usize {
            let mut e: *const ee_base::input::ffi::EeInputEntity = core::ptr::null();
            // SAFETY: the game's mouse
            unsafe {
                ee_base::input::ffi::ee_input_mouse_entity(ee_base::input::system::system_mouse(), index, &mut e)
            };
            e as usize
        }
        fn normalized(&mut self, entity: usize) -> i32 {
            ee_base::input::ffi::ee_input_entity_normalized_value(entity as *const _)
        }
        fn value(&mut self, entity: usize) -> i32 {
            ee_base::input::ffi::ee_input_entity_value(entity as *const _)
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use ee_base::shim::ShimFake;

    fn record() -> Box<EeRtsMouseFields> {
        Box::new(EeRtsMouseFields {
            mSensitivity: 0.0,
            mDesktopHeight: 0,
            mDesktopWidth: 0,
            mWheel: 5,
            mPointer: 3,
            mOverlay: 0,
            mShiftMode: true,
            mBA2: true,
            mIsFrozen: true,
            mPosition: Ge2DPoint::default(),
            mBounds: GeRectangle::default(),
            mFrame: core::ptr::null_mut(),
            mRenderLock: core::ptr::null_mut(),
            mInputLock: core::ptr::null_mut(),
        })
    }

    #[test]
    fn construction_sets_the_defaults_and_the_desktop() {
        let mut f = record();
        let mut c = ShimFake::default();
        c.answer("fields", &[&mut *f as *mut _ as i64]);
        c.out("display_size", 1920).out("display_size", 1080);
        let mut lines = Vec::new();
        construct(&mut c, 1, &mut |_, l, _| lines.push(l));
        assert_eq!(lines, [68, 69]);
        assert_eq!((f.mDesktopWidth, f.mDesktopHeight, f.mOverlay, f.mPointer), (1920, 1080, 8, 0));
        assert!(!f.mIsFrozen && !f.mShiftMode && !f.mBA2);
        assert_eq!(f.mSensitivity, 1.0);
    }

    struct FakeInput(Vec<usize>, Vec<String>);
    impl MouseInput for FakeInput {
        fn entity(&mut self, index: u32) -> usize {
            self.1.push(format!("entity({index})"));
            self.0.get(index as usize).copied().unwrap_or(0)
        }
        fn normalized(&mut self, e: usize) -> i32 {
            self.1.push(format!("normalized({e})"));
            0
        }
        fn value(&mut self, e: usize) -> i32 {
            self.1.push(format!("value({e})"));
            -120
        }
    }

    #[test]
    fn a_frozen_mouse_reads_only_the_wheel() {
        let mut f = record();
        let mut c = ShimFake::default();
        c.answer("fields", &[&mut *f as *mut _ as i64]);
        let mut i = FakeInput(vec![1, 2, 3], vec![]);
        update(&mut c, &mut i, 9);
        assert_eq!(f.mWheel, -120);
        assert_eq!(i.1, ["entity(0)", "entity(1)", "entity(2)", "value(3)"]);
        // no wheel device: 0
        let mut c = ShimFake::default();
        c.answer("fields", &[&mut *f as *mut _ as i64]);
        let mut i = FakeInput(vec![1, 2], vec![]);
        update(&mut c, &mut i, 9);
        assert_eq!(f.mWheel, 0);
    }

    #[test]
    fn a_free_mouse_reads_its_axes() {
        let mut f = record();
        f.mIsFrozen = false;
        f.mDesktopWidth = 100;
        f.mDesktopHeight = 100;
        f.mSensitivity = 1.0;
        f.mPosition = Ge2DPoint { x: 10.0, y: 10.0 };
        f.mBounds = GeRectangle { bottom: 100.0, left: 0.0, right: 100.0, top: 0.0 };
        let mut c = ShimFake::default();
        c.answer("fields", &[&mut *f as *mut _ as i64]);
        let mut i = FakeInput(vec![1, 2, 0], vec![]);
        update(&mut c, &mut i, 9);
        assert_eq!(i.1, ["entity(0)", "entity(1)", "entity(2)", "normalized(1)", "normalized(2)"]);
        assert_eq!(f.mWheel, 0);
        assert_eq!((f.mPosition.x, f.mPosition.y), (10.0, 10.0), "no motion, no move");
    }

    #[test]
    fn load_stops_at_the_first_failed_pointer_and_clears_the_restore_flag() {
        let mut c = ShimFake::default();
        let mut slots = [core::ptr::null_mut::<c_void>(); 26];
        let base = slots.as_mut_ptr() as i64;
        c.answer("slot", &(0..26).map(|i| base + i * 8).collect::<Vec<_>>());
        let mut seen = Vec::new();
        let mut one = |_: &mut ShimFake, file: &core::ffi::CStr, _slot: &mut *mut c_void| {
            seen.push(file.to_str().unwrap().to_string());
            if seen.len() == 3 {
                5
            } else {
                0
            }
        };
        let r = load(&mut c, 1, 2, &mut one, &mut |_, _, _| {});
        assert_eq!(r, 5);
        assert_eq!(
            seen,
            ["Textures\\Normal Pointer.png", "Textures\\Attack Pointer.png", "Textures\\Invalid Target Pointer.png"]
        );
        assert_eq!(c.count("screen_create_surface"), 0);
        assert!(c.calls().ends_with("frame_call(1, 7, 0, 0x0, false)"));
        // all ten: the two save-under surfaces are created
        let mut c = ShimFake::default();
        c.answer(
            "slot",
            &(0..12).map(|i| base + [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 24, 25][i as usize] * 8).collect::<Vec<_>>(),
        );
        let mut ok = |_: &mut ShimFake, _: &core::ffi::CStr, _: &mut *mut c_void| 0;
        let mut lines = Vec::new();
        let r = load(&mut c, 1, 2, &mut ok, &mut |ok, l, _| lines.push((ok, l)));
        assert_eq!(r, 0);
        assert_eq!(c.count("screen_create_surface"), 2);
        assert_eq!(lines, [(true, 349), (true, 356)]);
    }

    #[test]
    fn a_pointer_without_a_pack_loads_from_the_path() {
        let mut c = ShimFake::default();
        let mut slot: *mut c_void = core::ptr::null_mut();
        c.answer("pack_shift", &[0]);
        c.answer("screen_create_surface", &[0]);
        c.out("find_file", 0x44);
        c.answer("surf_load_png", &[0]);
        c.answer("file_close", &[6]);
        let r = load_pointer(&mut c, c"Textures\\Normal Pointer.png", 2, &mut slot);
        assert_eq!(r, 6, "the close's error counts once the load succeeded");
        let names: Vec<&str> = c.log.iter().map(|l| l.split('(').next().unwrap()).collect();
        assert_eq!(
            names,
            [
                "screen_mode",
                "text_new",
                "pack_shift",
                "pack_drop",
                "text_delete",
                "screen_create_surface",
                "find_file",
                "surf_load_png",
                "file_close",
                "file_delete",
                "surf_set_transparency"
            ]
        );
        // a missing file: not found, nothing loaded
        let mut c = ShimFake::default();
        let r = load_pointer(&mut c, c"x", 2, &mut slot);
        assert_eq!(r, NOT_FOUND);
        assert_eq!(c.count("surf_load_png"), 0);
    }
}
